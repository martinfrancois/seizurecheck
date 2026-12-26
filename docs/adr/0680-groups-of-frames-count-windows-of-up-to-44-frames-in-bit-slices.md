---
status: accepted
date: 2026-12-26
decision-makers: ["implementing coding agent, under martinfrancois's instruction to implement the issues of the milestones up to 1.0.0"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Groups of frames count windows of up to 44 frames in bit slices

## Context and Problem Statement

seizurecheck analyses frames in groups, which saves loading the same part of the picture into the
processor's cache again for each frame
([ADR 0401](0401-all-six-band-persistent-batching-and-bit-sliced-counters.md)). A group was only
formed while the counting window of one second had at most 26 frames, because the packed runs hold
the starts of 26 frames in one word. At 30 frames per second the window has 30 frames, so from the
second second of the video on every frame was analysed alone.
[Issue 1019](https://github.com/martinfrancois/seizurecheck/issues/1019) found that such a video
takes up to a quarter more processor time per picture than before, and asks whether groups can hold
a window of up to 31 frames and what that costs.

## Decision Drivers

* Every report stays the same byte for byte.
* Video at 24 and 25 frames per second must not get slower.
* Memory must not grow.

## Considered Options

* Count long windows in the bit slices that exist
* Hold the starts of more frames in a second word per pixel
* Keep analysing the frames alone and make that faster

## Decision Outcome

Chosen option: "Count long windows in the bit slices that exist", because their ring already holds
the starts of 64 frames, so the longer window needs no new layout and takes less memory than
analysing the frames alone.

This narrows [ADR 0571](0571-what-the-flash-stages-still-hold-per-pixel.md): a counting stage no
longer unpacks its ring above 26 frames per second where the width of the picture is a multiple of
64 and frames are analysed in groups.

The answer to the question of the issue, per pixel and counting stage:

| How the runs are held | Longest window | Bytes per pixel |
| --- | ---: | ---: |
| Packed, one word of starts and the spilled ones | 26 frames | 10 |
| Bit slices | 44 frames in a group | 10 |
| Unpacked, 7 or 11 places, as at 30 frames per second before | any | 34 or 50 |

The rules that follow:

- A group takes a window of up to 44 frames where its stages can use bit slices. The other 20 of the
  64 places are for the frames of the group, up to 20 with all six rule sets. They take their places
  before the first of them takes the runs off that have left the window, so the ring has to hold the
  window of the frame before the group and the whole group at once. A build fails when the two
  numbers no longer fit.
- Groups of all six rule sets used bit slices at every frame rate before, and go on to do so.
- Groups of the Ofcom rule set alone keep the packed runs up to 26 frames and change to bit slices
  with the first longer window. So nothing changes for them at 24 and 25 frames per second.
- Bit slices need a width that is a multiple of 64. Other widths, such as the 1,080 of upright phone
  video, keep the limit of 26 frames.
- Groups look back at most 2 frames for the 66 ms of a transition. Above about 30 frames per second
  they are not formed, for a reason that has nothing to do with the window.
- Frames that wait for the synchrony interval are counted with the group after them, so a counter
  behind that rule can take more frames at once than the group has. Where the ring cannot hold them,
  that counter takes the frames of the group one by one.

### Consequences

* Good, because a 1080p video at 30 frames per second takes 47% less processor time with all six rule
  sets and 28% less with the Ofcom rule set alone, on 4 threads. Both are less than before the loss
  that the issue reports.
* Good, because the counting stages of such a video hold 10 bytes per pixel in place of 34 or 50.
* Bad, because a video whose width is no multiple of 64 gains nothing at 30 frames per second
  ([issue 1100](https://github.com/martinfrancois/seizurecheck/issues/1100)).
* Neutral, because groups are only formed with several threads. With `--threads 1` the Ofcom rule set
  takes as many instructions as before.
* Bad, because the groups of the Ofcom rule set alone now have two ways to hold the runs, and tests
  have to cover both.

### Confirmation

`small_flashes_at_random_give_the_result_of_single_frames_at_each_length_of_the_window` and
`each_rule_set_gets_its_own_result_on_random_clips_with_a_window_over_26_frames` compare the results
of groups and of single frames on random clips. They do not notice when long windows are no longer
counted in groups.
`runs_of_a_burst_of_frames_leave_the_count_when_a_batch_starts_a_second_later` has a window of 48
frames that ends in one step. Two other tests notice when groups are missing at 30 frames per second:
`a_flash_that_can_only_draw_a_warning_stays_in_its_batch` for the Ofcom rule set and
`all6_batches_give_the_largest_flash_area_like_single_frames` for all six.

## Pros and Cons of the Options

### Count long windows in the bit slices that exist

The planner of a group asks each counting stage for the longest window it can count, and allows 44
frames where the stage can use bit slices.

* Good, because the counting itself does not change.
* Bad, because it does not help the widths without bit slices.

### Hold the starts of more frames in a second word per pixel

[ADR 0571](0571-what-the-flash-stages-still-hold-per-pixel.md) considered it for memory. It would
work for every width.

* Good, because upright phone video would be analysed in groups too.
* Neutral, because the 2 bytes per pixel that hold the spilled starts already reach 38 frames back
  where they are complete, so a window of 30 frames might need no more memory.
* Bad, because every count of the packed runs would have to read the second word, also at 24 and 25
  frames per second. Nobody has measured what that costs.

### Keep analysing the frames alone and make that faster

Frames at 30 frames per second stay outside of groups, and the functions they run through get cheaper.

* Good, because it helps every width. The count of the changes of a cell became
  faster for that reason.
* Bad, because loading each part of the picture again for each frame stays, and that is the larger
  part of the difference.

## More Information

Measured on 2026-12-26 on GitHub's Linux runners with 4 threads, both programs in turn on the same
runner after a minute of warm-up, JSON and HTML reports on. The processor time is the median of 5
pairs for all six rule sets and of 7 for Ofcom, as a share of the time without this change at
c6f00089. The baseline is 6643b6bf, the one of the issue.

| Clip | Rule sets | Baseline | With this change |
| --- | --- | ---: | ---: |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | all six | 77.5% | 53.2% (52.9 to 53.5) |
| `big-buck-bunny-fast-cuts-1080p30.mp4` | Ofcom | 85.6% | 71.8% (71.0 to 72.0) |
| `lucy-spacecraft-portrait.mp4`, 1,080 wide | all six | 76.4% | 99.8% (99.5 to 99.9) |
| `lucy-spacecraft-portrait.mp4`, 1,080 wide | Ofcom | 84.0% | 98.9% (94.5 to 102.4) |
| `tears-of-steel-bridge-daylight.mov`, 24 fps | all six | 82.5% | 99.3% (96.3 to 100.7) |
| `tears-of-steel-bridge-daylight.mov`, 24 fps | Ofcom | 100.0% | 98.7% (89.6 to 104.6) |

The clips are those of the
[public reference media](https://github.com/martinfrancois/pse-reference-media). The JSON and HTML
reports are the same byte for byte in every line. On one thread the instructions of the Ofcom rule
set for the first 3 seconds of the first clip stay at 83.87 billion.

With all six rule sets the peak memory of the first clip fell from 2,565 to 1,903 MiB in the same kind of
run. [Issue 1100](https://github.com/martinfrancois/seizurecheck/issues/1100) keeps the limit for other
widths.
