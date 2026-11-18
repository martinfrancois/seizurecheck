## Context

A diagonal scan's perpendicular neighbour skips a scan line. At pitch 3 and -23
degrees its displacement crosses 543/1024 of a pixel across the stripes. About 65%
of the strong pixels agree in polarity, below the existing 70% threshold.

## Goals / Non-Goals

Detect the reported fine gratings and retain noise, checkerboard, area and dot-row
controls. The coherence share stays at seven tenths.

## Decisions

Accumulate three agreement counts per tile. One uses the ordinary neighbour, including
the verified-dot-row fallback. For diagonal chains with measured periods below four
pixels, the other two use a horizontal or vertical step to an adjacent diagonal line.
All other chains use their ordinary neighbour in all counts. A tile passes when one consistent choice
reaches the existing share. ADR 0247 records the choice.

## Risks / Trade-offs

Checking two extra neighbours costs work on diagonal chains. The synthetic set and
existing warnings check texture exclusions. Applying the extra choices to coarse chains
falsely failed grey noise in 12-pixel cells. The four-pixel bound follows from the two-line
step crossing too much of a fine stripe. The choice must be made from counts over the tile,
since choosing whichever neighbour agrees at each pixel admits noise.

## Migration Plan

Share versions 26/25 with the pending dot-row and pulse corrections. Archive the spec
after focused validation. The coordinator runs whole-change native review and full CI.

## Open Questions

None. The bounded choice passed all 118 cases of the existing synthetic set.
