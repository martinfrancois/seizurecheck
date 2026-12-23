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
        // Two equal luminances are no change, so the least change is one unit at least.
        let change = u32::try_from((u64::from(critical.least_change_cd_m2) * units).max(1)).ok();
        Self {
            change,
            max_dark,
            bright: critical.bright_state_contrast,
            original: critical,
        }
    }

    /// Whether `self.is_reached(d2, b)` always holds whenever `self.is_reached(d1, b)` and
    /// `d2 <= d1 <= b`.
    #[inline]
    fn is_monotonic_dark(self) -> bool {
        let Some(c) = self.bright else {
            return true;
        };
        let Some(max_dark) = self.max_dark else {
            return true;
        };
        let Some(change) = self.change else {
            return false;
        };
        if c.numerator >= c.denominator {
            return true;
        }
        let d_min = u128::from(max_dark) + 1;
        let num = u128::from(c.numerator);
        let den_minus_num = u128::from(c.denominator - c.numerator);
        2 * num * d_min >= u128::from(change) * den_minus_num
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
    pub(crate) fn min_change(self) -> Option<u32> {
        let abs_min = self.change.filter(|_| self.max_dark.is_some());
        let bright_min = self.bright.and_then(|c| {
            if c.numerator == 0 {
                return Some(u32::from(c.comparison == Comparison::MoreThan));
            }
            if c.numerator >= c.denominator {
                // Only black against light has a contrast of 1.
                let black_reaches = c.numerator == c.denominator
                    && c.comparison == Comparison::OrMore
                    && self.max_dark.is_none();
                return black_reaches.then_some(1);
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
        if brighter <= darker {
            return false;
        }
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
/// 16-element (64-byte) padding prefix on `ExtremaVec::other` prevents 4K cache-set aliasing
/// between `active[i]` and `other[i]` on page-aligned band slices (`1920 * 16 * 4 = 30 * 4096`).
const EXTREMA_HI_PAD: usize = 16;

/// 32-element (64-byte) padding prefix on `ExtremaVec::other_q` prevents 4K cache-set aliasing
/// between `active_q[i]` and `other_q[i]`.
const EXTREMA_Q_PAD: usize = 32;

/// All four 16-pixel quarters of a 64-pixel block have permanently left `DIR_NONE`.
const ALL_QUARTERS_DIRECTED: u8 = 0x0F;

/// Structure-of-Arrays (`SoA`) per-pixel adjacent-extrema state using self-describing
/// `(active, other)` encoding (8 B/pixel + 1 B/64-px per-quarter `all_directed` hint):
/// - `DIR_NONE` (`(active | other) >= 0`): `active = lo >= 0`, `other = hi >= 0`.
/// - `DIR_RISING` (`active < 0`, `other >= 0`): `active = hi | i32::MIN`, `other = lo`.
/// - `DIR_FALLING` (`active >= 0`, `other < 0`): `active = lo`, `other = hi | i32::MIN`.
///
/// Bits `0..4` of `all_directed[block]` track whether each 16-pixel quarter (`q in 0..4`) has
/// permanently left `DIR_NONE`. Once quarter `q` sets bit `q` (permanent, since transitions out of
/// `DIR_NONE` are monotonic), 8-wide SSE2 scans ONLY `active_q` + `now_q` with zero `other_q`
/// loads; undirected quarters scan `(active_q, other_q, now_q)` in 8-wide `i16` SSE2 with zero
/// `u32` loads on quiet pixels.
#[derive(Clone, Debug, Default)]
pub(crate) struct ExtremaVec {
    active: Vec<i32>,
    other: Vec<i32>,
    all_directed: Vec<u8>,
    /// Quantized SDR (`< 255 cd/m^2`) mirror of `active`:
    /// - Directed: `(ref_v >> 9) | (dir_rising << 15)` (sign bit = `DIR_RISING`).
    /// - `DIR_NONE`: `((lo + 511) >> 9)` (always `>= 0`).
    ///
    /// Cleared on any non-quantized write.
    active_q: Vec<i16>,
    /// Quantized SDR (`< 255 cd/m^2`) mirror of `other` (with `EXTREMA_Q_PAD` prefix):
    /// - `DIR_RISING`: `0` (`>= 0`, `(active_q | other_q) < 0` via `active_q`).
    /// - `DIR_FALLING`: `i16::MIN` (`< 0`, `(active_q | other_q) < 0` via `other_q`).
    /// - `DIR_NONE`: `(hi >> 9)` (always `>= 0`, so `(active_q | other_q) >= 0`).
    ///
    /// Cleared on any non-quantized write; never read on directed quarters.
    other_q: Vec<i16>,
}

/// Immutable borrowed slice view of [`ExtremaVec`].
#[derive(Clone, Copy)]
pub(crate) struct ExtremaSlice<'a> {
    pub(crate) active: &'a [i32],
    pub(crate) other: &'a [i32],
    pub(crate) all_directed: &'a [u8],
}

/// Mutable borrowed slice view of [`ExtremaVec`].
pub(crate) struct ExtremaSliceMut<'a> {
    pub(crate) active: &'a mut [i32],
    pub(crate) other: &'a mut [i32],
    pub(crate) all_directed: &'a mut [u8],
    pub(crate) active_q: &'a mut [i16],
    pub(crate) other_q: &'a mut [i16],
}

pub(crate) struct ExtremaBands<'a> {
    active: core::slice::Chunks<'a, i32>,
    other: core::slice::Chunks<'a, i32>,
    all_directed: Option<core::slice::Chunks<'a, u8>>,
}

impl<'a> Iterator for ExtremaBands<'a> {
    type Item = ExtremaSlice<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        Some(ExtremaSlice {
            active: self.active.next()?,
            other: self.other.next()?,
            all_directed: self
                .all_directed
                .as_mut()
                .and_then(Iterator::next)
                .unwrap_or(&[]),
        })
    }
}

pub(crate) struct ExtremaBandsMut<'a> {
    active: core::slice::ChunksMut<'a, i32>,
    other: core::slice::ChunksMut<'a, i32>,
    all_directed: Option<core::slice::ChunksMut<'a, u8>>,
    active_q: Option<core::slice::ChunksMut<'a, i16>>,
    other_q: Option<core::slice::ChunksMut<'a, i16>>,
}

impl<'a> Iterator for ExtremaBandsMut<'a> {
    type Item = ExtremaSliceMut<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        Some(ExtremaSliceMut {
            active: self.active.next()?,
            other: self.other.next()?,
            all_directed: self
                .all_directed
                .as_mut()
                .and_then(Iterator::next)
                .unwrap_or(&mut []),
            active_q: self
                .active_q
                .as_mut()
                .and_then(Iterator::next)
                .unwrap_or(&mut []),
            other_q: self
                .other_q
                .as_mut()
                .and_then(Iterator::next)
                .unwrap_or(&mut []),
        })
    }
}

impl ExtremaVec {
    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    #[inline]
    pub(crate) fn resize(&mut self, len: usize) {
        self.active.resize(len, 0);
        self.active_q.clear();
        self.other_q.clear();
        if len == 0 {
            self.other.clear();
            self.all_directed.clear();
        } else {
            self.other.resize(len + EXTREMA_HI_PAD, 0);
            self.all_directed.resize(len.div_ceil(64), 0);
        }
    }

    /// Allocates and hydrates `(active_q, other_q)` for all pixels (SDR `< 255 cd/m^2`).
    #[inline]
    pub(crate) fn ensure_active_q(&mut self) {
        let len = self.active.len();
        if self.active_q.len() == len && (len == 0 || self.other_q.len() == len + EXTREMA_Q_PAD) {
            return;
        }
        self.active_q.resize(len, 0);
        if len == 0 {
            self.other_q.clear();
            return;
        }
        self.other_q.resize(len + EXTREMA_Q_PAD, 0);
        let oth = &self.other[EXTREMA_HI_PAD..];
        let oth_q = &mut self.other_q[EXTREMA_Q_PAD..];
        for (((&a, &o), aq), oq) in self
            .active
            .iter()
            .zip(oth)
            .zip(&mut self.active_q)
            .zip(oth_q)
        {
            let (pa, po) = pack_extrema_q(a, o);
            *aq = pa;
            *oq = po;
        }
    }

    #[inline]
    pub(crate) fn as_slice(&self) -> ExtremaSlice<'_> {
        let other = if self.active.is_empty() {
            &[]
        } else {
            &self.other[EXTREMA_HI_PAD..]
        };
        ExtremaSlice {
            active: &self.active,
            other,
            all_directed: &self.all_directed,
        }
    }

    #[inline]
    pub(crate) fn as_mut_slice(&mut self) -> ExtremaSliceMut<'_> {
        self.active_q.clear();
        self.other_q.clear();
        let other = if self.active.is_empty() {
            &mut []
        } else {
            &mut self.other[EXTREMA_HI_PAD..]
        };
        ExtremaSliceMut {
            active: &mut self.active,
            other,
            all_directed: &mut self.all_directed,
            active_q: &mut [],
            other_q: &mut [],
        }
    }

    #[cfg(test)]
    #[inline]
    pub(crate) fn as_mut_slice_q(&mut self) -> ExtremaSliceMut<'_> {
        self.ensure_active_q();
        let (other, other_q) = if self.active.is_empty() {
            (&mut [][..], &mut [][..])
        } else {
            (
                &mut self.other[EXTREMA_HI_PAD..],
                &mut self.other_q[EXTREMA_Q_PAD..],
            )
        };
        ExtremaSliceMut {
            active: &mut self.active,
            other,
            all_directed: &mut self.all_directed,
            active_q: &mut self.active_q,
            other_q,
        }
    }

    #[inline]
    pub(crate) fn bands(&self, bands: &crate::bands::Bands) -> ExtremaBands<'_> {
        let s = self.as_slice();
        let band_px = crate::bands::BAND_ROWS * bands.width();
        let all_directed = (band_px > 0 && band_px.is_multiple_of(64))
            .then(|| s.all_directed.chunks(band_px / 64));
        ExtremaBands {
            active: bands.of(s.active),
            other: bands.of(s.other),
            all_directed,
        }
    }

    #[inline]
    pub(crate) fn bands_mut(&mut self, bands: &crate::bands::Bands) -> ExtremaBandsMut<'_> {
        let s = self.as_mut_slice();
        let band_px = crate::bands::BAND_ROWS * bands.width();
        let all_directed = (band_px > 0 && band_px.is_multiple_of(64))
            .then(|| s.all_directed.chunks_mut(band_px / 64));
        ExtremaBandsMut {
            active: bands.of_mut(s.active),
            other: bands.of_mut(s.other),
            all_directed,
            active_q: None,
            other_q: None,
        }
    }

    /// Band iterator with hydrated `(active_q, other_q)` mirrors for 8-wide SSE2 `i16` SDR pre-filtering.
    #[inline]
    pub(crate) fn bands_mut_q(&mut self, bands: &crate::bands::Bands) -> ExtremaBandsMut<'_> {
        self.ensure_active_q();
        let (other, other_q) = if self.active.is_empty() {
            (&mut [][..], &mut [][..])
        } else {
            (
                &mut self.other[EXTREMA_HI_PAD..],
                &mut self.other_q[EXTREMA_Q_PAD..],
            )
        };
        let band_px = crate::bands::BAND_ROWS * bands.width();
        let all_directed = (band_px > 0 && band_px.is_multiple_of(64))
            .then(|| self.all_directed.chunks_mut(band_px / 64));
        ExtremaBandsMut {
            active: bands.of_mut(&mut self.active),
            other: bands.of_mut(other),
            all_directed,
            active_q: Some(bands.of_mut(&mut self.active_q)),
            other_q: Some(bands.of_mut(other_q)),
        }
    }
}

impl ExtremaSlice<'_> {
    #[inline]
    pub(crate) fn origin_at(self, i: usize) -> u32 {
        origin_soa(self.other[i])
    }
}

impl ExtremaSliceMut<'_> {
    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.active.len()
    }

    #[inline]
    pub(crate) fn sub(&mut self, start: usize, end: usize) -> ExtremaSliceMut<'_> {
        let all_directed = if !self.all_directed.is_empty() && start.is_multiple_of(64) {
            let b0 = start / 64;
            let b1 = end.div_ceil(64).min(self.all_directed.len());
            &mut self.all_directed[b0..b1]
        } else {
            &mut []
        };
        let active_q = if self.active_q.len() >= end {
            &mut self.active_q[start..end]
        } else {
            &mut []
        };
        let other_q = if self.other_q.len() >= end {
            &mut self.other_q[start..end]
        } else {
            &mut []
        };
        ExtremaSliceMut {
            active: &mut self.active[start..end],
            other: &mut self.other[start..end],
            all_directed,
            active_q,
            other_q,
        }
    }
}

/// Packs an SDR luminance `v < 255 << 16` into its 15-bit `v >> 9` quantized value (`0..=32_639`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "single-op SDR luminance quantization (0..255 cd/m^2 fits 15 bits after >> 9)"
)]
fn pack_val_q(v: u32) -> i16 {
    debug_assert!(v < (255 << 16));
    (v >> 9) as i16
}

/// Packs a directed SDR `active: i32` (`(ref_v & i32::MAX) < 255 << 16`) into 16 bits:
/// bit 15 = `DIR_RISING`, bits `0..=14` = `ref_v >> 9` (`0..=32_639`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "single-op branchless SDR active quantization (0..255 cd/m^2 fits 15 bits + sign)"
)]
fn pack_active_q(a: i32) -> i16 {
    debug_assert!((a & i32::MAX) < (255 << 16));
    let val_q = ((a & i32::MAX) >> 9) as i16;
    let sign = ((a >> 16) as i16) & i16::MIN;
    val_q | sign
}

/// Packs any SDR `(active, other)` extrema pair (directed OR `DIR_NONE`) into `(active_q, other_q)`:
/// - Directed (`(a | o) < 0`): `active_q = pack_active_q(a)`, `other_q = 0` (`DIR_RISING`) or `i16::MIN` (`DIR_FALLING`).
/// - `DIR_NONE` (`(a | o) >= 0`): `active_q = ((lo + 511) >> 9)` (`>= 0`), `other_q = (hi >> 9)` (`>= 0`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "SDR extrema quantization for 8-wide SSE2 i16 directed and undirected pre-filtering"
)]
fn pack_extrema_q(a: i32, o: i32) -> (i16, i16) {
    if (a | o) < 0 {
        let aq = pack_active_q(a);
        let oq = ((o >> 16) as i16) & i16::MIN;
        (aq, oq)
    } else {
        debug_assert!(a < (255 << 16) && o < (255 << 16));
        let lo_q = ((a + 511) >> 9) as i16;
        let hi_q = (o >> 9) as i16;
        (lo_q, hi_q)
    }
}

/// Packs 16 boolean flags into a `u16` bitmask, auto-vectorizing to baseline SSE2 `pmovmskb`.
#[inline(always)]
#[expect(clippy::inline_always, reason = "hot 16-pixel SSE2 pmovmskb bitpack")]
fn pack_16_bools(flags: [bool; 16]) -> u16 {
    let mut bits = 0_u16;
    for (i, &f) in flags.iter().enumerate() {
        bits |= u16::from(f) << i;
    }
    bits
}

/// Evaluates `f` over `0..16` and packs the 16 boolean flags via baseline SSE2 `pmovmskb`.
/// Always inlined (unlike `core::array::from_fn`) so `turn_mask_q_block::<true>` never emits a call.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot 16-pixel SSE2 pmovmskb bitpack without out-of-line from_fn calls"
)]
fn pack_16_fn(mut f: impl FnMut(usize) -> bool) -> u16 {
    let mut flags = [false; 16];
    let mut i = 0;
    while i < 16 {
        flags[i] = f(i);
        i += 1;
    }
    pack_16_bools(flags)
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_sign_loss,
    reason = "single-instruction branchless SoA origin extraction from `other` (sign bit cleared)"
)]
fn origin_soa(other: i32) -> u32 {
    (other & i32::MAX) as u32
}

/// Checks any currently-undirected 16-pixel quarters that had at least one transition in `emitted`,
/// returning the bitmask (bits `0..4`) of quarters that are now completely directed.
#[inline]
fn promote_quarters_directed(
    act64: &[i32; 64],
    oth64: &[i32; 64],
    dir_bits: u8,
    emitted: u64,
) -> u8 {
    let mut newly = 0_u8;
    let mut rem = (!dir_bits) & ALL_QUARTERS_DIRECTED;
    while rem != 0 {
        let q = rem.trailing_zeros() as usize;
        rem &= rem - 1;
        if (emitted & (0xFFFF_u64 << (q * 16))) == 0 {
            continue;
        }
        let base = q * 16;
        let mut acc = -1_i32;
        for k in base..base + 16 {
            acc &= act64[k] | oth64[k];
        }
        if acc < 0 {
            newly |= 1_u8 << q;
        }
    }
    newly
}

/// Checks whether every pixel selected by `q_mask` in 16-pixel `quarter` has permanently left `DIR_NONE`.
#[inline]
fn is_quarter_mask_all_directed(
    act64: &[i32; 64],
    oth64: &[i32; 64],
    quarter: usize,
    mut q_mask: u16,
) -> bool {
    let base = quarter * 16;
    while q_mask != 0 {
        let off = q_mask.trailing_zeros() as usize;
        q_mask &= q_mask - 1;
        let k = base + off;
        if (act64[k] | oth64[k]) >= 0 {
            return false;
        }
    }
    true
}

#[inline(always)]
#[expect(
    clippy::cast_possible_wrap,
    clippy::many_single_char_names,
    reason = "single-pixel SoA turn_mask check matching 4-wide SSE2 path bit-for-bit"
)]
fn turn_mask_one_soa(a: i32, o: i32, b: u32, v: u32, thresh: i32) -> bool {
    const BIAS: i32 = i32::MAX;
    if v == b {
        return false;
    }
    let vi = v as i32;
    if (a | o) < 0 {
        let m = a >> 31;
        let ref_v = a & i32::MAX;
        let raw = vi.wrapping_sub(ref_v);
        let diff = (raw ^ m).wrapping_sub(m);
        return diff.wrapping_add(BIAS) >= thresh;
    }
    let skip_lo = vi.wrapping_sub(a).wrapping_add(BIAS) < thresh;
    let skip_hi = o.wrapping_sub(vi).wrapping_add(BIAS) < thresh;
    !(skip_lo & skip_hi)
}

/// Pure 4-wide `i32` baseline-SSE2 masked turn filter on `SoA` `(active, other)` arrays.
/// Bit-identical to [`turn_mask_step_masked`] for all photometric luminances (`<= 655_360_000`)
/// and `1 <= step <= 2^28`.
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::needless_range_loop,
    clippy::many_single_char_names,
    reason = "photometric luminances <= 655_360_000 < 2^30 fit positive i32; 8-lane loop preserves SSE2 auto-vectorization"
)]
fn turn_mask_step_masked_soa(
    active: &[i32],
    other: &[i32],
    before: &[u32],
    now: &[u32],
    step: u32,
    mut cand: u64,
) -> u64 {
    const BIAS: i32 = i32::MAX;
    let len = active
        .len()
        .min(other.len())
        .min(before.len())
        .min(now.len());
    if len < 64 {
        cand &= (1_u64 << len) - 1;
    }
    if cand == 0 {
        return 0;
    }
    let thresh: i32 = 0x8000_0000_u32.wrapping_add(step - 1) as i32;
    let t1 = cand & cand.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 || len < 64 {
        let mut out = 0_u64;
        while cand != 0 {
            let k = cand.trailing_zeros() as usize;
            cand &= cand - 1;
            if turn_mask_one_soa(active[k], other[k], before[k], now[k], thresh) {
                out |= 1_u64 << k;
            }
        }
        return out;
    }
    let act64: &[i32; 64] = active[..64].try_into().expect("64-pixel block");
    let oth64: &[i32; 64] = other[..64].try_into().expect("64-pixel block");
    let bef64: &[u32; 64] = before[..64].try_into().expect("64-pixel block");
    let now64: &[u32; 64] = now[..64].try_into().expect("64-pixel block");
    let bytes = cand.to_le_bytes();
    let mut out = 0_u64;
    for (eighth, &b_mask) in bytes.iter().enumerate() {
        if b_mask == 0 {
            continue;
        }
        let base = eighth * 8;
        if (b_mask & b_mask.wrapping_sub(1)) == 0 {
            let k = base + b_mask.trailing_zeros() as usize;
            if turn_mask_one_soa(act64[k], oth64[k], bef64[k], now64[k], thresh) {
                out |= 1_u64 << k;
            }
            continue;
        }
        let mut flags = [0_u8; 8];
        for i in 0..8 {
            let k = base + i;
            let v = now64[k] as i32;
            let b = bef64[k] as i32;
            let a = act64[k];
            let o = oth64[k];
            let is_none = (a | o) >= 0;
            let m = a >> 31;
            let ref_v = a & i32::MAX;
            let raw = v.wrapping_sub(ref_v);
            let diff = (raw ^ m).wrapping_sub(m);
            let dir_hit = diff.wrapping_add(BIAS) >= thresh;
            let skip_lo = v.wrapping_sub(a).wrapping_add(BIAS) < thresh;
            let skip_hi = o.wrapping_sub(v).wrapping_add(BIAS) < thresh;
            let none_hit = !(skip_lo & skip_hi);
            flags[i] = u8::from((v != b) & if is_none { none_hit } else { dir_hit });
        }
        let packed = (u64::from_le_bytes(flags).wrapping_mul(0x0102_0408_1020_4080) >> 56)
            & u64::from(b_mask);
        out |= packed << base;
    }
    out
}

/// Single-pixel quantized directed split pre-filter reading ONLY `active_q` and `now_q`
/// (`to_q(v) = (v >> 8) - 32767`). Returns three disjoint flags `(cont_rise, cont_fall, rev)`:
/// - `cont_rise`: `m < 0 && diff < 0` -> mathematically proven `v > hi >= prev` (strict rising continuation).
/// - `cont_fall`: `m == 0 && diff < 0` -> mathematically proven `v < lo <= prev` (strict falling continuation).
/// - `rev`: boundary (`diff == 0`) or potential reversal (`diff >= STEP_Q`, bright-sky gated under `LIMITED`).
///
/// Union `cont_rise | cont_fall | rev` is a sound superset of [`turn_mask_directed_one_soa`]
/// for all SDR luminances `< 255 << 16`.
#[inline(always)]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "single-pixel branchless quantized directed split pre-filter reading ONLY active_q + now_q"
)]
fn turn_mask_directed_q_split_one<const LIMITED: bool>(a_q: i16, q_v: i16) -> (bool, bool, bool) {
    const STEP_Q: i16 = 2560;
    const CUTOFF_Q_M1: i16 = 20480 - 1;
    let v_q = (q_v.cast_unsigned().wrapping_add(32767) >> 1).cast_signed();
    let m = a_q >> 15;
    let ref_q = a_q & i16::MAX;
    let raw = v_q.wrapping_sub(ref_q);
    let diff = (raw ^ m).wrapping_sub(m);
    let is_rise = m < 0;
    let cont = diff < 0;
    let cont_rise = cont & is_rise;
    let cont_fall = cont & !is_rise;
    let rev = if LIMITED {
        (diff == 0) | ((diff >= STEP_Q) & (!is_rise | (v_q <= CUTOFF_Q_M1)))
    } else {
        (diff == 0) | (diff >= STEP_Q)
    };
    (cont_rise, cont_fall, rev)
}

/// 16-pixel 8-wide baseline SSE2 quantized directed split kernel: reads ONLY `act` (32 B) +
/// `now` (32 B) and emits disjoint `(cont_rise, cont_fall, rev)` `u16` masks in one pass.
#[inline(always)]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "16-pixel 8-wide baseline SSE2 kernel emitting (cont_rise, cont_fall, rev) in one pass"
)]
fn turn_mask_directed_q16_split<const LIMITED: bool>(
    act: &[i16; 16],
    now: &[i16; 16],
) -> (u16, u16, u16) {
    const STEP_Q: i16 = 2560;
    const CUTOFF_Q_M1: i16 = 20480 - 1;
    let mut vs = [0_i16; 16];
    let mut diffs = [0_i16; 16];
    for i in 0..16 {
        let a_q = act[i];
        let v_q = (now[i].cast_unsigned().wrapping_add(32767) >> 1).cast_signed();
        let m = a_q >> 15;
        let ref_q = a_q & i16::MAX;
        let raw = v_q.wrapping_sub(ref_q);
        diffs[i] = (raw ^ m).wrapping_sub(m);
        vs[i] = v_q;
    }
    let rise = pack_16_fn(|i| (vs[i] | i16::MIN) > act[i]);
    let fall = pack_16_fn(|i| act[i] > vs[i]);
    let rev = pack_16_fn(|i| {
        if LIMITED {
            (diffs[i] == 0) | ((diffs[i] >= STEP_Q) & ((act[i] >= 0) | (vs[i] <= CUTOFF_Q_M1)))
        } else {
            (diffs[i] == 0) | (diffs[i] >= STEP_Q)
        }
    });
    (rise, fall, rev)
}

/// Single-pixel quantized mixed (`DIR_NONE` + directed) split pre-filter reading ONLY
/// `(active_q, other_q, now_q)`.
/// - For `DIR_NONE` (`(a_q | o_q) >= 0`): skips iff `a_q <= v_q < o_q` (proves `lo <= v < hi`,
///   a 100% no-op with zero state update and zero transition). Otherwise sets `rev = true`.
/// - For directed pixels (`(a_q | o_q) < 0`): identical to [`turn_mask_directed_q_split_one`].
#[inline(always)]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "single-pixel branchless quantized mixed (DIR_NONE + directed) split pre-filter"
)]
fn turn_mask_ext_q_split_one<const LIMITED: bool>(
    a_q: i16,
    o_q: i16,
    q_v: i16,
) -> (bool, bool, bool) {
    const STEP_Q: i16 = 2560;
    const CUTOFF_Q_M1: i16 = 20480 - 1;
    let v_q = (q_v.cast_unsigned().wrapping_add(32767) >> 1).cast_signed();
    let is_none = (a_q | o_q) >= 0;
    let none_skip = (v_q >= a_q) & (v_q < o_q);
    let m = a_q >> 15;
    let ref_q = a_q & i16::MAX;
    let raw = v_q.wrapping_sub(ref_q);
    let diff = (raw ^ m).wrapping_sub(m);
    let is_rise = m < 0;
    let dir_cont = !is_none & (diff < 0);
    let cont_rise = dir_cont & is_rise;
    let cont_fall = dir_cont & !is_rise;
    let dir_rev = if LIMITED {
        (diff == 0) | ((diff >= STEP_Q) & (!is_rise | (v_q <= CUTOFF_Q_M1)))
    } else {
        (diff == 0) | (diff >= STEP_Q)
    };
    let rev = if is_none { !none_skip } else { dir_rev };
    (cont_rise, cont_fall, rev)
}

/// 16-pixel 8-wide baseline SSE2 quantized mixed (`DIR_NONE` + directed) split kernel:
/// reads ONLY `act_q` (32 B) + `oth_q` (32 B) + `now_q` (32 B) = 96 B/quarter (384 B/block vs
/// 768 B/block `turn_mask_ext_soa`) with zero `u32` loads/writes on quiet pixels.
#[inline(always)]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "16-pixel 8-wide baseline SSE2 mixed (DIR_NONE + directed) split kernel"
)]
fn turn_mask_ext_q16_split<const LIMITED: bool>(
    act: &[i16; 16],
    oth: &[i16; 16],
    now: &[i16; 16],
) -> (u16, u16, u16) {
    const STEP_Q: i16 = 2560;
    const CUTOFF_Q_M1: i16 = 20480 - 1;
    let mut vs = [0_i16; 16];
    let mut diffs = [0_i16; 16];
    let mut ao = [0_i16; 16];
    for i in 0..16 {
        let a_q = act[i];
        let o_q = oth[i];
        let v_q = (now[i].cast_unsigned().wrapping_add(32767) >> 1).cast_signed();
        let m = a_q >> 15;
        let ref_q = a_q & i16::MAX;
        let raw = v_q.wrapping_sub(ref_q);
        diffs[i] = (raw ^ m).wrapping_sub(m);
        vs[i] = v_q;
        ao[i] = a_q | o_q;
    }
    let rise = pack_16_fn(|i| (vs[i] | i16::MIN) > act[i]);
    let fall = pack_16_fn(|i| (act[i] > vs[i]) & (oth[i] < 0));
    let rev = pack_16_fn(|i| {
        let is_none = ao[i] >= 0;
        let none_hit = (vs[i] < act[i]) | (vs[i] >= oth[i]);
        let dir_rev = if LIMITED {
            (diffs[i] == 0) | ((diffs[i] >= STEP_Q) & ((act[i] >= 0) | (vs[i] <= CUTOFF_Q_M1)))
        } else {
            (diffs[i] == 0) | (diffs[i] >= STEP_Q)
        };
        (is_none & none_hit) | (!is_none & dir_rev)
    });
    (rise, fall, rev)
}

/// Unified 64-pixel 8-wide SSE2 `i16` per-quarter split turn pre-filter for SDR blocks
/// (`< 255 << 16`):
/// - Fast path (`dir_bits == 0x0F`): all 4 quarters run `turn_mask_directed_q16_split`
///   (reads ONLY `active_q` + `now_q` = 256 B/block, NEVER touches `other_q`).
/// - Mixed path (`dir_bits != 0x0F`): directed quarters STILL run `turn_mask_directed_q16_split`
///   (zero `other_q` loads), while undirected quarters run `turn_mask_ext_q16_split`
///   (reads `active_q + other_q + now_q`, zero `u32` loads on quiet pixels).
///
/// Returns disjoint `(cont_rise, cont_fall, rev_mask)` masks masked to `cand`.
#[inline(never)]
fn turn_mask_q_block<const LIMITED: bool>(
    dir_bits: u8,
    act_q64: &[i16; 64],
    oth_q64: &[i16; 64],
    now_q64: &[i16; 64],
    mut cand: u64,
) -> (u64, u64, u64) {
    if cand == 0 {
        return (0, 0, 0);
    }
    // Ultra-sparse fast path (<= 4 set bits) without POPCNT:
    let t1 = cand & cand.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 {
        let mut cr = 0_u64;
        let mut cf = 0_u64;
        let mut rev = 0_u64;
        if dir_bits == ALL_QUARTERS_DIRECTED {
            while cand != 0 {
                let k = cand.trailing_zeros() as usize;
                cand &= cand - 1;
                let (r, f, rv) = turn_mask_directed_q_split_one::<LIMITED>(act_q64[k], now_q64[k]);
                let bit = 1_u64 << k;
                if r {
                    cr |= bit;
                }
                if f {
                    cf |= bit;
                }
                if rv {
                    rev |= bit;
                }
            }
        } else {
            while cand != 0 {
                let k = cand.trailing_zeros() as usize;
                cand &= cand - 1;
                let (r, f, rv) = if ((dir_bits >> (k >> 4)) & 1) != 0 {
                    turn_mask_directed_q_split_one::<LIMITED>(act_q64[k], now_q64[k])
                } else {
                    turn_mask_ext_q_split_one::<LIMITED>(act_q64[k], oth_q64[k], now_q64[k])
                };
                let bit = 1_u64 << k;
                if r {
                    cr |= bit;
                }
                if f {
                    cf |= bit;
                }
                if rv {
                    rev |= bit;
                }
            }
        }
        return (cr, cf, rev);
    }
    let (act_q, _) = act_q64.as_chunks::<16>();
    let (now_q, _) = now_q64.as_chunks::<16>();
    let mut cr = 0_u64;
    let mut cf = 0_u64;
    let mut rev = 0_u64;
    if dir_bits == ALL_QUARTERS_DIRECTED {
        for q in 0..4 {
            let shift = q * 16;
            let qm = ((cand >> shift) & 0xFFFF) as u16;
            if qm != 0 {
                let (r, f, rv) = turn_mask_directed_q16_split::<LIMITED>(&act_q[q], &now_q[q]);
                cr |= u64::from(r & qm) << shift;
                cf |= u64::from(f & qm) << shift;
                rev |= u64::from(rv & qm) << shift;
            }
        }
    } else {
        let (oth_q, _) = oth_q64.as_chunks::<16>();
        for q in 0..4 {
            let shift = q * 16;
            let qm = ((cand >> shift) & 0xFFFF) as u16;
            if qm != 0 {
                let (r, f, rv) = if ((dir_bits >> q) & 1) != 0 {
                    turn_mask_directed_q16_split::<LIMITED>(&act_q[q], &now_q[q])
                } else {
                    turn_mask_ext_q16_split::<LIMITED>(&act_q[q], &oth_q[q], &now_q[q])
                };
                cr |= u64::from(r & qm) << shift;
                cf |= u64::from(f & qm) << shift;
                rev |= u64::from(rv & qm) << shift;
            }
        }
    }
    (cr, cf, rev)
}

#[cfg(test)]
#[inline]
fn turn_mask_directed_q_one<const LIMITED: bool>(a_q: i16, q_v: i16) -> bool {
    let (r, f, rv) = turn_mask_directed_q_split_one::<LIMITED>(a_q, q_v);
    r || f || rv
}

#[cfg(test)]
#[inline]
fn turn_mask_directed_q16<const LIMITED: bool>(act: &[i16; 16], now: &[i16; 16]) -> u16 {
    let (r, f, rv) = turn_mask_directed_q16_split::<LIMITED>(act, now);
    r | f | rv
}

#[cfg(test)]
#[inline]
fn turn_mask_directed_q<const LIMITED: bool>(
    act_q64: &[i16; 64],
    now_q64: &[i16; 64],
    cand: u64,
) -> u64 {
    let dummy_oth = [0_i16; 64];
    let (r, f, rv) =
        turn_mask_q_block::<LIMITED>(ALL_QUARTERS_DIRECTED, act_q64, &dummy_oth, now_q64, cand);
    r | f | rv
}

/// Packs 16 zero-or-one lane flags into a 16-bit mask using branchless SWAR multiplication.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "16-lane SWAR flag packer inlined into SSE2 detection helpers; result fits 16 bits"
)]
fn pack_16_u8(flags: [u8; 16]) -> u16 {
    let f0 = u64::from_le_bytes([
        flags[0], flags[1], flags[2], flags[3], flags[4], flags[5], flags[6], flags[7],
    ]);
    let f1 = u64::from_le_bytes([
        flags[8], flags[9], flags[10], flags[11], flags[12], flags[13], flags[14], flags[15],
    ]);
    let p0 = f0.wrapping_mul(0x0102_0408_1020_4080) >> 56;
    let p1 = f1.wrapping_mul(0x0102_0408_1020_4080) >> 56;
    (p0 | (p1 << 8)) as u16
}

/// 16-pixel SSE2 helper for [`filter_dense_directed_short_64`]: handles exact return-to-extreme
/// continuations (`v == ref_v`, `v != prev`, no short-lookback hit) and eliminates `v == prev`
/// and `0 < diff < CHANGE` no-ops without entering the scalar reversal loop.
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::needless_bitwise_bool,
    reason = "photometric luminances fit positive i32; branchless masks preserve 4-wide SSE2"
)]
fn filter_dense_directed_short_16(
    act: &[i32; 16],
    prev: &[u32; 16],
    cur: &[u32; 16],
    old: &[u32; 16],
) -> (u16, u16, u16) {
    const CHANGE_I: i32 = (20 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    let mut r_flags = [0_u8; 16];
    let mut f_flags = [0_u8; 16];
    let mut d_flags = [0_u8; 16];
    for i in 0..16 {
        let a = act[i];
        let v = cur[i] as i32;
        let p = prev[i] as i32;
        let o = old[i] as i32;
        let sign_mask = a >> 31;
        let inv_sign = !sign_mask;
        let ref_v = a & i32::MAX;
        let raw = v.wrapping_sub(ref_v);
        let diff = (raw ^ sign_mask).wrapping_sub(sign_mask);
        let eq = diff == 0;
        let quiet = (diff > 0) & (diff < CHANGE_I);
        let d_prev = (v.wrapping_sub(p) ^ inv_sign).wrapping_sub(inv_sign);
        let d_old = (v.wrapping_sub(o) ^ inv_sign).wrapping_sub(inv_sign);
        let may_short = (d_prev >= CHANGE_I) | (d_old >= CHANGE_I);
        let ne_p = v != p;
        let handled = eq & ne_p & !may_short;
        r_flags[i] = u8::from(handled & (a < 0));
        f_flags[i] = u8::from(handled & (a >= 0));
        d_flags[i] = u8::from(quiet | !ne_p | (eq & !may_short));
    }
    (
        pack_16_u8(r_flags),
        pack_16_u8(f_flags),
        pack_16_u8(d_flags),
    )
}

/// Vectorized 16-pixel SSE2 fast path for dense `rev_mask` on permanently directed blocks in
/// [`detect_short_turns_bits_inner`] and [`detect_short_turns`].
#[inline]
fn filter_dense_directed_short_64(
    act64: &[i32; 64],
    prev64: &[u32; 64],
    cur64: &[u32; 64],
    old64: &[u32; 64],
    rev_mask: u64,
) -> (u64, u64, u64) {
    let (act_q, _) = act64.as_chunks::<16>();
    let (prev_q, _) = prev64.as_chunks::<16>();
    let (cur_q, _) = cur64.as_chunks::<16>();
    let (old_q, _) = old64.as_chunks::<16>();
    let mut eq_rise = 0_u64;
    let mut eq_fall = 0_u64;
    let mut drop_mask = 0_u64;
    macro_rules! quarter {
        ($q:expr) => {{
            let shift = $q * 16;
            let q_rev = ((rev_mask >> shift) & 0xFFFF) as u16;
            let qt1 = q_rev & q_rev.wrapping_sub(1);
            if (qt1 & qt1.wrapping_sub(1)) != 0 {
                let (rm, fm, dm) =
                    filter_dense_directed_short_16(&act_q[$q], &prev_q[$q], &cur_q[$q], &old_q[$q]);
                eq_rise |= u64::from(rm & q_rev) << shift;
                eq_fall |= u64::from(fm & q_rev) << shift;
                drop_mask |= u64::from(dm & q_rev) << shift;
            }
        }};
    }
    quarter!(0);
    quarter!(1);
    quarter!(2);
    quarter!(3);
    (eq_rise, eq_fall, rev_mask & !drop_mask)
}

/// 16-pixel SSE2 helper for [`filter_dense_directed_turns_64`].
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::needless_bitwise_bool,
    reason = "photometric luminances fit positive i32; branchless masks preserve 4-wide SSE2"
)]
fn filter_dense_directed_turns_16(
    act: &[i32; 16],
    oth: &[i32; 16],
    prev: &[u32; 16],
    cur: &[u32; 16],
    old: &[u32; 16],
    th_turns_i: i32,
) -> (u16, u16, u16, u16, u16) {
    const CHANGE_I: i32 = (20 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    let mut r_flags = [0_u8; 16];
    let mut f_flags = [0_u8; 16];
    let mut g_flags = [0_u8; 16];
    let mut s_flags = [0_u8; 16];
    let mut d_flags = [0_u8; 16];
    for i in 0..16 {
        let a = act[i];
        let v = cur[i] as i32;
        let p = prev[i] as i32;
        let o = old[i] as i32;
        let org = oth[i] & i32::MAX;
        let sign_mask = a >> 31;
        let inv_sign = !sign_mask;
        let ref_v = a & i32::MAX;
        let raw = v.wrapping_sub(ref_v);
        let diff = (raw ^ sign_mask).wrapping_sub(sign_mask);
        let eq = diff == 0;
        let quiet = (diff > 0) & (diff < CHANGE_I);
        let d_prev = (v.wrapping_sub(p) ^ inv_sign).wrapping_sub(inv_sign);
        let d_old = (v.wrapping_sub(o) ^ inv_sign).wrapping_sub(inv_sign);
        let may_joint = (d_prev >= CHANGE_I) | (d_old >= CHANGE_I);
        let ne_p = v != p;
        let handled = eq & ne_p & !may_joint;
        let t_delta = (v.wrapping_sub(org) ^ inv_sign).wrapping_sub(inv_sign);
        r_flags[i] = u8::from(handled & (a < 0));
        f_flags[i] = u8::from(handled & (a >= 0));
        g_flags[i] = u8::from(handled & (org != p));
        s_flags[i] = u8::from(handled & (t_delta > th_turns_i));
        d_flags[i] = u8::from(quiet | !ne_p | (eq & !may_joint));
    }
    (
        pack_16_u8(r_flags),
        pack_16_u8(f_flags),
        pack_16_u8(g_flags),
        pack_16_u8(s_flags),
        pack_16_u8(d_flags),
    )
}

/// Vectorized 16-pixel SSE2 fast path for dense `shared_rev` on permanently directed
/// `SDR_FAST && diff_mask == 0` blocks (both `BELOW_CUTOFF = true` and `false`) in
/// [`detect_turns_and_joint_bits_inner`]. Sound even when `!BELOW_CUTOFF` because `diff_mask == 0`
/// and `a_dir == ALL_QUARTERS_DIRECTED` inherit the cutoff-limited invariant `lo < CUTOFF`, so
/// every exact return-to-extreme pixel (`v == ref_v`) has `v.min(origin) < CUTOFF`.
#[inline]
fn filter_dense_directed_turns_64(
    act64: &[i32; 64],
    oth64: &[i32; 64],
    prev64: &[u32; 64],
    cur64: &[u32; 64],
    older64: Option<&[u32; 64]>,
    th_turns: u32,
    rev_mask: u64,
) -> (u64, u64, u64, u64, u64) {
    let th_turns_i = th_turns.min(i32::MAX.cast_unsigned()).cast_signed();
    let old_src = older64.unwrap_or(prev64);
    let (act_q, _) = act64.as_chunks::<16>();
    let (oth_q, _) = oth64.as_chunks::<16>();
    let (prev_q, _) = prev64.as_chunks::<16>();
    let (cur_q, _) = cur64.as_chunks::<16>();
    let (old_q, _) = old_src.as_chunks::<16>();
    let mut eq_rise = 0_u64;
    let mut eq_fall = 0_u64;
    let mut eq_grad = 0_u64;
    let mut eq_st = 0_u64;
    let mut drop_mask = 0_u64;
    macro_rules! quarter {
        ($q:expr) => {{
            let shift = $q * 16;
            let q_rev = ((rev_mask >> shift) & 0xFFFF) as u16;
            let qt1 = q_rev & q_rev.wrapping_sub(1);
            if (qt1 & qt1.wrapping_sub(1)) != 0 {
                let (rm, fm, gm, sm, dm) = filter_dense_directed_turns_16(
                    &act_q[$q],
                    &oth_q[$q],
                    &prev_q[$q],
                    &cur_q[$q],
                    &old_q[$q],
                    th_turns_i,
                );
                eq_rise |= u64::from(rm & q_rev) << shift;
                eq_fall |= u64::from(fm & q_rev) << shift;
                eq_grad |= u64::from(gm & q_rev) << shift;
                eq_st |= u64::from(sm & q_rev) << shift;
                drop_mask |= u64::from(dm & q_rev) << shift;
            }
        }};
    }
    quarter!(0);
    quarter!(1);
    quarter!(2);
    quarter!(3);
    (eq_rise, eq_fall, eq_grad, eq_st, rev_mask & !drop_mask)
}

const BIT16: [u16; 16] = [
    1 << 0,
    1 << 1,
    1 << 2,
    1 << 3,
    1 << 4,
    1 << 5,
    1 << 6,
    1 << 7,
    1 << 8,
    1 << 9,
    1 << 10,
    1 << 11,
    1 << 12,
    1 << 13,
    1 << 14,
    1 << 15,
];

/// Returns `true` when `m` has at least 5 bits set (baseline-x86-64 branchless, no `popcnt`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "4-op branchless density test inlined into hot 64-pixel block loops"
)]
const fn has_at_least_5_bits_u16(m: u16) -> bool {
    let t1 = m & m.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    (t3 & t3.wrapping_sub(1)) != 0
}

/// 16-pixel SSE2 fast path for full-quarter (`0xFFFF`) or dense-partial (`>= 5` bits) rising
/// continuations under `SDR_FAST` in [`detect_turns_and_joint_bits_inner`].
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::needless_bitwise_bool,
    clippy::too_many_arguments,
    reason = "photometric luminances fit positive i32; branchless 16-lane SSE2 continuation update"
)]
fn apply_rise_cont_sdr_16(
    act: &mut [i32; 16],
    oth: &[i32; 16],
    act_q: Option<&mut [i16; 16]>,
    prev: &[u32; 16],
    cur: &[u32; 16],
    old: &[u32; 16],
    th_turns_i: i32,
    th_joint_i: i32,
    q_mask: u16,
) -> (u16, u16, u16, u16) {
    const CHANGE_I: i32 = (20 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    if q_mask == 0xFFFF {
        for i in 0..16 {
            act[i] = cur[i].cast_signed() | i32::MIN;
        }
        if let Some(aq) = act_q {
            for i in 0..16 {
                aq[i] = pack_val_q(cur[i]) | i16::MIN;
            }
        }
    } else {
        for i in 0..16 {
            let sel = -i32::from((q_mask & BIT16[i]) != 0);
            act[i] = (act[i] & !sel) | ((cur[i].cast_signed() | i32::MIN) & sel);
        }
        if let Some(aq) = act_q {
            for i in 0..16 {
                let sel = -i16::from((q_mask & BIT16[i]) != 0);
                aq[i] = (aq[i] & !sel) | ((pack_val_q(cur[i]) | i16::MIN) & sel);
            }
        }
    }
    let mut g_flags = [0_u8; 16];
    let mut strong_turns_flags = [0_u8; 16];
    let mut ja_flags = [0_u8; 16];
    let mut strong_joint_flags = [0_u8; 16];
    for i in 0..16 {
        let v = cur[i] as i32;
        let p = prev[i] as i32;
        let o = old[i] as i32;
        let org = oth[i] & i32::MAX;
        g_flags[i] = u8::from(org != p);
        strong_turns_flags[i] = u8::from(v.wrapping_sub(org) > th_turns_i);
        let s_org = if p < o { p } else { o };
        let s_delta = v.wrapping_sub(s_org);
        let j_hit = s_delta >= CHANGE_I;
        ja_flags[i] = u8::from(j_hit);
        strong_joint_flags[i] = u8::from(j_hit & (s_delta > th_joint_i));
    }
    (
        pack_16_u8(g_flags) & q_mask,
        pack_16_u8(strong_turns_flags) & q_mask,
        pack_16_u8(ja_flags) & q_mask,
        pack_16_u8(strong_joint_flags) & q_mask,
    )
}

/// 16-pixel SSE2 fast path for full-quarter (`0xFFFF`) or dense-partial (`>= 5` bits) falling
/// continuations under `SDR_FAST` in [`detect_turns_and_joint_bits_inner`].
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::needless_bitwise_bool,
    clippy::too_many_arguments,
    reason = "photometric luminances fit positive i32; branchless 16-lane SSE2 continuation update"
)]
fn apply_fall_cont_sdr_16(
    act: &mut [i32; 16],
    oth: &[i32; 16],
    act_q: Option<&mut [i16; 16]>,
    prev: &[u32; 16],
    cur: &[u32; 16],
    old: &[u32; 16],
    th_turns_i: i32,
    th_joint_i: i32,
    q_mask: u16,
) -> (u16, u16, u16, u16) {
    const CHANGE_I: i32 = (20 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    if q_mask == 0xFFFF {
        for i in 0..16 {
            act[i] = cur[i].cast_signed();
        }
        if let Some(aq) = act_q {
            for i in 0..16 {
                aq[i] = pack_val_q(cur[i]);
            }
        }
    } else {
        for i in 0..16 {
            let sel = -i32::from((q_mask & BIT16[i]) != 0);
            act[i] = (act[i] & !sel) | (cur[i].cast_signed() & sel);
        }
        if let Some(aq) = act_q {
            for i in 0..16 {
                let sel = -i16::from((q_mask & BIT16[i]) != 0);
                aq[i] = (aq[i] & !sel) | (pack_val_q(cur[i]) & sel);
            }
        }
    }
    let mut g_flags = [0_u8; 16];
    let mut strong_turns_flags = [0_u8; 16];
    let mut ja_flags = [0_u8; 16];
    let mut strong_joint_flags = [0_u8; 16];
    for i in 0..16 {
        let v = cur[i] as i32;
        let p = prev[i] as i32;
        let o = old[i] as i32;
        let org = oth[i] & i32::MAX;
        g_flags[i] = u8::from(org != p);
        strong_turns_flags[i] = u8::from(org.wrapping_sub(v) > th_turns_i);
        let s_org = if p > o { p } else { o };
        let s_delta = s_org.wrapping_sub(v);
        let j_hit = s_delta >= CHANGE_I;
        ja_flags[i] = u8::from(j_hit);
        strong_joint_flags[i] = u8::from(j_hit & (s_delta > th_joint_i));
    }
    (
        pack_16_u8(g_flags) & q_mask,
        pack_16_u8(strong_turns_flags) & q_mask,
        pack_16_u8(ja_flags) & q_mask,
        pack_16_u8(strong_joint_flags) & q_mask,
    )
}

/// 16-pixel SSE2 fast path for full-quarter (`0xFFFF`) or dense-partial (`>= 5` bits) rising
/// continuations in [`detect_short_turns_bits_inner`] and [`detect_short_turns`].
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::needless_bitwise_bool,
    clippy::too_many_arguments,
    reason = "photometric luminances fit positive i32; branchless 16-lane SSE2 short continuation"
)]
fn apply_rise_cont_short_16<const LIMITED: bool>(
    act: &mut [i32; 16],
    oth: &[i32; 16],
    act_q: Option<&mut [i16; 16]>,
    prev: &[u32; 16],
    cur: &[u32; 16],
    old: &[u32; 16],
    check_gradual: bool,
    q_mask: u16,
) -> (u16, bool) {
    const CHANGE_I: i32 = (20 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    const CUTOFF_I: i32 = (160 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    if q_mask == 0xFFFF {
        for i in 0..16 {
            act[i] = cur[i].cast_signed() | i32::MIN;
        }
        if let Some(aq) = act_q {
            for i in 0..16 {
                aq[i] = pack_val_q(cur[i]) | i16::MIN;
            }
        }
    } else {
        for i in 0..16 {
            let sel = -i32::from((q_mask & BIT16[i]) != 0);
            act[i] = (act[i] & !sel) | ((cur[i].cast_signed() | i32::MIN) & sel);
        }
        if let Some(aq) = act_q {
            for i in 0..16 {
                let sel = -i16::from((q_mask & BIT16[i]) != 0);
                aq[i] = (aq[i] & !sel) | ((pack_val_q(cur[i]) | i16::MIN) & sel);
            }
        }
    }
    let mut grad_diff = 0_i32;
    if check_gradual {
        if q_mask == 0xFFFF {
            for i in 0..16 {
                grad_diff |= (oth[i] & i32::MAX) ^ (prev[i] as i32);
            }
        } else {
            for i in 0..16 {
                let sel = -i32::from((q_mask & BIT16[i]) != 0);
                grad_diff |= ((oth[i] & i32::MAX) ^ (prev[i] as i32)) & sel;
            }
        }
    }
    let mut s_flags = [0_u8; 16];
    for i in 0..16 {
        let v = cur[i] as i32;
        let p = prev[i] as i32;
        let o = old[i] as i32;
        let origin = if p < o { p } else { o };
        let hit = if LIMITED {
            (v.wrapping_sub(origin) >= CHANGE_I) & (origin < CUTOFF_I)
        } else {
            v.wrapping_sub(origin) >= CHANGE_I
        };
        s_flags[i] = u8::from(hit);
    }
    (pack_16_u8(s_flags) & q_mask, grad_diff != 0)
}

/// 16-pixel SSE2 fast path for full-quarter (`0xFFFF`) or dense-partial (`>= 5` bits) falling
/// continuations in [`detect_short_turns_bits_inner`] and [`detect_short_turns`].
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::too_many_arguments,
    reason = "photometric luminances fit positive i32; branchless 16-lane SSE2 short continuation"
)]
fn apply_fall_cont_short_16(
    act: &mut [i32; 16],
    oth: &[i32; 16],
    act_q: Option<&mut [i16; 16]>,
    prev: &[u32; 16],
    cur: &[u32; 16],
    old: &[u32; 16],
    check_gradual: bool,
    q_mask: u16,
) -> (u16, bool) {
    const CHANGE_I: i32 = (20 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    if q_mask == 0xFFFF {
        for i in 0..16 {
            act[i] = cur[i].cast_signed();
        }
        if let Some(aq) = act_q {
            for i in 0..16 {
                aq[i] = pack_val_q(cur[i]);
            }
        }
    } else {
        for i in 0..16 {
            let sel = -i32::from((q_mask & BIT16[i]) != 0);
            act[i] = (act[i] & !sel) | (cur[i].cast_signed() & sel);
        }
        if let Some(aq) = act_q {
            for i in 0..16 {
                let sel = -i16::from((q_mask & BIT16[i]) != 0);
                aq[i] = (aq[i] & !sel) | (pack_val_q(cur[i]) & sel);
            }
        }
    }
    let mut grad_diff = 0_i32;
    if check_gradual {
        if q_mask == 0xFFFF {
            for i in 0..16 {
                grad_diff |= (oth[i] & i32::MAX) ^ (prev[i] as i32);
            }
        } else {
            for i in 0..16 {
                let sel = -i32::from((q_mask & BIT16[i]) != 0);
                grad_diff |= ((oth[i] & i32::MAX) ^ (prev[i] as i32)) & sel;
            }
        }
    }
    let mut s_flags = [0_u8; 16];
    for i in 0..16 {
        let v = cur[i] as i32;
        let p = prev[i] as i32;
        let o = old[i] as i32;
        let origin = if p > o { p } else { o };
        s_flags[i] = u8::from(origin.wrapping_sub(v) >= CHANGE_I);
    }
    (pack_16_u8(s_flags) & q_mask, grad_diff != 0)
}

/// 16-pixel SSE2 split directed turn filter reading ONLY `active` + `now`.
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::needless_bitwise_bool,
    reason = "photometric luminances fit positive i32; branchless masks preserve 4-wide SSE2"
)]
fn turn_mask_directed_split_16<const LIMITED: bool>(
    act: &[i32; 16],
    cur: &[u32; 16],
) -> (u16, u16, u16) {
    const CHANGE_I: i32 = (20 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    const CUTOFF_I: i32 = (160 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    let mut rise_flags = [0_u8; 16];
    let mut fall_flags = [0_u8; 16];
    let mut rev_flags = [0_u8; 16];
    for i in 0..16 {
        let a = act[i];
        let v = cur[i] as i32;
        let m = a >> 31;
        let ref_v = a & i32::MAX;
        let raw = v.wrapping_sub(ref_v);
        let diff = (raw ^ m).wrapping_sub(m);
        let is_cont = diff < 0;
        let is_rise = a < 0;
        rise_flags[i] = u8::from(is_cont & is_rise);
        fall_flags[i] = u8::from(is_cont & !is_rise);
        let rev_hit = if LIMITED {
            (diff == 0) | ((diff >= CHANGE_I) & !(is_rise & (v >= CUTOFF_I)))
        } else {
            (diff == 0) | (diff >= CHANGE_I)
        };
        rev_flags[i] = u8::from(rev_hit);
    }
    (
        pack_16_u8(rise_flags),
        pack_16_u8(fall_flags),
        pack_16_u8(rev_flags),
    )
}

/// 64-pixel SSE2 split directed turn filter returning `(rise_cont, fall_cont, rev)`.
#[inline]
fn turn_mask_directed_split_soa<const LIMITED: bool>(
    act64: &[i32; 64],
    now64: &[u32; 64],
    cand: u64,
) -> (u64, u64, u64) {
    let (act_q, _) = act64.as_chunks::<16>();
    let (now_q, _) = now64.as_chunks::<16>();
    let mut cr = 0_u64;
    let mut cf = 0_u64;
    let mut rev = 0_u64;
    macro_rules! quarter {
        ($q:expr) => {{
            let shift = $q * 16;
            let qm = ((cand >> shift) & 0xFFFF) as u16;
            if qm != 0 {
                let (r, f, rv) = turn_mask_directed_split_16::<LIMITED>(&act_q[$q], &now_q[$q]);
                cr |= u64::from(r & qm) << shift;
                cf |= u64::from(f & qm) << shift;
                rev |= u64::from(rv & qm) << shift;
            }
        }};
    }
    quarter!(0);
    quarter!(1);
    quarter!(2);
    quarter!(3);
    (cr, cf, rev)
}

#[inline(always)]
#[expect(
    clippy::cast_possible_wrap,
    clippy::needless_bitwise_bool,
    reason = "branchless bitwise logic preserves SSE2 auto-vectorization in directed-only check"
)]
fn turn_mask_directed_one_soa<const LIMITED: bool>(a: i32, v: u32, thresh: i32) -> bool {
    const BIAS: i32 = i32::MAX;
    const CUTOFF_I: i32 = (160 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    let vi = v as i32;
    let m = a >> 31;
    let ref_v = a & i32::MAX;
    let raw = vi.wrapping_sub(ref_v);
    let diff = (raw ^ m).wrapping_sub(m);
    let skip = if LIMITED {
        (diff.wrapping_add(BIAS) < thresh) | ((m < 0) & (diff > 0) & (vi >= CUTOFF_I))
    } else {
        diff.wrapping_add(BIAS) < thresh
    };
    !skip
}

/// 7-op baseline-SSE2 masked turn filter for permanently directed blocks (`all_directed == 1`):
/// reads ONLY `active` + `now` (-50% extrema bandwidth, zero `other` loads, zero `min`/`max`
/// emulation, zero stack writeback).
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::needless_range_loop,
    clippy::needless_bitwise_bool,
    reason = "branchless bitwise logic and 16-lane loop preserve SSE2 auto-vectorization"
)]
fn turn_mask_directed_soa<const LIMITED: bool>(
    act64: &[i32; 64],
    now64: &[u32; 64],
    mut cand: u64,
) -> u64 {
    const BIAS: i32 = i32::MAX;
    const STEP: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const THRESH: i32 = 0x8000_0000_u32.wrapping_add(STEP - 1) as i32;
    const CUTOFF_I: i32 = (160 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    if cand == 0 {
        return 0;
    }
    // Ultra-sparse fast path (<= 4 set bits) without POPCNT:
    let t1 = cand & cand.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 {
        let mut out = 0_u64;
        while cand != 0 {
            let k = cand.trailing_zeros() as usize;
            cand &= cand - 1;
            if turn_mask_directed_one_soa::<LIMITED>(act64[k], now64[k], THRESH) {
                out |= 1_u64 << k;
            }
        }
        return out;
    }
    let mut out = 0_u64;
    for quarter in 0..4 {
        let base = quarter * 16;
        let mut q_mask = ((cand >> base) & 0xFFFF) as u16;
        if q_mask == 0 {
            continue;
        }
        // <= 2 set bits scalar fast path per 16-pixel quarter:
        let qt1 = q_mask & q_mask.wrapping_sub(1);
        if (qt1 & qt1.wrapping_sub(1)) == 0 {
            while q_mask != 0 {
                let off = q_mask.trailing_zeros() as usize;
                q_mask &= q_mask - 1;
                let k = base + off;
                if turn_mask_directed_one_soa::<LIMITED>(act64[k], now64[k], THRESH) {
                    out |= 1_u64 << k;
                }
            }
            continue;
        }
        let mut flags = [0_u8; 16];
        for i in 0..16 {
            let k = base + i;
            let a = act64[k];
            let v = now64[k] as i32;
            let m = a >> 31;
            let ref_v = a & i32::MAX;
            let raw = v.wrapping_sub(ref_v);
            let diff = (raw ^ m).wrapping_sub(m);
            let skip = if LIMITED {
                (diff.wrapping_add(BIAS) < THRESH) | ((m < 0) & (diff > 0) & (v >= CUTOFF_I))
            } else {
                diff.wrapping_add(BIAS) < THRESH
            };
            flags[i] = u8::from(!skip);
        }
        let f0 = u64::from_le_bytes(flags[0..8].try_into().expect("8 flags"));
        let f1 = u64::from_le_bytes(flags[8..16].try_into().expect("8 flags"));
        let p0 = f0.wrapping_mul(0x0102_0408_1020_4080) >> 56;
        let p1 = f1.wrapping_mul(0x0102_0408_1020_4080) >> 56;
        let packed = (p0 | (p1 << 8)) & u64::from(q_mask);
        out |= packed << base;
    }
    out
}

#[inline(always)]
#[expect(
    clippy::cast_possible_wrap,
    reason = "single-pixel SoA turn filter with in-place DIR_NONE extension and optional bright-sky filter"
)]
fn turn_mask_ext_one_soa<const LIMITED: bool>(
    act: &mut i32,
    oth: &mut i32,
    v: u32,
    step_i: i32,
    thresh: i32,
) -> bool {
    const CUTOFF_I: i32 = (160 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    let a = *act;
    let o = *oth;
    if (a | o) >= 0 {
        let vi = v as i32;
        let nl = a.min(vi);
        let nh = o.max(vi);
        if nh.wrapping_sub(nl) < step_i || (LIMITED && nl >= CUTOFF_I) {
            if nl != a {
                *act = nl;
            }
            if nh != o {
                *oth = nh;
            }
            return false;
        }
        return true;
    }
    turn_mask_directed_one_soa::<LIMITED>(a, v, thresh)
}

/// Pure 4-wide `i32` baseline-SSE2 masked turn filter on `SoA` `(active, other)` arrays WITHOUT
/// reading `before` (-25% bandwidth!). Extends non-turning `DIR_NONE` bounds in-place without
/// dirtying cache lines on non-extending blocks, and when `LIMITED == true` filters bright-sky
/// no-ops (`>= 160 cd/m^2`). Callers guard scalar hits with `if v == old { continue; }`.
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::many_single_char_names,
    clippy::needless_bitwise_bool,
    reason = "branchless bitwise logic preserves SSE2 auto-vectorization in 16-lane turn filter"
)]
fn turn_mask_ext_soa<const LIMITED: bool>(
    active: &mut [i32],
    other: &mut [i32],
    now: &[u32],
    mut cand: u64,
) -> u64 {
    const BIAS: i32 = i32::MAX;
    const STEP: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const STEP_I: i32 = STEP.cast_signed();
    const THRESH: i32 = 0x8000_0000_u32.wrapping_add(STEP - 1) as i32;
    const CUTOFF_I: i32 = (160 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
    let len = active.len().min(other.len()).min(now.len());
    if len < 64 {
        cand &= (1_u64 << len) - 1;
    }
    if cand == 0 {
        return 0;
    }
    let t1 = cand & cand.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 || len < 64 {
        let mut out = 0_u64;
        while cand != 0 {
            let k = cand.trailing_zeros() as usize;
            cand &= cand - 1;
            if turn_mask_ext_one_soa::<LIMITED>(
                &mut active[k],
                &mut other[k],
                now[k],
                STEP_I,
                THRESH,
            ) {
                out |= 1_u64 << k;
            }
        }
        return out;
    }
    let act64: &mut [i32; 64] = (&mut active[..64]).try_into().expect("64-pixel block");
    let oth64: &mut [i32; 64] = (&mut other[..64]).try_into().expect("64-pixel block");
    let now64: &[u32; 64] = now[..64].try_into().expect("64-pixel block");
    let mut out = 0_u64;
    for quarter in 0..4 {
        let base = quarter * 16;
        let mut q_mask = ((cand >> base) & 0xFFFF) as u16;
        if q_mask == 0 {
            continue;
        }
        let qt1 = q_mask & q_mask.wrapping_sub(1);
        let qt2 = qt1 & qt1.wrapping_sub(1);
        if (qt2 & qt2.wrapping_sub(1)) == 0 {
            while q_mask != 0 {
                let off = q_mask.trailing_zeros() as usize;
                q_mask &= q_mask - 1;
                let k = base + off;
                if turn_mask_ext_one_soa::<LIMITED>(
                    &mut act64[k],
                    &mut oth64[k],
                    now64[k],
                    STEP_I,
                    THRESH,
                ) {
                    out |= 1_u64 << k;
                }
            }
            continue;
        }
        let mut flags = [0_u8; 16];
        let mut new_act = [0_i32; 16];
        let mut new_oth = [0_i32; 16];
        let mut ext_dirty = 0_i32;
        for i in 0..16 {
            let k = base + i;
            let v = now64[k] as i32;
            let a = act64[k];
            let o = oth64[k];
            let is_none = (a | o) >= 0;
            let na = if is_none { a.min(v) } else { a };
            let no = if is_none { o.max(v) } else { o };
            ext_dirty |= (na ^ a) | (no ^ o);
            new_act[i] = na;
            new_oth[i] = no;
            let none_hit = (no.wrapping_sub(na) >= STEP_I) & (!LIMITED | (na < CUTOFF_I));
            let m = a >> 31;
            let ref_v = a & i32::MAX;
            let raw = v.wrapping_sub(ref_v);
            let diff = (raw ^ m).wrapping_sub(m);
            let dir_skip = if LIMITED {
                (diff.wrapping_add(BIAS) < THRESH) | ((m < 0) & (diff > 0) & (v >= CUTOFF_I))
            } else {
                diff.wrapping_add(BIAS) < THRESH
            };
            flags[i] = u8::from(if is_none { none_hit } else { !dir_skip });
        }
        if ext_dirty != 0 {
            act64[base..base + 16].copy_from_slice(&new_act);
            oth64[base..base + 16].copy_from_slice(&new_oth);
        }
        let f0 = u64::from_le_bytes(flags[0..8].try_into().expect("8 flags"));
        let f1 = u64::from_le_bytes(flags[8..16].try_into().expect("8 flags"));
        let p0 = f0.wrapping_mul(0x0102_0408_1020_4080) >> 56;
        let p1 = f1.wrapping_mul(0x0102_0408_1020_4080) >> 56;
        let packed = (p0 | (p1 << 8)) & u64::from(q_mask);
        out |= packed << base;
    }
    out
}

#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "photometric luminances fit positive i32; sign bit encodes direction"
)]
fn advance_extrema_absolute_soa(
    act: &mut i32,
    oth: &mut i32,
    b: u32,
    v: u32,
    change: u32,
    max_dark: u32,
) -> Option<Direction> {
    let a_raw = *act;
    let o_raw = *oth;
    if a_raw < 0 {
        // DIR_RISING: active = hi | i32::MIN, other = lo >= 0
        let h = (a_raw & i32::MAX) as u32;
        let l = o_raw as u32;
        if v < h {
            if v <= max_dark && h - v >= change {
                *oth = a_raw;
                *act = v as i32;
                Some(Direction::Falling)
            } else {
                None
            }
        } else {
            if v > h {
                *act = (v as i32) | i32::MIN;
            }
            (l <= max_dark && v - l >= change).then_some(Direction::Rising)
        }
    } else if o_raw < 0 {
        // DIR_FALLING: active = lo >= 0, other = hi | i32::MIN
        let l = a_raw as u32;
        let h = (o_raw & i32::MAX) as u32;
        if v > l {
            if l <= max_dark && v - l >= change {
                *oth = a_raw;
                *act = (v as i32) | i32::MIN;
                Some(Direction::Rising)
            } else {
                None
            }
        } else {
            if v < l {
                *act = v as i32;
            }
            (v <= max_dark && h - v >= change).then_some(Direction::Falling)
        }
    } else {
        // DIR_NONE: active = lo >= 0, other = hi >= 0
        let l = a_raw as u32;
        let h = o_raw as u32;
        let nl = l.min(v);
        let nh = h.max(v);
        if v > b && nl <= max_dark && v - nl >= change {
            *act = (v as i32) | i32::MIN;
            *oth = nl as i32;
            Some(Direction::Rising)
        } else if v < b && v <= max_dark && nh - v >= change {
            *act = v as i32;
            *oth = (nh as i32) | i32::MIN;
            Some(Direction::Falling)
        } else {
            if nl != l {
                *act = nl as i32;
            }
            if nh != h {
                *oth = nh as i32;
            }
            None
        }
    }
}

/// Directed-only `SoA` masked turn update: continuations NEVER read or write `oth`.
#[inline(always)]
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "hot directed-only SoA turn update; sign bit of active encodes direction"
)]
fn masked_turn_directed_soa<const LIMITED: bool>(
    act: &mut i32,
    oth: &mut i32,
    value: u32,
) -> Option<Direction> {
    const STEP: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const MAX: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2 - 1;
    let a = *act;
    if a < 0 {
        let h = (a & i32::MAX) as u32;
        if value >= h {
            if value > h {
                *act = (value as i32) | i32::MIN;
            }
            return Some(Direction::Rising);
        }
        if h - value < STEP || (LIMITED && value > MAX) {
            return None;
        }
        *oth = a;
        *act = value as i32;
        Some(Direction::Falling)
    } else {
        let l = a as u32;
        if value <= l {
            if value < l {
                *act = value as i32;
            }
            return Some(Direction::Falling);
        }
        if value - l < STEP {
            return None;
        }
        *oth = a;
        *act = (value as i32) | i32::MIN;
        Some(Direction::Rising)
    }
}

/// Streamlined `SoA` masked turn update. Once `(active | other) < 0` under `LIMITED`, `low <= MAX`
/// is an invariant so rising samples always emit and bright falling drops (`value > MAX`) are a no-op.
#[inline]
fn masked_turn_soa<const LIMITED: bool>(
    act: &mut i32,
    oth: &mut i32,
    prior: u32,
    value: u32,
) -> Option<Direction> {
    const STEP: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const MAX: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2 - 1;
    if (*act | *oth) >= 0 {
        return advance_extrema_absolute_soa(
            act,
            oth,
            prior,
            value,
            STEP,
            if LIMITED { MAX } else { u32::MAX },
        );
    }
    masked_turn_directed_soa::<LIMITED>(act, oth, value)
}

/// Before the first turn, preserve samples that extend either end.
/// Caller must ensure `1 <= step <= 2^28` and all luminances are photometric (`<= 655_360_000`).
#[cfg(test)]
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

#[cfg(test)]
#[inline]
fn turn_mask_one(ext: Extrema, b: u32, v: u32, step_pair: u64) -> bool {
    const MID: u64 = 0x4000_0000_4000_0000;
    if v == b {
        return false;
    }
    let input = u64::from(v) | ((EXTREMA_MASK - u64::from(v)) << 32);
    let delta = (ext.0 ^ EXTREMA_MASK).wrapping_add(input);
    let adjusted = delta.wrapping_sub(step_pair);
    let kept = (delta ^ adjusted) | (ext.0 >> 1);
    (kept & MID) != MID
}

#[cfg(test)]
#[inline]
fn turn_mask_step_masked(
    extrema: &[Extrema],
    before: &[u32],
    now: &[u32],
    step: u32,
    mut cand: u64,
) -> u64 {
    const MID: u64 = 0x4000_0000_4000_0000;
    let len = extrema.len().min(before.len()).min(now.len());
    if len < 64 {
        cand &= (1_u64 << len) - 1;
    }
    if cand == 0 {
        return 0;
    }
    let step_pair = (u64::from(step) - 1) * 0x0001_0000_0001;
    // Ultra-sparse fast path (<= 4 set bits) without POPCNT:
    let t1 = cand & cand.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 || len < 64 {
        let mut out = 0_u64;
        while cand != 0 {
            let k = cand.trailing_zeros() as usize;
            cand &= cand - 1;
            if turn_mask_one(extrema[k], before[k], now[k], step_pair) {
                out |= 1_u64 << k;
            }
        }
        return out;
    }
    let ext64: &[Extrema; 64] = extrema[..64].try_into().expect("64-pixel block");
    let bef64: &[u32; 64] = before[..64].try_into().expect("64-pixel block");
    let now64: &[u32; 64] = now[..64].try_into().expect("64-pixel block");
    let bytes = cand.to_le_bytes();
    let mut out = 0_u64;
    for (eighth, &b_mask) in bytes.iter().enumerate() {
        if b_mask == 0 {
            continue;
        }
        let base = eighth * 8;
        if (b_mask & b_mask.wrapping_sub(1)) == 0 {
            let k = base + b_mask.trailing_zeros() as usize;
            if turn_mask_one(ext64[k], bef64[k], now64[k], step_pair) {
                out |= 1_u64 << k;
            }
            continue;
        }
        let mut flags = [0_u8; 8];
        #[expect(
            clippy::needless_range_loop,
            reason = "8-lane loop indexes flags, now64, bef64, and ext64 together"
        )]
        for i in 0..8 {
            let k = base + i;
            let v = now64[k];
            let b = bef64[k];
            let ext = ext64[k];
            let input = u64::from(v) | ((EXTREMA_MASK - u64::from(v)) << 32);
            let delta = (ext.0 ^ EXTREMA_MASK).wrapping_add(input);
            let adjusted = delta.wrapping_sub(step_pair);
            let kept = (delta ^ adjusted) | (ext.0 >> 1);
            flags[i] = u8::from(v != b) & u8::from((kept & MID) != MID);
        }
        let packed = (u64::from_le_bytes(flags).wrapping_mul(0x0102_0408_1020_4080) >> 56)
            & u64::from(b_mask);
        out |= packed << base;
    }
    out
}

#[cfg(test)]
#[inline]
fn turn_mask_masked(extrema: &[Extrema], before: &[u32], now: &[u32], cand: u64) -> u64 {
    const STEP: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    turn_mask_step_masked(extrema, before, now, STEP, cand)
}

/// For a shared history, each masked sample after the first turn either
/// reaches the active end again or reverses by at least the threshold.
/// The limited rule also ignores reversals above its darker-state cutoff.
#[cfg(test)]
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
    clippy::too_many_lines,
    clippy::needless_pass_by_value,
    reason = "extrema state view, long/short transition planes, prior luminance slices and optional masks"
)]
pub(crate) fn detect_short_turns(
    states: ExtremaSliceMut<'_>,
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
    for (block_idx, (((((s_act, s_oth), prev), cur), old_blk), (long_blk, short_blk))) in states
        .active[..len]
        .chunks_mut(64)
        .zip(states.other[..len].chunks_mut(64))
        .zip(before[..len].chunks(64))
        .zip(now[..len].chunks(64))
        .zip(older[..len].chunks(64))
        .zip(long[..len].chunks_mut(64).zip(short[..len].chunks_mut(64)))
        .enumerate()
    {
        let cand = if let Some(masks) = changed_mask {
            let m = masks[block_idx];
            if m == 0 {
                if let Some([lm, sm]) = tr_masks.as_mut() {
                    lm[block_idx] = 0;
                    sm[block_idx] = 0;
                }
                continue;
            }
            m
        } else {
            if same(prev, cur) {
                if let Some([lm, sm]) = tr_masks.as_mut() {
                    lm[block_idx] = 0;
                    sm[block_idx] = 0;
                }
                continue;
            }
            !0_u64
        };
        let dir_bits = states.all_directed.get(block_idx).copied().unwrap_or(0);
        let is_dir = dir_bits == ALL_QUARTERS_DIRECTED;
        let mut l_mask = 0_u64;
        let mut s_mask = 0_u64;
        let mut mask = if is_dir && cur.len() == 64 {
            let act64: &mut [i32; 64] = s_act.try_into().expect("64-pixel block");
            let oth64: &[i32; 64] = (&*s_oth).try_into().expect("64-pixel block");
            let prev64: &[u32; 64] = prev.try_into().expect("64-pixel block");
            let cur64: &[u32; 64] = cur.try_into().expect("64-pixel block");
            let old64: &[u32; 64] = old_blk.try_into().expect("64-pixel block");
            let (cont_rise, cont_fall, mut rev_mask) =
                turn_mask_directed_split_soa::<true>(act64, cur64, cand);
            if cont_rise != 0 {
                l_mask |= cont_rise;
                present = true;
                let mut rem = cont_rise;
                if (cont_rise & 0xFFFF) == 0xFFFF
                    || ((cont_rise >> 16) & 0xFFFF) == 0xFFFF
                    || ((cont_rise >> 32) & 0xFFFF) == 0xFFFF
                    || (cont_rise >> 48) == 0xFFFF
                {
                    let (act_q, _) = act64.as_chunks_mut::<16>();
                    let (oth_q, _) = oth64.as_chunks::<16>();
                    let (prev_q, _) = prev64.as_chunks::<16>();
                    let (cur_q, _) = cur64.as_chunks::<16>();
                    let (old_q, _) = old64.as_chunks::<16>();
                    for q in 0..4 {
                        let shift = q * 16;
                        if ((cont_rise >> shift) & 0xFFFF) == 0xFFFF {
                            let (sm, g) = apply_rise_cont_short_16::<true>(
                                &mut act_q[q],
                                &oth_q[q],
                                None,
                                &prev_q[q],
                                &cur_q[q],
                                &old_q[q],
                                !gradual,
                                0xFFFF,
                            );
                            gradual |= g;
                            long_blk[shift..shift + 16].fill(Some(Direction::Rising));
                            if sm != 0 {
                                s_mask |= u64::from(sm) << shift;
                                recent = true;
                                let mut m = sm;
                                while m != 0 {
                                    let i = m.trailing_zeros() as usize;
                                    m &= m - 1;
                                    short_blk[shift + i] = Some(Direction::Rising);
                                }
                            }
                            rem &= !(0xFFFF_u64 << shift);
                        }
                    }
                }
                while rem != 0 {
                    let k = rem.trailing_zeros() as usize;
                    rem &= rem - 1;
                    let prior = prev64[k];
                    let value = cur64[k];
                    act64[k] = value.cast_signed() | i32::MIN;
                    long_blk[k] = Some(Direction::Rising);
                    if !gradual && origin_soa(oth64[k]) != prior {
                        gradual = true;
                    }
                    let origin = prior.min(old64[k]);
                    if value - origin >= CHANGE && origin < CUTOFF {
                        short_blk[k] = Some(Direction::Rising);
                        s_mask |= 1_u64 << k;
                        recent = true;
                    }
                }
            }
            if cont_fall != 0 {
                l_mask |= cont_fall;
                present = true;
                let mut rem = cont_fall;
                if (cont_fall & 0xFFFF) == 0xFFFF
                    || ((cont_fall >> 16) & 0xFFFF) == 0xFFFF
                    || ((cont_fall >> 32) & 0xFFFF) == 0xFFFF
                    || (cont_fall >> 48) == 0xFFFF
                {
                    let (act_q, _) = act64.as_chunks_mut::<16>();
                    let (oth_q, _) = oth64.as_chunks::<16>();
                    let (prev_q, _) = prev64.as_chunks::<16>();
                    let (cur_q, _) = cur64.as_chunks::<16>();
                    let (old_q, _) = old64.as_chunks::<16>();
                    for q in 0..4 {
                        let shift = q * 16;
                        if ((cont_fall >> shift) & 0xFFFF) == 0xFFFF {
                            let (sm, g) = apply_fall_cont_short_16(
                                &mut act_q[q],
                                &oth_q[q],
                                None,
                                &prev_q[q],
                                &cur_q[q],
                                &old_q[q],
                                !gradual,
                                0xFFFF,
                            );
                            gradual |= g;
                            long_blk[shift..shift + 16].fill(Some(Direction::Falling));
                            if sm != 0 {
                                s_mask |= u64::from(sm) << shift;
                                recent = true;
                                let mut m = sm;
                                while m != 0 {
                                    let i = m.trailing_zeros() as usize;
                                    m &= m - 1;
                                    short_blk[shift + i] = Some(Direction::Falling);
                                }
                            }
                            rem &= !(0xFFFF_u64 << shift);
                        }
                    }
                }
                while rem != 0 {
                    let k = rem.trailing_zeros() as usize;
                    rem &= rem - 1;
                    let prior = prev64[k];
                    let value = cur64[k];
                    act64[k] = value.cast_signed();
                    long_blk[k] = Some(Direction::Falling);
                    if !gradual && origin_soa(oth64[k]) != prior {
                        gradual = true;
                    }
                    let origin = prior.max(old64[k]);
                    if origin - value >= CHANGE {
                        short_blk[k] = Some(Direction::Falling);
                        s_mask |= 1_u64 << k;
                        recent = true;
                    }
                }
            }
            let rt1 = rev_mask & rev_mask.wrapping_sub(1);
            let rt2 = rt1 & rt1.wrapping_sub(1);
            if (rt2 & rt2.wrapping_sub(1)) != 0 {
                let (eq_rise, eq_fall, rem_rev) =
                    filter_dense_directed_short_64(act64, prev64, cur64, old64, rev_mask);
                rev_mask = rem_rev;
                if eq_rise != 0 {
                    l_mask |= eq_rise;
                    present = true;
                    let mut m = eq_rise;
                    for q in 0..4 {
                        let shift = q * 16;
                        if ((eq_rise >> shift) & 0xFFFF) == 0xFFFF {
                            long_blk[shift..shift + 16].fill(Some(Direction::Rising));
                            if !gradual {
                                for k in shift..shift + 16 {
                                    if origin_soa(oth64[k]) != prev64[k] {
                                        gradual = true;
                                        break;
                                    }
                                }
                            }
                            m &= !(0xFFFF_u64 << shift);
                        }
                    }
                    while m != 0 {
                        let k = m.trailing_zeros() as usize;
                        m &= m - 1;
                        long_blk[k] = Some(Direction::Rising);
                        if !gradual && origin_soa(oth64[k]) != prev64[k] {
                            gradual = true;
                        }
                    }
                }
                if eq_fall != 0 {
                    l_mask |= eq_fall;
                    present = true;
                    let mut m = eq_fall;
                    for q in 0..4 {
                        let shift = q * 16;
                        if ((eq_fall >> shift) & 0xFFFF) == 0xFFFF {
                            long_blk[shift..shift + 16].fill(Some(Direction::Falling));
                            if !gradual {
                                for k in shift..shift + 16 {
                                    if origin_soa(oth64[k]) != prev64[k] {
                                        gradual = true;
                                        break;
                                    }
                                }
                            }
                            m &= !(0xFFFF_u64 << shift);
                        }
                    }
                    while m != 0 {
                        let k = m.trailing_zeros() as usize;
                        m &= m - 1;
                        long_blk[k] = Some(Direction::Falling);
                        if !gradual && origin_soa(oth64[k]) != prev64[k] {
                            gradual = true;
                        }
                    }
                }
            }
            rev_mask
        } else {
            turn_mask_ext_soa::<true>(s_act, s_oth, cur, cand)
        };
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let prior = prev[offset];
            let value = cur[offset];
            if value == prior {
                continue;
            }
            let event = if ((dir_bits >> (offset >> 4)) & 1) != 0 {
                masked_turn_directed_soa::<true>(&mut s_act[offset], &mut s_oth[offset], value)
            } else {
                masked_turn_soa::<true>(&mut s_act[offset], &mut s_oth[offset], prior, value)
            };
            if event.is_none() {
                continue;
            }
            let bit = 1_u64 << offset;
            long_blk[offset] = event;
            l_mask |= bit;
            present = true;
            if !gradual {
                gradual = origin_soa(s_oth[offset]) != prior;
            }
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
        if !is_dir
            && cur.len() == 64
            && l_mask != 0
            && let Some(dir_slot) = states.all_directed.get_mut(block_idx)
        {
            let newly = promote_quarters_directed(
                (&*s_act).try_into().expect("64-pixel block"),
                (&*s_oth).try_into().expect("64-pixel block"),
                dir_bits,
                l_mask,
            );
            if newly != 0 {
                *dir_slot = dir_bits | newly;
            }
        }
        if let Some([lm, sm]) = tr_masks.as_mut() {
            lm[block_idx] = l_mask;
            sm[block_idx] = s_mask;
        }
    }
    (present, gradual, recent)
}

/// Like [`detect_short_turns`], writing compact 64-pixel `(rise, fall)` bitsets directly
/// instead of `Option<Direction>` arrays and separate transition masks.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "extrema state, long/short (rise, fall) bitsets, prior luminance slices, cutoff hint and optional mask"
)]
pub(crate) fn detect_short_turns_bits(
    states: ExtremaSliceMut<'_>,
    rise: [&mut [u64]; 2],
    fall: [&mut [u64]; 2],
    older: &[u32],
    before: &[u32],
    now: &[u32],
    now_q: Option<&[i16]>,
    changed_mask: Option<&[u64]>,
    now_below_cutoff: bool,
    need_gradual: bool,
) -> (bool, bool, bool) {
    if now_below_cutoff {
        detect_short_turns_bits_inner::<false>(
            states,
            rise,
            fall,
            older,
            before,
            now,
            now_q,
            changed_mask,
            need_gradual,
        )
    } else {
        detect_short_turns_bits_inner::<true>(
            states,
            rise,
            fall,
            older,
            before,
            now,
            now_q,
            changed_mask,
            need_gradual,
        )
    }
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_pass_by_value,
    reason = "specialized LIMITED/BELOW_CUTOFF short-turns bitset kernel with split continuation/reversal loops"
)]
fn detect_short_turns_bits_inner<const LIMITED: bool>(
    states: ExtremaSliceMut<'_>,
    rise: [&mut [u64]; 2],
    fall: [&mut [u64]; 2],
    older: &[u32],
    before: &[u32],
    now: &[u32],
    now_q: Option<&[i16]>,
    changed_mask: Option<&[u64]>,
    need_gradual: bool,
) -> (bool, bool, bool) {
    const CHANGE: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const CUTOFF: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2;
    let [l_rise_out, s_rise_out] = rise;
    let [l_fall_out, s_fall_out] = fall;
    let mut present = false;
    let mut gradual = false;
    let mut check_gradual = need_gradual;
    let mut recent = false;
    let len = states
        .len()
        .min(before.len())
        .min(now.len())
        .min(older.len());
    let num_blocks = len.div_ceil(64);
    let l_rise_out = &mut l_rise_out[..num_blocks];
    let l_fall_out = &mut l_fall_out[..num_blocks];
    let s_rise_out = &mut s_rise_out[..num_blocks];
    let s_fall_out = &mut s_fall_out[..num_blocks];
    let cm_slice = changed_mask.map(|m| &m[..num_blocks]);
    let has_q = states.active_q.len() >= len && states.other_q.len() >= len;
    let now_q_slice = now_q.filter(|nq| nq.len() >= len);
    for (block_idx, ((((s_act, s_oth), prev), cur), old_blk)) in states.active[..len]
        .chunks_mut(64)
        .zip(states.other[..len].chunks_mut(64))
        .zip(before[..len].chunks(64))
        .zip(now[..len].chunks(64))
        .zip(older[..len].chunks(64))
        .enumerate()
    {
        let cand = if let Some(masks) = cm_slice {
            let m = masks[block_idx];
            if m == 0 {
                l_rise_out[block_idx] = 0;
                l_fall_out[block_idx] = 0;
                s_rise_out[block_idx] = 0;
                s_fall_out[block_idx] = 0;
                continue;
            }
            m
        } else {
            if same(prev, cur) {
                l_rise_out[block_idx] = 0;
                l_fall_out[block_idx] = 0;
                s_rise_out[block_idx] = 0;
                s_fall_out[block_idx] = 0;
                continue;
            }
            !0_u64
        };
        let dir_bits = states.all_directed.get(block_idx).copied().unwrap_or(0);
        let mut l_rise = 0_u64;
        let mut l_fall = 0_u64;
        let mut s_rise = 0_u64;
        let mut s_fall = 0_u64;
        if cur.len() == 64 {
            let start = block_idx * 64;
            let end = start + 64;
            let act64: &mut [i32; 64] = s_act.try_into().expect("64-pixel block");
            let oth64: &mut [i32; 64] = s_oth.try_into().expect("64-pixel block");
            let prev64: &[u32; 64] = prev.try_into().expect("64-pixel block");
            let cur64: &[u32; 64] = cur.try_into().expect("64-pixel block");
            let old64: &[u32; 64] = old_blk.try_into().expect("64-pixel block");
            let use_q = has_q && now_q_slice.is_some();
            let mut act_q64: Option<&mut [i16; 64]> = use_q.then(|| {
                (&mut states.active_q[start..end])
                    .try_into()
                    .expect("64-pixel block")
            });
            let mut oth_q64: Option<&mut [i16; 64]> = use_q.then(|| {
                (&mut states.other_q[start..end])
                    .try_into()
                    .expect("64-pixel block")
            });
            let now_q64: Option<&[i16; 64]> =
                now_q_slice.map(|nq| (&nq[start..end]).try_into().expect("64-pixel block"));
            let (cont_rise, cont_fall, mut rev_mask) = if let (Some(aq), Some(oq), Some(nq)) =
                (act_q64.as_deref(), oth_q64.as_deref(), now_q64)
            {
                turn_mask_q_block::<LIMITED>(dir_bits, aq, oq, nq, cand)
            } else if dir_bits == ALL_QUARTERS_DIRECTED {
                (0, 0, turn_mask_directed_soa::<LIMITED>(act64, cur64, cand))
            } else {
                (
                    0,
                    0,
                    turn_mask_ext_soa::<LIMITED>(act64, oth64, cur64, cand),
                )
            };
            // Strict rising continuations (DIR_RISING, v > hi >= prior): clean-other, branch-free.
            if cont_rise != 0 {
                l_rise |= cont_rise;
                present = true;
                let mut m = cont_rise;
                let ct1 = cont_rise & cont_rise.wrapping_sub(1);
                let ct2 = ct1 & ct1.wrapping_sub(1);
                let ct3 = ct2 & ct2.wrapping_sub(1);
                if (ct3 & ct3.wrapping_sub(1)) != 0 {
                    let (act_q, _) = act64.as_chunks_mut::<16>();
                    let (oth_q, _) = oth64.as_chunks::<16>();
                    let (prev_q, _) = prev64.as_chunks::<16>();
                    let (cur_q, _) = cur64.as_chunks::<16>();
                    let (old_q, _) = old64.as_chunks::<16>();
                    let mut aq_chunks = act_q64.as_deref_mut().map(|a| a.as_chunks_mut::<16>().0);
                    macro_rules! quarter_rise {
                        ($q:expr) => {{
                            let shift = $q * 16;
                            let qm = ((cont_rise >> shift) & 0xFFFF) as u16;
                            if has_at_least_5_bits_u16(qm) {
                                let (sm, g) = apply_rise_cont_short_16::<LIMITED>(
                                    &mut act_q[$q],
                                    &oth_q[$q],
                                    aq_chunks.as_deref_mut().map(|a| &mut a[$q]),
                                    &prev_q[$q],
                                    &cur_q[$q],
                                    &old_q[$q],
                                    check_gradual,
                                    qm,
                                );
                                if g {
                                    gradual = true;
                                    check_gradual = false;
                                }
                                if sm != 0 {
                                    s_rise |= u64::from(sm) << shift;
                                    recent = true;
                                }
                                m &= !(0xFFFF_u64 << shift);
                            }
                        }};
                    }
                    quarter_rise!(0);
                    quarter_rise!(1);
                    quarter_rise!(2);
                    quarter_rise!(3);
                }
                while m != 0 {
                    let k = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let prior = prev64[k];
                    let value = cur64[k];
                    debug_assert!(act64[k] < 0 && value > prior);
                    act64[k] = value.cast_signed() | i32::MIN;
                    if let Some(aq) = act_q64.as_deref_mut() {
                        aq[k] = pack_val_q(value) | i16::MIN;
                    }
                    if check_gradual && origin_soa(oth64[k]) != prior {
                        gradual = true;
                        check_gradual = false;
                    }
                    let short_hit = if value - prior >= CHANGE && (!LIMITED || prior < CUTOFF) {
                        true
                    } else {
                        let origin = prior.min(old64[k]);
                        value - origin >= CHANGE && (!LIMITED || origin < CUTOFF)
                    };
                    if short_hit {
                        s_rise |= 1_u64 << k;
                        recent = true;
                    }
                }
            }
            // Strict falling continuations (DIR_FALLING, v < lo <= prior, v < CUTOFF): clean-other, branch-free.
            if cont_fall != 0 {
                l_fall |= cont_fall;
                present = true;
                let mut m = cont_fall;
                let ct1 = cont_fall & cont_fall.wrapping_sub(1);
                let ct2 = ct1 & ct1.wrapping_sub(1);
                let ct3 = ct2 & ct2.wrapping_sub(1);
                if (ct3 & ct3.wrapping_sub(1)) != 0 {
                    let (act_q, _) = act64.as_chunks_mut::<16>();
                    let (oth_q, _) = oth64.as_chunks::<16>();
                    let (prev_q, _) = prev64.as_chunks::<16>();
                    let (cur_q, _) = cur64.as_chunks::<16>();
                    let (old_q, _) = old64.as_chunks::<16>();
                    let mut aq_chunks = act_q64.as_deref_mut().map(|a| a.as_chunks_mut::<16>().0);
                    macro_rules! quarter_fall {
                        ($q:expr) => {{
                            let shift = $q * 16;
                            let qm = ((cont_fall >> shift) & 0xFFFF) as u16;
                            if has_at_least_5_bits_u16(qm) {
                                let (sm, g) = apply_fall_cont_short_16(
                                    &mut act_q[$q],
                                    &oth_q[$q],
                                    aq_chunks.as_deref_mut().map(|a| &mut a[$q]),
                                    &prev_q[$q],
                                    &cur_q[$q],
                                    &old_q[$q],
                                    check_gradual,
                                    qm,
                                );
                                if g {
                                    gradual = true;
                                    check_gradual = false;
                                }
                                if sm != 0 {
                                    s_fall |= u64::from(sm) << shift;
                                    recent = true;
                                }
                                m &= !(0xFFFF_u64 << shift);
                            }
                        }};
                    }
                    quarter_fall!(0);
                    quarter_fall!(1);
                    quarter_fall!(2);
                    quarter_fall!(3);
                }
                while m != 0 {
                    let k = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let prior = prev64[k];
                    let value = cur64[k];
                    debug_assert!(act64[k] >= 0 && oth64[k] < 0 && value < prior && value < CUTOFF);
                    act64[k] = value.cast_signed();
                    if let Some(aq) = act_q64.as_deref_mut() {
                        aq[k] = pack_val_q(value);
                    }
                    if check_gradual && origin_soa(oth64[k]) != prior {
                        gradual = true;
                        check_gradual = false;
                    }
                    let short_hit = if prior - value >= CHANGE {
                        true
                    } else {
                        let origin = prior.max(old64[k]);
                        origin - value >= CHANGE
                    };
                    if short_hit {
                        s_fall |= 1_u64 << k;
                        recent = true;
                    }
                }
            }
            if dir_bits == ALL_QUARTERS_DIRECTED {
                let rt1 = rev_mask & rev_mask.wrapping_sub(1);
                let rt2 = rt1 & rt1.wrapping_sub(1);
                if (rt2 & rt2.wrapping_sub(1)) != 0 {
                    let (eq_rise, eq_fall, rem_rev) =
                        filter_dense_directed_short_64(act64, prev64, cur64, old64, rev_mask);
                    rev_mask = rem_rev;
                    if (eq_rise | eq_fall) != 0 {
                        l_rise |= eq_rise;
                        l_fall |= eq_fall;
                        present = true;
                        if check_gradual {
                            let mut em = eq_rise | eq_fall;
                            while em != 0 {
                                let k = em.trailing_zeros() as usize;
                                em &= em - 1;
                                if origin_soa(oth64[k]) != prev64[k] {
                                    gradual = true;
                                    check_gradual = false;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            while rev_mask != 0 {
                let offset = rev_mask.trailing_zeros() as usize;
                rev_mask &= rev_mask - 1;
                let prior = prev64[offset];
                let value = cur64[offset];
                if value == prior {
                    continue;
                }
                let q_dir = ((dir_bits >> (offset >> 4)) & 1) != 0;
                let dir = if q_dir {
                    let prev_a = act64[offset];
                    let Some(dir) = masked_turn_directed_soa::<LIMITED>(
                        &mut act64[offset],
                        &mut oth64[offset],
                        value,
                    ) else {
                        continue;
                    };
                    let new_a = act64[offset];
                    if new_a != prev_a
                        && let Some(aq) = act_q64.as_deref_mut()
                    {
                        aq[offset] = pack_active_q(new_a);
                    }
                    dir
                } else {
                    let prev_a = act64[offset];
                    let prev_o = oth64[offset];
                    let dir_opt = masked_turn_soa::<LIMITED>(
                        &mut act64[offset],
                        &mut oth64[offset],
                        prior,
                        value,
                    );
                    let new_a = act64[offset];
                    let new_o = oth64[offset];
                    if (new_a != prev_a || new_o != prev_o)
                        && let Some(aq) = act_q64.as_deref_mut()
                        && let Some(oq) = oth_q64.as_deref_mut()
                    {
                        let (pa, po) = pack_extrema_q(new_a, new_o);
                        aq[offset] = pa;
                        oq[offset] = po;
                    }
                    let Some(dir) = dir_opt else {
                        continue;
                    };
                    dir
                };
                let bit = 1_u64 << offset;
                if dir == Direction::Rising {
                    l_rise |= bit;
                } else {
                    l_fall |= bit;
                }
                present = true;
                if check_gradual && origin_soa(oth64[offset]) != prior {
                    gradual = true;
                    check_gradual = false;
                }
                let short_hit =
                    if value.abs_diff(prior) >= CHANGE && (!LIMITED || value.min(prior) < CUTOFF) {
                        true
                    } else {
                        let old = old64[offset];
                        let origin = if prior < value {
                            prior.min(old)
                        } else {
                            prior.max(old)
                        };
                        value.abs_diff(origin) >= CHANGE && (!LIMITED || value.min(origin) < CUTOFF)
                    };
                if short_hit {
                    if dir == Direction::Rising {
                        s_rise |= bit;
                    } else {
                        s_fall |= bit;
                    }
                    recent = true;
                }
            }
            if dir_bits != ALL_QUARTERS_DIRECTED
                && (l_rise | l_fall) != 0
                && let Some(dir_slot) = states.all_directed.get_mut(block_idx)
            {
                let newly = promote_quarters_directed(act64, oth64, dir_bits, l_rise | l_fall);
                if newly != 0 {
                    *dir_slot = dir_bits | newly;
                    #[cfg(debug_assertions)]
                    if let Some(aq) = act_q64.as_deref() {
                        for q in 0..4 {
                            if ((newly >> q) & 1) != 0 {
                                for k in (q * 16)..(q * 16 + 16) {
                                    debug_assert_eq!(aq[k], pack_active_q(act64[k]));
                                }
                            }
                        }
                    }
                }
            }
        } else {
            let mut mask = turn_mask_ext_soa::<LIMITED>(s_act, s_oth, cur, cand);
            while mask != 0 {
                let offset = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let prior = prev[offset];
                let value = cur[offset];
                if value == prior {
                    continue;
                }
                let Some(dir) = masked_turn_soa::<LIMITED>(
                    &mut s_act[offset],
                    &mut s_oth[offset],
                    prior,
                    value,
                ) else {
                    continue;
                };
                let bit = 1_u64 << offset;
                if dir == Direction::Rising {
                    l_rise |= bit;
                } else {
                    l_fall |= bit;
                }
                present = true;
                if check_gradual && origin_soa(s_oth[offset]) != prior {
                    gradual = true;
                    check_gradual = false;
                }
                let old = old_blk[offset];
                let origin = if prior < value {
                    prior.min(old)
                } else {
                    prior.max(old)
                };
                if value.abs_diff(origin) >= CHANGE && (!LIMITED || value.min(origin) < CUTOFF) {
                    if dir == Direction::Rising {
                        s_rise |= bit;
                    } else {
                        s_fall |= bit;
                    }
                    recent = true;
                }
            }
        }
        l_rise_out[block_idx] = l_rise;
        l_fall_out[block_idx] = l_fall;
        s_rise_out[block_idx] = s_rise;
        s_fall_out[block_idx] = s_fall;
    }
    (present, gradual, recent)
}

pub(crate) struct TurningBand<'a> {
    pub(crate) extrema: ExtremaSliceMut<'a>,
    pub(crate) transitions: &'a mut [Option<Direction>],
    pub(crate) origins: Option<&'a mut [u32]>,
    pub(crate) clear: bool,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "ExtremaSliceMut is a lightweight mutable view struct passed by value"
)]
pub(crate) fn restore_turns(dst: ExtremaSliceMut<'_>, src: ExtremaSlice<'_>, split: &[u64]) {
    let has_q = dst.active_q.len() >= dst.active.len() && dst.other_q.len() >= dst.active.len();
    for (block_idx, (((d_act, d_oth), (s_act, s_oth)), &mask)) in dst
        .active
        .chunks_mut(64)
        .zip(dst.other.chunks_mut(64))
        .zip(src.active.chunks(64).zip(src.other.chunks(64)))
        .zip(split)
        .enumerate()
    {
        let base = block_idx * 64;
        if mask == 0 {
            d_act.copy_from_slice(s_act);
            d_oth.copy_from_slice(s_oth);
            if has_q {
                for i in 0..d_act.len() {
                    let (pa, po) = pack_extrema_q(s_act[i], s_oth[i]);
                    dst.active_q[base + i] = pa;
                    dst.other_q[base + i] = po;
                }
            }
            if let Some(dd) = dst.all_directed.get_mut(block_idx) {
                *dd = src.all_directed.get(block_idx).copied().unwrap_or(0);
            }
        } else {
            for (i, ((da, do_), (&sa, &so))) in d_act
                .iter_mut()
                .zip(d_oth.iter_mut())
                .zip(s_act.iter().zip(s_oth.iter()))
                .enumerate()
            {
                if mask >> i & 1 == 0 {
                    *da = sa;
                    *do_ = so;
                    if has_q {
                        let (pa, po) = pack_extrema_q(sa, so);
                        dst.active_q[base + i] = pa;
                        dst.other_q[base + i] = po;
                    }
                }
            }
            if let Some(dd) = dst.all_directed.get_mut(block_idx) {
                let src_d = src.all_directed.get(block_idx).copied().unwrap_or(0);
                let mut merged = *dd & src_d;
                for q in 0..4 {
                    if (mask & (0xFFFF_u64 << (q * 16))) == 0 {
                        merged |= src_d & (1_u8 << q);
                    }
                }
                *dd = merged;
            }
        }
    }
}

#[expect(
    clippy::needless_bitwise_bool,
    reason = "branchless bitwise logic preserves SSE2 auto-vectorization"
)]
fn different_extrema_soa(a_act: &[i32], a_oth: &[i32], b_act: &[i32], b_oth: &[i32]) -> u64 {
    let mut flags = [0_u8; 64];
    let len = a_act.len().min(b_act.len());
    for (k, flag) in flags[..len].iter_mut().enumerate() {
        *flag = u8::from((a_act[k] != b_act[k]) | (a_oth[k] != b_oth[k]));
    }
    pack_flags_64(&flags, len)
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "paired adjacent-extrema detector sharing unchanged-block masks, transition masks, and direction counts"
)]
pub(crate) fn detect_turns(
    mut bands: [TurningBand<'_>; 2],
    split: &mut [u64],
    first: bool,
    before: &[u32],
    now: &[u32],
    changed_mask: Option<&[u64]>,
    mut tr_masks: Option<[&mut [u64]; 2]>,
    lim_counts: &mut [usize; 2],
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
    if first {
        for (block, different) in split.iter_mut().enumerate() {
            let start = block * 64;
            let end = (start + 64).min(now.len());
            if start < end {
                *different = different_extrema_soa(
                    &lim.extrema.active[start..end],
                    &lim.extrema.other[start..end],
                    &all.extrema.active[start..end],
                    &all.extrema.other[start..end],
                );
            }
        }
    }
    for (block, ((prev, cur), different)) in
        before.chunks(64).zip(now.chunks(64)).zip(split).enumerate()
    {
        let start = block * 64;
        let end = start + cur.len();
        let a_act = &mut lim.extrema.active[start..end];
        let a_oth = &mut lim.extrema.other[start..end];
        let b_act = &mut all.extrema.active[start..end];
        let b_oth = &mut all.extrema.other[start..end];
        let ch = if let Some(masks) = changed_mask {
            let m = masks[block];
            if m == 0 {
                if let Some([lm, am]) = tr_masks.as_mut() {
                    lm[block] = 0;
                    am[block] = 0;
                }
                continue;
            }
            m
        } else {
            if same(prev, cur) {
                if let Some([lm, am]) = tr_masks.as_mut() {
                    lm[block] = 0;
                    am[block] = 0;
                }
                continue;
            }
            !0_u64
        };
        let mut l_mask = 0_u64;
        let mut a_mask = 0_u64;
        let a_dir_bits = lim.extrema.all_directed.get(block).copied().unwrap_or(0);
        let a_dir = a_dir_bits == ALL_QUARTERS_DIRECTED;
        let all_a = if a_dir && cur.len() == 64 {
            turn_mask_directed_soa::<false>(
                (&*a_act).try_into().expect("64-pixel block"),
                cur.try_into().expect("64-pixel block"),
                ch,
            )
        } else {
            turn_mask_ext_soa::<false>(a_act, a_oth, cur, ch)
        };
        let mut shared = all_a & !*different;
        let act_a = all_a & *different;
        let sep = *different & ch;
        let act_b = if sep != 0 {
            turn_mask_ext_soa::<false>(b_act, b_oth, cur, sep)
        } else {
            0
        };
        while shared != 0 {
            let k = shared.trailing_zeros() as usize;
            shared &= shared - 1;
            let old = prev[k];
            let v = cur[k];
            if v == old {
                continue;
            }
            let mut na = a_act[k];
            let mut no = a_oth[k];
            if let Some(dir) = masked_turn_soa::<false>(&mut na, &mut no, old, v) {
                let origin = origin_soa(no);
                let pix = start + k;
                let bit = 1_u64 << k;
                if v.min(origin) >= CUTOFF {
                    all.transitions[pix] = Some(dir);
                    a_mask |= bit;
                    if let Some(org) = all.origins.as_deref_mut() {
                        org[pix] = origin;
                    }
                    found[1].0 = true;
                    found[1].1 |= origin != old;
                    visit(pix, old, v, dir);
                    if let Some(ldir) = advance_extrema_absolute_soa(
                        &mut a_act[k],
                        &mut a_oth[k],
                        old,
                        v,
                        CHANGE,
                        CUTOFF - 1,
                    ) {
                        let l_org = origin_soa(a_oth[k]);
                        lim.transitions[pix] = Some(ldir);
                        l_mask |= bit;
                        if let Some(org) = lim.origins.as_deref_mut() {
                            org[pix] = l_org;
                        }
                        found[0].0 = true;
                        found[0].1 |= l_org != old;
                        lim_counts[ldir.index()] += 1;
                    }
                    if na != a_act[k] || no != a_oth[k] {
                        *different |= bit;
                        b_act[k] = na;
                        b_oth[k] = no;
                    }
                    continue;
                }
                lim.transitions[pix] = Some(dir);
                all.transitions[pix] = Some(dir);
                l_mask |= bit;
                a_mask |= bit;
                if let Some(org) = lim.origins.as_deref_mut() {
                    org[pix] = origin;
                }
                if let Some(org) = all.origins.as_deref_mut() {
                    org[pix] = origin;
                }
                found[0].0 = true;
                found[1].0 = true;
                found[0].1 |= origin != old;
                found[1].1 |= origin != old;
                lim_counts[dir.index()] += 1;
                visit(pix, old, v, dir);
            }
            a_act[k] = na;
            a_oth[k] = no;
        }
        let mut mask = act_a | act_b;
        while mask != 0 {
            let k = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let old = prev[k];
            let v = cur[k];
            if v == old {
                continue;
            }
            let pix = start + k;
            let bit = 1_u64 << k;
            let mut na = b_act[k];
            let mut no = b_oth[k];
            if (act_b & bit) != 0
                && let Some(direction) =
                    advance_extrema_absolute_soa(&mut na, &mut no, old, v, CHANGE, u32::MAX)
            {
                let origin = origin_soa(no);
                all.transitions[pix] = Some(direction);
                a_mask |= bit;
                if let Some(org) = all.origins.as_deref_mut() {
                    org[pix] = origin;
                }
                found[1].0 = true;
                found[1].1 |= origin != old;
                visit(pix, old, v, direction);
            }
            if (act_a & bit) != 0
                && let Some(dir) = advance_extrema_absolute_soa(
                    &mut a_act[k],
                    &mut a_oth[k],
                    old,
                    v,
                    CHANGE,
                    CUTOFF - 1,
                )
            {
                let origin = origin_soa(a_oth[k]);
                lim.transitions[pix] = Some(dir);
                l_mask |= bit;
                if let Some(org) = lim.origins.as_deref_mut() {
                    org[pix] = origin;
                }
                found[0].0 = true;
                found[0].1 |= origin != old;
                lim_counts[dir.index()] += 1;
            }
            if na == a_act[k] && no == a_oth[k] {
                *different &= !bit;
            } else {
                b_act[k] = na;
                b_oth[k] = no;
            }
        }
        if !a_dir
            && cur.len() == 64
            && l_mask != 0
            && let Some(dir_slot) = lim.extrema.all_directed.get_mut(block)
        {
            let newly = promote_quarters_directed(
                (&*a_act).try_into().expect("64-pixel block"),
                (&*a_oth).try_into().expect("64-pixel block"),
                a_dir_bits,
                l_mask,
            );
            if newly != 0 {
                *dir_slot = a_dir_bits | newly;
            }
        }
        if let Some([lm, am]) = tr_masks.as_mut() {
            lm[block] = l_mask;
            am[block] = a_mask;
        }
    }
    found
}

pub(crate) struct TurningBandBits<'a> {
    pub(crate) extrema: ExtremaSliceMut<'a>,
    pub(crate) rise: &'a mut [u64],
    pub(crate) fall: &'a mut [u64],
    pub(crate) origins: Option<&'a mut [u32]>,
}

/// Summary outputs returned by [`detect_turns_and_joint_bits`].
#[derive(Clone, Copy, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "summary presence flags for the fused turn/joint/trace/tier outputs"
)]
pub(crate) struct TurnsAndJointOut {
    pub(crate) found_tcut: (bool, bool),
    pub(crate) found_tall: (bool, bool),
    pub(crate) any_jall: bool,
    pub(crate) any_jcut: bool,
    pub(crate) any_trace: bool,
    pub(crate) tcut_counts: [usize; 2],
    pub(crate) trace_counts: [usize; 2],
    pub(crate) turns_scene: [u64; 2],
    pub(crate) joint_scene: [u64; 2],
    pub(crate) any_strong_turns: bool,
    pub(crate) any_strong_joint: bool,
    pub(crate) tall_differs_from_tcut: bool,
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hoists SDR StrengthLimit to a single integer compare"
)]
fn sdr_more_than_threshold(limit: Option<crate::rule_set::StrengthLimit>) -> Option<u32> {
    let lim = limit?;
    if lim.bright_state_share.is_some()
        || !matches!(lim.comparison, crate::rule_set::Comparison::MoreThan)
    {
        return None;
    }
    u32::try_from(u64::from(lim.change_cd_m2) * u64::from(LUMINANCE_UNITS_PER_CD_M2)).ok()
}

/// Per-64-pixel-block joint/trace/strength bitmask accumulators kept in GPRs when emitted inline.
#[derive(Default)]
struct JointBlockAcc {
    ja_rise: u64,
    ja_fall: u64,
    jc_rise: u64,
    jc_fall: u64,
    tr_rise: u64,
    tr_fall: u64,
    st_turns: u64,
    st_joint: u64,
}

/// Hot SDR-only 64-pixel block emission helper (`all.origins == None`, `org_joint_trace == None`,
/// simple SDR `MoreThan` strength thresholds encoded with `u32::MAX` sentinel for `None`).
/// Always inlined so all bitmask accumulators stay in GPRs with zero bounds checks.
#[inline(always)]
#[expect(
    clippy::too_many_arguments,
    reason = "inlines SDR per-pixel joint/strong emission to keep all bitmask accumulators in GPRs"
)]
fn emit_all_sdr_64<const BELOW_CUTOFF: bool>(
    acc: &mut JointBlockAcc,
    k: usize,
    bit: u64,
    is_rise: bool,
    old: u32,
    v: u32,
    t_origin: u32,
    th_turns: u32,
    th_joint: u32,
    skip_org_jall: bool,
    older64: Option<&[u32; 64]>,
    ja_org64: &mut Option<&mut [u32; 64]>,
) {
    const CHANGE: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const CUTOFF: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2;
    let idx = k & 63;
    let t_delta = if is_rise {
        debug_assert!(v >= t_origin);
        v.wrapping_sub(t_origin)
    } else {
        debug_assert!(t_origin >= v);
        t_origin.wrapping_sub(v)
    };
    if t_delta > th_turns {
        acc.st_turns |= bit;
    }
    debug_assert_eq!(is_rise, old < v);
    let origin = if let Some(ob) = older64 {
        let q = ob[idx];
        if is_rise { old.min(q) } else { old.max(q) }
    } else {
        old
    };
    let delta = if is_rise {
        v.wrapping_sub(origin)
    } else {
        origin.wrapping_sub(v)
    };
    if delta >= CHANGE {
        if is_rise {
            acc.ja_rise |= bit;
        } else {
            acc.ja_fall |= bit;
        }
        let j_strong = delta > th_joint;
        if j_strong {
            acc.st_joint |= bit;
        }
        if let Some(jo) = ja_org64.as_deref_mut()
            && (!j_strong || !skip_org_jall)
        {
            jo[idx] = origin;
        }
        if !BELOW_CUTOFF {
            let dark = if is_rise { origin } else { v };
            if dark < CUTOFF {
                if is_rise {
                    acc.jc_rise |= bit;
                    acc.tr_rise |= bit;
                } else {
                    acc.jc_fall |= bit;
                    acc.tr_fall |= bit;
                }
            } else if delta >= dark.div_ceil(8) {
                if is_rise {
                    acc.tr_rise |= bit;
                } else {
                    acc.tr_fall |= bit;
                }
            }
        }
    }
}

/// Tail-block (`< 64` px) SDR-only emission helper.
#[inline(always)]
#[expect(
    clippy::too_many_arguments,
    reason = "inlines tail-block SDR emission so bitmask accumulators never escape to the stack"
)]
fn emit_all_sdr_slice<const BELOW_CUTOFF: bool>(
    acc: &mut JointBlockAcc,
    k: usize,
    bit: u64,
    is_rise: bool,
    old: u32,
    v: u32,
    t_origin: u32,
    th_turns: u32,
    th_joint: u32,
    skip_org_jall: bool,
    older_blk: Option<&[u32]>,
    ja_org_blk: &mut Option<&mut [u32]>,
) {
    const CHANGE: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const CUTOFF: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2;
    if v.abs_diff(t_origin) > th_turns {
        acc.st_turns |= bit;
    }
    debug_assert_eq!(is_rise, old < v);
    let origin = if let Some(ob) = older_blk {
        let q = ob[k];
        if is_rise { old.min(q) } else { old.max(q) }
    } else {
        old
    };
    let delta = v.abs_diff(origin);
    if delta >= CHANGE {
        if is_rise {
            acc.ja_rise |= bit;
        } else {
            acc.ja_fall |= bit;
        }
        let j_strong = delta > th_joint;
        if j_strong {
            acc.st_joint |= bit;
        }
        if let Some(jo) = ja_org_blk.as_deref_mut()
            && (!j_strong || !skip_org_jall)
        {
            jo[k] = origin;
        }
        if !BELOW_CUTOFF {
            let dark = v.min(origin);
            if dark < CUTOFF {
                if is_rise {
                    acc.jc_rise |= bit;
                    acc.tr_rise |= bit;
                } else {
                    acc.jc_fall |= bit;
                    acc.tr_fall |= bit;
                }
            } else if delta >= dark.div_ceil(8) {
                if is_rise {
                    acc.tr_rise |= bit;
                } else {
                    acc.tr_fall |= bit;
                }
            }
        }
    }
}

/// General (HDR / full-origin-tracking) emission helper for `SDR_FAST == false`.
#[inline(always)]
#[expect(
    clippy::too_many_arguments,
    clippy::fn_params_excessive_bools,
    clippy::similar_names,
    reason = "inlines general per-pixel emission in cold HDR/origin-tracking specialization"
)]
fn emit_all_general<const BELOW_CUTOFF: bool>(
    acc: &mut JointBlockAcc,
    k: usize,
    bit: u64,
    is_rise: bool,
    old: u32,
    v: u32,
    t_origin: u32,
    sdr_turns: Option<u32>,
    turns_strength: Option<crate::rule_set::StrengthLimit>,
    sdr_joint: Option<u32>,
    joint_strength: Option<crate::rule_set::StrengthLimit>,
    same_strength: bool,
    skip_org_tall: bool,
    skip_org_jall: bool,
    older_blk: Option<&[u32]>,
    all_org_blk: &mut Option<&mut [u32]>,
    ja_org_blk: &mut Option<&mut [u32]>,
    tr_org_blk: &mut Option<&mut [u32]>,
) {
    const CHANGE: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const CUTOFF: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2;
    let mut t_is_strong = false;
    if let Some(th) = sdr_turns {
        if v.abs_diff(t_origin) > th {
            t_is_strong = true;
            acc.st_turns |= bit;
        }
    } else if let Some(strength) = turns_strength {
        let exc = if is_rise {
            strength.is_exceeded(t_origin, v)
        } else {
            strength.is_exceeded(v, t_origin)
        };
        if exc {
            t_is_strong = true;
            acc.st_turns |= bit;
        }
    }
    if (!t_is_strong || !skip_org_tall)
        && let Some(ao) = all_org_blk.as_deref_mut()
    {
        ao[k] = t_origin;
    }
    debug_assert_eq!(is_rise, old < v);
    let origin = if let Some(ob) = older_blk {
        let q = ob[k];
        if is_rise { old.min(q) } else { old.max(q) }
    } else {
        old
    };
    let delta = v.abs_diff(origin);
    if delta >= CHANGE {
        if is_rise {
            acc.ja_rise |= bit;
        } else {
            acc.ja_fall |= bit;
        }
        let mut j_strong = false;
        if let Some(strength) = joint_strength {
            j_strong = if same_strength && origin == t_origin {
                t_is_strong
            } else if let Some(th) = sdr_joint {
                delta > th
            } else if is_rise {
                strength.is_exceeded(origin, v)
            } else {
                strength.is_exceeded(v, origin)
            };
            if j_strong {
                acc.st_joint |= bit;
            }
        }
        if (!j_strong || !skip_org_jall)
            && let Some(jo) = ja_org_blk.as_deref_mut()
        {
            jo[k] = origin;
        }
        if BELOW_CUTOFF {
            if let Some(to_s) = tr_org_blk.as_deref_mut() {
                to_s[k] = origin;
            }
        } else {
            let dark = v.min(origin);
            let pass_trace = if dark < CUTOFF {
                if is_rise {
                    acc.jc_rise |= bit;
                } else {
                    acc.jc_fall |= bit;
                }
                true
            } else {
                delta >= dark.div_ceil(8)
            };
            if pass_trace {
                if is_rise {
                    acc.tr_rise |= bit;
                } else {
                    acc.tr_fall |= bit;
                }
                if let Some(to_s) = tr_org_blk.as_deref_mut() {
                    to_s[k] = origin;
                }
            }
        }
    }
}

/// Block-structured fused BT.1886 turning-point + 2-frame joint lookback + Trace + scene/tier
/// strong-bit detector. Accumulates all 12 `u64` masks in registers per 64-pixel block and writes
/// each once at block exit, eliminating closure call overhead, 8 per-tile `.fill(0)` memsets,
/// redundant `StrengthLimit` checks when `origin == t_origin`, and `joint_older` loads when
/// `joint_older` is `None`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "dispatches BELOW_CUTOFF and SDR_FAST specializations of fused BT.1886 detector"
)]
pub(crate) fn detect_turns_and_joint_bits(
    bands: [TurningBandBits<'_>; 2],
    split: &mut [u64],
    first: bool,
    before: &[u32],
    now: &[u32],
    now_q: Option<&[i16]>,
    joint_older: Option<&[u32]>,
    changed_mask: &[u64],
    out_lgrad: Option<&mut [u64]>,
    out_jall_rise: &mut [u64],
    out_jall_fall: &mut [u64],
    org_joint_all: Option<&mut [u32]>,
    out_jcut_rise: &mut [u64],
    out_jcut_fall: &mut [u64],
    out_trace_rise: &mut [u64],
    out_trace_fall: &mut [u64],
    org_joint_trace: Option<&mut [u32]>,
    turns_strength: Option<crate::rule_set::StrengthLimit>,
    strong_turns_out: Option<&mut [u64]>,
    joint_strength: Option<crate::rule_set::StrengthLimit>,
    strong_joint_out: Option<&mut [u64]>,
    skip_strong_org: [bool; 2],
    now_below_cutoff: bool,
) -> TurnsAndJointOut {
    let sdr_turns = sdr_more_than_threshold(turns_strength);
    let sdr_joint = sdr_more_than_threshold(joint_strength);
    let sdr_fast = turns_strength.is_some() == sdr_turns.is_some()
        && joint_strength.is_some() == sdr_joint.is_some()
        && bands[0].origins.is_none()
        && bands[1].origins.is_none()
        && org_joint_trace.is_none();
    match (now_below_cutoff, sdr_fast) {
        (true, true) => detect_turns_and_joint_bits_inner::<true, true>(
            bands,
            split,
            first,
            before,
            now,
            now_q,
            joint_older,
            changed_mask,
            out_lgrad,
            out_jall_rise,
            out_jall_fall,
            org_joint_all,
            out_jcut_rise,
            out_jcut_fall,
            out_trace_rise,
            out_trace_fall,
            org_joint_trace,
            turns_strength,
            strong_turns_out,
            joint_strength,
            strong_joint_out,
            skip_strong_org,
        ),
        (false, true) => detect_turns_and_joint_bits_inner::<false, true>(
            bands,
            split,
            first,
            before,
            now,
            now_q,
            joint_older,
            changed_mask,
            out_lgrad,
            out_jall_rise,
            out_jall_fall,
            org_joint_all,
            out_jcut_rise,
            out_jcut_fall,
            out_trace_rise,
            out_trace_fall,
            org_joint_trace,
            turns_strength,
            strong_turns_out,
            joint_strength,
            strong_joint_out,
            skip_strong_org,
        ),
        (true, false) => detect_turns_and_joint_bits_inner::<true, false>(
            bands,
            split,
            first,
            before,
            now,
            now_q,
            joint_older,
            changed_mask,
            out_lgrad,
            out_jall_rise,
            out_jall_fall,
            org_joint_all,
            out_jcut_rise,
            out_jcut_fall,
            out_trace_rise,
            out_trace_fall,
            org_joint_trace,
            turns_strength,
            strong_turns_out,
            joint_strength,
            strong_joint_out,
            skip_strong_org,
        ),
        (false, false) => detect_turns_and_joint_bits_inner::<false, false>(
            bands,
            split,
            first,
            before,
            now,
            now_q,
            joint_older,
            changed_mask,
            out_lgrad,
            out_jall_rise,
            out_jall_fall,
            org_joint_all,
            out_jcut_rise,
            out_jcut_fall,
            out_trace_rise,
            out_trace_fall,
            org_joint_trace,
            turns_strength,
            strong_turns_out,
            joint_strength,
            strong_joint_out,
            skip_strong_org,
        ),
    }
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "block-structured fused detector keeps all bitset accumulators and counters in registers"
)]
fn detect_turns_and_joint_bits_inner<const BELOW_CUTOFF: bool, const SDR_FAST: bool>(
    mut bands: [TurningBandBits<'_>; 2],
    split: &mut [u64],
    first: bool,
    before: &[u32],
    now: &[u32],
    now_q: Option<&[i16]>,
    joint_older: Option<&[u32]>,
    changed_mask: &[u64],
    mut out_lgrad: Option<&mut [u64]>,
    out_jall_rise: &mut [u64],
    out_jall_fall: &mut [u64],
    mut org_joint_all: Option<&mut [u32]>,
    out_jcut_rise: &mut [u64],
    out_jcut_fall: &mut [u64],
    out_trace_rise: &mut [u64],
    out_trace_fall: &mut [u64],
    mut org_joint_trace: Option<&mut [u32]>,
    turns_strength: Option<crate::rule_set::StrengthLimit>,
    mut strong_turns_out: Option<&mut [u64]>,
    joint_strength: Option<crate::rule_set::StrengthLimit>,
    mut strong_joint_out: Option<&mut [u64]>,
    skip_strong_org: [bool; 2],
) -> TurnsAndJointOut {
    const CHANGE: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;
    const CUTOFF: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2;
    let [lim, all] = &mut bands;
    let mut out = TurnsAndJointOut::default();
    let mut tall_diff = 0_u64;
    let sdr_turns = sdr_more_than_threshold(turns_strength);
    let sdr_joint = sdr_more_than_threshold(joint_strength);
    let th_turns = sdr_turns.unwrap_or(u32::MAX);
    let th_joint = sdr_joint.unwrap_or(u32::MAX);
    let same_strength = turns_strength.is_some() && turns_strength == joint_strength;
    let [skip_org_tall, skip_org_jall] = skip_strong_org;
    let num_blocks = now.len().div_ceil(64);
    let a_has_q = lim.extrema.active_q.len() >= now.len() && lim.extrema.other_q.len() >= now.len();
    let b_has_q = all.extrema.active_q.len() >= now.len() && all.extrema.other_q.len() >= now.len();
    let now_q_slice = now_q.filter(|nq| nq.len() >= now.len());
    let lim_rise = &mut lim.rise[..num_blocks];
    let lim_fall = &mut lim.fall[..num_blocks];
    let all_rise = &mut all.rise[..num_blocks];
    let all_fall = &mut all.fall[..num_blocks];
    let out_jall_rise = &mut out_jall_rise[..num_blocks];
    let out_jall_fall = &mut out_jall_fall[..num_blocks];
    let out_jcut_rise = &mut out_jcut_rise[..num_blocks];
    let out_jcut_fall = &mut out_jcut_fall[..num_blocks];
    let out_trace_rise = &mut out_trace_rise[..num_blocks];
    let out_trace_fall = &mut out_trace_fall[..num_blocks];
    let changed_mask = &changed_mask[..num_blocks];
    if first {
        for (block, different) in split[..num_blocks].iter_mut().enumerate() {
            let start = block * 64;
            let end = (start + 64).min(now.len());
            *different = different_extrema_soa(
                &lim.extrema.active[start..end],
                &lim.extrema.other[start..end],
                &all.extrema.active[start..end],
                &all.extrema.other[start..end],
            );
        }
    }

    for (block, ((prev, cur), different)) in before
        .chunks(64)
        .zip(now.chunks(64))
        .zip(&mut split[..num_blocks])
        .enumerate()
    {
        let ch = changed_mask[block];
        if ch == 0 {
            lim_rise[block] = 0;
            lim_fall[block] = 0;
            all_rise[block] = 0;
            all_fall[block] = 0;
            if let Some(lg) = out_lgrad.as_deref_mut() {
                lg[block] = 0;
            }
            continue;
        }
        let start = block * 64;
        let end = start + cur.len();
        let a_act = &mut lim.extrema.active[start..end];
        let a_oth = &mut lim.extrema.other[start..end];
        let b_act = &mut all.extrema.active[start..end];
        let b_oth = &mut all.extrema.other[start..end];
        let mut l_rise = 0_u64;
        let mut l_fall = 0_u64;
        let mut l_grad = 0_u64;
        let mut a_rise = 0_u64;
        let mut a_fall = 0_u64;
        let mut acc = JointBlockAcc::default();

        let a_dir = lim.extrema.all_directed.get(block).copied().unwrap_or(0);
        let diff_mask = *different;
        let sep = diff_mask & ch;
        if cur.len() == 64 {
            let older64: Option<&[u32; 64]> =
                joint_older.map(|jo| jo[start..end].try_into().expect("64-pixel block"));
            let mut ja_org64: Option<&mut [u32; 64]> = org_joint_all
                .as_deref_mut()
                .map(|o| (&mut o[start..end]).try_into().expect("64-pixel block"));
            let mut all_org_blk = if SDR_FAST {
                None
            } else {
                all.origins.as_deref_mut().map(|o| &mut o[start..end])
            };
            let mut tr_org_blk = if SDR_FAST {
                None
            } else {
                org_joint_trace.as_deref_mut().map(|o| &mut o[start..end])
            };
            let a_act64: &mut [i32; 64] = a_act.try_into().expect("64-pixel block");
            let a_oth64: &mut [i32; 64] = a_oth.try_into().expect("64-pixel block");
            let b_act64: &mut [i32; 64] = b_act.try_into().expect("64-pixel block");
            let b_oth64: &mut [i32; 64] = b_oth.try_into().expect("64-pixel block");
            let prev64: &[u32; 64] = prev.try_into().expect("64-pixel block");
            let cur64: &[u32; 64] = cur.try_into().expect("64-pixel block");
            let a_use_q = a_has_q && now_q_slice.is_some();
            let b_use_q = b_has_q && now_q_slice.is_some();
            let mut a_act_q64: Option<&mut [i16; 64]> = a_use_q.then(|| {
                (&mut lim.extrema.active_q[start..end])
                    .try_into()
                    .expect("64-pixel block")
            });
            let mut a_oth_q64: Option<&mut [i16; 64]> = a_use_q.then(|| {
                (&mut lim.extrema.other_q[start..end])
                    .try_into()
                    .expect("64-pixel block")
            });
            let mut b_act_q64: Option<&mut [i16; 64]> = b_use_q.then(|| {
                (&mut all.extrema.active_q[start..end])
                    .try_into()
                    .expect("64-pixel block")
            });
            let mut b_oth_q64: Option<&mut [i16; 64]> = b_use_q.then(|| {
                (&mut all.extrema.other_q[start..end])
                    .try_into()
                    .expect("64-pixel block")
            });
            let now_q64: Option<&[i16; 64]> =
                now_q_slice.map(|nq| (&nq[start..end]).try_into().expect("64-pixel block"));
            let (a_rise_cont, a_fall_cont, a_rev) = if let (Some(aq), Some(aoq), Some(nq)) =
                (a_act_q64.as_deref(), a_oth_q64.as_deref(), now_q64)
            {
                turn_mask_q_block::<false>(a_dir, aq, aoq, nq, ch)
            } else if a_dir == ALL_QUARTERS_DIRECTED {
                (0, 0, turn_mask_directed_soa::<false>(a_act64, cur64, ch))
            } else {
                (
                    0,
                    0,
                    turn_mask_ext_soa::<false>(a_act64, a_oth64, cur64, ch),
                )
            };
            let shared_rise_cont = a_rise_cont & !diff_mask;
            let shared_fall_cont = a_fall_cont & !diff_mask;
            let mut shared_rev = a_rev & !diff_mask;
            let act_a = (a_rise_cont | a_fall_cont | a_rev) & diff_mask;
            let act_b = if sep != 0 {
                let b_dir = all.extrema.all_directed.get(block).copied().unwrap_or(0);
                if let (Some(bq), Some(boq), Some(nq)) =
                    (b_act_q64.as_deref(), b_oth_q64.as_deref(), now_q64)
                {
                    let (b_rise_cont, b_fall_cont, b_rev) =
                        turn_mask_q_block::<false>(b_dir, bq, boq, nq, sep);
                    b_rise_cont | b_fall_cont | b_rev
                } else if b_dir == ALL_QUARTERS_DIRECTED {
                    turn_mask_directed_soa::<false>(b_act64, cur64, sep)
                } else {
                    turn_mask_ext_soa::<false>(b_act64, b_oth64, cur64, sep)
                }
            } else {
                0
            };
            // Strict shared rising continuations (`DIR_RISING`, `v > hi >= old`, `lo < CUTOFF`):
            // branch-free, zero `a_oth64` writes (clean-other), zero divergence.
            if shared_rise_cont != 0 {
                a_rise |= shared_rise_cont;
                if !BELOW_CUTOFF || diff_mask != 0 {
                    l_rise |= shared_rise_cont;
                }
                out.found_tall.0 = true;
                out.found_tcut.0 = true;
                let mut m = shared_rise_cont;
                let ct1 = shared_rise_cont & shared_rise_cont.wrapping_sub(1);
                let ct2 = ct1 & ct1.wrapping_sub(1);
                let ct3 = ct2 & ct2.wrapping_sub(1);
                if SDR_FAST && (ct3 & ct3.wrapping_sub(1)) != 0 {
                    let th_turns_i = th_turns.min(i32::MAX.cast_unsigned()).cast_signed();
                    let th_joint_i = th_joint.min(i32::MAX.cast_unsigned()).cast_signed();
                    let old_src = older64.unwrap_or(prev64);
                    let (act_q, _) = a_act64.as_chunks_mut::<16>();
                    let (oth_q, _) = a_oth64.as_chunks::<16>();
                    let (prev_q, _) = prev64.as_chunks::<16>();
                    let (cur_q, _) = cur64.as_chunks::<16>();
                    let (old_q, _) = old_src.as_chunks::<16>();
                    let mut aq_chunks = a_act_q64.as_deref_mut().map(|a| a.as_chunks_mut::<16>().0);
                    macro_rules! quarter_rise {
                        ($q:expr) => {{
                            let shift = $q * 16;
                            let qm = ((shared_rise_cont >> shift) & 0xFFFF) as u16;
                            if has_at_least_5_bits_u16(qm) {
                                let (gm, stm, jam, sjm) = apply_rise_cont_sdr_16(
                                    &mut act_q[$q],
                                    &oth_q[$q],
                                    aq_chunks.as_deref_mut().map(|a| &mut a[$q]),
                                    &prev_q[$q],
                                    &cur_q[$q],
                                    &old_q[$q],
                                    th_turns_i,
                                    th_joint_i,
                                    qm,
                                );
                                if gm != 0 {
                                    l_grad |= u64::from(gm) << shift;
                                    out.found_tall.1 = true;
                                    out.found_tcut.1 = true;
                                }
                                acc.st_turns |= u64::from(stm) << shift;
                                if jam != 0 {
                                    acc.ja_rise |= u64::from(jam) << shift;
                                    acc.st_joint |= u64::from(sjm) << shift;
                                    if let Some(jo) = ja_org64.as_deref_mut() {
                                        let mut wm = if skip_org_jall { jam & !sjm } else { jam };
                                        while wm != 0 {
                                            let i = wm.trailing_zeros() as usize;
                                            wm &= wm - 1;
                                            let k = shift + i;
                                            jo[k] = prev64[k].min(old_src[k]);
                                        }
                                    }
                                    if !BELOW_CUTOFF {
                                        let mut wm = jam;
                                        while wm != 0 {
                                            let i = wm.trailing_zeros() as usize;
                                            wm &= wm - 1;
                                            let k = shift + i;
                                            let origin = prev64[k].min(old_src[k]);
                                            let bit = 1_u64 << k;
                                            if origin < CUTOFF {
                                                acc.jc_rise |= bit;
                                                acc.tr_rise |= bit;
                                            } else if cur64[k].wrapping_sub(origin)
                                                >= origin.div_ceil(8)
                                            {
                                                acc.tr_rise |= bit;
                                            }
                                        }
                                    }
                                }
                                m &= !(0xFFFF_u64 << shift);
                            }
                        }};
                    }
                    quarter_rise!(0);
                    quarter_rise!(1);
                    quarter_rise!(2);
                    quarter_rise!(3);
                }
                while m != 0 {
                    let k = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let bit = 1_u64 << k;
                    let old = prev64[k];
                    let v = cur64[k];
                    debug_assert!(a_act64[k] < 0 && v > old);
                    let origin = origin_soa(a_oth64[k]);
                    debug_assert!(origin < CUTOFF);
                    a_act64[k] = v.cast_signed() | i32::MIN;
                    if let Some(aq) = a_act_q64.as_deref_mut() {
                        aq[k] = pack_val_q(v) | i16::MIN;
                    }
                    let is_grad = origin != old;
                    out.found_tall.1 |= is_grad;
                    out.found_tcut.1 |= is_grad;
                    if is_grad {
                        l_grad |= bit;
                    }
                    if !SDR_FAST && let Some(org) = lim.origins.as_deref_mut() {
                        org[start + k] = origin;
                    }
                    if SDR_FAST {
                        emit_all_sdr_64::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            true,
                            old,
                            v,
                            origin,
                            th_turns,
                            th_joint,
                            skip_org_jall,
                            older64,
                            &mut ja_org64,
                        );
                    } else {
                        let mut ja_slice = ja_org64.as_deref_mut().map(|o| &mut o[..]);
                        emit_all_general::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            true,
                            old,
                            v,
                            origin,
                            sdr_turns,
                            turns_strength,
                            sdr_joint,
                            joint_strength,
                            same_strength,
                            skip_org_tall,
                            skip_org_jall,
                            older64.map(|o| &o[..]),
                            &mut all_org_blk,
                            &mut ja_slice,
                            &mut tr_org_blk,
                        );
                    }
                }
            }
            // Strict shared falling continuations (`DIR_FALLING`, `v < lo <= old`, `v < CUTOFF`):
            // branch-free, zero `a_oth64` writes (clean-other), zero divergence.
            if shared_fall_cont != 0 {
                a_fall |= shared_fall_cont;
                if !BELOW_CUTOFF || diff_mask != 0 {
                    l_fall |= shared_fall_cont;
                }
                out.found_tall.0 = true;
                out.found_tcut.0 = true;
                let mut m = shared_fall_cont;
                let ct1 = shared_fall_cont & shared_fall_cont.wrapping_sub(1);
                let ct2 = ct1 & ct1.wrapping_sub(1);
                let ct3 = ct2 & ct2.wrapping_sub(1);
                if SDR_FAST && (ct3 & ct3.wrapping_sub(1)) != 0 {
                    let th_turns_i = th_turns.min(i32::MAX.cast_unsigned()).cast_signed();
                    let th_joint_i = th_joint.min(i32::MAX.cast_unsigned()).cast_signed();
                    let old_src = older64.unwrap_or(prev64);
                    let (act_q, _) = a_act64.as_chunks_mut::<16>();
                    let (oth_q, _) = a_oth64.as_chunks::<16>();
                    let (prev_q, _) = prev64.as_chunks::<16>();
                    let (cur_q, _) = cur64.as_chunks::<16>();
                    let (old_q, _) = old_src.as_chunks::<16>();
                    let mut aq_chunks = a_act_q64.as_deref_mut().map(|a| a.as_chunks_mut::<16>().0);
                    macro_rules! quarter_fall {
                        ($q:expr) => {{
                            let shift = $q * 16;
                            let qm = ((shared_fall_cont >> shift) & 0xFFFF) as u16;
                            if has_at_least_5_bits_u16(qm) {
                                let (gm, stm, jam, sjm) = apply_fall_cont_sdr_16(
                                    &mut act_q[$q],
                                    &oth_q[$q],
                                    aq_chunks.as_deref_mut().map(|a| &mut a[$q]),
                                    &prev_q[$q],
                                    &cur_q[$q],
                                    &old_q[$q],
                                    th_turns_i,
                                    th_joint_i,
                                    qm,
                                );
                                if gm != 0 {
                                    l_grad |= u64::from(gm) << shift;
                                    out.found_tall.1 = true;
                                    out.found_tcut.1 = true;
                                }
                                acc.st_turns |= u64::from(stm) << shift;
                                if jam != 0 {
                                    acc.ja_fall |= u64::from(jam) << shift;
                                    acc.st_joint |= u64::from(sjm) << shift;
                                    if let Some(jo) = ja_org64.as_deref_mut() {
                                        let mut wm = if skip_org_jall { jam & !sjm } else { jam };
                                        while wm != 0 {
                                            let i = wm.trailing_zeros() as usize;
                                            wm &= wm - 1;
                                            let k = shift + i;
                                            jo[k] = prev64[k].max(old_src[k]);
                                        }
                                    }
                                    if !BELOW_CUTOFF {
                                        let mut wm = jam;
                                        while wm != 0 {
                                            let i = wm.trailing_zeros() as usize;
                                            wm &= wm - 1;
                                            let k = shift + i;
                                            let dark = cur64[k];
                                            let bit = 1_u64 << k;
                                            if dark < CUTOFF {
                                                acc.jc_fall |= bit;
                                                acc.tr_fall |= bit;
                                            } else {
                                                let origin = prev64[k].max(old_src[k]);
                                                if origin.wrapping_sub(dark) >= dark.div_ceil(8) {
                                                    acc.tr_fall |= bit;
                                                }
                                            }
                                        }
                                    }
                                }
                                m &= !(0xFFFF_u64 << shift);
                            }
                        }};
                    }
                    quarter_fall!(0);
                    quarter_fall!(1);
                    quarter_fall!(2);
                    quarter_fall!(3);
                }
                while m != 0 {
                    let k = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let bit = 1_u64 << k;
                    let old = prev64[k];
                    let v = cur64[k];
                    debug_assert!(a_act64[k] >= 0 && a_oth64[k] < 0 && v < old && v < CUTOFF);
                    let origin = origin_soa(a_oth64[k]);
                    a_act64[k] = v.cast_signed();
                    if let Some(aq) = a_act_q64.as_deref_mut() {
                        aq[k] = pack_val_q(v);
                    }
                    let is_grad = origin != old;
                    out.found_tall.1 |= is_grad;
                    out.found_tcut.1 |= is_grad;
                    if is_grad {
                        l_grad |= bit;
                    }
                    if !SDR_FAST && let Some(org) = lim.origins.as_deref_mut() {
                        org[start + k] = origin;
                    }
                    if SDR_FAST {
                        emit_all_sdr_64::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            false,
                            old,
                            v,
                            origin,
                            th_turns,
                            th_joint,
                            skip_org_jall,
                            older64,
                            &mut ja_org64,
                        );
                    } else {
                        let mut ja_slice = ja_org64.as_deref_mut().map(|o| &mut o[..]);
                        emit_all_general::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            false,
                            old,
                            v,
                            origin,
                            sdr_turns,
                            turns_strength,
                            sdr_joint,
                            joint_strength,
                            same_strength,
                            skip_org_tall,
                            skip_org_jall,
                            older64.map(|o| &o[..]),
                            &mut all_org_blk,
                            &mut ja_slice,
                            &mut tr_org_blk,
                        );
                    }
                }
            }
            if SDR_FAST && diff_mask == 0 && a_dir == ALL_QUARTERS_DIRECTED {
                let rt1 = shared_rev & shared_rev.wrapping_sub(1);
                let rt2 = rt1 & rt1.wrapping_sub(1);
                if (rt2 & rt2.wrapping_sub(1)) != 0 {
                    let (eq_rise, eq_fall, eq_grad, eq_st, rem_rev) =
                        filter_dense_directed_turns_64(
                            a_act64, a_oth64, prev64, cur64, older64, th_turns, shared_rev,
                        );
                    shared_rev = rem_rev;
                    if (eq_rise | eq_fall) != 0 {
                        a_rise |= eq_rise;
                        a_fall |= eq_fall;
                        if !BELOW_CUTOFF {
                            l_rise |= eq_rise;
                            l_fall |= eq_fall;
                        }
                        out.found_tall.0 = true;
                        out.found_tcut.0 = true;
                        if eq_grad != 0 {
                            l_grad |= eq_grad;
                            out.found_tall.1 = true;
                            out.found_tcut.1 = true;
                        }
                        acc.st_turns |= eq_st;
                    }
                }
            }
            while shared_rev != 0 {
                let k = shared_rev.trailing_zeros() as usize;
                shared_rev &= shared_rev - 1;
                let old = prev64[k];
                let v = cur64[k];
                if v == old {
                    continue;
                }
                let q_dir = ((a_dir >> (k >> 4)) & 1) != 0;
                let prev_a = a_act64[k];
                let mut na = prev_a;
                let (prev_o, no, turn_dir) = if q_dir {
                    let mut no_tmp = 0_i32;
                    let Some(dir) = masked_turn_directed_soa::<false>(&mut na, &mut no_tmp, v)
                    else {
                        // Directed hovering no-op (`diff == 0`): defer and skip `a_oth64[k]` load.
                        continue;
                    };
                    if (na ^ prev_a) < 0 {
                        // Directed reversal: `no_tmp` is `prev_a`, guaranteed != old `a_oth64[k]`.
                        (!no_tmp, no_tmp, Some(dir))
                    } else {
                        let po = a_oth64[k];
                        (po, po, Some(dir))
                    }
                } else {
                    let po = a_oth64[k];
                    let mut no_tmp = po;
                    let td = masked_turn_soa::<false>(&mut na, &mut no_tmp, old, v);
                    (po, no_tmp, td)
                };
                if let Some(dir) = turn_dir {
                    let origin = origin_soa(no);
                    let bit = 1_u64 << k;
                    let is_rise = dir == Direction::Rising;
                    if is_rise {
                        a_rise |= bit;
                    } else {
                        a_fall |= bit;
                    }
                    let is_grad = origin != old;
                    out.found_tall.0 = true;
                    out.found_tall.1 |= is_grad;
                    if SDR_FAST {
                        emit_all_sdr_64::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            is_rise,
                            old,
                            v,
                            origin,
                            th_turns,
                            th_joint,
                            skip_org_jall,
                            older64,
                            &mut ja_org64,
                        );
                    } else {
                        let mut ja_slice = ja_org64.as_deref_mut().map(|o| &mut o[..]);
                        emit_all_general::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            is_rise,
                            old,
                            v,
                            origin,
                            sdr_turns,
                            turns_strength,
                            sdr_joint,
                            joint_strength,
                            same_strength,
                            skip_org_tall,
                            skip_org_jall,
                            older64.map(|o| &o[..]),
                            &mut all_org_blk,
                            &mut ja_slice,
                            &mut tr_org_blk,
                        );
                    }
                    if !BELOW_CUTOFF && v.min(origin) >= CUTOFF {
                        let ldir_opt = advance_extrema_absolute_soa(
                            &mut a_act64[k],
                            &mut a_oth64[k],
                            old,
                            v,
                            CHANGE,
                            CUTOFF - 1,
                        );
                        let lim_act = a_act64[k];
                        let lim_oth = a_oth64[k];
                        if let Some(aq) = a_act_q64.as_deref_mut() {
                            if q_dir {
                                if lim_act != prev_a {
                                    aq[k] = pack_active_q(lim_act);
                                }
                            } else if (lim_act != prev_a || lim_oth != prev_o)
                                && let Some(aoq) = a_oth_q64.as_deref_mut()
                            {
                                let (pa, po) = pack_extrema_q(lim_act, lim_oth);
                                aq[k] = pa;
                                aoq[k] = po;
                            }
                        }
                        if let Some(ldir) = ldir_opt {
                            let l_org = origin_soa(lim_oth);
                            if ldir == Direction::Rising {
                                l_rise |= bit;
                            } else {
                                l_fall |= bit;
                            }
                            if !SDR_FAST && let Some(org) = lim.origins.as_deref_mut() {
                                org[start + k] = l_org;
                            }
                            let lg = l_org != old;
                            out.found_tcut.0 = true;
                            out.found_tcut.1 |= lg;
                            if lg {
                                l_grad |= bit;
                            }
                        }
                        if na != lim_act || no != lim_oth {
                            *different |= bit;
                            b_act64[k] = na;
                            b_oth64[k] = no;
                            if let (Some(bq), Some(boq)) =
                                (b_act_q64.as_deref_mut(), b_oth_q64.as_deref_mut())
                            {
                                let (pa, po) = pack_extrema_q(na, no);
                                bq[k] = pa;
                                boq[k] = po;
                            }
                        }
                        continue;
                    }
                    if !BELOW_CUTOFF || diff_mask != 0 {
                        if is_rise {
                            l_rise |= bit;
                        } else {
                            l_fall |= bit;
                        }
                    }
                    if !SDR_FAST && let Some(org) = lim.origins.as_deref_mut() {
                        org[start + k] = origin;
                    }
                    out.found_tcut.0 = true;
                    out.found_tcut.1 |= is_grad;
                    if is_grad {
                        l_grad |= bit;
                    }
                }
                if na != prev_a {
                    a_act64[k] = na;
                }
                if no != prev_o {
                    a_oth64[k] = no;
                }
                if let Some(aq) = a_act_q64.as_deref_mut() {
                    if q_dir {
                        if na != prev_a {
                            aq[k] = pack_active_q(na);
                        }
                    } else if (na != prev_a || no != prev_o)
                        && let Some(aoq) = a_oth_q64.as_deref_mut()
                    {
                        let (pa, po) = pack_extrema_q(na, no);
                        aq[k] = pa;
                        aoq[k] = po;
                    }
                }
            }
            if BELOW_CUTOFF && diff_mask == 0 {
                l_rise = a_rise;
                l_fall = a_fall;
            }
            let mut mask = act_a | act_b;
            while mask != 0 {
                let k = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let old = prev64[k];
                let v = cur64[k];
                if v == old {
                    continue;
                }
                let bit = 1_u64 << k;
                let all_prev_act = b_act64[k];
                let all_prev_oth = b_oth64[k];
                let mut na = all_prev_act;
                let mut no = all_prev_oth;
                if (act_b & bit) != 0
                    && let Some(direction) =
                        advance_extrema_absolute_soa(&mut na, &mut no, old, v, CHANGE, u32::MAX)
                {
                    let origin = origin_soa(no);
                    let is_rise = direction == Direction::Rising;
                    if is_rise {
                        a_rise |= bit;
                    } else {
                        a_fall |= bit;
                    }
                    out.found_tall.0 = true;
                    out.found_tall.1 |= origin != old;
                    if SDR_FAST {
                        emit_all_sdr_64::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            is_rise,
                            old,
                            v,
                            origin,
                            th_turns,
                            th_joint,
                            skip_org_jall,
                            older64,
                            &mut ja_org64,
                        );
                    } else {
                        let mut ja_slice = ja_org64.as_deref_mut().map(|o| &mut o[..]);
                        emit_all_general::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            is_rise,
                            old,
                            v,
                            origin,
                            sdr_turns,
                            turns_strength,
                            sdr_joint,
                            joint_strength,
                            same_strength,
                            skip_org_tall,
                            skip_org_jall,
                            older64.map(|o| &o[..]),
                            &mut all_org_blk,
                            &mut ja_slice,
                            &mut tr_org_blk,
                        );
                    }
                }
                if (act_a & bit) != 0 {
                    let lim_prev_act = a_act64[k];
                    let lim_prev_oth = a_oth64[k];
                    let dir_opt = advance_extrema_absolute_soa(
                        &mut a_act64[k],
                        &mut a_oth64[k],
                        old,
                        v,
                        CHANGE,
                        CUTOFF - 1,
                    );
                    let lim_new_act = a_act64[k];
                    let lim_new_oth = a_oth64[k];
                    if (lim_new_act != lim_prev_act || lim_new_oth != lim_prev_oth)
                        && let Some(aq) = a_act_q64.as_deref_mut()
                    {
                        if ((a_dir >> (k >> 4)) & 1) != 0 {
                            aq[k] = pack_active_q(lim_new_act);
                        } else if let Some(aoq) = a_oth_q64.as_deref_mut() {
                            let (pa, po) = pack_extrema_q(lim_new_act, lim_new_oth);
                            aq[k] = pa;
                            aoq[k] = po;
                        }
                    }
                    if let Some(dir) = dir_opt {
                        let origin = origin_soa(lim_new_oth);
                        if dir == Direction::Rising {
                            l_rise |= bit;
                        } else {
                            l_fall |= bit;
                        }
                        if !SDR_FAST && let Some(org) = lim.origins.as_deref_mut() {
                            org[start + k] = origin;
                        }
                        let lg = origin != old;
                        out.found_tcut.0 = true;
                        out.found_tcut.1 |= lg;
                        if lg {
                            l_grad |= bit;
                        }
                    }
                }
                if na == a_act64[k] && no == a_oth64[k] {
                    *different &= !bit;
                } else if na != all_prev_act || no != all_prev_oth {
                    if na != all_prev_act {
                        b_act64[k] = na;
                    }
                    if no != all_prev_oth {
                        b_oth64[k] = no;
                    }
                    if let (Some(bq), Some(boq)) =
                        (b_act_q64.as_deref_mut(), b_oth_q64.as_deref_mut())
                    {
                        let (pa, po) = pack_extrema_q(na, no);
                        bq[k] = pa;
                        boq[k] = po;
                    }
                }
            }
            if a_dir != ALL_QUARTERS_DIRECTED
                && (l_rise | l_fall) != 0
                && let Some(dir_slot) = lim.extrema.all_directed.get_mut(block)
            {
                let newly = promote_quarters_directed(a_act64, a_oth64, a_dir, l_rise | l_fall);
                if newly != 0 {
                    *dir_slot = a_dir | newly;
                    #[cfg(debug_assertions)]
                    if let Some(aq) = a_act_q64.as_deref() {
                        for q in 0..4 {
                            if ((newly >> q) & 1) != 0 {
                                for k in (q * 16)..(q * 16 + 16) {
                                    debug_assert_eq!(aq[k], pack_active_q(a_act64[k]));
                                }
                            }
                        }
                    }
                }
            }
            let new_diff = *different;
            if new_diff != 0
                && let Some(dir_slot) = all.extrema.all_directed.get_mut(block)
            {
                let cur_b_dir = *dir_slot;
                let mut rem = (!cur_b_dir) & ALL_QUARTERS_DIRECTED;
                while rem != 0 {
                    let q = rem.trailing_zeros() as usize;
                    rem &= rem - 1;
                    let q_diff = ((new_diff >> (q * 16)) & 0xFFFF) as u16;
                    if q_diff == 0 {
                        continue;
                    }
                    if is_quarter_mask_all_directed(b_act64, b_oth64, q, q_diff) {
                        *dir_slot |= 1_u8 << q;
                        if let (Some(bq), Some(boq)) =
                            (b_act_q64.as_deref_mut(), b_oth_q64.as_deref_mut())
                        {
                            let base = q * 16;
                            let mut m = q_diff;
                            while m != 0 {
                                let off = m.trailing_zeros() as usize;
                                m &= m - 1;
                                let k = base + off;
                                let (pa, po) = pack_extrema_q(b_act64[k], b_oth64[k]);
                                bq[k] = pa;
                                boq[k] = po;
                            }
                        }
                    }
                }
            }
        } else {
            let older_blk = joint_older.map(|jo| &jo[start..end]);
            let mut all_org_blk = if SDR_FAST {
                None
            } else {
                all.origins.as_deref_mut().map(|o| &mut o[start..end])
            };
            let mut ja_org_blk = org_joint_all.as_deref_mut().map(|o| &mut o[start..end]);
            let mut tr_org_blk = if SDR_FAST {
                None
            } else {
                org_joint_trace.as_deref_mut().map(|o| &mut o[start..end])
            };
            let all_a = turn_mask_ext_soa::<false>(a_act, a_oth, cur, ch);
            let mut shared = all_a & !diff_mask;
            let act_a = all_a & diff_mask;
            let act_b = if sep != 0 {
                turn_mask_ext_soa::<false>(b_act, b_oth, cur, sep)
            } else {
                0
            };
            while shared != 0 {
                let k = shared.trailing_zeros() as usize;
                shared &= shared - 1;
                let old = prev[k];
                let v = cur[k];
                if v == old {
                    continue;
                }
                let mut na = a_act[k];
                let mut no = a_oth[k];
                if let Some(dir) = masked_turn_soa::<false>(&mut na, &mut no, old, v) {
                    let origin = origin_soa(no);
                    let bit = 1_u64 << k;
                    let is_rise = dir == Direction::Rising;
                    if is_rise {
                        a_rise |= bit;
                    } else {
                        a_fall |= bit;
                    }
                    let is_grad = origin != old;
                    out.found_tall.0 = true;
                    out.found_tall.1 |= is_grad;
                    if SDR_FAST {
                        emit_all_sdr_slice::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            is_rise,
                            old,
                            v,
                            origin,
                            th_turns,
                            th_joint,
                            skip_org_jall,
                            older_blk,
                            &mut ja_org_blk,
                        );
                    } else {
                        emit_all_general::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            is_rise,
                            old,
                            v,
                            origin,
                            sdr_turns,
                            turns_strength,
                            sdr_joint,
                            joint_strength,
                            same_strength,
                            skip_org_tall,
                            skip_org_jall,
                            older_blk,
                            &mut all_org_blk,
                            &mut ja_org_blk,
                            &mut tr_org_blk,
                        );
                    }
                    if !BELOW_CUTOFF && v.min(origin) >= CUTOFF {
                        if let Some(ldir) = advance_extrema_absolute_soa(
                            &mut a_act[k],
                            &mut a_oth[k],
                            old,
                            v,
                            CHANGE,
                            CUTOFF - 1,
                        ) {
                            let l_org = origin_soa(a_oth[k]);
                            if ldir == Direction::Rising {
                                l_rise |= bit;
                            } else {
                                l_fall |= bit;
                            }
                            if !SDR_FAST && let Some(org) = lim.origins.as_deref_mut() {
                                org[start + k] = l_org;
                            }
                            let lg = l_org != old;
                            out.found_tcut.0 = true;
                            out.found_tcut.1 |= lg;
                            if lg {
                                l_grad |= bit;
                            }
                        }
                        if na != a_act[k] || no != a_oth[k] {
                            *different |= bit;
                            b_act[k] = na;
                            b_oth[k] = no;
                        }
                        continue;
                    }
                    if is_rise {
                        l_rise |= bit;
                    } else {
                        l_fall |= bit;
                    }
                    if !SDR_FAST && let Some(org) = lim.origins.as_deref_mut() {
                        org[start + k] = origin;
                    }
                    out.found_tcut.0 = true;
                    out.found_tcut.1 |= is_grad;
                    if is_grad {
                        l_grad |= bit;
                    }
                }
                a_act[k] = na;
                a_oth[k] = no;
            }
            let mut mask = act_a | act_b;
            while mask != 0 {
                let k = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let old = prev[k];
                let v = cur[k];
                if v == old {
                    continue;
                }
                let bit = 1_u64 << k;
                let mut na = b_act[k];
                let mut no = b_oth[k];
                if (act_b & bit) != 0
                    && let Some(direction) =
                        advance_extrema_absolute_soa(&mut na, &mut no, old, v, CHANGE, u32::MAX)
                {
                    let origin = origin_soa(no);
                    let is_rise = direction == Direction::Rising;
                    if is_rise {
                        a_rise |= bit;
                    } else {
                        a_fall |= bit;
                    }
                    out.found_tall.0 = true;
                    out.found_tall.1 |= origin != old;
                    if SDR_FAST {
                        emit_all_sdr_slice::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            is_rise,
                            old,
                            v,
                            origin,
                            th_turns,
                            th_joint,
                            skip_org_jall,
                            older_blk,
                            &mut ja_org_blk,
                        );
                    } else {
                        emit_all_general::<BELOW_CUTOFF>(
                            &mut acc,
                            k,
                            bit,
                            is_rise,
                            old,
                            v,
                            origin,
                            sdr_turns,
                            turns_strength,
                            sdr_joint,
                            joint_strength,
                            same_strength,
                            skip_org_tall,
                            skip_org_jall,
                            older_blk,
                            &mut all_org_blk,
                            &mut ja_org_blk,
                            &mut tr_org_blk,
                        );
                    }
                }
                if (act_a & bit) != 0
                    && let Some(dir) = advance_extrema_absolute_soa(
                        &mut a_act[k],
                        &mut a_oth[k],
                        old,
                        v,
                        CHANGE,
                        CUTOFF - 1,
                    )
                {
                    let origin = origin_soa(a_oth[k]);
                    if dir == Direction::Rising {
                        l_rise |= bit;
                    } else {
                        l_fall |= bit;
                    }
                    if !SDR_FAST && let Some(org) = lim.origins.as_deref_mut() {
                        org[start + k] = origin;
                    }
                    let lg = origin != old;
                    out.found_tcut.0 = true;
                    out.found_tcut.1 |= lg;
                    if lg {
                        l_grad |= bit;
                    }
                }
                if na == a_act[k] && no == a_oth[k] {
                    *different &= !bit;
                } else {
                    b_act[k] = na;
                    b_oth[k] = no;
                }
            }
        }

        lim_rise[block] = l_rise;
        lim_fall[block] = l_fall;
        all_rise[block] = a_rise;
        all_fall[block] = a_fall;
        tall_diff |= (l_rise ^ a_rise) | (l_fall ^ a_fall);
        if let Some(lg) = out_lgrad.as_deref_mut() {
            lg[block] = l_grad;
        }
        if l_rise != 0 {
            out.tcut_counts[0] += l_rise.count_ones() as usize;
        }
        if l_fall != 0 {
            out.tcut_counts[1] += l_fall.count_ones() as usize;
        }
        if (a_rise | a_fall) != 0 {
            if BELOW_CUTOFF {
                if (acc.ja_rise | acc.ja_fall) != 0 {
                    out_jall_rise[block] = acc.ja_rise;
                    out_jall_fall[block] = acc.ja_fall;
                    out_jcut_rise[block] = acc.ja_rise;
                    out_jcut_fall[block] = acc.ja_fall;
                    out_trace_rise[block] = acc.ja_rise;
                    out_trace_fall[block] = acc.ja_fall;
                    out.any_jall = true;
                    out.any_jcut = true;
                    out.any_trace = true;
                    if acc.ja_rise != 0 {
                        out.trace_counts[0] += acc.ja_rise.count_ones() as usize;
                    }
                    if acc.ja_fall != 0 {
                        out.trace_counts[1] += acc.ja_fall.count_ones() as usize;
                    }
                }
            } else {
                if (acc.ja_rise | acc.ja_fall) != 0 {
                    out_jall_rise[block] = acc.ja_rise;
                    out_jall_fall[block] = acc.ja_fall;
                    out.any_jall = true;
                }
                if (acc.jc_rise | acc.jc_fall) != 0 {
                    out_jcut_rise[block] = acc.jc_rise;
                    out_jcut_fall[block] = acc.jc_fall;
                    out.any_jcut = true;
                }
                if (acc.tr_rise | acc.tr_fall) != 0 {
                    out_trace_rise[block] = acc.tr_rise;
                    out_trace_fall[block] = acc.tr_fall;
                    out.any_trace = true;
                    if acc.tr_rise != 0 {
                        out.trace_counts[0] += acc.tr_rise.count_ones() as usize;
                    }
                    if acc.tr_fall != 0 {
                        out.trace_counts[1] += acc.tr_fall.count_ones() as usize;
                    }
                }
            }
            if acc.st_turns != 0 {
                out.turns_scene[0] += u64::from((acc.st_turns & a_rise).count_ones());
                out.turns_scene[1] += u64::from((acc.st_turns & a_fall).count_ones());
                if let Some(st) = strong_turns_out.as_deref_mut() {
                    st[block] = acc.st_turns;
                    out.any_strong_turns = true;
                }
            }
            if acc.st_joint != 0 {
                out.joint_scene[0] += u64::from((acc.st_joint & acc.ja_rise).count_ones());
                out.joint_scene[1] += u64::from((acc.st_joint & acc.ja_fall).count_ones());
                if let Some(sj) = strong_joint_out.as_deref_mut() {
                    sj[block] = acc.st_joint;
                    out.any_strong_joint = true;
                }
            }
        }
    }
    out.tall_differs_from_tcut = tall_diff != 0;
    out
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
    const BLOCK: usize = 64;
    if earlier.is_empty() {
        transitions.fill(None);
        return false;
    }
    if let Some(&first_now) = now.first()
        && now.iter().all(|&v| v == first_now)
        && earlier.iter().all(|plane| {
            plane
                .first()
                .is_some_and(|&v| plane.iter().all(|&x| x == v))
        })
    {
        let found = measured_at(first_now, 0, earlier, critical).map(|found| found.direction);
        transitions.fill(found);
        return found.is_some();
    }
    if let Some(any) = short_lookback(now, earlier, critical, transitions, None, false) {
        return any;
    }
    let fast = FastCritical::new(critical);
    let mono_dark = fast.is_monotonic_dark();
    let first = earlier[0];
    let rest = &earlier[1..];
    let mut any = false;
    for (blk_idx, ((now_blk, first_blk), tr_blk)) in now
        .chunks(BLOCK)
        .zip(first.chunks(BLOCK))
        .zip(transitions.chunks_mut(BLOCK))
        .enumerate()
    {
        if same(first_blk, now_blk) {
            tr_blk.fill(None);
            continue;
        }
        let base = blk_idx * BLOCK;
        for (k, ((&v, &before), slot)) in now_blk
            .iter()
            .zip(first_blk)
            .zip(tr_blk.iter_mut())
            .enumerate()
        {
            if before == v {
                *slot = None;
                continue;
            }
            let pixel = base + k;
            let found = if before < v {
                if mono_dark && fast.is_reached(before, v) {
                    Some(Direction::Rising)
                } else {
                    let mut lowest = before;
                    let mut reached = false;
                    for plane in rest {
                        let sample = plane[pixel];
                        if sample > v {
                            break;
                        }
                        if sample < lowest {
                            lowest = sample;
                            if mono_dark && fast.is_reached(lowest, v) {
                                reached = true;
                                break;
                            }
                        }
                    }
                    (reached || fast.is_reached(lowest, v)).then_some(Direction::Rising)
                }
            } else if fast.is_reached(v, before) {
                Some(Direction::Falling)
            } else {
                let mut highest = before;
                let mut reached = false;
                for plane in rest {
                    let sample = plane[pixel];
                    if sample < v {
                        break;
                    }
                    if sample > highest {
                        highest = sample;
                        if fast.is_reached(v, highest) {
                            reached = true;
                            break;
                        }
                    }
                }
                (reached || fast.is_reached(v, highest)).then_some(Direction::Falling)
            };
            any |= found.is_some();
            *slot = found;
        }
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
#[expect(
    clippy::too_many_lines,
    reason = "uniform-band shortcut, short-lookback dispatch and 64-pixel block scan for sparse origins"
)]
pub(crate) fn detect_with_sparse_origins(
    now: &[u32],
    earlier: &[&[u32]],
    critical: CriticalDifference,
    transitions: &mut [Option<Direction>],
    origins: &mut [u32],
) -> bool {
    const BLOCK: usize = 64;
    if earlier.is_empty() {
        transitions.fill(None);
        return false;
    }
    if let Some(&first_now) = now.first()
        && now.iter().all(|&v| v == first_now)
        && earlier.iter().all(|plane| {
            plane
                .first()
                .is_some_and(|&v| plane.iter().all(|&x| x == v))
        })
    {
        if let Some(found) = measured_at(first_now, 0, earlier, critical) {
            transitions.fill(Some(found.direction));
            origins.fill(found.origin);
            return true;
        }
        transitions.fill(None);
        return false;
    }
    if let Some(any) = short_lookback(now, earlier, critical, transitions, Some(origins), true) {
        return any;
    }
    let fast = FastCritical::new(critical);
    let first = earlier[0];
    let rest = &earlier[1..];
    let mut any = false;
    for (blk_idx, (((now_blk, first_blk), tr_blk), org_blk)) in now
        .chunks(BLOCK)
        .zip(first.chunks(BLOCK))
        .zip(transitions.chunks_mut(BLOCK))
        .zip(origins.chunks_mut(BLOCK))
        .enumerate()
    {
        if same(first_blk, now_blk) {
            tr_blk.fill(None);
            continue;
        }
        let base = blk_idx * BLOCK;
        for (k, (((&v, &before), slot), origin_slot)) in now_blk
            .iter()
            .zip(first_blk)
            .zip(tr_blk.iter_mut())
            .zip(org_blk.iter_mut())
            .enumerate()
        {
            if before == v {
                *slot = None;
                continue;
            }
            let pixel = base + k;
            if before < v {
                let mut lowest = before;
                if lowest != 0 {
                    for plane in rest {
                        let sample = plane[pixel];
                        if sample > v {
                            break;
                        }
                        if sample < lowest {
                            lowest = sample;
                            if lowest == 0 {
                                break;
                            }
                        }
                    }
                }
                if fast.is_reached(lowest, v) {
                    any = true;
                    *slot = Some(Direction::Rising);
                    *origin_slot = lowest;
                } else {
                    *slot = None;
                }
            } else {
                let mut highest = before;
                if highest != u32::MAX {
                    for plane in rest {
                        let sample = plane[pixel];
                        if sample < v {
                            break;
                        }
                        if sample > highest {
                            highest = sample;
                            if highest == u32::MAX {
                                break;
                            }
                        }
                    }
                }
                if fast.is_reached(v, highest) {
                    any = true;
                    *slot = Some(Direction::Falling);
                    *origin_slot = highest;
                } else {
                    *slot = None;
                }
            }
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
    #[expect(
        clippy::cast_sign_loss,
        reason = "exact self-describing (active, other) reassembly"
    )]
    const fn from_soa(active: i32, other: i32) -> Self {
        if active < 0 {
            Self::pack(other as u32, (active & i32::MAX) as u32, DIR_RISING)
        } else if other < 0 {
            Self::pack(active as u32, (other & i32::MAX) as u32, DIR_FALLING)
        } else {
            Self::pack(active as u32, other as u32, DIR_NONE)
        }
    }

    #[inline]
    #[expect(
        clippy::cast_possible_wrap,
        reason = "exact self-describing (active, other) split"
    )]
    const fn to_soa(self) -> (i32, i32) {
        let lo = self.low() as i32;
        let hi = self.high() as i32;
        match self.dir_code() {
            DIR_RISING => (hi | i32::MIN, lo),
            DIR_FALLING => (lo, hi | i32::MIN),
            _ => (lo, hi),
        }
    }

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
    #[cfg(test)]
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

/// Like [`detect_extrema_band`], operating on `SoA` [`ExtremaSliceMut`], writing `origins[i]`
/// only where `transitions[i]` is `Some`, skipping redundant `None` clears when `!prev_band_any`,
/// and returning `(any, any_gradual)`.
pub(crate) fn detect_extrema_band_sparse(
    extrema: ExtremaSliceMut<'_>,
    transitions: &mut [Option<Direction>],
    origins: Option<&mut [u32]>,
    before: Option<&[u32]>,
    now: &[u32],
    critical: CriticalDifference,
    prev_band_any: bool,
) -> (bool, bool) {
    let (any, any_gradual, _) = detect_extrema_band_sparse_counted(
        extrema,
        transitions,
        origins,
        before,
        now,
        critical,
        prev_band_any,
    );
    (any, any_gradual)
}

#[expect(
    clippy::cast_possible_wrap,
    clippy::too_many_lines,
    clippy::needless_pass_by_value,
    reason = "SoA band slices, luminance inputs, threshold and previous-band hint with inline direction counts"
)]
pub(crate) fn detect_extrema_band_sparse_counted(
    extrema: ExtremaSliceMut<'_>,
    transitions: &mut [Option<Direction>],
    mut origins: Option<&mut [u32]>,
    before: Option<&[u32]>,
    now: &[u32],
    critical: CriticalDifference,
    prev_band_any: bool,
) -> (bool, bool, [usize; 2]) {
    const BLOCK: usize = 64;
    let Some(before) = before else {
        extrema.all_directed.fill(0);
        if let Some(&first_now) = now.first()
            && now.iter().all(|&v| v == first_now)
        {
            extrema.active.fill(first_now as i32);
            extrema.other.fill(first_now as i32);
            transitions.fill(None);
            return (false, false, [0, 0]);
        }
        for (((a, o), transition), &value) in extrema
            .active
            .iter_mut()
            .zip(extrema.other.iter_mut())
            .zip(transitions)
            .zip(now)
        {
            *a = value as i32;
            *o = value as i32;
            *transition = None;
        }
        return (false, false, [0, 0]);
    };
    let fast = FastCritical::new(critical);
    if let Some(&v) = now.first()
        && let Some(&b) = before.first()
        && now.iter().all(|&x| x == v)
        && before.iter().all(|&x| x == b)
    {
        if b == v {
            if prev_band_any {
                transitions.fill(None);
            }
            return (false, false, [0, 0]);
        }
        let mut a = extrema.active[0];
        let mut o = extrema.other[0];
        if extrema.active.iter().all(|&x| x == a) && extrema.other.iter().all(|&x| x == o) {
            let dir = if let Some((change, max_dark)) = fast.absolute_only() {
                advance_extrema_absolute_soa(&mut a, &mut o, b, v, change, max_dark)
            } else {
                let mut state = Extrema::from_soa(a, o);
                let d = state.advance_fast(b, v, fast);
                let (na, no) = state.to_soa();
                a = na;
                o = no;
                d
            };
            extrema.active.fill(a);
            extrema.other.fill(o);
            transitions.fill(dir);
            if let Some(d) = dir {
                let origin = origin_soa(o);
                if let Some(org) = origins {
                    org.fill(origin);
                }
                let mut dirs = [0_usize; 2];
                dirs[usize::from(d == Direction::Falling)] = now.len();
                return (true, origin != b, dirs);
            }
            return (false, false, [0, 0]);
        }
    }
    let mut any = false;
    let mut any_gradual = false;
    let mut dirs = [0_usize; 2];
    if let Some((change, max_dark)) = fast.absolute_only() {
        let can_turn_mask = (1..=(1_u32 << 28)).contains(&change);
        for (block_idx, ((((act_blk, oth_blk), tr_blk), bef_blk), now_blk)) in extrema
            .active
            .chunks_mut(BLOCK)
            .zip(extrema.other.chunks_mut(BLOCK))
            .zip(transitions.chunks_mut(BLOCK))
            .zip(before.chunks(BLOCK))
            .zip(now.chunks(BLOCK))
            .enumerate()
        {
            if prev_band_any {
                tr_blk.fill(None);
            }
            if same(bef_blk, now_blk) {
                continue;
            }
            let base = block_idx * BLOCK;
            if can_turn_mask {
                let mut mask =
                    turn_mask_step_masked_soa(act_blk, oth_blk, bef_blk, now_blk, change, !0_u64);
                while mask != 0 {
                    let k = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    let dir = advance_extrema_absolute_soa(
                        &mut act_blk[k],
                        &mut oth_blk[k],
                        bef_blk[k],
                        now_blk[k],
                        change,
                        max_dark,
                    );
                    if let Some(d) = dir {
                        let origin = origin_soa(oth_blk[k]);
                        tr_blk[k] = Some(d);
                        if let Some(org) = origins.as_deref_mut() {
                            org[base + k] = origin;
                        }
                        any = true;
                        any_gradual |= origin != bef_blk[k];
                        dirs[usize::from(d == Direction::Falling)] += 1;
                    }
                }
            } else {
                for k in 0..now_blk.len() {
                    let b = bef_blk[k];
                    let v = now_blk[k];
                    if b == v {
                        continue;
                    }
                    let dir = advance_extrema_absolute_soa(
                        &mut act_blk[k],
                        &mut oth_blk[k],
                        b,
                        v,
                        change,
                        max_dark,
                    );
                    if let Some(d) = dir {
                        let origin = origin_soa(oth_blk[k]);
                        tr_blk[k] = Some(d);
                        if let Some(org) = origins.as_deref_mut() {
                            org[base + k] = origin;
                        }
                        any = true;
                        any_gradual |= origin != b;
                        dirs[usize::from(d == Direction::Falling)] += 1;
                    }
                }
            }
        }
        return (any, any_gradual, dirs);
    }
    let wrap_change = fast
        .min_change()
        .filter(|&c| (1..=(1_u32 << 28)).contains(&c));
    for (block_idx, ((((act_blk, oth_blk), tr_blk), bef_blk), now_blk)) in extrema
        .active
        .chunks_mut(BLOCK)
        .zip(extrema.other.chunks_mut(BLOCK))
        .zip(transitions.chunks_mut(BLOCK))
        .zip(before.chunks(BLOCK))
        .zip(now.chunks(BLOCK))
        .enumerate()
    {
        if prev_band_any {
            tr_blk.fill(None);
        }
        if same(bef_blk, now_blk) {
            continue;
        }
        let base = block_idx * BLOCK;
        if let Some(min_change) = wrap_change {
            let mut mask =
                turn_mask_step_masked_soa(act_blk, oth_blk, bef_blk, now_blk, min_change, !0_u64);
            while mask != 0 {
                let k = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let mut state = Extrema::from_soa(act_blk[k], oth_blk[k]);
                let dir = state.advance_fast(bef_blk[k], now_blk[k], fast);
                let (na, no) = state.to_soa();
                act_blk[k] = na;
                oth_blk[k] = no;
                if let Some(d) = dir {
                    let origin = origin_soa(no);
                    tr_blk[k] = Some(d);
                    if let Some(org) = origins.as_deref_mut() {
                        org[base + k] = origin;
                    }
                    any = true;
                    any_gradual |= origin != bef_blk[k];
                    dirs[usize::from(d == Direction::Falling)] += 1;
                }
            }
        } else {
            for k in 0..now_blk.len() {
                let b = bef_blk[k];
                let v = now_blk[k];
                if b == v {
                    continue;
                }
                let mut state = Extrema::from_soa(act_blk[k], oth_blk[k]);
                let dir = state.advance_fast(b, v, fast);
                let (na, no) = state.to_soa();
                act_blk[k] = na;
                oth_blk[k] = no;
                if let Some(d) = dir {
                    let origin = origin_soa(no);
                    tr_blk[k] = Some(d);
                    if let Some(org) = origins.as_deref_mut() {
                        org[base + k] = origin;
                    }
                    any = true;
                    any_gradual |= origin != b;
                    dirs[usize::from(d == Direction::Falling)] += 1;
                }
            }
        }
    }
    (any, any_gradual, dirs)
}

#[cfg(test)]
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
#[cfg(test)]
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

#[cfg(test)]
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

#[cfg(test)]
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
                numerator: 1,
                denominator: 1,
                comparison: Comparison::OrMore,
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
    extrema: ExtremaSliceMut<'a>,
    transitions: &'a mut [Option<Direction>],
    origins: &'a mut [u32],
    clear: bool,
) -> TurningBand<'a> {
    TurningBand {
        extrema,
        transitions,
        origins: Some(origins),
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
        let mut states = rules.map(|_| {
            let mut v = ExtremaVec::default();
            v.resize(n);
            v
        });
        let mut origins = rules.map(|_| vec![0; n]);
        let mut events = rules.map(|_| vec![None; n]);
        let mut prior = [false; 2];
        let mut limited = states[0].clone();
        let [mut long, mut short] = events.clone();
        let mut clear_short = false;
        for frame in 0_usize..500 {
            fill_turn_frame(&mut seed, frame, &before, &mut now);
            let (summary, expected) = reference_turns(&mut reference, rules, &before, &now);
            let [left, right] = &mut states;
            let [first, second] = &mut events;
            let [a, b] = &mut origins;
            let buffers = [
                test_band(left.as_mut_slice(), first, a, prior[0]),
                test_band(right.as_mut_slice(), second, b, prior[1]),
            ];
            let mut wide = vec![None; n];
            let past = if frame.is_multiple_of(5) {
                &before
            } else {
                &older
            };
            let mut lim_counts = [0_usize; 2];
            let actual = detect_turns(
                buffers,
                &mut split,
                frame.is_multiple_of(37),
                &before,
                &now,
                None,
                None,
                &mut lim_counts,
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
                limited.as_mut_slice(),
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
            restore_turns(restored.as_mut_slice(), lim.as_slice(), &split);
            if frame % 37 == 36 {
                all.clone_from(&restored);
            }
            assert_eq!(summary, actual);
            assert_eq!(events, expected);
            for (id, checked) in [lim.as_slice(), restored.as_slice()]
                .into_iter()
                .enumerate()
            {
                for i in 0..n {
                    let state = Extrema::from_soa(checked.active[i], checked.other[i]);
                    assert_eq!(
                        state.0, reference[id][i].0,
                        "frame {frame} id {id} pixel {i}"
                    );
                    if expected[id][i].is_some() {
                        assert_eq!(origins[id][i], reference[id][i].origin());
                    }
                    let measured = measured_at(now[i], i, &[&before, past], rules[id]);
                    if id == 0 {
                        let lim_s = limited.as_slice();
                        assert_eq!(
                            Extrema::from_soa(lim_s.active[i], lim_s.other[i]).0,
                            reference[0][i].0
                        );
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
    use super::{
        CriticalDifference, Extrema, LUMINANCE_UNITS_PER_CD_M2, masked_turn, turn_mask_masked,
    };

    fn turn_mask(extrema: &[Extrema], before: &[u32], now: &[u32]) -> u64 {
        turn_mask_masked(extrema, before, now, u64::MAX)
    }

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
            assert_eq!(turn_mask_masked(&states, &prev, &now, u64::MAX), expected);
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

    #[test]
    #[expect(
        clippy::cast_possible_wrap,
        clippy::too_many_lines,
        reason = "test constructs SDR luminance values < 255 * 2^16 and covers all boundary pairs"
    )]
    fn turn_mask_directed_q_is_sound_superset_across_sdr_boundaries() {
        const CD: u32 = LUMINANCE_UNITS_PER_CD_M2;
        const STEP: u32 = 20 * CD;
        const CUTOFF: u32 = 160 * CD;
        const MAX_SDR: u32 = 255 * CD - 1;

        let to_q = |v: u32| -> i16 {
            let mut dst = [0_i16; 1];
            crate::pattern::quantize_row(&[v], &mut dst);
            dst[0]
        };
        let check_pair = |rising: bool, ref_v: u32, v: u32| {
            let a = if rising {
                (ref_v as i32) | i32::MIN
            } else {
                ref_v as i32
            };
            let a_q = super::pack_active_q(a);
            let q_v = to_q(v);
            let thresh = 0x8000_0000_u32.wrapping_add(STEP - 1) as i32;
            let ex_unlim = super::turn_mask_directed_one_soa::<false>(a, v, thresh);
            let q_unlim = super::turn_mask_directed_q_one::<false>(a_q, q_v);
            assert!(
                !ex_unlim || q_unlim,
                "false negative (LIMITED=false): rising={rising} ref_v={ref_v} v={v}"
            );
            let ex_lim = super::turn_mask_directed_one_soa::<true>(a, v, thresh);
            let q_lim = super::turn_mask_directed_q_one::<true>(a_q, q_v);
            assert!(
                !ex_lim || q_lim,
                "false negative (LIMITED=true): rising={rising} ref_v={ref_v} v={v}"
            );
        };

        // Exhaustive boundary anchors: 0, STEP, CUTOFF, MAX_SDR with low-9-bit residues.
        let anchors = [
            0,
            1,
            511,
            512,
            STEP - 512,
            STEP - 1,
            STEP,
            STEP + 1,
            STEP + 511,
            140 * CD,
            CUTOFF - 512,
            CUTOFF - 1,
            CUTOFF,
            CUTOFF + 1,
            CUTOFF + 511,
            CUTOFF + 512,
            180 * CD - 512,
            180 * CD - 1,
            180 * CD,
            180 * CD + 511,
            MAX_SDR - 512,
            MAX_SDR - 1,
            MAX_SDR,
        ];
        for &ref_v in &anchors {
            for &v in &anchors {
                check_pair(false, ref_v, v);
                check_pair(true, ref_v, v);
            }
            for delta in [
                0_u32,
                1,
                511,
                512,
                2558 * 512,
                2559 * 512,
                2559 * 512 + 511,
                STEP - 1,
                STEP,
                STEP + 1,
                2560 * 512 + 511,
            ] {
                if let Some(v) = ref_v.checked_add(delta)
                    && v <= MAX_SDR
                {
                    check_pair(false, ref_v, v);
                    check_pair(true, ref_v, v);
                }
                if let Some(v) = ref_v.checked_sub(delta) {
                    check_pair(false, ref_v, v);
                    check_pair(true, ref_v, v);
                }
            }
        }

        // Randomized 64-pixel blocks across sparse, mixed, and dense candidate masks.
        let mut seed = 0x51a7_c0de_1234_9876_u64;
        let mut next = || -> u32 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 32) as u32
        };
        let mut act64 = [0_i32; 64];
        let mut act_q64 = [0_i16; 64];
        let mut now64 = [0_u32; 64];
        let mut now_q64 = [0_i16; 64];
        for iter in 0_usize..2_000 {
            for k in 0..64 {
                let ref_v = next() % (MAX_SDR + 1);
                let rising = (next() & 1) != 0;
                let a = if rising {
                    (ref_v as i32) | i32::MIN
                } else {
                    ref_v as i32
                };
                let v = match next() % 8 {
                    0 => ref_v,
                    1 => (ref_v + (next() % 512)).min(MAX_SDR),
                    2 => ref_v.saturating_sub(next() % 512),
                    3 => (ref_v + STEP - 512 + (next() % 1024)).min(MAX_SDR),
                    4 => ref_v.saturating_sub(STEP - 512 + (next() % 1024)),
                    5 => CUTOFF.saturating_sub(512) + (next() % 1024),
                    _ => next() % (MAX_SDR + 1),
                };
                act64[k] = a;
                act_q64[k] = super::pack_active_q(a);
                now64[k] = v;
                now_q64[k] = to_q(v);
            }
            let cand = match iter % 6 {
                0 => 0,
                1 => 1_u64 << (next() % 64),
                2 => (1_u64 << (next() % 64)) | (1_u64 << (next() % 64)),
                3 => {
                    (1_u64 << (next() % 64))
                        | (1_u64 << (next() % 64))
                        | (1_u64 << (next() % 64))
                        | (1_u64 << (next() % 64))
                }
                4 => u64::from(next()) | (u64::from(next()) << 32),
                _ => u64::MAX,
            };
            let ex0 = super::turn_mask_directed_soa::<false>(&act64, &now64, cand);
            let q0 = super::turn_mask_directed_q::<false>(&act_q64, &now_q64, cand);
            assert_eq!(q0 & !cand, 0);
            assert_eq!(q0 & ex0, ex0, "LIMITED=false false negative at iter {iter}");

            let ex1 = super::turn_mask_directed_soa::<true>(&act64, &now64, cand);
            let q1 = super::turn_mask_directed_q::<true>(&act_q64, &now_q64, cand);
            assert_eq!(q1 & !cand, 0);
            assert_eq!(q1 & ex1, ex1, "LIMITED=true false negative at iter {iter}");
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "end-to-end multi-frame differential test of quantized vs exact fused detectors"
    )]
    fn quantized_extrema_detectors_match_exact_bit_for_bit() {
        const CD: u32 = LUMINANCE_UNITS_PER_CD_M2;
        const CUTOFF: u32 = 160 * CD;
        let mut seed = 0xfeed_face_cafe_beef_u64;
        let mut next = || -> u32 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 32) as u32
        };
        let palette_full = [
            0,
            1,
            511,
            512,
            20 * CD - 1,
            20 * CD,
            20 * CD + 511,
            80 * CD,
            140 * CD,
            CUTOFF - 1,
            CUTOFF,
            CUTOFF + 511,
            180 * CD - 1,
            180 * CD,
            200 * CD,
            254 * CD,
        ];
        let palette_below = [
            0,
            1,
            511,
            512,
            20 * CD - 1,
            20 * CD,
            40 * CD,
            80 * CD,
            120 * CD,
            140 * CD,
            CUTOFF - 512,
            CUTOFF - 1,
        ];

        for &below_cutoff in &[false, true] {
            let pal: &[u32] = if below_cutoff {
                &palette_below
            } else {
                &palette_full
            };
            for &n in &[64_usize, 128, 193] {
                let nb = n.div_ceil(64);
                let mut older = vec![0_u32; n];
                let mut before = vec![0_u32; n];
                let mut now = vec![0_u32; n];
                let mut now_q = vec![0_i16; n];
                let mut changed = vec![0_u64; nb];

                // 1) Paired BT.1886 `detect_turns_and_joint_bits` (exact vs quantized).
                let mut lim_ex = super::ExtremaVec::default();
                let mut all_ex = super::ExtremaVec::default();
                lim_ex.resize(n);
                all_ex.resize(n);
                let mut lim_q = lim_ex.clone();
                let mut all_q = all_ex.clone();
                let mut split_ex = vec![0_u64; nb];
                let mut split_q = vec![0_u64; nb];

                // 2) Short-lookback `detect_short_turns_bits` (exact vs quantized).
                let mut short_ex = super::ExtremaVec::default();
                short_ex.resize(n);
                let mut short_q = short_ex.clone();

                let mut saw_directed_turns = false;
                let mut saw_directed_short = false;

                for frame in 0_usize..250 {
                    for i in 0..n {
                        let r = next();
                        now[i] = if frame % 19 == 0 && (i / 64) == 1 {
                            before[i]
                        } else if r % 5 == 0 {
                            (before[i] + (r % 512)).min(if below_cutoff {
                                CUTOFF - 1
                            } else {
                                254 * CD
                            })
                        } else {
                            pal[(r as usize) % pal.len()]
                        };
                    }
                    crate::pattern::quantize_row(&now, &mut now_q);
                    for (blk, slot) in changed.iter_mut().enumerate() {
                        let start = blk * 64;
                        let end = (start + 64).min(n);
                        let mut m = 0_u64;
                        for k in 0..(end - start) {
                            if now[start + k] != before[start + k] {
                                m |= 1_u64 << k;
                            }
                        }
                        *slot = m;
                    }

                    let mut lr_ex = vec![0_u64; nb];
                    let mut lf_ex = vec![0_u64; nb];
                    let mut ar_ex = vec![0_u64; nb];
                    let mut af_ex = vec![0_u64; nb];
                    let mut lg_ex = vec![0_u64; nb];
                    let mut jar_ex = vec![0_u64; nb];
                    let mut jaf_ex = vec![0_u64; nb];
                    let mut jcr_ex = vec![0_u64; nb];
                    let mut jcf_ex = vec![0_u64; nb];
                    let mut tr_ex = vec![0_u64; nb];
                    let mut tf_ex = vec![0_u64; nb];
                    let mut ao_ex = vec![0_u32; n];
                    let mut jao_ex = vec![0_u32; n];
                    let mut tro_ex = vec![0_u32; n];

                    let mut lr_q = vec![0_u64; nb];
                    let mut lf_q = vec![0_u64; nb];
                    let mut ar_q = vec![0_u64; nb];
                    let mut af_q = vec![0_u64; nb];
                    let mut lg_q = vec![0_u64; nb];
                    let mut jar_q = vec![0_u64; nb];
                    let mut jaf_q = vec![0_u64; nb];
                    let mut jcr_q = vec![0_u64; nb];
                    let mut jcf_q = vec![0_u64; nb];
                    let mut tr_q = vec![0_u64; nb];
                    let mut tf_q = vec![0_u64; nb];
                    let mut ao_q = vec![0_u32; n];
                    let mut jao_q = vec![0_u32; n];
                    let mut tro_q = vec![0_u32; n];

                    let jo = (frame >= 2).then_some(older.as_slice());
                    let res_ex = super::detect_turns_and_joint_bits(
                        [
                            super::TurningBandBits {
                                extrema: lim_ex.as_mut_slice(),
                                rise: &mut lr_ex,
                                fall: &mut lf_ex,
                                origins: None,
                            },
                            super::TurningBandBits {
                                extrema: all_ex.as_mut_slice(),
                                rise: &mut ar_ex,
                                fall: &mut af_ex,
                                origins: Some(&mut ao_ex),
                            },
                        ],
                        &mut split_ex,
                        frame == 0,
                        &before,
                        &now,
                        None,
                        jo,
                        &changed,
                        Some(&mut lg_ex),
                        &mut jar_ex,
                        &mut jaf_ex,
                        Some(&mut jao_ex),
                        &mut jcr_ex,
                        &mut jcf_ex,
                        &mut tr_ex,
                        &mut tf_ex,
                        Some(&mut tro_ex),
                        None,
                        None,
                        None,
                        None,
                        [false, false],
                        below_cutoff,
                    );
                    let res_q = super::detect_turns_and_joint_bits(
                        [
                            super::TurningBandBits {
                                extrema: lim_q.as_mut_slice_q(),
                                rise: &mut lr_q,
                                fall: &mut lf_q,
                                origins: None,
                            },
                            super::TurningBandBits {
                                extrema: all_q.as_mut_slice_q(),
                                rise: &mut ar_q,
                                fall: &mut af_q,
                                origins: Some(&mut ao_q),
                            },
                        ],
                        &mut split_q,
                        frame == 0,
                        &before,
                        &now,
                        Some(&now_q),
                        jo,
                        &changed,
                        Some(&mut lg_q),
                        &mut jar_q,
                        &mut jaf_q,
                        Some(&mut jao_q),
                        &mut jcr_q,
                        &mut jcf_q,
                        &mut tr_q,
                        &mut tf_q,
                        Some(&mut tro_q),
                        None,
                        None,
                        None,
                        None,
                        [false, false],
                        below_cutoff,
                    );

                    assert_eq!(res_q.found_tcut, res_ex.found_tcut);
                    assert_eq!(res_q.found_tall, res_ex.found_tall);
                    assert_eq!(res_q.tcut_counts, res_ex.tcut_counts);
                    assert_eq!(res_q.trace_counts, res_ex.trace_counts);
                    assert_eq!(res_q.any_jall, res_ex.any_jall);
                    assert_eq!(res_q.any_jcut, res_ex.any_jcut);
                    assert_eq!(res_q.any_trace, res_ex.any_trace);
                    assert_eq!(lr_q, lr_ex);
                    assert_eq!(lf_q, lf_ex);
                    assert_eq!(ar_q, ar_ex);
                    assert_eq!(af_q, af_ex);
                    assert_eq!(lg_q, lg_ex);
                    assert_eq!(jar_q, jar_ex);
                    assert_eq!(jaf_q, jaf_ex);
                    assert_eq!(jcr_q, jcr_ex);
                    assert_eq!(jcf_q, jcf_ex);
                    assert_eq!(tr_q, tr_ex);
                    assert_eq!(tf_q, tf_ex);
                    assert_eq!(ao_q, ao_ex);
                    assert_eq!(jao_q, jao_ex);
                    assert_eq!(tro_q, tro_ex);
                    assert_eq!(split_q, split_ex);
                    assert_eq!(lim_q.active, lim_ex.active);
                    assert_eq!(lim_q.other, lim_ex.other);
                    assert_eq!(lim_q.all_directed, lim_ex.all_directed);
                    let mut all_q_restored = all_q.clone();
                    let mut all_ex_restored = all_ex.clone();
                    super::restore_turns(all_q_restored.as_mut_slice(), lim_q.as_slice(), &split_q);
                    super::restore_turns(
                        all_ex_restored.as_mut_slice(),
                        lim_ex.as_slice(),
                        &split_ex,
                    );
                    assert_eq!(all_q_restored.active, all_ex_restored.active);
                    assert_eq!(all_q_restored.other, all_ex_restored.other);
                    assert_eq!(all_q.all_directed, all_ex.all_directed);
                    for blk in 0..(n / 64) {
                        let d = lim_q.all_directed[blk];
                        if d != 0 {
                            saw_directed_turns = true;
                        }
                        let oth_s = lim_q.as_slice().other;
                        let oq_s = &lim_q.other_q[super::EXTREMA_Q_PAD..];
                        for q in 0..4 {
                            let base = blk * 64 + q * 16;
                            if ((d >> q) & 1) != 0 {
                                for k in base..(base + 16) {
                                    assert!(
                                        (lim_q.active[k] | oth_s[k]) < 0,
                                        "directed quarter contains DIR_NONE at blk={blk} q={q} k={k}"
                                    );
                                    assert_eq!(
                                        lim_q.active_q[k],
                                        super::pack_active_q(lim_q.active[k])
                                    );
                                }
                            } else {
                                for k in base..(base + 16) {
                                    let (pa, po) = super::pack_extrema_q(lim_q.active[k], oth_s[k]);
                                    assert_eq!(lim_q.active_q[k], pa);
                                    assert_eq!(oq_s[k], po);
                                }
                            }
                        }
                    }

                    let mut slr_ex = vec![0_u64; nb];
                    let mut slf_ex = vec![0_u64; nb];
                    let mut ssr_ex = vec![0_u64; nb];
                    let mut ssf_ex = vec![0_u64; nb];
                    let mut slr_q = vec![0_u64; nb];
                    let mut slf_q = vec![0_u64; nb];
                    let mut ssr_q = vec![0_u64; nb];
                    let mut ssf_q = vec![0_u64; nb];
                    let s_ex = super::detect_short_turns_bits(
                        short_ex.as_mut_slice(),
                        [&mut slr_ex, &mut ssr_ex],
                        [&mut slf_ex, &mut ssf_ex],
                        &older,
                        &before,
                        &now,
                        None,
                        Some(&changed),
                        below_cutoff,
                        true,
                    );
                    let s_q = super::detect_short_turns_bits(
                        short_q.as_mut_slice_q(),
                        [&mut slr_q, &mut ssr_q],
                        [&mut slf_q, &mut ssf_q],
                        &older,
                        &before,
                        &now,
                        Some(&now_q),
                        Some(&changed),
                        below_cutoff,
                        true,
                    );
                    assert_eq!(s_q, s_ex);
                    assert_eq!(slr_q, slr_ex);
                    assert_eq!(slf_q, slf_ex);
                    assert_eq!(ssr_q, ssr_ex);
                    assert_eq!(ssf_q, ssf_ex);
                    assert_eq!(short_q.active, short_ex.active);
                    assert_eq!(short_q.other, short_ex.other);
                    assert_eq!(short_q.all_directed, short_ex.all_directed);
                    for blk in 0..(n / 64) {
                        let d = short_q.all_directed[blk];
                        if d != 0 {
                            saw_directed_short = true;
                        }
                        let oth_s = short_q.as_slice().other;
                        let oq_s = &short_q.other_q[super::EXTREMA_Q_PAD..];
                        for q in 0..4 {
                            let base = blk * 64 + q * 16;
                            if ((d >> q) & 1) != 0 {
                                for k in base..(base + 16) {
                                    assert!((short_q.active[k] | oth_s[k]) < 0);
                                    assert_eq!(
                                        short_q.active_q[k],
                                        super::pack_active_q(short_q.active[k])
                                    );
                                }
                            } else {
                                for k in base..(base + 16) {
                                    let (pa, po) =
                                        super::pack_extrema_q(short_q.active[k], oth_s[k]);
                                    assert_eq!(short_q.active_q[k], pa);
                                    assert_eq!(oq_s[k], po);
                                }
                            }
                        }
                    }

                    older.copy_from_slice(&before);
                    before.copy_from_slice(&now);
                }
                assert!(saw_directed_turns, "expected directed blocks in turns test");
                assert!(saw_directed_short, "expected directed blocks in short test");
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        clippy::similar_names,
        reason = "differential test of SWAR turn_mask_directed_q16 and all.extrema.all_directed promotion"
    )]
    fn swar_turn_mask_directed_q16_and_all_directed_match_scalar() {
        // 1. SWAR `turn_mask_directed_q16` vs scalar `turn_mask_directed_q_one` across boundary & random inputs.
        let boundary_vals: [i16; 12] = [
            0,
            1,
            2558,
            2559,
            2560,
            2561,
            20478,
            20479,
            20480,
            20481,
            32639,
            i16::MAX,
        ];
        let mut seed = 0xD173_C701_u32;
        let mut next = || -> u32 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed
        };
        for trial in 0..2000_usize {
            let mut act = [0_i16; 16];
            let mut now = [0_i16; 16];
            for i in 0..16 {
                let r = next();
                if trial < 400 {
                    let base = boundary_vals[(r as usize) % boundary_vals.len()];
                    let sign = if (r >> 16) & 1 != 0 { i16::MIN } else { 0 };
                    act[i] = (base & i16::MAX) | sign;
                    let vq = boundary_vals[((r >> 8) as usize) % boundary_vals.len()];
                    now[i] = vq
                        .cast_unsigned()
                        .wrapping_shl(1)
                        .wrapping_sub(32767)
                        .cast_signed();
                } else {
                    let sign = if (r >> 31) != 0 { i16::MIN } else { 0 };
                    act[i] = ((r as u16) & 0x7FFF).cast_signed() | sign;
                    now[i] = (next() >> 16) as i16;
                }
            }
            let got_unlim = super::turn_mask_directed_q16::<false>(&act, &now);
            let got_lim = super::turn_mask_directed_q16::<true>(&act, &now);
            let mut exp_unlim = 0_u16;
            let mut exp_lim = 0_u16;
            for i in 0..16 {
                if super::turn_mask_directed_q_one::<false>(act[i], now[i]) {
                    exp_unlim |= 1_u16 << i;
                }
                if super::turn_mask_directed_q_one::<true>(act[i], now[i]) {
                    exp_lim |= 1_u16 << i;
                }
            }
            assert_eq!(got_unlim, exp_unlim, "unlim mismatch trial={trial}");
            assert_eq!(got_lim, exp_lim, "lim mismatch trial={trial}");
        }

        // 2. High-luminance (>= 160 cd/m^2) split promotion of `all.extrema.all_directed` + quantized parity.
        let n = 192_usize;
        let nb = n / 64;
        let mut lim_ex = super::ExtremaVec::default();
        let mut all_ex = super::ExtremaVec::default();
        lim_ex.resize(n);
        all_ex.resize(n);
        let mut lim_q = lim_ex.clone();
        let mut all_q = all_ex.clone();
        let mut before = vec![170 * LUMINANCE_UNITS_PER_CD_M2; n];
        for (i, slot) in before.iter_mut().enumerate() {
            if i % 3 == 0 {
                *slot = 10 * LUMINANCE_UNITS_PER_CD_M2;
            }
        }
        let mut split_ex = vec![0_u64; nb];
        let mut split_q = vec![0_u64; nb];
        let mut older = before.clone();
        let mut now = vec![0_u32; n];
        let mut now_q = vec![0_i16; n];
        let mut saw_all_directed = false;

        for frame in 0..32_usize {
            let mut changed = vec![0_u64; nb];
            for i in 0..n {
                let r = next();
                // Drive bright transitions >= 160 cd/m^2 to force `split != 0` and then exercise
                // subsequent frames while `all.extrema.all_directed[blk] == 1`.
                let lum_cd = match frame % 4 {
                    0 => 220 + (r % 30),
                    1 => 165 + (r % 25),
                    2 => 230 + (r % 20),
                    _ => {
                        if i % 5 == 0 {
                            15 + (r % 30)
                        } else {
                            180 + (r % 40)
                        }
                    }
                };
                let v = lum_cd * LUMINANCE_UNITS_PER_CD_M2 + (r & 0xFFFF);
                now[i] = v;
                now_q[i] = ((v >> 8).cast_signed() - 32767) as i16;
                if v != before[i] {
                    changed[i >> 6] |= 1_u64 << (i & 63);
                }
            }
            let (mut lr_ex, mut lf_ex, mut ar_ex, mut af_ex) = (
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
            );
            let (mut lr_q, mut lf_q, mut ar_q, mut af_q) = (
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
            );
            let (mut jar_ex, mut jaf_ex, mut jcr_ex, mut jcf_ex, mut tr_ex, mut tf_ex) = (
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
            );
            let (mut jar_q, mut jaf_q, mut jcr_q, mut jcf_q, mut tr_q, mut tf_q) = (
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
            );
            let res_ex = super::detect_turns_and_joint_bits(
                [
                    super::TurningBandBits {
                        extrema: lim_ex.as_mut_slice(),
                        rise: &mut lr_ex,
                        fall: &mut lf_ex,
                        origins: None,
                    },
                    super::TurningBandBits {
                        extrema: all_ex.as_mut_slice(),
                        rise: &mut ar_ex,
                        fall: &mut af_ex,
                        origins: None,
                    },
                ],
                &mut split_ex,
                frame == 0,
                &before,
                &now,
                None,
                Some(&older),
                &changed,
                None,
                &mut jar_ex,
                &mut jaf_ex,
                None,
                &mut jcr_ex,
                &mut jcf_ex,
                &mut tr_ex,
                &mut tf_ex,
                None,
                None,
                None,
                None,
                None,
                [false, false],
                false,
            );
            let res_q = super::detect_turns_and_joint_bits(
                [
                    super::TurningBandBits {
                        extrema: lim_q.as_mut_slice_q(),
                        rise: &mut lr_q,
                        fall: &mut lf_q,
                        origins: None,
                    },
                    super::TurningBandBits {
                        extrema: all_q.as_mut_slice_q(),
                        rise: &mut ar_q,
                        fall: &mut af_q,
                        origins: None,
                    },
                ],
                &mut split_q,
                frame == 0,
                &before,
                &now,
                Some(&now_q),
                Some(&older),
                &changed,
                None,
                &mut jar_q,
                &mut jaf_q,
                None,
                &mut jcr_q,
                &mut jcf_q,
                &mut tr_q,
                &mut tf_q,
                None,
                None,
                None,
                None,
                None,
                [false, false],
                false,
            );
            assert_eq!(res_q.found_tcut, res_ex.found_tcut);
            assert_eq!(res_q.found_tall, res_ex.found_tall);
            assert_eq!(lr_q, lr_ex);
            assert_eq!(lf_q, lf_ex);
            assert_eq!(ar_q, ar_ex);
            assert_eq!(af_q, af_ex);
            assert_eq!(split_q, split_ex);
            assert_eq!(lim_q.active, lim_ex.active);
            assert_eq!(lim_q.other, lim_ex.other);
            let mut all_q_restored = all_q.clone();
            let mut all_ex_restored = all_ex.clone();
            super::restore_turns(all_q_restored.as_mut_slice(), lim_q.as_slice(), &split_q);
            super::restore_turns(all_ex_restored.as_mut_slice(), lim_ex.as_slice(), &split_ex);
            assert_eq!(all_q_restored.active, all_ex_restored.active);
            assert_eq!(all_q_restored.other, all_ex_restored.other);
            assert_eq!(all_q.all_directed, all_ex.all_directed);
            for (blk, (&dir, &sp)) in all_q.all_directed.iter().zip(&split_q).enumerate().take(nb) {
                if dir != 0 && sp != 0 {
                    saw_all_directed = true;
                    let mut m = sp;
                    while m != 0 {
                        let k = m.trailing_zeros() as usize;
                        m &= m - 1;
                        if ((dir >> (k >> 4)) & 1) == 0 {
                            continue;
                        }
                        let idx = blk * 64 + k;
                        assert!(
                            (all_q.active[idx] | all_q.as_slice().other[idx]) < 0,
                            "separated lane must be directed"
                        );
                        assert_eq!(
                            all_q.active_q[idx],
                            super::pack_active_q(all_q.active[idx]),
                            "all.active_q out of sync at blk={blk} k={k} frame={frame}"
                        );
                    }
                }
            }
            older.copy_from_slice(&before);
            before.copy_from_slice(&now);
        }
        assert!(
            saw_all_directed,
            "expected all.extrema.all_directed to promote on split blocks"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_wrap,
        reason = "verifies 8-wide i16 split masks (cont_rise, cont_fall, rev) and DIR_NONE ext_q16 soundness"
    )]
    fn wave200_turn_mask_split_and_ext_q_sound_and_disjoint() {
        const CD: u32 = LUMINANCE_UNITS_PER_CD_M2;
        const STEP: u32 = 20 * CD;
        const CUTOFF: u32 = 160 * CD;
        const MAX_SDR: u32 = 255 * CD - 1;

        let to_q = |v: u32| -> i16 {
            let mut dst = [0_i16; 1];
            crate::pattern::quantize_row(&[v], &mut dst);
            dst[0]
        };

        let mut seed = 0x2000_face_b00c_cafe_u64;
        let mut next = || -> u32 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 32) as u32
        };

        let boundary_lums = [
            0,
            1,
            510,
            511,
            512,
            513,
            1023,
            1024,
            STEP - 512,
            STEP - 1,
            STEP,
            STEP + 1,
            CUTOFF - 512,
            CUTOFF - 1,
            CUTOFF,
            CUTOFF + 1,
            CUTOFF + 511,
            CUTOFF + 512,
            MAX_SDR - 512,
            MAX_SDR - 1,
            MAX_SDR,
        ];

        // 1. Exhaustive DIR_NONE boundary soundness: whenever ext_q skips (rev == false), lo <= v < hi!
        for &lo in &boundary_lums {
            for &hi in &boundary_lums {
                if hi < lo {
                    continue;
                }
                let (aq, oq) = super::pack_extrema_q(lo as i32, hi as i32);
                assert!((aq | oq) >= 0, "DIR_NONE must keep sign bits clear");
                for &v in &boundary_lums {
                    let qv = to_q(v);
                    for (cr, cf, rev) in [
                        super::turn_mask_ext_q_split_one::<false>(aq, oq, qv),
                        super::turn_mask_ext_q_split_one::<true>(aq, oq, qv),
                    ] {
                        assert!(!cr && !cf, "DIR_NONE must never classify as continuation");
                        if !rev {
                            assert!(
                                v >= lo && v < hi,
                                "DIR_NONE false skip: lo={lo} hi={hi} v={v} aq={aq} oq={oq}"
                            );
                        }
                    }
                }
            }
        }

        // 2. Randomized 16-pixel mixed quarters: SIMD vs scalar + strict continuation proofs.
        for trial in 0_usize..2_000 {
            let mut act = [0_i32; 16];
            let mut oth = [0_i32; 16];
            let mut act_q = [0_i16; 16];
            let mut oth_q = [0_i16; 16];
            let mut now = [0_u32; 16];
            let mut now_q = [0_i16; 16];
            for i in 0..16 {
                let kind = next() % 3;
                let a_val = if trial < 400 {
                    boundary_lums[(next() as usize) % boundary_lums.len()]
                } else {
                    next() % (MAX_SDR + 1)
                };
                let b_val = if trial < 400 {
                    boundary_lums[(next() as usize) % boundary_lums.len()]
                } else {
                    next() % (MAX_SDR + 1)
                };
                let lo = a_val.min(b_val);
                let hi = a_val.max(b_val);
                match kind {
                    0 => {
                        act[i] = lo as i32;
                        oth[i] = hi as i32;
                    }
                    1 => {
                        act[i] = (hi as i32) | i32::MIN;
                        oth[i] = lo as i32;
                    }
                    _ => {
                        act[i] = lo as i32;
                        oth[i] = (hi as i32) | i32::MIN;
                    }
                }
                let (pa, po) = super::pack_extrema_q(act[i], oth[i]);
                act_q[i] = pa;
                oth_q[i] = po;
                let v = if trial < 400 {
                    boundary_lums[(next() as usize) % boundary_lums.len()]
                } else {
                    match next() % 4 {
                        0 => lo.saturating_add(next() % (hi - lo + 1)),
                        1 => hi.saturating_add(next() % 2048).min(MAX_SDR),
                        2 => lo.saturating_sub(next() % 2048),
                        _ => next() % (MAX_SDR + 1),
                    }
                };
                now[i] = v;
                now_q[i] = to_q(v);
            }
            let (cr0, cf0, rv0) = super::turn_mask_ext_q16_split::<false>(&act_q, &oth_q, &now_q);
            let (cr1, cf1, rv1) = super::turn_mask_ext_q16_split::<true>(&act_q, &oth_q, &now_q);
            assert_eq!(cr0 & cf0, 0);
            assert_eq!((cr0 | cf0) & rv0, 0);
            assert_eq!(cr1 & cf1, 0);
            assert_eq!((cr1 | cf1) & rv1, 0);
            for i in 0..16 {
                let bit = 1_u16 << i;
                let s0 = super::turn_mask_ext_q_split_one::<false>(act_q[i], oth_q[i], now_q[i]);
                let s1 = super::turn_mask_ext_q_split_one::<true>(act_q[i], oth_q[i], now_q[i]);
                assert_eq!(((cr0 & bit) != 0, (cf0 & bit) != 0, (rv0 & bit) != 0), s0);
                assert_eq!(((cr1 & bit) != 0, (cf1 & bit) != 0, (rv1 & bit) != 0), s1);
                if s0.0 {
                    assert!(act[i] < 0, "cont_rise requires DIR_RISING");
                    let hi = (act[i] & i32::MAX).cast_unsigned();
                    assert!(now[i] > hi, "cont_rise must prove v > hi");
                }
                if s0.1 {
                    assert!(act[i] >= 0 && oth[i] < 0, "cont_fall requires DIR_FALLING");
                    let lo = act[i].cast_unsigned();
                    assert!(now[i] < lo, "cont_fall must prove v < lo");
                }
                if (act[i] | oth[i]) >= 0 && !s0.2 {
                    let lo = act[i].cast_unsigned();
                    let hi = oth[i].cast_unsigned();
                    assert!(now[i] >= lo && now[i] < hi);
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "150-frame fuzz of mixed quarters, need_gradual, BELOW_CUTOFF, and restore_turns vs scalar reference"
    )]
    fn wave200_mixed_quarters_need_gradual_and_restore_turns_parity() {
        use crate::rule_set::{Comparison, StrengthLimit};

        const CD: u32 = LUMINANCE_UNITS_PER_CD_M2;
        const CUTOFF: u32 = 160 * CD;
        let rules = [Some(160), None].map(|limit| CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: limit,
            bright_state_contrast: None,
        });
        let trace_rule = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: Some(crate::rule_set::MichelsonContrast {
                numerator: 1,
                denominator: 17,
                comparison: Comparison::OrMore,
            }),
        };
        let strength = Some(StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        });

        let mut seed = 0x0200_d00d_beef_7777_u64;
        let mut next = || -> u32 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 32) as u32
        };

        for &below_cutoff in &[false, true] {
            let n = 192_usize; // 3 full 64-pixel blocks = 12 quarters
            let nb = n / 64;
            let max_v = if below_cutoff { CUTOFF - 1 } else { 254 * CD };

            // Initialize frame 0 so scalar Extrema and ExtremaVec start identically.
            let mut init_frame = vec![0_u32; n];
            for (i, slot) in init_frame.iter_mut().enumerate() {
                *slot = if i % 64 == 17 {
                    // Quarter 1 has a static pixel near 50 cd/m^2 that stays DIR_NONE!
                    50 * CD
                } else {
                    (next() % (max_v / CD + 1)) * CD + (next() & 0x3FF)
                };
            }
            let mut ref_lim = vec![Extrema::default(); n];
            let mut ref_all = vec![Extrema::default(); n];
            let mut lim_q = super::ExtremaVec::default();
            let mut all_q = super::ExtremaVec::default();
            let mut short_q = super::ExtremaVec::default();
            let mut short_ng = super::ExtremaVec::default();
            lim_q.resize(n);
            all_q.resize(n);
            short_q.resize(n);
            short_ng.resize(n);
            let mut dummy_tr = vec![None; n];
            super::detect_extrema_band_sparse(
                lim_q.as_mut_slice(),
                &mut dummy_tr,
                None,
                None,
                &init_frame,
                rules[0],
                false,
            );
            super::detect_extrema_band_sparse(
                all_q.as_mut_slice(),
                &mut dummy_tr,
                None,
                None,
                &init_frame,
                rules[1],
                false,
            );
            super::detect_extrema_band_sparse(
                short_q.as_mut_slice(),
                &mut dummy_tr,
                None,
                None,
                &init_frame,
                rules[0],
                false,
            );
            short_ng.clone_from(&short_q);
            for i in 0..n {
                ref_lim[i].advance(None, init_frame[i], rules[0]);
                ref_all[i].advance(None, init_frame[i], rules[1]);
            }

            let mut older = init_frame.clone();
            let mut before = init_frame;
            let mut now = vec![0_u32; n];
            let mut now_q = vec![0_i16; n];
            let mut split_q = vec![0_u64; nb];
            let mut saw_partial_quarter = false;
            let mut saw_full_block = false;

            for frame in 1_usize..=150 {
                let mut changed = vec![0_u64; nb];
                for i in 0..n {
                    let q = (i % 64) / 16;
                    let r = next();
                    // Keep pixel 17 of each block wiggling within 5 cd/m^2 (stays DIR_NONE),
                    // let quarters 0 and 2 swing widely (promote to directed early),
                    // and quarter 3 promote later — exercising mixed quarter masks!
                    now[i] = if i % 64 == 17 {
                        50 * CD + (r % (5 * CD))
                    } else if q == 3 && frame < 40 {
                        80 * CD + (r % (8 * CD))
                    } else if r % 6 == 0 {
                        before[i]
                    } else if r % 5 == 0 {
                        // Small step around 512-unit quantization boundary.
                        before[i]
                            .saturating_add(r % 1024)
                            .saturating_sub(512)
                            .min(max_v)
                    } else {
                        let base = match r % 8 {
                            0 => 0,
                            1 => 20 * CD,
                            2 => 60 * CD,
                            3 => 120 * CD,
                            4 => CUTOFF - 1,
                            5 => {
                                if below_cutoff {
                                    140 * CD
                                } else {
                                    CUTOFF
                                }
                            }
                            6 => {
                                if below_cutoff {
                                    155 * CD
                                } else {
                                    185 * CD
                                }
                            }
                            _ => {
                                if below_cutoff {
                                    100 * CD
                                } else {
                                    230 * CD
                                }
                            }
                        };
                        base.saturating_add(r & 0x3FF).min(max_v)
                    };
                    // Also inject occasional false changed bits (now == before) like RGB->same Y!
                    if now[i] != before[i] || r % 31 == 0 {
                        changed[i >> 6] |= 1_u64 << (i & 63);
                    }
                }
                crate::pattern::quantize_row(&now, &mut now_q);

                // Periodic restore_turns test (every 29 frames): restore both hydrated and unhydrated!
                let first_flag = if frame == 1 || frame % 29 == 0 {
                    if frame > 1 {
                        // Test restore_turns directly on hydrated `as_mut_slice_q()`.
                        super::restore_turns(all_q.as_mut_slice_q(), lim_q.as_slice(), &split_q);
                        let oth_all = all_q.as_slice().other;
                        let oq_all = &all_q.other_q[super::EXTREMA_Q_PAD..];
                        for i in 0..n {
                            let st = Extrema::from_soa(all_q.active[i], oth_all[i]);
                            assert_eq!(
                                st.0, ref_all[i].0,
                                "restore_turns state mismatch f={frame} i={i}"
                            );
                            let (pa, po) = super::pack_extrema_q(all_q.active[i], oth_all[i]);
                            assert_eq!(all_q.active_q[i], pa);
                            assert_eq!(oq_all[i], po);
                        }
                    }
                    true
                } else {
                    false
                };

                let (mut lr, mut lf, mut ar, mut af, mut lg) = (
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                );
                let (mut jar, mut jaf, mut jcr, mut jcf, mut tr, mut tf) = (
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                );
                let mut ao = vec![0_u32; n];
                let mut lo = vec![0_u32; n];
                let mut jao = vec![0_u32; n];
                let mut tro = vec![0_u32; n];
                let mut st_t = vec![0_u64; nb];
                let mut st_j = vec![0_u64; nb];

                let jo = (frame >= 2).then_some(older.as_slice());
                let res = super::detect_turns_and_joint_bits(
                    [
                        super::TurningBandBits {
                            extrema: lim_q.as_mut_slice_q(),
                            rise: &mut lr,
                            fall: &mut lf,
                            origins: Some(&mut lo),
                        },
                        super::TurningBandBits {
                            extrema: all_q.as_mut_slice_q(),
                            rise: &mut ar,
                            fall: &mut af,
                            origins: Some(&mut ao),
                        },
                    ],
                    &mut split_q,
                    first_flag,
                    &before,
                    &now,
                    Some(&now_q),
                    jo,
                    &changed,
                    Some(&mut lg),
                    &mut jar,
                    &mut jaf,
                    Some(&mut jao),
                    &mut jcr,
                    &mut jcf,
                    &mut tr,
                    &mut tf,
                    Some(&mut tro),
                    strength,
                    Some(&mut st_t),
                    strength,
                    Some(&mut st_j),
                    [false, false],
                    below_cutoff,
                );

                let (mut slr, mut slf, mut ssr, mut ssf) = (
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                );
                let (mut slr_ng, mut slf_ng, mut ssr_ng, mut ssf_ng) = (
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                    vec![0_u64; nb],
                );
                let past = if frame >= 2 { &older } else { &before };
                let s_res = super::detect_short_turns_bits(
                    short_q.as_mut_slice_q(),
                    [&mut slr, &mut ssr],
                    [&mut slf, &mut ssf],
                    past,
                    &before,
                    &now,
                    Some(&now_q),
                    Some(&changed),
                    below_cutoff,
                    true,
                );
                let s_ng = super::detect_short_turns_bits(
                    short_ng.as_mut_slice_q(),
                    [&mut slr_ng, &mut ssr_ng],
                    [&mut slf_ng, &mut ssf_ng],
                    past,
                    &before,
                    &now,
                    Some(&now_q),
                    Some(&changed),
                    below_cutoff,
                    false,
                );
                // `need_gradual = false` must produce bit-identical masks, state, present, and recent!
                assert_eq!((s_ng.0, s_ng.2), (s_res.0, s_res.2));
                assert!(!s_ng.1, "need_gradual=false should return gradual=false");
                assert_eq!(slr_ng, slr);
                assert_eq!(slf_ng, slf);
                assert_eq!(ssr_ng, ssr);
                assert_eq!(ssf_ng, ssf);
                assert_eq!(short_ng.active, short_q.active);
                assert_eq!(short_ng.other, short_q.other);

                // Verify EVERY pixel against scalar reference Extrema::advance & measured_at!
                let mut exp_tcut = (false, false);
                let mut exp_tall = (false, false);
                let mut exp_short_recent = false;
                let earlier_vec: Vec<&[u32]> = if frame >= 2 {
                    vec![&before, &older]
                } else {
                    vec![&before]
                };
                for i in 0..n {
                    let blk = i >> 6;
                    let bit = 1_u64 << (i & 63);
                    let d_lim = ref_lim[i].advance(Some(before[i]), now[i], rules[0]);
                    let d_all = ref_all[i].advance(Some(before[i]), now[i], rules[1]);
                    let got_lim = match ((lr[blk] & bit) != 0, (lf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both rise and fall set"),
                    };
                    let got_all = match ((ar[blk] & bit) != 0, (af[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both rise and fall set"),
                    };
                    assert_eq!(
                        got_lim, d_lim,
                        "lim dir mismatch below={below_cutoff} f={frame} i={i}"
                    );
                    assert_eq!(
                        got_all, d_all,
                        "all dir mismatch below={below_cutoff} f={frame} i={i}"
                    );
                    if let Some(dl) = d_lim {
                        exp_tcut.0 = true;
                        let g = ref_lim[i].origin() != before[i];
                        exp_tcut.1 |= g;
                        assert_eq!(lo[i], ref_lim[i].origin());
                        assert_eq!((lg[blk] & bit) != 0, g);
                        let got_sl = match ((slr[blk] & bit) != 0, (slf[blk] & bit) != 0) {
                            (true, false) => Some(super::Direction::Rising),
                            (false, true) => Some(super::Direction::Falling),
                            (false, false) => None,
                            (true, true) => panic!("both short-long bits set"),
                        };
                        assert_eq!(got_sl, Some(dl));
                    } else {
                        assert_eq!((slr[blk] | slf[blk]) & bit, 0);
                    }
                    if d_all.is_some() {
                        exp_tall.0 = true;
                        exp_tall.1 |= ref_all[i].origin() != before[i];
                        assert_eq!(ao[i], ref_all[i].origin());
                    }
                    let m_jall = super::measured_at(now[i], i, &earlier_vec, rules[1]);
                    let m_jcut = super::measured_at(now[i], i, &earlier_vec, rules[0]);
                    let m_trace = super::measured_at(now[i], i, &earlier_vec, trace_rule);
                    let got_jall = match ((jar[blk] & bit) != 0, (jaf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both jall bits set"),
                    };
                    let got_jcut = match ((jcr[blk] & bit) != 0, (jcf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both jcut bits set"),
                    };
                    let got_tr = match ((tr[blk] & bit) != 0, (tf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both trace bits set"),
                    };
                    let got_ss = match ((ssr[blk] & bit) != 0, (ssf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both short bits set"),
                    };
                    assert_eq!(got_jall, m_jall.map(|m| m.direction));
                    assert_eq!(got_jcut, m_jcut.map(|m| m.direction));
                    assert_eq!(got_tr, m_trace.map(|m| m.direction));
                    assert_eq!(got_ss, m_jcut.map(|m| m.direction));
                    if let Some(mj) = m_jall {
                        assert_eq!(jao[i], mj.origin);
                    }
                    if let Some(mt) = m_trace {
                        assert_eq!(tro[i], mt.origin);
                    }
                    exp_short_recent |= m_jcut.is_some();

                    let lim_st = Extrema::from_soa(lim_q.active[i], lim_q.as_slice().other[i]);
                    assert_eq!(lim_st.0, ref_lim[i].0);
                    let short_st =
                        Extrema::from_soa(short_q.active[i], short_q.as_slice().other[i]);
                    assert_eq!(short_st.0, ref_lim[i].0);
                }
                assert_eq!(res.found_tcut, exp_tcut);
                assert_eq!(res.found_tall, exp_tall);
                assert_eq!(s_res, (exp_tcut.0, exp_tcut.1, exp_short_recent));

                for &d in &lim_q.all_directed[..nb] {
                    if d != 0 && d != super::ALL_QUARTERS_DIRECTED {
                        saw_partial_quarter = true;
                    }
                    if d == super::ALL_QUARTERS_DIRECTED {
                        saw_full_block = true;
                    }
                }
                older.copy_from_slice(&before);
                before.copy_from_slice(&now);
            }
            assert!(
                saw_partial_quarter,
                "expected partial per-quarter all_directed bitmask (below_cutoff={below_cutoff})"
            );
            assert!(
                !saw_full_block,
                "pixel 17 stayed DIR_NONE so quarter 1 must never promote (below_cutoff={below_cutoff})"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end differential parity test covering directed continuations and dense reversals"
    )]
    fn vectorized_directed_continuations_and_dense_reversals_match_scalar() {
        use crate::rule_set::{Comparison, StrengthLimit};
        const CD: u32 = LUMINANCE_UNITS_PER_CD_M2;
        let rules = [Some(160), None].map(|limit| CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: limit,
            bright_state_contrast: None,
        });
        let trace_rule = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: Some(crate::rule_set::MichelsonContrast {
                numerator: 1,
                denominator: 17,
                comparison: Comparison::OrMore,
            }),
        };
        let strength = Some(StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        });
        let n = 128;
        let nb = n / 64;
        let mut seed = 0x51A7_9E37_4B1D_C209_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for below_cutoff in [true, false] {
            let max_cd = if below_cutoff { 155 } else { 245 };
            let mut older = vec![10 * CD; n];
            let mut before = vec![60 * CD; n];
            let mut ref_lim = vec![Extrema::default(); n];
            let mut ref_all = vec![Extrema::default(); n];
            let mut lim_q = super::ExtremaVec::default();
            let mut all_q = super::ExtremaVec::default();
            let mut short_q = super::ExtremaVec::default();
            let mut short_aos = super::ExtremaVec::default();
            lim_q.resize(n);
            all_q.resize(n);
            short_q.resize(n);
            short_aos.resize(n);
            let mut dummy_tr = vec![None; n];
            super::detect_extrema_band_sparse(
                lim_q.as_mut_slice(),
                &mut dummy_tr,
                None,
                None,
                &older,
                rules[0],
                false,
            );
            super::detect_extrema_band_sparse(
                all_q.as_mut_slice(),
                &mut dummy_tr,
                None,
                None,
                &older,
                rules[1],
                false,
            );
            super::detect_extrema_band_sparse(
                short_q.as_mut_slice(),
                &mut dummy_tr,
                None,
                None,
                &older,
                rules[0],
                false,
            );
            super::detect_extrema_band_sparse(
                short_aos.as_mut_slice(),
                &mut dummy_tr,
                None,
                None,
                &older,
                rules[0],
                false,
            );
            for i in 0..n {
                let _ = ref_lim[i].advance(None, older[i], rules[0]);
                let _ = ref_all[i].advance(None, older[i], rules[1]);
                let _ = ref_lim[i].advance(Some(older[i]), before[i], rules[0]);
                let _ = ref_all[i].advance(Some(older[i]), before[i], rules[1]);
            }
            let mut split = vec![0_u64; nb];
            let mut init_q = vec![0_i16; n];
            crate::pattern::quantize_row(&before, &mut init_q);
            let full_mask = vec![u64::MAX; nb];
            let (mut r0, mut f0, mut r1, mut f1) = (
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
            );
            let (mut jar, mut jaf, mut jcr, mut jcf, mut tr, mut tf) = (
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
            );
            let (mut slr, mut slf, mut ssr, mut ssf) = (
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
                vec![0_u64; nb],
            );
            let mut aos_l = vec![None; n];
            let mut aos_s = vec![None; n];
            let _ = super::detect_turns_and_joint_bits(
                [
                    super::TurningBandBits {
                        extrema: lim_q.as_mut_slice_q(),
                        rise: &mut r0,
                        fall: &mut f0,
                        origins: None,
                    },
                    super::TurningBandBits {
                        extrema: all_q.as_mut_slice_q(),
                        rise: &mut r1,
                        fall: &mut f1,
                        origins: None,
                    },
                ],
                &mut split,
                false,
                &older,
                &before,
                Some(&init_q),
                None,
                &full_mask,
                None,
                &mut jar,
                &mut jaf,
                None,
                &mut jcr,
                &mut jcf,
                &mut tr,
                &mut tf,
                None,
                strength,
                None,
                strength,
                None,
                [false, false],
                below_cutoff,
            );
            let _ = super::detect_short_turns_bits(
                short_q.as_mut_slice_q(),
                [&mut slr, &mut ssr],
                [&mut slf, &mut ssf],
                &older,
                &older,
                &before,
                Some(&init_q),
                Some(&full_mask),
                below_cutoff,
                true,
            );
            let _ = super::detect_short_turns(
                short_aos.as_mut_slice(),
                [&mut aos_l, &mut aos_s],
                [true, true],
                &older,
                &older,
                &before,
                Some(&full_mask),
                None,
            );
            assert!(
                lim_q
                    .all_directed
                    .iter()
                    .all(|&d| d == super::ALL_QUARTERS_DIRECTED),
                "all quarters should be directed"
            );

            // Exercise full-quarter rising, full-quarter falling, return-to-extreme (v == ref_v),
            // small hovering no-ops (0 < diff < 20), and dense partial quarters (>= 5 and < 5).
            for frame in 0..24_usize {
                let mut now = vec![0_u32; n];
                for i in 0..n {
                    let cur_hi = (ref_lim[i].0 & 0x3FFF_FFFF) as u32;
                    now[i] = match frame % 6 {
                        0 => (before[i] + 3 * CD).min(max_cd * CD), // full-quarter rising
                        1 => cur_hi.saturating_sub(2 * CD),         // hovering no-op
                        2 => cur_hi,                                // exact return to extreme
                        3 => before[i].saturating_sub(25 * CD),     // reversal + falling
                        4 => before[i].saturating_sub(3 * CD),      // full-quarter falling
                        _ => {
                            // Mixed partial quarters: >=5 continuations, hovering, and reversals.
                            if (i % 16) < 7 {
                                (before[i] + (1 + (next() % 25) as u32) * CD).min(max_cd * CD)
                            } else if (i % 16) < 12 {
                                cur_hi
                            } else {
                                u32::try_from(next() % u64::from(max_cd + 1)).expect("fits u32")
                                    * CD
                            }
                        }
                    };
                }
                let mut now_q = vec![0_i16; n];
                crate::pattern::quantize_row(&now, &mut now_q);
                let mut lgrad = vec![0_u64; nb];
                let mut jao = vec![0_u32; n];
                let mut st_t = vec![0_u64; nb];
                let mut st_j = vec![0_u64; nb];
                r0.fill(0);
                f0.fill(0);
                r1.fill(0);
                f1.fill(0);
                jar.fill(0);
                jaf.fill(0);
                jcr.fill(0);
                jcf.fill(0);
                tr.fill(0);
                tf.fill(0);
                slr.fill(0);
                slf.fill(0);
                ssr.fill(0);
                ssf.fill(0);
                let use_older = frame % 2 == 1;
                let res = super::detect_turns_and_joint_bits(
                    [
                        super::TurningBandBits {
                            extrema: lim_q.as_mut_slice_q(),
                            rise: &mut r0,
                            fall: &mut f0,
                            origins: None,
                        },
                        super::TurningBandBits {
                            extrema: all_q.as_mut_slice_q(),
                            rise: &mut r1,
                            fall: &mut f1,
                            origins: None,
                        },
                    ],
                    &mut split,
                    false,
                    &before,
                    &now,
                    Some(&now_q),
                    use_older.then_some(&older[..]),
                    &full_mask,
                    Some(&mut lgrad),
                    &mut jar,
                    &mut jaf,
                    Some(&mut jao),
                    &mut jcr,
                    &mut jcf,
                    &mut tr,
                    &mut tf,
                    None,
                    strength,
                    Some(&mut st_t),
                    strength,
                    Some(&mut st_j),
                    [false, false],
                    below_cutoff,
                );
                let s_res = super::detect_short_turns_bits(
                    short_q.as_mut_slice_q(),
                    [&mut slr, &mut ssr],
                    [&mut slf, &mut ssf],
                    &older,
                    &before,
                    &now,
                    Some(&now_q),
                    Some(&full_mask),
                    below_cutoff,
                    true,
                );
                let mut aos_long_masks = vec![0_u64; nb];
                let mut aos_short_masks = vec![0_u64; nb];
                let aos_res = super::detect_short_turns(
                    short_aos.as_mut_slice(),
                    [&mut aos_l, &mut aos_s],
                    [true, true],
                    &older,
                    &before,
                    &now,
                    Some(&full_mask),
                    Some([&mut aos_long_masks, &mut aos_short_masks]),
                );
                let earlier_vec: Vec<&[u32]> = if use_older {
                    vec![&before[..], &older[..]]
                } else {
                    vec![&before[..]]
                };
                let short_earlier: [&[u32]; 2] = [&before[..], &older[..]];
                for i in 0..n {
                    let blk = i / 64;
                    let bit = 1_u64 << (i % 64);
                    let exp_l = ref_lim[i].advance(Some(before[i]), now[i], rules[0]);
                    let exp_a = ref_all[i].advance(Some(before[i]), now[i], rules[1]);
                    let got_tcut = match ((r0[blk] & bit) != 0, (f0[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both tcut bits"),
                    };
                    let got_tall = match ((r1[blk] & bit) != 0, (f1[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both tall bits"),
                    };
                    assert_eq!(got_tcut, exp_l, "tcut frame={frame} i={i}");
                    assert_eq!(got_tall, exp_a, "tall frame={frame} i={i}");
                    assert_eq!(aos_l[i], exp_l, "aos_l frame={frame} i={i}");
                    let got_short_long = match ((slr[blk] & bit) != 0, (slf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both short long bits"),
                    };
                    assert_eq!(got_short_long, exp_l, "sl frame={frame} i={i}");
                    let m_jall = super::measured_at(now[i], i, &earlier_vec, rules[1]);
                    let m_jcut = super::measured_at(now[i], i, &earlier_vec, rules[0]);
                    let m_trace = super::measured_at(now[i], i, &earlier_vec, trace_rule);
                    let m_short = super::measured_at(now[i], i, &short_earlier, rules[0]);
                    let got_joint_all = match ((jar[blk] & bit) != 0, (jaf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both ja bits"),
                    };
                    let got_joint_cut = match ((jcr[blk] & bit) != 0, (jcf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both jc bits"),
                    };
                    let got_trace = match ((tr[blk] & bit) != 0, (tf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both tr bits"),
                    };
                    let got_short_sub = match ((ssr[blk] & bit) != 0, (ssf[blk] & bit) != 0) {
                        (true, false) => Some(super::Direction::Rising),
                        (false, true) => Some(super::Direction::Falling),
                        (false, false) => None,
                        (true, true) => panic!("both ss bits"),
                    };
                    assert_eq!(
                        got_joint_all,
                        m_jall.map(|m| m.direction),
                        "ja frame={frame} i={i}"
                    );
                    assert_eq!(
                        got_joint_cut,
                        m_jcut.map(|m| m.direction),
                        "jc frame={frame} i={i}"
                    );
                    assert_eq!(
                        got_trace,
                        m_trace.map(|m| m.direction),
                        "tr frame={frame} i={i}"
                    );
                    assert_eq!(
                        got_short_sub,
                        m_short.map(|m| m.direction),
                        "ss frame={frame} i={i}"
                    );
                    assert_eq!(
                        aos_s[i],
                        m_short.map(|m| m.direction),
                        "aos_s frame={frame} i={i}"
                    );
                    assert_eq!(
                        (st_t[blk] & bit) != 0,
                        exp_a.is_some() && now[i].abs_diff(ref_all[i].origin()) > 40 * CD,
                        "st_t frame={frame} i={i}"
                    );
                    assert_eq!(
                        (st_j[blk] & bit) != 0,
                        m_jall.is_some_and(|m| now[i].abs_diff(m.origin) > 40 * CD),
                        "st_j frame={frame} i={i}"
                    );
                    assert_eq!(
                        (lgrad[blk] & bit) != 0,
                        exp_l.is_some() && ref_lim[i].origin() != before[i],
                        "lgrad frame={frame} i={i}"
                    );
                    if let Some(mj) = m_jall {
                        assert_eq!(jao[i], mj.origin, "jao frame={frame} i={i}");
                    }
                }
                assert_eq!(s_res, aos_res, "short_bits vs short_aos frame={frame}");
                assert_eq!(res.tall_differs_from_tcut, r0 != r1 || f0 != f1);
                older.copy_from_slice(&before);
                before.copy_from_slice(&now);
            }
        }
    }

    #[test]
    fn long_lookback_and_uniform_fast_paths_match_measured_at() {
        use super::{FastCritical, detect, detect_with_sparse_origins, measured_at};
        use crate::rule_set::{
            Comparison, MichelsonContrast, OFCOM_ANNEX_1, TRACE_2024, WCAG_2_3_1,
        };

        let rules = [
            WCAG_2_3_1.luminance_flash.critical_difference,
            OFCOM_ANNEX_1.luminance_flash.critical_difference,
            TRACE_2024.luminance_flash.critical_difference,
            // Synthetic non-monotonic rule: bright contrast is looser than absolute change at cutoff.
            CriticalDifference {
                least_change_cd_m2: 100,
                darker_state_below_cd_m2: Some(160),
                bright_state_contrast: Some(MichelsonContrast {
                    numerator: 1,
                    denominator: 17,
                    comparison: Comparison::OrMore,
                }),
            },
            // The two extreme limits: only black against light reaches the first, and any change
            // the second.
            CriticalDifference {
                least_change_cd_m2: 1,
                darker_state_below_cd_m2: Some(0),
                bright_state_contrast: Some(MichelsonContrast {
                    numerator: 1,
                    denominator: 1,
                    comparison: Comparison::OrMore,
                }),
            },
            CriticalDifference {
                least_change_cd_m2: 0,
                darker_state_below_cd_m2: None,
                bright_state_contrast: None,
            },
        ];
        assert!(FastCritical::new(rules[0]).is_monotonic_dark());
        assert!(FastCritical::new(rules[1]).is_monotonic_dark());
        assert!(FastCritical::new(rules[2]).is_monotonic_dark());
        assert!(!FastCritical::new(rules[3]).is_monotonic_dark());

        let n = 131_usize;
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        for &critical in &rules {
            // 1) Mixed non-uniform planes across 5 lookback frames.
            let mut planes = vec![vec![0_u32; n]; 6];
            let mut seed = 0x1234_5678_9ABC_DEF0_u64;
            for plane in &mut planes {
                for (i, slot) in plane.iter_mut().enumerate() {
                    if (64..128).contains(&i) {
                        *slot = 100 * cd; // unchanged 64-pixel block
                    } else {
                        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                        *slot = ((seed >> 48) as u32 % 400) * cd;
                    }
                }
            }
            let now = &planes[0];
            let earlier_refs: Vec<&[u32]> = planes[1..].iter().map(Vec::as_slice).collect();
            let mut tr_fast = vec![None; n];
            let mut tr_org = vec![None; n];
            let mut org_fast = vec![u32::MAX; n];
            let any_fast = detect(now, &earlier_refs, critical, &mut tr_fast);
            let any_org = detect_with_sparse_origins(
                now,
                &earlier_refs,
                critical,
                &mut tr_org,
                &mut org_fast,
            );
            let mut exp_any = false;
            for i in 0..n {
                let exp = measured_at(now[i], i, &earlier_refs, critical);
                exp_any |= exp.is_some();
                assert_eq!(tr_fast[i], exp.map(|m| m.direction));
                assert_eq!(tr_org[i], exp.map(|m| m.direction));
                if let Some(m) = exp {
                    assert_eq!(org_fast[i], m.origin);
                }
            }
            assert_eq!(any_fast, exp_any);
            assert_eq!(any_org, exp_any);

            // 2) Uniform bands across 5 lookback frames + uniform extrema band.
            let u_planes: Vec<Vec<u32>> = [250, 0, 180, 150, 20, 0]
                .into_iter()
                .map(|v| vec![v * cd; n])
                .collect();
            let u_now = &u_planes[0];
            let u_earlier: Vec<&[u32]> = u_planes[1..].iter().map(Vec::as_slice).collect();
            let any_u = detect(u_now, &u_earlier, critical, &mut tr_fast);
            let any_uo =
                detect_with_sparse_origins(u_now, &u_earlier, critical, &mut tr_org, &mut org_fast);
            let exp = measured_at(u_now[0], 0, &u_earlier, critical);
            assert_eq!(any_u, exp.is_some());
            assert_eq!(any_uo, exp.is_some());
            assert!(tr_fast.iter().all(|&t| t == exp.map(|m| m.direction)));
            assert!(tr_org.iter().all(|&t| t == exp.map(|m| m.direction)));
            if let Some(m) = exp {
                assert!(org_fast.iter().all(|&o| o == m.origin));
            }
        }
    }
}
