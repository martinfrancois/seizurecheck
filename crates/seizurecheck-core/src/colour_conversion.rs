//! Frames of one colour description written in another, so that parts of a video with different
//! colour tags reach the analysis in one. Why:
//! `docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md`.
//!
//! The light of each pixel stays the same, up to the rounding to a code value and the limits of the
//! new primaries. All arithmetic is in integers, on the light tables of [`crate::photometry`].

#![deny(clippy::float_arithmetic)]

use std::fmt;
use std::sync::Arc;

use crate::colour::{
    BT601_LUMA_WEIGHTS, BT709_LUMA_WEIGHTS, BT2020_LUMA_WEIGHTS, ColourDescription,
    FCC_LUMA_WEIGHTS, LUMA_WEIGHT_DENOMINATOR, LumaWeights, Matrix, NARROW_RANGE_CHROMA_SPAN_8_BIT,
    NARROW_RANGE_LUMA_SPAN_8_BIT, Range, Transfer,
};
use crate::conversion::rgb_row;
use crate::frame::{BitDepth, ChromaSubsampling, Frame, FrameFormat, Pixels};
use crate::photometry::{Photometer, PhotometricModel, xyz_of};

/// The fractional bits of a [`Light`] matrix.
const MATRIX_BITS: u32 = 24;

/// Why frames of one colour description are not written in another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColourConversionError {
    /// The transfer functions differ, or the primaries differ and the transfer function is not the one
    /// of SDR television.
    TransferFunction,
    /// One of the two stores R'G'B' and the other does not, or the new matrix is one that this module
    /// does not write.
    Matrix,
}

impl fmt::Display for ColourConversionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TransferFunction => "the transfer function",
            Self::Matrix => "the matrix",
        })
    }
}

impl std::error::Error for ColourConversionError {}

/// Turns frames of one colour description and bit depth into frames of another description.
#[derive(Clone, Debug)]
pub struct ColourConversion {
    from: ColourDescription,
    to: ColourDescription,
    bit_depth: BitDepth,
    /// `None` when both have the same primaries.
    light: Option<Light>,
    /// `None` when the frames store R'G'B'.
    chroma: Option<&'static LumaWeights>,
}

/// The way from light in one set of primaries to code values in another.
#[derive(Clone, Debug)]
struct Light {
    /// The light of each code value in the new range.
    table: Vec<u32>,
    /// The code value of black in the new range. The ones below it have no light either.
    black: u16,
    /// Linear R, G, B to linear R, G, B in the new primaries, in units of 2^-24.
    matrix: [[i64; 3]; 3],
}

impl ColourConversion {
    /// The conversion of frames with `from` and this bit depth to frames with `to`.
    ///
    /// # Errors
    ///
    /// A [`ColourConversionError`] when the two descriptions have different transfer functions, or
    /// a matrix this module does not write.
    pub fn new(
        from: ColourDescription,
        to: ColourDescription,
        bit_depth: BitDepth,
    ) -> Result<Self, ColourConversionError> {
        let other_primaries = from.primaries != to.primaries;
        if from.transfer != to.transfer || (other_primaries && to.transfer != Transfer::SdrVideo) {
            return Err(ColourConversionError::TransferFunction);
        }
        let chroma = match to.matrix {
            Matrix::Identity => None,
            Matrix::Fcc => Some(&FCC_LUMA_WEIGHTS),
            Matrix::Bt601 => Some(&BT601_LUMA_WEIGHTS),
            Matrix::Bt709 => Some(&BT709_LUMA_WEIGHTS),
            Matrix::Bt2020NonConstant => Some(&BT2020_LUMA_WEIGHTS),
            Matrix::Ycgco | Matrix::Bt2020Constant => return Err(ColourConversionError::Matrix),
        };
        if (from.matrix == Matrix::Identity) != chroma.is_none() {
            return Err(ColourConversionError::Matrix);
        }
        let light = other_primaries.then(|| Light {
            table: Photometer::new(PhotometricModel::Bt1886, bit_depth, to.range, to.primaries)
                .table()
                .to_vec(),
            black: to.range.black(bit_depth),
            matrix: between(xyz_of(from.primaries), xyz_of(to.primaries)),
        });
        Ok(Self {
            from,
            to,
            bit_depth,
            light,
            chroma,
        })
    }

    /// The colour description of the frames it takes.
    #[must_use]
    pub fn from(&self) -> ColourDescription {
        self.from
    }

    /// `frame` in the new colour description, with a chroma sample for every pixel.
    ///
    /// # Panics
    ///
    /// When `frame` has another colour description or bit depth than the conversion was built for.
    #[must_use]
    pub fn convert(&self, frame: &Frame) -> Frame {
        let format = frame.format();
        assert_eq!(
            (format.colour, format.bit_depth),
            (self.from, self.bit_depth),
            "a conversion takes frames of one colour description"
        );
        let mut planes = Planes::for_pixels(frame.width() * frame.height());
        let mut row = Vec::with_capacity(frame.width());
        // Neighbouring pixels often have one colour, and finding a code value takes a search.
        let mut last = None;
        for index in 0..frame.height() {
            rgb_row(frame, index, &mut row);
            for &rgb in &row {
                let samples = match last {
                    Some((before, samples)) if before == rgb => samples,
                    _ => self.samples(rgb),
                };
                last = Some((rgb, samples));
                planes.push(samples);
            }
        }
        let converted = Frame::new(
            FrameFormat {
                colour: self.to,
                ..*format
            },
            frame.timestamp(),
            planes.into_pixels(self.chroma.is_some(), self.bit_depth),
        )
        .expect("a converted sample for each one of a valid frame makes a valid frame");
        match frame.stripe_lines() {
            Some(lines) => converted
                .with_stripe_lines(Arc::clone(lines))
                .expect("the lines of a frame of the same size"),
            None => converted,
        }
    }

    /// The three stored samples of a pixel with the code values `rgb`.
    fn samples(&self, rgb: [u16; 3]) -> [u16; 3] {
        let rgb = rgb.map(|code| self.in_the_new_range(code));
        let rgb = self.light.as_ref().map_or(rgb, |light| light.convert(rgb));
        self.chroma
            .map_or(rgb, |weights| self.luma_and_chroma(weights, rgb))
    }

    /// The code value of the new range that is as far between black and white as `code` in the old
    /// one, rounded half up. A level beyond the code values of the new range becomes the nearest.
    fn in_the_new_range(&self, code: u16) -> u16 {
        if self.from.range == self.to.range {
            return code;
        }
        let levels = |range: Range| {
            let black = i64::from(range.black(self.bit_depth));
            (black, i64::from(range.white(self.bit_depth)) - black)
        };
        let ((from, from_span), (to, to_span)) = (levels(self.from.range), levels(self.to.range));
        let scaled = (2 * (i64::from(code) - from) * to_span + from_span).div_euclid(2 * from_span);
        self.limited(to + scaled)
    }

    /// Y'CbCr of R'G'B' by the definition that the luma `weights` belong to, each rounded half up.
    fn luma_and_chroma(&self, weights: &LumaWeights, [red, green, blue]: [u16; 3]) -> [u16; 3] {
        let whole = i64::from(LUMA_WEIGHT_DENOMINATOR);
        let (of_red, of_blue) = (i64::from(weights.red), i64::from(weights.blue));
        let [red, green, blue] = [red, green, blue].map(i64::from);
        // In ten-thousandths of a code value.
        let luma = of_red * red + (whole - of_red - of_blue) * green + of_blue * blue;
        let (numerator, denominator) = match self.to.range {
            Range::Narrow => (
                i64::from(NARROW_RANGE_CHROMA_SPAN_8_BIT),
                i64::from(NARROW_RANGE_LUMA_SPAN_8_BIT),
            ),
            Range::Full => (1, 1),
        };
        let zero = 1_i64 << (self.bit_depth.bits() - 1);
        let chroma = |component: i64, weight: i64| {
            let divisor = 2 * (whole - weight) * denominator;
            let difference = (whole * component - luma) * numerator;
            self.limited(zero + (2 * difference + divisor).div_euclid(2 * divisor))
        };
        [
            self.limited((2 * luma + whole).div_euclid(2 * whole)),
            chroma(blue, of_blue),
            chroma(red, of_red),
        ]
    }

    fn limited(&self, code: i64) -> u16 {
        let highest = self.bit_depth.max_code();
        u16::try_from(code.clamp(0, i64::from(highest))).unwrap_or(highest)
    }
}

impl Light {
    /// The code values in the new primaries of a pixel with the code values `rgb` in the old ones. A
    /// component that the new primaries cannot show is limited to the darkest or the lightest code.
    fn convert(&self, rgb: [u16; 3]) -> [u16; 3] {
        let light = rgb.map(|code| i64::from(self.table[usize::from(code)]));
        self.matrix.map(|row| {
            // The light of a component is below 2^30 and an entry below 2^26, so the sum of three
            // products is below 2^58.
            let sum = row[0] * light[0] + row[1] * light[1] + row[2] * light[2];
            self.nearest((sum + (1 << (MATRIX_BITS - 1))) >> MATRIX_BITS)
        })
    }

    /// The code value whose light is nearest to `light`, the lower one of two that are, and black where
    /// there is none.
    fn nearest(&self, light: i64) -> u16 {
        let light = u32::try_from(light.max(0)).unwrap_or(u32::MAX);
        let above = self.table.partition_point(|&entry| entry < light);
        let code = match (above.checked_sub(1), self.table.get(above)) {
            (None, _) => return self.black,
            (Some(below), None) => below,
            (Some(below), Some(&entry)) if light - self.table[below] <= entry - light => below,
            (Some(_), Some(_)) => above,
        };
        u16::try_from(code).expect("a table has at most 65,536 entries")
    }
}

/// The matrix from linear light in primaries with the matrix `from` to CIE X, Y, Z to linear light in
/// those with the matrix `to`, in units of 2^-24, each entry rounded half up.
fn between(from: [[u64; 3]; 3], to: [[u64; 3]; 3]) -> [[i64; 3]; 3] {
    let [from, to] = [from, to].map(|matrix| matrix.map(|row| row.map(i128::from)));
    // The inverse is the adjugate over the determinant.
    let cofactor = |row: usize, column: usize| {
        let [r1, r2] = [(row + 1) % 3, (row + 2) % 3];
        let [c1, c2] = [(column + 1) % 3, (column + 2) % 3];
        to[r1][c1] * to[r2][c2] - to[r1][c2] * to[r2][c1]
    };
    let determinant: i128 = (0..3)
        .map(|column| to[0][column] * cofactor(0, column))
        .sum();
    std::array::from_fn(|row| {
        std::array::from_fn(|column| {
            let sum: i128 = (0..3).map(|at| cofactor(at, row) * from[at][column]).sum();
            let entry = (2 * (sum << MATRIX_BITS) + determinant).div_euclid(2 * determinant);
            i64::try_from(entry).expect("light of one set of primaries is at most twice another's")
        })
    })
}

/// The samples of a converted frame.
struct Planes {
    /// The first, second and third sample of every pixel.
    samples: [Vec<u16>; 3],
}

impl Planes {
    fn for_pixels(count: usize) -> Self {
        Self {
            samples: std::array::from_fn(|_| Vec::with_capacity(count)),
        }
    }

    fn push(&mut self, samples: [u16; 3]) {
        for (plane, sample) in self.samples.iter_mut().zip(samples) {
            plane.push(sample);
        }
    }

    fn into_pixels(self, planar: bool, bit_depth: BitDepth) -> Pixels {
        let [first, second, third] = self.samples;
        if !planar {
            return Pixels::PackedRgb(
                first
                    .into_iter()
                    .zip(second)
                    .zip(third)
                    .flat_map(|((red, green), blue)| [red, green, blue])
                    .collect(),
            );
        }
        let subsampling = ChromaSubsampling::Cs444;
        if bit_depth.bits() > BitDepth::MIN {
            return Pixels::PlanarYCbCr {
                subsampling,
                y: first,
                cb: second,
                cr: third,
            };
        }
        let bytes = |plane: Vec<u16>| {
            plane
                .into_iter()
                .map(|sample| u8::try_from(sample).expect("an 8-bit sample fits a byte"))
                .collect()
        };
        Pixels::PlanarYCbCr8 {
            subsampling,
            y: bytes(first),
            cb: bytes(second),
            cr: bytes(third),
        }
    }
}
