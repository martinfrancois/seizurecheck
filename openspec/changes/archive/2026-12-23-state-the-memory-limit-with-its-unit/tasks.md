# Tasks

## 1. Tests first

- [x] 1.1 The tests of the values and the refusals in `crates/seizurecheck-cli/src/quantity.rs`
- [x] 1.2 `the_memory_allowed_is_a_size_with_its_unit` and the messages in
      `crates/seizurecheck-cli/tests/cli.rs`

## 2. Implementation

- [x] 2.1 The unit type and `memory` in `crates/seizurecheck-cli/src/quantity.rs`
- [x] 2.2 `--memory` in `crates/seizurecheck-cli/src/arguments.rs`, the messages in `memory.rs`
- [x] 2.3 `ci/macos-footage.sh`

## 3. Records and docs

- [x] 3.1 ADR 0522, the notes in ADR 0337 and ADR 0572, and the index
- [x] 3.2 The README and the guides
- [x] 3.3 The affected tests and `openspec validate --strict` pass

## Workflow follow-up

- Archive the change in the same pull request, then run the full `ci/run`.
