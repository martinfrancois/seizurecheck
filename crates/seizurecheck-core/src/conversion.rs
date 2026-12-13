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

/// Precomputed chroma offsets for 8-bit weighted Y'CbCr conversion, exact against
/// [`Converter::chroma_offsets`] for every 8-bit `(cb, cr)` pair.
struct Table8 {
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
#[expect(
    clippy::too_many_lines,
    reason = "handles PackedRgb, PlanarYCbCr, and PlanarYCbCr8 row conversions with specialized 8-bit fast paths"
)]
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
            let shift = subsampling.horizontal_shift();
            let (chroma_width, _) = subsampling.chroma_size(width, frame.height());
            let chroma_start = (row >> subsampling.vertical_shift()) * chroma_width;
            let luma = &y[row * width..][..width];
            let cb = &cb[chroma_start..][..chroma_width];
            let cr = &cr[chroma_start..][..chroma_width];
            if format.bit_depth.bits() == 8
                && let Some(table) = table8(format.colour.matrix, format.colour.range)
            {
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
                return;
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
                return;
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
        }
    }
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
#[inline(never)]
#[expect(
    clippy::too_many_lines,
    reason = "specialized 2x2 4:2:0 band converters for PlanarYCbCr8 and PlanarYCbCr share the same band entry point"
)]
pub(crate) fn rgb_band_into_8(frame: &Frame, first_row: usize, out: &mut [[u8; 3]]) {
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
}
