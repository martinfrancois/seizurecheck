# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added docs/adr/0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md: a pixel follows
  the level of its own stripe and a tile is changing when the steps of those levels one way and
  back within 0.5 s reach half of its pattern pixels, why not the level of a neighbourhood, and the
  scenes, still patterns and attack scenes it was measured on.

## Records in force that this change relies on

- docs/adr/0032-tool-version-and-analysis-version-per-standard.md
- docs/adr/0100-pattern-motion-classes-from-polarity-flips.md
- docs/adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md
- docs/adr/0207-an-edge-lies-at-the-middle-between-its-two-stripes.md
