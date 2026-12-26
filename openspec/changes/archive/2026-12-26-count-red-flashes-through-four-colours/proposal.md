# Proposal

## Why

[Issue 374](https://github.com/martinfrancois/seizurecheck/issues/374): a red flash that goes from a red
over a magenta, a second red and a yellow back to the first red passes at 3.75 cycles a second. The first
red and the yellow are far enough apart to be a red flash, but the count forgets the first red at the
second one.

## What Changes

- WCAG 2.3.1, ITU-R BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA count red transitions between turning
  points of the red share a second time. This unbroken reading keeps a turning point through a
  reversal that is no red transition. The larger count decides.
- Flashes through more than two colours that passed for this reason fail. No video passes that failed
  before.
- The Trace Center 2024 proposal doesn't change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `wcag-2-3-1`: the requirement on red transitions between turning points states the unbroken reading,
  and its scenario for a cycle whose share turns four times turns from a pass to a fail.
- `flash-analysis`: the requirement on the red transitions of the broadcast rule sets gains the same
  cycle.

## Impact

The tracker of the red share in `flash::red`, the synchronized count and the deferred red check in
`analysis`, the texts of the interpretations `red-transitions-run-between-turning-points` and
`red-transition-within-66-ms` in reports, and the page of what a pass does not cover. The analysis
versions of the five rule sets rise.
