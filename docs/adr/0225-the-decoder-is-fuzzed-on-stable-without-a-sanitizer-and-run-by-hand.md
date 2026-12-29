---
status: superseded by [ADR 0654](0654-github-fuzzes-the-decoder-and-only-the-maintainer-can-read-a-finding.md)
date: 2026-11-17
decision-makers: ["orchestrating and implementing coding agents, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The decoder is fuzzed on stable without a sanitizer and run by hand

Superseded by
[ADR 0654](0654-github-fuzzes-the-decoder-and-only-the-maintainer-can-read-a-finding.md): GitHub
fuzzes the decoder all the time, with AddressSanitizer.

## Context and Problem Statement

seizurecheck opens any file a user gives it, through FFmpeg's demuxers and decoders and through its
own readers of containers and streams, and through unsafe code that calls FFmpeg
([issue 21](https://github.com/martinfrancois/seizurecheck/issues/21)). The fixtures test the files
someone thought of. A fuzzer feeds the decoder files nobody thought of, and finds a panic, a
crash, a hang or running out of memory. Which fuzzer, built how, and run when?

## Decision Drivers

* The toolchain stays the one `rust-toolchain.toml` pins; a second one is a second thing to keep
  current.
* A check stays as fast as it is, and gives the same result in every run.
* The fuzz target must not break unnoticed between runs.

## Considered Options

* cargo-fuzz with `-s none` on the stable toolchain, built by every check and run by hand
* cargo-fuzz with AddressSanitizer on a nightly toolchain
* A fuzz run of a fixed length in every check

## Decision Outcome

Chosen option: "cargo-fuzz with `-s none` on the stable toolchain, built by every check and run
by hand", because it needs no second toolchain, finds every fault that ends the process, and
leaves the checks as they are.

* `crates/seizurecheck-decode/fuzz` is a workspace of its own with its own `Cargo.lock`, as
  cargo-fuzz expects, and its target `decode` opens the bytes as a file through `VideoFile`,
  reads every frame and then
  `VideoFile::notes`.
* cargo-fuzz comes from `mise.toml`. `ci/check.sh` checks that the fuzz crate is formatted, that
  its lockfile is current, and that the target builds.
* A run is started by hand, for a stated time, with the command in
  [the testing guide](../agents/testing.md#fuzzing-the-decoder), and its result is added below.

### Consequences

* Good, because the first run found a file of 1,235 bytes that takes the decoder 40 s.
* Bad, because a read or write past a buffer that does not crash goes unseen, in seizurecheck's
  unsafe code and in FFmpeg, and libFuzzer cannot steer by the code it reaches inside FFmpeg.
  [Issue 226](https://github.com/martinfrancois/seizurecheck/issues/226) is about closing that gap.
* Bad, because a change of a crate the decoder uses moves the root `Cargo.lock` and not the fuzz
  one, which then needs a refresh in the same change, as
  [Dependencies](../agents/dependencies.md#the-fuzz-target) says.

### Confirmation

`ci/check.sh` runs `fuzz_target_checks`. The runs below are the record of what fuzzing found.

## Pros and Cons of the Options

### cargo-fuzz with `-s none` on the stable toolchain, built by every check and run by hand

libFuzzer instruments the Rust code of the build and runs the target on its own inputs.

* Good, because it builds with the pinned toolchain.
* Good, because a crash, an abort, a panic, a hang or running out of memory ends the input, inside
  FFmpeg too.
* Bad, because it sees no memory error that does not crash.

### cargo-fuzz with AddressSanitizer on a nightly toolchain

The same target, built with `-s address`.

* Good, because it finds a read or write past a buffer in seizurecheck's unsafe code.
* Bad, because it needs a nightly toolchain pinned beside the stable one, and sees FFmpeg's
  faults only with a second build of FFmpeg with the sanitizer.

### A fuzz run of a fixed length in every check

Every `ci/run` would fuzz for some minutes.

* Good, because the target would run as often as the code changes.
* Bad, because the inputs differ from run to run, so the same commit could pass once and fail
  the next time, and minutes of fuzzing find little that hours do not.

## More Information

Runs:

| Date | Length | Processes | Inputs run | Seeds | Edges covered | Corpus after | Findings |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-11-17 | 2 h | 4, under `nice` | 16.5 million | 1,219 | 4,016 of 10,228 | 3,448 | 1 slow file, [issue 225](https://github.com/martinfrancois/seizurecheck/issues/225) |

The 1,219 seeds of the first run were the 332 fixtures and the inputs a trial run of 60 s had
left in the corpus, merged by libFuzzer. Nothing crashed, panicked or ran out of memory. Two
inputs ran past the 30 s limit, and libFuzzer had reported one of them as slow before. Both are
AVIF image sequences of 1,235 bytes, alike but for a few bytes, whose 3 frames last 92 µs
together. seizurecheck repeats that loop for the
5 s of [ADR 0078](0078-animated-images-are-analysed-as-loops.md), which takes 163,893 frames and
about 40 s. libFuzzer reported 12 other inputs as slow, in three bursts of 3 or 4 within a
quarter of a second, while other work shared the machine; each takes 12 to 22 ms on its own.
