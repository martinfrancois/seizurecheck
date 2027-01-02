//! Colour conversion: Y'CbCr and `YCgCo` to R'G'B' code values, in integers.
//!
//! The result keeps the bit depth and the range of the frame, so a narrow-range
//! frame gives narrow-range R'G'B' and values above nominal white survive
//! until the photometric model reads them.

// A converted code value picks the lookup table entry that decides a verdict.
#![deny(clippy::float_arithmetic)]

#[cfg(target_arch = "x86_64")]
mod avx2;
mod constant_luminance;

use crate::colour::{
    BT601_LUMA_WEIGHTS, BT709_LUMA_WEIGHTS, BT2020_LUMA_WEIGHTS, FCC_LUMA_WEIGHTS,
    LUMA_WEIGHT_DENOMINATOR, LumaWeights, Matrix, NARROW_RANGE_CHROMA_SPAN_8_BIT,
    NARROW_RANGE_LUMA_SPAN_8_BIT, Range,
};
use crate::frame::{BitDepth, ChromaSubsampling, Frame, Pixels, RGB_COMPONENTS};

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

/// Precomputed chroma offsets for 8-bit weighted Y'CbCr conversion, exact against
/// [`Converter::chroma_offsets`] for every 8-bit `(cb, cr)` pair.
struct Table8 {
    /// What the entries are built from. The form for AVX2 multiplies by these instead of reading
    /// the entries.
    #[cfg_attr(
        not(target_arch = "x86_64"),
        expect(dead_code, reason = "read by the form for AVX2 only")
    )]
    coefficients: Coefficients,
    cr_to_red: [i16; 256],
    blue_to_green: [i64; 256],
    red_to_green: [i64; 256],
    cb_to_blue: [i16; 256],
}

impl Table8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "i is in 0..256 and 8-bit chroma offsets stay within -256..=256"
    )]
    const fn new(coefficients: Coefficients) -> Self {
        let half = 1_i64 << (COEFFICIENT_BITS - 1);
        let mut cr_to_red = [0_i16; 256];
        let mut blue_to_green = [0_i64; 256];
        let mut red_to_green = [0_i64; 256];
        let mut cb_to_blue = [0_i16; 256];
        let mut i = 0;
        while i < 256 {
            let delta = i as i64 - 128;
            cr_to_red[i] = ((coefficients.cr_to_red * delta + half) >> COEFFICIENT_BITS) as i16;
            blue_to_green[i] = -coefficients.cb_to_green * delta;
            red_to_green[i] = -coefficients.cr_to_green * delta + half;
            cb_to_blue[i] = ((coefficients.cb_to_blue * delta + half) >> COEFFICIENT_BITS) as i16;
            i += 1;
        }
        Self {
            coefficients,
            cr_to_red,
            blue_to_green,
            red_to_green,
            cb_to_blue,
        }
    }

    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "8-bit chroma offsets stay within -256..=256 and fit i16"
    )]
    fn chroma_offsets_u8(&self, cb: u8, cr: u8) -> [i16; 3] {
        let cb = usize::from(cb);
        let cr = usize::from(cr);
        [
            self.cr_to_red[cr],
            ((self.blue_to_green[cb] + self.red_to_green[cr]) >> COEFFICIENT_BITS) as i16,
            self.cb_to_blue[cb],
        ]
    }

    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "8-bit chroma offsets stay within -256..=256 and fit i16"
    )]
    fn chroma_offsets(&self, cb: u16, cr: u16) -> [i16; 3] {
        debug_assert!(cb <= 255 && cr <= 255);
        let cb = usize::from(cb) & 0xFF;
        let cr = usize::from(cr) & 0xFF;
        [
            self.cr_to_red[cr],
            ((self.blue_to_green[cb] + self.red_to_green[cr]) >> COEFFICIENT_BITS) as i16,
            self.cb_to_blue[cb],
        ]
    }
}

static TABLE8_FCC_NARROW: Table8 = Table8::new(FCC_NARROW);
static TABLE8_FCC_FULL: Table8 = Table8::new(FCC_FULL);
static TABLE8_BT601_NARROW: Table8 = Table8::new(BT601_NARROW);
static TABLE8_BT601_FULL: Table8 = Table8::new(BT601_FULL);
static TABLE8_BT709_NARROW: Table8 = Table8::new(BT709_NARROW);
static TABLE8_BT709_FULL: Table8 = Table8::new(BT709_FULL);
static TABLE8_BT2020_NARROW: Table8 = Table8::new(BT2020_NARROW);
static TABLE8_BT2020_FULL: Table8 = Table8::new(BT2020_FULL);

fn table8(matrix: Matrix, range: Range) -> Option<&'static Table8> {
    match (matrix, range) {
        (Matrix::Fcc, Range::Narrow) => Some(&TABLE8_FCC_NARROW),
        (Matrix::Fcc, Range::Full) => Some(&TABLE8_FCC_FULL),
        (Matrix::Bt601, Range::Narrow) => Some(&TABLE8_BT601_NARROW),
        (Matrix::Bt601, Range::Full) => Some(&TABLE8_BT601_FULL),
        (Matrix::Bt709, Range::Narrow) => Some(&TABLE8_BT709_NARROW),
        (Matrix::Bt709, Range::Full) => Some(&TABLE8_BT709_FULL),
        (Matrix::Bt2020NonConstant, Range::Narrow) => Some(&TABLE8_BT2020_NARROW),
        (Matrix::Bt2020NonConstant, Range::Full) => Some(&TABLE8_BT2020_FULL),
        _ => None,
    }
}

const CLAMP_U8_BIAS: i16 = 256;

const CLAMP_U8: [u8; 1024] = {
    let mut table = [0_u8; 1024];
    let mut i = 0_usize;
    while i < 1024 {
        let clamped = i.saturating_sub(CLAMP_U8_BIAS.cast_unsigned() as usize);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "clamped is checked to be strictly less than 255 before casting to u8"
        )]
        {
            table[i] = if clamped >= 255 { 255 } else { clamped as u8 };
        }
        i += 1;
    }
    table
};

#[inline]
#[expect(
    clippy::cast_sign_loss,
    reason = "8-bit luma is in 0..=255 and chroma offsets stay within -240..=240, so y + offset + 256 fits 0..1024"
)]
fn add_luma8_u8(luma: u8, [dr, dg, db]: [i16; 3]) -> [u8; 3] {
    let y = i16::from(luma) + CLAMP_U8_BIAS;
    [
        CLAMP_U8[(y + dr) as usize & 1023],
        CLAMP_U8[(y + dg) as usize & 1023],
        CLAMP_U8[(y + db) as usize & 1023],
    ]
}

#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "8-bit luma is in 0..=255 and chroma offsets stay within -240..=240, so y + offset + 256 fits 0..1024"
)]
fn add_luma8(luma: u16, [dr, dg, db]: [i16; 3]) -> [u8; 3] {
    debug_assert!(luma <= 255);
    let y = luma as i16 + CLAMP_U8_BIAS;
    [
        CLAMP_U8[(y + dr) as usize & 1023],
        CLAMP_U8[(y + dg) as usize & 1023],
        CLAMP_U8[(y + db) as usize & 1023],
    ]
}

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

    /// The 8-bit code values `rgb`.
    fn of_bytes(rgb: [u8; 3]) -> Self;

    /// Borrows the slice as 8-bit code values when this representation is `[u8; 3]`.
    fn as_bytes(slice: &[Self]) -> Option<&[[u8; 3]]>;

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

    fn of_bytes(rgb: [u8; 3]) -> Self {
        rgb.map(u16::from)
    }

    fn as_bytes(_slice: &[Self]) -> Option<&[[u8; 3]]> {
        None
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

    fn of_bytes(rgb: [u8; 3]) -> Self {
        rgb
    }

    fn as_bytes(slice: &[Self]) -> Option<&[[u8; 3]]> {
        Some(slice)
    }

    fn rgb(self) -> [u16; 3] {
        self.map(u16::from)
    }

    fn matches_packed(previous: &[Self], samples: &[u16]) -> bool {
        let previous = previous.as_flattened();
        if previous.len() != samples.len() {
            return false;
        }
        let (prev_blocks, prev_tail) = previous.as_chunks::<256>();
        let (samp_blocks, samp_tail) = samples.as_chunks::<256>();
        for (before, now) in prev_blocks.iter().zip(samp_blocks) {
            let mut acc = [0_u16; 16];
            for (b, n) in before
                .as_chunks::<16>()
                .0
                .iter()
                .zip(now.as_chunks::<16>().0)
            {
                for i in 0..16 {
                    acc[i] |= u16::from(b[i]) ^ n[i];
                }
            }
            if acc.into_iter().fold(0_u16, |a, b| a | b) != 0 {
                return false;
            }
        }
        prev_tail
            .iter()
            .zip(samp_tail)
            .all(|(&old, &new)| u16::from(old) == new)
    }

    fn copy_from(samples: &[u16], out: &mut [Self]) {
        // One flat loop over the samples: narrowing pixel by pixel through `[u16; 3]` took about
        // 21 instructions per pixel.
        debug_assert!(u8::try_from(samples.iter().copied().max().unwrap_or(0)).is_ok());
        for (out, &sample) in out.as_flattened_mut().iter_mut().zip(samples) {
            *out = sample.min(255) as u8;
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
    let _ = rgb_row_into_grey_hint(frame, row, out);
}

/// Like [`rgb_row_into`], returning `true` when the row is guaranteed greyscale (`r == g == b`
/// on every pixel) so callers can skip a second pass checking for colour.
#[expect(
    clippy::too_many_lines,
    reason = "handles packed RGB, 16-bit and 8-bit planar YCbCr layouts with neutral-chroma fast paths"
)]
pub(crate) fn rgb_row_into_grey_hint<C: CodeValues>(
    frame: &Frame,
    row: usize,
    out: &mut [C],
) -> bool {
    let width = frame.width();
    assert!(row < frame.height(), "row {row} is outside the frame");
    assert_eq!(out.len(), width, "one pixel per column");
    match frame.pixels() {
        Pixels::PackedRgb(samples) => {
            let row_samples = &samples[row * width * RGB_COMPONENTS..][..width * RGB_COMPONENTS];
            C::copy_from(row_samples, out);
            false
        }
        Pixels::PlanarYCbCr {
            subsampling,
            y,
            cb,
            cr,
        } => {
            let format = frame.format();
            let shift = subsampling.horizontal_shift();
            let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
            let chroma_start = (row >> subsampling.vertical_shift()) * chroma_width;
            let luma = &y[row * width..][..width];
            let cb = &cb[chroma_start..][..chroma_width];
            let cr = &cr[chroma_start..][..chroma_width];
            if format.bit_depth.bits() == 8
                && let Some(table) = table8(format.colour.matrix, format.colour.range)
            {
                if table.chroma_offsets(128, 128) == [0, 0, 0]
                    && cb.iter().all(|&v| v == 128)
                    && cr.iter().all(|&v| v == 128)
                {
                    for (&y, dst) in luma.iter().zip(out.iter_mut()) {
                        let g = narrow(y);
                        *dst = C::of_bytes([g, g, g]);
                    }
                    return true;
                }
                if shift == 1 {
                    let pairs = width / 2;
                    for ((&cb, &cr), (luma_pair, out_pair)) in
                        cb[..pairs].iter().zip(&cr[..pairs]).zip(
                            luma.as_chunks::<2>()
                                .0
                                .iter()
                                .zip(out.as_chunks_mut::<2>().0.iter_mut()),
                        )
                    {
                        let offsets = table.chroma_offsets(cb, cr);
                        out_pair[0] = C::of_bytes(add_luma8(luma_pair[0], offsets));
                        out_pair[1] = C::of_bytes(add_luma8(luma_pair[1], offsets));
                    }
                    if width % 2 == 1 {
                        let last = width - 1;
                        let offsets = table.chroma_offsets(cb[last >> 1], cr[last >> 1]);
                        out[last] = C::of_bytes(add_luma8(luma[last], offsets));
                    }
                } else {
                    for (column, (&luma, out)) in luma.iter().zip(out).enumerate() {
                        let chroma = column >> shift;
                        let offsets = table.chroma_offsets(cb[chroma], cr[chroma]);
                        *out = C::of_bytes(add_luma8(luma, offsets));
                    }
                }
                return false;
            }
            let converter =
                Converter::new(format.colour.matrix, format.colour.range, format.bit_depth);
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
            false
        }
        Pixels::PlanarYCbCr8 {
            subsampling,
            y,
            cb,
            cr,
        } => {
            let format = frame.format();
            let shift = subsampling.horizontal_shift();
            let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
            let chroma_start = (row >> subsampling.vertical_shift()) * chroma_width;
            let luma = &y[row * width..][..width];
            let cb = &cb[chroma_start..][..chroma_width];
            let cr = &cr[chroma_start..][..chroma_width];
            if format.bit_depth.bits() == 8
                && let Some(table) = table8(format.colour.matrix, format.colour.range)
            {
                if table.chroma_offsets_u8(128, 128) == [0, 0, 0]
                    && cb.iter().all(|&v| v == 128)
                    && cr.iter().all(|&v| v == 128)
                {
                    for (&g, dst) in luma.iter().zip(out.iter_mut()) {
                        *dst = C::of_bytes([g, g, g]);
                    }
                    return true;
                }
                if shift == 1 {
                    let pairs = width / 2;
                    for ((&cb, &cr), (luma_pair, out_pair)) in
                        cb[..pairs].iter().zip(&cr[..pairs]).zip(
                            luma.as_chunks::<2>()
                                .0
                                .iter()
                                .zip(out.as_chunks_mut::<2>().0.iter_mut()),
                        )
                    {
                        let offsets = table.chroma_offsets_u8(cb, cr);
                        out_pair[0] = C::of_bytes(add_luma8_u8(luma_pair[0], offsets));
                        out_pair[1] = C::of_bytes(add_luma8_u8(luma_pair[1], offsets));
                    }
                    if width % 2 == 1 {
                        let last = width - 1;
                        let offsets = table.chroma_offsets_u8(cb[last >> 1], cr[last >> 1]);
                        out[last] = C::of_bytes(add_luma8_u8(luma[last], offsets));
                    }
                } else {
                    for (column, (&luma, out)) in luma.iter().zip(out).enumerate() {
                        let chroma = column >> shift;
                        let offsets = table.chroma_offsets_u8(cb[chroma], cr[chroma]);
                        *out = C::of_bytes(add_luma8_u8(luma, offsets));
                    }
                }
                return false;
            }
            let converter =
                Converter::new(format.colour.matrix, format.colour.range, format.bit_depth);
            for (column, (&luma, out)) in luma.iter().zip(out).enumerate() {
                *out = C::of(converter.convert([
                    u16::from(luma),
                    u16::from(cb[column >> shift]),
                    u16::from(cr[column >> shift]),
                ]));
            }
            false
        }
    }
}

/// Converts a single pixel `(x, y)` of `frame` to exact 8-bit R'G'B' when the frame is 8-bit
/// weighted `PlanarYCbCr8` or `PlanarYCbCr` (matching [`rgb_row_into`] and [`rgb_band_into_8`]
/// bit-for-bit). Returns `None` for other formats so callers can fall back to [`rgb_pixel`].
#[inline]
pub(crate) fn rgb_pixel_8(frame: &Frame, x: usize, y: usize) -> Option<[u8; 3]> {
    let width = frame.width();
    let format = frame.format();
    if format.bit_depth.bits() != 8 {
        return None;
    }
    match frame.pixels() {
        Pixels::PlanarYCbCr8 {
            subsampling,
            y: y_plane,
            cb,
            cr,
        } => {
            let table = table8(format.colour.matrix, format.colour.range)?;
            let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
            let ci = (y >> subsampling.vertical_shift()) * chroma_width
                + (x >> subsampling.horizontal_shift());
            let offsets = table.chroma_offsets_u8(cb[ci], cr[ci]);
            Some(add_luma8_u8(y_plane[y * width + x], offsets))
        }
        Pixels::PlanarYCbCr {
            subsampling,
            y: y_plane,
            cb,
            cr,
        } => {
            let table = table8(format.colour.matrix, format.colour.range)?;
            let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
            let ci = (y >> subsampling.vertical_shift()) * chroma_width
                + (x >> subsampling.horizontal_shift());
            let offsets = table.chroma_offsets(cb[ci], cr[ci]);
            Some(add_luma8(y_plane[y * width + x], offsets))
        }
        Pixels::PackedRgb(_) => None,
    }
}

/// Converts a single pixel `(x, y)` of `frame` to exact R'G'B' code values, matching
/// [`rgb_row_into`] bit-for-bit across every pixel layout, matrix, range, and bit depth.
#[inline]
pub(crate) fn rgb_pixel(frame: &Frame, x: usize, y: usize) -> [u16; 3] {
    if let Some([r, g, b]) = rgb_pixel_8(frame, x, y) {
        return [u16::from(r), u16::from(g), u16::from(b)];
    }
    let width = frame.width();
    match frame.pixels() {
        Pixels::PackedRgb(samples) => {
            let o = (y * width + x) * RGB_COMPONENTS;
            [samples[o], samples[o + 1], samples[o + 2]]
        }
        Pixels::PlanarYCbCr {
            subsampling,
            y: y_plane,
            cb,
            cr,
        } => {
            let format = frame.format();
            let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
            let ci = (y >> subsampling.vertical_shift()) * chroma_width
                + (x >> subsampling.horizontal_shift());
            let converter =
                Converter::new(format.colour.matrix, format.colour.range, format.bit_depth);
            converter.convert([y_plane[y * width + x], cb[ci], cr[ci]])
        }
        Pixels::PlanarYCbCr8 {
            subsampling,
            y: y_plane,
            cb,
            cr,
        } => {
            let format = frame.format();
            let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
            let ci = (y >> subsampling.vertical_shift()) * chroma_width
                + (x >> subsampling.horizontal_shift());
            let converter =
                Converter::new(format.colour.matrix, format.colour.range, format.bit_depth);
            converter.convert([
                u16::from(y_plane[y * width + x]),
                u16::from(cb[ci]),
                u16::from(cr[ci]),
            ])
        }
    }
}

/// The R'G'B' code values of the pixels of `frame` at `places`, each a column and a row, as
/// [`rgb_pixel`] gives them. All codes are read before the first is converted: places far apart
/// wait for memory, and reads that follow each other closely wait together.
pub(crate) fn rgb_pixels(frame: &Frame, places: &[(usize, usize)]) -> Vec<[u16; 3]> {
    let width = frame.width();
    let chroma_index = |subsampling: ChromaSubsampling| {
        let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
        let (across, down) = (subsampling.horizontal_shift(), subsampling.vertical_shift());
        move |x: usize, y: usize| (y >> down) * chroma_width + (x >> across)
    };
    let mut codes: Vec<[u16; 3]> = match frame.pixels() {
        Pixels::PackedRgb(samples) => {
            let code = |&(x, y): &(usize, usize)| {
                let first = (y * width + x) * RGB_COMPONENTS;
                [samples[first], samples[first + 1], samples[first + 2]]
            };
            return places.iter().map(code).collect();
        }
        Pixels::PlanarYCbCr {
            subsampling,
            y: luma,
            cb,
            cr,
        } => {
            let chroma_index = chroma_index(*subsampling);
            let code = |&(x, y): &(usize, usize)| {
                let chroma = chroma_index(x, y);
                [luma[y * width + x], cb[chroma], cr[chroma]]
            };
            places.iter().map(code).collect()
        }
        Pixels::PlanarYCbCr8 {
            subsampling,
            y: luma,
            cb,
            cr,
        } => {
            let chroma_index = chroma_index(*subsampling);
            let code = |&(x, y): &(usize, usize)| {
                let chroma = chroma_index(x, y);
                [luma[y * width + x], cb[chroma], cr[chroma]].map(u16::from)
            };
            places.iter().map(code).collect()
        }
    };
    let format = frame.format();
    let (matrix, range) = (format.colour.matrix, format.colour.range);
    let table = table8(matrix, range).filter(|_| format.bit_depth.bits() == 8);
    if let Some(table) = table {
        for code in &mut codes {
            let [luma, cb, cr] = *code;
            *code = add_luma8(luma, table.chroma_offsets(cb, cr)).map(u16::from);
        }
    } else {
        let converter = Converter::new(matrix, range, format.bit_depth);
        for code in &mut codes {
            *code = converter.convert(*code);
        }
    }
    codes
}

/// Sets `out`, which holds `rows * width` pixels in row-major order starting at
/// `first_row`, to the 8-bit R'G'B' code values of that band of `frame`.
///
/// For 8-bit 4:2:0 frames with a weighted matrix, vertically paired rows share
/// each chroma sample so the chroma offset lookup runs once per 2x2 pixel block.
///
/// # Panics
///
/// When `out.len()` is not a multiple of the frame's width or the band extends
/// past the frame's height.
#[inline]
pub(crate) fn rgb_band_into_8(frame: &Frame, first_row: usize, out: &mut [[u8; 3]]) {
    #[cfg(target_arch = "x86_64")]
    if let Some(avx2) = crate::simd::avx2()
        && rgb_band_into_8_with_avx2(avx2, frame, first_row, out)
    {
        return;
    }
    rgb_band_into_8_plain(frame, first_row, out);
}

/// Converts the band as [`rgb_band_into_8`] does and returns `true`, when the frame is 8-bit 4:2:0
/// with a weighted matrix, its width a multiple of 32 and the band made of pairs of rows that share
/// their chroma. Leaves `out` as it is and returns `false` otherwise, also for a band that the plain
/// form panics on.
#[cfg(target_arch = "x86_64")]
#[inline(never)]
fn rgb_band_into_8_with_avx2(
    avx2: crate::simd::Avx2,
    frame: &Frame,
    first_row: usize,
    out: &mut [[u8; 3]],
) -> bool {
    let width = frame.width();
    let format = frame.format();
    let Pixels::PlanarYCbCr8 {
        subsampling,
        y,
        cb,
        cr,
    } = frame.pixels()
    else {
        return false;
    };
    if format.bit_depth.bits() != 8
        || subsampling.horizontal_shift() != 1
        || subsampling.vertical_shift() != 1
        || width == 0
        || !width.is_multiple_of(32)
        || !first_row.is_multiple_of(2)
        || !out.len().is_multiple_of(2 * width)
    {
        return false;
    }
    let rows = out.len() / width;
    let Some(table) = table8(format.colour.matrix, format.colour.range) else {
        return false;
    };
    let end_row = first_row + rows;
    if end_row > frame.height() {
        return false;
    }
    let chroma_width = width / 2;
    let luma = &y[first_row * width..][..rows * width];
    let chroma = (first_row / 2) * chroma_width..(end_row / 2) * chroma_width;
    let digits = avx2::Digits::new(&table.coefficients);
    avx2::interleaved(
        avx2,
        &digits,
        width,
        luma,
        &cb[chroma.clone()],
        &cr[chroma],
        out,
    );
    true
}

/// The form of [`rgb_band_into_8`] that runs on every processor.
#[inline(never)]
#[expect(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "specialized 2x2 4:2:0 band converters for PlanarYCbCr8 and PlanarYCbCr share the same band entry point"
)]
fn rgb_band_into_8_plain(frame: &Frame, first_row: usize, out: &mut [[u8; 3]]) {
    let width = frame.width();
    assert!(
        out.len().is_multiple_of(width),
        "band length must be a multiple of frame width"
    );
    let rows = out.len() / width;
    assert!(
        first_row + rows <= frame.height(),
        "band {first_row}..{} is outside the frame",
        first_row + rows
    );
    let format = frame.format();
    if let Pixels::PlanarYCbCr8 {
        subsampling,
        y,
        cb,
        cr,
    } = frame.pixels()
        && format.bit_depth.bits() == 8
        && subsampling.horizontal_shift() == 1
        && subsampling.vertical_shift() == 1
        && let Some(table) = table8(format.colour.matrix, format.colour.range)
    {
        let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
        let pairs = width / 2;
        let has_odd_col = width % 2 == 1;
        let mut row = first_row;
        let mut out_offset = 0;
        let end_row = first_row + rows;
        if row < end_row && row % 2 == 1 {
            rgb_row_into(frame, row, &mut out[out_offset..out_offset + width]);
            row += 1;
            out_offset += width;
        }
        while row + 1 < end_row {
            let chroma_start = (row >> 1) * chroma_width;
            let blue_row = &cb[chroma_start..][..chroma_width];
            let red_row = &cr[chroma_start..][..chroma_width];
            let luma0 = &y[row * width..][..width];
            let luma1 = &y[(row + 1) * width..][..width];
            let (out0, out1) = out[out_offset..out_offset + 2 * width].split_at_mut(width);
            let mut x = 0;
            let vec_end = width & !15;
            while x < vec_end {
                let cx = x >> 1;
                let mut dr16 = [0_i16; 16];
                let mut dg16 = [0_i16; 16];
                let mut db16 = [0_i16; 16];
                for p in 0..8 {
                    let [dr, dg, db] = table.chroma_offsets_u8(blue_row[cx + p], red_row[cx + p]);
                    dr16[2 * p] = dr;
                    dr16[2 * p + 1] = dr;
                    dg16[2 * p] = dg;
                    dg16[2 * p + 1] = dg;
                    db16[2 * p] = db;
                    db16[2 * p + 1] = db;
                }
                let y0: &[u8; 16] = luma0[x..x + 16].try_into().expect("16 luma0");
                let y1: &[u8; 16] = luma1[x..x + 16].try_into().expect("16 luma1");
                let mut r0 = [0_u8; 16];
                let mut g0 = [0_u8; 16];
                let mut b0 = [0_u8; 16];
                let mut r1 = [0_u8; 16];
                let mut g1 = [0_u8; 16];
                let mut b1 = [0_u8; 16];
                #[expect(clippy::cast_sign_loss, reason = "clamped to 0..=255")]
                for i in 0..16 {
                    let v0 = i16::from(y0[i]);
                    r0[i] = (v0 + dr16[i]).clamp(0, 255) as u8;
                    g0[i] = (v0 + dg16[i]).clamp(0, 255) as u8;
                    b0[i] = (v0 + db16[i]).clamp(0, 255) as u8;
                    let v1 = i16::from(y1[i]);
                    r1[i] = (v1 + dr16[i]).clamp(0, 255) as u8;
                    g1[i] = (v1 + dg16[i]).clamp(0, 255) as u8;
                    b1[i] = (v1 + db16[i]).clamp(0, 255) as u8;
                }
                let o0: &mut [[u8; 3]; 16] = (&mut out0[x..x + 16]).try_into().expect("16 rgb0");
                let o1: &mut [[u8; 3]; 16] = (&mut out1[x..x + 16]).try_into().expect("16 rgb1");
                for i in 0..16 {
                    o0[i] = [r0[i], g0[i], b0[i]];
                    o1[i] = [r1[i], g1[i], b1[i]];
                }
                x += 16;
            }
            for ((&cb_s, &cr_s), ((l0, o0), (l1, o1))) in blue_row[vec_end >> 1..pairs]
                .iter()
                .zip(&red_row[vec_end >> 1..pairs])
                .zip(
                    luma0[vec_end..]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .zip(out0[vec_end..].as_chunks_mut::<2>().0.iter_mut())
                        .zip(
                            luma1[vec_end..]
                                .as_chunks::<2>()
                                .0
                                .iter()
                                .zip(out1[vec_end..].as_chunks_mut::<2>().0.iter_mut()),
                        ),
                )
            {
                let offsets = table.chroma_offsets_u8(cb_s, cr_s);
                o0[0] = add_luma8_u8(l0[0], offsets);
                o0[1] = add_luma8_u8(l0[1], offsets);
                o1[0] = add_luma8_u8(l1[0], offsets);
                o1[1] = add_luma8_u8(l1[1], offsets);
            }
            if has_odd_col {
                let last = width - 1;
                let offsets = table.chroma_offsets_u8(blue_row[last >> 1], red_row[last >> 1]);
                out0[last] = add_luma8_u8(luma0[last], offsets);
                out1[last] = add_luma8_u8(luma1[last], offsets);
            }
            row += 2;
            out_offset += 2 * width;
        }
        if row < end_row {
            rgb_row_into(frame, row, &mut out[out_offset..out_offset + width]);
        }
        return;
    }
    if let Pixels::PlanarYCbCr {
        subsampling,
        y,
        cb,
        cr,
    } = frame.pixels()
        && format.bit_depth.bits() == 8
        && subsampling.horizontal_shift() == 1
        && subsampling.vertical_shift() == 1
        && let Some(table) = table8(format.colour.matrix, format.colour.range)
    {
        let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
        let pairs = width / 2;
        let has_odd_col = width % 2 == 1;
        let mut row = first_row;
        let mut out_offset = 0;
        let end_row = first_row + rows;
        if row < end_row && row % 2 == 1 {
            rgb_row_into(frame, row, &mut out[out_offset..out_offset + width]);
            row += 1;
            out_offset += width;
        }
        while row + 1 < end_row {
            let chroma_start = (row >> 1) * chroma_width;
            let blue_row = &cb[chroma_start..][..chroma_width];
            let red_row = &cr[chroma_start..][..chroma_width];
            let luma0 = &y[row * width..][..width];
            let luma1 = &y[(row + 1) * width..][..width];
            let (out0, out1) = out[out_offset..out_offset + 2 * width].split_at_mut(width);
            for ((&cb_s, &cr_s), ((l0, o0), (l1, o1))) in
                blue_row[..pairs].iter().zip(&red_row[..pairs]).zip(
                    luma0
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .zip(out0.as_chunks_mut::<2>().0.iter_mut())
                        .zip(
                            luma1
                                .as_chunks::<2>()
                                .0
                                .iter()
                                .zip(out1.as_chunks_mut::<2>().0.iter_mut()),
                        ),
                )
            {
                let offsets = table.chroma_offsets(cb_s, cr_s);
                o0[0] = add_luma8(l0[0], offsets);
                o0[1] = add_luma8(l0[1], offsets);
                o1[0] = add_luma8(l1[0], offsets);
                o1[1] = add_luma8(l1[1], offsets);
            }
            if has_odd_col {
                let last = width - 1;
                let offsets = table.chroma_offsets(blue_row[last >> 1], red_row[last >> 1]);
                out0[last] = add_luma8(luma0[last], offsets);
                out1[last] = add_luma8(luma1[last], offsets);
            }
            row += 2;
            out_offset += 2 * width;
        }
        if row < end_row {
            rgb_row_into(frame, row, &mut out[out_offset..out_offset + width]);
        }
        return;
    }
    for (offset, row_out) in out.chunks_exact_mut(width).enumerate() {
        rgb_row_into(frame, first_row + offset, row_out);
    }
}

/// Packs 8 `{0, 1}` bytes into an 8-bit mask in 1 multiply + 1 shift (zero carry into bit 56).
#[cfg(test)]
#[inline]
fn pack_8_flags(flags: [u8; 8]) -> u64 {
    const PACK8_MUL: u64 = 0x0102_0408_1020_4080;
    u64::from_le_bytes(flags).wrapping_mul(PACK8_MUL) >> 56
}

/// Packs 16 boolean flags into a 16-bit mask in the low bits of a `u64`, auto-vectorizing
/// to baseline SSE2 `pmovmskb`.
#[inline(always)]
#[expect(clippy::inline_always, reason = "hot 16-pixel SSE2 pmovmskb bitpack")]
fn pack_16_bools(flags: [bool; 16]) -> u64 {
    let mut bits = 0_u16;
    for (i, &f) in flags.iter().enumerate() {
        bits |= u16::from(f) << i;
    }
    u64::from(bits)
}

/// Sets `(out_r, out_g, out_b)`, each holding `rows * width` samples in row-major order starting
/// at `first_row`, to the 8-bit R'G'B' code values of that band of `frame` in `SoA` layout
/// (zero `AoS` interleaving for 8-bit 4:2:0 planar `Y'CbCr` frames).
///
/// # Panics
///
/// When output slice lengths disagree, are not a multiple of the frame's width, or the band
/// extends past the frame's height.
#[inline(never)]
#[expect(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "specialized 2x2 4:2:0 PlanarYCbCr8 SoA band converter with general fallback"
)]
pub(crate) fn rgb_band_into_8_soa(
    frame: &Frame,
    first_row: usize,
    out_r: &mut [u8],
    out_g: &mut [u8],
    out_b: &mut [u8],
) {
    let width = frame.width();
    assert!(
        out_r.len() == out_g.len() && out_r.len() == out_b.len(),
        "SoA channel slices must have equal length"
    );
    assert!(
        out_r.len().is_multiple_of(width),
        "band length must be a multiple of frame width"
    );
    let rows = out_r.len() / width;
    assert!(
        first_row + rows <= frame.height(),
        "band {first_row}..{} is outside the frame",
        first_row + rows
    );
    let format = frame.format();
    if let Pixels::PlanarYCbCr8 {
        subsampling,
        y,
        cb,
        cr,
    } = frame.pixels()
        && format.bit_depth.bits() == 8
        && subsampling.horizontal_shift() == 1
        && subsampling.vertical_shift() == 1
        && let Some(table) = table8(format.colour.matrix, format.colour.range)
    {
        let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
        let pairs = width / 2;
        let has_odd_col = width % 2 == 1;
        let mut row = first_row;
        let mut out_offset = 0;
        let end_row = first_row + rows;
        let mut row_tmp = Vec::new();
        if row < end_row && row % 2 == 1 {
            row_tmp.resize(width, [0_u8; 3]);
            rgb_row_into(frame, row, &mut row_tmp);
            for (x, &[r, g, b]) in row_tmp.iter().enumerate() {
                out_r[out_offset + x] = r;
                out_g[out_offset + x] = g;
                out_b[out_offset + x] = b;
            }
            row += 1;
            out_offset += width;
        }
        while row + 1 < end_row {
            let chroma_start = (row >> 1) * chroma_width;
            let blue_row = &cb[chroma_start..][..chroma_width];
            let red_row = &cr[chroma_start..][..chroma_width];
            let luma0 = &y[row * width..][..width];
            let luma1 = &y[(row + 1) * width..][..width];
            let (or0, or1) = out_r[out_offset..out_offset + 2 * width].split_at_mut(width);
            let (og0, og1) = out_g[out_offset..out_offset + 2 * width].split_at_mut(width);
            let (ob0, ob1) = out_b[out_offset..out_offset + 2 * width].split_at_mut(width);
            let mut x = 0;
            let vec_end = width & !15;
            while x < vec_end {
                let cx = x >> 1;
                let mut dr16 = [0_i16; 16];
                let mut dg16 = [0_i16; 16];
                let mut db16 = [0_i16; 16];
                for p in 0..8 {
                    let [dr, dg, db] = table.chroma_offsets_u8(blue_row[cx + p], red_row[cx + p]);
                    dr16[2 * p] = dr;
                    dr16[2 * p + 1] = dr;
                    dg16[2 * p] = dg;
                    dg16[2 * p + 1] = dg;
                    db16[2 * p] = db;
                    db16[2 * p + 1] = db;
                }
                let y0: &[u8; 16] = luma0[x..x + 16].try_into().expect("16 luma0");
                let y1: &[u8; 16] = luma1[x..x + 16].try_into().expect("16 luma1");
                let r0: &mut [u8; 16] = (&mut or0[x..x + 16]).try_into().expect("16 r0");
                let g0: &mut [u8; 16] = (&mut og0[x..x + 16]).try_into().expect("16 g0");
                let b0: &mut [u8; 16] = (&mut ob0[x..x + 16]).try_into().expect("16 b0");
                let r1: &mut [u8; 16] = (&mut or1[x..x + 16]).try_into().expect("16 r1");
                let g1: &mut [u8; 16] = (&mut og1[x..x + 16]).try_into().expect("16 g1");
                let b1: &mut [u8; 16] = (&mut ob1[x..x + 16]).try_into().expect("16 b1");
                #[expect(clippy::cast_sign_loss, reason = "clamped to 0..=255")]
                for i in 0..16 {
                    let v0 = i16::from(y0[i]);
                    r0[i] = (v0 + dr16[i]).clamp(0, 255) as u8;
                    g0[i] = (v0 + dg16[i]).clamp(0, 255) as u8;
                    b0[i] = (v0 + db16[i]).clamp(0, 255) as u8;
                    let v1 = i16::from(y1[i]);
                    r1[i] = (v1 + dr16[i]).clamp(0, 255) as u8;
                    g1[i] = (v1 + dg16[i]).clamp(0, 255) as u8;
                    b1[i] = (v1 + db16[i]).clamp(0, 255) as u8;
                }
                x += 16;
            }
            for p in (vec_end >> 1)..pairs {
                let offsets = table.chroma_offsets_u8(blue_row[p], red_row[p]);
                let x0 = p * 2;
                let [r, g, b] = add_luma8_u8(luma0[x0], offsets);
                or0[x0] = r;
                og0[x0] = g;
                ob0[x0] = b;
                let [r, g, b] = add_luma8_u8(luma0[x0 + 1], offsets);
                or0[x0 + 1] = r;
                og0[x0 + 1] = g;
                ob0[x0 + 1] = b;
                let [r, g, b] = add_luma8_u8(luma1[x0], offsets);
                or1[x0] = r;
                og1[x0] = g;
                ob1[x0] = b;
                let [r, g, b] = add_luma8_u8(luma1[x0 + 1], offsets);
                or1[x0 + 1] = r;
                og1[x0 + 1] = g;
                ob1[x0 + 1] = b;
            }
            if has_odd_col {
                let last = width - 1;
                let offsets = table.chroma_offsets_u8(blue_row[last >> 1], red_row[last >> 1]);
                let [r, g, b] = add_luma8_u8(luma0[last], offsets);
                or0[last] = r;
                og0[last] = g;
                ob0[last] = b;
                let [r, g, b] = add_luma8_u8(luma1[last], offsets);
                or1[last] = r;
                og1[last] = g;
                ob1[last] = b;
            }
            row += 2;
            out_offset += 2 * width;
        }
        if row < end_row {
            row_tmp.resize(width, [0_u8; 3]);
            rgb_row_into(frame, row, &mut row_tmp);
            for (x, &[r, g, b]) in row_tmp.iter().enumerate() {
                out_r[out_offset + x] = r;
                out_g[out_offset + x] = g;
                out_b[out_offset + x] = b;
            }
        }
        return;
    }
    let mut row_tmp = vec![[0_u8; 3]; width];
    for offset in 0..rows {
        rgb_row_into(frame, first_row + offset, &mut row_tmp);
        let base = offset * width;
        let dr = &mut out_r[base..base + width];
        let dg = &mut out_g[base..base + width];
        let db = &mut out_b[base..base + width];
        for (x, &[r, g, b]) in row_tmp.iter().enumerate() {
            dr[x] = r;
            dg[x] = g;
            db[x] = b;
        }
    }
}

/// Returns a 16-bit mask of lanes where `a[i].max(low) == b[i].max(low)` via SSE2 `pmaxub + pcmpeqb + pmovmskb`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot 16-pixel SSE2 clamped equality mask"
)]
fn mask16_clamped_eq(a: [u8; 16], b: &[u8; 16], low: u8) -> u64 {
    let mut f = [false; 16];
    for i in 0..16 {
        f[i] = a[i].max(low) == b[i].max(low);
    }
    pack_16_bools(f)
}

/// Returns a 16-bit mask of lanes where `a[i] <= b[i]` via SSE2 `pminub + pcmpeqb + pmovmskb`.
#[inline(always)]
#[expect(clippy::inline_always, reason = "hot 16-pixel SSE2 unsigned le mask")]
fn mask16_le(a: [u8; 16], b: [u8; 16]) -> u64 {
    let mut f = [false; 16];
    for i in 0..16 {
        f[i] = a[i].min(b[i]) == a[i];
    }
    pack_16_bools(f)
}

/// Computes the 5 change/single-channel 16-bit masks for 16 already-converted `SoA` RGB pixels
/// against `(pr16, pg16, pb16)`, auto-vectorizing to baseline SSE2 `pcmpeqb` + `pmaxub` + `pminub` + `pmovmskb`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::needless_bitwise_bool,
    clippy::similar_names,
    reason = "hot branchless 16-pixel SSE2 5-mask kernel emitting pmovmskb"
)]
fn masks_row16_soa<const HAS_SC: bool>(
    r: [u8; 16],
    g: [u8; 16],
    b: [u8; 16],
    pr16: &[u8; 16],
    pg16: &[u8; 16],
    pb16: &[u8; 16],
    low: u8,
) -> (u64, u64, u64, u64, u64) {
    let mut eq_f = [false; 16];
    for i in 0..16 {
        eq_f[i] = (pr16[i] == r[i]) & (pg16[i] == g[i]) & (pb16[i] == b[i]);
    }
    let ch = pack_16_bools(eq_f) ^ 0xFFFF;
    if HAS_SC {
        let c0 = mask16_clamped_eq(r, pr16, low) ^ 0xFFFF;
        let c1 = mask16_clamped_eq(g, pg16, low) ^ 0xFFFF;
        let c2 = mask16_clamped_eq(b, pb16, low) ^ 0xFFFF;
        let c01 = c0 | c1;
        let lch = c01 | c2;
        let mu = (c0 & c1) | (c01 & c2);
        let si = lch & !mu;
        let r_up = mask16_le(r, *pr16) ^ 0xFFFF;
        let g_dn = mask16_le(*pg16, g) ^ 0xFFFF;
        let b_dn = mask16_le(*pb16, b) ^ 0xFFFF;
        let tw = (c0 & r_up) | (c1 & g_dn) | (c2 & b_dn);
        (ch, lch, si, mu, tw)
    } else {
        (ch, ch, 0, 0, 0)
    }
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::too_many_arguments,
    clippy::similar_names,
    reason = "hot branchless 16-pixel SSE2 YCbCr->SoA RGB + 5-mask kernel"
)]
fn convert_row16_soa<const HAS_SC: bool>(
    luma: &[u8; 16],
    dr16: &[i16; 16],
    dg16: &[i16; 16],
    db16: &[i16; 16],
    pr16: &[u8; 16],
    pg16: &[u8; 16],
    pb16: &[u8; 16],
    or16: &mut [u8; 16],
    og16: &mut [u8; 16],
    ob16: &mut [u8; 16],
    low: u8,
) -> (u64, u64, u64, u64, u64) {
    let mut r = [0_u8; 16];
    let mut g = [0_u8; 16];
    let mut b = [0_u8; 16];
    #[expect(clippy::cast_sign_loss, reason = "clamped to 0..=255")]
    for i in 0..16 {
        let v = i16::from(luma[i]);
        r[i] = (v + dr16[i]).clamp(0, 255) as u8;
        g[i] = (v + dg16[i]).clamp(0, 255) as u8;
        b[i] = (v + db16[i]).clamp(0, 255) as u8;
    }
    *or16 = r;
    *og16 = g;
    *ob16 = b;
    masks_row16_soa::<HAS_SC>(r, g, b, pr16, pg16, pb16, low)
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    reason = "const-specialized 4:2:0 temporal pre-diff, SoA RGB conversion, and 5-mask kernel"
)]
fn rgb_soa_and_masks_band_8_ycbcr_diff_inner<const HAS_SC: bool>(
    table: &Table8,
    width: usize,
    rows: usize,
    first_row: usize,
    chroma_width: usize,
    y: &[u8],
    cb: &[u8],
    cr: &[u8],
    py: &[u8],
    pcb: &[u8],
    pcr: &[u8],
    prev_r: &[u8],
    prev_g: &[u8],
    prev_b: &[u8],
    now_r: &mut [u8],
    now_g: &mut [u8],
    now_b: &mut [u8],
    low: u8,
    changed_masks: &mut [u64],
    light_changed_masks: &mut [u64],
    sc_single_masks: &mut [u64],
    sc_multi_masks: &mut [u64],
    sc_toward_masks: &mut [u64],
) -> (u64, u64) {
    const NEUTRAL_CHROMA: u64 = 0x8080_8080_8080_8080;
    let wpr = width / 64;
    let mut any_diff = 0_u64;
    let mut any_light_diff = 0_u64;

    for pair_idx in 0..(rows / 2) {
        let local_r0 = pair_idx * 2;
        let row = first_row + local_r0;
        let chroma_start = (row >> 1) * chroma_width;
        let cb_row = &cb[chroma_start..][..chroma_width];
        let cr_row = &cr[chroma_start..][..chroma_width];
        let pcb_row = &pcb[chroma_start..][..chroma_width];
        let pcr_row = &pcr[chroma_start..][..chroma_width];
        let luma0 = &y[row * width..][..width];
        let luma1 = &y[(row + 1) * width..][..width];
        let pluma0 = &py[row * width..][..width];
        let pluma1 = &py[(row + 1) * width..][..width];
        let px0 = local_r0 * width;
        let (pr0, pr1) = prev_r[px0..px0 + 2 * width].split_at(width);
        let (pg0, pg1) = prev_g[px0..px0 + 2 * width].split_at(width);
        let (pb0, pb1) = prev_b[px0..px0 + 2 * width].split_at(width);
        let (or0, or1) = now_r[px0..px0 + 2 * width].split_at_mut(width);
        let (og0, og1) = now_g[px0..px0 + 2 * width].split_at_mut(width);
        let (ob0, ob1) = now_b[px0..px0 + 2 * width].split_at_mut(width);
        let blk_row0 = local_r0 * wpr;
        let blk_row1 = (local_r0 + 1) * wpr;

        for w in 0..wpr {
            let mut ch0 = 0_u64;
            let mut lch0 = 0_u64;
            let mut si0 = 0_u64;
            let mut mu0 = 0_u64;
            let mut tw0 = 0_u64;
            let mut ch1 = 0_u64;
            let mut lch1 = 0_u64;
            let mut si1 = 0_u64;
            let mut mu1 = 0_u64;
            let mut tw1 = 0_u64;

            for q in 0..4 {
                let x = w * 64 + q * 16;
                let cx = x >> 1;
                let sh = q * 16;
                let cb_w = u64::from_ne_bytes(cb_row[cx..cx + 8].try_into().unwrap());
                let cr_w = u64::from_ne_bytes(cr_row[cx..cx + 8].try_into().unwrap());
                let pcb_w = u64::from_ne_bytes(pcb_row[cx..cx + 8].try_into().unwrap());
                let pcr_w = u64::from_ne_bytes(pcr_row[cx..cx + 8].try_into().unwrap());
                let chroma_diff = (cb_w ^ pcb_w) | (cr_w ^ pcr_w);

                let y0_a = u64::from_ne_bytes(luma0[x..x + 8].try_into().unwrap());
                let y0_b = u64::from_ne_bytes(luma0[x + 8..x + 16].try_into().unwrap());
                let py0_a = u64::from_ne_bytes(pluma0[x..x + 8].try_into().unwrap());
                let py0_b = u64::from_ne_bytes(pluma0[x + 8..x + 16].try_into().unwrap());
                let y0_diff = (y0_a ^ py0_a) | (y0_b ^ py0_b);

                let y1_a = u64::from_ne_bytes(luma1[x..x + 8].try_into().unwrap());
                let y1_b = u64::from_ne_bytes(luma1[x + 8..x + 16].try_into().unwrap());
                let py1_a = u64::from_ne_bytes(pluma1[x..x + 8].try_into().unwrap());
                let py1_b = u64::from_ne_bytes(pluma1[x + 8..x + 16].try_into().unwrap());
                let y1_diff = (y1_a ^ py1_a) | (y1_b ^ py1_b);

                if (chroma_diff | y0_diff | y1_diff) == 0 {
                    or0[x..x + 16].copy_from_slice(&pr0[x..x + 16]);
                    og0[x..x + 16].copy_from_slice(&pg0[x..x + 16]);
                    ob0[x..x + 16].copy_from_slice(&pb0[x..x + 16]);
                    or1[x..x + 16].copy_from_slice(&pr1[x..x + 16]);
                    og1[x..x + 16].copy_from_slice(&pg1[x..x + 16]);
                    ob1[x..x + 16].copy_from_slice(&pb1[x..x + 16]);
                    continue;
                }

                // Neutral chroma (`Cb == 128 && Cr == 128` across all 8 pairs): chroma offsets
                // are identically `[0, 0, 0]` for every weighted matrix/range, so `R = G = B = Y`.
                if ((cb_w ^ NEUTRAL_CHROMA) | (cr_w ^ NEUTRAL_CHROMA)) == 0 {
                    if (chroma_diff | y0_diff) == 0 {
                        or0[x..x + 16].copy_from_slice(&pr0[x..x + 16]);
                        og0[x..x + 16].copy_from_slice(&pg0[x..x + 16]);
                        ob0[x..x + 16].copy_from_slice(&pb0[x..x + 16]);
                    } else {
                        let y16: [u8; 16] = luma0[x..x + 16].try_into().unwrap();
                        or0[x..x + 16].copy_from_slice(&y16);
                        og0[x..x + 16].copy_from_slice(&y16);
                        ob0[x..x + 16].copy_from_slice(&y16);
                        let (c, lc, s, m, t) = masks_row16_soa::<HAS_SC>(
                            y16,
                            y16,
                            y16,
                            pr0[x..x + 16].try_into().unwrap(),
                            pg0[x..x + 16].try_into().unwrap(),
                            pb0[x..x + 16].try_into().unwrap(),
                            low,
                        );
                        ch0 |= c << sh;
                        lch0 |= lc << sh;
                        si0 |= s << sh;
                        mu0 |= m << sh;
                        tw0 |= t << sh;
                    }
                    if (chroma_diff | y1_diff) == 0 {
                        or1[x..x + 16].copy_from_slice(&pr1[x..x + 16]);
                        og1[x..x + 16].copy_from_slice(&pg1[x..x + 16]);
                        ob1[x..x + 16].copy_from_slice(&pb1[x..x + 16]);
                    } else {
                        let y16: [u8; 16] = luma1[x..x + 16].try_into().unwrap();
                        or1[x..x + 16].copy_from_slice(&y16);
                        og1[x..x + 16].copy_from_slice(&y16);
                        ob1[x..x + 16].copy_from_slice(&y16);
                        let (c, lc, s, m, t) = masks_row16_soa::<HAS_SC>(
                            y16,
                            y16,
                            y16,
                            pr1[x..x + 16].try_into().unwrap(),
                            pg1[x..x + 16].try_into().unwrap(),
                            pb1[x..x + 16].try_into().unwrap(),
                            low,
                        );
                        ch1 |= c << sh;
                        lch1 |= lc << sh;
                        si1 |= s << sh;
                        mu1 |= m << sh;
                        tw1 |= t << sh;
                    }
                    continue;
                }

                let mut dr16 = [0_i16; 16];
                let mut dg16 = [0_i16; 16];
                let mut db16 = [0_i16; 16];
                for p in 0..8 {
                    let [dr, dg, db] = table.chroma_offsets_u8(cb_row[cx + p], cr_row[cx + p]);
                    dr16[2 * p] = dr;
                    dr16[2 * p + 1] = dr;
                    dg16[2 * p] = dg;
                    dg16[2 * p + 1] = dg;
                    db16[2 * p] = db;
                    db16[2 * p + 1] = db;
                }

                if (chroma_diff | y0_diff) == 0 {
                    or0[x..x + 16].copy_from_slice(&pr0[x..x + 16]);
                    og0[x..x + 16].copy_from_slice(&pg0[x..x + 16]);
                    ob0[x..x + 16].copy_from_slice(&pb0[x..x + 16]);
                } else {
                    let (c, lc, s, m, t) = convert_row16_soa::<HAS_SC>(
                        luma0[x..x + 16].try_into().unwrap(),
                        &dr16,
                        &dg16,
                        &db16,
                        pr0[x..x + 16].try_into().unwrap(),
                        pg0[x..x + 16].try_into().unwrap(),
                        pb0[x..x + 16].try_into().unwrap(),
                        (&mut or0[x..x + 16]).try_into().unwrap(),
                        (&mut og0[x..x + 16]).try_into().unwrap(),
                        (&mut ob0[x..x + 16]).try_into().unwrap(),
                        low,
                    );
                    ch0 |= c << sh;
                    lch0 |= lc << sh;
                    si0 |= s << sh;
                    mu0 |= m << sh;
                    tw0 |= t << sh;
                }

                if (chroma_diff | y1_diff) == 0 {
                    or1[x..x + 16].copy_from_slice(&pr1[x..x + 16]);
                    og1[x..x + 16].copy_from_slice(&pg1[x..x + 16]);
                    ob1[x..x + 16].copy_from_slice(&pb1[x..x + 16]);
                } else {
                    let (c, lc, s, m, t) = convert_row16_soa::<HAS_SC>(
                        luma1[x..x + 16].try_into().unwrap(),
                        &dr16,
                        &dg16,
                        &db16,
                        pr1[x..x + 16].try_into().unwrap(),
                        pg1[x..x + 16].try_into().unwrap(),
                        pb1[x..x + 16].try_into().unwrap(),
                        (&mut or1[x..x + 16]).try_into().unwrap(),
                        (&mut og1[x..x + 16]).try_into().unwrap(),
                        (&mut ob1[x..x + 16]).try_into().unwrap(),
                        low,
                    );
                    ch1 |= c << sh;
                    lch1 |= lc << sh;
                    si1 |= s << sh;
                    mu1 |= m << sh;
                    tw1 |= t << sh;
                }
            }

            let b0 = blk_row0 + w;
            changed_masks[b0] = ch0;
            light_changed_masks[b0] = lch0;
            sc_single_masks[b0] = si0;
            sc_multi_masks[b0] = mu0;
            sc_toward_masks[b0] = tw0;
            any_diff |= ch0;
            any_light_diff |= lch0;

            let b1 = blk_row1 + w;
            changed_masks[b1] = ch1;
            light_changed_masks[b1] = lch1;
            sc_single_masks[b1] = si1;
            sc_multi_masks[b1] = mu1;
            sc_toward_masks[b1] = tw1;
            any_diff |= ch1;
            any_light_diff |= lch1;
        }
    }

    (any_diff, any_light_diff)
}

/// Fused 8-bit `Y'CbCr` 4:2:0 temporal pre-diff + baseline-SSE2 `PACKUSWB` `SoA` RGB conversion +
/// 5-mask change/single-channel classification over a horizontal band (typically a 2-row tile).
///
/// Writes directly into contiguous per-channel planes `(now_r, now_g, now_b)` without any 3-byte
/// `AoS` scatter/gather, letting both `Y'CbCr`→RGB conversion and 5-mask generation auto-vectorize
/// to 16-wide baseline SSE2.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "fused 4:2:0 temporal pre-diff, SoA RGB conversion, and 5-mask classification kernel, in two forms"
)]
pub(crate) fn rgb_soa_and_masks_band_8_ycbcr_diff(
    frame: &Frame,
    prev_frame: &Frame,
    first_row: usize,
    prev_r: &[u8],
    prev_g: &[u8],
    prev_b: &[u8],
    now_r: &mut [u8],
    now_g: &mut [u8],
    now_b: &mut [u8],
    sc_clamp_low: Option<u8>,
    changed_masks: &mut [u64],
    light_changed_masks: &mut [u64],
    sc_single_masks: &mut [u64],
    sc_multi_masks: &mut [u64],
    sc_toward_masks: &mut [u64],
) -> Option<(u64, u64)> {
    let width = frame.width();
    let height = frame.height();
    let rows = now_r.len() / width;
    if !width.is_multiple_of(64)
        || !first_row.is_multiple_of(2)
        || !rows.is_multiple_of(2)
        || now_r.len() != now_g.len()
        || now_r.len() != now_b.len()
        || prev_r.len() != now_r.len()
        || prev_g.len() != now_r.len()
        || prev_b.len() != now_r.len()
        || prev_frame.format() != frame.format()
    {
        return None;
    }
    let format = frame.format();
    if format.bit_depth.bits() != 8 {
        return None;
    }
    let table = table8(format.colour.matrix, format.colour.range)?;
    let (
        Pixels::PlanarYCbCr8 {
            subsampling,
            y,
            cb,
            cr,
        },
        Pixels::PlanarYCbCr8 {
            subsampling: prev_sub,
            y: py,
            cb: pcb,
            cr: pcr,
        },
    ) = (frame.pixels(), prev_frame.pixels())
    else {
        return None;
    };
    if *subsampling != *prev_sub
        || subsampling.horizontal_shift() != 1
        || subsampling.vertical_shift() != 1
    {
        return None;
    }
    let (chroma_width, _) = subsampling.chroma_size(width, height);
    #[cfg(target_arch = "x86_64")]
    if let Some(avx2) = crate::simd::avx2() {
        let digits = avx2::Digits::new(&table.coefficients);
        let band = avx2::Band {
            width,
            rows,
            first_row,
            chroma_width,
            now: [y, cb, cr],
            before: [py, pcb, pcr],
            colours_before: [prev_r, prev_g, prev_b],
        };
        let colours = [now_r, now_g, now_b];
        let masks = [
            changed_masks,
            light_changed_masks,
            sc_single_masks,
            sc_multi_masks,
            sc_toward_masks,
        ];
        return Some(match sc_clamp_low {
            Some(low) => avx2::band::<true>(avx2, &digits, &band, low, colours, masks),
            None => avx2::band::<false>(avx2, &digits, &band, 0, colours, masks),
        });
    }
    Some(if let Some(low) = sc_clamp_low {
        rgb_soa_and_masks_band_8_ycbcr_diff_inner::<true>(
            table,
            width,
            rows,
            first_row,
            chroma_width,
            y,
            cb,
            cr,
            py,
            pcb,
            pcr,
            prev_r,
            prev_g,
            prev_b,
            now_r,
            now_g,
            now_b,
            low,
            changed_masks,
            light_changed_masks,
            sc_single_masks,
            sc_multi_masks,
            sc_toward_masks,
        )
    } else {
        rgb_soa_and_masks_band_8_ycbcr_diff_inner::<false>(
            table,
            width,
            rows,
            first_row,
            chroma_width,
            y,
            cb,
            cr,
            py,
            pcb,
            pcr,
            prev_r,
            prev_g,
            prev_b,
            now_r,
            now_g,
            now_b,
            0,
            changed_masks,
            light_changed_masks,
            sc_single_masks,
            sc_multi_masks,
            sc_toward_masks,
        )
    })
}

/// Fused 8-bit Y'CbCr 4:2:0 temporal pre-diff + baseline-SSE2 `PACKUSWB` RGB conversion +
/// 5-mask change/single-channel classification over a horizontal band (typically a 2-row tile).
///
/// Compares each `16×2` `Y'CbCr420` macro-block against `prev_frame` in 6 `u64` XOR-ORs (~5 cycles
/// for 32 pixels). Unchanged blocks copy `prev_code -> now_code` directly and emit zero masks
/// without running Y'CbCr→RGB math or `build_changed_and_sc_masks_8`.
///
/// Returns `Some((any_diff, any_light_diff))` when the fast 8-bit 4:2:0 path applies, or `None`
/// when the caller should fall back to `rgb_band_into_8` + `build_changed_and_sc_masks_8`.
#[cfg(test)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    reason = "fused 4:2:0 temporal pre-diff, RGB conversion, and 5-mask classification kernel"
)]
pub(crate) fn rgb_and_masks_band_8_ycbcr_diff(
    frame: &Frame,
    prev_frame: &Frame,
    first_row: usize,
    prev_code: &[[u8; 3]],
    now_code: &mut [[u8; 3]],
    sc_clamp_low: Option<u8>,
    changed_masks: &mut [u64],
    light_changed_masks: &mut [u64],
    sc_single_masks: &mut [u64],
    sc_multi_masks: &mut [u64],
    sc_toward_masks: &mut [u64],
) -> Option<(u64, u64)> {
    #[inline]
    #[expect(
        clippy::needless_bitwise_bool,
        clippy::too_many_arguments,
        clippy::similar_names,
        reason = "branchless 16-pixel SSE2-friendly YCbCr->RGB + 5-mask kernel"
    )]
    fn convert_row16(
        luma: &[u8; 16],
        dr16: &[i16; 16],
        dg16: &[i16; 16],
        db16: &[i16; 16],
        prev16: &[[u8; 3]; 16],
        out16: &mut [[u8; 3]; 16],
        low: u8,
        has_sc: bool,
    ) -> (u64, u64, u64, u64, u64) {
        let mut r = [0_u8; 16];
        let mut g = [0_u8; 16];
        let mut b = [0_u8; 16];
        #[expect(clippy::cast_sign_loss, reason = "clamped to 0..=255")]
        for i in 0..16 {
            let v = i16::from(luma[i]);
            r[i] = (v + dr16[i]).clamp(0, 255) as u8;
            g[i] = (v + dg16[i]).clamp(0, 255) as u8;
            b[i] = (v + db16[i]).clamp(0, 255) as u8;
        }
        let mut ch_f = [0_u8; 16];
        if has_sc {
            let mut si_f = [0_u8; 16];
            let mut mu_f = [0_u8; 16];
            let mut tw_f = [0_u8; 16];
            for i in 0..16 {
                let pr = prev16[i][0];
                let pg = prev16[i][1];
                let pb = prev16[i][2];
                let nr = r[i];
                let ng = g[i];
                let nb = b[i];
                out16[i] = [nr, ng, nb];
                ch_f[i] = u8::from((pr != nr) | (pg != ng) | (pb != nb));
                let c0 = u8::from(pr.max(low) != nr.max(low));
                let c1 = u8::from(pg.max(low) != ng.max(low));
                let c2 = u8::from(pb.max(low) != nb.max(low));
                let sum = c0 + c1 + c2;
                si_f[i] = u8::from(sum == 1);
                mu_f[i] = u8::from(sum > 1);
                tw_f[i] =
                    (c0 & u8::from(nr > pr)) | (c1 & u8::from(pg > ng)) | (c2 & u8::from(pb > nb));
            }
            let ch = pack_8_flags(ch_f[0..8].try_into().unwrap())
                | (pack_8_flags(ch_f[8..16].try_into().unwrap()) << 8);
            let si = pack_8_flags(si_f[0..8].try_into().unwrap())
                | (pack_8_flags(si_f[8..16].try_into().unwrap()) << 8);
            let mu = pack_8_flags(mu_f[0..8].try_into().unwrap())
                | (pack_8_flags(mu_f[8..16].try_into().unwrap()) << 8);
            let tw = pack_8_flags(tw_f[0..8].try_into().unwrap())
                | (pack_8_flags(tw_f[8..16].try_into().unwrap()) << 8);
            (ch, si | mu, si, mu, tw)
        } else {
            for i in 0..16 {
                let pr = prev16[i][0];
                let pg = prev16[i][1];
                let pb = prev16[i][2];
                let nr = r[i];
                let ng = g[i];
                let nb = b[i];
                out16[i] = [nr, ng, nb];
                ch_f[i] = u8::from((pr != nr) | (pg != ng) | (pb != nb));
            }
            let ch = pack_8_flags(ch_f[0..8].try_into().unwrap())
                | (pack_8_flags(ch_f[8..16].try_into().unwrap()) << 8);
            (ch, ch, 0, 0, 0)
        }
    }

    let width = frame.width();
    let height = frame.height();
    let rows = now_code.len() / width;
    if !width.is_multiple_of(64)
        || !first_row.is_multiple_of(2)
        || !rows.is_multiple_of(2)
        || prev_code.len() != now_code.len()
        || prev_frame.format() != frame.format()
    {
        return None;
    }
    let format = frame.format();
    if format.bit_depth.bits() != 8 {
        return None;
    }
    let table = table8(format.colour.matrix, format.colour.range)?;
    let (
        Pixels::PlanarYCbCr8 {
            subsampling,
            y,
            cb,
            cr,
        },
        Pixels::PlanarYCbCr8 {
            subsampling: prev_sub,
            y: py,
            cb: pcb,
            cr: pcr,
        },
    ) = (frame.pixels(), prev_frame.pixels())
    else {
        return None;
    };
    if *subsampling != *prev_sub
        || subsampling.horizontal_shift() != 1
        || subsampling.vertical_shift() != 1
    {
        return None;
    }
    let (chroma_width, _) = subsampling.chroma_size(width, height);
    let wpr = width / 64;
    let low = sc_clamp_low.unwrap_or(0);
    let has_sc = sc_clamp_low.is_some();
    let mut any_diff = 0_u64;
    let mut any_light_diff = 0_u64;

    for pair_idx in 0..(rows / 2) {
        let local_r0 = pair_idx * 2;
        let row = first_row + local_r0;
        let chroma_start = (row >> 1) * chroma_width;
        let cb_row = &cb[chroma_start..][..chroma_width];
        let cr_row = &cr[chroma_start..][..chroma_width];
        let pcb_row = &pcb[chroma_start..][..chroma_width];
        let pcr_row = &pcr[chroma_start..][..chroma_width];
        let luma0 = &y[row * width..][..width];
        let luma1 = &y[(row + 1) * width..][..width];
        let pluma0 = &py[row * width..][..width];
        let pluma1 = &py[(row + 1) * width..][..width];
        let px0 = local_r0 * width;
        let (prev0, prev1) = prev_code[px0..px0 + 2 * width].split_at(width);
        let (out0, out1) = now_code[px0..px0 + 2 * width].split_at_mut(width);
        let blk_row0 = local_r0 * wpr;
        let blk_row1 = (local_r0 + 1) * wpr;

        for w in 0..wpr {
            let mut ch0 = 0_u64;
            let mut lch0 = 0_u64;
            let mut si0 = 0_u64;
            let mut mu0 = 0_u64;
            let mut tw0 = 0_u64;
            let mut ch1 = 0_u64;
            let mut lch1 = 0_u64;
            let mut si1 = 0_u64;
            let mut mu1 = 0_u64;
            let mut tw1 = 0_u64;

            for q in 0..4 {
                let x = w * 64 + q * 16;
                let cx = x >> 1;
                let sh = q * 16;
                let cb_w = u64::from_ne_bytes(cb_row[cx..cx + 8].try_into().unwrap());
                let cr_w = u64::from_ne_bytes(cr_row[cx..cx + 8].try_into().unwrap());
                let pcb_w = u64::from_ne_bytes(pcb_row[cx..cx + 8].try_into().unwrap());
                let pcr_w = u64::from_ne_bytes(pcr_row[cx..cx + 8].try_into().unwrap());
                let chroma_diff = (cb_w ^ pcb_w) | (cr_w ^ pcr_w);

                let y0_a = u64::from_ne_bytes(luma0[x..x + 8].try_into().unwrap());
                let y0_b = u64::from_ne_bytes(luma0[x + 8..x + 16].try_into().unwrap());
                let py0_a = u64::from_ne_bytes(pluma0[x..x + 8].try_into().unwrap());
                let py0_b = u64::from_ne_bytes(pluma0[x + 8..x + 16].try_into().unwrap());
                let y0_diff = (y0_a ^ py0_a) | (y0_b ^ py0_b);

                let y1_a = u64::from_ne_bytes(luma1[x..x + 8].try_into().unwrap());
                let y1_b = u64::from_ne_bytes(luma1[x + 8..x + 16].try_into().unwrap());
                let py1_a = u64::from_ne_bytes(pluma1[x..x + 8].try_into().unwrap());
                let py1_b = u64::from_ne_bytes(pluma1[x + 8..x + 16].try_into().unwrap());
                let y1_diff = (y1_a ^ py1_a) | (y1_b ^ py1_b);

                if (chroma_diff | y0_diff | y1_diff) == 0 {
                    out0[x..x + 16].copy_from_slice(&prev0[x..x + 16]);
                    out1[x..x + 16].copy_from_slice(&prev1[x..x + 16]);
                    continue;
                }

                let mut dr16 = [0_i16; 16];
                let mut dg16 = [0_i16; 16];
                let mut db16 = [0_i16; 16];
                for p in 0..8 {
                    let [dr, dg, db] = table.chroma_offsets_u8(cb_row[cx + p], cr_row[cx + p]);
                    dr16[2 * p] = dr;
                    dr16[2 * p + 1] = dr;
                    dg16[2 * p] = dg;
                    dg16[2 * p + 1] = dg;
                    db16[2 * p] = db;
                    db16[2 * p + 1] = db;
                }

                if (chroma_diff | y0_diff) == 0 {
                    out0[x..x + 16].copy_from_slice(&prev0[x..x + 16]);
                } else {
                    let (c, lc, s, m, t) = convert_row16(
                        luma0[x..x + 16].try_into().unwrap(),
                        &dr16,
                        &dg16,
                        &db16,
                        prev0[x..x + 16].try_into().unwrap(),
                        (&mut out0[x..x + 16]).try_into().unwrap(),
                        low,
                        has_sc,
                    );
                    ch0 |= c << sh;
                    lch0 |= lc << sh;
                    si0 |= s << sh;
                    mu0 |= m << sh;
                    tw0 |= t << sh;
                }

                if (chroma_diff | y1_diff) == 0 {
                    out1[x..x + 16].copy_from_slice(&prev1[x..x + 16]);
                } else {
                    let (c, lc, s, m, t) = convert_row16(
                        luma1[x..x + 16].try_into().unwrap(),
                        &dr16,
                        &dg16,
                        &db16,
                        prev1[x..x + 16].try_into().unwrap(),
                        (&mut out1[x..x + 16]).try_into().unwrap(),
                        low,
                        has_sc,
                    );
                    ch1 |= c << sh;
                    lch1 |= lc << sh;
                    si1 |= s << sh;
                    mu1 |= m << sh;
                    tw1 |= t << sh;
                }
            }

            let b0 = blk_row0 + w;
            changed_masks[b0] = ch0;
            light_changed_masks[b0] = lch0;
            sc_single_masks[b0] = si0;
            sc_multi_masks[b0] = mu0;
            sc_toward_masks[b0] = tw0;
            any_diff |= ch0;
            any_light_diff |= lch0;

            let b1 = blk_row1 + w;
            changed_masks[b1] = ch1;
            light_changed_masks[b1] = lch1;
            sc_single_masks[b1] = si1;
            sc_multi_masks[b1] = mu1;
            sc_toward_masks[b1] = tw1;
            any_diff |= ch1;
            any_light_diff |= lch1;
        }
    }

    Some((any_diff, any_light_diff))
}

/// The forward and inverse Q28 tables used by BT.2020 constant-luminance conversion.
/// Each contains 65,537 entries at input levels `index / 32768`, from zero through two.
/// Exposed for independent numerical and cross-platform verification.
#[must_use]
pub fn constant_luminance_tables() -> (&'static [u32], &'static [u32]) {
    let tables = constant_luminance::tables();
    (&tables.forward, &tables.inverse)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table8_matches_converter_for_all_8_bit_weighted_matrices() {
        let depth = BitDepth::new(8).expect("8-bit depth");
        for matrix in [
            Matrix::Fcc,
            Matrix::Bt601,
            Matrix::Bt709,
            Matrix::Bt2020NonConstant,
        ] {
            for range in [Range::Narrow, Range::Full] {
                let converter = Converter::new(matrix, range, depth);
                let table = table8(matrix, range).expect("8-bit weighted table");
                for cb in 0_u16..=255 {
                    for cr in 0_u16..=255 {
                        let offsets = table.chroma_offsets(cb, cr);
                        for y in [0_u16, 16, 128, 235, 255] {
                            let expected = converter.convert([y, cb, cr]);
                            let got = add_luma8(y, offsets).map(u16::from);
                            assert_eq!(got, expected, "{matrix:?} {range:?} ({y},{cb},{cr})");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn single_places_give_the_codes_of_their_rows_in_10_bits_and_in_rgb() {
        use crate::colour::{ColourDescription, Primaries, Transfer};
        use crate::frame::{FieldOrder, FrameFormat, TimeBase, Timestamp};

        let codes = |count: u16, step: u16| (0..count).map(|at| at * step % 1021).collect();
        let (width, height) = (7, 5);
        let videos = [
            (Matrix::Identity, Pixels::PackedRgb(codes(7 * 5 * 3, 37))),
            (
                Matrix::Bt2020NonConstant,
                Pixels::PlanarYCbCr {
                    subsampling: ChromaSubsampling::Cs420,
                    y: codes(7 * 5, 37),
                    cb: codes(4 * 3, 83),
                    cr: codes(4 * 3, 97),
                },
            ),
        ];
        for (matrix, pixels) in videos {
            let format = FrameFormat {
                width,
                height,
                bit_depth: BitDepth::new(10).expect("10 bits"),
                colour: ColourDescription {
                    primaries: Primaries::Bt2020,
                    transfer: Transfer::Pq,
                    matrix,
                    range: Range::Full,
                },
                field_order: FieldOrder::Progressive,
            };
            let timestamp = Timestamp {
                pts: 0,
                time_base: TimeBase::new(1, 25).expect("a time base"),
            };
            let frame = Frame::new(format, timestamp, pixels).expect("a frame");
            let mut row = vec![[0_u16; 3]; 7];
            rgb_row_into(&frame, 3, &mut row);
            let places = [(6, 3), (0, 3), (3, 3)];
            assert_eq!(rgb_pixels(&frame, &places), [row[6], row[0], row[3]]);
        }
    }

    #[test]
    fn planar_ycbcr8_matches_u16_across_subsampling_and_odd_dimensions() {
        use crate::colour::{ColourDescription, Primaries, Transfer};
        use crate::frame::{
            ChromaSubsampling, FieldOrder, FrameFormat, PlanePool, TimeBase, Timestamp,
        };

        let depth = BitDepth::new(8).expect("8-bit");
        let pool = PlanePool::new();
        for subsampling in [
            ChromaSubsampling::Cs420,
            ChromaSubsampling::Cs422,
            ChromaSubsampling::Cs444,
        ] {
            for (width, height) in [(19_u32, 13_u32), (32, 16)] {
                let w = width as usize;
                let h = height as usize;
                let (cw, ch) = match subsampling {
                    ChromaSubsampling::Cs420 => (w.div_ceil(2), h.div_ceil(2)),
                    ChromaSubsampling::Cs422 => (w.div_ceil(2), h),
                    ChromaSubsampling::Cs444 => (w, h),
                    _ => unreachable!(),
                };
                for range in [Range::Narrow, Range::Full] {
                    let y8: Vec<u8> = (0..w * h)
                        .map(|i| u8::try_from((i * 19 + 16) % 240).unwrap())
                        .collect();
                    let cb8: Vec<u8> = (0..cw * ch)
                        .map(|i| u8::try_from((i * 31 + 24) % 240).unwrap())
                        .collect();
                    let cr8: Vec<u8> = (0..cw * ch)
                        .map(|i| u8::try_from((i * 47 + 40) % 240).unwrap())
                        .collect();
                    let y16: Vec<u16> = y8.iter().copied().map(u16::from).collect();
                    let blue_16: Vec<u16> = cb8.iter().copied().map(u16::from).collect();
                    let red_16: Vec<u16> = cr8.iter().copied().map(u16::from).collect();
                    let format = FrameFormat {
                        width,
                        height,
                        bit_depth: depth,
                        colour: ColourDescription {
                            primaries: Primaries::Bt709,
                            transfer: Transfer::SdrVideo,
                            matrix: Matrix::Bt709,
                            range,
                        },
                        field_order: FieldOrder::Progressive,
                    };
                    let ts = Timestamp {
                        pts: 0,
                        time_base: TimeBase::new(1, 25).expect("fps"),
                    };
                    let f16 = Frame::new(
                        format,
                        ts,
                        Pixels::PlanarYCbCr {
                            y: y16,
                            cb: blue_16,
                            cr: red_16,
                            subsampling,
                        },
                    )
                    .expect("u16 frame");
                    let f8 = Frame::new(
                        format,
                        ts,
                        Pixels::PlanarYCbCr8 {
                            y: y8,
                            cb: cb8,
                            cr: cr8,
                            subsampling,
                        },
                    )
                    .expect("u8 frame");

                    let mut out16 = vec![[0_u8; 3]; w * h];
                    let mut out8 = vec![[0_u8; 3]; w * h];
                    rgb_band_into_8(&f16, 0, &mut out16);
                    rgb_band_into_8(&f8, 0, &mut out8);
                    assert_eq!(out8, out16, "{subsampling:?} {width}x{height} {range:?}");
                    let every: Vec<(usize, usize)> =
                        (0..w * h).map(|index| (index % w, index / w)).collect();
                    let whole: Vec<[u16; 3]> = out8.iter().map(|rgb| rgb.map(u16::from)).collect();
                    assert_eq!(rgb_pixels(&f16, &every), whole);
                    assert_eq!(rgb_pixels(&f8, &every), whole);

                    // Recycle into the pool and verify reuse returns equal-capacity planes.
                    if let Pixels::PlanarYCbCr8 { y, .. } = f8.into_pixels() {
                        let y_cap = y.capacity();
                        pool.put_u8(y);
                        let ry = pool.take_u8(w * h);
                        assert!(ry.capacity() >= y_cap);
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "differential test covering 4:2:0/4:2:2/4:4:4 x BT.709/BT.601/BT.2020 x Narrow/Full"
    )]
    fn rgb_soa_matches_aos_across_subsamplings_matrices_and_ranges() {
        use crate::colour::{ColourDescription, Primaries, Transfer};
        use crate::frame::{ChromaSubsampling, FieldOrder, FrameFormat, TimeBase, Timestamp};

        let depth = BitDepth::new(8).expect("8-bit");
        let ts = Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).expect("fps"),
        };
        for subsampling in [
            ChromaSubsampling::Cs420,
            ChromaSubsampling::Cs422,
            ChromaSubsampling::Cs444,
        ] {
            for matrix in [Matrix::Bt709, Matrix::Bt601, Matrix::Bt2020NonConstant] {
                for range in [Range::Narrow, Range::Full] {
                    let (w, h) = (128_usize, 6_usize);
                    let (cw, ch) = match subsampling {
                        ChromaSubsampling::Cs420 => (w / 2, h / 2),
                        ChromaSubsampling::Cs422 => (w / 2, h),
                        ChromaSubsampling::Cs444 => (w, h),
                        _ => unreachable!(),
                    };
                    let format = FrameFormat {
                        width: u32::try_from(w).unwrap(),
                        height: u32::try_from(h).unwrap(),
                        bit_depth: depth,
                        colour: ColourDescription {
                            primaries: Primaries::Bt709,
                            transfer: Transfer::SdrVideo,
                            matrix,
                            range,
                        },
                        field_order: FieldOrder::Progressive,
                    };
                    let mut seed = 0x1234_5678_u32;
                    let mut next_u8 = || -> u8 {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        (seed >> 24) as u8
                    };
                    let py: Vec<u8> = (0..w * h).map(|_| next_u8()).collect();
                    let pcb: Vec<u8> = (0..cw * ch).map(|_| next_u8()).collect();
                    let pcr: Vec<u8> = (0..cw * ch).map(|_| next_u8()).collect();
                    let mut ny = py.clone();
                    let mut ncb = pcb.clone();
                    let mut ncr = pcr.clone();
                    // Keep first 16x2 block identical, mutate row 0 only in second 16x2,
                    // row 1 only in third, and chroma + both rows in the rest.
                    for slot in &mut ny[16..32] {
                        *slot = next_u8();
                    }
                    for x in 32..48 {
                        ny[w + x] = next_u8();
                    }
                    for x in 48..w {
                        ny[x] = next_u8();
                        ny[w + x] = next_u8();
                    }
                    for i in 0..ncb.len() {
                        if i % 3 == 1 {
                            ncb[i] = next_u8();
                            ncr[i] = next_u8();
                        }
                    }
                    let prev_frame = Frame::new(
                        format,
                        ts,
                        Pixels::PlanarYCbCr8 {
                            y: py,
                            cb: pcb,
                            cr: pcr,
                            subsampling,
                        },
                    )
                    .expect("prev");
                    let cur_frame = Frame::new(
                        format,
                        ts,
                        Pixels::PlanarYCbCr8 {
                            y: ny,
                            cb: ncb,
                            cr: ncr,
                            subsampling,
                        },
                    )
                    .expect("cur");

                    // 1. Verify rgb_band_into_8_soa vs rgb_band_into_8 across full band & sub-band.
                    let mut prev_aos = vec![[0_u8; 3]; w * h];
                    let mut prev_r = vec![0_u8; w * h];
                    let mut prev_g = vec![0_u8; w * h];
                    let mut prev_b = vec![0_u8; w * h];
                    rgb_band_into_8(&prev_frame, 0, &mut prev_aos);
                    rgb_band_into_8_soa(&prev_frame, 0, &mut prev_r, &mut prev_g, &mut prev_b);
                    for i in 0..w * h {
                        assert_eq!(
                            [prev_r[i], prev_g[i], prev_b[i]],
                            prev_aos[i],
                            "band_into_8_soa mismatch {subsampling:?} {matrix:?} {range:?} px={i}"
                        );
                    }

                    // 2. Verify rgb_soa_and_masks_band_8_ycbcr_diff vs rgb_and_masks_band_8_ycbcr_diff.
                    let blocks = (w * h) / 64;
                    for sc_low in [None, Some(0_u8), Some(16_u8)] {
                        let mut aos_out = vec![[0_u8; 3]; w * h];
                        let mut aos_ch = vec![0_u64; blocks];
                        let mut aos_lch = vec![0_u64; blocks];
                        let mut aos_si = vec![0_u64; blocks];
                        let mut aos_mu = vec![0_u64; blocks];
                        let mut aos_tw = vec![0_u64; blocks];
                        let expected = rgb_and_masks_band_8_ycbcr_diff(
                            &cur_frame,
                            &prev_frame,
                            0,
                            &prev_aos,
                            &mut aos_out,
                            sc_low,
                            &mut aos_ch,
                            &mut aos_lch,
                            &mut aos_si,
                            &mut aos_mu,
                            &mut aos_tw,
                        );

                        let mut soa_r = vec![0_u8; w * h];
                        let mut soa_g = vec![0_u8; w * h];
                        let mut soa_b = vec![0_u8; w * h];
                        let mut soa_ch = vec![0_u64; blocks];
                        let mut soa_lch = vec![0_u64; blocks];
                        let mut soa_si = vec![0_u64; blocks];
                        let mut soa_mu = vec![0_u64; blocks];
                        let mut soa_tw = vec![0_u64; blocks];
                        let got = rgb_soa_and_masks_band_8_ycbcr_diff(
                            &cur_frame,
                            &prev_frame,
                            0,
                            &prev_r,
                            &prev_g,
                            &prev_b,
                            &mut soa_r,
                            &mut soa_g,
                            &mut soa_b,
                            sc_low,
                            &mut soa_ch,
                            &mut soa_lch,
                            &mut soa_si,
                            &mut soa_mu,
                            &mut soa_tw,
                        );
                        assert_eq!(
                            got, expected,
                            "{subsampling:?} {matrix:?} {range:?} {sc_low:?}"
                        );
                        if got.is_some() {
                            for i in 0..w * h {
                                assert_eq!(
                                    [soa_r[i], soa_g[i], soa_b[i]],
                                    aos_out[i],
                                    "diff rgb mismatch {matrix:?} {range:?} {sc_low:?} px={i}"
                                );
                            }
                            assert_eq!(soa_ch, aos_ch);
                            assert_eq!(soa_lch, aos_lch);
                            assert_eq!(soa_si, aos_si);
                            assert_eq!(soa_mu, aos_mu);
                            assert_eq!(soa_tw, aos_tw);
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        clippy::similar_names,
        reason = "matrix x range x sc_low exhaustive neutral-chroma differential test"
    )]
    fn rgb_soa_and_masks_band_8_ycbcr_diff_neutral_chroma_bit_exact() {
        use crate::colour::{ColourDescription, Primaries, Transfer};
        use crate::frame::{ChromaSubsampling, FieldOrder, FrameFormat, TimeBase, Timestamp};

        let w = 128_usize;
        let h = 8_usize;
        let cw = w / 2;
        let ch = h / 2;
        let blocks = (w * h) / 64;
        for matrix in [
            Matrix::Bt709,
            Matrix::Bt601,
            Matrix::Fcc,
            Matrix::Bt2020NonConstant,
        ] {
            for range in [Range::Narrow, Range::Full] {
                let format = FrameFormat {
                    width: u32::try_from(w).unwrap(),
                    height: u32::try_from(h).unwrap(),
                    bit_depth: BitDepth::new(8).expect("8-bit"),
                    colour: ColourDescription {
                        matrix,
                        range,
                        primaries: Primaries::Bt709,
                        transfer: Transfer::SdrVideo,
                    },
                    field_order: FieldOrder::Progressive,
                };
                let mut py = vec![0_u8; w * h];
                let mut pcb = vec![128_u8; cw * ch];
                let mut pcr = vec![128_u8; cw * ch];
                let mut cy = vec![0_u8; w * h];
                let mut ccb = vec![128_u8; cw * ch];
                let mut ccr = vec![128_u8; cw * ch];
                for y in 0..h {
                    for x in 0..w {
                        py[y * w + x] = ((x * 5 + y * 29) & 0xFF) as u8;
                        // Row-pair 0: neutral->neutral (half unchanged, half luma-changed)
                        // Row-pair 1: color->neutral (chroma_diff != 0, cur is neutral 128/128)
                        // Row-pair 2: neutral->color
                        // Row-pair 3: neutral with only odd row changing
                        cy[y * w + x] = match y / 2 {
                            0 => {
                                if x < 32 {
                                    py[y * w + x]
                                } else {
                                    py[y * w + x].wrapping_add(17)
                                }
                            }
                            1 => py[y * w + x].wrapping_add(if x % 3 == 0 { 0 } else { 40 }),
                            2 => py[y * w + x].wrapping_sub(9),
                            _ => {
                                if y % 2 == 0 {
                                    py[y * w + x]
                                } else {
                                    py[y * w + x].wrapping_add(31)
                                }
                            }
                        };
                    }
                }
                for cy_i in 0..ch {
                    for cx_i in 0..cw {
                        let idx = cy_i * cw + cx_i;
                        match cy_i {
                            1 => {
                                pcb[idx] = 64;
                                pcr[idx] = 200;
                                ccb[idx] = 128;
                                ccr[idx] = 128;
                            }
                            2 => {
                                pcb[idx] = 128;
                                pcr[idx] = 128;
                                ccb[idx] = 210;
                                ccr[idx] = 70;
                            }
                            _ => {}
                        }
                    }
                }
                let tb = TimeBase::new(1, 30).unwrap();
                let prev_frame = Frame::new(
                    format,
                    Timestamp {
                        pts: 0,
                        time_base: tb,
                    },
                    Pixels::PlanarYCbCr8 {
                        subsampling: ChromaSubsampling::Cs420,
                        y: py,
                        cb: pcb,
                        cr: pcr,
                    },
                )
                .expect("prev");
                let cur_frame = Frame::new(
                    format,
                    Timestamp {
                        pts: 1,
                        time_base: tb,
                    },
                    Pixels::PlanarYCbCr8 {
                        subsampling: ChromaSubsampling::Cs420,
                        y: cy,
                        cb: ccb,
                        cr: ccr,
                    },
                )
                .expect("cur");
                let mut prev_aos = vec![[0_u8; 3]; w * h];
                let mut prev_r = vec![0_u8; w * h];
                let mut prev_g = vec![0_u8; w * h];
                let mut prev_b = vec![0_u8; w * h];
                rgb_band_into_8(&prev_frame, 0, &mut prev_aos);
                rgb_band_into_8_soa(&prev_frame, 0, &mut prev_r, &mut prev_g, &mut prev_b);

                for sc_low in [None, Some(0_u8), Some(16_u8), Some(180_u8)] {
                    let mut aos_out = vec![[0_u8; 3]; w * h];
                    let mut aos_ch = vec![0_u64; blocks];
                    let mut aos_lch = vec![0_u64; blocks];
                    let mut aos_si = vec![0_u64; blocks];
                    let mut aos_mu = vec![0_u64; blocks];
                    let mut aos_tw = vec![0_u64; blocks];
                    let expected = rgb_and_masks_band_8_ycbcr_diff(
                        &cur_frame,
                        &prev_frame,
                        0,
                        &prev_aos,
                        &mut aos_out,
                        sc_low,
                        &mut aos_ch,
                        &mut aos_lch,
                        &mut aos_si,
                        &mut aos_mu,
                        &mut aos_tw,
                    );

                    let mut soa_r = vec![0_u8; w * h];
                    let mut soa_g = vec![0_u8; w * h];
                    let mut soa_b = vec![0_u8; w * h];
                    let mut soa_ch = vec![0_u64; blocks];
                    let mut soa_lch = vec![0_u64; blocks];
                    let mut soa_si = vec![0_u64; blocks];
                    let mut soa_mu = vec![0_u64; blocks];
                    let mut soa_tw = vec![0_u64; blocks];
                    let got = rgb_soa_and_masks_band_8_ycbcr_diff(
                        &cur_frame,
                        &prev_frame,
                        0,
                        &prev_r,
                        &prev_g,
                        &prev_b,
                        &mut soa_r,
                        &mut soa_g,
                        &mut soa_b,
                        sc_low,
                        &mut soa_ch,
                        &mut soa_lch,
                        &mut soa_si,
                        &mut soa_mu,
                        &mut soa_tw,
                    );
                    assert_eq!(got, expected, "{matrix:?} {range:?} {sc_low:?}");
                    for i in 0..w * h {
                        assert_eq!([soa_r[i], soa_g[i], soa_b[i]], aos_out[i]);
                    }
                    assert_eq!(soa_ch, aos_ch);
                    assert_eq!(soa_lch, aos_lch);
                    assert_eq!(soa_si, aos_si);
                    assert_eq!(soa_mu, aos_mu);
                    assert_eq!(soa_tw, aos_tw);
                }
            }
        }
    }
}
