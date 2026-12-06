# Design

## Context

`docs/architecture/analysis-model.md` is the design of the whole analysis. This change builds the
stages after photometry for one kind of flash: transition detection, counting, the flash area on
the whole frame, failures and the verdict, with the rule sets of ITU-R BT.1702-3, Ofcom and
ISO 9241-391 as data. The sections "Transition detection", "Counting", "Flash area", "Rule sets",
"Boundaries as encoded" and "Shape of the core" of that page say what to compute. This page says
how the code is laid out and which points that page left open.

`seizurecheck-core` has the `Frame` type, colour conversion and photometry. It forbids `unsafe` and
must not depend on FFmpeg.

## Goals / Non-Goals

**Goals:**

- A verdict per rule set for luminance flashes on SDR content, identical on every platform.
- Rule sets as data: a new edition is a constant and its tests.
- Every threshold in one named constant that cites its clause.
- One pass over the frames, with work shared between rule sets with equal limits.
- Agreement with Trace's test media for luminance flashes under the broadcast standards.

**Non-Goals:**

- Red flashes, regular patterns, the warning for extended flashing, HDR content.
- WCAG, the Trace 2024 proposal and NHK/JBA. `Admission`, `Region`, `Comparison` and `FlashKind`
  are enumerations with one variant each, where those rule sets add theirs.
- A viewing condition. No rule set of this change needs one. The change that adds WCAG adds the
  parameter to `Analyzer::new`.
- Decoding, the command and the report. `seizurecheck-report` has its own input model
  (ADR 0061), and the command will map an `Analysis` to it.
- Work on horizontal bands. The analysis runs on one thread. The per-pixel state is laid out in
  planes that split by rows, so a later change can add bands and measure them.

## Decisions

- Three public modules and one private. `rule_set` holds the data, `analysis` the `Analyzer` and
  its results, and `flash` the stages: `clock`, `detection`, `counting`. Tests reach the stages
  through the `Analyzer` only.
- The analysis model's "detector" is three kinds of stage that share at different levels: a
  luminance stage per photometric model, a detection stage per luminance stage, critical
  difference and lookback, and a counting stage per detection stage, transition limit, merge
  interval and admission rule. The area test and the failures are per rule set. `Analyzer::stages`
  returns the three counts, which is how a test checks the sharing.
- A `Clock` numbers the frames and answers "which is the oldest frame inside this interval" with
  exact integer arithmetic, closed for the lookback and the merge interval, half open for the
  counting window. Per-pixel state holds frame numbers, never timestamps. See ADR 0065, which also
  records the layout of the run rings and the measured memory and speed.
- The frame before is always inside the lookback, see ADR 0064. The analysis model is silent
  about frame rates below 15.15 per second, where its rule finds nothing.
- A failure is an unbroken span of frames over the area limit, see ADR 0066.
- `push` and `finish` return a `Result`, where the analysis model wrote `push(frame) -> ()`. A
  frame of another format or with a timestamp that does not rise is an error of the caller, and
  the alternative, a panic, would take a library user's process down with it. A refused frame
  changes nothing. `finish` refuses a video without frames: with nothing analysed there is nothing
  to pass.
- `Analyzer::new` takes the format of the frames, not the first frame, so that a caller learns
  about content without a photometric model before decoding anything.
- A rule set lists every interpretation its verdicts can rely on, each with a condition:
  always, for sRGB content, for SDR video, when frames were more than a lookback apart, when fast
  flashes merged. A result lists the ones whose condition held. Considered: listing all of them
  in every result, which would make a report name the BT.1886 display for an sRGB file.
- Interpretations name their decision record by its path in the repository. A test checks that
  every path exists.
- The limits of each standard live in the module of that standard, also where two standards have
  the same number, so that a comment can cite the clause of its own text. The lookback and the
  counting window are shared constants: no rule set's text states another value.
- The Ofcom clause for count and area is paragraph 3.1.1 of the annex. The analysis model said
  3.1 and is corrected.
- `Photometer::luminance` returns the luminance of one pixel without its chromaticity and red
  flag. This change needs the luminance only, and the full measurement costs more per pixel.
- The Trace test compares with the verdict of each set's list. One list in the test holds every
  expectation the analysis does not meet, per rule set and with the reason:
  `broadcast_30fps_inf02/f003tf01_f005ico01`, whose definition can't produce its listed verdict, and
  `broadcast_30fps_combo01/f004_001fr` and `f006_002fr`, which fail on red flashes alone. The
  test fails when a listed expectation starts to agree and when an unlisted one disagrees, so the
  change that adds red flashes must remove its two.
- `seizurecheck-core` is optimised in the development profile. Its flash tests ran for 392 s without
  and run for 18 s with it.

## Risks / Trade-offs

- A pass means "no luminance flash failure", not "passes the standard", until red flashes and
  regular patterns are checked. The crate documentation says so, and the command must say so when
  it starts to print verdicts.
- Memory is 71 bytes per pixel for sRGB content under the three rule sets and 113 for SDR video:
  147 MB and 234 MB for 1920 by 1080, four times that for 3840 by 2160. Each further rule set
  with limits of its own adds 29 bytes per pixel or more.
- One thread analyses a 1920 by 1080 frame in 8 to 36 ms for sRGB content and 16 to 62 ms for SDR
  video, depending on how much of the picture changes.
- The digest test ties the analysis version to the results on Trace's media only. A change
  that alters a verdict on other content and none on those 90 videos still needs a new analysis
  version, and only review catches that.
