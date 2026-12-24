# Proposal

## Why

[Issue 938](https://github.com/martinfrancois/seizurecheck/issues/938): a gradual red change starts
at the last frame that shows the colour before it. When a colour came back and was held, the fast
code for 8-bit video could take the first frame of the hold instead. The change then left the
counting window too early, and a video could pass that should fail.

## What Changes

- A gradual red change starts at the last frame of the colour before it, also when that colour
  came back.
- A video that passed only for this reason fails. No video passes that failed before.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the requirement on the red transitions of the broadcast rule sets gains a
  scenario for a slow change after a held colour.

## Impact

`flash::red` in `crates/seizurecheck-core`. It can change a red result of WCAG 2.3.1, ITU-R
BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA. The analysis versions of these rule sets cover this
change, because no release has them yet.
