# Proposal

## Why

[Issue 865](https://github.com/martinfrancois/seizurecheck/issues/865): AVC-Intra files that carry
parameter sets of their own often state the full range there, although the picture has the narrow range.
seizurecheck followed the statement, so a flash measured smaller than a display shows it and could pass.

## What Changes

- **BREAKING** AVC-Intra whose own parameter set states the full range is measured at the range its
  container states, and at the narrow range where it states none.
- **BREAKING** Such a stream in a container that states the full range too gets no verdict.
- Such a stream in a container that states the narrow range gets a verdict. It got none before.
- Each verdict lists the interpretation `avc-intra-full-range-not-followed`.
- Every other H.264 stream keeps the range it states, High 10 Intra included.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: the range of an AVC-Intra stream that states the full range.
- `command-line`: the interpretation that names it.

## Impact

`crates/seizurecheck-decode` and its fixtures, and the interpretations of `crates/seizurecheck-cli`. The
formats of the reports stay the same.
