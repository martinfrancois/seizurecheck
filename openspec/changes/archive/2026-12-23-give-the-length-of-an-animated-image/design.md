# Design

## Context

The decoder repeats an animated image and carries its timestamps on over every pass. Only it knows where
the first pass ended.

## Decisions

- `Notes::first_pass_end` of the decoder holds the timestamp at which the second pass starts. Every pass
  is as long as the first, so this one number gives the pass of any time.
- The command's clock turns a timestamp into a time of the report, as it does for frames and timecodes. It
  attaches the pass there, so no place that makes a time can forget it.
- The report crate computes the pass from exact fractions and words it once, for the summary and the HTML
  report.

## Risks

- A program that reads `video.duration` as the analysed length gets another number. The schema version and
  the descriptions of both fields say so.
