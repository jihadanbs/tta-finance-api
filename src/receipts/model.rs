use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, FromRow)]
pub struct ReceiptRow {
    pub id: Uuid,
    pub transaction_id: Uuid,
    pub object_key: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub sha256_hash: String,
    pub uploaded_by: Uuid,
    pub created_at: jiff_sqlx::Timestamp,
}

#[derive(Debug, Serialize)]
pub struct ReceiptResponse {
    pub id: Uuid,
    pub transaction_id: Uuid,
    pub object_key: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub sha256_hash: String,
    pub uploaded_by: Uuid,
    pub created_at: Timestamp,
}

impl From<ReceiptRow> for ReceiptResponse {
    fn from(row: ReceiptRow) -> Self {
        Self {
            id: row.id,
            transaction_id: row.transaction_id,
            object_key: row.object_key,
            mime_type: row.mime_type,
            size_bytes: row.size_bytes,
            sha256_hash: row.sha256_hash,
            uploaded_by: row.uploaded_by,
            created_at: row.created_at.to_jiff(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct UploadReceiptResponse {
    #[serde(flatten)]
    pub receipt: ReceiptResponse,
    pub is_duplicate: bool,
    pub duplicate_count: i64,
}

#[derive(Debug, Serialize)]
pub struct SignedUrlResponse {
    pub receipt_id: Uuid,
    pub url: String,
    pub expires_at: Timestamp,
    pub expires_in: u64,
}

#[derive(Debug, Deserialize)]
pub struct SignedUrlQuery {
    pub exp: u64,
    pub sig: String,
}