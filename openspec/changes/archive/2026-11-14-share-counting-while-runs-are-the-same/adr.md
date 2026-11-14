# Decision review

## Does this change make a lasting decision?

Yes. It decides when two rule sets share one counting stage, and why that changes no result.

## Decision records of this change

- Added docs/adr/0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md: a stand-in
  stage until a run can merge, and one ring for the highest limit.

## Records in force that this change relies on

- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md: rule sets with equal parameters share
  their stages.
- docs/adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md: how a ring holds its
  runs.
- docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md: when a run merges.
