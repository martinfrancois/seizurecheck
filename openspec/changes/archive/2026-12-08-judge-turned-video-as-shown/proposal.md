## Why

A phone held upright often stores its video as a landscape picture and asks the player, through
the display matrix of the MP4 or MOV file, to turn it by 90 degrees. The decoder handed the
analysis the picture as stored (ADR 0081). The WCAG and Trace windows and the pattern band and
tiles come from the frame's width and height, so the same pictures got other verdicts stored on
their side than stored upright: a flash and fine stripes failed only when turned, and coarse
stripes under a stated screen failed only when upright, a missed hazard
([issue 590](https://github.com/martinfrancois/seizurecheck/issues/590)).

## What Changes

- `PresentedVideo` turns and mirrors every frame as the container's display matrix asks, read as
  the `ffmpeg` program reads it, with subsampled chroma repeated to every pixel first. Its format
  has the shown width and height. `VideoFile` still yields the stored frames.
- `VideoInfo::rotation` becomes `display_matrix`: the turn and mirror the matrix asks for, the
  angle when it is no multiple of 90 degrees, or a distortion when the matrix also stretches,
  slants or turns by a fraction of a degree.
- A file whose matrix asks for another angle or a distortion gets no verdict.
- A verdict of a turned file lists the interpretation `picture-turned-as-the-file-asks`; the pixel
  shape keeps its own interpretation, `pixel-shape-not-applied`.

## Capabilities

### Modified Capabilities

- `decoding`: the file's display matrix is reported and applied.
- `command-line`: the interpretations of a turned picture and of the pixel shape; a turned
  picture gets the verdicts of the same picture stored upright; a turn by an odd angle gets no
  verdict.

## Impact

`seizurecheck-decode` (`orientation.rs`, `presentation.rs`, `info.rs`, `ffi/mod.rs`),
`seizurecheck-cli` (`decoder.rs`, `run.rs`), the fixture script and 25 new fixtures. Verdicts
change only for files with a display matrix; none of the real footage has one. The report of a
file with non-square pixels changes its interpretation's id and words.
