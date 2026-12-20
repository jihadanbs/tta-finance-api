use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::auth::permissions::Permission;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum UserRole {
    Ob,
    Custodian,
    Hrd,
    Finance,
    Admin,
}

#[derive(Debug, FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub full_name: String,
    pub email: String,
    pub password_hash: String,
    pub role: UserRole,
    pub is_active: bool,
    pub created_at: jiff_sqlx::Timestamp,
}

#[derive(Debug, Serialize)]
pub struct UserProfile {
    pub id: Uuid,
    pub full_name: String,
    pub email: String,
    pub role: UserRole,
    pub is_active: bool,
    pub permissions: Vec<Permission>,
    pub created_at: Timestamp,
}

impl From<UserRow> for UserProfile {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            full_name: row.full_name,
            email: row.email,
            role: row.role,
            is_active: row.is_active,
            permissions: row.role.permissions().to_vec(),
            created_at: row.created_at.to_jiff(),
        }
    }
}

#[derive(Debug, FromRow)]
pub struct UserDirectoryRow {
    pub id: Uuid,
    pub full_name: String,
    pub email: String,
    pub role: UserRole,
    pub is_active: bool,
    pub created_at: jiff_sqlx::Timestamp,
}

#[derive(Debug, Serialize)]
pub struct UserDirectoryItem {
    pub id: Uuid,
    pub full_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    pub role: UserRole,
    pub is_active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<Timestamp>,
}

impl UserDirectoryItem {
    #[must_use]
    pub fn from_row(row: UserDirectoryRow, include_admin_fields: bool) -> Self {
        Self {
            id: row.id,
            full_name: row.full_name,
            email: include_admin_fields.then_some(row.email),
            role: row.role,
            is_active: row.is_active,
            created_at: include_admin_fields.then(|| row.created_at.to_jiff()),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ListUsersQuery {
    pub role: Option<UserRole>,
    pub active_only: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct BootstrapAdminRequest {
    pub full_name: String,
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub full_name: String,
    pub email: String,
    pub password: String,
    pub role: UserRole,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Serialize)]
pub struct AuthTokensResponse {
    pub token_type: &'static str,
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: String,
    pub user: UserProfile,
}