use askama::Template;
use axum::extract::{Path, State};
use axum::response::{Html, IntoResponse, Response};

use crate::app::AppState;
use crate::db::DEFAULT_USER_ID;
use crate::grading::GradeResult;
use crate::lessons::loader::render_markdown;
use crate::lessons::{ExampleSpec, LessonAsset};
use crate::routes::{
    build_sidebar, is_unlocked, render_attempt_history, render_result, SidebarItem, HISTORY_LIMIT,
};

#[derive(Template)]
#[template(path = "lesson.html")]
struct LessonTemplate {
    items: Vec<SidebarItem>,
    slug: String,
    title: String,
    body_html: String,
    instructions_html: String,
    hints_html: Vec<String>,
    examples: Vec<ExampleSpec>,
    assets: Vec<LessonAsset>,
    starter: String,
    original_starter: String,
    unlocked: bool,
    tests_count: usize,
    /// Pre-rendered result fragment for the learner's latest submission.
    result_html: Option<String>,
    attempt_history_html: String,
}

/// Renders a single lesson page.
pub async fn show(State(state): State<AppState>, Path(slug): Path<String>) -> Response {
    let lesson = match state.curriculum.get(&slug) {
        Some(l) => l,
        None => return super::not_found(),
    };

    let progress = match state.db.progress_map(DEFAULT_USER_ID).await {
        Ok(p) => p,
        Err(e) => return super::internal_error(e),
    };

    let unlocked = is_unlocked(&state.curriculum, &progress, &slug);
    let items = build_sidebar(&state.curriculum, &progress, Some(&slug));

    // One bounded query provides both the latest submission and inline history.
    let history = match state
        .db
        .recent_submissions(DEFAULT_USER_ID, &slug, HISTORY_LIMIT)
        .await
    {
        Ok(history) => history,
        Err(e) => return super::internal_error(e),
    };
    let (starter, result_html) = match history.first() {
        Some(sub) => {
            let html = sub
                .result_json
                .as_deref()
                .and_then(|j| serde_json::from_str::<GradeResult>(j).ok())
                .and_then(|r| render_result(r).ok());
            (sub.source.clone(), html)
        }
        None => (lesson.task.starter.clone(), None),
    };
    let attempt_history_html = match render_attempt_history(&history, false) {
        Ok(html) => html,
        Err(e) => return super::internal_error(anyhow::anyhow!(e)),
    };

    let tpl = LessonTemplate {
        items,
        slug: lesson.slug.clone(),
        title: lesson.title().to_string(),
        body_html: lesson.body_html.clone(),
        instructions_html: render_markdown(&lesson.task.instructions),
        hints_html: lesson
            .task
            .hints
            .iter()
            .map(|hint| render_markdown(hint))
            .collect(),
        examples: lesson.task.examples.clone(),
        assets: lesson.assets.clone(),
        starter,
        original_starter: lesson.task.starter.clone(),
        unlocked,
        tests_count: lesson.task.tests.len(),
        result_html,
        attempt_history_html,
    };

    match tpl.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => super::internal_error(anyhow::anyhow!(e)),
    }
}
