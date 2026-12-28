---
status: accepted
date: 2026-12-28
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Finish pending Pass-1 flash counts and release Pass-1 pools before replay

## Context and Problem Statement

[ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)
added `release_pass1_flash_only`, `release_pass1_flash_buffers` and `release_pass1_buffers` to
reclaim Pass-1 flash state before post-Pass-1 pattern replay starts. However, counting stages backed
by `Admitter::SynchronyGate` (for the Trace 2024 proposal's luminance and red flash rules) still
had `is_pending_for_end() == true` at the end of Pass 1 because `SynchronyGate` holds the newest
frames undecided until `count_runs(true)` runs inside `finish_with` after replay.

Leaving those Trace 2024 gate stages pending forced Pass-1 release to preserve large buffers across
the entire parallel pattern replay:

* `keep_counting[ci]` stayed `true` for the Trace 2024 luminance and red counting stages as well as
  any `twin_parent` or `stand_in` stage they referenced, keeping their bit-sliced and dense
  `Counter` run rings, `RunTally`, and `SynchronyGate` frames, spares and retired packed bitsets
  resident throughout replay.
* `DetectionStage::in_cells`, `RedDetectionStage::in_cells`, Pass-1 `Analyzer::map_pool`, and the
  CLI decoder's `options.plane_pool` also remained allocated across replay
  (`options.plane_pool.clear()` ran only after replay finished).

On a 580-second *Dominion* passage under all six rule sets at 24 threads (with 2-frame replay
batches and a shared 6-entry replay `MapBufferPool`), those retained Pass-1 buffers added roughly
`220` MiB to the replay peak.

Can seizurecheck finish pending Pass-1 flash counts (`count_runs(true)`) and release those Pass-1
pools before pattern replay starts without changing any verdict, failure span, timestamp, warning,
still capture or error?

## Decision Drivers

* Cut post-Pass-1 parallel replay peak RSS on 1080p all-six feature-film workloads below `4.13`
  GiB without raising peak RSS in Pass 1 or in the small parallel pass.
* Preserve bit-exact JSON, HTML and text reports and identical exit codes across every rule set,
  thread count, replay mode and end-of-stream timestamp (`finish` and `finish_at`).
* Add zero extra CPU work: `count_runs(true)` runs once per analysis instead of being deferred
  until after replay.

## Considered Options

* Finish pending Pass-1 flash counts and release Pass-1 pools before replay
* Keep `count_runs(true)` inside `finish_with` after replay and only clear `in_cells`, Pass-1 `map_pool` and `options.plane_pool`

## Decision Outcome

Chosen option: "Finish pending Pass-1 flash counts and release Pass-1 pools before replay", because
running `count_runs(true)` at Pass-1 release is mathematically identical to running it inside
`finish_with`, frees every pending Trace 2024 `SynchronyGate` stage (its gate frames, spares, run
rings and any kept twin or stand-in stages) together with `in_cells`, Pass-1 `map_pool` and the
decoder `plane_pool` before parallel replay workers allocate, and cut replay peak RSS on the
580-second *Dominion* passage by `220` MiB (moving the overall peak out of replay and down to
`4,003` MiB with `0` KiB swap).

This narrows
[ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)
(extending Pass-1 release to flush pending `SynchronyGate` counting stages, release their gate
buffers and run rings, and clear `in_cells`, Pass-1 `map_pool`, and `options.plane_pool` before
replay rather than after).

1. **Early end-of-stream flash flush (`analysis.rs`, `setup.rs`, `finish.rs`, `replay.rs`):**
   - `Analyzer` tracks `pass1_flashes_finished: bool` (initialized `false`).
   - `Analyzer::flush_pending_flashes_for_release` runs at the start of `release_pass1_flash_only`
     and `release_pass1_buffers` when `self.frames > 0 && !self.pass1_flashes_finished`.
   - It checks `pending_needs_lazy`: if `lazy_red_share` or `lazy_red_share_extra` is still
     unsettled and any rule with whole-frame red cohorts (`window.is_none() &&
     !kinds[1].cohorts.is_empty()`) reads a pending counting stage, the flush is deferred until
     after deferred red-share settles in `replay_stretches_parallel` (which re-calls
     `release_pass1_buffers` before spawning parallel replay workers). For all six built-in rule
     sets, only Trace 2024 stages are pending at Pass-1 end and whole-frame lazy red-share excludes
     Trace 2024, so built-in all-six flushes immediately at Pass-1 end.
   - `tier_red` is released only when `keep_counting.iter().all(|&keep| !keep)` so a deferred
     stage can never lose `tier_red` before its flush.
   - `finish_with` skips the duplicate `count_runs(true)` call when `self.pass1_flashes_finished`
     is already `true`, while still running `end_last_frame(stated)`, `gate.found_a_frame()?`,
     `measure_patterns`, and `rule.finish_counts(end, range_end)`.
2. **Additional Pass-1 buffer reclamation (`flash/admission.rs`, `counting.rs`, `stages.rs`,
   `analysis.rs`, `run.rs`):**
   - `SynchronyGate::release_pass1_buffers` clears `frames`, `spare` and `retired_packed`, called
     from `CountingStage::release_pass1_buffers`.
   - `DetectionStage::release_pass1_buffers` and `RedDetectionStage::release_pass1_buffers` clear
     `self.in_cells = None`.
   - `Analyzer::release_pass1_buffers` trims Pass-1 `self.map_pool.trim(0)`.
   - `seizurecheck-cli` clears `options.plane_pool.clear()` right before `memory::reclaim_heap()`
     when `release_pass1_flash_buffers()` or `release_pass1_buffers_if_ready()` succeeds.

**Why running `count_runs(true)` earlier cannot change any result:**

* **Clock and stated end time (`flash/clock.rs`):** `count_runs(true)` and every `take_counted` /
  `tier.track` call read only `self.clock`'s already-pushed frame timestamps. They never read the
  stated end timestamp of the last frame (`end_of_newest(stated)` in
  `crates/seizurecheck-core/src/flash/clock.rs` only reads `self.clock`'s `time_base` and newest
  frame timestamp inside `end_last_frame(stated)` in `finish_with`, and `self.clock` is never
  cleared by Pass-1 release). Closing the final frame's count timeline and extended-flashing warning
  at `end` (`rule.finish_counts(end, range_end)` and `extended.finish(end)`) still runs in
  `finish_with` after `end_last_frame(stated)` using the exact same `end` value, including when a
  luminance or red failure ends on the last frame after a timestamp gap.
* **Videos without a replay:** When a video has no pattern replay stretches,
  `release_pass1_flash_only` (when `release_flash_on_feed_end` is armed, the bounds pass is active,
  and at least one frame was offered) or `release_pass1_flash_buffers` sets `pass1_released = true`
  (rejecting any subsequent frame offer with `AnalysisError::Pass1BuffersReleased`) and runs
  `count_runs(true)` once. `finish_with` then sees `pass1_flashes_finished == true` and produces
  the exact same `Analysis`. If no frames were offered (`self.frames == 0`),
  `flush_pending_flashes_for_release` returns early and `finish_with` still returns
  `Err(AnalysisError::NoFrames)`. If every offered frame fell outside the requested time range or
  `stated` has a different time base, `end_last_frame(stated)` and `gate.found_a_frame()` still
  return the exact same errors in `finish_with`.
* **Single-frame fallback and direct `Analyzer` callers:** When `uses_bounds_pass` is `false` or a
  caller drives `Analyzer::push` directly without calling any Pass-1 release helper,
  `pass1_flashes_finished` stays `false` and `finish_with` executes `count_runs(true)` exactly as
  before.
* **Still capture ordering:** `captures.end` in `ParallelAnalyzer::feed_using` runs before
  `release_pass1_flash_only`, and `finish_with` takes no capture sink, so captured still positions
  are identical.
* **Deferred red-share guard:** `pending_needs_lazy` prevents flushing any pending stage whose
  rule depends on unsettled whole-frame red cohorts until after `lazy_red_share` resolves.

### Consequences

* Good, because on the 580-second *Dominion* passage (all six rule sets, 24 threads, musl +
  mimalloc 3.7.2, `--memory 32GB`, 3 replay workers with 2-frame batches and the shared 6-entry
  `MapBufferPool`, one check each beside background load on 2026-12-28, `0` KiB swap on both
  checks, exit code `1` and byte-identical JSON and HTML reports), replay sampled peak fell by
  `220` MiB (`4,124 -> 3,904` MiB) and overall peak RSS (`VmHWM`) fell from `4,124.8` MiB to
  `4,003.0` MiB (`3.91` GiB), moving the overall peak out of replay into Pass 1 (`3,985` MiB).
* Good, because Pass-1 peak RSS is unchanged (flushing runs only after Pass-1 frames have been
  offered) and small-pass (`4.1GB`) peak RSS cannot increase because buffers are only freed
  earlier.
* Good, because `count_runs(true)` performs the exact same work once per video rather than adding
  any extra computation; on the 580-second passage CPU time was `2,318.2` core-s against `2,455.6`
  core-s without the flush (single runs beside background load).
* Neutral, because clearing `options.plane_pool` between Pass 1 and replay means replay decoders
  allocate fresh `3.0` MiB YUV420p8 frames on demand (bounded by `REPLAY_FRAMES_AHEAD`) rather than
  reusing idle Pass-1 decoder planes; on the 580-second passage minor page faults changed from
  `21.74 M` to `22.25 M` (`+0.51 M`), while replay peak fell by `220` MiB.

### Confirmation

* `cargo test -p seizurecheck-core --lib -- flash::admission::tests::synchrony_gate_release_pass1_buffers_clears_frames_and_spares analysis::parallel::tests::release_flash_on_feed_end_matches_single_pass_across_thread_counts analysis::parallel::tests::early_flash_flush_matches_single_pass_with_last_frame_failures_and_gap`
  verifies `SynchronyGate::release_pass1_buffers`, asserts that pending `SynchronyGate` counting
  stages are cleared at feed end (which fails without this change), and verifies bit-exact parity
  against single-pass `Analyzer` on luminance and saturated-red failures ending on the last frame
  after a timestamp gap (Trace 2024 alone via `release_pass1_flash_only`, Trace 2024 paired with
  Ofcom, WCAG 2.3.1, Ofcom, and all six rule sets; on 1, 4 and 24 threads; with and without
  parallel replay; with single-frame fallback; and with both `stated = None` and
  `stated = Some(...)`).
* Both passage runs on the 580-second *Dominion* excerpt produced exit code `1` and byte-identical
  JSON and HTML reports. Hosted report parity (GitHub Actions run `52213361862`, `--memory 32GB`,
  fresh output files, checking exit code, text, JSON and HTML) confirmed zero differences against
  [state 10](../performance.md#states-of-the-code-between-070-and-100), which lacks this
  change, across all 1,028 test videos (`420` exit 0, `188` exit 1, `420` exit 2) and
  all 17 public clips (`10` exit 0, `7` exit 1) on 1, 4 and 24 threads (and identical results
  across thread counts).

## Pros and Cons of the Options

### Finish pending Pass-1 flash counts and release Pass-1 pools before replay

Runs `count_runs(true)` at Pass-1 release (when no pending stage needs unsettled `lazy_red_share`)
and frees `SynchronyGate` buffers, pending `Counter` run rings and kept twin or stand-in stages,
`in_cells`, Pass-1 `map_pool` and `options.plane_pool` before parallel replay allocates.

* Good, because it removes `220` MiB from the 1080p all-six replay peak with identical reports and
  no added algorithmic work.
* Good, because the `pass1_flashes_finished` flag and `pending_needs_lazy` guard preserve exact
  behavior across every path (with replay, without replay, single-frame fallback, direct `Analyzer`,
  and stated end timestamps).
* Bad, because `options.plane_pool.clear()` drops idle Pass-1 decoder planes so replay readers
  fault in their own bounded decoded-frame ring (`+0.51 M` minor faults on the 580-second passage).

### Keep `count_runs(true)` inside `finish_with` after replay and only clear `in_cells`, Pass-1 `map_pool` and `options.plane_pool`

Leaves Trace 2024 `SynchronyGate` stages pending until after replay and reclaims only `in_cells`,
Pass-1 `map_pool` and `options.plane_pool`.

* Good, because `count_runs(true)` remains at a single call site in `finish_with`.
* Bad, because `keep_counting` leaves Trace 2024's `SynchronyGate` frame deque, spares and retired
  bitsets, its luminance and red `Counter` run rings and `RunTally`, and any kept twin or stand-in
  stages resident throughout the entire parallel replay.

## More Information

* Measurements on the 580-second *Dominion* passage are recorded in
  [Performance](../performance.md).
* Related records:
  [ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md),
  [ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md).
