use axum::extract::{Path, State};
use axum::response::{Html, IntoResponse, Response};
use serde::Deserialize;

use crate::app::AppState;
use crate::db::DEFAULT_USER_ID;
use crate::grading::Grader;
use crate::routes::{is_unlocked, render_attempt_history, render_result, HISTORY_LIMIT};

#[derive(Deserialize)]
pub struct SubmitForm {
    pub source: String,
}

/// Handles a challenge submission: grades it in the sandbox, persists the
/// result + progress, and returns the result fragment (for HTMX swap).
pub async fn submit(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    axum::Form(form): axum::Form<SubmitForm>,
) -> Response {
    let lesson = match state.curriculum.get(&slug) {
        Some(l) => l,
        None => return super::not_found(),
    };

    let progress = match state.db.progress_map(DEFAULT_USER_ID).await {
        Ok(p) => p,
        Err(e) => return super::internal_error(e),
    };

    // Enforce sequential unlocking on the server side too, not just in the UI.
    if !is_unlocked(&state.curriculum, &progress, &slug) {
        return (
            axum::http::StatusCode::FORBIDDEN,
            Html("<div class=\"result status-internal_error\" id=\"result\">This chapter is locked.</div>".to_string()),
        )
            .into_response();
    }

    let grader = Grader::new(state.sandbox.as_ref());
    let result = grader
        .grade(&lesson.task, &form.source, &lesson.assets)
        .await;

    if let Err(e) = state
        .db
        .record_submission(DEFAULT_USER_ID, &slug, &form.source, &result)
        .await
    {
        return super::internal_error(e);
    }

    let result_html = match render_result(result) {
        Ok(html) => html,
        Err(e) => return super::internal_error(anyhow::anyhow!(e)),
    };
    let history = match state
        .db
        .recent_submissions(DEFAULT_USER_ID, &slug, HISTORY_LIMIT)
        .await
    {
        Ok(history) => history,
        Err(e) => return super::internal_error(e),
    };
    let history_html = match render_attempt_history(&history, true) {
        Ok(html) => html,
        Err(e) => return super::internal_error(anyhow::anyhow!(e)),
    };

    Html(format!("{result_html}{history_html}")).into_response()
}
