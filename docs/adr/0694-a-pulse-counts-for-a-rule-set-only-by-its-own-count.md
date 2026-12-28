---
status: accepted
date: 2026-12-28
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A pulse counts for a rule set only by its own count

## Context and Problem Statement

NHK/JBA shares ITU-R BT.1702-3's record of the motion of a pattern until the two count a step of
light differently. In the frame where they parted, NHK/JBA counted its pulses again but kept the
marks of ITU-R's pulses
([issue 1176](https://github.com/martinfrancois/seizurecheck/issues/1176)).

That went wrong in both directions. NHK/JBA missed a pulse that only it counts, and passed a video
that it fails alone. It also kept a pulse that only ITU-R counts, and failed a video that it passes
alone. The second case needs stripes two samples wide. Where their two samples differ critically
they have no level ([ADR 0239](0239-follow-pulsing-stripes-two-samples.md)), so they can't pulse.
Samples of 165 and 200 cd/m² do so for NHK/JBA, and not for ITU-R, which counts a step only where its
darker side is below 160 cd/m².

The second case also depended on the number of threads, because that decides where the two rule sets
share the record. The test's video, saved as a file and checked against all six rule sets, passed
NHK/JBA with 1 to 4 threads and failed it with 8 and 16.

Repairing the first case adds failures. Repairing the second makes NHK/JBA pass such a video beside
the other rule sets, where it failed before. Which result is right for NHK/JBA there?

## Decision Drivers

* A verdict must not depend on which other rule sets run in the same check. The specification of the
  flash analysis requires it under "A rule set gets the same result alone and together with others",
  and [ADR 0113](0113-only-the-selected-rule-sets-are-analysed.md) names it as a driver.
  The specification also requires the same result across thread counts.
* A hazard that a rule set counts must not be missed.
* Where a verdict rests on seizurecheck's own reading, a reader must be able to see that.

## Considered Options

* Each rule set marks only the pulses of its own count
* NHK/JBA adds its own pulses and keeps those of ITU-R
* A stripe two samples wide gets a level under NHK/JBA too

## Decision Outcome

Chosen option: "Each rule set marks only the pulses of its own count", because it is the only one that
gives a video the same verdict alone and beside the other rule sets without changing what a rule set
counts.

The new pass rests on seizurecheck's own specification and on ADR 0239. No clause of the NHK/JBA
guideline says how to measure the level of a stripe two samples wide. ITU-R BT.1702-3 still fails
such a video where its own count finds the pulse.

### Consequences

* Good, because the same video no longer gets two answers from NHK/JBA, by the selection of rule sets
  or by the number of processors.
* Good, because NHK/JBA now fails the videos of issue 1176 in every selection of rule sets.
* Bad, because a video can pass NHK/JBA in a check of all six rule sets that failed it before. It is
  one that NHK/JBA alone always passed.
* Neutral, because the reading of stripes two samples wide stays the one of ADR 0239. A better
  reading would change the result alone and together alike.

### Confirmation

`every_way_fails_light_rows_that_part_under_itu_r_only` in
`crates/seizurecheck-core/tests/agreement.rs` holds NHK/JBA alone and beside the other five to the
same result on such a video, and expects a pass from NHK/JBA and a fail from ITU-R.
`every_way_fails_light_stripes_that_step_down_under_nhk_jba_only` does it for the other direction.

## Pros and Cons of the Options

### Each rule set marks only the pulses of its own count

In the frame where the two part, NHK/JBA drops the marks of that frame's pulses and makes them again
from its own count.

* Good, because the result equals the one of the rule set alone.
* Bad, because the motion stage keeps a copy of the marks from before the pulses in that frame.

### NHK/JBA adds its own pulses and keeps those of ITU-R

The marks of ITU-R stay, and those of NHK/JBA join them. Issue 1176 suggested this, because every step
that ITU-R counts seemed to count for NHK/JBA too. Stripes two samples wide are the exception.

* Good, because no video newly passes.
* Bad, because NHK/JBA fails the video beside ITU-R with 8 threads, and passes it with 4 threads or
  alone. The failure would name a pulse that NHK/JBA doesn't count.

### A stripe two samples wide gets a level under NHK/JBA too

NHK/JBA would take the mean of the two samples even where they differ critically.

* Good, because the video would fail alone and together.
* Bad, because ADR 0239 rejected this reading: it fails narrow stripes with soft edges that only
  drift and don't pulse.
