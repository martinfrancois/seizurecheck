---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent; martinfrancois delegated interpretations to the four-step interpretation procedure on 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A short pattern is one that left before its time on screen

## Context and Problem Statement

A pattern counts once it has been on screen for 0.5 s
([ADR 0098](0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md)). Under
ITU-R, Ofcom and NHK/JBA that time is seizurecheck's reading, so the
[pattern model](../architecture/pattern-model.md#failures-and-warnings) warns where it decided a
verdict: the warning "Short pattern" is raised when pattern pixels that are not yet on screen
cover more than 25% of the frame and no failure starts within the next 0.5 s.

Read as written, that condition holds for every large pattern in its first 0.5 s, including one
that stays. A pattern of 30.6% of the frame that stays still passes, because it is under the
stationary limit of 40%, so no failure follows, and the warning is raised although the time on
screen changed nothing. The same holds for every flowing pattern: in the synthetic set's
`drift-1-period-per-second`, which flows over the whole frame, the condition holds for the first
14 frames. A scene cut to a fence or a striped wall would warn at every cut. The tests that the set
expects to warn, `shown-14-frames` and `flash-once-12-frames`, are patterns that leave.

When is a pattern short?

## Decision Drivers

* A warning shows a case that an interpretation decided (the pattern model, "Failures and
  warnings"). A pattern that stays was not decided by the time on screen.
* The name of the warning and the tests that expect it: a pattern that left early.
* No change of a verdict: warnings never change one.

## Considered Options

* The condition as the table words it
* Only when the pattern left: the pattern pixels are not on screen over 25% when the span ends

## Decision Outcome

Chosen option: "Only when the pattern left: the pattern pixels are not on screen over 25% when
the span ends", because only then did the time on screen decide the verdict, and it keeps every
warning the synthetic set expects.

- A span of the warning is the frames at which the pixels not yet on screen are more than 25% of
  the frame, as before.
- At the first frame after the span, if the pattern pixels on screen, with the pairs a changing
  pattern needs, are more than 25% of the frame, the pattern stayed and the span raises no
  warning.
- A span that lasts to the end of the video raises the warning: the pattern was shown for less
  than 0.5 s.
- The rule that no failure may start within the next 0.5 s stays.

### Consequences

* Good, because a warning means that a pattern left before 0.5 s, which is the case the reading
  of the time on screen decided.
* Good, because scene cuts to large patterns that stay raise no warning.
* Bad, because a pattern over 25% that shrinks to just over 25% at the frame its time is up
  raises no warning, though part of it left early. The verdict is the same either way.

### Confirmation

`a_pattern_that_stays_on_screen_is_not_short` and
`a_pattern_over_40_percent_shown_for_14_frames_is_short` in
`crates/seizurecheck-core/tests/pattern/warnings.rs`, and the tests at five frame rates in
`crates/seizurecheck-core/tests/pattern/time.rs`.

## Pros and Cons of the Options

### The condition as the table words it

Warn whenever the pixels not yet on screen are over 25% and no failure follows within 0.5 s.

* Good, because it is the table's wording.
* Bad, because it warns on every large pattern that appears and stays under a limit, which the
  time on screen did not decide.

### Only when the pattern left: the pattern pixels are not on screen over 25% when the span ends

Warn only when the pattern did not become a pattern on screen once its time was up.

* Good, because the warning then names what its name says.
* Neutral, because it needs the on-screen pattern pixels of one more frame, which the area stage
  sums anyway.
