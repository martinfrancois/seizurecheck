# Proposal

## Why

[Issue 918](https://github.com/martinfrancois/seizurecheck/issues/918): at a width that is not a
multiple of 64, a batch could say that a failure rests on `runs-in-a-half-open-second` although the
run that reading is about had left the counting window. The result then passed under the lenient
readings, and the verdict line named that reading. Analysed one at a time, the same frames gave
neither.

## What Changes

- A batch takes a run after a pause into account only while it is in the window, at every width.
- No verdict changes. What a failure rests on and the verdict under the lenient readings can.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the requirement on what removes a failure gains a scenario for such a run.

## Impact

`flash::counting` in `crates/seizurecheck-core`. It can change what a failure of ISO 9241-391, ITU-R
BT.1702-3, Ofcom or NHK/JBA rests on. The analysis versions of these rule sets cover this change,
because no release has them yet.
