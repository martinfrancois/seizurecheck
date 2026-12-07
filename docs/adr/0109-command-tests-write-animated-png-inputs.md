---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Command tests write animated PNG inputs

Narrowed by [ADR 0170](0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md):
APNG frames get their exact delays, so the grid of 1/50,000 s below is no longer needed.

## Context and Problem Statement

The command is tested through the built binary
([docs/agents/testing.md](../agents/testing.md)), so its tests need files. The FFmpeg that
seizurecheck links has no encoder, the machine that builds has no FFmpeg program, and the repository
holds only small decoder fixtures of 16 by 8 or 64 by 32 pixels. The tests need videos with
flashes of known size and timing, among them Trace's test videos at 1920 by 1080. Which files do
the command's tests use, and how are they made?

## Decision Drivers

* The samples the analysis reads must be exactly those the test meant, so a verdict can be
  compared with the expected one.
* No media file enters the repository without need ([never-commit.md](../agents/never-commit.md)).
* The tests must run in `ci/run` on every platform, with no tool outside Cargo.

## Considered Options

* Animated PNG files written by the tests with the `png` crate
* Files encoded by FFmpeg in a container, stored as fixtures
* A container written by hand, such as raw video in AVI or NUT

## Decision Outcome

Chosen option: "Animated PNG files written by the tests with the `png` crate", because PNG is
lossless, the decoder reads APNG, and `png` is already a dependency of the report crate.

* `crates/seizurecheck-cli/tests/support/mod.rs` writes 8-bit R'G'B' frames without colour tags,
  which the decoder reads as sRGB, the colour of Trace's definitions.
* `the_test_inputs_decode_to_the_samples_they_were_written_with` decodes a written file and
  compares every sample.
* FFmpeg reads the frame delays of an animated PNG in ticks of 1/100,000 s, rounded. A delay of
  1/30 s becomes 3,333 ticks, so 30 frames last 0.99990 s, and the first sample of Trace's videos
  failed under ITU-R BT.1702-3 for a count at the edge of one second. The tests therefore give
  each frame the difference of two frame times on a grid of 1/50,000 s, so every frame is within
  10 microseconds of its exact time and any second of frames lasts exactly one second.
* An animated image is analysed as a loop
  ([ADR 0078](0078-animated-images-are-analysed-as-loops.md)). The Trace sample takes only
  videos whose last frame equals the first and holds the last frame for 1.5 s, so the loop adds
  no change of light within any one second.

### Consequences

* Good, because the tests make their inputs and the repository holds no new media.
* Good, because every e2e test goes through the APNG reader, the loop and the colour rule for
  untagged files.
* Bad, because the H.264 and other lossy paths reach the command only through the decoder's
  small fixtures.
* Bad, because the delay rounding is real for user files: an APNG with 1/30 s delays is analysed
  at about 30.003 frames per second. It is an open issue for the decoder.

### Confirmation

`the_test_inputs_decode_to_the_samples_they_were_written_with` in
`crates/seizurecheck-cli/tests/reports.rs`, and
`a_sample_of_trace_s_videos_gets_the_listed_verdicts_through_the_command` in
`crates/seizurecheck-cli/tests/trace.rs`.

## Pros and Cons of the Options

### Animated PNG files written by the tests with the `png` crate

Each test writes the frames it needs into Cargo's directory for test output.

* Good, because the frames are defined in the test, next to the expected verdict.
* Bad, because a Trace video at 1920 by 1080 takes some seconds to write.

### Files encoded by FFmpeg in a container, stored as fixtures

`generate.sh` of the decoder's fixtures would make more files with flashes.

* Good, because real codecs would be covered.
* Bad, because lossy codecs change samples, so a verdict at a threshold would test the encoder.
* Bad, because files at 1920 by 1080 would grow the repository.

### A container written by hand, such as raw video in AVI or NUT

The tests would write uncompressed frames into a simple container.

* Bad, because it is a container writer to maintain, and a Trace video of 300 frames at 1920 by
  1080 would take about 1.9 GB on disk.
