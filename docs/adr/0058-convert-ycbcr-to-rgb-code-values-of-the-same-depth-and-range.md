---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Convert Y'CbCr to R'G'B' code values of the same bit depth and range

Narrowed by [ADR 0279](0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md): matrix 10 uses a curve-specific Q40/Q28 inverse while preserving the input depth and range for returned RGB codes.

## Context and Problem Statement

The analysis model converts Y'CbCr to R'G'B' in integers "with the matrix and range of the colour
description" and then looks each component up in a table with "one entry per code value at the
file's bit depth". It leaves open which code values the conversion produces, how exact its
coefficients are, and how a tie is rounded. A narrow-range file can also hold values above nominal
white and below black, and the model says that a signal level above 1 is kept. What exactly does
the conversion compute?

## Decision Drivers

* Integer arithmetic only, identical on every platform.
* One lookup table per photometric model, bit depth and range must serve R'G'B' files and Y'CbCr
  files alike.
* Values above nominal white must reach the photometric model.
* Each matrix should be written down once, as the two numbers its standard prints.

## Considered Options

* Same bit depth and range, coefficients with 30 fractional bits derived from Kr and Kb
* Same bit depth and range, coefficients with 16 fractional bits
* Expand to full-range 16-bit R'G'B'

## Decision Outcome

Chosen option: "Same bit depth and range, coefficients with 30 fractional bits derived from Kr and
Kb", because it keeps one set of tables, loses nothing above white, and is 16,384 times closer to
the exact conversion than 16 fractional bits at no cost in code.

* `R' = Y' + a * (Cr - mid)`, `B' = Y' + d * (Cb - mid)`, `G' = Y' - b * (Cb - mid) - c * (Cr - mid)`,
  with `mid = 2^(n-1)` for a bit depth of `n`.
* `a = 2 * (1 - Kr) * s`, `d = 2 * (1 - Kb) * s`, `b = 2 * Kb * (1 - Kb) / Kg * s` and
  `c = 2 * Kr * (1 - Kr) / Kg * s`, with `Kg = 1 - Kr - Kb`. For narrow range `s = 219 / 224`,
  because luma spans 219 code values of an 8-bit signal and chroma 224. For full range `s = 1`.
* Kr and Kb are 0.299 and 0.114 for BT.601, 0.2126 and 0.0722 for BT.709, 0.2627 and 0.0593 for
  BT.2020. The compiler derives the four coefficients from them with exact fractions and rounds
  each to 30 fractional bits.
* A product is rounded half up to a whole code value in 64-bit integers. A result below 0 or above
  the highest code value is limited to them.
* The result is in the range of the file. Narrow-range Y'CbCr gives narrow-range R'G'B', where a
  code value above 235 of 8 bits is a level above nominal white.

### Consequences

* Good, because 54 tables cover every supported file: three models, two ranges, nine bit depths.
* Good, because a matrix can't be mistyped in one of four coefficients.
* Bad, because R'G'B' is rounded to the file's own code values before the lookup. For a coloured
  pixel of an 8-bit file that is up to half a code value per component, at most about 0.3 cd/m2
  near 20 cd/m2. A grey pixel is exact, because its three components equal its luma.
* Bad, because a result that is exactly halfway between two code values follows the rounding of
  the stored coefficient, not a rule a reader would guess. The test
  `an_exact_tie_follows_the_stored_coefficient` pins one such case.

### Confirmation

`crates/seizurecheck-core/tests/conversion.rs` holds expected values for every matrix in both ranges,
computed with exact fractions outside the code base. The coefficients are derived in
`Coefficients::new` in `crates/seizurecheck-core/src/conversion.rs`.

## Pros and Cons of the Options

### Same bit depth and range, coefficients with 30 fractional bits derived from Kr and Kb

The conversion works on code values as stored and returns code values of the same kind.

* Good, because a stored coefficient is at most 2^-31 off, so a component is within 2^-15 of a
  code value of the exact result before rounding, at 16 bits per sample.
* Neutral, because products need 64-bit integers, which every supported platform has.

### Same bit depth and range, coefficients with 16 fractional bits

The same conversion with the 65,536 scale that luminance and chromaticity use.

* Good, because products of 8-bit and 10-bit samples fit 32 bits.
* Bad, because at 16 bits per sample a component can be half a code value off before rounding.

### Expand to full-range 16-bit R'G'B'

The conversion would map black to 0 and white to 65,535 and always return 16-bit values.

* Good, because coloured pixels of 8-bit files keep more precision before the lookup.
* Bad, because values above nominal white and below black have no place in a full-range result.
* Bad, because the table would no longer have one entry per code value of the file, which the
  analysis model asks for, and an R'G'B' file and a Y'CbCr file would need different tables.

## More Information

Compared with exact fraction arithmetic on 200,000 random pixels for each matrix, range and the
bit depths 8, 10 and 16: BT.601 in full range differs on 115, 344 and 339 pixels, all of them exact
ties, where 1.402 or 1.772 times the chroma difference ends in one half. BT.601 in narrow range
differs on none. BT.709 and BT.2020 differ on no pixel at 8 and 10 bits and on at most 47 of
200,000 at 16 bits. Every difference is one code value.
