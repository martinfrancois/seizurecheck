---
status: accepted
date: 2026-11-29
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The motion note says that a failure from motion alone may be a false alarm

Narrowed by [ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md): the summary gives the share and both outcomes in one sentence after the
values of the failure.

Narrowed by [ADR 0355](0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md): the summary gives the share and both outcomes on two lines under
the failure, and the reports keep the words of the interpretation.

## Context and Problem Statement

Motion stays in the flash count after a fourth attempt
([ADR 0288](0288-a-flash-measured-on-a-region-is-not-adopted.md)). Nine of the 24 harmless clips
fail at least one rule set ([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)), so
a user will meet a failure on a video in which nothing flashes. What the report gives that user
is the note of
[ADR 0158](0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md) in the
words of [ADR 0166](0166-report-sentences-name-an-interpretation-by-its-reading.md).

On the credits crawl of Tears of Steel the summary's line for the ITU-R failure ends "96.9% of
the transitions of this failure are balanced, and seizurecheck counts them as flashing whatever makes
them". The line does not name motion. The words of the interpretation, further down, say that
motion makes such transitions and that "the verdict is a fail either way". Neither says what that
means for the user: the failure may be wrong. A reader has to work that out from a term of the
glossary.

ADR 0166 changed the words for the opposite reader. Words that flash against their background
balance in full, and a reader who sees "motion" may dismiss a real flash
([issue 123](https://github.com/martinfrancois/seizurecheck/issues/123)). How does the note serve
both readers?

## Decision Drivers

* A user whose video fails without a flash learns from the failure itself that it may be a false
  alarm, and where to look.
* A user whose video flashes is not led to dismiss the failure. This is the driver of ADR 0166,
  and it stays.
* seizurecheck cannot tell motion from flashing. The note says so and never says that a failure is
  motion.
* No verdict, number, result digest or analysis version changes.

## Considered Options

* Name both outcomes side by side
* Keep the words of ADR 0166
* Say "false alarm" only above a share of balanced transitions

## Decision Outcome

Chosen option: "Name both outcomes side by side", because it is the only option that tells the
first reader what a balanced failure can mean and tells the second, in the next sentence, that
the same sign comes with real flashing.

The words of `motion-counts-as-flashing` become: "Transitions are balanced where about as many
pixels turned brighter as darker in the same frame. Motion makes such transitions: a pan,
scrolling text or a moving object. So do areas that flash in opposite directions, such as words
that turn from black to white while their background turns from white to black, or lights that
are lit in turn, and so does noise. seizurecheck cannot tell them apart and counts all of them as
flashing, so the verdict is a fail either way. Where motion alone made them, the failure may be a
false alarm. Where an area lights up and goes dark in place, the flashing is real. The still
frames of the HTML report show which it is." The HTML report keeps ending them with "this report".

The summary's line for the failure gives the share and then "so the failure may be a false alarm
if motion alone made them and is real if an area flashes, and seizurecheck counts them as flashing
whatever makes them".

The sentence about real flashing names what a reader can see in the still frames, an area that
lights up and goes dark in place. With "in place" the sentence does not fit a bright object that
crosses the picture. The sentence does not say "any other source", because noise is one of the sources and
seizurecheck cannot know that a failure from noise is real flashing: ITU-R BT.1702-3 Annex 3 lists a
step against spurious detection from noise
([ADR 0140](0140-motion-stays-in-the-flash-count.md)).

When the note appears stays as ADR 0158 set it, from one eighth of the transitions and one box.
The order of ADR 0166 stays too: the sign first, then everything that makes it, then what follows.

### Consequences

* Good, because the user of a harmless video reads "false alarm" on the failure's line and under
  the failure, and is sent to the still frames.
* Good, because the sentence about real flashing follows at once, in the note and on the line.
* Bad, because the line of the summary grows by 20 words.
* Bad, because a reader in a hurry may still stop at "false alarm". The verdict stays a fail, and
  the exit code with it, so nothing that reads the result is misled.
* Neutral, because the words are part of the JSON report, so the pinned example reports change.
  No schema version changes: no field is added or removed.

### Confirmation

* `cargo test -p seizurecheck-cli --test findings a_failure_whose_transitions_are_balanced_says_so_in_every_report`
  checks the words in the summary, the JSON and the HTML report.
* `cargo test -p seizurecheck-cli --test findings text_that_flashes_against_its_background_carries_the_note_in_every_report`
  checks that a real flash carries the same words, with the sentence that such flashing is real.
* `cargo test -p seizurecheck-report --test html says_how_many_transitions_are_balanced_under_a_failure_that_names_the_interpretation`
  checks the note under a failure of the HTML report.

## Pros and Cons of the Options

### Name both outcomes side by side

The note says that seizurecheck cannot tell the sources apart, that a failure from motion alone may
be a false alarm, and that the flashing is real where an area lights up and goes dark in place.
The summary's line names both outcomes in one clause.

* Good, because each reader finds the sentence that applies to their video.
* Good, because the note still does not say which of the two a failure is.
* Bad, because the note is two sentences longer.

### Keep the words of ADR 0166

The note names what makes balanced transitions and says that the verdict is a fail either way.

* Good, because nothing in it can be read as "ignore this failure".
* Bad, because the user of a harmless video is not told that the failure may be wrong, and the
  summary's line does not name motion at all.

### Say "false alarm" only above a share of balanced transitions

The note gains the sentence about a false alarm only when most transitions of the failure are
balanced.

* Good, because failures with few balanced transitions keep the shorter note.
* Bad, because the share does not part the two readers. Words that flash against their
  background balance in full, and the street pan, in which nothing flashes, has 58.9%.
* Bad, because the share would need a value without a source.

## More Information

The share of the street pan and the line of the credits crawl are seizurecheck's output at
`7e181e9b` on `tears-of-steel-street-pan.mov` and `tears-of-steel-credits-crawl.mov` of the
reference media.
