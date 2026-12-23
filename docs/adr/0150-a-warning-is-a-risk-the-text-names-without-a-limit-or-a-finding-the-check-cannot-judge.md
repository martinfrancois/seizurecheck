---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A warning is a risk the text names without a limit, or a finding the check can't judge

Narrowed by [ADR 0463](0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md): a possible flash on a moving
object is a seventh kind, a finding the check does not count.

Narrowed by [ADR 0531](0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md): an area
close to its limit still draws no warning, and the reports give the largest one with its time.

Narrowed by [ADR 0533](0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md):
a flash on an area that the text allows as a share of the frame, and that is large in the view on the
screen assumed, is an eighth kind and a fourth case.

## Context and Problem Statement

The report lists warnings per rule set, apart from the failures, and a warning never changes a
verdict. The analysis now gives six kinds: extended flashing
([ADR 0051](0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md)), a pass
through the NHK/JBA relaxed tier
([ADR 0087](0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)),
and four from the pattern check: patterns that add up, an uncounted pattern, a flowing pattern
and a short pattern (the [pattern model](../architecture/pattern-model.md#failures-and-warnings)).
[Issue 35](https://github.com/martinfrancois/seizurecheck/issues/35) named more candidates: a count
within one transition of the limit, an area within a percentage point of its limit, and a frame
rate so low that a flash can't be counted. Which conditions give a warning?

## Decision Drivers

* A warning must trace to the text or to a limit of the check, as a failure does
  ([ADR 0008](0008-standards-text-decides-over-harding.md)).
* A reader must not have to learn a threshold that no text and no measurement supports.
* No result the analysis produces may be dropped.

## Considered Options

* Warn of what the text names without a limit and of what the check can't judge
* Also warn of near misses
* Also warn of a low frame rate

## Decision Outcome

Chosen option: "Warn of what the text names without a limit and of what the check can't judge",
because each such warning says something the verdict can't, and its condition comes from the text
or from the check itself.

A condition gives a warning when one of these holds:

* The text names a risk and gives no limit for it: extended flashing under ITU-R BT.1702-3, Ofcom
  and ISO 9241-391.
* The verdict passes only through an allowance of the text: the NHK/JBA relaxed tier.
* The check found something over a limit that it does not count, so it can't say whether the
  text's limit is broken: patterns that add up, an uncounted pattern, a flowing pattern and a
  short pattern.

A new kind of warning needs a record that says which of the three it is. Near misses and a low
frame rate give none:

* A count or area close to its limit is in the failure's measurements and, for a passing video,
  belongs in the transition count over the whole video
  ([issue 33](https://github.com/martinfrancois/seizurecheck/issues/33)). A margin of one transition or
  one percentage point is a number of seizurecheck's own, and the extended-flashing warning already
  covers flashing near the limit that lasts.
* Frames further apart than 66 ms are compared all the same. That is part of the interpretation
  `transition-within-66-ms`, which every verdict names
  ([ADR 0194](0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md)),
  so the report already says so.

### Consequences

* Good, because each warning points to a clause or to a limit of the check.
* Good, because a reader is not told of near misses by a threshold no text has.
* Bad, because a passing video that came within one transition of the limit draws no warning;
  the count chart of [issue 33](https://github.com/martinfrancois/seizurecheck/issues/33) is where that
  shows.

### Confirmation

`WarningKind` and `PatternWarningKind` in `crates/seizurecheck-core` hold the six kinds, and the
mapping test in `crates/seizurecheck-cli/src/mapping.rs` names each, so a new kind stops the build
until it is mapped and recorded.

## Pros and Cons of the Options

### Warn of what the text names without a limit and of what the check can't judge

A warning comes from a risk the text names without a limit, a pass through an allowance of the
text, or a finding the check does not count, as the decision outcome lists.

* Good, because every warning has a source.
* Bad, because near misses are only seen in the numbers.

### Also warn of near misses

A count within one transition of the limit, or an area within one percentage point, gives a
warning.

* Good, because a reader sees at once that a video almost failed.
* Bad, because the margin has no source, and on footage that flashes now and then it would warn
  often.

### Also warn of a low frame rate

A video whose frames are further apart than the lookback gives a warning.

* Good, because a reader learns that the frame rate limits what can be counted.
* Bad, because the interpretation the verdict relies on already says it, so the report would say
  it twice.
