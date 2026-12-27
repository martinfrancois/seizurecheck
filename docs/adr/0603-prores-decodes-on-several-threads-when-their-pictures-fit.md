---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to implement the issues of the milestones up to 1.0.0"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# ProRes decodes on several threads when their pictures fit in memory

Narrowed by [ADR 0652](0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md): the warning
about two close frames, which comes while the analysis runs, counts the pictures of the decoder threads.
The second estimate rose for four rule sets, and so did the memory from which ProRes decodes on several threads.

Narrowed by [ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md):
on 24 threads parallel replay runs 3 readers (`8` and twice `4` decoder threads, 16 pictures, about
0.27 GB at 1920 by 1080 and 1.06 GB at 3840 by 2160) instead of 4 readers (`8` and 3 times `4`, 20
pictures).

## Context and Problem Statement

[ADR 0395](0395-frame-threaded-decoding-with-single-thread-fallback.md) lets the command decode H.264,
HEVC, VP9 and AV1 on two to five threads and start again on one thread after any error. ProRes, the
usual format of a master in high definition, stayed on one thread. One thread decodes about 53 ProRes
pictures of 1920 by 1080 in 4:2:2 a second, so the analysis waits for the decoder
([issue 694](https://github.com/martinfrancois/seizurecheck/issues/694)).

Each decoder thread holds a picture of its own. A ProRes picture takes up to 8 bytes per pixel, where
8-bit 4:2:0 video takes 1.5, and the memory estimates of
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md) come from peaks
that hold no ProRes picture on several threads.

Can ProRes decode on several threads with the same outcome in every run, and how does the memory for
their pictures count?

## Decision Drivers

* A file gets the same frames, verdicts, reports and refusals on any number of threads.
* A file that the machine can analyse must not be refused, or warned about, because of a faster way to
  decode it.
* The command must not take memory that it did not count.

## Considered Options

* Several threads only when their pictures fit beside the second estimate
* Several threads always, with their pictures added to both estimates
* Several threads always, with nothing added
* One thread, as before

## Decision Outcome

Chosen option: "Several threads only when their pictures fit beside the second estimate", because it
is the only faster option that neither refuses a file that ran before nor takes memory that is not
counted.

ProRes joins the codecs of ADR 0395. Each ProRes picture is coded on its own, so no picture depends on
another thread's work. A damaged file still starts again on one thread, because a thread can log
damage earlier or later than the picture it belongs to.

For ProRes the command counts 8 bytes per pixel, the size of the largest picture the decoder gives
(4:4:4 with alpha, two bytes a sample), for each decoder thread of the stage that opens the most:

| `--threads` | Main pass | Parallel replay | Missing stills | Counted |
| ---: | ---: | ---: | ---: | ---: |
| 4 | 2 | none | 2 readers with 2 | 4 |
| 8 | 2 | 8 and 4 | 2 readers with 2 | 12 |
| 24 | 5 | 8 and 3 times 4 | 6 readers with 2 | 20 |

The stages come one after the other. In the replay each reader opens its decoder with 4 threads while
there are several of them. The last one left can open it again with up to 8, while the others still
close theirs. Twenty pictures are 0.33 GB at 1920 by 1080 and 1.33 GB at 3840 by 2160.

If the memory the analysis may take is less than the second estimate and these pictures, the file
decodes on one thread. For interlaced video the estimate is the one for its fields, at twice the
frame rate. The refusal and the warning keep their figures.

Once the analysis is over, the pictures of the HTML report may take what memory is left when the disk
has no room for them ([ADR 0605](0605-the-pictures-of-the-report-leave-a-full-disk.md)). Readers of the
missing stills with several decoder threads hold ProRes pictures at the same time, so what those take
is taken off first. Readers on one thread, and those of the other codecs, count nothing, as before.

The parallel pass asks for the pictures on top of what it asked for before. Where the memory is enough
for that pass and not for the pictures on top, the file decodes on one thread and keeps the pass.

### Consequences

* Good, because several threads decode a ProRes file faster than one, so the analysis should wait less
  on a machine with memory to spare. How much time a whole check saves is not measured yet.
* Good, because a ProRes file starts, warns and is refused at the same memory as before.
* Bad, because a damaged ProRes file is opened twice, as ADR 0395 accepts for the other codecs.
* Bad, because the command opens the file before it knows the size and the memory it needs, and the first
  picture of several decoder threads comes only when each holds one. On 20 threads or more an open can so
  hold five pictures instead of one, 1.33 GB at 7680 by 4320. It matters only with less memory than the
  first estimate asks for, where the command refuses the file or the system ends it before that.
* Bad, because a run near the second estimate, or near the memory at which the parallel pass starts, is
  slower than one with a little more memory, and no message says so.
* Bad, because on a full disk the decoder threads can take the memory that the pictures of the report
  needed. That report then has no still frames, and a warning says so.
* Neutral, because 4:2:2 pictures take half of what is counted. The count stays one figure, since what
  it decides is a small part of the estimate.
* Neutral, because the other four codecs count no pictures of their own. The peaks behind the estimates
  were measured with two of their decoder threads.

### Confirmation

* `frame_threaded_decoding_and_replay_seeking_match_single_threaded_decoding` and
  `the_fields_of_prores_are_the_same_on_several_decoder_threads` in
  `crates/seizurecheck-decode/tests/decode/every_run.rs`
* `prores_has_the_same_report_on_one_decoder_thread_and_on_several` and
  `damaged_prores_is_refused_alike_on_one_decoder_thread_and_on_several` in
  `crates/seizurecheck-cli/tests/cli.rs`
* `prores_decodes_on_several_threads_only_when_their_pictures_fit_beside_the_analysis`,
  `the_pictures_of_the_decoder_threads_never_cost_the_parallel_pass`,
  `the_pictures_that_wait_in_memory_leave_room_for_those_of_the_decoder_threads` and
  `a_check_without_the_memory_for_the_pictures_analyses_on_one_decoder_thread` in
  `crates/seizurecheck-cli/src/run.rs`

## Pros and Cons of the Options

### Several threads only when their pictures fit beside the second estimate

The command opens the file, adds the pictures to the estimate and opens it again on one thread when
they do not fit.

* Good, because spare memory buys speed and nothing else changes, as ADR 0572 has it.
* Bad, because a file that does not fit is opened twice.

### Several threads always, with their pictures added to both estimates

Every ProRes file decodes on several threads, and the refusal and the warning count their pictures.

* Good, because a run has one speed.
* Bad, because a ProRes file with just enough memory would be refused for pictures it does not need.

### Several threads always, with nothing added

ProRes joins the list of codecs of ADR 0395, and the memory estimates stay as they are.

* Good, because it is the smallest change.
* Bad, because a run at the limit takes up to 8 bytes per pixel and thread more than the command
  counted, and the system may end it.

### One thread, as before

The analysis keeps waiting for one decoder thread.

* Good, because the memory does not change.
* Bad, because the decoder stays the limit for the usual format of a master.

## More Information

This record narrows
[ADR 0200](0200-the-decoder-runs-on-one-thread.md) and ADR 0395, whose list of codecs it extends, and
ADR 0572, whose parallel pass now also asks for the pictures of a ProRes file. It also narrows ADR 0605,
whose waiting pictures leave room for those of the decoder threads.

The figure of 53 pictures a second is from a program built from f05f5391 with the pinned FFmpeg on an
Intel Core Ultra 9 285, on a clip of 500 pictures made from the film *Dominion* (2018), while other work
ran on the machine. It is a rough figure.

FFmpeg's ProRes decoder (`libavcodec/proresdec.c`) hands over to the next thread before it decodes the
slices of a picture, and copies only the pixel format and the like from one thread to the next.
