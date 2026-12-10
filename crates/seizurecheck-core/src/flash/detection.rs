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

/// Fast direct-slice transition measurement for band detection loops.
///
/// `now` is the pixel's luminance at the newest frame and `earlier` its
/// luminance at the earlier frames it is compared with, newest first: the
/// frames inside the lookback and the frame before the oldest of them. A
/// rising transition needs an earlier sample that is darker by the critical
/// difference, with no sample between the two brighter than `now`. Falling is
/// the mirror image. See
/// `docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md`
/// and
/// `docs/adr/0071-a-transition-is-dated-at-the-frames-in-which-the-pixel-changes.md`.
#[inline]
fn measured_at(
    now: u32,
    pixel: usize,
    earlier: &[&[u32]],
    critical: CriticalDifference,
) -> Option<Measured> {
    let first = earlier.first()?;
    let before = first[pixel];
    if before == now {
        return None;
    }
    if before < now {
        let mut lowest = before;
        for plane in &earlier[1..] {
            let sample = plane[pixel];
            if sample > now {
                break;
            }
            if sample < lowest {
                lowest = sample;
            }
        }
        critical.is_reached(lowest, now).then_some(Measured {
            direction: Direction::Rising,
            origin: lowest,
        })
    } else {
        let mut highest = before;
        for plane in &earlier[1..] {
            let sample = plane[pixel];
            if sample < now {
                break;
            }
            if sample > highest {
                highest = sample;
            }
        }
        critical.is_reached(now, highest).then_some(Measured {
            direction: Direction::Falling,
            origin: highest,
        })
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
    let Some(&first) = earlier.first() else {
        transitions.fill(None);
        return false;
    };
    let mut any = false;
    if earlier.len() == 1 {
        for ((&luminance, &before), transition_of_pixel) in now.iter().zip(first).zip(transitions) {
            let found = match before.cmp(&luminance) {
                core::cmp::Ordering::Equal => None,
                core::cmp::Ordering::Less => critical
                    .is_reached(before, luminance)
                    .then_some(Direction::Rising),
                core::cmp::Ordering::Greater => critical
                    .is_reached(luminance, before)
                    .then_some(Direction::Falling),
            };
            any |= found.is_some();
            *transition_of_pixel = found;
        }
        return any;
    }
    for (pixel, (&luminance, transition_of_pixel)) in now.iter().zip(transitions).enumerate() {
        let found = measured_at(luminance, pixel, earlier, critical).map(|found| found.direction);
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
    if earlier.is_empty() {
        transitions.fill(None);
        origins.copy_from_slice(now);
        return false;
    }
    let mut any = false;
    for (pixel, ((&luminance, transition_of_pixel), origin)) in
        now.iter().zip(transitions).zip(origins).enumerate()
    {
        let found = measured_at(luminance, pixel, earlier, critical);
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
