---
status: accepted
date: 2026-12-25
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The speed check also measures the whole command on a real clip

## Context and Problem Statement

[ADR 0405](0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md) compares the analysis
of 240 drawn pictures with a pinned baseline. That check passed on every change up to 0.7.0. Yet
0.7.0 takes far longer than the baseline for the film the baseline was pinned for
([issue 1010](https://github.com/martinfrancois/seizurecheck/issues/1010)).

Two things hid the loss. The drawn pictures never put a flash on a small part of a picture, which
is what ends the groups in which the pictures of a film are analysed
([issue 1015](https://github.com/martinfrancois/seizurecheck/issues/1015)). And the work of all threads
together hardly grew: over 224 pictures of the film the counted instructions fell from 70.0 to
66.9 billion, while the processor time of the busiest thread rose from 7.6 to 10.2 seconds. The
other threads wait for that one.

How does a change that costs a film time fail a check before it is merged?

## Decision Drivers

* The check must fail on 0.7.0 against the baseline.
* It must not fail at random on hosted runners, whose speed changes from run to run.
* It covers what a user runs: the program of the release archive, with the decoder, both reports and
  the archive's memory allocator.
* The pinned baseline and the limits of ADR 0405 don't move.
* It needs no file that only martinfrancois has.

## Considered Options

* The time and processor time of the whole command on a public film, with the busiest thread apart
* More drawn pictures in `film_speed`
* Counted instructions under Valgrind
* A full film on a machine of our own

## Decision Outcome

Chosen option: "The time and processor time of the whole command on a public film, with the busiest
thread apart", because it is the only one that shows this loss on a hosted runner.

`cargo xtask benchmark --suite command` builds the release archive's musl program in the checkout
of each side, with that side's own `cargo xtask dist`. It checks `tears-of-steel-bridge-daylight.mov`
from the [footage list](../reference-set/real-footage.md), eight seconds of a film at 24 pictures a
second, with both reports, under all six rule sets and under Ofcom alone. The order of the runs, the
blocks and the confirmation are those of ADR 0405.

The clip is a file of its own and passes under all six rule sets, for two reasons. With `--from` or
`--to` the command takes another path than for a whole file, one that this loss doesn't touch. And for
the first three failures of each rule set the HTML report counts frames once more
([ADR 0511](0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md)). That is little
for a film, but in nine seconds with rifle fire it was a third of the processor time. The comparison
ends with an error when a program finds a failure in the clip.

Three costs have a limit, each against the baseline:

| Cost | Limit | What it shows |
| --- | ---: | --- |
| Time | @TIME@ | Everything, but also other work on the runner |
| Processor time of all threads | @CPU@ | Added work in any thread |
| Processor time of the busiest thread | @BUSY@ | Work that the other threads wait for |

@SPREAD@

The kernel counts processor time per thread in `/proc`. The comparison reads it every 5 ms, so it
runs on Linux alone. Each run gets `--threads 24` and 20 GB on every machine, because the command
picks its queues, workers and groups by these two. With fewer it takes another path than for a film.

`.github/workflows/command-speed.yml` runs the comparison for pull requests and pushes to `main`
that change the program, and by hand. It has a job of its own beside `benchmark.yml`.

A hosted runner has four processors. It can't show that 24 threads keep fewer processors busy than
before. [Releasing](../releasing.md#cut-a-release) therefore has a step that checks a whole film on a
machine with 24 threads.

### Consequences

* Good, because a loss in the decoder, the queues, the reports or the allocator now fails a check too.
* Good, because the busiest thread shows a loss that the work of all threads together hides.
* Bad, because two release programs are built for each comparison, so a run takes much longer than
  the check of ADR 0405.
* Bad, because only Linux is measured.
* Bad, because one clip stands for all films. A loss that only other footage has, such as footage in
  ProRes or at 30 pictures a second, still needs a measurement by hand.

### Confirmation

`the_whole_command_is_measured_for_every_change_that_can_cost_a_film_time` in `xtask/src/main.rs`, the
tests in `xtask/src/command_speed.rs`, and two hosted runs: one that fails on the code of 0.7.0 and
one that passes with the repair of [issue 1015](https://github.com/martinfrancois/seizurecheck/issues/1015).

## Pros and Cons of the Options

### The time and processor time of the whole command on a public film, with the busiest thread apart

Both release programs check the same public clip in turn, and the three costs of each run are compared.

* Good, because the clip has movement and small flashes as a film has them.
* Good, because anybody with Linux can repeat it.
* Bad, because the clip is a download, though one of 4 MB.

### More drawn pictures in `film_speed`

The drawn pictures of ADR 0405's check get a small flash as well.

* Good, because it needs no download and no second program.
* Bad, because somebody has to know what costs a film time before drawing it. This loss was unknown.
* Bad, because the decoder, the reports and the allocator stay outside.

### Counted instructions under Valgrind

Callgrind counts the instructions of both programs on a clip.

* Good, because the counts hardly change between runs.
* Bad, because Valgrind runs one thread at a time and sees no waiting. The counts of this loss fell.

### A full film on a machine of our own

Both programs check the film the baseline was pinned for, on a quiet machine with 24 threads.

* Good, because it is the figure that counts.
* Bad, because a run takes a quarter of an hour on a quiet machine with 24 threads, which no pull
  request can have. It stays the step before a release.

## More Information

This record narrows ADR 0405: its Layer 2 no longer leaves out the decoder, the command and the
reports.
