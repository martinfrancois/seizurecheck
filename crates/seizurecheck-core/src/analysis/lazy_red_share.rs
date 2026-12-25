//! Lazy Pass-2 evaluation for 8-bit `OfcomTable` `RedShare` cohorts (`Ofcom Annex 1` and
//! `ISO 9241-391`).
//!
//! During Pass 1, `OfcomTable` `RedShare8` is completely skipped (saving its `ShareStates` RAM,
//! its per-frame compute, and eliminating `OfcomTable`'s non-zero black voltage lift from
//! poisoning paired `BT.1886` `RedShare8`). Instead Pass 1 records only the per-frame count of
//! `OfcomTable` saturated-red pixels (already computed in L1D), `window_from`, and any
//! `merge_from` / Pass-1 red failure frames.
//!
//! After Pass 1 ends (and online during Pass 1):
//! - **Level 0 (Theorem 1 + Exact 1-Bit Pixel Changing-Red Gate — Zero-I/O)**: Every live cohort
//!   record at frame `T` requires `origin_frame >= window_from(T)`, so every pixel in the cohort
//!   was saturated red on at least one frame in `[window_from(T), T]` (`OR == 1`) **and**
//!   non-saturated-red on at least one frame in `[window_from(T), T]` (`AND == 0`). Pass 1 already
//!   computes the exact per-pixel 1-bit `OfcomTable` saturated-red bitmask; maintaining a pooled,
//!   bounded two-stack sliding-window `(OR, AND)` over `[window_from(T)..=T]` evaluates the exact
//!   changing-red count `|(OR_{t in W_T} Red(t)) & !(AND_{t in W_T} Red(t))|` in `O(1)` amortized
//!   bitmask operations whenever `win_sum(T) > limit` (falling back conservatively to `OR` if the
//!   `AND` pool cap is hit, or to `win_sum(T)` if the ring memory budget is exceeded). Whenever
//!   `tight_ub(T) <= limit` (and `merge_interval` cannot trigger), the deferred cohort is
//!   mathematically proven to have `count = 0`, `area = None`, and `merged = false` at `T`.
//! - **Level 1 (Theorem 2C — Sound Local Window Certifier)**: For any surviving candidate stretch
//!   `[S, E]` (`F0 = window_from(S)`), decodes only `[F0..=E]` and checks:
//!   1. Bitmask union `|union_{t in W_T} Red(t)| <= limit`,
//!   2. Qualifying transition dates `D_qual(T)` where `E_bound_by_origin(d, o) > limit` has
//!      `D_qual(T).len() < k_break`, where `k_break = (pass1_min_count(T) + 1).min(cap)`,
//!   3. Restricted per-pixel alternation DP over `D_qual(T)` has `|{i : dp[T] >= k_break}| <= limit`.
//!
//!   If certified, `count_true(T) <= pass1_min_count(T)` and `count_true(T) < cap`, proving the
//!   deferred cohort cannot change `count`, `area`, or `merged` at `T`.
//! - **Level 2 (100% Bit-Exact Fallback)**: If any candidate frame remains uncertified, scans
//!   `1..=max_uncertified` running ONLY `OfcomTable` `RedShare8` (`share_single_with_tables_soa`)
//!   and `Cohorts::advance_sparse_bands` and merges exact `(count, area, merged)` into affected
//!   rule states.

use std::collections::VecDeque;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
};

use super::counting::Arrival;
use super::red_cohorts::{self, Cohorts, SparseRedEvent};
use super::result::{CountKind, Failure, FrameTime, LenientOutcome, Limit};
use super::rule_state::{RuleState, frame_pixels};
use super::spans::{Counts, Found, Gate, OverTheLimit, Spans};
use super::stages::{Detection, GradualRed, PhotometryStage, RedDetectionStage};
use crate::bands::{BAND_ROWS, Bands};
use crate::colour::{
    BT601_LUMA_WEIGHTS, BT709_LUMA_WEIGHTS, BT2020_LUMA_WEIGHTS, FCC_LUMA_WEIGHTS,
    LUMA_WEIGHT_DENOMINATOR, LumaWeights, Matrix, NARROW_RANGE_CHROMA_SPAN_8_BIT,
    NARROW_RANGE_LUMA_SPAN_8_BIT, Range,
};
use crate::flash::admission::{FrameSize, Scratch as AdmissionScratch, solid_block_cover_sparse};
use crate::flash::clock::FrameNumber;
use crate::flash::counting::tally::CountFound;
use crate::flash::detection::Direction;
use crate::flash::red::{self, BeyondCache, Excursion, ShareExtrema, SharePairTables, ShareStates};
use crate::flash::window::{COARSE_TILE, CoarseTiles, Integral};
use crate::frame::{Frame, Pixels, Timestamp};
use crate::photometry::{Photometer, PhotometricModel, RedTest};
use crate::rule_set::{ChromaticityDistance, FlashKind, Region, RuleSetId};
use crate::viewing_condition::Window;

/// Compact 8-byte per-`16×16`-tile summary of active `RedShare` pixels computed during Pass 1
/// for `BT.709` `1/5` `BT.1886` (`p=0`) deferred red-share cohorts.
///
/// A pixel is "active" iff it is either saturated red (`flags |= TILE_FLAG_RED | TILE_FLAG_ACTIVE`)
/// or non-saturated-red, non-zero-light, and NOT proven within CIE 1976 distance `1/5` of every
/// saturated red (`flags |= TILE_FLAG_FNR | TILE_FLAG_ACTIVE`).
pub(crate) const TILE_FLAG_RED: u8 = 1 << 0;
pub(crate) const TILE_FLAG_FNR: u8 = 1 << 1;
pub(crate) const TILE_FLAG_ACTIVE: u8 = 1 << 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TileRedSummary {
    pub(crate) active_min: [u8; 3],
    pub(crate) active_max: [u8; 3],
    pub(crate) flags: u8,
}

impl TileRedSummary {
    pub(crate) const EMPTY: Self = Self {
        active_min: [255; 3],
        active_max: [0; 3],
        flags: 0,
    };
}

impl Default for TileRedSummary {
    #[inline]
    fn default() -> Self {
        Self::EMPTY
    }
}

/// Computes per-`16`-pixel-column [`TileRedSummary`] over a `t_rows`-tall strip of `SoA` 8-bit RGB
/// (`now_r`, `now_g`, `now_b`) and 1-bit saturated-red mask (`now_red_bits`) for a `BT.709` `1/5`
/// photometry (`table_256`). Copies unchanged `16`-px columns directly from `prev_strip` whenever
/// `changed_mask` is zero across all `t_rows` rows of that column.
#[cfg(test)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "L1-hot per-16px-tile summary kernel with unchanged-tile copy fast path"
)]
pub(crate) fn compute_tile_red_summary_strip(
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    now_red_bits: &[u64],
    any_red: bool,
    changed_mask: &[u64],
    prev_strip: Option<&[TileRedSummary]>,
    table_256: &[u32; 256],
    width: usize,
    t_rows: usize,
    out: &mut [TileRedSummary],
) {
    let bcols = width.div_ceil(COARSE_TILE);
    debug_assert!(out.len() >= bcols);
    let zero_only_at_0 = table_256[0] == 0 && table_256[1] > 0;

    if width.is_multiple_of(64) {
        let wpr = width / 64;
        for col_w in 0..wpr {
            let mut chg_or = u64::MAX;
            if prev_strip.is_some() {
                chg_or = 0;
                for r in 0..t_rows {
                    chg_or |= changed_mask[r * wpr + col_w];
                }
            }
            for q in 0..4_usize {
                let tx = (col_w << 2) + q;
                let shift = q * 16;
                if let Some(prev) = prev_strip
                    && (chg_or >> shift).trailing_zeros() >= 16
                {
                    out[tx] = prev[tx];
                    continue;
                }
                let x0 = tx * 16;
                let mut min_r = 255_u8;
                let mut min_g = 255_u8;
                let mut min_b = 255_u8;
                let mut max_r = 0_u8;
                let mut max_g = 0_u8;
                let mut max_b = 0_u8;
                let mut flags = 0_u8;
                for r in 0..t_rows {
                    let base = r * width + x0;
                    let rr = &now_r[base..base + 16];
                    let gg = &now_g[base..base + 16];
                    let bb = &now_b[base..base + 16];
                    let red16 = if any_red {
                        (now_red_bits[r * wpr + col_w] >> shift) & 0xFFFF
                    } else {
                        0
                    };
                    if red16 == 0 {
                        let rr: &[u8; 16] = now_r[base..base + 16].try_into().expect("16");
                        let gg: &[u8; 16] = now_g[base..base + 16].try_into().expect("16");
                        let bb: &[u8; 16] = now_b[base..base + 16].try_into().expect("16");
                        let mut rmin = 255_u8;
                        let mut gmin = 255_u8;
                        let mut bmin = 255_u8;
                        let mut rmax = 0_u8;
                        let mut gmax = 0_u8;
                        let mut bmax = 0_u8;
                        let mut min_or = 255_u8;
                        let mut any_red_dom = 0_u8;
                        for k in 0..16 {
                            let rv = rr[k];
                            let gv = gg[k];
                            let bv = bb[k];
                            rmin = rmin.min(rv);
                            gmin = gmin.min(gv);
                            bmin = bmin.min(bv);
                            rmax = rmax.max(rv);
                            gmax = gmax.max(gv);
                            bmax = bmax.max(bv);
                            min_or = min_or.min(rv | gv | bv);
                            any_red_dom |= u8::from(rv > gv && rv > bv);
                        }
                        if (rmax | gmax | bmax) == 0 {
                            continue;
                        }
                        if zero_only_at_0 && min_or != 0 && any_red_dom == 0 {
                            flags |= TILE_FLAG_FNR | TILE_FLAG_ACTIVE;
                            min_r = min_r.min(rmin);
                            min_g = min_g.min(gmin);
                            min_b = min_b.min(bmin);
                            max_r = max_r.max(rmax);
                            max_g = max_g.max(gmax);
                            max_b = max_b.max(bmax);
                            continue;
                        }
                        for k in 0..16 {
                            let rv = rr[k];
                            let gv = gg[k];
                            let bv = bb[k];
                            if zero_only_at_0 {
                                if (rv | gv | bv) == 0 {
                                    continue;
                                }
                            } else if (table_256[usize::from(rv)]
                                | table_256[usize::from(gv)]
                                | table_256[usize::from(bv)])
                                == 0
                            {
                                continue;
                            }
                            if rv > gv
                                && rv > bv
                                && bt709_within_fifth_of_saturated_red_from_lin(
                                    table_256[usize::from(rv)],
                                    table_256[usize::from(gv)],
                                    table_256[usize::from(bv)],
                                )
                            {
                                continue;
                            }
                            flags |= TILE_FLAG_FNR | TILE_FLAG_ACTIVE;
                            min_r = min_r.min(rv);
                            min_g = min_g.min(gv);
                            min_b = min_b.min(bv);
                            max_r = max_r.max(rv);
                            max_g = max_g.max(gv);
                            max_b = max_b.max(bv);
                        }
                    } else {
                        for k in 0..16 {
                            let rv = rr[k];
                            let gv = gg[k];
                            let bv = bb[k];
                            if ((red16 >> k) & 1) != 0 {
                                flags |= TILE_FLAG_RED | TILE_FLAG_ACTIVE;
                                min_r = min_r.min(rv);
                                min_g = min_g.min(gv);
                                min_b = min_b.min(bv);
                                max_r = max_r.max(rv);
                                max_g = max_g.max(gv);
                                max_b = max_b.max(bv);
                            } else {
                                if zero_only_at_0 {
                                    if (rv | gv | bv) == 0 {
                                        continue;
                                    }
                                } else if (table_256[usize::from(rv)]
                                    | table_256[usize::from(gv)]
                                    | table_256[usize::from(bv)])
                                    == 0
                                {
                                    continue;
                                }
                                if rv > gv
                                    && rv > bv
                                    && bt709_within_fifth_of_saturated_red_from_lin(
                                        table_256[usize::from(rv)],
                                        table_256[usize::from(gv)],
                                        table_256[usize::from(bv)],
                                    )
                                {
                                    continue;
                                }
                                flags |= TILE_FLAG_FNR | TILE_FLAG_ACTIVE;
                                min_r = min_r.min(rv);
                                min_g = min_g.min(gv);
                                min_b = min_b.min(bv);
                                max_r = max_r.max(rv);
                                max_g = max_g.max(gv);
                                max_b = max_b.max(bv);
                            }
                        }
                    }
                }
                out[tx] = TileRedSummary {
                    active_min: [min_r, min_g, min_b],
                    active_max: [max_r, max_g, max_b],
                    flags,
                };
            }
        }
        return;
    }

    for tx in 0..bcols {
        let x0 = tx * COARSE_TILE;
        let x1 = (x0 + COARSE_TILE).min(width);
        if let Some(prev) = prev_strip {
            let mut any_chg = false;
            'chg_chk: for r in 0..t_rows {
                let mut p = r * width + x0;
                let p1 = r * width + x1;
                while p < p1 {
                    let lo = p & 63;
                    let take = (64 - lo).min(p1 - p);
                    let mask = if take == 64 {
                        u64::MAX
                    } else {
                        ((1_u64 << take) - 1) << lo
                    };
                    if (changed_mask[p >> 6] & mask) != 0 {
                        any_chg = true;
                        break 'chg_chk;
                    }
                    p += take;
                }
            }
            if !any_chg {
                out[tx] = prev[tx];
                continue;
            }
        }
        let mut min_r = 255_u8;
        let mut min_g = 255_u8;
        let mut min_b = 255_u8;
        let mut max_r = 0_u8;
        let mut max_g = 0_u8;
        let mut max_b = 0_u8;
        let mut flags = 0_u8;
        for r in 0..t_rows {
            let row_off = r * width;
            for x in x0..x1 {
                let p = row_off + x;
                let rv = now_r[p];
                let gv = now_g[p];
                let bv = now_b[p];
                let is_red = any_red && ((now_red_bits[p >> 6] >> (p & 63)) & 1) != 0;
                if is_red {
                    flags |= TILE_FLAG_RED | TILE_FLAG_ACTIVE;
                    min_r = min_r.min(rv);
                    min_g = min_g.min(gv);
                    min_b = min_b.min(bv);
                    max_r = max_r.max(rv);
                    max_g = max_g.max(gv);
                    max_b = max_b.max(bv);
                } else {
                    if zero_only_at_0 {
                        if (rv | gv | bv) == 0 {
                            continue;
                        }
                    } else if (table_256[usize::from(rv)]
                        | table_256[usize::from(gv)]
                        | table_256[usize::from(bv)])
                        == 0
                    {
                        continue;
                    }
                    if rv > gv
                        && rv > bv
                        && bt709_within_fifth_of_saturated_red_from_lin(
                            table_256[usize::from(rv)],
                            table_256[usize::from(gv)],
                            table_256[usize::from(bv)],
                        )
                    {
                        continue;
                    }
                    flags |= TILE_FLAG_FNR | TILE_FLAG_ACTIVE;
                    min_r = min_r.min(rv);
                    min_g = min_g.min(gv);
                    min_b = min_b.min(bv);
                    max_r = max_r.max(rv);
                    max_g = max_g.max(gv);
                    max_b = max_b.max(bv);
                }
            }
        }
        out[tx] = TileRedSummary {
            active_min: [min_r, min_g, min_b],
            active_max: [max_r, max_g, max_b],
            flags,
        };
    }
}

/// Returns `true` iff a `16×16` tile with summaries `sd` (at date `d`) and `so` (at origin `o`)
/// can contain at least one `BT.709` `1/5` `RedShare` transition between `d` and `o`.
#[inline]
fn tile_pair_can_transition(
    sd: TileRedSummary,
    so: TileRedSummary,
    table_256: &[u32; 256],
) -> bool {
    let can_rise = (sd.flags & TILE_FLAG_RED) != 0 && (so.flags & TILE_FLAG_FNR) != 0;
    let can_fall = (sd.flags & TILE_FLAG_FNR) != 0 && (so.flags & TILE_FLAG_RED) != 0;
    if !can_rise && !can_fall {
        return false;
    }
    let mn = [
        sd.active_min[0].min(so.active_min[0]),
        sd.active_min[1].min(so.active_min[1]),
        sd.active_min[2].min(so.active_min[2]),
    ];
    let mx = [
        sd.active_max[0].max(so.active_max[0]),
        sd.active_max[1].max(so.active_max[1]),
        sd.active_max[2].max(so.active_max[2]),
    ];
    let uv = bt709_uv_box_from_rgb8_bounds(mn, mx, table_256);
    if uv[0] > uv[1] {
        return false;
    }
    let du = u32::from(uv[1] - uv[0]);
    let dv = u32::from(uv[3] - uv[2]);
    du * du + dv * dv >= UV_BOX_FAR_SQ_THRESH
}

/// Fast integer BT.709 proof from linear light `(rl, gl, bl)` that a non-red pixel with
/// `r > g && r > b` lies strictly within CIE 1976 distance `1/5` of every saturated red.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot per-pixel BT.709 within-fifth filter"
)]
pub(crate) fn bt709_within_fifth_of_saturated_red_from_lin(rl: u32, gl: u32, bl: u32) -> bool {
    if rl == 0 {
        return false;
    }
    let r = u64::from(rl);
    let g = u64::from(gl);
    let b = u64::from(bl);
    let r128 = r << 7;
    r128 >= 257 * g + 72 * b && r128 >= 206 * g + 122 * b && r128 >= 120 * g + 186 * b
}

/// Compact 32-bit BT.709 CIE 1976 `(u', v', d)` reduction from linear light `(rl, gl, bl)`,
/// matching `flash::red::bt709_uvd32` bit-for-bit.
#[inline(always)]
#[expect(clippy::inline_always, reason = "hot per-pixel BT.709 uvd32 reduction")]
fn bt709_uvd32_from_lin(mut rl: u32, mut gl: u32, mut bl: u32) -> [u32; 3] {
    let mx = rl | gl | bl;
    if mx == 0 {
        return [0, 0, 0];
    }
    if mx >= (1_u32 << 19) {
        rl >>= 5;
        gl >>= 5;
        bl >>= 5;
    }
    let u = 422 * rl + 366 * gl + 185 * bl;
    let v = 490 * rl + 1648 * gl + 166 * bl;
    let d = 937 * rl + 2929 * gl + 1053 * bl;
    let sh = 17_u32.saturating_sub(d.leading_zeros());
    [u >> sh, v >> sh, d >> sh]
}

/// Precomputed per-channel BT.709 CIE 1976 `(u', v', d)` weighted linear-light tables (`18 KiB`
/// in L1D), eliminating all 9 multiplies and `table_256` lookups per pixel in `eval_range` and
/// `compute_single_tile_uv_half_ycbcr8`.
#[derive(Debug)]
struct Bt709UvdLut {
    r: [[u64; 3]; 256],
    g: [[u64; 3]; 256],
    b: [[u64; 3]; 256],
}

impl Bt709UvdLut {
    fn from_table(table_256: &[u32; 256]) -> Self {
        let mut r = [[0_u64; 3]; 256];
        let mut g = [[0_u64; 3]; 256];
        let mut b = [[0_u64; 3]; 256];
        for (i, &lin) in table_256.iter().enumerate() {
            let v = u64::from(lin);
            r[i] = [422 * v, 490 * v, 937 * v];
            g[i] = [366 * v, 1648 * v, 2929 * v];
            b[i] = [185 * v, 166 * v, 1053 * v];
        }
        Self { r, g, b }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::cast_possible_truncation,
        reason = "hot zero-multiply BT.709 u'v'd lookup for eval_range and tile UV"
    )]
    fn uvd32(&self, rgb: [u8; 3]) -> [u32; 3] {
        let lr = self.r[usize::from(rgb[0])];
        let lg = self.g[usize::from(rgb[1])];
        let lb = self.b[usize::from(rgb[2])];
        let d = lr[2] + lg[2] + lb[2];
        if d == 0 {
            return [0, 0, 0];
        }
        let sh = 49_u32.saturating_sub(d.leading_zeros());
        let u = lr[0] + lg[0] + lb[0];
        let v = lr[1] + lg[1] + lb[1];
        [(u >> sh) as u32, (v >> sh) as u32, (d >> sh) as u32]
    }
}

/// Returns `true` iff `rgb` has zero linear light under `table_256`.
/// In `RedShare` (`ShareExtrema`), zero-light pixels reset to `Phase::Dark` and can never be
/// either the origin or the destination of a `RedShare` transition.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot per-pixel zero-light guard for RedShare"
)]
fn is_zero_light_rgb8(rgb: [u8; 3], table_256: &[u32; 256]) -> bool {
    (table_256[usize::from(rgb[0])]
        | table_256[usize::from(rgb[1])]
        | table_256[usize::from(rgb[2])])
        == 0
}

/// Fast 32-bit BT.709 CIE 1976 `(u', v')` 1/5 distance check on pre-reduced `[u, v, d]` triples,
/// matching `flash::red::bt709_fifth_fast_pair_with` bit-for-bit.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot per-pixel BT.709 1/5 distance check"
)]
fn bt709_fifth_fast_pair_uvd([u1, v1, d1]: [u32; 3], [u2, v2, d2]: [u32; 3]) -> Option<bool> {
    if d1 == 0 || d2 == 0 {
        return Some(d1 != d2);
    }
    let du = u64::from((u1 * d2).abs_diff(u2 * d1));
    let dv = u64::from((v1 * d2).abs_diff(v2 * d1));
    let dist2 = du * du + dv * dv;
    let dd = u64::from(d1) * u64::from(d2);
    let lo = (dd * 200) >> 10;
    if dist2 < lo * lo {
        return Some(false);
    }
    let hi = ((dd * 210) >> 10) + 1;
    if dist2 >= hi * hi {
        return Some(true);
    }
    None
}

/// Pre-extracted current-frame candidate pixel for L1-tiled origin-outer evaluation in `eval_range`.
#[derive(Clone, Copy)]
struct EvalCandPx {
    i: u32,
    ci: u32,
    local_tile_idx: u32,
    u1: u32,
    v1: u32,
    d1: u32,
    cell_idx: u16,
    cy: u8,
    ccb: u8,
    ccr: u8,
    cur_rgb: [u8; 3],
    is_red_d: u8,
    bit: u8,
}

/// Computes the exact 64 KiB `unsafe_y_min[(cb << 8) | cr]` table for 8-bit weighted `Y'CbCr`
/// under BT.709 primaries and chromaticity distance `1/5`.
///
/// For every `(y, cb, cr)` with `y < unsafe_y_min[(cb << 8) | cr]`, the decoded 8-bit RGB colour
/// is mathematically proven to be either zero-light (`light == [0, 0, 0]`, which `RedShare`
/// resets to `Phase::Dark`) or strictly within CIE 1976 distance `1/5` of every BT.709 saturated
/// red (`bt709_within_fifth_of_saturated_red_from_lin`). Thus any non-saturated-red pixel with
/// `y < unsafe_y_min[(cb << 8) | cr]` can NEVER be the non-red endpoint of any `RedShare`
/// transition.
/// Precomputed safe-non-red lookup tables for 8-bit weighted `Y'CbCr` under BT.709 `1/5`.
#[derive(Debug)]
#[expect(
    clippy::struct_field_names,
    reason = "every lookup table stores 8-bit luma (Y') threshold values"
)]
struct SafeNonRedTable {
    unsafe_y: Box<[u8; 65536]>,
    cr_max_safe_y: [u8; 256],
    prefix_max_safe_y: [u8; 256],
}

fn compute_safe_non_red_y_table(table: &SparseTable8, table_256: &[u32; 256]) -> SafeNonRedTable {
    let mut out = vec![0_u8; 65536].into_boxed_slice();
    let mut cr_max_safe_y = [0_u8; 256];
    let has_zero_light = table_256[0] == 0;
    for cb in 0..=u8::MAX {
        let row_base = usize::from(cb) << 8;
        for cr in 0..=u8::MAX {
            let off = table.chroma_offsets(cb, cr);
            let red_dom = off[0] > off[1] && off[0] > off[2];
            if !red_dom && !has_zero_light {
                continue;
            }
            let mut first_unsafe = 255_u8;
            for y in 0..=u8::MAX {
                let rgb = SparseTable8::add_luma8(y, off);
                let rl = table_256[usize::from(rgb[0])];
                let gl = table_256[usize::from(rgb[1])];
                let bl = table_256[usize::from(rgb[2])];
                let is_dark = (rl | gl | bl) == 0;
                let is_near_red = red_dom
                    && rgb[0] > rgb[1]
                    && rgb[0] > rgb[2]
                    && bt709_within_fifth_of_saturated_red_from_lin(rl, gl, bl);
                if !is_dark && !is_near_red {
                    first_unsafe = y;
                    break;
                }
            }
            out[row_base | usize::from(cr)] = first_unsafe;
            if first_unsafe > cr_max_safe_y[usize::from(cr)] {
                cr_max_safe_y[usize::from(cr)] = first_unsafe;
            }
        }
    }
    let mut prefix_max_safe_y = [0_u8; 256];
    let mut run_max = 0_u8;
    for cr in 0..256_usize {
        if cr_max_safe_y[cr] > run_max {
            run_max = cr_max_safe_y[cr];
        }
        prefix_max_safe_y[cr] = run_max;
    }
    SafeNonRedTable {
        unsafe_y: out.try_into().expect("65536 bytes"),
        cr_max_safe_y,
        prefix_max_safe_y,
    }
}

/// Empty CIE 1976 `(u', v')` bounding box (`[u_min, u_max, v_min, v_max]` scaled by `256`).
const EMPTY_UV_BOX: [u8; 4] = [255, 0, 255, 0];

/// Conservative squared `1/256`-scaled threshold for BT.709 CIE 1976 distance `1/5` (upper
/// bound for rejection): `49 / 256 = 0.19140625 < 0.2000` (margin `> 0.007`): whenever
/// `max_du^2 + max_dv^2 < UV_BOX_FAR_SQ_THRESH`, every pair across the two boxes is guaranteed
/// strictly `< 1/5` (`is_far == false`).
const UV_BOX_FAR_SQ_THRESH: u32 = 49 * 49;

#[inline]
fn uv_boxes_can_be_far(a: [u8; 4], b: [u8; 4]) -> bool {
    if a[0] > a[1] || b[0] > b[1] {
        return false;
    }
    let du = u32::from(a[1].saturating_sub(b[0]).max(b[1].saturating_sub(a[0])));
    let dv = u32::from(a[3].saturating_sub(b[2]).max(b[3].saturating_sub(a[2])));
    du * du + dv * dv >= UV_BOX_FAR_SQ_THRESH
}

/// Computes the exact conservative `1/256`-scaled BT.709 CIE 1976 `(u', v')` bounding box of
/// the linear RGB box `[rl0..=rl1] × [gl0..=gl1] × [bl0..=bl1] \ {(0,0,0)}` by evaluating its
/// non-zero corners (projective convexity of linear-fractional functions `u'/d`, `v'/d`).
#[inline]
#[expect(
    clippy::similar_names,
    reason = "CIE 1976 (u', v') min/max coordinate bounds"
)]
fn bt709_uv_box_from_rgb8_bounds(
    rgb_min: [u8; 3],
    rgb_max: [u8; 3],
    table_256: &[u32; 256],
) -> [u8; 4] {
    let r_lin = [
        u64::from(table_256[usize::from(rgb_min[0])]),
        u64::from(table_256[usize::from(rgb_max[0])]),
    ];
    let g_lin = [
        u64::from(table_256[usize::from(rgb_min[1])]),
        u64::from(table_256[usize::from(rgb_max[1])]),
    ];
    let b_lin = [
        u64::from(table_256[usize::from(rgb_min[2])]),
        u64::from(table_256[usize::from(rgb_max[2])]),
    ];
    if (r_lin[1] | g_lin[1] | b_lin[1]) == 0 {
        return EMPTY_UV_BOX;
    }
    let mut umin = 255_u8;
    let mut umax = 0_u8;
    let mut vmin = 255_u8;
    let mut vmax = 0_u8;
    let r_end = 1 + usize::from(r_lin[0] != r_lin[1]);
    let g_end = 1 + usize::from(g_lin[0] != g_lin[1]);
    let b_end = 1 + usize::from(b_lin[0] != b_lin[1]);
    for &rl in &r_lin[..r_end] {
        for &gl in &g_lin[..g_end] {
            for &bl in &b_lin[..b_end] {
                if (rl | gl | bl) == 0 {
                    continue;
                }
                let u = 422 * rl + 366 * gl + 185 * bl;
                let v = 490 * rl + 1648 * gl + 166 * bl;
                let d = 937 * rl + 2929 * gl + 1053 * bl;
                let ulo = ((u << 8) / d).min(255) as u8;
                let uhi = (u << 8).div_ceil(d).min(255) as u8;
                let vlo = ((v << 8) / d).min(255) as u8;
                let vhi = (v << 8).div_ceil(d).min(255) as u8;
                umin = umin.min(ulo);
                umax = umax.max(uhi);
                vmin = vmin.min(vlo);
                vmax = vmax.max(vhi);
            }
        }
    }
    [umin, umax, vmin, vmax]
}

/// Computes an exact conservative `1/256`-scaled BT.709 CIE 1976 `(u', v')` bounding box for
/// EITHER the saturated-red pixels (`is_red == true`) OR the far-non-red pixels (`is_red == false`)
/// of a single `16×16` tile `(tx, ty)` of a 64-px-aligned `YCbCr8View`.
///
/// Uses a fast 7-corner RGB-box projective-convexity pass first (accepted when box width `<= 8/256`),
/// falling back to exact `4:2:0` duplicate-luma-skipping rational min/max ONLY for high-contrast
/// tiles.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "split red/nonred 16x16 tile UV box with 7-corner fast path and exact dup-skip fallback"
)]
fn compute_single_tile_uv_half_ycbcr8(
    cv: YCbCr8View<'_>,
    frame_size: FrameSize,
    tx: usize,
    ty: usize,
    is_red: bool,
    red_bits: Option<&[u64]>,
    fnr_bits: Option<&[u64]>,
    table_256: &[u32; 256],
    uvd_lut: Option<&Bt709UvdLut>,
) -> [u8; 4] {
    if is_red && red_bits.is_none() {
        return EMPTY_UV_BOX;
    }
    let width = frame_size.width;
    let height = frame_size.height;
    let words_per_row = width / 64;
    let y0 = ty * COARSE_TILE;
    let y1 = (y0 + COARSE_TILE).min(height);
    let x0 = tx * COARSE_TILE;
    let col_w = tx >> 2;
    let tile_shift = (tx & 3) * 16;
    let chroma_width = cv.chroma_width;
    let h_shift = cv.h_shift;
    let v_shift = cv.v_shift;
    let table = cv.table;

    let mask_for_row = |row: usize| -> u64 {
        let w_idx = row * words_per_row + col_w;
        if is_red {
            red_bits.map_or(0, |b| (b[w_idx] >> tile_shift) & 0xFFFF)
        } else {
            fnr_bits.map_or_else(
                || !red_bits.map_or(0, |b| (b[w_idx] >> tile_shift) & 0xFFFF) & 0xFFFF,
                |b| (b[w_idx] >> tile_shift) & 0xFFFF,
            )
        }
    };

    if h_shift == 1 && v_shift == 1 {
        let mut any_fast = false;
        let mut rgb_min = [255_u8; 3];
        let mut rgb_max = [0_u8; 3];
        let cx0 = x0 >> 1;
        let mut row = y0;
        while row < y1 {
            let row1 = row + 1;
            let has_row1 = row1 < y1;
            let m0 = mask_for_row(row);
            let m1 = if has_row1 { mask_for_row(row1) } else { 0 };
            if (m0 | m1) != 0 {
                let crow = (row >> 1) * chroma_width + cx0;
                let y0_base = row * width + x0;
                let y1_base = row1 * width + x0;
                for c_off in 0..8_usize {
                    let sh = c_off * 2;
                    let b0 = (m0 >> sh) & 3;
                    let b1 = (m1 >> sh) & 3;
                    if (b0 | b1) == 0 {
                        continue;
                    }
                    let off = table.chroma_offsets(cv.cb[crow + c_off], cv.cr[crow + c_off]);
                    if has_row1 && b0 == 3 && b1 == 3 {
                        let y00 = cv.y[y0_base + sh];
                        let y01 = cv.y[y0_base + sh + 1];
                        let y10 = cv.y[y1_base + sh];
                        let y11 = cv.y[y1_base + sh + 1];
                        let lo = SparseTable8::add_luma8(y00.min(y01).min(y10).min(y11), off);
                        let hi = SparseTable8::add_luma8(y00.max(y01).max(y10).max(y11), off);
                        any_fast = true;
                        rgb_min[0] = rgb_min[0].min(lo[0]);
                        rgb_min[1] = rgb_min[1].min(lo[1]);
                        rgb_min[2] = rgb_min[2].min(lo[2]);
                        rgb_max[0] = rgb_max[0].max(hi[0]);
                        rgb_max[1] = rgb_max[1].max(hi[1]);
                        rgb_max[2] = rgb_max[2].max(hi[2]);
                    } else {
                        let mut ylo = u8::MAX;
                        let mut yhi = 0_u8;
                        if (b0 & 1) != 0 {
                            let v = cv.y[y0_base + sh];
                            ylo = ylo.min(v);
                            yhi = yhi.max(v);
                        }
                        if (b0 & 2) != 0 {
                            let v = cv.y[y0_base + sh + 1];
                            ylo = ylo.min(v);
                            yhi = yhi.max(v);
                        }
                        if (b1 & 1) != 0 {
                            let v = cv.y[y1_base + sh];
                            ylo = ylo.min(v);
                            yhi = yhi.max(v);
                        }
                        if (b1 & 2) != 0 {
                            let v = cv.y[y1_base + sh + 1];
                            ylo = ylo.min(v);
                            yhi = yhi.max(v);
                        }
                        let lo = SparseTable8::add_luma8(ylo, off);
                        let hi = SparseTable8::add_luma8(yhi, off);
                        any_fast = true;
                        rgb_min[0] = rgb_min[0].min(lo[0]);
                        rgb_min[1] = rgb_min[1].min(lo[1]);
                        rgb_min[2] = rgb_min[2].min(lo[2]);
                        rgb_max[0] = rgb_max[0].max(hi[0]);
                        rgb_max[1] = rgb_max[1].max(hi[1]);
                        rgb_max[2] = rgb_max[2].max(hi[2]);
                    }
                }
            }
            row += 2;
        }
        if !any_fast {
            return EMPTY_UV_BOX;
        }
        let fast_box = bt709_uv_box_from_rgb8_bounds(rgb_min, rgb_max, table_256);
        if fast_box[0] > fast_box[1]
            || (fast_box[1] - fast_box[0] <= 20 && fast_box[3] - fast_box[2] <= 20)
        {
            return fast_box;
        }

        // Exact 4:2:0 fallback with per-2x2 duplicate-luma skipping.
        let mut any = false;
        let mut umin_n = 1_u32;
        let mut umin_d = 1_u32;
        let mut umax_n = 0_u32;
        let mut umax_d = 1_u32;
        let mut vmin_n = 1_u32;
        let mut vmin_d = 1_u32;
        let mut vmax_n = 0_u32;
        let mut vmax_d = 1_u32;
        let mut push_y = |yv: u8, off: [i16; 3]| {
            let rgb = SparseTable8::add_luma8(yv, off);
            let [u, v, d] = if let Some(lut) = uvd_lut {
                let res = lut.uvd32(rgb);
                if res[2] == 0 {
                    return;
                }
                res
            } else {
                let rl = table_256[usize::from(rgb[0])];
                let gl = table_256[usize::from(rgb[1])];
                let bl = table_256[usize::from(rgb[2])];
                if (rl | gl | bl) == 0 {
                    return;
                }
                bt709_uvd32_from_lin(rl, gl, bl)
            };
            if any {
                if u * umin_d < umin_n * d {
                    umin_n = u;
                    umin_d = d;
                }
                if u * umax_d > umax_n * d {
                    umax_n = u;
                    umax_d = d;
                }
                if v * vmin_d < vmin_n * d {
                    vmin_n = v;
                    vmin_d = d;
                }
                if v * vmax_d > vmax_n * d {
                    vmax_n = v;
                    vmax_d = d;
                }
            } else {
                any = true;
                umin_n = u;
                umin_d = d;
                umax_n = u;
                umax_d = d;
                vmin_n = v;
                vmin_d = d;
                vmax_n = v;
                vmax_d = d;
            }
        };
        let mut row = y0;
        while row < y1 {
            let row1 = row + 1;
            let has_row1 = row1 < y1;
            let m0 = mask_for_row(row);
            let m1 = if has_row1 { mask_for_row(row1) } else { 0 };
            if (m0 | m1) != 0 {
                let crow = (row >> 1) * chroma_width + cx0;
                let y0_base = row * width + x0;
                let y1_base = row1 * width + x0;
                for c_off in 0..8_usize {
                    let sh = c_off * 2;
                    let b0 = (m0 >> sh) & 3;
                    let b1 = (m1 >> sh) & 3;
                    if (b0 | b1) == 0 {
                        continue;
                    }
                    let off = table.chroma_offsets(cv.cb[crow + c_off], cv.cr[crow + c_off]);
                    let mut ys = [0_u8; 4];
                    let mut n = 0_usize;
                    if (b0 & 1) != 0 {
                        ys[n] = cv.y[y0_base + sh];
                        n += 1;
                    }
                    if (b0 & 2) != 0 {
                        let v = cv.y[y0_base + sh + 1];
                        if !ys[..n].contains(&v) {
                            ys[n] = v;
                            n += 1;
                        }
                    }
                    if (b1 & 1) != 0 {
                        let v = cv.y[y1_base + sh];
                        if !ys[..n].contains(&v) {
                            ys[n] = v;
                            n += 1;
                        }
                    }
                    if (b1 & 2) != 0 {
                        let v = cv.y[y1_base + sh + 1];
                        if !ys[..n].contains(&v) {
                            ys[n] = v;
                            n += 1;
                        }
                    }
                    for &yv in &ys[..n] {
                        push_y(yv, off);
                    }
                }
            }
            row += 2;
        }
        return if any {
            [
                ((umin_n << 8) / umin_d).min(255) as u8,
                (umax_n << 8).div_ceil(umax_d).min(255) as u8,
                ((vmin_n << 8) / vmin_d).min(255) as u8,
                (vmax_n << 8).div_ceil(vmax_d).min(255) as u8,
            ]
        } else {
            EMPTY_UV_BOX
        };
    }

    let mut any = false;
    let mut umin_n = 1_u32;
    let mut umin_d = 1_u32;
    let mut umax_n = 0_u32;
    let mut umax_d = 1_u32;
    let mut vmin_n = 1_u32;
    let mut vmin_d = 1_u32;
    let mut vmax_n = 0_u32;
    let mut vmax_d = 1_u32;
    for row in y0..y1 {
        let mut active = mask_for_row(row);
        if active == 0 {
            continue;
        }
        let y_base = row * width + x0;
        let crow = (row >> v_shift) * chroma_width;
        let mut last_ci = usize::MAX;
        let mut last_off = [0_i16; 3];
        while active != 0 {
            let b = active.trailing_zeros() as usize;
            active &= active - 1;
            let ci = crow + ((x0 + b) >> h_shift);
            if ci != last_ci {
                last_ci = ci;
                last_off = table.chroma_offsets(cv.cb[ci], cv.cr[ci]);
            }
            let rgb = SparseTable8::add_luma8(cv.y[y_base + b], last_off);
            let rl = table_256[usize::from(rgb[0])];
            let gl = table_256[usize::from(rgb[1])];
            let bl = table_256[usize::from(rgb[2])];
            if (rl | gl | bl) == 0 {
                continue;
            }
            let [u, v, d] = bt709_uvd32_from_lin(rl, gl, bl);
            if any {
                if u * umin_d < umin_n * d {
                    umin_n = u;
                    umin_d = d;
                }
                if u * umax_d > umax_n * d {
                    umax_n = u;
                    umax_d = d;
                }
                if v * vmin_d < vmin_n * d {
                    vmin_n = v;
                    vmin_d = d;
                }
                if v * vmax_d > vmax_n * d {
                    vmax_n = v;
                    vmax_d = d;
                }
            } else {
                any = true;
                umin_n = u;
                umin_d = d;
                umax_n = u;
                umax_d = d;
                vmin_n = v;
                vmin_d = d;
                vmax_n = v;
                vmax_d = d;
            }
        }
    }
    if any {
        [
            ((umin_n << 8) / umin_d).min(255) as u8,
            (umax_n << 8).div_ceil(umax_d).min(255) as u8,
            ((vmin_n << 8) / vmin_d).min(255) as u8,
            (vmax_n << 8).div_ceil(vmax_d).min(255) as u8,
        ]
    } else {
        EMPTY_UV_BOX
    }
}

/// Maximum word span per L1 tile in `eval_range`.
const EVAL_TILE_MAX_WORDS: usize = 64;
/// Maximum pre-extracted candidate pixels per L1 tile (`512 * 28 = 14 KiB`, L1d-resident).
const EVAL_TILE_MAX_CANDS: usize = 512;

/// Maximum RAM allowed for the pooled exact 1-bit saturated-red sliding-window ring (`64 MiB`).
/// At 1080p (`~259 KB`/frame), this covers up to 258 active red frames in a 1-second window while
/// steady-state 25fps movies use `<= 7.8 MB` (and `0 bytes` when frames have no red pixels).
const MAX_RED_BITS_RING_BYTES: usize = 64 * 1024 * 1024;

/// Maximum RGB8 sliding-window ring memory allowed for Level 1 local certification (`256 MiB`).
/// Stretches whose sliding window exceeds this budget fall back directly to Level 2.
const MAX_CERT_RING_BYTES: u64 = 256 * 1024 * 1024;

/// Maximum gap (in frames) between consecutive Level 1 candidate stretches to coalesce into one
/// sequential read stretch (avoiding extra seeks).
const LEVEL1_COALESCE_GAP: u32 = 32;

/// Maximum number of recently evicted per-frame 1-bit saturated-red masks retained in
/// `LazyRedShare::recent_evicted` so batched online Level 1 certification still hits
/// `Pass1RedBitsRef::Slice` instead of `Pass1RedBitsRef::Unknown`.
const RECENT_EVICTED_CAP: usize = 64;

/// Batch cadence (in frames) for online Level 1 certification once frame 1 has evicted from
/// `ReplayWindow` (fits inside `RECENT_EVICTED_CAP` and `ReplayWindow`'s 256-frame capacity).
const ONLINE_L1_BATCH_CADENCE: u32 = 48;

#[derive(Debug)]
struct DeferredCohort {
    cohort_idx: usize,
    settings: red_cohorts::Settings,
    is_windowed: bool,
    max_ok: Option<u64>,
    pigeonhole_bound: u64,
    /// Indices into `Analyzer::rules` whose `kinds[1].cohorts` include `cohort_idx`.
    affected_rules: Vec<usize>,
    /// Per-frame `merge_from` when `settings.merge_interval.is_some()`, indexed by `number - 1`.
    merge_froms: Vec<FrameNumber>,
    /// Per-frame windowed tight upper bound on `max_R |(OR & !AND) ∩ R|` when `is_windowed`,
    /// indexed by `number - 1` (empty for whole-frame cohorts).
    window_union_ub: Vec<u64>,
    /// Per-frame largest origin `o in [window_from(d)..d)` such that
    /// `red(d) ^ red(o)` can exceed `settings.limit` (`0` = none), indexed by `d - 1`.
    bit_max_qual_origin: Vec<FrameNumber>,
}

impl DeferredCohort {
    #[inline]
    fn exceeds_count(&self, count: u64) -> bool {
        self.settings
            .limit
            .is_exceeded(count, self.settings.window.field_pixels())
    }

    #[inline]
    fn tight_ub_at(&self, t_idx: usize, global_ub: u64) -> u64 {
        if self.is_windowed {
            self.window_union_ub
                .get(t_idx)
                .copied()
                .unwrap_or(global_ub)
        } else {
            global_ub
        }
    }
}

#[cfg(test)]
#[derive(Debug, Default)]
struct LazyRedStats {
    cand_f: u64,
    bit_cert_f: u64,
    l1_stretches: u64,
    bg_stretches: u64,
    l1_push_f: u64,
    l1_rgb_f: u64,
    l1_full_rgb_alloc_f: u64,
    l1_chrom_f: u64,
    /// Pixels Level 1.5 read in the background worker.
    l15_bg_reads: u64,
    sl2_f: u64,
}

#[derive(Debug)]
struct AffectedRule {
    rule_idx: usize,
    deferred_slot: usize,
    /// Frames where Pass 1 produced a red failure: `(frame_number, single_frame_failure, had_earlier_sync_area)`.
    pass1_failures: Vec<(FrameNumber, Failure, bool)>,
}

/// One candidate frame inside a Level 1 stretch requiring `count_true(number) < k_break`
/// for cohort `cohort_slot`.
#[derive(Clone, Copy, Debug)]
struct CandidateCheck {
    number: FrameNumber,
    w_from: FrameNumber,
    cohort_slot: usize,
    k_break: usize,
    /// `true` iff `window_red_union_ub[number - 1]` came from exact `|OR & !AND|` (not `win_sum`
    /// fallback), so `|OR| >= |OR & !AND| > limit` is already mathematically proven.
    tight_ub_exact: bool,
}

#[derive(Debug)]
struct Level1Stretch {
    first: FrameNumber,
    last: FrameNumber,
    checks: Vec<CandidateCheck>,
    done: bool,
}

#[derive(Debug)]
enum LazyPhase {
    /// Pass 1 is still running and recording per-frame metadata.
    Collecting,
    /// Level 1 stretches are planned and awaiting frames (either via window, parallel, or sequential replay).
    Level1 {
        stretches: Vec<Level1Stretch>,
        /// Maximum candidate frame already known to require Level 2 (e.g., `merge_possible` or oversized ring).
        max_uncertified: FrameNumber,
        /// Active sequential Level 1 certifier `(stretch_idx, certifier)` when driven via `Analyzer::replay`.
        seq_active: Option<(usize, Box<Level1Certifier>)>,
    },
    /// Level 2 exact `1..=max_uncertified` replay is required.
    Level2 {
        max_frame: FrameNumber,
        /// Active sequential Level 2 runner when driven via `Analyzer::replay`.
        seq_runner: Option<Box<Level2Runner>>,
    },
    /// All deferred cohorts are either proven zero/dominated or merged bit-exact into `rules`/`red_cohorts`.
    Settled,
    /// Replay frames were missing or failed fingerprint verification; caller must fall back to full pass.
    Failed,
}

/// Exact 1-bit saturated-red pixel bitmask slice for a single band.
///
/// Bit `b` of `words[i]` is `1` iff global pixel `(w0 + i) * 64 + b` is saturated red under
/// `OfcomTable`. Empty `words` represents zero saturated-red pixels (0 heap bytes).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RedBitBand {
    pub(super) w0: usize,
    pub(super) words: Vec<u64>,
}

/// Pooled exact 1-bit full-frame saturated-red bitmask entry inside the two-stack sliding-window
/// ring. Only frames with `red_popcount > 0` are pushed into the ring.
#[derive(Clone, Debug)]
enum ExactRedBits {
    /// Full-frame `words` buffer (`len == frame_red_words`), guaranteed zero outside `[min_w..max_w]`.
    Mask {
        min_w: usize,
        max_w: usize,
        words: Arc<Vec<u64>>,
    },
    /// Exact mask unavailable (missing from caller or ring memory cap exceeded); queries fall back
    /// conservatively to `win_sum`.
    Omitted,
}

/// Suffix-AND state stored alongside suffix-OR in each `front_masks` entry.
#[derive(Debug)]
enum FrontAnd {
    /// `AND` is identically zero (disjoint masks, omitted OR, or buffer cap hit — sound).
    Empty,
    /// `AND` is bit-identical to the entry's own `or_bits` `Mask` (zero extra memory).
    SameAsOr,
    /// `AND` is nonzero inside `[min_w..max_w]` (guaranteed zero outside), with `min_w < max_w`.
    Mask {
        min_w: usize,
        max_w: usize,
        words: Vec<u64>,
    },
}

/// One entry in the front stack of the two-stack sliding-window `(OR, AND)` ring.
#[derive(Debug)]
struct FrontEntry {
    frame: FrameNumber,
    or_bits: ExactRedBits,
    and_bits: FrontAnd,
}

/// Running OR state for `back[0..back_synced]` stored in `LazyRedShare::back_agg_words`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BackAgg {
    Empty,
    Mask { min_w: usize, max_w: usize },
    Omitted,
}

/// Running AND state for `back[0..back_synced]` stored alongside `back_agg`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BackAnd {
    /// No frames synced into `back_agg` yet (`back_synced == 0`).
    Uninit,
    /// Intersection of `back[0..back_synced]` is identically zero (or omitted).
    Empty,
    /// Intersection of `back[0..back_synced]` is bit-identical to `back_agg_words`.
    SameAsOr,
    /// Intersection of `back[0..back_synced]` is stored in `back_and_words[min_w..max_w]`,
    /// guaranteed zero outside `[min_w..max_w]`, with `min_w < max_w`.
    Mask { min_w: usize, max_w: usize },
}

#[inline]
fn popcount_slice(words: &[u64]) -> u64 {
    let mut sum = 0_u64;
    for &w in words {
        sum += u64::from(w.count_ones());
    }
    sum
}

#[inline]
fn popcount_and_slice(a: &[u64], b: &[u64]) -> u64 {
    let mut sum = 0_u64;
    for (&x, &y) in a.iter().zip(b) {
        sum += u64::from((x & y).count_ones());
    }
    sum
}

/// Returns `Some(max_ok)` where `max_ok` is the largest pixel count NOT exceeding `limit` over
/// `region_pixels`, or `None` if even `0` pixels exceeds `limit`.
#[inline]
fn max_allowed_under_limit(limit: crate::rule_set::AreaLimit, region_pixels: u64) -> Option<u64> {
    if limit.is_exceeded(0, region_pixels) {
        return None;
    }
    let num = u128::from(region_pixels) * u128::from(limit.numerator);
    let den = u128::from(limit.denominator);
    let max_ok_128 = match limit.comparison {
        crate::rule_set::Comparison::MoreThan => num / den,
        crate::rule_set::Comparison::OrMore => num.div_ceil(den).saturating_sub(1),
    };
    let max_ok = u64::try_from(max_ok_128).unwrap_or(u64::MAX);
    debug_assert!(!limit.is_exceeded(max_ok, region_pixels));
    debug_assert!(max_ok == u64::MAX || limit.is_exceeded(max_ok + 1, region_pixels));
    Some(max_ok)
}

/// Exact Pigeonhole Principle upper threshold for `window` inside `frame_size`:
/// if a pixel set has strictly more than this count globally, at least one `win_w × win_h`
/// window is mathematically guaranteed to strictly exceed `max_ok`.
#[inline]
fn window_pigeonhole_bound(frame_size: FrameSize, window: Window, max_ok: u64) -> u64 {
    let w = usize::try_from(window.width)
        .unwrap_or(frame_size.width)
        .min(frame_size.width)
        .max(1);
    let h = usize::try_from(window.height)
        .unwrap_or(frame_size.height)
        .min(frame_size.height)
        .max(1);
    let cover_x = frame_size.width.div_ceil(w) as u64;
    let cover_y = frame_size.height.div_ceil(h) as u64;
    cover_x.saturating_mul(cover_y).saturating_mul(max_ok)
}

/// Accumulates `16×16` coarse tile pixel counts from a 1-bit pixel bitmask across word range
/// `min_w..max_w` into `tile_counts` (`th * tw`).
fn accumulate_tile_counts_from_word_fn(
    frame_size: FrameSize,
    min_w: usize,
    max_w: usize,
    get_word: impl Fn(usize) -> u64,
    tile_counts: &mut Vec<u32>,
) {
    let width = frame_size.width;
    let height = frame_size.height;
    let tw = width.div_ceil(COARSE_TILE);
    let th = height.div_ceil(COARSE_TILE);
    tile_counts.clear();
    tile_counts.resize(tw * th, 0);
    if min_w < max_w {
        if width.is_multiple_of(64) {
            let words_per_row = width / 64;
            let mut row = min_w / words_per_row;
            let mut col_w = min_w % words_per_row;
            for w_idx in min_w..max_w {
                let w = get_word(w_idx);
                if w != 0 {
                    let ty_off = (row >> 4) * tw + (col_w << 2);
                    tile_counts[ty_off] += (w & 0xFFFF).count_ones();
                    tile_counts[ty_off + 1] += ((w >> 16) & 0xFFFF).count_ones();
                    tile_counts[ty_off + 2] += ((w >> 32) & 0xFFFF).count_ones();
                    tile_counts[ty_off + 3] += (w >> 48).count_ones();
                }
                col_w += 1;
                if col_w == words_per_row {
                    col_w = 0;
                    row += 1;
                }
            }
        } else {
            let pixels = width * height;
            let mut row = (min_w * 64) / width;
            let mut col = (min_w * 64) % width;
            for w_idx in min_w..max_w {
                let mut w = get_word(w_idx);
                if w != 0 {
                    let base = w_idx * 64;
                    if base >= pixels {
                        w = 0;
                    } else if pixels - base < 64 {
                        w &= (1_u64 << (pixels - base)) - 1;
                    }
                    let mut r = row;
                    let mut c = col;
                    let mut prev_b = 0_usize;
                    while w != 0 {
                        let b = w.trailing_zeros() as usize;
                        w &= w - 1;
                        c += b - prev_b;
                        prev_b = b;
                        while c >= width {
                            c -= width;
                            r += 1;
                        }
                        tile_counts[(r >> 4) * tw + (c >> 4)] += 1;
                    }
                }
                col += 64;
                while col >= width {
                    col -= width;
                    row += 1;
                }
            }
        }
    }
}

/// Accumulates `16×16` coarse tile pixel counts from a 1-bit pixel bitmask across word range
/// `min_w..max_w` into `tile_counts` and builds [`CoarseTiles`].
fn coarse_tiles_from_word_fn(
    frame_size: FrameSize,
    min_w: usize,
    max_w: usize,
    get_word: impl Fn(usize) -> u64,
    tile_counts: &mut Vec<u32>,
) -> CoarseTiles {
    accumulate_tile_counts_from_word_fn(frame_size, min_w, max_w, get_word, tile_counts);
    CoarseTiles::from_flat_counts(frame_size.width, frame_size.height, tile_counts)
}

/// Accumulates `16×16` coarse tile pixel counts from ONLY the non-zero word indices `nz_words`
/// (with `width % 64 == 0`), avoiding full-frame word scans on sparse frames.
fn coarse_tiles_from_nz_words(
    frame_size: FrameSize,
    nz_words: &[usize],
    get_word: impl Fn(usize) -> u64,
    tile_counts: &mut Vec<u32>,
) -> CoarseTiles {
    let width = frame_size.width;
    let height = frame_size.height;
    let tw = width.div_ceil(COARSE_TILE);
    let th = height.div_ceil(COARSE_TILE);
    tile_counts.clear();
    tile_counts.resize(tw * th, 0);
    if width.is_multiple_of(64) {
        let words_per_row = width / 64;
        for &w_idx in nz_words {
            let w = get_word(w_idx);
            if w != 0 {
                let row = w_idx / words_per_row;
                let col_w = w_idx - row * words_per_row;
                let ty_off = (row >> 4) * tw + (col_w << 2);
                tile_counts[ty_off] += (w & 0xFFFF).count_ones();
                tile_counts[ty_off + 1] += ((w >> 16) & 0xFFFF).count_ones();
                tile_counts[ty_off + 2] += ((w >> 32) & 0xFFFF).count_ones();
                tile_counts[ty_off + 3] += (w >> 48).count_ones();
            }
        }
    } else {
        let pixels = width * height;
        for &w_idx in nz_words {
            let mut w = get_word(w_idx);
            if w == 0 {
                continue;
            }
            let base = w_idx * 64;
            if base >= pixels {
                continue;
            }
            if pixels - base < 64 {
                w &= (1_u64 << (pixels - base)) - 1;
            }
            let mut r = base / width;
            let mut c = base % width;
            let mut prev_b = 0_usize;
            while w != 0 {
                let b = w.trailing_zeros() as usize;
                w &= w - 1;
                c += b - prev_b;
                prev_b = b;
                while c >= width {
                    c -= width;
                    r += 1;
                }
                tile_counts[(r >> 4) * tw + (c >> 4)] += 1;
            }
        }
    }
    CoarseTiles::from_flat_counts(width, height, tile_counts)
}

/// Given `16×16` flat `tile_counts` (`tile_h * tile_w`) for a `64`-pixel-aligned frame, computes
/// packed per-tile-row `u64` word masks (`tile_h * (width / 64)`) covering ONLY tiles that lie
/// inside at least one windowed cohort's `win_w × win_h` window whose `CoarseTiles` upper bound
/// exceeds `spec.limit`.
///
/// Returns `None` when NO window of ANY windowed cohort can exceed its limit.
#[expect(
    clippy::similar_names,
    reason = "paired x/y tile coordinates and spans"
)]
fn candidate_tile_word_masks(
    frame_size: FrameSize,
    tile_counts: &[u32],
    cohorts: &[CertCohortSpec],
) -> Option<Vec<u64>> {
    let width = frame_size.width;
    let height = frame_size.height;
    if width == 0 || height == 0 || !width.is_multiple_of(64) {
        return None;
    }
    let tile_w = width.div_ceil(COARSE_TILE);
    let tile_h = height.div_ceil(COARSE_TILE);
    let stride = tile_w + 1;
    let mut sums = vec![0_u32; stride * (tile_h + 1)];
    for ty in 0..tile_h {
        let above_base = ty * stride;
        let cur_base = (ty + 1) * stride;
        let row_counts = &tile_counts[ty * tile_w..(ty + 1) * tile_w];
        let mut row_acc = 0_u32;
        for (tx, &c) in row_counts.iter().enumerate() {
            row_acc += c;
            sums[cur_base + tx + 1] = sums[above_base + tx + 1] + row_acc;
        }
    }
    let rect_sum = |tx0: usize, ty0: usize, tx1: usize, ty1: usize| -> u32 {
        let up_to = |tx: usize| sums[ty1 * stride + tx] - sums[ty0 * stride + tx];
        up_to(tx1) - up_to(tx0)
    };
    let mut diff = vec![0_i32; stride * (tile_h + 1)];
    let mut any_hot = false;
    for spec in cohorts {
        if !spec.is_windowed {
            continue;
        }
        let w = usize::try_from(spec.window.width)
            .unwrap_or(width)
            .min(width);
        let h = usize::try_from(spec.window.height)
            .unwrap_or(height)
            .min(height);
        if w == 0 || h == 0 {
            continue;
        }
        let max_tx = (width - w) / COARSE_TILE;
        let max_ty = (height - h) / COARSE_TILE;
        let tw_in = w / COARSE_TILE;
        let th_in = h / COARSE_TILE;
        let tw_sup = (w + COARSE_TILE - 2) / COARSE_TILE + 1;
        let th_sup = (h + COARSE_TILE - 2) / COARSE_TILE + 1;
        let max_win_px = u32::try_from(w * h).unwrap_or(u32::MAX);
        let has_core = tw_in >= 2 && th_in >= 2;
        let core_area = if has_core {
            u32::try_from(((tw_in - 1) * COARSE_TILE) * ((th_in - 1) * COARSE_TILE))
                .unwrap_or(u32::MAX)
        } else {
            0
        };
        let core_slack = max_win_px.saturating_sub(core_area);
        for ty in 0..=max_ty {
            let end_y = (ty + th_sup).min(tile_h);
            for tx in 0..=max_tx {
                let end_x = (tx + tw_sup).min(tile_w);
                let rect_cnt = rect_sum(tx, ty, end_x, end_y);
                let upper = if has_core {
                    let core_cnt = rect_sum(tx + 1, ty + 1, tx + tw_in, ty + th_in);
                    core_cnt + (rect_cnt - core_cnt).min(core_slack)
                } else {
                    rect_cnt.min(max_win_px)
                };
                if spec.exceeds_count(u64::from(upper)) {
                    any_hot = true;
                    diff[ty * stride + tx] += 1;
                    diff[ty * stride + end_x] -= 1;
                    diff[end_y * stride + tx] -= 1;
                    diff[end_y * stride + end_x] += 1;
                }
            }
        }
    }
    if !any_hot {
        return None;
    }
    let words_per_row = width / 64;
    let mut word_masks = vec![0_u64; tile_h * words_per_row];
    let mut prev_row = vec![0_i32; tile_w];
    for ty in 0..tile_h {
        let mut run = 0_i32;
        let d_off = ty * stride;
        let w_off = ty * words_per_row;
        for tx in 0..tile_w {
            run += diff[d_off + tx];
            let val = prev_row[tx] + run;
            prev_row[tx] = val;
            if val > 0 {
                let col_w = tx >> 2;
                let nib = (tx & 3) << 4;
                word_masks[w_off + col_w] |= 0xFFFF_u64 << nib;
            }
        }
    }
    Some(word_masks)
}

/// Returns `true` iff `popcount(A ^ B) = pop_a + pop_b - 2 * popcount(A & B) > max_ok`,
/// scanning only the overlapping word slices `a_ov` and `b_ov` with early exit.
#[inline]
fn xor_exceeds_max_ok(pop_a: u64, pop_b: u64, a_ov: &[u64], b_ov: &[u64], max_ok: u64) -> bool {
    let sum = pop_a.saturating_add(pop_b);
    if sum <= max_ok {
        return false;
    }
    // Need `sum - 2 * and_pop <= max_ok` <=> `and_pop >= ceil((sum - max_ok) / 2)`.
    let needed_and = (sum - max_ok).div_ceil(2);
    let total_words = a_ov.len();
    if (total_words as u64).saturating_mul(64) < needed_and {
        return true;
    }
    let mut and_pop = 0_u64;
    let mut idx = 0_usize;
    while idx < total_words {
        let end = (idx + 64).min(total_words);
        for (&x, &y) in a_ov[idx..end].iter().zip(&b_ov[idx..end]) {
            and_pop += u64::from((x & y).count_ones());
        }
        if and_pop >= needed_and {
            return false;
        }
        let rem_words = (total_words - end) as u64;
        if and_pop.saturating_add(rem_words.saturating_mul(64)) < needed_and {
            return true;
        }
        idx = end;
    }
    and_pop < needed_and
}

/// Allocates a zeroed full-frame bitmask buffer from a pool while respecting `max_buffers`.
#[inline]
fn alloc_pooled_buf(
    spares: &mut Vec<Vec<u64>>,
    allocated: &mut usize,
    other_allocated: usize,
    max_buffers: usize,
    frame_red_words: usize,
) -> Option<Vec<u64>> {
    if let Some(buf) = spares.pop() {
        Some(buf)
    } else if other_allocated.saturating_add(*allocated) < max_buffers {
        *allocated += 1;
        Some(vec![0_u64; frame_red_words])
    } else {
        None
    }
}

/// Computes `a[ov_lo..ov_hi] & b[ov_lo..ov_hi]` into a pooled zeroed buffer, returning
/// `FrontAnd::Empty` (sound fallback) if the intersection is all zero or the shared ring budget
/// is exhausted.
#[expect(
    clippy::too_many_arguments,
    reason = "borrows disjoint ring-pool fields during flip_back_into_front without cloning"
)]
fn build_and_mask(
    a: &[u64],
    b: &[u64],
    ov_lo: usize,
    ov_hi: usize,
    spares: &mut Vec<Vec<u64>>,
    and_allocated: &mut usize,
    or_allocated: usize,
    max_buffers: usize,
    frame_red_words: usize,
) -> FrontAnd {
    if ov_lo >= ov_hi {
        return FrontAnd::Empty;
    }
    let mut buf = if let Some(buf) = spares.pop() {
        buf
    } else if or_allocated.saturating_add(*and_allocated) < max_buffers {
        *and_allocated += 1;
        vec![0_u64; frame_red_words]
    } else {
        return FrontAnd::Empty;
    };
    let mut new_min = usize::MAX;
    let mut new_max = 0_usize;
    for (off, (dst, (&x, &y))) in buf[ov_lo..ov_hi]
        .iter_mut()
        .zip(a[ov_lo..ov_hi].iter().zip(&b[ov_lo..ov_hi]))
        .enumerate()
    {
        let v = x & y;
        *dst = v;
        if v != 0 {
            let w = ov_lo + off;
            if new_min == usize::MAX {
                new_min = w;
            }
            new_max = w + 1;
        }
    }
    if new_min < new_max {
        FrontAnd::Mask {
            min_w: new_min,
            max_w: new_max,
            words: buf,
        }
    } else {
        spares.push(buf);
        FrontAnd::Empty
    }
}

/// Static per-cohort metadata needed by `Level1Certifier` and `run_level15_check_with`
/// (copied once when spawning [`AsyncLazyRedWorker`], excluding growing Pass-1 vectors).
#[derive(Clone, Copy, Debug)]
struct WorkerCohortMeta {
    settings: red_cohorts::Settings,
    is_windowed: bool,
    max_ok: Option<u64>,
    pigeonhole_bound: u64,
}

impl WorkerCohortMeta {
    #[inline]
    fn from_deferred(c: &DeferredCohort) -> Self {
        Self {
            settings: c.settings,
            is_windowed: c.is_windowed,
            max_ok: c.max_ok,
            pigeonhole_bound: c.pigeonhole_bound,
        }
    }

    #[inline]
    fn to_cert_spec(self) -> CertCohortSpec {
        CertCohortSpec {
            limit: self.settings.limit,
            window: self.settings.window,
            admission: self.settings.admission,
            is_windowed: self.is_windowed,
            max_ok: self.max_ok,
            pigeonhole_bound: self.pigeonhole_bound,
        }
    }
}

/// Owned Pass-1 1-bit saturated-red bitmask entry shared zero-copy with [`AsyncLazyRedWorker`].
#[derive(Debug)]
enum OwnedPass1RedBits {
    Empty,
    Mask {
        red_popcount: u64,
        min_w: usize,
        max_w: usize,
        words: Arc<Vec<u64>>,
    },
    Unknown,
}

impl OwnedPass1RedBits {
    #[inline]
    fn as_ref(&self) -> Pass1RedBitsRef<'_> {
        match self {
            Self::Empty => Pass1RedBitsRef::Empty,
            Self::Mask {
                red_popcount,
                min_w,
                max_w,
                words,
            } => Pass1RedBitsRef::Slice {
                red_popcount: *red_popcount,
                min_w: *min_w,
                words: &words[*min_w..*max_w],
            },
            Self::Unknown => Pass1RedBitsRef::Unknown,
        }
    }
}

/// One Level-1 (+ optional Level-1.5) certification stretch dispatched to [`AsyncLazyRedWorker`].
struct BgL1Job {
    st: Level1Stretch,
    window_from_monotonic: bool,
    oldest_num: FrameNumber,
    /// Shallow `Arc::clone`s of `pictures` covering `oldest_num..=st.last`.
    window_pictures: Vec<Arc<Frame>>,
    /// `window_from` values covering `oldest_num..=st.last` (indexed by `num - oldest_num`).
    window_from_slice: Vec<FrameNumber>,
    /// `timestamps` covering `oldest_num..=st.last` (indexed by `num - oldest_num`).
    timestamps_slice: Vec<Timestamp>,
    /// Per-frame `(pass1_red, max_bit_qual_origin)` covering `st.first..=st.last`
    /// (indexed by `num - st.first`).
    l1_meta: Vec<(OwnedPass1RedBits, FrameNumber)>,
    gate: Gate,
}

/// Command sent to [`AsyncLazyRedWorker`].
enum BgL1Cmd {
    Stretch(BgL1Job),
    ClearIdleRing { check_w_from: FrameNumber },
    DropIdleCert { check_num: FrameNumber },
}

/// Stats increment produced by one background [`BgL1Job`].
#[cfg(test)]
#[derive(Default)]
struct BgL1StatsDelta {
    l1_stretches: u64,
    bg_stretches: u64,
    l1_push_f: u64,
    l1_rgb_f: u64,
    l1_full_rgb_alloc_f: u64,
    l1_chrom_f: u64,
    l15_reads: u64,
}

/// Completion result returned from [`AsyncLazyRedWorker`] to [`LazyRedShare`].
struct BgL1Result {
    max_uncertified: FrameNumber,
    local_exact_results: Vec<(usize, FrameNumber, u32, Option<OverTheLimit>)>,
    #[cfg(test)]
    stats_delta: BgL1StatsDelta,
}

/// Bounded in-flight job queue capacity for [`AsyncLazyRedWorker`] backpressure.
const BG_L1_CHANNEL_CAP: usize = 4;

/// Persistent background worker executing online Level-1 + Level-1.5 certification off the
/// consumer thread so Pass-1 `batch_all6` overlaps cleanly with red-share certification.
struct AsyncLazyRedWorker {
    tx: Option<std::sync::mpsc::SyncSender<BgL1Cmd>>,
    rx: std::sync::mpsc::Receiver<BgL1Result>,
    handle: Option<std::thread::JoinHandle<()>>,
    last_stretch_end: FrameNumber,
    idle_notified: bool,
}

impl core::fmt::Debug for AsyncLazyRedWorker {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AsyncLazyRedWorker")
            .field("active", &self.handle.is_some())
            .finish_non_exhaustive()
    }
}

impl Drop for AsyncLazyRedWorker {
    fn drop(&mut self) {
        drop(self.tx.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl AsyncLazyRedWorker {
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "spawns persistent background Level-1/1.5 certifier with dedicated bounded Bands pool"
    )]
    fn spawn(
        photometry: usize,
        initial_cert: Option<Level1Certifier>,
        frame_size: FrameSize,
        cohorts: Vec<WorkerCohortMeta>,
        photometer: Arc<Photometer>,
        table_256: &[u32; 256],
        distance: ChromaticityDistance,
        worker_threads: usize,
    ) -> Result<Self, std::io::Error> {
        let table_256 = *table_256;
        let (job_tx, job_rx) = std::sync::mpsc::sync_channel::<BgL1Cmd>(BG_L1_CHANNEL_CAP);
        let (res_tx, res_rx) = std::sync::mpsc::channel::<BgL1Result>();
        let handle = std::thread::Builder::new()
            .name(format!("sc-lazy-red-p{photometry}"))
            .spawn(move || {
                let worker_bands = core::num::NonZeroUsize::new(worker_threads)
                    .and_then(|n| Bands::with_threads(frame_size.width, n).ok())
                    .unwrap_or_else(|| Bands::new(frame_size.width));
                let mut cert_opt = initial_cert;
                let mut walk = WalkBudget::default();
                let mut uncertified_to: FrameNumber = 0;
                let cohort_specs: Vec<CertCohortSpec> = cohorts
                    .iter()
                    .copied()
                    .map(WorkerCohortMeta::to_cert_spec)
                    .collect();
                while let Ok(cmd) = job_rx.recv() {
                    match cmd {
                        BgL1Cmd::DropIdleCert { check_num } => {
                            if let Some(cert) = cert_opt.as_ref()
                                && check_num > cert.next_expected.saturating_add(64)
                            {
                                cert_opt = None;
                            }
                        }
                        BgL1Cmd::ClearIdleRing { check_w_from } => {
                            if let Some(cert) = cert_opt.as_mut()
                                && check_w_from > cert.next_expected
                                && !cert.ring.is_empty()
                            {
                                cert.clear_ring();
                            }
                        }
                        BgL1Cmd::Stretch(job) => {
                            #[cfg(test)]
                            let mut delta = BgL1StatsDelta {
                                l1_stretches: 1,
                                bg_stretches: 1,
                                ..BgL1StatsDelta::default()
                            };
                            let mut max_uncertified: FrameNumber = 0;
                            let mut local_exact_results: Vec<(
                                usize,
                                FrameNumber,
                                u32,
                                Option<OverTheLimit>,
                            )> = Vec::new();

                            let mut cert = cert_opt.take().unwrap_or_else(|| {
                                Level1Certifier::new_from_specs(
                                    job.st.first,
                                    &job.st.checks,
                                    frame_size,
                                    cohort_specs.clone(),
                                    Arc::clone(&photometer),
                                    &table_256,
                                    distance,
                                )
                            });
                            let can_continue = job.window_from_monotonic
                                && cert.first <= job.st.first
                                && job.st.first <= cert.next_expected
                                && cert.next_expected <= job.st.last
                                && cert.ring.front().is_some_and(|e| e.number <= job.st.first)
                                && job.st.checks.iter().all(|chk| {
                                    let bit = 1_u64 << chk.cohort_slot;
                                    cert.ring.iter().all(|e| {
                                        e.number <= chk.w_from
                                            || e.number > chk.number
                                            || (e.computed_cohort_mask & bit) != 0
                                    })
                                });
                            let push_start = if can_continue {
                                cert.set_checks(&job.st.checks);
                                cert.max_uncertified = 0;
                                cert.next_expected
                            } else {
                                cert.reset_for_stretch(job.st.first, &job.st.checks);
                                job.st.first
                            };
                            #[cfg(test)]
                            let (pushed_before, rgb_before, chrom_before) = (
                                cert.pushed_frames,
                                cert.rgb_extracted_frames,
                                cert.chrom_frames,
                            );

                            for num in push_start..=job.st.last {
                                let win_idx = (num - job.oldest_num) as usize;
                                let wf = job.window_from_slice[win_idx];
                                let meta_idx = (num - job.st.first) as usize;
                                let (ref pass1_red, max_bit_o) = job.l1_meta[meta_idx];
                                cert.push_frame(
                                    num,
                                    wf,
                                    FrameInput::Arc(Arc::clone(&job.window_pictures[win_idx])),
                                    pass1_red.as_ref(),
                                    max_bit_o,
                                    &worker_bands,
                                );
                                if !cert.failed_checks.is_empty() {
                                    let failed = core::mem::take(&mut cert.failed_checks);
                                    for chk in failed {
                                        if chk.w_from <= uncertified_to {
                                            uncertified_to = uncertified_to.max(chk.number);
                                            max_uncertified = max_uncertified.max(chk.number);
                                            continue;
                                        }
                                        let outcome = run_level15_check_with(
                                            chk,
                                            &cert,
                                            (job.window_pictures.as_slice(), &[]),
                                            job.oldest_num,
                                            true,
                                            job.window_from_monotonic,
                                            job.oldest_num,
                                            &job.window_from_slice,
                                            &job.timestamps_slice,
                                            frame_size,
                                            cohorts[chk.cohort_slot],
                                            &photometer,
                                            &table_256,
                                            distance,
                                            job.gate,
                                            &mut walk,
                                            &worker_bands,
                                        );
                                        match outcome {
                                            Level15Outcome::Certified => {}
                                            Level15Outcome::LocalExact { count, area } => {
                                                if count > 0 || area.is_some() {
                                                    local_exact_results.push((
                                                        chk.cohort_slot,
                                                        chk.number,
                                                        count,
                                                        area,
                                                    ));
                                                }
                                            }
                                            Level15Outcome::Uncertified => {
                                                uncertified_to = uncertified_to.max(chk.number);
                                                max_uncertified = max_uncertified.max(chk.number);
                                            }
                                        }
                                    }
                                }
                            }

                            #[cfg(test)]
                            {
                                delta.l1_push_f = cert.pushed_frames - pushed_before;
                                delta.l1_rgb_f = cert.rgb_extracted_frames - rgb_before;
                                delta.l1_full_rgb_alloc_f =
                                    cert.ring
                                        .iter()
                                        .filter(|cf| {
                                            cf.has_rgb
                                                || !cf.r.is_empty()
                                                || !cf.g.is_empty()
                                                || !cf.b.is_empty()
                                        })
                                        .count() as u64;
                                delta.l1_chrom_f = cert.chrom_frames - chrom_before;
                                delta.l15_reads = core::mem::take(&mut walk.reads);
                            }
                            cert_opt = Some(cert);
                            // Release `Arc<Frame>` and `Arc<Vec<u64>>` handles immediately after each stretch.
                            drop(job);

                            if res_tx
                                .send(BgL1Result {
                                    max_uncertified,
                                    local_exact_results,
                                    #[cfg(test)]
                                    stats_delta: delta,
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    }
                }
                drop(cert_opt);
                drop(worker_bands);
            })?;
        Ok(Self {
            tx: Some(job_tx),
            rx: res_rx,
            handle: Some(handle),
            last_stretch_end: 0,
            idle_notified: true,
        })
    }
}

/// Deferred 8-bit `RedShare` state attached to a replay-capable `Analyzer`
/// (supports both `OfcomTable` and `BT.1886` photometries, and both `WholeFrame` and
/// `Region::Window` cohorts).
#[derive(Debug)]
pub(super) struct LazyRedShare {
    pub(super) red_detection: usize,
    pub(super) photometry: usize,
    distance: ChromaticityDistance,
    photometer: Arc<Photometer>,
    table_256: [u32; 256],
    frame_size: FrameSize,
    cohorts: Vec<DeferredCohort>,
    has_windowed_cohort: bool,
    scratch_tile_counts: Vec<u32>,
    affected_rules: Vec<AffectedRule>,
    /// Per-frame `OfcomTable` saturated-red pixel count (indexed by `number - 1`).
    red_popcount: Vec<u32>,
    /// Per-frame tight upper bound on `|(OR_{t in W_T} Red(t)) & !(AND_{t in W_T} Red(t))|`:
    /// exact 1-bit changing-red count when `win_sum > limit`, or `win_sum` otherwise (indexed by `number - 1`).
    window_red_union_ub: Vec<u64>,
    /// Whether `window_red_union_ub[t]` came from exact `|OR & !AND|` (not `win_sum` fallback).
    window_red_union_exact: Vec<bool>,
    /// Number of `u64` words in a full-frame 1-bit pixel bitmask (`pixels.div_ceil(64)`).
    frame_red_words: usize,
    /// Maximum number of full-frame `Vec<u64>` buffers permitted in the exact 1-bit ring pool.
    max_ring_buffers: usize,
    /// Total full-frame `Vec<u64>` per-frame ring buffers currently allocated (`live + spares`).
    ring_buffers_allocated: usize,
    /// Total full-frame `Vec<u64>` suffix-OR ring buffers currently allocated (`live + spares`).
    or_buffers_allocated: usize,
    /// Total full-frame `Vec<u64>` suffix-AND ring buffers currently allocated (`live + spares`).
    and_buffers_allocated: usize,
    /// Zeroed reusable full-frame `Vec<u64>` per-frame buffers (`len == frame_red_words`) returned on eviction.
    red_bits_spares: Vec<Vec<u64>>,
    /// Zeroed reusable full-frame `Vec<u64>` suffix-OR buffers (`len == frame_red_words`) returned on eviction.
    or_bits_spares: Vec<Vec<u64>>,
    /// Zeroed reusable full-frame `Vec<u64>` suffix-AND buffers (`len == frame_red_words`) returned on eviction.
    and_bits_spares: Vec<Vec<u64>>,
    /// Front stack of the two-stack sliding-window `(OR, AND)` (strictly decreasing frame numbers;
    /// `front_masks.last()` is the oldest frame and holds the suffix-OR and suffix-AND of `front_masks`).
    front_masks: Vec<FrontEntry>,
    /// Exact individual 1-bit saturated-red masks for all active non-empty frames in `[window_from..=T]`
    /// (strictly increasing frame numbers). Entries `[0..back_start_idx]` correspond in reverse order to
    /// `front_masks`; entries `[back_start_idx..]` are the back queue not yet flipped into `front_masks`.
    window_frames: VecDeque<(FrameNumber, ExactRedBits)>,
    /// Grace tail of recently evicted per-frame 1-bit saturated-red masks (`< window_from(newest)`),
    /// capped at `RECENT_EVICTED_CAP` entries and pruned after each online Level 1 pass so batched
    /// online certification avoids `Pass1RedBitsRef::Unknown`. Strictly increasing frame numbers.
    recent_evicted: VecDeque<(FrameNumber, ExactRedBits)>,
    /// Index into `window_frames` where the unflipped back queue begins (`== front_masks.len()`).
    back_start_idx: usize,
    /// Number of prefix elements of `window_frames[back_start_idx..]` already folded into `back_agg_words` / `back_and_words`.
    back_synced: usize,
    /// Aggregate OR state of `window_frames[back_start_idx..back_start_idx + back_synced]`.
    back_agg: BackAgg,
    /// Reusable full-frame buffer holding the OR of the synced back prefix, zero outside `[min_w..max_w]`.
    back_agg_words: Vec<u64>,
    /// Aggregate AND state of `window_frames[back_start_idx..back_start_idx + back_synced]`.
    back_and: BackAnd,
    /// Reusable full-frame buffer holding the AND of the synced back prefix, zero outside `[min_w..max_w]`.
    back_and_words: Vec<u64>,
    /// Most recent frame number with `red_popcount == 0` (`0` = none). Whenever
    /// `last_zero_red_frame >= window_from`, `AND_{t in W_T} Red(t)` is identically zero.
    last_zero_red_frame: FrameNumber,
    /// Highest frame number evicted from `front_masks` / `window_frames` (guards against non-monotonic `window_from`).
    evicted_up_to: FrameNumber,
    /// Whether `window_from` has remained monotonically non-decreasing across all frames so far.
    window_from_monotonic: bool,
    /// Per-frame `COUNTING_WINDOW` start frame (indexed by `number - 1`).
    window_from: Vec<FrameNumber>,
    /// Per-frame timestamp (indexed by `number - 1`).
    timestamps: Vec<Timestamp>,
    /// Prefix sum of `red_popcount` (`cum_red[k] = sum_{i < k} red_popcount[i]`).
    cum_red: Vec<u64>,
    /// Highest frame number already screened (and certified if candidate) online from the
    /// in-memory `ReplayWindow`.
    online_checked_up_to: FrameNumber,
    /// Earliest frame number `> online_checked_up_to` that triggered `cond_a || cond_b` (`0` = none).
    first_pending_candidate: FrameNumber,
    /// Latest frame number that triggered `cond_a || cond_b` (`0` = none).
    last_pending_candidate: FrameNumber,
    /// Highest candidate frame number that failed online certification (or hit `cond_b`).
    online_max_uncertified: FrameNumber,
    /// Persistent Level 1 certifier reused across consecutive synchronous `certify_online_from_window`
    /// calls to avoid redundant ring reallocation on continuous red scenes.
    online_l1: Option<Level1Certifier>,
    /// Persistent background online Level-1/1.5 certifier lazily spawned when `bands.thread_count() >= 4`
    /// and `oldest_num > 1` so Pass-1 `batch_all6` overlaps cleanly with red-share certification.
    bg_worker: Option<AsyncLazyRedWorker>,
    /// What Level 1.5 has spent on looking far back, on this thread.
    walk: WalkBudget,
    /// Bounded in-memory Level-2 exact runner that advances ONLY up to `online_max_uncertified`
    /// while required prefix frames remain resident in `ReplayWindow` (avoiding both external
    /// disk replay and runaway full-movie Level-2 streaming).
    in_memory_l2: Option<Box<Level2Runner>>,
    /// Per deferred cohort slot: exact local Stage-1.5B `(frame_number, count, area)` records
    /// settled in-RAM without external Level-2 replay. Applied when transitioning to `Settled`
    /// (or merged past `max_frame` when Level-2 runs for an earlier uncertified frame).
    local_exact_results: Vec<Vec<(FrameNumber, u32, Option<OverTheLimit>)>>,
    /// Rolling ring of per-frame `16×16` [`TileRedSummary`] slices aligned with `[window_from..=T]`
    /// (populated for `BT.709` `1/5` `p=0` via Pass-1 All-6 photometry, ~64 KiB/frame at 1080p).
    tile_summaries: VecDeque<(FrameNumber, Vec<TileRedSummary>)>,
    /// Reusable pooled `Vec<TileRedSummary>` buffers returned on window eviction.
    tile_summary_spares: Vec<Vec<TileRedSummary>>,
    /// Scratch `16×16` tile count buffer reused during Level-0.5 `TileRedSummary`-pruned scans.
    scratch_d_tile_counts: Vec<u32>,
    /// Whether `photometer` is `BT.709` with `1/5` distance and `< 2^24` linear table (required for
    /// `TileRedSummary` UV-box pruning).
    supports_tile_summary: bool,
    #[cfg(test)]
    stats: LazyRedStats,
    phase: LazyPhase,
}

impl LazyRedShare {
    /// Returns all eligible 8-bit `PhotometricModel::OfcomTable` `Region::WholeFrame`
    /// `RedTest::Own` `GradualRed::RedShare` deferred states (`Ofcom Annex 1`, `ISO 9241-391`).
    ///
    /// `BT.1886` (`WCAG`, `ITU-R`, `NHK`) runs eager `RedShare8` in Pass 1 shared across all
    /// `BT.1886` cohorts so it never triggers an external Level-2 disk replay.
    #[expect(
        clippy::too_many_lines,
        reason = "checks eligibility across photometries, cohorts, and rules before constructing deferred states"
    )]
    pub(super) fn try_new_all(
        bit_depth_bits: u8,
        frame_size: FrameSize,
        photometries: &[PhotometryStage],
        red_detections: &[RedDetectionStage],
        red_cohorts: &[Cohorts],
        countings: &[super::counting::CountingStage],
        rules: &[RuleState],
    ) -> Vec<Self> {
        if bit_depth_bits != 8 {
            return Vec::new();
        }
        let fpx = frame_pixels(frame_size);
        let frame_red_words = usize::try_from(fpx.div_ceil(64)).unwrap_or(0);
        let frame_mask_bytes = frame_red_words.saturating_mul(core::mem::size_of::<u64>());
        let max_ring_buffers = MAX_RED_BITS_RING_BYTES
            .checked_div(frame_mask_bytes)
            .map_or(0, |n| n.max(1));

        let mut eligible: Vec<(bool, usize)> = Vec::new();
        for (ri, rd) in red_detections.iter().enumerate() {
            if rd.test != RedTest::Own || !matches!(rd.gradual, Some(GradualRed::RedShare { .. })) {
                continue;
            }
            let photo = &photometries[rd.photometry];
            if photo.model != PhotometricModel::OfcomTable {
                continue;
            }
            if photo.photometer.table().len() != 256 {
                continue;
            }
            if countings
                .iter()
                .any(|c| matches!(c.detection, Detection::Red(idx) if idx == ri))
            {
                continue;
            }
            let matching_cohorts: Vec<usize> = red_cohorts
                .iter()
                .enumerate()
                .filter(|(_, c)| c.settings.detection == ri)
                .map(|(idx, _)| idx)
                .collect();
            if matching_cohorts.is_empty() {
                continue;
            }
            let all_eligible = matching_cohorts.iter().all(|&c_idx| {
                let settings = red_cohorts[c_idx].settings;
                settings.limit.region == Region::WholeFrame
                    && rules.iter().all(|r| {
                        let uses_lum = r.kinds[0].cohorts.contains(&c_idx);
                        let uses_red = r.kinds[1].cohorts.contains(&c_idx);
                        !uses_lum
                            && (!uses_red
                                // A tier decides on this frame, before red replay.
                                || (r.rule_set.relaxed_tier.is_none()
                                    && r.kinds[1].kind == FlashKind::Red
                                    && r.rule_set.id != RuleSetId::Trace2024
                                    && r.kinds[1].cohorts.last() == Some(&c_idx)
                                    && r.window.map_or(fpx, Window::field_pixels)
                                        == settings.window.field_pixels()))
                    })
            });
            if all_eligible {
                let is_ofcom = photo.model == PhotometricModel::OfcomTable;
                eligible.push((is_ofcom, ri));
            }
        }
        // Keep `OfcomTable` first so `Analyzer::lazy_red_share` always holds `OfcomTable` when
        // present and `Analyzer::lazy_red_share_extra` holds `BT.1886`.
        eligible.sort_by_key(|&(is_ofcom, ri)| (!is_ofcom, ri));

        let mut out = Vec::new();
        for (_, ri) in eligible {
            let pi = red_detections[ri].photometry;
            if out.iter().any(|existing: &Self| existing.photometry == pi) || out.len() >= 2 {
                continue;
            }
            let photometer = Arc::clone(&photometries[pi].photometer);
            let Ok(table_256) = <[u32; 256]>::try_from(photometer.table()) else {
                continue;
            };
            let mut cohorts = Vec::new();
            let mut affected_rules = Vec::new();
            let mut has_windowed_cohort = false;
            for (c_idx, cohort) in red_cohorts.iter().enumerate() {
                if cohort.settings.detection != ri {
                    continue;
                }
                let slot = cohorts.len();
                let mut dep_rules = Vec::new();
                for (r_idx, rule) in rules.iter().enumerate() {
                    if rule.kinds[1].cohorts.contains(&c_idx) {
                        dep_rules.push(r_idx);
                        affected_rules.push(AffectedRule {
                            rule_idx: r_idx,
                            deferred_slot: slot,
                            pass1_failures: Vec::new(),
                        });
                    }
                }
                let is_windowed = cohort.settings.limit.region != Region::WholeFrame;
                has_windowed_cohort |= is_windowed;
                let max_ok = max_allowed_under_limit(
                    cohort.settings.limit,
                    cohort.settings.window.field_pixels(),
                );
                let pigeonhole_bound = if is_windowed {
                    max_ok.map_or(0, |m| {
                        window_pigeonhole_bound(frame_size, cohort.settings.window, m)
                    })
                } else {
                    max_ok.unwrap_or(0)
                };
                cohorts.push(DeferredCohort {
                    cohort_idx: c_idx,
                    settings: cohort.settings,
                    is_windowed,
                    max_ok,
                    pigeonhole_bound,
                    affected_rules: dep_rules,
                    merge_froms: Vec::new(),
                    window_union_ub: Vec::new(),
                    bit_max_qual_origin: Vec::new(),
                });
            }
            let num_cohorts = cohorts.len();
            let supports_tile_summary = has_windowed_cohort
                && photometer.primaries() == crate::colour::Primaries::Bt709
                && red_detections[ri].distance.numerator == 1
                && red_detections[ri].distance.denominator == 5
                && table_256[255] < (1_u32 << 24);
            out.push(Self {
                red_detection: ri,
                photometry: pi,
                distance: red_detections[ri].distance,
                photometer,
                table_256,
                frame_size,
                cohorts,
                has_windowed_cohort,
                scratch_tile_counts: Vec::new(),
                affected_rules,
                red_popcount: Vec::new(),
                window_red_union_ub: Vec::new(),
                window_red_union_exact: Vec::new(),
                frame_red_words,
                max_ring_buffers,
                ring_buffers_allocated: 0,
                or_buffers_allocated: 0,
                and_buffers_allocated: 0,
                red_bits_spares: Vec::new(),
                or_bits_spares: Vec::new(),
                and_bits_spares: Vec::new(),
                front_masks: Vec::new(),
                window_frames: VecDeque::new(),
                recent_evicted: VecDeque::new(),
                back_start_idx: 0,
                back_synced: 0,
                back_agg: BackAgg::Empty,
                back_agg_words: Vec::new(),
                back_and: BackAnd::Uninit,
                back_and_words: Vec::new(),
                last_zero_red_frame: 0,
                evicted_up_to: 0,
                window_from_monotonic: true,
                window_from: Vec::new(),
                timestamps: Vec::new(),
                cum_red: vec![0_u64],
                online_checked_up_to: 0,
                first_pending_candidate: 0,
                last_pending_candidate: 0,
                online_max_uncertified: 0,
                online_l1: None,
                bg_worker: None,
                walk: WalkBudget::default(),
                in_memory_l2: None,
                local_exact_results: vec![Vec::new(); num_cohorts],
                tile_summaries: VecDeque::new(),
                tile_summary_spares: Vec::new(),
                scratch_d_tile_counts: Vec::new(),
                supports_tile_summary,
                #[cfg(test)]
                stats: LazyRedStats::default(),
                phase: LazyPhase::Collecting,
            });
        }
        out
    }

    /// Returns a pooled full-frame per-frame buffer to `red_bits_spares`, zeroing only its active range.
    #[inline]
    fn recycle_red_bits(&mut self, entry: ExactRedBits) {
        if let ExactRedBits::Mask {
            min_w,
            max_w,
            words,
        } = entry
        {
            if let Ok(mut buf) = Arc::try_unwrap(words) {
                buf[min_w..max_w].fill(0);
                self.red_bits_spares.push(buf);
            } else {
                self.ring_buffers_allocated = self.ring_buffers_allocated.saturating_sub(1);
            }
        }
    }

    /// Returns a pooled full-frame suffix-OR buffer to `or_bits_spares`, zeroing only its active range.
    #[inline]
    fn recycle_or_bits(&mut self, entry: ExactRedBits) {
        if let ExactRedBits::Mask {
            min_w,
            max_w,
            words,
        } = entry
        {
            if let Ok(mut buf) = Arc::try_unwrap(words) {
                buf[min_w..max_w].fill(0);
                self.or_bits_spares.push(buf);
            } else {
                self.or_buffers_allocated = self.or_buffers_allocated.saturating_sub(1);
            }
        }
    }

    /// Returns a pooled full-frame AND buffer to `and_bits_spares`, zeroing only its active range.
    #[inline]
    fn recycle_and_bits(&mut self, entry: FrontAnd) {
        if let FrontAnd::Mask {
            min_w,
            max_w,
            mut words,
        } = entry
        {
            words[min_w..max_w].fill(0);
            self.and_bits_spares.push(words);
        }
    }

    /// Resets `back_agg` and `back_and` to empty/uninitialized, zeroing only active word ranges.
    #[inline]
    fn clear_back_agg(&mut self) {
        if let BackAgg::Mask { min_w, max_w } = self.back_agg {
            self.back_agg_words[min_w..max_w].fill(0);
        }
        self.back_agg = BackAgg::Empty;
        if let BackAnd::Mask { min_w, max_w } = self.back_and {
            self.back_and_words[min_w..max_w].fill(0);
        }
        self.back_and = BackAnd::Uninit;
        self.back_synced = 0;
    }

    /// Releases all pooled exact 1-bit ring buffers and any cached online Level 1 certifier once
    /// Pass-1 screening is finished.
    fn release_ring_buffers(&mut self) {
        self.join_bg_worker();
        self.front_masks.clear();
        self.front_masks.shrink_to_fit();
        self.window_frames.clear();
        self.window_frames.shrink_to_fit();
        self.recent_evicted.clear();
        self.recent_evicted.shrink_to_fit();
        self.back_start_idx = 0;
        self.red_bits_spares.clear();
        self.red_bits_spares.shrink_to_fit();
        self.or_bits_spares.clear();
        self.or_bits_spares.shrink_to_fit();
        self.and_bits_spares.clear();
        self.and_bits_spares.shrink_to_fit();
        self.back_agg = BackAgg::Empty;
        self.back_agg_words = Vec::new();
        self.back_and = BackAnd::Uninit;
        self.back_and_words = Vec::new();
        self.back_synced = 0;
        self.ring_buffers_allocated = 0;
        self.or_buffers_allocated = 0;
        self.and_buffers_allocated = 0;
        self.scratch_tile_counts = Vec::new();
        self.scratch_d_tile_counts = Vec::new();
        self.tile_summaries.clear();
        self.tile_summaries.shrink_to_fit();
        self.tile_summary_spares.clear();
        self.tile_summary_spares.shrink_to_fit();
        self.online_l1 = None;
    }

    /// Records a Stage-1.5B exact local settlement result `(number, count, area)` for `slot`,
    /// keeping `local_exact_results[slot]` sorted and deduplicated by `number`.
    fn record_local_exact(
        &mut self,
        slot: usize,
        number: FrameNumber,
        count: u32,
        area: Option<OverTheLimit>,
    ) {
        let entries = &mut self.local_exact_results[slot];
        match entries.binary_search_by_key(&number, |&(f, _, _)| f) {
            Ok(pos) => entries[pos] = (number, count, area),
            Err(pos) => entries.insert(pos, (number, count, area)),
        }
    }

    /// Applies any pending Stage-1.5B exact local results into `rules` and `red_cohorts` and
    /// clears `local_exact_results` (idempotent).
    fn apply_local_exact_results(
        &mut self,
        rules: &mut [RuleState],
        red_cohorts: &mut [Cohorts],
        gate: Gate,
    ) {
        if self.local_exact_results.iter().all(Vec::is_empty) {
            return;
        }
        let merged = vec![false; self.cohorts.len()];
        self.apply_exact_results(&self.local_exact_results, &merged, rules, red_cohorts, gate);
        for v in &mut self.local_exact_results {
            v.clear();
        }
    }

    /// Returns `true` iff every affected rule of cohort `slot` already produced a failure backed
    /// by an earlier synchronized cohort (e.g. `SingleChannel`) at frame `number`.
    fn all_rules_have_earlier_sync_at(&self, slot: usize, number: FrameNumber) -> bool {
        let mut any = false;
        for ar in &self.affected_rules {
            if ar.deferred_slot != slot {
                continue;
            }
            any = true;
            let has_sync = ar
                .pass1_failures
                .binary_search_by_key(&number, |&(f, _, _)| f)
                .is_ok_and(|pos| ar.pass1_failures[pos].2);
            if !has_sync {
                return false;
            }
        }
        any
    }

    #[inline]
    fn max_bit_qual_origin_for(&self, number: FrameNumber) -> FrameNumber {
        let idx = (number - 1) as usize;
        self.cohorts
            .iter()
            .map(|c| {
                c.bit_max_qual_origin
                    .get(idx)
                    .copied()
                    .unwrap_or(number.saturating_sub(1))
            })
            .max()
            .unwrap_or(0)
    }

    fn lookup_pass1_red_bits_ref(&self, number: FrameNumber) -> Pass1RedBitsRef<'_> {
        let pop = u64::from(self.red_popcount[(number - 1) as usize]);
        if pop == 0 {
            return Pass1RedBitsRef::Empty;
        }
        if let Ok(pos) = self
            .window_frames
            .binary_search_by_key(&number, |&(f, _)| f)
            && let ExactRedBits::Mask {
                min_w,
                max_w,
                words,
            } = &self.window_frames[pos].1
        {
            return Pass1RedBitsRef::Slice {
                red_popcount: pop,
                min_w: *min_w,
                words: &words[*min_w..*max_w],
            };
        }
        if let Ok(pos) = self
            .recent_evicted
            .binary_search_by_key(&number, |&(f, _)| f)
            && let ExactRedBits::Mask {
                min_w,
                max_w,
                words,
            } = &self.recent_evicted[pos].1
        {
            return Pass1RedBitsRef::Slice {
                red_popcount: pop,
                min_w: *min_w,
                words: &words[*min_w..*max_w],
            };
        }
        Pass1RedBitsRef::Unknown
    }

    fn lookup_pass1_red_bits_owned(&self, number: FrameNumber) -> OwnedPass1RedBits {
        let pop = u64::from(self.red_popcount[(number - 1) as usize]);
        if pop == 0 {
            return OwnedPass1RedBits::Empty;
        }
        if let Ok(pos) = self
            .window_frames
            .binary_search_by_key(&number, |&(f, _)| f)
            && let ExactRedBits::Mask {
                min_w,
                max_w,
                words,
            } = &self.window_frames[pos].1
        {
            return OwnedPass1RedBits::Mask {
                red_popcount: pop,
                min_w: *min_w,
                max_w: *max_w,
                words: Arc::clone(words),
            };
        }
        if let Ok(pos) = self
            .recent_evicted
            .binary_search_by_key(&number, |&(f, _)| f)
            && let ExactRedBits::Mask {
                min_w,
                max_w,
                words,
            } = &self.recent_evicted[pos].1
        {
            return OwnedPass1RedBits::Mask {
                red_popcount: pop,
                min_w: *min_w,
                max_w: *max_w,
                words: Arc::clone(words),
            };
        }
        OwnedPass1RedBits::Unknown
    }

    fn apply_bg_result(&mut self, res: BgL1Result) {
        self.online_max_uncertified = self.online_max_uncertified.max(res.max_uncertified);
        for (slot, num, count, area) in res.local_exact_results {
            self.record_local_exact(slot, num, count, area);
        }
        #[cfg(test)]
        {
            let d = res.stats_delta;
            self.stats.l1_stretches += d.l1_stretches;
            self.stats.bg_stretches += d.bg_stretches;
            self.stats.l1_push_f += d.l1_push_f;
            self.stats.l1_rgb_f += d.l1_rgb_f;
            self.stats.l1_full_rgb_alloc_f += d.l1_full_rgb_alloc_f;
            self.stats.l1_chrom_f += d.l1_chrom_f;
            self.stats.l15_bg_reads += d.l15_reads;
        }
    }

    fn drain_bg_results(&mut self) {
        let mut pending = Vec::new();
        if let Some(worker) = self.bg_worker.as_ref() {
            while let Ok(res) = worker.rx.try_recv() {
                pending.push(res);
            }
        }
        for res in pending {
            self.apply_bg_result(res);
        }
    }

    /// Deterministically closes the job channel, joins the background worker thread (releasing its
    /// `Level1Certifier` and dedicated `Bands` pool), and drains every completed result. Idempotent.
    fn join_bg_worker(&mut self) {
        let Some(mut worker) = self.bg_worker.take() else {
            return;
        };
        drop(worker.tx.take());
        let panicked = worker
            .handle
            .take()
            .is_some_and(|handle| handle.join().is_err());
        while let Ok(res) = worker.rx.try_recv() {
            self.apply_bg_result(res);
        }
        if panicked {
            self.phase = LazyPhase::Failed;
        }
    }

    /// Prunes `recent_evicted` entries older than `window_from(online_checked_up_to + 1)` once
    /// online certification has advanced, recycling their pooled buffers back into `red_bits_spares`.
    fn prune_recent_evicted(&mut self) {
        if self.recent_evicted.is_empty() || !self.window_from_monotonic {
            return;
        }
        let next_idx = self.online_checked_up_to as usize;
        let prune_before = if let Some(&wf) = self.window_from.get(next_idx) {
            wf
        } else if self.online_checked_up_to > 0 {
            self.window_from[(self.online_checked_up_to - 1) as usize]
        } else {
            return;
        };
        while self
            .recent_evicted
            .front()
            .is_some_and(|&(f, _)| f < prune_before)
        {
            let (_, old) = self.recent_evicted.pop_front().expect("checked non-empty");
            self.recycle_red_bits(old);
        }
    }

    fn maybe_clear_idle_online_l1(&mut self, check_num: FrameNumber) {
        if let Some(cert) = &mut self.online_l1 {
            if check_num > cert.next_expected.saturating_add(64) {
                self.online_l1 = None;
            } else if self.window_from_monotonic
                && check_num > 0
                && self.window_from[(check_num - 1) as usize] > cert.next_expected
                && !cert.ring.is_empty()
            {
                cert.clear_ring();
            }
        }
        if let Some(worker) = self.bg_worker.as_mut()
            && !worker.idle_notified
            && let Some(tx) = worker.tx.as_ref()
        {
            if check_num > worker.last_stretch_end.saturating_add(64) {
                let _ = tx.try_send(BgL1Cmd::DropIdleCert { check_num });
                worker.idle_notified = true;
            } else if self.window_from_monotonic
                && check_num > 0
                && self.window_from[(check_num - 1) as usize]
                    > worker.last_stretch_end.saturating_add(1)
            {
                let _ = tx.try_send(BgL1Cmd::ClearIdleRing {
                    check_w_from: self.window_from[(check_num - 1) as usize],
                });
            }
        }
    }

    /// Assembles a frame's per-band exact 1-bit saturated-red slices into a pooled zeroed buffer.
    fn build_exact_red_bits(&mut self, exact_red_bands: Option<&[RedBitBand]>) -> ExactRedBits {
        let Some(bands) = exact_red_bands else {
            return ExactRedBits::Omitted;
        };
        if self.frame_red_words == 0 || bands.iter().all(|b| b.words.is_empty()) {
            return ExactRedBits::Omitted;
        }
        let other_alloc = self
            .or_buffers_allocated
            .saturating_add(self.and_buffers_allocated);
        if self.red_bits_spares.is_empty()
            && other_alloc.saturating_add(self.ring_buffers_allocated) >= self.max_ring_buffers
            && let Some((_, old)) = self.recent_evicted.pop_front()
        {
            self.recycle_red_bits(old);
        }
        let Some(mut buf) = alloc_pooled_buf(
            &mut self.red_bits_spares,
            &mut self.ring_buffers_allocated,
            other_alloc,
            self.max_ring_buffers,
            self.frame_red_words,
        ) else {
            return ExactRedBits::Omitted;
        };
        let mut min_w = usize::MAX;
        let mut max_w = 0_usize;
        let mut prev_end = 0_usize;
        for band in bands {
            if band.words.is_empty() {
                continue;
            }
            let Some(end) = band.w0.checked_add(band.words.len()) else {
                if min_w < max_w {
                    buf[min_w..max_w].fill(0);
                }
                self.red_bits_spares.push(buf);
                return ExactRedBits::Omitted;
            };
            if end > self.frame_red_words {
                if min_w < max_w {
                    buf[min_w..max_w].fill(0);
                }
                self.red_bits_spares.push(buf);
                return ExactRedBits::Omitted;
            }
            if band.w0 >= prev_end {
                buf[band.w0..end].copy_from_slice(&band.words);
            } else {
                for (dst, &src) in buf[band.w0..end].iter_mut().zip(&band.words) {
                    *dst |= src;
                }
            }
            min_w = min_w.min(band.w0);
            max_w = max_w.max(end);
            prev_end = prev_end.max(end);
        }
        if min_w >= max_w {
            self.red_bits_spares.push(buf);
            return ExactRedBits::Omitted;
        }
        ExactRedBits::Mask {
            min_w,
            max_w,
            words: Arc::new(buf),
        }
    }

    #[inline]
    fn tile_summary_at(&self, frame: FrameNumber) -> Option<&[TileRedSummary]> {
        let pos = self
            .tile_summaries
            .binary_search_by_key(&frame, |&(f, _)| f)
            .ok()?;
        Some(self.tile_summaries[pos].1.as_slice())
    }

    /// Returns the starting index in `self.tile_summaries` if every frame in `[window_from..=number]`
    /// has a retained `TileRedSummary`.
    #[inline]
    fn complete_tile_summaries_start(
        &self,
        window_from: FrameNumber,
        number: FrameNumber,
    ) -> Option<usize> {
        if !self.supports_tile_summary
            || window_from <= self.evicted_up_to
            || number < window_from
            || self.tile_summaries.is_empty()
        {
            return None;
        }
        let expected_len = (number - window_from) as usize + 1;
        let start = self
            .tile_summaries
            .binary_search_by_key(&window_from, |&(f, _)| f)
            .ok()?;
        if self.tile_summaries.len() - start == expected_len
            && self
                .tile_summaries
                .back()
                .is_some_and(|&(f, _)| f == number)
        {
            Some(start)
        } else {
            None
        }
    }

    /// Records Pass-1 per-frame metadata right after frame `number` has updated all `RuleState`s.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "records per-frame red popcount, exact 1-bit red bands, optional TileRedSummary, Level-0.5 pairwise XOR bounds, merge bounds, and Pass-1 failures"
    )]
    pub(super) fn record_frame(
        &mut self,
        number: FrameNumber,
        timestamp: Timestamp,
        window_from: FrameNumber,
        red_popcount: u32,
        exact_red_bands: Option<&[RedBitBand]>,
        tile_red_summary: Option<&[TileRedSummary]>,
        merge_froms_for_cohorts: impl Fn(usize) -> Option<FrameNumber>,
        rules: &mut [RuleState],
    ) {
        debug_assert_eq!(self.red_popcount.len() + 1, number as usize);
        if let Some(&prev_wf) = self.window_from.last()
            && window_from < prev_wf
        {
            self.window_from_monotonic = false;
        }
        self.red_popcount.push(red_popcount);
        let prev_cum = *self.cum_red.last().unwrap_or(&0);
        let cum_now = prev_cum + u64::from(red_popcount);
        self.cum_red.push(cum_now);
        self.window_from.push(window_from);
        self.timestamps.push(timestamp);

        for ar in &mut self.affected_rules {
            if let Some((failure, had_sync)) = rules[ar.rule_idx].kinds[1].last_red_failure.take() {
                ar.pass1_failures.push((number, failure, had_sync));
            }
        }

        let win_sum = cum_now - self.cum_red[(window_from - 1) as usize];
        let prev_zero_red = self.last_zero_red_frame;
        let is_collecting = matches!(self.phase, LazyPhase::Collecting);

        let (tight_ub, tight_ub_exact) = if is_collecting {
            // Evict expired frames `< window_from` first so recycled buffers can be reused
            // immediately by `number` with zero extra allocations in steady state.
            while self
                .front_masks
                .last()
                .is_some_and(|e| e.frame < window_from)
            {
                let old = self.front_masks.pop().expect("checked non-empty");
                self.evicted_up_to = self.evicted_up_to.max(old.frame);
                self.recycle_or_bits(old.or_bits);
                self.recycle_and_bits(old.and_bits);
            }
            let keep_evicted_from = if self.first_pending_candidate > 0 {
                if self.window_from_monotonic {
                    Some(self.window_from[(self.first_pending_candidate - 1) as usize])
                } else {
                    Some(1)
                }
            } else {
                None
            };
            let mut evicted_back = false;
            while self
                .window_frames
                .front()
                .is_some_and(|&(f, _)| f < window_from)
            {
                let (f, old) = self.window_frames.pop_front().expect("checked non-empty");
                self.evicted_up_to = self.evicted_up_to.max(f);
                if matches!(old, ExactRedBits::Mask { .. })
                    && keep_evicted_from.is_some_and(|min_f| f >= min_f)
                {
                    self.recent_evicted.push_back((f, old));
                    while self.recent_evicted.len() > RECENT_EVICTED_CAP {
                        let (_, dropped) =
                            self.recent_evicted.pop_front().expect("checked non-empty");
                        self.recycle_red_bits(dropped);
                    }
                } else {
                    self.recycle_red_bits(old);
                }
                if self.back_start_idx > 0 {
                    self.back_start_idx -= 1;
                } else {
                    evicted_back = true;
                }
            }
            debug_assert_eq!(self.front_masks.len(), self.back_start_idx);
            if evicted_back {
                self.clear_back_agg();
            }

            while self
                .tile_summaries
                .front()
                .is_some_and(|&(f, _)| f < window_from)
            {
                let (_, old) = self.tile_summaries.pop_front().expect("checked non-empty");
                if self.tile_summary_spares.len() < 64 {
                    self.tile_summary_spares.push(old);
                }
            }
            if self.supports_tile_summary
                && let Some(ts) = tile_red_summary
            {
                let expected_tiles = self.frame_size.width.div_ceil(COARSE_TILE)
                    * self.frame_size.height.div_ceil(COARSE_TILE);
                if ts.len() == expected_tiles {
                    let mut buf = self
                        .tile_summary_spares
                        .pop()
                        .unwrap_or_else(|| Vec::with_capacity(expected_tiles));
                    buf.clear();
                    buf.extend_from_slice(ts);
                    self.tile_summaries.push_back((number, buf));
                }
            }

            if red_popcount > 0 {
                let entry = self.build_exact_red_bits(exact_red_bands);
                self.window_frames.push_back((number, entry));
            } else {
                self.last_zero_red_frame = number;
            }

            let win_sum_exceeds_any = self.cohorts.iter().any(|c| c.exceeds_count(win_sum));
            if win_sum_exceeds_any {
                self.compute_exact_union_ub(window_from, win_sum)
            } else {
                (win_sum, false)
            }
        } else {
            (win_sum, false)
        };
        self.window_red_union_ub.push(tight_ub);
        self.window_red_union_exact.push(tight_ub_exact);

        let changing_coarse = if is_collecting
            && tight_ub_exact
            && self.has_windowed_cohort
            && self
                .cohorts
                .iter()
                .any(|c| c.is_windowed && c.exceeds_count(tight_ub))
        {
            self.compute_exact_changing_coarse_tiles(window_from, number)
        } else {
            None
        };

        let mut tile_counts = core::mem::take(&mut self.scratch_tile_counts);
        let mut d_tile_counts = core::mem::take(&mut self.scratch_d_tile_counts);
        let mut is_candidate = false;
        let num_cohorts = self.cohorts.len();
        for slot in 0..num_cohorts {
            let mut merge_possible = false;
            if self.cohorts[slot].settings.merge_interval.is_some() {
                let c_idx = self.cohorts[slot].cohort_idx;
                let mf = merge_froms_for_cohorts(c_idx).unwrap_or(number);
                self.cohorts[slot].merge_froms.push(mf);
                merge_possible = mf <= number.saturating_sub(2);
            }
            let is_windowed = self.cohorts[slot].is_windowed;
            let limit = self.cohorts[slot].settings.limit;
            let window = self.cohorts[slot].settings.window;
            let max_ok = self.cohorts[slot].max_ok;
            let pigeonhole_bound = self.cohorts[slot].pigeonhole_bound;
            let cohort_ub = if is_windowed {
                let ub = if let Some(coarse) = changing_coarse.as_ref() {
                    u64::from(coarse.max_window_upper_bound(window.width, window.height))
                        .min(tight_ub)
                } else {
                    tight_ub
                };
                self.cohorts[slot].window_union_ub.push(ub);
                ub
            } else {
                tight_ub
            };
            let cond_a = limit.is_exceeded(cohort_ub, window.field_pixels());
            let cond_b =
                merge_possible && win_sum > 0 && limit.is_exceeded(cum_now, window.field_pixels());
            if cond_a || cond_b {
                is_candidate = true;
            }
            let max_o = if !is_collecting {
                // Conservative fallback in case StreamingLevel2 later reverts to Collecting.
                number.saturating_sub(1)
            } else if !cond_a || number <= window_from {
                0
            } else if let Some(prev_slot) = (0..slot).find(|&ps| {
                self.cohorts[ps].settings.limit == limit
                    && self.cohorts[ps].settings.window == window
            }) {
                *self.cohorts[prev_slot]
                    .bit_max_qual_origin
                    .last()
                    .unwrap_or(&0)
            } else {
                self.find_max_bit_qual_origin(
                    number,
                    window_from,
                    red_popcount,
                    prev_zero_red,
                    is_windowed,
                    window,
                    max_ok,
                    pigeonhole_bound,
                    &mut tile_counts,
                    &mut d_tile_counts,
                )
            };
            self.cohorts[slot].bit_max_qual_origin.push(max_o);
        }
        self.scratch_tile_counts = tile_counts;
        self.scratch_d_tile_counts = d_tile_counts;

        if is_candidate {
            self.last_pending_candidate = number;
            if self.first_pending_candidate == 0 {
                self.first_pending_candidate = number;
            }
        }
    }

    /// Finds the largest origin frame `o in [window_from..number)` whose exact 1-bit pairwise XOR
    /// `red(number) ^ red(o)` can exceed the cohort's limit (whole-frame popcount for `WholeFrame`,
    /// or `CoarseTiles::max_window_upper_bound` for `Region::Window`), or `0` if none exists.
    ///
    /// Falls back conservatively to `o` whenever an active frame's bitmask was omitted or
    /// `window_from` moved backward past already-evicted frames.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "handles both WholeFrame and Windowed CoarseTiles 1-bit pairwise XOR origin search"
    )]
    fn find_max_bit_qual_origin(
        &self,
        number: FrameNumber,
        window_from: FrameNumber,
        red_popcount: u32,
        prev_zero_red: FrameNumber,
        is_windowed: bool,
        window: Window,
        max_ok: Option<u64>,
        pigeonhole_bound: u64,
        tile_counts: &mut Vec<u32>,
        d_tile_counts: &mut Vec<u32>,
    ) -> FrameNumber {
        if number <= window_from {
            return 0;
        }
        let Some(max_ok) = max_ok else {
            return number - 1;
        };
        if window_from <= self.evicted_up_to {
            return number - 1;
        }
        let sum_d = self
            .supports_tile_summary
            .then(|| self.tile_summary_at(number))
            .flatten();

        if red_popcount == 0 {
            for o in (window_from..number).rev() {
                let pop_o = u64::from(self.red_popcount[(o - 1) as usize]);
                if pop_o <= max_ok {
                    continue;
                }
                let sum_o = sum_d.and_then(|_| self.tile_summary_at(o));
                if sum_o.is_none() && (!is_windowed || pop_o > pigeonhole_bound) {
                    return o;
                }
                if let Ok(pos) = self.window_frames.binary_search_by_key(&o, |&(f, _)| f)
                    && let ExactRedBits::Mask {
                        min_w,
                        max_w,
                        words,
                    } = &self.window_frames[pos].1
                {
                    accumulate_tile_counts_from_word_fn(
                        self.frame_size,
                        *min_w,
                        *max_w,
                        |w| words[w],
                        tile_counts,
                    );
                    if let (Some(sd), Some(so)) = (sum_d, sum_o) {
                        let mut total = 0_u64;
                        for (t, c) in tile_counts.iter_mut().enumerate() {
                            if *c > 0 {
                                if tile_pair_can_transition(sd[t], so[t], &self.table_256) {
                                    total += u64::from(*c);
                                } else {
                                    *c = 0;
                                }
                            }
                        }
                        if total <= max_ok {
                            continue;
                        }
                        if !is_windowed || total > pigeonhole_bound {
                            return o;
                        }
                    }
                    let coarse = CoarseTiles::from_flat_counts(
                        self.frame_size.width,
                        self.frame_size.height,
                        tile_counts,
                    );
                    if u64::from(coarse.max_window_upper_bound(window.width, window.height))
                        > max_ok
                    {
                        return o;
                    }
                } else {
                    return o;
                }
            }
            return 0;
        }

        let pop_d = u64::from(red_popcount);
        let Some(&(d_num, ref d_entry)) = self.window_frames.back() else {
            return number - 1;
        };
        debug_assert_eq!(d_num, number);

        // When Pass-1 `TileRedSummary` is available for `d`, check frames `o in (window_from..number).rev()`
        // individually so zero-red frames with different colors (e.g., black vs white) are each
        // pruned soundly by their own `TileRedSummary` rather than collapsing into `prev_zero_red`.
        if let Some(sd) = sum_d {
            let mut d_tiles_built = false;
            for o in (window_from..number).rev() {
                let pop_o = u64::from(self.red_popcount[(o - 1) as usize]);
                if pop_o == 0 {
                    if pop_d <= max_ok {
                        continue;
                    }
                    let sum_o = self.tile_summary_at(o);
                    if sum_o.is_none() && (!is_windowed || pop_d > pigeonhole_bound) {
                        return o;
                    }
                    let ExactRedBits::Mask {
                        min_w,
                        max_w,
                        words,
                    } = d_entry
                    else {
                        return o;
                    };
                    if !d_tiles_built {
                        accumulate_tile_counts_from_word_fn(
                            self.frame_size,
                            *min_w,
                            *max_w,
                            |w| words[w],
                            d_tile_counts,
                        );
                        d_tiles_built = true;
                    }
                    if let Some(so) = sum_o {
                        tile_counts.clear();
                        tile_counts.resize(d_tile_counts.len(), 0);
                        let mut total = 0_u64;
                        for (t, &c) in d_tile_counts.iter().enumerate() {
                            if c > 0 && tile_pair_can_transition(sd[t], so[t], &self.table_256) {
                                tile_counts[t] = c;
                                total += u64::from(c);
                            }
                        }
                        if total <= max_ok {
                            continue;
                        }
                        if !is_windowed || total > pigeonhole_bound {
                            return o;
                        }
                        let coarse = CoarseTiles::from_flat_counts(
                            self.frame_size.width,
                            self.frame_size.height,
                            tile_counts,
                        );
                        if u64::from(coarse.max_window_upper_bound(window.width, window.height))
                            > max_ok
                        {
                            return o;
                        }
                    } else {
                        let coarse = CoarseTiles::from_flat_counts(
                            self.frame_size.width,
                            self.frame_size.height,
                            d_tile_counts,
                        );
                        if u64::from(coarse.max_window_upper_bound(window.width, window.height))
                            > max_ok
                        {
                            return o;
                        }
                    }
                    continue;
                }
                if pop_d.saturating_add(pop_o) <= max_ok {
                    continue;
                }
                let Ok(pos) = self.window_frames.binary_search_by_key(&o, |&(f, _)| f) else {
                    return o;
                };
                let o_entry = &self.window_frames[pos].1;
                let sum_o = self.tile_summary_at(o);
                if sum_o.is_none() {
                    if is_windowed && pop_d.abs_diff(pop_o) > pigeonhole_bound {
                        return o;
                    }
                    if !is_windowed && pop_d.abs_diff(pop_o) > max_ok {
                        return o;
                    }
                }
                match (d_entry, o_entry) {
                    (
                        ExactRedBits::Mask {
                            min_w: dm,
                            max_w: dx,
                            words: dw,
                        },
                        ExactRedBits::Mask {
                            min_w: om,
                            max_w: ox,
                            words: ow,
                        },
                    ) => {
                        let ov_lo = (*dm).max(*om);
                        let ov_hi = (*dx).min(*ox);
                        if pop_d.abs_diff(pop_o) <= max_ok
                            && ov_lo < ov_hi
                            && !xor_exceeds_max_ok(
                                pop_d,
                                pop_o,
                                &dw[ov_lo..ov_hi],
                                &ow[ov_lo..ov_hi],
                                max_ok,
                            )
                        {
                            continue;
                        }
                        if !is_windowed && sum_o.is_none() {
                            return o;
                        }
                        let lo = (*dm).min(*om);
                        let hi = (*dx).max(*ox);
                        accumulate_tile_counts_from_word_fn(
                            self.frame_size,
                            lo,
                            hi,
                            |w| {
                                let d_w = if w >= *dm && w < *dx { dw[w] } else { 0 };
                                let o_w = if w >= *om && w < *ox { ow[w] } else { 0 };
                                d_w ^ o_w
                            },
                            tile_counts,
                        );
                        if let Some(so) = sum_o {
                            let mut total = 0_u64;
                            for (t, c) in tile_counts.iter_mut().enumerate() {
                                if *c > 0 {
                                    if tile_pair_can_transition(sd[t], so[t], &self.table_256) {
                                        total += u64::from(*c);
                                    } else {
                                        *c = 0;
                                    }
                                }
                            }
                            if total <= max_ok {
                                continue;
                            }
                            if !is_windowed || total > pigeonhole_bound {
                                return o;
                            }
                        }
                        let coarse = CoarseTiles::from_flat_counts(
                            self.frame_size.width,
                            self.frame_size.height,
                            tile_counts,
                        );
                        if u64::from(coarse.max_window_upper_bound(window.width, window.height))
                            > max_ok
                        {
                            return o;
                        }
                    }
                    _ => return o,
                }
            }
            return 0;
        }

        let mut best_o: FrameNumber = 0;
        if prev_zero_red >= window_from && pop_d > max_ok {
            if !is_windowed || pop_d > pigeonhole_bound {
                best_o = prev_zero_red;
            } else if let ExactRedBits::Mask {
                min_w,
                max_w,
                words,
            } = d_entry
            {
                let coarse = coarse_tiles_from_word_fn(
                    self.frame_size,
                    *min_w,
                    *max_w,
                    |w| words[w],
                    tile_counts,
                );
                if u64::from(coarse.max_window_upper_bound(window.width, window.height)) > max_ok {
                    best_o = prev_zero_red;
                }
            } else {
                best_o = prev_zero_red;
            }
        }

        // Scan non-empty origins in `[max(window_from, best_o + 1)..number)` from newest to oldest.
        for &(o, ref o_entry) in self.window_frames.iter().rev().skip(1) {
            if o <= best_o || o < window_from {
                break;
            }
            let pop_o = u64::from(self.red_popcount[(o - 1) as usize]);
            if pop_d.saturating_add(pop_o) <= max_ok {
                continue;
            }
            if is_windowed {
                if pop_d.abs_diff(pop_o) > pigeonhole_bound {
                    return o;
                }
                match (d_entry, o_entry) {
                    (
                        ExactRedBits::Mask {
                            min_w: dm,
                            max_w: dx,
                            words: dw,
                        },
                        ExactRedBits::Mask {
                            min_w: om,
                            max_w: ox,
                            words: ow,
                        },
                    ) => {
                        let ov_lo = (*dm).max(*om);
                        let ov_hi = (*dx).min(*ox);
                        if pop_d.abs_diff(pop_o) <= max_ok
                            && ov_lo < ov_hi
                            && !xor_exceeds_max_ok(
                                pop_d,
                                pop_o,
                                &dw[ov_lo..ov_hi],
                                &ow[ov_lo..ov_hi],
                                max_ok,
                            )
                        {
                            continue;
                        }
                        let lo = (*dm).min(*om);
                        let hi = (*dx).max(*ox);
                        let coarse = coarse_tiles_from_word_fn(
                            self.frame_size,
                            lo,
                            hi,
                            |w| {
                                let d_w = if w >= *dm && w < *dx { dw[w] } else { 0 };
                                let o_w = if w >= *om && w < *ox { ow[w] } else { 0 };
                                d_w ^ o_w
                            },
                            tile_counts,
                        );
                        if u64::from(coarse.max_window_upper_bound(window.width, window.height))
                            > max_ok
                        {
                            return o;
                        }
                    }
                    _ => return o,
                }
            } else {
                if pop_d.abs_diff(pop_o) > max_ok {
                    return o;
                }
                match (d_entry, o_entry) {
                    (
                        ExactRedBits::Mask {
                            min_w: dm,
                            max_w: dx,
                            words: dw,
                        },
                        ExactRedBits::Mask {
                            min_w: om,
                            max_w: ox,
                            words: ow,
                        },
                    ) => {
                        let ov_lo = (*dm).max(*om);
                        let ov_hi = (*dx).min(*ox);
                        if ov_lo >= ov_hi {
                            // Disjoint masks => xor_pop == pop_d + pop_o, already checked > max_ok.
                            return o;
                        }
                        if xor_exceeds_max_ok(
                            pop_d,
                            pop_o,
                            &dw[ov_lo..ov_hi],
                            &ow[ov_lo..ov_hi],
                            max_ok,
                        ) {
                            return o;
                        }
                    }
                    _ => return o,
                }
            }
        }
        best_o
    }

    /// Level-0.5 exact 1-bit pairwise XOR DAG certifier: returns `true` iff every pixel has
    /// strictly fewer than `check.k_break` qualifying transitions inside `[w_from(T)..=T]`.
    fn is_certified_by_bit_dag(&self, check: CandidateCheck) -> bool {
        if check.k_break == 0 {
            return false;
        }
        let t = check.number;
        let t_idx = (t - 1) as usize;
        let w_from = self.window_from[t_idx];
        if t <= w_from {
            return true;
        }
        let span = (t - w_from) as usize + 1;
        let max_origins = &self.cohorts[check.cohort_slot].bit_max_qual_origin;
        if self.window_from_monotonic {
            let mut stack_dp = [0_usize; 256];
            let mut heap_dp;
            let dp: &mut [usize] = if span <= stack_dp.len() {
                &mut stack_dp[..span]
            } else {
                heap_dp = vec![0_usize; span];
                &mut heap_dp
            };
            dp[0] = 0;
            for k in 1..span {
                let d = w_from + u32::try_from(k).expect("k fits u32");
                let mut best = dp[k - 1];
                let max_o = max_origins[(d - 1) as usize];
                if max_o >= w_from {
                    let o_k = (max_o - w_from) as usize;
                    best = best.max(dp[o_k] + 1);
                }
                if best >= check.k_break {
                    return false;
                }
                dp[k] = best;
            }
            true
        } else {
            let mut dp = vec![0_usize; span];
            for k in 1..span {
                let d = w_from + u32::try_from(k).expect("k fits u32");
                let d_idx = (d - 1) as usize;
                let mut best = dp[k - 1];
                let eff_o = if self.window_from[d_idx] > w_from {
                    d - 1
                } else {
                    max_origins[d_idx]
                };
                if eff_o >= w_from {
                    let o_k = (eff_o - w_from) as usize;
                    best = best.max(dp[o_k] + 1);
                }
                if best >= check.k_break {
                    return false;
                }
                dp[k] = best;
            }
            true
        }
    }

    /// Flips `self.window_frames` into `self.front_masks` in reverse order, building pooled suffix
    /// ORs and suffix ANDs via `FrontAnd` (`SameAsOr` / pooled `Mask` / `Empty`) while preserving
    /// individual per-frame 1-bit masks in `self.window_frames` for Level-0.5 pairwise XOR checks.
    #[expect(
        clippy::too_many_lines,
        reason = "builds suffix-OR and suffix-AND front stack from preserved individual frame masks"
    )]
    fn flip_back_into_front(&mut self) {
        self.clear_back_agg();
        debug_assert!(self.front_masks.is_empty());
        debug_assert_eq!(self.back_start_idx, 0);
        for idx in (0..self.window_frames.len()).rev() {
            let f = self.window_frames[idx].0;
            let (next_or, next_and) = match &self.window_frames[idx].1 {
                ExactRedBits::Omitted => (ExactRedBits::Omitted, FrontAnd::Empty),
                ExactRedBits::Mask {
                    min_w: em,
                    max_w: ex,
                    words: ewords,
                } => {
                    let em = *em;
                    let ex = *ex;
                    match self.front_masks.last() {
                        None => {
                            let other = self
                                .ring_buffers_allocated
                                .saturating_add(self.and_buffers_allocated);
                            if let Some(mut buf) = alloc_pooled_buf(
                                &mut self.or_bits_spares,
                                &mut self.or_buffers_allocated,
                                other,
                                self.max_ring_buffers,
                                self.frame_red_words,
                            ) {
                                buf[em..ex].copy_from_slice(&ewords[em..ex]);
                                (
                                    ExactRedBits::Mask {
                                        min_w: em,
                                        max_w: ex,
                                        words: Arc::new(buf),
                                    },
                                    FrontAnd::SameAsOr,
                                )
                            } else {
                                (ExactRedBits::Omitted, FrontAnd::Empty)
                            }
                        }
                        Some(FrontEntry {
                            or_bits: ExactRedBits::Omitted,
                            ..
                        }) => (ExactRedBits::Omitted, FrontAnd::Empty),
                        Some(FrontEntry {
                            or_bits:
                                ExactRedBits::Mask {
                                    min_w: pm,
                                    max_w: px,
                                    words: pwords,
                                },
                            and_bits: prev_and,
                            ..
                        }) => {
                            let pm = *pm;
                            let px = *px;
                            let other_for_or = self
                                .ring_buffers_allocated
                                .saturating_add(self.and_buffers_allocated);
                            let Some(mut buf) = alloc_pooled_buf(
                                &mut self.or_bits_spares,
                                &mut self.or_buffers_allocated,
                                other_for_or,
                                self.max_ring_buffers,
                                self.frame_red_words,
                            ) else {
                                self.front_masks.push(FrontEntry {
                                    frame: f,
                                    or_bits: ExactRedBits::Omitted,
                                    and_bits: FrontAnd::Empty,
                                });
                                continue;
                            };
                            let mut skip_or = false;
                            let other_for_and = self
                                .ring_buffers_allocated
                                .saturating_add(self.or_buffers_allocated);
                            let next_and = match prev_and {
                                FrontAnd::Empty => FrontAnd::Empty,
                                FrontAnd::SameAsOr => {
                                    if em == pm && ex == px && ewords[em..ex] == pwords[pm..px] {
                                        skip_or = true;
                                        FrontAnd::SameAsOr
                                    } else {
                                        build_and_mask(
                                            ewords,
                                            pwords,
                                            em.max(pm),
                                            ex.min(px),
                                            &mut self.and_bits_spares,
                                            &mut self.and_buffers_allocated,
                                            other_for_and,
                                            self.max_ring_buffers,
                                            self.frame_red_words,
                                        )
                                    }
                                }
                                FrontAnd::Mask {
                                    min_w: am,
                                    max_w: ax,
                                    words: awords,
                                } => build_and_mask(
                                    ewords,
                                    awords,
                                    em.max(*am),
                                    ex.min(*ax),
                                    &mut self.and_bits_spares,
                                    &mut self.and_buffers_allocated,
                                    other_for_and,
                                    self.max_ring_buffers,
                                    self.frame_red_words,
                                ),
                            };
                            let (new_min, new_max) = if skip_or {
                                buf[em..ex].copy_from_slice(&ewords[em..ex]);
                                (em, ex)
                            } else {
                                let lo = em.min(pm);
                                let hi = ex.max(px);
                                buf[pm..px].copy_from_slice(&pwords[pm..px]);
                                for (d, &s) in buf[em..ex].iter_mut().zip(&ewords[em..ex]) {
                                    *d |= s;
                                }
                                (lo, hi)
                            };
                            (
                                ExactRedBits::Mask {
                                    min_w: new_min,
                                    max_w: new_max,
                                    words: Arc::new(buf),
                                },
                                next_and,
                            )
                        }
                    }
                }
            };
            self.front_masks.push(FrontEntry {
                frame: f,
                or_bits: next_or,
                and_bits: next_and,
            });
        }
        self.back_start_idx = self.window_frames.len();
    }

    /// Incrementally folds `self.window_frames[self.back_start_idx + self.back_synced..]` into
    /// `self.back_agg_words` (OR) and `self.back_and_words` (AND).
    #[expect(
        clippy::too_many_lines,
        reason = "incrementally folds both OR and AND aggregates across back queue states"
    )]
    fn sync_back_agg(&mut self) {
        while self.back_start_idx + self.back_synced < self.window_frames.len() {
            match &self.window_frames[self.back_start_idx + self.back_synced].1 {
                ExactRedBits::Omitted => {
                    if let BackAgg::Mask { min_w, max_w } = self.back_agg {
                        self.back_agg_words[min_w..max_w].fill(0);
                    }
                    self.back_agg = BackAgg::Omitted;
                    if let BackAnd::Mask { min_w, max_w } = self.back_and {
                        self.back_and_words[min_w..max_w].fill(0);
                    }
                    self.back_and = BackAnd::Empty;
                }
                ExactRedBits::Mask {
                    min_w: em,
                    max_w: ex,
                    words: ewords,
                } => {
                    let em = *em;
                    let ex = *ex;
                    match self.back_agg {
                        BackAgg::Omitted => {}
                        BackAgg::Empty => {
                            if self.back_agg_words.len() < self.frame_red_words {
                                self.back_agg_words.resize(self.frame_red_words, 0);
                            }
                            self.back_agg_words[em..ex].copy_from_slice(&ewords[em..ex]);
                            self.back_agg = BackAgg::Mask {
                                min_w: em,
                                max_w: ex,
                            };
                            self.back_and = BackAnd::SameAsOr;
                        }
                        BackAgg::Mask {
                            min_w: am,
                            max_w: ax,
                        } => {
                            let mut skip_or = false;
                            match self.back_and {
                                BackAnd::Uninit | BackAnd::Empty => {
                                    self.back_and = BackAnd::Empty;
                                }
                                BackAnd::SameAsOr => {
                                    let ov_lo = em.max(am);
                                    let ov_hi = ex.min(ax);
                                    if ov_lo >= ov_hi {
                                        self.back_and = BackAnd::Empty;
                                    } else if em == am
                                        && ex == ax
                                        && ewords[em..ex] == self.back_agg_words[am..ax]
                                    {
                                        skip_or = true;
                                    } else {
                                        if self.back_and_words.len() < self.frame_red_words {
                                            self.back_and_words.resize(self.frame_red_words, 0);
                                        }
                                        let mut new_min = usize::MAX;
                                        let mut new_max = 0_usize;
                                        for (off, (dst, (&x, &y))) in self.back_and_words
                                            [ov_lo..ov_hi]
                                            .iter_mut()
                                            .zip(
                                                self.back_agg_words[ov_lo..ov_hi]
                                                    .iter()
                                                    .zip(&ewords[ov_lo..ov_hi]),
                                            )
                                            .enumerate()
                                        {
                                            let v = x & y;
                                            *dst = v;
                                            if v != 0 {
                                                let w = ov_lo + off;
                                                if new_min == usize::MAX {
                                                    new_min = w;
                                                }
                                                new_max = w + 1;
                                            }
                                        }
                                        self.back_and = if new_min < new_max {
                                            BackAnd::Mask {
                                                min_w: new_min,
                                                max_w: new_max,
                                            }
                                        } else {
                                            BackAnd::Empty
                                        };
                                    }
                                }
                                BackAnd::Mask {
                                    min_w: nm,
                                    max_w: nx,
                                } => {
                                    let ov_lo = em.max(nm);
                                    let ov_hi = ex.min(nx);
                                    if ov_lo >= ov_hi {
                                        self.back_and_words[nm..nx].fill(0);
                                        self.back_and = BackAnd::Empty;
                                    } else {
                                        if nm < ov_lo {
                                            self.back_and_words[nm..ov_lo].fill(0);
                                        }
                                        if ov_hi < nx {
                                            self.back_and_words[ov_hi..nx].fill(0);
                                        }
                                        let mut new_min = usize::MAX;
                                        let mut new_max = 0_usize;
                                        for (off, (dst, &y)) in self.back_and_words[ov_lo..ov_hi]
                                            .iter_mut()
                                            .zip(&ewords[ov_lo..ov_hi])
                                            .enumerate()
                                        {
                                            let v = *dst & y;
                                            *dst = v;
                                            if v != 0 {
                                                let w = ov_lo + off;
                                                if new_min == usize::MAX {
                                                    new_min = w;
                                                }
                                                new_max = w + 1;
                                            }
                                        }
                                        self.back_and = if new_min < new_max {
                                            BackAnd::Mask {
                                                min_w: new_min,
                                                max_w: new_max,
                                            }
                                        } else {
                                            BackAnd::Empty
                                        };
                                    }
                                }
                            }
                            if !skip_or {
                                for (d, &s) in
                                    self.back_agg_words[em..ex].iter_mut().zip(&ewords[em..ex])
                                {
                                    *d |= s;
                                }
                                self.back_agg = BackAgg::Mask {
                                    min_w: am.min(em),
                                    max_w: ax.max(ex),
                                };
                            }
                        }
                    }
                }
            }
            self.back_synced += 1;
        }
    }

    /// Computes the exact 1-bit changing-red count `|(OR_{t in W_T} Red(t)) & !(AND_{t in W_T} Red(t))|`
    /// using the amortized two-stack sliding-window `(OR, AND)` (`front_masks` + `back_agg`/`back_and`).
    /// Since `AND ⊆ OR` bitwise, `|OR & !AND| == |OR| - |AND|`. Falls back conservatively to `win_sum`
    /// if any active frame's mask was omitted, or to `|OR|` if any frame in `W_T` had `red_popcount == 0`.
    #[expect(
        clippy::too_many_lines,
        reason = "evaluates exact OR and AND popcounts across front-only, back-only, and split windows"
    )]
    fn compute_exact_union_ub(&mut self, window_from: FrameNumber, win_sum: u64) -> (u64, bool) {
        if window_from <= self.evicted_up_to {
            return (win_sum, false);
        }
        if self.front_masks.is_empty() && !self.window_frames.is_empty() {
            self.flip_back_into_front();
        } else {
            self.sync_back_agg();
        }

        let front_top = self.front_masks.last();
        let any_zero_frame = self.last_zero_red_frame >= window_from;

        let (exact_or, exact_and) = match (front_top, self.back_agg) {
            (
                Some(FrontEntry {
                    or_bits: ExactRedBits::Omitted,
                    ..
                }),
                _,
            )
            | (_, BackAgg::Omitted) => return (win_sum, false),
            (None, BackAgg::Empty) => (0_u64, 0_u64),
            (
                Some(FrontEntry {
                    or_bits:
                        ExactRedBits::Mask {
                            min_w,
                            max_w,
                            words,
                        },
                    and_bits,
                    ..
                }),
                BackAgg::Empty,
            ) => {
                if !any_zero_frame && matches!(and_bits, FrontAnd::SameAsOr) {
                    return (0, true);
                }
                let or_pop = popcount_slice(&words[*min_w..*max_w]);
                let and_pop = if any_zero_frame {
                    0
                } else {
                    match and_bits {
                        FrontAnd::Empty => 0,
                        FrontAnd::SameAsOr => or_pop,
                        FrontAnd::Mask {
                            min_w: am,
                            max_w: ax,
                            words: aw,
                        } => popcount_slice(&aw[*am..*ax]),
                    }
                };
                (or_pop, and_pop)
            }
            (None, BackAgg::Mask { min_w, max_w }) => {
                if !any_zero_frame && self.back_and == BackAnd::SameAsOr {
                    return (0, true);
                }
                let or_pop = popcount_slice(&self.back_agg_words[min_w..max_w]);
                let and_pop = if any_zero_frame {
                    0
                } else {
                    match self.back_and {
                        BackAnd::Uninit | BackAnd::Empty => 0,
                        BackAnd::SameAsOr => or_pop,
                        BackAnd::Mask {
                            min_w: am,
                            max_w: ax,
                        } => popcount_slice(&self.back_and_words[am..ax]),
                    }
                };
                (or_pop, and_pop)
            }
            (
                Some(FrontEntry {
                    or_bits:
                        ExactRedBits::Mask {
                            min_w: fm,
                            max_w: fx,
                            words: fw,
                        },
                    and_bits,
                    ..
                }),
                BackAgg::Mask {
                    min_w: bm,
                    max_w: bx,
                },
            ) => {
                let fm = *fm;
                let fx = *fx;
                let ov_lo = fm.max(bm);
                let ov_hi = fx.min(bx);
                let or_pop = if ov_lo < ov_hi {
                    let mut sum = 0_u64;
                    if fm < ov_lo {
                        sum += popcount_slice(&fw[fm..ov_lo]);
                    } else if bm < ov_lo {
                        sum += popcount_slice(&self.back_agg_words[bm..ov_lo]);
                    }
                    for (&a, &b) in fw[ov_lo..ov_hi]
                        .iter()
                        .zip(&self.back_agg_words[ov_lo..ov_hi])
                    {
                        sum += u64::from((a | b).count_ones());
                    }
                    if ov_hi < fx {
                        sum += popcount_slice(&fw[ov_hi..fx]);
                    } else if ov_hi < bx {
                        sum += popcount_slice(&self.back_agg_words[ov_hi..bx]);
                    }
                    sum
                } else {
                    popcount_slice(&fw[fm..fx]) + popcount_slice(&self.back_agg_words[bm..bx])
                };
                let and_pop = if any_zero_frame {
                    0
                } else {
                    let fa = match and_bits {
                        FrontAnd::Empty => None,
                        FrontAnd::SameAsOr => Some((fm, fx, fw.as_slice())),
                        FrontAnd::Mask {
                            min_w: am,
                            max_w: ax,
                            words: aw,
                        } => Some((*am, *ax, aw.as_slice())),
                    };
                    let ba = match self.back_and {
                        BackAnd::Uninit | BackAnd::Empty => None,
                        BackAnd::SameAsOr => Some((bm, bx, self.back_agg_words.as_slice())),
                        BackAnd::Mask {
                            min_w: am,
                            max_w: ax,
                        } => Some((am, ax, self.back_and_words.as_slice())),
                    };
                    if let (Some((fam, fax, faw)), Some((bam, bax, baw))) = (fa, ba) {
                        let a_lo = fam.max(bam);
                        let a_hi = fax.min(bax);
                        if a_lo < a_hi {
                            popcount_and_slice(&faw[a_lo..a_hi], &baw[a_lo..a_hi])
                        } else {
                            0
                        }
                    } else {
                        0
                    }
                };
                (or_pop, and_pop)
            }
        };
        debug_assert!(exact_and <= exact_or);
        let exact_changing = exact_or.saturating_sub(exact_and);
        (win_sum.min(exact_changing), true)
    }

    /// Builds `16×16` [`CoarseTiles`] over the exact changing-red bitmask `(OR & !AND)` right
    /// after [`Self::compute_exact_union_ub`] returned `(_, true)`, pruning any tile whose
    /// temporal `TileRedSummary` union across `[window_from..=number]` proves no `RedShare`
    /// transition can occur inside that tile.
    #[expect(
        clippy::too_many_lines,
        reason = "combines front/back 1-bit red masks into 16x16 CoarseTiles with optional TileRedSummary UV pruning"
    )]
    fn compute_exact_changing_coarse_tiles(
        &mut self,
        window_from: FrameNumber,
        number: FrameNumber,
    ) -> Option<CoarseTiles> {
        type WordSpan<'a> = Option<(usize, usize, &'a [u64])>;
        let any_zero_frame = self.last_zero_red_frame >= window_from;
        let front_top = self.front_masks.last();
        let (f_or, f_and): (WordSpan<'_>, WordSpan<'_>) = match front_top {
            None => (None, None),
            Some(FrontEntry {
                or_bits: ExactRedBits::Omitted,
                ..
            }) => return None,
            Some(FrontEntry {
                or_bits:
                    ExactRedBits::Mask {
                        min_w,
                        max_w,
                        words,
                    },
                and_bits,
                ..
            }) => {
                let fa = if any_zero_frame {
                    None
                } else {
                    match and_bits {
                        FrontAnd::Empty => None,
                        FrontAnd::SameAsOr => Some((*min_w, *max_w, words.as_slice())),
                        FrontAnd::Mask {
                            min_w: am,
                            max_w: ax,
                            words: aw,
                        } => Some((*am, *ax, aw.as_slice())),
                    }
                };
                (Some((*min_w, *max_w, words.as_slice())), fa)
            }
        };
        let (b_or, b_and): (WordSpan<'_>, WordSpan<'_>) = match self.back_agg {
            BackAgg::Omitted => return None,
            BackAgg::Empty => (None, None),
            BackAgg::Mask { min_w, max_w } => {
                let ba = if any_zero_frame {
                    None
                } else {
                    match self.back_and {
                        BackAnd::Uninit | BackAnd::Empty => None,
                        BackAnd::SameAsOr => Some((min_w, max_w, self.back_agg_words.as_slice())),
                        BackAnd::Mask {
                            min_w: am,
                            max_w: ax,
                        } => Some((am, ax, self.back_and_words.as_slice())),
                    }
                };
                (Some((min_w, max_w, self.back_agg_words.as_slice())), ba)
            }
        };
        let (min_w, max_w) = match (f_or, b_or) {
            (None, None) => (0, 0),
            (Some((fm, fx, _)), None) => (fm, fx),
            (None, Some((bm, bx, _))) => (bm, bx),
            (Some((fm, fx, _)), Some((bm, bx, _))) => (fm.min(bm), fx.max(bx)),
        };
        let has_both = f_or.is_some() && b_or.is_some();
        let read_w = |s: Option<(usize, usize, &[u64])>, w: usize| -> u64 {
            match s {
                Some((lo, hi, slice)) if w >= lo && w < hi => slice[w],
                _ => 0,
            }
        };
        let mut tile_counts = core::mem::take(&mut self.scratch_tile_counts);
        accumulate_tile_counts_from_word_fn(
            self.frame_size,
            min_w,
            max_w,
            |w| {
                let or_w = read_w(f_or, w) | read_w(b_or, w);
                let and_w = if any_zero_frame {
                    0
                } else if has_both {
                    read_w(f_and, w) & read_w(b_and, w)
                } else if f_or.is_some() {
                    read_w(f_and, w)
                } else {
                    read_w(b_and, w)
                };
                or_w & !and_w
            },
            &mut tile_counts,
        );
        if let Some(ts_start) = self.complete_tile_summaries_start(window_from, number) {
            let table_256 = &self.table_256;
            for (t, c) in tile_counts.iter_mut().enumerate() {
                if *c == 0 {
                    continue;
                }
                let mut flags = 0_u8;
                let mut mn = [255_u8; 3];
                let mut mx = [0_u8; 3];
                for (_, summaries) in self.tile_summaries.iter().skip(ts_start) {
                    let s = summaries[t];
                    flags |= s.flags;
                    if (s.flags & TILE_FLAG_ACTIVE) != 0 {
                        mn[0] = mn[0].min(s.active_min[0]);
                        mn[1] = mn[1].min(s.active_min[1]);
                        mn[2] = mn[2].min(s.active_min[2]);
                        mx[0] = mx[0].max(s.active_max[0]);
                        mx[1] = mx[1].max(s.active_max[1]);
                        mx[2] = mx[2].max(s.active_max[2]);
                    }
                }
                if (flags & (TILE_FLAG_RED | TILE_FLAG_FNR)) != (TILE_FLAG_RED | TILE_FLAG_FNR) {
                    *c = 0;
                    continue;
                }
                let uv = bt709_uv_box_from_rgb8_bounds(mn, mx, table_256);
                if uv[0] > uv[1] {
                    *c = 0;
                    continue;
                }
                let du = u32::from(uv[1] - uv[0]);
                let dv = u32::from(uv[3] - uv[2]);
                if du * du + dv * dv < UV_BOX_FAR_SQ_THRESH {
                    *c = 0;
                }
            }
        }
        let coarse = CoarseTiles::from_flat_counts(
            self.frame_size.width,
            self.frame_size.height,
            &tile_counts,
        );
        self.scratch_tile_counts = tile_counts;
        Some(coarse)
    }

    /// Screens and certifies completed candidate frames online from the retained in-memory
    /// `pictures` window before older frames are evicted (zero disk I/O).
    #[expect(
        clippy::too_many_lines,
        reason = "handles Level-0.5 bit-DAG certification, persistent online Level 1 certification, and bounded in-memory Level 2 catch-up"
    )]
    pub(super) fn certify_online_from_window(
        &mut self,
        pictures: &VecDeque<Arc<Frame>>,
        total_frames: u64,
        rules: &[RuleState],
        gate: Gate,
        bands: &Bands,
    ) {
        self.drain_bg_results();
        if pictures.is_empty() {
            return;
        }
        let n = self.red_popcount.len();
        let newest_num = u32::try_from(total_frames)
            .unwrap_or(u32::MAX)
            .min(u32::try_from(n).unwrap_or(u32::MAX));
        let oldest_num = u32::try_from(total_frames.saturating_sub(pictures.len() as u64) + 1)
            .unwrap_or(u32::MAX);

        if !matches!(self.phase, LazyPhase::Collecting) {
            return;
        }
        if newest_num <= self.online_checked_up_to {
            return;
        }
        if self.last_pending_candidate <= self.online_checked_up_to {
            self.online_checked_up_to = newest_num;
            self.first_pending_candidate = 0;
            self.prune_recent_evicted();
            self.maybe_clear_idle_online_l1(newest_num);
            self.advance_in_memory_l2(pictures, oldest_num, newest_num, gate, bands);
            return;
        }
        // Once frame 1 has already been evicted, batch up to `ONLINE_L1_BATCH_CADENCE` frames into
        // one certification pass while `window.near_eviction()` is true, as long as the earliest
        // pending candidate's window start is not about to evict.
        if oldest_num > 1
            && newest_num.saturating_sub(self.online_checked_up_to) < ONLINE_L1_BATCH_CADENCE
        {
            let first_cand = self
                .first_pending_candidate
                .max(self.online_checked_up_to + 1)
                .min(newest_num);
            let first_w_from = self.window_from[(first_cand - 1) as usize];
            if first_w_from > oldest_num.saturating_add(2) {
                self.advance_in_memory_l2(pictures, oldest_num, newest_num, gate, bands);
                return;
            }
        }
        let fpx = frame_pixels(self.frame_size);
        let frame_rgb_bytes = fpx.saturating_mul(3);

        let start_num = self.online_checked_up_to + 1;
        let mut checks_by_frame: Vec<(FrameNumber, Vec<CandidateCheck>)> = Vec::new();
        let mut new_checked_up_to = newest_num;

        for num in start_num..=newest_num {
            let t_idx = (num - 1) as usize;
            let w_from = self.window_from[t_idx];
            let win_sum = self.cum_red[t_idx + 1] - self.cum_red[(w_from - 1) as usize];
            let tight_ub = self.window_red_union_ub[t_idx];
            let cum_now = self.cum_red[t_idx + 1];
            let pts = self.timestamps[t_idx].pts;

            #[cfg(test)]
            let mut frame_had_cond_a = false;
            #[cfg(test)]
            let mut frame_had_cond_b = false;
            #[cfg(test)]
            let mut frame_needs_l1 = false;
            let mut frame_checks: Vec<CandidateCheck> = Vec::new();

            for (slot, c) in self.cohorts.iter().enumerate() {
                let cohort_ub = c.tight_ub_at(t_idx, tight_ub);
                let cond_a = c.exceeds_count(cohort_ub);
                let merge_possible = c.settings.merge_interval.is_some()
                    && c.merge_froms[t_idx] <= num.saturating_sub(2);
                let cond_b = merge_possible && win_sum > 0 && c.exceeds_count(cum_now);
                if cond_b {
                    #[cfg(test)]
                    {
                        frame_had_cond_b = true;
                    }
                    self.online_max_uncertified = self.online_max_uncertified.max(num);
                } else if cond_a {
                    #[cfg(test)]
                    {
                        frame_had_cond_a = true;
                    }
                    let pass1_min = c
                        .affected_rules
                        .iter()
                        .map(|&r_idx| rules[r_idx].kinds[1].counts.count_at_pts(pts))
                        .min()
                        .unwrap_or(0) as usize;
                    if pass1_min >= c.settings.cap && self.all_rules_have_earlier_sync_at(slot, num)
                    {
                        continue;
                    }
                    let k_break = (pass1_min + 1).min(c.settings.cap);
                    let check = CandidateCheck {
                        number: num,
                        w_from,
                        cohort_slot: slot,
                        k_break,
                        tight_ub_exact: !c.is_windowed && self.window_red_union_exact[t_idx],
                    };
                    // Level-0.5: certify directly from exact 1-bit pairwise XOR DAG (zero RGB extraction).
                    if self.is_certified_by_bit_dag(check) {
                        continue;
                    }
                    if w_from < oldest_num {
                        // Required window prefix was already evicted; leave `num..=newest_num`
                        // for post-Pass-1 replay planning.
                        new_checked_up_to = num - 1;
                        break;
                    }
                    #[cfg(test)]
                    {
                        frame_needs_l1 = true;
                    }
                    frame_checks.push(check);
                }
            }
            if new_checked_up_to < num {
                break;
            }
            #[cfg(test)]
            if frame_had_cond_a {
                self.stats.cand_f += 1;
                if !frame_needs_l1 && !frame_had_cond_b {
                    self.stats.bit_cert_f += 1;
                }
            }
            if !frame_checks.is_empty() {
                checks_by_frame.push((num, frame_checks));
            }
        }

        checks_by_frame
            .retain(|&(num, _)| num <= new_checked_up_to && num > self.online_max_uncertified);
        if !checks_by_frame.is_empty() {
            let mut stretches: Vec<Level1Stretch> = Vec::new();
            for (num, list) in checks_by_frame {
                let f0 = self.window_from[(num - 1) as usize];
                if let Some(prev) = stretches.last_mut()
                    && f0 <= prev.last.saturating_add(LEVEL1_COALESCE_GAP)
                {
                    prev.last = num;
                    prev.checks.extend(list);
                } else {
                    stretches.push(Level1Stretch {
                        first: f0,
                        last: num,
                        checks: list,
                        done: false,
                    });
                }
            }
            let use_bg = bands.thread_count() >= 4 && oldest_num > 1 && self.in_memory_l2.is_none();
            if !use_bg && self.bg_worker.is_some() {
                self.join_bg_worker();
            }
            for st in stretches {
                if st.last <= self.online_max_uncertified {
                    continue;
                }
                let max_span = st
                    .checks
                    .iter()
                    .map(|c| {
                        let wf = self.window_from[(c.number - 1) as usize];
                        u64::from(c.number.saturating_sub(wf) + 1)
                    })
                    .max()
                    .unwrap_or(1);
                if max_span.saturating_mul(frame_rgb_bytes) > MAX_CERT_RING_BYTES {
                    self.online_max_uncertified = self.online_max_uncertified.max(st.last);
                    continue;
                }
                if use_bg {
                    if self.bg_worker.is_none() {
                        let worker_threads = (bands.thread_count() / 12).clamp(1, 2);
                        let cohort_meta: Vec<WorkerCohortMeta> = self
                            .cohorts
                            .iter()
                            .map(WorkerCohortMeta::from_deferred)
                            .collect();
                        let initial_cert = self.online_l1.take();
                        if let Ok(worker) = AsyncLazyRedWorker::spawn(
                            self.photometry,
                            initial_cert,
                            self.frame_size,
                            cohort_meta,
                            Arc::clone(&self.photometer),
                            &self.table_256,
                            self.distance,
                            worker_threads,
                        ) {
                            self.bg_worker = Some(worker);
                        }
                    }
                    if self.bg_worker.is_some() {
                        let win_len = (st.last - oldest_num) as usize + 1;
                        debug_assert!(st.first >= oldest_num && win_len <= pictures.len());
                        let window_pictures: Vec<Arc<Frame>> =
                            pictures.iter().take(win_len).map(Arc::clone).collect();
                        let meta_start = (oldest_num - 1) as usize;
                        let meta_end = st.last as usize;
                        let window_from_slice = self.window_from[meta_start..meta_end].to_vec();
                        let timestamps_slice = self.timestamps[meta_start..meta_end].to_vec();
                        let mut l1_meta = Vec::with_capacity((st.last - st.first) as usize + 1);
                        for num in st.first..=st.last {
                            l1_meta.push((
                                self.lookup_pass1_red_bits_owned(num),
                                self.max_bit_qual_origin_for(num),
                            ));
                        }
                        let st_last = st.last;
                        let job = BgL1Job {
                            st,
                            window_from_monotonic: self.window_from_monotonic,
                            oldest_num,
                            window_pictures,
                            window_from_slice,
                            timestamps_slice,
                            l1_meta,
                            gate,
                        };
                        let send_ok = self
                            .bg_worker
                            .as_ref()
                            .and_then(|w| w.tx.as_ref())
                            .is_some_and(|tx| tx.send(BgL1Cmd::Stretch(job)).is_ok());
                        if !send_ok {
                            self.join_bg_worker();
                            self.phase = LazyPhase::Failed;
                            return;
                        }
                        if let Some(worker) = self.bg_worker.as_mut() {
                            worker.last_stretch_end = st_last;
                            worker.idle_notified = false;
                        }
                        self.drain_bg_results();
                        continue;
                    }
                }
                #[cfg(test)]
                {
                    self.stats.l1_stretches += 1;
                }
                let mut cert = self.online_l1.take().unwrap_or_else(|| {
                    Level1Certifier::new(
                        st.first,
                        &st.checks,
                        self.frame_size,
                        &self.cohorts,
                        Arc::clone(&self.photometer),
                        &self.table_256,
                        self.distance,
                    )
                });
                let can_continue = self.window_from_monotonic
                    && cert.first <= st.first
                    && st.first <= cert.next_expected
                    && cert.next_expected <= st.last
                    && cert.ring.front().is_some_and(|e| e.number <= st.first)
                    && st.checks.iter().all(|chk| {
                        let bit = 1_u64 << chk.cohort_slot;
                        cert.ring.iter().all(|e| {
                            e.number <= chk.w_from
                                || e.number > chk.number
                                || (e.computed_cohort_mask & bit) != 0
                        })
                    });
                let push_start = if can_continue {
                    cert.set_checks(&st.checks);
                    cert.max_uncertified = 0;
                    cert.next_expected
                } else {
                    cert.reset_for_stretch(st.first, &st.checks);
                    st.first
                };
                #[cfg(test)]
                let (pushed_before, rgb_before, chrom_before) = (
                    cert.pushed_frames,
                    cert.rgb_extracted_frames,
                    cert.chrom_frames,
                );
                for num in push_start..=st.last {
                    let idx = (num - oldest_num) as usize;
                    let wf = self.window_from[(num - 1) as usize];
                    let max_bit_o = self.max_bit_qual_origin_for(num);
                    let pass1_red = self.lookup_pass1_red_bits_ref(num);
                    cert.push_frame(
                        num,
                        wf,
                        FrameInput::Arc(Arc::clone(&pictures[idx])),
                        pass1_red,
                        max_bit_o,
                        bands,
                    );
                    if !cert.failed_checks.is_empty() {
                        let failed = core::mem::take(&mut cert.failed_checks);
                        let allow_local_exact = oldest_num > 1 && self.in_memory_l2.is_none();
                        for chk in failed {
                            // Level 2 follows every pixel through each frame up to
                            // `online_max_uncertified` once. Following on to a frame whose window
                            // reaches that far costs less than walking back from it.
                            if chk.w_from <= self.online_max_uncertified {
                                self.online_max_uncertified =
                                    self.online_max_uncertified.max(chk.number);
                                continue;
                            }
                            let mut walk = self.walk;
                            let outcome = self.run_level15_check(
                                chk,
                                &cert,
                                pictures,
                                oldest_num,
                                allow_local_exact,
                                gate,
                                &mut walk,
                                bands,
                            );
                            self.walk = walk;
                            match outcome {
                                Level15Outcome::Certified => {}
                                Level15Outcome::LocalExact { count, area } => {
                                    if count > 0 || area.is_some() {
                                        self.record_local_exact(
                                            chk.cohort_slot,
                                            chk.number,
                                            count,
                                            area,
                                        );
                                    }
                                }
                                Level15Outcome::Uncertified => {
                                    self.online_max_uncertified =
                                        self.online_max_uncertified.max(chk.number);
                                }
                            }
                        }
                    }
                }
                #[cfg(test)]
                {
                    self.stats.l1_push_f += cert.pushed_frames - pushed_before;
                    self.stats.l1_rgb_f += cert.rgb_extracted_frames - rgb_before;
                    self.stats.l1_chrom_f += cert.chrom_frames - chrom_before;
                }
                self.online_l1 = Some(cert);
            }
        }
        self.online_checked_up_to = new_checked_up_to;
        if self.last_pending_candidate <= self.online_checked_up_to {
            self.first_pending_candidate = 0;
        } else if self.first_pending_candidate <= self.online_checked_up_to {
            self.first_pending_candidate = self.online_checked_up_to + 1;
        }
        self.prune_recent_evicted();
        self.maybe_clear_idle_online_l1(new_checked_up_to);
        self.advance_in_memory_l2(pictures, oldest_num, newest_num, gate, bands);
    }

    /// Advances the bounded in-memory Level-2 runner ONLY up to `online_max_uncertified` while
    /// required frames remain resident in `pictures`, avoiding both external disk replay and
    /// runaway full-movie Level-2 streaming after an early uncertified burst.
    fn advance_in_memory_l2(
        &mut self,
        pictures: &VecDeque<Arc<Frame>>,
        oldest_num: FrameNumber,
        newest_num: FrameNumber,
        gate: Gate,
        bands: &Bands,
    ) {
        if self.online_max_uncertified > 0 {
            let target = self.online_max_uncertified.min(newest_num);
            if self.in_memory_l2.is_none() && oldest_num == 1 {
                self.in_memory_l2 = Some(Box::new(Level2Runner::new(
                    target,
                    self.frame_size,
                    &self.cohorts,
                    Arc::clone(&self.photometer),
                    &self.table_256,
                    self.distance,
                )));
            }
            if let Some(runner) = self.in_memory_l2.as_mut()
                && runner.next_expected <= target
            {
                if runner.next_expected < oldest_num {
                    // Required prefix evicted before catch-up; fall back cleanly to Level 2.
                    self.in_memory_l2 = None;
                } else {
                    let start = runner.next_expected;
                    for num in start..=target {
                        let pic_idx = (num - oldest_num) as usize;
                        let t_idx = (num - 1) as usize;
                        let wf = self.window_from[t_idx];
                        let ts = self.timestamps[t_idx];
                        let at = FrameTime {
                            frame: gate.skipped + u64::from(num - 1),
                            timestamp: ts,
                        };
                        runner.push_frame(num, &pictures[pic_idx], at, wf, &self.cohorts, bands);
                        #[cfg(test)]
                        {
                            self.stats.sl2_f += 1;
                        }
                    }
                }
            }
        }
    }

    /// Evaluates Theorem 1 + Level-0.5 bit-DAG on the completed Pass-1 metadata and transitions
    /// from `Collecting` to `Settled`, `Level1`, or `Level2`. Idempotent once planned.
    #[expect(
        clippy::too_many_lines,
        reason = "evaluates Theorem 1 and Level-0.5 across all deferred cohorts, coalesces Level 1 stretches, and caps ring memory"
    )]
    pub(super) fn ensure_planned(
        &mut self,
        rules: &mut [RuleState],
        red_cohorts: &mut [Cohorts],
        gate: Gate,
    ) {
        self.join_bg_worker();
        if !matches!(self.phase, LazyPhase::Collecting) {
            if matches!(self.phase, LazyPhase::Settled) {
                self.apply_local_exact_results(rules, red_cohorts, gate);
            }
            return;
        }
        self.release_ring_buffers();
        let n = self.red_popcount.len();
        if n == 0 {
            self.apply_local_exact_results(rules, red_cohorts, gate);
            self.phase = LazyPhase::Settled;
            return;
        }
        let fpx = frame_pixels(self.frame_size);
        let mut max_uncertified: FrameNumber = self.online_max_uncertified;
        let mut checks_by_frame: Vec<(FrameNumber, Vec<CandidateCheck>)> = Vec::new();
        let start_idx = self.online_checked_up_to as usize;
        for t_idx in start_idx..n {
            let number = u32::try_from(t_idx + 1).expect("frame count fits u32");
            let w_from = self.window_from[t_idx];
            let win_sum = self.cum_red[t_idx + 1] - self.cum_red[(w_from - 1) as usize];
            let tight_ub = self.window_red_union_ub[t_idx];
            let cum_now = self.cum_red[t_idx + 1];
            let pts = self.timestamps[t_idx].pts;

            #[cfg(test)]
            let mut frame_had_cond_a = false;
            #[cfg(test)]
            let mut frame_had_cond_b = false;
            #[cfg(test)]
            let mut frame_needs_l1 = false;
            let mut frame_checks: Vec<CandidateCheck> = Vec::new();

            for (slot, c) in self.cohorts.iter().enumerate() {
                let cohort_ub = c.tight_ub_at(t_idx, tight_ub);
                let cond_a = c.exceeds_count(cohort_ub);
                let merge_possible = c.settings.merge_interval.is_some()
                    && c.merge_froms[t_idx] <= number.saturating_sub(2);
                let cond_b = merge_possible && win_sum > 0 && c.exceeds_count(cum_now);
                if cond_b {
                    #[cfg(test)]
                    {
                        frame_had_cond_b = true;
                    }
                    max_uncertified = max_uncertified.max(number);
                } else if cond_a {
                    #[cfg(test)]
                    {
                        frame_had_cond_a = true;
                    }
                    let pass1_min = c
                        .affected_rules
                        .iter()
                        .map(|&r_idx| rules[r_idx].kinds[1].counts.count_at_pts(pts))
                        .min()
                        .unwrap_or(0) as usize;
                    if pass1_min >= c.settings.cap
                        && self.all_rules_have_earlier_sync_at(slot, number)
                    {
                        continue;
                    }
                    let k_break = (pass1_min + 1).min(c.settings.cap);
                    let check = CandidateCheck {
                        number,
                        w_from,
                        cohort_slot: slot,
                        k_break,
                        tight_ub_exact: !c.is_windowed && self.window_red_union_exact[t_idx],
                    };
                    if self.is_certified_by_bit_dag(check) {
                        continue;
                    }
                    #[cfg(test)]
                    {
                        frame_needs_l1 = true;
                    }
                    frame_checks.push(check);
                }
            }
            #[cfg(test)]
            if frame_had_cond_a {
                self.stats.cand_f += 1;
                if !frame_needs_l1 && !frame_had_cond_b {
                    self.stats.bit_cert_f += 1;
                }
            }
            if !frame_checks.is_empty() {
                checks_by_frame.push((number, frame_checks));
            }
        }

        // Any candidate frame <= max_uncertified will already be evaluated exactly by Level 2.
        checks_by_frame.retain(|&(num, _)| num > max_uncertified);

        if checks_by_frame.is_empty() {
            if max_uncertified == 0 {
                self.apply_local_exact_results(rules, red_cohorts, gate);
                self.phase = LazyPhase::Settled;
            } else {
                self.phase = LazyPhase::Level2 {
                    max_frame: max_uncertified,
                    seq_runner: None,
                };
            }
            return;
        }

        // Coalesce candidate frames into Level 1 stretches `[window_from(S)..=E]`.
        let mut stretches: Vec<Level1Stretch> = Vec::new();
        for (num, list) in checks_by_frame {
            let f0 = self.window_from[(num - 1) as usize];
            if let Some(prev) = stretches.last_mut()
                && f0 <= prev.last.saturating_add(LEVEL1_COALESCE_GAP)
            {
                prev.last = num;
                prev.checks.extend(list);
            } else {
                stretches.push(Level1Stretch {
                    first: f0,
                    last: num,
                    checks: list,
                    done: false,
                });
            }
        }

        // Verify each Level 1 stretch's sliding window fits inside MAX_CERT_RING_BYTES.
        // Any stretch whose window exceeds the budget falls back directly to Level 2.
        let frame_rgb_bytes = fpx.saturating_mul(3);
        let mut kept_stretches: Vec<Level1Stretch> = Vec::with_capacity(stretches.len());
        for st in stretches {
            let max_span = st
                .checks
                .iter()
                .map(|c| {
                    let wf = self.window_from[(c.number - 1) as usize];
                    u64::from(c.number.saturating_sub(wf) + 1)
                })
                .max()
                .unwrap_or(1);
            if max_span.saturating_mul(frame_rgb_bytes) > MAX_CERT_RING_BYTES {
                max_uncertified = max_uncertified.max(st.last);
            } else {
                kept_stretches.push(st);
            }
        }
        kept_stretches.retain(|st| st.last > max_uncertified);
        for st in &mut kept_stretches {
            st.checks.retain(|c| c.number > max_uncertified);
        }
        kept_stretches.retain(|st| !st.checks.is_empty());

        if kept_stretches.is_empty() {
            if max_uncertified == 0 {
                self.apply_local_exact_results(rules, red_cohorts, gate);
                self.phase = LazyPhase::Settled;
            } else {
                self.phase = LazyPhase::Level2 {
                    max_frame: max_uncertified,
                    seq_runner: None,
                };
            }
            return;
        }

        self.phase = LazyPhase::Level1 {
            stretches: kept_stretches,
            max_uncertified,
            seq_active: None,
        };
    }

    /// Whether all deferred cohorts are settled (zero pending work).
    pub(super) fn is_settled(&self) -> bool {
        matches!(self.phase, LazyPhase::Settled)
    }

    /// Whether lazy resolution failed (missing/corrupted replay frame).
    pub(super) fn has_failed(&self) -> bool {
        matches!(self.phase, LazyPhase::Failed)
    }

    /// Marks lazy resolution failed so `settle_replay` returns `Ok(false)`.
    pub(super) fn mark_failed(&mut self) {
        self.join_bg_worker();
        self.online_l1 = None;
        self.in_memory_l2 = None;
        self.phase = LazyPhase::Failed;
    }

    /// Number of stretches currently pending replay (0 when settled).
    pub(super) fn pending_stretch_count(&self) -> usize {
        match &self.phase {
            LazyPhase::Collecting | LazyPhase::Settled | LazyPhase::Failed => 0,
            LazyPhase::Level1 { stretches, .. } => stretches.iter().filter(|s| !s.done).count(),
            LazyPhase::Level2 { .. } => 1,
        }
    }

    /// Attempts to resolve any pending Level 1 (or Level 2 starting at frame 1) stretches that
    /// lie completely inside the in-memory `pictures` window (zero disk I/O).
    #[expect(
        clippy::too_many_lines,
        reason = "handles bounded in-memory Level 2 settlement, in-memory Level 1 stretches, and in-memory Level 2 fallback"
    )]
    pub(super) fn try_resolve_from_window(
        &mut self,
        pictures: &VecDeque<Arc<Frame>>,
        total_frames: u64,
        rules: &mut [RuleState],
        red_cohorts: &mut [Cohorts],
        gate: Gate,
        bands: &Bands,
    ) {
        self.join_bg_worker();
        self.ensure_planned(rules, red_cohorts, gate);
        if matches!(self.phase, LazyPhase::Settled | LazyPhase::Failed) {
            self.in_memory_l2 = None;
            return;
        }
        if let LazyPhase::Level2 { max_frame, .. } = &self.phase
            && let Some(runner) = self.in_memory_l2.as_ref()
            && runner.next_expected == *max_frame + 1
        {
            let runner = self.in_memory_l2.take().expect("checked Some");
            self.apply_level2_results(&runner, rules, red_cohorts, gate);
            self.phase = LazyPhase::Settled;
            return;
        }
        if pictures.is_empty() {
            return;
        }
        let oldest_num = u32::try_from(total_frames.saturating_sub(pictures.len() as u64) + 1)
            .unwrap_or(u32::MAX);
        let newest_num = u32::try_from(total_frames).unwrap_or(u32::MAX);

        let mut new_local_exacts: Vec<(usize, FrameNumber, u32, Option<OverTheLimit>)> = Vec::new();
        let allow_local_exact = oldest_num > 1 && self.in_memory_l2.is_none();
        if let LazyPhase::Level1 {
            stretches,
            max_uncertified,
            ..
        } = &mut self.phase
        {
            for st in stretches.iter_mut() {
                if st.done || st.first < oldest_num || st.last > newest_num {
                    continue;
                }
                let mut cert = Level1Certifier::new(
                    st.first,
                    &st.checks,
                    self.frame_size,
                    &self.cohorts,
                    Arc::clone(&self.photometer),
                    &self.table_256,
                    self.distance,
                );
                for num in st.first..=st.last {
                    let idx = (num - oldest_num) as usize;
                    let wf = self.window_from[(num - 1) as usize];
                    let max_bit_o = max_bit_qual_origin_in(&self.cohorts, num);
                    let pass1_red = pass1_red_after_release(&self.red_popcount, num);
                    cert.push_frame(
                        num,
                        wf,
                        FrameInput::Arc(Arc::clone(&pictures[idx])),
                        pass1_red,
                        max_bit_o,
                        bands,
                    );
                    if !cert.failed_checks.is_empty() {
                        let failed = core::mem::take(&mut cert.failed_checks);
                        for chk in failed {
                            if chk.w_from <= *max_uncertified {
                                *max_uncertified = (*max_uncertified).max(chk.number);
                                continue;
                            }
                            let outcome = run_level15_check_with(
                                chk,
                                &cert,
                                pictures.as_slices(),
                                oldest_num,
                                allow_local_exact,
                                self.window_from_monotonic,
                                1,
                                &self.window_from,
                                &self.timestamps,
                                self.frame_size,
                                WorkerCohortMeta::from_deferred(&self.cohorts[chk.cohort_slot]),
                                &self.photometer,
                                &self.table_256,
                                self.distance,
                                gate,
                                &mut self.walk,
                                bands,
                            );
                            match outcome {
                                Level15Outcome::Certified => {}
                                Level15Outcome::LocalExact { count, area } => {
                                    if count > 0 || area.is_some() {
                                        new_local_exacts.push((
                                            chk.cohort_slot,
                                            chk.number,
                                            count,
                                            area,
                                        ));
                                    }
                                }
                                Level15Outcome::Uncertified => {
                                    *max_uncertified = (*max_uncertified).max(chk.number);
                                }
                            }
                        }
                    }
                }
                #[cfg(test)]
                {
                    self.stats.l1_stretches += 1;
                    self.stats.l1_push_f += cert.pushed_frames;
                    self.stats.l1_rgb_f += cert.rgb_extracted_frames;
                    self.stats.l1_chrom_f += cert.chrom_frames;
                }
                st.done = true;
            }
            let all_done = stretches.iter().all(|s| s.done);
            let max_u = *max_uncertified;
            if all_done {
                if max_u == 0 {
                    self.phase = LazyPhase::Settled;
                } else {
                    self.phase = LazyPhase::Level2 {
                        max_frame: max_u,
                        seq_runner: None,
                    };
                }
            }
        }
        for (slot, num, cnt, area) in new_local_exacts {
            self.record_local_exact(slot, num, cnt, area);
        }
        if matches!(self.phase, LazyPhase::Settled) {
            self.apply_local_exact_results(rules, red_cohorts, gate);
        }

        if let LazyPhase::Level2 { max_frame, .. } = &self.phase {
            let max_f = *max_frame;
            if let Some(mut runner) = self.in_memory_l2.take() {
                if runner.next_expected == max_f + 1 {
                    self.apply_level2_results(&runner, rules, red_cohorts, gate);
                    self.phase = LazyPhase::Settled;
                    return;
                }
                if runner.next_expected <= max_f
                    && runner.next_expected >= oldest_num
                    && max_f <= newest_num
                {
                    let start = runner.next_expected;
                    for num in start..=max_f {
                        let idx = (num - oldest_num) as usize;
                        let t_idx = (num - 1) as usize;
                        let wf = self.window_from[t_idx];
                        let ts = self.timestamps[t_idx];
                        let at = FrameTime {
                            frame: gate.skipped + u64::from(num - 1),
                            timestamp: ts,
                        };
                        runner.push_frame(num, &pictures[idx], at, wf, &self.cohorts, bands);
                        #[cfg(test)]
                        {
                            self.stats.sl2_f += 1;
                        }
                    }
                    self.apply_level2_results(&runner, rules, red_cohorts, gate);
                    self.phase = LazyPhase::Settled;
                    return;
                }
            }
            if oldest_num == 1 && max_f <= newest_num {
                let mut runner = Level2Runner::new(
                    max_f,
                    self.frame_size,
                    &self.cohorts,
                    Arc::clone(&self.photometer),
                    &self.table_256,
                    self.distance,
                );
                for num in 1..=max_f {
                    let idx = (num - 1) as usize;
                    let wf = self.window_from[idx];
                    let ts = self.timestamps[idx];
                    let at = FrameTime {
                        frame: gate.skipped + u64::from(num - 1),
                        timestamp: ts,
                    };
                    runner.push_frame(num, &pictures[idx], at, wf, &self.cohorts, bands);
                    #[cfg(test)]
                    {
                        self.stats.sl2_f += 1;
                    }
                }
                self.apply_level2_results(&runner, rules, red_cohorts, gate);
                self.phase = LazyPhase::Settled;
            }
        }
    }

    /// Resolves all remaining pending Level 1 (and, if needed, Level 2) work via the parallel
    /// replay reader callback. Returns `true` if settled cleanly, `false` if verification failed
    /// or frames were missing.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "parallel reader callbacks, verification hook, and Level 1 -> Level 2 transition"
    )]
    pub(super) fn resolve_with_reader<R, MakeReader, ReadStretch, Verify>(
        &mut self,
        make_reader: &MakeReader,
        read_stretch: &ReadStretch,
        verify: &Verify,
        rules: &mut [RuleState],
        red_cohorts: &mut [Cohorts],
        gate: Gate,
        bands: &Bands,
    ) -> bool
    where
        MakeReader: Fn() -> R + Sync,
        ReadStretch: Fn(
                &mut R,
                u64,
                u64,
                Option<Timestamp>,
                &dyn Fn(u64) -> bool,
                &mut dyn FnMut(u64, Option<Frame>) -> bool,
            ) + Sync,
        Verify: Fn(u64, &Frame) -> bool + Sync,
    {
        self.join_bg_worker();
        self.ensure_planned(rules, red_cohorts, gate);
        self.in_memory_l2 = None;
        if matches!(self.phase, LazyPhase::Settled) {
            return true;
        }
        if matches!(self.phase, LazyPhase::Failed) {
            return false;
        }
        let mut reader = make_reader();

        if let LazyPhase::Level1 {
            stretches,
            max_uncertified,
            ..
        } = &mut self.phase
        {
            for st in stretches.iter_mut() {
                if st.done {
                    continue;
                }
                let mut cert = Level1Certifier::new(
                    st.first,
                    &st.checks,
                    self.frame_size,
                    &self.cohorts,
                    Arc::clone(&self.photometer),
                    &self.table_256,
                    self.distance,
                );
                let first_pos = u64::from(st.first - 1);
                let last_pos = u64::from(st.last - 1);
                let first_ts = self.timestamps.get((st.first - 1) as usize).copied();
                let mut expected = st.first;
                let mut failed = false;
                let need_all = |_pos: u64| true;
                read_stretch(
                    &mut reader,
                    first_pos,
                    last_pos,
                    first_ts,
                    &need_all,
                    &mut |pos, frame_opt| {
                        let Some(frame) = frame_opt else {
                            failed = true;
                            return false;
                        };
                        let num = u32::try_from(pos + 1).unwrap_or(0);
                        if num != expected || !verify(pos, &frame) {
                            failed = true;
                            return false;
                        }
                        let wf = self.window_from[(num - 1) as usize];
                        let max_bit_o = max_bit_qual_origin_in(&self.cohorts, num);
                        let pass1_red = pass1_red_after_release(&self.red_popcount, num);
                        cert.push_frame(
                            num,
                            wf,
                            FrameInput::Arc(Arc::new(frame)),
                            pass1_red,
                            max_bit_o,
                            bands,
                        );
                        expected += 1;
                        true
                    },
                );
                if failed || expected != st.last + 1 {
                    self.phase = LazyPhase::Failed;
                    return false;
                }
                if cert.max_uncertified > *max_uncertified {
                    *max_uncertified = cert.max_uncertified;
                }
                st.done = true;
            }
            let max_u = *max_uncertified;
            if max_u == 0 {
                self.apply_local_exact_results(rules, red_cohorts, gate);
                self.phase = LazyPhase::Settled;
                return true;
            }
            self.phase = LazyPhase::Level2 {
                max_frame: max_u,
                seq_runner: None,
            };
        }

        if let LazyPhase::Level2 { max_frame, .. } = &self.phase {
            let max_f = *max_frame;
            let mut runner = Level2Runner::new(
                max_f,
                self.frame_size,
                &self.cohorts,
                Arc::clone(&self.photometer),
                &self.table_256,
                self.distance,
            );
            let first_ts = self.timestamps.first().copied();
            let mut expected = 1_u32;
            let mut failed = false;
            let need_all = |_pos: u64| true;
            read_stretch(
                &mut reader,
                0,
                u64::from(max_f - 1),
                first_ts,
                &need_all,
                &mut |pos, frame_opt| {
                    let Some(frame) = frame_opt else {
                        failed = true;
                        return false;
                    };
                    let num = u32::try_from(pos + 1).unwrap_or(0);
                    if num != expected || !verify(pos, &frame) {
                        failed = true;
                        return false;
                    }
                    let idx = (num - 1) as usize;
                    let wf = self.window_from[idx];
                    let ts = self.timestamps[idx];
                    let at = FrameTime {
                        frame: gate.skipped + pos,
                        timestamp: ts,
                    };
                    runner.push_frame(num, &frame, at, wf, &self.cohorts, bands);
                    expected += 1;
                    true
                },
            );
            if failed || expected != max_f + 1 {
                self.phase = LazyPhase::Failed;
                return false;
            }
            self.apply_level2_results(&runner, rules, red_cohorts, gate);
            self.phase = LazyPhase::Settled;
            return true;
        }
        matches!(self.phase, LazyPhase::Settled)
    }

    /// Returns 1-based inclusive stretches needed for the current sequential replay round.
    pub(super) fn current_stretches(&self) -> Vec<(u32, u32)> {
        match &self.phase {
            LazyPhase::Collecting | LazyPhase::Settled | LazyPhase::Failed => Vec::new(),
            LazyPhase::Level1 { stretches, .. } => stretches
                .iter()
                .filter(|s| !s.done)
                .map(|s| (s.first, s.last))
                .collect(),
            LazyPhase::Level2 { max_frame, .. } => vec![(1, *max_frame)],
        }
    }

    /// Promotes any pending Level 1 stretches directly to a single-pass Level 2 exact scan
    /// when the caller did not opt into `allow_retry()` / `retry_stretches()`.
    pub(super) fn promote_to_exact_pass(&mut self) {
        if let LazyPhase::Level1 {
            stretches,
            max_uncertified,
            ..
        } = &self.phase
        {
            let mut max_frame = *max_uncertified;
            for st in stretches {
                if !st.done {
                    max_frame = max_frame.max(st.last);
                }
            }
            if max_frame == 0 {
                self.phase = LazyPhase::Settled;
            } else {
                self.phase = LazyPhase::Level2 {
                    max_frame,
                    seq_runner: None,
                };
            }
        }
    }

    /// Resets any partially-fed sequential certifier/runner before a retry round re-reads
    /// pending stretches from their start.
    pub(super) fn reset_incomplete_sequential(&mut self) {
        match &mut self.phase {
            LazyPhase::Level1 { seq_active, .. } => {
                *seq_active = None;
            }
            LazyPhase::Level2 { seq_runner, .. } => {
                *seq_runner = None;
            }
            LazyPhase::Collecting | LazyPhase::Settled | LazyPhase::Failed => {}
        }
    }

    /// Consumes a sequential replay frame `number` (1-based) if it falls inside an active
    /// Level 1 or Level 2 stretch.
    #[expect(
        clippy::too_many_lines,
        reason = "dispatches sequential replay frames across Level 1 certification and Level 2 fallback"
    )]
    pub(super) fn feed_sequential_frame(
        &mut self,
        number: FrameNumber,
        frame: &Frame,
        rules: &mut [RuleState],
        red_cohorts: &mut [Cohorts],
        gate: Gate,
        bands: &Bands,
    ) {
        match &mut self.phase {
            LazyPhase::Level1 {
                stretches,
                max_uncertified,
                seq_active,
            } => {
                // Find the pending stretch containing `number`.
                let active_idx = if let Some((idx, _)) = seq_active.as_ref() {
                    let st = &stretches[*idx];
                    if number >= st.first && number <= st.last {
                        Some(*idx)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let idx = if let Some(i) = active_idx {
                    i
                } else if let Some(i) = stretches.iter().position(|s| !s.done && number == s.first)
                {
                    let st = &stretches[i];
                    let cert = Level1Certifier::new(
                        st.first,
                        &st.checks,
                        self.frame_size,
                        &self.cohorts,
                        Arc::clone(&self.photometer),
                        &self.table_256,
                        self.distance,
                    );
                    *seq_active = Some((i, Box::new(cert)));
                    i
                } else {
                    return;
                };
                if let Some((_, cert)) = seq_active.as_mut() {
                    if number != cert.next_expected {
                        self.phase = LazyPhase::Failed;
                        return;
                    }
                    let wf = self.window_from[(number - 1) as usize];
                    let max_bit_o = max_bit_qual_origin_in(&self.cohorts, number);
                    let pass1_red = pass1_red_after_release(&self.red_popcount, number);
                    cert.push_frame(
                        number,
                        wf,
                        FrameInput::Borrowed(frame),
                        pass1_red,
                        max_bit_o,
                        bands,
                    );
                    if number == stretches[idx].last {
                        if cert.max_uncertified > *max_uncertified {
                            *max_uncertified = cert.max_uncertified;
                        }
                        stretches[idx].done = true;
                        *seq_active = None;
                    }
                }
                if stretches.iter().all(|s| s.done) {
                    let max_u = *max_uncertified;
                    if max_u == 0 {
                        self.phase = LazyPhase::Settled;
                    } else {
                        self.phase = LazyPhase::Level2 {
                            max_frame: max_u,
                            seq_runner: None,
                        };
                    }
                }
                if matches!(self.phase, LazyPhase::Settled) {
                    self.apply_local_exact_results(rules, red_cohorts, gate);
                }
            }
            LazyPhase::Level2 {
                max_frame,
                seq_runner,
            } => {
                let max_f = *max_frame;
                if number < 1 || number > max_f {
                    return;
                }
                if number == 1 && seq_runner.is_none() {
                    *seq_runner = Some(Box::new(Level2Runner::new(
                        max_f,
                        self.frame_size,
                        &self.cohorts,
                        Arc::clone(&self.photometer),
                        &self.table_256,
                        self.distance,
                    )));
                }
                let Some(runner) = seq_runner.as_mut() else {
                    return;
                };
                if number != runner.next_expected {
                    self.phase = LazyPhase::Failed;
                    return;
                }
                let idx = (number - 1) as usize;
                let wf = self.window_from[idx];
                let ts = self.timestamps[idx];
                let at = FrameTime {
                    frame: gate.skipped + u64::from(number - 1),
                    timestamp: ts,
                };
                runner.push_frame(number, frame, at, wf, &self.cohorts, bands);
                if number == max_f {
                    let finished = seq_runner.take().expect("just advanced");
                    self.apply_level2_results(&finished, rules, red_cohorts, gate);
                    self.phase = LazyPhase::Settled;
                }
            }
            LazyPhase::Collecting | LazyPhase::Settled | LazyPhase::Failed => {}
        }
    }

    /// Runs local in-window Level-1.5 exact `ShareExtrema` + sound monotone-stack certification
    /// (Stage 1.5A) and, when eligible, exact local `Cohorts` settlement (Stage 1.5B) on a single
    /// check `check` that failed Level 1, using only in-RAM `pictures` (`[oldest_num..=T]`).
    #[expect(
        clippy::too_many_arguments,
        reason = "borrows immutable LazyRedShare metadata and active Level1Certifier ring"
    )]
    fn run_level15_check(
        &self,
        check: CandidateCheck,
        cert: &Level1Certifier,
        pictures: &VecDeque<Arc<Frame>>,
        oldest_num: FrameNumber,
        allow_local_exact: bool,
        gate: Gate,
        walk: &mut WalkBudget,
        bands: &Bands,
    ) -> Level15Outcome {
        run_level15_check_with(
            check,
            cert,
            pictures.as_slices(),
            oldest_num,
            allow_local_exact,
            self.window_from_monotonic,
            1,
            &self.window_from,
            &self.timestamps,
            self.frame_size,
            WorkerCohortMeta::from_deferred(&self.cohorts[check.cohort_slot]),
            &self.photometer,
            &self.table_256,
            self.distance,
            gate,
            walk,
            bands,
        )
    }

    /// Merges exact Pass-2 `Cohorts` results (`merged`, `count`, `area`) into `rules` and
    /// `red_cohorts`, combining any later Stage-1.5B local exact records beyond `runner.next_expected`.
    fn apply_level2_results(
        &mut self,
        runner: &Level2Runner,
        rules: &mut [RuleState],
        red_cohorts: &mut [Cohorts],
        gate: Gate,
    ) {
        let l2_covered = runner.next_expected.saturating_sub(1);
        let merged_flags: Vec<bool> = runner.cohorts.iter().map(|c| c.merged).collect();
        if self.local_exact_results.iter().all(Vec::is_empty) {
            self.apply_exact_results(&runner.results, &merged_flags, rules, red_cohorts, gate);
        } else {
            let mut combined: Vec<Vec<(FrameNumber, u32, Option<OverTheLimit>)>> =
                Vec::with_capacity(self.cohorts.len());
            for (slot, r_entries) in runner.results.iter().enumerate() {
                let mut merged_entries = r_entries.clone();
                for &(f, cnt, area) in &self.local_exact_results[slot] {
                    if f > l2_covered {
                        merged_entries.push((f, cnt, area));
                    }
                }
                combined.push(merged_entries);
            }
            self.apply_exact_results(&combined, &merged_flags, rules, red_cohorts, gate);
            for v in &mut self.local_exact_results {
                v.clear();
            }
        }
    }

    /// Merges exact `Cohorts` results (`merged_flags`, `results`) into `rules` and `red_cohorts`,
    /// producing bit-exact `Counts`, `Spans`, and `Seen::merged`.
    fn apply_exact_results(
        &self,
        results: &[Vec<(FrameNumber, u32, Option<OverTheLimit>)>],
        merged_flags: &[bool],
        rules: &mut [RuleState],
        red_cohorts: &mut [Cohorts],
        gate: Gate,
    ) {
        for (slot, def_c) in self.cohorts.iter().enumerate() {
            red_cohorts[def_c.cohort_idx].merged |= merged_flags[slot];
            // Also update the last-frame count/area on `red_cohorts` for completeness.
            if let Some(&(last_num, cnt, area)) = results[slot].last()
                && usize::try_from(last_num) == Ok(self.timestamps.len())
            {
                red_cohorts[def_c.cohort_idx].count = cnt;
                red_cohorts[def_c.cohort_idx].area = area;
            }
        }

        for ar in &self.affected_rules {
            let p2_entries = &results[ar.deferred_slot];
            let any_count = p2_entries.iter().any(|&(_, c, _)| c > 0);
            let any_area = p2_entries.iter().any(|&(_, _, a)| a.is_some());
            if !any_count && !any_area {
                continue;
            }
            let field = Window::field_pixels(self.cohorts[ar.deferred_slot].settings.window);
            let rule = &mut rules[ar.rule_idx];
            let cap = rule.rule_set.luminance_flash.transition_limit() + 1;

            if any_count {
                let old_counts = core::mem::take(&mut rule.kinds[1].counts);
                let mut new_counts = Counts::default();
                let mut p2_cur = 0_usize;
                for (t_idx, &ts) in self.timestamps.iter().enumerate() {
                    let num = u32::try_from(t_idx + 1).expect("frame fits u32");
                    let at = FrameTime {
                        frame: gate.skipped + t_idx as u64,
                        timestamp: ts,
                    };
                    while p2_cur < p2_entries.len() && p2_entries[p2_cur].0 < num {
                        p2_cur += 1;
                    }
                    let c_p2 = if p2_cur < p2_entries.len() && p2_entries[p2_cur].0 == num {
                        p2_entries[p2_cur].1
                    } else {
                        0
                    };
                    let found = if gate.reports(at) {
                        old_counts.found_at_pts(ts.pts).or_reading(c_p2, cap)
                    } else {
                        CountFound::default()
                    };
                    new_counts.take(CountKind::Red, ts, found);
                }
                rule.kinds[1].counts = new_counts;
            }

            if any_area {
                let mut new_spans = Spans::default();
                let found = Found {
                    kind: FlashKind::Red,
                    clause: rule.kinds[1].clause,
                    limit: Limit::Flashes,
                    transitions: cap,
                };
                let lenient_sync = LenientOutcome::of_frame(&rule.evaluated, |readings| {
                    rule.reads_red_under(readings)
                });
                let mut p1_cur = 0_usize;
                let mut p2_cur = 0_usize;
                for (t_idx, &ts) in self.timestamps.iter().enumerate() {
                    let num = u32::try_from(t_idx + 1).expect("frame fits u32");
                    let at = FrameTime {
                        frame: gate.skipped + t_idx as u64,
                        timestamp: ts,
                    };
                    while p1_cur < ar.pass1_failures.len() && ar.pass1_failures[p1_cur].0 < num {
                        p1_cur += 1;
                    }
                    let p1_opt =
                        if p1_cur < ar.pass1_failures.len() && ar.pass1_failures[p1_cur].0 == num {
                            Some((ar.pass1_failures[p1_cur].1, ar.pass1_failures[p1_cur].2))
                        } else {
                            None
                        };
                    while p2_cur < p2_entries.len() && p2_entries[p2_cur].0 < num {
                        p2_cur += 1;
                    }
                    let p2_area = if p2_cur < p2_entries.len() && p2_entries[p2_cur].0 == num {
                        p2_entries[p2_cur].2
                    } else {
                        None
                    };
                    let combined = match (p1_opt, p2_area) {
                        (Some((p1_fail, true)), _) | (Some((p1_fail, false)), None) => {
                            Some(p1_fail)
                        }
                        (p1_none_or_sampled, Some(rs_area)) => {
                            let simultaneous =
                                found.failure(at, rs_area, field, None, lenient_sync);
                            let sampled = p1_none_or_sampled.map(|(f, _)| f);
                            gate.pass(Some(simultaneous.with_synchronized_area(sampled)))
                        }
                        (None, None) => None,
                    };
                    new_spans.track(combined);
                }
                rule.kinds[1].spans = new_spans;
            }
        }
    }
}

impl Drop for LazyRedShare {
    fn drop(&mut self) {
        self.join_bg_worker();
    }
}

#[derive(Clone, Copy, Debug)]
enum Level15Outcome {
    /// Stage 1.5A proved `count_ub(T) < check.k_break`.
    Certified,
    /// Stage 1.5B computed exact local `(count, area)` at frame `T`.
    LocalExact {
        count: u32,
        area: Option<OverTheLimit>,
    },
    /// Uncertified and cannot settle locally; fall back cleanly to Level 2.
    Uncertified,
}

#[derive(Clone, Copy)]
enum L15FrameSource<'a> {
    YCbCr8(YCbCr8View<'a>),
    YCbCr16(YCbCr16View<'a>),
    PackedRgb8(&'a [u16]),
}

impl<'a> L15FrameSource<'a> {
    fn from_frame(frame: &'a Frame) -> Option<Self> {
        let format = frame.format();
        if format.bit_depth.bits() != 8 {
            return None;
        }
        let width = frame.width();
        let height = frame.height();
        match frame.pixels() {
            Pixels::PackedRgb(samples) => Some(Self::PackedRgb8(samples.as_slice())),
            Pixels::PlanarYCbCr8 {
                subsampling,
                y,
                cb,
                cr,
            } => {
                let table =
                    SparseTable8::for_matrix_range(format.colour.matrix, format.colour.range)?;
                let (chroma_width, _) = subsampling.chroma_size(width, height);
                Some(Self::YCbCr8(YCbCr8View {
                    width,
                    chroma_width,
                    h_shift: subsampling.horizontal_shift(),
                    v_shift: subsampling.vertical_shift(),
                    table,
                    y,
                    cb,
                    cr,
                }))
            }
            Pixels::PlanarYCbCr {
                subsampling,
                y,
                cb,
                cr,
            } => {
                let table =
                    SparseTable8::for_matrix_range(format.colour.matrix, format.colour.range)?;
                let (chroma_width, _) = subsampling.chroma_size(width, height);
                Some(Self::YCbCr16(YCbCr16View {
                    chroma_width,
                    h_shift: subsampling.horizontal_shift(),
                    v_shift: subsampling.vertical_shift(),
                    table,
                    y,
                    cb,
                    cr,
                }))
            }
        }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "hot raw pixel equality check skipping YCbCr->RGB8 on unchanged pixels in Level-1.5"
    )]
    fn raw_eq(self, other: Self, i: usize, row: usize, col: usize) -> bool {
        match (self, other) {
            (Self::YCbCr8(a), Self::YCbCr8(b))
                if a.width == b.width
                    && a.chroma_width == b.chroma_width
                    && a.h_shift == b.h_shift
                    && a.v_shift == b.v_shift
                    && core::ptr::eq(a.table, b.table) =>
            {
                if a.y[i] != b.y[i] {
                    return false;
                }
                let ci = (row >> a.v_shift) * a.chroma_width + (col >> a.h_shift);
                a.cb[ci] == b.cb[ci] && a.cr[ci] == b.cr[ci]
            }
            (Self::PackedRgb8(a), Self::PackedRgb8(b)) => {
                let base = i * 3;
                a[base] == b[base] && a[base + 1] == b[base + 1] && a[base + 2] == b[base + 2]
            }
            _ => false,
        }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::cast_possible_truncation,
        reason = "hot per-pixel 8-bit RGB lookup inside Level-1.5"
    )]
    fn rgb8(self, i: usize, row: usize, col: usize) -> [u8; 3] {
        match self {
            Self::YCbCr8(v) => v.rgb8_at(i, row, col),
            Self::YCbCr16(v) => v.rgb8_at(i, row, col),
            Self::PackedRgb8(samples) => {
                let base = i * 3;
                [
                    samples[base] as u8,
                    samples[base + 1] as u8,
                    samples[base + 2] as u8,
                ]
            }
        }
    }
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot per-pixel saturated-red check in Level-1.5"
)]
fn is_sat_red_rgb8(rgb: [u8; 3], table_256: &[u32; 256]) -> bool {
    let rl = u64::from(table_256[usize::from(rgb[0])]);
    if rl == 0 {
        return false;
    }
    let gb = u64::from(table_256[usize::from(rgb[1])]) + u64::from(table_256[usize::from(rgb[2])]);
    rl >= (gb << 2)
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot per-pixel red-share comparison in Level-1.5"
)]
fn compare_rgb8_shares(a: [u8; 3], b: [u8; 3], table_256: &[u32; 256]) -> core::cmp::Ordering {
    let ra = u128::from(table_256[usize::from(a[0])]);
    let ga_ba = u128::from(table_256[usize::from(a[1])]) + u128::from(table_256[usize::from(a[2])]);
    let rb = u128::from(table_256[usize::from(b[0])]);
    let gb_bb = u128::from(table_256[usize::from(b[1])]) + u128::from(table_256[usize::from(b[2])]);
    (ra * gb_bb).cmp(&(rb * ga_ba))
}

/// Dilates a 1-bit full-frame pixel mask by `radius` pixels in both X and Y (`L_infinity` ball)
/// so `CoarseBlocks(block = radius + 1)` admission sees every neighbor pixel that can help form a
/// solid `block × block` cover with any pixel in `src`.
fn dilate_bitmask(src: &[u64], width: usize, height: usize, radius: usize) -> Vec<u64> {
    let words = src.len();
    if radius == 0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    if width.is_multiple_of(64) && radius < 64 {
        let wpr = width / 64;
        let mut horiz = vec![0_u64; words];
        for row in 0..height {
            let base = row * wpr;
            for cw in 0..wpr {
                let w = src[base + cw];
                if w == 0 {
                    continue;
                }
                let mut h = w;
                for s in 1..=radius {
                    h |= (w << s) | (w >> s);
                }
                horiz[base + cw] |= h;
                if cw > 0 {
                    let mut lo_spill = 0_u64;
                    for s in 1..=radius {
                        lo_spill |= w << (64 - s);
                    }
                    horiz[base + cw - 1] |= lo_spill;
                }
                if cw + 1 < wpr {
                    let mut hi_spill = 0_u64;
                    for s in 1..=radius {
                        hi_spill |= w >> (64 - s);
                    }
                    horiz[base + cw + 1] |= hi_spill;
                }
            }
        }
        let mut dst = vec![0_u64; words];
        for row in 0..height {
            let r0 = row.saturating_sub(radius);
            let r1 = (row + radius + 1).min(height);
            let dst_row = &mut dst[row * wpr..(row + 1) * wpr];
            for rr in r0..r1 {
                let src_row = &horiz[rr * wpr..(rr + 1) * wpr];
                for (d, &s) in dst_row.iter_mut().zip(src_row) {
                    *d |= s;
                }
            }
        }
        return dst;
    }

    let mut dst = vec![0_u64; words];
    let pixels = width * height;
    for (w_idx, &word) in src.iter().enumerate() {
        let mut w = word;
        while w != 0 {
            let bit = w.trailing_zeros() as usize;
            w &= w - 1;
            let px = w_idx * 64 + bit;
            if px >= pixels {
                break;
            }
            let r = px / width;
            let c = px - r * width;
            let r0 = r.saturating_sub(radius);
            let r1 = (r + radius + 1).min(height);
            let c0 = c.saturating_sub(radius);
            let c1 = (c + radius + 1).min(width);
            for rr in r0..r1 {
                let row_base = rr * width;
                for cc in c0..c1 {
                    let p = row_base + cc;
                    dst[p >> 6] |= 1_u64 << (p & 63);
                }
            }
        }
    }
    dst
}

/// Checks whether a set of pixel indices `px_list` exceeds `spec.limit` (whole-frame or exact
/// `CoarseTiles` + `Integral` for `Region::Window`).
fn check_pixels_exceed_spec(
    px_list: &[u32],
    frame_size: FrameSize,
    spec: CertCohortSpec,
    bands: &Bands,
) -> bool {
    let cnt = px_list.len() as u64;
    if !spec.exceeds_count(cnt) {
        return false;
    }
    if !spec.is_windowed || cnt > spec.pigeonhole_bound {
        return true;
    }
    let width = frame_size.width;
    let height = frame_size.height;
    let tw = width.div_ceil(COARSE_TILE);
    let th = height.div_ceil(COARSE_TILE);
    let mut tile_counts = vec![0_u32; tw * th];
    for &px_u32 in px_list {
        let px = px_u32 as usize;
        let row = px / width;
        let col = px - row * width;
        tile_counts[(row >> 4) * tw + (col >> 4)] += 1;
    }
    let coarse = CoarseTiles::from_flat_counts(width, height, &tile_counts);
    let exceeds_u32 = |c: u32| spec.exceeds_count(u64::from(c));
    if let Some(res) = coarse.any_window_exceeds(spec.window.width, spec.window.height, exceeds_u32)
    {
        res
    } else {
        let Some(crop) =
            coarse.candidate_pixels_any_exceeds(spec.window.width, spec.window.height, exceeds_u32)
        else {
            return false;
        };
        let c_left = crop.left as usize;
        let c_right = crop.right as usize;
        let c_top = crop.top as usize;
        let c_bottom = crop.bottom as usize;
        let crop_w = c_right - c_left;
        let crop_h = c_bottom - c_top;
        let mut selected = vec![false; crop_w * crop_h];
        for &px_u32 in px_list {
            let px = px_u32 as usize;
            let row = px / width;
            if row < c_top || row >= c_bottom {
                continue;
            }
            let col = px - row * width;
            if col >= c_left && col < c_right {
                selected[(row - c_top) * crop_w + (col - c_left)] = true;
            }
        }
        let serial_int = Bands::new(width);
        let int_bands = if crop_w.saturating_mul(crop_h) <= 500_000 {
            &serial_int
        } else {
            bands
        };
        let mut integral = Integral::default();
        integral.fill(crop_w, crop_h, int_bands, |i| selected[i]);
        integral.any_window_exceeds(
            spec.window.width,
            spec.window.height,
            None,
            int_bands,
            exceeds_u32,
        )
    }
}

/// How much Level 1.5 has walked back further than one counting window before the window it checks.
///
/// Level 1.5 walks each pixel back through the kept frames to one from which its state is certain.
/// Nothing is kept for the next check, so without a limit the work of each check grows with the
/// number of kept frames, and more memory makes the analysis slower. A deep walk can spare the
/// exact Level 2 run over all frames so far, so such walks may go on until they have read as many
/// pixels as those frames have. The way forward again can read them a second time. Each thread
/// counts its own walks, and only a new check looks at the count. After that Level 1.5 sees one
/// counting window before the window it checks, and what it can't settle goes to Level 2. See
/// `docs/adr/0650-the-red-check-looks-back-a-limited-way.md`.
#[derive(Clone, Copy, Debug, Default)]
struct WalkBudget {
    /// Pixels read on the way back, in frames more than one counting window before the checked
    /// window.
    deep_reads: u64,
    /// Every pixel Level 1.5 read in a frame.
    #[cfg(test)]
    reads: u64,
}

impl WalkBudget {
    /// The first frame Level 1.5 may read for `check`.
    fn first_frame(
        self,
        check: CandidateCheck,
        oldest_num: FrameNumber,
        pixels: usize,
    ) -> FrameNumber {
        if self.deep_reads < pixels as u64 * u64::from(check.number) {
            return oldest_num;
        }
        let span = check.number.saturating_sub(check.w_from);
        check.w_from.saturating_sub(span).max(oldest_num)
    }
}

/// Per-band parallel output of Level-1.5 pixel simulation.
struct L15ChunkOut {
    /// Per `d_off in 1..=span`: pixels that may emit a Rising (0) or Falling (1) transition on
    /// `w_from + d_off` (exact when `state_known`, sound superset when `!state_known`), for
    /// `CoarseBlocks` admission.
    adm_px: [Vec<Vec<u32>>; 2],
    /// Candidate `(pixel, d_off, o_off, is_fall)` events with `o >= w_from` (for pixels in
    /// `changing_red(W_T)`), grouped in ascending `pixel` order.
    cand_events: Vec<(u32, u8, u8, u8)>,
    /// Exact `SparseRedEvent`s per `d_off in 1..=span` (populated when `any_uncertain == false`),
    /// sorted by ascending `pixel`.
    exact_events: Vec<Vec<SparseRedEvent>>,
    /// `true` iff any simulated pixel had an uncertain (`state_known == false`) transition/event
    /// on `(w_from..=T]`, disqualifying Stage 1.5B exact local settlement.
    any_uncertain: bool,
    /// Pixels read in frames more than one counting window before the checked window.
    deep_reads: u64,
    /// Every pixel read in a frame.
    #[cfg(test)]
    reads: u64,
}

/// Core Level-1.5 engine implementing Theorem 2 (zero-light reset + universal non-black coupling),
/// Theorem 1 (sound monotone-stack superset), Stage 1.5A (`CoarseBlocks` + per-`(d, o)` exact
/// window certification + chain DP), and Stage 1.5B (exact local `Cohorts::advance_sparse`
/// settlement).
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "end-to-end in-RAM Level-1.5 certifier and local exact cohort settler"
)]
fn run_level15_check_with(
    check: CandidateCheck,
    cert: &Level1Certifier,
    pictures_slices: (&[Arc<Frame>], &[Arc<Frame>]),
    oldest_num: FrameNumber,
    allow_local_exact: bool,
    window_from_monotonic: bool,
    meta_base: FrameNumber,
    window_from_slice: &[FrameNumber],
    timestamps: &[Timestamp],
    frame_size: FrameSize,
    cohort: WorkerCohortMeta,
    photometer: &Photometer,
    table_256: &[u32; 256],
    distance: ChromaticityDistance,
    gate: Gate,
    walk: &mut WalkBudget,
    bands: &Bands,
) -> Level15Outcome {
    let t_num = check.number;
    let w_from = check.w_from;
    let first_num = walk.first_frame(check, oldest_num, frame_size.width * frame_size.height);
    let unread = (first_num - oldest_num) as usize;
    let oldest_num = first_num;
    if !window_from_monotonic || w_from < oldest_num || t_num <= w_from {
        return Level15Outcome::Uncertified;
    }
    let span = (t_num - w_from) as usize;
    if span == 0 || span > 255 {
        return Level15Outcome::Uncertified;
    }
    let t_off = (t_num - oldest_num) as usize;
    let total_pics = pictures_slices.0.len() + pictures_slices.1.len();
    if unread + t_off >= total_pics {
        return Level15Outcome::Uncertified;
    }
    let w_off = (w_from - oldest_num) as usize;

    let mut sources: Vec<L15FrameSource<'_>> = Vec::with_capacity(t_off + 1);
    for pic in pictures_slices
        .0
        .iter()
        .chain(pictures_slices.1.iter())
        .skip(unread)
        .take(t_off + 1)
    {
        let Some(src) = L15FrameSource::from_frame(pic) else {
            return Level15Outcome::Uncertified;
        };
        sources.push(src);
    }

    let width = frame_size.width;
    let height = frame_size.height;
    let pixels = width * height;
    let words = pixels.div_ceil(64);
    if u32::try_from(pixels).is_err() {
        return Level15Outcome::Uncertified;
    }

    // Build exact `changing_red(W_T) = (OR_{f in W_T} red(f)) & !(AND_{f in W_T} red(f))`,
    // `l1_chg_bits` = union of Level-1 surviving `chg_opp_bits`, compact `pair_id_table` for ONLY
    // `(d, o)` pairs surviving Level-1 `qual_origins`, and per-frame `red_bits`/`far_non_red_bits`
    // slices for 1-cycle checks inside `run_sim_chunk`.
    let mut or_bits = vec![0_u64; words];
    let mut and_bits = vec![u64::MAX; words];
    let mut l1_chg_bits = vec![0_u64; words];
    let mut l1_chg_complete = true;
    let mut any_zero_frame = false;
    let mut ring_count = 0_usize;
    let stride = span + 1;
    let mut ring_win_red: Vec<Option<&[u64]>> = vec![None; stride];
    let mut ring_win_fnr: Vec<Option<&[u64]>> = vec![None; stride];
    let mut pair_id_table = vec![u16::MAX; stride * stride];
    let mut d_has_qual = vec![false; stride];
    let mut num_allowed_pairs = 0_usize;
    for e in &cert.ring {
        if e.number < w_from || e.number > t_num {
            continue;
        }
        ring_count += 1;
        let d_off = (e.number - w_from) as usize;
        if e.has_far_non_red {
            ring_win_fnr[d_off] = Some(e.far_non_red_bits.as_slice());
        }
        if e.any_red {
            ring_win_red[d_off] = Some(e.red_bits.as_slice());
            for (dst, &src) in or_bits[e.red_min_w..e.red_max_w]
                .iter_mut()
                .zip(&e.red_bits[e.red_min_w..e.red_max_w])
            {
                *dst |= src;
            }
            if !any_zero_frame {
                and_bits[..e.red_min_w].fill(0);
                for (dst, &src) in and_bits[e.red_min_w..e.red_max_w]
                    .iter_mut()
                    .zip(&e.red_bits[e.red_min_w..e.red_max_w])
                {
                    *dst &= src;
                }
                and_bits[e.red_max_w..].fill(0);
            }
        } else {
            any_zero_frame = true;
        }
        if d_off > 0 {
            let mut any_o = false;
            for &o in &e.qual_origins[check.cohort_slot] {
                if o >= w_from && o < e.number {
                    any_o = true;
                    let o_off = (o - w_from) as usize;
                    let idx = d_off * stride + o_off;
                    if pair_id_table[idx] == u16::MAX {
                        pair_id_table[idx] = num_allowed_pairs as u16;
                        num_allowed_pairs += 1;
                    }
                }
            }
            if any_o {
                d_has_qual[d_off] = true;
                if e.has_chg_opp {
                    for (dst, &src) in l1_chg_bits[e.chg_min_w..e.chg_max_w]
                        .iter_mut()
                        .zip(&e.chg_opp_bits[e.chg_min_w..e.chg_max_w])
                    {
                        *dst |= src;
                    }
                } else {
                    l1_chg_complete = false;
                }
            }
        }
    }
    if ring_count != span + 1 {
        return Level15Outcome::Uncertified;
    }
    if num_allowed_pairs == 0 {
        return Level15Outcome::Certified;
    }
    let changing_red_bits: Vec<u64> = if any_zero_frame {
        or_bits
    } else {
        or_bits
            .into_iter()
            .zip(and_bits)
            .map(|(o, a)| o & !a)
            .collect()
    };
    let ring_win_red_ref = ring_win_red.as_slice();
    let ring_win_fnr_ref = ring_win_fnr.as_slice();
    let pair_id_ref = pair_id_table.as_slice();
    let d_has_qual_ref = d_has_qual.as_slice();

    let spec = cohort.to_cert_spec();
    let coarse_block = match cohort.settings.admission {
        red_cohorts::CohortAdmission::EveryPixel => 1_usize,
        red_cohorts::CohortAdmission::CoarseBlocks(filter) => filter.block as usize,
    };

    // Build hot-tile-masked `hot_chg_bits` for Stage 1.5A (Phase 1 & Phase 2A):
    // any pixel belonging to a qualifying cohort `(d, o)` with `o >= w_from` MUST lie in
    // `l1_chg_bits` (a 100% sound subset of `changing_red_bits` already filtered by `cur != prev`,
    // `far_non_red`, and Level-1 `eval_range`), and when windowed only pixels in hot windows of
    // `l1_chg_bits` can push any window over `max_ok`.
    let stage15a_base: &[u64] = if l1_chg_complete {
        &l1_chg_bits
    } else {
        &changing_red_bits
    };
    let hot_chg_bits: Vec<u64> = if spec.is_windowed && width.is_multiple_of(64) {
        let mut tc = Vec::new();
        accumulate_tile_counts_from_word_fn(frame_size, 0, words, |w| stage15a_base[w], &mut tc);
        let Some(masks) = candidate_tile_word_masks(frame_size, &tc, core::slice::from_ref(&spec))
        else {
            return Level15Outcome::Certified;
        };
        let words_per_row = width / 64;
        let mut masked = vec![0_u64; words];
        for (w, &v) in stage15a_base.iter().enumerate() {
            if v != 0 {
                let row = w / words_per_row;
                let col_w = w - row * words_per_row;
                masked[w] = v & masks[(row >> 4) * words_per_row + col_w];
            }
        }
        masked
    } else {
        stage15a_base.to_vec()
    };

    let use_bt709_fifth = photometer.primaries() == crate::colour::Primaries::Bt709
        && distance.numerator == 1
        && distance.denominator == 5;
    let use_bt709_fifth_fast = use_bt709_fifth && table_256[255] < (1_u32 << 24);
    let uvd_lut = cert.uvd_lut.as_deref();
    let can_collect_exact =
        allow_local_exact && cohort.settings.merge_interval.is_none() && span <= 64;
    let sources_ref = sources.as_slice();

    // Helper closure executing one Level-1.5 pass (Phase 1A = fast Theorem-1-only without
    // `CoarseBlocks` dilation/admission; Phase 1B = Theorem-1 with `CoarseBlocks`; Phase 2A =
    // Theorem 2 backward reset/coupling + exact ShareExtrema on hot tiles; Phase 2B = full
    // `changing_red_bits` + Stage 1.5B exact local settlement).
    let mut run_pass = |use_theorem2: bool,
                        use_coarse_adm: bool,
                        chg_mask: &[u64],
                        collect_exact_flag: bool|
     -> Level15Outcome {
        let do_adm = use_coarse_adm && coarse_block > 1;
        let sim_bits = if do_adm {
            dilate_bitmask(chg_mask, width, height, coarse_block - 1)
        } else {
            chg_mask.to_vec()
        };
        let mut sim_lo = words;
        let mut sim_hi = 0_usize;
        for (w, &v) in sim_bits.iter().enumerate() {
            if v != 0 {
                if sim_lo == words {
                    sim_lo = w;
                }
                sim_hi = w + 1;
            }
        }
        if sim_lo >= sim_hi {
            return Level15Outcome::Certified;
        }
        let sim_ref = sim_bits.as_slice();
        let collect_exact = use_theorem2 && collect_exact_flag && can_collect_exact;

        let run_sim_chunk = |w0: usize, w1: usize| -> L15ChunkOut {
            let mut adm_px: [Vec<Vec<u32>>; 2] = if do_adm {
                [vec![Vec::new(); span + 1], vec![Vec::new(); span + 1]]
            } else {
                [Vec::new(), Vec::new()]
            };
            let mut cand_events: Vec<(u32, u8, u8, u8)> = Vec::new();
            let mut exact_events: Vec<Vec<SparseRedEvent>> = if collect_exact {
                vec![Vec::new(); span + 1]
            } else {
                Vec::new()
            };
            let mut any_uncertain = false;
            let mut deep_reads = 0_u64;
            #[cfg(test)]
            let mut reads = 0_u64;
            let mut cache = BeyondCache::new();
            let mut peak_stack: Vec<(FrameNumber, [u8; 3])> = Vec::with_capacity(16);
            let mut valley_stack: Vec<(FrameNumber, [u8; 3])> = Vec::with_capacity(16);

            let is_far_fn = |a: [u8; 3], b: [u8; 3], cache: &mut BeyondCache| -> bool {
                if let Some(lut) = uvd_lut {
                    let uvd_a = lut.uvd32(a);
                    let uvd_b = lut.uvd32(b);
                    match bt709_fifth_fast_pair_uvd(uvd_a, uvd_b) {
                        Some(sep) => sep,
                        None => red::is_far_pair_8(photometer, table_256, distance, a, b, cache),
                    }
                } else if use_bt709_fifth_fast {
                    let uvd_a = bt709_uvd32_from_lin(
                        table_256[usize::from(a[0])],
                        table_256[usize::from(a[1])],
                        table_256[usize::from(a[2])],
                    );
                    let uvd_b = bt709_uvd32_from_lin(
                        table_256[usize::from(b[0])],
                        table_256[usize::from(b[1])],
                        table_256[usize::from(b[2])],
                    );
                    match bt709_fifth_fast_pair_uvd(uvd_a, uvd_b) {
                        Some(sep) => sep,
                        None => red::is_far_pair_8(photometer, table_256, distance, a, b, cache),
                    }
                } else {
                    red::is_far_pair_8(photometer, table_256, distance, a, b, cache)
                }
            };
            let within_fifth_non_red = |rgb: [u8; 3]| -> bool {
                if !use_bt709_fifth || rgb[0] <= rgb[1] || rgb[0] <= rgb[2] {
                    return false;
                }
                if use_bt709_fifth_fast {
                    bt709_within_fifth_of_saturated_red_from_lin(
                        table_256[usize::from(rgb[0])],
                        table_256[usize::from(rgb[1])],
                        table_256[usize::from(rgb[2])],
                    )
                } else {
                    red::within_fifth_of_saturated_red_8(photometer, table_256, distance, rgb)
                }
            };

            for (w_idx, &sim_word) in sim_ref.iter().enumerate().take(w1).skip(w0) {
                let mut w = sim_word;
                if w == 0 {
                    continue;
                }
                let chg_w = chg_mask[w_idx];
                let base = w_idx * 64;
                let mut row = base / width;
                let mut col = base % width;
                let mut prev_bit = 0_usize;
                while w != 0 {
                    let bit = w.trailing_zeros() as usize;
                    w &= w - 1;
                    col += bit - prev_bit;
                    prev_bit = bit;
                    while col >= width {
                        col -= width;
                        row += 1;
                    }
                    let i = base + bit;
                    if i >= pixels {
                        break;
                    }
                    let in_chg = ((chg_w >> bit) & 1) != 0;

                    // Theorem 2 (Phase 2 only): Exact local reset (zero-light or universal
                    // non-black coupling) on `[oldest_num..=w_from]`. Always scan backward first
                    // (even when `oldest_num == 1`) so a recent black/coupled frame avoids
                    // replaying from frame 1.
                    let mut exact_start: Option<(usize, ShareExtrema)> = None;
                    if use_theorem2 {
                        let mut cur_rgb = sources_ref[w_off].rgb8(i, row, col);
                        for idx in (0..=w_off).rev() {
                            let c = cur_rgb;
                            let rl = table_256[usize::from(c[0])];
                            let gl = table_256[usize::from(c[1])];
                            let bl = table_256[usize::from(c[2])];
                            if (rl | gl | bl) == 0 {
                                let r_num = oldest_num + idx as u32;
                                exact_start =
                                    Some((idx, ShareExtrema::with_continuous_from(r_num)));
                                break;
                            }
                            if idx > 0 {
                                let same_raw =
                                    sources_ref[idx].raw_eq(sources_ref[idx - 1], i, row, col);
                                if same_raw {
                                    continue;
                                }
                                let cp = sources_ref[idx - 1].rgb8(i, row, col);
                                cur_rgb = cp;
                                let is_s1 = rl > 0 && gl == 0 && bl == 0;
                                let is_s0 = rl == 0 && (gl | bl) > 0;
                                if (is_s1 || is_s0) && cp != c {
                                    let prl = table_256[usize::from(cp[0])];
                                    let pgl = table_256[usize::from(cp[1])];
                                    let pbl = table_256[usize::from(cp[2])];
                                    if is_s0
                                        && prl > 0
                                        && pgl == 0
                                        && pbl == 0
                                        && is_far_fn(cp, c, &mut cache)
                                    {
                                        let r_num = oldest_num + idx as u32;
                                        exact_start = Some((
                                            idx,
                                            ShareExtrema::after_coupled(
                                                Direction::Falling,
                                                cp.map(u16::from),
                                                r_num - 1,
                                                c.map(u16::from),
                                                r_num,
                                                r_num,
                                            ),
                                        ));
                                        break;
                                    }
                                    if is_s1
                                        && prl == 0
                                        && (pgl | pbl) > 0
                                        && is_far_fn(cp, c, &mut cache)
                                    {
                                        let r_num = oldest_num + idx as u32;
                                        exact_start = Some((
                                            idx,
                                            ShareExtrema::after_coupled(
                                                Direction::Rising,
                                                cp.map(u16::from),
                                                r_num - 1,
                                                c.map(u16::from),
                                                r_num,
                                                r_num,
                                            ),
                                        ));
                                        break;
                                    }
                                }
                            }
                        }
                        let reached = exact_start.map_or(0, |(idx, _)| idx);
                        deep_reads += (w_off - reached).saturating_sub(span) as u64;
                        #[cfg(test)]
                        {
                            reads += (w_off - reached + 1) as u64;
                        }
                        if exact_start.is_none() && oldest_num == 1 {
                            exact_start = Some((0, ShareExtrema::default()));
                        }
                    }

                    #[cfg(test)]
                    {
                        reads += exact_start.map_or(span, |(start, _)| t_off - start) as u64;
                    }
                    if let Some((start_idx, mut st)) = exact_start {
                        let mut prev_rgb = sources_ref[start_idx].rgb8(i, row, col);
                        for idx in (start_idx + 1)..=t_off {
                            if sources_ref[idx].raw_eq(sources_ref[idx - 1], i, row, col) {
                                continue;
                            }
                            let cur_rgb = sources_ref[idx].rgb8(i, row, col);
                            if cur_rgb != prev_rgb {
                                let cur_num = oldest_num + idx as u32;
                                let now_red = if idx >= w_off {
                                    ring_win_red_ref[idx - w_off]
                                        .is_some_and(|b| ((b[w_idx] >> bit) & 1) != 0)
                                } else {
                                    is_sat_red_rgb8(cur_rgb, table_256)
                                };
                                if let Some(dir) = st.advance_own8_cached(
                                    prev_rgb, cur_rgb, now_red, cur_num, photometer, table_256,
                                    distance, &mut cache,
                                ) && idx > w_off
                                {
                                    let d_off = idx - w_off;
                                    let dir_u = usize::from(dir == Direction::Falling);
                                    if do_adm {
                                        adm_px[dir_u][d_off].push(i as u32);
                                    }
                                    let orig = st.origin_frame();
                                    if collect_exact && !any_uncertain {
                                        exact_events[d_off].push(SparseRedEvent {
                                            pixel: i,
                                            direction: dir,
                                            origin_frame: orig,
                                            continuous_from: st.continuous_from(),
                                        });
                                    }
                                    if in_chg && orig >= w_from {
                                        let o_off = (orig - w_from) as usize;
                                        if pair_id_ref[d_off * stride + o_off] != u16::MAX {
                                            cand_events.push((
                                                i as u32,
                                                d_off as u8,
                                                o_off as u8,
                                                dir_u as u8,
                                            ));
                                        }
                                    }
                                }
                                prev_rgb = cur_rgb;
                            }
                        }
                        continue;
                    }

                    // Theorem 1: Sound monotone-stack superset over `[w_from..=T]`, switching
                    // immediately to exact `ShareExtrema` if zero-light is hit in `[w_from..=T]`.
                    // Pushes `prev_rgb` only when the colour changes, so every changed frame is decoded
                    // once (zero lookahead reads). Like `ShareExtrema`, it dates an origin by the last
                    // frame that showed the colour. Areas that turn together can have held their
                    // colours for different times, so only that date is the same for all of them.
                    peak_stack.clear();
                    valley_stack.clear();
                    let mut exact_mid: Option<ShareExtrema> = None;
                    let mut prev_rgb = sources_ref[w_off].rgb8(i, row, col);
                    let mut prev_red =
                        ring_win_red_ref[0].is_some_and(|b| ((b[w_idx] >> bit) & 1) != 0);
                    let mut prev_valid_origin = false;
                    if is_zero_light_rgb8(prev_rgb, table_256) {
                        exact_mid = Some(ShareExtrema::with_continuous_from(w_from));
                    } else if in_chg {
                        prev_valid_origin = prev_red
                            || ring_win_fnr_ref[0].map_or_else(
                                || !within_fifth_non_red(prev_rgb),
                                |b| ((b[w_idx] >> bit) & 1) != 0,
                            );
                    }
                    for d_off in 1..=span {
                        let idx = w_off + d_off;
                        if sources_ref[idx].raw_eq(sources_ref[idx - 1], i, row, col) {
                            continue;
                        }
                        let cur_rgb = sources_ref[idx].rgb8(i, row, col);
                        if cur_rgb == prev_rgb {
                            continue;
                        }
                        let cur_num = w_from + d_off as u32;
                        let cur_red =
                            ring_win_red_ref[d_off].is_some_and(|b| ((b[w_idx] >> bit) & 1) != 0);
                        if let Some(st) = exact_mid.as_mut() {
                            if let Some(dir) = st.advance_own8_cached(
                                prev_rgb, cur_rgb, cur_red, cur_num, photometer, table_256,
                                distance, &mut cache,
                            ) {
                                let dir_u = usize::from(dir == Direction::Falling);
                                if do_adm {
                                    adm_px[dir_u][d_off].push(i as u32);
                                }
                                let orig = st.origin_frame();
                                if collect_exact && !any_uncertain {
                                    exact_events[d_off].push(SparseRedEvent {
                                        pixel: i,
                                        direction: dir,
                                        origin_frame: orig,
                                        continuous_from: st.continuous_from(),
                                    });
                                }
                                if in_chg && orig >= w_from {
                                    let o_off = (orig - w_from) as usize;
                                    if pair_id_ref[d_off * stride + o_off] != u16::MAX {
                                        cand_events.push((
                                            i as u32,
                                            d_off as u8,
                                            o_off as u8,
                                            dir_u as u8,
                                        ));
                                    }
                                }
                            }
                            prev_rgb = cur_rgb;
                            continue;
                        }

                        // `prev_rgb != cur_rgb`: push `prev_rgb` onto peak/valley stack before
                        // evaluating `cur_rgb` as a destination.
                        if prev_valid_origin {
                            if prev_red {
                                while let Some(&(_, top_rgb)) = peak_stack.last() {
                                    if compare_rgb8_shares(top_rgb, prev_rgb, table_256)
                                        == core::cmp::Ordering::Greater
                                    {
                                        break;
                                    }
                                    peak_stack.pop();
                                }
                                peak_stack.push((cur_num - 1, prev_rgb));
                            } else {
                                while let Some(&(_, top_rgb)) = valley_stack.last() {
                                    if compare_rgb8_shares(top_rgb, prev_rgb, table_256)
                                        == core::cmp::Ordering::Less
                                    {
                                        break;
                                    }
                                    valley_stack.pop();
                                }
                                valley_stack.push((cur_num - 1, prev_rgb));
                            }
                        }

                        if is_zero_light_rgb8(cur_rgb, table_256) {
                            exact_mid = Some(ShareExtrema::with_continuous_from(cur_num));
                            peak_stack.clear();
                            valley_stack.clear();
                            prev_rgb = cur_rgb;
                            prev_red = false;
                            prev_valid_origin = false;
                            continue;
                        }

                        while let Some(&(_, top_rgb)) = peak_stack.last() {
                            if compare_rgb8_shares(top_rgb, cur_rgb, table_256)
                                == core::cmp::Ordering::Greater
                            {
                                break;
                            }
                            peak_stack.pop();
                        }
                        while let Some(&(_, top_rgb)) = valley_stack.last() {
                            if compare_rgb8_shares(top_rgb, cur_rgb, table_256)
                                == core::cmp::Ordering::Less
                            {
                                break;
                            }
                            valley_stack.pop();
                        }
                        let cur_far_non_red = !cur_red
                            && ring_win_fnr_ref[d_off].map_or_else(
                                || !within_fifth_non_red(cur_rgb),
                                |b| ((b[w_idx] >> bit) & 1) != 0,
                            );
                        let d_qual = d_has_qual_ref[d_off];
                        if cur_red {
                            any_uncertain = true;
                            if do_adm {
                                adm_px[0][d_off].push(i as u32);
                            }
                            if in_chg && d_qual && !valley_stack.is_empty() {
                                let row_off = d_off * stride;
                                valley_stack.retain(|&(o_num, o_rgb)| {
                                    let o_off = (o_num - w_from) as usize;
                                    if pair_id_ref[row_off + o_off] == u16::MAX {
                                        return true;
                                    }
                                    if is_far_fn(o_rgb, cur_rgb, &mut cache) {
                                        cand_events.push((i as u32, d_off as u8, o_off as u8, 0));
                                        false
                                    } else {
                                        true
                                    }
                                });
                            }
                        } else if cur_far_non_red {
                            any_uncertain = true;
                            if do_adm {
                                adm_px[1][d_off].push(i as u32);
                            }
                            if in_chg && d_qual && !peak_stack.is_empty() {
                                let row_off = d_off * stride;
                                peak_stack.retain(|&(o_num, o_rgb)| {
                                    let o_off = (o_num - w_from) as usize;
                                    if pair_id_ref[row_off + o_off] == u16::MAX {
                                        return true;
                                    }
                                    if is_far_fn(o_rgb, cur_rgb, &mut cache) {
                                        cand_events.push((i as u32, d_off as u8, o_off as u8, 1));
                                        false
                                    } else {
                                        true
                                    }
                                });
                            }
                        }
                        prev_rgb = cur_rgb;
                        prev_red = cur_red;
                        prev_valid_origin = in_chg && (cur_red || cur_far_non_red);
                    }
                }
            }
            L15ChunkOut {
                adm_px,
                cand_events,
                exact_events,
                any_uncertain,
                deep_reads,
                #[cfg(test)]
                reads,
            }
        };

        let span_words = sim_hi - sim_lo;
        let chunks: Vec<L15ChunkOut> = if bands.is_single_threaded() || span_words <= 64 {
            vec![run_sim_chunk(sim_lo, sim_hi)]
        } else {
            let target_chunks = bands.thread_count().saturating_mul(2).max(1);
            let chunk_words = span_words.div_ceil(target_chunks).clamp(32, 512);
            let num_chunks = span_words.div_ceil(chunk_words);
            bands.run((0..num_chunks).collect(), |ci| {
                let w0 = sim_lo + ci * chunk_words;
                let w1 = (w0 + chunk_words).min(sim_hi);
                run_sim_chunk(w0, w1)
            })
        };

        walk.deep_reads += chunks.iter().map(|c| c.deep_reads).sum::<u64>();
        #[cfg(test)]
        {
            walk.reads += chunks.iter().map(|c| c.reads).sum::<u64>();
        }
        let any_uncertain = chunks.iter().any(|c| c.any_uncertain);
        let total_cand: usize = chunks.iter().map(|c| c.cand_events.len()).sum();
        if total_cand == 0 {
            return Level15Outcome::Certified;
        }

        // Stage 1.5A-1: Optional exact `CoarseBlocks(block)` admission separately for Rising/Falling.
        let mut admitted_covers: [Vec<Option<Vec<u64>>>; 2] = [Vec::new(), Vec::new()];
        let row_words = width.div_ceil(64);
        if do_adm {
            let plane_len = height * row_words;
            let min_px = coarse_block * coarse_block;
            let mut d_has_cand = vec![false; span + 1];
            for ch in &chunks {
                for &(_, d_off, _, _) in &ch.cand_events {
                    d_has_cand[usize::from(d_off)] = true;
                }
            }
            admitted_covers[0] = vec![None; span + 1];
            admitted_covers[1] = vec![None; span + 1];
            let mut sparse_bits = vec![0_u64; plane_len];
            let mut adm_scratch = AdmissionScratch::default();
            for d_off in 1..=span {
                if !d_has_cand[d_off] {
                    continue;
                }
                for (dir_u, dir_covers) in admitted_covers.iter_mut().enumerate() {
                    let dir_total: usize =
                        chunks.iter().map(|c| c.adm_px[dir_u][d_off].len()).sum();
                    if dir_total < min_px {
                        continue;
                    }
                    let mut r0 = usize::MAX;
                    let mut r1 = 0_usize;
                    for ch in &chunks {
                        for &px_u32 in &ch.adm_px[dir_u][d_off] {
                            let px = px_u32 as usize;
                            let row = px / width;
                            let col = px - row * width;
                            sparse_bits[row * row_words + (col >> 6)] |= 1_u64 << (col & 63);
                            r0 = r0.min(row);
                            r1 = r1.max(row);
                        }
                    }
                    if r1 + 1 >= r0 + coarse_block {
                        let mut cover = Vec::new();
                        if solid_block_cover_sparse(
                            &sparse_bits,
                            r0,
                            r1,
                            frame_size,
                            coarse_block,
                            &mut adm_scratch,
                            &mut cover,
                        ) {
                            dir_covers[d_off] = Some(cover);
                        }
                    }
                    sparse_bits[r0 * row_words..(r1 + 1) * row_words].fill(0);
                }
            }
        }

        // Flat per-pair pixel lists indexed directly by `pair_id` (zero HashMap overhead).
        let mut pair_pixels: Vec<Vec<u32>> = vec![Vec::new(); num_allowed_pairs];
        let mut any_admitted = false;
        for ch in &chunks {
            for &(px, d_off, o_off, dir_u) in &ch.cand_events {
                if do_adm {
                    let Some(cov) =
                        admitted_covers[usize::from(dir_u)][usize::from(d_off)].as_ref()
                    else {
                        continue;
                    };
                    let p = px as usize;
                    let row = p / width;
                    let col = p - row * width;
                    if ((cov[row * row_words + (col >> 6)] >> (col & 63)) & 1) == 0 {
                        continue;
                    }
                }
                let pid = pair_id_ref[usize::from(d_off) * stride + usize::from(o_off)];
                if pid != u16::MAX {
                    pair_pixels[usize::from(pid)].push(px);
                    any_admitted = true;
                }
            }
        }
        if !any_admitted {
            return Level15Outcome::Certified;
        }

        // Stage 1.5A-2: Per-`(d, o)` exact window/whole-frame qualification check.
        let mut qual_pair_ok = vec![false; num_allowed_pairs];
        let mut num_qual_pairs = 0_usize;
        for (pid, px_list) in pair_pixels.into_iter().enumerate() {
            if check_pixels_exceed_spec(&px_list, frame_size, spec, bands) {
                qual_pair_ok[pid] = true;
                num_qual_pairs += 1;
            }
        }
        if num_qual_pairs == 0 {
            return Level15Outcome::Certified;
        }

        // Stage 1.5A-3: Parallel per-pixel chain DP over surviving `qual_pair_ok` when `k_break > 1`.
        if check.k_break > 1 {
            let k_break = u8::try_from(check.k_break).unwrap_or(u8::MAX);
            let qual_ok_ref = qual_pair_ok.as_slice();
            let adm_cov_ref = &admitted_covers;
            let eval_dp_chunk = |ev_slice: &[(u32, u8, u8, u8)]| -> Vec<u32> {
                let mut local_over = Vec::new();
                let mut idx = 0_usize;
                let mut dp = [0_u8; 256];
                while idx < ev_slice.len() {
                    let px = ev_slice[idx].0;
                    let mut end = idx + 1;
                    while end < ev_slice.len() && ev_slice[end].0 == px {
                        end += 1;
                    }
                    dp[..=span].fill(0);
                    let mut filled = 0_usize;
                    let mut reached = false;
                    for &(_, d_off, o_off, dir_u) in &ev_slice[idx..end] {
                        let pid = pair_id_ref[usize::from(d_off) * stride + usize::from(o_off)];
                        if pid == u16::MAX || !qual_ok_ref[usize::from(pid)] {
                            continue;
                        }
                        if do_adm {
                            let Some(cov) =
                                adm_cov_ref[usize::from(dir_u)][usize::from(d_off)].as_ref()
                            else {
                                continue;
                            };
                            let p = px as usize;
                            let row = p / width;
                            let col = p - row * width;
                            if ((cov[row * row_words + (col >> 6)] >> (col & 63)) & 1) == 0 {
                                continue;
                            }
                        }
                        let d_u = usize::from(d_off);
                        let o_u = usize::from(o_off);
                        while filled < d_u {
                            let next = filled + 1;
                            dp[next] = dp[filled];
                            filled = next;
                        }
                        let cand = dp[o_u].saturating_add(1);
                        if cand > dp[d_u] {
                            dp[d_u] = cand;
                            if cand >= k_break {
                                reached = true;
                                break;
                            }
                        }
                    }
                    if reached {
                        local_over.push(px);
                    }
                    idx = end;
                }
                local_over
            };
            let over_k_px: Vec<u32> = if bands.is_single_threaded() || chunks.len() <= 1 {
                let mut out = Vec::new();
                for ch in &chunks {
                    out.extend_from_slice(&eval_dp_chunk(&ch.cand_events));
                }
                out
            } else {
                let slices: Vec<&[(u32, u8, u8, u8)]> =
                    chunks.iter().map(|c| c.cand_events.as_slice()).collect();
                let parts = bands.run(slices, eval_dp_chunk);
                let total: usize = parts.iter().map(Vec::len).sum();
                let mut out = Vec::with_capacity(total);
                for p in parts {
                    out.extend_from_slice(&p);
                }
                out
            };
            if !check_pixels_exceed_spec(&over_k_px, frame_size, spec, bands) {
                return Level15Outcome::Certified;
            }
        }

        // Stage 1.5B: Exact local settlement via `Cohorts::advance_sparse` on `(w_from..=T]`.
        if collect_exact && !any_uncertain {
            let mut local_cohort = Cohorts::new(cohort.settings);
            let mut day_events: Vec<SparseRedEvent> = Vec::new();
            for d_off in 1..=span {
                day_events.clear();
                for ch in &chunks {
                    day_events.extend_from_slice(&ch.exact_events[d_off]);
                }
                let d = w_from + d_off as u32;
                let t_idx = (d - meta_base) as usize;
                let arrival = Arrival {
                    at: FrameTime {
                        frame: gate.skipped + u64::from(d - 1),
                        timestamp: timestamps[t_idx],
                    },
                    window_from: window_from_slice[t_idx],
                    merge_from: None,
                };
                local_cohort.advance_sparse(&day_events, pixels, d, arrival, frame_size, bands);
            }
            return Level15Outcome::LocalExact {
                count: local_cohort.count,
                area: local_cohort.area,
            };
        }

        Level15Outcome::Uncertified
    };

    // Phase 1A: Fast Theorem-1-only pass over ONLY `[w_from..=T]` and hot tiles WITHOUT
    // `CoarseBlocks` dilation/admission (a 100% sound superset that certifies almost every case).
    if matches!(
        run_pass(false, false, &hot_chg_bits, false),
        Level15Outcome::Certified
    ) {
        return Level15Outcome::Certified;
    }

    // Phase 1B: Theorem-1 pass WITH `CoarseBlocks` admission when `coarse_block > 1`.
    if coarse_block > 1
        && matches!(
            run_pass(false, true, &hot_chg_bits, false),
            Level15Outcome::Certified
        )
    {
        return Level15Outcome::Certified;
    }

    // Phase 2A: Theorem 2 backward scan + cached exact `ShareExtrema` on ONLY hot tiles.
    if spec.is_windowed
        && width.is_multiple_of(64)
        && matches!(
            run_pass(true, coarse_block > 1, &hot_chg_bits, false),
            Level15Outcome::Certified
        )
    {
        return Level15Outcome::Certified;
    }

    // Phase 2B: Full `changing_red_bits` Theorem 2 + exact `ShareExtrema` + Stage 1.5B local
    // exact settlement.
    run_pass(true, coarse_block > 1, &changing_red_bits, true)
}

#[inline]
fn max_bit_qual_origin_in(cohorts: &[DeferredCohort], number: FrameNumber) -> FrameNumber {
    let idx = (number - 1) as usize;
    cohorts
        .iter()
        .map(|c| {
            c.bit_max_qual_origin
                .get(idx)
                .copied()
                .unwrap_or(number.saturating_sub(1))
        })
        .max()
        .unwrap_or(0)
}

#[inline]
fn pass1_red_after_release(red_popcount: &[u32], number: FrameNumber) -> Pass1RedBitsRef<'static> {
    if red_popcount[(number - 1) as usize] == 0 {
        Pass1RedBitsRef::Empty
    } else {
        Pass1RedBitsRef::Unknown
    }
}

#[derive(Clone, Copy)]
enum Pass1RedBitsRef<'a> {
    Empty,
    Slice {
        red_popcount: u64,
        min_w: usize,
        words: &'a [u64],
    },
    Unknown,
}

enum FrameInput<'a> {
    Arc(Arc<Frame>),
    Borrowed(&'a Frame),
}

const SPARSE_COEFF_BITS: u32 = 30;
const SPARSE_CLAMP_BIAS: i16 = 256;

#[derive(Clone, Copy)]
struct SparseChromaScale {
    numerator: u128,
    denominator: u128,
}

const SPARSE_NARROW: SparseChromaScale = SparseChromaScale {
    numerator: NARROW_RANGE_LUMA_SPAN_8_BIT as u128,
    denominator: NARROW_RANGE_CHROMA_SPAN_8_BIT as u128,
};

const SPARSE_FULL: SparseChromaScale = SparseChromaScale {
    numerator: 1,
    denominator: 1,
};

#[derive(Clone, Copy)]
struct SparseCoeffs {
    cr_to_red: i64,
    cb_to_green: i64,
    cr_to_green: i64,
    cb_to_blue: i64,
}

impl SparseCoeffs {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "every coefficient is below 2, so below 2^31 with 30 fractional bits"
    )]
    const fn rounded_quotient(numerator: u128, denominator: u128) -> i64 {
        ((numerator + denominator / 2) / denominator) as i64
    }

    const fn new(weights: &LumaWeights, scale: &SparseChromaScale) -> Self {
        let whole = LUMA_WEIGHT_DENOMINATOR as u128;
        let red = weights.red as u128;
        let blue = weights.blue as u128;
        let green = whole - red - blue;
        let one = (1_u128 << SPARSE_COEFF_BITS) * scale.numerator;
        let to_primary = whole * scale.denominator;
        let to_green = to_primary * green;
        Self {
            cr_to_red: Self::rounded_quotient(2 * (whole - red) * one, to_primary),
            cb_to_green: Self::rounded_quotient(2 * blue * (whole - blue) * one, to_green),
            cr_to_green: Self::rounded_quotient(2 * red * (whole - red) * one, to_green),
            cb_to_blue: Self::rounded_quotient(2 * (whole - blue) * one, to_primary),
        }
    }
}

const SPARSE_CLAMP_U8: [u8; 1024] = {
    let mut table = [0_u8; 1024];
    let mut i = 0_usize;
    while i < 1024 {
        let clamped = i.saturating_sub(SPARSE_CLAMP_BIAS.cast_unsigned() as usize);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "clamped is checked to be strictly less than 255 before casting to u8"
        )]
        {
            table[i] = if clamped >= 255 { 255 } else { clamped as u8 };
        }
        i += 1;
    }
    table
};

/// Exact 8-bit `Y'CbCr -> R'G'B'` lookup table matching `crate::conversion::rgb_row_into` /
/// `rgb_band_into_8_soa` bit-for-bit across every weighted matrix and range.
struct SparseTable8 {
    cr_to_red: [i16; 256],
    blue_to_green: [i64; 256],
    red_to_green: [i64; 256],
    cb_to_blue: [i16; 256],
}

impl SparseTable8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "i is in 0..256 and 8-bit chroma offsets stay within -256..=256"
    )]
    const fn new(coeffs: SparseCoeffs) -> Self {
        let half = 1_i64 << (SPARSE_COEFF_BITS - 1);
        let mut cr_to_red = [0_i16; 256];
        let mut blue_to_green = [0_i64; 256];
        let mut red_to_green = [0_i64; 256];
        let mut cb_to_blue = [0_i16; 256];
        let mut i = 0;
        while i < 256 {
            let delta = i as i64 - 128;
            cr_to_red[i] = ((coeffs.cr_to_red * delta + half) >> SPARSE_COEFF_BITS) as i16;
            blue_to_green[i] = -coeffs.cb_to_green * delta;
            red_to_green[i] = -coeffs.cr_to_green * delta + half;
            cb_to_blue[i] = ((coeffs.cb_to_blue * delta + half) >> SPARSE_COEFF_BITS) as i16;
            i += 1;
        }
        Self {
            cr_to_red,
            blue_to_green,
            red_to_green,
            cb_to_blue,
        }
    }

    fn for_matrix_range(matrix: Matrix, range: Range) -> Option<&'static Self> {
        static FCC_NARROW: SparseTable8 =
            SparseTable8::new(SparseCoeffs::new(&FCC_LUMA_WEIGHTS, &SPARSE_NARROW));
        static FCC_FULL: SparseTable8 =
            SparseTable8::new(SparseCoeffs::new(&FCC_LUMA_WEIGHTS, &SPARSE_FULL));
        static BT601_NARROW: SparseTable8 =
            SparseTable8::new(SparseCoeffs::new(&BT601_LUMA_WEIGHTS, &SPARSE_NARROW));
        static BT601_FULL: SparseTable8 =
            SparseTable8::new(SparseCoeffs::new(&BT601_LUMA_WEIGHTS, &SPARSE_FULL));
        static BT709_NARROW: SparseTable8 =
            SparseTable8::new(SparseCoeffs::new(&BT709_LUMA_WEIGHTS, &SPARSE_NARROW));
        static BT709_FULL: SparseTable8 =
            SparseTable8::new(SparseCoeffs::new(&BT709_LUMA_WEIGHTS, &SPARSE_FULL));
        static BT2020_NARROW: SparseTable8 =
            SparseTable8::new(SparseCoeffs::new(&BT2020_LUMA_WEIGHTS, &SPARSE_NARROW));
        static BT2020_FULL: SparseTable8 =
            SparseTable8::new(SparseCoeffs::new(&BT2020_LUMA_WEIGHTS, &SPARSE_FULL));

        match (matrix, range) {
            (Matrix::Fcc, Range::Narrow) => Some(&FCC_NARROW),
            (Matrix::Fcc, Range::Full) => Some(&FCC_FULL),
            (Matrix::Bt601, Range::Narrow) => Some(&BT601_NARROW),
            (Matrix::Bt601, Range::Full) => Some(&BT601_FULL),
            (Matrix::Bt709, Range::Narrow) => Some(&BT709_NARROW),
            (Matrix::Bt709, Range::Full) => Some(&BT709_FULL),
            (Matrix::Bt2020NonConstant, Range::Narrow) => Some(&BT2020_NARROW),
            (Matrix::Bt2020NonConstant, Range::Full) => Some(&BT2020_FULL),
            _ => None,
        }
    }

    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "8-bit chroma offsets stay within -256..=256 and fit i16"
    )]
    fn chroma_offsets(&self, cb: u8, cr: u8) -> [i16; 3] {
        let blue_idx = usize::from(cb);
        let red_idx = usize::from(cr);
        [
            self.cr_to_red[red_idx],
            ((self.blue_to_green[blue_idx] + self.red_to_green[red_idx]) >> SPARSE_COEFF_BITS)
                as i16,
            self.cb_to_blue[blue_idx],
        ]
    }

    #[inline]
    #[expect(
        clippy::cast_sign_loss,
        reason = "8-bit luma is in 0..=255 and chroma offsets stay within -241..=241, so y + offset + 256 fits 0..1024"
    )]
    fn add_luma8(luma: u8, [dr, dg, db]: [i16; 3]) -> [u8; 3] {
        let y = i16::from(luma) + SPARSE_CLAMP_BIAS;
        [
            SPARSE_CLAMP_U8[(y + dr) as usize & 1023],
            SPARSE_CLAMP_U8[(y + dg) as usize & 1023],
            SPARSE_CLAMP_U8[(y + db) as usize & 1023],
        ]
    }

    #[inline]
    fn ycbcr_to_rgb8(&self, luma: u8, cb: u8, cr: u8) -> [u8; 3] {
        Self::add_luma8(luma, self.chroma_offsets(cb, cr))
    }
}

#[derive(Clone, Copy)]
struct YCbCr8View<'a> {
    width: usize,
    chroma_width: usize,
    h_shift: u32,
    v_shift: u32,
    table: &'static SparseTable8,
    y: &'a [u8],
    cb: &'a [u8],
    cr: &'a [u8],
}

impl YCbCr8View<'_> {
    #[inline]
    fn ycbcr_at(&self, i: usize, row: usize, col: usize) -> (u8, u8, u8) {
        let ci = (row >> self.v_shift) * self.chroma_width + (col >> self.h_shift);
        (self.y[i], self.cb[ci], self.cr[ci])
    }

    #[inline]
    fn rgb8_at(&self, i: usize, row: usize, col: usize) -> [u8; 3] {
        let (y, cb, cr) = self.ycbcr_at(i, row, col);
        self.table.ycbcr_to_rgb8(y, cb, cr)
    }
}

#[derive(Clone, Copy)]
struct YCbCr16View<'a> {
    chroma_width: usize,
    h_shift: u32,
    v_shift: u32,
    table: &'static SparseTable8,
    y: &'a [u16],
    cb: &'a [u16],
    cr: &'a [u16],
}

impl YCbCr16View<'_> {
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "8-bit PlanarYCbCr frames guarantee every sample is <= 255"
    )]
    fn ycbcr_at(&self, i: usize, row: usize, col: usize) -> (u8, u8, u8) {
        let ci = (row >> self.v_shift) * self.chroma_width + (col >> self.h_shift);
        debug_assert!(self.y[i] <= 255 && self.cb[ci] <= 255 && self.cr[ci] <= 255);
        (self.y[i] as u8, self.cb[ci] as u8, self.cr[ci] as u8)
    }

    #[inline]
    fn rgb8_at(&self, i: usize, row: usize, col: usize) -> [u8; 3] {
        let (y, cb, cr) = self.ycbcr_at(i, row, col);
        self.table.ycbcr_to_rgb8(y, cb, cr)
    }
}

#[derive(Clone, Copy)]
enum PixelSource<'a> {
    SoaRgb {
        r: &'a [u8],
        g: &'a [u8],
        b: &'a [u8],
    },
    YCbCr8(YCbCr8View<'a>),
    YCbCr16(YCbCr16View<'a>),
}

impl PixelSource<'_> {
    #[inline]
    fn rgb8(self, i: usize, row: usize, col: usize) -> [u8; 3] {
        match self {
            Self::SoaRgb { r, g, b } => [r[i], g[i], b[i]],
            Self::YCbCr8(v) => v.rgb8_at(i, row, col),
            Self::YCbCr16(v) => v.rgb8_at(i, row, col),
        }
    }

    #[inline]
    fn raw_eq(self, other: Self, i: usize, row: usize, col: usize) -> bool {
        match (self, other) {
            (
                Self::SoaRgb {
                    r: ar,
                    g: ag,
                    b: ab,
                },
                Self::SoaRgb {
                    r: br,
                    g: bg,
                    b: bb,
                },
            ) => ar[i] == br[i] && ag[i] == bg[i] && ab[i] == bb[i],
            (Self::YCbCr8(a), Self::YCbCr8(b)) if core::ptr::eq(a.table, b.table) => {
                a.ycbcr_at(i, row, col) == b.ycbcr_at(i, row, col)
            }
            (Self::YCbCr16(a), Self::YCbCr16(b)) if core::ptr::eq(a.table, b.table) => {
                a.ycbcr_at(i, row, col) == b.ycbcr_at(i, row, col)
            }
            _ => false,
        }
    }

    #[inline]
    fn rgb8_if_changed(self, prev: Self, i: usize, row: usize, col: usize) -> Option<[u8; 3]> {
        match (self, prev) {
            (
                Self::SoaRgb {
                    r: ar,
                    g: ag,
                    b: ab,
                },
                Self::SoaRgb {
                    r: br,
                    g: bg,
                    b: bb,
                },
            ) => {
                let cr = ar[i];
                let cg = ag[i];
                let cb = ab[i];
                if cr == br[i] && cg == bg[i] && cb == bb[i] {
                    None
                } else {
                    Some([cr, cg, cb])
                }
            }
            (Self::YCbCr8(c), Self::YCbCr8(p)) if core::ptr::eq(c.table, p.table) => {
                let (cy, ccb, ccr) = c.ycbcr_at(i, row, col);
                let (py, pcb, pcr) = p.ycbcr_at(i, row, col);
                if cy == py && ccb == pcb && ccr == pcr {
                    return None;
                }
                if ccb == pcb && ccr == pcr {
                    let off = c.table.chroma_offsets(ccb, ccr);
                    let crgb = SparseTable8::add_luma8(cy, off);
                    let prgb = SparseTable8::add_luma8(py, off);
                    return (crgb != prgb).then_some(crgb);
                }
                let crgb = c.table.ycbcr_to_rgb8(cy, ccb, ccr);
                let prgb = p.table.ycbcr_to_rgb8(py, pcb, pcr);
                (crgb != prgb).then_some(crgb)
            }
            (Self::YCbCr16(c), Self::YCbCr16(p)) if core::ptr::eq(c.table, p.table) => {
                let (cy, ccb, ccr) = c.ycbcr_at(i, row, col);
                let (py, pcb, pcr) = p.ycbcr_at(i, row, col);
                if cy == py && ccb == pcb && ccr == pcr {
                    return None;
                }
                if ccb == pcb && ccr == pcr {
                    let off = c.table.chroma_offsets(ccb, ccr);
                    let crgb = SparseTable8::add_luma8(cy, off);
                    let prgb = SparseTable8::add_luma8(py, off);
                    return (crgb != prgb).then_some(crgb);
                }
                let crgb = c.table.ycbcr_to_rgb8(cy, ccb, ccr);
                let prgb = p.table.ycbcr_to_rgb8(py, pcb, pcr);
                (crgb != prgb).then_some(crgb)
            }
            _ => {
                let crgb = self.rgb8(i, row, col);
                let prgb = prev.rgb8(i, row, col);
                (crgb != prgb).then_some(crgb)
            }
        }
    }
}

#[inline]
fn frame_supports_sparse_ycbcr(frame: &Frame) -> bool {
    let format = frame.format();
    format.bit_depth.bits() == 8
        && SparseTable8::for_matrix_range(format.colour.matrix, format.colour.range).is_some()
        && matches!(
            frame.pixels(),
            Pixels::PlanarYCbCr8 { .. } | Pixels::PlanarYCbCr { .. }
        )
}

#[inline]
fn is_red_rgb8([rv, gv, bv]: [u8; 3], max_gb: u8, table_256: &[u32; 256]) -> bool {
    if gv <= max_gb && bv <= max_gb && rv > gv && rv > bv {
        let tr = u64::from(table_256[usize::from(rv)]);
        let tgb = u64::from(table_256[usize::from(gv)]) + u64::from(table_256[usize::from(bv)]);
        tr > 0 && tr >= (tgb << 2)
    } else {
        false
    }
}

/// Computes the exact smallest 8-bit `Cr` value for which ANY `(Y, Cb) in 0..=255 x 0..=255`
/// can produce an `OfcomTable` saturated-red pixel under `(table, table_256)`.
/// Every pixel with `cr < min_red_cr` is mathematically guaranteed non-saturated-red.
fn compute_min_red_cr(table: &SparseTable8, table_256: &[u32; 256]) -> u8 {
    let max_gb = red::compute_max_gb_for_red(table_256);
    for cr in 0..=u8::MAX {
        let dr = table.cr_to_red[usize::from(cr)];
        if dr <= 0 {
            continue;
        }
        for cb in 0..=u8::MAX {
            let off = table.chroma_offsets(cb, cr);
            if off[0] <= off[1] || off[0] <= off[2] {
                continue;
            }
            let max_y = (i16::from(max_gb) - off[1].max(off[2])).min(255);
            if max_y < 0 {
                continue;
            }
            #[expect(
                clippy::cast_sign_loss,
                clippy::cast_possible_truncation,
                reason = "max_y is checked to be in 0..=255"
            )]
            let max_y_u8 = max_y as u8;
            for y in 0..=max_y_u8 {
                if is_red_rgb8(SparseTable8::add_luma8(y, off), max_gb, table_256) {
                    return cr;
                }
            }
        }
    }
    u8::MAX
}

/// Packs exact 1-bit saturated-red bitmask directly from an 8-bit weighted planar `Y'CbCr` frame
/// without allocating or writing full-frame `SoA` RGB8 planes, using a 1-byte `Cr < min_red_cr`
/// quick-reject that skips >90% of pixels. Returns `(red_popcount, min_w, max_w)`.
#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "specialized planar YCbCr8/YCbCr16 red-bit packer with 1-byte Cr quick-reject; 8-bit samples fit u8"
)]
fn pack_red_bits_from_sparse_ycbcr(
    frame: &Frame,
    frame_size: FrameSize,
    table_256: &[u32; 256],
    min_red_cr: u8,
    red_bits_out: &mut Vec<u64>,
    bands: &Bands,
) -> (u64, usize, usize) {
    let format = frame.format();
    let table = SparseTable8::for_matrix_range(format.colour.matrix, format.colour.range)
        .expect("caller verified frame_supports_sparse_ycbcr");
    let width = frame_size.width;
    let height = frame_size.height;
    let pixels = width * height;
    let words = pixels.div_ceil(64);
    red_bits_out.resize(words, 0);
    let max_gb = red::compute_max_gb_for_red(table_256);

    let pack_chunk = |w0: usize, red_chunk: &mut [u64]| -> (u64, usize, usize) {
        let mut pop = 0_u64;
        let mut min_w = usize::MAX;
        let mut max_w = 0_usize;
        match frame.pixels() {
            Pixels::PlanarYCbCr8 {
                subsampling,
                y,
                cb,
                cr,
            } => {
                let (chroma_width, _) = subsampling.chroma_size(width, height);
                let h_shift = subsampling.horizontal_shift();
                let v_shift = subsampling.vertical_shift();
                if width.is_multiple_of(64) {
                    let words_per_row = width / 64;
                    let mut row = w0 / words_per_row;
                    let mut col_w = w0 % words_per_row;
                    for (local_i, dst) in red_chunk.iter_mut().enumerate() {
                        let y_row = &y[row * width..][..width];
                        let crow = (row >> v_shift) * chroma_width;
                        let blue_row = &cb[crow..][..chroma_width];
                        let red_row = &cr[crow..][..chroma_width];
                        let x0 = col_w * 64;
                        let mut red_w = 0_u64;
                        if h_shift == 1 {
                            let cx0 = x0 >> 1;
                            for c_off in 0..32_usize {
                                let cr_v = red_row[cx0 + c_off];
                                if cr_v < min_red_cr {
                                    continue;
                                }
                                let off = table.chroma_offsets(blue_row[cx0 + c_off], cr_v);
                                if off[0] <= off[1] || off[0] <= off[2] {
                                    continue;
                                }
                                let bit0 = c_off * 2;
                                if is_red_rgb8(
                                    SparseTable8::add_luma8(y_row[x0 + bit0], off),
                                    max_gb,
                                    table_256,
                                ) {
                                    red_w |= 1_u64 << bit0;
                                }
                                if is_red_rgb8(
                                    SparseTable8::add_luma8(y_row[x0 + bit0 + 1], off),
                                    max_gb,
                                    table_256,
                                ) {
                                    red_w |= 1_u64 << (bit0 + 1);
                                }
                            }
                        } else if h_shift == 0 {
                            for bit in 0..64_usize {
                                let px = x0 + bit;
                                let cr_v = red_row[px];
                                if cr_v < min_red_cr {
                                    continue;
                                }
                                let off = table.chroma_offsets(blue_row[px], cr_v);
                                if off[0] <= off[1] || off[0] <= off[2] {
                                    continue;
                                }
                                if is_red_rgb8(
                                    SparseTable8::add_luma8(y_row[px], off),
                                    max_gb,
                                    table_256,
                                ) {
                                    red_w |= 1_u64 << bit;
                                }
                            }
                        } else {
                            for bit in 0..64_usize {
                                let px = x0 + bit;
                                let cx = px >> h_shift;
                                let cr_v = red_row[cx];
                                if cr_v < min_red_cr {
                                    continue;
                                }
                                let off = table.chroma_offsets(blue_row[cx], cr_v);
                                if off[0] <= off[1] || off[0] <= off[2] {
                                    continue;
                                }
                                if is_red_rgb8(
                                    SparseTable8::add_luma8(y_row[px], off),
                                    max_gb,
                                    table_256,
                                ) {
                                    red_w |= 1_u64 << bit;
                                }
                            }
                        }
                        *dst = red_w;
                        if red_w != 0 {
                            let w = w0 + local_i;
                            min_w = min_w.min(w);
                            max_w = max_w.max(w + 1);
                            pop += u64::from(red_w.count_ones());
                        }
                        col_w += 1;
                        if col_w == words_per_row {
                            col_w = 0;
                            row += 1;
                        }
                    }
                } else {
                    let start_px = w0 * 64;
                    let mut row = start_px / width;
                    let mut col = start_px % width;
                    for (local_i, dst) in red_chunk.iter_mut().enumerate() {
                        let base = (w0 + local_i) * 64;
                        let bit_len = (pixels - base).min(64);
                        let mut red_w = 0_u64;
                        for bit in 0..bit_len {
                            let ci = (row >> v_shift) * chroma_width + (col >> h_shift);
                            let cr_v = cr[ci];
                            if cr_v >= min_red_cr {
                                let off = table.chroma_offsets(cb[ci], cr_v);
                                if off[0] > off[1]
                                    && off[0] > off[2]
                                    && is_red_rgb8(
                                        SparseTable8::add_luma8(y[base + bit], off),
                                        max_gb,
                                        table_256,
                                    )
                                {
                                    red_w |= 1_u64 << bit;
                                }
                            }
                            col += 1;
                            if col == width {
                                col = 0;
                                row += 1;
                            }
                        }
                        *dst = red_w;
                        if red_w != 0 {
                            let w = w0 + local_i;
                            min_w = min_w.min(w);
                            max_w = max_w.max(w + 1);
                            pop += u64::from(red_w.count_ones());
                        }
                    }
                }
            }
            Pixels::PlanarYCbCr {
                subsampling,
                y,
                cb,
                cr,
            } => {
                let (chroma_width, _) = subsampling.chroma_size(width, height);
                let h_shift = subsampling.horizontal_shift();
                let v_shift = subsampling.vertical_shift();
                let start_px = w0 * 64;
                let mut row = start_px / width;
                let mut col = start_px % width;
                for (local_i, dst) in red_chunk.iter_mut().enumerate() {
                    let base = (w0 + local_i) * 64;
                    let bit_len = (pixels - base).min(64);
                    let mut red_w = 0_u64;
                    for bit in 0..bit_len {
                        let ci = (row >> v_shift) * chroma_width + (col >> h_shift);
                        let cr_v = cr[ci] as u8;
                        if cr_v >= min_red_cr {
                            let off = table.chroma_offsets(cb[ci] as u8, cr_v);
                            if off[0] > off[1]
                                && off[0] > off[2]
                                && is_red_rgb8(
                                    SparseTable8::add_luma8(y[base + bit] as u8, off),
                                    max_gb,
                                    table_256,
                                )
                            {
                                red_w |= 1_u64 << bit;
                            }
                        }
                        col += 1;
                        if col == width {
                            col = 0;
                            row += 1;
                        }
                    }
                    *dst = red_w;
                    if red_w != 0 {
                        let w = w0 + local_i;
                        min_w = min_w.min(w);
                        max_w = max_w.max(w + 1);
                        pop += u64::from(red_w.count_ones());
                    }
                }
            }
            Pixels::PackedRgb(_) => unreachable!("caller verified frame_supports_sparse_ycbcr"),
        }
        (pop, min_w, max_w)
    };

    let (total_pop, min_w, max_w) = if bands.is_single_threaded() || words <= 128 {
        pack_chunk(0, red_bits_out.as_mut_slice())
    } else {
        let target_chunks = bands.thread_count().saturating_mul(2).max(1);
        let chunk_words = words.div_ceil(target_chunks).clamp(64, 1024);
        let jobs: Vec<(usize, &mut [u64])> = red_bits_out
            .chunks_mut(chunk_words)
            .enumerate()
            .map(|(ci, chunk)| (ci * chunk_words, chunk))
            .collect();
        let parts = bands.run(jobs, |(w0, chunk)| pack_chunk(w0, chunk));
        let mut pop = 0_u64;
        let mut lmin = usize::MAX;
        let mut lmax = 0_usize;
        for (p, mn, mx) in parts {
            pop += p;
            lmin = lmin.min(mn);
            lmax = lmax.max(mx);
        }
        (pop, lmin, lmax)
    };
    if min_w >= max_w {
        (0, 0, 0)
    } else {
        (total_pop, min_w, max_w)
    }
}

/// L1-sized stack block (2 KB) for precomputing `(pre_or, pre_and)` across `pre_origin_reds`.
const PRE_OPP_CHUNK: usize = 256;

/// Precomputes bitwise `OR` and `AND` across `pre_origin_reds` over `sub_w0..sub_w0 + sub_len`
/// in sequential L1-hot passes so per-word `any_opp` is `O(1)`:
/// `any_opp = (cur_red_w & !pre_and_w) | (!cur_red_w & pre_or_w)`.
#[cfg(test)]
#[inline]
fn fill_pre_or_and(
    pre_origin_reds: &[Option<&[u64]>],
    sub_w0: usize,
    sub_len: usize,
    need_and: bool,
    pre_or: &mut [u64; PRE_OPP_CHUNK],
    pre_and: &mut [u64; PRE_OPP_CHUNK],
) {
    pre_or[..sub_len].fill(0);
    if !need_and {
        for &o_bits in pre_origin_reds {
            if let Some(bits) = o_bits {
                for (dst, &v) in pre_or[..sub_len]
                    .iter_mut()
                    .zip(&bits[sub_w0..sub_w0 + sub_len])
                {
                    *dst |= v;
                }
            }
        }
        return;
    }
    if pre_origin_reds.is_empty() {
        pre_and[..sub_len].fill(0);
        return;
    }
    pre_and[..sub_len].fill(u64::MAX);
    let mut any_none = false;
    for &o_bits in pre_origin_reds {
        if let Some(bits) = o_bits {
            let src = &bits[sub_w0..sub_w0 + sub_len];
            for (dst, &v) in pre_or[..sub_len].iter_mut().zip(src) {
                *dst |= v;
            }
            if !any_none {
                for (dst, &v) in pre_and[..sub_len].iter_mut().zip(src) {
                    *dst &= v;
                }
            }
        } else {
            any_none = true;
        }
    }
    if any_none {
        pre_and[..sub_len].fill(0);
    }
}

/// Packs exact 1-bit `far_non_red_bits` (`!is_red && y >= safe_y[(cb << 8) | cr]`) directly from
/// an 8-bit `PlanarYCbCr8` frame in parallel, using a 2-row fused chroma path for 64-px-aligned
/// `4:2:0` frames.
#[expect(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "specialized 2-row 4:2:0 fast path plus general PlanarYCbCr8 fallback"
)]
fn pack_far_non_red_bits_ycbcr8(
    frame: &Frame,
    frame_size: FrameSize,
    safe_tbl: &SafeNonRedTable,
    red_bits: Option<&[u64]>,
    out: &mut Vec<u64>,
    bands: &Bands,
) -> bool {
    let safe_y: &[u8; 65536] = &safe_tbl.unsafe_y;
    let cr_max_safe_y: &[u8; 256] = &safe_tbl.cr_max_safe_y;
    let prefix_max_safe_y: &[u8; 256] = &safe_tbl.prefix_max_safe_y;
    let Pixels::PlanarYCbCr8 {
        subsampling,
        y,
        cb,
        cr,
    } = frame.pixels()
    else {
        return false;
    };
    let width = frame_size.width;
    let height = frame_size.height;
    let pixels = width * height;
    let words = pixels.div_ceil(64);
    if out.len() != words {
        out.resize(words, 0);
    }
    let (chroma_width, _) = subsampling.chroma_size(width, height);
    let h_shift = subsampling.horizontal_shift();
    let v_shift = subsampling.vertical_shift();

    if width.is_multiple_of(64) && h_shift == 1 && v_shift == 1 {
        let words_per_row = width / 64;
        let pack_band = |first_row: usize, dst_band: &mut [u64]| {
            let rows_in_band = dst_band.len() / words_per_row;
            let mut local_r = 0_usize;
            while local_r < rows_in_band {
                let row0 = first_row + local_r;
                let has_row1 = local_r + 1 < rows_in_band;
                let crow = (row0 >> 1) * chroma_width;
                let cb_row = &cb[crow..][..chroma_width];
                let cr_row = &cr[crow..][..chroma_width];
                let y0_row = &y[row0 * width..][..width];
                let w0_base = row0 * words_per_row;
                let d0_base = local_r * words_per_row;
                if has_row1 {
                    let row1 = row0 + 1;
                    let y1_row = &y[row1 * width..][..width];
                    let w1_base = row1 * words_per_row;
                    let d1_base = (local_r + 1) * words_per_row;
                    for col_w in 0..words_per_row {
                        let x0 = col_w * 64;
                        let cx0 = x0 >> 1;
                        let mut max_cr = 0_u8;
                        for &cv in &cr_row[cx0..cx0 + 32] {
                            max_cr = max_cr.max(cv);
                        }
                        let strip_thresh = prefix_max_safe_y[usize::from(max_cr)];
                        let mut min_y = 255_u8;
                        for &yv in &y0_row[x0..x0 + 64] {
                            min_y = min_y.min(yv);
                        }
                        for &yv in &y1_row[x0..x0 + 64] {
                            min_y = min_y.min(yv);
                        }
                        let (mut m0, mut m1) = if min_y >= strip_thresh {
                            (u64::MAX, u64::MAX)
                        } else {
                            let mut a0 = 0_u64;
                            let mut a1 = 0_u64;
                            for c_off in 0..32_usize {
                                let cr_v = cr_row[cx0 + c_off];
                                let max_t = cr_max_safe_y[usize::from(cr_v)];
                                let b0 = c_off * 2;
                                let y00 = y0_row[x0 + b0];
                                let y01 = y0_row[x0 + b0 + 1];
                                let y10 = y1_row[x0 + b0];
                                let y11 = y1_row[x0 + b0 + 1];
                                if y00.min(y01).min(y10).min(y11) >= max_t {
                                    a0 |= 3_u64 << b0;
                                    a1 |= 3_u64 << b0;
                                } else {
                                    let thresh = safe_y[(usize::from(cb_row[cx0 + c_off]) << 8)
                                        | usize::from(cr_v)];
                                    if y00.max(y01).max(y10).max(y11) >= thresh {
                                        if y00 >= thresh {
                                            a0 |= 1_u64 << b0;
                                        }
                                        if y01 >= thresh {
                                            a0 |= 1_u64 << (b0 + 1);
                                        }
                                        if y10 >= thresh {
                                            a1 |= 1_u64 << b0;
                                        }
                                        if y11 >= thresh {
                                            a1 |= 1_u64 << (b0 + 1);
                                        }
                                    }
                                }
                            }
                            (a0, a1)
                        };
                        if let Some(rb) = red_bits {
                            m0 &= !rb[w0_base + col_w];
                            m1 &= !rb[w1_base + col_w];
                        }
                        dst_band[d0_base + col_w] = m0;
                        dst_band[d1_base + col_w] = m1;
                    }
                    local_r += 2;
                } else {
                    for col_w in 0..words_per_row {
                        let x0 = col_w * 64;
                        let cx0 = x0 >> 1;
                        let mut m0 = 0_u64;
                        for c_off in 0..32_usize {
                            let thresh = safe_y[(usize::from(cb_row[cx0 + c_off]) << 8)
                                | usize::from(cr_row[cx0 + c_off])];
                            let b0 = c_off * 2;
                            if thresh == 0 {
                                m0 |= 3_u64 << b0;
                            } else {
                                if y0_row[x0 + b0] >= thresh {
                                    m0 |= 1_u64 << b0;
                                }
                                if y0_row[x0 + b0 + 1] >= thresh {
                                    m0 |= 1_u64 << (b0 + 1);
                                }
                            }
                        }
                        if let Some(rb) = red_bits {
                            m0 &= !rb[w0_base + col_w];
                        }
                        dst_band[d0_base + col_w] = m0;
                    }
                    local_r += 1;
                }
            }
        };
        if bands.is_single_threaded() || height <= BAND_ROWS * 4 {
            pack_band(0, out.as_mut_slice());
        } else {
            let chunk_rows = (height.div_ceil(bands.thread_count()).max(64) + 1) & !1;
            let chunk_words = chunk_rows * words_per_row;
            let jobs: Vec<(usize, &mut [u64])> = out
                .chunks_mut(chunk_words)
                .enumerate()
                .map(|(bi, slice)| (bi * chunk_rows, slice))
                .collect();
            let _ = bands.run(jobs, |(first_row, slice)| pack_band(first_row, slice));
        }
        return true;
    }

    let pack_general = |w0: usize, dst_chunk: &mut [u64]| {
        let start_px = w0 * 64;
        let mut row = start_px / width;
        let mut col = start_px % width;
        for (local_i, dst) in dst_chunk.iter_mut().enumerate() {
            let w_idx = w0 + local_i;
            let base = w_idx * 64;
            let bit_len = (pixels - base).min(64);
            let mut m = 0_u64;
            for bit in 0..bit_len {
                let ci = (row >> v_shift) * chroma_width + (col >> h_shift);
                let thresh = safe_y[(usize::from(cb[ci]) << 8) | usize::from(cr[ci])];
                if thresh == 0 || y[base + bit] >= thresh {
                    m |= 1_u64 << bit;
                }
                col += 1;
                if col == width {
                    col = 0;
                    row += 1;
                }
            }
            if let Some(rb) = red_bits {
                m &= !rb[w_idx];
            }
            *dst = m;
        }
    };
    if bands.is_single_threaded() || words <= 128 {
        pack_general(0, out.as_mut_slice());
    } else {
        let target_chunks = bands.thread_count().saturating_mul(2).max(1);
        let chunk_words = words.div_ceil(target_chunks).clamp(64, 1024);
        let jobs: Vec<(usize, &mut [u64])> = out
            .chunks_mut(chunk_words)
            .enumerate()
            .map(|(ci, slice)| (ci * chunk_words, slice))
            .collect();
        let _ = bands.run(jobs, |(w0, slice)| pack_general(w0, slice));
    }
    true
}

/// Borrowed `(red_bits, far_non_red_bits)` bitset slices for one origin frame.
type OriginBitMasks<'a> = (Option<&'a [u64]>, Option<&'a [u64]>);

/// Precomputes bitwise `OR` of origin `red_bits` and `far_non_red_bits` over `sub_w0..sub_w0 + sub_len`
/// in sequential L1-hot passes so per-word `any_opp` is `O(1)`:
/// `any_opp = (cur_red_w & pre_fnr_or_w) | (cur_fnr_w & pre_red_or_w)`.
#[inline]
fn fill_pre_red_fnr_or(
    pre_origin_masks: &[OriginBitMasks<'_>],
    sub_w0: usize,
    sub_len: usize,
    need_fnr_or: bool,
    pre_red_or: &mut [u64; PRE_OPP_CHUNK],
    pre_fnr_or: &mut [u64; PRE_OPP_CHUNK],
) {
    pre_red_or[..sub_len].fill(0);
    if need_fnr_or {
        pre_fnr_or[..sub_len].fill(0);
    }
    let mut all_fnr_ones = false;
    for &(o_red, o_fnr) in pre_origin_masks {
        if let Some(rb) = o_red {
            for (dst, &v) in pre_red_or[..sub_len]
                .iter_mut()
                .zip(&rb[sub_w0..sub_w0 + sub_len])
            {
                *dst |= v;
            }
        }
        if need_fnr_or && !all_fnr_ones {
            if let Some(fb) = o_fnr {
                for (dst, &v) in pre_fnr_or[..sub_len]
                    .iter_mut()
                    .zip(&fb[sub_w0..sub_w0 + sub_len])
                {
                    *dst |= v;
                }
            } else if let Some(rb) = o_red {
                for (dst, &v) in pre_fnr_or[..sub_len]
                    .iter_mut()
                    .zip(&rb[sub_w0..sub_w0 + sub_len])
                {
                    *dst |= !v;
                }
            } else {
                pre_fnr_or[..sub_len].fill(u64::MAX);
                all_fnr_ones = true;
            }
        }
    }
}

/// Evaluates `chg_opp` over `chg_chunk` (`w0..w0 + chg_chunk.len()`) for 64-pixel-aligned 8-bit
/// planar `Y'CbCr` frames with 8-pixel chunk `(Y, Cb, Cr)` equality fast-skip and 64-pixel-wide
/// `far_non_red_bits` pre-filtering before any RGB8 math. Also accumulates `per_origin_ub[slot]`
/// and optional per-chunk `16×16` `local_tiles` (`(ty0, Vec<u32>)`) in the same pass.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "hot sparse YCbCr-equality + far_non_red_bits chg_opp kernel fused with tile counting"
)]
fn compute_chg_opp_range_ycbcr8_aligned(
    w0: usize,
    chg_chunk: &mut [u64],
    cur_red_bits: Option<&[u64]>,
    cur_fnr_bits: Option<&[u64]>,
    pre_origin_masks: &[OriginBitMasks<'_>],
    per_origin_ub: &mut [u64],
    local_tiles: Option<(usize, &mut [u32])>,
    safe_y_table: Option<&[u8; 65536]>,
    prev_is_only_origin: bool,
    cur_v: YCbCr8View<'_>,
    prev_v: YCbCr8View<'_>,
    height: usize,
    use_bt709_fifth: bool,
    photometer: &Photometer,
    table_256: &[u32; 256],
    distance: ChromaticityDistance,
) -> u64 {
    let width = cur_v.width;
    let words_per_row = width / 64;
    let tw = width / COARSE_TILE;
    let chroma_width = cur_v.chroma_width;
    let h_shift = cur_v.h_shift;
    let v_shift = cur_v.v_shift;
    let table = cur_v.table;
    let need_fnr_or = cur_red_bits.is_some();
    let fast_raw_diff = cur_fnr_bits.is_some() && h_shift == 1;

    let mut row = w0 / words_per_row;
    let mut col_w = w0 % words_per_row;
    let mut y_row = &cur_v.y[row * width..][..width];
    let mut py_row = &prev_v.y[row * width..][..width];
    let mut crow = (row >> v_shift) * chroma_width;
    let mut blue_row = &cur_v.cb[crow..][..chroma_width];
    let mut red_row = &cur_v.cr[crow..][..chroma_width];
    let mut prev_blue_row = &prev_v.cb[crow..][..chroma_width];
    let mut prev_red_row = &prev_v.cr[crow..][..chroma_width];

    let mut pre_red_or = [0_u64; PRE_OPP_CHUNK];
    let mut pre_fnr_or = [0_u64; PRE_OPP_CHUNK];
    let mut chg_opp_pop = 0_u64;
    let total_len = chg_chunk.len();
    let mut local_tiles = local_tiles;
    let mut sub_off = 0_usize;
    while sub_off < total_len {
        let sub_len = (total_len - sub_off).min(PRE_OPP_CHUNK);
        let sub_w0 = w0 + sub_off;
        let block_need_fnr = need_fnr_or
            && cur_red_bits.is_some_and(|b| b[sub_w0..sub_w0 + sub_len].iter().any(|&v| v != 0));
        fill_pre_red_fnr_or(
            pre_origin_masks,
            sub_w0,
            sub_len,
            block_need_fnr,
            &mut pre_red_or,
            &mut pre_fnr_or,
        );
        let mut block_any_chg = false;
        for (i, chg_slot) in chg_chunk[sub_off..sub_off + sub_len].iter_mut().enumerate() {
            let w_idx = sub_w0 + i;
            let cur_red_w = cur_red_bits.map_or(0, |bits| bits[w_idx]);
            let cur_fnr_w = cur_fnr_bits.map_or(!cur_red_w, |bits| bits[w_idx]);
            let any_opp = (cur_red_w & pre_fnr_or[i]) | (cur_fnr_w & pre_red_or[i]);
            let mut chg_w = 0_u64;
            if any_opp != 0 {
                let x0 = col_w * 64;
                if fast_raw_diff {
                    for chunk in 0..8_usize {
                        let shift = chunk * 8;
                        let sub = (any_opp >> shift) & 0xFF;
                        if sub == 0 {
                            continue;
                        }
                        let x = x0 + shift;
                        let cx = x >> 1;
                        let cy8 = u64::from_ne_bytes(y_row[x..x + 8].try_into().expect("8 cur y"));
                        let py8 =
                            u64::from_ne_bytes(py_row[x..x + 8].try_into().expect("8 prev y"));
                        let cur_blue4 =
                            u32::from_ne_bytes(blue_row[cx..cx + 4].try_into().expect("4 cur cb"));
                        let prev_blue4 = u32::from_ne_bytes(
                            prev_blue_row[cx..cx + 4].try_into().expect("4 prev cb"),
                        );
                        let cur_red4 =
                            u32::from_ne_bytes(red_row[cx..cx + 4].try_into().expect("4 cur cr"));
                        let prev_red4 = u32::from_ne_bytes(
                            prev_red_row[cx..cx + 4].try_into().expect("4 prev cr"),
                        );
                        let c_diff = (cur_blue4 ^ prev_blue4) | (cur_red4 ^ prev_red4);
                        if cy8 == py8 && c_diff == 0 {
                            continue;
                        }
                        let diff_byte = if c_diff == 0 {
                            let y_diff = cy8 ^ py8;
                            let mut b = 0_u8;
                            let bytes = y_diff.to_ne_bytes();
                            for (k, &v) in bytes.iter().enumerate() {
                                b |= u8::from(v != 0) << k;
                            }
                            b
                        } else {
                            let mut b = 0_u8;
                            let y_bytes = (cy8 ^ py8).to_ne_bytes();
                            let c_bytes = c_diff.to_ne_bytes();
                            for (k, &cv) in c_bytes.iter().enumerate() {
                                let ch = u8::from(cv != 0);
                                let p0 = k * 2;
                                b |= (ch | u8::from(y_bytes[p0] != 0)) << p0;
                                b |= (ch | u8::from(y_bytes[p0 + 1] != 0)) << (p0 + 1);
                            }
                            b
                        };
                        chg_w |= (sub & u64::from(diff_byte)) << shift;
                    }
                } else {
                    for chunk in 0..8_usize {
                        let shift = chunk * 8;
                        let mut sub = (any_opp >> shift) & 0xFF;
                        if sub == 0 {
                            continue;
                        }
                        let x = x0 + shift;
                        let cy8 = u64::from_ne_bytes(y_row[x..x + 8].try_into().expect("8 cur y"));
                        let py8 =
                            u64::from_ne_bytes(py_row[x..x + 8].try_into().expect("8 prev y"));
                        if cy8 == py8 {
                            let chroma_eq = match h_shift {
                                1 => {
                                    let cx = x >> 1;
                                    let cur_blue4 = u32::from_ne_bytes(
                                        blue_row[cx..cx + 4].try_into().expect("4 cur cb"),
                                    );
                                    let prev_blue4 = u32::from_ne_bytes(
                                        prev_blue_row[cx..cx + 4].try_into().expect("4 prev cb"),
                                    );
                                    let cur_red4 = u32::from_ne_bytes(
                                        red_row[cx..cx + 4].try_into().expect("4 cur cr"),
                                    );
                                    let prev_red4 = u32::from_ne_bytes(
                                        prev_red_row[cx..cx + 4].try_into().expect("4 prev cr"),
                                    );
                                    ((cur_blue4 ^ prev_blue4) | (cur_red4 ^ prev_red4)) == 0
                                }
                                0 => {
                                    let cur_blue8 = u64::from_ne_bytes(
                                        blue_row[x..x + 8].try_into().expect("8 cur cb"),
                                    );
                                    let prev_blue8 = u64::from_ne_bytes(
                                        prev_blue_row[x..x + 8].try_into().expect("8 prev cb"),
                                    );
                                    let cur_red8 = u64::from_ne_bytes(
                                        red_row[x..x + 8].try_into().expect("8 cur cr"),
                                    );
                                    let prev_red8 = u64::from_ne_bytes(
                                        prev_red_row[x..x + 8].try_into().expect("8 prev cr"),
                                    );
                                    ((cur_blue8 ^ prev_blue8) | (cur_red8 ^ prev_red8)) == 0
                                }
                                2 => {
                                    let cx = x >> 2;
                                    let cur_blue2 = u16::from_ne_bytes(
                                        blue_row[cx..cx + 2].try_into().expect("2 cur cb"),
                                    );
                                    let prev_blue2 = u16::from_ne_bytes(
                                        prev_blue_row[cx..cx + 2].try_into().expect("2 prev cb"),
                                    );
                                    let cur_red2 = u16::from_ne_bytes(
                                        red_row[cx..cx + 2].try_into().expect("2 cur cr"),
                                    );
                                    let prev_red2 = u16::from_ne_bytes(
                                        prev_red_row[cx..cx + 2].try_into().expect("2 prev cr"),
                                    );
                                    ((cur_blue2 ^ prev_blue2) | (cur_red2 ^ prev_red2)) == 0
                                }
                                _ => false,
                            };
                            if chroma_eq {
                                continue;
                            }
                        }
                        while sub != 0 {
                            let local_b = sub.trailing_zeros() as usize;
                            sub &= sub - 1;
                            let bit = shift + local_b;
                            let is_red_d = ((cur_red_w >> bit) & 1) != 0;
                            let px = x + local_b;
                            let cy = y_row[px];
                            let cx = px >> h_shift;
                            let cur_blue = blue_row[cx];
                            let cur_red = red_row[cx];
                            if !is_red_d
                                && cur_fnr_bits.is_none()
                                && let Some(safe_y) = safe_y_table
                                && cy < safe_y[(usize::from(cur_blue) << 8) | usize::from(cur_red)]
                            {
                                continue;
                            }
                            let py = py_row[px];
                            let prev_blue = prev_blue_row[cx];
                            let prev_red = prev_red_row[cx];
                            if cy == py && cur_blue == prev_blue && cur_red == prev_red {
                                continue;
                            }
                            if prev_is_only_origin
                                && is_red_d
                                && let Some(safe_y) = safe_y_table
                                && py
                                    < safe_y[(usize::from(prev_blue) << 8) | usize::from(prev_red)]
                            {
                                continue;
                            }
                            let cur_rgb = if cur_blue == prev_blue && cur_red == prev_red {
                                let off = table.chroma_offsets(cur_blue, cur_red);
                                let crgb = SparseTable8::add_luma8(cy, off);
                                let prgb = SparseTable8::add_luma8(py, off);
                                if crgb == prgb {
                                    continue;
                                }
                                crgb
                            } else {
                                let crgb = table.ycbcr_to_rgb8(cy, cur_blue, cur_red);
                                let prgb = table.ycbcr_to_rgb8(py, prev_blue, prev_red);
                                if crgb == prgb {
                                    continue;
                                }
                                crgb
                            };
                            if !is_red_d
                                && (safe_y_table.is_none() || cy == u8::MAX)
                                && (is_zero_light_rgb8(cur_rgb, table_256)
                                    || (use_bt709_fifth
                                        && cur_rgb[0] > cur_rgb[1]
                                        && cur_rgb[0] > cur_rgb[2]
                                        && red::within_fifth_of_saturated_red_8(
                                            photometer, table_256, distance, cur_rgb,
                                        )))
                            {
                                continue;
                            }
                            chg_w |= 1_u64 << bit;
                        }
                    }
                }
            }
            *chg_slot = chg_w;
            if chg_w != 0 {
                block_any_chg = true;
                if let Some((ty0, ref mut tc)) = local_tiles {
                    let ty_off = ((row >> 4) - ty0) * tw + (col_w << 2);
                    let c0 = (chg_w & 0xFFFF).count_ones();
                    let c1 = ((chg_w >> 16) & 0xFFFF).count_ones();
                    let c2 = ((chg_w >> 32) & 0xFFFF).count_ones();
                    let c3 = (chg_w >> 48).count_ones();
                    tc[ty_off] += c0;
                    tc[ty_off + 1] += c1;
                    tc[ty_off + 2] += c2;
                    tc[ty_off + 3] += c3;
                    chg_opp_pop += u64::from(c0 + c1 + c2 + c3);
                } else {
                    chg_opp_pop += u64::from(chg_w.count_ones());
                }
            }

            col_w += 1;
            if col_w == words_per_row {
                col_w = 0;
                row += 1;
                if row < height {
                    y_row = &cur_v.y[row * width..][..width];
                    py_row = &prev_v.y[row * width..][..width];
                    crow = (row >> v_shift) * chroma_width;
                    blue_row = &cur_v.cb[crow..][..chroma_width];
                    red_row = &cur_v.cr[crow..][..chroma_width];
                    prev_blue_row = &prev_v.cb[crow..][..chroma_width];
                    prev_red_row = &prev_v.cr[crow..][..chroma_width];
                }
            }
        }
        if block_any_chg && !per_origin_ub.is_empty() {
            let block_chg = &chg_chunk[sub_off..sub_off + sub_len];
            for (slot, &(o_red, o_fnr)) in pre_origin_masks.iter().enumerate() {
                let mut sum = 0_u64;
                if block_need_fnr {
                    for (i, &chg_w) in block_chg.iter().enumerate() {
                        if chg_w != 0 {
                            let w_idx = sub_w0 + i;
                            let cur_red_w = cur_red_bits.map_or(0, |bits| bits[w_idx]);
                            let cur_fnr_w = cur_fnr_bits.map_or(!cur_red_w, |bits| bits[w_idx]);
                            let o_red_w = o_red.map_or(0, |bits| bits[w_idx]);
                            let o_fnr_w = if cur_red_w != 0 {
                                o_fnr.map_or(!o_red_w, |bits| bits[w_idx])
                            } else {
                                0
                            };
                            let opp_o = (cur_red_w & o_fnr_w) | (cur_fnr_w & o_red_w);
                            sum += u64::from((chg_w & opp_o).count_ones());
                        }
                    }
                } else if let Some(o_red_slice) = o_red {
                    for (i, &chg_w) in block_chg.iter().enumerate() {
                        if chg_w != 0 {
                            let w_idx = sub_w0 + i;
                            let cur_fnr_w = cur_fnr_bits.map_or(u64::MAX, |bits| bits[w_idx]);
                            sum += u64::from((chg_w & cur_fnr_w & o_red_slice[w_idx]).count_ones());
                        }
                    }
                }
                per_origin_ub[slot] += sum;
            }
        }
        sub_off += sub_len;
    }
    chg_opp_pop
}

/// Evaluates `chg_opp` over `chg_chunk` (`w0..w0 + chg_chunk.len()`) for arbitrary widths and
/// any `PixelSource` pair (`YCbCr8`, `YCbCr16`, or fallback `SoaRgb`).
/// Also accumulates `per_origin_ub[slot]` for each non-zero `chg_w` when `per_origin_ub` is non-empty.
#[expect(
    clippy::too_many_arguments,
    reason = "general sparse chg_opp kernel shared across odd widths, 16-bit planar YCbCr, and fallback SoA RGB8"
)]
fn compute_chg_opp_range_general(
    w0: usize,
    chg_chunk: &mut [u64],
    cur_red_bits: Option<&[u64]>,
    cur_fnr_bits: Option<&[u64]>,
    pre_origin_masks: &[OriginBitMasks<'_>],
    per_origin_ub: &mut [u64],
    cur_src: PixelSource<'_>,
    prev_src: PixelSource<'_>,
    width: usize,
    use_bt709_fifth: bool,
    photometer: &Photometer,
    table_256: &[u32; 256],
    distance: ChromaticityDistance,
) -> u64 {
    let need_fnr_or = cur_red_bits.is_some();
    let mut pre_red_or = [0_u64; PRE_OPP_CHUNK];
    let mut pre_fnr_or = [0_u64; PRE_OPP_CHUNK];
    let mut chg_opp_pop = 0_u64;
    let total_len = chg_chunk.len();
    let mut word_row = (w0 * 64) / width;
    let mut word_col = (w0 * 64) % width;
    let mut sub_off = 0_usize;
    while sub_off < total_len {
        let sub_len = (total_len - sub_off).min(PRE_OPP_CHUNK);
        let sub_w0 = w0 + sub_off;
        let block_need_fnr = need_fnr_or
            && cur_red_bits.is_some_and(|b| b[sub_w0..sub_w0 + sub_len].iter().any(|&v| v != 0));
        fill_pre_red_fnr_or(
            pre_origin_masks,
            sub_w0,
            sub_len,
            block_need_fnr,
            &mut pre_red_or,
            &mut pre_fnr_or,
        );
        for (i, chg_slot) in chg_chunk[sub_off..sub_off + sub_len].iter_mut().enumerate() {
            let w_idx = sub_w0 + i;
            let cur_red_w = cur_red_bits.map_or(0, |bits| bits[w_idx]);
            let cur_fnr_w = cur_fnr_bits.map_or(!cur_red_w, |bits| bits[w_idx]);
            let any_opp = (cur_red_w & pre_fnr_or[i]) | (cur_fnr_w & pre_red_or[i]);
            let mut chg_w = 0_u64;
            if any_opp != 0 {
                let base = w_idx * 64;
                let mut row = word_row;
                let mut col = word_col;
                let mut prev_bit = 0_usize;
                let mut m = any_opp;
                while m != 0 {
                    let bit = m.trailing_zeros() as usize;
                    m &= m - 1;
                    col += bit - prev_bit;
                    prev_bit = bit;
                    while col >= width {
                        col -= width;
                        row += 1;
                    }
                    let i_px = base + bit;
                    let Some(cur_rgb) = cur_src.rgb8_if_changed(prev_src, i_px, row, col) else {
                        continue;
                    };
                    let is_red_d = ((cur_red_w >> bit) & 1) != 0;
                    if !is_red_d
                        && (is_zero_light_rgb8(cur_rgb, table_256)
                            || (use_bt709_fifth
                                && cur_rgb[0] > cur_rgb[1]
                                && cur_rgb[0] > cur_rgb[2]
                                && red::within_fifth_of_saturated_red_8(
                                    photometer, table_256, distance, cur_rgb,
                                )))
                    {
                        continue;
                    }
                    chg_w |= 1_u64 << bit;
                }
            }
            *chg_slot = chg_w;
            if chg_w != 0 {
                chg_opp_pop += u64::from(chg_w.count_ones());
                if !per_origin_ub.is_empty() {
                    for (slot, &(o_red, o_fnr)) in pre_origin_masks.iter().enumerate() {
                        let o_red_w = o_red.map_or(0, |bits| bits[w_idx]);
                        let o_fnr_w = o_fnr.map_or(!o_red_w, |bits| bits[w_idx]);
                        let opp_o = (cur_red_w & o_fnr_w) | (cur_fnr_w & o_red_w);
                        per_origin_ub[slot] += u64::from((chg_w & opp_o).count_ones());
                    }
                }
            }
            word_col += 64;
            while word_col >= width {
                word_col -= width;
                word_row += 1;
            }
        }
        sub_off += sub_len;
    }
    chg_opp_pop
}

/// Converts a frame into full-frame `SoA` 8-bit RGB planes (without building red/fnr/changed masks).
fn extract_rgb8_only(
    frame: &Frame,
    frame_size: FrameSize,
    r_out: &mut Vec<u8>,
    g_out: &mut Vec<u8>,
    b_out: &mut Vec<u8>,
    bands: &Bands,
) {
    let width = frame_size.width;
    let height = frame_size.height;
    let pixels = width * height;
    r_out.resize(pixels, 0);
    g_out.resize(pixels, 0);
    b_out.resize(pixels, 0);
    let num_bands = height.div_ceil(BAND_ROWS);
    if bands.is_single_threaded() {
        for b in 0..num_bands {
            let first_row = b * BAND_ROWS;
            let rows = BAND_ROWS.min(height - first_row);
            let start = first_row * width;
            let end = start + rows * width;
            crate::conversion::rgb_band_into_8_soa(
                frame,
                first_row,
                &mut r_out[start..end],
                &mut g_out[start..end],
                &mut b_out[start..end],
            );
        }
        return;
    }
    let mut band_jobs = Vec::with_capacity(num_bands);
    let mut r_rest = r_out.as_mut_slice();
    let mut g_rest = g_out.as_mut_slice();
    let mut b_rest = b_out.as_mut_slice();
    for b in 0..num_bands {
        let first_row = b * BAND_ROWS;
        let rows = BAND_ROWS.min(height - first_row);
        let len = rows * width;
        let (rs, rr) = r_rest.split_at_mut(len);
        let (gs, gr) = g_rest.split_at_mut(len);
        let (bs, br) = b_rest.split_at_mut(len);
        r_rest = rr;
        g_rest = gr;
        b_rest = br;
        band_jobs.push((first_row, rs, gs, bs));
    }
    bands.run(band_jobs, |(first_row, rs, gs, bs)| {
        crate::conversion::rgb_band_into_8_soa(frame, first_row, rs, gs, bs);
    });
}

/// Converts a frame into full-frame `SoA` 8-bit RGB planes plus its exact 1-bit saturated-red
/// bitmask (`red_bits_out`) when Pass-1 `ExactRedBits` was omitted or already released.
/// Returns `(red_popcount, min_w, max_w)`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "fuses RGB8 extraction with 1-bit saturated-red packing without evaluating within_fifth"
)]
fn extract_rgb8_and_red_bits_only(
    frame: &Frame,
    frame_size: FrameSize,
    table_256: &[u32; 256],
    r_out: &mut Vec<u8>,
    g_out: &mut Vec<u8>,
    b_out: &mut Vec<u8>,
    red_bits_out: &mut Vec<u64>,
    bands: &Bands,
) -> (u64, usize, usize) {
    let width = frame_size.width;
    let height = frame_size.height;
    let pixels = width * height;
    let words = pixels.div_ceil(64);
    r_out.resize(pixels, 0);
    g_out.resize(pixels, 0);
    b_out.resize(pixels, 0);
    red_bits_out.resize(words, 0);
    let max_gb = red::compute_max_gb_for_red(table_256);

    let pack_band = |rs: &[u8],
                     gs: &[u8],
                     bs: &[u8],
                     band_w0: usize,
                     red_chunk: &mut [u64]|
     -> (u64, usize, usize) {
        let len = rs.len();
        let mut pop = 0_u64;
        let mut min_w = usize::MAX;
        let mut max_w = 0_usize;
        for (off, dst) in red_chunk.iter_mut().enumerate() {
            let base = off * 64;
            let bit_len = (len - base).min(64);
            let mut red_w = 0_u64;
            for bit in 0..bit_len {
                let idx = base + bit;
                let rv = rs[idx];
                let gv = gs[idx];
                let bv = bs[idx];
                if gv <= max_gb && bv <= max_gb && rv > gv && rv > bv {
                    let tr = u64::from(table_256[usize::from(rv)]);
                    let tgb = u64::from(table_256[usize::from(gv)])
                        + u64::from(table_256[usize::from(bv)]);
                    if tr > 0 && tr >= (tgb << 2) {
                        red_w |= 1_u64 << bit;
                    }
                }
            }
            *dst = red_w;
            if red_w != 0 {
                let w = band_w0 + off;
                min_w = min_w.min(w);
                max_w = max_w.max(w + 1);
                pop += u64::from(red_w.count_ones());
            }
        }
        (pop, min_w, max_w)
    };

    if (BAND_ROWS * width).is_multiple_of(64) {
        let num_bands = height.div_ceil(BAND_ROWS);
        if bands.is_single_threaded() {
            let mut total_pop = 0_u64;
            let mut min_w = usize::MAX;
            let mut max_w = 0_usize;
            for b in 0..num_bands {
                let first_row = b * BAND_ROWS;
                let rows = BAND_ROWS.min(height - first_row);
                let start = first_row * width;
                let len = rows * width;
                let end = start + len;
                crate::conversion::rgb_band_into_8_soa(
                    frame,
                    first_row,
                    &mut r_out[start..end],
                    &mut g_out[start..end],
                    &mut b_out[start..end],
                );
                let band_w0 = start / 64;
                let band_wlen = len.div_ceil(64);
                let (pop, lmin, lmax) = pack_band(
                    &r_out[start..end],
                    &g_out[start..end],
                    &b_out[start..end],
                    band_w0,
                    &mut red_bits_out[band_w0..band_w0 + band_wlen],
                );
                total_pop += pop;
                min_w = min_w.min(lmin);
                max_w = max_w.max(lmax);
            }
            if min_w >= max_w {
                return (0, 0, 0);
            }
            return (total_pop, min_w, max_w);
        }
        let mut band_jobs = Vec::with_capacity(num_bands);
        let mut r_rest = r_out.as_mut_slice();
        let mut g_rest = g_out.as_mut_slice();
        let mut b_rest = b_out.as_mut_slice();
        let mut red_rest = red_bits_out.as_mut_slice();
        for b in 0..num_bands {
            let first_row = b * BAND_ROWS;
            let rows = BAND_ROWS.min(height - first_row);
            let len = rows * width;
            let band_w0 = (first_row * width) / 64;
            let band_wlen = len.div_ceil(64);
            let (rs, rr) = r_rest.split_at_mut(len);
            let (gs, gr) = g_rest.split_at_mut(len);
            let (bs, br) = b_rest.split_at_mut(len);
            let (red_chunk, red_tail) = red_rest.split_at_mut(band_wlen);
            r_rest = rr;
            g_rest = gr;
            b_rest = br;
            red_rest = red_tail;
            band_jobs.push((first_row, band_w0, rs, gs, bs, red_chunk));
        }
        let parts = bands.run(band_jobs, |(first_row, band_w0, rs, gs, bs, red_chunk)| {
            crate::conversion::rgb_band_into_8_soa(frame, first_row, rs, gs, bs);
            pack_band(rs, gs, bs, band_w0, red_chunk)
        });
        let mut total_pop = 0_u64;
        let mut min_w = usize::MAX;
        let mut max_w = 0_usize;
        for (pop, lmin, lmax) in parts {
            total_pop += pop;
            min_w = min_w.min(lmin);
            max_w = max_w.max(lmax);
        }
        if min_w >= max_w {
            return (0, 0, 0);
        }
        return (total_pop, min_w, max_w);
    }

    extract_rgb8_only(frame, frame_size, r_out, g_out, b_out, bands);
    let (pop, min_w, max_w) = pack_band(
        r_out.as_slice(),
        g_out.as_slice(),
        b_out.as_slice(),
        0,
        red_bits_out.as_mut_slice(),
    );
    if min_w >= max_w {
        (0, 0, 0)
    } else {
        (pop, min_w, max_w)
    }
}

#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "tracks independent cached state flags for each frame in the Level 1 ring"
)]
struct CertFrame {
    number: FrameNumber,
    /// Retained raw frame for zero-allocation sparse `Y'CbCr -> RGB8` pixel lookup (or fallback
    /// full-frame RGB8 extraction on non-YCbCr formats) while resident in `Level1Certifier::ring`.
    raw_frame: Option<Arc<Frame>>,
    /// Whether `r`, `g`, `b` contain valid full-frame RGB8 planes for `number`.
    has_rgb: bool,
    /// Whether this frame has already been counted in `Level1Certifier::rgb_extracted_frames`.
    #[cfg(test)]
    pixels_accessed: bool,
    r: Vec<u8>,
    g: Vec<u8>,
    b: Vec<u8>,
    /// Exact 1-bit saturated-red bitmask (`len == words` whenever `any_red == true`), zero outside
    /// `[red_min_w..red_max_w]`.
    red_bits: Vec<u64>,
    red_min_w: usize,
    red_max_w: usize,
    red_popcount: u64,
    any_red: bool,
    /// Lazily packed 1-bit bitmask of non-saturated-red pixels NOT proven safe (dark or within
    /// 1/5 of saturated red) under `safe_y_table` (`len == words` whenever `has_far_non_red`).
    far_non_red_bits: Vec<u64>,
    has_far_non_red: bool,
    /// Lazily populated per-`16×16`-tile exact conservative BT.709 CIE 1976 `(u', v')` bounding
    /// boxes (`[u_min, u_max, v_min, v_max]` scaled by `256`), tracked independently for red and
    /// non-red classes by `tile_red_uv_valid` and `tile_nonred_uv_valid`.
    tile_red_uv: Vec<[u8; 4]>,
    tile_nonred_uv: Vec<[u8; 4]>,
    tile_red_uv_valid: Vec<u64>,
    tile_nonred_uv_valid: Vec<u64>,
    /// Bitmask of deferred cohort slots whose `qual_origins` were evaluated when this frame was
    /// pushed (used by `can_continue` to verify prefix completeness across online batches).
    computed_cohort_mask: u64,
    /// Cached `chg_opp` / refined `far_any` bitmask for frames with non-empty `qual_origins`
    /// (used by 64-wide bit-sliced DP pre-filter in `certify_restricted_dp`), zero outside
    /// `[chg_min_w..chg_max_w]`.
    chg_opp_bits: Vec<u64>,
    chg_min_w: usize,
    chg_max_w: usize,
    has_chg_opp: bool,
    /// Per deferred cohort slot: origin frame numbers `o >= max(first, window_from(number))`
    /// where `E_bound_by_origin(number, o) > limit`.
    qual_origins: Vec<Vec<FrameNumber>>,
}

impl CertFrame {
    #[inline]
    fn recycle_reset(&mut self) {
        self.raw_frame = None;
        self.has_rgb = false;
        #[cfg(test)]
        {
            self.pixels_accessed = false;
        }
        if self.red_min_w < self.red_max_w && self.red_max_w <= self.red_bits.len() {
            self.red_bits[self.red_min_w..self.red_max_w].fill(0);
        }
        self.red_min_w = 0;
        self.red_max_w = 0;
        self.red_popcount = 0;
        self.any_red = false;
        self.has_far_non_red = false;
        self.tile_red_uv_valid.fill(0);
        self.tile_nonred_uv_valid.fill(0);
        self.computed_cohort_mask = 0;
        if self.has_chg_opp
            && self.chg_min_w < self.chg_max_w
            && self.chg_max_w <= self.chg_opp_bits.len()
        {
            self.chg_opp_bits[self.chg_min_w..self.chg_max_w].fill(0);
        }
        self.chg_min_w = 0;
        self.chg_max_w = 0;
        self.has_chg_opp = false;
        for qo in &mut self.qual_origins {
            qo.clear();
        }
    }

    /// Ensures `16×16` split UV arrays are sized for `frame_size`. Returns `true` iff this frame
    /// supports sparse `YCbCr8` tile-UV computation.
    fn prepare_uv_tile_storage(&mut self, frame_size: FrameSize) -> bool {
        if !frame_size.width.is_multiple_of(64)
            || !matches!(self.try_pixel_source(), Some(PixelSource::YCbCr8(_)))
        {
            return false;
        }
        let tw = frame_size.width / COARSE_TILE;
        let th = frame_size.height.div_ceil(COARSE_TILE);
        let tiles = tw * th;
        let valid_words = tiles.div_ceil(64);
        if self.tile_red_uv_valid.len() != valid_words {
            self.tile_red_uv_valid.resize(valid_words, 0);
            self.tile_nonred_uv_valid.resize(valid_words, 0);
            self.tile_red_uv.resize(tiles, EMPTY_UV_BOX);
            self.tile_nonred_uv.resize(tiles, EMPTY_UV_BOX);
        }
        true
    }

    #[inline]
    fn ensure_far_non_red(
        &mut self,
        frame_size: FrameSize,
        expected_matrix: Matrix,
        expected_range: Range,
        safe_tbl: &SafeNonRedTable,
        bands: &Bands,
    ) {
        if self.has_far_non_red {
            return;
        }
        let Some(frame) = self.raw_frame.as_deref() else {
            return;
        };
        let fmt = frame.format();
        if fmt.bit_depth.bits() != 8
            || fmt.colour.matrix != expected_matrix
            || fmt.colour.range != expected_range
        {
            return;
        }
        let red_opt = self.any_red.then_some(self.red_bits.as_slice());
        if pack_far_non_red_bits_ycbcr8(
            frame,
            frame_size,
            safe_tbl,
            red_opt,
            &mut self.far_non_red_bits,
            bands,
        ) {
            self.has_far_non_red = true;
        }
    }

    #[inline]
    fn ensure_rgb(&mut self, frame_size: FrameSize, bands: &Bands) -> bool {
        if self.has_rgb {
            return false;
        }
        let frame = self
            .raw_frame
            .take()
            .expect("CertFrame without RGB8 must retain raw_frame");
        extract_rgb8_only(
            &frame,
            frame_size,
            &mut self.r,
            &mut self.g,
            &mut self.b,
            bands,
        );
        self.has_rgb = true;
        true
    }

    /// Ensures pixel access is ready for this frame: a zero-cost no-op for 8-bit weighted planar
    /// `Y'CbCr` frames (read sparsely directly from `raw_frame`), falling back to parallel
    /// `extract_rgb8_only` for `PackedRgb` / unusual matrices.
    #[inline]
    fn ensure_pixel_source(&mut self, frame_size: FrameSize, bands: &Bands) -> bool {
        if self.has_rgb {
            return false;
        }
        if self
            .raw_frame
            .as_deref()
            .is_some_and(frame_supports_sparse_ycbcr)
        {
            return false;
        }
        self.ensure_rgb(frame_size, bands)
    }

    #[inline]
    fn try_pixel_source(&self) -> Option<PixelSource<'_>> {
        if self.has_rgb {
            return Some(PixelSource::SoaRgb {
                r: self.r.as_slice(),
                g: self.g.as_slice(),
                b: self.b.as_slice(),
            });
        }
        let frame = self.raw_frame.as_deref()?;
        let format = frame.format();
        if format.bit_depth.bits() != 8 {
            return None;
        }
        let table = SparseTable8::for_matrix_range(format.colour.matrix, format.colour.range)?;
        let width = frame.width();
        let height = frame.height();
        match frame.pixels() {
            Pixels::PlanarYCbCr8 {
                subsampling,
                y,
                cb,
                cr,
            } => {
                let (chroma_width, _) = subsampling.chroma_size(width, height);
                Some(PixelSource::YCbCr8(YCbCr8View {
                    width,
                    chroma_width,
                    h_shift: subsampling.horizontal_shift(),
                    v_shift: subsampling.vertical_shift(),
                    table,
                    y,
                    cb,
                    cr,
                }))
            }
            Pixels::PlanarYCbCr {
                subsampling,
                y,
                cb,
                cr,
            } => {
                let (chroma_width, _) = subsampling.chroma_size(width, height);
                Some(PixelSource::YCbCr16(YCbCr16View {
                    chroma_width,
                    h_shift: subsampling.horizontal_shift(),
                    v_shift: subsampling.vertical_shift(),
                    table,
                    y,
                    cb,
                    cr,
                }))
            }
            Pixels::PackedRgb(_) => None,
        }
    }
}

/// Per-cohort spatial threshold metadata held by [`Level1Certifier`].
#[derive(Clone, Copy, Debug)]
struct CertCohortSpec {
    limit: crate::rule_set::AreaLimit,
    window: Window,
    admission: red_cohorts::CohortAdmission,
    is_windowed: bool,
    max_ok: Option<u64>,
    pigeonhole_bound: u64,
}

impl CertCohortSpec {
    #[inline]
    fn exceeds_count(self, count: u64) -> bool {
        self.limit.is_exceeded(count, self.window.field_pixels())
    }
}

/// Streaming sliding-window Level 1 certifier implementing Theorem 2C with lazy RGB8 extraction
/// gated by Pass-1 `bit_max_qual_origin`, Pass-1 `ExactRedBits` reuse, sparse chromaticity,
/// and exact `16×16` `CoarseTiles` / `Integral` spatial bounds for `Region::Window` cohorts.
#[derive(Debug)]
struct Level1Certifier {
    first: FrameNumber,
    next_expected: FrameNumber,
    checks: Vec<CandidateCheck>,
    check_cursor: usize,
    frame_size: FrameSize,
    cohorts: Vec<CertCohortSpec>,
    photometer: Arc<Photometer>,
    table_256: [u32; 256],
    uvd_lut: Option<Box<Bt709UvdLut>>,
    distance: ChromaticityDistance,
    ring: VecDeque<CertFrame>,
    spares: Vec<CertFrame>,
    union_red_bits: Vec<u64>,
    scratch_chg_opp: Vec<u64>,
    scratch_far_any: Vec<u64>,
    scratch_cand_k: Vec<u64>,
    scratch_over_bits: Vec<u64>,
    scratch_nz_entries: Vec<(u32, u32, u64)>,
    scratch_tile_counts: Vec<u32>,
    scratch_integral: Integral,
    scratch_coarse_adm: AdmissionScratch,
    scratch_rise_cover: Vec<u64>,
    cached_min_red_cr: Option<(Matrix, Range, u8)>,
    cached_safe_non_red: Option<(Matrix, Range, Arc<SafeNonRedTable>)>,
    #[cfg(test)]
    pushed_frames: u64,
    #[cfg(test)]
    rgb_extracted_frames: u64,
    #[cfg(test)]
    chrom_frames: u64,
    max_uncertified: FrameNumber,
    failed_checks: Vec<CandidateCheck>,
}

impl Level1Certifier {
    fn new(
        first: FrameNumber,
        checks: &[CandidateCheck],
        frame_size: FrameSize,
        cohorts: &[DeferredCohort],
        photometer: Arc<Photometer>,
        table_256: &[u32; 256],
        distance: ChromaticityDistance,
    ) -> Self {
        let specs: Vec<CertCohortSpec> = cohorts
            .iter()
            .map(|c| WorkerCohortMeta::from_deferred(c).to_cert_spec())
            .collect();
        Self::new_from_specs(
            first, checks, frame_size, specs, photometer, table_256, distance,
        )
    }

    fn new_from_specs(
        first: FrameNumber,
        checks: &[CandidateCheck],
        frame_size: FrameSize,
        specs: Vec<CertCohortSpec>,
        photometer: Arc<Photometer>,
        table_256: &[u32; 256],
        distance: ChromaticityDistance,
    ) -> Self {
        let mut sorted_checks = checks.to_vec();
        sorted_checks.sort_by_key(|c| (c.number, c.cohort_slot));
        let uvd_lut = (photometer.primaries() == crate::colour::Primaries::Bt709
            && distance.numerator == 1
            && distance.denominator == 5
            && table_256[255] < (1_u32 << 24))
            .then(|| Box::new(Bt709UvdLut::from_table(table_256)));
        Self {
            first,
            next_expected: first,
            checks: sorted_checks,
            check_cursor: 0,
            frame_size,
            cohorts: specs,
            photometer,
            table_256: *table_256,
            uvd_lut,
            distance,
            ring: VecDeque::new(),
            spares: Vec::new(),
            union_red_bits: Vec::new(),
            scratch_chg_opp: Vec::new(),
            scratch_far_any: Vec::new(),
            scratch_cand_k: Vec::new(),
            scratch_over_bits: Vec::new(),
            scratch_nz_entries: Vec::new(),
            scratch_tile_counts: Vec::new(),
            scratch_integral: Integral::default(),
            scratch_coarse_adm: AdmissionScratch::default(),
            scratch_rise_cover: Vec::new(),
            cached_min_red_cr: None,
            cached_safe_non_red: None,
            #[cfg(test)]
            pushed_frames: 0,
            #[cfg(test)]
            rgb_extracted_frames: 0,
            #[cfg(test)]
            chrom_frames: 0,
            max_uncertified: 0,
            failed_checks: Vec::new(),
        }
    }

    #[inline]
    fn min_red_cr_for(&mut self, matrix: Matrix, range: Range, table: &SparseTable8) -> u8 {
        if let Some((cached_matrix, cached_range, cached_cr)) = self.cached_min_red_cr
            && cached_matrix == matrix
            && cached_range == range
        {
            return cached_cr;
        }
        let cr = compute_min_red_cr(table, &self.table_256);
        self.cached_min_red_cr = Some((matrix, range, cr));
        cr
    }

    #[inline]
    fn safe_non_red_table_for(
        cached: &mut Option<(Matrix, Range, Arc<SafeNonRedTable>)>,
        table_256: &[u32; 256],
        matrix: Matrix,
        range: Range,
        table: &SparseTable8,
    ) -> Arc<SafeNonRedTable> {
        if let Some((cached_matrix, cached_range, cached_arc)) = cached.as_ref()
            && *cached_matrix == matrix
            && *cached_range == range
        {
            return Arc::clone(cached_arc);
        }
        let arc: Arc<SafeNonRedTable> = Arc::new(compute_safe_non_red_y_table(table, table_256));
        *cached = Some((matrix, range, Arc::clone(&arc)));
        arc
    }

    /// Replaces the pending candidate checks for a contiguous continuation of this certifier.
    fn set_checks(&mut self, checks: &[CandidateCheck]) {
        self.checks.clear();
        self.checks.extend_from_slice(checks);
        self.checks.sort_by_key(|c| (c.number, c.cohort_slot));
        self.check_cursor = 0;
        self.failed_checks.clear();
    }

    /// Releases all `Arc<Frame>`s currently pinned in `self.ring`, moving frames to `self.spares`.
    fn clear_ring(&mut self) {
        while let Some(mut old) = self.ring.pop_front() {
            old.recycle_reset();
            self.spares.push(old);
        }
    }

    /// Resets this certifier to start a new non-contiguous stretch at `first`, recycling all
    /// `CertFrame` buffers into `self.spares` to avoid heap reallocation.
    fn reset_for_stretch(&mut self, first: FrameNumber, checks: &[CandidateCheck]) {
        self.clear_ring();
        self.first = first;
        self.next_expected = first;
        self.max_uncertified = 0;
        self.set_checks(checks);
    }

    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        clippy::large_stack_arrays,
        reason = "reuses Pass-1 red masks, runs parallel sparse YCbCr-equality-gated filtering and chromaticity with L1d-resident candidate buffers, and certifies candidates"
    )]
    fn push_frame(
        &mut self,
        number: FrameNumber,
        w_from: FrameNumber,
        frame: FrameInput<'_>,
        pass1_red: Pass1RedBitsRef<'_>,
        max_bit_qual_origin: FrameNumber,
        bands: &Bands,
    ) {
        debug_assert_eq!(number, self.next_expected);
        self.next_expected += 1;
        #[cfg(test)]
        {
            self.pushed_frames += 1;
        }
        let width = self.frame_size.width;
        let height = self.frame_size.height;
        let pixels = width * height;
        let words = pixels.div_ceil(64);
        let num_cohorts = self.cohorts.len();

        let mut cur = self.spares.pop().unwrap_or_else(|| CertFrame {
            number,
            raw_frame: None,
            has_rgb: false,
            #[cfg(test)]
            pixels_accessed: false,
            r: Vec::new(),
            g: Vec::new(),
            b: Vec::new(),
            red_bits: Vec::new(),
            red_min_w: 0,
            red_max_w: 0,
            red_popcount: 0,
            any_red: false,
            far_non_red_bits: Vec::new(),
            has_far_non_red: false,
            tile_red_uv: Vec::new(),
            tile_nonred_uv: Vec::new(),
            tile_red_uv_valid: Vec::new(),
            tile_nonred_uv_valid: Vec::new(),
            computed_cohort_mask: 0,
            chg_opp_bits: Vec::new(),
            chg_min_w: 0,
            chg_max_w: 0,
            has_chg_opp: false,
            qual_origins: vec![Vec::new(); num_cohorts],
        });
        cur.number = number;
        cur.raw_frame = None;
        cur.has_rgb = false;
        #[cfg(test)]
        {
            cur.pixels_accessed = false;
        }
        cur.red_min_w = 0;
        cur.red_max_w = 0;
        cur.red_popcount = 0;
        cur.any_red = false;
        cur.has_far_non_red = false;
        cur.tile_red_uv_valid.fill(0);
        cur.tile_nonred_uv_valid.fill(0);
        cur.computed_cohort_mask = 0;
        cur.chg_min_w = 0;
        cur.chg_max_w = 0;
        cur.has_chg_opp = false;
        for qo in &mut cur.qual_origins {
            qo.clear();
        }

        // Populate `cur.red_bits` from Pass-1 `ExactRedBits` whenever available; retain `raw_frame`
        // for zero-allocation sparse `Y'CbCr -> RGB8` pixel lookup (with parallel full-frame RGB8
        // fallback only for non-YCbCr / `Borrowed` / `Unknown` inputs).
        match (pass1_red, frame) {
            (Pass1RedBitsRef::Empty, FrameInput::Arc(arc)) => {
                cur.raw_frame = Some(arc);
            }
            (
                Pass1RedBitsRef::Slice {
                    red_popcount,
                    min_w,
                    words: slice,
                },
                FrameInput::Arc(arc),
            ) => {
                cur.red_bits.resize(words, 0);
                let max_w = min_w + slice.len();
                cur.red_bits[min_w..max_w].copy_from_slice(slice);
                cur.red_min_w = min_w;
                cur.red_max_w = max_w;
                cur.red_popcount = red_popcount;
                cur.any_red = red_popcount > 0;
                cur.raw_frame = Some(arc);
            }
            (Pass1RedBitsRef::Empty, FrameInput::Borrowed(f)) => {
                extract_rgb8_only(
                    f,
                    self.frame_size,
                    &mut cur.r,
                    &mut cur.g,
                    &mut cur.b,
                    bands,
                );
                cur.has_rgb = true;
                #[cfg(test)]
                {
                    cur.pixels_accessed = true;
                    self.rgb_extracted_frames += 1;
                }
            }
            (
                Pass1RedBitsRef::Slice {
                    red_popcount,
                    min_w,
                    words: slice,
                },
                FrameInput::Borrowed(f),
            ) => {
                cur.red_bits.resize(words, 0);
                let max_w = min_w + slice.len();
                cur.red_bits[min_w..max_w].copy_from_slice(slice);
                cur.red_min_w = min_w;
                cur.red_max_w = max_w;
                cur.red_popcount = red_popcount;
                cur.any_red = red_popcount > 0;
                extract_rgb8_only(
                    f,
                    self.frame_size,
                    &mut cur.r,
                    &mut cur.g,
                    &mut cur.b,
                    bands,
                );
                cur.has_rgb = true;
                #[cfg(test)]
                {
                    cur.pixels_accessed = true;
                    self.rgb_extracted_frames += 1;
                }
            }
            (Pass1RedBitsRef::Unknown, FrameInput::Arc(arc)) => {
                if frame_supports_sparse_ycbcr(&arc) {
                    let fmt = arc.format();
                    let table = SparseTable8::for_matrix_range(fmt.colour.matrix, fmt.colour.range)
                        .expect("frame_supports_sparse_ycbcr verified table");
                    let min_red_cr =
                        self.min_red_cr_for(fmt.colour.matrix, fmt.colour.range, table);
                    let (pop, min_w, max_w) = pack_red_bits_from_sparse_ycbcr(
                        &arc,
                        self.frame_size,
                        &self.table_256,
                        min_red_cr,
                        &mut cur.red_bits,
                        bands,
                    );
                    cur.raw_frame = Some(arc);
                    cur.has_rgb = false;
                    cur.red_popcount = pop;
                    cur.red_min_w = min_w;
                    cur.red_max_w = max_w;
                    cur.any_red = pop > 0;
                } else {
                    let (pop, min_w, max_w) = extract_rgb8_and_red_bits_only(
                        &arc,
                        self.frame_size,
                        &self.table_256,
                        &mut cur.r,
                        &mut cur.g,
                        &mut cur.b,
                        &mut cur.red_bits,
                        bands,
                    );
                    cur.has_rgb = true;
                    cur.red_popcount = pop;
                    cur.red_min_w = min_w;
                    cur.red_max_w = max_w;
                    cur.any_red = pop > 0;
                    #[cfg(test)]
                    {
                        cur.pixels_accessed = true;
                        self.rgb_extracted_frames += 1;
                    }
                }
            }
            (Pass1RedBitsRef::Unknown, FrameInput::Borrowed(f)) => {
                let (pop, min_w, max_w) = extract_rgb8_and_red_bits_only(
                    f,
                    self.frame_size,
                    &self.table_256,
                    &mut cur.r,
                    &mut cur.g,
                    &mut cur.b,
                    &mut cur.red_bits,
                    bands,
                );
                cur.has_rgb = true;
                cur.red_popcount = pop;
                cur.red_min_w = min_w;
                cur.red_max_w = max_w;
                cur.any_red = pop > 0;
                #[cfg(test)]
                {
                    cur.pixels_accessed = true;
                    self.rgb_extracted_frames += 1;
                }
            }
        }

        // Determine which deferred cohorts have at least one pending `CandidateCheck` whose
        // transition window `(chk.w_from..=chk.number]` contains `number`. If none, `number` can
        // only serve as an origin `o` (not a transition date `d`), so skip all `pre/chg/post/eval`
        // work. Similarly, if only windowed cohorts are active, WholeFrame checks stay disabled so
        // `chg_tile_masks` and `2×2` coarse-cell early-exit remain active!
        let mut active_cohort_mask = 0_u64;
        for chk in &self.checks[self.check_cursor..] {
            if chk.w_from < number && number <= chk.number {
                active_cohort_mask |= 1_u64 << chk.cohort_slot;
            }
        }
        cur.computed_cohort_mask = active_cohort_mask;
        let active_cohorts: Vec<CertCohortSpec> = self
            .cohorts
            .iter()
            .enumerate()
            .filter(|&(slot, _)| ((active_cohort_mask >> slot) & 1) != 0)
            .map(|(_, &spec)| spec)
            .collect();
        let active_has_windowed = active_cohorts.iter().any(|c| c.is_windowed);
        let any_limit_exceeds = |cnt: u64| active_cohorts.iter().any(|c| c.exceeds_count(cnt));
        let any_whole_exceeds = |cnt: u64| {
            active_cohorts
                .iter()
                .any(|c| !c.is_windowed && c.exceeds_count(cnt))
        };
        let min_windowed_pigeonhole: u64 = active_cohorts
            .iter()
            .filter(|c| c.is_windowed)
            .map(|c| c.pigeonhole_bound)
            .min()
            .unwrap_or(u64::MAX);
        if active_cohort_mask != 0 && !self.ring.is_empty() && max_bit_qual_origin >= w_from {
            let min_max_ok: Option<u64> = active_cohorts
                .iter()
                .map(|c| c.max_ok)
                .try_fold(u64::MAX, |acc, opt| opt.map(|v| acc.min(v)));
            let mut pre_origins: Vec<usize> = Vec::new();
            for (idx, o_frame) in self.ring.iter().enumerate() {
                if o_frame.number < w_from || o_frame.number > max_bit_qual_origin {
                    continue;
                }
                let pop_d = cur.red_popcount;
                let pop_o = o_frame.red_popcount;
                if !any_limit_exceeds(pop_d.saturating_add(pop_o)) {
                    continue;
                }
                let global_exceeds_any = if !cur.any_red {
                    any_limit_exceeds(pop_o)
                } else if !o_frame.any_red {
                    any_limit_exceeds(pop_d)
                } else if any_limit_exceeds(pop_d.abs_diff(pop_o)) {
                    true
                } else if let Some(max_ok) = min_max_ok {
                    let ov_lo = cur.red_min_w.max(o_frame.red_min_w);
                    let ov_hi = cur.red_max_w.min(o_frame.red_max_w);
                    if ov_lo >= ov_hi {
                        true
                    } else {
                        xor_exceeds_max_ok(
                            pop_d,
                            pop_o,
                            &cur.red_bits[ov_lo..ov_hi],
                            &o_frame.red_bits[ov_lo..ov_hi],
                            max_ok,
                        )
                    }
                } else {
                    true
                };
                if global_exceeds_any {
                    pre_origins.push(idx);
                }
            }

            let mut opp_lo = words;
            let mut opp_hi = 0_usize;
            if !pre_origins.is_empty() {
                if cur.any_red {
                    opp_lo = opp_lo.min(cur.red_min_w);
                    opp_hi = opp_hi.max(cur.red_max_w);
                }
                for &o_idx in &pre_origins {
                    let o_frame = &self.ring[o_idx];
                    if o_frame.any_red {
                        opp_lo = opp_lo.min(o_frame.red_min_w);
                        opp_hi = opp_hi.max(o_frame.red_max_w);
                    }
                }
            }
            if !pre_origins.is_empty() {
                // Prepare pixel access for `cur` and `prev = d - 1`: zero-cost for 8-bit weighted
                // planar `Y'CbCr` (evaluated sparsely directly from `raw_frame`), falling back to
                // parallel `extract_rgb8_only` for `PackedRgb` / unusual matrices.
                let _ = cur.ensure_pixel_source(self.frame_size, bands);
                #[cfg(test)]
                if !cur.pixels_accessed {
                    cur.pixels_accessed = true;
                    self.rgb_extracted_frames += 1;
                }
                if let Some(prev) = self.ring.back_mut() {
                    debug_assert_eq!(prev.number + 1, number);
                    let extracted = prev.ensure_pixel_source(self.frame_size, bands);
                    #[cfg(test)]
                    if extracted && !prev.pixels_accessed {
                        prev.pixels_accessed = true;
                        self.rgb_extracted_frames += 1;
                    }
                    #[cfg(not(test))]
                    let _ = extracted;
                }

                let use_bt709_fifth = self.photometer.primaries()
                    == crate::colour::Primaries::Bt709
                    && self.distance.numerator == 1
                    && self.distance.denominator == 5;
                let use_bt709_fifth_fast = use_bt709_fifth && self.table_256[255] < (1_u32 << 24);
                let safe_y_info: Option<(Matrix, Range, Arc<SafeNonRedTable>)> = if use_bt709_fifth
                    && let Some(raw) = cur.raw_frame.as_deref()
                    && frame_supports_sparse_ycbcr(raw)
                {
                    let fmt = raw.format();
                    SparseTable8::for_matrix_range(fmt.colour.matrix, fmt.colour.range).map(|tbl| {
                        let safe_arc = Self::safe_non_red_table_for(
                            &mut self.cached_safe_non_red,
                            &self.table_256,
                            fmt.colour.matrix,
                            fmt.colour.range,
                            tbl,
                        );
                        (fmt.colour.matrix, fmt.colour.range, safe_arc)
                    })
                } else {
                    None
                };
                if let Some((safe_matrix, safe_range, ref safe_y_arc)) = safe_y_info {
                    let safe_tbl = safe_y_arc.as_ref();
                    let need_cur = !cur.has_far_non_red
                        && pre_origins.iter().any(|&o_idx| self.ring[o_idx].any_red);
                    let missing_o: Vec<usize> = if cur.any_red {
                        pre_origins
                            .iter()
                            .copied()
                            .filter(|&o_idx| !self.ring[o_idx].has_far_non_red)
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let total_missing_fnr = usize::from(need_cur) + missing_o.len();
                    if total_missing_fnr > 0
                        && (total_missing_fnr < 6 || bands.is_single_threaded())
                    {
                        if need_cur {
                            cur.ensure_far_non_red(
                                self.frame_size,
                                safe_matrix,
                                safe_range,
                                safe_tbl,
                                bands,
                            );
                        }
                        for &o_idx in &missing_o {
                            self.ring[o_idx].ensure_far_non_red(
                                self.frame_size,
                                safe_matrix,
                                safe_range,
                                safe_tbl,
                                bands,
                            );
                        }
                    } else if total_missing_fnr >= 6 {
                        let mut jobs: Vec<(usize, Vec<u64>)> =
                            Vec::with_capacity(total_missing_fnr);
                        if need_cur
                            && cur.raw_frame.as_deref().is_some_and(|raw| {
                                raw.format().bit_depth.bits() == 8
                                    && raw.format().colour.matrix == safe_matrix
                                    && raw.format().colour.range == safe_range
                            })
                        {
                            jobs.push((usize::MAX, core::mem::take(&mut cur.far_non_red_bits)));
                        }
                        for &o_idx in &missing_o {
                            let f = &mut self.ring[o_idx];
                            if f.raw_frame.as_deref().is_some_and(|raw| {
                                raw.format().bit_depth.bits() == 8
                                    && raw.format().colour.matrix == safe_matrix
                                    && raw.format().colour.range == safe_range
                            }) {
                                jobs.push((o_idx, core::mem::take(&mut f.far_non_red_bits)));
                            }
                        }
                        let cur_ref = &cur;
                        let ring_ref = &self.ring;
                        let frame_size = self.frame_size;
                        let serial = Bands::new(width);
                        let results: Vec<(usize, bool, Vec<u64>)> =
                            bands.run(jobs, |(id, mut buf)| {
                                let f = if id == usize::MAX {
                                    cur_ref
                                } else {
                                    &ring_ref[id]
                                };
                                let raw = f.raw_frame.as_deref().expect("checked raw");
                                let red_opt = f.any_red.then_some(f.red_bits.as_slice());
                                let ok = pack_far_non_red_bits_ycbcr8(
                                    raw, frame_size, safe_tbl, red_opt, &mut buf, &serial,
                                );
                                (id, ok, buf)
                            });
                        for (id, ok, buf) in results {
                            if id == usize::MAX {
                                cur.far_non_red_bits = buf;
                                cur.has_far_non_red = ok;
                            } else {
                                self.ring[id].far_non_red_bits = buf;
                                self.ring[id].has_far_non_red = ok;
                            }
                        }
                    }
                }
                let safe_y_table: Option<&[u8; 65536]> = safe_y_info
                    .as_ref()
                    .map(|(_, _, arc)| arc.unsafe_y.as_ref());
                let prev_is_only_origin =
                    pre_origins.len() == 1 && self.ring[pre_origins[0]].number + 1 == number;

                let mut chg_opp_pop = 0_u64;
                let mut fused_tiles_ready = false;
                let track_per_origin = pre_origins.len() > 1
                    && min_max_ok.is_some()
                    && !(active_has_windowed && width.is_multiple_of(64));
                let mut total_per_origin_ub = if track_per_origin {
                    vec![0_u64; pre_origins.len()]
                } else {
                    Vec::new()
                };
                if opp_lo < opp_hi {
                    self.scratch_chg_opp.resize(words, 0);
                    let cur_src = cur.try_pixel_source().expect("cur pixel source ready");
                    let prev = self.ring.back().expect("ring checked non-empty");
                    let prev_src = prev.try_pixel_source().expect("prev pixel source ready");
                    let cur_red_bits = cur.any_red.then_some(cur.red_bits.as_slice());
                    let cur_fnr_bits = cur
                        .has_far_non_red
                        .then_some(cur.far_non_red_bits.as_slice());
                    let pre_origin_masks: Vec<OriginBitMasks<'_>> = pre_origins
                        .iter()
                        .map(|&o_idx| {
                            let o_frame = &self.ring[o_idx];
                            (
                                o_frame.any_red.then_some(o_frame.red_bits.as_slice()),
                                o_frame
                                    .has_far_non_red
                                    .then_some(o_frame.far_non_red_bits.as_slice()),
                            )
                        })
                        .collect();
                    let pre_origin_masks_ref = pre_origin_masks.as_slice();
                    let photometer = &*self.photometer;
                    let table_256 = &self.table_256;
                    let distance = self.distance;
                    let span_words = opp_hi - opp_lo;
                    let chg_slice = &mut self.scratch_chg_opp[opp_lo..opp_hi];
                    let ycbcr8_aligned_pair = width.is_multiple_of(64)
                        && matches!(
                            (cur_src, prev_src),
                            (PixelSource::YCbCr8(cv), PixelSource::YCbCr8(pv))
                                if cv.width == pv.width
                                    && cv.chroma_width == pv.chroma_width
                                    && cv.h_shift == pv.h_shift
                                    && cv.v_shift == pv.v_shift
                                    && core::ptr::eq(cv.table, pv.table)
                        );
                    let fuse_chg_tiles = active_has_windowed && ycbcr8_aligned_pair;
                    let tw_aligned = width / COARSE_TILE;
                    let words_per_row_aligned = width / 64;

                    let run_chg_chunk =
                        |w0: usize, chg_chunk: &mut [u64]| -> (u64, Vec<u64>, usize, Vec<u32>) {
                            let mut local_ub = if track_per_origin {
                                vec![0_u64; pre_origin_masks_ref.len()]
                            } else {
                                Vec::new()
                            };
                            let (ty0, mut ltc) = if fuse_chg_tiles && !chg_chunk.is_empty() {
                                let first_row = w0 / words_per_row_aligned;
                                let last_row = (w0 + chg_chunk.len() - 1) / words_per_row_aligned;
                                let ty0 = first_row >> 4;
                                let len = ((last_row >> 4) - ty0 + 1) * tw_aligned;
                                (ty0, vec![0_u32; len])
                            } else {
                                (0, Vec::new())
                            };
                            let pop = match (cur_src, prev_src) {
                                (PixelSource::YCbCr8(cv), PixelSource::YCbCr8(pv))
                                    if ycbcr8_aligned_pair =>
                                {
                                    let lt_arg = if fuse_chg_tiles && !ltc.is_empty() {
                                        Some((ty0, ltc.as_mut_slice()))
                                    } else {
                                        None
                                    };
                                    compute_chg_opp_range_ycbcr8_aligned(
                                        w0,
                                        chg_chunk,
                                        cur_red_bits,
                                        cur_fnr_bits,
                                        pre_origin_masks_ref,
                                        &mut local_ub,
                                        lt_arg,
                                        safe_y_table,
                                        prev_is_only_origin,
                                        cv,
                                        pv,
                                        height,
                                        use_bt709_fifth,
                                        photometer,
                                        table_256,
                                        distance,
                                    )
                                }
                                _ => compute_chg_opp_range_general(
                                    w0,
                                    chg_chunk,
                                    cur_red_bits,
                                    cur_fnr_bits,
                                    pre_origin_masks_ref,
                                    &mut local_ub,
                                    cur_src,
                                    prev_src,
                                    width,
                                    use_bt709_fifth,
                                    photometer,
                                    table_256,
                                    distance,
                                ),
                            };
                            (pop, local_ub, ty0, ltc)
                        };

                    let tile_parts: Vec<(usize, Vec<u32>)> =
                        if bands.is_single_threaded() || span_words <= 128 {
                            let (pop, local_ub, ty0, ltc) = run_chg_chunk(opp_lo, chg_slice);
                            chg_opp_pop = pop;
                            if track_per_origin {
                                total_per_origin_ub = local_ub;
                            }
                            if fuse_chg_tiles && pop > 0 {
                                vec![(ty0, ltc)]
                            } else {
                                Vec::new()
                            }
                        } else {
                            let target_chunks = bands.thread_count().saturating_mul(2).max(1);
                            let chunk_words = span_words.div_ceil(target_chunks).clamp(64, 1024);
                            let jobs: Vec<(usize, &mut [u64])> = chg_slice
                                .chunks_mut(chunk_words)
                                .enumerate()
                                .map(|(ci, chunk)| (opp_lo + ci * chunk_words, chunk))
                                .collect();
                            let mut parts = Vec::new();
                            for (pop, local_ub, ty0, ltc) in
                                bands.run(jobs, |(w0, chunk)| run_chg_chunk(w0, chunk))
                            {
                                chg_opp_pop += pop;
                                if track_per_origin {
                                    for (dst, src) in total_per_origin_ub.iter_mut().zip(local_ub) {
                                        *dst += src;
                                    }
                                }
                                if fuse_chg_tiles && pop > 0 {
                                    parts.push((ty0, ltc));
                                }
                            }
                            parts
                        };
                    if fuse_chg_tiles && any_limit_exceeds(chg_opp_pop) {
                        let th_aligned = height.div_ceil(COARSE_TILE);
                        self.scratch_tile_counts.clear();
                        self.scratch_tile_counts.resize(tw_aligned * th_aligned, 0);
                        for (ty0, ltc) in tile_parts {
                            let dst_base = ty0 * tw_aligned;
                            for (off, &c) in ltc.iter().enumerate() {
                                if c != 0 {
                                    self.scratch_tile_counts[dst_base + off] += c;
                                }
                            }
                        }
                        fused_tiles_ready = true;
                    }
                }
                // Sound `CoarseBlocks` Rising admission pre-filter when EVERY active cohort on
                // `number` requires a solid block (`min_coarse_block > 1`, e.g., WCAG `4×4`).
                // Any true Rising transition on `number` (from ANY origin `o`, including `o < w_from`)
                // has `cur.red == 1`, so `solid_block_cover_sparse(&cur.red_bits)` is a 100% sound
                // superset of all admitted Rising pixels on `number`. Falling bits (`cur.red == 0`)
                // are left untouched.
                let min_coarse_block: u32 = active_cohorts
                    .iter()
                    .map(|c| match c.admission {
                        red_cohorts::CohortAdmission::EveryPixel => 1,
                        red_cohorts::CohortAdmission::CoarseBlocks(f) => f.block,
                    })
                    .min()
                    .unwrap_or(1);
                if min_coarse_block > 1
                    && cur.any_red
                    && width.is_multiple_of(64)
                    && opp_lo < opp_hi
                    && any_limit_exceeds(chg_opp_pop)
                {
                    let words_per_row = width / 64;
                    let r0 = cur.red_min_w / words_per_row;
                    let r1 = (cur.red_max_w - 1) / words_per_row;
                    let side_usize = min_coarse_block as usize;
                    let has_cover = r1 + 1 >= r0 + side_usize
                        && solid_block_cover_sparse(
                            &cur.red_bits,
                            r0,
                            r1,
                            self.frame_size,
                            side_usize,
                            &mut self.scratch_coarse_adm,
                            &mut self.scratch_rise_cover,
                        );
                    let mut dropped_any = false;
                    let lo_r = opp_lo.max(cur.red_min_w);
                    let hi_r = opp_hi.min(cur.red_max_w);
                    if lo_r < hi_r {
                        for w in lo_r..hi_r {
                            let cw = self.scratch_chg_opp[w];
                            if cw == 0 {
                                continue;
                            }
                            let rw = cur.red_bits[w];
                            let cov = if has_cover {
                                self.scratch_rise_cover[w]
                            } else {
                                0
                            };
                            let dropped = cw & rw & !cov;
                            if dropped != 0 {
                                self.scratch_chg_opp[w] = cw & !dropped;
                                chg_opp_pop -= u64::from(dropped.count_ones());
                                dropped_any = true;
                            }
                        }
                    }
                    if dropped_any {
                        fused_tiles_ready = false;
                    }
                }
                let mut origin_indices: Vec<usize> = Vec::new();
                let mut origin_ubs: Vec<u64> = Vec::new();
                let mut origin_uv_masks: Vec<Option<Vec<u64>>> = Vec::new();
                let mut chg_tile_masks: Option<Vec<u64>> = None;
                let mut eff_lo = opp_lo;
                let mut eff_hi = opp_hi;
                if opp_lo < opp_hi && any_limit_exceeds(chg_opp_pop) {
                    if pre_origins.len() == 1 {
                        origin_indices.push(pre_origins[0]);
                        origin_ubs.push(chg_opp_pop);
                    } else if track_per_origin && let Some(max_ok) = min_max_ok {
                        for (slot, &o_idx) in pre_origins.iter().enumerate() {
                            if total_per_origin_ub[slot] > max_ok {
                                origin_indices.push(o_idx);
                                origin_ubs.push(total_per_origin_ub[slot]);
                            }
                        }
                    } else {
                        for &o_idx in &pre_origins {
                            origin_indices.push(o_idx);
                            origin_ubs.push(chg_opp_pop);
                        }
                    }
                    // When windowed cohorts are active (or lazy tile-UV filtering is available):
                    // 1. Use the fused `16×16` tile counts (or `coarse_tiles_from_word_fn` fallback)
                    //    to compute `chg_tile_masks` WITHOUT mutating `scratch_chg_opp` (preserving
                    //    the unmasked `chg_opp_bits` for `certify_restricted_dp`!).
                    // 2. Collect sparse `nz_entries` and lazily compute exact `16×16` `(u', v')`
                    //    bounding boxes ONLY for touched tiles; reject safe `(cur, o)` tile pairs
                    //    and tighten each origin in parallel before `eval_range`.
                    if (active_has_windowed || (use_bt709_fifth_fast && width.is_multiple_of(64)))
                        && !origin_indices.is_empty()
                    {
                        let whole_possible_on_chg = any_whole_exceeds(chg_opp_pop);
                        let chg_passes = if !active_has_windowed || whole_possible_on_chg {
                            true
                        } else if fused_tiles_ready {
                            if let Some(masks) = candidate_tile_word_masks(
                                self.frame_size,
                                &self.scratch_tile_counts,
                                &active_cohorts,
                            ) {
                                chg_tile_masks = Some(masks);
                                true
                            } else {
                                false
                            }
                        } else {
                            let mut tile_counts = core::mem::take(&mut self.scratch_tile_counts);
                            let chg_coarse = coarse_tiles_from_word_fn(
                                self.frame_size,
                                opp_lo,
                                opp_hi,
                                |w| self.scratch_chg_opp[w],
                                &mut tile_counts,
                            );
                            let ok = if width.is_multiple_of(64) {
                                if let Some(masks) = candidate_tile_word_masks(
                                    self.frame_size,
                                    &tile_counts,
                                    &active_cohorts,
                                ) {
                                    chg_tile_masks = Some(masks);
                                    true
                                } else {
                                    false
                                }
                            } else {
                                active_cohorts.iter().any(|c| {
                                    c.is_windowed
                                        && c.exceeds_count(u64::from(
                                            chg_coarse.max_window_upper_bound(
                                                c.window.width,
                                                c.window.height,
                                            ),
                                        ))
                                })
                            };
                            self.scratch_tile_counts = tile_counts;
                            ok
                        };
                        if !chg_passes {
                            origin_indices.clear();
                            origin_ubs.clear();
                        } else if width.is_multiple_of(64) {
                            let words_per_row = width / 64;
                            let tw = width / COARSE_TILE;
                            let th = height.div_ceil(COARSE_TILE);
                            let tile_len = tw * th;
                            let masks_opt = chg_tile_masks.as_deref();
                            // Compact `(w, ty16_off, cw)` entries for fast two-stage filtering.
                            let mut nz_entries = core::mem::take(&mut self.scratch_nz_entries);
                            nz_entries.clear();
                            let first_row = opp_lo / words_per_row;
                            let last_row = (opp_hi - 1) / words_per_row;
                            let first_ty = first_row >> 4;
                            let last_ty = last_row >> 4;
                            #[expect(
                                clippy::cast_possible_truncation,
                                reason = "frame word and 16x16 tile indices fit u32"
                            )]
                            for ty in first_ty..=last_ty {
                                let r0 = (ty * COARSE_TILE).max(first_row);
                                let r1 = ((ty + 1) * COARSE_TILE).min(last_row + 1);
                                let mask_row =
                                    masks_opt.map(|m| &m[ty * words_per_row..][..words_per_row]);
                                if let Some(mr) = mask_row
                                    && mr.iter().all(|&v| v == 0)
                                {
                                    continue;
                                }
                                let ty16_base = ty * tw;
                                for row in r0..r1 {
                                    let row_w0 = row * words_per_row;
                                    let c0 = opp_lo.saturating_sub(row_w0);
                                    let c1 = (opp_hi - row_w0).min(words_per_row);
                                    for col_w in c0..c1 {
                                        let w = row_w0 + col_w;
                                        let mut cw = self.scratch_chg_opp[w];
                                        if cw != 0 {
                                            if let Some(mr) = mask_row {
                                                cw &= mr[col_w];
                                            }
                                            if cw != 0 {
                                                nz_entries.push((
                                                    w as u32,
                                                    (ty16_base + (col_w << 2)) as u32,
                                                    cw,
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                            if nz_entries.is_empty() {
                                origin_indices.clear();
                                origin_ubs.clear();
                            } else {
                                eff_lo = nz_entries[0].0 as usize;
                                eff_hi = (nz_entries[nz_entries.len() - 1].0 as usize) + 1;
                                let nz_ref = nz_entries.as_slice();
                                // Stage 1: CoarseTiles per-origin spatial rejection BEFORE tile UV.
                                // Retains per-origin `16×16` tile counts (`Vec<u16>`) so Stage 2
                                // reuses them directly without re-scanning `nz_ref`!
                                let mut s1_tile_counts: Vec<Option<Vec<u16>>> = Vec::new();
                                if active_has_windowed {
                                    let cur_any_red_ref = cur.any_red;
                                    let cur_red_ref = cur.red_bits.as_slice();
                                    let cur_has_fnr_ref = cur.has_far_non_red;
                                    let cur_fnr_ref = cur.far_non_red_bits.as_slice();
                                    let cohorts_ref = active_cohorts.as_slice();
                                    let ring_ref = &self.ring;
                                    let o_ub_exact = track_per_origin || pre_origins.len() == 1;
                                    let retain_s1_tc = use_bt709_fifth_fast;
                                    let check_coarse = |(o_idx, o_ub): (usize, u64),
                                                        tc: &mut Vec<u32>|
                                     -> Option<(
                                        usize,
                                        u64,
                                        Option<Vec<u16>>,
                                    )> {
                                        if o_ub_exact
                                            && (any_whole_exceeds(o_ub)
                                                || o_ub > min_windowed_pigeonhole)
                                        {
                                            return Some((o_idx, o_ub, None));
                                        }
                                        let o_frame = &ring_ref[o_idx];
                                        let o_any_red = o_frame.any_red;
                                        let o_red = o_frame.red_bits.as_slice();
                                        let o_has_fnr = o_frame.has_far_non_red;
                                        let o_fnr = o_frame.far_non_red_bits.as_slice();
                                        tc.clear();
                                        tc.resize(tile_len, 0);
                                        for &(w_u32, ty16_u32, cw) in nz_ref {
                                            let w = w_u32 as usize;
                                            let d_red =
                                                if cur_any_red_ref { cur_red_ref[w] } else { 0 };
                                            let d_fnr = if cur_has_fnr_ref {
                                                cur_fnr_ref[w]
                                            } else {
                                                !d_red
                                            };
                                            let o_red_w = if o_any_red { o_red[w] } else { 0 };
                                            let o_fnr_w =
                                                if o_has_fnr { o_fnr[w] } else { !o_red_w };
                                            let m = cw & ((d_red & o_fnr_w) | (d_fnr & o_red_w));
                                            if m != 0 {
                                                let ty_off = ty16_u32 as usize;
                                                tc[ty_off] += (m & 0xFFFF).count_ones();
                                                tc[ty_off + 1] += ((m >> 16) & 0xFFFF).count_ones();
                                                tc[ty_off + 2] += ((m >> 32) & 0xFFFF).count_ones();
                                                tc[ty_off + 3] += (m >> 48).count_ones();
                                            }
                                        }
                                        let coarse =
                                            CoarseTiles::from_flat_counts(width, height, tc);
                                        let total_chg = u64::from(coarse.total());
                                        let ok = any_whole_exceeds(total_chg)
                                            || cohorts_ref.iter().any(|c| {
                                                c.is_windowed
                                                    && c.exceeds_count(u64::from(
                                                        coarse.max_window_upper_bound(
                                                            c.window.width,
                                                            c.window.height,
                                                        ),
                                                    ))
                                            });
                                        if !ok {
                                            return None;
                                        }
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            reason = "16x16 tile count <= 256 fits u16"
                                        )]
                                        let saved = retain_s1_tc.then(|| {
                                            tc.iter().map(|&v| v as u16).collect::<Vec<u16>>()
                                        });
                                        Some((o_idx, total_chg, saved))
                                    };
                                    let pairs: Vec<(usize, u64)> =
                                        origin_indices.into_iter().zip(origin_ubs).collect();
                                    let kept: Vec<(usize, u64, Option<Vec<u16>>)> =
                                        if pairs.len() >= 2 && !bands.is_single_threaded() {
                                            bands
                                                .run_scratch(pairs, Vec::<u32>::new, |tc, item| {
                                                    check_coarse(item, tc)
                                                })
                                                .into_iter()
                                                .flatten()
                                                .collect()
                                        } else {
                                            let mut tc =
                                                core::mem::take(&mut self.scratch_tile_counts);
                                            let out: Vec<(usize, u64, Option<Vec<u16>>)> = pairs
                                                .into_iter()
                                                .filter_map(|item| check_coarse(item, &mut tc))
                                                .collect();
                                            self.scratch_tile_counts = tc;
                                            out
                                        };
                                    origin_indices = Vec::with_capacity(kept.len());
                                    origin_ubs = Vec::with_capacity(kept.len());
                                    s1_tile_counts = Vec::with_capacity(kept.len());
                                    for (idx, ub, stc) in kept {
                                        origin_indices.push(idx);
                                        origin_ubs.push(ub);
                                        s1_tile_counts.push(stc);
                                    }
                                }

                                // Stage 2: Exact `16×16` split `(red, nonred)` tile UV rejection
                                // ONLY on origins that survived Stage 1.
                                if use_bt709_fifth_fast && !origin_indices.is_empty() {
                                    let valid_words = tile_len.div_ceil(64);
                                    let mut cur_r_seen = vec![0_u64; valid_words];
                                    let mut cur_n_seen = vec![0_u64; valid_words];
                                    let mut r2n_tiles: Vec<u32> = Vec::new();
                                    let mut n2r_tiles: Vec<u32> = Vec::new();
                                    let cur_any_red_tmp = cur.any_red;
                                    let cur_has_fnr_tmp = cur.has_far_non_red;
                                    #[expect(
                                        clippy::cast_possible_truncation,
                                        reason = "16x16 tile index fits u32"
                                    )]
                                    for &(w_u32, ty16_u32, cw) in nz_ref {
                                        let w = w_u32 as usize;
                                        let d_red =
                                            if cur_any_red_tmp { cur.red_bits[w] } else { 0 };
                                        let d_fnr = if cur_has_fnr_tmp {
                                            cur.far_non_red_bits[w]
                                        } else {
                                            !d_red
                                        };
                                        let cr = cw & d_red;
                                        let cf = cw & d_fnr;
                                        let base_t = ty16_u32 as usize;
                                        if cr != 0 {
                                            for q in 0..4_usize {
                                                if ((cr >> (q * 16)) & 0xFFFF) != 0 {
                                                    let t = base_t + q;
                                                    let bit = 1_u64 << (t & 63);
                                                    if (cur_r_seen[t >> 6] & bit) == 0 {
                                                        cur_r_seen[t >> 6] |= bit;
                                                        r2n_tiles.push(t as u32);
                                                    }
                                                }
                                            }
                                        }
                                        if cf != 0 {
                                            for q in 0..4_usize {
                                                if ((cf >> (q * 16)) & 0xFFFF) != 0 {
                                                    let t = base_t + q;
                                                    let bit = 1_u64 << (t & 63);
                                                    if (cur_n_seen[t >> 6] & bit) == 0 {
                                                        cur_n_seen[t >> 6] |= bit;
                                                        n2r_tiles.push(t as u32);
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    let cur_uv_ok = (!r2n_tiles.is_empty()
                                        || !n2r_tiles.is_empty())
                                        && cur.prepare_uv_tile_storage(self.frame_size);
                                    if cur_uv_ok {
                                        let mut all_missing: Vec<(usize, u32, bool)> = Vec::new();
                                        for &t in &r2n_tiles {
                                            let tu = t as usize;
                                            if ((cur.tile_red_uv_valid[tu >> 6] >> (tu & 63)) & 1)
                                                == 0
                                            {
                                                all_missing.push((usize::MAX, t, true));
                                            }
                                        }
                                        for &t in &n2r_tiles {
                                            let tu = t as usize;
                                            if ((cur.tile_nonred_uv_valid[tu >> 6] >> (tu & 63))
                                                & 1)
                                                == 0
                                            {
                                                all_missing.push((usize::MAX, t, false));
                                            }
                                        }
                                        let tile_has_any = |bits: &[u64], tu: usize| -> bool {
                                            let ty = tu / tw;
                                            let tx = tu - ty * tw;
                                            let y0 = ty * COARSE_TILE;
                                            let y1 = (y0 + COARSE_TILE).min(height);
                                            let col_w = tx >> 2;
                                            let sh = (tx & 3) * 16;
                                            for r in y0..y1 {
                                                if ((bits[r * words_per_row + col_w] >> sh)
                                                    & 0xFFFF)
                                                    != 0
                                                {
                                                    return true;
                                                }
                                            }
                                            false
                                        };
                                        for &o_idx in &origin_indices {
                                            let of = &mut self.ring[o_idx];
                                            if !of.prepare_uv_tile_storage(self.frame_size) {
                                                continue;
                                            }
                                            for &t in &r2n_tiles {
                                                let tu = t as usize;
                                                if ((of.tile_nonred_uv_valid[tu >> 6] >> (tu & 63))
                                                    & 1)
                                                    == 0
                                                {
                                                    if of.has_far_non_red
                                                        && !tile_has_any(&of.far_non_red_bits, tu)
                                                    {
                                                        of.tile_nonred_uv[tu] = EMPTY_UV_BOX;
                                                        of.tile_nonred_uv_valid[tu >> 6] |=
                                                            1_u64 << (tu & 63);
                                                    } else {
                                                        all_missing.push((o_idx, t, false));
                                                    }
                                                }
                                            }
                                            if of.any_red {
                                                for &t in &n2r_tiles {
                                                    let tu = t as usize;
                                                    if ((of.tile_red_uv_valid[tu >> 6]
                                                        >> (tu & 63))
                                                        & 1)
                                                        == 0
                                                    {
                                                        if tile_has_any(&of.red_bits, tu) {
                                                            all_missing.push((o_idx, t, true));
                                                        } else {
                                                            of.tile_red_uv[tu] = EMPTY_UV_BOX;
                                                            of.tile_red_uv_valid[tu >> 6] |=
                                                                1_u64 << (tu & 63);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        if !all_missing.is_empty() {
                                            let cur_ref = &cur;
                                            let ring_ref = &self.ring;
                                            let frame_size = self.frame_size;
                                            let table_256_ref = &self.table_256;
                                            let uvd_lut_ref = self.uvd_lut.as_deref();
                                            let run_uv_slice =
                                                |slice: &[(usize, u32, bool)]| -> Vec<(usize, u32, bool, [u8; 4])> {
                                                    let mut out = Vec::with_capacity(slice.len());
                                                    let mut last_id = usize::MAX - 1;
                                                    let mut cached_cv: Option<YCbCr8View<'_>> =
                                                        None;
                                                    let mut cached_red: Option<&[u64]> = None;
                                                    let mut cached_fnr: Option<&[u64]> = None;
                                                    for &(id, t, is_red) in slice {
                                                        if id != last_id {
                                                            last_id = id;
                                                            let f = if id == usize::MAX {
                                                                cur_ref
                                                            } else {
                                                                &ring_ref[id]
                                                            };
                                                            cached_cv = match f.try_pixel_source() {
                                                                Some(PixelSource::YCbCr8(cv)) => {
                                                                    Some(cv)
                                                                }
                                                                _ => None,
                                                            };
                                                            cached_red = f
                                                                .any_red
                                                                .then_some(f.red_bits.as_slice());
                                                            cached_fnr = f
                                                                .has_far_non_red
                                                                .then_some(
                                                                    f.far_non_red_bits.as_slice(),
                                                                );
                                                        }
                                                        if let Some(cv) = cached_cv {
                                                            let tu = t as usize;
                                                            let ty = tu / tw;
                                                            let tx = tu - ty * tw;
                                                            let b =
                                                                compute_single_tile_uv_half_ycbcr8(
                                                                    cv,
                                                                    frame_size,
                                                                    tx,
                                                                    ty,
                                                                    is_red,
                                                                    cached_red,
                                                                    cached_fnr,
                                                                    table_256_ref,
                                                                    uvd_lut_ref,
                                                                );
                                                            out.push((id, t, is_red, b));
                                                        }
                                                    }
                                                    out
                                                };
                                            let computed_chunks = if bands.is_single_threaded()
                                                || all_missing.len() < 32
                                            {
                                                vec![run_uv_slice(&all_missing)]
                                            } else {
                                                let target_chunks =
                                                    bands.thread_count().saturating_mul(2).max(1);
                                                let chunk_len = all_missing
                                                    .len()
                                                    .div_ceil(target_chunks)
                                                    .max(8);
                                                let slices: Vec<&[(usize, u32, bool)]> =
                                                    all_missing.chunks(chunk_len).collect();
                                                bands.run(slices, run_uv_slice)
                                            };
                                            for entries in computed_chunks {
                                                for (id, t, is_red, b) in entries {
                                                    let dst = if id == usize::MAX {
                                                        &mut cur
                                                    } else {
                                                        &mut self.ring[id]
                                                    };
                                                    let tu = t as usize;
                                                    if is_red {
                                                        dst.tile_red_uv[tu] = b;
                                                        dst.tile_red_uv_valid[tu >> 6] |=
                                                            1_u64 << (tu & 63);
                                                    } else {
                                                        dst.tile_nonred_uv[tu] = b;
                                                        dst.tile_nonred_uv_valid[tu >> 6] |=
                                                            1_u64 << (tu & 63);
                                                    }
                                                }
                                            }
                                        }

                                        let cur_any_red_ref = cur.any_red;
                                        let cur_red_ref = cur.red_bits.as_slice();
                                        let cur_has_fnr_ref = cur.has_far_non_red;
                                        let cur_fnr_ref = cur.far_non_red_bits.as_slice();
                                        let cur_r_uv_ref = cur.tile_red_uv.as_slice();
                                        let cur_n_uv_ref = cur.tile_nonred_uv.as_slice();
                                        let cohorts_ref = active_cohorts.as_slice();
                                        let r2n_ref = r2n_tiles.as_slice();
                                        let n2r_ref = n2r_tiles.as_slice();
                                        let ring_ref = &self.ring;
                                        let mask16_word_len = th * words_per_row;
                                        let check_uv_origin =
                                            |(o_idx, o_ub, s1_tc_opt): (
                                                usize,
                                                u64,
                                                Option<Vec<u16>>,
                                            ),
                                             scratch: &mut (Vec<u32>, Vec<u64>)|
                                             -> Option<(usize, u64, Option<Vec<u64>>)> {
                                                let (tc, pm) = scratch;
                                                let o_frame = &ring_ref[o_idx];
                                                if o_frame.tile_red_uv_valid.is_empty() {
                                                    return Some((o_idx, o_ub, None));
                                                }
                                                let o_r_uv = o_frame.tile_red_uv.as_slice();
                                                let o_n_uv = o_frame.tile_nonred_uv.as_slice();
                                                let o_r_valid =
                                                    o_frame.tile_red_uv_valid.as_slice();
                                                let o_n_valid =
                                                    o_frame.tile_nonred_uv_valid.as_slice();
                                                pm.clear();
                                                pm.resize(mask16_word_len, 0);
                                                let use_s1_tc =
                                                    active_has_windowed && s1_tc_opt.is_some();
                                                if use_s1_tc {
                                                    tc.clear();
                                                    tc.resize(tile_len, 0);
                                                }
                                                let s1_tc_slice = s1_tc_opt.as_deref();
                                                let mut live_t16 = 0_u64;
                                                for &t in r2n_ref {
                                                    let tu = t as usize;
                                                    if ((o_n_valid[tu >> 6] >> (tu & 63)) & 1) != 0
                                                        && uv_boxes_can_be_far(
                                                            cur_r_uv_ref[tu],
                                                            o_n_uv[tu],
                                                        )
                                                    {
                                                        let w_off = tu >> 2;
                                                        let seg_m = 0xFFFF_u64 << ((tu & 3) * 16);
                                                        if (pm[w_off] & seg_m) == 0 {
                                                            pm[w_off] |= seg_m;
                                                            live_t16 += 1;
                                                            if let Some(stc) = s1_tc_slice {
                                                                tc[tu] = u32::from(stc[tu]);
                                                            }
                                                        }
                                                    }
                                                }
                                                if o_frame.any_red {
                                                    for &t in n2r_ref {
                                                        let tu = t as usize;
                                                        if ((o_r_valid[tu >> 6] >> (tu & 63)) & 1)
                                                            != 0
                                                            && uv_boxes_can_be_far(
                                                                o_r_uv[tu],
                                                                cur_n_uv_ref[tu],
                                                            )
                                                        {
                                                            let w_off = tu >> 2;
                                                            let seg_m =
                                                                0xFFFF_u64 << ((tu & 3) * 16);
                                                            if (pm[w_off] & seg_m) == 0 {
                                                                pm[w_off] |= seg_m;
                                                                live_t16 += 1;
                                                                if let Some(stc) = s1_tc_slice {
                                                                    tc[tu] = u32::from(stc[tu]);
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                if live_t16 == 0
                                                    || !any_limit_exceeds(
                                                        live_t16.saturating_mul(256),
                                                    )
                                                {
                                                    return None;
                                                }
                                                if use_s1_tc {
                                                    let coarse = CoarseTiles::from_flat_counts(
                                                        width, height, tc,
                                                    );
                                                    let total_chg = u64::from(coarse.total());
                                                    let ok = any_whole_exceeds(total_chg)
                                                        || cohorts_ref.iter().any(|c| {
                                                            c.is_windowed
                                                                && c.exceeds_count(u64::from(
                                                                    coarse.max_window_upper_bound(
                                                                        c.window.width,
                                                                        c.window.height,
                                                                    ),
                                                                ))
                                                        });
                                                    return ok.then(|| {
                                                        (o_idx, total_chg, Some(pm.clone()))
                                                    });
                                                }
                                                let o_any_red = o_frame.any_red;
                                                let o_red = o_frame.red_bits.as_slice();
                                                let o_has_fnr = o_frame.has_far_non_red;
                                                let o_fnr = o_frame.far_non_red_bits.as_slice();
                                                if active_has_windowed {
                                                    tc.clear();
                                                    tc.resize(tile_len, 0);
                                                    for &(w_u32, ty16_u32, cw) in nz_ref {
                                                        let ty_off = ty16_u32 as usize;
                                                        let cw_eff = cw & pm[ty_off >> 2];
                                                        if cw_eff == 0 {
                                                            continue;
                                                        }
                                                        let w = w_u32 as usize;
                                                        let d_red = if cur_any_red_ref {
                                                            cur_red_ref[w]
                                                        } else {
                                                            0
                                                        };
                                                        let d_fnr = if cur_has_fnr_ref {
                                                            cur_fnr_ref[w]
                                                        } else {
                                                            !d_red
                                                        };
                                                        let o_red_w =
                                                            if o_any_red { o_red[w] } else { 0 };
                                                        let o_fnr_w = if o_has_fnr {
                                                            o_fnr[w]
                                                        } else {
                                                            !o_red_w
                                                        };
                                                        let m = cw_eff
                                                            & ((d_red & o_fnr_w)
                                                                | (d_fnr & o_red_w));
                                                        if m != 0 {
                                                            tc[ty_off] += (m & 0xFFFF).count_ones();
                                                            tc[ty_off + 1] +=
                                                                ((m >> 16) & 0xFFFF).count_ones();
                                                            tc[ty_off + 2] +=
                                                                ((m >> 32) & 0xFFFF).count_ones();
                                                            tc[ty_off + 3] +=
                                                                (m >> 48).count_ones();
                                                        }
                                                    }
                                                    let coarse = CoarseTiles::from_flat_counts(
                                                        width, height, tc,
                                                    );
                                                    let total_chg = u64::from(coarse.total());
                                                    let ok = any_whole_exceeds(total_chg)
                                                        || cohorts_ref.iter().any(|c| {
                                                            c.is_windowed
                                                                && c.exceeds_count(u64::from(
                                                                    coarse.max_window_upper_bound(
                                                                        c.window.width,
                                                                        c.window.height,
                                                                    ),
                                                                ))
                                                        });
                                                    ok.then(|| (o_idx, total_chg, Some(pm.clone())))
                                                } else {
                                                    let mut total_chg = 0_u64;
                                                    for &(w_u32, ty16_u32, cw) in nz_ref {
                                                        let cw_eff =
                                                            cw & pm[(ty16_u32 as usize) >> 2];
                                                        if cw_eff == 0 {
                                                            continue;
                                                        }
                                                        let w = w_u32 as usize;
                                                        let d_red = if cur_any_red_ref {
                                                            cur_red_ref[w]
                                                        } else {
                                                            0
                                                        };
                                                        let d_fnr = if cur_has_fnr_ref {
                                                            cur_fnr_ref[w]
                                                        } else {
                                                            !d_red
                                                        };
                                                        let o_red_w =
                                                            if o_any_red { o_red[w] } else { 0 };
                                                        let o_fnr_w = if o_has_fnr {
                                                            o_fnr[w]
                                                        } else {
                                                            !o_red_w
                                                        };
                                                        let m = cw_eff
                                                            & ((d_red & o_fnr_w)
                                                                | (d_fnr & o_red_w));
                                                        if m != 0 {
                                                            total_chg += u64::from(m.count_ones());
                                                        }
                                                    }
                                                    any_limit_exceeds(total_chg).then(|| {
                                                        (o_idx, total_chg, Some(pm.clone()))
                                                    })
                                                }
                                            };
                                        if s1_tile_counts.len() != origin_indices.len() {
                                            s1_tile_counts
                                                .resize_with(origin_indices.len(), || None);
                                        }
                                        let pairs: Vec<(usize, u64, Option<Vec<u16>>)> =
                                            origin_indices
                                                .into_iter()
                                                .zip(origin_ubs)
                                                .zip(s1_tile_counts)
                                                .map(|((idx, ub), stc)| (idx, ub, stc))
                                                .collect();
                                        let kept: Vec<(usize, u64, Option<Vec<u64>>)> = if pairs
                                            .len()
                                            >= 2
                                            && !bands.is_single_threaded()
                                        {
                                            bands
                                                .run_scratch(
                                                    pairs,
                                                    || (Vec::<u32>::new(), Vec::<u64>::new()),
                                                    |scratch, item| check_uv_origin(item, scratch),
                                                )
                                                .into_iter()
                                                .flatten()
                                                .collect()
                                        } else {
                                            let mut scratch = (
                                                core::mem::take(&mut self.scratch_tile_counts),
                                                Vec::<u64>::new(),
                                            );
                                            let out: Vec<(usize, u64, Option<Vec<u64>>)> = pairs
                                                .into_iter()
                                                .filter_map(|item| {
                                                    check_uv_origin(item, &mut scratch)
                                                })
                                                .collect();
                                            self.scratch_tile_counts = scratch.0;
                                            out
                                        };
                                        origin_indices = Vec::with_capacity(kept.len());
                                        origin_ubs = Vec::with_capacity(kept.len());
                                        origin_uv_masks = Vec::with_capacity(kept.len());
                                        for (idx, ub, pm) in kept {
                                            origin_indices.push(idx);
                                            origin_ubs.push(ub);
                                            origin_uv_masks.push(pm);
                                        }
                                    }
                                }
                            }
                            self.scratch_nz_entries = nz_entries;
                        } else {
                            let nz_words: Vec<usize> = (opp_lo..opp_hi)
                                .filter(|&w| self.scratch_chg_opp[w] != 0)
                                .collect();
                            if nz_words.is_empty() {
                                origin_indices.clear();
                                origin_ubs.clear();
                            } else {
                                eff_lo = nz_words[0];
                                eff_hi = nz_words[nz_words.len() - 1] + 1;
                                let chg_opp_ref = self.scratch_chg_opp.as_slice();
                                let cur_any_red_ref = cur.any_red;
                                let cur_red_ref = cur.red_bits.as_slice();
                                let cur_has_fnr_ref = cur.has_far_non_red;
                                let cur_fnr_ref = cur.far_non_red_bits.as_slice();
                                let frame_size = self.frame_size;
                                let cohorts_ref = active_cohorts.as_slice();
                                let nz_ref = nz_words.as_slice();
                                let ring_ref = &self.ring;
                                let check_origin =
                                    |(o_idx, o_ub): (usize, u64),
                                     tc: &mut Vec<u32>|
                                     -> Option<(usize, u64)> {
                                        if any_whole_exceeds(o_ub) || o_ub > min_windowed_pigeonhole
                                        {
                                            return Some((o_idx, o_ub));
                                        }
                                        let o_frame = &ring_ref[o_idx];
                                        let o_any_red = o_frame.any_red;
                                        let o_red = o_frame.red_bits.as_slice();
                                        let o_has_fnr = o_frame.has_far_non_red;
                                        let o_fnr = o_frame.far_non_red_bits.as_slice();
                                        let coarse = coarse_tiles_from_nz_words(
                                            frame_size,
                                            nz_ref,
                                            |w| {
                                                let d_red = if cur_any_red_ref {
                                                    cur_red_ref[w]
                                                } else {
                                                    0
                                                };
                                                let d_fnr = if cur_has_fnr_ref {
                                                    cur_fnr_ref[w]
                                                } else {
                                                    !d_red
                                                };
                                                let o_red_w = if o_any_red { o_red[w] } else { 0 };
                                                let o_fnr_w =
                                                    if o_has_fnr { o_fnr[w] } else { !o_red_w };
                                                chg_opp_ref[w]
                                                    & ((d_red & o_fnr_w) | (d_fnr & o_red_w))
                                            },
                                            tc,
                                        );
                                        let total_chg = u64::from(coarse.total());
                                        let ok = any_whole_exceeds(total_chg)
                                            || cohorts_ref.iter().any(|c| {
                                                c.is_windowed
                                                    && c.exceeds_count(u64::from(
                                                        coarse.max_window_upper_bound(
                                                            c.window.width,
                                                            c.window.height,
                                                        ),
                                                    ))
                                            });
                                        ok.then_some((o_idx, total_chg))
                                    };
                                let pairs: Vec<(usize, u64)> =
                                    origin_indices.into_iter().zip(origin_ubs).collect();
                                let kept: Vec<(usize, u64)> =
                                    if pairs.len() >= 2 && !bands.is_single_threaded() {
                                        bands
                                            .run_scratch(pairs, Vec::<u32>::new, |tc, item| {
                                                check_origin(item, tc)
                                            })
                                            .into_iter()
                                            .flatten()
                                            .collect()
                                    } else {
                                        let mut tc = core::mem::take(&mut self.scratch_tile_counts);
                                        let out: Vec<(usize, u64)> = pairs
                                            .into_iter()
                                            .filter_map(|item| check_origin(item, &mut tc))
                                            .collect();
                                        self.scratch_tile_counts = tc;
                                        out
                                    };
                                origin_indices = kept.iter().map(|&(idx, _)| idx).collect();
                                origin_ubs = kept.iter().map(|&(_, ub)| ub).collect();
                            }
                        }
                    }
                }
                if origin_uv_masks.len() != origin_indices.len() {
                    origin_uv_masks.resize_with(origin_indices.len(), || None);
                }

                if !origin_indices.is_empty() {
                    for &o_idx in &origin_indices {
                        let extracted =
                            self.ring[o_idx].ensure_pixel_source(self.frame_size, bands);
                        #[cfg(test)]
                        if extracted && !self.ring[o_idx].pixels_accessed {
                            self.ring[o_idx].pixels_accessed = true;
                            self.rgb_extracted_frames += 1;
                        }
                        #[cfg(not(test))]
                        let _ = extracted;
                    }
                    #[cfg(test)]
                    {
                        self.chrom_frames += 1;
                    }
                    let cur_src = cur.try_pixel_source().expect("cur pixel source ready");
                    let cur_any_red = cur.any_red;
                    let cur_red_bits = cur.red_bits.as_slice();
                    let cur_fnr_bits = cur
                        .has_far_non_red
                        .then_some(cur.far_non_red_bits.as_slice());
                    let chg_opp = self.scratch_chg_opp.as_slice();
                    let chg_tile_masks_ref = chg_tile_masks.as_deref();
                    let photometer = &*self.photometer;
                    let table_256 = &self.table_256;
                    let uvd_lut = self.uvd_lut.as_deref();
                    let distance = self.distance;
                    let origins_ref = origin_indices.as_slice();
                    let origin_sources: Vec<_> = origins_ref
                        .iter()
                        .zip(origin_uv_masks.iter())
                        .map(|(&o_idx, uv_m)| {
                            let o_frame = &self.ring[o_idx];
                            (
                                o_frame
                                    .try_pixel_source()
                                    .expect("origin pixel source ready"),
                                o_frame.any_red.then_some(o_frame.red_bits.as_slice()),
                                o_frame
                                    .has_far_non_red
                                    .then_some(o_frame.far_non_red_bits.as_slice()),
                                uv_m.as_deref(),
                            )
                        })
                        .collect();
                    let origin_sources_ref = origin_sources.as_slice();
                    let has_windowed = active_has_windowed;
                    let tile_w = width.div_ceil(COARSE_TILE);
                    let tile_h = height.div_ceil(COARSE_TILE);
                    // For whole-frame cohorts `pigeonhole_bound == max_ok`; for windowed cohorts
                    // `pigeonhole_bound` is the exact global count above which some window MUST
                    // exceed `max_ok`. Thus exceeding `max_ok_all` guarantees EVERY active cohort fails.
                    let max_ok_all = active_cohorts
                        .iter()
                        .map(|c| c.pigeonhole_bound)
                        .max()
                        .unwrap_or(0);
                    let whole_max_ok_all = active_cohorts
                        .iter()
                        .filter(|c| !c.is_windowed)
                        .map(|c| c.max_ok.unwrap_or(0))
                        .max()
                        .unwrap_or(0);
                    let win_max_ok_all = active_cohorts
                        .iter()
                        .filter(|c| c.is_windowed)
                        .map(|c| c.max_ok.unwrap_or(0))
                        .max()
                        .unwrap_or(0);
                    let win_pigeonhole_all = active_cohorts
                        .iter()
                        .filter(|c| c.is_windowed)
                        .map(|c| c.pigeonhole_bound)
                        .max()
                        .unwrap_or(0);
                    let all_ycbcr8_aligned = width.is_multiple_of(64)
                        && origin_sources_ref.len() <= 64
                        && u32::try_from(width.saturating_mul(height)).is_ok()
                        && matches!(cur_src, PixelSource::YCbCr8(cv) if origin_sources_ref.iter().all(|&(os, _, _, _)| {
                            matches!(os, PixelSource::YCbCr8(ov)
                                if ov.width == cv.width
                                    && ov.chroma_width == cv.chroma_width
                                    && ov.h_shift == cv.h_shift
                                    && ov.v_shift == cv.v_shift
                                    && core::ptr::eq(ov.table, cv.table))
                        }));
                    let n_origins = origin_sources_ref.len();
                    let mut slot_needs_whole_mask = 0_u64;
                    if n_origins <= 64 {
                        for (slot, &ub) in origin_ubs.iter().enumerate() {
                            if any_whole_exceeds(ub) {
                                slot_needs_whole_mask |= 1_u64 << slot;
                            }
                        }
                    }
                    let (win_min_w, win_min_h) = active_cohorts
                        .iter()
                        .filter(|c| c.is_windowed)
                        .fold((usize::MAX, usize::MAX), |(mw, mh), c| {
                            let cw = usize::try_from(c.window.width).unwrap_or(width).min(width);
                            let ch = usize::try_from(c.window.height)
                                .unwrap_or(height)
                                .min(height);
                            (mw.min(cw), mh.min(ch))
                        });
                    let cell_w = if has_windowed && win_min_w != usize::MAX {
                        ((win_min_w / 2) / COARSE_TILE) * COARSE_TILE
                    } else {
                        0
                    };
                    let cell_h = if has_windowed && win_min_h != usize::MAX {
                        ((win_min_h / 2) / COARSE_TILE) * COARSE_TILE
                    } else {
                        0
                    };
                    let grid_w = if cell_w >= COARSE_TILE {
                        width.div_ceil(cell_w)
                    } else {
                        0
                    };
                    let grid_h = if cell_h >= COARSE_TILE {
                        height.div_ceil(cell_h)
                    } else {
                        0
                    };
                    let grid_len = grid_w.saturating_mul(grid_h);
                    let use_cell_exit = has_windowed
                        && all_ycbcr8_aligned
                        && n_origins <= 64
                        && cell_w >= COARSE_TILE
                        && cell_h >= COARSE_TILE
                        && cell_w.saturating_mul(2) <= win_min_w
                        && cell_h.saturating_mul(2) <= win_min_h
                        && grid_len > 0
                        && u16::try_from(grid_len).is_ok();
                    let init_live_mask: u64 = if n_origins >= 64 {
                        u64::MAX
                    } else {
                        (1_u64 << n_origins) - 1
                    };
                    let global_live_mask = AtomicU64::new(init_live_mask);
                    let proven_windowed_mask = AtomicU64::new(0);
                    let global_counts: Vec<AtomicU64> =
                        (0..n_origins).map(|_| AtomicU64::new(0)).collect();
                    let global_cell_counts: Vec<AtomicU32> = if use_cell_exit {
                        (0..n_origins * grid_len)
                            .map(|_| AtomicU32::new(0))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let global_live_mask_ref = &global_live_mask;
                    let proven_windowed_mask_ref = &proven_windowed_mask;
                    let global_counts_ref = global_counts.as_slice();
                    let global_cell_counts_ref = global_cell_counts.as_slice();
                    let mut far_any_buf = core::mem::take(&mut self.scratch_far_any);
                    far_any_buf.clear();
                    if all_ycbcr8_aligned {
                        far_any_buf.extend_from_slice(&self.scratch_chg_opp[eff_lo..eff_hi]);
                    }

                    let eval_range = |w0: usize,
                                      w1: usize,
                                      far_chunk: &mut [u64]|
                     -> (usize, Vec<Vec<u16>>) {
                        let first_row_chunk = (w0 * 64) / width;
                        let last_px_chunk = (w1 * 64).min(pixels).saturating_sub(1);
                        let last_row_chunk = last_px_chunk / width;
                        let ty0 = first_row_chunk >> 4;
                        let chunk_tile_len = ((last_row_chunk >> 4) - ty0 + 1) * tile_w;
                        let mut local_tiles: Vec<Vec<u16>> = if has_windowed {
                            vec![Vec::new(); n_origins]
                        } else {
                            Vec::new()
                        };
                        let mut cache = BeyondCache::new();
                        if all_ycbcr8_aligned && let PixelSource::YCbCr8(cv) = cur_src {
                            let mut live_mask = global_live_mask_ref.load(Ordering::Relaxed);
                            if live_mask == 0 {
                                return (ty0, local_tiles);
                            }
                            let words_per_row = width / 64;
                            let chroma_width = cv.chroma_width;
                            let h_shift = cv.h_shift;
                            let v_shift = cv.v_shift;
                            let table = cv.table;
                            let mut row = w0 / words_per_row;
                            let mut col_w = w0 % words_per_row;
                            let mut cands = [EvalCandPx {
                                i: 0,
                                ci: 0,
                                local_tile_idx: 0,
                                u1: 0,
                                v1: 0,
                                d1: 0,
                                cell_idx: 0,
                                cy: 0,
                                ccb: 0,
                                ccr: 0,
                                cur_rgb: [0; 3],
                                is_red_d: 0,
                                bit: 0,
                            }; EVAL_TILE_MAX_CANDS];
                            let mut tile_w_idx = [0_usize; EVAL_TILE_MAX_WORDS];
                            let mut tile_mask_idx = [0_usize; EVAL_TILE_MAX_WORDS];
                            let mut tile_cw = [0_u64; EVAL_TILE_MAX_WORDS];
                            let mut tile_masked_out = [0_u64; EVAL_TILE_MAX_WORDS];
                            let mut tile_cur_red = [0_u64; EVAL_TILE_MAX_WORDS];
                            let mut tile_cur_fnr = [0_u64; EVAL_TILE_MAX_WORDS];
                            let mut tile_cand_start = [0_u16; EVAL_TILE_MAX_WORDS];
                            let mut tile_cand_end = [0_u16; EVAL_TILE_MAX_WORDS];
                            let mut w_idx = w0;
                            while w_idx < w1 {
                                live_mask &= global_live_mask_ref.load(Ordering::Relaxed);
                                if live_mask == 0 {
                                    return (ty0, local_tiles);
                                }
                                let mut tile_nonempty = 0_usize;
                                let mut cand_len = 0_usize;
                                let mut words_scanned = 0_usize;
                                while w_idx < w1 && words_scanned < EVAL_TILE_MAX_WORDS {
                                    let raw_cw = chg_opp[w_idx];
                                    let tm16_idx = (row >> 4) * words_per_row + col_w;
                                    let (cw, masked_out) = if raw_cw != 0
                                        && let Some(masks) = chg_tile_masks_ref
                                    {
                                        let m = masks[tm16_idx];
                                        (raw_cw & m, raw_cw & !m)
                                    } else {
                                        (raw_cw, 0)
                                    };
                                    if cw != 0 {
                                        let cur_red_w =
                                            if cur_any_red { cur_red_bits[w_idx] } else { 0 };
                                        let cur_fnr_w =
                                            cur_fnr_bits.map_or(!cur_red_w, |bits| bits[w_idx]);
                                        let mut opp_or = 0_u64;
                                        let mut lm_check = live_mask;
                                        while lm_check != 0 {
                                            let slot = lm_check.trailing_zeros() as usize;
                                            lm_check &= lm_check - 1;
                                            let (_, o_red_bits, o_fnr_bits, o_uv_masks) =
                                                origin_sources_ref[slot];
                                            let uv_m = o_uv_masks
                                                .map_or(u64::MAX, |masks| masks[tm16_idx]);
                                            if uv_m == 0 {
                                                continue;
                                            }
                                            let o_red_w = o_red_bits.map_or(0, |bits| bits[w_idx]);
                                            let o_fnr_w =
                                                o_fnr_bits.map_or(!o_red_w, |bits| bits[w_idx]);
                                            opp_or |= uv_m
                                                & ((cur_red_w & o_fnr_w) | (cur_fnr_w & o_red_w));
                                            if (cw & opp_or) == cw {
                                                break;
                                            }
                                        }
                                        let eff_cw = cw & opp_or;
                                        if eff_cw == 0 && live_mask == init_live_mask {
                                            far_chunk[w_idx - w0] = masked_out;
                                        }
                                        if eff_cw != 0 {
                                            let pop = eff_cw.count_ones() as usize;
                                            if cand_len > 0 && cand_len + pop > EVAL_TILE_MAX_CANDS
                                            {
                                                break;
                                            }
                                            let start = cand_len;
                                            let row_base = row * width;
                                            let x0 = col_w * 64;
                                            let crow = (row >> v_shift) * chroma_width;
                                            let row_tile_base = if has_windowed {
                                                ((row >> 4) - ty0) * tile_w
                                            } else {
                                                0
                                            };
                                            let row_cell_base = if use_cell_exit {
                                                (row / cell_h) * grid_w
                                            } else {
                                                0
                                            };
                                            let mut cand = eff_cw;
                                            while cand != 0 {
                                                let bit = cand.trailing_zeros() as usize;
                                                cand &= cand - 1;
                                                let col = x0 + bit;
                                                let i = row_base + col;
                                                let ci = crow + (col >> h_shift);
                                                let cy = cv.y[i];
                                                let ccb = cv.cb[ci];
                                                let ccr = cv.cr[ci];
                                                let cur_rgb = table.ycbcr_to_rgb8(cy, ccb, ccr);
                                                let [u1, v1, d1] = if let Some(lut) = uvd_lut {
                                                    lut.uvd32(cur_rgb)
                                                } else if use_bt709_fifth_fast {
                                                    bt709_uvd32_from_lin(
                                                        table_256[usize::from(cur_rgb[0])],
                                                        table_256[usize::from(cur_rgb[1])],
                                                        table_256[usize::from(cur_rgb[2])],
                                                    )
                                                } else {
                                                    [0, 0, 0]
                                                };
                                                let local_tile_idx = if has_windowed {
                                                    row_tile_base + (col >> 4)
                                                } else {
                                                    0
                                                };
                                                let cell_idx = if use_cell_exit {
                                                    row_cell_base + (col / cell_w)
                                                } else {
                                                    0
                                                };
                                                #[expect(
                                                    clippy::cast_possible_truncation,
                                                    reason = "width * height <= u32::MAX, grid_len <= u16::MAX, and bit < 64"
                                                )]
                                                let entry = EvalCandPx {
                                                    i: i as u32,
                                                    ci: ci as u32,
                                                    local_tile_idx: local_tile_idx as u32,
                                                    u1,
                                                    v1,
                                                    d1,
                                                    cell_idx: cell_idx as u16,
                                                    cy,
                                                    ccb,
                                                    ccr,
                                                    cur_rgb,
                                                    is_red_d: u8::from(
                                                        ((cur_red_w >> bit) & 1) != 0,
                                                    ),
                                                    bit: bit as u8,
                                                };
                                                cands[cand_len] = entry;
                                                cand_len += 1;
                                            }
                                            tile_w_idx[tile_nonempty] = w_idx;
                                            tile_mask_idx[tile_nonempty] = tm16_idx;
                                            // The whole word: a pixel that no live
                                            // origin opposes can still change against
                                            // an origin that has left.
                                            tile_cw[tile_nonempty] = cw;
                                            tile_masked_out[tile_nonempty] = masked_out;
                                            tile_cur_red[tile_nonempty] = cur_red_w;
                                            tile_cur_fnr[tile_nonempty] = cur_fnr_w;
                                            #[expect(
                                                clippy::cast_possible_truncation,
                                                reason = "cand_len <= EVAL_TILE_MAX_CANDS (512) < u16::MAX"
                                            )]
                                            {
                                                tile_cand_start[tile_nonempty] = start as u16;
                                                tile_cand_end[tile_nonempty] = cand_len as u16;
                                            }
                                            tile_nonempty += 1;
                                        }
                                    }
                                    w_idx += 1;
                                    words_scanned += 1;
                                    col_w += 1;
                                    if col_w == words_per_row {
                                        col_w = 0;
                                        row += 1;
                                    }
                                }
                                if tile_nonempty == 0 {
                                    continue;
                                }
                                let proven_snap = if has_windowed {
                                    proven_windowed_mask_ref.load(Ordering::Relaxed)
                                } else {
                                    u64::MAX
                                };
                                let mut tile_far = [0_u64; EVAL_TILE_MAX_WORDS];
                                let mut tile_uneval_mask = init_live_mask & !live_mask;
                                let mut lm = live_mask;
                                while lm != 0 {
                                    let slot = lm.trailing_zeros() as usize;
                                    lm &= lm - 1;
                                    let mut is_win_proven =
                                        !has_windowed || ((proven_snap >> slot) & 1) != 0;
                                    let needs_whole =
                                        (slot_needs_whole_mask & (1_u64 << slot)) != 0;
                                    let slot_limit = if !needs_whole {
                                        win_pigeonhole_all
                                    } else if is_win_proven {
                                        whole_max_ok_all
                                    } else {
                                        max_ok_all
                                    };
                                    let cur_global =
                                        global_counts_ref[slot].load(Ordering::Relaxed);
                                    if (!needs_whole && is_win_proven) || cur_global > slot_limit {
                                        live_mask &= !(1_u64 << slot);
                                        tile_uneval_mask |= 1_u64 << slot;
                                        global_live_mask_ref
                                            .fetch_and(!(1_u64 << slot), Ordering::Relaxed);
                                        continue;
                                    }
                                    let slot_rem = slot_limit - cur_global;
                                    let (o_src, o_red_bits, o_fnr_bits, o_uv_masks) =
                                        origin_sources_ref[slot];
                                    let PixelSource::YCbCr8(ov) = o_src else {
                                        unreachable!("checked all_ycbcr8_aligned");
                                    };
                                    let mut slot_delta = 0_u64;
                                    let mut broke_early = false;
                                    let mut touched_cells = [(0_u16, 0_u16); 32];
                                    let mut touched_len = 0_usize;
                                    let mut last_cell = u16::MAX;
                                    let mut last_cell_pos = 0_usize;
                                    let cell_base = if use_cell_exit { slot * grid_len } else { 0 };
                                    'words: for t in 0..tile_nonempty {
                                        let uv_m = o_uv_masks
                                            .map_or(u64::MAX, |masks| masks[tile_mask_idx[t]]);
                                        if uv_m == 0 {
                                            continue;
                                        }
                                        let tw_idx = tile_w_idx[t];
                                        let o_red_w = o_red_bits.map_or(0, |bits| bits[tw_idx]);
                                        let o_fnr_w =
                                            o_fnr_bits.map_or(!o_red_w, |bits| bits[tw_idx]);
                                        let opp_w = tile_cw[t]
                                            & uv_m
                                            & ((tile_cur_red[t] & o_fnr_w)
                                                | (tile_cur_fnr[t] & o_red_w));
                                        if opp_w == 0 {
                                            continue;
                                        }
                                        let all_opp = opp_w == tile_cw[t];
                                        let start = usize::from(tile_cand_start[t]);
                                        let end = usize::from(tile_cand_end[t]);
                                        for c in &cands[start..end] {
                                            if !all_opp && ((opp_w >> c.bit) & 1) == 0 {
                                                continue;
                                            }
                                            let oy = ov.y[c.i as usize];
                                            let ocb = ov.cb[c.ci as usize];
                                            let ocr = ov.cr[c.ci as usize];
                                            let is_far = if oy == c.cy
                                                && ocb == c.ccb
                                                && ocr == c.ccr
                                            {
                                                false
                                            } else if c.is_red_d != 0
                                                && o_fnr_bits.is_none()
                                                && let Some(safe_y) = safe_y_table
                                                && oy
                                                    < safe_y
                                                        [(usize::from(ocb) << 8) | usize::from(ocr)]
                                            {
                                                false
                                            } else {
                                                let o_rgb = table.ycbcr_to_rgb8(oy, ocb, ocr);
                                                if let Some(lut) = uvd_lut {
                                                    let o_uvd = lut.uvd32(o_rgb);
                                                    if o_uvd[2] == 0
                                                        || c.d1 == 0
                                                        || (c.is_red_d != 0
                                                            && (safe_y_table.is_none()
                                                                || oy == u8::MAX)
                                                            && o_rgb[0] > o_rgb[1]
                                                            && o_rgb[0] > o_rgb[2]
                                                            && bt709_within_fifth_of_saturated_red_from_lin(
                                                                table_256[usize::from(o_rgb[0])],
                                                                table_256[usize::from(o_rgb[1])],
                                                                table_256[usize::from(o_rgb[2])],
                                                            ))
                                                    {
                                                        false
                                                    } else {
                                                        match bt709_fifth_fast_pair_uvd(
                                                            [c.u1, c.v1, c.d1],
                                                            o_uvd,
                                                        ) {
                                                            Some(sep) => sep,
                                                            None => red::is_far_pair_8(
                                                                photometer,
                                                                table_256,
                                                                distance,
                                                                o_rgb,
                                                                c.cur_rgb,
                                                                &mut cache,
                                                            ),
                                                        }
                                                    }
                                                } else if use_bt709_fifth_fast {
                                                    let rl = table_256[usize::from(o_rgb[0])];
                                                    let gl = table_256[usize::from(o_rgb[1])];
                                                    let bl = table_256[usize::from(o_rgb[2])];
                                                    if (rl | gl | bl) == 0
                                                        || c.d1 == 0
                                                        || (c.is_red_d != 0
                                                            && (safe_y_table.is_none()
                                                                || oy == u8::MAX)
                                                            && o_rgb[0] > o_rgb[1]
                                                            && o_rgb[0] > o_rgb[2]
                                                            && bt709_within_fifth_of_saturated_red_from_lin(
                                                                rl, gl, bl,
                                                            ))
                                                    {
                                                        false
                                                    } else {
                                                        let o_uvd =
                                                            bt709_uvd32_from_lin(rl, gl, bl);
                                                        match bt709_fifth_fast_pair_uvd(
                                                            [c.u1, c.v1, c.d1],
                                                            o_uvd,
                                                        ) {
                                                            Some(sep) => sep,
                                                            None => red::is_far_pair_8(
                                                                photometer,
                                                                table_256,
                                                                distance,
                                                                o_rgb,
                                                                c.cur_rgb,
                                                                &mut cache,
                                                            ),
                                                        }
                                                    }
                                                } else if is_zero_light_rgb8(o_rgb, table_256)
                                                    || is_zero_light_rgb8(c.cur_rgb, table_256)
                                                    || (c.is_red_d != 0
                                                        && use_bt709_fifth
                                                        && (safe_y_table.is_none()
                                                            || oy == u8::MAX)
                                                        && o_rgb[0] > o_rgb[1]
                                                        && o_rgb[0] > o_rgb[2]
                                                        && red::within_fifth_of_saturated_red_8(
                                                            photometer, table_256, distance, o_rgb,
                                                        ))
                                                {
                                                    false
                                                } else {
                                                    red::is_far_pair_8(
                                                        photometer, table_256, distance, o_rgb,
                                                        c.cur_rgb, &mut cache,
                                                    )
                                                }
                                            };
                                            if is_far {
                                                tile_far[t] |= 1_u64 << c.bit;
                                                if has_windowed && !is_win_proven {
                                                    let tvec = &mut local_tiles[slot];
                                                    if tvec.is_empty() {
                                                        tvec.resize(chunk_tile_len, 0);
                                                    }
                                                    tvec[c.local_tile_idx as usize] += 1;
                                                    if use_cell_exit {
                                                        let cid = c.cell_idx;
                                                        if cid == last_cell {
                                                            touched_cells[last_cell_pos].1 += 1;
                                                        } else if let Some(pos) = touched_cells
                                                            [..touched_len]
                                                            .iter()
                                                            .position(|&(id, _)| id == cid)
                                                        {
                                                            touched_cells[pos].1 += 1;
                                                            last_cell = cid;
                                                            last_cell_pos = pos;
                                                        } else if touched_len < touched_cells.len()
                                                        {
                                                            touched_cells[touched_len] = (cid, 1);
                                                            last_cell = cid;
                                                            last_cell_pos = touched_len;
                                                            touched_len += 1;
                                                        } else {
                                                            let _ = global_cell_counts_ref
                                                                [cell_base + usize::from(cid)]
                                                            .fetch_add(1, Ordering::Relaxed);
                                                        }
                                                    }
                                                }
                                                slot_delta += 1;
                                                if slot_delta > slot_rem {
                                                    broke_early = true;
                                                    break 'words;
                                                }
                                            }
                                        }
                                    }
                                    if broke_early {
                                        tile_uneval_mask |= 1_u64 << slot;
                                    }
                                    if slot_delta > 0 {
                                        let new_global = global_counts_ref[slot]
                                            .fetch_add(slot_delta, Ordering::Relaxed)
                                            .saturating_add(slot_delta);
                                        if has_windowed
                                            && !is_win_proven
                                            && new_global > win_pigeonhole_all
                                        {
                                            proven_windowed_mask_ref
                                                .fetch_or(1_u64 << slot, Ordering::Relaxed);
                                            is_win_proven = true;
                                        } else if use_cell_exit && !is_win_proven && touched_len > 0
                                        {
                                            for &(cid, delta) in &touched_cells[..touched_len] {
                                                let _ = global_cell_counts_ref
                                                    [cell_base + usize::from(cid)]
                                                .fetch_add(u32::from(delta), Ordering::Relaxed);
                                            }
                                            'check_touched: for &(cid, _) in
                                                &touched_cells[..touched_len]
                                            {
                                                let cid_u = usize::from(cid);
                                                let gy = cid_u / grid_w;
                                                let gx = cid_u - gy * grid_w;
                                                let by_lo = gy.saturating_sub(1);
                                                let by_hi = gy.min(grid_h.saturating_sub(1));
                                                let bx_lo = gx.saturating_sub(1);
                                                let bx_hi = gx.min(grid_w.saturating_sub(1));
                                                for by in by_lo..=by_hi {
                                                    let two_y = by + 1 < grid_h;
                                                    let row0 = cell_base + by * grid_w;
                                                    let row1 = row0 + grid_w;
                                                    for bx in bx_lo..=bx_hi {
                                                        let two_x = bx + 1 < grid_w;
                                                        let mut sum = u64::from(
                                                            global_cell_counts_ref[row0 + bx]
                                                                .load(Ordering::Relaxed),
                                                        );
                                                        if two_x {
                                                            sum += u64::from(
                                                                global_cell_counts_ref
                                                                    [row0 + bx + 1]
                                                                    .load(Ordering::Relaxed),
                                                            );
                                                        }
                                                        if two_y {
                                                            sum += u64::from(
                                                                global_cell_counts_ref[row1 + bx]
                                                                    .load(Ordering::Relaxed),
                                                            );
                                                            if two_x {
                                                                sum += u64::from(
                                                                    global_cell_counts_ref
                                                                        [row1 + bx + 1]
                                                                        .load(Ordering::Relaxed),
                                                                );
                                                            }
                                                        }
                                                        if sum > win_max_ok_all {
                                                            proven_windowed_mask_ref.fetch_or(
                                                                1_u64 << slot,
                                                                Ordering::Relaxed,
                                                            );
                                                            is_win_proven = true;
                                                            break 'check_touched;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        let slot_done = if needs_whole {
                                            is_win_proven && new_global > whole_max_ok_all
                                        } else {
                                            is_win_proven
                                        };
                                        if slot_done || new_global > max_ok_all {
                                            live_mask &= !(1_u64 << slot);
                                            global_live_mask_ref
                                                .fetch_and(!(1_u64 << slot), Ordering::Relaxed);
                                        }
                                    }
                                }
                                if tile_uneval_mask != 0 {
                                    for t in 0..tile_nonempty {
                                        let tw_idx = tile_w_idx[t];
                                        let tm_idx = tile_mask_idx[t];
                                        let mut ue = tile_uneval_mask;
                                        while ue != 0 {
                                            let slot = ue.trailing_zeros() as usize;
                                            ue &= ue - 1;
                                            let (_, o_red_bits, o_fnr_bits, o_uv_masks) =
                                                origin_sources_ref[slot];
                                            let uv_m =
                                                o_uv_masks.map_or(u64::MAX, |masks| masks[tm_idx]);
                                            if uv_m == 0 {
                                                continue;
                                            }
                                            let o_red_w = o_red_bits.map_or(0, |bits| bits[tw_idx]);
                                            let o_fnr_w =
                                                o_fnr_bits.map_or(!o_red_w, |bits| bits[tw_idx]);
                                            tile_far[t] |= tile_cw[t]
                                                & uv_m
                                                & ((tile_cur_red[t] & o_fnr_w)
                                                    | (tile_cur_fnr[t] & o_red_w));
                                        }
                                    }
                                }
                                for t in 0..tile_nonempty {
                                    far_chunk[tile_w_idx[t] - w0] =
                                        tile_far[t] | tile_masked_out[t];
                                }
                                if live_mask == 0 {
                                    return (ty0, local_tiles);
                                }
                            }
                            return (ty0, local_tiles);
                        }

                        let mut counts = vec![0_u64; n_origins];
                        let mut word_row = (w0 * 64) / width;
                        let mut word_col = (w0 * 64) % width;
                        let mut live_mask: u64 = if n_origins <= 64 {
                            global_live_mask_ref.load(Ordering::Relaxed)
                        } else {
                            0
                        };
                        if n_origins <= 64 && live_mask == 0 {
                            return (ty0, local_tiles);
                        }
                        let mut live_vec = if n_origins > 64 {
                            (0..n_origins)
                                .map(|s| global_counts_ref[s].load(Ordering::Relaxed) <= max_ok_all)
                                .collect::<Vec<bool>>()
                        } else {
                            Vec::new()
                        };
                        let mut live_rem = if n_origins > 64 {
                            live_vec.iter().filter(|&&v| v).count()
                        } else {
                            n_origins
                        };
                        if n_origins > 64 && live_rem == 0 {
                            return (ty0, local_tiles);
                        }
                        let flush_local =
                            |counts: &mut [u64],
                             live_mask: &mut u64,
                             live_vec: &mut [bool],
                             live_rem: &mut usize| {
                                if n_origins <= 64 {
                                    for (slot, c) in counts.iter_mut().enumerate() {
                                        if *c > 0 {
                                            let delta = core::mem::take(c);
                                            let prev = global_counts_ref[slot]
                                                .fetch_add(delta, Ordering::Relaxed);
                                            if prev.saturating_add(delta) > max_ok_all {
                                                *live_mask &= !(1_u64 << slot);
                                                global_live_mask_ref
                                                    .fetch_and(!(1_u64 << slot), Ordering::Relaxed);
                                            }
                                        }
                                    }
                                    *live_mask &= global_live_mask_ref.load(Ordering::Relaxed);
                                } else {
                                    for (slot, c) in counts.iter_mut().enumerate() {
                                        if *c > 0 {
                                            let delta = core::mem::take(c);
                                            let prev = global_counts_ref[slot]
                                                .fetch_add(delta, Ordering::Relaxed);
                                            if prev.saturating_add(delta) > max_ok_all
                                                && live_vec[slot]
                                            {
                                                live_vec[slot] = false;
                                                *live_rem -= 1;
                                            }
                                        } else if live_vec[slot]
                                            && global_counts_ref[slot].load(Ordering::Relaxed)
                                                > max_ok_all
                                        {
                                            live_vec[slot] = false;
                                            *live_rem -= 1;
                                        }
                                    }
                                }
                            };
                        for (w_idx, &cw) in chg_opp.iter().enumerate().take(w1).skip(w0) {
                            if ((w_idx - w0) & 63) == 63 {
                                flush_local(
                                    &mut counts,
                                    &mut live_mask,
                                    &mut live_vec,
                                    &mut live_rem,
                                );
                                if (n_origins <= 64 && live_mask == 0)
                                    || (n_origins > 64 && live_rem == 0)
                                {
                                    return (ty0, local_tiles);
                                }
                            }
                            if cw != 0 {
                                let cur_red_w = if cur_any_red { cur_red_bits[w_idx] } else { 0 };
                                let cur_fnr_w = cur_fnr_bits.map_or(!cur_red_w, |bits| bits[w_idx]);
                                let base = w_idx * 64;
                                let mut row = word_row;
                                let mut col = word_col;
                                let mut prev_bit = 0_usize;
                                let mut cand = cw;
                                while cand != 0 {
                                    let bit = cand.trailing_zeros() as usize;
                                    cand &= cand - 1;
                                    col += bit - prev_bit;
                                    prev_bit = bit;
                                    while col >= width {
                                        col -= width;
                                        row += 1;
                                    }
                                    let i = base + bit;
                                    let is_red_d = ((cur_red_w >> bit) & 1) != 0;
                                    let is_fnr_d = ((cur_fnr_w >> bit) & 1) != 0;
                                    let local_tile_idx = if has_windowed {
                                        ((row >> 4) - ty0) * tile_w + (col >> 4)
                                    } else {
                                        0
                                    };
                                    let mut cur_rgb_opt: Option<[u8; 3]> = None;
                                    if n_origins <= 64 {
                                        let mut lm = live_mask;
                                        while lm != 0 {
                                            let slot = lm.trailing_zeros() as usize;
                                            lm &= lm - 1;
                                            let (o_src, o_red_bits, o_fnr_bits, _) =
                                                origin_sources_ref[slot];
                                            let is_red_o = o_red_bits.is_some_and(|bits| {
                                                ((bits[w_idx] >> bit) & 1) != 0
                                            });
                                            if is_red_d {
                                                if is_red_o
                                                    || o_fnr_bits.is_some_and(|b| {
                                                        ((b[w_idx] >> bit) & 1) == 0
                                                    })
                                                {
                                                    continue;
                                                }
                                            } else if !is_red_o || !is_fnr_d {
                                                continue;
                                            }
                                            if cur_src.raw_eq(o_src, i, row, col) {
                                                continue;
                                            }
                                            let cur_rgb = *cur_rgb_opt
                                                .get_or_insert_with(|| cur_src.rgb8(i, row, col));
                                            if is_zero_light_rgb8(cur_rgb, table_256) {
                                                continue;
                                            }
                                            let o_rgb = o_src.rgb8(i, row, col);
                                            if is_zero_light_rgb8(o_rgb, table_256) {
                                                continue;
                                            }
                                            if is_red_d
                                                && use_bt709_fifth
                                                && o_rgb[0] > o_rgb[1]
                                                && o_rgb[0] > o_rgb[2]
                                                && red::within_fifth_of_saturated_red_8(
                                                    photometer, table_256, distance, o_rgb,
                                                )
                                            {
                                                continue;
                                            }
                                            if red::is_far_pair_8(
                                                photometer, table_256, distance, o_rgb, cur_rgb,
                                                &mut cache,
                                            ) {
                                                if has_windowed {
                                                    let tvec = &mut local_tiles[slot];
                                                    if tvec.is_empty() {
                                                        tvec.resize(chunk_tile_len, 0);
                                                    }
                                                    tvec[local_tile_idx] += 1;
                                                }
                                                counts[slot] += 1;
                                                if counts[slot] > max_ok_all {
                                                    let delta = core::mem::take(&mut counts[slot]);
                                                    let _ = global_counts_ref[slot]
                                                        .fetch_add(delta, Ordering::Relaxed);
                                                    live_mask &= !(1_u64 << slot);
                                                    global_live_mask_ref.fetch_and(
                                                        !(1_u64 << slot),
                                                        Ordering::Relaxed,
                                                    );
                                                }
                                            }
                                        }
                                        if live_mask == 0 {
                                            flush_local(
                                                &mut counts,
                                                &mut live_mask,
                                                &mut live_vec,
                                                &mut live_rem,
                                            );
                                            return (ty0, local_tiles);
                                        }
                                    } else {
                                        for (slot, &(o_src, o_red_bits, o_fnr_bits, _)) in
                                            origin_sources_ref.iter().enumerate()
                                        {
                                            if !live_vec[slot] {
                                                continue;
                                            }
                                            let is_red_o = o_red_bits.is_some_and(|bits| {
                                                ((bits[w_idx] >> bit) & 1) != 0
                                            });
                                            if is_red_d {
                                                if is_red_o
                                                    || o_fnr_bits.is_some_and(|b| {
                                                        ((b[w_idx] >> bit) & 1) == 0
                                                    })
                                                {
                                                    continue;
                                                }
                                            } else if !is_red_o || !is_fnr_d {
                                                continue;
                                            }
                                            if cur_src.raw_eq(o_src, i, row, col) {
                                                continue;
                                            }
                                            let cur_rgb = *cur_rgb_opt
                                                .get_or_insert_with(|| cur_src.rgb8(i, row, col));
                                            if is_zero_light_rgb8(cur_rgb, table_256) {
                                                continue;
                                            }
                                            let o_rgb = o_src.rgb8(i, row, col);
                                            if is_zero_light_rgb8(o_rgb, table_256) {
                                                continue;
                                            }
                                            if is_red_d
                                                && use_bt709_fifth
                                                && o_rgb[0] > o_rgb[1]
                                                && o_rgb[0] > o_rgb[2]
                                                && red::within_fifth_of_saturated_red_8(
                                                    photometer, table_256, distance, o_rgb,
                                                )
                                            {
                                                continue;
                                            }
                                            if red::is_far_pair_8(
                                                photometer, table_256, distance, o_rgb, cur_rgb,
                                                &mut cache,
                                            ) {
                                                if has_windowed {
                                                    let tvec = &mut local_tiles[slot];
                                                    if tvec.is_empty() {
                                                        tvec.resize(chunk_tile_len, 0);
                                                    }
                                                    tvec[local_tile_idx] += 1;
                                                }
                                                counts[slot] += 1;
                                                if counts[slot] > max_ok_all {
                                                    let delta = core::mem::take(&mut counts[slot]);
                                                    let _ = global_counts_ref[slot]
                                                        .fetch_add(delta, Ordering::Relaxed);
                                                    live_vec[slot] = false;
                                                    live_rem -= 1;
                                                }
                                            }
                                        }
                                        if live_rem == 0 {
                                            flush_local(
                                                &mut counts,
                                                &mut live_mask,
                                                &mut live_vec,
                                                &mut live_rem,
                                            );
                                            return (ty0, local_tiles);
                                        }
                                    }
                                }
                            }
                            word_col += 64;
                            while word_col >= width {
                                word_col -= width;
                                word_row += 1;
                            }
                        }
                        flush_local(&mut counts, &mut live_mask, &mut live_vec, &mut live_rem);
                        (ty0, local_tiles)
                    };

                    let span_words = eff_hi - eff_lo;
                    let chunk_results: Vec<(usize, Vec<Vec<u16>>)> =
                        if bands.is_single_threaded() || span_words <= 128 {
                            vec![eval_range(eff_lo, eff_hi, far_any_buf.as_mut_slice())]
                        } else {
                            let target_chunks = bands.thread_count().saturating_mul(2).max(1);
                            let chunk_words = span_words.div_ceil(target_chunks).clamp(64, 1024);
                            let num_chunks = span_words.div_ceil(chunk_words);
                            if all_ycbcr8_aligned {
                                let jobs: Vec<(usize, usize, &mut [u64])> = far_any_buf
                                    .chunks_mut(chunk_words)
                                    .enumerate()
                                    .map(|(ci, slice)| {
                                        let w0 = eff_lo + ci * chunk_words;
                                        let w1 = (w0 + slice.len()).min(eff_hi);
                                        (w0, w1, slice)
                                    })
                                    .collect();
                                bands.run(jobs, |(w0, w1, slice)| eval_range(w0, w1, slice))
                            } else {
                                bands.run((0..num_chunks).collect(), |ci| {
                                    let w0 = eff_lo + ci * chunk_words;
                                    let w1 = (w0 + chunk_words).min(eff_hi);
                                    eval_range(w0, w1, &mut [])
                                })
                            }
                        };
                    let totals: Vec<u64> = global_counts
                        .into_iter()
                        .map(AtomicU64::into_inner)
                        .collect();
                    let proven_windowed_bits = proven_windowed_mask.into_inner();

                    let mut tile_counts = core::mem::take(&mut self.scratch_tile_counts);
                    for (slot, &o_idx) in origins_ref.iter().enumerate() {
                        let cnt = totals[slot];
                        let o_num = self.ring[o_idx].number;
                        let win_proven =
                            n_origins <= 64 && ((proven_windowed_bits >> slot) & 1) != 0;
                        let needs_tiles = has_windowed
                            && !win_proven
                            && cnt <= max_ok_all
                            && active_cohorts.iter().any(|c| {
                                c.is_windowed && c.exceeds_count(cnt) && cnt <= c.pigeonhole_bound
                            });
                        let coarse_opt = if needs_tiles {
                            tile_counts.clear();
                            tile_counts.resize(tile_h * tile_w, 0);
                            for (ty0, chunk_tiles) in &chunk_results {
                                let tvec = &chunk_tiles[slot];
                                if tvec.is_empty() {
                                    continue;
                                }
                                let dst_base = ty0 * tile_w;
                                for (off, &c) in tvec.iter().enumerate() {
                                    if c != 0 {
                                        tile_counts[dst_base + off] += u32::from(c);
                                    }
                                }
                            }
                            Some(CoarseTiles::from_flat_counts(width, height, &tile_counts))
                        } else {
                            None
                        };
                        for (c_slot, spec) in self.cohorts.iter().enumerate() {
                            if ((active_cohort_mask >> c_slot) & 1) == 0 {
                                continue;
                            }
                            if !spec.is_windowed {
                                if spec.exceeds_count(cnt) {
                                    cur.qual_origins[c_slot].push(o_num);
                                }
                            } else if win_proven || cnt > spec.pigeonhole_bound {
                                cur.qual_origins[c_slot].push(o_num);
                            } else if spec.exceeds_count(cnt) {
                                if let Some(coarse) = coarse_opt.as_ref() {
                                    if spec.exceeds_count(u64::from(coarse.max_window_upper_bound(
                                        spec.window.width,
                                        spec.window.height,
                                    ))) {
                                        cur.qual_origins[c_slot].push(o_num);
                                    }
                                } else {
                                    cur.qual_origins[c_slot].push(o_num);
                                }
                            }
                        }
                    }
                    self.scratch_tile_counts = tile_counts;
                    if opp_lo < opp_hi && cur.qual_origins.iter().any(|q| !q.is_empty()) {
                        cur.chg_opp_bits.resize(words, 0);
                        cur.chg_opp_bits[opp_lo..opp_hi]
                            .copy_from_slice(&self.scratch_chg_opp[opp_lo..opp_hi]);
                        if all_ycbcr8_aligned && !far_any_buf.is_empty() {
                            cur.chg_opp_bits[eff_lo..eff_hi].copy_from_slice(&far_any_buf);
                        }
                        cur.chg_min_w = opp_lo;
                        cur.chg_max_w = opp_hi;
                        cur.has_chg_opp = true;
                    }
                    self.scratch_far_any = far_any_buf;
                }
            }
        }

        // Evict frames older than `w_from` before inserting `cur` (window_from is non-decreasing).
        while self.ring.front().is_some_and(|e| e.number < w_from) {
            if let Some(mut evicted) = self.ring.pop_front() {
                evicted.recycle_reset();
                self.spares.push(evicted);
            }
        }
        self.ring.push_back(cur);

        // Certify every candidate check scheduled at `number`.
        if self.check_cursor < self.checks.len() && self.checks[self.check_cursor].number == number
        {
            let mut union_built = false;
            let mut union_count = 0_u64;
            let mut union_coarse: Option<CoarseTiles> = None;

            while self.check_cursor < self.checks.len()
                && self.checks[self.check_cursor].number == number
            {
                let check = self.checks[self.check_cursor];
                self.check_cursor += 1;
                let spec = self.cohorts[check.cohort_slot];

                // Check 1 (O(W) ~ 20 ns): qualifying date count `D_qual(T).len() < k_break`.
                // Run BEFORE `rebuild_union_red_bits` so frames with fewer than `k_break`
                // qualifying dates certify in nanoseconds without ORing 25 full red bitsets.
                let d_qual: Vec<usize> = self
                    .ring
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| {
                        e.number > w_from
                            && e.qual_origins[check.cohort_slot]
                                .iter()
                                .any(|&o| o >= w_from)
                    })
                    .map(|(pos, _)| pos)
                    .collect();
                if d_qual.len() < check.k_break {
                    continue;
                }

                // Check 2: exact bitmask union `|U(T)| <= limit` (whole-frame or `CoarseTiles`
                // windowed bound) -> count_true(T) == 0.
                if !check.tight_ub_exact {
                    if !union_built {
                        union_count = self.rebuild_union_red_bits(words);
                        union_built = true;
                    }
                    if !spec.exceeds_count(union_count) {
                        continue;
                    }
                    if spec.is_windowed && union_count <= spec.pigeonhole_bound {
                        let coarse = union_coarse.get_or_insert_with(|| {
                            let mut tile_counts = core::mem::take(&mut self.scratch_tile_counts);
                            let c = coarse_tiles_from_word_fn(
                                self.frame_size,
                                0,
                                words,
                                |w| self.union_red_bits[w],
                                &mut tile_counts,
                            );
                            self.scratch_tile_counts = tile_counts;
                            c
                        });
                        if !spec.exceeds_count(u64::from(
                            coarse.max_window_upper_bound(spec.window.width, spec.window.height),
                        )) {
                            continue;
                        }
                    }
                }

                // Check 3: frame-level DAG longest chain + bit-sliced pre-filter + restricted per-pixel DP over `d_qual`.
                if self.certify_restricted_dp(check, w_from, &d_qual, bands) {
                    if check.k_break == 1 {
                        // `certify_restricted_dp` proved that the union of ALL `(d, o)` in
                        // `(w_from..=number]` with `o >= w_from` has `<= max_ok` pixels in every
                        // window (or whole frame). Hence each individual `(d, o)` also has
                        // `<= max_ok` and can never belong to any qualifying cohort at `T' >= T`.
                        for &d_pos in &d_qual {
                            self.ring[d_pos].qual_origins[check.cohort_slot]
                                .retain(|&o| o < w_from);
                        }
                    }
                    continue;
                }
                self.max_uncertified = self.max_uncertified.max(number);
                self.failed_checks.push(check);
            }
        }
    }

    fn rebuild_union_red_bits(&mut self, words: usize) -> u64 {
        if self.union_red_bits.len() != words {
            self.union_red_bits.resize(words, 0);
        }
        self.union_red_bits.fill(0);
        for e in &self.ring {
            if e.any_red {
                for (dst, &src) in self.union_red_bits[e.red_min_w..e.red_max_w]
                    .iter_mut()
                    .zip(&e.red_bits[e.red_min_w..e.red_max_w])
                {
                    *dst |= src;
                }
            }
        }
        self.union_red_bits
            .iter()
            .map(|w| u64::from(w.count_ones()))
            .sum()
    }

    /// Runs the Theorem 2C frame-level DAG bound, 64-wide bit-sliced DP pre-filter, and restricted
    /// per-pixel alternation DP over `d_qual` for `check`. Returns `true` iff
    /// `|{i : dp_restricted(i, W_T) >= check.k_break}| <= limit` (or no window exceeds `limit`).
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "frame-level DAG bound, parallel 64-wide bit-sliced DP pre-filter, and restricted per-pixel chromaticity DP"
    )]
    fn certify_restricted_dp(
        &mut self,
        check: CandidateCheck,
        w_from: FrameNumber,
        d_qual: &[usize],
        bands: &Bands,
    ) -> bool {
        let ring_len = self.ring.len();
        if ring_len == 0 || ring_len > 256 {
            return false;
        }
        let width = self.frame_size.width;
        let height = self.frame_size.height;
        let pixels = width * height;
        let words = pixels.div_ceil(64);
        let spec = self.cohorts[check.cohort_slot];
        let k_usize = check.k_break;
        let k_break = u8::try_from(k_usize).unwrap_or(u8::MAX);
        if k_usize == 0 {
            return false;
        }

        // Precompute `(d_pos, Vec<o_pos>)` pairs in ring coordinates.
        let base_num = self.ring[0].number;
        let qual_steps: Vec<(usize, Vec<usize>)> = d_qual
            .iter()
            .filter_map(|&d_pos| {
                if d_pos == 0 {
                    return None;
                }
                let o_positions: Vec<usize> = self.ring[d_pos].qual_origins[check.cohort_slot]
                    .iter()
                    .filter(|&&o| o >= w_from && o >= base_num)
                    .filter_map(|&o| {
                        let guess = (o - base_num) as usize;
                        if self.ring.get(guess).is_some_and(|f| f.number == o) {
                            Some(guess)
                        } else {
                            self.ring.iter().position(|f| f.number == o)
                        }
                    })
                    .filter(|&o_pos| o_pos < d_pos)
                    .collect();
                (!o_positions.is_empty()).then_some((d_pos, o_positions))
            })
            .collect();
        if qual_steps.len() < k_usize {
            return true;
        }

        // Frame-level DAG longest-chain upper bound (`O(W^2)` ~ 50 ns, zero pixel work).
        let mut dag_dp = [0_u8; 256];
        let mut dag_filled = 0_usize;
        let mut dag_max = 0_u8;
        for (d_pos, o_positions) in &qual_steps {
            let d_pos = *d_pos;
            while dag_filled < d_pos {
                let next = dag_filled + 1;
                dag_dp[next] = dag_dp[dag_filled];
                dag_filled = next;
            }
            let mut best = dag_dp[d_pos];
            for &o_pos in o_positions {
                best = best.max(dag_dp[o_pos].saturating_add(1));
            }
            dag_dp[d_pos] = best;
            dag_max = dag_max.max(best);
        }
        if dag_max < k_break {
            return true;
        }

        let Some(max_ok) = spec.max_ok else {
            return false;
        };

        // Stage 1: 64-wide bit-sliced DP pre-filter over `chg_opp_bits` & `far_non_red_bits`.
        // Any pixel reaching `dp_restricted >= k_break` MUST reach `dp_bitslice >= k_break`.
        let mut dp_lo = words;
        let mut dp_hi = 0_usize;
        for (d_pos, _) in &qual_steps {
            let f = &self.ring[*d_pos];
            if f.has_chg_opp {
                dp_lo = dp_lo.min(f.chg_min_w);
                dp_hi = dp_hi.max(f.chg_max_w);
            } else {
                dp_lo = 0;
                dp_hi = words;
                break;
            }
        }
        if dp_lo >= dp_hi {
            return true;
        }

        let mut cand_k_bits = core::mem::take(&mut self.scratch_cand_k);
        if cand_k_bits.len() != words {
            cand_k_bits.resize(words, 0);
        }
        cand_k_bits.fill(0);
        let fuse_dp_tiles = spec.is_windowed && width.is_multiple_of(64);
        let tw_dp = width / COARSE_TILE;
        let words_per_row_dp = width / 64;
        let (cand_k_pop, dp_tile_parts): (u64, Vec<(usize, Vec<u32>)>) = {
            let ring_red: Vec<Option<&[u64]>> = self
                .ring
                .iter()
                .map(|f| f.any_red.then_some(f.red_bits.as_slice()))
                .collect();
            let ring_fnr: Vec<Option<&[u64]>> = self
                .ring
                .iter()
                .map(|f| f.has_far_non_red.then_some(f.far_non_red_bits.as_slice()))
                .collect();
            let ring_chg: Vec<Option<&[u64]>> = self
                .ring
                .iter()
                .map(|f| f.has_chg_opp.then_some(f.chg_opp_bits.as_slice()))
                .collect();
            let ring_red_ref = ring_red.as_slice();
            let ring_fnr_ref = ring_fnr.as_slice();
            let ring_chg_ref = ring_chg.as_slice();
            let steps_ref = qual_steps.as_slice();
            let num_steps = steps_ref.len();
            let mut prev_step_for_pos = [0_usize; 256];
            let mut cur_step_cnt = 0_usize;
            for (pos, dst) in prev_step_for_pos.iter_mut().enumerate().take(ring_len) {
                if cur_step_cnt < num_steps && steps_ref[cur_step_cnt].0 == pos {
                    cur_step_cnt += 1;
                }
                *dst = cur_step_cnt;
            }
            let mut used_flags = [false; 256];
            for (d_pos, o_positions) in steps_ref {
                used_flags[*d_pos] = true;
                for &o_pos in o_positions {
                    used_flags[o_pos] = true;
                }
            }
            let used_positions: Vec<usize> = (0..ring_len).filter(|&p| used_flags[p]).collect();
            let used_positions_ref = used_positions.as_slice();
            let prev_step_ref = &prev_step_for_pos;

            let run_bitslice_chunk = |w0: usize, out_chunk: &mut [u64]| -> (u64, usize, Vec<u32>) {
                let mut ge_step = vec![0_u64; (num_steps + 1) * k_usize];
                let mut w_red = [0_u64; 256];
                let mut w_fnr = [0_u64; 256];
                let (ty0, mut ltc) = if fuse_dp_tiles && !out_chunk.is_empty() {
                    let first_r = w0 / words_per_row_dp;
                    let last_r = (w0 + out_chunk.len() - 1) / words_per_row_dp;
                    let ty0 = first_r >> 4;
                    (ty0, vec![0_u32; ((last_r >> 4) - ty0 + 1) * tw_dp])
                } else {
                    (0, Vec::new())
                };
                let mut row = if fuse_dp_tiles {
                    w0 / words_per_row_dp
                } else {
                    0
                };
                let mut col_w = if fuse_dp_tiles {
                    w0 % words_per_row_dp
                } else {
                    0
                };
                let mut pop = 0_u64;
                for (off, dst) in out_chunk.iter_mut().enumerate() {
                    let w_idx = w0 + off;
                    let mut active = 0_u64;
                    for (d_pos, _) in steps_ref {
                        let d_chg = ring_chg_ref[*d_pos].map_or(u64::MAX, |b| b[w_idx]);
                        active |= d_chg;
                        if active == u64::MAX {
                            break;
                        }
                    }
                    if active == 0 {
                        *dst = 0;
                    } else {
                        for &pos in used_positions_ref {
                            let r = ring_red_ref[pos].map_or(0, |b| b[w_idx]);
                            let f = ring_fnr_ref[pos].map_or(!r, |b| b[w_idx]);
                            w_red[pos] = r;
                            w_fnr[pos] = f;
                        }
                        ge_step[..k_usize].fill(0);
                        let mut reached = 0_u64;
                        for (s, (d_pos, o_positions)) in steps_ref.iter().enumerate() {
                            let prev_off = s * k_usize;
                            let cur_off = (s + 1) * k_usize;
                            ge_step.copy_within(prev_off..prev_off + k_usize, cur_off);
                            let d_chg =
                                ring_chg_ref[*d_pos].map_or(u64::MAX, |b| b[w_idx]) & !reached;
                            if d_chg == 0 {
                                continue;
                            }
                            let d_red = w_red[*d_pos];
                            let d_fnr = w_fnr[*d_pos];
                            for &o_pos in o_positions {
                                let opp = d_chg & ((d_red & w_fnr[o_pos]) | (d_fnr & w_red[o_pos]));
                                if opp == 0 {
                                    continue;
                                }
                                let o_off = prev_step_ref[o_pos] * k_usize;
                                ge_step[cur_off] |= opp;
                                if o_off > 0 {
                                    for lev in 1..k_usize {
                                        ge_step[cur_off + lev] |= opp & ge_step[o_off + lev - 1];
                                    }
                                }
                            }
                            reached |= ge_step[cur_off + k_usize - 1];
                            if reached == active {
                                break;
                            }
                        }
                        *dst = reached;
                        if reached != 0 {
                            if fuse_dp_tiles {
                                let ty_off = ((row >> 4) - ty0) * tw_dp + (col_w << 2);
                                let c0 = (reached & 0xFFFF).count_ones();
                                let c1 = ((reached >> 16) & 0xFFFF).count_ones();
                                let c2 = ((reached >> 32) & 0xFFFF).count_ones();
                                let c3 = (reached >> 48).count_ones();
                                ltc[ty_off] += c0;
                                ltc[ty_off + 1] += c1;
                                ltc[ty_off + 2] += c2;
                                ltc[ty_off + 3] += c3;
                                pop += u64::from(c0 + c1 + c2 + c3);
                            } else {
                                pop += u64::from(reached.count_ones());
                            }
                        }
                    }
                    if fuse_dp_tiles {
                        col_w += 1;
                        if col_w == words_per_row_dp {
                            col_w = 0;
                            row += 1;
                        }
                    }
                }
                (pop, ty0, ltc)
            };

            let span = dp_hi - dp_lo;
            if bands.is_single_threaded() || span <= 128 {
                let (pop, ty0, ltc) = run_bitslice_chunk(dp_lo, &mut cand_k_bits[dp_lo..dp_hi]);
                let parts = if fuse_dp_tiles && pop > 0 {
                    vec![(ty0, ltc)]
                } else {
                    Vec::new()
                };
                (pop, parts)
            } else {
                let target_chunks = bands.thread_count().saturating_mul(2).max(1);
                let chunk_words = span.div_ceil(target_chunks).clamp(64, 1024);
                let jobs: Vec<(usize, &mut [u64])> = cand_k_bits[dp_lo..dp_hi]
                    .chunks_mut(chunk_words)
                    .enumerate()
                    .map(|(ci, slice)| (dp_lo + ci * chunk_words, slice))
                    .collect();
                let mut total_pop = 0_u64;
                let mut parts = Vec::new();
                for (pop, ty0, ltc) in bands.run(jobs, |(w0, slice)| run_bitslice_chunk(w0, slice))
                {
                    total_pop += pop;
                    if fuse_dp_tiles && pop > 0 {
                        parts.push((ty0, ltc));
                    }
                }
                (total_pop, parts)
            }
        };

        if !spec.exceeds_count(cand_k_pop) {
            self.scratch_cand_k = cand_k_bits;
            return true;
        }

        // Spatial `CoarseTiles` + exact `Integral` early-cert + hot-tile masking on `cand_k_bits`
        // for windowed cohorts: if `cand_k_bits` already has no window exceeding `max_ok`, certify
        // immediately without running per-pixel chromaticity DP!
        if spec.is_windowed {
            let mut tile_counts = core::mem::take(&mut self.scratch_tile_counts);
            let coarse = if fuse_dp_tiles {
                let th_dp = height.div_ceil(COARSE_TILE);
                tile_counts.clear();
                tile_counts.resize(tw_dp * th_dp, 0);
                for (ty0, ltc) in dp_tile_parts {
                    let dst_base = ty0 * tw_dp;
                    for (off, &c) in ltc.iter().enumerate() {
                        if c != 0 {
                            tile_counts[dst_base + off] += c;
                        }
                    }
                }
                CoarseTiles::from_flat_counts(width, height, &tile_counts)
            } else {
                coarse_tiles_from_word_fn(
                    self.frame_size,
                    dp_lo,
                    dp_hi,
                    |w| cand_k_bits[w],
                    &mut tile_counts,
                )
            };
            let exceeds_u32 = |c: u32| spec.exceeds_count(u64::from(c));
            let cert_from_cand =
                match coarse.any_window_exceeds(spec.window.width, spec.window.height, exceeds_u32)
                {
                    Some(false) => true,
                    Some(true) => false,
                    None => {
                        if let Some(crop) = coarse.candidate_pixels_any_exceeds(
                            spec.window.width,
                            spec.window.height,
                            exceeds_u32,
                        ) {
                            let c_left = crop.left as usize;
                            let c_top = crop.top as usize;
                            let crop_w = (crop.right as usize) - c_left;
                            let crop_h = (crop.bottom as usize) - c_top;
                            let serial_int = Bands::new(width);
                            let int_bands = if crop_w.saturating_mul(crop_h) <= 500_000 {
                                &serial_int
                            } else {
                                bands
                            };
                            let mut integral = core::mem::take(&mut self.scratch_integral);
                            integral.fill_coords(crop_w, crop_h, int_bands, |x, y| {
                                let px = (c_top + y) * width + (c_left + x);
                                ((cand_k_bits[px >> 6] >> (px & 63)) & 1) != 0
                            });
                            let cert = !integral.any_window_exceeds(
                                spec.window.width,
                                spec.window.height,
                                None,
                                int_bands,
                                exceeds_u32,
                            );
                            self.scratch_integral = integral;
                            cert
                        } else {
                            true
                        }
                    }
                };
            if cert_from_cand {
                self.scratch_tile_counts = tile_counts;
                self.scratch_cand_k = cand_k_bits;
                return true;
            }
            if width.is_multiple_of(64)
                && let Some(masks) = candidate_tile_word_masks(
                    self.frame_size,
                    &tile_counts,
                    core::slice::from_ref(&spec),
                )
            {
                let words_per_row = width / 64;
                let mut row = dp_lo / words_per_row;
                let mut col_w = dp_lo % words_per_row;
                for slot in &mut cand_k_bits[dp_lo..dp_hi] {
                    if *slot != 0 {
                        *slot &= masks[(row >> 4) * words_per_row + col_w];
                    }
                    col_w += 1;
                    if col_w == words_per_row {
                        col_w = 0;
                        row += 1;
                    }
                }
            }
            self.scratch_tile_counts = tile_counts;
        }

        // Tighten `[dp_lo, dp_hi)` to actual surviving words in `cand_k_bits`.
        while dp_lo < dp_hi && cand_k_bits[dp_lo] == 0 {
            dp_lo += 1;
        }
        while dp_hi > dp_lo && cand_k_bits[dp_hi - 1] == 0 {
            dp_hi -= 1;
        }
        if dp_lo >= dp_hi {
            self.scratch_cand_k = cand_k_bits;
            return true;
        }

        let use_bt709_fifth = self.photometer.primaries() == crate::colour::Primaries::Bt709
            && self.distance.numerator == 1
            && self.distance.denominator == 5;
        let safe_y_dp: Option<(&'static SparseTable8, Arc<SafeNonRedTable>)> = if use_bt709_fifth {
            let found = self.ring.back().and_then(|f| {
                let raw = f.raw_frame.as_deref()?;
                if !frame_supports_sparse_ycbcr(raw) {
                    return None;
                }
                let fmt = raw.format();
                let tbl = SparseTable8::for_matrix_range(fmt.colour.matrix, fmt.colour.range)?;
                Some((fmt.colour.matrix, fmt.colour.range, tbl))
            });
            found.map(|(m, r, tbl)| {
                (
                    tbl,
                    Self::safe_non_red_table_for(
                        &mut self.cached_safe_non_red,
                        &self.table_256,
                        m,
                        r,
                        tbl,
                    ),
                )
            })
        } else {
            None
        };
        let safe_y_dp_ref: Option<(&'static SparseTable8, &[u8; 65536])> = safe_y_dp
            .as_ref()
            .map(|(tbl, arc)| (*tbl, arc.unsafe_y.as_ref()));
        let ring_ref = &self.ring;
        let sources: Vec<Option<PixelSource<'_>>> =
            ring_ref.iter().map(CertFrame::try_pixel_source).collect();
        let sources_ref = sources.as_slice();
        let cand_ref = cand_k_bits.as_slice();
        let photometer = &*self.photometer;
        let table_256 = &self.table_256;
        let uvd_lut = self.uvd_lut.as_deref();
        let distance = self.distance;
        let steps_ref = qual_steps.as_slice();
        let early_exit_limit = spec.pigeonhole_bound;
        let use_bt709_fifth_fast = use_bt709_fifth && table_256[255] < (1_u32 << 24);
        let global_over = AtomicU64::new(0);
        let global_over_ref = &global_over;

        // 2×2 coarse-cell early-exit for windowed DP: if any 2×2 coarse cell (fits inside
        // `spec.window`) accumulates `> max_ok` pixels with `dp >= k_break`, certification fails
        // immediately without evaluating the rest of the frame.
        let win_w = usize::try_from(spec.window.width)
            .unwrap_or(width)
            .min(width);
        let win_h = usize::try_from(spec.window.height)
            .unwrap_or(height)
            .min(height);
        let cell_w = if spec.is_windowed {
            ((win_w / 2) / COARSE_TILE) * COARSE_TILE
        } else {
            0
        };
        let cell_h = if spec.is_windowed {
            ((win_h / 2) / COARSE_TILE) * COARSE_TILE
        } else {
            0
        };
        let grid_w = if cell_w >= COARSE_TILE {
            width.div_ceil(cell_w)
        } else {
            0
        };
        let grid_h = if cell_h >= COARSE_TILE {
            height.div_ceil(cell_h)
        } else {
            0
        };
        let grid_len = grid_w.saturating_mul(grid_h);
        let use_cell_exit = spec.is_windowed
            && cell_w >= COARSE_TILE
            && cell_h >= COARSE_TILE
            && cell_w.saturating_mul(2) <= win_w
            && cell_h.saturating_mul(2) <= win_h
            && grid_len > 0
            && u16::try_from(grid_len).is_ok();
        let proven_fail = AtomicBool::new(false);
        let proven_fail_ref = &proven_fail;
        let global_cell_counts: Vec<AtomicU32> = if use_cell_exit {
            (0..grid_len).map(|_| AtomicU32::new(0)).collect()
        } else {
            Vec::new()
        };
        let global_cell_counts_ref = global_cell_counts.as_slice();

        let mut over_bits = core::mem::take(&mut self.scratch_over_bits);
        if spec.is_windowed {
            if over_bits.len() != words {
                over_bits.resize(words, 0);
            }
            over_bits.fill(0);
        }

        let eval_chunk = |w0: usize, w1: usize, over_chunk: &mut [u64]| {
            let mut local_over = 0_u64;
            let mut cache = BeyondCache::new();
            let mut dp = [0_u8; 256];
            let mut touched_cells = [(0_u16, 0_u16); 32];
            let mut touched_len = 0_usize;
            let mut last_cell = u16::MAX;
            let mut last_cell_pos = 0_usize;
            let flush_cells = |touched_cells: &mut [(u16, u16); 32],
                               touched_len: &mut usize,
                               last_cell: &mut u16|
             -> bool {
                if !use_cell_exit || *touched_len == 0 {
                    return false;
                }
                for &(cid, delta) in &touched_cells[..*touched_len] {
                    let _ = global_cell_counts_ref[usize::from(cid)]
                        .fetch_add(u32::from(delta), Ordering::Relaxed);
                }
                let mut exceeded = false;
                'chk: for &(cid, _) in &touched_cells[..*touched_len] {
                    let cid_u = usize::from(cid);
                    let gy = cid_u / grid_w;
                    let gx = cid_u - gy * grid_w;
                    let by_lo = gy.saturating_sub(1);
                    let by_hi = gy.min(grid_h.saturating_sub(1));
                    let bx_lo = gx.saturating_sub(1);
                    let bx_hi = gx.min(grid_w.saturating_sub(1));
                    for by in by_lo..=by_hi {
                        let two_y = by + 1 < grid_h;
                        let row0 = by * grid_w;
                        let row1 = row0 + grid_w;
                        for bx in bx_lo..=bx_hi {
                            let two_x = bx + 1 < grid_w;
                            let mut sum = u64::from(
                                global_cell_counts_ref[row0 + bx].load(Ordering::Relaxed),
                            );
                            if two_x {
                                sum += u64::from(
                                    global_cell_counts_ref[row0 + bx + 1].load(Ordering::Relaxed),
                                );
                            }
                            if two_y {
                                sum += u64::from(
                                    global_cell_counts_ref[row1 + bx].load(Ordering::Relaxed),
                                );
                                if two_x {
                                    sum += u64::from(
                                        global_cell_counts_ref[row1 + bx + 1]
                                            .load(Ordering::Relaxed),
                                    );
                                }
                            }
                            if sum > max_ok {
                                proven_fail_ref.store(true, Ordering::Relaxed);
                                exceeded = true;
                                break 'chk;
                            }
                        }
                    }
                }
                *touched_len = 0;
                *last_cell = u16::MAX;
                exceeded
            };
            for (off, &u_word) in cand_ref[w0..w1].iter().enumerate() {
                if off.is_multiple_of(8) {
                    if use_cell_exit && proven_fail_ref.load(Ordering::Relaxed) {
                        return;
                    }
                    if local_over > 0 {
                        let prev = global_over_ref.fetch_add(local_over, Ordering::Relaxed);
                        if prev.saturating_add(local_over) > early_exit_limit {
                            return;
                        }
                        local_over = 0;
                        if flush_cells(&mut touched_cells, &mut touched_len, &mut last_cell) {
                            return;
                        }
                    } else if global_over_ref.load(Ordering::Relaxed) > early_exit_limit {
                        return;
                    }
                }
                let mut u = u_word;
                if u == 0 {
                    continue;
                }
                let w_idx = w0 + off;
                let base = w_idx * 64;
                let mut row = base / width;
                let mut col = base % width;
                let mut prev_bit = 0_usize;
                let mut over_w = 0_u64;
                while u != 0 {
                    let bit = u.trailing_zeros() as usize;
                    u &= u - 1;
                    col += bit - prev_bit;
                    prev_bit = bit;
                    while col >= width {
                        col -= width;
                        row += 1;
                    }
                    let i = base + bit;
                    dp[..ring_len].fill(0);
                    let mut filled = 0_usize;
                    let mut reached = false;
                    for (d_pos, o_positions) in steps_ref {
                        let d_pos = *d_pos;
                        let cur = &ring_ref[d_pos];
                        if cur.has_chg_opp && ((cur.chg_opp_bits[w_idx] >> bit) & 1) == 0 {
                            continue;
                        }
                        let is_red_d = cur.any_red && ((cur.red_bits[w_idx] >> bit) & 1) != 0;
                        if !is_red_d
                            && cur.has_far_non_red
                            && ((cur.far_non_red_bits[w_idx] >> bit) & 1) == 0
                        {
                            continue;
                        }
                        while filled < d_pos {
                            let next = filled + 1;
                            dp[next] = dp[filled];
                            filled = next;
                        }
                        let cur_src = sources_ref[d_pos].expect("d_pos has pixel source");
                        if !is_red_d
                            && !cur.has_far_non_red
                            && let (Some((stbl, safe_y)), PixelSource::YCbCr8(cv)) =
                                (safe_y_dp_ref, cur_src)
                            && core::ptr::eq(cv.table, stbl)
                        {
                            let (cy, ccb, ccr) = cv.ycbcr_at(i, row, col);
                            if cy < safe_y[(usize::from(ccb) << 8) | usize::from(ccr)] {
                                continue;
                            }
                        }
                        let prev_src = sources_ref[d_pos - 1].expect("d_pos - 1 has pixel source");
                        let Some(cur_rgb) = cur_src.rgb8_if_changed(prev_src, i, row, col) else {
                            continue;
                        };
                        let cur_uvd = if let Some(lut) = uvd_lut {
                            let uvd = lut.uvd32(cur_rgb);
                            if uvd[2] == 0 {
                                continue;
                            }
                            if !is_red_d
                                && cur_rgb[0] > cur_rgb[1]
                                && cur_rgb[0] > cur_rgb[2]
                                && bt709_within_fifth_of_saturated_red_from_lin(
                                    table_256[usize::from(cur_rgb[0])],
                                    table_256[usize::from(cur_rgb[1])],
                                    table_256[usize::from(cur_rgb[2])],
                                )
                            {
                                continue;
                            }
                            uvd
                        } else if use_bt709_fifth_fast {
                            let rl = table_256[usize::from(cur_rgb[0])];
                            let gl = table_256[usize::from(cur_rgb[1])];
                            let bl = table_256[usize::from(cur_rgb[2])];
                            if (rl | gl | bl) == 0 {
                                continue;
                            }
                            if !is_red_d
                                && cur_rgb[0] > cur_rgb[1]
                                && cur_rgb[0] > cur_rgb[2]
                                && bt709_within_fifth_of_saturated_red_from_lin(rl, gl, bl)
                            {
                                continue;
                            }
                            bt709_uvd32_from_lin(rl, gl, bl)
                        } else {
                            if is_zero_light_rgb8(cur_rgb, table_256) {
                                continue;
                            }
                            if !is_red_d
                                && use_bt709_fifth
                                && cur_rgb[0] > cur_rgb[1]
                                && cur_rgb[0] > cur_rgb[2]
                                && red::within_fifth_of_saturated_red_8(
                                    photometer, table_256, distance, cur_rgb,
                                )
                            {
                                continue;
                            }
                            [0, 0, 0]
                        };
                        let mut best = dp[d_pos];
                        for &o_pos in o_positions {
                            let cand_val = dp[o_pos].saturating_add(1);
                            if cand_val <= best {
                                continue;
                            }
                            let o_frame = &ring_ref[o_pos];
                            let is_red_o =
                                o_frame.any_red && ((o_frame.red_bits[w_idx] >> bit) & 1) != 0;
                            if is_red_d == is_red_o {
                                continue;
                            }
                            if is_red_d
                                && o_frame.has_far_non_red
                                && ((o_frame.far_non_red_bits[w_idx] >> bit) & 1) == 0
                            {
                                continue;
                            }
                            let o_src = sources_ref[o_pos].expect("o_pos has pixel source");
                            if is_red_d
                                && !o_frame.has_far_non_red
                                && let (Some((stbl, safe_y)), PixelSource::YCbCr8(ov)) =
                                    (safe_y_dp_ref, o_src)
                                && core::ptr::eq(ov.table, stbl)
                            {
                                let (oy, ocb, ocr) = ov.ycbcr_at(i, row, col);
                                if oy < safe_y[(usize::from(ocb) << 8) | usize::from(ocr)] {
                                    continue;
                                }
                            }
                            if cur_src.raw_eq(o_src, i, row, col) {
                                continue;
                            }
                            let o_rgb = o_src.rgb8(i, row, col);
                            let is_far = if let Some(lut) = uvd_lut {
                                let o_uvd = lut.uvd32(o_rgb);
                                if o_uvd[2] == 0 {
                                    continue;
                                }
                                if is_red_d
                                    && o_rgb[0] > o_rgb[1]
                                    && o_rgb[0] > o_rgb[2]
                                    && bt709_within_fifth_of_saturated_red_from_lin(
                                        table_256[usize::from(o_rgb[0])],
                                        table_256[usize::from(o_rgb[1])],
                                        table_256[usize::from(o_rgb[2])],
                                    )
                                {
                                    continue;
                                }
                                match bt709_fifth_fast_pair_uvd(cur_uvd, o_uvd) {
                                    Some(sep) => sep,
                                    None => red::is_far_pair_8(
                                        photometer, table_256, distance, o_rgb, cur_rgb, &mut cache,
                                    ),
                                }
                            } else if use_bt709_fifth_fast {
                                let rl = table_256[usize::from(o_rgb[0])];
                                let gl = table_256[usize::from(o_rgb[1])];
                                let bl = table_256[usize::from(o_rgb[2])];
                                if (rl | gl | bl) == 0 {
                                    continue;
                                }
                                if is_red_d
                                    && o_rgb[0] > o_rgb[1]
                                    && o_rgb[0] > o_rgb[2]
                                    && bt709_within_fifth_of_saturated_red_from_lin(rl, gl, bl)
                                {
                                    continue;
                                }
                                let o_uvd = bt709_uvd32_from_lin(rl, gl, bl);
                                match bt709_fifth_fast_pair_uvd(cur_uvd, o_uvd) {
                                    Some(sep) => sep,
                                    None => red::is_far_pair_8(
                                        photometer, table_256, distance, o_rgb, cur_rgb, &mut cache,
                                    ),
                                }
                            } else {
                                if is_zero_light_rgb8(o_rgb, table_256) {
                                    continue;
                                }
                                if is_red_d
                                    && use_bt709_fifth
                                    && o_rgb[0] > o_rgb[1]
                                    && o_rgb[0] > o_rgb[2]
                                    && red::within_fifth_of_saturated_red_8(
                                        photometer, table_256, distance, o_rgb,
                                    )
                                {
                                    continue;
                                }
                                red::is_far_pair_8(
                                    photometer, table_256, distance, o_rgb, cur_rgb, &mut cache,
                                )
                            };
                            if is_far {
                                best = cand_val;
                                if best >= k_break {
                                    break;
                                }
                            }
                        }
                        dp[d_pos] = best;
                        if best >= k_break {
                            reached = true;
                            break;
                        }
                    }
                    if reached {
                        over_w |= 1_u64 << bit;
                        local_over += 1;
                        if use_cell_exit {
                            #[expect(
                                clippy::cast_possible_truncation,
                                reason = "grid_len <= u16::MAX checked by use_cell_exit"
                            )]
                            let cid = ((row / cell_h) * grid_w + (col / cell_w)) as u16;
                            if cid == last_cell {
                                touched_cells[last_cell_pos].1 += 1;
                            } else if let Some(pos) = touched_cells[..touched_len]
                                .iter()
                                .position(|&(id, _)| id == cid)
                            {
                                touched_cells[pos].1 += 1;
                                last_cell = cid;
                                last_cell_pos = pos;
                            } else if touched_len < touched_cells.len() {
                                touched_cells[touched_len] = (cid, 1);
                                last_cell = cid;
                                last_cell_pos = touched_len;
                                touched_len += 1;
                            } else {
                                let _ = global_cell_counts_ref[usize::from(cid)]
                                    .fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        if local_over >= 64 {
                            let prev = global_over_ref.fetch_add(local_over, Ordering::Relaxed);
                            if prev.saturating_add(local_over) > early_exit_limit {
                                return;
                            }
                            local_over = 0;
                            if flush_cells(&mut touched_cells, &mut touched_len, &mut last_cell) {
                                return;
                            }
                        }
                    }
                }
                if !over_chunk.is_empty() && over_w != 0 {
                    over_chunk[off] = over_w;
                }
            }
            if local_over > 0 {
                global_over_ref.fetch_add(local_over, Ordering::Relaxed);
            }
            let _ = flush_cells(&mut touched_cells, &mut touched_len, &mut last_cell);
        };

        let span_words = dp_hi - dp_lo;
        if bands.is_single_threaded() || span_words <= 128 {
            if spec.is_windowed {
                eval_chunk(dp_lo, dp_hi, &mut over_bits[dp_lo..dp_hi]);
            } else {
                eval_chunk(dp_lo, dp_hi, &mut []);
            }
        } else {
            let target_chunks = bands.thread_count().saturating_mul(2).max(1);
            let chunk_words = span_words.div_ceil(target_chunks).clamp(64, 1024);
            let num_chunks = span_words.div_ceil(chunk_words);
            if spec.is_windowed {
                let jobs: Vec<(usize, usize, &mut [u64])> = over_bits[dp_lo..dp_hi]
                    .chunks_mut(chunk_words)
                    .enumerate()
                    .map(|(ci, slice)| {
                        let w0 = dp_lo + ci * chunk_words;
                        let w1 = (w0 + slice.len()).min(dp_hi);
                        (w0, w1, slice)
                    })
                    .collect();
                let _ = bands.run(jobs, |(w0, w1, slice)| eval_chunk(w0, w1, slice));
            } else {
                let _ = bands.run((0..num_chunks).collect(), |ci| {
                    let w0 = dp_lo + ci * chunk_words;
                    let w1 = (w0 + chunk_words).min(dp_hi);
                    eval_chunk(w0, w1, &mut []);
                });
            }
        }
        self.scratch_cand_k = cand_k_bits;
        if use_cell_exit && proven_fail.into_inner() {
            self.scratch_over_bits = over_bits;
            return false;
        }
        let total_over = global_over.into_inner();
        if !spec.is_windowed {
            self.scratch_over_bits = over_bits;
            return !spec.exceeds_count(total_over);
        }
        if !spec.exceeds_count(total_over) {
            self.scratch_over_bits = over_bits;
            return true;
        }
        if total_over > spec.pigeonhole_bound {
            self.scratch_over_bits = over_bits;
            return false;
        }
        let mut tile_counts = core::mem::take(&mut self.scratch_tile_counts);
        let coarse = coarse_tiles_from_word_fn(
            self.frame_size,
            dp_lo,
            dp_hi,
            |w| over_bits[w],
            &mut tile_counts,
        );
        self.scratch_tile_counts = tile_counts;
        let exceeds_u32 = |c: u32| spec.exceeds_count(u64::from(c));
        let certified =
            match coarse.any_window_exceeds(spec.window.width, spec.window.height, exceeds_u32) {
                Some(false) => true,
                Some(true) => false,
                None => {
                    if let Some(crop) = coarse.candidate_pixels_any_exceeds(
                        spec.window.width,
                        spec.window.height,
                        exceeds_u32,
                    ) {
                        let c_left = crop.left as usize;
                        let c_top = crop.top as usize;
                        let crop_w = (crop.right as usize) - c_left;
                        let crop_h = (crop.bottom as usize) - c_top;
                        let mut integral = core::mem::take(&mut self.scratch_integral);
                        integral.fill_coords(crop_w, crop_h, bands, |x, y| {
                            let px = (c_top + y) * width + (c_left + x);
                            ((over_bits[px >> 6] >> (px & 63)) & 1) != 0
                        });
                        let ok = !integral.any_window_exceeds(
                            spec.window.width,
                            spec.window.height,
                            None,
                            bands,
                            exceeds_u32,
                        );
                        self.scratch_integral = integral;
                        ok
                    } else {
                        true
                    }
                }
            };
        self.scratch_over_bits = over_bits;
        certified
    }
}

#[derive(Debug)]
struct Level2BandState {
    first_row: usize,
    first_px: usize,
    prev_r: Vec<u8>,
    prev_g: Vec<u8>,
    prev_b: Vec<u8>,
    now_r: Vec<u8>,
    now_g: Vec<u8>,
    now_b: Vec<u8>,
    prev_red_bits: Vec<u64>,
    now_red_bits: Vec<u64>,
    prev_any_red: bool,
    changed_mask: Vec<u64>,
    rise_bits: Vec<u64>,
    fall_bits: Vec<u64>,
    dirty: bool,
    states: ShareStates,
    cache: BeyondCache,
}

/// Dedicated 100%-exact Pass-2 `OfcomTable` `RedShare8`-only runner for `1..=max_frame`.
struct Level2Runner {
    next_expected: FrameNumber,
    frame_size: FrameSize,
    photometer: Arc<Photometer>,
    table_256: [u32; 256],
    distance: ChromaticityDistance,
    single_tables: SharePairTables,
    band_states: Vec<Level2BandState>,
    cohorts: Vec<Cohorts>,
    /// Per deferred cohort slot: non-zero `(frame_number, count, area)` records.
    results: Vec<Vec<(FrameNumber, u32, Option<OverTheLimit>)>>,
}

impl core::fmt::Debug for Level2Runner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Level2Runner")
            .field("next_expected", &self.next_expected)
            .field("bands", &self.band_states.len())
            .field("cohorts", &self.cohorts.len())
            .finish_non_exhaustive()
    }
}

impl Level2Runner {
    fn new(
        _max_frame: FrameNumber,
        frame_size: FrameSize,
        deferred_cohorts: &[DeferredCohort],
        photometer: Arc<Photometer>,
        table_256: &[u32; 256],
        distance: ChromaticityDistance,
    ) -> Self {
        let single_tables = SharePairTables::new(
            table_256,
            table_256,
            &photometer,
            &photometer,
            distance,
            distance,
            true,
        );
        let width = frame_size.width;
        let height = frame_size.height;
        let num_bands = height.div_ceil(BAND_ROWS);
        let mut band_states = Vec::with_capacity(num_bands);
        for b in 0..num_bands {
            let first_row = b * BAND_ROWS;
            let rows = BAND_ROWS.min(height - first_row);
            let len = rows * width;
            let blocks = len.div_ceil(64);
            let mut states = ShareStates::default();
            states.init_eight_own(len, &[]);
            band_states.push(Level2BandState {
                first_row,
                first_px: first_row * width,
                prev_r: vec![0_u8; len],
                prev_g: vec![0_u8; len],
                prev_b: vec![0_u8; len],
                now_r: vec![0_u8; len],
                now_g: vec![0_u8; len],
                now_b: vec![0_u8; len],
                prev_red_bits: vec![0_u64; blocks],
                now_red_bits: vec![0_u64; blocks],
                prev_any_red: false,
                changed_mask: vec![0_u64; blocks],
                rise_bits: vec![0_u64; blocks],
                fall_bits: vec![0_u64; blocks],
                dirty: false,
                states,
                cache: BeyondCache::new(),
            });
        }
        let cohorts = deferred_cohorts
            .iter()
            .map(|c| Cohorts::new(c.settings))
            .collect();
        let results = vec![Vec::new(); deferred_cohorts.len()];
        Self {
            next_expected: 1,
            frame_size,
            photometer,
            table_256: *table_256,
            distance,
            single_tables,
            band_states,
            cohorts,
            results,
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "runs band-parallel OfcomTable RedShare8 detection and advances deferred Cohorts"
    )]
    fn push_frame(
        &mut self,
        number: FrameNumber,
        frame: &Frame,
        at: FrameTime,
        window_from: FrameNumber,
        deferred_cohorts: &[DeferredCohort],
        bands: &Bands,
    ) {
        debug_assert_eq!(number, self.next_expected);
        self.next_expected += 1;
        let table_256 = &self.table_256;
        let max_gb = red::compute_max_gb_for_red(table_256);
        let photometer = &*self.photometer;
        let distance = self.distance;
        let single_tables = &self.single_tables;
        let pixels = self.frame_size.width * self.frame_size.height;

        if number == 1 {
            bands.run(self.band_states.iter_mut().collect(), |bs| {
                crate::conversion::rgb_band_into_8_soa(
                    frame,
                    bs.first_row,
                    &mut bs.prev_r,
                    &mut bs.prev_g,
                    &mut bs.prev_b,
                );
                bs.prev_any_red = pack_red_bits_band(
                    &bs.prev_r,
                    &bs.prev_g,
                    &bs.prev_b,
                    table_256,
                    max_gb,
                    &mut bs.prev_red_bits,
                );
            });
            // Still advance cohorts on frame 1 (no events, maintains `live` invariant).
            let empty_bands: Vec<Vec<SparseRedEvent>> = Vec::new();
            for (slot, cohort) in self.cohorts.iter_mut().enumerate() {
                let merge_from = deferred_cohorts[slot]
                    .settings
                    .merge_interval
                    .map(|_| deferred_cohorts[slot].merge_froms[0]);
                cohort.advance_sparse_bands(
                    &empty_bands,
                    0,
                    pixels,
                    1,
                    Arrival {
                        at,
                        window_from,
                        merge_from,
                    },
                    self.frame_size,
                    bands,
                );
            }
            return;
        }

        let band_events: Vec<Vec<SparseRedEvent>> =
            bands.run(self.band_states.iter_mut().collect(), |bs| {
                crate::conversion::rgb_band_into_8_soa(
                    frame,
                    bs.first_row,
                    &mut bs.now_r,
                    &mut bs.now_g,
                    &mut bs.now_b,
                );
                let any_changed = build_changed_mask_band(
                    &bs.prev_r,
                    &bs.prev_g,
                    &bs.prev_b,
                    &bs.now_r,
                    &bs.now_g,
                    &bs.now_b,
                    &mut bs.changed_mask,
                );
                let mut events = Vec::new();
                if any_changed {
                    let now_any_red = pack_red_bits_band(
                        &bs.now_r,
                        &bs.now_g,
                        &bs.now_b,
                        table_256,
                        max_gb,
                        &mut bs.now_red_bits,
                    );
                    if bs.dirty {
                        bs.rise_bits.fill(0);
                        bs.fall_bits.fill(0);
                        bs.dirty = false;
                    }
                    let ShareStates::EightOwn {
                        hot,
                        origins,
                        cold,
                        min_ratio,
                        block_max_ratio,
                        block_dark_mask,
                        block_uv_mask,
                    } = &mut bs.states
                    else {
                        unreachable!("Level2BandState always uses EightOwn");
                    };
                    let mut band = red::ShareBand {
                        hot,
                        origins,
                        cold,
                        min_ratio,
                        block_max_ratio: Some(block_max_ratio.as_mut_slice()),
                        block_dark_mask: Some(block_dark_mask.as_mut_slice()),
                        block_uv_mask: Some(block_uv_mask.as_mut_slice()),
                        table: table_256,
                        flags: &[],
                        prev_flags: &[],
                        flags_bits: Some(&bs.now_red_bits),
                        prev_flags_bits: Some(&bs.prev_red_bits),
                        no_red_now: !now_any_red,
                        no_red_prev: !bs.prev_any_red,
                        photometer,
                        distance,
                        transitions: &mut [],
                        rise: Some(&mut bs.rise_bits),
                        fall: Some(&mut bs.fall_bits),
                    };
                    let any = red::share_single_with_tables_soa(
                        number,
                        &bs.prev_r,
                        &bs.prev_g,
                        &bs.prev_b,
                        &bs.now_r,
                        &bs.now_g,
                        &bs.now_b,
                        Some(&bs.changed_mask),
                        &mut band,
                        single_tables,
                        &mut bs.cache,
                    );
                    if any {
                        bs.dirty = true;
                        for (blk_i, (&rw, &fw)) in
                            bs.rise_bits.iter().zip(&bs.fall_bits).enumerate()
                        {
                            let mut w = rw | fw;
                            if w == 0 {
                                continue;
                            }
                            let base = blk_i * 64;
                            while w != 0 {
                                let off = w.trailing_zeros() as usize;
                                w &= w - 1;
                                let i = base + off;
                                let direction = if ((rw >> off) & 1) != 0 {
                                    Direction::Rising
                                } else {
                                    Direction::Falling
                                };
                                events.push(SparseRedEvent {
                                    pixel: bs.first_px + i,
                                    direction,
                                    origin_frame: origins[i],
                                    continuous_from: cold[i].continuous_from,
                                });
                            }
                        }
                    }
                    core::mem::swap(&mut bs.prev_r, &mut bs.now_r);
                    core::mem::swap(&mut bs.prev_g, &mut bs.now_g);
                    core::mem::swap(&mut bs.prev_b, &mut bs.now_b);
                    core::mem::swap(&mut bs.prev_red_bits, &mut bs.now_red_bits);
                    bs.prev_any_red = now_any_red;
                }
                events
            });

        let total_events: usize = band_events.iter().map(Vec::len).sum();
        for (slot, cohort) in self.cohorts.iter_mut().enumerate() {
            let merge_from = deferred_cohorts[slot]
                .settings
                .merge_interval
                .map(|_| deferred_cohorts[slot].merge_froms[(number - 1) as usize]);
            cohort.advance_sparse_bands(
                &band_events,
                total_events,
                pixels,
                number,
                Arrival {
                    at,
                    window_from,
                    merge_from,
                },
                self.frame_size,
                bands,
            );
            if cohort.count > 0 || cohort.area.is_some() {
                self.results[slot].push((number, cohort.count, cohort.area));
            }
        }
    }
}

fn pack_red_bits_band(
    red_plane: &[u8],
    green_plane: &[u8],
    blue_plane: &[u8],
    table_256: &[u32; 256],
    max_gb: u8,
    out: &mut [u64],
) -> bool {
    let pixels = red_plane.len();
    let mut any = false;
    for (blk, slot) in out.iter_mut().enumerate() {
        let base = blk * 64;
        let len = (pixels - base).min(64);
        let mut word = 0_u64;
        for bit in 0..len {
            let idx = base + bit;
            let gv = green_plane[idx];
            let bv = blue_plane[idx];
            if gv <= max_gb && bv <= max_gb {
                let rv = red_plane[idx];
                if rv > gv && rv > bv {
                    let tr = u64::from(table_256[usize::from(rv)]);
                    let tgb = u64::from(table_256[usize::from(gv)])
                        + u64::from(table_256[usize::from(bv)]);
                    if tr > 0 && tr >= (tgb << 2) {
                        word |= 1_u64 << bit;
                    }
                }
            }
        }
        *slot = word;
        any |= word != 0;
    }
    any
}

fn build_changed_mask_band(
    pr: &[u8],
    pg: &[u8],
    pb: &[u8],
    nr: &[u8],
    ng: &[u8],
    nb: &[u8],
    out: &mut [u64],
) -> bool {
    let pixels = nr.len();
    let mut any = false;
    for (blk, slot) in out.iter_mut().enumerate() {
        let base = blk * 64;
        let len = (pixels - base).min(64);
        let mut w = 0_u64;
        for k in 0..len {
            let i = base + k;
            if pr[i] != nr[i] || pg[i] != ng[i] || pb[i] != nb[i] {
                w |= 1_u64 << k;
            }
        }
        *slot = w;
        any |= w != 0;
    }
    any
}

#[cfg(test)]
mod tests {
    use super::super::parallel::ParallelAnalyzer;
    use super::super::{Analysis, Analyzer, Offered, Verdict};
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::flash::red::ShareStates;
    use crate::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
    use crate::rule_set::{ISO_9241_391, OFCOM_ANNEX_1, RULE_SETS, RuleSet, WCAG_2_3_1};
    use crate::viewing_condition::ViewingCondition;
    use std::num::NonZeroUsize;

    fn sdr_rgb8_format(width: u32, height: u32) -> FrameFormat {
        FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        }
    }

    fn make_rgb_frame(
        width: u32,
        height: u32,
        pts: i64,
        fps: u32,
        pixel_fn: impl Fn(usize, usize) -> [u8; 3],
    ) -> Frame {
        let width_px = width as usize;
        let height_px = height as usize;
        let mut rgb = Vec::with_capacity(width_px * height_px * 3);
        for row in 0..height_px {
            for col in 0..width_px {
                let [red_v, green_v, blue_v] = pixel_fn(row, col);
                rgb.push(u16::from(red_v));
                rgb.push(u16::from(green_v));
                rgb.push(u16::from(blue_v));
            }
        }
        Frame::new(
            sdr_rgb8_format(width, height),
            Timestamp {
                pts,
                time_base: TimeBase::new(1, fps).expect("valid fps"),
            },
            Pixels::PackedRgb(rgb),
        )
        .expect("valid RGB8 frame")
    }

    fn run_eager(rules: &[RuleSet], frames: &[Frame]) -> Analysis {
        let mut direct =
            Analyzer::new(rules, ViewingCondition::Default, *frames[0].format()).expect("direct");
        for f in frames {
            direct.push(f).expect("push");
        }
        direct.finish().expect("finish")
    }

    type StretchList = Vec<(u64, u64)>;

    /// Runs `ParallelAnalyzer` with `window.budget = 0` (forcing external replay) using
    /// `allow_retry` + sequential `replay_stretches` / `retry_stretches`, returning
    /// `(analysis, level1_stretches, retry_stretches)`.
    fn run_parallel_seq_retry(
        rules: &[RuleSet],
        frames: &[Frame],
        threads: usize,
    ) -> (Analysis, StretchList, StretchList) {
        let mut parallel = ParallelAnalyzer::new(
            rules,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(threads).expect("threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        parallel
            .feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();
        let stretches = parallel.replay_stretches(None);
        for &(first, last) in &stretches {
            for pos in first..=last {
                parallel.replay(pos, &frames[usize::try_from(pos).expect("small pos")]);
                if parallel.replay_needs_retry() {
                    break;
                }
            }
        }
        let mut retries_all = Vec::new();
        loop {
            let retry = parallel.retry_stretches();
            if retry.is_empty() {
                break;
            }
            retries_all.extend_from_slice(&retry);
            for (first, last) in retry {
                for pos in first..=last {
                    parallel.replay(pos, &frames[usize::try_from(pos).expect("small pos")]);
                    if parallel.replay_needs_retry() {
                        break;
                    }
                }
            }
        }
        let got = parallel.finish(None).expect("finish").expect("resolved");
        (got, stretches, retries_all)
    }

    /// Runs `ParallelAnalyzer` through `replay_parallel` (`workers = 2`, `threads = 8`) with
    /// `window.budget = 0`.
    fn run_parallel_readers(rules: &[RuleSet], frames: &[Frame]) -> Analysis {
        let mut parallel = ParallelAnalyzer::new(
            rules,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(8).expect("8 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        parallel
            .feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.allow_retry();
        let handled = parallel.replay_parallel(
            None,
            2,
            || (),
            |(), first, last, _ts, need, emit| {
                for pos in first..=last {
                    let f =
                        need(pos).then(|| frames[usize::try_from(pos).expect("small pos")].clone());
                    if !emit(pos, f) {
                        break;
                    }
                }
            },
        );
        if !handled {
            let stretches = parallel.replay_stretches(None);
            for (first, last) in stretches {
                for pos in first..=last {
                    parallel.replay(pos, &frames[usize::try_from(pos).expect("small pos")]);
                }
            }
            loop {
                let retry = parallel.retry_stretches();
                if retry.is_empty() {
                    break;
                }
                for (first, last) in retry {
                    for pos in first..=last {
                        parallel.replay(pos, &frames[usize::try_from(pos).expect("small pos")]);
                    }
                }
            }
        }
        parallel.finish(None).expect("finish").expect("resolved")
    }

    #[test]
    fn a_tier_needs_the_gradual_red_transition_before_replay() {
        use crate::analysis::Limit;
        use crate::photometry::SdrVideoDisplay;
        use crate::rule_set::NHK_JBA_2020;

        let mut rule = NHK_JBA_2020;
        rule.sdr_video_display = SdrVideoDisplay::OfcomTable;
        rule.red_flash.single_channel_extrema = false;
        // One pixel changes gradually from red to magenta, then joins
        // the gentle luminance flashes. Only the red-share test sees it.
        let frames: Vec<_> = (0..60)
            .map(|i| {
                make_rgb_frame(64, 32, i, 30, |row, col| {
                    let dark = i >= 15 && ((i - 15) / 2).min(6) % 2 == 0;
                    if row == 0 && col == 0 {
                        if dark {
                            [185, 0, 180]
                        } else {
                            [255, 0, u8::try_from(i.min(10) * 255 / 10).expect("blue")]
                        }
                    } else if dark {
                        [108; 3]
                    } else {
                        [142; 3]
                    }
                })
            })
            .collect();
        let mut sampled = rule;
        sampled.red_flash.red_share_extrema = false;
        assert_eq!(run_eager(&[sampled], &frames).results[0].failures, []);
        let expected = run_eager(&[rule], &frames);
        assert_eq!(expected.results[0].failures[0].limit, Limit::Flashes);
        let (parallel, _, _) = run_parallel_seq_retry(&[rule], &frames, 4);
        assert_eq!(parallel.results[0].failures, expected.results[0].failures);
        assert_eq!(parallel, expected);
    }

    #[test]
    fn lazy_ofcom_red_share_skips_pass1_allocation_and_unpairs_bt1886() {
        let frames: Vec<Frame> = (0..16_i64)
            .map(|pts| {
                make_rgb_frame(64, 32, pts, 25, |r, c| {
                    if r == 0 && c == 0 {
                        [240, 10, 10]
                    } else {
                        [80, 90, 100]
                    }
                })
            })
            .collect();

        // All-6: OfcomTable RedShare must stay unallocated and BT.1886 must run unpaired.
        let mut all6 = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4"),
            true,
            1 << 20,
        )
        .expect("all6");
        assert!(all6.primary_mut().lazy_red_share.is_some());
        all6.feed(|offer| {
            for (i, f) in frames.iter().enumerate() {
                let next = frames.get(i + 1).map(Frame::timestamp);
                assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .expect("feed");
        let a = all6.primary_mut();
        let dri = a.lazy_red_share.as_ref().expect("lazy").red_detection;
        match &a.red_detections[dri].gradual {
            Some(super::GradualRed::RedShare { states, .. }) => {
                assert!(
                    matches!(states, ShareStates::Empty),
                    "deferred OfcomTable RedShare must not allocate ShareStates in Pass 1"
                );
            }
            other => panic!("unexpected gradual state: {other:?}"),
        }
        assert_eq!(all6.replay_stretches(None), []);
        let got = all6.finish(None).expect("finish").expect("resolved");
        assert_eq!(got, run_eager(&RULE_SETS, &frames));

        // Ofcom-only: also activates lazy_red_share and keeps ShareStates::Empty.
        let mut ofcom = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4"),
            true,
            1 << 20,
        )
        .expect("ofcom");
        assert!(ofcom.primary_mut().lazy_red_share.is_some());
        ofcom
            .feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        let ao = ofcom.primary_mut();
        let dri_o = ao.lazy_red_share.as_ref().expect("lazy").red_detection;
        assert!(matches!(
            &ao.red_detections[dri_o].gradual,
            Some(super::GradualRed::RedShare {
                states: ShareStates::Empty,
                ..
            })
        ));
        assert_eq!(ofcom.replay_stretches(None), []);
        let got_o = ofcom.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_o, run_eager(&[OFCOM_ANNEX_1], &frames));
    }

    #[test]
    fn level1_certified_pass1_dominates_and_static_and_staggered_red_match_eager() {
        // Case A: Full-screen single red cut (SampledRed emits count = 1 on rise and count = 2 on
        // fall, dominating RedShare). Level-0.5 exact 1-bit pairwise XOR DAG proves `bit_dag_dp`
        // stays `< k_break` on every frame, certifying directly with 0 Level 1 stretches and 0
        // Level 2 retries!
        let frames_dom: Vec<Frame> = (0..45_i64)
            .map(|pts| {
                let red = (10..=15).contains(&pts);
                make_rgb_frame(64, 32, pts, 25, |_, _| {
                    if red { [245, 5, 5] } else { [20, 120, 200] }
                })
            })
            .collect();
        let exp_dom = run_eager(&RULE_SETS, &frames_dom);
        let (got_dom, stretches_dom, retries_dom) =
            run_parallel_seq_retry(&RULE_SETS, &frames_dom, 4);
        assert!(
            stretches_dom.is_empty(),
            "SampledRed-dominated single red cut must certify in Level-0.5 with 0 Level 1 stretches, got {stretches_dom:?}"
        );
        assert!(
            retries_dom.is_empty(),
            "SampledRed-dominated red flash must certify with 0 Level 2 retries, got {retries_dom:?}"
        );
        assert_eq!(got_dom, exp_dom);
        assert_eq!(run_parallel_readers(&RULE_SETS, &frames_dom), exp_dom);

        // Case B: Scattered static 20% red region across 80% of 64-px blocks for 40 frames
        // (`window_red_sum = 500% > 25%` and `blk_union_ub = 80% > 25%`, yet exact 1-bit pixel
        // union `|U(T)| = 20% <= 25%` -> `LazyRedShare` certifies directly in Level 0 with 0
        // retries; any `st_static` stretches come only from the 4-px vertical stripe pattern).
        let frames_static: Vec<Frame> = (0..40_i64)
            .map(|pts| {
                make_rgb_frame(64, 40, pts, 25, |r, c| {
                    if r < 32 && c.is_multiple_of(4) {
                        [245, 5, 5]
                    } else {
                        [60, 80, 100]
                    }
                })
            })
            .collect();
        let exp_static = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_static);
        let (got_static, _st_static, retries_static) =
            run_parallel_seq_retry(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_static, 4);
        assert!(
            retries_static.is_empty(),
            "static 20% scattered red must have 0 Level 2 retries"
        );
        assert_eq!(got_static, exp_static);

        // Case C: Staggered red wave — 1 row (2.5%) turns red per frame across 16 frames
        // (`|U(T)| = 40% > 25%`, `SampledRed` emits `count = 1`, `k_break = 2`, and every
        // pairwise XOR > 25% only links back to frames with `<= 5` red rows where `bit_dag_dp == 0`,
        // so Level-0.5 proves `bit_dag_dp == 1 < 2` with 0 Level 1 stretches and 0 Level 2 retries!).
        let frames_wave: Vec<Frame> = (0..40_i64)
            .map(|pts| {
                let red_rows = usize::try_from((pts - 5).clamp(0, 16)).expect("non-negative");
                make_rgb_frame(64, 40, pts, 25, |r, _| {
                    if r < red_rows {
                        [245, 5, 5]
                    } else {
                        [30, 140, 220]
                    }
                })
            })
            .collect();
        let exp_wave = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_wave);
        let (got_wave, st_wave, retries_wave) =
            run_parallel_seq_retry(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_wave, 4);
        assert!(
            st_wave.is_empty(),
            "monotonic staggered red wave must certify in Level-0.5 with 0 Level 1 stretches, got {st_wave:?}"
        );
        assert!(
            retries_wave.is_empty(),
            "staggered 2.5%/frame red wave must have 0 Level 2 retries"
        );
        assert_eq!(got_wave, exp_wave);

        // Case D: Two disjoint 30% bands flash on two different frames (band A rises on frame 10,
        // band B rises on frame 14 -> `D_qual.len() == 2`, `pass1_min_count == 1`, `k_break == 2`,
        // yet NO pixel has `dp_restricted >= 2` -> certified by Check 3 restricted DP!).
        let frames_dp: Vec<Frame> = (0..40_i64)
            .map(|pts| {
                make_rgb_frame(64, 40, pts, 25, |r, _| {
                    if (r < 12 && pts >= 10) || ((20..32).contains(&r) && pts >= 14) {
                        [245, 5, 5]
                    } else {
                        [30, 140, 220]
                    }
                })
            })
            .collect();
        let exp_dp = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_dp);
        let (got_dp, st_dp, retries_dp) =
            run_parallel_seq_retry(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_dp, 4);
        assert_ne!(st_dp, []);
        assert!(
            retries_dp.is_empty(),
            "disjoint 30% bands must certify in Level 1 Check 3 restricted DP"
        );
        assert_eq!(got_dp, exp_dp);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies Level-2 fallback counts, synchronized red failures, and red-only replay metadata mismatch rejection"
    )]
    fn level2_fallback_gradual_red_share_only_counts_and_failure_match_eager() {
        // Gradual multi-channel red-share ramp: R stays fixed at 220 while BOTH G and B ramp
        // smoothly together in small steps (over 4 frames = 160 ms > 66 ms lookback):
        // - SingleChannel emits 0 (both G and B change every step!),
        // - SampledRed emits 0 (66 ms step is < 1/5 chromaticity distance!),
        // - ONLY OfcomTable RedShare8 detects the gradual transitions!
        //
        // Subcase 1: late gradual count = 1..=2 after a 35-frame quiet prefix (so Level 1 runs
        // on the late window, fails certification, and triggers Level 2 fallback!).
        let ramp_gb: &[u8] = &[200, 170, 140, 110, 70, 10, 70, 110, 140, 170, 200];
        let mut frames_cnt = Vec::new();
        for pts in 0..55_i64 {
            let gb = if (35..46).contains(&pts) {
                ramp_gb[usize::try_from(pts - 35).expect("non-negative")]
            } else {
                200
            };
            frames_cnt.push(make_rgb_frame(64, 32, pts, 25, |_, _| [220, gb, gb]));
        }
        let exp_cnt = run_eager(&RULE_SETS, &frames_cnt);
        let ofcom_red_cnts: usize = exp_cnt
            .results
            .iter()
            .find(|r| r.rule_set.id == OFCOM_ANNEX_1.id)
            .expect("ofcom")
            .transition_counts
            .iter()
            .filter(|c| c.kind == super::CountKind::Red)
            .count();
        assert!(
            ofcom_red_cnts > 0,
            "gradual multi-channel ramp must trigger Ofcom RedShare transition_counts"
        );
        let (got_cnt, _, retries_cnt) = run_parallel_seq_retry(&RULE_SETS, &frames_cnt, 4);
        assert!(
            !retries_cnt.is_empty(),
            "uncertified RedShare-only gradual swing must trigger Level 2 fallback"
        );
        assert_eq!(got_cnt, exp_cnt);
        assert_eq!(run_parallel_readers(&RULE_SETS, &frames_cnt), exp_cnt);

        // Subcase 2: 7+ gradual multi-channel swings inside 1 second (at 50 fps so 1s = 50 frames,
        // 4 steps per swing = 80 ms > 66 ms lookback -> SampledRed & SingleChannel emit 0,
        // OfcomTable RedShare8 emits count = 7 -> synchronized_red = true FAILURE!).
        let fast_ramp: &[u8] = &[200, 160, 120, 10, 120, 160];
        let mut frames_fail = Vec::new();
        for pts in 0..90_i64 {
            let gb = if (25..75).contains(&pts) {
                fast_ramp[usize::try_from(pts - 25).expect("non-negative") % fast_ramp.len()]
            } else {
                200
            };
            frames_fail.push(make_rgb_frame(64, 32, pts, 50, |_, _| [220, gb, gb]));
        }
        let exp_fail = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_fail);
        let ofcom_red_fails: Vec<_> = exp_fail
            .results
            .iter()
            .find(|r| r.rule_set.id == OFCOM_ANNEX_1.id)
            .expect("ofcom")
            .failures
            .iter()
            .filter(|f| f.kind == crate::rule_set::FlashKind::Red)
            .collect();
        assert!(
            ofcom_red_fails.iter().any(|f| f.synchronized_red),
            "50fps gradual multi-channel ramp must trigger Ofcom synchronized_red failure"
        );
        let (got_fail, _, retries_fail) =
            run_parallel_seq_retry(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_fail, 4);
        assert_ne!(retries_fail, []);
        assert_eq!(got_fail, exp_fail);
        assert_eq!(
            run_parallel_readers(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_fail),
            exp_fail
        );

        // Subcase 3 (S6): Red-only replay metadata mismatch — identical pixels with an altered
        // timestamp must fail replay verification and leave `finish()` returning `Ok(None)`.
        {
            let mut par = ParallelAnalyzer::new(
                &[OFCOM_ANNEX_1, ISO_9241_391],
                ViewingCondition::Default,
                *frames_fail[0].format(),
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                1 << 20,
            )
            .expect("parallel");
            par.feed(|offer| {
                for (i, f) in frames_fail.iter().enumerate() {
                    let next = frames_fail.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
            par.allow_retry();
            let stretches = par.replay_stretches(None);
            assert!(
                !stretches.is_empty(),
                "red-only gradual failure clip must require replay"
            );
            let bad_pos = stretches[0].0;
            let orig = &frames_fail[usize::try_from(bad_pos).expect("small pos")];
            let tampered = Frame::new(
                *orig.format(),
                Timestamp {
                    pts: orig.timestamp().pts + 1,
                    time_base: orig.timestamp().time_base,
                },
                orig.pixels().clone(),
            )
            .expect("tampered frame");
            par.replay(bad_pos, &tampered);
            assert!(
                !par.resolved(),
                "altered timestamp during red-only replay must mark analyzer unresolved"
            );
            assert!(
                par.finish(None).expect("finish").is_none(),
                "altered timestamp during red-only replay must cause finish() to return Ok(None)"
            );
        }
    }

    #[test]
    fn merge_interval_iso_150fps_stale_falling_and_merged_flag_matches_eager() {
        // Adversarial merge_interval = Some(1/65 s) test at 150 fps (`merge_from <= T - 2`):
        // - Frame 0: 3 disjoint 26%-area bands (rows 0..11, 11..22, 22..33 out of 40 rows) are
        //   saturated red [245, 5, 5].
        // - Frames 1..159: all 3 bands hold orange-red [245, 130, 130] (non-red, within 1/5 of
        //   red, so NO Falling transition yet!).
        // - Frames 160, 161, 162 (within 1/65 s = 2 frames of each other, and > 1s after frame 0!):
        //   - Frame 160: band 0 (>25%) turns blue [10, 10, 240] (stale Falling from origin=0!),
        //     while pixel (39, 0) turns red (origin=159 >= window_from!).
        //   - Frame 161: band 1 (>25%) turns blue (stale Falling!), while pixel (39, 0) turns blue.
        //   - Frame 162: band 2 (>25%) turns blue (stale Falling!), while pixel (39, 0) turns red
        //     -> history[1].date == 160 >= merge_from(162) -> `cohort.merged = true` even though
        //     `window_red_sum(162)` is only 2 pixels!
        let mut frames = Vec::with_capacity(166);
        for pts in 0..166_i64 {
            frames.push(make_rgb_frame(64, 40, pts, 150, |r, c| {
                if r == 39 && c == 0 {
                    if pts == 160 || pts == 162 {
                        return [245, 5, 5];
                    }
                    return [10, 10, 240];
                }
                if r < 11 {
                    if pts == 0 {
                        [245, 5, 5]
                    } else if pts < 160 {
                        [245, 130, 130]
                    } else {
                        [10, 10, 240]
                    }
                } else if r < 22 {
                    if pts == 0 {
                        [245, 5, 5]
                    } else if pts < 161 {
                        [245, 130, 130]
                    } else {
                        [10, 10, 240]
                    }
                } else if r < 33 {
                    if pts == 0 {
                        [245, 5, 5]
                    } else if pts < 162 {
                        [245, 130, 130]
                    } else {
                        [10, 10, 240]
                    }
                } else {
                    [100, 100, 100]
                }
            }));
        }
        let rules = [ISO_9241_391];
        let expected = run_eager(&rules, &frames);
        assert!(
            expected.results[0]
                .interpretations
                .iter()
                .any(|interp| interp.relied_on == crate::rule_set::ReliedOn::FastFlashesMerged),
            "adversarial 150fps stale-falling fixture must trigger FastFlashesMerged interpretation"
        );
        let (got_seq, _, _) = run_parallel_seq_retry(&rules, &frames, 4);
        assert_eq!(
            got_seq, expected,
            "150fps ISO stale-falling merge_interval case must match eager bit-exact"
        );
        let got_par = run_parallel_readers(&rules, &frames);
        assert_eq!(got_par, expected);
    }

    #[test]
    fn coarse_blocks_and_every_pixel_deferred_cohort_matches_eager() {
        // Build a synthetic OfcomTable rule with CoarseBlocks (FinePattern) + WholeFrame alongside
        // standard EveryPixel OFCOM_ANNEX_1. Alternate fine 1-px checkerboard red (rejected by
        // CoarseBlocks, accepted by EveryPixel) and solid 8x8 red blocks (accepted by both).
        let mut coarse_ofcom = OFCOM_ANNEX_1;
        coarse_ofcom.id = crate::rule_set::RuleSetId::Iso9241_391;
        coarse_ofcom.luminance_flash.admission = WCAG_2_3_1.luminance_flash.admission;
        let rules = [OFCOM_ANNEX_1, coarse_ofcom];
        let ramp_gb: &[u8] = &[200, 160, 120, 10, 120, 160, 200];
        let mut frames = Vec::with_capacity(60);
        for pts in 0..60_i64 {
            let gb = if (10..24).contains(&pts) {
                ramp_gb[usize::try_from(pts - 10).expect("non-negative") % ramp_gb.len()]
            } else if (35..49).contains(&pts) {
                ramp_gb[usize::try_from(pts - 35).expect("non-negative") % ramp_gb.len()]
            } else {
                200
            };
            let checkerboard = (10..24).contains(&pts);
            frames.push(make_rgb_frame(64, 32, pts, 25, |r, c| {
                if checkerboard && ((r + c) % 2 == 0) {
                    [200, 200, 200]
                } else {
                    [220, gb, gb]
                }
            }));
        }
        let expected = run_eager(&rules, &frames);
        let (got_seq, _, _) = run_parallel_seq_retry(&rules, &frames, 4);
        assert_eq!(
            got_seq, expected,
            "CoarseBlocks + EveryPixel deferred cohorts must match eager bit-exact"
        );
        let got_par = run_parallel_readers(&rules, &frames);
        assert_eq!(got_par, expected);
    }

    #[test]
    fn static_red_patch_blocked_in_level0_with_zero_certifier_work() {
        // 100-frame 25fps video with a static 10% saturated-red patch (`win_sum = 25 * 10% = 250%
        // >> 25%`, yet `blk_union_ub <= 10% <= 25%`). Must pass Level 0 with ZERO Level 1 / Level 2
        // work across both 64-px-aligned (`width = 64`) and unaligned (`width = 100`) layouts,
        // and across All-6 (`batch_all6`), Ofcom-only (`batch`), and sequential `Analyzer` paths.
        for &(width, height) in &[(64_u32, 40_u32), (100_u32, 40_u32)] {
            let red_rows = (height / 10) as usize; // exact 10% of frame pixels
            let frames: Vec<Frame> = (0..100_i64)
                .map(|pts| {
                    make_rgb_frame(width, height, pts, 25, |r, _| {
                        if r < red_rows {
                            [245, 5, 5]
                        } else {
                            [60, 80, 100]
                        }
                    })
                })
                .collect();
            let fpx = u64::from(width) * u64::from(height);

            for rules in [&RULE_SETS[..], &[OFCOM_ANNEX_1, ISO_9241_391][..]] {
                let expected = run_eager(rules, &frames);

                let mut parallel = ParallelAnalyzer::new(
                    rules,
                    ViewingCondition::Default,
                    *frames[0].format(),
                    NonZeroUsize::new(4).expect("4 threads"),
                    true,
                    0,
                )
                .expect("parallel");
                parallel
                    .feed(|offer| {
                        for (i, f) in frames.iter().enumerate() {
                            let next = frames.get(i + 1).map(Frame::timestamp);
                            assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                        }
                    })
                    .expect("feed");
                let lazy = parallel
                    .primary_mut()
                    .lazy_red_share
                    .as_deref()
                    .expect("lazy active");
                let limit = lazy.cohorts[0].settings.limit;
                assert_eq!(lazy.window_red_union_ub.len(), frames.len());
                for &ub in &lazy.window_red_union_ub {
                    assert!(
                        !limit.is_exceeded(ub, fpx),
                        "static 10% red patch ({width}x{height}) must have tight_ub ({ub}) <= limit"
                    );
                }
                assert_eq!(
                    lazy.last_pending_candidate, 0,
                    "static 10% red patch ({width}x{height}) must trigger 0 Level 1 / Level 2 candidates"
                );
                assert_eq!(
                    parallel.replay_stretches(None),
                    [],
                    "static 10% red patch must require 0 replay stretches"
                );
                let got = parallel.finish(None).expect("finish").expect("resolved");
                assert_eq!(got, expected);

                // Also verify with a retained in-memory window (`online_checked_up_to` fast-path).
                let got_par = run_parallel_readers(rules, &frames);
                assert_eq!(got_par, expected);
            }
        }
    }

    #[test]
    fn scattered_one_px_per_64px_block_certified_in_level0_exact_across_alignments() {
        // Adversarial warm/blood-scene stress case: 1 saturated-red pixel in EVERY 64-px block
        // (`exact_union = 1.56% <= 25%`), while over a 25-frame 1s window:
        //   - `win_sum = 25 * 1.56% = 39.1% > 25%`, AND
        //   - 64-px block upper bound `blk_union * 64 = 100% > 25%`.
        // The exact 1-bit `now_red_1` two-stack ring must compute `tight_ub = exact_per_frame`
        // (`<= 25%`), trigger ZERO `Level1Certifier` calls, bound ring allocations in steady
        // state, and match eager `OfcomTable` `RedShare8` bit-exact across aligned (`64`),
        // unaligned (`100`), and band-word-overlapping odd (`101`) widths!
        for &(width, height) in &[(64_u32, 40_u32), (100_u32, 40_u32), (101_u32, 40_u32)] {
            let w_usize = width as usize;
            let fpx = u64::from(width) * u64::from(height);
            let frames: Vec<Frame> = (0..80_i64)
                .map(|pts| {
                    make_rgb_frame(width, height, pts, 25, |r, c| {
                        if (r * w_usize + c).is_multiple_of(64) {
                            [245, 5, 5]
                        } else {
                            [60, 80, 100]
                        }
                    })
                })
                .collect();

            for rules in [&RULE_SETS[..], &[OFCOM_ANNEX_1, ISO_9241_391][..]] {
                let expected = run_eager(rules, &frames);

                let mut parallel = ParallelAnalyzer::new(
                    rules,
                    ViewingCondition::Default,
                    *frames[0].format(),
                    NonZeroUsize::new(4).expect("4 threads"),
                    true,
                    0,
                )
                .expect("parallel");
                parallel
                    .feed(|offer| {
                        for (i, f) in frames.iter().enumerate() {
                            let next = frames.get(i + 1).map(Frame::timestamp);
                            assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                        }
                    })
                    .expect("feed");
                let lazy = parallel
                    .primary_mut()
                    .lazy_red_share
                    .as_deref()
                    .expect("lazy active");
                let limit = lazy.cohorts[0].settings.limit;
                assert_eq!(lazy.window_red_union_ub.len(), frames.len());
                assert!(
                    lazy.ring_buffers_allocated <= 30,
                    "pooled ring must stay bounded in steady state, got {} buffers",
                    lazy.ring_buffers_allocated
                );
                let mut hit_win_sum_exceeded = false;
                for (t_idx, &ub) in lazy.window_red_union_ub.iter().enumerate() {
                    let wf = lazy.window_from[t_idx];
                    let win_sum = lazy.cum_red[t_idx + 1] - lazy.cum_red[(wf - 1) as usize];
                    assert!(
                        !limit.is_exceeded(ub, fpx),
                        "1-px-per-64-block ({width}x{height}) frame {} must have tight_ub ({ub}) <= limit",
                        t_idx + 1
                    );
                    if limit.is_exceeded(win_sum, fpx) {
                        hit_win_sum_exceeded = true;
                        assert_eq!(
                            ub, 0,
                            "when win_sum ({win_sum}) > limit on static red, exact OR & !AND must equal 0"
                        );
                    }
                }
                assert!(
                    hit_win_sum_exceeded,
                    "fixture must exceed win_sum > 25% so exact 1-bit union path is exercised"
                );
                assert_eq!(
                    lazy.last_pending_candidate, 0,
                    "1-px-per-64-block ({width}x{height}) must trigger 0 candidates"
                );
                assert_eq!(parallel.replay_stretches(None), []);
                assert_eq!(
                    parallel.finish(None).expect("finish").expect("resolved"),
                    expected
                );
                assert_eq!(run_parallel_readers(rules, &frames), expected);

                // Also verify single-frame sequential `Analyzer` (`counting.rs`) path.
                let mut seq = Analyzer::new(rules, ViewingCondition::Default, *frames[0].format())
                    .expect("seq analyzer");
                seq.measure_part(crate::analysis::MeasurementPass::FlashAndBounds);
                seq.enable_async_pattern_bounds(1);
                seq.enable_pattern_replay(rules, ViewingCondition::Default);
                for f in &frames {
                    seq.push(f).expect("seq push");
                }
                assert_eq!(
                    seq.lazy_red_share
                        .as_deref()
                        .expect("seq lazy active")
                        .last_pending_candidate,
                    0,
                    "sequential path ({width}x{height}) must trigger 0 candidates"
                );
                assert_eq!(seq.replay_stretches(None), []);
                assert!(seq.settle_replay(None).expect("seq settle"));
                assert_eq!(seq.finish().expect("seq finish"), expected);
            }
        }
    }

    #[test]
    fn sliding_window_exact_union_tracks_moving_scattered_red_and_eviction() {
        // Dynamic 100-frame clip on odd band-overlapping width `101x40`:
        // - Frames 0..30: static bit 0 per 64-px block (`1.56%` exact).
        // - Frames 30..50: rotating bit `(pts - 30)` per 64-px block -> exact union grows
        //   1 bit/frame across 20 frames up to `21/64 = 32.8% > 25%`!
        // - Frames 50..100: back to static bit 0 per 64-px block -> once frames 30..50 evict
        //   from the 25-frame window, exact union drops back down to `1.56% <= 25%`!
        let width = 101_u32;
        let height = 40_u32;
        let w_usize = width as usize;
        let pixels = (width * height) as usize;
        let fpx = pixels as u64;
        let red_bit_for = |pts: i64| -> usize {
            if (30..50).contains(&pts) {
                usize::try_from(pts - 30).expect("non-negative") + 1
            } else {
                0
            }
        };
        let frames: Vec<Frame> = (0..100_i64)
            .map(|pts| {
                let target_bit = red_bit_for(pts);
                make_rgb_frame(width, height, pts, 25, |r, c| {
                    if (r * w_usize + c) % 64 == target_bit {
                        [245, 5, 5]
                    } else {
                        [60, 80, 100]
                    }
                })
            })
            .collect();

        let expected = run_eager(&RULE_SETS, &frames);
        let mut parallel = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            0,
        )
        .expect("parallel");
        parallel
            .feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        {
            let lazy = parallel
                .primary_mut()
                .lazy_red_share
                .as_deref()
                .expect("lazy active");
            let limit = lazy.cohorts[0].settings.limit;
            let mut saw_above_limit = false;
            let mut saw_recovered_below = false;
            for (t_idx, &ub) in lazy.window_red_union_ub.iter().enumerate() {
                let wf = lazy.window_from[t_idx];
                let win_sum = lazy.cum_red[t_idx + 1] - lazy.cum_red[(wf - 1) as usize];
                if limit.is_exceeded(win_sum, fpx) {
                    // Ground-truth exact changing-red count `|OR & !AND|` over `[wf - 1 ..= t_idx]`.
                    let mut bit_used = 0_u64;
                    let mut bit_all = !0_u64;
                    for s in (wf - 1) as usize..=t_idx {
                        let mask = 1_u64 << red_bit_for(i64::try_from(s).expect("fits i64"));
                        bit_used |= mask;
                        bit_all &= mask;
                    }
                    let bit_changing = bit_used & !bit_all;
                    let mut expected_changing = 0_u64;
                    for px in 0..pixels {
                        if (bit_changing & (1_u64 << (px & 63))) != 0 {
                            expected_changing += 1;
                        }
                    }
                    assert_eq!(
                        ub,
                        win_sum.min(expected_changing),
                        "two-stack exact 1-bit (OR & !AND) mismatch at frame {}",
                        t_idx + 1
                    );
                    if limit.is_exceeded(ub, fpx) {
                        saw_above_limit = true;
                    } else if saw_above_limit {
                        saw_recovered_below = true;
                    }
                }
            }
            assert!(
                saw_above_limit,
                "moving scattered red must exceed 25% mid-clip"
            );
            assert!(
                saw_recovered_below,
                "evicting moving frames must bring exact 1-bit (OR & !AND) back below 25%"
            );
        }
        let got_par = run_parallel_readers(&RULE_SETS, &frames);
        assert_eq!(got_par, expected);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies static 40% red + 2% flicker Level-0 OR & !AND certification and black-frame AND reset"
    )]
    fn static_40_percent_red_scene_certified_in_level0_via_or_and_not_and() {
        // Part 1: 100-frame 25fps video where 40% of the frame (rows 0..20 of 50) is static
        // saturated red and 2% (row 20) flickers on even/odd frames:
        //   - OR = 42% > 25%
        //   - AND = 40%
        //   - OR & !AND = 2% <= 25%
        // Must stay certified in Level 0 with tight_ub <= limit, last_pending_candidate == 0,
        // 0 Level1Certifier / replay stretches, and bit-exact parity with eager OfcomTable RedShare8.
        for &(width, height) in &[(64_u32, 50_u32), (100_u32, 50_u32), (101_u32, 50_u32)] {
            let fpx = u64::from(width) * u64::from(height);
            let border_pixels = u64::from(width); // 1 row of 50 = exact 2%
            let frames: Vec<Frame> = (0..100_i64)
                .map(|pts| {
                    let border_red = pts % 2 == 0;
                    make_rgb_frame(width, height, pts, 25, |r, _| {
                        if r < 20 || (r == 20 && border_red) {
                            [245, 5, 5]
                        } else {
                            [60, 80, 100]
                        }
                    })
                })
                .collect();

            for rules in [&RULE_SETS[..], &[OFCOM_ANNEX_1, ISO_9241_391][..]] {
                let expected = run_eager(rules, &frames);

                let mut parallel = ParallelAnalyzer::new(
                    rules,
                    ViewingCondition::Default,
                    *frames[0].format(),
                    NonZeroUsize::new(4).expect("4 threads"),
                    true,
                    0,
                )
                .expect("parallel");
                parallel
                    .feed(|offer| {
                        for (i, f) in frames.iter().enumerate() {
                            let next = frames.get(i + 1).map(Frame::timestamp);
                            assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                        }
                    })
                    .expect("feed");
                let lazy = parallel
                    .primary_mut()
                    .lazy_red_share
                    .as_deref()
                    .expect("lazy active");
                let limit = lazy.cohorts[0].settings.limit;
                assert_eq!(lazy.window_red_union_ub.len(), frames.len());
                for (t_idx, &ub) in lazy.window_red_union_ub.iter().enumerate() {
                    let expected_ub = if t_idx == 0 { 0 } else { border_pixels };
                    assert_eq!(
                        ub,
                        expected_ub,
                        "static 40% + 2% flicker ({width}x{height}) frame {} must have OR & !AND = {expected_ub}",
                        t_idx + 1
                    );
                    assert!(
                        !limit.is_exceeded(ub, fpx),
                        "static 40% + 2% flicker ({width}x{height}) frame {} must have tight_ub ({ub}) <= limit",
                        t_idx + 1
                    );
                }
                assert_eq!(
                    lazy.last_pending_candidate, 0,
                    "static 40% + 2% flicker ({width}x{height}) must trigger 0 Level 1 / Level 2 candidates"
                );
                assert_eq!(
                    parallel.replay_stretches(None),
                    [],
                    "static 40% + 2% flicker must require 0 replay stretches"
                );
                let got = parallel.finish(None).expect("finish").expect("resolved");
                assert_eq!(got, expected);
                assert_eq!(run_parallel_readers(rules, &frames), expected);
            }
        }

        // Part 2: Mixed case where 1 all-black frame (`red_popcount == 0`) enters the window at
        // frame 41 (`pts == 40`). While frame 41 is in `[window_from(T)..=T]`, `AND` MUST drop
        // to `0` so `OR & !AND = OR = 42% > 25%`; once frame 41 evicts, `AND` recovers to `40%`
        // and `OR & !AND` drops back to `2% <= 25%`. Must match eager `OfcomTable` bit-exact.
        for &(width, height) in &[(100_u32, 50_u32), (101_u32, 50_u32)] {
            let fpx = u64::from(width) * u64::from(height);
            let border_pixels = u64::from(width);
            let union_pixels = 21 * u64::from(width); // 42%
            let frames: Vec<Frame> = (0..100_i64)
                .map(|pts| {
                    if pts == 40 {
                        make_rgb_frame(width, height, pts, 25, |_, _| [0, 0, 0])
                    } else {
                        let border_red = pts % 2 == 0;
                        make_rgb_frame(width, height, pts, 25, |r, _| {
                            if r < 20 || (r == 20 && border_red) {
                                [245, 5, 5]
                            } else {
                                [60, 80, 100]
                            }
                        })
                    }
                })
                .collect();

            let expected = run_eager(&RULE_SETS, &frames);
            let mut parallel = ParallelAnalyzer::new(
                &RULE_SETS,
                ViewingCondition::Default,
                *frames[0].format(),
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                0,
            )
            .expect("parallel");
            parallel
                .feed(|offer| {
                    for (i, f) in frames.iter().enumerate() {
                        let next = frames.get(i + 1).map(Frame::timestamp);
                        assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                    }
                })
                .expect("feed");
            {
                let lazy = parallel
                    .primary_mut()
                    .lazy_red_share
                    .as_deref()
                    .expect("lazy active");
                let limit = lazy.cohorts[0].settings.limit;
                let mut saw_black_window_exceed = false;
                let mut saw_post_black_recovery = false;
                for (t_idx, &ub) in lazy.window_red_union_ub.iter().enumerate() {
                    let frame_num = u32::try_from(t_idx + 1).expect("frame_num");
                    let wf = lazy.window_from[t_idx];
                    let black_in_window = (wf..=frame_num).contains(&41);
                    if black_in_window {
                        assert_eq!(
                            ub, union_pixels,
                            "black frame 41 in window at frame {frame_num} must drop AND to 0 -> OR = {union_pixels}"
                        );
                        assert!(limit.is_exceeded(ub, fpx));
                        saw_black_window_exceed = true;
                    } else if frame_num > 41 {
                        assert_eq!(
                            ub, border_pixels,
                            "after black frame 41 evicts at frame {frame_num}, OR & !AND must recover to {border_pixels}"
                        );
                        assert!(!limit.is_exceeded(ub, fpx));
                        saw_post_black_recovery = true;
                    } else {
                        assert!(!limit.is_exceeded(ub, fpx));
                    }
                }
                assert!(saw_black_window_exceed);
                assert!(saw_post_black_recovery);
                assert!(
                    lazy.last_pending_candidate > 0,
                    "black frame in window must produce candidate frames"
                );
            }
            let got_par = run_parallel_readers(&RULE_SETS, &frames);
            assert_eq!(got_par, expected);
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies Level-0.5 bit-DAG certification on moving 40%-red scenes and Level-1 changed-mask pre-filter"
    )]
    fn moving_red_scene_certified_in_level05_with_zero_level1_work() {
        // Subcase 1: Moving 40%-red scene across aligned (64x50) and odd (101x50) widths:
        //   - Rows 0..15 (30%): static saturated red core.
        //   - Rows 15..30 (30%): a 10% (5-row) saturated-red patch shifts across three disjoint
        //     bands (15..20, 20..25, 25..30) every 4 frames.
        //   - Over any 25-frame window: `OR = 60%`, `AND = 30%`, `|OR & !AND| = 30% > 25%` so
        //     `cond_a` fires on every steady-state frame, YET `popcount(red(d) ^ red(o)) <= 20% <= 25%`
        //     for EVERY pair `(d, o)` -> certified 100% in Level-0.5 with 0 `l1_push_f` and 0 stretches!
        for &(width, height) in &[(64_u32, 50_u32), (101_u32, 50_u32)] {
            let frames: Vec<Frame> = (0..70_i64)
                .map(|pts| {
                    let phase = usize::try_from((pts / 4) % 3).expect("non-negative");
                    let band_lo = 15 + phase * 5;
                    let band_hi = band_lo + 5;
                    make_rgb_frame(width, height, pts, 25, |r, _| {
                        if r < 15 || (band_lo..band_hi).contains(&r) {
                            [245, 5, 5]
                        } else {
                            [40, 80, 140]
                        }
                    })
                })
                .collect();

            for rules in [&RULE_SETS[..], &[OFCOM_ANNEX_1, ISO_9241_391][..]] {
                let expected = run_eager(rules, &frames);
                let mut parallel = ParallelAnalyzer::new(
                    rules,
                    ViewingCondition::Default,
                    *frames[0].format(),
                    NonZeroUsize::new(4).expect("4 threads"),
                    true,
                    1 << 20,
                )
                .expect("parallel");
                if rules.len() > 2 {
                    // With All-6, WCAG's 21x17 window sits directly on the 3 shifting 5-row bands
                    // inside rows 15..30 (105 px > 89 px per shift), so BT.1886 certifies in-memory
                    // via Level-1 per-pixel DP while OfcomTable certifies 100% in Level-0.5.
                    parallel.keep_recent(8 << 20);
                }
                parallel
                    .feed(|offer| {
                        for (i, f) in frames.iter().enumerate() {
                            let next = frames.get(i + 1).map(Frame::timestamp);
                            assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                        }
                    })
                    .expect("feed");
                if rules.len() > 2 {
                    parallel.replay_recent(None, |_, _| {});
                }
                assert_eq!(
                    parallel.replay_stretches(None),
                    [],
                    "moving 40%-red scene ({width}x{height}) must require 0 replay stretches"
                );
                let lazy = parallel
                    .primary_mut()
                    .lazy_red_share
                    .as_deref()
                    .expect("lazy active");
                assert!(
                    lazy.stats.cand_f > 0,
                    "moving 40%-red scene ({width}x{height}) must trigger cond_a candidates"
                );
                assert_eq!(
                    lazy.stats.bit_cert_f, lazy.stats.cand_f,
                    "moving 40%-red scene ({width}x{height}) must certify 100% of candidates in Level-0.5"
                );
                assert_eq!(
                    lazy.stats.l1_push_f, 0,
                    "moving 40%-red scene ({width}x{height}) must execute 0 Level1Certifier push_frame calls"
                );
                assert_eq!(lazy.stats.l1_chrom_f, 0);
                if let Some(extra) = parallel.primary_mut().lazy_red_share_extra.as_deref() {
                    assert_eq!(
                        extra.stats.sl2_f, 0,
                        "BT.1886 WCAG must certify in Level-1 without StreamingLevel2 fallback"
                    );
                }
                let got = parallel.finish(None).expect("finish").expect("resolved");
                assert_eq!(got, expected);
                assert_eq!(run_parallel_readers(rules, &frames), expected);
            }
        }

        // Subcase 2: Steady camera pan of a 40%-red block shifting 1 row (2%) per frame over 30
        // frames (`|OR & !AND| > 25%` AND `popcount(red(d) ^ red(o)) > 25%` for distant pairs,
        // yet only 4% of pixels change RGB per frame -> Level1Certifier pre-filters 100% of
        // origins via `chg_red + chg_fnr <= 25%` with `l1_chrom_f == 0` and bit-exact parity!).
        let pan_frames: Vec<Frame> = (0..55_i64)
            .map(|pts| {
                let top = usize::try_from((pts - 5).clamp(0, 30)).expect("non-negative");
                make_rgb_frame(101, 50, pts, 25, |r, _| {
                    if (top..top + 20).contains(&r) {
                        [245, 5, 5]
                    } else {
                        [30, 120, 210]
                    }
                })
            })
            .collect();
        let exp_pan = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &pan_frames);
        let mut par_pan = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1, ISO_9241_391],
            ViewingCondition::Default,
            *pan_frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_pan.keep_recent(4 << 20);
        par_pan
            .feed(|offer| {
                for (i, f) in pan_frames.iter().enumerate() {
                    let next = pan_frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        par_pan.replay_recent(None, |_, _| {});
        assert_eq!(par_pan.replay_stretches(None), []);
        {
            let lazy = par_pan
                .primary_mut()
                .lazy_red_share
                .as_deref()
                .expect("lazy active");
            assert_eq!(
                lazy.stats.l1_chrom_f, 0,
                "steady 2%/frame pan must skip 100% of Level 1 chromaticity passes via changed-mask pre-filter"
            );
        }
        let got_pan = par_pan.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_pan, exp_pan);
        assert_eq!(
            run_parallel_readers(&[OFCOM_ANNEX_1, ISO_9241_391], &pan_frames),
            exp_pan
        );
    }

    #[test]
    fn gradual_pink_red_and_two_step_saturated_red_transitions_match_eager() {
        // Part 1: Real >25% red flash + gradual pink-to-red and red-to-pink transitions across
        // aligned (64x40) and odd (101x40) widths. Exercises `fnr_bits` (`within_fifth`) exclusion
        // on pink frames `[245, 130, 130]` and falling transitions to blue `[10, 10, 240]`.
        let seq: &[[u8; 3]] = &[
            [10, 10, 240],   // blue (far non-red)
            [245, 130, 130], // pink (within 1/5 of saturated red)
            [245, 5, 5],     // saturated red
            [245, 130, 130], // pink (within 1/5 -> no falling transition yet)
            [245, 130, 130], // hold pink
            [10, 10, 240],   // blue (triggers falling transition from earlier saturated red!)
        ];
        for &(width, height) in &[(64_u32, 40_u32), (101_u32, 40_u32)] {
            let frames: Vec<Frame> = (0..65_i64)
                .map(|pts| {
                    let color = if (30..54).contains(&pts) {
                        seq[usize::try_from(pts - 30).expect("non-negative") % seq.len()]
                    } else {
                        [10, 10, 240]
                    };
                    make_rgb_frame(width, height, pts, 25, |r, _| {
                        if r < 16 {
                            // 40% > 25% region undergoing pink/red/blue transitions
                            color
                        } else {
                            [80, 90, 100]
                        }
                    })
                })
                .collect();
            let expected = run_eager(&RULE_SETS, &frames);
            let (got_seq, _, _) = run_parallel_seq_retry(&RULE_SETS, &frames, 4);
            assert_eq!(
                got_seq, expected,
                "pink-to-red / red-to-pink transitions ({width}x{height}) must match eager bit-exact"
            );
            assert_eq!(run_parallel_readers(&RULE_SETS, &frames), expected);
        }

        // Part 2: Adversarial two-step saturated-red soundness case where `red(d) == 1` AND
        // `red(d - 1) == 1` STILL emits a `Rising` transition at `d` in `ShareExtrema`!
        //   - Origin `C1 = [190, 180, 10]` (non-red yellow-green, within 1/5 of yellowish
        //     saturated red `R1 = [255, 128, 0]`, yet > 1/5 from pure red `R2 = [255, 0, 0]`).
        //   - Step 1: `C1 -> R1` enters saturated red without triggering a transition.
        //   - Step 2: `R1 -> R2` stays saturated red (`red(d) == 1 && red(d - 1) == 1`) AND emits
        //     a `Rising` transition dated at `d` against origin `C1`!
        // Proves neither Level-0.5 nor Level-1 unsoundly excludes `red(d) & red(d - 1)`.
        let two_step: &[[u8; 3]] = &[
            [190, 180, 10], // C1: non-red
            [190, 180, 10], // hold C1 so 66ms SampledRed lookback expires before R2
            [255, 128, 0],  // R1: yellowish saturated red (close to C1)
            [255, 128, 0],  // hold R1 (> 66 ms so SampledRed cannot see C1 at R2!)
            [255, 0, 0],    // R2: pure saturated red (`red(d)==1 && red(d-1)==1`, FAR from C1!)
            [190, 180, 10], // fall back to C1
        ];
        let frames_two_step: Vec<Frame> = (0..70_i64)
            .map(|pts| {
                let color = if (30..60).contains(&pts) {
                    two_step[usize::try_from(pts - 30).expect("non-negative") % two_step.len()]
                } else {
                    [190, 180, 10]
                };
                make_rgb_frame(
                    64,
                    40,
                    pts,
                    25,
                    |r, _| {
                        if r < 16 { color } else { [80, 90, 100] }
                    },
                )
            })
            .collect();
        let exp_two_step = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_two_step);
        let (got_two_step, _, _) =
            run_parallel_seq_retry(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_two_step, 4);
        assert_eq!(
            got_two_step, exp_two_step,
            "two-step saturated-red (red(d)==1 && red(d-1)==1) must match eager bit-exact"
        );
        assert_eq!(
            run_parallel_readers(&[OFCOM_ANNEX_1, ISO_9241_391], &frames_two_step),
            exp_two_step
        );
    }

    #[test]
    fn persistent_online_level1_certifier_matches_eager_across_multiple_batches() {
        // 180-frame 25fps clip with a retained window (`budget = 700 KiB`, ~45 frames at 64x40
        // PackedRgb) so frame 1 evicts mid-clip and `certify_online_from_window` runs across
        // multiple consecutive 16-frame batches:
        //   - Frames 0..85: 40% of the screen alternates every 2 frames between saturated red
        //     `[245, 5, 5]` and pink `[245, 130, 130]` (within 1/5 chromaticity distance of
        //     saturated red). `SampledRed` emits `count = 0` (`k_break = 1`) and
        //     `popcount(red(d) ^ red(o)) = 40% > 25%`, so Level-0.5 hands off to persistent
        //     `online_l1` across >= 3 consecutive 16-frame batches. Inside `online_l1`,
        //     `fnr_bits` (`within_fifth`) pre-filters 100% of origins (`l1_chrom_f == 0`), and
        //     ring continuation avoids 2.5x prefix re-extraction (`l1_push_f <= 115`).
        //   - Frames 85..180: quiet non-red tail (> 64 frames) so `online_l1` releases its RAM.
        let width = 64_u32;
        let height = 40_u32;
        let frames: Vec<Frame> = (0..180_i64)
            .map(|pts| {
                let color = if pts < 85 {
                    if (pts / 2) % 2 == 0 {
                        [245, 5, 5]
                    } else {
                        [245, 130, 130]
                    }
                } else {
                    [60, 80, 100]
                };
                make_rgb_frame(width, height, pts, 25, |r, _| {
                    if r < 16 { color } else { [60, 80, 100] }
                })
            })
            .collect();

        let expected = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &frames);
        let mut parallel = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1, ISO_9241_391],
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        parallel.keep_recent(700 * 1024);
        parallel
            .feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        {
            let lazy = parallel
                .primary_mut()
                .lazy_red_share
                .as_deref()
                .expect("lazy active");
            assert!(
                lazy.online_l1.is_none(),
                "synchronous online_l1 must be released after >64 quiet frames"
            );
        }
        parallel.replay_recent(None, |_, _| {});
        assert_eq!(parallel.replay_stretches(None), []);
        {
            let lazy = parallel
                .primary_mut()
                .lazy_red_share
                .as_deref()
                .expect("lazy active");
            assert!(
                lazy.stats.l1_stretches >= 3,
                "alternating pink/red clip must invoke online Level 1 across >= 3 16-frame batches, got {}",
                lazy.stats.l1_stretches
            );
            assert!(
                lazy.stats.l1_push_f <= 115,
                "persistent online Level 1 must avoid 2.5x prefix re-extraction, got {} pushed frames across {} stretches",
                lazy.stats.l1_push_f,
                lazy.stats.l1_stretches
            );
            assert!(
                lazy.stats.l1_chrom_f <= 25,
                "hold frames and red->pink frames must skip chromaticity before l1_chrom_f, got {}",
                lazy.stats.l1_chrom_f
            );
            assert_eq!(lazy.online_max_uncertified, 0);
        }
        let got = parallel.finish(None).expect("finish").expect("resolved");
        assert_eq!(got, expected);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "covers gated lazy RGB8 fallback, Pass-1 red-bit reuse, synchronous multi-batch online Level 1, StreamingLevel2, and early-drop cleanup"
    )]
    fn online_level1_gated_rgb8_early_drop_and_streaming_level2_match_eager() {
        let width = 64_u32;
        let height = 40_u32;

        // Case 1: Sparse qualifying dates after frame 1 evicts (`oldest_num > 1`).
        // Non-qualifying frames inside the stretch (`bit_max_qual_origin < w_from`, e.g. steady
        // 40% red once the earlier transition leaves the 1s window) MUST NOT enter RGB8/sparse
        // checks (`l1_rgb_f < l1_push_f`), and outputs MUST match eager bit-exact.
        let sparse_frames: Vec<Frame> = (0..180_i64)
            .map(|pts| {
                // Frames 0..55: blue (so frame 1 evicts before the red stretch!).
                // Frames 55..115: steady 40% red for 60 frames (> 25-frame window => frames 81..114
                // have `bit_max_qual_origin == 0`!), then brief pink pulse at 115..117 and red
                // at 117..145 so synchronous online Level 1 covers frames with `bit_max_qual_origin == 0`!
                let color = if pts < 55 {
                    [20, 40, 200]
                } else if (115..117).contains(&pts) || (125..127).contains(&pts) {
                    [245, 130, 130] // pink (within 1/5 of saturated red)
                } else if pts < 150 {
                    [245, 5, 5] // saturated red
                } else {
                    [20, 40, 200]
                };
                make_rgb_frame(width, height, pts, 25, |r, _| {
                    if r < 16 { color } else { [50, 60, 70] }
                })
            })
            .collect();
        let exp_sparse = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &sparse_frames);
        let mut par_sparse = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1, ISO_9241_391],
            ViewingCondition::Default,
            *sparse_frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_sparse.keep_recent(700 * 1024); // ~45 frames => frame 1 evicts before pts=55
        par_sparse
            .feed(|offer| {
                for (i, f) in sparse_frames.iter().enumerate() {
                    let next = sparse_frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        par_sparse.replay_recent(None, |_, _| {});
        assert_eq!(par_sparse.replay_stretches(None), []);
        {
            let lazy = par_sparse
                .primary_mut()
                .lazy_red_share
                .as_deref()
                .expect("lazy active");
            assert!(
                lazy.stats.l1_push_f > 0,
                "expected synchronous online Level 1 stretches to run, got 0 pushed frames"
            );
            assert!(
                lazy.stats.l1_rgb_f < lazy.stats.l1_push_f,
                "gated sparse/lazy RGB8 must skip non-qualifying frames: l1_rgb_f={} l1_push_f={}",
                lazy.stats.l1_rgb_f,
                lazy.stats.l1_push_f
            );
        }
        let got_sparse = par_sparse.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_sparse, exp_sparse);

        // Case 2: Real >25% gradual-only red flash AFTER frame 1 evicts (`oldest_num > 1`):
        // synchronous online Level 1 must detect `online_max_uncertified > 0` and trigger
        // bit-exact Level 2 replay.
        let seq_flash: &[[u8; 3]] = &[
            [10, 10, 240],   // blue
            [245, 130, 130], // pink
            [245, 5, 5],     // saturated red
            [245, 130, 130], // pink
            [245, 130, 130], // hold pink
            [10, 10, 240],   // blue
        ];
        let flash_frames: Vec<Frame> = (0..130_i64)
            .map(|pts| {
                let color = if (65..105).contains(&pts) {
                    seq_flash[usize::try_from(pts - 65).expect("non-negative") % seq_flash.len()]
                } else {
                    [10, 10, 240]
                };
                make_rgb_frame(width, height, pts, 25, |r, _| {
                    if r < 16 { color } else { [80, 90, 100] }
                })
            })
            .collect();
        let exp_flash = run_eager(&RULE_SETS, &flash_frames);
        let mut par_flash = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *flash_frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_flash.keep_recent(700 * 1024); // frame 1 evicts before pts=65
        par_flash
            .feed(|offer| {
                for (i, f) in flash_frames.iter().enumerate() {
                    let next = flash_frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        par_flash.replay_recent(None, |_, _| {});
        let stretches = par_flash.replay_stretches(None);
        assert!(
            !stretches.is_empty(),
            "real gradual red flash after frame-1 eviction must request Level 2 replay"
        );
        for (first, last) in stretches {
            for pos in first..=last {
                par_flash.replay(pos, &flash_frames[usize::try_from(pos).expect("pos")]);
            }
        }
        let got_flash = par_flash.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_flash, exp_flash);

        // Case 3: `oldest_num == 1` real gradual red flash activates in-memory `StreamingLevel2`
        // with `sl2_f > 0` and zero external replay stretches.
        let early_flash_frames: Vec<Frame> = (0..60_i64)
            .map(|pts| {
                let color = if (10..46).contains(&pts) {
                    seq_flash[usize::try_from(pts - 10).expect("non-negative") % seq_flash.len()]
                } else {
                    [10, 10, 240]
                };
                make_rgb_frame(width, height, pts, 25, |r, _| {
                    if r < 16 { color } else { [80, 90, 100] }
                })
            })
            .collect();
        let exp_early = run_eager(&RULE_SETS, &early_flash_frames);
        let mut par_early = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *early_flash_frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_early.keep_recent(4 << 20); // keeps frame 1 resident for entire clip
        par_early
            .feed(|offer| {
                for (i, f) in early_flash_frames.iter().enumerate() {
                    let next = early_flash_frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        par_early.replay_recent(None, |_, _| {});
        assert_eq!(par_early.replay_stretches(None), []);
        {
            let lazy = par_early
                .primary_mut()
                .lazy_red_share
                .as_deref()
                .expect("lazy active");
            assert!(
                lazy.stats.sl2_f > 0,
                "oldest_num == 1 uncertified flash must settle via StreamingLevel2"
            );
        }
        let got_early = par_early.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_early, exp_early);

        // Case 4: Early-drop cleanup while online Level 1 has an active certifier ring.
        let mut par_drop = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1, ISO_9241_391],
            ViewingCondition::Default,
            *sparse_frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_drop.keep_recent(700 * 1024);
        par_drop
            .feed(|offer| {
                for (i, f) in sparse_frames[..100].iter().enumerate() {
                    let next = sparse_frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        drop(par_drop);
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "test helper constructing PlanarYCbCr8 frames with explicit colour parameters and plane closures"
    )]
    fn make_ycbcr8_frame(
        width: u32,
        height: u32,
        pts: i64,
        fps: u32,
        matrix: Matrix,
        range: Range,
        subsampling: crate::frame::ChromaSubsampling,
        luma_fn: impl Fn(usize, usize) -> u8,
        chroma_fn: impl Fn(usize, usize) -> (u8, u8),
    ) -> Frame {
        let w = width as usize;
        let h = height as usize;
        let (cw, ch) = subsampling.chroma_size(w, h);
        let mut y = Vec::with_capacity(w * h);
        for r in 0..h {
            for c in 0..w {
                y.push(luma_fn(r, c));
            }
        }
        let mut cb = Vec::with_capacity(cw * ch);
        let mut cr = Vec::with_capacity(cw * ch);
        for r in 0..ch {
            for c in 0..cw {
                let (b, rv) = chroma_fn(r, c);
                cb.push(b);
                cr.push(rv);
            }
        }
        Frame::new(
            FrameFormat {
                width,
                height,
                bit_depth: BitDepth::new(8).expect("8-bit"),
                colour: ColourDescription {
                    primaries: Primaries::Bt709,
                    transfer: Transfer::SdrVideo,
                    matrix,
                    range,
                },
                field_order: FieldOrder::Progressive,
            },
            Timestamp {
                pts,
                time_base: TimeBase::new(1, fps).expect("valid fps"),
            },
            Pixels::PlanarYCbCr8 {
                subsampling,
                y,
                cb,
                cr,
            },
        )
        .expect("valid PlanarYCbCr8 frame")
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test across all weighted matrices, ranges, subsamplings, 8-bit/16-bit planar layouts, and aligned/odd dimensions"
    )]
    fn sparse_ycbcr_to_rgb8_matches_conversion_bit_for_bit() {
        use super::{CertFrame, PixelSource, SparseTable8, frame_supports_sparse_ycbcr};
        use crate::frame::ChromaSubsampling;

        let matrices = [
            Matrix::Bt601,
            Matrix::Bt709,
            Matrix::Bt2020NonConstant,
            Matrix::Fcc,
        ];
        let ranges = [Range::Narrow, Range::Full];
        let subsamplings = [
            ChromaSubsampling::Cs420,
            ChromaSubsampling::Cs422,
            ChromaSubsampling::Cs444,
            ChromaSubsampling::Cs411,
            ChromaSubsampling::Cs410,
            ChromaSubsampling::Cs440,
        ];

        // 1. Exhaustive table check across every `(matrix, range)` and a dense `(Y, Cb, Cr)` grid
        //    covering all 256 chroma levels, clamping extremes, and rounding boundaries.
        let sample_ys: [u8; 16] = [
            0, 1, 15, 16, 17, 63, 64, 127, 128, 191, 234, 235, 236, 253, 254, 255,
        ];
        for matrix in matrices {
            for range in ranges {
                let table =
                    SparseTable8::for_matrix_range(matrix, range).expect("weighted table exists");
                let depth8 = BitDepth::new(8).expect("8-bit");
                for &y in &sample_ys {
                    for cb in (0_u8..=255).step_by(5) {
                        for cr in (0_u8..=255).step_by(5) {
                            let got = table.ycbcr_to_rgb8(y, cb, cr);
                            let exp16 = crate::conversion::ycbcr_to_rgb(
                                [u16::from(y), u16::from(cb), u16::from(cr)],
                                matrix,
                                range,
                                depth8,
                            );
                            let exp = [
                                u8::try_from(exp16[0]).expect("8-bit r"),
                                u8::try_from(exp16[1]).expect("8-bit g"),
                                u8::try_from(exp16[2]).expect("8-bit b"),
                            ];
                            assert_eq!(
                                got, exp,
                                "SparseTable8 mismatch for {matrix:?} {range:?} y={y} cb={cb} cr={cr}"
                            );
                        }
                    }
                }
                // Check every single 0..=255 chroma value at neutral/extreme luma.
                for v in 0_u8..=255 {
                    for &(y, cb, cr) in &[(v, 128, v), (v, v, 128), (128, v, 255 - v)] {
                        let got = table.ycbcr_to_rgb8(y, cb, cr);
                        let exp16 = crate::conversion::ycbcr_to_rgb(
                            [u16::from(y), u16::from(cb), u16::from(cr)],
                            matrix,
                            range,
                            depth8,
                        );
                        let exp = [
                            u8::try_from(exp16[0]).expect("8-bit r"),
                            u8::try_from(exp16[1]).expect("8-bit g"),
                            u8::try_from(exp16[2]).expect("8-bit b"),
                        ];
                        assert_eq!(
                            got, exp,
                            "SparseTable8 full-256 mismatch for {matrix:?} {range:?} ({y},{cb},{cr})"
                        );
                    }
                }
            }
        }

        // 2. Full-frame pixel-for-pixel differential check against `rgb_band_into_8_soa` across
        //    matrices, ranges, subsamplings, aligned & odd sizes, and both `PlanarYCbCr8` and
        //    8-bit `PlanarYCbCr`.
        for matrix in matrices {
            for range in ranges {
                for subsampling in subsamplings {
                    for &(w, h) in &[(64_u32, 16_u32), (65_u32, 17_u32)] {
                        let frame8 = make_ycbcr8_frame(
                            w,
                            h,
                            0,
                            25,
                            matrix,
                            range,
                            subsampling,
                            |r, c| u8::try_from((r * 19 + c * 7 + 3) & 0xFF).expect("u8"),
                            |r, c| {
                                (
                                    u8::try_from((r * 31 + c * 13 + 17) & 0xFF).expect("u8"),
                                    u8::try_from((r * 23 + c * 29 + 211) & 0xFF).expect("u8"),
                                )
                            },
                        );
                        assert!(frame_supports_sparse_ycbcr(&frame8));

                        let frame16 = match frame8.pixels() {
                            Pixels::PlanarYCbCr8 {
                                subsampling: sub,
                                y,
                                cb,
                                cr,
                            } => Frame::new(
                                *frame8.format(),
                                frame8.timestamp(),
                                Pixels::PlanarYCbCr {
                                    subsampling: *sub,
                                    y: y.iter().copied().map(u16::from).collect(),
                                    cb: cb.iter().copied().map(u16::from).collect(),
                                    cr: cr.iter().copied().map(u16::from).collect(),
                                },
                            )
                            .expect("valid 8-bit PlanarYCbCr"),
                            _ => unreachable!(),
                        };
                        assert!(frame_supports_sparse_ycbcr(&frame16));

                        let width = w as usize;
                        let height = h as usize;
                        let mut exp_r = vec![0_u8; width * height];
                        let mut exp_g = vec![0_u8; width * height];
                        let mut exp_b = vec![0_u8; width * height];
                        crate::conversion::rgb_band_into_8_soa(
                            &frame8, 0, &mut exp_r, &mut exp_g, &mut exp_b,
                        );

                        for (kind, frame) in [("PlanarYCbCr8", frame8), ("PlanarYCbCr", frame16)] {
                            let cert_frame = CertFrame {
                                number: 1,
                                raw_frame: Some(std::sync::Arc::new(frame)),
                                has_rgb: false,
                                pixels_accessed: false,
                                r: Vec::new(),
                                g: Vec::new(),
                                b: Vec::new(),
                                red_bits: Vec::new(),
                                red_min_w: 0,
                                red_max_w: 0,
                                red_popcount: 0,
                                any_red: false,
                                far_non_red_bits: Vec::new(),
                                has_far_non_red: false,
                                tile_red_uv: Vec::new(),
                                tile_nonred_uv: Vec::new(),
                                tile_red_uv_valid: Vec::new(),
                                tile_nonred_uv_valid: Vec::new(),
                                computed_cohort_mask: 0,
                                chg_opp_bits: Vec::new(),
                                chg_min_w: 0,
                                chg_max_w: 0,
                                has_chg_opp: false,
                                qual_origins: Vec::new(),
                            };
                            let src = cert_frame
                                .try_pixel_source()
                                .expect("sparse pixel source available");
                            assert!(matches!(
                                src,
                                PixelSource::YCbCr8(_) | PixelSource::YCbCr16(_)
                            ));
                            for row in 0..height {
                                for col in 0..width {
                                    let i = row * width + col;
                                    let got = src.rgb8(i, row, col);
                                    let exp = [exp_r[i], exp_g[i], exp_b[i]];
                                    assert_eq!(
                                        got, exp,
                                        "{kind} mismatch at ({col},{row}) for {matrix:?} {range:?} {subsampling:?} {w}x{h}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies zero-allocation sparse YCbCr online Level 1, restricted DP, real flashes, and YCgCo fallback against eager"
    )]
    fn sparse_ycbcr_online_level1_and_restricted_dp_match_eager_without_rgb_alloc() {
        use crate::frame::ChromaSubsampling;

        // Distinct BT.709 / BT.601 / BT.2020 YCbCr triples:
        //   - Saturated red: `(81, 90, 240)` -> bright saturated red across BT.601/709/2020 Narrow/Full
        //   - Pink (within 1/5 of saturated red): `(160, 110, 185)`
        //   - Deep blue (far non-red): `(41, 240, 110)`
        //   - Neutral grey background: `(120, 128, 128)`
        let red_ycc = (81_u8, 90_u8, 240_u8);
        let pink_ycc = (160_u8, 110_u8, 185_u8);
        let blue_ycc = (41_u8, 240_u8, 110_u8);
        let grey_ycc = (120_u8, 128_u8, 128_u8);

        // Case 1: Multi-batch synchronous online Level 1 across 4:2:0, 4:2:2, 4:4:4 (aligned 128x48
        // and odd 101x40) with BT.709 Narrow, BT.601 Full, and BT.2020 Narrow.
        // Verifies ZERO full-frame `extract_rgb8_only` (`!has_rgb` and `r.is_empty()` in `online_l1`
        // ring!) and 100% bit-exact parity with eager!
        for &(width, height, matrix, range, sub) in &[
            (
                128_u32,
                48_u32,
                Matrix::Bt709,
                Range::Narrow,
                ChromaSubsampling::Cs420,
            ),
            (
                128_u32,
                48_u32,
                Matrix::Bt601,
                Range::Full,
                ChromaSubsampling::Cs422,
            ),
            (
                128_u32,
                48_u32,
                Matrix::Bt2020NonConstant,
                Range::Narrow,
                ChromaSubsampling::Cs444,
            ),
            (
                101_u32,
                40_u32,
                Matrix::Bt709,
                Range::Narrow,
                ChromaSubsampling::Cs420,
            ),
        ] {
            let v_shift = sub.vertical_shift();
            let red_rows = (height as usize) * 2 / 5; // 40% > 25%
            let frames: Vec<Frame> = (0..130_i64)
                .map(|pts| {
                    // Frames 0..55: blue (evicts frame 1 under small recent budget).
                    // Frames 55..130: alternating red/pink every 2 frames so Level 1 runs across
                    // multiple batches and leaves `online_l1` active at end of `feed`.
                    let (luma_v, blue_v, red_v) = if pts < 55 {
                        blue_ycc
                    } else if (pts / 2) % 2 == 0 {
                        red_ycc
                    } else {
                        pink_ycc
                    };
                    make_ycbcr8_frame(
                        width,
                        height,
                        pts,
                        25,
                        matrix,
                        range,
                        sub,
                        |r, _| if r < red_rows { luma_v } else { grey_ycc.0 },
                        |cr_row, _| {
                            if (cr_row << v_shift) < red_rows {
                                (blue_v, red_v)
                            } else {
                                (grey_ycc.1, grey_ycc.2)
                            }
                        },
                    )
                })
                .collect();

            let expected = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &frames);
            let mut parallel = ParallelAnalyzer::new(
                &[OFCOM_ANNEX_1, ISO_9241_391],
                ViewingCondition::Default,
                *frames[0].format(),
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                1 << 20,
            )
            .expect("parallel");
            let (cw, ch) = sub.chroma_size(width as usize, height as usize);
            let frame_bytes = (width as usize) * (height as usize) + 2 * cw * ch;
            parallel.keep_recent(frame_bytes * 40); // ~40 frames => >25f window, frame 1 evicts before pts=55
            parallel
                .feed(|offer| {
                    for (i, f) in frames.iter().enumerate() {
                        let next = frames.get(i + 1).map(Frame::timestamp);
                        assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                    }
                })
                .expect("feed");
            {
                let lazy = parallel
                    .primary_mut()
                    .lazy_red_share
                    .as_deref_mut()
                    .expect("lazy active");
                lazy.join_bg_worker();
                assert!(
                    lazy.stats.l1_push_f > 0,
                    "expected online Level 1 to run on {width}x{height} {matrix:?} {sub:?}"
                );
                assert!(
                    lazy.stats.l1_rgb_f > 0,
                    "expected sparse YCbCr check to run on {width}x{height} {matrix:?} {sub:?}"
                );
                assert_eq!(
                    lazy.stats.l1_full_rgb_alloc_f, 0,
                    "PlanarYCbCr8 must NOT allocate full-frame RGB8 in AsyncLazyRedWorker ({width}x{height} {matrix:?} {sub:?})"
                );
                if let Some(cert) = &lazy.online_l1 {
                    for cf in &cert.ring {
                        assert!(
                            !cf.has_rgb && cf.r.is_empty() && cf.g.is_empty() && cf.b.is_empty(),
                            "PlanarYCbCr8 must NOT allocate full-frame RGB8 in Level1Certifier ({width}x{height} {matrix:?} {sub:?})"
                        );
                    }
                }
            }
            parallel.replay_recent(None, |_, _| {});
            assert_eq!(parallel.replay_stretches(None), []);
            let got = parallel.finish(None).expect("finish").expect("resolved");
            assert_eq!(
                got, expected,
                "sparse YCbCr online Level 1 mismatch for {width}x{height} {matrix:?} {range:?} {sub:?}"
            );
        }

        // Case 2: Disjoint staggered red regions on 128x48 BT.709 Narrow 4:2:0 that reach
        // `certify_restricted_dp` (two non-overlapping 30% regions flashing once each -> frame-level
        // DAG has chain length 2 >= k_break, yet per-pixel DP stays <= 1 and certifies without
        // full-frame RGB8 extraction!) + real gradual flash after frame-1 eviction.
        let dp_frames: Vec<Frame> = (0..120_i64)
            .map(|pts| {
                // Region A (rows 0..16, 33%): blue -> pink -> red -> blue at pts 65..69
                // Region B (rows 16..32, 33%): blue -> pink -> red -> blue at pts 73..77
                // Region C (rows 32..48, 33%): static grey
                let color_a = match pts {
                    65 | 67 => pink_ycc,
                    66 => red_ycc,
                    _ => blue_ycc,
                };
                let color_b = match pts {
                    73 | 75 => pink_ycc,
                    74 => red_ycc,
                    _ => blue_ycc,
                };
                make_ycbcr8_frame(
                    128,
                    48,
                    pts,
                    25,
                    Matrix::Bt709,
                    Range::Narrow,
                    ChromaSubsampling::Cs420,
                    |r, _| {
                        if r < 16 {
                            color_a.0
                        } else if r < 32 {
                            color_b.0
                        } else {
                            grey_ycc.0
                        }
                    },
                    |cr_row, _| {
                        let r = cr_row << 1;
                        if r < 16 {
                            (color_a.1, color_a.2)
                        } else if r < 32 {
                            (color_b.1, color_b.2)
                        } else {
                            (grey_ycc.1, grey_ycc.2)
                        }
                    },
                )
            })
            .collect();
        let exp_dp = run_eager(&RULE_SETS, &dp_frames);
        let mut par_dp = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *dp_frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_dp.keep_recent(450 * 1024);
        par_dp
            .feed(|offer| {
                for (i, f) in dp_frames.iter().enumerate() {
                    let next = dp_frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        par_dp.replay_recent(None, |_, _| {});
        let dp_stretches = par_dp.replay_stretches(None);
        for (first, last) in dp_stretches {
            for pos in first..=last {
                par_dp.replay(pos, &dp_frames[usize::try_from(pos).expect("pos")]);
            }
        }
        let got_dp = par_dp.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_dp, exp_dp);

        // Case 3: Unusual matrix (`Matrix::Ycgco`) gracefully falls back to parallel
        // `extract_rgb8_only` without panicking and matches eager bit-exact!
        let ycgco_frames: Vec<Frame> = (0..120_i64)
            .map(|pts| {
                // YCgCo: R = Y - Cg + Co, G = Y + Cg, B = Y - Cg - Co (Cg = cb - 128, Co = cr - 128)
                // Red ~(240, 10, 10): Y=67, Cg=-57 (cb=71), Co=115 (cr=243) -> R=239, G=10, B=9
                // Pink ~(240, 130, 130): Y=157, Cg=-27 (cb=101), Co=55 (cr=183) -> R=239, G=130, B=129
                // Blue ~(10, 10, 240): Y=67, Cg=-57 (cb=71), Co=-115 (cr=13) -> R=9, G=10, B=239
                let (yv, cbv, crv) = if pts < 55 {
                    (67_u8, 71_u8, 13_u8)
                } else if (pts / 2) % 2 == 0 {
                    (67_u8, 71_u8, 243_u8)
                } else {
                    (157_u8, 101_u8, 183_u8)
                };
                make_ycbcr8_frame(
                    64,
                    40,
                    pts,
                    25,
                    Matrix::Ycgco,
                    Range::Full,
                    ChromaSubsampling::Cs444,
                    |r, _| if r < 16 { yv } else { 100 },
                    |r, _| if r < 16 { (cbv, crv) } else { (128, 128) },
                )
            })
            .collect();
        let exp_ycgco = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &ycgco_frames);
        let mut par_ycgco = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1, ISO_9241_391],
            ViewingCondition::Default,
            *ycgco_frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_ycgco.keep_recent(400 * 1024);
        par_ycgco
            .feed(|offer| {
                for (i, f) in ycgco_frames.iter().enumerate() {
                    let next = ycgco_frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        par_ycgco.replay_recent(None, |_, _| {});
        assert_eq!(par_ycgco.replay_stretches(None), []);
        let got_ycgco = par_ycgco.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_ycgco, exp_ycgco);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "tests recent_evicted grace tail, O(1) pre_or/pre_and equivalence, and sparse YCbCr red-bit packing"
    )]
    fn recent_evicted_grace_tail_and_pre_or_and_and_sparse_ycbcr_red_pack_are_bit_exact() {
        use super::{
            PRE_OPP_CHUNK, Pass1RedBitsRef, RECENT_EVICTED_CAP, SparseTable8, compute_min_red_cr,
            extract_rgb8_and_red_bits_only, fill_pre_or_and, pack_red_bits_from_sparse_ycbcr,
        };
        use crate::bands::Bands;
        use crate::colour::Primaries;
        use crate::flash::admission::FrameSize;
        use crate::frame::{BitDepth, ChromaSubsampling};
        use crate::photometry::{Photometer, PhotometricModel};

        // 1. O(1) `(pre_or, pre_and)` matches the 25-origin inner loop bit-for-bit across
        //    all-Some, mixed-with-None, cur-None, and >256-word spans.
        let n_words = 600_usize;
        let mut seed = 0x517C_C1B7_2722_0A95_u64;
        let mut next_u64 = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let cur_buf: Vec<u64> = (0..n_words).map(|_| next_u64()).collect();
        let origin_bufs: Vec<Vec<u64>> = (0..25)
            .map(|_| (0..n_words).map(|_| next_u64()).collect())
            .collect();

        for (cur_opt, has_none_origin) in [
            (Some(cur_buf.as_slice()), false),
            (Some(cur_buf.as_slice()), true),
            (None, false),
            (None, true),
        ] {
            let pre_origins: Vec<Option<&[u64]>> = origin_bufs
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    if has_none_origin && i == 13 {
                        None
                    } else {
                        Some(b.as_slice())
                    }
                })
                .collect();
            let mut pre_or = [0_u64; PRE_OPP_CHUNK];
            let mut pre_and = [0_u64; PRE_OPP_CHUNK];
            let mut off = 0_usize;
            while off < n_words {
                let len = (n_words - off).min(PRE_OPP_CHUNK);
                fill_pre_or_and(
                    &pre_origins,
                    off,
                    len,
                    cur_opt.is_some(),
                    &mut pre_or,
                    &mut pre_and,
                );
                for i in 0..len {
                    let w = off + i;
                    let cur_w = cur_opt.map_or(0, |b| b[w]);
                    let got = if cur_opt.is_some() {
                        (cur_w & !pre_and[i]) | (!cur_w & pre_or[i])
                    } else {
                        pre_or[i]
                    };
                    let mut expected = 0_u64;
                    for &o in &pre_origins {
                        expected |= cur_w ^ o.map_or(0, |b| b[w]);
                    }
                    assert_eq!(got, expected, "mismatch at word {w}");
                }
                off += len;
            }
        }

        // 2. `pack_red_bits_from_sparse_ycbcr` matches `extract_rgb8_and_red_bits_only` bit-for-bit
        //    across weighted matrices, ranges, subsamplings, and both aligned & unaligned widths.
        let ofcom_photo = Photometer::new(
            PhotometricModel::OfcomTable,
            BitDepth::new(8).expect("8-bit"),
            Range::Narrow,
            Primaries::Bt709,
        );
        let table_256: [u32; 256] = ofcom_photo.table().try_into().expect("256 table");
        let bands = Bands::new(128);
        for &(matrix, range, sub, w, h) in &[
            (
                Matrix::Bt709,
                Range::Narrow,
                ChromaSubsampling::Cs420,
                128,
                32,
            ),
            (
                Matrix::Bt709,
                Range::Full,
                ChromaSubsampling::Cs422,
                128,
                24,
            ),
            (
                Matrix::Bt601,
                Range::Narrow,
                ChromaSubsampling::Cs444,
                70,
                18,
            ),
            (
                Matrix::Bt2020NonConstant,
                Range::Narrow,
                ChromaSubsampling::Cs420,
                64,
                20,
            ),
        ] {
            let frame = make_ycbcr8_frame(
                w,
                h,
                0,
                25,
                matrix,
                range,
                sub,
                |r, c| u8::try_from((r * 13 + c * 7) % 256).unwrap(),
                |r, c| {
                    let cb = u8::try_from((r * 29 + c * 11) % 256).unwrap();
                    let cr = u8::try_from((r * 17 + c * 19) % 256).unwrap();
                    (cb, cr)
                },
            );
            let fsize = FrameSize {
                width: w as usize,
                height: h as usize,
            };
            let table = SparseTable8::for_matrix_range(matrix, range).expect("table");
            let min_cr = compute_min_red_cr(table, &table_256);
            assert!(min_cr > 128, "min_red_cr must reject Cr <= 128");
            let mut sparse_bits = Vec::new();
            let sparse_res = pack_red_bits_from_sparse_ycbcr(
                &frame,
                fsize,
                &table_256,
                min_cr,
                &mut sparse_bits,
                &bands,
            );
            let mut r = Vec::new();
            let mut g = Vec::new();
            let mut b = Vec::new();
            let mut ref_bits = Vec::new();
            let ref_res = extract_rgb8_and_red_bits_only(
                &frame,
                fsize,
                &table_256,
                &mut r,
                &mut g,
                &mut b,
                &mut ref_bits,
                &bands,
            );
            assert_eq!(sparse_res, ref_res);
            assert_eq!(sparse_bits, ref_bits);
        }

        // 3. `recent_evicted` grace tail serves `Pass1RedBitsRef::Slice` across 48-frame online
        //    batching after `window_frames` eviction and recycles cleanly on `prune_recent_evicted`.
        let red_ycc = (81_u8, 90_u8, 240_u8);
        let pink_ycc = (160_u8, 118_u8, 168_u8);
        let grey_ycc = (128_u8, 128_u8, 128_u8);
        let batch_frames: Vec<Frame> = (0..180_i64)
            .map(|pts| {
                let color = if pts < 25 {
                    grey_ycc
                } else if (pts / 3) % 2 == 0 {
                    red_ycc
                } else {
                    pink_ycc
                };
                make_ycbcr8_frame(
                    64,
                    40,
                    pts,
                    25,
                    Matrix::Bt709,
                    Range::Narrow,
                    ChromaSubsampling::Cs420,
                    |r, _| if r < 16 { color.0 } else { grey_ycc.0 },
                    |cr_row, _| {
                        if (cr_row << 1) < 16 {
                            (color.1, color.2)
                        } else {
                            (grey_ycc.1, grey_ycc.2)
                        }
                    },
                )
            })
            .collect();
        let exp = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &batch_frames);
        let mut par = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1, ISO_9241_391],
            ViewingCondition::Default,
            *batch_frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        // Evict frame 1 mid-clip so 48-frame online batching activates with >16 evicted frames.
        par.keep_recent(320 * 1024);
        par.feed(|offer| {
            for (i, f) in batch_frames.iter().enumerate() {
                let next = batch_frames.get(i + 1).map(Frame::timestamp);
                assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .expect("feed");
        if let Some(lazy) = par.primary_mut().lazy_red_share.as_ref() {
            // Verify frames recently evicted from `window_frames` remain readable via `recent_evicted`.
            if let Some(&(evicted_f, _)) = lazy.recent_evicted.back() {
                assert!(
                    matches!(
                        lazy.lookup_pass1_red_bits_ref(evicted_f),
                        Pass1RedBitsRef::Slice { .. }
                    ),
                    "evicted frame {evicted_f} must still resolve via recent_evicted grace tail"
                );
            }
            assert!(lazy.recent_evicted.len() <= RECENT_EVICTED_CAP);
        }
        par.replay_recent(None, |_, _| {});
        let stretches = par.replay_stretches(None);
        for (first, last) in stretches {
            for pos in first..=last {
                par.replay(pos, &batch_frames[usize::try_from(pos).expect("pos")]);
            }
        }
        let got = par.finish(None).expect("finish").expect("resolved");
        assert_eq!(got, exp);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies Wave 208 pre-extracted BT.709 uvd math and parallel tiled Level-1 parity"
    )]
    fn wave208_bt709_preextracted_uvd_and_tiled_eval_match_exact_reference() {
        use super::{
            bt709_fifth_fast_pair_uvd, bt709_uvd32_from_lin,
            bt709_within_fifth_of_saturated_red_from_lin,
        };
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::flash::red::{self, BeyondCache};
        use crate::frame::{BitDepth, ChromaSubsampling, FieldOrder, FrameFormat};
        use crate::photometry::{Photometer, PhotometricModel};
        use crate::rule_set::{ChromaticityDistance, Comparison, ISO_9241_391, OFCOM_ANNEX_1};
        use crate::viewing_condition::ViewingCondition;

        let format = FrameFormat {
            width: 256,
            height: 64,
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let photometer = Photometer::new(
            PhotometricModel::OfcomTable,
            format.bit_depth,
            format.colour.range,
            format.colour.primaries,
        );
        let table_256: [u32; 256] = photometer.table().try_into().expect("8-bit table");
        let strict_dist = ChromaticityDistance {
            numerator: 1,
            denominator: 5,
            comparison: Comparison::MoreThan,
        };
        let inclusive_dist = ChromaticityDistance {
            numerator: 1,
            denominator: 5,
            comparison: Comparison::OrMore,
        };
        // Exhaustive sampled grid covering dark, bright, saturated red, orange/pink boundary,
        // cyan/blue/green/white/black, verifying 100% bit-exact agreement with `red::is_far_pair_8`
        // and `red::within_fifth_of_saturated_red_8`.
        let samples: [[u8; 3]; 16] = [
            [0, 0, 0],
            [255, 0, 0],
            [200, 10, 10],
            [180, 60, 40],
            [180, 80, 70],
            [180, 95, 85],
            [220, 110, 105],
            [255, 128, 128],
            [255, 160, 140],
            [200, 140, 130],
            [128, 128, 128],
            [255, 255, 255],
            [0, 255, 0],
            [0, 0, 255],
            [16, 16, 16],
            [240, 50, 20],
        ];
        let mut cache_a = BeyondCache::new();
        let mut cache_b = BeyondCache::new();
        for a in samples {
            let rl = table_256[usize::from(a[0])];
            let gl = table_256[usize::from(a[1])];
            let bl = table_256[usize::from(a[2])];
            let fast_within = a[0] > a[1]
                && a[0] > a[2]
                && bt709_within_fifth_of_saturated_red_from_lin(rl, gl, bl);
            let ref_within =
                red::within_fifth_of_saturated_red_8(&photometer, &table_256, strict_dist, a);
            assert_eq!(fast_within, ref_within, "within_fifth mismatch for {a:?}");
            let uvd_a = bt709_uvd32_from_lin(rl, gl, bl);
            for b in samples {
                let uvd_b = bt709_uvd32_from_lin(
                    table_256[usize::from(b[0])],
                    table_256[usize::from(b[1])],
                    table_256[usize::from(b[2])],
                );
                for dist in [strict_dist, inclusive_dist] {
                    let fast_far = match bt709_fifth_fast_pair_uvd(uvd_a, uvd_b) {
                        Some(sep) => sep,
                        None => {
                            red::is_far_pair_8(&photometer, &table_256, dist, b, a, &mut cache_a)
                        }
                    };
                    let ref_far =
                        red::is_far_pair_8(&photometer, &table_256, dist, b, a, &mut cache_b);
                    assert_eq!(
                        fast_far, ref_far,
                        "is_far_pair mismatch for {a:?} vs {b:?} ({dist:?})"
                    );
                }
            }
        }

        // End-to-end parallel Level-1 certifier differential test with >128 words (`256 x 64` -> 256 words)
        // triggering multi-chunk `eval_range` L1-tiled origin-outer + `certify_restricted_dp` atomic early exit.
        let red_ycc = (81_u8, 90_u8, 240_u8);
        let orange_ycc = (150_u8, 108_u8, 175_u8);
        let blue_ycc = (41_u8, 240_u8, 110_u8);
        let grey_ycc = (128_u8, 128_u8, 128_u8);
        let frames: Vec<Frame> = (0..40_i64)
            .map(|pts| {
                let color = match pts % 4 {
                    0 => red_ycc,
                    1 => orange_ycc,
                    2 => blue_ycc,
                    _ => grey_ycc,
                };
                make_ycbcr8_frame(
                    256,
                    64,
                    pts,
                    25,
                    Matrix::Bt709,
                    Range::Narrow,
                    ChromaSubsampling::Cs420,
                    |r, _| if r < 32 { color.0 } else { grey_ycc.0 },
                    |cr_row, _| {
                        if (cr_row << 1) < 32 {
                            (color.1, color.2)
                        } else {
                            (grey_ycc.1, grey_ycc.2)
                        }
                    },
                )
            })
            .collect();
        let exp = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &frames);
        let mut par = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1, ISO_9241_391],
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par.feed(|offer| {
            for (i, f) in frames.iter().enumerate() {
                let next = frames.get(i + 1).map(Frame::timestamp);
                assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .expect("feed");
        let stretches = par.replay_stretches(None);
        for (first, last) in stretches {
            for pos in first..=last {
                par.replay(pos, &frames[usize::try_from(pos).expect("pos")]);
            }
        }
        let got = par.finish(None).expect("finish").expect("resolved");
        assert_eq!(got, exp);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies dual-photometry LazyRedShare on localized 341x256 WCAG red flashes without Level-2 fallback"
    )]
    fn dual_lazy_red_share_wcag_localized_window_flashes_certify_without_level2() {
        use crate::frame::ChromaSubsampling;

        // 1024x768 gives an exact 341x256 WCAG window (87,296 px, 25% limit = 21,824 px) while
        // whole-frame 25% limit is 196,608 px.
        let (w, h) = (1024_u32, 768_u32);
        let red_ycc = (81_u8, 90_u8, 240_u8);
        let blue_ycc = (41_u8, 240_u8, 110_u8);
        let grey_ycc = (128_u8, 128_u8, 128_u8);

        // Subcase A1: Localized 200x200 (40,000 px > 21,824 WCAG, << 196,608 whole-frame)
        // red/blue flash with 6 transitions inside 1s -> SampledRed emits count = 6 (k_break = 7),
        // OfcomTable certifies in Level 0, BT.1886 certifies without Level 2, and BOTH photometries
        // keep ShareStates::Empty throughout Pass 1!
        let frames_loc: Vec<Frame> = (0..36_i64)
            .map(|pts| {
                let is_red = matches!(pts, 10 | 11 | 14 | 15 | 18 | 19);
                let patch = if is_red { red_ycc } else { blue_ycc };
                make_ycbcr8_frame(
                    w,
                    h,
                    pts,
                    25,
                    Matrix::Bt709,
                    Range::Narrow,
                    ChromaSubsampling::Cs420,
                    |r, c| {
                        if r < 200 && c < 200 {
                            patch.0
                        } else {
                            grey_ycc.0
                        }
                    },
                    |cr_r, cr_c| {
                        if (cr_r << 1) < 200 && (cr_c << 1) < 200 {
                            (patch.1, patch.2)
                        } else {
                            (grey_ycc.1, grey_ycc.2)
                        }
                    },
                )
            })
            .collect();

        let exp_loc = run_eager(&RULE_SETS, &frames_loc);
        let wcag_red_max = exp_loc
            .results
            .iter()
            .find(|r| r.rule_set.id == WCAG_2_3_1.id)
            .expect("wcag")
            .transition_counts
            .iter()
            .filter(|c| c.kind == super::CountKind::Red)
            .map(|c| c.count)
            .max()
            .unwrap_or(0);
        assert_eq!(
            wcag_red_max, 6,
            "localized 200x200 flash must register 6 WCAG red transitions"
        );

        let mut par = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames_loc[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        assert!(
            par.primary_mut().lazy_red_share.is_some()
                && par.primary_mut().lazy_red_share_extra.is_none(),
            "All-6 must activate LazyRedShare ONLY for OfcomTable WholeFrame (BT.1886 runs eager in Pass 1)"
        );
        par.feed(|offer| {
            for (i, f) in frames_loc.iter().enumerate() {
                let next = frames_loc.get(i + 1).map(Frame::timestamp);
                assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .expect("feed");
        {
            let a = par.primary_mut();
            let lazy = a.lazy_red_share.as_deref().expect("ofcom lazy");
            match &a.red_detections[lazy.red_detection].gradual {
                Some(super::GradualRed::RedShare { states, .. }) => {
                    assert!(
                        matches!(states, ShareStates::Empty),
                        "deferred photometry {} RedShare must stay ShareStates::Empty in Pass 1",
                        lazy.photometry
                    );
                }
                other => panic!("unexpected gradual state: {other:?}"),
            }
            assert_eq!(
                lazy.last_pending_candidate, 0,
                "40,000 px localized flash must stay certified in Level 0 for OfcomTable"
            );
        }
        let (got_loc, _, retries_loc) = run_parallel_seq_retry(&RULE_SETS, &frames_loc, 4);
        assert!(
            retries_loc.is_empty(),
            "SampledRed-dominated localized 341x256 WCAG flash must certify with 0 Level-2 retries, got {retries_loc:?}"
        );
        assert_eq!(got_loc, exp_loc);
        assert_eq!(run_parallel_readers(&RULE_SETS, &frames_loc), exp_loc);

        // Subcase A2: Localized 200x200 single-channel red/black flash with 8+ transitions ->
        // triggers WCAG synchronized_red failure via SingleChannel, dominating RedShare with
        // 0 Level-2 retries!
        let frames_sc_fail: Vec<Frame> = (0..36_i64)
            .map(|pts| {
                let is_red = (10..=26).contains(&pts) && pts % 2 == 0;
                make_rgb_frame(w, h, pts, 25, |r, c| {
                    if r < 200 && c < 200 {
                        if is_red { [245, 5, 5] } else { [5, 5, 5] }
                    } else {
                        [100, 100, 100]
                    }
                })
            })
            .collect();
        let exp_sc_fail = run_eager(&RULE_SETS, &frames_sc_fail);
        assert!(
            exp_sc_fail
                .results
                .iter()
                .find(|r| r.rule_set.id == WCAG_2_3_1.id)
                .expect("wcag")
                .failures
                .iter()
                .any(|f| f.kind == crate::rule_set::FlashKind::Red && f.synchronized_red),
            "single-channel red/black localized flash must trigger WCAG synchronized_red failure"
        );
        let (got_sc_fail, _, retries_sc_fail) =
            run_parallel_seq_retry(&RULE_SETS, &frames_sc_fail, 4);
        assert!(
            retries_sc_fail.is_empty(),
            "SingleChannel-dominated WCAG red failure must certify with 0 Level-2 retries, got {retries_sc_fail:?}"
        );
        assert_eq!(got_sc_fail, exp_sc_fail);
        assert_eq!(
            run_parallel_readers(&RULE_SETS, &frames_sc_fail),
            exp_sc_fail
        );

        // Subcase A3: Multi-channel localized 200x200 red/blue failure where SampledRed fires
        // (synchronized_red=false), SingleChannel emits 0 (R and B both change), and RedShare8
        // genuinely flips synchronized_red=true -> MUST fall back to Level 2 and match bit-exact!
        let frames_multi_fail: Vec<Frame> = (0..36_i64)
            .map(|pts| {
                let is_red = (10..=26).contains(&pts) && pts % 2 == 0;
                let patch = if is_red { red_ycc } else { blue_ycc };
                make_ycbcr8_frame(
                    w,
                    h,
                    pts,
                    25,
                    Matrix::Bt709,
                    Range::Narrow,
                    ChromaSubsampling::Cs420,
                    |r, c| {
                        if r < 200 && c < 200 {
                            patch.0
                        } else {
                            grey_ycc.0
                        }
                    },
                    |cr_r, cr_c| {
                        if (cr_r << 1) < 200 && (cr_c << 1) < 200 {
                            (patch.1, patch.2)
                        } else {
                            (grey_ycc.1, grey_ycc.2)
                        }
                    },
                )
            })
            .collect();
        let exp_multi_fail = run_eager(&RULE_SETS, &frames_multi_fail);
        let (got_multi_fail, _, retries_multi_fail) =
            run_parallel_seq_retry(&RULE_SETS, &frames_multi_fail, 4);
        assert!(
            retries_multi_fail.is_empty(),
            "eager BT.1886 in Pass 1 must resolve localized WCAG multi-channel failure with 0 Level-2 retries, got {retries_multi_fail:?}"
        );
        assert_eq!(got_multi_fail, exp_multi_fail);
        assert_eq!(
            run_parallel_readers(&RULE_SETS, &frames_multi_fail),
            exp_multi_fail
        );

        // Subcase B: Two disjoint localized 160x160 (25,600 px > 21,824) red patches at opposite
        // corners turning red at frames 10 and 14 -> exercises Level-1 windowed `eval_range` and
        // windowed Check 3 `certify_restricted_dp` with 0 Level-2 retries!
        let frames_two: Vec<Frame> = (0..32_i64)
            .map(|pts| {
                let a_red = pts >= 10;
                let b_red = pts >= 14;
                make_ycbcr8_frame(
                    w,
                    h,
                    pts,
                    25,
                    Matrix::Bt709,
                    Range::Narrow,
                    ChromaSubsampling::Cs420,
                    |r, c| {
                        if r < 160 && c < 160 {
                            if a_red { red_ycc.0 } else { blue_ycc.0 }
                        } else if (560..720).contains(&r) && (800..960).contains(&c) {
                            if b_red { red_ycc.0 } else { blue_ycc.0 }
                        } else {
                            grey_ycc.0
                        }
                    },
                    |cr_r, cr_c| {
                        let r = cr_r << 1;
                        let c = cr_c << 1;
                        if r < 160 && c < 160 {
                            if a_red {
                                (red_ycc.1, red_ycc.2)
                            } else {
                                (blue_ycc.1, blue_ycc.2)
                            }
                        } else if (560..720).contains(&r) && (800..960).contains(&c) {
                            if b_red {
                                (red_ycc.1, red_ycc.2)
                            } else {
                                (blue_ycc.1, blue_ycc.2)
                            }
                        } else {
                            (grey_ycc.1, grey_ycc.2)
                        }
                    },
                )
            })
            .collect();
        let exp_two = run_eager(&RULE_SETS, &frames_two);
        let (got_two, _, retries_two) = run_parallel_seq_retry(&RULE_SETS, &frames_two, 4);
        assert!(
            retries_two.is_empty(),
            "two disjoint 160x160 WCAG patches must certify with 0 Level-2 retries, got {retries_two:?}"
        );
        assert_eq!(got_two, exp_two);
        assert_eq!(run_parallel_readers(&RULE_SETS, &frames_two), exp_two);
    }

    #[test]
    fn dual_lazy_red_share_distributed_multi_window_red_certified_by_coarse_tiles() {
        use crate::frame::ChromaSubsampling;

        // 1024x768 (WCAG 341x256 window -> limit = 21,824 px).
        // Place 9 flashing 72x72 (5,184 px each) red patches on a 3x3 grid spaced >341px in X and
        // >256px in Y -> 46,656 changing red px globally (> 2x WCAG limit!), yet every 341x256
        // window sees at most one 72x72 patch (CoarseTiles upper bound <= 21,824) -> certified
        // directly in Level 0 with 0 candidates and 0 replay stretches!
        let (w, h) = (1024_u32, 768_u32);
        let red_ycc = (81_u8, 90_u8, 240_u8);
        let blue_ycc = (41_u8, 240_u8, 110_u8);
        let grey_ycc = (128_u8, 128_u8, 128_u8);
        let in_patch = |r: usize, c: usize| -> bool {
            let y_ok = (64..136).contains(&r) || (336..408).contains(&r) || (608..680).contains(&r);
            let x_ok = (64..136).contains(&c) || (448..520).contains(&c) || (832..904).contains(&c);
            y_ok && x_ok
        };
        let frames: Vec<Frame> = (0..45_i64)
            .map(|pts| {
                let is_red = (pts / 3) % 2 == 1;
                let patch = if is_red { red_ycc } else { blue_ycc };
                make_ycbcr8_frame(
                    w,
                    h,
                    pts,
                    25,
                    Matrix::Bt709,
                    Range::Narrow,
                    ChromaSubsampling::Cs420,
                    |r, c| if in_patch(r, c) { patch.0 } else { grey_ycc.0 },
                    |cr_r, cr_c| {
                        if in_patch(cr_r << 1, cr_c << 1) {
                            (patch.1, patch.2)
                        } else {
                            (grey_ycc.1, grey_ycc.2)
                        }
                    },
                )
            })
            .collect();

        let expected = run_eager(&RULE_SETS, &frames);
        let mut par = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            0,
        )
        .expect("parallel");
        par.feed(|offer| {
            for (i, f) in frames.iter().enumerate() {
                let next = frames.get(i + 1).map(Frame::timestamp);
                assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .expect("feed");
        {
            let a = par.primary_mut();
            let ofcom = a.lazy_red_share.as_deref().expect("ofcom lazy");
            assert!(
                a.lazy_red_share_extra.is_none(),
                "BT.1886 must run eager in Pass 1 without a second LazyRedShare"
            );
            assert_eq!(ofcom.last_pending_candidate, 0);
        }
        assert_eq!(par.replay_stretches(None), []);
        let got = par.finish(None).expect("finish").expect("resolved");
        assert_eq!(got, expected);
        assert_eq!(run_parallel_readers(&RULE_SETS, &frames), expected);
    }

    #[test]
    fn dual_lazy_red_share_adversarial_gradual_wcag_window_triggers_level2_bit_exact() {
        // Adversarial gradual non-single-channel red oscillation inside a localized 200x200
        // (40,000 px > 21,824 WCAG, << 196,608 whole-frame) patch at 1024x768 @ 50fps:
        // - R stays fixed at 220 while BOTH G and B ramp together ([200, 160, 120, 10, 120, 160]):
        //   - SingleChannel emits 0 (G and B both change on every step),
        //   - SampledRed emits 0 (66 ms step < 1/5 chromaticity distance),
        //   - Whole-frame Ofcom/ISO/ITU/NHK emit 0 (40,000 <= 196,608),
        //   - ONLY BT.1886 RedShare8 on WCAG's 341x256 window emits count = 7 -> synchronized_red
        //     WCAG failure!
        let (w, h) = (1024_u32, 768_u32);
        let fast_ramp: &[u8] = &[200, 160, 120, 10, 120, 160];
        let mut frames = Vec::with_capacity(75);
        for pts in 0..75_i64 {
            let gb = if (20..68).contains(&pts) {
                fast_ramp[usize::try_from(pts - 20).expect("non-negative") % fast_ramp.len()]
            } else {
                200
            };
            frames.push(make_rgb_frame(w, h, pts, 50, |r, c| {
                if (100..300).contains(&r) && (100..300).contains(&c) {
                    [220, gb, gb]
                } else {
                    [100, 100, 100]
                }
            }));
        }

        let expected = run_eager(&RULE_SETS, &frames);
        let wcag_res = expected
            .results
            .iter()
            .find(|r| r.rule_set.id == WCAG_2_3_1.id)
            .expect("wcag");
        let wcag_sync_red_fails: Vec<_> = wcag_res
            .failures
            .iter()
            .filter(|f| {
                f.kind == crate::rule_set::FlashKind::Red
                    && f.synchronized_red
                    && f.window.is_some()
            })
            .collect();
        assert!(
            !wcag_sync_red_fails.is_empty(),
            "adversarial gradual non-single-channel 200x200 ramp must produce a windowed WCAG synchronized_red failure"
        );
        let ofcom_red_fails = expected
            .results
            .iter()
            .find(|r| r.rule_set.id == OFCOM_ANNEX_1.id)
            .expect("ofcom")
            .failures
            .iter()
            .filter(|f| f.kind == crate::rule_set::FlashKind::Red)
            .count();
        assert_eq!(
            ofcom_red_fails, 0,
            "localized 40,000 px patch must not fail whole-frame Ofcom"
        );

        // 1. External sequential retry path -> BT.1886 runs eager in Pass 1 (0 Level-2 retries) and matches bit-exact.
        let (got_seq, _, retries_seq) = run_parallel_seq_retry(&RULE_SETS, &frames, 4);
        assert!(
            retries_seq.is_empty(),
            "eager BT.1886 in Pass 1 must resolve WCAG RedShare-only oscillation with 0 Level-2 retries, got {retries_seq:?}"
        );
        assert_eq!(got_seq, expected);

        // 2. Parallel reader path -> bit-exact match.
        let got_par = run_parallel_readers(&RULE_SETS, &frames);
        assert_eq!(got_par, expected);

        // 3. In-memory retained window (`StreamingLevel2`) path -> 0 disk replay stretches, bit-exact match.
        let mut par_win = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_win.keep_recent(512 << 20);
        par_win
            .feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        par_win.replay_recent(None, |_, _| {});
        assert_eq!(
            par_win.replay_stretches(None),
            [],
            "retained in-memory window must settle WCAG Level-2 with 0 external replay stretches"
        );
        let got_win = par_win.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_win, expected);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies SafeNonRedTable soundness across models/ranges plus PlanarYCbCr8 bit packing"
    )]
    fn wave211b_safe_non_red_y_table_and_fnr_pack_are_sound_and_exact() {
        use super::{
            Bands, FrameSize, SparseTable8, compute_safe_non_red_y_table, is_zero_light_rgb8,
            pack_far_non_red_bits_ycbcr8,
        };
        use crate::flash::red;
        use crate::photometry::{Photometer, PhotometricModel};
        use crate::rule_set::{ChromaticityDistance, Comparison};

        let bt1886 = Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).expect("8-bit"),
            Range::Narrow,
            Primaries::Bt709,
        );
        let ofcom = Photometer::new(
            PhotometricModel::OfcomTable,
            BitDepth::new(8).expect("8-bit"),
            Range::Narrow,
            Primaries::Bt709,
        );
        let dist = ChromaticityDistance {
            numerator: 1,
            denominator: 5,
            comparison: Comparison::OrMore,
        };

        for (photometer, name) in [(&bt1886, "bt1886"), (&ofcom, "ofcom")] {
            let table_256: [u32; 256] = photometer.table().try_into().expect("256 table");
            for range in [Range::Narrow, Range::Full] {
                let sparse = SparseTable8::for_matrix_range(Matrix::Bt709, range)
                    .expect("BT.709 sparse table");
                let safe_tbl = compute_safe_non_red_y_table(sparse, &table_256);

                // Verify `cr_max_safe_y` matches column max across all `cb`.
                for cr in 0..=u8::MAX {
                    let expected_max = (0..=u8::MAX)
                        .map(|cb| safe_tbl.unsafe_y[(usize::from(cb) << 8) | usize::from(cr)])
                        .max()
                        .unwrap_or(0);
                    assert_eq!(
                        safe_tbl.cr_max_safe_y[usize::from(cr)],
                        expected_max,
                        "cr_max_safe_y mismatch for {name} {range:?} cr={cr}"
                    );
                }

                // Soundness spot-check across a dense grid of (cb, cr) and ALL y in 0..=255:
                // every pixel with `y < unsafe_y` MUST be zero-light OR within 1/5 of sat-red.
                for cb in (0..=255_u8).step_by(5) {
                    for cr in (0..=255_u8).step_by(5) {
                        let thresh = safe_tbl.unsafe_y[(usize::from(cb) << 8) | usize::from(cr)];
                        let off = sparse.chroma_offsets(cb, cr);
                        for y in 0..thresh {
                            let rgb = SparseTable8::add_luma8(y, off);
                            let zero = is_zero_light_rgb8(rgb, &table_256);
                            let near = red::within_fifth_of_saturated_red_8(
                                photometer, &table_256, dist, rgb,
                            );
                            assert!(
                                zero || near,
                                "unsound safe_y for {name} {range:?} y={y} cb={cb} cr={cr} thresh={thresh} rgb={rgb:?}"
                            );
                        }
                    }
                }
            }
        }

        // Verify `pack_far_non_red_bits_ycbcr8` matches scalar reference bit-for-bit on 4:2:0.
        let (w, h) = (128_u32, 48_u32);
        let frame_size = FrameSize {
            width: w as usize,
            height: h as usize,
        };
        let frame = make_ycbcr8_frame(
            w,
            h,
            0,
            25,
            Matrix::Bt709,
            Range::Narrow,
            crate::frame::ChromaSubsampling::Cs420,
            |r, c| u8::try_from((r * 7 + c * 3) % 256).expect("u8"),
            |r, c| {
                (
                    u8::try_from((r * 13 + c * 5 + 64) % 256).expect("u8"),
                    u8::try_from((r * 11 + c * 9 + 96) % 256).expect("u8"),
                )
            },
        );
        let table_256: [u32; 256] = bt1886.table().try_into().expect("256 table");
        let sparse =
            SparseTable8::for_matrix_range(Matrix::Bt709, Range::Narrow).expect("BT.709 narrow");
        let safe_tbl = compute_safe_non_red_y_table(sparse, &table_256);
        let mut red_bits = vec![0_u64; (w as usize * h as usize).div_ceil(64)];
        for (i, slot) in red_bits.iter_mut().enumerate() {
            if i % 7 == 0 {
                *slot = 0x55AA_00FF_0F0F_1234;
            }
        }
        let mut packed = Vec::new();
        let bands = Bands::new(w as usize);
        assert!(pack_far_non_red_bits_ycbcr8(
            &frame,
            frame_size,
            &safe_tbl,
            Some(&red_bits),
            &mut packed,
            &bands,
        ));
        let Pixels::PlanarYCbCr8 { y, cb, cr, .. } = frame.pixels() else {
            unreachable!();
        };
        let cw = (w as usize) / 2;
        for row in 0..(h as usize) {
            for col in 0..(w as usize) {
                let idx = row * (w as usize) + col;
                let w_idx = idx >> 6;
                let bit = idx & 63;
                let is_red = ((red_bits[w_idx] >> bit) & 1) != 0;
                let ci = (row >> 1) * cw + (col >> 1);
                let thresh = safe_tbl.unsafe_y[(usize::from(cb[ci]) << 8) | usize::from(cr[ci])];
                let expected = !is_red && y[idx] >= thresh;
                let got = ((packed[w_idx] >> bit) & 1) != 0;
                assert_eq!(got, expected, "fnr mismatch at ({row}, {col})");
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "verifies split red/nonred 16x16 tile UV boxes against exhaustive per-pixel is_far_pair_8 across 8 regimes"
    )]
    fn wave211b_split_tile_uv_boxes_and_can_be_far_are_sound() {
        fn view_of<'a>(
            f: &'a Frame,
            w: usize,
            h: usize,
            sparse: &'static super::SparseTable8,
        ) -> super::YCbCr8View<'a> {
            match f.pixels() {
                Pixels::PlanarYCbCr8 {
                    subsampling,
                    y,
                    cb,
                    cr,
                } => super::YCbCr8View {
                    width: w,
                    chroma_width: subsampling.chroma_size(w, h).0,
                    h_shift: subsampling.horizontal_shift(),
                    v_shift: subsampling.vertical_shift(),
                    table: sparse,
                    y,
                    cb,
                    cr,
                },
                _ => unreachable!(),
            }
        }
        use super::{
            Bands, BeyondCache, FrameSize, SparseTable8, compute_min_red_cr,
            compute_safe_non_red_y_table, compute_single_tile_uv_half_ycbcr8, is_zero_light_rgb8,
            pack_far_non_red_bits_ycbcr8, pack_red_bits_from_sparse_ycbcr, uv_boxes_can_be_far,
        };
        use crate::flash::red;
        use crate::photometry::{Photometer, PhotometricModel};
        use crate::rule_set::{ChromaticityDistance, Comparison};

        let bt1886 = Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).expect("8-bit"),
            Range::Narrow,
            Primaries::Bt709,
        );
        let table_256: [u32; 256] = bt1886.table().try_into().expect("256 table");
        let dist = ChromaticityDistance {
            numerator: 1,
            denominator: 5,
            comparison: Comparison::OrMore,
        };
        let sparse =
            SparseTable8::for_matrix_range(Matrix::Bt709, Range::Narrow).expect("BT.709 narrow");
        let safe_tbl = compute_safe_non_red_y_table(sparse, &table_256);

        // 64x32 4:2:0 frame with 4x2 = 8 tiles mixing smooth low-contrast, high-contrast edge,
        // dark zero-light, warm near-red, saturated-red, and blue/green far colors.
        let (w, h) = (64_u32, 32_u32);
        let frame_size = FrameSize {
            width: w as usize,
            height: h as usize,
        };
        let frame_a = make_ycbcr8_frame(
            w,
            h,
            0,
            25,
            Matrix::Bt709,
            Range::Narrow,
            crate::frame::ChromaSubsampling::Cs420,
            |r, c| match (r / 16, c / 16) {
                (0, 0) => 63, // smooth saturated red
                (0, 1) => {
                    if (r + c) % 2 == 0 {
                        16
                    } else {
                        200
                    }
                } // high-contrast dark/bright
                (0, 2) => 120, // warm orange-red
                (0, 3) => 220, // bright white
                (1, 0) => u8::try_from(40 + (r % 16) * 8).expect("u8"), // gradient
                (1, 1) => 80, // saturated red
                (1, 2) => 16, // pure zero-light black
                _ => u8::try_from(50 + ((r + c) % 16) * 10).expect("u8"),
            },
            |cr_r, cr_c| match (cr_r / 8, cr_c / 8) {
                (0, 0) => (90, 240),           // saturated red
                (0, 1) => (100, 220),          // high-contrast red/orange
                (0, 2) => (105, 195),          // warm reddish
                (0, 3) | (1, 2) => (128, 128), // neutral white / black
                (1, 0) => (160, 90),           // cool cyan/blue
                (1, 1) => (92, 238),           // saturated red
                _ => (115, 165),               // warm skin
            },
        );
        let frame_b = make_ycbcr8_frame(
            w,
            h,
            1,
            25,
            Matrix::Bt709,
            Range::Narrow,
            crate::frame::ChromaSubsampling::Cs420,
            |r, c| u8::try_from(30 + ((r * 5 + c * 7) % 190)).expect("u8"),
            |cr_r, cr_c| match (cr_r / 8, cr_c / 8) {
                (0, 0) => (112, 162),                 // warm brown near red
                (0, 1) => (170, 80),                  // blue far from red
                (0, 2 | 3) | (1, 0 | 2) => (90, 240), // saturated red
                (1, 1) => (128, 128),                 // gray
                _ => (110, 175),                      // warm orange
            },
        );

        let bands = Bands::new(w as usize);
        let mut red_a = Vec::new();
        let mut red_b = Vec::new();
        let min_cr = compute_min_red_cr(sparse, &table_256);
        let _ = pack_red_bits_from_sparse_ycbcr(
            &frame_a, frame_size, &table_256, min_cr, &mut red_a, &bands,
        );
        let _ = pack_red_bits_from_sparse_ycbcr(
            &frame_b, frame_size, &table_256, min_cr, &mut red_b, &bands,
        );
        let mut fnr_a = Vec::new();
        let mut fnr_b = Vec::new();
        assert!(pack_far_non_red_bits_ycbcr8(
            &frame_a,
            frame_size,
            &safe_tbl,
            Some(&red_a),
            &mut fnr_a,
            &bands
        ));
        assert!(pack_far_non_red_bits_ycbcr8(
            &frame_b,
            frame_size,
            &safe_tbl,
            Some(&red_b),
            &mut fnr_b,
            &bands
        ));

        let va = view_of(&frame_a, w as usize, h as usize, sparse);
        let vb = view_of(&frame_b, w as usize, h as usize, sparse);
        let uvd_lut = super::Bt709UvdLut::from_table(&table_256);
        let mut cache = BeyondCache::new();
        for ty in 0..2_usize {
            for tx in 0..4_usize {
                let ra_box = compute_single_tile_uv_half_ycbcr8(
                    va,
                    frame_size,
                    tx,
                    ty,
                    true,
                    Some(&red_a),
                    Some(&fnr_a),
                    &table_256,
                    Some(&uvd_lut),
                );
                let na_box = compute_single_tile_uv_half_ycbcr8(
                    va,
                    frame_size,
                    tx,
                    ty,
                    false,
                    Some(&red_a),
                    Some(&fnr_a),
                    &table_256,
                    Some(&uvd_lut),
                );
                let rb_box = compute_single_tile_uv_half_ycbcr8(
                    vb,
                    frame_size,
                    tx,
                    ty,
                    true,
                    Some(&red_b),
                    Some(&fnr_b),
                    &table_256,
                    Some(&uvd_lut),
                );
                let nb_box = compute_single_tile_uv_half_ycbcr8(
                    vb,
                    frame_size,
                    tx,
                    ty,
                    false,
                    Some(&red_b),
                    Some(&fnr_b),
                    &table_256,
                    Some(&uvd_lut),
                );
                let can_r2n = uv_boxes_can_be_far(ra_box, nb_box);
                let can_n2r = uv_boxes_can_be_far(rb_box, na_box);
                for row in (ty * 16)..((ty + 1) * 16) {
                    for col in (tx * 16)..((tx + 1) * 16) {
                        let i = row * (w as usize) + col;
                        let is_ra = ((red_a[i >> 6] >> (i & 63)) & 1) != 0;
                        let is_fa = ((fnr_a[i >> 6] >> (i & 63)) & 1) != 0;
                        let is_rb = ((red_b[i >> 6] >> (i & 63)) & 1) != 0;
                        let is_fb = ((fnr_b[i >> 6] >> (i & 63)) & 1) != 0;
                        let rgb_a = va.rgb8_at(i, row, col);
                        let rgb_b = vb.rgb8_at(i, row, col);
                        if is_zero_light_rgb8(rgb_a, &table_256)
                            || is_zero_light_rgb8(rgb_b, &table_256)
                        {
                            continue;
                        }
                        if (is_ra && is_fb) || (is_fa && is_rb) {
                            let far = red::is_far_pair_8(
                                &bt1886, &table_256, dist, rgb_a, rgb_b, &mut cache,
                            );
                            if far {
                                if is_ra && is_fb {
                                    assert!(
                                        can_r2n,
                                        "false negative on r2n tile ({tx},{ty}) px ({row},{col}) ra={ra_box:?} nb={nb_box:?}"
                                    );
                                }
                                if is_fa && is_rb {
                                    assert!(
                                        can_n2r,
                                        "false negative on n2r tile ({tx},{ty}) px ({row},{col}) rb={rb_box:?} na={na_box:?}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn wave211b_candidate_tile_word_masks_localizes_hot_window() {
        use super::{COARSE_TILE, CertCohortSpec, FrameSize, Window, candidate_tile_word_masks};
        use crate::rule_set::{AreaLimit, Comparison, Region};

        let frame_size = FrameSize {
            width: 1024,
            height: 768,
        };
        let tw = frame_size.width / COARSE_TILE;
        let th = frame_size.height.div_ceil(COARSE_TILE);
        let spec = CertCohortSpec {
            limit: AreaLimit {
                region: Region::WholeFrame,
                numerator: 1,
                denominator: 4,
                comparison: Comparison::MoreThan,
            },
            window: Window::whole(341, 256),
            admission: super::red_cohorts::CohortAdmission::EveryPixel,
            is_windowed: true,
            max_ok: Some(21_824),
            pigeonhole_bound: 21_824 * 9,
        };

        // Scattered below-threshold counts -> returns None (whole frame certified!).
        let mut tc = vec![0_u32; tw * th];
        tc[0] = 5_000;
        tc[tw * (th - 1) + (tw - 1)] = 5_000;
        assert!(candidate_tile_word_masks(frame_size, &tc, &[spec]).is_none());

        // Localized hot 10x10 tile block (160x160 = 25,600 px > 21,824) in top-left -> masks ONLY
        // tiles overlapping candidate windows containing that block, leaving bottom-right 0.
        tc.fill(0);
        for ty in 0..10_usize {
            for tx in 0..10_usize {
                tc[ty * tw + tx] = 256;
            }
        }
        let masks = candidate_tile_word_masks(frame_size, &tc, &[spec]).expect("hot region");
        let words_per_row = frame_size.width / 64;
        assert_ne!(masks[0], 0, "top-left hot tile must stay unmasked");
        assert_eq!(
            masks[(th - 1) * words_per_row + (words_per_row - 1)],
            0,
            "far bottom-right cold tile must be masked out"
        );
    }

    #[test]
    fn wave211b_zero_light_bt1886_strobe_certifies_without_sl2_and_matches_direct() {
        // Models Dominion's opening (`black0` / `wred0`): pure zero-light black `(0, 0, 0)`
        // strobing with saturated red `(220, 0, 0)` at 12.5 Hz under BT.1886 (`table_256[0] == 0`).
        // In RedShare, zero-light pixels reset to `Phase::Dark` and emit 0 transitions; Level-1
        // MUST exclude zero-light pixels so `sl2_f == 0` and 0 external replay stretches!
        let (w, h) = (1024_u32, 768_u32);
        let mut frames = Vec::with_capacity(40);
        for pts in 0..40_i64 {
            let red_on = pts % 2 == 1;
            frames.push(make_ycbcr8_frame(
                w,
                h,
                pts,
                25,
                Matrix::Bt709,
                Range::Narrow,
                crate::frame::ChromaSubsampling::Cs420,
                |r, c| {
                    if red_on && (100..300).contains(&r) && (100..300).contains(&c) {
                        63
                    } else {
                        16
                    }
                },
                |cr_r, cr_c| {
                    if red_on && (50..150).contains(&cr_r) && (50..150).contains(&cr_c) {
                        (90, 240)
                    } else {
                        (128, 128)
                    }
                },
            ));
        }
        let expected = run_eager(&RULE_SETS, &frames);
        let (got_seq, _, retries_seq) = run_parallel_seq_retry(&RULE_SETS, &frames, 4);
        assert!(
            retries_seq.is_empty(),
            "zero-light BT.1886 black<->red strobe must certify cleanly in Level-1 with 0 Level-2 fallback stretches, got {retries_seq:?}"
        );
        assert_eq!(got_seq, expected);
    }

    #[test]
    fn wave211b_bounded_in_memory_l2_does_not_stream_past_uncertified_burst() {
        // Early uncertified WCAG-only RedShare burst (frames 1..=35) followed by 65 clean gray
        // frames (frames 36..=100): bounded `in_memory_l2` MUST resolve the burst in-memory with
        // 0 external replay stretches AND match direct evaluation bit-for-bit without requiring
        // streaming Level-2 across the quiet tail.
        let (w, h) = (1024_u32, 768_u32);
        let fast_ramp: &[u8] = &[200, 160, 120, 10, 120, 160];
        let mut frames = Vec::with_capacity(100);
        for pts in 0..100_i64 {
            let in_burst = (2..36).contains(&pts);
            let gb = if in_burst {
                fast_ramp[usize::try_from(pts - 2).expect("non-negative") % fast_ramp.len()]
            } else {
                100
            };
            frames.push(make_rgb_frame(w, h, pts, 50, |r, c| {
                if in_burst && (100..300).contains(&r) && (100..300).contains(&c) {
                    [220, gb, gb]
                } else {
                    [100, 100, 100]
                }
            }));
        }
        let expected = run_eager(&RULE_SETS, &frames);
        let mut par = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par.keep_recent(512 << 20);
        par.feed(|offer| {
            for (i, f) in frames.iter().enumerate() {
                let next = frames.get(i + 1).map(Frame::timestamp);
                assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
            }
        })
        .expect("feed");
        par.replay_recent(None, |_, _| {});
        assert_eq!(
            par.replay_stretches(None),
            [],
            "early uncertified burst must settle via bounded in_memory_l2 with 0 external replay stretches"
        );
        let got = par.finish(None).expect("finish").expect("resolved");
        assert_eq!(got, expected);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies TileRedSummary equivalence vs brute-force scan and soundness across red-on-black, red-to-orange, dull-red, and randomized pairs"
    )]
    fn wave214_tile_red_summary_matches_direct_scan_and_prunes_safely() {
        use super::{
            TILE_FLAG_ACTIVE, TILE_FLAG_FNR, TILE_FLAG_RED, TileRedSummary,
            bt709_within_fifth_of_saturated_red_from_lin, compute_tile_red_summary_strip,
            is_sat_red_rgb8, tile_pair_can_transition,
        };
        use crate::colour::{Primaries, Range};
        use crate::flash::red::{BeyondCache, is_far_pair_8};
        use crate::frame::BitDepth;
        use crate::photometry::{Photometer, PhotometricModel};
        use crate::rule_set::{ChromaticityDistance, Comparison};

        let photo = Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).expect("8-bit"),
            Range::Full,
            Primaries::Bt709,
        );
        let table_256: [u32; 256] = photo.table().try_into().expect("256 entries");
        let dist = ChromaticityDistance {
            numerator: 1,
            denominator: 5,
            comparison: Comparison::MoreThan,
        };

        let ref_tile_summary =
            |r: &[u8], g: &[u8], b: &[u8], width: usize, t_rows: usize| -> Vec<TileRedSummary> {
                let bcols = width.div_ceil(16);
                let mut out = vec![TileRedSummary::EMPTY; bcols];
                for row in 0..t_rows {
                    for col in 0..width {
                        let p = row * width + col;
                        let rgb = [r[p], g[p], b[p]];
                        let tx = col / 16;
                        let s = &mut out[tx];
                        if is_sat_red_rgb8(rgb, &table_256) {
                            s.flags |= TILE_FLAG_RED | TILE_FLAG_ACTIVE;
                            for (c, &ch) in rgb.iter().enumerate() {
                                s.active_min[c] = s.active_min[c].min(ch);
                                s.active_max[c] = s.active_max[c].max(ch);
                            }
                        } else if (table_256[usize::from(rgb[0])]
                            | table_256[usize::from(rgb[1])]
                            | table_256[usize::from(rgb[2])])
                            != 0
                        {
                            let safe = rgb[0] > rgb[1]
                                && rgb[0] > rgb[2]
                                && bt709_within_fifth_of_saturated_red_from_lin(
                                    table_256[usize::from(rgb[0])],
                                    table_256[usize::from(rgb[1])],
                                    table_256[usize::from(rgb[2])],
                                );
                            if !safe {
                                s.flags |= TILE_FLAG_FNR | TILE_FLAG_ACTIVE;
                                for (c, &ch) in rgb.iter().enumerate() {
                                    s.active_min[c] = s.active_min[c].min(ch);
                                    s.active_max[c] = s.active_max[c].max(ch);
                                }
                            }
                        }
                    }
                }
                out
            };

        let mut seed = 0xD1B5_4A32_D192_ED03_u64;
        let mut next_u8 = || -> u8 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed & 0xFF) as u8
        };

        // Test both 64-px-aligned (`128×2`) and unaligned (`100×2`) strips, with and without `prev_strip`.
        for width in [128_usize, 100_usize] {
            let t_rows = 2_usize;
            let len = width * t_rows;
            let words = len.div_ceil(64);
            let bcols = width.div_ceil(16);

            let mut r0 = vec![0_u8; len];
            let mut g0 = vec![0_u8; len];
            let mut b0 = vec![0_u8; len];
            let mut red0 = vec![0_u64; words];
            for i in 0..len {
                if i % 11 == 0 {
                    r0[i] = 0;
                    g0[i] = 0;
                    b0[i] = 0;
                } else if i % 7 == 0 {
                    r0[i] = 240;
                    g0[i] = 10;
                    b0[i] = 10;
                } else {
                    r0[i] = next_u8();
                    g0[i] = next_u8();
                    b0[i] = next_u8();
                }
                if is_sat_red_rgb8([r0[i], g0[i], b0[i]], &table_256) {
                    red0[i >> 6] |= 1_u64 << (i & 63);
                }
            }
            let all_chg = vec![u64::MAX; words];
            let mut got0 = vec![TileRedSummary::EMPTY; bcols];
            compute_tile_red_summary_strip(
                &r0,
                &g0,
                &b0,
                &red0,
                red0.iter().any(|&w| w != 0),
                &all_chg,
                None,
                &table_256,
                width,
                t_rows,
                &mut got0,
            );
            let exp0 = ref_tile_summary(&r0, &g0, &b0, width, t_rows);
            assert_eq!(got0, exp0, "width={width} initial strip mismatch");

            // Mutate only half the tiles and verify `prev_strip` copy fast path matches direct scan.
            let mut r1 = r0.clone();
            let mut g1 = g0.clone();
            let mut b1 = b0.clone();
            let mut red1 = vec![0_u64; words];
            let mut chg1 = vec![0_u64; words];
            for row in 0..t_rows {
                for col in 0..width {
                    let p = row * width + col;
                    if (col / 16) % 2 == 1 {
                        r1[p] = next_u8();
                        g1[p] = next_u8();
                        b1[p] = next_u8();
                        if r1[p] != r0[p] || g1[p] != g0[p] || b1[p] != b0[p] {
                            chg1[p >> 6] |= 1_u64 << (p & 63);
                        }
                    }
                    if is_sat_red_rgb8([r1[p], g1[p], b1[p]], &table_256) {
                        red1[p >> 6] |= 1_u64 << (p & 63);
                    }
                }
            }
            let mut got1 = vec![TileRedSummary::EMPTY; bcols];
            compute_tile_red_summary_strip(
                &r1,
                &g1,
                &b1,
                &red1,
                red1.iter().any(|&w| w != 0),
                &chg1,
                Some(&got0),
                &table_256,
                width,
                t_rows,
                &mut got1,
            );
            let exp1 = ref_tile_summary(&r1, &g1, &b1, width, t_rows);
            assert_eq!(
                got1, exp1,
                "width={width} partial-change prev_strip mismatch"
            );
        }

        // Targeted soundness & pruning checks on 4 regimes:
        let make_single = |rgb: [u8; 3]| -> TileRedSummary {
            ref_tile_summary(&[rgb[0]], &[rgb[1]], &[rgb[2]], 1, 1)[0]
        };
        let red_pure = make_single([255, 0, 0]);
        let black = make_single([0, 0, 0]);
        let orange_near_red = make_single([255, 140, 0]);
        let dull_red = make_single([180, 80, 70]);
        let dull_brown = make_single([210, 70, 60]);
        let cyan_far = make_single([0, 200, 200]);

        assert!(
            !tile_pair_can_transition(red_pure, black, &table_256),
            "red-on-black must be pruned"
        );
        assert!(
            !tile_pair_can_transition(red_pure, orange_near_red, &table_256),
            "red-to-orange (within 1/5) must be pruned"
        );
        assert!(
            !tile_pair_can_transition(dull_red, dull_brown, &table_256),
            "dull-red/brown non-red pair must be pruned"
        );
        assert!(
            tile_pair_can_transition(red_pure, cyan_far, &table_256),
            "true far-red flash must NEVER be pruned"
        );

        // Randomized 2,000-pair soundness fuzz: every true far RedShare pair MUST pass `tile_pair_can_transition`.
        let mut cache = BeyondCache::new();
        for _ in 0..2000 {
            let a = [next_u8(), next_u8(), next_u8()];
            let b = [next_u8(), next_u8(), next_u8()];
            let la = table_256[usize::from(a[0])]
                | table_256[usize::from(a[1])]
                | table_256[usize::from(a[2])];
            let lb = table_256[usize::from(b[0])]
                | table_256[usize::from(b[1])]
                | table_256[usize::from(b[2])];
            if la == 0 || lb == 0 {
                continue;
            }
            let ra = is_sat_red_rgb8(a, &table_256);
            let rb = is_sat_red_rgb8(b, &table_256);
            if ra != rb && is_far_pair_8(&photo, &table_256, dist, a, b, &mut cache) {
                let sa = make_single(a);
                let sb = make_single(b);
                assert!(
                    tile_pair_can_transition(sa, sb, &table_256),
                    "UNSOUND prune on true far pair a={a:?} b={b:?} sa={sa:?} sb={sb:?}"
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "randomized differential proof of Level-1.5 Theorem 1 monotone stack and Theorem 2 zero-light/coupling reset against exact ShareExtrema"
    )]
    fn wave214_level15_theorem1_monotone_stack_and_theorem2_coupling_randomized_soundness() {
        use super::{
            bt709_within_fifth_of_saturated_red_from_lin, compare_rgb8_shares, is_sat_red_rgb8,
            is_zero_light_rgb8,
        };
        use crate::colour::{Primaries, Range};
        use crate::flash::detection::Direction;
        use crate::flash::red::{BeyondCache, Excursion, ShareExtrema, is_far_pair_8};
        use crate::frame::BitDepth;
        use crate::photometry::{Photometer, PhotometricModel};
        use crate::rule_set::{ChromaticityDistance, Comparison};

        let photo = Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).expect("8-bit"),
            Range::Full,
            Primaries::Bt709,
        );
        let table_256: [u32; 256] = photo.table().try_into().expect("256 entries");
        let dist = ChromaticityDistance {
            numerator: 1,
            denominator: 5,
            comparison: Comparison::MoreThan,
        };

        let palette: &[[u8; 3]] = &[
            [0, 0, 0],       // dark reset
            [255, 0, 0],     // pure red (s == 1)
            [0, 220, 0],     // pure green (s == 0)
            [0, 0, 240],     // pure blue (s == 0)
            [240, 20, 20],   // saturated red (s < 1)
            [220, 40, 10],   // saturated red
            [250, 120, 10],  // near-red orange
            [245, 130, 130], // pink
            [40, 100, 200],  // blue-grey
            [180, 180, 180], // grey
            [255, 255, 255], // white
            [150, 60, 40],   // dull brown
        ];

        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next_usize = |bound: usize| -> usize {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % (bound as u64)).expect("fits")
        };

        let mut cache = BeyondCache::new();
        let mut checked_t2_dark = 0_usize;
        let mut checked_t2_coupled = 0_usize;
        let mut checked_t1_unknown = 0_usize;

        for trial in 0..600_usize {
            let allow_reset = trial % 3 != 0;
            let force_coupling = trial % 3 == 1;
            let total_len = 40_usize;
            let oldest_num = 10_u32;
            let w_from = 20_u32;

            let mut seq = Vec::with_capacity(total_len);
            for t in 0..total_len {
                let mut rgb = if t > 0 && next_usize(4) == 0 {
                    seq[t - 1]
                } else {
                    let lo = if !allow_reset && (9..=22).contains(&t) {
                        4 // avoid dark & pure s==1/s==0 in [oldest..w_from] to stress Theorem 1
                    } else {
                        0
                    };
                    palette[lo + next_usize(palette.len() - lo)]
                };
                if force_coupling && t == 14 {
                    rgb = if trial % 2 == 0 {
                        [255, 0, 0]
                    } else {
                        [0, 220, 0]
                    };
                } else if force_coupling && t == 15 {
                    rgb = if trial % 2 == 0 {
                        [0, 0, 240]
                    } else {
                        [255, 0, 0]
                    };
                }
                seq.push(rgb);
            }

            // Ground truth: exact `ShareExtrema` from frame 1..=total_len.
            let mut truth_st = ShareExtrema::default();
            let mut truth_events: Vec<(u32, Direction, u32)> = Vec::new();
            let mut truth_all_in_win: Vec<(u32, Direction, u32, u32)> = Vec::new();
            for t in 1..total_len {
                let num = u32::try_from(t + 1).expect("fits");
                if seq[t] != seq[t - 1] {
                    let now_red = is_sat_red_rgb8(seq[t], &table_256);
                    if let Some(dir) =
                        truth_st.advance_own8(seq[t - 1], seq[t], now_red, num, &photo, dist)
                        && num > w_from
                    {
                        let orig = truth_st.origin_frame();
                        truth_all_in_win.push((
                            num,
                            dir,
                            orig,
                            truth_st.continuous_from().max(w_from),
                        ));
                        if orig >= w_from {
                            truth_events.push((num, dir, orig));
                        }
                    }
                }
            }

            // Theorem 2 backward scan on `[oldest_num..=w_from]` (0-based indices `9..=19`).
            let mut exact_start: Option<(usize, ShareExtrema, bool)> = None;
            for idx in ((oldest_num - 1) as usize..=(w_from - 1) as usize).rev() {
                let c = seq[idx];
                let rl = table_256[usize::from(c[0])];
                let gl = table_256[usize::from(c[1])];
                let bl = table_256[usize::from(c[2])];
                if (rl | gl | bl) == 0 {
                    exact_start = Some((
                        idx,
                        ShareExtrema::with_continuous_from(
                            u32::try_from(idx + 1).expect("frame fits u32"),
                        ),
                        false,
                    ));
                    break;
                }
                if idx > (oldest_num - 1) as usize {
                    let is_s1 = rl > 0 && gl == 0 && bl == 0;
                    let is_s0 = rl == 0 && (gl | bl) > 0;
                    if is_s1 || is_s0 {
                        let cp = seq[idx - 1];
                        if cp != c {
                            let prl = table_256[usize::from(cp[0])];
                            let pgl = table_256[usize::from(cp[1])];
                            let pbl = table_256[usize::from(cp[2])];
                            if is_s0
                                && prl > 0
                                && pgl == 0
                                && pbl == 0
                                && is_far_pair_8(&photo, &table_256, dist, cp, c, &mut cache)
                            {
                                let r_num = u32::try_from(idx + 1).expect("frame fits u32");
                                exact_start = Some((
                                    idx,
                                    ShareExtrema::after_coupled(
                                        Direction::Falling,
                                        cp.map(u16::from),
                                        r_num - 1,
                                        c.map(u16::from),
                                        r_num,
                                        r_num,
                                    ),
                                    true,
                                ));
                                break;
                            }
                            if is_s1
                                && prl == 0
                                && (pgl | pbl) > 0
                                && is_far_pair_8(&photo, &table_256, dist, cp, c, &mut cache)
                            {
                                let r_num = u32::try_from(idx + 1).expect("frame fits u32");
                                exact_start = Some((
                                    idx,
                                    ShareExtrema::after_coupled(
                                        Direction::Rising,
                                        cp.map(u16::from),
                                        r_num - 1,
                                        c.map(u16::from),
                                        r_num,
                                        r_num,
                                    ),
                                    true,
                                ));
                                break;
                            }
                        }
                    }
                }
            }

            if let Some((start_idx, mut st, is_coupled)) = exact_start {
                if is_coupled {
                    checked_t2_coupled += 1;
                } else {
                    checked_t2_dark += 1;
                }
                let mut got_all = Vec::new();
                for t in (start_idx + 1)..total_len {
                    if seq[t] != seq[t - 1] {
                        let num = u32::try_from(t + 1).expect("fits");
                        let now_red = is_sat_red_rgb8(seq[t], &table_256);
                        if let Some(dir) =
                            st.advance_own8(seq[t - 1], seq[t], now_red, num, &photo, dist)
                            && num > w_from
                        {
                            got_all.push((
                                num,
                                dir,
                                st.origin_frame(),
                                st.continuous_from().max(w_from),
                            ));
                        }
                    }
                }
                assert_eq!(
                    got_all, truth_all_in_win,
                    "Theorem 2 exact replay diverged on trial={trial} is_coupled={is_coupled}"
                );
            } else {
                checked_t1_unknown += 1;
                let mut peak_stack: Vec<(u32, [u8; 3])> = Vec::new();
                let mut valley_stack: Vec<(u32, [u8; 3])> = Vec::new();
                let mut exact_mid: Option<ShareExtrema> = None;
                let mut superset: Vec<(u32, Direction, u32)> = Vec::new();
                let w_idx = (w_from - 1) as usize;
                let mut prev_rgb = seq[w_idx];
                for t in w_idx..total_len {
                    let cur_num = u32::try_from(t + 1).expect("fits");
                    let cur_rgb = seq[t];
                    if let Some(st) = exact_mid.as_mut() {
                        if cur_rgb != prev_rgb {
                            let now_red = is_sat_red_rgb8(cur_rgb, &table_256);
                            if let Some(dir) =
                                st.advance_own8(prev_rgb, cur_rgb, now_red, cur_num, &photo, dist)
                                && cur_num > w_from
                                && st.origin_frame() >= w_from
                            {
                                superset.push((cur_num, dir, st.origin_frame()));
                            }
                        }
                        prev_rgb = cur_rgb;
                        continue;
                    }
                    if is_zero_light_rgb8(cur_rgb, &table_256) {
                        exact_mid = Some(ShareExtrema::with_continuous_from(cur_num));
                        peak_stack.clear();
                        valley_stack.clear();
                        prev_rgb = cur_rgb;
                        continue;
                    }
                    let within_fifth = |rgb: [u8; 3]| -> bool {
                        rgb[0] > rgb[1]
                            && rgb[0] > rgb[2]
                            && bt709_within_fifth_of_saturated_red_from_lin(
                                table_256[usize::from(rgb[0])],
                                table_256[usize::from(rgb[1])],
                                table_256[usize::from(rgb[2])],
                            )
                    };
                    if t > w_idx && cur_rgb != prev_rgb {
                        while let Some(&(_, top)) = peak_stack.last() {
                            if compare_rgb8_shares(top, cur_rgb, &table_256)
                                == core::cmp::Ordering::Greater
                            {
                                break;
                            }
                            peak_stack.pop();
                        }
                        while let Some(&(_, top)) = valley_stack.last() {
                            if compare_rgb8_shares(top, cur_rgb, &table_256)
                                == core::cmp::Ordering::Less
                            {
                                break;
                            }
                            valley_stack.pop();
                        }
                        if is_sat_red_rgb8(cur_rgb, &table_256) {
                            valley_stack.retain(|&(o_num, o_rgb)| {
                                if is_far_pair_8(
                                    &photo, &table_256, dist, o_rgb, cur_rgb, &mut cache,
                                ) {
                                    superset.push((cur_num, Direction::Rising, o_num));
                                    false
                                } else {
                                    true
                                }
                            });
                        } else if !within_fifth(cur_rgb) {
                            peak_stack.retain(|&(o_num, o_rgb)| {
                                if is_far_pair_8(
                                    &photo, &table_256, dist, o_rgb, cur_rgb, &mut cache,
                                ) {
                                    superset.push((cur_num, Direction::Falling, o_num));
                                    false
                                } else {
                                    true
                                }
                            });
                        }
                    }
                    if t + 1 < total_len && seq[t + 1] != cur_rgb {
                        if is_sat_red_rgb8(cur_rgb, &table_256) {
                            while let Some(&(_, top)) = peak_stack.last() {
                                if compare_rgb8_shares(top, cur_rgb, &table_256)
                                    == core::cmp::Ordering::Greater
                                {
                                    break;
                                }
                                peak_stack.pop();
                            }
                            peak_stack.push((cur_num, cur_rgb));
                        } else if !within_fifth(cur_rgb) {
                            while let Some(&(_, top)) = valley_stack.last() {
                                if compare_rgb8_shares(top, cur_rgb, &table_256)
                                    == core::cmp::Ordering::Less
                                {
                                    break;
                                }
                                valley_stack.pop();
                            }
                            valley_stack.push((cur_num, cur_rgb));
                        }
                    }
                    prev_rgb = cur_rgb;
                }
                for ev in &truth_events {
                    assert!(
                        superset.contains(ev),
                        "Theorem 1 monotone stack MISSED true event {ev:?} on trial={trial}; superset={superset:?}"
                    );
                }
            }
        }
        assert!(checked_t2_dark > 50, "must exercise dark reset");
        assert!(checked_t2_coupled > 50, "must exercise non-black coupling");
        assert!(
            checked_t1_unknown > 100,
            "must exercise unknown pre-history"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end test covering Stage 1.5A CoarseBlocks(4) certification, Stage 1.5B exact local WCAG settlement, and P1 buffer release before Level-2 fallback"
    )]
    fn wave214_level15_stage15a_stage15b_and_p1_buffer_release_match_eager() {
        let (w, h) = (1024_u32, 768_u32);
        // Budget keeping ~60 frames in `ReplayWindow` (`1024*768*6 + 128` bytes/frame for
        // PackedRgb), so frame 1 evicts well before `pts = 72` (`oldest_num > 1`) while frame 66
        // stays resident through `pts = 114`.
        let frame_bytes = usize::try_from(w * h).expect("fits") * 6 + 1024;
        let window_budget = frame_bytes * 60;

        // Subcase A (Stage 1.5B Exact Local Settlement after zero-light reset & frame-1 eviction):
        // Frames 0..=64 are grey; frame 65 hits pure black `[0,0,0]` (`r = 66` inside `[oldest..w_from]`);
        // frames 72..=105 run a true WCAG-only gradual `RedShare` flash on a 200×200 patch
        // (`40,000 px > 21,824` WCAG 10-deg limit, `<< 196,608` whole-frame limit).
        let seq_flash: &[[u8; 3]] = &[
            [10, 10, 240],   // blue
            [245, 130, 130], // pink
            [245, 5, 5],     // saturated red
            [245, 130, 130], // pink
            [245, 130, 130], // hold pink
            [10, 10, 240],   // blue
        ];
        let frames_local: Vec<Frame> = (0..115_i64)
            .map(|pts| {
                if pts == 65 {
                    make_rgb_frame(w, h, pts, 25, |_, _| [0, 0, 0])
                } else {
                    let color = if (72..106).contains(&pts) {
                        seq_flash[usize::try_from(pts - 72).expect("non-neg") % seq_flash.len()]
                    } else {
                        [10, 10, 240]
                    };
                    make_rgb_frame(w, h, pts, 25, |r, c| {
                        if (100..300).contains(&r) && (100..300).contains(&c) {
                            color
                        } else {
                            [90, 90, 90]
                        }
                    })
                }
            })
            .collect();
        let exp_local = run_eager(&RULE_SETS, &frames_local);
        let wcag_exp_fails = exp_local
            .results
            .iter()
            .find(|r| r.rule_set.id == WCAG_2_3_1.id)
            .expect("wcag")
            .failures
            .iter()
            .filter(|f| f.kind == crate::rule_set::FlashKind::Red)
            .count();
        assert!(
            wcag_exp_fails > 0,
            "Subcase A must produce a real WCAG RedShare failure"
        );
        let mut par_local = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames_local[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_local.keep_recent(window_budget);
        par_local
            .feed(|offer| {
                for (i, f) in frames_local.iter().enumerate() {
                    let next = frames_local.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        par_local.replay_recent(None, |_, _| {});
        assert_eq!(
            par_local.replay_stretches(None),
            [],
            "Stage 1.5B must settle local WCAG RedShare flash after black reset with 0 external stretches"
        );
        assert!(
            par_local.primary_mut().lazy_red_share_extra.is_none(),
            "BT.1886 must run eager in Pass 1"
        );
        let got_local = par_local.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_local, exp_local);

        // Subcase B (OfcomTable Level-2 Fallback + P1 Early Pass-1 Buffer Release):
        // Whole-frame >25% (`520×400 = 208,000 px > 196,608`) gradual non-single-channel
        // OfcomTable RedShare flash at 50fps after frame-1 eviction -> falls back cleanly to
        // Level 2 on OfcomTable, AND `release_pass1_buffers_if_ready()` MUST return `true` before
        // `replay_parallel`!
        let fast_ramp: &[u8] = &[200, 160, 120, 10, 120, 160];
        let frames_fb: Vec<Frame> = (0..130_i64)
            .map(|pts| {
                let gb = if (72..120).contains(&pts) {
                    fast_ramp[usize::try_from(pts - 72).expect("non-neg") % fast_ramp.len()]
                } else {
                    200
                };
                make_rgb_frame(w, h, pts, 50, |r, c| {
                    if r < 400 && c < 520 {
                        [220, gb, gb]
                    } else {
                        [90, 90, 90]
                    }
                })
            })
            .collect();
        let exp_fb = run_eager(&RULE_SETS, &frames_fb);
        let mut par_fb = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames_fb[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        par_fb.keep_recent(window_budget);
        par_fb
            .feed(|offer| {
                for (i, f) in frames_fb.iter().enumerate() {
                    let next = frames_fb.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
        par_fb.replay_recent(None, |_, _| {});
        assert!(
            par_fb.release_pass1_buffers_if_ready(),
            "P1: release_pass1_buffers_if_ready must release Pass-1 buffers even when lazy_pending > 0"
        );
        let handled = par_fb.replay_parallel(
            None,
            2,
            || (),
            |(), first, last, _, _, emit| {
                for pos in first..=last {
                    let f = frames_fb[usize::try_from(pos).expect("pos")].clone();
                    if !emit(pos, Some(f)) {
                        break;
                    }
                }
            },
        );
        assert!(
            handled,
            "replay_parallel must resolve Level-2 fallback cleanly"
        );
        let got_fb = par_fb.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_fb, exp_fb);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies AsyncLazyRedWorker vs single-thread sync & eager parity across >256 frames, can_continue, Level-1.5 certification, and Stage-1.5B local exact settlement"
    )]
    fn wave215_async_lazy_red_worker_matches_single_thread_and_eager_across_l1_can_continue_l15_and_local_exact()
     {
        // Case A: >300 frames (so `oldest_num > 1` even with a full 256-frame window) combining:
        // - continuous multi-batch red/pink alternation (`can_continue` ring reuse in AsyncLazyRedWorker),
        // - a quiet gap >64 frames (exercising idle cert release hint),
        // - a second burst after black reset with a localized WCAG 200x200 gradual red flash
        //   (exercising Level-1.5 certification AND Stage-1.5B local exact settlement in the worker).
        let (w, h) = (512_u32, 384_u32);
        let seq_flash: &[[u8; 3]] = &[
            [10, 10, 240],   // blue
            [245, 130, 130], // pink
            [245, 5, 5],     // saturated red
            [245, 130, 130], // pink
            [245, 130, 130], // hold pink
            [10, 10, 240],   // blue
        ];
        let frames: Vec<Frame> = (0..340_i64)
            .map(|pts| {
                if (60..170).contains(&pts) {
                    // Multi-batch continuous alternating pink/red on top 40% (>25% whole-frame).
                    let color = if (pts / 2) % 2 == 0 {
                        [245, 5, 5]
                    } else {
                        [245, 130, 130]
                    };
                    make_rgb_frame(
                        w,
                        h,
                        pts,
                        25,
                        |r, _| {
                            if r < 160 { color } else { [60, 80, 100] }
                        },
                    )
                } else if (260..268).contains(&pts) {
                    // Black reset inside the replay window before the localized gradual flash.
                    make_rgb_frame(w, h, pts, 25, |_, _| [0, 0, 0])
                } else if (278..314).contains(&pts) {
                    // Real gradual red flash in a 200x200 patch (40,000 px > WCAG 10-deg window limit).
                    let color =
                        seq_flash[usize::try_from(pts - 278).expect("non-neg") % seq_flash.len()];
                    make_rgb_frame(w, h, pts, 25, |r, c| {
                        if (80..280).contains(&r) && (120..320).contains(&c) {
                            color
                        } else {
                            [90, 90, 90]
                        }
                    })
                } else {
                    make_rgb_frame(w, h, pts, 25, |_, _| [60, 80, 100])
                }
            })
            .collect();

        let expected = run_eager(&RULE_SETS, &frames);

        // 1-thread `ParallelAnalyzer` (`--jobs 1`) end-to-end equivalence baseline.
        let frame_bytes = (w as usize) * (h as usize) * 6;
        let window_budget = frame_bytes * 90;
        let mut par_sync = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(1).expect("1 thread"),
            true,
            1 << 20,
        )
        .expect("parallel sync");
        par_sync.keep_recent(window_budget);
        par_sync
            .feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed sync");
        par_sync.replay_recent(None, |_, _| {});
        assert_eq!(par_sync.replay_stretches(None), []);
        let got_jobs1 = par_sync.finish(None).expect("finish").expect("resolved");
        assert_eq!(got_jobs1, expected);

        // Direct 1-thread `Analyzer` with `LazyRedShare` enabled (`bands.thread_count() == 1 < 4`
        // MUST stay strictly synchronous with zero worker thread spawned).
        let mut a_sync = Analyzer::with_options(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames[0].format(),
            crate::analysis::AnalyzerOptions {
                threads: NonZeroUsize::new(1).expect("1 thread"),
                ..Default::default()
            },
        )
        .expect("threads");
        a_sync.measure_part(crate::analysis::MeasurementPass::FlashAndBounds);
        a_sync.enable_async_pattern_bounds(1);
        a_sync.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        let mut sync_win: std::collections::VecDeque<std::sync::Arc<Frame>> =
            std::collections::VecDeque::new();
        for (i, f) in frames.iter().enumerate() {
            let next = frames.get(i + 1).map(Frame::timestamp);
            let _ = a_sync.offer(f, next).expect("offer");
            sync_win.push_back(std::sync::Arc::new(f.clone()));
            if sync_win.len() >= 88 {
                a_sync.certify_lazy_red_from_window(&sync_win);
            }
            if sync_win.len() > 90 {
                sync_win.pop_front();
            }
        }
        a_sync.certify_lazy_red_from_window(&sync_win);
        a_sync.use_window(
            &sync_win,
            crate::analysis::replay::WindowEnd::Finished(None),
            &mut |_, _| {},
        );
        let sync_ofcom_push = {
            let ofcom = a_sync.lazy_red_share.as_deref().expect("ofcom lazy");
            assert!(
                a_sync.lazy_red_share_extra.is_none(),
                "BT.1886 must run eager in Pass 1"
            );
            assert_eq!(
                ofcom.stats.bg_stretches, 0,
                "bands.thread_count() < 4 MUST NOT spawn AsyncLazyRedWorker"
            );
            assert!(ofcom.bg_worker.is_none());
            assert!(ofcom.is_settled());
            ofcom.stats.l1_push_f
        };
        let got_sync = a_sync.finish().expect("finish sync");
        assert_eq!(got_sync, expected);

        // Multi-threaded async background worker (`bands.thread_count() >= 4`, `oldest_num > 1`).
        let mut par_bg = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 20,
        )
        .expect("parallel bg");
        par_bg.keep_recent(window_budget);
        par_bg
            .feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed bg");
        par_bg.replay_recent(None, |_, _| {});
        assert_eq!(
            par_bg.replay_stretches(None),
            [],
            "async worker must settle both pink/red stretches and Stage 1.5B WCAG flash with 0 external stretches"
        );
        {
            let a = par_bg.primary_mut();
            let ofcom = a.lazy_red_share.as_deref().expect("ofcom lazy");
            assert!(
                a.lazy_red_share_extra.is_none(),
                "BT.1886 must run eager in Pass 1"
            );
            assert!(
                ofcom.stats.bg_stretches >= 2,
                "OfcomTable must execute multi-batch stretches on AsyncLazyRedWorker, got {}",
                ofcom.stats.bg_stretches
            );
            assert_eq!(
                ofcom.stats.l1_push_f, sync_ofcom_push,
                "AsyncLazyRedWorker can_continue ring reuse must match synchronous l1_push_f"
            );
            assert_eq!(ofcom.online_max_uncertified, 0);
            assert!(
                ofcom.bg_worker.is_none(),
                "join_bg_worker must drop worker threads before Replay/Finalize"
            );
        }
        let got_bg = par_bg.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            got_bg, got_jobs1,
            "AsyncLazyRedWorker output MUST be bit-exact identical to --jobs 1"
        );
        assert_eq!(got_bg, got_sync);
        assert_eq!(got_bg, expected);
    }

    /// More memory keeps more frames. The red check must not read more because of that.
    #[test]
    fn more_kept_frames_do_not_make_the_red_check_read_more() {
        // With 256 kept frames the first clip needed 510 reads of each pixel before the check had a
        // limit, and the last one 266. Now no clip needs more than 3.
        const MOST_READS: u64 = 20;
        // A name, a number of frames, and the colour of each frame.
        type Clip<'a> = (&'a str, i64, &'a dyn Fn(i64) -> [u8; 3]);
        let (w, h) = (128_u32, 64_u32);
        let rules = [OFCOM_ANNEX_1, ISO_9241_391];
        // A change between blue and red takes six frames, so two frames alone don't settle it.
        let flash = |t: i64| {
            let at = t.rem_euclid(16);
            let sixths = if at < 8 {
                (at + 1).min(6)
            } else {
                6 - (at - 7).min(6)
            };
            [(60, 215), (70, 25), (150, 30)].map(|(blue, red): (i64, i64)| {
                u8::try_from(blue + (red - blue) * sixths / 6).expect("a colour value")
            })
        };
        // Slow changes of colour. Level 1.5 settles many of these frames, each time by walking far
        // back.
        let slow = |t: i64| match t.rem_euclid(36) / 2 {
            0..2 => [249, 38, 27],
            2..8 => [245, 5, 5],
            8..12 | 13..15 => [245, 130, 130],
            12 => [255, 33, 7],
            15..17 => [10, 10, 240],
            _ => [47, 43, 240],
        };
        let clips: [Clip<'_>; 4] = [
            ("flashing from the start", 300, &flash),
            ("flashing after a still picture", 300, &|t| {
                flash((t - 150).max(-1))
            }),
            // Every pixel is certain from a black frame on.
            ("flashing after a black frame", 420, &|t| match t {
                250 => [0; 3],
                _ => flash((t - 251).max(-1)),
            }),
            ("slow changes", 300, &|t| slow((t - 24).max(0))),
        ];
        for (name, count, colour) in clips {
            let frames: Vec<Frame> = (0..count)
                .map(|t| {
                    let [red, green, blue] = colour(t);
                    // A little movement, so that no pixel is the same in two frames.
                    let shift = usize::try_from(t * 3).expect("positive");
                    make_rgb_frame(w, h, t, 24, |_, column| {
                        let moved = u8::try_from((shift + column) % 5).expect("below 5");
                        let blue = if red == 0 { 0 } else { blue + moved };
                        [red, green, blue]
                    })
                })
                .collect();
            let expected = run_eager(&rules, &frames);
            let every_pixel = u64::from(w * h) * u64::try_from(count).expect("positive");
            for keep in [60, 120, 256] {
                let mut par = ParallelAnalyzer::new(
                    &rules,
                    ViewingCondition::Default,
                    *frames[0].format(),
                    NonZeroUsize::new(4).expect("4 threads"),
                    true,
                    1 << 20,
                )
                .expect("parallel");
                par.keep_recent((w * h) as usize * 6 * keep);
                par.feed(|offer| {
                    for (i, f) in frames.iter().enumerate() {
                        let next = frames.get(i + 1).map(Frame::timestamp);
                        assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                    }
                })
                .expect("feed");
                par.replay_recent(None, |_, _| {});
                let reads = {
                    let lazy = par.primary_mut().lazy_red_share.as_deref();
                    let lazy = lazy.expect("the red check is deferred");
                    lazy.stats.l15_bg_reads + lazy.walk.reads
                };
                for (first, last) in par.replay_stretches(None) {
                    for pos in first..=last {
                        par.replay(pos, &frames[usize::try_from(pos).expect("position")]);
                    }
                }
                let got = par.finish(None).expect("finish").expect("resolved");
                assert_eq!(got, expected, "{name}, {keep} frames kept");
                assert!(
                    reads <= MOST_READS * every_pixel,
                    "{name}, {keep} frames kept: {reads} reads of {every_pixel} pixels"
                );
            }
        }
    }

    #[test]
    fn wave215_async_lazy_red_worker_clean_drop_mid_stream_and_single_thread_stays_sync() {
        let (w, h) = (128_u32, 64_u32);
        let frames: Vec<Frame> = (0..220_i64)
            .map(|pts| {
                let color = if pts >= 55 && (pts / 2) % 2 == 0 {
                    [245, 5, 5]
                } else if pts >= 55 {
                    [245, 130, 130]
                } else {
                    [40, 60, 180]
                };
                make_rgb_frame(
                    w,
                    h,
                    pts,
                    25,
                    |r, _| {
                        if r < 32 { color } else { [60, 80, 100] }
                    },
                )
            })
            .collect();

        // Feed frames with 4 threads so `AsyncLazyRedWorker` is actively processing stretches,
        // then drop `ParallelAnalyzer` directly WITHOUT calling `replay_recent`/`finish` —
        // `Drop for LazyRedShare` must close the channel and join cleanly without hanging.
        {
            let mut par = ParallelAnalyzer::new(
                &[OFCOM_ANNEX_1, ISO_9241_391],
                ViewingCondition::Default,
                *frames[0].format(),
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                1 << 20,
            )
            .expect("parallel");
            par.keep_recent((w as usize) * (h as usize) * 6 * 40);
            par.feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).unwrap(), Offered::Analysed);
                }
            })
            .expect("feed");
            assert!(
                par.primary_mut()
                    .lazy_red_share
                    .as_deref()
                    .is_some_and(|l| l.bg_worker.is_some()),
                "expected AsyncLazyRedWorker to be live before early drop"
            );
            // Drop `par` right here while worker is live.
        }

        // Verify 3 threads (`< 4`) with `LazyRedShare` enabled stays strictly synchronous
        // with zero background worker spawned.
        let mut a3 = Analyzer::with_options(
            &[OFCOM_ANNEX_1, ISO_9241_391],
            ViewingCondition::Default,
            *frames[0].format(),
            crate::analysis::AnalyzerOptions {
                threads: NonZeroUsize::new(3).expect("3 threads"),
                ..Default::default()
            },
        )
        .expect("threads 3");
        a3.measure_part(crate::analysis::MeasurementPass::FlashAndBounds);
        a3.enable_async_pattern_bounds(1);
        a3.enable_pattern_replay(&[OFCOM_ANNEX_1, ISO_9241_391], ViewingCondition::Default);
        let mut win3: std::collections::VecDeque<std::sync::Arc<Frame>> =
            std::collections::VecDeque::new();
        for (i, f) in frames.iter().enumerate() {
            let next = frames.get(i + 1).map(Frame::timestamp);
            let _ = a3.offer(f, next).expect("offer 3");
            win3.push_back(std::sync::Arc::new(f.clone()));
            if win3.len() >= 38 {
                a3.certify_lazy_red_from_window(&win3);
            }
            if win3.len() > 40 {
                win3.pop_front();
            }
        }
        a3.certify_lazy_red_from_window(&win3);
        a3.use_window(
            &win3,
            crate::analysis::replay::WindowEnd::Finished(None),
            &mut |_, _| {},
        );
        {
            let lazy = a3.lazy_red_share.as_deref().expect("lazy active");
            assert!(
                lazy.stats.l1_stretches >= 1,
                "expected synchronous Level 1 stretches on 3 threads"
            );
            assert_eq!(lazy.stats.bg_stretches, 0);
            assert!(lazy.bg_worker.is_none());
            assert!(lazy.is_settled());
        }
        let expected = run_eager(&[OFCOM_ANNEX_1, ISO_9241_391], &frames);
        let got3 = a3.finish().expect("finish 3");
        assert_eq!(got3, expected);
    }

    /// Analyses `frames` on several threads, with the frames the deferred check asks for.
    fn run_deferred(rule: &RuleSet, frames: &[Frame], threads: usize) -> Analysis {
        let mut parallel = ParallelAnalyzer::new(
            std::slice::from_ref(rule),
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(threads).expect("threads"),
            true,
            1 << 20,
        )
        .expect("parallel");
        parallel.keep_recent(1 << 24);
        parallel
            .feed(|offer| {
                for (i, f) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    assert_eq!(offer(f.clone(), next).expect("offer"), Offered::Analysed);
                }
            })
            .expect("feed");
        parallel.replay_recent(None, |_, _| {});
        for (first, last) in parallel.replay_stretches(None) {
            for pos in first..=last {
                parallel.replay(pos, &frames[usize::try_from(pos).expect("a position")]);
            }
        }
        parallel
            .finish(None)
            .expect("finish")
            .expect("every frame replayed")
    }

    /// Two areas of 20% of the frame, each under the area limit alone, repeat
    /// their colours in step from frame 100 to frame 200. Before and after
    /// they show the first colour.
    fn two_areas(fps: u32, a: &[[u8; 3]], b: &[[u8; 3]]) -> Vec<Frame> {
        assert_eq!(a.len(), b.len());
        (0..300_usize)
            .map(|n| {
                let step = if (100..200).contains(&n) {
                    (n - 100) % a.len()
                } else {
                    0
                };
                let pts = i64::try_from(n).expect("a tick");
                make_rgb_frame(20, 20, pts, fps, |row, _| match row {
                    0..4 => a[step],
                    4..8 => b[step],
                    _ => [90, 90, 90],
                })
            })
            .collect()
    }

    /// The colours of [`two_areas`] in the tests below. `M` is farther from
    /// `R2` than `Y` is. The colours on the way up and down are near both ends.
    const R1: [u8; 3] = [255, 0, 90];
    const R2: [u8; 3] = [255, 93, 0];
    const Y: [u8; 3] = [143, 143, 0];
    const M: [u8; 3] = [238, 0, 250];
    const RISING: [u8; 3] = [255, 60, 200];
    const FALLING: [u8; 3] = [200, 125, 70];

    #[test]
    fn areas_that_reach_their_extreme_on_different_frames_match_frame_by_frame() {
        // Both areas turn on the same frames, but the second one reaches each
        // extreme two frames after the first.
        let a = [&[Y; 4][..], &[RISING; 3], &[R1; 4], &[FALLING; 3]].concat();
        let b = [
            &[Y; 2][..],
            &[M; 2],
            &[RISING; 3],
            &[R2; 2],
            &[R1; 2],
            &[FALLING; 3],
        ]
        .concat();
        let frames = two_areas(50, &a, &b);
        for rule in [OFCOM_ANNEX_1, ISO_9241_391] {
            let expected = run_eager(std::slice::from_ref(&rule), &frames);
            assert_eq!(expected.results[0].verdict, Verdict::Fail);
            for threads in [1, 4, 8] {
                let got = run_deferred(&rule, &frames, threads);
                assert_eq!(got, expected, "{} on {threads} threads", rule.standard);
            }
        }
    }

    #[test]
    fn a_video_that_ends_in_the_flashing_fails_on_any_number_of_threads() {
        // The falls are abrupt and the rises take 80 ms, so the sampled count
        // sees falls alone and only the synchronized one fails. The video
        // ends before the second under test starts inside a hold, where both
        // areas would get the same date after all.
        let a = [&[Y; 4][..], &[RISING; 8], &[R1; 4]].concat();
        let b = [&[Y; 2][..], &[M; 2], &[RISING; 8], &[R2; 2], &[R1; 2]].concat();
        let frames = two_areas(100, &a, &b);
        for rule in [OFCOM_ANNEX_1, ISO_9241_391] {
            let expected = run_eager(std::slice::from_ref(&rule), &frames[..200]);
            assert_eq!(expected.results[0].verdict, Verdict::Fail);
            for threads in [1, 4, 8] {
                let got = run_deferred(&rule, &frames[..200], threads);
                assert_eq!(
                    got.results[0].verdict,
                    Verdict::Fail,
                    "{} on {threads} threads",
                    rule.standard
                );
                assert_eq!(got, expected, "{} on {threads} threads", rule.standard);
            }
        }
    }

    #[test]
    fn areas_that_turn_together_after_different_holds_match_frame_by_frame() {
        const LOW: [[u8; 3]; 5] = [Y, M, [0, 220, 0], [180, 180, 180], [40, 100, 200]];
        const BETWEEN: [[u8; 3]; 4] = [RISING, FALLING, [245, 130, 130], [250, 120, 10]];
        const RED: [[u8; 3]; 4] = [R1, R2, [255, 0, 0], [240, 20, 20]];
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut below = |bound: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % (bound as u64)).expect("fits")
        };
        let mut different = Vec::new();
        let mut failing = 0;
        for case in 0..200 {
            let fps = [50, 60, 100, 120][below(4)];
            let (low, rise, red, fall) = (1 + below(6), below(11), 1 + below(6), below(4));
            let (up, down) = (BETWEEN[below(4)], BETWEEN[below(4)]);
            let mut area = || {
                let (low_from, red_from) = (below(low), below(red));
                [
                    vec![LOW[below(5)]; low_from],
                    vec![LOW[below(5)]; low - low_from],
                    vec![up; rise],
                    vec![RED[below(4)]; red_from],
                    vec![RED[below(4)]; red - red_from],
                    vec![down; fall],
                ]
                .concat()
            };
            let (a, b) = (area(), area());
            // Every other video ends during the flashing.
            let frames = &two_areas(fps, &a, &b)[..[200, 300][case % 2]];
            for rule in [OFCOM_ANNEX_1, ISO_9241_391] {
                let expected = run_eager(std::slice::from_ref(&rule), frames);
                failing += usize::from(expected.results[0].verdict == Verdict::Fail);
                let got = run_deferred(&rule, frames, 4);
                if got != expected {
                    let verdicts = (expected.results[0].verdict, got.results[0].verdict);
                    different.push((case, rule.standard, verdicts));
                }
            }
        }
        assert!(failing > 100, "{failing} failing analyses");
        assert!(different.is_empty(), "{different:?}");
    }

    /// A picture of 256 by `rows` pixels in 8-bit YCbCr at 100 frames a second.
    /// It holds the first colours for 10 frames and then flashes: each cycle
    /// shows the four colours of `left` and `right` in turn, each for the
    /// number of frames that `cycles` gives. Columns of 8 pixels show `left`
    /// and `right` alternately in every cycle. The rows up to `tops[0]` flash
    /// with `right` in the even cycles alone, and the rows from there to
    /// `tops[1]` in the odd ones.
    fn woven_areas(
        rows: u32,
        cycles: &[[usize; 4]],
        tops: [usize; 2],
        left: [[u8; 3]; 4],
        right: [[u8; 3]; 4],
    ) -> Vec<Frame> {
        let ycbcr = |rgb: [u8; 3]| {
            let [r, g, b] = rgb.map(i64::from);
            // The luma times 10,000 on the scale of the RGB values.
            let luma = 2_126 * r + 7_152 * g + 722 * b;
            let byte = |zero: i64, part: i64, whole: i64| {
                u8::try_from(zero + (2 * part + whole).div_euclid(2 * whole)).expect("8 bits")
            };
            (
                byte(16, 219 * luma, 2_550_000),
                byte(128, 224 * (10_000 * b - luma), 4_731_780),
                byte(128, 224 * (10_000 * r - luma), 4_015_740),
            )
        };
        let flashing = cycles.iter().enumerate().flat_map(|(cycle, holds)| {
            let steps = holds.iter().enumerate();
            steps.flat_map(move |(step, &frames)| std::iter::repeat_n((cycle, step), frames))
        });
        std::iter::repeat_n((0, 0), 10)
            .chain(flashing)
            .zip(0_i64..)
            .map(|((cycle, step), pts)| {
                let (left, right, still) = (ycbcr(left[step]), ycbcr(right[step]), ycbcr(right[0]));
                let colour = |row: usize, col: usize| match row {
                    _ if row < tops[0] => [right, still][cycle % 2],
                    _ if row < tops[1] => [still, right][cycle % 2],
                    _ => [left, right][(col / 8) % 2],
                };
                make_ycbcr8_frame(
                    256,
                    rows,
                    pts,
                    100,
                    Matrix::Bt709,
                    Range::Narrow,
                    crate::frame::ChromaSubsampling::Cs420,
                    |row, col| colour(row, col).0,
                    |row, col| {
                        let (_, cb, cr) = colour(row * 2, col * 2);
                        (cb, cr)
                    },
                )
            })
            .collect()
    }

    #[test]
    fn woven_areas_that_end_in_the_flashing_fail_on_any_number_of_threads() {
        // The colour between low and red is a saturated red in the columns of
        // `right` alone, and near their low colour. In the columns of `left` it
        // is no saturated red, but near their red. A later low frame is
        // therefore compared with it to the end for `right`, and a later red
        // frame for `left`. The other columns change against the frames that are
        // done after the first rows, so the low frames lost `left` and the red
        // ones `right`. The top rows flash in turn, so that the rows compared
        // first don't reach the area limit with seven changes on their own.
        // The first rise takes 100 ms, so the sampled count misses it, and the
        // video ends on the frame of the seventh change.
        let left = [[44, 111, 223], [145, 110, 4], [202, 73, 0], [204, 48, 160]];
        let right = [[119, 119, 0], [180, 91, 8], [233, 1, 4], [180, 91, 8]];
        let cycles = [[5, 10, 5, 0], [5, 0, 5, 0], [5, 0, 5, 0], [5, 0, 1, 0]];
        let frames = woven_areas(32, &cycles, [5, 10], left, right);
        for rule in [OFCOM_ANNEX_1, ISO_9241_391] {
            let expected = run_eager(std::slice::from_ref(&rule), &frames);
            assert_eq!(expected.results[0].verdict, Verdict::Fail);
            for threads in [1, 4, 8] {
                let got = run_deferred(&rule, &frames, threads);
                assert_eq!(
                    got.results[0].verdict,
                    Verdict::Fail,
                    "{} on {threads} threads",
                    rule.standard
                );
                assert_eq!(got, expected, "{} on {threads} threads", rule.standard);
            }
        }
    }

    #[test]
    fn woven_areas_match_frame_by_frame() {
        // Colours of about the same luminance.
        const LOW: [[u8; 3]; 5] = [
            [98, 124, 6],
            [119, 119, 0],
            [0, 134, 0],
            [115, 115, 115],
            [44, 111, 223],
        ];
        const BETWEEN: [[u8; 3]; 4] = [[145, 110, 4], [180, 91, 8], [204, 48, 160], [173, 92, 92]];
        const RED: [[u8; 3]; 4] = [[233, 1, 4], [202, 73, 0], [229, 0, 81], [231, 19, 19]];
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut below = |bound: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % (bound as u64)).expect("fits")
        };
        let mut different = Vec::new();
        let mut failing = 0;
        for case in 0..60 {
            let cycles: Vec<[usize; 4]> = (0..6)
                .map(|_| {
                    let rise = [below(2), 8 + below(5)][below(2)];
                    let fall = [below(3), 8 + below(5)][usize::from(below(4) == 0)];
                    [2 + below(6), rise, 2 + below(6), fall]
                })
                .collect();
            // Several threads share the scan of the larger pictures.
            let (rows, scale) = [(96, 3), (32, 1), (32, 1)][case % 3];
            let top = scale * (4 + below(4));
            let mut left = [[44, 111, 223], [145, 110, 4], [202, 73, 0], [204, 48, 160]];
            let mut right = [[44, 111, 223], [180, 91, 8], [233, 1, 4], [180, 91, 8]];
            for column in [&mut left, &mut right] {
                match below(5) {
                    0 => column[0] = LOW[below(5)],
                    1 => column[1] = BETWEEN[below(4)],
                    2 => column[2] = RED[below(4)],
                    3 => column[3] = BETWEEN[below(4)],
                    _ => {}
                }
            }
            let rule = [OFCOM_ANNEX_1, ISO_9241_391][case % 2];
            let frames = woven_areas(rows, &cycles, [top, 2 * top], left, right);
            let whole = run_eager(std::slice::from_ref(&rule), &frames);
            // Half of the videos that fail end on the first frame that fails.
            let (end, expected) = match whole.results[0].failures.first() {
                Some(first) if case % 4 < 2 => {
                    let end = usize::try_from(first.start.frame).expect("a position") + 1;
                    (end, run_eager(std::slice::from_ref(&rule), &frames[..end]))
                }
                _ => (frames.len(), whole),
            };
            failing += usize::from(expected.results[0].verdict == Verdict::Fail);
            let got = run_deferred(&rule, &frames[..end], 4);
            if got != expected {
                let verdicts = (expected.results[0].verdict, got.results[0].verdict);
                different.push((case, rule.standard, verdicts));
            }
        }
        assert!(failing > 30, "{failing} failing analyses");
        assert!(different.is_empty(), "{different:?}");
    }
}
