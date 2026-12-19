use std::{fmt, time::Duration};

use anyhow::Context;
use hmac::{Hmac, KeyInit, Mac};
use jiff::Timestamp;
use sha2::Sha256;

use crate::{error::AppError, time};

type HmacSha256 = Hmac<Sha256>;

const SIGNATURE_VERSION: &str = "v1";
const SHA256_DIGEST_LEN: usize = 32;

#[derive(Debug)]
pub struct SignedUrlGrant {
    pub url: String,
    pub expires_at: Timestamp,
    pub expires_in: u64,
}

#[derive(Clone)]
pub struct SignedUrlService {
    secret: Vec<u8>,
    ttl: Duration,
}

impl fmt::Debug for SignedUrlService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignedUrlService")
            .field("ttl", &self.ttl)
            .finish_non_exhaustive()
    }
}

impl SignedUrlService {
    #[must_use]
    pub fn new(secret: &str, ttl: Duration) -> Self {
        Self {
            secret: secret.as_bytes().to_vec(),
            ttl,
        }
    }

    pub fn sign(&self, object_key: &str) -> Result<SignedUrlGrant, AppError> {
        let now = time::now_utc();
        let expires_at = time::expires_after(now, self.ttl)?;
        let exp_secs = time::unix_timestamp_secs(expires_at)?;
        let signature = self.compute_signature_hex(object_key, exp_secs)?;

        Ok(SignedUrlGrant {
            url: format!("/api/v1/receipts/signed/{object_key}?exp={exp_secs}&sig={signature}"),
            expires_at,
            expires_in: self.ttl.as_secs(),
        })
    }

    pub fn verify(
        &self,
        object_key: &str,
        exp_secs: u64,
        signature_hex: &str,
    ) -> Result<(), AppError> {
        let now_secs = time::now_unix_secs()?;
        if exp_secs <= now_secs {
            return Err(AppError::Unauthorized("signed URL has expired"));
        }

        let provided_sig = hex::decode(signature_hex)
            .map_err(|_| AppError::Unauthorized("invalid signed URL signature"))?;

        if provided_sig.len() != SHA256_DIGEST_LEN {
            return Err(AppError::Unauthorized("invalid signed URL signature"));
        }

        let mut mac = HmacSha256::new_from_slice(&self.secret)
            .context("failed to initialize HMAC-SHA256 signer")?;
        mac.update(canonical_payload(object_key, exp_secs).as_bytes());

        mac.verify_slice(&provided_sig)
            .map_err(|_| AppError::Unauthorized("invalid signed URL signature"))
    }

    fn compute_signature_hex(&self, object_key: &str, exp_secs: u64) -> Result<String, AppError> {
        let mut mac = HmacSha256::new_from_slice(&self.secret)
            .context("failed to initialize HMAC-SHA256 signer")?;
        mac.update(canonical_payload(object_key, exp_secs).as_bytes());
        Ok(hex::encode(mac.finalize().into_bytes()))
    }
}

fn canonical_payload(object_key: &str, exp_secs: u64) -> String {
    format!("{SIGNATURE_VERSION}:GET:{object_key}:{exp_secs}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SECRET: &str = "0123456789abcdef0123456789abcdef";
    const TEST_KEY: &str = "550e8400-e29b-41d4-a716-446655440000.jpg";

    #[test]
    fn signs_and_verifies_valid_url() -> anyhow::Result<()> {
        let service = SignedUrlService::new(TEST_SECRET, Duration::from_secs(300));
        let exp = time::now_unix_secs()? + 300;
        let sig = service.compute_signature_hex(TEST_KEY, exp)?;

        assert!(service.verify(TEST_KEY, exp, &sig).is_ok());
        Ok(())
    }

    #[test]
    fn rejects_tampered_object_key_and_expiry() -> anyhow::Result<()> {
        let service = SignedUrlService::new(TEST_SECRET, Duration::from_secs(300));
        let exp = time::now_unix_secs()? + 300;
        let sig = service.compute_signature_hex(TEST_KEY, exp)?;

        assert!(
            service
                .verify("11111111-1111-1111-1111-111111111111.jpg", exp, &sig)
                .is_err()
        );
        assert!(service.verify(TEST_KEY, exp + 1, &sig).is_err());
        Ok(())
    }

    #[test]
    fn rejects_expired_signature() -> anyhow::Result<()> {
        let service = SignedUrlService::new(TEST_SECRET, Duration::from_secs(300));
        let expired = time::now_unix_secs()?.saturating_sub(10);
        let sig = service.compute_signature_hex(TEST_KEY, expired)?;

        assert!(service.verify(TEST_KEY, expired, &sig).is_err());
        Ok(())
    }

    #[test]
    fn rejects_malformed_hex_signature() -> anyhow::Result<()> {
        let service = SignedUrlService::new(TEST_SECRET, Duration::from_secs(300));
        let exp = time::now_unix_secs()? + 300;

        assert!(service.verify(TEST_KEY, exp, "not-valid-hex").is_err());
        assert!(service.verify(TEST_KEY, exp, "deadbeef").is_err());
        Ok(())
    }
}