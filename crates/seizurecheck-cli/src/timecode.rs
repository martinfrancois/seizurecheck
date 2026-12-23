//! SMPTE timecodes: the timecode a file states for its first frame, counted on frame by frame at
//! the video's frame rate, and timecodes as `--from` and `--to` take them. Why:
//! `docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md`.

use seizurecheck_report as report;

/// Seconds in a minute, minutes in an hour and hours in a day.
const SIXTY: u64 = 60;
const HOURS_IN_A_DAY: u64 = 24;

/// How a timecode counts frames: how many frames a second it labels, and whether it leaves out
/// labels to keep in step with a clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counting {
    per_second: u64,
    drop_frame: bool,
}

impl Counting {
    /// How a timecode counts the frames of a video at `numerator / denominator` frames a second:
    /// the rate itself where it is whole, and 24, 30 or 60 for 24000/1001, 30000/1001 and
    /// 60000/1001. Drop frame only at 30000/1001 and 60000/1001. `None` for any other rate,
    /// which no timecode counts in.
    pub fn of(numerator: u64, denominator: u64, drop_frame: bool) -> Option<Self> {
        let common = gcd(numerator, denominator);
        let (numerator, denominator) = (
            numerator.checked_div(common)?,
            denominator.checked_div(common)?,
        );
        let (per_second, slowed) = match denominator {
            1 => (numerator, false),
            1001 if matches!(numerator, 24_000 | 30_000 | 60_000) => (numerator / 1000, true),
            _ => return None,
        };
        if per_second == 0 || per_second > u64::from(u16::MAX) {
            return None;
        }
        if drop_frame && !(slowed && (per_second == 30 || per_second == 60)) {
            return None;
        }
        Some(Self {
            per_second,
            drop_frame,
        })
    }

    /// The frame labels in a second.
    pub const fn per_second(self) -> u64 {
        self.per_second
    }

    /// The labels left out at the start of each minute but every tenth: 2 at 29.97 frames a
    /// second, 4 at 59.94.
    const fn dropped(self) -> u64 {
        if self.drop_frame {
            self.per_second / 15
        } else {
            0
        }
    }

    /// The frames in one minute that does not start a tenth.
    const fn per_minute(self) -> u64 {
        self.per_second * SIXTY - self.dropped()
    }

    /// The frames in ten minutes.
    const fn per_ten_minutes(self) -> u64 {
        self.per_second * SIXTY * 10 - 9 * self.dropped()
    }

    /// The frames from 00:00:00:00 to `label`, or `None` for a label this timecode never shows:
    /// a frame number of a second it does not have, or a label drop frame leaves out.
    pub fn count(self, label: Label) -> Option<u64> {
        if label.drop_frame != self.drop_frame || label.frames >= self.per_second {
            return None;
        }
        let minutes = label.hours * SIXTY + label.minutes;
        if label.seconds == 0 && label.frames < self.dropped() && !label.minutes.is_multiple_of(10)
        {
            return None;
        }
        let nominal = (minutes * SIXTY + label.seconds) * self.per_second + label.frames;
        Some(nominal - self.dropped() * (minutes - minutes / 10))
    }

    /// The label of the frame `count` frames after 00:00:00:00, starting again after 24 hours.
    pub fn label(self, count: u64) -> report::Timecode {
        let count = count % (self.per_ten_minutes() * 6 * HOURS_IN_A_DAY);
        // Drop frame: put back the labels left out before the frame, so that the count is the
        // one of a timecode that leaves none out.
        let nominal = if self.drop_frame {
            let (tens, within) = (
                count / self.per_ten_minutes(),
                count % self.per_ten_minutes(),
            );
            let minutes_dropped = if within < self.dropped() {
                0
            } else {
                (within - self.dropped()) / self.per_minute()
            };
            count + self.dropped() * (9 * tens + minutes_dropped)
        } else {
            count
        };
        let seconds = nominal / self.per_second;
        report::Timecode::new(
            narrow(seconds / (SIXTY * SIXTY)),
            narrow(seconds / SIXTY % SIXTY),
            narrow(seconds % SIXTY),
            u16::try_from(nominal % self.per_second).unwrap_or(u16::MAX),
            self.drop_frame,
        )
    }
}

/// A number below 100, as a part of a timecode label is.
fn narrow(value: u64) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}

const fn gcd(mut one: u64, mut two: u64) -> u64 {
    while two != 0 {
        (one, two) = (two, one % two);
    }
    one
}

/// A timecode as written: hours, minutes, seconds and frames, such as `10:00:03:19`, with `;` or
/// `.` before the frames for drop frame, as in `00:01:00;02`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Label {
    hours: u64,
    minutes: u64,
    seconds: u64,
    frames: u64,
    drop_frame: bool,
}

impl Label {
    /// Whether `;` or `.` marks the label as drop frame.
    pub(crate) const fn drop_frame(self) -> bool {
        self.drop_frame
    }
}

/// The label `text` writes: four fields of two digits, the frames two or more, divided by `:`,
/// with `;` or `.` before the frames for drop frame, or `;` between all four. `None` for any
/// other text, and for hours from 24 on and minutes or seconds from 60 on.
pub fn parse(text: &str) -> Option<Label> {
    let fields: Vec<&str> = text.split([':', ';', '.']).collect();
    let [hours, minutes, seconds, frames] = fields.as_slice() else {
        return None;
    };
    let separators: Vec<char> = text.chars().filter(|c| !c.is_ascii_digit()).collect();
    let drop_frame = match separators.as_slice() {
        [':', ':', ':'] => false,
        [':', ':', ';' | '.'] | [';', ';', ';'] => true,
        _ => return None,
    };
    let number = |field: &str, digits: core::ops::RangeInclusive<usize>| {
        (digits.contains(&field.len()) && field.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| field.parse::<u64>().ok())
            .flatten()
    };
    let label = Label {
        hours: number(hours, 2..=2)?,
        minutes: number(minutes, 2..=2)?,
        seconds: number(seconds, 2..=2)?,
        frames: number(frames, 2..=5)?,
        drop_frame,
    };
    (label.hours < HOURS_IN_A_DAY && label.minutes < SIXTY && label.seconds < SIXTY)
        .then_some(label)
}

#[cfg(test)]
mod tests {
    use super::{Counting, Label, parse};

    fn counting(numerator: u64, denominator: u64, drop_frame: bool) -> Counting {
        Counting::of(numerator, denominator, drop_frame).expect("a rate a timecode counts in")
    }

    /// The label `frames` frames after `start`, as text.
    fn after(counting: Counting, start: &str, frames: u64) -> String {
        let start = counting
            .count(parse(start).expect("a label"))
            .expect("a label of the counting");
        counting.label(start + frames).to_string()
    }

    #[test]
    fn a_whole_rate_counts_every_frame() {
        let pal = counting(25, 1, false);
        assert_eq!(after(pal, "10:00:00:00", 94), "10:00:03:19");
        assert_eq!(after(pal, "23:59:59:24", 1), "00:00:00:00");
        assert_eq!(
            after(counting(24000, 1001, false), "01:00:00:00", 24),
            "01:00:01:00"
        );
    }

    #[test]
    fn drop_frame_leaves_out_two_labels_a_minute_but_every_tenth() {
        let ntsc = counting(30000, 1001, true);
        assert_eq!(after(ntsc, "00:00:59;29", 1), "00:01:00;02");
        assert_eq!(after(ntsc, "00:00:59;00", 30), "00:01:00;02");
        assert_eq!(after(ntsc, "00:00:59;00", 53), "00:01:00;25");
        assert_eq!(after(ntsc, "00:09:59;29", 1), "00:10:00;00");
        // An hour of drop frame is 107,892 frames: 3600 s at 29.97 frames a second.
        assert_eq!(after(ntsc, "00:00:00;00", 107_892), "01:00:00;00");
        let fast = counting(60000, 1001, true);
        assert_eq!(after(fast, "00:00:59;59", 1), "00:01:00;04");
    }

    #[test]
    fn a_label_drop_frame_leaves_out_has_no_count() {
        let ntsc = counting(30000, 1001, true);
        assert_eq!(ntsc.count(parse("00:01:00;01").unwrap()), None);
        assert_eq!(ntsc.count(parse("00:10:00;01").unwrap()), Some(17_983));
        assert_eq!(
            counting(25, 1, false).count(parse("10:00:00:25").unwrap()),
            None
        );
        assert_eq!(
            counting(25, 1, false).count(parse("10:00:00;00").unwrap()),
            None
        );
    }

    #[test]
    fn only_whole_rates_and_their_slowed_rates_count() {
        assert_eq!(
            Counting::of(30000, 1001, false).map(Counting::per_second),
            Some(30)
        );
        assert_eq!(
            Counting::of(50, 2, false).map(Counting::per_second),
            Some(25)
        );
        assert_eq!(Counting::of(25, 1, true), None);
        assert_eq!(Counting::of(24000, 1001, true), None);
        assert_eq!(Counting::of(2997, 100, false), None);
        assert_eq!(Counting::of(25000, 1001, false), None);
        assert_eq!(Counting::of(0, 1, false), None);
    }

    #[test]
    fn a_label_is_four_fields_of_two_digits() {
        assert!(parse("10:00:03:19").is_some_and(|label| !label.drop_frame()));
        assert!(parse("00:59:59;28").is_some_and(Label::drop_frame));
        assert!(parse("00:59:59.28").is_some_and(Label::drop_frame));
        assert!(parse("00;59;59;28").is_some_and(Label::drop_frame));
        for text in [
            "1:00:03:19",
            "10:00:03",
            "10:60:00:00",
            "24:00:00:00",
            "10:00;00:00",
            "10:00:00:0",
            "10:00:00:+1",
            "",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }
}
