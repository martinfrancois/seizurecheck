# Design

## Context

`docs/architecture/pattern-model.md` is the design of the pattern check: the band, the scan, the
frame map, the time on screen, motion, the pattern area, failures and warnings, the numbers, and
the tests seizurecheck must generate. Its section "Shape of the core" places the check next to the
flash stages. This page says how the code lays it out and what the model left open.

## Goals / Non-Goals

**Goals:**

- A pattern verdict under ITU-R BT.1702-3, Ofcom and ISO 9241-391, identical on every platform:
  integer arithmetic after the band setup, no unsafe code, results combined in a fixed order.
- Every test of the synthetic set gives its expected verdict, and the tests the model asks for
  on top of it pass.
- No flash result changes.

**Non-Goals:**

- The pattern rule of NHK/JBA, which follows in a change of its own.
- The command's mapping of pattern findings into the report.
- Scanning bands of lines in parallel, and any change of the flash stages.
- Tuning a constant on real footage.

## Decisions

- One `PatternDetector` per luminance plane, critical difference, fewest pairs, checkerboard
  rule and time on screen. Rule sets with equal values share it, and it counts every pair count
  they ask for, so ISO's 9 stationary pairs and 6 changing pairs come from the same pass.
- The detector scans a frame when it arrives and measures its patterns when the next frame
  arrives, because a pixel is on screen once the frame that shows it has ended. The last frame
  ends after the time between the last two frames; a video of one frame ends where it starts,
  so nothing in it counts. The analysis core receives no container duration.
- `PatternResult` sits next to the flash failures in `RuleSetResult` as `pattern`, `None` for a
  rule set without a pattern rule. A pattern failure keeps the frame span, onset, area, bounds,
  pairs, period range in pixels and cycles per degree, and the even pixels the model lists.
- Rule set data: `PatternRule` holds the clause, whether it is a recommendation, the stationary
  and changing pairs, the two area limits, the time on screen, whether the text states that
  time, the exemptions and the interpretations. The analysis lists the pattern interpretations
  after the flash ones.
- The short-pattern warning needs the pattern to have left, see
  `docs/adr/0116-a-short-pattern-is-one-that-left-before-its-time-on-screen.md`.
- The digest of a rule set's results on Trace's test media covers the pattern results after
  the flash results. A second table pins the flash part alone, which keeps the values it had
  before the pattern check. The release task reads the first table unchanged.

## Risks / Trade-offs

- A turning pattern and a pan across stripes of unequal width are partly changing under the
  model's motion rules, where its prose called them flowing. The prototype gives the same
  shares. The model page now says so in its known limits and open points.
- Shake of one pixel each frame turns a still pattern of 30.6% of the frame into a changing one
  that fails, as the model's rule for shake says.
- The cost per frame of a flat frame is 36 ms against a target of 30 ms.

## Migration Plan

None: no release holds the library or the report.
