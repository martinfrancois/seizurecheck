# Proposal

## Why

[Issue 622](https://github.com/martinfrancois/seizurecheck/issues/622): at a size shown at of
another shape than the frame, the page stretches the picture, and the figures in cycles per
degree of a pattern failure come from two scales, the direction that holds fewer pixels per CSS
pixel for the nearest distance and the one that holds more for the farthest. They bound the
figure of the stripes' own direction, which seizurecheck does not measure. The HTML report gave
them in the words it uses where they are exact, and the JSON report's field descriptions did not
say it either.

## What Changes

- The HTML report adds to the stripe period of a pattern failure on a stretched picture that
  the figures are bounds: at least the figures from the nearest distance, at most those from the
  farthest.
- The descriptions of `cycles_per_degree` and `cycles_per_degree_from_farthest` in the JSON
  schema say which bound each is on a stretched picture. The values do not change.
- **BREAKING** `Failure::pattern_found_in_words` of the report library takes the viewing
  condition and the video, so that its words can say when the figures are bounds.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: a pattern failure on a picture the page stretches says that its cycles per degree
  are bounds.

## Impact

The HTML report's words and the schema's descriptions. No verdict, value or JSON field changes.
