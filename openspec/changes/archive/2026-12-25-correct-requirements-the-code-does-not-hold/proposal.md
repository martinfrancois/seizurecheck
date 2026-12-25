# Proposal

## Why

Every requirement was compared with the code and its tests before version 1.0.0
([issue 727](https://github.com/martinfrancois/seizurecheck/issues/727)). Two requirements said
something the program does not do. Others left out a case, named no rule set where only some are
meant, or held a rule inside a scenario, where nobody looks for it.

## What Changes

No behaviour changes.

- Flash analysis: HLG content in cinema-white P3 primaries is refused, and only the Trace Center 2024
  proposal passes red changes that go one way within 66 ms.
- Flash analysis: two scenarios say which rule sets fail, and the SDR critical difference also holds
  for a PNG that states a gamma.
- Flash analysis: a scenario for stripes of three pixels in 720p at the default viewing condition.
- Pattern analysis: a scenario gets a title that agrees with its text.
- Photometry and decoding: the rules for FCC and YCgCo content become requirements of their own.
- Decoding: the error for zeros in place of the last slice is given as it reads.
- Report: the outline of a still frame can also be the window the area was measured in, and one
  requirement no longer names a version of the report's schema.
- Report and command line: the default viewing distances cite ADR 0431 too.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: five requirements.
- `pattern-analysis`: the title of one scenario.
- `photometry`: one requirement becomes two.
- `decoding`: two requirements, and a new one for FCC and YCgCo without primaries.
- `report`: three requirements.
- `command-line`: one citation.

## Impact

Specifications, and tests for scenarios that no test held.
