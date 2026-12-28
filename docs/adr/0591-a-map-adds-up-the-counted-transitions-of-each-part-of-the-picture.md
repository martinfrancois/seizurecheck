---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to implement the issues of the milestones up to 1.0.0"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A map adds up the counted transitions of each part of the picture

Narrowed by [ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md):
the flash maps are smaller, and the memory estimates count 5 bytes per pixel for each rule set and at most 20.

Narrowed by [ADR 0608](0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md): the map
reads which runs start from the count and no longer keeps the last transitions of each block.

## Context and Problem Statement

The HTML report shows when a video fails, and for each failure a still and a marked picture
([ADR 0511](0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md)). Nothing shows
the whole video at once: which parts of the picture flash and how much
([issue 596](https://github.com/martinfrancois/seizurecheck/issues/596)). An editor who has to
darken one lamp or one sign wants to see that at a glance.

What does the map count, how fine is it, how is it drawn, and what does it cost a run?

## Decision Drivers

* The map must agree with the count that gives the verdict, so it can't have a flash detector of its
  own.
* The report never animates
  ([ADR 0062](0062-html-report-is-one-templated-file-with-stills-from-the-caller.md)) and keeps a
  contrast of 7 to 1, with no meaning in colour alone
  ([ADR 0028](0028-html-report-follows-the-owners-ui-standards.md)).
* Memory must not grow with the length of the video.
* A reader must not take the map for the place where the video fails.

## Considered Options

For what a cell counts:

* The transitions the rule set takes into account for its flash limits
* Every change the pixels made
* The seconds a cell was part of a failure

For how a number is drawn:

* White squares whose size gives the number, on a darkened frame
* Cells in a scale of colours over the frame

For the frame below the map:

* The still of the first failure listed, or a frame from the middle of the video when nothing fails
* A frame read in one more pass over the file
* No frame

## Decision Outcome

Chosen option: "The transitions the rule set takes into account for its flash limits", because the map then
shows the evidence of the verdict itself. It is drawn as "White squares whose size gives the number,
on a darkened frame", because that can be read without telling colours apart, over "The still of the
first failure listed, or a frame from the middle of the video when nothing fails", because that
needs no further pass.

What a cell counts:

- A cell adds up the transitions of its pixels over the video or the time range checked. Changes of
  a pixel that go on in one direction are one transition, as they are against the flash limit.
  Transitions the rule set leaves out, such as those of a fine pattern under WCAG or those the area
  test of the Trace proposal does not admit, are left out here too. So the maps of two rule sets can
  differ.
- Fast flashes that ISO and the Trace proposal merge are each on the map, though their limit counts a
  run of merged flashes as two transitions. The map shows how much a part flashed, and merging would
  make the fastest flashing look the least.
- Luminance and red transitions have a grid each in the JSON report. The picture adds the two.
- The transitions of a cut to a brighter or darker scene are on it, because the count of each pixel
  takes them like any other. So hard cuts put squares over most of the picture, and the caption says
  that cuts add transitions.
- The counts made over an area add nothing of their own: scene changes under the NHK/JBA guideline,
  flashes that move, and red areas whose pixels change together. The map has the transitions of
  their pixels only as far as the count of each pixel takes them.
- A rule set can measure one video under several readings, on several displays and in frames and
  fields. A cell holds the largest number of any of them. A sum would count one change of the
  picture several times.
- A rule set that counted no transition has no map.

The grid has square cells. Their side is the longer side of the picture divided by 32, rounded up:
60 pixels at 1920 by 1080, which gives the 32 by 18 cells the issue names. The cells of the last
column and the last row can be cut off at the edge. The picture and its legend therefore give
transitions per pixel, and the JSON report gives the sums and the side of a cell.

How it is drawn:

- One SVG per rule set, with one white square for each cell that has transitions. The side of the
  square has five steps, each a fifth of the largest number of the map, and a legend gives the
  bounds of each step in numbers.
- The frame lies under a black shade with an opacity of 0.66. White on a white pixel under that
  shade has a contrast of 7.2 to 1.
- The page holds the frame once and the other maps refer to it.
- The caption says how many cells have transitions, and that the map shows where flashing happened
  and not where the video fails: a cell can hold many transitions that never came with enough
  others within one second.

The frame is the still of the first failure listed. When nothing fails, the first pass keeps one
frame, scaled down as the stills are: the one in the middle of the video or of the time range, or
its first frame when the file states no length. The middle comes from the frame rate the file
states, so where the frame rate varies it can point outside the time range. The frame kept is one
the analysis read, and that includes the margins of the time range and often everything before it.
So the frame can lie outside the time range, and the caption gives its time. No pass is added for a
video that passes.

The analysis adds up the map only when asked, with `flash_maps` in its options. The library function that
checks a file has the same option, on by default, because its caller gets the report. The command turns it
off when it writes neither an HTML nor a JSON report.

### Consequences

* Good, because the map comes from the transitions the verdict is counted from. A test compares it
  with a count pixel by pixel for each path of the analysis.
* Good, because the memory of the map does not depend on the length of the video: the grid, and for
  each block of 64 pixels the last transitions inside the counting window.
* Bad, because a run that writes a report does more work, up to 10% more processor time in the clips
  measured, and holds up to 56 bytes per pixel more. "More Information" has the figures.
* Bad, because a video with a failure and one without take the frame from different places.
* Bad, because a flash that moves can fail a video whose map shows little in the cells it crossed.
* Neutral, because the JSON report has the new field `flash_map` in schema version 4.0, null where there
  is no map.

### Confirmation

- `crates/seizurecheck-core/tests/flash/flash_map.rs` has a flash in one corner, whose cells have
  the transitions while the rest are 0, red flashes, steps in one direction and videos without a map.
- The unit tests in `crates/seizurecheck-core/src/flash/map/tests.rs` compare each form of the count with
  a count pixel by pixel, and the comparisons of `analysis/batch.rs` and `analysis/batch_all6.rs`
  with the analysis frame by frame include the map.
- `the_squares_of_a_flash_map_stand_out_from_every_frame` in
  `crates/seizurecheck-report/tests/html.rs` computes the contrast from the shade in the page.

## Pros and Cons of the Options

### The transitions the rule set takes into account for its flash limits

Each stage that counts transitions also adds the new ones to the cell of their pixel.

* Good, because it needs no second detector and can't contradict the verdict.
* Good, because it shows flashing under the limit too, which can fail later in an edit.
* Bad, because a cell with many transitions can lie outside every failure, which the caption has to
  say.

### Every change the pixels made

The map adds up each change of light over the smallest one any rule set counts, before any
standard's own tests.

* Good, because one map would do for all rule sets.
* Bad, because it would show fine patterns and small steps that no verdict counts.

### The seconds a cell was part of a failure

The map shows how long each cell lay in the flash area of a failure.

* Good, because it would show where the video fails.
* Bad, because a passing video would have none, and the marked pictures already show the pixels
  over the limit.

### White squares whose size gives the number, on a darkened frame

A larger square means more transitions. Position and size carry the meaning, and the legend has the
numbers.

* Good, because it reads the same in print, in grey and for readers who see colours differently.
* Good, because one shade keeps the contrast on every frame.
* Neutral, because five steps are coarse. The JSON report has the exact numbers.

### Cells in a scale of colours over the frame

A heat map from dark to bright colours, partly see-through.

* Good, because readers know the form.
* Bad, because the colour of a see-through cell mixes with the frame, so the same number looks
  different on two parts of the picture and has no fixed contrast.

### The still of the first failure listed, or a frame from the middle of the video when nothing fails

The report already holds the still. For a video that passes, the first pass keeps one more small
picture.

* Good, because it reads nothing again and shows the video where it flashes, if it fails.
* Bad, because a frame from the middle can be black.

### A frame read in one more pass over the file

The second pass of [ADR 0108](0108-still-frames-come-from-a-second-pass-over-the-file.md) reads the
frame of the strongest flash.

* Good, because the frame could always show the flashing.
* Bad, because a video that passes would be decoded again up to that frame.

### No frame

The squares lie on black.

* Good, because it costs nothing.
* Bad, because the reader can't see which object flashes. The report crate still draws a map this
  way for a caller that gives no frame.

## More Information

Measured on 24 December 2026 with the release program, the commit before this change against this
one, on 1920 by 1080 clips under all six rule sets, with an HTML and a JSON report, `--threads 4` and
`--memory 3200MB`. Each figure is the median of five runs that alternate the two. Other work ran on
the machine, so the times show the size of the difference and no more. Both programs were built
on top of the commit "date gentle flashing from its first change in batches at every width", before
this change was moved onto later ones, so they are not the two commits of the history:

| Clip | Time without and with | Processor time without and with | Peak without and with |
| --- | ---: | ---: | ---: |
| Whole frame flashes, 3 s | 5.8 and 6.6 s | 18.4 and 20.1 s | 1,075 and 1,073 MiB |
| Noise, 3 s | 80.6 and 79.6 s | 145.3 and 145.6 s | 1,663 and 1,774 MiB |
| Moving test picture, 3 s | 13.6 and 14.3 s | 28.2 and 30.4 s | 1,799 and 1,853 MiB |
| Still picture, 3 s | 0.24 and 0.26 s | 0.76 and 0.79 s | 255 and 257 MiB |
| `big-buck-bunny-meadow-1080p60.mp4`, first 1.5 s | 24.4 and 25.9 s | 47.5 and 52.3 s | 2,025 and 2,111 MiB |

So the map costs up to 10% more processor time in these clips. Under one rule set alone, one run each on the first 2 seconds of the last clip, the peak grew by
6 MiB for the Trace proposal, by 17 to 22 MiB for ITU-R, Ofcom, NHK/JBA and WCAG, and by 30 MiB for ISO
9241-391. That is 3 to 15 bytes for each pixel, and up to 56 under all six rule sets. The memory
estimate of the command counts 15 for each rule set and at most 60, in a run that writes a report.
These are estimates like its other figures and not bounds: another video can need more.

Look at this decision again when a frame from the middle turns out to hide what flashes, or when the
time a map takes shows in the check of a feature film.
