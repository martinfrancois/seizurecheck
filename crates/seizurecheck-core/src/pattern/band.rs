//! The band of stripe periods that count, and the tile size, for one video.
//!
//! These are the only floating-point results of the pattern check. They are worked out once per
//! video, in 64-bit floats with the `libm` crate, and every later step compares integers with
//! them. `docs/adr/0095-pattern-band-of-0-41-to-18-5-cycles-per-degree.md` decides the band and
//! `docs/adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md` the
//! default viewing distances.

use crate::viewing_condition::{
    DEFAULT_DISPLAY_HEIGHT, DEFAULT_DISPLAY_WIDTH,
    DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_CSS_PIXELS,
    DEFAULT_PATTERN_VIEWING_DISTANCE_CSS_PIXELS, Length, ViewingCondition,
};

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
/// that a period fits 20 bits.
pub(crate) const CHAIN_PERIOD_UNITS: u32 = 16;

/// The band of periods and the tile size for frames of one size under one viewing condition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Band {
    /// Pixels of the frame per degree of the viewer's vision at the centre of the screen, from
    /// the stated viewing distance, or the nearest of a stated range, on the stated picture, or
    /// from the nearest default distance.
    /// The fine end is taken here.
    pub(crate) pixels_per_degree: f64,
    /// The same where the coarse end is taken: from the farthest default viewing distance or the
    /// farthest of a stated range, and for a screen stated by its diagonal on a 16:9 screen of
    /// that diagonal turned the other way. `None` for a screen stated by its width and height
    /// and seen from one distance: that one viewing gives both ends.
    pub(crate) pixels_per_degree_at_coarse_end: Option<f64>,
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
        let (pixels_per_degree, pixels_per_degree_at_coarse_end) = match viewing_condition {
            ViewingCondition::Default => {
                let scale = (f64::from(width) / f64::from(DEFAULT_DISPLAY_WIDTH))
                    .max(f64::from(height) / f64::from(DEFAULT_DISPLAY_HEIGHT));
                from_the_default_distances(scale, scale)
            }
            // At a size shown at, the page is on the default display and seen from its default
            // distances, which are in CSS pixels; only the pixels per CSS pixel change. A page
            // can stretch the file, so the fine end takes the smaller scale and the coarse end
            // the larger, and a stripe that is in the band in either direction counts, see
            // docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md.
            ViewingCondition::ShownAt(shown) => {
                let across = f64::from(width) / f64::from(shown.width().get());
                let down = f64::from(height) / f64::from(shown.height().get());
                from_the_default_distances(across.min(down), across.max(down))
            }
            // A diagonal leaves the screen's shape open. The picture of the video's own shape is
            // the largest that diagonal shows and gives the fine end. A 16:9 screen turned the
            // other way shows the video smaller, and its stripes finer, so the coarse end comes
            // from there, see docs/adr/0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md.
            ViewingCondition::Stated(stated) => {
                let on = |(screen_width, screen_height): (u64, u64), distance: Length| {
                    // The video fills the screen as far as its shape allows.
                    let pixels_per_millimetre = (f64::from(width) / millimetres(screen_width))
                        .max(f64::from(height) / millimetres(screen_height));
                    1.0 / degrees_of_one_pixel(
                        millimetres(distance.micrometres()) * pixels_per_millimetre,
                    )
                };
                // Over a range of distances the fine end comes from the nearest and the coarse
                // end from the farthest, as by default. A pattern that is in the band only from a
                // distance between the two then counts, which a check of each end would miss, see
                // docs/adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md.
                let picture = stated.picture(width, height);
                let nearest = stated.distance().nearest();
                let farthest = stated.distance().farthest_of_a_range();
                let coarse_end_screen = stated.coarse_end_screen(width, height);
                let has_a_second_viewing = farthest.is_some() || coarse_end_screen.is_some();
                (
                    on(picture, nearest),
                    has_a_second_viewing.then(|| {
                        on(
                            coarse_end_screen.unwrap_or(picture),
                            farthest.unwrap_or(nearest),
                        )
                    }),
                )
            }
        };
        let units = f64::from(u32::try_from(PERIOD_UNITS).expect("a small constant"));
        let finest = rounded(units * pixels_per_degree / FINEST_CYCLES_PER_DEGREE);
        // Stripes look finer from further away and on a smaller picture, so a coarse pair counts
        // when it is in the band from the farthest distance or on the smallest picture. With the
        // nearest distance here, a still grating of 180 pixels a pair over a 1920 x 1080 frame
        // would pass under the default viewing condition.
        let coarsest = rounded(
            units * pixels_per_degree_at_coarse_end.unwrap_or(pixels_per_degree)
                / COARSEST_CYCLES_PER_DEGREE,
        );
        let (widening, of) = SCAN_WIDENING;
        Self {
            pixels_per_degree,
            pixels_per_degree_at_coarse_end,
            finest,
            coarsest,
            coarsest_along_a_line: (coarsest * widening).div_ceil(of),
            tile: tile_side(width, height),
        }
    }
}

/// Whether the band holds every stripe that a frame of `width` x `height` has room for in a pattern of
/// `pairs` pairs, so that stretching a picture to the frame moves no pattern past the coarse end. Between
/// the first and the last edge of such a pattern lie at least `pairs - 1` periods, along a line that is
/// at most as long as a row, a column or a diagonal of the square in the frame.
#[must_use]
pub fn holds_every_coarse_stripe(
    viewing_condition: ViewingCondition,
    (width, height): (u32, u32),
    pairs: u8,
) -> bool {
    let coarsest = u128::from(Band::new(viewing_condition, width, height).coarsest);
    let longest = coarsest.saturating_mul(u128::from(pairs.saturating_sub(1)));
    let squared = |side: u32| (u128::from(side) * u128::from(PERIOD_UNITS)).pow(2);
    let line = squared(width)
        .max(squared(height))
        .max(2 * squared(width.min(height)));
    longest.saturating_pow(2) >= line
}

/// The pixels per degree of a frame with `near` pixels per CSS pixel seen from the nearest
/// default distance and `far` pixels per CSS pixel seen from the farthest, both distances in
/// CSS pixels of a 1920 x 1080 display.
#[expect(
    clippy::float_arithmetic,
    reason = "part of the band's one floating-point computation"
)]
fn from_the_default_distances(near: f64, far: f64) -> (f64, Option<f64>) {
    let nearest = f64::from(DEFAULT_PATTERN_VIEWING_DISTANCE_CSS_PIXELS);
    let farthest = f64::from(DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_CSS_PIXELS);
    (
        near / degrees_of_one_pixel(nearest),
        Some(far / degrees_of_one_pixel(farthest)),
    )
}

/// `micrometres` in millimetres, exact for a whole number of millimetres.
#[expect(
    clippy::float_arithmetic,
    clippy::cast_precision_loss,
    reason = "part of the band's one floating-point computation; a length is at most 10^9 micrometres, exact in a float"
)]
fn millimetres(micrometres: u64) -> f64 {
    micrometres as f64 / 1_000.0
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
    use super::{Band, holds_every_coarse_stripe};
    use crate::viewing_condition::{Distance, Length, LengthUnit, Screen, ViewingCondition};

    /// The rows of the band table of `docs/architecture/pattern-model.md`, whose values were
    /// worked out outside this code base.
    #[test]
    fn the_band_and_the_tile_are_those_of_the_pattern_model() {
        let stated = |distance| {
            ViewingCondition::stated(Screen::millimetres(480, 270), Length::millimetres(distance))
                .expect("a screen")
        };
        let diagonal = |diagonal, distance| {
            ViewingCondition::stated(
                Screen::Diagonal(Length::new(diagonal, LengthUnit::Inch)),
                Length::new(distance, LengthUnit::Centimetre),
            )
            .expect("a screen")
        };
        let shown_at =
            |width, height| ViewingCondition::shown_at(width, height).expect("a size above 0");
        let rows = [
            (
                ViewingCondition::Default,
                1920,
                1080,
                [783, 105_925, 114_615, 16],
            ),
            (
                ViewingCondition::Default,
                3840,
                2160,
                [1565, 211_851, 229_230, 32],
            ),
            (
                ViewingCondition::Default,
                1280,
                720,
                [522, 70_617, 76_410, 11],
            ),
            (
                ViewingCondition::Default,
                720,
                576,
                [417, 56_493, 61_128, 9],
            ),
            (
                ViewingCondition::Default,
                1080,
                1920,
                [1391, 188_312, 203_760, 28],
            ),
            (stated(432), 1920, 1080, [417, 18_831, 20_376, 16]),
            (stated(1728), 1920, 1080, [1669, 75_325, 81_505, 16]),
            // A diagonal of 27 inches seen from 70 cm: the fine end on the picture of the
            // frame's own shape, 336.222 by 597.727 mm for 1080 x 1920, and the coarse end on a
            // 16:9 screen of 27 inches turned the other way, 597.726 by 336.221 mm. A frame of
            // 1920 x 1080 gets the same band from the screen standing upright.
            (
                diagonal(685_800, 700_000),
                1080,
                1920,
                [543, 43_562, 47_136, 28],
            ),
            (
                diagonal(685_800, 700_000),
                1920,
                1080,
                [543, 43_562, 47_136, 16],
            ),
            // A size shown at scales the frame to its CSS pixels as the default display does,
            // with the default distances: two pixels per CSS pixel give the periods of a
            // 3840 x 2160 frame by default, one pixel per CSS pixel those of 1920 x 1080. The
            // tile follows the frame alone.
            (shown_at(960, 540), 1920, 1080, [1565, 211_851, 229_230, 16]),
            (
                shown_at(1920, 1080),
                1920,
                1080,
                [783, 105_925, 114_615, 16],
            ),
            (
                shown_at(3840, 2160),
                3840,
                2160,
                [783, 105_925, 114_615, 32],
            ),
            // Drawn at half its width, two pixels per CSS pixel across and one down: the fine
            // end at one, the coarse end at two. At half its height the same, the other way.
            (shown_at(960, 1080), 1920, 1080, [783, 211_851, 229_230, 16]),
            (shown_at(1920, 540), 1920, 1080, [783, 211_851, 229_230, 16]),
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

    /// The fine end of the nearest and the coarse end of the farthest distance, on one picture and
    /// for a diagonal on its two.
    #[test]
    fn a_range_of_distances_takes_its_fine_end_from_the_nearest_and_its_coarse_end_from_the_farthest()
     {
        let over = |screen, nearest, farthest| {
            let range = Distance::Range {
                nearest: Length::millimetres(nearest),
                farthest: Length::millimetres(farthest),
            };
            ViewingCondition::stated(screen, range).expect("a screen")
        };
        let diagonal = Screen::Diagonal(Length::new(685_800, LengthUnit::Inch));
        for (viewing_condition, expected) in [
            (
                over(Screen::millimetres(480, 270), 432, 1728),
                [417, 75_325, 81_505],
            ),
            (over(diagonal, 350, 700), [272, 43_562, 47_136]),
        ] {
            let band = Band::new(viewing_condition, 1920, 1080);
            assert_eq!(
                [band.finest, band.coarsest, band.coarsest_along_a_line],
                expected,
                "{viewing_condition:?}"
            );
        }
    }

    /// Five periods of 413.77 pixels, the coarse end at one pixel for each CSS pixel, are 2,068.8 pixels.
    #[test]
    fn a_frame_with_room_for_five_periods_past_the_coarse_end_holds_stripes_that_do_not_count() {
        let shown_at = |(width, height), pairs| {
            let condition = ViewingCondition::shown_at(width, height).expect("a size above 0");
            holds_every_coarse_stripe(condition, (width, height), pairs)
        };
        for (size, expected) in [
            ((2068, 1000), true),
            ((2069, 1000), false),
            ((1000, 2068), true),
            ((1000, 2069), false),
            // The diagonal of 1,462 by 1,462 pixels is 2,067.6 long, and that of 1,463 is 2,069.0.
            ((2000, 1462), true),
            ((2000, 1463), false),
        ] {
            assert_eq!(shown_at(size, 6), expected, "{size:?}");
        }
        assert!(shown_at((2069, 1000), 7));
        let default = |size| holds_every_coarse_stripe(ViewingCondition::Default, size, 6);
        assert!(default((1137, 640)) && default((640, 1137)));
        // The limit of 1 / 0.41 degrees is 25.6 mm at 600 mm, and 128 mm at 3 m.
        let screen = |distance| {
            let size = Screen::millimetres(480, 270);
            let condition = ViewingCondition::stated(size, Length::millimetres(distance));
            holds_every_coarse_stripe(condition.expect("a screen"), (1707, 960), 6)
        };
        assert!(!screen(600) && screen(3000));
    }

    /// A diagonal of a micrometre, which the command reads, gives a 16:9 screen whose short
    /// side rounds down to nothing. The side stays at a micrometre, so the band stays finite.
    #[test]
    fn a_diagonal_of_a_micrometre_gives_a_band() {
        for (width, height) in [(1920, 1080), (1080, 1920)] {
            let viewing_condition = ViewingCondition::stated(
                Screen::Diagonal(Length::new(1, LengthUnit::Millimetre)),
                Length::new(1, LengthUnit::Millimetre),
            )
            .expect("a screen");
            let band = Band::new(viewing_condition, width, height);
            assert!(
                band.finest <= band.coarsest && band.coarsest <= band.coarsest_along_a_line,
                "{width} x {height}: {band:?}"
            );
        }
    }
}
