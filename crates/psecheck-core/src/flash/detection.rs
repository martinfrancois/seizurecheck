//! Transition detection: whether a pixel's luminance reached a new high or
//! low that differs from an earlier sample by the critical difference.

use crate::rule_set::CriticalDifference;

/// The direction of a transition. Counting needs no more than two directions
/// that alternate, so a red transition uses the same two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// The luminance went up, or the colour became a saturated red.
    Rising,
    /// The luminance went down, or the colour stopped being a saturated red.
    Falling,
}

impl Direction {
    /// A place for each direction in an array of two.
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Rising => 0,
            Self::Falling => 1,
        }
    }
}

/// The transition of one pixel at the newest frame, if it has one.
///
/// `now` is the pixel's luminance at the newest frame and `earlier` its
/// luminance at the frames inside the lookback, newest first. A rising
/// transition needs an earlier sample that is darker by the critical
/// difference, with no sample between the two brighter than `now`. Falling is
/// the mirror image. The form is decided in
/// `docs/adr/0043-a-transition-reaches-the-critical-difference-within-66-ms.md`.
///
/// A pixel that did not change at the newest frame has no transition at it,
/// although the level it holds is still a high or a low against an older
/// sample. The transition is dated at the frames in which the pixel changes,
/// which is what the admission rules compare between pixels, see
/// `docs/adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md`.
pub(crate) fn transition(
    now: u32,
    earlier: impl IntoIterator<Item = u32>,
    critical: CriticalDifference,
) -> Option<Direction> {
    let mut earlier = earlier.into_iter();
    let before = earlier.next().filter(|&before| before != now)?;
    // At most one of the two is ever set: the search stops at the first
    // sample on the other side of `now`. The lowest low and the highest high
    // are enough, because a darker low and a brighter high both make the
    // critical difference easier to reach.
    let mut lowest: Option<u32> = None;
    let mut highest: Option<u32> = None;
    for sample in core::iter::once(before).chain(earlier) {
        if sample > now {
            if lowest.is_some() {
                break;
            }
            highest = Some(highest.map_or(sample, |high| high.max(sample)));
        } else if sample < now {
            if highest.is_some() {
                break;
            }
            lowest = Some(lowest.map_or(sample, |low| low.min(sample)));
        }
    }
    match (lowest, highest) {
        (Some(low), _) if critical.is_reached(low, now) => Some(Direction::Rising),
        (_, Some(high)) if critical.is_reached(now, high) => Some(Direction::Falling),
        _ => None,
    }
}

/// The transition of every pixel at the newest frame.
///
/// `now` holds the luminance of the newest frame and `earlier` the luminance
/// planes of the frames inside the lookback, newest first. Returns whether
/// any pixel has a transition.
pub(crate) fn detect(
    now: &[u32],
    earlier: &[&[u32]],
    critical: CriticalDifference,
    transitions: &mut Vec<Option<Direction>>,
) -> bool {
    let mut any = false;
    transitions.clear();
    transitions.extend(now.iter().enumerate().map(|(pixel, &luminance)| {
        let found = transition(
            luminance,
            earlier.iter().map(|plane| plane[pixel]),
            critical,
        );
        any |= found.is_some();
        found
    }));
    any
}
