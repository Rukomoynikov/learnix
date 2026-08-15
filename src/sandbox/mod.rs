pub mod docker;

use std::time::Duration;

use async_trait::async_trait;
pub use docker::DockerSandbox;

/// Resource limits applied to a single untrusted execution.
///
/// Submissions are treated as *malicious*: every knob here exists to bound the
/// blast radius of a hostile submission (e.g. `let x = x; in x`, fork bombs, or
/// giant recursive computations).
#[derive(Debug, Clone)]
pub struct Limits {
    /// Hard wall-clock timeout. Enforced by the caller *and* passed to the runtime.
    pub wall_timeout: Duration,
    /// Memory ceiling, e.g. "256m".
    pub memory: String,
    /// CPU quota, e.g. "1.0".
    pub cpus: String,
    /// Maximum number of processes/threads.
    pub pids: u32,
    /// Maximum size (bytes) of the submitted source we are willing to run.
    pub max_source_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            wall_timeout: Duration::from_secs(10),
            memory: "256m".to_string(),
            cpus: "1.0".to_string(),
            pids: 64,
            max_source_bytes: 64 * 1024,
        }
    }
}

/// A request to run something inside the sandbox.
///
/// The grader decides *what* to run (which files and which argv); the sandbox
/// only decides *where* — inside an isolated, resource-limited environment.
#[derive(Debug, Clone)]
pub struct SandboxRequest {
    /// Files to materialise in the workspace, as (relative path, contents).
    pub files: Vec<(String, String)>,
    /// The command to run inside the sandbox workspace.
    pub argv: Vec<String>,
    /// Resource limits for this execution.
    pub limits: Limits,
}

/// The raw result of a sandboxed execution. Interpretation is left to the grader.
#[derive(Debug, Clone)]
pub struct SandboxOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
}

/// Abstraction over "where untrusted code runs".
///
/// The application logic depends only on this trait, not on Docker. Moving the
/// runner into a standalone service later won't require rewriting the lesson or
/// grading systems.
#[async_trait]
pub trait Sandbox: Send + Sync {
    async fn run(&self, req: SandboxRequest) -> anyhow::Result<SandboxOutput>;
}
