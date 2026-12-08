---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent, with the agent that coordinates the README work, on martinfrancois's goals of ADR 0350"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The demo clips are stored as H.264 MP4, encoded once in a pinned container

## Context and Problem Statement

martinfrancois asked for the README's demo clips as the kind of file most people have, H.264 in MP4,
named like a user's files: `intro.mp4`, which passes every rule set, and `teaser.mp4`, which
fails every one. Get started gives a first verdict on `intro.mp4`. `cargo xtask demo-clips`
writes the two clips as lossless animated PNG, and the FFmpeg that seizurecheck links decodes
only, so nothing in the CI image can write H.264. `docs/demo/record.sh check` and the tests run
inside the CI image, where no container engine runs. Where does the H.264 encoder come from?

## Decision Drivers

* The verdicts on the clips must stay those of the animated PNG they come from.
* The tests and the recording run in the CI image, without a container engine.
* The CI image stays small, and its tools do not change under a check.
* A library the project adds must be maintained ([Dependencies](../agents/dependencies.md)).
* `teaser.mp4` flashes, and nothing may lead a reader to play it.

## Considered Options

* Encode once with a full FFmpeg in a pinned Alpine container and store the clips
* Add Debian's ffmpeg to the CI image and encode on every run
* Encode in xtask with the openh264 crate and an MP4 writer crate

## Decision Outcome

Chosen option: "Encode once with a full FFmpeg in a pinned Alpine container and store the clips",
because it needs no encoder in the CI image and follows the decoder fixtures, which
`crates/seizurecheck-decode/tests/fixtures/generate.sh` encodes the same way.

### Consequences

* Good, because the test reads two stored files of 5,226 and 6,630 bytes and needs no encoder.
  The recorded session still checks the animated PNG clips until it is recorded again with the
  MP4 files, after
  [the summary-first output of issue 406](https://github.com/martinfrancois/seizurecheck/issues/406).
* Good, because `docs/demo/clips.sh` gave the same bytes on two runs on 2026-12-07. The Alpine
  package revision and the libx264 build are not pinned, so a later run can give other bytes;
  the test holds the verdicts either way.
* Bad, because a flashing file lives in the repository. `docs/demo/README.md` opens with a
  warning, and the README links only `intro.mp4`.
* Bad, because Alpine keeps only the newest patch release of a package, so the pinned FFmpeg
  version breaks when the next one comes out, as the fixtures' pin did
  ([issue 493](https://github.com/martinfrancois/seizurecheck/issues/493)).

### Confirmation

`the_demo_clips_keep_their_verdicts` in `crates/seizurecheck-cli/tests/readme.rs` checks that
`intro.mp4` passes and that `teaser.mp4` fails each rule set with the same kinds of failure as
the animated PNG.

## Pros and Cons of the Options

### Encode once with a full FFmpeg in a pinned Alpine container and store the clips

`docs/demo/clips.sh` runs `cargo xtask demo-clips` in the CI image, then encodes both clips with
libx264 in Alpine 3.24.4 with FFmpeg 8.1.4, and the clips are committed.

* Good, because only the person who changes the picture needs podman or docker.
* Bad, because the stored files must be written again when the picture in `xtask/src/smoke.rs`
  changes.

### Add Debian's ffmpeg to the CI image and encode on every run

`record.sh` and the test would encode the animated PNG with the ffmpeg program of the image.

* Good, because no binary file is stored.
* Bad, because the package brings 207 packages and 427 MB into the image, measured on the pinned
  `debian:trixie-slim` base, for the demo alone.
* Bad, because its version moves with each image build, and a new encoder could change a measured
  area in the demo's checked text.

### Encode in xtask with the openh264 crate and an MP4 writer crate

xtask would encode H.264 with Cisco's OpenH264, built from source by the crate, and write MP4
with a crate.

* Good, because the encoder version would be pinned in `Cargo.lock`.
* Bad, because none of the three MP4 writer crates checked on 2026-12-07 met the project's rule
  for dependencies: [`mp4`](https://crates.io/crates/mp4/versions) last released 0.14.0 on
  2023-08-01 ([356 stars](https://github.com/alfg/mp4-rust)),
  [`muxide`](https://crates.io/crates/muxide/versions) released 0.5.0 on 2026-10-19 but has
  [85 stars](https://github.com/Michael-A-Kuykendall/muxide), and
  [`minimp4`](https://crates.io/crates/minimp4/versions) last released 0.1.2 on 2024-06-19
  ([23 stars](https://github.com/darkskygit/minimp4.rs)). The alternative is muxing code of our
  own.

## More Information

Measured on 2026-12-07 with the debug build: `intro.mp4` passes all six rule sets, as the
animated PNG does. `teaser.mp4` fails all six with the same failure kinds, clauses, start times
and transition counts as the animated PNG's first play. The animated PNG is analysed as a loop of
two plays and has more failures after 5 s; the MP4 ends at 5 s. One NHK/JBA failure covers 5,104
pixels in place of 5,184 (55.4% of the picture in place of 56.25%; the limit is 25%). The clips
are libx264 at CRF 18, High profile, 4:2:0, limited-range BT.709. The rules for the README's demo
are in [The README](../agents/readme.md#the-demo).
