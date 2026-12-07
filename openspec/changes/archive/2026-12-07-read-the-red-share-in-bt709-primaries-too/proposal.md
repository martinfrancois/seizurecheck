# Proposal

## Why

The red share R/(R+G+B) is read in the primaries the file is coded in (ADR 0048), so the same light is a saturated red in one file and not in another. BT.709 light (1, 0.05, 0.05) has a share of 0.9091 in a BT.709 file and of 0.7809 in a BT.2020 file. A red flash that fails every rule set as BT.709 content passed every rule set as the same light in BT.2020 primaries (issue 422).

## What Changes

- A colour is a saturated red when its red share is 0.8 or more in the content's own primaries or in BT.709 primaries. These are two red tests. Content in BT.709 and 525-line primaries has the own test alone, because the other finds no further red there. Content in 625-line, P3 and BT.2020 primaries has both.
- The second test adds red findings alone, a red failure of both tests is one failure, and reading the share in the content's own primaries alone is evaluated as the lenient reading.
- The red rule is read under each test apart. Every reading, the comparison within 66 ms and each gradual one, runs once per test, with the flags and shares of that test and counts of its own, and a frame fails when it fails under either. Every transition and every count of the own test stays as it was.
- Two colours that are saturated reds in BT.709 primaries only make no red transition between them, as before the change.
- A result on content with two tests lists the interpretation `red-share-in-bt709-primaries` beside `red-on-linear-light-counted-apart`.
- Results on content in BT.709 primaries and in 525-line primaries do not change. The version numbers stay at 1 (ADR 0329).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `photometry`: the saturated-red flag reads the share in the content's own primaries or in BT.709 primaries, and content in other primaries has a second red test.
- `flash-analysis`: a red transition has exactly one saturated red under one red test; the rule is read under each test apart; HDR red flashes read both; a result names the second reading.
- `itu-r-bt1702`, `wcag-2-3-1`, `trace-2024-proposal`, `nhk-jba-guideline`: the scenario at exactly 160 cd/m2 takes a colour that is no saturated red under either test.

## Impact

`seizurecheck-core`: `photometry.rs` (a matrix to BT.709 light per set of primaries, the two red tests), `flash/red.rs` (the shares of a test), `analysis/stages.rs` and `analysis/setup.rs` (a second flag per pixel, and one more state per rule set that reads the red rule under the second test and joins its findings), `rule_set/interpretation.rs` and the six rule sets (the new interpretation), `analysis/finish.rs` (when a result lists it). Results on 625-line, P3 and BT.2020 content can move from pass to fail, never the other way. The pinned digests of the three generated BT.2020 videos move.
