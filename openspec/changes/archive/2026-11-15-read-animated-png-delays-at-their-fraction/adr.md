# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md: the
  decoder reads the delays of an APNG file itself, checks them against FFmpeg's times and gives
  the frames the exact times, or keeps FFmpeg's times with an interpretation when no 32-bit time
  base holds them.

## Records in force that this change relies on

- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md
- docs/adr/0078-animated-images-are-analysed-as-loops.md
- docs/adr/0109-command-tests-write-animated-png-inputs.md
- docs/adr/0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md
