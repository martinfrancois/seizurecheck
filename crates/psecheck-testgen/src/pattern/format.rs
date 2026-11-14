//! The definition format of the pattern set, as `docs/research/pattern-prototype.md` in the
//! repository describes it under "Definition format".
//!
//! Every structure rejects fields it does not know, so a misspelt field stops the reader instead
//! of being skipped.

use serde::Deserialize;

use crate::trace::Verdict;

/// One test of the set: a video as data, with its expected verdict per rule set.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternTest {
    /// A short name that stays the same between versions of the set.
    pub id: String,
    /// What the test shows.
    pub note: String,
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Frames per second, as numerator and denominator.
    pub fps: [u32; 2],
    /// How many frames the video has.
    pub frames: u32,
    /// The code value of every pixel no layer draws.
    pub background: u16,
    /// The layers, drawn in order, a later one over an earlier one.
    pub layers: Vec<PatternLayer>,
    /// The expected verdict per rule set.
    pub expect: Expected,
    /// The viewing condition the test states. Without one the analysis assumes the default.
    #[serde(default)]
    pub viewing: Option<StatedViewing>,
    /// The warnings the test must raise.
    #[serde(default)]
    pub warns: Vec<ExpectedWarning>,
    /// Why the expected verdict is a known limit of the method, when it is one.
    #[serde(default)]
    pub limit: Option<String>,
    /// Why the expected verdict is what it is, when the reason is not obvious.
    #[serde(default)]
    pub reading: Option<String>,
}

/// The expected verdict under each rule set with a pattern rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expected {
    /// ITU-R BT.1702-3.
    pub itu: Verdict,
    /// Ofcom Guidance Notes, Section 2, Annex 1.
    pub ofcom: Verdict,
    /// ISO 9241-391, provisional.
    pub iso: Verdict,
    /// The NHK/JBA guideline as revised in 2020.
    pub nhk: Verdict,
}

/// A warning a test must raise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExpectedWarning {
    /// Patterns that pass one by one exceed a limit together.
    PatternsAddUp,
    /// Stripes that the coherence or the checkerboard test dropped cover more than a quarter of
    /// the frame.
    UncountedPattern,
    /// A pattern that flows smoothly in one direction covers more than a quarter of the frame.
    Flowing,
    /// A pattern over a quarter of the frame left before it had been on screen for 0.5 s.
    Short,
}

/// A screen and the distance it is seen from, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatedViewing {
    /// The width of the picture area.
    pub screen_width_mm: u32,
    /// The height of the picture area.
    pub screen_height_mm: u32,
    /// The distance of the viewer's eyes from the screen.
    pub viewing_distance_mm: u32,
}

/// One layer: a pattern drawn on the pixels of a shape, moved by a motion.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatternLayer {
    /// What the layer draws.
    pub pattern: Pattern,
    /// Which pixels it draws.
    pub shape: Shape,
    /// How the pattern changes from frame to frame. Without one it stays still.
    #[serde(default)]
    pub motion: Option<Motion>,
}

/// The pixels a layer draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Shape {
    /// Every pixel of the frame.
    Full,
    /// The pixels from column `x` and row `y` on, `w` wide and `h` high.
    Rect {
        /// The first column.
        x: u32,
        /// The first row.
        y: u32,
        /// The width.
        w: u32,
        /// The height.
        h: u32,
    },
}

/// How a layer changes at each frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Motion {
    /// No motion: the pattern stays still, as without a motion.
    #[serde(rename = "none")]
    Still,
    /// The pattern moves by `num / den` units a frame, rounded down.
    Drift {
        /// The units per `den` frames.
        num: i64,
        /// The frames `num` units take.
        #[serde(default = "one")]
        den: i64,
    },
    /// The pattern moves to and fro by up to `amp` units on either side, once per `period`
    /// frames, along a triangle wave.
    Oscillate {
        /// The largest offset.
        amp: i64,
        /// Frames per cycle.
        period: i64,
    },
    /// Light and dark swap every `every` frames.
    Reverse {
        /// Frames between swaps.
        every: i64,
    },
    /// The layer is drawn for `on` frames, then not for `off` frames, repeatedly.
    Flash {
        /// Frames drawn.
        on: i64,
        /// Frames not drawn.
        off: i64,
    },
    /// The pattern moves by `num` units a frame up to frame `turn`, then back.
    Jump {
        /// Units per frame.
        num: i64,
        /// The frame at which the motion turns.
        turn: i64,
    },
}

fn one() -> i64 {
    1
}

/// What a layer draws. Code values are 8-bit grey in the set, R = G = B. Stripes, bars, dots and
/// checkerboards at an angle hold 1,024 times the cosine and the sine of the angle in `a` and
/// `b`, with their lengths multiplied by 1,024 as well.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Pattern {
    /// Parallel stripes along `u = a * x + b * y + offset`: light where `u mod period < duty`.
    Stripes {
        /// The weight of the column.
        a: i64,
        /// The weight of the row.
        b: i64,
        /// The period along `u`.
        period: i64,
        /// The light part of each period.
        duty: i64,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
        /// `sine` for a sine profile between dark and light, peaking at the start of each
        /// period, in place of a square one.
        #[serde(default)]
        wave: Option<Wave>,
    },
    /// Bars of the given widths along `u`, repeated: light in the bars at even positions.
    Bars {
        /// The weight of the column.
        a: i64,
        /// The weight of the row.
        b: i64,
        /// The widths along `u`, in order.
        widths: Vec<i64>,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// Rings around a centre, measured in 1/16 pixel.
    Concentric {
        /// The column of the centre.
        cx: i64,
        /// The row of the centre.
        cy: i64,
        /// The distance between rings.
        period: i64,
        /// The light part of each period.
        duty: i64,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// Light and dark sectors around a centre.
    Radial {
        /// The column of the centre.
        cx: i64,
        /// The row of the centre.
        cy: i64,
        /// The number of light sectors.
        spokes: i64,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// An Archimedean spiral around a centre.
    Spiral {
        /// The column of the centre.
        cx: i64,
        /// The row of the centre.
        cy: i64,
        /// The distance between turns of one arm.
        period: i64,
        /// The light part of each period.
        duty: i64,
        /// The number of arms.
        #[serde(default = "one")]
        arms: i64,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// Dots on a lattice along `u` and `v = -b * x + a * y`.
    Dots {
        /// The weight of the column in `u`.
        a: i64,
        /// The weight of the row in `u`.
        b: i64,
        /// The pitch along `u`.
        pitch_u: i64,
        /// The pitch along `v`.
        pitch_v: i64,
        /// The diameter, or the side of a square dot.
        diam: i64,
        /// Every other row shifted by half a pitch.
        #[serde(default)]
        hex: bool,
        /// Square dots in place of round ones.
        #[serde(default)]
        square: bool,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// A checkerboard along `u` and `v`.
    Checker {
        /// The weight of the column in `u`.
        a: i64,
        /// The weight of the row in `u`.
        b: i64,
        /// The side of a square.
        size: i64,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// Light lines along the rows and the columns.
    Grid {
        /// The distance between lines.
        pitch: i64,
        /// The width of a line.
        line: i64,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// A brick bond: courses `bh` high of bricks `bl` long, every other course shifted by half
    /// a brick, with light joints `mortar` wide.
    Bricks {
        /// The height of a course.
        bh: i64,
        /// The length of a brick.
        bl: i64,
        /// The width of a joint.
        mortar: i64,
        /// Bricks of hashed greys from `lo` to `hi` and joints of `mortar_grey`, in place of
        /// light joints on dark bricks.
        #[serde(default)]
        vary: bool,
        /// The seed of the hash, when the greys vary.
        #[serde(default)]
        seed: i64,
        /// The darkest brick, when the greys vary.
        #[serde(default)]
        lo: u16,
        /// The lightest brick, when the greys vary.
        #[serde(default)]
        hi: u16,
        /// The grey of the joints, when the greys vary.
        #[serde(default)]
        mortar_grey: u16,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// Lines of glyph-like blocks.
    Text {
        /// The distance between lines.
        pitch: i64,
        /// The height of a glyph.
        glyph: i64,
        /// The width of a glyph cell.
        cell: i64,
        /// The seed of the hash.
        seed: i64,
        /// The share of cells with ink, in percent.
        #[serde(default = "ink")]
        ink: i64,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// Noise in square cells.
    Noise {
        /// The seed of the hash.
        seed: i64,
        /// The side of a cell.
        #[serde(default = "one")]
        cell: i64,
        /// Light or dark per cell, in place of a grey from `lo` to `hi`.
        #[serde(default)]
        binary: bool,
        /// New noise in every frame.
        #[serde(default)]
        live: bool,
        /// The darkest grey.
        #[serde(default)]
        lo: u16,
        /// The lightest grey.
        #[serde(default)]
        hi: u16,
        /// The light code value.
        light: u16,
        /// The dark code value.
        dark: u16,
    },
    /// One grey everywhere.
    Flat {
        /// The code value.
        grey: u16,
        /// Not used.
        #[serde(default)]
        light: u16,
        /// Not used.
        #[serde(default)]
        dark: u16,
    },
    /// A ramp from `lo` at the left edge to `hi` at the right edge.
    Ramp {
        /// The grey at the left edge.
        lo: u16,
        /// The grey at the right edge.
        hi: u16,
        /// Not used.
        light: u16,
        /// Not used.
        dark: u16,
    },
}

fn ink() -> i64 {
    55
}

/// The profile of stripes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wave {
    /// A raised cosine from light at the start of a period to dark half a period later.
    Sine,
}

/// The whole set: a format version and the tests.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetFile {
    pub(super) schema: u32,
    pub(super) tests: Vec<PatternTest>,
}
