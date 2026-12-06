---
status: accepted
date: 2026-11-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers]
---

# Record relaxed-tier strength on row bands

## Context and Problem Statement

[Issue 69](https://github.com/martinfrancois/seizurecheck/issues/69) identifies relaxed-tier strength
recording as a serial pass over the frame. At `798e2e03ca7c6894726890e74c1bace13b8e0cc9`,
`RunStrengths::record` writes three per-pixel planes after counting finishes. Each pixel reads
only its own transition, origin, luminance and completed run ring. Can this pass use the
existing row bands without changing strength histories or pause interpretations?

## Decision Drivers

* Every result and interpretation remains identical across thread counts.
* Keep the existing planes and completed counter; add no per-pixel storage.
* Measure the complete analysis before accepting a performance change.

## Considered Options

* Record each row band independently
* Keep strength recording serial

## Decision Outcome

Chosen option: "Record each row band independently", because each band owns disjoint mutable
slices of all three strength planes and only reads the completed counter. The measured
8-thread analysis improves on both tested workloads. The existing `Bands` worker pool runs the
jobs; one-thread analysis still runs on the calling thread.

A new run still captures its origin before strength is tested. Later members compare with that
same origin. A strong member records the run's start and pause flag, and a missing transition
changes nothing. No threshold, duration, analysis version or pinned result changes.

### Consequences

* Good, because this pass no longer leaves the analysis workers idle.
* Good, because it introduces no reduction or cross-band write.
* Bad, because dispatch adds a small per-band allocation and scheduling cost. The fastest
  measured single-thread flashing run is 3.4% slower; its median is 0.4% slower.
* Neutral, because tier measurement, scene-change counting and other serial passes remain
  separate work under issue 69.

### Confirmation

`strength_history_keeps_origins_and_pauses_across_partial_bands` checks literal history values
on 1, 2, 3 and 16 threads, including a partial final band, the exact strength boundary, later
strong members, missing transitions and a run after a pause. Existing NHK/JBA relaxed-tier and
HDR tests check public results. `generated_digest::every_number_of_threads_gives_the_same_analysis`
and the unchanged result digests check complete analysis results across thread counts.

Reproduce the performance comparison using the commands and measurements below. The ordinary
workspace test suite also covers the unchanged reference expectations.

## Pros and Cons of the Options

### Record each row band independently

Zip the three mutable planes into the existing 16-row bands. Each worker uses the band's
absolute pixel offset to read the completed counter and input planes.

* Good, because mutable slices make the ownership boundary explicit.
* Bad, because dispatch costs time even when a band's transitions do little work.

### Keep strength recording serial

The calling thread visits every pixel while the analysis workers wait.

* Good, because it avoids job dispatch and is a shorter loop.
* Bad, because both measured 8-thread workloads take about 10% longer.

## More Information

Release builds use the pinned CI image. The baseline is `798e2e03ca7c6894726890e74c1bace13b8e0cc9`;
the candidate changes only strength recording and its call site. Measurements on 19 November
2026 used an Intel Core Ultra 9 285, Linux, CPUs 0 through 7, 1920x1080 sRGB, 60 frames and only
NHK/JBA. Three separate processes per build and workload alternate baseline/candidate order.
No builds or tests overlapped the measurements. The sampled one-minute host load ranged from
0.50 to 1.29. All 24 processes exited zero and reported one failed rule set.

| Threads | Picture | Baseline fastest / median ms | Banded fastest / median ms |
| --- | --- | ---: | ---: |
| 8 | flashing | 27.9 / 28.3 | 25.2 / 25.4 |
| 8 | noise | 76.3 / 76.7 | 68.0 / 68.4 |
| 1 | flashing | 82.3 / 84.9 | 85.1 / 85.2 |
| 1 | noise | 288.6 / 292.0 | 289.7 / 290.4 |

Build each revision with `ci/run cargo build --release --locked -p seizurecheck-core --example analysis_speed`.
Preserve each executable outside the Cargo target directory, then run each three times:

```sh
taskset -c 0-7 /path/to/analysis_speed NHK/JBA --content sRGB --picture flashing --frames 60 --threads 8
```

Repeat with `noise` and with one thread. Times exclude frame generation, as the example documents.
These are complete generated-frame analysis measurements, not decoded-file timings, a broad
benchmark or evidence that the full test suite is 10% faster. Failure counts alone do not prove
result equality; the regression suite supplies that check.
