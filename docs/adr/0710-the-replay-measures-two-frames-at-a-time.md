---
status: accepted
date: 2026-12-28
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The replay measures two frames at a time

Narrowed by [ADR 0713](0713-a-replay-worker-reads-on-while-it-measures.md): a worker reads on while its threads measure a
batch, so the two halves of a step no longer wait for each other.

## Context and Problem Statement

After the full parallel pass, up to three workers read the open stretches of a video again. Each measures its frames
in batches of 4 ([ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)). A
worker holds two batches at once: while the detectors take over one, the next is already being measured. With three
workers that is up to 24 frames in work.

The replay sets the peak memory of a whole film under all six rule sets, about 5 GiB. A recording of every allocation
by place showed what is live at the highest moment of the replay, on two made-up videos of 1080p with four open
stretches. The largest group belongs to the frames in work:

| Live memory | Still background | Moving test picture |
| --- | ---: | ---: |
| Brightness for the two photometric models | 380 MiB | 396 MiB |
| Pattern maps | 364 MiB | 206 MiB |
| Direction planes measured from the frames | 190 MiB | 253 MiB |
| Grey codes | 89 MiB | 111 MiB |
| All live memory | 2,167 MiB | 2,557 MiB |

How many frames should a batch have?

## Decision Drivers

* The peak memory of a film falls.
* The reports stay the same byte for byte.
* The replay takes about as long as before.

## Considered Options

* Batches of 2 frames
* Batches of 3 frames
* Batches of 4 frames, as before
* Fewer decoded frames waiting for a worker

## Decision Outcome

Chosen option: "Batches of 2 frames", because it is the only one that lowered the peak clearly on both
made-up videos, and it did so on a passage of a film too.

`REPLAY_BATCH_FRAMES` in `crates/seizurecheck-core/src/analysis/replay.rs` is 2. It holds for every number of threads
and workers. Videos whose frames are measured one at a time, those with more than 8 bits per sample or more than
2,100,000 pixels, are not affected. The conditions for equal pools
([ADR 0678](0678-replay-workers-get-equal-pools-when-smaller-ones-cannot-measure-two-models-at-once.md)) don't depend
on the size of a batch and stay. The replay from memory during the first pass has its own size of 2 to 4 frames, which
stays too.

### Consequences

* Good, because the peak of the replay fell by 597 MiB (13%) on a passage of a film, and by 235 MiB (11%) and 378 MiB
  (23%) on the two made-up videos. In the trial build on the passage the replay then needed about as much as the first
  pass, so less memory in the replay alone would hardly have lowered the peak of that check further.
* Bad, because the replay took 1 to 2 s longer on the made-up videos, 3 to 5%. A batch of 2 gives the threads
  of a worker fewer frames to share, and the two halves of a step wait for each other twice as often.
* Bad, because the replay of a whole film takes longer on 24 processors: 99.2 s against 83.7 s, in trial builds
  that also differ in other changes. ADR 0713 takes most of this back. The checks below don't show it: 24 threads on 4 processors
  hardly do when a batch has less to share, and the passage ran beside other programs that kept the processors busy.
* Neutral, because with 20 threads the passage took no longer than with batches of 4, once a worker reads on as in ADR
  0713. 18, 19 and 21 to 23 threads were not measured. Workers with fewer than 8 threads measure the two photometric models
  one after the other while all three are busy. Those are all three with equal pools, and the two smaller ones when one
  stretch looks much longer. A batch then has 2 jobs at once for them, not 4.
* Neutral, because after the small parallel pass the replay uses the same batches, and it wasn't measured there.

### Confirmation

`a_replay_worker_reads_on_while_it_measures_and_holds_no_more_than_its_batches` in the tests of `analysis/replay.rs`
counts the frames that a worker holds when it asks for the next one, and compares the results with an analysis in one
pass. It fails with batches of 3 or 4.

## Pros and Cons of the Options

### Batches of 2 frames

A worker measures as soon as it has two frames and holds up to 4.

* Good, because the peak falls most.
* Bad, because the replay takes a little longer.

### Batches of 3 frames

A worker holds up to 6 frames.

* Bad, because the peak stayed within 36 MiB of that of batches of 4 on both videos, and the replay took 2 to 3 s
  longer. Why 3 saves so little is not known.

### Batches of 4 frames, as before

A worker holds up to 8 frames.

* Good, because the replay is fastest.
* Bad, because up to 24 frames are in work at once.

### Fewer decoded frames waiting for a worker

At most 4 decoded frames wait for each worker instead of 8.

* Neutral, because the peak didn't change: 2,233 against 2,231 MiB and 1,641 against 1,635 MiB. The replay took 44.2
  against 43.0 s and 34.8 against 35.4 s, one check each.

## More Information

Measured on 2026-12-28 on GitHub's runners with 4 processors: 24 program threads, all six rule sets, both reports, a
trial build (musl, mimalloc 3.7.2) that reads the size of a batch from the environment and also holds other changes
planned for 1.0.0. The videos last 106 seconds. One has a still background of blocks with stripes, the other a moving
test picture, and stripes move over both in four stretches. Peak memory was read about five times a second, and the time
of the replay is counted from these readings, so it is a little too low. All checks of a video gave the same reports. The
order was not alternated.

| Video | Batch | Highest peak of the replay | Replay |
| --- | ---: | ---: | ---: |
| Moving test picture | 4 | 2,238 / 2,235 MiB | 43.2 / 43.2 s |
| | 3 | 2,225 / 2,202 MiB | 45.0 / 46.0 s |
| | **2** | 2,002 MiB | 45.2 s |
| Still background | 4 | 1,618 / 1,640 MiB | 29.4 / 29.2 s |
| | 3 | 1,623 / 1,625 MiB | 31.6 / 32.0 s |
| | **2** | 1,251 MiB | 30.4 s |

The passage is the 580-second one of *Dominion* in
[Performance](../performance.md#workers-and-batches-of-the-replay): 24 threads, all six rule sets, both reports,
`--memory 32GB`, one check each on 2026-12-28 with another trial build (musl, mimalloc 3.7.2) that holds more of the
changes planned for 1.0.0. All three checks ended with exit code `1` and wrote the same two reports. Other programs ran
beside them, with a load of 53 to 74 at the start and end of the checks, so the elapsed times are left out. The peak RSS
is the kernel's own figure. The peaks of the two parts were read about five times a second and can be too low. In the third
check 538 MiB went to the swap file, so all its peaks may be too low:

| Batch | Peak RSS | Peak of the first pass | Peak of the replay | Processor time | Minor faults |
| --- | ---: | ---: | ---: | ---: | ---: |
| 4 | 4,755 MiB | 4,014 MiB | 4,721 MiB | 2,435 s | 27.1 M |
| **2** | 4,125 MiB | 4,065 MiB | 4,124 MiB | 2,456 s | 21.7 M |
| 2, 4 decoded frames waiting instead of 8 | 4,166 MiB | 4,011 MiB | 4,063 MiB | 2,434 s | 22.2 M |

The same passage with 20 threads on 24 processors, `--memory 32GB`, both reports, almost nothing else running, in the order
4, 2, 2, 4 on 2026-12-28. The trial build also holds the other changes planned for 1.0.0, and with batches of 2 a worker
reads on as in ADR 0713. All four checks ended with exit code `1` and wrote the same two reports. The replay was 5.4%
shorter, and the 0.5% of the whole check is no more than scatter:

| Batch | Whole check | Replay | Peak of the replay | Peak RSS |
| --- | ---: | ---: | ---: | ---: |
| 4 | 129.6 / 130.5 s | 35.4 / 35.6 s | 4,243 / 4,385 MiB | 4,415 / 4,444 MiB |
| **2** | 129.2 / 129.7 s | 33.4 / 33.7 s | 3,795 / 3,781 MiB | 3,867 / 3,970 MiB |

The live memory by place comes from other checks of the same videos on the same day, recorded with heaptrack: a glibc
build with batches of 4 and without the switch, 24 program threads on 4 processors.

Look at it again when the number of workers changes or when the memory a frame takes in the replay changes much.
