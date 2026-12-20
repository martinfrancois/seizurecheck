---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Rotation and pixel shape are reported, not applied

Narrowed by [ADR 0204](0204-a-file-whose-container-states-a-crop-gets-no-verdict.md): the crop
a container states is reported, and a file that states one gets no verdict.

Narrowed by [ADR 0212](0212-the-crop-a-stream-states-is-applied-exactly.md): FFmpeg applies the
crop a stream states exactly also at the left edge, where it kept up to 63 columns before.

Narrowed by [ADR 0365](0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md): the turn
and mirror a container's display matrix asks for are applied, and a matrix that asks for more
gets no verdict, while the pixel shape stays reported and not applied.

Narrowed by [ADR 0436](0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md):
the pixel shape is applied by repeating whole stored columns or rows, and a shape that stretches
the picture more than 4 times gets no verdict.

## Context and Problem Statement

A file can ask a player to change the stored picture before showing it: turn it by a multiple of
90 degrees (phone videos), stretch it because its pixels are not square (DVD, DV and some
broadcast formats), or cut a border off (a crop stated by the container). The rules of the flash
analysis are about shares of the picture area and about luminance over time. Does the decoder
apply any of the three before it hands out a frame?

## Decision Drivers

* The verdict must not depend on a resampling filter.
* A flash covers the same share of the picture whether the picture is turned or stretched.
* The report shows still frames to people, and they should look like the video.
* The decode-only build has no scaler.

## Considered Options

* Hand out the stored picture, and report the rotation and the pixel shape
* Turn and stretch the picture to what a player shows
* Apply the turn only

## Decision Outcome

Chosen option: "Hand out the stored picture, and report the rotation and the pixel shape",
because a turn and a uniform stretch change no area share and no luminance, so applying them
could only add resampling error.

* `VideoInfo::rotation` gives the angle the file asks for, in whole degrees counter-clockwise,
  and `VideoInfo::sample_aspect_ratio` the width of a pixel over its height. The frames are
  neither turned nor resampled.
* Cropping that the video stream itself states is applied by FFmpeg's decoders, as always: an
  H.264 stream of 1920 by 1088 coded samples with 8 lines cropped is a picture of 1920 by 1080.
  That border was never part of the picture.
* Cropping that only the container states is not applied and not reported. The frames show the
  whole picture of the stream, in line with
  [ADR 0036](0036-analyse-the-whole-frame.md).

### Consequences

* Good, because every code value the analysis sees is one the file stores.
* Good, because the frame size is the one of the stream, which is what a user compares with other
  tools.
* Bad, because a still frame of a phone video in a report lies on its side unless the report
  turns it, which it can do with `VideoInfo::rotation`.
* Bad, because a rule that depends on the shape of an area as the viewer sees it, such as the
  regular patterns of WCAG, must take the pixel shape into account itself.
* Bad, because a border the container asks to hide is analysed. A flash only in that border
  would count although no player shows it.

### Confirmation

`rotation_and_pixel_shape_are_reported_and_the_frames_keep_their_size` in
`crates/seizurecheck-decode/tests/decode/facts.rs` and
`the_timing_and_geometry_fixtures_decode_to_the_source` in `tests/decode/lossless.rs`.

## Pros and Cons of the Options

### Hand out the stored picture, and report the rotation and the pixel shape

The decoder changes no sample and states what the file asks a player to do.

* Good, because it needs no filter and no rounding rule.
* Bad, because the callers must know that the frames are not what a player shows.

### Turn and stretch the picture to what a player shows

The decoder would rotate the samples and resample to square pixels.

* Good, because still frames and area shapes would be right without more work.
* Bad, because stretching needs a resampling filter, whose choice would change code values and
  with them verdicts near a limit.

### Apply the turn only

A turn by 90, 180 or 270 degrees moves samples without changing them, so only that would be
applied.

* Good, because it is exact for 4:4:4 frames.
* Bad, because a turned 4:2:2 frame has its chroma halved in the other direction, which the
  frame of the core cannot hold, and the verdict does not change with the turn anyway.
