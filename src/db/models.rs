use serde::Serialize;
use sqlx::FromRow;

/// A persisted submission attempt.
#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SubmissionRecord {
    pub id: String,
    pub user_id: String,
    pub lesson_id: String,
    pub source: String,
    pub status: String,
    pub passed: i64,
    pub stdout: Option<String>,
    pub stderr: Option<String>,
    pub result_json: Option<String>,
    pub duration_ms: i64,
    pub created_at: String,
}

/// Progress of a single user for a single lesson.
#[derive(Debug, Clone, FromRow, Serialize)]
pub struct LessonProgress {
    pub user_id: String,
    pub lesson_id: String,
    /// One of: locked | unlocked | completed
    pub status: String,
    pub attempt_count: i64,
    pub completed_at: Option<String>,
}
