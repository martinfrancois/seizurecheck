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

/// The highest frame number a run can store next to its direction.
pub(crate) const LAST_FRAME_NUMBER: FrameNumber = u32::MAX >> 1;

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
            None => 1,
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

    /// The number of the frame before the newest one.
    pub(crate) fn previous(&self) -> Option<FrameNumber> {
        let before_newest = self.recent.len().checked_sub(2)?;
        self.recent.get(before_newest).map(|&(number, _)| number)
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
