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

    /// A short explanation of the status suitable for the result panel.
    pub fn summary(&self) -> &'static str {
        match self {
            SubmissionStatus::Queued => "Your submission is waiting to run.",
            SubmissionStatus::Running => "Your submission is being checked.",
            SubmissionStatus::Passed => "Your solution passed every check.",
            SubmissionStatus::CompileError => "Nix could not parse your solution.",
            SubmissionStatus::EvaluationError => "Nix could not evaluate your solution.",
            SubmissionStatus::TestFailure => {
                "Your solution ran, but one or more checks did not pass."
            }
            SubmissionStatus::Timeout => "Your solution took too long to finish.",
            SubmissionStatus::InternalError => {
                "The grading service could not complete this submission."
            }
        }
    }
}

/// Outcome of a single trusted test case.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    /// Actual value produced by the submission, as JSON, when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_json_never_serializes_expected_values() {
        let result = GradeResult {
            status: SubmissionStatus::TestFailure,
            passed: false,
            tests: vec![TestResult {
                name: "hidden case".into(),
                passed: false,
                actual: Some("41".into()),
            }],
            duration_ms: 12,
            message: None,
        };

        let json = serde_json::to_string(&result).unwrap();
        assert!(!json.contains("expected"));
        assert!(json.contains("actual"));
    }

    #[test]
    fn legacy_result_json_ignores_expected_values() {
        let json = r#"{
            "status":"test_failure",
            "passed":false,
            "tests":[{
                "name":"hidden case",
                "passed":false,
                "expected":"42",
                "actual":"41"
            }],
            "duration_ms":12
        }"#;

        let result: GradeResult = serde_json::from_str(json).unwrap();
        let serialized = serde_json::to_string(&result).unwrap();
        assert!(!serialized.contains("expected"));
        assert_eq!(result.tests[0].actual.as_deref(), Some("41"));
    }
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
