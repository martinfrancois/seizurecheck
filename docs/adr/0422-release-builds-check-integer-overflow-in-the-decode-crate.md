---
status: accepted
date: 2026-12-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Release builds check integer overflow in the decode crate

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md): a
panic ends the run with code 3.

## Context and Problem Statement

The Rust code in `seizurecheck-decode` reads offsets and counts from the file. If an
integer calculation overflows, a wrapped value can send the reader to the wrong bytes.
The test profile catches an overflow with a panic. Cargo's release profile lets the
calculation wrap. [Issue 479](https://github.com/martinfrancois/seizurecheck/issues/479)
reported no file that triggers an overflow. Where should the release build check for one?

## Decision Drivers

* The command must give no verdict when an internal error stops a check.
* The core does arithmetic for every pixel of every frame.

## Considered Options

* Enable overflow checks in the decode crate
* Enable overflow checks across the workspace
* Keep the release defaults everywhere

## Decision Outcome

Chosen option: "Enable overflow checks in the decode crate", because it covers arithmetic
on file offsets and counts without imposing the measured cost on the core.

Set `overflow-checks = true` under `[profile.release.package.seizurecheck-decode]` in
`Cargo.toml`. Keep the release default of `false` for `seizurecheck-core` and the other
crates. The command catches a panic in `guarded` and exits with code 2, as
[ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)
requires.

### Consequences

* Good, because Cargo applies the checks to new readers compiled in the decode crate.
* Bad, because code compiled in another crate still uses that crate's settings.
* Neutral, because the setting leaves FFmpeg's own build unchanged.

### Confirmation

On a fresh build, inspect the compiler commands from
`cargo build --locked --release --package seizurecheck-cli -vv`. Check that Cargo enables
overflow checks for `seizurecheck-decode` and leaves them off for `seizurecheck-core`.
The test `a_panic_ends_the_run_with_code_3` in `crates/seizurecheck-cli/src/main.rs` checks
the command's response to a panic.

## Pros and Cons of the Options

### Enable overflow checks in the decode crate

Use the package override in the release profile for the crate that reads the file.

* Good, because an overflow in arithmetic compiled in the decode crate stops the check
  in tests and in a release.
* Bad, because moving a reader into another crate would lose that check.

### Enable overflow checks across the workspace

Set the option on the whole release profile, including the analysis loops.

* Good, because all Rust crates get the same checks.
* Bad, because the measured core examples took 14.7% to 26.8% longer.

### Keep the release defaults everywhere

Leave each reader to check every calculation that needs a bound.

* Good, because this adds no work to a release build.
* Bad, because a missed check can let the released command continue where a test would panic.

## More Information

[Issue 479](https://github.com/martinfrancois/seizurecheck/issues/479) reports two
comparisons at [22d3b6ab](https://github.com/martinfrancois/seizurecheck/commit/22d3b6ab41b0fc085b15c7e0d308cb2c6f12aacb),
which pins Rust 1.99.1. The first compared two release builds in the CI container on a shared
machine at a load of 19 to 25. Each checked WCAG 2.3.1 with four threads on six seconds of
FFmpeg's `testsrc2` at 1920 by 1080, 30 frames per second, encoded as MPEG-4 Part 2.
The builds took turns.

| Release build | Wall times in seconds | Fastest in seconds |
| --- | --- | --- |
| Default checks | 26.79, 20.86, 19.11, 25.86 | 19.11 |
| Checks in the decode crate | 24.30, 19.47, 25.30, 26.65 | 19.47 |

The fastest runs differed by 0.36 seconds, or 1.9%. Each build's times spanned more than
seven seconds, so these runs could not distinguish that difference from run-to-run variation.

The second comparison enabled checks across the workspace with
`CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true`. The core examples ran on one thread for ten
frames, taking the faster of two runs over three alternating rounds. The table gives
milliseconds per frame. The machine's load fell from 35 to 22 during the comparison.

| Core example | Default checks | Workspace checks | Increase |
| --- | ---: | ---: | ---: |
| `analysis_speed`, all six rule sets, sRGB, flashing | 456.6 | 555.9 | 21.7% |
| `analysis_speed`, all six rule sets, SDR video, pan | 848.3 | 972.6 | 14.7% |
| `analysis_speed`, all six rule sets, PQ 10 bit, flashing red | 633.2 | 803.2 | 26.8% |
| `analysis_speed`, all six rule sets, sRGB, noise | 1427.0 | 1658.5 | 16.2% |
| `pattern_speed`, binary noise per pixel | 367.5 | 425.8 | 15.9% |

Every run with workspace checks took longer than every corresponding run without them.
The verdicts agreed.
