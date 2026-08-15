-- Only user state lives in the database; lessons stay in the repository.

CREATE TABLE IF NOT EXISTS users (
    id         TEXT PRIMARY KEY,
    email      TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS lesson_progress (
    user_id       TEXT NOT NULL,
    lesson_id     TEXT NOT NULL,
    status        TEXT NOT NULL DEFAULT 'locked',
    attempt_count INTEGER NOT NULL DEFAULT 0,
    completed_at  TEXT,
    PRIMARY KEY (user_id, lesson_id),
    FOREIGN KEY (user_id) REFERENCES users (id)
);

CREATE TABLE IF NOT EXISTS submissions (
    id          TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL,
    lesson_id   TEXT NOT NULL,
    source      TEXT NOT NULL,
    status      TEXT NOT NULL,
    passed      INTEGER NOT NULL DEFAULT 0,
    stdout      TEXT,
    stderr      TEXT,
    result_json TEXT,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (user_id) REFERENCES users (id)
);

CREATE INDEX IF NOT EXISTS idx_submissions_user_lesson
    ON submissions (user_id, lesson_id, created_at DESC);
