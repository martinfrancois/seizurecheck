# Red distances are compared on the exact fractions

## Why

A red transition needs two colours more than 0.2 apart on the CIE 1976 u'v' diagram (0.2 or more
under the Trace Center 2024 proposal). The analysis rounded u' and v' to 1/65,536 before it
compared the distance, which moves a distance by up to about 0.000022. Pairs just over 0.2 then
count as under it, and their red flashes pass where the text fails them
([issue 173](https://github.com/martinfrancois/seizurecheck/issues/173)): (210, 25, 29) and
(173, 105, 144) of 8-bit BT.709 video on a BT.1886 display, and (129, 16, 16) and (111, 63, 92) on
Ofcom's table. The test pair of PQ content that was meant to sit under 0.2, (600, 300, 300) and
(554, 460, 408), is 0.2000082 apart. martinfrancois decided the issue for the strict side.

## What Changes

- **BREAKING** A chromaticity distance is compared on the exact fractions `4X / (X + 15Y + 3Z)` and
  `9Y / (X + 15Y + 3Z)` of the integer tristimulus values, cross-multiplied in 256 bits. Pairs
  just over the limit that the rounding put under it become red transitions, and pairs just
  under it that the rounding put over it stop being ones.
- u' and v' rounded to 1/65,536 stay in `PixelPhotometry` for reading. No comparison uses them.
- `ChromaticityDistance` takes 16-bit terms, and `Photometer::chromaticity` gives the exact
  fractions. The public `Chromaticity::distance_squared` and `ChromaticityDistance::is_reached`
  go.
- The PQ test pairs at 0.2 become (544, 457, 311), 0.20000012 away, and (552, 466, 211),
  0.19999989 away.
- The analysis version of every rule set rises.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `photometry`: the exact distance between two chromaticities.
- `flash-analysis`: how chromaticity distances are compared, the integers that decide a verdict,
  the PQ pairs at 0.2.
- `itu-r-bt1702`, `ofcom-annex-1`, `iso-9241-391`, `wcag-2-3-1`, `trace-2024-proposal`: the red
  distance requirement, its scenarios at 0.2 and one just over it that rounding would pass.
- `nhk-jba-guideline`: the PQ pairs at 0.2.

## Impact

- `seizurecheck-core`: `photometry.rs` (`ExactChromaticity`, 256-bit helpers), `rule_set.rs`
  (`ChromaticityDistance::separates`), `flash/red.rs`, the analysis versions.
- Verdicts: a red flash between two colours within about 0.000022 of 0.2 can move to the other
  side. No video of Trace's media comes that close (the nearest is 0.2017).
- On the generated content of the tests, the red flash failure of ITU-R BT.1702-3 and of NHK/JBA
  on SDR video of 8 bit, 4:2:0 at 30,000/1,001 frames per second grows by one pixel, from 44,564
  to 44,565 of the frame's 130,893. No verdict there changes.
- Docs: ADR 0210, notes in ADR 0053 and ADR 0068, the analysis model, the page of what a pass
  does not cover.
