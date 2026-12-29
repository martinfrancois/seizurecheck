---
status: accepted
date: 2026-12-28
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers of the pattern detector]
---

# A pattern worker drops the edge lists of a busy frame

## Context and Problem Statement

During the first pass, the memory of a check of a whole film climbs for minutes and falls only when
the pass ends. A count of the live blocks by the place that asked for them shows where it goes. The
search for patterns keeps a list of edges for each row, column and diagonal of the picture, about
9,000 at 1080p, and once more for the lines that two rule sets read differently. Every worker has
its own set, and [ADR 0386](0386-reuse-pattern-worker-buffers-across-frames.md) keeps it from one
frame to the next. A list never gets smaller, so that each stays as long as the busiest frame ever
made it. On *Sintel* in 1080p under all six rule sets, all lists together took 1 MiB in the first
half minute and between 206 and 302 MiB from the second minute to the end of the pass.

The undo lists of the relaxed tier behave the same way. They hold what a batch of frames overwrote,
one list for each band and tier, and went from 11 to 61 MiB.

The exact search is a third case. Few frames need it, but its chains take about 70 MiB for each of
the two sets that search at once, and they stayed from the first such frame to the end of the pass.

When should these buffers give their memory back?

## Decision Drivers

* The verdicts and both reports stay the same, whatever the number of threads.
* A busy scene must not keep its memory for the rest of the film.
* Filling new lists for every frame would cost time in the scenes that already take longest.

## Considered Options

* Drop lists above 8 MiB every 16 frames and when a worker runs out of work
* The same above 2 MiB
* Drop them every 16 frames, whether the worker searches or waits
* Let the workers that waited least keep their lists
* Drop the lists after every frame
* Keep all edges of a direction in one buffer

## Decision Outcome

Chosen option: "Drop lists above 8 MiB every 16 frames and when a worker runs out of work", because
it ends the growth, costs little time and leaves the search itself as it is. A worker looks at the
size of its lists after every 16th frame. If they have room for more than 8 MiB, it drops them, and
the next frame starts with empty ones, as the first frame of every worker does. A worker without
work does the same at once. The worker that ran out of work last is the first to work again, so that
others can wait for the rest of the film.

An undo list keeps room for twice the entries of the batch before, and always for 128. Room beyond
that halves with each batch. The chains of the exact search go after 120 frames in a row without
one.

Pattern workers exist from 4 threads on, for progressive SDR or sRGB video that is checked as a
whole. The lists and the chains go only in such a check. In any other, both stay as before.

### Consequences

* Good, because the memory of the lists follows the scene.
* Bad, because in a busy scene a worker fills new lists every 16 frames, and more often if it runs
  out of work in between. With 4 and 8 threads on four processors, whole films took between 0.7%
  less and 1.0% more time. With 24 threads there, and musl's own allocator, they took 3.0% more.
* Bad, because with glibc's allocator, 24 threads on four processors and `--memory` of 6 or 17 GB,
  the peak of a 1080p clip full of stripes rises by 3% to 7%. This was found only after the change
  had been approved. With mimalloc, which the Linux programs of a release use, it doesn't rise. With
  glibc and as many threads as processors the clips were measured only in part. See
  [More threads than processors](#more-threads-than-processors).
* Bad, because each worker can keep 8 MiB for the rest of the film. With 24 threads up to 17 sets of
  lists exist during a busy scene. Of the 8 helpers' sets only two wait for the next one, so 11 sets
  with at most 88 MiB stay after it.
* Bad, because up to two more sets keep their lists whatever their size, to the end of the pass. The
  exact count of the pixels that a bound left out uses them, and so does the second search of recent
  frames when the patterns of a frame go over an area limit.
* Bad, because frames that the fast search can't take, such as pictures with a side above 16,383
  pixels, use other lists. Nothing counts those or gives them back during the pass.
* Neutral, because during a busy scene each worker still holds the lists of its last frames. The
  thread that hands out the frames searches only when the workers fall behind. It drops its lists
  when it waited for the last frame handed out, so one set can stay longer than its scene.
* Neutral, because 16 frames, 120 frames and 128 entries are choices. No measurement makes them the
  only right ones. For the 8 MiB, only 2 and 4 MiB were tried besides.

### Confirmation

`a_worker_drops_the_edge_lists_of_a_busy_frame` and `a_worker_without_work_drops_its_edge_lists`
check when they are dropped.
`random_patterns_are_the_same_however_each_scan_reads_them` compares whole checks under all six rule
sets, half of the drawn ones with lists dropped after every frame.
`a_search_finds_the_same_after_the_edge_lists_were_dropped` searches 60 drawn frames with a worker
that keeps its lists and with one that drops them after each frame, and compares what they find.
`the_room_of_a_busy_batch_goes_with_the_calm_ones_after_it` checks the undo lists, and
`the_chains_go_after_enough_frames_without_an_exact_scan` and
`the_analysis_drops_both_sets_of_chains_after_enough_calm_frames` the chains of the exact search.

## Pros and Cons of the Options

### Drop lists above 8 MiB every 16 frames and when a worker runs out of work

A worker replaces its whole set of lists by an empty one, between two frames.

* Good, because an empty set is the state in which every worker starts, so that no search can meet
  a state it did not meet before.
* Good, because a calm scene doesn't pay: in the first half minute of *Sintel* the lists of all
  workers together took 1 MiB.
* Good, because scenes with lists of medium size keep them.

### The same above 2 MiB

Most scenes with stripes or fine detail then give their lists back.

* Good, because less memory stays with the workers.
* Bad, because on four processors with 24 threads, checks took 4.2% longer than without giving the
  lists back, and 0.7% longer above 8 MiB in the same run. The likely cause is that workers that
  keep up with the video run out of work after almost every frame, so that the memory goes back to
  the system and has to be fetched again. The page faults fit: 11.8 million on *Tears of Steel* in
  place of 8.2 million.

### Drop them every 16 frames, whether the worker searches or waits

A worker that waits keeps its lists until 16 frames have come, and then another thread drops them.

* Good, because a worker that waits only for a moment fills no new lists. Above 2 MiB on four
  processors with 24 threads, that took 1.6% more time than without giving the lists back, in place
  of 4.2%. A short clip with 4 threads took 0.2% less, in place of 4.1% more. The peak was 131 MiB
  lower on *Sintel* than with lists dropped at once, and 25 MiB higher on *Tears of Steel*.
* Bad, because it was the other way round with 24 processors and 24 threads: a passage of 580
  seconds of a feature film took 1.5% longer than with lists dropped at once, and its peak was about
  150 MiB higher.
* Bad, because every submitted frame has to look at the workers that wait.
* Neutral, because with lists above 8 MiB dropped at once, the same films took 0.7% more time on
  four processors, and the clip 0.3% more. Nobody measured waiting above 8 MiB.

### Let the workers that waited least keep their lists

One, two or four workers keep them, and those that waited longer drop them at once.

* Good, because the workers that kept their lists are the first to work again.
* Bad, because it still costs time. All these forms were tried with lists above 2 MiB. *Tears of
  Steel* with 24 threads on four processors took 9.0% more with one such worker, 5.6% with two and
  2.7% with four, on the mean of two pairs. Those for four workers gave 0.7% and 4.7%. Lists above 2
  MiB dropped at once took 7.1% more in the same run. Above 8 MiB, the chosen way took 2.1% (two
  pairs) and 3.4% (four pairs) more on this film in two other runs.
* Bad, because the passage of 580 seconds with 24 processors took 1.6% longer with four such workers
  than with lists dropped at once above 2 MiB.
* Neutral, because with 4 threads there are only two workers, so that a limit of two or four lets
  them keep their lists whenever they wait. The short clip then took as long as without giving
  lists back, within the spread of the runs.

### Drop the lists after every frame

The worker gives everything back as soon as a frame is searched.

* Good, because no list outlives its frame.
* Bad, because every frame of a busy scene would ask for thousands of blocks again, also in a worker
  that has the next frame waiting.

### Keep all edges of a direction in one buffer

The lines of a direction share one buffer, each with its own stretch of it.

* Good, because a few large blocks take the place of thousands of small ones.
* Bad, because the search adds edges to many lines in turn and doesn't know how many a line will
  have. The stretches would have to move while it runs, in its innermost loop.

## More Information

A check of a whole feature film in HD, under all six rule sets with both reports, on a computer with
24 processors and 24 threads:

| Edge lists, undo lists and chains | Peak | Processor time in user mode | Time |
| --- | ---: | ---: | ---: |
| stay | 4,632 MiB | 17,741 s | 16:02 |
| go, first run | 4,037 MiB | 17,442 s | 16:01, beside other work |
| go, second run | 4,031 MiB | 17,471 s | 15:53 |

Why the film took 1.5% to 1.7% less processor time is unknown. A passage of 580 seconds, two runs
each, showed 0.3% less in user mode, 7% more in the system and 9% more page faults. Its peak was
4,085 MiB with everything kept and 3,936 MiB with this change. With only the undo lists and the
chains given back it was 4,126 MiB, so that the edge lists make the difference there.

*Tears of Steel* and *Sintel* in 1080p, all six rule sets, both reports, on hosted runners with four
processors and `--memory 17GB`. Time is the mean change of the pairs, peak the mean of the runs:

| Film | Threads | Allocator | Pairs | Time | Peak before | Peak after |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| *Tears of Steel* | 4 | mimalloc | 12 | +1.0% | 2,004 MiB | 1,902 MiB |
| *Tears of Steel* | 8 | mimalloc | 4 | 0.0% | 2,172 MiB | 2,091 MiB |
| *Tears of Steel* | 24 | musl's own | 4 | +3.4% | 2,349 MiB | 2,279 MiB |
| *Sintel* | 4 | mimalloc | 4 | -0.7% | 2,496 MiB | 2,361 MiB |
| *Sintel* | 8 | mimalloc | 4 | +0.4% | 2,707 MiB | 2,542 MiB |
| *Sintel* | 24 | musl's own | 4 | +2.5% | 2,997 MiB | 2,923 MiB |

The feature film, its passage and the rows with mimalloc were measured with trial builds (musl,
mimalloc 3.7.2). A Linux program of a release uses 3.7.3
([ADR 0661](0661-the-musl-programs-allocate-with-mimalloc.md)). The rows with musl's own allocator
come from an earlier state of the code than those with mimalloc, so only the two programs within a
row compare. Whole films with 24 threads on four processors were not measured with this change and
mimalloc.

The first 4 pairs of *Tears of Steel* with 4 threads gave +2.2%. One of their two runners gave +4.6%,
and there the same program differed by 6% from one run to the next. Eight more pairs followed. How
they count was fixed before anyone read them: all 12 together, +1.0%, and also without the runners
on which the same program differed by more than 3%. That left two runners out, and the other 8
pairs give +0.4%.

With musl's own allocator, 4 and 8 threads gave 0.1% to 0.4%. An earlier run with 24 threads and two
pairs for each film gave +0.7%. The figures of the other options come from that run, from another
one with *Tears of Steel* and a short clip of *Big Buck Bunny*, both with musl's own allocator, and
from the passage of 580 seconds. All reports were the same, byte for byte.

Look at the 8 MiB again when the default number of threads changes, or when a frame of a usual size
fills lists above it in most scenes.

The sizes under Context and Problem Statement come from the live blocks of a build with glibc's
allocator on a hosted runner with four processors, `--threads 24 --memory 17GB`. Blocks from 16 KiB
were counted one by one, of the smaller ones those at one address in 64. The count was a one-off and
isn't in the repository.

### More threads than processors

The clips of `ci/measure-memory.sh together` are stripes in 1080p that change with every frame, 2
seconds long, and `joints` three times that. Peaks with all six rule sets and 24 threads on four
processors, medians of three runs, or of two where a job ran out of time. The programs with mimalloc
are trial builds with 3.7.2 here too:

| Clip | `--memory` | glibc, before | glibc, after | mimalloc, before | mimalloc, after |
| --- | ---: | ---: | ---: | ---: | ---: |
| even | 6 GB | 3.04 GB | 3.23 GB (+6.0%) | 3.19 GB | 3.19 GB (0.0%) |
| even | 17 GB | 3.68 GB | 3.82 GB (+3.9%) | 3.83 GB | 3.84 GB (+0.3%) |
| uneven | 6 GB | 3.38 GB | 3.53 GB (+4.5%) | 3.58 GB | 3.56 GB (-0.6%) |
| uneven | 17 GB | 4.02 GB | 4.14 GB (+3.1%) | 4.21 GB | 4.20 GB (-0.3%) |
| joints | 6 GB | 3.07 GB | 3.28 GB (+6.8%) | 3.22 GB | 3.22 GB (+0.1%) |
| joints | 17 GB | 3.76 GB | 3.97 GB (+5.5%) | 3.93 GB | 3.93 GB (-0.1%) |

Compare only before and after: the programs with glibc and with mimalloc differ in more than the
allocator. The reports were the same, and no run went over its `--memory`. With glibc, the checks
were 2% to 4% faster after the change.

On 2026-12-29 two of the clips ran again with mimalloc 3.7.3, in
[one hosted run](https://github.com/martinfrancois/seizurecheck/actions/runs/52435579001). The two
programs were built as for a release and differed in this change alone. Medians of three runs each,
with the same 24 threads on four processors:

| Clip | `--memory` | Without this change | With it |
| --- | ---: | ---: | ---: |
| even | 6 GB | 3.189 GB | 3.185 GB (-0.1%) |
| even | 17 GB | 3.844 GB | 3.843 GB (0.0%) |
| joints | 6 GB | 3.228 GB | 3.232 GB (+0.1%) |
| joints | 17 GB | 3.933 GB | 3.935 GB (+0.1%) |

The reports were the same here too, and the highest of the 24 peaks was 3.96 GB.

The value of `--memory` and the size of the pictures matter. At the lowest `--memory` for one pass,
with glibc and 24 threads, the peaks of the three clips rose by 0% to 1%, one run each. With 4.1 and
12.1 GB they rose by 5% to 7%, also one run each. The peaks of five stripe clips in 720p, with four
values from 1.9 to 8 GB, didn't rise: -0.8% to 0.0% in 20 pairs.

With glibc and 8 threads on four processors, the peaks of the three clips rose by 0.0% to 1.3%, 0.6%
on the mean of 12 pairs: four values of `--memory` from 4.1 to 17 GB, one run each.

With glibc and 4 threads on four processors, the peaks of the three clips didn't rise at the lowest
`--memory` for one pass, one run each. Those of five stripe clips in 720p changed by -1.1% to +1.1%,
0.0% on the mean of the same 20 combinations. More memory in 1080p was not measured with 4 threads.

The results with glibc in the last three paragraphs come from one run that compared two states of the
code with other changes between them, so they don't show this change alone.

The rise comes from the edge lists alone. With one part switched off at a time, in one to three runs
each, it was gone on all three clips without that part and stayed without the undo lists or the
chains. It is also gone when glibc may use only one arena
(`GLIBC_TUNABLES=glibc.malloc.arena_max=1`). glibc gives its threads arenas of their own. The likely
course is that a worker moves from thread to thread and fills its new lists in another arena each
time, while the old arena keeps the freed room.

A program that someone builds for glibc is affected. The Linux programs of a release use mimalloc,
with which the peak didn't rise. The clips were not measured with musl's own allocator, nor with the
allocators of macOS and Windows. Nor was glibc with as many threads as processors on a computer with
more than four, such as 24 on 24, so a rise there isn't ruled out.

Anyone who asks for more threads than processors gets into the measured case. On Linux nobody else
has more threads than processors, because the default follows the affinity mask and the processor
limit of the control group. On Windows the default is the number of processors of the computer. So a
check there starts with too many threads where an affinity mask, or a limit of a job or of a
container with process isolation, allows fewer. That was read from the source, not measured. See the
[issue about these limits on Windows](https://github.com/martinfrancois/seizurecheck/issues/1204).
