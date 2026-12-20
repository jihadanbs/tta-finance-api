use jiff::Timestamp;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::receipts::model::ReceiptResponse;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum AllocationPeriodType {
    Daily,
    Weekly,
    Monthly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum AllocationFlowType {
    DirectTopup,
    AdvanceRequest,
    Reimbursement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    NeedsRevision,
    Approved,
    Rejected,
    Disbursed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Approved,
    Rejected,
    NeedsRevision,
}

impl From<ApprovalDecision> for ApprovalStatus {
    fn from(decision: ApprovalDecision) -> Self {
        match decision {
            ApprovalDecision::Approved => Self::Approved,
            ApprovalDecision::Rejected => Self::Rejected,
            ApprovalDecision::NeedsRevision => Self::NeedsRevision,
        }
    }
}

#[derive(Debug, FromRow)]
pub struct CashAllocationRow {
    pub id: Uuid,
    pub flow_type: AllocationFlowType,
    pub requested_by: Uuid,
    pub assigned_to: Uuid,
    pub custodian_id: Option<Uuid>,
    pub period_type: AllocationPeriodType,
    pub period_label: String,
    pub requested_amount: Decimal,
    pub approved_amount: Option<Decimal>,
    pub purpose: Option<String>,
    pub requires_hrd_approval: bool,
    pub hrd_acknowledged_by: Option<Uuid>,
    pub hrd_acknowledged_at: Option<jiff_sqlx::Timestamp>,
    pub status: ApprovalStatus,
    pub disbursed_by: Option<Uuid>,
    pub disbursed_at: Option<jiff_sqlx::Timestamp>,
    pub cash_handed_over_by: Option<Uuid>,
    pub cash_handed_over_at: Option<jiff_sqlx::Timestamp>,
    pub created_at: jiff_sqlx::Timestamp,
    pub updated_at: jiff_sqlx::Timestamp,
}

#[derive(Debug, Serialize)]
pub struct AllocationResponse {
    pub id: Uuid,
    pub flow_type: AllocationFlowType,
    pub requested_by: Uuid,
    pub assigned_to: Uuid,
    pub custodian_id: Option<Uuid>,
    pub period_type: AllocationPeriodType,
    pub period_label: String,
    pub requested_amount: Decimal,
    pub approved_amount: Option<Decimal>,
    pub purpose: Option<String>,
    pub requires_hrd_approval: bool,
    pub hrd_acknowledged_by: Option<Uuid>,
    pub hrd_acknowledged_at: Option<Timestamp>,
    pub status: ApprovalStatus,
    pub disbursed_by: Option<Uuid>,
    pub disbursed_at: Option<Timestamp>,
    pub cash_handed_over_by: Option<Uuid>,
    pub cash_handed_over_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl From<CashAllocationRow> for AllocationResponse {
    fn from(row: CashAllocationRow) -> Self {
        Self {
            id: row.id,
            flow_type: row.flow_type,
            requested_by: row.requested_by,
            assigned_to: row.assigned_to,
            custodian_id: row.custodian_id,
            period_type: row.period_type,
            period_label: row.period_label,
            requested_amount: row.requested_amount,
            approved_amount: row.approved_amount,
            purpose: row.purpose,
            requires_hrd_approval: row.requires_hrd_approval,
            hrd_acknowledged_by: row.hrd_acknowledged_by,
            hrd_acknowledged_at: row.hrd_acknowledged_at.map(jiff_sqlx::Timestamp::to_jiff),
            status: row.status,
            disbursed_by: row.disbursed_by,
            disbursed_at: row.disbursed_at.map(jiff_sqlx::Timestamp::to_jiff),
            cash_handed_over_by: row.cash_handed_over_by,
            cash_handed_over_at: row.cash_handed_over_at.map(jiff_sqlx::Timestamp::to_jiff),
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        }
    }
}

#[derive(Debug, FromRow)]
pub struct AllocationItemRow {
    pub id: Uuid,
    pub allocation_id: Uuid,
    pub item_name: String,
    pub quantity: i32,
    pub estimated_amount: Decimal,
    pub usage_purpose: String,
    pub is_replacement: bool,
    pub damage_reason: Option<String>,
    pub created_at: jiff_sqlx::Timestamp,
}

#[derive(Debug, Serialize)]
pub struct AllocationItemResponse {
    pub id: Uuid,
    pub allocation_id: Uuid,
    pub item_name: String,
    pub quantity: i32,
    pub estimated_amount: Decimal,
    pub usage_purpose: String,
    pub is_replacement: bool,
    pub damage_reason: Option<String>,
    pub created_at: Timestamp,
}

impl From<AllocationItemRow> for AllocationItemResponse {
    fn from(row: AllocationItemRow) -> Self {
        Self {
            id: row.id,
            allocation_id: row.allocation_id,
            item_name: row.item_name,
            quantity: row.quantity,
            estimated_amount: row.estimated_amount,
            usage_purpose: row.usage_purpose,
            is_replacement: row.is_replacement,
            damage_reason: row.damage_reason,
            created_at: row.created_at.to_jiff(),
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
    pub items: Vec<AllocationItemResponse>,
    pub approvals: Vec<ApprovalResponse>,
    pub attachments: Vec<ReceiptResponse>,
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
pub struct AllocationItemInput {
    pub item_name: String,
    pub quantity: i32,
    pub estimated_amount: Decimal,
    pub usage_purpose: String,
    #[serde(default)]
    pub is_replacement: bool,
    pub damage_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateAllocationRequest {
    #[serde(default = "default_flow_type")]
    pub flow_type: AllocationFlowType,
    pub period_type: AllocationPeriodType,
    pub period_label: Option<String>,
    pub assigned_to: Option<Uuid>,
    pub custodian_id: Option<Uuid>,
    pub requested_amount: Option<Decimal>,
    pub purpose: Option<String>,
    #[serde(default)]
    pub requires_hrd_approval: bool,
    #[serde(default)]
    pub items: Vec<AllocationItemInput>,
}

const fn default_flow_type() -> AllocationFlowType {
    AllocationFlowType::AdvanceRequest
}

#[derive(Debug, Deserialize)]
pub struct UpdateAllocationRequest {
    pub period_label: Option<String>,
    pub purpose: Option<String>,
    pub custodian_id: Option<Uuid>,
    pub requires_hrd_approval: Option<bool>,
    pub items: Option<Vec<AllocationItemInput>>,
}

#[derive(Debug, Deserialize)]
pub struct ListAllocationsQuery {
    pub flow_type: Option<AllocationFlowType>,
    pub status: Option<ApprovalStatus>,
    pub period_type: Option<AllocationPeriodType>,
    pub assigned_to: Option<Uuid>,
    pub custodian_id: Option<Uuid>,
    pub requires_hrd_approval: Option<bool>,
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
    pub custodian_id: Option<Uuid>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct OptionalNoteRequest {
    #[serde(default)]
    pub note: Option<String>,
}