//! Colour conversion: Y'CbCr and `YCgCo` to R'G'B' code values, in integers.
//!
//! The result keeps the bit depth and the range of the frame, so a narrow-range
//! frame gives narrow-range R'G'B' and values above nominal white survive
//! until the photometric model reads them.

// A converted code value picks the lookup table entry that decides a verdict.
#![deny(clippy::float_arithmetic)]

mod constant_luminance;

use crate::colour::{
    BT601_LUMA_WEIGHTS, BT709_LUMA_WEIGHTS, BT2020_LUMA_WEIGHTS, FCC_LUMA_WEIGHTS,
    LUMA_WEIGHT_DENOMINATOR, LumaWeights, Matrix, NARROW_RANGE_CHROMA_SPAN_8_BIT,
    NARROW_RANGE_LUMA_SPAN_8_BIT, Range,
};
use crate::frame::{BitDepth, Frame, Pixels, RGB_COMPONENTS};

/// Fractional bits of a stored conversion coefficient.
///
/// A coefficient is at most 2^-31 off its exact value and a chroma sample at
/// most 2^15 from its mid value, so a converted component is within 2^-15 of a
/// code value of the exact result before rounding, at every bit depth. It can
/// differ from the exactly rounded conversion only when the exact result lies
/// that close to half a code value. Fewer bits move 16-bit results by up to
/// half a code value, see
/// `docs/adr/0058-convert-ycbcr-to-rgb-code-values-of-the-same-depth-and-range.md`.
const COEFFICIENT_BITS: u32 = 30;

/// A fraction that scales a chroma difference to luma code values.
struct ChromaScale {
    numerator: u128,
    denominator: u128,
}

/// Narrow range spreads luma over fewer code values than chroma, in the same
/// proportion at every bit depth.
const NARROW: ChromaScale = ChromaScale {
    numerator: NARROW_RANGE_LUMA_SPAN_8_BIT as u128,
    denominator: NARROW_RANGE_CHROMA_SPAN_8_BIT as u128,
};

/// Full range spreads luma and chroma over the same code values.
const FULL: ChromaScale = ChromaScale {
    numerator: 1,
    denominator: 1,
};

/// What a chroma difference adds to each of R', G' and B', as fixed-point
/// numbers with [`COEFFICIENT_BITS`] fractional bits. The two green entries
/// are subtracted.
#[derive(Clone, Copy)]
struct Coefficients {
    cr_to_red: i64,
    cb_to_green: i64,
    cr_to_green: i64,
    cb_to_blue: i64,
}

impl Coefficients {
    /// Derives the coefficients from the luma weights, so each matrix is
    /// written down once: `R' = Y' + 2 (1 - Kr) Cr`, `B' = Y' + 2 (1 - Kb) Cb`,
    /// and G' from `Y' = Kr R' + Kg G' + Kb B'`.
    const fn new(weights: &LumaWeights, scale: &ChromaScale) -> Self {
        let whole = LUMA_WEIGHT_DENOMINATOR as u128;
        let red = weights.red as u128;
        let blue = weights.blue as u128;
        let green = whole - red - blue;
        let one = (1_u128 << COEFFICIENT_BITS) * scale.numerator;
        let to_primary = whole * scale.denominator;
        let to_green = to_primary * green;
        Self {
            cr_to_red: rounded_quotient(2 * (whole - red) * one, to_primary),
            cb_to_green: rounded_quotient(2 * blue * (whole - blue) * one, to_green),
            cr_to_green: rounded_quotient(2 * red * (whole - red) * one, to_green),
            cb_to_blue: rounded_quotient(2 * (whole - blue) * one, to_primary),
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "every coefficient is below 2, so below 2^31 with 30 fractional bits"
)]
const fn rounded_quotient(numerator: u128, denominator: u128) -> i64 {
    ((numerator + denominator / 2) / denominator) as i64
}

const FCC_NARROW: Coefficients = Coefficients::new(&FCC_LUMA_WEIGHTS, &NARROW);
const FCC_FULL: Coefficients = Coefficients::new(&FCC_LUMA_WEIGHTS, &FULL);
const BT601_NARROW: Coefficients = Coefficients::new(&BT601_LUMA_WEIGHTS, &NARROW);
const BT601_FULL: Coefficients = Coefficients::new(&BT601_LUMA_WEIGHTS, &FULL);
const BT709_NARROW: Coefficients = Coefficients::new(&BT709_LUMA_WEIGHTS, &NARROW);
const BT709_FULL: Coefficients = Coefficients::new(&BT709_LUMA_WEIGHTS, &FULL);
const BT2020_NARROW: Coefficients = Coefficients::new(&BT2020_LUMA_WEIGHTS, &NARROW);
const BT2020_FULL: Coefficients = Coefficients::new(&BT2020_LUMA_WEIGHTS, &FULL);

/// Matrix operations with distinct code-value inverses.
enum Conversion {
    Identity,
    Ycgco,
    Weighted(Coefficients),
    ConstantLuminance(constant_luminance::Converter),
}

fn conversion(matrix: Matrix, range: Range, depth: BitDepth) -> Conversion {
    match (matrix, range) {
        (Matrix::Identity, _) => Conversion::Identity,
        (Matrix::Bt2020Constant, _) => {
            Conversion::ConstantLuminance(constant_luminance::Converter::new(range, depth))
        }
        (Matrix::Ycgco, _) => Conversion::Ycgco,
        (Matrix::Fcc, Range::Narrow) => Conversion::Weighted(FCC_NARROW),
        (Matrix::Fcc, Range::Full) => Conversion::Weighted(FCC_FULL),
        (Matrix::Bt601, Range::Narrow) => Conversion::Weighted(BT601_NARROW),
        (Matrix::Bt601, Range::Full) => Conversion::Weighted(BT601_FULL),
        (Matrix::Bt709, Range::Narrow) => Conversion::Weighted(BT709_NARROW),
        (Matrix::Bt709, Range::Full) => Conversion::Weighted(BT709_FULL),
        (Matrix::Bt2020NonConstant, Range::Narrow) => Conversion::Weighted(BT2020_NARROW),
        (Matrix::Bt2020NonConstant, Range::Full) => Conversion::Weighted(BT2020_FULL),
    }
}

/// The conversion of one matrix, range and bit depth.
struct Converter {
    conversion: Conversion,
    /// The chroma code value that stands for no colour difference.
    chroma_zero: i64,
    max_code: u16,
}

impl Converter {
    fn new(matrix: Matrix, range: Range, bit_depth: BitDepth) -> Self {
        Self {
            conversion: conversion(matrix, range, bit_depth),
            chroma_zero: 1 << (bit_depth.bits() - 1),
            max_code: bit_depth.max_code(),
        }
    }

    fn convert(&self, [luma, cb, cr]: [u16; 3]) -> [u16; 3] {
        let coefficients = match &self.conversion {
            Conversion::Identity => return [luma, cb, cr],
            Conversion::ConstantLuminance(converter) => return converter.convert([luma, cb, cr]),
            Conversion::Ycgco => {
                // H.273 V4 (07/2024), 8.3, equations 54 to 57 operate directly
                // on code values in both ranges, without the YCbCr 219/224 scale.
                let luma = i64::from(luma);
                let cg = i64::from(cb) - self.chroma_zero;
                let co = i64::from(cr) - self.chroma_zero;
                let remaining = luma - cg;
                return [remaining + co, luma + cg, remaining - co]
                    .map(|component| self.limited(component));
            }
            Conversion::Weighted(coefficients) => coefficients,
        };
        self.add_luma(luma, self.chroma_offsets(*coefficients, cb, cr))
    }

    fn chroma_offsets(&self, coefficients: Coefficients, cb: u16, cr: u16) -> [i64; 3] {
        let cb = i64::from(cb) - self.chroma_zero;
        let cr = i64::from(cr) - self.chroma_zero;
        [
            rounded(coefficients.cr_to_red * cr),
            rounded(-coefficients.cb_to_green * cb - coefficients.cr_to_green * cr),
            rounded(coefficients.cb_to_blue * cb),
        ]
    }

    fn add_luma(&self, luma: u16, offsets: [i64; 3]) -> [u16; 3] {
        offsets.map(|offset| self.limited(i64::from(luma) + offset))
    }

    fn limited(&self, component: i64) -> u16 {
        u16::try_from(component.clamp(0, i64::from(self.max_code))).unwrap_or(self.max_code)
    }
}

/// Drops the fractional bits of a fixed-point product, rounding half up.
fn rounded(product: i64) -> i64 {
    (product + (1 << (COEFFICIENT_BITS - 1))) >> COEFFICIENT_BITS
}

/// Converts one Y'CbCr or `YCgCo` pixel to R'G'B' code values of the same bit depth and
/// range. A result below 0 or above the highest code value is limited to
/// them. With the identity matrix the components are R'G'B' already and come
/// back unchanged.
#[must_use]
pub fn ycbcr_to_rgb(
    ycbcr: [u16; 3],
    matrix: Matrix,
    range: Range,
    bit_depth: BitDepth,
) -> [u16; 3] {
    Converter::new(matrix, range, bit_depth).convert(ycbcr)
}

/// Replaces the content of `out` with the R'G'B' code values of one row of
/// `frame`, left to right.
///
/// With subsampled chroma every pixel takes the chroma sample at its own
/// column and row divided by the layout's chroma block size, rounded down.
/// Nothing is interpolated: a filter would change which pixels count as a saturated red, see
/// `docs/adr/0056-repeat-subsampled-chroma-samples.md`. The field order does
/// not change the rule, so an interlaced 4:2:0 frame is read like a
/// progressive one.
///
/// # Panics
///
/// When `row` is not below the frame's height.
pub fn rgb_row(frame: &Frame, row: usize, out: &mut Vec<[u16; 3]>) {
    out.clear();
    out.resize(frame.width(), [0; 3]);
    rgb_row_into(frame, row, out);
}

/// The R'G'B' code values of one pixel, in as many bits per component as the analysis keeps.
/// Video of 8 bits keeps them in a byte each, see
/// `docs/adr/0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md`.
pub(crate) trait CodeValues: Copy + Default + PartialEq + Send + Sync {
    /// The code values `rgb`, which fit the bits of this type: a frame holds no sample above the
    /// highest code value of its bit depth, and the conversion clamps to it.
    fn of(rgb: [u16; 3]) -> Self;

    /// The code values in 16 bits each.
    fn rgb(self) -> [u16; 3];

    /// Sets `out` to the packed R'G'B' `samples`, three per pixel, which fit the bits of this
    /// type as in [`Self::of`].
    fn copy_from(samples: &[u16], out: &mut [Self]);

    /// Whether a packed input already has the code values of the previous frame.
    fn matches_packed(previous: &[Self], samples: &[u16]) -> bool;
}

impl CodeValues for [u16; 3] {
    fn of(rgb: [u16; 3]) -> Self {
        rgb
    }

    fn rgb(self) -> [u16; 3] {
        self
    }

    fn matches_packed(previous: &[Self], samples: &[u16]) -> bool {
        previous.as_flattened() == samples
    }

    fn copy_from(samples: &[u16], out: &mut [Self]) {
        let (pixels, _) = samples.as_chunks::<RGB_COMPONENTS>();
        out.copy_from_slice(pixels);
    }
}

impl CodeValues for [u8; 3] {
    fn of(rgb: [u16; 3]) -> Self {
        rgb.map(narrow)
    }

    fn rgb(self) -> [u16; 3] {
        self.map(u16::from)
    }

    fn matches_packed(previous: &[Self], samples: &[u16]) -> bool {
        let previous = previous.as_flattened();
        previous.len() == samples.len()
            && previous
                .chunks(128)
                .zip(samples.chunks(128))
                .all(|(before, now)| {
                    before.iter().zip(now).fold(0, |differences, (&old, &new)| {
                        differences | (u16::from(old) ^ new)
                    }) == 0
                })
    }

    fn copy_from(samples: &[u16], out: &mut [Self]) {
        // One flat loop over the samples: narrowing pixel by pixel through `[u16; 3]` took about
        // 21 instructions per pixel.
        debug_assert!(u8::try_from(samples.iter().copied().max().unwrap_or(0)).is_ok());
        for (out, &sample) in out.as_flattened_mut().iter_mut().zip(samples) {
            *out = u8::try_from(sample).unwrap_or(u8::MAX);
        }
    }
}

/// The code value `code` of 8-bit video in a byte. The bound holds by construction, so the
/// loops over the pixels keep no panic; a debug build still checks it.
fn narrow(code: u16) -> u8 {
    debug_assert!(u8::try_from(code).is_ok(), "{code} is above a byte");
    u8::try_from(code).unwrap_or(u8::MAX)
}

/// Sets `out`, which holds one pixel per column, to the R'G'B' code values of
/// one row of `frame`, left to right, by the rule of [`rgb_row`].
///
/// # Panics
///
/// When `row` is not below the frame's height, or `out` does not hold one
/// pixel per column.
pub(crate) fn rgb_row_into<C: CodeValues>(frame: &Frame, row: usize, out: &mut [C]) {
    let width = frame.width();
    assert!(row < frame.height(), "row {row} is outside the frame");
    assert_eq!(out.len(), width, "one pixel per column");
    match frame.pixels() {
        Pixels::PackedRgb(samples) => {
            let row_samples = &samples[row * width * RGB_COMPONENTS..][..width * RGB_COMPONENTS];
            C::copy_from(row_samples, out);
        }
        Pixels::PlanarYCbCr {
            subsampling,
            y,
            cb,
            cr,
        } => {
            let format = frame.format();
            let converter =
                Converter::new(format.colour.matrix, format.colour.range, format.bit_depth);
            let shift = subsampling.horizontal_shift();
            let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
            let chroma_start = (row >> subsampling.vertical_shift()) * chroma_width;
            let luma = &y[row * width..][..width];
            let cb = &cb[chroma_start..][..chroma_width];
            let cr = &cr[chroma_start..][..chroma_width];
            match &converter.conversion {
                Conversion::Weighted(coefficients) if shift == 1 => {
                    // Horizontally adjacent samples share the same chroma in 4:2:0 and 4:2:2.
                    for pair in 0..width / 2 {
                        let offsets = converter.chroma_offsets(*coefficients, cb[pair], cr[pair]);
                        let first = pair * 2;
                        out[first] = C::of(converter.add_luma(luma[first], offsets));
                        out[first + 1] = C::of(converter.add_luma(luma[first + 1], offsets));
                    }
                    if width % 2 == 1 {
                        let last = width - 1;
                        out[last] =
                            C::of(converter.convert([luma[last], cb[last >> 1], cr[last >> 1]]));
                    }
                }
                Conversion::Weighted(coefficients) => {
                    for (column, (&luma, out)) in luma.iter().zip(out).enumerate() {
                        let chroma = column >> shift;
                        let offsets =
                            converter.chroma_offsets(*coefficients, cb[chroma], cr[chroma]);
                        *out = C::of(converter.add_luma(luma, offsets));
                    }
                }
                _ => {
                    for (column, (&luma, out)) in luma.iter().zip(out).enumerate() {
                        *out = C::of(converter.convert([
                            luma,
                            cb[column >> shift],
                            cr[column >> shift],
                        ]));
                    }
                }
            }
        }
    }
}

/// The forward and inverse Q28 tables used by BT.2020 constant-luminance conversion.
/// Each contains 65,537 entries at input levels `index / 32768`, from zero through two.
/// Exposed for independent numerical and cross-platform verification.
#[must_use]
pub fn constant_luminance_tables() -> (&'static [u32], &'static [u32]) {
    let tables = constant_luminance::tables();
    (&tables.forward, &tables.inverse)
}
