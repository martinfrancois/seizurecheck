# Decision review

## Does this change make a lasting decision?

No. ADR 0407 already settles how red transitions affect the NHK/JBA relaxed tier. The
corrections apply that decision to both red tests and to every frame of a batch.

## Decision records of this change

None.

## Records in force that this change relies on

- `docs/adr/0407-vivid-red-inside-the-flash-area-refuses-the-nhk-jba-relaxed-tier.md`
  narrows the following three records.
- `docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md`
  sets the limits for NHK/JBA.
- `docs/adr/0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md`
  defines the warning for a use of the tier.
- `docs/adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md`
  applies the two red tests independently.
