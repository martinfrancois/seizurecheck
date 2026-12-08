---
status: superseded by [ADR 0118](0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md)
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The flash tests analyse within a memory limit

[ADR 0118](0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md)
replaces this decision with flash-only analyses and a limit of 1.8 GB.

## Context and Problem Statement

The flash tests of `seizurecheck-core` are one test binary with 340 tests. Most analyse frames of a
few pixels. Some analyse frames of 1920 by 1080 and 3840 by 2160 pixels, because the windows of
WCAG 2.3.1 and the Trace Center 2024 proposal scale with the frame
([ADR 0049](0049-flash-area-windows-scale-with-the-frame.md)). An analysis of sRGB content holds
95 bytes per pixel under ITU-R BT.1702-3 alone and more under several rule sets
([ADR 0086](0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md)), so one
of these tests holds hundreds of megabytes.

The test harness runs one test per core at once. On a machine with 24 cores the binary held up
to 9.7 GB, and a second build on the same machine was stopped for lack of memory. How do the
tests keep their frame sizes without their memory growing with the number of cores?

## Decision Drivers

* The memory of a test run must not depend on how many cores the machine has.
* The tests at 1920 by 1080 and 3840 by 2160 prove limits that depend on the frame size, so they
  keep their frames.
* `cargo test` behaves the same inside and outside `ci/run`.
* An installed `seizurecheck` behaves as before.

## Considered Options

* A limit on the analyses that run at once, and glibc's mmap threshold named
* The limit alone
* The limit, with the threshold named only in `ci/check.sh`
* Fewer test threads for the whole binary
* Smaller frames in the large tests

## Decision Outcome

Chosen option: "A limit on the analyses that run at once, and glibc's mmap threshold named",
because it is the only one measured that brings the binary from 9.7 GB to 2.2 GB wherever
`cargo test` runs, and it changes no test.

* `analyse_frames` in `crates/seizurecheck-core/tests/flash/support.rs` waits until its analysis
  fits next to the running ones. It estimates 70 bytes per pixel, plus 60 bytes per pixel for
  each rule set and 50 for each pattern detector, and lets 1.3 GB run at once. An analysis
  above 1.3 GB runs alone. Every test that analyses a large frame goes through it. The tests
  that build an `Analyzer` themselves analyse frames of 4 by 4 pixels or fewer.
* `.cargo/config.toml` sets `MALLOC_MMAP_THRESHOLD_` to 131072, glibc's default of 128 KiB.
  Without the variable glibc raises the threshold, up to 32 MB, each time a program frees a
  block above it, and from then on keeps freed blocks below it for the thread that freed them.
  With the variable the threshold stays, and a freed plane of a large frame goes back to the
  system. The trailing underscore is part of the variable's name.

### Consequences

* Good, because the binary holds 2.2 GB at its peak in place of 9.7 GB.
* Good, because the limit holds on any number of cores.
* Bad, because the binary takes longer: 203 to 216 s before and 310 s after, on a machine that
  ran other work both times.
* Bad, because the variable reaches everything cargo runs, also the speed example and the
  command under `cargo run`. On the speed example it made no difference beyond the spread
  between rounds on sRGB content and cost up to a tenth on PQ content in two rounds. Times
  measured with the example are times under this setting. The tables of
  [ADR 0065](0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md) and
  [ADR 0067](0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md) were
  measured before it.
* Bad, because two tests still hold 1.4 GB each when they run alone:
  `windows::at_3840_by_2160_the_windows_double` and
  `windows::at_3840_by_2160_trace_fails_from_173056_pixels`.
* Neutral, because an installed binary does not read `.cargo/config.toml`, and an allocator
  other than glibc's ignores the variable.

### Confirmation

The comments at `MALLOC_MMAP_THRESHOLD_` in `.cargo/config.toml` and at `ANALYSIS_BYTES_AT_ONCE`
in `crates/seizurecheck-core/tests/flash/support.rs` name this record. To measure again, run
`cargo test --locked -p seizurecheck-core --test flash` and read `VmHWM` in `/proc/<pid>/status` of
the test process before it ends.

## Pros and Cons of the Options

### A limit on the analyses that run at once, and glibc's mmap threshold named

The helper of the tests counts the estimated bytes of the running analyses, and cargo sets the
allocator's threshold for what it runs.

* Good, because the two together gave the lowest peak that was measured, 2.2 GB.
* Bad, because the setting also reaches the speed example and `cargo run`.

### The limit alone

The helper limits the analyses, and the allocator keeps its default behaviour.

* Good, because nothing outside the tests changes.
* Bad, because the binary still held 5.8 GB: each test thread kept the planes it had freed.

### The limit, with the threshold named only in `ci/check.sh`

The script that runs the checks sets the variable for its test step.

* Good, because the speed example and `cargo run` keep the allocator's default.
* Bad, because `cargo test` outside the script would hold the 5.8 GB of the limit alone.

### Fewer test threads for the whole binary

`ci/check.sh` passes `--test-threads` with a small number. Not measured.

* Bad, because the other tests of the binary, which hold little, would wait too.
* Bad, because `cargo test` outside the script would still run one test per core.

### Smaller frames in the large tests

The tests at 1920 by 1080 and 3840 by 2160 use frames of a few thousand pixels.

* Bad, because these tests prove how the windows scale with the frame, up to twice the windows
  at 3840 by 2160. A smaller frame proves another case.

## More Information

Measured on 14 November 2026 in the project's container on an x86-64 Linux machine with 24
cores, by sampling the resident memory of the test process ten times a second: 9.7 GB before,
5.8 GB with the limit alone, 2.2 GB with the limit and the threshold.
