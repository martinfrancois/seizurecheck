# Proposal

## Why

[Issue 205](https://github.com/martinfrancois/seizurecheck/issues/205) reproduces four MPEG-2 encodes of stripes that never move and fail as changing patterns. At every I-frame the samples beside the edges cross the middle between the stripes, and pattern pixels leave the frame map for a frame and return. Broadcast video is compressed, so a stationary fine pattern in it is held against the lower limit of a changing one.

## What Changes

- Measure, per tile and its surroundings of 9 by 9 tiles, how far the sums of grey code values around the edges say the stripes moved over the turn memory, and how much the difference between light and dark stripes changed.
- Leave a turn out of the class of a stationary tile where that measurement shows its edges in place and the window of no edge shows a jump.
- Leave returned pixels out where it also shows the difference between light and dark unchanged.
- Raise the analysis versions of the four rule sets with a pattern rule.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `pattern-analysis` narrows two requirements: when a tile is changing by a turn, and when a short absence makes a flashing pattern.

## Impact

The four encodes pass under the four rule sets. The encodes whose stripes move by an eighth of a pixel keep their failures. The change only turns changing tiles into stationary ones, so neither area limit fails a video that passed, except where a reading that measures stationary area only over stationary tiles adds some (ADR 0283, ADR 0285). A full-frame fine pattern takes about 16% longer to analyse. The recorded results on real footage name the analysis versions before this change.
