# Proposal

## Why

A hand check of 20 requirements against the code found four that say less than the code does, or
say it wrongly, and two that cite the wrong decision record
([issue 549](https://github.com/martinfrancois/seizurecheck/issues/549)). A reader who takes the
specifications as the description of seizurecheck is misled at each of them.

## What Changes

No behaviour changes.

- Decoding: the message about colour tags is given as it reads, and the backdrop of transparent
  pictures is named as the one exception to unchanged code values.
- Decoding: the frame-number check reads its own parameter sets, and the two records that name
  where they differ from the decoding library's are cited.
- Flash analysis: a red change 66.7 ms after its first frame has no transition under the Trace
  Center 2024 proposal only.
- Pattern analysis: the requirement on held textured stripes says what a user can observe in place
  of the names of internal stages.
- The half-open second also cites ADR 0044, and the window larger than the frame cites ADR 0070 in
  place of ADR 0049.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: two requirements state the message, the exception and the source of the parameter
  sets.
- `flash-analysis`: two scenarios name the rule set they hold for, and one citation is added.
- `pattern-analysis`: one requirement is worded without internal names.
- `viewing-condition`: one citation is corrected.

## Impact

Three tests of the pattern analysis assert more than before, and ADR 0123 gets its stage counts
corrected.
