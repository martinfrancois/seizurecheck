//! The options `--from` and `--to`, which limit a check to a time range of the file.
//!
//! A time is counted from the first frame, as the reports count it, and is kept exact: a time
//! with a fraction of a second is a fraction, never a float, so `--to 1.1` holds the frame shown
//! at 1.1 s. The analysis reads margins around the range that the rule sets set, and the run
//! stops decoding once it has read the margin after. A range that starts after the file ends
//! gives no verdict; a range that ends after it checks to the end. Why the options are spelt and
//! checked this way:
//! `docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md`.

use std::num::NonZeroU64;

use seizurecheck_core::rule_set::RuleSet;
use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};
use seizurecheck_decode::{Notes, VideoInfo};
use seizurecheck_report as report;

use crate::mapping::Clock;
use crate::no_verdict::NoVerdict;
use crate::timecode::{self, Counting};

pub use crate::timecode::Label;

/// The most digits a fraction of a second may have. Nanoseconds are finer than any frame
/// interval, and 10^9 keeps every time of a few days within 64 bits.
const FRACTION_DIGITS: u32 = 9;

/// Seconds in a minute, and minutes in an hour.
const SIXTY: u64 = 60;

/// A place in the file as `--from` and `--to` take it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    /// A time from the first frame.
    Time(Seconds),
    /// A timecode, read against the timecode the file states for its first frame.
    Timecode(Label),
    /// A frame, counted from 0 at the first frame.
    Frame(u64),
}

/// A place in the file: a time from the first frame, as seconds such as `90` or `90.5`, minutes
/// and seconds such as `1:30.5`, or hours, minutes and seconds such as `1:01:30`; a timecode such
/// as `10:00:03:19`, or `00:01:00;02` in drop frame; or a frame number with `f` after it, such as
/// `94f`. The value parser of `--from` and `--to`. Why timecodes and frames:
/// `docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md`.
///
/// # Errors
///
/// Why `text` is not one, in words for the user, with an example of the right form.
pub fn position(text: &str) -> Result<Position, String> {
    // A time comes before a timecode, so that `00:00:01.25` stays 1.25 s: drop frame takes `;`
    // in a timecode given here.
    let frame = text.strip_suffix('f').and_then(digits).map(Position::Frame);
    frame
        .or_else(|| parse(text).map(Position::Time))
        .or_else(|| timecode::parse(text).map(Position::Timecode))
        .ok_or_else(|| {
            format!(
                "{text} is not a time: give seconds, such as 90 or 90.5, minutes and seconds, \
                 such as 1:30.5, hours, minutes and seconds, such as 1:01:30, a timecode, such \
                 as 10:00:03:19, or a frame number, such as 94f"
            )
        })
}

/// The `--from` and `--to` of a range with a timecode or a frame number, which only the file can
/// turn into times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Positions {
    from: Option<Position>,
    to: Option<Position>,
}

impl Positions {
    /// The range in time from the first frame of a file that `info` describes. A frame number or
    /// a timecode names the times the report gives that frame number: from a quarter of a frame
    /// duration before the frame's slot on the grid of the rate the file states, where a stored
    /// time may be rounded down, to just before three quarters after it, which holds its second
    /// field. A timecode is the frame that many frames after the timecode of the first frame.
    ///
    /// # Errors
    ///
    /// Why the positions name no time of the file: it states no frame rate, or no timecode for a
    /// timecode, or one that does not count in its rate, or a timecode lies before the first
    /// frame's, or `--to` before `--from`.
    pub(crate) fn resolve(self, info: &VideoInfo) -> Result<TimeRange, String> {
        let from = self
            .from
            .map(|position| Self::time(position, info, Edge::First))
            .transpose()?;
        let to = self
            .to
            .map(|position| Self::time(position, info, Edge::Last))
            .transpose()?;
        let range = TimeRange::new(from.unwrap_or(Seconds::ZERO), to)
            .map_err(|error| format!("--from and --to: {error}"))?;
        // Three quarters after the slot of `--to` the times of the next frame begin.
        Ok(if counts_frames(self.to) {
            range.without_its_end()
        } else {
            range
        })
    }

    /// Whether `--from` names a frame, by its number or its timecode, rather than a time.
    pub(crate) fn starts_at_a_frame(self) -> bool {
        counts_frames(self.from)
    }

    /// Why the run gives no verdict when the frames do not keep the rate `info` states, which
    /// the positions were counted in, as `notes` found them.
    pub(crate) fn rate_not_kept(info: &VideoInfo, notes: &Notes) -> Option<String> {
        (notes.frame_rate_held != info.frame_rate).then(|| {
            "--from and --to count frames at the frame rate the file states, but its frames do \
             not keep that rate: give the range in seconds"
                .to_owned()
        })
    }

    fn time(position: Position, info: &VideoInfo, edge: Edge) -> Result<Seconds, String> {
        let rate = info
            .frame_rate
            .ok_or("--from and --to count frames, but the file states no frame rate")?;
        let (numerator, denominator) = (u64::from(rate.numerator), u64::from(rate.denominator));
        let frame = match position {
            Position::Time(seconds) => return Ok(seconds),
            Position::Frame(frame) => frame,
            Position::Timecode(label) => {
                frames_after_the_start(label, info, numerator, denominator)?
            }
        };
        edge_of(frame, numerator, denominator, edge)
    }
}

/// The `edge` of the times the report gives frame `frame` of a grid of `numerator / denominator`
/// frames a second. The frame has its slot `frame / rate` seconds after the first, and the
/// report names it from a quarter of a frame before that to three quarters after.
fn edge_of(frame: u64, numerator: u64, denominator: u64, edge: Edge) -> Result<Seconds, String> {
    let quarters = match edge {
        Edge::First => frame.checked_mul(4).map(|slot| slot.saturating_sub(1)),
        Edge::Last => frame.checked_mul(4).and_then(|slot| slot.checked_add(3)),
    };
    Ok(Seconds::new(
        quarters
            .and_then(|quarters| quarters.checked_mul(denominator))
            .ok_or("--from and --to: a frame number too large")?,
        numerator
            .checked_mul(4)
            .and_then(NonZeroU64::new)
            .ok_or("--from and --to: the file states no frame rate")?,
    ))
}

fn counts_frames(position: Option<Position>) -> bool {
    matches!(position, Some(Position::Frame(_) | Position::Timecode(_)))
}

/// Which end of the times of a frame a bound of the range takes.
#[derive(Debug, Clone, Copy)]
enum Edge {
    /// The first time the report gives the frame's number, for `--from`.
    First,
    /// Where the times of the next frame begin, for `--to`.
    Last,
}

/// The frames from the timecode the file of `info` states for its first frame to `label`.
fn frames_after_the_start(
    label: Label,
    info: &VideoInfo,
    numerator: u64,
    denominator: u64,
) -> Result<u64, String> {
    let start = info.start_timecode.as_ref().ok_or(
        "--from and --to: a timecode needs a file that states the timecode of its first frame, \
         and this one states none",
    )?;
    let first = timecode::parse(&start.text).ok_or_else(|| {
        format!(
            "--from and --to: the file's timecode {} can't be read",
            start.text
        )
    })?;
    let counting = Counting::of(numerator, denominator, first.drop_frame()).ok_or_else(|| {
        format!(
            "--from and --to: the file's timecode {} does not count at its frame rate of \
             {numerator}/{denominator}",
            start.text
        )
    })?;
    let (Some(first), Some(wanted)) = (counting.count(first), counting.count(label)) else {
        return Err(format!(
            "--from and --to: the timecode is not one the file's timecode {} counts",
            start.text
        ));
    };
    wanted.checked_sub(first).ok_or_else(|| {
        format!(
            "--from and --to: the timecode lies before the timecode of the first frame, {}",
            start.text
        )
    })
}

fn parse(text: &str) -> Option<Seconds> {
    let (clock, fraction) = match text.split_once('.') {
        Some((clock, fraction)) => (clock, Some(fraction)),
        None => (text, None),
    };
    let fields: Vec<&str> = clock.split(':').collect();
    if fields.len() > 3 {
        return None;
    }
    let mut whole: u64 = 0;
    for (index, field) in fields.iter().enumerate() {
        let value = digits(field)?;
        // Minutes after hours and seconds after minutes take two digits, as on a clock.
        if index > 0 && (field.len() != 2 || value >= SIXTY) {
            return None;
        }
        whole = whole.checked_mul(if index > 0 { SIXTY } else { 1 })?;
        whole = whole.checked_add(value)?;
    }
    let Some(fraction) = fraction else {
        return Some(Seconds::new(whole, NonZeroU64::MIN));
    };
    let places = u32::try_from(fraction.len()).ok()?;
    if places > FRACTION_DIGITS {
        return None;
    }
    let scale = 10_u64.pow(places);
    Some(Seconds::new(
        whole.checked_mul(scale)?.checked_add(digits(fraction)?)?,
        NonZeroU64::new(scale)?,
    ))
}

/// A field of decimal digits only: no sign, no space, not empty.
fn digits(field: &str) -> Option<u64> {
    if field.is_empty() || !field.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    field.parse().ok()
}

/// What `--from` and `--to` ask for: a range in time, the positions of one that only the file can
/// turn into times, or the whole file. `--from` alone runs to the end of the file, `--to` alone
/// from its first frame.
///
/// # Errors
///
/// Why the two make no range, in words for the user: `--to` does not come after `--from`.
pub fn range(from: Option<Position>, to: Option<Position>) -> Result<RequestedRange, String> {
    let time = |position: Option<Position>| match position {
        None => Some(None),
        Some(Position::Time(seconds)) => Some(Some(seconds)),
        Some(Position::Timecode(_) | Position::Frame(_)) => None,
    };
    let asked = match (time(from), time(to)) {
        (Some(None), Some(None)) => Asked::WholeFile,
        (Some(from), Some(to)) => TimeRange::new(from.unwrap_or(Seconds::ZERO), to)
            .map(Asked::Range)
            .map_err(|error| format!("--from and --to: {error}"))?,
        _ => Asked::Positions(Positions { from, to }),
    };
    Ok(RequestedRange(asked))
}

/// The time range of a file to check, or the whole file, which is the default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RequestedRange(pub(crate) Asked);

impl RequestedRange {
    /// The time range between two positions, both included. Without `from` it starts at the first
    /// frame, and without `to` it runs to the end of the file. A position is a time from the first
    /// frame, such as `90.5`, `1:30.5` or `1:01:30`, a timecode, such as `10:00:03:19`, or a frame
    /// counted from 0, such as `94f`.
    ///
    /// # Errors
    ///
    /// A [`NoVerdict`] for a text that is no position, and for a range that does not end after it
    /// starts. A range of timecodes or frames is only known once the file is open, so the check
    /// refuses that one.
    pub fn between(from: Option<&str>, to: Option<&str>) -> Result<Self, NoVerdict> {
        let read = |text: Option<&str>| text.map(position).transpose();
        read(from)
            .and_then(|from| range(from, read(to)?))
            .map_err(NoVerdict::before_checking)
    }
}

/// What `--from` and `--to` ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Asked {
    /// The whole file.
    #[default]
    WholeFile,
    /// A range in time from the first frame.
    Range(TimeRange),
    /// A range with a timecode or a frame number.
    Positions(Positions),
}

/// `range` with the margins an analysis under `rule_sets` reads around it.
pub(crate) fn with_margins(
    range: Option<TimeRange>,
    rule_sets: &[RuleSet],
) -> Option<(TimeRange, Margins)> {
    range.map(|range| (range, Margins::for_rule_sets(rule_sets)))
}

/// Why the run gives no verdict when it decoded the whole file, which ends at `end`, and the
/// range starts at or after that. A range that ends after the file ends checks to the end
/// instead: `docs/adr/0409-a-range-that-ends-after-the-file-checks-to-the-end.md`. An animated
/// image is analysed as a loop, which `loops` says and which ends after the file does.
pub(crate) fn starts_after_the_file(range: TimeRange, end: Seconds, loops: bool) -> Option<String> {
    (range.from() >= end).then(|| {
        format!(
            "the time range starts at {}, but the {} ends at {}",
            time_of(range.from()).in_words(),
            if loops {
                "loop the animated image is analysed as"
            } else {
                "file"
            },
            time_of(end).in_words()
        )
    })
}

/// The range as the report states it. A range without `--to` ends where the file does, at
/// `end`. The margin before is how long before `--from` the first frame read starts, at
/// `read_from`: up to a frame longer than the margin the rule sets need, or shorter near the
/// start of the file. The start is at the frame `--from` names when `from_counts_frames`, else,
/// as the end, at the frame shown at the time.
pub(crate) fn stated(
    range: TimeRange,
    margins: Margins,
    read_from: Seconds,
    end: Option<Seconds>,
    clock: Clock,
    from_counts_frames: bool,
) -> report::TimeRange {
    // Without `--to` the range runs to the end, whatever the clock says of it.
    let to_the_end = range.to().is_none_or(|to| end.is_some_and(|end| to >= end));
    let to = match (range.to(), end) {
        (Some(to), Some(end)) => to.min(end),
        (Some(to), None) => to,
        (None, end) => end.unwrap_or(Seconds::ZERO),
    };
    report::TimeRange {
        from: if from_counts_frames {
            clock.starting(range.from())
        } else {
            clock.at(range.from())
        },
        to: clock.at(to),
        margin_before: time_of(range.from().checked_sub(read_from).unwrap_or(Seconds::ZERO)),
        margin_after: time_of(margins.after),
        ends_at_the_file_end: to_the_end,
    }
}

fn time_of(seconds: Seconds) -> report::Time {
    report::Time::new(seconds.numerator(), seconds.denominator())
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use seizurecheck_core::frame::{TimeBase, Timestamp};
    use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};

    use crate::mapping::Clock;
    use crate::timecode;

    use super::{Asked, Edge, Position, edge_of, position, starts_after_the_file, time_of};

    /// The time `text` names, as `--from` and `--to` read it.
    fn time(text: &str) -> Result<Seconds, String> {
        match position(text)? {
            Position::Time(seconds) => Ok(seconds),
            other => Err(format!("{text} is {other:?}")),
        }
    }

    /// The range of `--from` and `--to` in seconds, `None` for the whole file.
    fn range(from: Option<Seconds>, to: Option<Seconds>) -> Result<Option<TimeRange>, String> {
        match super::range(from.map(Position::Time), to.map(Position::Time))?.0 {
            Asked::WholeFile => Ok(None),
            Asked::Range(range) => Ok(Some(range)),
            Asked::Positions(positions) => Err(format!("{positions:?}")),
        }
    }

    #[test]
    fn reads_a_frame_number_and_a_timecode() {
        assert_eq!(position("94f"), Ok(Position::Frame(94)));
        assert_eq!(
            position("10:00:03:19"),
            Ok(Position::Timecode(
                timecode::parse("10:00:03:19").expect("a label")
            ))
        );
        // A clock time with a fraction stays a time, though a file may write a drop-frame
        // timecode with `.` before the frames.
        assert_eq!(
            position("00:00:01.25"),
            Ok(Position::Time(seconds(125, 100)))
        );
        assert!(matches!(position("00:01:00;02"), Ok(Position::Timecode(_))));
        for text in ["f", "1.5f", "-1f", "94F", "10:00:03:1"] {
            let refused = position(text).expect_err(text);
            assert!(refused.contains("94f"), "{text}: {refused}");
        }
        // A frame or a timecode needs the file, so the range waits for it.
        assert!(matches!(
            super::range(Some(Position::Frame(94)), None),
            Ok(super::RequestedRange(Asked::Positions(_)))
        ));
    }

    fn seconds(numerator: u64, denominator: u64) -> Seconds {
        Seconds::new(numerator, NonZeroU64::new(denominator).expect("not 0"))
    }

    #[test]
    fn a_range_of_frames_holds_the_times_the_report_gives_them() {
        // 30 frames a second stored in milliseconds: frame 1 at 33 ms, before its slot, and
        // frame 2 at 67 ms, after it.
        let range = |from, to| {
            TimeRange::new(
                edge_of(from, 30, 1, Edge::First).expect("a time"),
                Some(edge_of(to, 30, 1, Edge::Last).expect("a time")),
            )
            .expect("a range")
            .without_its_end()
        };
        let held = |range: TimeRange, milliseconds| range.holds(seconds(milliseconds, 1000));
        let frames_1_to_2 = range(1, 2);
        assert!(
            held(frames_1_to_2, 33) && held(frames_1_to_2, 67) && held(frames_1_to_2, 83),
            "frames 1 and 2 and the second field of 2"
        );
        assert!(
            !held(frames_1_to_2, 17) && !held(frames_1_to_2, 100),
            "the second field of frame 0 and frame 3"
        );
        assert_eq!(edge_of(0, 30, 1, Edge::First), Ok(Seconds::ZERO));
        // 825 ms, a quarter of a frame before the slot of frame 25, is frame 25 in the report,
        // so it starts the range from 25f and lies after the range to 24f.
        assert!(held(range(24, 24), 824) && !held(range(24, 24), 825));
        assert!(held(range(25, 25), 825));
    }

    #[test]
    fn the_report_states_the_start_of_a_range_at_its_frame() {
        let clock = crate::mapping::tests::thirty_frames_a_second();
        let margins = Margins {
            from_start: false,
            before: Seconds::ZERO,
            after: Seconds::ZERO,
        };
        let stated = |from, counts_frames| {
            let range = TimeRange::new(from, Some(seconds(1, 1))).expect("a range");
            super::stated(range, margins, Seconds::ZERO, None, clock, counts_frames)
                .from
                .frame()
        };
        // `--from 1f` starts at 25 ms, the first time the report gives frame 1.
        let from_frame_1 = edge_of(1, 30, 1, Edge::First).expect("a time");
        assert_eq!(stated(from_frame_1, true), Some(1));
        // `--from 0.032` is a time frame 0 is shown at; frame 1 starts at 33.3 ms.
        assert_eq!(stated(seconds(32, 1000), false), Some(0));
    }

    #[test]
    fn reads_seconds_with_and_without_a_fraction() {
        assert_eq!(time("90"), Ok(seconds(90, 1)));
        assert_eq!(time("90.5"), Ok(seconds(905, 10)));
        assert_eq!(time("0.033"), Ok(seconds(33, 1_000)));
        assert_eq!(time("0"), Ok(Seconds::ZERO));
        assert_eq!(
            time("1.123456789"),
            Ok(seconds(1_123_456_789, 1_000_000_000))
        );
    }

    #[test]
    fn reads_minutes_and_hours_as_on_a_clock() {
        assert_eq!(time("1:30.5"), Ok(seconds(905, 10)));
        assert_eq!(time("12:05"), Ok(seconds(725, 1)));
        assert_eq!(time("1:01:30"), Ok(seconds(3_690, 1)));
        assert_eq!(time("0:00.1"), Ok(seconds(1, 10)));
    }

    #[test]
    fn refuses_what_is_not_a_time() {
        for text in [
            "",
            "-1",
            "+1",
            "1.",
            ".5",
            "1e3",
            "1,5",
            " 1",
            "1 ",
            "1:5",
            "1:60",
            "1:60:00",
            "1:2:3:4",
            "1:30:",
            "a",
            "1.2.3",
            "1.1234567891",
            // More seconds than 64 bits hold.
            "18446744073709551616",
        ] {
            let refused = time(text).expect_err(text);
            assert!(refused.contains("is not a time"), "{text}: {refused}");
            assert!(refused.contains("1:01:30"), "{text}: {refused}");
        }
    }

    #[test]
    fn no_option_checks_the_whole_file() {
        assert_eq!(range(None, None), Ok(None));
    }

    #[test]
    fn one_option_runs_to_the_end_or_from_the_start() {
        let from = range(Some(seconds(5, 1)), None).expect("a range");
        let to = range(None, Some(seconds(5, 1))).expect("a range");

        assert_eq!(
            from.map(|range| (range.from(), range.to())),
            Some((seconds(5, 1), None))
        );
        assert_eq!(
            to.map(|range| (range.from(), range.to())),
            Some((Seconds::ZERO, Some(seconds(5, 1))))
        );
    }

    #[test]
    fn an_empty_or_reversed_range_is_refused() {
        let empty = range(Some(seconds(5, 1)), Some(seconds(50, 10))).expect_err("empty");
        let reversed = range(Some(seconds(5, 1)), Some(seconds(4, 1))).expect_err("reversed");

        assert!(empty.contains("ends where it starts"), "{empty}");
        assert!(reversed.contains("ends before it starts"), "{reversed}");
    }

    #[test]
    fn a_range_must_start_within_the_file() {
        let end = seconds(10, 1);
        let within = range(Some(seconds(2, 1)), Some(end)).expect("a range");
        let late_start = range(Some(end), None).expect("a range");
        let late_end = range(Some(seconds(2, 1)), Some(seconds(1001, 100))).expect("a range");

        assert_eq!(
            starts_after_the_file(within.expect("a range"), end, false),
            None
        );
        assert_eq!(
            starts_after_the_file(late_start.expect("a range"), end, false).as_deref(),
            Some("the time range starts at 0:10.00, but the file ends at 0:10.00")
        );
        assert_eq!(
            starts_after_the_file(late_start.expect("a range"), end, true).as_deref(),
            Some(
                "the time range starts at 0:10.00, but the loop the animated image is analysed as \
                 ends at 0:10.00"
            )
        );
        assert_eq!(
            starts_after_the_file(late_end.expect("a range"), end, false),
            None
        );
    }

    #[test]
    fn a_range_to_the_end_or_after_it_is_stated_as_ending_where_the_file_does() {
        let end = seconds(10, 1);
        let margins = Margins {
            from_start: false,
            before: seconds(1, 1),
            after: seconds(1, 5),
        };
        let within = range(Some(seconds(2, 1)), Some(seconds(5, 1))).expect("a range");

        let clock = Clock {
            first: Timestamp {
                pts: 0,
                time_base: TimeBase::new(1, 1000).expect("a time base"),
            },
            grid: None,
            pass: None,
        };
        for to in [None, Some(end), Some(seconds(1001, 100))] {
            let to_the_end = range(Some(seconds(2, 1)), to).expect("a range");
            let stated = super::stated(
                to_the_end.expect("a range"),
                margins,
                Seconds::ZERO,
                Some(end),
                clock,
                false,
            );
            assert_eq!(stated.to, time_of(end), "{to:?}");
            assert!(stated.ends_at_the_file_end, "{to:?}");
        }

        let stated = super::stated(
            within.expect("a range"),
            margins,
            Seconds::ZERO,
            None,
            clock,
            false,
        );
        assert_eq!(stated.to, time_of(seconds(5, 1)));
        assert!(!stated.ends_at_the_file_end);
    }
}
