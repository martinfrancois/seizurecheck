---
status: "accepted"
date: 2026-12-28
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# The queues of the first pass hold one batch of frames

## Context and Problem Statement

The first pass over a video decodes on threads of its own. Decoded frames wait in two queues: one from the
decoder to the thread that offers them to the analysis, and one in front of the analysis. Where memory allowed,
[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md) let 32
frames wait in the first and 48 in the second. At 1080p in 8 bits a frame takes 3 MiB.

On 24 threads with all six rule sets the analysis is the slower side. Both queues are full nearly all the time, and
the decoder waits for room. How many frames should be able to wait?

## Decision Drivers

* A long check in HD holds less memory at its highest point.
* The analysis doesn't wait for frames noticeably longer than before.
* The reports stay the same.

## Considered Options

* 8 frames ahead and 24 in front of the analysis
* 32 frames ahead and 48 in front of the analysis
* One limit in bytes for all frames in memory

## Decision Outcome

Chosen option: "8 frames ahead and 24 in front of the analysis", because the analysis takes at most 20 frames at
once, so 24 waiting frames always hold the next batch, and a queue that is always full makes nothing faster by
being longer.

* The decoder gets as far ahead as in a pass on one thread: 8 frames, or fewer where frames are larger than 4K
  ([ADR 0573](0573-the-frames-decoded-ahead-are-limited-in-bytes.md)).
* The queue in front of the analysis grows from 16 to 24 frames where memory allows. The estimate counts 8 more
  frames for it, where it counted 56 for both queues before.
* The pass with little memory keeps its queues of 4 frames.

### Consequences

* Good, because a check of a one-minute passage of a film in HD on 24 threads held 82 and 115 MiB less at its
  highest point than two runs before the change.
* Good, because the longer queue now fits with less memory: 0.1 GB on top of the analysis at 1080p, before 0.7 GB.
* Neutral, because the 0.6 GB that the queues no longer set aside goes to more threads for the stripe search, a
  longer replay window and the pictures of the report, as far as memory is short for them. With little spare memory a
  check can therefore hold more than before and be faster. It stays within the memory it may take.
* Bad, because the queues bridge fewer frames when the decoder is slow for a moment. In the same passage the
  analysis waited 85 ms for frames, before 49 and 77 ms in two runs.

### Confirmation

`more_frames_wait_for_the_analysis_where_they_fit` and
`cli_parallel_schedule_allocates_workers_queues_and_replay_window_for_1080p` in `crates/seizurecheck-cli/src/run.rs`
test how many frames may wait.

## Pros and Cons of the Options

### 8 frames ahead and 24 in front of the analysis

The first queue is as long as without the parallel pass. The second holds one batch and four frames more.

* Good, because at most 32 frames wait, before 80.
* Bad, because the decoder has to deliver more evenly.

### 32 frames ahead and 48 in front of the analysis

The lengths of ADR 0642.

* Good, because the decoder can be slow for longer before the analysis waits.
* Bad, because up to 48 more frames wait, 142 MiB at 1080p, long before the analysis needs them.

### One limit in bytes for all frames in memory

The decoder waits as soon as all decoded frames together, also those in the analysis, reach a limit.

* Good, because in the same passage a limit of 110 frames saved 76 MiB more than the shorter queues.
* Bad, because the analysis itself keeps frames, for its history and for the replay. How many depends on the video.
  If it kept as many as the limit allows, no new frame would come, so a rule is needed that always lets the
  next batch through.
* Bad, because it needs a new count that has to be kept right wherever a frame is held.

## More Information

The figures come from single runs of a trial program with a switch for each option, on one passage with 24 threads
and `--memory 32GB`, on 2026-12-28 while the machine did other work. They compare memory and waiting, not
running time. The runs before the change differed by 33 MiB. JSON and HTML reports were the same in all of them.

Look at the lengths again when a batch takes more than 20 frames, or when the analysis gets faster than the decoder.
