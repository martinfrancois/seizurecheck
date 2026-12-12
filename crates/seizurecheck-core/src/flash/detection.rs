//! Transition detection: whether a pixel's luminance reached a new high or
//! low that differs from an earlier sample by the critical difference.

use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
use crate::rule_set::{Comparison, CriticalDifference, MichelsonContrast};

/// Precomputed threshold form of [`CriticalDifference`], avoiding per-pixel 64/128-bit scaling
/// in hot detection and pattern loops.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FastCritical {
    /// Minimum difference in 1/65,536 cd/m2 when `darker <= max_dark`, or `None` if unreachable.
    change: Option<u32>,
    /// Inclusive upper bound on `darker` for the absolute rule, or `None` when the cutoff is 0.
    max_dark: Option<u32>,
    bright: Option<MichelsonContrast>,
    original: CriticalDifference,
}

impl FastCritical {
    pub(crate) fn new(critical: CriticalDifference) -> Self {
        let units = u64::from(LUMINANCE_UNITS_PER_CD_M2);
        let max_dark = critical
            .darker_state_below_cd_m2
            .map_or(u64::MAX, |c| u64::from(c) * units)
            .checked_sub(1)
            .map(|limit| u32::try_from(limit).unwrap_or(u32::MAX));
        let change = u32::try_from(u64::from(critical.least_change_cd_m2) * units).ok();
        Self {
            change,
            max_dark,
            bright: critical.bright_state_contrast,
            original: critical,
        }
    }

    /// Returns `(change, max_dark)` when only the absolute rule applies and can be reached.
    #[inline]
    pub(crate) fn absolute_only(self) -> Option<(u32, u32)> {
        if self.bright.is_some() {
            return None;
        }
        Some((self.change?, self.max_dark?))
    }

    /// Whether the change from `darker` to `brighter` (`darker <= brighter`) reaches the critical
    /// difference.
    #[inline]
    pub(crate) fn is_reached(self, darker: u32, brighter: u32) -> bool {
        if self.max_dark.is_some_and(|max_dark| darker <= max_dark) {
            return self
                .change
                .is_some_and(|change| brighter.saturating_sub(darker) >= change);
        }
        let Some(contrast) = self.bright else {
            return false;
        };
        if contrast.numerator <= (1_u32 << 31) {
            let diff = u64::from(brighter.saturating_sub(darker));
            let sum = u64::from(brighter) + u64::from(darker);
            let lhs = diff * u64::from(contrast.denominator);
            let rhs = sum * u64::from(contrast.numerator);
            match contrast.comparison {
                Comparison::MoreThan => lhs > rhs,
                Comparison::OrMore => lhs >= rhs,
            }
        } else {
            self.original.is_reached(darker, brighter)
        }
    }
}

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

/// Measures the newest picture against one or two earlier pictures without slice-of-slices
/// indexing.
fn short_lookback(
    now: &[u32],
    earlier: &[&[u32]],
    critical: CriticalDifference,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
) -> Option<bool> {
    let fast = FastCritical::new(critical);
    if fast.bright.is_none() {
        let Some((change, max_dark)) = fast.absolute_only() else {
            transitions.fill(None);
            if let Some(out) = origins {
                out.copy_from_slice(now);
            }
            return Some(false);
        };
        return match earlier {
            [first] => Some(short_one_absolute(
                now,
                first,
                change,
                max_dark,
                transitions,
                origins,
            )),
            [first, second] => Some(short_two_absolute(
                now,
                first,
                second,
                change,
                max_dark,
                transitions,
                origins,
            )),
            _ => None,
        };
    }
    match earlier {
        [first] => Some(short_one_general(now, first, fast, transitions, origins)),
        [first, second] => Some(short_two_general(
            now,
            first,
            second,
            fast,
            transitions,
            origins,
        )),
        _ => None,
    }
}

fn short_one_absolute(
    now: &[u32],
    first: &[u32],
    change: u32,
    max_dark: u32,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
) -> bool {
    let mut any = false;
    match origins {
        Some(out) => {
            for (((&v, &before), dir), origin) in now.iter().zip(first).zip(transitions).zip(out) {
                let up = before < v;
                let dark = before.min(v);
                let present = before != v && dark <= max_dark && before.abs_diff(v) >= change;
                *dir = present.then_some(if up {
                    Direction::Rising
                } else {
                    Direction::Falling
                });
                *origin = if present { before } else { v };
                any |= present;
            }
        }
        None => {
            for ((&v, &before), dir) in now.iter().zip(first).zip(transitions) {
                let up = before < v;
                let dark = before.min(v);
                let present = before != v && dark <= max_dark && before.abs_diff(v) >= change;
                *dir = present.then_some(if up {
                    Direction::Rising
                } else {
                    Direction::Falling
                });
                any |= present;
            }
        }
    }
    any
}

fn short_two_absolute(
    now: &[u32],
    first: &[u32],
    second: &[u32],
    change: u32,
    max_dark: u32,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
) -> bool {
    // The nearest sample sets the direction. With two samples only the extremum in
    // that direction can move the origin, so the second sample needs no search loop.
    let mut any = false;
    match origins {
        Some(out) => {
            for ((((&v, &before), &older), dir), origin) in
                now.iter().zip(first).zip(second).zip(transitions).zip(out)
            {
                let up = before < v;
                let from = if up {
                    before.min(older)
                } else {
                    before.max(older)
                };
                let present = before != v && from.min(v) <= max_dark && from.abs_diff(v) >= change;
                *dir = present.then_some(if up {
                    Direction::Rising
                } else {
                    Direction::Falling
                });
                *origin = if present { from } else { v };
                any |= present;
            }
        }
        None => {
            for (((&v, &before), &older), dir) in now.iter().zip(first).zip(second).zip(transitions)
            {
                let up = before < v;
                let from = if up {
                    before.min(older)
                } else {
                    before.max(older)
                };
                let present = before != v && from.min(v) <= max_dark && from.abs_diff(v) >= change;
                *dir = present.then_some(if up {
                    Direction::Rising
                } else {
                    Direction::Falling
                });
                any |= present;
            }
        }
    }
    any
}

fn short_one_general(
    now: &[u32],
    first: &[u32],
    fast: FastCritical,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
) -> bool {
    let mut any = false;
    match origins {
        Some(out) => {
            for (((&v, &before), dir), origin) in now.iter().zip(first).zip(transitions).zip(out) {
                let (d, o) = match before.cmp(&v) {
                    core::cmp::Ordering::Equal => (None, v),
                    core::cmp::Ordering::Less => {
                        if fast.is_reached(before, v) {
                            (Some(Direction::Rising), before)
                        } else {
                            (None, v)
                        }
                    }
                    core::cmp::Ordering::Greater => {
                        if fast.is_reached(v, before) {
                            (Some(Direction::Falling), before)
                        } else {
                            (None, v)
                        }
                    }
                };
                *dir = d;
                *origin = o;
                any |= d.is_some();
            }
        }
        None => {
            for ((&v, &before), dir) in now.iter().zip(first).zip(transitions) {
                let d = match before.cmp(&v) {
                    core::cmp::Ordering::Equal => None,
                    core::cmp::Ordering::Less => {
                        fast.is_reached(before, v).then_some(Direction::Rising)
                    }
                    core::cmp::Ordering::Greater => {
                        fast.is_reached(v, before).then_some(Direction::Falling)
                    }
                };
                *dir = d;
                any |= d.is_some();
            }
        }
    }
    any
}

fn short_two_general(
    now: &[u32],
    first: &[u32],
    second: &[u32],
    fast: FastCritical,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
) -> bool {
    let mut any = false;
    match origins {
        Some(out) => {
            for ((((&v, &before), &older), dir), origin) in
                now.iter().zip(first).zip(second).zip(transitions).zip(out)
            {
                let (d, o) = match before.cmp(&v) {
                    core::cmp::Ordering::Equal => (None, v),
                    core::cmp::Ordering::Less => {
                        let from = before.min(older);
                        if fast.is_reached(from, v) {
                            (Some(Direction::Rising), from)
                        } else {
                            (None, v)
                        }
                    }
                    core::cmp::Ordering::Greater => {
                        let from = before.max(older);
                        if fast.is_reached(v, from) {
                            (Some(Direction::Falling), from)
                        } else {
                            (None, v)
                        }
                    }
                };
                *dir = d;
                *origin = o;
                any |= d.is_some();
            }
        }
        None => {
            for (((&v, &before), &older), dir) in now.iter().zip(first).zip(second).zip(transitions)
            {
                let d = match before.cmp(&v) {
                    core::cmp::Ordering::Equal => None,
                    core::cmp::Ordering::Less => {
                        let from = before.min(older);
                        fast.is_reached(from, v).then_some(Direction::Rising)
                    }
                    core::cmp::Ordering::Greater => {
                        let from = before.max(older);
                        fast.is_reached(v, from).then_some(Direction::Falling)
                    }
                };
                *dir = d;
                any |= d.is_some();
            }
        }
    }
    any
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
    if let Some(any) = short_lookback(now, earlier, critical, transitions, None) {
        return any;
    }
    if earlier.is_empty() {
        transitions.fill(None);
        return false;
    }
    let mut any = false;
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
    if let Some(any) = short_lookback(now, earlier, critical, transitions, Some(origins)) {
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    #[cfg(test)]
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

    /// Whether the direction and critical-difference mask keeps a changed sample as a candidate
    /// for [`Extrema::advance`]. A rejected sample would leave the turning point as it is and
    /// emit no transition, so measuring a mask means counting the samples this returns `true`
    /// for. A tie at the current extreme stays a candidate, as does a reversal that reaches the
    /// critical difference.
    #[cfg(test)]
    #[inline]
    fn masked_candidate(self, now: u32, fast: FastCritical) -> bool {
        match self.direction {
            Some(Direction::Rising) => now >= self.high || fast.is_reached(now, self.high),
            Some(Direction::Falling) => now <= self.low || fast.is_reached(self.low, now),
            None => true,
        }
    }

    /// The qualifying turning point from which the current change is measured.
    pub(crate) const fn origin(self) -> u32 {
        match self.direction {
            Some(Direction::Rising) | None => self.low,
            Some(Direction::Falling) => self.high,
        }
    }

    /// Like `Extrema::advance` for a changed sample (`before != now`) under an absolute-only rule,
    /// avoiding cache-line writes when `self` does not change.
    #[inline]
    fn advance_absolute(
        &mut self,
        before: u32,
        now: u32,
        change: u32,
        max_dark: u32,
    ) -> Option<Direction> {
        match self.direction {
            Some(Direction::Rising) => {
                if now < self.high {
                    if now <= max_dark && self.high - now >= change {
                        self.low = now;
                        self.direction = Some(Direction::Falling);
                        Some(Direction::Falling)
                    } else {
                        None
                    }
                } else {
                    if now > self.high {
                        self.high = now;
                    }
                    (self.low <= max_dark && now - self.low >= change).then_some(Direction::Rising)
                }
            }
            Some(Direction::Falling) => {
                if now > self.low {
                    if self.low <= max_dark && now - self.low >= change {
                        self.high = now;
                        self.direction = Some(Direction::Rising);
                        Some(Direction::Rising)
                    } else {
                        None
                    }
                } else {
                    if now < self.low {
                        self.low = now;
                    }
                    (now <= max_dark && self.high - now >= change).then_some(Direction::Falling)
                }
            }
            None => {
                let mut low = self.low;
                let mut high = self.high;
                let mut dirty = false;
                if now < low {
                    low = now;
                    dirty = true;
                }
                if now > high {
                    high = now;
                    dirty = true;
                }
                let dir = if now > before && low <= max_dark && now - low >= change {
                    high = now;
                    Some(Direction::Rising)
                } else if now < before && now <= max_dark && high - now >= change {
                    low = now;
                    Some(Direction::Falling)
                } else {
                    None
                };
                if dirty || dir.is_some() {
                    self.low = low;
                    self.high = high;
                    self.direction = dir;
                }
                dir
            }
        }
    }

    /// Like `Extrema::advance` for a changed sample (`before != now`) using [`FastCritical`].
    #[inline]
    fn advance_fast(&mut self, before: u32, now: u32, fast: FastCritical) -> Option<Direction> {
        match self.direction {
            Some(Direction::Rising) => {
                if now < self.high {
                    if fast.is_reached(now, self.high) {
                        self.low = now;
                        self.direction = Some(Direction::Falling);
                        Some(Direction::Falling)
                    } else {
                        None
                    }
                } else {
                    if now > self.high {
                        self.high = now;
                    }
                    fast.is_reached(self.low, now).then_some(Direction::Rising)
                }
            }
            Some(Direction::Falling) => {
                if now > self.low {
                    if fast.is_reached(self.low, now) {
                        self.high = now;
                        self.direction = Some(Direction::Rising);
                        Some(Direction::Rising)
                    } else {
                        None
                    }
                } else {
                    if now < self.low {
                        self.low = now;
                    }
                    fast.is_reached(now, self.high)
                        .then_some(Direction::Falling)
                }
            }
            None => {
                let mut low = self.low;
                let mut high = self.high;
                let mut dirty = false;
                if now < low {
                    low = now;
                    dirty = true;
                }
                if now > high {
                    high = now;
                    dirty = true;
                }
                let dir = if now > before && fast.is_reached(low, now) {
                    high = now;
                    Some(Direction::Rising)
                } else if now < before && fast.is_reached(now, high) {
                    low = now;
                    Some(Direction::Falling)
                } else {
                    None
                };
                if dirty || dir.is_some() {
                    self.low = low;
                    self.high = high;
                    self.direction = dir;
                }
                dir
            }
        }
    }
}

/// Advances adjacent-extrema luminance detection on one band, optionally writing `origins` in the
/// same pass to avoid a second full-frame memory sweep.
pub(crate) fn detect_extrema_band(
    extrema: &mut [Extrema],
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    before: Option<&[u32]>,
    now: &[u32],
    critical: CriticalDifference,
) -> bool {
    let Some(before) = before else {
        for ((state, transition), &value) in extrema.iter_mut().zip(transitions).zip(now) {
            state.low = value;
            state.high = value;
            *transition = None;
        }
        if let Some(origins) = origins {
            origins.copy_from_slice(now);
        }
        return false;
    };
    let fast = FastCritical::new(critical);
    if let Some((change, max_dark)) = fast.absolute_only() {
        return detect_extrema_band_inner(extrema, transitions, origins, before, now, |s, b, v| {
            s.advance_absolute(b, v, change, max_dark)
        });
    }
    detect_extrema_band_inner(extrema, transitions, origins, before, now, |s, b, v| {
        s.advance_fast(b, v, fast)
    })
}

fn detect_extrema_band_inner(
    extrema: &mut [Extrema],
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    before: &[u32],
    now: &[u32],
    advance: impl Fn(&mut Extrema, u32, u32) -> Option<Direction>,
) -> bool {
    const BLOCK: usize = 64;
    let mut any = false;
    match origins {
        Some(origins) => {
            for ((((ext_blk, tr_blk), org_blk), bef_blk), now_blk) in extrema
                .chunks_mut(BLOCK)
                .zip(transitions.chunks_mut(BLOCK))
                .zip(origins.chunks_mut(BLOCK))
                .zip(before.chunks(BLOCK))
                .zip(now.chunks(BLOCK))
            {
                if bef_blk == now_blk {
                    tr_blk.fill(None);
                    org_blk.copy_from_slice(now_blk);
                    continue;
                }
                for ((((state, tr), org), &b), &v) in ext_blk
                    .iter_mut()
                    .zip(tr_blk)
                    .zip(org_blk)
                    .zip(bef_blk)
                    .zip(now_blk)
                {
                    if b == v {
                        *tr = None;
                        *org = v;
                        continue;
                    }
                    let dir = advance(state, b, v);
                    *tr = dir;
                    *org = if dir.is_some() { state.origin() } else { v };
                    any |= dir.is_some();
                }
            }
        }
        None => {
            for (((ext_blk, tr_blk), bef_blk), now_blk) in extrema
                .chunks_mut(BLOCK)
                .zip(transitions.chunks_mut(BLOCK))
                .zip(before.chunks(BLOCK))
                .zip(now.chunks(BLOCK))
            {
                if bef_blk == now_blk {
                    tr_blk.fill(None);
                    continue;
                }
                for (((state, tr), &b), &v) in
                    ext_blk.iter_mut().zip(tr_blk).zip(bef_blk).zip(now_blk)
                {
                    if b == v {
                        *tr = None;
                        continue;
                    }
                    let dir = advance(state, b, v);
                    *tr = dir;
                    any |= dir.is_some();
                }
            }
        }
    }
    any
}

#[cfg(test)]
mod short_lookback_tests {
    use super::{
        Direction, Extrema, FastCritical, detect, detect_extrema_band, detect_with_origins,
        measured_at,
    };
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
    use crate::rule_set::{Comparison, CriticalDifference, MichelsonContrast};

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
        let contrasts = [
            None,
            Some(MichelsonContrast {
                numerator: 1,
                denominator: 17,
                comparison: Comparison::OrMore,
            }),
            Some(MichelsonContrast {
                numerator: 1,
                denominator: 17,
                comparison: Comparison::MoreThan,
            }),
            Some(MichelsonContrast {
                numerator: (1 << 31) + 1,
                denominator: u32::MAX,
                comparison: Comparison::OrMore,
            }),
        ];
        for bright_state_contrast in contrasts {
            for cutoff in [None, Some(0), Some(1), Some(2), Some(u32::MAX)] {
                for change in [0, 1, 2, u32::MAX] {
                    let critical = CriticalDifference {
                        least_change_cd_m2: change,
                        darker_state_below_cd_m2: cutoff,
                        bright_state_contrast,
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

    #[test]
    fn detect_extrema_band_matches_scalar_advance_with_and_without_origins() {
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let palette = [
            0,
            1,
            10 * cd,
            20 * cd,
            50 * cd,
            159 * cd,
            160 * cd,
            180 * cd,
            200 * cd,
        ];
        // Build 131 pixels (crossing 64-pixel blocks with a tail) over 12 frames.
        let pixels = 131;
        let mut frames: Vec<Vec<u32>> = Vec::new();
        let mut seed = 0x1234_5678_9abc_def0_u64;
        for f in 0_usize..12 {
            let mut frame = vec![0_u32; pixels];
            for (i, slot) in frame.iter_mut().enumerate() {
                if f > 0 && (i / 64 == 1 && f.is_multiple_of(3)) {
                    // Identical 64-pixel block to exercise the block-skip path.
                    *slot = frames[f - 1][i];
                } else {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let pick = usize::try_from(seed >> 56).expect("byte fits usize");
                    *slot = palette[pick % palette.len()];
                }
            }
            frames.push(frame);
        }
        for contrast in [
            None,
            Some(MichelsonContrast {
                numerator: 1,
                denominator: 17,
                comparison: Comparison::OrMore,
            }),
        ] {
            let critical = CriticalDifference {
                least_change_cd_m2: 20,
                darker_state_below_cd_m2: Some(160),
                bright_state_contrast: contrast,
            };
            let mut ref_ext = vec![Extrema::default(); pixels];
            let mut fast_ext_org = vec![Extrema::default(); pixels];
            let mut fast_ext_plain = vec![Extrema::default(); pixels];
            let mut fast_tr_org = vec![None; pixels];
            let mut fast_tr_plain = vec![None; pixels];
            let mut fast_org = vec![0_u32; pixels];
            for f in 0..frames.len() {
                let before = f.checked_sub(1).map(|p| frames[p].as_slice());
                let now = frames[f].as_slice();
                let mut ref_tr = vec![None; pixels];
                let mut ref_org = vec![0_u32; pixels];
                let mut ref_any = false;
                for i in 0..pixels {
                    let b = before.map(|slice| slice[i]);
                    let d = ref_ext[i].advance(b, now[i], critical);
                    ref_tr[i] = d;
                    ref_org[i] = if d.is_some() {
                        ref_ext[i].origin()
                    } else {
                        now[i]
                    };
                    ref_any |= d.is_some();
                }
                let got_any_org = detect_extrema_band(
                    &mut fast_ext_org,
                    &mut fast_tr_org,
                    Some(&mut fast_org),
                    before,
                    now,
                    critical,
                );
                let got_any_plain = detect_extrema_band(
                    &mut fast_ext_plain,
                    &mut fast_tr_plain,
                    None,
                    before,
                    now,
                    critical,
                );
                assert_eq!(got_any_org, ref_any);
                assert_eq!(got_any_plain, ref_any);
                assert_eq!(fast_tr_org, ref_tr);
                assert_eq!(fast_tr_plain, ref_tr);
                assert_eq!(fast_org, ref_org);
            }
        }
    }

    /// The counts a masked detector leaves for the scalar advance on one sequence.
    #[derive(Default)]
    struct MaskCounts {
        changed: u64,
        candidates: u64,
        state_updates: u64,
    }

    /// A dense sequence: most pixels change every frame, and many moves reverse by less than
    /// the critical difference.
    fn dense_frames(pixels: usize, count: usize) -> Vec<Vec<u32>> {
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let script = [
            180 * cd,
            200 * cd,
            195 * cd,
            160 * cd,
            170 * cd,
            200 * cd,
            190 * cd,
            150 * cd,
            180 * cd,
            205 * cd,
            198 * cd,
            160 * cd,
            140 * cd,
            180 * cd,
            175 * cd,
            200 * cd,
        ];
        (0..count)
            .map(|frame| {
                (0..pixels)
                    .map(|pixel| script[(frame + pixel) % script.len()])
                    .collect()
            })
            .collect()
    }

    /// A sparse sequence: after every pixel rises in the second frame, only a few pixels change,
    /// mostly by less than the critical difference.
    fn sparse_frames(pixels: usize, count: usize) -> Vec<Vec<u32>> {
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let mut frames = vec![vec![150 * cd; pixels], vec![200 * cd; pixels]];
        for frame in 2..count {
            let mut next = frames[frame - 1].clone();
            for (pixel, value) in next.iter_mut().enumerate() {
                if (pixel + 3 * frame) % 31 == 0 {
                    *value = 140 * cd;
                } else if (pixel * 5 + frame) % 37 == 0 {
                    *value = 200 * cd;
                } else if (pixel * 3 + frame) % 7 == 0 {
                    *value = value.saturating_sub(5 * cd);
                }
            }
            frames.push(next);
        }
        frames
    }

    /// Advances the scalar oracle and a direction-and-critical-difference masked copy of it,
    /// checks that they stay equal, and counts the changed samples, the candidates the mask
    /// keeps and the turning points the advance changes.
    fn measure_masked_updates(
        name: &str,
        frames: &[Vec<u32>],
        critical: CriticalDifference,
    ) -> MaskCounts {
        let pixels = frames[0].len();
        let fast = FastCritical::new(critical);
        let mut scalar = vec![Extrema::default(); pixels];
        let mut masked = vec![Extrema::default(); pixels];
        let mut scalar_transitions = vec![None; pixels];
        let mut masked_transitions = vec![None; pixels];
        let mut scalar_origins = vec![0_u32; pixels];
        let mut masked_origins = vec![0_u32; pixels];
        let mut counts = MaskCounts::default();
        for (number, now) in frames.iter().enumerate() {
            let before = number.checked_sub(1).map(|index| frames[index].as_slice());
            for pixel in 0..pixels {
                let older = before.map(|frame| frame[pixel]);
                let found = scalar[pixel].advance(older, now[pixel], critical);
                scalar_transitions[pixel] = found;
                scalar_origins[pixel] = if found.is_some() {
                    scalar[pixel].origin()
                } else {
                    now[pixel]
                };
                let Some(older) = older else {
                    masked[pixel].advance(None, now[pixel], critical);
                    masked_transitions[pixel] = None;
                    masked_origins[pixel] = now[pixel];
                    continue;
                };
                if older == now[pixel] {
                    masked_transitions[pixel] = None;
                    masked_origins[pixel] = now[pixel];
                    continue;
                }
                counts.changed += 1;
                let was = masked[pixel];
                if masked[pixel].masked_candidate(now[pixel], fast) {
                    counts.candidates += 1;
                    masked_transitions[pixel] =
                        masked[pixel].advance(Some(older), now[pixel], critical);
                    if masked[pixel] != was {
                        counts.state_updates += 1;
                    }
                } else {
                    let mut probe = masked[pixel];
                    assert_eq!(probe.advance(Some(older), now[pixel], critical), None);
                    assert_eq!(probe, was);
                    masked_transitions[pixel] = None;
                }
                masked_origins[pixel] = if masked_transitions[pixel].is_some() {
                    masked[pixel].origin()
                } else {
                    now[pixel]
                };
            }
            assert_eq!(masked, scalar, "state after frame {number} of {name}");
            assert_eq!(
                masked_transitions, scalar_transitions,
                "transitions after frame {number} of {name}"
            );
            assert_eq!(
                masked_origins, scalar_origins,
                "origins after frame {number} of {name}"
            );
        }
        counts
    }

    #[test]
    fn the_mask_keeps_ties_and_the_threshold_reversal() {
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let critical = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let fast = FastCritical::new(critical);
        let mut state = Extrema::default();
        assert_eq!(state.advance(None, 100 * cd, critical), None);
        assert_eq!(state.advance(Some(100 * cd), 110 * cd, critical), None);
        assert_eq!(
            state.advance(Some(110 * cd), 120 * cd, critical),
            Some(Direction::Rising)
        );
        assert_eq!(
            state.advance(Some(120 * cd), 130 * cd, critical),
            Some(Direction::Rising)
        );
        assert_eq!(
            state.advance(Some(130 * cd), 140 * cd, critical),
            Some(Direction::Rising)
        );
        assert!(state.masked_candidate(140 * cd, fast));
        assert_eq!(state.advance(Some(140 * cd), 140 * cd, critical), None);
        assert!(state.masked_candidate(120 * cd, fast));
        assert!(!state.masked_candidate(120 * cd + 1, fast));
        let mut skipped = state;
        assert_eq!(
            skipped.advance(Some(140 * cd), 120 * cd + 1, critical),
            None
        );
        assert_eq!(skipped, state);
    }

    #[test]
    fn direction_and_critical_difference_mask_measures_remaining_scalar_updates() {
        let pixels = 131;
        let frame_count = 24;
        let dense = dense_frames(pixels, frame_count);
        let sparse = sparse_frames(pixels, frame_count);
        let criticals = [
            (
                "absolute",
                CriticalDifference {
                    least_change_cd_m2: 20,
                    darker_state_below_cd_m2: Some(160),
                    bright_state_contrast: None,
                },
            ),
            (
                "contrast",
                CriticalDifference {
                    least_change_cd_m2: 20,
                    darker_state_below_cd_m2: Some(160),
                    bright_state_contrast: Some(MichelsonContrast {
                        numerator: 1,
                        denominator: 17,
                        comparison: Comparison::OrMore,
                    }),
                },
            ),
        ];
        for (critical_name, critical) in criticals {
            for (sequence_name, frames) in [("dense", &dense), ("sparse", &sparse)] {
                let name = format!("{critical_name} {sequence_name}");
                let counts = measure_masked_updates(&name, frames, critical);
                println!(
                    "{name}: changed {}, masked candidates {}, state updates {}",
                    counts.changed, counts.candidates, counts.state_updates
                );
                assert!(
                    counts.candidates < counts.changed,
                    "{name}: the mask should skip a subcritical reversal"
                );
            }
        }
    }
}
