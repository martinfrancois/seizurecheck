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
//! the field WCAG gets on a stated screen in
//! `docs/adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md`,
//! the units of a stated screen and distance in
//! `docs/adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md`, and the size at which
//! a web page shows the file in
//! `docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md`.

// The window sizes computed here decide verdicts.
#![deny(clippy::float_arithmetic)]

use core::fmt;
use core::num::NonZeroU32;

use crate::rule_set::VisualAngle;

/// The width in CSS pixels of the display the default viewing condition
/// assumes. Trace's test media for WCAG apply WCAG's 341 by 256 rectangle
/// to frames of this size, see
/// `docs/adr/0021-viewing-condition-default-with-override.md`.
pub const DEFAULT_DISPLAY_WIDTH: u32 = 1920;
/// The height of that display in CSS pixels.
pub const DEFAULT_DISPLAY_HEIGHT: u32 = 1080;

/// The nearest viewing distance in tenths of the picture height that the
/// default viewing condition assumes for regular patterns: 3 picture heights,
/// the shortest preferred viewing distance of ITU-R BT.500-13 (01/2012),
/// section 2.1.2.1, given there for screens 1.53 m high and more. Stripes
/// look wider from closer, so the fine end of the pattern band is taken from
/// here, see
/// `docs/adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md`.
/// Reports print it with the default viewing condition.
pub const DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS: u32 = 30;

/// The nearest viewing distance for regular patterns in CSS pixels of the
/// default display: 3 times its height, 3,240. A size shown at keeps it, see
/// `docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md`.
pub const DEFAULT_PATTERN_VIEWING_DISTANCE_CSS_PIXELS: u32 =
    DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS * DEFAULT_DISPLAY_HEIGHT / 10;

/// The farthest viewing distance in picture heights that the default viewing
/// condition assumes for regular patterns: 9, the longest that a text names,
/// in section 2.1.2.1 of ITU-R BT.500-13 (01/2012) and in Annex D of ISO
/// 9241-391:2016, which cites it. Stripes look finer from further away, so the
/// coarse end of the pattern band is taken from here, see the same record.
/// Reports print it with the default viewing condition.
pub const DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_PICTURE_HEIGHTS: u32 = 9;

/// The farthest viewing distance for regular patterns in CSS pixels of the
/// default display: 9 times its height, 9,720. A size shown at keeps it.
pub const DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_CSS_PIXELS: u32 =
    DEFAULT_FARTHEST_PATTERN_VIEWING_DISTANCE_PICTURE_HEIGHTS * DEFAULT_DISPLAY_HEIGHT;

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

/// The micrometres in a millimetre.
const MICROMETRES_PER_MILLIMETRE: u64 = 1_000;

/// The long and the short side of the screen on which the coarse end of the pattern band puts
/// a video whose screen is stated by its diagonal: 16:9, the picture shape of HDTV in ITU-R
/// BT.709-6 (06/2015), part 2, item 1.1, and of most televisions and monitors. Without it a
/// vertical video on a 16:9 screen would have stripes in the band that the picture of its own
/// shape does not, see
/// `docs/adr/0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md`.
const COARSE_END_SCREEN_SIDES: (u128, u128) = (16, 9);

/// The longest length a stated viewing condition takes, in micrometres: one
/// kilometre. No screen or viewing distance comes near it, and it keeps the
/// products of [`StatedViewingCondition::picture`] and of the window sizes
/// within 128 bits for every frame size, see
/// `docs/adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md`.
pub const LONGEST_LENGTH_MICROMETRES: u64 = 1_000_000_000;

/// A unit a length is stated in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthUnit {
    /// The millimetre, `mm`.
    Millimetre,
    /// The centimetre, `cm`.
    Centimetre,
    /// The metre, `m`.
    Metre,
    /// The inch, `in`: 25.4 mm exactly.
    Inch,
}

impl LengthUnit {
    /// Every unit, in the order a message lists them.
    pub const ALL: [Self; 4] = [Self::Millimetre, Self::Centimetre, Self::Metre, Self::Inch];

    /// The micrometres in one of this unit.
    #[must_use]
    pub const fn micrometres(self) -> u64 {
        match self {
            Self::Millimetre => MICROMETRES_PER_MILLIMETRE,
            Self::Centimetre => 10_000,
            Self::Metre => 1_000_000,
            Self::Inch => 25_400,
        }
    }

    /// The symbol written after a number, such as `in`.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Millimetre => "mm",
            Self::Centimetre => "cm",
            Self::Metre => "m",
            Self::Inch => "in",
        }
    }
}

/// A stated length: a whole number of micrometres and the unit the caller
/// gave it in, so that a report can say it as it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Length {
    micrometres: u64,
    unit: LengthUnit,
}

impl Length {
    /// `micrometres`, given in `unit`.
    #[must_use]
    pub const fn new(micrometres: u64, unit: LengthUnit) -> Self {
        Self { micrometres, unit }
    }

    /// A whole number of millimetres.
    #[must_use]
    pub fn millimetres(millimetres: u32) -> Self {
        Self::new(
            u64::from(millimetres) * MICROMETRES_PER_MILLIMETRE,
            LengthUnit::Millimetre,
        )
    }

    /// The length in micrometres.
    #[must_use]
    pub const fn micrometres(self) -> u64 {
        self.micrometres
    }

    /// The unit the length was given in.
    #[must_use]
    pub const fn unit(self) -> LengthUnit {
        self.unit
    }

    /// Whether the length is above 0 and at most [`LONGEST_LENGTH_MICROMETRES`].
    const fn in_range(self) -> bool {
        self.micrometres > 0 && self.micrometres <= LONGEST_LENGTH_MICROMETRES
    }
}

/// How the caller states the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The screen's diagonal. The picture is taken to have the frame's own
    /// shape at that diagonal, the largest picture any screen of that
    /// diagonal can show, see
    /// `docs/adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md`.
    Diagonal(Length),
    /// The width and height of the screen's picture area.
    Picture {
        /// The width.
        width: Length,
        /// The height.
        height: Length,
    },
}

impl Screen {
    /// A picture area of `width` by `height` whole millimetres.
    #[must_use]
    pub fn millimetres(width: u32, height: u32) -> Self {
        Self::Picture {
            width: Length::millimetres(width),
            height: Length::millimetres(height),
        }
    }
}

/// A screen and the distance it is seen from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatedViewingCondition {
    screen: Screen,
    distance: Length,
}

impl StatedViewingCondition {
    /// The screen as the caller stated it.
    #[must_use]
    pub const fn screen(self) -> Screen {
        self.screen
    }

    /// The distance between the viewer's eyes and the screen.
    #[must_use]
    pub const fn distance(self) -> Length {
        self.distance
    }

    /// The width and height in micrometres of the screen's picture area on
    /// which a frame of `frame_width` by `frame_height` pixels is shown as
    /// large as it fits.
    ///
    /// A stated picture area is returned as it is. A diagonal `d` gives the
    /// picture of the frame's own shape: `d * w / sqrt(w^2 + h^2)` wide and
    /// `d * h / sqrt(w^2 + h^2)` high for a frame of `w` by `h` pixels, each
    /// rounded up to a micrometre. A picture a little larger rather than
    /// smaller makes a window a little smaller and its limit lower.
    #[must_use]
    pub fn picture(self, frame_width: u32, frame_height: u32) -> (u64, u64) {
        match self.screen {
            Screen::Picture { width, height } => (width.micrometres, height.micrometres),
            Screen::Diagonal(diagonal) => {
                let diagonal = u128::from(diagonal.micrometres);
                let width = u128::from(frame_width);
                let height = u128::from(frame_height);
                // At most 10^18 times (2^32)^2, about 1.8 * 10^37, inside 128 bits. A frame of
                // no pixels, which no analysis takes, gives a picture of none.
                let squares = (width * width + height * height).max(1);
                let side = |pixels: u128| {
                    let square = (diagonal * diagonal * pixels * pixels).div_ceil(squares);
                    let root = square.isqrt();
                    let root = if root * root == square {
                        root
                    } else {
                        root + 1
                    };
                    // A side is no longer than the diagonal, which fits 64 bits.
                    u64::try_from(root).unwrap_or(u64::MAX)
                };
                (side(width), side(height))
            }
        }
    }

    /// For a screen stated by its diagonal, the width and height in micrometres of a 16:9
    /// screen of that diagonal turned the other way from a frame of `frame_width` by
    /// `frame_height` pixels: standing upright for a landscape or square frame and lying for a
    /// portrait one. Of all 16:9 screens of the diagonal it shows the frame smallest, and the
    /// coarse end of the pattern band is taken there. Each side is rounded down to a
    /// micrometre, since a screen a little smaller makes the coarse end a little coarser, but
    /// never below one micrometre, which a diagonal of a few micrometres would give and which
    /// no picture can have. `None` for a stated width and height, the one picture there is.
    #[must_use]
    pub fn coarse_end_screen(self, frame_width: u32, frame_height: u32) -> Option<(u64, u64)> {
        let Screen::Diagonal(diagonal) = self.screen else {
            return None;
        };
        let (long, short) = COARSE_END_SCREEN_SIDES;
        let diagonal = u128::from(diagonal.micrometres);
        // At most 10^18 times 256, far inside 128 bits.
        let side = |of: u128| {
            let root = (diagonal * diagonal * of * of / (long * long + short * short)).isqrt();
            // A side is shorter than the diagonal, which fits 64 bits.
            u64::try_from(root.max(1)).unwrap_or(u64::MAX)
        };
        Some(if frame_width >= frame_height {
            (side(short), side(long))
        } else {
            (side(long), side(short))
        })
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
    /// The caller stated the size in CSS pixels at which a web page draws
    /// the video's picture, stretched where that size has another shape.
    /// Each rule set uses its own estimate of a 10 degree field in CSS
    /// pixels, as by default, scaled to the frame in each direction on its
    /// own.
    ShownAt(ShownAt),
}

/// The size in CSS pixels at which a web page draws the video's picture,
/// both sides above 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShownAt {
    width: NonZeroU32,
    height: NonZeroU32,
}

impl ShownAt {
    /// The width in CSS pixels.
    #[must_use]
    pub const fn width(self) -> NonZeroU32 {
        self.width
    }

    /// The height in CSS pixels.
    #[must_use]
    pub const fn height(self) -> NonZeroU32 {
        self.height
    }
}

/// Why a stated viewing condition is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ViewingConditionError {
    /// The screen has no width or no height.
    EmptyScreen,
    /// The viewing distance is zero.
    NoDistance,
    /// A length is longer than [`LONGEST_LENGTH_MICROMETRES`].
    TooLong,
    /// A size shown at has no width or no height.
    EmptyShownSize,
}

impl fmt::Display for ViewingConditionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::EmptyScreen => "the screen needs a size above 0 mm",
            Self::NoDistance => "the viewing distance must be above 0 mm",
            Self::TooLong => "a screen or a viewing distance can be at most 1 km",
            Self::EmptyShownSize => {
                "the size shown at needs a width and a height above 0 CSS pixels"
            }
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
    fn larger(a: u64, b: u64, c: u64, d: u64) -> Self {
        let (numerator, denominator) =
            if u128::from(a) * u128::from(d) >= u128::from(c) * u128::from(b) {
                (a, b)
            } else {
                (c, d)
            };
        Self {
            numerator: u128::from(numerator),
            denominator: u128::from(denominator),
        }
    }

    /// `numerator / denominator`.
    fn of(numerator: u32, denominator: u32) -> Self {
        Self {
            numerator: u128::from(numerator),
            denominator: u128::from(denominator),
        }
    }

    /// The smaller of `a / b` and `c / d`.
    fn smaller(a: u64, b: u64, c: u64, d: u64) -> Self {
        let (numerator, denominator) =
            if u128::from(a) * u128::from(d) <= u128::from(c) * u128::from(b) {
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

/// A window of `css_width` by `css_height` CSS pixels at `scale` pixels of
/// the frame per CSS pixel, rounded down.
fn css_window(scale: Ratio, css_width: u32, css_height: u32) -> Window {
    at_least_one_pixel(
        scale.times_rounded_down(u128::from(css_width), 1),
        scale.times_rounded_down(u128::from(css_height), 1),
    )
}

/// A window of this size, at least one pixel each way.
fn at_least_one_pixel(width: u32, height: u32) -> Window {
    Window {
        width: width.max(1),
        height: height.max(1),
    }
}

impl ViewingCondition {
    /// A stated viewing condition: the screen and the distance of the
    /// viewer's eyes from it.
    ///
    /// # Errors
    ///
    /// [`ViewingConditionError`] when a length is 0 or longer than
    /// [`LONGEST_LENGTH_MICROMETRES`].
    pub fn stated(screen: Screen, distance: Length) -> Result<Self, ViewingConditionError> {
        let lengths = match screen {
            Screen::Diagonal(diagonal) => [diagonal, diagonal],
            Screen::Picture { width, height } => [width, height],
        };
        if lengths.iter().any(|length| length.micrometres == 0) {
            return Err(ViewingConditionError::EmptyScreen);
        }
        if distance.micrometres == 0 {
            return Err(ViewingConditionError::NoDistance);
        }
        if !lengths
            .iter()
            .chain([&distance])
            .all(|length| length.in_range())
        {
            return Err(ViewingConditionError::TooLong);
        }
        Ok(Self::Stated(StatedViewingCondition { screen, distance }))
    }

    /// The size in CSS pixels at which a web page shows the video.
    ///
    /// # Errors
    ///
    /// [`ViewingConditionError::EmptyShownSize`] when a side is 0.
    pub const fn shown_at(width: u32, height: u32) -> Result<Self, ViewingConditionError> {
        let (Some(width), Some(height)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Err(ViewingConditionError::EmptyShownSize);
        };
        Ok(Self::ShownAt(ShownAt { width, height }))
    }

    /// Whether the caller stated the screen and the viewing distance.
    #[must_use]
    pub const fn is_stated(self) -> bool {
        matches!(self, Self::Stated(_))
    }

    /// How many pixels of a frame one unit of the screen holds: CSS pixels
    /// of the default display or micrometres of a stated screen when the
    /// video is shown as large as it fits, or CSS pixels of the size shown
    /// at in the direction that holds fewer, which a size of another shape
    /// than the frame stretches. An angle is measured at that scale, so no
    /// more pixels count as fine than in either direction, see
    /// `docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md`.
    fn frame_pixels_per_screen_unit(self, frame_width: u32, frame_height: u32) -> Ratio {
        let (screen_width, screen_height) = match self {
            Self::Default => (
                u64::from(DEFAULT_DISPLAY_WIDTH),
                u64::from(DEFAULT_DISPLAY_HEIGHT),
            ),
            Self::ShownAt(shown) => {
                return Ratio::smaller(
                    u64::from(frame_width),
                    u64::from(shown.width.get()),
                    u64::from(frame_height),
                    u64::from(shown.height.get()),
                );
            }
            Self::Stated(stated) => stated.picture(frame_width, frame_height),
        };
        Ratio::larger(
            u64::from(frame_width),
            screen_width,
            u64::from(frame_height),
            screen_height,
        )
    }

    /// The window of a frame that stands for a 10 degree field of view.
    ///
    /// By default it is a rule set's own estimate of `css_width` by
    /// `css_height` CSS pixels, scaled to the frame from the display as far
    /// as the frame's shape allows; at a size shown at the same estimate,
    /// scaled in each direction on its own. With a stated viewing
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
        if let Self::ShownAt(shown) = self {
            // Each direction on its own: the page draws the picture at the
            // stated size, stretched where it has another shape.
            return at_least_one_pixel(
                Ratio::of(frame_width, shown.width.get())
                    .times_rounded_down(u128::from(css_width), 1),
                Ratio::of(frame_height, shown.height.get())
                    .times_rounded_down(u128::from(css_height), 1),
            );
        }
        let scale = self.frame_pixels_per_screen_unit(frame_width, frame_height);
        let Self::Stated(screen) = self else {
            return css_window(scale, css_width, css_height);
        };
        let pixels = |per_distance: u64| {
            scale.times_rounded_down(
                u128::from(per_distance) * u128::from(screen.distance.micrometres),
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
        css_window(
            Self::Default.frame_pixels_per_screen_unit(frame_width, frame_height),
            css_width,
            css_height,
        )
    }

    /// The pixels of a frame that `angle` covers, rounded down and up.
    ///
    /// A 10 degree field is `css_field_width` CSS pixels wide by default and
    /// at a size shown at, the width of the rule set's own estimate, and `width_per_distance`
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
            Self::Default | Self::ShownAt(_) => (u128::from(css_field_width), 1),
            Self::Stated(screen) => (
                u128::from(width_per_distance) * u128::from(screen.distance.micrometres),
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
