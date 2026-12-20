# Decision review

## Does this change make a lasting decision?

Yes. It decides that red flashes count toward the extended-flashing warning, and the share of the
frame over the count limit that also puts a frame near the limit.

## Decision records of this change

- Added `docs/adr/0448-extended-flashing-counts-red-runs-and-small-areas-over-the-count-limit.md`,
  which supersedes ADR 0051.

## Records in force that this change relies on

- ADR 0015 is the procedure the share is chosen by.
- ADR 0035 makes extended flashing a warning that never changes a verdict.
- ADR 0149 and ADR 0214 time the warning on whole frames.
- ADR 0334 gives the red rule a second red test, whose state joins the first.
