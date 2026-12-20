//! Frame times: turns exact timestamps into frame numbers and answers which
//! frames lie within a span of time before the newest one.
//!
//! The per-pixel stages store frame numbers, never timestamps. Timestamps
//! rise from frame to frame, so "this run started less than one second ago"
//! is "this run's frame number is at least the number of the oldest frame
//! less than one second old", and the clock works that number out once per
//! frame.

use std::collections::VecDeque;

use crate::frame::{TimeBase, Timestamp};
use crate::rule_set::Interval;

/// The number of a frame in the order the frames arrived, from 1. A run ring
/// keeps 0 for "no run".
pub(crate) type FrameNumber = u32;

/// The number of the first frame.
pub(crate) const FIRST_FRAME_NUMBER: FrameNumber = 1;

/// The highest frame number a run can store next to its direction and the
/// mark of a run that started after a pause, 2^30 - 1: more than 99 days at
/// 120 frames per second. A later frame ends the analysis with
/// [`ClockError::TooManyFrames`], see
/// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
pub(crate) const LAST_FRAME_NUMBER: FrameNumber = u32::MAX >> 2;

/// Whether a frame exactly as old as a span is inside the span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    /// "At most this old": the lookback and the merge interval.
    Inside,
    /// "Less than this old": the counting window, which is half open.
    Outside,
}

/// Why the clock refused a timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClockError {
    /// The time base differs from the one of the first frame.
    TimeBaseChanged,
    /// The timestamp is not after the one of the frame before.
    NotIncreasing,
    /// More frames than a run ring can number.
    TooManyFrames,
}

/// The timestamps of the newest frames.
#[derive(Clone, Debug)]
pub(crate) struct Clock {
    time_base: Option<TimeBase>,
    /// How far back a question can reach.
    retention: Interval,
    /// The frames at most `retention` old and the frame before the newest
    /// one, oldest first, with the newest frame last.
    recent: VecDeque<(FrameNumber, i64)>,
}

impl Clock {
    /// A clock that can answer for spans up to `retention`.
    pub(crate) fn new(retention: Interval) -> Self {
        Self {
            time_base: None,
            retention,
            recent: VecDeque::new(),
        }
    }

    /// Takes the next frame's timestamp and gives the frame its number.
    pub(crate) fn advance(&mut self, timestamp: Timestamp) -> Result<FrameNumber, ClockError> {
        let time_base = *self.time_base.get_or_insert(timestamp.time_base);
        if time_base != timestamp.time_base {
            return Err(ClockError::TimeBaseChanged);
        }
        let number = match self.recent.back() {
            None => FIRST_FRAME_NUMBER,
            Some(&(_, pts)) if timestamp.pts <= pts => return Err(ClockError::NotIncreasing),
            Some(&(LAST_FRAME_NUMBER, _)) => return Err(ClockError::TooManyFrames),
            Some(&(number, _)) => number + 1,
        };
        self.recent.push_back((number, timestamp.pts));
        // The frame before stays however old it is: detection compares it
        // with the newest frame in any case.
        while self.recent.len() > 2
            && let Some(&(_, oldest)) = self.recent.front()
            && !self.is_within(oldest, timestamp.pts, self.retention, Edge::Inside)
        {
            self.recent.pop_front();
        }
        Ok(number)
    }

    /// Where the newest frame stops being shown when the analysis ends it at
    /// `end`: the ticks of `end` when it comes after the newest frame's start,
    /// or none, when the frame before the newest one decides how long it
    /// lasts.
    ///
    /// # Errors
    ///
    /// [`ClockError::TimeBaseChanged`] when `end` has another time base than
    /// the frames.
    pub(crate) fn end_of_newest(&self, end: Timestamp) -> Result<Option<i64>, ClockError> {
        if self
            .time_base
            .is_some_and(|time_base| time_base != end.time_base)
        {
            return Err(ClockError::TimeBaseChanged);
        }
        Ok(self
            .recent
            .back()
            .is_some_and(|&(_, newest)| end.pts > newest)
            .then_some(end.pts))
    }

    /// The number of the oldest frame within `span` before the newest frame.
    /// The newest frame is within every span, so this is at most its number.
    ///
    /// # Panics
    ///
    /// When no frame has arrived, or `span` is longer than the retention.
    pub(crate) fn oldest_within(&self, span: Interval, edge: Edge) -> FrameNumber {
        assert!(
            !span.is_longer_than(self.retention),
            "the clock keeps no frames that far back"
        );
        let &(_, now) = self.recent.back().expect("a frame has arrived");
        let first = self
            .recent
            .partition_point(|&(_, pts)| !self.is_within(pts, now, span, edge));
        self.recent[first].0
    }

    /// For each frame from `first` to the newest one, the oldest frame from
    /// `first` on that is less than `span` before it, or that reaches the
    /// span only because the timestamps are rounded, see
    /// [`Self::reaches_by_rounding`].
    ///
    /// # Panics
    ///
    /// When the clock no longer keeps frame `first`.
    pub(crate) fn closest_before_each(
        &self,
        first: FrameNumber,
        span: Interval,
    ) -> Vec<FrameNumber> {
        let start = self
            .recent
            .iter()
            .position(|&(number, _)| number == first)
            .expect("the clock keeps the frames of a counting window");
        let times: Vec<i64> = self.recent.range(start..).map(|&(_, pts)| pts).collect();
        let mut oldest = 0;
        (0..times.len())
            .map(|newer| {
                while !self.is_within(times[oldest], times[newer], span, Edge::Outside) {
                    oldest += 1;
                }
                let rounded =
                    oldest > 0 && self.reaches_by_rounding(&times, oldest - 1, newer, span);
                self.recent[start + oldest - usize::from(rounded)].0
            })
            .collect()
    }

    /// Whether frame `older` of the frames at `times` is at least `span`
    /// before frame `newer` by the rounding of the timestamps alone. In whole
    /// milliseconds, 8 frames at 24 frames per second last 333 or 334 ms,
    /// though all last 333.33 ms. So a pair does not reach the span when it
    /// does so by less than a tick, some other pair as many frames apart
    /// lasts one tick less, and every other one lasts as long or one tick
    /// less. Where they differ by more, the frame times vary and are taken as
    /// they are. Not asked in a time base coarser than a millisecond, where a
    /// tick can be a whole frame.
    fn reaches_by_rounding(
        &self,
        times: &[i64],
        older: usize,
        newer: usize,
        span: Interval,
    ) -> bool {
        let time_base = self.time_base.expect("set by the first frame");
        let ticks = times[newer] - times[older];
        let as_many_apart = || {
            times
                .iter()
                .zip(&times[newer - older..])
                .map(|(earlier, later)| ticks - (later - earlier))
        };
        u64::from(time_base.numerator()) * 1_000 <= u64::from(time_base.denominator())
            && self.is_within(times[older] + 1, times[newer], span, Edge::Outside)
            && as_many_apart().all(|less| less == 0 || less == 1)
            && as_many_apart().any(|less| less == 1)
    }

    /// Whether [`Self::closest_before_each`] finds two frames from `first` on
    /// close exactly when they are fewer than `frames` frames apart.
    ///
    /// # Panics
    ///
    /// When the clock no longer keeps frame `first`.
    pub(crate) fn frames_last(&self, first: FrameNumber, frames: u32, span: Interval) -> bool {
        self.closest_before_each(first, span)
            .into_iter()
            .zip(first..)
            .all(|(closest, frame)| closest == first.max((frame + 1).saturating_sub(frames)))
    }

    /// The timestamp of frame `number`, which must be the newest frame, the
    /// frame before it, or a frame within the retention of the newest one.
    ///
    /// # Panics
    ///
    /// When the clock no longer keeps the frame.
    pub(crate) fn timestamp_of(&self, number: FrameNumber) -> Timestamp {
        let time_base = self.time_base.expect("set by the first frame");
        let &(_, pts) = self
            .recent
            .iter()
            .find(|&&(kept, _)| kept == number)
            .expect("the clock keeps the frames a counting window reaches");
        Timestamp { pts, time_base }
    }

    /// Whether the time from `earlier` to `later`, two timestamps of this
    /// video, is longer than `span`. Unlike [`Self::oldest_within`], the two
    /// may be as far apart as the video is long.
    pub(crate) fn is_longer_apart(
        &self,
        earlier: Timestamp,
        later: Timestamp,
        span: Interval,
    ) -> bool {
        !self.is_within(earlier.pts, later.pts, span, Edge::Inside)
    }

    /// Whether the frame at `earlier` is within `span` before the frame at
    /// `now`: `(now - earlier) * time base <= span`, cross-multiplied.
    fn is_within(&self, earlier: i64, now: i64, span: Interval, edge: Edge) -> bool {
        let time_base = self.time_base.expect("set by the first frame");
        // Fits 128 bits: the factors are below 2^64, 2^32 and 2^32.
        let age = u128::from(now.abs_diff(earlier))
            * u128::from(time_base.numerator())
            * u128::from(span.denominator());
        let limit = u128::from(span.numerator()) * u128::from(time_base.denominator());
        match edge {
            Edge::Inside => age <= limit,
            Edge::Outside => age < limit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clock whose newest frame is `number`, shown at `pts` thirtieths of
    /// a second.
    fn clock_at(number: FrameNumber, pts: i64) -> Clock {
        let mut clock = Clock::new(Interval::fraction(1, 1));
        clock.time_base = Some(TimeBase::new(1, 30).expect("a time base"));
        clock.recent.push_back((number, pts));
        clock
    }

    fn at(pts: i64) -> Timestamp {
        Timestamp {
            pts,
            time_base: TimeBase::new(1, 30).expect("a time base"),
        }
    }

    /// A clock that took one frame at each of `pts`, milliseconds.
    fn clock_of(pts: &[i64]) -> Clock {
        let mut clock = Clock::new(Interval::fraction(1, 1));
        for &pts in pts {
            clock
                .advance(Timestamp {
                    pts,
                    time_base: TimeBase::new(1, 1_000).expect("a time base"),
                })
                .expect("the timestamps rise");
        }
        clock
    }

    #[test]
    fn a_frame_exactly_the_span_before_another_is_not_close_to_it() {
        let clock = clock_of(&[0, 100, 433, 434, 440]);
        let closest = |span| clock.closest_before_each(1, Interval::milliseconds(span));

        assert_eq!(closest(334), [1, 1, 2, 3, 3]);
        assert_eq!(closest(335), [1, 1, 2, 2, 3]);
        assert_eq!(
            clock.closest_before_each(3, Interval::milliseconds(334)),
            [3, 3, 3]
        );
    }

    #[test]
    fn nine_frames_last_334_and_360_ms_at_25_frames_per_second_and_not_at_20() {
        let at_25: Vec<i64> = (0..25).map(|frame| frame * 40).collect();
        let at_20: Vec<i64> = (0..20).map(|frame| frame * 50).collect();
        for span in [334, 360].map(Interval::milliseconds) {
            assert!(clock_of(&at_25).frames_last(1, 9, span));
            assert!(clock_of(&at_25).frames_last(4, 9, span));
            assert!(!clock_of(&at_25).frames_last(1, 8, span));
            assert!(!clock_of(&at_20).frames_last(1, 9, span));
        }
    }

    #[test]
    fn eight_frames_at_24_frames_per_second_do_not_reach_334_ms_in_whole_milliseconds() {
        for (numerator, denominator) in [(24, 1), (24_000, 1_001)] {
            let times: Vec<i64> = (0..24)
                .map(|frame| (frame * 1_000 * denominator + numerator / 2) / numerator)
                .collect();
            // Some 8 frames last 334 ms and others 333 ms.
            let clock = clock_of(&times);
            for span in [334, 360].map(Interval::milliseconds) {
                assert!(clock.frames_last(1, 9, span), "{numerator}/{denominator}");
            }
        }
        // No other pair of as many frames lasts 333 ms.
        let clock = clock_of(&[0, 100, 434, 500]);
        let closest = clock.closest_before_each(1, Interval::milliseconds(334));
        assert_eq!(closest, [1, 1, 3, 3]);
        // One frame lasts 334 ms, another 333 ms and another 40 ms, so the times vary.
        let clock = clock_of(&[0, 333, 373, 707]);
        let closest = clock.closest_before_each(1, Interval::milliseconds(334));
        assert_eq!(closest, [1, 1, 2, 4]);
    }

    #[test]
    fn a_coarse_time_base_is_not_rounded() {
        // 25 frames per second with the frame at 240 ms left out: 8 frames
        // last 360 ms across the gap and 320 ms elsewhere.
        let mut clock = Clock::new(Interval::fraction(1, 1));
        for pts in (0..20).filter(|&pts| pts != 6) {
            clock
                .advance(Timestamp {
                    pts,
                    time_base: TimeBase::new(1, 25).expect("a time base"),
                })
                .expect("the timestamps rise");
        }
        let closest = clock.closest_before_each(1, Interval::milliseconds(360));
        // The frame at 9 ticks is the ninth, and the first is 9 ticks before it.
        assert_eq!(closest[8], 2);
    }

    #[test]
    fn the_last_frame_number_is_the_highest_a_run_stores() {
        // 2^30 - 1.
        assert_eq!(LAST_FRAME_NUMBER, 1_073_741_823);
        let mut clock = clock_at(LAST_FRAME_NUMBER - 1, 100);
        assert_eq!(clock.advance(at(101)), Ok(LAST_FRAME_NUMBER));
    }

    #[test]
    fn a_frame_after_the_last_frame_number_ends_the_analysis() {
        // Its number would be 2^30, which needs the bit of a run's mark.
        let mut clock = clock_at(LAST_FRAME_NUMBER, 100);
        assert_eq!(clock.advance(at(101)), Err(ClockError::TooManyFrames));
    }
}
