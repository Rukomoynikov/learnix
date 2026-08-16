’d structure this as a Rust learning platform with an isolated Nix grader. The important architectural decision is that the Rust application manages lessons, users, progress, and grading orchestration, but never evaluates submitted Nix code itself.
1. Product flow
A user sees a curriculum such as:
Nix Fundamentals
├── 1. What is Nix?
├── 2. Nix values and expressions
├── 3. let / in and attribute sets
├── 4. Functions
├── 5. Imports and builtins
├── 6. Derivations
├── 7. Packages and nixpkgs
├── 8. Development shells
├── 9. Flakes
└── 10. Package a real application
Each lesson has:
┌───────────────────────────────┐
│ Lesson                        │
│                               │
│ Explanation                   │
│ Examples                      │
│ Notes / warnings              │
│                               │
├───────────────────────────────┤
│ Challenge                     │
│                               │
│ Task description              │
│                               │
│ ┌───────────────────────────┐ │
│ │ solution.nix              │ │
│ │                           │ │
│ │ { ... }                   │ │
│ └───────────────────────────┘ │
│                               │
│       [ Run / Submit ]        │
│                               │
│ ✓ 4 tests passed             │
└───────────────────────────────┘
A chapter becomes completed only after its challenge passes.
I would initially keep lessons sequential: passing chapter 3 unlocks chapter 4.
2. Rust architecture
For a fresh Rust project, I would keep the MVP deliberately small:
Axum
Tokio
Askama templates
HTMX / small amount of JS
SQLx
SQLite
Markdown lessons
Docker-based Nix runner
There is no strong reason to introduce React/Next/etc. for the first version. A Rust-rendered application with a little JavaScript for the editor and submission status is considerably easier to maintain.
The eventual architecture:
                    Browser
                       │
                       ▼
                 ┌───────────┐
                 │ Rust/Axum │
                 │ Web App   │
                 └─────┬─────┘
                       │
          ┌────────────┼─────────────┐
          ▼            ▼             ▼
       Lessons       SQLite       Submission
       Markdown      /Postgres       Queue
                                     │
                                     ▼
                               ┌────────────┐
                               │   Runner   │
                               └─────┬──────┘
                                     │
                                  Docker
                                     │
                                     ▼
                            ┌────────────────┐
                            │ Isolated Nix   │
                            │   container    │
                            └────────────────┘
The runner is the only component allowed to execute submissions.
3. Keep lessons in the repository
I would not put lesson content in the database initially.
Instead:
content/
├── 01-introduction/
│   ├── lesson.md
│   └── task.toml
│
├── 02-values/
│   ├── lesson.md
│   └── task.toml
│
├── 03-attribute-sets/
│   ├── lesson.md
│   └── task.toml
│
└── 04-functions/
    ├── lesson.md
    └── task.toml
This gives us:
Git history for lessons.
Code review for exercises.
No admin CMS needed.
Easy testing of every exercise in CI.
Exercises can be changed alongside their graders.
The database only needs to store user state.
4. Task specification
Each challenge should describe what the user must produce, not arbitrary shell commands that get executed on the host.
For example:
id = "nix-functions-01"
title = "Create an add function"
type = "nix_eval"

instructions = """
Create a Nix function accepting an attribute set with
`a` and `b` and return their sum.
"""

starter = """
{ a, b }:
# your code here
"""

timeout_seconds = 5
The trusted grading configuration can then contain cases similar to:
[[tests]]
input = "{ a = 2; b = 3; }"
expected = "5"

[[tests]]
input = "{ a = -10; b = 20; }"
expected = "10"

[[tests]]
input = "{ a = 100; b = 25; }"
expected = "125"
The browser doesn't need to receive those expected results.
5. Multiple grader types
A single grading mechanism won't work for every Nix lesson.
I'd introduce this model immediately:
enum TaskKind {
    NixEval,
    NixBuild,
    NixCommand,
    Output,
}
NixEval
For language exercises.
User writes:
{ a, b }:
  a + b
The grader effectively evaluates:
let
  solution = import ./solution.nix;
in
solution { a = 10; b = 5; }
and checks that the result is 15.
This is ideal for:
strings
lists
attrsets
functions
recursion
builtins
imports
Nix provides evaluator restrictions such as restrict-eval, which can further constrain evaluator filesystem access.
NixBuild
Later lessons should require the student to produce an actual derivation.
For example:
Create a derivation that produces /bin/hello.
The grader runs something like:
nix build --no-link -f solution.nix
and then verifies the result.
Possible tests:
✓ evaluates to a derivation
✓ derivation builds successfully
✓ result contains /bin/hello
✓ running /bin/hello returns expected output
This proves they understand Nix rather than merely returning an expected JSON value.
NixCommand
Useful for package-manager lessons.
Example lesson:
Create a development environment containing jq and curl.
The grading harness can inspect the resulting environment rather than letting the student decide what host command should execute.
Output
For chapters where Nix isn't appropriate.
For example, an introductory conceptual exercise might ask them to transform something or provide a specific output.
I would still make these automatically verifiable rather than introducing manual grading.
6. Docker Nix environment
Nix currently provides an official container image through GHCR, e.g. ghcr.io/nixos/nix; the Nix documentation explicitly documents running Nix through Docker.
Our grader image could conceptually be:
FROM ghcr.io/nixos/nix:<pinned-version>

COPY runner/ /runner/
COPY fixtures/ /fixtures/

WORKDIR /workspace

ENTRYPOINT ["/runner/grade"]
For production I would pin the exact Nix version—and ideally the image digest—rather than depend on latest.
More importantly, dependencies needed by exercises should already exist in the image.
Then submissions can run with:
network disabled
+
preloaded Nix store/dependencies
That makes exercises reproducible and prevents someone's result from changing because nixpkgs changed upstream.
7. A grading execution
Suppose the user submits:
{ name }:
"Hello ${name}"
The Rust app creates something equivalent to:
/tmp/submission-8319/
└── solution.nix
Then the runner starts:
Nix grader container
│
├── /workspace/solution.nix
│
└── trusted grading harness
And executes test cases separately:
Test #1
solution { name = "Alice"; }
→ "Hello Alice"
✓

Test #2
solution { name = ""; }
→ "Hello "
✓

Test #3
solution { name = "Nix"; }
→ "Hello Nix"
✓
The runner returns structured data:
{
  "passed": true,
  "tests": [
    {
      "name": "basic name",
      "passed": true
    },
    {
      "name": "empty name",
      "passed": true
    }
  ],
  "duration_ms": 184
}
Rust persists that result.
8. Treat submissions as malicious
This is one of the most important parts of this application.
People can submit things intentionally designed to consume resources or escape restrictions.
For example:
let
  x = x;
in
x
or massive recursive computations.
Every execution therefore needs limits.
At minimum:
network:       disabled
CPU:           limited
memory:        limited
process count: limited
wall timeout:  limited
source size:   limited

capabilities:  dropped
privileged:    NEVER
host FS:       unavailable
Docker socket: NEVER available inside grader
Docker supports CPU/memory/PID constraints, and its documentation specifically recommends resource limits rather than allowing containers unrestricted host resources.
Likewise, --privileged gives containers extremely broad capabilities and should not be used for this runner.
I'd use things equivalent to:
--network none
--cap-drop ALL
--security-opt no-new-privileges
--memory ...
--cpus ...
--pids-limit ...
plus a hard timeout enforced by Rust.
9. Separate the Docker runner
There's another security boundary that's easy to miss.
If our web server has:
/var/run/docker.sock
mounted into it, compromising the web server can effectively give an attacker control over Docker.
So the long-term architecture should be:
Web server
     │
     │ restricted internal protocol
     ▼
Runner service
     │
     ▼
Rootless Docker
Docker's rootless mode runs both the daemon and containers without root privileges specifically to reduce daemon/runtime risk.
For the local MVP, spawning Docker from Rust is reasonable.
But I'll design the Rust interface as:
Sandbox
   │
   └── DockerSandbox
so we don't couple application logic to Docker.
Conceptually:
trait Sandbox {
    async fn execute(
        &self,
        submission: Submission,
        task: Task,
    ) -> ExecutionResult;
}
Then moving it into a standalone runner later won't require rewriting the lesson system.
10. Submission lifecycle
I would model submissions explicitly:
Queued
  │
  ▼
Running
  │
  ├─────────────┐
  ▼             ▼
Passed         Failed
                 │
                 ├── CompileError
                 ├── EvaluationError
                 ├── TestFailure
                 ├── Timeout
                 └── InternalError
This lets the UI give useful feedback.
Instead of:
Wrong answer.
the learner gets:
2 / 3 tests passed

✓ handles positive numbers
✓ handles negative numbers

✗ handles zero

Expected:
0

Received:
null
Nix parser/evaluator errors should also be shown, suitably sanitized.
11. Database model
A very small schema is enough initially.
users
id
email
created_at
lesson_progress
user_id
lesson_id
status
completed_at
attempt_count
submissions
id
user_id
lesson_id

source

status
passed
stdout
stderr
result_json

duration_ms
created_at
Lessons themselves remain files.
SQLite is sufficient for the first application.
If this later runs multiple web/worker instances, moving SQLx from SQLite to Postgres is straightforward enough.
12. Rust project layout
I'd aim for something around:
.
├── Cargo.toml
│
├── src/
│   ├── main.rs
│   ├── app.rs
│   │
│   ├── routes/
│   │   ├── mod.rs
│   │   ├── home.rs
│   │   ├── lessons.rs
│   │   └── submissions.rs
│   │
│   ├── lessons/
│   │   ├── mod.rs
│   │   ├── loader.rs
│   │   └── model.rs
│   │
│   ├── grading/
│   │   ├── mod.rs
│   │   ├── grader.rs
│   │   ├── nix_eval.rs
│   │   ├── nix_build.rs
│   │   └── result.rs
│   │
│   ├── sandbox/
│   │   ├── mod.rs
│   │   └── docker.rs
│   │
│   └── db/
│       ├── mod.rs
│       └── models.rs
│
├── content/
│   ├── 01-introduction/
│   ├── 02-values/
│   ├── 03-attribute-sets/
│   └── ...
│
├── templates/
│   ├── base.html
│   ├── lesson.html
│   └── components/
│
├── static/
│
├── grader/
│   ├── Dockerfile
│   └── ...
│
├── migrations/
│
└── docker-compose.yml
That separation matters because grading answers how an exercise is tested, while sandbox answers where untrusted code runs.
Those shouldn't become the same module.
13. First curriculum
For an MVP I would ship fewer, higher-quality chapters rather than try to teach all of Nix immediately.
Chapter 1 — Expressions
Learn:
1 + 2

"hello"

true
Challenge:
Return the number 42 without using the literal `42`.
Chapter 2 — Lists and attribute sets
Learn:
{
  name = "nix";
  awesome = true;
}
Challenge:
Produce an attrset containing name, version, and languages.
Grader evaluates it as JSON.
Chapter 3 — let ... in
let
  name = "Nix";
in
"Hello ${name}"
Challenge asks them to construct a value from bindings.
Chapter 4 — Functions
{ name }:
"Hello ${name}"
The grader invokes their function with several inputs.
This is where the automated testing system starts becoming particularly useful.
Chapter 5 — Builtins
Teach things like:
builtins.map
builtins.filter
builtins.length
Challenge involves transforming data.
Chapter 6 — Derivations
Move from the Nix language to the Nix package manager.
Explain:
expression
    ↓
derivation
    ↓
build
    ↓
/nix/store/...
Challenge produces a real derivation.
Chapter 7 — Package something
Give them a tiny C/Rust/shell program already included in the exercise.
They write its Nix package.
The grader actually builds and runs it.
Chapter 8 — Development environments
Have them create an environment that exposes several required tools.
Chapter 9 — Flakes
Only after the student understands the underlying concepts.
Nix's own documentation describes flake.nix as a standard entry point declaring inputs and outputs, so it makes more sense pedagogically after expressions, packages, and environments rather than as chapter one.
14. MVP implementation order
I would build this in this exact order:
Axum application shell
routes
templates
static assets
Lesson loader
Markdown
task.toml
chapter ordering
validation at startup
Lesson reader UI
sidebar
Markdown rendering
solution textarea/editor
Docker Nix runner
official pinned Nix image
temporary submissions
timeout
network disabled
resource limits
nix_eval grader
structured test cases
JSON results
errors
Submissions + SQLite
Progress
completed lessons
chapter unlocking
nix_build grader
Authentication
Polish
CodeMirror
hints
reset solution
attempt history
better Nix error presentation
The useful milestone is #5. At that point we already have the complete learning loop:
Read → Write Nix → Run in Docker → Verify → Feedback
Everything afterward improves that loop.
One design principle I'd keep throughout
The lesson definition describes what constitutes success.
The trusted Rust grader decides whether it succeeded.
Docker decides where potentially hostile Nix gets executed.
Keeping those three responsibilities separate will prevent a lot of architectural pain later.
For the first implementation, I'd start with Axum + Askama + SQLite + repository Markdown/TOML lessons + a DockerSandbox abstraction, and build one complete “Nix functions” lesson end-to-end before adding the rest of the curriculum.
