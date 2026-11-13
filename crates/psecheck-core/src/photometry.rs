//! Photometry: from R'G'B' code values to screen luminance, the saturated-red
//! flag and the chromaticity on the CIE 1976 u'v' diagram.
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

/// The largest light a lookup table may hold, 4,096 cd/m2.
///
/// The chromaticity division multiplies light by up to `9 * 65,536 * 65,536`
/// in 64 bits, which holds below 2^28.8 units. Every SDR table stays below
/// 250 cd/m2. A model for PQ, which reaches 10,000 cd/m2, has to widen that
/// division first.
pub const MAX_LIGHT: u32 = 1 << 28;

/// The u'v' diagram is measured in units of 1/65,536.
pub const CHROMATICITY_UNITS: u32 = 1 << FRACTION_BITS;

/// The fractional bits of luminance, of chromaticity and of the weights.
const FRACTION_BITS: u32 = 16;

/// Half a unit before a shift by [`FRACTION_BITS`], to round half up.
const HALF: u64 = 1 << (FRACTION_BITS - 1);

/// A saturated red has a red share R/(R+G+B) of at least 4/5 on linear light:
/// ISO 9241-391 Annex C (2014 draft) and the WCAG 2.2 definition of general
/// flash and red flash thresholds. The same definition applies under ITU-R
/// BT.1702-3, Ofcom and NHK/JBA, whose texts give no number, see
/// `docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md`.
const SATURATED_RED_SHARE_NUMERATOR: u64 = 4;
/// See [`SATURATED_RED_SHARE_NUMERATOR`].
const SATURATED_RED_SHARE_DENOMINATOR: u64 = 5;

/// The display a rule set assumes for SDR video. sRGB content does not depend
/// on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdrVideoDisplay {
    /// The reference display of ITU-R BT.1886, as ITU-R BT.1702-3 Annex 2
    /// Table 1 uses it.
    Bt1886,
    /// The display behind the voltage table of the Ofcom Guidance Notes,
    /// Section 2, Annex 1.
    OfcomTable,
}

/// How stored colour values map to the light of a screen with white at
/// [`SDR_WHITE_CD_M2`].
///
/// Which model a standard uses for which content is decided in
/// `docs/adr/0042-photometric-model-per-standard-and-content-type.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhotometricModel {
    /// The transfer function of IEC 61966-2-1.
    Srgb,
    /// A power of 2.4 with black at 0 (ITU-R BT.1886).
    Bt1886,
    /// `((v + 19) / 719) ^ 2.2` with `v` in millivolts from 0 to 700, fitted
    /// to Ofcom's voltage table.
    OfcomTable,
}

impl PhotometricModel {
    /// The model for content with this transfer function, under a rule set
    /// that assumes `display` for SDR video.
    ///
    /// # Errors
    ///
    /// [`PhotometryError::UnsupportedTransfer`] for PQ and HLG content, which
    /// has no model yet. Measuring it with an SDR model would give a verdict
    /// about the wrong luminance.
    pub fn for_content(
        transfer: Transfer,
        display: SdrVideoDisplay,
    ) -> Result<Self, PhotometryError> {
        match (transfer, display) {
            (Transfer::Srgb, _) => Ok(Self::Srgb),
            (Transfer::SdrVideo, SdrVideoDisplay::Bt1886) => Ok(Self::Bt1886),
            (Transfer::SdrVideo, SdrVideoDisplay::OfcomTable) => Ok(Self::OfcomTable),
            (Transfer::Pq | Transfer::Hlg, _) => {
                Err(PhotometryError::UnsupportedTransfer(transfer))
            }
        }
    }

    /// The transfer function of the content this model measures.
    const fn content(self) -> Transfer {
        match self {
            Self::Srgb => Transfer::Srgb,
            Self::Bt1886 | Self::OfcomTable => Transfer::SdrVideo,
        }
    }
}

/// A point on the CIE 1976 u'v' diagram, in units of 1/65,536.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chromaticity {
    /// The u' coordinate.
    pub u: u16,
    /// The v' coordinate.
    pub v: u16,
}

impl Chromaticity {
    /// The squared distance to `other`, in square units.
    ///
    /// A distance of 0.2 is 13,107.2 units, so `25 * distance_squared` equals
    /// `2^32` there. No two points are exactly that far apart, because 2^32 is
    /// not a multiple of 25: "more than 0.2" and "0.2 or more" pick the same
    /// pairs.
    #[must_use]
    pub fn distance_squared(self, other: Self) -> u64 {
        let u = u64::from(self.u.abs_diff(other.u));
        let v = u64::from(self.v.abs_diff(other.v));
        u * u + v * v
    }

    /// The chromaticity of light with these tristimulus values, or `None`
    /// when there is no light.
    const fn of_tristimulus([x, y, z]: [u64; 3]) -> Option<Self> {
        let sum = x + 15 * y + 3 * z;
        if sum == 0 {
            return None;
        }
        Some(Self {
            u: rounded_share(4 * x, sum),
            v: rounded_share(9 * y, sum),
        })
    }
}

/// `part / whole` in units of 1/65,536, rounded half up. A share above the
/// largest `u16` is limited to it; u' and v' of real light stay below 0.63.
const fn rounded_share(part: u64, whole: u64) -> u16 {
    let share = ((part << FRACTION_BITS) + whole / 2) / whole;
    if share > u16::MAX as u64 {
        return u16::MAX;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "checked against u16::MAX on the lines above"
    )]
    let share = share as u16;
    share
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

/// The numbers of one set of primaries, with D65 as white.
struct PrimaryConstants {
    /// The share of red, green and blue light in luminance, in units of
    /// 1/65,536. The three sum to 65,536, so white keeps its luminance.
    luminance_weights: [u64; 3],
    /// Linear R, G, B to CIE X, Y, Z, in units of 1/65,536.
    xyz: [[u64; 3]; 3],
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

    /// Green takes what red and blue leave of 65,536.
    const fn with_red_and_blue_weights(red: u64, blue: u64, xyz: [[u64; 3]; 3]) -> Self {
        Self {
            luminance_weights: [red, (1 << FRACTION_BITS) - red - blue, blue],
            xyz,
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
/// 13,918, 45,945 and 5,673 units.
const BT601_LINE_525: PrimaryConstants = PrimaryConstants::with_weights_of_the_matrix([
    [25_790, 23_938, 12_562],
    [13_918, 45_945, 5_673],
    [1_228, 7_336, 62_809],
]);

/// BT.601 primaries of 625-line systems (BT.470 System B, G): red 0.64, 0.33,
/// green 0.29, 0.60, blue 0.15, 0.06, white 0.3127, 0.3290. The weights come
/// from the matrix's Y row, whose rounded entries sum to 65,535: 14,549,
/// 46,312 and 4,675 units.
const BT601_LINE_625: PrimaryConstants = PrimaryConstants::with_weights_of_the_matrix([
    [28_217, 22_384, 11_688],
    [14_549, 46_311, 4_675],
    [1_323, 8_490, 61_559],
]);

/// BT.2020 primaries: red 0.708, 0.292, green 0.170, 0.797, blue 0.131, 0.046,
/// white 0.3127, 0.3290. Weights: 0.2627, 0.6780 and 0.0593 (ITU-R BT.2020-2,
/// Table 4), which give 17,216, 44,434 and 3,886 units.
const BT2020: PrimaryConstants = PrimaryConstants::with_printed_weights(
    &BT2020_LUMA_WEIGHTS,
    [
        [41_744, 9_478, 11_068],
        [17_216, 44_433, 3_886],
        [0, 1_840, 69_533],
    ],
);

fn constants(primaries: Primaries) -> &'static PrimaryConstants {
    match primaries {
        Primaries::Bt709 => &BT709,
        Primaries::Bt601Line525 => &BT601_LINE_525,
        Primaries::Bt601Line625 => &BT601_LINE_625,
        Primaries::Bt2020 => &BT2020,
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
}

impl Photometer {
    /// Builds the lookup table of `model` for code values of this depth and
    /// range.
    #[must_use]
    pub fn new(
        model: PhotometricModel,
        bit_depth: BitDepth,
        range: Range,
        primaries: Primaries,
    ) -> Self {
        Self {
            model,
            bit_depth,
            range,
            primaries,
            table: table::build(model, bit_depth, range),
        }
    }

    /// The lookup table: for each code value from 0 to the highest of the bit
    /// depth, the light of one component in units of 1/65,536 cd/m2 for a
    /// white of that level. The tests pin its SHA3-256 digest.
    #[must_use]
    pub fn table(&self) -> &[u32] {
        &self.table
    }

    /// Measures one pixel from its R'G'B' code values. A code value above the
    /// highest of the bit depth is read as the highest.
    #[must_use]
    pub fn measure(&self, rgb: [u16; 3]) -> PixelPhotometry {
        let constants = constants(self.primaries);
        let light = rgb.map(|code| self.light(code));
        PixelPhotometry {
            luminance: luminance(&constants.luminance_weights, light),
            saturated_red: is_saturated_red(light),
            chromaticity: Chromaticity::of_tristimulus(tristimulus(&constants.xyz, light)),
        }
    }

    /// The luminance of one pixel in units of 1/65,536 cd/m2, from its R'G'B'
    /// code values: the `luminance` of [`Self::measure`] without the rest.
    #[must_use]
    pub fn luminance(&self, rgb: [u16; 3]) -> u32 {
        let light = rgb.map(|code| self.light(code));
        luminance(&constants(self.primaries).luminance_weights, light)
    }

    /// The luminance and the saturated-red flag of one pixel: what
    /// [`Self::measure`] gives without the chromaticity, whose two divisions
    /// take as long as everything else together.
    #[must_use]
    pub fn luminance_and_saturated_red(&self, rgb: [u16; 3]) -> (u32, bool) {
        let light = rgb.map(|code| self.light(code));
        (
            luminance(&constants(self.primaries).luminance_weights, light),
            is_saturated_red(light),
        )
    }

    /// Where the colour of one pixel lies on the CIE 1976 u'v' diagram, or
    /// `None` for a pixel without any light: the `chromaticity` of
    /// [`Self::measure`] without the rest.
    #[must_use]
    pub fn chromaticity(&self, rgb: [u16; 3]) -> Option<Chromaticity> {
        let light = rgb.map(|code| self.light(code));
        Chromaticity::of_tristimulus(tristimulus(&constants(self.primaries).xyz, light))
    }

    /// Measures every pixel of `frame` into `planes`, replacing what they
    /// held. Y'CbCr is converted to R'G'B' first.
    ///
    /// # Errors
    ///
    /// [`PhotometryError::UnsupportedTransfer`] for a PQ or HLG frame, under
    /// any model. [`PhotometryError::FormatMismatch`] when the frame's bit
    /// depth, range or primaries differ from the ones this photometer was
    /// built for, or when its transfer function is not the one the model
    /// measures: sRGB content under a video model, video under the sRGB
    /// model. The planes are left as they were.
    pub fn measure_frame(
        &self,
        frame: &Frame,
        planes: &mut PhotometryPlanes,
    ) -> Result<(), PhotometryError> {
        let format = frame.format();
        let transfer = format.colour.transfer;
        if matches!(transfer, Transfer::Pq | Transfer::Hlg) {
            return Err(PhotometryError::UnsupportedTransfer(transfer));
        }
        if transfer != self.model.content()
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

    fn light(&self, code: u16) -> u64 {
        let index = usize::from(code.min(self.bit_depth.max_code()));
        u64::from(self.table[index])
    }
}

/// The weighted sum of the three components' light, rounded half up.
fn luminance(weights: &[u64; 3], [red, green, blue]: [u64; 3]) -> u32 {
    let sum = weights[0] * red + weights[1] * green + weights[2] * blue;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a mean of three u32 values with weights that sum to 65,536 fits u32"
    )]
    let luminance = ((sum + HALF) >> FRACTION_BITS) as u32;
    luminance
}

/// `R / (R + G + B) >= 4/5` without a division. A pixel without light has no
/// red share and is not a saturated red.
fn is_saturated_red([red, green, blue]: [u64; 3]) -> bool {
    red > 0
        && red * SATURATED_RED_SHARE_DENOMINATOR
            >= (red + green + blue) * SATURATED_RED_SHARE_NUMERATOR
}

/// Why content or a frame can't be measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhotometryError {
    /// No photometric model exists for content with this transfer function.
    UnsupportedTransfer(Transfer),
    /// The frame's transfer function, bit depth, range or primaries differ
    /// from the ones the photometer was built for.
    FormatMismatch,
}

impl fmt::Display for PhotometryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedTransfer(transfer) => write!(
                formatter,
                "{transfer} content can't be measured yet: no photometric model exists for it"
            ),
            Self::FormatMismatch => formatter.write_str(
                "the frame's transfer function, bit depth, range or primaries differ from the ones the photometer was built for",
            ),
        }
    }
}

impl core::error::Error for PhotometryError {}
