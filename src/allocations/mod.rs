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
        .route("/{allocation_id}", get(handlers::get_allocation))
        .route("/{allocation_id}/decision", post(handlers::decide_allocation))
        .route(
            "/{allocation_id}/disburse",
            post(handlers::disburse_allocation),
        )
}