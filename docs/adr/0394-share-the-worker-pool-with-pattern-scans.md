---
status: accepted
date: 2026-12-12
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Share the worker pool with pattern scans

## Context and Problem Statement

A frame's spatial scan needs its luminance and detector settings. It can
run while flash bands read earlier pictures. Motion, onset and exposure
depend on history. Where should the two checks meet?

## Decision Drivers

* Use idle threads even when only one rule set checks patterns.
* Keep the order of the pictures and the order of rule results.
* Limit simultaneous full-frame buffers.

## Considered Options

* Submit spatial scans to the flash worker pool
* Divide the workers into permanent groups by rule set
* Measure each frame in full before reading another

## Decision Outcome

Chosen option: "Submit spatial scans to the flash worker pool". The driver
records the photometry and settings for each scan. Workers return spatial
results tagged by frame. The analyzer applies the results in frame order
before advancing the pattern history. The same separation works for Ofcom
alone because its flash and spatial checks use different state.

The flash pass separates eligibility, selection of histories and counters,
and reduction of the results into frame totals. The band loop in
`measure_and_detect_fused` stays together under the exception in
[ADR 0310](0310-long-functions-are-split-where-each-part-can-be-checked-alone.md).
The jobs borrow disjoint slices of the same frame planes. Each worker
converts one band, measures it and uses those measurements for detection
and counting before returning the slices. Splitting these steps into
separate dispatches would require a barrier and another read of every
band at each step. Only the ordered reduction updates the frame summaries.

### Consequences

The parallel path needs at least four threads, distinct rules and progressive
SDR or sRGB input. The CLI checks the available memory first. The number
of simultaneous scans stays within the two worker allowances per rule
in the CLI's memory estimate and never exceeds twelve. Flash work uses
spare capacity on frames with little spatial work.

The flash stages share measurements only while their inputs and histories
agree. A different darker-state test can separate two pixels' histories
at the same input value. The detector records these differences until the
states agree again. Near the red chromaticity threshold it uses the full
integer comparison whenever the error bound reaches the threshold.

### Confirmation

Run `ofcom_alone_replays_stripes_and_matches_the_direct_pass` and
`shared_turns_and_short_readings_match_the_scalar_rules`. Compare the
two reports and exit codes on the same file with one and several threads.

## Pros and Cons of the Options

### Submit spatial scans to the flash worker pool

A worker can switch between scan and band tasks. The driver has to retain
the settings for outstanding frames and restore their order.

### Divide the workers into permanent groups by rule set

Each group can own all its history. Several groups repeat the same
measurements, and a single group gets no extra parallelism this way.

### Measure each frame in full before reading another

This needs fewer outstanding pictures. It makes flash work wait for
the slowest spatial scan even when the next frame is ready.
