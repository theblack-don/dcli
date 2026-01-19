# Repository Guidelines
Reference dcli/.claude/CLAUDE.md
## Project Structure & Module Organization
- `src/` is the Rust source (CLI, TUI, config, sharing, etc.).
- `docs/` contains feature guides and developer notes.
- `examples/` holds sample configs and usage examples.
- `target/` is build output (local only; do not commit).

## Build, Test, and Development Commands
- `cargo build` builds the CLI binary.
- `cargo install --path . --force` installs the updated binary to `~/.cargo/bin/dcli` (required after code changes so tests use the latest build).
- `cargo run -- <args>` runs the CLI from source (example: `cargo run -- sync --dry-run`).
- `cargo run -- tui` launches the TUI (see `docs/dev/TUI_PROGRESS.md`).
- `cargo test` runs Rust tests (if present).
- `./install.sh` installs to `/usr/local/bin` for production use (requires sudo).

## Coding Style & Naming Conventions
- Rust 2021 edition; follow rustfmt defaults (4-space indent, standard layout).
- Types and traits use `UpperCamelCase`; functions and modules use `snake_case`.
- Keep files focused by feature area (e.g., `src/tui/`, `src/commands/`, `src/sharing/`).

## Testing Guidelines
- No dedicated `tests/` directory is present yet; add unit tests with `#[test]` in relevant modules or create `tests/` as needed.
- Prefer validating CLI behavior with `--dry-run` flags when changing sync or merge logic.
- After code changes, run `cargo build` and `cargo install --path . --force`, then validate via `dcli --help` or a dry run (for example: `dcli sync --dry-run`).
- Run `cargo test` before submitting if you add tests.

## Commit & Pull Request Guidelines
- Commit messages in this repo are short, imperative, and capitalized (e.g., “Fix progress animation”).
- Keep commits scoped to a single change when possible.
- PRs should include a clear summary, testing notes, and screenshots for TUI changes.

## Architecture Pointers
- CLI entry point and dispatch live in `src/main.rs`; commands live in `src/commands/`.
- Config loading and imports are centralized in `src/config/mod.rs`.
- Sync logic is in `src/commands/sync.rs`; TUI state is in `src/tui/`.

## Configuration & Safety Tips
- This tool manages system packages; default to `--dry-run` when changing sync-related behavior.
- Keep documentation updates alongside behavior changes in `docs/` and `README.md`.
