use std::{env, path::PathBuf};

use crate::services::ids;

#[derive(Clone, Debug)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_path: PathBuf,
    pub static_dir: PathBuf,
    pub admin_password: String,
    pub session_secret: String,
    pub cookie_secure: bool,
    pub site_url: String,
    pub trust_proxy: bool,
    pub demo_mode: bool,
    pub allow_framing: bool,
}

impl Config {
    pub fn from_env() -> Self {
        let session_secret = env::var("SESSION_SECRET")
            .ok()
            .filter(|value| value.len() >= 16)
            .unwrap_or_else(|| {
                tracing::warn!(
                    "SESSION_SECRET не задан: используется временный секрет, сессии администратора сбросятся после перезапуска"
                );
                ids::hex_token(32)
            });

        let admin_password = env::var("ADMIN_PASSWORD").unwrap_or_else(|_| {
            tracing::warn!("ADMIN_PASSWORD не задан: используется пароль по умолчанию admin123");
            "admin123".to_owned()
        });

        Self {
            host: string("HOST", "0.0.0.0"),
            port: number("PORT", 8080),
            database_path: PathBuf::from(string("DATABASE_PATH", "luch.db")),
            static_dir: PathBuf::from(string("STATIC_DIR", "static")),
            admin_password,
            session_secret,
            cookie_secure: flag("COOKIE_SECURE", false),
            site_url: string("SITE_URL", "http://localhost:8080")
                .trim_end_matches('/')
                .to_owned(),
            trust_proxy: flag("TRUST_PROXY", false),
            demo_mode: flag("DEMO_MODE", true),
            allow_framing: flag("ALLOW_FRAMING", false),
        }
    }

    pub fn bind_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

fn string(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn number<T: std::str::FromStr>(key: &str, default: T) -> T {
    env::var(key)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}

fn flag(key: &str, default: bool) -> bool {
    env::var(key)
        .ok()
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(default)
}
