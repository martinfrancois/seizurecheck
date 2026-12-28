# Proposal

## Why

[Issue 1176](https://github.com/martinfrancois/seizurecheck/issues/1176): NHK/JBA passed a pulsing
pattern when it was checked together with ITU-R BT.1702-3, and failed it alone. The light stripes
went up and then down to a level of 160 cd/m² or more. NHK/JBA counts that last step and ITU-R
doesn't.

## What Changes

- The tiles beside a pulsing stripe learn of its pulse in the frame where NHK/JBA counts it, also
  when that is the frame in which NHK/JBA stops sharing the record of the motion with ITU-R.
- A pattern that ends with such a frame fails NHK/JBA. One that stays fails a frame earlier.
- NHK/JBA no longer takes over the mark of a pulse that only ITU-R counts. A pattern that failed it
  through that mark alone passes, as it does when NHK/JBA is checked by itself. This follows
  seizurecheck's own specification, which wants the same result alone and together. It is no clause
  of the guideline. ITU-R BT.1702-3 still fails the pattern.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis`: the requirement on stripes that pulse gains two scenarios for a last
  step that only one of the two rule sets counts.

## Impact

`pattern::motion` and `pattern::detector` in `crates/seizurecheck-core`. It can change results of
NHK/JBA where it was checked together with ITU-R BT.1702-3. Its analysis version covers this
change, because no release has it yet.
