---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, maintainers]
---

# Measure fields on the same displays as frames

## Context and Problem Statement

[ADR 0433](0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md)
measures frames on both the stated display and a television. It chose one display for
the fields. In [issue 789](https://github.com/martinfrancois/seizurecheck/issues/789)
every woven frame is identical. The fields alternate five times a second between two
greys. Which display should the field check use?

## Decision Drivers

* A failure on either display matters under the rule of ADR 0433.
* One presentation record must identify the source of every field failure.

## Considered Options

* Measure fields on the same displays as frames
* Pick one display for the fields

## Decision Outcome

Chosen option: "Measure fields on the same displays as frames", because each single
display misses a flash in one of the two examples. This narrows ADR 0433.

Run the field model first on the stated display. Repeat it only for rule sets whose
television model differs. Combine the field results in display order, then append them
to the frame results. A field failure keeps its display and its source picture. The
stated-display reading drops only the failures on the extra display for this choice.

### Consequences

* Good, because the report can identify the display that accounts for a failure.
* Bad, because an interlaced file can need a fourth pass. The passes run in sequence.

### Confirmation

The H.264 fixtures use fifteen identical pictures, each four pairs of full-range grey
rows. With transfer code 4, ITU-R and WCAG detect 232 against 255 on BT.1886 alone.
With code 5, they detect 235 against 255 at gamma 2.8 alone. Both failures start at
sample 7 and end at sample 29. The command test in `crates/seizurecheck-cli/tests/reports.rs`
checks the display and source pictures.

## Pros and Cons of the Options

### Measure fields on the same displays as frames

Both checks use the same display models for each rule set.

* Good, because Ofcom and ISO still measure the fields once when the models coincide.
* Bad, because each distinct model needs its own field analysis.

### Pick one display for the fields

A single pass checks only one interpretation of the greys in each field.

* Good, because it avoids another decode.
* Bad, because checking both displays on the woven frames cannot recover a missed field flash.
