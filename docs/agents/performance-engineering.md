# Performance engineering

Methodology and empirical lessons from cutting full two-hour 1080p *Dominion* analysis from a
projected 4h52m to 14m53.78s (all six rule sets) and 12m05.83s (Ofcom Annex 1 alone) at the pinned
baseline, with 100% bit-exact JSON and HTML parity.
[Version 1.0.0](../performance.md#full-dominion-at-version-100) takes 15m44.61s and 11m01.45s with the
Linux archive. [Version 0.7.0](../performance.md#full-dominion-at-version-070) took longer. Read this page before
changing hot analysis/decoding paths, investigating a speed regression, reproducing full-film numbers,
or updating `docs/performance-baseline.toml`.

## Before proposing an optimisation

1. Check [Unsuccessful and rejected optimizations](../performance.md#unsuccessful-and-rejected-optimizations)
   first. Over 160 experiments are recorded with measured outcomes, root causes and revisit criteria.
   Retry a rejected idea only when its stated revisit criteria have changed.
2. Check whether the change preserves fast-path invariants guarded by unit tests:
   - 8-bit 4:2:0 H.264 decodes to `Pixels::PlanarYCbCr8` ([ADR 0396](../adr/0396-native-8-bit-planar-ycbcr-frame-storage.md));
   - 25 fps 8-bit SDR BT.709 streams take `plan_all6_batch` (`K = 20`, `BitSlicedBand`,
     [ADR 0401](../adr/0401-all-six-band-persistent-batching-and-bit-sliced-counters.md)) and
     Ofcom-only `plan_band_batch` (`K = 7`,
     [ADR 0398](../adr/0398-band-persistent-multi-frame-flash-batching.md));
   - non-red colour streams stay lazily certified ([ADR 0403](../adr/0403-lazy-red-share-certification-for-whole-frame-cohorts.md));
   - clean panning streams certify in `scan_q` without spurious pattern replay
     ([ADR 0402](../adr/0402-quantized-row-major-pattern-bounding-and-compaction.md));
   - CLI high-core scheduling allocates a queue of one batch before the analysis
     ([ADR 0684](../adr/0684-the-queues-of-the-first-pass-hold-one-batch.md)), bounded pattern workers,
     in-memory replay windows and concurrent replay workers (`cli_parallel_schedule` in
     `crates/seizurecheck-cli/src/run.rs`).

## Measurement discipline

- **Track both CPU time / hardware counters and wall-clock time.** Record `user + sys` core-seconds
  (or `perf stat` instructions/cycles) alongside elapsed wall time. When CPU time drops while wall
  time rises (or vice versa), stop and diagnose the discrepancy (lock contention, thread starvation,
  cache spilling, thermal throttling or host load) instead of guessing or trusting one metric.
- **Control host load and thermal state.** Record 1-minute load average, CPU idle percentage and
  package temperature before and after runs. On shared or enclosed hosts, thermal throttling or
  background load can swing wall time by 5% to 20%: re-measure after load settles rather than
  rejecting a sound change on a noisy run.
- **Validate samples against the full film.** Short excerpts can overstate gains or miss full-film
  effects (such as pattern replay scheduling, temporal cache staleness and memory reclaim). Use a
  fast local core-analysis gate (`cargo xtask benchmark --against-baseline --suite film`) and
  standalone stream-copy excerpts analysed without `--from`/`--to` (which disable parallel decoding
  and analysis) for rapid iteration, then verify meaningful gains on full 1080p *Dominion* with
  `--threads 24`, `--json` and `--html` on a host with at least 20 GiB free RAM before claiming an
  end-to-end speedup.
- **Measure the first pass and the replay on cuts of their own, with every processor at work.** Ten
  passages of one minute gave the replay far more weight than the film does, and on 16 reserved
  processors the waiting for memory was too small. Together they promised 10% less time where
  the film took 1% more ([rejected log](../performance.md#pattern-replay-and-parallel-orchestration)).
  Two cuts of *Dominion* stand for the film within 6% on 24 threads, alone on the machine, with
  `--memory 32GB` and both reports:
  - For the first pass 12 pieces of 50 seconds, one every 10 minutes from 4m35s on. The film's first
    pass takes 12.1 times as long.
  - For the replay the 12 stretches that the film replays, each with 60 frames before and 75 after
    it. Their replay takes as long as the film's. The stretches, by frame number from 0: 8041 to 9085, 9200 to
    10013, 17355 to 17743, 35455 to 35932, 40203 to 43990, 80964 to 85268, 132474 to 133431, 134294 to 134894,
    136586 to 136827, 139909 to 142617, 143904 to 145159 and 155956 to 158397.

  Cut at key frames without coding again, and check that the time stamps stay even (one frame every
  40 ms), because a gap ends the batches of the first pass. Read the time of each part from the
  progress line.
- **Use complete balanced ABBA blocks for wall-clock comparisons.** Run `base`, `head`, `head`,
  `base` per block on the same machine after a warmup pass and compare the median block ratio
  `(head₁ + head₂) / (base₁ + base₂)` so first-slot and second-slot order bias cancels cleanly.
- **Keep parity exact.** Compare JSON and HTML reports byte for byte (normalizing `tool_version`
  and the ADR 0161 doc link ref only when comparing across versions or tags) and verify identical
  exit codes on every measured workload. Between a revision before and one after
  [ADR 0670](../adr/0670-the-still-frames-are-compressed-at-the-fast-level.md), compare the pixels
  of the images in the HTML, not their bytes.

## Hardware and architecture findings (reference Intel Core Ultra 9 285, Linux x86-64)

The hardware observations below were measured on the 24-core Intel Core Ultra 9 285 (8 P-cores +
16 E-cores, 32 KiB E-core L1I/L1D, shared 4 MiB E-core L2 clusters, 36 MiB L3, baseline x86-64
SSE2). Remeasure before generalizing cache-size thresholds to ARM64 or other cache hierarchies:

- **Keep Phase-1 working sets small and watch `TemporalPatternTracker` staleness.** On the reference
  CPU, keeping Phase-1 band sweeps single-pass within the 3-slot tile ring (`<= 34 KiB`/thread)
  avoided 32 KiB L1D spills. Earlier with `u32` `lum_outs`, `ALL6_MAX_BATCH_FRAMES > 14` spilled
  shared 4 MiB E-core L2 clusters; even after `lum_q` lifted that L2 cap, raising `K` from 20 to 32
  made `TemporalPatternTracker` checkpoints 12 frames staler and cost more in pattern re-evaluations
  than flash batching saved.
- **Never oversubscribe physical cores.** Keep total active OS threads at or below physical core
  count (`<= N_cores`) and bound concurrent `AsyncPatternBounds` jobs to fit L3 capacity. Dedicated
  extra OS thread pools beside Rayon caused CFS preemption and L2/L3 thrashing.
- **Respect heterogeneous P/E scheduling and task granularity.** Keep fine-grained `.with_max_len(1)`
  work stealing on `Bands::run` so P-cores do not stall behind E-cores on hybrid CPUs, and avoid
  submitting `< 2 ms` critical-path tasks to a busy shared Rayon pool.
- **Preserve baseline SSE2 auto-vectorisation shapes on x86-64.** Keep hot loops branchless on
  narrow 16-byte / `u16` chunks without table gathers, and inspect disassembly when changing loop
  element widths. Blanket `x86-64-v3`/AVX2 compilation yielded `< 1.2%` net gain on the hot kernels.
- **Keep `seizurecheck-core` and `seizurecheck-decode` at one codegen unit in release builds**
  ([ADR 0311](../adr/0311-the-core-crate-is-built-as-one-codegen-unit-in-release-builds.md),
  [ADR 0184](../adr/0184-the-decode-crate-is-built-as-one-codegen-unit-in-release-builds.md)) with
  `lto = "thin"`. Fat LTO measured 0.0% speedup while slowing release links.

## Regression gate and updating the baseline

- Contributors on Linux, macOS and Windows run the same CI regression gate locally with:

  ```sh
  cargo xtask benchmark --against-baseline           # film gates + microbenchmarks
  cargo xtask benchmark --against-baseline --suite film  # fast feature-film gates only
  ```

- `.github/workflows/benchmark.yml` runs the same check against the pinned commit in
  `docs/performance-baseline.toml` on code PRs, pushes to `main` (cancelling superseded `main` runs
  so merges never queue), nightly and on demand
  ([ADR 0405](../adr/0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md)).
- The baseline runs the examples of the commit that `programs` names in that file, not the head's.
  When the pictures of an example change, the comparison ends with an error until the baseline has
  programs that draw the same ones
  ([ADR 0604](../adr/0604-the-pinned-baseline-is-measured-with-programs-written-for-it.md)).
  It doesn't notice a change to the analysis settings in an example, so don't make one while a
  baseline is pinned.
- `cargo xtask benchmark --suite command --against-baseline` compares the whole command on a real clip,
  and `.github/workflows/command-speed.yml` runs it in CI. Look at the processor time of the busiest
  threads first, the single one under Ofcom and the three together under all six rule sets: the others
  wait for them, and the time of all threads together can hide that
  ([ADR 0607](../adr/0607-the-speed-check-also-measures-the-whole-command-on-a-real-clip.md)).
- Update `docs/performance-baseline.toml` only after clean, uninstrumented back-to-back full
  *Dominion* runs (Ofcom-only followed by all six, `--json` and `--html`) confirm both stay under
  15 minutes with byte-identical reports. For all six rule sets that is stricter than the limit
  of 16 minutes for version 1.0.0
  ([ADR 0693](../adr/0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md)).
  Move `programs` together with `commit`: to the same commit
  when it has all three examples. The exact reproduction procedure is in
  [Reproducing the full Dominion measurements](../performance.md#reproducing-the-full-dominion-measurements).
