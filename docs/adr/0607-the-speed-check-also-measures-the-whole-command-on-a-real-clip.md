---
status: accepted
date: 2026-12-27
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
([issue 1015](https://github.com/martinfrancois/seizurecheck/issues/1015)). And no count of work showed
it: over 224 pictures of the film the counted instructions fell from 70.0 to 66.9 billion, while the
processor time of the busiest thread rose from 7.6 to 10.2 seconds. The other threads wait for that
one. Over the whole film all threads together took 14% to 16% more processor time, which had no limit.

How does a change that costs a film time fail a check before it is merged?

## Decision Drivers

* The check must fail on 0.7.0 against the baseline.
* It must not fail at random on hosted runners, whose speed changes from run to run.
* It covers what a user runs: the program of the release archive, with the decoder, both reports and
  the archive's memory allocator.
* The pinned baseline and the limits of ADR 0405 don't move.
* It needs no file that only martinfrancois has.

## Considered Options

* The time and processor time of the whole command on a public film, with the busiest threads apart
* More drawn pictures in `film_speed`
* Counted instructions under Valgrind
* A full film on a machine of our own

## Decision Outcome

Chosen option: "The time and processor time of the whole command on a public film, with the busiest
threads apart", because it is the only one that shows this loss on a hosted runner.

`cargo xtask benchmark --suite command` builds the release archive's musl program in the checkout
of each side, with that side's own `cargo xtask dist`. It checks
`tears-of-steel-robots-bridge-1080p.mov` from the [footage list](../reference-set/real-footage.md),
eight seconds of a 1080p film at 24 pictures a second, with both reports, under all six rule sets and
under Ofcom alone. The order of the runs and
the three blocks are those of ADR 0405.

In the clip fine detail moves for eight seconds. Under Ofcom, 167 of its 192 pictures get the warning
for a large flash within the area limit, and those are the pictures that end a group. A calm scene of
the same film, two people talking on a bridge, showed the loss of 0.7.0 as 110.8% of the processor
time at most, too close to a limit.

The clip is a file of its own and passes under all six rule sets, for two reasons. With `--from` or
`--to` the command takes another path than for a whole file, one that this loss doesn't touch. And for
the first three failures of each rule set the HTML report counts frames once more
([ADR 0511](0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md)). That is little
for a film, but in nine seconds with rifle fire it was a third of the processor time. The comparison
ends with an error when a program finds a failure in the clip.

Each cost has a limit against the baseline:

| Cost | Limit | What it shows |
| --- | ---: | --- |
| Time | at most 115% | Everything, but also other work on the runner |
| Processor time of all threads | at most 105% | Added work in any thread |
| Under Ofcom, processor time of the busiest thread | at most 110% | Work that the other threads wait for |
| Under all six rule sets, processor time of the three busiest threads together | at most 110% | The same |

A cost over its limit after three blocks is confirmed with six more, where ADR 0405 takes two. The
table also shows the busiest thread under all six rule sets with its name, without a limit.

#### Why the three busiest threads under all six rule sets

At first the busiest thread had the limit under all six rule sets too. On 2026-12-27 ten runs in a row
of the code meant for 1.0.0 passed, and then
[a run on an AMD EPYC 9V45 failed](https://github.com/martinfrancois/seizurecheck/actions/runs/52151193686)
with 112.5%. Hosted runners come with several kinds of processor. Eight runs of 15 blocks
([five on any runner](https://github.com/martinfrancois/seizurecheck/actions/runs/52153549022),
[three on the 9V45](https://github.com/martinfrancois/seizurecheck/actions/runs/52157593817)) showed why:

| Under all six rule sets, median of the blocks | 9V45, three runs | Four other kinds, five runs |
| --- | ---: | ---: |
| Busiest thread | 109% to 112% | 101% to 105% |
| Three busiest threads together | 106% to 108% | 102% to 106% |

More blocks can't help on the 9V45, because its level lies at the limit. With the fault of 0.7.0
the three busiest threads together took 140% to 144%, so they show it just as clearly.

The number three was chosen from these runs, after the first form had failed. At the same time the
confirmation went from two more blocks, as in ADR 0405, to six. The limits stayed. So the proof had
to come from other runs, and the rule for them was set before they started: at least twelve runs of
the unchanged code pass, three of them on the 9V45, and at least four with the fault of 0.7.0 fail,
one of them on the 9V45. The fault is one line, by which a group of pictures ends again at a
warning.

[Thirteen runs of the unchanged code](https://github.com/martinfrancois/seizurecheck/actions/runs/52162190347)
passed, four of them on the 9V45. All [six runs with the
fault](https://github.com/martinfrancois/seizurecheck/actions/runs/52162193457) failed, two of them on the 9V45.
Each run is a job of these two workflow runs. The other jobs there ended after seconds: they only looked for a
9V45. The code was [state 9](../performance.md#states-of-the-code-between-070-and-100) with this check, and a
workflow that starts several jobs. Since then the comparison only got an error for a kernel that gives no
processor times, and an earlier refusal of other systems than Linux. Each cell gives the lowest and the highest
result:

| Rule sets and cost | Limit | Unchanged | With the fault |
| --- | ---: | ---: | ---: |
| All six, time | 115% | 96.7% to 102.5% | 127.4% to 134.6% |
| All six, processor time | 105% | 98.5% to 102.2% | 121.3% to 127.9% |
| All six, three busiest threads | 110% | 99.5% to 109.3% | 141.9% to 152.3% |
| All six, busiest thread | none | 100.8% to 113.0% | 178.5% to 199.5% |
| Ofcom, time | 115% | 83.7% to 90.4% | 102.2% to 118.5% |
| Ofcom, processor time | 105% | 83.5% to 89.3% | 99.0% to 115.9% |
| Ofcom, busiest thread | 110% | 79.6% to 91.4% | 151.2% to 230.1% |

The three busiest threads are the tightest value. On the 9V45 they took 106.3% to 109.3%, and one run on
another processor lay over the limit after three blocks and at 104.2% after nine. So a failure by chance
stays possible. Drawing three and then six blocks at random from each of the eight runs of 15 blocks,
20,000 times each, put the three busiest threads over the limit in fewer than 1 of 1,000 draws.

The check of ADR 0405 passes [the code with the fault](https://github.com/martinfrancois/seizurecheck/actions/runs/52145479528)
(95.9% under all six rule sets, 92.9% under Ofcom) and
[0.7.0](https://github.com/martinfrancois/seizurecheck/actions/runs/52145485387) (99.0% and 95.3%).

**What the check no longer catches:** under all six rule sets, a busiest thread that takes up to 29%
longer than in these thirteen runs, while the time and the processor time stay within their limits. That is
the room they left it. It depends on the processor: on the 9V45 it was 2% to 10%. The row without a
limit still shows such a loss to whoever reads the table. Under Ofcom the busiest thread had room for
20% to 38%.

Under all six rule sets the busiest thread could get its limit back, now that the archive's program gives
freed memory back to the system less often. It allocates with mimalloc 3.7.3
([ADR 0661](0661-the-musl-programs-allocate-with-mimalloc.md)). The runs above still had musl's allocator. In
their unchanged code one of the worker threads spent 80 to 90 ms more on giving memory back than in the
baseline on the 9V45. [A trial with mimalloc
3.7.2](https://github.com/martinfrancois/seizurecheck/actions/runs/52166522925) in place of musl's
allocator, set to give blocks of up to 4 GiB back only after a delay, took that away. Each value is the
median of three blocks:

| Busiest thread under all six rule sets, same runner | musl's allocator | mimalloc |
| --- | ---: | ---: |
| 9V45 | 109.3% | 107.2% |
| 9V45 | 107.2% | 100.0% |
| 9V45 | 108.9% | 101.9% |
| Intel Xeon Platinum 8573C | 104.2% | 99.9% |

One of the four still lies close to the limit. So the busiest thread has no limit there until runs with today's
program prove that it can keep one.

The kernel counts processor time per thread in `/proc`. The comparison reads it every 5 ms, so it
runs on Linux alone. Each run gets `--threads 24` and 20 GB on every machine, because the command
picks its queues, workers and groups by these two. With fewer it takes another path than for a film.

`.github/workflows/command-speed.yml` runs the comparison for pull requests and pushes to `main` that
change the program, its build or this comparison, every night, and by hand. It has a job of its own
beside `benchmark.yml`.

A hosted runner has four processors. It can't show that 24 threads keep fewer processors busy than
before. [Releasing](../releasing.md#cut-a-release) therefore has a step that checks a whole film on a
machine with 24 threads. All six rule sets have to end within 16 minutes there and Ofcom within 15, the
limits of
[ADR 0693](0693-a-two-hour-film-takes-less-than-16-minutes-with-all-six-rule-sets.md).

The limits count from the baseline and not from the change before. Under Ofcom the unchanged code
takes 83% to 89% of the baseline's processor time. A loss spread evenly over all threads therefore
shows only from about 18% to 26% on.

### Consequences

* Good, because a loss in the decoder, the queues, the reports or the allocator now fails a check too.
* Good, because the busiest threads show a loss that the processor time of all threads can hide, as
  under Ofcom on some processors.
* Bad, because the job takes 14 to 21 minutes when it passes and up to 26 when it fails. The clip's runs
  are two minutes of that, and the rest builds the container and both release programs. It runs beside
  `benchmark.yml`, which takes 17 to 26.
* Bad, because the value of the threads differs by the kind of processor, and nobody can choose the one
  of a hosted runner.
* Bad, because a gain made earlier can hide a new loss that all threads share.
* Bad, because only Linux is measured.
* Bad, because one clip stands for all films. A loss that only other footage has, such as footage in
  ProRes or at 30 pictures a second, still needs a measurement by hand.

### Confirmation

`the_whole_command_is_measured_for_every_change_that_can_cost_a_film_time` in `xtask/src/main.rs`, the
tests in `xtask/src/command_speed.rs`, and the hosted runs of 2026-12-27 named above.
[0.7.0 failed](https://github.com/martinfrancois/seizurecheck/actions/runs/52141698203) the first form
of the check, with 143.2% of the time and 138.4% of the processor time under all six rule sets. These
two limits haven't changed.

## Pros and Cons of the Options

### The time and processor time of the whole command on a public film, with the busiest threads apart

Both release programs check the same public clip in turn, and the three costs of each run are compared.

* Good, because the clip has movement and small flashes as a film has them.
* Good, because anybody with Linux can repeat it.
* Bad, because the clip is a download, though one of 7 MB.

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
