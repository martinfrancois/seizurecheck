---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on [issue 469, fine vertical stripes in anamorphic HD pass the pattern rules because seizurecheck measures them as square pixels](https://github.com/martinfrancois/seizurecheck/issues/469), which martinfrancois put in milestone 0.4.0 at high priority"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The picture is stretched to square pixels by repeating whole columns or rows

Narrowed by [ADR 0612](0612-repeated-rows-and-columns-keep-the-share-of-single-lines.md): which columns or
rows are repeated.

Narrowed by [ADR 0563](0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md): in a
video whose picture size changes, the size of each picture in square pixels follows from its own pixel shape, not
from that of the first one.

Narrowed by [ADR 0613](0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md): where
the shape of the picture changes too, some rule sets get it stretched to the shape of the screen.

## Context and Problem Statement

[ADR 0081](0081-rotation-and-pixel-shape-are-reported-not-applied.md) reports the pixel shape a
file states and analyses the stored pixels as square ones, because a uniform stretch changes no
share of the frame and no luminance. It names the cost itself: a rule that depends on the shape
the viewer sees must take the pixel shape into account. The pattern band and the windows of
WCAG and Trace are such rules, and none does.

Issue 469 measured it on HDV: 1440 by 1080 pixels of 4:3, which a player shows as 1920 by 1080.
Stripes 3 pixels a pair, two columns light and one dark, are 20.1 cycles per degree as stored,
finer than the band of 0.41 to 18.5 cycles per degree, and every pattern rule passes. A player
shows each pair 4 pixels wide, 15.1 cycles per degree, and the same picture stored as 1920 by
1080 fails ITU-R BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA. XDCAM HD, AVC-Intra 50, DVCPRO HD
and anamorphic SD store pixels that are not square too. Pixels narrower than square, as in SD of
4:3, move the coarse end of the band the other way.

The pattern check measures periods along rows, columns and the two diagonals of the stored
frame, in integer steps of 1/256 pixel, over about 50,000 lines of code that assume one scale for
both axes. How does the analysis get the picture as a player shows it?

## Decision Drivers

* A viewer sees the picture stretched, so the band and the windows must be those of the picture
  as shown.
* The verdict must not depend on a resampling filter, so no code value may change
  ([ADR 0081](0081-rotation-and-pixel-shape-are-reported-not-applied.md)).
* The pattern check and the flash windows should keep one scale for both axes.
* The pixel shape is read as FFmpeg's player reads it, as the turn is
  ([ADR 0365](0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md)).

## Considered Options

* Repeat whole columns or rows to make the pixels square, before the turn
* Give the pattern band and the windows a scale for each axis
* Resample each frame to square pixels with a filter
* Keep the stored pixels and document the gap

## Decision Outcome

Chosen option: "Repeat whole columns or rows to make the pixels square, before the turn", because
it gives every rule the shape a viewer sees without changing a sample and without touching the
pattern check, as the turn of ADR 0365 does.

* The pixel shape is the one `av_guess_sample_aspect_ratio` gives for the first frame, as FFmpeg's
  player reads it: the shape the container states, such as an MP4 `pasp` box, a Matroska display
  size or a NUT stream header, or else the one the stream states. Before this record only the
  stream's shape was read.
* A picture format whose header alone states pixels that are not square gets no verdict: the
  pHYs chunk of a PNG or an APNG, the density of a JPEG or the aspect byte of a GIF, where the
  container states no shape. Web browsers, which show most such files, ignore these headers and
  show square pixels. The `ffmpeg` program stretches the picture, and FFmpeg reads a PNG's pHYs
  chunk and a JPEG's density the other way round from their specifications, so it stretches the
  wrong way. Players disagree on the picture as shown, so seizurecheck gives no verdict, as it
  does for two turns in ADR 0432. Such headers that state square pixels, the usual case, change
  nothing.
* Pixels wider than square make the picture wider, and narrower ones make it taller: a picture of
  `w` by `h` pixels of `a:b` becomes `w * a / b` by `h`, or `w` by `h * b / a`, rounded half up.
  Every stored pixel is shown as many times in a row or a column as the shape stretches it, rounded
  down or up, at most 4 times, and none is left out. HDV becomes 1920 by 1080, with one of every three
  stored columns shown twice.
* `PresentedVideo` stretches each frame and then turns and mirrors it as ADR 0365 says, in one
  pass. `VideoFile` still hands out the stored frames, and `VideoInfo::shown_size` gives the size
  the analysis gets, which the memory estimate uses.
* A shape that stretches the picture more than 4 times gets no verdict, so that a wrong header
  cannot make the analysis hold a picture many times the stored one. The widest shape of a common
  format is 2:1.
* The interpretation `picture-stretched-to-square-pixels` names the shape and says which were
  repeated, columns or rows. It replaces `pixel-shape-not-applied`. A shape so near square that
  the stretched size rounds to the stored one repeats nothing, and no interpretation names it.

### Consequences

* Good, because the band, the tiles, the windows of WCAG and Trace and the still frames of the
  report are those of the picture as shown, and the places in the report are its pixels.
* Good, because every sample the analysis reads is one the file stores, at a place a player shows
  it within one stored pixel.
* Good, because a container's pixel shape that the stream does not state now counts.
* Neutral, because a repeated column moves a stripe's edge by up to one pixel as shown, so single
  periods differ by a pixel where a resampling filter would blur the edge; the mean period of a
  pattern is exact.
* Bad, because the analysis of HDV and DVCPRO HD reads a third or a half more pixels, and takes
  that much longer.
* Bad, because the shape of the first frame holds for the whole video. A stream whose shape
  changes, as broadcast recordings that switch between 4:3 and 16:9 can, is analysed with the
  first shape throughout.
* Bad, because the verdicts of such files change, so every rule set's analysis version goes up.

### Confirmation

`wider_pixels_widen_the_picture_and_narrower_ones_heighten_it`,
`square_unknown_and_far_shapes_leave_the_size_as_stored` and
`every_stored_line_is_shown_near_its_place` in
`crates/seizurecheck-decode/src/pixel_shape.rs`,
`pixels_wider_than_square_are_shown_square_by_repeating_whole_columns` in
`crates/seizurecheck-decode/tests/decode/orientation.rs`, and
`fine_stripes_of_pixels_wider_than_square_are_measured_as_shown`,
`coarse_stripes_of_pixels_narrower_than_square_are_measured_as_shown` and
`a_pixel_shape_that_stretches_the_picture_more_than_four_times_gets_no_verdict` and
`pixels_that_only_a_picture_header_states_as_not_square_get_no_verdict` in
`crates/seizurecheck-cli/tests/findings.rs`, and
`an_interlaced_file_of_pixels_wider_than_square_fails_a_flash_between_its_fields_as_shown` in
`crates/seizurecheck-cli/tests/cli.rs`, whose fields the field model measures at the size shown.

## Pros and Cons of the Options

### Repeat whole columns or rows to make the pixels square, before the turn

Each frame is widened or heightened to square pixels by showing some stored columns or rows
twice.

* Good, because no sample changes, and no filter is chosen.
* Good, because the pattern check, the flash windows and the stills need no change.
* Bad, because the analysis reads more pixels.
* Bad, because a stripe's edge can move by a pixel as shown.

### Give the pattern band and the windows a scale for each axis

The band would get a number of pixels per degree for rows and one for columns, and diagonal
periods their length on the screen, as the issue proposed first.

* Good, because the stored pixels are read as they are, and no more of them.
* Bad, because the pattern check measures and compares periods in one unit along four directions
  in tens of thousands of lines, and every comparison would need the right scale.
* Bad, because the windows of WCAG and Trace, the tiles and the still frames would each need the
  shape too.

### Resample each frame to square pixels with a filter

A scaler would compute each pixel of the picture as shown from its stored neighbours.

* Good, because the picture would look as a player draws it.
* Bad, because the filter changes code values and with them verdicts near a limit, which ADR 0081
  rules out, and the decode-only FFmpeg build has no scaler.

### Keep the stored pixels and document the gap

The limits page would go on naming the pixel shape.

* Good, because it costs nothing.
* Bad, because it keeps the missed hazard that issue 469 measured.

## More Information

FFmpeg's player, `fftools/ffplay.c` of FFmpeg 9.0.2, sizes the picture with
`av_guess_sample_aspect_ratio`, and the `ffmpeg` program gives each decoded frame the shape the
container states, where it states one (`fftools/ffmpeg_demux.c` and `fftools/ffmpeg_dec.c`).
Players differ in how they scale, and none shows a stored pixel at the exact width of a fraction
of a pixel, so the picture as shown is within a pixel of this one in any of them.

FFmpeg's PNG decoder (`libavcodec/pngdec.c`) takes the pixels per unit along x as the width of a
pixel and those along y as its height, and its JPEG decoder (`libavcodec/mjpegdec.c`) does the
same with the densities. A pixel is narrower the more of them fit in a unit, so both read the
shape inverted. Its GIF decoder reads the aspect byte as the GIF specification says.
