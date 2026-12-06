## Why

Issue 181 shows a 3.75 Hz triangle between black and 31 cd/m2 passing WCAG because each step falls below the critical difference within 66 ms. WCAG 2.2 defines transitions between adjacent peaks and valleys and does not set this time limit.

## What Changes

* Measure WCAG luminance changes from the preceding turning point, with constant state per pixel.
* Retain the 66 ms interpretation for red transitions and the other rule sets pending their separate decisions.
* Analyse from the beginning for WCAG time ranges so a turning point before the range is retained.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

* `wcag-2-3-1`: luminance transitions between qualifying extrema.
* `flash-analysis`: limit the duration rule to the rule sets that use it.
* `command-line`: retain full preceding context for WCAG time ranges.

## Impact

Core transition detection, WCAG analysis version, result recordings, time-range context and documentation. Addresses the WCAG luminance part of [issue 181](https://github.com/martinfrancois/seizurecheck/issues/181).
