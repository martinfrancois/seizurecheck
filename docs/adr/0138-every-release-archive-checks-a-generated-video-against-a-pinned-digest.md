---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Every release archive checks a generated video against a pinned digest

## Context and Problem Statement

Part 4 of the go-public bar asks for identical verdicts on Linux, macOS and Windows
([ADR 0019](0019-go-public-bar.md)). The tests of `seizurecheck-core` pin digests of the results on
the Trace Center's videos, but they test the library in the debug profile of the machine that
runs them. The program a user downloads is another build: the release profile, another target
for Linux (musl) and Windows (the static C runtime), FFmpeg linked in, and on Linux a program
built in a container. The release workflow builds each archive on its own platform. What does
it run, before anything is published, to show that the program in each archive works and gives
the same result as everywhere else?

## Decision Drivers

* The check runs the program from the archive, as a user would get it.
* It is the same check on every platform, with one expected result written in one place.
* It needs no download and finishes in seconds.
* A change that alters the result fails on the pull request, not at release time.

## Considered Options

* A generated video and a pinned digest of the JSON report
* `seizurecheck --version` only
* The test suite run against the release build

## Decision Outcome

Chosen option: "A generated video and a pinned digest of the JSON report", because it exercises
decoding, analysis and the report of the shipped program on every platform and compares the
whole result, not only the verdicts.

`cargo xtask smoke-test --archive <archive>` unpacks the archive, writes a 5 s animated PNG of
128 by 72 pixels at 25 frames per second, and runs `seizurecheck --json` on it. The video is grey
for 1 s, then for 2 s its left half turns black and white every second frame, then for 2 s a
square of 24 by 24 pixels turns saturated red and black every second frame. Every rule set
fails, on different parts: the broadcast rule sets on the luminance flash only, WCAG and the
Trace proposal on both. The check requires exit code 1 and compares the SHA3-256 digest of the
report, without its `tool_version` and with sorted keys, with `REPORT_DIGEST` in
`xtask/src/smoke.rs`.

The release workflow runs it on each archive on the machine that built it. `ci/check.sh` runs it
on the program of every check (`cargo xtask smoke-test` without an option builds it), so a change
of any result, or of the report's fields, fails `ci/run` until the digest is replaced in the
same change.

### Consequences

* Good, because each published archive was run on its platform and gave the same digest.
* Good, because the digest covers the failures' times, areas, windows and interpretations, so a
  platform that rounds differently fails.
* Bad, because a change that alters the report, such as a new rule set or a new field, also
  changes the digest, and its author has to replace it. The failure prints the report and says
  so.
* Neutral, because the video is small and synthetic. It is no substitute for the reference set;
  it shows that the build works and agrees with the others.

### Confirmation

On 2026-11-14 the debug program of `ci/run` (glibc, x86-64) and the program of the musl archive
built by `cargo xtask dist --target x86_64-unknown-linux-musl` gave the same digest, and so did
the musl program in an image built `FROM scratch` with nothing else in it. macOS and Windows have
not run it yet; the issue that `docs/releasing.md` links tracks the first run.

## Pros and Cons of the Options

### A generated video and a pinned digest of the JSON report

The check described above.

* Good, because it meets every driver.
* Bad, because the digest has to follow every intended change of the report.

### `seizurecheck --version` only

The workflow would start the program and read its version.

* Good, because it never needs an update.
* Bad, because it shows nothing about decoding or analysis, which are where platforms differ.

### The test suite run against the release build

`cargo test --release --target <target>` on each release machine.

* Good, because it covers every rule.
* Bad, because it tests the test binaries, not the program in the archive, and takes many
  minutes per platform: the Trace sample through the command alone took 474 s per run when the
  command was added.
