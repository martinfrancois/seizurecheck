---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Still frames come from a second pass over the file

Narrowed by [ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md): the pass runs whenever the HTML report is written, which a run
now does without being asked.

Narrowed by [ADR 0385](0385-bound-pattern-area-before-classifying-motion.md). The HTML report can use a picture retained when the analyzer observed a flash onset and reads the file again for missing pictures.

Narrowed by [ADR 0393](0393-keep-thumbnails-for-the-html-report.md). The parallel check retains thumbnails for flash and pattern starts.

Narrowed by [ADR 0397](0397-keyframe-seeking-replay-and-still-capture.md). Missing stills seek backward to keyframes with verification and sequential fallback when gaps exceed 250 frames.

Narrowed by [ADR 0454](0454-a-failure-shows-its-first-and-its-last-frame.md) on 2026-12-23: a failure of more than one frame also shows its last frame. The analysis keeps the last frame of a flash failure as it keeps the first; the second pass gives the last frame of a pattern.

Narrowed by [ADR 0671](0671-the-replay-hands-out-the-last-frame-of-a-pattern-failure.md) on 2026-12-26: the detailed replay of the patterns hands out the last frame of a pattern failure too, and the second pass gives it only where it is still missing.

Narrowed by [ADR 0511](0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md) on 2026-12-23: with an HTML report, up to three short stretches of the file per rule set are decoded and counted again to mark the pixels over the limit.

## Context and Problem Statement

The HTML report shows a still frame for each failure, which the caller decodes
([ADR 0062](0062-html-report-is-one-templated-file-with-stills-from-the-caller.md)). The analysis
keeps no frames, and a failure is known only after the frames that make it. A frame of 1920 by
1080 pixels holds about 12 MB as the core's 16-bit samples. Which frames become stills, how are
they got, and how large are they?

## Decision Drivers

* A still must show the frame the analysis read at that time, never another.
* Memory must not grow with the length of the video.
* The HTML report is one file, so its size grows with each still.

## Considered Options

* A second pass over the file, up to the last frame needed
* Keep a scaled copy of every frame during the analysis
* Keep the frames of the last second during the analysis

## Decision Outcome

Chosen option: "A second pass over the file, up to the last frame needed", because it costs no
memory during the analysis and was within the run-to-run noise in time.

* The still of a failure is its first frame. The outline is the failure's window where it has one,
  else the rectangle around its flash area.
* The second pass opens the file with the options of the first and stops after the last frame a
  still needs. Each frame it keeps must have the timestamp the analysis saw at that position, or
  the run gives no verdict.
* A frame is converted to 8-bit R'G'B' for display, narrow range stretched to full range, and
  scaled down by the smallest whole factor that makes it at most 960 pixels wide, each block of
  pixels averaged. The outline is scaled with it.
* The pass runs only when `--html` is given.

### Consequences

* Good, because memory during the analysis stays what the core needs.
* Bad, because a file is decoded twice up to its last failure when `--html` is given.
* Neutral, because the stills are shown in the content's own primaries as if they were sRGB, so a
  BT.2020 SDR video looks a little less saturated than it is. The verdict does not use them.

### Confirmation

`a_still_frame_is_scaled_to_960_pixels_and_outlines_the_flash_area` in
`crates/seizurecheck-cli/tests/reports.rs`, and the unit tests in `crates/seizurecheck-cli/src/stills.rs`.

## Pros and Cons of the Options

### A second pass over the file, up to the last frame needed

`stills::read` opens the file again after the analysis.

* Good, because it needs no change to the core.
* Bad, because a file that changes between the passes is caught only by its timestamps.

### Keep a scaled copy of every frame during the analysis

Each frame is scaled to at most 960 pixels wide while it is analysed, and the copies of the first
frames of failures are kept.

* Bad, because which frame starts a failure is known only later, so every scaled frame of up to
  several seconds would have to be kept, about 1.5 MB each.

### Keep the frames of the last second during the analysis

A ring of full frames, as long as the counting window.

* Bad, because at 60 frames per second and 1920 by 1080 that is about 750 MB on top of the
  analysis.

## More Information

Measured on 2026-11-14 with the release build in the CI container, on a machine with 24 logical
processors that another build was loading, with a 30 s H.264 file of 1920 by 1080 at 30 frames
per second whose only failure starts at 28 s, so the second pass decodes 841 frames. The runs
alternated with and without `--html`. Without it they took 99.1 s, 85.1 s and 85.5 s; with it
88.8 s, 87.2 s and 94.8 s. The medians differ by 3.3 s, less than the 14 s spread of the runs
without `--html`: the analysis, at about 10 frames per second, takes far longer than decoding.
Peak resident memory was 887,196 to 891,376 KiB in all six runs.
