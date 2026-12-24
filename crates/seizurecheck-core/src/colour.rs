//! The colour description of a frame: how its stored values relate to light.
//!
//! A decoder reads these four properties from a file's colour tags. Photometry
//! needs all of them: the matrix and the range to get R'G'B' code values, the
//! transfer function to pick the photometric model, and the primaries for the
//! luminance weights and the chromaticity.

use core::fmt;
use core::num::NonZeroU32;

use crate::frame::BitDepth;

/// How a frame's stored colour values relate to light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColourDescription {
    /// The red, green and blue the content is mastered in.
    pub primaries: Primaries,
    /// The curve between signal level and light.
    pub transfer: Transfer,
    /// How R'G'B' is stored.
    pub matrix: Matrix,
    /// Which code values stand for black and white.
    pub range: Range,
}

impl fmt::Display for ColourDescription {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            primaries,
            transfer,
            matrix,
            range,
        } = self;
        write!(
            formatter,
            "{primaries}, the transfer function {transfer}, {matrix} and {range}"
        )
    }
}

/// The chromaticities of red, green and blue and their reference white.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primaries {
    /// ITU-R BT.709, which sRGB shares.
    Bt709,
    /// ITU-R BT.601 for 525-line systems (SMPTE 170M).
    Bt601Line525,
    /// ITU-R BT.601 for 625-line systems (BT.470 System B, G).
    Bt601Line625,
    /// ITU-R BT.2020, which BT.2100 shares.
    Bt2020,
    /// The P3 primaries of SMPTE EG 432-1 with the D65 white.
    P3D65,
    /// P3 with cinema white at x = 0.314, y = 0.351, H.273 code 11.
    /// This specifies neither a transfer function nor a display luminance.
    P3Cinema,
}

impl fmt::Display for Primaries {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Bt709 => "the BT.709 primaries",
            Self::Bt601Line525 => "the BT.601 primaries of 525 lines",
            Self::Bt601Line625 => "the BT.601 primaries of 625 lines",
            Self::Bt2020 => "the BT.2020 primaries",
            Self::P3D65 => "the P3 primaries with a D65 white",
            Self::P3Cinema => "the P3 primaries with the cinema white",
        })
    }
}

/// The transfer function of the content, grouped by the display it is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transfer {
    /// IEC 61966-2-1 sRGB: computer graphics, screen recordings, and R'G'B'
    /// files and animated images without a colour tag.
    Srgb,
    /// SDR television: BT.709, BT.601 and BT.2020 at standard dynamic range.
    /// All three are made for the same reference display, and the display is
    /// what photometry models.
    SdrVideo,
    /// A display with a gamma of 2.2, ITU-T H.273 transfer code 4. FFmpeg also
    /// gives this code to a PNG whose `gAMA` chunk states 1 / 2.2. Why it is
    /// not part of [`Transfer::SdrVideo`]:
    /// `docs/adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md`.
    Gamma22,
    /// A display with a gamma of 2.8, ITU-T H.273 transfer code 5. A television shows it
    /// through the BT.1886 display like [`Transfer::SdrVideo`], and a player that follows the
    /// tag through a 2.8 power. Why it has a variant of its own:
    /// `docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md`.
    Gamma28,
    /// The gamma a PNG states in its `gAMA` chunk: a display that raises each sample to the
    /// power 1 / gamma. A PNG states it with such a chunk and no profile, `sRGB` chunk or `cICP`
    /// chunk with a transfer function before its picture data, also where FFmpeg gives the
    /// frames transfer code 4 or 5 for the value. Viewers that pass over the chunk show the
    /// samples on the sRGB curve. Why it has a variant of its own:
    /// `docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md`.
    PngGamma(PngGamma),
    /// SMPTE ST 2084 perceptual quantizer, as ITU-R BT.2100 defines it: HDR
    /// content coded in absolute luminance up to 10,000 cd/m2.
    Pq,
    /// ITU-R BT.2100 hybrid log-gamma: HDR content coded relative to the
    /// peak of the display.
    Hlg,
}

impl fmt::Display for Transfer {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Srgb => "sRGB",
            Self::SdrVideo => "SDR video",
            Self::Gamma22 => "gamma 2.2",
            Self::Gamma28 => "gamma 2.8",
            Self::PngGamma(gamma) => return write!(formatter, "PNG gamma {gamma}"),
            Self::Pq => "PQ",
            Self::Hlg => "HLG",
        })
    }
}

/// A gamma as the `gAMA` chunk of a PNG stores it: the gamma times 100,000, never 0. 45,455
/// stands for 1 / 2.2 and 55,556 for 1 / 1.8. The display raises each sample to the power
/// 100,000 over this value (PNG specification, Third Edition, 11.3.2.2 and 13.13).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PngGamma(NonZeroU32);

impl PngGamma {
    /// What a `gAMA` chunk multiplies the gamma by.
    pub const SCALE: u32 = 100_000;

    /// The gamma a chunk with the value `scaled` states, or `None` for 0, which states nothing.
    #[must_use]
    pub const fn new(scaled: u32) -> Option<Self> {
        match NonZeroU32::new(scaled) {
            Some(scaled) => Some(Self(scaled)),
            None => None,
        }
    }

    /// The value of the chunk: the gamma times [`PngGamma::SCALE`].
    #[must_use]
    pub const fn scaled(self) -> u32 {
        self.0.get()
    }
}

/// The gamma with its five decimal places, such as `0.55556`.
impl fmt::Display for PngGamma {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let scaled = self.scaled();
        write!(
            formatter,
            "{}.{:05}",
            scaled / Self::SCALE,
            scaled % Self::SCALE
        )
    }
}

/// How the three stored components of a pixel encode R'G'B'.
///
/// `ICtCp` of BT.2100 has no variant; decoding refuses it before frame construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    /// The components are R', G' and B' themselves.
    Identity,
    /// Equal-depth `YCgCo`, H.273 matrix code 8.
    Ycgco,
    /// FCC Y'CbCr, H.273 matrix code 4.
    Fcc,
    /// Y'CbCr of ITU-R BT.601.
    Bt601,
    /// Y'CbCr of ITU-R BT.709.
    Bt709,
    /// Non-constant-luminance Y'CbCr of ITU-R BT.2020.
    Bt2020NonConstant,
    /// Constant-luminance BT.2020, H.273 matrix 10, with the smooth reconstruction
    /// curve shared by transfer codes 1, 6, 14 and 15. Requires SDR-video transfer.
    /// A decoder must validate the exact transfer tag before grouping it as SDR.
    Bt2020Constant,
}

impl fmt::Display for Matrix {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Identity => "the identity matrix",
            Self::Fcc => "the FCC matrix",
            Self::Ycgco => "the YCgCo matrix",
            Self::Bt601 => "the BT.601 matrix",
            Self::Bt709 => "the BT.709 matrix",
            Self::Bt2020NonConstant => "the BT.2020 non-constant-luminance matrix",
            Self::Bt2020Constant => "the BT.2020 constant-luminance matrix",
        })
    }
}

/// The share of red and of blue in the luminance signal, in ten-thousandths,
/// as a standard prints them. Green has the rest.
///
/// Conversion applies matrix weights to R'G'B' to form Y'. Photometry separately
/// uses the weights of the primaries on linear light. Some standards give the
/// same weights for both; FCC here supplies only conversion weights.
#[derive(Debug)]
pub(crate) struct LumaWeights {
    pub(crate) red: u32,
    pub(crate) blue: u32,
}

/// What the numbers of [`LumaWeights`] are parts of.
pub(crate) const LUMA_WEIGHT_DENOMINATOR: u32 = 10_000;

/// ITU-T H.273 V4 (07/2024), section 8.3, Table 4, code 4.
/// These are matrix weights only; photometry takes its weights from the primaries.
/// See docs/adr/0260-fcc-is-an-independent-matrix-with-stated-primaries.md.
pub(crate) const FCC_LUMA_WEIGHTS: LumaWeights = LumaWeights {
    red: 3_000,
    blue: 1_100,
};

/// ITU-R BT.601-7, 2.5.1: `E'Y = 0.299 E'R + 0.587 E'G + 0.114 E'B`.
pub(crate) const BT601_LUMA_WEIGHTS: LumaWeights = LumaWeights {
    red: 2_990,
    blue: 1_140,
};

/// ITU-R BT.709-6, 3.2: `E'Y = 0.2126 E'R + 0.7152 E'G + 0.0722 E'B`. WCAG 2.2
/// defines relative luminance with the same three numbers.
pub(crate) const BT709_LUMA_WEIGHTS: LumaWeights = LumaWeights {
    red: 2_126,
    blue: 722,
};

/// ITU-R BT.2020-2, Table 4: `Y' = 0.2627 R' + 0.6780 G' + 0.0593 B'`.
pub(crate) const BT2020_LUMA_WEIGHTS: LumaWeights = LumaWeights {
    red: 2_627,
    blue: 593,
};

/// The code value of black in a narrow-range 8-bit signal (ITU-R BT.709-6,
/// 4.6). Deeper signals scale it by a power of two.
pub(crate) const NARROW_RANGE_BLACK_8_BIT: u32 = 16;
/// The code values between black and nominal white of narrow-range 8-bit
/// R', G', B' or Y' (ITU-R BT.709-6, 4.6).
pub(crate) const NARROW_RANGE_LUMA_SPAN_8_BIT: u32 = 219;
/// The code values that narrow-range 8-bit Cb and Cr span (ITU-R BT.709-6,
/// 4.6).
pub(crate) const NARROW_RANGE_CHROMA_SPAN_8_BIT: u32 = 224;

/// Which code values stand for black and white.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    /// Black at 16 and white at 235 of an 8-bit signal, scaled to the bit
    /// depth. Also called limited, video or studio range.
    Narrow,
    /// Black at 0 and white at the highest code value.
    Full,
}

impl fmt::Display for Range {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Narrow => "narrow range",
            Self::Full => "full range",
        })
    }
}

impl Range {
    /// The code value of black in R', G', B' or Y' at this depth.
    #[must_use]
    pub fn black(self, bit_depth: BitDepth) -> u16 {
        match self {
            Self::Narrow => narrow_range(NARROW_RANGE_BLACK_8_BIT, bit_depth),
            Self::Full => 0,
        }
    }

    /// The code value of nominal white in R', G', B' or Y' at this depth.
    #[must_use]
    pub fn white(self, bit_depth: BitDepth) -> u16 {
        match self {
            Self::Narrow => narrow_range(
                NARROW_RANGE_BLACK_8_BIT + NARROW_RANGE_LUMA_SPAN_8_BIT,
                bit_depth,
            ),
            Self::Full => bit_depth.max_code(),
        }
    }
}

/// An 8-bit narrow-range code value at a depth: deeper signals scale it by a
/// power of two (ITU-R BT.709-6, 4.6).
fn narrow_range(eight_bit: u32, bit_depth: BitDepth) -> u16 {
    u16::try_from(eight_bit << (bit_depth.bits() - BitDepth::MIN))
        .expect("a narrow-range level below 256 scaled to at most 16 bits fits")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_gamma_is_written_with_five_decimal_places() {
        let written = |scaled| PngGamma::new(scaled).map(|gamma| gamma.to_string());
        assert_eq!(written(55_556).as_deref(), Some("0.55556"));
        assert_eq!(written(45_455).as_deref(), Some("0.45455"));
        assert_eq!(written(1).as_deref(), Some("0.00001"));
        assert_eq!(written(100_100).as_deref(), Some("1.00100"));
        assert_eq!(written(u32::MAX).as_deref(), Some("42949.67295"));
        assert_eq!(written(0), None);
    }

    fn depth(bits: u8) -> BitDepth {
        BitDepth::new(bits).expect("a depth from 8 to 16 bits")
    }

    #[test]
    fn narrow_range_black_and_white_scale_with_the_depth() {
        for (bits, black, white) in [(8, 16, 235), (10, 64, 940), (16, 4_096, 60_160)] {
            assert_eq!(Range::Narrow.black(depth(bits)), black, "{bits} bits");
            assert_eq!(Range::Narrow.white(depth(bits)), white, "{bits} bits");
        }
    }

    #[test]
    fn full_range_runs_from_zero_to_the_highest_code_value() {
        for (bits, white) in [(8, 255), (12, 4_095)] {
            assert_eq!(Range::Full.black(depth(bits)), 0, "{bits} bits");
            assert_eq!(Range::Full.white(depth(bits)), white, "{bits} bits");
        }
    }
}
