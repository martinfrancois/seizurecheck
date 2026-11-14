# Proposal

## Why

psecheck counts transitions per pixel, and an edge that moves across a pixel changes its
luminance as a flash does. A credits crawl and a street pan fail ITU-R BT.1702-3, Ofcom and ISO
9241-391 as if they flashed, and seven harmless clips of the reference footage fail WCAG 2.3.1
(issue 37). ITU-R BT.1702-3, Annex 3 names motion compensation as a step that keeps panning and
object motion out of the count. ADR 0140 and ADR 0141 decided how psecheck does it, and this
change builds them.

## What Changes

- Add the motion test: a transition of balanced motion is dropped before a rule set's admission
  rule, for luminance and for red transitions, under all six rule sets.
- Add the join: under ITU-R BT.1702-3, Ofcom, ISO 9241-391, the NHK/JBA guideline and WCAG
  2.3.1 a pixel without a transition of its own gets the transition of the flashing patch it
  moved with, so a flash on moving content counts for what it covers.
- Scene changes under the NHK/JBA guideline keep reading the transitions as detected.
- A result lists `balanced-motion-is-not-counted` when the test dropped a transition and
  `a-flashing-patch-takes-the-pixels-that-moved-with-it` when a pixel joined.
- New noise of single pixels in every frame now passes every rule set, where it failed all but
  WCAG 2.3.1. Noise in squares of an eighth of the motion box and more fails as before.
- The analysis version of every rule set goes up by one.
- Record the real footage again: the findings that motion explained go where the clips now
  pass.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `flash-analysis`: the motion test, the join, the two interpretations, and the stages rule
  sets share.
- `itu-r-bt1702`, `ofcom-annex-1`, `iso-9241-391`, `wcag-2-3-1`, `trace-2024-proposal` and
  `nhk-jba-guideline`: the new analysis version, and for the NHK/JBA guideline what a scene
  change counts.

## Impact

- `crates/psecheck-core`: the new module `flash::motion`, the types `MotionTest`, `PatchJoin`
  and `BoxShare` with the constants `BALANCED_MOTION_TEST` and `FLASHING_PATCH_JOIN`, the
  fields `FlashRule::motion` and `FlashRule::patch_join`, two new `ReliedOn` conditions and
  two interpretations.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 go from 3 to 4, those of WCAG
  2.3.1 and the Trace Center 2024 proposal from 2 to 3, and that of the NHK/JBA guideline from 1
  to 2. The pinned digests of the results on Trace's videos change with the lists of
  interpretations. No verdict, failure or warning on them changes.
- Verdicts on moving content change. Of the 24 harmless clips of the reference footage, the two
  that failed ITU-R BT.1702-3, Ofcom and ISO 9241-391 pass, and three of the seven that failed
  WCAG 2.3.1 pass.
- @@COST@@
