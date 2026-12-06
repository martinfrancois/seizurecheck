---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Focused container checks use the CI warning flags

## Context and Problem Statement

Focused Cargo commands and full CI use the same build volume in a checkout. The decoder test
had two Cargo fingerprints with the same target, profile and features. The focused run had no
Rust flags and the full run had `-D warnings`. Cargo built a separate artifact for each. How
should focused commands share builds with full CI?

## Decision Drivers

* Reuse the build when the crate, profile, features and other inputs match.
* Full CI must still fail on warnings. A focused command can supply its own flags.
* Plain Cargo on the host keeps its normal configuration.

## Considered Options

* Default focused container commands to the CI warning flags
* Put the warning flags in Cargo configuration
* Set the flags by hand for every focused command

## Decision Outcome

Chosen option: "Default focused container commands to the CI warning flags", because the
container entry point can set the same default for focused builds. `ci/in-container.sh`
sets `RUSTFLAGS` only when it is unset. `ci/check.sh` continues to set the mandatory
warning flags for the full check, including when invoked directly on a hosted runner.

### Consequences

* Good, because a focused build and CI can reuse artifacts when their inputs match.
* Neutral, because focused container builds now treat warnings as errors by default.
* Neutral, because a caller can still use `ci/run env RUSTFLAGS='<flags>' cargo ...` for a
  focused command with different flags.

### Confirmation

Run both commands in the same checkout. The second should name the same executable and mark
the test target fresh.

```sh
ci/run env 'RUSTFLAGS=-D warnings' cargo test --locked -p seizurecheck-core --test rule_set --no-run -v
ci/run cargo test --locked -p seizurecheck-core --test rule_set --no-run -v
```

Run `ci/run env 'RUSTFLAGS=-C debuginfo=0' printenv RUSTFLAGS` to check an explicit override.

## Pros and Cons of the Options

### Default focused container commands to the CI warning flags

Set a default when `ci/in-container.sh` runs the command passed to `ci/run`.

* Good, because focused commands use the same flags as the full check without extra arguments.

### Put the warning flags in Cargo configuration

Set the flags for Cargo commands in the checkout through `.cargo/config.toml`.

* Bad, because it also changes the default for plain Cargo on the host.

### Set the flags by hand for every focused command

Pass `RUSTFLAGS=-D warnings` explicitly inside the container when running Cargo.

* Bad, because a focused command without the flag rebuilds artifacts with a different fingerprint.
