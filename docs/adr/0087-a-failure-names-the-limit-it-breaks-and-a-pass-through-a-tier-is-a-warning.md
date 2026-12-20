---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A failure names the limit it breaks, and a pass through a relaxed tier is a warning

Narrowed by [ADR 0407](0407-vivid-red-inside-the-flash-area-refuses-the-nhk-jba-relaxed-tier.md):
a use of the NHK/JBA relaxed tier draws no warning if a red transition rules out the tier
on any frame of that use.

## Context and Problem Statement

A failure is one unbroken span of frames with the kind of flash and the clause it breaks
([ADR 0066](0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md)). Under the
five rule sets so far a clause has one limit, so kind and clause say what broke. The NHK/JBA
guideline does not fit that
([ADR 0050](0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md)): its rule
1 (3) has three limits, its rule 2 limits scene changes, which are neither a luminance flash nor
a red flash, and flashing that stays within rule 1 (3) passes but has to be reported. What does a
result hold for these three cases?

## Decision Drivers

* A report must be able to say which limit a video breaks and from when, in plain words.
* Five rule sets and their tests read the failure and the result, so a change to either type
  has to be an addition.
* The glossary already defines a warning as a finding that does not change the verdict, with the
  pass under the relaxed tier as an example.
* What a failure reports stays what ADR 0066 decided.

## Considered Options

* A limit on every failure, scene changes as luminance flash failures of their own clause, and
  warnings as spans
* One failure per use of the tier, with the set of limits it broke
* A third kind of flash for scene changes
* A flag on the result in place of warnings

## Decision Outcome

Chosen option: "A limit on every failure, scene changes as luminance flash failures of their own
clause, and warnings as spans", because it adds one field to a failure and one list to a result,
leaves the kinds of flash as they are, and lets a report date each broken limit on its own.

* A failure holds the limit it breaks: the flash limit, the flashes, the strength or the duration
  of a relaxed tier, or the limit on scene changes. Under a rule set without a tier and without a
  rule for scene changes it is always the flash limit.
* Each limit of a tier has spans of its own. Flashing that is too strong from frame 8 and too
  fast from frame 12 gives two failures.
* A failure for the duration holds the two transitions the duration runs between, each with its
  position and timestamp. It starts at the first frame at which they are more than the tier's
  longest duration apart, and the later one moves on while the failure lasts.
* A failure of a tier reports the transition limit plus one of the limit it breaks, 11 for the
  flashes and 7 for the others, and the area that is over the area limit for it: the pixels with
  more than ten runs, the pixels with a strong run, or the flash area.
* A failure for scene changes is a luminance flash failure with the clause of the scene-change
  rule. It reports the run limit plus one, the most pixels that took part in one scene change of
  the span, and the whole frame as its bounds.
* A result lists warnings, each an unbroken span of frames with a kind, a clause, the largest
  flash area and its bounds. A span of frames at which the flash area is over the area limit of
  a rule set with a tier draws one warning when no frame of it breaks a limit of the tier. When
  any frame does, the span draws none: that flashing did not pass.
* Where failures begin at the same frame, the flash limit of luminance flashes comes first, then
  the limits of a tier in the order flashes, strength, duration, then red flashes, then scene
  changes.
* The interpretation `relaxed-tier-above-three-flashes` is listed when the flash area was over
  the area limit at some frame, whether the tier then passed the flashing or failed it.
* A tier and scene changes are measured on the whole frame, from every transition. A warning has
  no window for that reason. The analysis refuses a rule set that combines either with an area
  limit in a window or with an admission rule, with an error when it is set up. No rule set has
  that combination, and none of the texts asks for it.

### Consequences

* Good, because a report can print "more than 5 flashes within one second from frame 12" and
  "flashing for more than 2 seconds, from frame 3 to frame 64" without working anything out.
* Good, because the warning for extended flashing can join the same list later.
* Good, because code that reads the kind of a failure keeps working.
* Bad, because a failure for scene changes says "luminance flash", so a report has to read the
  limit before it words the failure.
* Bad, because flashing that breaks two limits of the tier gives two failures over the same
  frames.
* Neutral, because the five pinned digests of the other rule sets keep their value: the digest
  text of a failure for the flash limit is the one it was.

### Confirmation

`crates/seizurecheck-core/tests/flash/nhk_jba/results.rs` holds what each failure and the warning
report, and the order of failures that begin at the same frame.

## Pros and Cons of the Options

### A limit on every failure, scene changes as luminance flash failures of their own clause, and warnings as spans

A failure gains a field with the limit, a result gains a list of warnings.

* Good, because both changes are additions.
* Good, because each limit has its own first and last frame.
* Bad, because the kind of a failure for scene changes needs the limit to be understood.

### One failure per use of the tier, with the set of limits it broke

A span of flashing above the flash limit is one failure that lists every limit of the tier it
broke.

* Good, because one stretch of flashing is one failure.
* Bad, because the failure can't say from which frame each limit was broken.
* Bad, because a failure would begin before any limit is broken, or its first frame would be the
  first broken limit's and say nothing of the others.

### A third kind of flash for scene changes

`FlashKind` gains a variant for scene changes.

* Good, because the kind alone says what the failure is about.
* Bad, because a scene change is no flash, and the glossary keeps the two apart.
* Bad, because every piece of code that holds one state per kind of flash changes, also for
  the five rule sets that have no rule for scene changes.

### A flag on the result in place of warnings

A result says whether the relaxed tier was used.

* Good, because it is one bit.
* Bad, because a report can't say when and where the flashing was.
* Bad, because the warning for extended flashing would need a second mechanism.
