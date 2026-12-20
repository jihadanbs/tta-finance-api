mod users;

use std::{env, time::Duration};

use anyhow::{Context, bail};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    init_tracing();

    guard_non_production()?;

    let fresh = env::args().any(|arg| arg == "--fresh");

    let database_url =
        env::var("DATABASE_URL").context("DATABASE_URL must be set in environment or .env")?;

    let db = PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&database_url)
        .await
        .context("failed to connect to PostgreSQL")?;

    if fresh {
        tracing::warn!("--fresh detected: truncating all application tables");
        truncate_all_tables(&db).await?;
    }

    tracing::info!("running development database seeders");
    users::seed(&db).await?;
    tracing::info!("seeding completed successfully");

    db.close().await;
    Ok(())
}

async fn truncate_all_tables(db: &PgPool) -> anyhow::Result<()> {
    sqlx::query(
        r#"
        TRUNCATE TABLE
            audit_logs,
            receipts,
            transactions,
            approvals,
            allocation_items,
            cash_allocations,
            refresh_tokens,
            users
        RESTART IDENTITY CASCADE
        "#,
    )
    .execute(db)
    .await
    .context("failed to truncate application tables")?;

    Ok(())
}

fn guard_non_production() -> anyhow::Result<()> {
    let app_env = env::var("APP_ENV").unwrap_or_else(|_| "development".to_owned());
    if app_env.eq_ignore_ascii_case("production") || app_env.eq_ignore_ascii_case("prod") {
        bail!("refusing to run development seeder when APP_ENV={app_env}");
    }
    Ok(())
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("seed=info,tta_finance_api=info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}