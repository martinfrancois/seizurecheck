//! The glue that feeds rendered frames to the analysis.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;

use seizurecheck_core::analysis::{Analysis, Analyzer, AnalyzerOptions, Offered, Verdict};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::pattern::{PatternKind, PatternResult, PatternWarningKind};
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet,
};
use seizurecheck_core::time_range::{Margins, TimeRange};
use seizurecheck_core::viewing_condition::{Length, Screen, ViewingCondition};
use seizurecheck_testgen::pattern::{Expected, Motion, Pattern, PatternLayer, PatternTest, Shape};
use seizurecheck_testgen::trace::Verdict as Expectation;
use seizurecheck_testgen::{ColourEncoding, Rational, Samples};

/// The rule sets with a pattern rule, in the order the tests write their verdicts and warnings.
pub const WITH_A_PATTERN_RULE: [RuleSet; 4] =
    [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020];

/// The pattern verdicts of the rule sets with a pattern rule, in the order of
/// [`WITH_A_PATTERN_RULE`].
pub type Verdicts = [Verdict; WITH_A_PATTERN_RULE.len()];

/// A pattern failure under every rule set with a pattern rule.
pub const ALL_FAIL: Verdicts = [Verdict::Fail; WITH_A_PATTERN_RULE.len()];

/// No pattern failure under any rule set with a pattern rule.
pub const ALL_PASS: Verdicts = [Verdict::Pass; WITH_A_PATTERN_RULE.len()];

/// The kinds of the pattern warnings of the rule sets with a pattern rule, in the order of
/// [`WITH_A_PATTERN_RULE`].
pub type Warnings = [Vec<PatternWarningKind>; WITH_A_PATTERN_RULE.len()];

/// The memory that the analyses running at once in this test binary may hold together.
#[path = "../memory_limit/mod.rs"]
mod memory_limit;

/// The most pixels per frame, counted once per rule set, that the analyses running at once in
/// this test binary may hold together under the default memory limit of 1.8 GB: one 1920 x 1080
/// frame under the four rule sets with a pattern rule. Since they also count transitions between
/// turning points, such an analysis holds up to about 960 MB on sRGB content and 1.6 GB on SDR
/// video, so two no longer fit. A larger one, above this number of pixels, runs alone: one of
/// 3840 x 2160 under the four rule sets, a still pattern, holds about 1 GB. See
/// `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`
/// and `docs/adr/0571-what-the-flash-stages-still-hold-per-pixel.md`.
const PIXELS_AT_THE_DEFAULT_LIMIT: u64 = 1920 * 1080 * 4;

/// [`PIXELS_AT_THE_DEFAULT_LIMIT`] in proportion to the memory limit that the environment sets,
/// and exactly it when the environment sets none.
fn pixels_at_once() -> u64 {
    let pixels = u128::from(PIXELS_AT_THE_DEFAULT_LIMIT) * u128::from(memory_limit::bytes())
        / u128::from(memory_limit::DEFAULT_BYTES);
    u64::try_from(pixels).expect("fewer pixels than bytes")
}

static RUNNING: Mutex<u64> = Mutex::new(0);
static FREED: Condvar = Condvar::new();

/// The pixels of one running analysis, counted once per rule set, given back when dropped.
struct Slot(u64);

impl Slot {
    fn take(pixels: u64) -> Self {
        let limit = pixels_at_once();
        let mut running = RUNNING.lock().expect("no test panicked holding the count");
        while *running > 0 && *running + pixels > limit {
            running = FREED
                .wait(running)
                .expect("no test panicked holding the count");
        }
        *running += pixels;
        Self(pixels)
    }
}

/// How many threads one analysis of `pixels` under `limit` takes on `processors`
/// processors: the processors split evenly across the largest number of equal
/// analyses that fit under `limit` at once, at least one.
fn threads_for(pixels: u64, limit: u64, processors: NonZeroUsize) -> NonZeroUsize {
    let footprint = pixels.min(limit);
    let max_concurrent = limit.checked_div(footprint).map_or(u64::MAX, |n| n.max(1));
    let share = u64::try_from(processors.get()).expect("a count of processors fits in u64")
        / max_concurrent;
    usize::try_from(share)
        .ok()
        .and_then(NonZeroUsize::new)
        .unwrap_or(NonZeroUsize::MIN)
}

impl Slot {
    /// The share of the processors for one analysis under [`pixels_at_once`],
    /// split evenly across the largest number of equal analyses that fit at once,
    /// at least one thread, so that the analyses that hold slots at once keep
    /// the processors busy without oversubscribing them. The result is the same
    /// on any number of threads, as
    /// `every_number_of_threads_gives_the_same_analysis_of_patterns` checks. See
    /// `docs/adr/0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md`.
    fn threads(&self) -> NonZeroUsize {
        let processors = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
        threads_for(self.0, pixels_at_once(), processors)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        // A test that panicked while holding a slot still gives it back.
        let mut running = RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *running -= self.0;
        FREED.notify_all();
    }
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

/// A test generator frame as a frame of the analysis.
pub fn core_frame(frame: seizurecheck_testgen::Frame) -> Frame {
    let format = FrameFormat {
        width: frame.width,
        height: frame.height,
        bit_depth: BitDepth::new(frame.bit_depth).expect("a bit depth the generator renders"),
        colour: colour_of(frame.colour_encoding),
        field_order: FieldOrder::Progressive,
    };
    let timestamp = Timestamp {
        pts: frame.timestamp,
        time_base: TimeBase::new(frame.time_base.numerator, frame.time_base.denominator)
            .expect("a frame rate above zero"),
    };
    let samples = match frame.samples {
        Samples::Eight(samples) => samples.into_iter().map(u16::from).collect(),
        Samples::Sixteen(samples) => samples,
    };
    Frame::new(format, timestamp, Pixels::PackedRgb(samples)).expect("a rendered frame is valid")
}

/// Analyses `frames` against `rule_sets` under `viewing_condition` on the share of the processors
/// that its share of [`pixels_at_once`] gives it.
pub fn analyse_frames(
    viewing_condition: ViewingCondition,
    frames: impl Iterator<Item = Frame>,
    rule_sets: &[RuleSet],
) -> Analysis {
    analyse_on(viewing_condition, frames, rule_sets, None, Ending::Unstated)
}

/// Analyses `frames` against `rule_sets` under `viewing_condition` on `threads` threads.
pub fn analyse_frames_on_threads(
    viewing_condition: ViewingCondition,
    frames: impl Iterator<Item = Frame>,
    rule_sets: &[RuleSet],
    threads: NonZeroUsize,
) -> Analysis {
    analyse_on(
        viewing_condition,
        frames,
        rule_sets,
        Some(threads),
        Ending::Unstated,
    )
}

/// A stated viewing condition of 3.2 picture heights: a screen 270 mm high seen from 864 mm. At
/// 1920 x 1080 its band reaches from 3.26 pixels a pair, a little coarser than the default's
/// fine end from 3 picture heights, to 147.1, so coarse stripes are found along the scan lines
/// near their normal only. The default's coarse end, from 9 picture heights, finds them along
/// every line.
pub fn from_3_2_picture_heights() -> ViewingCondition {
    ViewingCondition::stated(Screen::millimetres(480, 270), Length::millimetres(864))
        .expect("a screen")
}

/// Analyses `frames` against `rule_sets` under `viewing_condition`, ending as `ending` says.
pub fn analyse_frames_ending(
    viewing_condition: ViewingCondition,
    frames: impl Iterator<Item = Frame>,
    rule_sets: &[RuleSet],
    ending: Ending,
) -> Analysis {
    analyse_on(viewing_condition, frames, rule_sets, None, ending)
}

/// Where a video's last frame stops being shown.
#[derive(Clone, Copy)]
pub enum Ending {
    /// The video does not say.
    Unstated,
    /// The video says, at this time.
    At(Timestamp),
    /// The analysis reads the range with these margins, and the video goes on past them.
    Range(TimeRange, Margins),
}

/// Analyses `frames` on `threads` threads, or on its slot's share of the processors, ending as
/// `ending` says.
fn analyse_on(
    viewing_condition: ViewingCondition,
    frames: impl Iterator<Item = Frame>,
    rule_sets: &[RuleSet],
    threads: Option<NonZeroUsize>,
    ending: Ending,
) -> Analysis {
    let mut frames = frames.peekable();
    let format = *frames.peek().expect("at least one frame").format();
    let rule_sets_count = u64::try_from(rule_sets.len()).expect("a handful of rule sets");
    let slot = Slot::take(u64::from(format.width) * u64::from(format.height) * rule_sets_count);
    let threads = threads.unwrap_or_else(|| slot.threads());
    let (time_range, margins) = match ending {
        Ending::Range(range, margins) => (Some(range), Some(margins)),
        Ending::Unstated | Ending::At(_) => (None, None),
    };
    let options = AnalyzerOptions {
        time_range,
        margins,
        threads,
        ..AnalyzerOptions::default()
    };
    let mut analyzer = Analyzer::with_options(rule_sets, viewing_condition, format, options)
        .expect("content the rule sets can measure");
    match ending {
        Ending::Range(..) => {
            // Each frame with the time of the one after it, as the command offers them.
            while let Some(frame) = frames.next() {
                let next = frames.peek().map(Frame::timestamp);
                if analyzer.offer(&frame, next).expect("frames in order") == Offered::Ended {
                    break;
                }
            }
        }
        Ending::Unstated | Ending::At(_) => {
            for frame in frames {
                analyzer.push(&frame).expect("frames in order");
            }
        }
    }
    match ending {
        Ending::At(end) => analyzer.finish_at(end),
        Ending::Unstated | Ending::Range(..) => analyzer.finish(),
    }
    .expect("at least one frame")
}

/// The largest area of a failure of `kind` under ITU-R, the first rule set analysed, 0 when there
/// is none.
pub fn largest(analysis: &Analysis, kind: PatternKind) -> u64 {
    analysis.results[0]
        .pattern
        .as_ref()
        .map_or(&[][..], |pattern| &pattern.failures[..])
        .iter()
        .filter(|failure| failure.kind == kind)
        .map(|failure| failure.area_pixels)
        .max()
        .unwrap_or(0)
}

/// Whether a rule set's pattern check found a failure.
pub fn pattern_failed(pattern: Option<&PatternResult>) -> bool {
    pattern.is_some_and(|pattern| !pattern.failures.is_empty())
}

/// The kinds of the pattern warnings of a result, each once, in a fixed order.
pub fn warning_kinds(pattern: Option<&PatternResult>) -> Vec<PatternWarningKind> {
    let order = [
        PatternWarningKind::PatternsAddUp,
        PatternWarningKind::UncountedPattern,
        PatternWarningKind::FlowingPattern,
        PatternWarningKind::ShortPattern,
    ];
    order
        .into_iter()
        .filter(|kind| {
            pattern.is_some_and(|pattern| pattern.warnings.iter().any(|w| w.kind == *kind))
        })
        .collect()
}

/// Runs `check` on every item on up to four threads, each item on its own, and returns the results
/// in the order of the items. The threads change no result, only how long the run takes, and
/// analyses wait for room under [`pixels_at_once`].
pub fn on_four_threads<T: Sync, R: Send>(items: &[T], check: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let worker_count = 4.min(items.len());
    if worker_count <= 1 {
        return items.iter().map(check).collect();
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
                        found.push((index, check(item)));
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

/// The pattern verdicts of the rule sets with a pattern rule, and the kinds of their pattern
/// warnings, in the order of [`WITH_A_PATTERN_RULE`].
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub verdicts: Verdicts,
    pub warnings: Warnings,
}

/// A pass of every rule set with the warning for a flowing pattern under each.
pub fn flowing() -> Found {
    Found {
        verdicts: ALL_PASS,
        warnings: core::array::from_fn(|_| vec![PatternWarningKind::FlowingPattern]),
    }
}

/// What the rule sets with a pattern rule found in `analysis`, which analysed
/// [`WITH_A_PATTERN_RULE`].
pub fn found(analysis: &Analysis) -> Found {
    let pattern = |index: usize| analysis.results[index].pattern.as_ref();
    let verdict = |index| {
        if pattern_failed(pattern(index)) {
            Verdict::Fail
        } else {
            Verdict::Pass
        }
    };
    Found {
        verdicts: core::array::from_fn(verdict),
        warnings: core::array::from_fn(|index| warning_kinds(pattern(index))),
    }
}

/// A video of `layers` on black, `width` x `height` at `fps`, as the test generator draws it
/// in `encoding` at `bit_depth`.
pub struct Layered {
    pub width: u32,
    pub height: u32,
    pub fps: [u32; 2],
    pub frames: u32,
    pub encoding: ColourEncoding,
    pub bit_depth: u8,
    pub layers: Vec<PatternLayer>,
}

impl Layered {
    /// An 8-bit sRGB video at 1920 x 1080 and 30 frames per second.
    pub fn hd(frames: u32, layers: Vec<PatternLayer>) -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: [30, 1],
            frames,
            encoding: ColourEncoding::Srgb,
            bit_depth: 8,
            layers,
        }
    }

    /// An 8-bit sRGB video at 960 x 540, half of 1920 x 1080 each way, and 30 frames per
    /// second. Tiles and the band scale with the frame, so a test whose lengths are halved finds
    /// what it finds at 1920 x 1080, on a quarter of the pixels.
    pub fn half_hd(frames: u32, layers: Vec<PatternLayer>) -> Self {
        Self {
            width: 960,
            height: 540,
            ..Self::hd(frames, layers)
        }
    }

    /// What the rule sets with a pattern rule find in it under the default viewing condition.
    pub fn found(self) -> Found {
        self.found_under(ViewingCondition::Default)
    }

    /// What the rule sets with a pattern rule find in it under `viewing_condition`.
    pub fn found_under(self, viewing_condition: ViewingCondition) -> Found {
        found(&self.analysis_under(viewing_condition, &WITH_A_PATTERN_RULE))
    }

    /// What they find when its frames are shown from the millisecond `times` gives each: a
    /// video with a variable frame rate. Its own frame rate is not read.
    pub fn found_at_milliseconds(self, times: &[i64]) -> Found {
        self.found_at_milliseconds_ending(times, Ending::Unstated)
    }

    /// The same, with the last frame ending as `ending` says, in a time base of milliseconds.
    pub fn found_at_milliseconds_ending(self, times: &[i64], ending: Ending) -> Found {
        let test = self.test();
        assert_eq!(
            Ok(times.len()),
            usize::try_from(self.frames),
            "one time per frame"
        );
        let frames = test
            .frames_as(self.encoding, self.bit_depth)
            .expect("a video the generator draws")
            .zip(times)
            .map(|(mut frame, &time)| {
                frame.timestamp = time;
                frame.time_base = Rational {
                    numerator: 1,
                    denominator: 1_000,
                };
                core_frame(frame)
            });
        found(&analyse_on(
            ViewingCondition::Default,
            frames,
            &WITH_A_PATTERN_RULE,
            None,
            ending,
        ))
    }

    /// Its analysis against `rule_sets` under the default viewing condition.
    pub fn analysis(self, rule_sets: &[RuleSet]) -> Analysis {
        self.analysis_under(ViewingCondition::Default, rule_sets)
    }

    /// Its analysis against `rule_sets` under `viewing_condition`.
    pub fn analysis_under(
        self,
        viewing_condition: ViewingCondition,
        rule_sets: &[RuleSet],
    ) -> Analysis {
        let test = self.test();
        let frames = test
            .frames_as(self.encoding, self.bit_depth)
            .expect("a video the generator draws")
            .map(core_frame);
        analyse_frames(viewing_condition, frames, rule_sets)
    }

    /// The video as a test of the generator's format.
    fn test(&self) -> PatternTest {
        // The generator's format holds an expected verdict per test. These tests state theirs
        // in their asserts, so the one here is never read.
        let unread = Expectation::Pass;
        PatternTest {
            id: String::new(),
            note: String::new(),
            width: self.width,
            height: self.height,
            fps: self.fps,
            frames: self.frames,
            background: 0,
            layers: self.layers.clone(),
            expect: Expected {
                itu: unread,
                ofcom: unread,
                iso: unread,
                nhk: unread,
            },
            viewing: None,
            warns: Vec::new(),
            limit: None,
            reading: None,
        }
    }
}

/// What the rule sets with a pattern rule find in an 8-bit sRGB grey video at 30 frames per
/// second whose code value at column `x` and row `y` of frame `frame` is `grey(frame, x, y)`.
pub fn drawn(width: u32, height: u32, frames: u32, grey: impl Fn(u32, u32, u32) -> u16) -> Found {
    found(&drawn_analysis(
        width,
        height,
        frames,
        grey,
        &WITH_A_PATTERN_RULE,
    ))
}

/// The analysis of the video of [`drawn`] against `rule_sets`.
pub fn drawn_analysis(
    width: u32,
    height: u32,
    frames: u32,
    grey: impl Fn(u32, u32, u32) -> u16,
    rule_sets: &[RuleSet],
) -> Analysis {
    let times: Vec<i64> = (0..i64::from(frames)).collect();
    drawn_analysis_at(
        width,
        height,
        [1, 30],
        &times,
        grey,
        rule_sets,
        Ending::Unstated,
    )
}

/// The analysis of the video of [`drawn`] when its frame `frame` is shown at `times[frame]`, in
/// units of `unit[0] / unit[1]` seconds, against `rule_sets`.
pub fn drawn_analysis_at(
    width: u32,
    height: u32,
    unit: [u32; 2],
    times: &[i64],
    grey: impl Fn(u32, u32, u32) -> u16,
    rule_sets: &[RuleSet],
    ending: Ending,
) -> Analysis {
    let frames = drawn_frames(width, height, unit, times, grey);
    analyse_frames_ending(ViewingCondition::Default, frames, rule_sets, ending)
}

/// The frames of the video of [`drawn_analysis_at`].
pub fn drawn_frames<'a>(
    width: u32,
    height: u32,
    unit: [u32; 2],
    times: &'a [i64],
    grey: impl Fn(u32, u32, u32) -> u16 + 'a,
) -> impl Iterator<Item = Frame> + 'a {
    let format = FrameFormat {
        width,
        height,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: colour_of(ColourEncoding::Srgb),
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(unit[0], unit[1]).expect("a unit of time above zero");
    let w = usize::try_from(width).expect("width fits in usize");
    let h = usize::try_from(height).expect("height fits in usize");
    (0u32..).zip(times).map(move |(frame, &pts)| {
        let grey = &grey;
        let mut samples = vec![0_u16; w * h * 3];
        for (y, row) in samples.chunks_exact_mut(w * 3).enumerate() {
            let y = u32::try_from(y).expect("row fits in u32");
            for (x, pixel) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let value = grey(frame, u32::try_from(x).expect("column fits in u32"), y);
                *pixel = [value; 3];
            }
        }
        let timestamp = Timestamp { pts, time_base };
        Frame::new(format, timestamp, Pixels::PackedRgb(samples)).expect("a drawn frame is valid")
    })
}

/// Maximum bytes of 16-bit drawn frame samples cached per iterator.
const MAX_DRAWN_CACHE_BYTES: usize = 100 * 1024 * 1024;

/// Fills `row` with grey pixels whose R, G and B samples equal `grey_at_x(x)`.
pub fn fill_row_from(row: &mut [u16], grey_at_x: impl Fn(u32) -> u16) {
    for (x, pixel) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let value = grey_at_x(u32::try_from(x).expect("column fits in u32"));
        *pixel = [value; 3];
    }
}

/// Copies the first `row_len` samples of `slice` across the rest of `slice`, doubling each copy.
pub fn repeat_first_row(slice: &mut [u16], row_len: usize) {
    let mut filled = row_len;
    while filled < slice.len() {
        let count = filled.min(slice.len() - filled);
        slice.copy_within(..count, filled);
        filled += count;
    }
}

/// Yields 8-bit sRGB frames drawn on demand by `draw(key, samples)`, reusing the rendered
/// `Vec<u16>` across frames with the same `key_of(frame)` up to [`MAX_DRAWN_CACHE_BYTES`] and
/// evicting cached pictures as soon as their last frame is yielded.
pub fn drawn_by_key_frames<'a, K: Ord + 'a>(
    width: u32,
    height: u32,
    unit: [u32; 2],
    times: &'a [i64],
    key_of: impl Fn(u32) -> K + 'a,
    draw: impl Fn(&K, &mut [u16]) + 'a,
) -> impl Iterator<Item = Frame> + 'a {
    let format = FrameFormat {
        width,
        height,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: colour_of(ColourEncoding::Srgb),
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(unit[0], unit[1]).expect("a unit of time above zero");
    let w = usize::try_from(width).expect("width fits in usize");
    let h = usize::try_from(height).expect("height fits in usize");
    let sample_len = w * h * 3;
    let frame_bytes = sample_len.saturating_mul(2);
    let mut remaining: BTreeMap<K, usize> = BTreeMap::new();
    for frame in 0..u32::try_from(times.len()).expect("frame count fits in u32") {
        *remaining.entry(key_of(frame)).or_insert(0) += 1;
    }
    let mut cache: BTreeMap<K, Vec<u16>> = BTreeMap::new();
    let mut cache_bytes = 0usize;
    (0u32..).zip(times).map(move |(frame, &pts)| {
        let key = key_of(frame);
        let uses_left = {
            let count = remaining
                .get_mut(&key)
                .expect("every frame index was counted");
            *count -= 1;
            *count
        };
        let samples = match cache.entry(key) {
            Entry::Occupied(entry) => {
                if uses_left == 0 {
                    cache_bytes -= frame_bytes;
                    entry.remove()
                } else {
                    entry.get().clone()
                }
            }
            Entry::Vacant(entry) => {
                let mut samples = vec![0_u16; sample_len];
                draw(entry.key(), &mut samples);
                if uses_left > 0
                    && cache_bytes
                        .checked_add(frame_bytes)
                        .is_some_and(|bytes| bytes <= MAX_DRAWN_CACHE_BYTES)
                {
                    entry.insert(samples.clone());
                    cache_bytes += frame_bytes;
                }
                samples
            }
        };
        let timestamp = Timestamp { pts, time_base };
        Frame::new(format, timestamp, Pixels::PackedRgb(samples)).expect("a drawn frame is valid")
    })
}

/// The analysis of [`drawn_by_key_frames`] against `rule_sets`.
pub fn drawn_by_key_analysis<K: Ord>(
    width: u32,
    height: u32,
    frames: u32,
    key_of: impl Fn(u32) -> K,
    draw: impl Fn(&K, &mut [u16]),
    rule_sets: &[RuleSet],
) -> Analysis {
    let times: Vec<i64> = (0..i64::from(frames)).collect();
    let frames = drawn_by_key_frames(width, height, [1, 30], &times, key_of, draw);
    analyse_frames(ViewingCondition::Default, frames, rule_sets)
}

/// What the rule sets with a pattern rule find in the video of [`drawn_by_key_analysis`].
pub fn drawn_by_key<K: Ord>(
    width: u32,
    height: u32,
    frames: u32,
    key_of: impl Fn(u32) -> K,
    draw: impl Fn(&K, &mut [u16]),
) -> Found {
    found(&drawn_by_key_analysis(
        width,
        height,
        frames,
        key_of,
        draw,
        &WITH_A_PATTERN_RULE,
    ))
}

/// Like [`drawn_analysis_at`] for a video whose rows are identical within each frame: one row is
/// evaluated per distinct key `key_of(frame)` and copied across every row.
pub fn drawn_columns_analysis_at<K: Ord>(
    width: u32,
    height: u32,
    unit: [u32; 2],
    times: &[i64],
    key_of: impl Fn(u32) -> K,
    grey_at_x: impl Fn(&K, u32) -> u16,
    rule_sets: &[RuleSet],
) -> Analysis {
    let row_len = usize::try_from(width).expect("width fits in usize") * 3;
    let frames = drawn_by_key_frames(width, height, unit, times, key_of, move |key, samples| {
        fill_row_from(&mut samples[..row_len], |x| grey_at_x(key, x));
        repeat_first_row(samples, row_len);
    });
    analyse_frames(ViewingCondition::Default, frames, rule_sets)
}

/// What the rule sets with a pattern rule find in [`drawn_columns_analysis_at`].
pub fn drawn_columns_at<K: Ord>(
    width: u32,
    height: u32,
    unit: [u32; 2],
    times: &[i64],
    key_of: impl Fn(u32) -> K,
    grey_at_x: impl Fn(&K, u32) -> u16,
) -> Found {
    found(&drawn_columns_analysis_at(
        width,
        height,
        unit,
        times,
        key_of,
        grey_at_x,
        &WITH_A_PATTERN_RULE,
    ))
}

/// The analysis of a 30 fps `y`-independent grey video against `rule_sets`.
pub fn drawn_columns_analysis<K: Ord>(
    width: u32,
    height: u32,
    frames: u32,
    key_of: impl Fn(u32) -> K,
    grey_at_x: impl Fn(&K, u32) -> u16,
    rule_sets: &[RuleSet],
) -> Analysis {
    let times: Vec<i64> = (0..i64::from(frames)).collect();
    drawn_columns_analysis_at(width, height, [1, 30], &times, key_of, grey_at_x, rule_sets)
}

/// What the rule sets with a pattern rule find in a 30 fps `y`-independent grey video.
pub fn drawn_columns<K: Ord>(
    width: u32,
    height: u32,
    frames: u32,
    key_of: impl Fn(u32) -> K,
    grey_at_x: impl Fn(&K, u32) -> u16,
) -> Found {
    found(&drawn_columns_analysis(
        width,
        height,
        frames,
        key_of,
        grey_at_x,
        &WITH_A_PATTERN_RULE,
    ))
}

/// Upright stripes of `period` pixels, half light and half dark, light at column 0.
pub fn upright_stripes(period: i64, light: u16, dark: u16) -> Pattern {
    Pattern::Stripes {
        a: 1,
        b: 0,
        period,
        duty: period / 2,
        light,
        dark,
        wave: None,
    }
}

/// One layer of `pattern` on `shape`, moved by `motion`.
pub fn layer(pattern: Pattern, shape: Shape, motion: Option<Motion>) -> PatternLayer {
    PatternLayer {
        pattern,
        shape,
        motion,
    }
}

/// The pixels from column `x` and row `y` on, `w` wide and `h` high.
pub const fn rect(x: u32, y: u32, w: u32, h: u32) -> Shape {
    Shape::Rect { x, y, w, h }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpus(count: usize) -> NonZeroUsize {
        NonZeroUsize::new(count).expect("a positive processor count")
    }

    #[test]
    fn slot_threads_split_processors_across_concurrent_analyses() {
        let hd4 = PIXELS_AT_THE_DEFAULT_LIMIT;
        assert_eq!(threads_for(hd4, hd4, cpus(4)), cpus(4));
        assert_eq!(threads_for(hd4, hd4 * 3 / 2, cpus(4)), cpus(4));
        assert_eq!(threads_for(hd4, hd4 * 2, cpus(4)), cpus(2));
        assert_eq!(threads_for(hd4 / 4, hd4, cpus(4)), cpus(1));
        assert_eq!(threads_for(hd4 * 4, hd4, cpus(4)), cpus(4));
    }
}
