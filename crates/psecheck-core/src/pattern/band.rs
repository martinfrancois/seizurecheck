//! The band of stripe periods that count, and the tile size, for one video.
//!
//! These are the only floating-point results of the pattern check. They are worked out once per
//! video, in 64-bit floats with the `libm` crate, and every later step compares integers with
//! them. `docs/adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md` decides the band and
//! `docs/adr/0022-pattern-viewing-distance-default.md` the default viewing distance.

use crate::viewing_condition::{DEFAULT_DISPLAY_HEIGHT, DEFAULT_DISPLAY_WIDTH, ViewingCondition};

/// The default viewing distance for patterns, in heights of the default display: 3.2, the design
/// viewing distance of ITU-R BT.500 for 1920 x 1080 pictures, see
/// `docs/adr/0022-pattern-viewing-distance-default.md`. As a fraction, numerator first.
pub const DEFAULT_VIEWING_DISTANCE_PICTURE_HEIGHTS: (u32, u32) = (16, 5);

/// The finest stripes that count, in cycles per degree: where the risk curve of Wilkins,
/// Emmett and Harding (2005) reaches zero at the fine end, see
/// `docs/adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md`.
const FINEST_CYCLES_PER_DEGREE: f64 = 18.5;

/// The coarsest stripes that count, in cycles per degree, from the same curve.
const COARSEST_CYCLES_PER_DEGREE: f64 = 0.41;

/// Among the four scan directions one is always within 22.5 degrees of a stripe's normal, and
/// along it a period measures at most `1 / cos(22.5 degrees)` = 1.082 times its length. The
/// coarse limit along a scan line is widened by `277 / 256`, the next 1/256 above that factor,
/// so that no stripe inside the band is missed.
const SCAN_WIDENING: (u64, u64) = (277, 256);

/// The side of a tile at 1920 x 1080, in pixels. Tiles scale with the frame, see
/// `docs/adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md`.
const TILE_AT_DEFAULT_DISPLAY: u32 = 16;

/// The smallest side of a tile.
const SMALLEST_TILE: u32 = 8;

/// Units of a pixel in which the band's periods are given.
pub(crate) const PERIOD_UNITS: u64 = 256;

/// Units of a pixel in which a chain's mean period is held, coarser than [`PERIOD_UNITS`] so
/// that a period fits 16 bits.
pub(crate) const CHAIN_PERIOD_UNITS: u32 = 16;

/// The band of periods and the tile size for frames of one size under one viewing condition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Band {
    /// Pixels of the frame per degree of the viewer's vision at the centre of the screen.
    pub(crate) pixels_per_degree: f64,
    /// The shortest period that counts, in 1/256 pixel.
    pub(crate) finest: u64,
    /// The longest period that counts, in 1/256 pixel.
    pub(crate) coarsest: u64,
    /// The longest period that counts along a scan line, in 1/256 pixel.
    pub(crate) coarsest_along_a_line: u64,
    /// The side of the square tiles, in pixels.
    pub(crate) tile: u32,
}

impl Band {
    /// The band for frames of `width` x `height` under `viewing_condition`.
    #[expect(
        clippy::float_arithmetic,
        reason = "the band is the pattern check's one floating-point result, worked out once per video with libm, see docs/agents/rust-style.md"
    )]
    pub(crate) fn new(viewing_condition: ViewingCondition, width: u32, height: u32) -> Self {
        let pixels_per_degree = match viewing_condition {
            ViewingCondition::Default => {
                let scale = (f64::from(width) / f64::from(DEFAULT_DISPLAY_WIDTH))
                    .max(f64::from(height) / f64::from(DEFAULT_DISPLAY_HEIGHT));
                let (numerator, denominator) = DEFAULT_VIEWING_DISTANCE_PICTURE_HEIGHTS;
                // 3,456 rows, exact in a float.
                let distance =
                    f64::from(numerator * DEFAULT_DISPLAY_HEIGHT) / f64::from(denominator);
                scale / degrees_of_one_pixel(distance)
            }
            ViewingCondition::Stated(stated) => {
                let pixels_per_millimetre = (f64::from(width)
                    / f64::from(stated.screen_width_mm()))
                .max(f64::from(height) / f64::from(stated.screen_height_mm()));
                1.0 / degrees_of_one_pixel(
                    f64::from(stated.viewing_distance_mm()) * pixels_per_millimetre,
                )
            }
        };
        let units = f64::from(u32::try_from(PERIOD_UNITS).expect("a small constant"));
        let finest = rounded(units * pixels_per_degree / FINEST_CYCLES_PER_DEGREE);
        let coarsest = rounded(units * pixels_per_degree / COARSEST_CYCLES_PER_DEGREE);
        let (widening, of) = SCAN_WIDENING;
        Self {
            pixels_per_degree,
            finest,
            coarsest,
            coarsest_along_a_line: (coarsest * widening).div_ceil(of),
            tile: tile_side(width, height),
        }
    }
}

/// The angle in degrees that one unit seen head-on from `distance` units subtends.
#[expect(
    clippy::float_arithmetic,
    reason = "part of the band's one floating-point computation"
)]
fn degrees_of_one_pixel(distance: f64) -> f64 {
    (2.0 * libm::atan(1.0 / (2.0 * distance))).to_degrees()
}

/// A positive float rounded half up to a whole number.
#[expect(
    clippy::float_arithmetic,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "part of the band's one floating-point computation; the value is positive and far below 2^64"
)]
fn rounded(value: f64) -> u64 {
    libm::floor(value + 0.5) as u64
}

/// The side of a tile: [`TILE_AT_DEFAULT_DISPLAY`] scaled with the frame and rounded half up, and
/// at least [`SMALLEST_TILE`]. The scale is the larger of the frame's width and height against
/// the default display, so the tile depends on the frame's size alone.
fn tile_side(width: u32, height: u32) -> u32 {
    let scaled = |length: u32, display: u32| {
        let length = u64::from(length) * u64::from(TILE_AT_DEFAULT_DISPLAY);
        let display = u64::from(display);
        u32::try_from((2 * length + display) / (2 * display)).unwrap_or(u32::MAX)
    };
    SMALLEST_TILE
        .max(scaled(width, DEFAULT_DISPLAY_WIDTH))
        .max(scaled(height, DEFAULT_DISPLAY_HEIGHT))
}

#[cfg(test)]
mod tests {
    use super::Band;
    use crate::viewing_condition::ViewingCondition;

    /// The rows of the band table of `docs/architecture/pattern-model.md`, whose values were
    /// worked out outside this code base.
    #[test]
    fn the_band_and_the_tile_are_those_of_the_pattern_model() {
        let stated = |distance| ViewingCondition::stated(480, 270, distance).expect("a screen");
        let rows = [
            (
                ViewingCondition::Default,
                1920,
                1080,
                [835, 37_662, 40_752, 16],
            ),
            (
                ViewingCondition::Default,
                3840,
                2160,
                [1669, 75_325, 81_505, 32],
            ),
            (
                ViewingCondition::Default,
                1280,
                720,
                [556, 25_108, 27_168, 11],
            ),
            (
                ViewingCondition::Default,
                720,
                576,
                [445, 20_087, 21_735, 9],
            ),
            (
                ViewingCondition::Default,
                1080,
                1920,
                [1484, 66_955, 72_448, 28],
            ),
            (stated(432), 1920, 1080, [417, 18_831, 20_376, 16]),
            (stated(1728), 1920, 1080, [1669, 75_325, 81_505, 16]),
        ];
        for (viewing_condition, width, height, expected) in rows {
            let band = Band::new(viewing_condition, width, height);
            assert_eq!(
                [
                    band.finest,
                    band.coarsest,
                    band.coarsest_along_a_line,
                    u64::from(band.tile)
                ],
                expected,
                "{width} x {height} under {viewing_condition:?}"
            );
        }
    }
}
