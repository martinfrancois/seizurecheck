# Recognize turned rows of dots

## Why

The synthetic set expects four passes for a full frame of stationary dots on a square lattice
turned by 12 degrees. Ofcom Annex 1, paragraphs 5 and 5.1, counts discernible rows of repeated
elements at any orientation. The fixture exceeds the contrast, pair count, time and area limits.
[Issue 246](https://github.com/martinfrancois/seizurecheck/issues/246)

## What Changes

Recognize rows in a full-frame, two-tone square lattice of separated dots between the scan
directions. Judge the rows with the existing pattern rules.

## Capabilities

### Modified Capabilities

- `pattern-analysis` covers the turned lattice and its controls.

## Impact

The four rule sets with a pattern rule need new analysis versions. The video frames and report
format stay the same.
