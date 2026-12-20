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
            get(handlers::list_allocations).post(handlers::create_allocation),
        )
        .route(
            "/{allocation_id}",
            get(handlers::get_allocation).patch(handlers::update_allocation),
        )
        .route("/{allocation_id}/decision", post(handlers::decide_allocation))
        .route(
            "/{allocation_id}/escalate-hrd",
            post(handlers::escalate_to_hrd),
        )
        .route(
            "/{allocation_id}/acknowledge",
            post(handlers::acknowledge_by_hrd),
        )
        .route(
            "/{allocation_id}/disburse",
            post(handlers::disburse_allocation),
        )
        .route(
            "/{allocation_id}/handover",
            post(handlers::confirm_cash_handover),
        )
}