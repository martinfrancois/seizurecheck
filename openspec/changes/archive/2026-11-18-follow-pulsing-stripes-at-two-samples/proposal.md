# Proposal

## Why

Light stripes two pixels wide that pulse in place pass over 30.6% of a 1080p frame. The same
happens when stripes of period 20 pulse while moving two pixels per frame. Both cases need
the changing-pattern limit of 25% under the existing interpretation.
[Issue 234](https://github.com/martinfrancois/seizurecheck/issues/234)

## What changes

- Give a stripe two samples wide the mean of both samples when their difference does not reach
  the rule set's critical difference.
- Let a pulse track follow a unique two-sample shift along the primary scan line.
- Check both cases through the analysis API. Keep unpulsed motion passing, including the
  one-pixel-soft-edge drift.

## Capabilities

### Modified capabilities

- `pattern-analysis`: which stripe level and previous track the pulse check reads.

## Impact

The motion stage keeps a second track plane so that each band can read the previous frame.
Analysis versions and pinned results are part of the integrated pattern change.
