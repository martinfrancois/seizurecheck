# Decision review

## Does this change make a lasting decision?

Yes. It settles which colours of a gradual red change WCAG compares, which issue 181 left open,
and it narrows two earlier records.

## Decision records of this change

- Added docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md: a red
  transition also runs between turning points of the red share R/(R + G + B), with no limit of
  time, beside the single-component reading, and a reversal makes a turning point only when it
  is a red transition.
- Narrowed docs/adr/0280-count-synchronized-single-channel-red-excursions.md by ADR 0291: a
  second count runs beside its count, so legs along different components can now fail WCAG.
- Narrowed docs/adr/0252-report-the-retained-wcag-red-trajectory-limits.md by ADR 0291: the
  trajectory decision is settled for paths whose share turns only at their two farthest colours.

## Records in force that this change relies on

- docs/adr/0015-every-interpretation-is-decided-by-a-four-step-procedure.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md
- docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md
- docs/adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md
- docs/adr/0280-count-synchronized-single-channel-red-excursions.md
