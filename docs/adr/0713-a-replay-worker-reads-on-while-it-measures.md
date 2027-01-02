---
status: accepted
date: 2026-12-28
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A replay worker reads on while it measures

## Context and Problem Statement

A replay worker holds two batches. While the detectors take over the older one in frame order, the next is being
measured. Until now a step ended only when both were done.

Since batches have 2 frames instead of 4 ([ADR 0710](0710-the-replay-measures-two-frames-at-a-time.md)), the replay of a
whole film under all six rule sets with 24 threads took 99.2 s, and 11.7 threads were busy. In an earlier trial build with
batches of 4 it was 83.7 s and 17.2 threads. A record of what each thread did showed why. Measuring one frame is a
chain of about 70 ms: the brightness first, then the two photometric models side by side. A batch of 2 is therefore 4
long jobs for the 8 threads of a worker. In 62 to 73% of the steps the detectors were done first, and then the worker
started nothing new until the batch was measured. In the other steps the measuring threads waited for the detectors.

How do the threads get work without more frames in memory?

## Decision Drivers

* A film under all six rule sets takes at most 16 minutes with 24 threads.
* Its peak memory stays below 4.13 GiB (4,229 MiB).
* The reports stay the same byte for byte.

## Considered Options

* A worker reads on while a batch is measured
* The same with 3 or 4 batches at once
* Batches of 1 frame, 3 or 4 at once
* Batches of 4 frames, as before ADR 0710

## Decision Outcome

Chosen option: "A worker reads on while a batch is measured", because it had the shortest replay in the trial, and more
batches at once only took more memory.

A worker hands a batch to its threads and goes on collecting frames. When the next batch is full, the detectors take over
the older one. If that one isn't measured yet, the new batch starts first, so that its jobs fill the idle threads. A
worker still never has more than two batches. The detectors still see the frames in order, and what is measured
ahead doesn't depend on them, so the results are the same.

Two batches are for three workers. When one of them has no stretch left, the others take over its batches and its
threads: two workers hold three batches each, and the last one up to six, but only as many as its threads can measure at
once and one more. So the replay never holds more than six batches. This was added on 2027-01-02, because the last
stretch kept only 4 of 24 threads busy with measuring.

At the end of a stretch, at the frame that decides whether a trial holds, and on pools of fewer than 4 threads, the
worker takes over everything before it goes on, as before. With a single thread everything still runs on that one.

### Consequences

* Good, because the replay of the film took 85.7 s instead of 99.2 s.
* Good, because the peak of the film still came from the first pass, 4,052 MiB in this run. The replay reached 3,894 MiB
  instead of 3,851 MiB.
* Bad, because on the passage of a film the peak of the replay rose by 316 MiB (9%). The three workers have their most
  frames in work at the same time more often.
* Neutral, because a batch can still be measured on a worker's old pool when that worker moves to a larger one. For the
  rest of that batch a few more threads run than planned. This happens only when another worker ends or gives up a larger
  pool.
* Neutral, because the first four seconds of the replay stay as slow as they were. The workers look for places to
  start then and mostly wait for the decoders.

### Confirmation

`a_replay_worker_reads_on_while_it_measures_and_holds_no_more_than_its_batches` in the tests of `analysis/replay.rs`
counts the frames a worker holds when it asks for the next one, and compares the results with an analysis in one pass.
It fails when the worker waits for its batch, and when it holds more than its batches and one frame.
`the_replay_never_holds_more_batches_than_three_workers_do` checks the number of batches for each number of workers.

## Pros and Cons of the Options

### A worker reads on while a batch is measured

A worker holds two batches at most. Measuring the newer one no longer holds up the next frames.

* Good, because the replay of the passage is 15% shorter.
* Bad, because its peak rises by 9%.

### The same with 3 or 4 batches at once

A worker holds more measured batches ahead of the detectors.

* Bad, because the replay of the passage took 30.8 s with both, not less than with 2 (29.8 s), and with 4 its peak rose
  by another 476 MiB. The detectors take over the frames in order, and more batches don't make that faster.

### Batches of 1 frame, 3 or 4 at once

A worker starts to measure every frame as soon as it arrives.

* Good, because the peak of the replay of the passage is lower than with the chosen option, by 193 MiB with 3 and by
  127 MiB with 4.
* Bad, because the replay took 2.1 s longer with 3 and 0.8 s longer with 4. The second difference may be
  scatter, but the film gains nothing from the memory, because its peak comes from the first pass.

### Batches of 4 frames, as before ADR 0710

A worker holds up to 8 frames and waits for both halves of a step.

* Good, because the film's replay took about as long, 83.7 s in an earlier trial build.
* Bad, because up to 24 frames are in work, and the peak of the passage was 630 MiB higher than with batches of 2.

## More Information

Measured on 2026-12-28 with trial builds (musl, mimalloc 3.7.2) that hold the other changes planned for 1.0.0, among
them one shared pool of at most 6 free map buffers for all three workers: 24 threads, all six rule sets, both
reports, `--memory 32GB`, almost nothing else running, one check each. All checks of a video wrote the same two reports. The
trial took the number of batches from the environment. The peaks of the replay were read about five times a second on the
passage and once a second on the film, so they can be a little too low.

The passage is the 580-second one of *Dominion* in
[Performance](../performance.md#workers-and-batches-of-the-replay):

| Batch | Batches at once | Replay | Threads busy | Peak of the replay | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2 | 2, waiting for both | 35.1 s | 11.5 | 3,583 MiB | 3,632 MiB |
| **2** | **2, reading on** | 29.8 s | 15.1 | 3,899 MiB | 3,967 MiB |
| 2 | 3 | 30.8 s | 14.6 | 3,923 MiB | 4,013 MiB |
| 2 | 4 | 30.8 s | 14.6 | 4,375 MiB | 4,463 MiB |
| 1 | 3 | 31.9 s | 13.1 | 3,706 MiB | 3,785 MiB |
| 1 | 4 | 30.6 s | 14.4 | 3,772 MiB | 3,860 MiB |

The whole film:

| Batch | Batches at once | Replay | Peak of the replay | Peak RSS | Whole check |
| --- | ---: | ---: | ---: | ---: | ---: |
| 2 | 2, waiting for both | 99.2 s | 3,851 MiB | 4,007 MiB | 965.0 s |
| **2** | **2, reading on** | 85.7 s | 3,894 MiB | 4,052 MiB | 960.4 s |

The whole check with the chosen option was still 0.4 s over the limit of 16 minutes. Its first pass was about 9 s slower than
in the other check. The change doesn't touch the first pass, so the whole checks don't show the full gain.
With the later changes, version 1.0.0 is [within the limit](../performance.md#full-dominion-at-version-100).

More batches for the workers that are left, measured on 2027-01-02 with a cut of three minutes whose last stretch runs
alone for 18 s, 24 threads on 16 processors, one check each: 69.8 to 68.1 s, 806.8 to 800.3 s of processor time, a peak
of 3,486 to 3,493 MiB, and the same two reports.

Look at it again when the size of a batch or the number of workers changes.
