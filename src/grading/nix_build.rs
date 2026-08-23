//! `nix_build` grader.
//!
//! Later chapters (derivations, packaging) require actually *building* a
//! derivation rather than evaluating a value. This grader instantiates and
//! builds the learner's `solution.nix` inside the sandbox and then inspects the
//! build result.
//!
//! Like `nix_eval`, the trusted logic lives here: a small POSIX-`sh` harness is
//! generated from the task's test cases, runs inside the locked-down sandbox
//! (network disabled, resource limited), and prints a JSON array of
//! `{ name, passed }` which is safe to parse on the trusted side. The expected
//! values live only in the harness, never in the browser.
//!
//! Supported per-test `check` kinds (from `task.toml`):
//! - `is_derivation`   — the expression evaluates/instantiates to a derivation
//! - `builds`          — the derivation builds successfully
//! - `output_contains` — the built output contains `expected` (fixed string)
//! - `run_output`      — running `<out>/<input>` prints exactly `expected`

use std::time::Duration;

use crate::grading::grader::sanitize_error;
use crate::grading::nix_eval;
use crate::grading::result::{GradeResult, SubmissionStatus, TestResult};
use crate::lessons::{LessonAsset, TaskSpec};
use crate::sandbox::{Limits, Sandbox, SandboxRequest};

/// Relative path of the file that holds the learner's submission.
pub const SOLUTION_FILE: &str = "solution.nix";
/// Relative path of the trusted grading harness (a shell script).
pub const HARNESS_FILE: &str = "grade.sh";

/// Grade a `nix_build` task: build the submission and inspect the result.
pub async fn grade(
    sandbox: &dyn Sandbox,
    task: &TaskSpec,
    source: &str,
    assets: &[LessonAsset],
) -> GradeResult {
    let harness = build_harness(task);
    // Building a derivation is heavier than evaluating a value: give it more
    // room than the eval grader while still bounding hostile submissions.
    let limits = Limits {
        wall_timeout: Duration::from_secs(task.timeout_seconds.max(1)),
        memory: "512m".to_string(),
        pids: 256,
        ..Limits::default()
    };
    let mut files = vec![
        (SOLUTION_FILE.to_string(), source.to_string()),
        (HARNESS_FILE.to_string(), harness),
    ];
    for asset in assets {
        files.push((asset.path.clone(), asset.contents.clone()));
    }
    let req = SandboxRequest {
        files,
        argv: vec!["sh".into(), format!("./{HARNESS_FILE}")],
        limits,
    };

    let output = match sandbox.run(req).await {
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

    interpret_build_output(task, output)
}

/// Turns the raw sandbox result of a build run into a structured grade. Pure
/// function so it can be unit tested without Docker.
pub fn interpret_build_output(
    task: &TaskSpec,
    output: crate::sandbox::SandboxOutput,
) -> GradeResult {
    if output.timed_out {
        return GradeResult {
            status: SubmissionStatus::Timeout,
            passed: false,
            tests: Vec::new(),
            duration_ms: output.duration_ms,
            message: Some(format!(
                "Your build did not finish within {} seconds.",
                task.timeout_seconds
            )),
        };
    }

    // The harness always exits 0 and prints the JSON array on stdout, even when
    // individual checks fail. If we cannot parse it, something went wrong at the
    // infrastructure level (e.g. Docker/daemon), not in the learner's code.
    let raw = match nix_eval::parse_output(&output.stdout) {
        Ok(r) => r,
        Err(_) => {
            return GradeResult {
                status: SubmissionStatus::InternalError,
                passed: false,
                tests: Vec::new(),
                duration_ms: output.duration_ms,
                message: Some(sanitize_error(&output.stderr)),
            }
        }
    };

    let tests: Vec<TestResult> = raw
        .into_iter()
        .map(|rc| TestResult {
            name: rc.name,
            passed: rc.passed,
            actual: None,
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
        message: (!all_passed && !output.stderr.trim().is_empty())
            .then(|| sanitize_error(&output.stderr)),
    }
}

/// Builds the trusted `sh` harness for a `nix_build` task.
pub fn build_harness(task: &TaskSpec) -> String {
    let mut checks = String::new();
    for (i, t) in task.tests.iter().enumerate() {
        if i > 0 {
            checks.push_str("printf ','\n");
        }
        let name = json_string(&t.name);
        match t.check.as_deref() {
            Some("builds") => {
                checks.push_str(&format!(
                    "printf '{{\"name\":{name},\"passed\":%s}}' \"$BUILT\"\n"
                ));
            }
            Some("output_contains") => {
                let pat = sh_single_quote(&t.expected);
                checks.push_str(&format!(
                    "if [ \"$BUILT\" = true ] && grep -rqF {pat} \"$OUT\" 2>/dev/null; then P=true; else P=false; fi\n\
                     printf '{{\"name\":{name},\"passed\":%s}}' \"$P\"\n"
                ));
            }
            Some("run_output") => {
                let rel = t.input.clone().unwrap_or_default();
                let path = sh_single_quote(&rel);
                let exp = sh_single_quote(&t.expected);
                checks.push_str(&format!(
                    "if [ \"$BUILT\" = true ]; then A=$(\"$OUT\"/{path} 2>/dev/null); else A=; fi\n\
                     if [ \"$A\" = {exp} ]; then P=true; else P=false; fi\n\
                     printf '{{\"name\":{name},\"passed\":%s}}' \"$P\"\n"
                ));
            }
            // Default (and explicit `is_derivation`): structural instantiate check.
            _ => {
                checks.push_str(&format!(
                    "printf '{{\"name\":{name},\"passed\":%s}}' \"$INST\"\n"
                ));
            }
        }
    }

    format!(
        "#!/bin/sh\n\
         # Trusted nix_build grading harness. Never sent to the browser.\n\
         if nix-instantiate ./{SOLUTION_FILE} >/dev/null 2>&1; then INST=true; else INST=false; fi\n\
         OUT=$(nix-build ./{SOLUTION_FILE} --no-out-link --option substitute false --option build-users-group '' 2>/tmp/build.err); BRC=$?\n\
         if [ $BRC -eq 0 ]; then BUILT=true; else BUILT=false; fi\n\
         printf '['\n\
         {checks}printf ']\\n'\n\
         if [ \"$BUILT\" = false ] && [ -s /tmp/build.err ]; then cat /tmp/build.err >&2; fi\n"
    )
}

/// Escapes a Rust string into a JSON double-quoted string literal.
fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// Quotes a string as a single POSIX-`sh` single-quoted word (safe against any
/// shell metacharacters in trusted, but arbitrary, task content).
fn sh_single_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lessons::model::{TaskKind, TestCase};
    use crate::sandbox::SandboxOutput;

    fn task() -> TaskSpec {
        TaskSpec {
            id: "d".into(),
            title: "d".into(),
            kind: TaskKind::NixBuild,
            instructions: String::new(),
            starter: String::new(),
            hints: Vec::new(),
            examples: Vec::new(),
            timeout_seconds: 60,
            tests: vec![
                TestCase {
                    name: "is a derivation".into(),
                    input: None,
                    expected: String::new(),
                    check: Some("is_derivation".into()),
                },
                TestCase {
                    name: "builds".into(),
                    input: None,
                    expected: String::new(),
                    check: Some("builds".into()),
                },
                TestCase {
                    name: "greets".into(),
                    input: None,
                    expected: "Hello, Nix!".into(),
                    check: Some("output_contains".into()),
                },
            ],
        }
    }

    #[test]
    fn harness_covers_all_check_kinds() {
        let h = build_harness(&task());
        assert!(h.contains("nix-instantiate ./solution.nix"));
        assert!(h.contains("nix-build ./solution.nix --no-out-link"));
        // structural check uses $INST, builds uses $BUILT, content uses grep -F
        assert!(h.contains("\"$INST\""));
        assert!(h.contains("\"$BUILT\""));
        assert!(h.contains("grep -rqF 'Hello, Nix!'"));
        // Tests are comma separated inside a JSON array.
        assert!(h.contains("printf '['"));
        assert!(h.contains("printf ','"));
    }

    #[test]
    fn run_output_harness_uses_input_path() {
        let mut t = task();
        t.tests = vec![TestCase {
            name: "runs".into(),
            input: Some("bin/hello".into()),
            expected: "hi".into(),
            check: Some("run_output".into()),
        }];
        let h = build_harness(&t);
        assert!(h.contains("\"$OUT\"/'bin/hello'"));
        assert!(h.contains("= 'hi'"));
    }

    fn out(stdout: &str) -> SandboxOutput {
        SandboxOutput {
            stdout: stdout.into(),
            stderr: String::new(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 42,
        }
    }

    #[test]
    fn all_passed_is_passed() {
        let o = out(
            r#"[{"name":"is a derivation","passed":true},{"name":"builds","passed":true},{"name":"greets","passed":true}]"#,
        );
        let r = interpret_build_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::Passed);
        assert!(r.passed);
        assert_eq!(r.passed_count(), 3);
        assert!(r.tests.iter().all(|test| test.actual.is_none()));
    }

    #[test]
    fn partial_failure_is_test_failure() {
        let o = out(
            r#"[{"name":"is a derivation","passed":true},{"name":"builds","passed":false},{"name":"greets","passed":false}]"#,
        );
        let r = interpret_build_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::TestFailure);
        assert_eq!(r.passed_count(), 1);
    }

    #[test]
    fn unparseable_output_is_internal_error() {
        let mut o = out("Cannot connect to the Docker daemon");
        o.stderr = "docker: Cannot connect to the Docker daemon".into();
        let r = interpret_build_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::InternalError);
    }

    #[test]
    fn timeout_is_reported() {
        let o = SandboxOutput {
            stdout: String::new(),
            stderr: String::new(),
            exit_code: None,
            timed_out: true,
            duration_ms: 60000,
        };
        let r = interpret_build_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::Timeout);
    }

    #[test]
    fn build_failure_preserves_json_and_surfaces_stderr() {
        let mut o = out(
            r#"[{"name":"is a derivation","passed":true},{"name":"builds","passed":false},{"name":"greets","passed":false}]"#,
        );
        o.stderr = "error at /workspace/solution.nix:4:2".into();
        let r = interpret_build_output(&task(), o);
        assert_eq!(r.status, SubmissionStatus::TestFailure);
        assert_eq!(r.message.as_deref(), Some("error at solution.nix:4:2"));
    }
}
