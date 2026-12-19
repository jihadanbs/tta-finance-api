pub mod extractor;
pub mod handlers;
pub mod jwt;
pub mod model;
pub mod password;

use axum::{
    Router,
    routing::{get, post},
};

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/bootstrap", post(handlers::bootstrap_admin))
        .route("/login", post(handlers::login))
        .route("/refresh", post(handlers::refresh))
        .route("/logout", post(handlers::logout))
        .route("/me", get(handlers::me))
        .route("/users", post(handlers::create_user))
}