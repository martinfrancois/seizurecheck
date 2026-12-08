---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A red flash rule holds what differs from the luminance rule

Narrowed by [ADR 0210](0210-red-distances-are-compared-on-the-exact-fractions.md): the distance is
compared on the exact fractions u' and v' are, and its numerator and denominator are 16-bit
numbers.

## Context and Problem Statement

A rule set is data ([ADR 0054](0054-one-pass-core-with-rule-sets-as-data.md)), and its rule for
luminance flashes holds the clause, the critical difference, the lookback, the flash limit, the
merge interval, the admission rule and the area limit. Red flashes are counted apart from
luminance flashes, against the same count and the same area limit, with the same lookback, the
same runs and the same merge interval
([ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md)). Only the test
for a transition differs: a saturated red against a colour a chromaticity distance away, where
the luminance rule has a critical difference. Which fields does the red flash rule of a rule set
hold?

## Decision Drivers

* A threshold has one point of change: one named constant that cites its clause.
* A rule set must not be able to hold a red count that differs from its luminance count by
  accident.
* The Trace Center 2024 proposal has its own boundary for the distance, "0.2 or more"
  ([ADR 0017](0017-each-rule-set-keeps-its-own-boundaries.md)).
* A report must be able to say what the distance rests on
  ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)).

## Considered Options

* The red rule holds its clause, its chromaticity distance and the note on that distance
* The red rule is a second full flash rule
* One flash rule with a list of transition tests

## Decision Outcome

Chosen option: "The red rule holds its clause, its chromaticity distance and the note on that
distance", because every text that the project checks gives red flashes the limits of luminance
flashes, and a field that exists once can't disagree with itself.

* `RedFlashRule` has three fields: the clause a red failure names, the chromaticity distance as
  a fraction with its comparison, and the evidence note
  ([ADR 0069](0069-a-result-names-what-the-red-rule-rests-on.md)).
* ITU-R BT.1702-3 and Ofcom give no number for red and use the ISO definition
  ([ADR 0016](0016-iso-red-flash-definition-for-broadcast-standards.md)). Their rule sets refer
  to the distance constant of the ISO rule set, so the number is written once.
* The red share of 0.8 is not a field. It is the same in every text and lives in photometry,
  as the test `R >= 4 * (G + B)`.
* The analysis reads the lookback, the flash limit, the merge interval, the admission rule and
  the area limit of a red flash from the rule set's luminance rule.
* The distance is compared as `d2 * denominator^2` against `(numerator * 65,536)^2` in 128 bits,
  with "more than" or "or more" as the rule set says.

### Consequences

* Good, because a new rule set states its red rule in three lines.
* Good, because "more than 0.2" and "0.2 or more" are data. The Trace Center 2024 proposal needs
  no code.
* Bad, because a rule set whose red limits differ from its luminance limits needs a new field
  then. The NHK/JBA guideline is the known case: its relaxed tier does not apply to red.
* Neutral, because the two comparisons select the same pairs of colours at 0.2. The limit for the
  squared distance is 2^32 / 25 = 171,798,691.84 square units, which no pair of integer
  coordinates reaches exactly. Both stay in the data, because the texts differ and another
  number, such as 0.25, would tell them apart.

### Confirmation

`crates/seizurecheck-core/tests/rule_set.rs` has
`a_red_transition_needs_a_distance_of_more_than_0_2`,
`a_distance_of_0_2_or_more_selects_the_same_pairs_as_more_than_0_2` and
`the_two_comparisons_differ_at_a_distance_that_points_can_have`.
`crates/seizurecheck-core/tests/flash/red.rs` has a full frame at the nearest reachable squared
distances on both sides, 171,798,688 and 171,798,692.

## Pros and Cons of the Options

### The red rule holds its clause, its chromaticity distance and the note on that distance

The rest comes from the luminance rule of the same rule set.

* Good, because nothing is stated twice.
* Bad, because the reader of a rule set must know that red shares the other limits. The field's
  documentation says so.

### The red rule is a second full flash rule

Each rule set would state the lookback, the count, the merge interval and the area limit twice.

* Good, because a rule set with other limits for red would need no new field.
* Bad, because six numbers per rule set would have two points of change, and no text of today
  needs them to differ.

### One flash rule with a list of transition tests

The flash rule would hold a luminance test and a red test, and the analysis would loop over
them.

* Good, because a third kind of transition would be one more entry.
* Bad, because no third kind is planned, and the clause and the failures already differ per kind,
  so the list entries would grow into the first option under another name.

## More Information

The search for the nearest reachable distances: 171,798,689 to 171,798,691 are not sums of two
squares, 171,798,688 and 171,798,692 are. In 8-bit sRGB, (210, 96, 56) and (197, 73, 230) are
171,798,688 apart, and (197, 96, 37) and (194, 66, 217) are 171,798,692 apart. In each pair the
first colour is a saturated red and the two differ by less than 0.02 cd/m2.
