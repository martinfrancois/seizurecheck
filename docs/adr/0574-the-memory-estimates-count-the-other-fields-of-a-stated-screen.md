---
status: accepted
date: 2026-12-24
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The memory estimates count the other fields of a stated screen

Narrowed by [ADR 0576](0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md):
the figures of the rule sets that measure a 10 degree field are set anew, and the Trace proposal no longer
goes over its second estimate. Its first counts 190 bytes per pixel on a stated screen in place of 110.

## Context and Problem Statement

With `--screen` and `--distance`, WCAG 2.3.1 is measured in two 10 degree fields and the Trace
proposal in three
([ADR 0445](0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md)). For a range
of distances they are measured from both ends, which makes four and six
([ADR 0590](0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md)).
Each other field adds states to the analysis. The estimates of
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md) depend on the
picture size, the rule sets and the frame rate only, so on a stated screen an analysis can hold more
than the second estimate with no warning
([issue 825, the memory estimates omit the extra windows](https://github.com/martinfrancois/seizurecheck/issues/825)).

How do the estimates count the other fields?

## Decision Drivers

* No real clip measured goes over the second estimate.
* The refusal, the warning and the start of the parallel pass use the same estimate.
* The estimate follows by itself when a rule set gets another field.

## Considered Options

* Count a rule set once for each field it measures
* A figure of its own for each other field
* One higher figure for every stated run

## Decision Outcome

Chosen option: "Count a rule set once for each field it measures", because the core already lists
the fields and no new figure has to be measured and kept up to date.

`AreaLimit::other_fields` in the core gives the other fields under a viewing condition, for a range of
distances with every field from the farthest one. The analysis builds its states from that list and
the estimate counts the same list. The default viewing condition
and `--shown-at` have none, so their estimates stay. The other fields come on top of the most that
all six rule sets are held to, because that figure was measured without them.

Peaks of the release build in one pass on 24 December 2026, `--threads 4 --no-html --json`, 1920 by
1080, in bytes per pixel above the 160 MB that every analysis holds, flash maps included. The stated
screen is `--screen 509x286mm` with `--distance 711mm`, and for the range `--distance 500mm..711mm`. One
run each, on a machine shared with other work, on the code of version 0.6.0 with the changes of issues
[54](https://github.com/martinfrancois/seizurecheck/issues/54) and
[824](https://github.com/martinfrancois/seizurecheck/issues/824), before
[ADR 0642](0642-bound-feature-film-memory-with-disk-spilled-stills-bitsliced-maps-and-allocator-tuning.md).
The stroboscope is the clip of a stroboscope on a moving
arm, the other two are those of
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md):

| Rule sets | Viewing | Stroboscope | Fast cuts | Stripes, 10-bit | Second estimate |
| --- | --- | ---: | ---: | ---: | ---: |
| WCAG 2.3.1 | default | 132 | 116 | 256 | 300 |
| WCAG 2.3.1 | stated | 138 | 114 | 217 | 535 |
| WCAG 2.3.1 | range | 242 | 191 | 366 | 1,005 |
| Trace proposal | default | 60 | 39 | 209 | 190 |
| Trace proposal | stated | 188 | 132 | 459 | 440 |
| Trace proposal | range | 369 | 288 | 840 | 815 |
| both | default | 198 | 163 | 383 | 440 |
| both | stated | 330 | 255 | 614 | 925 |
| both | range | 603 | 485 | not measured | 1,770 |

Without the other fields, the second estimate would lie below the peaks of the stripes for the Trace
proposal and for both. For the range it would lie below those of the stripes under WCAG 2.3.1 too, and
below those of the two real clips under the Trace proposal and under both.

All six rule sets on the stripes at 1280 by 720 took 1,315 bytes per pixel under the default viewing
condition, 1,603 on the stated screen and 2,137 for the range, where the second estimate counts 1,665,
2,150 and 2,995.

The stripes fail WCAG 2.3.1 under the default viewing condition and pass it on the stated screen, so
the 217 bytes are not the peak of a second field with a failure.

### Consequences

* Good, because the warning on a stated screen comes when it is due.
* Bad, because a stated run is refused or warned about from a smaller picture on: at 1920 by 1080
  under all six rule sets with a report the estimates rise from 2.6 and 3.7 GB to 2.9 and 4.7 GB, and
  for a range of distances to 3.4 and 6.4 GB.
* Bad, because the stripes under the Trace proposal alone stay up to 25 bytes per pixel above the
  second estimate, by default as on a stated screen. The figure of that rule set is too low, not the
  number of its fields. A change of its own measures all estimates again.
* Bad, because the first estimate stays too low for the Trace proposal alone on a stated screen. It
  counts 110 bytes per pixel with the flash map, and the two real clips above took 188 and 132. With
  0.4 GB available at 1920 by 1080 the analysis starts with a warning, though it needs up to 0.2 GB
  more.
* Neutral, because the parallel pass of a stated run needs more available memory to start.

### Confirmation

`a_stated_screen_counts_each_other_field_of_a_rule_set`,
`a_range_of_distances_counts_every_field_from_both_ends`,
`the_flash_maps_come_on_top_of_the_other_fields`,
`a_size_shown_at_needs_what_the_default_viewing_condition_needs` and
`the_warning_and_the_refusal_count_the_fields_of_a_stated_screen` in
`crates/seizurecheck-cli/src/memory.rs`, `a_stated_screen_warns_of_the_memory_its_other_fields_need`
in `crates/seizurecheck-cli/tests/cli.rs`,
`the_parallel_pass_of_a_stated_screen_waits_for_the_memory_of_its_other_fields` in
`crates/seizurecheck-cli/src/run.rs`, and
`only_a_stated_screen_adds_fields_and_only_to_the_rule_sets_that_measure_a_window` in
`crates/seizurecheck-core/tests/rule_set.rs`.

## Pros and Cons of the Options

### Count a rule set once for each field it measures

The option chosen, described above.

* Good, because the count comes from the rule sets as data.
* Bad, because a rule set's figure is not what one more field adds. The fields share some stages, so
  the second estimate counts more than they hold.

### A figure of its own for each other field

Measure what the second field of WCAG and the second and third of the Trace proposal add.

* Good, because the estimate is closer to the peak.
* Bad, because it adds four figures, and each change of the analysis has to measure them again.

### One higher figure for every stated run

Add a fixed number of bytes per pixel whenever a screen is stated.

* Good, because it is the simplest rule.
* Bad, because the rule sets that measure the whole frame hold nothing more on a stated screen and
  would be refused earlier for no reason.
