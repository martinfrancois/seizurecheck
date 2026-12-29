---
status: accepted
date: 2026-12-26
decision-makers: ["implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A check runs the command on more threads than the runner has

## Context and Problem Statement

From 8 threads on, the command reads patterns in another way than with fewer, where its memory estimate
leaves room. It keeps the latest frames in memory, takes the detailed pattern reading from them as long
as they are there, and may start a detailed reading late. The hosted runners have three or four
processors, and no check stated more threads than that. So a fault that gave wrong verdicts from version
0.3.0 to 0.7.0 passed every release check
([issue 1028](https://github.com/martinfrancois/seizurecheck/issues/1028)).

More threads alone don't show such a fault. The public footage ran on 12 threads with that fault, and
every report was right. And the command chooses this way only where its memory estimate leaves room,
without a word. Which check would have found the fault, and how does it notice that it no longer reaches
this way of reading?

## Decision Drivers

* The check fails with the code of version 0.7.0.
* It fails when the command doesn't read from memory. It must not turn into a check of something else.
* It runs the command, as the choice of threads and memory is made there and not in the library.
* The thread count changes no report, so no report may say which way was taken.
* Under five minutes more on each platform.

## Considered Options

* A drawn clip in the tests of the command
* The same, and a few files of the footage check of a release on 12 threads
* The whole footage check on 12 threads
* Larger runners
* Only the random clips of the library's tests

## Decision Outcome

Chosen option: "A drawn clip in the tests of the command", because it finds the fault in seconds in
every pull request, and because the public footage hardly reaches this way of reading.

* **The drawn clip.** Its stripes move, rest for 420 frames and move again, after an earlier pattern
  that waits for its detailed reading. In one form they move back, and every rule set with a pattern
  rule fails it. In the other they move on, and those rule sets pass it. The test runs the command on 1
  thread and on 12, under each of the four rule sets with a pattern rule alone and under all six, and
  compares the reports. With the code of version 0.7.0 one form passes on 12 threads and the other
  fails.
* **A second clip, in colour.** That clip is grey, and under all six rule sets a video in colour takes
  another way: it is analysed in batches, and a thread beside them reads short patterns from memory while
  the video is still being decoded. So a clip in colour with three short patterns runs under all six too.
  It does not show the fault of issue 1028. The count doesn't say whether that thread read the frames,
  because a last reading at the end of the video takes what the thread left. Two tests of the library
  hold that the thread reads.
* **What it asks for.** The hidden option `--count-frames-read-from-memory` writes to standard error
  how many frames the detailed reading took from memory, a frame it read twice counted twice. The
  test fails when that is none on 12 threads.
* **12 threads.** In the full parallel pass the command can keep the latest frames from 8 threads on. With all
  six rule sets it does so on 12 from the memory at which that pass starts. The small parallel pass of
  [ADR 0651](0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md) keeps none. The
  number is fixed, so every machine checks the same way.
* **Stated memory.** The test states `--memory`, because what a runner has free would otherwise decide which
  way the command takes.

### Consequences

* Good, because every pull request reaches this way of reading, on Linux from the first draft on, and on
  macOS and Windows before the merge.
* Good, because a changed estimate or another number of threads makes the test fail and not pass
  without a word.
* Bad, because the threads share three or four processors. An order of threads that only a machine with
  12 processors gives stays unlikely here.
* Bad, because the command has one more option that its help doesn't show. It is no promise to users
  and can change in any release.
* Bad, because no check has real video that goes this way. Of the 37 public files up to 1080p one does,
  an animation.

### Confirmation

Three tests in `crates/seizurecheck-cli/tests/cli.rs` are the check:

* `stripes_that_move_back_after_a_rest_get_the_same_report_on_twelve_threads` and
  `stripes_that_move_on_after_a_rest_get_the_same_report_on_twelve_threads`. Without the repair of issue
  1028, 12 threads give the opposite exit code of one thread on both clips, under each of the four rule
  sets alone. Under all six the exit code is the same and the report differs
  ([run 51905257941](https://github.com/martinfrancois/seizurecheck/actions/runs/51905257941)).
* `short_patterns_in_colour_get_the_same_report_on_twelve_threads`. In each of 16 runs, four of them on a
  machine kept busy, the count was 144 and the thread beside the analysis read frames
  ([run 51908184148](https://github.com/martinfrancois/seizurecheck/actions/runs/51908184148)).

In that run the three tests passed on Linux and Windows, in 55 and 102 seconds with one after the other. On
macOS they have not run yet. `async_window_replay_matches_exact_on_closed_and_open_stretches` in
`crates/seizurecheck-core/src/analysis/batch.rs` and the test after it hold that this thread reads.

The public footage has 39 files, 37 of them up to 1080p. On 12 threads one of those 37 reads frames from
memory: `jwst-structure.gif`, an animation of 40 frames, analysed as 60 because it loops. That holds under each of the four rule sets
alone and under all six (runs [51904549594](https://github.com/martinfrancois/seizurecheck/actions/runs/51904549594),
[51900091679](https://github.com/martinfrancois/seizurecheck/actions/runs/51900091679) for ITU-R BT.1702-3, and
[51910724367](https://github.com/martinfrancois/seizurecheck/actions/runs/51910724367) for the PNG, WebP, AVIF and
MPEG files). The reports on that animation are the same as on one thread. For the two files in
4K the frames were not counted.

## Pros and Cons of the Options

### A drawn clip in the tests of the command

The test of the command described above, on every platform in every pull request.

* Good, because the clip is made for the case that no public footage has.
* Bad, because a drawn clip covers the cases somebody thought of. The random clips of the library's
  tests look for others.

### The same, and a few files of the footage check of a release on 12 threads

The test above, and a step before a release that compares real files on 1 and on 12 threads.

* Good, because real reports would be compared.
* Bad, because the only file up to 1080p that reads from memory is an animation of 40 frames, which the
  footage check compares on fewer threads already. A step for it would look like a check of real video and be
  none.

### The whole footage check on 12 threads

Every file of the footage check runs on 12 threads instead of one or four.

* Good, because every pinned report would be compared.
* Bad, because the fault of issue 1028 changed none of them.
* Bad, because the estimate for all six rule sets at 1080p is about 17 GB on 12 threads, more than a
  runner has, and files could no longer run side by side.

### Larger runners

The checks move to paid hosted runners with 8 processors or more.

* Good, because threads would run at the same time.
* Bad, because they cost money, and the footage still wouldn't show the fault.

### Only the random clips of the library's tests

They run the library on 8 threads, with the latest frames kept
(`crates/seizurecheck-core/tests/agreement/ways.rs`).

* Good, because they exist and find new cases.
* Bad, because they build the analysis themselves. A wrong choice in the command stays unseen.

## More Information

[ADR 0497](0497-the-release-check-sees-the-shared-pattern-scan-run.md) decided the same question for
the shared pattern scan and gives the reasons for a hidden option. Look at this again when the command
chooses its threads or its memory in another way.

This check did not find
[issue 1214](https://github.com/martinfrancois/seizurecheck/issues/1214), a wrong pass from version
0.3.0 to 0.7.1 that came up only when the bounds of one frame arrived late. Its clips compare numbers of threads,
and that fault needs a certain order of threads, which even the same number gives in few runs. So
`late_pattern_bounds_give_the_result_of_the_detailed_measurement` in
`crates/seizurecheck-core/src/analysis/parallel.rs` holds the bounds back by every number of frames up to 79,
and gives the wrong pass in every run without the repair.
