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

    /// The other direction.
    pub(crate) const fn opposite(self) -> Self {
        match self {
            Self::Rising => Self::Falling,
            Self::Falling => Self::Rising,
        }
    }
}

/// A transition of one pixel with the luminance it is measured from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Measured {
    direction: Direction,
    /// The earlier luminance the newest one is compared with: the lowest
    /// low before a rise, the highest high before a fall.
    origin: u32,
}

/// The transition of one pixel at the newest frame, if it has one.
///
/// `now` is the pixel's luminance at the newest frame and `earlier` its
/// luminance at the earlier frames it is compared with, newest first: the
/// frames inside the lookback and the frame before the oldest of them. A
/// rising transition needs an earlier sample that is darker by the critical
/// difference, with no sample between the two brighter than `now`. Falling is
/// the mirror image. The form is decided in
/// `docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md`.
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
    measured(now, earlier, critical).map(|found| found.direction)
}

/// The transition of one pixel at the newest frame with the luminance it is
/// measured from, if the pixel has one.
fn measured(
    now: u32,
    earlier: impl IntoIterator<Item = u32>,
    critical: CriticalDifference,
) -> Option<Measured> {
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
        (Some(low), _) if critical.is_reached(low, now) => Some(Measured {
            direction: Direction::Rising,
            origin: low,
        }),
        (_, Some(high)) if critical.is_reached(now, high) => Some(Measured {
            direction: Direction::Falling,
            origin: high,
        }),
        _ => None,
    }
}

/// The transition of every pixel of a band of the newest frame.
///
/// `now` holds the luminance of the band at the newest frame and `earlier`
/// the luminance of the same band at the earlier frames it is compared with,
/// newest first. `transitions` gets one transition or `None` per pixel of the band.
/// Returns whether any pixel has a transition.
pub(crate) fn detect(
    now: &[u32],
    earlier: &[&[u32]],
    critical: CriticalDifference,
    transitions: &mut [Option<Direction>],
) -> bool {
    let mut any = false;
    for (pixel, (&luminance, transition_of_pixel)) in now.iter().zip(transitions).enumerate() {
        let found = transition(
            luminance,
            earlier.iter().map(|plane| plane[pixel]),
            critical,
        );
        any |= found.is_some();
        *transition_of_pixel = found;
    }
    any
}

/// The transition of every pixel of a band of the newest frame, like
/// [`detect`], with the luminance each transition is measured from.
///
/// `origins` gets, for a pixel with a transition, the lowest low before its
/// rise or the highest high before its fall, and for every other pixel its
/// luminance at the newest frame. So the change between a pixel's origin and
/// its luminance now is the strength of its transition, and no change where
/// it has none.
pub(crate) fn detect_with_origins(
    now: &[u32],
    earlier: &[&[u32]],
    critical: CriticalDifference,
    transitions: &mut [Option<Direction>],
    origins: &mut [u32],
) -> bool {
    let mut any = false;
    for (pixel, ((&luminance, transition_of_pixel), origin)) in
        now.iter().zip(transitions).zip(origins).enumerate()
    {
        let found = measured(
            luminance,
            earlier.iter().map(|plane| plane[pixel]),
            critical,
        );
        any |= found.is_some();
        *transition_of_pixel = found.map(|found| found.direction);
        *origin = found.map_or(luminance, |found| found.origin);
    }
    any
}

/// The turning points of one pixel. Keeping a turning point avoids retaining
/// every frame of a slow WCAG luminance change.
/// See docs/adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md.
///
/// The preceding sample is the pixel's luminance in the frame before, which
/// the photometry history keeps, so the state does not hold it again.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Extrema {
    low: u32,
    high: u32,
    direction: Option<Direction>,
}

// A larger state costs every pixel under WCAG, see
// docs/adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md.
const _: () = assert!(size_of::<Extrema>() == 12);

impl Extrema {
    /// Extends the current excursion from `before`, the luminance of the
    /// frame before, or `None` at the first frame, to `now`. A reversal
    /// starts a new excursion only when it reaches the critical difference; a
    /// smaller dip must not hide a larger rise. Only a changed sample at a new
    /// extreme emits a transition.
    pub(crate) fn advance(
        &mut self,
        before: Option<u32>,
        now: u32,
        critical: CriticalDifference,
    ) -> Option<Direction> {
        let Some(before) = before else {
            self.low = now;
            self.high = now;
            return None;
        };
        if before == now {
            return None;
        }
        match self.direction {
            Some(Direction::Rising) => {
                if now < self.high && critical.is_reached(now, self.high) {
                    self.low = now;
                    self.direction = Some(Direction::Falling);
                    Some(Direction::Falling)
                } else if now >= self.high {
                    self.high = now;
                    critical
                        .is_reached(self.low, now)
                        .then_some(Direction::Rising)
                } else {
                    None
                }
            }
            Some(Direction::Falling) => {
                if now > self.low && critical.is_reached(self.low, now) {
                    self.high = now;
                    self.direction = Some(Direction::Rising);
                    Some(Direction::Rising)
                } else if now <= self.low {
                    self.low = now;
                    critical
                        .is_reached(now, self.high)
                        .then_some(Direction::Falling)
                } else {
                    None
                }
            }
            None => {
                self.low = self.low.min(now);
                self.high = self.high.max(now);
                let direction = if now > before && critical.is_reached(self.low, now) {
                    self.high = now;
                    Some(Direction::Rising)
                } else if now < before && critical.is_reached(now, self.high) {
                    self.low = now;
                    Some(Direction::Falling)
                } else {
                    None
                };
                self.direction = direction;
                direction
            }
        }
    }

    /// The qualifying turning point from which the current change is measured.
    pub(crate) const fn origin(self) -> u32 {
        match self.direction {
            Some(Direction::Rising) | None => self.low,
            Some(Direction::Falling) => self.high,
        }
    }
}
