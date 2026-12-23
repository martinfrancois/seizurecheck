## Why

`--memory-mb 4000` is the only option whose unit is in its name, and its messages speak of GB
([issue 581](https://github.com/martinfrancois/seizurecheck/issues/581)).

## What Changes

- **BREAKING**: `--memory SIZE` replaces `--memory-mb MEGABYTES`. The value has its unit, `MB` or
  `GB`, such as `--memory 4GB`.
- A message that asks for more memory gives a value that is enough.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: how the memory limit is stated.

## Impact

`crates/seizurecheck-cli/src/arguments.rs`, `memory.rs` and `quantity.rs`, `ci/macos-footage.sh`,
the README and the guides, and ADR 0522, which narrows ADR 0337 and
ADR 0572.
