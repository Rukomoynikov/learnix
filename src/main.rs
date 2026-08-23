mod app;
mod db;
mod examples;
mod grading;
mod lessons;
mod routes;
mod sandbox;

use std::sync::Arc;

use anyhow::{Context, Result};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

use crate::app::{build_router, AppState};
use crate::db::Db;
use crate::lessons::Curriculum;
use crate::sandbox::DockerSandbox;

/// Default pinned Nix image. Pin the digest as well in production so upstream
/// changes to nixpkgs can never silently change grading results.
const DEFAULT_NIX_IMAGE: &str = "ghcr.io/nixos/nix:2.35.2";

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "learnnix=info,tower_http=info".into()),
        )
        .with(fmt::layer())
        .init();

    let content_dir = std::env::var("CONTENT_DIR").unwrap_or_else(|_| "content".to_string());
    let database_url =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://learnnix.db".to_string());
    let nix_image = std::env::var("NIX_IMAGE").unwrap_or_else(|_| DEFAULT_NIX_IMAGE.to_string());
    let bind = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".to_string());

    // Fail fast: validate the whole curriculum at startup.
    let curriculum = Curriculum::load(&content_dir)
        .with_context(|| format!("loading curriculum from {content_dir}"))?;
    tracing::info!("loaded {} lessons", curriculum.lessons.len());

    let db = Db::connect(&database_url).await?;

    let state = AppState {
        curriculum: Arc::new(curriculum),
        db,
        sandbox: Arc::new(DockerSandbox::new(nix_image)),
    };

    let router = build_router(state);
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .with_context(|| format!("binding {bind}"))?;
    tracing::info!("listening on http://{bind}");
    axum::serve(listener, router).await?;
    Ok(())
}
