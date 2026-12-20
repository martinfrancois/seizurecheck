## Why

Without a stated viewing condition the pattern band took its fine end from 3.2 picture heights,
the design viewing distance of ITU-R BT.500-15 for a 1920 x 1080 picture. ITU-R BT.500-13, the
source of the coarse end, has viewers of the largest home screens at 3 picture heights. From
there stripes of 3.06 to 3.26 pixels a pair at 1920 x 1080 are inside the band, and they passed
by default (issue 519).

## What Changes

- Without a stated viewing condition the band takes its fine end from 3 picture heights. At
  1920 x 1080 it reaches from 3.06 to 413.8 pixels a pair.
- A size shown at takes its fine end from 3,240 CSS pixels.
- A stated viewing condition keeps its one distance.
- The report names 3 to 9 picture heights, and a pattern failure gives its cycles per degree
  from 3 picture heights.
- The analysis versions of ITU-R, Ofcom and ISO go from 2 to 3 and that of NHK/JBA from 3 to 4.
  The pinned digests and the synthetic set's expectations for `band-period-3` and
  `hd720-period-2` move.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: the default band's fine end comes from 3 picture heights.
- `report`: the default viewing condition records 3 picture heights, and a size shown at 3,240
  CSS pixels.
- `command-line`: the summary names 3–9 screen heights, and 3,240–9,720 CSS pixels for a size
  shown at.
- `viewing-condition`: a size shown at takes its fine end from 3,240 CSS pixels.

## Impact

`crates/seizurecheck-core` (the viewing distance constant, the band, the interpretations, the
rule sets' analysis versions), the CLI's help, the report tests and example reports, the
synthetic pattern set, the pattern model, ADR 0339, ADR 0370, ADR 0165 and the user pages that
give the default's distances.
