use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;

use crate::db::Db;
use crate::lessons::Curriculum;
use crate::routes;
use crate::sandbox::Sandbox;

/// Shared application state handed to every request handler.
#[derive(Clone)]
pub struct AppState {
    pub curriculum: Arc<Curriculum>,
    pub db: Db,
    pub sandbox: Arc<dyn Sandbox>,
}

/// Builds the Axum router: pages, the submit endpoint, and static assets.
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(routes::home::index))
        .route("/lessons/:slug", get(routes::lessons::show))
        .route(
            "/lessons/:slug/examples/:example_id/run",
            post(routes::examples::run),
        )
        .route("/lessons/:slug/submit", post(routes::submissions::submit))
        .nest_service("/static", ServeDir::new("static"))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
