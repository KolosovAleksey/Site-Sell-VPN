use std::{sync::Arc, time::Duration};

use crate::{
    config::Config,
    db::Db,
    services::{auth::LoginLimiter, probe::ProbeService},
};

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: Db,
    pub probe: ProbeService,
    pub login_limiter: LoginLimiter,
}

impl AppState {
    pub fn new(config: Config, db: Db) -> Self {
        Self {
            config: Arc::new(config),
            db,
            probe: ProbeService::new(),
            login_limiter: LoginLimiter::new(5, Duration::from_secs(600)),
        }
    }
}
