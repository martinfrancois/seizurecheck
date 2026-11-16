//! The constant frame rates that the threshold tests run their timed and counted limits at, with
//! the number of frames each time of the rule sets takes at each rate.
//!
//! The rule sets state their limits in time: one second for a count, 66 ms for a transition,
//! 20 ms for the synchrony gate of the Trace Center 2024 proposal, two seconds for the relaxed
//! tier of the NHK/JBA guideline, four of five seconds for extended flashing, and half a second
//! for a pattern's time on screen. The analysis measures them on exact frame times, so the same
//! limit lies at another number of frames at each rate, and at rates such as 24,000/1,001 or 25
//! a second ends between two frames. A test takes the frames of each limit from [`FRAME_RATES`]
//! instead of computing them, so the counts are written out once, here, where a reader can check
//! each against its rate.

use crate::definition::Rational;

/// A constant frame rate and the frames that the times of the rule sets take at it.
///
/// "Spans `n` frames" means from the start of one frame to the start of the frame `n` later:
/// `n` frame durations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameRate {
    /// Frames per second.
    pub rate: Rational,
    /// The fewest frames that span one second or more. Seven transitions that span this many
    /// frames are outside one half-open second; one frame less, they are within it.
    pub one_second: usize,
    /// The fewest frames that span half a second or more: how many frames a pattern must be
    /// shown for to be on screen.
    pub half_second: usize,
    /// The most frames that span two seconds or less: the longest flashing the relaxed tier of
    /// the NHK/JBA guideline allows, from the first transition to the last.
    pub two_seconds: usize,
    /// The fewest frames that span four seconds or more: the time near the limit that 80% of
    /// five seconds of extended flashing needs.
    pub four_seconds: usize,
    /// The fewest frames that span five seconds or more: the shortest video that has a
    /// five-second span for the extended-flashing warning.
    pub five_seconds: usize,
    /// The most frames that span 66 ms or less: how many earlier frames are at most 66 ms old.
    /// [`FrameRate::most_frames_of_a_change`] is one more.
    pub within_66_ms: usize,
    /// The most frames that span 20 ms or less: how many frames late a change can be and still
    /// be in step under the synchrony gate of the Trace Center 2024 proposal.
    pub within_20_ms: usize,
}

const fn per_second(numerator: u32, denominator: u32) -> Rational {
    Rational {
        numerator,
        denominator,
    }
}

/// 24 frames per second. A frame is 41.67 ms; 24 frames are exactly 1 s, 12 exactly 0.5 s
/// and 48 exactly 2 s.
pub const FILM: FrameRate = FrameRate {
    rate: per_second(24, 1),
    one_second: 24,
    half_second: 12,
    two_seconds: 48,
    four_seconds: 96,
    five_seconds: 120,
    within_66_ms: 1,
    within_20_ms: 0,
};

/// 24,000/1,001 frames per second, about 23.976. A frame is 41.71 ms. 24 frames are 1.001 s
/// and 23 are 0.959 s; 12 are 0.5005 s and 11 are 0.459 s; 47 are 1.960 s and 48 are 2.002 s;
/// 96 are 4.004 s and 95 are 3.962 s; 120 are 5.005 s and 119 are 4.963 s.
pub const NTSC_FILM: FrameRate = FrameRate {
    rate: per_second(24_000, 1_001),
    one_second: 24,
    half_second: 12,
    two_seconds: 47,
    four_seconds: 96,
    five_seconds: 120,
    within_66_ms: 1,
    within_20_ms: 0,
};

/// 25 frames per second. A frame is 40 ms; 13 frames are 0.52 s and 12 are 0.48 s.
pub const PAL: FrameRate = FrameRate {
    rate: per_second(25, 1),
    one_second: 25,
    half_second: 13,
    two_seconds: 50,
    four_seconds: 100,
    five_seconds: 125,
    within_66_ms: 1,
    within_20_ms: 0,
};

/// 30,000/1,001 frames per second, about 29.97. A frame is 33.37 ms. 30 frames are 1.001 s
/// and 29 are 0.968 s; 15 are 0.5005 s; 59 are 1.969 s and 60 are 2.002 s; 120 are 4.004 s and
/// 119 are 3.971 s; 150 are 5.005 s and 149 are 4.972 s. Two frames are 66.73 ms.
pub const NTSC: FrameRate = FrameRate {
    rate: per_second(30_000, 1_001),
    one_second: 30,
    half_second: 15,
    two_seconds: 59,
    four_seconds: 120,
    five_seconds: 150,
    within_66_ms: 1,
    within_20_ms: 0,
};

/// 30 frames per second, the rate of every Trace Center test video. A frame is 33.33 ms, and
/// two are 66.67 ms.
pub const THIRTY: FrameRate = FrameRate {
    rate: per_second(30, 1),
    one_second: 30,
    half_second: 15,
    two_seconds: 60,
    four_seconds: 120,
    five_seconds: 150,
    within_66_ms: 1,
    within_20_ms: 0,
};

/// 50 frames per second. A frame is exactly 20 ms; three frames are 60 ms and four 80 ms.
pub const FIFTY: FrameRate = FrameRate {
    rate: per_second(50, 1),
    one_second: 50,
    half_second: 25,
    two_seconds: 100,
    four_seconds: 200,
    five_seconds: 250,
    within_66_ms: 3,
    within_20_ms: 1,
};

/// 60,000/1,001 frames per second, about 59.94. A frame is 16.68 ms. 60 frames are 1.001 s and
/// 59 are 0.984 s; 30 are 0.5005 s and 29 are 0.484 s; 119 are 1.985 s and 120 are 2.002 s; 240
/// are 4.004 s and 239 are 3.987 s; 300 are 5.005 s and 299 are 4.988 s. Three frames are
/// 50.05 ms and four 66.73 ms; two are 33.37 ms.
pub const NTSC_SIXTY: FrameRate = FrameRate {
    rate: per_second(60_000, 1_001),
    one_second: 60,
    half_second: 30,
    two_seconds: 119,
    four_seconds: 240,
    five_seconds: 300,
    within_66_ms: 3,
    within_20_ms: 1,
};

/// 60 frames per second. A frame is 16.67 ms; two frames are 33.33 ms, three 50 ms and four
/// 66.67 ms.
pub const SIXTY: FrameRate = FrameRate {
    rate: per_second(60, 1),
    one_second: 60,
    half_second: 30,
    two_seconds: 120,
    four_seconds: 240,
    five_seconds: 300,
    within_66_ms: 3,
    within_20_ms: 1,
};

/// 120 frames per second. A frame is 8.33 ms; two frames are 16.67 ms and three 25 ms, seven
/// 58.33 ms and eight 66.67 ms.
pub const HUNDRED_TWENTY: FrameRate = FrameRate {
    rate: per_second(120, 1),
    one_second: 120,
    half_second: 60,
    two_seconds: 240,
    four_seconds: 480,
    five_seconds: 600,
    within_66_ms: 7,
    within_20_ms: 2,
};

/// Every rate above, in the order of their frames per second.
pub const FRAME_RATES: [FrameRate; 9] = [
    FILM,
    NTSC_FILM,
    PAL,
    NTSC,
    THIRTY,
    FIFTY,
    NTSC_SIXTY,
    SIXTY,
    HUNDRED_TWENTY,
];

impl FrameRate {
    /// The rate as the pair of numerator and denominator that the tests' video definitions take.
    #[must_use]
    pub fn pair(self) -> (u32, u32) {
        (self.rate.numerator, self.rate.denominator)
    }

    /// The rate as the array of numerator and denominator that the pattern set's format takes.
    #[must_use]
    pub fn array(self) -> [u32; 2] {
        [self.rate.numerator, self.rate.denominator]
    }

    /// The most frames a change can take and still be a transition: one more than span 66 ms
    /// or less, because the 66 ms start at the first frame that shows the change.
    #[must_use]
    pub const fn most_frames_of_a_change(self) -> usize {
        self.within_66_ms + 1
    }
}

/// The gaps between the frames of [`variable_frame_times`], in milliseconds and in turn: 60, 30
/// and 20 frames per second, 33.3 ms on average.
const VARIABLE_GAPS: [i64; 3] = [17, 33, 50];

/// The frame times, in milliseconds, of a video with a variable frame rate: frames 17, 33 and
/// 50 ms apart in turn from 0 up to `end`, and a frame at each time in `at` among them.
///
/// A test puts the changes it makes and the times its limit ends at into `at`, so the frames
/// around a limit come at uneven times and the limit lies exactly on a frame. The first frame
/// is at 0 and the last at `end`.
///
/// # Panics
///
/// When a time in `at` lies outside 0 to `end`.
#[must_use]
pub fn variable_frame_times(at: &[i64], end: i64) -> Vec<i64> {
    assert!(
        at.iter().all(|time| (0..=end).contains(time)),
        "every time lies within the video"
    );
    let steady = VARIABLE_GAPS
        .iter()
        .cycle()
        .scan(0, |time, gap| {
            let this = *time;
            *time += gap;
            Some(this)
        })
        .take_while(|&time| time < end);
    let mut times: Vec<i64> = steady.chain(at.iter().copied()).chain([end]).collect();
    times.sort_unstable();
    times.dedup();
    times
}

#[cfg(test)]
mod tests {
    use super::{FRAME_RATES, FrameRate, variable_frame_times};

    #[test]
    fn variable_frame_times_hold_the_given_times_among_uneven_gaps() {
        assert_eq!(
            variable_frame_times(&[60, 100], 120),
            [0, 17, 50, 60, 100, 117, 120]
        );
    }

    /// Whether `frames` frames at `rate` span at least `numerator / denominator` seconds.
    fn span_at_least(rate: FrameRate, frames: usize, numerator: u64, denominator: u64) -> bool {
        let frames = u64::try_from(frames).expect("a small count");
        // frames * (d / n) >= numerator / denominator, in integers.
        frames * u64::from(rate.rate.denominator) * denominator
            >= numerator * u64::from(rate.rate.numerator)
    }

    /// Whether `frames` frames at `rate` span at most `numerator / denominator` seconds.
    fn span_at_most(rate: FrameRate, frames: usize, numerator: u64, denominator: u64) -> bool {
        let frames = u64::try_from(frames).expect("a small count");
        frames * u64::from(rate.rate.denominator) * denominator
            <= numerator * u64::from(rate.rate.numerator)
    }

    fn fewest(rate: FrameRate, frames: usize, numerator: u64, denominator: u64) -> bool {
        span_at_least(rate, frames, numerator, denominator)
            && !span_at_least(rate, frames - 1, numerator, denominator)
    }

    fn most(rate: FrameRate, frames: usize, numerator: u64, denominator: u64) -> bool {
        span_at_most(rate, frames, numerator, denominator)
            && !span_at_most(rate, frames + 1, numerator, denominator)
    }

    #[test]
    fn every_count_is_the_fewest_or_the_most_frames_for_its_time() {
        for rate in FRAME_RATES {
            assert!(fewest(rate, rate.one_second, 1, 1), "{rate:?}");
            assert!(fewest(rate, rate.half_second, 1, 2), "{rate:?}");
            assert!(most(rate, rate.two_seconds, 2, 1), "{rate:?}");
            assert!(fewest(rate, rate.four_seconds, 4, 1), "{rate:?}");
            assert!(fewest(rate, rate.five_seconds, 5, 1), "{rate:?}");
            assert!(most(rate, rate.within_66_ms, 66, 1_000), "{rate:?}");
            assert!(most(rate, rate.within_20_ms, 20, 1_000), "{rate:?}");
        }
    }
}
