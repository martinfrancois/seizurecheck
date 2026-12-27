//! Extended flashing: frames near the limit that fill at least 80% of a five-second span, which
//! draw a warning and never change a verdict. One state follows one kind of flash.
//!
//! The measure is decided in
//! `docs/adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md`,
//! `docs/adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md` and
//! `docs/adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md`, and
//! how this code times it in
//! `docs/adr/0149-extended-flashing-is-timed-on-whole-frames.md`.

use core::cmp::Ordering;
use std::collections::VecDeque;

use super::counting::Bounds;
use crate::analysis::{FrameTime, Warning, WarningKind};
use crate::frame::TimeBase;
use crate::rule_set::{ExtendedFlashing, Interval};

/// The flash area of a frame near the limit: the pixels with the rule's runs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Near {
    pub(crate) area_pixels: u64,
    pub(crate) bounds: Bounds,
}

/// One judged frame: when it began, its flash area when it was near the limit, and whether the
/// result reports it, which only a time range can deny.
#[derive(Clone, Copy, Debug)]
struct Moment {
    at: FrameTime,
    near: Option<Near>,
    reported: bool,
}

/// What the warnings for extended flashing need to know of the bounds of a frame's flash area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoundsNeeded {
    /// Nothing: the frame is not near the limit.
    Nothing,
    /// The pixels outside of these bounds. Those inside are in the warning already, so their
    /// bounds may be taken for the frame's own.
    Outside(Bounds),
    /// All.
    All,
}

impl BoundsNeeded {
    /// What two warnings need together.
    pub(crate) fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Nothing, needed) | (needed, Self::Nothing) => needed,
            (Self::Outside(one), Self::Outside(two)) => {
                one.intersection(two).map_or(Self::All, Self::Outside)
            }
            _ => Self::All,
        }
    }
}

/// The extended flashing of one rule set, with the warnings found so far.
#[derive(Clone, Debug)]
pub(crate) struct ExtendedFlashingState {
    rule: ExtendedFlashing,
    /// The pixels of the region the area limit is a share of.
    region_pixels: u64,
    /// When the first frame began, in ticks.
    first: Option<i128>,
    /// The frames that began at most `rule.span` before the newest one, oldest first, with the
    /// newest last.
    recent: VecDeque<Moment>,
    /// How long the frames of `recent` before the newest one were near the limit, in ticks. A
    /// frame lasts until the next one begins.
    near_ticks: i128,
    /// The warning that includes the frames near the limit of the newest span that drew one.
    open: Option<Warning>,
    /// The warnings that no later span can extend, in order.
    closed: Vec<Warning>,
}

impl ExtendedFlashingState {
    pub(crate) fn new(rule: ExtendedFlashing, region_pixels: u64) -> Self {
        Self {
            rule,
            region_pixels,
            first: None,
            recent: VecDeque::new(),
            near_ticks: 0,
            open: None,
            closed: Vec::new(),
        }
    }

    /// The most runs within the counting window a pixel may see without being near the limit,
    /// the limit the counter is asked about.
    pub(crate) const fn near_limit(&self) -> u32 {
        self.rule.near_limit()
    }

    /// The rule that says when a frame is near the limit.
    pub(crate) const fn rule(&self) -> ExtendedFlashing {
        self.rule
    }

    /// Takes the next judged frame, which began at `at`, with its flash area when it was near
    /// the limit and whether the result reports it. The frame before then ends, and the span
    /// that ends where `at` begins is judged when the result reports that frame.
    pub(crate) fn track(&mut self, at: FrameTime, near: Option<Near>, reported: bool) {
        let begins = i128::from(at.timestamp.pts);
        self.first.get_or_insert(begins);
        self.end_newest(begins, at.timestamp.time_base);
        self.recent.push_back(Moment { at, near, reported });
    }

    /// What the warnings need to know of the flash area of each of the next frames, given when
    /// each begins and whether it is near the limit.
    ///
    /// A warning has the bounds around every frame near the limit of each span that drew it. A
    /// span joins the open warning when its first such frame begins no later than one frame after
    /// that warning's end. So a frame that begins no later than that can only ever get into the
    /// open warning: every span that holds it starts with it or before it, and the end of a
    /// warning never moves back. The bounds the open warning has today then add nothing to it.
    ///
    /// This takes every frame as one the result reports, as frames are not analysed in batches when
    /// the result leaves some out.
    pub(crate) fn bounds_needed(
        &self,
        frames: impl Iterator<Item = (FrameTime, bool)>,
    ) -> Vec<BoundsNeeded> {
        let Some(open) = self.open else {
            return frames
                .map(|(_, near)| {
                    if near {
                        BoundsNeeded::All
                    } else {
                        BoundsNeeded::Nothing
                    }
                })
                .collect();
        };
        let mut ahead = self.clone();
        frames
            .map(|(at, near)| {
                let of_frame = Near {
                    area_pixels: 0,
                    bounds: open.bounds,
                };
                ahead.track(at, near.then_some(of_frame), true);
                let joins = ahead.open.is_some_and(|now| {
                    now.start.frame == open.start.frame && at.frame <= now.end.frame + 1
                });
                match (near, joins) {
                    (false, _) => BoundsNeeded::Nothing,
                    (true, true) => BoundsNeeded::Outside(open.bounds),
                    (true, false) => BoundsNeeded::All,
                }
            })
            .collect()
    }

    /// Ends the video. Its last frame lasts until `end`, in ticks of the frames' time base, where
    /// the analysis gives one (the end the file states, or the end of a time range's margin),
    /// else as long as the time between the last two frames, as the pattern check reads it.
    pub(crate) fn finish(mut self, end: Option<i64>) -> Vec<Warning> {
        let mut newest_first = self.recent.iter().rev().copied();
        match (newest_first.next(), newest_first.next(), end) {
            (Some(last), _, Some(end)) => {
                self.end_newest(i128::from(end), last.at.timestamp.time_base);
            }
            (Some(last), Some(before), None) => {
                let end = 2 * ticks(&last) - ticks(&before);
                self.end_newest(end, last.at.timestamp.time_base);
            }
            _ => {}
        }
        self.closed.extend(self.open);
        self.closed
    }

    /// Ends the newest frame at `now`, in ticks of `time_base`, and judges the span that ends
    /// there when the result reports that frame.
    fn end_newest(&mut self, now: i128, time_base: TimeBase) {
        let Some(&newest) = self.recent.back() else {
            return;
        };
        if newest.near.is_some() {
            self.near_ticks += now - ticks(&newest);
        }
        // A frame that began more than a span ago has left the span. Its time near the limit
        // goes with it; the span counts the frames that lie wholly inside it.
        while let Some(&oldest) = self.recent.front()
            && compare(now - ticks(&oldest), time_base, self.rule.span) == Ordering::Greater
        {
            self.recent.pop_front();
            if oldest.near.is_some() {
                let ends = self.recent.front().map_or(now, ticks);
                self.near_ticks -= ends - ticks(&oldest);
            }
        }
        let first = self.first.unwrap_or(now);
        let video_spans = compare(now - first, time_base, self.rule.span) != Ordering::Less;
        let near_long_enough =
            compare(self.near_ticks, time_base, self.rule.near_for) != Ordering::Less;
        if newest.reported && video_spans && near_long_enough {
            self.warn();
        }
    }

    /// Opens or extends the warning with the frames near the limit of the span that ends with
    /// the newest frame, those the result reports.
    fn warn(&mut self) {
        let mut near = self
            .recent
            .iter()
            .filter(|moment| moment.reported)
            .filter_map(|moment| moment.near.map(|near| (moment.at, near)));
        let Some((start, first)) = near.next() else {
            return;
        };
        let mut warning = Warning {
            kind: WarningKind::ExtendedFlashing,
            clause: self.rule.clause,
            start,
            end: start,
            area_pixels: first.area_pixels,
            region_pixels: self.region_pixels,
            bounds: first.bounds,
        };
        for (at, near) in near {
            warning.end = at;
            warning.area_pixels = warning.area_pixels.max(near.area_pixels);
            warning.bounds = warning.bounds.union(near.bounds);
        }
        match &mut self.open {
            Some(open) if warning.start.frame <= open.end.frame + 1 => {
                open.end = warning.end;
                open.area_pixels = open.area_pixels.max(warning.area_pixels);
                open.bounds = open.bounds.union(warning.bounds);
            }
            open => {
                self.closed.extend(open.take());
                *open = Some(warning);
            }
        }
    }
}

/// When `moment` began, in ticks.
fn ticks(moment: &Moment) -> i128 {
    i128::from(moment.at.timestamp.pts)
}

/// How `ticks` of `time_base`, never negative, compare with `span`: `ticks * time base`
/// against `span`, cross-multiplied.
fn compare(ticks: i128, time_base: TimeBase, span: Interval) -> Ordering {
    let limit = i128::from(span.numerator()) * i128::from(time_base.denominator());
    // A time past 128 bits is longer than any span.
    ticks
        .checked_mul(i128::from(time_base.numerator()))
        .and_then(|time| time.checked_mul(i128::from(span.denominator())))
        .map_or(Ordering::Greater, |time| time.cmp(&limit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Timestamp;

    /// Random runs of frames near the limits of two warnings that share the bounds of a frame. They
    /// take them in full, or only where [`ExtendedFlashingState::bounds_needed`] asks for them,
    /// group by group.
    #[test]
    fn a_warning_is_the_same_with_only_the_bounds_it_needs() {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut below = |limit: u32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            u32::try_from(state % u64::from(limit)).expect("below a limit of 32 bits")
        };
        let time_base = TimeBase::new(1, 25).expect("a time base");
        let rule = ExtendedFlashing::of_clause("a clause");
        let (mut outside, mut two_warnings) = (0, 0);
        for _ in 0..400 {
            let mut full = [(); 2].map(|()| ExtendedFlashingState::new(rule, 1_000));
            let mut needed_only = full.clone();
            let (mut frame, mut pts) = (0_u64, 0_i64);
            // How many of 16 frames are near each limit. It changes, so that warnings end.
            let mut shares = [(); 2].map(|()| 8 + below(9));
            while frame < 900 {
                let group: Vec<(FrameTime, Near, [bool; 2])> = (0..=below(20))
                    .map(|_| {
                        if below(75) == 0 {
                            shares[below(2) as usize] = below(17);
                        }
                        let at = FrameTime {
                            frame,
                            timestamp: Timestamp { pts, time_base },
                        };
                        frame += 1;
                        pts += if below(40) == 0 { 30 } else { 1 };
                        let [left, top] = [0, 1].map(|_| below(1_000));
                        let near = Near {
                            area_pixels: u64::from(below(500)),
                            bounds: Bounds {
                                left,
                                top,
                                right: left + 1 + below(50),
                                bottom: top + 1 + below(50),
                            },
                        };
                        (at, near, shares.map(|share| below(16) < share))
                    })
                    .collect();
                let [one, two] = [0, 1].map(|of| {
                    needed_only[of].bounds_needed(group.iter().map(|&(at, _, is)| (at, is[of])))
                });
                for ((at, near, is_near), (one, two)) in
                    group.into_iter().zip(one.into_iter().zip(two))
                {
                    let mut in_part = near;
                    if let BoundsNeeded::Outside(known) = one.and(two) {
                        outside += 1;
                        in_part.bounds = near.bounds.union(known);
                    }
                    let states = full.iter_mut().zip(&mut needed_only);
                    for ((full, needed_only), is_near) in states.zip(is_near) {
                        full.track(at, is_near.then_some(near), true);
                        needed_only.track(at, is_near.then_some(in_part), true);
                    }
                    assert_eq!(one.and(two) == BoundsNeeded::Nothing, is_near == [false; 2]);
                }
            }
            for (full, needed_only) in full.into_iter().zip(needed_only) {
                let expected = full.finish(None);
                two_warnings += usize::from(expected.len() > 1);
                assert_eq!(needed_only.finish(None), expected);
            }
        }
        assert!(outside > 0 && two_warnings > 0, "{outside} {two_warnings}");
    }

    /// Tracks frames that begin at the given tenths of a second, each near the limit on one
    /// pixel or not, and finishes the video.
    fn warnings(frames: &[(i64, bool)]) -> Vec<(u64, u64)> {
        let time_base = TimeBase::new(1, 10).expect("a time base");
        let near = Near {
            area_pixels: 1,
            bounds: Bounds {
                left: 0,
                top: 0,
                right: 1,
                bottom: 1,
            },
        };
        let mut state = ExtendedFlashingState::new(ExtendedFlashing::of_clause("clause"), 1);
        for (frame, &(tenths, is_near)) in (0_u64..).zip(frames) {
            let at = FrameTime {
                frame,
                timestamp: Timestamp {
                    pts: tenths,
                    time_base,
                },
            };
            state.track(at, is_near.then_some(near), true);
        }
        state
            .finish(None)
            .iter()
            .map(|warning| (warning.start.frame, warning.end.frame))
            .collect()
    }

    #[test]
    fn a_frame_that_began_exactly_a_span_ago_is_inside_it() {
        // Frame 0 is near the limit from 0 s to 4 s, and the span that ends at 5 s holds it.
        assert_eq!(warnings(&[(0, true), (40, false), (45, false)]), [(0, 0)]);
    }

    #[test]
    fn spans_whose_frames_near_the_limit_touch_make_one_warning() {
        // Frames 1 and 2 are near the limit for 4.5 s each. The span that ends at 5.5 s holds
        // frame 1 only, and the span that ends at 10 s frame 2 only.
        assert_eq!(warnings(&[(0, false), (10, true), (55, true)]), [(1, 2)]);
    }

    #[test]
    fn spans_whose_frames_near_the_limit_are_one_frame_apart_make_two_warnings() {
        // Frame 0 is near the limit from 0 s to 4 s, and the span that ends at 5 s warns of it.
        // Frame 1 is not near. Frame 2 is near from 5 s to 9 s, and the span that ends at 9 s no
        // longer holds frame 0.
        assert_eq!(
            warnings(&[(0, true), (40, false), (50, true), (90, false)]),
            [(0, 0), (2, 2)]
        );
    }
}
