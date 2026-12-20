use anyhow::Context;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use jiff_sqlx::ToSqlx;
use rust_decimal::Decimal;
use serde_json::json;
use sqlx::{Executor, FromRow, PgConnection, Postgres};
use uuid::Uuid;

use crate::{
    allocations::{
        model::{
            AllocationDetailResponse, AllocationFlowType, AllocationItemResponse,
            AllocationItemRow, AllocationResponse, ApprovalDecision, ApprovalResponse, ApprovalRow,
            ApprovalStatus, CashAllocationRow, CreateAllocationRequest, DecideAllocationRequest,
            DecisionResponse, DisburseAllocationRequest, ListAllocationsQuery, OptionalNoteRequest,
            PaginatedAllocationsResponse, UpdateAllocationRequest,
        },
        validation::{
            MAX_NOTE_LEN, MAX_PERIOD_LABEL_LEN, MAX_PURPOSE_LEN, ValidatedAllocationItem,
            normalize_optional_text, normalize_pagination, normalize_required_text,
            resolve_approved_amount, resolve_period_label, validate_allocation_items,
            validate_positive_amount,
        },
    },
    auth::{extractor::AuthUser, model::UserRole},
    error::AppError,
    receipts::model::{ReceiptResponse, ReceiptRow},
    state::AppState,
    time,
};

#[derive(Debug, FromRow)]
struct AllocationLockRow {
    flow_type: AllocationFlowType,
    requested_by: Uuid,
    assigned_to: Uuid,
    custodian_id: Option<Uuid>,
    requested_amount: Decimal,
    approved_amount: Option<Decimal>,
    requires_hrd_approval: bool,
    status: ApprovalStatus,
    cash_handed_over_at: Option<jiff_sqlx::Timestamp>,
}

#[derive(Debug, FromRow)]
struct UserRoleCheckRow {
    role: UserRole,
    is_active: bool,
}

#[derive(Debug, FromRow)]
struct ReimbursementTotalsRow {
    tx_count: i64,
    total_out: Decimal,
    missing_receipt_count: i64,
}

/// Creates an allocation for Case 1 (`direct_topup`), Case 2 (`advance_request`), or Case 3 (`reimbursement`).
pub async fn create_allocation(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateAllocationRequest>,
) -> Result<(StatusCode, Json<AllocationDetailResponse>), AppError> {
    let office_date = time::current_office_date(&state.config.office_tz);
    let period_label =
        resolve_period_label(payload.period_label.as_deref(), payload.period_type, office_date)?;
    let purpose = normalize_optional_text(payload.purpose.as_deref(), "purpose", MAX_PURPOSE_LEN)?;

    let (
        assigned_to,
        custodian_id,
        requested_amount,
        approved_amount,
        initial_status,
        requires_hrd_approval,
        validated_items,
    ) = match payload.flow_type {
        AllocationFlowType::DirectTopup => {
            auth.require_roles(&[UserRole::Finance, UserRole::Admin])?;
            let ob_id = payload.assigned_to.ok_or_else(|| {
                AppError::Validation(
                    "assigned_to (OB user id) is required for direct_topup".to_owned(),
                )
            })?;
            let cust_id = payload.custodian_id.ok_or_else(|| {
                AppError::Validation("custodian_id is required for direct_topup".to_owned())
            })?;
            let amount = payload
                .requested_amount
                .ok_or_else(|| {
                    AppError::Validation("requested_amount is required for direct_topup".to_owned())
                })
                .and_then(|v| validate_positive_amount(v, "requested_amount"))?;

            if !payload.items.is_empty() {
                return Err(AppError::Validation(
                    "items should not be provided for direct_topup".to_owned(),
                ));
            }

            (
                ob_id,
                Some(cust_id),
                amount,
                Some(amount),
                ApprovalStatus::Approved,
                false,
                Vec::new(),
            )
        }
        AllocationFlowType::AdvanceRequest => {
            auth.require_roles(&[UserRole::Ob, UserRole::Admin])?;
            let ob_id = match auth.role {
                UserRole::Ob => auth.user_id,
                _ => payload.assigned_to.unwrap_or(auth.user_id),
            };
            let (items, items_total) = validate_allocation_items(&payload.items)?;
            if let Some(provided) = payload.requested_amount {
                let checked = validate_positive_amount(provided, "requested_amount")?;
                if checked != items_total {
                    return Err(AppError::Validation(format!(
                        "requested_amount ({checked}) must equal sum of items ({items_total})"
                    )));
                }
            }

            (
                ob_id,
                payload.custodian_id,
                items_total,
                None,
                ApprovalStatus::Pending,
                payload.requires_hrd_approval,
                items,
            )
        }
        AllocationFlowType::Reimbursement => {
            auth.require_roles(&[UserRole::Ob, UserRole::Custodian, UserRole::Admin])?;
            let ob_id = match auth.role {
                UserRole::Ob => auth.user_id,
                _ => payload.assigned_to.ok_or_else(|| {
                    AppError::Validation(
                        "assigned_to (OB user id) is required when custodian/admin submits reimbursement"
                            .to_owned(),
                    )
                })?,
            };
            let cust_id = match auth.role {
                UserRole::Custodian => Some(auth.user_id),
                _ => payload.custodian_id,
            };

            (
                ob_id,
                cust_id,
                Decimal::ZERO,
                None,
                ApprovalStatus::Pending,
                payload.requires_hrd_approval,
                Vec::new(),
            )
        }
    };

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start create-allocation transaction")?;

    ensure_user_has_role(&mut *tx, assigned_to, UserRole::Ob, "assigned_to").await?;
    if let Some(cust_id) = custodian_id {
        ensure_user_has_role(&mut *tx, cust_id, UserRole::Custodian, "custodian_id").await?;
    }

    let now = time::now_utc();
    let allocation = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        INSERT INTO cash_allocations (
            flow_type,
            requested_by,
            assigned_to,
            custodian_id,
            period_type,
            period_label,
            requested_amount,
            approved_amount,
            purpose,
            requires_hrd_approval,
            status,
            created_at,
            updated_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12)
        RETURNING
            id, flow_type, requested_by, assigned_to, custodian_id,
            period_type, period_label, requested_amount, approved_amount,
            purpose, requires_hrd_approval, hrd_acknowledged_by, hrd_acknowledged_at,
            status, disbursed_by, disbursed_at, cash_handed_over_by, cash_handed_over_at,
            created_at, updated_at
        "#,
    )
    .bind(payload.flow_type)
    .bind(auth.user_id)
    .bind(assigned_to)
    .bind(custodian_id)
    .bind(payload.period_type)
    .bind(&period_label)
    .bind(requested_amount)
    .bind(approved_amount)
    .bind(&purpose)
    .bind(requires_hrd_approval)
    .bind(initial_status)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to insert cash allocation")?;

    let inserted_items = insert_items(&mut tx, allocation.id, &validated_items).await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'allocation.create', 'cash_allocation', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(allocation.id)
    .bind(json!({
        "flow_type": allocation.flow_type,
        "assigned_to": allocation.assigned_to,
        "custodian_id": allocation.custodian_id,
        "period_type": allocation.period_type,
        "period_label": allocation.period_label,
        "requested_amount": allocation.requested_amount,
        "requires_hrd_approval": allocation.requires_hrd_approval,
        "item_count": inserted_items.len(),
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write allocation creation audit log")?;

    tx.commit()
        .await
        .context("failed to commit create-allocation transaction")?;

    Ok((
        StatusCode::CREATED,
        Json(AllocationDetailResponse {
            allocation: AllocationResponse::from(allocation),
            items: inserted_items
                .into_iter()
                .map(AllocationItemResponse::from)
                .collect(),
            approvals: Vec::new(),
            attachments: Vec::new(),
        }),
    ))
}

/// Revises a `pending` or `needs_revision` allocation (e.g., clarifying item usage/damage reasons).
pub async fn update_allocation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
    Json(payload): Json<UpdateAllocationRequest>,
) -> Result<Json<AllocationDetailResponse>, AppError> {
    auth.require_roles(&[UserRole::Ob, UserRole::Custodian, UserRole::Admin])?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start update-allocation transaction")?;

    let current = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT
            flow_type, requested_by, assigned_to, custodian_id,
            requested_amount, approved_amount, requires_hrd_approval,
            status, cash_handed_over_at
        FROM cash_allocations
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(allocation_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to lock cash allocation for update")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    match auth.role {
        UserRole::Ob
            if current.assigned_to != auth.user_id && current.requested_by != auth.user_id =>
        {
            return Err(AppError::Forbidden(
                "insufficient permissions to update this allocation",
            ));
        }
        UserRole::Custodian
            if current.custodian_id != Some(auth.user_id)
                && current.requested_by != auth.user_id =>
        {
            return Err(AppError::Forbidden(
                "insufficient permissions to update this allocation",
            ));
        }
        _ => {}
    }

    if !matches!(
        current.status,
        ApprovalStatus::Pending | ApprovalStatus::NeedsRevision
    ) {
        return Err(AppError::Conflict(
            "only pending or needs_revision allocations can be edited".to_owned(),
        ));
    }

    let next_period_label = match payload.period_label.as_deref() {
        Some(raw) => Some(normalize_required_text(
            Some(raw),
            "period_label",
            MAX_PERIOD_LABEL_LEN,
        )?),
        None => None,
    };

    let next_purpose = match payload.purpose.as_deref() {
        Some(raw) => normalize_optional_text(Some(raw), "purpose", MAX_PURPOSE_LEN)?,
        None => None,
    };

    if let Some(cust_id) = payload.custodian_id {
        ensure_user_has_role(&mut *tx, cust_id, UserRole::Custodian, "custodian_id").await?;
    }

    let mut next_requested_amount = current.requested_amount;
    if let Some(raw_items) = payload.items.as_deref() {
        if current.flow_type != AllocationFlowType::AdvanceRequest {
            return Err(AppError::Validation(
                "items can only be edited on advance_request allocations".to_owned(),
            ));
        }
        let (validated, total) = validate_allocation_items(raw_items)?;
        sqlx::query("DELETE FROM allocation_items WHERE allocation_id = $1")
            .bind(allocation_id)
            .execute(&mut *tx)
            .await
            .context("failed to replace allocation items")?;
        insert_items(&mut tx, allocation_id, &validated).await?;
        next_requested_amount = total;
    }

    let next_custodian = payload.custodian_id.or(current.custodian_id);
    let next_requires_hrd = payload
        .requires_hrd_approval
        .unwrap_or(current.requires_hrd_approval);
    let now = time::now_utc();

    let updated = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        UPDATE cash_allocations
        SET
            period_label = COALESCE($2, period_label),
            purpose = COALESCE($3, purpose),
            custodian_id = $4,
            requires_hrd_approval = $5,
            requested_amount = $6,
            status = $7,
            updated_at = $8
        WHERE id = $1
        RETURNING
            id, flow_type, requested_by, assigned_to, custodian_id,
            period_type, period_label, requested_amount, approved_amount,
            purpose, requires_hrd_approval, hrd_acknowledged_by, hrd_acknowledged_at,
            status, disbursed_by, disbursed_at, cash_handed_over_by, cash_handed_over_at,
            created_at, updated_at
        "#,
    )
    .bind(allocation_id)
    .bind(next_period_label)
    .bind(next_purpose)
    .bind(next_custodian)
    .bind(next_requires_hrd)
    .bind(next_requested_amount)
    .bind(ApprovalStatus::Pending)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to update cash allocation")?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'allocation.revise', 'cash_allocation', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(allocation_id)
    .bind(json!({
        "previous_status": current.status,
        "requested_amount": updated.requested_amount,
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write allocation revision audit log")?;

    let items = load_items(&mut *tx, allocation_id).await?;
    let approvals = load_approvals(&mut *tx, allocation_id).await?;
    let attachments = load_attachments(&mut *tx, allocation_id).await?;

    tx.commit()
        .await
        .context("failed to commit allocation update")?;

    Ok(Json(AllocationDetailResponse {
        allocation: AllocationResponse::from(updated),
        items: items.into_iter().map(AllocationItemResponse::from).collect(),
        approvals: approvals.into_iter().map(ApprovalResponse::from).collect(),
        attachments: attachments.into_iter().map(ReceiptResponse::from).collect(),
    }))
}

/// Lists cash allocations with role-scoped visibility and pagination.
pub async fn list_allocations(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(query): Query<ListAllocationsQuery>,
) -> Result<Json<PaginatedAllocationsResponse>, AppError> {
    let (limit, offset) = normalize_pagination(query.limit, query.offset)?;

    let (ob_scope, custodian_scope, assigned_filter, custodian_filter) = match auth.role {
        UserRole::Ob => (Some(auth.user_id), None, None, None),
        UserRole::Custodian => (None, Some(auth.user_id), None, None),
        _ => (None, None, query.assigned_to, query.custodian_id),
    };

    let total: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM cash_allocations
        WHERE ($1::text IS NULL OR flow_type = $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR period_type = $3)
          AND ($4::boolean IS NULL OR requires_hrd_approval = $4)
          AND ($5::uuid IS NULL OR assigned_to = $5)
          AND ($6::uuid IS NULL OR custodian_id = $6)
          AND ($7::uuid IS NULL OR assigned_to = $7 OR requested_by = $7)
          AND ($8::uuid IS NULL OR custodian_id = $8 OR requested_by = $8)
        "#,
    )
    .bind(query.flow_type)
    .bind(query.status)
    .bind(query.period_type)
    .bind(query.requires_hrd_approval)
    .bind(assigned_filter)
    .bind(custodian_filter)
    .bind(ob_scope)
    .bind(custodian_scope)
    .fetch_one(&state.db)
    .await
    .context("failed to count cash allocations")?;

    let rows = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        SELECT
            id, flow_type, requested_by, assigned_to, custodian_id,
            period_type, period_label, requested_amount, approved_amount,
            purpose, requires_hrd_approval, hrd_acknowledged_by, hrd_acknowledged_at,
            status, disbursed_by, disbursed_at, cash_handed_over_by, cash_handed_over_at,
            created_at, updated_at
        FROM cash_allocations
        WHERE ($1::text IS NULL OR flow_type = $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR period_type = $3)
          AND ($4::boolean IS NULL OR requires_hrd_approval = $4)
          AND ($5::uuid IS NULL OR assigned_to = $5)
          AND ($6::uuid IS NULL OR custodian_id = $6)
          AND ($7::uuid IS NULL OR assigned_to = $7 OR requested_by = $7)
          AND ($8::uuid IS NULL OR custodian_id = $8 OR requested_by = $8)
        ORDER BY created_at DESC
        LIMIT $9 OFFSET $10
        "#,
    )
    .bind(query.flow_type)
    .bind(query.status)
    .bind(query.period_type)
    .bind(query.requires_hrd_approval)
    .bind(assigned_filter)
    .bind(custodian_filter)
    .bind(ob_scope)
    .bind(custodian_scope)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await
    .context("failed to list cash allocations")?;

    Ok(Json(PaginatedAllocationsResponse {
        items: rows.into_iter().map(AllocationResponse::from).collect(),
        total,
        limit,
        offset,
    }))
}

/// Retrieves a single cash allocation with its item breakdown, approvals, and attachments.
pub async fn get_allocation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
) -> Result<Json<AllocationDetailResponse>, AppError> {
    let allocation = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        SELECT
            id, flow_type, requested_by, assigned_to, custodian_id,
            period_type, period_label, requested_amount, approved_amount,
            purpose, requires_hrd_approval, hrd_acknowledged_by, hrd_acknowledged_at,
            status, disbursed_by, disbursed_at, cash_handed_over_by, cash_handed_over_at,
            created_at, updated_at
        FROM cash_allocations
        WHERE id = $1
        "#,
    )
    .bind(allocation_id)
    .fetch_optional(&state.db)
    .await
    .context("failed to query cash allocation")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    match auth.role {
        UserRole::Ob
            if allocation.assigned_to != auth.user_id
                && allocation.requested_by != auth.user_id =>
        {
            return Err(AppError::Forbidden(
                "insufficient permissions to access this cash allocation",
            ));
        }
        UserRole::Custodian
            if allocation.custodian_id != Some(auth.user_id)
                && allocation.requested_by != auth.user_id =>
        {
            return Err(AppError::Forbidden(
                "insufficient permissions to access this cash allocation",
            ));
        }
        _ => {}
    }

    let items = load_items(&state.db, allocation_id).await?;
    let approvals = load_approvals(&state.db, allocation_id).await?;
    let attachments = load_attachments(&state.db, allocation_id).await?;

    Ok(Json(AllocationDetailResponse {
        allocation: AllocationResponse::from(allocation),
        items: items.into_iter().map(AllocationItemResponse::from).collect(),
        approvals: approvals.into_iter().map(ApprovalResponse::from).collect(),
        attachments: attachments.into_iter().map(ReceiptResponse::from).collect(),
    }))
}

/// Approves, rejects, or requests revision on a pending cash allocation.
///
/// - When `requires_hrd_approval = true`, only `hrd` or `admin` may approve/reject.
/// - When `requires_hrd_approval = false`, `finance`, `hrd`, or `admin` may approve/reject.
/// - Approval never disburses automatically; Finance must upload `transfer_proof` and call `/disburse`.
pub async fn decide_allocation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
    Json(payload): Json<DecideAllocationRequest>,
) -> Result<Json<DecisionResponse>, AppError> {
    auth.require_roles(&[UserRole::Finance, UserRole::Hrd, UserRole::Admin])?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start decision transaction")?;

    let current = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT
            flow_type, requested_by, assigned_to, custodian_id,
            requested_amount, approved_amount, requires_hrd_approval,
            status, cash_handed_over_at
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

    if current.requested_by == auth.user_id
        || current.assigned_to == auth.user_id
        || current.custodian_id == Some(auth.user_id)
    {
        return Err(AppError::Forbidden(
            "cannot decide on an allocation you are a party to",
        ));
    }

    if current.status != ApprovalStatus::Pending {
        return Err(AppError::Conflict(
            "only pending cash allocations can be decided".to_owned(),
        ));
    }

    if current.requires_hrd_approval
        && payload.decision != ApprovalDecision::NeedsRevision
        && !matches!(auth.role, UserRole::Hrd | UserRole::Admin)
    {
        return Err(AppError::Forbidden(
            "this allocation requires HRD approval before Finance can proceed",
        ));
    }

    let (next_status, approved_amount, requested_amount_sync, note, audit_action) =
        match payload.decision {
            ApprovalDecision::Approved => {
                let effective_requested = if current.flow_type == AllocationFlowType::Reimbursement
                {
                    let reimb = load_reimbursement_totals(&mut *tx, allocation_id).await?;
                    if reimb.tx_count == 0 || reimb.total_out <= Decimal::ZERO {
                        return Err(AppError::Conflict(
                            "reimbursement requires at least one expense transaction before approval"
                                .to_owned(),
                        ));
                    }
                    if reimb.missing_receipt_count > 0 {
                        return Err(AppError::Conflict(
                            "all reimbursement transactions must have at least one purchase receipt before approval"
                                .to_owned(),
                        ));
                    }
                    reimb.total_out
                } else {
                    current.requested_amount
                };

                let amount =
                    resolve_approved_amount(effective_requested, payload.approved_amount)?;
                let note = normalize_optional_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;
                (
                    ApprovalStatus::Approved,
                    Some(amount),
                    effective_requested,
                    note,
                    "allocation.approve",
                )
            }
            ApprovalDecision::Rejected => {
                if payload.approved_amount.is_some() {
                    return Err(AppError::Validation(
                        "approved_amount must not be provided when rejecting an allocation"
                            .to_owned(),
                    ));
                }
                let reason =
                    normalize_required_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;
                (
                    ApprovalStatus::Rejected,
                    None,
                    current.requested_amount,
                    Some(reason),
                    "allocation.reject",
                )
            }
            ApprovalDecision::NeedsRevision => {
                if payload.approved_amount.is_some() {
                    return Err(AppError::Validation(
                        "approved_amount must not be provided when requesting revision".to_owned(),
                    ));
                }
                let reason =
                    normalize_required_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;
                (
                    ApprovalStatus::NeedsRevision,
                    None,
                    current.requested_amount,
                    Some(reason),
                    "allocation.needs_revision",
                )
            }
        };

    let now = time::now_utc();
    let updated = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        UPDATE cash_allocations
        SET
            status = $2,
            requested_amount = $3,
            approved_amount = $4,
            updated_at = $5
        WHERE id = $1
        RETURNING
            id, flow_type, requested_by, assigned_to, custodian_id,
            period_type, period_label, requested_amount, approved_amount,
            purpose, requires_hrd_approval, hrd_acknowledged_by, hrd_acknowledged_at,
            status, disbursed_by, disbursed_at, cash_handed_over_by, cash_handed_over_at,
            created_at, updated_at
        "#,
    )
    .bind(allocation_id)
    .bind(next_status)
    .bind(requested_amount_sync)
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

/// Escalates a pending allocation so HRD approval becomes mandatory (`finance` or `admin`).
pub async fn escalate_to_hrd(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
    Json(payload): Json<OptionalNoteRequest>,
) -> Result<Json<AllocationResponse>, AppError> {
    auth.require_roles(&[UserRole::Finance, UserRole::Admin])?;
    let note = normalize_optional_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start escalate-hrd transaction")?;

    let current = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT
            flow_type, requested_by, assigned_to, custodian_id,
            requested_amount, approved_amount, requires_hrd_approval,
            status, cash_handed_over_at
        FROM cash_allocations
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(allocation_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to lock allocation for HRD escalation")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    if !matches!(
        current.status,
        ApprovalStatus::Pending | ApprovalStatus::NeedsRevision
    ) {
        return Err(AppError::Conflict(
            "only pending or needs_revision allocations can be escalated to HRD".to_owned(),
        ));
    }

    let now = time::now_utc();
    let updated = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        UPDATE cash_allocations
        SET requires_hrd_approval = TRUE, updated_at = $2
        WHERE id = $1
        RETURNING
            id, flow_type, requested_by, assigned_to, custodian_id,
            period_type, period_label, requested_amount, approved_amount,
            purpose, requires_hrd_approval, hrd_acknowledged_by, hrd_acknowledged_at,
            status, disbursed_by, disbursed_at, cash_handed_over_by, cash_handed_over_at,
            created_at, updated_at
        "#,
    )
    .bind(allocation_id)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to escalate allocation to HRD")?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'allocation.escalate_hrd', 'cash_allocation', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(allocation_id)
    .bind(json!({ "note": note }))
    .execute(&mut *tx)
    .await
    .context("failed to write escalate-hrd audit log")?;

    tx.commit()
        .await
        .context("failed to commit escalate-hrd transaction")?;

    Ok(Json(AllocationResponse::from(updated)))
}

/// Marks an allocation as acknowledged/reviewed by HRD (useful when HRD approval was optional).
pub async fn acknowledge_by_hrd(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
    Json(payload): Json<OptionalNoteRequest>,
) -> Result<Json<AllocationResponse>, AppError> {
    auth.require_roles(&[UserRole::Hrd, UserRole::Admin])?;
    let note = normalize_optional_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start hrd-acknowledge transaction")?;

    let now = time::now_utc();
    let updated = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        UPDATE cash_allocations
        SET hrd_acknowledged_by = $2, hrd_acknowledged_at = $3, updated_at = $3
        WHERE id = $1
        RETURNING
            id, flow_type, requested_by, assigned_to, custodian_id,
            period_type, period_label, requested_amount, approved_amount,
            purpose, requires_hrd_approval, hrd_acknowledged_by, hrd_acknowledged_at,
            status, disbursed_by, disbursed_at, cash_handed_over_by, cash_handed_over_at,
            created_at, updated_at
        "#,
    )
    .bind(allocation_id)
    .bind(auth.user_id)
    .bind(now.to_sqlx())
    .fetch_optional(&mut *tx)
    .await
    .context("failed to record HRD acknowledgement")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'allocation.hrd_acknowledge', 'cash_allocation', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(allocation_id)
    .bind(json!({ "note": note }))
    .execute(&mut *tx)
    .await
    .context("failed to write HRD acknowledgement audit log")?;

    tx.commit()
        .await
        .context("failed to commit HRD acknowledgement")?;

    Ok(Json(AllocationResponse::from(updated)))
}

/// Disburses an approved allocation to the Custodian (`finance` or `admin`).
///
/// Requires at least one `transfer_proof` attachment uploaded to this allocation first.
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
        SELECT
            flow_type, requested_by, assigned_to, custodian_id,
            requested_amount, approved_amount, requires_hrd_approval,
            status, cash_handed_over_at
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

    if current.assigned_to == auth.user_id
        || current.custodian_id == Some(auth.user_id)
        || (current.flow_type != AllocationFlowType::DirectTopup
            && current.requested_by == auth.user_id)
    {
        return Err(AppError::Forbidden(
            "cannot disburse funds to yourself or your own request",
        ));
    }

    if current.status != ApprovalStatus::Approved {
        return Err(AppError::Conflict(
            "only approved cash allocations can be disbursed".to_owned(),
        ));
    }

    let custodian_id = payload
        .custodian_id
        .or(current.custodian_id)
        .ok_or_else(|| {
            AppError::Validation("custodian_id is required to disburse funds".to_owned())
        })?;
    ensure_user_has_role(&mut *tx, custodian_id, UserRole::Custodian, "custodian_id").await?;

    let has_transfer_proof: bool = sqlx::query_scalar(
        r#"
        SELECT EXISTS(
            SELECT 1
            FROM receipts
            WHERE allocation_id = $1 AND kind = 'transfer_proof'
        )
        "#,
    )
    .bind(allocation_id)
    .fetch_one(&mut *tx)
    .await
    .context("failed to verify transfer proof attachment")?;

    if !has_transfer_proof {
        return Err(AppError::Conflict(
            "at least one transfer_proof attachment must be uploaded before disbursing".to_owned(),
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
        SET
            status = $2,
            custodian_id = $3,
            disbursed_by = $4,
            disbursed_at = $5,
            updated_at = $5
        WHERE id = $1
        RETURNING
            id, flow_type, requested_by, assigned_to, custodian_id,
            period_type, period_label, requested_amount, approved_amount,
            purpose, requires_hrd_approval, hrd_acknowledged_by, hrd_acknowledged_at,
            status, disbursed_by, disbursed_at, cash_handed_over_by, cash_handed_over_at,
            created_at, updated_at
        "#,
    )
    .bind(allocation_id)
    .bind(ApprovalStatus::Disbursed)
    .bind(custodian_id)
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
        "flow_type": updated.flow_type,
        "custodian_id": custodian_id,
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

/// Confirms that the Custodian has handed physical cash over to the assigned OB (`custodian` or `admin`).
pub async fn confirm_cash_handover(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(allocation_id): Path<Uuid>,
    Json(payload): Json<OptionalNoteRequest>,
) -> Result<Json<AllocationResponse>, AppError> {
    auth.require_roles(&[UserRole::Custodian, UserRole::Admin])?;
    let note = normalize_optional_text(payload.note.as_deref(), "note", MAX_NOTE_LEN)?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start cash-handover transaction")?;

    let current = sqlx::query_as::<_, AllocationLockRow>(
        r#"
        SELECT
            flow_type, requested_by, assigned_to, custodian_id,
            requested_amount, approved_amount, requires_hrd_approval,
            status, cash_handed_over_at
        FROM cash_allocations
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(allocation_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to lock cash allocation for handover")?
    .ok_or(AppError::NotFound("cash allocation not found"))?;

    if auth.role == UserRole::Custodian && current.custodian_id != Some(auth.user_id) {
        return Err(AppError::Forbidden(
            "only the assigned custodian can confirm cash handover",
        ));
    }

    if current.flow_type == AllocationFlowType::Reimbursement {
        return Err(AppError::Conflict(
            "cash handover is not applicable to reimbursement allocations".to_owned(),
        ));
    }

    if current.status != ApprovalStatus::Disbursed {
        return Err(AppError::Conflict(
            "allocation must be disbursed before confirming cash handover".to_owned(),
        ));
    }

    if current.cash_handed_over_at.is_some() {
        return Err(AppError::Conflict(
            "cash handover has already been confirmed".to_owned(),
        ));
    }

    let now = time::now_utc();
    let updated = sqlx::query_as::<_, CashAllocationRow>(
        r#"
        UPDATE cash_allocations
        SET cash_handed_over_by = $2, cash_handed_over_at = $3, updated_at = $3
        WHERE id = $1
        RETURNING
            id, flow_type, requested_by, assigned_to, custodian_id,
            period_type, period_label, requested_amount, approved_amount,
            purpose, requires_hrd_approval, hrd_acknowledged_by, hrd_acknowledged_at,
            status, disbursed_by, disbursed_at, cash_handed_over_by, cash_handed_over_at,
            created_at, updated_at
        "#,
    )
    .bind(allocation_id)
    .bind(auth.user_id)
    .bind(now.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to record cash handover")?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'allocation.handover_cash', 'cash_allocation', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(allocation_id)
    .bind(json!({
        "assigned_to": updated.assigned_to,
        "note": note,
    }))
    .execute(&mut *tx)
    .await
    .context("failed to write cash handover audit log")?;

    tx.commit()
        .await
        .context("failed to commit cash handover")?;

    Ok(Json(AllocationResponse::from(updated)))
}

async fn ensure_user_has_role<'e, E>(
    executor: E,
    user_id: Uuid,
    expected_role: UserRole,
    field: &str,
) -> Result<(), AppError>
where
    E: Executor<'e, Database = Postgres>,
{
    let user = sqlx::query_as::<_, UserRoleCheckRow>(
        r#"
        SELECT role, is_active
        FROM users
        WHERE id = $1
        "#,
    )
    .bind(user_id)
    .fetch_optional(executor)
    .await
    .context("failed to verify user role")?
    .ok_or_else(|| AppError::Validation(format!("{field} references a non-existent user")))?;

    if !user.is_active {
        return Err(AppError::Validation(format!(
            "{field} references an inactive user"
        )));
    }

    if user.role != expected_role {
        return Err(AppError::Validation(format!(
            "{field} must reference a user with role {expected_role:?}"
        )));
    }

    Ok(())
}

async fn insert_items(
    conn: &mut PgConnection,
    allocation_id: Uuid,
    items: &[ValidatedAllocationItem],
) -> Result<Vec<AllocationItemRow>, AppError> {
    let mut rows = Vec::with_capacity(items.len());
    for item in items {
        let row = sqlx::query_as::<_, AllocationItemRow>(
            r#"
            INSERT INTO allocation_items (
                allocation_id,
                item_name,
                quantity,
                estimated_amount,
                usage_purpose,
                is_replacement,
                damage_reason
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING
                id, allocation_id, item_name, quantity,
                estimated_amount, usage_purpose, is_replacement,
                damage_reason, created_at
            "#,
        )
        .bind(allocation_id)
        .bind(&item.item_name)
        .bind(item.quantity)
        .bind(item.estimated_amount)
        .bind(&item.usage_purpose)
        .bind(item.is_replacement)
        .bind(&item.damage_reason)
        .fetch_one(&mut *conn)
        .await
        .context("failed to insert allocation item")?;

        rows.push(row);
    }
    Ok(rows)
}

async fn load_items<'e, E>(
    executor: E,
    allocation_id: Uuid,
) -> Result<Vec<AllocationItemRow>, AppError>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, AllocationItemRow>(
        r#"
        SELECT
            id, allocation_id, item_name, quantity,
            estimated_amount, usage_purpose, is_replacement,
            damage_reason, created_at
        FROM allocation_items
        WHERE allocation_id = $1
        ORDER BY created_at ASC
        "#,
    )
    .bind(allocation_id)
    .fetch_all(executor)
    .await
    .context("failed to load allocation items")
    .map_err(AppError::Internal)
}

async fn load_approvals<'e, E>(
    executor: E,
    allocation_id: Uuid,
) -> Result<Vec<ApprovalRow>, AppError>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, ApprovalRow>(
        r#"
        SELECT id, allocation_id, approver_id, decision, note, decided_at
        FROM approvals
        WHERE allocation_id = $1
        ORDER BY decided_at ASC
        "#,
    )
    .bind(allocation_id)
    .fetch_all(executor)
    .await
    .context("failed to list allocation approvals")
    .map_err(AppError::Internal)
}

async fn load_attachments<'e, E>(
    executor: E,
    allocation_id: Uuid,
) -> Result<Vec<ReceiptRow>, AppError>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, ReceiptRow>(
        r#"
        SELECT
            id, transaction_id, allocation_id, kind, object_key,
            mime_type, size_bytes, sha256_hash, uploaded_by, created_at
        FROM receipts
        WHERE allocation_id = $1
        ORDER BY created_at ASC
        "#,
    )
    .bind(allocation_id)
    .fetch_all(executor)
    .await
    .context("failed to load allocation attachments")
    .map_err(AppError::Internal)
}

async fn load_reimbursement_totals<'e, E>(
    executor: E,
    allocation_id: Uuid,
) -> Result<ReimbursementTotalsRow, AppError>
where
    E: Executor<'e, Database = Postgres>,
{
    sqlx::query_as::<_, ReimbursementTotalsRow>(
        r#"
        SELECT
            COUNT(*) AS tx_count,
            COALESCE(SUM(t.amount), 0::numeric) AS total_out,
            COUNT(*) FILTER (
                WHERE NOT EXISTS (
                    SELECT 1
                    FROM receipts r
                    WHERE r.transaction_id = t.id AND r.kind = 'purchase_receipt'
                )
            ) AS missing_receipt_count
        FROM transactions t
        WHERE t.allocation_id = $1
          AND t.tx_type = 'out'
          AND t.status <> 'rejected'
        "#,
    )
    .bind(allocation_id)
    .fetch_one(executor)
    .await
    .context("failed to calculate reimbursement receipt totals")
    .map_err(AppError::Internal)
}