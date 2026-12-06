## Why

Two small patches finish flashing in succession within one second. At the end of the second,
WCAG reports their summed area even though the first patch held still throughout the second
burst. [Reproduction and area rule](https://github.com/martinfrancois/seizurecheck/issues/293)

## What Changes

Bound the area of WCAG general and red flashes when the pictures establish that the two bursts
each occupied at most a quarter of the reference field. Retain overlapping out-of-step flashes.

## Capabilities

### Modified Capabilities

- `flash-analysis` qualifies the existing per-pixel area reading.
- `wcag-2-3-1` defines the two-interval bound.

## Impact

WCAG area-qualified transition counts, failures, interpretation text and analysis version change.
