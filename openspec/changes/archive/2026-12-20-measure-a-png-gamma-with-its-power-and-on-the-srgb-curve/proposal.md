# Proposal

## Why

A PNG that states a gamma in its `gAMA` chunk reaches two groups of viewers: those that follow the
chunk and show the samples through a power of 1 / gamma, and those that pass over it and show the
sRGB curve. seizurecheck refused every value FFmpeg names no transfer function for (ADR 0346), so
the PNG files FFmpeg 4 and 5 wrote from HD video, with 50,994, and older Macintosh files, with
55,556, got no verdict (issue 521). It measured every value of FFmpeg's code-4 range with a power
of exactly 2.2, so a flash at the stated exponent of 45,554 passed (issue 505).

## What Changes

- **BREAKING** A PNG that states a gamma FFmpeg names no transfer function for gets a verdict in
  place of the refusal of ADR 0346.
- The decoder gives the frames of a PNG that states a gamma the transfer function of that gamma,
  also where FFmpeg tags them code 4 or 5 from the value, and reports FFmpeg's tag beside it. A
  `cICP` chunk that names a transfer function keeps its place before the gamma.
- The photometric model `png_gamma` raises each sample to the power 100,000 over the value of the
  chunk, under all six rule sets.
- The command measures such a file again on the sRGB curve and, where FFmpeg's tag names a display
  gamma, with that gamma and on a television. A rule set fails when any display fails, and each
  failure names its display. The interpretation `stated-png-gamma-also-as-other-viewers-show-it`
  has an evaluated lenient reading, the stated power alone.
- The report names the curve `png_gamma` with the value of the chunk in `stated_gamma`, and the
  colour description the transfer function `png-gamma-` and the gamma. The HTML report and the
  summary give the exponent. The JSON schema goes to 1.1.
- The analysis versions of all six rule sets go up.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: a PNG that states a gamma carries it in place of being refused or read with FFmpeg's
  tag.
- `photometry`: the PNG gamma model and its luminance.
- `report`: the curve `png_gamma` and `stated_gamma`, schema 1.1.
- `command-line`: a PNG that states a gamma is measured with its power and on its other displays.
- `itu-r-bt1702`, `ofcom-annex-1`, `wcag-2-3-1`, `iso-9241-391`, `trace-2024-proposal` and
  `nhk-jba-guideline`: each measures a PNG that states a gamma with its power and on the sRGB
  curve, and lists the interpretation `png-gamma-content-on-a-power-of-its-gamma`.

## Impact

`seizurecheck-core` (`colour.rs`, `photometry.rs`, `photometry/table.rs`, the six rule sets, an
interpretation and the analysis versions), `seizurecheck-decode` (`png.rs`, `ffi/mod.rs`,
`colour.rs`, `info.rs`, `video_file.rs`, three fixtures renamed from `unproven-`),
`seizurecheck-report` (the curve, the field, the words, schema 1.1), `seizurecheck-cli`
(`displays.rs`, `run.rs`, the mapping), ADR 0441 with notes in ADR 0346, ADR 0332 and ADR 0433, a row in the table of ADR 0165,
`CONTEXT.md` and the page of what a pass does not cover. The one PNG of the real-footage set states
no gamma, so its verdicts stay; the recorded analysis versions change.
