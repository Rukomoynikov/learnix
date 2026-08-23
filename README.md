# Learn Nix

A Rust learning platform that teaches Nix (the language and package manager)
by having learners write real Nix, run it in an **isolated sandbox**, and get
instant, structured feedback.

The core design principle:

> The lesson definition describes **what** constitutes success.
> The trusted Rust grader decides **whether** it succeeded.
> Docker decides **where** potentially hostile Nix gets executed.

These three responsibilities live in separate modules (`lessons`, `grading`,
`sandbox`) and never collapse into one.

## Stack

- **Axum** + **Tokio** — web server
- **Askama** — server-rendered HTML templates
- **HTMX** — submit + result/history updates without a SPA
- **CodeMirror 6** — bundled Nix editor with syntax highlighting
- **SQLx** + **SQLite** — user state only (lessons stay in the repo)
- **pulldown-cmark** — Markdown lessons
- **Docker** + pinned `ghcr.io/nixos/nix` image — the Nix runner

## Architecture

```
Browser → Axum web app → { lessons (files), SQLite, Grader } → Sandbox → Docker → isolated Nix container
```

- `src/lessons/` — loads & validates the curriculum from `content/` (Markdown +
  `task.toml`) at startup.
- `src/grading/` — the trusted grader. Builds a Nix harness, interprets the raw
  result, and maps it to a structured `GradeResult`. Pure logic is unit-tested.
- `src/sandbox/` — the `Sandbox` trait and `DockerSandbox`. Application logic
  depends only on the trait, so the runner can move to a standalone service
  later without rewriting the lesson system.
- `src/db/` — SQLx queries for users, progress and submissions.
- `src/routes/` — home, lesson, and submission handlers.

## Lessons live in the repository

Lessons are **not** stored in the database — they are files under `content/`:

```
content/
├── 01-expressions/      { lesson.md, task.toml }
├── 02-attribute-sets/
├── 03-let-in/
├── 04-functions/        ← the flagship "Nix functions" lesson
├── 05-builtins/
├── 06-derivations/
├── 07-package-something/
└── 08-development-environments/
```

This gives lessons git history, code review, and CI testability. The database
only stores user state.

### `task.toml`

```toml
id = "nix-functions-01"
title = "Create an add function"
type = "nix_eval"          # nix_eval | nix_build | nix_command | output
instructions = "…"
starter = "{ a, b }:\n# your code here"
hints = ["Start with the function argument pattern."]
timeout_seconds = 5

[[examples]]                # learner-facing; editable and run without grading
id = "function-application"
title = "Apply a function"
description = "Change the arguments and inspect the result."
type = "nix_eval"          # nix_eval | nix_build
source = "({ a, b }: a + b) { a = 2; b = 3; }"
result = "value"           # value | file | run

[[tests]]                   # trusted; never sent to the browser
name = "adds two positive numbers"
input = "{ a = 2; b = 3; }" # optional: applies the solution as a function
expected = "5"
```

Build examples use `result = "file"` or `result = "run"` with a safe relative
`result_path`. Example runs use the same isolated sandbox as submissions, but
are not persisted and never update lesson progress.

## Security: submissions are treated as malicious

Every execution runs under `DockerSandbox` with:

- `--network none`
- `--cap-drop ALL` (then only `CHOWN`, `DAC_OVERRIDE`, `FOWNER` re-added — the
  minimum the Nix image needs to set up `/nix/store`), `--security-opt
  no-new-privileges`
- `--memory`, `--cpus`, `--pids-limit`
- writable tmpfs at `/tmp` + read-only workspace mount
- a hard wall-clock timeout enforced by Rust (kills the container)
- a source-size limit
- **never** `--privileged`, **never** the Docker socket inside the grader

See `src/sandbox/docker.rs` (the flag set is unit-tested).

## Running

```bash
# 1. Install and bundle the browser editor
npm ci
npm run build

# Optional while editing frontend/editor.js
npm run watch

# 2. Pull the pinned grader image (only needed for actual grading)
docker pull ghcr.io/nixos/nix:2.35.2

# 3. Run the app
cargo run
# open http://127.0.0.1:3000
```

Configuration via env vars: `CONTENT_DIR`, `DATABASE_URL`, `NIX_IMAGE`,
`BIND_ADDR`.

Or via Docker Compose (MVP mounts the Docker socket into the web container —
replace with a dedicated rootless runner in production):

```bash
docker compose up --build
```

## Tests

```bash
cargo test
```

Unit tests cover the lesson loader/validation, the Nix harness builder and
result parser, the grader status mapping (pass / test-failure / timeout /
syntax vs eval error / infra error), recent attempt history, diagnostic
normalization, trusted-result serialization, and sandbox hardening flags — none
of which require a running Docker daemon.

The frontend bundle is checked independently:

```bash
npm ci
npm run build
```

## Roadmap

The MVP delivers the complete learning loop
(**Read → Write Nix → Run in Docker → Verify → Feedback**) plus the polish
phase: CodeMirror, progressive hints, reset, recent attempt history, and richer
Nix diagnostics. Next up: the `nix_command` grader, authentication, and chapter
9 (flakes).
