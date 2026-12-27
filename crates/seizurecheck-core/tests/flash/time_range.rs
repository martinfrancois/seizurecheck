//! A time range: an analysis of a range gives exactly what an analysis of
//! a video holding only the frames it read gives on the range. Those frames
//! run from the frame on screen when the margin before the range begins to
//! the end of the margin after it.
//!
//! The tests check that definition by cutting those frames out as a video of
//! their own and comparing the complete results, at seven frame rates: for
//! every rule set on its own and all six together, with ranges that start
//! and end before, inside and after each failure, and for the pattern rules
//! of ITU-R BT.1702-3 and ISO 9241-391 on a video of regular stripes. That
//! comparison limits both analyses to the range, so the tests also check,
//! without that code, that the range reports every failure the plain
//! analysis of the cut-out video has on the range's frames. On the same
//! videos they also compare each range with the analysis of the whole video,
//! which reports the same failures there. A count looks back over no more
//! than the margin before a range covers: a pixel's last direction of change
//! expires after the counting window, so the margin holds one counting window
//! for the runs a frame counts and one more for the direction each of those
//! runs began against. The tests of a rise long before the flashing show it
//! on a video whose first change lies long before the range.

use core::mem::discriminant;
use core::num::{NonZeroU64, NonZeroUsize};
use std::thread;

use seizurecheck_core::analysis::{
    Analysis, AnalysisError, Analyzer, AnalyzerOptions, CountKind, Failure, FrameTime, Limit,
    Offered, Verdict, Warning, WarningKind,
};
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::pattern::{
    PatternFailure, PatternResult, PatternWarning, PatternWarningKind,
};
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, Interval, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS, Region,
    RuleSet, TRACE_2024, WCAG_2_3_1,
};
use seizurecheck_core::time_range::{Margins, Seconds, TimeRange, TimeRangeError};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{ColourEncoding, VideoDefinition};

use crate::fine_patterns::frames_sized;
use crate::motion_acceptance::in_lit_group;
use crate::nhk_jba::{GENTLE_BRIGHT, GENTLE_DARK};
use crate::support::{
    BLACK, GREY, RED, Video, WHITE, analyse_frames_on_threads, colour_of, core_frame_as, grey,
    layered, mask, small_toggling, toggling, within_the_lookback_alone,
};

/// The frame rates every range is checked at. At 120 frames per second
/// frames come close enough for fast flashes to merge under ISO 9241-391 and
/// the Trace proposal.
const FRAME_RATES: [(u32, u32); 7] = [
    (24, 1),
    (25, 1),
    (30_000, 1_001),
    (30, 1),
    (50, 1),
    (60, 1),
    (120, 1),
];

fn milliseconds(milliseconds: u64) -> Seconds {
    Seconds::new(milliseconds, NonZeroU64::new(1_000).expect("not 0"))
}

fn range(from: u64, to: Option<u64>) -> TimeRange {
    TimeRange::new(milliseconds(from), to.map(milliseconds))
        .expect("a range that ends after it starts")
}

/// The time of frame `index` at `frame_rate`, in microseconds, rounded down.
fn microseconds_of(index: usize, (numerator, denominator): (u32, u32)) -> u64 {
    u64::try_from(index).expect("a frame index fits in u64") * u64::from(denominator) * 1_000_000
        / u64::from(numerator)
}

/// A four by four frame that shows `colour(time in microseconds)` for
/// `length` milliseconds.
fn by_time(
    frame_rate: (u32, u32),
    length: u64,
    colour: impl Fn(u64) -> [u16; 3],
) -> VideoDefinition {
    let (numerator, denominator) = frame_rate;
    let count = (length * u64::from(numerator)).div_ceil(u64::from(denominator) * 1_000);
    let colours = (0..usize::try_from(count).expect("a frame count fits in usize"))
        .map(|index| colour(microseconds_of(index, frame_rate)))
        .collect();
    Video::full_frame(frame_rate, colours).definition()
}

/// Whether a toggle every `every` microseconds from `from` is at its second
/// colour at `time`.
fn toggled(time: u64, from: u64, every: u64) -> bool {
    ((time - from) / every) % 2 == 1
}

/// 12 s of bursts: 3.0 to 5.0 s black and white every 100 ms, which fails
/// every rule set; 6.0 to 7.0 s red and grey every 100 ms, a red flash with
/// no luminance flash; 8.0 to 9.0 s black and white every 400 ms, three
/// transitions in a second, which passes; 10.0 to 10.6 s black and white at
/// every frame, fast flashes that ISO 9241-391 and the Trace proposal merge.
fn bursts(frame_rate: (u32, u32)) -> VideoDefinition {
    let frame = microseconds_of(1, frame_rate);
    by_time(frame_rate, 12_000, |time| match time {
        3_000_000..5_000_000 if toggled(time, 3_000_000, 100_000) => WHITE,
        6_000_000..7_000_000 => {
            if toggled(time, 6_000_000, 100_000) {
                RED
            } else {
                GREY
            }
        }
        8_000_000..9_000_000 if toggled(time, 8_000_000, 400_000) => WHITE,
        10_000_000..10_600_000 if toggled(time, 10_000_000, frame) => WHITE,
        _ => BLACK,
    })
}

/// 14 s in which the whole frame changes between two greys 24 cd/m2 apart
/// every 125 ms from 1.0 to 12.0 s: four flashes in every second. That
/// fails the flash limit of the five rule sets without a tier, and under the
/// NHK/JBA guideline it stays within the relaxed tier for 2 s and then
/// breaks the tier's duration until it stops.
fn long_gentle_flashing(frame_rate: (u32, u32)) -> VideoDefinition {
    by_time(frame_rate, 14_000, |time| match time {
        1_000_000..12_000_000 if toggled(time, 1_000_000, 125_000) => GENTLE_BRIGHT,
        _ => GENTLE_DARK,
    })
}

/// The frames of `definition`.
fn frames(definition: &VideoDefinition) -> Vec<Frame> {
    definition
        .frames()
        .expect("a definition that renders")
        .map(|frame| core_frame_as(frame, colour_of(definition.colour_encoding)))
        .collect()
}

/// What an analysis of a range did with the frames.
#[derive(Debug, Default)]
struct Offers {
    skipped: usize,
    analysed: usize,
    ended: bool,
}

/// Offers the frames to an analysis limited to `range` with `margins`, the
/// way the command does: each with the time of the one after it, until the
/// analysis says it has ended.
fn analyse_range(
    frames: &[Frame],
    rule_sets: &[RuleSet],
    range: TimeRange,
    margins: Margins,
) -> (Result<Analysis, AnalysisError>, Offers) {
    let options = AnalyzerOptions {
        time_range: Some(range),
        margins: Some(margins),
        ..AnalyzerOptions::default()
    };
    let format = *frames[0].format();
    let mut analyzer =
        Analyzer::with_options(rule_sets, ViewingCondition::Default, format, options)
            .expect("content the rule sets can measure");
    let mut offers = Offers::default();
    for (index, frame) in frames.iter().enumerate() {
        let next = frames.get(index + 1).map(Frame::timestamp);
        match analyzer.offer(frame, next).expect("frames in order") {
            Offered::Skipped => offers.skipped += 1,
            Offered::Analysed => offers.analysed += 1,
            Offered::Ended => {
                offers.ended = true;
                break;
            }
        }
    }
    (analyzer.finish(), offers)
}

/// The plain analysis of every frame.
fn analyse_whole(frames: &[Frame], rule_sets: &[RuleSet]) -> Analysis {
    let mut analyzer = Analyzer::new(rule_sets, ViewingCondition::Default, *frames[0].format())
        .expect("content the rule sets can measure");
    for frame in frames {
        analyzer.push(frame).expect("frames in order");
    }
    analyzer.finish().expect("frames were given")
}

/// The time of frame `index`, counted from the first frame.
fn time_of(frames: &[Frame], index: usize) -> Seconds {
    let first = frames[0].timestamp();
    let timestamp = frames[index].timestamp();
    let ticks = u64::try_from(timestamp.pts - first.pts).expect("frames in order");
    Seconds::new(
        ticks * u64::from(timestamp.time_base.numerator()),
        NonZeroU64::new(u64::from(timestamp.time_base.denominator())).expect("not 0"),
    )
}

/// The positions of the first and the last frame inside `range`, or `None`
/// when no frame is.
fn frames_inside(frames: &[Frame], range: TimeRange) -> Option<(u64, u64)> {
    let inside: Vec<u64> = (0..frames.len())
        .filter(|&index| range.holds(time_of(frames, index)))
        .map(|index| u64::try_from(index).expect("an index fits in u64"))
        .collect();
    Some((*inside.first()?, *inside.last()?))
}

/// Where the first frame of a video cut out of a longer one lies in the
/// longer video.
#[derive(Clone, Copy, Debug)]
struct CutAt {
    /// The frames of the longer video before it.
    frames: u64,
    /// Its presentation timestamp in the longer video.
    pts: i64,
}

/// `frames` as a file of their own: the same pictures, with the first shown
/// at time 0.
fn cut_out(frames: &[Frame]) -> (Vec<Frame>, i64) {
    let first = frames[0].timestamp().pts;
    let cut = frames
        .iter()
        .map(|frame| {
            let timestamp = Timestamp {
                pts: frame.timestamp().pts - first,
                ..frame.timestamp()
            };
            Frame::new(*frame.format(), timestamp, frame.pixels().clone())
                .expect("the frame it was")
        })
        .collect();
    (cut, first)
}

/// `at`, a frame of the cut-out video, in the longer video.
fn in_the_longer(at: FrameTime, cut_at: CutAt) -> FrameTime {
    FrameTime {
        frame: at.frame + cut_at.frames,
        timestamp: Timestamp {
            pts: at.timestamp.pts + cut_at.pts,
            ..at.timestamp
        },
    }
}

/// `analysis` of a cut-out video, with the positions and timestamps of the
/// longer video.
fn in_the_longer_video(analysis: Analysis, cut_at: CutAt) -> Analysis {
    let mut analysis = analysis;
    for result in &mut analysis.results {
        for stretch in &mut result.transition_counts {
            stretch.start.pts += cut_at.pts;
            stretch.end.pts += cut_at.pts;
        }
        for failure in &mut result.failures {
            failure.start = in_the_longer(failure.start, cut_at);
            failure.end = in_the_longer(failure.end, cut_at);
            if let Limit::RelaxedDuration { since, until } = &mut failure.limit {
                *since = in_the_longer(*since, cut_at);
                *until = in_the_longer(*until, cut_at);
            }
        }
        for warning in &mut result.warnings {
            warning.start = in_the_longer(warning.start, cut_at);
            warning.end = in_the_longer(warning.end, cut_at);
        }
        if let Some(pattern) = &mut result.pattern {
            for failure in &mut pattern.failures {
                failure.start = in_the_longer(failure.start, cut_at);
                failure.end = in_the_longer(failure.end, cut_at);
                failure.onset = in_the_longer(failure.onset, cut_at);
            }
            for warning in &mut pattern.warnings {
                warning.start = in_the_longer(warning.start, cut_at);
                warning.end = in_the_longer(warning.end, cut_at);
            }
        }
    }
    analysis
}

/// What a range gave, what the analysis did with the frames, and the plain
/// analysis of the frames it read as a video of their own, in the positions
/// and times of the longer video.
struct Checked {
    limited: Result<Analysis, AnalysisError>,
    offers: Offers,
    read_alone: Analysis,
}

/// Checks that the range of `frames` gives exactly what the frames it read,
/// as a video of their own limited to the same range, give on the same
/// frames: the definition of a time range.
fn check_against_the_frames_read(
    what: &str,
    frames: &[Frame],
    rule_sets: &[RuleSet],
    range: TimeRange,
    margins: Margins,
) -> Checked {
    let (limited, offers) = analyse_range(frames, rule_sets, range, margins);
    // Preserve the unanalysed boundary frame too. Offering it tells both
    // analyses where the margin ends; without it, the cut-out video has an
    // unstated final-frame duration and its count stretch ends earlier.
    let offered = offers.analysed + usize::from(offers.ended);
    let (read, pts) = cut_out(&frames[offers.skipped..offers.skipped + offered]);
    // The range in the times of the cut-out video, whose first frame is the
    // first frame read.
    let first_read = time_of(frames, offers.skipped);
    let earlier = |time: Seconds| {
        time.checked_sub(first_read)
            .expect("the first frame read is shown no later")
    };
    let cut_range = TimeRange::new(earlier(range.from()), range.to().map(earlier))
        .expect("a range that ends after it starts");
    let (alone, alone_offers) = analyse_range(&read, rule_sets, cut_range, margins);
    assert_eq!(
        (
            alone_offers.skipped,
            alone_offers.analysed,
            alone_offers.ended
        ),
        (0, offers.analysed, offers.ended),
        "{what}: the cut-out video reads the same frames and ends the same way"
    );
    let cut_at = CutAt {
        frames: u64::try_from(offers.skipped).expect("a count fits in u64"),
        pts,
    };
    assert_eq!(
        limited,
        alone.map(|analysis| in_the_longer_video(analysis, cut_at)),
        "{what}: the range gives another result than the frames it read as a video of their own"
    );
    let read_alone =
        in_the_longer_video(analyse_whole(&read[..offers.analysed], rule_sets), cut_at);
    Checked {
        limited,
        offers,
        read_alone,
    }
}

/// Checks one range of one video against `rule_sets` together. Exactly
/// against the frames the range read, limited to the same range. Then,
/// without the code that limits an analysis to a range, against the plain
/// analysis of those frames, whose failures on the range the range must
/// report. And against the whole video, which on the test videos reports the
/// same failures on the range.
fn check(what: &str, frames: &[Frame], whole: &Analysis, rule_sets: &[RuleSet], range: TimeRange) {
    let margins = Margins::for_rule_sets(rule_sets);
    let Checked {
        limited,
        offers,
        read_alone,
    } = check_against_the_frames_read(what, frames, rule_sets, range, margins);
    let Some((first, last)) = frames_inside(frames, range) else {
        assert_eq!(
            limited,
            Err(AnalysisError::NoFrameInTheTimeRange),
            "{what}: a range without a frame"
        );
        return;
    };
    let limited = limited.expect("a range with a frame");
    assert!(
        margins.from_start
            || offers.analysed < frames.len()
            || range.from() == Seconds::ZERO
            || range.to().is_none(),
        "{what}: a range reads part of the video only"
    );
    let span = (first, last);
    assert_reports_what_reaches_in(
        &format!("{what}, the frames read"),
        &limited,
        &read_alone,
        span,
        Reference::FramesRead,
    );
    assert_reports_what_reaches_in(
        &format!("{what}, the whole video"),
        &limited,
        whole,
        span,
        Reference::WholeVideo,
    );
}

/// What a range is compared with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reference {
    /// The plain analysis of the frames the range read, as a video of their
    /// own: it decides every pattern warning on the same frames.
    FramesRead,
    /// The analysis of the whole video, which can decide a pattern warning at
    /// an edge of the range on frames the range did not read.
    WholeVideo,
}

/// Checks that `limited`, the result of a range whose frames are the
/// positions `first` to `last`, reports every failure of `reference` that
/// reaches into the range, cut at the range's edges, and nothing else.
fn assert_reports_what_reaches_in(
    what: &str,
    limited: &Analysis,
    reference: &Analysis,
    (first, last): (u64, u64),
    against: Reference,
) {
    for (limited, whole) in limited.results.iter().zip(&reference.results) {
        let rule_set = limited.rule_set.standard;
        // A use of the relaxed tier that is still going on where the range
        // ends draws its warning in the range, though the reference may
        // break a limit of the tier later in the same use, and one that began
        // before the range is reported from its first frame. Every other
        // warning is the same.
        let reaching_in_warnings: Vec<&Warning> = whole
            .warnings
            .iter()
            .filter(|warning| warning.end.frame >= first && warning.start.frame <= last)
            .collect();
        let (same, cut_at_an_edge): (Vec<&Warning>, Vec<&Warning>) = limited
            .warnings
            .iter()
            .partition(|warning| whole.warnings.contains(warning));
        assert!(
            same.iter()
                .all(|warning| reaching_in_warnings.contains(warning)),
            "{what}, {rule_set}: the warnings"
        );
        assert!(
            cut_at_an_edge
                .iter()
                .all(|warning| warning.end.frame == last || warning.start.frame == first),
            "{what}, {rule_set}: a warning the reference does not give\n{cut_at_an_edge:#?}"
        );
        let reaching_in: Vec<&Failure> = whole
            .failures
            .iter()
            .filter(|failure| failure.end.frame >= first && failure.start.frame <= last)
            .collect();
        assert_eq!(
            reaching_in.len(),
            limited.failures.len(),
            "{what}, {rule_set}: the failures reaching into the range\n{reaching_in:#?}\n{:#?}",
            limited.failures
        );
        for whole in reaching_in {
            let cut = limited
                .failures
                .iter()
                .find(|cut| {
                    cut.start.frame == whole.start.frame.max(first)
                        && (cut.kind, cut.clause) == (whole.kind, whole.clause)
                        && discriminant(&cut.limit) == discriminant(&whole.limit)
                })
                .unwrap_or_else(|| {
                    panic!("{what}, {rule_set}: no failure in the range for {whole:#?}")
                });
            assert_eq!(
                cut.end.frame,
                whole.end.frame.min(last),
                "{what}, {rule_set}"
            );
            assert_eq!(cut.region_pixels, whole.region_pixels, "{what}, {rule_set}");
            // The highest count can come at a frame outside the range.
            assert!(
                cut.transitions <= whole.transitions,
                "{what}, {rule_set}: {cut:#?} counts more than {whole:#?}"
            );
            assert!(cut.area_pixels <= whole.area_pixels, "{what}, {rule_set}");
            if whole.start.frame >= first && whole.end.frame <= last && starts_inside(whole, first)
            {
                assert_eq!(cut, whole, "{what}, {rule_set}: a failure inside the range");
            }
        }
        if let (Some(limited), Some(whole)) = (&limited.pattern, &whole.pattern) {
            assert_reports_the_patterns_that_reach_in(
                &format!("{what}, {rule_set}"),
                limited,
                whole,
                (first, last),
                against,
            );
        } else {
            assert_eq!(
                limited.pattern.is_some(),
                whole.pattern.is_some(),
                "{what}, {rule_set}: a pattern rule"
            );
        }
    }
}

/// Checks that `limited`, the pattern result of a range whose frames are
/// the positions `first` to `last`, reports every pattern failure of
/// `reference` that reaches into the range, cut at the range's edges, and
/// nothing else. Against the frames read the same holds for the warnings;
/// against the whole video a warning the reference does not give must be
/// cut at an edge.
fn assert_reports_the_patterns_that_reach_in(
    what: &str,
    limited: &PatternResult,
    reference: &PatternResult,
    (first, last): (u64, u64),
    against: Reference,
) {
    let reaching_in = |start: FrameTime, end: FrameTime| end.frame >= first && start.frame <= last;
    let failures: Vec<&PatternFailure> = reference
        .failures
        .iter()
        .filter(|failure| reaching_in(failure.start, failure.end))
        .collect();
    assert_eq!(
        failures.len(),
        limited.failures.len(),
        "{what}: the pattern failures reaching into the range\n{failures:#?}\n{:#?}",
        limited.failures
    );
    for whole in failures {
        let cut = limited
            .failures
            .iter()
            .find(|cut| cut.start.frame == whole.start.frame.max(first) && cut.kind == whole.kind)
            .unwrap_or_else(|| panic!("{what}: no pattern failure in the range for {whole:#?}"));
        assert_eq!(cut.end.frame, whole.end.frame.min(last), "{what}");
        assert_eq!(cut.onset.frame, whole.onset.frame.max(first), "{what}");
        assert!(cut.area_pixels <= whole.area_pixels, "{what}");
        if whole.onset.frame >= first && whole.end.frame <= last {
            assert_eq!(cut, whole, "{what}: a pattern failure inside the range");
        }
    }
    if against == Reference::FramesRead {
        let warnings: Vec<&PatternWarning> = reference
            .warnings
            .iter()
            .filter(|warning| reaching_in(warning.start, warning.end))
            .collect();
        assert_eq!(
            warnings.len(),
            limited.warnings.len(),
            "{what}: the pattern warnings reaching into the range\n{warnings:#?}\n{:#?}",
            limited.warnings
        );
        for whole in warnings {
            let cut = limited
                .warnings
                .iter()
                .find(|cut| {
                    cut.start.frame == whole.start.frame.max(first) && cut.kind == whole.kind
                })
                .unwrap_or_else(|| {
                    panic!("{what}: no pattern warning in the range for {whole:#?}")
                });
            assert_eq!(cut.end.frame, whole.end.frame.min(last), "{what}");
            assert!(cut.area_pixels <= whole.area_pixels, "{what}");
            if whole.start.frame >= first && whole.end.frame <= last {
                assert_eq!(cut, whole, "{what}: a pattern warning inside the range");
            }
        }
    }
    let cut_at_an_edge: Vec<&PatternWarning> = limited
        .warnings
        .iter()
        .filter(|warning| !reference.warnings.contains(warning))
        .collect();
    assert!(
        cut_at_an_edge
            .iter()
            .all(|warning| warning.end.frame == last || warning.start.frame == first),
        "{what}: a pattern warning the reference does not give\n{cut_at_an_edge:#?}"
    );
}

/// Whether every time a failure names lies at or after the frame `first`. A
/// relaxed tier's duration names the start of the flashing, which a range
/// reports as its own first frame when the flashing began before it.
fn starts_inside(failure: &Failure, first: u64) -> bool {
    match failure.limit {
        Limit::RelaxedDuration { since, .. } => since.frame >= first,
        _ => true,
    }
}

/// Starts of ranges, in milliseconds, around the edges of the bursts.
const BURST_EDGES: [u64; 16] = [
    0, 500, 2_000, 2_900, 3_000, 3_050, 4_000, 4_950, 5_000, 5_100, 6_500, 8_000, 9_900, 10_100,
    10_500, 11_500,
];

/// Lengths of ranges, in milliseconds, or `None` for a range to the end.
const LENGTHS: [Option<u64>; 5] = [Some(100), Some(500), Some(1_000), Some(3_000), None];

/// Every range from `starts` with every length of `LENGTHS`, on its own
/// and together, under every rule set.
fn check_every_range(
    name: &str,
    definition: impl Fn((u32, u32)) -> VideoDefinition,
    starts: &[u64],
) {
    for frame_rate in FRAME_RATES {
        let frames = frames(&definition(frame_rate));
        let together = analyse_whole(&frames, &RULE_SETS);
        let alone: Vec<Analysis> = RULE_SETS
            .iter()
            .map(|rule_set| analyse_whole(&frames, &[*rule_set]))
            .collect();
        for &from in starts {
            for length in LENGTHS {
                let range = range(from, length.map(|length| from + length));
                let what = format!("{name} at {frame_rate:?}, {from} ms for {length:?} ms");
                check(&what, &frames, &together, &RULE_SETS, range);
                for (rule_set, whole) in RULE_SETS.iter().zip(&alone) {
                    check(&what, &frames, whole, &[*rule_set], range);
                }
            }
        }
    }
}

#[test]
fn a_range_of_bursts_gets_what_its_frames_get_as_a_video_of_their_own() {
    check_every_range("bursts", bursts, &BURST_EDGES);
}

#[test]
fn a_range_of_long_flashing_gets_what_its_frames_get_as_a_video_of_their_own() {
    check_every_range(
        "long gentle flashing",
        long_gentle_flashing,
        &[
            0, 500, 1_000, 2_000, 3_000, 3_200, 5_000, 8_000, 11_000, 11_900, 12_500,
        ],
    );
}

#[test]
fn a_range_of_a_moving_flash_gets_what_its_frames_get_as_a_video_of_their_own() {
    // A patch over 26% of the frame flashes from 2 s to 4 s and moves its
    // width in 0.38 s in 30 steps a second, from left to right once a second.
    let moving_patch = |frame_rate: (u32, u32)| {
        let frames = 6 * frame_rate.0.div_ceil(frame_rate.1);
        crate::moving_flashes::video((1000, 4), frame_rate, frames, |frame, column, _| {
            let time = microseconds_of(
                usize::try_from(frame).expect("a small frame number"),
                frame_rate,
            );
            let left = time % 1_000_000 / 33_350 * 23;
            let inside = (left..left + 260).contains(&u64::from(column));
            let flashing = (2_000_000..4_000_000).contains(&time);
            if inside && flashing && (time / 66_700).is_multiple_of(2) {
                WHITE
            } else {
                BLACK
            }
        })
    };
    let whole = analyse_whole(&frames(&moving_patch((30, 1))), &RULE_SETS);
    assert!(
        // A frame of four rows can't fill a quarter of a window of WCAG and
        // of the Trace proposal.
        whole
            .results
            .iter()
            .filter(|result| result.rule_set.luminance_flash.area.region == Region::WholeFrame)
            .all(|result| {
                result
                    .failures
                    .iter()
                    .any(|failure| failure.limit == Limit::MovingFlashes)
            }),
        "{:#?}",
        whole.results
    );
    check_every_range(
        "a moving flash",
        moving_patch,
        &[0, 1_900, 2_000, 2_500, 2_900, 3_500, 3_990, 4_100, 4_900],
    );
}

#[test]
fn the_whole_video_fails_where_the_ranges_look() {
    // The ranges above would prove little if the videos did not fail where
    // they look: the bursts fail every rule set from 3 s and the long
    // flashing breaks the tier's duration under the NHK/JBA guideline.
    let bursts = analyse_whole(&frames(&bursts((30, 1))), &RULE_SETS);
    for result in &bursts.results {
        assert!(
            result
                .failures
                .iter()
                .any(|failure| failure.start.frame / 30 == 3),
            "{}",
            result.rule_set.standard
        );
    }
    let long = analyse_whole(&frames(&long_gentle_flashing((30, 1))), &[NHK_JBA_2020]);
    assert!(
        long.results[0]
            .failures
            .iter()
            .any(|failure| matches!(failure.limit, Limit::RelaxedDuration { .. })),
        "{:#?}",
        long.results[0].failures
    );
}

/// On content in BT.709 primaries the count timelines of a rule set with two
/// readings of luminance transitions come in the order the readings give
/// them: the kinds of the reading between turning points, then those the
/// reading within 66 ms alone has (ADR 0325). The second red test of
/// ADR 0334 does not run on such content and changes no order.
///
/// 8-bit sRGB at 25 frames per second: the greys 0, 65, 90, 91 and 92 from
/// frames 0, 5, 10, 25 and 40, then (255, 0, 0) from frame 45, and the
/// result reports from frame 45, at 1.8 s. Between turning points the
/// luminance rises in one run from frame 10, more than a second before
/// frame 45, so that reading has a red count alone in the range. Within
/// 66 ms the change at frame 45 is the first that reaches the critical
/// difference, from 21.40 to 42.52 cd/m2, so that reading adds a luminance
/// count.
#[test]
fn the_count_kinds_of_two_luminance_readings_come_in_the_order_the_readings_give_them() {
    let mut colours = Vec::new();
    for (until, colour) in [
        (5, grey(0)),
        (10, grey(65)),
        (25, grey(90)),
        (40, grey(91)),
        (45, grey(92)),
        (50, RED),
    ] {
        colours.resize(until, colour);
    }
    let frames = frames(&Video::full_frame((25, 1), colours).definition());
    let (analysis, _) = analyse_range(
        &frames,
        &[ITU_R_BT1702_3],
        range(1_800, None),
        Margins::for_rule_sets(&[ITU_R_BT1702_3]),
    );
    let analysis = analysis.expect("frames in the range");
    let mut kinds = Vec::new();
    for stretch in &analysis.results[0].transition_counts {
        if !kinds.contains(&stretch.kind) {
            kinds.push(stretch.kind);
        }
    }
    assert_eq!(kinds, [CountKind::Red, CountKind::Luminance]);
}

#[test]
fn a_range_skips_the_frames_before_its_margin_and_ends_after_it() {
    // At 30 frames per second, 8 s to 9 s under ITU-R BT.1702-3 with
    // transitions within 66 ms reads from the frame on screen 7.066 s
    // before 8 s, frame 28 at 0.933 s, to the frame at 9 s, frame 270, and
    // stops at the frame after it.
    let frames = frames(&bursts((30, 1)));
    let finite = within_the_lookback_alone(ITU_R_BT1702_3);
    let (analysis, offers) = analyse_range(
        &frames,
        &[finite],
        range(8_000, Some(9_000)),
        Margins::for_rule_sets(&[finite]),
    );
    assert!(analysis.is_ok());
    assert_eq!(offers.skipped, 28);
    assert_eq!(offers.analysed, 243);
    assert!(offers.ended);
    // A turning point can lie any time before the range, so ITU-R BT.1702-3
    // itself reads from the first frame.
    let (analysis, offers) = analyse_range(
        &frames,
        &[ITU_R_BT1702_3],
        range(8_000, Some(9_000)),
        Margins::for_rule_sets(&[ITU_R_BT1702_3]),
    );
    assert!(analysis.is_ok());
    assert_eq!(offers.skipped, 0);
    assert_eq!(offers.analysed, 271);
    assert!(offers.ended);
}

#[test]
fn a_failure_keeps_its_position_in_the_video() {
    // The first frame of the range at 4 s is frame 120 of the video, though
    // the analysis read from the start of the video.
    let frames = frames(&bursts((30, 1)));
    let (analysis, _) = analyse_range(
        &frames,
        &[ITU_R_BT1702_3],
        range(4_000, Some(4_500)),
        Margins::for_rule_sets(&[ITU_R_BT1702_3]),
    );
    let failure = analysis.expect("frames in the range").results[0].failures[0];
    assert_eq!(failure.start.frame, 120);
    assert_eq!(failure.start.timestamp, frames[120].timestamp());
    assert_eq!(failure.end.frame, 135);
}

#[test]
fn the_margins_come_from_the_rule_sets() {
    let span = |numerator, denominator| {
        Seconds::new(numerator, NonZeroU64::new(denominator).expect("not 0"))
    };
    // The counting window of 1 s, one more for the direction a run began
    // against, and the lookback of 66 ms.
    assert_eq!(
        Margins::for_rule_sets(&[WCAG_2_3_1]),
        Margins {
            from_start: true,
            before: span(2_066, 1_000),
            after: span(0, 1),
        }
    );
    // And the 5 s span of the warning for extended flashing. These rule sets
    // count transitions between turning points too, so they read from the
    // start as well.
    for rule_set in [ITU_R_BT1702_3, OFCOM_ANNEX_1] {
        assert_eq!(
            Margins::for_rule_sets(&[rule_set]),
            Margins {
                from_start: true,
                before: span(7_066, 1_000),
                after: span(0, 1),
            },
            "{}",
            rule_set.standard
        );
    }
    // And the merge interval of 1/65 s.
    assert_eq!(
        Margins::for_rule_sets(&[ISO_9241_391]).before,
        span(7_066 * 65 + 1_000, 65_000)
    );
    // And the merge interval of 15 ms and the synchrony interval of 20 ms,
    // which is also the margin after the range.
    assert_eq!(
        Margins::for_rule_sets(&[TRACE_2024]),
        Margins {
            from_start: false,
            before: span(2_101, 1_000),
            after: span(20, 1_000),
        }
    );
    // And the 2 s the relaxed tier allows and one more counting window.
    assert_eq!(
        Margins::for_rule_sets(&[NHK_JBA_2020]).before,
        span(5_066, 1_000)
    );
    // A pattern rule needs its time on screen and the 1 s retained-turn lifetime,
    // 1.5 s in the presets, less than the flash rule of the same rule set needs.
    // A longer time on screen widens the margin. WCAG 2.3.1 takes the
    // pattern rule of ITU-R BT.1702-3 here, since it names no extended flashing.
    let mut slow_patterns = WCAG_2_3_1;
    let mut pattern = ITU_R_BT1702_3.pattern.expect("a pattern rule");
    pattern.time_on_screen = Interval::milliseconds(2_500);
    slow_patterns.pattern = Some(pattern);
    assert_eq!(
        Margins::for_rule_sets(&[slow_patterns]).before,
        span(3_500, 1_000)
    );
    // Several rule sets take the widest margin on each side.
    assert_eq!(
        Margins::for_rule_sets(&RULE_SETS),
        Margins {
            from_start: true,
            before: span(7_066 * 65 + 1_000, 65_000),
            after: span(20, 1_000),
        }
    );
}

#[test]
fn a_range_that_ends_where_it_starts_or_before_is_refused() {
    assert_eq!(
        TimeRange::new(milliseconds(1_000), Some(milliseconds(1_000))),
        Err(TimeRangeError::Empty)
    );
    assert_eq!(
        TimeRange::new(milliseconds(1_000), Some(milliseconds(999))),
        Err(TimeRangeError::Reversed)
    );
}

#[test]
fn a_range_after_the_last_frame_has_no_verdict() {
    let frames = frames(&bursts((30, 1)));
    let (analysis, _) = analyse_range(
        &frames,
        &[ITU_R_BT1702_3],
        range(12_000, Some(13_000)),
        Margins::for_rule_sets(&[ITU_R_BT1702_3]),
    );
    assert_eq!(analysis, Err(AnalysisError::NoFrameInTheTimeRange));
}

/// A caller that states a range alone gets the margins the rule sets need, so
/// it can't lose a failure by not knowing that it needs any. With no margin,
/// a flash that began before the range is missed.
#[test]
fn a_range_without_margins_takes_those_the_rule_sets_need() {
    let frames = frames(&bursts((30, 1)));
    let rule_sets = [within_the_lookback_alone(ITU_R_BT1702_3)];
    let analysed = |margins| {
        let options = AnalyzerOptions {
            time_range: Some(range(4_000, Some(4_500))),
            margins,
            ..AnalyzerOptions::default()
        };
        let mut analyzer = Analyzer::with_options(
            &rule_sets,
            ViewingCondition::Default,
            *frames[0].format(),
            options,
        )
        .expect("content the rule set can measure");
        for (index, frame) in frames.iter().enumerate() {
            let next = frames.get(index + 1).map(Frame::timestamp);
            analyzer.offer(frame, next).expect("frames in order");
        }
        analyzer.finish().expect("frames in the range").results[0].clone()
    };
    let none = Margins {
        from_start: false,
        before: Seconds::ZERO,
        after: Seconds::ZERO,
    };

    let unstated = analysed(None);

    assert_eq!(unstated, analysed(Some(Margins::for_rule_sets(&rule_sets))));
    assert_eq!(unstated.verdict, Verdict::Fail);
    assert_eq!(analysed(Some(none)).verdict, Verdict::Pass);
}

/// Two blocks of 300 pixels in one window of the Trace proposal on a 192 by
/// 108 frame at 60 frames per second. The first changes at the even frames
/// from 2 on and the second one frame later, in the same direction: each
/// block alone is too small for the synchrony gate, and the two together are
/// large enough. So the gate admits a change of the first block only once
/// the frame after it has arrived.
fn blocks_in_step() -> VideoDefinition {
    let changes = |first: usize| -> Vec<usize> { (0..20).map(|step| first + 2 * step).collect() };
    let first = mask(192, 108, |column, row| column < 30 && row < 10);
    let second = mask(192, 108, |column, row| {
        column < 30 && (10..20).contains(&row)
    });
    layered(
        (60, 1),
        vec![
            (first, toggling(BLACK, WHITE, &changes(2), 60)),
            (second, toggling(BLACK, WHITE, &changes(3), 60)),
        ],
    )
}

#[test]
fn the_synchrony_gate_reads_past_the_end_of_a_range() {
    let frames = frames(&blocks_in_step());
    let whole = analyse_whole(&frames, &[TRACE_2024]);
    // The seventh change of the first block, at frame 14, is the first that
    // fails, and only because the second block changes at frame 15.
    assert_eq!(whole.results[0].failures[0].start.frame, 14);
    let together = analyse_whole(&frames, &RULE_SETS);
    for to in 10..20 {
        let range = TimeRange::new(
            Seconds::ZERO,
            Some(Seconds::new(to, NonZeroU64::new(60).expect("not 0"))),
        )
        .expect("a range that ends after it starts");
        let what = format!("blocks in step to frame {to}");
        check(&what, &frames, &whole, &[TRACE_2024], range);
        check(&what, &frames, &together, &RULE_SETS, range);
    }
}

/// 6 s of 160 by 90 frames, black but for upright black and white stripes
/// 10 pixels wide over the left 88 columns, 55% of the frame: from 2.0 to
/// 3.5 s, which fails ITU-R BT.1702-3 and ISO 9241-391 once the stripes
/// have been on screen for 0.5 s, and from 4.5 to 4.8 s, too short to count.
/// From 5.0 to 5.9 s a checkerboard of squares of 5 pixels covers the left
/// 60 columns, 37.5% of the frame: an uncounted pattern, which draws a
/// warning once it has lasted 0.5 s.
fn stripes((numerator, denominator): (u32, u32)) -> Vec<Frame> {
    let (width, height) = (160, 90);
    let format = FrameFormat {
        width,
        height,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: colour_of(ColourEncoding::Srgb),
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(denominator, numerator).expect("a frame rate above zero");
    let count = (6 * u64::from(numerator)).div_ceil(u64::from(denominator));
    (0..usize::try_from(count).expect("a frame count fits in usize"))
        .map(|index| {
            let time = microseconds_of(index, (numerator, denominator));
            let stripes = matches!(time, 2_000_000..3_500_000 | 4_500_000..4_800_000);
            let checkers = (5_000_000..5_900_000).contains(&time);
            let grey = |column: u32, row: u32| {
                let light = (stripes && column < 88 && column % 10 < 5)
                    || (checkers && column < 60 && (column / 5 + row / 5).is_multiple_of(2));
                if light { 255 } else { 0 }
            };
            let samples = (0..height)
                .flat_map(|row| (0..width).flat_map(move |column| [grey(column, row); 3]))
                .collect();
            let timestamp = Timestamp {
                pts: i64::try_from(index).expect("a frame index fits in i64"),
                time_base,
            };
            Frame::new(format, timestamp, Pixels::PackedRgb(samples)).expect("a drawn frame")
        })
        .collect()
}

/// Checks the ranges of the stripes at `frame_rate` under ITU-R BT.1702-3,
/// which warns about a short pattern, and ISO 9241-391, which states the
/// time on screen. Without their warning for extended flashing, whose 5 s
/// span would read most of this video, and with transitions within 66 ms,
/// which need no turning point from the start, both read about a second
/// before a range, so the ranges from 1.5 s on skip frames. The NHK/JBA guideline
/// reads 4 s before, and Ofcom's pattern rule reads the stripes as ITU-R
/// does.
fn check_the_stripes(frame_rate: (u32, u32)) {
    let frames = stripes(frame_rate);
    for rule_set in [ITU_R_BT1702_3, ISO_9241_391]
        .map(without_extended_flashing)
        .map(within_the_lookback_alone)
    {
        let whole = analyse_whole(&frames, &[rule_set]);
        let pattern = whole.results[0].pattern.as_ref().expect("a pattern rule");
        // The stripes count from the frame that ends 0.5 s after they appear
        // at 2.0 s.
        let tenths = |failure: &PatternFailure| {
            let index = usize::try_from(failure.start.frame).expect("an index fits in usize");
            microseconds_of(index, frame_rate) / 100_000
        };
        assert!(
            pattern
                .failures
                .iter()
                .any(|failure| (24..=25).contains(&tenths(failure))),
            "{frame_rate:?}, {}: {pattern:#?}",
            rule_set.standard
        );
        // ITU-R warns about the stripes at 4.5 s, shown for less than 0.5 s
        // in a text that does not state the time, and both about the
        // checkerboard.
        let warns = |kind| pattern.warnings.iter().any(|warning| warning.kind == kind);
        assert_eq!(
            (
                warns(PatternWarningKind::ShortPattern),
                warns(PatternWarningKind::UncountedPattern)
            ),
            (rule_set.id == ITU_R_BT1702_3.id, true),
            "{frame_rate:?}, {}: {pattern:#?}",
            rule_set.standard
        );
        // From 3.2 s a range reads from after the stripes appeared, and from
        // 5.5 s it holds less than 0.5 s of the checkerboard, whose warning
        // all the frames read decide.
        for from in [
            1_500, 2_000, 2_400, 2_500, 3_000, 3_200, 3_500, 4_600, 5_000, 5_500,
        ] {
            for length in [Some(100), Some(500), Some(1_000), None] {
                let range = range(from, length.map(|length| from + length));
                let what = format!("stripes at {frame_rate:?}, {from} ms for {length:?} ms");
                check(&what, &frames, &whole, &[rule_set], range);
            }
        }
    }
}

/// `rule_set` without its warning for extended flashing.
fn without_extended_flashing(mut rule_set: RuleSet) -> RuleSet {
    rule_set.extended_flashing = None;
    rule_set
}

#[test]
fn a_range_of_a_pattern_gets_what_its_frames_get_as_a_video_of_their_own() {
    // One thread per frame rate: the pattern check reads every pixel.
    thread::scope(|scope| {
        for frame_rate in FRAME_RATES {
            scope.spawn(move || check_the_stripes(frame_rate));
        }
    });
}

/// 11 s in which the first change lies long before the last ones. The left
/// half of the frame rises from black to grey 108 at 1 s and holds it, and
/// the right half shows grey 108 from the start. At 9 s the whole frame
/// rises to grey 142, 24 cd/m2 more, and then changes between the two greys
/// every 100 ms up to 9.6 s: seven changes, the first of them a rise.
fn a_rise_long_before_the_flashing(frame_rate: (u32, u32)) -> VideoDefinition {
    a_rise_long_before_the_flashing_on((4, 4), |column, _| column < 2, frame_rate)
}

/// The video of [`a_rise_long_before_the_flashing`] on a frame of `size`,
/// width and height, where the pixels that `early` names by column and row
/// rise at 1 s and the others show grey 108 from the start.
fn a_rise_long_before_the_flashing_on(
    (width, height): (u32, u32),
    early: impl Fn(u32, u32) -> bool + Copy,
    frame_rate: (u32, u32),
) -> VideoDefinition {
    let (numerator, denominator) = frame_rate;
    let count = (11 * u64::from(numerator)).div_ceil(u64::from(denominator));
    let colours = |early: [u16; 3]| -> Vec<[u16; 3]> {
        (0..usize::try_from(count).expect("a frame count fits in usize"))
            .map(|index| match microseconds_of(index, frame_rate) {
                0..1_000_000 => early,
                1_000_000..9_000_000 => grey(108),
                time @ 9_000_000..9_700_000 if toggled(time, 9_000_000, 100_000) => grey(108),
                _ => grey(142),
            })
            .collect()
    };
    layered(
        frame_rate,
        vec![
            (mask(width, height, early), colours(BLACK)),
            (
                mask(width, height, |column, row| !early(column, row)),
                colours(grey(108)),
            ),
        ],
    )
}

#[test]
fn a_rise_long_after_the_last_rise_starts_a_run_in_the_whole_video_as_in_a_range() {
    // The rise of the left half at 9 s comes 8 s after its rise at 1 s,
    // which has long left the counting window. It starts a run, as the rise
    // of the right half does, which never changed before: both halves have
    // seven runs within a second from the change at 9.6 s on, frame 288,
    // and the whole frame fails.
    let frames = frames(&a_rise_long_before_the_flashing((30, 1)));
    let whole = analyse_whole(&frames, &[ITU_R_BT1702_3]);
    let failures = &whole.results[0].failures;
    assert_eq!(failures.len(), 1, "{failures:#?}");
    assert_eq!(
        (
            failures[0].start.frame,
            failures[0].transitions,
            failures[0].area_pixels
        ),
        (288, 7, 16)
    );
    // A range from 8.5 s reads from the first frame, since a turning point
    // can lie any time before it, and reports the same failure. With
    // transitions within 66 ms, it starts reading at 1.434 s, after the rise
    // at 1 s, and reports the same failure too. Only its flash area comes
    // from one reading, not from two.
    for rule_set in [ITU_R_BT1702_3, within_the_lookback_alone(ITU_R_BT1702_3)] {
        let mut failures = failures.clone();
        let [one, two] = &mut failures[0].at_start.readings;
        assert!(one.is_some() && one == two);
        if rule_set != ITU_R_BT1702_3 {
            *two = None;
        }
        let whole = analyse_whole(&frames, &[rule_set]);
        assert_eq!(whole.results[0].failures, failures);
        let Checked {
            limited, offers, ..
        } = check_against_the_frames_read(
            "a rise long after the last rise",
            &frames,
            &[rule_set],
            range(8_500, Some(10_000)),
            Margins::for_rule_sets(&[rule_set]),
        );
        let limited = limited.expect("frames in the range");
        assert_eq!(limited.results[0].failures, failures);
        let first_read = if rule_set == ITU_R_BT1702_3 { 0 } else { 43 };
        assert_eq!(offers.skipped, first_read);
    }
}

#[test]
fn a_rise_long_after_the_last_rise_starts_a_run_on_any_number_of_threads() {
    // 40 rows are two bands of 16 rows and one of 8, which the threads share
    // out. Every other row rose at 1 s, so each band holds pixels whose last
    // transition is 8 s old next to pixels without one. All 320 pixels have
    // seven runs from the change at 9.6 s on, frame 288.
    let frames = frames(&a_rise_long_before_the_flashing_on(
        (8, 40),
        |_, row| row % 2 == 0,
        (30, 1),
    ));
    let on = |threads: usize| {
        analyse_frames_on_threads(
            ViewingCondition::Default,
            frames.iter().cloned(),
            &RULE_SETS,
            NonZeroUsize::new(threads).expect("at least one thread"),
        )
    };
    let on_one_thread = on(1);
    let itu_r = on_one_thread
        .results
        .iter()
        .find(|result| result.rule_set.standard == ITU_R_BT1702_3.standard)
        .expect("a result of ITU-R BT.1702-3");
    assert_eq!(itu_r.failures.len(), 1, "{:#?}", itu_r.failures);
    assert_eq!(
        (itu_r.failures[0].start.frame, itu_r.failures[0].area_pixels),
        (288, 320)
    );
    for threads in [2, 3, 16] {
        assert!(
            on(threads) == on_one_thread,
            "{threads} threads give another analysis than one"
        );
    }
}

#[test]
fn a_range_gets_what_the_whole_video_gets_after_a_change_long_before_it() {
    // Every range reports the failures the whole video has on its frames,
    // each equal in every value when it lies inside the range, whether the
    // range read the rise at 1 s or began long after it.
    check_every_range(
        "a rise long before the flashing",
        a_rise_long_before_the_flashing,
        &[
            0, 500, 3_000, 6_900, 7_900, 8_000, 8_500, 8_950, 9_000, 9_300, 9_650, 10_500,
        ],
    );
}

/// The extended-flashing warnings of ITU-R BT.1702-3 on 17 of 64 pixels that change every 7
/// frames at 30 frames per second up to frame 322 of 14 s, in the range from `from`
/// milliseconds on: frames 28 to 330 are near the limit.
fn extended_flashing_from(from: u64) -> Vec<Warning> {
    let changes: Vec<usize> = (7..=322).step_by(7).collect();
    let video = small_toggling(17, &changes, 14 * 30);
    let (analysis, _) = analyse_range(
        &frames(&video.definition()),
        &[ITU_R_BT1702_3],
        range(from, None),
        Margins::for_rule_sets(&[ITU_R_BT1702_3]),
    );
    analysis.expect("frames in the range").results[0]
        .warnings
        .iter()
        .filter(|warning| warning.kind == WarningKind::ExtendedFlashing)
        .copied()
        .collect()
}

#[test]
fn a_range_warns_of_extended_flashing_that_began_before_it() {
    // The margin reads the 5 s before 9 s, so the span that ends at the first frame of the
    // range, frame 270, is near the limit throughout.
    let warnings = extended_flashing_from(9_000);
    let [warning] = warnings.as_slice() else {
        panic!("one warning: {warnings:?}");
    };
    assert_eq!((warning.start.frame, warning.end.frame), (270, 330));
}

#[test]
fn a_range_after_extended_flashing_draws_no_warning() {
    assert_eq!(extended_flashing_from(12_000), []);
}

#[test]
fn a_range_adds_up_the_balanced_transitions_of_its_own_frames() {
    // Lights in two groups of squares of 4 pixels that are lit in turn, on
    // frames of 240 by 135: half of the frame, 16,200 pixels, changes every
    // two frames, and all of these transitions are balanced. The whole video
    // fails from the seventh change at frame 14 to its last frame, with 23
    // changes. The range from 1 s to 1.5 s holds the frames 30 to 45, with
    // the 8 changes at the frames 30 to 44.
    let frames: Vec<Frame> = frames_sized(240, 135, 60, |frame, index| {
        in_lit_group(index % 240, index / 240, 4, 2, (frame / 2) % 2)
    })
    .collect();
    let numbers = |analysis: &Analysis| {
        let [failure] = analysis.results[0].failures[..] else {
            panic!("one failure expected, found {:?}", analysis.results[0]);
        };
        let balanced = failure
            .balanced_transitions
            .expect("a failure with transitions");
        (
            (failure.start.frame, failure.end.frame),
            (balanced.transitions, balanced.balanced),
        )
    };
    assert_eq!(
        numbers(&analyse_whole(&frames, &[ITU_R_BT1702_3])),
        ((14, 59), (372_600, 372_600))
    );
    let (limited, _) = analyse_range(
        &frames,
        &[ITU_R_BT1702_3],
        range(1_000, Some(1_500)),
        Margins::for_rule_sets(&[ITU_R_BT1702_3]),
    );
    assert_eq!(
        numbers(&limited.expect("frames in the range")),
        ((30, 45), (129_600, 129_600))
    );
}

/// The scene-change failures of `analysis` under its only rule set, as their first and last
/// frames and the most pixels of one of their scene changes.
fn scene_change_failures(analysis: &Analysis) -> Vec<(u64, u64, u64)> {
    analysis.results[0]
        .failures
        .iter()
        .filter(|failure| matches!(failure.limit, Limit::SceneChanges))
        .map(|failure| (failure.start.frame, failure.end.frame, failure.area_pixels))
        .collect()
}

#[test]
fn a_range_that_starts_inside_a_scene_change_failure_reports_its_scene_changes() {
    // The whole frame changes between black and white at frames 30, 32, 34 and 36: four scene
    // changes in a second, which fails rule 2 of the NHK/JBA guideline until the first of them
    // leaves the counting window. The range starts at frame 45, inside that failure, and its own
    // frames hold no scene change. The failure's area is still that of its scene changes before
    // the range, all 16 pixels.
    let video = Video::full_frame((30, 1), toggling(BLACK, WHITE, &[30, 32, 34, 36], 120));
    let frames = frames(&video.definition());
    let whole = analyse_whole(&frames, &[NHK_JBA_2020]);
    assert_eq!(scene_change_failures(&whole), [(36, 59, 16)]);
    let (limited, _) = analyse_range(
        &frames,
        &[NHK_JBA_2020],
        range(1_500, None),
        Margins::for_rule_sets(&[NHK_JBA_2020]),
    );
    let limited = limited.expect("frames in the range");
    assert_eq!(scene_change_failures(&limited), [(45, 59, 16)]);
}

#[test]
fn wcag_reads_from_the_start_to_preserve_turning_points_before_a_range() {
    let frames = frames(&bursts((30, 1)));
    let (analysis, offers) = analyse_range(
        &frames,
        &[WCAG_2_3_1],
        range(8_000, Some(9_000)),
        Margins::for_rule_sets(&[WCAG_2_3_1]),
    );
    assert!(analysis.is_ok());
    assert_eq!(offers.skipped, 0);
    assert_eq!(offers.analysed, 271);
    assert!(offers.ended);
}

#[test]
fn wcag_range_counts_a_rise_from_a_turning_point_ten_seconds_earlier() {
    // 79 is 15.64 cd/m2, below the critical difference from black. At frame
    // 330, 96 reaches 23.39 cd/m2. Its rise starts before any finite margin
    // for the counting window, but precedes six more transitions in the range.
    let mut levels = vec![grey(0)];
    levels.extend(vec![grey(79); 329]);
    levels.extend([96, 0, 96, 0, 96, 0, 96].map(grey));
    levels.extend(vec![grey(96); 30]);
    let frames = frames(&Video::full_frame((30, 1), levels).definition());
    let (analysis, _) = analyse_range(
        &frames,
        &[WCAG_2_3_1],
        range(11_000, Some(11_300)),
        Margins::for_rule_sets(&[WCAG_2_3_1]),
    );
    let result = analysis.expect("frames in range");
    assert_eq!(
        result.results[0].verdict,
        seizurecheck_core::analysis::Verdict::Fail
    );
}

#[test]
fn pattern_context_includes_observed_turn_retention() {
    let mut rule = within_the_lookback_alone(ITU_R_BT1702_3);
    rule.extended_flashing = None;
    rule.pattern.as_mut().unwrap().time_on_screen = Interval::milliseconds(2_500);
    assert_eq!(
        Margins::for_rule_sets(&[rule]),
        Margins {
            from_start: false,
            before: Seconds::new(7, NonZeroU64::new(2).unwrap()),
            after: Seconds::ZERO,
        }
    );
}

/// A one-pixel move at 1.8 s and its reversal at 2.3 s, followed by unchanged stripes.
/// The range begins after the old half-second motion window has expired.
fn retained_turn_frames(times: &[i64]) -> Vec<Frame> {
    let format = FrameFormat {
        width: 640,
        height: 360,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: colour_of(ColourEncoding::Srgb),
        field_order: FieldOrder::Progressive,
    };
    let pixels = |shift: u32| {
        Pixels::PackedRgb(
            (0..format.height)
                .flat_map(|_| {
                    (0..format.width).flat_map(move |x| {
                        let value = if !(32..228).contains(&x) {
                            128
                        } else if (x + shift) % 20 < 10 {
                            255
                        } else {
                            0
                        };
                        [value; 3]
                    })
                })
                .collect(),
        )
    };
    let still = pixels(0);
    let moved = pixels(1);
    times
        .iter()
        .map(|&pts| {
            Frame::new(
                format,
                Timestamp {
                    pts,
                    time_base: TimeBase::new(1, 1_000).expect("milliseconds"),
                },
                if (1_800..2_300).contains(&pts) {
                    &moved
                } else {
                    &still
                }
                .clone(),
            )
            .expect("a drawn frame")
        })
        .collect()
}

fn check_retained_turn_range(times: &[i64]) {
    use seizurecheck_core::analysis::Verdict;
    use seizurecheck_core::pattern::PatternKind;

    let frames = retained_turn_frames(times);
    let requested = range(3_000, Some(3_150));
    let first = times
        .iter()
        .position(|&time| time == 3_000)
        .expect("range start");
    let last = times
        .iter()
        .position(|&time| time == 3_150)
        .expect("range end");
    let finite = within_the_lookback_alone(without_extended_flashing(ITU_R_BT1702_3));
    let mut from_start = WCAG_2_3_1;
    from_start.pattern = finite.pattern;
    for rule in [finite, from_start] {
        let margins = Margins::for_rule_sets(&[rule]);
        assert_eq!(margins.from_start, rule.id == WCAG_2_3_1.id);
        let whole = analyse_whole(&frames, &[rule]);
        let whole_pattern = whole.results[0].pattern.as_ref().expect("a pattern rule");
        assert_eq!(whole.results[0].verdict, Verdict::Fail);
        assert!(
            whole_pattern.failures.iter().any(|failure| {
                failure.kind == PatternKind::Changing
                    && failure.start.frame <= u64::try_from(first).unwrap()
                    && failure.end.frame >= u64::try_from(last).unwrap()
            }),
            "retained turn must fail throughout the requested range: {whole_pattern:?}"
        );
        let Checked {
            limited,
            offers,
            read_alone,
        } = check_against_the_frames_read("retained turn", &frames, &[rule], requested, margins);
        if margins.from_start {
            assert_eq!(offers.skipped, 0);
        } else {
            assert!(offers.skipped > 0);
            // Both actual opposing observations and their unchanged support are read.
            assert!(times[offers.skipped] < 1_800);
        }
        let limited = limited.expect("frames in range");
        let span = (u64::try_from(first).unwrap(), u64::try_from(last).unwrap());
        assert_reports_what_reaches_in(
            "retained turn, frames read",
            &limited,
            &read_alone,
            span,
            Reference::FramesRead,
        );
        // This witness includes both opposing moves. It does not promise equivalence
        // when a pattern's earlier opposing observation lies before a finite read span.
        assert_reports_what_reaches_in(
            "retained turn, whole video",
            &limited,
            &whole,
            span,
            Reference::WholeVideo,
        );
        let pattern = limited.results[0].pattern.as_ref().expect("a pattern rule");
        assert_eq!(limited.results[0].verdict, Verdict::Fail);
        let failure = pattern
            .failures
            .iter()
            .find(|failure| failure.kind == PatternKind::Changing)
            .expect("a retained changing-pattern failure");
        assert_eq!(
            failure.start,
            FrameTime {
                frame: span.0,
                timestamp: frames[first].timestamp()
            }
        );
        assert_eq!(
            failure.end,
            FrameTime {
                frame: span.1,
                timestamp: frames[last].timestamp()
            }
        );
    }
}

#[test]
fn retained_pattern_turn_range_matches_fixed_pts_endpoints() {
    let times: Vec<_> = (0..=90).map(|frame| frame * 50).collect();
    check_retained_turn_range(&times);
}

#[test]
fn retained_pattern_turn_range_matches_variable_pts_endpoints() {
    let times = seizurecheck_testgen::variable_frame_times(&[1_800, 2_300, 3_000, 3_150], 4_500);
    check_retained_turn_range(&times);
}

#[test]
fn retained_turn_range_expires_from_observation_across_a_pts_gap() {
    use seizurecheck_core::analysis::Verdict;
    use seizurecheck_core::pattern::PatternKind;

    // Both opposing observations, 1800 and 2300 ms, are inside finite context.
    // Holding the returned picture until 3150 must not move its observation date.
    let mut times: Vec<i64> = (0..=46).map(|frame| frame * 50).collect();
    times.extend([3150, 3200, 3299, 3300, 3500, 4000, 4500]);
    let frames = retained_turn_frames(&times);
    let rule = within_the_lookback_alone(without_extended_flashing(ITU_R_BT1702_3));
    let margins = Margins::for_rule_sets(&[rule]);
    assert!(!margins.from_start);
    let requested = range(3150, Some(3500));
    let whole = analyse_whole(&frames, &[rule]);
    let Checked {
        limited,
        offers,
        read_alone,
    } = check_against_the_frames_read(
        "observed expiry after gap",
        &frames,
        &[rule],
        requested,
        margins,
    );
    assert!(offers.skipped > 0);
    assert!(times[offers.skipped] < 1800);
    let limited = limited.expect("frames in range");
    for (reference, kind) in [
        (&whole, Reference::WholeVideo),
        (&read_alone, Reference::FramesRead),
    ] {
        assert_reports_what_reaches_in(
            "observed expiry after gap",
            &limited,
            reference,
            (47, 51),
            kind,
        );
    }
    assert_eq!(limited.results[0].verdict, Verdict::Fail);
    let changing: Vec<_> = limited.results[0]
        .pattern
        .as_ref()
        .unwrap()
        .failures
        .iter()
        .filter(|failure| failure.kind == PatternKind::Changing)
        .collect();
    assert_eq!(changing.len(), 1, "{changing:?}");
    // Age is strictly less than one second: 3299 is included, 3300 is excluded.
    assert_eq!(
        changing[0].start,
        FrameTime {
            frame: 47,
            timestamp: frames[47].timestamp()
        }
    );
    assert_eq!(
        changing[0].end,
        FrameTime {
            frame: 49,
            timestamp: frames[49].timestamp()
        }
    );
    assert_eq!(frames[47].timestamp().pts, 3150);
    assert_eq!(frames[49].timestamp().pts, 3299);
}

#[test]
fn a_red_failure_cut_by_the_range_does_not_borrow_a_later_change() {
    let colours = toggling(GREY, RED, &[1, 2, 3, 4, 5, 6, 7, 8, 9], 36);
    let frames = frames(&Video::full_frame((25, 1), colours).definition());
    let rules = [ITU_R_BT1702_3];
    let (limited, _) = analyse_range(
        &frames,
        &rules,
        range(320, None),
        Margins::for_rule_sets(&rules),
    );
    let result = limited.expect("the failure extends into the range");
    assert_eq!(
        result.results[0].failures[0].red_transition,
        Some(seizurecheck_core::analysis::RedTransition::RangeStart)
    );
}
