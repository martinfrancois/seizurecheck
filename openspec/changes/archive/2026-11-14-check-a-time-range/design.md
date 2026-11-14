# Design

## Context

See proposal.md, "Why". The analysis is a state machine that takes one frame at a time. A
frame's result depends on the frames before it, up to a counting window of one second plus the
intervals each transition looks back over, and the Trace Center proposal decides a frame only
once the frames 20 ms after it are known.

## Goals / Non-Goals

**Goals:**

- A range's result has an exact meaning: the result of a video holding only the frames the range
  read.
- A range finds what the whole-file analysis finds inside it wherever the analysis allows, and
  the outputs say where it can't.
- The span read around a range comes from the rule sets' data, at one point of change.
- Every output says that a verdict for a range covers the range only.

**Non-Goals:**

- Seeking in the decoder. Frames before the range are decoded and skipped.
- Cutting or re-encoding files.
- Any change to a rule or a threshold.

## Decisions

- **Margins from the rule sets, findings cut at the range.** Recorded in
  `docs/adr/0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md`.
- **`--from` and `--to`, exact times, schema 2.0.** Recorded in
  `docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md`.
- **The real-footage check reads time ranges side by side.** Recorded in
  `docs/adr/0155-the-real-footage-check-reads-time-ranges-side-by-side.md`.

## Risks / Trade-offs

- A pixel's direction from before the margin is lost, so a range can count a transition the whole
  file does not. In every comparison so far that added failures or area, never took them away,
  but that is an observation about today's analysis, not a promise. ADR 0153 records it with the
  test that shows it, and an issue asks whether the direction should expire.
- A run with `--to` does not decode the rest of the file, so it does not see damage there.
