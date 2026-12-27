//! Joining the findings of the states of a rule set that counts luminance transitions under
//! either reading, or the red rule under either red test: a frame fails when it fails under
//! either, so the failures, warnings and counts of the states become one result, see
//! `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`
//! and
//! `docs/adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md`.

use std::cmp::Reverse;

use crate::flash::balance::BalancedTransitions;
use crate::flash::counting::Bounds;
use crate::rule_set::FlashKind;

use super::result::{
    CountKind, CountStretch, Failure, LargestFlashArea, Limit, Warning, WarningKind,
};
use super::spans::{Span, union};

/// What the two states differ in whose findings become one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Joining {
    /// Their reading of luminance transitions (ADR 0325): the first state
    /// comes first wherever the two tie.
    LuminanceReadings,
    /// Their red test (ADR 0334): the state that joins is that of the
    /// second red test, and neither test comes first.
    RedTests,
    /// Their field on a stated screen (ADR 0445): the state that joins
    /// measures another window, and neither window comes first.
    Fields,
}

impl Span {
    /// Takes in `other` as [`Failure::join`] does. Between the two red
    /// tests or two fields, equal areas of windows of one size name the first
    /// window in row order, as two areas of one frame do, and where both
    /// failures begin at one frame the focus is the one that holds more
    /// pixels, then the first in row order.
    fn join(&mut self, other: Self, joining: Joining) {
        let position = |place: Option<Bounds>| place.map(|place| (place.top, place.left));
        let (first, second) = (&self.failure, &other.failure);
        let neither_first = joining != Joining::LuminanceReadings;
        let takes_window = neither_first
            && second.area_pixels == first.area_pixels
            && second.region_pixels == first.region_pixels
            && position(second.window) < position(first.window);
        let takes_focus = neither_first
            && second.start.frame == first.start.frame
            && (other.focus_pixels > self.focus_pixels
                || (other.focus_pixels == self.focus_pixels
                    && position(second.focus) < position(first.focus)));
        self.failure.join(other.failure);
        self.moving = union(self.moving, other.moving);
        if takes_window {
            self.failure.window = other.failure.window;
        }
        if takes_focus {
            self.failure.focus = other.failure.focus;
            self.focus_pixels = other.focus_pixels;
        }
    }
}

/// The place of a failure's limit in a result: luminance flashes, the
/// limits of a relaxed tier, red flashes, then scene changes. Where two
/// failures begin at the same frame, they come in this order.
fn rank(failure: &Failure) -> u8 {
    match (failure.limit, failure.kind) {
        (Limit::Flashes, FlashKind::Luminance) => 0,
        (Limit::RelaxedFlashes, _) => 1,
        (Limit::RelaxedStrength, _) => 2,
        (Limit::RelaxedDuration { .. }, _) => 3,
        (Limit::Flashes, FlashKind::Red) => 4,
        (Limit::SceneChanges, _) => 5,
        (Limit::MovingFlashes, FlashKind::Luminance) => 6,
        (Limit::MovingFlashes, FlashKind::Red) => 7,
    }
}

/// The failures of both states in the order they begin: two failures of
/// the same limit whose frames overlap or follow each other are one span.
/// Its balanced transitions are those of the failures it joins that share
/// no frame, chosen to give the most transitions, then the most balanced
/// ones: two that only follow each other add up, and of two that overlap the
/// one with more counts.
pub(super) fn failures(mut failures: Vec<Span>, other: Vec<Span>, joining: Joining) -> Vec<Span> {
    failures.extend(other);
    failures.sort_by_key(|span| (rank(&span.failure), span.failure.start.frame));
    let mut joined: Vec<Span> = Vec::with_capacity(failures.len());
    // The frames and balanced transitions of the failures each joined one took in.
    let mut members: Vec<Vec<Member>> = Vec::with_capacity(failures.len());
    for span in failures {
        let failure = span.failure;
        let member = Member {
            start: failure.start.frame,
            end: failure.end.frame,
            balanced: failure.balanced_transitions,
        };
        match (joined.last_mut(), members.last_mut()) {
            (Some(last), Some(taken))
                if rank(&last.failure) == rank(&failure)
                    && failure.start.frame <= last.failure.end.frame.saturating_add(1) =>
            {
                last.join(span, joining);
                taken.push(member);
            }
            _ => {
                joined.push(span);
                members.push(vec![member]);
            }
        }
    }
    for (span, taken) in joined.iter_mut().zip(&mut members) {
        span.failure.balanced_transitions = most_balanced_without_a_shared_frame(taken);
    }
    // The sort keeps the order of the limits where two failures begin at the
    // same frame.
    joined.sort_by_key(|span| span.failure.start.frame);
    joined
}

/// The frames and balanced transitions of one failure a joined one took in.
struct Member {
    start: u64,
    end: u64,
    balanced: Option<BalancedTransitions>,
}

/// The sum of the balanced transitions of the `members` no two of which
/// share a frame, chosen to give the most transitions, then the most
/// balanced ones.
fn most_balanced_without_a_shared_frame(members: &mut [Member]) -> Option<BalancedTransitions> {
    members.sort_by_key(|member| member.end);
    // Of two sums with as many transitions, the one with more balanced.
    let weight = |sum: Option<BalancedTransitions>| {
        sum.map_or((0, 0), |sum| (sum.transitions, sum.balanced))
    };
    // The best sum among the first `index` members, by end.
    let mut best: Vec<Option<BalancedTransitions>> = vec![None];
    for (index, member) in members.iter().enumerate() {
        let before = members[..index].partition_point(|earlier| earlier.end < member.start);
        let with = BalancedTransitions::sum(best[before], member.balanced);
        let without = best[index];
        best.push(if weight(with) > weight(without) {
            with
        } else {
            without
        });
    }
    best.last().copied().flatten()
}

/// The larger flash area of both states per kind, luminance first, and the
/// one of the earlier frame where two are equally large.
pub(super) fn largest_flash_areas(
    mut areas: Vec<LargestFlashArea>,
    other: Vec<LargestFlashArea>,
) -> Vec<LargestFlashArea> {
    let order = |area: &LargestFlashArea| (area.area_pixels, Reverse(area.at.frame));
    for new in other {
        match areas.iter_mut().find(|area| area.kind == new.kind) {
            Some(area) if order(&new) > order(area) => *area = new,
            Some(_) => {}
            None => areas.push(new),
        }
    }
    areas.sort_by_key(|area| area.kind == FlashKind::Red);
    areas
}

/// The warnings of both states in the order they begin, given the uses of
/// the relaxed tier that broke one of its limits under either reading,
/// `broken_uses`: two warnings of the same kind whose frames overlap or
/// follow each other are one span, and a warning of the tier whose frames
/// overlap a broken use goes, since under that reading the use broke a limit.
pub(super) fn warnings(
    mut warnings: Vec<Warning>,
    other: Vec<Warning>,
    broken_uses: &[Warning],
) -> Vec<Warning> {
    warnings.extend(other);
    let of_the_tier = |warning: &Warning| warning.kind == WarningKind::RelaxedTier;
    // Those of one kind follow each other, so that each meets the one before.
    let order = |warning: &Warning| match warning.kind {
        WarningKind::RelaxedTier => 0,
        WarningKind::ExtendedFlashing => 1,
        WarningKind::MovingFlash => 2,
        WarningKind::LargeInView => 3,
    };
    warnings.sort_by_key(|warning| (order(warning), warning.start.frame));
    let mut joined: Vec<Warning> = Vec::with_capacity(warnings.len());
    for warning in warnings {
        match joined.last_mut() {
            Some(last)
                if last.kind == warning.kind
                    && warning.start.frame <= last.end.frame.saturating_add(1) =>
            {
                if warning.end.frame > last.end.frame {
                    last.end = warning.end;
                }
                last.take_area(&warning);
            }
            _ => joined.push(warning),
        }
    }
    joined.retain(|warning| {
        !of_the_tier(warning)
            || !broken_uses.iter().any(|broken| {
                broken.start.frame <= warning.end.frame && warning.start.frame <= broken.end.frame
            })
    });
    // Where two warnings begin at the same frame, the warning of the tier
    // comes first.
    joined.sort_by_key(|warning| warning.start.frame);
    joined
}

/// The count timelines of one state.
#[derive(Clone, Copy)]
pub(super) struct Timelines<'a> {
    /// Its stretches, kind by kind, each kind in time order.
    pub(super) stretches: &'a [CountStretch],
    /// The kinds whose final stretch holds the moment it ends at, the last
    /// frame or the end of a range. Without them, a final stretch ended at a
    /// frame whose count fell to zero.
    pub(super) held_at_the_last_frame: &'a [CountKind],
}

/// The count timelines of both states, kind by kind: at every moment the
/// larger count of the two. Two readings of luminance transitions give the
/// kinds in the order of `counts`, then those `other` alone has. With the
/// second red test the kinds come in the order one state gives them,
/// whichever test has the red count.
pub(super) fn counts(
    counts: Timelines<'_>,
    other: Timelines<'_>,
    joining: Joining,
) -> Vec<CountStretch> {
    let mut kinds = Vec::new();
    match joining {
        Joining::LuminanceReadings | Joining::Fields => {
            for stretch in counts.stretches.iter().chain(other.stretches) {
                if !kinds.contains(&stretch.kind) {
                    kinds.push(stretch.kind);
                }
            }
        }
        Joining::RedTests => {
            kinds.extend([CountKind::Luminance, CountKind::Red, CountKind::SceneChange]);
        }
    }
    let of_kind = |timelines: &Timelines<'_>, kind| -> (Vec<CountStretch>, bool) {
        let stretches = timelines
            .stretches
            .iter()
            .filter(|stretch| stretch.kind == kind)
            .cloned()
            .collect();
        (stretches, timelines.held_at_the_last_frame.contains(&kind))
    };
    kinds
        .into_iter()
        .flat_map(|kind| {
            let (one, one_held) = of_kind(&counts, kind);
            let (two, two_held) = of_kind(&other, kind);
            larger_count([(&one, one_held), (&two, two_held)])
        })
        .collect()
}

/// The larger count of two timelines of one kind at every moment. Each
/// timeline holds its stretches in time order, with whether its final
/// stretch holds the moment it ends at. A stretch counts from its start up to its
/// end, and at the last moment the final stretch of a timeline counts when
/// it holds the last frame or begins there.
fn larger_count(timelines: [(&[CountStretch], bool); 2]) -> Vec<CountStretch> {
    let mut moments: Vec<_> = timelines
        .iter()
        .flat_map(|(timeline, _)| timeline.iter())
        .flat_map(|stretch| [stretch.start, stretch.end])
        .collect();
    moments.sort_by_key(|moment| moment.pts);
    moments.dedup_by_key(|moment| moment.pts);
    // The first stretch of each timeline that may still cover a moment.
    let mut next_of = [0; 2];
    let mut joined: Vec<CountStretch> = Vec::new();
    for (index, &at) in moments.iter().enumerate() {
        // Up to the next moment, or at the last moment alone.
        let next = moments.get(index + 1).copied();
        let covering: Vec<_> = timelines
            .iter()
            .zip(&mut next_of)
            .filter_map(|(&(timeline, held), first)| {
                covering_stretch(timeline, held, first, at.pts, next.is_none())
            })
            .collect();
        let Some(largest) = covering.iter().max_by_key(|stretch| stretch.count) else {
            continue;
        };
        // A count that can be higher than it says can be the highest too.
        let lower_bound = covering.iter().any(|stretch| stretch.lower_bound);
        let end = next.unwrap_or(at);
        match joined.last_mut() {
            Some(last)
                if last.end == at
                    && last.count == largest.count
                    && last.lower_bound == lower_bound =>
            {
                last.end = end;
            }
            _ => joined.push(CountStretch {
                kind: largest.kind,
                start: at,
                end,
                count: largest.count,
                lower_bound,
            }),
        }
    }
    joined
}

/// The stretch of `timeline` that covers the moment `at`, looking from the
/// stretch `first` on and moving `first` past the stretches that ended. At
/// the `last` moment, the timeline's final stretch covers it when it ends
/// there and either `held` the last frame or begins there.
fn covering_stretch<'a>(
    timeline: &'a [CountStretch],
    held: bool,
    first: &mut usize,
    at: i64,
    last: bool,
) -> Option<&'a CountStretch> {
    if last {
        return timeline
            .last()
            .filter(|stretch| stretch.end.pts == at && (held || stretch.start.pts == at));
    }
    while timeline
        .get(*first)
        .is_some_and(|stretch| stretch.end.pts <= at)
    {
        *first += 1;
    }
    timeline
        .get(*first)
        .filter(|stretch| stretch.start.pts <= at)
}

#[cfg(test)]
mod tests {
    use super::{Joining, Span, larger_count, warnings};
    use crate::analysis::result::{
        CountKind, CountStretch, Failure, FrameArea, FrameTime, LenientOutcome, Limit, Warning,
        WarningKind,
    };
    use crate::flash::balance::BalancedTransitions;
    use crate::flash::counting::Bounds;
    use crate::flash::moving_count::Reach;
    use crate::frame::{TimeBase, Timestamp};
    use crate::rule_set::FlashKind;

    /// The time of frame `frame` at 30 frames per second.
    fn at(frame: i64) -> Timestamp {
        Timestamp {
            pts: frame,
            time_base: TimeBase::new(1, 30).expect("a time base above 0"),
        }
    }

    /// Frame `frame` at 30 frames per second.
    fn frame_time(frame: u64) -> FrameTime {
        FrameTime {
            frame,
            timestamp: at(i64::try_from(frame).expect("a small frame number")),
        }
    }

    /// A luminance flash failure over frames `start` to `end` whose flash
    /// area has `transitions` transitions, `balanced` of them balanced.
    fn flashes(start: u64, end: u64, transitions: u64, balanced: u64) -> Failure {
        let bounds = Bounds {
            left: 0,
            top: 0,
            right: 2,
            bottom: 2,
        };
        Failure {
            synchronized_red: false,
            red_transition: None,
            kind: FlashKind::Luminance,
            clause: "2.1",
            limit: Limit::Flashes,
            start: frame_time(start),
            end: frame_time(end),
            transitions: 4,
            transitions_lower_bound: true,
            area_pixels: 4,
            region_pixels: 4,
            bounds,
            at_start: FrameArea::of_one_reading(4, bounds),
            window: None,
            focus: None,
            balanced_transitions: Some(BalancedTransitions {
                transitions,
                balanced,
            }),
            lenient: LenientOutcome::REMAINS,
        }
    }

    /// The failures of two readings of luminance transitions as one.
    fn failures(failures: Vec<Failure>, other: Vec<Failure>) -> Vec<Failure> {
        let spans = |failures: Vec<Failure>| {
            failures
                .into_iter()
                .map(|failure| Span {
                    failure,
                    focus_pixels: 0,
                    moving: None,
                })
                .collect()
        };
        super::failures(spans(failures), spans(other), Joining::LuminanceReadings)
            .into_iter()
            .map(|span| span.failure)
            .collect()
    }

    #[test]
    fn a_sampled_failure_in_either_red_test_rules_out_gradual_only_at_the_start() {
        use crate::analysis::RedTransition::{GradualOnly, Measured, NoCommonPair};

        let red = |start, evidence| Failure {
            kind: FlashKind::Red,
            red_transition: Some(evidence),
            balanced_transitions: None,
            ..flashes(start, 5, 0, 0)
        };
        let measured = Measured { red: 36, other: 1 };
        for (first, second, expected) in [
            (GradualOnly, NoCommonPair, NoCommonPair),
            (NoCommonPair, GradualOnly, NoCommonPair),
            (NoCommonPair, measured, measured),
            (measured, NoCommonPair, measured),
        ] {
            let mut joined = red(1, first);
            joined.join(red(1, second));
            assert_eq!(joined.red_transition, Some(expected));
        }
        let mut joined = red(1, GradualOnly);
        joined.join(red(2, measured));
        assert_eq!(joined.red_transition, Some(GradualOnly));
    }

    #[test]
    fn a_joined_failure_keeps_the_reach_of_the_moving_flashes_of_both() {
        let reach = |left, right| Reach {
            around: Bounds {
                left,
                top: 0,
                right,
                bottom: 8,
            },
            side: 8,
        };
        let span = |moving| Span {
            failure: flashes(5, 9, 0, 0),
            focus_pixels: 0,
            moving,
        };
        let one = Some(reach(0, 8));
        let other = Some(reach(16, 24));
        for (first, second, expected) in [
            (one, other, Some(reach(0, 24))),
            (one, None, one),
            (None, other, other),
        ] {
            let joined = super::failures(
                vec![span(first)],
                vec![span(second)],
                Joining::LuminanceReadings,
            );
            assert_eq!(joined.len(), 1);
            assert_eq!(joined[0].moving, expected);
        }
    }

    #[test]
    fn only_the_two_red_tests_choose_the_window_and_the_focus_by_what_they_hold() {
        // Two failures of the same frames and the same area, the first at
        // column 6 and the second at column 0, which comes first in row
        // order. Each has its place as its window and its focus, and the
        // focus holds the pixels of `focus_pixels`.
        let square = |left| Bounds {
            left,
            top: 0,
            right: left + 2,
            bottom: 2,
        };
        let places = |kind, focus_pixels: [u32; 2], joining| {
            let span = |place, focus_pixels| Span {
                failure: Failure {
                    kind,
                    window: Some(place),
                    focus: Some(place),
                    balanced_transitions: None,
                    ..flashes(5, 9, 0, 0)
                },
                focus_pixels,
                moving: None,
            };
            let joined = super::failures(
                vec![span(square(6), focus_pixels[0])],
                vec![span(square(0), focus_pixels[1])],
                joining,
            );
            assert_eq!(joined.len(), 1);
            (joined[0].failure.window, joined[0].failure.focus)
        };
        // Two readings of luminance transitions keep those of the first.
        assert_eq!(
            places(FlashKind::Luminance, [3, 4], Joining::LuminanceReadings),
            (Some(square(6)), Some(square(6)))
        );
        // The two red tests name the first window in row order, and the
        // focus that holds more pixels,
        assert_eq!(
            places(FlashKind::Red, [3, 4], Joining::RedTests),
            (Some(square(0)), Some(square(0)))
        );
        assert_eq!(
            places(FlashKind::Red, [4, 3], Joining::RedTests),
            (Some(square(0)), Some(square(6)))
        );
        // or of two with as many pixels the first in row order.
        assert_eq!(
            places(FlashKind::Red, [4, 4], Joining::RedTests),
            (Some(square(0)), Some(square(0)))
        );
    }

    #[test]
    fn two_fields_choose_the_focus_by_what_it_holds_and_keep_a_window_with_its_region() {
        let square = |left| Bounds {
            left,
            top: 0,
            right: left + 2,
            bottom: 2,
        };
        // Two failures of the same frames: the first at column 6 with an area
        // of `areas[0]` in a region of `regions[0]` pixels, the second at
        // column 0, which comes first in row order.
        let joined = |areas: [u64; 2], regions: [u64; 2], placed: bool, focus_pixels: [u32; 2]| {
            let span = |left, area_pixels, region_pixels, focus_pixels| Span {
                failure: Failure {
                    area_pixels,
                    region_pixels,
                    window: placed.then(|| square(left)),
                    focus: Some(square(left)),
                    balanced_transitions: None,
                    ..flashes(5, 9, 0, 0)
                },
                focus_pixels,
                moving: None,
            };
            let joined = super::failures(
                vec![span(6, areas[0], regions[0], focus_pixels[0])],
                vec![span(0, areas[1], regions[1], focus_pixels[1])],
                Joining::Fields,
            );
            assert_eq!(joined.len(), 1);
            let failure = &joined[0].failure;
            (
                failure.area_pixels,
                failure.region_pixels,
                failure.window,
                failure.focus,
            )
        };
        // The focus that holds more pixels, and of two equal areas of windows
        // of one size the first window in row order.
        assert_eq!(
            joined([4, 4], [16, 16], true, [3, 4]),
            (4, 16, Some(square(0)), Some(square(0)))
        );
        // Equal areas of windows of two sizes: the larger share keeps its
        // window and its region.
        assert_eq!(
            joined([441, 441], [1656, 1610], true, [4, 4]),
            (441, 1610, Some(square(0)), Some(square(0)))
        );
        assert_eq!(
            joined([441, 441], [1610, 1656], true, [4, 4]),
            (441, 1610, Some(square(6)), Some(square(0)))
        );
        // An area with no window is a share of the frame: the larger area
        // wins, whatever window admitted it.
        assert_eq!(
            joined([451, 450], [1681, 1656], false, [4, 4]),
            (451, 1681, None, Some(square(0)))
        );
    }

    #[test]
    fn overlapping_failures_keep_the_balanced_transitions_of_the_one_with_more() {
        let joined = failures(vec![flashes(5, 9, 300, 100)], vec![flashes(7, 12, 500, 50)]);
        assert_eq!(
            joined,
            [Failure {
                end: frame_time(12),
                ..flashes(5, 9, 500, 50)
            }]
        );
        let joined = failures(vec![flashes(7, 12, 500, 50)], vec![flashes(5, 9, 300, 100)]);
        assert_eq!(
            joined,
            [Failure {
                end: frame_time(12),
                ..flashes(5, 9, 500, 50)
            }]
        );
        // Failures that only follow each other add theirs up.
        let joined = failures(
            vec![flashes(5, 9, 300, 100)],
            vec![flashes(10, 12, 500, 50)],
        );
        assert_eq!(
            joined,
            [Failure {
                end: frame_time(12),
                ..flashes(5, 9, 800, 150)
            }]
        );
        // Of two on the same frames with as many transitions, the one with
        // more balanced counts, in either order.
        for (one, other) in [((800, 0), (800, 100)), ((800, 100), (800, 0))] {
            let joined = failures(
                vec![flashes(5, 9, one.0, one.1)],
                vec![flashes(5, 9, other.0, other.1)],
            );
            let expected = flashes(5, 9, 800, 100);
            // Both break the limit at the first frame.
            let at_start = expected.at_start.and(expected.at_start);
            assert_eq!(
                joined,
                [Failure {
                    at_start,
                    ..expected
                }]
            );
        }
        // A failure that overlaps two others that share no frame counts
        // less than the two.
        let joined = failures(
            vec![flashes(1, 3, 500, 250), flashes(7, 10, 800, 0)],
            vec![flashes(3, 7, 300, 30)],
        );
        assert_eq!(
            joined,
            [Failure {
                end: frame_time(10),
                ..flashes(1, 3, 1300, 250)
            }]
        );
        // Of three, the first, which only the second follows, keeps its own.
        let joined = failures(
            vec![flashes(1, 2, 300, 30), flashes(7, 10, 800, 80)],
            vec![flashes(3, 8, 400, 40)],
        );
        assert_eq!(
            joined,
            [Failure {
                end: frame_time(10),
                ..flashes(1, 2, 1100, 110)
            }]
        );
    }

    /// A warning of `kind` over frames `start` to `end`.
    fn warning(kind: WarningKind, start: u64, end: u64) -> Warning {
        Warning {
            kind,
            clause: "rule 1 (3)",
            start: frame_time(start),
            end: frame_time(end),
            area_pixels: 4,
            region_pixels: 4,
            bounds: Bounds {
                left: 0,
                top: 0,
                right: 2,
                bottom: 2,
            },
        }
    }

    #[test]
    fn a_use_of_the_tier_that_broke_a_limit_under_one_reading_draws_no_warning_under_the_other() {
        // Under one reading the tier was used on frames 10 to 30 and broke a
        // limit at frame 10; under the other it was used on frames 20 to 30
        // and broke none, and on frames 40 to 50 under both.
        let tier = WarningKind::RelaxedTier;
        let joined = warnings(
            vec![warning(tier, 40, 50)],
            vec![warning(tier, 20, 30), warning(tier, 40, 50)],
            &[warning(tier, 10, 30)],
        );
        assert_eq!(joined, [warning(tier, 40, 50)]);
        // A warning of another kind on the same frames stays.
        let extended = WarningKind::ExtendedFlashing;
        let joined = warnings(
            vec![warning(extended, 20, 30)],
            vec![],
            &[warning(tier, 10, 30)],
        );
        assert_eq!(joined, [warning(extended, 20, 30)]);
    }

    /// A stretch of luminance counts from frame `start` to frame `end` at
    /// 30 frames per second.
    fn stretch(start: i64, end: i64, count: u32) -> CountStretch {
        CountStretch {
            kind: CountKind::Luminance,
            start: at(start),
            end: at(end),
            count,
            lower_bound: false,
        }
    }

    #[test]
    fn the_larger_count_holds_at_every_moment_between_frames() {
        let one = [stretch(0, 5, 2), stretch(5, 10, 4)];
        let other = [stretch(0, 8, 3), stretch(8, 10, 1)];
        assert_eq!(
            larger_count([(&one, true), (&other, true)]),
            [stretch(0, 5, 3), stretch(5, 10, 4)]
        );
    }

    #[test]
    fn a_final_stretch_holds_the_last_frame_only_where_its_count_held_there() {
        // Frame 10 is the last. Five at frame 10 alone under one reading.
        let five_at_the_end = [stretch(0, 10, 3), stretch(10, 10, 5)];
        // Seven up to and with frame 10 under the other: seven at frame 10.
        let seven_to_the_end = [stretch(0, 10, 7)];
        assert_eq!(
            larger_count([(&seven_to_the_end, true), (&five_at_the_end, true)]),
            [stretch(0, 10, 7)]
        );
        assert_eq!(
            larger_count([(&five_at_the_end, true), (&seven_to_the_end, true)]),
            [stretch(0, 10, 7)]
        );
        // Seven up to frame 10, where the count fell to zero: five there.
        assert_eq!(
            larger_count([(&seven_to_the_end, false), (&five_at_the_end, true)]),
            [stretch(0, 10, 7), stretch(10, 10, 5)]
        );
        // Seven before frame 10 and three at it, against five to the end:
        // five at frame 10.
        let three_at_the_end = [stretch(0, 10, 7), stretch(10, 10, 3)];
        let five_to_the_end = [stretch(0, 10, 5)];
        assert_eq!(
            larger_count([(&three_at_the_end, true), (&five_to_the_end, true)]),
            [stretch(0, 10, 7), stretch(10, 10, 5)]
        );
        // Both fell to zero at frame 10: nothing there.
        assert_eq!(
            larger_count([(&seven_to_the_end, false), (&five_to_the_end, false)]),
            [stretch(0, 10, 7)]
        );
    }

    #[test]
    fn a_timeline_without_stretches_leaves_the_other_as_it_is() {
        let other = [stretch(0, 4, 1), stretch(4, 9, 2), stretch(9, 9, 3)];
        assert_eq!(larger_count([(&[], false), (&other, true)]), other);
        assert_eq!(larger_count([(&other, true), (&[], false)]), other);
        assert_eq!(
            larger_count([(&[], false), (&[], false)]),
            Vec::<CountStretch>::new()
        );
    }
}
