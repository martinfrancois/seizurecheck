# Design

## Context

An interpretation of a rule set is a constant in `seizurecheck-core` with an identifier, a title (the
words a report lists) and a record. ADR 0165's table gives each one its applied reading, its
lenient reading and its class, and a test holds the classes in the code to the table. The
decoder's interpretations live in `seizurecheck-cli` and are not in the table. The report crate has
its own model, which the command fills (ADR 0061), and the summary uses the report crate's
sentences so that both say the same.

## Goals / Non-Goals

**Goals:**

- Sentences that say what seizurecheck found, in the words of the glossary.
- One list of applied readings: ADR 0165's table, held to the code by a test.
- No verdict, number, result digest or analysis version changes.

**Non-Goals:**

- When the motion note appears. ADR 0158's eighth stays.
- The decoder's error messages. A refusal names the file's path twice and counts frames from 0,
  and those words belong with the decoder's checks in `seizurecheck-decode`, not with the reports
  ([issue 126](https://github.com/martinfrancois/seizurecheck/issues/126)).

## Decisions

### Where the applied reading lives

`Interpretation` gains `applied_reading`, filled from the table's column. A test reads the table
and compares each row's identifier, reading and rule sets with what `RuleSet::applied_reading_of`
gives. `four-rule-sets-judge-patterns` has two rows with two readings. The reading follows the
class, as the table's rows do: `applied_reading_of` gives "the pattern rule applies with numbers
from outside its text" where the class is "evaluated exactly", and the constant's own reading
everywhere else. The decoder's interpretations take their reading as an argument next to their
title and record.

A second list of short names in the report crate was not taken: a reader would then find the
readings in two records that can drift apart, and the table is already the record of every
reading. The constants hold a copy of the table's words, as they hold a copy of its classes, and
the test keeps both equal.

### How a sentence names an interpretation

`Failure::lenient_readings_in_words` takes the rule set's interpretations and writes each
identifier as "`<applied reading>` (`<id>`)", joined by "; ", because a reading can hold a comma.
An identifier the list lacks keeps its bare form; the report refuses such a list before it
renders anything (the requirement "Interpretations relied on and their lenient readings"), so the
fallback never shows. The sentences put the list after a colon at the end, so that a long list
does not split the sentence.

### The HTML report's own still frames

The core's words of `motion-counts-as-flashing` end with "The still frames of the HTML report show
which it is.", which the summary and the JSON report give. The HTML view replaces "the HTML
report" with "this report" in each interpretation title it shows. One place in the view does it,
so a later title that names the HTML report reads right too.

### The scene-change line

A scene-change failure's measurement already says "at least 4 scene changes in one second (the
limit is 3; more than 3 fails)". The "Limit: scene changes" label repeats the kind and gives no
number, so the view gives none for it. Its area gives the share that makes a frame a scene change,
because the 80% is the threshold of a scene change, not a limit a failure breaks.

## Risks / Trade-offs

- A sentence that names several interpretations grows long, in the summary above all. The
  identifiers stay in parentheses so the summary can still be searched for them.
- The smoke test's pinned digest covers the whole JSON report and changes with the new field and
  the schema version. The digests of the analysis results cover identifiers only and stay.
