# Design

## Context

See proposal.md, "Why". The analysis already counts, for every pixel, the runs of luminance
transitions within the last second, and tests the pixels over a count against the rule set's area
limit. ADR 0051 set the level of the warning in those units: four runs over the area limit for
80% of five seconds.

## Goals / Non-Goals

**Goals:**

- The warning comes from the counts the verdict already needs, with no second pass over the frames.
- The time near the limit comes from the timestamps, so a file with a variable frame rate is timed
  like any other.
- A time range finds the warning that the whole file finds inside it when the span that warns ends
  in the range.

**Non-Goals:**

- Any change to a verdict, a rule or a threshold.
- A warning for near misses or a low frame rate, which ADR 0150 declines.
- The warning under WCAG 2.3.1, the Trace Center 2024 proposal or the NHK/JBA guideline, whose
  texts don't name extended flashing.

## Decisions

- **Whole frames over five seconds of video.** Recorded in
  `docs/adr/0149-extended-flashing-is-timed-on-whole-frames.md`.
- **Which conditions give a warning.** Recorded in
  `docs/adr/0150-a-warning-is-a-risk-the-text-names-without-a-limit-or-a-finding-the-check-cannot-judge.md`.
- **The counter asks for the near limit as well.** The counting stage of a rule set asks its counter
  for pixels with more than three runs next to the flash limit and the relaxed tier, so the warning
  reads the area from the same rings.

## Risks / Trade-offs

- A time range under ITU-R BT.1702-3, Ofcom or ISO 9241-391 reads about six seconds before it
  instead of about one, so it decodes more frames.
- A range that ends inside flashing near the limit can miss a warning that the whole file draws on
  the range's frames, when the span that warns ends after the range. The range note says that the
  whole file can give another result.
- A clip shorter than five seconds with flashing near the limit all through draws no warning.
- The last frame of a video lasts as long as the gap before it, which is a guess.
