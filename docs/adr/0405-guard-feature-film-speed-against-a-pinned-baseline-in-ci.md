---
status: accepted
date: 2026-12-17
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Guard feature-film speed against a pinned baseline in CI

Narrowed by [ADR 0604](0604-the-pinned-baseline-is-measured-with-programs-written-for-it.md): the
baseline is measured with programs written for it, from a commit named beside it, and no longer with
the head's.

Narrowed by [ADR 0607](0607-the-speed-check-also-measures-the-whole-command-on-a-real-clip.md): a
second comparison measures the whole command on a real clip, with the decoder and both reports.

Narrowed by [ADR 0693](0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md):
for version 1.0.0 the whole film has to take less than 16 minutes with all six rule sets, and less
than 15 with Ofcom alone. The baseline still moves only when both take less than 15 minutes.

## Context and Problem Statement

[PR #723](https://github.com/martinfrancois/seizurecheck/pull/723) and
[PR #732](https://github.com/martinfrancois/seizurecheck/pull/732) reduced full two-hour 1080p
*Dominion* analysis (`179,995` frames at 25 fps, JSON and HTML reports enabled) on a 24-core Intel
Core Ultra 9 285 from a projected 4h52m to 14m53.78s under all six rule sets and 12m05.83s under
Ofcom Annex 1 alone. Both runs stay under 15 minutes, leaving 0.7% headroom on all six rule sets
and 24.0% headroom on Ofcom Annex 1.

The existing benchmark from
[ADR 0127](0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md) could not
protect those gains for four reasons: it ran only when started by hand, it compared against moving
`main` with a 25% limit (allowing cumulative slowdowns across pull requests), it ran only
single-frame 16-bit `Analyzer::push` microbenchmarks without exercising `ParallelAnalyzer`,
`PlanarYCbCr8`, band-persistent batching, lazy red-share certification, quantized pattern bounding
or parallel pattern replay, and it used three un-alternated rounds vulnerable to warmup bias and
hosted-runner jitter.

How should CI and local contributors guard against regressions that would push full 1080p
*Dominion* above 15 minutes for all six rule sets or Ofcom Annex 1 without flakiness, without
requiring the reference 24-core machine or the 4.6 GB film file, and without slowing down local
development or congesting the merge pipeline?

## Decision Drivers

* Catch core-analysis throughput regressions on the hot paths that govern 1080p feature-film speed
  for both all six rule sets and Ofcom Annex 1, including cumulative slowdowns across pull requests,
  while guarding decode-format and CLI high-core scheduling invariants deterministically.
* Stay reliable across repeated runs on shared GitHub Actions runners whose speed varies between
  runs and under noisy-neighbor bursts.
* Run on any contributor's machine (Linux, macOS and Windows) without requiring reference hardware,
  external video downloads or extra platform-specific profiling tools.
* Keep `ci/run` and PR turnaround fast, and prevent pipeline congestion when merging pull requests
  rapidly.
* Prefer established tools where they fit without introducing platform or accuracy limitations.

## Considered Options

* Two-layer guard: fast structural fast-path tests in `ci/run`, plus a pinned-baseline ABBA `film_speed` benchmark workflow on code PRs, main pushes (cancelling superseded runs) and nightly
* Run full release benchmarks inside `ci/run` and `ci.yml` on every pull request
* Run a nightly-only benchmark against moving `main`
* Use an external benchmark harness (`criterion`, `gungraun`/`iai-callgrind`, `hyperfine` or `CodSpeed`)

## Decision Outcome

Chosen option: "Two-layer guard: fast structural fast-path tests in `ci/run`, plus a pinned-baseline
ABBA `film_speed` benchmark workflow on code PRs, main pushes (cancelling superseded runs) and
nightly", because it guards both structural invariants and multi-threaded core feature-film
analysis throughput against cumulative drift while keeping `ci/run` fast, remaining cross-platform
for contributors and avoiding merge queues.

1. **Layer 1 (fast deterministic structural tests in `ci/run`, independent of wall-clock timings):**
   Integration and unit tests in `seizurecheck-decode`, `seizurecheck-core` and `seizurecheck-cli`
   assert that 8-bit 4:2:0 H.264 decodes to `Pixels::PlanarYCbCr8`
   ([ADR 0396](0396-native-8-bit-planar-ycbcr-frame-storage.md)), that production
   `ParallelAnalyzer::feed` on 25 fps 8-bit SDR BT.709 colour streams commits full 20-frame batches
   under all six rule sets (keeping `BitSlicedBand` active and `LazyRedShare` certified,
   [ADR 0401](0401-all-six-band-persistent-batching-and-bit-sliced-counters.md) and
   [ADR 0403](0403-lazy-red-share-certification-for-whole-frame-cohorts.md)) and full 7-frame
   batches under Ofcom alone
   ([ADR 0398](0398-band-persistent-multi-frame-flash-batching.md)), that clean panning streams
   certify without spurious pattern replay
   ([ADR 0402](0402-quantized-row-major-pattern-bounding-and-compaction.md)), and that the CLI's
   high-core scheduler allocates large lookahead queues, bounded pattern workers, in-memory replay
   windows and concurrent replay workers for 1080p runs.

2. **Layer 2 (cross-platform core-analysis throughput gate in `cargo xtask benchmark` and
   `.github/workflows/benchmark.yml`):**
   - `docs/performance-baseline.toml` pins a single 40-character commit SHA whose clean back-to-back
     full *Dominion* timings anchor the gate ([6643b6bf](https://github.com/martinfrancois/seizurecheck/commit/6643b6bfccc817b0e73c6d04fe9c36ad2356a53b):
     14m53.78s all six, 12m05.83s Ofcom Annex 1). Comparing `head` against a pinned baseline instead
     of moving `main` prevents cumulative slowdowns from slipping across pull requests.
   - `crates/seizurecheck-core/examples/film_speed.rs` drives `ParallelAnalyzer` on 240 pre-built
     deterministic 1080p25 `PlanarYCbCr8` frames on 4 threads (the minimum where `ParallelAnalyzer`
     enables its bounded pass and parallel replay fast path) across natural non-periodic panning
     colour scenes with a micro-textured band, active flashing and saturated-red bursts, and two
     separated periodic stripe stretches that require `replay_parallel` to schedule multiple
     stretches
     ([ADR 0404](0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md)), for
     both `"all six"` and `"Ofcom"`. Because it links no FFmpeg and generates frames in memory, it
     runs on Linux, macOS and Windows with no external media. Layer 2 covers core analysis only;
     FFmpeg decoding, CLI I/O, report writing and >4-thread CLI replay-window heuristics remain
     outside `film_speed` and are guarded by Layer 1 invariants plus full-film verification before
     baseline updates.
   - Both local `--against-baseline` and hosted `.github/workflows/benchmark.yml` stage the exact
     same benchmark example sources (`film_speed.rs`, `analysis_speed.rs`, `pattern_speed.rs`) and
     `crates/seizurecheck-testgen/src` frame-generator sources from `head` into the temporary `base`
     checkout, and `xtask` verifies matching deterministic input digests across `base` and `head`
     runs so both revisions always analyse byte-identical synthetic frames.
   - `xtask/src/benchmark.rs` warms `film_speed` once, runs 3 complete balanced ABBA blocks
     (`base`, `head`, `head`, `base` per block, cancelling first-slot and second-slot order bias) on
     the same host, and judges the exact rational median block ratio
     `(head₁ + head₂) / (base₁ + base₂)`. Any measurement that exceeds its budget after 3 blocks
     automatically runs 2 additional complete ABBA confirmation blocks (5 balanced blocks total)
     before failing.
   - Limits: `<= 105%` (+5%) for `film_speed "all six"`, `<= 115%` (+15%, inside the 24.0% margin
     to 15m00s) for `film_speed "Ofcom"`, and ADR 0127's `<= 125%` for the 10 existing
     microbenchmarks.
   - `.github/workflows/benchmark.yml` runs on a single Linux runner (never touching the
     scarce macOS pool) for core/testgen/benchmark/toolchain pull requests, pushes to `main`, a
     nightly schedule and manual dispatch. Concurrency groups cancel superseded PR runs and
     superseded `main` push runs so rapid merges never congest the pipeline while still checking
     cumulative drift from the pinned baseline on the newest `main`.
   - Contributors run the same gate locally in one command via
     `cargo xtask benchmark --against-baseline` (or `--suite film` for a faster check).

### Consequences

* Good, because structural fast-path and CLI scheduling fallbacks fail fast on every platform inside
  `ci/run`, and core-analysis throughput regressions on either all-six or Ofcom-only feature-film
  paths are caught automatically on CI against a non-drifting baseline.
* Good, because `ci/run` stays fast for local development, docs-only PRs skip `benchmark.yml`, and
  cancelling superseded `main` push runs prevents merge congestion.
* Good, because any contributor on Linux, macOS or Windows can reproduce the exact CI core-analysis
  regression check locally with one command and no 4.6 GB film download.
* Bad, because with all-six currently at 14m53.78s (0.7% below 15m00s), shared-runner wall-clock
  comparison guards slowdowns above +5% rather than +0.7%, and Layer 2 excludes FFmpeg decoding,
  report writing and >4-thread CLI scheduling; small 1% to 4% all-six micro-regressions and
  end-to-end decoding/CLI changes still require verification on reference hardware.
* Bad, because `docs/performance-baseline.toml` must be updated intentionally after future verified
  *Dominion* speedups so improvements are locked into the gate.

### Confirmation

Run `ci/run cargo test --locked -p seizurecheck-decode --test decode h264_8bit_420_decodes_to_native_8bit_planar_ycbcr`,
`ci/run cargo test --locked -p seizurecheck-core --lib -- 25fps_yuv8_fast_path`,
`ci/run cargo test --locked -p seizurecheck-cli --bin seizurecheck cli_parallel_schedule`,
`ci/run cargo test --locked -p xtask`, and `cargo xtask benchmark --against-baseline`. Verify
`.github/workflows/benchmark.yml` passes across repeated clean runs on GitHub Actions and fails when
an intentional slowdown is introduced in either all-six or Ofcom-only hot paths.

## Pros and Cons of the Options

### Two-layer guard: fast structural fast-path tests in `ci/run`, plus a pinned-baseline ABBA `film_speed` benchmark workflow on code PRs, main pushes (cancelling superseded runs) and nightly

Keep deterministic fast-path invariant tests inside `ci/run` and run the release A/B `film_speed`
and microbenchmark comparison against `docs/performance-baseline.toml` in a dedicated Linux
workflow with per-PR and `main`-push cancellation plus nightly coverage.

* Good, because every pull request touching hot paths gets early regression feedback in a separate
  workflow without slowing down local `ci/run`.
* Good, because comparing against a pinned baseline stops cumulative slowdowns across pull requests.
* Good, because complete ABBA blocks cancel order bias and 5-block adaptive confirmation mitigates
  transient shared-runner spikes (hosted reliability and job duration are validated via repeated
  GitHub Actions runs).
* Bad, because the chosen +5% all-six threshold leaves sub-5% core-analysis slowdowns to
  reference-hardware verification (chosen conservatively pending hosted variance measurements).

### Run full release benchmarks inside `ci/run` and `ci.yml` on every pull request

Build release binaries of both `base` and `head` and run the benchmark suite as part of `ci/check.sh`
and `ci.yml`.

* Good, because a regression cannot merge past required checks without overriding CI.
* Bad, because compiling two release trees and running paired benchmarks adds several minutes to
  every local `ci/run` and every pull request, violating ADR 0127's under-one-minute budget for
  `ci/run`.

### Run a nightly-only benchmark against moving `main`

Schedule `.github/workflows/benchmark.yml` once per night comparing `main` against `main~1` or the
previous day's commit.

* Good, because pull requests and merges never trigger benchmark runners.
* Bad, because regressions wait up to 24 hours for detection across multiple merged pull requests,
  and comparing against a moving base allows gradual cumulative slowdowns to pass unnoticed.

### Use an external benchmark harness (`criterion`, `gungraun`/`iai-callgrind`, `hyperfine` or `CodSpeed`)

Replace `xtask/src/benchmark.rs` with an established benchmarking crate, Valgrind instruction
counting or hosted benchmarking service.

* Good, because established tools ship maintained reporting and statistical routines.
* Bad, because `criterion` assumes quiet hosts and takes minutes per 1080p case (ADR 0127);
  `gungraun` (`iai-callgrind`) is Linux-only and Valgrind's serialized guest execution distorts
  multi-threaded Rayon spin-waiting in `ParallelAnalyzer`; `hyperfine` lacks adaptive confirmation
  rounds and per-measurement rational limits; and `CodSpeed` requires an external hosted service
  rather than self-contained contributor runs.

## More Information

Anchored to [docs/performance-baseline.toml](../performance-baseline.toml) and the full *Dominion*
reproduction procedure in [docs/performance.md](../performance.md#reproducing-the-full-dominion-measurements).
Narrows [ADR 0127](0127-the-benchmark-fails-when-the-head-takes-a-quarter-longer-than-the-base.md).
