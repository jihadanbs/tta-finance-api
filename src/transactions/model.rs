use jiff::{Timestamp, civil::Date};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::receipts::model::ReceiptResponse;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum TransactionType {
    In,
    Out,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum TransactionStatus {
    Pending,
    Approved,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerificationDecision {
    Approved,
    Rejected,
}

impl From<VerificationDecision> for TransactionStatus {
    fn from(decision: VerificationDecision) -> Self {
        match decision {
            VerificationDecision::Approved => Self::Approved,
            VerificationDecision::Rejected => Self::Rejected,
        }
    }
}

#[derive(Debug, FromRow)]
pub struct TransactionRow {
    pub id: Uuid,
    pub allocation_id: Uuid,
    pub client_tx_id: Uuid,
    pub tx_type: TransactionType,
    pub category: String,
    pub amount: Decimal,
    pub description: Option<String>,
    pub tx_date: jiff_sqlx::Date,
    pub status: TransactionStatus,
    pub created_by: Uuid,
    pub verified_by: Option<Uuid>,
    pub verified_at: Option<jiff_sqlx::Timestamp>,
    pub created_at: jiff_sqlx::Timestamp,
    pub updated_at: jiff_sqlx::Timestamp,
}

#[derive(Debug, Serialize)]
pub struct TransactionResponse {
    pub id: Uuid,
    pub allocation_id: Uuid,
    pub client_tx_id: Uuid,
    pub tx_type: TransactionType,
    pub category: String,
    pub amount: Decimal,
    pub description: Option<String>,
    pub tx_date: Date,
    pub status: TransactionStatus,
    pub created_by: Uuid,
    pub verified_by: Option<Uuid>,
    pub verified_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl From<TransactionRow> for TransactionResponse {
    fn from(row: TransactionRow) -> Self {
        Self {
            id: row.id,
            allocation_id: row.allocation_id,
            client_tx_id: row.client_tx_id,
            tx_type: row.tx_type,
            category: row.category,
            amount: row.amount,
            description: row.description,
            tx_date: row.tx_date.to_jiff(),
            status: row.status,
            created_by: row.created_by,
            verified_by: row.verified_by,
            verified_at: row.verified_at.map(jiff_sqlx::Timestamp::to_jiff),
            created_at: row.created_at.to_jiff(),
            updated_at: row.updated_at.to_jiff(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TransactionDetailResponse {
    #[serde(flatten)]
    pub transaction: TransactionResponse,
    pub receipts: Vec<ReceiptResponse>,
}

#[derive(Debug, Serialize)]
pub struct PaginatedTransactionsResponse {
    pub items: Vec<TransactionResponse>,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
}

#[derive(Debug, Serialize)]
pub struct AllocationBalanceSummary {
    pub allocation_id: Uuid,
    pub disbursed_amount: Decimal,
    pub approved_in: Decimal,
    pub approved_out: Decimal,
    pub pending_in: Decimal,
    pub pending_out: Decimal,
    pub rejected_count: i64,
    pub confirmed_balance: Decimal,
    pub available_balance: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct CreateTransactionRequest {
    pub allocation_id: Uuid,
    pub client_tx_id: Uuid,
    pub tx_type: TransactionType,
    pub category: String,
    pub amount: Decimal,
    pub description: Option<String>,
    pub tx_date: Option<Date>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTransactionRequest {
    pub tx_type: Option<TransactionType>,
    pub category: Option<String>,
    pub amount: Option<Decimal>,
    pub description: Option<String>,
    pub tx_date: Option<Date>,
}

#[derive(Debug, Deserialize)]
pub struct VerifyTransactionRequest {
    pub decision: VerificationDecision,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListTransactionsQuery {
    pub allocation_id: Option<Uuid>,
    pub status: Option<TransactionStatus>,
    pub tx_type: Option<TransactionType>,
    pub date_from: Option<Date>,
    pub date_to: Option<Date>,
    pub created_by: Option<Uuid>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}