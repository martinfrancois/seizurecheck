//! The pattern check: regular patterns of stripes, rings, spokes, spirals and rows of repeated
//! elements, judged against the pattern rules of ITU-R BT.1702, Ofcom, ISO 9241-391 and the
//! NHK/JBA guideline.
//!
//! `docs/architecture/pattern-model.md` in the repository is the design. Each frame goes through
//! the scan, the frame map, the time on screen, motion and the pattern area once per detector,
//! and the rule sets that share a detector read its patterns. The flash check and the pattern
//! check read the same luminance planes and know nothing of each other.

// Every number here is compared with a limit of a standard.
#![deny(clippy::float_arithmetic)]

mod area;
mod band;
mod detector;
mod dot_rows;
mod events;
mod frame_map;
mod level;
mod motion;
mod scan;
mod scan_fast;
mod scan_q;
mod still;
mod timeline;

pub(crate) use band::Band;
pub use band::holds_every_coarse_stripe;
pub(crate) use detector::plateau::{clears_plateau, clears_plateau_slice};
#[cfg(test)]
pub(crate) use detector::witness_frame;
pub(crate) use detector::{
    DetectorKey, MapBufferPool, OwnedMeasured, PatternDetector, PhaseState, PreScanScratch,
    PreScanned, ReplayBatchWorkerScratch, ReplayScratch, SharedPeer, WitnessStageSpec,
    exact_dropped_for_stage, has_any_pattern_pixel_with_blocks, pre_scan_bound_pair,
    pre_scan_bound_single, witness_frame_with_blocks, witness_frame_with_blocks_serial,
};
pub(crate) use events::PatternRuleState;
pub(crate) use frame_map::Dropped;
#[cfg(test)]
pub(crate) use frame_map::MapPixel;
pub(crate) use motion::MotionPeerDiverge;
pub(crate) use motion::TURN_MEMORY as MOTION_LOOKBACK;
pub(crate) use motion::WINDOW as MOTION_WINDOW;
#[cfg(test)]
pub(crate) use scan::CHAINS_IDLE_FRAMES;
pub(crate) use scan::{GroupSkipMasks, ScanStep, StageCleanGroups, Staging, mark_bit_range};
pub(crate) use scan_q::{BoundPlane, PlaneId, quantize_row, short_planes};
pub(crate) use still::{GreyCodeBuf, GreyCodePlane, GreyCodePool, GreyCodes};
pub(crate) use timeline::Timeline;

use crate::analysis::FrameTime;
use crate::flash::counting::Bounds;
use crate::rule_set::AreaLimit;

/// What a pattern did that broke a limit.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternKind {
    /// A pattern that neither changes nor flows, over the limit for stationary patterns.
    Stationary,
    /// A pattern that changes direction, oscillates, flashes or reverses in contrast, over the
    /// limit for changing patterns.
    Changing,
}

/// The period of a pattern's stripes: one light and one dark stripe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StripePeriod {
    /// The mean period along the scan line with the shortest one, in 1/16 pixel, rounded down.
    pub sixteenths_of_a_pixel: u32,
    /// The same period in thousandths of a cycle per degree of the viewer's vision, rounded to
    /// the nearest, where the fine end of the band is taken: from the stated viewing distance,
    /// or the nearest of a stated range, on the stated picture, or from the nearest default
    /// distance.
    pub millicycles_per_degree: u32,
    /// The same where the coarse end of the band is taken: from the farthest default viewing
    /// distance or the farthest of a stated range, and for a screen stated by its diagonal on a
    /// 16:9 screen of that diagonal turned the other way. `None` for a screen stated by its width
    /// and height and seen from one distance, whose one viewing gives both ends.
    pub millicycles_per_degree_at_coarse_end: Option<u32>,
}

/// One unbroken span of frames in which a rule set's pattern limit of one kind is broken.
///
/// What a failure reports is decided in
/// `docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md` for flashes,
/// and in the section "Failures and warnings" of the pattern model for patterns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PatternFailure {
    /// Stationary or changing.
    pub kind: PatternKind,
    /// The clause of the standard that the video breaks.
    pub clause: &'static str,
    /// Whether the clause is a recommendation, as ISO 9241-391:2016 5.3 is.
    pub recommendation: bool,
    /// The first frame at which a pattern is over the limit.
    pub start: FrameTime,
    /// The last frame of the span.
    pub end: FrameTime,
    /// The frame at which the first pixel of the failing patterns at `start` became a pattern
    /// pixel.
    pub onset: FrameTime,
    /// The pixels of the largest failing pattern of the span.
    pub area_pixels: u64,
    /// The pixels of the frame, which the limit is a share of.
    pub region_pixels: u64,
    /// The limit broken.
    pub limit: AreaLimit,
    /// The smallest rectangle around the tiles of the failing patterns over the span.
    pub bounds: Bounds,
    /// The most stripe pairs of a pixel of the largest pattern, at the frame of the largest area.
    pub pairs: u32,
    /// The shortest period among its pixels at that frame.
    pub shortest_period: StripePeriod,
    /// The longest period among its pixels at that frame.
    pub longest_period: StripePeriod,
    /// How many of those pixels lie on a chain whose periods are all within 1/8 of each other.
    pub even_pixels: u64,
    /// What the lenient readings the rule set evaluates do to the failure, see
    /// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    pub lenient: crate::analysis::LenientOutcome,
}

/// What a pattern warning is about. A warning never changes a verdict.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternWarningKind {
    /// No pattern is over a limit, but the patterns of a frame together are.
    PatternsAddUp,
    /// For 0.5 s or longer, stripes that the coherence or the checkerboard test dropped cover
    /// more than 25% of the frame.
    UncountedPattern,
    /// A pattern that flows smoothly in one direction, and is exempt, covers more than 25% of
    /// the frame.
    FlowingPattern,
    /// Pattern pixels over 25% of the frame left before they had been on screen for 0.5 s, a
    /// time the rule set's text does not state.
    ShortPattern,
}

/// One unbroken span of frames with a pattern warning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PatternWarning {
    /// What the warning is about.
    pub kind: PatternWarningKind,
    /// The first frame of the span.
    pub start: FrameTime,
    /// The last frame of the span.
    pub end: FrameTime,
    /// The largest number of pixels the warning is about at one frame of the span: the sum over
    /// all patterns, the dropped pixels, the flowing pattern or the pixels not on screen yet.
    pub area_pixels: u64,
    /// The pixels of the frame.
    pub region_pixels: u64,
    /// The limit the pixels are over.
    pub limit: AreaLimit,
    /// The smallest rectangle around the patterns the warning is about, where it is about
    /// patterns.
    pub bounds: Option<Bounds>,
    /// For an uncounted pattern: of `area_pixels`, those in tiles that failed the coherence test
    /// and are not an edge tile.
    pub incoherent_pixels: u64,
    /// For an uncounted pattern: of `area_pixels`, those in two-directional tiles.
    pub two_directional_pixels: u64,
}

/// The pattern verdict's findings for one rule set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PatternResult {
    /// The failures in the order they began; a stationary one first where two begin at the same
    /// frame.
    pub failures: Vec<PatternFailure>,
    /// The warnings in the order they began.
    pub warnings: Vec<PatternWarning>,
}
