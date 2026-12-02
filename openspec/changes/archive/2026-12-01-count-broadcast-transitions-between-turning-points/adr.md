# Decision review

## Does this change make a lasting decision?

Yes. It settles how slow a flash transition may be under ITU-R BT.1702-3, Ofcom Annex 1,
ISO 9241-391 and the NHK/JBA guideline, which issue 181 and ADR 0287 left open, and it narrows
three earlier records.

## Decision records of this change

- Added docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md:
  the four rule sets also count luminance and red flash transitions between turning points
  without a limit of time, apart from the count within 66 ms, and a frame fails when either count
  breaks the limit; the gradual red counts read single pixels, and NHK/JBA scene changes keep the
  66 ms.
- Narrowed docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md
  by ADR 0325: the 66 ms stay for the Trace Center 2024 proposal and NHK/JBA scene changes.
- Narrowed docs/adr/0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md
  by ADR 0325: a time range is read from the start of the file, so a bright pixel before it
  counts.
- Narrowed docs/adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md by
  ADR 0325: the controls change; the dispositions stand.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md
- docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md
- docs/adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md
- docs/adr/0263-disclose-first-member-run-dating.md
- docs/adr/0280-count-synchronized-single-channel-red-excursions.md
- docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md
