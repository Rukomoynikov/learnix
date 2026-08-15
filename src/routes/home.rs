use askama::Template;
use axum::extract::State;
use axum::response::{Html, IntoResponse, Response};

use crate::app::AppState;
use crate::db::DEFAULT_USER_ID;
use crate::routes::{build_sidebar, SidebarItem};

#[derive(Template)]
#[template(path = "home.html")]
struct HomeTemplate {
    items: Vec<SidebarItem>,
    completed: usize,
    total: usize,
    percent: u32,
}

/// The landing page: shows the whole curriculum and overall progress.
pub async fn index(State(state): State<AppState>) -> Response {
    let progress = match state.db.progress_map(DEFAULT_USER_ID).await {
        Ok(p) => p,
        Err(e) => return super::internal_error(e),
    };

    let items = build_sidebar(&state.curriculum, &progress, None);
    let total = items.len();
    let completed = items.iter().filter(|i| i.status == "completed").count();
    let percent = if total == 0 {
        0
    } else {
        (completed * 100 / total) as u32
    };

    let tpl = HomeTemplate {
        items,
        completed,
        total,
        percent,
    };
    match tpl.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => super::internal_error(anyhow::anyhow!(e)),
    }
}
