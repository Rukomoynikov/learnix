//! Placeholder `nix_build` grader.
//!
//! Later chapters (derivations, packaging) require actually *building* a
//! derivation rather than evaluating a value. This module keeps that concern
//! separate from `nix_eval`. It is intentionally minimal for the MVP: it shows
//! where the build-and-inspect logic will live so adding it later won't touch
//! the lesson system or the sandbox abstraction.

use crate::grading::result::{GradeResult, SubmissionStatus};
use crate::lessons::TaskSpec;
use crate::sandbox::Sandbox;

/// Grade a `nix_build` task. Not implemented for the MVP.
pub async fn grade(
    _sandbox: &dyn Sandbox,
    _task: &TaskSpec,
    _source: &str,
) -> GradeResult {
    GradeResult {
        status: SubmissionStatus::InternalError,
        passed: false,
        tests: Vec::new(),
        duration_ms: 0,
        message: Some("nix_build grading is not yet implemented".to_string()),
    }
}
