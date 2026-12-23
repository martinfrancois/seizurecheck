# Proposal

## Why

[Issue 869](https://github.com/martinfrancois/seizurecheck/issues/869): four strong inversions a
second pass rule 2 of the NHK/JBA guideline when each of them takes longer than 66 ms. The guideline
asks for an abrupt change of a scene change and not of an inversion.

## What Changes

- An inversion that undoes the change of the picture before it counts with the scene changes,
  however long it takes. A scene change keeps the 66 ms.
- The rule set lists the interpretation `an-inversion-counts-however-long-it-takes`, and a failure
  says when it rests on it.
- The analysis version 7 of NHK/JBA covers this change, because no release has it yet. No failure
  turns into a pass.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `nhk-jba-guideline`: rule 2 counts slow inversions.
- `flash-analysis`: a rule for scene changes can read the transitions between turning points for its
  inversions.

## Impact

The stage of scene changes keeps two bits per pixel. The batched analysis hands it the directions of
the strong transitions between turning points, which the relaxed tier already finds.
