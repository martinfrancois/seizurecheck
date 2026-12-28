# Design

## Context

One scan reads the columns and the diagonals for two rules. NHK/JBA counts a step of 20 cd/m² at any
level and ITU-R BT.1702-3 only below 160 cd/m². A line keeps one pair of bounds, the lowest and the
highest level since its last edge, until an edge counts for NHK/JBA only. From there on, it keeps
bounds for each rule.

The scan reads eight samples of a line at a time. When the two rules still agreed at the first of
the eight, the loop over them looked only at samples where the bounds of NHK/JBA give an edge. After
the rules parted inside the eight, that skipped the edges that only ITU-R has. It also left the
skipped samples out of ITU-R's bounds. On stripes that go from 200 over 177 to 159 cd/m², NHK/JBA has
its edge at 177 and ITU-R at 159.

Three scans read lines for two rules. The one with 16-bit levels takes pictures of up to 16,383
pixels a side whose levels all stay below 255 cd/m². It hands the rest of the eight samples to both
rules. The oldest one, which serves small pictures, looks at every sample for both rules once they
have parted. Only the one with exact 32-bit levels had the fault, in both of its loops.

A picture with a level of 255 cd/m² or more takes that scan too, at any size. It is then read for
one rule at a time. The search that reads for two rules serves only video with the ordinary SDR
transfer function and sRGB, and neither reaches 250 cd/m².

## Goals / Non-Goals

Give each rule the edges it finds alone. Leave the scan with 16-bit levels, which nearly all video
takes, as it is.

## Decisions

Both loops take the step for two rules at every sample once the rules have parted. That step looks
at the bounds of both.

Handing the rest of the eight samples over at once, as the scan with 16-bit levels does, was the
alternative. It needs a second way through both loops and saves time only in pictures that seldom
take this scan.

## Risks / Trade-offs

Lines whose rules part take a little longer in this scan.
