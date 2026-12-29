---
status: accepted
date: 2026-12-24
decision-makers: ["coding agent that coordinates the milestones to version 1.0.0 for martinfrancois, who has yet to confirm it"]
consulted: [interface review for issue 728, implementing coding agent]
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The JSON report says one thing in one way

Narrowed by [ADR 0730](0730-from-1-0-0-on-a-fix-is-breaking-only-if-it-changes-the-reports-contract.md):
from 1.0.0 on a field whose form or meaning is wrong can stay beside a second, correct one until the next major version.

## Context and Problem Statement

The JSON report used `end` in two ways. For a failure or a warning it is the last frame, which is part of it.
For a count in `transition_counts` it was the first frame after. In a file of 30 frames that fails at its frame
26 alone, the failure went from 26 to 26 and its count from 26 to 27. A program that cuts a failure out of a
video by the rule it learnt from the counts leaves the last failing frame in.

Three more things had two spellings or two forms. Some fixed values had hyphens, `top-field-first`, and others
underscores, `top_field_first`, for the same field order in the same report. A field without a value was null in
most places and missing in nine. And nothing said which texts a program may compare and which can be worded
better in the next release.

After 1.0.0 each of these can only be corrected with a new major version. Which form does each take
([issue 929](https://github.com/martinfrancois/seizurecheck/issues/929))?

## Decision Drivers

* A program that gets it wrong must not lose a failing frame.
* A reader learns one rule for the whole report.
* The wording of a text can get better without breaking anyone.

## Considered Options

* `end` is always the last frame, a count gets `until`, and every field is always there
* `end` is always the first frame after, and every field is always there
* Leave out each field without a value
* Leave the report as it is and explain it

## Decision Outcome

Chosen option: "`end` is always the last frame, a count gets `until`, and every field is always there", because the two
meanings then have two names and a program reads any field without a check.

* `end` of a failure and of a warning stays the last frame, included. The still, the frame number and the
  timecode of a failure are those of that frame, and a person looks for the frame they can see.
* `until` in `transition_counts` is the first frame after the stretch. The last stretch of a video goes to the end
  of the last frame, so a last frame alone could not say how long the count held. Where a time range
  ends before the video does, and at a last frame whose length the file does not state, the report knows no
  later time. A stretch that goes on there has an `until` inside its last frame. The schema says that the frame
  at `until` can be part of the stretch in these two places, and is not where the next stretch starts there.
* The duration limit of a relaxed tier had an `until` as well, a transition that is part of the flashing. It is
  now `last_transition`, and `since` is `first_transition`, so `until` has one meaning.
* Both ends of a time range are included. The schema says so, and says where times lie after `video.duration`.
* A value of a fixed list has underscores, everywhere. An identifier has hyphens: rule sets, interpretations and
  the entries of [ADR 0630](0630-one-list-with-ids-names-everything-a-pass-leaves-out.md). An identifier is also
  what the command line and the pages of this repository use.
* Every field is always in the report. It is null, or an empty list, where there is nothing to give. The schema
  requires each one. An object that comes in several forms, such as `viewing_condition`, has every field of the
  form its `source`, `type` or `status` names.
* Identifiers and fixed values keep their meaning in every later release, and a release can add new ones. The
  names of the colours keep theirs too, since seizurecheck writes them itself, most of them by FFmpeg's names.
  The names of the codec and the container come from FFmpeg and can change with it. The texts for people can
  change in any release: `name` and `short_name` of a rule set, `edition`, `title`, `applied_reading`,
  `summary`, `clause`, `text`, `assumption` and `reason`.

### Consequences

* Good, because a program can't take the `end` of a failure for the `until` of a count.
* Good, because a program reads any field without asking first whether it is there.
* Good, because the schema catches a field that goes missing, which it let pass while the field was optional.
* Bad, because every report is a little longer: a null for each field that has nothing to give.
* Bad, because a program that read one of the renamed values has to change. Before version 1.0.0 that is allowed
  ([ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md)).

### Confirmation

`every_field_is_always_in_the_report` and `every_value_of_an_enumeration_is_in_snake_case` in
`crates/seizurecheck-report/tests/schema.rs` read the schema. `a_count_goes_to_the_frame_after_the_last_failing_one`
in `crates/seizurecheck-cli/tests/dnxhr.rs` checks the file named above, and
`a_count_that_goes_on_at_the_end_of_a_range_stops_at_that_end` checks it with a range.

## Pros and Cons of the Options

### `end` is always the last frame, a count gets `until`, and every field is always there

The names tell the two kinds of end apart, and a field without a value is null or an empty list.

* Good, because `end` stays what a person looks for: the frame with its picture, its number and its timecode.
* Bad, because a program that adds up the length of a failure still has to add its last frame.

### `end` is always the first frame after, and every field is always there

Failures and warnings end where the counts end today.

* Good, because a length is a subtraction.
* Bad, because the end of a failure is then a frame that shows nothing wrong, and after the last frame of the
  video there is no such frame.

### Leave out each field without a value

A report holds only the fields that have something to say.

* Good, because the report is shorter.
* Bad, because a reader can't tell a field without a value from one that this version does not have.

### Leave the report as it is and explain it

The schema describes both meanings of `end` and which field can be missing.

* Good, because nothing breaks.
* Bad, because who reads one description does not know that there is another.
