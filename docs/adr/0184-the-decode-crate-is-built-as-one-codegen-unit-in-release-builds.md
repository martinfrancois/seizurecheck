---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The decode crate is built as one codegen unit in release builds

Narrowed by [ADR 0311](0311-the-core-crate-is-built-as-one-codegen-unit-in-release-builds.md):
`seizurecheck-core` is built as one codegen unit too, so the other crates no longer all keep the
default.

## Context and Problem Statement

`seizurecheck-decode` copies every sample of every frame FFmpeg decodes into the frame the core
analyses. Outside FFmpeg, that loop is most of the time the crate spends on a frame.

Cargo's release profile splits a crate into 16 codegen units. The compiler inlines and lays
out code within a unit, and which unit a function lands in depends on everything else in the
crate. The change that judges zero stuffing by the order the pictures are shown in
([pull request 160](https://github.com/martinfrancois/seizurecheck/pull/160)) added code to the
reading of MPEG video packets and none to the frame path. Its release build still decoded 3,000
MPEG-2 frames of 720 by 576 in 2.40 s where the build before it took 1.93 s, and an H.264 file,
for which none of the new code runs, was slower by the same amount. Built as one unit, the two
versions took 1.88 s and 1.89 s.

How does a change to one part of the decoder stop moving the time of another?

## Decision Drivers

* A change that adds no work to the frame path does not make decoding slower.
* A decoding time measured before and after a change compares the change, not where the
  compiler put the code.
* The setting is one line that a maintainer can read and that needs no upkeep.

## Considered Options

* Build `seizurecheck-decode` as one codegen unit in release builds
* Mark the functions of the frame path for inlining
* Keep the default of 16 units

## Decision Outcome

Chosen option: "Build `seizurecheck-decode` as one codegen unit in release builds", because one
setting takes the split out of the decoding time for the whole crate, whatever is added to it
later.

`Cargo.toml` sets `codegen-units = 1` under `[profile.release.package.seizurecheck-decode]`. The
other crates keep the default, and so does the dev profile, which the tests build with.

### Consequences

* Good, because the release build of that change decodes as fast as the build before it: 2.09 s
  against 2.10 s for the 3,000 frames, 0.70 ms a frame (lowest of 10 runs each, in turns, at a
  load of 12 to 15).
* Good, because a later change to the crate is measured for what it does.
* Bad, because a release build compiles the crate on one thread: 3.6 to 5.1 s where 16 units
  take 1.7 to 3.4 s (five builds each on 8 threads, at a load of 20 to 33).
* Neutral, because the frames are the same: 20 ordinary MPEG files give the same report byte
  for byte from a build with 16 units and from one with this setting.

### Confirmation

`Cargo.toml` holds the setting, with a comment that names this record.
`cargo run --release --package seizurecheck-decode --example decode_speed -- <video file>` measures
the decoding time. Run it on the same file before and after a change, in turns.

## Pros and Cons of the Options

### Build `seizurecheck-decode` as one codegen unit in release builds

The crate's release profile gets `codegen-units = 1`, so the compiler sees the whole crate when
it inlines and lays out the frame path.

* Good, because it was measured: the two versions that differed by 0.47 s in 3,000 frames take
  the same time.
* Good, because it covers every hot function of the crate without naming one.
* Bad, because the crate's release build takes about 2 s longer.

### Mark the functions of the frame path for inlining

`#[inline]` or `#[inline(always)]` on the functions that copy the samples would make the
compiler treat them the same in every unit.

* Good, because the build keeps its 16 units.
* Bad, because someone has to find which functions the split moved, and again after each
  change to the frame path. This was not tried.

### Keep the default of 16 units

Nothing changes, and a timing that moves is explained each time.

* Good, because it needs nothing.
* Bad, because pull request 160 would make decoding 0.16 ms a frame slower for no work done,
  and every later timing of the crate would carry the same doubt.

## More Information

Measured on 2026-11-16 with `crates/seizurecheck-decode/examples/decode_speed.rs` on a
constant-bit-rate program stream of 3,000 frames of 720 by 576 and on an H.264 file of 1,500
frames of the same size, processor time, lowest of 6 runs each, in turns, on 24 processors at a
load of 8 to 13:

| Build | MPEG-2 file | H.264 file |
| --- | --- | --- |
| 237da41, 16 units | 1.93 s | 1.80 s |
| 237da41, one unit | 1.89 s | 1.82 s |
| pull request 160, 16 units | 2.40 s | 2.10 s |
| pull request 160, one unit | 1.88 s | 1.82 s |

The builds named "one unit" in this table set one unit for every crate of the workspace. With
the setting of this record, which is for `seizurecheck-decode` alone, pull request 160 as first
reviewed decodes the MPEG-2 file in 2.09 s against 2.10 s for 237da41 with 16 units (lowest of
10 runs each, at a load of 12 to 15). Decoding is under 1 % of an analysis, which takes about
143 ms of processor time a frame on the MPEG-2 file.

Look at this again if the release profile gets link-time optimisation, which may make the
setting unnecessary.
