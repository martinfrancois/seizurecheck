# Design

## Context

A detection stage compares the newest frame of a pixel with earlier samples and finds a
transition where one of them differs by the critical difference with no sample between on the
other side. `Reach` in `crates/seizurecheck-core/src/analysis.rs` chose those samples: the frames at
most 66 ms old on exact time stamps, and the frame before the newest. Luminance stages, red stages
and the strength of a scene change all read them, and the histories of code values and of each
photometric model keep the frames from the oldest one any stage reaches. See proposal.md for the
flicker this lets through and ADR 0194 for the source of the 66 ms.

## Goals / Non-Goals

- Goal: a change counts when it reaches the critical difference at most 66 ms after the first
  frame that shows it, under all six rule sets, for luminance, red and scene changes.
- Goal: one rule in place of "at most 66 ms old, or the frame before".
- Non-goal: a reading without a time for the five rule sets whose texts name none (issue 181).
- Non-goal: the margins of a time range. They hold the lookback of 66 ms and start with the frame
  on screen when the margin begins, which is the frame the new rule adds.

## Decisions

- `oldest_frame_compared` replaces `Reach`: the frame before the oldest frame at most 66 ms old,
  and the first frame when there is none before. It is one number, so the histories keep from it
  and every stage reads from it. The number never falls from one frame to the next, so a history
  still holds the frame when a stage asks for it.
- The frame before the newest is at least as new as that frame, so the rule of ADR 0064 needs no
  code of its own. `gap_above_lookback`, `ReliedOn::FrameGapAboveLookback`, the interpretation
  `consecutive-frames-are-always-compared` and `Clock::previous` go.
- `TRANSITION_LOOKBACK` stays 66 ms and stays the one constant. The interpretation
  `transition-within-66-ms` keeps its identifier, so a reader of reports finds it where it was,
  and gets the new wording and ADR 0194 as its record.
- `FrameRate::within_66_ms` in `seizurecheck-testgen` keeps its meaning, the frames at most 66 ms
  old. The tests say "one frame more" where they mean the limit, so the helper does not hide the
  rule.
- The analysis version of every rule set rises by one, by ADR 0032: verdicts can change at every
  frame rate.

## Risks / Trade-offs

- Twelve videos of Trace's lists stop agreeing. They are listed in `NOT_MET` with the reason from
  the proposal and its source, and the Trace media page describes them.
- One harmless clip gains a failing verdict under the Trace Center 2024 proposal. The footage
  page records it as part of the finding that motion counts as flashing.
- One more frame is kept: 6 bytes per pixel of code values and 5 per photometric model, measured
  as 21 to 31 MiB at 1920 by 1080, and up to 6% more instructions per frame.
- A flicker whose changes take longer than 66 ms still passes. The page of what a pass does not
  cover says so, and issue 181 holds the measurements for the reading without a time.
