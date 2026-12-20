use anyhow::Context;
use sqlx::PgPool;
use tta_finance_api::auth::{model::UserRole, password::hash_password};
use uuid::Uuid;

struct SeedUser {
    full_name: &'static str,
    email: &'static str,
    password: &'static str,
    role: UserRole,
}

const DEV_USERS: &[SeedUser] = &[
    SeedUser {
        full_name: "Super Admin",
        email: "admin@tta.local",
        password: "password123",
        role: UserRole::Admin,
    },
    SeedUser {
        full_name: "Edward Baragas",
        email: "hrd@tta.local",
        password: "password123",
        role: UserRole::Hrd,
    },
    SeedUser {
        full_name: "Nisa",
        email: "finance@tta.local",
        password: "password123",
        role: UserRole::Finance,
    },
    SeedUser {
        full_name: "Sopian Hadi",
        email: "ob@tta.local",
        password: "password123",
        role: UserRole::Ob,
    },
    SeedUser {
        full_name: "Paino",
        email: "custodian@tta.local",
        password: "password123",
        role: UserRole::Custodian,
    },
];

pub async fn seed(db: &PgPool) -> anyhow::Result<()> {
    for user in DEV_USERS {
        let password_hash = hash_password(user.password.to_owned())
            .await
            .with_context(|| format!("failed to hash password for {}", user.email))?;

        let inserted_id: Option<Uuid> = sqlx::query_scalar(
            r#"
            INSERT INTO users (full_name, email, password_hash, role)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (email) DO NOTHING
            RETURNING id
            "#,
        )
        .bind(user.full_name)
        .bind(user.email)
        .bind(&password_hash)
        .bind(user.role)
        .fetch_optional(db)
        .await
        .with_context(|| format!("failed to seed user {}", user.email))?;

        match inserted_id {
            Some(id) => {
                tracing::info!(%id, email = user.email, role = ?user.role, "seeded user");
            }
            None => {
                tracing::info!(email = user.email, "skipped existing user");
            }
        }
    }

    Ok(())
}