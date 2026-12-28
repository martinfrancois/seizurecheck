# Proposal

## Why

The audit before version 1.0.0 ([issue 727](https://github.com/martinfrancois/seizurecheck/issues/727)) compared every
scenario with the code and its tests. In some places the text was older than a decision that changed the behaviour, or
gave a number or a name that the program does not use. The program follows the decision in each of these places.

## What Changes

- WCAG: the two scenarios on gradual red flashes say that ITU-R, Ofcom, ISO and NHK/JBA fail too, as they do since ADR 0325.
  The field in the scenarios on successive bursts has 872 pixels, not 850, as it has since ADR 0444.
- NHK/JBA: a time range long after a pixel above 200 cd/m2 passes without a warning, as the whole video does.
- Trace Center 2024 proposal: two changes are transitions under none of WCAG, ITU-R, Ofcom and ISO. The text said
  "under no other", but the NHK/JBA guideline counts them too.
- Decoding: the command, not the decoder, names the path of a missing file. A gamma of 45,455 has the name of its
  own gamma. A zero coefficient escape is damage before the start codes are compared. A file with a set that FFmpeg
  makes up ends before its first frame.
- Release: the publish job stops for a release that is published already. It does not look for the paragraph.
- Command line: the range after the flashing starts at 4.85 s, after the NHK/JBA failure for scene changes ends at 4.80 s.
- Photometry, patterns and pictures left out: "any SDR model" in place of a number, no mention of a limitation that is
  gone, and "HEVC or VVC" in two titles.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `command-line`, `decoding`, `nhk-jba-guideline`, `pattern-analysis`, `photometry`, `release-archive`, `report`,
  `trace-2024-proposal`, `wcag-2-3-1`: scenarios and titles that did not say what the program does.

## Impact

Text only. No verdict, exit code, message or report changes.
