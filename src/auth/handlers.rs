use anyhow::Context;
use axum::{Json, extract::State, http::StatusCode};
use jiff_sqlx::ToSqlx;
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::{
    auth::{
        extractor::AuthUser,
        jwt::{generate_refresh_token, hash_refresh_token},
        model::{
            AuthTokensResponse, BootstrapAdminRequest, CreateUserRequest, LoginRequest, RefreshRequest, UserProfile, UserRole, UserRow,
        },
        password::{dummy_verify, hash_password, validate_password_strength, verify_password},
    },
    error::{AppError, is_unique_violation},
    state::AppState,
    time,
};

#[derive(Debug, FromRow)]
struct RefreshTokenRow {
    id: Uuid,
    user_id: Uuid,
    expires_at: jiff_sqlx::Timestamp,
    revoked_at: Option<jiff_sqlx::Timestamp>,
}

/// one time bootstrap endpoint to create the very first admin account when no users exist
pub async fn bootstrap_admin(
    State(state): State<AppState>,
    Json(payload): Json<BootstrapAdminRequest>,
) -> Result<(StatusCode, Json<UserProfile>), AppError> {
    let full_name = normalize_full_name(&payload.full_name)?;
    let email = normalize_email(&payload.email)?;
    validate_password_strength(&payload.password)?;

    let password_hash = hash_password(payload.password).await?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start bootstrap transaction")?;

    // prevent concurrent bootstrap race conditions
    sqlx::query("LOCK TABLE users IN EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await
        .context("failed to lock users table")?;

    let has_users: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users)")
        .fetch_one(&mut *tx)
        .await
        .context("failed to check existing users")?;

    if has_users {
        return Err(AppError::Forbidden(
            "system has already been bootstrapped",
        ));
    }

    let user = sqlx::query_as::<_, UserRow>(
        r#"
        INSERT INTO users (full_name, email, password_hash, role)
        VALUES ($1, $2, $3, $4)
        RETURNING id, full_name, email, password_hash, role, is_active, created_at
        "#,
    )
    .bind(&full_name)
    .bind(&email)
    .bind(&password_hash)
    .bind(UserRole::Admin)
    .fetch_one(&mut *tx)
    .await
    .context("failed to insert bootstrap admin")?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'auth.bootstrap_admin', 'user', $1, $2)
        "#,
    )
    .bind(user.id)
    .bind(json!({ "role": user.role }))
    .execute(&mut *tx)
    .await
    .context("failed to write bootstrap audit log")?;

    tx.commit()
        .await
        .context("failed to commit bootstrap transaction")?;

    Ok((StatusCode::CREATED, Json(UserProfile::from(user))))
}

/// admin only endpoint for provisioning OB, HRD, Finance, or Admin accounts
pub async fn create_user(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(payload): Json<CreateUserRequest>,
) -> Result<(StatusCode, Json<UserProfile>), AppError> {
    auth.require_roles(&[UserRole::Admin])?;

    let full_name = normalize_full_name(&payload.full_name)?;
    let email = normalize_email(&payload.email)?;
    validate_password_strength(&payload.password)?;

    let password_hash = hash_password(payload.password).await?;

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start create-user transaction")?;

    let user_result = sqlx::query_as::<_, UserRow>(
        r#"
        INSERT INTO users (full_name, email, password_hash, role)
        VALUES ($1, $2, $3, $4)
        RETURNING id, full_name, email, password_hash, role, is_active, created_at
        "#,
    )
    .bind(&full_name)
    .bind(&email)
    .bind(&password_hash)
    .bind(payload.role)
    .fetch_one(&mut *tx)
    .await;

    let user = match user_result {
        Ok(row) => row,
        Err(err) if is_unique_violation(&err) => {
            return Err(AppError::Conflict("email is already registered".to_owned()));
        }
        Err(err) => return Err(AppError::Internal(err.into())),
    };

    sqlx::query(
        r#"
        INSERT INTO audit_logs (actor_id, action, entity_type, entity_id, metadata)
        VALUES ($1, 'auth.create_user', 'user', $2, $3)
        "#,
    )
    .bind(auth.user_id)
    .bind(user.id)
    .bind(json!({ "role": user.role }))
    .execute(&mut *tx)
    .await
    .context("failed to write create-user audit log")?;

    tx.commit()
        .await
        .context("failed to commit create-user transaction")?;

    Ok((StatusCode::CREATED, Json(UserProfile::from(user))))
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<AuthTokensResponse>, AppError> {
    let email = normalize_email(&payload.email)?;
    if payload.password.is_empty() {
        return Err(AppError::Unauthorized("invalid email or password"));
    }

    let user = sqlx::query_as::<_, UserRow>(
        r#"
        SELECT id, full_name, email, password_hash, role, is_active, created_at
        FROM users
        WHERE email = $1
        "#,
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await
    .context("failed to query user by email")?;

    let Some(user) = user else {
        dummy_verify(payload.password).await;
        return Err(AppError::Unauthorized("invalid email or password"));
    };

    let valid = verify_password(payload.password, user.password_hash.clone()).await?;
    if !valid || !user.is_active {
        return Err(AppError::Unauthorized("invalid email or password"));
    }

    let now = time::now_utc();
    let expires_at = time::expires_after(now, state.config.jwt_refresh_ttl)?;
    let raw_refresh = generate_refresh_token();
    let refresh_hash = hash_refresh_token(&raw_refresh);

    let session_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO refresh_tokens (user_id, token_hash, expires_at)
        VALUES ($1, $2, $3)
        RETURNING id
        "#,
    )
    .bind(user.id)
    .bind(&refresh_hash)
    .bind(expires_at.to_sqlx())
    .fetch_one(&state.db)
    .await
    .context("failed to persist refresh token")?;

    let access_token = state.jwt.issue_access_token(user.id, session_id, user.role)?;

    Ok(Json(AuthTokensResponse {
        token_type: "Bearer",
        access_token,
        expires_in: state.jwt.access_ttl_secs(),
        refresh_token: raw_refresh,
        user: UserProfile::from(user),
    }))
}

pub async fn refresh(
    State(state): State<AppState>,
    Json(payload): Json<RefreshRequest>,
) -> Result<Json<AuthTokensResponse>, AppError> {
    let raw_token = payload.refresh_token.trim();
    if raw_token.is_empty() {
        return Err(AppError::Unauthorized("invalid refresh token"));
    }

    let token_hash = hash_refresh_token(raw_token);
    let now = time::now_utc();

    let mut tx = state
        .db
        .begin()
        .await
        .context("failed to start refresh transaction")?;

    let stored = sqlx::query_as::<_, RefreshTokenRow>(
        r#"
        SELECT id, user_id, expires_at, revoked_at
        FROM refresh_tokens
        WHERE token_hash = $1
        FOR UPDATE
        "#,
    )
    .bind(&token_hash)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to load refresh token")?
    .ok_or(AppError::Unauthorized("invalid refresh token"))?;

    // refresh token reuse detection: revoke every active session for this user
    if stored.revoked_at.is_some() {
        tracing::warn!(
            user_id = %stored.user_id,
            token_id = %stored.id,
            "refresh token reuse detected; revoking all active sessions"
        );

        sqlx::query(
            r#"
            UPDATE refresh_tokens
            SET revoked_at = $2
            WHERE user_id = $1 AND revoked_at IS NULL
            "#,
        )
        .bind(stored.user_id)
        .bind(now.to_sqlx())
        .execute(&mut *tx)
        .await
        .context("failed to revoke user sessions on token reuse")?;

        tx.commit()
            .await
            .context("failed to commit reuse revocation")?;

        return Err(AppError::Unauthorized("refresh token has been revoked"));
    }

    if stored.expires_at.to_jiff() <= now {
        sqlx::query("UPDATE refresh_tokens SET revoked_at = $2 WHERE id = $1")
            .bind(stored.id)
            .bind(now.to_sqlx())
            .execute(&mut *tx)
            .await
            .context("failed to revoke expired refresh token")?;

        tx.commit()
            .await
            .context("failed to commit expired token revocation")?;

        return Err(AppError::Unauthorized("refresh token has expired"));
    }

    let user = sqlx::query_as::<_, UserRow>(
        r#"
        SELECT id, full_name, email, password_hash, role, is_active, created_at
        FROM users
        WHERE id = $1
        "#,
    )
    .bind(stored.user_id)
    .fetch_optional(&mut *tx)
    .await
    .context("failed to load user for refresh")?
    .ok_or(AppError::Unauthorized("account not found"))?;

    if !user.is_active {
        return Err(AppError::Unauthorized("account is inactive"));
    }

    sqlx::query("UPDATE refresh_tokens SET revoked_at = $2 WHERE id = $1")
        .bind(stored.id)
        .bind(now.to_sqlx())
        .execute(&mut *tx)
        .await
        .context("failed to mark old refresh token as revoked")?;

    let new_raw_refresh = generate_refresh_token();
    let new_refresh_hash = hash_refresh_token(&new_raw_refresh);
    let new_expires_at = time::expires_after(now, state.config.jwt_refresh_ttl)?;

    let new_session_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO refresh_tokens (user_id, token_hash, expires_at)
        VALUES ($1, $2, $3)
        RETURNING id
        "#,
    )
    .bind(user.id)
    .bind(&new_refresh_hash)
    .bind(new_expires_at.to_sqlx())
    .fetch_one(&mut *tx)
    .await
    .context("failed to insert rotated refresh token")?;

    let access_token = state
        .jwt
        .issue_access_token(user.id, new_session_id, user.role)?;

    tx.commit()
        .await
        .context("failed to commit refresh rotation")?;

    Ok(Json(AuthTokensResponse {
        token_type: "Bearer",
        access_token,
        expires_in: state.jwt.access_ttl_secs(),
        refresh_token: new_raw_refresh,
        user: UserProfile::from(user),
    }))
}

pub async fn logout(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<StatusCode, AppError> {
    let now = time::now_utc();

    sqlx::query(
        r#"
        UPDATE refresh_tokens
        SET revoked_at = $2
        WHERE id = $1 AND revoked_at IS NULL
        "#,
    )
    .bind(auth.session_id)
    .bind(now.to_sqlx())
    .execute(&state.db)
    .await
    .context("failed to revoke session on logout")?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn me(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<UserProfile>, AppError> {
    let user = sqlx::query_as::<_, UserRow>(
        r#"
        SELECT id, full_name, email, password_hash, role, is_active, created_at
        FROM users
        WHERE id = $1
        "#,
    )
    .bind(auth.user_id)
    .fetch_optional(&state.db)
    .await
    .context("failed to fetch authenticated user profile")?
    .ok_or(AppError::Unauthorized("account not found"))?;

    if !user.is_active {
        return Err(AppError::Unauthorized("account is inactive"));
    }

    Ok(Json(UserProfile::from(user)))
}

fn normalize_full_name(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.len() < 2 || trimmed.len() > 120 {
        return Err(AppError::Validation(
            "full name must be between 2 and 120 characters".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

fn normalize_email(raw: &str) -> Result<String, AppError> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.len() < 5
        || normalized.len() > 160
        || !normalized.contains('@')
        || normalized.starts_with('@')
        || normalized.ends_with('@')
    {
        return Err(AppError::Validation(
            "email must be a valid email address".to_owned(),
        ));
    }
    Ok(normalized)
}