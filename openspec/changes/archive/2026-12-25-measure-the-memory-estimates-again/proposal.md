# Proposal

## Why

[Issue 54](https://github.com/martinfrancois/seizurecheck/issues/54) and the smaller flash maps took
memory away from video that flashes over the frame. The second estimate for all six rule sets still
counts it, and warns where the analysis fits. The one for the Trace proposal alone is too low
([ADR 0574](../../../../docs/adr/0574-the-memory-estimates-count-the-other-fields-of-a-stated-screen.md)).

## What Changes

- Under all six rule sets, by default and at up to 60 frames per second, the second estimate falls from
  3.7 to 3.3 GB at 1920 by 1080 and from 14.0 to 12.5 GB at 3840 by 2160, so fewer files draw the
  warning. The first falls from 9.8 to 9.6 GB at 3840 by 2160.
- The second estimate for ISO 9241-391, NHK/JBA or the Trace proposal alone rises. For the Trace proposal
  that is 0.07 GB at 1920 by 1080 by default, 0.26 on a stated screen and 0.54 for a range of
  distances. Its first estimate rises too, by 0.04, 0.17 and 0.35 GB.
- Each frame per second above 60 adds 4 bytes per pixel and rule set to the second estimate, at most 13,
  in place of 10 for any selection. So one rule set alone draws the warning later there, and all six
  earlier from 122 frames per second on.
- The pass that uses spare memory starts from less available memory under all six rule sets at up to 60
  frames per second, by default and on a stated screen.
- No verdict changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`: three scenarios of the memory warning take the new figures.

## Impact

`crates/seizurecheck-cli/src/memory.rs`, the README and the pages on what the command reads and writes.
