---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Each part of the README takes the form that fits it, in the reader's order, for users only

## Context and Problem Statement

[ADR 0350](0350-the-readme-serves-six-goals-for-the-person-with-a-video.md) set the README's goals
and their order. The README built on it had 2,916 words of prose in 35 paragraphs, 13 of them
longer than two sentences, and two tables followed by a loose sentence. martinfrancois, on
7 December 2026 (copyedited):

> The readme feels very badly done to me. Especially what I dislike is that it makes such heavy
> use of prose that just makes it hard to read instead of thinking about at every part how to
> structure or visualize it in the most appropriate way where people instantly understand things
> without needing to read a novel. And then sometimes there's a table followed by one or two
> sentences that most people probably will miss and things like that. It doesn't seem polished.

The same evening he added four points: order sections, rows and items by what the main reader
cares about first; keep only what users of the program need, with developer material in
`CONTRIBUTING.md`; cut every sentence that the main reader would not miss; and the principle
behind all of them: "remember audience's time is precious and they shouldn't read things that
they don't care about".

How should each part of the README be written so that a visitor understands it at a glance?

## Decision Drivers

* The reader's time: a visitor scans, and reads only what answers a question they have.
* ADR 0350's goals and their order stay.
* The rules must hold after this change, for people and agents alike.

## Considered Options

* Pick the form of each part first, order by the reader, users only, and hold the table rule
  with a test
* Keep the structure and shorten the prose
* Fold the details into `<details>` blocks

## Decision Outcome

Chosen option: "Pick the form of each part first, order by the reader, users only, and hold the
table rule with a test", because it is the only one that changes how a part reads rather than how
long it is, and the test keeps the most visible defect from coming back.

[The README](../agents/readme.md#form-before-words) has the rules. In short: a table where readers
compare rows, a list for two or three items, steps for a procedure, prose only where a sentence is
the best form; nothing loose after a table; sections, rows and items in the order of the main
reader; every sentence one that a person with a video would miss; developer material in
`CONTRIBUTING.md` and `docs/`, and the README's last section a link to it.

### Consequences

* Good, because the README's prose fell from 2,916 words to about 1,800, with no loose sentence
  after a table.
* Good, because a reader finds the answer to a common question in a row or an item, with its
  reason and record beside it.
* Bad, because the rule sets table follows the reader's order while the program prints the
  code's order, so the demo and the table differ until the program follows.
* Bad, because a table cell holds less than a paragraph, so some detail now sits one link away.

### Confirmation

`no_paragraph_follows_a_table_apart_from_its_footnotes` in `crates/seizurecheck-cli/tests/readme.rs`
fails when a paragraph directly follows a table of the README, apart from footnotes marked in the
table.

## Pros and Cons of the Options

### Pick the form of each part first, order by the reader, users only, and hold the table rule with a test

Each section is rebuilt in the form that fits it, and the rules in `docs/agents/readme.md` say how.

* Good, because each answer sits where a scanning reader looks.
* Good, because the test holds the rule that is easiest to break.
* Bad, because the README changes in most places at once.

### Keep the structure and shorten the prose

Every paragraph stays where it is, with fewer words.

* Good, because the change is small.
* Bad, because a shorter paragraph is still a paragraph to read, and the loose sentences stay.

### Fold the details into `<details>` blocks

Long paragraphs move into collapsed blocks.

* Good, because the page looks shorter.
* Bad, because the prose is still prose, and a reader has to open blocks to find an answer.

## More Information

The structure of ripgrep, fd, bat, hyperfine and ffmpeg-normalize was read on 2026-12-07: one line
on what the tool is, then the demo; features as one-line bullets; usage as a short heading, one
line of lead-in and a code block; quick start as numbered steps; long material on linked pages.
