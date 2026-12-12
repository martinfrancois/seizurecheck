//! The timestamps of every frame, for the questions the pattern check asks about time.
//!
//! Times are compared as exact fractions, as the flash check's clock does. The pattern check
//! keeps every timestamp because a failure reports the frame at which its pattern first showed,
//! however long ago: eight bytes a frame.

use std::sync::{Arc, RwLock, RwLockReadGuard};

use crate::frame::{TimeBase, Timestamp};
use crate::rule_set::Interval;

/// The timestamps of the frames so far, in ticks of one time base.
#[derive(Clone, Debug)]
pub(crate) struct Timeline {
    time_base: TimeBase,
    /// The timestamp of frame `n` at index `n - 1`.
    pts: Arc<RwLock<Vec<i64>>>,
    /// Each replay sees only its own prefix while the first pass keeps appending.
    visible: usize,
    /// When the newest frame stops being shown, where the analysis gives an end.
    end: Option<i64>,
}

impl Timeline {
    pub(crate) fn new(time_base: TimeBase) -> Self {
        Self {
            time_base,
            pts: Arc::default(),
            visible: 0,
            end: None,
        }
    }

    /// Takes the timestamp of the next frame, which the flash check's clock has accepted.
    pub(crate) fn push(&mut self, pts: i64) {
        let mut times = self.pts.write().expect("timestamp writer panicked");
        if self.visible == times.len() {
            times.push(pts);
        } else {
            // Replay already checked this timestamp against the first pass.
            debug_assert_eq!(times[self.visible], pts);
        }
        self.visible += 1;
    }

    fn times(&self) -> RwLockReadGuard<'_, Vec<i64>> {
        self.pts.read().expect("timestamp writer panicked")
    }

    /// The timeline as it was once its first `frames` frames had arrived.
    pub(crate) fn first(&self, frames: u32) -> Self {
        let frames = usize::try_from(frames).expect("a frame count fits in usize");
        assert!(frames <= self.visible);
        Self {
            time_base: self.time_base,
            pts: Arc::clone(&self.pts),
            visible: frames,
            end: None,
        }
    }

    /// How many frames have arrived.
    pub(crate) fn frames(&self) -> u32 {
        u32::try_from(self.visible).expect("the clock numbers frames in 32 bits")
    }

    /// The timestamp of frame `number`, from 1.
    pub(crate) fn timestamp(&self, number: u32) -> Timestamp {
        Timestamp {
            pts: self.times()[index(number)],
            time_base: self.time_base,
        }
    }

    /// The timestamp of frame `number` in ticks.
    pub(crate) fn ticks(&self, number: u32) -> i128 {
        i128::from(self.times()[index(number)])
    }

    /// Ends the video: the newest frame stops being shown at `end`, a timestamp after its
    /// start, the end the file states or the end of a time range's margin.
    pub(crate) fn end_at(&mut self, end: i64) {
        self.end = Some(end);
    }

    /// When the newest frame ends: at the end given, else at the timestamp after it, which
    /// no frame has, so one frame time after it as the frames before it were spaced. A single
    /// frame without a stated end ends where it starts.
    pub(crate) fn end_of_newest(&self) -> i128 {
        if let Some(end) = self.end {
            return i128::from(end);
        }
        match &self.times()[..self.visible] {
            [.., before, newest] => 2 * i128::from(*newest) - i128::from(*before),
            [newest] => i128::from(*newest),
            [] => 0,
        }
    }

    /// Whether `ticks` is shorter than `span`.
    fn is_shorter(&self, ticks: i128, span: Interval) -> bool {
        // Fits 128 bits: timestamps are below 2^64, the factors below 2^32.
        let ticks = u128::try_from(ticks).expect("later minus earlier");
        ticks * u128::from(self.time_base.numerator()) * u128::from(span.denominator())
            < u128::from(span.numerator()) * u128::from(self.time_base.denominator())
    }

    /// The oldest frame up to frame `number` that started less than `span` before it.
    pub(crate) fn oldest_within(&self, number: u32, span: Interval) -> u32 {
        let now = self.ticks(number);
        let before = &self.times()[..index(number)];
        let older = before.partition_point(|&pts| !self.is_shorter(now - i128::from(pts), span));
        u32::try_from(older).expect("frames fit 32 bits") + 1
    }

    /// The newest frame that started `span` or longer before `ticks`, or 0 when none did.
    pub(crate) fn newest_before(&self, ticks: i128, span: Interval) -> u32 {
        let count = self.times()[..self.visible].partition_point(|&pts| {
            ticks >= i128::from(pts) && !self.is_shorter(ticks - i128::from(pts), span)
        });
        u32::try_from(count).expect("frames fit 32 bits")
    }
}

fn index(number: u32) -> usize {
    usize::try_from(number - 1).expect("a frame number fits in usize")
}

#[cfg(test)]
mod tests {
    use super::Timeline;
    use crate::frame::TimeBase;
    use crate::rule_set::Interval;

    const HALF: Interval = Interval::fraction(1, 2);

    fn at_30_frames_per_second(frames: i64) -> Timeline {
        let mut timeline = Timeline::new(TimeBase::new(1, 30).expect("a time base"));
        for pts in 0..frames {
            timeline.push(pts);
        }
        timeline
    }

    #[test]
    fn a_replay_shares_timestamps_but_exposes_only_its_own_prefix() {
        let mut full = at_30_frames_per_second(40);
        let mut replay = full.first(2);
        full.push(45);
        assert!(std::sync::Arc::ptr_eq(&full.pts, &replay.pts));
        assert_eq!(replay.newest_before(90, HALF), 2);
        assert_eq!(replay.end_of_newest(), 2);
        replay.push(2);
        assert_eq!(replay.newest_before(90, HALF), 3);
        assert_eq!(full.frames(), 41);
        assert_eq!(full.end_of_newest(), 51);
    }

    #[test]
    fn half_a_second_back_at_30_frames_per_second_is_14_frames() {
        let timeline = at_30_frames_per_second(40);
        // Frame 20 starts at 19/30 s; frame 6 at 5/30 s, 14/30 s before it; frame 5, 15/30 s.
        assert_eq!(timeline.oldest_within(20, HALF), 6);
        assert_eq!(timeline.oldest_within(3, HALF), 1);
    }

    #[test]
    fn a_frame_is_on_screen_once_its_end_is_half_a_second_after_its_start() {
        let timeline = at_30_frames_per_second(40);
        // Frame 15 ends at 15/30 s: frame 1 started 15/30 s before that.
        assert_eq!(timeline.newest_before(timeline.ticks(16), HALF), 1);
        assert_eq!(timeline.newest_before(timeline.ticks(15), HALF), 0);
    }

    #[test]
    fn the_newest_frame_ends_one_frame_time_after_it_starts() {
        let timeline = at_30_frames_per_second(3);
        assert_eq!(timeline.end_of_newest(), 3);
        assert_eq!(at_30_frames_per_second(1).end_of_newest(), 0);
    }

    #[test]
    fn the_newest_frame_ends_where_the_video_says() {
        let mut timeline = at_30_frames_per_second(3);
        timeline.end_at(60);
        assert_eq!(timeline.end_of_newest(), 60);
        let mut single = at_30_frames_per_second(1);
        single.end_at(15);
        assert_eq!(single.end_of_newest(), 15);
    }
}
