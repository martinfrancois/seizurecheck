# Design

## Context

See proposal.md, Why, and ADR 0165 for the classes and the full table. A failure is a span of
frames, found per rule set by the counting stage, the relaxed tier, the scene change counter, the
red rule or the pattern rule.

## Goals / Non-Goals

Goals: an exact answer for the readings the stages can tell apart, and the names of the others
where a failure remains. Non-goals: a second run of a stage for the other readings, which is
issue 94, and any change to a verdict.

## Decisions

- One source per class: each interpretation's constant holds its class, and
  `RuleSet::lenient_of` adjusts the one rule-set-dependent case. A test parses the record's table
  and compares it with the constants.
- Per frame, each stage that breaks a limit reports the set of evaluated readings under which it
  would still break it. A failure is the AND over its frames: it rests on a reading when that
  reading alone keeps no frame over the limit, and it is removed together when all of them do.
- The direction expiry needs one bit per run, taken from the frame number. Frame numbers stop at
  2^30 - 1 and a later frame ends the analysis, so no number wraps.
- Ofcom's leading-edge reading keeps one frame number per pixel and direction, 8 bytes, in each
  counting stage Ofcom reads, from the stage's first transition. A leading edge can be a rise or a
  fall, so a pixel passes when either direction has no close pair. The edges change no count, so rule sets that
  do not read them still share the stage.
- The relaxed tier of NHK/JBA keeps a shadow use per combination of the expiry and the duration
  readings, three in all, so the tier decides each of them exactly.
- The pattern rule holds each pattern against its limit under the four combinations of its two
  area readings.

## Risks / Trade-offs

- [A reader takes "would pass under the lenient readings" as a pass] → The words always add
  "seizurecheck evaluates" and that the verdict is the one of the applied readings.
- [A failure that remains reads as resting on no interpretation] → It names the readings seizurecheck
  does not evaluate for its kind.
- [More memory for Ofcom] → 8 bytes per pixel per counting stage, measured in `docs/performance.md`.
