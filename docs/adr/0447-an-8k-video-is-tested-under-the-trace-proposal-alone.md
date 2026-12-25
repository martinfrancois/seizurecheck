---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on [issue 586, 8K video from file to verdict](https://github.com/martinfrancois/seizurecheck/issues/586)"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An 8K video is tested under the Trace proposal alone

## Context and Problem Statement

[Issue 586](https://github.com/martinfrancois/seizurecheck/issues/586) asked for a video of
7680 by 4320 pixels to be read and analysed from the file to the verdict, or refused with the
message of
[ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md), and
for its memory and time to be stated. No test went above 4096 by 2160.

A frame of 7680 by 4320 has 33,177,600 pixels. The command's estimates for typical video at
30 frames per second are about 2.0 GB under the Trace proposal, 5.2 GB under WCAG 2.3.1, 9.8 to
12.0 GB under each of the four broadcast rule sets, and 31.7 GB under all six. The tests run on
hosted runners, of which the macOS runner has the least memory: 7 GB, of which 6.1 to 6.2 GB
were available when
[ADR 0380](0380-the-macos-footage-check-sets-the-memory-budget-for-two-4k-files.md) measured it.
Which test keeps 8K working, and what is measured once instead?

## Decision Drivers

* A test in CI must fit the smallest hosted runner, with the test program's own pictures beside
  the analysis.
* The test must show that 8K gets the right verdict, not only that it runs.
* No large video enters the repository
  ([ADR 0109](0109-command-tests-write-animated-png-inputs.md)).

## Considered Options

* Test under the Trace proposal alone, against the same pictures at 3840 by 2160
* Test under WCAG 2.3.1 alone
* Test under all six rule sets, or each in turn
* Measure 8K once and add no test

## Decision Outcome

Chosen option: "Test under the Trace proposal alone, against the same pictures at 3840 by 2160",
because it is the only rule set whose analysis of an 8K video fits beside the rest of a hosted
runner's work, and the comparison with the smaller pictures checks the verdict without a list of
expected failures.

`crates/seizurecheck-cli/tests/eight_k.rs` writes an animated PNG of 10 frames at 30 frames per
second: a square that turns white and black, a square that turns saturated red and black, and
still upright stripes. It writes the same pictures at 3840 by 2160, each pixel of which is 2 by 2
pixels of the larger one. Under the Trace proposal both fail with the same failures, once each
count of pixels is divided by 4 and each length in pixels by 2. First the same test checks that
all six rule sets are refused before the analysis with `--memory-mb 8000`, with the figure of
31.7 GB. The file is a test program of its own with this one test, so no other analysis runs
beside it, and the command takes a thread per processor.

The release build's analysis of that animated PNG peaked at 4,316 MiB, 4.5 GB, on four threads
and at 5,633 MiB, 5.9 GB, on one. That is why the test does not hold the command to one thread,
as the other tests of the command do. Since
[ADR 0573](0573-the-frames-decoded-ahead-are-limited-in-bytes.md) the same pictures in an animated PNG
written by FFmpeg peak at 4,312 and 4,498 MiB. The test program has written its pictures and dropped
them before the analysis starts.

HEVC at level 6 in MP4, lossy and lossless, was measured once under the Trace proposal and WCAG
2.3.1, whose estimates for video that flashes over the whole frame are below 8 GB. The figures
and the commands are in `docs/performance.md`, "7680 by 4320 pixels". The four broadcast rule sets
and all six were not run at 8K: their estimates are 9.8 GB and more, above what the shared machine
could give one run.

### Consequences

* Good, because a change that breaks 8K, such as a count that overflows at four times the pixels
  of 4K, fails a test in CI on every platform.
* Good, because the comparison with 3840 by 2160 checks every field of every failure.
* Bad, because the broadcast rule sets and WCAG run at 8K in no test. Their stages are the same
  code at every picture size, and the decoder and the frame conversion are those the Trace proposal
  runs.
* Bad, because the test takes about a minute on 12 processors, most of it for the 8K analysis of
  the loop, 160 frames over 5⅓ seconds.

### Confirmation

`a_video_of_7680_by_4320_pixels_gets_the_verdict_of_the_same_pictures_at_3840_by_2160` and
`a_video_of_7680_by_4320_pixels_under_all_six_rule_sets_is_refused_before_the_analysis` in
`crates/seizurecheck-cli/tests/eight_k.rs`.

## Pros and Cons of the Options

### Test under the Trace proposal alone, against the same pictures at 3840 by 2160

The test analyses an 8K animated PNG and the same pictures at half the size under the Trace
proposal and compares the failures.

* Good, because its estimate is the smallest of the six, and its peak of 4.5 GB on several
  threads fits the 6.1 GB a macOS runner had available.
* Good, because the expected result comes from the smaller pictures, which the other tests cover
  under every rule set.
* Bad, because the pattern rules of the broadcast rule sets are not run at 8K.

### Test under WCAG 2.3.1 alone

The test would analyse the same files under WCAG 2.3.1.

* Good, because WCAG is the rule set most users of the web check.
* Bad, because its analysis of the HEVC clip peaked at 5.4 GB, too close to the 6.1 GB a macOS
  runner had available
  ([ADR 0380](0380-the-macos-footage-check-sets-the-memory-budget-for-two-4k-files.md)).

### Test under all six rule sets, or each in turn

The test would analyse the 8K file under every rule set.

* Good, because every stage would run at 8K.
* Bad, because the estimates are 9.8 to 31.7 GB, more than any hosted runner has.

### Measure 8K once and add no test

The figures would be measured and written down, with no test in CI.

* Good, because CI would take no time and no memory for it.
* Bad, because a later change could break 8K and nothing would show it.

## More Information

[Issue 518](https://github.com/martinfrancois/seizurecheck/issues/518) found wrong pattern results
at 7680 by 4320 through the analysis library. The Trace proposal and WCAG have no pattern rule, so
neither the test nor the measurements reach it.

Look at this record again if the hosted runners gain memory, or if the estimate of a broadcast
rule set at 8K falls below that of WCAG today.
