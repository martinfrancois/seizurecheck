# Show a Trace failure's display focus

## Why

[Issue 39](https://github.com/martinfrancois/seizurecheck/issues/39) remains unresolved when
widely separated failing pixels make the HTML outline cover most of the frame. JSON also
has no place for a useful display location. The core already records the full bounds.

## What changes

Add a display focus for reported Trace failures: the densest window of pixels exceeding
the transition-count limit at the first reported failing frame. JSON carries its rectangle
and HTML outlines it on that frame. The area, count, verdict and existing bounds do not change.

## Capabilities

### Modified capabilities

- `trace-2024-proposal`: choose a deterministic display focus for reported failures.
- `report`: serialize the optional focus and use it on the first-frame still.

## Impact

Core failure metadata, CLI mapping, report schema 2.8, examples, tests and documentation.
No decoder change, new stored frame history or change in analysis versions.
