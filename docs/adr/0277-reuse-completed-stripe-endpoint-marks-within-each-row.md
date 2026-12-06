---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Reuse completed stripe endpoint marks within each row

## Context and Problem Statement

[Issue 164](https://github.com/martinfrancois/seizurecheck/issues/164) identifies repeated tile
queries for pixels of the same stripe. At `606f2c01742afb2c0bc679a4e2eec6eca3d1d81f`,
`MotionWindow::read_completed` calls `endpoint_marks` for each admitted pixel. Each call reads
up to four samples: both stripe endpoints and their outside neighbours. Along a row, pixels
with the same absolute stripe endpoints read the same samples from the completed frame marks.

[ADR 0274](0274-read-motion-evidence-in-its-observation-frame.md) requires this pass to read
completed current-frame observations. Moving the work into the preceding counting pass would
change which observations classification sees. How can the repeated queries be removed while
preserving this ordering and every pixel's contribution to its destination tile?

## Decision Drivers

* Keep every endpoint byte and per-tile count unchanged.
* Preserve current-frame ordering, direction, correspondence and expiry.
* Add no persistent pixel plane or history.
* Keep the change only with measured whole-analysis improvement.

## Considered Options

* Keep the repeated endpoint reads
* Cache one stripe's endpoint byte within each row
* Maintain caches for every scan line in all four directions

## Decision Outcome

Chosen option: "Cache one stripe's endpoint byte within each row". `RowEndpointMarks` stores
the two absolute endpoint columns and their computed byte. It accepts only admitted Rows-primary
pixels with finite distances and in-frame endpoints. Checked arithmetic rejects coordinates
outside that scope. A miss calls the existing helper; a hit reuses its result, including zero.
Unadmitted or ineligible pixels clear the entry. Other directions use the existing helper.

The cache starts empty on every row of every completed-frame pass. Row, direction, frame width
and the immutable marks therefore stay fixed while an entry is reusable. Equal endpoint columns
identify the same four possible sample coordinates, including the same frame-edge exclusions.
The helper does not depend on stripe polarity or pair count beyond admission. Each pixel still
increments its own destination tile, even where a stripe crosses tile or band boundaries.

This changes no rule, threshold, event timestamp or analysis version. It neither extends a
retained observation nor changes the support scan. Columns and diagonals retain their existing
endpoint work. No new OpenSpec behavior is introduced.

### Consequences

* Good, because a run of row-scanned stripe pixels computes its endpoint byte once.
* Good, because the cache is one record per active row scan and cannot outlive the frame.
* Bad, because eligibility and key comparisons add work even when reuse is absent.
* Neutral, because this addresses only the row-scanned part of issue 164.

### Confirmation

The read-count regression fails on the pass-through implementation with 16 reads instead of
one. Focused tests cover zero results, different endpoints, other directions, unreachable and
out-of-frame endpoints, integer overflow, frame-edge neighbours and direction-specific marks.
A complete-read test uses seven-row tiles across sixteen-row bands and a partial final band.
It checks literal counts on 1, 2, 3 and 16 threads, then changes marks in the next frame.
Existing current-frame agreement/reversal and retained-turn tests remain in the motion suite.

## Pros and Cons of the Options

### Keep the repeated endpoint reads

Call the existing endpoint helper separately for every admitted pixel.

* Good, because the existing loop has no cache eligibility check.
* Bad, because every admitted pixel repeats queries already answered for its stripe.

### Cache one stripe's endpoint byte within each row

Reuse one computed byte while successive eligible pixels name the same absolute endpoints.

* Good, because the key identifies the existing helper's inputs under one immutable snapshot.
* Good, because one record per row needs no allocation or persistent state.
* Bad, because it accelerates only Rows-primary stripes with both endpoints in frame.

### Maintain caches for every scan line in all four directions

Keep a separate entry for each intersecting column or diagonal scan line as well as the current row.

* Good, because it would also reuse answers along columns and diagonals.
* Bad, because a row band intersects many such lines, requiring additional indexed state and
  a separate cost measurement. No gain for that design has been measured here.

## Measurement

Measurements are recorded before adoption. They compare frozen release executables from the
base revision above and this cache, using identical generated inputs and complete Analysis
output comparisons. No result expectation is changed to obtain agreement.

Release builds used the pinned CI image on Linux x86-64, Intel Core Ultra 9 285, CPUs 4 through
7. The synthetic comparison uses the same probe and formulas as ADR 0273: 60 progressive
1920x1080 sRGB frames at 30 fps, ITU-R alone, binary period-20 stripes. Pan moves two samples
per frame; oscillation shifts by `3 - abs(frame % 12 - 6)`. Still uses a 960x660 patch with
code 128 outside; grey is code 128 throughout. Horizontal stripes use coordinate y and diagonal
stripes use x+y, both with the same oscillation. Timing covers `Analyzer::push` and `finish`,
excluding generation and output writing. Three pairs alternate build order, with no scheduled
warmup. No builds or tests overlapped the measurements. One-minute load ranged from 1.08 to 3.18.

| Threads | Picture | Baseline fastest / median seconds | Cache fastest / median seconds |
| --- | --- | ---: | ---: |
| 4 | pan | 5.479 / 5.620 | 5.339 / 5.392 |
| 4 | oscillate | 5.450 / 5.481 | 5.299 / 5.332 |
| 1 | pan | 19.026 / 19.219 | 18.313 / 18.361 |
| 1 | oscillate | 18.005 / 18.154 | 17.361 / 17.523 |
| 4 | still | 1.206 / 1.223 | 1.227 / 1.229 |
| 4 | grey | 0.843 / 0.851 | 0.849 / 0.859 |
| 4 | columns | 5.173 / 5.262 | 5.134 / 5.179 |
| 4 | diagonal | 4.037 / 4.084 | 3.954 / 3.959 |

All 48 processes exited zero. Complete Analysis debug outputs match byte for byte between
builds for every input, and also between thread counts for pan and oscillation. Median analysis
time falls 4.1% for pan and 2.7% for oscillation on four threads, and 4.5% and 3.5% on one thread.
Still and grey medians are 0.5% and 0.9% slower. These measurements do not establish a gain on
every workload, real footage, all-six-rule analysis or the complete test suite.

Preserve each release executable outside its Cargo target directory before building the other
revision. Repeat each input three times per build, alternating the order:

```sh
taskset -c 4-7 /path/to/stripe_probe pan 4 60 report.txt
```

The other probe inputs are `oscillate`, `still`, `grey`, `columns` and `diagonal`; the next
argument selects the analysis thread count. The probe source SHA-256 is
`33e4cbfd7a5ad1f69a81ccd9888d914a2e7a467f28e5356df60ce3ab7ebd653c`. Compare the complete report files, not just verdicts.

The standard benchmark uses the unchanged `analysis_speed` and `pattern_speed` examples:

```sh
ci/run cargo build --release --locked -p seizurecheck-core --example analysis_speed --example pattern_speed
ci/run cargo xtask benchmark /path/to/baseline/examples /path/to/candidate/examples
```

The standard benchmark completed all three rounds and passed its unchanged 25% regression
gate. It selects the fastest measurement for each build. Its largest measured slowdown is
about 1.3% on the all-six-rule PQ flashing-red case. The four-thread all-six-rule SDR pan
measured 138.1 ms per frame before and 135.7 ms with the cache, about 1.7% less. These small
changes outside the targeted stripe workload do not establish a general speedup.
