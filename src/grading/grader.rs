use std::time::Duration;

use crate::grading::nix_build;
use crate::grading::nix_eval;
use crate::grading::result::{GradeResult, SubmissionStatus, TestResult};
use crate::lessons::{TaskKind, TaskSpec};
use crate::sandbox::{Limits, Sandbox, SandboxOutput, SandboxRequest};

const HARNESS_FILE: &str = "harness.nix";

/// The trusted grader. It decides *whether* a submission succeeded, using the
/// sandbox only as the place *where* the untrusted code runs.
pub struct Grader<'a> {
    sandbox: &'a dyn Sandbox,
}

impl<'a> Grader<'a> {
    pub fn new(sandbox: &'a dyn Sandbox) -> Self {
        Grader { sandbox }
    }

    /// Grade a submission against a task, dispatching on the task kind.
    pub async fn grade(
        &self,
        task: &TaskSpec,
        source: &str,
        assets: &[crate::lessons::LessonAsset],
    ) -> GradeResult {
        match task.kind {
            TaskKind::NixEval | TaskKind::Output => self.grade_nix_eval(task, source).await,
            TaskKind::NixBuild => nix_build::grade(self.sandbox, task, source, assets).await,
            TaskKind::NixCommand => GradeResult {
                status: SubmissionStatus::InternalError,
                passed: false,
                tests: Vec::new(),
                duration_ms: 0,
                message: Some("nix_command grading is not yet implemented".to_string()),
            },
        }
    }

    async fn grade_nix_eval(&self, task: &TaskSpec, source: &str) -> GradeResult {
        let harness = nix_eval::build_harness(task);
        let limits = Limits {
            wall_timeout: Duration::from_secs(task.timeout_seconds.max(1)),
            ..Limits::default()
        };
        let req = SandboxRequest {
            files: vec![
                (nix_eval::SOLUTION_FILE.to_string(), source.to_string()),
                (HARNESS_FILE.to_string(), harness),
            ],
            argv: nix_eval::eval_argv(&format!("./{HARNESS_FILE}")),
            limits,
        };

        let output = match self.sandbox.run(req).await {
            Ok(o) => o,
            Err(e) => {
                return GradeResult {
                    status: SubmissionStatus::InternalError,
                    passed: false,
                    tests: Vec::new(),
                    duration_ms: 0,
                    message: Some(sanitize_error(&e.to_string())),
                }
            }
        };

        interpret_eval_output(task, output)
    }
}

/// Turns a raw sandbox result into a structured grade. Pure function so it can
/// be unit tested without Docker.
pub fn interpret_eval_output(task: &TaskSpec, output: SandboxOutput) -> GradeResult {
    if output.timed_out {
        return GradeResult {
            status: SubmissionStatus::Timeout,
            passed: false,
            tests: Vec::new(),
            duration_ms: output.duration_ms,
            message: Some(format!(
                "Your submission did not finish within {} seconds. Watch out for infinite recursion.",
                task.timeout_seconds
            )),
        };
    }

    if output.exit_code != Some(0) {
        // Infrastructure failure (e.g. the runner/Docker daemon is unreachable)
        // is not the learner's fault — surface it as an internal error.
        if is_infra_error(&output.stderr) {
            return GradeResult {
                status: SubmissionStatus::InternalError,
                passed: false,
                tests: Vec::new(),
                duration_ms: output.duration_ms,
                message: Some(
                    "The grading service is temporarily unavailable. Please try again.".to_string(),
                ),
            };
        }
        // Nix parser/evaluator error. Distinguish parse (syntax) errors so the
        // learner gets a more useful status.
        let status = if is_syntax_error(&output.stderr) {
            SubmissionStatus::CompileError
        } else {
            SubmissionStatus::EvaluationError
        };
        return GradeResult {
            status,
            passed: false,
            tests: Vec::new(),
            duration_ms: output.duration_ms,
            message: Some(sanitize_error(&output.stderr)),
        };
    }

    let raw = match nix_eval::parse_output(&output.stdout) {
        Ok(r) => r,
        Err(e) => {
            return GradeResult {
                status: SubmissionStatus::InternalError,
                passed: false,
                tests: Vec::new(),
                duration_ms: output.duration_ms,
                message: Some(format!("could not parse grader output: {e}")),
            }
        }
    };

    let tests: Vec<TestResult> = raw
        .into_iter()
        .zip(task.tests.iter())
        .map(|(rc, _spec)| TestResult {
            name: rc.name,
            passed: rc.passed,
            actual: Some(rc.actual.to_string()),
        })
        .collect();

    let all_passed = !tests.is_empty() && tests.iter().all(|t| t.passed);
    GradeResult {
        status: if all_passed {
            SubmissionStatus::Passed
        } else {
            SubmissionStatus::TestFailure
        },
        passed: all_passed,
        tests,
        duration_ms: output.duration_ms,
        message: None,
    }
}

pub(crate) fn is_syntax_error(stderr: &str) -> bool {
    let s = stderr.to_lowercase();
    s.contains("syntax error") || s.contains("unexpected") || s.contains("parse error")
}

/// Detects failures coming from the runner/Docker layer rather than from the
/// learner's Nix code.
pub(crate) fn is_infra_error(stderr: &str) -> bool {
    let s = stderr.to_lowercase();
    s.contains("cannot connect to the docker daemon")
        || s.contains("docker daemon")
        || s.contains("no such image")
        || s.contains("permission denied while trying to connect")
}

/// Sanitizes a Nix / sandbox error message before showing it to the learner:
/// strips absolute host paths that could leak the workspace location.
pub fn sanitize_error(raw: &str) -> String {
    normalize_nix_diagnostic(raw).message
}

/// A cleaned learner-facing diagnostic and, when Nix supplied it, the source
/// location in `solution.nix`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixDiagnostic {
    pub message: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

/// Normalizes noisy Nix output without losing its useful code frame.
pub fn normalize_nix_diagnostic(raw: &str) -> NixDiagnostic {
    let without_ansi = strip_ansi(raw);
    let without_paths = without_ansi
        .replace(std::env::temp_dir().to_string_lossy().as_ref(), "")
        .replace("/workspace/", "");

    // Nix occasionally repeats an identical line in a trace. Only remove
    // adjacent duplicates so distinct stack frames remain intact.
    let mut lines = Vec::new();
    for line in without_paths.lines() {
        let line = line.trim_end();
        if lines.last().copied() != Some(line) {
            lines.push(line);
        }
    }
    let cleaned = lines.join("\n").trim().to_string();
    let message = if cleaned.chars().count() > 4000 {
        format!("{}…", cleaned.chars().take(4000).collect::<String>())
    } else {
        cleaned
    };
    let (line, column) = extract_solution_location(&message)
        .map(|(line, column)| (Some(line), column))
        .unwrap_or((None, None));

    NixDiagnostic {
        message,
        line,
        column,
    }
}

/// Extracts the first `solution.nix:line[:column]` reference.
pub fn extract_solution_location(message: &str) -> Option<(usize, Option<usize>)> {
    extract_source_location(message, "solution.nix")
}

/// Extracts the first `filename:line[:column]` reference from a Nix diagnostic.
pub fn extract_source_location(message: &str, filename: &str) -> Option<(usize, Option<usize>)> {
    let marker = format!("{filename}:");
    let rest = message.split_once(&marker)?.1;
    let line_len = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if line_len == 0 {
        return None;
    }
    let line = rest[..line_len].parse().ok()?;
    let column = rest[line_len..].strip_prefix(':').and_then(|tail| {
        let len = tail.chars().take_while(|c| c.is_ascii_digit()).count();
        (len > 0).then(|| tail[..len].parse().ok()).flatten()
    });
    Some((line, column))
}

fn strip_ansi(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for code in chars.by_ref() {
                if ('@'..='~').contains(&code) {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lessons::model::{TaskKind, TestCase};

    fn task() -> TaskSpec {
        TaskSpec {
            id: "t".into(),
            title: "t".into(),
            kind: TaskKind::NixEval,
            instructions: String::new(),
            starter: String::new(),
            hints: Vec::new(),
            examples: Vec::new(),
            timeout_seconds: 5,
            tests: vec![
                TestCase {
                    name: "a".into(),
                    input: Some("{a=2;b=3;}".into()),
                    expected: "5".into(),
                    check: None,
                },
                TestCase {
                    name: "b".into(),
                    input: Some("{a=1;b=1;}".into()),
                    expected: "2".into(),
                    check: None,
                },
            ],
        }
    }

    fn out(stdout: &str, code: i32) -> SandboxOutput {
        SandboxOutput {
            stdout: stdout.into(),
            stderr: String::new(),
            exit_code: Some(code),
            timed_out: false,
            duration_ms: 12,
        }
    }

    #[test]
    fn all_passed_yields_passed_status() {
        let o = out(
            r#"[{"name":"a","passed":true,"actual":5},{"name":"b","passed":true,"actual":2}]"#,
            0,
        );
        let r = interpret_eval_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::Passed);
        assert!(r.passed);
        assert_eq!(r.passed_count(), 2);
        assert_eq!(r.tests[0].actual.as_deref(), Some("5"));
    }

    #[test]
    fn partial_failure_yields_test_failure() {
        let o = out(
            r#"[{"name":"a","passed":true,"actual":5},{"name":"b","passed":false,"actual":3}]"#,
            0,
        );
        let r = interpret_eval_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::TestFailure);
        assert!(!r.passed);
        assert_eq!(r.passed_count(), 1);
    }

    #[test]
    fn timeout_is_reported() {
        let o = SandboxOutput {
            stdout: String::new(),
            stderr: String::new(),
            exit_code: None,
            timed_out: true,
            duration_ms: 5000,
        };
        let r = interpret_eval_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::Timeout);
    }

    #[test]
    fn syntax_error_is_compile_error() {
        let mut o = out("", 1);
        o.stderr = "error: syntax error, unexpected '}'".into();
        let r = interpret_eval_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::CompileError);
    }

    #[test]
    fn eval_error_is_evaluation_error() {
        let mut o = out("", 1);
        o.stderr = "error: attribute 'a' missing".into();
        let r = interpret_eval_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::EvaluationError);
    }

    #[test]
    fn docker_failure_is_internal_error() {
        let mut o = out("", 1);
        o.stderr = "Cannot connect to the Docker daemon at unix:///var/run/docker.sock.".into();
        let r = interpret_eval_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::InternalError);
    }

    #[test]
    fn sanitize_strips_workspace_path() {
        let s = sanitize_error("error at /workspace/solution.nix:1:1");
        assert!(!s.contains("/workspace/"));
        assert!(s.contains("solution.nix"));
    }

    #[test]
    fn diagnostic_strips_ansi_and_extracts_location() {
        let d = normalize_nix_diagnostic(
            "\u{1b}[31merror:\u{1b}[0m syntax error at /workspace/solution.nix:3:7\n",
        );
        assert_eq!(d.line, Some(3));
        assert_eq!(d.column, Some(7));
        assert!(!d.message.contains('\u{1b}'));
        assert!(!d.message.contains("/workspace/"));
    }

    #[test]
    fn diagnostic_truncation_is_unicode_safe() {
        let raw = "❄".repeat(5000);
        let d = normalize_nix_diagnostic(&raw);
        assert_eq!(d.message.chars().count(), 4001);
        assert!(d.message.ends_with('…'));
    }
}
