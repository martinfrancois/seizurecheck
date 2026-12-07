## Why

Without a stated viewing condition the pattern check turned pixels into degrees for one viewer,
3.2 picture heights from a 1920 x 1080 display (ADR 0022). That is the strict distance for fine
stripes and the lenient one for coarse stripes: at 1920 x 1080 no stripe pair wider than 147.1
pixels counted. A still black and white grating of 180 pixels a pair over the whole frame, 11
pairs, passed ITU-R, Ofcom, ISO and NHK/JBA (issue 428). None of the texts has a band of stripe
widths, and a viewer at 5 picture heights or more has those stripes inside the band.

## What Changes

- Without a stated viewing condition the band takes its fine end from 3.2 picture heights and
  its coarse end from 9, the closest and the longest distance published for television at home.
  At 1920 x 1080 it reaches from 3.26 to 413.8 pixels a pair.
- A stated viewing condition keeps its one distance.
- The report names both default distances, and a pattern failure gives its stripe period in
  cycles per degree from both.
- The interpretation `pattern-default-viewing-distance` reads "3.2 to 9 picture heights" and
  names ADR 0339.
- The analysis versions stay 1 (ADR 0329). The pinned digests and the recorded real-footage
  results move.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: a requirement says which distances the default band comes from.
- `report`: the default viewing condition carries two pattern distances, the warning names both,
  and a pattern failure gives a second figure in cycles per degree.

## Impact

`crates/seizurecheck-core` (band, pattern result, interpretation), `crates/seizurecheck-report`
(model, schema, HTML), `crates/seizurecheck-cli` (mapping), the synthetic pattern set, the
pattern model, ADR 0022, ADR 0095, ADR 0165 and the standards' digests.
