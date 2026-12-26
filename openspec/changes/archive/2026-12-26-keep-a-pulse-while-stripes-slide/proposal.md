# Proposal

## Why

Stripes that pulse fail as a changing pattern while they stay in place. In
[issue 1077](https://github.com/martinfrancois/seizurecheck/issues/1077) the same stripes slide
three pixels a frame and pass when they are narrower than their gaps, when two widths take turns,
or after ordinary lossy encoding. The match of
[ADR 0455](../../../../docs/adr/0455-count-a-displayed-pulse-during-a-pan.md) needs stripes as wide
as their gaps and exactly equal levels.

## What Changes

- The neighbours of a sliding stripe are the light or dark stripes that really lie next to it,
  whatever the widths.
- Their levels may differ by less than half the critical difference.
- A pulse does not count while a stripe nearby still shows the level from before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis` keeps the pulse of more stripes that slide.

## Impact

A video that passed ITU-R BT.1702-3, Ofcom, ISO 9241-391 or NHK/JBA can now fail it for a changing
pattern. The report and the limits on area and duration stay the same. The analysis versions of
the four rule sets rose for this release already.
