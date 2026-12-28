---
status: accepted
date: 2026-12-12
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Share the worker pool with pattern scans

Narrowed by [ADR 0398](0398-band-persistent-multi-frame-flash-batching.md): eligible whole-frame flash passes process up to 7 consecutive frames per band before committing summaries and submitting pattern pre-scans in order.

Narrowed by [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md): with less memory
than this path asks for, a check can run in a small parallel pass.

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
of simultaneous scans starts within the two worker allowances per rule
in the CLI's memory estimate. With memory to spare the CLI allows more,
and further workers help while many scans wait or the analysis waits for
them. Flash work uses spare capacity on frames with little spatial work.

The flash stages share measurements only while their inputs and histories
agree. A different darker-state test can separate two pixels' histories
at the same input value. The detector records these differences until the
states agree again. Near the red chromaticity threshold it uses the full
integer comparison whenever the error bound reaches the threshold.

### Memory for a single rule set

The figures in this section are those of the time. The thresholds in megabytes changed with the estimates
([ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md) and
[ADR 0652](0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md)). The numbers of scans,
waiting jobs and queued frames changed too, and a single rule set can now get a replay window from
`keep_recent`. Today's scans and queues are in `plan_parallel_schedule` and `small_parallel_schedule`
of `crates/seizurecheck-cli/src/run.rs`. The waiting jobs and the further workers are in
`AsyncPatternBounds::new` of `crates/seizurecheck-core/src/analysis/pattern_async.rs`. For the small pass
`SMALL_PASS_PATTERN_QUEUE` of `run.rs` sets the waiting jobs.

For a single rule set with a pattern check, four to seven threads allow
one scan at a time. Eight or more allow two. A worker takes one of that
many scratch sets before it starts. It checks for more work and returns
the set under the same queue lock. Releasing a separate worker counter
first let the next scan allocate another set while the previous one
still held its buffers.

The CLI reserves twice the estimate for flashing video, plus 832 bytes
per pixel for one rule set. That extra allowance counts two histories of
32 four-byte samples and two sets of 48 six-byte pictures. The actual
workers share pictures. The following counts describe what overlaps.

* The first pass holds up to 16 pattern jobs in total, including active
  scans and completed results awaiting earlier frames. A result takes
  over the job's luminance plane. The history and the motion probe can
  refer to the same plane. When the image budget covers a full
  frame, the capture ring retains up to 32 originals after eviction.
  The decode and analysis queues hold two and 16 frames respectively.
* Before replay the first pass drains the jobs and recent pictures.
  Scratch and recycled planes can remain. The original analyzer and the
  analyzer for detailed replay overlap. A trial restart can hold 32
  unresolved pictures and the one that decides whether to keep trying.
  A single rule gets no extra replay window from `keep_recent`.
* HTML thumbnails use the space above the reserve, up to 4 GiB. As in
  [ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md),
  the estimate guides admission. The allocator, decoder, metadata and
  report size also affect resident memory.

At 1920 by 1080 and 25 fps the first whole megabyte that permits this path
is 3,788 for ITU-R, 4,078 for ISO, 4,119 for NHK/JBA and 4,223 for Ofcom.
Below that threshold an input that fits the ordinary check still uses
the requested thread count. WCAG and the Trace proposal alone always
take the ordinary path.

### Confirmation

Run `one_standard_uses_pattern_bounds_only_when_their_memory_fits`,
`a_replacement_worker_reuses_the_returned_scratch`,
`ofcom_alone_replays_stripes_and_matches_the_direct_pass` and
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
