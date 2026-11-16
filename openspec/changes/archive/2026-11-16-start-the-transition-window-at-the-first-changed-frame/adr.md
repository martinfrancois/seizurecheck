# Decision review

## Does this change make a lasting decision?

Yes, one. The 66 ms of a transition start at the first frame that shows the change, for luminance
and red, under all six rule sets.

## Decision records of this change

- Added docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md:
  the earlier samples of a transition are the frames at most 66 ms old and the frame before the
  oldest of them, with the measurements on Trace's lists, on cases, on real footage and of the
  cost, and the options not taken.
- Superseded docs/adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md: its new
  extreme stays, its 66 ms are measured from another frame.
- Superseded docs/adr/0064-the-frame-before-is-always-inside-the-lookback.md: the new rule
  covers it.
- Updated the table of docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md, which
  a test ties to the interpretations in the code.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md
- docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md
- docs/adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md
- docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md
