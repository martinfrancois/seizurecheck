//! Gives every frame an exact time.
//!
//! Four things happen here, all in integers. A frame without a timestamp gets one. A container
//! whose time base is too coarse for its frame rate gets a finer time base, in which every frame
//! of a constant-rate video sits at its exact time. A frame whose stored time does not rise goes
//! one frame after the frame before when its decoding time is there, or, for a repeated time,
//! when its decoding time lies between the two, and the frame after a repeated time placed so
//! may take its decoding time too. And a later pass over a looping image is moved behind the
//! pass before. Why:
//! `docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md`,
//! `docs/adr/0169-a-frame-time-that-does-not-rise-takes-its-decoding-time-one-frame-on.md`,
//! `docs/adr/0171-a-repeated-frame-time-shown-for-less-than-one-frame-is-placed-one-frame-on.md`
//! and
//! `docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md`.

use std::time::Duration;

use seizurecheck_core::frame::TimeBase;

use crate::error::TimestampProblem;
use crate::info::Rational;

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
    /// The timestamp the frame before carries itself, when it has one.
    previous_pts: Option<i64>,
    /// The time of the frame before and the end of its duration, when known.
    last: Option<(i64, Option<i64>)>,
    /// The time of the first frame of the first pass.
    start: Option<i64>,
    estimated: u64,
    /// How the frame before got its decoding time, when it did: this frame must then follow one
    /// frame later, or take its decoding time too after a repeat.
    placed_last: Option<Placement>,
    placed: Option<Placed>,
}

/// Why a frame got its decoding time instead of its stored time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placement {
    /// It repeats the timestamp of the frame before.
    Repeat,
    /// Its stored time steps back.
    StepBack,
    /// It follows a placed repeat and stores the time that repeat was placed at, or an earlier
    /// one.
    AfterARepeat,
}

/// The frames that got their decoding time because their stored time did not rise, with the
/// times of the first and the last in ticks of the clock's time base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub(crate) count: u64,
    pub(crate) first: i64,
    pub(crate) last: i64,
}

pub(crate) fn greatest_common_divisor(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Clock {
    /// A clock for a stream with this time base in seconds per tick and this stated frame rate
    /// in frames per second. It divides by both parts of each, and relies on `Rational::new`,
    /// which gives a fraction only when both parts are above zero.
    pub(crate) fn new(
        time_base: Option<Rational>,
        frame_rate: Option<Rational>,
    ) -> Result<Self, TimestampProblem> {
        let time_base = time_base.ok_or(TimestampProblem::InvalidTimeBase)?;
        let (seconds, ticks) = (
            i64::from(time_base.numerator),
            i64::from(time_base.denominator),
        );
        let stored = Self {
            time_base: time_base_of(seconds, ticks).ok_or(TimestampProblem::InvalidTimeBase)?,
            ticks_per_stored_tick: 1,
            exact_frame: None,
            stated_duration: None,
            shift: 0,
            first: None,
            previous: None,
            previous_pts: None,
            last: None,
            start: None,
            estimated: 0,
            placed_last: None,
            placed: None,
        };
        let Some(frame_rate) = frame_rate else {
            return Ok(stored);
        };
        let (frames, per_seconds) = (
            i64::from(frame_rate.numerator),
            i64::from(frame_rate.denominator),
        );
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

    /// How many ticks of [`Self::time_base`] one tick of the stream lasts.
    pub(crate) fn stored_tick(&self) -> i64 {
        self.ticks_per_stored_tick
    }

    /// Approximate duration of one frame in stream ticks, used for replay seek backoff.
    pub(crate) fn frame_stored_ticks(&self) -> i64 {
        if let Some(duration) = self.stated_duration {
            return duration.max(1);
        }
        if let Some(exact) = self.exact_frame {
            return (exact / self.ticks_per_stored_tick.max(1)).max(1);
        }
        1
    }

    /// A duration in ticks of [`Self::time_base`], rounded up.
    pub(crate) fn ticks(&self, duration: Duration) -> Option<i64> {
        const NANOSECONDS_PER_SECOND: u128 = 1_000_000_000;
        let divisor = u128::from(self.time_base.numerator()) * NANOSECONDS_PER_SECOND;
        let ticks =
            (duration.as_nanos() * u128::from(self.time_base.denominator())).div_ceil(divisor);
        i64::try_from(ticks).ok()
    }

    /// How many frames got a time that was worked out from the frame before.
    pub(crate) fn estimated(&self) -> u64 {
        self.estimated
    }

    /// The frames that got their decoding time because their stored time did not rise.
    pub(crate) fn placed(&self) -> Option<Placed> {
        self.placed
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
        self.previous_pts = None;
        // The next pass starts where the loop says, not one frame after a placed frame.
        self.placed_last = None;
        Ok(())
    }

    /// Clears per-frame predecessor state after a replay seek while keeping the stream's
    /// grid origin (`first`) and time base intact.
    pub(crate) fn reset_after_seek(&mut self) {
        self.previous = None;
        self.previous_pts = None;
        self.last = None;
        self.placed_last = None;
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

    /// The time of a stored time in ticks of [`Self::time_base`], moved onto the frame grid as
    /// [`Self::exact`] says. Counted from the first frame of the pass, so that a video that does
    /// not start at 0 keeps its frames on the grid too.
    fn on_grid(&self, stored: i64, first: i64) -> Option<i64> {
        self.origin(first)?
            .checked_add(self.exact(stored.checked_sub(first)?)?)
    }

    /// The time of the first frame of the pass in ticks of [`Self::time_base`].
    fn origin(&self, first: i64) -> Option<i64> {
        first
            .checked_mul(self.ticks_per_stored_tick)?
            .checked_add(self.shift)
    }

    /// One frame of the stated frame rate in ticks of [`Self::time_base`], when it is a whole
    /// number of them.
    fn frame(&self) -> Option<i64> {
        self.exact_frame.or(self.stated_duration)
    }

    /// Whether a frame whose stored time does not rise goes to `slot`, one frame after the frame
    /// before at `previous`, by the decoding time FFmpeg gives it: when that is exactly at `slot`,
    /// or when the frame `repeats` the timestamp of the frame before and the decoding time lies
    /// between the two. The frame after it must then carry `slot` plus one frame as its own
    /// time. Why:
    /// docs/adr/0171-a-repeated-frame-time-shown-for-less-than-one-frame-is-placed-one-frame-on.md
    fn fits(&self, decoded: i64, first: i64, previous: i64, slot: i64, repeats: bool) -> bool {
        self.on_grid(decoded, first)
            .is_some_and(|at| at == slot || (repeats && previous < at && at < slot))
    }

    /// The time of the next frame in ticks of [`Self::time_base`].
    pub(crate) fn stamp(&mut self, time: StoredTime) -> Result<i64, TimestampProblem> {
        let mut stored = self.stored(time)?;
        let first = *self.first.get_or_insert(stored);
        let out_of_range = TimestampProblem::OutOfRange;
        let on_grid = self.on_grid(stored, first).ok_or(out_of_range)?;
        let rises = self.previous.is_none_or(|(previous, _)| stored > previous);
        let mut current = match self.last {
            // Two stored times can lie less than one stream tick from the same grid point, one
            // below it and one above. The earlier frame has the grid point, and the later one
            // keeps its stored time, which is after it. A stored time that does not rise gets
            // no such second place and fails the check below.
            Some((previous, _)) if rises && on_grid <= previous => stored
                .checked_sub(first)
                .and_then(|span| span.checked_mul(self.ticks_per_stored_tick))
                .and_then(|span| self.origin(first)?.checked_add(span))
                .ok_or(out_of_range)?,
            _ => on_grid,
        };
        // One frame duration after the frame before, when the file states a frame rate that the
        // time base holds.
        let next_slot = self
            .last
            .zip(self.frame())
            .and_then(|((previous, _), frame)| previous.checked_add(frame));
        // The frame after a placed one must carry the next frame time itself: placed frames in a
        // row mean that the stored and the decoding times disagree for more than one frame. After
        // a placed repeat, a frame that stores the repeat's place or an earlier time may take its
        // decoding time too, and the frame after it must then carry the next frame time. Why:
        // docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md
        let after_placed = self.placed_last.zip(self.last);
        if let Some((placement, (placed, _))) = after_placed {
            // A time worked out from the placed frame or by FFmpeg confirms nothing.
            if time.pts.is_none() {
                return Err(TimestampProblem::NoTimestampAfterAPlacedFrame { placed });
            }
            let may_follow = placement == Placement::Repeat && current <= placed;
            if Some(current) != next_slot && !may_follow {
                return Err(TimestampProblem::NotOneFrameAfterAPlacedFrame { placed, current });
            }
        }
        let mut placement = None;
        if let Some((previous, _)) = self.last
            && current <= previous
        {
            // Both timestamps are the file's own: a time FFmpeg or the clock worked out for the
            // frame before is no repeat that the file stores. The frame after a placed repeat
            // takes only a decoding time exactly one frame on, whatever it stores.
            let repeats =
                time.pts.is_some() && time.pts == self.previous_pts && after_placed.is_none();
            let decoded = time.best_effort.filter(|&decoded| decoded != stored);
            match decoded.zip(next_slot) {
                Some((decoded, slot)) if self.fits(decoded, first, previous, slot, repeats) => {
                    (stored, current) = (decoded, slot);
                    placement = Some(match after_placed {
                        Some(_) => Placement::AfterARepeat,
                        None if repeats => Placement::Repeat,
                        None => Placement::StepBack,
                    });
                }
                _ if after_placed.is_some() => {
                    return Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                        placed: previous,
                        current,
                    });
                }
                _ => return Err(TimestampProblem::NotIncreasing { previous, current }),
            }
        }
        if placement.is_some() {
            self.placed = Some(self.placed.map_or(
                Placed {
                    count: 1,
                    first: current,
                    last: current,
                },
                |before| Placed {
                    count: before.count + 1,
                    last: current,
                    ..before
                },
            ));
        }
        self.placed_last = placement;
        let end = Some(time.duration)
            .filter(|&duration| duration > 0)
            .and_then(|duration| self.exact(duration))
            .and_then(|duration| current.checked_add(duration));
        self.previous = Some((stored, time.duration));
        self.previous_pts = time.pts;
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

    /// A clock for a time base and a frame rate as FFmpeg gives them, with a 0 for a value the
    /// file does not state.
    fn clock_at(time_base: (i32, i32), frame_rate: (i32, i32)) -> Result<Clock, TimestampProblem> {
        Clock::new(Rational::new(time_base), Rational::new(frame_rate))
    }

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
        let mut clock = clock_at((1, 1000), (30000, 1001)).unwrap();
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
        let mut clock = clock_at((1, 1000), (30000, 1001)).unwrap();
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
        let mut clock = clock_at((1, 1000), (30000, 1001)).unwrap();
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
        let mut clock = clock_at((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(0, 33)), Ok(0));
        // 34 ms is 1,020 ticks, 19 from the grid at 1,001: less than the 30 of one millisecond.
        assert_eq!(clock.stamp(at(34, 33)), Ok(1001));
        // 68 ms is 2,040 ticks, 38 from the grid at 2,002: not less than 30.
        assert_eq!(clock.stamp(at(68, 33)), Ok(2040));
    }

    #[test]
    fn a_time_exactly_one_stream_tick_off_the_grid_stays_as_stored() {
        let mut clock = clock_at((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        // Frame 30 is at 1,001 ms to the tick. The milliseconds before and after it are one
        // stream tick away, which is the limit itself.
        assert_eq!(clock.stamp(at(1000, 0)), Ok(30_000));
        assert_eq!(clock.stamp(at(1001, 0)), Ok(30_030));
        assert_eq!(clock.stamp(at(1002, 0)), Ok(30_060));
    }

    #[test]
    fn a_video_that_does_not_start_at_zero_is_counted_from_its_first_frame() {
        let mut clock = clock_at((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(1000, 33)), Ok(30_000));
        assert_eq!(clock.stamp(at(1033, 33)), Ok(31_001));
        assert_eq!(clock.stamp(at(1067, 33)), Ok(32_002));
        assert_eq!(clock.start(), Some(30_000));
    }

    #[test]
    fn a_time_base_that_holds_the_frame_rate_is_kept() {
        let mut clock = clock_at((1, 30000), (30000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 30000));
        assert_eq!(clock.stamp(at(0, 1001)), Ok(0));
        // Off the grid on purpose: nothing moves a stored time here.
        assert_eq!(clock.stamp(at(1000, 1001)), Ok(1000));
    }

    #[test]
    fn variable_frame_times_stay_as_stored() {
        let mut clock = clock_at((1, 1000), (25, 1)).unwrap();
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
        let mut clock = clock_at((1, 1000), (1_500_000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 1000));
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        assert_eq!(clock.stamp(at(1, 0)), Ok(1));
        // Exactly two ticks per frame would be a whole number of ticks, so the rates on either
        // side of the limit are used: 1.998 ms per frame keeps the stored times, and 2.002 ms
        // per frame gets the finer time base.
        let clock = clock_at((1, 1000), (501_000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 1000));
        let clock = clock_at((1, 1000), (500_000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 500_000));
    }

    #[test]
    fn no_stated_frame_rate_keeps_the_stored_times() {
        let mut clock = clock_at((1, 90000), (0, 0)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 90000));
        assert_eq!(clock.stamp(at(129_600, 3600)), Ok(129_600));
    }

    #[test]
    fn a_time_base_is_given_in_lowest_terms() {
        let clock = clock_at((1001, 30000), (30000, 1001)).unwrap();
        assert_eq!(clock.time_base(), time_base(1001, 30000));
        let clock = clock_at((2, 50), (25, 1)).unwrap();
        assert_eq!(clock.time_base(), time_base(1, 25));
    }

    #[test]
    fn frames_without_any_time_follow_the_durations() {
        let mut clock = clock_at((1, 1_200_000), (25, 1)).unwrap();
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
        let mut clock = clock_at((1, 25), (25, 1)).unwrap();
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
        let mut clock = clock_at((1, 1000), (25, 1)).unwrap();
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        assert_eq!(clock.stamp(NO_TIME), Ok(40));
    }

    #[test]
    fn an_estimate_with_nothing_to_go_by_is_an_error() {
        let mut clock = clock_at((1, 1000), (0, 0)).unwrap();
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        assert_eq!(clock.stamp(NO_TIME), Err(TimestampProblem::CannotEstimate));
    }

    #[test]
    fn a_time_that_does_not_rise_is_an_error() {
        let mut clock = clock_at((1, 1000), (25, 1)).unwrap();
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
        let mut clock = clock_at((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(-67, 33)), Ok(-2010));
        assert_eq!(clock.stamp(at(-34, 33)), Ok(-2010 + 1001));
        assert_eq!(clock.stamp(at(0, 33)), Ok(-2010 + 2002));
    }

    #[test]
    fn a_second_pass_starts_where_the_first_ended() {
        let mut clock = clock_at((1, 100), (10, 1)).unwrap();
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
        let mut clock = clock_at((1, 100), (0, 0)).unwrap();
        clock.stamp(at(0, 0)).unwrap();
        assert_eq!(clock.end(), None);
    }

    #[test]
    fn times_beyond_64_bits_are_an_error() {
        let mut clock = clock_at((1, 1000), (30000, 1001)).unwrap();
        assert_eq!(clock.stamp(at(0, 0)), Ok(0));
        assert_eq!(
            clock.stamp(at(i64::MAX / 2, 0)),
            Err(TimestampProblem::OutOfRange)
        );
    }

    /// A frame whose stored time and decoding time differ.
    fn decoded_at(pts: i64, best_effort: i64) -> StoredTime {
        StoredTime {
            pts: Some(pts),
            best_effort: Some(best_effort),
            duration: 3600,
        }
    }

    /// A clock for 25 frames per second in ticks of 1/90,000 s, 3,600 ticks per frame, after
    /// three frames at 0, 3,600 and 7,200.
    fn after_three_frames() -> Clock {
        let mut clock = clock_at((1, 90_000), (25, 1)).unwrap();
        for pts in [0, 3600, 7200] {
            clock.stamp(decoded_at(pts, pts)).unwrap();
        }
        clock
    }

    #[test]
    fn a_repeated_time_takes_a_decoding_time_one_frame_later() {
        let mut clock = after_three_frames();
        assert_eq!(clock.stamp(decoded_at(7200, 10_800)), Ok(10_800));
        assert_eq!(clock.stamp(decoded_at(14_400, 14_400)), Ok(14_400));
        assert_eq!(
            clock.placed(),
            Some(Placed {
                count: 1,
                first: 10_800,
                last: 10_800
            })
        );
    }

    #[test]
    fn a_time_that_steps_back_takes_a_decoding_time_one_frame_later() {
        // The shape of an MP4 file made from HLS segments: the frame after a key frame in the
        // decoding order carries the key frame's time, here 0, and is shown four frames later.
        let mut clock = after_three_frames();
        assert_eq!(clock.stamp(decoded_at(0, 10_800)), Ok(10_800));
        assert_eq!(clock.stamp(decoded_at(14_400, 14_400)), Ok(14_400));
        assert_eq!(clock.stamp(decoded_at(3600, 18_000)), Ok(18_000));
        assert_eq!(clock.stamp(decoded_at(21_600, 21_600)), Ok(21_600));
        assert_eq!(
            clock.placed(),
            Some(Placed {
                count: 2,
                first: 10_800,
                last: 18_000
            })
        );
        assert_eq!(clock.estimated(), 0);
    }

    #[test]
    fn three_frames_in_a_row_that_need_their_decoding_time_are_an_error() {
        // The stored and the decoding times then disagree for more than two frames, as they do
        // when each frame from some point on carries the time of the frame before.
        let mut clock = after_three_frames();
        assert_eq!(clock.stamp(decoded_at(7200, 10_800)), Ok(10_800));
        assert_eq!(clock.stamp(decoded_at(10_800, 14_400)), Ok(14_400));
        assert_eq!(
            clock.stamp(decoded_at(14_400, 18_000)),
            Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                placed: 14_400,
                current: 14_400
            })
        );
    }

    #[test]
    fn a_frame_after_a_placed_step_back_must_carry_the_next_frame_time() {
        // Only a placed repeat is followed by a frame that may take its decoding time too.
        let mut clock = after_three_frames();
        assert_eq!(clock.stamp(decoded_at(0, 10_800)), Ok(10_800));
        assert_eq!(
            clock.stamp(decoded_at(10_800, 14_400)),
            Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                placed: 10_800,
                current: 10_800
            })
        );
    }

    #[test]
    fn a_frame_after_a_placed_repeat_that_stores_its_place_takes_its_decoding_time() {
        // A repeat with a decoding time one tick on (ADR 0171) and one exactly one frame on (ADR
        // 0169), each followed by a frame that stores the place the repeat got or an earlier time.
        for (repeat, early) in [(7201, 10_800), (10_800, 10_800), (7201, 7200), (7201, 0)] {
            let mut clock = after_three_frames();
            assert_eq!(clock.stamp(decoded_at(7200, repeat)), Ok(10_800));
            assert_eq!(
                clock.stamp(decoded_at(early, 14_400)),
                Ok(14_400),
                "{repeat} {early}"
            );
            assert_eq!(clock.stamp(decoded_at(18_000, 18_000)), Ok(18_000));
            assert_eq!(
                clock.placed(),
                Some(Placed {
                    count: 2,
                    first: 10_800,
                    last: 14_400
                })
            );
        }
    }

    #[test]
    fn a_frame_after_a_placed_repeat_takes_only_a_decoding_time_exactly_one_frame_later() {
        let placed = || {
            let mut clock = after_three_frames();
            clock.stamp(decoded_at(7200, 7201)).unwrap();
            clock
        };
        for best_effort in [10_800, 10_801, 14_399, 14_401, 18_000] {
            assert_eq!(
                placed().stamp(decoded_at(10_800, best_effort)),
                Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                    placed: 10_800,
                    current: 10_800
                }),
                "{best_effort}"
            );
        }
        // A frame that repeats the time the placed repeat stores gets no range either.
        assert_eq!(
            placed().stamp(decoded_at(7200, 10_801)),
            Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                placed: 10_800,
                current: 7200
            })
        );
        // One tick after the place is a time that rises, and it is not the next frame time.
        assert_eq!(
            placed().stamp(decoded_at(10_801, 14_400)),
            Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                placed: 10_800,
                current: 10_801
            })
        );
        let without = StoredTime {
            pts: Some(10_800),
            best_effort: None,
            duration: 3600,
        };
        assert_eq!(
            placed().stamp(without),
            Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                placed: 10_800,
                current: 10_800
            })
        );
    }

    #[test]
    fn a_frame_after_a_placed_repeat_just_after_its_place_on_a_coarse_grid_stays_an_error() {
        // Milliseconds at 30,000/1,001 frames per second. The repeat keeps its decoding time of
        // 68 ms as its stored time. 101 ms rises past it and is 27 ticks of 1/30,000 s after the
        // place 3,003, less than one millisecond, so it keeps its stored time 3,030: after the
        // place, and not one frame on.
        let mut clock = clock_at((1, 1000), (30_000, 1001)).unwrap();
        for pts in [0, 34, 67] {
            clock.stamp(decoded_at(pts, pts)).unwrap();
        }
        assert_eq!(clock.stamp(decoded_at(67, 68)), Ok(3003));
        assert_eq!(
            clock.stamp(decoded_at(101, 133)),
            Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                placed: 3003,
                current: 3030
            })
        );
    }

    #[test]
    fn the_frame_after_two_placed_frames_must_carry_the_next_frame_time_itself() {
        let placed = || {
            let mut clock = after_three_frames();
            clock.stamp(decoded_at(7200, 7201)).unwrap();
            clock.stamp(decoded_at(10_800, 14_400)).unwrap();
            clock
        };
        for next in [17_999, 18_001, 21_600] {
            assert_eq!(
                placed().stamp(decoded_at(next, next)),
                Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                    placed: 14_400,
                    current: next
                }),
                "{next}"
            );
        }
        assert_eq!(
            placed().stamp(StoredTime {
                pts: None,
                best_effort: Some(18_000),
                duration: 3600,
            }),
            Err(TimestampProblem::NoTimestampAfterAPlacedFrame { placed: 14_400 })
        );
    }

    #[test]
    fn a_frame_after_a_placed_repeat_at_the_start_and_twice_in_a_row() {
        // The repeat at the second frame of the file, and again right after the frame that
        // confirms the first two placed frames.
        let mut clock = clock_at((1, 90_000), (25, 1)).unwrap();
        let times: Vec<i64> = [
            (0, 0),
            (0, 1),
            (3600, 7200),
            (10_800, 10_800),
            (10_800, 10_801),
            (14_400, 18_000),
            (21_600, 21_600),
        ]
        .into_iter()
        .map(|(pts, best_effort)| clock.stamp(decoded_at(pts, best_effort)).unwrap())
        .collect();
        assert_eq!(times, [0, 3600, 7200, 10_800, 14_400, 18_000, 21_600]);
        assert_eq!(
            clock.placed(),
            Some(Placed {
                count: 4,
                first: 3600,
                last: 18_000
            })
        );
    }

    #[test]
    fn a_frame_placed_after_a_placed_repeat_as_the_last_frame_keeps_its_place() {
        let mut clock = after_three_frames();
        clock.stamp(decoded_at(7200, 7201)).unwrap();
        assert_eq!(clock.stamp(decoded_at(10_800, 14_400)), Ok(14_400));
        assert_eq!(clock.end(), Some(18_000));
    }

    /// A placed repeat and the frame after it at one clock, in ticks of the stream.
    struct RepeatAndNext {
        time_base: (i32, i32),
        frame_rate: (i32, i32),
        /// Three frames one frame apart.
        stored: [i64; 3],
        /// The decoding time of the repeat of the third frame.
        repeat: i64,
        /// The stored time of the frame after the repeat.
        early_stored: i64,
        /// The decoding time of the frame after the repeat.
        early_decoded: i64,
        /// The stored time of the frame after that.
        next: i64,
        /// The times the clock gives the six frames.
        expected: [i64; 6],
    }

    #[test]
    fn a_frame_after_a_placed_repeat_at_other_frame_rates_and_time_bases() {
        // In milliseconds at 30,000/1,001 frames per second, 100 ms and 133 ms reach the grid
        // points 3,003 and 4,004 of 1/30,000 s.
        let cases = [
            RepeatAndNext {
                time_base: (1, 90_000),
                frame_rate: (30_000, 1001),
                stored: [0, 3003, 6006],
                repeat: 6007,
                early_stored: 9009,
                early_decoded: 12_012,
                next: 15_015,
                expected: [0, 3003, 6006, 9009, 12_012, 15_015],
            },
            RepeatAndNext {
                time_base: (1, 12_800),
                frame_rate: (25, 1),
                stored: [0, 512, 1024],
                repeat: 1025,
                early_stored: 1536,
                early_decoded: 2048,
                next: 2560,
                expected: [0, 512, 1024, 1536, 2048, 2560],
            },
            RepeatAndNext {
                time_base: (1, 1000),
                frame_rate: (30_000, 1001),
                stored: [0, 33, 67],
                repeat: 68,
                early_stored: 100,
                early_decoded: 133,
                next: 167,
                expected: [0, 1001, 2002, 3003, 4004, 5005],
            },
        ];
        for case in cases {
            let [first, second, third] = case.stored;
            let mut clock = clock_at(case.time_base, case.frame_rate).unwrap();
            let times: Vec<i64> = [
                decoded_at(first, first),
                decoded_at(second, second),
                decoded_at(third, third),
                decoded_at(third, case.repeat),
                decoded_at(case.early_stored, case.early_decoded),
                decoded_at(case.next, case.next),
            ]
            .into_iter()
            .map(|time| clock.stamp(time).unwrap())
            .collect();
            assert_eq!(times, case.expected, "{:?}", case.time_base);
            assert_eq!(clock.placed().map(|placed| placed.count), Some(2));
        }
    }

    #[test]
    fn a_time_that_steps_back_takes_only_a_decoding_time_exactly_one_frame_later() {
        // One tick early is the time a remuxer gives a decoding time it had to move on by one
        // tick. A stored time one tick before the frame before is a step back, not a repeat.
        let clock = after_three_frames();
        for (stored, best_effort) in [(3600, 7201), (3600, 10_799), (3600, 10_801), (7199, 7201)] {
            assert_eq!(
                clock.clone().stamp(decoded_at(stored, best_effort)),
                Err(TimestampProblem::NotIncreasing {
                    previous: 7200,
                    current: stored
                }),
                "{stored} {best_effort}"
            );
        }
        // 66 and 67 ms both land on the grid point 2,002 at 30,000/1,001 frames per second, and
        // 66 ms is still a step back.
        let mut clock = clock_at((1, 1000), (30_000, 1001)).unwrap();
        for pts in [0, 33, 67] {
            clock.stamp(decoded_at(pts, pts)).unwrap();
        }
        assert_eq!(
            clock.stamp(decoded_at(66, 68)),
            Err(TimestampProblem::NotIncreasing {
                previous: 2002,
                current: 2002
            })
        );
    }

    #[test]
    fn a_repeated_time_with_a_decoding_time_one_tick_past_one_frame_later_stays_an_error() {
        assert_eq!(
            after_three_frames().stamp(decoded_at(7200, 10_801)),
            Err(TimestampProblem::NotIncreasing {
                previous: 7200,
                current: 7200
            })
        );
    }

    #[test]
    fn a_repeat_of_a_time_the_frame_before_does_not_store_places_nothing() {
        // The frame before has no timestamp of its own: FFmpeg or the clock worked its time out,
        // so the file stores no repeat.
        for before in [Some(7200), None] {
            let mut clock = clock_at((1, 90_000), (25, 1)).unwrap();
            for pts in [0, 3600] {
                clock.stamp(decoded_at(pts, pts)).unwrap();
            }
            let untimed = StoredTime {
                pts: None,
                best_effort: before,
                duration: 3600,
            };
            assert_eq!(clock.stamp(untimed), Ok(7200));
            assert_eq!(
                clock.stamp(decoded_at(7200, 7201)),
                Err(TimestampProblem::NotIncreasing {
                    previous: 7200,
                    current: 7200
                }),
                "{before:?}"
            );
        }
    }

    #[test]
    fn a_repeated_time_with_a_decoding_time_less_than_one_frame_later_is_placed_one_frame_on() {
        // The frame before is shown for less than one frame by its decoding times. Like the
        // exact repeat, the frame is analysed one frame after the frame before, and the frame
        // after it must be two frames after the frame before.
        for best_effort in [7201, 10_799] {
            let mut clock = after_three_frames();
            assert_eq!(
                clock.stamp(decoded_at(7200, best_effort)),
                Ok(10_800),
                "{best_effort}"
            );
            assert_eq!(clock.stamp(decoded_at(14_400, 14_400)), Ok(14_400));
            assert_eq!(
                clock.placed(),
                Some(Placed {
                    count: 1,
                    first: 10_800,
                    last: 10_800
                })
            );
        }
    }

    #[test]
    fn a_repeated_time_whose_decoding_time_is_not_after_the_frame_before_stays_an_error() {
        let clock = after_three_frames();
        for best_effort in [7199, 7200] {
            assert_eq!(
                clock.clone().stamp(decoded_at(7200, best_effort)),
                Err(TimestampProblem::NotIncreasing {
                    previous: 7200,
                    current: 7200
                }),
                "{best_effort}"
            );
        }
    }

    #[test]
    fn the_frame_after_a_near_repeat_must_be_two_frames_after_the_frame_before() {
        let placed = || {
            let mut clock = after_three_frames();
            clock.stamp(decoded_at(7200, 7201)).unwrap();
            clock
        };
        for next in [14_399, 14_401, 18_000] {
            assert_eq!(
                placed().stamp(decoded_at(next, next)),
                Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                    placed: 10_800,
                    current: next
                }),
                "{next}"
            );
        }
        assert_eq!(
            placed().stamp(StoredTime {
                pts: None,
                best_effort: Some(14_400),
                duration: 3600,
            }),
            Err(TimestampProblem::NoTimestampAfterAPlacedFrame { placed: 10_800 })
        );
    }

    /// The near repeat at one clock, in ticks of the stream.
    struct NearRepeat {
        time_base: (i32, i32),
        frame_rate: (i32, i32),
        /// Three frames one frame apart, then the frame after the repeat of the third.
        stored: [i64; 4],
        /// One stream tick after the third frame, and the last before one frame after it.
        best_efforts: [i64; 2],
        /// The times the clock gives the five frames.
        expected: [i64; 5],
    }

    #[test]
    fn a_near_repeat_at_other_frame_rates_and_time_bases() {
        // In milliseconds at 30,000/1,001 frames per second the times reach the finer grid of
        // 1/30,000 s: 99 ms is 2,970 ticks, 33 from the grid point at 3,003, so it stays off it.
        let cases = [
            NearRepeat {
                time_base: (1, 90_000),
                frame_rate: (30_000, 1001),
                stored: [0, 3003, 6006, 12_012],
                best_efforts: [6007, 9008],
                expected: [0, 3003, 6006, 9009, 12_012],
            },
            NearRepeat {
                time_base: (1, 12_800),
                frame_rate: (25, 1),
                stored: [0, 512, 1024, 2048],
                best_efforts: [1025, 1535],
                expected: [0, 512, 1024, 1536, 2048],
            },
            NearRepeat {
                time_base: (1, 1000),
                frame_rate: (30_000, 1001),
                stored: [0, 33, 67, 133],
                best_efforts: [68, 99],
                expected: [0, 1001, 2002, 3003, 4004],
            },
        ];
        for case in cases {
            let [first, second, third, next] = case.stored;
            for best_effort in case.best_efforts {
                let mut clock = clock_at(case.time_base, case.frame_rate).unwrap();
                let times: Vec<i64> = [
                    decoded_at(first, first),
                    decoded_at(second, second),
                    decoded_at(third, third),
                    decoded_at(third, best_effort),
                    decoded_at(next, next),
                ]
                .into_iter()
                .map(|time| clock.stamp(time).unwrap())
                .collect();
                assert_eq!(times, case.expected, "{:?} {best_effort}", case.time_base);
                assert_eq!(clock.placed().map(|placed| placed.count), Some(1));
            }
        }
    }

    #[test]
    fn the_frame_after_a_placed_one_must_be_one_frame_later() {
        let placed = || {
            let mut clock = after_three_frames();
            clock.stamp(decoded_at(0, 10_800)).unwrap();
            clock
        };
        assert_eq!(placed().stamp(decoded_at(14_400, 14_400)), Ok(14_400));
        for next in [14_399, 14_401, 18_000] {
            assert_eq!(
                placed().stamp(decoded_at(next, next)),
                Err(TimestampProblem::NotOneFrameAfterAPlacedFrame {
                    placed: 10_800,
                    current: next
                }),
                "{next}"
            );
        }
    }

    #[test]
    fn the_frame_after_a_placed_one_needs_a_timestamp_of_its_own() {
        // A time worked out from the placed frame's duration would agree with the place by
        // construction.
        let mut clock = after_three_frames();
        clock.stamp(decoded_at(0, 10_800)).unwrap();
        for best_effort in [None, Some(14_400)] {
            assert_eq!(
                clock.clone().stamp(StoredTime {
                    pts: None,
                    best_effort,
                    duration: 3600,
                }),
                Err(TimestampProblem::NoTimestampAfterAPlacedFrame { placed: 10_800 }),
                "{best_effort:?}"
            );
        }
        assert!(
            TimestampProblem::NoTimestampAfterAPlacedFrame { placed: 10_800 }
                .to_string()
                .contains(
                    "placed at 10800 ticks by its decoding time, and this frame has no \
                           timestamp of its own"
                ),
        );
    }

    #[test]
    fn a_gap_is_kept_as_stored() {
        // A player holds the frame before until the next one starts, and so does the analysis.
        let mut clock = after_three_frames();
        assert_eq!(clock.stamp(decoded_at(18_000, 18_000)), Ok(18_000));
        assert_eq!(clock.stamp(decoded_at(18_001, 18_001)), Ok(18_001));
        assert_eq!(clock.placed(), None);
    }

    #[test]
    fn a_repeated_time_without_a_stated_frame_rate_stays_an_error() {
        let mut clock = clock_at((1, 90_000), (0, 0)).unwrap();
        clock.stamp(decoded_at(0, 0)).unwrap();
        clock.stamp(decoded_at(3600, 3600)).unwrap();
        assert_eq!(
            clock.stamp(decoded_at(3600, 7200)),
            Err(TimestampProblem::NotIncreasing {
                previous: 3600,
                current: 3600
            })
        );
    }

    #[test]
    fn a_repeated_time_without_a_decoding_time_stays_an_error() {
        let mut clock = after_three_frames();
        let without = StoredTime {
            pts: Some(7200),
            best_effort: None,
            duration: 3600,
        };
        assert_eq!(
            clock.stamp(without),
            Err(TimestampProblem::NotIncreasing {
                previous: 7200,
                current: 7200
            })
        );
    }

    #[test]
    fn a_frame_placed_on_the_finer_grid_of_a_coarse_time_base() {
        // Milliseconds at 30,000/1,001 frames per second: 67 ms is less than one millisecond
        // from frame 2 at 2,002 ticks of 1/30,000 s.
        let mut clock = clock_at((1, 1000), (30000, 1001)).unwrap();
        clock.stamp(decoded_at(0, 0)).unwrap();
        clock.stamp(decoded_at(33, 33)).unwrap();
        assert_eq!(clock.stamp(decoded_at(33, 67)), Ok(2002));
        assert_eq!(clock.stamp(decoded_at(100, 100)), Ok(3003));
        assert_eq!(clock.placed().map(|placed| placed.count), Some(1));
    }

    #[test]
    fn a_placed_last_frame_keeps_its_place() {
        let mut clock = after_three_frames();
        assert_eq!(clock.stamp(decoded_at(0, 10_800)), Ok(10_800));
        assert_eq!(clock.end(), Some(14_400));
    }

    #[test]
    fn a_duration_in_ticks_is_rounded_up() {
        let clock = clock_at((1, 1000), (0, 0)).unwrap();
        assert_eq!(clock.ticks(Duration::from_millis(5)), Some(5));
        assert_eq!(clock.ticks(Duration::from_micros(5_001)), Some(6));
        assert_eq!(clock.ticks(Duration::MAX), None);
    }

    #[test]
    fn a_time_base_of_zero_is_an_error() {
        assert_eq!(
            clock_at((0, 1000), (25, 1)).unwrap_err(),
            TimestampProblem::InvalidTimeBase
        );
        assert_eq!(
            clock_at((1, 0), (25, 1)).unwrap_err(),
            TimestampProblem::InvalidTimeBase
        );
    }
}
