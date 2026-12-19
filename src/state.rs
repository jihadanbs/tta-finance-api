use std::sync::Arc;

use sqlx::PgPool;

use crate::{auth::jwt::JwtService, config::AppConfig};

#[derive(Clone, Debug)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<AppConfig>,
    pub jwt: Arc<JwtService>,
}

impl AppState {
    pub fn new(db: PgPool, config: AppConfig) -> anyhow::Result<Self> {
        let jwt = JwtService::new(&config.jwt_secret, config.jwt_access_ttl.as_secs())?;

        Ok(Self {
            db,
            config: Arc::new(config),
            jwt: Arc::new(jwt),
        })
    }
}