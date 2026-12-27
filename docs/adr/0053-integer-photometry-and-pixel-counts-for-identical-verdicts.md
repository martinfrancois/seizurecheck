---
status: accepted
date: 2026-11-13
decision-makers: ["implementing coding agent; martinfrancois delegated technical choices of the analysis on 2026-11-13 and asked for identical verdicts on every platform"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Integer photometry and pixel counts keep verdicts identical on every platform

Narrowed by [ADR 0210](0210-red-distances-are-compared-on-the-exact-fractions.md): a red distance is
compared on the exact fractions u' and v' are, in 256 bits, and no longer on u' and v' rounded to
1/65,536.
It also measures which way the rounding of luminance errs: both ways, less than one unit for a
luminance, so less than two for the difference of two that a comparison takes.

Narrowed by [ADR 0681](0681-explicit-vector-instructions-come-from-the-crate-wide.md): on x86-64 the
lowest and the highest of 16 luminances are found by comparing them as the bits of floats, without float
arithmetic or rounding.

## Context and Problem Statement

A verdict must be the same on x86-64 and ARM64 and on Linux, macOS and Windows. Transfer
functions need powers and logarithms, whose last bit can differ between maths libraries and
between compilers that fuse a multiply and an add. Trace's test media come within 0.036 cd/m2 of
a luminance limit and within 0.00014 of the red-share limit, so a last-bit difference can flip a
verdict. Which number representation does the analysis use?

## Decision Drivers

* Bit-identical results across processors, operating systems and thread counts.
* Enough resolution for the closest threshold tests.
* Limits must be compared exactly as the standards state them, including "more than" against "or
  more".
* Code a maintainer can follow.

## Considered Options

* 64-bit floating point throughout, with the `libm` crate
* Fixed-point values from lookup tables, integers everywhere after
* Lookup tables computed offline and committed as data

## Decision Outcome

Chosen option: "Fixed-point values from lookup tables, integers everywhere after", because integer
arithmetic is identical on every platform by definition, and the one floating-point step that
remains is small enough to pin with a digest.

* A lookup table per photometric model and bit depth maps a code value to light in units of
  1/65,536 cd/m2. It is built at first use with `libm` functions on 64-bit floats and rounded half
  up. A test pins the SHA3-256 digest of every table.
* Luminance is an unsigned 32-bit integer in those units, a weighted integer sum of the three
  components.
* Chromaticity is two unsigned 16-bit integers in units of 1/65,536, from integer division rounded
  half up.
* Every comparison is an integer comparison, with ratios cross-multiplied in 64 bits:
  `hi - lo >= 20 * 65,536`, `17 * (hi - lo) > hi + lo`, `R > 0 and R >= 4 * (G + B)`,
  `25 * (du * du + dv * dv) > 2^32`, `4 * area > width * height`.
* Time is the integer presentation timestamp and the stream's rational time base. One second is
  compared as `(pts[k] - pts[j]) * tb_num < tb_den`.
* Work is split over horizontal bands of the frame. Bands return integer sums, maxima and flags,
  combined in band order.

### Consequences

* Good, because no verdict depends on a floating-point operation at analysis time.
* Good, because a limit in the code reads like the sentence in the standard.
* Bad, because luminance is quantised to 1/65,536 cd/m2 before it is compared. A true value within
  that distance of a limit can land on the other side. The step is about 2,300 times smaller than
  the closest case in Trace's media.
* Bad, because a 32-bit luminance per pixel and lookback sample costs memory: about 8 MB per
  stored 1920 x 1080 sample.

### Confirmation

The table digests in the photometry tests. A test that runs the analysis with 1 and with 8 threads
and compares the full results. The hosted macOS ARM64 and Windows x86-64 jobs run the same tests.

## Pros and Cons of the Options

### 64-bit floating point throughout, with the `libm` crate

Luminance and chromaticity would be floats, computed with a software maths library.

* Good, because the code mirrors the formulas.
* Bad, because identical results then depend on every expression being evaluated in the same order
  without fusing, on every platform and compiler version, which nothing checks.
* Bad, because sums over pixels depend on the order of addition, and so on the thread count.

### Fixed-point values from lookup tables, integers everywhere after

Floats exist only while a table is built.

* Good, because the float step has 256 to 65,536 inputs per table and can be pinned by a digest.
* Good, because integer sums do not depend on their order.
* Bad, because HLG needs a second table, since its display light depends on the pixel's luminance.

### Lookup tables computed offline and committed as data

The tables would be generated once and stored in the repository.

* Good, because no float is computed at run time at all.
* Bad, because a table per model and bit depth up to 16 bit is megabytes of generated data to
  review and keep in step with the generator.
* Neutral, because the digest test gives the same protection without the stored data.

## More Information

Closest cases in Trace's media: luminance difference 0.099822 against 0.1, which is 19.964 against
20 cd/m2; red share 0.799863 against 0.8; chromaticity distance 0.2017 against 0.2. The repository
rules on arithmetic are in `docs/agents/rust-style.md`. The memory figure is a starting point;
packing the per-pixel state is a performance change and needs a measurement before it is kept.
