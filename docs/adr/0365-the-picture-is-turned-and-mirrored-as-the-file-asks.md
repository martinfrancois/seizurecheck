---
status: accepted
date: 2026-12-08
decision-makers: ["implementing coding agent, on [issue 590, a phone video stored on its side is checked as a landscape picture](https://github.com/martinfrancois/seizurecheck/issues/590), which martinfrancois raised to high priority"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The picture is turned and mirrored as the file asks

Narrowed by [ADR 0432](0432-a-turn-that-the-pictures-of-a-stream-state-is-applied.md): the turn
that FFmpeg gives each decoded picture is applied as well, such as one an H.264 or HEVC stream
states in a display orientation message, and a video whose pictures ask for two turns gets no
verdict.

Narrowed by [ADR 0436](0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md):
the pixel shape is applied as well, by repeating whole columns or rows before the turn.

## Context and Problem Statement

A phone held upright often stores its video as a landscape picture, 1920 by 1080, and asks the
player through the display matrix of the MP4 or MOV file to turn it by 90 degrees.
[ADR 0081](0081-rotation-and-pixel-shape-are-reported-not-applied.md) handed the analysis the
picture as stored and only reported the turn, because a turn changes no area share and no
luminance. But the windows of WCAG and Trace
([ADR 0049](0049-flash-area-windows-scale-with-the-frame.md)) and the band and tiles of the
pattern rules ([ADR 0339](0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md))
are worked out from the frame's width and height. A landscape frame and a portrait frame give
different ones, so the same pictures got other verdicts when the phone stored them on their side
than when it stored them upright.

Measured with the command at `bed6da1f` on the fixtures `portrait-*` of
`crates/seizurecheck-decode/tests/fixtures/generate.sh`, pictures of 540 by 960 as shown, stored
upright and stored as 960 by 540 with a turn of 90 degrees:

| Pictures | Viewing condition | Stored upright | Stored on their side |
| --- | --- | --- | --- |
| A block of 120 by 120 pixels flashing | default | every rule set passes | WCAG and Trace fail |
| Horizontal stripes 2 pixels a pair | default | every rule set passes | ISO, ITU-R, Ofcom and NHK/JBA fail |
| Vertical stripes 70 pixels a pair | a screen of 480 by 270 mm from 600 mm | ITU-R, Ofcom and NHK/JBA fail | every rule set passes |

The last row is a missed hazard: as shown, 7.7 pairs of stripes fill the frame inside the band,
and as stored the band ended at 51 pixels a pair. How does the analysis get the picture the viewer
sees?

## Decision Drivers

* A viewer sees the same picture whether the file stores it upright or on its side, so the
  verdicts, the findings and the reports must be the same.
* A missed hazard is worse than a false rejection.
* No resampling: the verdict must not depend on a filter
  ([ADR 0081](0081-rotation-and-pixel-shape-are-reported-not-applied.md)).
* The display matrix is read as FFmpeg's player tools read it, since that is what a viewer of
  such a player sees.
* The places a report names and its still frames show the picture as the viewer sees it.

## Considered Options

* Turn and mirror the frames as the file asks, with the chroma repeated to every pixel first
* Turn and mirror each plane in its own subsampling
* Take the window and pattern sizes from the shape as shown, and keep the frames as stored
* Keep ADR 0081 and document the difference

## Decision Outcome

Chosen option: "Turn and mirror the frames as the file asks, with the chroma repeated to every
pixel first", because it is the one option under which the analysis, the report and the stills
of a turned file are those of the upright file by construction: every later step sees the same
samples in the same places. The three kinds of pictures above, and the flashing block on a
screen of 480 by 270 mm seen from 200 mm, now get equal verdicts, JSON reports and still frames
stored on their side, in MP4 and in MOV, as stored upright, apart from the file's name, size and
digest and this record's interpretation.

* `seizurecheck_decode::PresentedVideo` hands out every frame turned and mirrored as the stream's
  display matrix asks; `VideoFile` still hands out the stored frames, and `VideoInfo` describes
  them. The turn comes after a field presentation, which works on the stored rows. A turned
  frame keeps the field order of the stored one, as FFmpeg's `transpose`, `hflip` and `vflip`
  filters keep it; nothing after the turn reads it.
* The matrix is read as the `ffmpeg` program reads it to insert its `transpose`, `hflip` and
  `vflip` filters (`fftools/ffmpeg_filter.c`): the angle that `av_display_rotation_get` gives,
  rounded to whole degrees, and the signs of entries 0, 3 and 4. That gives seven ways to turn or
  mirror a picture, and each was compared with the picture the `ffmpeg` program writes for it,
  in 4:4:4. A matrix without an angle, which maps the picture onto a line or a point, turns
  nothing there, and the picture is analysed as stored.
* Chroma subsampled across two or four pixels is repeated to every pixel before the turn, as the
  analysis repeats it ([ADR 0056](0056-repeat-subsampled-chroma-samples.md)), so every pixel keeps
  the colour the analysis reads for it as stored. The `ffmpeg` program turns each plane of 4:2:0
  on its own instead; where the direction it reverses has an odd number of pixels, its chroma
  along that direction is one pixel off the luma, so a mirror of five pixels with chroma A, B and C shows C, C, B, B, A where
  the analysis has C, B, B, A, A.
* A matrix whose angle, rounded to whole degrees, is no multiple of 90 gets no verdict, with that
  angle in the message. So does a matrix whose rounded angle is a multiple of 90 degrees but that
  does not move each pixel onto one other pixel: one that also stretches, slants or tilts the
  picture in perspective, or turns it by a fraction of a degree, such as 89.6 degrees, which the
  `ffmpeg` program shows turned by 90. Only a resampling shows such a picture as the whole matrix asks,
  and ADR 0081 keeps a resampling out of a verdict.
* Every verdict of a turned file lists the interpretation `picture-turned-as-the-file-asks`. The
  pixel shape stays reported and not applied, under the interpretation `pixel-shape-not-applied`,
  until [issue 469](https://github.com/martinfrancois/seizurecheck/issues/469) settles it.

### Consequences

* Good, because a turned phone video gets the windows, the pattern band, the tiles, the stripe
  directions and the positions of the picture as shown, and a still frame stands upright.
* Good, because no sample value changes: every shown pixel is a stored pixel.
* Bad, because the turned frame is a copy, and in 4:4:4 where the file stores 4:2:0: a frame of
  1920 by 1080 takes 12.4 MB at 16 bits a sample instead of 6.2 MB. Only a file that asks for a
  turn pays it.
* Bad, because a display orientation that an H.264 or HEVC stream states in its pictures, not in
  its container, is not read. [What a pass does not cover](../what-a-pass-does-not-cover.md)
  names it.

### Confirmation

`each_turn_and_mirror_gives_the_frames_the_ffmpeg_program_shows` in
`crates/seizurecheck-decode/tests/decode/orientation.rs`,
`each_matrix_the_ffmpeg_program_writes_is_read_as_the_program_shows_it` and
`a_matrix_that_does_more_than_move_whole_pixels_is_a_distortion` in
`crates/seizurecheck-decode/src/orientation.rs`,
`a_portrait_flash_stored_on_its_side_is_judged_as_upright`,
`a_portrait_flash_seen_close_stored_on_its_side_is_judged_as_upright`,
`portrait_fine_stripes_stored_on_their_side_are_judged_as_upright`,
`portrait_coarse_stripes_stored_on_their_side_are_judged_as_upright` and
`the_interpretation_of_a_turned_file_says_how_the_picture_is_turned` in
`crates/seizurecheck-cli/tests/reports.rs`, and
`a_file_that_asks_for_a_turn_by_45_degrees_gets_no_verdict` and
`a_file_that_asks_for_a_turn_by_89_6_degrees_gets_no_verdict` in
`crates/seizurecheck-cli/tests/cli.rs`.

## Pros and Cons of the Options

### Turn and mirror the frames as the file asks, with the chroma repeated to every pixel first

Each frame is copied into a new one of the shown width and height, in 4:4:4, before the
analysis and before the still frames are drawn.

* Good, because nothing after the decoder needs to know about the turn.
* Good, because it is exact for every chroma layout and every size.
* Bad, because it costs a copy of every frame of a turned file.

### Turn and mirror each plane in its own subsampling

Each plane is turned on its own, as FFmpeg's `transpose` filter does for layouts with the same
subsampling across and down, and 4:2:2 becomes 4:4:0.

* Good, because the frames stay as small as stored.
* Bad, because 4:1:1 turned has no layout in the core's frame, and FFmpeg's `transpose` filter
  takes only layouts with the same subsampling across and down.
* Bad, because a mirror of an odd width or height moves a chroma sample by one pixel against
  luma, which changes the colour of pixels at the edge.

### Take the window and pattern sizes from the shape as shown, and keep the frames as stored

The analysis gets the stored frames and a flag, and swaps the width and height wherever it works
out a size: the WCAG and Trace windows, the fine-pattern admission, the balance boxes, the band
and the tiles, with the WCAG window turned back onto the stored frame.

* Good, because it costs no copy.
* Bad, because five places would have to follow the flag, and a new one would be easy to miss.
* Bad, because the tiles and boxes are laid from the stored top left corner, which is another
  corner of the picture as shown, so the pattern areas of a turned file could still differ from
  the upright one.
* Bad, because the report's positions and the stills would still have to be turned.

### Keep ADR 0081 and document the difference

The analysis goes on with the stored picture, and the limits page names the turn.

* Good, because it costs nothing.
* Bad, because it keeps the wrong verdicts measured above, the missed hazard among them, on video
  that phones make every day.

## More Information

The reading of the matrix was taken from `fftools/ffmpeg_filter.c` of FFmpeg's development
branch (9.1, December 2026). The fixtures check it against the `ffmpeg` program 8.1.3 of the
fixture script. That program reads the matrix from each decoded picture, which also carries a
display orientation the stream states, and seizurecheck reads only the one of the container
([issue 609](https://github.com/martinfrancois/seizurecheck/issues/609)).
[HardingFPA Desktop](https://www.hardingfpa.com/hardingfpa-for-broadcast/broadcast-industry/hardingfpa-desktop/)
also turns vertical video before it analyses it.
