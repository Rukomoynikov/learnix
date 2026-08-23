use std::process::Stdio;
use std::time::Instant;

use anyhow::{Context, Result};
use async_trait::async_trait;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use uuid::Uuid;

use super::{Sandbox, SandboxOutput, SandboxRequest};

/// Runs untrusted submissions inside a locked-down Nix Docker container.
///
/// Hardening applied to every run (submissions are assumed hostile):
/// - `--network none`        no network access
/// - `--cap-drop ALL`        drop all Linux capabilities, then re-add only the
///   three the Nix image needs to set up `/nix/store` on startup
///   (`CHOWN`, `DAC_OVERRIDE`, `FOWNER`)
/// - `--security-opt no-new-privileges`
/// - `--memory` / `--cpus` / `--pids-limit`  bound resource usage
/// - a small writable tmpfs at `/tmp`; the workspace is mounted read-only
/// - never `--privileged`, never the Docker socket
///
/// A hard wall-clock timeout is additionally enforced by Rust.
#[derive(Debug, Clone)]
pub struct DockerSandbox {
    /// Pinned Nix image, e.g. `ghcr.io/nixos/nix:2.35.2`.
    pub image: String,
    /// Docker binary (usually just `docker`).
    pub docker_bin: String,
}

impl DockerSandbox {
    pub fn new(image: impl Into<String>) -> Self {
        DockerSandbox {
            image: image.into(),
            docker_bin: "docker".to_string(),
        }
    }

    /// Builds the `docker run` argument vector for a request. Extracted so the
    /// hardening flags can be unit-tested without a running Docker daemon.
    pub fn docker_args(
        &self,
        req: &SandboxRequest,
        host_workspace: &str,
        name: &str,
    ) -> Vec<String> {
        let l = &req.limits;
        let mut args: Vec<String> = vec![
            "run".into(),
            "--rm".into(),
            "--name".into(),
            name.into(),
            // --- isolation / hardening ---
            "--network".into(),
            "none".into(),
            "--cap-drop".into(),
            "ALL".into(),
            // The Nix image chowns/repairs /nix/store on first run; grant only
            // the minimal capabilities that requires. Everything else stays
            // dropped.
            "--cap-add".into(),
            "CHOWN".into(),
            "--cap-add".into(),
            "DAC_OVERRIDE".into(),
            "--cap-add".into(),
            "FOWNER".into(),
            "--security-opt".into(),
            "no-new-privileges".into(),
            "--tmpfs".into(),
            "/tmp:size=64m".into(),
            // --- resource limits ---
            "--memory".into(),
            l.memory.clone(),
            "--memory-swap".into(),
            l.memory.clone(),
            "--cpus".into(),
            l.cpus.clone(),
            "--pids-limit".into(),
            l.pids.to_string(),
            // --- workspace (read-only) ---
            "--volume".into(),
            format!("{host_workspace}:/workspace:ro"),
            "--workdir".into(),
            "/workspace".into(),
            self.image.clone(),
        ];
        args.extend(req.argv.iter().cloned());
        args
    }
}

#[async_trait]
impl Sandbox for DockerSandbox {
    async fn run(&self, req: SandboxRequest) -> Result<SandboxOutput> {
        // Enforce the source-size limit before we ever touch Docker.
        let total: usize = req.files.iter().map(|(_, c)| c.len()).sum();
        if total > req.limits.max_source_bytes {
            anyhow::bail!(
                "submission too large: {} bytes (max {})",
                total,
                req.limits.max_source_bytes
            );
        }

        // Materialise the workspace on the host in a private temp dir.
        let workspace = std::env::temp_dir().join(format!("learnnix-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&workspace)
            .with_context(|| format!("creating workspace {}", workspace.display()))?;
        for (rel, contents) in &req.files {
            let path = workspace.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, contents)
                .with_context(|| format!("writing {}", path.display()))?;
        }

        let name = format!("learnnix-{}", Uuid::new_v4());
        let host_workspace = workspace.to_string_lossy().to_string();
        let args = self.docker_args(&req, &host_workspace, &name);

        let start = Instant::now();
        let mut child = Command::new(&self.docker_bin)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("spawning {}", self.docker_bin))?;

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.shutdown().await;
        }

        let wait = tokio::time::timeout(req.limits.wall_timeout, child.wait_with_output());

        let result = match wait.await {
            Ok(output) => {
                let output = output.context("waiting for docker")?;
                let _ = std::fs::remove_dir_all(&workspace);
                SandboxOutput {
                    stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                    stderr: String::from_utf8_lossy(&output.stderr).to_string(),
                    exit_code: output.status.code(),
                    timed_out: false,
                    duration_ms: start.elapsed().as_millis() as u64,
                }
            }
            Err(_elapsed) => {
                // Timed out: forcibly kill the container, then clean up.
                let _ = Command::new(&self.docker_bin)
                    .args(["kill", &name])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await;
                let _ = std::fs::remove_dir_all(&workspace);
                SandboxOutput {
                    stdout: String::new(),
                    stderr: "execution timed out".to_string(),
                    exit_code: None,
                    timed_out: true,
                    duration_ms: start.elapsed().as_millis() as u64,
                }
            }
        };

        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::Limits;

    fn req() -> SandboxRequest {
        SandboxRequest {
            files: vec![("solution.nix".into(), "42".into())],
            argv: vec!["nix-instantiate".into(), "--eval".into()],
            limits: Limits::default(),
        }
    }

    #[test]
    fn applies_all_hardening_flags() {
        let sb = DockerSandbox::new("ghcr.io/nixos/nix:2.35.2");
        let args = sb.docker_args(&req(), "/tmp/ws", "job1");
        let joined = args.join(" ");
        assert!(joined.contains("--network none"));
        assert!(joined.contains("--cap-drop ALL"));
        // Only the minimal caps the Nix image needs are re-added.
        assert!(joined.contains("--cap-add CHOWN"));
        assert!(joined.contains("--cap-add DAC_OVERRIDE"));
        assert!(joined.contains("--cap-add FOWNER"));
        assert!(joined.contains("--security-opt no-new-privileges"));
        assert!(joined.contains("--pids-limit"));
        assert!(joined.contains("--memory 256m"));
        // Never privileged, never mounting the docker socket.
        assert!(!joined.contains("--privileged"));
        assert!(!joined.contains("docker.sock"));
        // Workspace is mounted read-only.
        assert!(joined.contains("/tmp/ws:/workspace:ro"));
        // argv is appended after the image.
        assert!(joined.ends_with("nix-instantiate --eval"));
    }
}
