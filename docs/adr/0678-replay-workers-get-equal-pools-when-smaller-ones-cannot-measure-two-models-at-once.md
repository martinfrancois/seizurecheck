---
status: accepted
date: 2026-12-27
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Replay workers get equal pools when smaller ones cannot measure two models at once

## Context and Problem Statement

After the first pass, up to three workers read the open stretches of a video again
([ADR 0404](0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md),
[ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)). When one stretch
looked much longer than the others, its worker got half of the threads and the others shared the rest: 12 + 6 + 6 on
24 threads instead of 8 + 8 + 8.

The pattern rules of ITU-R and NHK/JBA use one photometric model, those of Ofcom and ISO another. A check with rule
sets of both groups, such as one with all six, measures the patterns of each frame of an SDR video for both models.
While three workers are active, a worker does that side by side only on 8 threads or more. With 6 threads it measures
one model after the other. The unequal division was made for four workers. There the smaller pools have fewer than 8
threads on 24 threads either way. ADR 0685 later went down to three workers.

On a passage of 580 seconds of a feature film, the same program took about 28 s for the replay in some checks and
about 34 s in others. A log of the replay showed that the division was the difference. The first pass left 55 or 67
frames open in one stretch, and that number tipped the choice.

How should the workers share the threads?

## Decision Drivers

* The time of the whole check on 24 threads.
* The peak memory must not grow.
* No verdict and no byte of a report may change.
* A video should take the same time in every check.

## Considered Options

* Equal pools when only they reach 8 threads
* Unequal pools that always measure both models side by side
* Unequal pools as before

## Decision Outcome

Chosen option: "Equal pools when only they reach 8 threads", because it is faster and needs less memory on the
measured passage, and it takes one condition.

It applies when a worker measures the frames in batches and for both models. The reason is missing in two cases, which
keep the unequal pools and were not measured:

* **One model.** That is a check with rule sets of one group, or a video whose brightness every rule set reads in the
  same way, such as one in sRGB. A frame then has nothing to measure side by side.
* **No batches.** Frames with more than 8 bits per sample or more than 2,100,000 pixels are measured one at a time. The
  limit of 8 threads plays no part there.

This is the division on the command line after the full first pass, for a check to which this applies:

| Threads | Workers | Division when one stretch looks much longer |
| --- | ---: | --- |
| 8 to 17 | 2 | equal, as before |
| 18 to 23 | 3 | unequal, as before: equal pools have fewer than 8 threads too |
| 24 to 30 | 3 | equal, unequal before |
| 31 and more | 3 | unequal, as before: the smaller pools have at least 8 threads |

After the small parallel pass there are always 2 workers with equal pools. A caller of the library can ask for more
workers. Each number of workers then has its own range with equal pools. It starts at 8 threads for each worker and
ends where the smaller pools reach 8 threads: 32 to 35 threads for four workers, 40 to 62 for five.

What happens at the end of the replay stays. Two workers that are left get half of the threads each, and the last one
gets all of them. A long stretch therefore runs on 8 threads instead of 12 only while three workers are busy. One thing
goes away: when the longest stretch had ended and three workers were still busy, one of the others got 12 threads.

### Consequences

* Good, because the replay of the passage takes 5.7 s less time than with unequal pools, 28.0 s instead of 33.7 s.
* Good, because the peak memory of the passage is lower: at most 5,091 MiB instead of 5,659 MiB.
* Good, because the choice no longer flips between two checks of the same video, where this applies.
* Bad, because the check of the passage takes 2.0% more processor time.
* Bad, because a stretch that really is much longer than all others together gets fewer threads at first. A video with
  one such stretch and two short ones may take a little longer.
* Neutral, because the results do not depend on the division. Each stretch has an analyzer of its own, a worker applies
  its frames in order, and the results are stored by frame number.

### Confirmation

* `wave197_weighted_priority_pool_lpt_presence_density_and_motion_skip_match_direct` in
  `crates/seizurecheck-core/src/analysis/replay.rs` states the division at the ends of the ranges in the table and of
  those for four and five workers, and for a check with one model.
* `two_photometric_models_in_a_batch_depend_on_the_rule_sets_and_the_video` in the same file states for which rule sets
  and videos the equal pools apply.
* Two made-up videos with four open stretches, one of them much longer, gave the same JSON and HTML reports with equal
  and with unequal pools on 24 threads.

## Pros and Cons of the Options

### Equal pools when only they reach 8 threads

With two models, three workers get a third of the threads each when the smaller of the unequal pools would have fewer
than 8.

* Good, because every worker measures both models side by side.
* Bad, because the longest stretch gets a third of the threads and not half.

### Unequal pools that always measure both models side by side

The longest stretch keeps its 12 threads, and the pools of 6 split their work as well.

* Good, because the replay took 28.6 s in one check, about as long as with equal pools. In that check each worker also
  had four more threads for its detectors. Without them it was only measured on the whole film, where the replay took
  82.9 s and equal pools took 82.0 s.
* Bad, because it brought nothing beyond equal pools.
* Bad, because two divisions stay, and the choice between them still flips.

### Unequal pools as before

The worker of a stretch that looks much longer than the others gets half of the threads.

* Good, because the longest stretch ends sooner: after 18 s instead of 21 s on the passage.
* Bad, because everything after it ends later: the replay took 33.7 s instead of 28.0 s.

## More Information

Measured on 2026-12-27 on a passage of 580 seconds of a feature film (1080p, 25 frames per second, all six rule sets,
both reports, 24 threads on a Core Ultra 9 285), with a trial build that could force either division. Six rounds,
alternating which division came first. All 12 checks gave the same reports and exit code. Times are means:

| Division | Whole check | Replay | Processor time | Highest peak memory |
| --- | ---: | ---: | ---: | ---: |
| 12 + 6 + 6 | 126.9 s | 33.7 s | 2,152 s | 5,659 MiB |
| 8 + 8 + 8 | 121.6 s | 28.0 s | 2,194 s | 5,091 MiB |

The whole check was faster by 4.2% with a standard error of 0.2%. Without a forced division, 8 of 14 checks of the
passage had chosen the unequal one. The other thread counts in the table were not measured.

On the whole film the difference is much smaller. One run of each in the night to 2026-12-28, with the same trial build,
rule sets and reports. A log confirmed each division, and the reports were the same:

| Division | Replay | Whole check | Peak memory |
| --- | ---: | ---: | ---: |
| 12 + 6 + 6 | 84.2 s | 968.6 s | 5,248 MiB |
| 8 + 8 + 8 | 82.0 s | 962.7 s | 5,152 MiB |
| 12 + 6 + 6, both models always side by side | 82.9 s | 963.9 s | 5,257 MiB |

The limit fixed before these runs was a replay at least 2 s faster. Only equal pools met it, with 2.2 s. That is little
more than the spread: two runs with 8 + 8 + 8 and four other speed changes took 83.7 s and 85.6 s. One run of each
therefore does not prove a gain on the film.

Look at it again when the number of workers changes, when a measurement with one model shows that equal pools help there
too, or when a video turns up whose replay is mostly one stretch.
