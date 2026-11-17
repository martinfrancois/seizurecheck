# Decision review

## Does this change make a lasting decision?

Yes, one. NHK/JBA gives PQ and HLG content its numbers for SDR content unless a pixel goes above
200 cd/m2, and the analysis finds out in one pass by measuring with both sets of numbers.

## Decision records of this change

- Added docs/adr/0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md: the
  numbers for dim PQ and HLG content, one pixel as a region, the one-pass measurement with both
  sets of numbers, and the options of a second pass and of one combined test.
- Narrowed docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md: the
  reading for HDR content applies once a pixel goes above 200 cd/m2.
- Updated docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md: the row of
  `hdr-reading-for-pq-and-hlg-content` in its table.

## Records in force that this change relies on

- docs/adr/0015-four-step-procedure-for-interpretations.md
- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0054-one-pass-core-with-rule-sets-as-data.md
- docs/adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md
- docs/adr/0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md
