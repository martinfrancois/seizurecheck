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

/// Measures the newest picture against one or two earlier pictures using an absolute threshold.
fn short_absolute(
    now: &[u32],
    earlier: &[&[u32]],
    critical: CriticalDifference,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
) -> Option<bool> {
    let (first, second, two) = match earlier {
        [first] => (*first, *first, false),
        [first, second] => (*first, *second, true),
        _ => return None,
    };
    if critical.bright_state_contrast.is_some() {
        return None;
    }
    let units = u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
    let max_dark = critical
        .darker_state_below_cd_m2
        .map_or(u64::MAX, |c| u64::from(c) * units)
        .checked_sub(1);
    let change = u32::try_from(u64::from(critical.least_change_cd_m2) * units).ok();
    let (Some(change), Some(max_dark)) = (change, max_dark) else {
        transitions.fill(None);
        if let Some(out) = origins {
            out.copy_from_slice(now);
        }
        return Some(false);
    };
    let max_dark = u32::try_from(max_dark).unwrap_or(u32::MAX);
    // The nearest sample sets the direction. With two samples only the extremum in
    // that direction can move the origin, so the second sample needs no search loop.
    let measure = |v: u32, before: u32, older: u32| {
        let up = before < v;
        let from = if !two {
            before
        } else if up {
            before.min(older)
        } else {
            before.max(older)
        };
        let present = before != v && from.min(v) <= max_dark && from.abs_diff(v) >= change;
        let dir = if up {
            Direction::Rising
        } else {
            Direction::Falling
        };
        (
            present.then_some(dir),
            if present { from } else { v },
            present,
        )
    };
    let mut any = false;
    match origins {
        Some(out) => {
            for ((((&v, &before), &older), dir), origin) in
                now.iter().zip(first).zip(second).zip(transitions).zip(out)
            {
                let (d, o, active) = measure(v, before, older);
                *dir = d;
                *origin = o;
                any |= active;
            }
        }
        None => {
            for (((&v, &before), &older), dir) in now.iter().zip(first).zip(second).zip(transitions)
            {
                let (d, _, active) = measure(v, before, older);
                *dir = d;
                any |= active;
            }
        }
    }
    Some(any)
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
    if let Some(any) = short_absolute(now, earlier, critical, transitions, None) {
        return any;
    }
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
    if let Some(any) = short_absolute(now, earlier, critical, transitions, Some(origins)) {
        return any;
    }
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

#[cfg(test)]
mod short_lookback_tests {
    use super::{detect, detect_with_origins, measured_at};
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
    use crate::rule_set::CriticalDifference;

    #[test]
    fn one_and_two_frame_lookbacks_keep_the_exact_transition_and_origin() {
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let levels = [0, 1, cd - 1, cd, cd + 1, 2 * cd, u32::MAX - 1, u32::MAX];
        let mut now = Vec::new();
        let mut before = Vec::new();
        let mut older = Vec::new();
        for &one in &levels {
            for &two in &levels {
                for &three in &levels {
                    now.push(one);
                    before.push(two);
                    older.push(three);
                }
            }
        }
        for cutoff in [None, Some(0), Some(1), Some(2), Some(u32::MAX)] {
            for change in [0, 1, 2, u32::MAX] {
                let critical = CriticalDifference {
                    least_change_cd_m2: change,
                    darker_state_below_cd_m2: cutoff,
                    bright_state_contrast: None,
                };
                for earlier in [
                    vec![before.as_slice()],
                    vec![before.as_slice(), older.as_slice()],
                ] {
                    let expected: Vec<_> = now
                        .iter()
                        .enumerate()
                        .map(|(index, &v)| measured_at(v, index, &earlier, critical))
                        .collect();
                    let directions: Vec<_> = expected
                        .iter()
                        .map(|found| found.map(|x| x.direction))
                        .collect();
                    let origins: Vec<_> = expected
                        .iter()
                        .zip(&now)
                        .map(|(found, &v)| found.map_or(v, |x| x.origin))
                        .collect();
                    let mut found = vec![None; now.len()];
                    let mut from = vec![0; now.len()];
                    assert_eq!(
                        detect_with_origins(&now, &earlier, critical, &mut found, &mut from),
                        directions.iter().any(Option::is_some)
                    );
                    assert_eq!(found, directions);
                    assert_eq!(from, origins);
                    found.fill(None);
                    assert_eq!(
                        detect(&now, &earlier, critical, &mut found),
                        directions.iter().any(Option::is_some)
                    );
                    assert_eq!(found, directions);
                }
            }
        }
    }
}
