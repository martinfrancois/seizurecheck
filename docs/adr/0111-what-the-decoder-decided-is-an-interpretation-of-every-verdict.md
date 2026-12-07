---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# What the decoder decided is an interpretation of every verdict

## Context and Problem Statement

The decoder fills in what a file leaves open, and says so in `VideoInfo` and `Notes`: colour
properties without a tag ([ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md)),
frames without a stored time ([ADR 0077](0077-frame-times-are-exact-also-when-the-container-rounds-them.md)),
transparent pixels on a backdrop ([ADR 0076](0076-transparent-pictures-are-put-on-a-white-backdrop.md)),
an animated image repeated as a loop ([ADR 0078](0078-animated-images-are-analysed-as-loops.md)),
frames in another field order ([ADR 0073](0073-decoding-is-an-iterator-of-frames-behind-one-type.md)),
Theora packets without data ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)),
one stream of several ([ADR 0082](0082-the-video-stream-is-the-one-ffmpeg-picks.md)), and a
rotation or pixel shape that is not applied
([ADR 0081](0081-rotation-and-pixel-shape-are-reported-not-applied.md)). Each is a reading of the
file that a verdict rests on. Where does the report say so?

## Decision Drivers

* A reader of a verdict must see every choice it rests on.
* The report's model has interpretations per rule set and no field for the decoder.
* A choice that holds for the file holds for every rule set.

## Considered Options

* An interpretation in every rule set's list
* A section of its own in the report
* Only in the summary

## Decision Outcome

Chosen option: "An interpretation in every rule set's list", because it uses the place the
report already has for the readings a verdict rests on, and needs no new field in the schema.

* `crates/seizurecheck-cli/src/decoder.rs` turns each fact and each count above zero into an
  interpretation with an identifier, a sentence that gives the count, and the decoder's record.
* The command appends them to the core's interpretations of every rule set.
* The summary also tells the user, outside the list, when the file has more than one video stream,
  because the verdicts say nothing about the others.

### Consequences

* Good, because the JSON and the HTML report show the decoder's choices with no change to the
  schema.
* Bad, because the same interpretations repeat under each rule set.

### Confirmation

`what_the_decoder_decided_is_listed_as_an_interpretation` and
`the_summary_names_a_second_video_stream` in `crates/seizurecheck-cli/tests/reports.rs`, and
`each_note_of_the_decoder_is_an_interpretation` in `crates/seizurecheck-cli/src/decoder.rs`.

## Pros and Cons of the Options

### An interpretation in every rule set's list

The decoder's choices sit next to the core's in each entry's `interpretations`.

* Good, because a reader of one entry sees all it rests on.
* Neutral, because the identifiers can't clash: the core's name measurements and the decoder's
  name what the file left open.

### A section of its own in the report

A new top-level list `decoder_interpretations`, in a new minor schema version.

* Good, because each choice appears once.
* Bad, because a reader of one entry would have to look in two places, and the HTML report would
  need a new section.

### Only in the summary

The summary prints the decoder's choices, and the reports do not.

* Bad, because the reports are the record of a verdict and would lack what it rests on.
