# Proposal

## Why

The stripe check could find a stripe edge between two levels that are a little less than the critical
difference apart, for example 19.999 cd/m2. It took the place of the real first edge of a row, column
or diagonal. In one film, a warning under ITU-R BT.1702-3 and NHK/JBA so stated an area of 641,126
pixels where 641,317 are right.

## What Changes

The exact luminance decides every time two levels look just the critical difference apart in 16 bits.
The specification states that case. The analysis versions of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and
NHK/JBA go up by one, because an area and with it a verdict can change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis` names levels just under the critical difference among the cases of its first
  requirement.

## Impact

The change affects the search for stripes on 16-bit levels in the core. The command, the options and
the report's format stay the same.
