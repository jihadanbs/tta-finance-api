pub mod handlers;
pub mod model;
pub mod validation;

use axum::{
    Router,
    routing::{get, post},
};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/",
            get(handlers::list_transactions).post(handlers::create_transaction),
        )
        .route(
            "/allocations/{allocation_id}/summary",
            get(handlers::get_allocation_summary),
        )
        .route(
            "/{transaction_id}",
            get(handlers::get_transaction).patch(handlers::update_transaction),
        )
        .route("/{transaction_id}/verify", post(handlers::verify_transaction))
}