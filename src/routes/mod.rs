mod health;

use axum::{
    Router,
    http::{Method, header},
    routing::get,
};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::{allocations, auth, receipts, state::AppState, transactions};

pub fn build_router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(state.config.allowed_origins.clone())
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]);

    let receipts_router = receipts::router(state.config.max_receipt_size_bytes);

    Router::new()
        .route("/health", get(health::check))
        .nest("/api/v1/auth", auth::router())
        .nest("/api/v1/allocations", allocations::router())
        .nest("/api/v1/transactions", transactions::router())
        .nest("/api/v1/receipts", receipts_router)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}