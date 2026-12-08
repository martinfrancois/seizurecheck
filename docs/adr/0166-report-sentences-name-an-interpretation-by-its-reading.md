---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Report sentences name an interpretation by its reading

Narrowed by
[ADR 0289](0289-the-motion-note-says-that-a-failure-from-motion-alone-may-be-a-false-alarm.md):
the motion note also says that a failure from motion alone may be a false alarm and that the
flashing is real where an area lights up and goes dark in place.

Narrowed by [ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md): the summary no longer lists the interpretations; the reports
still name each by its reading.

## Context and Problem Statement

[ADR 0165](0165-a-failure-says-which-interpretations-it-rests-on.md) has a failure say which
interpretations it rests on, in sentences such as "This failure rests on `<id>` alone". The
identifiers are made for lookup, and in the middle of a sentence they read as code: "seizurecheck does
not evaluate the lenient readings of srgb-content-on-a-200-cd-m2-screen, transition-within-66-ms,
..." ([issue 122](https://github.com/martinfrancois/seizurecheck/issues/122)).

[ADR 0158](0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md) gave the
words of `motion-counts-as-flashing`: motion, lights that are lit in turn and noise make balanced
transitions, and "The still frames of the HTML report show which it is." Words that turn from
black to white while their background turns from white to black flash, and all of their
transitions are balanced, so they carry the note. A reader who learns from the note that motion
makes such transitions may dismiss a real flash
([issue 123](https://github.com/martinfrancois/seizurecheck/issues/123)). Inside the HTML report the
last sentence points at the HTML report as if it were another document
([issue 120](https://github.com/martinfrancois/seizurecheck/issues/120)).

How does a report sentence name an interpretation, and what do the words of the motion note say?

## Decision Drivers

* A reader needs the reading the verdict rests on, in words, and the identifier to look it up.
* One table holds each interpretation's reading for a reader. ADR 0165's table already gives the
  applied reading of every interpretation of a rule set; a second list would drift from it.
* No verdict, number, result digest or analysis version changes.
* The motion note never says that a failure is motion, and never invites a reader to take a
  failure for one.

## Considered Options

* The applied reading with the identifier in parentheses
* The title of the interpretation
* The identifier alone, set as code

## Decision Outcome

Chosen option: "The applied reading with the identifier in parentheses", because it is the only
one that gives a reader a short phrase that fits in a sentence and keeps the identifier for
lookup, from a list the repository already holds.

* Each interpretation of a rule set carries its applied reading, the text of the "Applied reading"
  column of ADR 0165's table. The test
  `the_record_gives_every_interpretation_the_applied_reading_the_code_gives_it` reads the table and
  fails when the code and the column differ, so the code's copy of the words cannot drift from
  the table, as with the classes of the same table.
  `four-rule-sets-judge-patterns` has two rows there; the reading follows the rule set's class, as
  the table does.
* The decoder's interpretations are not in that table, because ADR 0165 lists the interpretations
  of the rule sets. Each carries its reading next to its title and record in the decoder's code.
* The JSON report gives the reading in a new field `applied_reading` of each interpretation. The
  field is an addition, so the schema goes from version 2.3 to 2.4
  ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)).
* The sentences under a failure, in the summary and the HTML report, name each interpretation as
  "`<applied reading>` (`<id>`)". For example: "This failure rests on one interpretation alone,
  and under its lenient reading seizurecheck would not report it: the 9 frames are 360 ms, 9 frames at
  25 frames per second (nine-frames-are-360-ms)." The summary's list of interpretations gives each
  identifier next to its record.

The motion note keeps the eighth of ADR 0158 for when it appears. Its words become: "Transitions
are balanced where about as many pixels turned brighter as darker in the same frame. Motion makes
such transitions. So do areas that flash in opposite directions, such as words that turn from
black to white while their background turns from white to black, or lights that are lit in turn,
and so does noise. seizurecheck counts all of them as flashing, and the verdict is a fail either way.
The still frames of the HTML report show which it is." The summary and the JSON report give these
words. The HTML report ends them with "The still frames of this report show which it is.", in the
note under a failure and in its list of interpretations.

### Consequences

* Good, because a sentence under a failure reads as a sentence, and the identifier still leads to
  the record.
* Good, because a reader of the motion note learns that real flashing balances too and that the
  verdict does not change with the cause.
* Bad, because a sentence that names several interpretations grows long. The summary's lines get
  longer too.
* Neutral, because readers of the JSON report may ignore the new field, as ADR 0060 lets them.

### Confirmation

* `cargo test -p seizurecheck-core --test rule_set the_record_gives_every_interpretation` holds the
  code to both columns of ADR 0165's table.
* `cargo test -p seizurecheck-core --test flash text_that_flashes_against_its_background` checks that
  counter-phase flashing balances in full and names `motion-counts-as-flashing` under every rule
  set.
* `cargo test -p seizurecheck-cli --test findings text_that_flashes_against_its_background_carries_the_note_in_every_report`
  checks the words of the note in the summary, the JSON and the HTML report.

## Pros and Cons of the Options

### The applied reading with the identifier in parentheses

Name each interpretation by the reading seizurecheck applies, taken from ADR 0165's table, followed by
its identifier in parentheses.

* Good, because the reading is a phrase made for a sentence, and the table already has one per
  interpretation.
* Good, because the identifier stays for lookup in the list under the rule set and in the JSON.
* Bad, because the JSON report gains a field and the schema a minor version.

### The title of the interpretation

Name each interpretation by its title, the words the list of interpretations gives.

* Good, because every interpretation has one already, and the report needs no new field.
* Bad, because some titles run to several sentences, such as the motion note, and do not fit in
  a list inside a sentence.

### The identifier alone, set as code

Keep the identifier and set it in a code font in the HTML report.

* Good, because nothing new is needed.
* Bad, because a reader still meets a name made for lookup instead of a reading, and the summary
  has no code font.

## More Information

The other sentences changed with this record need no decision of their own: the relaxed-tier
warning says that the flashing of its time span stays within the limits only under the relaxed
tier ([issue 119](https://github.com/martinfrancois/seizurecheck/issues/119)), and a failure for scene
changes gives its limit with its count and area instead of "Limit: scene changes"
([issue 121](https://github.com/martinfrancois/seizurecheck/issues/121)). The OpenSpec change
[say-report-sentences-as-a-reader-reads-them](../../openspec/changes/archive/2026-11-15-say-report-sentences-as-a-reader-reads-them/proposal.md)
holds them.
