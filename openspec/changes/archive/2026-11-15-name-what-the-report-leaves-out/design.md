# Design

## Context

See proposal.md, Why. The report already has a list of strings for what seizurecheck does not check,
`not_checked`, which the summary and the HTML report print in one sentence. The decoder states the
field order of the first frame in `VideoInfo` and counts frames of another field order in
`Notes`. The interpretations of a verdict come from each rule set's list in
`crates/seizurecheck-core/src/rule_set/`, filtered by `ReliedOn`.

## Goals / Non-Goals

Goals: the report names the two hazards and the two readings. Non-goals: de-interlacing,
following motion, and the per-failure marks of issue 34, which a later change builds.

## Decisions

- The core owns the list: `analysis::not_checked(interlaced)` returns it, so the words and the
  rule live in one place. The command decides `interlaced` from the decoder, because the core
  sees every frame in the first frame's format and can't tell a mixed file. The alternative, a
  field on `Analysis`, would need the mapping test of ADR 0110 to list it and still miss the
  mixed file.
- Both readings are interpretations relied on always, as `pacing-follows-from-the-count` is:
  they say how the rule set reads its text for every video, though they change a verdict only at
  some frame rates or luminances. `ReliedOn` has no condition for a frame rate other than 25, and
  a condition for HDR content would hide that SDR content with a darker image above 160 cd/m2 has
  no transition by the same sentence of Guideline 1.
- NHK/JBA gets no 1/17 entry. Its own reading for HDR content says "more than 1/8 of the dark
  part", which is the same limit, and `hdr-reading-for-pq-and-hlg-content` names it already.

## Risks / Trade-offs

- [Every report names moving flashes, also with nothing moving] → The sentence says what a pass
  does not cover, which holds for every video.
- [A user reads "does not check flashes on a moving object" as "never finds them"] →
  `docs/reading-the-output.md` says a moving flash is found when each pixel sees enough of it.
