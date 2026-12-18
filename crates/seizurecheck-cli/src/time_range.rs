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

use seizurecheck_core::analysis::AnalysisError;
use seizurecheck_core::analysis::ParallelAnalyzer;
use seizurecheck_core::rule_set::RuleSet;
use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};
use seizurecheck_report as report;

/// The most digits a fraction of a second may have. Nanoseconds are finer than any frame
/// interval, and 10^9 keeps every time of a few days within 64 bits.
const FRACTION_DIGITS: u32 = 9;

/// Seconds in a minute, and minutes in an hour.
const SIXTY: u64 = 60;

/// A time from the first frame: seconds such as `90` or `90.5`, minutes and seconds such as
/// `1:30.5`, or hours, minutes and seconds such as `1:01:30`. The value parser of `--from` and
/// `--to`.
pub fn time(text: &str) -> Result<Seconds, String> {
    parse(text).ok_or_else(|| {
        format!(
            "{text} is not a time: give seconds, such as 90 or 90.5, minutes and seconds, such \
             as 1:30.5, or hours, minutes and seconds, such as 1:01:30"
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

/// The range `--from` and `--to` give, or `None` for the whole file. `--from` alone runs to the
/// end of the file, `--to` alone from its first frame.
pub fn range(from: Option<Seconds>, to: Option<Seconds>) -> Result<Option<TimeRange>, String> {
    if from.is_none() && to.is_none() {
        return Ok(None);
    }
    TimeRange::new(from.unwrap_or(Seconds::ZERO), to)
        .map(Some)
        .map_err(|error| format!("--from and --to: {error}"))
}

/// Limits `analyzer` to `range`, with the margins `rule_sets` need, and gives the margins.
pub fn limit(
    analyzer: &mut ParallelAnalyzer,
    range: TimeRange,
    rule_sets: &[RuleSet],
) -> Result<Margins, AnalysisError> {
    let margins = Margins::for_rule_sets(rule_sets);
    analyzer.limit_to(range, margins)?;
    Ok(margins)
}

/// Why the run gives no verdict when it decoded the whole file, which ends at `end`, and the
/// range starts at or after that. A range that ends after the file ends checks to the end
/// instead: `docs/adr/0409-a-range-that-ends-after-the-file-checks-to-the-end.md`.
pub fn starts_after_the_file(range: TimeRange, end: Seconds) -> Option<String> {
    (range.from() >= end).then(|| {
        format!(
            "the time range starts at {}, but the file ends at {}",
            time_of(range.from()).in_words(),
            time_of(end).in_words()
        )
    })
}

/// The range as the report states it. A range without `--to` ends where the file does, at
/// `end`. The margin before is how long before `--from` the first frame read starts, at
/// `read_from`: up to a frame longer than the margin the rule sets need, or shorter near the
/// start of the file.
pub fn stated(
    range: TimeRange,
    margins: Margins,
    read_from: Seconds,
    end: Option<Seconds>,
) -> report::TimeRange {
    let past_the_end = matches!((range.to(), end), (Some(to), Some(end)) if to > end);
    let to = match (range.to(), end) {
        (Some(to), Some(end)) => to.min(end),
        (Some(to), None) => to,
        (None, end) => end.unwrap_or(Seconds::ZERO),
    };
    report::TimeRange {
        from: time_of(range.from()),
        to: time_of(to),
        margin_before: time_of(range.from().checked_sub(read_from).unwrap_or(Seconds::ZERO)),
        margin_after: time_of(margins.after),
        ends_at_the_file_end: past_the_end,
    }
}

fn time_of(seconds: Seconds) -> report::Time {
    report::Time::new(seconds.numerator(), seconds.denominator())
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use seizurecheck_core::time_range::{Margins, Seconds};

    use super::{range, starts_after_the_file, time, time_of};

    fn seconds(numerator: u64, denominator: u64) -> Seconds {
        Seconds::new(numerator, NonZeroU64::new(denominator).expect("not 0"))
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

        assert_eq!(starts_after_the_file(within.expect("a range"), end), None);
        assert_eq!(
            starts_after_the_file(late_start.expect("a range"), end).as_deref(),
            Some("the time range starts at 0:10.00, but the file ends at 0:10.00")
        );
        assert_eq!(starts_after_the_file(late_end.expect("a range"), end), None);
    }

    #[test]
    fn a_range_that_ends_after_the_file_is_stated_as_ending_where_the_file_does() {
        let end = seconds(10, 1);
        let margins = Margins {
            from_start: false,
            before: seconds(1, 1),
            after: seconds(1, 5),
        };
        let late_end = range(Some(seconds(2, 1)), Some(seconds(1001, 100))).expect("a range");
        let within = range(Some(seconds(2, 1)), Some(seconds(5, 1))).expect("a range");

        let stated = super::stated(
            late_end.expect("a range"),
            margins,
            Seconds::ZERO,
            Some(end),
        );
        assert_eq!(stated.to, time_of(end));
        assert!(stated.ends_at_the_file_end);

        let stated = super::stated(within.expect("a range"), margins, Seconds::ZERO, None);
        assert_eq!(stated.to, time_of(seconds(5, 1)));
        assert!(!stated.ends_at_the_file_end);
    }
}
