# Decision review

## Does this change make a lasting decision?

Yes. It decides how a window covers a 10 degree field that does not cover whole pixels, and what
the area limit is a share of.

## Decision records of this change

- Added `docs/adr/0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md`, which narrows
  ADR 0049 and ADR 0370.

## Records in force that this change relies on

- [ADR 0049](../../../../docs/adr/0049-flash-area-windows-scale-with-the-frame.md) scales the
  windows with the frame and tests them at every position.
- [ADR 0367](../../../../docs/adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md)
  sets the fields on a stated screen.
- [ADR 0370](../../../../docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md)
  sets the fields at a size shown at.
- [ADR 0032](../../../../docs/adr/0032-tool-version-and-analysis-version-per-standard.md) raises
  the analysis versions.
