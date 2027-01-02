//! Photometry: from R'G'B' code values to screen luminance, the saturated-red
//! flag and the chromaticity on the CIE 1976 u'v' diagram, for SDR content
//! and for PQ and HLG content.
//!
//! `docs/architecture/analysis-model.md` in the repository is the design this
//! module implements. Everything here is integer arithmetic. The one
//! floating-point step, building a lookup table, lives in the `table`
//! submodule. On x86-64 the lowest and the highest of 16 luminances are found
//! by comparing them as the bits of floats, which rounds nothing, see
//! `docs/adr/0681-explicit-vector-instructions-come-from-the-crate-wide.md`.

// Every number this module produces is compared with a limit of a standard,
// and a float here could differ between platforms, see
// docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md
#![deny(clippy::float_arithmetic)]

#[cfg(target_arch = "x86_64")]
mod avx2;
mod table;

pub(crate) use table::CodeSteps;

use core::fmt;

use crate::colour::{
    BT709_LUMA_WEIGHTS, BT2020_LUMA_WEIGHTS, LUMA_WEIGHT_DENOMINATOR, LumaWeights, PngGamma,
    Primaries, Range, Transfer,
};
use crate::conversion::rgb_row;
use crate::frame::{BitDepth, Frame};

/// Luminance is counted in units of 1/65,536 cd/m2. The closest that any of
/// Trace's test videos comes to a luminance limit is about 2,300 units.
pub const LUMINANCE_UNITS_PER_CD_M2: u32 = 1 << FRACTION_BITS;

/// The white of an SDR screen in cd/m2: ITU-R BT.1702-3 Annex 2 Table 1,
/// Ofcom Guidance Notes Section 2 Annex 1 footnote 2, and note 1 of the
/// NHK/JBA guideline. A relative luminance of 1.0 is this luminance too, so
/// 10% and 80% of the maximum are 20 and 160 cd/m2.
pub const SDR_WHITE_CD_M2: u32 = 200;

/// The highest luminance PQ content codes, in cd/m2: SMPTE ST 2084 as ITU-R
/// BT.2100 Table 4 uses it, and the PQ peak of ITU-R BT.1702-3 Annex 2.
pub const PQ_PEAK_CD_M2: u32 = 10_000;

/// The peak of the display HLG content is measured on, in cd/m2: ITU-R
/// BT.1702-3 Annex 1 note 3 and Annex 2, and the nominal peak of the
/// reference display of ITU-R BT.2100 Table 5.
pub const HLG_PEAK_CD_M2: u32 = 1_000;

/// The largest light a lookup table may hold, 16,384 cd/m2.
///
/// PQ reaches 10,000 cd/m2, 655,360,000 units, the most of any model; the
/// SDR tables stay below 250 cd/m2. The weights of the matrix to X, Y and Z
/// add up to less than 2^21 in `X + 15Y + 3Z`, so the numerators and the
/// denominator of u' and v' stay below 2^51. That keeps the exact comparison
/// of a red distance within 256 bits, see [`ExactChromaticity`].
pub const MAX_LIGHT: u32 = 1 << 30;

/// The u'v' diagram is measured in units of 1/65,536.
pub const CHROMATICITY_UNITS: u32 = 1 << FRACTION_BITS;

/// The fractional bits of luminance, of chromaticity and of the weights.
const FRACTION_BITS: u32 = 16;

/// Half a unit before a shift by [`FRACTION_BITS`], to round half up.
const HALF: u64 = 1 << (FRACTION_BITS - 1);

/// The HLG table holds scene light in units of 2^-24 of the light at nominal
/// peak. The scene luminance of a pixel, the weighted sum of the three, is
/// in the same units and at most 2^24.
const HLG_SCENE_FRACTION_BITS: u32 = 24;

/// The system gamma table has one entry per 2^8 units of scene luminance,
/// 65,537 entries from black to nominal peak. A scene luminance between two
/// entries is interpolated linearly.
const SYSTEM_GAMMA_STEP_BITS: u32 = 8;

/// A saturated red has a red share R/(R+G+B) of at least 4/5 on linear light:
/// the share of ISO 9241-391:2016 Annex E, which does not say whether the values
/// are linear, and the WCAG 2.2 definition of general flash and red flash
/// thresholds, see `docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md`.
/// The same definition applies under ITU-R
/// BT.1702-3, Ofcom and NHK/JBA, whose texts give no number, see
/// `docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md`.
/// [`RedShareLight`] says in which primaries the share is read.
const SATURATED_RED_SHARE_NUMERATOR: i64 = 4;
/// See [`SATURATED_RED_SHARE_NUMERATOR`].
const SATURATED_RED_SHARE_DENOMINATOR: i64 = 5;

/// The display a rule set assumes for SDR video. sRGB content does not depend
/// on it. Content that states a display gamma of 2.2 keeps that display under
/// [`SdrVideoDisplay::Bt1886`] and is measured with Ofcom's curve, which rests
/// on the same gamma, under [`SdrVideoDisplay::OfcomTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdrVideoDisplay {
    /// The reference display of ITU-R BT.1886, as ITU-R BT.1702-3 Annex 2
    /// Table 1 uses it.
    Bt1886,
    /// The display behind the voltage table of the Ofcom Guidance Notes,
    /// Section 2, Annex 1.
    OfcomTable,
}

/// How stored colour values map to the light of a screen.
///
/// Which model a standard uses for which content is decided in
/// `docs/adr/0042-photometric-model-per-standard-and-content-type.md`, and
/// what the two HDR models do with levels above nominal peak and with HDR
/// metadata in
/// `docs/adr/0090-hdr-signals-end-at-their-nominal-peak-and-ignore-their-metadata.md`.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhotometricModel {
    /// The transfer function of IEC 61966-2-1, white at [`SDR_WHITE_CD_M2`].
    Srgb,
    /// A power of 2.4 with black at 0 (ITU-R BT.1886), white at
    /// [`SDR_WHITE_CD_M2`].
    Bt1886,
    /// `((v + 19) / 719) ^ 2.2` with `v` in millivolts from 0 to 700, fitted
    /// to Ofcom's voltage table, white at [`SDR_WHITE_CD_M2`].
    OfcomTable,
    /// A power of 2.2 with black at 0, white at [`SDR_WHITE_CD_M2`]: the
    /// display that ITU-T H.273 transfer code 4 states. See
    /// `docs/adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md`.
    Gamma22,
    /// A power of 2.8 with black at 0, white at [`SDR_WHITE_CD_M2`]: the
    /// display that ITU-T H.273 transfer code 5 states. See
    /// `docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md`.
    Gamma28,
    /// A power of 1 / gamma with black at 0, white at [`SDR_WHITE_CD_M2`]: the
    /// display a PNG states with this gamma in its `gAMA` chunk. Its table is
    /// built from the value of the file, so no pinned digest covers it, see
    /// `docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md`.
    PngGamma(PngGamma),
    /// The PQ curve of ITU-R BT.2100 at the absolute luminance it codes, up to
    /// [`PQ_PEAK_CD_M2`].
    Pq,
    /// HLG on the reference display of ITU-R BT.2100 with its peak at
    /// [`HLG_PEAK_CD_M2`], black at 0 and a system gamma of 1.2 on the
    /// luminance of each pixel.
    Hlg,
}

impl PhotometricModel {
    /// The model for content with this transfer function, under a rule set
    /// that assumes `display` for SDR video. PQ and HLG content has the same
    /// model under every rule set.
    #[must_use]
    pub fn for_content(transfer: Transfer, display: SdrVideoDisplay) -> Self {
        match (transfer, display) {
            (Transfer::Srgb, _) => Self::Srgb,
            (Transfer::SdrVideo, SdrVideoDisplay::Bt1886) => Self::Bt1886,
            (
                Transfer::SdrVideo | Transfer::Gamma22 | Transfer::Gamma28,
                SdrVideoDisplay::OfcomTable,
            ) => Self::OfcomTable,
            // A 2.4 power would read the middle greys darker than the display the content
            // states, and pass flashes that display shows. See
            // docs/adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md
            (Transfer::Gamma22, SdrVideoDisplay::Bt1886) => Self::Gamma22,
            // The same for a 2.8 power, which reads the light greys darker than the BT.1886
            // display. The television is measured as well, see
            // docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md
            (Transfer::Gamma28, SdrVideoDisplay::Bt1886) => Self::Gamma28,
            // A PNG states a display of its own, as sRGB content does, and keeps it under every
            // rule set. See
            // docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md
            (Transfer::PngGamma(gamma), _) => Self::PngGamma(gamma),
            (Transfer::Pq, _) => Self::Pq,
            (Transfer::Hlg, _) => Self::Hlg,
        }
    }

    /// Whether this model measures content with this transfer function.
    const fn measures(self, transfer: Transfer) -> bool {
        match self {
            Self::Srgb => matches!(transfer, Transfer::Srgb),
            Self::Bt1886 => matches!(transfer, Transfer::SdrVideo),
            Self::OfcomTable => matches!(
                transfer,
                Transfer::SdrVideo | Transfer::Gamma22 | Transfer::Gamma28
            ),
            Self::Gamma22 => matches!(transfer, Transfer::Gamma22),
            Self::Gamma28 => matches!(transfer, Transfer::Gamma28),
            Self::PngGamma(gamma) => {
                matches!(transfer, Transfer::PngGamma(stated) if stated.scaled() == gamma.scaled())
            }
            Self::Pq => matches!(transfer, Transfer::Pq),
            Self::Hlg => matches!(transfer, Transfer::Hlg),
        }
    }
}

/// A point on the CIE 1976 u'v' diagram, rounded to units of 1/65,536 for
/// reading. A distance is compared on the [`ExactChromaticity`] it is
/// rounded from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chromaticity {
    /// The u' coordinate.
    pub u: u16,
    /// The v' coordinate.
    pub v: u16,
}

/// A point on the CIE 1976 u'v' diagram, held exactly as the two fractions
/// `u' = 4X / (X + 15Y + 3Z)` and `v' = 9Y / (X + 15Y + 3Z)` of the integer
/// tristimulus values.
///
/// A rule set compares distances on these fractions, so no rounding of u'
/// and v' can move a pair of colours across its limit, see
/// `docs/adr/0210-red-distances-are-compared-on-the-exact-fractions.md`.
#[derive(Clone, Copy, Debug)]
pub struct ExactChromaticity {
    /// `4X`, the numerator of u'.
    u_numerator: u64,
    /// `9Y`, the numerator of v'.
    v_numerator: u64,
    /// `X + 15Y + 3Z`, never 0, and above each numerator because every
    /// primary has u' and v' below 1. Below 2^51: a table entry is at most
    /// [`MAX_LIGHT`], 2^30, and the entries of every matrix weigh less than
    /// 2^21 in this sum.
    denominator: u64,
}

impl ExactChromaticity {
    #[inline]
    pub(crate) fn near_fifth(self, other: Self) -> Option<bool> {
        let reduce = |point: Self| {
            let shift = 50u32.saturating_sub(point.denominator.leading_zeros());
            [
                point.u_numerator >> shift,
                point.v_numerator >> shift,
                point.denominator >> shift,
            ]
        };
        let [ua, va, da] = reduce(self);
        let [ub, vb, db] = reduce(other);
        let du = (ua * db).abs_diff(ub * da);
        let dv = (va * db).abs_diff(vb * da);
        let base = da * db;
        let measured = 25 * (du * du + dv * dv);
        let limit = base * base;
        let e = 1u64 << 15;
        let margin = e * (50 * (du + dv + e) + 2 * base + e);
        (measured.abs_diff(limit) > margin).then_some(measured > limit)
    }
    /// The point rounded to units of 1/65,536, half up.
    #[must_use]
    pub fn rounded(self) -> Chromaticity {
        Chromaticity {
            u: rounded_share(self.u_numerator, self.denominator),
            v: rounded_share(self.v_numerator, self.denominator),
        }
    }

    /// The squared distance to `other` as an exact fraction. The two
    /// differences of the coordinates over the common denominator
    /// `d1 * d2`, which is below 2^102, are less than it, so their squares
    /// stay below 2^204 and the sum of the squares below 2^205.
    pub(crate) fn distance_squared(self, other: Self) -> SquaredDistance {
        let difference = |one: u64, another: u64| {
            (u128::from(one) * u128::from(other.denominator))
                .abs_diff(u128::from(another) * u128::from(self.denominator))
        };
        let du = difference(self.u_numerator, other.u_numerator);
        let dv = difference(self.v_numerator, other.v_numerator);
        SquaredDistance {
            numerator: wide_sum(wide_product(du, du), wide_product(dv, dv)),
            denominator: u128::from(self.denominator) * u128::from(other.denominator),
        }
    }

    /// The chromaticity of light with these tristimulus values, or `None`
    /// when there is no light.
    fn of_tristimulus([x, y, z]: [u64; 3]) -> Option<Self> {
        let denominator = x + 15 * y + 3 * z;
        (denominator != 0).then_some(Self {
            u_numerator: 4 * x,
            v_numerator: 9 * y,
            denominator,
        })
    }
}

/// A rounded point is the exact point at its units.
impl From<Chromaticity> for ExactChromaticity {
    fn from(rounded: Chromaticity) -> Self {
        Self {
            u_numerator: u64::from(rounded.u),
            v_numerator: u64::from(rounded.v),
            denominator: u64::from(CHROMATICITY_UNITS),
        }
    }
}

/// The squared distance between two points of the u'v' diagram as an exact
/// fraction, `numerator / denominator^2`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SquaredDistance {
    /// A 256-bit number, as its high and low halves, below 2^205.
    pub(crate) numerator: (u128, u128),
    /// Below 2^102.
    pub(crate) denominator: u128,
}

/// The 256-bit product of two 128-bit numbers, as its high and low halves.
/// Comparing two such pairs compares the numbers.
pub(crate) fn wide_product(one: u128, other: u128) -> (u128, u128) {
    let (low, high) = one.carrying_mul(other, 0);
    (high, low)
}

/// The sum of two 256-bit numbers whose sum stays below 2^256.
fn wide_sum((one_high, one_low): (u128, u128), (high, low): (u128, u128)) -> (u128, u128) {
    let (sum_low, carry) = one_low.overflowing_add(low);
    (one_high + high + u128::from(carry), sum_low)
}

/// `part / whole` in units of 1/65,536, rounded half up. A share above the
/// largest `u16` is limited to it; u' and v' of real light stay below 0.63.
///
/// The division runs in 128 bits: light of 10,000 cd/m2 makes `part` reach
/// 2^48.5, and the shift by 16 bits would leave 64 bits.
fn rounded_share(part: u64, whole: u64) -> u16 {
    let whole = u128::from(whole);
    let share = ((u128::from(part) << FRACTION_BITS) + whole / 2) / whole;
    u16::try_from(share).unwrap_or(u16::MAX)
}

/// What photometry gives for one pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelPhotometry {
    /// The luminance in units of 1/65,536 cd/m2.
    pub luminance: u32,
    /// Whether the pixel is a saturated red.
    pub saturated_red: bool,
    /// Where the pixel's colour lies on the CIE 1976 u'v' diagram. `None` for
    /// a pixel without any light, the `black` flag of the analysis model:
    /// black has no chromaticity, and a rule set counts a change between a
    /// saturated red and black whatever the distance, see
    /// `docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md`.
    pub chromaticity: Option<Chromaticity>,
}

/// The photometry of every pixel of a frame, row by row from the top left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhotometryPlanes {
    width: usize,
    height: usize,
    luminance: Vec<u32>,
    saturated_red: Vec<bool>,
    chromaticity: Vec<Option<Chromaticity>>,
}

impl PhotometryPlanes {
    /// The width of the measured frame in pixels.
    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }

    /// The height of the measured frame in pixels.
    #[must_use]
    pub fn height(&self) -> usize {
        self.height
    }

    /// The luminance of every pixel in units of 1/65,536 cd/m2.
    #[must_use]
    pub fn luminance(&self) -> &[u32] {
        &self.luminance
    }

    /// Whether each pixel is a saturated red.
    #[must_use]
    pub fn saturated_red(&self) -> &[bool] {
        &self.saturated_red
    }

    /// The chromaticity of every pixel, `None` where a pixel has no light.
    #[must_use]
    pub fn chromaticity(&self) -> &[Option<Chromaticity>] {
        &self.chromaticity
    }

    fn restart(&mut self, width: usize, height: usize) {
        self.width = width;
        self.height = height;
        self.luminance.clear();
        self.saturated_red.clear();
        self.chromaticity.clear();
    }

    fn push(&mut self, pixel: PixelPhotometry) {
        self.luminance.push(pixel.luminance);
        self.saturated_red.push(pixel.saturated_red);
        self.chromaticity.push(pixel.chromaticity);
    }
}

/// The numbers of one set of primaries, with its native white.
struct PrimaryConstants {
    /// The share of red, green and blue light in luminance, in units of
    /// 1/65,536. The three sum to 65,536, so white keeps its luminance.
    luminance_weights: [u64; 3],
    /// Linear R, G, B to CIE X, Y, Z, in units of 1/65,536.
    xyz: [[u64; 3]; 3],
    /// Whether the content has a second red test, on BT.709 light.
    red_share: RedShareLight,
}

/// The light a red share R/(R+G+B) is taken from.
///
/// A colour is a saturated red when its red share is 4/5 or more in the
/// content's own primaries or in BT.709 primaries, so that light that is a
/// saturated red in a BT.709 file is one in every file that holds it, up
/// to the rounding of the light and of the matrix, see
/// `docs/adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md`.
/// These are two red tests, [`RedTest`], and the red rule is read under
/// each apart. For every set of primaries here, one of the two regions
/// holds the other. `tests/photometry.rs` holds a red on both sides of the
/// limit for each matrix.
enum RedShareLight {
    /// The own test alone: BT.709 itself, and the 525-line primaries, whose
    /// own region holds the one of BT.709 primaries.
    Own,
    /// A second test on the same light in BT.709 primaries, for primaries
    /// whose reds reach further there than in their own: linear R, G, B to
    /// linear BT.709 R, G, B in units of 1/65,536, with the white the
    /// content has. The matrix comes from the chromaticities of the two
    /// sets of primaries, with exact fractions, each entry rounded to the
    /// nearest unit. That moves a share near 4/5 by less than 0.00001.
    Bt709([[i64; 3]; 3]),
}

impl PrimaryConstants {
    /// For primaries whose standard prints luminance weights: red and blue
    /// are the printed weights rounded to the nearest unit.
    const fn with_printed_weights(printed: &LumaWeights, xyz: [[u64; 3]; 3]) -> Self {
        let whole = LUMA_WEIGHT_DENOMINATOR as u64;
        let red = (((printed.red as u64) << FRACTION_BITS) + whole / 2) / whole;
        let blue = (((printed.blue as u64) << FRACTION_BITS) + whole / 2) / whole;
        Self::with_red_and_blue_weights(red, blue, xyz)
    }

    /// For primaries without printed luminance weights: red and blue are the
    /// entries of the matrix's Y row.
    const fn with_weights_of_the_matrix(xyz: [[u64; 3]; 3]) -> Self {
        Self::with_red_and_blue_weights(xyz[1][0], xyz[1][2], xyz)
    }

    /// Green takes what red and blue leave of 65,536. The red share is read
    /// in the content's own light unless [`Self::with_the_red_share_in_bt709`]
    /// follows.
    const fn with_red_and_blue_weights(red: u64, blue: u64, xyz: [[u64; 3]; 3]) -> Self {
        Self {
            luminance_weights: [red, (1 << FRACTION_BITS) - red - blue, blue],
            xyz,
            red_share: RedShareLight::Own,
        }
    }

    /// The same numbers, with the red share read in BT.709 light, which
    /// `to_bt709` turns the content's own light into.
    const fn with_the_red_share_in_bt709(self, to_bt709: [[i64; 3]; 3]) -> Self {
        Self {
            red_share: RedShareLight::Bt709(to_bt709),
            ..self
        }
    }
}

const fn tristimulus(xyz: &[[u64; 3]; 3], [red, green, blue]: [u64; 3]) -> [u64; 3] {
    [
        xyz[0][0] * red + xyz[0][1] * green + xyz[0][2] * blue,
        xyz[1][0] * red + xyz[1][1] * green + xyz[1][2] * blue,
        xyz[2][0] * red + xyz[2][1] * green + xyz[2][2] * blue,
    ]
}

/// BT.709 and sRGB primaries.
///
/// Weights: 0.2126, 0.7152 and 0.0722, the WCAG 2.2 definition of relative
/// luminance and ITU-R BT.709-6, 3.2, which give 13,933, 46,871 and 4,732
/// units. Matrix: the seven-decimal one that
/// WCAG 2.2 prints for the red flash in Understanding Success Criterion 2.3.1.
/// Taking the weights from the matrix's middle row instead would move
/// luminance away from both definitions, see
/// `docs/adr/0057-luminance-weights-as-the-standards-print-them-and-the-chromaticity-matrix-of-wcag.md`.
const BT709: PrimaryConstants = PrimaryConstants::with_printed_weights(
    &BT709_LUMA_WEIGHTS,
    [
        [27_031, 23_434, 11_825],
        [13_938, 46_868, 4_730],
        [1_267, 7_811, 62_279],
    ],
);

/// BT.601 primaries of 525-line systems (SMPTE 170M): red 0.630, 0.340, green
/// 0.310, 0.595, blue 0.155, 0.070, white 0.3127, 0.3290. No standard prints
/// their luminance weights, so the weights come from the matrix's Y row:
/// 13,918, 45,945 and 5,673 units. They have the own red test alone: in
/// their light the BT.709 test is `r >= 4.34 g + 4.66 b`, inside the own
/// test `r >= 4 g + 4 b`.
const BT601_LINE_525: PrimaryConstants = PrimaryConstants::with_weights_of_the_matrix([
    [25_790, 23_938, 12_562],
    [13_918, 45_945, 5_673],
    [1_228, 7_336, 62_809],
]);

/// BT.601 primaries of 625-line systems (BT.470 System B, G): red 0.64, 0.33,
/// green 0.29, 0.60, blue 0.15, 0.06, white 0.3127, 0.3290. The weights come
/// from the matrix's Y row, whose rounded entries sum to 65,535: 14,549,
/// 46,312 and 4,675 units.
///
/// The second red test reads BT.709 light: in the content's own light it
/// is `r >= 3.92 g + 3.79 b`, which holds the own test.
const BT601_LINE_625: PrimaryConstants = PrimaryConstants::with_weights_of_the_matrix([
    [28_217, 22_384, 11_688],
    [14_549, 46_311, 4_675],
    [1_323, 8_490, 61_559],
])
.with_the_red_share_in_bt709([[68_422, -2_886, 0], [0, 65_536, 0], [0, 773, 64_763]]);

/// BT.2020 primaries: red 0.708, 0.292, green 0.170, 0.797, blue 0.131, 0.046,
/// white 0.3127, 0.3290. Weights: 0.2627, 0.6780 and 0.0593 (ITU-R BT.2020-2,
/// Table 4), which give 17,216, 44,434 and 3,886 units.
///
/// The second red test reads BT.709 light: in the content's own light it
/// is `r >= 2.11 g + 2.02 b`, which holds the own test. Its reds reach
/// from the red primary to an orange 0.2620 from it.
const BT2020: PrimaryConstants = PrimaryConstants::with_printed_weights(
    &BT2020_LUMA_WEIGHTS,
    [
        [41_744, 9_478, 11_068],
        [17_216, 44_433, 3_886],
        [0, 1_840, 69_533],
    ],
)
.with_the_red_share_in_bt709([
    [108_822, -38_512, -4_774],
    [-8_163, 74_246, -547],
    [-1_190, -6_592, 73_317],
]);

/// P3 primaries with the D65 white (SMPTE EG 432-1): red 0.680, 0.320,
/// green 0.265, 0.690, blue 0.150, 0.060, white 0.3127, 0.3290. No standard
/// prints their luminance weights, so the weights come from the matrix's Y
/// row: 15,006, 45,334 and 5,196 units.
///
/// The second red test reads BT.709 light: in the content's own light it
/// is `r >= 2.77 g + 2.99 b`, which holds the own test.
const P3_D65: PrimaryConstants = PrimaryConstants::with_weights_of_the_matrix([
    [31_888, 17_411, 12_990],
    [15_006, 45_334, 5_196],
    [0, 2_957, 68_416],
])
.with_the_red_share_in_bt709([
    [80_278, -14_742, 0],
    [-2_756, 68_292, 0],
    [-1_287, -5_153, 71_976],
]);

/// H.273 V4, section 8.1, Table 2 code 11: P3 primaries with white
/// x = 0.314, y = 0.351. Each matrix entry is rounded to the nearest Q16
/// unit; green's luminance weight is the remainder, 47,291 units.
/// Retaining this native white avoids silently adapting to D65, see
/// `docs/adr/0278-cinema-white-p3-keeps-independent-colour-tags.md`.
///
/// The second red test reads BT.709 light with the white the content has,
/// not adapted to D65: in the content's own light it is
/// `r >= 3.16 g + 2.84 b`, which holds the own test.
const P3_CINEMA: PrimaryConstants = PrimaryConstants::with_weights_of_the_matrix([
    [29_175, 18_162, 11_291],
    [13_729, 47_290, 4_516],
    [0, 3_084, 59_464],
])
.with_the_red_share_in_bt709([
    [73_447, -15_378, 0],
    [-2_522, 71_240, 0],
    [-1_177, -5_376, 62_559],
]);

/// The light of a pixel in the content's own primaries, signed as the red
/// tests take it.
fn own_share_light(light: [u64; 3]) -> [i64; 3] {
    light.map(|component| i64::try_from(component).expect("a table entry is at most MAX_LIGHT"))
}

/// One of the two tests of a saturated red, see [`RedShareLight`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RedTest {
    /// The red share in the content's own primaries.
    Own,
    /// The red share of the same light in BT.709 primaries, for content
    /// whose saturated reds reach further there.
    Bt709,
}

/// Whether content in `primaries` has the second red test, the red share in
/// BT.709 primaries, beside the one in its own.
pub(crate) fn reads_the_red_share_in_bt709(primaries: Primaries) -> bool {
    matches!(constants(primaries).red_share, RedShareLight::Bt709(_))
}

/// Linear R, G, B in `primaries` to CIE X, Y, Z, in units of 1/65,536.
pub(crate) fn xyz_of(primaries: Primaries) -> [[u64; 3]; 3] {
    constants(primaries).xyz
}

fn constants(primaries: Primaries) -> &'static PrimaryConstants {
    match primaries {
        Primaries::Bt709 => &BT709,
        Primaries::Bt601Line525 => &BT601_LINE_525,
        Primaries::Bt601Line625 => &BT601_LINE_625,
        Primaries::Bt2020 => &BT2020,
        Primaries::P3D65 => &P3_D65,
        Primaries::P3Cinema => &P3_CINEMA,
    }
}

/// One photometric model, set up for code values of one bit depth and range
/// and for one set of primaries.
///
/// Rule sets that share a photometric model share one photometer and its
/// output.
#[derive(Clone, Debug)]
pub struct Photometer {
    model: PhotometricModel,
    bit_depth: BitDepth,
    range: Range,
    primaries: Primaries,
    /// See [`Self::table`].
    table: Vec<u32>,
    /// See [`Self::system_gamma_table`].
    system_gamma: Option<Vec<u32>>,
    /// Pre-weighted `[R, G, B]` luminance tables for 8-bit non-HLG content, with `HALF` folded
    /// into the red channel so luminance is two additions and a shift.
    weighted8: Option<Box<[[u64; 256]; 3]>>,
    /// For each 8-bit red code `r`, the smallest code `c` with `4 * table[c] > table[r]`
    /// (or `0` when `table[r] == 0`), so any pixel with `g >= limit || b >= limit` is guaranteed
    /// not to be saturated red under native primaries without reading `table`.
    max_gb_excl_red8: Option<Box<[u8; 256]>>,
    /// See [`Self::code_steps`].
    code_steps: Option<Box<CodeSteps>>,
}

/// Whether two codes produce different light in one component of this transfer table.
pub(crate) fn component_changed(table: &[u32], before: u16, now: u16) -> bool {
    let measured = |code: u16| table[usize::from(code).min(table.len() - 1)];
    before != now && measured(before) != measured(now)
}

impl Photometer {
    /// Builds the lookup table of `model` for code values of this depth and
    /// range. This low-level constructor applies the requested model; it
    /// does not validate whether an analysis supports the colour combination.
    /// [`crate::analysis::Analyzer::new`] performs that check.
    #[must_use]
    pub fn new(
        model: PhotometricModel,
        bit_depth: BitDepth,
        range: Range,
        primaries: Primaries,
    ) -> Self {
        let table = table::build(model, bit_depth, range);
        let system_gamma = (model == PhotometricModel::Hlg).then(table::build_system_gamma);
        let weighted8 = (system_gamma.is_none() && table.len() == 256 && table.is_sorted())
            .then(|| build_weighted8(&table, &constants(primaries).luminance_weights));
        let max_gb_excl_red8 = (table.len() == 256 && table.is_sorted()).then(|| {
            Box::new(core::array::from_fn(|r| {
                let rl = u64::from(table[r]);
                if rl == 0 {
                    return 0_u8;
                }
                let idx = table
                    .iter()
                    .position(|&v| u64::from(v) * 4 > rl)
                    .unwrap_or(255);
                #[expect(clippy::cast_possible_truncation, reason = "index is in 0..=255")]
                {
                    idx as u8
                }
            }))
        });
        let code_steps = (model == PhotometricModel::Bt1886 && table.len() == 256)
            .then(|| Box::new(table::build_code_steps(bit_depth, range)));
        Self {
            model,
            bit_depth,
            range,
            primaries,
            table,
            system_gamma,
            weighted8,
            max_gb_excl_red8,
            code_steps,
        }
    }

    /// The steps that compare red shares on code values, for 8-bit BT.1886 light only: no other
    /// curve here is a 2.4 power that starts at black.
    #[inline]
    pub(crate) fn code_steps(&self) -> Option<&CodeSteps> {
        self.code_steps.as_deref()
    }

    /// Precomputed 3×3 matrix mapping linear `[R, G, B]` light to exact CIE 1976
    /// homogeneous coordinates `[4X, 9Y, X + 15Y + 3Z]`.
    #[inline]
    pub(crate) fn uvd_matrix(&self) -> [[u64; 3]; 3] {
        let xyz = constants(self.primaries).xyz;
        [
            [4 * xyz[0][0], 4 * xyz[0][1], 4 * xyz[0][2]],
            [9 * xyz[1][0], 9 * xyz[1][1], 9 * xyz[1][2]],
            [
                xyz[0][0] + 15 * xyz[1][0] + 3 * xyz[2][0],
                xyz[0][1] + 15 * xyz[1][1] + 3 * xyz[2][1],
                xyz[0][2] + 15 * xyz[1][2] + 3 * xyz[2][2],
            ],
        ]
    }

    /// The exact u' numerator, v' numerator and common denominator for one RGB sample.
    /// The photometer must have been built for eight-bit input.
    #[inline]
    pub(crate) fn chroma8(&self, [r, g, b]: [u8; 3]) -> [u64; 3] {
        debug_assert_eq!(self.table.len(), 256);
        let uvd = self.uvd_matrix();
        let rl = u64::from(self.table[usize::from(r)]);
        let gl = u64::from(self.table[usize::from(g)]);
        let bl = u64::from(self.table[usize::from(b)]);
        [
            uvd[0][0] * rl + uvd[0][1] * gl + uvd[0][2] * bl,
            uvd[1][0] * rl + uvd[1][1] * gl + uvd[1][2] * bl,
            uvd[2][0] * rl + uvd[2][1] * gl + uvd[2][2] * bl,
        ]
    }

    #[inline]
    pub(crate) fn chroma8_exact(&self, rgb: [u8; 3]) -> Option<ExactChromaticity> {
        let [u_numerator, v_numerator, denominator] = self.chroma8(rgb);
        (denominator > 0).then_some(ExactChromaticity {
            u_numerator,
            v_numerator,
            denominator,
        })
    }

    /// The lookup table: for each code value from 0 to the highest of the bit
    /// depth, the light of one component in units of 1/65,536 cd/m2 for a
    /// white of that level. Under HLG an entry is scene light instead, in
    /// units of 2^-24 of the light at nominal peak, because the display
    /// light of a component depends on the luminance of the whole pixel. The
    /// tests pin its SHA3-256 digest.
    #[must_use]
    pub fn table(&self) -> &[u32] {
        &self.table
    }

    /// Under HLG, the second lookup table: the display luminance in units of
    /// 1/65,536 cd/m2 of a grey whose scene luminance is `i / 65,536` of
    /// nominal peak, for `i` from 0 to 65,536. It applies the system gamma,
    /// and the luminance of a pixel lies on a straight line between its two
    /// nearest entries. `None` for the other models. The tests pin its
    /// SHA3-256 digest.
    #[must_use]
    pub fn system_gamma_table(&self) -> Option<&[u32]> {
        self.system_gamma.as_deref()
    }

    /// Measures one pixel from its R'G'B' code values. A code value above the
    /// highest of the bit depth is read as the highest.
    #[must_use]
    pub fn measure(&self, rgb: [u16; 3]) -> PixelPhotometry {
        let light = rgb.map(|code| self.light(code));
        PixelPhotometry {
            luminance: self.luminance_of(light),
            saturated_red: is_saturated_red(self.red_share_light_of(light)),
            chromaticity: self
                .exact_chromaticity(light)
                .map(ExactChromaticity::rounded),
        }
    }

    /// The luminance of one pixel in units of 1/65,536 cd/m2, from its R'G'B'
    /// code values: the `luminance` of [`Self::measure`] without the rest.
    #[must_use]
    pub fn luminance(&self, rgb: [u16; 3]) -> u32 {
        self.luminance_of(rgb.map(|code| self.light(code)))
    }

    /// The luminance and the saturated-red flag of one pixel: what
    /// [`Self::measure`] gives without the chromaticity, whose two divisions
    /// take as long as everything else together.
    #[must_use]
    pub fn luminance_and_saturated_red(&self, rgb: [u16; 3]) -> (u32, bool) {
        let light = rgb.map(|code| self.light(code));
        (
            self.luminance_of(light),
            is_saturated_red(self.red_share_light_of(light)),
        )
    }

    /// The primaries of the photometer.
    #[inline]
    pub(crate) fn primaries(&self) -> Primaries {
        self.primaries
    }

    /// Where the colour of one pixel lies on the CIE 1976 u'v' diagram, or
    /// `None` for a pixel without any light: the `chromaticity` of
    /// [`Self::measure`] before its rounding, without the rest.
    #[inline]
    #[must_use]
    pub fn chromaticity(&self, rgb: [u16; 3]) -> Option<ExactChromaticity> {
        if self.table.len() == 256 {
            return self.chroma8_exact(rgb.map(|v| v.min(255) as u8));
        }
        self.exact_chromaticity(rgb.map(|code| self.light(code)))
    }

    fn exact_chromaticity(&self, light: [u64; 3]) -> Option<ExactChromaticity> {
        ExactChromaticity::of_tristimulus(tristimulus(&constants(self.primaries).xyz, light))
    }

    /// Measures every pixel of `frame` into `planes`, replacing what they
    /// held. Y'CbCr is converted to R'G'B' first.
    ///
    /// # Errors
    ///
    /// [`PhotometryError::FormatMismatch`] when the frame's bit depth, range
    /// or primaries differ from the ones this photometer was built for, or
    /// when its transfer function is not the one the model measures: sRGB
    /// content under a video model, SDR video under the sRGB model, HDR
    /// content under an SDR model, PQ under HLG. The planes are left as they
    /// were.
    pub fn measure_frame(
        &self,
        frame: &Frame,
        planes: &mut PhotometryPlanes,
    ) -> Result<(), PhotometryError> {
        let format = frame.format();
        if !self.model.measures(format.colour.transfer)
            || format.bit_depth != self.bit_depth
            || format.colour.range != self.range
            || format.colour.primaries != self.primaries
        {
            return Err(PhotometryError::FormatMismatch);
        }
        planes.restart(frame.width(), frame.height());
        let mut row = Vec::with_capacity(frame.width());
        for index in 0..frame.height() {
            rgb_row(frame, index, &mut row);
            for &rgb in &row {
                planes.push(self.measure(rgb));
            }
        }
        Ok(())
    }

    /// The luminance of the grey of every code value from 0 on, in units of 1/65,536 cd/m2: of
    /// the pixel whose three components have that code value.
    pub(crate) fn grey_levels(&self) -> Vec<u32> {
        (0..=self.bit_depth.max_code())
            .map(|code| self.luminance([code; 3]))
            .collect()
    }

    /// The light of one pixel that its red share under `test` is taken
    /// from, see [`RedShareLight`]. All three are zero for a pixel without
    /// light, and for no other pixel.
    pub(crate) fn share_light(&self, test: RedTest, rgb: [u16; 3]) -> [i64; 3] {
        let light = rgb.map(|code| self.light(code));
        match test {
            RedTest::Own => own_share_light(light),
            RedTest::Bt709 => self.red_share_light_of(light),
        }
    }

    /// The luminance of one pixel and whether it is a saturated red in the
    /// content's own primaries.
    pub(crate) fn luminance_and_own_red(&self, rgb: [u16; 3]) -> (u32, bool) {
        let light = rgb.map(|code| self.light(code));
        (
            self.luminance_of(light),
            is_saturated_red(own_share_light(light)),
        )
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the three luminance weights sum to 65,536, so the rounded mean fits u32"
    )]
    pub(crate) fn replay_row(&self, codes: &[[u8; 3]], out: &mut [u32]) {
        let [wr, wg, wb] = self.weighted8.as_deref().expect("8-bit replay");
        for (&[r, g, b], value) in codes.iter().zip(out) {
            *value = ((wr[usize::from(r)] + wg[usize::from(g)] + wb[usize::from(b)])
                >> FRACTION_BITS) as u32;
        }
    }

    /// Exact luminance of one 8-bit R'G'B' pixel using `weighted8` when available.
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the three luminance weights sum to 65,536, so the rounded mean fits u32"
    )]
    pub(crate) fn luminance_u8(&self, [r, g, b]: [u8; 3]) -> u32 {
        if let Some([wr, wg, wb]) = self.weighted8.as_deref() {
            ((wr[usize::from(r)] + wg[usize::from(g)] + wb[usize::from(b)]) >> FRACTION_BITS) as u32
        } else {
            self.luminance([u16::from(r), u16::from(g), u16::from(b)])
        }
    }

    /// Writes the 16-bit forms of the luminance of a row of pixels, or returns `false` when this
    /// photometer has no tables of 8 bits.
    pub(crate) fn short_forms(&self, [r, g, b]: [&[u8]; 3], out: &mut [i16]) -> bool {
        let Some([wr, wg, wb]) = self.weighted8.as_deref() else {
            return false;
        };
        for (((&r, &g), &b), out) in r.iter().zip(g).zip(b).zip(out) {
            let sum = wr[usize::from(r)] + wg[usize::from(g)] + wb[usize::from(b)];
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a weighted mean of three u32 values with weights summing to 65,536 fits u32"
            )]
            let light = (sum >> FRACTION_BITS) as u32;
            *out = to_q_u32(light);
        }
        true
    }

    /// Whether this photometer supports the fast 8-bit own-primaries band path.
    pub(crate) fn has_fast_own_8(&self) -> bool {
        self.weighted8.is_some() && self.table.len() == 256
    }

    /// Accumulates luminance, own-primaries saturated-red, and `16×16` block extrema for a
    /// sub-strip of rows inside a 16-row band. `block_row` must be pre-initialized by the caller.
    /// When `changed_mask`, `prev_lum`, and `prev_red` are provided on a 64-pixel-aligned width,
    /// unchanged 64-pixel blocks copy their prior luminance and red flags without table gathers.
    /// Returns `(strip_max_luminance, strip_any_saturated_red)`.
    #[inline(never)]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a weighted mean of three u32 values with weights summing to 65,536 fits u32"
    )]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "sub-strip inputs, outputs, block accumulator and optional prior-frame reuse"
    )]
    pub(crate) fn measure_strip_own_8_with_blocks(
        &self,
        codes: &[[u8; 3]],
        luminance: &mut [u32],
        saturated_red: &mut [bool],
        width: usize,
        block_row: &mut [(u32, u32)],
        prev_lum: Option<&[u32]>,
        prev_red: Option<&[bool]>,
        changed_mask: Option<&[u64]>,
    ) -> Option<(u32, bool, bool)> {
        let [wr, wg, wb] = self.weighted8.as_deref()?;
        let max_gb_excl = self.max_gb_excl_red8.as_deref()?;
        let table: &[u32; 256] = self.table.as_slice().try_into().ok()?;
        let mut strip_max = 0_u32;
        let mut any_red = false;
        let mut same_lum = prev_lum.is_some();
        if let (Some(pl), Some(pr), Some(masks)) = (prev_lum, prev_red, changed_mask)
            && width.is_multiple_of(64)
            && crate::bands::BAND_ROWS == 16
        {
            let mut blk_idx = 0_usize;
            for ((((code_row, lum_row), red_row), pl_row), pr_row) in codes
                .chunks_exact(width)
                .zip(luminance.chunks_exact_mut(width))
                .zip(saturated_red.chunks_exact_mut(width))
                .zip(pl.chunks_exact(width))
                .zip(pr.chunks_exact(width))
            {
                for (((((b4, code64), lum64), red64), pl64), pr64) in block_row
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(code_row.as_chunks::<64>().0)
                    .zip(lum_row.as_chunks_mut::<64>().0)
                    .zip(red_row.as_chunks_mut::<64>().0)
                    .zip(pl_row.as_chunks::<64>().0)
                    .zip(pr_row.as_chunks::<64>().0)
                {
                    if masks[blk_idx] == 0 {
                        lum64.copy_from_slice(pl64);
                        red64.copy_from_slice(pr64);
                        for (slot, lum16) in b4.iter_mut().zip(lum64.as_chunks::<16>().0) {
                            let mut blo = slot.0;
                            let mut bhi = slot.1;
                            for &l in lum16 {
                                blo = blo.min(l);
                                bhi = bhi.max(l);
                            }
                            strip_max = strip_max.max(bhi);
                            *slot = (blo, bhi);
                        }
                        any_red |= red64.iter().any(|&r| r);
                    } else {
                        for ((slot, code16), (lum16, red16)) in
                            b4.iter_mut().zip(code64.as_chunks::<16>().0).zip(
                                lum64
                                    .as_chunks_mut::<16>()
                                    .0
                                    .iter_mut()
                                    .zip(red64.as_chunks_mut::<16>().0),
                            )
                        {
                            let mut blo = slot.0;
                            let mut bhi = slot.1;
                            for ((&[r, g, b], lum), red) in
                                code16.iter().zip(lum16.iter_mut()).zip(red16.iter_mut())
                            {
                                let l =
                                    ((wr[usize::from(r)] + wg[usize::from(g)] + wb[usize::from(b)])
                                        >> FRACTION_BITS)
                                        as u32;
                                *lum = l;
                                blo = blo.min(l);
                                bhi = bhi.max(l);
                                let is_red = if g.max(b) < max_gb_excl[usize::from(r)] {
                                    let rl = u64::from(table[usize::from(r)]);
                                    let gl = u64::from(table[usize::from(g)]);
                                    let bl = u64::from(table[usize::from(b)]);
                                    rl > 0 && rl >= ((gl + bl) << 2)
                                } else {
                                    false
                                };
                                *red = is_red;
                                any_red |= is_red;
                            }
                            strip_max = strip_max.max(bhi);
                            *slot = (blo, bhi);
                        }
                        if same_lum && lum64 != pl64 {
                            same_lum = false;
                        }
                    }
                    blk_idx += 1;
                }
            }
            return Some((strip_max, any_red, same_lum));
        }
        for ((code_row, lum_row), red_row) in codes
            .chunks_exact(width)
            .zip(luminance.chunks_exact_mut(width))
            .zip(saturated_red.chunks_exact_mut(width))
        {
            for ((block_slot, code_chunk), (lum_chunk, red_chunk)) in block_row
                .iter_mut()
                .zip(code_row.chunks(crate::bands::BAND_ROWS))
                .zip(
                    lum_row
                        .chunks_mut(crate::bands::BAND_ROWS)
                        .zip(red_row.chunks_mut(crate::bands::BAND_ROWS)),
                )
            {
                let mut blo = block_slot.0;
                let mut bhi = block_slot.1;
                for ((&[r, g, b], lum), red) in code_chunk
                    .iter()
                    .zip(lum_chunk.iter_mut())
                    .zip(red_chunk.iter_mut())
                {
                    let l = ((wr[usize::from(r)] + wg[usize::from(g)] + wb[usize::from(b)])
                        >> FRACTION_BITS) as u32;
                    *lum = l;
                    blo = blo.min(l);
                    bhi = bhi.max(l);
                    let is_red = if g.max(b) < max_gb_excl[usize::from(r)] {
                        let rl = u64::from(table[usize::from(r)]);
                        let gl = u64::from(table[usize::from(g)]);
                        let bl = u64::from(table[usize::from(b)]);
                        rl > 0 && rl >= ((gl + bl) << 2)
                    } else {
                        false
                    };
                    *red = is_red;
                    any_red |= is_red;
                }
                strip_max = strip_max.max(bhi);
                *block_slot = (blo, bhi);
            }
        }
        if same_lum && let Some(pl) = prev_lum {
            same_lum = luminance == pl;
        }
        Some((strip_max, any_red, same_lum))
    }

    /// Returns `true` when every 8-bit R'G'B' triple that is saturated red under `self`
    /// (own-primaries test) is also saturated red under `superset`.
    ///
    /// Both tables must be 256-entry monotonically non-decreasing 8-bit tables; the check
    /// runs in O(256^2) two-pointer steps (~20 µs) once at setup time.
    #[expect(
        clippy::similar_names,
        reason = "sub_t/sup_t and sub_r/sup_r pair subset and superset tables"
    )]
    pub(crate) fn red_is_subset_of(&self, superset: &Self) -> bool {
        let Ok(sub_t) = <&[u32; 256]>::try_from(self.table.as_slice()) else {
            return false;
        };
        let Ok(sup_t) = <&[u32; 256]>::try_from(superset.table.as_slice()) else {
            return false;
        };
        if !sub_t.is_sorted() || !sup_t.is_sorted() {
            return false;
        }
        for r in 0..256_usize {
            let sub_r = u64::from(sub_t[r]);
            if sub_r == 0 {
                continue;
            }
            let sup_r = u64::from(sup_t[r]);
            let mut b = 256_usize;
            for g in 0..256_usize {
                let sub_g = u64::from(sub_t[g]);
                while b > 0 && sub_r < ((sub_g + u64::from(sub_t[b - 1])) << 2) {
                    b -= 1;
                }
                if b == 0 {
                    break;
                }
                let max_b = b - 1;
                let sup_other = u64::from(sup_t[g]) + u64::from(sup_t[max_b]);
                if sup_r == 0 || sup_r < (sup_other << 2) {
                    return false;
                }
            }
        }
        true
    }
}

/// Above every luminance whose 16-bit form [`to_q_u32`] holds: 255 cd/m2. The readers of the
/// 16-bit form check the same bound.
pub(crate) const SHORT_FORM_BOUND: u32 = 255 << 16;

#[repr(align(16))]
#[derive(Clone, Copy)]
struct DualWeight([u64; 2]);

/// Interleaved 16-byte-aligned `[u64; 2]` per-channel luminance weight tables for two 8-bit SDR
/// photometers, enabling simultaneous baseline-SSE2 `movdqa` + `paddq` + `psrlq` evaluation with
/// 3 table pointers instead of 6.
///
/// When `has_packed_max_gb` is `true` (all 8-bit SDR models, where `wr + wg + wb < 2^46 << 2^56`),
/// bits `56..63` of `wr[r].0[0]` and `wr[r].0[1]` carry `max_gb_excl_red8[r]` for photometers `a`
/// and `b`. Shifting right by `FRACTION_BITS = 16` moves bits `56..63` to `40..47`, which
/// `as u32` truncates for free, eliminating the 4th/5th `max_gb` LUT loads on every pixel.
pub(crate) struct DualPhotoTables {
    wr: [DualWeight; 256],
    wg: [DualWeight; 256],
    wb: [DualWeight; 256],
    has_packed_max_gb: bool,
    has_red_175x_prefilter: bool,
    /// Whether every luminance is below [`SHORT_FORM_BOUND`].
    short_form_fits: bool,
}

impl DualPhotoTables {
    pub(crate) fn new(a: &Photometer, b: &Photometer) -> Option<Self> {
        let [wra, wga, wba] = a.weighted8.as_deref()?;
        let [wrb, wgb, wbb] = b.weighted8.as_deref()?;
        let max_gb_a = a.max_gb_excl_red8.as_deref();
        let max_gb_b = b.max_gb_excl_red8.as_deref();
        let max_a = wra[255].saturating_add(wga[255]).saturating_add(wba[255]);
        let max_b = wrb[255].saturating_add(wgb[255]).saturating_add(wbb[255]);
        let highest = |tables: [&[u64; 256]; 3]| {
            tables.iter().fold(0_u64, |sum, table| {
                sum.saturating_add(table.iter().copied().max().unwrap_or(0))
            })
        };
        let short_form_fits = highest([wra, wga, wba]).max(highest([wrb, wgb, wbb]))
            >> FRACTION_BITS
            < u64::from(SHORT_FORM_BOUND);
        let has_packed_max_gb = max_a < (1_u64 << 56)
            && max_b < (1_u64 << 56)
            && max_gb_a.is_some()
            && max_gb_b.is_some();
        // Self-certify across all 65,536 (r, gb) pairs whether the SSE2 1.75x red pre-filter
        // `r16 > gb16 + (gb16 >> 1) + (gb16 >> 2)` (with `x16 = x.saturating_sub(16)`) is a
        // sound superset of saturated red under BOTH photometers `a` and `b`.
        let has_red_175x_prefilter = match (max_gb_a, max_gb_b) {
            (Some(ga), Some(gb_lim)) => (0..=255_u8).all(|r| {
                let lim = ga[usize::from(r)].max(gb_lim[usize::from(r)]);
                let r16 = r.saturating_sub(16);
                (0..lim).all(|gb| {
                    let gb16 = gb.saturating_sub(16);
                    r16 > gb16.saturating_add(gb16 >> 1).saturating_add(gb16 >> 2)
                })
            }),
            _ => false,
        };
        Some(Self {
            wr: core::array::from_fn(|i| {
                let (ma, mb) =
                    if let (true, Some(ga), Some(gb)) = (has_packed_max_gb, max_gb_a, max_gb_b) {
                        (u64::from(ga[i]) << 56, u64::from(gb[i]) << 56)
                    } else {
                        (0, 0)
                    };
                DualWeight([wra[i] | ma, wrb[i] | mb])
            }),
            wg: core::array::from_fn(|i| DualWeight([wga[i], wgb[i]])),
            wb: core::array::from_fn(|i| DualWeight([wba[i], wbb[i]])),
            has_packed_max_gb,
            has_red_175x_prefilter,
            short_form_fits,
        })
    }
}

/// The 16-bit forms ([`to_q_u32`]) of the luminance of 8 pixels under two photometers, as
/// [`short_form_8_plain`] returns them, with named vector instructions.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn short_form_8_wide(
    [wr, wg, wb]: [&[DualWeight; 256]; 3],
    [r8, g8, b8]: [&[u8; 8]; 3],
    [a8, b8_out]: [&mut [i16; 8]; 2],
) {
    use bytemuck::cast;
    use wide::{i16x8, i32x4, u32x4, u64x2};

    // The shift leaves the limits of red in the upper half of each sum.
    let sum = |k: usize| -> u32x4 {
        let r = u64x2::from(wr[usize::from(r8[k])].0);
        let g = u64x2::from(wg[usize::from(g8[k])].0);
        let b = u64x2::from(wb[usize::from(b8[k])].0);
        cast((r + g + b) >> (FRACTION_BITS + 8))
    };
    let lower_halves = |a: u32x4, b: u32x4| -> i32x4 {
        let (a, b): (u64x2, u64x2) = (cast(a), cast(b));
        cast(a.interleave_low(b))
    };
    let mut shifted = [[i32x4::ZERO; 2]; 2];
    for four in 0..2 {
        let k = four * 4;
        let [s0, s1, s2, s3] = [sum(k), sum(k + 1), sum(k + 2), sum(k + 3)];
        let a = lower_halves(s0.interleave_low(s1), s2.interleave_low(s3));
        let b = lower_halves(s0.interleave_high(s1), s2.interleave_high(s3));
        shifted[0][four] = a - i32x4::splat(32767);
        shifted[1][four] = b - i32x4::splat(32767);
    }
    *a8 = i16x8::from_i32x8_saturate(cast(shifted[0])).to_array();
    *b8_out = i16x8::from_i32x8_saturate(cast(shifted[1])).to_array();
}

/// The 16-bit forms ([`to_q_u32`]) of the luminance of up to 8 pixels under two photometers. Every
/// luminance has to be below [`SHORT_FORM_BOUND`].
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "the innermost loop; the cast drops the limits of red"
)]
fn short_form_8_plain(
    [wr, wg, wb]: [&[DualWeight; 256]; 3],
    [r, g, b]: [&[u8]; 3],
    [a_out, b_out]: [&mut [i16]; 2],
) {
    for (((&r, &g), &b), (a_out, b_out)) in r
        .iter()
        .zip(g)
        .zip(b)
        .zip(a_out.iter_mut().zip(b_out.iter_mut()))
    {
        let r = wr[usize::from(r)].0;
        let g = wg[usize::from(g)].0;
        let b = wb[usize::from(b)].0;
        *a_out = to_q_u32(((r[0] + g[0] + b[0]) >> FRACTION_BITS) as u32);
        *b_out = to_q_u32(((r[1] + g[1] + b[1]) >> FRACTION_BITS) as u32);
    }
}

impl DualPhotoTables {
    /// Whether the 16-bit form holds the luminance of every pixel under both photometers.
    pub(crate) const fn short_form_fits(&self) -> bool {
        self.short_form_fits
    }

    /// Writes the 16-bit forms of the luminance of a row of pixels under both photometers: the
    /// planes that the pattern check scans. Only for tables whose [`Self::short_form_fits`].
    pub(crate) fn short_forms(&self, rgb: [&[u8]; 3], out: [&mut [i16]; 2]) {
        let weights = [&self.wr, &self.wg, &self.wb];
        let [r, g, b] = rgb;
        let [a_out, b_out] = out;
        let (r8, r) = r.as_chunks::<8>();
        let (g8, g) = g.as_chunks::<8>();
        let (b8, b) = b.as_chunks::<8>();
        let (a_out8, a_out) = a_out.as_chunks_mut::<8>();
        let (b_out8, b_out) = b_out.as_chunks_mut::<8>();
        for (((r, g), b), (a_out, b_out)) in
            r8.iter().zip(g8).zip(b8).zip(a_out8.iter_mut().zip(b_out8))
        {
            #[cfg(target_arch = "x86_64")]
            short_form_8_wide(weights, [r, g, b], [a_out, b_out]);
            #[cfg(not(target_arch = "x86_64"))]
            short_form_8_plain(weights, [r, g, b], [a_out, b_out]);
        }
        short_form_8_plain(weights, [r, g, b], [a_out, b_out]);
    }
}

#[inline(always)]
#[expect(clippy::inline_always, reason = "hot 16-pixel fused quantization")]
#[expect(
    clippy::cast_possible_truncation,
    reason = "matches crate::pattern::scan_q::to_q bit-for-bit"
)]
const fn to_q_u32(v: u32) -> i16 {
    ((v >> 8).cast_signed() - 32767) as i16
}

/// Copies 16 luminance values from `src` to `dst` while updating the block `(min, max)`
/// envelope using signed `i32` 4-wide SSE2 `pcmpgtd` reductions (eliminating `memcpy` + reload).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot fused 16-pixel copy and min/max reduction"
)]
fn copy_and_minmax_16(src: &[u32], dst: &mut [u32], slot: &mut (u32, u32)) -> (u32, u32) {
    let s: &[u32; 16] = src[..16].try_into().expect("16-pixel sub-block");
    let d: &mut [u32; 16] = (&mut dst[..16]).try_into().expect("16-pixel sub-block");
    let mut lo4 = [i32::MAX; 4];
    let mut hi4 = [0_i32; 4];
    for g in 0..4 {
        let base = g * 4;
        for k in 0..4 {
            let v = s[base + k];
            d[base + k] = v;
            let vi = v.cast_signed();
            lo4[k] = lo4[k].min(vi);
            hi4[k] = hi4[k].max(vi);
        }
    }
    let clo = lo4[0].min(lo4[1]).min(lo4[2].min(lo4[3])).cast_unsigned();
    let chi = hi4[0].max(hi4[1]).max(hi4[2].max(hi4[3])).cast_unsigned();
    slot.0 = slot.0.min(clo);
    slot.1 = slot.1.max(chi);
    (clo, chi)
}

/// Copies 16 luminance values from `src` to `dst`, writes quantized `i16` values into `dst_q`,
/// and updates the block `(min, max)` envelope in a single L1-hot pass.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot fused 16-pixel copy, min/max, and quantization"
)]
fn copy_minmax_and_quantize_16(
    src: &[u32],
    dst: &mut [u32],
    dst_q: &mut [i16],
    slot: &mut (u32, u32),
) -> (u32, u32) {
    let s: &[u32; 16] = src[..16].try_into().expect("16-pixel sub-block");
    let d: &mut [u32; 16] = (&mut dst[..16]).try_into().expect("16-pixel sub-block");
    let dq: &mut [i16; 16] = (&mut dst_q[..16]).try_into().expect("16-pixel sub-block");
    let mut lo4 = [i32::MAX; 4];
    let mut hi4 = [0_i32; 4];
    for half in 0..2 {
        let h = half * 8;
        let mut q8 = [0_i16; 8];
        for g in 0..2 {
            let base = h + g * 4;
            for k in 0..4 {
                let v = s[base + k];
                d[base + k] = v;
                q8[g * 4 + k] = to_q_u32(v);
                let vi = v.cast_signed();
                lo4[k] = lo4[k].min(vi);
                hi4[k] = hi4[k].max(vi);
            }
        }
        dq[h..h + 8].copy_from_slice(&q8);
    }
    let clo = lo4[0].min(lo4[1]).min(lo4[2].min(lo4[3])).cast_unsigned();
    let chi = hi4[0].max(hi4[1]).max(hi4[2].max(hi4[3])).cast_unsigned();
    slot.0 = slot.0.min(clo);
    slot.1 = slot.1.max(chi);
    (clo, chi)
}

/// Updates a 16-pixel block `(min, max)` luminance envelope using signed `i32` min/max
/// (valid because SDR luminance `<= 1 << 30 < i32::MAX`), enabling baseline-SSE2 4-wide
/// `pcmpgtd` auto-vectorization. Returns `(chunk_min, chunk_max)`.
#[inline(always)]
#[expect(clippy::inline_always, reason = "hot 16-pixel block min/max reduction")]
fn update_block_minmax_16(vals: &[u32], slot: &mut (u32, u32)) -> (u32, u32) {
    let chunk: &[u32; 16] = vals[..16].try_into().expect("16-pixel sub-block");
    let mut lo4 = [i32::MAX; 4];
    let mut hi4 = [0_i32; 4];
    for g in 0..4 {
        let base = g * 4;
        for k in 0..4 {
            let v = chunk[base + k].cast_signed();
            lo4[k] = lo4[k].min(v);
            hi4[k] = hi4[k].max(v);
        }
    }
    let clo = lo4[0].min(lo4[1]).min(lo4[2].min(lo4[3])).cast_unsigned();
    let chi = hi4[0].max(hi4[1]).max(hi4[2].max(hi4[3])).cast_unsigned();
    slot.0 = slot.0.min(clo);
    slot.1 = slot.1.max(chi);
    (clo, chi)
}

/// Updates a 16-pixel block `(min, max)` luminance envelope and writes quantized `i16` values
/// into `dst_q` from the same 4-wide SSE2 loads. Returns `(chunk_min, chunk_max)`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot fused 16-pixel block min/max and quantization"
)]
fn update_block_minmax_and_quantize_16(
    vals: &[u32],
    dst_q: &mut [i16],
    slot: &mut (u32, u32),
) -> (u32, u32) {
    let chunk: &[u32; 16] = vals[..16].try_into().expect("16-pixel sub-block");
    let dq: &mut [i16; 16] = (&mut dst_q[..16]).try_into().expect("16-pixel sub-block");
    let mut lo4 = [i32::MAX; 4];
    let mut hi4 = [0_i32; 4];
    for half in 0..2 {
        let h = half * 8;
        let mut q8 = [0_i16; 8];
        for g in 0..2 {
            let base = h + g * 4;
            for k in 0..4 {
                let v = chunk[base + k];
                q8[g * 4 + k] = to_q_u32(v);
                let vi = v.cast_signed();
                lo4[k] = lo4[k].min(vi);
                hi4[k] = hi4[k].max(vi);
            }
        }
        dq[h..h + 8].copy_from_slice(&q8);
    }
    let clo = lo4[0].min(lo4[1]).min(lo4[2].min(lo4[3])).cast_unsigned();
    let chi = hi4[0].max(hi4[1]).max(hi4[2].max(hi4[3])).cast_unsigned();
    slot.0 = slot.0.min(clo);
    slot.1 = slot.1.max(chi);
    (clo, chi)
}

#[cold]
#[inline(never)]
fn update_cutoff_16_slow(vals: &[u32], cutoff: u32, best: u32, min_slot: &mut u32) {
    let chunk: &[u32; 16] = vals[..16].try_into().expect("16-pixel sub-block");
    let c_i = cutoff.cast_signed();
    let mut acc = [
        best.min(i32::MAX as u32).cast_signed(),
        i32::MAX,
        i32::MAX,
        i32::MAX,
    ];
    for g in 0..4 {
        let base = g * 4;
        for k in 0..4 {
            let v = chunk[base + k].cast_signed();
            let cand = if v >= c_i { v } else { i32::MAX };
            acc[k] = acc[k].min(cand);
        }
    }
    let res = acc[0].min(acc[1]).min(acc[2].min(acc[3])).cast_unsigned();
    if res < best {
        *min_slot = res;
    }
}

/// Updates per-cutoff minimum luminance `>= cutoff` over one 16-pixel sub-block whose exact
/// `(clo, chi)` envelope is already in registers.
#[inline(always)]
#[expect(clippy::inline_always, reason = "L1-hot 16-pixel cutoff_min filter")]
fn update_cutoffs_16(vals: &[u32], clo: u32, chi: u32, cutoffs: &[u32], mins: &mut [u32]) {
    for (ci, &cutoff) in cutoffs.iter().enumerate() {
        let best = mins[ci];
        if chi >= cutoff && best > cutoff {
            if clo >= cutoff {
                if clo < best {
                    mins[ci] = clo;
                }
            } else {
                update_cutoff_16_slow(vals, cutoff, best, &mut mins[ci]);
            }
        }
    }
}

/// Widens each range of `ranges`, the lowest and the highest luminance of a block, by the range at the
/// same place of `by`. A longer one of the two keeps what it has beyond the other.
#[inline]
pub(crate) fn widen_ranges(ranges: &mut [(u32, u32)], by: &[(u32, u32)]) {
    #[cfg(target_arch = "x86_64")]
    if let Some(avx2) = crate::simd::avx2() {
        avx2::widen_ranges(avx2, ranges, by);
        return;
    }
    widen_ranges_plain(ranges, by);
}

/// [`widen_ranges`] for every processor.
#[inline]
fn widen_ranges_plain(ranges: &mut [(u32, u32)], by: &[(u32, u32)]) {
    for ((low, high), &(by_low, by_high)) in ranges.iter_mut().zip(by) {
        *low = (*low).min(by_low);
        *high = (*high).max(by_high);
    }
}

/// Whether the highest luminance of every range is below `limit`.
#[inline]
pub(crate) fn all_ranges_below(ranges: &[(u32, u32)], limit: u32) -> bool {
    #[cfg(target_arch = "x86_64")]
    if let Some(avx2) = crate::simd::avx2() {
        return avx2::all_ranges_below(avx2, ranges, limit);
    }
    all_ranges_below_plain(ranges, limit)
}

/// [`all_ranges_below`] for every processor.
#[inline]
fn all_ranges_below_plain(ranges: &[(u32, u32)], limit: u32) -> bool {
    ranges.iter().all(|&(_, highest)| highest < limit)
}

/// Updates per-cutoff minimum luminance `>= cutoff` across a slice using 4-wide signed `i32`
/// SSE2 min reductions (valid because SDR luminance `<= 1 << 30 < i32::MAX`).
#[inline(never)]
pub(crate) fn update_cutoff_mins_sse2(vals: &[u32], cutoffs: &[u32], mins: &mut [u32]) {
    for (ci, &cutoff) in cutoffs.iter().enumerate() {
        let best = mins[ci];
        if best <= cutoff {
            continue;
        }
        let c_i = cutoff.cast_signed();
        let mut acc = [
            best.min(i32::MAX as u32).cast_signed(),
            i32::MAX,
            i32::MAX,
            i32::MAX,
        ];
        let (chunks, tail) = vals.as_chunks::<4>();
        for chunk in chunks {
            for k in 0..4 {
                let v = chunk[k].cast_signed();
                let cand = if v >= c_i { v } else { i32::MAX };
                acc[k] = acc[k].min(cand);
            }
        }
        let mut res = acc[0].min(acc[1]).min(acc[2].min(acc[3])).cast_unsigned();
        for &l in tail {
            if l >= cutoff && l < res {
                res = l;
            }
        }
        if res < best {
            mins[ci] = res;
        }
    }
}

#[inline]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::similar_names,
    clippy::verbose_bit_mask,
    clippy::needless_range_loop,
    reason = "const-specialized dual-photometry strip inner loop eliminates runtime red-subset branch"
)]
fn measure_strip_dual_own_8_inner<const B_SUBSET: bool>(
    wr: &[DualWeight; 256],
    wg: &[DualWeight; 256],
    wb: &[DualWeight; 256],
    max_gb_a: &[u8],
    max_gb_b: &[u8],
    table_a: &[u32; 256],
    table_b: &[u32; 256],
    codes: &[[u8; 3]],
    width: usize,
    masks: &[u64],
    lum_a: &mut [u32],
    red_a: &mut [bool],
    block_row_a: &mut [(u32, u32)],
    pla: &[u32],
    pra: &[bool],
    prev_any_red_a: bool,
    lum_b: &mut [u32],
    red_b: &mut [bool],
    block_row_b: &mut [(u32, u32)],
    plb: &[u32],
    prb: &[bool],
    prev_any_red_b: bool,
    cutoffs_a: &[u32],
    mins_a: &mut [u32],
    cutoffs_b: &[u32],
    mins_b: &mut [u32],
) -> [(u32, bool, bool); 2] {
    let mut max_a = 0_u32;
    let mut max_b = 0_u32;
    let mut any_red_a = false;
    let mut any_red_b = false;
    let mut same_lum_a = true;
    let mut same_lum_b = true;
    let mut blk_idx = 0_usize;
    for (row_idx, code_row) in codes.chunks_exact(width).enumerate() {
        let r_off = row_idx * width;
        let la_row = &mut lum_a[r_off..r_off + width];
        let ra_row = &mut red_a[r_off..r_off + width];
        let pla_row = &pla[r_off..r_off + width];
        let pra_row = &pra[r_off..r_off + width];
        let lb_row = &mut lum_b[r_off..r_off + width];
        let rb_row = &mut red_b[r_off..r_off + width];
        let plb_row = &plb[r_off..r_off + width];
        let prb_row = &prb[r_off..r_off + width];
        for chunk_idx in 0..(width / 64) {
            let c_off = chunk_idx * 64;
            let b_off = chunk_idx * 4;
            let la64 = &mut la_row[c_off..c_off + 64];
            let ra64 = &mut ra_row[c_off..c_off + 64];
            let pla64 = &pla_row[c_off..c_off + 64];
            let pra64 = &pra_row[c_off..c_off + 64];
            let lb64 = &mut lb_row[c_off..c_off + 64];
            let rb64 = &mut rb_row[c_off..c_off + 64];
            let plb64 = &plb_row[c_off..c_off + 64];
            let prb64 = &prb_row[c_off..c_off + 64];
            let blk_mask = masks[blk_idx];
            if blk_mask == 0 {
                if prev_any_red_a {
                    ra64.copy_from_slice(pra64);
                    if !any_red_a {
                        any_red_a = ra64.iter().any(|&r| r);
                    }
                } else {
                    ra64.fill(false);
                }
                if prev_any_red_b {
                    rb64.copy_from_slice(prb64);
                    if !any_red_b {
                        any_red_b = rb64.iter().any(|&r| r);
                    }
                } else {
                    rb64.fill(false);
                }
                for sub in 0..4 {
                    let s_off = sub * 16;
                    let (clo_a, chi_a) = copy_and_minmax_16(
                        &pla64[s_off..s_off + 16],
                        &mut la64[s_off..s_off + 16],
                        &mut block_row_a[b_off + sub],
                    );
                    max_a = max_a.max(chi_a);
                    update_cutoffs_16(&pla64[s_off..s_off + 16], clo_a, chi_a, cutoffs_a, mins_a);
                    let (clo_b, chi_b) = copy_and_minmax_16(
                        &plb64[s_off..s_off + 16],
                        &mut lb64[s_off..s_off + 16],
                        &mut block_row_b[b_off + sub],
                    );
                    max_b = max_b.max(chi_b);
                    update_cutoffs_16(&plb64[s_off..s_off + 16], clo_b, chi_b, cutoffs_b, mins_b);
                }
            } else {
                let code64 = &code_row[c_off..c_off + 64];
                for sub in 0..4 {
                    let s_off = sub * 16;
                    if ((blk_mask >> (sub * 16)) & 0xFFFF) == 0 {
                        let (clo_a, chi_a) = copy_and_minmax_16(
                            &pla64[s_off..s_off + 16],
                            &mut la64[s_off..s_off + 16],
                            &mut block_row_a[b_off + sub],
                        );
                        max_a = max_a.max(chi_a);
                        update_cutoffs_16(
                            &pla64[s_off..s_off + 16],
                            clo_a,
                            chi_a,
                            cutoffs_a,
                            mins_a,
                        );
                        let (clo_b, chi_b) = copy_and_minmax_16(
                            &plb64[s_off..s_off + 16],
                            &mut lb64[s_off..s_off + 16],
                            &mut block_row_b[b_off + sub],
                        );
                        max_b = max_b.max(chi_b);
                        update_cutoffs_16(
                            &plb64[s_off..s_off + 16],
                            clo_b,
                            chi_b,
                            cutoffs_b,
                            mins_b,
                        );
                        if prev_any_red_a {
                            ra64[s_off..s_off + 16].copy_from_slice(&pra64[s_off..s_off + 16]);
                            if !any_red_a {
                                any_red_a = ra64[s_off..s_off + 16].iter().any(|&r| r);
                            }
                        } else {
                            ra64[s_off..s_off + 16].fill(false);
                        }
                        if prev_any_red_b {
                            rb64[s_off..s_off + 16].copy_from_slice(&prb64[s_off..s_off + 16]);
                            if !any_red_b {
                                any_red_b = rb64[s_off..s_off + 16].iter().any(|&r| r);
                            }
                        } else {
                            rb64[s_off..s_off + 16].fill(false);
                        }
                        continue;
                    }
                    {
                        let c16 = &code64[s_off..s_off + 16];
                        let la16 = &mut la64[s_off..s_off + 16];
                        let lb16 = &mut lb64[s_off..s_off + 16];
                        let mut any_ca = 0_u8;
                        let mut any_cb = 0_u8;
                        for k in 0..16 {
                            let [r, g, b] = c16[k];
                            let ru = usize::from(r);
                            let pr = wr[ru].0;
                            let pg = wg[usize::from(g)].0;
                            let pb = wb[usize::from(b)].0;
                            la16[k] = ((pr[0] + pg[0] + pb[0]) >> FRACTION_BITS) as u32;
                            lb16[k] = ((pr[1] + pg[1] + pb[1]) >> FRACTION_BITS) as u32;
                            let gb = g.max(b);
                            any_ca |= u8::from(gb < max_gb_a[ru]);
                            if !B_SUBSET {
                                any_cb |= u8::from(gb < max_gb_b[ru]);
                            }
                        }
                        if any_ca == 0 {
                            ra64[s_off..s_off + 16].fill(false);
                            if B_SUBSET {
                                rb64[s_off..s_off + 16].fill(false);
                            }
                        } else if B_SUBSET {
                            for k in 0..16 {
                                let p = s_off + k;
                                let [r, g, b] = c16[k];
                                let ru = usize::from(r);
                                if g.max(b) < max_gb_a[ru] {
                                    let rl = u64::from(table_a[ru]);
                                    let gl = u64::from(table_a[usize::from(g)]);
                                    let bl = u64::from(table_a[usize::from(b)]);
                                    let is_ra = rl > 0 && rl >= ((gl + bl) << 2);
                                    ra64[p] = is_ra;
                                    any_red_a |= is_ra;
                                    let is_rb = if is_ra && g.max(b) < max_gb_b[ru] {
                                        let rl_b = u64::from(table_b[ru]);
                                        let gl_b = u64::from(table_b[usize::from(g)]);
                                        let bl_b = u64::from(table_b[usize::from(b)]);
                                        rl_b > 0 && rl_b >= ((gl_b + bl_b) << 2)
                                    } else {
                                        false
                                    };
                                    rb64[p] = is_rb;
                                    any_red_b |= is_rb;
                                } else {
                                    ra64[p] = false;
                                    rb64[p] = false;
                                }
                            }
                        } else {
                            for k in 0..16 {
                                let p = s_off + k;
                                let [r, g, b] = c16[k];
                                let ru = usize::from(r);
                                let is_ra = if g.max(b) < max_gb_a[ru] {
                                    let rl = u64::from(table_a[ru]);
                                    let gl = u64::from(table_a[usize::from(g)]);
                                    let bl = u64::from(table_a[usize::from(b)]);
                                    rl > 0 && rl >= ((gl + bl) << 2)
                                } else {
                                    false
                                };
                                ra64[p] = is_ra;
                                any_red_a |= is_ra;
                            }
                        }
                        if !B_SUBSET {
                            if any_cb == 0 {
                                rb64[s_off..s_off + 16].fill(false);
                            } else {
                                for k in 0..16 {
                                    let p = s_off + k;
                                    let [r, g, b] = c16[k];
                                    let ru = usize::from(r);
                                    let is_rb = if g.max(b) < max_gb_b[ru] {
                                        let rl = u64::from(table_b[ru]);
                                        let gl = u64::from(table_b[usize::from(g)]);
                                        let bl = u64::from(table_b[usize::from(b)]);
                                        rl > 0 && rl >= ((gl + bl) << 2)
                                    } else {
                                        false
                                    };
                                    rb64[p] = is_rb;
                                    any_red_b |= is_rb;
                                }
                            }
                        }
                    }
                    let (clo_a, chi_a) = update_block_minmax_16(
                        &la64[s_off..s_off + 16],
                        &mut block_row_a[b_off + sub],
                    );
                    max_a = max_a.max(chi_a);
                    update_cutoffs_16(&la64[s_off..s_off + 16], clo_a, chi_a, cutoffs_a, mins_a);
                    let (clo_b, chi_b) = update_block_minmax_16(
                        &lb64[s_off..s_off + 16],
                        &mut block_row_b[b_off + sub],
                    );
                    max_b = max_b.max(chi_b);
                    update_cutoffs_16(&lb64[s_off..s_off + 16], clo_b, chi_b, cutoffs_b, mins_b);
                }
                if same_lum_a && la64 != pla64 {
                    same_lum_a = false;
                }
                if same_lum_b && lb64 != plb64 {
                    same_lum_b = false;
                }
            }
            blk_idx += 1;
        }
    }
    [
        (max_a, any_red_a, same_lum_a),
        (max_b, any_red_b, same_lum_b),
    ]
}

/// The luminance of 16 pixels under two photometers, 0 being the first of the two.
struct Measured16 {
    /// The lowest and the highest luminance.
    ranges: [(u32, u32); 2],
    /// The pixels whose red is high enough beside green and blue to be saturated.
    candidates: [u16; 2],
}

/// The higher one of green and blue of 16 pixels, and per photometer and red value the lowest one
/// that rules saturated red out. Without the second part, the weights of red hold it in their
/// highest 8 bits.
type RedLimits<'a> = (&'a [u8; 16], Option<(&'a [u8], &'a [u8])>);

#[cfg(not(target_arch = "x86_64"))]
use measure_16_plain as measure_16;
#[cfg(target_arch = "x86_64")]
use measure_16_wide as measure_16;

/// Writes the luminance of 16 pixels and its 16-bit form under two photometers. `red` is `None`
/// where no pixel can be saturated red, and with `B_SUBSET` the second photometer gets no
/// candidates, because its saturated red is a part of that of the first.
///
/// Every luminance has to be below [`SHORT_FORM_BOUND`]. x86-64 uses [`measure_16_wide`] instead,
/// which a test compares with this one.
#[cfg(any(test, not(target_arch = "x86_64")))]
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::similar_names,
    clippy::cast_possible_truncation,
    reason = "the innermost loop; a sum shifted right fits 32 bits below the limits of red"
)]
fn measure_16_plain<const B_SUBSET: bool>(
    [wr, wg, wb]: [&[DualWeight; 256]; 3],
    [r16, g16, b16]: [&[u8; 16]; 3],
    red: Option<RedLimits<'_>>,
    [la16, lb16]: [&mut [u32; 16]; 2],
    [lqa16, lqb16]: [&mut [i16; 16]; 2],
) -> Measured16 {
    let finish = |la16: &[u32; 16],
                  lb16: &[u32; 16],
                  lqa16: &mut [i16; 16],
                  lqb16: &mut [i16; 16],
                  candidates| {
        let mut all = (u32::MAX, 0);
        let a = update_block_minmax_and_quantize_16(la16, lqa16, &mut all);
        let b = update_block_minmax_and_quantize_16(lb16, lqb16, &mut all);
        Measured16 {
            ranges: [a, b],
            candidates,
        }
    };
    let mut cand_a = 0_u16;
    let mut cand_b = 0_u16;
    let Some((gb16, limits)) = red else {
        for k in 0..16 {
            let pr = wr[usize::from(r16[k])].0;
            let pg = wg[usize::from(g16[k])].0;
            let pb = wb[usize::from(b16[k])].0;
            la16[k] = ((pr[0] + pg[0] + pb[0]) >> FRACTION_BITS) as u32;
            lb16[k] = ((pr[1] + pg[1] + pb[1]) >> FRACTION_BITS) as u32;
        }
        return finish(la16, lb16, lqa16, lqb16, [0; 2]);
    };
    if let Some((max_gb_a, max_gb_b)) = limits {
        for k in 0..16 {
            let ru = usize::from(r16[k]);
            let pr = wr[ru].0;
            let pg = wg[usize::from(g16[k])].0;
            let pb = wb[usize::from(b16[k])].0;
            la16[k] = ((pr[0] + pg[0] + pb[0]) >> FRACTION_BITS) as u32;
            lb16[k] = ((pr[1] + pg[1] + pb[1]) >> FRACTION_BITS) as u32;
            let gb = gb16[k];
            cand_a |= u16::from(gb < max_gb_a[ru]) << k;
            if !B_SUBSET {
                cand_b |= u16::from(gb < max_gb_b[ru]) << k;
            }
        }
    } else {
        for k in 0..16 {
            let pr = wr[usize::from(r16[k])].0;
            let pg = wg[usize::from(g16[k])].0;
            let pb = wb[usize::from(b16[k])].0;
            la16[k] = ((pr[0] + pg[0] + pb[0]) >> FRACTION_BITS) as u32;
            lb16[k] = ((pr[1] + pg[1] + pb[1]) >> FRACTION_BITS) as u32;
            let gb = gb16[k];
            cand_a |= u16::from(gb < (pr[0] >> 56) as u8) << k;
            if !B_SUBSET {
                cand_b |= u16::from(gb < (pr[1] >> 56) as u8) << k;
            }
        }
    }
    finish(la16, lb16, lqa16, lqb16, [cand_a, cand_b])
}

/// Does the work of [`measure_16_plain`] with named vector instructions, in about two thirds of the
/// time. See docs/adr/0681-explicit-vector-instructions-come-from-the-crate-wide.md
#[cfg(target_arch = "x86_64")]
#[inline(always)]
#[expect(
    clippy::similar_names,
    reason = "a and b are the first and the second photometer"
)]
fn measure_16_wide<const B_SUBSET: bool>(
    [wr, wg, wb]: [&[DualWeight; 256]; 3],
    [r16, g16, b16]: [&[u8; 16]; 3],
    red: Option<RedLimits<'_>>,
    [la16, lb16]: [&mut [u32; 16]; 2],
    [lqa16, lqb16]: [&mut [i16; 16]; 2],
) -> Measured16 {
    use bytemuck::cast;
    use wide::{f32x4, i16x8, i32x4, u32x4, u64x2};

    // SSE2 has no minimum of 32-bit integers, but one of floats. The bits of a positive float have
    // the order of the floats, and with this added a luminance is the bits of a normal one. Every
    // luminance is below `SHORT_FORM_BOUND`, so the sum carries nothing into the sign, and
    // packing to 16 bits, which would hold a higher value at the limit, changes none.
    const ORDER: u32 = 1 << 30;

    let sum = |k: usize| -> u32x4 {
        let r = u64x2::from(wr[usize::from(r16[k])].0);
        let g = u64x2::from(wg[usize::from(g16[k])].0);
        let b = u64x2::from(wb[usize::from(b16[k])].0);
        cast((r + g + b) >> FRACTION_BITS)
    };
    let lower_halves = |a: u32x4, b: u32x4| -> u32x4 {
        let (a, b): (u64x2, u64x2) = (cast(a), cast(b));
        cast(a.interleave_low(b))
    };
    let upper_half = |v: f32x4| -> f32x4 {
        let v: u64x2 = cast(v);
        cast(v.interleave_high(v))
    };

    let mut lowest: [f32x4; 2] = [cast(u32x4::splat(f32::MAX.to_bits())); 2];
    let mut highest = [f32x4::ZERO; 2];
    let light = [la16.as_chunks_mut::<4>().0, lb16.as_chunks_mut::<4>().0];
    let short = [lqa16.as_chunks_mut::<8>().0, lqb16.as_chunks_mut::<8>().0];
    for eight in 0..2 {
        let mut shifted = [[i32x4::ZERO; 2]; 2];
        for four in 0..2 {
            let k = eight * 8 + four * 4;
            // Each sum is luminance a, limit of red, luminance b, limit of red.
            let [s0, s1, s2, s3] = [sum(k), sum(k + 1), sum(k + 2), sum(k + 3)];
            let a = lower_halves(s0.interleave_low(s1), s2.interleave_low(s3));
            let b = lower_halves(s0.interleave_high(s1), s2.interleave_high(s3));
            for (photometer, v) in [a, b].into_iter().enumerate() {
                light[photometer][eight * 2 + four] = v.to_array();
                shifted[photometer][four] = cast::<u32x4, i32x4>(v >> 8_u32) - i32x4::splat(32767);
                let ordered: f32x4 = cast(v + u32x4::splat(ORDER));
                lowest[photometer] = lowest[photometer].fast_min(ordered);
                highest[photometer] = highest[photometer].fast_max(ordered);
            }
        }
        for (photometer, shifted) in shifted.into_iter().enumerate() {
            short[photometer][eight] = i16x8::from_i32x8_saturate(cast(shifted)).to_array();
        }
    }
    let range = |photometer: usize| {
        let (lowest, highest) = (lowest[photometer], highest[photometer]);
        let lowest: [u32; 4] = cast(lowest.fast_min(upper_half(lowest)));
        let highest: [u32; 4] = cast(highest.fast_max(upper_half(highest)));
        (
            lowest[0].min(lowest[1]) - ORDER,
            highest[0].max(highest[1]) - ORDER,
        )
    };

    let mut candidates = [0_u16; 2];
    if let Some((gb16, limits)) = red {
        for k in 0..16 {
            let red = usize::from(r16[k]);
            let limit = match limits {
                Some((a, b)) => [a[red], b[red]],
                None => wr[red].0.map(|weight| weight.to_be_bytes()[0]),
            };
            candidates[0] |= u16::from(gb16[k] < limit[0]) << k;
            if !B_SUBSET {
                candidates[1] |= u16::from(gb16[k] < limit[1]) << k;
            }
        }
    }
    Measured16 {
        ranges: [range(0), range(1)],
        candidates,
    }
}

/// Whether each quarter of a block of 64 pixels, 16 pixels each, has a pixel that changed.
#[inline]
const fn every_quarter_changed(mask: u64) -> bool {
    mask & 0xFFFF != 0
        && mask & 0xFFFF_0000 != 0
        && mask & 0xFFFF_0000_0000 != 0
        && mask & 0xFFFF_0000_0000_0000 != 0
}

/// The blocks of 64 pixels of one row of a strip from the block `chunk` on, for a form that measures
/// blocks whose four quarters all changed in one step. It holds what
/// [`measure_strip_dual_own_8_bits_with`] reads and writes for such a block.
#[cfg_attr(
    not(target_arch = "x86_64"),
    expect(
        dead_code,
        reason = "only the form for AVX2 measures blocks in one step"
    )
)]
struct ChangedBlocks<'a> {
    weights: [&'a [DualWeight; 256]; 3],
    packed_max_gb: bool,
    red_175x_prefilter: bool,
    max_gb: [&'a [u8]; 2],
    tables: [&'a [u32; 256]; 2],
    /// The codes of red, green and blue of the row.
    codes: [&'a [u8]; 3],
    /// The masks of change of the whole strip, as its saturated red below.
    masks: &'a [u64],
    /// The luminance of the row per photometer, then its 16-bit form.
    light: [&'a mut [u32]; 2],
    short: [&'a mut [i16]; 2],
    red: [&'a mut [u64]; 2],
    /// The ranges of the 16-pixel columns of the strip per photometer.
    blocks: [&'a mut [(u32, u32)]; 2],
    /// The luminance of the row in the frame before.
    light_before: [&'a [u32]; 2],
    cutoffs: [&'a [u32]; 2],
    lowest: [&'a mut [u32]; 2],
    /// The place of the first block in its row, and in the strip.
    chunk: usize,
    block: usize,
    highest: [&'a mut u32; 2],
    any_red: [&'a mut bool; 2],
    same: [&'a mut bool; 2],
    need_cut: [&'a mut bool; 2],
}

/// The pixels of 16 whose red is saturated under each photometer, a bit for each, out of the candidates
/// that their limits of red left.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::similar_names,
    reason = "a part of the loop over 16 pixels of each form of the strip"
)]
fn saturated_red_16<const B_SUBSET: bool>(
    [cand_a, cand_b]: [u16; 2],
    [r16, g16, b16]: [&[u8; 16]; 3],
    gb16: &[u8; 16],
    [table_a, table_b]: [&[u32; 256]; 2],
    max_gb_b: &[u8],
) -> [u64; 2] {
    let mut sub_a = 0_u64;
    let mut sub_b = 0_u64;
    if cand_a != 0 {
        let mut m = cand_a;
        if B_SUBSET {
            while m != 0 {
                let k = m.trailing_zeros() as usize;
                m &= m - 1;
                let ru = usize::from(r16[k]);
                let gu = usize::from(g16[k]);
                let bu = usize::from(b16[k]);
                let rl = u64::from(table_a[ru]);
                let gl = u64::from(table_a[gu]);
                let bl = u64::from(table_a[bu]);
                if rl > 0 && rl >= ((gl + bl) << 2) {
                    sub_a |= 1_u64 << k;
                    if gb16[k] < max_gb_b[ru] {
                        let rl_b = u64::from(table_b[ru]);
                        let gl_b = u64::from(table_b[gu]);
                        let bl_b = u64::from(table_b[bu]);
                        if rl_b > 0 && rl_b >= ((gl_b + bl_b) << 2) {
                            sub_b |= 1_u64 << k;
                        }
                    }
                }
            }
        } else {
            while m != 0 {
                let k = m.trailing_zeros() as usize;
                m &= m - 1;
                let rl = u64::from(table_a[usize::from(r16[k])]);
                let gl = u64::from(table_a[usize::from(g16[k])]);
                let bl = u64::from(table_a[usize::from(b16[k])]);
                if rl > 0 && rl >= ((gl + bl) << 2) {
                    sub_a |= 1_u64 << k;
                }
            }
        }
    }
    if !B_SUBSET && cand_b != 0 {
        let mut m = cand_b;
        while m != 0 {
            let k = m.trailing_zeros() as usize;
            m &= m - 1;
            let rl = u64::from(table_b[usize::from(r16[k])]);
            let gl = u64::from(table_b[usize::from(g16[k])]);
            let bl = u64::from(table_b[usize::from(b16[k])]);
            if rl > 0 && rl >= ((gl + bl) << 2) {
                sub_b |= 1_u64 << k;
            }
        }
    }
    [sub_a, sub_b]
}

/// Measures a strip with the form of this processor. The steps are those of
/// [`measure_strip_dual_own_8_bits_with`].
#[inline]
#[expect(
    clippy::too_many_arguments,
    clippy::similar_names,
    clippy::fn_params_excessive_bools,
    reason = "const-specialized dual-photometry SoA strip writing bit-packed 64-pixel red masks directly"
)]
fn measure_strip_dual_own_8_bits_inner_soa<const B_SUBSET: bool>(
    wr: &[DualWeight; 256],
    wg: &[DualWeight; 256],
    wb: &[DualWeight; 256],
    packed_max_gb: bool,
    red_175x_prefilter: bool,
    max_gb_a: &[u8],
    max_gb_b: &[u8],
    table_a: &[u32; 256],
    table_b: &[u32; 256],
    codes_r: &[u8],
    codes_g: &[u8],
    codes_b: &[u8],
    width: usize,
    masks: &[u64],
    lum_a: &mut [u32],
    lum_q_a: &mut [i16],
    red_a_bits: &mut [u64],
    block_row_a: &mut [(u32, u32)],
    prev_block_row_a: Option<&[(u32, u32)]>,
    pla: &[u32],
    plq_a: Option<&[i16]>,
    pra_bits: &[u64],
    prev_any_red_a: bool,
    lum_b: &mut [u32],
    lum_q_b: &mut [i16],
    red_b_bits: &mut [u64],
    block_row_b: &mut [(u32, u32)],
    prev_block_row_b: Option<&[(u32, u32)]>,
    plb: &[u32],
    plq_b: Option<&[i16]>,
    prb_bits: &[u64],
    prev_any_red_b: bool,
    cutoffs_a: &[u32],
    mins_a: &mut [u32],
    cutoffs_b: &[u32],
    mins_b: &mut [u32],
) -> [(u32, bool, bool); 2] {
    #[cfg(target_arch = "x86_64")]
    if let Some(avx2) = crate::simd::avx2() {
        return avx2::strip::<B_SUBSET>(
            avx2,
            wr,
            wg,
            wb,
            packed_max_gb,
            red_175x_prefilter,
            max_gb_a,
            max_gb_b,
            table_a,
            table_b,
            codes_r,
            codes_g,
            codes_b,
            width,
            masks,
            lum_a,
            lum_q_a,
            red_a_bits,
            block_row_a,
            prev_block_row_a,
            pla,
            plq_a,
            pra_bits,
            prev_any_red_a,
            lum_b,
            lum_q_b,
            red_b_bits,
            block_row_b,
            prev_block_row_b,
            plb,
            plq_b,
            prb_bits,
            prev_any_red_b,
            cutoffs_a,
            mins_a,
            cutoffs_b,
            mins_b,
        );
    }
    measure_strip_dual_own_8_bits_plain::<B_SUBSET>(
        wr,
        wg,
        wb,
        packed_max_gb,
        red_175x_prefilter,
        max_gb_a,
        max_gb_b,
        table_a,
        table_b,
        codes_r,
        codes_g,
        codes_b,
        width,
        masks,
        lum_a,
        lum_q_a,
        red_a_bits,
        block_row_a,
        prev_block_row_a,
        pla,
        plq_a,
        pra_bits,
        prev_any_red_a,
        lum_b,
        lum_q_b,
        red_b_bits,
        block_row_b,
        prev_block_row_b,
        plb,
        plq_b,
        prb_bits,
        prev_any_red_b,
        cutoffs_a,
        mins_a,
        cutoffs_b,
        mins_b,
    )
}

/// Measures a strip with the form that runs on every processor.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::similar_names,
    clippy::fn_params_excessive_bools,
    reason = "const-specialized dual-photometry SoA strip writing bit-packed 64-pixel red masks directly"
)]
fn measure_strip_dual_own_8_bits_plain<const B_SUBSET: bool>(
    wr: &[DualWeight; 256],
    wg: &[DualWeight; 256],
    wb: &[DualWeight; 256],
    packed_max_gb: bool,
    red_175x_prefilter: bool,
    max_gb_a: &[u8],
    max_gb_b: &[u8],
    table_a: &[u32; 256],
    table_b: &[u32; 256],
    codes_r: &[u8],
    codes_g: &[u8],
    codes_b: &[u8],
    width: usize,
    masks: &[u64],
    lum_a: &mut [u32],
    lum_q_a: &mut [i16],
    red_a_bits: &mut [u64],
    block_row_a: &mut [(u32, u32)],
    prev_block_row_a: Option<&[(u32, u32)]>,
    pla: &[u32],
    plq_a: Option<&[i16]>,
    pra_bits: &[u64],
    prev_any_red_a: bool,
    lum_b: &mut [u32],
    lum_q_b: &mut [i16],
    red_b_bits: &mut [u64],
    block_row_b: &mut [(u32, u32)],
    prev_block_row_b: Option<&[(u32, u32)]>,
    plb: &[u32],
    plq_b: Option<&[i16]>,
    prb_bits: &[u64],
    prev_any_red_b: bool,
    cutoffs_a: &[u32],
    mins_a: &mut [u32],
    cutoffs_b: &[u32],
    mins_b: &mut [u32],
) -> [(u32, bool, bool); 2] {
    measure_strip_dual_own_8_bits_with::<B_SUBSET, _, _>(
        measure_16::<B_SUBSET>,
        |_| 0,
        wr,
        wg,
        wb,
        packed_max_gb,
        red_175x_prefilter,
        max_gb_a,
        max_gb_b,
        table_a,
        table_b,
        codes_r,
        codes_g,
        codes_b,
        width,
        masks,
        lum_a,
        lum_q_a,
        red_a_bits,
        block_row_a,
        prev_block_row_a,
        pla,
        plq_a,
        pra_bits,
        prev_any_red_a,
        lum_b,
        lum_q_b,
        red_b_bits,
        block_row_b,
        prev_block_row_b,
        plb,
        plq_b,
        prb_bits,
        prev_any_red_b,
        cutoffs_a,
        mins_a,
        cutoffs_b,
        mins_b,
    )
}

/// Measures a strip, with `measure` for each 16 pixels that changed. It is a part of each form of the
/// strip, so that `measure` and the steps around it use the instructions of that form.
///
/// In front of a block of 64 pixels whose four quarters all changed, `changed` may measure that block
/// and those after it in its row itself, as this function would. It returns their number, 0 for none.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::fn_params_excessive_bools,
    clippy::verbose_bit_mask,
    reason = "const-specialized dual-photometry SoA strip writing bit-packed 64-pixel red masks directly"
)]
fn measure_strip_dual_own_8_bits_with<const B_SUBSET: bool, M, C>(
    measure: M,
    changed: C,
    wr: &[DualWeight; 256],
    wg: &[DualWeight; 256],
    wb: &[DualWeight; 256],
    packed_max_gb: bool,
    red_175x_prefilter: bool,
    max_gb_a: &[u8],
    max_gb_b: &[u8],
    table_a: &[u32; 256],
    table_b: &[u32; 256],
    codes_r: &[u8],
    codes_g: &[u8],
    codes_b: &[u8],
    width: usize,
    masks: &[u64],
    lum_a: &mut [u32],
    lum_q_a: &mut [i16],
    red_a_bits: &mut [u64],
    block_row_a: &mut [(u32, u32)],
    prev_block_row_a: Option<&[(u32, u32)]>,
    pla: &[u32],
    plq_a: Option<&[i16]>,
    pra_bits: &[u64],
    prev_any_red_a: bool,
    lum_b: &mut [u32],
    lum_q_b: &mut [i16],
    red_b_bits: &mut [u64],
    block_row_b: &mut [(u32, u32)],
    prev_block_row_b: Option<&[(u32, u32)]>,
    plb: &[u32],
    plq_b: Option<&[i16]>,
    prb_bits: &[u64],
    prev_any_red_b: bool,
    cutoffs_a: &[u32],
    mins_a: &mut [u32],
    cutoffs_b: &[u32],
    mins_b: &mut [u32],
) -> [(u32, bool, bool); 2]
where
    M: Fn(
        [&[DualWeight; 256]; 3],
        [&[u8; 16]; 3],
        Option<RedLimits<'_>>,
        [&mut [u32; 16]; 2],
        [&mut [i16; 16]; 2],
    ) -> Measured16,
    C: Fn(ChangedBlocks<'_>) -> usize,
{
    let mut max_a = 0_u32;
    let mut max_b = 0_u32;
    let mut any_red_a = false;
    let mut any_red_b = false;
    let mut same_lum_a = true;
    let mut same_lum_b = true;
    let mut need_cut_a = cutoffs_a.iter().zip(mins_a.iter()).any(|(&c, &m)| m > c);
    let mut need_cut_b = cutoffs_b.iter().zip(mins_b.iter()).any(|(&c, &m)| m > c);
    let mut blk_idx = 0_usize;
    let rows = codes_r.len() / width;
    let bpr = width / 64;
    let use_prev_blk = rows <= 2
        && prev_block_row_a.is_some_and(|p| p.len() >= bpr * 4)
        && prev_block_row_b.is_some_and(|p| p.len() >= bpr * 4);
    for row_idx in 0..rows {
        let r_off = row_idx * width;
        let r_row = &codes_r[r_off..r_off + width];
        let g_row = &codes_g[r_off..r_off + width];
        let b_row = &codes_b[r_off..r_off + width];
        let la_row = &mut lum_a[r_off..r_off + width];
        let lqa_row = &mut lum_q_a[r_off..r_off + width];
        let pla_row = &pla[r_off..r_off + width];
        let plqa_row = plq_a.map(|s| &s[r_off..r_off + width]);
        let lb_row = &mut lum_b[r_off..r_off + width];
        let lqb_row = &mut lum_q_b[r_off..r_off + width];
        let plb_row = &plb[r_off..r_off + width];
        let plqb_row = plq_b.map(|s| &s[r_off..r_off + width]);
        let other_row_masks: Option<&[u64]> = if use_prev_blk && rows == 2 {
            Some(&masks[(1 - row_idx) * bpr..(2 - row_idx) * bpr])
        } else {
            None
        };
        let mut chunk_idx = 0_usize;
        while chunk_idx < bpr {
            if every_quarter_changed(masks[blk_idx]) {
                let taken = changed(ChangedBlocks {
                    weights: [wr, wg, wb],
                    packed_max_gb,
                    red_175x_prefilter,
                    max_gb: [max_gb_a, max_gb_b],
                    tables: [table_a, table_b],
                    codes: [r_row, g_row, b_row],
                    masks,
                    light: [&mut *la_row, &mut *lb_row],
                    short: [&mut *lqa_row, &mut *lqb_row],
                    red: [&mut *red_a_bits, &mut *red_b_bits],
                    blocks: [&mut *block_row_a, &mut *block_row_b],
                    light_before: [pla_row, plb_row],
                    cutoffs: [cutoffs_a, cutoffs_b],
                    lowest: [&mut *mins_a, &mut *mins_b],
                    chunk: chunk_idx,
                    block: blk_idx,
                    highest: [&mut max_a, &mut max_b],
                    any_red: [&mut any_red_a, &mut any_red_b],
                    same: [&mut same_lum_a, &mut same_lum_b],
                    need_cut: [&mut need_cut_a, &mut need_cut_b],
                });
                if taken != 0 {
                    chunk_idx += taken;
                    blk_idx += taken;
                    continue;
                }
            }
            let c_off = chunk_idx * 64;
            let b_off = chunk_idx * 4;
            let la64 = &mut la_row[c_off..c_off + 64];
            let lqa64 = &mut lqa_row[c_off..c_off + 64];
            let pla64 = &pla_row[c_off..c_off + 64];
            let lb64 = &mut lb_row[c_off..c_off + 64];
            let lqb64 = &mut lqb_row[c_off..c_off + 64];
            let plb64 = &plb_row[c_off..c_off + 64];
            let blk_mask = masks[blk_idx];
            if blk_mask == 0 {
                let ra_w = if prev_any_red_a { pra_bits[blk_idx] } else { 0 };
                red_a_bits[blk_idx] = ra_w;
                any_red_a |= ra_w != 0;
                let rb_w = if prev_any_red_b { prb_bits[blk_idx] } else { 0 };
                red_b_bits[blk_idx] = rb_w;
                any_red_b |= rb_w != 0;
                if use_prev_blk
                    && other_row_masks.is_none_or(|om| om[chunk_idx] == 0)
                    && let (Some(plqa_r), Some(plqb_r), Some(pba), Some(pbb)) =
                        (plqa_row, plqb_row, prev_block_row_a, prev_block_row_b)
                {
                    la64.copy_from_slice(pla64);
                    lb64.copy_from_slice(plb64);
                    lqa64.copy_from_slice(&plqa_r[c_off..c_off + 64]);
                    lqb64.copy_from_slice(&plqb_r[c_off..c_off + 64]);
                    if row_idx == 0 {
                        for sub in 0..4 {
                            let (plo_a, phi_a) = pba[b_off + sub];
                            let slot_a = &mut block_row_a[b_off + sub];
                            slot_a.0 = slot_a.0.min(plo_a);
                            slot_a.1 = slot_a.1.max(phi_a);
                            max_a = max_a.max(phi_a);
                            let (plo_b, phi_b) = pbb[b_off + sub];
                            let slot_b = &mut block_row_b[b_off + sub];
                            slot_b.0 = slot_b.0.min(plo_b);
                            slot_b.1 = slot_b.1.max(phi_b);
                            max_b = max_b.max(phi_b);
                        }
                    }
                    if need_cut_a {
                        for sub in 0..4 {
                            let (plo_a, phi_a) = pba[b_off + sub];
                            update_cutoffs_16(
                                &pla64[sub * 16..sub * 16 + 16],
                                plo_a,
                                phi_a,
                                cutoffs_a,
                                mins_a,
                            );
                        }
                        need_cut_a = cutoffs_a.iter().zip(mins_a.iter()).any(|(&c, &m)| m > c);
                    }
                    if need_cut_b {
                        for sub in 0..4 {
                            let (plo_b, phi_b) = pbb[b_off + sub];
                            update_cutoffs_16(
                                &plb64[sub * 16..sub * 16 + 16],
                                plo_b,
                                phi_b,
                                cutoffs_b,
                                mins_b,
                            );
                        }
                        need_cut_b = cutoffs_b.iter().zip(mins_b.iter()).any(|(&c, &m)| m > c);
                    }
                } else if let (Some(plqa_r), Some(plqb_r)) = (plqa_row, plqb_row) {
                    lqa64.copy_from_slice(&plqa_r[c_off..c_off + 64]);
                    lqb64.copy_from_slice(&plqb_r[c_off..c_off + 64]);
                    for sub in 0..4 {
                        let s_off = sub * 16;
                        let (clo_a, chi_a) = copy_and_minmax_16(
                            &pla64[s_off..s_off + 16],
                            &mut la64[s_off..s_off + 16],
                            &mut block_row_a[b_off + sub],
                        );
                        max_a = max_a.max(chi_a);
                        if need_cut_a {
                            update_cutoffs_16(
                                &pla64[s_off..s_off + 16],
                                clo_a,
                                chi_a,
                                cutoffs_a,
                                mins_a,
                            );
                            need_cut_a = cutoffs_a.iter().zip(mins_a.iter()).any(|(&c, &m)| m > c);
                        }
                        let (clo_b, chi_b) = copy_and_minmax_16(
                            &plb64[s_off..s_off + 16],
                            &mut lb64[s_off..s_off + 16],
                            &mut block_row_b[b_off + sub],
                        );
                        max_b = max_b.max(chi_b);
                        if need_cut_b {
                            update_cutoffs_16(
                                &plb64[s_off..s_off + 16],
                                clo_b,
                                chi_b,
                                cutoffs_b,
                                mins_b,
                            );
                            need_cut_b = cutoffs_b.iter().zip(mins_b.iter()).any(|(&c, &m)| m > c);
                        }
                    }
                } else {
                    for sub in 0..4 {
                        let s_off = sub * 16;
                        let (clo_a, chi_a) = copy_minmax_and_quantize_16(
                            &pla64[s_off..s_off + 16],
                            &mut la64[s_off..s_off + 16],
                            &mut lqa64[s_off..s_off + 16],
                            &mut block_row_a[b_off + sub],
                        );
                        max_a = max_a.max(chi_a);
                        if need_cut_a {
                            update_cutoffs_16(
                                &pla64[s_off..s_off + 16],
                                clo_a,
                                chi_a,
                                cutoffs_a,
                                mins_a,
                            );
                            need_cut_a = cutoffs_a.iter().zip(mins_a.iter()).any(|(&c, &m)| m > c);
                        }
                        let (clo_b, chi_b) = copy_minmax_and_quantize_16(
                            &plb64[s_off..s_off + 16],
                            &mut lb64[s_off..s_off + 16],
                            &mut lqb64[s_off..s_off + 16],
                            &mut block_row_b[b_off + sub],
                        );
                        max_b = max_b.max(chi_b);
                        if need_cut_b {
                            update_cutoffs_16(
                                &plb64[s_off..s_off + 16],
                                clo_b,
                                chi_b,
                                cutoffs_b,
                                mins_b,
                            );
                            need_cut_b = cutoffs_b.iter().zip(mins_b.iter()).any(|(&c, &m)| m > c);
                        }
                    }
                }
            } else {
                let r64 = &r_row[c_off..c_off + 64];
                let g64 = &g_row[c_off..c_off + 64];
                let b64 = &b_row[c_off..c_off + 64];
                let prev_ra_w = if prev_any_red_a { pra_bits[blk_idx] } else { 0 };
                let prev_rb_w = if prev_any_red_b { prb_bits[blk_idx] } else { 0 };
                let mut ra_w = 0_u64;
                let mut rb_w = 0_u64;
                for sub in 0..4 {
                    let s_off = sub * 16;
                    let sub_shift = sub * 16;
                    if ((blk_mask >> sub_shift) & 0xFFFF) == 0 {
                        if use_prev_blk
                            && other_row_masks
                                .is_none_or(|om| ((om[chunk_idx] >> sub_shift) & 0xFFFF) == 0)
                            && let (Some(plqa_r), Some(plqb_r), Some(pba), Some(pbb)) =
                                (plqa_row, plqb_row, prev_block_row_a, prev_block_row_b)
                        {
                            la64[s_off..s_off + 16].copy_from_slice(&pla64[s_off..s_off + 16]);
                            lb64[s_off..s_off + 16].copy_from_slice(&plb64[s_off..s_off + 16]);
                            lqa64[s_off..s_off + 16]
                                .copy_from_slice(&plqa_r[c_off + s_off..c_off + s_off + 16]);
                            lqb64[s_off..s_off + 16]
                                .copy_from_slice(&plqb_r[c_off + s_off..c_off + s_off + 16]);
                            let (plo_a, phi_a) = pba[b_off + sub];
                            let (plo_b, phi_b) = pbb[b_off + sub];
                            // Either row takes the ranges here. Where row 0 has no change in the
                            // whole word but row 1 does, row 0 added only its own pixels.
                            let slot_a = &mut block_row_a[b_off + sub];
                            slot_a.0 = slot_a.0.min(plo_a);
                            slot_a.1 = slot_a.1.max(phi_a);
                            max_a = max_a.max(phi_a);
                            let slot_b = &mut block_row_b[b_off + sub];
                            slot_b.0 = slot_b.0.min(plo_b);
                            slot_b.1 = slot_b.1.max(phi_b);
                            max_b = max_b.max(phi_b);
                            if need_cut_a {
                                update_cutoffs_16(
                                    &pla64[s_off..s_off + 16],
                                    plo_a,
                                    phi_a,
                                    cutoffs_a,
                                    mins_a,
                                );
                                need_cut_a =
                                    cutoffs_a.iter().zip(mins_a.iter()).any(|(&c, &m)| m > c);
                            }
                            if need_cut_b {
                                update_cutoffs_16(
                                    &plb64[s_off..s_off + 16],
                                    plo_b,
                                    phi_b,
                                    cutoffs_b,
                                    mins_b,
                                );
                                need_cut_b =
                                    cutoffs_b.iter().zip(mins_b.iter()).any(|(&c, &m)| m > c);
                            }
                            ra_w |= prev_ra_w & (0xFFFF_u64 << sub_shift);
                            rb_w |= prev_rb_w & (0xFFFF_u64 << sub_shift);
                            continue;
                        }
                        let (clo_a, chi_a) = if let Some(plqa_r) = plqa_row {
                            lqa64[s_off..s_off + 16]
                                .copy_from_slice(&plqa_r[c_off + s_off..c_off + s_off + 16]);
                            copy_and_minmax_16(
                                &pla64[s_off..s_off + 16],
                                &mut la64[s_off..s_off + 16],
                                &mut block_row_a[b_off + sub],
                            )
                        } else {
                            copy_minmax_and_quantize_16(
                                &pla64[s_off..s_off + 16],
                                &mut la64[s_off..s_off + 16],
                                &mut lqa64[s_off..s_off + 16],
                                &mut block_row_a[b_off + sub],
                            )
                        };
                        max_a = max_a.max(chi_a);
                        if need_cut_a {
                            update_cutoffs_16(
                                &pla64[s_off..s_off + 16],
                                clo_a,
                                chi_a,
                                cutoffs_a,
                                mins_a,
                            );
                            need_cut_a = cutoffs_a.iter().zip(mins_a.iter()).any(|(&c, &m)| m > c);
                        }
                        let (clo_b, chi_b) = if let Some(plqb_r) = plqb_row {
                            lqb64[s_off..s_off + 16]
                                .copy_from_slice(&plqb_r[c_off + s_off..c_off + s_off + 16]);
                            copy_and_minmax_16(
                                &plb64[s_off..s_off + 16],
                                &mut lb64[s_off..s_off + 16],
                                &mut block_row_b[b_off + sub],
                            )
                        } else {
                            copy_minmax_and_quantize_16(
                                &plb64[s_off..s_off + 16],
                                &mut lb64[s_off..s_off + 16],
                                &mut lqb64[s_off..s_off + 16],
                                &mut block_row_b[b_off + sub],
                            )
                        };
                        max_b = max_b.max(chi_b);
                        if need_cut_b {
                            update_cutoffs_16(
                                &plb64[s_off..s_off + 16],
                                clo_b,
                                chi_b,
                                cutoffs_b,
                                mins_b,
                            );
                            need_cut_b = cutoffs_b.iter().zip(mins_b.iter()).any(|(&c, &m)| m > c);
                        }
                        ra_w |= prev_ra_w & (0xFFFF_u64 << sub_shift);
                        rb_w |= prev_rb_w & (0xFFFF_u64 << sub_shift);
                        continue;
                    }
                    let r16: &[u8; 16] = r64[s_off..s_off + 16].try_into().expect("16 r");
                    let g16: &[u8; 16] = g64[s_off..s_off + 16].try_into().expect("16 g");
                    let b16: &[u8; 16] = b64[s_off..s_off + 16].try_into().expect("16 b");
                    let la16: &mut [u32; 16] =
                        (&mut la64[s_off..s_off + 16]).try_into().expect("16 la");
                    let lb16: &mut [u32; 16] =
                        (&mut lb64[s_off..s_off + 16]).try_into().expect("16 lb");
                    let mut gb16 = [0_u8; 16];
                    let mut any_red_cand = 0_u8;
                    if red_175x_prefilter {
                        for k in 0..16 {
                            let gb = g16[k].max(b16[k]);
                            gb16[k] = gb;
                            let r_s = r16[k].saturating_sub(16);
                            let gb_s = gb.saturating_sub(16);
                            any_red_cand |= r_s.saturating_sub(
                                gb_s.saturating_add(gb_s >> 1).saturating_add(gb_s >> 2),
                            );
                        }
                    } else {
                        for k in 0..16 {
                            let gb = g16[k].max(b16[k]);
                            gb16[k] = gb;
                            any_red_cand |= u8::from(r16[k] > gb);
                        }
                    }
                    let lqa16: &mut [i16; 16] =
                        (&mut lqa64[s_off..s_off + 16]).try_into().expect("16 lqa");
                    let lqb16: &mut [i16; 16] =
                        (&mut lqb64[s_off..s_off + 16]).try_into().expect("16 lqb");
                    let limits = (!packed_max_gb).then_some((max_gb_a, max_gb_b));
                    let Measured16 {
                        ranges: [(clo_a, chi_a), (clo_b, chi_b)],
                        candidates: [cand_a, cand_b],
                    } = measure(
                        [wr, wg, wb],
                        [r16, g16, b16],
                        (any_red_cand != 0).then_some((&gb16, limits)),
                        [la16, lb16],
                        [lqa16, lqb16],
                    );
                    if cand_a != 0 || (!B_SUBSET && cand_b != 0) {
                        let [sub_a, sub_b] = saturated_red_16::<B_SUBSET>(
                            [cand_a, cand_b],
                            [r16, g16, b16],
                            &gb16,
                            [table_a, table_b],
                            max_gb_b,
                        );
                        ra_w |= sub_a << sub_shift;
                        rb_w |= sub_b << sub_shift;
                    }
                    let slot_a = &mut block_row_a[b_off + sub];
                    *slot_a = (slot_a.0.min(clo_a), slot_a.1.max(chi_a));
                    max_a = max_a.max(chi_a);
                    if need_cut_a {
                        update_cutoffs_16(
                            &la64[s_off..s_off + 16],
                            clo_a,
                            chi_a,
                            cutoffs_a,
                            mins_a,
                        );
                        need_cut_a = cutoffs_a.iter().zip(mins_a.iter()).any(|(&c, &m)| m > c);
                    }
                    let slot_b = &mut block_row_b[b_off + sub];
                    *slot_b = (slot_b.0.min(clo_b), slot_b.1.max(chi_b));
                    max_b = max_b.max(chi_b);
                    if need_cut_b {
                        update_cutoffs_16(
                            &lb64[s_off..s_off + 16],
                            clo_b,
                            chi_b,
                            cutoffs_b,
                            mins_b,
                        );
                        need_cut_b = cutoffs_b.iter().zip(mins_b.iter()).any(|(&c, &m)| m > c);
                    }
                }
                red_a_bits[blk_idx] = ra_w;
                red_b_bits[blk_idx] = rb_w;
                any_red_a |= ra_w != 0;
                any_red_b |= rb_w != 0;
                if same_lum_a && la64 != pla64 {
                    same_lum_a = false;
                }
                if same_lum_b && lb64 != plb64 {
                    same_lum_b = false;
                }
            }
            blk_idx += 1;
            chunk_idx += 1;
        }
    }
    [
        (max_a, any_red_a, same_lum_a),
        (max_b, any_red_b, same_lum_b),
    ]
}

impl Photometer {
    /// Whether the SSE2 1.75x red pre-filter `r16 > gb16 + (gb16 >> 1) + (gb16 >> 2)` (with
    /// `x16 = x.saturating_sub(16)`) is a sound superset of own-primaries saturated red for
    /// this 8-bit photometer.
    pub(crate) fn can_use_red_175x_prefilter(&self) -> bool {
        let Some(max_gb) = self.max_gb_excl_red8.as_deref() else {
            return false;
        };
        (0..=255_u8).all(|r| {
            let lim = max_gb[usize::from(r)];
            let r16 = r.saturating_sub(16);
            (0..lim).all(|gb| {
                let gb16 = gb.saturating_sub(16);
                r16 > gb16.saturating_add(gb16 >> 1).saturating_add(gb16 >> 2)
            })
        })
    }

    /// Measures one 8-bit own-primaries photometer over `SoA` `(codes_r, codes_g, codes_b)`,
    /// writing luminance, quantized `i16` luminance, 64-pixel bit-packed `u64` saturated-red
    /// masks, and `16×16` block extrema in one L1D-hot pass.
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        clippy::similar_names,
        clippy::verbose_bit_mask,
        reason = "single-photometer SoA strip writing bit-packed red masks and fused quantized luminance"
    )]
    pub(crate) fn measure_strip_own_8_with_blocks_bits_soa(
        &self,
        red_175x_prefilter: bool,
        codes_r: &[u8],
        codes_g: &[u8],
        codes_b: &[u8],
        width: usize,
        changed_mask: &[u64],
        lum_out: &mut [u32],
        lum_q_out: &mut [i16],
        red_bits: &mut [u64],
        block_row: &mut [(u32, u32)],
        prev_lum: &[u32],
        prev_lum_q: Option<&[i16]>,
        prev_red_bits: &[u64],
        prev_any_red: bool,
    ) -> Option<(u32, bool, bool)> {
        if width == 0
            || !width.is_multiple_of(64)
            || crate::bands::BAND_ROWS != 16
            || codes_r.len() != codes_g.len()
            || codes_r.len() != codes_b.len()
            || lum_out.len() != codes_r.len()
            || prev_lum.len() != codes_r.len()
            || lum_q_out.len() != lum_out.len()
            || prev_lum_q.is_some_and(|s| s.len() != lum_out.len())
        {
            return None;
        }
        let [wr, wg, wb] = self.weighted8.as_deref()?;
        let max_gb = self.max_gb_excl_red8.as_deref()?;
        let table: &[u32; 256] = self.table.as_slice().try_into().ok()?;
        let mut strip_max = 0_u32;
        let mut any_red = false;
        let mut same_lum = true;
        let mut blk_idx = 0_usize;
        let rows = codes_r.len() / width;
        let bpr = width / 64;
        for row_idx in 0..rows {
            let r_off = row_idx * width;
            let r_row = &codes_r[r_off..r_off + width];
            let g_row = &codes_g[r_off..r_off + width];
            let b_row = &codes_b[r_off..r_off + width];
            let l_row = &mut lum_out[r_off..r_off + width];
            let lq_row = &mut lum_q_out[r_off..r_off + width];
            let pl_row = &prev_lum[r_off..r_off + width];
            let plq_row = prev_lum_q.map(|s| &s[r_off..r_off + width]);
            for chunk_idx in 0..bpr {
                let c_off = chunk_idx * 64;
                let b_off = chunk_idx * 4;
                let l64 = &mut l_row[c_off..c_off + 64];
                let lq64 = &mut lq_row[c_off..c_off + 64];
                let pl64 = &pl_row[c_off..c_off + 64];
                let blk_mask = changed_mask[blk_idx];
                if blk_mask == 0 {
                    let rw = if prev_any_red {
                        prev_red_bits[blk_idx]
                    } else {
                        0
                    };
                    red_bits[blk_idx] = rw;
                    any_red |= rw != 0;
                    if let Some(plq_r) = plq_row {
                        lq64.copy_from_slice(&plq_r[c_off..c_off + 64]);
                        for sub in 0..4 {
                            let s_off = sub * 16;
                            let (_, chi) = copy_and_minmax_16(
                                &pl64[s_off..s_off + 16],
                                &mut l64[s_off..s_off + 16],
                                &mut block_row[b_off + sub],
                            );
                            strip_max = strip_max.max(chi);
                        }
                    } else {
                        for sub in 0..4 {
                            let s_off = sub * 16;
                            let (_, chi) = copy_minmax_and_quantize_16(
                                &pl64[s_off..s_off + 16],
                                &mut l64[s_off..s_off + 16],
                                &mut lq64[s_off..s_off + 16],
                                &mut block_row[b_off + sub],
                            );
                            strip_max = strip_max.max(chi);
                        }
                    }
                } else {
                    let r64 = &r_row[c_off..c_off + 64];
                    let g64 = &g_row[c_off..c_off + 64];
                    let b64 = &b_row[c_off..c_off + 64];
                    let prev_rw = if prev_any_red {
                        prev_red_bits[blk_idx]
                    } else {
                        0
                    };
                    let mut rw = 0_u64;
                    for sub in 0..4 {
                        let s_off = sub * 16;
                        let sub_shift = sub * 16;
                        if ((blk_mask >> sub_shift) & 0xFFFF) == 0 {
                            let (_, chi) = if let Some(plq_r) = plq_row {
                                lq64[s_off..s_off + 16]
                                    .copy_from_slice(&plq_r[c_off + s_off..c_off + s_off + 16]);
                                copy_and_minmax_16(
                                    &pl64[s_off..s_off + 16],
                                    &mut l64[s_off..s_off + 16],
                                    &mut block_row[b_off + sub],
                                )
                            } else {
                                copy_minmax_and_quantize_16(
                                    &pl64[s_off..s_off + 16],
                                    &mut l64[s_off..s_off + 16],
                                    &mut lq64[s_off..s_off + 16],
                                    &mut block_row[b_off + sub],
                                )
                            };
                            strip_max = strip_max.max(chi);
                            rw |= prev_rw & (0xFFFF_u64 << sub_shift);
                            continue;
                        }
                        let r16: &[u8; 16] = r64[s_off..s_off + 16].try_into().expect("16 r");
                        let g16: &[u8; 16] = g64[s_off..s_off + 16].try_into().expect("16 g");
                        let b16: &[u8; 16] = b64[s_off..s_off + 16].try_into().expect("16 b");
                        let l16: &mut [u32; 16] =
                            (&mut l64[s_off..s_off + 16]).try_into().expect("16 lum");
                        let mut gb16 = [0_u8; 16];
                        let mut any_red_cand = 0_u8;
                        if red_175x_prefilter {
                            for k in 0..16 {
                                let gb = g16[k].max(b16[k]);
                                gb16[k] = gb;
                                let r_s = r16[k].saturating_sub(16);
                                let gb_s = gb.saturating_sub(16);
                                any_red_cand |= r_s.saturating_sub(
                                    gb_s.saturating_add(gb_s >> 1).saturating_add(gb_s >> 2),
                                );
                            }
                        } else {
                            for k in 0..16 {
                                let gb = g16[k].max(b16[k]);
                                gb16[k] = gb;
                                any_red_cand |= u8::from(r16[k] > gb);
                            }
                        }
                        let mut cand = 0_u16;
                        if any_red_cand == 0 {
                            for k in 0..16 {
                                l16[k] = ((wr[usize::from(r16[k])]
                                    + wg[usize::from(g16[k])]
                                    + wb[usize::from(b16[k])])
                                    >> FRACTION_BITS)
                                    as u32;
                            }
                        } else {
                            for k in 0..16 {
                                let ru = usize::from(r16[k]);
                                l16[k] =
                                    ((wr[ru] + wg[usize::from(g16[k])] + wb[usize::from(b16[k])])
                                        >> FRACTION_BITS)
                                        as u32;
                                cand |= u16::from(gb16[k] < max_gb[ru]) << k;
                            }
                        }
                        if cand != 0 {
                            let mut sub_r = 0_u64;
                            let mut m = cand;
                            while m != 0 {
                                let k = m.trailing_zeros() as usize;
                                m &= m - 1;
                                let rl = u64::from(table[usize::from(r16[k])]);
                                let gl = u64::from(table[usize::from(g16[k])]);
                                let bl = u64::from(table[usize::from(b16[k])]);
                                if rl > 0 && rl >= ((gl + bl) << 2) {
                                    sub_r |= 1_u64 << k;
                                }
                            }
                            rw |= sub_r << sub_shift;
                        }
                        let (_, chi) = update_block_minmax_and_quantize_16(
                            &l64[s_off..s_off + 16],
                            &mut lq64[s_off..s_off + 16],
                            &mut block_row[b_off + sub],
                        );
                        strip_max = strip_max.max(chi);
                    }
                    red_bits[blk_idx] = rw;
                    any_red |= rw != 0;
                    if same_lum && l64 != pl64 {
                        same_lum = false;
                    }
                }
                blk_idx += 1;
            }
        }
        Some((strip_max, any_red, same_lum))
    }

    /// Measures two 8-bit own-primaries photometers in one pass over `SoA` `(codes_r, codes_g,
    /// codes_b)`, writing bit-packed 64-pixel `u64` saturated-red masks directly (zero `AoS`
    /// stride-3 unpacking and zero `bool` arrays).
    #[expect(
        clippy::too_many_arguments,
        clippy::similar_names,
        reason = "fused dual-photometry SoA strip writing bit-packed red masks and quantized luminance"
    )]
    pub(crate) fn measure_strip_dual_own_8_with_blocks_bits_soa(
        &self,
        other: &Self,
        dual_tables: &DualPhotoTables,
        b_red_subset_of_a: bool,
        codes_r: &[u8],
        codes_g: &[u8],
        codes_b: &[u8],
        width: usize,
        changed_mask: &[u64],
        lum_a: &mut [u32],
        lum_q_a: &mut [i16],
        red_a_bits: &mut [u64],
        block_row_a: &mut [(u32, u32)],
        prev_block_row_a: Option<&[(u32, u32)]>,
        prev_lum_a: &[u32],
        prev_lum_q_a: Option<&[i16]>,
        prev_red_a_bits: &[u64],
        prev_any_red_a: bool,
        lum_b: &mut [u32],
        lum_q_b: &mut [i16],
        red_b_bits: &mut [u64],
        block_row_b: &mut [(u32, u32)],
        prev_block_row_b: Option<&[(u32, u32)]>,
        prev_lum_b: &[u32],
        prev_lum_q_b: Option<&[i16]>,
        prev_red_b_bits: &[u64],
        prev_any_red_b: bool,
        cutoffs_a: &[u32],
        mins_a: &mut [u32],
        cutoffs_b: &[u32],
        mins_b: &mut [u32],
    ) -> Option<[(u32, bool, bool); 2]> {
        if !width.is_multiple_of(64)
            || !dual_tables.short_form_fits
            || crate::bands::BAND_ROWS != 16
            || codes_r.len() != codes_g.len()
            || codes_r.len() != codes_b.len()
            || lum_q_a.len() != lum_a.len()
            || lum_q_b.len() != lum_b.len()
            || prev_lum_q_a.is_some_and(|s| s.len() != lum_a.len())
            || prev_lum_q_b.is_some_and(|s| s.len() != lum_b.len())
        {
            return None;
        }
        let max_gb_a = self.max_gb_excl_red8.as_deref()?;
        let max_gb_b = other.max_gb_excl_red8.as_deref()?;
        let table_a: &[u32; 256] = self.table.as_slice().try_into().ok()?;
        let table_b: &[u32; 256] = other.table.as_slice().try_into().ok()?;
        Some(if b_red_subset_of_a {
            measure_strip_dual_own_8_bits_inner_soa::<true>(
                &dual_tables.wr,
                &dual_tables.wg,
                &dual_tables.wb,
                dual_tables.has_packed_max_gb,
                dual_tables.has_red_175x_prefilter,
                max_gb_a,
                max_gb_b,
                table_a,
                table_b,
                codes_r,
                codes_g,
                codes_b,
                width,
                changed_mask,
                lum_a,
                lum_q_a,
                red_a_bits,
                block_row_a,
                prev_block_row_a,
                prev_lum_a,
                prev_lum_q_a,
                prev_red_a_bits,
                prev_any_red_a,
                lum_b,
                lum_q_b,
                red_b_bits,
                block_row_b,
                prev_block_row_b,
                prev_lum_b,
                prev_lum_q_b,
                prev_red_b_bits,
                prev_any_red_b,
                cutoffs_a,
                mins_a,
                cutoffs_b,
                mins_b,
            )
        } else {
            measure_strip_dual_own_8_bits_inner_soa::<false>(
                &dual_tables.wr,
                &dual_tables.wg,
                &dual_tables.wb,
                dual_tables.has_packed_max_gb,
                dual_tables.has_red_175x_prefilter,
                max_gb_a,
                max_gb_b,
                table_a,
                table_b,
                codes_r,
                codes_g,
                codes_b,
                width,
                changed_mask,
                lum_a,
                lum_q_a,
                red_a_bits,
                block_row_a,
                prev_block_row_a,
                prev_lum_a,
                prev_lum_q_a,
                prev_red_a_bits,
                prev_any_red_a,
                lum_b,
                lum_q_b,
                red_b_bits,
                block_row_b,
                prev_block_row_b,
                prev_lum_b,
                prev_lum_q_b,
                prev_red_b_bits,
                prev_any_red_b,
                cutoffs_a,
                mins_a,
                cutoffs_b,
                mins_b,
            )
        })
    }

    /// Measures two 8-bit own-primaries photometers in one pass over `codes`, computing
    /// 16-pixel block `(min, max)` luminance ranges and copying unchanged 16-pixel sub-blocks
    /// from the previous frame. Uses interleaved `[u64; 2]` LUTs and branch-free sub-block
    /// red gating so the luminance inner loop stays register-clean on baseline SSE2.
    #[expect(
        clippy::too_many_arguments,
        clippy::similar_names,
        reason = "fused dual-photometry strip measurement keeps code values in L1 across both rules"
    )]
    pub(crate) fn measure_strip_dual_own_8_with_blocks(
        &self,
        other: &Self,
        dual_tables: &DualPhotoTables,
        b_red_subset_of_a: bool,
        codes: &[[u8; 3]],
        width: usize,
        changed_mask: Option<&[u64]>,
        lum_a: &mut [u32],
        red_a: &mut [bool],
        block_row_a: &mut [(u32, u32)],
        prev_lum_a: Option<&[u32]>,
        prev_red_a: Option<&[bool]>,
        prev_any_red_a: bool,
        lum_b: &mut [u32],
        red_b: &mut [bool],
        block_row_b: &mut [(u32, u32)],
        prev_lum_b: Option<&[u32]>,
        prev_red_b: Option<&[bool]>,
        prev_any_red_b: bool,
        cutoffs_a: &[u32],
        mins_a: &mut [u32],
        cutoffs_b: &[u32],
        mins_b: &mut [u32],
    ) -> Option<[(u32, bool, bool); 2]> {
        let max_gb_a = self.max_gb_excl_red8.as_deref()?;
        let max_gb_b = other.max_gb_excl_red8.as_deref()?;
        let table_a: &[u32; 256] = self.table.as_slice().try_into().ok()?;
        let table_b: &[u32; 256] = other.table.as_slice().try_into().ok()?;

        if let (Some(pla), Some(pra), Some(plb), Some(prb), Some(masks)) =
            (prev_lum_a, prev_red_a, prev_lum_b, prev_red_b, changed_mask)
            && width.is_multiple_of(64)
            && crate::bands::BAND_ROWS == 16
        {
            return Some(if b_red_subset_of_a {
                measure_strip_dual_own_8_inner::<true>(
                    &dual_tables.wr,
                    &dual_tables.wg,
                    &dual_tables.wb,
                    max_gb_a,
                    max_gb_b,
                    table_a,
                    table_b,
                    codes,
                    width,
                    masks,
                    lum_a,
                    red_a,
                    block_row_a,
                    pla,
                    pra,
                    prev_any_red_a,
                    lum_b,
                    red_b,
                    block_row_b,
                    plb,
                    prb,
                    prev_any_red_b,
                    cutoffs_a,
                    mins_a,
                    cutoffs_b,
                    mins_b,
                )
            } else {
                measure_strip_dual_own_8_inner::<false>(
                    &dual_tables.wr,
                    &dual_tables.wg,
                    &dual_tables.wb,
                    max_gb_a,
                    max_gb_b,
                    table_a,
                    table_b,
                    codes,
                    width,
                    masks,
                    lum_a,
                    red_a,
                    block_row_a,
                    pla,
                    pra,
                    prev_any_red_a,
                    lum_b,
                    red_b,
                    block_row_b,
                    plb,
                    prb,
                    prev_any_red_b,
                    cutoffs_a,
                    mins_a,
                    cutoffs_b,
                    mins_b,
                )
            });
        }

        let res_a = self.measure_strip_own_8_with_blocks(
            codes,
            lum_a,
            red_a,
            width,
            block_row_a,
            prev_lum_a,
            prev_red_a,
            changed_mask,
        )?;
        let res_b = other.measure_strip_own_8_with_blocks(
            codes,
            lum_b,
            red_b,
            width,
            block_row_b,
            prev_lum_b,
            prev_red_b,
            changed_mask,
        )?;
        update_cutoff_mins_sse2(lum_a, cutoffs_a, mins_a);
        update_cutoff_mins_sse2(lum_b, cutoffs_b, mins_b);
        Some([res_a, res_b])
    }

    /// Measures luminance and own-primaries saturated-red for an 8-bit non-HLG band in a single
    /// pass, returning `(min_luminance, max_luminance, any_saturated_red)`, or `None` when the
    /// fast tables do not apply.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a weighted mean of three u32 values with weights summing to 65,536 fits u32"
    )]
    pub(crate) fn measure_band_own_8(
        &self,
        codes: &[[u8; 3]],
        luminance: &mut [u32],
        saturated_red: &mut [bool],
    ) -> Option<(u32, u32, bool)> {
        let [wr, wg, wb] = self.weighted8.as_deref()?;
        let table: &[u32; 256] = self.table.as_slice().try_into().ok()?;
        let mut minimum = u32::MAX;
        let mut maximum = 0_u32;
        let mut any_red = false;
        for ((&[r, g, b], lum), red) in codes.iter().zip(luminance).zip(saturated_red) {
            let l = ((wr[usize::from(r)] + wg[usize::from(g)] + wb[usize::from(b)])
                >> FRACTION_BITS) as u32;
            *lum = l;
            minimum = minimum.min(l);
            maximum = maximum.max(l);
            // `table` is monotonically non-decreasing, so `r <= g` or `r <= b` cannot satisfy
            // `R > 0 && 5R >= 4(R + G + B) <=> R >= 4(G + B)`.
            let is_red = if r > g && r > b {
                let rl = u64::from(table[usize::from(r)]);
                let gl = u64::from(table[usize::from(g)]);
                let bl = u64::from(table[usize::from(b)]);
                rl > 0 && rl >= ((gl + bl) << 2)
            } else {
                false
            };
            *red = is_red;
            any_red |= is_red;
        }
        Some((minimum, maximum, any_red))
    }

    /// Whether one pixel is a saturated red in BT.709 primaries, for
    /// content that has that test.
    pub(crate) fn is_red_in_bt709(&self, rgb: [u16; 3]) -> bool {
        is_saturated_red(self.red_share_light_of(rgb.map(|code| self.light(code))))
    }

    /// The light the red share of a pixel with this light per component is
    /// taken from. A component of BT.709 light is below zero for a colour
    /// outside the BT.709 gamut. An entry of a matrix is below 2^17 and a
    /// component at most [`MAX_LIGHT`], 2^30, so a component of the result
    /// stays below 2^49 and the sum of the three below 2^51. Every column
    /// of a matrix sums to more than zero, so that sum is above zero for any
    /// light.
    fn red_share_light_of(&self, light: [u64; 3]) -> [i64; 3] {
        let light = own_share_light(light);
        match &constants(self.primaries).red_share {
            RedShareLight::Own => light,
            RedShareLight::Bt709(to_bt709) => {
                to_bt709.map(|row| row[0] * light[0] + row[1] * light[1] + row[2] * light[2])
            }
        }
    }

    fn light(&self, code: u16) -> u64 {
        let index = usize::from(code.min(self.bit_depth.max_code()));
        u64::from(self.table[index])
    }

    /// The luminance of a pixel with this light per component. Under HLG
    /// the weighted sum is the scene luminance, which the system gamma table
    /// turns into display luminance.
    fn luminance_of(&self, light: [u64; 3]) -> u32 {
        let weighted = weighted_mean(&constants(self.primaries).luminance_weights, light);
        match &self.system_gamma {
            Some(system_gamma) => hlg_display_luminance(system_gamma, weighted),
            None => weighted,
        }
    }
}

fn build_weighted8(table: &[u32], weights: &[u64; 3]) -> Box<[[u64; 256]; 3]> {
    let mut weighted = Box::new([[0_u64; 256]; 3]);
    for (i, &entry) in table.iter().enumerate() {
        let light = u64::from(entry);
        weighted[0][i] = weights[0] * light + HALF;
        weighted[1][i] = weights[1] * light;
        weighted[2][i] = weights[2] * light;
    }
    weighted
}

/// The weighted mean of the three components' light, with weights that sum
/// to 65,536, rounded half up.
fn weighted_mean(weights: &[u64; 3], [red, green, blue]: [u64; 3]) -> u32 {
    let sum = weights[0] * red + weights[1] * green + weights[2] * blue;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a mean of three u32 values with weights that sum to 65,536 fits u32"
    )]
    let mean = ((sum + HALF) >> FRACTION_BITS) as u32;
    mean
}

/// The display luminance of an HLG pixel from its scene luminance in units
/// of 2^-24 of nominal peak: the entry of the system gamma table at or below
/// it, plus the share of the step to the next entry, rounded half up. The
/// curve `x ^ 1.2` bends so little within one step that the line between two
/// entries stays within 8 units of 1/65,536 cd/m2 of it, and within 1.01 units
/// above 1 cd/m2.
fn hlg_display_luminance(system_gamma: &[u32], scene: u32) -> u32 {
    let step = usize::try_from(scene >> SYSTEM_GAMMA_STEP_BITS).expect("at most 65,536 steps");
    let below = system_gamma[step];
    // The scene luminance of nominal peak, 2^24, is the last entry itself.
    let Some(&above) = system_gamma.get(step + 1) else {
        return below;
    };
    let fraction = u64::from(scene & ((1 << SYSTEM_GAMMA_STEP_BITS) - 1));
    let rise = u64::from(above - below);
    let half_step = 1 << (SYSTEM_GAMMA_STEP_BITS - 1);
    let share = (rise * fraction + half_step) >> SYSTEM_GAMMA_STEP_BITS;
    below + u32::try_from(share).expect("no more than one step of a u32 table")
}

/// `R / (R + G + B) >= 4/5` without a division, on the light of
/// [`Photometer::share_light`]. A pixel without light has no red share
/// and is not a saturated red, and neither is one whose red light is below
/// zero.
pub(crate) fn is_saturated_red([red, green, blue]: [i64; 3]) -> bool {
    red > 0
        && red * SATURATED_RED_SHARE_DENOMINATOR
            >= (red + green + blue) * SATURATED_RED_SHARE_NUMERATOR
}

/// Why a frame can't be measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PhotometryError {
    /// The frame's transfer function, bit depth, range or primaries differ
    /// from the ones the photometer was built for.
    FormatMismatch,
}

impl fmt::Display for PhotometryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FormatMismatch => formatter.write_str(
                "the frame's transfer function, bit depth, range or primaries differ from the ones the photometer was built for",
            ),
        }
    }
}

impl core::error::Error for PhotometryError {}

#[cfg(test)]
mod tests {
    use super::*;
    use sha3::{Digest, Sha3_256};

    #[test]
    fn a_block_counts_as_changed_when_each_quarter_has_a_change() {
        assert!(every_quarter_changed(u64::MAX));
        assert!(every_quarter_changed(0x8000_0001_0100_0010));
        assert!(!every_quarter_changed(0));
        for quarter in 0..4_u32 {
            assert!(!every_quarter_changed(!(0xFFFF_u64 << (16 * quarter))));
        }
    }

    #[test]
    fn eight_bit_chromaticity_tables_match_independent_channel_contributions() {
        // Use the eight-bit rows of TABLE_DIGESTS in tests/photometry_tables.rs in order.
        // Each channel contributes 4X, 9Y and X + 15Y + 3Z as little-endian u64 values.
        // Independent decimal calculations at 60 and 90 digits gave the digests before the gamma 2.8
        // tables. The current ones were recomputed outside this code base from the tables pinned in
        // TABLE_DIGESTS, and the same calculation gives the earlier digests without the gamma 2.8 rows.
        for (primaries, expected) in [
            (
                Primaries::Bt709,
                "4bbfcb80f9bcf96fc7d9204b39cd0a593992358bab3a1583b2395b8170ce7f59",
            ),
            (
                Primaries::Bt601Line525,
                "b5ed5b942837e135fd209e6f9a351eeb7b38f2936ef2215ecac9d2543537eee0",
            ),
            (
                Primaries::Bt601Line625,
                "a9885ec135f707067d7f6abe2c4d750a0080610ad3f13bd554db881b209314b5",
            ),
            (
                Primaries::Bt2020,
                "53772a65c47e6fa5a7ece7e6727a65f88c27db3f1df4c698df1ba158a2e36ba7",
            ),
            (
                Primaries::P3D65,
                "191d1699774c55f4dd6544866e3d216940d90847a314e96f099fe48d73a81de7",
            ),
            (
                Primaries::P3Cinema,
                "083f60fa89399f7cea2b9260ddb243f057f609083e44fbe234f66dbd9d54dd01",
            ),
        ] {
            let mut hasher = Sha3_256::new();
            let depth = BitDepth::new(8).expect("eight bits");
            for model in [
                PhotometricModel::Srgb,
                PhotometricModel::Bt1886,
                PhotometricModel::OfcomTable,
                PhotometricModel::Gamma22,
                PhotometricModel::Gamma28,
                PhotometricModel::Pq,
                PhotometricModel::Hlg,
            ] {
                for range in [Range::Full, Range::Narrow] {
                    let meter = Photometer::new(model, depth, range, primaries);
                    hash_channel_contributions(&mut hasher, &meter);
                }
            }
            let digest: Vec<_> = hasher
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(digest.concat(), expected, "{primaries:?}");
        }
    }

    fn hash_channel_contributions(hasher: &mut Sha3_256, meter: &Photometer) {
        // Code zero still emits light on the Ofcom curve. Subtract the contributions of
        // the two channels held at zero to isolate the channel whose code varies.
        let black = meter.light(0);
        for channel in 0..3 {
            let other = meter
                .uvd_matrix()
                .map(|row| (row.iter().sum::<u64>() - row[channel]) * black);
            for code in 0..=u8::MAX {
                let mut rgb = [0; 3];
                rgb[channel] = code;
                for (value, offset) in meter.chroma8(rgb).into_iter().zip(other) {
                    hasher.update((value - offset).to_le_bytes());
                }
            }
        }
    }

    #[test]
    fn short_forms_are_those_of_the_luminance_of_each_pixel() {
        let mut seed = 0x0739_u64;
        let mut below = |limit: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % limit
        };
        let depth = BitDepth::new(8).expect("8-bit depth");
        for (model_a, model_b) in [
            (PhotometricModel::Bt1886, PhotometricModel::OfcomTable),
            (PhotometricModel::Srgb, PhotometricModel::Bt1886),
        ] {
            for range in [Range::Narrow, Range::Full] {
                let a = Photometer::new(model_a, depth, range, Primaries::Bt709);
                let b = Photometer::new(model_b, depth, range, Primaries::Bt709);
                let tables = DualPhotoTables::new(&a, &b).expect("dual tables");
                assert!(tables.short_form_fits());
                for len in (0..40).chain([1919, 1920, 3840]) {
                    let mut codes = || -> Vec<u8> {
                        (0..len)
                            .map(|_| match below(6) {
                                0 => 0,
                                1 => 255,
                                _ => u8::try_from(below(256)).expect("a code of 8 bits"),
                            })
                            .collect()
                    };
                    let [red, green, blue] = [codes(), codes(), codes()];
                    let rgb = [&red[..], &green[..], &blue[..]];
                    let expected = |photometer: &Photometer| -> Vec<i16> {
                        (0..len)
                            .map(|i| to_q_u32(photometer.luminance_u8([red[i], green[i], blue[i]])))
                            .collect()
                    };
                    let mut both = [vec![7_i16; len], vec![7_i16; len]];
                    tables.short_forms(rgb, both.each_mut().map(Vec::as_mut_slice));
                    assert_eq!(both, [expected(&a), expected(&b)], "{len} pixels");
                    let mut one = vec![7_i16; len];
                    assert!(b.short_forms(rgb, &mut one));
                    assert_eq!(one, expected(&b), "{len} pixels");
                }
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn named_instructions_shorten_8_pixels_like_the_plain_loop() {
        let mut seed = 0x0740_u64;
        let mut below = |limit: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % limit
        };
        // Weights up to the highest sum that `short_form_fits` lets through, with any limit of red
        // in the highest 8 bits of the weights of red.
        let highest = (u64::from(SHORT_FORM_BOUND) << FRACTION_BITS) - 1;
        for round in 0..20_000 {
            let scale = [highest / 3, 1 << 36, 1 << 24, 1][round % 4];
            let mut table = |limits: u64| -> [DualWeight; 256] {
                core::array::from_fn(|_| {
                    let mut value = || match below(8) {
                        0 => 0,
                        1 => scale,
                        _ => ((below(1 << 31) << 31) | below(1 << 31)) % (scale + 1),
                    };
                    let values = [value(), value()];
                    DualWeight(values.map(|value| value | ((below(256) * limits) << 56)))
                })
            };
            let weights = [table(1), table(0), table(0)];
            let weights = [&weights[0], &weights[1], &weights[2]];
            let mut codes = || -> [u8; 8] {
                core::array::from_fn(|_| u8::try_from(below(256)).expect("a code of 8 bits"))
            };
            let [r, g, b] = [codes(), codes(), codes()];
            let (mut named, mut plain) = ([[7; 8]; 2], [[7; 8]; 2]);
            short_form_8_wide(weights, [&r, &g, &b], named.each_mut());
            short_form_8_plain(
                weights,
                [&r, &g, &b],
                plain.each_mut().map(<[i16; 8]>::as_mut_slice),
            );
            assert_eq!(named, plain, "round {round}");
        }
    }

    /// Luminance, its 16-bit form, ranges and candidates of 16 pixels, per photometer.
    #[cfg(target_arch = "x86_64")]
    type Measurement = ([[u32; 16]; 2], [[i16; 16]; 2], [(u32, u32); 2], [u16; 2]);

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn named_instructions_measure_16_pixels_like_the_plain_loop() {
        fn measure(
            wide: bool,
            subset: bool,
            weights: [&[DualWeight; 256]; 3],
            rgb: [&[u8; 16]; 3],
            red: Option<RedLimits<'_>>,
        ) -> Measurement {
            let mut light = [[7; 16]; 2];
            let mut short = [[7; 16]; 2];
            let way = match (wide, subset) {
                (false, false) => measure_16_plain::<false>,
                (false, true) => measure_16_plain::<true>,
                (true, false) => measure_16_wide::<false>,
                (true, true) => measure_16_wide::<true>,
            };
            let measured = way(weights, rgb, red, light.each_mut(), short.each_mut());
            (light, short, measured.ranges, measured.candidates)
        }
        let mut seed = 0x0900_u64;
        let mut below = |limit: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % limit
        };
        // Weights up to the highest sum that `short_form_fits` lets through, with any limit of red
        // in the highest 8 bits.
        let highest = (u64::from(SHORT_FORM_BOUND) << FRACTION_BITS) - 1;
        let weight = |value: u64, limit: u64| {
            DualWeight([
                value | (limit << 56),
                (highest / 3 - value) | ((255 - limit) << 56),
            ])
        };
        for round in 0..20_000 {
            let scale = [highest / 3, 1 << 36, 1 << 24, 1][round % 4];
            let mut table = |limits: u64| -> [DualWeight; 256] {
                core::array::from_fn(|_| {
                    let value = match below(8) {
                        0 => 0,
                        1 => scale,
                        _ => ((below(1 << 31) << 31) | below(1 << 31)) % (scale + 1),
                    };
                    weight(value, below(256) * limits)
                })
            };
            let weights = [table(1), table(0), table(0)];
            // The limits sit in the weights of red alone.
            let clear =
                |t: [DualWeight; 256]| t.map(|w| DualWeight(w.0.map(|v| v & (u64::MAX >> 8))));
            let weights = [weights[0], clear(weights[1]), clear(weights[2])];
            let weights = [&weights[0], &weights[1], &weights[2]];
            let mut codes = || -> [u8; 16] {
                core::array::from_fn(|_| u8::try_from(below(256)).expect("a code of 8 bits"))
            };
            let [r, g, b] = [codes(), codes(), codes()];
            let limits = [codes(), codes()];
            let gb = core::array::from_fn(|k| g[k].max(b[k]));
            let first: Vec<u8> = (0..256).map(|i| limits[0][i % 16]).collect();
            let second: Vec<u8> = (0..256).map(|i| limits[1][i % 16]).collect();
            for red in [
                None,
                Some((&gb, None)),
                Some((&gb, Some((&first[..], &second[..])))),
            ] {
                for subset in [false, true] {
                    assert_eq!(
                        measure(true, subset, weights, [&r, &g, &b], red),
                        measure(false, subset, weights, [&r, &g, &b], red),
                        "round {round}, limits {red:?}, subset {subset}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_wide_product_keeps_the_high_half() {
        assert_eq!(wide_product(0, u128::MAX), (0, 0));
        assert_eq!(wide_product(1 << 64, 1 << 64), (1, 0));
        // (2^128 - 1)^2 = 2^256 - 2^129 + 1.
        assert_eq!(wide_product(u128::MAX, u128::MAX), (u128::MAX - 1, 1));
    }

    #[test]
    fn the_wide_sum_carries_into_the_high_half() {
        assert_eq!(wide_sum((0, u128::MAX), (0, 1)), (1, 0));
        assert_eq!(wide_sum((2, u128::MAX), (3, u128::MAX)), (6, u128::MAX - 1));
        assert_eq!(wide_sum((2, 5), (3, 7)), (5, 12));
    }

    #[test]
    fn measure_band_own_8_matches_scalar_luminance_and_own_red() {
        let depth = BitDepth::new(8).expect("8-bit depth");
        let sample = [0_u8, 1, 15, 16, 17, 64, 128, 192, 234, 235, 254, 255];
        let mut codes = Vec::new();
        for &r in &sample {
            for &g in &sample {
                for &b in &sample {
                    codes.push([r, g, b]);
                }
            }
        }
        for model in [
            PhotometricModel::Srgb,
            PhotometricModel::Bt1886,
            PhotometricModel::OfcomTable,
            PhotometricModel::Gamma22,
            PhotometricModel::Gamma28,
            PhotometricModel::PngGamma(PngGamma::new(55_556).expect("a gamma")),
            PhotometricModel::Pq,
        ] {
            for range in [Range::Narrow, Range::Full] {
                for primaries in [Primaries::Bt709, Primaries::Bt2020, Primaries::P3D65] {
                    let photometer = Photometer::new(model, depth, range, primaries);
                    let mut lum = vec![0_u32; codes.len()];
                    let mut red = vec![false; codes.len()];
                    let (min, max, any_red) = photometer
                        .measure_band_own_8(&codes, &mut lum, &mut red)
                        .expect("8-bit non-HLG uses fast tables");
                    let mut expected_min = u32::MAX;
                    let mut expected_max = 0_u32;
                    let mut expected_any_red = false;
                    for (i, &rgb) in codes.iter().enumerate() {
                        let (el, er) = photometer.luminance_and_own_red(rgb.map(u16::from));
                        assert_eq!((lum[i], red[i]), (el, er), "{model:?} {range:?} {rgb:?}");
                        expected_min = expected_min.min(el);
                        expected_max = expected_max.max(el);
                        expected_any_red |= er;
                    }
                    assert_eq!(
                        (min, max, any_red),
                        (expected_min, expected_max, expected_any_red)
                    );
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        clippy::similar_names,
        clippy::needless_range_loop,
        reason = "exhaustive dual-photometry fused lum_q differential test over 0..=255 codes"
    )]
    fn measure_strip_dual_own_8_with_blocks_bits_soa_fuses_lum_q_bit_exact() {
        let depth = BitDepth::new(8).expect("8-bit depth");
        let width = 128_usize;
        let rows = 4_usize;
        let len = width * rows;
        let blocks = len / 64;
        let bcols = width / 16;

        let pairs = [
            (PhotometricModel::Bt1886, PhotometricModel::OfcomTable),
            (PhotometricModel::Srgb, PhotometricModel::Bt1886),
        ];
        for (model_a, model_b) in pairs {
            for range in [Range::Narrow, Range::Full] {
                let pa = Photometer::new(model_a, depth, range, Primaries::Bt709);
                let pb = Photometer::new(model_b, depth, range, Primaries::Bt709);
                let dual = DualPhotoTables::new(&pa, &pb).expect("dual tables");
                let b_subset = pb.red_is_subset_of(&pa);

                // Frame 0: covers every 0..=255 code value across RGB channels.
                let mut prev_r = vec![0_u8; len];
                let mut prev_g = vec![0_u8; len];
                let mut prev_b = vec![0_u8; len];
                let mut now_r = vec![0_u8; len];
                let mut now_g = vec![0_u8; len];
                let mut now_b = vec![0_u8; len];
                for i in 0..len {
                    prev_r[i] = (i & 0xFF) as u8;
                    prev_g[i] = ((i * 3 + 17) & 0xFF) as u8;
                    prev_b[i] = ((i * 7 + 91) & 0xFF) as u8;
                    now_r[i] = prev_r[i];
                    now_g[i] = prev_g[i];
                    now_b[i] = prev_b[i];
                }
                // Mutate selected 16-pixel sub-blocks and whole 64-pixel blocks, leaving
                // block 0 completely unchanged, block 1 partially changed (sub 1 & 3),
                // block 2 all changed (including pure saturated red), etc.
                let mut mask = vec![0_u64; blocks];
                for blk in 0..blocks {
                    match blk % 4 {
                        0 => {} // completely unchanged (`blk_mask == 0`)
                        1 => {
                            // sub-blocks 1 and 3 changed; sub-blocks 0 and 2 unchanged
                            mask[blk] = (0xFFFF_u64 << 16) | (0xFFFF_u64 << 48);
                            for k in (16..32).chain(48..64) {
                                let idx = blk * 64 + k;
                                now_r[idx] = ((idx * 13 + 5) & 0xFF) as u8;
                                now_g[idx] = ((idx * 5 + 11) & 0xFF) as u8;
                                now_b[idx] = ((idx * 11 + 3) & 0xFF) as u8;
                            }
                        }
                        2 => {
                            mask[blk] = u64::MAX;
                            for k in 0..64 {
                                let idx = blk * 64 + k;
                                now_r[idx] = if k % 5 == 0 { 255 } else { (k * 4) as u8 };
                                now_g[idx] = if k % 5 == 0 { 0 } else { (k * 3) as u8 };
                                now_b[idx] = if k % 5 == 0 { 16 } else { (255 - k * 4) as u8 };
                            }
                        }
                        _ => {
                            mask[blk] = 0x0000_0000_0000_FFFF;
                            for k in 0..16 {
                                let idx = blk * 64 + k;
                                now_r[idx] = 235;
                                now_g[idx] = 235;
                                now_b[idx] = 235;
                            }
                        }
                    }
                }

                let mut prev_lum_a = vec![0_u32; len];
                let mut prev_lum_b = vec![0_u32; len];
                let mut prev_red_a = vec![0_u64; blocks];
                let mut prev_red_b = vec![0_u64; blocks];
                let mut prev_any_red_a = false;
                let mut prev_any_red_b = false;
                for i in 0..len {
                    let (la, ra) =
                        pa.luminance_and_own_red([prev_r[i], prev_g[i], prev_b[i]].map(u16::from));
                    let (lb, rb) =
                        pb.luminance_and_own_red([prev_r[i], prev_g[i], prev_b[i]].map(u16::from));
                    prev_lum_a[i] = la;
                    prev_lum_b[i] = lb;
                    if ra {
                        prev_red_a[i / 64] |= 1_u64 << (i % 64);
                        prev_any_red_a = true;
                    }
                    if rb {
                        prev_red_b[i / 64] |= 1_u64 << (i % 64);
                        prev_any_red_b = true;
                    }
                }
                let mut prev_lum_q_a = vec![0_i16; len];
                let mut prev_lum_q_b = vec![0_i16; len];
                crate::pattern::quantize_row(&prev_lum_a, &mut prev_lum_q_a);
                crate::pattern::quantize_row(&prev_lum_b, &mut prev_lum_q_b);

                let cutoffs_a = [655_360_u32, 1_310_720_u32];
                let cutoffs_b = [655_360_u32, 2_621_440_u32];

                let mut prev_blk_a = vec![(u32::MAX, 0_u32); bcols];
                let mut prev_blk_b = vec![(u32::MAX, 0_u32); bcols];
                for r in 0..rows {
                    for x in 0..width {
                        let i = r * width + x;
                        let col = x / 16;
                        prev_blk_a[col].0 = prev_blk_a[col].0.min(prev_lum_a[i]);
                        prev_blk_a[col].1 = prev_blk_a[col].1.max(prev_lum_a[i]);
                        prev_blk_b[col].0 = prev_blk_b[col].0.min(prev_lum_b[i]);
                        prev_blk_b[col].1 = prev_blk_b[col].1.max(prev_lum_b[i]);
                    }
                }
                if range == Range::Narrow {
                    assert!(
                        dual.has_red_175x_prefilter,
                        "Limited-range BT.1886+Ofcom must self-certify 1.75x red pre-filter"
                    );
                }

                for use_prev_q in [false, true] {
                    let mut lum_a = vec![0_u32; len];
                    let mut lum_b = vec![0_u32; len];
                    let mut lum_q_a = vec![0_i16; len];
                    let mut lum_q_b = vec![0_i16; len];
                    let mut red_a = vec![0_u64; blocks];
                    let mut red_b = vec![0_u64; blocks];
                    let mut blk_a = vec![(u32::MAX, 0_u32); bcols];
                    let mut blk_b = vec![(u32::MAX, 0_u32); bcols];
                    let mut mins_a = [u32::MAX; 2];
                    let mut mins_b = [u32::MAX; 2];

                    let res = pa
                        .measure_strip_dual_own_8_with_blocks_bits_soa(
                            &pb,
                            &dual,
                            b_subset,
                            &now_r,
                            &now_g,
                            &now_b,
                            width,
                            &mask,
                            &mut lum_a,
                            &mut lum_q_a,
                            &mut red_a,
                            &mut blk_a,
                            use_prev_q.then_some(prev_blk_a.as_slice()),
                            &prev_lum_a,
                            use_prev_q.then_some(prev_lum_q_a.as_slice()),
                            &prev_red_a,
                            prev_any_red_a,
                            &mut lum_b,
                            &mut lum_q_b,
                            &mut red_b,
                            &mut blk_b,
                            use_prev_q.then_some(prev_blk_b.as_slice()),
                            &prev_lum_b,
                            use_prev_q.then_some(prev_lum_q_b.as_slice()),
                            &prev_red_b,
                            prev_any_red_b,
                            &cutoffs_a,
                            &mut mins_a,
                            &cutoffs_b,
                            &mut mins_b,
                        )
                        .expect("dual SoA strip");

                    let mut exp_lum_a = vec![0_u32; len];
                    let mut exp_lum_b = vec![0_u32; len];
                    let mut exp_red_a = vec![0_u64; blocks];
                    let mut exp_red_b = vec![0_u64; blocks];
                    let mut exp_blk_a = vec![(u32::MAX, 0_u32); bcols];
                    let mut exp_blk_b = vec![(u32::MAX, 0_u32); bcols];
                    let mut exp_mins_a = [u32::MAX; 2];
                    let mut exp_mins_b = [u32::MAX; 2];
                    let mut exp_max_a = 0_u32;
                    let mut exp_max_b = 0_u32;
                    let mut exp_any_ra = false;
                    let mut exp_any_rb = false;
                    for i in 0..len {
                        let (la, ra) =
                            pa.luminance_and_own_red([now_r[i], now_g[i], now_b[i]].map(u16::from));
                        let (lb, rb) =
                            pb.luminance_and_own_red([now_r[i], now_g[i], now_b[i]].map(u16::from));
                        exp_lum_a[i] = la;
                        exp_lum_b[i] = lb;
                        exp_max_a = exp_max_a.max(la);
                        exp_max_b = exp_max_b.max(lb);
                        if ra {
                            exp_red_a[i / 64] |= 1_u64 << (i % 64);
                            exp_any_ra = true;
                        }
                        if rb {
                            exp_red_b[i / 64] |= 1_u64 << (i % 64);
                            exp_any_rb = true;
                        }
                        let col = (i % width) / 16;
                        exp_blk_a[col].0 = exp_blk_a[col].0.min(la);
                        exp_blk_a[col].1 = exp_blk_a[col].1.max(la);
                        exp_blk_b[col].0 = exp_blk_b[col].0.min(lb);
                        exp_blk_b[col].1 = exp_blk_b[col].1.max(lb);
                        for ci in 0..2 {
                            if la >= cutoffs_a[ci] {
                                exp_mins_a[ci] = exp_mins_a[ci].min(la);
                            }
                            if lb >= cutoffs_b[ci] {
                                exp_mins_b[ci] = exp_mins_b[ci].min(lb);
                            }
                        }
                    }
                    let mut exp_lum_q_a = vec![0_i16; len];
                    let mut exp_lum_q_b = vec![0_i16; len];
                    crate::pattern::quantize_row(&exp_lum_a, &mut exp_lum_q_a);
                    crate::pattern::quantize_row(&exp_lum_b, &mut exp_lum_q_b);

                    assert_eq!(
                        lum_a, exp_lum_a,
                        "{model_a:?} {range:?} prev_q={use_prev_q}"
                    );
                    assert_eq!(
                        lum_b, exp_lum_b,
                        "{model_b:?} {range:?} prev_q={use_prev_q}"
                    );
                    assert_eq!(
                        lum_q_a, exp_lum_q_a,
                        "fused lum_q_a mismatch {model_a:?} {range:?} prev_q={use_prev_q}"
                    );
                    assert_eq!(
                        lum_q_b, exp_lum_q_b,
                        "fused lum_q_b mismatch {model_b:?} {range:?} prev_q={use_prev_q}"
                    );
                    assert_eq!(red_a, exp_red_a);
                    assert_eq!(red_b, exp_red_b);
                    assert_eq!(blk_a, exp_blk_a);
                    assert_eq!(blk_b, exp_blk_b);
                    assert_eq!(mins_a, exp_mins_a);
                    assert_eq!(mins_b, exp_mins_b);
                    assert_eq!(res[0], (exp_max_a, exp_any_ra, exp_lum_a == prev_lum_a));
                    assert_eq!(res[1], (exp_max_b, exp_any_rb, exp_lum_b == prev_lum_b));
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "differential test comparing single-photometer SoA bit-packed strip against AoS and quantize_row"
    )]
    fn measure_strip_own_8_with_blocks_bits_soa_matches_aos_and_quantize_bit_exact() {
        let width = 128_usize;
        let rows = 4_usize;
        let len = width * rows;
        let num_blocks = len / 64;
        let bcols = width / 16;
        let mut rng = 0x51A0_2026_u64;
        let mut next_u8 = || -> u8 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng & 0xFF) as u8
        };
        let mut prev_codes = vec![[0_u8; 3]; len];
        let mut now_codes = vec![[0_u8; 3]; len];
        for i in 0..len {
            let p = [next_u8(), next_u8(), next_u8()];
            prev_codes[i] = p;
            // Mix unchanged blocks, saturated red pixels, and natural colours.
            now_codes[i] = if (i / 64) == 0 {
                p
            } else if i % 19 == 0 {
                [235, 16, 16]
            } else if (i / 16) % 5 == 0 {
                p
            } else {
                [next_u8(), next_u8(), next_u8()]
            };
        }
        let mut masks = vec![0_u64; num_blocks];
        for blk in 0..num_blocks {
            let mut m = 0_u64;
            for k in 0..64 {
                if prev_codes[blk * 64 + k] != now_codes[blk * 64 + k] {
                    m |= 1_u64 << k;
                }
            }
            masks[blk] = m;
        }
        let now_r: Vec<u8> = now_codes.iter().map(|c| c[0]).collect();
        let now_g: Vec<u8> = now_codes.iter().map(|c| c[1]).collect();
        let now_b: Vec<u8> = now_codes.iter().map(|c| c[2]).collect();

        for model in [PhotometricModel::OfcomTable, PhotometricModel::Bt1886] {
            for range in [Range::Narrow, Range::Full] {
                let meter = Photometer::new(
                    model,
                    BitDepth::new(8).expect("8-bit"),
                    range,
                    Primaries::Bt709,
                );
                let mut prev_lum = vec![0_u32; len];
                let mut prev_red = vec![false; len];
                let mut prev_blk = vec![(u32::MAX, 0_u32); bcols];
                let (_, prev_any_red, _) = meter
                    .measure_strip_own_8_with_blocks(
                        &prev_codes,
                        &mut prev_lum,
                        &mut prev_red,
                        width,
                        &mut prev_blk,
                        None,
                        None,
                        None,
                    )
                    .expect("aos prev");
                let mut prev_lum_q = vec![0_i16; len];
                crate::pattern::quantize_row(&prev_lum, &mut prev_lum_q);
                let mut prev_red_bits = vec![0_u64; num_blocks];
                for (blk, slot) in prev_red_bits.iter_mut().enumerate() {
                    let mut w = 0_u64;
                    for k in 0..64 {
                        if prev_red[blk * 64 + k] {
                            w |= 1_u64 << k;
                        }
                    }
                    *slot = w;
                }

                let mut exp_lum = vec![0_u32; len];
                let mut exp_red = vec![false; len];
                let mut exp_blk = vec![(u32::MAX, 0_u32); bcols];
                let exp_res = meter
                    .measure_strip_own_8_with_blocks(
                        &now_codes,
                        &mut exp_lum,
                        &mut exp_red,
                        width,
                        &mut exp_blk,
                        Some(&prev_lum),
                        Some(&prev_red),
                        Some(&masks),
                    )
                    .expect("aos now");
                let mut exp_lum_q = vec![0_i16; len];
                crate::pattern::quantize_row(&exp_lum, &mut exp_lum_q);
                let mut exp_red_bits = vec![0_u64; num_blocks];
                for (blk, slot) in exp_red_bits.iter_mut().enumerate() {
                    let mut w = 0_u64;
                    for k in 0..64 {
                        if exp_red[blk * 64 + k] {
                            w |= 1_u64 << k;
                        }
                    }
                    *slot = w;
                }

                let prefilter = meter.can_use_red_175x_prefilter();
                if range == Range::Narrow {
                    assert!(
                        prefilter,
                        "Limited-range SDR must self-certify 1.75x red pre-filter"
                    );
                }
                for use_prev_q in [false, true] {
                    let mut lum = vec![0_u32; len];
                    let mut lum_q = vec![0_i16; len];
                    let mut red_bits = vec![0_u64; num_blocks];
                    let mut blk = vec![(u32::MAX, 0_u32); bcols];
                    let res = meter
                        .measure_strip_own_8_with_blocks_bits_soa(
                            prefilter,
                            &now_r,
                            &now_g,
                            &now_b,
                            width,
                            &masks,
                            &mut lum,
                            &mut lum_q,
                            &mut red_bits,
                            &mut blk,
                            &prev_lum,
                            use_prev_q.then_some(prev_lum_q.as_slice()),
                            &prev_red_bits,
                            prev_any_red,
                        )
                        .expect("soa now");
                    assert_eq!(res, exp_res);
                    assert_eq!(lum, exp_lum);
                    assert_eq!(lum_q, exp_lum_q);
                    assert_eq!(red_bits, exp_red_bits);
                    assert_eq!(blk, exp_blk);
                }
            }
        }
    }

    /// A tile of two rows takes the block ranges of the previous frame for the pixels that neither
    /// row changed, whichever row holds the changes beside them.
    #[test]
    fn a_tile_of_two_rows_keeps_the_block_ranges_of_both_rows() {
        const WIDTH: usize = 64;
        const LEN: usize = 2 * WIDTH;
        const CUTOFFS: [u32; 1] = [80 * LUMINANCE_UNITS_PER_CD_M2];
        let depth = BitDepth::new(8).expect("8-bit depth");
        let photometer = |model| Photometer::new(model, depth, Range::Narrow, Primaries::Bt709);
        let photometers = [
            photometer(PhotometricModel::Bt1886),
            photometer(PhotometricModel::OfcomTable),
        ];
        let dual = DualPhotoTables::new(&photometers[0], &photometers[1]).expect("dual tables");
        let subset = photometers[1].red_is_subset_of(&photometers[0]);
        let light = |photometer: &Photometer, codes: &[u8]| -> Vec<u32> {
            codes
                .iter()
                .map(|&code| photometer.luminance_and_own_red([u16::from(code); 3]).0)
                .collect()
        };
        let quantized = |light: &[u32]| {
            let mut out = vec![0_i16; light.len()];
            crate::pattern::quantize_row(light, &mut out);
            out
        };
        let ranges = |light: &[u32]| -> Vec<(u32, u32)> {
            (0..WIDTH / 16)
                .map(|block| {
                    let both = (0..2).flat_map(|row| &light[row * WIDTH + block * 16..][..16]);
                    let (lo, hi) = (both.clone().min(), both.max());
                    (*lo.expect("32 pixels"), *hi.expect("32 pixels"))
                })
                .collect()
        };

        // One dark and one light row, either way round. Each bit of `changed` is 16 pixels of a row.
        for rows in [[60_u8, 200], [200, 60]] {
            let before: Vec<u8> = (0..LEN).map(|at| rows[at / WIDTH]).collect();
            let light_before = photometers.each_ref().map(|p| light(p, &before));
            let quantized_before = light_before.each_ref().map(|l| quantized(l));
            let ranges_before = light_before.each_ref().map(|l| ranges(l));
            for changed in 0..256_usize {
                let mut now = before.clone();
                let mut masks = [0_u64; 2];
                for at in (0..LEN).filter(|at| changed >> (at / 16) & 1 == 1) {
                    now[at] = 120;
                    masks[at / WIDTH] |= 1 << (at % WIDTH);
                }
                let expected = photometers.each_ref().map(|p| light(p, &now));

                let [mut light_a, mut light_b] = [[0_u32; LEN]; 2];
                let [mut quantized_a, mut quantized_b] = [[0_i16; LEN]; 2];
                let [mut red_a, mut red_b] = [[0_u64; 2]; 2];
                let [mut ranges_a, mut ranges_b] = [[(u32::MAX, 0_u32); WIDTH / 16]; 2];
                let [mut least_a, mut least_b] = [[u32::MAX]; 2];
                let measured = photometers[0]
                    .measure_strip_dual_own_8_with_blocks_bits_soa(
                        &photometers[1],
                        &dual,
                        subset,
                        &now,
                        &now,
                        &now,
                        WIDTH,
                        &masks,
                        &mut light_a,
                        &mut quantized_a,
                        &mut red_a,
                        &mut ranges_a,
                        Some(&ranges_before[0]),
                        &light_before[0],
                        Some(&quantized_before[0]),
                        &[0; 2],
                        false,
                        &mut light_b,
                        &mut quantized_b,
                        &mut red_b,
                        &mut ranges_b,
                        Some(&ranges_before[1]),
                        &light_before[1],
                        Some(&quantized_before[1]),
                        &[0; 2],
                        false,
                        &CUTOFFS,
                        &mut least_a,
                        &CUTOFFS,
                        &mut least_b,
                    )
                    .expect("8-bit codes have fast tables");

                let got = [
                    (&light_a, ranges_a, measured[0].0, least_a),
                    (&light_b, ranges_b, measured[1].0, least_b),
                ];
                for (expected, (light, got_ranges, highest, least)) in expected.iter().zip(got) {
                    let case = format!("rows {rows:?}, changed {changed:#010b}");
                    assert_eq!(light.as_slice(), expected, "{case}");
                    assert_eq!(got_ranges.as_slice(), ranges(expected), "{case}");
                    assert_eq!(Some(&highest), expected.iter().max(), "{case}");
                    let above = expected.iter().filter(|&&value| value >= CUTOFFS[0]);
                    assert_eq!(least[0], above.min().copied().unwrap_or(u32::MAX), "{case}");
                }
            }
        }
    }
}

#[test]
fn bounded_distance_matches_exact() {
    let mut rng = 7_263_948_u32;
    let mut get = || {
        rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [r, g, b, _] = rng.to_le_bytes();
        [r, g, b].map(u16::from)
    };
    for model in [PhotometricModel::Bt1886, PhotometricModel::OfcomTable] {
        let meter = Photometer::new(
            model,
            BitDepth::new(8).unwrap(),
            Range::Narrow,
            Primaries::Bt709,
        );
        for _ in 0..200_000 {
            let (a, b) = (get(), get());
            let direct = |code: [u16; 3]| meter.exact_chromaticity(code.map(|v| meter.light(v)));
            for comparison in [
                crate::rule_set::Comparison::MoreThan,
                crate::rule_set::Comparison::OrMore,
            ] {
                let d = crate::rule_set::ChromaticityDistance {
                    numerator: 1,
                    denominator: 5,
                    comparison,
                };
                assert_eq!(
                    d.separates(meter.chromaticity(a), meter.chromaticity(b)),
                    d.wide_check(direct(a), direct(b))
                );
            }
        }
    }
}
