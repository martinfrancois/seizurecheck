---
status: accepted
date: 2026-12-27
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# For 1.0.0, a two-hour film takes less than 16 minutes with all six rule sets and less than 15 with Ofcom alone

## Context and Problem Statement

[ADR 0405](0405-guard-feature-film-speed-against-a-pinned-baseline-in-ci.md) guards the time that a
check of the two-hour 1080p copy of *Dominion* takes, and names 15 minutes for both choices: all six
rule sets, and Ofcom Annex 1 alone. Its baseline took 14m53.78s and 12m05.83s on 2026-12-17.

Version 0.7.0 took longer, and the program that people download took longest. On 2026-12-25 the
Linux archive took 20m12.12s with all six rule sets and 16m24.18s with Ofcom alone. On 2026-12-27 a
build with the open speed changes and with `mimalloc` 3.3.2 took 17m15.60s and 14m13.98s
([the figures](../performance.md#full-dominion-before-version-100)). Ofcom alone was within 15
minutes, all six were not. The changes known that day were estimated to bring all six to between 955
and 985 seconds, which is about 16 minutes.

At the same time the memory of the same check is to go down
([ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md)
was the first step). Some limits that save memory cost time. In a trial of 2026-12-27 on 580 s of the
film, the detailed replay took 41 s with two replay workers and 33 to 34 s with four. The peak was
3.6 to 3.7 GiB with two and 6.1 to 6.2 GiB with four.

How long may a check of this film take in version 1.0.0, and what comes first where time and memory
conflict?

## Decision Drivers

* The time has to hold for the program that people download, not for a build made only to measure.
* One film on one machine has to give a clear yes or no.
* Version 1.0.0 should not wait for savings that nobody has found yet.
* The limit of the speed check in CI must not get looser by this decision.
* No verdict and no byte of a report may change for speed or memory.

## Considered Options

* Less than 16 minutes with all six rule sets and less than 15 with Ofcom alone, and 15 for all six later
* Less than 15 minutes for both before version 1.0.0
* No time for version 1.0.0, only the comparison with the pinned baseline

## Decision Outcome

Chosen option: "Less than 16 minutes with all six rule sets and less than 15 with Ofcom alone, and 15
for all six later", because martinfrancois decided on 2026-12-27 that this is good enough for
version 1.0.0.

1. **What is timed.** One complete check of `Dominion_2018_1080p.mp4`, from the start of the command to
   its end, with `--threads 24` and the JSON and the HTML report, in the full parallel pass. The program
   is the Linux x86-64 archive that people download. The measured runs stated `--memory 32GB`. Then what
   other programs hold at the start can't choose a slower pass. The option adds no memory: the machine
   had 20.8 and 21.2 GiB available, enough for that pass without it too.
2. **Where.** On the reference machine, an Intel Core Ultra 9 285 limited to 65 W on average over 56
   seconds, with all 24 processors free for the check. The steps, and when a run doesn't count, are in
   [Reproducing the full Dominion measurements](../performance.md#reproducing-the-full-dominion-measurements).
3. **The limits.** All six rule sets: less than 16m00s. Ofcom Annex 1 alone: less than 15m00s.
4. **What comes after.** If all six rule sets take 15m00s or more in version 1.0.0, an issue asks for
   less than 15 minutes in a later version.
5. **Time before memory.** Where the aim for time and the aim for memory conflict, time comes first. A
   limit that saves memory stays only while the times above hold with it.

The measured result:

| | All six rule sets | Ofcom Annex 1 alone |
| --- | ---: | ---: |
| Limit | less than 16m00s | less than 15m00s |
| Measured | 15m44.61s | 11m01.45s |
| Left to the limit | 15.4 s | 3m58.55s |
| CPU time | 18,089 core-s | 11,346 core-s |
| Peak RSS | 3.94 GiB | 2.13 GiB |
| Exit code | 1 | 1 |

* **Program:** made like the Linux x86-64 archive, with `cargo xtask dist`, shortly before the release. Its
  SHA-256 is `fd496b42518a87efc80ccdc393673efdb39a7e2997c1587032171397ef9b4eae`. Two earlier programs of the same day
  met both limits too: 15m48.50s and 15m30.88s with all six rule sets, 11m41.34s and 11m00.66s with Ofcom alone.
  [Performance](../performance.md#full-dominion-at-version-100) names them and what changed after them. One run
  each can't show which of the three programs is faster.
* **Allocator:** `mimalloc` 3.7.3. During the analysis, freed memory waits only in the first pass
  ([ADR 0661](0661-the-musl-programs-allocate-with-mimalloc.md)).
* **Replay:** 3 workers in batches of 2 frames, with all six rule sets on 8 threads each
  ([ADR 0678](0678-replay-workers-get-equal-pools-when-smaller-ones-cannot-measure-two-models-at-once.md),
  [ADR 0710](0710-the-replay-measures-two-frames-at-a-time.md)).
* **Date:** 29 December 2026, one run for each choice in the table.
* **Machine:** other work took 0.42 processors on average beside all six and 0.15 beside Ofcom. It can only
  slow a check down. Earlier that day, beside 1.44 processors of other work, all six took 16m27.94s with this
  program. With one run each, another run can still take some seconds more or less.
  [Performance](../performance.md#full-dominion-at-version-100) has the memory available at the start, the
  clock, the temperature and the throttling.
* **Memory:** the peak of all six is 192 MiB below the 4.13 GiB that
  [ADR 0685](0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md) aims for.
  So both aims are met together.
* **Less than 15 minutes for all six:** 44.6 s are missing, so point 4 asks for an issue:
  [issue 1215](https://github.com/martinfrancois/seizurecheck/issues/1215).

This narrows ADR 0405: its 15 minutes no longer apply to all six rule sets in version 1.0.0. Its rule
for the baseline stays. `docs/performance-baseline.toml` moves to a new commit only when both choices
take less than 15 minutes. It also narrows
[ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md), which has a benchmark instead
of a speed target: this film on this machine now has one. The specs still name no speed.

### Consequences

* Good, because everyone can tell from one table whether version 1.0.0 is fast enough.
* Good, because the time counts for the archive, with its allocator and its reports.
* Good, because a choice between time and memory no longer needs a new decision each time.
* Bad, because all six rule sets have only 15.4 s to spare. On 28 December 2026, slightly older code took
  15m53.19s with 0.15 processors of other work beside it and 16m01.35s with 0.40. So a run that ends above
  the limit beside other work has to be repeated on a quieter machine before it says anything about the code.
* Bad, because one film says little about other videos. Larger pictures, other codecs and more stripes
  take other times.
* Bad, because hosted runners can't check these times. Somebody has to run the film on the reference
  machine.
* Bad, because version 1.0.0 meets this aim but can't become the new baseline of the speed check, as all
  six rule sets take more than 15 minutes.
* Bad, because the check can hold more memory than it would have to where memory costs time.

### Confirmation

Run the steps in
[Reproducing the full Dominion measurements](../performance.md#reproducing-the-full-dominion-measurements)
with the archive and compare the elapsed times with the limits above.
[Releasing](../releasing.md) asks for that on the commit of a release.
[Performance](../performance.md#full-dominion-at-version-100) has the figures of the last run.
`git log -p docs/performance-baseline.toml` shows that the baseline moved only with both times under 15
minutes.

## Pros and Cons of the Options

### Less than 16 minutes with all six rule sets and less than 15 with Ofcom alone, and 15 for all six later

With all six rule sets, version 1.0.0 may take almost a minute longer than ADR 0405 names. An issue keeps
the 15 minutes for a later version.

* Good, because the changes known on 2026-12-27 were estimated to come close to it.
* Good, because Ofcom alone keeps the limit it had already met.
* Bad, because ordinary spread between runs can decide when the time is close to 16 minutes.

### Less than 15 minutes for both before version 1.0.0

The time of ADR 0405, now for the program that people download.

* Good, because the aim and the rule for the baseline would name the same time.
* Bad, because about a minute was still missing by the estimate, and none of the ideas left on
  2026-12-27 was counted to save that much alone. Nobody could say when version 1.0.0 would come.

### No time for version 1.0.0, only the comparison with the pinned baseline

The speed check in CI goes on comparing each change with the baseline, and nobody times a whole film
before the release.

* Good, because it needs no run on the reference machine.
* Bad, because that check passed version 0.7.0 although the whole film took 28% longer than with
  the baseline under Ofcom, both as glibc builds ([the speed check passes a program that takes 28% longer for a whole
  film](https://github.com/martinfrancois/seizurecheck/issues/1010)).

## More Information

* [ADR 0136](0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md) says why the
  Linux archive is a musl build. A glibc build of the same code takes less time.
* [ADR 0404](0404-parallel-pattern-replay-with-shared-grey-planes-and-lpt-scheduling.md) has the
  parallel replay whose number of workers is a choice between time and memory.
* Look at this again when the reference machine or its power limit changes, or when all six rule sets
  take less than 15 minutes.
