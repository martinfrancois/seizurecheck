//! Photometry: from R'G'B' code values to screen luminance, the saturated-red
//! flag and the chromaticity on the CIE 1976 u'v' diagram, for SDR content
//! and for PQ and HLG content.
//!
//! `docs/architecture/analysis-model.md` in the repository is the design this
//! module implements. Everything here is integer arithmetic. The one
//! floating-point step, building a lookup table, lives in the `table`
//! submodule.

// Every number this module produces is compared with a limit of a standard,
// and a float here could differ between platforms, see
// docs/adr/0053-integer-photometry-and-pixel-counts-for-identical-verdicts.md
#![deny(clippy::float_arithmetic)]

mod table;

use core::fmt;

use crate::colour::{
    BT709_LUMA_WEIGHTS, BT2020_LUMA_WEIGHTS, LUMA_WEIGHT_DENOMINATOR, LumaWeights, Primaries,
    Range, Transfer,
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
            (Transfer::SdrVideo | Transfer::Gamma22, SdrVideoDisplay::OfcomTable) => {
                Self::OfcomTable
            }
            // A 2.4 power would read the middle greys darker than the display the content
            // states, and pass flashes that display shows. See
            // docs/adr/0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md
            (Transfer::Gamma22, SdrVideoDisplay::Bt1886) => Self::Gamma22,
            (Transfer::Pq, _) => Self::Pq,
            (Transfer::Hlg, _) => Self::Hlg,
        }
    }

    /// Whether this model measures content with this transfer function.
    const fn measures(self, transfer: Transfer) -> bool {
        match self {
            Self::Srgb => matches!(transfer, Transfer::Srgb),
            Self::Bt1886 => matches!(transfer, Transfer::SdrVideo),
            Self::OfcomTable => matches!(transfer, Transfer::SdrVideo | Transfer::Gamma22),
            Self::Gamma22 => matches!(transfer, Transfer::Gamma22),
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
    /// Contributions of each channel to the exact u'v' numerators and denominator.
    chroma8: Option<Box<[[[u64; 3]; 256]; 3]>>,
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
        let chroma8 = (table.len() == 256).then(|| {
            let xyz = constants(primaries).xyz;
            Box::new(core::array::from_fn(|axis| {
                core::array::from_fn(|code| {
                    let light = u64::from(table[code]);
                    let [x, y, z] = xyz.map(|row| row[axis] * light);
                    [4 * x, 9 * y, x + 15 * y + 3 * z]
                })
            }))
        });
        Self {
            model,
            bit_depth,
            range,
            primaries,
            table,
            system_gamma,
            weighted8,
            max_gb_excl_red8,
            chroma8,
        }
    }

    /// Exact unrounded homogeneous coordinates for an eight-bit sample.
    #[inline]
    pub(crate) fn chroma8(&self, [r, g, b]: [u8; 3]) -> [u64; 3] {
        let table = self.chroma8.as_ref().expect("8-bit photometry");
        let red = table[0][usize::from(r)];
        let green = table[1][usize::from(g)];
        let blue = table[2][usize::from(b)];
        core::array::from_fn(|i| red[i] + green[i] + blue[i])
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

    /// Each channel's contribution to the exact u' numerator, v' numerator
    /// and common denominator. The table holds 256 entries each for red,
    /// green and blue in ascending code order. Only eight-bit input uses it.
    #[must_use]
    pub fn chromaticity_table(&self) -> Option<&[[u64; 3]]> {
        self.chroma8.as_deref().map(|table| table.as_flattened())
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
        if self.chroma8.is_some() {
            let [u_numerator, v_numerator, denominator] =
                self.chroma8(rgb.map(|v| v.min(255) as u8));
            return (denominator > 0).then_some(ExactChromaticity {
                u_numerator,
                v_numerator,
                denominator,
            });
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
