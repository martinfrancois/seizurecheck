---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Render Trace's definitions in Rust and check them against Trace's generator

## Context and Problem Statement

seizurecheck's analysis must be tested against every Trace test video, on Linux, macOS and Windows
([ADR 0019](0019-go-public-bar.md)). [ADR 0031](0031-reference-set-storage.md) says the synthetic
videos are generated when the tests run, with a checksum per generated video so that every platform
is shown to test the same frames. Trace publishes definitions and a Python generator built on
Pillow and OpenCV, which writes FFV1 video files. The 346 definitions give 15,052 frames of
1920 x 1080. How are the frames produced in a test run, and how is it shown that they are the
frames Trace means?

## Decision Drivers

* The tests run with `cargo test` alone, on three platforms, with no Python or encoder installed.
* The frames must be exactly Trace's, pixel for pixel, or a disagreement could be the generator's
  fault instead of the analysis's.
* The model must carry frame rate, size, bit depth and colour encoding as data, so seizurecheck's own
  definitions at other rates, sizes and depths use it too.
* The test suite must stay fast in the debug build that `ci/check.sh` runs.

## Considered Options

* A Rust renderer in `seizurecheck-testgen`, checked against digests of frames from Trace's generator
* Run Trace's Python generator before the tests and decode its videos
* Commit the encoded videos

## Decision Outcome

Chosen option: "A Rust renderer in `seizurecheck-testgen`, checked against digests of frames from
Trace's generator", because it needs nothing beyond Cargo, renders all 15,052 frames in about 7 s
on one thread, and the digests prove the frames equal Trace's on every platform that runs the tests.

How it works:

- `TraceMedia` reads the vendored definitions ([ADR 0040](0040-vendor-the-trace-center-test-definitions.md))
  into a `VideoDefinition`, and `VideoDefinition::frames` renders one frame at a time: each layer
  paints the pixels its mask covers (every pixel whose alpha is not 0) over the background, in list
  order, and `padding` copies of the first frame come first. This is what Trace's
  `generate_frames.py` and `generate_video.py` do at commit `ef78542`.
- The reference digests were made outside the repository by the steps in
  `crates/seizurecheck-testgen/tests/data/README.md`: Pillow's `alpha_composite`, exactly as Trace's
  `merge_images` calls it, then the alpha channel dropped as `cv2.imread` drops it.
- Per video, the checksum is the SHA3-256 of the SHA3-256 digests of all its frames, in order.
  A second list holds the digest of the first frame of every distinct picture and of the last
  frame, so a mismatch points at a frame. `tests/trace_frames.rs` renders every frame of every
  definition and checks both.
- Expected results come from each set's list, never from a definition's `expected_result`, and
  `TraceMedia::contradictions` lists every place the two disagree (31 definitions, 67 rule set
  entries at `ef78542`, the commit vendored then).

### Consequences

* Good, because every platform proves on each test run that it renders Trace's frames bit for bit.
* Good, because the same model renders seizurecheck's own definitions later: 10-bit, other frame rates
  and sizes are data, and a colour encoding for HDR is one more enum variant.
* Good, because no encoder or decoder stands between the definition and the analysis tests, so
  decoder behaviour can't change a Trace result. Decoding gets its own tests.
* Bad, because the renderer reproduces Trace's generator only for what Trace's definitions use: an
  alpha of 0 or 255 in patterns and an opaque background. Anything else is rejected with an error.
* Neutral, because the debug build compiles `seizurecheck-testgen`, `sha3` and the PNG decoder with
  `opt-level = 3`, see below.

### Confirmation

`cargo test -p seizurecheck-testgen --test trace_frames` passes: 18 tests, one per set, each comparing
every video's checksum and the selected frame digests. The digest lists are
`crates/seizurecheck-testgen/tests/data/trace-video-digests.csv` (346 rows) and
`trace-frame-digests.csv` (1,638 rows).

## Pros and Cons of the Options

### A Rust renderer in `seizurecheck-testgen`, checked against digests of frames from Trace's generator

A Rust crate reads the definitions and renders frames in memory. Digests computed once from
Trace's generator logic, committed as data, prove the frames are Trace's.

* Good, because it runs anywhere Cargo runs, with no other tool.
* Good, because a test can render a single frame of a video without the frames before it.
* Bad, because the generator's logic exists twice, in Trace's Python and in Rust. The digests make
  any difference visible.

### Run Trace's Python generator before the tests and decode its videos

A test step installs Python, Pillow, NumPy and OpenCV, runs Trace's `make_videos.py` on every set,
and the tests decode the FFV1 files.

* Good, because the frames come from Trace's code itself.
* Bad, because every platform needs a Python environment with OpenCV, which the CI image and the
  macOS and Windows jobs don't have, and OpenCV's FFV1 output depends on its FFmpeg build.
* Bad, because the analysis tests would depend on the decoder.

### Commit the encoded videos

The 346 videos are encoded once with Trace's generator and stored, in the repository or in the
public media repository.

* Good, because the tests read exactly the files Trace's users make.
* Bad, because lossless 1920 x 1080 video is large, and [ADR 0031](0031-reference-set-storage.md)
  decided synthetic tests are generated, not stored.

## More Information

Measurements on a 24-core x86-64 machine in the CI container, `ci/run`, 2026-11-13, with the
final `tests/trace_frames.rs`, which renders every frame:

| What | Debug, no overrides | Debug, with the overrides | Release |
| --- | --- | --- | --- |
| Frame test of `wcagc_30fps_area01`, 12 videos | 35.5 s | 0.9 s | not measured |
| All 18 frame tests, run in parallel by `cargo test` | not measured | 6.8 s | 5.5 s |
| All 15,052 frames rendered on one thread, no hashing | not measured | 6.7 s | 7.0 s |

An earlier version of the frame test, which rendered only the 1,638 selected frames, ran for more
than 4 minutes in a debug build without overrides before it was stopped. The overrides in the root
`Cargo.toml` set `opt-level = 3` for `seizurecheck-testgen` and for the crates that hash and decode
PNGs (`sha3`, `keccak`, `png`, `fdeflate`, `miniz_oxide`, `crc32fast`, `adler2`,
`simd-adler32`). With the override for `seizurecheck-testgen` alone, the one-set test took 2.4 s in
that earlier version. Debug assertions and overflow checks stay on.

Libraries: `serde` and `serde_json` read the definitions, `csv` the lists and patterns, `png` the
masks, and `sha3` hashes in the tests. `csv` 1.4.0 was released on 2025-10-17, 13 months before
this decision, which misses the "release in the last 12 months" rule of
`docs/agents/dependencies.md` by one month. It is kept: it is the standard CSV reader for Rust,
with more than 1,900 GitHub stars and commits in its repository as recent as 2026-08-04, and CSV
has not changed.
Hand-written parsing, the alternative the rule exists to prevent, would be worse. `flate2` is held
at 1.1.9 and `crc32fast`, `itoa` and `syn` at their last releases older than seven days, so that
`png` and `flate2` share one `miniz_oxide` and every crate is at least seven days old.
