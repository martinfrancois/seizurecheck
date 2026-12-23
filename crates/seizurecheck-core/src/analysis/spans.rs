//! How the finding of one frame becomes part of a result: the failure of a frame, the spans
//! of frames a failure covers, the count timeline, and the gate of a time range.

use crate::flash::balance::{BalancedTransitions, Boxes};
use crate::flash::clock::FrameNumber;
use crate::flash::counting::tally::CountFound;
use crate::flash::counting::{Bounds, FlashArea};
use crate::flash::moving_count::Reach;
use crate::frame::Timestamp;
use crate::pattern::PatternResult;
use crate::rule_set::{AreaLimit, FlashKind};

use super::result::{
    AnalysisError, CountKind, CountStretch, Failure, FrameArea, FrameTime, LenientOutcome, Limit,
};

/// Consecutive counts of one kind, with zero stretches omitted.
#[derive(Debug, Default)]
pub(super) struct Counts {
    open: Option<CountStretch>,
    closed: Vec<CountStretch>,
}

impl Counts {
    /// Takes in a count that stops at `cap`.
    pub(super) fn track(&mut self, kind: CountKind, at: Timestamp, count: u32, cap: u32) {
        let lower_bound = count >= cap;
        self.take(kind, at, CountFound { count, lower_bound });
    }

    /// Takes in the count found at the frame at `at`.
    pub(super) fn take(&mut self, kind: CountKind, at: Timestamp, found: CountFound) {
        let CountFound { count, lower_bound } = found;
        if let Some(open) = &mut self.open {
            open.end = at;
            if open.count == count && open.lower_bound == lower_bound {
                return;
            }
        }
        self.closed.extend(self.open.take());
        if count > 0 {
            self.open = Some(CountStretch {
                kind,
                start: at,
                end: at,
                count,
                lower_bound,
            });
        }
    }

    /// The count recorded at the frame with timestamp `pts`, or none.
    pub(super) fn found_at_pts(&self, pts: i64) -> CountFound {
        let open = self
            .open
            .as_ref()
            .filter(|stretch| stretch.start.pts <= pts);
        let closed = || {
            let index = self
                .closed
                .partition_point(|stretch| stretch.end.pts <= pts);
            let stretch = self.closed.get(index)?;
            (stretch.start.pts <= pts).then_some(stretch)
        };
        open.or_else(closed)
            .map_or(CountFound::default(), |stretch| CountFound {
                count: stretch.count,
                lower_bound: stretch.lower_bound,
            })
    }

    /// The count recorded at the frame with timestamp `pts`, or `0` if none.
    pub(super) fn count_at_pts(&self, pts: i64) -> u32 {
        self.found_at_pts(pts).count
    }

    /// The stretches, and the kind of count when the final stretch holds
    /// the moment it ends at: it was still open, or the end of a range cut
    /// it short. A closed stretch ends at the frame whose count fell to zero.
    pub(super) fn finish(
        mut self,
        end: Option<i64>,
        range_end: Option<i64>,
    ) -> (Vec<CountStretch>, Option<CountKind>) {
        if let (Some(open), Some(end)) = (&mut self.open, end) {
            open.end.pts = end;
        }
        let open = self.open.is_some();
        self.closed.extend(self.open);
        let held = self
            .closed
            .last()
            .filter(|last| open || range_end.is_some_and(|range_end| last.end.pts > range_end))
            .map(|last| last.kind);
        if let Some(end) = range_end {
            for stretch in &mut self.closed {
                stretch.end.pts = stretch.end.pts.min(end);
            }
        }
        (self.closed, held)
    }
}

/// The frame a limit of a rule set is applied at.
#[derive(Clone, Copy, Debug)]
pub(super) struct Judged {
    pub(super) at: FrameTime,
    pub(super) number: FrameNumber,
    /// The oldest frame inside the counting window that ends at the frame.
    pub(super) window_from: FrameNumber,
    /// The pixels of a frame.
    pub(super) frame_pixels: u64,
    /// How many of the frame's transitions at the pixels over the flash
    /// limit are balanced, where the limit is one for luminance flashes.
    pub(super) balanced: Option<BalancedTransitions>,
}

impl Judged {
    /// A failure of this one frame for a limit that is measured on the
    /// whole frame, with what the lenient readings do to it.
    pub(super) fn failure(
        self,
        found: Found,
        area_pixels: u64,
        bounds: Bounds,
        lenient: LenientOutcome,
    ) -> Failure {
        found.failure(
            self.at,
            OverTheLimit {
                area_pixels,
                bounds,
                window: None,
            },
            self.frame_pixels,
            self.balanced,
            lenient,
        )
    }

    /// The rectangle around `area` when it is over `limit` on the whole
    /// frame.
    pub(super) fn over(self, area: FlashArea, limit: AreaLimit) -> Option<Bounds> {
        area.bounds
            .filter(|_| limit.is_exceeded(area.pixels, self.frame_pixels))
    }
}

/// What a failure says at every frame of its span.
#[derive(Clone, Copy, Debug)]
pub(super) struct Found {
    pub(super) kind: FlashKind,
    pub(super) clause: &'static str,
    pub(super) limit: Limit,
    pub(super) transitions: u32,
}

impl Found {
    /// A failure of the one frame at `at`, where `over` breaks the limit as
    /// a share of `region_pixels`, `balanced` of the frame's transitions in
    /// the flash area are balanced, and `lenient` says what the lenient
    /// readings do to it.
    pub(super) fn failure(
        self,
        at: FrameTime,
        over: OverTheLimit,
        region_pixels: u64,
        balanced: Option<BalancedTransitions>,
        lenient: LenientOutcome,
    ) -> Failure {
        Failure {
            synchronized_red: false,
            red_transition: None,
            kind: self.kind,
            clause: self.clause,
            limit: self.limit,
            start: at,
            end: at,
            transitions: self.transitions,
            transitions_lower_bound: true,
            area_pixels: over.area_pixels,
            region_pixels,
            bounds: over.bounds,
            at_start: FrameArea {
                area_pixels: over.area_pixels,
                bounds: over.bounds,
            },
            window: over.window,
            focus: None,
            balanced_transitions: balanced,
            lenient,
        }
    }
}

/// One failure of a state, with what decides between it and a failure of
/// another state and is no part of a result.
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub(super) failure: Failure,
    /// The pixels over the transition-count limit that the failure's focus
    /// holds, 0 without a focus.
    pub(super) focus_pixels: u32,
    /// Where every flash that moves and broke the limit in the span was, while
    /// the failure's bounds hold the largest of each frame. `None` for the
    /// other limits.
    pub(super) moving: Option<Reach>,
}

/// The reach of both, where there is one.
pub(super) fn union(one: Option<Reach>, other: Option<Reach>) -> Option<Reach> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.union(other)),
        (one, other) => one.or(other),
    }
}

/// The failures of one limit: the unbroken spans of frames in which it is
/// broken.
#[derive(Debug, Default)]
pub(super) struct Spans {
    /// The failure that includes the newest judged frame.
    pub(super) open: Option<Span>,
    pub(super) closed: Vec<Span>,
}

impl Spans {
    /// The first frame of the open failure, and the first and the last frame
    /// of the failure closed last: the frames near the newest one that a
    /// still shows. The last frame of an open failure is not known yet.
    pub(super) fn recent_edges(&self) -> impl Iterator<Item = FrameTime> + '_ {
        let closed = self.closed.last().map(|span| &span.failure);
        self.open
            .iter()
            .map(|span| span.failure.start)
            .chain(closed.into_iter().flat_map(|last| [last.start, last.end]))
    }

    /// The last frame of the open failure so far.
    pub(super) fn open_end(&self) -> Option<FrameTime> {
        self.open.as_ref().map(|span| span.failure.end)
    }

    /// Takes the failure of the next frame, or `None` when the limit holds
    /// there, and opens, extends or closes a span.
    #[expect(
        clippy::large_types_passed_by_value,
        reason = "the span keeps the failure"
    )]
    pub(super) fn track(&mut self, newest: Option<Failure>) {
        match (&mut self.open, newest) {
            (Some(open), Some(newest)) => open.failure.extend_by(newest),
            (open, newest) => {
                self.closed.extend(open.take());
                *open = newest.map(|failure| Span {
                    failure,
                    focus_pixels: 0,
                    moving: None,
                });
            }
        }
    }

    /// The failures in the order they began, each kept with its balanced
    /// transitions only once all of its frames are added up and they fill a
    /// box.
    pub(super) fn into_spans(self, boxes: Boxes) -> impl Iterator<Item = Span> {
        self.closed
            .into_iter()
            .chain(self.open)
            .map(move |mut span| {
                span.failure.balanced_transitions =
                    boxes.at_least_a_box(span.failure.balanced_transitions);
                span
            })
    }
}

/// Which analysed frames a result reports: all of them, or those of a time
/// range. The frames of a range follow each other, so the first and the
/// last of them are enough to tell. The gate is applied where a frame's
/// finding is added to a failure or a warning, so a finding that waits for
/// later frames, as under the synchrony gate, is judged by its own frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct Gate {
    /// The frames skipped before the first analysed one.
    pub(super) skipped: u64,
    /// Whether the analysis reports only a time range.
    pub(super) limited: bool,
    /// The first frame reported, once it has been analysed.
    pub(super) first: Option<FrameTime>,
    /// The position of the last frame reported, once a later frame has been
    /// analysed.
    pub(super) last: Option<u64>,
}

impl Gate {
    pub(super) const EVERY_FRAME: Self = Self {
        skipped: 0,
        limited: false,
        first: None,
        last: None,
    };

    /// Whether a finding of the frame `at` is reported.
    pub(super) fn reports(self, at: FrameTime) -> bool {
        if !self.limited {
            return true;
        }
        self.first.is_some_and(|first| at.frame >= first.frame)
            && self.last.is_none_or(|last| at.frame <= last)
    }

    /// `failure`, when its frame is reported.
    #[expect(
        clippy::large_types_passed_by_value,
        reason = "it hands the same failure back"
    )]
    pub(super) fn pass(self, failure: Option<Failure>) -> Option<Failure> {
        failure.filter(|failure| self.reports(failure.start))
    }

    /// `at`, or the first frame reported when `at` is earlier, so that a
    /// time a result reports never lies before a time range.
    pub(super) fn clip(self, at: FrameTime) -> FrameTime {
        match self.first {
            Some(first) if self.limited && at.frame < first.frame => first,
            _ => at,
        }
    }

    /// The position in the video of the frame the clock numbers `number`.
    pub(super) fn position(self, number: FrameNumber) -> u64 {
        self.skipped + u64::from(number - 1)
    }

    /// Fails with [`AnalysisError::NoFrameInTheTimeRange`] when the analysis
    /// reports a time range and no frame of the video starts in it.
    pub(super) fn found_a_frame(self) -> Result<(), AnalysisError> {
        if self.limited && self.first.is_none() {
            return Err(AnalysisError::NoFrameInTheTimeRange);
        }
        Ok(())
    }

    /// `pattern` with no onset earlier than the first frame reported.
    pub(super) fn clip_onsets(self, mut pattern: PatternResult) -> PatternResult {
        for failure in &mut pattern.failures {
            failure.onset = self.clip(failure.onset);
        }
        pattern
    }
}

/// A flash area that breaks a rule set's limits at one frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct OverTheLimit {
    pub(super) area_pixels: u64,
    pub(super) bounds: Bounds,
    pub(super) window: Option<Bounds>,
}

impl OverTheLimit {
    /// The largest area at one frame, with ties in window row order.
    pub(super) fn combine(self, other: Self) -> Self {
        let position = |area: Self| area.window.map(|w| (w.top, w.left));
        let mut best = if other.area_pixels > self.area_pixels
            || (other.area_pixels == self.area_pixels && position(other) < position(self))
        {
            other
        } else {
            self
        };
        best.bounds = self.bounds.union(other.bounds);
        best
    }
}

#[cfg(test)]
mod tests {
    use super::Counts;
    use crate::analysis::result::CountKind;
    use crate::frame::{TimeBase, Timestamp};

    /// The counts of luminance transitions at frames 0 to 10, at 30 frames per
    /// second: seven up to frame `seven_until`, then none.
    fn seven_until(seven_until: i64) -> Counts {
        let mut counts = Counts::default();
        for frame in 0..=10 {
            let at = Timestamp {
                pts: frame,
                time_base: TimeBase::new(1, 30).expect("a time base above 0"),
            };
            let count = if frame < seven_until { 7 } else { 0 };
            counts.track(CountKind::Luminance, at, count, 11);
        }
        counts
    }

    #[test]
    fn a_final_stretch_holds_its_end_while_open_or_cut_by_a_range() {
        let held = |counts: Counts, range_end| counts.finish(None, range_end).1;
        // Seven through the last frame, 10.
        assert_eq!(held(seven_until(11), None), Some(CountKind::Luminance));
        // Seven up to frame 10, where the count fell to zero.
        assert_eq!(held(seven_until(10), None), None);
        // Seven through frame 10, with a stated end after it.
        assert_eq!(
            seven_until(11).finish(Some(11), None).1,
            Some(CountKind::Luminance)
        );
        // Seven up to frame 9, in a range that ends at frame 8.
        assert_eq!(held(seven_until(9), Some(8)), Some(CountKind::Luminance));
        // Seven up to frame 8, in a range that ends there.
        assert_eq!(held(seven_until(8), Some(8)), None);
    }
}
