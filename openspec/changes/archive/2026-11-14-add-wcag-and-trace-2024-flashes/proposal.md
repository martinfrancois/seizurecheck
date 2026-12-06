# Proposal

## Why

`seizurecheck-core` gives a verdict for luminance flashes and red flashes under ITU-R BT.1702-3,
Ofcom and ISO 9241-391, which all measure the flash area on the whole frame. WCAG Success
Criterion 2.3.1 and the Trace Center 2024 proposal limit flashes to a quarter of a 10 degree
field of the viewer's vision, which depends on the screen and the viewing distance. This change
adds the two rule sets and the viewing condition they need, so that five of the six rule sets of
the project give a verdict for both kinds of flash.

## What Changes

- Add the rule set `WCAG 2.3.1`, one choice for WCAG 2.0, 2.1 and 2.2: its critical difference,
  its count, its area limit of more than 25% of any window of 341 by 256 CSS pixels, its
  exception for fine, balanced patterns, and its red flash with a chromaticity distance of more
  than 0.2.
- Add the rule set `Trace Center 2024 proposal`, labelled as a proposal and not a standard: its
  critical difference with a contrast rule for bright states, its count, its merge of fast
  flashes within 15 ms, its synchrony gate, which counts a transition only when 25% or more of a
  window of 416 by 416 CSS pixels changes in step with it, and its red flash with a chromaticity
  distance of 0.2 or more.
- Red flashes under the two rule sets use the window, the admission rule and the merge interval
  of the luminance flash, with a count and an area of their own.
- Add the viewing condition as an input of the analysis. By default the video fills a display of
  1920 by 1080 CSS pixels and each rule set's window scales with the frame. A caller can state
  the screen's width and height and the viewing distance in millimetres, and the window then is
  the square with the area of a 10 degree circle on that screen. The result records the viewing
  condition and the window of each rule set.
- Measure the flash area at every position of a window, exactly.
- A failure names the window that held the most of the flash area, where a rule set measures
  windows.
- A transition is dated at the frames in which its pixel changes: the luminance for a luminance
  transition, the code values for a red transition. This changes no result of the three rule
  sets that exist, and it is what the synchrony gate and the fine pattern test compare between
  pixels.
- **BREAKING** for callers of the library: setting up an analysis takes the viewing condition as
  a second input. No release contains the library yet.
- A verdict still covers luminance flashes and red flashes on SDR content only. Regular
  patterns, HDR content and NHK/JBA follow in later changes.

## Capabilities

### New Capabilities

- `wcag-2-3-1`: the limits of WCAG Success Criterion 2.3.1 that seizurecheck checks.
- `trace-2024-proposal`: the limits of the Trace Center 2024 proposal that seizurecheck checks.
- `viewing-condition`: the screen and viewing distance a verdict assumes, the default and a
  stated one, and the size of a window under each.

### Modified Capabilities

- `flash-analysis`: results carry the viewing condition and a window, rule sets can measure the
  flash area in windows or apply their area limit to each transition, a transition is dated at
  the frames in which its pixel changes, a failure names a window, a frame too large for window
  counts is refused, a red transition is dated like a luminance transition and uses the window
  and the admission rule of its rule set, the stage counts for five rule sets, and the pinned
  digests cover five rule sets on 334 Trace videos.

## Impact

- `crates/seizurecheck-core`: the new public module `viewing_condition`, the rule sets `WCAG_2_3_1`
  and `TRACE_2024` in `rule_set`, and new variants and fields in its limit types. `RULE_SETS` has
  five entries, in the order of the README. `Analyzer::new` takes the viewing condition between
  the rule sets and the format. `Failure`, `RuleSetResult` and `Analysis` gain fields.
- The analysis versions of ITU-R BT.1702-3, Ofcom and ISO 9241-391 stay at 2: their pinned
  digests do not change. WCAG 2.3.1 and the Trace Center 2024 proposal start at 1.
- The tests analyse 334 Trace videos where they analysed 138, and the test run of the crate
  takes about 170 s on a machine that ran other work.
- With all five rule sets a 1920 by 1080 frame of sRGB content takes 293 bytes per pixel,
  608 MB, against 151 bytes for the three rule sets of before. One thread took 27 to 302 ms per
  frame for the five rule sets and 15 to 128 ms for the three in the same run, on a machine that
  ran other work.
