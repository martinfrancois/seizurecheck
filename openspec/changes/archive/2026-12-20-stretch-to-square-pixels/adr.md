# Decision review

## Does this change make a lasting decision?

Yes. It decides how the analysis applies a pixel shape that is not square, how it reads that
shape, and that a far shape gets no verdict.

## Decision records of this change

- Added `docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md`,
  which narrows ADR 0081.

## Records in force that this change relies on

- ADR 0365 turns and mirrors the picture by moving whole pixels.
- ADR 0095 and ADR 0339 set the pattern band and its default viewing distances.
