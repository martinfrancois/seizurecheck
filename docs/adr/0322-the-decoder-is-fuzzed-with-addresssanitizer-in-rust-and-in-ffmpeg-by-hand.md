---
status: accepted
date: 2026-12-01
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The decoder is fuzzed with AddressSanitizer, in Rust on every check and in FFmpeg by hand

## Context and Problem Statement

The stable fuzz target catches crashes but does not instrument native FFmpeg code.
[Issue 226](https://github.com/martinfrancois/seizurecheck/issues/226) requests sanitizer checks and
coverage inside the decoder. How should those checks run without changing shipped libraries or
making ordinary tests depend on a random search?

## Decision Drivers

* Exercise the public decoder entry point with the existing generated fixture corpus.
* Detect invalid memory accesses in Rust and compiled C, and guide mutation with C coverage.
* Keep production dependency pins and deterministic checks separate from timed fuzz searches.
* Preserve crashing inputs, build identities, resource stops and incomplete results.

## Considered Options

* Retain only the stable target without a sanitizer
* Instrument Rust while linking the released native libraries
* Add separate Rust-only and combined Rust/native sanitizer runs

## Decision Outcome

Chosen option: "Add separate Rust-only and combined Rust/native sanitizer runs", because the
two modes distinguish instrumentation of the Rust boundary from coverage of compiled native
code. This narrows ADR 0225: its stable build check remains, with an additional nightly ASan
build check. Timed searches remain manual.

The dated nightly toolchain is pinned in the container. The native build verifies the helper
revision and source archives, then builds FFmpeg, dav1d and zlib separately with AddressSanitizer
and coverage callbacks. `ci/fuzz-native.env` names that revision, which must be the one of the
release that `crates/psecheck-decode/ffmpeg-pin.toml` names. An instrumented prefix never
replaces the libraries fetched for release builds. Native mode checks archive symbols for ASan,
counters, PC tables and comparison callbacks before running.

Each run uses a new output directory, its own build directory and one libFuzzer worker. It
records source digests, compiler identity, native archive digests, logs and failing inputs.
The default search lasts 7,200 seconds, with a 30-second per-input timeout and a 3,072 MiB
libFuzzer RSS limit. Crash, timeout and memory artifacts make the run fail even when libFuzzer
continues its search. A resource interruption is incomplete evidence.

Use a cgroup memory limit where available. The optional process-group RSS monitor samples
every 250 ms and stops the group at its configured threshold or available-memory reserve.
It records peak sampled RSS and the stop reason. It is not a hard memory cap: allocation can
exceed the threshold between samples. A small virtual-memory limit is unsuitable for ASan's
shadow-memory reservation.

### Consequences

* Good, because native coverage guides mutations into code invisible to the released libraries.
* Good, because sanitizer builds remain separate from shipped artifacts.
* Bad, because nightly, native compilation and retained corpora consume additional disk space.
* Bad, because assembly routines are not instrumented like C, and a bounded search cannot
  establish the absence of memory errors or missed hazards.

### Confirmation

Check that a released native archive fails the instrumentation check and an instrumented one
passes. Build both sanitizer modes, run a short smoke search, then record a complete two-hour
run of each mode with exact source identities and artifact inventories. Verify timeout and
resource-stop handling separately. Full local CI and native review remain required before merge.

## Pros and Cons of the Options

### Retain only the stable target without a sanitizer

Keep ADR 0225 as it is. The target is built with `-s none` on the stable toolchain and run by
hand.

* Good, because it needs no additional compiler or native build.
* Bad, because invalid accesses that do not crash remain invisible.

### Instrument Rust while linking the released native libraries

Build the target with `-s address` on a pinned nightly, linked to the FFmpeg libraries that
`cargo xtask fetch-ffmpeg` puts in place.

* Good, because it checks the Rust boundary with the production native build.
* Bad, because native C coverage and memory-access instrumentation remain absent.

### Add separate Rust-only and combined Rust/native sanitizer runs

Do the Rust build above, and also build FFmpeg, dav1d and zlib a second time with
AddressSanitizer and coverage callbacks, for runs started by hand against that build.

* Good, because both boundaries are exercised with their build identities recorded.
* Bad, because the instrumented native build needs its own maintenance and validation.

## More Information

ADR 0225 records the original target and earlier runs. The scripts under `ci/fuzz-*` implement
the separate builds, checks, searches and memory monitor. A finding inside FFmpeg requires
private handling under the testing guide; this workflow does not authorize external disclosure.
