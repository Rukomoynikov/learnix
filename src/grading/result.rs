use serde::{Deserialize, Serialize};

/// How a submission ended up. Modelled explicitly so the UI can give useful
/// feedback instead of a bare "wrong answer".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmissionStatus {
    Queued,
    Running,
    Passed,
    CompileError,
    EvaluationError,
    TestFailure,
    Timeout,
    InternalError,
}

impl SubmissionStatus {
    #[allow(dead_code)]
    pub fn is_passed(&self) -> bool {
        matches!(self, SubmissionStatus::Passed)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            SubmissionStatus::Queued => "queued",
            SubmissionStatus::Running => "running",
            SubmissionStatus::Passed => "passed",
            SubmissionStatus::CompileError => "compile_error",
            SubmissionStatus::EvaluationError => "evaluation_error",
            SubmissionStatus::TestFailure => "test_failure",
            SubmissionStatus::Timeout => "timeout",
            SubmissionStatus::InternalError => "internal_error",
        }
    }

    /// A short, human friendly label for the UI.
    pub fn label(&self) -> &'static str {
        match self {
            SubmissionStatus::Queued => "Queued",
            SubmissionStatus::Running => "Running",
            SubmissionStatus::Passed => "Passed",
            SubmissionStatus::CompileError => "Compile error",
            SubmissionStatus::EvaluationError => "Evaluation error",
            SubmissionStatus::TestFailure => "Some tests failed",
            SubmissionStatus::Timeout => "Timed out",
            SubmissionStatus::InternalError => "Internal error",
        }
    }
}

/// Outcome of a single trusted test case.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    /// Expected value (Nix expression) — safe to show, it is not the grader logic.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Actual value produced by the submission, as JSON, when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
}

/// The full, structured grading result. This is what gets persisted as
/// `result_json` and rendered to the learner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeResult {
    pub status: SubmissionStatus,
    pub passed: bool,
    pub tests: Vec<TestResult>,
    pub duration_ms: u64,
    /// Sanitized diagnostic message (e.g. a Nix parser/evaluator error).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl GradeResult {
    pub fn passed_count(&self) -> usize {
        self.tests.iter().filter(|t| t.passed).count()
    }

    pub fn total_count(&self) -> usize {
        self.tests.len()
    }
}
