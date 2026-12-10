//! The glue that feeds rendered frames to the analysis.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;

use seizurecheck_core::analysis::{Analysis, Analyzer, Offered, Verdict};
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
/// video, so two no longer fit. A larger one runs alone, above the limit: one of 3840 x 2160
/// under the four rule sets holds 2.0 GB. See
/// `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`.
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

impl Slot {
    /// The same share of the processors as of [`pixels_at_once`], at least one thread, so that
    /// the analyses that hold slots at once start no more threads than there are processors. On
    /// one thread, the analysis of 1920 x 1080 frames that fits would leave most processors
    /// idle. The result is the same on any number of threads, as
    /// `every_number_of_threads_gives_the_same_analysis_of_patterns` checks. See
    /// `docs/adr/0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md`.
    fn threads(&self) -> NonZeroUsize {
        let processors = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
        let limit = pixels_at_once();
        let share = u64::try_from(processors.get()).expect("a count of processors fits in u64")
            * self.0.min(limit)
            / limit;
        usize::try_from(share)
            .ok()
            .and_then(NonZeroUsize::new)
            .unwrap_or(NonZeroUsize::MIN)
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

/// The nearest default distance as a stated viewing condition: a screen 270 mm high seen from
/// 864 mm, 3.2 picture heights. Its band has the default's fine end and a coarse end of 147.1
/// pixels a pair at 1920 x 1080, so coarse stripes are found along the scan lines near their
/// normal only. The default's coarse end, from 9 picture heights, finds them along every line.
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
    let mut analyzer = Analyzer::new(rule_sets, viewing_condition, format)
        .and_then(|analyzer| analyzer.with_threads(threads))
        .expect("content the rule sets can measure");
    match ending {
        Ending::Range(range, margins) => {
            analyzer
                .limit_to(range, margins)
                .expect("no frame given yet");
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

/// Runs `check` on every item on four threads, each item on its own, and returns the results
/// in the order of the items. The threads change no result, only how long the run takes, and
/// analyses wait for room under [`pixels_at_once`].
pub fn on_four_threads<T: Sync, R: Send>(items: &[T], check: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, R)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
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

/// What the rule sets with a pattern rule find in the video of [`drawn`] when its frame
/// `frame` is shown at `times[frame]`, in units of `unit[0] / unit[1]` seconds.
pub fn drawn_at(
    width: u32,
    height: u32,
    unit: [u32; 2],
    times: &[i64],
    grey: impl Fn(u32, u32, u32) -> u16,
) -> Found {
    found(&drawn_analysis_at(
        width,
        height,
        unit,
        times,
        grey,
        &WITH_A_PATTERN_RULE,
        Ending::Unstated,
    ))
}

/// The analysis of the video of [`drawn_at`] against `rule_sets`.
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

/// The frames of the video of [`drawn_at`].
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
    (0u32..).zip(times).map(move |(frame, &pts)| {
        let grey = &grey;
        let w = usize::try_from(width).expect("width fits in usize");
        let h = usize::try_from(height).expect("height fits in usize");
        let mut samples = Vec::with_capacity(w * h * 3);
        for y in 0..height {
            for x in 0..width {
                let value = grey(frame, x, y);
                samples.extend_from_slice(&[value; 3]);
            }
        }
        let timestamp = Timestamp { pts, time_base };
        Frame::new(format, timestamp, Pixels::PackedRgb(samples)).expect("a drawn frame is valid")
    })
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
