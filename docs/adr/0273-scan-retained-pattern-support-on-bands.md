---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Scan retained pattern support on independent bands

## Context and Problem Statement

At 4bae7bf2f9c4130b8928bbbeb779b8bf84fb9cbf, `MotionWindow::advance_support` serially
scans both frame maps before reading retained turns. It collects failed correspondence and
present directions per tile, then invalidates affected own-tile and neighbourhood histories.
This work was added by [PR 274](https://github.com/martinfrancois/seizurecheck/pull/274), after the
profiles in [issue 155](https://github.com/martinfrancois/seizurecheck/issues/155). Those historical
percentages do not measure this scan. Can bands reduce whole-analysis time without changing
support eligibility or history ordering?

## Decision Drivers

* Preserve correspondence, direction presence, scope independence and every analysis result.
* Keep history updates after all support evidence for the frame is complete.
* Require measured whole-analysis improvement rather than an old profile or a microbenchmark.
* Use the existing band infrastructure without shared mutable tile masks.

## Considered Options

* Keep the serial support scan
* Scan support on bands and merge private masks

## Decision Outcome

Chosen option: "Scan support on bands and merge private masks", because the completed
four-thread synthetic screen reduces whole-analysis time while preserving complete outputs.

Construct `needed` completely before dispatch. Its neighbourhood writes overlap, so that step
stays serial. Each worker reads both immutable whole-frame maps, including samples outside its
band needed by correspondence. It writes only its private `BandTiles<Mask>` entries.

Each admitted pixel contributes direction presence even when that direction is unneeded or
already failed. Workers retain the exact correspondence predicate. A private failure shortcut
can cause extra pure checks compared with the global serial shortcut, but cannot change the
resulting failure bits. OR-reduce both masks from every band before the unchanged invalidation
loop. Only then compute extended marks, count the frame and record new observations. Preserve
the no-before path: every failure bit set, no direction presence.

This changes execution, not thresholds, correspondence geometry, retained lifetimes, pulse
levels, versions or expected results.

### Consequences

* Good, because independent support scans use the existing worker pool.
* Good, because private masks and an OR reduction avoid mutable sharing between overlapping tiles.
* Bad, because per-band allocation, dispatch and repeated failed-direction checks add overhead that must be measured on one thread and sparse content.

### Confirmation

Two mask/ownership tests passed against the extracted serial implementation before parallelization.
They pin split tiles, partial last bands, both map origins, unneeded direction presence,
no-before behavior and independent own/neighbourhood invalidation. These tests establish
baseline parity for an execution-only change; they did not fail on the serial implementation.

After parallelization, a further test verifies correspondence across the band boundary in both
maps. All 46 motion tests pass, including retention and thread-count controls. The public
`observed_turns_expire_after_diagonal_oscillation_stops` regression passes. Run `cargo test -p seizurecheck-core --lib pattern::motion`,
`cargo test -p seizurecheck-core --test pattern observed_turns_expire_after_diagonal_oscillation_stops`,
and `cargo xtask check-adr`. Keep existing result digests and reference expectations unchanged.

## Pros and Cons of the Options

### Keep the serial support scan

Scan every admitted pixel of both maps on the analysis thread using one failure/presence pair
per tile.

* Good, because it avoids band dispatch and private-mask allocation.
* Bad, because the measured moving-pattern analyses spend substantially longer in this implementation.

### Scan support on bands and merge private masks

Partition map traversal into the existing 16-row bands, scan both origins within each job,
and merge their private per-tile masks before history invalidation.

* Good, because the maps remain globally readable while mask ownership stays local.
* Good, because OR preserves all direction bits when a tile spans multiple bands.
* Bad, because the extra scheduling and reduction are not free on small or single-thread workloads.

## More Information

Completed screen: release builds on Linux x86_64, Intel Core Ultra 9 285, CPUs 4–7, four analysis
threads, ITU-R only. The same `stripe_probe` builds 60 progressive 1920×1080 sRGB frames at 30 fps.
Binary stripes use codes 255/0, period 20 and width 10. Pan shifts two samples per frame;
oscillation shifts by `3 - abs(frame % 12 - 6)`. The stationary patch is 960×660 at the top left,
with code 128 outside. Time covers `Analyzer::push` and `finish`; generation and output writing
are excluded. Three pairs per case alternate baseline/candidate order, with no scheduled warmup.
One-minute host load ranged 0.625–2.378. Wall/user/system time and peak RSS were also retained.

| Case | Baseline seconds, pairs 1/2/3 | Candidate seconds, pairs 1/2/3 | Median paired reduction |
|---|---|---|---|
| Pan |12.832 /13.104 /13.057|5.167 /5.223 /5.235|59.90%|
| Oscillate |13.185 /13.336 /13.162|5.071 /5.119 /5.083|61.54%|
| Still |1.406 /1.426 /1.406|1.230 /1.235 /1.233|12.49%|

All 18 invocations exited 0. Each case's six complete Analysis debug outputs were byte-identical.
These synthetic ITU results do not predict all-six-rule real-footage performance.

SHA256 identities:

```text
probe      33e4cbfd7a5ad1f69a81ccd9888d914a2e7a467f28e5356df60ce3ab7ebd653c
baseline   d845447256d87e8db2d8ee5652e82b2a0910ae7886d2f93c0778ffa1dcadc860
candidate  88afb3b1b0756f1300039597411c5e0a1e1df4cb303c1a2730dfea3804789c58
motion.rs  9148da06a0e2b5c6ca919680e3886867deb56cb9baefb280230eb4f08a221c4e
support.rs 80b32fca17a1b4bf303c8ea8ceb75035c5a0669362497b4ab423f90bd80ed339
```

The same probe and alternating-pair protocol also measured one-thread pan, oscillation and
stationary stripes, and four-thread diagonal stripes, horizontal stripes and uniform grey.
Diagonal uses coordinate x+y; horizontal uses y. Both use the same oscillation formula.
Uniform grey uses code 128 throughout. Positive reductions mean less analysis time.

| Case | Threads | Median paired elapsed reduction |
| --- | ---: | ---: |
| pan | 1 | -1.19% |
| oscillate | 1 | 0.06% |
| still | 1 | 3.31% |
| diagonal | 4 | 51.89% |
| columns | 4 | 62.34% |
| grey | 4 | 16.31% |

All 54 synthetic invocations exited 0 with byte-identical complete results per input across
builds. The three inputs measured at both thread counts also matched across counts. One-thread
panning trades about 1.2% median elapsed time for the four-thread gain; these measurements do
not establish performance on arbitrary footage or a whole-test-suite speedup.
