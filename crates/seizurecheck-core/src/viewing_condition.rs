//! The viewing condition: the screen size and viewing distance a verdict
//! assumes, and how large a 10 degree field of view is on the frame under
//! it.
//!
//! WCAG Success Criterion 2.3.1 and the Trace Center 2024 proposal limit
//! flashes to a quarter of any 10 degree field of the viewer's vision. A file
//! says neither how large its picture is shown nor from how far it is seen,
//! so the analysis takes a viewing condition as input and records it in the
//! result. The default and the override are decided in
//! `docs/adr/0021-viewing-condition-default-with-override.md`, the windows in
//! `docs/adr/0049-flash-area-windows-scale-with-the-frame.md`, the
//! geometry of a stated viewing condition in
//! `docs/adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md`,
//! and the field WCAG gets on a stated screen in
//! `docs/adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md`.

// The window sizes computed here decide verdicts.
#![deny(clippy::float_arithmetic)]

use core::fmt;

use crate::rule_set::VisualAngle;

/// The width in CSS pixels of the display the default viewing condition
/// assumes. Trace's test media for WCAG apply WCAG's 341 by 256 rectangle
/// to frames of this size, see
/// `docs/adr/0021-viewing-condition-default-with-override.md`.
pub const DEFAULT_DISPLAY_WIDTH: u32 = 1920;
/// The height of that display in CSS pixels.
pub const DEFAULT_DISPLAY_HEIGHT: u32 = 1080;

/// The nearest viewing distance in tenths of the picture height that the
/// default viewing condition assumes for regular patterns: 3.2 picture
/// heights, the design viewing distance of ITU-R BT.500-15 (05/2023), Table
/// 1-1, for a 1920 by 1080 picture. The fine end of the pattern band is taken
/// from here, see
/// `docs/adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md`.
/// Reports print it with the default viewing condition.
pub const DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS: u32 = 32;

/// The farthest viewing distance in picture heights that the default viewing
/// condition assumes for regular patterns: 9, the longest that a text names,
/// in section 2.1.2.1 of ITU-R BT.500-13 (01/2012) and in Annex D of ISO
/// 9241-391:2016, which cites it. Stripes look finer from further away, so the
/// coarse end of the pattern band is taken from here, see the same record.
/// Reports print it with the default viewing condition.
pub const DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_PICTURE_HEIGHTS: u32 = 9;

/// The field of view in degrees that the area limits of WCAG 2.3.1 and of
/// the Trace Center 2024 proposal are written for. An angle on a stated
/// screen is a share of a field this many degrees wide.
const FIELD_OF_VIEW_DEGREES: u32 = 10;

/// The denominator of a length per unit of viewing distance.
const GEOMETRY_UNITS: u128 = 1_000_000_000_000;

/// A rule set's 10 degree field on a stated screen: its width and height
/// per unit of viewing distance, in units of 10^-12. A screen seen from
/// 711 mm with a width of 0.2 gives a field 142.2 mm wide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatedField {
    /// The width per unit of viewing distance, in units of 10^-12.
    pub width_per_distance: u64,
    /// The height per unit of viewing distance, in units of 10^-12.
    pub height_per_distance: u64,
}

/// The side of the square with the area of a 10 degree circle seen head-on,
/// per unit of viewing distance: `sqrt(pi) * tan(5 degrees)` =
/// 0.155069618577100..., rounded down, in units of 10^-12.
const CIRCLE_SQUARE_SIDE_PER_DISTANCE: u64 = 155_069_618_577;

/// The square with the area of a 10 degree circle seen head-on. The Trace
/// Center 2024 proposal derives its 416 pixel window the same way, see
/// `docs/adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md`.
pub const SQUARE_OF_A_TEN_DEGREE_CIRCLE: StatedField = StatedField {
    width_per_distance: CIRCLE_SQUARE_SIDE_PER_DISTANCE,
    height_per_distance: CIRCLE_SQUARE_SIDE_PER_DISTANCE,
};

/// A screen and the distance it is seen from, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatedViewingCondition {
    /// In millimetres, like the two below.
    screen_width: u32,
    screen_height: u32,
    viewing_distance: u32,
}

impl StatedViewingCondition {
    /// The width of the screen's picture area in millimetres.
    #[must_use]
    pub const fn screen_width_mm(self) -> u32 {
        self.screen_width
    }

    /// The height of the screen's picture area in millimetres.
    #[must_use]
    pub const fn screen_height_mm(self) -> u32 {
        self.screen_height
    }

    /// The distance between the viewer's eyes and the screen in millimetres.
    #[must_use]
    pub const fn viewing_distance_mm(self) -> u32 {
        self.viewing_distance
    }
}

/// The screen size and viewing distance a verdict assumes.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewingCondition {
    /// Nothing is known about the screen. The video is taken to fill a
    /// display of [`DEFAULT_DISPLAY_WIDTH`] by [`DEFAULT_DISPLAY_HEIGHT`] CSS
    /// pixels as far as its shape allows, and each rule set uses its own
    /// estimate of a 10 degree field on such a display.
    #[default]
    Default,
    /// The caller stated the screen and the viewing distance. The video
    /// fills that screen as far as its shape allows, and a 10 degree field
    /// is computed for it.
    Stated(StatedViewingCondition),
}

/// Why a stated viewing condition is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ViewingConditionError {
    /// The screen has no width or no height.
    EmptyScreen,
    /// The viewing distance is zero.
    NoDistance,
}

impl fmt::Display for ViewingConditionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::EmptyScreen => "the screen needs a width and a height above 0 mm",
            Self::NoDistance => "the viewing distance must be above 0 mm",
        })
    }
}

impl core::error::Error for ViewingConditionError {}

/// A window of the frame that stands for a 10 degree field of view, in
/// pixels of the frame. It can be larger than the frame: the area limit is
/// a share of the whole window also when only a part of it fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// The width in pixels of the frame.
    pub width: u32,
    /// The height in pixels of the frame.
    pub height: u32,
}

impl Window {
    /// The pixels of the whole window.
    #[must_use]
    pub fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

/// A ratio of two whole numbers.
#[derive(Clone, Copy, Debug)]
struct Ratio {
    numerator: u128,
    denominator: u128,
}

impl Ratio {
    /// The larger of `a / b` and `c / d`.
    fn larger(a: u32, b: u32, c: u32, d: u32) -> Self {
        let (numerator, denominator) = if u64::from(a) * u64::from(d) >= u64::from(c) * u64::from(b)
        {
            (a, b)
        } else {
            (c, d)
        };
        Self {
            numerator: u128::from(numerator),
            denominator: u128::from(denominator),
        }
    }

    /// `factor` times this ratio, rounded down to a pixel count.
    fn times_rounded_down(self, factor: u128, divisor: u128) -> u32 {
        saturated(factor * self.numerator / (divisor * self.denominator))
    }

    /// `factor` times this ratio, rounded up to a pixel count.
    fn times_rounded_up(self, factor: u128, divisor: u128) -> u32 {
        saturated((factor * self.numerator).div_ceil(divisor * self.denominator))
    }
}

/// A pixel count as 32 bits. A stated screen can make a field larger than
/// any frame, and every such size behaves alike.
fn saturated(pixels: u128) -> u32 {
    u32::try_from(pixels).unwrap_or(u32::MAX)
}

/// A window of this size, at least one pixel each way.
fn at_least_one_pixel(width: u32, height: u32) -> Window {
    Window {
        width: width.max(1),
        height: height.max(1),
    }
}

impl ViewingCondition {
    /// A stated viewing condition: the width and height of the screen's
    /// picture area and the distance of the viewer's eyes from it, all in
    /// millimetres.
    ///
    /// # Errors
    ///
    /// [`ViewingConditionError`] when a value is 0.
    pub const fn stated(
        screen_width_mm: u32,
        screen_height_mm: u32,
        viewing_distance_mm: u32,
    ) -> Result<Self, ViewingConditionError> {
        if screen_width_mm == 0 || screen_height_mm == 0 {
            return Err(ViewingConditionError::EmptyScreen);
        }
        if viewing_distance_mm == 0 {
            return Err(ViewingConditionError::NoDistance);
        }
        Ok(Self::Stated(StatedViewingCondition {
            screen_width: screen_width_mm,
            screen_height: screen_height_mm,
            viewing_distance: viewing_distance_mm,
        }))
    }

    /// Whether the caller stated the screen and the viewing distance.
    #[must_use]
    pub const fn is_stated(self) -> bool {
        matches!(self, Self::Stated(_))
    }

    /// How many pixels of a frame one unit of the screen holds, when the
    /// video is shown as large as it fits: CSS pixels of the default
    /// display, or millimetres of a stated screen.
    fn frame_pixels_per_screen_unit(self, frame_width: u32, frame_height: u32) -> Ratio {
        let (screen_width, screen_height) = match self {
            Self::Default => (DEFAULT_DISPLAY_WIDTH, DEFAULT_DISPLAY_HEIGHT),
            Self::Stated(stated) => (stated.screen_width, stated.screen_height),
        };
        Ratio::larger(frame_width, screen_width, frame_height, screen_height)
    }

    /// The window of a frame that stands for a 10 degree field of view.
    ///
    /// By default it is a rule set's own estimate of `css_width` by
    /// `css_height` CSS pixels, scaled to the frame. With a stated viewing
    /// condition it is the rule set's `stated` field on the stated screen.
    /// Sizes are rounded down and are at least one pixel, so the window is
    /// never larger than the field it stands for unless that is under one
    /// pixel.
    pub(crate) fn window(
        self,
        css_width: u32,
        css_height: u32,
        stated: StatedField,
        frame_width: u32,
        frame_height: u32,
    ) -> Window {
        let Self::Stated(screen) = self else {
            return Self::default_window(css_width, css_height, frame_width, frame_height);
        };
        let scale = self.frame_pixels_per_screen_unit(frame_width, frame_height);
        let pixels = |per_distance: u64| {
            scale.times_rounded_down(
                u128::from(per_distance) * u128::from(screen.viewing_distance),
                GEOMETRY_UNITS,
            )
        };
        at_least_one_pixel(
            pixels(stated.width_per_distance),
            pixels(stated.height_per_distance),
        )
    }

    /// A window of `css_width` by `css_height` CSS pixels of the default
    /// display, scaled to the frame as [`Self::window`] does by default.
    pub(crate) fn default_window(
        css_width: u32,
        css_height: u32,
        frame_width: u32,
        frame_height: u32,
    ) -> Window {
        let scale = Self::Default.frame_pixels_per_screen_unit(frame_width, frame_height);
        at_least_one_pixel(
            scale.times_rounded_down(u128::from(css_width), 1),
            scale.times_rounded_down(u128::from(css_height), 1),
        )
    }

    /// The pixels of a frame that `angle` covers, rounded down and up.
    ///
    /// A 10 degree field is `css_field_width` CSS pixels wide by default,
    /// the width of the rule set's own estimate, and `width_per_distance`
    /// times the viewing distance on a stated screen.
    pub(crate) fn pixels_of_angle(
        self,
        angle: VisualAngle,
        css_field_width: u32,
        width_per_distance: u64,
        frame_width: u32,
        frame_height: u32,
    ) -> (u32, u32) {
        let scale = self.frame_pixels_per_screen_unit(frame_width, frame_height);
        let (field, units) = match self {
            Self::Default => (u128::from(css_field_width), 1),
            Self::Stated(screen) => (
                u128::from(width_per_distance) * u128::from(screen.viewing_distance),
                GEOMETRY_UNITS,
            ),
        };
        let factor = field * u128::from(angle.numerator());
        let divisor = units * u128::from(FIELD_OF_VIEW_DEGREES) * u128::from(angle.denominator());
        (
            scale.times_rounded_down(factor, divisor),
            scale.times_rounded_up(factor, divisor),
        )
    }
}
