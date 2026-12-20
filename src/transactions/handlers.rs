use anyhow::Context;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use jiff::civil::Date;
use jiff_sqlx::ToSqlx;
use rust_decimal::Decimal;
use serde_json::json;
use sqlx::{Executor, FromRow, Postgres};
use uuid::Uuid;

use crate::{
    allocations::{
        model::{AllocationFlowType, ApprovalStatus},
        validation::{
            MAX_NOTE_LEN, normalize_optional_text, normalize_pagination, normalize_required_text,
            validate_positive_amount,
        },
    },
    auth::{extractor::AuthUser, model::UserRole},
    error::{AppError, is_unique_violation},
    receipts::model::{ReceiptResponse, ReceiptRow},
    state::AppState,
    time,
    transactions::{
        model::{
            AllocationBalanceSummary, CreateTransactionRequest, ListTransactionsQuery,
            PaginatedTransactionsResponse, TransactionDetailResponse, TransactionResponse,
            TransactionRow, TransactionStatus, TransactionType, UpdateTransactionRequest,
            VerificationDecision, VerifyTransactionRequest,
        },
        validation::{
            MAX_DESCRIPTION_LEN, compute_balances, normalize_category, resolve_tx_date,
            validate_date_range,
        },
    },
};

#[derive(Debug, FromRow)]
struct AllocationLockRow {
    flow_type: AllocationFlowType,
    requested_by: Uuid,
    assigned_to: Uuid,
    custodian_id: Option<Uuid>,
    approved_amount: Option<Decimal>,
    status: ApprovalStatus,
}

#[derive(Debug, FromRow)]
struct LedgerTotalsRow {
    approved_in: Decimal,
    approved_out: Decimal,
    pending_in: Decimal,
    pending_out: Decimal,
    rejected_count: i64,
}

/// Records an income or expense transaction against an allocation.
///
/// - For `direct_topup` & `advance_request`: requires allocation status `disbursed`.
/// - For `reimbursement`: allows `out` expenses while allocation is `pending` or `needs_revision`,
///   and automatically recalculates `cash_allocations.requested_amount`.
pub async fn create_transaction(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateTransactionRequest>,
) -> Result<(StatusCode, Json<TransactionResponse>), AppError> {
    auth.require_roles(&[
        UserRole::Ob,
        UserRole::Custodian,
        UserRole::Finance,
        UserRole::Admin,
    ])?;

    let amount = validate_positive_amount(payload.amount, "amount")?;
    let category = normalize_category(&payload.category)?;
    let description = normalize_optional_text(
        payload.description.as_deref(),
        "description",
        MAX_DESCRIPTION_LEN,
    )?;
    let office_today = time::current_office_date(&state.config.office_tz);
    let tx_date = resolve_tx_date(payload.tx_date, office_today)?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start create-transaction DB transaction")?;

    let allocation = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT flow_type, requested_by, assigned_to, custodian_id, approved_amount, status
        FROM cash_allocations
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(payload.allocation_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to lock cash allocation")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    enforce_allocation_tx_access(auth, &allocation)?;

    if let Some(existing) = load_transaction_by_client_id(&mut *tx, payload.client_tx_id).await? {
        verify_idempotent_replay(
            &existing,
            auth.user_id,
            payload.allocation_id,
            payload.tx_type,
            &category,
            amount,
            &description,
            tx_date,
        )?;
        tx.commit()
            .await
            .context("failed to commit idempotent transaction lookup")?;
        return Ok((StatusCode::OK, Json(TransactionResponse::from(existing))));
    }

    match allocation.flow_type {
        AllocationFlowType::Reimbursement => {
            if !matches!(
                allocation.status,
                ApprovalStatus::Pending | ApprovalStatus::NeedsRevision
            ) {
                return Err(AppError::Conflict(
                    "reimbursement expenses can only be added while allocation is pending or needs_revision"
                        .to_owned(),
                ));
            }
            if payload.tx_type != TransactionType::Out {
                return Err(AppError::Validation(
                    "reimbursement allocations only accept 'out' expense transactions".to_owned(),
                ));
            }
        }
        AllocationFlowType::DirectTopup | AllocationFlowType::AdvanceRequest => {
            if allocation.status != ApprovalStatus::Disbursed {
                return Err(AppError::Conflict(
                    "transactions can only be recorded against a disbursed allocation".to_owned(),
                ));
            }
            if payload.tx_type == TransactionType::Out {
                let disbursed_amount = allocation.approved_amount.unwrap_or(Decimal::ZERO);
                let totals = load_ledger_totals(&mut *tx, payload.allocation_id, None).await?;
                let (_, available_balance) = compute_balances(
                    disbursed_amount,
                    totals.approved_in,
                    totals.approved_out,
                    totals.pending_out,
                );

                if amount > available_balance {
                    return Err(AppError::Conflict(format!(
                        "insufficient allocation balance: available {available_balance}, requested {amount}"
                    )));
                }
            }
        }
    }

    let now = time::now_utc();
    let insert_result = sqlx::query_as::<_, TransactionRow>(
        r#"
        INSERT INTO transactions (
            allocation_id,
            client_tx_id,
            tx_type,
            category,
            amount,
            description,
            tx_date,
            status,
            created_by,
            created_at,
            updated_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10)
        RETURNING
            id, allocation_id, client_tx_id, tx_type, category, amount,
            description, tx_date, status, created_by, verified_by,
            verified_at, created_at, updated_at
        "#,
    )
    .bind(payload.allocation_id)
    .bind(payload.client_tx_id)
    .bind(payload.tx_type)
    .bind(&category)
    .bind(amount)
    .bind(&description)
    .bind(tx_date.to_sqlx())
    .bind(TransactionStatus::Pending)
    .bind(auth.user_id)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await;

    let created = match insert_result {
        Ok(row) => row,
        Err(err) if is_unique_violation(&err) => {
            return Err(AppError::Conflict(
                "client_tx_id is already used by another transaction".to_owned(),
            ));
        }
        Err(err) => return Err(AppError::Internal(err.into())),
    };

    if allocation.flow_type == AllocationFlowType::Reimbursement {
        sync_reimbursement_requested_amount(&mut *tx, payload.allocation_id, now).await?;
    }

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'transaction.create', 'transaction', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(created.id)
    .bind(json!({
        "allocation_id": created.allocation_id,
        "client_tx_id": created.client_tx_id,
        "tx_type": created.tx_type,
        "category": created.category,
        "amount": created.amount,
        "tx_date": created.tx_date.to_jiff(),
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write transaction creation audit log")?;

    tx.commit()
        .await
        .context("failed to commit transaction creation")?;

    Ok((StatusCode::CREATED, Json(TransactionResponse::from(created))))
}

/// Lists transactions with role-scoped visibility, filters, and pagination.
pub async fn list_transactions(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ListTransactionsQuery>,
) -> Result<Json<PaginatedTransactionsResponse>, AppError> {
    let (limit, offset) = normalize_pagination(query.limit, query.offset)?;
    validate_date_range(query.date_from, query.date_to)?;

    let (ob_scope, custodian_scope, created_by_filter) = match auth.role {
        UserRole::Ob => (Some(auth.user_id), None, None),
        UserRole::Custodian => (None, Some(auth.user_id), None),
        _ => (None, None, query.created_by),
    };

    let date_from = query.date_from.map(ToSqlx::to_sqlx);
    let date_to = query.date_to.map(ToSqlx::to_sqlx);

    let total: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM transactions t
        INNER JOIN cash_allocations a ON a.id = t.allocation_id
        WHERE ($1::uuid IS NULL OR t.allocation_id = $1)
          AND ($2::text IS NULL OR t.status = $2)
          AND ($3::text IS NULL OR t.tx_type = $3)
          AND ($4::date IS NULL OR t.tx_date >= $4)
          AND ($5::date IS NULL OR t.tx_date <= $5)
          AND ($6::uuid IS NULL OR t.created_by = $6)
          AND ($7::uuid IS NULL OR a.assigned_to = $7 OR t.created_by = $7)
          AND ($8::uuid IS NULL OR a.custodian_id = $8 OR t.created_by = $8)
        "#,
    )
    .bind(query.allocation_id)
    .bind(query.status)
    .bind(query.tx_type)
    .bind(date_from)
    .bind(date_to)
    .bind(created_by_filter)
    .bind(ob_scope)
    .bind(custodian_scope)
    .fetch_one(&state.db)
    .await
    .context("failed to count transactions")?;

    let rows = sqlx::query_as::<_, TransactionRow>(
        r#"
        SELECT
            t.id, t.allocation_id, t.client_tx_id, t.tx_type, t.category, t.amount,
            t.description, t.tx_date, t.status, t.created_by, t.verified_by,
            t.verified_at, t.created_at, t.updated_at
        FROM transactions t
        INNER JOIN cash_allocations a ON a.id = t.allocation_id
        WHERE ($1::uuid IS NULL OR t.allocation_id = $1)
          AND ($2::text IS NULL OR t.status = $2)
          AND ($3::text IS NULL OR t.tx_type = $3)
          AND ($4::date IS NULL OR t.tx_date >= $4)
          AND ($5::date IS NULL OR t.tx_date <= $5)
          AND ($6::uuid IS NULL OR t.created_by = $6)
          AND ($7::uuid IS NULL OR a.assigned_to = $7 OR t.created_by = $7)
          AND ($8::uuid IS NULL OR a.custodian_id = $8 OR t.created_by = $8)
        ORDER BY t.tx_date DESC, t.created_at DESC
        LIMIT $9 OFFSET $10
        "#,
    )
    .bind(query.allocation_id)
    .bind(query.status)
    .bind(query.tx_type)
    .bind(date_from)
    .bind(date_to)
    .bind(created_by_filter)
    .bind(ob_scope)
    .bind(custodian_scope)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await
    .context("failed to list transactions")?;

    Ok(Json(PaginatedTransactionsResponse {
        items: rows.into_iter().map(TransactionResponse::from).collect(),
        total,
        limit,
        offset,
    }))
}

/// Retrieves a single transaction along with its attached purchase receipts.
pub async fn get_transaction(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(transaction_id): Path<Uuid>,
) -> Result<Json<TransactionDetailResponse>, AppError> {
    let transaction = sqlx::query_as::<_, TransactionRow>(
        r#"
        SELECT
            id, allocation_id, client_tx_id, tx_type, category, amount,
            description, tx_date, status, created_by, verified_by,
            verified_at, created_at, updated_at
        FROM transactions
        WHERE id = $1
        "#,
    )
    .bind(transaction_id)
    .fetch_optional(&state.db)
    .await
    .context("failed to query transaction")?
    .ok_or(AppError::NotFound("transaction not found"))?;

    let allocation = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT flow_type, requested_by, assigned_to, custodian_id, approved_amount, status
        FROM cash_allocations
        WHERE id = $1
        "#,
    )
    .bind(transaction.allocation_id)
    .fetch_one(&state.db)
    .await
    .context("failed to load parent allocation")?;

    enforce_allocation_tx_access(auth, &allocation)?;

    let receipts = sqlx::query_as::<_, ReceiptRow>(
        r#"
        SELECT
            id, transaction_id, allocation_id, kind, object_key,
            mime_type, size_bytes, sha256_hash, uploaded_by, created_at
        FROM receipts
        WHERE transaction_id = $1
        ORDER BY created_at ASC
        "#,
    )
    .bind(transaction_id)
    .fetch_all(&state.db)
    .await
    .context("failed to load transaction receipts")?;

    Ok(Json(TransactionDetailResponse {
        transaction: TransactionResponse::from(transaction),
        receipts: receipts.into_iter().map(ReceiptResponse::from).collect(),
    }))
}

/// Updates editable fields of a pending transaction.
pub async fn update_transaction(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(transaction_id): Path<Uuid>,
    Json(payload): Json<UpdateTransactionRequest>,
) -> Result<Json<TransactionResponse>, AppError> {
    auth.require_roles(&[
        UserRole::Ob,
        UserRole::Custodian,
        UserRole::Finance,
        UserRole::Admin,
    ])?;

    if payload.tx_type.is_none()
        && payload.category.is_none()
        && payload.amount.is_none()
        && payload.description.is_none()
        && payload.tx_date.is_none()
    {
        return Err(AppError::Validation(
            "at least one field must be provided to update".to_owned(),
        ));
    }

    let office_today = time::current_office_date(&state.config.office_tz);

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start update-transaction DB transaction")?;

    let allocation_id: Uuid =
        sqlx::query_scalar("SELECT allocation_id FROM transactions WHERE id = $1")
            .bind(transaction_id)
            .fetch_optional(&mut *tx)
            .await
            .context("failed to resolve transaction allocation")?
            .ok_or(AppError::NotFound("transaction not found"))?;

    let allocation = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT flow_type, requested_by, assigned_to, custodian_id, approved_amount, status
        FROM cash_allocations
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(allocation_id)
    .fetch_one(&mut *tx)
    .await
    .context("failed to lock parent allocation")?;

    enforce_allocation_tx_access(auth, &allocation)?;

    let current = sqlx::query_as::<_, TransactionRow>(
        r#"
        SELECT
            id, allocation_id, client_tx_id, tx_type, category, amount,
            description, tx_date, status, created_by, verified_by,
            verified_at, created_at, updated_at
        FROM transactions
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(transaction_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to lock transaction for update")?
    .ok_or(AppError::NotFound("transaction not found"))?;

    if current.status != TransactionStatus::Pending {
        return Err(AppError::Conflict(
            "only pending transactions can be updated".to_owned(),
        ));
    }

    let next_tx_type = payload.tx_type.unwrap_or(current.tx_type);
    if allocation.flow_type == AllocationFlowType::Reimbursement
        && next_tx_type != TransactionType::Out
    {
        return Err(AppError::Validation(
            "reimbursement allocations only accept 'out' expense transactions".to_owned(),
        ));
    }

    let next_category = match payload.category.as_deref() {
        Some(raw) => normalize_category(raw)?,
        None => current.category.clone(),
    };
    let next_amount = match payload.amount {
        Some(val) => validate_positive_amount(val, "amount")?,
        None => current.amount,
    };
    let next_description = match payload.description.as_deref() {
        Some(raw) => normalize_optional_text(Some(raw), "description", MAX_DESCRIPTION_LEN)?,
        None => current.description.clone(),
    };
    let next_tx_date = match payload.tx_date {
        Some(date) => resolve_tx_date(Some(date), office_today)?,
        None => current.tx_date.to_jiff(),
    };

    if allocation.flow_type != AllocationFlowType::Reimbursement
        && next_tx_type == TransactionType::Out
    {
        let disbursed_amount = allocation.approved_amount.unwrap_or(Decimal::ZERO);
        let totals = load_ledger_totals(&mut *tx, allocation_id, Some(transaction_id)).await?;
        let (_, available_balance) = compute_balances(
            disbursed_amount,
            totals.approved_in,
            totals.approved_out,
            totals.pending_out,
        );

        if next_amount > available_balance {
            return Err(AppError::Conflict(format!(
                "insufficient allocation balance: available {available_balance}, requested {next_amount}"
            )));
        }
    }

    let now = time::now_utc();
    let updated = sqlx::query_as::<_, TransactionRow>(
        r#"
        UPDATE transactions
        SET
            tx_type = $2,
            category = $3,
            amount = $4,
            description = $5,
            tx_date = $6,
            updated_at = $7
        WHERE id = $1
        RETURNING
            id, allocation_id, client_tx_id, tx_type, category, amount,
            description, tx_date, status, created_by, verified_by,
            verified_at, created_at, updated_at
        "#,
    )
    .bind(transaction_id)
    .bind(next_tx_type)
    .bind(&next_category)
    .bind(next_amount)
    .bind(&next_description)
    .bind(next_tx_date.to_sqlx())
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to update transaction")?;

    if allocation.flow_type == AllocationFlowType::Reimbursement
        && matches!(
            allocation.status,
            ApprovalStatus::Pending | ApprovalStatus::NeedsRevision
        )
    {
        sync_reimbursement_requested_amount(&mut *tx, allocation_id, now).await?;
    }

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'transaction.update', 'transaction', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(transaction_id)
    .bind(json!({
        "previous_amount": current.amount,
        "new_amount": updated.amount,
        "previous_tx_type": current.tx_type,
        "new_tx_type": updated.tx_type,
        "category": updated.category,
        "tx_date": updated.tx_date.to_jiff(),
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write transaction update audit log")?;

    tx.commit()
        .await
        .context("failed to commit transaction update")?;

    Ok(Json(TransactionResponse::from(updated)))
}

/// Verifies (approves or rejects) a pending transaction (`finance` or `admin`).
pub async fn verify_transaction(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(transaction_id): Path<Uuid>,
    Json(payload): Json<VerifyTransactionRequest>,
) -> Result<Json<TransactionResponse>, AppError> {
    auth.require_roles(&[UserRole::Finance, UserRole::Admin])?;

    let (next_status, note, audit_action) = match payload.decision {
        VerificationDecision::Approved => {
            let note = normalize_optional_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;
            (TransactionStatus::Approved, note, "transaction.approve")
        }
        VerificationDecision::Rejected => {
            let reason = normalize_required_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;
            (TransactionStatus::Rejected, Some(reason), "transaction.reject")
        }
    };

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start verify-transaction DB transaction")?;

    let allocation_id: Uuid =
        sqlx::query_scalar("SELECT allocation_id FROM transactions WHERE id = $1")
            .bind(transaction_id)
            .fetch_optional(&mut *tx)
            .await
            .context("failed to resolve transaction allocation")?
            .ok_or(AppError::NotFound("transaction not found"))?;

    let allocation = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT flow_type, requested_by, assigned_to, custodian_id, approved_amount, status
        FROM cash_allocations
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(allocation_id)
    .fetch_one(&mut *tx)
    .await
    .context("failed to lock parent allocation")?;

    let current = sqlx::query_as::<_, TransactionRow>(
        r#"
        SELECT
            id, allocation_id, client_tx_id, tx_type, category, amount,
            description, tx_date, status, created_by, verified_by,
            verified_at, created_at, updated_at
        FROM transactions
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(transaction_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to lock transaction for verification")?
    .ok_or(AppError::NotFound("transaction not found"))?;

    if current.created_by == auth.user_id {
        return Err(AppError::Forbidden("cannot verify your own transaction"));
    }

    if current.status != TransactionStatus::Pending {
        return Err(AppError::Conflict(
            "only pending transactions can be verified".to_owned(),
        ));
    }

    let now = time::now_utc();
    let updated = sqlx::query_as::<_, TransactionRow>(
        r#"
        UPDATE transactions
        SET
            status = $2,
            verified_by = $3,
            verified_at = $4,
            updated_at = $4
        WHERE id = $1
        RETURNING
            id, allocation_id, client_tx_id, tx_type, category, amount,
            description, tx_date, status, created_by, verified_by,
            verified_at, created_at, updated_at
        "#,
    )
    .bind(transaction_id)
    .bind(next_status)
    .bind(auth.user_id)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to update transaction verification status")?;

    if allocation.flow_type == AllocationFlowType::Reimbursement
        && matches!(
            allocation.status,
            ApprovalStatus::Pending | ApprovalStatus::NeedsRevision
        )
    {
        sync_reimbursement_requested_amount(&mut *tx, allocation_id, now).await?;
    }

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, $2, 'transaction', $3, $4)
        "#,
    )
    .bind(auth.user_id)
    .bind(audit_action)
    .bind(transaction_id)
    .bind(json!({
        "allocation_id": updated.allocation_id,
        "decision": next_status,
        "amount": updated.amount,
        "note": note,
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write transaction verification audit log")?;

    tx.commit()
        .await
        .context("failed to commit transaction verification")?;

    Ok(Json(TransactionResponse::from(updated)))
}

/// Computes the live ledger balance summary for a cash allocation.
pub async fn get_allocation_summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
) -> Result<Json<AllocationBalanceSummary>, AppError> {
    let allocation = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT flow_type, requested_by, assigned_to, custodian_id, approved_amount, status
        FROM cash_allocations
        WHERE id = $1
        "#,
    )
    .bind(allocation_id)
    .fetch_optional(&state.db)
    .await
    .context("failed to load allocation for balance summary")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    enforce_allocation_tx_access(auth, &allocation)?;

    let disbursed_amount = if allocation.status == ApprovalStatus::Disbursed {
        allocation.approved_amount.unwrap_or(Decimal::ZERO)
    } else {
        Decimal::ZERO
    };

    let totals = load_ledger_totals(&state.db, allocation_id, None).await?;
    let (confirmed_balance, available_balance) = compute_balances(
        disbursed_amount,
        totals.approved_in,
        totals.approved_out,
        totals.pending_out,
    );

    Ok(Json(AllocationBalanceSummary {
        allocation_id,
        disbursed_amount,
        approved_in: totals.approved_in,
        approved_out: totals.approved_out,
        pending_in: totals.pending_in,
        pending_out: totals.pending_out,
        rejected_count: totals.rejected_count,
        confirmed_balance,
        available_balance,
    }))
}

fn enforce_allocation_tx_access(
    auth: AuthUser,
    allocation: &AllocationLockRow,
) -> Result<(), AppError> {
    match auth.role {
        UserRole::Ob
            if allocation.assigned_to != auth.user_id
                && allocation.requested_by != auth.user_id =>
        {
            Err(AppError::Forbidden(
                "insufficient permissions to access transactions for this allocation",
            ))
        }
        UserRole::Custodian
            if allocation.custodian_id != Some(auth.user_id)
                && allocation.requested_by != auth.user_id =>
        {
            Err(AppError::Forbidden(
                "insufficient permissions to access transactions for this allocation",
            ))
        }
        _ => Ok(()),
    }
}

async fn sync_reimbursement_requested_amount<'e, E>(
    executor: E,
    allocation_id: Uuid,
    now: jiff::Timestamp,
) -> Result<(), AppError>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query(
        r#"
        UPDATE cash_allocations
        SET
            requested_amount = COALESCE((
                SELECT SUM(amount)
                FROM transactions
                WHERE allocation_id = $1
                  AND tx_type = 'out'
                  AND status <> 'rejected'
            ), 0::numeric),
            updated_at = $2
        WHERE id = $1
        "#,
    )
    .bind(allocation_id)
    .bind(now.to_sqlx())
    .execute(executor)
    .await
    .context("failed to synchronize reimbursement total")?;

    Ok(())
}

async fn load_transaction_by_client_id<'e, E>(
    executor: E,
    client_tx_id: Uuid,
) -> Result<Option<TransactionRow>, AppError>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, TransactionRow>(
        r#"
        SELECT
            id, allocation_id, client_tx_id, tx_type, category, amount,
            description, tx_date, status, created_by, verified_by,
            verified_at, created_at, updated_at
        FROM transactions
        WHERE client_tx_id = $1
        "#,
    )
    .bind(client_tx_id)
    .fetch_optional(executor)
    .await
    .context("failed to check existing client_tx_id")
    .map_err(AppError::Internal)
}

#[allow(clippy::too_many_arguments)]
fn verify_idempotent_replay(
    existing: &TransactionRow,
    actor_id: Uuid,
    allocation_id: Uuid,
    tx_type: TransactionType,
    category: &str,
    amount: Decimal,
    description: &Option<String>,
    tx_date: Date,
) -> Result<(), AppError> {
    if existing.created_by != actor_id {
        return Err(AppError::Conflict(
            "client_tx_id is already used by another transaction".to_owned(),
        ));
    }

    if existing.allocation_id != allocation_id
        || existing.tx_type != tx_type
        || existing.category != category
        || existing.amount != amount
        || &existing.description != description
        || existing.tx_date.to_jiff() != tx_date
    {
        return Err(AppError::Conflict(
            "client_tx_id was already used with different transaction details".to_owned(),
        ));
    }

    Ok(())
}

async fn load_ledger_totals<'e, E>(
    executor: E,
    allocation_id: Uuid,
    exclude_transaction_id: Option<Uuid>,
) -> Result<LedgerTotalsRow, AppError>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, LedgerTotalsRow>(
        r#"
        SELECT
            COALESCE(SUM(amount) FILTER (WHERE tx_type = 'in' AND status = 'approved'), 0::numeric) AS approved_in,
            COALESCE(SUM(amount) FILTER (WHERE tx_type = 'out' AND status = 'approved'), 0::numeric) AS approved_out,
            COALESCE(SUM(amount) FILTER (WHERE tx_type = 'in' AND status = 'pending'), 0::numeric) AS pending_in,
            COALESCE(SUM(amount) FILTER (WHERE tx_type = 'out' AND status = 'pending'), 0::numeric) AS pending_out,
            COUNT(*) FILTER (WHERE status = 'rejected') AS rejected_count
        FROM transactions
        WHERE allocation_id = $1
          AND ($2::uuid IS NULL OR id <> $2)
        "#,
    )
    .bind(allocation_id)
    .bind(exclude_transaction_id)
    .fetch_one(executor)
    .await
    .context("failed to compute allocation ledger totals")
    .map_err(AppError::Internal)
}