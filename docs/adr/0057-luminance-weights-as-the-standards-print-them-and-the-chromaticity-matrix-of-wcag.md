---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Luminance weights as the standards print them, and the chromaticity matrix that WCAG prints

Narrowed by [ADR 0278](0278-cinema-white-p3-keeps-independent-colour-tags.md): the cinema-white P3 matrix uses its stated white while existing matrices and weights stay unchanged.

## Context and Problem Statement

Photometry weights the light of red, green and blue to get luminance, and multiplies it by a
matrix to get the tristimulus values X, Y and Z for the u'v' chromaticity. The analysis model
fixes the luminance weights for BT.709 primaries as the integers 13,933, 46,871 and 4,732, which
are 0.2126, 0.7152 and 0.0722. It asks for "the integer matrix of the content's primaries"
without giving one. The prototype that was checked against Trace's test media used one matrix for
both jobs: the seven-decimal matrix in Understanding Success Criterion 2.3.1 of WCAG 2.2, whose
middle row is 0.2126729, 0.7151522 and 0.0721750. The worked example of the analysis model was
computed with it. The two sets of weights give different luminances: pure sRGB red is 42.52 cd/m2
with the first and 42.53 with the second. Which numbers does photometry use, for BT.709 and for
the other primaries?

## Decision Drivers

* The text of a standard decides where it has a number.
* The result must agree with the prototype closely enough that no expected result of Trace's
  media can change.
* Luminance of white must be exactly 200 cd/m2, so the integer weights must sum to 65,536.

## Considered Options

* Printed four-decimal weights for luminance, the printed WCAG matrix for chromaticity
* The middle row of the WCAG matrix for luminance too
* One matrix whose middle row is the four-decimal weights

## Decision Outcome

Chosen option: "Printed four-decimal weights for luminance, the printed WCAG matrix for
chromaticity", because each number then comes from the text that defines it. WCAG 2.2 defines
relative luminance with 0.2126, 0.7152 and 0.0722, ITU-R BT.709-6 (3.2) prints the same three,
and the analysis model fixes them. WCAG prints the seven-decimal matrix for the red flash test
only.

The rules for all primaries:

* Luminance weights are the four-decimal coefficients a standard prints: BT.709-6 (3.2) and
  WCAG 2.2 for BT.709 primaries, BT.2020-2 Table 4 for BT.2020 primaries. The two sets of BT.601
  primaries have no printed luminance weights, so theirs come from the Y row of their integer
  matrix. In both cases the weights of red and blue are rounded to the nearest 1/65,536 and green
  takes the rest, so the three sum to 65,536. The code derives the printed weights from the same
  constants as the Y'CbCr matrices, and the BT.601 weights from the matrix itself, so each number
  is written down once.
* The matrix for BT.709 primaries is the one WCAG prints. For the other primaries it is
  computed from the chromaticities of the primaries and the white point 0.3127, 0.3290. Every
  entry is multiplied by 65,536 and rounded to the nearest integer.
* Every grey has the chromaticity the integer matrix gives equal amounts of red, green and blue:
  12,966 and 30,693 units for BT.709 primaries. The nominal D65 point rounds to 12,965 and
  30,692. A pixel without light has no chromaticity at all, see
  [ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md).
* A pixel without light is not a saturated red, as the analysis model and
  [ADR 0048](0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md) say: their test
  is `R > 0` and `R >= 4 * (G + B)`. The code writes the second part as
  `5 * R >= 4 * (R + G + B)`, which is the same comparison with the limit 4/5 in sight.

### Consequences

* Good, because luminance follows the definition in WCAG and BT.709 to the digit.
* Good, because chromaticity agrees with the prototype within 0.7 units of 1/65,536 on the 999
  colours that have light, and the saturated-red flag on all 1,000.
* Bad, because luminance differs from the prototype by up to 0.0146 cd/m2, for pure red. The
  closest that any of Trace's definitions comes to a luminance limit is 0.036 cd/m2, so no
  expected result can change.
* Bad, because two rows of the worked example in the analysis model change in the last digit: red
  is 42.52 cd/m2 and the colour (204, 78, 78) is 37.67.
* Bad, because the luminance weights and the middle row of the matrix are two sets of numbers for
  the same quantity, 13,933 against 13,938 for red.

### Confirmation

`crates/seizurecheck-core/tests/photometry_prototype.rs` compares 1,000 colours with the prototype's
numbers and states each tolerance with its reason. `srgb_colours_of_the_analysis_model`,
`every_grey_has_the_same_chromaticity`, `bt2020_primaries_have_their_own_weights_and_chromaticities`
and `bt601_primaries_have_their_own_weights_and_chromaticities` in
`crates/seizurecheck-core/tests/photometry.rs` pin the constants. The constants are in
`crates/seizurecheck-core/src/photometry.rs`, one per set of primaries.

## Pros and Cons of the Options

### Printed four-decimal weights for luminance, the printed WCAG matrix for chromaticity

Luminance is `0.2126 R + 0.7152 G + 0.0722 B`. Chromaticity comes from the seven-decimal matrix.

* Good, because both numbers are quoted from the place that defines them.
* Good, because the integer weights of the analysis model stay as written.
* Bad, because the matrix's middle row is not the luminance.

### The middle row of the WCAG matrix for luminance too

Luminance is `0.2126729 R + 0.7151522 G + 0.0721750 B`, as in the prototype.

* Good, because it reproduces the prototype's luminance to the last unit.
* Good, because one set of numbers serves both jobs.
* Bad, because it contradicts WCAG's own definition of relative luminance, BT.709, and the weights
  the analysis model fixes.

### One matrix whose middle row is the four-decimal weights

The matrix keeps WCAG's first and third row and takes 0.2126, 0.7152 and 0.0722 as its middle row.

* Good, because luminance and the matrix can't drift apart.
* Bad, because it is a matrix no source prints. It moves u' of pure red from 0.45070 to 0.45084,
  which is 9 units of 1/65,536 away from the prototype.

## More Information

Measured on the 1,000 colours of `crates/seizurecheck-core/tests/fixtures/prototype_srgb_8bit.csv`:
the largest difference from the prototype is 0.64 units in u', 0.62 units in v' and 946 units in
luminance (pure red). Black is left out, because the prototype gave it the D65 point. Against
luminance computed with the four-decimal weights on the prototype's linear values the largest
difference is 69 units, 0.001 cd/m2, because 16-bit weights are up to 5.3 millionths off the
four-decimal ones. Integer matrices: BT.709 `27031 23434 11825 / 13938 46868 4730 / 1267 7811
62279`. The analysis model gets the corrected worked example in the same pull request as this
record.
