# Design

## Context

The second count starts a few seconds before the failure. The rule sets that count between turning points can
depend on older frames, so a few pixels come out otherwise than in the check.

## Goals / Non-Goals

The reader sees the marked pixels although a few differ, and is told so. Exact marks are not a goal: they need the
pixels to be kept while the analysis runs, or a count from the start of the video.

## Decisions

`Marker::finish` says for each failure whether the pixels are marked, too far from the analysis, or missing. The
report gets both flash areas and words the caption or the reason. The flash area is the largest reading, so the
smaller reading is compared too, and the marked pixels are counted inside the rectangle of each reading: a lost part
of the picture must not go unseen. ADR 0676 has the bound and the options that lost.

## Risks / Trade-offs

A white pixel can be one the check did not count. The caption says which count the pixels come from.
