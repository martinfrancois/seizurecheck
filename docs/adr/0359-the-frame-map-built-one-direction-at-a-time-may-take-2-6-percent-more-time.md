---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The frame map built one direction at a time may take 2.6% more time

## Context and Problem Statement

[ADR 0323](0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md) keeps a change for memory
only when the analysis is at most about 1% slower on any measured content, by martinfrancois's
decision of 2026-12-01.
[Pull request 530](https://github.com/martinfrancois/seizurecheck/pull/530) builds the frame map
one direction at a time
([ADR 0326](0326-the-frame-map-is-built-one-direction-at-a-time.md)). It holds 14 bytes per pixel
less, 27.7 MiB at 1920 by 1080 and 110.7 MiB at 3840 by 2160, and the reports compared on both
builds were the same bytes. On one thread, on generated pictures, it took at most 0.3% more
cycles at the median. On four threads the fast cuts clip, 1920 by 1080
at 30 frames per second under all six rule sets, took 2.6% more wall time at the fewest of three
alternated runs against `main` at 45f1b4dd, and 2.8% more at the median; every run of the change
took 1.0% to 2.8% longer than the run of `main` beside it. That breaks the 1% rule
([issue 54](https://github.com/martinfrancois/seizurecheck/issues/54)). May this change take that
time?

## Decision Drivers

* An analysis of 3840 by 2160 frames peaks above 1 GB, and the whole forest clip at that size at
  6,887 MiB with four threads; issue 54 asks for less.
* The 1% rule of ADR 0323 limits what each memory saving may cost in time.
* Every report stays the same byte for byte.

## Considered Options

* Accept the 2.6% for this change only, and keep the 1% rule for every other change
* Keep the 1% rule and close pull request 530
* Measure more clips before deciding

## Decision Outcome

Chosen option: "Accept the 2.6% for this change only, and keep the 1% rule for every other
change", because martinfrancois chose it. On 2026-12-07 he was asked whether pull request 530 should
go ahead, with the saving and the cost above and the three options, and answered "Accept 2.6%
here". The option he chose weighs 14 bytes per pixel less in every analysis that checks patterns
against the time measured on one real clip on four threads.

This record narrows ADR 0323 for the frame map of ADR 0326 alone: that change may take the time
measured for it, on four threads on the fast cuts clip 2.6% more wall time at the fewest of three
alternated runs and 2.8% at the median. Every other change for memory still stays within about 1%
of time on any measured content, unless martinfrancois agrees to more for it, and a later change to the
frame map that costs more time again counts against the 1% rule.

### Consequences

* Good, because every analysis that checks patterns holds 14 bytes per pixel less, once for all
  detectors.
* Good, because the 1% rule stays as it was for the next saving, such as the 16-bit frame
  numbers that ADR 0302 lists.
* Bad, because an analysis of the fast cuts clip on four threads took 2.3% to 2.8% more wall
  time, at the fewest and the median of the two sets of alternated runs, and that clip is the
  only real video timed in alternated runs on four threads.

### Confirmation

The commands in [Performance](../performance.md#the-frame-map-one-direction-at-a-time) measure the
time and the peak again. A change that makes the frame map slower than this record allows, or any
other change for memory that costs more than about 1%, needs a record of its own.

## Pros and Cons of the Options

### Accept the 2.6% for this change only, and keep the 1% rule for every other change

Pull request 530 goes ahead and may merge with its time cost on four threads, and the exception
names only this change.

* Good, because the memory saving lands now.
* Good, because the rule for later changes does not move.
* Bad, because four threads on the fast cuts clip take 2.3% to 2.8% more wall time.

### Keep the 1% rule and close pull request 530

The frame map stays as it is on `main`, and issue 54 goes on with 16-bit frame numbers.

* Good, because the analysis keeps its speed.
* Bad, because the 14 bytes per pixel stay held, and the work of pull request 530 is lost.

### Measure more clips before deciding

More real clips on four threads would show whether the fast cuts clip is typical before the
choice is made.

* Good, because the decision would rest on more than one clip.
* Bad, because it delays the saving, and the draft's measurements already show the cost on every
  run of the clip.

## More Information

The figures above are those of
[Performance](../performance.md#the-frame-map-one-direction-at-a-time). After the rebase onto `main` at 54c43724, release builds of `main` and of the change were measured
again on 2026-12-08, behind `taskset -c 16-23` with no other heavy work on the machine (load
average 3.5 to 5.7). On four threads the fast cuts clip, four alternations, took 2.3% more wall
time at the fewest and 2.4% at the median (41.28 s against 42.22 s at the fewest), and 2.6% and
2.5% more cycles in user mode; each run of the change took 2.2% to 2.6% more cycles than the run
of `main` beside it. Flashing sRGB on four threads, six alternations, took 0.4% and 0.3% more
cycles and 0.5% and 0.7% less wall time. The same cost on the clip measured beside other heavy
work on the same processors came to 3.6% more cycles, so a measurement of this cost needs a
machine without other heavy work.

Runs of each build beside that work gave the same JSON reports on the red flashes, the stripes,
the fast cuts clip and 2 seconds of the forest clip. The peaks of the red flashes and the fast cuts
clip, at 1920 by 1080, were 29.6 and 26.5 MiB lower, and that of the forest clip 107.4 MiB lower. The peak of the stripes moved by up to 24 MiB
between three runs of one build, and its highest was 21.4 MiB lower.
