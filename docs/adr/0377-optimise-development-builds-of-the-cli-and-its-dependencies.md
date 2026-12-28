---
status: accepted
date: 2026-12-10
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Optimise development builds of the CLI and its dependencies

## Context and Problem Statement

The CLI integration tests encode video files, run the debug executable and check
its reports. On revision `1012f984`, the CLI, reports and Trace test binaries
took 75, 54 and 75 seconds respectively during one warm local check on 24 CPUs.
The core, decoder and test generator already use optimisation level three.
Which optimisation level should Cargo use for the rest of the debug executable?

## Decision Drivers

* The complete check spends time running the CLI between edits.
* Developers need debug assertions, integer overflow checks and debug information
  when a test fails.
* Compiling a change to a CLI dependency also takes time.

## Considered Options

* Set the dev profile to level one
* Keep the dev profile at level zero
* Set only the CLI package to level one

## Decision Outcome

Chosen option: "Set the dev profile to level one", because the CLI spends part of
its run in dependencies that have no package override. Cargo's test profile
inherits this setting. For example, Cargo's compilation plan for the pattern
test shows that `rayon-core` moves from level zero to one. The core library and
its pattern test both keep level three.

### Consequences

* Good, because the compiler can optimise the CLI, report writers and worker
  scheduling code that the tests exercise. The debug checks still run.
* Bad, because a fresh debug build also pays to optimise maintenance tools.
  `xtask` is left out since
  [pull request 652](https://github.com/martinfrancois/seizurecheck/pull/652),
  which keeps it at level zero.

### Confirmation

Run `ci/run cargo test --locked -p seizurecheck-cli` to exercise the debug
executable. To inspect the effective settings, run
`ci/run cargo test --locked --workspace --no-run --message-format=json`.
Cargo includes each artifact's optimisation level, debug assertions, overflow
checks and debug information in its `profile` field.

## Pros and Cons of the Options

### Set the dev profile to level one

Packages without an override inherit a modest level of optimisation.

* Good, because a dependency such as Rayon gets the same setting as its CLI caller.
* Bad, because recompiling those packages requires more compiler work.

### Keep the dev profile at level zero

Only the existing package overrides would optimise code during tests.

* Good, because the compiler skips optimisation for CLI edits.
* Bad, because each CLI test runs the unoptimised command and report code.

### Set only the CLI package to level one

A package override would cover the executable and its own test targets.

* Good, because a change to the report crate compiles at level zero.
* Bad, because the executable still calls unoptimised code in that crate and
  in dependencies without their own override.
