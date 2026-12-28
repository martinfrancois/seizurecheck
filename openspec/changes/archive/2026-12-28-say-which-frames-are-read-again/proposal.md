# Proposal

## Why

The requirement on the frames kept while the file is read was split from another one, and lost its rule for a check
without an HTML report. It also said that every frame that isn't kept is read from the file again. The detailed replay
of the patterns hands out frames of pattern failures, so that was too much. No test checked that a flash failure is
read again where the analysis runs without pattern bounds.

## What Changes

- The requirement says again that nothing is kept without an HTML report, and how large a picture is counted.
- A requirement of its own says which frames are read from the file again.
- The program stays as it is.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: which frames of the HTML report are kept and which are read again.

## Impact

None for users. The text and the tests now say what the program does.
