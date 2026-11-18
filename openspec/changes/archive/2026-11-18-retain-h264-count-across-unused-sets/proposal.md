## Why

An unused H.264 PPS clears the reader's preceding frame number. Inserting a valid PPS before
the known 3-to-5 gap in the generated missing-frame fixture lets that damaged file decode to
EOF. Parameter-set receipt does not establish a change to the frame numbers of actual slices.

## What Changes

Retain the count across parameter-set updates and compare the width and gaps flag resolved by
each slice with the preceding count. Preserve IDR, unreadable-slice and 0/1 restart handling.
Add generated complete-file regression and valid-file control, plus packet-level boundaries.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: restart H.264 counts when active number properties change, not on unused sets.

## Impact

The H.264 reader, decoder tests, fixture generator/digests and decoding documentation change.
The four remaining parsing differences of issue 27 are outside this change. No analysis rule,
analysis version, dependency pin or reference verdict changes.
