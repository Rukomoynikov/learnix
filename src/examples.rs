//! Sandboxed execution for editable, learner-facing lesson examples.
//!
//! Examples deliberately have no expected values and never produce a grade.
//! This module decides what command demonstrates an example; the sandbox still
//! decides where the untrusted, learner-editable source runs.

use std::time::Duration;

use crate::grading::grader::{
    extract_source_location, is_infra_error, is_syntax_error, sanitize_error,
};
use crate::lessons::{ExampleKind, ExampleResultMode, ExampleSpec, LessonAsset};
use crate::sandbox::{Limits, Sandbox, SandboxOutput, SandboxRequest};

const EXAMPLE_FILE: &str = "example.nix";
const BUILD_HARNESS_FILE: &str = "run-example.sh";
const BUILD_RESULT_MARKER: &str = "__LEARNIX_EXAMPLE_RESULT__";
const DISPLAY_LIMIT_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExampleRunStatus {
    Succeeded,
    CompileError,
    EvaluationError,
    BuildError,
    RuntimeError,
    Timeout,
    InternalError,
}

impl ExampleRunStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::CompileError => "compile_error",
            Self::EvaluationError => "evaluation_error",
            Self::BuildError => "build_error",
            Self::RuntimeError => "runtime_error",
            Self::Timeout => "timeout",
            Self::InternalError => "internal_error",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Succeeded => "Ran successfully",
            Self::CompileError => "Compile error",
            Self::EvaluationError => "Evaluation error",
            Self::BuildError => "Build failed",
            Self::RuntimeError => "Program failed",
            Self::Timeout => "Timed out",
            Self::InternalError => "Runner unavailable",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExampleRunResult {
    pub status: ExampleRunStatus,
    pub output: Option<String>,
    pub message: Option<String>,
    pub duration_ms: u64,
    pub diagnostic_line: Option<usize>,
    pub diagnostic_column: Option<usize>,
}

impl ExampleRunResult {
    fn success(output: String, duration_ms: u64) -> Self {
        Self {
            status: ExampleRunStatus::Succeeded,
            output: Some(output),
            message: None,
            duration_ms,
            diagnostic_line: None,
            diagnostic_column: None,
        }
    }

    fn failure(status: ExampleRunStatus, raw_message: &str, duration_ms: u64) -> Self {
        let message = sanitize_error(raw_message);
        let (diagnostic_line, diagnostic_column) = extract_source_location(&message, EXAMPLE_FILE)
            .map(|(line, column)| (Some(line), column))
            .unwrap_or((None, None));
        Self {
            status,
            output: None,
            message: Some(if message.is_empty() {
                "The example did not produce an error message.".to_string()
            } else {
                message
            }),
            duration_ms,
            diagnostic_line,
            diagnostic_column,
        }
    }

    fn timeout(timeout_seconds: u64, duration_ms: u64) -> Self {
        Self::failure(
            ExampleRunStatus::Timeout,
            &format!("The example did not finish within {timeout_seconds} seconds."),
            duration_ms,
        )
    }

    fn internal(duration_ms: u64) -> Self {
        Self::failure(
            ExampleRunStatus::InternalError,
            "The example runner is temporarily unavailable. Please try again.",
            duration_ms,
        )
    }
}

pub async fn run(
    sandbox: &dyn Sandbox,
    example: &ExampleSpec,
    source: &str,
    assets: &[LessonAsset],
) -> ExampleRunResult {
    let request = match example.kind {
        ExampleKind::NixEval => eval_request(example, source),
        ExampleKind::NixBuild => build_request(example, source, assets),
    };
    let output = match sandbox.run(request).await {
        Ok(output) => output,
        Err(_) => return ExampleRunResult::internal(0),
    };

    match example.kind {
        ExampleKind::NixEval => interpret_eval_output(example, output),
        ExampleKind::NixBuild => interpret_build_output(example, output),
    }
}

fn eval_request(example: &ExampleSpec, source: &str) -> SandboxRequest {
    SandboxRequest {
        files: vec![(EXAMPLE_FILE.to_string(), source.to_string())],
        argv: vec![
            "nix-instantiate".into(),
            "--eval".into(),
            "--strict".into(),
            "--json".into(),
            "--option".into(),
            "sandbox".into(),
            "true".into(),
            format!("./{EXAMPLE_FILE}"),
        ],
        limits: Limits {
            wall_timeout: Duration::from_secs(example.timeout_seconds().max(1)),
            ..Limits::default()
        },
    }
}

fn build_request(example: &ExampleSpec, source: &str, assets: &[LessonAsset]) -> SandboxRequest {
    let mut files = vec![
        (EXAMPLE_FILE.to_string(), source.to_string()),
        (BUILD_HARNESS_FILE.to_string(), build_harness(example)),
    ];
    files.extend(
        assets
            .iter()
            .map(|asset| (asset.path.clone(), asset.contents.clone())),
    );
    SandboxRequest {
        files,
        argv: vec!["sh".into(), format!("./{BUILD_HARNESS_FILE}")],
        limits: Limits {
            wall_timeout: Duration::from_secs(example.timeout_seconds().max(1)),
            memory: "512m".to_string(),
            pids: 256,
            ..Limits::default()
        },
    }
}

fn build_harness(example: &ExampleSpec) -> String {
    let relative = sh_single_quote(&example.result_path);
    let target = if example.result_path == "." {
        "TARGET=$OUT\n".to_string()
    } else {
        format!("TARGET=$OUT/{relative}\n")
    };
    let inspect = match example.result {
        ExampleResultMode::File => format!(
            "if [ ! -f \"$TARGET\" ]; then echo \"Built output does not contain the requested file: {}\" >&2; exit 11; fi\n\
             SIZE=$(wc -c < \"$TARGET\")\n\
             printf '%s\\n%s\\n' '{BUILD_RESULT_MARKER}' \"$OUT\"\n\
             head -c {DISPLAY_LIMIT_BYTES} \"$TARGET\"\n\
             if [ \"$SIZE\" -gt {DISPLAY_LIMIT_BYTES} ]; then printf '\\n… output truncated …\\n'; fi\n",
            example.result_path
        ),
        ExampleResultMode::Run => format!(
            "if [ ! -x \"$TARGET\" ]; then echo \"Built output is missing the requested executable: {}\" >&2; exit 11; fi\n\
             \"$TARGET\" > /tmp/example-output 2> /tmp/example-run.err; RRC=$?\n\
             if [ $RRC -ne 0 ]; then cat /tmp/example-run.err >&2; exit 12; fi\n\
             SIZE=$(wc -c < /tmp/example-output)\n\
             printf '%s\\n%s\\n' '{BUILD_RESULT_MARKER}' \"$OUT\"\n\
             head -c {DISPLAY_LIMIT_BYTES} /tmp/example-output\n\
             if [ \"$SIZE\" -gt {DISPLAY_LIMIT_BYTES} ]; then printf '\\n… output truncated …\\n'; fi\n",
            example.result_path
        ),
        ExampleResultMode::Value => "echo 'Invalid build example result mode' >&2; exit 13\n".to_string(),
    };

    format!(
        "#!/bin/sh\n\
         OUT=$(nix-build ./{EXAMPLE_FILE} --no-out-link --option substitute false --option build-users-group '' 2>/tmp/build.err); BRC=$?\n\
         if [ $BRC -ne 0 ]; then cat /tmp/build.err >&2; exit 10; fi\n\
         {target}\
         {inspect}"
    )
}

fn interpret_eval_output(example: &ExampleSpec, output: SandboxOutput) -> ExampleRunResult {
    if output.timed_out {
        return ExampleRunResult::timeout(example.timeout_seconds(), output.duration_ms);
    }
    if output.exit_code != Some(0) {
        if is_infra_error(&output.stderr) {
            return ExampleRunResult::internal(output.duration_ms);
        }
        let status = if is_syntax_error(&output.stderr) {
            ExampleRunStatus::CompileError
        } else {
            ExampleRunStatus::EvaluationError
        };
        return ExampleRunResult::failure(status, &output.stderr, output.duration_ms);
    }

    match serde_json::from_str::<serde_json::Value>(output.stdout.trim()) {
        Ok(value) => match serde_json::to_string_pretty(&value) {
            Ok(pretty) => ExampleRunResult::success(truncate_display(&pretty), output.duration_ms),
            Err(_) => ExampleRunResult::internal(output.duration_ms),
        },
        Err(_) => ExampleRunResult::internal(output.duration_ms),
    }
}

fn interpret_build_output(example: &ExampleSpec, output: SandboxOutput) -> ExampleRunResult {
    if output.timed_out {
        return ExampleRunResult::timeout(example.timeout_seconds(), output.duration_ms);
    }
    if output.exit_code != Some(0) {
        if is_infra_error(&output.stderr) {
            return ExampleRunResult::internal(output.duration_ms);
        }
        let status = if is_syntax_error(&output.stderr) {
            ExampleRunStatus::CompileError
        } else if output.exit_code == Some(12) {
            ExampleRunStatus::RuntimeError
        } else {
            ExampleRunStatus::BuildError
        };
        return ExampleRunResult::failure(status, &output.stderr, output.duration_ms);
    }

    let prefix = format!("{BUILD_RESULT_MARKER}\n");
    let Some(rest) = output.stdout.strip_prefix(&prefix) else {
        return ExampleRunResult::internal(output.duration_ms);
    };
    let Some((store_path, displayed)) = rest.split_once('\n') else {
        return ExampleRunResult::internal(output.duration_ms);
    };
    let displayed = displayed.trim_end_matches('\n');
    let body = if displayed.is_empty() {
        format!("Built {store_path}\n\n(no output)")
    } else {
        format!("Built {store_path}\n\n{displayed}")
    };
    ExampleRunResult::success(truncate_display(&body), output.duration_ms)
}

fn truncate_display(value: &str) -> String {
    if value.len() <= DISPLAY_LIMIT_BYTES {
        return value.to_string();
    }
    let mut end = DISPLAY_LIMIT_BYTES;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… output truncated …", &value[..end])
}

fn sh_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval_example() -> ExampleSpec {
        ExampleSpec {
            id: "example".into(),
            title: "Example".into(),
            description: String::new(),
            kind: ExampleKind::NixEval,
            source: "42".into(),
            result: ExampleResultMode::Value,
            result_path: String::new(),
            timeout_seconds: None,
        }
    }

    fn build_example(mode: ExampleResultMode, path: &str) -> ExampleSpec {
        ExampleSpec {
            kind: ExampleKind::NixBuild,
            result: mode,
            result_path: path.into(),
            ..eval_example()
        }
    }

    fn output(stdout: &str, stderr: &str, code: i32) -> SandboxOutput {
        SandboxOutput {
            stdout: stdout.into(),
            stderr: stderr.into(),
            exit_code: Some(code),
            timed_out: false,
            duration_ms: 14,
        }
    }

    #[test]
    fn eval_request_uses_strict_json_evaluation() {
        let request = eval_request(&eval_example(), "1 + 2");
        assert_eq!(request.files[0], ("example.nix".into(), "1 + 2".into()));
        assert!(request
            .argv
            .windows(2)
            .any(|args| args == ["--strict", "--json"]));
        assert_eq!(request.limits.wall_timeout, Duration::from_secs(5));
    }

    #[test]
    fn formats_evaluated_json() {
        let result = interpret_eval_output(&eval_example(), output(r#"{"a":[1,2]}"#, "", 0));
        assert_eq!(result.status, ExampleRunStatus::Succeeded);
        assert_eq!(
            result.output.as_deref(),
            Some("{\n  \"a\": [\n    1,\n    2\n  ]\n}")
        );
    }

    #[test]
    fn eval_errors_include_example_location() {
        let result = interpret_eval_output(
            &eval_example(),
            output("", "error: syntax error at /workspace/example.nix:2:4", 1),
        );
        assert_eq!(result.status, ExampleRunStatus::CompileError);
        assert_eq!(result.diagnostic_line, Some(2));
        assert_eq!(result.diagnostic_column, Some(4));
        assert!(!result.message.unwrap().contains("/workspace/"));
    }

    #[test]
    fn build_harness_covers_file_and_run_results() {
        let file = build_harness(&build_example(ExampleResultMode::File, "."));
        assert!(file.contains("nix-build ./example.nix --no-out-link"));
        assert!(file.contains("TARGET=$OUT"));
        assert!(file.contains("head -c 16384 \"$TARGET\""));

        let run = build_harness(&build_example(ExampleResultMode::Run, "bin/greet"));
        assert!(run.contains("TARGET=$OUT/'bin/greet'"));
        assert!(run.contains("\"$TARGET\" > /tmp/example-output"));
    }

    #[test]
    fn build_request_includes_lesson_assets() {
        let assets = vec![LessonAsset {
            path: "src/greet.sh".into(),
            contents: "echo hi".into(),
        }];
        let request = build_request(
            &build_example(ExampleResultMode::Run, "bin/greet"),
            "derivation {}",
            &assets,
        );
        assert!(request.files.iter().any(|file| file.0 == "src/greet.sh"));
        assert_eq!(request.limits.memory, "512m");
    }

    #[test]
    fn interprets_build_and_runtime_failures() {
        let build = build_example(ExampleResultMode::File, ".");
        let failed = interpret_build_output(&build, output("", "builder failed", 10));
        assert_eq!(failed.status, ExampleRunStatus::BuildError);

        let runtime = interpret_build_output(&build, output("", "program failed", 12));
        assert_eq!(runtime.status, ExampleRunStatus::RuntimeError);
    }

    #[test]
    fn build_success_shows_store_path_and_output() {
        let build = build_example(ExampleResultMode::File, ".");
        let result = interpret_build_output(
            &build,
            output(
                "__LEARNIX_EXAMPLE_RESULT__\n/nix/store/abc-example\nhello\n",
                "",
                0,
            ),
        );
        assert_eq!(result.status, ExampleRunStatus::Succeeded);
        assert_eq!(
            result.output.as_deref(),
            Some("Built /nix/store/abc-example\n\nhello")
        );
    }

    #[test]
    fn reports_timeouts_and_truncates_output() {
        let mut timed_out = output("", "", 1);
        timed_out.timed_out = true;
        let result = interpret_eval_output(&eval_example(), timed_out);
        assert_eq!(result.status, ExampleRunStatus::Timeout);

        let long = "x".repeat(DISPLAY_LIMIT_BYTES + 10);
        let truncated = truncate_display(&long);
        assert!(truncated.ends_with("… output truncated …"));
        assert!(truncated.len() < long.len() + 30);
    }
}
