---
status: accepted
date: 2026-12-07
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# The command refuses an analysis that needs more memory than is available

Narrowed by [ADR 0421](0421-read-the-memory-allowance-before-hashing-the-video.md),
which reads the system allowance before hashing the video so that the read does not
reduce the allowance, and by
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md), which
measures most of the clips again, raises five of the figures below and describes the
parallel pass.

Narrowed by [ADR 0522](0522-the-memory-limit-is-stated-in-mb-or-gb.md): the limit is stated as
`--memory 4GB`, with its unit, in place of `--memory-mb 4000`.

Narrowed by [ADR 0534](0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md): the
second estimate has a frame-rate term of its own, and both estimates are higher.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md): too
little memory ends the run with code 3.

Narrowed by [ADR 0737](0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md): a picture with more
than twice the pixels that fit, and more than 4096 by 2048, is refused before it is decoded.

## Context and Problem Statement

The analysis holds planes of the frame's size for as long as it runs. Under all six rule sets an
ordinary clip of 3840 by 2160 pixels at 60 frames per second peaked at 6,902 MiB, and nothing
compared that with the memory of the machine. With less memory the run ended in an aborted
allocation ("memory allocation of ... bytes failed", exit code 134 in a shell) or in the kernel's
kill ("Killed", exit code 137): no verdict, no exit code 2 and no message from seizurecheck. A GIF
of 112 bytes whose screen is 8000 by 8000 pixels did the same
([issue 427, a large screen makes the analysis take memory until the system kills it](https://github.com/martinfrancois/seizurecheck/issues/427)).

How does the command find out, before the analysis starts, that the machine does not have the
memory, and where does it read how much memory there is?

## Decision Drivers

* A run that can't finish must end with exit code 2 and say why, as the exit codes promise.
* A file that would be analysed in full today must not be refused: a refusal the machine did not
  need takes a verdict away.
* Lowering the memory itself is other work
  ([issue 395, an analysis of 4K video needs more memory than before](https://github.com/martinfrancois/seizurecheck/issues/395),
  [issue 54, the memory of a 4K analysis](https://github.com/martinfrancois/seizurecheck/issues/54)).
* Established libraries before our own code (`docs/agents/dependencies.md`).

## Considered Options

* An estimate from the picture size, the rule sets and the frame rate, from typical video, read
  against the memory that `sysinfo` reports
* Two such estimates, from typical video and from video that flashes over the whole frame:
  refuse when the first does not fit, warn when the second does not
* The same estimate from the worst video measured
* An estimate from typical video with our own reading of `/proc/meminfo` and the control groups,
  on Linux only
* A fixed limit on the picture size

## Decision Outcome

Chosen option: "Two such estimates, from typical video and from video that flashes over the whole
frame: refuse when the first does not fit, warn when the second does not", because it turns the
kill on an ordinary 4K clip into a refusal on Linux, macOS and Windows, the four real clips
measured keep their verdict on a machine with 9% to 23% more memory than their peak, and a run
that starts with less memory than the estimate for video that flashes over much of the frame,
the kind this tool exists for, gets a warning first.

The estimate is 160 MB plus, per pixel of the frame, 50 bytes and each selected rule set's
figure, at most 950 bytes, plus 4 bytes per pixel for each frame per second above 60 that the
file states. The memory the process may take is what `sysinfo` reports as available, or what a
control group of the process leaves when that is less, plus what the process holds already: the
estimate counts the whole process, which holds the opened file and its first frame at the
comparison. `--memory-mb` replaces it, for a service that runs seizurecheck under a limit of its
own or for a user who knows better. A second estimate counts the figures measured on video that
flashes over the whole frame: per pixel 50 bytes and each selected rule set's figure, at most
1,415 bytes, with the same 160 MB and rate term. When the first estimate fits and the second does
not, the analysis starts and standard error first says both figures, the memory there is, and
that if memory runs short the system may end it with no verdict, no report and no message
from seizurecheck. When the system reports nothing, which `sysinfo` gives as 0,
the analysis starts as before. When `sysinfo` can't find the process, the comparison takes the
available memory alone.

### Consequences

* Good, because a file too large for the machine ends with exit code 2 before the analysis
  starts, after the file is opened and its digest computed, with a message that names the picture
  size, the memory needed, the memory there is and what to do.
* Good, because a service can set `--memory-mb` to its own limit.
* Bad, because video that flashes over the whole frame holds more than typical video, 35% to 55%
  more in the clips measured, and such a file can still be ended by the system. Between the two
  estimates the warning says so before the analysis starts; at or above the second, which is an
  estimate and no bound, there is no warning. If memory does run short, the run can end without
  a verdict or a message from seizurecheck.
* Bad, because a machine that runs an ordinary 4K clip of 3840 by 2160 at up to 60 frames per
  second under all six rule sets with from 8,039,680,000 bytes up to 11,896,575,999 bytes
  available gets the warning, though such a clip needs less.
* Bad, because a real clip whose peak is below the memory there is but close to it is refused:
  the estimates of the four clips measured are 9% to 23% above their peaks. Cosmos Laundromat
  peaked at 7.3 GB and its estimate is 8.6 GB.
* Bad, because `sysinfo` adds 18 crates to `Cargo.lock`, among them the windows crate, whose
  macros need syn 2 while the rest of the program uses syn 3. `deny.toml` admits syn 2 for that.
* Neutral, because a rate the file does not state counts as 60 frames per second or less, a file
  with a variable rate states its average, and the estimate counts the rate the file states where
  `--presentation spatial-bob-repeat` analyses twice as many pictures or an animated image's
  delays differ from it.
* Neutral, because the complete check runs the real footage beside the tests only when the
  memory holds the tests and this estimate for the footage, 8,600 MB, where
  [ADR 0316](0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md) counted
  6,000 MB. Otherwise a clip of 4096 by 2160 could find less memory than its estimate and be
  refused, which fails the check. `MOST_MEGABYTES` in `xtask/src/footage.rs` holds the figure. Run
  after the tests, the footage still fails the check on a machine with less than 8.6 GB
  available, where it used to pass with 7.3 GB.

### Confirmation

The tests `an_analysis_that_needs_more_memory_than_allowed_gets_no_verdict_before_it_starts`,
`an_analysis_within_the_memory_allowed_gets_its_verdict`,
`an_analysis_that_may_run_short_of_memory_warns_and_gets_its_verdict` and
`the_memory_allowed_is_a_size_with_its_unit` in
`crates/seizurecheck-cli/tests/cli.rs`, and the unit tests of
`crates/seizurecheck-cli/src/memory.rs`.
A change that makes the analysis hold more or less memory per pixel measures the clips below
again and updates the figures in `memory.rs`.

## Pros and Cons of the Options

### An estimate from the picture size, the rule sets and the frame rate, from typical video, read against the memory that `sysinfo` reports

The figures come from the peaks of real clips. `sysinfo` reads `MemAvailable` and the limits of
the process's own control groups on Linux, the memory macOS counts as available without
compression, and the free physical memory on Windows.

* Good, because the estimate for the forest clip, 8.0 GB, is 11% above its peak of 7.2 GB, and
  the one for Cosmos Laundromat, 8.6 GB, 18% above its 7.3 GB.
* Good, because `sysinfo` has 2,770 stars on GitHub and released 0.40.4 on 2026-11-16, and it
  reads the three systems the program is built for, so no code of ours reads system files.
* Good, because `sysinfo` reads the limit of the control group the process runs in and of every
  group above it, also a `MemoryMax` set by systemd outside a container.
* Bad, because content that sets every stage of the analysis to work holds more than the
  estimate.
* Bad, because of the crates and the second syn above.

### Two such estimates, from typical video and from video that flashes over the whole frame: refuse when the first does not fit, warn when the second does not

The first estimate decides as in the first option; the second only adds a warning.

* Good, because it refuses no clip that the first option lets start.
* Good, because a run whose memory lies between the two estimates is announced on standard error
  with the figures, where the first option leaves it silent.
* Bad, because the warning can't keep the system from ending such a run.

### The same estimate from the worst video measured

The figures from stripes that flash in white and red over the whole frame, 10-bit, up to 240
frames per second.

* Good, because no file measured holds more than the estimate.
* Bad, because the estimate for an ordinary 4K clip at 60 frames per second would be about
  11.6 GB, 60% above its peak, so a machine with 16 GB that analyses the clip today would refuse
  it.

### An estimate from typical video with our own reading of `/proc/meminfo` and the control groups, on Linux only

`xtask/src/test_memory.rs` already reads both for the tests' memory limit.

* Good, because it adds no crate.
* Bad, because macOS and Windows would get no reading, and a Windows run ends in the same aborted
  allocation.
* Bad, because the project's rule asks for an established library where one does the job, and
  `sysinfo` does.

### A fixed limit on the picture size

Refuse pictures above a set size, for example FFmpeg's `max_pixels`.

* Good, because it is one line and needs no measurement.
* Bad, because the limit fits no machine: 3840 by 2160 needs 8 GB, which a machine of 32 GB has
  and one of 8 GB does not.

## More Information

Peaks of the release build of `main` at af564a40, the `seizurecheck` command with `--threads 4`
on processors 0 to 15 of a machine shared with other work, peak resident set from `getrusage`,
2026-12-07. Bytes per pixel are (peak less 160 MB) divided by the pixels of a frame.

| Clip | Rule sets | Peak | Bytes per pixel |
| --- | --- | ---: | ---: |
| `big-buck-bunny-meadow-1080p60.mp4`, 1920 by 1080 | ITU-R BT.1702-3 | 672 MiB | 263 |
| same | Ofcom | 717 MiB | 285 |
| same | WCAG 2.3.1 | 417 MiB | 134 |
| same | ISO 9241-391 | 671 MiB | 262 |
| same | Trace proposal | 248 MiB | 48 |
| same | NHK/JBA | 789 MiB | 322 |
| same | all six | 1,860 MiB | 863 |
| `big-buck-bunny-fast-cuts-1080p30.mp4`, 1920 by 1080 | all six | 1,656 MiB | 760 |

The figures in `memory.rs` are these, 10% higher and rounded: 50 bytes shared, the rule sets
then 240 (ITU-R and ISO), 265 (Ofcom), 100 (WCAG), 5 (Trace) and 305 (NHK/JBA), and 950 for all
six. The 160 MB are the part that does not grow with the frame: on 2026-12-03 the forest clip,
3840 by 2160 at 60 frames per second, peaked at 6,902 MiB and Cosmos Laundromat, 4096 by 2160,
10-bit, at 6,917 MiB, 853 and 802 bytes per pixel with the same 160 MB taken off
([comment on issue 427](https://github.com/martinfrancois/seizurecheck/issues/427)).

Stripes 4 pixels wide that flash white, black and saturated red in turn over the whole frame,
encoded losslessly, all six rule sets:

| Size, bit depth, rate, length | Peak | Bytes per pixel |
| --- | ---: | ---: |
| 1920 by 1080, 8-bit, 30 per second, 3 s | 2,282 MiB | 1,077 |
| 3840 by 2160, 10-bit, 30 per second, 2 s | 9,417 MiB | 1,171 |
| 1920 by 1080, 10-bit, 30 per second, 2 s | 2,548 MiB | 1,211 |
| 1920 by 1080, 10-bit, 30 per second, 8 s | 2,548 MiB | 1,211 |
| 1920 by 1080, 10-bit, 60 per second, 2 s | 2,694 MiB | 1,285 |
| 1920 by 1080, 10-bit, 120 per second, 2 s | 3,173 MiB | 1,527 |
| 1920 by 1080, 10-bit, 240 per second, 1 s | 3,723 MiB | 1,805 |

The figures for this video in `memory.rs` come from the clip of 3840 by 2160 pixels, 10-bit, 30 per
second, measured under each rule set alone: 359 bytes per pixel under ITU-R BT.1702-3, 449 under
Ofcom, 191 under WCAG 2.3.1, 418 under ISO 9241-391, 138 under the Trace proposal and 425 under
NHK/JBA. Each is raised by 6%, the step from 30 to 60 frames per second of all six in 10 bits
(1,211 to 1,285), and by 10%, rounded up to 5 after taking off the 50 shared: 370, 475, 175, 440,
115 and 450. All six are held to 1,415, the 1,285 of 1920 by 1080 at 60 per second, 10% higher.

In the one pair of lengths measured, 2 and 8 seconds, the length did not move the peak; the frame
rate does, by 2.3 to 4.0 bytes per pixel for each frame per second above 60, so the estimate adds
4. Against the real clips these hold 38% more at 1920 by 1080 and 30 frames per second in 8 bits,
54% in 10 bits, 45% at 60 frames per second and 36% at 4K. The second estimate is 45% above the
first at 1920 by 1080 and 48% at 3840 by 2160, under all six rule sets at up to 60 frames per
second; the command warns in between. The third option, with its own figures, would have refused
from about 11.6 GB down at 4K. The thread count moved the peak by less
than 1% in the two clips compared: 1,665 and 1,655 MiB for the fast cuts clip with the default threads and with 4, 6,902 and
6,895 MiB for the forest clip
([issue 482, memory figures in the docs](https://github.com/martinfrancois/seizurecheck/issues/482)).
