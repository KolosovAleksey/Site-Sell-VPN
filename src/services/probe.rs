use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::{net::TcpStream, task::JoinSet, time::timeout};

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ProbeTarget {
    pub name: &'static str,
    pub host: &'static str,
    pub url: &'static str,
}

pub const TARGETS: &[ProbeTarget] = &[
    ProbeTarget {
        name: "YouTube",
        host: "www.youtube.com",
        url: "https://www.youtube.com/favicon.ico",
    },
    ProbeTarget {
        name: "Telegram",
        host: "t.me",
        url: "https://t.me/favicon.ico",
    },
    ProbeTarget {
        name: "Discord",
        host: "discord.com",
        url: "https://discord.com/robots.txt",
    },
    ProbeTarget {
        name: "X (Twitter)",
        host: "x.com",
        url: "https://x.com/favicon.ico",
    },
    ProbeTarget {
        name: "Wikipedia",
        host: "ru.wikipedia.org",
        url: "https://ru.wikipedia.org/static/favicon/wikipedia.ico",
    },
    ProbeTarget {
        name: "GitHub",
        host: "github.com",
        url: "https://github.com/favicon.ico",
    },
    ProbeTarget {
        name: "Яндекс",
        host: "ya.ru",
        url: "https://ya.ru/favicon.ico",
    },
    ProbeTarget {
        name: "VK",
        host: "vk.com",
        url: "https://vk.com/favicon.ico",
    },
    ProbeTarget {
        name: "Госуслуги",
        host: "www.gosuslugi.ru",
        url: "https://www.gosuslugi.ru/favicon.ico",
    },
    ProbeTarget {
        name: "Авито",
        host: "www.avito.ru",
        url: "https://www.avito.ru/favicon.ico",
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct ProbeResult {
    pub name: &'static str,
    pub host: &'static str,
    pub ok: bool,
    pub ms: Option<u64>,
    pub ip: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct ProbeReport {
    pub checked_at: DateTime<Utc>,
    pub cached: bool,
    pub results: Arc<Vec<ProbeResult>>,
}

#[derive(Clone)]
struct Snapshot {
    at: Instant,
    checked_at: DateTime<Utc>,
    results: Arc<Vec<ProbeResult>>,
}

#[derive(Clone)]
pub struct ProbeService {
    cache: Arc<Mutex<Option<Snapshot>>>,
    timeout: Duration,
    ttl: Duration,
}

impl ProbeService {
    pub fn new() -> Self {
        Self {
            cache: Arc::new(Mutex::new(None)),
            timeout: Duration::from_millis(3500),
            ttl: Duration::from_secs(30),
        }
    }

    pub async fn run(&self, force: bool) -> ProbeReport {
        if !force {
            let cached = self
                .cache
                .lock()
                .expect("probe cache poisoned")
                .as_ref()
                .filter(|snapshot| snapshot.at.elapsed() < self.ttl)
                .cloned();
            if let Some(snapshot) = cached {
                return ProbeReport {
                    checked_at: snapshot.checked_at,
                    cached: true,
                    results: snapshot.results,
                };
            }
        }

        let mut tasks = JoinSet::new();
        for (index, target) in TARGETS.iter().enumerate() {
            let timeout = self.timeout;
            tasks.spawn(async move { (index, probe_one(target, timeout).await) });
        }

        let mut results: Vec<Option<ProbeResult>> = vec![None; TARGETS.len()];
        while let Some(joined) = tasks.join_next().await {
            if let Ok((index, result)) = joined {
                results[index] = Some(result);
            }
        }

        let results: Vec<ProbeResult> = results
            .into_iter()
            .enumerate()
            .map(|(index, result)| {
                result.unwrap_or_else(|| failed(&TARGETS[index], "проверка не выполнена"))
            })
            .collect();

        let checked_at = Utc::now();
        let results = Arc::new(results);
        *self.cache.lock().expect("probe cache poisoned") = Some(Snapshot {
            at: Instant::now(),
            checked_at,
            results: Arc::clone(&results),
        });

        ProbeReport {
            checked_at,
            cached: false,
            results,
        }
    }
}

impl Default for ProbeService {
    fn default() -> Self {
        Self::new()
    }
}

async fn probe_one(target: &ProbeTarget, limit: Duration) -> ProbeResult {
    let started = Instant::now();
    let attempt = async {
        let mut addresses = tokio::net::lookup_host((target.host, 443)).await?;
        let address = addresses
            .next()
            .ok_or_else(|| std::io::Error::other("нет адресов"))?;
        let stream = TcpStream::connect(address).await?;
        Ok::<_, std::io::Error>((stream, address))
    };

    match timeout(limit, attempt).await {
        Ok(Ok((stream, address))) => {
            drop(stream);
            ProbeResult {
                name: target.name,
                host: target.host,
                ok: true,
                ms: Some(started.elapsed().as_millis().max(1) as u64),
                ip: Some(address.ip().to_string()),
                error: None,
            }
        }
        Ok(Err(error)) => failed(target, &describe(&error)),
        Err(_) => failed(target, "таймаут"),
    }
}

fn describe(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::TimedOut => "таймаут".to_owned(),
        std::io::ErrorKind::ConnectionRefused => "соединение отклонено".to_owned(),
        std::io::ErrorKind::ConnectionReset => "соединение сброшено".to_owned(),
        _ => "не удалось подключиться".to_owned(),
    }
}

fn failed(target: &ProbeTarget, error: &str) -> ProbeResult {
    ProbeResult {
        name: target.name,
        host: target.host,
        ok: false,
        ms: None,
        ip: None,
        error: Some(error.to_owned()),
    }
}
