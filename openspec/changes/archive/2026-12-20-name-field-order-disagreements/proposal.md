## Why

Some MOV and MXF files tell players to show the two fields of a frame in the
other order than the one the decoder flags on each picture. Reversing each pair changes
which flashes a player shows. A report that omits this conflict leaves the
reader unaware of the other order. See
[issue 618](https://github.com/martinfrancois/seizurecheck/issues/618).

## What changes

Keep the field measurement in decoder order. When the container explicitly
asks for the other order, name both orders in the list of unchecked flashes.

## Capabilities

### New capabilities

None.

### Modified capabilities

- `report` names the unchecked order in the summary, JSON and HTML.
- `command-line`: the summary's "Not checked" value names the same order, and ends with the
  sentence that a pass says nothing about what it lists.

## Impact

The decoder retains the container order before stream probing. The command
compares it with the order actually measured. The report schema and verdicts
stay the same.
