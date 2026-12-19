use jiff::Timestamp;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "allocation_period_type", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum AllocationPeriodType {
    Daily,
    Weekly,
    Monthly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "approval_status", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Rejected,
    Disbursed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalDecision {
    Approved,
    Rejected,
}

impl From<ApprovalDecision> for ApprovalStatus {
    fn from(decision: ApprovalDecision) -> Self {
        match decision {
            ApprovalDecision::Approved => Self::Approved,
            ApprovalDecision::Rejected => Self::Rejected,
        }
    }
}

#[derive(Debug, FromRow)]
pub struct CashAllocationRow {
    pub id: Uuid,
    pub requested_by: Uuid,
    pub period_type: AllocationPeriodType,
    pub period_label: String,
    pub requested_amount: Decimal,
    pub approved_amount: Option<Decimal>,
    pub purpose: Option<String>,
    pub status: ApprovalStatus,
    pub disbursed_by: Option<Uuid>,
    pub disbursed_at: Option<jiff_sqlx::Timestamp>,
    pub created_at: jiff_sqlx::Timestamp,
    pub updated_at: jiff_sqlx::Timestamp,
}

#[derive(Debug, Serialize)]
pub struct AllocationResponse {
    pub id: Uuid,
    pub requested_by: Uuid,
    pub period_type: AllocationPeriodType,
    pub period_label: String,
    pub requested_amount: Decimal,
    pub approved_amount: Option<Decimal>,
    pub purpose: Option<String>,
    pub status: ApprovalStatus,
    pub disbursed_by: Option<Uuid>,
    pub disbursed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl From<CashAllocationRow> for AllocationResponse {
    fn from(row: CashAllocationRow) -> Self {
        Self {
            id: row.id,
            requested_by: row.requested_by,
            period_type: row.period_type,
            period_label: row.period_label,
            requested_amount: row.requested_amount,
            approved_amount: row.approved_amount,
            purpose: row.purpose,
            status: row.status,
            disbursed_by: row.disbursed_by,
            disbursed_at: row.disbursed_at.map(jiff_sqlx::Timestamp::to_jiff),
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        }
    }
}

#[derive(Debug, FromRow)]
pub struct ApprovalRow {
    pub id: Uuid,
    pub allocation_id: Uuid,
    pub approver_id: Uuid,
    pub decision: ApprovalStatus,
    pub note: Option<String>,
    pub decided_at: jiff_sqlx::Timestamp,
}

#[derive(Debug, Serialize)]
pub struct ApprovalResponse {
    pub id: Uuid,
    pub allocation_id: Uuid,
    pub approver_id: Uuid,
    pub decision: ApprovalStatus,
    pub note: Option<String>,
    pub decided_at: Timestamp,
}

impl From<ApprovalRow> for ApprovalResponse {
    fn from(row: ApprovalRow) -> Self {
        Self {
            id: row.id,
            allocation_id: row.allocation_id,
            approver_id: row.approver_id,
            decision: row.decision,
            note: row.note,
            decided_at: row.decided_at.to_jiff(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AllocationDetailResponse {
    #[serde(flatten)]
    pub allocation: AllocationResponse,
    pub approvals: Vec<ApprovalResponse>,
}

#[derive(Debug, Serialize)]
pub struct DecisionResponse {
    pub allocation: AllocationResponse,
    pub approval: ApprovalResponse,
}

#[derive(Debug, Serialize)]
pub struct PaginatedAllocationsResponse {
    pub items: Vec<AllocationResponse>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateAllocationRequest {
    pub period_type: AllocationPeriodType,
    pub period_label: Option<String>,
    pub requested_amount: Decimal,
    pub purpose: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListAllocationsQuery {
    pub status: Option<ApprovalStatus>,
    pub period_type: Option<AllocationPeriodType>,
    pub requested_by: Option<Uuid>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct DecideAllocationRequest {
    pub decision: ApprovalDecision,
    pub approved_amount: Option<Decimal>,
    pub note: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct DisburseAllocationRequest {
    #[serde(default)]
    pub note: Option<String>,
}