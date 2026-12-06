# Proposal

## Why

`seizurecheck-core` measures luminance per pixel and gives no verdict. The rule of every broadcast
standard that the project checks first is the limit on luminance flashes, and the analysis model
describes how to check it. This change builds that check, so that a video gets a pass or a fail
against three standards for the first time.

## What Changes

- Add rule sets as data in `seizurecheck-core`: ITU-R BT.1702-3, Ofcom Guidance Notes Section 2
  Annex 1 (issue of 18 July 2017), and ISO 9241-391 (provisional, from the 2014 draft). Each
  holds its limits for luminance flashes on SDR content, one named constant per threshold with
  its clause, its analysis version, the display it assumes for SDR video, and its
  interpretations.
- Add the `Analyzer`: it takes the frames of one video in order and returns, per selected rule
  set, a verdict, the failures with their frames, area and bounds, and the interpretations the
  verdict relied on.
- Add the stages behind it: transition detection with a 66 ms lookback, counting of runs in a
  half-open second, fast flashes merged under ISO, and the flash area as a pixel count on the
  whole frame. Rule sets with equal limits share a stage.
- A verdict covers luminance flashes on SDR content only. Red flashes, regular patterns, HDR
  content, WCAG, the Trace 2024 proposal and NHK/JBA follow in later changes.
- The command does not change. It still analyses nothing, because no decoder exists.

## Capabilities

### New Capabilities

- `flash-analysis`: how frames become transitions, counts, a flash area, failures and a verdict
  per rule set, which input is refused, and what stays identical on every platform.
- `itu-r-bt1702`: the limits of ITU-R BT.1702-3 that seizurecheck checks.
- `ofcom-annex-1`: the limits of Ofcom Guidance Notes, Section 2, Annex 1 that seizurecheck checks.
- `iso-9241-391`: the limits of ISO 9241-391 that seizurecheck checks, with provisional verdicts.

### Modified Capabilities

None.

## Impact

- New modules in `crates/seizurecheck-core`: `rule_set` and `analysis` are public, `flash` holds the
  stages and is private. `Photometer` gains a function that returns the luminance alone.
- `seizurecheck-testgen` gains the colour encoding for SDR video and becomes a development dependency
  of `seizurecheck-core`, whose tests render Trace's definitions and their own.
- Every rule set starts at analysis version 1. A test pins a SHA3-256 digest of the detailed
  results on 90 Trace videos per rule set, next to that version.
- `seizurecheck-core` is built with optimisation in the development profile, because its tests
  analyse 90 videos at 1920 by 1080.
- Later changes build on this one: the decoding crate feeds frames to the `Analyzer`, the command
  maps an `Analysis` to the report, and each further rule set or kind of flash adds data and a
  stage where it needs a new measurement.
