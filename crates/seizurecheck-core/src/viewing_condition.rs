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

use crate::photometry::wide_product;
use crate::rule_set::{AreaLimit, Comparison, VisualAngle};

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

/// The solid angle in millionths of a steradian above which a flash within
/// a rule set's share of the frame is large in the view: the 0.006 sr of the
/// consensus of 2005 (doi 10.1111/j.1528-1167.2005.31305.x). A quarter of the
/// television picture that the share comes from covers 0.0068 sr, see
/// `docs/adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md`.
pub const LARGE_IN_VIEW_MICROSTERADIANS: u32 = 6_000;

/// The millionths of a steradian in one.
const MICROSTERADIANS: u128 = 1_000_000;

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

/// The height of a 10 degree circle seen head-on, per unit of viewing
/// distance: `2 * tan(5 degrees)` = 0.174977327051848..., rounded down, in
/// units of 10^-12.
const CIRCLE_DIAMETER_PER_DISTANCE: u64 = 174_977_327_051;

/// The width of a rectangle as high as a 10 degree circle and of its area,
/// per unit of viewing distance: `pi / 2 * tan(5 degrees)` =
/// 0.137426871302716..., rounded down, in units of 10^-12.
const CIRCLE_RECTANGLE_WIDTH_PER_DISTANCE: u64 = 137_426_871_302;

/// The rectangle as high as a 10 degree circle seen head-on and of its area,
/// standing up: a column through the middle of the circle holds a quarter of
/// it about as soon as a column of this rectangle does, see
/// `docs/adr/0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md`.
pub const TEN_DEGREE_CIRCLE_STANDING: StatedField = StatedField {
    width_per_distance: CIRCLE_RECTANGLE_WIDTH_PER_DISTANCE,
    height_per_distance: CIRCLE_DIAMETER_PER_DISTANCE,
};

/// [`TEN_DEGREE_CIRCLE_STANDING`] lying down, for a band of rows.
pub const TEN_DEGREE_CIRCLE_LYING: StatedField = StatedField {
    width_per_distance: CIRCLE_DIAMETER_PER_DISTANCE,
    height_per_distance: CIRCLE_RECTANGLE_WIDTH_PER_DISTANCE,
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

/// How far the viewers' eyes are from the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distance {
    /// Every viewer sits at one distance.
    One(Length),
    /// The viewers sit at any distance between two, see
    /// `docs/adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md`.
    Range {
        /// The nearest distance.
        nearest: Length,
        /// The farthest distance, longer than the nearest.
        farthest: Length,
    },
}

impl Distance {
    /// The one distance, or the nearest of a range.
    #[must_use]
    pub const fn nearest(self) -> Length {
        match self {
            Self::One(distance)
            | Self::Range {
                nearest: distance, ..
            } => distance,
        }
    }

    /// The farthest distance of a range, or `None` for one distance.
    #[must_use]
    pub const fn farthest_of_a_range(self) -> Option<Length> {
        match self {
            Self::One(_) => None,
            Self::Range { farthest, .. } => Some(farthest),
        }
    }
}

impl From<Length> for Distance {
    fn from(distance: Length) -> Self {
        Self::One(distance)
    }
}

/// A screen and the distance, or the range of distances, it is seen from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatedViewingCondition {
    screen: Screen,
    distance: Distance,
}

impl StatedViewingCondition {
    /// The screen as the caller stated it.
    #[must_use]
    pub const fn screen(self) -> Screen {
        self.screen
    }

    /// The distance between the viewers' eyes and the screen, or the range of distances.
    #[must_use]
    pub const fn distance(self) -> Distance {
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
    /// The farthest distance of a range is not longer than the nearest.
    FarthestNotFarther,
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
            Self::FarthestNotFarther => {
                "the farthest viewing distance of a range must be longer than the nearest"
            }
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
/// a share of the whole field also when only a part of the window fits.
///
/// The field rarely covers whole pixels of the frame. The window is the
/// field's width and height rounded up, so that it holds every pixel the
/// field reaches into when an edge of the field lies on an edge of a pixel,
/// and the area limit is a share of the field's own area, not of the
/// window's pixels, see
/// `docs/adr/0444-a-flash-window-holds-every-pixel-its-field-reaches-into.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// The width in pixels of the frame.
    pub width: u32,
    /// The height in pixels of the frame.
    pub height: u32,
    /// See [`Self::field_pixels`].
    field_pixels: u64,
}

impl Window {
    /// A window that is its own field, such as the whole frame.
    #[must_use]
    pub fn whole(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            field_pixels: u64::from(width) * u64::from(height),
        }
    }

    /// The area of the field the window stands for, in whole pixels of the
    /// frame, which the area limit is a share of. It is rounded so that a
    /// count of whole pixels breaks the limit exactly when it breaks the
    /// limit's share of the field's exact area, see `Field::window_for`.
    #[must_use]
    pub const fn field_pixels(self) -> u64 {
        self.field_pixels
    }

    /// The pixels of the whole window.
    #[must_use]
    pub fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

/// A 10 degree field on the frame: its width and height in pixels of the
/// frame as exact fractions, each at most `u32::MAX` pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Field {
    width: FieldLength,
    height: FieldLength,
    /// The width rounded up to whole pixels, at least 1.
    window_width: u32,
    /// The height rounded up to whole pixels, at least 1.
    window_height: u32,
}

/// A length in pixels of the frame, `numerator / denominator`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FieldLength {
    numerator: u128,
    denominator: u128,
}

/// A length of `factor / divisor` units at `scale` pixels per unit: its
/// whole pixels rounded up, at least 1 and at most `u32::MAX`, and the
/// exact length, at most `u32::MAX` pixels.
fn field_length(scale: Ratio, factor: u128, divisor: u128) -> (u32, FieldLength) {
    let numerator = factor * scale.numerator;
    let denominator = divisor * scale.denominator;
    let whole = numerator / denominator;
    let rest = numerator % denominator;
    let rounded_up = saturated(whole + u128::from(rest != 0)).max(1);
    if whole >= u128::from(u32::MAX) {
        let longest = FieldLength {
            numerator: u128::from(u32::MAX),
            denominator: 1,
        };
        return (rounded_up, longest);
    }
    (
        rounded_up,
        FieldLength {
            numerator,
            denominator,
        },
    )
}

/// The area of `width` by `height` in whole pixels, rounded down, and
/// whether a part of a pixel is left over. It is exact: the product of the
/// numerators takes 256 bits, divided by one denominator and then by the
/// other, which rounds down as dividing by their product would.
fn area(width: FieldLength, height: FieldLength) -> (u128, bool) {
    let product = wide_product(width.numerator, height.numerator);
    let (quotient, first_rest) = wide_divided(product, width.denominator);
    let ((high, whole), second_rest) = wide_divided(quotient, height.denominator);
    let whole = if high == 0 { whole } else { u128::MAX };
    (whole, first_rest != 0 || second_rest != 0)
}

/// A 256-bit number, as its high and low halves, divided by `divisor`,
/// which is above 0: the quotient as its high and low halves, and the rest.
fn wide_divided((high, low): (u128, u128), divisor: u128) -> ((u128, u128), u128) {
    let quotient_high = high / divisor;
    let mut rest = high % divisor;
    let mut quotient_low = 0_u128;
    for bit in (0..u128::BITS).rev() {
        // The rest stays below the divisor, so doubling it and adding a bit
        // stays below twice the divisor: one subtraction brings it back. A
        // bit shifted out of the top is 2^128, more than any divisor.
        let carried = rest >> (u128::BITS - 1) == 1;
        rest = (rest << 1) | ((low >> bit) & 1);
        if carried || rest >= divisor {
            rest = rest.wrapping_sub(divisor);
            quotient_low |= 1 << bit;
        }
    }
    ((quotient_high, quotient_low), rest)
}

impl Field {
    /// The field of `width` by `height` units at `width_scale` and
    /// `height_scale` pixels per unit, each length `factor / divisor` units.
    fn of(
        (width_scale, width_factor): (Ratio, u128),
        (height_scale, height_factor): (Ratio, u128),
        divisor: u128,
    ) -> Self {
        let (window_width, width) = field_length(width_scale, width_factor, divisor);
        let (window_height, height) = field_length(height_scale, height_factor, divisor);
        Self {
            width,
            height,
            window_width,
            window_height,
        }
    }

    /// The window that holds this field, for an area limit that is a share
    /// of it.
    ///
    /// The area limit compares `pixels * denominator` with
    /// `field * numerator`. Where the share reduces to one over a whole
    /// number `k`, as a quarter does, that is `pixels * k` against the field,
    /// and `pixels * k` is whole: it is more than the field exactly when it
    /// is more than the field rounded down, and as large or larger exactly
    /// when it is as large as the field rounded up. So the field's pixels are
    /// rounded down for a limit broken by more than it and up for one broken
    /// by the limit itself. Any other share gets the field rounded down, the
    /// strict side.
    pub(crate) fn window_for(self, limit: &AreaLimit) -> Window {
        let (whole, has_fraction) = area(self.width, self.height);
        let one_over_whole =
            limit.numerator != 0 && limit.denominator.is_multiple_of(limit.numerator);
        let rounded_up = one_over_whole && limit.comparison == Comparison::OrMore;
        let field_pixels = whole.saturating_add(u128::from(rounded_up && has_fraction));
        Window {
            width: self.window_width,
            height: self.window_height,
            // A field under one pixel still counts one, as its window does,
            // so that no share of it divides by zero. A flashing pixel breaks
            // a share of one pixel just as it breaks a share of less.
            field_pixels: u64::try_from(field_pixels).unwrap_or(u64::MAX).max(1),
        }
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
    Window::whole(width.max(1), height.max(1))
}

impl ViewingCondition {
    /// The width and height of the screen, or of the place on a web page, that shows the video, in
    /// one unit. `None` for a screen stated by its diagonal, which leaves its shape open.
    #[must_use]
    pub fn screen_shape(self) -> Option<(u64, u64)> {
        match self {
            Self::Default => Some((
                u64::from(DEFAULT_DISPLAY_WIDTH),
                u64::from(DEFAULT_DISPLAY_HEIGHT),
            )),
            Self::ShownAt(shown) => {
                Some((u64::from(shown.width.get()), u64::from(shown.height.get())))
            }
            Self::Stated(stated) => match stated.screen {
                Screen::Picture { width, height } => Some((width.micrometres, height.micrometres)),
                Screen::Diagonal(_) => None,
            },
        }
    }

    /// A stated viewing condition: the screen and the distance of the
    /// viewer's eyes from it, one [`Length`] or a range of distances.
    ///
    /// # Errors
    ///
    /// [`ViewingConditionError`] when a length is 0 or longer than
    /// [`LONGEST_LENGTH_MICROMETRES`], or when the farthest distance of a
    /// range is not longer than the nearest.
    pub fn stated(
        screen: Screen,
        distance: impl Into<Distance>,
    ) -> Result<Self, ViewingConditionError> {
        let distance = distance.into();
        let nearest = distance.nearest();
        let farthest = distance.farthest_of_a_range();
        let lengths = match screen {
            Screen::Diagonal(diagonal) => [diagonal, diagonal],
            Screen::Picture { width, height } => [width, height],
        };
        if lengths.iter().any(|length| length.micrometres == 0) {
            return Err(ViewingConditionError::EmptyScreen);
        }
        if nearest.micrometres == 0 || farthest.is_some_and(|length| length.micrometres == 0) {
            return Err(ViewingConditionError::NoDistance);
        }
        if !lengths
            .iter()
            .chain([&nearest])
            .chain(&farthest)
            .all(|length| length.in_range())
        {
            return Err(ViewingConditionError::TooLong);
        }
        if farthest.is_some_and(|farthest| farthest.micrometres <= nearest.micrometres) {
            return Err(ViewingConditionError::FarthestNotFarther);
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

    /// For a stated range of distances, the same screen seen from the
    /// farthest one alone. `None` under any other viewing condition.
    pub(crate) fn at_the_farthest_distance(self) -> Option<Self> {
        let Self::Stated(StatedViewingCondition { screen, distance }) = self else {
            return None;
        };
        let farthest = distance.farthest_of_a_range()?;
        Some(Self::Stated(StatedViewingCondition {
            screen,
            distance: farthest.into(),
        }))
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

    /// How many pixels of a frame one unit of the screen holds across and
    /// down. They differ only at a size shown at that stretches the frame.
    fn frame_pixels_per_screen_unit_each_way(
        self,
        frame_width: u32,
        frame_height: u32,
    ) -> [Ratio; 2] {
        if let Self::ShownAt(shown) = self {
            return [
                Ratio::of(frame_width, shown.width.get()),
                Ratio::of(frame_height, shown.height.get()),
            ];
        }
        [self.frame_pixels_per_screen_unit(frame_width, frame_height); 2]
    }

    /// The square of the nearest viewing distance, in units of the screen.
    fn squared_distance(self) -> u128 {
        let distance = match self {
            Self::Default | Self::ShownAt(_) => {
                u128::from(DEFAULT_PATTERN_VIEWING_DISTANCE_CSS_PIXELS)
            }
            Self::Stated(stated) => u128::from(stated.distance.nearest().micrometres),
        };
        distance * distance
    }

    /// The most pixels of a frame that together cover no more than
    /// `microsteradians` of the view, see [`Self::microsteradians`].
    pub(crate) fn most_pixels_within(
        self,
        microsteradians: u32,
        frame_width: u32,
        frame_height: u32,
    ) -> u64 {
        let [across, down] = self.frame_pixels_per_screen_unit_each_way(frame_width, frame_height);
        // At most 2^32 * 10^18 and 2^64, then 10^6 and 10^18: each inside
        // 128 bits.
        let product = wide_product(
            u128::from(microsteradians) * self.squared_distance(),
            across.numerator * down.numerator,
        );
        let ((high, pixels), _) = wide_divided(
            product,
            MICROSTERADIANS * across.denominator * down.denominator,
        );
        if high == 0 {
            u64::try_from(pixels).unwrap_or(u64::MAX)
        } else {
            u64::MAX
        }
    }

    /// The solid angle in millionths of a steradian, rounded up, that
    /// `pixels` of a frame cover in the middle of the view from the nearest
    /// viewing distance: 3 picture heights by default, the stated one, or the
    /// nearest of a stated range. It
    /// is their area on the screen over the square of the distance, which is
    /// a little more than the solid angle of a disc of that area.
    #[must_use]
    pub fn microsteradians(self, pixels: u64, frame_width: u32, frame_height: u32) -> u64 {
        let [across, down] = self.frame_pixels_per_screen_unit_each_way(frame_width, frame_height);
        let product = wide_product(
            u128::from(pixels) * MICROSTERADIANS,
            across.denominator * down.denominator,
        );
        let (quotient, first_rest) = wide_divided(product, self.squared_distance());
        // A frame of no pixels, which no analysis takes, covers nothing.
        let per_unit = (across.numerator * down.numerator).max(1);
        let ((high, whole), second_rest) = wide_divided(quotient, per_unit);
        let up = u64::from(first_rest != 0 || second_rest != 0);
        if high == 0 {
            u64::try_from(whole).map_or(u64::MAX, |whole| whole.saturating_add(up))
        } else {
            u64::MAX
        }
    }

    /// The 10 degree field of view on a frame.
    ///
    /// By default it is a rule set's own estimate of `css_width` by
    /// `css_height` CSS pixels, scaled to the frame from the display as far
    /// as the frame's shape allows; at a size shown at the same estimate,
    /// scaled in each direction on its own. With a stated viewing
    /// condition it is the rule set's `stated` field on the stated screen,
    /// seen from the one distance or the nearest of a range.
    pub(crate) fn field(
        self,
        css_width: u32,
        css_height: u32,
        stated: StatedField,
        frame_width: u32,
        frame_height: u32,
    ) -> Field {
        if let Self::ShownAt(shown) = self {
            // Each direction on its own: the page draws the picture at the
            // stated size, stretched where it has another shape.
            return Field::of(
                (
                    Ratio::of(frame_width, shown.width.get()),
                    u128::from(css_width),
                ),
                (
                    Ratio::of(frame_height, shown.height.get()),
                    u128::from(css_height),
                ),
                1,
            );
        }
        let scale = self.frame_pixels_per_screen_unit(frame_width, frame_height);
        let Self::Stated(screen) = self else {
            return Field::of(
                (scale, u128::from(css_width)),
                (scale, u128::from(css_height)),
                1,
            );
        };
        let length = |per_distance: u64| {
            (
                scale,
                u128::from(per_distance) * u128::from(screen.distance.nearest().micrometres),
            )
        };
        Field::of(
            length(stated.width_per_distance),
            length(stated.height_per_distance),
            GEOMETRY_UNITS,
        )
    }

    /// A window of `css_width` by `css_height` CSS pixels of the default
    /// display, scaled to the frame as the default viewing condition scales
    /// a field, and rounded down.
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
    /// times the viewing distance on a stated screen, for a range of distances the nearest.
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
                u128::from(width_per_distance) * u128::from(screen.distance.nearest().micrometres),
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
