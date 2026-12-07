# NHK/JBA holds dim PQ and HLG content to the SDR numbers

## Why

The NHK/JBA guideline gives a reading for HDR video "containing bright regions above 200 cd/m2".
ADR 0050 applied it to every PQ and HLG file, whatever its brightest region
([issue 56](https://github.com/martinfrancois/seizurecheck/issues/56)). The two readings differ for a
darker state of 160 cd/m2 or more: the numbers for SDR content count a change of 20 cd/m2, the
reading for HDR content needs more than 1/8 of the darker state, 20 to 25 cd/m2 there. A change
from 178.61 to 199.30 cd/m2 in a PQ file that never goes above 200 cd/m2 passed where the SDR
numbers count it. martinfrancois decided by the strict reading of ADR 0015: such a file gets the SDR
numbers.

## What Changes

- **BREAKING** NHK/JBA measures PQ and HLG content with its numbers for SDR content unless a pixel
  of a frame it measures goes above 200 cd/m2. Flashing in the band between 160 and 200 cd/m2 of
  such content can now be a relaxed-tier flash or a failure where it passed.
- `RuleSet::hdr_numbers_above_cd_m2` holds the level: 200 cd/m2 for NHK/JBA, `None` for the other
  rule sets. `RuleSetResult::numbers` says which numbers a result used, and the critical
  difference, the relaxed tier and scene strengths take a `Numbers` instead of a transfer
  function.
- The analysis measures NHK/JBA on PQ and HLG content with both sets of numbers in one pass, keeps
  the result the brightest pixel picks, and drops the second stages once a pixel goes above 200
  cd/m2.
- `percentages-are-shares-of-the-sdr-peak` and `hdr-reading-for-pq-and-hlg-content` are listed
  after the numbers a result used.
- The analysis version of NHK/JBA rises.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `nhk-jba-guideline`: which numbers PQ and HLG content gets, the interpretations a result lists.
- `flash-analysis`: the stages NHK/JBA adds on PQ and HLG content.

## Impact

- `seizurecheck-core`: `rule_set.rs` (`Numbers`, the level), `rule_set/nhk_jba.rs`,
  `rule_set/interpretation.rs`, `analysis.rs` (the level per photometry stage, the second states
  and stages, which result is kept), the analysis version of NHK/JBA.
- `seizurecheck-cli`: `mapping.rs` reads the numbers from the result.
- Verdicts: NHK/JBA on PQ and HLG content with no pixel above 200 cd/m2.
- Docs: ADR 0211, notes in ADR 0050 and ADR 0165, `CONTEXT.md`, the restated guideline, the
  analysis model, the page of what a pass does not cover.
