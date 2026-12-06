# Proposal

## Why

Rule 3 of the NHK/JBA guideline asks that regular patterns not take up most of the screen. The
pattern check judges ITU-R BT.1702-3, Ofcom and ISO 9241-391, and the NHK/JBA rule set came to
`main` while that change was under way, so its results hold no pattern verdict yet. ADR 0093
already decided how to read rule 3: with ITU-R's numbers.

## What Changes

- The NHK/JBA rule set gets a pattern rule as data: clause "rule 3, with the numbers of ITU-R
  BT.1702-3", more than five stripe pairs, more than 40% of the frame for a stationary pattern
  and more than 25% for a changing one, 0.5 s on screen, and the exemptions of flowing patterns
  and checkerboards. The numbers are ITU-R's own constants, not copies.
- Its results list the shared pattern interpretations and one of its own,
  `nhk-jba-pattern-numbers-from-itu-r`.
- Stripes count when they differ by the guideline's flash critical difference, so on sRGB and
  SDR video it runs its own pattern detector, and on PQ and HLG content it shares ITU-R's.
- Its analysis version goes from 1 to 2. Its digest on Trace's test media changes, and its flash
  part keeps the digest it had.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `nhk-jba-guideline`: the pattern rule and analysis version 2.
- `pattern-analysis` and `flash-analysis`: the scenarios name NHK/JBA with the other rule sets
  that have a pattern rule.

## Impact

- `crates/seizurecheck-core`: the rule set and its interpretations, the pattern tests and the
  digests.
- The command does not offer the NHK/JBA rule set yet, so its reports do not change.
