pub mod handlers;
pub mod model;
pub mod signer;
pub mod storage;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{delete, get, post},
};

use crate::state::AppState;

const MULTIPART_OVERHEAD_BYTES: usize = 128 * 1024;

pub fn router(max_receipt_size_bytes: usize) -> Router<AppState> {
    let body_limit = max_receipt_size_bytes.saturating_add(MULTIPART_OVERHEAD_BYTES);

    Router::new()
        .route(
            "/transactions/{transaction_id}",
            get(handlers::list_transaction_receipts)
                .post(handlers::upload_receipt)
                .layer(DefaultBodyLimit::max(body_limit)),
        )
        .route(
            "/allocations/{allocation_id}",
            get(handlers::list_allocation_receipts)
                .post(handlers::upload_allocation_receipt)
                .layer(DefaultBodyLimit::max(body_limit)),
        )
        .route("/{receipt_id}/signed-url", post(handlers::create_signed_url))
        .route("/{receipt_id}", delete(handlers::delete_receipt))
        .route("/signed/{object_key}", get(handlers::serve_signed_receipt))
}