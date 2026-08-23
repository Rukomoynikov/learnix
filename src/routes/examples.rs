use askama::Template;
use axum::extract::{Path, State};
use axum::response::{Html, IntoResponse, Response};
use serde::Deserialize;

use crate::app::AppState;
use crate::db::DEFAULT_USER_ID;
use crate::examples::{self, ExampleRunResult};
use crate::routes::is_unlocked;

#[derive(Deserialize)]
pub struct RunExampleForm {
    pub source: String,
}

#[derive(Template)]
#[template(path = "components/example_result.html")]
struct ExampleResultTemplate {
    example_id: String,
    editor_id: String,
    result: ExampleRunResult,
}

/// Runs one editable lesson example without recording a submission or progress.
pub async fn run(
    State(state): State<AppState>,
    Path((slug, example_id)): Path<(String, String)>,
    axum::Form(form): axum::Form<RunExampleForm>,
) -> Response {
    let lesson = match state.curriculum.get(&slug) {
        Some(lesson) => lesson,
        None => return super::not_found(),
    };
    let example = match lesson
        .task
        .examples
        .iter()
        .find(|example| example.id == example_id)
    {
        Some(example) => example,
        None => return super::not_found(),
    };

    let progress = match state.db.progress_map(DEFAULT_USER_ID).await {
        Ok(progress) => progress,
        Err(error) => return super::internal_error(error),
    };
    if !is_unlocked(&state.curriculum, &progress, &slug) {
        return (axum::http::StatusCode::FORBIDDEN, "This chapter is locked.").into_response();
    }

    let result = examples::run(
        state.sandbox.as_ref(),
        example,
        &form.source,
        &lesson.assets,
    )
    .await;
    let template = ExampleResultTemplate {
        editor_id: format!("example-{}", example.id),
        example_id: example.id.clone(),
        result,
    };
    match template.render() {
        Ok(html) => Html(html).into_response(),
        Err(error) => super::internal_error(anyhow::anyhow!(error)),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use axum::http::StatusCode;
    use sqlx::SqlitePool;

    use super::*;
    use crate::db::Db;
    use crate::lessons::{
        Curriculum, ExampleKind, ExampleResultMode, ExampleSpec, Lesson, LessonAsset, TaskKind,
        TaskSpec,
    };
    use crate::sandbox::{Sandbox, SandboxOutput, SandboxRequest};

    #[derive(Default)]
    struct RecordingSandbox {
        requests: Mutex<Vec<SandboxRequest>>,
    }

    #[async_trait]
    impl Sandbox for RecordingSandbox {
        async fn run(&self, request: SandboxRequest) -> anyhow::Result<SandboxOutput> {
            self.requests.lock().unwrap().push(request);
            Ok(SandboxOutput {
                stdout: "__LEARNIX_EXAMPLE_RESULT__\n/nix/store/example\nhello\n".into(),
                stderr: String::new(),
                exit_code: Some(0),
                timed_out: false,
                duration_ms: 9,
            })
        }
    }

    fn lesson(slug: &str, order: u32) -> Lesson {
        Lesson {
            slug: slug.into(),
            order,
            body_html: String::new(),
            task: TaskSpec {
                id: format!("task-{order}"),
                title: format!("Lesson {order}"),
                kind: TaskKind::NixBuild,
                instructions: String::new(),
                starter: String::new(),
                hints: Vec::new(),
                examples: vec![ExampleSpec {
                    id: "demo".into(),
                    title: "Demo".into(),
                    description: String::new(),
                    kind: ExampleKind::NixBuild,
                    source: "original".into(),
                    result: ExampleResultMode::Run,
                    result_path: "bin/demo".into(),
                    timeout_seconds: Some(10),
                }],
                timeout_seconds: 10,
                tests: Vec::new(),
            },
            assets: vec![LessonAsset {
                path: "src/demo.sh".into(),
                contents: "echo hello".into(),
            }],
        }
    }

    async fn state(
        pool: SqlitePool,
        lessons: Vec<Lesson>,
        sandbox: Arc<RecordingSandbox>,
    ) -> AppState {
        sqlx::query("INSERT INTO users (id, email) VALUES (?, ?)")
            .bind(DEFAULT_USER_ID)
            .bind("learner@example.com")
            .execute(&pool)
            .await
            .unwrap();
        AppState {
            curriculum: Arc::new(Curriculum { lessons }),
            db: Db { pool },
            sandbox,
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn run_forwards_source_and_assets_without_persisting(pool: SqlitePool) {
        let sandbox = Arc::new(RecordingSandbox::default());
        let state = state(pool, vec![lesson("01-first", 1)], sandbox.clone()).await;
        let response = run(
            State(state.clone()),
            Path(("01-first".into(), "demo".into())),
            axum::Form(RunExampleForm {
                source: "learner edit".into(),
            }),
        )
        .await;

        assert_eq!(response.status(), StatusCode::OK);
        {
            let requests = sandbox.requests.lock().unwrap();
            assert_eq!(requests.len(), 1);
            assert!(requests[0]
                .files
                .iter()
                .any(|file| file == &("example.nix".into(), "learner edit".into())));
            assert!(requests[0].files.iter().any(|file| file.0 == "src/demo.sh"));
        }

        let submissions: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM submissions")
            .fetch_one(&state.db.pool)
            .await
            .unwrap();
        let progress: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM lesson_progress")
            .fetch_one(&state.db.pool)
            .await
            .unwrap();
        assert_eq!(submissions.0, 0);
        assert_eq!(progress.0, 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn rejects_unknown_and_locked_examples(pool: SqlitePool) {
        let sandbox = Arc::new(RecordingSandbox::default());
        let state = state(
            pool,
            vec![lesson("01-first", 1), lesson("02-second", 2)],
            sandbox.clone(),
        )
        .await;

        let missing_lesson = run(
            State(state.clone()),
            Path(("99-missing".into(), "demo".into())),
            axum::Form(RunExampleForm {
                source: "anything".into(),
            }),
        )
        .await;
        assert_eq!(missing_lesson.status(), StatusCode::NOT_FOUND);

        let missing = run(
            State(state.clone()),
            Path(("01-first".into(), "missing".into())),
            axum::Form(RunExampleForm {
                source: "anything".into(),
            }),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);

        let locked = run(
            State(state),
            Path(("02-second".into(), "demo".into())),
            axum::Form(RunExampleForm {
                source: "anything".into(),
            }),
        )
        .await;
        assert_eq!(locked.status(), StatusCode::FORBIDDEN);
        assert!(sandbox.requests.lock().unwrap().is_empty());
    }
}
