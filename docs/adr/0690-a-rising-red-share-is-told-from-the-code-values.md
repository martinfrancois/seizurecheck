---
status: accepted
date: 2026-12-27
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A rising red share is told from the code values

## Context and Problem Statement

The red check keeps the lowest red share of each pixel since its last turning point. In most frames
the share of a pixel lies above that value and nothing has to be done. To tell so, the check first
held the codes of green and blue to a limit that a table gives for the code of red and the highest
stored ratio in a block of 64 pixels. For the pixels this left, it looked up the light and compared it
with the ratio of each pixel. Can the common case be told with less work?

## Decision Drivers

* The reports must stay byte-identical. A quick test may miss a pixel, but may never pass one whose
  share isn't above the stored one.
* The proof must cover every colour, with the rounded light tables that the program uses.
* The way that content without such a proof takes today stays.

## Considered Options

* Compare the code values with a bound that follows from the power curve
* A limit on the codes of a block, then the light of what it leaves, as before
* A limit for each quarter of a block in place of one for the block

## Decision Outcome

Chosen option: "Compare the code values with a bound that follows from the power curve", because it
replaces two tests with one that needs no table and fits 16 bits.

* The light of BT.1886 is `x^2.4`, where `x` is the code value above black. A share with
  `R / (G + B) = q` is then exceeded when `r > q^(1/2.4) * (g^2.4 + b^2.4)^(1/2.4)`. Three chords bound
  the root from above, less than 1.5% too high.
* The stored value of a pixel becomes the code ratio `q^(1/2.4)`, rounded up, in place of `q`. A table
  worked out once for each photometer turns one into the other.
* The light tables are rounded. Red must therefore lie 1/32 of a code value above the bound.
* Only 8-bit video under BT.1886 has these steps. The other curves (sRGB, the powers
  2.2 and 2.8, the power that a PNG states, Ofcom's table, PQ and HLG) and other bit depths keep the
  two tests.
* A pixel that the test doesn't pass goes on to the exact comparison, as before.

### Consequences

* Good, because four of five public clips take 95% to 98% of the processor time they took before under
  all six rule sets. The fifth, a slow pan over a street, takes as long as before
  ([figures](../performance.md#a-rising-red-share-from-the-code-values)).
* Good, because the reports are the same byte for byte.
* Bad, because a warm picture with noise under WCAG and Ofcom together takes 2% longer. The likely
  reason, not measured, is that two detectors that run side by side shared one reading of the light
  before, and one with steps is now tested by itself.
* Bad, because the stored value has one meaning on 8-bit BT.1886 video and another elsewhere. Every place
  that writes or compares it has to ask for the steps.

### Confirmation

`no_colour_passes_at_or_below_the_stored_share` in `crates/seizurecheck-core/src/flash/code_share.rs`
goes through every colour of both ranges with the real tables, and finds for each the highest step that
still passes, which covers every lower one.
`without_the_margin_rounding_lets_colours_pass` takes the margin away and expects wrongly passed
colours. `a_block_is_told_as_its_pixels_are` compares the test of a block with the test of a pixel on
random colours. `the_steps_have_their_pinned_digest` pins the table.
`a_red_change_starts_at_the_last_frame_of_a_held_colour` in `flash/red.rs` guards the places that
store and compare a step.

## Pros and Cons of the Options

### Compare the code values with a bound that follows from the power curve

The codes of the three colours of each pixel are compared with the pixel's own stored step.

* Good, because the light of a pixel is only looked up when the test doesn't pass it.
* Bad, because two kinds of stored value exist, one for curves with steps and one for the others.

### A limit on the codes of a block, then the light of what it leaves, as before

The highest ratio of a block gives one limit for all of its pixels. The pixels over the limit are
compared by their light.

* Good, because one way serves every curve.
* Good, because two detectors with different curves share one reading of the light.
* Bad, because one pixel with a high ratio sets the limit of its whole block, so many blocks need the
  second test.

### A limit for each quarter of a block in place of one for the block

As before, but with a limit for each 16 pixels, so that a high ratio spoils a smaller part.

* Good, because fewer pixels go on to the second test.
* Bad, because the gain is small. In a simulation on the first 80 frames of four passages of a feature
  film, 49% to 86% of the quarters still needed the second test, against 59% to 92% with one limit for
  each block. The comparison of the code values left 14% to 45%.
