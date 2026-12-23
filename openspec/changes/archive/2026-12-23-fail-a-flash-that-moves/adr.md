# Decision review

## Does this change make a lasting decision?

Yes. It decides how a flash on an object that moves is counted.

## Decision records of this change

- Added `docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md`, which supersedes ADR 0462.

## Records in force that this change relies on

- [ADR 0463](../../../../docs/adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md) warns of a possible
  moving flash. The warning stays for what this count misses.
- [ADR 0045](../../../../docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md) keeps the count per
  pixel.
- [ADR 0157](../../../../docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md) says from when a
  change that goes on counts.
- [ADR 0159](../../../../docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md) keeps
  naming moving flashes as not checked.
- [ADR 0165](../../../../docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md) says how a failure names
  the interpretation it rests on.
