//! Numbers and times as the HTML report writes them. Times are formatted from their exact integer
//! parts, and other numbers are rounded by Rust's exact decimal formatting, so every platform
//! writes the same digits.

use std::num::NonZeroU64;

use super::brief;
use crate::model::{Comparison, Number, Time};

/// `m:ss.hh`, or `h:mm:ss.hh` from one hour on, rounded down to the hundredth of a second so a
/// time is never shown later than it is.
pub(crate) fn time(time: Time) -> String {
    let hundredths = time.hundredths();
    let (seconds, hundredths) = (hundredths / 100, hundredths % 100);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    let (hours, minutes) = (minutes / 60, minutes % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}.{hundredths:02}")
    } else {
        format!("{minutes}:{seconds:02}.{hundredths:02}")
    }
}

/// A time a frame is shown at, as the reports name it: the frame's timecode where the file states
/// one, then the time and the frame, such as `10:00:03:19 (0:03.76, frame 94)`, or
/// `0:03.76 (frame 94)` without a timecode. A video without a frame rate gives the time alone, and
/// a time past the first pass of a looping animated image its place in the file, such as
/// `0:01.00 (second pass, 0:00.10 of the file)`.
pub(crate) fn moment(at: Time) -> String {
    let clock = time(at);
    if let Some(pass) = at.pass().filter(|pass| pass.number() > 1) {
        return format!(
            "{clock} ({}, {} of the file)",
            brief::pass(pass.number()),
            time(pass.in_the_file())
        );
    }
    match (at.timecode(), at.frame()) {
        (Some(timecode), Some(frame)) => format!("{timecode} ({clock}, frame {frame})"),
        (None, Some(frame)) => format!("{clock} (frame {frame})"),
        _ => clock,
    }
}

/// A span of time in seconds with up to three decimals, rounded up so that it never reads
/// shorter than it is, such as `4.066 s` or `0 s`.
pub(crate) fn duration(time: Time) -> String {
    let thousandths = time.thousandths_rounded_up();
    let (seconds, fraction) = (thousandths / 1_000, thousandths % 1_000);
    if fraction == 0 {
        format!("{seconds} s")
    } else {
        let fraction = format!("{fraction:03}");
        format!("{seconds}.{} s", fraction.trim_end_matches('0'))
    }
}

/// Decimals of a number to read, such as a measured count or duration.
pub(crate) const NUMBER_PLACES: usize = 2;

/// Decimals of a share in percent, such as `25.2`.
pub(crate) const PERCENT_PLACES: usize = 1;

/// Decimals of a limit. A rule set's limits are short decimals such as 1.05% or 0.333 s, so six
/// decimals show them whole and drop only float noise such as the 1e-15 in 0.07 x 100.
const LIMIT_PLACES: usize = 6;

/// The most decimals [`against`] gives a measured value: far past where a measurement and a
/// limit that differ could still read the same.
const MOST_PLACES: usize = 17;

/// A number to read, for example `8` or `0.17`. The JSON keeps the full value.
pub(crate) fn number(value: Number) -> String {
    decimal(value.value(), NUMBER_PLACES)
}

/// A measured value rounded to `places` decimals, and its limit as the rule set states it. The
/// measured value gets more decimals until the text sits on the same side of the limit as the
/// value: 5.004 s against a limit of 5 s reads `5.004`, not `5`, and 0.334 s against 0.333 s
/// reads `0.334`, not `0.33`.
pub(crate) fn against(measured: f64, limit: f64, places: usize) -> (String, String) {
    // The side comes from the unrounded values, so a share equal to its limit stays equal even
    // when both carry the same float noise, as 7 / 100 x 100 and 0.07 x 100 do.
    let side = measured.total_cmp(&limit);
    let limit = decimal(limit, LIMIT_PLACES);
    let stated = read_back(&limit);
    let mut places = places;
    loop {
        let text = decimal(measured, places);
        if read_back(&text).total_cmp(&stated) == side || places >= MOST_PLACES {
            return (text, limit);
        }
        places += 1;
    }
}

/// The value a text from [`decimal`] stands for.
fn read_back(text: &str) -> f64 {
    text.parse()
        .expect("decimal writes digits, at most one point and an optional sign")
}

/// `value` rounded to `places` decimals, without trailing zeros, so that float noise such as
/// `7.000000000000001` reads `7`.
pub(crate) fn decimal(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// `part` of `whole` in percent with up to one decimal, rounded down so that a share never reads
/// larger than it is: 9,999 of 10,000 reads `99.9`, not `100`.
pub(crate) fn percent_rounded_down(part: u64, whole: NonZeroU64) -> String {
    let tenths = u128::from(part) * 1_000 / u128::from(whole.get());
    let (percent, tenth) = (tenths / 10, tenths % 10);
    if tenth == 0 {
        percent.to_string()
    } else {
        format!("{percent}.{tenth}")
    }
}

/// The power a PNG states with the gamma `stated`, its `gAMA` value: "a power of 1.8, for the
/// gamma 0.55556 the PNG states". The exponent, 100,000 over the value, has at most four decimal
/// places, rounded half up, and stays a fraction where it would round to 0.
pub(crate) fn png_power(stated: Option<u32>) -> String {
    let Some(scaled) = stated.filter(|&scaled| scaled != 0) else {
        return "the power the PNG states".to_owned();
    };
    let scaled = u64::from(scaled);
    let ten_thousandths = (100_000 * 10_000 + scaled / 2) / scaled;
    if ten_thousandths == 0 {
        return format!(
            "a power of 100,000 / {scaled}, for the gamma {}.{:05} the PNG states",
            scaled / 100_000,
            scaled % 100_000
        );
    }
    let exponent = format!(
        "{}.{:04}",
        ten_thousandths / 10_000,
        ten_thousandths % 10_000
    );
    let exponent = exponent.trim_end_matches('0').trim_end_matches('.');
    format!(
        "a power of {exponent}, for the gamma {}.{:05} the PNG states",
        scaled / 100_000,
        scaled % 100_000
    )
}

/// An integer with a comma between groups of three digits, for example `1,048,576`.
pub(crate) fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// "a" or "an" before `number` as the report writes it in digits: "an" where the number is said
/// with a vowel first, as 8, 11, 18, 80 to 89 and 800 to 899 are, and so are the thousands and
/// millions that start with them, such as "an 11 x 8 pixel window".
pub(crate) fn indefinite_article(number: u32) -> &'static str {
    let mut leading = number;
    while leading >= 1000 {
        leading /= 1000;
    }
    let mut first_digit = leading;
    while first_digit >= 10 {
        first_digit /= 10;
    }
    if leading == 11 || leading == 18 || first_digit == 8 {
        "an"
    } else {
        "a"
    }
}

/// A limit and the values that fail it, such as `the limit is 6; more than 6 fails` or
/// `the limit is 25%; 25% or more fails`. Both halves show, because "more than 6" alone reads as
/// if 6 were allowed to be passed.
pub(crate) fn limit(comparison: Comparison, limit: &str) -> String {
    format!("the limit is {limit}; {} fails", failing(comparison, limit))
}

/// The values that break a limit: `more than 6` or `6 or more`.
pub(crate) fn failing(comparison: Comparison, limit: &str) -> String {
    match comparison {
        Comparison::MoreThan => format!("more than {limit}"),
        Comparison::AtLeast => format!("{limit} or more"),
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use super::{
        against, grouped, indefinite_article, number, percent_rounded_down, png_power, time,
    };
    use crate::model::{Number, Time};

    #[test]
    fn a_png_power_names_the_exponent_and_the_stated_gamma() {
        for (stated, words) in [
            (
                Some(55_556),
                "a power of 1.8, for the gamma 0.55556 the PNG states",
            ),
            (
                Some(50_994),
                "a power of 1.961, for the gamma 0.50994 the PNG states",
            ),
            (
                Some(45_554),
                "a power of 2.1952, for the gamma 0.45554 the PNG states",
            ),
            (
                Some(100_000),
                "a power of 1, for the gamma 1.00000 the PNG states",
            ),
            (None, "the power the PNG states"),
        ] {
            assert_eq!(png_power(stated), words, "{stated:?}");
        }
    }

    fn at(numerator: u64, denominator: u64) -> Time {
        Time::new(numerator, NonZeroU64::new(denominator).expect("non-zero"))
    }

    #[test]
    fn times() {
        assert_eq!(time(at(0, 1)), "0:00.00");
        assert_eq!(time(at(67, 30)), "0:02.23");
        assert_eq!(time(at(3_599_999, 1000)), "59:59.99");
        assert_eq!(time(at(3600, 1)), "1:00:00.00");
    }

    fn pair(measured: &str, limit: &str) -> (String, String) {
        (measured.to_owned(), limit.to_owned())
    }

    #[test]
    fn a_value_never_reads_the_same_as_a_different_limit() {
        assert_eq!(against(8.0, 6.0, 2), pair("8", "6"));
        assert_eq!(against(6.0, 6.0, 2), pair("6", "6"));
        assert_eq!(against(5.004, 5.0, 2), pair("5.004", "5"));
        assert_eq!(
            against(522_340.0 / 2_073_600.0 * 100.0, 25.0, 1),
            pair("25.2", "25")
        );
        assert_eq!(against(25.04, 0.25 * 100.0, 1), pair("25.04", "25"));
        assert_eq!(against(50.0, 0.07 * 100.0, 1), pair("50", "7"));
        assert_eq!(against(1.2, 0.0105 * 100.0, 1), pair("1.2", "1.05"));
        assert_eq!(against(0.4, 0.333, 2), pair("0.4", "0.333"));
        assert_eq!(against(7.0, 0.07 * 100.0, 1), pair("7", "7"));
    }

    #[test]
    fn rounding_keeps_a_value_on_its_side_of_the_limit() {
        assert_eq!(against(0.334, 0.333, 2), pair("0.334", "0.333"));
        assert_eq!(against(1.04, 1.03, 1), pair("1.04", "1.03"));
        assert_eq!(against(1.046, 1.048, 2), pair("1.046", "1.048"));
    }

    #[test]
    fn a_share_equal_to_its_limit_reads_equal() {
        assert_eq!(
            against(7.0 / 100.0 * 100.0, 0.07 * 100.0, 1),
            pair("7", "7")
        );
        assert_eq!(
            against(29.0 / 100.0 * 100.0, 0.29 * 100.0, 1),
            pair("29", "29")
        );
    }

    #[test]
    fn numbers_drop_float_noise() {
        let of = |value: f64| Number::new(value).expect("finite");
        assert_eq!(number(of(8.0)), "8");
        assert_eq!(number(of(3.2)), "3.2");
        assert_eq!(number(of(1.0 / 6.0)), "0.17");
        assert_eq!(number(of(0.07 * 100.0)), "7");
        assert_eq!(number(of(0.29 * 100.0)), "29");
    }

    #[test]
    fn a_share_never_reads_larger_than_it_is() {
        let percent =
            |part, whole| percent_rounded_down(part, NonZeroU64::new(whole).expect("non-zero"));
        assert_eq!(percent(1_464_000, 2_400_000), "61");
        assert_eq!(percent(1, 3), "33.3");
        assert_eq!(percent(2, 3), "66.6");
        assert_eq!(percent(9_999, 10_000), "99.9");
        assert_eq!(percent(10_000, 10_000), "100");
        assert_eq!(percent(0, 7), "0");
        assert_eq!(percent(u64::MAX, u64::MAX), "100");
    }

    #[test]
    fn an_goes_before_a_number_said_with_a_vowel_first() {
        for number in [8, 11, 18, 80, 89, 800, 899, 8_000, 11_000, 18_500, 85_000] {
            assert_eq!(indefinite_article(number), "an", "{number}");
        }
        for number in [
            1, 7, 10, 12, 17, 19, 20, 79, 90, 100, 110, 180, 341, 1_100, 1_800,
        ] {
            assert_eq!(indefinite_article(number), "a", "{number}");
        }
    }

    #[test]
    fn groups_digits() {
        assert_eq!(grouped(7), "7");
        assert_eq!(grouped(1210), "1,210");
        assert_eq!(grouped(1_048_576), "1,048,576");
        assert_eq!(grouped(100_000), "100,000");
    }
}
