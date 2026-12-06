# Tasks

## 1. Workspace

- [x] 1.1 Add the workspace `Cargo.toml` with shared package fields and lints, the pinned
      toolchain and `rustfmt.toml`
- [x] 1.2 Add `crates/seizurecheck-core` with its crate documentation and `#![forbid(unsafe_code)]`

## 2. Command

- [x] 2.1 Write tests in `crates/seizurecheck-cli/tests/cli.rs` that run the built binary, one per
      scenario of the `command-line` spec, and see them fail
- [x] 2.2 Implement `--version` and the exit with code 2 in `crates/seizurecheck-cli/src/main.rs`
      until the tests pass

## 3. Decision records

- [x] 3.1 Write the records listed in `adr.md`: `docs/adr/0001` to `docs/adr/0006`
- [x] 3.2 Run `cargo xtask check-adr`

## 4. Finish

- [x] 4.1 Run `ci/run` until it prints "All checks passed."

## Workflow follow-up

- Archive this change in the same pull request: `openspec archive add-command-line-skeleton --yes`
- Run `ci/run` again after archiving
