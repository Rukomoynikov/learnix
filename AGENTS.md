# Learn Nix — Agent Instructions

Interactive Nix learning platform: learners read Markdown lessons, write Nix in a
textarea, submit, and get structured feedback from an isolated Docker grader.

See `ProjectPlan.md` for the full product/architecture vision and `README.md` for
setup and stack details.

## Design principle (do not violate)

Three responsibilities stay separate:

1. **Lessons** (`content/`, `src/lessons/`) — define *what* success looks like
2. **Grading** (`src/grading/`) — decide *whether* a submission succeeded (trusted)
3. **Sandbox** (`src/sandbox/`) — decide *where* untrusted code runs

Never evaluate learner Nix in the web process. Never send test `expected` values
to the browser. Never collapse grading logic into route handlers.

## Current status

**MVP learning loop and polish phase are complete** (Read → Write Nix → Run in
Docker → Verify → Feedback, plus CodeMirror, progressive hints, reset, recent
attempt history, and richer Nix diagnostics).

Shipped curriculum (chapters 1–8):

| # | Slug | Grader | Topic |
|---|------|--------|-------|
| 1 | `01-expressions` | `nix_eval` | Nix values and expressions |
| 2 | `02-attribute-sets` | `nix_eval` | Lists and attribute sets |
| 3 | `03-let-in` | `nix_eval` | `let` / `in` bindings |
| 4 | `04-functions` | `nix_eval` | Functions |
| 5 | `05-builtins` | `nix_eval` | `builtins.*` |
| 6 | `06-derivations` | `nix_build` | Derivations (first real builds) |
| 7 | `07-package-something` | `nix_build` | Package bundled source (build + run) |
| 8 | `08-development-environments` | `nix_build` | Reproducible development environments |

Implemented infrastructure:

- Axum + Askama + HTMX UI with sequential chapter unlocking
- Lesson loader (Markdown + `task.toml`, validated at startup)
- SQLite via SQLx (users, progress, submissions) — single seeded MVP user
- `DockerSandbox` with hardened `docker run` flags
- `nix_eval` and `nix_build` graders with unit-tested harness builders and
  result interpreters

**Not yet implemented** (next milestones from `ProjectPlan.md`):

- Chapter 9+ curriculum (flakes)
- `nix_command` grader (`TaskKind::NixCommand` returns internal error today)
- Authentication (all visitors share `DEFAULT_USER_ID`)

When adding features, extend existing modules rather than introducing parallel
systems.

## Repository layout

```
src/
  main.rs              # startup: load curriculum, connect DB, bind server
  app.rs               # AppState + router
  routes/              # home, lesson page, HTMX submit handler
  lessons/             # Curriculum loader, TaskSpec model
  grading/             # Grader dispatch, nix_eval, nix_build, result types
  sandbox/             # Sandbox trait + DockerSandbox
  db/                  # SQLx queries, progress + submissions

content/NN-slug/       # lesson.md + task.toml per chapter
templates/             # Askama HTML (base, home, lesson, result fragment)
static/                # CSS
migrations/            # SQLite schema
grader/                # (reserved) custom grader image — MVP uses official Nix image
ProjectPlan.md         # authoritative product/architecture doc
```

## Commands

```bash
# Build the browser editor (first run, or after frontend changes)
npm ci
npm run build

# Pull the pinned Nix image (required for live grading)
docker pull ghcr.io/nixos/nix:2.35.2

# Run the app
cargo run
# → http://127.0.0.1:3000

# Unit tests (no Docker daemon needed)
cargo test

# Watch the editor bundle during frontend work
npm run watch

# Docker Compose (mounts Docker socket into web container — dev/MVP only)
docker compose up --build
```

Environment variables: `CONTENT_DIR`, `DATABASE_URL`, `NIX_IMAGE`, `BIND_ADDR`.

## Adding a lesson

1. Create `content/NN-slug/` with numeric prefix for ordering.
2. Add `lesson.md` (explanation) and `task.toml` (challenge spec).
3. Restart the app — `Curriculum::load` validates at startup and fails fast on
   duplicate ids/orders or malformed TOML.

### `task.toml` shape

```toml
id = "unique-task-id"
title = "Challenge title"
type = "nix_eval"          # nix_eval | nix_build | nix_command | output
instructions = "…"
starter = "…"              # pre-filled editor content
timeout_seconds = 5

[[tests]]
name = "human-readable case name"
input = "{ a = 1; }"       # optional: apply solution as a function
expected = "42"            # trusted; never exposed to the browser

# nix_build only:
# check = "is_derivation" | "builds" | "output_contains" | "run_output"
```

For `nix_build`, allow longer `timeout_seconds` (derivations need ~120s). Builds
run offline (`--option substitute false`); keep exercises self-contained.

## Grader types

| Type | Module | Harness | When to use |
|------|--------|---------|-------------|
| `nix_eval` | `grading/nix_eval.rs` | Nix `harness.nix` → JSON | expressions, functions, builtins |
| `nix_build` | `grading/nix_build.rs` | POSIX `grade.sh` → JSON | derivations, packaging |
| `nix_command` | — | not implemented | dev environments, nix-shell |
| `output` | via `nix_eval` | same as eval | non-Nix auto-verifiable exercises |

Grading flow: build harness from trusted `task.toml` → `Sandbox::run` → parse
stdout JSON → map to `GradeResult` with `SubmissionStatus`.

Statuses: `Passed`, `TestFailure`, `CompileError`, `EvaluationError`, `Timeout`,
`InternalError`.

## Security (submissions are malicious)

Every sandbox run must keep:

- `--network none`, `--cap-drop ALL` (+ minimal re-adds for Nix store setup)
- `--security-opt no-new-privileges`
- memory / CPU / pids limits
- read-only workspace mount, writable tmpfs at `/tmp`
- Rust-enforced wall timeout and source-size cap
- **never** `--privileged`, **never** Docker socket inside the grader

If you change sandbox flags, update the unit tests in `sandbox/docker.rs`.

## Code conventions

- **Rust 2021**, `anyhow` for app errors, `thiserror` where appropriate
- Keep pure grading logic in testable functions (`interpret_*_output`,
  `build_harness`, `docker_args`) separate from async I/O
- Match existing module boundaries; prefer small, focused diffs
- Unit-test harness generation and result parsing — most tests should not need
  Docker
- Askama templates for HTML; HTMX for submit/result swap (`POST
  /lessons/:slug/submit`)
- Sequential unlocking is enforced server-side in `routes/submissions.rs` and
  `routes/mod.rs::is_unlocked` — keep UI and API in sync

## Common tasks

**New eval lesson:** add `content/`, use `type = "nix_eval"`, write `[[tests]]`
with Nix `input`/`expected`. No Rust changes unless adding a new check kind.

**New build lesson:** add `content/`, use `type = "nix_build"`, define checks
(`is_derivation`, `builds`, `output_contains`, `run_output`). Bump
`timeout_seconds`. Verify offline build works in the pinned Nix image.

**New grader kind:** add harness builder + `interpret_*_output` with tests,
wire into `Grader::grade` in `grading/grader.rs`, extend `TaskKind` / validation
if needed.

**UI change:** edit `templates/` and `static/app.css`. Result fragment lives in
`templates/components/result.html`.

## References

- `ProjectPlan.md` — curriculum roadmap, submission lifecycle, DB model, MVP order
- `README.md` — architecture diagram, security summary, env vars
- Latest commit `Derivations` — chapter 6 + `nix_build` grader
