pub mod models;

use std::collections::HashMap;
use std::str::FromStr;

use anyhow::{Context, Result};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use uuid::Uuid;

pub use models::{LessonProgress, SubmissionRecord};

use crate::grading::GradeResult;

/// The single MVP user id. Authentication is a later milestone; for now every
/// visitor shares one seeded account so the learning loop works end to end.
pub const DEFAULT_USER_ID: &str = "00000000-0000-0000-0000-000000000001";

/// Thin wrapper around the SQLite connection pool with all the queries the app
/// needs. Only user state is stored here — lessons remain files on disk.
#[derive(Clone)]
pub struct Db {
    pub pool: SqlitePool,
}

impl Db {
    /// Connects to `database_url` (creating the file if missing) and runs
    /// migrations.
    pub async fn connect(database_url: &str) -> Result<Db> {
        let options = SqliteConnectOptions::from_str(database_url)
            .with_context(|| format!("invalid database url {database_url}"))?
            .create_if_missing(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await
            .context("connecting to sqlite")?;

        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .context("running migrations")?;

        let db = Db { pool };
        db.ensure_default_user().await?;
        Ok(db)
    }

    async fn ensure_default_user(&self) -> Result<()> {
        sqlx::query("INSERT OR IGNORE INTO users (id, email) VALUES (?, ?)")
            .bind(DEFAULT_USER_ID)
            .bind("learner@example.com")
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Returns a map lesson_id -> progress for a user.
    pub async fn progress_map(&self, user_id: &str) -> Result<HashMap<String, LessonProgress>> {
        let rows: Vec<LessonProgress> =
            sqlx::query_as("SELECT * FROM lesson_progress WHERE user_id = ?")
                .bind(user_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows.into_iter().map(|p| (p.lesson_id.clone(), p)).collect())
    }

    /// Persists a submission and updates progress. Returns the new submission id.
    pub async fn record_submission(
        &self,
        user_id: &str,
        lesson_id: &str,
        source: &str,
        result: &GradeResult,
    ) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        let result_json = serde_json::to_string(result).ok();

        sqlx::query(
            "INSERT INTO submissions \
             (id, user_id, lesson_id, source, status, passed, result_json, duration_ms) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(user_id)
        .bind(lesson_id)
        .bind(source)
        .bind(result.status.as_str())
        .bind(result.passed as i64)
        .bind(result_json)
        .bind(result.duration_ms as i64)
        .execute(&self.pool)
        .await?;

        // Upsert progress: bump attempt count and mark completed when passed.
        let now_completed = if result.passed {
            "completed"
        } else {
            "unlocked"
        };
        sqlx::query(
            "INSERT INTO lesson_progress (user_id, lesson_id, status, attempt_count, completed_at) \
             VALUES (?, ?, ?, 1, CASE WHEN ? = 'completed' THEN datetime('now') ELSE NULL END) \
             ON CONFLICT(user_id, lesson_id) DO UPDATE SET \
               attempt_count = attempt_count + 1, \
               status = CASE WHEN excluded.status = 'completed' OR lesson_progress.status = 'completed' \
                             THEN 'completed' ELSE lesson_progress.status END, \
               completed_at = CASE WHEN excluded.status = 'completed' AND lesson_progress.completed_at IS NULL \
                                   THEN datetime('now') ELSE lesson_progress.completed_at END",
        )
        .bind(user_id)
        .bind(lesson_id)
        .bind(now_completed)
        .bind(now_completed)
        .execute(&self.pool)
        .await?;

        Ok(id)
    }

    /// Recent submissions for a lesson, newest first. The limit is bounded so
    /// a future caller cannot accidentally render an unbounded history.
    pub async fn recent_submissions(
        &self,
        user_id: &str,
        lesson_id: &str,
        limit: usize,
    ) -> Result<Vec<SubmissionRecord>> {
        let rows = sqlx::query_as(
            "SELECT * FROM submissions WHERE user_id = ? AND lesson_id = ? \
             ORDER BY created_at DESC, rowid DESC LIMIT ?",
        )
        .bind(user_id)
        .bind(lesson_id)
        .bind(limit.clamp(1, 100) as i64)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Whether a specific lesson has been completed by the user.
    #[allow(dead_code)]
    pub async fn is_completed(&self, user_id: &str, lesson_id: &str) -> Result<bool> {
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT status FROM lesson_progress WHERE user_id = ? AND lesson_id = ?",
        )
        .bind(user_id)
        .bind(lesson_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(matches!(row, Some((s,)) if s == "completed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grading::{GradeResult, SubmissionStatus};

    fn failed_result(duration_ms: u64) -> GradeResult {
        GradeResult {
            status: SubmissionStatus::TestFailure,
            passed: false,
            tests: Vec::new(),
            duration_ms,
            message: None,
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn recent_submissions_are_scoped_ordered_and_limited(pool: SqlitePool) {
        let db = Db { pool };
        sqlx::query("INSERT INTO users (id, email) VALUES (?, ?), (?, ?)")
            .bind("user-a")
            .bind("a@example.com")
            .bind("user-b")
            .bind("b@example.com")
            .execute(&db.pool)
            .await
            .unwrap();

        for i in 0..12 {
            db.record_submission(
                "user-a",
                "01-expressions",
                &format!("source-{i}"),
                &failed_result(i),
            )
            .await
            .unwrap();
        }
        db.record_submission(
            "user-a",
            "02-attribute-sets",
            "other-lesson",
            &failed_result(100),
        )
        .await
        .unwrap();
        db.record_submission(
            "user-b",
            "01-expressions",
            "other-user",
            &failed_result(101),
        )
        .await
        .unwrap();

        let rows = db
            .recent_submissions("user-a", "01-expressions", 10)
            .await
            .unwrap();
        assert_eq!(rows.len(), 10);
        assert_eq!(rows[0].source, "source-11");
        assert_eq!(rows[9].source, "source-2");
        assert!(rows.iter().all(|row| row.user_id == "user-a"));
        assert!(rows.iter().all(|row| row.lesson_id == "01-expressions"));
    }
}
