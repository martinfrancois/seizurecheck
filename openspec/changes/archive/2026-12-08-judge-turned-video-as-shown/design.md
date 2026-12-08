## Context

`PresentedVideo` wraps `VideoFile` and hands the analysis its frames, after an optional field
presentation. `VideoInfo` carried the rotation angle as a number that nothing applied.

## Goals / Non-Goals

**Goals:** the analysis, the reports and the still frames of a turned file equal those of the same
pictures stored upright; no sample value changes.

**Non-Goals:** the pixel shape (issue 469); a display orientation a stream states in its pictures.

## Decisions

- The turn happens in `PresentedVideo::next`, after the field presentation, so the windows, the
  band, the tiles, the positions and the stills all follow the shown picture without a change in
  the core. ADR 0365 compares this with taking the sizes from the shown shape.
- `DisplayMatrix::of` takes the rounded angle of `av_display_rotation_get` and the signs of
  entries 0, 3 and 4, as `fftools/ffmpeg_filter.c` does, and gives an `Orientation` of three
  flags: transposed, columns reversed, rows reversed.
- `Orientation::show` repeats subsampled chroma to 4:4:4 (ADR 0056) and moves each sample, so a
  mirror of an odd width moves no chroma against luma.

## Risks / Trade-offs

- A turned frame is a 4:4:4 copy. Only files that ask for a turn pay it.
