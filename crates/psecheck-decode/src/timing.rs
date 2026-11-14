//! Gives every frame an exact time.
//!
//! Three things happen here, all in integers. A frame without a timestamp gets one. A container
//! whose time base is too coarse for its frame rate gets a finer time base, in which every frame
//! of a constant-rate video sits at its exact time. And a later pass over a looping image is
//! moved behind the pass before. Why:
//! `docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md`.

use psecheck_core::frame::TimeBase;

use crate::error::TimestampProblem;

/// A frame duration has to span at least this many ticks of the container before stored times
/// are moved to exact ones. Below it, a stored time is near two frame times at once.
const MIN_TICKS_PER_FRAME: i64 = 2;

/// What a decoded frame says about its time, in ticks of the stream's time base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StoredTime {
    /// The presentation timestamp.
    pub(crate) pts: Option<i64>,
    /// The timestamp the decoder library works out when the frame has none.
    pub(crate) best_effort: Option<i64>,
    /// How long the frame is shown, 0 or less when unknown.
    pub(crate) duration: i64,
}

/// Turns stored times into the times of the yielded frames.
#[derive(Clone, Debug)]
pub(crate) struct Clock {
    time_base: TimeBase,
    /// Ticks of `time_base` per tick of the stream.
    ticks_per_stored_tick: i64,
    /// Ticks of `time_base` per frame, when stored times are moved to exact ones.
    exact_frame: Option<i64>,
    /// The stated frame duration in stream ticks, when it is a whole number of them.
    stated_duration: Option<i64>,
    /// Added to every time: the length of the passes before this one.
    shift: i64,
    /// The stored time of the first frame of this pass.
    first: Option<i64>,
    /// The stored time and duration of the frame before, in stream ticks.
    previous: Option<(i64, i64)>,
    /// The time of the frame before and the end of its duration, when known.
    last: Option<(i64, Option<i64>)>,
    /// The time of the first frame of the first pass.
    start: Option<i64>,
    estimated: u64,
}

fn greatest_common_divisor(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Clock {
    /// A clock for a stream with this time base in seconds per tick and this stated frame rate
    /// in frames per second. A frame rate with a 0 means the file states none.
    pub(crate) fn new(
        time_base: (i32, i32),
        frame_rate: (i32, i32),
    ) -> Result<Self, TimestampProblem> {
        let (seconds, ticks) = (i64::from(time_base.0), i64::from(time_base.1));
        if seconds <= 0 || ticks <= 0 {
            return Err(TimestampProblem::InvalidTimeBase);
        }
        let stored = Self {
            time_base: time_base_of(seconds, ticks).ok_or(TimestampProblem::InvalidTimeBase)?,
            ticks_per_stored_tick: 1,
            exact_frame: None,
            stated_duration: None,
            shift: 0,
            first: None,
            previous: None,
            last: None,
            start: None,
            estimated: 0,
        };
        let (frames, per_seconds) = (i64::from(frame_rate.0), i64::from(frame_rate.1));
        if frames <= 0 || per_seconds <= 0 {
            return Ok(stored);
        }
        // One frame lasts `per_seconds / frames` seconds, which is
        // `frame_ticks / frame_parts` ticks of the stream.
        let frame_ticks = per_seconds * ticks;
        let frame_parts = frames * seconds;
        if frame_ticks % frame_parts == 0 {
            return Ok(Self {
                stated_duration: Some(frame_ticks / frame_parts),
                ..stored
            });
        }
        if frame_ticks < MIN_TICKS_PER_FRAME * frame_parts {
            return Ok(stored);
        }
        // The largest tick that divides both a stream tick and a frame duration.
        let common = greatest_common_divisor(frame_parts, frame_ticks);
        let exact = time_base_of(common, ticks * frames).map(|time_base| Self {
            time_base,
            ticks_per_stored_tick: frame_parts / common,
            exact_frame: Some(frame_ticks / common),
            ..stored.clone()
        });
        // A time base that does not fit the core's type keeps the times as stored.
        Ok(exact.unwrap_or(stored))
    }

    /// The time base of the yielded frames.
    pub(crate) fn time_base(&self) -> TimeBase {
        self.time_base
    }

    /// How many frames got a time that was worked out from the frame before.
    pub(crate) fn estimated(&self) -> u64 {
        self.estimated
    }

    /// The time of the first frame of the first pass.
    pub(crate) fn start(&self) -> Option<i64> {
        self.start
    }

    /// The time at which the last frame stops being shown, when the file gives it a duration.
    pub(crate) fn end(&self) -> Option<i64> {
        self.last.and_then(|(_, end)| end)
    }

    /// Starts another pass over the same frames, `length` ticks of [`Self::time_base`] after the
    /// start of the pass before.
    pub(crate) fn repeat_after(&mut self, length: i64) -> Result<(), TimestampProblem> {
        self.shift = self
            .shift
            .checked_add(length)
            .ok_or(TimestampProblem::OutOfRange)?;
        self.first = None;
        self.previous = None;
        Ok(())
    }

    /// The stored time of a frame: its own timestamp, else the one the decoder library works
    /// out, else the end of the frame before. This is the order the ffmpeg program uses.
    fn stored(&mut self, time: StoredTime) -> Result<i64, TimestampProblem> {
        if let Some(stored) = time.pts.or(time.best_effort) {
            return Ok(stored);
        }
        self.estimated += 1;
        let Some((previous, duration)) = self.previous else {
            return Ok(0);
        };
        let duration = Some(duration)
            .filter(|&duration| duration > 0)
            .or(self.stated_duration)
            .ok_or(TimestampProblem::CannotEstimate)?;
        previous
            .checked_add(duration)
            .ok_or(TimestampProblem::OutOfRange)
    }

    /// A span of stream ticks in ticks of [`Self::time_base`], moved to the frame grid when it
    /// is less than one stream tick away from it.
    fn exact(&self, span: i64) -> Option<i64> {
        let plain = span.checked_mul(self.ticks_per_stored_tick)?;
        let Some(frame) = self.exact_frame else {
            return Some(plain);
        };
        // The nearest multiple of the frame duration.
        let frames = plain.checked_add(plain.signum() * (frame / 2))? / frame;
        let on_grid = frames.checked_mul(frame)?;
        if (plain - on_grid).abs() < self.ticks_per_stored_tick {
            Some(on_grid)
        } else {
            Some(plain)
        }
    }

    /// The time of the next frame in ticks of [`Self::time_base`].
    pub(crate) fn stamp(&mut self, time: StoredTime) -> Result<i64, TimestampProblem> {
        let stored = self.stored(time)?;
        let first = *self.first.get_or_insert(stored);
        let out_of_range = TimestampProblem::OutOfRange;
        // Counted from the first frame, so that a video that does not start at 0 keeps its
        // frames on the grid too.
        let origin = first
            .checked_mul(self.ticks_per_stored_tick)
            .and_then(|origin| origin.checked_add(self.shift))
            .ok_or(out_of_range)?;
        let since_first = stored.checked_sub(first).ok_or(out_of_range)?;
        let at = |span: Option<i64>| span.and_then(|span| origin.checked_add(span));
        let on_grid = at(self.exact(since_first)).ok_or(out_of_range)?;
        let rises = self.previous.is_none_or(|(previous, _)| stored > previous);
        let current = match self.last {
            // Two stored times can lie less than one stream tick from the same grid point, one
            // below it and one above. The earlier frame has the grid point, and the later one
            // keeps its stored time, which is after it. A stored time that does not rise gets
            // no such second place and fails the check below.
            Some((previous, _)) if rises && on_grid <= previous => {
                at(since_first.checked_mul(self.ticks_per_stored_tick)).ok_or(out_of_range)?
            }
            _ => on_grid,
        };
        if let Some((previous, _)) = self.last
            && current <= previous
        {
            return Err(TimestampProblem::NotIncreasing { previous, current });
        }
        let end = Some(time.duration)
            .filter(|&duration| duration > 0)
            .and_then(|duration| self.exact(duration))
            .and_then(|duration| current.checked_add(duration));
        self.previous = Some((stored, time.duration));
        self.last = Some((current, end));
        self.start.get_or_insert(current);
        Ok(current)
    }
}

/// A time base of `numerator / denominator` seconds in lowest terms, when both parts fit.
fn time_base_of(numerator: i64, denominator: i64) -> Option<TimeBase> {
    let common = greatest_common_divisor(numerator, denominator);
    TimeBase::new(
        u32::try_from(numerator / common).ok()?,
        u32::try_from(denominator / common).ok()?,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(pts: i64, duration: i64) -> StoredTime {
        StoredTime {
            pts: Some(pts),
            best_effort: Some(pts),
            duration,
        }
    }

    const NO_TIME: StoredTime = StoredTime {
        pts: None,
        best_effort: None,
        duration: 0,
    };

    fn time_base(numerator: u32, denominator: u32) -> TimeBase {
        TimeBase::new(numerator, denominator).unwrap()
    }

    #[test]
    fn millisecond_times_at_30000_over_1001_become_exact() {
        let mut clock = Clock::new((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 30000));
        // What Matroska stores for the first frames: each time rounded to a millisecond.
        let stored = [0, 33, 67, 100, 133, 167, 200, 234, 267];
        let times: Vec<i64> = stored
            .iter()
            .map(|&pts| clock.stamp(at(pts, 33)).unwrap())
            .collect();
        let exact: Vec<i64> = (0..9).map(|frame| frame * 1001).collect();
        assert_eq!(times, exact);
        // The duration of 33 ms is one frame, so the last frame ends where the tenth would start.
        assert_eq!(clock.end(), Some(9 * 1001));
    }

    #[test]
    fn the_second_of_two_stored_times_at_one_grid_point_stays_as_stored() {
        let mut clock = Clock::new((1, 1000), (30000, 1001)).unwrap();
        // 33 ms and 34 ms are both less than a millisecond from 1001/30000 s. A file with a
        // variable frame rate can hold both.
        let times: Vec<i64> = [0, 33, 34, 67]
            .iter()
            .map(|&pts| clock.stamp(at(pts, 0)).unwrap())
            .collect();
        assert_eq!(times, [0, 1001, 1020, 2002]);
    }

    #[test]
    fn a_stored_time_that_does_not_increase_is_still_refused_at_a_taken_grid_point() {
        let mut clock = Clock::new((1, 1000), (30000, 1001)).unwrap();
        clock.stamp(at(0, 0)).unwrap();
        clock.stamp(at(34, 0)).unwrap();
        let not_increasing = Err(TimestampProblem::NotIncreasing {
            previous: 1001,
            current: 1001,
        });
        // The same stored time again, and an earlier one that is near the same grid point.
        assert_eq!(clock.clone().stamp(at(34, 0)), not_increasing);
        assert_eq!(clock.stamp(at(33, 0)), not_increasing);
    }

    #[test]
    fn a_time_one_stream_tick_off_the_grid_stays_as_stored() {
        let mut clock = Clock::new((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(0, 33)), Ok(0));
        // 34 ms is 1,020 ticks, 19 from the grid at 1,001: less than the 30 of one millisecond.
        assert_eq!(clock.stamp(at(34, 33)), Ok(1001));
        // 68 ms is 2,040 ticks, 38 from the grid at 2,002: not less than 30.
        assert_eq!(clock.stamp(at(68, 33)), Ok(2040));
    }

    #[test]
    fn a_time_exactly_one_stream_tick_off_the_grid_stays_as_stored() {
        let mut clock = Clock::new((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        // Frame 30 is at 1,001 ms to the tick. The milliseconds before and after it are one
        // stream tick away, which is the limit itself.
        assert_eq!(clock.stamp(at(1000, 0)), Ok(30_000));
        assert_eq!(clock.stamp(at(1001, 0)), Ok(30_030));
        assert_eq!(clock.stamp(at(1002, 0)), Ok(30_060));
    }

    #[test]
    fn a_video_that_does_not_start_at_zero_is_counted_from_its_first_frame() {
        let mut clock = Clock::new((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(1000, 33)), Ok(30_000));
        assert_eq!(clock.stamp(at(1033, 33)), Ok(31_001));
        assert_eq!(clock.stamp(at(1067, 33)), Ok(32_002));
        assert_eq!(clock.start(), Some(30_000));
    }

    #[test]
    fn a_time_base_that_holds_the_frame_rate_is_kept() {
        let mut clock = Clock::new((1, 30000), (30000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 30000));
        assert_eq!(clock.stamp(at(0, 1001)), Ok(0));
        // Off the grid on purpose: nothing moves a stored time here.
        assert_eq!(clock.stamp(at(1000, 1001)), Ok(1000));
    }

    #[test]
    fn variable_frame_times_stay_as_stored() {
        let mut clock = Clock::new((1, 1000), (25, 1)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 1000));
        let times: Vec<i64> = [0, 40, 120, 160, 400]
            .iter()
            .map(|&pts| clock.stamp(at(pts, 40)).unwrap())
            .collect();
        assert_eq!(times, [0, 40, 120, 160, 400]);
        assert_eq!(clock.end(), Some(440));
        assert_eq!(clock.estimated(), 0);
    }

    #[test]
    fn a_frame_rate_faster_than_two_stream_ticks_per_frame_keeps_the_stored_times() {
        // 1,001/1,500 of a millisecond per frame.
        let mut clock = Clock::new((1, 1000), (1_500_000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 1000));
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        assert_eq!(clock.stamp(at(1, 0)), Ok(1));
        // Exactly two ticks per frame would be a whole number of ticks, so the rates on either
        // side of the limit are used: 1.998 ms per frame keeps the stored times, and 2.002 ms
        // per frame gets the finer time base.
        let clock = Clock::new((1, 1000), (501_000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 1000));
        let clock = Clock::new((1, 1000), (500_000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 500_000));
    }

    #[test]
    fn no_stated_frame_rate_keeps_the_stored_times() {
        let mut clock = Clock::new((1, 90000), (0, 0)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 90000));
        assert_eq!(clock.stamp(at(129_600, 3600)), Ok(129_600));
    }

    #[test]
    fn a_time_base_is_given_in_lowest_terms() {
        let clock = Clock::new((1001, 30000), (30000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1001, 30000));
        let clock = Clock::new((2, 50), (25, 1)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 25));
    }

    #[test]
    fn frames_without_any_time_follow_the_durations() {
        let mut clock = Clock::new((1, 1_200_000), (25, 1)).unwrap();
        let untimed = StoredTime {
            duration: 48_000,
            ..NO_TIME
        };
        assert_eq!(clock.stamp(untimed), Ok(0));
        assert_eq!(clock.stamp(untimed), Ok(48_000));
        assert_eq!(clock.stamp(untimed), Ok(96_000));
        assert_eq!(clock.estimated(), 3);
    }

    #[test]
    fn the_best_effort_time_comes_before_an_estimate() {
        let mut clock = Clock::new((1, 25), (25, 1)).unwrap();
        let best_effort = |time| StoredTime {
            pts: None,
            best_effort: Some(time),
            duration: 1,
        };
        assert_eq!(clock.stamp(best_effort(1)), Ok(1));
        assert_eq!(clock.stamp(at(2, 1)), Ok(2));
        assert_eq!(
            clock.stamp(StoredTime {
                duration: 1,
                ..NO_TIME
            }),
            Ok(3)
        );
        assert_eq!(clock.estimated(), 1);
    }

    #[test]
    fn an_estimate_without_a_duration_uses_the_stated_frame_rate() {
        let mut clock = Clock::new((1, 1000), (25, 1)).unwrap();
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        assert_eq!(clock.stamp(NO_TIME), Ok(40));
    }

    #[test]
    fn an_estimate_with_nothing_to_go_by_is_an_error() {
        let mut clock = Clock::new((1, 1000), (0, 0)).unwrap();
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        assert_eq!(clock.stamp(NO_TIME), Err(TimestampProblem::CannotEstimate));
    }

    #[test]
    fn a_time_that_does_not_rise_is_an_error() {
        let mut clock = Clock::new((1, 1000), (25, 1)).unwrap();
        assert_eq!(clock.stamp(at(40, 40)), Ok(40));
        assert_eq!(
            clock.stamp(at(40, 40)),
            Err(TimestampProblem::NotIncreasing {
                previous: 40,
                current: 40
            })
        );
        assert_eq!(
            clock.stamp(at(39, 40)),
            Err(TimestampProblem::NotIncreasing {
                previous: 40,
                current: 39
            })
        );
        assert_eq!(clock.stamp(at(41, 40)), Ok(41));
    }

    #[test]
    fn negative_times_are_kept_and_reach_the_grid_too() {
        let mut clock = Clock::new((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(-67, 33)), Ok(-2010));
        assert_eq!(clock.stamp(at(-34, 33)), Ok(-2010 + 1001));
        assert_eq!(clock.stamp(at(0, 33)), Ok(-2010 + 2002));
    }

    #[test]
    fn a_second_pass_starts_where_the_first_ended() {
        let mut clock = Clock::new((1, 100), (10, 1)).unwrap();
        for pts in [0, 10, 20] {
            clock.stamp(at(pts, 10)).unwrap();
        }
        let length = clock.end().unwrap() - clock.start().unwrap();
        assert_eq!(length, 30);
        clock.repeat_after(length).unwrap();
        assert_eq!(clock.stamp(at(0, 10)), Ok(30));
        assert_eq!(clock.stamp(at(10, 10)), Ok(40));
        assert_eq!(clock.end(), Some(50));
    }

    #[test]
    fn a_last_frame_without_a_duration_has_no_end() {
        let mut clock = Clock::new((1, 100), (0, 0)).unwrap();
        clock.stamp(at(0, 0)).unwrap();
        assert_eq!(clock.end(), None);
    }

    #[test]
    fn times_beyond_64_bits_are_an_error() {
        let mut clock = Clock::new((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        assert_eq!(
            clock.stamp(at(i64::MAX / 2, 0)),
            Err(TimestampProblem::OutOfRange)
        );
    }

    #[test]
    fn a_time_base_of_zero_is_an_error() {
        assert_eq!(
            Clock::new((0, 1000), (25, 1)).unwrap_err(),
            TimestampProblem::InvalidTimeBase
        );
        assert_eq!(
            Clock::new((1, 0), (25, 1)).unwrap_err(),
            TimestampProblem::InvalidTimeBase
        );
    }
}
