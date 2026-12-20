# Proposal

## Why

A file that states a display gamma of 2.2 (ITU-T H.273 transfer code 4) or 2.8 (code 5) reaches viewers on two displays: a player that follows the tag shows the stated power, and a television shows every SDR signal through the BT.1886 display. seizurecheck measured each code on one of the two (ADR 0332), so a flash that only the other display shows as a transition passed. Issue 494 gives the cases: a file tagged code 4 that flashes between the greys 232 and 255 is a transition on a television and not at 2.2, and one tagged code 5 that flashes between 235 and 255 is a transition at 2.8 and not on a television.

## What Changes

- The decoder takes transfer code 5 as a transfer function of its own, a stated display gamma of 2.8, measured with a 2.8 power under ITU-R, WCAG, the Trace proposal and NHK/JBA and with the curve of Ofcom's voltage table under Ofcom and ISO 9241-391.
- The decoder can give the frames another transfer function than the one the file states, and keeps what the file states.
- The command measures a file that states a display gamma of 2.2 or 2.8 a second time on the BT.1886 display, under the rule sets whose model differs between the two displays. A rule set fails when either measurement fails.
- Each failure and warning of such a rule set names its display (`measured_with`), and the entry lists the second display (`also_measured_with`) and the interpretation `stated-display-gamma-also-on-a-television`, whose lenient reading is evaluated.
- The summary says the file was measured on both displays and names the display of each failure.
- The JSON schema goes to 1.1. The analysis versions of ITU-R (3), WCAG (4), the Trace proposal (3) and NHK/JBA (4) go up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: transfer code 5 is a stated display gamma of 2.8; the frames can be given another transfer function.
- `photometry`: the 2.8 power model and its luminance.
- `flash-analysis`: content that states a display gamma of 2.8 is detected with the critical difference for SDR content.
- `report`: the displays of a rule set's entry and of each failure and warning.
- `command-line`: a file that states a display gamma is measured on a television as well, and the summary says so.
- `itu-r-bt1702`, `wcag-2-3-1`, `trace-2024-proposal`, `nhk-jba-guideline`: content that states a display gamma of 2.8 is measured with that power, and content that states either gamma on a television as well.
- `ofcom-annex-1`, `iso-9241-391`: content that states a display gamma of 2.8 is measured with the curve of Ofcom's voltage table, once.

## Impact

`seizurecheck-core` (`colour.rs`, `photometry.rs`, `photometry/table.rs`, the six rule set files, their interpretations and analysis versions), `seizurecheck-decode` (`colour.rs`, `video_file.rs`), `seizurecheck-report` (the displays of a result, the HTML and brief words, the JSON schema 1.1), `seizurecheck-cli` (`displays.rs`, `run.rs`, the mapping), ADR 0433 with notes in ADR 0332 and ADR 0165, `CONTEXT.md` and the page of what a pass does not cover. No file of the real-footage set and no Trace reference video states code 4 or 5, so their verdicts and digests stay; only the analysis versions recorded beside them change.
