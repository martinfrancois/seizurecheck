---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A result names what the red rule rests on

## Context and Problem Statement

Two parts of the red flash rule stand on less than the rest of the analysis. The chromaticity
distance of 0.2 has little published evidence behind it, and martinfrancois asked that reports say
so ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)). And a change between a
saturated red and black counts as a red transition, a stricter reading that no text and no Trace
video settles
([ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)). The core
gives a result, and a later change maps it to the report. What does a result carry so that a
report can state both?

## Decision Drivers

* A verdict lists every interpretation it relied on, and none it did not.
* Under ISO 9241-391 the distance of 0.2 is the text's own number, so it is no interpretation
  there.
* The statement about the evidence must be the same wherever it is printed.
* The core must not compute a second verdict to learn what a verdict depended on.

## Considered Options

* An evidence note on the red rule, and the reading of black as an interpretation that is listed
  when a red transition against black was found
* One interpretation for the thin evidence, listed with every verdict
* Leave both statements to the report

## Decision Outcome

Chosen option: "An evidence note on the red rule, and the reading of black as an interpretation
that is listed when a red transition against black was found", because it puts each statement
where it is true: the note with the number it is about, under every rule set, and the reading of
black only on results that used it.

* `EvidenceNote` holds an id, one sentence for a report and the path of the decision record. The
  red rule of every rule set carries the note `red-distance-has-thin-evidence`, which points to
  ADR 0016. A report prints it with a red failure and where it lists the limits it checked.
* ITU-R BT.1702-3 and Ofcom list the interpretation `red-flash-by-the-iso-definition` with every
  verdict, because their texts give no number for red at all. ISO 9241-391 does not list it.
* All three list `red-on-linear-light-counted-apart` with every verdict.
* A result lists `red-against-black-counts` when at least one pixel of the video had a red
  transition against a colour without light, whether or not the verdict would have been another
  without those transitions.

### Consequences

* Good, because the report needs no knowledge of red flashes to print the note: it reads it from
  the rule set of the result.
* Good, because a video without a change between red and black does not list a reading it never
  used.
* Bad, because `red-against-black-counts` can appear on a pass, and on a fail that other
  transitions would have caused alone. It then says more than the verdict needs. Listing it only
  when the verdict depends on it would take a second count of red transitions without the ones
  against black, 29 bytes per pixel and counting stage.
* Neutral, because the note is no interpretation and does not appear in the list of
  interpretations. A report that prints only that list does not show it.

### Confirmation

`crates/seizurecheck-core/tests/rule_set.rs` has
`every_red_rule_says_that_its_distance_rests_on_thin_evidence`.
`crates/seizurecheck-core/tests/flash/red.rs` has `a_verdict_that_counted_red_against_black_says_so`,
and `crates/seizurecheck-core/tests/flash/analyzer.rs` checks the interpretations of a result per
rule set.

## Pros and Cons of the Options

### An evidence note on the red rule, and the reading of black as an interpretation that is listed when a red transition against black was found

The note is data of the rule. The reading of black follows the pattern of the merge of fast
flashes, which is listed only when a run merged.

* Good, because ISO 9241-391 gets the note without an interpretation it does not need.
* Bad, because a result has two places that a report must read.

### One interpretation for the thin evidence, listed with every verdict

The list of interpretations would hold an entry such as "the distance of 0.2 rests on thin
evidence".

* Good, because one list holds everything.
* Bad, because under ISO 9241-391 the number is the standard's, and an interpretation is a choice
  where a standard gives no measurable value. The entry would be wrong there.

### Leave both statements to the report

The core would list nothing, and the report would hold the texts.

* Good, because the core stays smaller.
* Bad, because the report can't know whether a red transition against black occurred.
* Bad, because the text about the evidence would live far from the constant it is about.
