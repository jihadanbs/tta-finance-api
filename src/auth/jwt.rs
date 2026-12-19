use anyhow::Context;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{auth::model::UserRole, error::AppError, time};

const ACCESS_TOKEN_TYPE: &str = "access";

#[derive(Debug, Serialize, Deserialize)]
pub struct AccessClaims {
    pub sub: Uuid,
    pub sid: Uuid,
    pub role: UserRole,
    pub token_type: String,
    pub iat: u64,
    pub exp: u64,
}

#[derive(Clone)]
pub struct JwtService {
    encoding_key: EncodingKey,
    decoding_key: DecodingKey,
    access_ttl_secs: u64,
}

impl std::fmt::Debug for JwtService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JwtService")
            .field("access_ttl_secs", &self.access_ttl_secs)
            .finish_non_exhaustive()
    }
}

impl JwtService {
    pub fn new(secret: &str, access_ttl_secs: u64) -> anyhow::Result<Self> {
        let encoding_key = EncodingKey::from_secret(secret.as_bytes())
            .context("failed to initialize JWT encoding key")?;
        let decoding_key = DecodingKey::from_secret(secret.as_bytes())
            .context("failed to initialize JWT decoding key")?;

        Ok(Self {
            encoding_key,
            decoding_key,
            access_ttl_secs,
        })
    }

    #[must_use]
    pub fn access_ttl_secs(&self) -> u64 {
        self.access_ttl_secs
    }

    pub fn issue_access_token(
        &self,
        user_id: Uuid,
        session_id: Uuid,
        role: UserRole,
    ) -> Result<String, AppError> {
        let now = time::now_unix_secs()?;
        let claims = AccessClaims {
            sub: user_id,
            sid: session_id,
            role,
            token_type: ACCESS_TOKEN_TYPE.to_owned(),
            iat: now,
            exp: now.saturating_add(self.access_ttl_secs),
        };

        encode(&Header::new(Algorithm::HS256), &claims, &self.encoding_key)
            .context("failed to sign access token")
            .map_err(AppError::Internal)
    }

    pub fn verify_access_token(&self, token: &str) -> Result<AccessClaims, AppError> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.validate_exp = true;
        validation.leeway = 30;

        let token_data = decode::<AccessClaims>(token, &self.decoding_key, &validation)
            .map_err(|_| AppError::Unauthorized("invalid or expired access token"))?;

        if token_data.claims.token_type != ACCESS_TOKEN_TYPE {
            return Err(AppError::Unauthorized("invalid token type"));
        }

        Ok(token_data.claims)
    }
}

/// generates a 244-bit CSPRNG opaque refresh token
#[must_use]
pub fn generate_refresh_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// hashes an opaque refresh token into a 64-character lowercase SHA-256 hex digest
#[must_use]
pub fn hash_refresh_token(raw_token: &str) -> String {
    hex::encode(Sha256::digest(raw_token.as_bytes()))
}