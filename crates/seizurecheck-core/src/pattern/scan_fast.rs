//! Exact `u32` fast row-major pattern pre-scanner with 16-byte `FastEdge`
//! (carrying `(cur, prev)` for zero-load sharp-edge refinement), 32-byte `HotLane`
//! + out-of-line `PeerLane`, and dark-watch wake bits eliminating sentinel thrashing.

use super::band::{Band, CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use super::scan::{ChainLimits, Direction, LEAST_PAIRS, SHORTEST_PERIOD_STEPS, within};
use crate::bands::BAND_ROWS;

const RISING_BIT: u32 = 0x8000_0000;
const REFINED_BIT: u32 = 0x4000_0000;
const AT_MASK: u32 = 0x3FFF_FFFF;
const REGULARITY_TOLERANCE: (usize, usize) = (3, 8);

/// 16-byte exact `u32` edge record (same size as `Edge`) that stores `cur` and `prev`
/// directly from registers during scanning so sharp-edge refinement needs zero `plane` loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FastEdge {
    at_and_rising: u32,
    extreme: u32,
    cur: u32,
    prev: u32,
}

impl FastEdge {
    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    const fn sentinel_start() -> Self {
        Self {
            at_and_rising: REFINED_BIT,
            extreme: 0,
            cur: 0,
            prev: 0,
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    const fn new(at: usize, rising: bool, cur: u32, prev: u32) -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "scan line length fits well within 30 bits"
        )]
        let at_u32 = (at as u32) & AT_MASK;
        Self {
            at_and_rising: at_u32 | if rising { RISING_BIT } else { 0 },
            extreme: 0,
            cur,
            prev,
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    pub(super) const fn sentinel_start_pub() -> Self {
        Self::sentinel_start()
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    pub(super) const fn new_pub(at: usize, rising: bool, cur: u32, prev: u32) -> Self {
        Self::new(at, rising, cur, prev)
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    pub(super) fn set_extreme_pub(&mut self, extreme: u32) {
        self.extreme = extreme;
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    pub(super) const fn at(self) -> usize {
        (self.at_and_rising & AT_MASK) as usize
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    pub(super) const fn rising(self) -> bool {
        (self.at_and_rising & RISING_BIT) != 0
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    const fn is_refined(self) -> bool {
        (self.at_and_rising & REFINED_BIT) != 0
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    fn mark_refined(&mut self) {
        self.at_and_rising |= REFINED_BIT;
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    fn set_at_refined(&mut self, at: usize) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "scan line length fits well within 30 bits"
        )]
        let at_u32 = (at as u32) & AT_MASK;
        self.at_and_rising = (self.at_and_rising & RISING_BIT) | REFINED_BIT | at_u32;
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tiny edge accessor")]
    fn set_rising(&mut self, rising: bool) {
        self.at_and_rising =
            (self.at_and_rising & !RISING_BIT) | if rising { RISING_BIT } else { 0 };
    }
}

#[derive(Clone, Copy)]
pub(super) struct FastLaneLimits {
    pub(super) change: i32,
    pub(super) dark: i32,
    pub(super) peer: i32,
    peer_plus_change: i32,
}

impl FastLaneLimits {
    pub(super) fn new(change: u32, dark: u32, peer: u32) -> Self {
        let change_i = change.cast_signed();
        let dark_i = dark.min(i32::MAX as u32).cast_signed();
        let peer_i = peer.min(i32::MAX as u32).cast_signed();
        Self {
            change: change_i,
            dark: dark_i,
            peer: peer_i,
            peer_plus_change: peer_i.saturating_add(change_i),
        }
    }
}

/// Out-of-line peer tracking state, allocated ONLY for lanes that actually diverge above `peer`.
#[derive(Debug, Default)]
pub(super) struct PeerLane {
    pub(super) edges: Vec<FastEdge>,
    peer_lo: i32,
    peer_hi: i32,
}

/// Compact 32-byte hot lane (down from 72-byte `Lane`).
#[derive(Debug, Default)]
pub(super) struct HotLane {
    pub(super) edges: Vec<FastEdge>,
    /// `u32::MAX` while agreeing with peer (or in single-rule mode); else index into `peer_pool`.
    pub(super) peer_idx: u32,
    synced: bool,
    dormant_peer: bool,
    /// `0` = not yet probed, `1` = probed & no run, `2` = probed & refined run present.
    pub(super) wide_probed: u8,
    pub(super) peer_probed: u8,
}

impl HotLane {
    #[inline]
    fn reset(&mut self) {
        self.edges.clear();
        self.edges.push(FastEdge::sentinel_start());
        self.peer_idx = u32::MAX;
        self.synced = true;
        self.dormant_peer = false;
        self.wide_probed = 0;
        self.peer_probed = 0;
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "hot edge push")]
    fn push_crossing(
        edges: &mut Vec<FastEdge>,
        at: usize,
        value: i32,
        prev: u32,
        lo: i32,
        hi: i32,
    ) {
        let rising = value == hi;
        if edges.len() == 1 || edges.last().expect("stripe").rising() != rising {
            edges.last_mut().expect("stripe").extreme =
                if rising { lo } else { hi }.cast_unsigned();
            edges.push(FastEdge::new(at, rising, value.cast_unsigned(), prev));
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "hot single-rule step")]
    fn take_single(
        &mut self,
        at: usize,
        value: i32,
        prev: u32,
        lo: &mut i32,
        hi: &mut i32,
        limits: FastLaneLimits,
    ) {
        let nl = (*lo).min(value);
        let nh = (*hi).max(value);
        if nh - nl >= limits.change && nl <= limits.dark {
            Self::push_crossing(&mut self.edges, at, value, prev, nl, nh);
            *lo = value;
            *hi = value;
        } else {
            *lo = nl;
            *hi = nh;
        }
    }

    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "updates diverged bounds and watch state"
    )]
    fn store_diverged_peer(
        &mut self,
        wlo: i32,
        whi: i32,
        plo: i32,
        phi: i32,
        lo: &mut i32,
        hi: &mut i32,
        watch: &mut u8,
        peer: &mut PeerLane,
        limits: FastLaneLimits,
    ) {
        *lo = wlo;
        *hi = whi;
        if wlo == plo && whi == phi {
            self.synced = true;
            self.dormant_peer = false;
            *watch = 0;
        } else if plo > limits.peer && wlo > limits.peer {
            self.synced = false;
            self.dormant_peer = true;
            peer.peer_lo = plo;
            peer.peer_hi = phi;
            *watch = u8::from(whi < limits.peer_plus_change);
        } else {
            self.synced = false;
            self.dormant_peer = false;
            peer.peer_lo = plo;
            peer.peer_hi = phi;
            *watch = 2;
        }
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "cold first divergence allocates peer lane"
    )]
    fn diverge_at(
        &mut self,
        at: usize,
        value: i32,
        prev: u32,
        nl: i32,
        nh: i32,
        lo: &mut i32,
        hi: &mut i32,
        watch: &mut u8,
        peer_pool: &mut Vec<PeerLane>,
        peer_used: &mut usize,
        limits: FastLaneLimits,
    ) {
        let idx = *peer_used;
        *peer_used = idx + 1;
        if idx == peer_pool.len() {
            peer_pool.push(PeerLane::default());
        }
        let peer = &mut peer_pool[idx];
        peer.edges.clear();
        peer.edges.extend_from_slice(&self.edges);
        Self::push_crossing(&mut self.edges, at, value, prev, nl, nh);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "number of diverged lanes is bounded by frame perimeter"
        )]
        {
            self.peer_idx = idx as u32;
        }
        self.store_diverged_peer(value, value, nl, nh, lo, hi, watch, peer, limits);
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::too_many_arguments,
        reason = "inlines both agreeing and synced-diverged paths; outlines unsynced/dormant"
    )]
    fn take_pair(
        &mut self,
        at: usize,
        value: i32,
        prev: u32,
        lo: &mut i32,
        hi: &mut i32,
        watch: &mut u8,
        peer_pool: &mut Vec<PeerLane>,
        peer_used: &mut usize,
        limits: FastLaneLimits,
    ) {
        if self.peer_idx == u32::MAX {
            let nl = (*lo).min(value);
            let nh = (*hi).max(value);
            if nh - nl >= limits.change && nl <= limits.dark {
                if nl <= limits.peer {
                    Self::push_crossing(&mut self.edges, at, value, prev, nl, nh);
                    *lo = value;
                    *hi = value;
                } else {
                    self.diverge_at(
                        at, value, prev, nl, nh, lo, hi, watch, peer_pool, peer_used, limits,
                    );
                }
            } else {
                *lo = nl;
                *hi = nh;
            }
            return;
        }
        if self.synced {
            let nl = (*lo).min(value);
            let nh = (*hi).max(value);
            if nh - nl >= limits.change && nl <= limits.dark {
                let peer = &mut peer_pool[self.peer_idx as usize];
                Self::push_crossing(&mut self.edges, at, value, prev, nl, nh);
                if nl <= limits.peer {
                    Self::push_crossing(&mut peer.edges, at, value, prev, nl, nh);
                    *lo = value;
                    *hi = value;
                } else {
                    self.store_diverged_peer(value, value, nl, nh, lo, hi, watch, peer, limits);
                }
            } else {
                *lo = nl;
                *hi = nh;
            }
            return;
        }
        self.take_diverged_scalar(at, value, prev, lo, hi, watch, peer_pool, limits);
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "cold unsynced/dormant scalar step"
    )]
    fn take_diverged_scalar(
        &mut self,
        at: usize,
        value: i32,
        prev: u32,
        lo: &mut i32,
        hi: &mut i32,
        watch: &mut u8,
        peer_pool: &mut [PeerLane],
        limits: FastLaneLimits,
    ) {
        let peer = &mut peer_pool[self.peer_idx as usize];
        let (mut wlo, mut whi, mut plo, mut phi) = if self.dormant_peer {
            let l = *lo;
            let h = *hi;
            (l, h, peer.peer_lo.min(l), peer.peer_hi.max(h))
        } else {
            (*lo, *hi, peer.peer_lo, peer.peer_hi)
        };
        wlo = wlo.min(value);
        whi = whi.max(value);
        if whi - wlo >= limits.change && wlo <= limits.dark {
            Self::push_crossing(&mut self.edges, at, value, prev, wlo, whi);
            wlo = value;
            whi = value;
        }
        plo = plo.min(value);
        phi = phi.max(value);
        if phi - plo >= limits.change && plo <= limits.peer {
            Self::push_crossing(&mut peer.edges, at, value, prev, plo, phi);
            plo = value;
            phi = value;
        }
        self.store_diverged_peer(wlo, whi, plo, phi, lo, hi, watch, peer, limits);
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "batched 8-row diverged update using single-load vals"
    )]
    fn take_diverged_step8(
        &mut self,
        vals: [i32; 8],
        prev0: u32,
        at0: usize,
        lo: &mut i32,
        hi: &mut i32,
        watch: &mut u8,
        peer_pool: &mut [PeerLane],
        limits: FastLaneLimits,
    ) {
        let peer = &mut peer_pool[self.peer_idx as usize];
        let (mut wlo, mut whi, mut plo, mut phi) = if self.dormant_peer {
            let l = *lo;
            let h = *hi;
            (l, h, peer.peer_lo.min(l), peer.peer_hi.max(h))
        } else {
            (*lo, *hi, peer.peer_lo, peer.peer_hi)
        };
        let mut smin = i32::MAX;
        let mut smax = i32::MIN;
        for &v in &vals {
            smin = smin.min(v);
            smax = smax.max(v);
        }
        let wlo_all = wlo.min(smin);
        let whi_all = whi.max(smax);
        let plo_all = plo.min(smin);
        let phi_all = phi.max(smax);
        let w_cross = whi_all - wlo_all >= limits.change && wlo_all <= limits.dark;
        let p_cross = phi_all - plo_all >= limits.change && plo_all <= limits.peer;
        if w_cross {
            for t in 0..8 {
                let value = vals[t];
                let prev = if t == 0 {
                    prev0
                } else {
                    vals[t - 1].cast_unsigned()
                };
                wlo = wlo.min(value);
                whi = whi.max(value);
                if whi - wlo >= limits.change && wlo <= limits.dark {
                    Self::push_crossing(&mut self.edges, at0 + t, value, prev, wlo, whi);
                    wlo = value;
                    whi = value;
                }
            }
        } else {
            wlo = wlo_all;
            whi = whi_all;
        }
        if p_cross {
            for t in 0..8 {
                let value = vals[t];
                let prev = if t == 0 {
                    prev0
                } else {
                    vals[t - 1].cast_unsigned()
                };
                plo = plo.min(value);
                phi = phi.max(value);
                if phi - plo >= limits.change && plo <= limits.peer {
                    Self::push_crossing(&mut peer.edges, at0 + t, value, prev, plo, phi);
                    plo = value;
                    phi = value;
                }
            }
        } else {
            plo = plo_all;
            phi = phi_all;
        }
        self.store_diverged_peer(wlo, whi, plo, phi, lo, hi, watch, peer, limits);
    }

    #[inline]
    pub(super) fn final_bounds(
        &self,
        lane_lo: i32,
        lane_hi: i32,
        peer_pool: &[PeerLane],
    ) -> (i32, i32, i32, i32) {
        if self.peer_idx == u32::MAX || self.synced {
            (lane_lo, lane_hi, lane_lo, lane_hi)
        } else {
            let peer = &peer_pool[self.peer_idx as usize];
            if self.dormant_peer {
                (
                    lane_lo,
                    lane_hi,
                    peer.peer_lo.min(lane_lo),
                    peer.peer_hi.max(lane_hi),
                )
            } else {
                (lane_lo, lane_hi, peer.peer_lo, peer.peer_hi)
            }
        }
    }
}

/// Reusable scratch buffers for exact-`u32` fast row-major scanning, stored inside `BoundLines`.
#[derive(Debug, Default)]
pub(super) struct FastRowMajorScratch {
    pub(super) col_lo: Vec<i32>,
    pub(super) col_hi: Vec<i32>,
    col_watch: Vec<u8>,
    pub(super) col_lanes: Vec<HotLane>,
    pub(super) dr_lo: Vec<i32>,
    pub(super) dr_hi: Vec<i32>,
    dr_watch: Vec<u8>,
    pub(super) dr_lanes: Vec<HotLane>,
    pub(super) dl_lo: Vec<i32>,
    pub(super) dl_hi: Vec<i32>,
    dl_watch: Vec<u8>,
    pub(super) dl_lanes: Vec<HotLane>,
    dr_prefix: Vec<u32>,
    dl_prefix: Vec<u32>,
    pub(super) peer_pool: Vec<PeerLane>,
    peer_used: usize,
}

impl FastRowMajorScratch {
    /// The lanes of one direction. The rows have none here.
    #[inline]
    pub(super) fn lanes(&self, dir: Direction) -> &[HotLane] {
        match dir {
            Direction::Rows => unreachable!("rows are scanned one at a time"),
            Direction::Columns => &self.col_lanes,
            Direction::DownRight => &self.dr_lanes,
            Direction::DownLeft => &self.dl_lanes,
        }
    }

    /// The lane at a slot, the lowest and the highest value since its last edge, and the lanes of
    /// the narrower rule.
    #[inline]
    pub(super) fn lane_and_bounds(
        &mut self,
        dir: Direction,
        slot: usize,
    ) -> (&mut HotLane, i32, i32, &mut [PeerLane]) {
        let (lanes, lo, hi) = match dir {
            Direction::Rows => unreachable!("rows are scanned one at a time"),
            Direction::Columns => (&mut self.col_lanes, &self.col_lo, &self.col_hi),
            Direction::DownRight => (&mut self.dr_lanes, &self.dr_lo, &self.dr_hi),
            Direction::DownLeft => (&mut self.dl_lanes, &self.dl_lo, &self.dl_hi),
        };
        (&mut lanes[slot], lo[slot], hi[slot], &mut self.peer_pool)
    }
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "zero-load sharp-edge check using exact u32 cur and prev inside 16-byte FastEdge"
)]
fn refine_single_fast_edge(
    edges: &mut [FastEdge],
    plane: &[u32],
    base: usize,
    stride: usize,
    k: usize,
) {
    if edges[k].is_refined() {
        return;
    }
    let before = edges[k - 1].extreme;
    let edge = &mut edges[k];
    let rising = edge.rising();
    let flip = u32::from(rising).wrapping_sub(1);
    let high = edge.extreme ^ flip;
    let low = before ^ flip;
    let diff = high - low;
    let middle = high - (diff / 2);
    let mut at = edge.at();
    if (edge.cur ^ flip) >= middle {
        // Sharp edge fast path: `cur` is past middle and `prev` is before middle -> ZERO `plane` loads!
        if (edge.prev ^ flip) >= middle {
            at -= 1;
            let mut idx = base + at * stride;
            while (plane[idx - stride] ^ flip) >= middle {
                at -= 1;
                idx -= stride;
            }
            edge.set_at_refined(at);
        } else {
            edge.mark_refined();
        }
    } else {
        at += 1;
        let mut idx = base + at * stride;
        while (plane[idx] ^ flip) < middle {
            at += 1;
            idx += stride;
        }
        edge.set_at_refined(at);
    }
}

/// On-demand zero-load exact bracket `[lo_at, hi_at]` for `edges[k]` without touching `plane`.
/// Marks sharp edges as refined immediately so subsequent checks skip `middle` recomputation.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "on-demand 4-edge Boyer-Moore bracket check"
)]
fn fast_edge_bracket(edges: &mut [FastEdge], k: usize) -> (usize, usize) {
    let edge = edges[k];
    let at = edge.at();
    if edge.is_refined() {
        return (at, at);
    }
    let before = edges[k - 1].extreme;
    let flip = u32::from(edge.rising()).wrapping_sub(1);
    let high = edge.extreme ^ flip;
    let low = before ^ flip;
    let middle = high - ((high - low) / 2);
    if (edge.cur ^ flip) >= middle {
        if (edge.prev ^ flip) < middle {
            edges[k].mark_refined();
            (at, at)
        } else {
            (edges[k - 1].at() + 1, at - 1)
        }
    } else {
        (at + 1, edges[k + 1].at() - 1)
    }
}

/// Necessary and sufficient interval test for `within(a, b, (3, 8))` over `a in [a_min, a_max]`
/// and `b in [b_min, b_max]`. Zero false negatives.
#[inline(always)]
#[expect(clippy::inline_always, reason = "exact 3/8 interval regularity check")]
fn within_3_8_interval(a_min: usize, a_max: usize, b_min: usize, b_max: usize) -> bool {
    (a_min <= b_max + 1 || 5 * a_min <= 8 * b_max) && (b_min <= a_max + 1 || 5 * b_min <= 8 * a_max)
}

/// Refines any remaining unrefined interior edges of a `FastEdge` vector whose sentinels were
/// already appended (used when Pass 2 complement stores a Pass-1-probed lane in `EdgeCache`).
#[inline]
pub(super) fn finish_unrefined_fast(
    edges: &mut [FastEdge],
    plane: &[u32],
    base: usize,
    stride: usize,
) {
    if edges.len() <= 2 {
        return;
    }
    for k in 1..edges.len() - 1 {
        if !edges[k].is_refined() {
            refine_single_fast_edge(edges, plane, base, stride, k);
        }
    }
}

/// Exact step-level check at index `k` (`3 <= k <= m`), using on-demand zero-load `[lo, hi]`
/// brackets before touching `plane`.
#[inline(always)]
#[expect(clippy::inline_always, reason = "shared Boyer-Moore step check")]
fn probe_step_ok(
    edges: &mut [FastEdge],
    plane: &[u32],
    base: usize,
    stride: usize,
    k: usize,
    m: usize,
    longest: usize,
) -> bool {
    let (lk, rk) = fast_edge_bracket(edges, k);
    let (lk2, rk2) = fast_edge_bracket(edges, k - 2);
    let pk_min = lk.saturating_sub(rk2);
    let pk_max = rk - lk2;
    if pk_max < SHORTEST_PERIOD_STEPS || pk_min > longest {
        return false;
    }
    let (lk1, rk1) = fast_edge_bracket(edges, k - 1);
    let (lk3, rk3) = fast_edge_bracket(edges, k - 3);
    let prev_p_min = lk1.saturating_sub(rk3);
    let prev_p_max = rk1 - lk3;
    if prev_p_max < SHORTEST_PERIOD_STEPS
        || prev_p_min > longest
        || !within_3_8_interval(pk_min, pk_max, prev_p_min, prev_p_max)
        || (k == 3 && prev_p_min > pk_max)
        || (k == m && pk_min > prev_p_max)
    {
        return false;
    }
    if !edges[k].is_refined() {
        refine_single_fast_edge(edges, plane, base, stride, k);
    }
    if !edges[k - 2].is_refined() {
        refine_single_fast_edge(edges, plane, base, stride, k - 2);
    }
    let pk = edges[k].at() - edges[k - 2].at();
    if !(SHORTEST_PERIOD_STEPS..=longest).contains(&pk)
        || !within_3_8_interval(pk, pk, prev_p_min, prev_p_max)
        || (k == 3 && prev_p_min > pk)
        || (k == m && pk > prev_p_max)
    {
        return false;
    }
    if !edges[k - 1].is_refined() {
        refine_single_fast_edge(edges, plane, base, stride, k - 1);
    }
    if !edges[k - 3].is_refined() {
        refine_single_fast_edge(edges, plane, base, stride, k - 3);
    }
    let pp = edges[k - 1].at() - edges[k - 3].at();
    (SHORTEST_PERIOD_STEPS..=longest).contains(&pp)
        && within(pk, pp, REGULARITY_TOLERANCE)
        && !(k == 3 && pp > pk)
        && !(k == m && pk > pp)
}

/// Boyer-Moore lazy probe over exact-`u32` `FastEdge`s with on-demand zero-load interval pruning
/// and `REFINED_BIT` tracking. Refines all interior edges ONLY when a qualifying run exists.
#[expect(
    clippy::too_many_arguments,
    reason = "Boyer-Moore probe with 64-edge fast path and 2048-edge general path"
)]
pub(super) fn probe_and_finish_fast(
    edges: &mut Vec<FastEdge>,
    plane: &[u32],
    base: usize,
    stride: usize,
    len: usize,
    lane_bounds: (i32, i32),
    limits: ChainLimits,
    least: u8,
) -> bool {
    let m = edges.len();
    let min_edges = 2 * usize::from(least);
    if m + 1 < min_edges {
        return false;
    }
    let first_rising = !edges[1].rising();
    edges[0].set_rising(first_rising);
    let end = edges.last_mut().expect("stripe");
    let end_rising = !end.rising();
    let (lo, hi) = lane_bounds;
    end.extreme = if end_rising { lo } else { hi }.cast_unsigned();
    let mut end_edge = FastEdge::new(len, end_rising, 0, 0);
    end_edge.mark_refined();
    edges.push(end_edge);

    if least < 3 || m >= 2048 {
        for k in 1..m {
            refine_single_fast_edge(edges, plane, base, stride, k);
        }
        return true;
    }

    let w_len = 2 * usize::from(least) - 3;
    let longest = limits.longest;
    if m < 64 {
        let mut ok_known: u64 = 0;
        let mut w = 3_usize;
        let mut found = false;
        while w + w_len - 1 <= m {
            let end_w = w + w_len - 1;
            let mut failed_at = None;
            for k in (w..=end_w).rev() {
                if (ok_known >> k) & 1 != 0 {
                    continue;
                }
                if probe_step_ok(edges, plane, base, stride, k, m, longest) {
                    ok_known |= 1_u64 << k;
                } else {
                    failed_at = Some(k);
                    break;
                }
            }
            if let Some(k) = failed_at {
                w = k + 1;
            } else {
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
        for k in 1..m {
            if !edges[k].is_refined() {
                refine_single_fast_edge(edges, plane, base, stride, k);
            }
        }
        return true;
    }

    let mut ok_known = [0_u64; 32];
    let mut w = 3_usize;
    let mut found = false;
    while w + w_len - 1 <= m {
        let end_w = w + w_len - 1;
        let mut failed_at = None;
        for k in (w..=end_w).rev() {
            if (ok_known[k >> 6] >> (k & 63)) & 1 != 0 {
                continue;
            }
            if probe_step_ok(edges, plane, base, stride, k, m, longest) {
                ok_known[k >> 6] |= 1_u64 << (k & 63);
            } else {
                failed_at = Some(k);
                break;
            }
        }
        if let Some(k) = failed_at {
            w = k + 1;
        } else {
            found = true;
            break;
        }
    }
    if !found {
        return false;
    }
    for k in 1..m {
        if !edges[k].is_refined() {
            refine_single_fast_edge(edges, plane, base, stride, k);
        }
    }
    true
}

/// Lazy Boyer-Moore probe + exact strong-pixel collector for Sampled-Line Coherence Pass 1:
/// refines ONLY edges inside qualifying `>= least` regular runs (skipping all noise edges
/// outside regular runs!). Returns `(has_regular_window, strong_pixels)`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "window-local refinement avoids refining 100+ irregular noise edges on textured lines"
)]
pub(super) fn probe_and_collect_strong_pixels_fast(
    edges: &mut Vec<FastEdge>,
    plane: &[u32],
    base: usize,
    stride: usize,
    len: usize,
    lane_bounds: (i32, i32),
    limits: ChainLimits,
    least: u8,
) -> (bool, usize) {
    let m = edges.len();
    let min_edges = 2 * usize::from(least);
    if m + 1 < min_edges {
        return (false, 0);
    }
    if least < 3 || m >= 2048 {
        if probe_and_finish_fast(edges, plane, base, stride, len, lane_bounds, limits, least) {
            return (true, collect_strong_pixels_fast(edges, limits, least));
        }
        return (false, 0);
    }
    let first_rising = !edges[1].rising();
    edges[0].set_rising(first_rising);
    let end = edges.last_mut().expect("stripe");
    let end_rising = !end.rising();
    let (lo, hi) = lane_bounds;
    end.extreme = if end_rising { lo } else { hi }.cast_unsigned();
    let mut end_edge = FastEdge::new(len, end_rising, 0, 0);
    end_edge.mark_refined();
    edges.push(end_edge);

    let count = m + 1;
    let w_len = 2 * usize::from(least) - 3;
    let longest = limits.longest;
    let mut ok_known = [0_u64; 32];
    let mut w = 3_usize;
    let mut any_window = false;
    let mut pixels = 0_usize;
    let mut prev_end = 0_usize;
    let mut emitted_through = 0_usize;

    while w + w_len - 1 <= m {
        let end_w = w + w_len - 1;
        let mut failed_at = None;
        for k in (w..=end_w).rev() {
            if (ok_known[k >> 6] >> (k & 63)) & 1 != 0 {
                continue;
            }
            if probe_step_ok(edges, plane, base, stride, k, m, longest) {
                ok_known[k >> 6] |= 1_u64 << (k & 63);
            } else {
                failed_at = Some(k);
                break;
            }
        }
        if let Some(k) = failed_at {
            w = k + 1;
            continue;
        }
        any_window = true;
        // Extend maximal contiguous `ok` run to the right.
        let mut w1 = end_w;
        while w1 < m {
            let k = w1 + 1;
            if (ok_known[k >> 6] >> (k & 63)) & 1 != 0
                || probe_step_ok(edges, plane, base, stride, k, m, longest)
            {
                ok_known[k >> 6] |= 1_u64 << (k & 63);
                w1 = k;
            } else {
                break;
            }
        }
        // Find exact left synchronization boundary `sync_start` for `regular_runs_fast` so
        // `first_cut` is 100% identical to running `regular_runs_fast` from index 0.
        let (mut start, mut first_cut) = if w <= 3 {
            (0_usize, false)
        } else {
            let mut r = w - 1;
            loop {
                refine_single_fast_edge(edges, plane, base, stride, r);
                refine_single_fast_edge(edges, plane, base, stride, r - 2);
                let pr = period_fast(edges, r);
                if !(SHORTEST_PERIOD_STEPS..=longest).contains(&pr) {
                    break (r - 1, false);
                }
                if r >= 3 {
                    refine_single_fast_edge(edges, plane, base, stride, r - 1);
                    refine_single_fast_edge(edges, plane, base, stride, r - 3);
                    let pr1 = period_fast(edges, r - 1);
                    let joins_r = within(pr, pr1, REGULARITY_TOLERANCE)
                        && !(r == 3 && pr1 > pr)
                        && !(r == m && pr > pr1);
                    if !joins_r {
                        // `cut_first(r - 3)` can only keep `r - 3` if `r > 3 && pr1 <= pr`.
                        if r <= 3 || pr1 > pr {
                            break (r - 2, false);
                        }
                    }
                }
                if r <= emitted_through + 2 || r <= 3 {
                    break (emitted_through, false);
                }
                r -= 1;
            }
        };
        let mut run_end = start;
        let stop_next = (w1 + 1).min(m);
        while run_end < stop_next {
            let next = run_end + 1;
            refine_single_fast_edge(edges, plane, base, stride, next);
            let mut restart = None;
            let mut last_cut = false;
            if next - start >= 2 {
                refine_single_fast_edge(edges, plane, base, stride, next - 2);
                let next_period = period_fast(edges, next);
                if !(SHORTEST_PERIOD_STEPS..=longest).contains(&next_period) {
                    restart = Some(next - 1);
                } else if next - start >= 3 {
                    refine_single_fast_edge(edges, plane, base, stride, next - 1);
                    refine_single_fast_edge(edges, plane, base, stride, next - 3);
                    let prev_period = period_fast(edges, next - 1);
                    let joins_next = within(next_period, prev_period, REGULARITY_TOLERANCE)
                        && !(next == 3 && prev_period > next_period)
                        && !(next == m && next_period > prev_period);
                    if !joins_next {
                        if next - start == 3 && start > 0 && prev_period <= next_period {
                            first_cut = true;
                        } else {
                            last_cut =
                                next - start >= 4 && next + 1 < count && next_period <= prev_period;
                            restart = Some(next - 2);
                        }
                    }
                }
            }
            if let Some(next_start) = restart {
                let end_idx = if last_cut { next } else { run_end };
                if let Some((pairs, _)) =
                    in_band_fast(edges, start, end_idx, [first_cut, last_cut], limits)
                    && pairs >= least
                {
                    let from = edges[start].at();
                    let to = edges[end_idx].at();
                    pixels += to.saturating_sub(prev_end.max(from));
                    prev_end = prev_end.max(to);
                }
                (start, first_cut) = (next_start, false);
            }
            run_end = next;
        }
        if run_end == m {
            if let Some((pairs, _)) =
                in_band_fast(edges, start, run_end, [first_cut, false], limits)
                && pairs >= least
            {
                let from = edges[start].at();
                let to = edges[run_end].at();
                pixels += to.saturating_sub(prev_end.max(from));
            }
            break;
        }
        emitted_through = start;
        w = (w1 + 2).max(start + 3);
    }

    (any_window, pixels)
}

/// Lazy Boyer-Moore probe + direct compact-chain writer for `frame_map_cached`:
/// refines ONLY edges inside qualifying `>= weak_least` regular runs and writes directly to
/// `target`, avoiding both full `1..m` noise-edge refinement and `Vec<Edge>` copies.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "window-local refinement + compact-chain emission for frame_map_cached"
)]
pub(super) fn probe_and_write_compact_chains_fast(
    edges: &mut Vec<FastEdge>,
    plane: &[u32],
    base: usize,
    stride: usize,
    len: usize,
    lane_bounds: (i32, i32),
    limits: ChainLimits,
    weak_least: u8,
    least: u8,
    target: &mut [u16],
    out_base: usize,
    out_step: usize,
) -> bool {
    let m = edges.len();
    let min_edges = 2 * usize::from(weak_least);
    if m + 1 < min_edges {
        return false;
    }
    let mut previous_end = 0_usize;
    let mut previous_pairs = 0_u8;
    let mut emit_run = |edges: &[FastEdge], start: usize, end: usize, cut: [bool; 2]| {
        let Some((pairs, period)) = in_band_fast(edges, start, end, cut, limits) else {
            return;
        };
        let draw_start = if previous_pairs >= pairs {
            previous_end.max(start)
        } else {
            start
        };
        previous_end = end;
        previous_pairs = pairs;
        let mut p = out_base + edges[draw_start].at() * out_step;
        if pairs < least {
            for _ in edges[draw_start].at()..edges[end].at() {
                target[p] = period;
                p += out_step;
            }
        } else {
            for stripe in draw_start..end {
                let value = period | 32768 | (u16::from(edges[stripe].rising()) << 14);
                for _ in edges[stripe].at()..edges[stripe + 1].at() {
                    target[p] = value;
                    p += out_step;
                }
            }
        }
    };

    if weak_least < 3 || m >= 2048 {
        if probe_and_finish_fast(
            edges,
            plane,
            base,
            stride,
            len,
            lane_bounds,
            limits,
            weak_least,
        ) {
            regular_runs_fast(edges, limits, |start, end, cut| {
                emit_run(edges, start, end, cut);
            });
            return true;
        }
        return false;
    }

    let first_rising = !edges[1].rising();
    edges[0].set_rising(first_rising);
    let end = edges.last_mut().expect("stripe");
    let end_rising = !end.rising();
    let (lo, hi) = lane_bounds;
    end.extreme = if end_rising { lo } else { hi }.cast_unsigned();
    let mut end_edge = FastEdge::new(len, end_rising, 0, 0);
    end_edge.mark_refined();
    edges.push(end_edge);

    let count = m + 1;
    let w_len = 2 * usize::from(weak_least) - 3;
    let longest = limits.longest;
    let mut ok_known = [0_u64; 32];
    let mut w = 3_usize;
    let mut any_window = false;
    let mut emitted_through = 0_usize;

    while w + w_len - 1 <= m {
        let end_w = w + w_len - 1;
        let mut failed_at = None;
        for k in (w..=end_w).rev() {
            if (ok_known[k >> 6] >> (k & 63)) & 1 != 0 {
                continue;
            }
            if probe_step_ok(edges, plane, base, stride, k, m, longest) {
                ok_known[k >> 6] |= 1_u64 << (k & 63);
            } else {
                failed_at = Some(k);
                break;
            }
        }
        if let Some(k) = failed_at {
            w = k + 1;
            continue;
        }
        any_window = true;
        let mut w1 = end_w;
        while w1 < m {
            let k = w1 + 1;
            if (ok_known[k >> 6] >> (k & 63)) & 1 != 0
                || probe_step_ok(edges, plane, base, stride, k, m, longest)
            {
                ok_known[k >> 6] |= 1_u64 << (k & 63);
                w1 = k;
            } else {
                break;
            }
        }
        let (mut start, mut first_cut) = if w <= 3 {
            (0_usize, false)
        } else {
            let mut r = w - 1;
            loop {
                refine_single_fast_edge(edges, plane, base, stride, r);
                refine_single_fast_edge(edges, plane, base, stride, r - 2);
                let pr = period_fast(edges, r);
                if !(SHORTEST_PERIOD_STEPS..=longest).contains(&pr) {
                    break (r - 1, false);
                }
                if r >= 3 {
                    refine_single_fast_edge(edges, plane, base, stride, r - 1);
                    refine_single_fast_edge(edges, plane, base, stride, r - 3);
                    let pr1 = period_fast(edges, r - 1);
                    let joins_r = within(pr, pr1, REGULARITY_TOLERANCE)
                        && !(r == 3 && pr1 > pr)
                        && !(r == m && pr > pr1);
                    if !joins_r && (r <= 3 || pr1 > pr) {
                        break (r - 2, false);
                    }
                }
                if r <= emitted_through + 2 || r <= 3 {
                    break (emitted_through, false);
                }
                r -= 1;
            }
        };
        let mut run_end = start;
        let stop_next = (w1 + 1).min(m);
        while run_end < stop_next {
            let next = run_end + 1;
            refine_single_fast_edge(edges, plane, base, stride, next);
            let mut restart = None;
            let mut last_cut = false;
            if next - start >= 2 {
                refine_single_fast_edge(edges, plane, base, stride, next - 2);
                let next_period = period_fast(edges, next);
                if !(SHORTEST_PERIOD_STEPS..=longest).contains(&next_period) {
                    restart = Some(next - 1);
                } else if next - start >= 3 {
                    refine_single_fast_edge(edges, plane, base, stride, next - 1);
                    refine_single_fast_edge(edges, plane, base, stride, next - 3);
                    let prev_period = period_fast(edges, next - 1);
                    let joins_next = within(next_period, prev_period, REGULARITY_TOLERANCE)
                        && !(next == 3 && prev_period > next_period)
                        && !(next == m && next_period > prev_period);
                    if !joins_next {
                        if next - start == 3 && start > 0 && prev_period <= next_period {
                            first_cut = true;
                        } else {
                            last_cut =
                                next - start >= 4 && next + 1 < count && next_period <= prev_period;
                            restart = Some(next - 2);
                        }
                    }
                }
            }
            if let Some(next_start) = restart {
                let end_idx = if last_cut { next } else { run_end };
                emit_run(edges, start, end_idx, [first_cut, last_cut]);
                (start, first_cut) = (next_start, false);
            }
            run_end = next;
        }
        if run_end == m {
            emit_run(edges, start, run_end, [first_cut, false]);
            break;
        }
        emitted_through = start;
        w = (w1 + 2).max(start + 3);
    }

    any_window
}

#[inline(always)]
#[expect(clippy::inline_always, reason = "single period subtraction")]
fn period_fast(edges: &[FastEdge], index: usize) -> usize {
    edges[index].at() - edges[index - 2].at()
}

fn regular_runs_fast(
    edges: &[FastEdge],
    limits: ChainLimits,
    mut visit: impl FnMut(usize, usize, [bool; 2]),
) {
    let count = edges.len();
    if count == 0 {
        return;
    }
    let joins = |next: usize| {
        within(
            period_fast(edges, next),
            period_fast(edges, next - 1),
            REGULARITY_TOLERANCE,
        ) && !(next == 3 && period_fast(edges, 2) > period_fast(edges, 3))
            && !(next == count - 1 && period_fast(edges, count - 1) > period_fast(edges, count - 2))
    };
    let cut_first =
        |start: usize| start > 0 && period_fast(edges, start + 2) <= period_fast(edges, start + 3);
    let cut_last =
        |next: usize| next + 1 < count && period_fast(edges, next) <= period_fast(edges, next - 1);
    let (mut start, mut end, mut first_cut) = (0, 0, false);
    while end + 1 < count {
        let next = end + 1;
        let mut restart = None;
        let mut last_cut = false;
        if next - start >= 2 {
            let next_period = period_fast(edges, next);
            if !(SHORTEST_PERIOD_STEPS..=limits.longest).contains(&next_period) {
                restart = Some(next - 1);
            } else if next - start >= 3 && !joins(next) {
                if next - start == 3 && cut_first(start) {
                    first_cut = true;
                } else {
                    last_cut = next - start >= 4 && cut_last(next);
                    restart = Some(next - 2);
                }
            }
        }
        if let Some(restart) = restart {
            let last = if last_cut { next } else { end };
            visit(start, last, [first_cut, last_cut]);
            (start, first_cut) = (restart, false);
        }
        end = next;
    }
    visit(start, end, [first_cut, false]);
}

#[inline]
fn in_band_fast(
    edges: &[FastEdge],
    start: usize,
    end: usize,
    cut: [bool; 2],
    limits: ChainLimits,
) -> Option<(u8, u16)> {
    let (first, last) = (start + usize::from(cut[0]), end - usize::from(cut[1]));
    let length = last - first + 1;
    let pairs = length / 2;
    if pairs < LEAST_PAIRS {
        return None;
    }
    let span = u64::try_from(edges[last].at() - edges[first].at()).expect("line fits u64");
    let intervals = u64::try_from(length - 1).expect("line fits u64");
    let twice_span = 2 * span * limits.step;
    if u128::from(twice_span) > u128::from(limits.coarsest) * u128::from(intervals) {
        return None;
    }
    let period =
        u16::try_from(twice_span / ((PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) * intervals))
            .unwrap_or(u16::MAX);
    Some((u8::try_from(pairs).unwrap_or(u8::MAX), period))
}

#[inline]
pub(super) fn collect_runs_fast(
    edges: &[FastEdge],
    limits: ChainLimits,
    least: u8,
    band: &Band,
    extent: &mut (usize, usize),
    runs: &mut Vec<(usize, usize)>,
) {
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    regular_runs_fast(edges, limits, |start, end, cut| {
        if let Some((pairs, period)) = in_band_fast(edges, start, end, cut, limits)
            && pairs >= least
        {
            let range = (edges[start].at(), edges[end].at());
            extent.0 = extent.0.min(range.0);
            extent.1 = extent.1.max(range.1);
            if fine_unit * (u64::from(period) + 1) > band.finest {
                runs.push(range);
            }
        }
    });
}

/// Exact union of pixels covered by ALL strong chains (`pairs >= least`, INCLUDING fine-rejected
/// chains with `period <= band.finest`) on a line, used for the Sampled-Line Coherence Theorem.
#[inline]
pub(super) fn collect_strong_pixels_fast(
    edges: &[FastEdge],
    limits: ChainLimits,
    least: u8,
) -> usize {
    let mut pixels = 0_usize;
    let mut prev_end = 0_usize;
    regular_runs_fast(edges, limits, |start, end, cut| {
        if let Some((pairs, _)) = in_band_fast(edges, start, end, cut, limits)
            && pairs >= least
        {
            let from = edges[start].at();
            let to = edges[end].at();
            pixels += to.saturating_sub(prev_end.max(from));
            prev_end = prev_end.max(to);
        }
    });
    pixels
}

/// Number of sampled diagonal lanes (`d % 3 != 2`) strictly before diagonal `d`.
/// For any `d` with `d % 3 != 2`, this is also `d`'s compact slot index.
#[inline(always)]
#[expect(clippy::inline_always, reason = "tiny integer index map")]
pub(super) const fn diag_slot_count(d: usize) -> usize {
    let r = d % 3;
    (d / 3) * 2 + if r < 2 { r } else { 2 }
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_bitwise_bool,
    reason = "8-row batched strided lane scan with dark-watch wake bits and lazy prev load"
)]
fn scan_row_slice_step8_fast<const PAIR: bool>(
    plane: &[u32],
    base: usize,
    stride: usize,
    len: usize,
    lo: &mut [i32],
    hi: &mut [i32],
    watch: &mut [u8],
    lanes: &mut [HotLane],
    peer_pool: &mut Vec<PeerLane>,
    peer_used: &mut usize,
    limits: FastLaneLimits,
    at0_base: usize,
    at0_mode: u8,
    y_val: usize,
) {
    let at_for = |idx: usize| -> usize {
        match at0_mode {
            0 => at0_base,
            1 => (at0_base + idx).min(y_val),
            _ => y_val.min(at0_base - idx),
        }
    };
    let no_dark_cap = PAIR && limits.dark == i32::MAX;
    let chunks = len / 8;
    for chunk in 0..chunks {
        let off = chunk * 8;
        let mut lows: [i32; 8] = lo[off..off + 8].try_into().unwrap();
        let mut highs: [i32; 8] = hi[off..off + 8].try_into().unwrap();
        for t in 0..8 {
            let s: &[u32; 8] = plane[base + t * stride + off..][..8].try_into().unwrap();
            for k in 0..8 {
                let v = s[k].cast_signed();
                lows[k] = lows[k].min(v);
                highs[k] = highs[k].max(v);
            }
        }
        let mut mask = 0_u32;
        if no_dark_cap {
            for k in 0..8 {
                let crossing = highs[k] - lows[k] >= limits.change;
                mask |= u32::from(crossing) << k;
            }
        } else {
            for k in 0..8 {
                let crossing = (highs[k] - lows[k] >= limits.change) & (lows[k] <= limits.dark);
                mask |= u32::from(crossing) << k;
            }
        }
        if PAIR {
            let w8 = u64::from_ne_bytes(watch[off..off + 8].try_into().unwrap());
            if w8 != 0 {
                for k in 0..8 {
                    let wk = watch[off + k];
                    let wake = (wk == 2) | ((wk == 1) & (lows[k] <= limits.peer));
                    mask |= u32::from(wake) << k;
                }
            }
        }
        while mask != 0 {
            let k = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let idx = off + k;
            let lane = &mut lanes[idx];
            let (mut lower, mut upper) = (lo[idx], hi[idx]);
            let col_base = base + idx;
            if PAIR && lane.peer_idx != u32::MAX && !lane.synced {
                if !lane.dormant_peer {
                    let peer = &mut peer_pool[lane.peer_idx as usize];
                    let wlo = lows[k];
                    let whi = highs[k];
                    let w_cross = whi - wlo >= limits.change && wlo <= limits.dark;
                    if !w_cross {
                        let mut smin = i32::MAX;
                        let mut smax = i32::MIN;
                        let mut vals = [0_i32; 8];
                        for (t, dst) in vals.iter_mut().enumerate() {
                            let v = plane[col_base + t * stride].cast_signed();
                            *dst = v;
                            smin = smin.min(v);
                            smax = smax.max(v);
                        }
                        let plo = peer.peer_lo.min(smin);
                        let phi = peer.peer_hi.max(smax);
                        if phi - plo < limits.change || plo > limits.peer {
                            lane.store_diverged_peer(
                                wlo,
                                whi,
                                plo,
                                phi,
                                &mut lower,
                                &mut upper,
                                &mut watch[idx],
                                peer,
                                limits,
                            );
                            lows[k] = lower;
                            highs[k] = upper;
                            continue;
                        }
                        let at0 = at_for(idx);
                        let prev0 = if at0 > 0 {
                            plane[col_base - stride]
                        } else {
                            vals[0].cast_unsigned()
                        };
                        lane.take_diverged_step8(
                            vals,
                            prev0,
                            at0,
                            &mut lower,
                            &mut upper,
                            &mut watch[idx],
                            peer_pool,
                            limits,
                        );
                        lows[k] = lower;
                        highs[k] = upper;
                        continue;
                    }
                }
                let mut vals = [0_i32; 8];
                for (t, dst) in vals.iter_mut().enumerate() {
                    *dst = plane[col_base + t * stride].cast_signed();
                }
                let at0 = at_for(idx);
                let prev0 = if at0 > 0 {
                    plane[col_base - stride]
                } else {
                    vals[0].cast_unsigned()
                };
                lane.take_diverged_step8(
                    vals,
                    prev0,
                    at0,
                    &mut lower,
                    &mut upper,
                    &mut watch[idx],
                    peer_pool,
                    limits,
                );
            } else {
                let at0 = at_for(idx);
                let mut prev_v = 0_u32;
                for t in 0..8 {
                    let vu = plane[col_base + t * stride];
                    let v = vu.cast_signed();
                    let nl = lower.min(v);
                    let nh = upper.max(v);
                    // Once the two rules part, `lower` and `upper` are those of the wider rule only,
                    // and the narrower one can have an edge where the wider one has none.
                    if (PAIR && !lane.synced) || (nh - nl >= limits.change && nl <= limits.dark) {
                        let prev = if t == 0 {
                            if at0 > 0 {
                                plane[col_base - stride]
                            } else {
                                vu
                            }
                        } else {
                            prev_v
                        };
                        if PAIR {
                            lane.take_pair(
                                at0 + t,
                                v,
                                prev,
                                &mut lower,
                                &mut upper,
                                &mut watch[idx],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            lane.take_single(at0 + t, v, prev, &mut lower, &mut upper, limits);
                        }
                    } else {
                        lower = nl;
                        upper = nh;
                    }
                    prev_v = vu;
                }
            }
            lows[k] = lower;
            highs[k] = upper;
        }
        lo[off..off + 8].copy_from_slice(&lows);
        hi[off..off + 8].copy_from_slice(&highs);
    }
    for idx in chunks * 8..len {
        let lane = &mut lanes[idx];
        let col_base = base + idx;
        let at0 = at_for(idx);
        let mut prev = if at0 > 0 {
            plane[col_base - stride]
        } else {
            plane[col_base]
        };
        for t in 0..8 {
            let vu = plane[col_base + t * stride];
            let v = vu.cast_signed();
            if PAIR {
                lane.take_pair(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[idx],
                    &mut hi[idx],
                    &mut watch[idx],
                    peer_pool,
                    peer_used,
                    limits,
                );
            } else {
                lane.take_single(at0 + t, v, prev, &mut lo[idx], &mut hi[idx], limits);
            }
            prev = vu;
        }
    }
}

/// Scans `Columns`, `DownRight`, and `DownLeft` together in ONE single L1-tiled 8-row-batched
/// pass over exact `u32` `plane`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "single-pass fused row-major exact-u32 scanner with HotLane/PeerLane and watch bits"
)]
pub(super) fn scan_cols_and_diags_row_major_fast<const PAIR: bool>(
    plane: &[u32],
    width: usize,
    height: usize,
    limits: FastLaneLimits,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    col_groups: &[bool],
    dr_groups: &[bool],
    dl_groups: &[bool],
    scratch: &mut FastRowMajorScratch,
) {
    const SUB: usize = 64;
    let n_diag = width + height - 1;
    let FastRowMajorScratch {
        col_lo,
        col_hi,
        col_watch,
        col_lanes,
        dr_lo,
        dr_hi,
        dr_watch,
        dr_lanes,
        dl_lo,
        dl_hi,
        dl_watch,
        dl_lanes,
        dr_prefix,
        dl_prefix,
        peer_pool,
        peer_used,
    } = scratch;
    *peer_used = 0;

    if do_cols {
        col_lo.resize(width, 0);
        col_hi.resize(width, 0);
        col_watch.resize(width, 0);
        col_watch[..width].fill(0);
        if col_lanes.len() < width {
            col_lanes.resize_with(width, HotLane::default);
        }
        for (bx, &active) in col_groups.iter().enumerate() {
            if !active {
                continue;
            }
            let x0 = bx * BAND_ROWS;
            let x1 = (x0 + BAND_ROWS).min(width);
            for x in x0..x1 {
                let v = plane[x].cast_signed();
                col_lo[x] = v;
                col_hi[x] = v;
                col_lanes[x].reset();
            }
        }
    }
    if do_dr {
        dr_lo.resize(n_diag, 0);
        dr_hi.resize(n_diag, 0);
        dr_watch.resize(n_diag, 0);
        dr_watch[..n_diag].fill(0);
        if dr_lanes.len() < n_diag {
            dr_lanes.resize_with(n_diag, HotLane::default);
        }
        dr_prefix.clear();
        dr_prefix.resize(n_diag + 1, 0_u32);
        for lane in &mut dr_lanes[..n_diag] {
            if lane.edges.len() != 1
                || lane.peer_idx != u32::MAX
                || lane.wide_probed != 0
                || lane.peer_probed != 0
            {
                lane.reset();
            }
        }
        for line_index in 0..n_diag {
            if dr_groups[line_index / BAND_ROWS] {
                let d = Direction::DownRight.slot(line_index, width, height);
                dr_prefix[d + 1] = 1;
            }
        }
        for d in 0..n_diag {
            dr_prefix[d + 1] += dr_prefix[d];
        }
        let d0 = height - 1;
        for (x, &sample) in plane[..width].iter().enumerate() {
            let v = sample.cast_signed();
            dr_lo[d0 + x] = v;
            dr_hi[d0 + x] = v;
        }
    }
    if do_dl {
        dl_lo.resize(n_diag, 0);
        dl_hi.resize(n_diag, 0);
        dl_watch.resize(n_diag, 0);
        dl_watch[..n_diag].fill(0);
        if dl_lanes.len() < n_diag {
            dl_lanes.resize_with(n_diag, HotLane::default);
        }
        dl_prefix.clear();
        dl_prefix.resize(n_diag + 1, 0_u32);
        for lane in &mut dl_lanes[..n_diag] {
            if lane.edges.len() != 1
                || lane.peer_idx != u32::MAX
                || lane.wide_probed != 0
                || lane.peer_probed != 0
            {
                lane.reset();
            }
        }
        for line_index in 0..n_diag {
            if dl_groups[line_index / BAND_ROWS] {
                dl_prefix[line_index + 1] = 1;
            }
        }
        for d in 0..n_diag {
            dl_prefix[d + 1] += dl_prefix[d];
        }
        for (x, &sample) in plane[..width].iter().enumerate() {
            let v = sample.cast_signed();
            dl_lo[x] = v;
            dl_hi[x] = v;
        }
    }

    let mut y = 1_usize;
    let align_end = height.min(8);
    while y < align_end {
        let row_slice = &plane[y * width..(y + 1) * width];
        let prev_row = &plane[(y - 1) * width..y * width];
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                for x in x0..x1 {
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        col_lanes[x].take_pair(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[x],
                            &mut col_hi[x],
                            &mut col_watch[x],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        col_lanes[x].take_single(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[x],
                            &mut col_hi[x],
                            limits,
                        );
                    }
                }
            }
        }
        if do_dr {
            let d0 = height - 1 - y;
            let v0 = row_slice[0].cast_signed();
            dr_lo[d0] = v0;
            dr_hi[d0] = v0;
            for x in 1..width {
                let d = d0 + x;
                if dr_prefix[d + 1] != dr_prefix[d] {
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dr_lanes[d].take_pair(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[d],
                            &mut dr_hi[d],
                            &mut dr_watch[d],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dr_lanes[d].take_single(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[d],
                            &mut dr_hi[d],
                            limits,
                        );
                    }
                }
            }
        }
        if do_dl {
            let d0 = y;
            let vlast = row_slice[width - 1].cast_signed();
            dl_lo[d0 + width - 1] = vlast;
            dl_hi[d0 + width - 1] = vlast;
            for x in 0..width - 1 {
                let d = d0 + x;
                if dl_prefix[d + 1] != dl_prefix[d] {
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dl_lanes[d].take_pair(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[d],
                            &mut dl_hi[d],
                            &mut dl_watch[d],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dl_lanes[d].take_single(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[d],
                            &mut dl_hi[d],
                            limits,
                        );
                    }
                }
            }
        }
        y += 1;
    }

    let can_skip_slice = |bmin_u: u32,
                          bmax_u: u32,
                          lo_slice: &mut [i32],
                          hi_slice: &mut [i32],
                          watch_slice: &[u8]|
     -> bool {
        if PAIR && watch_slice.iter().any(|&w| w != 0) {
            return false;
        }
        let bmin_i = bmin_u.cast_signed();
        let bmax_i = bmax_u.cast_signed();
        if bmax_i - bmin_i >= limits.change && (PAIR || bmin_i <= limits.dark) {
            return false;
        }
        let mut lo_min = i32::MAX;
        let mut lo_max = i32::MIN;
        let mut hi_min = i32::MAX;
        for (&l, &h) in lo_slice.iter().zip(hi_slice.iter()) {
            lo_min = lo_min.min(l);
            lo_max = lo_max.max(l);
            hi_min = hi_min.min(h);
        }
        if bmin_i >= lo_max
            && bmax_i <= hi_min
            && (bmax_i - bmin_i < limits.change || (!PAIR && lo_min > limits.dark))
        {
            return true;
        }
        if bmin_u == bmax_u {
            let mut any_cross = false;
            for (&l, &h) in lo_slice.iter().zip(hi_slice.iter()) {
                let nl = l.min(bmin_i);
                let nh = h.max(bmin_i);
                if nh - nl >= limits.change && nl <= limits.dark {
                    any_cross = true;
                    break;
                }
            }
            if !any_cross {
                for (l, h) in lo_slice.iter_mut().zip(hi_slice.iter_mut()) {
                    *l = (*l).min(bmin_i);
                    *h = (*h).max(bmin_i);
                }
                return true;
            }
        }
        false
    };

    while y + 8 <= height && width >= 16 {
        let mid_len = width - 8;
        let d_dr_base = height - 1 - y + 1;
        let d_dl_base = y + 7;
        let by = y / BAND_ROWS;
        let row_blocks = block_ranges.map(|r| &r[by * block_cols..(by + 1) * block_cols]);
        let mut sub_off = 0_usize;
        while sub_off < mid_len {
            let slen = SUB.min(mid_len - sub_off);
            if do_cols {
                let bx0 = sub_off / BAND_ROWS;
                let bx1 = ((sub_off + slen) / BAND_ROWS).min(col_groups.len());
                for bx in bx0..bx1 {
                    if !col_groups[bx] {
                        continue;
                    }
                    let x0 = bx * BAND_ROWS;
                    let x1 = (x0 + BAND_ROWS).min(width);
                    let skip = row_blocks.is_some_and(|rb| {
                        let (bmin_u, bmax_u) = rb[bx];
                        can_skip_slice(
                            bmin_u,
                            bmax_u,
                            &mut col_lo[x0..x1],
                            &mut col_hi[x0..x1],
                            &col_watch[x0..x1],
                        )
                    });
                    if !skip {
                        scan_row_slice_step8_fast::<PAIR>(
                            plane,
                            y * width + x0,
                            width,
                            x1 - x0,
                            &mut col_lo[x0..x1],
                            &mut col_hi[x0..x1],
                            &mut col_watch[x0..x1],
                            &mut col_lanes[x0..x1],
                            peer_pool,
                            peer_used,
                            limits,
                            y,
                            0,
                            y,
                        );
                    }
                }
            }
            if do_dr {
                let d0 = d_dr_base + sub_off;
                if dr_prefix[d0 + slen] != dr_prefix[d0] {
                    let skip = row_blocks.is_some_and(|rb| {
                        let bx0 = (1 + sub_off) / BAND_ROWS;
                        let bx1 = (sub_off + slen + 7) / BAND_ROWS;
                        let mut bmin = u32::MAX;
                        let mut bmax = 0_u32;
                        for &(lo_b, hi_b) in &rb[bx0..=bx1] {
                            bmin = bmin.min(lo_b);
                            bmax = bmax.max(hi_b);
                        }
                        can_skip_slice(
                            bmin,
                            bmax,
                            &mut dr_lo[d0..d0 + slen],
                            &mut dr_hi[d0..d0 + slen],
                            &dr_watch[d0..d0 + slen],
                        )
                    });
                    if !skip {
                        scan_row_slice_step8_fast::<PAIR>(
                            plane,
                            y * width + 1 + sub_off,
                            width + 1,
                            slen,
                            &mut dr_lo[d0..d0 + slen],
                            &mut dr_hi[d0..d0 + slen],
                            &mut dr_watch[d0..d0 + slen],
                            &mut dr_lanes[d0..d0 + slen],
                            peer_pool,
                            peer_used,
                            limits,
                            sub_off + 1,
                            1,
                            y,
                        );
                    }
                }
            }
            if do_dl {
                let d0 = d_dl_base + sub_off;
                if dl_prefix[d0 + slen] != dl_prefix[d0] {
                    let skip = row_blocks.is_some_and(|rb| {
                        let bx0 = sub_off / BAND_ROWS;
                        let bx1 = (sub_off + slen + 6) / BAND_ROWS;
                        let mut bmin = u32::MAX;
                        let mut bmax = 0_u32;
                        for &(lo_b, hi_b) in &rb[bx0..=bx1] {
                            bmin = bmin.min(lo_b);
                            bmax = bmax.max(hi_b);
                        }
                        can_skip_slice(
                            bmin,
                            bmax,
                            &mut dl_lo[d0..d0 + slen],
                            &mut dl_hi[d0..d0 + slen],
                            &dl_watch[d0..d0 + slen],
                        )
                    });
                    if !skip {
                        scan_row_slice_step8_fast::<PAIR>(
                            plane,
                            y * width + 7 + sub_off,
                            width - 1,
                            slen,
                            &mut dl_lo[d0..d0 + slen],
                            &mut dl_hi[d0..d0 + slen],
                            &mut dl_watch[d0..d0 + slen],
                            &mut dl_lanes[d0..d0 + slen],
                            peer_pool,
                            peer_used,
                            limits,
                            width - 1 - (sub_off + 7),
                            2,
                            y,
                        );
                    }
                }
            }
            sub_off += SUB;
        }
        if do_cols {
            let tail_bx0 = mid_len / BAND_ROWS;
            for bx in tail_bx0..col_groups.len() {
                if !col_groups[bx] {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                let skip = row_blocks.is_some_and(|rb| {
                    let (bmin_u, bmax_u) = rb[bx];
                    can_skip_slice(
                        bmin_u,
                        bmax_u,
                        &mut col_lo[x0..x1],
                        &mut col_hi[x0..x1],
                        &col_watch[x0..x1],
                    )
                });
                if !skip {
                    scan_row_slice_step8_fast::<PAIR>(
                        plane,
                        y * width + x0,
                        width,
                        x1 - x0,
                        &mut col_lo[x0..x1],
                        &mut col_hi[x0..x1],
                        &mut col_watch[x0..x1],
                        &mut col_lanes[x0..x1],
                        peer_pool,
                        peer_used,
                        limits,
                        y,
                        0,
                        y,
                    );
                }
            }
        }
        if do_dr {
            for t in 0..8 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let prev_row = &plane[(row - 1) * width..row * width];
                let d0 = height - 1 - row;
                let v0 = row_slice[0].cast_signed();
                dr_lo[d0] = v0;
                dr_hi[d0] = v0;
                for x in 1..=t {
                    let d = d0 + x;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dr_lanes[d].take_pair(
                            x.min(row),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[d],
                            &mut dr_hi[d],
                            &mut dr_watch[d],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dr_lanes[d].take_single(
                            x.min(row),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[d],
                            &mut dr_hi[d],
                            limits,
                        );
                    }
                }
                for x in (width - 7 + t)..width {
                    let d = d0 + x;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dr_lanes[d].take_pair(
                            x.min(row),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[d],
                            &mut dr_hi[d],
                            &mut dr_watch[d],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dr_lanes[d].take_single(
                            x.min(row),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[d],
                            &mut dr_hi[d],
                            limits,
                        );
                    }
                }
            }
        }
        if do_dl {
            for t in 0..8 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let prev_row = &plane[(row - 1) * width..row * width];
                let d0 = row;
                let vlast = row_slice[width - 1].cast_signed();
                dl_lo[d0 + width - 1] = vlast;
                dl_hi[d0 + width - 1] = vlast;
                for x in 0..(7 - t) {
                    let d = d0 + x;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dl_lanes[d].take_pair(
                            row.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[d],
                            &mut dl_hi[d],
                            &mut dl_watch[d],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dl_lanes[d].take_single(
                            row.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[d],
                            &mut dl_hi[d],
                            limits,
                        );
                    }
                }
                for x in (width - 1 - t)..(width - 1) {
                    let d = d0 + x;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dl_lanes[d].take_pair(
                            row.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[d],
                            &mut dl_hi[d],
                            &mut dl_watch[d],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dl_lanes[d].take_single(
                            row.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[d],
                            &mut dl_hi[d],
                            limits,
                        );
                    }
                }
            }
        }
        y += 8;
    }

    while y < height {
        let row_slice = &plane[y * width..(y + 1) * width];
        let prev_row = &plane[(y - 1) * width..y * width];
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                for x in x0..x1 {
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        col_lanes[x].take_pair(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[x],
                            &mut col_hi[x],
                            &mut col_watch[x],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        col_lanes[x].take_single(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[x],
                            &mut col_hi[x],
                            limits,
                        );
                    }
                }
            }
        }
        if do_dr {
            let d0 = height - 1 - y;
            let v0 = row_slice[0].cast_signed();
            dr_lo[d0] = v0;
            dr_hi[d0] = v0;
            for x in 1..width {
                let d = d0 + x;
                if dr_prefix[d + 1] != dr_prefix[d] {
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dr_lanes[d].take_pair(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[d],
                            &mut dr_hi[d],
                            &mut dr_watch[d],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dr_lanes[d].take_single(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[d],
                            &mut dr_hi[d],
                            limits,
                        );
                    }
                }
            }
        }
        if do_dl {
            let d0 = y;
            let vlast = row_slice[width - 1].cast_signed();
            dl_lo[d0 + width - 1] = vlast;
            dl_hi[d0 + width - 1] = vlast;
            for x in 0..width - 1 {
                let d = d0 + x;
                if dl_prefix[d + 1] != dl_prefix[d] {
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dl_lanes[d].take_pair(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[d],
                            &mut dl_hi[d],
                            &mut dl_watch[d],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dl_lanes[d].take_single(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[d],
                            &mut dl_hi[d],
                            limits,
                        );
                    }
                }
            }
        }
        y += 1;
    }
}

/// 8-row batched strided lane scanner specialized for sampled/complement compact lanes:
/// - `MODE == 0`: even columns (`x % 2 == 0`), 8 lanes per 16 pixels (`[0,2,4,6,8,10,12,14]`)
/// - `MODE == 1`: diagonals with `d0 % 3 == 0` (`d % 3 != 2`), 8 lanes per 12 pixels (`[0,1,3,4,6,7,9,10]`)
/// - `MODE == 2`: diagonals with `d0 % 3 == 1` (`d % 3 != 2`), 8 lanes per 12 pixels (`[0,2,3,5,6,8,9,11]`)
/// - `MODE == 3`: odd columns (`x % 2 == 1`), 8 lanes per 16 pixels (`[1,3,5,7,9,11,13,15]`)
/// - `MODE == 4`: complement diagonals starting at `d0 % 3 == 2`, 8 lanes per 24 pixels (`[0,3,6,9,12,15,18,21]`)
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_bitwise_bool,
    reason = "8-row batched sampled/complement strided scanner preserving contiguous 8-lane SSE2 min/max"
)]
fn scan_row_slice_step8_sampled_fast<const PAIR: bool, const MODE: u8>(
    plane: &[u32],
    base: usize,
    stride: usize,
    px_len: usize,
    lo: &mut [i32],
    hi: &mut [i32],
    watch: &mut [u8],
    lanes: &mut [HotLane],
    peer_pool: &mut Vec<PeerLane>,
    peer_used: &mut usize,
    limits: FastLaneLimits,
    at0_base: usize,
    at0_mode: u8,
    y_val: usize,
) {
    const OFFSETS_EVEN: [usize; 8] = [0, 2, 4, 6, 8, 10, 12, 14];
    const OFFSETS_R0: [usize; 8] = [0, 1, 3, 4, 6, 7, 9, 10];
    const OFFSETS_R1: [usize; 8] = [0, 2, 3, 5, 6, 8, 9, 11];
    const OFFSETS_ODD: [usize; 8] = [1, 3, 5, 7, 9, 11, 13, 15];
    const OFFSETS_COMP: [usize; 8] = [0, 3, 6, 9, 12, 15, 18, 21];
    let offsets: [usize; 8] = match MODE {
        0 => OFFSETS_EVEN,
        1 => OFFSETS_R0,
        2 => OFFSETS_R1,
        3 => OFFSETS_ODD,
        _ => OFFSETS_COMP,
    };
    let chunk_px: usize = match MODE {
        0 | 3 => 16,
        1 | 2 => 12,
        _ => 24,
    };
    let at_for = |rel_x: usize| -> usize {
        match at0_mode {
            0 => at0_base,
            1 => (at0_base + rel_x).min(y_val),
            _ => (at0_base - rel_x).min(y_val),
        }
    };
    let no_dark_cap = PAIR && limits.dark == i32::MAX;
    let chunks = px_len / chunk_px;
    for chunk in 0..chunks {
        let px_off = chunk * chunk_px;
        let lane_off = chunk * 8;
        let mut lows: [i32; 8] = lo[lane_off..lane_off + 8].try_into().unwrap();
        let mut highs: [i32; 8] = hi[lane_off..lane_off + 8].try_into().unwrap();
        if MODE == 0 {
            for t in 0..8 {
                let s: &[u32; 16] = plane[base + t * stride + px_off..][..16]
                    .try_into()
                    .unwrap();
                let vals = [
                    s[0].cast_signed(),
                    s[2].cast_signed(),
                    s[4].cast_signed(),
                    s[6].cast_signed(),
                    s[8].cast_signed(),
                    s[10].cast_signed(),
                    s[12].cast_signed(),
                    s[14].cast_signed(),
                ];
                for k in 0..8 {
                    lows[k] = lows[k].min(vals[k]);
                    highs[k] = highs[k].max(vals[k]);
                }
            }
        } else if MODE == 3 {
            for t in 0..8 {
                let s: &[u32; 16] = plane[base + t * stride + px_off..][..16]
                    .try_into()
                    .unwrap();
                let vals = [
                    s[1].cast_signed(),
                    s[3].cast_signed(),
                    s[5].cast_signed(),
                    s[7].cast_signed(),
                    s[9].cast_signed(),
                    s[11].cast_signed(),
                    s[13].cast_signed(),
                    s[15].cast_signed(),
                ];
                for k in 0..8 {
                    lows[k] = lows[k].min(vals[k]);
                    highs[k] = highs[k].max(vals[k]);
                }
            }
        } else if MODE == 1 {
            for t in 0..8 {
                let s: &[u32; 12] = plane[base + t * stride + px_off..][..12]
                    .try_into()
                    .unwrap();
                let vals = [
                    s[0].cast_signed(),
                    s[1].cast_signed(),
                    s[3].cast_signed(),
                    s[4].cast_signed(),
                    s[6].cast_signed(),
                    s[7].cast_signed(),
                    s[9].cast_signed(),
                    s[10].cast_signed(),
                ];
                for k in 0..8 {
                    lows[k] = lows[k].min(vals[k]);
                    highs[k] = highs[k].max(vals[k]);
                }
            }
        } else if MODE == 2 {
            for t in 0..8 {
                let s: &[u32; 12] = plane[base + t * stride + px_off..][..12]
                    .try_into()
                    .unwrap();
                let vals = [
                    s[0].cast_signed(),
                    s[2].cast_signed(),
                    s[3].cast_signed(),
                    s[5].cast_signed(),
                    s[6].cast_signed(),
                    s[8].cast_signed(),
                    s[9].cast_signed(),
                    s[11].cast_signed(),
                ];
                for k in 0..8 {
                    lows[k] = lows[k].min(vals[k]);
                    highs[k] = highs[k].max(vals[k]);
                }
            }
        } else {
            for t in 0..8 {
                let s: &[u32; 24] = plane[base + t * stride + px_off..][..24]
                    .try_into()
                    .unwrap();
                let vals = [
                    s[0].cast_signed(),
                    s[3].cast_signed(),
                    s[6].cast_signed(),
                    s[9].cast_signed(),
                    s[12].cast_signed(),
                    s[15].cast_signed(),
                    s[18].cast_signed(),
                    s[21].cast_signed(),
                ];
                for k in 0..8 {
                    lows[k] = lows[k].min(vals[k]);
                    highs[k] = highs[k].max(vals[k]);
                }
            }
        }
        let mut mask = 0_u32;
        if no_dark_cap {
            for k in 0..8 {
                let crossing = highs[k] - lows[k] >= limits.change;
                mask |= u32::from(crossing) << k;
            }
        } else {
            for k in 0..8 {
                let crossing = (highs[k] - lows[k] >= limits.change) & (lows[k] <= limits.dark);
                mask |= u32::from(crossing) << k;
            }
        }
        if PAIR {
            let w8 = u64::from_ne_bytes(watch[lane_off..lane_off + 8].try_into().unwrap());
            if w8 != 0 {
                for k in 0..8 {
                    let wk = watch[lane_off + k];
                    let wake = (wk == 2) | ((wk == 1) & (lows[k] <= limits.peer));
                    mask |= u32::from(wake) << k;
                }
            }
        }
        while mask != 0 {
            let k = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let lidx = lane_off + k;
            let rel_x = px_off + offsets[k];
            let lane = &mut lanes[lidx];
            let (mut lower, mut upper) = (lo[lidx], hi[lidx]);
            let col_base = base + rel_x;
            if PAIR && lane.peer_idx != u32::MAX && !lane.synced {
                if !lane.dormant_peer {
                    let peer = &mut peer_pool[lane.peer_idx as usize];
                    let wlo = lows[k];
                    let whi = highs[k];
                    let w_cross = whi - wlo >= limits.change && wlo <= limits.dark;
                    if !w_cross {
                        let mut smin = i32::MAX;
                        let mut smax = i32::MIN;
                        let mut vals = [0_i32; 8];
                        for (t, dst) in vals.iter_mut().enumerate() {
                            let v = plane[col_base + t * stride].cast_signed();
                            *dst = v;
                            smin = smin.min(v);
                            smax = smax.max(v);
                        }
                        let plo = peer.peer_lo.min(smin);
                        let phi = peer.peer_hi.max(smax);
                        if phi - plo < limits.change || plo > limits.peer {
                            lane.store_diverged_peer(
                                wlo,
                                whi,
                                plo,
                                phi,
                                &mut lower,
                                &mut upper,
                                &mut watch[lidx],
                                peer,
                                limits,
                            );
                            lows[k] = lower;
                            highs[k] = upper;
                            continue;
                        }
                        let at0 = at_for(rel_x);
                        let prev0 = if at0 > 0 {
                            plane[col_base - stride]
                        } else {
                            vals[0].cast_unsigned()
                        };
                        lane.take_diverged_step8(
                            vals,
                            prev0,
                            at0,
                            &mut lower,
                            &mut upper,
                            &mut watch[lidx],
                            peer_pool,
                            limits,
                        );
                        lows[k] = lower;
                        highs[k] = upper;
                        continue;
                    }
                }
                let mut vals = [0_i32; 8];
                for (t, dst) in vals.iter_mut().enumerate() {
                    *dst = plane[col_base + t * stride].cast_signed();
                }
                let at0 = at_for(rel_x);
                let prev0 = if at0 > 0 {
                    plane[col_base - stride]
                } else {
                    vals[0].cast_unsigned()
                };
                lane.take_diverged_step8(
                    vals,
                    prev0,
                    at0,
                    &mut lower,
                    &mut upper,
                    &mut watch[lidx],
                    peer_pool,
                    limits,
                );
            } else {
                let at0 = at_for(rel_x);
                let mut prev_v = 0_u32;
                for t in 0..8 {
                    let vu = plane[col_base + t * stride];
                    let v = vu.cast_signed();
                    let nl = lower.min(v);
                    let nh = upper.max(v);
                    // Once the two rules part, `lower` and `upper` are those of the wider rule only,
                    // and the narrower one can have an edge where the wider one has none.
                    if (PAIR && !lane.synced) || (nh - nl >= limits.change && nl <= limits.dark) {
                        let prev = if t == 0 {
                            if at0 > 0 {
                                plane[col_base - stride]
                            } else {
                                vu
                            }
                        } else {
                            prev_v
                        };
                        if PAIR {
                            lane.take_pair(
                                at0 + t,
                                v,
                                prev,
                                &mut lower,
                                &mut upper,
                                &mut watch[lidx],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            lane.take_single(at0 + t, v, prev, &mut lower, &mut upper, limits);
                        }
                    } else {
                        lower = nl;
                        upper = nh;
                    }
                    prev_v = vu;
                }
            }
            lows[k] = lower;
            highs[k] = upper;
        }
        lo[lane_off..lane_off + 8].copy_from_slice(&lows);
        hi[lane_off..lane_off + 8].copy_from_slice(&highs);
    }
    let mut lidx = chunks * 8;
    for rel_x in chunks * chunk_px..px_len {
        let keep = match MODE {
            0 => (rel_x & 1) == 0,
            1 => (rel_x % 3) != 2,
            2 => ((rel_x + 1) % 3) != 2,
            3 => (rel_x & 1) == 1,
            _ => (rel_x % 3) == 0,
        };
        if !keep {
            continue;
        }
        let lane = &mut lanes[lidx];
        let col_base = base + rel_x;
        let at0 = at_for(rel_x);
        let mut prev = if at0 > 0 {
            plane[col_base - stride]
        } else {
            plane[col_base]
        };
        for t in 0..8 {
            let vu = plane[col_base + t * stride];
            let v = vu.cast_signed();
            if PAIR {
                lane.take_pair(
                    at0 + t,
                    v,
                    prev,
                    &mut lo[lidx],
                    &mut hi[lidx],
                    &mut watch[lidx],
                    peer_pool,
                    peer_used,
                    limits,
                );
            } else {
                lane.take_single(at0 + t, v, prev, &mut lo[lidx], &mut hi[lidx], limits);
            }
            prev = vu;
        }
        lidx += 1;
    }
}

/// Sampled-Line Coherence scanner: scans ONLY even columns (`x % 2 == 0`), `DR` diagonals with
/// `d % 3 != 2`, and `DL` diagonals with `d % 3 != 2` into compact slots of `scratch`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "single-pass fused row-major sampled scanner for Sampled-Line Coherence Theorem"
)]
pub(super) fn scan_cols_and_diags_sampled_fast<const PAIR: bool>(
    plane: &[u32],
    width: usize,
    height: usize,
    limits: FastLaneLimits,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    col_groups: &[bool],
    dr_groups: &[bool],
    dl_groups: &[bool],
    scratch: &mut FastRowMajorScratch,
) {
    const SUB: usize = 60;
    let n_col_slots = width.div_ceil(2);
    let n_diag = width + height - 1;
    let n_diag_slots = diag_slot_count(n_diag);
    let FastRowMajorScratch {
        col_lo,
        col_hi,
        col_watch,
        col_lanes,
        dr_lo,
        dr_hi,
        dr_watch,
        dr_lanes,
        dl_lo,
        dl_hi,
        dl_watch,
        dl_lanes,
        dr_prefix,
        dl_prefix,
        peer_pool,
        peer_used,
    } = scratch;
    *peer_used = 0;

    if do_cols {
        col_lo.resize(n_col_slots, 0);
        col_hi.resize(n_col_slots, 0);
        col_watch.resize(n_col_slots, 0);
        col_watch[..n_col_slots].fill(0);
        if col_lanes.len() < n_col_slots {
            col_lanes.resize_with(n_col_slots, HotLane::default);
        }
        for (bx, &active) in col_groups.iter().enumerate() {
            if !active {
                continue;
            }
            let x0 = bx * BAND_ROWS;
            let x1 = (x0 + BAND_ROWS).min(width);
            let mut x = x0 + (x0 & 1);
            while x < x1 {
                let s = x >> 1;
                let v = plane[x].cast_signed();
                col_lo[s] = v;
                col_hi[s] = v;
                col_lanes[s].reset();
                x += 2;
            }
        }
    }
    if do_dr {
        dr_lo.resize(n_diag_slots, 0);
        dr_hi.resize(n_diag_slots, 0);
        dr_watch.resize(n_diag_slots, 0);
        dr_watch[..n_diag_slots].fill(0);
        if dr_lanes.len() < n_diag_slots {
            dr_lanes.resize_with(n_diag_slots, HotLane::default);
        }
        dr_prefix.clear();
        dr_prefix.resize(n_diag + 1, 0_u32);
        for lane in &mut dr_lanes[..n_diag_slots] {
            if lane.edges.len() != 1
                || lane.peer_idx != u32::MAX
                || lane.wide_probed != 0
                || lane.peer_probed != 0
            {
                lane.reset();
            }
        }
        for line_index in 0..n_diag {
            if dr_groups[line_index / BAND_ROWS] {
                let d = Direction::DownRight.slot(line_index, width, height);
                if d % 3 != 2 {
                    dr_prefix[d + 1] = 1;
                }
            }
        }
        for d in 0..n_diag {
            dr_prefix[d + 1] += dr_prefix[d];
        }
        let d0 = height - 1;
        for (x, &sample) in plane[..width].iter().enumerate() {
            let d = d0 + x;
            if d % 3 != 2 {
                let s = diag_slot_count(d);
                let v = sample.cast_signed();
                dr_lo[s] = v;
                dr_hi[s] = v;
            }
        }
    }
    if do_dl {
        dl_lo.resize(n_diag_slots, 0);
        dl_hi.resize(n_diag_slots, 0);
        dl_watch.resize(n_diag_slots, 0);
        dl_watch[..n_diag_slots].fill(0);
        if dl_lanes.len() < n_diag_slots {
            dl_lanes.resize_with(n_diag_slots, HotLane::default);
        }
        dl_prefix.clear();
        dl_prefix.resize(n_diag + 1, 0_u32);
        for lane in &mut dl_lanes[..n_diag_slots] {
            if lane.edges.len() != 1
                || lane.peer_idx != u32::MAX
                || lane.wide_probed != 0
                || lane.peer_probed != 0
            {
                lane.reset();
            }
        }
        for line_index in 0..n_diag {
            if dl_groups[line_index / BAND_ROWS] && line_index % 3 != 2 {
                dl_prefix[line_index + 1] = 1;
            }
        }
        for d in 0..n_diag {
            dl_prefix[d + 1] += dl_prefix[d];
        }
        for (x, &sample) in plane[..width].iter().enumerate() {
            if x % 3 != 2 {
                let s = diag_slot_count(x);
                let v = sample.cast_signed();
                dl_lo[s] = v;
                dl_hi[s] = v;
            }
        }
    }

    let mut y = 1_usize;
    let align_end = height.min(8);
    while y < align_end {
        let row_slice = &plane[y * width..(y + 1) * width];
        let prev_row = &plane[(y - 1) * width..y * width];
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                let mut x = x0 + (x0 & 1);
                while x < x1 {
                    let s = x >> 1;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        col_lanes[s].take_pair(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[s],
                            &mut col_hi[s],
                            &mut col_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        col_lanes[s].take_single(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[s],
                            &mut col_hi[s],
                            limits,
                        );
                    }
                    x += 2;
                }
            }
        }
        if do_dr {
            let d0 = height - 1 - y;
            if d0 % 3 != 2 {
                let s0 = diag_slot_count(d0);
                let v0 = row_slice[0].cast_signed();
                dr_lo[s0] = v0;
                dr_hi[s0] = v0;
            }
            for x in 1..width {
                let d = d0 + x;
                if dr_prefix[d + 1] != dr_prefix[d] {
                    let s = diag_slot_count(d);
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dr_lanes[s].take_pair(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[s],
                            &mut dr_hi[s],
                            &mut dr_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dr_lanes[s].take_single(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[s],
                            &mut dr_hi[s],
                            limits,
                        );
                    }
                }
            }
        }
        if do_dl {
            let d0 = y;
            let dlast = d0 + width - 1;
            if dlast % 3 != 2 {
                let sl = diag_slot_count(dlast);
                let vlast = row_slice[width - 1].cast_signed();
                dl_lo[sl] = vlast;
                dl_hi[sl] = vlast;
            }
            for x in 0..width - 1 {
                let d = d0 + x;
                if dl_prefix[d + 1] != dl_prefix[d] {
                    let s = diag_slot_count(d);
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dl_lanes[s].take_pair(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[s],
                            &mut dl_hi[s],
                            &mut dl_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dl_lanes[s].take_single(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[s],
                            &mut dl_hi[s],
                            limits,
                        );
                    }
                }
            }
        }
        y += 1;
    }

    let can_skip_slice = |bmin_u: u32,
                          bmax_u: u32,
                          lo_slice: &mut [i32],
                          hi_slice: &mut [i32],
                          watch_slice: &[u8]|
     -> bool {
        if PAIR && watch_slice.iter().any(|&w| w != 0) {
            return false;
        }
        let bmin_i = bmin_u.cast_signed();
        let bmax_i = bmax_u.cast_signed();
        if bmax_i - bmin_i >= limits.change && (PAIR || bmin_i <= limits.dark) {
            return false;
        }
        let mut lo_min = i32::MAX;
        let mut lo_max = i32::MIN;
        let mut hi_min = i32::MAX;
        for (&l, &h) in lo_slice.iter().zip(hi_slice.iter()) {
            lo_min = lo_min.min(l);
            lo_max = lo_max.max(l);
            hi_min = hi_min.min(h);
        }
        if bmin_i >= lo_max
            && bmax_i <= hi_min
            && (bmax_i - bmin_i < limits.change || (!PAIR && lo_min > limits.dark))
        {
            return true;
        }
        if bmin_u == bmax_u {
            let mut any_cross = false;
            for (&l, &h) in lo_slice.iter().zip(hi_slice.iter()) {
                let nl = l.min(bmin_i);
                let nh = h.max(bmin_i);
                if nh - nl >= limits.change && nl <= limits.dark {
                    any_cross = true;
                    break;
                }
            }
            if !any_cross {
                for (l, h) in lo_slice.iter_mut().zip(hi_slice.iter_mut()) {
                    *l = (*l).min(bmin_i);
                    *h = (*h).max(bmin_i);
                }
                return true;
            }
        }
        false
    };

    while y + 8 <= height && width >= 16 {
        let mid_len = width - 8;
        let d_dr_base = height - 1 - y + 1;
        let d_dl_base = y + 7;
        let by = y / BAND_ROWS;
        let row_blocks = block_ranges.map(|r| &r[by * block_cols..(by + 1) * block_cols]);
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                let s0 = x0 >> 1;
                let s1 = x1.div_ceil(2);
                let skip = row_blocks.is_some_and(|rb| {
                    let (bmin_u, bmax_u) = rb[bx];
                    can_skip_slice(
                        bmin_u,
                        bmax_u,
                        &mut col_lo[s0..s1],
                        &mut col_hi[s0..s1],
                        &col_watch[s0..s1],
                    )
                });
                if !skip {
                    scan_row_slice_step8_sampled_fast::<PAIR, 0>(
                        plane,
                        y * width + x0,
                        width,
                        x1 - x0,
                        &mut col_lo[s0..s1],
                        &mut col_hi[s0..s1],
                        &mut col_watch[s0..s1],
                        &mut col_lanes[s0..s1],
                        peer_pool,
                        peer_used,
                        limits,
                        y,
                        0,
                        y,
                    );
                }
            }
        }
        let mut sub_off = 0_usize;
        while sub_off < mid_len {
            let slen = SUB.min(mid_len - sub_off);
            if do_dr {
                let d0 = d_dr_base + sub_off;
                if dr_prefix[d0 + slen] != dr_prefix[d0] {
                    let s0 = diag_slot_count(d0);
                    let s1 = diag_slot_count(d0 + slen);
                    let skip = row_blocks.is_some_and(|rb| {
                        let bx0 = (1 + sub_off) / BAND_ROWS;
                        let bx1 = (sub_off + slen + 7) / BAND_ROWS;
                        let mut bmin = u32::MAX;
                        let mut bmax = 0_u32;
                        for &(lo_b, hi_b) in &rb[bx0..=bx1] {
                            bmin = bmin.min(lo_b);
                            bmax = bmax.max(hi_b);
                        }
                        can_skip_slice(
                            bmin,
                            bmax,
                            &mut dr_lo[s0..s1],
                            &mut dr_hi[s0..s1],
                            &dr_watch[s0..s1],
                        )
                    });
                    if !skip {
                        let rem = d0 % 3;
                        if rem == 0 {
                            scan_row_slice_step8_sampled_fast::<PAIR, 1>(
                                plane,
                                y * width + 1 + sub_off,
                                width + 1,
                                slen,
                                &mut dr_lo[s0..s1],
                                &mut dr_hi[s0..s1],
                                &mut dr_watch[s0..s1],
                                &mut dr_lanes[s0..s1],
                                peer_pool,
                                peer_used,
                                limits,
                                sub_off + 1,
                                1,
                                y,
                            );
                        } else if rem == 1 {
                            scan_row_slice_step8_sampled_fast::<PAIR, 2>(
                                plane,
                                y * width + 1 + sub_off,
                                width + 1,
                                slen,
                                &mut dr_lo[s0..s1],
                                &mut dr_hi[s0..s1],
                                &mut dr_watch[s0..s1],
                                &mut dr_lanes[s0..s1],
                                peer_pool,
                                peer_used,
                                limits,
                                sub_off + 1,
                                1,
                                y,
                            );
                        } else if slen > 1 {
                            scan_row_slice_step8_sampled_fast::<PAIR, 1>(
                                plane,
                                y * width + 2 + sub_off,
                                width + 1,
                                slen - 1,
                                &mut dr_lo[s0..s1],
                                &mut dr_hi[s0..s1],
                                &mut dr_watch[s0..s1],
                                &mut dr_lanes[s0..s1],
                                peer_pool,
                                peer_used,
                                limits,
                                sub_off + 2,
                                1,
                                y,
                            );
                        }
                    }
                }
            }
            if do_dl {
                let d0 = d_dl_base + sub_off;
                if dl_prefix[d0 + slen] != dl_prefix[d0] {
                    let s0 = diag_slot_count(d0);
                    let s1 = diag_slot_count(d0 + slen);
                    let skip = row_blocks.is_some_and(|rb| {
                        let bx0 = sub_off / BAND_ROWS;
                        let bx1 = (sub_off + slen + 6) / BAND_ROWS;
                        let mut bmin = u32::MAX;
                        let mut bmax = 0_u32;
                        for &(lo_b, hi_b) in &rb[bx0..=bx1] {
                            bmin = bmin.min(lo_b);
                            bmax = bmax.max(hi_b);
                        }
                        can_skip_slice(
                            bmin,
                            bmax,
                            &mut dl_lo[s0..s1],
                            &mut dl_hi[s0..s1],
                            &dl_watch[s0..s1],
                        )
                    });
                    if !skip {
                        let rem = d0 % 3;
                        if rem == 0 {
                            scan_row_slice_step8_sampled_fast::<PAIR, 1>(
                                plane,
                                y * width + 7 + sub_off,
                                width - 1,
                                slen,
                                &mut dl_lo[s0..s1],
                                &mut dl_hi[s0..s1],
                                &mut dl_watch[s0..s1],
                                &mut dl_lanes[s0..s1],
                                peer_pool,
                                peer_used,
                                limits,
                                width - 1 - (sub_off + 7),
                                2,
                                y,
                            );
                        } else if rem == 1 {
                            scan_row_slice_step8_sampled_fast::<PAIR, 2>(
                                plane,
                                y * width + 7 + sub_off,
                                width - 1,
                                slen,
                                &mut dl_lo[s0..s1],
                                &mut dl_hi[s0..s1],
                                &mut dl_watch[s0..s1],
                                &mut dl_lanes[s0..s1],
                                peer_pool,
                                peer_used,
                                limits,
                                width - 1 - (sub_off + 7),
                                2,
                                y,
                            );
                        } else if slen > 1 {
                            scan_row_slice_step8_sampled_fast::<PAIR, 1>(
                                plane,
                                y * width + 8 + sub_off,
                                width - 1,
                                slen - 1,
                                &mut dl_lo[s0..s1],
                                &mut dl_hi[s0..s1],
                                &mut dl_watch[s0..s1],
                                &mut dl_lanes[s0..s1],
                                peer_pool,
                                peer_used,
                                limits,
                                width - 1 - (sub_off + 8),
                                2,
                                y,
                            );
                        }
                    }
                }
            }
            sub_off += SUB;
        }
        if do_dr {
            for t in 0..8 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let prev_row = &plane[(row - 1) * width..row * width];
                let d0 = height - 1 - row;
                if d0 % 3 != 2 {
                    let s0 = diag_slot_count(d0);
                    let v0 = row_slice[0].cast_signed();
                    dr_lo[s0] = v0;
                    dr_hi[s0] = v0;
                }
                for x in 1..=t {
                    let d = d0 + x;
                    if d % 3 != 2 {
                        let s = diag_slot_count(d);
                        let v = row_slice[x].cast_signed();
                        if PAIR {
                            dr_lanes[s].take_pair(
                                x.min(row),
                                v,
                                prev_row[x - 1],
                                &mut dr_lo[s],
                                &mut dr_hi[s],
                                &mut dr_watch[s],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            dr_lanes[s].take_single(
                                x.min(row),
                                v,
                                prev_row[x - 1],
                                &mut dr_lo[s],
                                &mut dr_hi[s],
                                limits,
                            );
                        }
                    }
                }
                for x in (width - 7 + t)..width {
                    let d = d0 + x;
                    if d % 3 != 2 {
                        let s = diag_slot_count(d);
                        let v = row_slice[x].cast_signed();
                        if PAIR {
                            dr_lanes[s].take_pair(
                                x.min(row),
                                v,
                                prev_row[x - 1],
                                &mut dr_lo[s],
                                &mut dr_hi[s],
                                &mut dr_watch[s],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            dr_lanes[s].take_single(
                                x.min(row),
                                v,
                                prev_row[x - 1],
                                &mut dr_lo[s],
                                &mut dr_hi[s],
                                limits,
                            );
                        }
                    }
                }
            }
        }
        if do_dl {
            for t in 0..8 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let prev_row = &plane[(row - 1) * width..row * width];
                let d0 = row;
                let dlast = d0 + width - 1;
                if dlast % 3 != 2 {
                    let sl = diag_slot_count(dlast);
                    let vlast = row_slice[width - 1].cast_signed();
                    dl_lo[sl] = vlast;
                    dl_hi[sl] = vlast;
                }
                for x in 0..(7 - t) {
                    let d = d0 + x;
                    if d % 3 != 2 {
                        let s = diag_slot_count(d);
                        let v = row_slice[x].cast_signed();
                        if PAIR {
                            dl_lanes[s].take_pair(
                                row.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut dl_lo[s],
                                &mut dl_hi[s],
                                &mut dl_watch[s],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            dl_lanes[s].take_single(
                                row.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut dl_lo[s],
                                &mut dl_hi[s],
                                limits,
                            );
                        }
                    }
                }
                for x in (width - 1 - t)..(width - 1) {
                    let d = d0 + x;
                    if d % 3 != 2 {
                        let s = diag_slot_count(d);
                        let v = row_slice[x].cast_signed();
                        if PAIR {
                            dl_lanes[s].take_pair(
                                row.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut dl_lo[s],
                                &mut dl_hi[s],
                                &mut dl_watch[s],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            dl_lanes[s].take_single(
                                row.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut dl_lo[s],
                                &mut dl_hi[s],
                                limits,
                            );
                        }
                    }
                }
            }
        }
        y += 8;
    }

    while y < height {
        let row_slice = &plane[y * width..(y + 1) * width];
        let prev_row = &plane[(y - 1) * width..y * width];
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                let mut x = x0 + (x0 & 1);
                while x < x1 {
                    let s = x >> 1;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        col_lanes[s].take_pair(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[s],
                            &mut col_hi[s],
                            &mut col_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        col_lanes[s].take_single(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[s],
                            &mut col_hi[s],
                            limits,
                        );
                    }
                    x += 2;
                }
            }
        }
        if do_dr {
            let d0 = height - 1 - y;
            if d0 % 3 != 2 {
                let s0 = diag_slot_count(d0);
                let v0 = row_slice[0].cast_signed();
                dr_lo[s0] = v0;
                dr_hi[s0] = v0;
            }
            for x in 1..width {
                let d = d0 + x;
                if dr_prefix[d + 1] != dr_prefix[d] {
                    let s = diag_slot_count(d);
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dr_lanes[s].take_pair(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[s],
                            &mut dr_hi[s],
                            &mut dr_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dr_lanes[s].take_single(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[s],
                            &mut dr_hi[s],
                            limits,
                        );
                    }
                }
            }
        }
        if do_dl {
            let d0 = y;
            let dlast = d0 + width - 1;
            if dlast % 3 != 2 {
                let sl = diag_slot_count(dlast);
                let vlast = row_slice[width - 1].cast_signed();
                dl_lo[sl] = vlast;
                dl_hi[sl] = vlast;
            }
            for x in 0..width - 1 {
                let d = d0 + x;
                if dl_prefix[d + 1] != dl_prefix[d] {
                    let s = diag_slot_count(d);
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dl_lanes[s].take_pair(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[s],
                            &mut dl_hi[s],
                            &mut dl_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dl_lanes[s].take_single(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[s],
                            &mut dl_hi[s],
                            limits,
                        );
                    }
                }
            }
        }
        y += 1;
    }
}

/// Complement scanner invoked ONLY when the Sampled-Line Coherence pre-pass exceeds the area limit:
/// scans ONLY the remaining odd columns (`x % 2 == 1`) into `[n_col_even..width]` and complement
/// diagonals (`d % 3 == 2`) into `[n_diag_sampled..n_diag]`, preserving all Pass-1 sampled lanes
/// and `peer_pool[0..*peer_used]` so ZERO lines are ever scanned or probed twice!
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "complement half of sampled-line scan avoiding double work on textured frames"
)]
pub(super) fn scan_cols_and_diags_complement_fast<const PAIR: bool>(
    plane: &[u32],
    width: usize,
    height: usize,
    limits: FastLaneLimits,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    do_cols: bool,
    do_dr: bool,
    do_dl: bool,
    col_groups: &[bool],
    dr_groups: &[bool],
    dl_groups: &[bool],
    scratch: &mut FastRowMajorScratch,
) {
    const SUB: usize = 72;
    let n_col_even = width.div_ceil(2);
    let n_diag = width + height - 1;
    let n_diag_sampled = diag_slot_count(n_diag);
    let FastRowMajorScratch {
        col_lo,
        col_hi,
        col_watch,
        col_lanes,
        dr_lo,
        dr_hi,
        dr_watch,
        dr_lanes,
        dl_lo,
        dl_hi,
        dl_watch,
        dl_lanes,
        dr_prefix,
        dl_prefix,
        peer_pool,
        peer_used,
    } = scratch;

    if do_cols {
        col_lo.resize(width, 0);
        col_hi.resize(width, 0);
        col_watch.resize(width, 0);
        col_watch[n_col_even..width].fill(0);
        if col_lanes.len() < width {
            col_lanes.resize_with(width, HotLane::default);
        }
        for (bx, &active) in col_groups.iter().enumerate() {
            if !active {
                continue;
            }
            let x0 = bx * BAND_ROWS;
            let x1 = (x0 + BAND_ROWS).min(width);
            let mut x = x0 + usize::from((x0 & 1) == 0);
            while x < x1 {
                let s = n_col_even + (x >> 1);
                let v = plane[x].cast_signed();
                col_lo[s] = v;
                col_hi[s] = v;
                col_lanes[s].reset();
                x += 2;
            }
        }
    }
    if do_dr {
        dr_lo.resize(n_diag, 0);
        dr_hi.resize(n_diag, 0);
        dr_watch.resize(n_diag, 0);
        dr_watch[n_diag_sampled..n_diag].fill(0);
        if dr_lanes.len() < n_diag {
            dr_lanes.resize_with(n_diag, HotLane::default);
        }
        dr_prefix.clear();
        dr_prefix.resize(n_diag + 1, 0_u32);
        for lane in &mut dr_lanes[n_diag_sampled..n_diag] {
            if lane.edges.len() != 1
                || lane.peer_idx != u32::MAX
                || lane.wide_probed != 0
                || lane.peer_probed != 0
            {
                lane.reset();
            }
        }
        for line_index in 0..n_diag {
            if dr_groups[line_index / BAND_ROWS] {
                let d = Direction::DownRight.slot(line_index, width, height);
                if d % 3 == 2 {
                    dr_prefix[d + 1] = 1;
                }
            }
        }
        for d in 0..n_diag {
            dr_prefix[d + 1] += dr_prefix[d];
        }
        let d0 = height - 1;
        for (x, &sample) in plane[..width].iter().enumerate() {
            let d = d0 + x;
            if d % 3 == 2 {
                let s = n_diag_sampled + d / 3;
                let v = sample.cast_signed();
                dr_lo[s] = v;
                dr_hi[s] = v;
            }
        }
    }
    if do_dl {
        dl_lo.resize(n_diag, 0);
        dl_hi.resize(n_diag, 0);
        dl_watch.resize(n_diag, 0);
        dl_watch[n_diag_sampled..n_diag].fill(0);
        if dl_lanes.len() < n_diag {
            dl_lanes.resize_with(n_diag, HotLane::default);
        }
        dl_prefix.clear();
        dl_prefix.resize(n_diag + 1, 0_u32);
        for lane in &mut dl_lanes[n_diag_sampled..n_diag] {
            if lane.edges.len() != 1
                || lane.peer_idx != u32::MAX
                || lane.wide_probed != 0
                || lane.peer_probed != 0
            {
                lane.reset();
            }
        }
        for line_index in 0..n_diag {
            if dl_groups[line_index / BAND_ROWS] && line_index % 3 == 2 {
                dl_prefix[line_index + 1] = 1;
            }
        }
        for d in 0..n_diag {
            dl_prefix[d + 1] += dl_prefix[d];
        }
        for (x, &sample) in plane[..width].iter().enumerate() {
            if x % 3 == 2 {
                let s = n_diag_sampled + x / 3;
                let v = sample.cast_signed();
                dl_lo[s] = v;
                dl_hi[s] = v;
            }
        }
    }

    let mut y = 1_usize;
    let align_end = height.min(8);
    while y < align_end {
        let row_slice = &plane[y * width..(y + 1) * width];
        let prev_row = &plane[(y - 1) * width..y * width];
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                let mut x = x0 + usize::from((x0 & 1) == 0);
                while x < x1 {
                    let s = n_col_even + (x >> 1);
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        col_lanes[s].take_pair(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[s],
                            &mut col_hi[s],
                            &mut col_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        col_lanes[s].take_single(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[s],
                            &mut col_hi[s],
                            limits,
                        );
                    }
                    x += 2;
                }
            }
        }
        if do_dr {
            let d0 = height - 1 - y;
            if d0 % 3 == 2 {
                let s0 = n_diag_sampled + d0 / 3;
                let v0 = row_slice[0].cast_signed();
                dr_lo[s0] = v0;
                dr_hi[s0] = v0;
            }
            for x in 1..width {
                let d = d0 + x;
                if dr_prefix[d + 1] != dr_prefix[d] {
                    let s = n_diag_sampled + d / 3;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dr_lanes[s].take_pair(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[s],
                            &mut dr_hi[s],
                            &mut dr_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dr_lanes[s].take_single(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[s],
                            &mut dr_hi[s],
                            limits,
                        );
                    }
                }
            }
        }
        if do_dl {
            let d0 = y;
            let dlast = d0 + width - 1;
            if dlast % 3 == 2 {
                let sl = n_diag_sampled + dlast / 3;
                let vlast = row_slice[width - 1].cast_signed();
                dl_lo[sl] = vlast;
                dl_hi[sl] = vlast;
            }
            for x in 0..width - 1 {
                let d = d0 + x;
                if dl_prefix[d + 1] != dl_prefix[d] {
                    let s = n_diag_sampled + d / 3;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dl_lanes[s].take_pair(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[s],
                            &mut dl_hi[s],
                            &mut dl_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dl_lanes[s].take_single(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[s],
                            &mut dl_hi[s],
                            limits,
                        );
                    }
                }
            }
        }
        y += 1;
    }

    let can_skip_slice = |bmin_u: u32,
                          bmax_u: u32,
                          lo_slice: &mut [i32],
                          hi_slice: &mut [i32],
                          watch_slice: &[u8]|
     -> bool {
        if PAIR && watch_slice.iter().any(|&w| w != 0) {
            return false;
        }
        let bmin_i = bmin_u.cast_signed();
        let bmax_i = bmax_u.cast_signed();
        if bmax_i - bmin_i >= limits.change && (PAIR || bmin_i <= limits.dark) {
            return false;
        }
        let mut lo_min = i32::MAX;
        let mut lo_max = i32::MIN;
        let mut hi_min = i32::MAX;
        for (&l, &h) in lo_slice.iter().zip(hi_slice.iter()) {
            lo_min = lo_min.min(l);
            lo_max = lo_max.max(l);
            hi_min = hi_min.min(h);
        }
        if bmin_i >= lo_max
            && bmax_i <= hi_min
            && (bmax_i - bmin_i < limits.change || (!PAIR && lo_min > limits.dark))
        {
            return true;
        }
        if bmin_u == bmax_u {
            let mut any_cross = false;
            for (&l, &h) in lo_slice.iter().zip(hi_slice.iter()) {
                let nl = l.min(bmin_i);
                let nh = h.max(bmin_i);
                if nh - nl >= limits.change && nl <= limits.dark {
                    any_cross = true;
                    break;
                }
            }
            if !any_cross {
                for (l, h) in lo_slice.iter_mut().zip(hi_slice.iter_mut()) {
                    *l = (*l).min(bmin_i);
                    *h = (*h).max(bmin_i);
                }
                return true;
            }
        }
        false
    };

    while y + 8 <= height && width >= 16 {
        let mid_len = width - 8;
        let d_dr_base = height - 1 - y + 1;
        let d_dl_base = y + 7;
        let by = y / BAND_ROWS;
        let row_blocks = block_ranges.map(|r| &r[by * block_cols..(by + 1) * block_cols]);
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                let s0 = n_col_even + (x0 >> 1);
                let s1 = n_col_even + (x1 >> 1);
                if s0 >= s1 {
                    continue;
                }
                let skip = row_blocks.is_some_and(|rb| {
                    let (bmin_u, bmax_u) = rb[bx];
                    can_skip_slice(
                        bmin_u,
                        bmax_u,
                        &mut col_lo[s0..s1],
                        &mut col_hi[s0..s1],
                        &col_watch[s0..s1],
                    )
                });
                if !skip {
                    scan_row_slice_step8_sampled_fast::<PAIR, 3>(
                        plane,
                        y * width + x0,
                        width,
                        x1 - x0,
                        &mut col_lo[s0..s1],
                        &mut col_hi[s0..s1],
                        &mut col_watch[s0..s1],
                        &mut col_lanes[s0..s1],
                        peer_pool,
                        peer_used,
                        limits,
                        y,
                        0,
                        y,
                    );
                }
            }
        }
        let mut sub_off = 0_usize;
        while sub_off < mid_len {
            let slen = SUB.min(mid_len - sub_off);
            if do_dr {
                let d0 = d_dr_base + sub_off;
                if dr_prefix[d0 + slen] != dr_prefix[d0] {
                    let s0 = n_diag_sampled + d0 / 3;
                    let s1 = n_diag_sampled + (d0 + slen) / 3;
                    let skip = row_blocks.is_some_and(|rb| {
                        let bx0 = (1 + sub_off) / BAND_ROWS;
                        let bx1 = (sub_off + slen + 7) / BAND_ROWS;
                        let mut bmin = u32::MAX;
                        let mut bmax = 0_u32;
                        for &(lo_b, hi_b) in &rb[bx0..=bx1] {
                            bmin = bmin.min(lo_b);
                            bmax = bmax.max(hi_b);
                        }
                        can_skip_slice(
                            bmin,
                            bmax,
                            &mut dr_lo[s0..s1],
                            &mut dr_hi[s0..s1],
                            &dr_watch[s0..s1],
                        )
                    });
                    if !skip {
                        let skip_lead = 2 - (d0 % 3);
                        if slen > skip_lead {
                            scan_row_slice_step8_sampled_fast::<PAIR, 4>(
                                plane,
                                y * width + 1 + sub_off + skip_lead,
                                width + 1,
                                slen - skip_lead,
                                &mut dr_lo[s0..s1],
                                &mut dr_hi[s0..s1],
                                &mut dr_watch[s0..s1],
                                &mut dr_lanes[s0..s1],
                                peer_pool,
                                peer_used,
                                limits,
                                sub_off + 1 + skip_lead,
                                1,
                                y,
                            );
                        }
                    }
                }
            }
            if do_dl {
                let d0 = d_dl_base + sub_off;
                if dl_prefix[d0 + slen] != dl_prefix[d0] {
                    let s0 = n_diag_sampled + d0 / 3;
                    let s1 = n_diag_sampled + (d0 + slen) / 3;
                    let skip = row_blocks.is_some_and(|rb| {
                        let bx0 = sub_off / BAND_ROWS;
                        let bx1 = (sub_off + slen + 6) / BAND_ROWS;
                        let mut bmin = u32::MAX;
                        let mut bmax = 0_u32;
                        for &(lo_b, hi_b) in &rb[bx0..=bx1] {
                            bmin = bmin.min(lo_b);
                            bmax = bmax.max(hi_b);
                        }
                        can_skip_slice(
                            bmin,
                            bmax,
                            &mut dl_lo[s0..s1],
                            &mut dl_hi[s0..s1],
                            &dl_watch[s0..s1],
                        )
                    });
                    if !skip {
                        let skip_lead = 2 - (d0 % 3);
                        if slen > skip_lead {
                            scan_row_slice_step8_sampled_fast::<PAIR, 4>(
                                plane,
                                y * width + 7 + sub_off + skip_lead,
                                width - 1,
                                slen - skip_lead,
                                &mut dl_lo[s0..s1],
                                &mut dl_hi[s0..s1],
                                &mut dl_watch[s0..s1],
                                &mut dl_lanes[s0..s1],
                                peer_pool,
                                peer_used,
                                limits,
                                width - 1 - (sub_off + 7 + skip_lead),
                                2,
                                y,
                            );
                        }
                    }
                }
            }
            sub_off += SUB;
        }
        if do_dr {
            for t in 0..8 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let prev_row = &plane[(row - 1) * width..row * width];
                let d0 = height - 1 - row;
                if d0 % 3 == 2 {
                    let s0 = n_diag_sampled + d0 / 3;
                    let v0 = row_slice[0].cast_signed();
                    dr_lo[s0] = v0;
                    dr_hi[s0] = v0;
                }
                for x in 1..=t {
                    let d = d0 + x;
                    if d % 3 == 2 {
                        let s = n_diag_sampled + d / 3;
                        let v = row_slice[x].cast_signed();
                        if PAIR {
                            dr_lanes[s].take_pair(
                                x.min(row),
                                v,
                                prev_row[x - 1],
                                &mut dr_lo[s],
                                &mut dr_hi[s],
                                &mut dr_watch[s],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            dr_lanes[s].take_single(
                                x.min(row),
                                v,
                                prev_row[x - 1],
                                &mut dr_lo[s],
                                &mut dr_hi[s],
                                limits,
                            );
                        }
                    }
                }
                for x in (width - 7 + t)..width {
                    let d = d0 + x;
                    if d % 3 == 2 {
                        let s = n_diag_sampled + d / 3;
                        let v = row_slice[x].cast_signed();
                        if PAIR {
                            dr_lanes[s].take_pair(
                                x.min(row),
                                v,
                                prev_row[x - 1],
                                &mut dr_lo[s],
                                &mut dr_hi[s],
                                &mut dr_watch[s],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            dr_lanes[s].take_single(
                                x.min(row),
                                v,
                                prev_row[x - 1],
                                &mut dr_lo[s],
                                &mut dr_hi[s],
                                limits,
                            );
                        }
                    }
                }
            }
        }
        if do_dl {
            for t in 0..8 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let prev_row = &plane[(row - 1) * width..row * width];
                let d0 = row;
                let dlast = d0 + width - 1;
                if dlast % 3 == 2 {
                    let sl = n_diag_sampled + dlast / 3;
                    let vlast = row_slice[width - 1].cast_signed();
                    dl_lo[sl] = vlast;
                    dl_hi[sl] = vlast;
                }
                for x in 0..(7 - t) {
                    let d = d0 + x;
                    if d % 3 == 2 {
                        let s = n_diag_sampled + d / 3;
                        let v = row_slice[x].cast_signed();
                        if PAIR {
                            dl_lanes[s].take_pair(
                                row.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut dl_lo[s],
                                &mut dl_hi[s],
                                &mut dl_watch[s],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            dl_lanes[s].take_single(
                                row.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut dl_lo[s],
                                &mut dl_hi[s],
                                limits,
                            );
                        }
                    }
                }
                for x in (width - 1 - t)..(width - 1) {
                    let d = d0 + x;
                    if d % 3 == 2 {
                        let s = n_diag_sampled + d / 3;
                        let v = row_slice[x].cast_signed();
                        if PAIR {
                            dl_lanes[s].take_pair(
                                row.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut dl_lo[s],
                                &mut dl_hi[s],
                                &mut dl_watch[s],
                                peer_pool,
                                peer_used,
                                limits,
                            );
                        } else {
                            dl_lanes[s].take_single(
                                row.min(width - 1 - x),
                                v,
                                prev_row[x + 1],
                                &mut dl_lo[s],
                                &mut dl_hi[s],
                                limits,
                            );
                        }
                    }
                }
            }
        }
        y += 8;
    }

    while y < height {
        let row_slice = &plane[y * width..(y + 1) * width];
        let prev_row = &plane[(y - 1) * width..y * width];
        if do_cols {
            for (bx, &active) in col_groups.iter().enumerate() {
                if !active {
                    continue;
                }
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                let mut x = x0 + usize::from((x0 & 1) == 0);
                while x < x1 {
                    let s = n_col_even + (x >> 1);
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        col_lanes[s].take_pair(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[s],
                            &mut col_hi[s],
                            &mut col_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        col_lanes[s].take_single(
                            y,
                            v,
                            prev_row[x],
                            &mut col_lo[s],
                            &mut col_hi[s],
                            limits,
                        );
                    }
                    x += 2;
                }
            }
        }
        if do_dr {
            let d0 = height - 1 - y;
            if d0 % 3 == 2 {
                let s0 = n_diag_sampled + d0 / 3;
                let v0 = row_slice[0].cast_signed();
                dr_lo[s0] = v0;
                dr_hi[s0] = v0;
            }
            for x in 1..width {
                let d = d0 + x;
                if dr_prefix[d + 1] != dr_prefix[d] {
                    let s = n_diag_sampled + d / 3;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dr_lanes[s].take_pair(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[s],
                            &mut dr_hi[s],
                            &mut dr_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dr_lanes[s].take_single(
                            x.min(y),
                            v,
                            prev_row[x - 1],
                            &mut dr_lo[s],
                            &mut dr_hi[s],
                            limits,
                        );
                    }
                }
            }
        }
        if do_dl {
            let d0 = y;
            let dlast = d0 + width - 1;
            if dlast % 3 == 2 {
                let sl = n_diag_sampled + dlast / 3;
                let vlast = row_slice[width - 1].cast_signed();
                dl_lo[sl] = vlast;
                dl_hi[sl] = vlast;
            }
            for x in 0..width - 1 {
                let d = d0 + x;
                if dl_prefix[d + 1] != dl_prefix[d] {
                    let s = n_diag_sampled + d / 3;
                    let v = row_slice[x].cast_signed();
                    if PAIR {
                        dl_lanes[s].take_pair(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[s],
                            &mut dl_hi[s],
                            &mut dl_watch[s],
                            peer_pool,
                            peer_used,
                            limits,
                        );
                    } else {
                        dl_lanes[s].take_single(
                            y.min(width - 1 - x),
                            v,
                            prev_row[x + 1],
                            &mut dl_lo[s],
                            &mut dl_hi[s],
                            limits,
                        );
                    }
                }
            }
        }
        y += 1;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::{
        BAND_ROWS, Direction, FastEdge, FastLaneLimits, FastRowMajorScratch,
        scan_cols_and_diags_complement_fast, scan_cols_and_diags_row_major_fast,
        scan_cols_and_diags_sampled_fast,
    };
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;

    /// The levels above which the darker side counts for the wider and for the narrower rule, in
    /// units: those of NHK/JBA beside ITU-R on SDR content, and a pair where both end.
    pub(in crate::pattern) const DARK_LIMITS: [[u32; 2]; 2] = [
        [u32::MAX, 160 * LUMINANCE_UNITS_PER_CD_M2 - 1],
        [
            180 * LUMINANCE_UNITS_PER_CD_M2 - 1,
            150 * LUMINANCE_UNITS_PER_CD_M2 - 1,
        ],
    ];
    pub(in crate::pattern) const CHANGE: u32 = 20 * LUMINANCE_UNITS_PER_CD_M2;

    /// Random levels from 120 cd/m² to `brightest`, which often stay for a few samples along the
    /// lines of `direction`. Many edges go over a level between light and dark, such as 200, 177
    /// and 159 cd/m², where the wider rule has its edge a sample before the narrower one.
    pub(in crate::pattern) fn soft_lines(
        direction: Direction,
        width: usize,
        height: usize,
        brightest: u32,
        seed: u32,
    ) -> Vec<u32> {
        let levels = [
            120, 135, 141, 145, 157, 159, 160, 163, 177, 179, 181, 200, brightest,
        ];
        let mut state = 0x2545_F491 ^ seed.wrapping_mul(0x9E37_79B9);
        let mut below = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 8) as usize % limit
        };
        let mut plane = vec![0; width * height];
        for y in 0..height {
            for x in 0..width {
                let before = match direction {
                    Direction::Rows => (x > 0).then(|| (x - 1, y)),
                    Direction::Columns => (y > 0).then(|| (x, y - 1)),
                    Direction::DownRight => (x > 0 && y > 0).then(|| (x - 1, y - 1)),
                    Direction::DownLeft => (x + 1 < width && y > 0).then(|| (x + 1, y - 1)),
                };
                plane[y * width + x] = match before {
                    Some((x, y)) if below(3) == 0 => plane[y * width + x],
                    _ => {
                        let level = levels[below(levels.len())] * LUMINANCE_UNITS_PER_CD_M2;
                        level - [0, 0, 1, 255, 256][below(5)]
                    }
                };
            }
        }
        plane
    }

    /// The lowest and the highest level of each block.
    pub(in crate::pattern) fn block_ranges(plane: &[u32], width: usize) -> Vec<(u32, u32)> {
        let block_cols = width.div_ceil(BAND_ROWS);
        let height = plane.len() / width;
        let mut ranges = vec![(u32::MAX, 0); block_cols * height.div_ceil(BAND_ROWS)];
        for (at, &level) in plane.iter().enumerate() {
            let block = at / width / BAND_ROWS * block_cols + at % width / BAND_ROWS;
            ranges[block].0 = ranges[block].0.min(level);
            ranges[block].1 = ranges[block].1.max(level);
        }
        ranges
    }

    /// The edges of a line for one rule, and the end of the last stripe that its next edge needs.
    type Found = (Vec<FastEdge>, Option<i32>);

    fn found(edges: &[FastEdge], lo: i32, hi: i32) -> Found {
        let last = edges[1..].last();
        let end = last.map(|edge| if edge.rising() { hi } else { lo });
        (edges.to_vec(), end)
    }

    type Scan = fn(
        &[u32],
        usize,
        usize,
        FastLaneLimits,
        Option<&[(u32, u32)]>,
        usize,
        bool,
        bool,
        bool,
        &[bool],
        &[bool],
        &[bool],
        &mut FastRowMajorScratch,
    );

    /// Scans the columns and the diagonals, in one pass or in the two that share the lines. Gives
    /// what the wider and the narrower rule find on each line, and how many lines the two rules
    /// read apart.
    fn scan<const PAIR: bool>(
        plane: &[u32],
        width: usize,
        limits: FastLaneLimits,
        blocks: Option<&[(u32, u32)]>,
        passes: usize,
    ) -> ([Vec<Found>; 2], usize) {
        let height = plane.len() / width;
        let diagonals = width + height - 1;
        let block_cols = width.div_ceil(BAND_ROWS);
        let columns = vec![true; block_cols];
        let groups = vec![true; diagonals.div_ceil(BAND_ROWS)];
        let mut scratch = FastRowMajorScratch::default();
        let scans: &[Scan] = if passes == 1 {
            &[scan_cols_and_diags_row_major_fast::<PAIR>]
        } else {
            &[
                scan_cols_and_diags_sampled_fast::<PAIR>,
                scan_cols_and_diags_complement_fast::<PAIR>,
            ]
        };
        for scan in scans {
            scan(
                plane,
                width,
                height,
                limits,
                blocks,
                block_cols,
                true,
                true,
                true,
                &columns,
                &groups,
                &groups,
                &mut scratch,
            );
        }
        let mut lines = [Vec::new(), Vec::new()];
        let mut apart = 0;
        for (direction, count) in [
            (Direction::Columns, width),
            (Direction::DownRight, diagonals),
            (Direction::DownLeft, diagonals),
        ] {
            for slot in 0..count {
                let (lane, lo, hi, peers) = scratch.lane_and_bounds(direction, slot);
                let (wide_lo, wide_hi, lo, hi) = lane.final_bounds(lo, hi, peers);
                let narrow = match lane.peer_idx {
                    u32::MAX => &lane.edges,
                    index => &peers[index as usize].edges,
                };
                apart += usize::from(lane.peer_idx != u32::MAX);
                lines[0].push(found(&lane.edges, wide_lo, wide_hi));
                lines[1].push(found(narrow, lo, hi));
            }
        }
        (lines, apart)
    }

    /// One scan reads a line for two rules at once. Each rule must get the edges it finds alone,
    /// also after the first edge that only the wider rule has.
    #[test]
    fn each_of_two_rules_gets_the_edges_it_finds_alone() {
        let mut apart = 0;
        for (seed, &direction) in (0..).zip(&[
            Direction::Columns,
            Direction::DownRight,
            Direction::DownLeft,
            Direction::Rows,
        ]) {
            // This scan also takes the levels from 255 cd/m² on, which the one with 16 bits can't hold.
            for (width, height, brightest) in [(61, 41, 200), (97, 83, 200), (160, 57, 257)] {
                let plane = soft_lines(direction, width, height, brightest, seed);
                let ranges = block_ranges(&plane, width);
                for [wide, narrow] in DARK_LIMITS {
                    for (passes, blocks) in [(1, false), (1, true), (2, false), (2, true)] {
                        let blocks = blocks.then_some(ranges.as_slice());
                        let both = FastLaneLimits::new(CHANGE, wide, narrow);
                        let (both, parted) = scan::<true>(&plane, width, both, blocks, passes);
                        apart += parted;
                        for (rule, dark) in [wide, narrow].into_iter().enumerate() {
                            let alone = FastLaneLimits::new(CHANGE, dark, u32::MAX);
                            let ([alone, _], _) =
                                scan::<false>(&plane, width, alone, blocks, passes);
                            for (slot, (both, alone)) in both[rule].iter().zip(&alone).enumerate() {
                                assert_eq!(
                                    both,
                                    alone,
                                    "rule {rule}, line {slot} of {width}x{height}, stripes along \
                                     {direction:?}, {passes} passes, blocks: {}",
                                    blocks.is_some()
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(apart > 10_000, "the rules part on {apart} lines only");
    }
}
