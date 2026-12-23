# Proposal

## Why

[Issue 300](https://github.com/martinfrancois/seizurecheck/issues/300) shows a patch over 30% of the frame
that flashes 7.5 times a second. It fails where it stands still and passes when it moves its own width in ten
frames, because no pixel sees enough of its flashes. Every report names such a flash as not checked. No rule
text asks that each change hit the same place, so the frames should fail
([ADR 0462](../../../../docs/adr/0462-a-moving-flash-is-counted-by-linking-changes-that-overlap.md)).

## What Changes

- **BREAKING** Every rule set also counts luminance flashes over the whole frame: changes that follow each other
  in opposite directions count as one row when more than half of each lies in the other, in place or where the
  object has moved to since. A row over the transition limit whose changes are each over the area limit fails.
  Videos with a flash on a moving object that passed now fail.
- **BREAKING** The library's `Limit` and the JSON report's limits gain the limit for flashes that move,
  `moving_flashes`.
- Such a failure rests on a new interpretation, `a-flash-that-moves-counts`.
- The warning of a possible flash on a moving object stays for what this count misses. A failure takes its place
  where the count finds the flash.
- Reports keep naming flashes on a moving object as not checked, because some still pass. The documented limit
  says which.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the count over the whole frame, the limit a failure names, the reading it rests on
  and what is left for the warning.
- `report`: the limit in the JSON report and in words, and what every report names as not checked.
- `command-line`: what the summary names as not checked.

## Impact

`crates/seizurecheck-core` (a new stage after the transitions, in every path of the analysis), the report crate's
limits, the command's mapping, the JSON schema, the documentation of moving flashes and the pinned digests that
hold a report's list of interpretations.
