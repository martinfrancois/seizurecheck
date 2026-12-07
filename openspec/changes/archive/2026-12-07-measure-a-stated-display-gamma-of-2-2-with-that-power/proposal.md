# Proposal

## Why

A file that states a display gamma of 2.2 is measured on the BT.1886 display, a 2.4 power, under ITU-R, WCAG, the Trace proposal and NHK/JBA. FFmpeg gives that tag, transfer code 4 of ITU-T H.273, to a PNG whose `gAMA` chunk states 1 / 2.2. An animated PNG that flashes between black and the grey 94 five times a second passes those four rule sets with the chunk and fails all six without it or with an `sRGB` chunk (issue 420): the grey is 18.2 cd/m2 on a 2.4 power and 22.3 cd/m2 on the display the file states.

## What Changes

- The decoder takes transfer code 4 as a transfer function of its own, a stated display gamma of 2.2. The gamma 2.8 of code 5 stays SDR video.
- Under ITU-R, WCAG, the Trace proposal and NHK/JBA such content is measured with a 2.2 power, white at 200 cd/m2 and black at 0. Under Ofcom and ISO 9241-391 it keeps the curve fitted to Ofcom's voltage table, so their verdicts do not move.
- The report names the transfer function `bt470m` and the curve `gamma22`, and the verdict lists the interpretation behind the model.
- The numbers stay at schema 1.0 and analysis version 1 (ADR 0329).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `photometry`: a third kind of SDR content with a model of its own, and its luminance.
- `flash-analysis`: such content is detected with the critical difference for SDR content.
- `decoding`: transfer code 4 is taken as a stated display gamma of 2.2, code 5 as SDR video.
- `report`: the photometric model of a verdict can be the 2.2 power.
- `itu-r-bt1702`, `wcag-2-3-1`, `trace-2024-proposal`, `nhk-jba-guideline`: content that states a display gamma of 2.2 is measured with that power.
- `ofcom-annex-1`, `iso-9241-391`: such content is measured with the curve of Ofcom's voltage table.

## Impact

`seizurecheck-core` (`colour.rs`, `photometry.rs`, `photometry/table.rs`, the six rule set files and their interpretations), `seizurecheck-decode` (`colour.rs`, one pinned fixture digest), `seizurecheck-report` (the curve of the photometric model, the JSON schema), `seizurecheck-cli` (the mapping), ADR 0332 with notes in ADR 0042, ADR 0075 and ADR 0165, the analysis model and the page of what a pass does not cover. No file of the real-footage set states code 4 or 5.
