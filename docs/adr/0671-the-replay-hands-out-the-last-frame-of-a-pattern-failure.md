---
status: accepted
date: 2026-12-26
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The replay hands out the last frame of a pattern failure

## Context and Problem Statement

[ADR 0454](0454-a-failure-shows-its-first-and-its-last-frame.md) shows the last frame of each failure
in the HTML report. For a pattern failure it came from another reading of the file after the
analysis. In a two-hour film in 1080p with all six rule sets on 24 threads, that reading took
8.5 s and 70 s of processor time, as
[the issue on this reading](https://github.com/martinfrancois/seizurecheck/issues/1097) records. By
the JSON report, 18 frames only end a pattern failure there. How many frames were read again was not counted. The detailed replay
of the patterns decodes and measures the same frames, and hands out the first frame of a pattern
failure. It lost that one too when the failure was replayed from memory behind a stretch of more than
128 frames. Where should the last frame come from?

## Decision Drivers

* A still must show the frame the analysis read at that time, never another.
* Work that is not needed should go, rather than run beside other work.
* The most memory held must not grow noticeably.

## Considered Options

* The replay hands out the last frame too
* More readers for the second reading, beside the count of the marked pixels
* The second reading as it was

## Decision Outcome

Chosen option: "The replay hands out the last frame too", because it needs no reading of its own.

* Only the next frame tells whether a failure ended. So the replay keeps the last frame so far of a
  failure that is still open, and hands it out when the failure ends or no frame follows.
* It keeps one decoded frame for each stretch that is replayed at the time, and one for the frames
  replayed from memory during the first pass.
* It looks for the failures in the results as they arrive, with rules of its own. The rule sets take
  the results of a stretch only once every earlier stretch is measured. A long stretch waits for the
  end of the first pass, and by then the frames of the later stretches have left the memory.
* The second reading stays for a frame that is still missing:
  * on 4 to 7 threads, where the replay of the file hands out only the first frame of a failure;
  * where no replay runs, such as on fewer than 4 threads, in HDR and interlaced video, in a time
    range, and in a check with too little memory for the first pass over bounds;
  * in the small parallel pass of
    [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md), which keeps
    no pictures for the report in memory;
  * where a replay did not finish, because the whole file is then analysed again without one;
  * for a failure found only in the fields of an interlaced video;
  * when the frame left the memory just before its result came;
  * when the kept pictures take more room than they may.

### Consequences

* Good, because a check in the full parallel pass on 8 threads or more whose pattern failures all come from
  the replay normally doesn't read the file again for their still frames.
* Good, because in the film above the second reading fell from 8.1 to 2.5 s and from 69 to 18 s of
  processor time. The most memory held stayed at 8.2 GiB. That is
  [one undisturbed run of each build](../performance.md#full-dominion-before-version-100). Both allocated memory with
  `mimalloc` 3.3.2, which no release has. With musl's own allocator the times and the memory can differ.
* Bad, because some still frames of that film are read again all the same. Which ones was not looked
  into. Of the reasons above, only the last two can apply to that check.
* Good, because the final look at whether the file changed can start earlier when nothing else reads
  the file.
* Bad, because a stretch that is replayed in parts can hand out a frame that no failure ends with.
  It is scaled and encoded for nothing.

### Confirmation

`a_parallel_replay_hands_out_the_first_and_the_last_frame_of_each_pattern_failure` and
`a_replay_from_memory_hands_out_the_first_and_the_last_frame_of_each_pattern_failure` in
`crates/seizurecheck-core/src/analysis/parallel.rs` check which frames are handed out.
`a_failure_behind_a_long_stretch_hands_out_its_first_and_its_last_frame` and the two tests whose
names start with `async_window_replay` in `crates/seizurecheck-core/src/analysis/batch.rs` do so with
all six rule sets. `the_last_frame_of_a_pattern_needs_no_second_reading` in
`crates/seizurecheck-cli/tests/library.rs` checks that the whole check reads no frame again for a
still.

## Pros and Cons of the Options

### The replay hands out the last frame too

The replay keeps the newest frame that an open pattern failure reaches.

* Good, because the frame is already decoded, checked against the first pass and measured.
* Bad, because a decoded frame stays in memory a little longer.

### More readers for the second reading, beside the count of the marked pixels

Both readings after the analysis run at the same time.

* Good, because the processors that wait there have work.
* Bad, because it decodes the same frames again, and more decoders hold more pictures.

### The second reading as it was

The report fetches each last frame of a pattern failure from the file once the analysis is over.

* Good, because nothing changes in the replay.
* Bad, because each frame costs a seek and the decoding from the keyframe before it.
