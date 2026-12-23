# Proposal

## Why

`docs/reading-the-output.md` says the summary and both reports name each kind of hazard seizurecheck
does not check yet, but the list was empty and a test kept it so. seizurecheck follows no moving
object and does not de-interlace, and a pass says nothing about flashes that need either. The
report also leaves out two readings that a verdict rests on: Ofcom's "9 frames" read as 360 ms
(ADR 0044, superseded by ADR 0157, which keeps the reading), which fails at 30 frames per second what the frame count alone would pass, and ITU-R
Guideline 1's "more than 1/17" against the "1/17 or more" of the note under Figure 3 of Annex 2
(ADR 0052). Step 4 of the [four-step procedure](../../../../docs/adr/0015-four-step-procedure-for-interpretations.md)
asks that a report shows such readings.

## What Changes

- Every report names "flashes on a moving object" as not checked.
- A report of a video with an interlaced frame also names "flashes between the two fields of an
  interlaced frame".
- Every Ofcom verdict lists the interpretation `nine-frames-are-360-ms`, and every ITU-R
  BT.1702-3 verdict lists `guideline-1-decides-the-bright-image-boundary`, each with its record.
- The report spec says what the report does with interpretations per failure today, as ADR 0110
  decided, in place of the per-failure marks that are not built yet. Issue 34 builds those marks
  and will change the requirement again.
- No verdict, failure, area, count or analysis version changes. The result digests pin the list
  of interpretations, so they move; with the two new ones left out of the digested text every
  old digest holds, which is the case ADR 0158 keeps the analysis version for. The JSON field
  `not_checked` keeps its type, so the schema version stays.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: what seizurecheck does not check yet, and the interpretations per failure as built.
- `command-line`: the summary names what is not checked.
- `ofcom-annex-1`: the nine-frame reading is listed on every verdict.
- `itu-r-bt1702`: the bright-image boundary is listed on every verdict.

## Impact

- `seizurecheck-core`: `not_checked` in place of the empty `NOT_CHECKED_YET`, two interpretations in
  the catalogue, the Ofcom and ITU-R rule sets.
- `seizurecheck-cli`: whether a file has interlaced frames, from the decoder's facts and notes.
- `docs/reading-the-output.md`, the ITU-R digest and the analysis model.
- The digest the smoke test pins for the program's report, because the report gains entries.
