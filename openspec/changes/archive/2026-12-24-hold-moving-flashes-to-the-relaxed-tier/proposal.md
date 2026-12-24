# Proposal

## Why

[Issue 859](https://github.com/martinfrancois/seizurecheck/issues/859): under the NHK/JBA guideline, the count of a
flash that moves allows ten changes a second, the limit of the relaxed tier, and asks for none of the tier's other
conditions. A flash between black and white over 30% of the frame fails at eight changes a second where it stands
still and passes when it moves.

## What Changes

- **BREAKING**: a flash that moves with 7 to 10 changes a second fails the NHK/JBA guideline unless it is gentle, lasts
  no more than 2 seconds and has no vivid red in it.
- One that stays within the relaxed tier passes with the warning of the tier.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the count over the whole frame holds a row of changes against every limit of a relaxed tier.
- `report`: the schema says that one use of the relaxed tier leaves out the area of every luminance flash.
- `nhk-jba-guideline`: rule 1 (3) applies to a flash that moves as to one that stands still.

## Impact

`flash::moving_count` and the analysis paths of `crates/seizurecheck-core`. The analysis version of the NHK/JBA rule set
rises. No other rule set has a relaxed tier.
