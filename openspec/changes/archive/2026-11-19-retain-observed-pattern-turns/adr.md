# Decision review

## Does this change make a lasting decision?

Yes. Extra observed-turn lifetime and its continuity relation change an interpretation of
changing patterns. They need an explicit record before adoption.

## Decision records of this change

- `docs/adr/0269-retain-observed-turns-only-while-their-support-corresponds.md` records the
  bounded lifetime, geometric association, measured trade-offs and limits.
- ADR 0167 is narrowed only for eligible instantaneous turns. Aggregate and pulse behavior
  stays in force.

## Records in force that this change relies on

- `docs/adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md`
- `docs/adr/0220-a-tile-turns-when-the-way-its-edges-went-over-the-window-turns.md`
- `docs/adr/0239-follow-pulsing-stripes-two-samples.md`
- `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`
