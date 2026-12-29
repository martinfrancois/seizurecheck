---
status: superseded by [ADR 0732](0732-the-report-of-version-1-0-0-has-schema-version-5-0.md)
date: 2026-12-28
decision-makers: [implementing coding agent]
consulted: [coding agent that coordinates the milestones to version 1.0.0 for martinfrancois]
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report of version 1.0.0 has schema version 4.1

Superseded by [ADR 0732](0732-the-report-of-version-1-0-0-has-schema-version-5-0.md): the identifiers of the
rule sets changed before the release, so the version is 5.0.

## Context and Problem Statement

[ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md) raises the major number of
`schema_version` when a field goes away or changes its meaning, and the minor number when a field or a fixed value is
added. Version 0.7.1 writes 4.0. The changes for version 1.0.0 added values one by one and left the number as it was.
Which number do all of them together need?

Without its descriptions, the schema differs from that of 0.7.1 in three fixed values and in nothing else:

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

* A program that stops at another major number must not stop without a reason.
* A program that goes on must not read a value wrongly.

## Considered Options

* 4.1, once for everything since version 0.7.1
* 5.0, because `video.dropped_pictures` now has a value for VVC
* 4.0, as the reports kept until now

## Decision Outcome

Chosen option: "4.1, once for everything since version 0.7.1", because every change is an addition by the rule of
ADR 0060.

* The three values are new, and no older one changed its meaning.
* `video.dropped_pictures` still names pictures that FFmpeg didn't return and that the verdicts say nothing about.
  For HEVC nothing changes. For VVC null meant that nobody had looked, so a program loses nothing it had. It gets
  one more notice.
* Colours, field orders and kinds of failure are named with values that a program already had to handle.
* `largest_flash_areas` follows the rule that the schema of 4.0 already states for the relaxed tier. Which flash uses the
  tier is a matter of the analysis, whose version went up.

### Consequences

* Good, because a program that checks the major number, as
  [Automatic pipeline](../automatic-pipeline.md) shows, reads the reports of version 1.0.0 without a change.
* Bad, because a program that compares the whole version with 4.0, or checks each report against a stored schema of
  4.0, refuses them until it has the new schema.
* Bad, because a program that took null in `video.dropped_pictures` for "not HEVC" is wrong for VVC.
* Bad, because a program that takes the count for lost pictures can be wrong for VVC, where it includes pictures that
  are not to be shown.

### Confirmation

On 2026-12-28, version 0.7.1 and [state 11](../performance.md#states-of-the-code-between-070-and-100), which has
all changes named above but still writes 4.0, checked the same 1,445 test files of this repository. With the
version number set aside:

* The new schema accepts all 655 reports of version 0.7.1.
* The schema of 0.7.1 refuses 19 of the 640 reports of state 11: 3 for `interlaced`, and 16 for the origin of the
  field order.
* No field that a report of 0.7.1 had is missing in the reports of state 11.
* Of the files, 611 have a report from both. 44 have one only from 0.7.1 and 29 only from state 11, because
  some files now get no verdict, and others now get one.

Each file was checked with the default options, so without a time range and without a stated screen.

`schema_version_in_the_schema_is_the_one_reports_carry` in `crates/seizurecheck-report/tests/schema.rs` holds the
number, and `checked_in_schema_matches_the_types` keeps the schema equal to what the program writes.

## Pros and Cons of the Options

### 4.1, once for everything since version 0.7.1

The minor number goes up by one for all additions of the release together.

* Good, because the number says what a reader has to do: ignore what it doesn't know, and go on.
* Good, because no two different released schemas share a number.
* Bad, because builds from source between the two releases wrote the new values under 4.0.

### 5.0, because `video.dropped_pictures` now has a value for VVC

The description in 4.0 says that the field is null for any codec but HEVC, and that sentence no longer holds.

* Good, because a program that relied on that sentence would stop and be looked at.
* Bad, because every other program would stop too, for a field that means the same for HEVC and only adds a
  notice for VVC.

### 4.0, as the reports kept until now

The number stays, and only the schema file changes.

* Good, because no program has to change.
* Bad, because a report with a new value fails the check against the released schema of its own version, which
  ADR 0060 promises to work.

## More Information

An addition that lands before version 1.0.0 is released stays under 4.1, as no release has that number yet. A change
that needs 5.0 by ADR 0060 replaces it. Compare the reports again then.
