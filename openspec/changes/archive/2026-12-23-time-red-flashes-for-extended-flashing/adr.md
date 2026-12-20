# Decision review

## Does this change make a lasting decision?

Yes. It decides that red flashes count toward the extended-flashing warning, apart from luminance
flashes.

## Decision records of this change

- Added `docs/adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md`, which
  narrows ADR 0051 and ADR 0334.

## Records in force that this change relies on

- ADR 0035 makes extended flashing a warning that never changes a verdict.
- ADR 0149 and ADR 0214 time the warning on whole frames.
- ADR 0334 gives the red rule a second red test, whose state joins the first.
