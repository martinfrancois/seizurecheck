//! The slots of a file's frame rate that hold no frame.
//!
//! A frame that no other frame depends on can be missing from a file that decodes without an
//! error. Where the frames sit on the grid of the frame rate FFmpeg gives the stream
//! (`r_frame_rate`), or the rate the headers of an elementary stream state, such a frame leaves a
//! slot of that grid empty, which the times show. Why the grid, the tolerance and the share of
//! single steps: `docs/adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md`, as
//! narrowed by `docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md`.

use seizurecheck_core::frame::{TimeBase, Timestamp};

use crate::info::{EmptyFrameSlots, Rational};

/// How many slots hold no frame, and where the first and the last start, in ticks of the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Empty {
    count: u64,
    first: i64,
    last: i64,
}

/// One frame duration in ticks of the clock, as a fraction.
#[derive(Clone, Copy, Debug)]
struct FrameDuration {
    /// Ticks of the clock times `parts`.
    ticks: i128,
    /// The parts one tick of the clock is cut into.
    parts: i128,
}

/// The grid of one frame rate, and the steps the frames took on it.
#[derive(Clone, Debug)]
pub(crate) struct FrameSlots {
    /// The frame rate of the grid.
    frame_rate: Rational,
    /// The time base of the clock the frame times are in.
    time_base: TimeBase,
    /// One frame duration of the grid.
    duration: FrameDuration,
    /// How far a step may be from a whole number of frame durations, in ticks of the clock: less
    /// than this. It is one tick of the stream, the rounding a stored time can carry.
    tolerance: i128,
    /// The time of the frame before.
    previous: Option<i64>,
    /// How many steps were taken from one frame to the next.
    steps: u64,
    /// How many of them were exactly one frame duration.
    single_steps: u64,
    /// Whether a step was not a whole number of frame durations.
    off_the_grid: bool,
    /// The slots that hold no frame so far.
    empty: Option<Empty>,
}

impl FrameSlots {
    /// The slots of `frame_rate` frames per second, for a clock of `time_base` in which one tick
    /// of the stream is `stored_tick` ticks.
    pub(crate) fn new(frame_rate: Rational, time_base: TimeBase, stored_tick: i64) -> Self {
        Self {
            frame_rate,
            time_base,
            duration: FrameDuration {
                ticks: i128::from(frame_rate.denominator) * i128::from(time_base.denominator()),
                parts: i128::from(frame_rate.numerator) * i128::from(time_base.numerator()),
            },
            tolerance: i128::from(stored_tick),
            previous: None,
            steps: 0,
            single_steps: 0,
            off_the_grid: false,
            empty: None,
        }
    }

    /// Leaves out the step to the next frame. The frame starts an edit of an MP4 edit list or
    /// follows a frame that an edit shows in part, so the step need not span whole frame
    /// durations. Why:
    /// `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.
    pub(crate) fn restart(&mut self) {
        self.previous = None;
    }

    /// Takes the time of the next frame, later than the one before, in ticks of the clock.
    pub(crate) fn frame(&mut self, time: i64) {
        let Some(previous) = self.previous.replace(time) else {
            return;
        };
        self.steps += 1;
        match self.slots_stepped(previous, time) {
            None => self.off_the_grid = true,
            Some(1) => self.single_steps += 1,
            Some(slots) => self.add_empty(previous, slots),
        }
    }

    /// How many frame durations the step from `previous` to `time` spans, or `None` when it is
    /// no whole number of them above zero. A product too large for the arithmetic is taken as
    /// off the grid; only a file built for the purpose has one.
    fn slots_stepped(&self, previous: i64, time: i64) -> Option<i128> {
        let FrameDuration { ticks, parts } = self.duration;
        let step = (i128::from(time) - i128::from(previous)).checked_mul(parts)?;
        let slots = step.checked_mul(2)?.checked_add(ticks)? / (2 * ticks);
        let off = step.checked_sub(slots.checked_mul(ticks)?)?.abs();
        (slots > 0 && off < self.tolerance.checked_mul(parts)?).then_some(slots)
    }

    /// Counts the `slots - 1` empty slots of a step from `previous` over `slots` frame
    /// durations.
    fn add_empty(&mut self, previous: i64, slots: i128) {
        let count = u64::try_from(slots - 1).unwrap_or(u64::MAX);
        let last = self.slot_start(previous, slots - 1);
        self.empty = Some(match self.empty {
            None => Empty {
                count,
                first: self.slot_start(previous, 1),
                last,
            },
            Some(empty) => Empty {
                count: empty.count.saturating_add(count),
                last,
                ..empty
            },
        });
    }

    /// Where the slot `slot` frame durations after `previous` starts, rounded to the nearest
    /// tick of the clock.
    fn slot_start(&self, previous: i64, slot: i128) -> i64 {
        let FrameDuration { ticks, parts } = self.duration;
        slot.checked_mul(2 * ticks)
            .and_then(|twice| twice.checked_add(parts))
            .and_then(|rounded| i64::try_from(rounded / (2 * parts)).ok())
            .and_then(|offset| previous.checked_add(offset))
            .unwrap_or(i64::MAX)
    }

    /// The empty slots, when every step was a whole number of frame durations and more than
    /// half of them were exactly one. A file whose frames step by two or more durations as
    /// often as by one has another rate than the one FFmpeg gives.
    pub(crate) fn empty(&self) -> Option<EmptyFrameSlots> {
        if self.off_the_grid || self.single_steps * 2 <= self.steps {
            return None;
        }
        let Empty { count, first, last } = self.empty?;
        let timestamp = |pts| Timestamp {
            pts,
            time_base: self.time_base,
        };
        Some(EmptyFrameSlots {
            count,
            frame_rate: self.frame_rate,
            first: timestamp(first),
            last: timestamp(last),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rate(numerator: u32, denominator: u32) -> Rational {
        Rational {
            numerator,
            denominator,
        }
    }

    fn empty(count: u64, first: i64, last: i64) -> Empty {
        Empty { count, first, last }
    }

    /// The empty slots, in ticks of the clock.
    fn slots(
        frame_rate: Rational,
        time_base: (u32, u32),
        stored_tick: i64,
        times: &[i64],
    ) -> Option<Empty> {
        let time_base = TimeBase::new(time_base.0, time_base.1).expect("a time base");
        let mut slots = FrameSlots::new(frame_rate, time_base, stored_tick);
        for &time in times {
            slots.frame(time);
        }
        slots.empty().map(|found| Empty {
            count: found.count,
            first: found.first.pts,
            last: found.last.pts,
        })
    }

    #[test]
    fn a_constant_rate_with_every_slot_filled_has_no_empty_slot() {
        let times: Vec<i64> = (0..10).map(|frame| frame * 3600).collect();
        assert_eq!(slots(rate(25, 1), (1, 90_000), 1, &times), None);
    }

    #[test]
    fn a_missing_frame_leaves_one_slot_empty() {
        // 25 frames per second in ticks of 1/90,000 s, without the frame at 10 * 3,600.
        let times: Vec<i64> = (0..20)
            .filter(|&frame| frame != 10)
            .map(|frame| frame * 3600)
            .collect();
        assert_eq!(
            slots(rate(25, 1), (1, 90_000), 1, &times),
            Some(empty(1, 36_000, 36_000))
        );
    }

    #[test]
    fn a_frame_after_an_edit_boundary_starts_the_grid_again() {
        // A first frame shown for half a frame duration, then frames on the grid from there,
        // without the frame at 1,800 + 5 * 3,600.
        let time_base = TimeBase::new(1, 90_000).expect("a time base");
        let mut slots = FrameSlots::new(rate(25, 1), time_base, 1);
        slots.frame(0);
        slots.restart();
        for frame in (0..10).filter(|&frame| frame != 5) {
            slots.frame(1800 + frame * 3600);
        }
        let found = slots.empty().expect("an empty slot");
        assert_eq!(
            (found.count, found.first.pts, found.last.pts),
            (1, 19_800, 19_800)
        );
    }

    #[test]
    fn the_slots_are_counted_from_the_first_empty_one_to_the_last() {
        let kept = |frame: &i64| ![3, 10, 11, 15].contains(frame);
        let times: Vec<i64> = (0..20).filter(kept).map(|frame| frame * 40).collect();
        assert_eq!(
            slots(rate(25, 1), (1, 1000), 1, &times),
            Some(empty(4, 120, 600))
        );
    }

    #[test]
    fn times_rounded_to_a_tick_of_the_stream_still_sit_on_the_grid() {
        // 30,000/1,001 frames per second in milliseconds: 0, 33, 67, 100 ... without frame 5.
        let times: Vec<i64> = (0..12)
            .filter(|&frame| frame != 5)
            .map(|frame| (frame * 1001 + 15) / 30)
            .collect();
        assert_eq!(
            slots(rate(30_000, 1001), (1, 1000), 1, &times),
            Some(empty(1, 166, 166))
        );
    }

    #[test]
    fn a_step_off_the_grid_names_no_slot() {
        let mut times: Vec<i64> = (0..20)
            .filter(|&frame| frame != 10)
            .map(|frame| frame * 40)
            .collect();
        times[15] += 13;
        assert_eq!(slots(rate(25, 1), (1, 1000), 1, &times), None);
    }

    #[test]
    fn more_than_half_of_the_steps_must_be_single() {
        // FFmpeg gives 120 frames per second to frames at 24 and at 30 frames per second.
        let mut times = Vec::new();
        let mut time = 0;
        for step in [5, 5, 5, 4, 4, 4, 4, 1, 2] {
            times.push(time);
            time += step * 750;
        }
        assert_eq!(slots(rate(120, 1), (1, 90_000), 1, &times), None);
        // Two single steps of four are half, and three of five are more.
        assert_eq!(
            slots(rate(25, 1), (1, 1000), 1, &[0, 40, 120, 160, 240]),
            None
        );
        assert_eq!(
            slots(rate(25, 1), (1, 1000), 1, &[0, 40, 120, 160, 240, 280]),
            Some(empty(2, 80, 200))
        );
    }

    #[test]
    fn a_step_less_than_one_tick_of_the_stream_off_the_grid_is_on_it() {
        // A clock of 1/30,000 s for a stream of 1/1,000 s: one stream tick is 30 clock ticks.
        let on = [0, 1001, 2002, 4004 + 29, 5005];
        assert_eq!(
            slots(rate(30_000, 1001), (1, 30_000), 30, &on),
            Some(empty(1, 3003, 3003))
        );
        let off = [0, 1001, 2002, 4004 + 30, 5005];
        assert_eq!(slots(rate(30_000, 1001), (1, 30_000), 30, &off), None);
    }

    #[test]
    fn a_step_too_large_for_the_arithmetic_is_off_the_grid() {
        // One frame per tick of one second, each cut into (2^32 - 1)^2 parts: a step of 2^63
        // ticks takes 127 bits, and twice that does not fit. The steps before it are single but
        // one, and without the check the long step would add slots and leave the note in place.
        let second = TimeBase::new(u32::MAX, u32::MAX).expect("a time base");
        let mut grid = FrameSlots::new(rate(u32::MAX, u32::MAX), second, 1);
        for time in (0..10).filter(|&frame| frame != 5) {
            grid.frame(time);
        }
        assert!(grid.empty().is_some());
        grid.frame(i64::MAX);
        assert_eq!(grid.empty(), None);
    }
}
