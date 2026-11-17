# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md:
  a frame of an animated image whose delay all three browsers show for 100 ms is analysed for
  100 ms, and a loop whose tail would take more than 1,000 passes is refused. It narrows
  ADR 0078 and ADR 0170.

## Records in force that this change relies on

- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0078-animated-images-are-analysed-as-loops.md
- docs/adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md
