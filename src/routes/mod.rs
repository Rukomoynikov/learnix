pub mod home;
pub mod lessons;
pub mod submissions;

use std::collections::HashMap;

use askama::Template;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};

use crate::db::LessonProgress;
use crate::grading::GradeResult;
use crate::lessons::Curriculum;

/// Standalone template for the grading result fragment (also embedded into the
/// lesson page). Rendered to a string so it can be reused both as an HTMX
/// response and as pre-rendered HTML on the lesson page.
#[derive(Template)]
#[template(path = "components/result.html")]
pub struct ResultTemplate {
    pub result: GradeResult,
}

/// Renders the result fragment to an HTML string.
pub fn render_result(result: GradeResult) -> Result<String, askama::Error> {
    ResultTemplate { result }.render()
}

/// Maps an internal error to a 500 response with a generic message.
pub fn internal_error(err: anyhow::Error) -> Response {
    tracing::error!("internal error: {err:#}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error").into_response()
}

/// A simple 404 response.
pub fn not_found() -> Response {
    (StatusCode::NOT_FOUND, Html("<h1>404 — lesson not found</h1>".to_string())).into_response()
}

/// One entry in the curriculum sidebar / table of contents.
pub struct SidebarItem {
    pub slug: String,
    pub order: u32,
    pub title: String,
    /// "completed" | "unlocked" | "locked"
    pub status: String,
    pub locked: bool,
    pub current: bool,
}

/// Computes the sidebar with sequential unlocking: chapter N is unlocked only
/// after chapter N-1 has been completed.
pub fn build_sidebar(
    curriculum: &Curriculum,
    progress: &HashMap<String, LessonProgress>,
    current_slug: Option<&str>,
) -> Vec<SidebarItem> {
    let mut items = Vec::with_capacity(curriculum.lessons.len());
    let mut prev_completed = true; // the first chapter is always unlocked
    for lesson in &curriculum.lessons {
        let completed = progress
            .get(&lesson.slug)
            .map(|p| p.status == "completed")
            .unwrap_or(false);
        let unlocked = prev_completed;
        let status = if completed {
            "completed"
        } else if unlocked {
            "unlocked"
        } else {
            "locked"
        };
        items.push(SidebarItem {
            slug: lesson.slug.clone(),
            order: lesson.order,
            title: lesson.title().to_string(),
            status: status.to_string(),
            locked: !unlocked,
            current: current_slug == Some(lesson.slug.as_str()),
        });
        prev_completed = completed;
    }
    items
}

/// Whether a lesson is unlocked given progress (sequential rule).
pub fn is_unlocked(
    curriculum: &Curriculum,
    progress: &HashMap<String, LessonProgress>,
    slug: &str,
) -> bool {
    match curriculum.index_of(slug) {
        None => false,
        Some(0) => true,
        Some(i) => {
            let prev = &curriculum.lessons[i - 1];
            progress
                .get(&prev.slug)
                .map(|p| p.status == "completed")
                .unwrap_or(false)
        }
    }
}
