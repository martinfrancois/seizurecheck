//! The lookup tables of the photometric models.
//!
//! This is the only floating-point code behind a verdict. A table has at most
//! 65,536 entries, and a test pins the SHA3-256 digest of every table, so a
//! platform that computes a different entry fails the tests. Powers come from
//! the `libm` crate, never from `std`, whose `powf` calls the platform's maths
//! library. See `docs/agents/rust-style.md` in the repository.

use super::{LUMINANCE_UNITS_PER_CD_M2, MAX_LIGHT, PhotometricModel, SDR_WHITE_CD_M2};
use crate::colour::{NARROW_RANGE_BLACK_8_BIT, NARROW_RANGE_LUMA_SPAN_8_BIT, Range};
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

/// Ofcom Guidance Notes, Section 2, Annex 1, footnote 1: a gamma of 2.2.
const OFCOM_EXPONENT: f64 = 2.2;
/// The signal voltage of nominal white in millivolts, the last row of the
/// voltage table in the same annex.
const OFCOM_WHITE_MILLIVOLTS: f64 = 700.0;
/// The voltage offset that makes a 2.2 power reproduce 30 of the 31 rows of
/// that table. A pure power reproduces one row, see
/// `docs/adr/0042-photometric-model-per-standard-and-content-type.md`.
const OFCOM_OFFSET_MILLIVOLTS: f64 = 19.0;

/// The light of every code value of one component under `model`, in units of
/// 1/65,536 cd/m2 for a white of that level, rounded half up.
pub(super) fn build(model: PhotometricModel, bit_depth: BitDepth, range: Range) -> Vec<u32> {
    let table: Vec<u32> = (0..=bit_depth.max_code())
        .map(|code| light(model, signal_level(code, bit_depth, range)))
        .collect();
    debug_assert!(
        table.iter().all(|&entry| entry <= MAX_LIGHT),
        "a table entry above MAX_LIGHT overflows the chromaticity division"
    );
    table
}

/// The signal level `V` of a code value: 0 at black and 1 at nominal white.
/// A level below black is black. A level above white is kept, up to the
/// highest code value.
#[expect(
    clippy::float_arithmetic,
    reason = "table building; one IEEE 754 subtraction and division, the same on every platform"
)]
fn signal_level(code: u16, bit_depth: BitDepth, range: Range) -> f64 {
    let code = f64::from(code);
    match range {
        Range::Full => code / f64::from(bit_depth.max_code()),
        Range::Narrow => {
            let scale = 1_u32 << (bit_depth.bits() - BitDepth::MIN);
            let black = f64::from(NARROW_RANGE_BLACK_8_BIT * scale);
            let span = f64::from(NARROW_RANGE_LUMA_SPAN_8_BIT * scale);
            f64::max((code - black) / span, 0.0)
        }
    }
}

/// The table entry for a signal level: the screen's light in units of
/// 1/65,536 cd/m2, rounded half up.
#[expect(
    clippy::float_arithmetic,
    reason = "table building; IEEE 754 operations and libm functions, pinned by the digest tests"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the light of an SDR screen is between 0 and 2^28 units"
)]
fn light(model: PhotometricModel, level: f64) -> u32 {
    let white = f64::from(SDR_WHITE_CD_M2 * LUMINANCE_UNITS_PER_CD_M2);
    libm::floor(white * relative_light(model, level) + 0.5) as u32
}

/// The light of a signal level as a share of the light of nominal white.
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
        PhotometricModel::OfcomTable => libm::pow(
            (OFCOM_WHITE_MILLIVOLTS * level + OFCOM_OFFSET_MILLIVOLTS)
                / (OFCOM_WHITE_MILLIVOLTS + OFCOM_OFFSET_MILLIVOLTS),
            OFCOM_EXPONENT,
        ),
    }
}
