# Decision review

## Does this change make a lasting decision?

Yes. It exposes the existing WCAG red endpoint policy without choosing an unsupported
replacement, and records why several bounded shortcuts do not preserve colour comparisons.

## Decision records of this change

- Added docs/adr/0252-report-the-retained-wcag-red-trajectory-limits.md: disclose the retained
  detector and state the evidence and measurements still needed for a replacement.

## Records in force that this change relies on

- docs/adr/0015-every-interpretation-is-decided-by-a-four-step-procedure.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md
- docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md
- docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md
- docs/adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md
