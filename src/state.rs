use std::sync::Arc;

use sqlx::PgPool;

use crate::{
    auth::jwt::JwtService,
    config::AppConfig,
    receipts::{signer::SignedUrlService, storage::LocalReceiptStorage},
};

#[derive(Clone, Debug)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<AppConfig>,
    pub jwt: Arc<JwtService>,
    pub signed_urls: Arc<SignedUrlService>,
    pub receipt_storage: Arc<LocalReceiptStorage>,
}

impl AppState {
    pub fn new(db: PgPool, config: AppConfig) -> anyhow::Result<Self> {
        let jwt = JwtService::new(&config.jwt_secret, config.jwt_access_ttl.as_secs())?;
        let signed_urls = SignedUrlService::new(&config.signed_url_secret, config.signed_url_ttl);
        let receipt_storage = LocalReceiptStorage::new(&config.storage_dir)?;

        Ok(Self {
            db,
            config: Arc::new(config),
            jwt: Arc::new(jwt),
            signed_urls: Arc::new(signed_urls),
            receipt_storage: Arc::new(receipt_storage),
        })
    }
}