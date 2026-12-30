# Design

## Context

`read_mp4_boxes` passed over every error in the boxes of a cut file, so that the message named the cut once every frame
was read. A time range can end before that.

## Goals / Non-Goals

No time range is measured on other pictures or colours than the file shows. Damage after the range still takes no
verdict away.

## Decisions

- An error in reading the boxes stops the opening of a cut file too, as damage that names the box and the cut.
- In a fragmented file, the search for a negative composition offset goes on behind a box that does not fit and reads
  every `moof` box there.

ADR 0735 has the options and the reasons.

## Risks / Trade-offs

A cut file loses the verdict for a range before the cut also where the unreadable box would have changed nothing.
