# Design

## Context

For a track with an edit list the decoder searches every fragment for a negative composition offset (ADR 0308). The
search went through all top-level boxes, also in a file without fragments, and any bytes that are no box refused
the file. That search was also the only thing that refused a file with an edit list that was cut in its sound.

## Goals / Non-Goals

Give a complete file its verdict and refuse a cut one. Fragmented files stay as they are.

## Decisions

- Without an `mvex` box, a malformed top-level box ends the search for fragments. Each `moof` box before it is
  still read.
- `mp4::statement` goes through the boxes after the movie box of such a file, and an `mdat` box that does not fit
  makes the file damaged.

ADR 0734 has the options and the reasons.

## Risks / Trade-offs

A file whose `mdat` box states a wrong size past the end of the file is refused, also when every picture is there.
