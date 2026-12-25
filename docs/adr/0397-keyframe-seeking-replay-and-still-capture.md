---
status: accepted
date: 2026-12-13
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# Keyframe-seeking replay and still capture

Narrowed by [ADR 0404](0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md), which schedules parallel replay stretches in LPT order on one shared Rayon pool with shared grey-code planes and guarded mid-stretch split trials.

## Context and Problem Statement

[ADR 0391](0391-replay-patterns-from-an-empty-map.md) replays only the stretches where pattern
bounds remained open, and [ADR 0108](0108-still-frames-come-from-a-second-pass-over-the-file.md)
decodes missing HTML failure stills in a second pass. On a two-hour 1080p film, reading from frame
zero to reach a late pattern stretch or a few missing stills decodes tens of thousands of unneeded
frames sequentially. How can replay and still capture jump close to each target timestamp while
guaranteeing that every frame delivered to the analyzer or HTML report is exact?

## Decision Drivers

* Deliver the exact same decoded frame and timestamp as a sequential pass from frame zero.
* Never accept a wrong frame when a container has edit lists, B-frame reorder offsets, open GOPs or
  inaccurate seeking.
* Parallelise independent pattern replay stretches across CPU cores without duplicating work.
* Skip pixel conversion for skipped frames between a keyframe and the requested position.

## Considered Options

* Seek backward to a keyframe with edit-list and reorder backoff, verify timestamps and fall back to
  sequential decoding
* Decode sequentially from frame zero for every replay stretch and still
* Trust FFmpeg's sought timestamp directly without backoff or fingerprint checks

## Decision Outcome

Chosen option: "Seek backward to a keyframe with edit-list and reorder backoff, verify timestamps
and fall back to sequential decoding", because it avoids decoding skipped parts of a feature film
while failing closed to sequential decoding whenever seeking cannot land cleanly before the target.

`PresentedVideo::seek_replay_to` maps the requested presentation timestamp back into container
stream units using the stream's single-entry edit list (`media_time`) when present, and seeks with
`AVSEEK_FLAG_BACKWARD`. If the first decoded picture after a seek lands at or after the target (for
instance due to B-frame `ctts` offsets), it seeks again from 8, then 64, 512 and 4,096 frames earlier
before returning `None`. Between the landed keyframe and the target position,
`skip_replay_picture` advances FFmpeg's decoder state without copying or converting pixel planes.
If seeking returns `None`, the CLI disables seeking for that stream and reopens from frame zero.

Every replayed frame continues to be verified by position, timestamp, format and keyed 64-bit plane
fingerprint (`ADR 0391`). When at least 8 threads are available, `ParallelAnalyzer::replay_parallel`
distributes independent replay stretches across 2 to 4 reader workers sharing the global thread pool
so pattern detection inside each stretch stays multi-threaded. `stills::read` uses the same seek
and skip path for missing HTML failure stills when gaps exceed 250 frames.

### Consequences

* Good, because pattern replay and missing-still extraction skip straight to nearby keyframes
  instead of decoding entire feature films from the start.
* Good, because independent replay stretches execute concurrently on multi-core machines.
* Good, because edit lists, B-frame offsets and non-seekable containers fall back cleanly to
  sequential decoding without ever substituting a wrong frame.
* Neutral, because streams with multi-entry edit lists or non-standard presentation rules skip
  seeking and keep the sequential pass.

### Confirmation

Run `frame_threaded_decoding_and_replay_seeking_match_single_threaded_decoding` in
`crates/seizurecheck-decode/tests/decode/every_run.rs` and
`ofcom_alone_replays_stripes_and_matches_the_direct_pass` in
`crates/seizurecheck-core/src/analysis/parallel.rs`.

## Pros and Cons of the Options

### Seek backward to a keyframe with edit-list and reorder backoff, verify timestamps and fall back to sequential decoding

Translate target timestamps back through single-entry edit lists, seek backward with retry backoff,
skip intermediate pixel copies and fall back to sequential decoding if seeking misses.

* Good, because late replay stretches and stills finish in seconds rather than minutes.
* Good, because every frame is verified by timestamp and replay fingerprint, with automatic fallback.
* Bad, because seeking must account for edit lists and B-frame reorder offsets.

### Decode sequentially from frame zero for every replay stretch and still

Open the file at the start and decode every preceding frame up to each stretch or missing still.

* Good, because no seeking logic is required.
* Bad, because late stretches and stills decode up to the full length of a feature film again.

### Trust FFmpeg's sought timestamp directly without backoff or fingerprint checks

Issue a single container seek to the presentation timestamp and consume frames without checking
edit lists, reorder backoff or replay fingerprints.

* Good, because it requires less code.
* Bad, because B-frame offsets and edit lists can cause seeks to overshoot or misalign frames.

## More Information

Until 2026-12-25 this record said that a seek is repeated from 0.5 s, 2 s and 8 s earlier. The code
has counted frames from its first version on: `BACKOFF_FRAMES` in
`crates/seizurecheck-decode/src/video_file.rs`. The decision is the same, only the numbers were wrong.
