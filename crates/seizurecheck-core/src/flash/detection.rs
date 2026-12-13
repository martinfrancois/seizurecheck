//! Transition detection: whether a pixel's luminance reached a new high or
//! low that differs from an earlier sample by the critical difference.

use crate::bands::same;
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

    /// Whether `self` uses Trace 2024's exact `1/17` (`OrMore`) bright-state contrast.
    #[inline]
    fn is_trace_1_17(self) -> bool {
        matches!(
            self.bright,
            Some(MichelsonContrast {
                numerator: 1,
                denominator: 17,
                comparison: Comparison::OrMore,
            })
        )
    }

    /// Minimum luminance difference `brighter - darker` required to reach this threshold
    /// at any luminance (`>= 1` when reachable). Returns `None` if no luminance pair can reach it.
    #[inline]
    fn min_change(self) -> Option<u32> {
        let abs_min = self.change.filter(|_| self.max_dark.is_some());
        let bright_min = self.bright.and_then(|c| {
            if c.numerator == 0 {
                return Some(u32::from(c.comparison == Comparison::MoreThan));
            }
            if c.numerator >= c.denominator {
                return None;
            }
            let d_min = u128::from(self.max_dark.map_or(0, |m| m.saturating_add(1)));
            let num = u128::from(c.numerator);
            let den_minus_num = u128::from(c.denominator - c.numerator);
            let rhs = 2 * num * d_min;
            let needed = match c.comparison {
                Comparison::OrMore => rhs.div_ceil(den_minus_num),
                Comparison::MoreThan => rhs / den_minus_num + 1,
            };
            u32::try_from(needed).ok()
        });
        match (abs_min, bright_min) {
            (Some(a), Some(b)) => Some(a.min(b).max(1)),
            (Some(a), None) => Some(a.max(1)),
            (None, Some(b)) => Some(b.max(1)),
            (None, None) => None,
        }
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
        if contrast.numerator == 1
            && contrast.denominator == 17
            && contrast.comparison == Comparison::OrMore
            && brighter <= u32::MAX / 9
        {
            // (b - d) * 17 >= (b + d) * 1 <=> 16b >= 18d <=> 8b >= 9d.
            return brighter * 8 >= darker * 9;
        }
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

/// Once a pixel has a direction, only the active end of its excursion
/// matters. A changed sample at that end qualifies again, but the open
/// interval between it and the reversal threshold `step` leaves the state alone.
/// Before the first turn, preserve samples that extend either end.
/// Caller must ensure `1 <= step <= 2^28` and all luminances are photometric (`<= 655_360_000`).
#[inline]
fn turn_mask_step(extrema: &[Extrema], before: &[u32], now: &[u32], step: u32) -> u64 {
    let mut flags = [0_u8; 64];
    let step_pair = (u64::from(step) - 1) * 0x0001_0000_0001;
    for (((out, ext), &b), &v) in flags.iter_mut().zip(extrema).zip(before).zip(now) {
        const MID: u64 = 0x4000_0000_4000_0000;
        let input = u64::from(v) | ((EXTREMA_MASK - u64::from(v)) << 32);
        let delta = (ext.0 ^ EXTREMA_MASK).wrapping_add(input);
        let adjusted = delta.wrapping_sub(step_pair);
        let kept = (delta ^ adjusted) | (ext.0 >> 1);
        *out = u8::from(v != b) & u8::from((kept & MID) != MID);
    }
    pack_flags_64(&flags, extrema.len().min(before.len()).min(now.len()))
}

#[inline]
fn turn_mask(extrema: &[Extrema], before: &[u32], now: &[u32]) -> u64 {
    const STEP: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    turn_mask_step(extrema, before, now, STEP)
}

/// For a shared history, each masked sample after the first turn either
/// reaches the active end again or reverses by at least the threshold.
/// The limited rule also ignores reversals above its darker-state cutoff.
#[inline]
fn masked_turn<const LIMITED: bool>(
    state: &mut Extrema,
    prior: u32,
    value: u32,
) -> Option<Direction> {
    const STEP: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const MAX: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2 - 1;
    if state.dir_code() == DIR_NONE || (LIMITED && value > MAX) {
        return advance_extrema_absolute(
            state,
            prior,
            value,
            STEP,
            if LIMITED { MAX } else { u32::MAX },
        );
    }
    let up = value > prior;
    let rise = Extrema::pack(state.low(), value, DIR_RISING);
    let fall = Extrema::pack(value, state.high(), DIR_FALLING);
    *state = if up { rise } else { fall };
    Some(if up {
        Direction::Rising
    } else {
        Direction::Falling
    })
}

/// Check the short reading only when the longer excursion qualifies.
/// The most extreme of the last two luminances on the same leg is
/// bounded by the retained turning point.
#[expect(
    clippy::too_many_arguments,
    reason = "extrema state, long/short transition planes, prior luminance slices and optional masks"
)]
pub(crate) fn detect_short_turns(
    states: &mut [Extrema],
    transitions: [&mut [Option<Direction>]; 2],
    clear: [bool; 2],
    older: &[u32],
    before: &[u32],
    now: &[u32],
    changed_mask: Option<&[u64]>,
    mut tr_masks: Option<[&mut [u64]; 2]>,
) -> (bool, bool, bool) {
    const CHANGE: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const CUTOFF: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2;
    let [long, short] = transitions;
    if clear[0] {
        long.fill(None);
    }
    if clear[1] {
        short.fill(None);
    }
    let mut present = false;
    let mut gradual = false;
    let mut recent = false;
    let len = states
        .len()
        .min(before.len())
        .min(now.len())
        .min(older.len())
        .min(long.len())
        .min(short.len());
    for (block_idx, ((((state, prev), cur), old_blk), (long_blk, short_blk))) in states[..len]
        .chunks_mut(64)
        .zip(before[..len].chunks(64))
        .zip(now[..len].chunks(64))
        .zip(older[..len].chunks(64))
        .zip(long[..len].chunks_mut(64).zip(short[..len].chunks_mut(64)))
        .enumerate()
    {
        if let Some(masks) = changed_mask {
            if masks[block_idx] == 0 {
                if let Some([lm, sm]) = tr_masks.as_mut() {
                    lm[block_idx] = 0;
                    sm[block_idx] = 0;
                }
                continue;
            }
        } else if same(prev, cur) {
            if let Some([lm, sm]) = tr_masks.as_mut() {
                lm[block_idx] = 0;
                sm[block_idx] = 0;
            }
            continue;
        }
        let mut mask = turn_mask(state, prev, cur);
        let mut l_mask = 0_u64;
        let mut s_mask = 0_u64;
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let prior = prev[offset];
            let value = cur[offset];
            let event = masked_turn::<true>(&mut state[offset], prior, value);
            if event.is_none() {
                continue;
            }
            let bit = 1_u64 << offset;
            long_blk[offset] = event;
            l_mask |= bit;
            present = true;
            gradual |= state[offset].origin() != prior;
            let old = old_blk[offset];
            let origin = if prior < value {
                prior.min(old)
            } else {
                prior.max(old)
            };
            if value.abs_diff(origin) >= CHANGE && value.min(origin) < CUTOFF {
                short_blk[offset] = event;
                s_mask |= bit;
                recent = true;
            }
        }
        if let Some([lm, sm]) = tr_masks.as_mut() {
            lm[block_idx] = l_mask;
            sm[block_idx] = s_mask;
        }
    }
    (present, gradual, recent)
}

pub(crate) struct TurningBand<'a> {
    pub(crate) extrema: &'a mut [Extrema],
    pub(crate) transitions: &'a mut [Option<Direction>],
    pub(crate) origins: &'a mut [u32],
    pub(crate) clear: bool,
}

pub(crate) fn restore_turns(dst: &mut [Extrema], src: &[Extrema], split: &[u64]) {
    for ((out, orig), &mask) in dst.chunks_mut(64).zip(src.chunks(64)).zip(split) {
        if mask == 0 {
            out.copy_from_slice(orig);
        } else {
            for (i, (d, &s)) in out.iter_mut().zip(orig).enumerate() {
                if mask >> i & 1 == 0 {
                    *d = s;
                }
            }
        }
    }
}

fn different_extrema(a: &[Extrema], b: &[Extrema]) -> u64 {
    let mut mask = 0;
    for (k, (x, y)) in a.iter().zip(b).enumerate() {
        mask |= u64::from(x.0 != y.0) << k;
    }
    mask
}

pub(crate) fn detect_turns(
    mut bands: [TurningBand<'_>; 2],
    split: &mut [u64],
    first: bool,
    before: &[u32],
    now: &[u32],
    mut visit: impl FnMut(usize, u32, u32, Direction),
) -> [(bool, bool); 2] {
    const CHANGE: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const CUTOFF: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2;
    for band in &mut bands {
        if band.clear {
            band.transitions.fill(None);
        }
    }
    let [lim, all] = &mut bands;
    let mut found = [(false, false); 2];
    for (block, ((prev, cur), different)) in
        before.chunks(64).zip(now.chunks(64)).zip(split).enumerate()
    {
        let start = block * 64;
        let a = &mut lim.extrema[start..start + cur.len()];
        let b = &mut all.extrema[start..start + cur.len()];
        if first {
            *different = different_extrema(a, b);
        }
        if same(prev, cur) {
            continue;
        }
        let mask = turn_mask(a, prev, cur);
        let mut shared = mask & !*different;
        let mut separate_pixels = *different;
        while shared != 0 {
            let k = shared.trailing_zeros() as usize;
            shared &= shared - 1;
            let old = prev[k];
            let v = cur[k];
            let mut next = a[k];
            if let Some(dir) = masked_turn::<false>(&mut next, old, v) {
                let origin = next.origin();
                if v.min(origin) >= CUTOFF {
                    separate_pixels |= 1_u64 << k;
                    continue;
                }
                let pix = start + k;
                lim.transitions[pix] = Some(dir);
                all.transitions[pix] = Some(dir);
                lim.origins[pix] = origin;
                all.origins[pix] = origin;
                found[0].0 = true;
                found[1].0 = true;
                found[0].1 |= origin != old;
                found[1].1 |= origin != old;
                visit(pix, old, v, dir);
            }
            a[k] = next;
        }
        let mut mask = separate_pixels;
        while mask != 0 {
            let k = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let old = prev[k];
            let v = cur[k];
            if old == v {
                continue;
            }
            let pix = start + k;
            let bit = 1_u64 << k;
            let separate = (*different & bit) != 0;
            let mut next = if separate { b[k] } else { a[k] };
            let event = advance_extrema_absolute(&mut next, old, v, CHANGE, u32::MAX);
            // Without a transition the unlimited update is also valid
            // under the cutoff. A bright-to-bright transition is the
            // first point at which identical histories can diverge.
            let mut common = !separate;
            if let Some(direction) = event {
                let origin = next.origin();
                all.transitions[pix] = event;
                all.origins[pix] = origin;
                found[1].0 = true;
                found[1].1 |= origin != old;
                visit(pix, old, v, direction);
                common &= v.min(origin) < CUTOFF;
                if common {
                    lim.transitions[pix] = event;
                    lim.origins[pix] = origin;
                    found[0].0 = true;
                    found[0].1 |= origin != old;
                }
            }
            if common {
                a[k] = next;
                continue;
            }
            let limited = advance_extrema_absolute(&mut a[k], old, v, CHANGE, CUTOFF - 1);
            if limited.is_some() {
                let origin = a[k].origin();
                lim.transitions[pix] = limited;
                lim.origins[pix] = origin;
                found[0].0 = true;
                found[0].1 |= origin != old;
            }
            if next.0 == a[k].0 {
                *different &= !bit;
            } else {
                *different |= bit;
                b[k] = next;
            }
        }
    }
    found
}

/// Packs the first `len` of 64 flags, each 0 or 1, into the low bits of a mask.
#[inline]
pub(crate) fn pack_flags_64(flags: &[u8; 64], len: usize) -> u64 {
    let mut mask = 0_u64;
    for (eighth, bytes) in flags.as_chunks::<8>().0.iter().enumerate() {
        // Each 0/1 byte lands in its own bit of the top byte, with no carries.
        let packed = u64::from_le_bytes(*bytes).wrapping_mul(0x0102_0408_1020_4080) >> 56;
        mask |= packed << (8 * eighth);
    }
    if len < 64 {
        mask & ((1_u64 << len) - 1)
    } else {
        mask
    }
}

/// The numbers of rising and falling transitions.
pub(crate) fn count_directions(transitions: &[Option<Direction>]) -> [usize; 2] {
    let mut counts = [0_usize; 2];
    // A count of at most 255 fits a byte.
    for chunk in transitions.chunks(255) {
        let mut r = 0_u8;
        let mut f = 0_u8;
        for &t in chunk {
            r += u8::from(t == Some(Direction::Rising));
            f += u8::from(t == Some(Direction::Falling));
        }
        counts[0] += usize::from(r);
        counts[1] += usize::from(f);
    }
    counts
}

/// A mask of the transitions present among up to 64 pixels.
#[inline]
pub(crate) fn transitions_mask(block: &[Option<Direction>]) -> u64 {
    let mut flags = [0_u8; 64];
    for (flag, transition) in flags.iter_mut().zip(block) {
        *flag = u8::from(transition.is_some());
    }
    pack_flags_64(&flags, block.len())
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
    sparse_origins: bool,
) -> Option<bool> {
    let fast = FastCritical::new(critical);
    if fast.bright.is_none() {
        let Some((change, max_dark)) = fast.absolute_only() else {
            transitions.fill(None);
            if !sparse_origins && let Some(out) = origins {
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
                sparse_origins,
            )),
            [first, second] => Some(short_two_absolute(
                now,
                first,
                second,
                change,
                max_dark,
                transitions,
                origins,
                sparse_origins,
            )),
            _ => None,
        };
    }
    match earlier {
        [first] => Some(short_one_general(
            now,
            first,
            fast,
            transitions,
            origins,
            sparse_origins,
        )),
        [first, second] => Some(short_two_general(
            now,
            first,
            second,
            fast,
            transitions,
            origins,
            sparse_origins,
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
    sparse_origins: bool,
) -> bool {
    const BLOCK: usize = 64;
    let mut any = false;
    match origins {
        Some(out) if sparse_origins => {
            for (((now_blk, bef_blk), tr_blk), org_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
                .zip(out.chunks_mut(BLOCK))
            {
                let min_change = change.max(1);
                let mut block_has_change = false;
                for (&v, &before) in now_blk.iter().zip(bef_blk) {
                    block_has_change |= v.abs_diff(before) >= min_change;
                }
                if !block_has_change {
                    tr_blk.fill(None);
                    continue;
                }
                for (((&v, &before), dir), origin) in
                    now_blk.iter().zip(bef_blk).zip(tr_blk).zip(org_blk)
                {
                    let up = before < v;
                    let dark = before.min(v);
                    let present = dark <= max_dark && before.abs_diff(v) >= min_change;
                    if present {
                        *dir = Some(if up {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        });
                        *origin = before;
                        any = true;
                    } else {
                        *dir = None;
                    }
                }
            }
        }
        Some(out) => {
            for (((now_blk, bef_blk), tr_blk), org_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
                .zip(out.chunks_mut(BLOCK))
            {
                if same(bef_blk, now_blk) {
                    tr_blk.fill(None);
                    org_blk.copy_from_slice(now_blk);
                    continue;
                }
                for (((&v, &before), dir), origin) in
                    now_blk.iter().zip(bef_blk).zip(tr_blk).zip(org_blk)
                {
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
        }
        None => {
            for ((now_blk, bef_blk), tr_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
            {
                let min_change = change.max(1);
                let mut block_has_change = false;
                for (&v, &before) in now_blk.iter().zip(bef_blk) {
                    block_has_change |= v.abs_diff(before) >= min_change;
                }
                if !block_has_change {
                    tr_blk.fill(None);
                    continue;
                }
                for ((&v, &before), dir) in now_blk.iter().zip(bef_blk).zip(tr_blk) {
                    let up = before < v;
                    let dark = before.min(v);
                    let present = dark <= max_dark && before.abs_diff(v) >= min_change;
                    *dir = present.then_some(if up {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    });
                    any |= present;
                }
            }
        }
    }
    any
}

#[expect(
    clippy::too_many_arguments,
    reason = "newest and two earlier slices, threshold bounds, output slices and sparse flag"
)]
#[expect(
    clippy::too_many_lines,
    reason = "per-pixel two-step scan kept whole so each pixel loads its three samples once (ADR 0310)"
)]
fn short_two_absolute(
    now: &[u32],
    first: &[u32],
    second: &[u32],
    change: u32,
    max_dark: u32,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    sparse_origins: bool,
) -> bool {
    // The nearest sample sets the direction. With two samples only the extremum in
    // that direction can move the origin, so the second sample needs no search loop.
    const BLOCK: usize = 64;
    let mut any = false;
    match origins {
        Some(out) if sparse_origins => {
            for ((((now_blk, bef_blk), old_blk), tr_blk), org_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(second.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
                .zip(out.chunks_mut(BLOCK))
            {
                if same(bef_blk, now_blk) {
                    tr_blk.fill(None);
                    continue;
                }
                for ((((&v, &before), &older), dir), origin) in now_blk
                    .iter()
                    .zip(bef_blk)
                    .zip(old_blk)
                    .zip(tr_blk)
                    .zip(org_blk)
                {
                    let up = before < v;
                    let from = if up {
                        before.min(older)
                    } else {
                        before.max(older)
                    };
                    let present =
                        before != v && from.min(v) <= max_dark && from.abs_diff(v) >= change;
                    if present {
                        *dir = Some(if up {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        });
                        *origin = from;
                        any = true;
                    } else {
                        *dir = None;
                    }
                }
            }
        }
        Some(out) => {
            for ((((now_blk, bef_blk), old_blk), tr_blk), org_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(second.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
                .zip(out.chunks_mut(BLOCK))
            {
                if same(bef_blk, now_blk) {
                    tr_blk.fill(None);
                    org_blk.copy_from_slice(now_blk);
                    continue;
                }
                for ((((&v, &before), &older), dir), origin) in now_blk
                    .iter()
                    .zip(bef_blk)
                    .zip(old_blk)
                    .zip(tr_blk)
                    .zip(org_blk)
                {
                    let up = before < v;
                    let from = if up {
                        before.min(older)
                    } else {
                        before.max(older)
                    };
                    let present =
                        before != v && from.min(v) <= max_dark && from.abs_diff(v) >= change;
                    *dir = present.then_some(if up {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    });
                    *origin = if present { from } else { v };
                    any |= present;
                }
            }
        }
        None => {
            for (((now_blk, bef_blk), old_blk), tr_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(second.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
            {
                if same(bef_blk, now_blk) {
                    tr_blk.fill(None);
                    continue;
                }
                for (((&v, &before), &older), dir) in
                    now_blk.iter().zip(bef_blk).zip(old_blk).zip(tr_blk)
                {
                    let up = before < v;
                    let from = if up {
                        before.min(older)
                    } else {
                        before.max(older)
                    };
                    let present =
                        before != v && from.min(v) <= max_dark && from.abs_diff(v) >= change;
                    *dir = present.then_some(if up {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    });
                    any |= present;
                }
            }
        }
    }
    any
}

#[expect(
    clippy::too_many_lines,
    reason = "per-pixel one-step scan with sparse, dense and absent origin modes sharing one pixel's values (ADR 0310)"
)]
fn short_one_general(
    now: &[u32],
    first: &[u32],
    fast: FastCritical,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    sparse_origins: bool,
) -> bool {
    const BLOCK: usize = 64;
    let trace_sdr = fast.is_trace_1_17().then_some((fast.change, fast.max_dark));
    let min_change = fast.min_change();
    let mut any = false;
    match origins {
        Some(out) if sparse_origins => {
            for (((now_blk, bef_blk), tr_blk), org_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
                .zip(out.chunks_mut(BLOCK))
            {
                if let Some(min_c) = min_change {
                    let mut block_has = false;
                    for (&v, &b) in now_blk.iter().zip(bef_blk) {
                        block_has |= v.abs_diff(b) >= min_c;
                    }
                    if !block_has {
                        tr_blk.fill(None);
                        continue;
                    }
                } else {
                    tr_blk.fill(None);
                    continue;
                }
                for (((&v, &before), dir), origin) in
                    now_blk.iter().zip(bef_blk).zip(tr_blk).zip(org_blk)
                {
                    let up = before < v;
                    let dark = before.min(v);
                    let bright = before.max(v);
                    let present = before != v && fast.is_reached(dark, bright);
                    if present {
                        *dir = Some(if up {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        });
                        *origin = before;
                        any = true;
                    } else {
                        *dir = None;
                    }
                }
            }
        }
        Some(out) => {
            for (((now_blk, bef_blk), tr_blk), org_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
                .zip(out.chunks_mut(BLOCK))
            {
                if same(bef_blk, now_blk) {
                    tr_blk.fill(None);
                    org_blk.copy_from_slice(now_blk);
                    continue;
                }
                for (((&v, &before), dir), origin) in
                    now_blk.iter().zip(bef_blk).zip(tr_blk).zip(org_blk)
                {
                    let up = before < v;
                    let dark = before.min(v);
                    let bright = before.max(v);
                    let present = before != v && fast.is_reached(dark, bright);
                    *dir = present.then_some(if up {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    });
                    *origin = if present { before } else { v };
                    any |= present;
                }
            }
        }
        None => {
            if let Some((Some(change), Some(max_dark))) = trace_sdr {
                let min_c = min_change.unwrap_or(1);
                for ((now_blk, bef_blk), tr_blk) in now
                    .chunks(BLOCK)
                    .zip(first.chunks(BLOCK))
                    .zip(transitions.chunks_mut(BLOCK))
                {
                    let mut block_has = false;
                    let mut max_v = 0_u32;
                    for (&v, &b) in now_blk.iter().zip(bef_blk) {
                        block_has |= v.abs_diff(b) >= min_c;
                        max_v = max_v.max(v).max(b);
                    }
                    if !block_has {
                        tr_blk.fill(None);
                        continue;
                    }
                    if max_v <= u32::MAX / 9 {
                        for ((&v, &before), dir) in now_blk.iter().zip(bef_blk).zip(tr_blk) {
                            let up = before < v;
                            let dark = before.min(v);
                            let bright = before.max(v);
                            let reached = if dark <= max_dark {
                                bright - dark >= change
                            } else {
                                bright * 8 >= dark * 9
                            };
                            let present = before != v && reached;
                            *dir = present.then_some(if up {
                                Direction::Rising
                            } else {
                                Direction::Falling
                            });
                            any |= present;
                        }
                    } else {
                        for ((&v, &before), dir) in now_blk.iter().zip(bef_blk).zip(tr_blk) {
                            let up = before < v;
                            let dark = before.min(v);
                            let bright = before.max(v);
                            let present = before != v && fast.is_reached(dark, bright);
                            *dir = present.then_some(if up {
                                Direction::Rising
                            } else {
                                Direction::Falling
                            });
                            any |= present;
                        }
                    }
                }
                return any;
            }
            for ((now_blk, bef_blk), tr_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
            {
                if let Some(min_c) = min_change {
                    let mut block_has = false;
                    for (&v, &b) in now_blk.iter().zip(bef_blk) {
                        block_has |= v.abs_diff(b) >= min_c;
                    }
                    if !block_has {
                        tr_blk.fill(None);
                        continue;
                    }
                } else {
                    tr_blk.fill(None);
                    continue;
                }
                for ((&v, &before), dir) in now_blk.iter().zip(bef_blk).zip(tr_blk) {
                    let up = before < v;
                    let dark = before.min(v);
                    let bright = before.max(v);
                    let present = before != v && fast.is_reached(dark, bright);
                    *dir = present.then_some(if up {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    });
                    any |= present;
                }
            }
        }
    }
    any
}

#[expect(
    clippy::too_many_lines,
    reason = "per-pixel two-step scan with sparse, dense and absent origin modes sharing one pixel's values (ADR 0310)"
)]
fn short_two_general(
    now: &[u32],
    first: &[u32],
    second: &[u32],
    fast: FastCritical,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    sparse_origins: bool,
) -> bool {
    const BLOCK: usize = 64;
    let trace_sdr = fast.is_trace_1_17().then_some((fast.change, fast.max_dark));
    let min_change = fast.min_change();
    let mut any = false;
    match origins {
        Some(out) if sparse_origins => {
            for ((((now_blk, bef_blk), old_blk), tr_blk), org_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(second.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
                .zip(out.chunks_mut(BLOCK))
            {
                if let Some(min_c) = min_change {
                    let mut block_has = false;
                    for ((&v, &b), &o) in now_blk.iter().zip(bef_blk).zip(old_blk) {
                        block_has |=
                            (b != v) & ((v.abs_diff(b) >= min_c) | (v.abs_diff(o) >= min_c));
                    }
                    if !block_has {
                        tr_blk.fill(None);
                        continue;
                    }
                } else {
                    tr_blk.fill(None);
                    continue;
                }
                for ((((&v, &before), &older), dir), origin) in now_blk
                    .iter()
                    .zip(bef_blk)
                    .zip(old_blk)
                    .zip(tr_blk)
                    .zip(org_blk)
                {
                    let up = before < v;
                    let from = if up {
                        before.min(older)
                    } else {
                        before.max(older)
                    };
                    let dark = from.min(v);
                    let bright = from.max(v);
                    let present = before != v && fast.is_reached(dark, bright);
                    if present {
                        *dir = Some(if up {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        });
                        *origin = from;
                        any = true;
                    } else {
                        *dir = None;
                    }
                }
            }
        }
        Some(out) => {
            for ((((now_blk, bef_blk), old_blk), tr_blk), org_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(second.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
                .zip(out.chunks_mut(BLOCK))
            {
                if same(bef_blk, now_blk) {
                    tr_blk.fill(None);
                    org_blk.copy_from_slice(now_blk);
                    continue;
                }
                for ((((&v, &before), &older), dir), origin) in now_blk
                    .iter()
                    .zip(bef_blk)
                    .zip(old_blk)
                    .zip(tr_blk)
                    .zip(org_blk)
                {
                    let up = before < v;
                    let from = if up {
                        before.min(older)
                    } else {
                        before.max(older)
                    };
                    let dark = from.min(v);
                    let bright = from.max(v);
                    let present = before != v && fast.is_reached(dark, bright);
                    *dir = present.then_some(if up {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    });
                    *origin = if present { from } else { v };
                    any |= present;
                }
            }
        }
        None => {
            if let Some((Some(change), Some(max_dark))) = trace_sdr {
                for (((now_blk, bef_blk), old_blk), tr_blk) in now
                    .chunks(BLOCK)
                    .zip(first.chunks(BLOCK))
                    .zip(second.chunks(BLOCK))
                    .zip(transitions.chunks_mut(BLOCK))
                {
                    if same(bef_blk, now_blk) {
                        tr_blk.fill(None);
                        continue;
                    }
                    let max_v = now_blk
                        .iter()
                        .chain(bef_blk)
                        .chain(old_blk)
                        .copied()
                        .fold(0_u32, u32::max);
                    if max_v <= u32::MAX / 9 {
                        for (((&v, &before), &older), dir) in
                            now_blk.iter().zip(bef_blk).zip(old_blk).zip(tr_blk)
                        {
                            let up = before < v;
                            let from = if up {
                                before.min(older)
                            } else {
                                before.max(older)
                            };
                            let dark = from.min(v);
                            let bright = from.max(v);
                            let reached = if dark <= max_dark {
                                bright - dark >= change
                            } else {
                                bright * 8 >= dark * 9
                            };
                            let present = before != v && reached;
                            *dir = present.then_some(if up {
                                Direction::Rising
                            } else {
                                Direction::Falling
                            });
                            any |= present;
                        }
                    } else {
                        for (((&v, &before), &older), dir) in
                            now_blk.iter().zip(bef_blk).zip(old_blk).zip(tr_blk)
                        {
                            let up = before < v;
                            let from = if up {
                                before.min(older)
                            } else {
                                before.max(older)
                            };
                            let dark = from.min(v);
                            let bright = from.max(v);
                            let present = before != v && fast.is_reached(dark, bright);
                            *dir = present.then_some(if up {
                                Direction::Rising
                            } else {
                                Direction::Falling
                            });
                            any |= present;
                        }
                    }
                }
                return any;
            }
            for (((now_blk, bef_blk), old_blk), tr_blk) in now
                .chunks(BLOCK)
                .zip(first.chunks(BLOCK))
                .zip(second.chunks(BLOCK))
                .zip(transitions.chunks_mut(BLOCK))
            {
                if same(bef_blk, now_blk) {
                    tr_blk.fill(None);
                    continue;
                }
                for (((&v, &before), &older), dir) in
                    now_blk.iter().zip(bef_blk).zip(old_blk).zip(tr_blk)
                {
                    let up = before < v;
                    let from = if up {
                        before.min(older)
                    } else {
                        before.max(older)
                    };
                    let dark = from.min(v);
                    let bright = from.max(v);
                    let present = before != v && fast.is_reached(dark, bright);
                    *dir = present.then_some(if up {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    });
                    any |= present;
                }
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
    if let Some(any) = short_lookback(now, earlier, critical, transitions, None, false) {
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
#[cfg(test)]
pub(crate) fn detect_with_origins(
    now: &[u32],
    earlier: &[&[u32]],
    critical: CriticalDifference,
    transitions: &mut [Option<Direction>],
    origins: &mut [u32],
) -> bool {
    if let Some(any) = short_lookback(now, earlier, critical, transitions, Some(origins), false) {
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

/// Like [`detect_with_origins`], writing `origins[pixel]` only where `transitions[pixel]`
/// is `Some(...)`. Every analysis consumer (`RunStrengths::record`, `SceneChanges::record`)
/// reads `origins` strictly where a transition occurred, avoiding full-frame origin writes.
pub(crate) fn detect_with_sparse_origins(
    now: &[u32],
    earlier: &[&[u32]],
    critical: CriticalDifference,
    transitions: &mut [Option<Direction>],
    origins: &mut [u32],
) -> bool {
    if let Some(any) = short_lookback(now, earlier, critical, transitions, Some(origins), true) {
        return any;
    }
    if earlier.is_empty() {
        transitions.fill(None);
        return false;
    }
    let mut any = false;
    for (pixel, ((&luminance, transition_of_pixel), origin)) in
        now.iter().zip(transitions).zip(origins).enumerate()
    {
        let found = measured_at(luminance, pixel, earlier, critical);
        if let Some(found) = found {
            any = true;
            *transition_of_pixel = Some(found.direction);
            *origin = found.origin;
        } else {
            *transition_of_pixel = None;
        }
    }
    any
}

/// Bits `0..30` store the low turning point and bits `32..62` the high one.
/// Bit 31 marks a rise and bit 63 a fall. Both are clear before the first turn.
///
/// Every luminance produced by [`crate::photometry::Photometer`] is at most
/// `10,000 * 65,536 = 655,360,000 < 2^30`, so both extrema fit in 30 bits.
/// Keeping a turning point avoids retaining every frame of a slow WCAG
/// luminance change (`docs/adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Extrema(u64);

const EXTREMA_MASK: u64 = (1_u64 << 30) - 1;
const DIR_SHIFT: u32 = 31;
const DIR_NONE: u32 = 0;
const DIR_RISING: u32 = 1;
const DIR_FALLING: u32 = 2;

// Tighter than the 12-byte unpacked layout, saving 33% bandwidth & RAM per stage.
const _: () = assert!(size_of::<Extrema>() == 8);

impl Extrema {
    #[inline]
    const fn pack(low: u32, high: u32, dir: u32) -> Self {
        Self(
            (low as u64)
                | ((high as u64) << 32)
                | (((dir & 1) as u64) << DIR_SHIFT)
                | (((dir >> 1) as u64) << 63),
        )
    }

    #[inline]
    const fn low(self) -> u32 {
        (self.0 & EXTREMA_MASK) as u32
    }

    #[inline]
    const fn high(self) -> u32 {
        ((self.0 >> 32) & EXTREMA_MASK) as u32
    }

    #[inline]
    const fn dir_code(self) -> u32 {
        ((self.0 >> DIR_SHIFT) & 1) as u32 | ((self.0 >> 62) & 2) as u32
    }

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
            *self = Self::pack(now, now, DIR_NONE);
            return None;
        };
        if before == now {
            return None;
        }
        let mut low = self.low();
        let mut high = self.high();
        let mut dir = self.dir_code();
        let out = match dir {
            DIR_RISING => {
                if now < high && critical.is_reached(now, high) {
                    low = now;
                    dir = DIR_FALLING;
                    Some(Direction::Falling)
                } else if now >= high {
                    high = now;
                    critical.is_reached(low, now).then_some(Direction::Rising)
                } else {
                    None
                }
            }
            DIR_FALLING => {
                if now > low && critical.is_reached(low, now) {
                    high = now;
                    dir = DIR_RISING;
                    Some(Direction::Rising)
                } else if now <= low {
                    low = now;
                    critical.is_reached(now, high).then_some(Direction::Falling)
                } else {
                    None
                }
            }
            _ => {
                low = low.min(now);
                high = high.max(now);
                if now > before && critical.is_reached(low, now) {
                    high = now;
                    dir = DIR_RISING;
                    Some(Direction::Rising)
                } else if now < before && critical.is_reached(now, high) {
                    low = now;
                    dir = DIR_FALLING;
                    Some(Direction::Falling)
                } else {
                    None
                }
            }
        };
        *self = Self::pack(low, high, dir);
        out
    }

    /// The qualifying turning point from which the current change is measured.
    pub(crate) const fn origin(self) -> u32 {
        if self.dir_code() == DIR_FALLING {
            self.high()
        } else {
            self.low()
        }
    }

    /// Like `Extrema::advance` for a changed sample (`before != now`) using [`FastCritical`].
    #[inline]
    fn advance_fast(&mut self, before: u32, now: u32, fast: FastCritical) -> Option<Direction> {
        let low = self.low();
        let high = self.high();
        match self.dir_code() {
            DIR_RISING => {
                if now < high {
                    if fast.is_reached(now, high) {
                        *self = Self::pack(now, high, DIR_FALLING);
                        Some(Direction::Falling)
                    } else {
                        None
                    }
                } else {
                    if now > high {
                        *self = Self::pack(low, now, DIR_RISING);
                    }
                    fast.is_reached(low, now).then_some(Direction::Rising)
                }
            }
            DIR_FALLING => {
                if now > low {
                    if fast.is_reached(low, now) {
                        *self = Self::pack(low, now, DIR_RISING);
                        Some(Direction::Rising)
                    } else {
                        None
                    }
                } else {
                    if now < low {
                        *self = Self::pack(now, high, DIR_FALLING);
                    }
                    fast.is_reached(now, high).then_some(Direction::Falling)
                }
            }
            _ => {
                let mut new_low = low.min(now);
                let mut new_high = high.max(now);
                let (dir, out) = if now > before && fast.is_reached(new_low, now) {
                    new_high = now;
                    (DIR_RISING, Some(Direction::Rising))
                } else if now < before && fast.is_reached(now, new_high) {
                    new_low = now;
                    (DIR_FALLING, Some(Direction::Falling))
                } else {
                    (DIR_NONE, None)
                };
                let packed = Self::pack(new_low, new_high, dir);
                if packed.0 != self.0 {
                    *self = packed;
                }
                out
            }
        }
    }
}

/// Advances adjacent-extrema luminance detection on one band, optionally writing `origins` in the
/// same pass to avoid a second full-frame memory sweep.
#[cfg(test)]
pub(crate) fn detect_extrema_band(
    extrema: &mut [Extrema],
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    before: Option<&[u32]>,
    now: &[u32],
    critical: CriticalDifference,
) -> bool {
    detect_extrema_band_mode(
        extrema,
        transitions,
        origins,
        before,
        now,
        critical,
        false,
        true,
    )
    .0
}

/// Like [`detect_extrema_band`], writing `origins[i]` only where `transitions[i]` is `Some`,
/// skipping redundant `None` clears when `!prev_band_any`, and returning `(any, any_gradual)`
/// where `any_gradual` reports whether any emitted transition's origin differed from `before`.
pub(crate) fn detect_extrema_band_sparse(
    extrema: &mut [Extrema],
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    before: Option<&[u32]>,
    now: &[u32],
    critical: CriticalDifference,
    prev_band_any: bool,
) -> (bool, bool) {
    detect_extrema_band_mode(
        extrema,
        transitions,
        origins,
        before,
        now,
        critical,
        true,
        prev_band_any,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "band slices, previous/current luminance, threshold, sparse mode and previous-band hint"
)]
fn detect_extrema_band_mode(
    extrema: &mut [Extrema],
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    before: Option<&[u32]>,
    now: &[u32],
    critical: CriticalDifference,
    sparse_origins: bool,
    prev_band_any: bool,
) -> (bool, bool) {
    let Some(before) = before else {
        for ((state, transition), &value) in extrema.iter_mut().zip(transitions).zip(now) {
            *state = Extrema::pack(value, value, DIR_NONE);
            *transition = None;
        }
        if !sparse_origins && let Some(origins) = origins {
            origins.copy_from_slice(now);
        }
        return (false, false);
    };
    let fast = FastCritical::new(critical);
    if let Some((change, max_dark)) = fast.absolute_only() {
        return detect_extrema_band_absolute(
            extrema,
            transitions,
            origins,
            before,
            now,
            change,
            max_dark,
            sparse_origins,
            prev_band_any,
        );
    }
    detect_extrema_band_inner(
        extrema,
        transitions,
        origins,
        before,
        now,
        fast.min_change(),
        sparse_origins,
        prev_band_any,
        |s, b, v| s.advance_fast(b, v, fast),
    )
}

/// 64-pixel block adjacent-extrema detector for absolute-only rules with fast
/// unchanged-pixel and in-range no-op skips on the 8-byte packed `Extrema`.
#[inline]
fn advance_extrema_absolute(
    state: &mut Extrema,
    b: u32,
    v: u32,
    change: u32,
    max_dark: u32,
) -> Option<Direction> {
    let l = state.low();
    let h = state.high();
    match state.dir_code() {
        DIR_RISING => {
            if v < h {
                if v <= max_dark && h - v >= change {
                    *state = Extrema::pack(v, h, DIR_FALLING);
                    Some(Direction::Falling)
                } else {
                    None
                }
            } else {
                if v > h {
                    *state = Extrema::pack(l, v, DIR_RISING);
                }
                (l <= max_dark && v - l >= change).then_some(Direction::Rising)
            }
        }
        DIR_FALLING => {
            if v > l {
                if l <= max_dark && v - l >= change {
                    *state = Extrema::pack(l, v, DIR_RISING);
                    Some(Direction::Rising)
                } else {
                    None
                }
            } else {
                if v < l {
                    *state = Extrema::pack(v, h, DIR_FALLING);
                }
                (v <= max_dark && h - v >= change).then_some(Direction::Falling)
            }
        }
        _ => {
            let nl = l.min(v);
            let nh = h.max(v);
            if v > b && nl <= max_dark && v - nl >= change {
                *state = Extrema::pack(nl, v, DIR_RISING);
                Some(Direction::Rising)
            } else if v < b && v <= max_dark && nh - v >= change {
                *state = Extrema::pack(v, nh, DIR_FALLING);
                Some(Direction::Falling)
            } else {
                if nl != l || nh != h {
                    *state = Extrema::pack(nl, nh, DIR_NONE);
                }
                None
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "band slices, absolute threshold parameters, sparse-origin mode and previous-band hint"
)]
#[expect(
    clippy::too_many_lines,
    reason = "per-pixel extrema update and transition test share one pixel's values (ADR 0310)"
)]
fn detect_extrema_band_absolute(
    extrema: &mut [Extrema],
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    before: &[u32],
    now: &[u32],
    change: u32,
    max_dark: u32,
    sparse_origins: bool,
    prev_band_any: bool,
) -> (bool, bool) {
    const BLOCK: usize = 64;
    let mut any = false;
    let mut any_gradual = false;
    // Every photometric luminance is <= 655_360_000 < 2^30 - 2^28, so `turn_mask_step`
    // cannot borrow between lanes when `1 <= change <= 2^28`.
    let can_turn_mask = (1..=(1_u32 << 28)).contains(&change);
    match origins {
        Some(origins) if sparse_origins => {
            for ((((ext_blk, tr_blk), org_blk), bef_blk), now_blk) in extrema
                .chunks_mut(BLOCK)
                .zip(transitions.chunks_mut(BLOCK))
                .zip(origins.chunks_mut(BLOCK))
                .zip(before.chunks(BLOCK))
                .zip(now.chunks(BLOCK))
            {
                if prev_band_any {
                    tr_blk.fill(None);
                }
                if same(bef_blk, now_blk) {
                    continue;
                }
                if can_turn_mask {
                    let mut mask = turn_mask_step(ext_blk, bef_blk, now_blk, change);
                    while mask != 0 {
                        let k = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        let dir = advance_extrema_absolute(
                            &mut ext_blk[k],
                            bef_blk[k],
                            now_blk[k],
                            change,
                            max_dark,
                        );
                        if dir.is_some() {
                            let origin = ext_blk[k].origin();
                            tr_blk[k] = dir;
                            org_blk[k] = origin;
                            any = true;
                            any_gradual |= origin != bef_blk[k];
                        }
                    }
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
                        continue;
                    }
                    let dir = advance_extrema_absolute(state, b, v, change, max_dark);
                    if dir.is_some() {
                        let origin = state.origin();
                        *tr = dir;
                        *org = origin;
                        any = true;
                        any_gradual |= origin != b;
                    }
                }
            }
        }
        Some(origins) => {
            for ((((ext_blk, tr_blk), org_blk), bef_blk), now_blk) in extrema
                .chunks_mut(BLOCK)
                .zip(transitions.chunks_mut(BLOCK))
                .zip(origins.chunks_mut(BLOCK))
                .zip(before.chunks(BLOCK))
                .zip(now.chunks(BLOCK))
            {
                if same(bef_blk, now_blk) {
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
                    let l = state.low();
                    let h = state.high();
                    if can_turn_mask && v.wrapping_sub(l) < change && h.wrapping_sub(v) < change {
                        *tr = None;
                        *org = v;
                        continue;
                    }
                    let dir = advance_extrema_absolute(state, b, v, change, max_dark);
                    *tr = dir;
                    if dir.is_some() {
                        let origin = state.origin();
                        *org = origin;
                        any = true;
                        any_gradual |= origin != b;
                    } else {
                        *org = v;
                    }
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
                if prev_band_any {
                    tr_blk.fill(None);
                }
                if same(bef_blk, now_blk) {
                    continue;
                }
                if can_turn_mask {
                    let mut mask = turn_mask_step(ext_blk, bef_blk, now_blk, change);
                    while mask != 0 {
                        let k = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        let dir = advance_extrema_absolute(
                            &mut ext_blk[k],
                            bef_blk[k],
                            now_blk[k],
                            change,
                            max_dark,
                        );
                        if dir.is_some() {
                            tr_blk[k] = dir;
                            any = true;
                            any_gradual |= ext_blk[k].origin() != bef_blk[k];
                        }
                    }
                    continue;
                }
                for (((state, tr), &b), &v) in
                    ext_blk.iter_mut().zip(tr_blk).zip(bef_blk).zip(now_blk)
                {
                    if b == v {
                        continue;
                    }
                    let dir = advance_extrema_absolute(state, b, v, change, max_dark);
                    if dir.is_some() {
                        *tr = dir;
                        any = true;
                        any_gradual |= state.origin() != b;
                    }
                }
            }
        }
    }
    (any, any_gradual)
}

#[expect(
    clippy::too_many_arguments,
    reason = "band slices, min-change skip threshold, sparse mode, previous-band hint and advance fn"
)]
#[expect(
    clippy::too_many_lines,
    reason = "per-pixel extrema update and transition test share one pixel's values (ADR 0310)"
)]
fn detect_extrema_band_inner(
    extrema: &mut [Extrema],
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    before: &[u32],
    now: &[u32],
    min_change: Option<u32>,
    sparse_origins: bool,
    prev_band_any: bool,
    advance: impl Fn(&mut Extrema, u32, u32) -> Option<Direction>,
) -> (bool, bool) {
    const BLOCK: usize = 64;
    let mut any = false;
    let mut any_gradual = false;
    let wrap_change = min_change.filter(|&c| (1..=(1_u32 << 28)).contains(&c));
    match origins {
        Some(origins) if sparse_origins => {
            for ((((ext_blk, tr_blk), org_blk), bef_blk), now_blk) in extrema
                .chunks_mut(BLOCK)
                .zip(transitions.chunks_mut(BLOCK))
                .zip(origins.chunks_mut(BLOCK))
                .zip(before.chunks(BLOCK))
                .zip(now.chunks(BLOCK))
            {
                if prev_band_any {
                    tr_blk.fill(None);
                }
                if same(bef_blk, now_blk) {
                    continue;
                }
                if let Some(change) = wrap_change {
                    let mut mask = turn_mask_step(ext_blk, bef_blk, now_blk, change);
                    while mask != 0 {
                        let k = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        let dir = advance(&mut ext_blk[k], bef_blk[k], now_blk[k]);
                        if dir.is_some() {
                            let origin = ext_blk[k].origin();
                            tr_blk[k] = dir;
                            org_blk[k] = origin;
                            any = true;
                            any_gradual |= origin != bef_blk[k];
                        }
                    }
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
                        continue;
                    }
                    let dir = advance(state, b, v);
                    if dir.is_some() {
                        let origin = state.origin();
                        *tr = dir;
                        *org = origin;
                        any = true;
                        any_gradual |= origin != b;
                    }
                }
            }
        }
        Some(origins) => {
            for ((((ext_blk, tr_blk), org_blk), bef_blk), now_blk) in extrema
                .chunks_mut(BLOCK)
                .zip(transitions.chunks_mut(BLOCK))
                .zip(origins.chunks_mut(BLOCK))
                .zip(before.chunks(BLOCK))
                .zip(now.chunks(BLOCK))
            {
                if same(bef_blk, now_blk) {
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
                    if dir.is_some() {
                        let origin = state.origin();
                        *org = origin;
                        any = true;
                        any_gradual |= origin != b;
                    } else {
                        *org = v;
                    }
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
                if prev_band_any {
                    tr_blk.fill(None);
                }
                if same(bef_blk, now_blk) {
                    continue;
                }
                if let Some(change) = wrap_change {
                    let mut mask = turn_mask_step(ext_blk, bef_blk, now_blk, change);
                    while mask != 0 {
                        let k = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        let dir = advance(&mut ext_blk[k], bef_blk[k], now_blk[k]);
                        if dir.is_some() {
                            tr_blk[k] = dir;
                            any = true;
                            any_gradual |= ext_blk[k].origin() != bef_blk[k];
                        }
                    }
                    continue;
                }
                for (((state, tr), &b), &v) in
                    ext_blk.iter_mut().zip(tr_blk).zip(bef_blk).zip(now_blk)
                {
                    if b == v {
                        continue;
                    }
                    let dir = advance(state, b, v);
                    if dir.is_some() {
                        *tr = dir;
                        any = true;
                        any_gradual |= state.origin() != b;
                    }
                }
            }
        }
    }
    (any, any_gradual)
}

#[cfg(test)]
mod short_lookback_tests {
    use super::{Extrema, detect, detect_extrema_band, detect_with_origins, measured_at};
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
}

#[cfg(test)]
fn test_band<'a>(
    extrema: &'a mut [Extrema],
    transitions: &'a mut [Option<Direction>],
    origins: &'a mut [u32],
    clear: bool,
) -> TurningBand<'a> {
    TurningBand {
        extrema,
        transitions,
        origins,
        clear,
    }
}

#[cfg(test)]
type TestEvents = [Vec<Option<Direction>>; 2];

#[cfg(test)]
fn reference_turns(
    reference: &mut [Vec<Extrema>; 2],
    rules: [CriticalDifference; 2],
    before: &[u32],
    now: &[u32],
) -> ([(bool, bool); 2], TestEvents) {
    let n = now.len();
    let mut summary = [(false, false); 2];
    let mut expected = rules.map(|_| vec![None; n]);

    for (i, v) in now.iter().enumerate() {
        for id in 0..2 {
            let tr = reference[id][i].advance(Some(before[i]), *v, rules[id]);
            expected[id][i] = tr;
            if tr.is_some() {
                summary[id].0 = true;
                summary[id].1 |= reference[id][i].origin() != before[i];
            }
        }
    }
    (summary, expected)
}

#[cfg(test)]
fn fill_turn_frame(seed: &mut u64, frame: usize, before: &[u32], now: &mut [u32]) {
    let cd = LUMINANCE_UNITS_PER_CD_M2;
    let palette = [
        0,
        1,
        20 * cd - 1,
        20 * cd,
        40 * cd,
        141 * cd,
        160 * cd - 1,
        160 * cd,
        180 * cd - 1,
        180 * cd,
        199 * cd,
        200 * cd,
    ];
    for (i, v) in now.iter_mut().enumerate() {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let next = usize::try_from(*seed >> 39).unwrap();
        *v = if frame.is_multiple_of(41) || i / 64 == 1 && frame.is_multiple_of(3) {
            before[i]
        } else if next.is_multiple_of(4) {
            u32::try_from(next).unwrap()
        } else {
            palette[next % palette.len()]
        };
    }
}
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "verifies paired turning-point and short-lookback detectors against scalar rules"
)]
fn shared_turns_and_short_readings_match_the_scalar_rules() {
    let cd = LUMINANCE_UNITS_PER_CD_M2;
    let rules = [Some(160), None].map(|limit| CriticalDifference {
        least_change_cd_m2: 20,
        darker_state_below_cd_m2: limit,
        bright_state_contrast: None,
    });
    let mut seed = 0xbfed_0512_9dad_fc36u64;
    for n in [1usize, 63, 64, 65, 194, 1021] {
        let [mut older, mut before, mut now] = [(); 3].map(|()| vec![0; n]);
        let mut split = vec![0; n.div_ceil(64)];
        let mut reference = rules.map(|_| vec![Extrema::default(); n]);
        let mut states = reference.clone();
        let mut origins = rules.map(|_| vec![0; n]);
        let mut events = rules.map(|_| vec![None; n]);
        let mut prior = [false; 2];
        let mut limited = reference[0].clone();
        let [mut long, mut short] = events.clone();
        let mut clear_short = false;
        for frame in 0_usize..500 {
            fill_turn_frame(&mut seed, frame, &before, &mut now);
            let (summary, expected) = reference_turns(&mut reference, rules, &before, &now);
            let [left, right] = &mut states;
            let [first, second] = &mut events;
            let [a, b] = &mut origins;
            let buffers = [
                test_band(left, first, a, prior[0]),
                test_band(right, second, b, prior[1]),
            ];
            let mut wide = vec![None; n];
            let past = if frame.is_multiple_of(5) {
                &before
            } else {
                &older
            };
            let actual = detect_turns(
                buffers,
                &mut split,
                frame.is_multiple_of(37),
                &before,
                &now,
                |pixel, p, v, direction| {
                    assert_eq!(p, before[pixel]);
                    assert_eq!(v, now[pixel]);
                    let origin = if p < v {
                        p.min(past[pixel])
                    } else {
                        p.max(past[pixel])
                    };
                    if v.abs_diff(origin) >= 20 * cd {
                        wide[pixel] = Some(Measured { direction, origin });
                    }
                },
            );
            let (present, gradual, recent) = detect_short_turns(
                &mut limited,
                [&mut long, &mut short],
                [prior[0], clear_short],
                past,
                &before,
                &now,
                None,
                None,
            );
            assert_eq!((present, gradual), summary[0]);
            assert_eq!(long, expected[0]);
            assert_eq!(recent, short.iter().any(Option::is_some));
            clear_short = recent;
            let [lim, all] = &mut states;
            let mut restored = all.clone();
            restore_turns(&mut restored, lim, &split);
            if frame % 37 == 36 {
                all.clone_from(&restored);
            }
            assert_eq!(summary, actual);
            assert_eq!(events, expected);
            for (id, checked) in [lim.as_slice(), restored.as_slice()]
                .into_iter()
                .enumerate()
            {
                for (i, state) in checked.iter().enumerate() {
                    assert_eq!(
                        state.0, reference[id][i].0,
                        "frame {frame} id {id} pixel {i}"
                    );
                    if expected[id][i].is_some() {
                        assert_eq!(origins[id][i], reference[id][i].origin());
                    }
                    let measured = measured_at(now[i], i, &[&before, past], rules[id]);
                    if id == 0 {
                        assert_eq!(limited[i].0, reference[0][i].0);
                        assert_eq!(measured.map(|event| event.direction), short[i]);
                    } else {
                        assert_eq!(measured, wide[i]);
                    }
                }
            }
            prior = summary.map(|s| s.0);
            core::mem::swap(&mut older, &mut before);
            core::mem::swap(&mut now, &mut before);
        }
    }
}

#[cfg(test)]
mod mask_tests {
    use super::{CriticalDifference, Extrema, LUMINANCE_UNITS_PER_CD_M2, masked_turn, turn_mask};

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

    fn compare<const LIMITED: bool>(frames: &[Vec<u32>]) -> (usize, usize, usize) {
        let critical = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: LIMITED.then_some(160),
            bright_state_contrast: None,
        };
        let mut expected = vec![Extrema::default(); frames[0].len()];
        for (state, &initial) in expected.iter_mut().zip(&frames[0]) {
            state.advance(None, initial, critical);
        }
        let mut actual = expected.clone();
        let mut changed = 0;
        let mut candidates = 0;
        let mut updates = 0;
        for pair in frames.windows(2) {
            for (block, (before, now)) in pair[0].chunks(64).zip(pair[1].chunks(64)).enumerate() {
                let start = block * 64;
                let mask = turn_mask(&actual[start..start + now.len()], before, now);
                for (offset, (&prior, &next)) in before.iter().zip(now).enumerate() {
                    let index = start + offset;
                    let want = expected[index].advance(Some(prior), next, critical);
                    let old = actual[index].0;
                    changed += usize::from(prior != next);
                    let got = if mask & (1 << offset) != 0 {
                        candidates += 1;
                        masked_turn::<LIMITED>(&mut actual[index], prior, next)
                    } else {
                        None
                    };
                    updates += usize::from(actual[index].0 != old);
                    assert_eq!(got, want);
                    assert_eq!(actual[index].0, expected[index].0);
                    assert_eq!(actual[index].origin(), expected[index].origin());
                }
            }
        }
        (changed, candidates, updates)
    }

    #[test]
    fn the_mask_preserves_turns_in_dense_and_sparse_changes() {
        for frames in [dense_frames(131, 24), sparse_frames(131, 24)] {
            for (changed, candidates, updates) in
                [compare::<true>(&frames), compare::<false>(&frames)]
            {
                println!("changed {changed}, candidates {candidates}, updates {updates}");
                assert!(candidates < changed);
            }
        }
    }

    #[test]
    fn packed_turns_match_both_endpoints_at_every_block_length() {
        use super::{DIR_FALLING, DIR_RISING, pack_flags_64};

        const STEP: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
        let mut value = 0x6812_9b7d_u32;
        let mut next = || {
            value ^= value << 13;
            value ^= value >> 17;
            value ^= value << 5;
            value
        };
        let mut states = [Extrema::default(); 64];
        let mut prev = [0_u32; 64];
        let mut now = [0_u32; 64];
        let mut flags = [0_u8; 64];
        // Vary the valid prefix while keeping the unused flags populated.
        for width in (0..=64).cycle().take(25_000) {
            let mut expected = 0_u64;
            for i in 0..64 {
                let low = next() % 640_000_000;
                let high = low + (next() % 10_000_000);
                let dir = next() % 3;
                states[i] = Extrema::pack(low, high, dir);
                assert_eq!(
                    (states[i].low(), states[i].high(), states[i].dir_code()),
                    (low, high, dir)
                );
                let v = match next() % 12 {
                    0 => low,
                    1 => high,
                    2 => low + 1,
                    3 => high + 1,
                    4 => low.saturating_sub(1),
                    5 => high.saturating_sub(1),
                    6 => low + STEP,
                    7 => high.saturating_sub(STEP),
                    8 => low + STEP - 1,
                    9 => high.saturating_sub(STEP - 1),
                    _ => next() % 655_360_001,
                };
                now[i] = v;
                prev[i] = if next().is_multiple_of(5) {
                    v
                } else {
                    next() % 655_360_001
                };
                let from_low = dir != DIR_RISING && (v <= low || v - low >= STEP);
                let from_high = dir != DIR_FALLING && (v >= high || high - v >= STEP);
                flags[i] = u8::from(prev[i] != v && (from_low || from_high));
                expected |= u64::from(flags[i]) << i;
            }
            assert_eq!(turn_mask(&states, &prev, &now), expected);
            let mask = if width == 64 {
                u64::MAX
            } else {
                (1_u64 << width) - 1
            };
            assert_eq!(
                turn_mask(&states[..width], &prev[..width], &now[..width]),
                expected & mask
            );
            assert_eq!(pack_flags_64(&flags, width), expected & mask);
        }
    }

    #[test]
    fn the_mask_keeps_a_return_to_the_extreme_and_an_exact_reversal() {
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let rising = Extrema::pack(100 * cd, 140 * cd, super::DIR_RISING);
        let before = [130 * cd; 3];
        let now = [140 * cd, 120 * cd, 120 * cd + 1];
        assert_eq!(turn_mask(&[rising; 3], &before, &now), 0b011);
        let falling = Extrema::pack(100 * cd, 140 * cd, super::DIR_FALLING);
        let before = [110 * cd; 3];
        let now = [100 * cd, 120 * cd, 120 * cd - 1];
        assert_eq!(turn_mask(&[falling; 3], &before, &now), 0b011);
    }
}
