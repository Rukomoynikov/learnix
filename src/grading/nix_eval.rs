use serde::Deserialize;

use crate::lessons::TaskSpec;

/// Relative path of the file that holds the learner's submission.
pub const SOLUTION_FILE: &str = "solution.nix";

/// Builds the trusted grading harness for a `nix_eval` task.
///
/// The harness `import`s the learner's `solution.nix` and, for each trusted
/// test case, computes whether the produced value equals the expected value.
/// It emits a JSON array of `{ name, passed, actual }`, which is safe to parse
/// on the trusted side. The expected values live only in the harness, never in
/// the browser.
///
/// If a test case provides an `input`, the solution is treated as a function
/// and applied to it; otherwise the solution's value is compared directly.
pub fn build_harness(task: &TaskSpec) -> String {
    let mut cases = String::new();
    for t in &task.tests {
        let actual_expr = match &t.input {
            Some(input) => format!("solution ({input})"),
            None => "solution".to_string(),
        };
        cases.push_str(&format!(
            "  (let actual = {actual}; expected = ({expected}); in {{ name = {name}; passed = actual == expected; actual = actual; }})\n",
            actual = actual_expr,
            expected = t.expected,
            name = nix_string(&t.name),
        ));
    }

    format!("let\n  solution = import ./{SOLUTION_FILE};\nin [\n{cases}]\n")
}

/// Escapes a Rust string into a Nix double-quoted string literal.
fn nix_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '$' => out.push_str("\\$"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// One raw case as produced by the harness JSON.
#[derive(Debug, Deserialize)]
pub struct RawCase {
    pub name: String,
    pub passed: bool,
    #[serde(default)]
    pub actual: serde_json::Value,
}

/// Parses the harness stdout (a JSON array) into raw cases.
pub fn parse_output(stdout: &str) -> anyhow::Result<Vec<RawCase>> {
    let cases: Vec<RawCase> = serde_json::from_str(stdout.trim())?;
    Ok(cases)
}

/// The argv used to evaluate the harness inside the sandbox.
pub fn eval_argv(harness_file: &str) -> Vec<String> {
    vec![
        "nix-instantiate".into(),
        "--eval".into(),
        "--strict".into(),
        "--json".into(),
        // Read-only workspace mount; disable any impure/network behaviour.
        "--option".into(),
        "sandbox".into(),
        "true".into(),
        harness_file.into(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lessons::model::{TaskKind, TestCase};

    fn task_with(tests: Vec<TestCase>) -> TaskSpec {
        TaskSpec {
            id: "t".into(),
            title: "t".into(),
            kind: TaskKind::NixEval,
            instructions: String::new(),
            starter: String::new(),
            hints: Vec::new(),
            examples: Vec::new(),
            timeout_seconds: 5,
            tests,
        }
    }

    #[test]
    fn builds_function_harness() {
        let task = task_with(vec![TestCase {
            name: "adds".into(),
            input: Some("{ a = 2; b = 3; }".into()),
            expected: "5".into(),
            check: None,
        }]);
        let h = build_harness(&task);
        assert!(h.contains("import ./solution.nix"));
        assert!(h.contains("solution ({ a = 2; b = 3; })"));
        assert!(h.contains("expected = (5)"));
        assert!(h.contains("name = \"adds\""));
        assert!(h.contains("passed = actual == expected"));
    }

    #[test]
    fn builds_value_harness_without_input() {
        let task = task_with(vec![TestCase {
            name: "value".into(),
            input: None,
            expected: "42".into(),
            check: None,
        }]);
        let h = build_harness(&task);
        assert!(h.contains("actual = solution;"));
    }

    #[test]
    fn escapes_nix_strings() {
        assert_eq!(nix_string("a\"b"), "\"a\\\"b\"");
        assert_eq!(nix_string("x${y}"), "\"x\\${y}\"");
    }

    #[test]
    fn parses_harness_json() {
        let out = r#"[{"name":"adds","passed":true,"actual":5}]"#;
        let cases = parse_output(out).unwrap();
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].name, "adds");
        assert!(cases[0].passed);
        assert_eq!(cases[0].actual, serde_json::json!(5));
    }
}
