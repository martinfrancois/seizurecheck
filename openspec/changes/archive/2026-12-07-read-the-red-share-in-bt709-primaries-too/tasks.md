# Tasks

## 1. Evidence and tests first

- [x] 1.1 Recompute the numbers of issue 422 with exact fractions and check the reading against WCAG's definition, ISO Annex C and ADRs 0016 and 0048
- [x] 1.2 Photometry: a red on both sides of a BT.709 share of 0.8 for each matrix, the 525-line limit on its own share
- [x] 1.3 Analyzer: the colours of the two clips of the issue as generated videos, Display P3 and 625-line reds on both sides of the limit, a gradual BT.2020 red flash, the interpretations a result lists
- [x] 1.4 Analyzer: what the own test keeps (a red of the own test against a red of the BT.709 test alone, a fall two frames back, a gradual Display P3 flash, a burst of seven runs after a red of the BT.709 test alone) and two reds of the BT.709 test alone
- [x] 1.5 Analyzer: what the second test adds and leaves alone (greys in any primaries, the order of the counts, a Trace focus and a WCAG window across the two tests, the lenient reading)

## 2. Implementation

- [x] 2.1 The matrices to BT.709 light and the two red tests
- [x] 2.2 One more state per rule set that reads the red rule under the second test and joins its findings
- [x] 2.3 The interpretation `red-share-in-bt709-primaries` and when a result lists it
- [x] 2.4 Refresh the pinned digests of generated BT.2020 content
- [x] 2.5 The state of the second test judges red flashes alone; where the two red tests join, ties of a failure go by row order, a Trace focus by its pixels and the counts in a fixed order; the lenient reading is evaluated
- [x] 2.6 The two readings of luminance transitions join as before, so content with one red test keeps the order of its counts, its windows and its focus

## 3. Records and docs

- [x] 3.1 ADR 0334, the narrowing lines in ADRs 0048 and 0291, and the docs index
- [x] 3.2 The row in ADR 0165, the standards digests, the analysis model, CONTEXT.md, the comparison page and the page on what a pass does not cover
