---
status: accepted
date: 2026-12-11
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Replay patterns from an empty map

Narrowed by [ADR 0397](0397-keyframe-seeking-replay-and-still-capture.md): pattern replay seeks backward to nearby keyframes and runs independent stretches concurrently, falling back to sequential decoding when needed.

## Context and Problem Statement

[ADR 0387](0387-report-short-pattern-warnings-from-the-presence-map.md) restarts
the detailed check when an area bound leaves a pattern result open. A few
seconds of stripes then cost a second pass over a feature film. Which earlier
pictures does the detector need to recover the same result?

## Decision Drivers

* Preserve the onset, motion class and area of each pattern and warning.
* Apply each frame to each rule in order, including frames below every limit.
* Avoid a second flash check and limit how many pictures the detector retains.

## Considered Options

* Replay patterns from the last verified break in their history
* Check the entire file again

## Decision Outcome

Chosen option: "Replay patterns from the last verified break in their history",
because each part of the detailed detector has a condition that clears its
dependence on earlier pictures.

An empty map in every active detector ends the direction history of every tile.
The maps must stay empty long enough for motion counts to expire and for every
held pixel to leave the stillness calculation. The restart picture must break
any repeat. If its luminance range admits an edge, the detector also checks for
flat stripes in rows and columns. A single edge leaves no run to carry forward.
When a run survives this test, the earlier verified restart still applies.

The first pass saves the detector choices and photometry state at the break.
The decoder reads the preceding picture for comparison. The detailed pass
rebuilds motion and hold history and supplies the missing measurements.
An ordered queue delivers these measurements and the first pass's results to
the rules. Overlapping stretches share one replay.

A replay shares the original timestamps and advances its own visible prefix.
Copying all earlier timestamps for each new stretch would make repeated short
stretches cost quadratic time. The picture window uses the same decoded frames
even when the caller does not ask for thumbnails. An external replay starts
at the first requested position, discarding any partial pass in memory.

### Consequences

The first pass retains timing and queued results from the first open frame
onward. It keeps one candidate picture per active luminance plane for the
flat-stripe check. Without a verified break, pattern replay starts at the
beginning. If replay leaves a result open, the CLI repeats the full check.

For a frame supplied again by a caller, the analysis checks the position,
timestamp, format and a 64-bit keyed fingerprint of the sample planes. This
costs eight bytes per frame plus vector capacity. A mismatch leaves the bounds
inconclusive. The fingerprint detects accidental substitutions subject to
hash collisions. Callers remain responsible for using the same source.

### Confirmation

The moving-edge test places an edge between moving stripes and a held panel.
It checks the position of the last replay and compares the complete result
with a detailed check from the first frame. Compare both CLI reports and the
exit status on a film excerpt that requires replay.

## Pros and Cons of the Options

### Replay patterns from the last verified break in their history

The CLI reads short stretches when breaks occur near the frames that need
measurement. It must identify each break and keep later results in order.

### Check the entire file again

This uses one detector from the beginning but repeats all the flash checks
and measures every frame's patterns in detail.
