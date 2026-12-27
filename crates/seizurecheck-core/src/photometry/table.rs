//! The lookup tables of the photometric models.
//!
//! This is the only floating-point code behind a verdict. A table has at most
//! 65,536 entries, and a test pins the SHA3-256 digest of every table, so a
//! platform that computes a different entry fails the tests. Powers come from
//! the `libm` crate, never from `std`, whose `powf` calls the platform's maths
//! library. See `docs/agents/rust-style.md` in the repository.

use super::{
    HLG_PEAK_CD_M2, HLG_SCENE_FRACTION_BITS, LUMINANCE_UNITS_PER_CD_M2, MAX_LIGHT, PQ_PEAK_CD_M2,
    PhotometricModel, SDR_WHITE_CD_M2, SYSTEM_GAMMA_STEP_BITS,
};
use crate::colour::{PngGamma, Range};
use crate::frame::BitDepth;

/// IEC 61966-2-1: signal levels up to this one are on the linear part.
const SRGB_LINEAR_LIMIT: f64 = 0.040_45;
/// IEC 61966-2-1: the slope of the linear part.
const SRGB_LINEAR_SLOPE: f64 = 12.92;
/// IEC 61966-2-1: the offset of the power part.
const SRGB_OFFSET: f64 = 0.055;
/// IEC 61966-2-1: the exponent of the power part.
const SRGB_EXPONENT: f64 = 2.4;

/// ITU-R BT.1886, Annex 1: the exponent of the reference display. ITU-R
/// BT.1702-3 Annex 2 Table 1 uses it with white at 200 cd/m2 and black at 0.
const BT1886_EXPONENT: f64 = 2.4;

/// ITU-T H.273 V4 (07/2024), Table 3, transfer code 4: an assumed display gamma of 2.2.
const GAMMA22_EXPONENT: f64 = 2.2;

/// ITU-T H.273 V4 (07/2024), Table 3, transfer code 5: an assumed display gamma of 2.8.
const GAMMA28_EXPONENT: f64 = 2.8;

/// Ofcom Guidance Notes, Section 2, Annex 1, footnote 1: a gamma of 2.2.
const OFCOM_EXPONENT: f64 = 2.2;
/// The signal voltage of nominal white in millivolts, the last row of the
/// voltage table in the same annex.
const OFCOM_WHITE_MILLIVOLTS: f64 = 700.0;
/// The voltage offset that makes a 2.2 power reproduce 30 of the 31 rows of
/// that table. A pure power reproduces one row, see
/// `docs/adr/0042-photometric-model-per-standard-and-content-type.md`.
const OFCOM_OFFSET_MILLIVOLTS: f64 = 19.0;

// The constants of the PQ curve, ITU-R BT.2100 Table 4. Each is a fraction
// with a power of two below it, so each literal is exact in binary.
/// `m1 = 2610 / 16384`.
const PQ_M1: f64 = 0.159_301_757_812_5;
/// `m2 = 2523 / 4096 * 128`.
const PQ_M2: f64 = 78.843_75;
/// `c1 = 3424 / 4096`.
const PQ_C1: f64 = 0.835_937_5;
/// `c2 = 2413 / 4096 * 32`.
const PQ_C2: f64 = 18.851_562_5;
/// `c3 = 2392 / 4096 * 32`.
const PQ_C3: f64 = 18.687_5;

/// ITU-R BT.2100 Table 5: the constant `a` of the HLG curve. `b = 1 - 4a`
/// and `c = 0.5 - a ln(4a)` follow from it.
const HLG_A: f64 = 0.178_832_77;

/// ITU-R BT.2100 Table 5: the system gamma of the HLG reference display at
/// its nominal peak of 1,000 cd/m2.
const HLG_SYSTEM_GAMMA: f64 = 1.2;

/// The light of every code value of one component under `model`, in units of
/// 1/65,536 cd/m2 for a white of that level, rounded half up.
pub(super) fn build(model: PhotometricModel, bit_depth: BitDepth, range: Range) -> Vec<u32> {
    let table: Vec<u32> = (0..=bit_depth.max_code())
        .map(|code| light(model, signal_level(code, bit_depth, range)))
        .collect();
    debug_assert!(
        table.iter().all(|&entry| entry <= MAX_LIGHT),
        "a table entry above MAX_LIGHT overflows the exact chromaticity comparison"
    );
    table
}

/// The signal level `V` of a code value: 0 at black and 1 at nominal white.
/// A level below black is black. A level above white is kept, up to the
/// highest code value; the HDR models end it at 1 in [`light`].
#[expect(
    clippy::float_arithmetic,
    reason = "table building; one IEEE 754 subtraction and division, the same on every platform"
)]
fn signal_level(code: u16, bit_depth: BitDepth, range: Range) -> f64 {
    let black = range.black(bit_depth);
    let span = f64::from(range.white(bit_depth) - black);
    f64::max((f64::from(code) - f64::from(black)) / span, 0.0)
}

/// The table entry for a signal level: the screen's light in units of
/// 1/65,536 cd/m2, rounded half up. Under HLG it is scene light in units of
/// 2^-24 of nominal peak instead. PQ and HLG levels above 1 are taken as 1.
fn light(model: PhotometricModel, level: f64) -> u32 {
    let full_scale = match model {
        PhotometricModel::Pq => PQ_PEAK_CD_M2 * LUMINANCE_UNITS_PER_CD_M2,
        PhotometricModel::Hlg => 1 << HLG_SCENE_FRACTION_BITS,
        PhotometricModel::Srgb
        | PhotometricModel::Bt1886
        | PhotometricModel::OfcomTable
        | PhotometricModel::Gamma22
        | PhotometricModel::Gamma28
        | PhotometricModel::PngGamma(_) => SDR_WHITE_CD_M2 * LUMINANCE_UNITS_PER_CD_M2,
    };
    // A level above white raised to an exponent above about 48, which a PNG can state, would
    // pass MAX_LIGHT. It is held there, as no other model comes near it.
    u32::min(
        rounded(f64::from(full_scale), relative_light(model, level)),
        MAX_LIGHT,
    )
}

/// `scale * share`, rounded half up.
#[expect(
    clippy::float_arithmetic,
    reason = "table building; one IEEE 754 multiplication and addition"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "every table entry is between 0 and MAX_LIGHT"
)]
fn rounded(scale: f64, share: f64) -> u32 {
    libm::floor(scale * share + 0.5) as u32
}

/// The PQ EOTF of ITU-R BT.2100 Table 4: the luminance of a signal level from
/// 0 to 1 as a share of 10,000 cd/m2.
#[expect(
    clippy::float_arithmetic,
    reason = "table building; IEEE 754 operations and libm functions, pinned by the digest tests"
)]
fn pq_relative_light(level: f64) -> f64 {
    let power = libm::pow(level, 1.0 / PQ_M2);
    let numerator = f64::max(power - PQ_C1, 0.0);
    libm::pow(numerator / (PQ_C2 - PQ_C3 * power), 1.0 / PQ_M1)
}

/// The inverse of the HLG OETF of ITU-R BT.2100 Table 5: the scene light of
/// a signal level from 0 to 1 as a share of the light at nominal peak.
#[expect(
    clippy::float_arithmetic,
    reason = "table building; IEEE 754 operations and libm functions, pinned by the digest tests"
)]
fn hlg_scene_light(level: f64) -> f64 {
    if level <= 0.5 {
        return level * level / 3.0;
    }
    let b = 1.0 - 4.0 * HLG_A;
    let c = 0.5 - HLG_A * libm::log(4.0 * HLG_A);
    (libm::exp((level - c) / HLG_A) + b) / 12.0
}

/// The system gamma table of the HLG reference display: for `i` from 0 to
/// 65,536, the display luminance of a grey with a scene luminance of
/// `i / 65,536` of nominal peak, `1,000 cd/m2 * (i / 65,536) ^ 1.2`, in units
/// of 1/65,536 cd/m2, rounded half up.
#[expect(
    clippy::float_arithmetic,
    reason = "table building; IEEE 754 operations and libm functions, pinned by the digest tests"
)]
pub(super) fn build_system_gamma() -> Vec<u32> {
    let steps = 1_u32 << (HLG_SCENE_FRACTION_BITS - SYSTEM_GAMMA_STEP_BITS);
    let peak = f64::from(HLG_PEAK_CD_M2 * LUMINANCE_UNITS_PER_CD_M2);
    (0..=steps)
        .map(|step| {
            rounded(
                peak,
                libm::pow(f64::from(step) / f64::from(steps), HLG_SYSTEM_GAMMA),
            )
        })
        .collect()
}

/// How many ratios of light have a step: every one below 4, in steps of 1/4,096.
const CODE_STEPS: usize = 16_384;

/// The ratios of 8-bit BT.1886 code values that give the ratios of light, and where black lies.
#[derive(Clone, Debug)]
pub(crate) struct CodeSteps {
    /// For each ratio of light `q / 4,096`, the ratio of the code values above black that give
    /// it, in steps of 1/8,192 and rounded up.
    pub(crate) steps: [u16; CODE_STEPS],
    pub(crate) black: u8,
}

impl CodeSteps {
    /// The step of the ratio `q`, which must be below 16,384. Never falls while `q` rises.
    #[inline]
    pub(crate) fn of(&self, q: u16) -> u16 {
        self.steps[usize::from(q)]
    }
}

/// Builds the table of [`CodeSteps`].
#[expect(
    clippy::float_arithmetic,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "table building; the highest step is 14,597, and a test proves the steps for every colour"
)]
pub(super) fn build_code_steps(bit_depth: BitDepth, range: Range) -> CodeSteps {
    CodeSteps {
        steps: core::array::from_fn(|q| {
            libm::ceil(8_192.0 * libm::pow(q as f64 / 4_096.0, 1.0 / BT1886_EXPONENT)) as u16
        }),
        black: range.black(bit_depth) as u8,
    }
}

/// The exponent of the display a PNG states with `gamma`: 100,000 over the value of its `gAMA`
/// chunk (PNG specification, Third Edition, 11.3.2.2 and 13.13). One IEEE 754 division.
#[expect(
    clippy::float_arithmetic,
    reason = "table building; one IEEE 754 division, the same on every platform"
)]
fn png_exponent(gamma: PngGamma) -> f64 {
    f64::from(PngGamma::SCALE) / f64::from(gamma.scaled())
}

/// The light of a signal level as a share of the light of nominal white, or
/// of nominal peak under PQ and HLG.
#[expect(
    clippy::float_arithmetic,
    reason = "table building; IEEE 754 operations and libm functions, pinned by the digest tests"
)]
fn relative_light(model: PhotometricModel, level: f64) -> f64 {
    match model {
        PhotometricModel::Srgb if level <= SRGB_LINEAR_LIMIT => level / SRGB_LINEAR_SLOPE,
        PhotometricModel::Srgb => {
            libm::pow((level + SRGB_OFFSET) / (1.0 + SRGB_OFFSET), SRGB_EXPONENT)
        }
        PhotometricModel::Bt1886 => libm::pow(level, BT1886_EXPONENT),
        PhotometricModel::Gamma22 => libm::pow(level, GAMMA22_EXPONENT),
        PhotometricModel::Gamma28 => libm::pow(level, GAMMA28_EXPONENT),
        PhotometricModel::PngGamma(gamma) => libm::pow(level, png_exponent(gamma)),
        PhotometricModel::OfcomTable => libm::pow(
            (OFCOM_WHITE_MILLIVOLTS * level + OFCOM_OFFSET_MILLIVOLTS)
                / (OFCOM_WHITE_MILLIVOLTS + OFCOM_OFFSET_MILLIVOLTS),
            OFCOM_EXPONENT,
        ),
        PhotometricModel::Pq => pq_relative_light(f64::min(level, 1.0)),
        // BT.2100's constants give a scene light a little above 1 at the
        // highest level, and 1 is the most the system gamma table covers.
        PhotometricModel::Hlg => f64::min(hlg_scene_light(f64::min(level, 1.0)), 1.0),
    }
}
