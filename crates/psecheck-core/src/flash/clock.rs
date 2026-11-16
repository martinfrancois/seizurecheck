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
        self.recent
            .iter()
            .find(|&&(_, pts)| self.is_within(pts, now, span, edge))
            .map(|&(number, _)| number)
            .expect("the newest frame is within every span")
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
