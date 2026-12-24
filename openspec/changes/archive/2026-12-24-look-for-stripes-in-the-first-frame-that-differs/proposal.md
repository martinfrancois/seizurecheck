# Proposal

## Why

[Issue 943](https://github.com/martinfrancois/seizurecheck/issues/943): bright still stripes that
stay on screen for just over half a second fail the NHK/JBA guideline when it is checked alone.
Checked together with ITU-R BT.1702-3 on several threads they passed. Versions 0.3.0 and 0.4.0
do this too, also with the default choice of all rule sets.

## What Changes

- NHK/JBA finds bright stripes from the first frame that shows them, also together with ITU-R
  BT.1702-3.
- A video that passed only for this reason fails.
- Warnings of NHK/JBA for such patterns start in the right frame.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: the requirement on shared work gains a scenario for bright stripes.

## Impact

The pattern result of NHK/JBA. Its analysis version covers this change, because no release has it
yet.
