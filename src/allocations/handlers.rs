use anyhow::Context;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use jiff_sqlx::ToSqlx;
use rust_decimal::Decimal;
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    allocations::{
        model::{
            AllocationDetailResponse, AllocationResponse, ApprovalDecision, ApprovalResponse,
            ApprovalRow, ApprovalStatus, CashAllocationRow, CreateAllocationRequest,
            DecideAllocationRequest, DecisionResponse, DisburseAllocationRequest,
            ListAllocationsQuery, PaginatedAllocationsResponse,
        },
        validation::{
            MAX_NOTE_LEN, MAX_PURPOSE_LEN, normalize_optional_text, normalize_pagination,
            normalize_required_text, resolve_approved_amount, resolve_period_label,
            validate_positive_amount,
        },
    },
    auth::{extractor::AuthUser, model::UserRole},
    error::AppError,
    state::AppState,
    time,
};

#[derive(Debug, FromRow)]
struct AllocationLockRow {
    requested_by: Uuid,
    requested_amount: Decimal,
    approved_amount: Option<Decimal>,
    status: ApprovalStatus,
}

/// Submits a new petty-cash allocation request (`ob` or `admin`).
pub async fn create_allocation(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateAllocationRequest>,
) -> Result<(StatusCode, Json<AllocationResponse>), AppError> {
    auth.require_roles(&[UserRole::Ob, UserRole::Admin])?;

    let requested_amount = validate_positive_amount(payload.requested_amount, "requested_amount")?;
    let office_date = time::current_office_date(&state.config.office_tz);
    let period_label =
        resolve_period_label(payload.period_label.as_deref(), payload.period_type, office_date)?;
    let purpose = normalize_optional_text(payload.purpose.as_deref(), "purpose", MAX_PURPOSE_LEN)?;
    let now = time::now_utc();

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start create-allocation transaction")?;

    let allocation = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        INSERT INTO cash_allocations (
            requested_by,
            period_type,
            period_label,
            requested_amount,
            purpose,
            status,
            created_at,
            updated_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $7)
        RETURNING
            id,
            requested_by,
            period_type,
            period_label,
            requested_amount,
            approved_amount,
            purpose,
            status,
            disbursed_by,
            disbursed_at,
            created_at,
            updated_at
        "#,
    )
    .bind(auth.user_id)
    .bind(payload.period_type)
    .bind(&period_label)
    .bind(requested_amount)
    .bind(&purpose)
    .bind(ApprovalStatus::Pending)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to insert cash allocation")?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'allocation.create', 'cash_allocation', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(allocation.id)
    .bind(json!({
        "period_type": allocation.period_type,
        "period_label": allocation.period_label,
        "requested_amount": allocation.requested_amount,
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write allocation creation audit log")?;

    tx.commit()
        .await
        .context("failed to commit create-allocation transaction")?;

    Ok((StatusCode::CREATED, Json(AllocationResponse::from(allocation))))
}

/// lists cash allocations with role-scoped visibility and pagination
pub async fn list_allocations(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ListAllocationsQuery>,
) -> Result<Json<PaginatedAllocationsResponse>, AppError> {
    let (limit, offset) = normalize_pagination(query.limit, query.offset)?;

    // OB users may only list their own allocation requests
    let requested_by_filter = if auth.role == UserRole::Ob {
        Some(auth.user_id)
    } else {
        query.requested_by
    };

    let total: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM cash_allocations
        WHERE ($1::approval_status IS NULL OR status = $1)
          AND ($2::allocation_period_type IS NULL OR period_type = $2)
          AND ($3::uuid IS NULL OR requested_by = $3)
        "#,
    )
    .bind(query.status)
    .bind(query.period_type)
    .bind(requested_by_filter)
    .fetch_one(&state.db)
    .await
    .context("failed to count cash allocations")?;

    let rows = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        SELECT
            id,
            requested_by,
            period_type,
            period_label,
            requested_amount,
            approved_amount,
            purpose,
            status,
            disbursed_by,
            disbursed_at,
            created_at,
            updated_at
        FROM cash_allocations
        WHERE ($1::approval_status IS NULL OR status = $1)
          AND ($2::allocation_period_type IS NULL OR period_type = $2)
          AND ($3::uuid IS NULL OR requested_by = $3)
        ORDER BY created_at DESC
        LIMIT $4 OFFSET $5
        "#,
    )
    .bind(query.status)
    .bind(query.period_type)
    .bind(requested_by_filter)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await
    .context("failed to list cash allocations")?;

    let items = rows.into_iter().map(AllocationResponse::from).collect();

    Ok(Json(PaginatedAllocationsResponse {
        items,
        total,
        limit,
        offset,
    }))
}

/// retrieves a single cash allocation along with its approval history
pub async fn get_allocation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
) -> Result<Json<AllocationDetailResponse>, AppError> {
    let allocation = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        SELECT
            id,
            requested_by,
            period_type,
            period_label,
            requested_amount,
            approved_amount,
            purpose,
            status,
            disbursed_by,
            disbursed_at,
            created_at,
            updated_at
        FROM cash_allocations
        WHERE id = $1
        "#,
    )
    .bind(allocation_id)
    .fetch_optional(&state.db)
    .await
    .context("failed to query cash allocation")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    if auth.role == UserRole::Ob && allocation.requested_by != auth.user_id {
        return Err(AppError::Forbidden(
            "insufficient permissions to access this cash allocation",
        ));
    }

    let approval_rows = sqlx::query_as::<_, ApprovalRow>(
        r#"
        SELECT id, allocation_id, approver_id, decision, note, decided_at
        FROM approvals
        WHERE allocation_id = $1
        ORDER BY decided_at ASC
        "#,
    )
    .bind(allocation_id)
    .fetch_all(&state.db)
    .await
    .context("failed to list allocation approvals")?;

    Ok(Json(AllocationDetailResponse {
        allocation: AllocationResponse::from(allocation),
        approvals: approval_rows
            .into_iter()
            .map(ApprovalResponse::from)
            .collect(),
    }))
}

/// approves or rejects a pending cash allocation (`hrd` or `admin`)
pub async fn decide_allocation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
    Json(payload): Json<DecideAllocationRequest>,
) -> Result<Json<DecisionResponse>, AppError> {
    auth.require_roles(&[UserRole::Hrd, UserRole::Admin])?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start decision transaction")?;

    let current = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT requested_by, requested_amount, approved_amount, status
        FROM cash_allocations
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(allocation_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to lock cash allocation for decision")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    if current.requested_by == auth.user_id {
        return Err(AppError::Forbidden(
            "cannot approve or reject your own cash allocation request",
        ));
    }

    if current.status != ApprovalStatus::Pending {
        return Err(AppError::Conflict(
            "only pending cash allocations can be decided".to_owned(),
        ));
    }

    let (next_status, approved_amount, note, audit_action) = match payload.decision {
        ApprovalDecision::Approved => {
            let amount =
                resolve_approved_amount(current.requested_amount, payload.approved_amount)?;
            let note = normalize_optional_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;
            (
                ApprovalStatus::Approved,
                Some(amount),
                note,
                "allocation.approve",
            )
        }
        ApprovalDecision::Rejected => {
            if payload.approved_amount.is_some() {
                return Err(AppError::Validation(
                    "approved_amount must not be provided when rejecting an allocation".to_owned(),
                ));
            }
            let reason = normalize_required_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;
            (
                ApprovalStatus::Rejected,
                None,
                Some(reason),
                "allocation.reject",
            )
        }
    };

    let now = time::now_utc();

    let updated = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        UPDATE cash_allocations
        SET status = $2, approved_amount = $3, updated_at = $4
        WHERE id = $1
        RETURNING
            id,
            requested_by,
            period_type,
            period_label,
            requested_amount,
            approved_amount,
            purpose,
            status,
            disbursed_by,
            disbursed_at,
            created_at,
            updated_at
        "#,
    )
    .bind(allocation_id)
    .bind(next_status)
    .bind(approved_amount)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to update cash allocation status")?;

    let approval = sqlx::query_as::<_, ApprovalRow>(
        r#"
        INSERT INTO approvals (allocation_id, approver_id, decision, note, decided_at)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, allocation_id, approver_id, decision, note, decided_at
        "#,
    )
    .bind(allocation_id)
    .bind(auth.user_id)
    .bind(next_status)
    .bind(&note)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to record approval decision")?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, $2, 'cash_allocation', $3, $4)
        "#,
    )
    .bind(auth.user_id)
    .bind(audit_action)
    .bind(allocation_id)
    .bind(json!({
        "approval_id": approval.id,
        "decision": next_status,
        "approved_amount": approved_amount,
        "note": note,
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write decision audit log")?;

    tx.commit()
        .await
        .context("failed to commit decision transaction")?;

    Ok(Json(DecisionResponse {
        allocation: AllocationResponse::from(updated),
        approval: ApprovalResponse::from(approval),
    }))
}

/// disburses an approved cash allocation (`finance` or `admin`)
pub async fn disburse_allocation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
    Json(payload): Json<DisburseAllocationRequest>,
) -> Result<Json<AllocationResponse>, AppError> {
    auth.require_roles(&[UserRole::Finance, UserRole::Admin])?;

    let note = normalize_optional_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start disbursement transaction")?;

    let current = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT requested_by, requested_amount, approved_amount, status
        FROM cash_allocations
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(allocation_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to lock cash allocation for disbursement")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    if current.requested_by == auth.user_id {
        return Err(AppError::Forbidden(
            "cannot disburse your own cash allocation request",
        ));
    }

    if current.status != ApprovalStatus::Approved {
        return Err(AppError::Conflict(
            "only approved cash allocations can be disbursed".to_owned(),
        ));
    }

    let approved_amount = current
        .approved_amount
        .filter(|amount| *amount > Decimal::ZERO)
        .ok_or_else(|| {
            AppError::Conflict("allocation has no positive approved amount to disburse".to_owned())
        })?;

    let now = time::now_utc();

    let updated = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        UPDATE cash_allocations
        SET status = $2, disbursed_by = $3, disbursed_at = $4, updated_at = $4
        WHERE id = $1
        RETURNING
            id,
            requested_by,
            period_type,
            period_label,
            requested_amount,
            approved_amount,
            purpose,
            status,
            disbursed_by,
            disbursed_at,
            created_at,
            updated_at
        "#,
    )
    .bind(allocation_id)
    .bind(ApprovalStatus::Disbursed)
    .bind(auth.user_id)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to disburse cash allocation")?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'allocation.disburse', 'cash_allocation', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(allocation_id)
    .bind(json!({
        "disbursed_amount": approved_amount,
        "note": note,
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write disbursement audit log")?;

    tx.commit()
        .await
        .context("failed to commit disbursement transaction")?;

    Ok(Json(AllocationResponse::from(updated)))
}