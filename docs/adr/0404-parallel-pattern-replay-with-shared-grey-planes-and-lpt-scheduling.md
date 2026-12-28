---
status: accepted
date: 2026-12-17
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Parallel pattern replay with shared grey planes and LPT scheduling

Narrowed by [ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md):
`replay_worker_count` is capped at 3 concurrent replay workers (down from up to 4) and replay
batches hold 4 frames to keep post-Pass-1 replay memory bounded.

Narrowed by [ADR 0710](0710-the-replay-measures-two-frames-at-a-time.md): replay batches hold 2 frames.

Narrowed by [ADR 0678](0678-replay-workers-get-equal-pools-when-smaller-ones-cannot-measure-two-models-at-once.md):
with batches for two photometric models a dominant stretch gets no larger pool when only equal pools
give every worker 8 threads.

## Context and Problem Statement

[ADR 0391](0391-replay-patterns-from-an-empty-map.md) and
[ADR 0397](0397-keyframe-seeking-replay-and-still-capture.md) skip clean regions during detailed
pattern replay and seek directly to nearby keyframes. On a two-hour 1080p film under all six rule
sets, three pattern detectors can still leave dozens of open stretches of uneven length (from tens
of frames to several thousand frames). Running stretches sequentially or partitioning cores into
static fixed-size sub-pools either starves cores or leaves one long stretch as a straggler, while
each detector independently rebuilding grey-code planes duplicates memory traffic. How should
post-Pass-1 pattern replay schedule stretches and share per-frame inputs across detectors without
altering any replay verdict or oversubscribing the machine?

## Decision Drivers

* Minimize post-Pass-1 replay wall time by avoiding single-stretch stragglers and static sub-pool
  under-utilization.
* Preserve bit-for-bit identical pattern motion classification, warnings, failures and timestamps.
* Keep total active threads bounded within physical CPU cores and peak memory bounded.
* Avoid wasted speculative replay work from overly aggressive mid-stretch splits that fail
  convergence.

## Considered Options

* Up to 4 LPT-ordered replay workers on a shared Rayon pool with shared grey planes, priority split and guarded `>= 500`-frame mid-stretch trials
* Static fixed-size sub-pools (`4 x 6` or `2 x 12` threads) per replay worker
* Run all open pattern stretches sequentially on the full Rayon pool

## Decision Outcome

Chosen option: "Up to 4 LPT-ordered replay workers on a shared Rayon pool with shared grey planes,
priority split and guarded `>= 500`-frame mid-stretch trials", because longest-processing-time (LPT)
ordering launches the heaviest stretches first, a unified Rayon pool lets remaining workers absorb
freed cores automatically, shared grey-code planes eliminate redundant per-detector conversion, and
guarded split trials break up genuinely long stretches without triggering repeated retries.

`crates/seizurecheck-core/src/analysis/replay.rs` sorts open stretches by estimated work (LPT,
incorporating pretrial cost weighting) and dispatches up to four concurrent replay workers onto a
single shared Rayon thread pool, with dynamic priority allocation when a dominant stretch is
active. Across the three all-six pattern detectors, replay builds each frame's grey-code plane once
and shares it rather than converting per detector, and runs single-frame pretrial witnessing in
parallel across detectors.

Mid-stretch split trials (`allow_mid_trial`) require a gap of at least 500 frames (or a verified
pattern-free backward probe) before attempting a mid-stretch split; empirical measurements showed
that lowering the unguarded threshold to 260 frames triggered live mid-gap `UncountedPattern`
retries that tripled worker wall time. Short stretches (`<= 400` frames) continue to settle
asynchronously from the in-memory `ReplayWindow` during Pass 1 without starving Pass 1 workers.

### Consequences

* Good, because LPT ordering plus a shared Rayon pool prevents 6-thread straggler tails and keeps
  utilization high across mixed stretch lengths.
* Good, because sharing grey-code planes across the three pattern detectors cuts memory bandwidth
  and conversion CPU during dense replay.
* Good, because gating unguarded mid-stretch splits at `>= 500` frames avoids pathological
  convergence retries while still parallelizing multi-thousand-frame stretches.
* Neutral, because replay scheduling logic in `replay.rs` coordinates pretrial checks, priority
  worker flags and LPT ordering inside one shared pool.

### Confirmation

Run `cargo test --locked -p seizurecheck-core --lib -- analysis::replay` (including
`wave188_safe_mid_stretch_split_260_to_499_gaps_zero_retries`) and verify full-film JSON and HTML
outputs match single-threaded sequential replay byte for byte.

## Pros and Cons of the Options

### Up to 4 LPT-ordered replay workers on a shared Rayon pool with shared grey planes, priority split and guarded `>= 500`-frame mid-stretch trials

Schedule up to four concurrent LPT-ordered replay workers on one shared Rayon pool, share grey-code
planes across detectors, and split long stretches only when convergence is guarded.

* Good, because freed cores flow automatically to the remaining active stretches with zero static
  partitioning waste.
* Good, because shared grey-code planes avoid duplicate conversion across ITU-R/NHK, Ofcom and ISO.
* Bad, because LPT scheduling, priority release and split-trial guards add coordination logic in
  `replay.rs`.

### Static fixed-size sub-pools (`4 x 6` or `2 x 12` threads) per replay worker

Give each replay worker its own isolated Rayon pool of fixed size.

* Good, because workers do not contend on one shared work-stealing queue.
* Bad, because a single long stretch finishes on 6 threads while 18 cores idle (measured at 142.2 s
  replay wall on 1080p Ofcom), and `2 x 12` caps added +468 core-s and +14.0 s wall on all-six
  replay.

### Run all open pattern stretches sequentially on the full Rayon pool

Replay stretches one after another using all worker threads per frame.

* Good, because stretch scheduling is trivial and peak replay memory is minimal.
* Bad, because per-frame decode latency and serial motion steps leave most of 24 cores idle during
  single-stretch replay.
