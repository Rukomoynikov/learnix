use serde::{Deserialize, Serialize};

/// The execution mode for a learner-facing, editable lesson example.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExampleKind {
    NixEval,
    NixBuild,
}

/// What a successful example run should display to the learner.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExampleResultMode {
    #[default]
    Value,
    File,
    Run,
}

/// An editable example shown between the lesson explanation and challenge.
///
/// Unlike a test case, an example has no expected value and never contributes
/// to progress. Its source is intentionally sent to the browser.
#[derive(Debug, Clone, Deserialize)]
pub struct ExampleSpec {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(rename = "type")]
    pub kind: ExampleKind,
    pub source: String,
    #[serde(default)]
    pub result: ExampleResultMode,
    #[serde(default)]
    pub result_path: String,
    pub timeout_seconds: Option<u64>,
}

impl ExampleSpec {
    pub fn timeout_seconds(&self) -> u64 {
        self.timeout_seconds.unwrap_or(match self.kind {
            ExampleKind::NixEval => 5,
            ExampleKind::NixBuild => 120,
        })
    }
}

/// The kind of grader used for a challenge.
///
/// This determines *how* a submission is tested. It intentionally lives next to
/// the lesson definition (the "what constitutes success") and is independent of
/// the sandbox (the "where untrusted code runs").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    /// Evaluate a Nix expression / function and compare the resulting value.
    #[default]
    NixEval,
    /// Build a derivation and inspect the build result.
    NixBuild,
    /// Run a Nix command and inspect the produced environment.
    NixCommand,
    /// Non-Nix conceptual exercise that is still automatically verifiable.
    Output,
}

/// A single trusted grading case.
///
/// `input` and `expected` are raw Nix expressions. They are part of the trusted
/// grading configuration and are never sent to the browser.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TestCase {
    /// Human readable name shown to the learner (e.g. "handles negative numbers").
    pub name: String,
    /// Optional Nix expression the solution function is applied to.
    ///
    /// When absent, the solution is treated as a value and compared directly.
    #[serde(default)]
    pub input: Option<String>,
    /// The expected value expressed as a Nix expression.
    ///
    /// For `nix_build` tasks this is reused as the expected substring
    /// (`output_contains`) or the exact expected stdout (`run_output`), and is
    /// optional for structural checks like `is_derivation` / `builds`.
    #[serde(default)]
    pub expected: String,
    /// The kind of check to perform. Only meaningful for `nix_build` tasks.
    ///
    /// One of: `is_derivation`, `builds`, `output_contains`, `run_output`.
    /// `nix_eval` ignores this field and always compares values.
    #[serde(default)]
    pub check: Option<String>,
}

/// A challenge specification loaded from `task.toml`.
#[derive(Debug, Clone, Deserialize)]
pub struct TaskSpec {
    pub id: String,
    pub title: String,
    #[serde(rename = "type", default)]
    pub kind: TaskKind,
    pub instructions: String,
    #[serde(default)]
    pub starter: String,
    /// Progressive, learner-facing Markdown hints. These are intentionally
    /// separate from trusted tests and may safely be rendered in the browser.
    #[serde(default)]
    pub hints: Vec<String>,
    /// Editable, learner-facing examples. These are demonstrations, not tests.
    #[serde(default)]
    pub examples: Vec<ExampleSpec>,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    #[serde(default)]
    pub tests: Vec<TestCase>,
}

fn default_timeout() -> u64 {
    5
}

/// A bundled file shipped with a lesson (e.g. source code the learner packages).
#[derive(Debug, Clone)]
pub struct LessonAsset {
    /// Path relative to the lesson workspace, e.g. `src/greet.sh`.
    pub path: String,
    pub contents: String,
}

/// A fully loaded lesson: rendered explanation + challenge specification.
#[derive(Debug, Clone)]
pub struct Lesson {
    /// Stable slug derived from the directory name, e.g. `04-functions`.
    pub slug: String,
    /// Ordering index derived from the numeric directory prefix.
    pub order: u32,
    /// Rendered HTML of `lesson.md`.
    pub body_html: String,
    /// The challenge specification.
    pub task: TaskSpec,
    /// Extra files copied into the grading workspace alongside `solution.nix`.
    pub assets: Vec<LessonAsset>,
}

impl Lesson {
    pub fn title(&self) -> &str {
        &self.task.title
    }
}
