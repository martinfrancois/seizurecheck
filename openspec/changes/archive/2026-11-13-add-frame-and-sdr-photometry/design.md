# Design

## Context

`docs/architecture/analysis-model.md` is the design of the whole analysis. This change builds its
first two stages, colour conversion and photometry, and the `Frame` type they read. The sections
"Photometric model", "Numbers and determinism" and "Shape of the core" of that page say what to
compute. This page says how the code is laid out and which points the analysis model left open.
The analysis model itself changes in three places: the chroma filter is named, the luminance
weights and the matrix are told apart, and two rows of the worked example lose 0.01 cd/m2.

`seizurecheck-core` has no code yet. It forbids `unsafe` and must not depend on FFmpeg.

## Goals / Non-Goals

**Goals:**

- One input type that a decoder, the test generator and a browser front end can all build.
- Luminance, saturated-red flag and chromaticity per pixel, identical on every platform.
- Every number the later stages compare with a limit is an integer.
- A typed place for PQ and HLG, and an error for them today.

**Non-Goals:**

- PQ and HLG models, transition detection, counting, flash area, rule sets.
- Reading a file. Defaults for files without colour tags belong to the decoding change, which
  knows which tags are missing.
- Work on horizontal bands. The analysis model splits photometry, detection and counting over
  bands together. Photometry alone is a function of one pixel, so the detection change can call
  it from any band layout.

## Decisions

- Four modules. `colour` holds the colour description, `frame` the input type, `conversion`
  the Y'CbCr to R'G'B' stage, `photometry` the models and the per-pixel output. `photometry::table`
  is the only code with floating point. `conversion` and `photometry` deny
  `clippy::float_arithmetic`, and the table module allows it per function with a reason.
- `Frame` owns 16-bit samples and is checked once, see ADR 0059. Considered:
  borrowed planes and a generic sample type.
- Chroma samples are repeated, see ADR 0056. Considered: linear interpolation, and no filter in
  the core.
- Y'CbCr becomes R'G'B' code values of the same bit depth and range, see ADR 0058.
  The coefficients are derived at compile time from Kr and Kb, so a matrix is two numbers.
- `Transfer` groups content by the display it is made for: sRGB, SDR video, PQ, HLG. BT.709,
  BT.601 and BT.2020 SDR share one variant, because the analysis model gives them the same
  photometric model. A decoder maps a file's transfer tag to one of the four.
- A rule set states the display it assumes for SDR video (`SdrVideoDisplay`), and
  `PhotometricModel::for_content` turns that and the content's transfer function into a model.
  This is the table "Which display each rule set assumes" as a function. PQ and HLG return an
  error that names the transfer function.
- A `Photometer` is one model for one bit depth, range and set of primaries. It refuses a frame
  with another format, and a frame whose transfer function its model does not measure. A PQ or
  HLG frame gets the error that names its transfer function. It builds its
  table when it is created: at most 65,536 calls of `libm::pow`, 1.6 ms for a 16-bit table.
  Considered: a global cache of tables, which needs shared state for a saving nobody measured.
- Luminance weights and the chromaticity matrix are constants per set of primaries, see ADR
  0057. Four sets exist: BT.709, both BT.601 sets and BT.2020. The weights a standard prints
  live in `colour` once, and both the Y'CbCr matrices and the luminance weights are derived from
  them.
- The saturated-red limit is one pair of constants, 4 and 5, compared as
  `5 * R >= 4 * (R + G + B)`. A pixel without light is not a saturated red.
- A pixel without light has no chromaticity: `PixelPhotometry::chromaticity` is an `Option`, and
  `None` is the `black` flag of the analysis model. A rule set can't take a distance to black by
  mistake, because there is no point to take it to.
- Chromaticity distance is offered as the exact squared distance. The rule sets compare it
  with their own boundary. In units of 1/65,536 no two points are exactly 0.2 apart, because 2^32
  is not a multiple of 25, so "more than 0.2" and "0.2 or more" select the same pairs.
- The table digests are computed outside the code. A script evaluates the same formulas with
  60-digit decimal arithmetic and hashes the result. All 54 digests match what `libm` builds.

## Risks / Trade-offs

- A table entry above 2^28 units (4,096 cd/m2) would overflow the 64-bit chromaticity division.
  No SDR table exceeds 250 cd/m2, a debug assertion and a test guard the limit, and the constant
  `MAX_LIGHT` says what the PQ change must widen.
- R'G'B' is rounded to the file's code values before the lookup, as the analysis model asks. A
  coloured pixel of an 8-bit Y'CbCr file can be off by up to about 0.3 cd/m2 near 20 cd/m2.
- A colour whose red share is exactly 0.8 can land on either side, because table entries are
  rounded. Only five 8-bit sRGB colours are in that position, all below 0.2 cd/m2. A test pins
  two of them.
- The macOS and Windows jobs do not run while the repository is private. Until they do, the
  identical-table claim rests on the Linux run and on the independent decimal computation.
