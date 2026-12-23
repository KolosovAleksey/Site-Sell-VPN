use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::http::HeaderMap;
use chrono::Utc;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

pub const COOKIE_NAME: &str = "luch_admin";
pub const SESSION_TTL_SECS: i64 = 60 * 60 * 12;

type HmacSha256 = Hmac<Sha256>;

fn signature(secret: &str, payload: &str) -> Vec<u8> {
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC принимает ключ любой длины");
    mac.update(payload.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

pub fn issue(secret: &str) -> String {
    let expires = Utc::now().timestamp() + SESSION_TTL_SECS;
    let payload = format!("admin.{expires}");
    let tag = hex::encode(signature(secret, &payload));
    format!("{payload}.{tag}")
}

pub fn verify(secret: &str, token: &str) -> bool {
    let Some((payload, tag)) = token.rsplit_once('.') else {
        return false;
    };
    let Some(expires) = payload
        .strip_prefix("admin.")
        .and_then(|value| value.parse::<i64>().ok())
    else {
        return false;
    };
    if expires <= Utc::now().timestamp() {
        return false;
    }
    let Ok(tag) = hex::decode(tag) else {
        return false;
    };

    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC принимает ключ любой длины");
    mac.update(payload.as_bytes());
    mac.verify_slice(&tag).is_ok()
}

pub fn cookie_header(token: &str, secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!(
        "{COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={SESSION_TTL_SECS}{secure}"
    )
}

pub fn clear_cookie_header(secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!("{COOKIE_NAME}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{secure}")
}

pub fn extract_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
}

pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

#[derive(Clone)]
pub struct LoginLimiter {
    attempts: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
    max_attempts: u32,
    window: Duration,
}

impl LoginLimiter {
    pub fn new(max_attempts: u32, window: Duration) -> Self {
        Self {
            attempts: Arc::new(Mutex::new(HashMap::new())),
            max_attempts,
            window,
        }
    }

    pub fn is_blocked(&self, key: &str) -> bool {
        let mut attempts = self.attempts.lock().expect("limiter poisoned");
        self.prune(&mut attempts);
        attempts
            .get(key)
            .is_some_and(|(count, _)| *count >= self.max_attempts)
    }

    pub fn record_failure(&self, key: &str) {
        let mut attempts = self.attempts.lock().expect("limiter poisoned");
        self.prune(&mut attempts);
        let entry = attempts
            .entry(key.to_owned())
            .or_insert((0, Instant::now()));
        entry.0 += 1;
        entry.1 = Instant::now();
    }

    pub fn reset(&self, key: &str) {
        self.attempts.lock().expect("limiter poisoned").remove(key);
    }

    fn prune(&self, attempts: &mut HashMap<String, (u32, Instant)>) {
        let window = self.window;
        attempts.retain(|_, (_, at)| at.elapsed() < window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issued_token_is_valid_and_tampering_breaks_it() {
        let secret = "test-secret-value";
        let token = issue(secret);
        assert!(verify(secret, &token));
        assert!(!verify("other-secret-value", &token));

        let mut tampered = token.clone();
        tampered.pop();
        assert!(!verify(secret, &tampered));
        assert!(!verify(secret, "garbage"));
        assert!(!verify(secret, "admin.99999999999.deadbeef"));
    }

    #[test]
    fn expired_token_is_rejected() {
        let secret = "test-secret-value";
        let payload = format!("admin.{}", Utc::now().timestamp() - 10);
        let token = format!("{payload}.{}", hex::encode(signature(secret, &payload)));
        assert!(!verify(secret, &token));
    }

    #[test]
    fn cookie_is_extracted_from_header() {
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::COOKIE,
            "theme=dark; luch_admin=abc.def; lang=ru".parse().unwrap(),
        );
        assert_eq!(
            extract_cookie(&headers, COOKIE_NAME).as_deref(),
            Some("abc.def")
        );
        assert_eq!(extract_cookie(&headers, "missing"), None);
    }

    #[test]
    fn constant_time_eq_compares_content() {
        assert!(constant_time_eq(b"secret", b"secret"));
        assert!(!constant_time_eq(b"secret", b"secreT"));
        assert!(!constant_time_eq(b"secret", b"secre"));
    }

    #[test]
    fn limiter_blocks_after_max_failures() {
        let limiter = LoginLimiter::new(3, Duration::from_secs(60));
        assert!(!limiter.is_blocked("1.2.3.4"));
        for _ in 0..3 {
            limiter.record_failure("1.2.3.4");
        }
        assert!(limiter.is_blocked("1.2.3.4"));
        assert!(!limiter.is_blocked("5.6.7.8"));
        limiter.reset("1.2.3.4");
        assert!(!limiter.is_blocked("1.2.3.4"));
    }
}
