# Design

## Context

`Photometer` turns code values into linear light per component and flags a saturated red with `R > 0 && 5 R >= 4 (R + G + B)` on that light. `flash/red.rs` finds red transitions three ways: a comparison within 66 ms, legs of one component, and turning points of the red share. The gradual two run as stages of their own with a count each (`analysis/red_cohorts.rs`).

## Goals / Non-Goals

**Goals:**

- Light that is a saturated red in a BT.709 file is one in every file that holds it, up to the rounding of the conversion and of the code values.
- No red transition that is counted today stops being counted.
- Results on content in BT.709 primaries and in 525-line primaries stay as they are, and such content runs the stages it ran before.

**Non-Goals:**

- The chromaticity distance, which stays that of the light in the content's own primaries.
- Any change to the count, the area or the limits of a red flash.
- A red transition between two colours that only the BT.709 test calls red.

## Decisions

`PrimaryConstants` gets `red_share: RedShareLight`, `Own` or `Bt709(matrix)`. The matrix turns the content's light into BT.709 light in units of 1/65,536, from the chromaticities with exact fractions. `RedTest` names the two tests, and `Photometer::share_light` gives the light a test reads. The red test and `compare_shares` are signed, because a component of BT.709 light is below zero outside the BT.709 gamut.

A photometry stage keeps the flag of the own test as before and, for content with a matrix, a second plane with the flag of the BT.709 test. A red detection stage names the test it goes by. A rule set already has a state per reading of luminance transitions, whose findings `analysis/join.rs` joins (ADR 0325). Content with a matrix gets one more state per rule set: it reads the red rule under the BT.709 test, with a sampled detection stage, a counting stage and gradual counts of its own, and joins its findings in the same way.

One widened flag with one share was built first and turned down: a review found flashes that fail today and passed with it (ADR 0334 gives two). One count for the transitions of both tests was turned down too: a run counts once at its first change, so a transition of the second test could date a run of the first earlier.

`ReliedOn` gets `RedShareInBt709Primaries`, so that a result on content with two tests lists `red-share-in-bt709-primaries`. `red-on-linear-light-counted-apart` stays on every result.

## Risks / Trade-offs

- Wide-gamut and 625-line content gains saturated reds, so verdicts can move from pass to fail. That is the purpose.
- Such content costs one more flag per pixel and the red detection and counting stages a second time.
- Two reds of the BT.709 test alone make no transition between them. ADR 0334 gives the size of that set.
