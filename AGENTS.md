# AGENTS.md

**alias** — Git-like aliases for any CLI program. A wrapper binary replaces the target executable, expands aliases, and forwards arguments. Rust 2024, MSRV 1.85, single binary. `make help-all` lists every command.

## Changing CLI behavior

1. Read the related cases in `tests/cli.rs`. Add an E2E test that demonstrates the change and run `cargo test --test cli <test_name> -- --exact`. Check that one test runs and fails for the expected reason.
2. Implement the change and rerun the same test until it passes.
3. Run `make check` locally. A feature is done when local checks and CI (Linux, Windows, macOS and MSRV) pass. Report unverified CI separately. Finish one feature before refactoring or starting another.

## E2E tests

For argument forwarding, use `Wrapper::fronting_argv_printer`, call `wrapper.run` and assert the target's argv with `stdout_lines(&output)`. Use `run_with` or `run_without` for environment changes.

Keep executable setup under the `EXECUTABLES` write lock in `Wrapper::fronting` and spawn through `execute` for the read lock. This prevents Linux `ETXTBSY` races.

## Invariants
- **Terminating**: `executable` pointing at the wrapper itself is an error before anything runs. Recursion through a shell alias stops at `ALIAS_DEPTH` (ceiling 16).
- **Portable**: platform-specific code lives behind `#[cfg]`.
- **Dependencies** — `toml` is the only runtime dependency. Use `std::process` and `std::env`.
- **Shell aliases (`!`)** need `SHELL` set (Windows: Git Bash, MSYS2, WSL). Absent `SHELL` yields an error message.
- **Arguments** split like git: `""` and `''` keep spaces inside one argument.
- **Config** is TOML: `config.toml` plus optional `override.toml`, both next to the wrapper binary.
- **`${VAR}`** in `executable` is expanded.

## Where to look
- `src/main.rs` — `get_handler()` routes to `--aliases`, `--version`, `--help`, default, error handlers
- `src/handler/default.rs` — alias expansion and target invocation
- `src/config/mod.rs` — TOML parsing, alias resolution, nested groups
- `src/environment/mod.rs` — args, env vars, target auto-detection
- `src/process/mod.rs` — spawning (regular / shell / dry run), nesting limit
- [Documentation index](docs/index.md) — configuration, alias expansion, troubleshooting and execution flow. Update the relevant page when behavior changes.

Handlers are stateless: config and environment arrive as `handle()` arguments.
