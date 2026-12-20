use anyhow::Context;
use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{auth::model::UserRole, error::AppError, state::AppState, time};
use crate::auth::permissions::Permission;

#[derive(Debug, Clone, Copy)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub role: UserRole,
}

#[derive(Debug, FromRow)]
struct ActiveSessionRow {
    role: UserRole,
    is_active: bool,
    expires_at: jiff_sqlx::Timestamp,
    revoked_at: Option<jiff_sqlx::Timestamp>,
}

impl AuthUser {
    pub fn require_roles(&self, allowed: &[UserRole]) -> Result<(), AppError> {
        if allowed.contains(&self.role) {
            Ok(())
        } else {
            Err(AppError::Forbidden(
                "insufficient permissions for this resource",
            ))
        }
    }

    pub fn require_permission(&self, permission: Permission) -> Result<(), AppError> {
        if self.role.has_permission(permission) {
            Ok(())
        } else {
            Err(AppError::Forbidden(
                "insufficient permissions for this resource",
            ))
        }
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or(AppError::Unauthorized("missing authorization header"))?;

        let token = auth_header
            .strip_prefix("Bearer ")
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .ok_or(AppError::Unauthorized("invalid authorization scheme"))?;

        let claims = state.jwt.verify_access_token(token)?;

        let session = sqlx::query_as::<_, ActiveSessionRow>(
            r#"
            SELECT u.role, u.is_active, rt.expires_at, rt.revoked_at
            FROM refresh_tokens rt
            INNER JOIN users u ON u.id = rt.user_id
            WHERE rt.id = $1 AND rt.user_id = $2
            "#,
        )
        .bind(claims.sid)
        .bind(claims.sub)
        .fetch_optional(&state.db)
        .await
        .context("failed to verify active session")?
        .ok_or(AppError::Unauthorized("session not found"))?;

        if session.revoked_at.is_some() || session.expires_at.to_jiff() <= time::now_utc() {
            return Err(AppError::Unauthorized("session has been revoked or expired"));
        }

        if !session.is_active {
            return Err(AppError::Unauthorized("account is inactive"));
        }

        Ok(Self {
            user_id: claims.sub,
            session_id: claims.sid,
            role: session.role,
        })
    }
}