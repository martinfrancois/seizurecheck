## Context

The decoder already holds FFmpeg's names for the codec and the container, the stream index and
the field order of each picture, and the analysis counts the frames it measures. The rate is the
hard part: FFmpeg states `r_frame_rate` and `avg_frame_rate`, which differ for many streams, and a
variable-rate file follows neither.

## Goals / Non-goals

Give a frame count and a format a QC operator can match against a delivery spec, in the JSON, the
HTML report and the summary, with the same words in the last two. Timecodes and frame numbers of
failures are issue 408 and not part of this change.

## Decisions

- The frame rate is the first of `r_frame_rate` and the stated rate on whose grid every frame
  read sits, by the test ADR 0206 uses for empty frame slots, and null otherwise. ADR 0430.
- The scan is the field order of the first decoded picture, or mixed when any later picture
  states another, from the counts the decoder keeps.
- `frames` is the analysis's own count. For the field measurement, `source_video.frames` is the
  number of source pictures.
- `Video::in_brief_words` in the report crate writes the summary line, and the HTML report builds
  its two facts from the same helpers.

## Risks / Trade-offs

A variable-rate file shows "no constant frame rate" where FFmpeg states an average. The count of
a time range or a looping image is not the count of the file, which the JSON description says.
The README's demo recordings change by one line and are recorded again.
