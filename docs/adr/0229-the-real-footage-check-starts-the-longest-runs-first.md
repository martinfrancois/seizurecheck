---
status: accepted
date: 2026-11-17
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13, in a package of the orchestrator on 2026-11-17 to cut the time of the full check"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The real-footage check starts the longest runs first

Narrowed by [ADR 0271](0271-order-footage-ranges-by-estimated-prefix-work.md), which orders ranges with usable prefix estimates separately from unknown work.

Narrowed by [ADR 0316](0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md), which runs the step, in the same start order, beside the tests of the complete check where the memory holds both.

## Context and Problem Statement

The full check runs `cargo xtask real-footage --offline harmless` whenever `SEIZURECHECK_FOOTAGE` names
the footage directory, and every pull request runs it under the merge lock. On `main` at 8369605
the step took 546 s of a full check of 1,323 s on the shared 24-processor machine, more than the
`pattern` test program. The task checks four files side by side and a file with frames larger
than 1080p alone ([ADR 0155](0155-the-real-footage-check-reads-time-ranges-side-by-side.md)), and
it started them in the order of the lists. So it waited for the running files to end before each
file it checks alone, with processors idle meanwhile: the two 4K clips, the eighth and eleventh
of 24, and the animated WebP image, whose frame size the manifest does not give. It also
started `big-buck-bunny-meadow-1080p60.mp4`, 482 frames of 1080p and the longest file beside
others, as the seventh. In which order does the task start its runs?

## Decision Drivers

* The output and the results keep the order of the lists, whatever runs first.
* What runs at once stays as
  [ADR 0155](0155-the-real-footage-check-reads-time-ranges-side-by-side.md) and
  [ADR 0128](0128-commands-that-run-side-by-side-share-the-processors-equally.md) have it: four
  files of up to 1080p, a larger one alone, and the same threads per command.
* The order comes from what the lists already state, with no timing file to keep current.

## Considered Options

* The runs checked alone first, then the most pixels to analyse first
* The order of the lists, as before
* A table of the times of the last run

## Decision Outcome

Chosen option: "The runs checked alone first, then the most pixels to analyse first", because it
removes the waits before the files that run alone and puts the longest run at the start instead
of near the end, from facts the manifest already gives: the frame size and `frame_count` of each
harmless clip.

* `side_by_side` starts the runs checked alone first, then the others in the order of a start
  order it takes; the output still waits for the runs before it in the list.
* `Part::start_order` orders the parts by the pixels of all their frames, width times height
  times the manifest's frame count, from the most to the fewest. A part whose frames the lists do
  not give, a time range or a file that flashes, counts as the most and keeps its place in the
  list among those.

### Consequences

* Good, because the step took a median of 8% less in six measured pairs, see More Information.
  Where `SEIZURECHECK_FOOTAGE` names the footage directory, `ci/check.sh` runs the step after the
  tests, one after the other, so the full check saves the same time. The GitHub jobs do not run
  it.
* Good, because a record run of the files that flash starts the runs checked alone first too.
* Neutral, because the lines of the output come in bursts: the first line waits for the first run
  of the list, which may now start after others.
* Bad, because the frame count of a file that flashes is not in its list, so its time ranges keep
  the order of the list among themselves.

### Confirmation

`side_by_side_starts_the_tasks_alone_first_then_in_the_start_order` and
`a_whole_clip_of_known_frames_starts_by_its_pixels_and_one_of_unknown_frames_first` in
`xtask/src/footage.rs`, and `side_by_side_gives_the_results_in_the_order_of_the_tasks_whatever_the_jobs`
for the order of the output.

## Pros and Cons of the Options

### The runs checked alone first, then the most pixels to analyse first

The task sorts its runs before it starts them: those checked alone, then the rest by width times
height times frames, from the manifest.

* Good, because the task never waits for every running file to end before a file it checks
  alone, since those come first.
* Good, because pixels times frames orders the harmless clips about as their times: the 1080p
  clip at 60 frames per second first, the small images last.
* Bad, because the count leaves out what else costs time, such as the codec.

### The order of the lists, as before

The task starts its runs in the order the manifest and the list give them.

* Good, because nothing changes.
* Bad, because the step drains its four jobs before each file checked alone and starts a long run
  late.

### A table of the times of the last run

The task keeps the time of each run in a file and starts the slowest first.

* Good, because it would order by the cost that counts.
* Bad, because the times depend on the machine and its load, and the file would change with every
  run or go stale.

## More Information

`cargo xtask real-footage --offline harmless` in the CI container on the shared 24-processor
machine, 24 clips from a copy of the footage directory, `main` at 8369605 against this change,
in six pairs that alternated which ran first. The command was built in each tree before the
pairs, so the times are the runs alone. The one-minute load at the end of each run, its own
threads included, was 16 to 51.

| Pair | `main` | This change | Difference |
| --- | --- | --- | --- |
| 1 | 418 s | 360 s | -13.8% |
| 2 | 443 s | 437 s | -1.4% |
| 3 | 595 s | 393 s | -33.9% |
| 4 | 693 s | 647 s | -6.7% |
| 5 | 287 s | 278 s | -2.9% |
| 6 | 404 s | 364 s | -9.8% |

This change was faster in all six pairs, with a median of -8.2%, -43 s. With six pairs the sign
test's interval of the median, from the smallest to the largest difference, covers 96.9% and runs
from -33.9% to -1.4%, so its upper end is below zero. The load moved within a pair, which
explains the spread.

Each command still gets 6 threads beside others and every processor alone, and an analysis keeps
only part of its threads busy: `big-buck-bunny-forest-2160p60.mp4` alone took 102 s on 24
threads, with 1,057 s of processor time, and 236 s on 6 threads, with 928 s. Giving the commands
more threads than there are processors would fill that gap, but
[ADR 0128](0128-commands-that-run-side-by-side-share-the-processors-equally.md) keeps them within
the processors, and this record does not change that.
