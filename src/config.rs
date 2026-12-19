use std::{
    env, fmt,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    str::FromStr,
    time::Duration,
};

use axum::http::HeaderValue;
use jiff::tz::TimeZone;
use thiserror::Error;

use crate::time::DEFAULT_OFFICE_TIMEZONE;

const MIN_SECRET_LEN: usize = 32;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable: {0}")]
    Missing(&'static str),

    #[error("invalid value for environment variable {key}: {reason}")]
    Invalid { key: &'static str, reason: String },
}

#[derive(Clone)]
pub struct AppConfig {
    pub bind_addr: SocketAddr,
    pub office_tz: TimeZone,
    pub database_url: String,
    pub jwt_secret: String,
    pub jwt_access_ttl: Duration,
    pub jwt_refresh_ttl: Duration,
    pub storage_dir: PathBuf,
    pub signed_url_secret: String,
    pub signed_url_ttl: Duration,
    pub max_receipt_size_bytes: usize,
    pub allowed_origins: Vec<HeaderValue>,
}

impl fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppConfig")
            .field("bind_addr", &self.bind_addr)
            .field("office_tz", &self.office_tz.iana_name().unwrap_or("unknown"))
            .field("database_url", &"[REDACTED]")
            .field("jwt_secret", &"[REDACTED]")
            .field("jwt_access_ttl", &self.jwt_access_ttl)
            .field("jwt_refresh_ttl", &self.jwt_refresh_ttl)
            .field("storage_dir", &self.storage_dir)
            .field("signed_url_secret", &"[REDACTED]")
            .field("signed_url_ttl", &self.signed_url_ttl)
            .field("max_receipt_size_bytes", &self.max_receipt_size_bytes)
            .field("allowed_origins", &self.allowed_origins)
            .finish()
    }
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let host: IpAddr = parse_env_or("APP_HOST", "0.0.0.0")?;
        let port: u16 = parse_env_or("APP_PORT", "8080")?;
        let bind_addr = SocketAddr::from((host, port));

        let raw_tz =
            env::var("APP_TIMEZONE").unwrap_or_else(|_| DEFAULT_OFFICE_TIMEZONE.to_owned());
        let office_tz = TimeZone::get(raw_tz.trim()).map_err(|err| ConfigError::Invalid {
            key: "APP_TIMEZONE",
            reason: format!("invalid IANA timezone '{raw_tz}': {err}"),
        })?;

        let database_url = required_env("DATABASE_URL")?;
        let jwt_secret = required_secret("JWT_SECRET")?;
        let jwt_access_ttl = Duration::from_secs(parse_env_or("JWT_ACCESS_TTL_SECS", "900")?);
        let jwt_refresh_ttl = Duration::from_secs(parse_env_or("JWT_REFRESH_TTL_SECS", "604800")?);

        let storage_dir = PathBuf::from(
            env::var("STORAGE_DIR").unwrap_or_else(|_| "./storage/receipts".to_owned()),
        );
        let signed_url_secret = required_secret("SIGNED_URL_SECRET")?;
        let signed_url_ttl = Duration::from_secs(parse_env_or("SIGNED_URL_TTL_SECS", "300")?);
        let max_receipt_size_bytes: usize = parse_env_or("MAX_RECEIPT_SIZE_BYTES", "5242880")?;

        let raw_origins = env::var("ALLOWED_ORIGINS")
            .unwrap_or_else(|_| "http://localhost:1420,tauri://localhost".to_owned());
        let allowed_origins = parse_origins(&raw_origins)?;

        Ok(Self {
            bind_addr,
            office_tz,
            database_url,
            jwt_secret,
            jwt_access_ttl,
            jwt_refresh_ttl,
            storage_dir,
            signed_url_secret,
            signed_url_ttl,
            max_receipt_size_bytes,
            allowed_origins,
        })
    }
}

fn required_env(key: &'static str) -> Result<String, ConfigError> {
    let value = env::var(key).map_err(|_| ConfigError::Missing(key))?;
    if value.trim().is_empty() {
        return Err(ConfigError::Missing(key));
    }
    Ok(value)
}

fn required_secret(key: &'static str) -> Result<String, ConfigError> {
    let value = required_env(key)?;
    if value.len() < MIN_SECRET_LEN {
        return Err(ConfigError::Invalid {
            key,
            reason: format!("must be at least {MIN_SECRET_LEN} characters long"),
        });
    }
    Ok(value)
}

fn parse_env_or<T>(key: &'static str, default: &str) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    let raw = env::var(key).unwrap_or_else(|_| default.to_owned());
    raw.parse::<T>().map_err(|err| ConfigError::Invalid {
        key,
        reason: err.to_string(),
    })
}

fn parse_origins(raw: &str) -> Result<Vec<HeaderValue>, ConfigError> {
    let origins: Vec<HeaderValue> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|origin| {
            HeaderValue::from_str(origin).map_err(|err| ConfigError::Invalid {
                key: "ALLOWED_ORIGINS",
                reason: format!("invalid origin '{origin}': {err}"),
            })
        })
        .collect::<Result<_, _>>()?;

    if origins.is_empty() {
        return Err(ConfigError::Invalid {
            key: "ALLOWED_ORIGINS",
            reason: "must contain at least one valid origin".to_owned(),
        });
    }

    Ok(origins)
}