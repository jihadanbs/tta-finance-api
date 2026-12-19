use anyhow::Context;
use axum::{
    Json,
    body::Body,
    extract::{
        Multipart, Path, Query, State,
        multipart::MultipartError,
    },
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    auth::{extractor::AuthUser, model::UserRole},
    error::AppError,
    receipts::{
        model::{
            ReceiptResponse, ReceiptRow, SignedUrlQuery, SignedUrlResponse, UploadReceiptResponse,
        },
        storage::{detect_receipt_format, validate_object_key},
    },
    state::AppState,
};

#[derive(Debug, FromRow)]
struct TransactionAccessRow {
    created_by: Uuid,
    status: String,
}

#[derive(Debug, FromRow)]
struct ReceiptAccessRow {
    id: Uuid,
    object_key: String,
    transaction_id: Uuid,
    tx_created_by: Uuid,
    tx_status: String,
}

/// uploads a receipt file (`multipart/form-data`, field name `file`) for a transaction
pub async fn upload_receipt(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(transaction_id): Path<Uuid>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<UploadReceiptResponse>), AppError> {
    auth.require_roles(&[UserRole::Ob, UserRole::Finance, UserRole::Admin])?;

    let tx_access = load_transaction_access(&state, transaction_id).await?;
    enforce_transaction_write_access(auth, &tx_access)?;

    let file_bytes = read_receipt_file_field(
        &mut multipart,
        state.config.max_receipt_size_bytes,
    )
    .await?;

    if file_bytes.is_empty() {
        return Err(AppError::Validation("receipt file must not be empty".to_owned()));
    }

    let detected = detect_receipt_format(&file_bytes)?;
    let size_bytes = i64::try_from(file_bytes.len())
        .context("receipt file size exceeds i64 range")?;
    let sha256_hash = hex::encode(Sha256::digest(&file_bytes));

    let object_key = state
        .receipt_storage
        .write_receipt(&file_bytes, detected.extension)
        .await?;

    let persist_result: Result<(ReceiptRow, i64), AppError> = async {
        let mut tx = state
            .db
            .begin()
            .await
            .context("failed to start receipt upload transaction")?;

        let duplicate_count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM receipts
            WHERE sha256_hash = $1
            "#,
        )
        .bind(&sha256_hash)
        .fetch_one(&mut *tx)
        .await
        .context("failed to check duplicate receipt hash")?;

        let receipt = sqlx::query_as::<_, ReceiptRow>(
            r#"
            INSERT INTO receipts (
                transaction_id,
                object_key,
                mime_type,
                size_bytes,
                sha256_hash,
                uploaded_by
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, transaction_id, object_key, mime_type, size_bytes, sha256_hash, uploaded_by, created_at
            "#,
        )
        .bind(transaction_id)
        .bind(&object_key)
        .bind(detected.mime_type)
        .bind(size_bytes)
        .bind(&sha256_hash)
        .bind(auth.user_id)
        .fetch_one(&mut *tx)
        .await
        .context("failed to persist receipt metadata")?;

        sqlx::query(
            r#"
            INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
            VALUES ($1, 'receipt.upload', 'receipt', $2, $3)
            "#,
        )
        .bind(auth.user_id)
        .bind(receipt.id)
        .bind(json!({
            "transaction_id": transaction_id,
            "mime_type": detected.mime_type,
            "size_bytes": size_bytes,
            "sha256_hash": sha256_hash,
            "is_duplicate": duplicate_count > 0,
            "duplicate_count": duplicate_count,
        }))
        .execute(&mut *tx)
        .await
        .context("failed to write receipt upload audit log")?;

        tx.commit()
            .await
            .context("failed to commit receipt upload transaction")?;

        Ok((receipt, duplicate_count))
    }
    .await;

    let (receipt, duplicate_count) = match persist_result {
        Ok(res) => res,
        Err(err) => {
            state.receipt_storage.delete_best_effort(&object_key).await;
            return Err(err);
        }
    };

    Ok((
        StatusCode::CREATED,
        Json(UploadReceiptResponse {
            receipt: ReceiptResponse::from(receipt),
            is_duplicate: duplicate_count > 0,
            duplicate_count,
        }),
    ))
}

/// lists all receipts attached to a transaction
pub async fn list_transaction_receipts(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(transaction_id): Path<Uuid>,
) -> Result<Json<Vec<ReceiptResponse>>, AppError> {
    let tx_access = load_transaction_access(&state, transaction_id).await?;
    enforce_transaction_read_access(auth, &tx_access)?;

    let rows = sqlx::query_as::<_, ReceiptRow>(
        r#"
        SELECT id, transaction_id, object_key, mime_type, size_bytes, sha256_hash, uploaded_by, created_at
        FROM receipts
        WHERE transaction_id = $1
        ORDER BY created_at ASC
        "#,
    )
    .bind(transaction_id)
    .fetch_all(&state.db)
    .await
    .context("failed to list transaction receipts")?;

    let receipts = rows.into_iter().map(ReceiptResponse::from).collect();
    Ok(Json(receipts))
}

/// generates a short-lived HMAC-SHA256 signed URL for reading a receipt
pub async fn create_signed_url(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(receipt_id): Path<Uuid>,
) -> Result<Json<SignedUrlResponse>, AppError> {
    let row = load_receipt_access(&state, receipt_id).await?;

    if auth.role == UserRole::Ob && row.tx_created_by != auth.user_id {
        return Err(AppError::Forbidden(
            "insufficient permissions to access this receipt",
        ));
    }

    let grant = state.signed_urls.sign(&row.object_key)?;

    Ok(Json(SignedUrlResponse {
        receipt_id: row.id,
        url: grant.url,
        expires_at: grant.expires_at,
        expires_in: grant.expires_in,
    }))
}

/// serves a receipt file after verifying its HMAC-SHA256 signature and DB existence
pub async fn serve_signed_receipt(
    State(state): State<AppState>,
    Path(object_key): Path<String>,
    Query(query): Query<SignedUrlQuery>,
) -> Result<Response, AppError> {
    validate_object_key(&object_key)?;
    state
        .signed_urls
        .verify(&object_key, query.exp, &query.sig)?;

    let mime_type: String = sqlx::query_scalar(
        r#"
        SELECT mime_type
        FROM receipts
        WHERE object_key = $1
        "#,
    )
    .bind(&object_key)
    .fetch_optional(&state.db)
    .await
    .context("failed to lookup receipt by object key")?
    .ok_or(AppError::NotFound("receipt not found"))?;

    let bytes = state.receipt_storage.read_receipt(&object_key).await?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime_type).context("invalid stored receipt MIME type")?,
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("inline; filename=\"{object_key}\""))
            .context("invalid content-disposition header")?,
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );

    Ok((StatusCode::OK, headers, Body::from(bytes)).into_response())
}

/// deletes a receipt record and removes its underlying file from disk
pub async fn delete_receipt(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(receipt_id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    auth.require_roles(&[UserRole::Ob, UserRole::Finance, UserRole::Admin])?;

    let row = load_receipt_access(&state, receipt_id).await?;
    if auth.role == UserRole::Ob {
        if row.tx_created_by != auth.user_id {
            return Err(AppError::Forbidden(
                "insufficient permissions to delete this receipt",
            ));
        }
        if row.tx_status != "pending" {
            return Err(AppError::Conflict(
                "cannot delete receipts from a finalized transaction".to_owned(),
            ));
        }
    }

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start delete-receipt transaction")?;

    let deleted = sqlx::query("DELETE FROM receipts WHERE id = $1")
        .bind(row.id)
        .execute(&mut *tx)
        .await
        .context("failed to delete receipt record")?;

    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("receipt not found"));
    }

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'receipt.delete', 'receipt', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(row.id)
    .bind(json!({
        "transaction_id": row.transaction_id,
        "object_key": row.object_key,
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write receipt delete audit log")?;

    tx.commit()
        .await
        .context("failed to commit receipt deletion")?;

    state.receipt_storage.delete_best_effort(&row.object_key).await;

    Ok(StatusCode::NO_CONTENT)
}

async fn load_transaction_access(
    state: &AppState,
    transaction_id: Uuid,
) -> Result<TransactionAccessRow, AppError> {
    sqlx::query_as::<_, TransactionAccessRow>(
        r#"
        SELECT created_by, status::text AS status
        FROM transactions
        WHERE id = $1
        "#,
    )
    .bind(transaction_id)
    .fetch_optional(&state.db)
    .await
    .context("failed to query transaction access")?
    .ok_or(AppError::NotFound("transaction not found"))
}

async fn load_receipt_access(
    state: &AppState,
    receipt_id: Uuid,
) -> Result<ReceiptAccessRow, AppError> {
    sqlx::query_as::<_, ReceiptAccessRow>(
        r#"
        SELECT
            r.id,
            r.object_key,
            r.transaction_id,
            t.created_by AS tx_created_by,
            t.status::text AS tx_status
        FROM receipts r
        INNER JOIN transactions t ON t.id = r.transaction_id
        WHERE r.id = $1
        "#,
    )
    .bind(receipt_id)
    .fetch_optional(&state.db)
    .await
    .context("failed to query receipt access")?
    .ok_or(AppError::NotFound("receipt not found"))
}

fn enforce_transaction_read_access(
    auth: AuthUser,
    tx: &TransactionAccessRow,
) -> Result<(), AppError> {
    if auth.role == UserRole::Ob && tx.created_by != auth.user_id {
        return Err(AppError::Forbidden(
            "insufficient permissions to access receipts for this transaction",
        ));
    }
    Ok(())
}

fn enforce_transaction_write_access(
    auth: AuthUser,
    tx: &TransactionAccessRow,
) -> Result<(), AppError> {
    if auth.role == UserRole::Ob {
        if tx.created_by != auth.user_id {
            return Err(AppError::Forbidden(
                "insufficient permissions to upload receipts for this transaction",
            ));
        }
        if tx.status != "pending" {
            return Err(AppError::Conflict(
                "cannot upload receipts to a finalized transaction".to_owned(),
            ));
        }
    }
    Ok(())
}

async fn read_receipt_file_field(
    multipart: &mut Multipart,
    max_bytes: usize,
) -> Result<Vec<u8>, AppError> {
    while let Some(mut field) = multipart.next_field().await.map_err(map_multipart_error)? {
        if field.name() != Some("file") {
            continue;
        }

        let mut buffer = Vec::new();
        while let Some(chunk) = field.chunk().await.map_err(map_multipart_error)? {
            if buffer.len().saturating_add(chunk.len()) > max_bytes {
                return Err(AppError::PayloadTooLarge(format!(
                    "receipt file exceeds maximum size of {max_bytes} bytes"
                )));
            }
            buffer.extend_from_slice(&chunk);
        }

        return Ok(buffer);
    }

    Err(AppError::Validation(
        "missing multipart field 'file'".to_owned(),
    ))
}

fn map_multipart_error(err: MultipartError) -> AppError {
    if err.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return AppError::PayloadTooLarge(
            "uploaded receipt exceeds maximum allowed size".to_owned(),
        );
    }
    AppError::Validation(format!("invalid multipart payload: {err}"))
}