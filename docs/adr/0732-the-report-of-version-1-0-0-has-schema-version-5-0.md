---
status: accepted
date: 2026-12-28
decision-makers: [implementing coding agent]
consulted: [coding agent that coordinates the milestones to version 1.0.0 for martinfrancois]
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report of version 1.0.0 has schema version 5.0

Narrowed by [ADR 0730](0730-from-1-0-0-on-a-fix-is-breaking-only-if-it-changes-the-reports-contract.md):
an identifier of an interpretation, an evidence note or an entry in `not_covered` can stop appearing when what it names
is gone. That is no break.

## Context and Problem Statement

[ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md) raises the major number of
`schema_version` when a field goes away, is renamed or changes its meaning, and the minor number when a field or a fixed
value is added. Version 0.7.1 writes 4.0. Since then the identifiers of the rule sets have got their edition
([ADR 0731](0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md)), and there are additions. Which
number do all of them together need?

The identifiers are in `rule_sets[].id` and in each `rule_set` that refers to one. The schema has no list of them, so it
doesn't show the change. A program that looks for `ofcom` finds nothing.

This record replaces [ADR 0720](0720-the-report-of-version-1-0-0-has-schema-version-4-1.md), which chose 4.1 while every
change since version 0.7.1 was an addition. The additions are three fixed values:

| Field | New value | Before |
| --- | --- | --- |
| `video.scan` | `interlaced` | `progressive`, because the decoder flags nothing |
| `presentation.field_order_origin` | `picture_header` | These fields were not measured |
| `presentation.field_order_origin` | `coded_order` | These fields were not measured |

The schema can't show the other changes. These fields have the same form and values as before, for more files or in
other cases:

* `video.dropped_pictures` was null for every codec but HEVC. It now counts pictures of VVC too, also those that the
  stream marks as not to be shown, which never count for HEVC. `video.start_left_out` names a start that VVC left
  out ([ADR 0625](0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md)).
* `video.unstated_length` also has the animated WebP that states no length
  ([ADR 0615](0615-an-animated-webp-is-held-against-the-length-its-header-states.md)).
* `video.scan` names the field order of files that it called `progressive` before
  ([ADR 0623](0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md),
  [ADR 0624](0624-the-fields-of-uncompressed-avid-video-are-measured-in-the-order-they-are-stored.md),
  [ADR 0626](0626-a-picture-that-says-it-holds-two-fields-is-interlaced.md)).
* `video.colour` holds the colours of the first picture where the colours change partway. Such a video had no report
  before ([ADR 0614](0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md)).
* A failure of the kind `red_flash` can have the limit `moving_flashes`, which only `luminance_flash` had
  ([ADR 0601](0601-a-red-flash-that-moves-is-counted-over-the-whole-frame.md)).
* `largest_flash_areas` leaves out luminance flashes once one of them used the relaxed tier. A flash that moves
  can now use the tier too
  ([ADR 0600](0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md)).

## Decision Drivers

* A program that must change to read the report has to stop, and not go on without a verdict it looks for.
* A program that needs no change must not stop without a reason.

## Considered Options

* 5.0, once for everything since version 0.7.1
* 4.1, as the additions alone would need

## Decision Outcome

Chosen option: "5.0, once for everything since version 0.7.1", because every program that finds a rule set by its
identifier has to change. Identifiers keep their meaning in every later release
([ADR 0631](0631-the-report-says-one-thing-in-one-way.md)), so
one that goes away is a break like a field that goes away, which needs a new major number under ADR 0060.

* No release has 4.1, so the descriptions of the new values say "since schema version 5.0".
* The additions stay additions. A program that goes through all entries of `rule_sets` without comparing an `id` needs to
  change only the major number it accepts.

### Consequences

* Good, because a program that checks the major number, as [Automatic pipeline](../automatic-pipeline.md) shows, stops with
  the version as its reason.
* Bad, because every program that checks the number has to change, also one that never reads an `id`.

### Confirmation

The comparison in ADR 0731 found no difference between the reports before and after the new identifiers, apart from the
names and the number 5.0. The comparison with the reports of version 0.7.1 is in ADR 0720.

`schema_version_in_the_schema_is_the_one_reports_carry` in `crates/seizurecheck-report/tests/schema.rs` holds the
number, and `checked_in_schema_matches_the_types` keeps the schema equal to what the program writes.

## Pros and Cons of the Options

### 5.0, once for everything since version 0.7.1

The major number goes up by one for all changes of the release together.

* Good, because a program notices the renamed identifiers before it looks for one.
* Good, because the step comes with version 1.0.0, when a user expects one.

### 4.1, as the additions alone would need

The minor number goes up, as ADR 0720 decided before the identifiers changed.

* Good, because a program that checks the major number would go on.
* Bad, because it would go on to look for `ofcom` and find no such rule set.

## More Information

An addition that lands before version 1.0.0 is released stays under 5.0, as no release has that number yet.
