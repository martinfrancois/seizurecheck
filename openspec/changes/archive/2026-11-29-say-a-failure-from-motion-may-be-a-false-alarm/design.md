# Design

## Context

`motion-counts-as-flashing` is a constant in `seizurecheck-core` with an identifier, a title and a
record. A failure for luminance flashes names it when at least an eighth of its transitions are
balanced (ADR 0158). The title is the note: the JSON report lists it under the rule set, the HTML
report prints it under the failure, and the summary prints it with the other interpretations
after the rule sets. The summary's line for the failure gives the share and a clause of its own,
because the note comes far below the line.

ADR 0166 set the present words after issue 123: real flashing in opposite directions balances in
full, and a note that leads with motion invites a reader to dismiss it.

## Goals / Non-Goals

**Goals:**

- A reader whose video fails without a flash reads "false alarm" on the failure, in the summary
  and in both reports.
- A reader whose video flashes reads, next to it, that such flashing is real.
- No verdict, number, result digest, analysis version or schema version changes.

**Non-Goals:**

- When the note appears. ADR 0158's eighth and its floor of one box stay.
- A detector change. ADR 0288 records the readings that were measured and not adopted.
- An option that turns such a failure into a pass.

## Decisions

### Both outcomes, side by side

The note keeps its order: the sign, what makes it, what follows. Two sentences follow the verdict:
"Where motion alone made them, the failure may be a false alarm. Where an area lights up and goes
dark in place, the flashing is real." "May" is kept because neither seizurecheck nor a reader of a few
still frames can be sure that motion alone made them. The second of the two names what the still
frames show and not "the other sources": noise is one of them, and seizurecheck cannot know that a
failure from noise is real flashing. With "in place" it does not fit a bright object that crosses
the picture. The clause before the two says that seizurecheck cannot tell the sources apart, so that
no reader takes either sentence for a finding.

A sentence that appears only above some share of balanced transitions was not taken. The share
does not part the two readers: words that flash against their background balance in full, and
the street pan of Tears of Steel, in which nothing flashes, has 58.9%.

### Examples of motion

"Motion makes such transitions: a pan, scrolling text or a moving object." The three are the
cases of `docs/reading-the-output.md`, and a reader who has just watched a credits crawl
recognises one of them.

### The summary's line

The line gains one clause before the present one: "so the failure may be a false alarm if motion
alone made them and is real if an area flashes". Many users read the terminal only, and the full
note comes after every rule set. The clause holds both outcomes for the same reason the note does.

### Where the words live

The title stays one constant in `seizurecheck-core`, and the HTML view keeps replacing "the HTML
report" with "this report". The summary's clause stays a constant in `seizurecheck-cli`.

## Risks / Trade-offs

- A reader in a hurry may stop at "false alarm" on a real flash. The sentence about real flashing
  follows at once, the verdict stays a fail, and so does the exit code.
- The line of the summary grows by 20 words.
- The digests of the analysis results cover identifiers only and stay. The smoke test's pinned
  digest covers a whole JSON report whose failures do not name the note, and stays too.
