//! Test definitions, and the glue that feeds rendered frames to the analysis.

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt::Debug;
use std::num::{NonZeroU64, NonZeroUsize};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread;

use seizurecheck_core::analysis::{
    Analysis, Analyzer, AnalyzerOptions, Limit, RuleSetResult, Verdict,
};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::photometry::PhotometricModel;
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, LuminanceTransition, Numbers, OFCOM_ANNEX_1,
    RULE_SETS, RuleSet, TRACE_2024, WCAG_2_3_1,
};
use seizurecheck_core::time_range::{Seconds, TimeRange};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{
    ColourEncoding, Layer, Mask, PAL, Rational, Samples, THIRTY, VideoDefinition,
    variable_frame_times,
};

pub use seizurecheck_core::analysis::Verdict::{Fail, Pass};

/// The five rule sets that fail at their flash limit, in the order of
/// `RULE_SETS`: ITU-R BT.1702-3, Ofcom, WCAG 2.3.1, ISO 9241-391 and the
/// Trace Center 2024 proposal. The NHK/JBA guideline is not among them: its
/// relaxed tier decides in place of the flash limit, and its tests are in
/// `nhk_jba`.
pub const WITHOUT_A_TIER: [RuleSet; 5] = [
    ITU_R_BT1702_3,
    OFCOM_ANNEX_1,
    WCAG_2_3_1,
    ISO_9241_391,
    TRACE_2024,
];

/// The verdicts of those five rule sets, in that order.
pub type Verdicts = [Verdict; 5];

pub const ALL_PASS: Verdicts = [Pass; 5];
pub const ALL_FAIL: Verdicts = [Fail; 5];

/// The rule sets that measure the flash area on the whole frame.
pub const BROADCAST: [RuleSet; 3] = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391];

/// The verdicts of ITU-R BT.1702-3, Ofcom and ISO 9241-391, in that order.
pub type BroadcastVerdicts = [Verdict; 3];

/// The rule sets that measure windows of the frame: WCAG 2.3.1 and the
/// Trace Center 2024 proposal.
pub const WINDOWED: [RuleSet; 2] = [WCAG_2_3_1, TRACE_2024];

/// The verdicts of WCAG 2.3.1 and of the Trace Center 2024 proposal, in that
/// order.
pub type WindowedVerdicts = [Verdict; 2];

pub const BOTH_PASS: WindowedVerdicts = [Pass, Pass];
/// WCAG 2.3.1 fails and the Trace Center 2024 proposal passes.
pub const ONLY_WCAG_FAILS: WindowedVerdicts = [Fail, Pass];
pub const BOTH_FAIL: WindowedVerdicts = [Fail, Fail];

/// The kinds of flash that the failures of the five rule sets have, in the
/// order of `WITHOUT_A_TIER`.
pub type Kinds = [Vec<FlashKind>; 5];

/// The same kinds of flash under each of the five rule sets.
pub fn all_fail_for(kinds: &[FlashKind]) -> Kinds {
    core::array::from_fn(|_| kinds.to_vec())
}

pub const BLACK: [u16; 3] = [0, 0, 0];
pub const WHITE: [u16; 3] = [255, 255, 255];
/// The red primary of 8-bit sRGB: 42.52 cd/m2, a red share of 1.
pub const RED: [u16; 3] = [255, 0, 0];
/// Grey 127 is 42.45 cd/m2, 0.07 from the 42.52 of the red primary, and
/// 0.2587 away from it on the diagram: a change between the two is a red
/// transition and no luminance transition.
pub const GREY: [u16; 3] = [127, 127, 127];

pub fn grey(code: u16) -> [u16; 3] {
    [code, code, code]
}

/// A test video: an area of the frame shows one colour per frame, and the
/// rest stays at the background colour.
#[derive(Clone, Debug)]
pub struct Video {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub colour_encoding: ColourEncoding,
    /// Frames per second as a fraction.
    pub frame_rate: (u32, u32),
    pub background: [u16; 3],
    /// How many pixels show `colours`: the first ones in row order.
    pub area_pixels: usize,
    pub colours: Vec<[u16; 3]>,
}

impl Video {
    /// Four by four pixels of 8-bit sRGB that all show `colours`.
    pub fn full_frame(frame_rate: (u32, u32), colours: Vec<[u16; 3]>) -> Self {
        Self {
            width: 4,
            height: 4,
            bit_depth: 8,
            colour_encoding: ColourEncoding::Srgb,
            frame_rate,
            background: BLACK,
            area_pixels: 16,
            colours,
        }
    }

    pub fn definition(&self) -> VideoDefinition {
        let pixels = usize::try_from(self.width * self.height).expect("a small frame");
        let covered = (0..pixels).map(|pixel| pixel < self.area_pixels).collect();
        VideoDefinition {
            width: self.width,
            height: self.height,
            bit_depth: self.bit_depth,
            colour_encoding: self.colour_encoding,
            frame_rate: Rational {
                numerator: self.frame_rate.0,
                denominator: self.frame_rate.1,
            },
            lead_in: 0,
            background: self.background,
            layers: vec![Layer {
                mask: Mask::new(self.width, self.height, covered).expect("one value per pixel"),
                colours: self.colours.iter().copied().map(Some).collect(),
            }],
        }
    }

    /// The verdicts of the five rule sets.
    pub fn verdicts(&self) -> Verdicts {
        verdicts(&self.definition())
    }

    /// The kinds of flash the five rule sets fail for.
    pub fn kinds(&self) -> Kinds {
        kinds(&self.definition())
    }
}

/// A mask of a `width` by `height` frame that covers the pixels `covered`
/// names by column and row.
pub fn mask(width: u32, height: u32, covered: impl Fn(u32, u32) -> bool) -> Mask {
    let w = usize::try_from(width).expect("width fits in usize");
    let h = usize::try_from(height).expect("height fits in usize");
    let mut cells = Vec::with_capacity(w * h);
    for row in 0..height {
        for column in 0..width {
            cells.push(covered(column, row));
        }
    }
    Mask::new(width, height, cells).expect("one value per pixel")
}

/// Whether the pixel at `column` and `row` is one of the first `pixels`
/// pixels, in row order, of a block that starts at `left` and `top` and has
/// rows of `row_width` pixels.
pub fn in_block(
    (left, top): (u32, u32),
    row_width: u32,
    pixels: u32,
    column: u32,
    row: u32,
) -> bool {
    column >= left
        && column < left + row_width
        && row >= top
        && (row - top) * row_width + (column - left) < pixels
}

/// A video at 8-bit sRGB on a black background. Each layer shows its colours,
/// one per frame, on the pixels of its mask.
pub fn layered(frame_rate: (u32, u32), layers: Vec<(Mask, Vec<[u16; 3]>)>) -> VideoDefinition {
    let first = &layers.first().expect("at least one layer").0;
    VideoDefinition {
        width: first.width(),
        height: first.height(),
        bit_depth: 8,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: Rational {
            numerator: frame_rate.0,
            denominator: frame_rate.1,
        },
        lead_in: 0,
        background: BLACK,
        layers: layers
            .into_iter()
            .map(|(mask, colours)| Layer {
                mask,
                colours: colours.into_iter().map(Some).collect(),
            })
            .collect(),
    }
}

/// A frame of `size` at 30 frames per second on which a block shows
/// `colours`, one per frame, on a black background. The block starts at the
/// column and row `at`, has rows of `row_width` pixels and holds `pixels`
/// pixels, filled in row order.
pub fn block_showing(
    size: (u32, u32),
    at: (u32, u32),
    row_width: u32,
    pixels: u32,
    colours: Vec<[u16; 3]>,
) -> VideoDefinition {
    let block = mask(size.0, size.1, |column, row| {
        in_block(at, row_width, pixels, column, row)
    });
    layered((30, 1), vec![(block, colours)])
}

/// Such a block that flashes between black and white, with seven
/// transitions within a quarter of a second.
pub fn flashing_block(
    size: (u32, u32),
    at: (u32, u32),
    row_width: u32,
    pixels: u32,
) -> VideoDefinition {
    block_showing(size, at, row_width, pixels, seven_transitions())
}

/// A 1920 by 1080 frame split in two sets of pixels that swap the colours
/// `one` and `other` seven times within a quarter of a second. `first` says
/// which pixels start at `one`.
pub fn swapping(
    one: [u16; 3],
    other: [u16; 3],
    first: impl Fn(u32, u32) -> bool,
) -> VideoDefinition {
    let changes = [2, 3, 4, 5, 6, 7, 8];
    let starts_at_one = mask(1920, 1080, &first);
    let starts_at_other = mask(1920, 1080, |column, row| !first(column, row));
    layered(
        (30, 1),
        vec![
            (starts_at_one, toggling(one, other, &changes, 12)),
            (starts_at_other, toggling(other, one, &changes, 12)),
        ],
    )
}

/// A checkerboard with squares of `side` pixels that swap `one` and `other`.
pub fn checkerboard(one: [u16; 3], other: [u16; 3], side: u32) -> VideoDefinition {
    swapping(one, other, move |column, row| {
        (column / side + row / side).is_multiple_of(2)
    })
}

/// Seven changes between black and white, one per frame from frame 2 on,
/// and then four still frames.
pub fn seven_transitions() -> Vec<[u16; 3]> {
    toggling(BLACK, WHITE, &[2, 3, 4, 5, 6, 7, 8], 12)
}

/// One colour per frame for a pixel that starts at `first` and changes to the
/// other colour at each frame listed in `changes`, for `frames` frames.
pub fn toggling(
    first: [u16; 3],
    other: [u16; 3],
    changes: &[usize],
    frames: usize,
) -> Vec<[u16; 3]> {
    (0..frames)
        .map(|frame| {
            let so_far = changes.iter().filter(|&&change| change <= frame).count();
            if so_far % 2 == 0 { first } else { other }
        })
        .collect()
}

/// An 8 by 8 video at 30 frames per second whose first `area_pixels` pixels
/// start black and change between black and white at each frame listed in
/// `changes`, for `frames` frames.
pub fn small_toggling(area_pixels: usize, changes: &[usize], frames: usize) -> Video {
    Video {
        area_pixels,
        width: 8,
        height: 8,
        ..Video::full_frame((30, 1), toggling(BLACK, WHITE, changes, frames))
    }
}

/// `pattern` repeated `times` times.
pub fn repeated(pattern: &[[u16; 3]], times: usize) -> Vec<[u16; 3]> {
    pattern.repeat(times)
}

/// The colour description of a test generator encoding.
pub fn colour_of(encoding: ColourEncoding) -> ColourDescription {
    let (primaries, transfer, range) = match encoding {
        ColourEncoding::Srgb => (Primaries::Bt709, Transfer::Srgb, Range::Full),
        ColourEncoding::Bt709Video => (Primaries::Bt709, Transfer::SdrVideo, Range::Narrow),
        ColourEncoding::Bt2100Pq => (Primaries::Bt2020, Transfer::Pq, Range::Narrow),
        ColourEncoding::Bt2100Hlg => (Primaries::Bt2020, Transfer::Hlg, Range::Narrow),
    };
    ColourDescription {
        primaries,
        transfer,
        matrix: Matrix::Identity,
        range,
    }
}

/// The frame format the analysis reads a test generator frame as.
pub fn format_of(frame: &seizurecheck_testgen::Frame) -> FrameFormat {
    FrameFormat {
        width: frame.width,
        height: frame.height,
        bit_depth: BitDepth::new(frame.bit_depth).expect("a bit depth the generator renders"),
        colour: colour_of(frame.colour_encoding),
        field_order: FieldOrder::Progressive,
    }
}

/// Widens `samples` to the 16-bit code values [`Frame`] holds.
fn widen_samples(samples: Samples) -> Vec<u16> {
    match samples {
        Samples::Eight(samples) => samples.into_iter().map(u16::from).collect(),
        Samples::Sixteen(samples) => samples,
    }
}

/// A test generator frame as a frame of the analysis with the colour
/// description `colour`, as a decoder that reads wrong tags or none hands it
/// over.
pub fn core_frame_as(frame: seizurecheck_testgen::Frame, colour: ColourDescription) -> Frame {
    let format = FrameFormat {
        colour,
        ..format_of(&frame)
    };
    let timestamp = Timestamp {
        pts: frame.timestamp,
        time_base: TimeBase::new(frame.time_base.numerator, frame.time_base.denominator)
            .expect("a frame rate above zero"),
    };
    let samples = widen_samples(frame.samples);
    Frame::new(format, timestamp, Pixels::PackedRgb(samples)).expect("a rendered frame is valid")
}

/// Maximum bytes of widened 16-bit frame samples cached per rendered video iterator.
/// Eight 1920 x 1080 frames take about 95 MiB.
const MAX_FRAME_CACHE_BYTES: usize = 100 * 1024 * 1024;

type LayerColours = Vec<Option<[u16; 3]>>;

/// The colour each layer shows in frame `index`, which uniquely determines the rendered pixels.
fn layer_colours_at(definition: &VideoDefinition, index: usize) -> LayerColours {
    let lead_in = usize::try_from(definition.lead_in).expect("a u32 fits in usize");
    let step = index.saturating_sub(lead_in);
    definition
        .layers
        .iter()
        .map(|layer| layer.colours.get(step).copied().flatten())
        .collect()
}

/// Renders a [`VideoDefinition`] while reusing widened 16-bit samples across frames whose layers
/// show the same colours. Distinct pictures are rendered on demand via [`Iterator::nth`], and
/// cached pictures are evicted as soon as their last frame is yielded.
struct CachedRenderedFrames<'a, F> {
    definition: &'a VideoDefinition,
    raw: seizurecheck_testgen::Frames<'a>,
    format: FrameFormat,
    timestamp_of: F,
    next_index: usize,
    total: usize,
    raw_next: usize,
    remaining: BTreeMap<LayerColours, usize>,
    cache: BTreeMap<LayerColours, Vec<u16>>,
    cache_bytes: usize,
    frame_bytes: usize,
}

impl<'a, F: Fn(usize) -> Timestamp> CachedRenderedFrames<'a, F> {
    fn new(definition: &'a VideoDefinition, colour: ColourDescription, timestamp_of: F) -> Self {
        let raw = definition.frames().expect("a definition that renders");
        let total = raw.len();
        let format = FrameFormat {
            width: definition.width,
            height: definition.height,
            bit_depth: BitDepth::new(definition.bit_depth)
                .expect("a bit depth the generator renders"),
            colour,
            field_order: FieldOrder::Progressive,
        };
        let mut remaining = BTreeMap::new();
        for index in 0..total {
            *remaining
                .entry(layer_colours_at(definition, index))
                .or_insert(0) += 1;
        }
        let frame_bytes =
            usize::try_from(u64::from(definition.width) * u64::from(definition.height) * 3 * 2)
                .unwrap_or(usize::MAX);
        Self {
            definition,
            raw,
            format,
            timestamp_of,
            next_index: 0,
            total,
            raw_next: 0,
            remaining,
            cache: BTreeMap::new(),
            cache_bytes: 0,
            frame_bytes,
        }
    }
}

impl<F: Fn(usize) -> Timestamp> Iterator for CachedRenderedFrames<'_, F> {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        if self.next_index >= self.total {
            return None;
        }
        let index = self.next_index;
        self.next_index += 1;
        let key = layer_colours_at(self.definition, index);
        let uses_left = {
            let count = self
                .remaining
                .get_mut(&key)
                .expect("every frame index was counted");
            *count -= 1;
            *count
        };
        let samples = match self.cache.entry(key) {
            Entry::Occupied(entry) => {
                if uses_left == 0 {
                    self.cache_bytes -= self.frame_bytes;
                    entry.remove()
                } else {
                    entry.get().clone()
                }
            }
            Entry::Vacant(entry) => {
                let skip = index - self.raw_next;
                let rendered = self.raw.nth(skip).expect("frame within count");
                self.raw_next = index + 1;
                let samples = widen_samples(rendered.samples);
                if uses_left > 0
                    && self
                        .cache_bytes
                        .checked_add(self.frame_bytes)
                        .is_some_and(|bytes| bytes <= MAX_FRAME_CACHE_BYTES)
                {
                    entry.insert(samples.clone());
                    self.cache_bytes += self.frame_bytes;
                }
                samples
            }
        };
        let timestamp = (self.timestamp_of)(index);
        Some(
            Frame::new(self.format, timestamp, Pixels::PackedRgb(samples))
                .expect("a rendered frame is valid"),
        )
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.total - self.next_index;
        (remaining, Some(remaining))
    }
}

impl<F: Fn(usize) -> Timestamp> ExactSizeIterator for CachedRenderedFrames<'_, F> {}

/// Renders `definition` and analyses it against `rule_sets` under the
/// default viewing condition, without the pattern check.
pub fn analyse(definition: &VideoDefinition, rule_sets: &[RuleSet]) -> Analysis {
    analyse_under(ViewingCondition::Default, definition, rule_sets)
}

/// Renders `definition` and analyses it against `rule_sets` under the
/// default viewing condition, with the pattern rules of the rule sets.
pub fn analyse_with_patterns(definition: &VideoDefinition, rule_sets: &[RuleSet]) -> Analysis {
    let frames = rendered(definition, colour_of(definition.colour_encoding));
    analyse_frames_with_patterns(ViewingCondition::Default, frames, rule_sets)
}

/// Renders `definition` and analyses it against `rule_sets` under
/// `viewing_condition`.
pub fn analyse_under(
    viewing_condition: ViewingCondition,
    definition: &VideoDefinition,
    rule_sets: &[RuleSet],
) -> Analysis {
    analyse_as(
        viewing_condition,
        definition,
        colour_of(definition.colour_encoding),
        rule_sets,
    )
}

/// Renders `definition` and analyses the time from `milliseconds` on against
/// `rule_sets`, without the pattern check.
pub fn analyse_from(
    milliseconds: u64,
    definition: &VideoDefinition,
    rule_sets: &[RuleSet],
) -> Analysis {
    let from = Seconds::new(milliseconds, NonZeroU64::new(1_000).expect("not 0"));
    let frames: Vec<_> = rendered(definition, colour_of(definition.colour_encoding)).collect();
    let mut analyzer = Analyzer::with_options(
        rule_sets,
        ViewingCondition::Default,
        *frames[0].format(),
        AnalyzerOptions {
            time_range: Some(TimeRange::new(from, None).expect("a range")),
            ..Default::default()
        },
    )
    .expect("content the rule sets can measure");
    for (index, frame) in frames.iter().enumerate() {
        let next = frames.get(index + 1).map(Frame::timestamp);
        analyzer.offer(frame, next).expect("frames in order");
    }
    analyzer.finish().expect("frames in the range")
}

/// Renders `definition`, tags its frames with `colour` and analyses them
/// against `rule_sets` under `viewing_condition`.
pub fn analyse_as(
    viewing_condition: ViewingCondition,
    definition: &VideoDefinition,
    colour: ColourDescription,
    rule_sets: &[RuleSet],
) -> Analysis {
    analyse_frames(viewing_condition, rendered(definition, colour), rule_sets)
}

/// The frames of `definition`, tagged with `colour`.
pub fn rendered(
    definition: &VideoDefinition,
    colour: ColourDescription,
) -> impl Iterator<Item = Frame> {
    let reciprocal = definition.frame_rate.reciprocal();
    let time_base = TimeBase::new(reciprocal.numerator, reciprocal.denominator)
        .expect("a frame rate above zero");
    CachedRenderedFrames::new(definition, colour, move |index| Timestamp {
        pts: i64::try_from(index).expect("a frame index fits in i64"),
        time_base,
    })
}

/// How many bytes the analyses of this test binary hold at once, by the
/// estimate of `AnalysisMemory::of`: `memory_limit::bytes()`, 1.8 GB unless
/// the environment sets another. The test harness runs one test per core at
/// once, and an analysis of a 1920 by 1080 frame holds hundreds of
/// megabytes, so without a limit the memory of the binary grows with the
/// number of cores. An analysis of a 1920 by 1080 sRGB frame against the
/// three broadcast rule sets and NHK/JBA with their pattern rules, as the
/// Trace tests run them, is estimated at 1,875 MB, so under 1.8 GB it runs
/// alone: an analysis that is larger than the limit runs alone. A test that analyses a large frame
/// must go through `analyse_frames`, `analyse_frames_with_patterns` or
/// `analyse_frames_on_threads`. See
/// `docs/adr/0118-the-flash-tests-analyse-without-the-pattern-check-within-a-1-8-gb-limit.md`.
#[path = "../memory_limit/mod.rs"]
mod memory_limit;

/// The estimated bytes that the running analyses of this binary hold.
static ANALYSIS_BYTES_HELD: Mutex<u64> = Mutex::new(0);
static ANALYSIS_BYTES_RELEASED: Condvar = Condvar::new();

/// A share of `memory_limit::bytes()`, held while one analysis runs.
struct AnalysisMemory {
    bytes: u64,
}

impl AnalysisMemory {
    /// Waits until an analysis of `format` against `rule_sets` fits next to
    /// the ones that are running.
    ///
    /// The estimate is 70 bytes per pixel for the code values and two
    /// photometric models, and 63 more per rule set. That is above every
    /// figure measured in
    /// `docs/adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md`
    /// and
    /// `docs/adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md`,
    /// the largest of them the 59 that NHK/JBA added to the five others,
    /// with the 3 bytes its counting stage has held since it keeps the frame
    /// of each pixel's last transition
    /// (`docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`).
    /// Each pattern detector adds 55. A detector allocates 38 and the
    /// detectors share 25 more, so two allocate 101, but an analysis of
    /// sRGB frames of 1920 by 1080 under the four rule sets with a pattern
    /// rule peaked at 622 MB on a flashing pattern, below the 896 MB of
    /// this estimate. See
    /// `docs/adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md`.
    ///
    /// A rule set that counts luminance transitions under either reading adds
    /// 70: its turning points, a second state with its relaxed tier, and the
    /// run rings of both readings. The four broadcast rule sets on SDR video
    /// with red flashes peaked at 1,598 MB with their pattern rules and at
    /// 1,292 MB without, 789 and 638 bytes per pixel, under the 904 and 794
    /// of this estimate. See
    /// `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`.
    fn of(format: &FrameFormat, rule_sets: &[RuleSet]) -> Self {
        let pixels = u64::from(format.width) * u64::from(format.height);
        let count = |items: usize| u64::try_from(items).expect("a count fits in u64");
        // Each of WCAG's two readings of gradual red changes also stores
        // seven origin/date pairs per pixel, two event maps and horizontal
        // stretches for grouping. One keeps the current leg, the other two
        // colours of the red share.
        let single_channel = u64::from(
            rule_sets
                .iter()
                .any(|rule| rule.red_flash.single_channel_extrema),
        );
        let share_extrema = u64::from(
            rule_sets
                .iter()
                .any(|rule| rule.red_flash.red_share_extrema),
        );
        let either = rule_sets
            .iter()
            .filter(|rule| rule.luminance_flash.luminance_transition == LuminanceTransition::Either)
            .count();
        // Content with a second red test reads the red rule a second time:
        // the two readings of gradual red changes again, and one more state
        // per rule set, taken as large as a second reading of luminance
        // transitions. This part is an estimate for the videos of these
        // tests that no run measured.
        // Every set of primaries but the two that have the own test alone
        // is taken to have it, so a new set gets the estimate for two tests.
        let second_red_test = u64::from(!matches!(
            format.colour.primaries,
            Primaries::Bt709 | Primaries::Bt601Line525
        ));
        let gradual_red = 90 * single_channel + 102 * share_extrema;
        let bytes = pixels
            * (70
                + 63 * count(rule_sets.len())
                + gradual_red
                + 70 * count(either)
                + second_red_test * (gradual_red + 70 * count(rule_sets.len()))
                + 55 * count(pattern_detectors(format, rule_sets)));
        let mut held = ANALYSIS_BYTES_HELD
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let limit = memory_limit::bytes();
        while *held > 0 && *held + bytes > limit {
            held = ANALYSIS_BYTES_RELEASED
                .wait(held)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *held += bytes;
        Self { bytes }
    }
}

/// How many pattern detectors an analysis of `format` against `rule_sets`
/// runs. Rule sets share a detector where their photometric models, their
/// critical differences for the content and the parameters of their pattern
/// rules are equal, as `Analyzer::new` decides.
fn pattern_detectors(format: &FrameFormat, rule_sets: &[RuleSet]) -> usize {
    let transfer = format.colour.transfer;
    let mut detectors = Vec::new();
    for rule_set in rule_sets {
        // A rule set that holds dim PQ and HLG content to its numbers for SDR
        // content measures such content with both.
        let numbers = match (Numbers::of(transfer), rule_set.hdr_numbers_above_cd_m2) {
            (Numbers::Hdr, Some(_)) => vec![Numbers::Hdr, Numbers::Sdr],
            (numbers, _) => vec![numbers],
        };
        let Some(pattern) = rule_set.pattern else {
            continue;
        };
        for numbers in numbers {
            let detector = (
                PhotometricModel::for_content(transfer, rule_set.sdr_video_display),
                rule_set.luminance_flash.critical_difference_for(numbers),
                pattern.stationary_pairs.min(pattern.changing_pairs),
                pattern.checkerboards_exempt,
                pattern.time_on_screen,
            );
            if !detectors.contains(&detector) {
                detectors.push(detector);
            }
        }
    }
    detectors.len()
}

/// How many threads one analysis of `bytes` under `limit` takes on `processors`
/// processors: the processors split evenly across the largest number of equal
/// analyses that fit under `limit` at once, at least one.
fn threads_for(bytes: u64, limit: u64, processors: NonZeroUsize) -> NonZeroUsize {
    let footprint = bytes.min(limit);
    let max_concurrent = limit.checked_div(footprint).map_or(u64::MAX, |n| n.max(1));
    let share = u64::try_from(processors.get()).expect("a count of processors fits in u64")
        / max_concurrent;
    usize::try_from(share)
        .ok()
        .and_then(NonZeroUsize::new)
        .unwrap_or(NonZeroUsize::MIN)
}

impl AnalysisMemory {
    /// The share of the processors for one analysis under `memory_limit::bytes()`,
    /// split evenly across the largest number of equal analyses that fit at once,
    /// at least one thread, so that the analyses that hold memory at once keep
    /// the processors busy without oversubscribing them. The result is the same
    /// on any number of threads, as `every_number_of_threads_gives_the_same_analysis`
    /// checks. See
    /// `docs/adr/0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md`.
    fn threads(&self) -> NonZeroUsize {
        let processors = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
        threads_for(self.bytes, memory_limit::bytes(), processors)
    }
}

impl Drop for AnalysisMemory {
    fn drop(&mut self) {
        *ANALYSIS_BYTES_HELD
            .lock()
            .unwrap_or_else(PoisonError::into_inner) -= self.bytes;
        ANALYSIS_BYTES_RELEASED.notify_all();
    }
}

/// How many threads [`analyse_side_by_side`] starts under the default memory
/// limit. Fewer would slow the Trace tests on hosted CI, which runs under
/// that limit; more would start more threads than a 4-processor runner has.
const WORKERS_AT_THE_DEFAULT_LIMIT: u64 = 4;

/// [`WORKERS_AT_THE_DEFAULT_LIMIT`] in proportion to `limit`, capped at
/// `processors` so a larger memory limit on a small machine never oversubscribes
/// its processors, and at least one. See
/// `docs/adr/0190-the-trace-tests-start-workers-in-proportion-to-the-test-memory-limit.md`.
fn workers_under(limit: u64, processors: NonZeroUsize) -> usize {
    let workers = u128::from(WORKERS_AT_THE_DEFAULT_LIMIT) * u128::from(limit)
        / u128::from(memory_limit::DEFAULT_BYTES);
    usize::try_from(workers)
        .unwrap_or(usize::MAX)
        .min(processors.get())
        .max(1)
}

/// `analyse` applied to each of `items`, in their order. Threads take the
/// items one after another, as many threads as `workers_under` gives for
/// `memory_limit::bytes()` and no more than there are items, and the analyses they start wait in
/// `AnalysisMemory::of` until they fit. Each item is analysed on its own, so
/// the number of threads can't change a result.
pub fn analyse_side_by_side<T: Sync, R: Send>(
    items: &[T],
    analyse: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let processors = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    analyse_side_by_side_with_workers(
        workers_under(memory_limit::bytes(), processors),
        items,
        analyse,
    )
}

/// `analyse` applied to each of `items`, in their order, on at most `max_workers`
/// worker threads.
pub fn analyse_side_by_side_with_workers<T: Sync, R: Send>(
    max_workers: usize,
    items: &[T],
    analyse: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let worker_count = max_workers.min(items.len());
    if worker_count <= 1 {
        return items.iter().map(analyse).collect();
    }
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, R)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..worker_count)
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(index) else {
                            break found;
                        };
                        found.push((index, analyse(item)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker that finished"))
            .collect()
    });
    found.sort_by_key(|&(index, _)| index);
    found.into_iter().map(|(_, result)| result).collect()
}

/// Analyses `frames` against `rule_sets` under `viewing_condition`, without
/// the pattern check. Most flash tests assert flash results alone, which the
/// pattern check never changes, so they spare its time and memory. The tests
/// whose digests pin whole results analyse with
/// `analyse_frames_with_patterns`, so the two checks are still tested
/// together, among them on Trace's videos at 1920 by 1080.
pub fn analyse_frames(
    viewing_condition: ViewingCondition,
    frames: impl Iterator<Item = Frame>,
    rule_sets: &[RuleSet],
) -> Analysis {
    let flash_only: Vec<RuleSet> = rule_sets
        .iter()
        .copied()
        .map(without_pattern_rule)
        .collect();
    analyse_frames_with_patterns(viewing_condition, frames, &flash_only)
}

/// `rule_set` with its pattern rule taken out.
fn without_pattern_rule(mut rule_set: RuleSet) -> RuleSet {
    rule_set.pattern = None;
    rule_set
}

/// Analyses `frames` against `rule_sets` under `viewing_condition`, with the
/// pattern rules of the rule sets, on the share of the processors that its
/// share of `memory_limit::bytes()` gives it.
pub fn analyse_frames_with_patterns(
    viewing_condition: ViewingCondition,
    frames: impl Iterator<Item = Frame>,
    rule_sets: &[RuleSet],
) -> Analysis {
    analyse_on(viewing_condition, frames, rule_sets, None)
}

/// Analyses `frames` like [`analyse_frames_with_patterns`], with the work on
/// each frame split over `threads` threads.
pub fn analyse_frames_on_threads(
    viewing_condition: ViewingCondition,
    frames: impl Iterator<Item = Frame>,
    rule_sets: &[RuleSet],
    threads: NonZeroUsize,
) -> Analysis {
    analyse_on(viewing_condition, frames, rule_sets, Some(threads))
}

/// Analyses a slice of already-built `frames` against `rule_sets` under `viewing_condition`,
/// with the pattern rules of the rule sets.
pub fn analyse_slice_with_patterns(
    viewing_condition: ViewingCondition,
    frames: &[Frame],
    rule_sets: &[RuleSet],
) -> Analysis {
    analyse_on(viewing_condition, frames.iter(), rule_sets, None)
}

/// Analyses a slice of already-built `frames` like [`analyse_slice_with_patterns`], with the
/// work on each frame split over `threads` threads.
pub fn analyse_slice_on_threads(
    viewing_condition: ViewingCondition,
    frames: &[Frame],
    rule_sets: &[RuleSet],
    threads: NonZeroUsize,
) -> Analysis {
    analyse_on(viewing_condition, frames.iter(), rule_sets, Some(threads))
}

/// Analyses `frames` on `threads` threads, or on its memory's share of the
/// processors.
fn analyse_on<F: Borrow<Frame>>(
    viewing_condition: ViewingCondition,
    frames: impl Iterator<Item = F>,
    rule_sets: &[RuleSet],
    threads: Option<NonZeroUsize>,
) -> Analysis {
    let mut frames = frames.peekable();
    let format = *frames.peek().expect("at least one frame").borrow().format();
    let memory = AnalysisMemory::of(&format, rule_sets);
    let threads = threads.unwrap_or_else(|| memory.threads());
    let mut analyzer = Analyzer::with_options(
        rule_sets,
        viewing_condition,
        format,
        AnalyzerOptions {
            threads,
            ..Default::default()
        },
    )
    .expect("content the rule sets can measure");
    for frame in frames {
        analyzer.push(frame.borrow()).expect("frames in order");
    }
    analyzer.finish().expect("at least one frame")
}

/// `rule_set` as it counted flashes before it read transitions between
/// turning points: luminance transitions that reach the critical difference
/// within its lookback, and red transitions only by sampled comparisons. A
/// time range then reads a finite margin before it rather than from the
/// first frame.
pub fn within_the_lookback_alone(mut rule_set: RuleSet) -> RuleSet {
    rule_set.luminance_flash.luminance_transition = LuminanceTransition::WithinLookback;
    rule_set.red_flash.single_channel_extrema = false;
    rule_set.red_flash.red_share_extrema = false;
    rule_set
}

/// Asserts that every failure in `alone`, an analysis with
/// [`within_the_lookback_alone`] of the broadcast rule sets in `found`, lies
/// inside a failure of the same rule set, kind and limit in `found`: a
/// frame that fails within the lookback alone still fails. `what` names
/// the video.
pub fn assert_keeps_every_failure_within_the_lookback(
    found: &Analysis,
    alone: &Analysis,
    what: &str,
) {
    let same_limit =
        |one: Limit, other: Limit| std::mem::discriminant(&one) == std::mem::discriminant(&other);
    for before in &alone.results {
        let id = before.rule_set.id;
        let now = found.result(id).expect("the same rule sets");
        for failure in &before.failures {
            let kept = now.failures.iter().any(|joined| {
                joined.kind == failure.kind
                    && same_limit(joined.limit, failure.limit)
                    && joined.start.frame <= failure.start.frame
                    && failure.end.frame <= joined.end.frame
            });
            assert!(
                kept,
                "{} no longer fails frames {} to {} for {:?} on {what}",
                before.rule_set.standard, failure.start.frame, failure.end.frame, failure.kind
            );
        }
    }
}

/// The verdict of the flash check alone: fail when the result has a flash
/// failure. The pattern check can fail a rule set on its own.
pub fn flash_verdict(result: &RuleSetResult) -> Verdict {
    if result.failures.is_empty() {
        Pass
    } else {
        Fail
    }
}

/// The ids of the interpretations of the flash check that a verdict of
/// `rule_set` on `video` relied on. The pattern check's own are tested with
/// the pattern check.
pub fn interpretation_ids(video: &Video, rule_set: &RuleSet) -> Vec<&'static str> {
    analyse(&video.definition(), &[*rule_set]).results[0]
        .interpretations
        .iter()
        .filter(|interpretation| rule_set.interpretations.contains(interpretation))
        .map(|interpretation| interpretation.id)
        .collect()
}

/// The verdicts of `rule_sets` on `definition` under `viewing_condition`.
///
/// The rule sets are analysed together, where they share work, and each on
/// its own. Both must give the same result, or the sharing is wrong.
pub fn verdicts_of<const N: usize>(
    viewing_condition: ViewingCondition,
    definition: &VideoDefinition,
    rule_sets: &[RuleSet; N],
) -> [Verdict; N] {
    verdicts_with(
        |rule_sets| analyse_under(viewing_condition, definition, rule_sets),
        rule_sets,
    )
}

/// The verdicts of `rule_sets` from `analyse`, which analyses one video
/// against the rule sets it is given, together and each on its own.
fn verdicts_with<const N: usize>(
    analyse: impl Fn(&[RuleSet]) -> Analysis,
    rule_sets: &[RuleSet; N],
) -> [Verdict; N] {
    let together = analyse(rule_sets);
    for (rule_set, shared) in rule_sets.iter().zip(&together.results) {
        let alone = analyse(&[*rule_set]);
        assert_eq!(
            &alone.results[0], shared,
            "{} gives another result on its own than together with the other rule sets",
            rule_set.standard
        );
    }
    core::array::from_fn(|index| together.results[index].verdict)
}

/// The verdicts of the five rule sets on `definition`.
///
/// They are analysed together with the NHK/JBA guideline, which shares work
/// with them and must change none of their results.
pub fn verdicts(definition: &VideoDefinition) -> Verdicts {
    without_a_tier(verdicts_of(
        ViewingCondition::Default,
        definition,
        &RULE_SETS,
    ))
}

/// The verdicts of `WITHOUT_A_TIER` among `all`, the verdicts of `RULE_SETS`. Each is found by
/// its identifier, so the order of `RULE_SETS` does not matter here.
fn without_a_tier(all: [Verdict; 6]) -> Verdicts {
    WITHOUT_A_TIER.map(|wanted| {
        let at = RULE_SETS
            .iter()
            .position(|rule_set| rule_set.id == wanted.id)
            .expect("each rule set is in RULE_SETS");
        all[at]
    })
}

/// The verdicts of the three rule sets that measure the whole frame.
pub fn broadcast_verdicts(definition: &VideoDefinition) -> BroadcastVerdicts {
    verdicts_of(ViewingCondition::Default, definition, &BROADCAST)
}

/// The verdicts of the two rule sets that measure windows.
pub fn windowed_verdicts(definition: &VideoDefinition) -> WindowedVerdicts {
    verdicts_of(ViewingCondition::Default, definition, &WINDOWED)
}

/// The kind of each failure of `rule_set` on `definition`.
pub fn kinds_under(definition: &VideoDefinition, rule_set: &RuleSet) -> Vec<FlashKind> {
    analyse(definition, &[*rule_set]).results[0]
        .failures
        .iter()
        .map(|failure| failure.kind)
        .collect()
}

/// The kinds of flash each of the five rule sets fails for on `definition`,
/// in the order of the failures and each kind once. A rule set that passes
/// has none.
pub fn kinds(definition: &VideoDefinition) -> Kinds {
    // Analysed together and alone, like the verdicts.
    verdicts(definition);
    kinds_of(&analyse(definition, &WITHOUT_A_TIER))
}

/// The kinds of flash of each result of `analysis`, which analysed the five
/// rule sets, in the order of the failures and each kind once.
fn kinds_of(analysis: &Analysis) -> Kinds {
    core::array::from_fn(|rule_set| {
        let mut kinds: Vec<FlashKind> = Vec::new();
        for failure in &analysis.results[rule_set].failures {
            if !kinds.contains(&failure.kind) {
                kinds.push(failure.kind);
            }
        }
        kinds
    })
}

/// A kind of content that the counted and timed limits are tested on, with
/// the code values of the changes those tests make. Every pair is one that a
/// threshold test of its content measures, so the luminances in the comments
/// below come from those tests.
#[derive(Clone, Copy, Debug)]
pub struct Content {
    pub encoding: ColourEncoding,
    pub bit_depth: u8,
    pub black: [u16; 3],
    /// About 100 cd/m2 or more: a change from black is a transition under
    /// every rule set and, over 80% of the frame, a scene change under
    /// NHK/JBA.
    pub bright: [u16; 3],
    /// Between 20 and 40 cd/m2: a change from black is a transition under
    /// every rule set and within the strength of the relaxed tier.
    pub gentle: [u16; 3],
    /// A saturated red, and a colour far enough from it on the u'v' diagram
    /// at about its luminance: a change between the two is a red transition
    /// and no luminance transition under every rule set.
    pub red: [u16; 3],
    pub against_red: [u16; 3],
}

/// 8-bit sRGB, SDR video at 8 bit, and PQ and HLG at 10 bit, in that order.
pub const CONTENTS: [Content; 4] = [
    // White is 200 cd/m2, and grey 108 is 29.99 cd/m2 (`frame_rates.rs`).
    // Grey 127 is 42.45 cd/m2, as bright as the red primary and 0.2587 from
    // it.
    Content {
        encoding: ColourEncoding::Srgb,
        bit_depth: 8,
        black: BLACK,
        bright: WHITE,
        gentle: [108, 108, 108],
        red: RED,
        against_red: GREY,
    },
    // Code 235 is white, 200 cd/m2 on a BT.1886 display. Code 115 lies
    // between code 100, 20.06 cd/m2 on that display and more on Ofcom's
    // table, and code 127, 39.15 cd/m2 (`sdr_video.rs`,
    // `nhk_jba/sdr_video.rs`). (40, 16, 16) is a saturated red on both
    // displays and 0.2241 from the grey that black is on Ofcom's table
    // (`red_video.rs`).
    Content {
        encoding: ColourEncoding::Bt709Video,
        bit_depth: 8,
        black: [16, 16, 16],
        bright: [235, 235, 235],
        gentle: [115, 115, 115],
        red: [40, 16, 16],
        against_red: [16, 16, 16],
    },
    // Code 509 is 99.91 cd/m2. Code 400 lies between code 377, 20.07 cd/m2,
    // and code 431, 39.86 (`hdr.rs`, `nhk_jba/hdr.rs`). The red is 76.69
    // cd/m2, and (554, 468, 184) is 0.2000126 from it and within 9 cd/m2.
    Content {
        encoding: ColourEncoding::Bt2100Pq,
        bit_depth: 10,
        black: [64, 64, 64],
        bright: [509, 509, 509],
        gentle: [400, 400, 400],
        red: [600, 300, 300],
        against_red: [554, 468, 184],
    },
    // Code 616 is 100.29 cd/m2. Code 410 lies between code 362, 20.12
    // cd/m2, and code 460, 39.80. The red is 100.44 cd/m2 and 0.23 from
    // grey 616 (`hdr.rs`, `nhk_jba/hdr.rs`).
    Content {
        encoding: ColourEncoding::Bt2100Hlg,
        bit_depth: 10,
        black: [64, 64, 64],
        bright: [616, 616, 616],
        gentle: [410, 410, 410],
        red: [800, 400, 400],
        against_red: [616, 616, 616],
    },
];

impl Video {
    /// Four by four pixels of `content` at `frame_rate` that all show
    /// `colours`.
    pub fn of(content: Content, frame_rate: (u32, u32), colours: Vec<[u16; 3]>) -> Self {
        Self {
            bit_depth: content.bit_depth,
            colour_encoding: content.encoding,
            background: content.black,
            ..Self::full_frame(frame_rate, colours)
        }
    }
}

impl Content {
    /// A change between black and the bright level: a luminance transition.
    pub fn luminance(self) -> ([u16; 3], [u16; 3]) {
        (self.black, self.bright)
    }

    /// A change between the red and the colour against it: a red transition.
    pub fn red(self) -> ([u16; 3], [u16; 3]) {
        (self.against_red, self.red)
    }
}

/// `definition`, drawn with the code values of `content`, at `frame_rate`,
/// on `background`.
pub fn in_content(
    definition: VideoDefinition,
    content: Content,
    (numerator, denominator): (u32, u32),
    background: [u16; 3],
) -> VideoDefinition {
    VideoDefinition {
        bit_depth: content.bit_depth,
        colour_encoding: content.encoding,
        frame_rate: Rational {
            numerator,
            denominator,
        },
        background,
        ..definition
    }
}

/// What `found` gives at 30 frames per second, after checking that it gives
/// the same at 25. The frame rate cannot move a limit that compares the
/// light of one frame or of two, and the run at 25 shows that it does not.
pub fn the_same_at_30_and_25<T: PartialEq + Debug>(found: impl Fn((u32, u32)) -> T) -> T {
    let at_30 = found(THIRTY.pair());
    assert_eq!(found(PAL.pair()), at_30, "the same at 25 frames per second");
    at_30
}

/// The frame rate of a definition whose frames `at_milliseconds` shows at
/// times of their own. Nothing reads it.
pub const AT_MILLISECONDS: (u32, u32) = (1_000, 1);

/// The frames of `definition`, each shown from the millisecond `times`
/// gives it: a video with a variable frame rate. The definition's own frame
/// rate is not read.
pub fn at_milliseconds<'a>(
    definition: &'a VideoDefinition,
    times: &'a [i64],
) -> impl Iterator<Item = Frame> + 'a {
    let colour = colour_of(definition.colour_encoding);
    let time_base = TimeBase::new(1, 1_000).expect("a frame rate above zero");
    let frames = CachedRenderedFrames::new(definition, colour, move |index| Timestamp {
        pts: times[index],
        time_base,
    });
    assert_eq!(frames.len(), times.len(), "one time per frame");
    frames
}

/// The colours of a pixel that starts at `first` and changes to the other
/// of `first` and `other` at each millisecond of `changes`, and the times of
/// the frames that show them: the frames of `variable_frame_times` with a
/// frame at each change, at each time of `also_at`, and at `end`.
pub fn changing_at_milliseconds(
    (first, other): ([u16; 3], [u16; 3]),
    changes: &[i64],
    also_at: &[i64],
    end: i64,
) -> (Vec<[u16; 3]>, Vec<i64>) {
    let at: Vec<i64> = changes.iter().chain(also_at).copied().collect();
    let times = variable_frame_times(&at, end);
    let frames: Vec<usize> = changes
        .iter()
        .map(|change| {
            times
                .binary_search(change)
                .expect("a frame at every change")
        })
        .collect();
    (toggling(first, other, &frames, times.len()), times)
}

/// Analyses the frames of `definition` shown at `times` against
/// `rule_sets`, without the pattern check.
pub fn analyse_at_milliseconds(
    definition: &VideoDefinition,
    times: &[i64],
    rule_sets: &[RuleSet],
) -> Analysis {
    analyse_frames(
        ViewingCondition::Default,
        at_milliseconds(definition, times),
        rule_sets,
    )
}

/// The verdicts of the five rule sets on the frames of `definition` shown at
/// `times`, analysed like those of [`verdicts`].
pub fn verdicts_at_milliseconds(definition: &VideoDefinition, times: &[i64]) -> Verdicts {
    without_a_tier(verdicts_of_at_milliseconds(definition, times, &RULE_SETS))
}

/// The verdicts of `rule_sets` on the frames of `definition` shown at
/// `times`, analysed together and each on its own like those of
/// [`verdicts_of`].
pub fn verdicts_of_at_milliseconds<const N: usize>(
    definition: &VideoDefinition,
    times: &[i64],
    rule_sets: &[RuleSet; N],
) -> [Verdict; N] {
    verdicts_with(
        |rule_sets| analyse_at_milliseconds(definition, times, rule_sets),
        rule_sets,
    )
}

/// The kinds of flash each of the five rule sets fails for on the frames of
/// `definition` shown at `times`, as [`kinds`] gives them.
pub fn kinds_at_milliseconds(definition: &VideoDefinition, times: &[i64]) -> Kinds {
    verdicts_at_milliseconds(definition, times);
    kinds_of(&analyse_at_milliseconds(definition, times, &WITHOUT_A_TIER))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpus(count: usize) -> NonZeroUsize {
        NonZeroUsize::new(count).expect("a positive processor count")
    }

    #[test]
    fn the_default_limit_keeps_four_workers() {
        assert_eq!(workers_under(1_800_000_000, cpus(24)), 4);
        assert_eq!(workers_under(1_800_000_000, cpus(4)), 4);
    }

    #[test]
    fn three_times_the_default_limit_gets_three_times_the_workers() {
        assert_eq!(workers_under(5_400_000_000, cpus(24)), 12);
    }

    #[test]
    fn a_limit_below_a_quarter_of_the_default_keeps_one_worker() {
        assert_eq!(workers_under(400_000_000, cpus(24)), 1);
    }

    #[test]
    fn workers_never_exceed_available_processors() {
        assert_eq!(workers_under(3_600_000_000, cpus(4)), 4);
        assert_eq!(workers_under(5_400_000_000, cpus(4)), 4);
    }

    #[test]
    fn threads_split_processors_across_concurrent_analyses() {
        // 1,875 MB under 3,600 MB fits only 1 analysis at a time, so it takes all 4 processors.
        assert_eq!(threads_for(1_875_000_000, 3_600_000_000, cpus(4)), cpus(4));
        // 1,875 MB under 5,400 MB fits 2 analyses at a time, so each takes 12 of 24 processors.
        assert_eq!(
            threads_for(1_875_000_000, 5_400_000_000, cpus(24)),
            cpus(12)
        );
        // WCAG (674 MB) under 1,800 MB fits 2 analyses at a time, so each takes 2 of 4 processors.
        assert_eq!(threads_for(674_000_000, 1_800_000_000, cpus(4)), cpus(2));
        // Broadcast flash-only (1,485 MB) under 1,800 MB fits 1 analysis, taking all 4 processors.
        assert_eq!(threads_for(1_485_000_000, 1_800_000_000, cpus(4)), cpus(4));
        // Small analyses (276 MB) fit 6 at once under 1,800 MB, so each takes at least 1 thread.
        assert_eq!(threads_for(276_000_000, 1_800_000_000, cpus(4)), cpus(1));
        // An analysis larger than the limit runs alone and takes all processors.
        assert_eq!(threads_for(2_000_000_000, 1_800_000_000, cpus(4)), cpus(4));
    }
}
