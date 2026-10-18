# AGENTS.md

Guidance for AI coding agents working in this repository.

## Hard rules

### 1. Never build locally

Do **not** run local builds or any command that compiles, links, or runs the
project's code. This includes (but is not limited to):

- `cargo build`, `cargo check`, `cargo test`, `cargo run`, `cargo clippy`
- `rustc`, `make`, `just`, or any wrapper script that invokes them
- Running the compiled binary (`./dcli`, `target/...`, etc.)
- Installing a toolchain or entering a dev shell solely to compile

Do not ask to build either — assume building is out of scope. If a change needs
verification, rely on reading code, static reasoning, and the changes
themselves. CI (or the human) is responsible for compiling and testing.

### 2. Plan first, get approval, then implement

Never implement a change without first presenting a plan and receiving explicit
approval. For every task:

1. **Investigate** the relevant files and understand the current behavior.
2. **Present a plan**: what you will change, which files, the approach, and any
   trade-offs or open questions.
3. **Wait for approval** before making any edits. Do not start editing while
   waiting.
4. Only after approval, implement exactly what was agreed. If the scope changes
   mid-implementation, stop and get approval for the revised plan.

Do not make "quick" edits, speculative changes, or drive-by refactors without
approval — even if they seem obvious or small.
