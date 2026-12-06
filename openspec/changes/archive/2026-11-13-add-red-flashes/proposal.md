# Proposal

## Why

`seizurecheck-core` gives a verdict for luminance flashes only, and every standard it checks also
limits red flashes. Two of Trace's videos for the broadcast standards fail on red alone, and two
whole sets hold nothing else. This change adds the red flash check, so that a verdict against
ITU-R BT.1702-3, Ofcom and ISO 9241-391 covers both kinds of flash.

## What Changes

- Each of the three rule sets gains a red flash rule: its clause, the chromaticity distance of
  more than 0.2 with its comparison, and a note that the number rests on thin evidence.
- The analysis finds red transitions: a change between a saturated red, with a red share of at
  least 0.8 of the linear light, and a colour more than 0.2 away on the CIE 1976 u'v' diagram, or
  black. It counts them apart from luminance transitions, with the same lookback, runs, counting
  window, merge interval and area limit.
- A failure names its kind, luminance flash or red flash, and the clause of that kind. A result
  lists its failures in the order they began.
- A result lists the interpretations of the red rule, and `red-against-black-counts` only when a
  red transition against black was found.
- The analysis keeps the R'G'B' code values of the frames inside the lookback and computes
  chromaticity only for pixels whose saturated-red flag changed.
- Counting skips frames without a transition, and the flash area pass is skipped while no pixel
  is over the count. Both apply to luminance transitions too.
- The analysis version of the three rule sets goes from 1 to 2.
- The Trace sets `broadcast_30fps_red01` and `broadcast_30fps_red02` join the tests, and the two
  videos of `broadcast_30fps_combo01` that fail on red alone leave the list of expectations that
  are not met.
- A verdict still covers SDR content only. Regular patterns, HDR content, WCAG, the Trace 2024
  proposal and NHK/JBA follow in later changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: red transitions, counting per kind of flash, what a result says about the
  red rule, the stages that are shared, and the videos the digests cover.
- `itu-r-bt1702`: the red flash limits, and analysis version 2.
- `ofcom-annex-1`: the red flash limits, and analysis version 2.
- `iso-9241-391`: the red flash limits, and analysis version 2.

## Impact

- `seizurecheck-core`: `RuleSet` gains the field `red_flash`, `FlashKind` the variant `Red`,
  `Comparison` the variant `OrMore`, `ReliedOn` the variant `RedAgainstBlack`, and `Stages` the
  fields `red_detection` and `red_counting`. New public types are `RedFlashRule`,
  `ChromaticityDistance` and `EvidenceNote`. `Photometer` gains `luminance_and_saturated_red`
  and `chromaticity`.
- The results of the three rule sets change on videos with red flashes, so their analysis
  versions go up and the three digests are pinned again, now over 138 Trace videos.
- Memory per pixel about doubles, and a video without red takes about as long as before. The
  numbers are in the decision record on red detection.
- The command and the report do not change. The command that maps an `Analysis` to the report
  will read the evidence note from the rule set of a result.
