//! Bit-sliced 64-pixel-parallel (`u64`) run counter for packed `direct == 1` mode.
//!
//! Stores 64 pixels per block in transposed 6-bit bit-planes (`cnt: [u64; 6]`,
//! `last_tr_off: [u64; 6]`, `has_dir: u64`, `last_dir: u64`) paired with a
//! tile-major 64-slot `start_ring` (`[num_tiles][64][tile_blocks]`) and per-(tile, slot)
//! non-zero block bitmap `tile_has_start`. All operations are pure safe Rust
//! (`#![forbid(unsafe_code)]`), integer-only (`#![deny(clippy::float_arithmetic)]`),
//! and baseline `x86-64` SSE2 compatible.

use super::balance::Boxes;
use super::clock::FrameNumber;
use super::counting::{
    BatchOverSnap, BatchTierSnap, Bounds, FlashArea, HeadSlot, RING_BLOCK, Run, Since,
    SnapBlockCache,
};
use super::detection::Direction;
use super::tier::{Flashing, TierStrongRef};
use super::window::COARSE_TILE;

/// Power-of-two frame ring width (`slot = (frame as usize) & 63`).
/// Supports counting windows + batch lookbacks up to 64 frames (covers 24/25/30/50/60 fps
/// and large batches up to `k <= 38` at 25 fps).
pub(crate) const BS_RING_W: usize = 64;
pub(crate) const BS_RING_MASK: usize = BS_RING_W - 1;

/// Exact 32-bit Barrett reciprocal bounds for [`BitSlicedBand::div_tile_blocks`]:
/// for all `blk <= 65_535` and `1 <= tb <= 65_536`, `((blk as u64 * tb_recip) >> 32) == blk / tb`
/// where `tb_recip = (1_u64 << 32).div_ceil(tb as u64)`.
const BARRETT_MAX_BLK: usize = 65_535;
const BARRETT_MAX_TB: usize = 65_536;

/// Cold out-of-line integer division fallback for extreme dimensions exceeding the 32-bit
/// Barrett fast-path bounds (`blk > 65_535` or `tile_blocks > 65_536`).
#[cold]
#[inline(never)]
fn tile_div_slow(blk: usize, tb: usize) -> usize {
    blk / tb
}

/// 128 bytes = 2 cache lines per 64-pixel block (2.0 B/pixel).
/// Cache line 0 is query- & expiry-hot; cache line 1 is touched only on blocks with transitions.
#[repr(C, align(64))]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BitSlicedCore {
    // --- Cache Line 0 (64 bytes): READ BY QUERIES & EXPIRY ---
    /// 6-bit unsigned active run count per pixel in `[band.cur_wf, band.last_now]` (`0..=63`).
    pub(crate) cnt: [u64; 6],
    /// Bit `p` is 1 iff pixel `p` has a non-zero entry in `pause_blocks[blk]`.
    pub(crate) pause_any: u64,
    /// Newest frame with `paused_new != 0` in this block (`0` = none).
    pub(crate) blk_newest_pause: u32,
    /// Alignment padding (epoch is band-uniform on `BitSlicedBand::band_epoch`).
    pub(crate) _pad: u32,

    // --- Cache Line 1 (64 bytes): RECORD-ONLY ---
    /// 6-bit `(last_trans_frame - band_epoch + 1)` per pixel (`0` = expired / `< band_epoch`).
    pub(crate) last_tr_off: [u64; 6],
    /// Bit `p` is 1 iff pixel `p` has ever had a transition (never expires).
    pub(crate) has_dir: u64,
    /// Bit `p` is 1 iff pixel `p`'s most recent transition was [`Direction::Falling`].
    pub(crate) last_dir: u64,
}

/// Rare historical pause-overwrite log entry (needed only if a pixel receives a second
/// paused run while its first paused run is still inside the current batch's historical window).
#[derive(Clone, Copy, Debug)]
pub(crate) struct PauseOverwrite {
    pub(crate) blk: u16,
    pub(crate) write_frame: FrameNumber,
    pub(crate) old_epoch: FrameNumber,
    pub(crate) old: [u64; 6],
}

/// Per-band bit-sliced run counter storage.
#[derive(Clone, Debug)]
pub(crate) struct BitSlicedBand {
    pub(crate) num_blocks: usize,
    pub(crate) bmp_words: usize,
    pub(crate) pixels: usize,
    /// Number of 64-pixel blocks per tile in tile-major `start_ring` (`>= 1`).
    /// Matches `batch_all6`'s 2-row tile granularity (`60` blocks at 1080p) so all 64 slots
    /// of one tile occupy `30 KiB` contiguous (~8 4K pages, active window ~4-5 pages).
    pub(crate) tile_blocks: usize,
    /// Precomputed exact 32-bit Barrett reciprocal `(1_u64 << 32).div_ceil(tile_blocks as u64)`
    /// when `tile_blocks <= BARRETT_MAX_TB`, or `0` to fall back to [`tile_div_slow`].
    pub(crate) tb_recip: u64,
    /// Number of tiles covering `0..num_blocks` (`num_blocks.div_ceil(tile_blocks)`).
    pub(crate) num_tiles: usize,
    /// Number of `u64` bitmap words per `(tile, slot)` (`tile_blocks.div_ceil(64)`; `1` at <= 2048px wide).
    pub(crate) tile_bmp_words: usize,
    /// Window start reflected by `core[*].cnt` (all blocks outside an active tile loop).
    pub(crate) cur_wf: FrameNumber,
    /// Latest frame recorded into this band.
    pub(crate) last_now: FrameNumber,
    /// `[num_blocks]` 128-byte aligned bit-sliced block state.
    pub(crate) core: Vec<BitSlicedCore>,
    /// Tile-major run-start ring:
    /// `start_ring[(tile * BS_RING_W + slot) * tile_blocks + t_blk]`
    /// where `tile = blk / tile_blocks`, `t_blk = blk - tile * tile_blocks`, `slot = frame & 63`.
    /// Valid for frame `t` iff `slot_frame[t & 63] == t` and `tile_has_start` bit `t_blk` is 1.
    pub(crate) start_ring: Vec<u64>,
    /// Exact frame stored in each of the 64 ring slots (`0` = empty / cleared).
    pub(crate) slot_frame: [FrameNumber; BS_RING_W],
    /// Tile-major per-(tile, slot) non-zero local block bitmap:
    /// `tile_has_start[(tile * BS_RING_W + slot) * tile_bmp_words + (t_blk >> 6)]`.
    /// When `tile_bmp_words == 1` (`tile_blocks <= 64`, e.g. 1080p), all 64 slots of one tile
    /// occupy `512 B` contiguous.
    pub(crate) tile_has_start: Vec<u64>,
    /// Lazily allocated on first pause in this band (`[]` while no pauses).
    /// Shares `self.band_epoch` (rebased once per batch in `begin_batch_frames`).
    pub(crate) pause_blocks: Vec<[u64; 6]>,
    /// Rare historical pause overwrites since the previous batch start.
    pub(crate) pause_undo: Vec<PauseOverwrite>,
    /// Maximum `write_frame` currently stored in `pause_undo` (`0` when empty).
    /// Allows live queries (`target_frame >= pause_undo_max_frame`) to skip scanning `pause_undo`.
    pub(crate) pause_undo_max_frame: FrameNumber,
    /// Band-uniform epoch for `core[*].last_tr_off` (`0` = uninitialized). Rebased once per
    /// batch in `begin_batch_frames` so `record_block_with_exp` uses hoisted branchless masks.
    pub(crate) band_epoch: FrameNumber,
    /// Earliest window start of the active batch (`0` if `begin_batch_frames` was not called).
    /// Overwritten pauses strictly older than `batch_first_wf` never need `pause_undo` entries.
    pub(crate) batch_first_wf: FrameNumber,
    /// Newest frame with `paused_new != 0` anywhere in this band (`0` = none).
    pub(crate) band_newest_pause: FrameNumber,
    /// Per-block presence bitmap for `pause_undo` (covers blocks `0..512`; O(1) skip for
    /// blocks without any overwrite in `pause_undo`).
    pub(crate) pause_undo_blk_bmp: [u64; 8],
    /// Set if any `pause_undo` entry has `blk >= 512`.
    pub(crate) pause_undo_blk_overflow: bool,
    /// True when intermediate frames in the active batch can query historical pauses and therefore
    /// need `pause_undo` entries on overwrites.
    pub(crate) record_pause_undo: bool,
    /// Number of 64-pixel blocks per row when forward `16×16` tile-histogram tracking is enabled
    /// (`0` = disabled; non-WCAG bands allocate 0 bytes and execute 0 instructions).
    pub(crate) tile_hist_bpr: usize,
    /// Level-major packed `16×16` tile histogram (`len = 7 * tile_hist_bpr` when enabled, empty
    /// otherwise). Each `u64` at `tile_hist[lvl * tile_hist_bpr + bx]` packs four 16-bit counts
    /// (`0..=256`) for tiles `bx * 4 .. bx * 4 + 4` of pixels with `cnt >= lvl + 1` (`lvl in 0..7`).
    pub(crate) tile_hist: Vec<u64>,
    /// Precomputed `bx = blk % tile_hist_bpr` per block (`len = num_blocks` when enabled, empty
    /// otherwise), avoiding integer division in hot block updates.
    pub(crate) tile_hist_bx: Vec<u16>,
    /// Bitmask of levels `0..7` whose `tile_hist` entries were mutated since the last
    /// [`Self::clear_tile_hist_dirty`] call.
    pub(crate) tile_hist_dirty: u8,
}

/// Frame-invariant bit-sliced masks derived once per tile from `BitSlicedBand::band_epoch`,
/// eliminating per-block `blk_epoch` branches, `cmov`s, and `store_starts` multiplies inside
/// `record_block_with_exp_em`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EpochMasks {
    pub(crate) now_cm: [u64; 6],
    pub(crate) wf_ncm: [u64; 6],
    /// Encoded `new_wf - band_epoch + 1` threshold (`0` = `> 63` always-zero, `1` = `<= band_epoch`, `2..=63` = general).
    pub(crate) wf_thresh: u8,
    pub(crate) now_slot: usize,
    pub(crate) now_ring_base: usize,
    pub(crate) now_bmp_base: usize,
}

impl EpochMasks {
    #[cfg(test)]
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "12-op frame-invariant mask precomputation"
    )]
    pub(crate) fn new(
        band_epoch: FrameNumber,
        now: FrameNumber,
        new_wf: FrameNumber,
        tile_blocks: usize,
        tile_bmp_words: usize,
    ) -> Self {
        Self::new_for_tile(band_epoch, now, new_wf, 0, tile_blocks, tile_bmp_words)
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "12-op tile-major frame-invariant mask precomputation"
    )]
    pub(crate) fn new_for_tile(
        band_epoch: FrameNumber,
        now: FrameNumber,
        new_wf: FrameNumber,
        tile: usize,
        tile_blocks: usize,
        tile_bmp_words: usize,
    ) -> Self {
        let now_off = now - band_epoch + 1;
        debug_assert!((1..=63).contains(&now_off));
        let now_slot = (now as usize) & BS_RING_MASK;
        let ts = tile * BS_RING_W + now_slot;
        let now_ring_base = ts * tile_blocks;
        let now_bmp_base = ts * tile_bmp_words;
        let now_cm = [
            if (now_off & 1) != 0 { !0_u64 } else { 0 },
            if (now_off & 2) != 0 { !0_u64 } else { 0 },
            if (now_off & 4) != 0 { !0_u64 } else { 0 },
            if (now_off & 8) != 0 { !0_u64 } else { 0 },
            if (now_off & 16) != 0 { !0_u64 } else { 0 },
            if (now_off & 32) != 0 { !0_u64 } else { 0 },
        ];
        if new_wf <= band_epoch {
            // thresh == 1: bit 0 is 1 (ncm=0), bits 1..5 are 0 (ncm=!0).
            Self {
                now_cm,
                wf_ncm: [0, !0_u64, !0_u64, !0_u64, !0_u64, !0_u64],
                wf_thresh: 1,
                now_slot,
                now_ring_base,
                now_bmp_base,
            }
        } else {
            let thresh = new_wf - band_epoch + 1;
            if thresh <= 63 {
                let wf_ncm = [
                    if (thresh & 1) != 0 { 0 } else { !0_u64 },
                    if (thresh & 2) != 0 { 0 } else { !0_u64 },
                    if (thresh & 4) != 0 { 0 } else { !0_u64 },
                    if (thresh & 8) != 0 { 0 } else { !0_u64 },
                    if (thresh & 16) != 0 { 0 } else { !0_u64 },
                    if (thresh & 32) != 0 { 0 } else { !0_u64 },
                ];
                Self {
                    now_cm,
                    wf_ncm,
                    wf_thresh: u8::try_from(thresh).expect("thresh <= 63"),
                    now_slot,
                    now_ring_base,
                    now_bmp_base,
                }
            } else {
                Self {
                    now_cm,
                    wf_ncm: [0; 6],
                    wf_thresh: 0,
                    now_slot,
                    now_ring_base,
                    now_bmp_base,
                }
            }
        }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "retargets hoisted EpochMasks to another tile in 2 multiplies"
    )]
    pub(crate) fn with_tile(
        mut self,
        tile: usize,
        tile_blocks: usize,
        tile_bmp_words: usize,
    ) -> Self {
        let ts = tile * BS_RING_W + self.now_slot;
        self.now_ring_base = ts * tile_blocks;
        self.now_bmp_base = ts * tile_bmp_words;
        self
    }
}

/// Branchless 6-bit comparison `v >= thresh` using precomputed negated threshold masks `ncm`
/// (`ncm[i] = 0` when bit `i` of `thresh` is 1, `!0` when bit `i` of `thresh` is 0).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "branchless 6-step bit-sliced comparison"
)]
pub(crate) fn ge_u6_masks(v: &[u64; 6], ncm: &[u64; 6]) -> u64 {
    // Plane 0: `(v[0] & !0) | (ncm[0] & (v[0] | !0)) == v[0] | ncm[0]`.
    let mut ge = v[0] | ncm[0];
    ge = (v[1] & ge) | (ncm[1] & (v[1] | ge));
    ge = (v[2] & ge) | (ncm[2] & (v[2] | ge));
    ge = (v[3] & ge) | (ncm[3] & (v[3] | ge));
    ge = (v[4] & ge) | (ncm[4] & (v[4] | ge));
    (v[5] & ge) | (ncm[5] & (v[5] | ge))
}

/// Branchless masked 6-bit store using precomputed value bit-masks `cm`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "branchless 6-step masked constant store"
)]
pub(crate) fn set_masks_u6(v: &mut [u64; 6], mask: u64, cm: &[u64; 6]) {
    let keep = !mask;
    v[0] = (v[0] & keep) | (cm[0] & mask);
    v[1] = (v[1] & keep) | (cm[1] & mask);
    v[2] = (v[2] & keep) | (cm[2] & mask);
    v[3] = (v[3] & keep) | (cm[3] & mask);
    v[4] = (v[4] & keep) | (cm[4] & mask);
    v[5] = (v[5] & keep) | (cm[5] & mask);
}

/// Returns bitmask of pixels `p` where 6-bit value `v(p) >= c` (`1 <= c <= 63`).
#[inline(always)]
#[expect(clippy::inline_always, reason = "6-op bit-sliced scalar comparison")]
pub(crate) fn ge_u6(v: &[u64; 6], c: u32) -> u64 {
    debug_assert!((1..=63).contains(&c));
    let mut ge = !0_u64;
    ge = if (c & 1) != 0 { v[0] & ge } else { v[0] | ge };
    ge = if (c & 2) != 0 { v[1] & ge } else { v[1] | ge };
    ge = if (c & 4) != 0 { v[2] & ge } else { v[2] | ge };
    ge = if (c & 8) != 0 { v[3] & ge } else { v[3] | ge };
    ge = if (c & 16) != 0 { v[4] & ge } else { v[4] | ge };
    if (c & 32) != 0 { v[5] & ge } else { v[5] | ge }
}

/// Bit-sliced 6-bit increment `cnt += mask` (caller ensures `cnt < 63` on `mask`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "11-op bit-sliced 6-bit ripple increment"
)]
pub(crate) fn inc_u6(cnt: &mut [u64; 6], mask: u64) {
    let k1 = cnt[0] & mask;
    cnt[0] ^= mask;
    let k2 = cnt[1] & k1;
    cnt[1] ^= k1;
    let k3 = cnt[2] & k2;
    cnt[2] ^= k2;
    let k4 = cnt[3] & k3;
    cnt[3] ^= k3;
    if k4 != 0 {
        let k5 = cnt[4] & k4;
        cnt[4] ^= k4;
        cnt[5] ^= k5;
    }
}

/// Bit-sliced 6-bit decrement `cnt -= mask` (caller ensures `cnt >= 1` on `mask`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "11-op bit-sliced 6-bit ripple decrement"
)]
pub(crate) fn dec_u6(cnt: &mut [u64; 6], mask: u64) {
    let b1 = !cnt[0] & mask;
    cnt[0] ^= mask;
    let b2 = !cnt[1] & b1;
    cnt[1] ^= b1;
    let b3 = !cnt[2] & b2;
    cnt[2] ^= b2;
    let b4 = !cnt[3] & b3;
    cnt[3] ^= b3;
    if b4 != 0 {
        let b5 = !cnt[4] & b4;
        cnt[4] ^= b4;
        cnt[5] ^= b5;
    }
}

/// Writes 6-bit constant `val` (`0..=63`) into bit-planes `v` on lanes where `mask == 1`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "6-op bit-sliced masked constant store"
)]
pub(crate) fn set_const_u6(v: &mut [u64; 6], mask: u64, val: u32) {
    let keep = !mask;
    v[0] = if (val & 1) != 0 {
        v[0] | mask
    } else {
        v[0] & keep
    };
    v[1] = if (val & 2) != 0 {
        v[1] | mask
    } else {
        v[1] & keep
    };
    v[2] = if (val & 4) != 0 {
        v[2] | mask
    } else {
        v[2] & keep
    };
    v[3] = if (val & 8) != 0 {
        v[3] | mask
    } else {
        v[3] & keep
    };
    v[4] = if (val & 16) != 0 {
        v[4] | mask
    } else {
        v[4] & keep
    };
    v[5] = if (val & 32) != 0 {
        v[5] | mask
    } else {
        v[5] & keep
    };
}

/// Saturating bit-sliced 6-bit subtraction `v = v.saturating_sub(shift)`.
#[inline]
pub(crate) fn saturating_sub_const_u6(v: &mut [u64; 6], shift: u32) {
    if shift == 0 {
        return;
    }
    if shift >= 64 {
        *v = [0; 6];
        return;
    }
    let mut borrow = 0_u64;
    let mut res = [0_u64; 6];
    for i in 0..6 {
        let a = v[i];
        let b = if ((shift >> i) & 1) != 0 {
            !0_u64
        } else {
            0_u64
        };
        res[i] = a ^ b ^ borrow;
        borrow = (!a & (b | borrow)) | (b & borrow);
    }
    let keep = !borrow;
    for i in 0..6 {
        v[i] = res[i] & keep;
    }
}

/// Extracts exact 6-bit integer at lane `bit` (`0..64`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "6-bit lane extract produces a value in 0..=63"
)]
pub(crate) fn extract_u6(v: &[u64; 6], bit: usize) -> u32 {
    (((v[0] >> bit) & 1)
        | (((v[1] >> bit) & 1) << 1)
        | (((v[2] >> bit) & 1) << 2)
        | (((v[3] >> bit) & 1) << 3)
        | (((v[4] >> bit) & 1) << 4)
        | (((v[5] >> bit) & 1) << 5)) as u32
}

/// Returns bitmask of pixels with `cnt >= thresh` (`1 <= thresh <= 63`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "fast specialized threshold mask for cnt >= thresh (thresh <= 63 fits in u32)"
)]
pub(crate) fn cnt_ge_mask(cnt: &[u64; 6], thresh: usize) -> u64 {
    match thresh {
        0 => !0_u64,
        1 => cnt[0] | cnt[1] | cnt[2] | cnt[3] | cnt[4] | cnt[5],
        6 => (cnt[2] & cnt[1]) | cnt[3] | cnt[4] | cnt[5],
        7 => (cnt[2] & cnt[1] & cnt[0]) | cnt[3] | cnt[4] | cnt[5],
        8 => cnt[3] | cnt[4] | cnt[5],
        9 => (cnt[3] & (cnt[0] | cnt[1] | cnt[2])) | cnt[4] | cnt[5],
        11 => cnt[4] | cnt[5] | (cnt[3] & (cnt[2] | (cnt[1] & cnt[0]))),
        12 => cnt[4] | cnt[5] | (cnt[3] & cnt[2]),
        t if t <= 63 => ge_u6(cnt, t as u32),
        _ => 0,
    }
}

/// Returns bitmask of pixels `p` where 6-bit value `v(p) == c` (`0 <= c <= 63`).
#[inline(always)]
#[expect(clippy::inline_always, reason = "6-op bit-sliced scalar equality")]
pub(crate) fn eq_u6(v: &[u64; 6], c: u32) -> u64 {
    debug_assert!(c <= 63);
    let m0 = if (c & 1) != 0 { v[0] } else { !v[0] };
    let m1 = if (c & 2) != 0 { v[1] } else { !v[1] };
    let m2 = if (c & 4) != 0 { v[2] } else { !v[2] };
    let m3 = if (c & 8) != 0 { v[3] } else { !v[3] };
    let m4 = if (c & 16) != 0 { v[4] } else { !v[4] };
    let m5 = if (c & 32) != 0 { v[5] } else { !v[5] };
    m0 & m1 & m2 & m3 & m4 & m5
}

/// Returns bitmask of pixels with `cnt == exact` (`1 <= exact <= 63`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "fast exact equality mask for without-pause check"
)]
pub(crate) fn cnt_eq_mask(cnt: &[u64; 6], exact: usize) -> u64 {
    match exact {
        7 => !(cnt[3] | cnt[4] | cnt[5]) & cnt[2] & cnt[1] & cnt[0],
        11 => !(cnt[4] | cnt[5]) & cnt[3] & !cnt[2] & cnt[1] & cnt[0],
        v if v <= 63 => {
            let mut m = !0_u64;
            for (i, &plane) in cnt.iter().enumerate() {
                m &= if ((v >> i) & 1) != 0 { plane } else { !plane };
            }
            m
        }
        _ => 0,
    }
}

/// Cold out-of-line popcount so baseline x86-64 SWAR popcount (`imul` + magic constants)
/// is kept out of hot per-block carry-save loops.
#[cold]
#[inline(never)]
fn count_ones_cold(x: u64) -> u32 {
    x.count_ones()
}

/// 3-level Harley-Seal carry-save adder (`s1`, `s2`, `s4`) deferring SWAR popcounts
/// across a tile of 64-pixel bitmasks (`100%` bit-exact sum of `x.count_ones()`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CsaU64 {
    s1: u64,
    s2: u64,
    s4: u64,
    hi: u64,
}

impl CsaU64 {
    const ZERO: Self = Self {
        s1: 0,
        s2: 0,
        s4: 0,
        hi: 0,
    };

    #[cfg(test)]
    #[inline(always)]
    #[expect(clippy::inline_always, reason = "branchless 3-level carry-save adder")]
    pub(crate) fn push(&mut self, x: u64) {
        if x == 0 {
            return;
        }
        self.push_nz(x);
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "branchless 3-level carry-save adder for non-zero mask"
    )]
    pub(crate) fn push_nz(&mut self, x: u64) {
        let c1 = self.s1 & x;
        self.s1 ^= x;
        let c2 = self.s2 & c1;
        self.s2 ^= c1;
        let c3 = self.s4 & c2;
        self.s4 ^= c2;
        if c3 != 0 {
            self.hi += u64::from(count_ones_cold(c3)) << 3;
        }
    }

    #[inline(always)]
    #[expect(clippy::inline_always, reason = "tile-epilogue CSA popcount flush")]
    pub(crate) fn finish(&self) -> u64 {
        let mut total = self.hi;
        if (self.s1 | self.s2 | self.s4) != 0 {
            if self.s1 != 0 {
                total += u64::from(self.s1.count_ones());
            }
            if self.s2 != 0 {
                total += u64::from(self.s2.count_ones()) << 1;
            }
            if self.s4 != 0 {
                total += u64::from(self.s4.count_ones()) << 2;
            }
        }
        total
    }
}

/// Tile-scoped bit-sliced delta and paused-start accumulator using 3-level Harley-Seal
/// carry-save adders for hot levels `0..4` and `paused_new`, eliminating per-block SWAR
/// `imul` popcounts on baseline x86-64 SSE2.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BsDeltaAcc {
    inc: [CsaU64; 4],
    dec: [CsaU64; 4],
    paused: CsaU64,
    pub(crate) delta: [i32; 11],
}

impl BsDeltaAcc {
    pub(crate) const ZERO: Self = Self {
        inc: [CsaU64::ZERO; 4],
        dec: [CsaU64::ZERO; 4],
        paused: CsaU64::ZERO,
        delta: [0; 11],
    };

    /// Flushes deferred CSA bitmasks into exact `(delta, paused_total)`.
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "per-tile pixel count fits well within i32"
    )]
    pub(crate) fn flush(&self) -> ([i32; 11], u64) {
        let mut out = self.delta;
        for (dst, (inc, dec)) in out[..4].iter_mut().zip(self.inc.iter().zip(&self.dec)) {
            let add = inc.finish() as i32;
            let sub = dec.finish() as i32;
            *dst += add - sub;
        }
        let paused = self.paused.finish();
        (out, paused)
    }

    /// Flushes deferred CSA bitmasks and adds them into caller-owned `(delta, paused)`.
    #[inline]
    pub(crate) fn flush_into(&self, delta: &mut [i32; 11], paused: &mut u64) {
        let (d, p) = self.flush();
        for (dst, src) in delta.iter_mut().zip(d) {
            *dst += src;
        }
        *paused = paused.saturating_add(p);
    }

    /// Flushes decrement-only CSA bitmasks (for expiry-only tiles where `inc` and `paused`
    /// were never pushed) and adds them into `delta`.
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "per-tile pixel count fits well within i32"
    )]
    pub(crate) fn flush_dec_into(&self, delta: &mut [i32; 11]) {
        for ((dst, &base), dec) in delta[..4].iter_mut().zip(&self.delta[..4]).zip(&self.dec) {
            *dst += base - dec.finish() as i32;
        }
        for (dst, &base) in delta[4..].iter_mut().zip(&self.delta[4..]) {
            *dst += base;
        }
    }
}

impl Default for BsDeltaAcc {
    #[inline(always)]
    #[expect(clippy::inline_always, reason = "zero-init constant")]
    fn default() -> Self {
        Self::ZERO
    }
}

/// Decrement-only tile-scoped CSA accumulator for pure-expiry paths (`176 B` vs `336 B`
/// [`BsDeltaAcc`]), halving stack-frame zeroing in [`BitSlicedBand::expire_tile`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct BsDecAcc {
    dec: [CsaU64; 4],
    pub(crate) delta: [i32; 11],
}

const _: () = assert!(core::mem::size_of::<BsDecAcc>() == 176);

impl BsDecAcc {
    pub(crate) const ZERO: Self = Self {
        dec: [CsaU64::ZERO; 4],
        delta: [0; 11],
    };

    /// Flushes deferred decrement CSA bitmasks and adds them into `delta`.
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "per-tile pixel count fits well within i32"
    )]
    pub(crate) fn flush_into(&self, delta: &mut [i32; 11]) {
        for ((dst, &base), dec) in delta[..4].iter_mut().zip(&self.delta[..4]).zip(&self.dec) {
            *dst += base - dec.finish() as i32;
        }
        for (dst, &base) in delta[4..].iter_mut().zip(&self.delta[4..]) {
            *dst += base;
        }
    }
}

/// Accumulates `+sign * popcount(mask & (cnt == k))` for `k in 3..max_ring` into `(csa3, delta)`.
/// Caller MUST guarantee `cnt >= 3` on every lane set in `mask` (counts 0, 1, 2 are handled
/// by specialized inline CSA fast paths). Marked `#[inline(never)]` so the cold `cnt >= 4`
/// SWAR popcount decode tree is never duplicated into hot tile loops.
#[inline(never)]
#[expect(
    clippy::cast_possible_wrap,
    reason = "outlined bit-sliced level delta decode for cnt >= 3; popcount <= 64 fits i32"
)]
fn accum_level_deltas_ge3_raw<const ADD: bool>(
    cnt: &[u64; 6],
    mask: u64,
    max_ring: usize,
    csa3: &mut CsaU64,
    delta: &mut [i32; 11],
) {
    let c0 = cnt[0];
    let c1 = cnt[1];
    let c2 = cnt[2];
    let c3 = cnt[3];
    let hi_bits = cnt[4] | cnt[5];
    let lo8 = mask & !(c3 | hi_bits);
    if lo8 != 0 {
        // Since cnt >= 3 on `mask`, `lo8 & !c2` has `cnt == 3` identically!
        let m3 = lo8 & !c2;
        if m3 != 0 {
            csa3.push_nz(m3);
        }
        let i47 = lo8 & c2;
        if i47 != 0 {
            let a45 = i47 & !c1;
            if a45 != 0 {
                let m4 = a45 & !c0;
                let m5 = a45 & c0;
                if m4 != 0 {
                    let n4 = m4.count_ones() as i32;
                    if ADD {
                        delta[4] += n4;
                    } else {
                        delta[4] -= n4;
                    }
                }
                if m5 != 0 {
                    let n5 = m5.count_ones() as i32;
                    if ADD {
                        delta[5] += n5;
                    } else {
                        delta[5] -= n5;
                    }
                }
            }
            let a67 = i47 & c1;
            if a67 != 0 {
                let m6 = a67 & !c0;
                if m6 != 0 {
                    let n6 = m6.count_ones() as i32;
                    if ADD {
                        delta[6] += n6;
                    } else {
                        delta[6] -= n6;
                    }
                }
                if max_ring > 7 {
                    let m7 = a67 & c0;
                    if m7 != 0 {
                        let n7 = m7.count_ones() as i32;
                        if ADD {
                            delta[7] += n7;
                        } else {
                            delta[7] -= n7;
                        }
                    }
                }
            }
        }
    }
    if max_ring > 7 {
        let mid = mask & c3 & !hi_bits;
        if mid != 0 {
            let i811 = mid & !c2;
            if i811 != 0 {
                let a89 = i811 & !c1;
                if a89 != 0 {
                    let m8 = a89 & !c0;
                    let m9 = a89 & c0;
                    if m8 != 0 {
                        let n8 = m8.count_ones() as i32;
                        if ADD {
                            delta[8] += n8;
                        } else {
                            delta[8] -= n8;
                        }
                    }
                    if m9 != 0 {
                        let n9 = m9.count_ones() as i32;
                        if ADD {
                            delta[9] += n9;
                        } else {
                            delta[9] -= n9;
                        }
                    }
                }
                let m10 = i811 & c1 & !c0;
                if m10 != 0 {
                    let n10 = m10.count_ones() as i32;
                    if ADD {
                        delta[10] += n10;
                    } else {
                        delta[10] -= n10;
                    }
                }
            }
        }
    }
}

/// Decrements `cnt` on `dec` lanes and pushes departed levels into `(dec_csa, delta)`.
/// Specializes `cnt == 1 -> 0`, `2 -> 1`, and `3 -> 2` into 3-level CSAs without
/// calling `dec_u6` or per-block SWAR popcounts.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "fast specialized decrement + CSA level delta"
)]
fn dec_and_accum_raw(
    c: &mut [u64; 6],
    dec: u64,
    max_ring: usize,
    dec_csa: &mut [CsaU64; 4],
    delta: &mut [i32; 11],
) {
    let gt3 = c[2] | c[3] | c[4] | c[5];
    let gt1 = c[1] | gt3;
    let from_one = dec & !gt1;
    let above_one = dec & gt1;
    if from_one != 0 {
        c[0] &= !from_one;
        dec_csa[0].push_nz(from_one);
    }
    if above_one != 0 {
        let two_or_three = above_one & !gt3;
        let ge_four = above_one & gt3;
        if two_or_three != 0 {
            let from_two = two_or_three & !c[0];
            let from_three = two_or_three & c[0];
            if from_two != 0 {
                c[0] |= from_two;
                c[1] &= !from_two;
                dec_csa[1].push_nz(from_two);
            }
            if from_three != 0 {
                c[0] &= !from_three;
                dec_csa[2].push_nz(from_three);
            }
        }
        if ge_four != 0 {
            dec_u6(c, ge_four);
            accum_level_deltas_ge3_raw::<false>(c, ge_four, max_ring, &mut dec_csa[3], delta);
        }
    }
}

/// Decrements `cnt` on `dec` lanes and pushes departed levels into `acc`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "fast specialized decrement + CSA level delta wrapper"
)]
fn dec_and_accum_acc(c: &mut [u64; 6], dec: u64, max_ring: usize, acc: &mut BsDeltaAcc) {
    dec_and_accum_raw(c, dec, max_ring, &mut acc.dec, &mut acc.delta);
}

/// Fused disjoint decrement (`dec`) + increment (`inc`) of `cnt` (`dec & inc == 0`) with
/// single load of `cnt[0..6]`, shared `gt3`/`gt1` classification, joint `c[0..2]` register
/// update, and direct return of `may_be_ge6 = ((c[2] & c[1]) | c[3] | c[4] | c[5]) != 0`
/// so callers skip reloading `cnt[1..6]` in `bs_active_levels_mask` on >95% of blocks.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "fused hot dec+inc bit-sliced counter update returning may_be_ge6 in GPRs"
)]
fn dec_and_inc_acc(
    c: &mut [u64; 6],
    dec: u64,
    inc: u64,
    max_ring: usize,
    acc: &mut BsDeltaAcc,
) -> bool {
    debug_assert_eq!(dec & inc, 0, "dec_and_inc_acc requires disjoint dec & inc");
    let mut c0 = c[0];
    let mut c1 = c[1];
    let c2 = c[2];
    let hi = c[3] | c[4] | c[5];
    let gt3 = c2 | hi;
    let gt1 = c1 | gt3;
    let mut ge_four = 0_u64;
    if dec != 0 {
        let from_one = dec & !gt1;
        let above_one = dec & gt1;
        if from_one != 0 {
            c0 &= !from_one;
            acc.dec[0].push_nz(from_one);
        }
        if above_one != 0 {
            let two_or_three = above_one & !gt3;
            ge_four = above_one & gt3;
            if two_or_three != 0 {
                let from_two = two_or_three & !c0;
                let from_three = two_or_three & c0;
                if from_two != 0 {
                    c0 |= from_two;
                    c1 &= !from_two;
                    acc.dec[1].push_nz(from_two);
                }
                if from_three != 0 {
                    c0 &= !from_three;
                    acc.dec[2].push_nz(from_three);
                }
            }
        }
    }
    let mut ge_three = 0_u64;
    if inc != 0 {
        let any_c = c0 | gt1;
        let from_zero = inc & !any_c;
        let nonzero = inc & any_c;
        if from_zero != 0 {
            acc.inc[0].push_nz(from_zero);
        }
        if nonzero != 0 {
            let from_one = nonzero & !gt1;
            let ge_two = nonzero & gt1;
            if from_one != 0 {
                c0 &= !from_one;
                c1 |= from_one;
                acc.inc[1].push_nz(from_one);
            }
            if ge_two != 0 {
                let from_two = ge_two & !gt3 & !c0;
                ge_three = ge_two & (gt3 | c0);
                if from_two != 0 {
                    c0 |= from_two;
                    acc.inc[2].push_nz(from_two);
                }
            }
        }
        c0 |= from_zero;
    }
    c[0] = c0;
    c[1] = c1;
    if (ge_four | ge_three) != 0 {
        if ge_four != 0 {
            dec_u6(c, ge_four);
            accum_level_deltas_ge3_raw::<false>(
                c,
                ge_four,
                max_ring,
                &mut acc.dec[3],
                &mut acc.delta,
            );
        }
        if ge_three != 0 {
            accum_level_deltas_ge3_raw::<true>(
                c,
                ge_three,
                max_ring,
                &mut acc.inc[3],
                &mut acc.delta,
            );
            inc_u6(c, ge_three);
        }
        return ((c[2] & c[1]) | c[3] | c[4] | c[5]) != 0;
    }
    ((c2 & c1) | hi) != 0
}

/// 4-tile-at-once 16-bit SWAR popcount: returns four 16-bit lanes (`0..=16`) holding the
/// exact popcounts of bits `0..16`, `16..32`, `32..48`, and `48..64` of `m`.
#[inline(always)]
#[expect(clippy::inline_always, reason = "8-op SWAR 4x16-bit lane popcount")]
pub(crate) fn swar_pop16(m: u64) -> u64 {
    let x = m - ((m >> 1) & 0x5555_5555_5555_5555);
    let x = (x & 0x3333_3333_3333_3333) + ((x >> 2) & 0x3333_3333_3333_3333);
    let x = (x + (x >> 4)) & 0x0F0F_0F0F_0F0F_0F0F;
    (x + (x >> 8)) & 0x00FF_00FF_00FF_00FF
}

/// Horizontal sum of the four 16-bit lanes produced by [`swar_pop16`] (`0..=64`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "4-op horizontal sum of 4x16-bit lane popcounts"
)]
fn swar_pop16_sum(p: u64) -> i32 {
    let s = p + (p >> 32);
    ((s + (s >> 16)) & 0xFF) as i32
}

/// Applies one level-crossing mask `m != 0` at `lvl in 0..7` to both packed `tile_hist` and
/// `delta[lvl]`, marking `lvl` dirty.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "fused SWAR tile_hist + band_hist level crossing update"
)]
fn update_tile_level<const ADD: bool>(
    tile_hist: &mut [u64],
    bpr: usize,
    bx: usize,
    dirty: &mut u8,
    lvl: usize,
    m: u64,
    delta: &mut [i32; 11],
) {
    let p = swar_pop16(m);
    let idx = lvl * bpr + bx;
    let n = swar_pop16_sum(p);
    if ADD {
        tile_hist[idx] += p;
        delta[lvl] += n;
    } else {
        tile_hist[idx] -= p;
        delta[lvl] -= n;
    }
    *dirty |= 1_u8 << lvl;
}

/// Outlined `cnt >= 3` level-crossing decode with fused `tile_hist` maintenance for levels `3..7`.
#[inline(never)]
#[expect(
    clippy::cast_possible_wrap,
    clippy::too_many_arguments,
    reason = "outlined bit-sliced level-crossing decode with tile_hist; popcount <= 64 fits i32"
)]
fn accum_level_deltas_ge3_tile<const ADD: bool>(
    cnt: &[u64; 6],
    mask: u64,
    max_ring: usize,
    delta: &mut [i32; 11],
    tile_hist: &mut [u64],
    bpr: usize,
    bx: usize,
    dirty: &mut u8,
) {
    let c0 = cnt[0];
    let c1 = cnt[1];
    let c2 = cnt[2];
    let c3 = cnt[3];
    let hi_bits = cnt[4] | cnt[5];
    let lo8 = mask & !(c3 | hi_bits);
    if lo8 != 0 {
        let m3 = lo8 & !c2;
        if m3 != 0 {
            update_tile_level::<ADD>(tile_hist, bpr, bx, dirty, 3, m3, delta);
        }
        let i47 = lo8 & c2;
        if i47 != 0 {
            let a45 = i47 & !c1;
            if a45 != 0 {
                let m4 = a45 & !c0;
                let m5 = a45 & c0;
                if m4 != 0 {
                    update_tile_level::<ADD>(tile_hist, bpr, bx, dirty, 4, m4, delta);
                }
                if m5 != 0 {
                    update_tile_level::<ADD>(tile_hist, bpr, bx, dirty, 5, m5, delta);
                }
            }
            let a67 = i47 & c1;
            if a67 != 0 {
                let m6 = a67 & !c0;
                if m6 != 0 {
                    update_tile_level::<ADD>(tile_hist, bpr, bx, dirty, 6, m6, delta);
                }
                if max_ring > 7 {
                    let m7 = a67 & c0;
                    if m7 != 0 {
                        let n7 = m7.count_ones() as i32;
                        if ADD {
                            delta[7] += n7;
                        } else {
                            delta[7] -= n7;
                        }
                    }
                }
            }
        }
    }
    if max_ring > 7 {
        let mid = mask & c3 & !hi_bits;
        if mid != 0 {
            let i811 = mid & !c2;
            if i811 != 0 {
                let a89 = i811 & !c1;
                if a89 != 0 {
                    let m8 = a89 & !c0;
                    let m9 = a89 & c0;
                    if m8 != 0 {
                        let n8 = m8.count_ones() as i32;
                        if ADD {
                            delta[8] += n8;
                        } else {
                            delta[8] -= n8;
                        }
                    }
                    if m9 != 0 {
                        let n9 = m9.count_ones() as i32;
                        if ADD {
                            delta[9] += n9;
                        } else {
                            delta[9] -= n9;
                        }
                    }
                }
                let m10 = i811 & c1 & !c0;
                if m10 != 0 {
                    let n10 = m10.count_ones() as i32;
                    if ADD {
                        delta[10] += n10;
                    } else {
                        delta[10] -= n10;
                    }
                }
            }
        }
    }
}

/// Decrements `cnt` on `dec` lanes and updates both `tile_hist` (levels `0..7`) and `delta`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::too_many_arguments,
    reason = "specialized decrement with fused 16x16 tile_hist update"
)]
fn dec_and_accum_tile(
    c: &mut [u64; 6],
    dec: u64,
    max_ring: usize,
    delta: &mut [i32; 11],
    tile_hist: &mut [u64],
    bpr: usize,
    bx: usize,
    dirty: &mut u8,
) {
    let gt3 = c[2] | c[3] | c[4] | c[5];
    let gt1 = c[1] | gt3;
    let from_one = dec & !gt1;
    let above_one = dec & gt1;
    if from_one != 0 {
        c[0] &= !from_one;
        update_tile_level::<false>(tile_hist, bpr, bx, dirty, 0, from_one, delta);
    }
    if above_one != 0 {
        let two_or_three = above_one & !gt3;
        let ge_four = above_one & gt3;
        if two_or_three != 0 {
            let from_two = two_or_three & !c[0];
            let from_three = two_or_three & c[0];
            if from_two != 0 {
                c[0] |= from_two;
                c[1] &= !from_two;
                update_tile_level::<false>(tile_hist, bpr, bx, dirty, 1, from_two, delta);
            }
            if from_three != 0 {
                c[0] &= !from_three;
                update_tile_level::<false>(tile_hist, bpr, bx, dirty, 2, from_three, delta);
            }
        }
        if ge_four != 0 {
            dec_u6(c, ge_four);
            accum_level_deltas_ge3_tile::<false>(
                c, ge_four, max_ring, delta, tile_hist, bpr, bx, dirty,
            );
        }
    }
}

/// Fused disjoint decrement (`dec`) + increment (`inc`) of `cnt` (`dec & inc == 0`) with
/// single load of `cnt[0..6]`, shared `gt3`/`gt1` classification, joint `c[0..2]` register
/// update, fused `16×16` `tile_hist` maintenance (levels `0..7`), and direct return of
/// `may_be_ge6 = ((c[2] & c[1]) | c[3] | c[4] | c[5]) != 0`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::too_many_arguments,
    reason = "fused hot dec+inc bit-sliced counter + 16x16 tile_hist update returning may_be_ge6 in GPRs"
)]
fn dec_and_inc_tile(
    c: &mut [u64; 6],
    dec: u64,
    inc: u64,
    max_ring: usize,
    delta: &mut [i32; 11],
    tile_hist: &mut [u64],
    bpr: usize,
    bx: usize,
    dirty: &mut u8,
) -> bool {
    debug_assert_eq!(dec & inc, 0, "dec_and_inc_tile requires disjoint dec & inc");
    let mut c0 = c[0];
    let mut c1 = c[1];
    let c2 = c[2];
    let hi = c[3] | c[4] | c[5];
    let gt3 = c2 | hi;
    let gt1 = c1 | gt3;
    let mut ge_four = 0_u64;
    if dec != 0 {
        let from_one = dec & !gt1;
        let above_one = dec & gt1;
        if from_one != 0 {
            c0 &= !from_one;
            update_tile_level::<false>(tile_hist, bpr, bx, dirty, 0, from_one, delta);
        }
        if above_one != 0 {
            let two_or_three = above_one & !gt3;
            ge_four = above_one & gt3;
            if two_or_three != 0 {
                let from_two = two_or_three & !c0;
                let from_three = two_or_three & c0;
                if from_two != 0 {
                    c0 |= from_two;
                    c1 &= !from_two;
                    update_tile_level::<false>(tile_hist, bpr, bx, dirty, 1, from_two, delta);
                }
                if from_three != 0 {
                    c0 &= !from_three;
                    update_tile_level::<false>(tile_hist, bpr, bx, dirty, 2, from_three, delta);
                }
            }
        }
    }
    let mut ge_three = 0_u64;
    if inc != 0 {
        let any_c = c0 | gt1;
        let from_zero = inc & !any_c;
        let nonzero = inc & any_c;
        if from_zero != 0 {
            update_tile_level::<true>(tile_hist, bpr, bx, dirty, 0, from_zero, delta);
        }
        if nonzero != 0 {
            let from_one = nonzero & !gt1;
            let ge_two = nonzero & gt1;
            if from_one != 0 {
                c0 &= !from_one;
                c1 |= from_one;
                update_tile_level::<true>(tile_hist, bpr, bx, dirty, 1, from_one, delta);
            }
            if ge_two != 0 {
                let from_two = ge_two & !gt3 & !c0;
                ge_three = ge_two & (gt3 | c0);
                if from_two != 0 {
                    c0 |= from_two;
                    update_tile_level::<true>(tile_hist, bpr, bx, dirty, 2, from_two, delta);
                }
            }
        }
        c0 |= from_zero;
    }
    c[0] = c0;
    c[1] = c1;
    if (ge_four | ge_three) != 0 {
        if ge_four != 0 {
            dec_u6(c, ge_four);
            accum_level_deltas_ge3_tile::<false>(
                c, ge_four, max_ring, delta, tile_hist, bpr, bx, dirty,
            );
        }
        if ge_three != 0 {
            accum_level_deltas_ge3_tile::<true>(
                c, ge_three, max_ring, delta, tile_hist, bpr, bx, dirty,
            );
            inc_u6(c, ge_three);
        }
        return ((c[2] & c[1]) | c[3] | c[4] | c[5]) != 0;
    }
    ((c2 & c1) | hi) != 0
}

/// Merges a `Since` candidate identically to `counting.rs::merge_since`.
#[inline]
fn merge_since(slot: &mut Option<Since>, frame: FrameNumber, ring_was_full: bool) {
    let candidate = Since {
        frame,
        ring_was_full,
    };
    *slot = Some(match *slot {
        None => candidate,
        Some(old) => match candidate.frame.cmp(&old.frame) {
            core::cmp::Ordering::Less => candidate,
            core::cmp::Ordering::Greater => old,
            core::cmp::Ordering::Equal => Since {
                frame: old.frame,
                ring_was_full: old.ring_was_full || candidate.ring_was_full,
            },
        },
    });
}

/// Includes all set bits of `mask` in `area` (`col0 = blk_col_start`, `row_y`).
#[inline]
#[expect(
    clippy::manual_ilog2,
    reason = "mask is non-zero; avoids ilog2 zero-check branch"
)]
fn include_mask_area(
    area: &mut FlashArea,
    mask: u64,
    wo_mask: u64,
    under_e: u64,
    under_ewo: u64,
    col0: u32,
    row_y: u32,
) {
    let count = u64::from(mask.count_ones());
    area.pixels += count;
    let first = col0 + mask.trailing_zeros();
    let last = col0 + (63 - mask.leading_zeros());
    let rect = Bounds {
        left: first,
        right: last + 1,
        top: row_y,
        bottom: row_y + 1,
    };
    area.bounds = Some(area.bounds.map_or(rect, |b| b.union(rect)));
    area.under[0] += count;
    area.under[1] += u64::from(wo_mask.count_ones());
    area.under[2] += u64::from(under_e.count_ones());
    area.under[3] += u64::from(under_ewo.count_ones());
}

/// Includes all set bits of `mask` in `area` without edge readings (`under[2]=under[0], under[3]=under[1]`).
#[inline]
#[expect(
    clippy::manual_ilog2,
    reason = "mask is non-zero; avoids ilog2 zero-check branch"
)]
fn include_mask_area_no_edges(
    area: &mut FlashArea,
    mask: u64,
    wo_mask: u64,
    col0: u32,
    row_y: u32,
) {
    let count = u64::from(mask.count_ones());
    let wo_count = u64::from(wo_mask.count_ones());
    area.pixels += count;
    let first = col0 + mask.trailing_zeros();
    let last = col0 + (63 - mask.leading_zeros());
    let rect = Bounds {
        left: first,
        right: last + 1,
        top: row_y,
        bottom: row_y + 1,
    };
    area.bounds = Some(area.bounds.map_or(rect, |b| b.union(rect)));
    area.under[0] += count;
    area.under[1] += wo_count;
    area.under[2] += count;
    area.under[3] += wo_count;
}

/// Precomputed ring slots for `[target_wf, target_frame]` across one band so
/// `close_edges_masks_with_slots` executes zero `slot_frame` checks per block.
pub(crate) struct CloseWindowSlots {
    span: usize,
    has_slot: [bool; BS_RING_W],
    slot: [u8; BS_RING_W],
    frame: [FrameNumber; BS_RING_W],
}

/// Incremental `O(K)` backward-walking `cnt` cache for one [`BitSlicedBand`] across a batch's
/// historical snapshots (replaces `O(K^2)` per-frame `BandDeltaPlan` reconstruction).
///
/// Also maintains:
/// - `blk_ge4`: per-block active bitmap (`(c[2] | c[3] | c[4] | c[5]) != 0`) for blocks `0..1024`,
///   allowing `thresh >= 4` band snapshots to skip all blocks with `cnt < 4` in O(1).
/// - `pause_cur`: lazy O(1) amortized `pause_undo` cursor (allocated ONLY when `!bs.pause_undo.is_empty()`),
///   eliminating O(`pause_undo.len()`) linear scans per block on heavy-pause clips.
pub(crate) struct BandCntWalker<'a> {
    bs: &'a BitSlicedBand,
    cnt: Vec<[u64; 6]>,
    blk_ge4: [u64; 16],
    fast_ge4: bool,
    pause_cur: Vec<([u64; 6], FrameNumber)>,
    pause_undo_order: Vec<usize>,
    pause_undo_pos: usize,
    pause_cur_tf: FrameNumber,
    cur_tf: FrameNumber,
    cur_wf: FrameNumber,
}

impl<'a> BandCntWalker<'a> {
    #[inline]
    pub(crate) fn new(bs: &'a BitSlicedBand) -> Self {
        let fast_ge4 = bs.num_blocks <= 1024;
        let mut blk_ge4 = [0_u64; 16];
        let mut cnt = Vec::with_capacity(bs.core.len());
        for (blk, c) in bs.core.iter().enumerate() {
            let v = c.cnt;
            cnt.push(v);
            if fast_ge4 && (v[2] | v[3] | v[4] | v[5]) != 0 {
                blk_ge4[blk >> 6] |= 1_u64 << (blk & 63);
            }
        }
        let (pause_cur, pause_undo_order, pause_undo_pos, pause_cur_tf) =
            if !bs.pause_undo.is_empty() && !bs.pause_blocks.is_empty() {
                let cur = bs
                    .pause_blocks
                    .iter()
                    .map(|&pb| (pb, bs.band_epoch))
                    .collect();
                let mut order: Vec<usize> = (0..bs.pause_undo.len()).collect();
                order.sort_unstable_by_key(|&i| (bs.pause_undo[i].write_frame, i));
                let pos = order.len();
                (cur, order, pos, bs.last_now)
            } else {
                (Vec::new(), Vec::new(), 0, bs.last_now)
            };
        Self {
            bs,
            cnt,
            blk_ge4,
            fast_ge4,
            pause_cur,
            pause_undo_order,
            pause_undo_pos,
            pause_cur_tf,
            cur_tf: bs.last_now,
            cur_wf: bs.cur_wf,
        }
    }

    #[inline]
    fn apply_frame_delta<const INC: bool>(&mut self, t: FrameNumber) {
        let slot = (t as usize) & BS_RING_MASK;
        if self.bs.slot_frame[slot] != t {
            return;
        }
        let tb = self.bs.tile_blocks;
        let tbw = self.bs.tile_bmp_words;
        let fast_ge4 = self.fast_ge4;
        for tile in 0..self.bs.num_tiles {
            let tile_blk0 = tile * tb;
            let ts = tile * BS_RING_W + slot;
            let bmp_base = ts * tbw;
            let ring_base = ts * tb;
            for tw in 0..tbw {
                let mut m = self.bs.tile_has_start[bmp_base + tw];
                while m != 0 {
                    let bit = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let t_blk = (tw << 6) + bit;
                    let s = self.bs.start_ring[ring_base + t_blk];
                    if s != 0 {
                        let blk = tile_blk0 + t_blk;
                        let c = &mut self.cnt[blk];
                        if INC {
                            inc_u6(c, s);
                        } else {
                            dec_u6(c, s);
                        }
                        if fast_ge4 {
                            let bw = blk >> 6;
                            let blk_mask = 1_u64 << (blk & 63);
                            if (c[2] | c[3] | c[4] | c[5]) != 0 {
                                self.blk_ge4[bw] |= blk_mask;
                            } else {
                                self.blk_ge4[bw] &= !blk_mask;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Steps the cached `[cur_wf, cur_tf]` counts and optional `pause_cur` state
    /// to exact `[target_wf, target_frame]`.
    #[inline]
    pub(crate) fn step_to(&mut self, target_frame: FrameNumber, target_wf: FrameNumber) {
        if target_frame == self.cur_tf && target_wf == self.cur_wf {
            return;
        }
        // Decrement frames leaving `[cur_wf, cur_tf]` on the right (`> target_frame`).
        if target_frame < self.cur_tf {
            let dec_lo = (target_frame + 1).max(self.cur_wf);
            for t in dec_lo..=self.cur_tf {
                self.apply_frame_delta::<false>(t);
            }
        }
        // Increment frames entering on the left (`target_wf..cur_wf`, clamped to `<= target_frame`).
        if target_wf < self.cur_wf {
            let inc_hi = self.cur_wf.min(target_frame.saturating_add(1));
            for t in target_wf..inc_hi {
                self.apply_frame_delta::<true>(t);
            }
        } else if target_wf > self.cur_wf {
            let dec_hi = target_wf.min(self.cur_tf.saturating_add(1));
            for t in self.cur_wf..dec_hi {
                self.apply_frame_delta::<false>(t);
            }
        }
        // Increment frames entering on the right (rare non-monotonic target_frame > cur_tf).
        if target_frame > self.cur_tf {
            let inc_lo = (self.cur_tf + 1).max(target_wf);
            for t in inc_lo..=target_frame {
                self.apply_frame_delta::<true>(t);
            }
        }
        if !self.pause_cur.is_empty() && target_frame != self.pause_cur_tf {
            if target_frame > self.pause_cur_tf {
                for (dst, &pb) in self.pause_cur.iter_mut().zip(&self.bs.pause_blocks) {
                    *dst = (pb, self.bs.band_epoch);
                }
                self.pause_undo_pos = self.pause_undo_order.len();
            }
            while self.pause_undo_pos > 0 {
                let idx = self.pause_undo_order[self.pause_undo_pos - 1];
                let u = &self.bs.pause_undo[idx];
                if u.write_frame <= target_frame {
                    break;
                }
                self.pause_cur[usize::from(u.blk)] = (u.old, u.old_epoch);
                self.pause_undo_pos -= 1;
            }
            self.pause_cur_tf = target_frame;
        }
        self.cur_tf = target_frame;
        self.cur_wf = target_wf;
    }

    #[inline]
    pub(crate) fn cnt(&self) -> &[[u64; 6]] {
        &self.cnt
    }

    #[inline]
    pub(crate) fn blk_ge4(&self) -> Option<&[u64; 16]> {
        self.fast_ge4.then_some(&self.blk_ge4)
    }

    #[inline]
    pub(crate) fn pause_cur(&self) -> Option<&[([u64; 6], FrameNumber)]> {
        (!self.pause_cur.is_empty()).then_some(self.pause_cur.as_slice())
    }
}

/// Pre-collected active historical decrement/increment ring slots for one [`BitSlicedBand`]
/// at a target `(target_frame, target_wf)` window, enabling exact `k_inc` upper-bound block
/// pruning and tile-local reconstruction across band queries.
#[derive(Clone)]
pub(crate) struct BandDeltaPlan {
    dec_len: usize,
    dec_slots: [u8; BS_RING_W],
    inc_len: usize,
    inc_slots: [u8; BS_RING_W],
    dec_any: [u64; 16],
    inc_any: [u64; 16],
    fast_bmp: bool,
}

impl BitSlicedBand {
    #[cfg(test)]
    pub(crate) fn new(pixels: usize) -> Self {
        let num_blocks = pixels.div_ceil(RING_BLOCK);
        Self::new_tiled(pixels, num_blocks.max(1))
    }

    pub(crate) fn new_tiled(pixels: usize, tile_blocks: usize) -> Self {
        let num_blocks = pixels.div_ceil(RING_BLOCK);
        let bmp_words = num_blocks.div_ceil(64);
        let tile_blocks = tile_blocks.max(1).min(num_blocks.max(1));
        let tb_recip = if tile_blocks <= BARRETT_MAX_TB {
            (1_u64 << 32).div_ceil(tile_blocks as u64)
        } else {
            0
        };
        let num_tiles = num_blocks.div_ceil(tile_blocks);
        let tile_bmp_words = tile_blocks.div_ceil(64);
        Self {
            num_blocks,
            bmp_words,
            pixels,
            tile_blocks,
            tb_recip,
            num_tiles,
            tile_bmp_words,
            cur_wf: 1,
            last_now: 0,
            core: vec![BitSlicedCore::default(); num_blocks],
            start_ring: vec![0_u64; num_tiles * BS_RING_W * tile_blocks],
            slot_frame: [0_u32; BS_RING_W],
            tile_has_start: vec![0_u64; num_tiles * BS_RING_W * tile_bmp_words],
            pause_blocks: Vec::new(),
            pause_undo: Vec::new(),
            pause_undo_max_frame: 0,
            band_epoch: 0,
            batch_first_wf: 0,
            band_newest_pause: 0,
            pause_undo_blk_bmp: [0; 8],
            pause_undo_blk_overflow: false,
            record_pause_undo: true,
            tile_hist_bpr: 0,
            tile_hist: Vec::new(),
            tile_hist_bx: Vec::new(),
            tile_hist_dirty: 0,
        }
    }

    /// Whether forward `16×16` tile-histogram tracking is enabled on this band.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "single integer check for opt-in WCAG tile_hist"
    )]
    pub(crate) fn has_tile_hist(&self) -> bool {
        self.tile_hist_bpr != 0
    }

    /// Enables opt-in forward `16×16` tile-histogram tracking for a band with frame `width`
    /// (`width % 64 == 0`). Idempotent when already enabled with the same `width`.
    pub(crate) fn enable_tile_hist(&mut self, width: usize) {
        debug_assert!(width.is_multiple_of(RING_BLOCK) && COARSE_TILE == 16);
        let bpr = width / RING_BLOCK;
        if bpr == 0 || self.tile_hist_bpr == bpr {
            return;
        }
        self.tile_hist_bpr = bpr;
        self.tile_hist = vec![0_u64; 7 * bpr];
        self.tile_hist_bx = (0..self.num_blocks)
            .map(|blk| u16::try_from(blk % bpr).expect("blocks_per_row fits u16"))
            .collect();
        self.recompute_tile_hist_from_core();
    }

    /// Recomputes `self.tile_hist` from `self.core[*].cnt` (used on late opt-in or recovery).
    pub(crate) fn recompute_tile_hist_from_core(&mut self) {
        let bpr = self.tile_hist_bpr;
        if bpr == 0 {
            return;
        }
        self.tile_hist.fill(0);
        for (blk, core) in self.core.iter().enumerate() {
            let c = &core.cnt;
            if (c[0] | c[1] | c[2] | c[3] | c[4] | c[5]) == 0 {
                continue;
            }
            let bx = usize::from(self.tile_hist_bx[blk]);
            let hi = c[3] | c[4] | c[5];
            let c0 = c[0];
            let c1 = c[1];
            let c2 = c[2];
            let masks = [
                c0 | c1 | c2 | hi,
                c1 | c2 | hi,
                (c1 & c0) | c2 | hi,
                c2 | hi,
                (c2 & (c1 | c0)) | hi,
                (c2 & c1) | hi,
                (c2 & c1 & c0) | hi,
            ];
            for (lvl, &m) in masks.iter().enumerate() {
                if m != 0 {
                    self.tile_hist[lvl * bpr + bx] += swar_pop16(m);
                }
            }
        }
        self.tile_hist_dirty = 0x7F;
    }

    /// Resets the per-frame dirty-level bitmask before stepping the next frame.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "single byte clear before per-frame step"
    )]
    pub(crate) fn clear_tile_hist_dirty(&mut self) {
        self.tile_hist_dirty = 0;
    }

    /// Bitmask of levels `0..7` mutated in `tile_hist` since [`Self::clear_tile_hist_dirty`].
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "single byte read after per-frame step"
    )]
    pub(crate) fn tile_hist_dirty(&self) -> u8 {
        self.tile_hist_dirty
    }

    /// Appends raw packed `u64` tile-histogram words (`len = tile_hist_bpr`, four little-endian
    /// `u16` tile counts per word) for `lvl in 0..7` into `dst` without eager unpacking.
    #[inline]
    pub(crate) fn append_tile_hist_level_u64(&self, lvl: usize, dst: &mut Vec<u64>) {
        debug_assert!(self.tile_hist_bpr > 0 && lvl < 7);
        let bpr = self.tile_hist_bpr;
        let base = lvl * bpr;
        dst.extend_from_slice(&self.tile_hist[base..base + bpr]);
    }

    /// Appends unpacked `u16` tile counts (`len = tile_hist_bpr * 4`) for `lvl in 0..7` into `dst`.
    #[cfg(test)]
    #[inline]
    pub(crate) fn append_tile_hist_level_u16(&self, lvl: usize, dst: &mut Vec<u16>) {
        debug_assert!(self.tile_hist_bpr > 0 && lvl < 7);
        let bpr = self.tile_hist_bpr;
        let base = lvl * bpr;
        let old_len = dst.len();
        dst.resize(old_len + bpr * 4, 0);
        let out = &mut dst[old_len..];
        for (chunk, &w) in out
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&self.tile_hist[base..base + bpr])
        {
            let b = w.to_le_bytes();
            chunk[0] = u16::from_le_bytes([b[0], b[1]]);
            chunk[1] = u16::from_le_bytes([b[2], b[3]]);
            chunk[2] = u16::from_le_bytes([b[4], b[5]]);
            chunk[3] = u16::from_le_bytes([b[6], b[7]]);
        }
    }

    /// Advances an empty band (`band_hist_total_at(b, 0) == 0` and zero events across
    /// `first_frame..=last_frame`) in `O(k)` slot clears without per-frame scanning or Rayon dispatch.
    #[inline]
    pub(crate) fn advance_empty_batch(
        &mut self,
        first_frame: FrameNumber,
        last_frame: FrameNumber,
        first_wf: FrameNumber,
        last_wf: FrameNumber,
    ) {
        self.begin_batch_frames(first_frame, last_frame, first_wf);
        self.cur_wf = last_wf;
        self.last_now = last_frame;
    }

    /// Divides `blk` by `self.tile_blocks` using the precomputed exact 32-bit Barrett reciprocal,
    /// falling back out-of-line for extreme dimensions (`blk > 65_535` or `tile_blocks > 65_536`).
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "exact 32-bit Barrett multiply-shift avoids hardware DIV in hot p1_cnt loops"
    )]
    fn div_tile_blocks(&self, blk: usize) -> usize {
        let recip = self.tb_recip;
        if blk <= BARRETT_MAX_BLK && recip != 0 {
            ((blk as u64).wrapping_mul(recip) >> 32) as usize
        } else {
            tile_div_slow(blk, self.tile_blocks)
        }
    }

    /// Maps band block index `blk` to its tile index `blk / self.tile_blocks`.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "Barrett multiply-shift tile coordinate mapping"
    )]
    pub(crate) fn tile_of(&self, blk: usize) -> usize {
        if self.num_tiles <= 1 {
            0
        } else {
            self.div_tile_blocks(blk)
        }
    }

    /// Maps band block index `blk` to `(tile, t_blk)` in tile-major `start_ring`.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "Barrett multiply-shift coordinate mapping"
    )]
    pub(crate) fn tile_pos(&self, blk: usize) -> (usize, usize) {
        if self.num_tiles <= 1 {
            (0, blk)
        } else {
            let tile = self.div_tile_blocks(blk);
            (tile, blk - tile * self.tile_blocks)
        }
    }

    /// Clears `tile_has_start` across all tiles for ring `slot`.
    #[inline]
    pub(crate) fn clear_slot_bitmaps(&mut self, slot: usize) {
        let tbw = self.tile_bmp_words;
        if tbw == 1 {
            for tile in 0..self.num_tiles {
                self.tile_has_start[tile * BS_RING_W + slot] = 0;
            }
        } else {
            for tile in 0..self.num_tiles {
                let off = (tile * BS_RING_W + slot) * tbw;
                self.tile_has_start[off..off + tbw].fill(0);
            }
        }
    }

    /// Extracts up to `n <= 64` local start-presence bits starting at `local0` inside `(tile, slot)`.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "1-word load for standard tiles <= 64 blocks"
    )]
    pub(crate) fn tile_local_bitmap_u64(
        &self,
        tile: usize,
        slot: usize,
        local0: usize,
        n: usize,
    ) -> u64 {
        debug_assert!(n <= 64);
        let tbw = self.tile_bmp_words;
        let bmp_base = (tile * BS_RING_W + slot) * tbw;
        if tbw == 1 {
            let mut m = self.tile_has_start[bmp_base] >> local0;
            if n < 64 {
                m &= (1_u64 << n) - 1;
            }
            return m;
        }
        let w = local0 >> 6;
        let shift = local0 & 63;
        let mut m = self.tile_has_start[bmp_base + w] >> shift;
        if shift > 0 && shift + n > 64 && w + 1 < tbw {
            m |= self.tile_has_start[bmp_base + w + 1] << (64 - shift);
        }
        if n < 64 {
            m &= (1_u64 << n) - 1;
        }
        m
    }

    /// Returns `true` iff any block in `[blk0..blk1)` has a non-zero run start on `frame`.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "empty-tile fast-skip check in hot p1_cnt loop"
    )]
    pub(crate) fn has_tile_starts_at(&self, blk0: usize, blk1: usize, frame: FrameNumber) -> bool {
        if blk0 >= blk1 {
            return false;
        }
        let slot = (frame as usize) & BS_RING_MASK;
        if self.slot_frame[slot] != frame {
            return false;
        }
        let tb = self.tile_blocks;
        let tbw = self.tile_bmp_words;
        let tile = self.tile_of(blk0);
        if tbw == 1 && blk1 <= (tile + 1) * tb {
            let tile_blk0 = tile * tb;
            let sub0 = blk0 - tile_blk0;
            let sub1 = blk1 - tile_blk0;
            let mut m = self.tile_has_start[tile * BS_RING_W + slot];
            if sub0 > 0 {
                m &= !0_u64 << sub0;
            }
            if sub1 < 64 {
                m &= (1_u64 << sub1) - 1;
            }
            return m != 0;
        }
        self.has_tile_starts_at_slow(blk0, blk1, slot)
    }

    #[cold]
    #[inline(never)]
    fn has_tile_starts_at_slow(&self, blk0: usize, blk1: usize, slot: usize) -> bool {
        let tb = self.tile_blocks;
        let tbw = self.tile_bmp_words;
        let tile0 = self.tile_of(blk0);
        let tile1 = self.tile_of(blk1 - 1);
        for tile in tile0..=tile1 {
            let tile_blk0 = tile * tb;
            let sub0 = blk0.max(tile_blk0) - tile_blk0;
            let sub1 = blk1.min(tile_blk0 + tb) - tile_blk0;
            let bmp_base = (tile * BS_RING_W + slot) * tbw;
            let tw0 = sub0 >> 6;
            let tw1 = (sub1 - 1) >> 6;
            for tw in tw0..=tw1 {
                let mut m = self.tile_has_start[bmp_base + tw];
                if m == 0 {
                    continue;
                }
                let ws = tw * 64;
                if sub0 > ws {
                    m &= !0_u64 << (sub0 - ws);
                }
                if sub1 < ws + 64 {
                    m &= (1_u64 << (sub1 - ws)) - 1;
                }
                if m != 0 {
                    return true;
                }
            }
        }
        false
    }

    /// Rebases `self.band_epoch` up to `new_epoch`, shifting `last_tr_off` and `pause_blocks`
    /// on all active blocks.
    #[inline(never)]
    fn rebase_band_epoch(&mut self, new_epoch: FrameNumber) {
        if self.band_epoch == 0 {
            self.band_epoch = new_epoch;
            return;
        }
        if new_epoch <= self.band_epoch {
            return;
        }
        let shift = new_epoch - self.band_epoch;
        if !self.pause_blocks.is_empty() && self.band_newest_pause >= self.band_epoch {
            for (core, pb) in self.core.iter_mut().zip(&mut self.pause_blocks) {
                if core.has_dir != 0 {
                    saturating_sub_const_u6(&mut core.last_tr_off, shift);
                }
                if core.pause_any != 0 {
                    if core.blk_newest_pause < new_epoch {
                        *pb = [0; 6];
                        core.pause_any = 0;
                    } else {
                        saturating_sub_const_u6(pb, shift);
                        core.pause_any = pb[0] | pb[1] | pb[2] | pb[3] | pb[4] | pb[5];
                    }
                }
            }
        } else {
            for core in &mut self.core {
                if core.has_dir != 0 {
                    saturating_sub_const_u6(&mut core.last_tr_off, shift);
                }
            }
        }
        self.band_epoch = new_epoch;
    }

    /// Returns this band's current bit-sliced epoch (`0` if uninitialized).
    #[inline]
    pub(crate) fn band_epoch(&self) -> FrameNumber {
        self.band_epoch
    }

    /// Aligns `self.band_epoch` up to `target_epoch` (capped at `<= first_wf`) before twin
    /// re-attachment and batch recording so parent and child share the same epoch (`same_epoch`)
    /// without triggering a 480-block rebase on first detach.
    /// When `all_attached` is `true` (a twin child with zero detached blocks and no live pause
    /// undo entries), updates `band_epoch` in `O(1)` without scanning unused child blocks.
    #[inline]
    pub(crate) fn align_twin_epoch(
        &mut self,
        target_epoch: FrameNumber,
        first_wf: FrameNumber,
        all_attached: bool,
    ) {
        let cap = target_epoch.min(first_wf);
        if cap == 0 || cap <= self.band_epoch {
            return;
        }
        if self.band_epoch == 0 || (all_attached && self.pause_undo.is_empty()) {
            self.band_epoch = cap;
        } else {
            self.rebase_band_epoch(cap);
        }
    }

    /// Ensures `self.band_epoch` can represent `now` (`1 <= now - band_epoch + 1 <= 63`)
    /// and returns hoisted branchless [`EpochMasks`] for tile `tile`.
    #[inline]
    pub(crate) fn ensure_tile_epoch(
        &mut self,
        tile: usize,
        now: FrameNumber,
        new_wf: FrameNumber,
    ) -> EpochMasks {
        if self.band_epoch == 0 {
            self.band_epoch = new_wf;
        } else if now.saturating_sub(self.band_epoch) >= 63 {
            self.rebase_band_epoch(new_wf);
        }
        EpochMasks::new_for_tile(
            self.band_epoch,
            now,
            new_wf,
            tile,
            self.tile_blocks,
            self.tile_bmp_words,
        )
    }

    /// Ensures `self.band_epoch` can represent `now` (`1 <= now - band_epoch + 1 <= 63`)
    /// and returns hoisted branchless [`EpochMasks`] for tile `0`.
    #[inline]
    pub(crate) fn ensure_band_epoch(
        &mut self,
        now: FrameNumber,
        new_wf: FrameNumber,
    ) -> EpochMasks {
        self.ensure_tile_epoch(0, now, new_wf)
    }

    /// Clears `blk_has_start` and `slot_frame` for upcoming batch frames `first_frame..=last_frame`,
    /// rebases `band_epoch` once for the entire batch, and discards pause undo entries older than
    /// the batch's earliest window.
    #[inline]
    pub(crate) fn begin_batch_frames(
        &mut self,
        first_frame: FrameNumber,
        last_frame: FrameNumber,
        first_wf: FrameNumber,
    ) {
        self.begin_batch_frames_with_undo(first_frame, last_frame, first_wf, first_wf > 0);
    }

    /// Variant of [`Self::begin_batch_frames`] that allows callers to skip `pause_undo` logging
    /// when no intermediate frame in the batch can query historical pause snapshots.
    #[inline]
    pub(crate) fn begin_batch_frames_with_undo(
        &mut self,
        first_frame: FrameNumber,
        last_frame: FrameNumber,
        first_wf: FrameNumber,
        record_undo: bool,
    ) {
        self.batch_first_wf = first_wf;
        self.record_pause_undo = record_undo && first_wf > 0;
        if self.band_epoch == 0 {
            self.band_epoch = first_wf;
        } else if last_frame.saturating_sub(self.band_epoch) >= 63 {
            self.rebase_band_epoch(first_wf);
        }
        for f in first_frame..=last_frame {
            let slot = (f as usize) & BS_RING_MASK;
            self.slot_frame[slot] = 0;
            self.clear_slot_bitmaps(slot);
        }
        if !self.pause_undo.is_empty() {
            self.pause_undo.retain(|u| u.write_frame >= first_wf);
            self.pause_undo_blk_bmp = [0; 8];
            self.pause_undo_blk_overflow = false;
            let mut max_f = 0_u32;
            for u in &self.pause_undo {
                if u.write_frame > max_f {
                    max_f = u.write_frame;
                }
                let b = usize::from(u.blk);
                if b < 512 {
                    self.pause_undo_blk_bmp[b >> 6] |= 1_u64 << (b & 63);
                } else {
                    self.pause_undo_blk_overflow = true;
                }
            }
            self.pause_undo_max_frame = max_f;
        }
    }

    /// Reads the 64-pixel run-start mask at `(frame, blk)` (returns `0` if empty or stale slot).
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "single slot check + tile-major bitmap test"
    )]
    pub(crate) fn starts_at(&self, frame: FrameNumber, blk: usize) -> u64 {
        let slot = (frame as usize) & BS_RING_MASK;
        if self.slot_frame[slot] != frame {
            return 0;
        }
        let (tile, t_blk) = self.tile_pos(blk);
        let ts = tile * BS_RING_W + slot;
        let bmp = self.tile_has_start[ts * self.tile_bmp_words + (t_blk >> 6)];
        if (bmp >> (t_blk & 63)) & 1 == 0 {
            0
        } else {
            self.start_ring[ts * self.tile_blocks + t_blk]
        }
    }

    /// Stores a non-zero run-start mask `mask` at `(frame, blk)`.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "single tile-major ring write + bitmap set"
    )]
    pub(crate) fn store_starts(&mut self, frame: FrameNumber, blk: usize, mask: u64) {
        let slot = (frame as usize) & BS_RING_MASK;
        let (tile, t_blk) = self.tile_pos(blk);
        let ts = tile * BS_RING_W + slot;
        self.slot_frame[slot] = frame;
        self.start_ring[ts * self.tile_blocks + t_blk] = mask;
        self.tile_has_start[ts * self.tile_bmp_words + (t_blk >> 6)] |= 1_u64 << (t_blk & 63);
    }

    /// Stores a non-zero run-start mask `mask` at `(frame, tile-local t_blk)` using precomputed
    /// tile-scoped [`EpochMasks`] offsets (zero multiplies, zero divisions).
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "hoisted zero-multiply tile-major ring write + bitmap set"
    )]
    pub(crate) fn store_starts_tile_fast(
        &mut self,
        frame: FrameNumber,
        em: &EpochMasks,
        t_blk: usize,
        mask: u64,
    ) {
        self.slot_frame[em.now_slot] = frame;
        self.start_ring[em.now_ring_base + t_blk] = mask;
        self.tile_has_start[em.now_bmp_base + (t_blk >> 6)] |= 1_u64 << (t_blk & 63);
    }

    /// Commits a hoisted 64-block chunk bitmap `new_bmp != 0` (covering tile-local blocks
    /// `local0..local0 + chunk_n`) to `slot_frame` and `tile_has_start` in one write after
    /// the caller has written `start_ring` directly.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "hoisted post-loop slot_frame and tile_has_start commit"
    )]
    pub(crate) fn commit_tile_starts_bmp(
        &mut self,
        frame: FrameNumber,
        em: &EpochMasks,
        local0: usize,
        new_bmp: u64,
    ) {
        self.slot_frame[em.now_slot] = frame;
        let w0 = local0 >> 6;
        let shift = local0 & 63;
        if shift == 0 {
            self.tile_has_start[em.now_bmp_base + w0] |= new_bmp;
        } else {
            self.tile_has_start[em.now_bmp_base + w0] |= new_bmp << shift;
            let hi = new_bmp >> (64 - shift);
            if hi != 0 {
                self.tile_has_start[em.now_bmp_base + w0 + 1] |= hi;
            }
        }
    }

    /// Cold out-of-line helper for recording a rare historical pause overwrite.
    #[cold]
    #[inline(never)]
    fn push_pause_undo(
        &mut self,
        blk: usize,
        write_frame: FrameNumber,
        old_epoch: FrameNumber,
        old: [u64; 6],
    ) {
        self.pause_undo.push(PauseOverwrite {
            blk: u16::try_from(blk).expect("band block index fits u16"),
            write_frame,
            old_epoch,
            old,
        });
        if blk < 512 {
            self.pause_undo_blk_bmp[blk >> 6] |= 1_u64 << (blk & 63);
        } else {
            self.pause_undo_blk_overflow = true;
        }
        if write_frame > self.pause_undo_max_frame {
            self.pause_undo_max_frame = write_frame;
        }
    }

    /// Copies complete state of block `blk` from `parent` before `parent` is mutated on frame `now`.
    /// Copies `core`, `pause_blocks`, and all live `start_ring` slots covering `[copy_from..=copy_to]`.
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "copies core, start_ring slots, pause state, and undo records between tiled bands"
    )]
    pub(crate) fn copy_block_from(
        &mut self,
        parent: &Self,
        blk: usize,
        copy_from: FrameNumber,
        copy_to: FrameNumber,
    ) {
        if self.band_epoch == 0 {
            self.band_epoch = parent.band_epoch;
        } else if parent.band_epoch > self.band_epoch {
            self.rebase_band_epoch(parent.band_epoch);
        }
        if self.tile_hist_bpr != 0 {
            let old_c = self.core[blk].cnt;
            let new_c = parent.core[blk].cnt;
            if old_c != new_c {
                let bpr = self.tile_hist_bpr;
                let bx = usize::from(self.tile_hist_bx[blk]);
                let old_any = old_c[0] | old_c[1] | old_c[2] | old_c[3] | old_c[4] | old_c[5];
                let new_any = new_c[0] | new_c[1] | new_c[2] | new_c[3] | new_c[4] | new_c[5];
                for lvl in 0..7 {
                    let om = if old_any != 0 {
                        cnt_ge_mask(&old_c, lvl + 1)
                    } else {
                        0
                    };
                    let nm = if new_any != 0 {
                        cnt_ge_mask(&new_c, lvl + 1)
                    } else {
                        0
                    };
                    if om != nm {
                        let idx = lvl * bpr + bx;
                        if om != 0 {
                            self.tile_hist[idx] -= swar_pop16(om);
                        }
                        if nm != 0 {
                            self.tile_hist[idx] += swar_pop16(nm);
                        }
                        self.tile_hist_dirty |= 1_u8 << lvl;
                    }
                }
            }
        }
        self.core[blk] = parent.core[blk];
        if self.band_epoch > parent.band_epoch && self.core[blk].has_dir != 0 {
            let shift = self.band_epoch - parent.band_epoch;
            saturating_sub_const_u6(&mut self.core[blk].last_tr_off, shift);
        }
        let bw = blk >> 6;
        let bit = 1_u64 << (blk & 63);
        let (p_tile, p_t_blk) = parent.tile_pos(blk);
        let p_tw = p_t_blk >> 6;
        let p_tbit = 1_u64 << (p_t_blk & 63);
        let p_tb = parent.tile_blocks;
        let p_tbw = parent.tile_bmp_words;
        let (s_tile, s_t_blk) = self.tile_pos(blk);
        let s_tw = s_t_blk >> 6;
        let s_tbit = 1_u64 << (s_t_blk & 63);
        let s_tb = self.tile_blocks;
        let s_tbw = self.tile_bmp_words;
        if copy_to >= copy_from && copy_to > 0 {
            for f in copy_from..=copy_to {
                let slot = (f as usize) & BS_RING_MASK;
                let p_ts = p_tile * BS_RING_W + slot;
                let s_ts = s_tile * BS_RING_W + slot;
                if parent.slot_frame[slot] == f
                    && (parent.tile_has_start[p_ts * p_tbw + p_tw] & p_tbit) != 0
                {
                    let val = parent.start_ring[p_ts * p_tb + p_t_blk];
                    self.start_ring[s_ts * s_tb + s_t_blk] = val;
                    if self.slot_frame[slot] != f {
                        self.clear_slot_bitmaps(slot);
                        self.slot_frame[slot] = f;
                    }
                    self.tile_has_start[s_ts * s_tbw + s_tw] |= s_tbit;
                } else if self.slot_frame[slot] == f {
                    self.tile_has_start[s_ts * s_tbw + s_tw] &= !s_tbit;
                }
            }
        }
        if !parent.pause_blocks.is_empty() && parent.core[blk].pause_any != 0 {
            if self.pause_blocks.is_empty() {
                self.pause_blocks = vec![[0_u64; 6]; self.num_blocks];
            }
            let mut pb = parent.pause_blocks[blk];
            if self.band_epoch > parent.band_epoch {
                let shift = self.band_epoch - parent.band_epoch;
                saturating_sub_const_u6(&mut pb, shift);
                self.core[blk].pause_any = pb[0] | pb[1] | pb[2] | pb[3] | pb[4] | pb[5];
            }
            self.pause_blocks[blk] = pb;
            if parent.core[blk].blk_newest_pause > self.band_newest_pause {
                self.band_newest_pause = parent.core[blk].blk_newest_pause;
            }
            let p_has_undo = parent.pause_undo_blk_overflow
                || (blk < 512 && ((parent.pause_undo_blk_bmp[bw] & bit) != 0));
            if p_has_undo {
                for u in &parent.pause_undo {
                    if usize::from(u.blk) == blk {
                        self.pause_undo.push(*u);
                        if blk < 512 {
                            self.pause_undo_blk_bmp[bw] |= bit;
                        } else {
                            self.pause_undo_blk_overflow = true;
                        }
                        if u.write_frame > self.pause_undo_max_frame {
                            self.pause_undo_max_frame = u.write_frame;
                        }
                    }
                }
            }
        } else if !self.pause_blocks.is_empty() {
            self.pause_blocks[blk] = [0_u64; 6];
        }
    }

    /// Synchronizes every attached block (bit `blk` == 0 in `detached`) from `parent`.
    pub(crate) fn sync_attached_blocks_from(&mut self, parent: &Self, detached: &[u64]) {
        let copy_to = parent.last_now;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "BS_RING_W == 64 fits in u32"
        )]
        let copy_from = copy_to.saturating_sub(BS_RING_W as u32 - 1).max(1);
        for blk in 0..self.num_blocks {
            if (detached[blk >> 6] >> (blk & 63)) & 1 == 0 {
                self.copy_block_from(parent, blk, copy_from, copy_to);
            }
        }
        self.cur_wf = parent.cur_wf;
        self.last_now = parent.last_now;
    }

    /// Re-attaches detached blocks whose live state in `child` is 100% indistinguishable from
    /// `self` (parent) for all upcoming frames `>= self.last_now + 1` with `window_from >= first_wf`.
    ///
    /// Must be called between batches (after `begin_batch_frames_with_undo` and after all
    /// snapshots of the previous batch have completed, before recording the new batch).
    /// Returns the number of blocks re-attached.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "BS_RING_W == 64 fits u32; explicit bit-exact equivalence checks across all BitSlicedBand fields"
    )]
    pub(crate) fn try_reattach_detached_blocks(
        &self,
        child: &Self,
        detached: &mut [u64],
        first_wf: FrameNumber,
    ) -> usize {
        if self.num_blocks != child.num_blocks
            || self.cur_wf != child.cur_wf
            || self.last_now != child.last_now
            || self.band_epoch == 0
            || child.band_epoch == 0
            || first_wf == 0
        {
            return 0;
        }
        let last_now = self.last_now;
        let min_ring_f = last_now.saturating_sub(BS_RING_W as u32 - 1).max(1);
        let min_pause_f = min_ring_f.min(first_wf);
        let same_epoch = self.band_epoch == child.band_epoch;

        let mut live_p_slots = 0_u64;
        let mut live_c_slots = 0_u64;
        if last_now > 0 {
            for slot in 0..BS_RING_W {
                let pf = self.slot_frame[slot];
                if pf >= min_ring_f && pf <= last_now {
                    live_p_slots |= 1_u64 << slot;
                }
                let cf = child.slot_frame[slot];
                if cf >= min_ring_f && cf <= last_now {
                    live_c_slots |= 1_u64 << slot;
                }
            }
        }
        let live_any_slots = live_p_slots | live_c_slots;

        let live_tr_thresh = |ep: FrameNumber| -> u32 {
            if first_wf <= ep {
                1
            } else {
                let t = first_wf - ep + 1;
                if t <= 63 { t } else { 0 }
            }
        };
        let p_tr_th = live_tr_thresh(self.band_epoch);
        let c_tr_th = live_tr_thresh(child.band_epoch);

        let p_has_pb = !self.pause_blocks.is_empty();
        let c_has_pb = !child.pause_blocks.is_empty();
        let p_has_undo_any = !self.pause_undo.is_empty();
        let c_has_undo_any = !child.pause_undo.is_empty();
        let n = self.num_blocks;
        let p_tb = self.tile_blocks;
        let p_tbw = self.tile_bmp_words;
        let c_tb = child.tile_blocks;
        let c_tbw = child.tile_bmp_words;
        let mut reattached = 0_usize;

        for (bw, det_word) in detached.iter_mut().enumerate() {
            let mut w = *det_word;
            if w == 0 {
                continue;
            }
            let base_blk = bw << 6;
            let mut clear_mask = 0_u64;
            while w != 0 {
                let bit = w.trailing_zeros() as usize;
                let bbit = 1_u64 << bit;
                w &= w - 1;
                let blk = base_blk + bit;
                if blk >= n {
                    break;
                }
                let pc = &self.core[blk];
                let cc = &child.core[blk];

                // 1. Active run counts and persistent direction history must match bit-for-bit.
                if pc.cnt != cc.cnt || pc.has_dir != cc.has_dir || pc.last_dir != cc.last_dir {
                    continue;
                }

                // 2. Live `last_tr_off` (`>= first_wf`) must match identically across all 64 pixels.
                let p_live_tr = if p_tr_th == 0 {
                    0
                } else if p_tr_th == 1 {
                    pc.last_tr_off[0]
                        | pc.last_tr_off[1]
                        | pc.last_tr_off[2]
                        | pc.last_tr_off[3]
                        | pc.last_tr_off[4]
                        | pc.last_tr_off[5]
                } else {
                    ge_u6(&pc.last_tr_off, p_tr_th)
                };
                let c_live_tr = if c_tr_th == 0 {
                    0
                } else if c_tr_th == 1 {
                    cc.last_tr_off[0]
                        | cc.last_tr_off[1]
                        | cc.last_tr_off[2]
                        | cc.last_tr_off[3]
                        | cc.last_tr_off[4]
                        | cc.last_tr_off[5]
                } else {
                    ge_u6(&cc.last_tr_off, c_tr_th)
                };
                if p_live_tr != c_live_tr {
                    continue;
                }
                if p_live_tr != 0 {
                    if !same_epoch {
                        continue;
                    }
                    let diff = ((pc.last_tr_off[0] ^ cc.last_tr_off[0])
                        | (pc.last_tr_off[1] ^ cc.last_tr_off[1])
                        | (pc.last_tr_off[2] ^ cc.last_tr_off[2])
                        | (pc.last_tr_off[3] ^ cc.last_tr_off[3])
                        | (pc.last_tr_off[4] ^ cc.last_tr_off[4])
                        | (pc.last_tr_off[5] ^ cc.last_tr_off[5]))
                        & p_live_tr;
                    if diff != 0 {
                        continue;
                    }
                }

                // 3. Pause state (`blk_newest_pause`, `pause_any`, `pause_blocks`, `pause_undo`).
                let p_blk_undo = p_has_undo_any
                    && (self.pause_undo_blk_overflow
                        || (blk < 512 && (self.pause_undo_blk_bmp[bw] & bbit) != 0));
                let c_blk_undo = c_has_undo_any
                    && (child.pause_undo_blk_overflow
                        || (blk < 512 && (child.pause_undo_blk_bmp[bw] & bbit) != 0));
                if p_blk_undo || c_blk_undo {
                    continue;
                }
                let p_pause_expired = pc.blk_newest_pause < min_pause_f || pc.pause_any == 0;
                let c_pause_expired = cc.blk_newest_pause < min_pause_f || cc.pause_any == 0;
                if !(p_pause_expired && c_pause_expired) {
                    if !same_epoch
                        || pc.pause_any != cc.pause_any
                        || pc.blk_newest_pause != cc.blk_newest_pause
                    {
                        continue;
                    }
                    if pc.pause_any != 0
                        && (!p_has_pb
                            || !c_has_pb
                            || self.pause_blocks[blk] != child.pause_blocks[blk])
                    {
                        continue;
                    }
                }

                // 4. All live `start_ring` slots (`min_ring_f..=last_now`) must match bit-for-bit.
                let (p_tile, p_t_blk) = self.tile_pos(blk);
                let p_tw = p_t_blk >> 6;
                let p_tbit = 1_u64 << (p_t_blk & 63);
                let p_bmp0 = p_tile * BS_RING_W * p_tbw + p_tw;
                let p_ring0 = p_tile * BS_RING_W * p_tb + p_t_blk;
                let (c_tile, c_t_blk) = child.tile_pos(blk);
                let c_tw = c_t_blk >> 6;
                let c_tbit = 1_u64 << (c_t_blk & 63);
                let c_bmp0 = c_tile * BS_RING_W * c_tbw + c_tw;
                let c_ring0 = c_tile * BS_RING_W * c_tb + c_t_blk;
                let mut ring_eq = true;
                let mut sm = live_any_slots;
                while sm != 0 {
                    let slot = sm.trailing_zeros() as usize;
                    sm &= sm - 1;
                    let sbit = 1_u64 << slot;
                    let p_has = (live_p_slots & sbit) != 0
                        && (self.tile_has_start[p_bmp0 + slot * p_tbw] & p_tbit) != 0;
                    let c_has = (live_c_slots & sbit) != 0
                        && (child.tile_has_start[c_bmp0 + slot * c_tbw] & c_tbit) != 0;
                    if p_has || c_has {
                        let pv = if p_has {
                            self.start_ring[p_ring0 + slot * p_tb]
                        } else {
                            0
                        };
                        let cv = if c_has {
                            child.start_ring[c_ring0 + slot * c_tb]
                        } else {
                            0
                        };
                        if pv != cv {
                            ring_eq = false;
                            break;
                        }
                    }
                }
                if !ring_eq {
                    continue;
                }

                clear_mask |= bbit;
                reattached += 1;
            }
            *det_word &= !clear_mask;
        }
        reattached
    }

    /// Expires frames `old_wf..new_wf` on block `blk` (no new transitions), accumulating
    /// level departures into `acc`.
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "BS_RING_W == 64 fits u32 and popcount <= 64 fits i32"
    )]
    pub(crate) fn expire_block_acc(
        &mut self,
        blk: usize,
        old_wf: FrameNumber,
        new_wf: FrameNumber,
        max_ring: usize,
        acc: &mut BsDeltaAcc,
    ) {
        if new_wf <= old_wf {
            return;
        }
        if new_wf.saturating_sub(old_wf) >= BS_RING_W as u32 {
            // Entire window jumped past all prior starts; fast-drain `cnt`.
            let c = &mut self.core[blk].cnt;
            let any = c[0] | c[1] | c[2] | c[3] | c[4] | c[5];
            if any != 0 {
                let bpr = self.tile_hist_bpr;
                let bx = if bpr != 0 {
                    usize::from(self.tile_hist_bx[blk])
                } else {
                    0
                };
                for p in 0..max_ring.min(11) {
                    let m = cnt_ge_mask(c, p + 1);
                    if m != 0 {
                        if bpr != 0 && p < 7 {
                            update_tile_level::<false>(
                                &mut self.tile_hist,
                                bpr,
                                bx,
                                &mut self.tile_hist_dirty,
                                p,
                                m,
                                &mut acc.delta,
                            );
                        } else {
                            acc.delta[p] -= m.count_ones() as i32;
                        }
                    }
                }
                *c = [0; 6];
            }
            return;
        }
        let bpr = self.tile_hist_bpr;
        if bpr != 0 {
            let bx = usize::from(self.tile_hist_bx[blk]);
            for f in old_wf..new_wf {
                let exp = self.starts_at(f, blk);
                if exp != 0 {
                    dec_and_accum_tile(
                        &mut self.core[blk].cnt,
                        exp,
                        max_ring,
                        &mut acc.delta,
                        &mut self.tile_hist,
                        bpr,
                        bx,
                        &mut self.tile_hist_dirty,
                    );
                }
            }
        } else {
            for f in old_wf..new_wf {
                let exp = self.starts_at(f, blk);
                if exp != 0 {
                    dec_and_accum_acc(&mut self.core[blk].cnt, exp, max_ring, acc);
                }
            }
        }
    }

    /// Records frame `now` (window `[new_wf, now]`, prior window start `old_wf`) on block `blk`
    /// with 64-pixel transition bitmasks `(rise, fall)`, deferring level and pause popcounts
    /// into `acc`. Returns `(new_start, paused_new)`.
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "block index, rise/fall masks, frame/window metadata and CSA accumulator"
    )]
    pub(crate) fn record_block_acc(
        &mut self,
        blk: usize,
        rise: u64,
        fall: u64,
        now: FrameNumber,
        old_wf: FrameNumber,
        new_wf: FrameNumber,
        max_ring: usize,
        acc: &mut BsDeltaAcc,
    ) -> (u64, u64) {
        // Expire any extra frames before `new_wf - 1` (only occurs on VFR jumps > 1 frame).
        let exp = if new_wf <= old_wf {
            0
        } else if new_wf == old_wf + 1 {
            self.starts_at(old_wf, blk)
        } else {
            self.expire_block_acc(blk, old_wf, new_wf - 1, max_ring, acc);
            self.starts_at(new_wf - 1, blk)
        };
        self.record_block_with_exp_acc(blk, rise, fall, exp, now, new_wf, max_ring, acc)
    }

    /// Records frame `now` (window `[new_wf, now]`, prior window start `old_wf`) on block `blk`
    /// with 64-pixel transition bitmasks `(rise, fall)`.
    /// Returns `(new_start, paused_new, paused_count)`.
    #[cfg(test)]
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "test compatibility wrapper matching record_block_acc"
    )]
    pub(crate) fn record_block<const MAX_RING: usize>(
        &mut self,
        blk: usize,
        rise: u64,
        fall: u64,
        now: FrameNumber,
        old_wf: FrameNumber,
        new_wf: FrameNumber,
        delta: &mut [i32; 11],
    ) -> (u64, u64, u64) {
        let mut acc = BsDeltaAcc::ZERO;
        let (ns, pn) =
            self.record_block_acc(blk, rise, fall, now, old_wf, new_wf, MAX_RING, &mut acc);
        let mut paused = 0_u64;
        acc.flush_into(delta, &mut paused);
        (ns, pn, paused)
    }

    /// Like [`Self::record_block_acc`], taking a pre-fetched single-frame expiry mask `exp`.
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "block index, rise/fall/exp masks, frame/window metadata and CSA accumulator"
    )]
    pub(crate) fn record_block_with_exp_acc(
        &mut self,
        blk: usize,
        rise: u64,
        fall: u64,
        exp: u64,
        now: FrameNumber,
        new_wf: FrameNumber,
        max_ring: usize,
        acc: &mut BsDeltaAcc,
    ) -> (u64, u64) {
        let tr = rise | fall;
        if tr == 0 {
            if exp != 0 {
                let bpr = self.tile_hist_bpr;
                if bpr != 0 {
                    let bx = usize::from(self.tile_hist_bx[blk]);
                    dec_and_accum_tile(
                        &mut self.core[blk].cnt,
                        exp,
                        max_ring,
                        &mut acc.delta,
                        &mut self.tile_hist,
                        bpr,
                        bx,
                        &mut self.tile_hist_dirty,
                    );
                } else {
                    dec_and_accum_acc(&mut self.core[blk].cnt, exp, max_ring, acc);
                }
            }
            return (0, 0);
        }
        let (tile, t_blk) = self.tile_pos(blk);
        let em = self.ensure_tile_epoch(tile, now, new_wf);
        if self.tile_hist_bpr != 0 {
            self.record_block_tile_with_exp_em_acc_t::<true>(
                blk, t_blk, rise, fall, exp, now, &em, max_ring, acc,
            )
        } else {
            self.record_block_tile_with_exp_em_acc_t::<false>(
                blk, t_blk, rise, fall, exp, now, &em, max_ring, acc,
            )
        }
    }

    /// Cold out-of-line allocation helper for the first paused run in a band.
    #[cold]
    #[inline(never)]
    fn alloc_pause_blocks(&mut self) {
        self.pause_blocks = vec![[0_u64; 6]; self.num_blocks];
    }

    /// Hot inline pause-block tracker; rare first-pause allocation and historical undo pushes
    /// stay cold out-of-line.
    #[inline]
    fn record_paused_block(
        &mut self,
        blk: usize,
        paused_new: u64,
        now: FrameNumber,
        em: &EpochMasks,
        acc: &mut BsDeltaAcc,
    ) {
        if self.pause_blocks.is_empty() {
            self.alloc_pause_blocks();
        }
        let core = &mut self.core[blk];
        let prev_newest = core.blk_newest_pause;
        core.blk_newest_pause = now;
        if now > self.band_newest_pause {
            self.band_newest_pause = now;
        }
        if prev_newest < self.batch_first_wf {
            core.pause_any = paused_new;
            let pb = &mut self.pause_blocks[blk];
            pb[0] = paused_new & em.now_cm[0];
            pb[1] = paused_new & em.now_cm[1];
            pb[2] = paused_new & em.now_cm[2];
            pb[3] = paused_new & em.now_cm[3];
            pb[4] = paused_new & em.now_cm[4];
            pb[5] = paused_new & em.now_cm[5];
        } else {
            core.pause_any |= paused_new;
            if self.record_pause_undo {
                let pb = self.pause_blocks[blk];
                let old_any = pb[0] | pb[1] | pb[2] | pb[3] | pb[4] | pb[5];
                if (paused_new & old_any) != 0 {
                    let ep = self.band_epoch;
                    self.push_pause_undo(blk, now, ep, pb);
                }
            }
            set_masks_u6(&mut self.pause_blocks[blk], paused_new, &em.now_cm);
        }
        acc.paused.push_nz(paused_new);
    }

    /// Branchless epoch-hoisted per-block recorder that updates `core`, `pause_blocks`,
    /// `tile_hist` (when `TRACK_TILE == true`), and `acc` (using fused [`dec_and_inc_acc`]
    /// or [`dec_and_inc_tile`]), WITHOUT writing `start_ring`/`slot_frame`/`tile_has_start`.
    /// Returns `(new_start, paused_new, may_be_ge6)` where `may_be_ge6` is
    /// `((cnt[2] & cnt[1]) | cnt[3] | cnt[4] | cnt[5]) != 0` when `new_start != 0`
    /// (letting callers skip reloading `cnt[1..6]` in `bs_active_levels_mask`).
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::too_many_arguments,
        reason = "hot per-block bit-sliced kernel with fused dec/inc and hoisted start_ring commit"
    )]
    pub(crate) fn record_block_tile_no_store_acc_t<const TRACK_TILE: bool>(
        &mut self,
        blk: usize,
        rise: u64,
        fall: u64,
        exp: u64,
        now: FrameNumber,
        em: &EpochMasks,
        max_ring: usize,
        acc: &mut BsDeltaAcc,
    ) -> (u64, u64, bool) {
        debug_assert_eq!(TRACK_TILE, self.tile_hist_bpr != 0);
        let tr = rise | fall;
        let (new_start, paused_new) = if tr == 0 {
            (0_u64, 0_u64)
        } else {
            let core = &mut self.core[blk];
            let same_dir_tr = tr & core.has_dir & !(core.last_dir ^ fall);
            let (ns, pn) = if same_dir_tr == 0 {
                (tr, 0_u64)
            } else if em.wf_thresh == 0 {
                (tr, same_dir_tr)
            } else {
                let cnt_after_exp_nz =
                    (core.cnt[1] | core.cnt[2] | core.cnt[3] | core.cnt[4] | core.cnt[5])
                        | (core.cnt[0] & !exp);
                let need_ge = same_dir_tr & !cnt_after_exp_nz;
                #[cfg(debug_assertions)]
                {
                    let dbg_in_win = if em.wf_thresh == 1 {
                        core.last_tr_off[0]
                            | core.last_tr_off[1]
                            | core.last_tr_off[2]
                            | core.last_tr_off[3]
                            | core.last_tr_off[4]
                            | core.last_tr_off[5]
                    } else {
                        ge_u6_masks(&core.last_tr_off, &em.wf_ncm)
                    };
                    debug_assert_eq!(
                        same_dir_tr & cnt_after_exp_nz & !dbg_in_win,
                        0,
                        "cnt_after_exp_nz lane had last_tr_off < wf_thresh"
                    );
                }
                if need_ge == 0 {
                    if same_dir_tr == tr && exp == 0 {
                        set_masks_u6(&mut core.last_tr_off, tr, &em.now_cm);
                        return (0, 0, false);
                    }
                    (tr & !same_dir_tr, 0_u64)
                } else {
                    let in_win_last_trans = if em.wf_thresh == 1 {
                        core.last_tr_off[0]
                            | core.last_tr_off[1]
                            | core.last_tr_off[2]
                            | core.last_tr_off[3]
                            | core.last_tr_off[4]
                            | core.last_tr_off[5]
                    } else {
                        ge_u6_masks(&core.last_tr_off, &em.wf_ncm)
                    };
                    let cont_mask = same_dir_tr & in_win_last_trans;
                    (tr & !cont_mask, same_dir_tr & !in_win_last_trans)
                }
            };

            core.has_dir |= tr;
            core.last_dir = (core.last_dir & !tr) | fall;
            set_masks_u6(&mut core.last_tr_off, tr, &em.now_cm);
            (ns, pn)
        };

        let both = exp & new_start;
        let dec = exp & !both;
        let inc = new_start & !both;
        let may_be_ge6 = if (dec | inc) != 0 {
            if TRACK_TILE {
                let bpr = self.tile_hist_bpr;
                let bx = usize::from(self.tile_hist_bx[blk]);
                dec_and_inc_tile(
                    &mut self.core[blk].cnt,
                    dec,
                    inc,
                    max_ring,
                    &mut acc.delta,
                    &mut self.tile_hist,
                    bpr,
                    bx,
                    &mut self.tile_hist_dirty,
                )
            } else {
                dec_and_inc_acc(&mut self.core[blk].cnt, dec, inc, max_ring, acc)
            }
        } else if new_start != 0 {
            let c = &self.core[blk].cnt;
            ((c[2] & c[1]) | c[3] | c[4] | c[5]) != 0
        } else {
            false
        };

        if paused_new != 0 {
            self.record_paused_block(blk, paused_new, now, em, acc);
        }

        (new_start, paused_new, may_be_ge6)
    }

    /// Branchless epoch-hoisted tile-local block recorder with tile-deferred 3-level CSA popcounts
    /// (when `TRACK_TILE == false`) or fused forward `16×16` `tile_hist` maintenance (when
    /// `TRACK_TILE == true`), plus mathematical `cnt_after_exp_nz` bypass of `ge_u6_masks`.
    /// Caller MUST guarantee `em` was built for `tile = blk / self.tile_blocks`, `t_blk = blk - tile * self.tile_blocks`,
    /// and `exp` is a single-frame expiry mask (`exp[p] <= cnt[p]`). Returns `(new_start, paused_new)`.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::too_many_arguments,
        reason = "hot per-block bit-sliced kernel wrapper committing start_ring"
    )]
    pub(crate) fn record_block_tile_with_exp_em_acc_t<const TRACK_TILE: bool>(
        &mut self,
        blk: usize,
        t_blk: usize,
        rise: u64,
        fall: u64,
        exp: u64,
        now: FrameNumber,
        em: &EpochMasks,
        max_ring: usize,
        acc: &mut BsDeltaAcc,
    ) -> (u64, u64) {
        let (new_start, paused_new, _) = self.record_block_tile_no_store_acc_t::<TRACK_TILE>(
            blk, rise, fall, exp, now, em, max_ring, acc,
        );
        if new_start != 0 {
            self.store_starts_tile_fast(now, em, t_blk, new_start);
        }
        (new_start, paused_new)
    }

    /// Non-`tile_hist` wrapper around [`Self::record_block_tile_with_exp_em_acc_t`].
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::too_many_arguments,
        reason = "hot non-tile_hist per-block kernel wrapper"
    )]
    pub(crate) fn record_block_tile_with_exp_em_acc(
        &mut self,
        blk: usize,
        t_blk: usize,
        rise: u64,
        fall: u64,
        exp: u64,
        now: FrameNumber,
        em: &EpochMasks,
        max_ring: usize,
        acc: &mut BsDeltaAcc,
    ) -> (u64, u64) {
        self.record_block_tile_with_exp_em_acc_t::<false>(
            blk, t_blk, rise, fall, exp, now, em, max_ring, acc,
        )
    }

    /// Band-indexed wrapper around [`Self::record_block_tile_with_exp_em_acc_t`] for callers
    /// that hold a band-level [`EpochMasks`] (retargets `em` to `blk`'s tile when `num_tiles > 1`).
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        clippy::too_many_arguments,
        reason = "thin compatibility wrapper delegating to tile-local block recorder"
    )]
    pub(crate) fn record_block_with_exp_em_acc(
        &mut self,
        blk: usize,
        rise: u64,
        fall: u64,
        exp: u64,
        now: FrameNumber,
        em: &EpochMasks,
        max_ring: usize,
        acc: &mut BsDeltaAcc,
    ) -> (u64, u64) {
        let track = self.tile_hist_bpr != 0;
        if self.num_tiles <= 1 {
            if track {
                self.record_block_tile_with_exp_em_acc_t::<true>(
                    blk, blk, rise, fall, exp, now, em, max_ring, acc,
                )
            } else {
                self.record_block_tile_with_exp_em_acc_t::<false>(
                    blk, blk, rise, fall, exp, now, em, max_ring, acc,
                )
            }
        } else {
            let (tile, t_blk) = self.tile_pos(blk);
            let tem = em.with_tile(tile, self.tile_blocks, self.tile_bmp_words);
            if track {
                self.record_block_tile_with_exp_em_acc_t::<true>(
                    blk, t_blk, rise, fall, exp, now, &tem, max_ring, acc,
                )
            } else {
                self.record_block_tile_with_exp_em_acc_t::<false>(
                    blk, t_blk, rise, fall, exp, now, &tem, max_ring, acc,
                )
            }
        }
    }

    /// Pure-expiry single-frame block decrement (`rise == 0 && fall == 0 && exp != 0`),
    /// optionally maintaining `tile_hist` when `TRACK_TILE == true`.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "compact pure-expiry decrement avoids transition/pause/start_ring code in record_bs_tile"
    )]
    pub(crate) fn dec_block_exp_acc_t<const TRACK_TILE: bool>(
        &mut self,
        blk: usize,
        exp: u64,
        max_ring: usize,
        acc: &mut BsDeltaAcc,
    ) {
        debug_assert_eq!(TRACK_TILE, self.tile_hist_bpr != 0);
        if TRACK_TILE {
            let bpr = self.tile_hist_bpr;
            let bx = usize::from(self.tile_hist_bx[blk]);
            dec_and_accum_tile(
                &mut self.core[blk].cnt,
                exp,
                max_ring,
                &mut acc.delta,
                &mut self.tile_hist,
                bpr,
                bx,
                &mut self.tile_hist_dirty,
            );
        } else {
            dec_and_accum_acc(&mut self.core[blk].cnt, exp, max_ring, acc);
        }
    }

    /// Non-`tile_hist` pure-expiry single-frame block decrement.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "compact pure-expiry decrement wrapper for non-tile_hist counters"
    )]
    pub(crate) fn dec_block_exp_acc(
        &mut self,
        blk: usize,
        exp: u64,
        max_ring: usize,
        acc: &mut BsDeltaAcc,
    ) {
        self.dec_block_exp_acc_t::<false>(blk, exp, max_ring, acc);
    }

    /// Expires frames `old_wf..new_wf` across a tile `[blk0..blk1)` when there are zero transitions.
    pub(crate) fn expire_tile(
        &mut self,
        blk0: usize,
        blk1: usize,
        old_wf: FrameNumber,
        new_wf: FrameNumber,
        max_ring: usize,
        delta: &mut [i32; 11],
    ) {
        if self.tile_hist_bpr != 0 {
            self.expire_tile_t::<true>(blk0, blk1, old_wf, new_wf, max_ring, delta);
        } else {
            self.expire_tile_t::<false>(blk0, blk1, old_wf, new_wf, max_ring, delta);
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::too_many_lines,
        reason = "BS_RING_W == 64 fits u32, popcount <= 64 fits i32, monomorphized tile expiry with optional tile_hist"
    )]
    fn expire_tile_t<const TRACK_TILE: bool>(
        &mut self,
        blk0: usize,
        blk1: usize,
        old_wf: FrameNumber,
        new_wf: FrameNumber,
        max_ring: usize,
        delta: &mut [i32; 11],
    ) {
        if new_wf <= old_wf || blk0 >= blk1 {
            return;
        }
        let tb = self.tile_blocks;
        let tbw = self.tile_bmp_words;
        let tile0 = self.tile_of(blk0);
        let tile1 = self.tile_of(blk1 - 1);
        // Single-frame, single-tile fast path: test `slot_frame` and `tile_has_start` BEFORE
        // zeroing the 176 B `BsDecAcc` stack frame.
        if new_wf == old_wf + 1 {
            let slot = (old_wf as usize) & BS_RING_MASK;
            if self.slot_frame[slot] != old_wf {
                return;
            }
            if tbw == 1 && tile0 == tile1 {
                let tile_blk0 = tile0 * tb;
                let sub0 = blk0 - tile_blk0;
                let sub1 = blk1 - tile_blk0;
                let ts = tile0 * BS_RING_W + slot;
                let mut m = self.tile_has_start[ts];
                if sub0 > 0 {
                    m &= !0_u64 << sub0;
                }
                if sub1 < 64 {
                    m &= (1_u64 << sub1) - 1;
                }
                if m == 0 {
                    return;
                }
                let ring_base = ts * tb;
                let bpr = self.tile_hist_bpr;
                if TRACK_TILE {
                    while m != 0 {
                        let t_blk = m.trailing_zeros() as usize;
                        m &= m - 1;
                        let exp = self.start_ring[ring_base + t_blk];
                        if exp != 0 {
                            let blk = tile_blk0 + t_blk;
                            let bx = usize::from(self.tile_hist_bx[blk]);
                            dec_and_accum_tile(
                                &mut self.core[blk].cnt,
                                exp,
                                max_ring,
                                delta,
                                &mut self.tile_hist,
                                bpr,
                                bx,
                                &mut self.tile_hist_dirty,
                            );
                        }
                    }
                } else {
                    let mut acc = BsDecAcc::ZERO;
                    let mut any_exp = false;
                    while m != 0 {
                        let t_blk = m.trailing_zeros() as usize;
                        m &= m - 1;
                        let exp = self.start_ring[ring_base + t_blk];
                        if exp != 0 {
                            any_exp = true;
                            dec_and_accum_raw(
                                &mut self.core[tile_blk0 + t_blk].cnt,
                                exp,
                                max_ring,
                                &mut acc.dec,
                                &mut acc.delta,
                            );
                        }
                    }
                    if any_exp {
                        acc.flush_into(delta);
                    }
                }
                return;
            }
        }
        if new_wf.saturating_sub(old_wf) >= BS_RING_W as u32 {
            let bpr = self.tile_hist_bpr;
            for blk in blk0..blk1 {
                let c = &mut self.core[blk].cnt;
                let any = c[0] | c[1] | c[2] | c[3] | c[4] | c[5];
                if any != 0 {
                    let bx = if TRACK_TILE {
                        usize::from(self.tile_hist_bx[blk])
                    } else {
                        0
                    };
                    for p in 0..max_ring.min(11) {
                        let m = cnt_ge_mask(c, p + 1);
                        if m != 0 {
                            if TRACK_TILE && p < 7 {
                                update_tile_level::<false>(
                                    &mut self.tile_hist,
                                    bpr,
                                    bx,
                                    &mut self.tile_hist_dirty,
                                    p,
                                    m,
                                    delta,
                                );
                            } else {
                                delta[p] -= m.count_ones() as i32;
                            }
                        }
                    }
                    *c = [0; 6];
                }
            }
            return;
        }
        let bpr = self.tile_hist_bpr;
        let mut acc = BsDecAcc::ZERO;
        let mut any_exp = false;
        for f in old_wf..new_wf {
            let slot = (f as usize) & BS_RING_MASK;
            if self.slot_frame[slot] != f {
                continue;
            }
            for tile in tile0..=tile1 {
                let tile_blk0 = tile * tb;
                let sub0 = blk0.max(tile_blk0) - tile_blk0;
                let sub1 = blk1.min(tile_blk0 + tb) - tile_blk0;
                let ts = tile * BS_RING_W + slot;
                let bmp_base = ts * tbw;
                let ring_base = ts * tb;
                if tbw == 1 {
                    let mut m = self.tile_has_start[bmp_base];
                    if m == 0 {
                        continue;
                    }
                    if sub0 > 0 {
                        m &= !0_u64 << sub0;
                    }
                    if sub1 < 64 {
                        m &= (1_u64 << sub1) - 1;
                    }
                    while m != 0 {
                        let t_blk = m.trailing_zeros() as usize;
                        m &= m - 1;
                        let exp = self.start_ring[ring_base + t_blk];
                        if exp != 0 {
                            let blk = tile_blk0 + t_blk;
                            if TRACK_TILE {
                                let bx = usize::from(self.tile_hist_bx[blk]);
                                dec_and_accum_tile(
                                    &mut self.core[blk].cnt,
                                    exp,
                                    max_ring,
                                    delta,
                                    &mut self.tile_hist,
                                    bpr,
                                    bx,
                                    &mut self.tile_hist_dirty,
                                );
                            } else {
                                any_exp = true;
                                dec_and_accum_raw(
                                    &mut self.core[blk].cnt,
                                    exp,
                                    max_ring,
                                    &mut acc.dec,
                                    &mut acc.delta,
                                );
                            }
                        }
                    }
                } else {
                    let tw0 = sub0 >> 6;
                    let tw1 = (sub1 - 1) >> 6;
                    for tw in tw0..=tw1 {
                        let mut m = self.tile_has_start[bmp_base + tw];
                        if m == 0 {
                            continue;
                        }
                        let ws = tw * 64;
                        if sub0 > ws {
                            m &= !0_u64 << (sub0 - ws);
                        }
                        if sub1 < ws + 64 {
                            m &= (1_u64 << (sub1 - ws)) - 1;
                        }
                        while m != 0 {
                            let bit = m.trailing_zeros() as usize;
                            m &= m - 1;
                            let t_blk = ws + bit;
                            let exp = self.start_ring[ring_base + t_blk];
                            if exp != 0 {
                                let blk = tile_blk0 + t_blk;
                                if TRACK_TILE {
                                    let bx = usize::from(self.tile_hist_bx[blk]);
                                    dec_and_accum_tile(
                                        &mut self.core[blk].cnt,
                                        exp,
                                        max_ring,
                                        delta,
                                        &mut self.tile_hist,
                                        bpr,
                                        bx,
                                        &mut self.tile_hist_dirty,
                                    );
                                } else {
                                    any_exp = true;
                                    dec_and_accum_raw(
                                        &mut self.core[blk].cnt,
                                        exp,
                                        max_ring,
                                        &mut acc.dec,
                                        &mut acc.delta,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        if any_exp {
            acc.flush_into(delta);
        }
    }

    /// Returns bitmask of pixels in `blk` that have a paused run inside `[target_wf, target_frame]`,
    /// reading `pause_cur` in O(1) when stepped by [`BandCntWalker`].
    #[inline]
    pub(crate) fn paused_in_win_mask_with_cur(
        &self,
        blk: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        pause_cur: Option<&[([u64; 6], FrameNumber)]>,
    ) -> u64 {
        if self.band_newest_pause < target_wf || self.pause_blocks.is_empty() {
            return 0;
        }
        let core = &self.core[blk];
        if core.blk_newest_pause < target_wf || core.pause_any == 0 {
            return 0;
        }
        let (pb_off, pb_epoch) = if let Some(cur) = pause_cur {
            cur[blk]
        } else if target_frame < self.pause_undo_max_frame
            && (self.pause_undo_blk_overflow
                || (blk < 512 && ((self.pause_undo_blk_bmp[blk >> 6] >> (blk & 63)) & 1) != 0))
        {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "band block index fits in u16"
            )]
            let blk_u16 = blk as u16;
            self.pause_undo
                .iter()
                .find(|u| u.blk == blk_u16 && u.write_frame > target_frame)
                .map_or((self.pause_blocks[blk], self.band_epoch), |u| {
                    (u.old, u.old_epoch)
                })
        } else {
            (self.pause_blocks[blk], self.band_epoch)
        };
        if pb_epoch == 0 {
            return 0;
        }
        let ge_lo = if target_wf <= pb_epoch {
            ge_u6(&pb_off, 1)
        } else {
            let lo_off = target_wf - pb_epoch + 1;
            if lo_off <= 63 {
                ge_u6(&pb_off, lo_off)
            } else {
                0
            }
        };
        if ge_lo == 0 {
            return 0;
        }
        if target_frame >= core.blk_newest_pause {
            return ge_lo;
        }
        if target_frame < pb_epoch {
            return 0;
        }
        let hi_off = target_frame - pb_epoch + 1;
        if hi_off >= 63 {
            ge_lo
        } else {
            ge_lo & !ge_u6(&pb_off, hi_off + 1)
        }
    }

    /// Returns bitmask of pixels in `blk` that have a paused run inside `[target_wf, target_frame]`.
    #[inline]
    pub(crate) fn paused_in_win_mask(
        &self,
        blk: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> u64 {
        self.paused_in_win_mask_with_cur(blk, target_frame, target_wf, None)
    }

    /// Reconstructs exact 6-bit `cnt` for block `blk` over `[target_wf, target_frame]`
    /// given `self.core[blk].cnt` covers `[cur_wf, last_now]` (`target_frame <= last_now`).
    #[inline]
    pub(crate) fn cnt_at_frame_block(
        &self,
        blk: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> [u64; 6] {
        let mut cnt = self.core[blk].cnt;
        if target_frame == self.last_now && target_wf == self.cur_wf {
            return cnt;
        }
        if target_frame < self.last_now {
            let dec_lo = (target_frame + 1).max(self.cur_wf);
            for t in dec_lo..=self.last_now {
                let s = self.starts_at(t, blk);
                if s != 0 {
                    dec_u6(&mut cnt, s);
                }
            }
        }
        if target_wf < self.cur_wf {
            let upper = self.cur_wf.min(target_frame.saturating_add(1));
            for t in target_wf..upper {
                let s = self.starts_at(t, blk);
                if s != 0 {
                    inc_u6(&mut cnt, s);
                }
            }
        } else if target_wf > self.cur_wf {
            let dec_hi = target_wf.min(self.last_now.saturating_add(1));
            for t in self.cur_wf..dec_hi {
                let s = self.starts_at(t, blk);
                if s != 0 {
                    dec_u6(&mut cnt, s);
                }
            }
        }
        cnt
    }

    /// Pre-collects active historical decrement and increment ring slots once per band for
    /// exact `k_inc` upper-bound block pruning and tile-local reconstruction.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "slot < BS_RING_W = 64 fits u8"
    )]
    pub(crate) fn build_delta_plan(
        &self,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> BandDeltaPlan {
        let total_tbw = self.num_tiles * self.tile_bmp_words;
        let mut dp = BandDeltaPlan {
            dec_len: 0,
            dec_slots: [0; BS_RING_W],
            inc_len: 0,
            inc_slots: [0; BS_RING_W],
            dec_any: [0; 16],
            inc_any: [0; 16],
            fast_bmp: total_tbw <= 16,
        };
        if target_frame == self.last_now && target_wf == self.cur_wf {
            return dp;
        }
        let tbw = self.tile_bmp_words;
        if target_frame < self.last_now {
            let dec_lo = (target_frame + 1).max(self.cur_wf);
            for t in dec_lo..=self.last_now {
                let slot = (t as usize) & BS_RING_MASK;
                if self.slot_frame[slot] == t {
                    dp.dec_slots[dp.dec_len] = slot as u8;
                    dp.dec_len += 1;
                    if dp.fast_bmp {
                        for tile in 0..self.num_tiles {
                            let bb = (tile * BS_RING_W + slot) * tbw;
                            for tw in 0..tbw {
                                dp.dec_any[tile * tbw + tw] |= self.tile_has_start[bb + tw];
                            }
                        }
                    }
                }
            }
        }
        if target_wf < self.cur_wf {
            let upper = self.cur_wf.min(target_frame.saturating_add(1));
            for t in target_wf..upper {
                let slot = (t as usize) & BS_RING_MASK;
                if self.slot_frame[slot] == t {
                    dp.inc_slots[dp.inc_len] = slot as u8;
                    dp.inc_len += 1;
                    if dp.fast_bmp {
                        for tile in 0..self.num_tiles {
                            let bb = (tile * BS_RING_W + slot) * tbw;
                            for tw in 0..tbw {
                                dp.inc_any[tile * tbw + tw] |= self.tile_has_start[bb + tw];
                            }
                        }
                    }
                }
            }
        } else if target_wf > self.cur_wf {
            let dec_hi = target_wf.min(self.last_now.saturating_add(1));
            for t in self.cur_wf..dec_hi {
                let slot = (t as usize) & BS_RING_MASK;
                if self.slot_frame[slot] == t {
                    dp.dec_slots[dp.dec_len] = slot as u8;
                    dp.dec_len += 1;
                    if dp.fast_bmp {
                        for tile in 0..self.num_tiles {
                            let bb = (tile * BS_RING_W + slot) * tbw;
                            for tw in 0..tbw {
                                dp.dec_any[tile * tbw + tw] |= self.tile_has_start[bb + tw];
                            }
                        }
                    }
                }
            }
        }
        dp
    }

    /// Reconstructs exact `(cnt, active_mask)` for block `blk` against `thresh` using a
    /// precomputed [`BandDeltaPlan`], returning `None` immediately when no pixel in `blk`
    /// can reach `thresh`.
    #[inline]
    pub(crate) fn cnt_at_frame_block_ge_with_plan(
        &self,
        blk: usize,
        dp: &BandDeltaPlan,
        thresh: usize,
    ) -> Option<([u64; 6], u64)> {
        let mut cnt = self.core[blk].cnt;
        if dp.dec_len != 0 || dp.inc_len != 0 {
            let (tile, t_blk) = self.tile_pos(blk);
            let tb = self.tile_blocks;
            let tbw = self.tile_bmp_words;
            let tw = t_blk >> 6;
            let tbit = 1_u64 << (t_blk & 63);
            let any_idx = tile * tbw + tw;
            let tile_bmp0 = tile * BS_RING_W * tbw + tw;
            let tile_ring0 = tile * BS_RING_W * tb + t_blk;
            let has_inc = !dp.fast_bmp || (dp.inc_any[any_idx] & tbit) != 0;
            if has_inc {
                let mut k_inc = 0_usize;
                for i in 0..dp.inc_len {
                    let sl = usize::from(dp.inc_slots[i]);
                    if (self.tile_has_start[tile_bmp0 + sl * tbw] & tbit) != 0 {
                        k_inc += 1;
                    }
                }
                if k_inc < thresh && cnt_ge_mask(&cnt, thresh - k_inc) == 0 {
                    return None;
                }
            } else if cnt_ge_mask(&cnt, thresh) == 0 {
                return None;
            }
            let has_dec = !dp.fast_bmp || (dp.dec_any[any_idx] & tbit) != 0;
            if has_dec {
                for i in 0..dp.dec_len {
                    let sl = usize::from(dp.dec_slots[i]);
                    if (self.tile_has_start[tile_bmp0 + sl * tbw] & tbit) != 0 {
                        let s = self.start_ring[tile_ring0 + sl * tb];
                        if s != 0 {
                            dec_u6(&mut cnt, s);
                        }
                    }
                }
            }
            if has_inc {
                for i in 0..dp.inc_len {
                    let sl = usize::from(dp.inc_slots[i]);
                    if (self.tile_has_start[tile_bmp0 + sl * tbw] & tbit) != 0 {
                        let s = self.start_ring[tile_ring0 + sl * tb];
                        if s != 0 {
                            inc_u6(&mut cnt, s);
                        }
                    }
                }
            }
        }
        let active = cnt_ge_mask(&cnt, thresh);
        (active != 0).then_some((cnt, active))
    }

    /// Returns the 64-bit active pixel mask (`>= thresh`) for `blk` under `dp` (0 if none).
    #[inline]
    pub(crate) fn active_mask_with_plan(
        &self,
        blk: usize,
        dp: &BandDeltaPlan,
        thresh: usize,
    ) -> u64 {
        self.cnt_at_frame_block_ge_with_plan(blk, dp, thresh)
            .map_or(0, |(_, active)| active)
    }

    /// Bit-parallel Ofcom leading-edges close-pair evaluation for block `blk` over `[target_wf, target_frame]`.
    /// Returns `(edges_kept_mask, edges_wo_kept_mask)` subset of `active_mask`.
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "block index, bit-sliced counts, active/wo/paused masks, window bounds, and edge frames"
    )]
    pub(crate) fn close_edges_masks(
        &self,
        blk: usize,
        cnt: &[u64; 6],
        active_mask: u64,
        wo_mask: u64,
        paused_in_win: u64,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        ef: u32,
    ) -> (u64, u64) {
        let slots = self.build_close_window_slots(target_frame, target_wf);
        self.close_edges_masks_with_slots(
            blk,
            cnt,
            active_mask,
            wo_mask,
            paused_in_win,
            target_frame,
            target_wf,
            ef,
            &slots,
        )
    }

    /// Precomputes active ring slots for `[target_wf, target_frame]` once per band so
    /// `close_edges_masks_with_slots` executes zero `slot_frame` checks per block.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "slot < BS_RING_W = 64 fits u8"
    )]
    pub(crate) fn build_close_window_slots(
        &self,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> CloseWindowSlots {
        let d = target_frame.saturating_sub(target_wf);
        let span = (d as usize + 1).min(BS_RING_W);
        let mut slots = CloseWindowSlots {
            span,
            has_slot: [false; BS_RING_W],
            slot: [0; BS_RING_W],
            frame: [0; BS_RING_W],
        };
        for step in 0..span {
            let t = target_frame - step as u32;
            let s = (t as usize) & BS_RING_MASK;
            if self.slot_frame[s] == t {
                slots.has_slot[step] = true;
                slots.slot[step] = s as u8;
                slots.frame[step] = t;
            }
        }
        slots
    }

    /// Fast sparse, Parity-0-pigeonhole, early-exit close-pair evaluation using precomputed band slots.
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "thin wrapper forwarding to close_edges_masks_with_slots_cur"
    )]
    pub(crate) fn close_edges_masks_with_slots(
        &self,
        blk: usize,
        cnt: &[u64; 6],
        active_mask: u64,
        wo_mask: u64,
        paused_in_win: u64,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        ef: u32,
        slots: &CloseWindowSlots,
    ) -> (u64, u64) {
        self.close_edges_masks_with_slots_cur(
            blk,
            cnt,
            active_mask,
            wo_mask,
            paused_in_win,
            target_frame,
            target_wf,
            ef,
            slots,
            None,
        )
    }

    /// Like [`Self::close_edges_masks_with_slots`], reading optional O(1) [`BandCntWalker::pause_cur`].
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "compact sparse-history close-pair evaluator with fast non-paused Parity-0 pigeonhole path"
    )]
    pub(crate) fn close_edges_masks_with_slots_cur(
        &self,
        blk: usize,
        cnt: &[u64; 6],
        active_mask: u64,
        wo_mask: u64,
        paused_in_win: u64,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        ef: u32,
        slots: &CloseWindowSlots,
        pause_cur: Option<&[([u64; 6], FrameNumber)]>,
    ) -> (u64, u64) {
        let d = target_frame.saturating_sub(target_wf);
        let pigeon = if 3 * ef >= d {
            let ge8 = cnt_ge_mask(cnt, 8);
            let ge9 = cnt_ge_mask(cnt, 9);
            (ge8 & !paused_in_win) | ge9
        } else {
            0
        };
        let need = active_mask & !pigeon;
        if need == 0 {
            return (active_mask, wo_mask);
        }

        let ef_usize = ef as usize;
        let bw = blk >> 6;
        let bbit = 1_u64 << (blk & 63);
        let (tile, t_blk) = self.tile_pos(blk);
        let tb = self.tile_blocks;
        let tbw = self.tile_bmp_words;
        let tw = t_blk >> 6;
        let tbit = 1_u64 << (t_blk & 63);
        let tile_bmp0 = tile * BS_RING_W * tbw + tw;
        let tile_ring0 = tile * BS_RING_W * tb + t_blk;
        let need_paused = need & paused_in_win;
        let p0_guaranteed = 3 * ef > d;

        // Fast path (~95%+ of blocks at 25/30/50/60 fps): Parity 0 is guaranteed by pigeonhole
        // (4 runs of Parity 0 in `0..=d < 3*ef`), and no pixel in `need` is paused. Track ONLY
        // Parity 1 with compact non-zero history (zero 1 KiB memset) and early-exit on resolution.
        if p0_guaranteed && need_paused == 0 {
            let mut nz_step = [0_u8; BS_RING_W];
            let mut nz_p1 = [0_u64; BS_RING_W];
            let mut nz_len = 0_usize;
            let mut tail = 0_usize;
            let mut parity = 0_u64;
            let mut close_p1 = 0_u64;

            for step in 0..slots.span {
                if !slots.has_slot[step] {
                    continue;
                }
                let sl = usize::from(slots.slot[step]);
                if (self.tile_has_start[tile_bmp0 + sl * tbw] & tbit) == 0 {
                    continue;
                }
                let s = self.start_ring[tile_ring0 + sl * tb] & need;
                if s == 0 {
                    continue;
                }
                let s_p1 = s & parity;
                parity ^= s;
                if s_p1 != 0 {
                    if nz_len != 0 {
                        while tail < nz_len && usize::from(nz_step[tail]) + ef_usize <= step {
                            tail += 1;
                        }
                        let mut rec1 = 0_u64;
                        for &w in &nz_p1[tail..nz_len] {
                            rec1 |= w;
                        }
                        let hit1 = s_p1 & rec1;
                        if hit1 != 0 {
                            close_p1 |= hit1;
                            if (need & !close_p1) == 0 {
                                break;
                            }
                        }
                    }
                    #[expect(clippy::cast_possible_truncation, reason = "step < BS_RING_W = 64")]
                    {
                        nz_step[nz_len] = step as u8;
                    }
                    nz_p1[nz_len] = s_p1;
                    nz_len += 1;
                }
            }
            let keep = (active_mask & pigeon) | (need & close_p1);
            let keep_wo = (wo_mask & pigeon) | (wo_mask & need & close_p1);
            return (keep, keep_wo);
        }

        // General path: compact non-zero history + O(1) pause_cur / pause_undo bitmap + early exit.
        let pb: Option<([u64; 6], FrameNumber)> =
            if need_paused != 0 && !self.pause_blocks.is_empty() {
                if let Some(cur) = pause_cur {
                    Some(cur[blk])
                } else if target_frame < self.pause_undo_max_frame
                    && (self.pause_undo_blk_overflow
                        || (blk < 512 && ((self.pause_undo_blk_bmp[bw] & bbit) != 0)))
                {
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "band block index fits in u16"
                    )]
                    let blk_u16 = blk as u16;
                    Some(
                        self.pause_undo
                            .iter()
                            .find(|u| u.blk == blk_u16 && u.write_frame > target_frame)
                            .map_or((self.pause_blocks[blk], self.band_epoch), |u| {
                                (u.old, u.old_epoch)
                            }),
                    )
                } else {
                    Some((self.pause_blocks[blk], self.band_epoch))
                }
            } else {
                None
            };

        let mut nz_step = [0_u8; BS_RING_W];
        let mut nz_p0 = [0_u64; BS_RING_W];
        let mut nz_p1 = [0_u64; BS_RING_W];
        let mut nz_len = 0_usize;
        let mut tail = 0_usize;
        let mut parity = 0_u64;
        let mut close_p0 = if p0_guaranteed {
            need & !need_paused
        } else {
            0
        };
        let mut close_p1 = 0_u64;
        let mut close_wo_p0 = close_p0;
        let mut close_wo_p1 = 0_u64;

        for step in 0..slots.span {
            if !slots.has_slot[step] {
                continue;
            }
            let sl = usize::from(slots.slot[step]);
            if (self.tile_has_start[tile_bmp0 + sl * tbw] & tbit) == 0 {
                continue;
            }
            let s = self.start_ring[tile_ring0 + sl * tb] & need;
            if s == 0 {
                continue;
            }
            let s_p0 = s & !parity;
            let s_p1 = s & parity;
            parity ^= s;

            if nz_len != 0 {
                while tail < nz_len && usize::from(nz_step[tail]) + ef_usize <= step {
                    tail += 1;
                }
                let mut rec0 = 0_u64;
                let mut rec1 = 0_u64;
                for j in tail..nz_len {
                    rec0 |= nz_p0[j];
                    rec1 |= nz_p1[j];
                }
                let hit0 = s_p0 & rec0;
                let hit1 = s_p1 & rec1;
                close_p0 |= hit0;
                close_p1 |= hit1;

                if (hit0 | hit1) != 0 {
                    let t = slots.frame[step];
                    let not_paused_here = if let Some((ref p_off, p_epoch)) = pb
                        && need_paused != 0
                        && p_epoch != 0
                        && t >= p_epoch
                    {
                        let off = t - p_epoch + 1;
                        if off <= 63 {
                            !(need_paused & cnt_eq_mask(p_off, off as usize))
                        } else {
                            !0_u64
                        }
                    } else {
                        !0_u64
                    };
                    close_wo_p0 |= hit0 & not_paused_here;
                    close_wo_p1 |= hit1 & not_paused_here;
                    let done = (close_p0 & close_p1 & !need_paused)
                        | (close_wo_p0 & close_wo_p1 & need_paused);
                    if (need & !done) == 0 {
                        break;
                    }
                }
            }
            #[expect(clippy::cast_possible_truncation, reason = "step < BS_RING_W = 64")]
            {
                nz_step[nz_len] = step as u8;
            }
            nz_p0[nz_len] = s_p0;
            nz_p1[nz_len] = s_p1;
            nz_len += 1;
        }
        let edges_ok = (active_mask & pigeon) | (need & close_p0 & close_p1);
        let edges_wo_ok = (wo_mask & pigeon) | (wo_mask & need & close_wo_p0 & close_wo_p1);
        (edges_ok, edges_wo_ok)
    }

    /// Updates NHK `tier_since[0..4]` for pixels in `active_mask` on block `blk`.
    #[expect(
        clippy::too_many_arguments,
        reason = "exact bit-sliced equivalent of counting.rs update_since_hist"
    )]
    pub(crate) fn update_since_block(
        &self,
        blk: usize,
        ring: usize,
        cnt: &[u64; 6],
        active_mask: u64,
        wo_mask: u64,
        paused_in_win: u64,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        tier_since: &mut [Option<Since>; 4],
        since_saturated: &mut bool,
    ) {
        if *since_saturated || active_mask == 0 {
            return;
        }
        let ge_ring = cnt_ge_mask(cnt, ring);
        let ge_ring1 = cnt_ge_mask(cnt, ring + 1);
        let ring_full_m = active_mask & ge_ring;
        let non_full_m = active_mask & !ge_ring;

        // 1. Pixels with `active_runs >= ring` (`ring_full = true`):
        //    - `tier_since[0]` gets `(target_wf, true)` immediately!
        //    - `tier_since[1]` gets `(target_wf, true)` if any pixel in `wo_mask & ge_ring` has
        //      `!(paused && active_runs == ring)` i.e. `wo_mask & (ge_ring1 | (ge_ring & !paused_in_win))`!
        if ring_full_m != 0 {
            merge_since(&mut tier_since[0], target_wf, true);
            let wo_full = wo_mask & (ge_ring1 | (ge_ring & !paused_in_win));
            if wo_full != 0 {
                merge_since(&mut tier_since[1], target_wf, true);
            }
            // Find `oldest_frame` = frame of rank `ring - 1` (0-indexed from newest) for `ring_full_m`,
            // walking backward from `target_frame` down to `target_wf` (needed for `tier_since[2]`
            // and `tier_since[3]`, and for `wo_full`!).
            let mut rem = ring_full_m;
            let mut rank_cnt = [0_u64; 6];
            let mut oldest_t = target_frame;
            let mut any_wo_full_hit = false;
            for t in (target_wf..=target_frame).rev() {
                let s = self.starts_at(t, blk) & rem;
                if s == 0 {
                    continue;
                }
                inc_u6(&mut rank_cnt, s);
                let reached = cnt_ge_mask(&rank_cnt, ring) & rem;
                if reached != 0 {
                    oldest_t = t;
                    if (reached & wo_full) != 0 {
                        any_wo_full_hit = true;
                        merge_since(&mut tier_since[3], t, true);
                    }
                    rem &= !reached;
                    if rem == 0 {
                        break;
                    }
                }
            }
            merge_since(&mut tier_since[2], oldest_t, true);
            let _ = any_wo_full_hit;
        }

        // 2. Pixels with `active_runs < ring` (`non_full_m`): oldest start in `[target_wf..=target_frame]`.
        if non_full_m != 0 {
            let wo_non_full_no_pause = wo_mask & non_full_m & !paused_in_win;
            for t in target_wf..=target_frame {
                let s = self.starts_at(t, blk) & non_full_m;
                if s != 0 {
                    merge_since(&mut tier_since[0], t, false);
                    merge_since(&mut tier_since[2], t, false);
                    if (s & wo_non_full_no_pause) != 0 {
                        merge_since(&mut tier_since[1], t, false);
                        merge_since(&mut tier_since[3], t, false);
                    }
                    break;
                }
            }
            // If `wo_non_full_no_pause` didn't hit at the very first `t` above, find its first `t`.
            if wo_non_full_no_pause != 0 {
                for t in target_wf..=target_frame {
                    let s = self.starts_at(t, blk) & wo_non_full_no_pause;
                    if s != 0 {
                        merge_since(&mut tier_since[1], t, false);
                        merge_since(&mut tier_since[3], t, false);
                        break;
                    }
                }
            }
        }

        // 3. Pixels in `wo_mask` with `paused_in_win && active_runs <= ring`:
        //    Their `dated` frame is the SECOND oldest run in `[target_wf..=target_frame]`!
        let wo_skip_first = wo_mask & paused_in_win & !ge_ring1;
        if wo_skip_first != 0 {
            let mut seen_first = 0_u64;
            for t in target_wf..=target_frame {
                let s = self.starts_at(t, blk) & wo_skip_first;
                if s == 0 {
                    continue;
                }
                let second = s & seen_first;
                if second != 0 {
                    merge_since(&mut tier_since[1], t, false);
                    merge_since(&mut tier_since[3], t, false);
                    break;
                }
                seen_first |= s;
            }
        }

        if tier_since
            .iter()
            .all(|s| matches!(s, Some(v) if v.frame == target_wf && v.ring_was_full))
        {
            *since_saturated = true;
        }
    }

    /// Zero-`imul` variant of [`Self::update_since_block`] using precomputed [`CloseWindowSlots`],
    /// skipping loops whose target `tier_since` slots are already saturated at `target_wf`.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "exact bit-sliced tier_since evaluation with precomputed CloseWindowSlots"
    )]
    pub(crate) fn update_since_block_with_slots(
        &self,
        blk: usize,
        ring: usize,
        cnt: &[u64; 6],
        active_mask: u64,
        wo_mask: u64,
        paused_in_win: u64,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        slots: &CloseWindowSlots,
        tier_since: &mut [Option<Since>; 4],
        since_saturated: &mut bool,
    ) {
        if *since_saturated || active_mask == 0 {
            return;
        }
        if target_frame.saturating_sub(target_wf) as usize >= BS_RING_W {
            self.update_since_block(
                blk,
                ring,
                cnt,
                active_mask,
                wo_mask,
                paused_in_win,
                target_frame,
                target_wf,
                tier_since,
                since_saturated,
            );
            return;
        }
        let (tile, t_blk) = self.tile_pos(blk);
        let tb = self.tile_blocks;
        let tbw = self.tile_bmp_words;
        let tw = t_blk >> 6;
        let tbit = 1_u64 << (t_blk & 63);
        let tile_bmp0 = tile * BS_RING_W * tbw + tw;
        let tile_ring0 = tile * BS_RING_W * tb + t_blk;
        let ge_ring = cnt_ge_mask(cnt, ring);
        let ge_ring1 = cnt_ge_mask(cnt, ring + 1);
        let ring_full_m = active_mask & ge_ring;
        let non_full_m = active_mask & !ge_ring;

        // 1. Pixels with `active_runs >= ring` (`ring_full = true`).
        if ring_full_m != 0 {
            merge_since(&mut tier_since[0], target_wf, true);
            let wo_full = wo_mask & (ge_ring1 | (ge_ring & !paused_in_win));
            if wo_full != 0 {
                merge_since(&mut tier_since[1], target_wf, true);
            }
            let s2_sat =
                matches!(tier_since[2], Some(v) if v.frame == target_wf && v.ring_was_full);
            let s3_sat = wo_full == 0
                || matches!(tier_since[3], Some(v) if v.frame == target_wf && v.ring_was_full);
            if !s2_sat || !s3_sat {
                let mut rem = ring_full_m;
                let mut rank_cnt = [0_u64; 6];
                let mut oldest_t = target_frame;
                for step in 0..slots.span {
                    if !slots.has_slot[step] {
                        continue;
                    }
                    let sl = usize::from(slots.slot[step]);
                    if (self.tile_has_start[tile_bmp0 + sl * tbw] & tbit) == 0 {
                        continue;
                    }
                    let s = self.start_ring[tile_ring0 + sl * tb] & rem;
                    if s == 0 {
                        continue;
                    }
                    inc_u6(&mut rank_cnt, s);
                    let reached = cnt_ge_mask(&rank_cnt, ring) & rem;
                    if reached != 0 {
                        let t = slots.frame[step];
                        oldest_t = t;
                        if (reached & wo_full) != 0 {
                            merge_since(&mut tier_since[3], t, true);
                        }
                        rem &= !reached;
                        if rem == 0 {
                            break;
                        }
                    }
                }
                merge_since(&mut tier_since[2], oldest_t, true);
            }
        }

        // 2. Pixels with `active_runs < ring` (`non_full_m`): oldest start in `[target_wf..=target_frame]`.
        if non_full_m != 0 {
            let wo_non_full_no_pause = wo_mask & non_full_m & !paused_in_win;
            let need_02 = !(matches!(tier_since[0], Some(v) if v.frame == target_wf)
                && matches!(tier_since[2], Some(v) if v.frame == target_wf));
            let need_13 = wo_non_full_no_pause != 0
                && !(matches!(tier_since[1], Some(v) if v.frame == target_wf)
                    && matches!(tier_since[3], Some(v) if v.frame == target_wf));
            let mut found_13 = !need_13;
            if need_02 {
                let stop_t = match (tier_since[0], tier_since[2]) {
                    (Some(a), Some(b)) => a.frame.max(b.frame),
                    _ => FrameNumber::MAX,
                };
                for step in (0..slots.span).rev() {
                    if !slots.has_slot[step] {
                        continue;
                    }
                    let sl = usize::from(slots.slot[step]);
                    if (self.tile_has_start[tile_bmp0 + sl * tbw] & tbit) == 0 {
                        continue;
                    }
                    let t = slots.frame[step];
                    if t >= stop_t && found_13 {
                        break;
                    }
                    let s = self.start_ring[tile_ring0 + sl * tb] & non_full_m;
                    if s != 0 {
                        merge_since(&mut tier_since[0], t, false);
                        merge_since(&mut tier_since[2], t, false);
                        if !found_13 && (s & wo_non_full_no_pause) != 0 {
                            merge_since(&mut tier_since[1], t, false);
                            merge_since(&mut tier_since[3], t, false);
                            found_13 = true;
                        }
                        break;
                    }
                }
            }
            if !found_13 {
                let stop_t = match (tier_since[1], tier_since[3]) {
                    (Some(a), Some(b)) => a.frame.max(b.frame),
                    _ => FrameNumber::MAX,
                };
                for step in (0..slots.span).rev() {
                    if !slots.has_slot[step] {
                        continue;
                    }
                    let sl = usize::from(slots.slot[step]);
                    if (self.tile_has_start[tile_bmp0 + sl * tbw] & tbit) == 0 {
                        continue;
                    }
                    let t = slots.frame[step];
                    if t >= stop_t {
                        break;
                    }
                    let s = self.start_ring[tile_ring0 + sl * tb] & wo_non_full_no_pause;
                    if s != 0 {
                        merge_since(&mut tier_since[1], t, false);
                        merge_since(&mut tier_since[3], t, false);
                        break;
                    }
                }
            }
        }

        // 3. Pixels in `wo_mask` with `paused_in_win && active_runs <= ring`.
        let wo_skip_first = wo_mask & paused_in_win & !ge_ring1;
        if wo_skip_first != 0
            && !(matches!(tier_since[1], Some(v) if v.frame == target_wf)
                && matches!(tier_since[3], Some(v) if v.frame == target_wf))
        {
            let stop_t = match (tier_since[1], tier_since[3]) {
                (Some(a), Some(b)) => a.frame.max(b.frame),
                _ => FrameNumber::MAX,
            };
            let mut seen_first = 0_u64;
            for step in (0..slots.span).rev() {
                if !slots.has_slot[step] {
                    continue;
                }
                let sl = usize::from(slots.slot[step]);
                if (self.tile_has_start[tile_bmp0 + sl * tbw] & tbit) == 0 {
                    continue;
                }
                let t = slots.frame[step];
                if t >= stop_t {
                    break;
                }
                let s = self.start_ring[tile_ring0 + sl * tb] & wo_skip_first;
                if s == 0 {
                    continue;
                }
                let second = s & seen_first;
                if second != 0 {
                    merge_since(&mut tier_since[1], t, false);
                    merge_since(&mut tier_since[3], t, false);
                    break;
                }
                seen_first |= s;
            }
        }

        if tier_since
            .iter()
            .all(|s| matches!(s, Some(v) if v.frame == target_wf && v.ring_was_full))
        {
            *since_saturated = true;
        }
    }

    /// Finds the start frame of pixel `(blk, bit)`'s newest run (`<= now`) by scanning
    /// `start_ring` backward from `now` down to `now.saturating_sub(63)`.
    /// Returns `(start_frame, started_after_a_pause)` if found within the 64-frame ring.
    #[inline]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "BS_RING_W == 64 fits in u32"
    )]
    pub(crate) fn find_current_run(
        &self,
        blk: usize,
        bit: usize,
        now: FrameNumber,
    ) -> Option<(FrameNumber, bool)> {
        let min_f = now.saturating_sub(BS_RING_W as u32 - 1).max(1);
        for t in (min_f..=now).rev() {
            if (self.starts_at(t, blk) >> bit) & 1 != 0 {
                let paused = if self.core[blk].blk_newest_pause >= t
                    && ((self.core[blk].pause_any >> bit) & 1) != 0
                    && !self.pause_blocks.is_empty()
                {
                    let pb = &self.pause_blocks[blk];
                    if self.band_epoch != 0 && t >= self.band_epoch {
                        let off = t - self.band_epoch + 1;
                        off <= 63 && extract_u6(pb, bit) == off
                    } else {
                        false
                    }
                } else {
                    false
                };
                return Some((t, paused));
            }
        }
        None
    }

    /// Scans `start_ring` backward ONCE from `now` down to `min_frame` (clamped to the 64-frame
    /// ring) for all pixels in `mask`, invoking `f(run_frame, hit_mask, paused_mask)` for each
    /// frame where at least one unresolved pixel started its current run.
    #[inline]
    pub(crate) fn for_each_current_run_mask(
        &self,
        blk: usize,
        mut rem: u64,
        now: FrameNumber,
        min_frame: FrameNumber,
        mut f: impl FnMut(FrameNumber, u64, u64),
    ) {
        const { assert!(BS_RING_W == 64) };
        let lo = now.saturating_sub(63).max(1).max(min_frame);
        if lo > now || rem == 0 {
            return;
        }
        let b_newest_pause = self.core[blk].blk_newest_pause;
        let b_pause_any = self.core[blk].pause_any;
        let has_pb = !self.pause_blocks.is_empty() && self.band_epoch != 0;
        for t in (lo..=now).rev() {
            let hit = self.starts_at(t, blk) & rem;
            if hit == 0 {
                continue;
            }
            rem &= !hit;
            let paused = if has_pb
                && b_newest_pause >= t
                && (b_pause_any & hit) != 0
                && t >= self.band_epoch
            {
                let off = t - self.band_epoch + 1;
                if off <= 63 {
                    hit & b_pause_any & eq_u6(&self.pause_blocks[blk], off)
                } else {
                    0
                }
            } else {
                0
            };
            f(t, hit, paused);
            if rem == 0 {
                break;
            }
        }
    }

    /// Evaluates a historical band snapshot (`over_snapshot_at_frame_band` equivalent) directly
    /// from bit-sliced `BitSlicedBand` state in ~30 KB L1D.
    #[expect(
        clippy::too_many_arguments,
        reason = "thin wrapper forwarding to over_snapshot_at_frame_band_with_cnt"
    )]
    pub(crate) fn over_snapshot_at_frame_band(
        &self,
        parent: Option<(&Self, &[u64])>,
        ring: usize,
        width: usize,
        first_row: usize,
        rows: usize,
        place: usize,
        edge_frames: Option<u32>,
        tier: Option<(usize, TierStrongRef<'_>, bool)>,
        boxes_arg: Option<(Boxes, &[u64], &[u64])>,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> Option<BatchOverSnap> {
        self.over_snapshot_at_frame_band_with_cnt(
            parent,
            None,
            None,
            ring,
            width,
            first_row,
            rows,
            place,
            edge_frames,
            tier,
            boxes_arg,
            target_frame,
            target_wf,
        )
    }

    /// Like [`Self::over_snapshot_at_frame_band`], optionally reading pre-stepped `O(K)`
    /// `cur_cnt` slices (`self_cnt` / `parent_cnt`) instead of rebuilding `BandDeltaPlan` per frame.
    #[expect(
        clippy::too_many_arguments,
        reason = "thin wrapper forwarding to over_snapshot_at_frame_band_impl"
    )]
    pub(crate) fn over_snapshot_at_frame_band_with_cnt(
        &self,
        parent: Option<(&Self, &[u64])>,
        self_cnt: Option<&[[u64; 6]]>,
        parent_cnt: Option<&[[u64; 6]]>,
        ring: usize,
        width: usize,
        first_row: usize,
        rows: usize,
        place: usize,
        edge_frames: Option<u32>,
        tier: Option<(usize, TierStrongRef<'_>, bool)>,
        boxes_arg: Option<(Boxes, &[u64], &[u64])>,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> Option<BatchOverSnap> {
        self.over_snapshot_at_frame_band_impl(
            parent,
            self_cnt,
            parent_cnt,
            None,
            None,
            None,
            ring,
            width,
            first_row,
            rows,
            place,
            edge_frames,
            tier,
            boxes_arg,
            target_frame,
            target_wf,
        )
    }

    /// Like [`Self::over_snapshot_at_frame_band_with_cnt`], additionally exploiting [`BandCntWalker`]'s
    /// `blk_ge4` sparse-block bitmap and O(1) `pause_cur` cursor.
    #[expect(
        clippy::too_many_arguments,
        reason = "fused bit-sliced historical snapshot using BandCntWalker sparse bitmap and pause cursor"
    )]
    pub(crate) fn over_snapshot_at_frame_band_with_walker(
        &self,
        parent: Option<(&Self, &[u64])>,
        self_walker: Option<&BandCntWalker<'_>>,
        parent_walker: Option<&BandCntWalker<'_>>,
        ring: usize,
        width: usize,
        first_row: usize,
        rows: usize,
        place: usize,
        edge_frames: Option<u32>,
        tier: Option<(usize, TierStrongRef<'_>, bool)>,
        boxes_arg: Option<(Boxes, &[u64], &[u64])>,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> Option<BatchOverSnap> {
        self.over_snapshot_at_frame_band_impl(
            parent,
            self_walker.map(BandCntWalker::cnt),
            parent_walker.map(BandCntWalker::cnt),
            self_walker.and_then(BandCntWalker::blk_ge4),
            self_walker.and_then(BandCntWalker::pause_cur),
            parent_walker.and_then(BandCntWalker::pause_cur),
            ring,
            width,
            first_row,
            rows,
            place,
            edge_frames,
            tier,
            boxes_arg,
            target_frame,
            target_wf,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        clippy::similar_names,
        reason = "fused bit-sliced historical snapshot + leading edges + tier + balance"
    )]
    fn over_snapshot_at_frame_band_impl(
        &self,
        parent: Option<(&Self, &[u64])>,
        self_cnt: Option<&[[u64; 6]]>,
        parent_cnt: Option<&[[u64; 6]]>,
        self_blk_ge4: Option<&[u64; 16]>,
        self_pause_cur: Option<&[([u64; 6], FrameNumber)]>,
        parent_pause_cur: Option<&[([u64; 6], FrameNumber)]>,
        ring: usize,
        width: usize,
        first_row: usize,
        rows: usize,
        place: usize,
        edge_frames: Option<u32>,
        tier: Option<(usize, TierStrongRef<'_>, bool)>,
        boxes_arg: Option<(Boxes, &[u64], &[u64])>,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> Option<BatchOverSnap> {
        let thresh = place + 1;
        let width_mul64 = width.is_multiple_of(RING_BLOCK);
        let blocks_per_row = width / RING_BLOCK;
        // O(1) empty-band skip when `parent.is_none()`, `thresh >= 4`, and `BandCntWalker::blk_ge4`
        // proves zero blocks in this band have any pixel with `cnt >= 4`.
        let use_ge4_bmp = parent.is_none()
            && width_mul64
            && thresh >= 4
            && self_cnt.is_some()
            && self_blk_ge4.is_some();
        if let Some(ge4) = self_blk_ge4
            && use_ge4_bmp
        {
            let mut any_word = 0_u64;
            for &w in &ge4[..self.bmp_words] {
                any_word |= w;
            }
            if any_word == 0 {
                return None;
            }
        }

        let mut area = FlashArea::default();
        let mut tier_fast = FlashArea::default();
        let mut tier_strong = FlashArea::default();
        let mut tier_run_started = false;
        let mut tier_run_started_without = false;
        let mut tier_since: [Option<Since>; 4] = [None; 4];
        let mut since_saturated = !tier.is_some_and(|(_, _, need_since)| need_since);

        let (first_box_row, box_len, box_side, box_cols, box_aligned) =
            if let Some((b_cfg, _, _)) = boxes_arg {
                let side = b_cfg.side();
                let cols = b_cfg.columns();
                let fbr = first_row / side;
                let b_rows = (first_row + rows).div_ceil(side) - fbr;
                (
                    fbr,
                    cols * b_rows,
                    side,
                    cols,
                    width_mul64 && side.is_multiple_of(RING_BLOCK),
                )
            } else {
                (0, 0, 1, 0, false)
            };
        let mut box_counts: Vec<[u32; 2]> = Vec::new();
        let words_per_row = width.div_ceil(64);
        let fast_thresh = tier.map_or(usize::MAX, |(fp, _, _)| fp + 1);

        let self_dp = self_cnt
            .is_none()
            .then(|| self.build_delta_plan(target_frame, target_wf));
        let parent_dp = parent.and_then(|(p, _)| {
            parent_cnt
                .is_none()
                .then(|| p.build_delta_plan(target_frame, target_wf))
        });
        let need_slots = edge_frames.is_some() || !since_saturated;
        let self_close_slots =
            need_slots.then(|| self.build_close_window_slots(target_frame, target_wf));
        let parent_close_slots = need_slots
            .then(|| parent.map(|(p, _)| p.build_close_window_slots(target_frame, target_wf)))
            .flatten();

        if use_ge4_bmp {
            let sc = self_cnt.expect("use_ge4_bmp implies self_cnt");
            let ge4 = self_blk_ge4.expect("use_ge4_bmp implies self_blk_ge4");
            let max_blk = rows * blocks_per_row;
            let mut row = 0_usize;
            let mut row_start = 0_usize;
            let mut row_end = blocks_per_row;
            for (bw, &word) in ge4[..self.bmp_words].iter().enumerate() {
                let mut m = word;
                while m != 0 {
                    let bit = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let blk = (bw << 6) + bit;
                    if blk >= max_blk {
                        break;
                    }
                    let cnt = sc[blk];
                    let active = cnt_ge_mask(&cnt, thresh);
                    if active == 0 {
                        continue;
                    }
                    while blk >= row_end {
                        row += 1;
                        row_start = row_end;
                        row_end += blocks_per_row;
                    }
                    let bx = blk - row_start;
                    let row_y = u32::try_from(first_row + row).expect("row fits u32");
                    let (paused, wo) = if edge_frames.is_none() && tier.is_none() {
                        let eq = cnt_eq_mask(&cnt, thresh);
                        if eq == 0 {
                            (0_u64, active)
                        } else {
                            let p = self.paused_in_win_mask_with_cur(
                                blk,
                                target_frame,
                                target_wf,
                                self_pause_cur,
                            );
                            (p, active & !(p & eq))
                        }
                    } else {
                        let p = self.paused_in_win_mask_with_cur(
                            blk,
                            target_frame,
                            target_wf,
                            self_pause_cur,
                        );
                        let w = if p == 0 {
                            active
                        } else {
                            active & !(p & cnt_eq_mask(&cnt, thresh))
                        };
                        (p, w)
                    };
                    let col0 = u32::try_from(bx * RING_BLOCK).expect("col fits u32");
                    if let Some(ef) = edge_frames {
                        let slots = self_close_slots.as_ref().expect("self close slots");
                        let (e_ok, ewo_ok) = self.close_edges_masks_with_slots_cur(
                            blk,
                            &cnt,
                            active,
                            wo,
                            paused,
                            target_frame,
                            target_wf,
                            ef,
                            slots,
                            self_pause_cur,
                        );
                        include_mask_area(&mut area, active, wo, e_ok, ewo_ok, col0, row_y);
                    } else {
                        include_mask_area_no_edges(&mut area, active, wo, col0, row_y);
                    }
                    if let Some((_, rise_b, fall_b)) = boxes_arg {
                        let w_idx = row * words_per_row + bx;
                        let rm = rise_b[w_idx] & active;
                        let fm = fall_b[w_idx] & active;
                        if (rm | fm) != 0 {
                            if box_counts.is_empty() {
                                box_counts.resize(box_len, [0_u32; 2]);
                            }
                            let box_row_off =
                                ((first_row + row) / box_side - first_box_row) * box_cols;
                            if box_aligned {
                                let of_box = &mut box_counts[box_row_off + (bx * 64) / box_side];
                                of_box[0] += rm.count_ones();
                                of_box[1] += fm.count_ones();
                            } else {
                                let mut r = rm;
                                while r != 0 {
                                    let b = r.trailing_zeros() as usize;
                                    r &= r - 1;
                                    box_counts[box_row_off + (bx * 64 + b) / box_side][0] += 1;
                                }
                                let mut f = fm;
                                while f != 0 {
                                    let b = f.trailing_zeros() as usize;
                                    f &= f - 1;
                                    box_counts[box_row_off + (bx * 64 + b) / box_side][1] += 1;
                                }
                            }
                        }
                    }
                    if let Some((_, tier_slots, _)) = tier {
                        let started = active & self.starts_at(target_frame, blk);
                        if started != 0 {
                            tier_run_started = true;
                            if (started & wo) != 0 {
                                tier_run_started_without = true;
                            }
                        }
                        let fast = cnt_ge_mask(&cnt, fast_thresh);
                        if fast != 0 {
                            let fast_wo = if paused == 0 {
                                fast
                            } else {
                                fast & !(paused & cnt_eq_mask(&cnt, fast_thresh))
                            };
                            include_mask_area_no_edges(&mut tier_fast, fast, fast_wo, col0, row_y);
                        }
                        let (strong_m, strong_wo_m) = match tier_slots {
                            TierStrongRef::BitSliced(bs_tier) => {
                                bs_tier.strong_masks_at(blk, active, wo, target_frame, target_wf)
                            }
                            TierStrongRef::Dense(slots) => {
                                let px_base = blk * RING_BLOCK;
                                let mut sm = 0_u64;
                                let mut swo = 0_u64;
                                let mut am = active;
                                while am != 0 {
                                    let b_off = am.trailing_zeros() as usize;
                                    am &= am - 1;
                                    let slot = slots[px_base + b_off];
                                    if slot.strong_frame() >= target_wf {
                                        let b = 1_u64 << b_off;
                                        sm |= b;
                                        if ((wo >> b_off) & 1) != 0 && !slot.after_pause() {
                                            swo |= b;
                                        }
                                    }
                                }
                                (sm, swo)
                            }
                        };
                        if strong_m != 0 {
                            include_mask_area_no_edges(
                                &mut tier_strong,
                                strong_m,
                                strong_wo_m,
                                col0,
                                row_y,
                            );
                        }
                        if !since_saturated {
                            let slots = self_close_slots.as_ref().expect("self close slots");
                            self.update_since_block_with_slots(
                                blk,
                                ring,
                                &cnt,
                                active,
                                wo,
                                paused,
                                target_frame,
                                target_wf,
                                slots,
                                &mut tier_since,
                                &mut since_saturated,
                            );
                        }
                    }
                }
            }
            if area.pixels == 0 {
                return None;
            }
            return Some(BatchOverSnap {
                area,
                first_box_row,
                box_counts,
                tier: tier.map(|_| BatchTierSnap {
                    fast_area: tier_fast,
                    flashing: Flashing {
                        strong: tier_strong,
                        run_started: tier_run_started,
                        run_started_without_pauses: tier_run_started_without,
                    },
                    since: tier_since,
                }),
            });
        }

        for row in 0..rows {
            let row_y = (first_row + row) as u32;
            let box_row_off = if boxes_arg.is_some() {
                ((first_row + row) / box_side - first_box_row) * box_cols
            } else {
                0
            };
            if width_mul64 {
                let row_blk = row * blocks_per_row;
                for bx in 0..blocks_per_row {
                    let blk = row_blk + bx;
                    let bw = blk >> 6;
                    let bbit = 1_u64 << (blk & 63);
                    let use_parent = parent.is_some_and(|(_, det)| (det[bw] & bbit) == 0);
                    let (src, pause_cur) = if use_parent {
                        (parent.unwrap().0, parent_pause_cur)
                    } else {
                        (self, self_pause_cur)
                    };
                    let (cnt, active) = if use_parent {
                        if let Some(pc) = parent_cnt {
                            let c = pc[blk];
                            let a = cnt_ge_mask(&c, thresh);
                            if a == 0 {
                                continue;
                            }
                            (c, a)
                        } else if let Some(pair) = src.cnt_at_frame_block_ge_with_plan(
                            blk,
                            parent_dp.as_ref().expect("parent dp"),
                            thresh,
                        ) {
                            pair
                        } else {
                            continue;
                        }
                    } else if let Some(sc) = self_cnt {
                        let c = sc[blk];
                        let a = cnt_ge_mask(&c, thresh);
                        if a == 0 {
                            continue;
                        }
                        (c, a)
                    } else if let Some(pair) = src.cnt_at_frame_block_ge_with_plan(
                        blk,
                        self_dp.as_ref().expect("self dp"),
                        thresh,
                    ) {
                        pair
                    } else {
                        continue;
                    };
                    let (paused, wo) = if edge_frames.is_none() && tier.is_none() {
                        let eq = cnt_eq_mask(&cnt, thresh);
                        if eq == 0 {
                            (0_u64, active)
                        } else {
                            let p = src.paused_in_win_mask_with_cur(
                                blk,
                                target_frame,
                                target_wf,
                                pause_cur,
                            );
                            (p, active & !(p & eq))
                        }
                    } else {
                        let p = src.paused_in_win_mask_with_cur(
                            blk,
                            target_frame,
                            target_wf,
                            pause_cur,
                        );
                        let w = if p == 0 {
                            active
                        } else {
                            active & !(p & cnt_eq_mask(&cnt, thresh))
                        };
                        (p, w)
                    };
                    let col0 = (bx * RING_BLOCK) as u32;
                    if let Some(ef) = edge_frames {
                        let slots = if use_parent {
                            parent_close_slots.as_ref().expect("parent close slots")
                        } else {
                            self_close_slots.as_ref().expect("self close slots")
                        };
                        let (e_ok, ewo_ok) = src.close_edges_masks_with_slots_cur(
                            blk,
                            &cnt,
                            active,
                            wo,
                            paused,
                            target_frame,
                            target_wf,
                            ef,
                            slots,
                            pause_cur,
                        );
                        include_mask_area(&mut area, active, wo, e_ok, ewo_ok, col0, row_y);
                    } else {
                        include_mask_area_no_edges(&mut area, active, wo, col0, row_y);
                    }
                    if let Some((_, rise_b, fall_b)) = boxes_arg {
                        let w_idx = row * words_per_row + bx;
                        let rm = rise_b[w_idx] & active;
                        let fm = fall_b[w_idx] & active;
                        if (rm | fm) != 0 {
                            if box_counts.is_empty() {
                                box_counts.resize(box_len, [0_u32; 2]);
                            }
                            if box_aligned {
                                let of_box = &mut box_counts[box_row_off + (bx * 64) / box_side];
                                of_box[0] += rm.count_ones();
                                of_box[1] += fm.count_ones();
                            } else {
                                let mut r = rm;
                                while r != 0 {
                                    let bit = r.trailing_zeros() as usize;
                                    r &= r - 1;
                                    box_counts[box_row_off + (bx * 64 + bit) / box_side][0] += 1;
                                }
                                let mut f = fm;
                                while f != 0 {
                                    let bit = f.trailing_zeros() as usize;
                                    f &= f - 1;
                                    box_counts[box_row_off + (bx * 64 + bit) / box_side][1] += 1;
                                }
                            }
                        }
                    }
                    if let Some((_, tier_slots, _)) = tier {
                        let started = active & src.starts_at(target_frame, blk);
                        if started != 0 {
                            tier_run_started = true;
                            if (started & wo) != 0 {
                                tier_run_started_without = true;
                            }
                        }
                        let fast = cnt_ge_mask(&cnt, fast_thresh);
                        if fast != 0 {
                            let fast_wo = if paused == 0 {
                                fast
                            } else {
                                fast & !(paused & cnt_eq_mask(&cnt, fast_thresh))
                            };
                            include_mask_area_no_edges(&mut tier_fast, fast, fast_wo, col0, row_y);
                        }
                        let (strong_m, strong_wo_m) = match tier_slots {
                            TierStrongRef::BitSliced(bs_tier) => {
                                bs_tier.strong_masks_at(blk, active, wo, target_frame, target_wf)
                            }
                            TierStrongRef::Dense(slots) => {
                                let px_base = blk * RING_BLOCK;
                                let mut sm = 0_u64;
                                let mut swo = 0_u64;
                                let mut am = active;
                                while am != 0 {
                                    let bit = am.trailing_zeros() as usize;
                                    am &= am - 1;
                                    let slot = slots[px_base + bit];
                                    if slot.strong_frame() >= target_wf {
                                        let b = 1_u64 << bit;
                                        sm |= b;
                                        if ((wo >> bit) & 1) != 0 && !slot.after_pause() {
                                            swo |= b;
                                        }
                                    }
                                }
                                (sm, swo)
                            }
                        };
                        if strong_m != 0 {
                            include_mask_area_no_edges(
                                &mut tier_strong,
                                strong_m,
                                strong_wo_m,
                                col0,
                                row_y,
                            );
                        }
                        if !since_saturated {
                            let slots = if use_parent {
                                parent_close_slots.as_ref().expect("parent close slots")
                            } else {
                                self_close_slots.as_ref().expect("self close slots")
                            };
                            src.update_since_block_with_slots(
                                blk,
                                ring,
                                &cnt,
                                active,
                                wo,
                                paused,
                                target_frame,
                                target_wf,
                                slots,
                                &mut tier_since,
                                &mut since_saturated,
                            );
                        }
                    }
                }
            } else {
                // Non-64-aligned frame width: slice each block's span cleanly.
                let mut col = 0_usize;
                while col < width {
                    let first = row * width + col;
                    let span = (RING_BLOCK - (first & 63)).min(width - col);
                    let blk = first >> 6;
                    let shift = first & 63;
                    let span_mask = if span == 64 {
                        !0_u64
                    } else {
                        ((1_u64 << span) - 1) << shift
                    };
                    let use_parent =
                        parent.is_some_and(|(_, det)| (det[blk >> 6] >> (blk & 63)) & 1 == 0);
                    let (src, pause_cur) = if use_parent {
                        (parent.unwrap().0, parent_pause_cur)
                    } else {
                        (self, self_pause_cur)
                    };
                    let (cnt, active_all) = if use_parent {
                        if let Some(pc) = parent_cnt {
                            let c = pc[blk];
                            let a = cnt_ge_mask(&c, thresh);
                            if a == 0 {
                                col += span;
                                continue;
                            }
                            (c, a)
                        } else if let Some(pair) = src.cnt_at_frame_block_ge_with_plan(
                            blk,
                            parent_dp.as_ref().expect("parent dp"),
                            thresh,
                        ) {
                            pair
                        } else {
                            col += span;
                            continue;
                        }
                    } else if let Some(sc) = self_cnt {
                        let c = sc[blk];
                        let a = cnt_ge_mask(&c, thresh);
                        if a == 0 {
                            col += span;
                            continue;
                        }
                        (c, a)
                    } else if let Some(pair) = src.cnt_at_frame_block_ge_with_plan(
                        blk,
                        self_dp.as_ref().expect("self dp"),
                        thresh,
                    ) {
                        pair
                    } else {
                        col += span;
                        continue;
                    };
                    let active_raw = active_all & span_mask;
                    if active_raw != 0 {
                        let paused_raw = src.paused_in_win_mask_with_cur(
                            blk,
                            target_frame,
                            target_wf,
                            pause_cur,
                        ) & span_mask;
                        let wo_raw = if paused_raw == 0 {
                            active_raw
                        } else {
                            active_raw & !(paused_raw & cnt_eq_mask(&cnt, thresh))
                        };
                        let col0 = col as u32;
                        let active = active_raw >> shift;
                        let wo = wo_raw >> shift;
                        if let Some(ef) = edge_frames {
                            let slots = if use_parent {
                                parent_close_slots.as_ref().expect("parent close slots")
                            } else {
                                self_close_slots.as_ref().expect("self close slots")
                            };
                            let (e_raw, ewo_raw) = src.close_edges_masks_with_slots_cur(
                                blk,
                                &cnt,
                                active_raw,
                                wo_raw,
                                paused_raw,
                                target_frame,
                                target_wf,
                                ef,
                                slots,
                                pause_cur,
                            );
                            include_mask_area(
                                &mut area,
                                active,
                                wo,
                                e_raw >> shift,
                                ewo_raw >> shift,
                                col0,
                                row_y,
                            );
                        } else {
                            include_mask_area_no_edges(&mut area, active, wo, col0, row_y);
                        }
                        if let Some((_, rise_b, fall_b)) = boxes_arg {
                            let mut am = active;
                            while am != 0 {
                                let off = am.trailing_zeros() as usize;
                                am &= am - 1;
                                let c = col + off;
                                let w_idx = row * words_per_row + (c >> 6);
                                let b = 1_u64 << (c & 63);
                                let r_hit = (rise_b[w_idx] & b) != 0;
                                let f_hit = (fall_b[w_idx] & b) != 0;
                                if r_hit || f_hit {
                                    if box_counts.is_empty() {
                                        box_counts.resize(box_len, [0_u32; 2]);
                                    }
                                    let slot = &mut box_counts[box_row_off + c / box_side];
                                    slot[0] += u32::from(r_hit);
                                    slot[1] += u32::from(f_hit);
                                }
                            }
                        }
                        if let Some((_, tier_slots, _)) = tier {
                            let started = active_raw & src.starts_at(target_frame, blk);
                            if started != 0 {
                                tier_run_started = true;
                                if (started & wo_raw) != 0 {
                                    tier_run_started_without = true;
                                }
                            }
                            let fast_raw = cnt_ge_mask(&cnt, fast_thresh) & span_mask;
                            if fast_raw != 0 {
                                let fast_wo_raw = if paused_raw == 0 {
                                    fast_raw
                                } else {
                                    fast_raw & !(paused_raw & cnt_eq_mask(&cnt, fast_thresh))
                                };
                                include_mask_area_no_edges(
                                    &mut tier_fast,
                                    fast_raw >> shift,
                                    fast_wo_raw >> shift,
                                    col0,
                                    row_y,
                                );
                            }
                            let (strong_m, strong_wo_m) = match tier_slots {
                                TierStrongRef::BitSliced(bs_tier) => {
                                    let (sm_raw, swo_raw) = bs_tier.strong_masks_at(
                                        blk,
                                        active_raw,
                                        wo_raw,
                                        target_frame,
                                        target_wf,
                                    );
                                    (sm_raw >> shift, swo_raw >> shift)
                                }
                                TierStrongRef::Dense(slots) => {
                                    let mut sm = 0_u64;
                                    let mut swo = 0_u64;
                                    let mut am = active;
                                    while am != 0 {
                                        let off = am.trailing_zeros() as usize;
                                        am &= am - 1;
                                        let slot = slots[first + off];
                                        if slot.strong_frame() >= target_wf {
                                            let b = 1_u64 << off;
                                            sm |= b;
                                            if ((wo >> off) & 1) != 0 && !slot.after_pause() {
                                                swo |= b;
                                            }
                                        }
                                    }
                                    (sm, swo)
                                }
                            };
                            if strong_m != 0 {
                                include_mask_area_no_edges(
                                    &mut tier_strong,
                                    strong_m,
                                    strong_wo_m,
                                    col0,
                                    row_y,
                                );
                            }
                            if !since_saturated {
                                let slots = if use_parent {
                                    parent_close_slots.as_ref().expect("parent close slots")
                                } else {
                                    self_close_slots.as_ref().expect("self close slots")
                                };
                                src.update_since_block_with_slots(
                                    blk,
                                    ring,
                                    &cnt,
                                    active_raw,
                                    wo_raw,
                                    paused_raw,
                                    target_frame,
                                    target_wf,
                                    slots,
                                    &mut tier_since,
                                    &mut since_saturated,
                                );
                            }
                        }
                    }
                    col += span;
                }
            }
        }
        if area.pixels == 0 {
            return None;
        }
        Some(BatchOverSnap {
            area,
            first_box_row,
            box_counts,
            tier: tier.map(|_| BatchTierSnap {
                fast_area: tier_fast,
                flashing: Flashing {
                    strong: tier_strong,
                    run_started: tier_run_started,
                    run_started_without_pauses: tier_run_started_without,
                },
                since: tier_since,
            }),
        })
    }

    /// Evaluates an L2-hot live tile snapshot (`over_snapshot_tile` equivalent) over blocks `[blk0..blk1)`.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        reason = "fused bit-sliced live tile snapshot with twin SnapBlockCache support"
    )]
    pub(crate) fn over_snapshot_tile(
        &self,
        parent: Option<(&Self, &[u64])>,
        blk0: usize,
        blk1: usize,
        ring: usize,
        place: usize,
        edge_frames: Option<u32>,
        tier: Option<(usize, TierStrongRef<'_>, FrameNumber, bool)>,
        boxes_arg: Option<(Boxes, &[u64], &[u64])>,
        cur_frame: FrameNumber,
        window_from: FrameNumber,
        width: usize,
        first_row: usize,
        rows: usize,
        mut write_cache: Option<&mut [SnapBlockCache]>,
        read_cache: Option<(&[SnapBlockCache], Option<u32>)>,
    ) -> Option<BatchOverSnap> {
        debug_assert!(width.is_multiple_of(RING_BLOCK));
        let blocks_per_row = width / RING_BLOCK;
        let thresh = place + 1;
        let fast_thresh = tier.map_or(usize::MAX, |(fp, _, _, _)| fp + 1);
        let mut area = FlashArea::default();
        let mut tier_fast = FlashArea::default();
        let mut tier_strong = FlashArea::default();
        let mut tier_run_started = false;
        let mut tier_run_started_without = false;
        let mut tier_since: [Option<Since>; 4] = [None; 4];
        let mut since_saturated = !tier.is_some_and(|(_, _, _, need_since)| need_since);

        let (first_box_row, box_len, box_side, box_cols, box_aligned) =
            if let Some((b_cfg, _, _)) = boxes_arg {
                let side = b_cfg.side();
                let cols = b_cfg.columns();
                let fbr = first_row / side;
                let b_rows = (first_row + rows).div_ceil(side) - fbr;
                (
                    fbr,
                    cols * b_rows,
                    side,
                    cols,
                    side.is_multiple_of(RING_BLOCK),
                )
            } else {
                (0, 0, 1, 0, false)
            };
        let mut box_counts: Vec<[u32; 2]> = Vec::new();
        let words_per_row = width.div_ceil(64);
        let tile_blocks = blk1 - blk0;
        let mut any_hit = false;

        for row in 0..rows {
            let row_y = (first_row + row) as u32;
            let box_row_off = if boxes_arg.is_some() {
                ((first_row + row) / box_side - first_box_row) * box_cols
            } else {
                0
            };
            let row_tile_blk = row * blocks_per_row;
            for bx in 0..blocks_per_row {
                let t_blk = row_tile_blk + bx;
                let blk = blk0 + t_blk;
                let is_attached =
                    parent.is_some_and(|(_, det)| (det[blk >> 6] >> (blk & 63)) & 1 == 0);
                let src = if is_attached { parent.unwrap().0 } else { self };
                let (active, wo, e_ok, ewo_ok, cnt_opt, paused_opt) =
                    if is_attached && let Some((rc, rc_ef)) = read_cache {
                        let c = rc[t_blk];
                        if c.active_mask == 0 {
                            if let Some(wc) = write_cache.as_deref_mut() {
                                wc[t_blk] = SnapBlockCache::default();
                            }
                            continue;
                        }
                        if let Some(ef) = edge_frames
                            && rc_ef != Some(ef)
                        {
                            let cnt = src.core[blk].cnt;
                            let paused = src.paused_in_win_mask(blk, cur_frame, window_from);
                            let (e_ok, ewo_ok) = src.close_edges_masks(
                                blk,
                                &cnt,
                                c.active_mask,
                                c.wo_mask,
                                paused,
                                cur_frame,
                                window_from,
                                ef,
                            );
                            if let Some(wc) = write_cache.as_deref_mut() {
                                wc[t_blk] = SnapBlockCache {
                                    active_mask: c.active_mask,
                                    wo_mask: c.wo_mask,
                                    under: [c.active_mask, c.wo_mask, e_ok, ewo_ok],
                                };
                            }
                            (
                                c.active_mask,
                                c.wo_mask,
                                e_ok,
                                ewo_ok,
                                Some(cnt),
                                Some(paused),
                            )
                        } else {
                            let e_ok = if edge_frames.is_some() {
                                c.under[2]
                            } else {
                                c.active_mask
                            };
                            let ewo_ok = if edge_frames.is_some() {
                                c.under[3]
                            } else {
                                c.wo_mask
                            };
                            if let Some(wc) = write_cache.as_deref_mut() {
                                wc[t_blk] = SnapBlockCache {
                                    active_mask: c.active_mask,
                                    wo_mask: c.wo_mask,
                                    under: [c.active_mask, c.wo_mask, e_ok, ewo_ok],
                                };
                            }
                            (c.active_mask, c.wo_mask, e_ok, ewo_ok, None, None)
                        }
                    } else {
                        let cnt = src.core[blk].cnt;
                        let active = cnt_ge_mask(&cnt, thresh);
                        if active == 0 {
                            if let Some(wc) = write_cache.as_deref_mut() {
                                wc[t_blk] = SnapBlockCache::default();
                            }
                            continue;
                        }
                        let (paused_opt, wo) = if edge_frames.is_none() {
                            let eq = cnt_eq_mask(&cnt, thresh);
                            if eq == 0 {
                                (None, active)
                            } else {
                                let p = src.paused_in_win_mask(blk, cur_frame, window_from);
                                (Some(p), active & !(p & eq))
                            }
                        } else {
                            let p = src.paused_in_win_mask(blk, cur_frame, window_from);
                            let w = if p == 0 {
                                active
                            } else {
                                active & !(p & cnt_eq_mask(&cnt, thresh))
                            };
                            (Some(p), w)
                        };
                        let (e_ok, ewo_ok) = if let Some(ef) = edge_frames {
                            src.close_edges_masks(
                                blk,
                                &cnt,
                                active,
                                wo,
                                paused_opt.expect("paused computed for edge_frames"),
                                cur_frame,
                                window_from,
                                ef,
                            )
                        } else {
                            (active, wo)
                        };
                        if let Some(wc) = write_cache.as_deref_mut() {
                            wc[t_blk] = SnapBlockCache {
                                active_mask: active,
                                wo_mask: wo,
                                under: [active, wo, e_ok, ewo_ok],
                            };
                        }
                        (active, wo, e_ok, ewo_ok, Some(cnt), paused_opt)
                    };
                any_hit = true;
                let col0 = (bx * RING_BLOCK) as u32;
                if edge_frames.is_some() {
                    include_mask_area(&mut area, active, wo, e_ok, ewo_ok, col0, row_y);
                } else {
                    include_mask_area_no_edges(&mut area, active, wo, col0, row_y);
                }
                if let Some((_, rise_b, fall_b)) = boxes_arg {
                    let w_idx = row * words_per_row + bx;
                    let rm = rise_b[w_idx] & active;
                    let fm = fall_b[w_idx] & active;
                    if (rm | fm) != 0 {
                        if box_counts.is_empty() {
                            box_counts.resize(box_len, [0, 0]);
                        }
                        if box_aligned {
                            let of_box = &mut box_counts[box_row_off + (bx * 64) / box_side];
                            of_box[0] += rm.count_ones();
                            of_box[1] += fm.count_ones();
                        } else {
                            let mut r = rm;
                            while r != 0 {
                                let bit = r.trailing_zeros() as usize;
                                r &= r - 1;
                                box_counts[box_row_off + (bx * 64 + bit) / box_side][0] += 1;
                            }
                            let mut f = fm;
                            while f != 0 {
                                let bit = f.trailing_zeros() as usize;
                                f &= f - 1;
                                box_counts[box_row_off + (bx * 64 + bit) / box_side][1] += 1;
                            }
                        }
                    }
                }
                if let Some((_, tier_slots, now_f, _)) = tier {
                    let cnt = cnt_opt.unwrap_or_else(|| src.core[blk].cnt);
                    let mut paused_opt = paused_opt;
                    let started = active & src.starts_at(now_f, blk);
                    if started != 0 {
                        tier_run_started = true;
                        if (started & wo) != 0 {
                            tier_run_started_without = true;
                        }
                    }
                    let fast = cnt_ge_mask(&cnt, fast_thresh);
                    if fast != 0 {
                        let fast_eq = cnt_eq_mask(&cnt, fast_thresh);
                        let fast_wo = if fast_eq == 0 {
                            fast
                        } else {
                            let paused = *paused_opt.get_or_insert_with(|| {
                                src.paused_in_win_mask(blk, now_f, window_from)
                            });
                            if paused == 0 {
                                fast
                            } else {
                                fast & !(paused & fast_eq)
                            }
                        };
                        include_mask_area_no_edges(&mut tier_fast, fast, fast_wo, col0, row_y);
                    }
                    let (strong_m, strong_wo_m) = match tier_slots {
                        TierStrongRef::BitSliced(bs_tier) => {
                            bs_tier.strong_masks_live(blk, active, wo, window_from)
                        }
                        TierStrongRef::Dense(slots) => {
                            let px_base = t_blk * RING_BLOCK;
                            let mut sm = 0_u64;
                            let mut swo = 0_u64;
                            let mut am = active;
                            while am != 0 {
                                let bit = am.trailing_zeros() as usize;
                                am &= am - 1;
                                let slot = slots[px_base + bit];
                                if slot.strong_frame() >= window_from {
                                    let b = 1_u64 << bit;
                                    sm |= b;
                                    if ((wo >> bit) & 1) != 0 && !slot.after_pause() {
                                        swo |= b;
                                    }
                                }
                            }
                            (sm, swo)
                        }
                    };
                    if strong_m != 0 {
                        include_mask_area_no_edges(
                            &mut tier_strong,
                            strong_m,
                            strong_wo_m,
                            col0,
                            row_y,
                        );
                    }
                    if !since_saturated {
                        let paused = *paused_opt
                            .get_or_insert_with(|| src.paused_in_win_mask(blk, now_f, window_from));
                        src.update_since_block(
                            blk,
                            ring,
                            &cnt,
                            active,
                            wo,
                            paused,
                            now_f,
                            window_from,
                            &mut tier_since,
                            &mut since_saturated,
                        );
                    }
                }
            }
        }
        if !any_hit {
            if let Some(wc) = write_cache {
                wc[..tile_blocks].fill(SnapBlockCache::default());
            }
            return None;
        }
        Some(BatchOverSnap {
            area,
            first_box_row,
            box_counts,
            tier: tier.map(|_| BatchTierSnap {
                fast_area: tier_fast,
                flashing: Flashing {
                    strong: tier_strong,
                    run_started: tier_run_started,
                    run_started_without_pauses: tier_run_started_without,
                },
                since: tier_since,
            }),
        })
    }

    /// 4-tile-at-once 8-bit SWAR vertical accumulator for `coarse_tiles_batch_multi_level`.
    /// Walks frames backward from `k - 1` down to `0` updating an L1D-resident copy of
    /// `cnt: Vec<[u64; 6]>` (23 KB for 480 blocks) only on blocks that had starts in delta frames.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::similar_names,
        clippy::cast_possible_truncation,
        reason = "band-outer backward-walking bit-sliced SWAR multi-frame coarse tile histogram"
    )]
    pub(crate) fn coarse_tiles_band_multi_level<const N: usize>(
        &self,
        band: usize,
        width: usize,
        rows: usize,
        ring: usize,
        frame_windows: &[(FrameNumber, FrameNumber)],
        frame_lvls: &[u8],
        fmask: u32,
        band_hist_f: &[Vec<u32>],
        band_wrote: &[[bool; N]],
    ) -> Vec<(u8, u8, Vec<u16>)> {
        #[inline(always)]
        #[expect(
            clippy::inline_always,
            reason = "hot 8-bit SWAR popcount inside vertical coarse-tile accumulator"
        )]
        fn swar_pop_bytes(m: u64) -> u64 {
            let x = m - ((m >> 1) & 0x5555_5555_5555_5555);
            let x = (x & 0x3333_3333_3333_3333) + ((x >> 2) & 0x3333_3333_3333_3333);
            (x + (x >> 4)) & 0x0F0F_0F0F_0F0F_0F0F
        }

        #[inline(always)]
        #[expect(
            clippy::inline_always,
            reason = "hot 7-level bit-sliced threshold mask inside vertical coarse-tile accumulator"
        )]
        fn level_masks_7(c: &[u64; 6]) -> [u64; 7] {
            let hi = c[3] | c[4] | c[5];
            let c0 = c[0];
            let c1 = c[1];
            let c2 = c[2];
            [
                c0 | c1 | c2 | hi,
                c1 | c2 | hi,
                (c1 & c0) | c2 | hi,
                c2 | hi,
                (c2 & (c1 | c0)) | hi,
                (c2 & c1) | hi,
                (c2 & c1 & c0) | hi,
            ]
        }

        let k = frame_windows.len();
        let tw = width.div_ceil(COARSE_TILE);
        let blocks_per_row = width / RING_BLOCK;
        debug_assert!(width.is_multiple_of(RING_BLOCK) && COARSE_TILE == 16);

        let mut active_f = [0_usize; N];
        let mut n_act = 0_usize;
        let mut union_lvls = 0_u8;
        let mut fm = fmask;
        while fm != 0 {
            let f = fm.trailing_zeros() as usize;
            fm &= fm - 1;
            let lv = frame_lvls[f];
            if lv != 0 {
                active_f[n_act] = f;
                n_act += 1;
                union_lvls |= lv;
            }
        }
        if n_act == 0 {
            return Vec::new();
        }
        let h_off = band * ring;
        let only_lvl6 = union_lvls == (1_u8 << 6);
        if only_lvl6 {
            let mut keep = 0_usize;
            for ai in 0..n_act {
                let f = active_f[ai];
                if band_hist_f[f].len() <= h_off + 6 || band_hist_f[f][h_off + 6] > 0 {
                    active_f[keep] = f;
                    keep += 1;
                }
            }
            n_act = keep;
            if n_act == 0 {
                return Vec::new();
            }
        }

        // Partition active frames into unique scan representatives vs zero-write copies.
        // With no writes in `(pf+1)..=f` and non-decreasing `window_from`, every pixel's
        // run count is monotone non-increasing, so equal `band_hist` totals on every level
        // requested by `f` guarantee identical per-tile counts for all those levels.
        let mut scan_f = [0_usize; N];
        let mut n_scan = 0_usize;
        let mut copy_from = [0_usize; N];
        for ai in 0..n_act {
            let f = active_f[ai];
            let lv_f = frame_lvls[f];
            let mut reused = None;
            if n_scan > 0 {
                let prev_idx = n_scan - 1;
                let pf = scan_f[prev_idx];
                let no_write = !band_wrote[band][pf + 1..=f].iter().any(|&w| w);
                if no_write
                    && frame_windows[f].1 >= frame_windows[pf].1
                    && band_hist_f[f].len() >= h_off + 7
                    && band_hist_f[pf].len() >= h_off + 7
                {
                    let mut same = true;
                    let mut lm = lv_f;
                    while lm != 0 {
                        let lvl = lm.trailing_zeros() as usize;
                        lm &= lm - 1;
                        if band_hist_f[f][h_off + lvl] != band_hist_f[pf][h_off + lvl] {
                            same = false;
                            break;
                        }
                    }
                    if same {
                        reused = Some(prev_idx);
                    }
                }
            }
            if let Some(si) = reused {
                copy_from[ai] = si;
            } else {
                let si = n_scan;
                scan_f[si] = f;
                copy_from[ai] = si;
                n_scan += 1;
            }
        }

        // Copy band's 480 `cnt` entries (23 KB, L1D-resident!) and walk backward from `last_now`
        // down to `scan_f[0]`.
        let mut cur_cnt: Vec<[u64; 6]> = self.core.iter().map(|c| c.cnt).collect();
        let mut cur_tf = self.last_now;
        let mut cur_wf = self.cur_wf;
        let tb = self.tile_blocks;
        let tbw = self.tile_bmp_words;
        let num_tiles = self.num_tiles;
        let total_tbw = num_tiles * tbw;
        let can_inc = self.num_blocks <= 512 && total_tbw <= 16;

        let or_slot_dirty = |t: FrameNumber, dirty_bmp: &mut [u64; 16]| {
            let slot = (t as usize) & BS_RING_MASK;
            if self.slot_frame[slot] == t {
                for tile in 0..num_tiles {
                    let bmp_base = (tile * BS_RING_W + slot) * tbw;
                    let dst_base = tile * tbw;
                    for tw_i in 0..tbw {
                        dirty_bmp[dst_base + tw_i] |= self.tile_has_start[bmp_base + tw_i];
                    }
                }
            }
        };

        let step_slot_cnt = |t: FrameNumber, inc: bool, cur_cnt: &mut [[u64; 6]]| {
            let slot = (t as usize) & BS_RING_MASK;
            if self.slot_frame[slot] != t {
                return;
            }
            for tile in 0..num_tiles {
                let tile_blk0 = tile * tb;
                let ts = tile * BS_RING_W + slot;
                let bmp_base = ts * tbw;
                let ring_base = ts * tb;
                for tw_i in 0..tbw {
                    let mut m = self.tile_has_start[bmp_base + tw_i];
                    while m != 0 {
                        let bit = m.trailing_zeros() as usize;
                        m &= m - 1;
                        let t_blk = (tw_i << 6) + bit;
                        let blk = tile_blk0 + t_blk;
                        let s = self.start_ring[ring_base + t_blk];
                        if inc {
                            inc_u6(&mut cur_cnt[blk], s);
                        } else {
                            dec_u6(&mut cur_cnt[blk], s);
                        }
                    }
                }
            }
        };

        // Dedicated ultra-fast `lvl=6`-only (`cnt >= 7`) path: avoids computing 7-level masks,
        // uses a single L1D 4-cache-line `acc6` vector, and skips every block with `cnt < 7`.
        if only_lvl6 {
            let mut scan_tiles6: Vec<Vec<u16>> = (0..n_scan).map(|_| Vec::new()).collect();
            let mut acc6: Vec<u64> = vec![0_u64; blocks_per_row];
            let mut acc_ready = false;
            for si in (0..n_scan).rev() {
                let f = scan_f[si];
                let (tf, twf) = frame_windows[f];
                let mut dirty_bmp = [0_u64; 16];
                let track_dirty = acc_ready && can_inc;
                let mut dirty_count = 0_u32;
                if track_dirty {
                    if tf < cur_tf {
                        let dec_lo = (tf + 1).max(cur_wf);
                        for t in dec_lo..=cur_tf {
                            or_slot_dirty(t, &mut dirty_bmp);
                        }
                    }
                    if twf < cur_wf {
                        let upper = cur_wf.min(tf.saturating_add(1));
                        for t in twf..upper {
                            or_slot_dirty(t, &mut dirty_bmp);
                        }
                    } else if twf > cur_wf {
                        let dec_hi = twf.min(cur_tf.saturating_add(1));
                        for t in cur_wf..dec_hi {
                            or_slot_dirty(t, &mut dirty_bmp);
                        }
                    }
                    for &w in &dirty_bmp[..total_tbw] {
                        dirty_count += w.count_ones();
                    }
                }
                let use_inc = track_dirty && (dirty_count as usize) * 3 < self.num_blocks;
                if use_inc && dirty_count > 0 {
                    for tile in 0..num_tiles {
                        let tile_blk0 = tile * tb;
                        for tw_i in 0..tbw {
                            let mut m = dirty_bmp[tile * tbw + tw_i];
                            while m != 0 {
                                let bit = m.trailing_zeros() as usize;
                                m &= m - 1;
                                let blk = tile_blk0 + (tw_i << 6) + bit;
                                let c = &cur_cnt[blk];
                                let m6 = (c[2] & c[1] & c[0]) | c[3] | c[4] | c[5];
                                if m6 != 0 {
                                    acc6[blk % blocks_per_row] -= swar_pop_bytes(m6);
                                }
                            }
                        }
                    }
                }
                if tf < cur_tf {
                    let dec_lo = (tf + 1).max(cur_wf);
                    for t in dec_lo..=cur_tf {
                        step_slot_cnt(t, false, &mut cur_cnt);
                    }
                }
                if twf < cur_wf {
                    let upper = cur_wf.min(tf.saturating_add(1));
                    for t in twf..upper {
                        step_slot_cnt(t, true, &mut cur_cnt);
                    }
                } else if twf > cur_wf {
                    let dec_hi = twf.min(cur_tf.saturating_add(1));
                    for t in cur_wf..dec_hi {
                        step_slot_cnt(t, false, &mut cur_cnt);
                    }
                }
                cur_tf = tf;
                cur_wf = twf;
                if use_inc {
                    if dirty_count > 0 {
                        for tile in 0..num_tiles {
                            let tile_blk0 = tile * tb;
                            for tw_i in 0..tbw {
                                let mut m = dirty_bmp[tile * tbw + tw_i];
                                while m != 0 {
                                    let bit = m.trailing_zeros() as usize;
                                    m &= m - 1;
                                    let blk = tile_blk0 + (tw_i << 6) + bit;
                                    let c = &cur_cnt[blk];
                                    let m6 = (c[2] & c[1] & c[0]) | c[3] | c[4] | c[5];
                                    if m6 != 0 {
                                        acc6[blk % blocks_per_row] += swar_pop_bytes(m6);
                                    }
                                }
                            }
                        }
                    }
                } else {
                    acc6.fill(0);
                    for row in 0..rows {
                        let row_blk = row * blocks_per_row;
                        for bx in 0..blocks_per_row {
                            let c = &cur_cnt[row_blk + bx];
                            let m6 = (c[2] & c[1] & c[0]) | c[3] | c[4] | c[5];
                            if m6 != 0 {
                                acc6[bx] += swar_pop_bytes(m6);
                            }
                        }
                    }
                    acc_ready = can_inc;
                }
                let mut row_tiles = vec![0_u16; tw];
                for (bx, &w) in acc6.iter().enumerate() {
                    if w == 0 {
                        continue;
                    }
                    let tx0 = bx * 4;
                    let b = w.to_le_bytes();
                    row_tiles[tx0] = u16::from(b[0]) + u16::from(b[1]);
                    row_tiles[tx0 + 1] = u16::from(b[2]) + u16::from(b[3]);
                    row_tiles[tx0 + 2] = u16::from(b[4]) + u16::from(b[5]);
                    row_tiles[tx0 + 3] = u16::from(b[6]) + u16::from(b[7]);
                }
                scan_tiles6[si] = row_tiles;
            }
            let mut out = Vec::with_capacity(n_act);
            for ai in 0..n_act {
                let f = active_f[ai];
                let si = copy_from[ai];
                out.push((
                    u8::try_from(f).expect("batch frame fits u8"),
                    6_u8,
                    scan_tiles6[si].clone(),
                ));
            }
            let _ = k;
            return out;
        }

        let mut scan_tiles: Vec<[Vec<u16>; 7]> = (0..n_scan)
            .map(|_| core::array::from_fn(|_| Vec::new()))
            .collect();

        // Accumulate 4 consecutive 16-pixel tiles per `bx` in 8-bit SWAR lanes!
        let mut acc_bytes: Vec<[u64; 7]> = vec![[0_u64; 7]; blocks_per_row];
        let mut lvls_for_scan = [0_u8; N];
        for ai in 0..n_act {
            let lv = frame_lvls[active_f[ai]];
            lvls_for_scan[copy_from[ai]] |= lv;
        }
        let mut acc_ready = false;

        for si in (0..n_scan).rev() {
            let f = scan_f[si];
            let (tf, twf) = frame_windows[f];
            // Collect dirty blocks when `acc_ready` so sparse frame deltas update `acc_bytes`
            // incrementally instead of rescanning all 480 blocks!
            let mut dirty_bmp = [0_u64; 16];
            let track_dirty = acc_ready && can_inc;
            let mut dirty_count = 0_u32;
            if track_dirty {
                if tf < cur_tf {
                    let dec_lo = (tf + 1).max(cur_wf);
                    for t in dec_lo..=cur_tf {
                        or_slot_dirty(t, &mut dirty_bmp);
                    }
                }
                if twf < cur_wf {
                    let upper = cur_wf.min(tf.saturating_add(1));
                    for t in twf..upper {
                        or_slot_dirty(t, &mut dirty_bmp);
                    }
                } else if twf > cur_wf {
                    let dec_hi = twf.min(cur_tf.saturating_add(1));
                    for t in cur_wf..dec_hi {
                        or_slot_dirty(t, &mut dirty_bmp);
                    }
                }
                for &w in &dirty_bmp[..total_tbw] {
                    dirty_count += w.count_ones();
                }
            }
            let use_inc = track_dirty && (dirty_count as usize) * 3 < self.num_blocks;
            if use_inc && dirty_count > 0 {
                // Subtract old SWAR byte counts for dirty blocks BEFORE mutating `cur_cnt`.
                for tile in 0..num_tiles {
                    let tile_blk0 = tile * tb;
                    for tw_i in 0..tbw {
                        let mut m = dirty_bmp[tile * tbw + tw_i];
                        while m != 0 {
                            let bit = m.trailing_zeros() as usize;
                            m &= m - 1;
                            let blk = tile_blk0 + (tw_i << 6) + bit;
                            let c = &cur_cnt[blk];
                            if (c[0] | c[1] | c[2] | c[3] | c[4] | c[5]) == 0 {
                                continue;
                            }
                            let bx = blk % blocks_per_row;
                            let masks = level_masks_7(c);
                            let acc = &mut acc_bytes[bx];
                            for lvl in 0..7 {
                                if ((union_lvls >> lvl) & 1) != 0 && masks[lvl] != 0 {
                                    acc[lvl] -= swar_pop_bytes(masks[lvl]);
                                }
                            }
                        }
                    }
                }
            }
            // Step `cur_cnt` from `[cur_wf, cur_tf]` -> `[twf, tf]`.
            if tf < cur_tf {
                let dec_lo = (tf + 1).max(cur_wf);
                for t in dec_lo..=cur_tf {
                    step_slot_cnt(t, false, &mut cur_cnt);
                }
            }
            if twf < cur_wf {
                let upper = cur_wf.min(tf.saturating_add(1));
                for t in twf..upper {
                    step_slot_cnt(t, true, &mut cur_cnt);
                }
            } else if twf > cur_wf {
                let dec_hi = twf.min(cur_tf.saturating_add(1));
                for t in cur_wf..dec_hi {
                    step_slot_cnt(t, false, &mut cur_cnt);
                }
            }
            cur_tf = tf;
            cur_wf = twf;

            let need_lvls = lvls_for_scan[si];
            if use_inc {
                if dirty_count > 0 {
                    for tile in 0..num_tiles {
                        let tile_blk0 = tile * tb;
                        for tw_i in 0..tbw {
                            let mut m = dirty_bmp[tile * tbw + tw_i];
                            while m != 0 {
                                let bit = m.trailing_zeros() as usize;
                                m &= m - 1;
                                let blk = tile_blk0 + (tw_i << 6) + bit;
                                let c = &cur_cnt[blk];
                                if (c[0] | c[1] | c[2] | c[3] | c[4] | c[5]) == 0 {
                                    continue;
                                }
                                let bx = blk % blocks_per_row;
                                let masks = level_masks_7(c);
                                let acc = &mut acc_bytes[bx];
                                for lvl in 0..7 {
                                    if ((union_lvls >> lvl) & 1) != 0 && masks[lvl] != 0 {
                                        acc[lvl] += swar_pop_bytes(masks[lvl]);
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                acc_bytes.fill([0_u64; 7]);
                let build_lvls = if can_inc && si > 0 {
                    union_lvls
                } else {
                    need_lvls
                };
                if build_lvls != 0 {
                    for row in 0..rows {
                        let row_blk = row * blocks_per_row;
                        for bx in 0..blocks_per_row {
                            let c = &cur_cnt[row_blk + bx];
                            if (c[0] | c[1] | c[2] | c[3] | c[4] | c[5]) == 0 {
                                continue;
                            }
                            let masks = level_masks_7(c);
                            let acc = &mut acc_bytes[bx];
                            for lvl in 0..7 {
                                if ((build_lvls >> lvl) & 1) != 0 && masks[lvl] != 0 {
                                    acc[lvl] += swar_pop_bytes(masks[lvl]);
                                }
                            }
                        }
                    }
                }
                acc_ready = can_inc && build_lvls == union_lvls;
            }
            if need_lvls == 0 {
                continue;
            }
            for lvl in 0..7 {
                if ((need_lvls >> lvl) & 1) == 0 {
                    continue;
                }
                let mut row_tiles = vec![0_u16; tw];
                for (bx, acc) in acc_bytes.iter().enumerate() {
                    let w = acc[lvl];
                    if w == 0 {
                        continue;
                    }
                    let tx0 = bx * 4;
                    let b = w.to_le_bytes();
                    row_tiles[tx0] = u16::from(b[0]) + u16::from(b[1]);
                    row_tiles[tx0 + 1] = u16::from(b[2]) + u16::from(b[3]);
                    row_tiles[tx0 + 2] = u16::from(b[4]) + u16::from(b[5]);
                    row_tiles[tx0 + 3] = u16::from(b[6]) + u16::from(b[7]);
                }
                scan_tiles[si][lvl] = row_tiles;
            }
        }

        let mut out = Vec::new();
        for ai in 0..n_act {
            let f = active_f[ai];
            let si = copy_from[ai];
            let lvls = frame_lvls[f];
            for (lvl, tiles) in scan_tiles[si].iter().enumerate() {
                if ((lvls >> lvl) & 1) != 0 {
                    out.push((f as u8, lvl as u8, tiles.clone()));
                }
            }
        }
        let _ = k;
        out
    }

    /// Evaluates live tile `FlashArea` (`pixels` and `bounds` for `near_areas` in Phase 1).
    #[expect(
        clippy::cast_possible_truncation,
        reason = "frame row and column coordinates fit in u32"
    )]
    pub(crate) fn area_of_tile(
        &self,
        parent: Option<(&Self, &[u64])>,
        blk0: usize,
        place: usize,
        width: usize,
        first_row: usize,
        rows: usize,
    ) -> FlashArea {
        let thresh = place + 1;
        let mut area = FlashArea::default();
        if width.is_multiple_of(RING_BLOCK) {
            let blocks_per_row = width / RING_BLOCK;
            for row in 0..rows {
                let row_y = (first_row + row) as u32;
                let row_blk = blk0 + row * blocks_per_row;
                for bx in 0..blocks_per_row {
                    let blk = row_blk + bx;
                    let src = match parent {
                        Some((p, det)) if (det[blk >> 6] >> (blk & 63)) & 1 == 0 => p,
                        _ => self,
                    };
                    let active = cnt_ge_mask(&src.core[blk].cnt, thresh);
                    if active != 0 {
                        include_mask_area_no_edges(
                            &mut area,
                            active,
                            active,
                            (bx * RING_BLOCK) as u32,
                            row_y,
                        );
                    }
                }
            }
        } else {
            let mut px = blk0 * RING_BLOCK;
            for row in 0..rows {
                let row_y = (first_row + row) as u32;
                let mut col = 0_usize;
                while col < width {
                    let span = (RING_BLOCK - (px & 63)).min(width - col);
                    let blk = px >> 6;
                    let shift = px & 63;
                    let span_mask = if span == 64 {
                        !0_u64
                    } else {
                        ((1_u64 << span) - 1) << shift
                    };
                    let src = match parent {
                        Some((p, det)) if (det[blk >> 6] >> (blk & 63)) & 1 == 0 => p,
                        _ => self,
                    };
                    let active = (cnt_ge_mask(&src.core[blk].cnt, thresh) & span_mask) >> shift;
                    if active != 0 {
                        include_mask_area_no_edges(&mut area, active, active, col as u32, row_y);
                    }
                    col += span;
                    px += span;
                }
            }
        }
        area
    }

    /// Returns whether any pixel in this band exceeds `place` runs without paused runs.
    pub(crate) fn any_without_pause_band(
        &self,
        place: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> bool {
        let thresh = place + 1;
        let dp = self.build_delta_plan(target_frame, target_wf);
        for blk in 0..self.num_blocks {
            let Some((cnt, active)) = self.cnt_at_frame_block_ge_with_plan(blk, &dp, thresh) else {
                continue;
            };
            let paused = self.paused_in_win_mask(blk, target_frame, target_wf);
            let wo = if paused == 0 {
                active
            } else {
                active & !(paused & cnt_eq_mask(&cnt, thresh))
            };
            if wo != 0 {
                return true;
            }
        }
        false
    }

    /// Counts pixels in `[col_l..col_r)` on `local_row` with `>= runs` without paused runs.
    #[expect(
        clippy::too_many_arguments,
        reason = "window row count with band delta plan"
    )]
    pub(crate) fn count_row_without_paused(
        &self,
        local_row: usize,
        width: usize,
        col_l: usize,
        col_r: usize,
        runs: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        dp: &BandDeltaPlan,
    ) -> u32 {
        let mut total = 0_u32;
        let mut col = col_l;
        while col < col_r {
            let first = local_row * width + col;
            let blk = first >> 6;
            let shift = first & 63;
            let span = (RING_BLOCK - shift).min(col_r - col);
            let span_mask = if span == 64 {
                !0_u64
            } else {
                ((1_u64 << span) - 1) << shift
            };
            if let Some((cnt, active_all)) = self.cnt_at_frame_block_ge_with_plan(blk, dp, runs) {
                let active = active_all & span_mask;
                if active != 0 {
                    let paused = self.paused_in_win_mask(blk, target_frame, target_wf);
                    let wo = if paused == 0 {
                        active
                    } else {
                        active & !(paused & cnt_eq_mask(&cnt, runs))
                    };
                    total += wo.count_ones();
                }
            }
            col += span;
        }
        total
    }

    /// Fills one row of a cropped integral image (`fill_crop_at_frame`) directly from `BitSlicedBand`.
    #[expect(
        clippy::too_many_arguments,
        reason = "crop row integral fill with band delta plan"
    )]
    pub(crate) fn fill_crop_row(
        &self,
        local_row: usize,
        width: usize,
        crop_l: usize,
        crop_w: usize,
        runs: usize,
        check_pause: bool,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        dp: &BandDeltaPlan,
        sums: &mut [u32],
        above: &[u32],
    ) {
        let mut prefix = 0_u32;
        let mut local_x = 0_usize;
        while local_x < crop_w {
            let x = crop_l + local_x;
            let first = local_row * width + x;
            let blk = first >> 6;
            let shift = first & 63;
            let span = (RING_BLOCK - shift).min(crop_w - local_x);
            let span_mask = if span == 64 {
                !0_u64
            } else {
                ((1_u64 << span) - 1) << shift
            };
            let bits = if let Some((cnt, active_all)) =
                self.cnt_at_frame_block_ge_with_plan(blk, dp, runs)
            {
                let mut active = active_all & span_mask;
                if active != 0 && check_pause {
                    let paused = self.paused_in_win_mask(blk, target_frame, target_wf);
                    if paused != 0 {
                        active &= !(paused & cnt_eq_mask(&cnt, runs));
                    }
                }
                active >> shift
            } else {
                0
            };
            if bits == 0 {
                if above.is_empty() {
                    sums[local_x..local_x + span].fill(prefix);
                } else {
                    for k in 0..span {
                        sums[local_x + k] = prefix + above[local_x + k];
                    }
                }
            } else if span == 64 && bits == !0_u64 {
                if above.is_empty() {
                    for k in 0..64 {
                        prefix += 1;
                        sums[local_x + k] = prefix;
                    }
                } else {
                    for k in 0..64 {
                        prefix += 1;
                        sums[local_x + k] = prefix + above[local_x + k];
                    }
                }
            } else if above.is_empty() {
                for k in 0..span {
                    prefix += ((bits >> k) & 1) as u32;
                    sums[local_x + k] = prefix;
                }
            } else {
                for k in 0..span {
                    prefix += ((bits >> k) & 1) as u32;
                    sums[local_x + k] = prefix + above[local_x + k];
                }
            }
            local_x += span;
        }
    }

    /// Losslessly reconstructs `heads`, `places[1..ring]`, and optional `close` for this band
    /// when de-compacting to unpacked `direct == 0` mode (e.g. >65fps merge or legacy fallback).
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        reason = "lossless band decompression from bit-sliced storage into dense rings"
    )]
    pub(crate) fn unpack_to_dense(
        &self,
        ring: usize,
        edge_frames: Option<u32>,
        heads: &mut [HeadSlot],
        places: &mut [&mut [Run]],
        mut close: Option<&mut [[Run; 2]]>,
    ) {
        let len = self.pixels;
        let last_now = self.last_now;
        let cur_wf = self.cur_wf;
        for blk in 0..self.num_blocks {
            let core = &self.core[blk];
            let p_start = blk * RING_BLOCK;
            let p_end = (p_start + RING_BLOCK).min(len);
            let blk_len = p_end - p_start;
            let mut has_any = core.has_dir;
            if has_any == 0 {
                continue;
            }
            let paused_mask = self.paused_in_win_mask(blk, last_now, cur_wf);
            let mut pause_frame_of = [0_u32; 64];
            if paused_mask != 0 && !self.pause_blocks.is_empty() && self.band_epoch != 0 {
                let pb = &self.pause_blocks[blk];
                let mut pm = paused_mask;
                while pm != 0 {
                    let bit = pm.trailing_zeros() as usize;
                    pm &= pm - 1;
                    let off = extract_u6(pb, bit);
                    if off != 0 {
                        pause_frame_of[bit] = self.band_epoch + off - 1;
                    }
                }
            }
            // Collect up to `ring` newest run-start frames per pixel in `[cur_wf..=last_now]`
            // (and even older within 64 frames if needed for `places[0]` when `cnt == 0`).
            // Also track the newest qualifying Ofcom close pair per direction across ALL runs
            // in `scan_from..=last_now` so runs beyond `ring` still preserve `close`.
            let scan_from = cur_wf.min(last_now.saturating_sub(BS_RING_W as u32 - 1).max(1));
            let mut runs_buf = [[0_u32; 16]; 64];
            let mut runs_len = [0_u8; 64];
            let track_close = edge_frames.is_some() && close.is_some();
            let mut runs_total = [0_u8; 64];
            let mut prev_dir_f = [[0_u32; 2]; 64];
            let mut newest_close_f = [[0_u32; 2]; 64];
            if last_now >= scan_from && last_now > 0 {
                for t in (scan_from..=last_now).rev() {
                    let mut s = self.starts_at(t, blk);
                    while s != 0 {
                        let bit = s.trailing_zeros() as usize;
                        s &= s - 1;
                        let n = usize::from(runs_len[bit]);
                        if n < ring && n < 16 {
                            runs_buf[bit][n] = t;
                            runs_len[bit] = (n + 1) as u8;
                        }
                        if t >= cur_wf
                            && track_close
                            && let Some(ef) = edge_frames
                        {
                            let total = usize::from(runs_total[bit]);
                            let parity = total & 1;
                            let newer_f = prev_dir_f[bit][parity];
                            if newer_f != 0 && newest_close_f[bit][parity] == 0 && newer_f - t < ef
                            {
                                newest_close_f[bit][parity] = t;
                            }
                            prev_dir_f[bit][parity] = t;
                            runs_total[bit] = runs_total[bit].wrapping_add(1);
                        }
                    }
                }
            }
            let mask_valid = if blk_len == 64 {
                !0_u64
            } else {
                (1_u64 << blk_len) - 1
            };
            has_any &= mask_valid;
            while has_any != 0 {
                let bit = has_any.trailing_zeros() as usize;
                has_any &= has_any - 1;
                let local = p_start + bit;
                let dir_fall = ((core.last_dir >> bit) & 1) != 0;
                let newest_dir = if dir_fall {
                    Direction::Falling
                } else {
                    Direction::Rising
                };
                let tr_off = extract_u6(&core.last_tr_off, bit);
                let last_tr_frame = if tr_off != 0 && self.band_epoch != 0 {
                    self.band_epoch + tr_off - 1
                } else {
                    // Expired transition (`< cur_wf`): frame 1 (< cur_wf) preserves direction & expired recency!
                    1
                };
                heads[local].last = Run::packed(last_tr_frame, newest_dir, false);
                let n = usize::from(runs_len[bit]);
                if n > 0 {
                    let p_frame = pause_frame_of[bit];
                    for r in 0..n {
                        let f = runs_buf[bit][r];
                        let d = if (r & 1) == 0 {
                            newest_dir
                        } else {
                            newest_dir.opposite()
                        };
                        let is_p = f == p_frame && p_frame != 0;
                        let run = Run::packed(f, d, is_p);
                        if r == 0 {
                            heads[local].head = run;
                        } else if !places[r].is_empty() {
                            places[r][local] = run;
                        }
                    }
                    if edge_frames.is_some()
                        && let Some(cl) = close.as_deref_mut()
                    {
                        let mut newest_close = [Run::NONE; 2];
                        for (parity, d) in [(0_usize, newest_dir), (1_usize, newest_dir.opposite())]
                        {
                            let older_f = newest_close_f[bit][parity];
                            if older_f != 0 {
                                let is_p = older_f == p_frame && p_frame != 0;
                                newest_close[d.index()] = Run::packed(older_f, d, is_p);
                            }
                        }
                        cl[local] = newest_close;
                    }
                }
            }
        }
    }

    /// Whether any pixel in this band has at least `self_place + 1` runs in
    /// `[target_wf..=target_frame]` in `self` (or `self_parent`) and at least one run in
    /// `[target_wf..=target_frame]` in `other` (or `other_parent`).
    pub(crate) fn has_overlap_in_window_at(
        &self,
        self_parent: Option<(&Self, &[u64])>,
        other: &Self,
        other_parent: Option<(&Self, &[u64])>,
        self_place: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> bool {
        if target_wf > target_frame {
            return false;
        }
        let num_blocks = self.num_blocks;
        let needed = u8::try_from(self_place + 1).expect("place + 1 fits u8");
        for blk in 0..num_blocks {
            let red_band = match other_parent {
                Some((parent, det)) if (det[blk >> 6] >> (blk & 63)) & 1 == 0 => parent,
                _ => other,
            };
            let r_tile = red_band.div_tile_blocks(blk);
            let r_tblk = blk - r_tile * red_band.tile_blocks;
            let r_bmp_word = r_tblk >> 6;
            let r_bmp_bit = 1_u64 << (r_tblk & 63);
            let mut red_mask = 0_u64;
            for t in target_wf..=target_frame {
                let slot = (t as usize) & BS_RING_MASK;
                if red_band.slot_frame[slot] != t {
                    continue;
                }
                let base_idx = r_tile * BS_RING_W + slot;
                if (red_band.tile_has_start[base_idx * red_band.tile_bmp_words + r_bmp_word]
                    & r_bmp_bit)
                    == 0
                {
                    continue;
                }
                red_mask |= red_band.start_ring[base_idx * red_band.tile_blocks + r_tblk];
                if red_mask == u64::MAX {
                    break;
                }
            }
            if red_mask == 0 {
                continue;
            }
            let lum_band = match self_parent {
                Some((parent, det)) if (det[blk >> 6] >> (blk & 63)) & 1 == 0 => parent,
                _ => self,
            };
            let l_tile = lum_band.div_tile_blocks(blk);
            let l_tblk = blk - l_tile * lum_band.tile_blocks;
            let l_bmp_word = l_tblk >> 6;
            let l_bmp_bit = 1_u64 << (l_tblk & 63);
            let mut counts = [0_u8; 64];
            for t in target_wf..=target_frame {
                let slot = (t as usize) & BS_RING_MASK;
                if lum_band.slot_frame[slot] != t {
                    continue;
                }
                let base_idx = l_tile * BS_RING_W + slot;
                if (lum_band.tile_has_start[base_idx * lum_band.tile_bmp_words + l_bmp_word]
                    & l_bmp_bit)
                    == 0
                {
                    continue;
                }
                let mut m =
                    lum_band.start_ring[base_idx * lum_band.tile_blocks + l_tblk] & red_mask;
                while m != 0 {
                    let bit = m.trailing_zeros() as usize;
                    m &= m - 1;
                    counts[bit] = counts[bit].saturating_add(1);
                    if counts[bit] >= needed {
                        return true;
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::Bands;
    use crate::flash::counting::Counter;

    /// Differential fuzz test: verifies `BitSlicedBand` against reference `Counter::new`
    /// (`direct == 0`) across 150 frames of random transitions, pauses, Ofcom `ef = 9`,
    /// NHK `ring = 11` + `since`, historical lookbacks, and `unpack_to_dense`.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential fuzz across 150 frames plus Ofcom ring=7 unpack_to_dense close-pair regression"
    )]
    fn bit_sliced_band_matches_reference_counter_across_frames_pauses_and_edges() {
        let width = 128;
        let rows = 4;
        let pixels = width * rows;
        let bands = Bands::new(width);
        let ring = 11;
        let ef = 9_u32;
        let mut ref_c = Counter::new(
            u32::try_from(width).expect("width fits u32"),
            pixels,
            &[6, 10],
            Some(ef),
        );
        let mut bs = BitSlicedBand::new(pixels);
        let mut hist_total = [0_i64; 11];
        let mut state: u64 = 0xDEAD_BEEF_CAFE_BABE;
        let mut next_u64 = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        let mut prev_wf = 1_u32;
        for f in 1_u32..=150 {
            let wf = f.saturating_sub(24).max(1);
            bs.begin_batch_frames(f, f, wf);
            let mut tr = vec![None; pixels];
            let mut delta = [0_i32; 11];
            for blk in 0..bs.num_blocks {
                // Sparse/dense/pause-inducing patterns.
                let mode = next_u64() % 5;
                let (rw, fw) = if mode == 0 {
                    (0_u64, 0_u64)
                } else if mode == 1 {
                    let r = next_u64() & 0x0F0F_0F0F_0F0F_0F0F;
                    let fl = next_u64() & !r & 0xF0F0_F0F0_F0F0_F0F0;
                    (r, fl)
                } else {
                    let r = next_u64();
                    let fl = next_u64() & !r;
                    (r, fl)
                };
                for bit in 0..64 {
                    if (rw >> bit) & 1 != 0 {
                        tr[blk * 64 + bit] = Some(Direction::Rising);
                    } else if (fw >> bit) & 1 != 0 {
                        tr[blk * 64 + bit] = Some(Direction::Falling);
                    }
                }
                bs.record_block::<11>(blk, rw, fw, f, prev_wf, wf, &mut delta);
            }
            bs.cur_wf = wf;
            bs.last_now = f;
            prev_wf = wf;
            for p in 0..ring {
                hist_total[p] += i64::from(delta[p]);
            }
            ref_c.record(&tr, None, f, wf, None, &bands);

            // Check exact active totals at every place `0..ring`.
            for (p, &total) in hist_total.iter().enumerate().take(ring) {
                let expected = ref_c.flash_area(p + 1, wf, &bands).pixels;
                assert_eq!(
                    total.cast_unsigned(),
                    expected,
                    "frame {f} place {p} active count mismatch"
                );
            }

            // Check `over_snapshot_at_frame_band` at `place = 6` (Ofcom `ef = 9`) matches `flash_area`!
            let snap = bs.over_snapshot_at_frame_band(
                None,
                ring,
                width,
                0,
                rows,
                6,
                Some(ef),
                None,
                None,
                f,
                wf,
            );
            let ref_area = ref_c.flash_area(7, wf, &bands);
            match snap {
                None => assert_eq!(ref_area.pixels, 0, "frame {f} missed active area"),
                Some(s) => {
                    assert_eq!(s.area.pixels, ref_area.pixels, "frame {f} pixels mismatch");
                    assert_eq!(s.area.bounds, ref_area.bounds, "frame {f} bounds mismatch");
                    assert_eq!(
                        s.area.under, ref_area.under,
                        "frame {f} under[0..4] mismatch"
                    );
                }
            }
        }

        // Regression test (S2): Ofcom `ring = 7`, `ef = 9` with alternating run starts at
        // `[2, 3, 4, 5, 13, 14, 22, 23]` inside one window. Frame 2 is the 8th newest run
        // (beyond `ring = 7`), yet `(4, 2)` is the ONLY qualifying close pair in its direction.
        // Verify both direct `unpack_to_dense` AND full `Counter::materialize_from_bs` retain it
        // (including with a pause at frame 2).
        let seq = [2_u32, 3, 4, 5, 13, 14, 22, 23];
        for with_pause_at_2 in [false, true] {
            let mut ref_ofcom = Counter::new(
                u32::try_from(width).expect("width fits u32"),
                pixels,
                &[6],
                Some(ef),
            );
            let mut bs_ofcom = Counter::new(
                u32::try_from(width).expect("width fits u32"),
                pixels,
                &[6],
                Some(ef),
            )
            .compact(&[6], false);
            bs_ofcom.enable_or_convert_bitsliced(&bands);
            let mut bs_direct = BitSlicedBand::new(pixels);
            bs_direct.begin_batch_frames(1, 23, 1);

            let num_blocks = pixels / RING_BLOCK;
            let mut prev_wf = 1_u32;
            let mut cur_dir_idx = 0_usize;
            for f in 1_u32..=23 {
                let wf = if with_pause_at_2 && f >= 2 { 2 } else { 1 };
                let dir_opt = if with_pause_at_2 && f == 1 {
                    Some(Direction::Rising)
                } else if seq.contains(&f) {
                    let d = if cur_dir_idx.is_multiple_of(2) {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    };
                    cur_dir_idx += 1;
                    Some(d)
                } else {
                    None
                };
                let tr = vec![dir_opt; pixels];
                ref_ofcom.record(&tr, None, f, wf, None, &bands);

                let (rw, fw) = match dir_opt {
                    Some(Direction::Rising) => (!0_u64, 0_u64),
                    Some(Direction::Falling) => (0_u64, !0_u64),
                    None => (0_u64, 0_u64),
                };
                let mut delta = [0_i32; 11];
                for blk in 0..num_blocks {
                    bs_direct.record_block::<7>(blk, rw, fw, f, prev_wf, wf, &mut delta);
                }
                bs_direct.cur_wf = wf;
                bs_direct.last_now = f;

                let plan = super::super::counting::BandRecordPlan::for_packed(
                    f,
                    wf,
                    (f - wf) as usize + 1,
                );
                let rise_words = vec![rw; num_blocks];
                let fall_words = vec![fw; num_blocks];
                let mut recs = Vec::new();
                for (b_idx, mut b_ring) in bs_ofcom.band_rings_raw(&bands).into_iter().enumerate() {
                    b_ring.begin_batch_frames(f, f, wf);
                    let rec = if dir_opt.is_some() {
                        b_ring.record_packed_bits(&rise_words, &fall_words, plan)
                    } else {
                        b_ring.expire_band_packed(plan)
                    };
                    if let Some(r) = rec {
                        recs.push((b_idx, r));
                    }
                    b_ring.finish_batch_frames(f, wf);
                }
                bs_ofcom.apply_batch_frame_record(plan, recs);
                prev_wf = wf;
            }
            let final_wf = if with_pause_at_2 { 2 } else { 1 };
            let mut heads = vec![
                HeadSlot {
                    head: Run::NONE,
                    last: Run::NONE,
                };
                pixels
            ];
            let mut places_storage: Vec<Vec<Run>> = (0..7)
                .map(|p| {
                    if p > 0 {
                        vec![Run::NONE; pixels]
                    } else {
                        Vec::new()
                    }
                })
                .collect();
            let mut places_slices: Vec<&mut [Run]> =
                places_storage.iter_mut().map(Vec::as_mut_slice).collect();
            let mut close = vec![[Run::NONE; 2]; pixels];
            bs_direct.unpack_to_dense(
                7,
                Some(ef),
                &mut heads,
                &mut places_slices,
                Some(&mut close),
            );
            let expected_rising = Run::packed(2, Direction::Rising, with_pause_at_2);
            let expected_falling = Run::packed(3, Direction::Falling, false);
            for (px, &cl) in close.iter().enumerate() {
                assert_eq!(
                    cl[Direction::Rising.index()],
                    expected_rising,
                    "pause={with_pause_at_2} px={px} rising close mismatch"
                );
                assert_eq!(
                    cl[Direction::Falling.index()],
                    expected_falling,
                    "pause={with_pause_at_2} px={px} falling close mismatch"
                );
            }

            bs_ofcom.materialize_from_bs();
            let exp_area = ref_ofcom.flash_area(7, final_wf, &bands);
            let got_area = bs_ofcom.flash_area(7, final_wf, &bands);
            assert_eq!(
                got_area, exp_area,
                "pause={with_pause_at_2} unpacked Ofcom flash_area (including lenient under[0..4]) must match reference"
            );
            assert_eq!(got_area.under[2], pixels as u64);
            assert_eq!(
                got_area.under[3],
                if with_pause_at_2 { 0 } else { pixels as u64 }
            );
        }
    }

    #[test]
    fn for_each_current_run_mask_matches_find_current_run() {
        let blocks = 3_usize;
        let pixels = blocks * 64;
        let mut bs = BitSlicedBand::new(pixels);
        let mut state: u64 = 0xCAFE_BABE_1357_2468;
        let mut next_u64 = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        let mut prev_wf = 1_u32;
        for f in 1_u32..=90 {
            // Introduce occasional pause jumps so `pause_blocks` is actively populated.
            let wf = if f % 23 == 0 {
                f.saturating_sub(5).max(1)
            } else {
                f.saturating_sub(24).max(1)
            };
            bs.begin_batch_frames(f, f, wf);
            let mut delta = [0_i32; 11];
            for blk in 0..blocks {
                let rw = next_u64() & next_u64();
                let fw = (next_u64() & next_u64()) & !rw;
                bs.record_block::<11>(blk, rw, fw, f, prev_wf, wf, &mut delta);
            }
            bs.cur_wf = wf;
            bs.last_now = f;
            prev_wf = wf;

            if f % 7 == 0 {
                for blk in 0..blocks {
                    for min_f in [1_u32, wf, f.saturating_sub(4).max(1), f] {
                        let query_mask = next_u64();
                        let mut got_frame = [0_u32; 64];
                        let mut got_paused = [false; 64];
                        let mut seen = 0_u64;
                        bs.for_each_current_run_mask(
                            blk,
                            query_mask,
                            f,
                            min_f,
                            |run, hit, paused| {
                                assert_eq!(seen & hit, 0, "duplicate pixel emitted");
                                assert_eq!(paused & !hit, 0, "paused bits outside hit");
                                seen |= hit;
                                let mut hm = hit;
                                while hm != 0 {
                                    let bit = hm.trailing_zeros() as usize;
                                    hm &= hm - 1;
                                    got_frame[bit] = run;
                                    got_paused[bit] = ((paused >> bit) & 1) != 0;
                                }
                            },
                        );
                        for bit in 0..64 {
                            if ((query_mask >> bit) & 1) == 0 {
                                continue;
                            }
                            let expected = bs
                                .find_current_run(blk, bit, f)
                                .filter(|&(run, _)| run >= min_f);
                            match expected {
                                None => assert_eq!(
                                    got_frame[bit], 0,
                                    "f={f} blk={blk} bit={bit} min_f={min_f} unexpected hit"
                                ),
                                Some((exp_run, exp_p)) => {
                                    assert_eq!(
                                        got_frame[bit], exp_run,
                                        "f={f} blk={blk} bit={bit} min_f={min_f} run mismatch"
                                    );
                                    assert_eq!(
                                        got_paused[bit], exp_p,
                                        "f={f} blk={blk} bit={bit} min_f={min_f} pause mismatch"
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
        reason = "verifies NHK read_cache reuse across edge_frames modes, pauses, boxes, and since saturation"
    )]
    fn over_snapshot_tile_nhk_read_cache_reuse_is_bit_exact() {
        use super::super::tier::BitSlicedStrengthBand;
        use crate::rule_set::StrengthLimit;

        let width = 128_usize;
        let rows = 4_usize;
        let pixels = width * rows;
        let num_blocks = pixels / 64;
        let mut parent = BitSlicedBand::new(pixels);
        let mut child = BitSlicedBand::new(pixels);
        // Attach 6 of 8 blocks to parent; detach blocks 2 and 5.
        let detached = [0b0010_0100_u64];

        let mut tier_band = BitSlicedStrengthBand::new(num_blocks);
        let mut before = vec![0_u32; pixels];
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: crate::rule_set::Comparison::MoreThan,
            bright_state_share: None,
        };
        let unit = 65_536_u32;
        let boxes = Boxes::new(128, 4);

        let mut state: u64 = 0x55AA_33CC_7711_99EE;
        let mut next_u64 = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        let mut prev_wf = 1_u32;
        for f in 1_u32..=40 {
            let wf = f.saturating_sub(24).max(1);
            parent.begin_batch_frames(f, f, wf);
            child.begin_batch_frames(f, f, wf);
            tier_band.begin_batch_frames(f, f);

            let mut p_delta = [0_i32; 11];
            let mut c_delta = [0_i32; 11];
            let mut rise = vec![0_u64; num_blocks];
            let mut fall = vec![0_u64; num_blocks];
            let mut ns_words = vec![0_u64; num_blocks];
            let mut pn_words = vec![0_u64; num_blocks];
            let mut origins = vec![10 * unit; pixels];
            let mut lum = vec![10 * unit; pixels];

            for blk in 0..num_blocks {
                let is_det = ((detached[0] >> blk) & 1) != 0;
                // Keep block 0 quiet so c.active_mask == 0 skip is exercised!
                let (rw, fw) = if blk == 0 {
                    (0, 0)
                } else if f % 2 == 0 {
                    (next_u64() | 0x00FF_0000_0000_00FF, 0)
                } else {
                    (0, next_u64() | 0x00FF_0000_0000_00FF)
                };
                rise[blk] = rw;
                fall[blk] = fw;
                let (ns, pn, _) = if is_det {
                    child.record_block::<11>(blk, rw, fw, f, prev_wf, wf, &mut c_delta)
                } else {
                    parent.record_block::<11>(blk, rw, fw, f, prev_wf, wf, &mut p_delta)
                };
                ns_words[blk] = ns;
                pn_words[blk] = pn;
                for bit in 0..64 {
                    let px = blk * 64 + bit;
                    origins[px] = 10 * unit;
                    lum[px] = if (bit % 3) == 0 { 80 * unit } else { 30 * unit };
                }
            }
            parent.cur_wf = wf;
            parent.last_now = f;
            child.cur_wf = wf;
            child.last_now = f;
            prev_wf = wf;

            super::super::tier::RunStrengths::record_tile_bs_simple::<false, false>(
                limit,
                &mut tier_band,
                &mut before,
                0,
                &rise,
                &fall,
                None,
                &ns_words,
                &pn_words,
                None,
                true,
                &origins,
                &lum,
                f,
                wf,
                &child,
                Some((&parent, &detached)),
            );

            for parent_ef in [None, Some(9_u32)] {
                let mut cache = vec![SnapBlockCache::default(); num_blocks];
                let _p_snap = parent.over_snapshot_tile(
                    None,
                    0,
                    num_blocks,
                    11,
                    6,
                    parent_ef,
                    None,
                    Some((boxes, &rise, &fall)),
                    f,
                    wf,
                    width,
                    0,
                    rows,
                    Some(&mut cache),
                    None,
                );
                for need_since in [true, false] {
                    let with_rc = child.over_snapshot_tile(
                        Some((&parent, &detached)),
                        0,
                        num_blocks,
                        11,
                        6,
                        None,
                        Some((10, TierStrongRef::BitSliced(&tier_band), f, need_since)),
                        Some((boxes, &rise, &fall)),
                        f,
                        wf,
                        width,
                        0,
                        rows,
                        None,
                        Some((&cache, parent_ef)),
                    );
                    let without_rc = child.over_snapshot_tile(
                        Some((&parent, &detached)),
                        0,
                        num_blocks,
                        11,
                        6,
                        None,
                        Some((10, TierStrongRef::BitSliced(&tier_band), f, need_since)),
                        Some((boxes, &rise, &fall)),
                        f,
                        wf,
                        width,
                        0,
                        rows,
                        None,
                        None,
                    );
                    match (with_rc, without_rc) {
                        (None, None) => {}
                        (Some(a), Some(b)) => {
                            assert_eq!(a.area.pixels, b.area.pixels, "f={f} area.pixels");
                            assert_eq!(a.area.bounds, b.area.bounds, "f={f} area.bounds");
                            assert_eq!(a.area.under, b.area.under, "f={f} area.under");
                            assert_eq!(a.first_box_row, b.first_box_row, "f={f} first_box_row");
                            assert_eq!(a.box_counts, b.box_counts, "f={f} box_counts");
                            let ta = a.tier.expect("tier a");
                            let tb = b.tier.expect("tier b");
                            assert_eq!(ta.fast_area.pixels, tb.fast_area.pixels);
                            assert_eq!(ta.fast_area.bounds, tb.fast_area.bounds);
                            assert_eq!(ta.fast_area.under, tb.fast_area.under);
                            assert_eq!(ta.flashing.strong.pixels, tb.flashing.strong.pixels);
                            assert_eq!(ta.flashing.strong.bounds, tb.flashing.strong.bounds);
                            assert_eq!(ta.flashing.strong.under, tb.flashing.strong.under);
                            assert_eq!(ta.flashing.run_started, tb.flashing.run_started);
                            assert_eq!(
                                ta.flashing.run_started_without_pauses,
                                tb.flashing.run_started_without_pauses
                            );
                            assert_eq!(ta.since, tb.since);
                        }
                        (a, b) => panic!(
                            "f={f} parent_ef={parent_ef:?} need_since={need_since} Some/None mismatch: {} vs {}",
                            a.is_some(),
                            b.is_some()
                        ),
                    }
                }
            }
        }
    }

    #[test]
    fn csa_u64_and_bs_delta_acc_match_exact_popcounts() {
        let mut state: u64 = 0xD1B5_4A32_D192_ED03;
        let mut next_u64 = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        // Test all lengths 0..=80 including sparse, dense, all-ones, all-zeros, and random masks.
        for len in 0..=80_usize {
            let mut csa = CsaU64::default();
            let mut expected = 0_u64;
            for i in 0..len {
                let x = match i % 7 {
                    0 => 0,
                    1 => !0_u64,
                    2 => 1_u64 << (i & 63),
                    3 => next_u64() & next_u64(),
                    _ => next_u64(),
                };
                csa.push(x);
                expected += u64::from(x.count_ones());
                assert_eq!(csa.finish(), expected, "len={len} step={i} mismatch");
            }
        }

        // Verify BsDeltaAcc flush / flush_into / flush_dec_into across all 4 CSA levels + paused.
        let mut acc = BsDeltaAcc::ZERO;
        let mut exp_delta = [0_i32; 11];
        let mut exp_paused = 0_u64;
        for step in 0..75 {
            for (lv, exp_d) in exp_delta[..4].iter_mut().enumerate() {
                let inc_m = if step % 3 == 0 { 0 } else { next_u64() };
                let dec_m = if step % 4 == 0 { 0 } else { next_u64() };
                if inc_m != 0 {
                    acc.inc[lv].push_nz(inc_m);
                    *exp_d += i32::try_from(inc_m.count_ones()).unwrap();
                }
                if dec_m != 0 {
                    acc.dec[lv].push_nz(dec_m);
                    *exp_d -= i32::try_from(dec_m.count_ones()).unwrap();
                }
            }
            let pm = next_u64() & next_u64();
            if pm != 0 {
                acc.paused.push_nz(pm);
                exp_paused += u64::from(pm.count_ones());
            }
            let hi_slot = 4 + (step % 7);
            let hi_val = i32::try_from(next_u64() & 63).unwrap() - 32;
            acc.delta[hi_slot] += hi_val;
            exp_delta[hi_slot] += hi_val;
        }
        let (got_d, got_p) = acc.flush();
        assert_eq!(got_d, exp_delta, "BsDeltaAcc::flush delta mismatch");
        assert_eq!(got_p, exp_paused, "BsDeltaAcc::flush paused mismatch");

        let mut dst_d = [5_i32; 11];
        let mut dst_p = 17_u64;
        acc.flush_into(&mut dst_d, &mut dst_p);
        for lv in 0..11 {
            assert_eq!(dst_d[lv], 5 + exp_delta[lv]);
        }
        assert_eq!(dst_p, 17 + exp_paused);

        let mut dec_only = BsDeltaAcc::ZERO;
        let mut exp_dec = [0_i32; 11];
        for _ in 0..64 {
            for (lv, exp_d) in exp_dec[..4].iter_mut().enumerate() {
                let m = next_u64();
                if m != 0 {
                    dec_only.dec[lv].push_nz(m);
                    *exp_d -= i32::try_from(m.count_ones()).unwrap();
                }
            }
            dec_only.delta[5] -= 3;
            exp_dec[5] -= 3;
        }
        let mut got_dec = [0_i32; 11];
        dec_only.flush_dec_into(&mut got_dec);
        assert_eq!(got_dec, exp_dec, "BsDeltaAcc::flush_dec_into mismatch");
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential fuzz covering ge_u6_masks, cnt_after_exp_nz bypass, pure continuations, and multi-expiry"
    )]
    fn cnt_after_exp_nz_pure_continuation_and_ge_u6_masks_match_reference() {
        use super::super::counting::Counter;
        use crate::bands::Bands;

        // 1. Exhaustive `ge_u6_masks` vs `ge_u6` across all thresholds 1..=63 and EpochMasks edges.
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next_u64 = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..64 {
            let v = [
                next_u64(),
                next_u64(),
                next_u64(),
                next_u64(),
                next_u64(),
                next_u64(),
            ];
            for thresh in 1_u32..=63 {
                let em = EpochMasks::new(10, 72, 10 + thresh - 1, 8, 1);
                assert_eq!(em.wf_thresh, u8::try_from(thresh).unwrap());
                let got = ge_u6_masks(&v, &em.wf_ncm);
                let expected = ge_u6(&v, thresh);
                assert_eq!(got, expected, "ge_u6_masks mismatch at thresh={thresh}");
                if thresh == 1 {
                    assert_eq!(got, v[0] | v[1] | v[2] | v[3] | v[4] | v[5]);
                }
            }
            // Also verify wf_off == 0 (`new_wf < band_epoch` -> `wf_thresh == 1`) and `> 63` (`wf_thresh == 0`).
            let em_le = EpochMasks::new(20, 40, 15, 8, 1);
            assert_eq!(em_le.wf_thresh, 1);
            assert_eq!(
                ge_u6_masks(&v, &em_le.wf_ncm),
                v[0] | v[1] | v[2] | v[3] | v[4] | v[5]
            );
            let em_gt = EpochMasks::new(1, 63, 64, 8, 1);
            assert_eq!(em_gt.wf_thresh, 0);
        }

        // 2. Multi-frame differential fuzz targeting pure continuations, mixed exp+cont,
        //    wf_thresh == 1 (post-rebase), wf_thresh == 2, wf_thresh == 63, multi-expiry,
        //    and paused transitions against scalar `Counter`.
        let width = 128_usize;
        let rows = 6_usize;
        let pixels = width * rows; // 12 blocks
        let bands = Bands::new(width);
        let ring = 11_usize;
        let mut bs = BitSlicedBand::new(pixels);
        let mut ref_c = Counter::new(u32::try_from(width).unwrap(), pixels, &[6, 10], None);
        let mut hist_total = [0_i64; 11];
        let mut prev_wf = 1_u32;
        let mut prev_rise = vec![0_u64; bs.num_blocks];
        let mut prev_fall = vec![0_u64; bs.num_blocks];

        for f in 1_u32..=220 {
            // Mix: normal 1-frame window advance, multi-frame VFR jump, rebase boundary (every ~60 frames),
            // and stationary window.
            let wf = if f == 1 {
                1
            } else if f % 61 == 0 {
                // Force rebase + wf_thresh == 1 on the next frame!
                f.saturating_sub(2).max(prev_wf)
            } else if f % 29 == 0 {
                // Multi-frame expiry jump (exp > 1 frame).
                f.saturating_sub(8).max(prev_wf)
            } else if f % 17 == 0 {
                // Stationary window (`new_wf == old_wf`, `exp == 0`) for pure continuation fast path!
                prev_wf
            } else {
                f.saturating_sub(24).max(prev_wf)
            };

            bs.begin_batch_frames(f, f, wf);
            let mut tr = vec![None; pixels];
            let mut acc = BsDeltaAcc::ZERO;
            let em = bs.ensure_band_epoch(f, wf);
            let single_exp = wf == prev_wf + 1;
            let multi_exp = wf > prev_wf && !single_exp;

            let mut expected_paused_frame = 0_u64;
            for blk in 0..bs.num_blocks {
                let (rw, fw) = match (f + u32::try_from(blk).unwrap()) % 6 {
                    0 => {
                        // Pure continuation: identical direction to previous frame.
                        (prev_rise[blk], prev_fall[blk])
                    }
                    1 => {
                        // Opposite direction (flips runs -> increments cnt).
                        (prev_fall[blk], prev_rise[blk])
                    }
                    2 => {
                        // Quiet block (tests expiry-only path).
                        (0, 0)
                    }
                    3 => {
                        // Sparse same-direction + sparse opposite-direction (mixed cont + new start + pause).
                        let r = next_u64() & 0x0F0F_0F0F_0F0F_0F0F;
                        let fl = next_u64() & !r & 0xF0F0_F0F0_F0F0_F0F0;
                        (r, fl)
                    }
                    _ => {
                        let r = next_u64();
                        let fl = next_u64() & !r;
                        (r, fl)
                    }
                };
                prev_rise[blk] = rw;
                prev_fall[blk] = fw;
                for bit in 0..64 {
                    if (rw >> bit) & 1 != 0 {
                        tr[blk * 64 + bit] = Some(Direction::Rising);
                    } else if (fw >> bit) & 1 != 0 {
                        tr[blk * 64 + bit] = Some(Direction::Falling);
                    }
                }
                let (_ns, pn) = if multi_exp {
                    bs.record_block_acc(blk, rw, fw, f, prev_wf, wf, 11, &mut acc)
                } else {
                    let exp = if single_exp {
                        bs.starts_at(prev_wf, blk)
                    } else {
                        0
                    };
                    bs.record_block_with_exp_em_acc(blk, rw, fw, exp, f, &em, 11, &mut acc)
                };
                expected_paused_frame += u64::from(pn.count_ones());
            }
            let (delta, paused_total) = acc.flush();
            assert_eq!(
                paused_total, expected_paused_frame,
                "frame {f} (wf={wf}) CSA paused_total mismatch"
            );
            bs.cur_wf = wf;
            bs.last_now = f;
            prev_wf = wf;
            for (ht, &d) in hist_total[..ring].iter_mut().zip(&delta[..ring]) {
                *ht += i64::from(d);
            }
            ref_c.record(&tr, None, f, wf, None, &bands);

            for (p, &ht) in hist_total[..ring].iter().enumerate() {
                let expected = ref_c.flash_area(p + 1, wf, &bands).pixels;
                assert_eq!(
                    u64::try_from(ht).unwrap(),
                    expected,
                    "frame {f} (wf={wf}) place {p} active count mismatch"
                );
            }
            // Verify `under[0..4]` (including without-pauses) at place 6 (`cnt >= 7`) matches `Counter`!
            let snap = bs.over_snapshot_at_frame_band(
                None, ring, width, 0, rows, 6, None, None, None, f, wf,
            );
            let ref_area = ref_c.flash_area(7, wf, &bands);
            match snap {
                None => assert_eq!(ref_area.pixels, 0, "frame {f} missed active area"),
                Some(s) => {
                    assert_eq!(s.area.pixels, ref_area.pixels, "frame {f} pixels mismatch");
                    assert_eq!(s.area.bounds, ref_area.bounds, "frame {f} bounds mismatch");
                    assert_eq!(
                        s.area.under, ref_area.under,
                        "frame {f} under[0..4] mismatch"
                    );
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "multi-batch differential test for pause_undo gating and empty expire_tile"
    )]
    fn wave150_pause_undo_gating_3c_and_empty_expire_tile_3d() {
        let pixels = 256_usize;
        let blocks = pixels / 64;
        let mut bs_undo = BitSlicedBand::new(pixels);
        let mut bs_noundo = BitSlicedBand::new(pixels);

        // Batch 1: frames 1..=20 with repeated pauses in the same blocks!
        bs_undo.begin_batch_frames_with_undo(1, 20, 1, true);
        bs_noundo.begin_batch_frames_with_undo(1, 20, 1, false);

        let frames: &[(FrameNumber, FrameNumber)] = &[
            (1, 1),
            (2, 1),
            (10, 5), // pause overwrite #1
            (11, 5),
            (15, 12), // pause overwrite #2 on same pixels!
            (16, 13), // empty expiry slot check
            (17, 14), // empty expiry slot check
            (20, 15),
        ];
        let mut prev_wf = 1_u32;
        for &(f, wf) in frames {
            let rise = match f {
                1 | 10 | 15 => [0x0F0F_0F0F_0F0F_0F0F, !0_u64, 0, 1_u64 << 3],
                _ => [0_u64; 4],
            };
            let fall = [0_u64; 4];
            let has_tr = rise.iter().any(|&w| w != 0);
            let mut d_u = [0_i32; 11];
            let mut d_n = [0_i32; 11];
            if has_tr {
                let mut acc_u = BsDeltaAcc::ZERO;
                let mut acc_n = BsDeltaAcc::ZERO;
                let em_u = bs_undo.ensure_band_epoch(f, wf);
                let em_n = bs_noundo.ensure_band_epoch(f, wf);
                for blk in 0..blocks {
                    if wf > prev_wf && wf != prev_wf + 1 {
                        bs_undo.record_block_acc(
                            blk, rise[blk], fall[blk], f, prev_wf, wf, 7, &mut acc_u,
                        );
                        bs_noundo.record_block_acc(
                            blk, rise[blk], fall[blk], f, prev_wf, wf, 7, &mut acc_n,
                        );
                    } else {
                        let exp_u = if wf == prev_wf + 1 {
                            bs_undo.starts_at(prev_wf, blk)
                        } else {
                            0
                        };
                        let exp_n = if wf == prev_wf + 1 {
                            bs_noundo.starts_at(prev_wf, blk)
                        } else {
                            0
                        };
                        bs_undo.record_block_with_exp_em_acc(
                            blk, rise[blk], fall[blk], exp_u, f, &em_u, 7, &mut acc_u,
                        );
                        bs_noundo.record_block_with_exp_em_acc(
                            blk, rise[blk], fall[blk], exp_n, f, &em_n, 7, &mut acc_n,
                        );
                    }
                }
                let mut pu = 0_u64;
                let mut pn = 0_u64;
                acc_u.flush_into(&mut d_u, &mut pu);
                acc_n.flush_into(&mut d_n, &mut pn);
                assert_eq!(
                    (d_u, pu),
                    (d_n, pn),
                    "record delta/paused mismatch at f={f}"
                );
            } else {
                bs_undo.expire_tile(0, blocks, prev_wf, wf, 7, &mut d_u);
                bs_noundo.expire_tile(0, blocks, prev_wf, wf, 7, &mut d_n);
                assert_eq!(d_u, d_n, "expire_tile delta mismatch at f={f}");
            }
            bs_undo.cur_wf = wf;
            bs_undo.last_now = f;
            bs_noundo.cur_wf = wf;
            bs_noundo.last_now = f;
            prev_wf = wf;
        }
        assert!(
            !bs_undo.pause_undo.is_empty(),
            "record_undo=true must record pause overwrite entries"
        );
        assert!(
            bs_noundo.pause_undo.is_empty(),
            "record_undo=false must skip pause_undo pushes"
        );
        // Live end-of-batch pause masks MUST match bit-for-bit!
        for blk in 0..blocks {
            assert_eq!(
                bs_noundo.paused_in_win_mask_with_cur(blk, 20, 15, None),
                bs_undo.paused_in_win_mask_with_cur(blk, 20, 15, None),
                "live pause mask mismatch blk={blk}"
            );
            assert_eq!(
                (
                    bs_noundo.core[blk].cnt,
                    bs_noundo.core[blk].has_dir,
                    bs_noundo.core[blk].last_dir,
                    bs_noundo.core[blk].last_tr_off,
                    bs_noundo.core[blk].blk_newest_pause,
                    bs_noundo.core[blk].pause_any,
                ),
                (
                    bs_undo.core[blk].cnt,
                    bs_undo.core[blk].has_dir,
                    bs_undo.core[blk].last_dir,
                    bs_undo.core[blk].last_tr_off,
                    bs_undo.core[blk].blk_newest_pause,
                    bs_undo.core[blk].pause_any,
                ),
                "core mismatch blk={blk}"
            );
        }
    }

    /// Wave 181 differential test of tile-major `start_ring` across partial widths (`100`, `101`),
    /// 1080p (`1920`, `tile_blocks = 60`, 8 tiles), and 2048px (`tile_blocks = 64`, 8 tiles),
    /// verifying `BandCntWalker`, `BandDeltaPlan`, `CloseWindowSlots`, `coarse_tiles`,
    /// `expire_tile`, `has_tile_starts_at`, `copy_block_from`, and `try_reattach_detached_blocks`.
    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "multi-width tile-major start_ring differential test covering all readers and walkers"
    )]
    fn wave181_tile_major_start_ring_multi_width_and_walkers_match_ref() {
        let cases: &[(usize, usize, usize)] = &[
            (100, 4, 7),    // partial width 100 (1 tile, 7 blocks)
            (101, 4, 7),    // partial width 101 (1 tile, 7 blocks)
            (1920, 16, 60), // 1080p full band (8 tiles x 60 blocks = 480 blocks!)
            (2048, 16, 64), // 2048px full band (8 tiles x 64 blocks = 512 blocks!)
        ];
        let mut seed = 0x181B_57A2_4219_u64;
        let mut next_u64 = || -> u64 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            seed
        };

        for &(width, rows, tile_blocks) in cases {
            let pixels = width * rows;
            let num_blocks = pixels.div_ceil(RING_BLOCK);
            let mut tiled = BitSlicedBand::new_tiled(pixels, tile_blocks);
            let mut flat = BitSlicedBand::new(pixels);
            assert_eq!(tiled.num_blocks, num_blocks);
            assert_eq!(tiled.tile_blocks, tile_blocks.min(num_blocks));

            let frames: &[(FrameNumber, FrameNumber)] = &[
                (1, 1),
                (2, 1),
                (3, 1),
                (4, 1),
                (5, 1),
                (6, 1),
                (7, 1),
                (8, 1),
                (9, 1),
                (10, 2),
                (11, 3),
                (12, 4),
                (13, 5),
                (14, 6),
                (15, 7),
                (16, 8),
                (17, 9),
                (18, 10),
            ];
            tiled.begin_batch_frames(1, 18, 1);
            flat.begin_batch_frames(1, 18, 1);

            let mut prev_wf = 1_u32;
            let mut band_wrote = [[false; 20]; 1];
            let mut band_hist_f: Vec<Vec<u32>> = Vec::new();
            let mut hist_tot = [0_i64; 11];
            for (fi, &(now, wf)) in frames.iter().enumerate() {
                let mut acc_t = BsDeltaAcc::ZERO;
                let mut acc_f = BsDeltaAcc::ZERO;
                let quiet_frame = now == 12 || now == 15;
                if quiet_frame {
                    let mut dt = [0_i32; 11];
                    let mut df = [0_i32; 11];
                    for tile in 0..tiled.num_tiles {
                        let b0 = tile * tiled.tile_blocks;
                        let b1 = (b0 + tiled.tile_blocks).min(num_blocks);
                        assert_eq!(
                            tiled.has_tile_starts_at(b0, b1, prev_wf),
                            flat.has_tile_starts_at(b0, b1, prev_wf),
                            "has_tile_starts_at mismatch w={width} now={now} tile={tile}"
                        );
                        tiled.expire_tile(b0, b1, prev_wf, wf, 11, &mut dt);
                        flat.expire_tile(b0, b1, prev_wf, wf, 11, &mut df);
                    }
                    assert_eq!(dt, df, "expire_tile mismatch w={width} now={now}");
                    for (ht, &d) in hist_tot.iter_mut().zip(&dt) {
                        *ht += i64::from(d);
                    }
                } else {
                    band_wrote[0][fi] = true;
                    let em_f = flat.ensure_band_epoch(now, wf);
                    for tile in 0..tiled.num_tiles {
                        let b0 = tile * tiled.tile_blocks;
                        let b1 = (b0 + tiled.tile_blocks).min(num_blocks);
                        let em_t = tiled.ensure_tile_epoch(tile, now, wf);
                        for blk in b0..b1 {
                            let t_blk = blk - b0;
                            let (rw, fw) = if (blk + now as usize).is_multiple_of(5) {
                                let m = next_u64();
                                if now & 1 != 0 { (m, 0) } else { (0, m) }
                            } else if (blk + now as usize).is_multiple_of(7) {
                                let r = next_u64() & 0x0F0F_0F0F_0F0F_0F0F;
                                let f = next_u64() & !r & 0xF0F0_F0F0_F0F0_F0F0;
                                (r, f)
                            } else {
                                (0, 0)
                            };
                            let exp_t = if wf == prev_wf + 1 {
                                tiled.starts_at(prev_wf, blk)
                            } else {
                                0
                            };
                            let exp_f = if wf == prev_wf + 1 {
                                flat.starts_at(prev_wf, blk)
                            } else {
                                0
                            };
                            assert_eq!(
                                exp_t, exp_f,
                                "starts_at mismatch w={width} now={now} blk={blk}"
                            );
                            let res_t = tiled.record_block_tile_with_exp_em_acc(
                                blk, t_blk, rw, fw, exp_t, now, &em_t, 11, &mut acc_t,
                            );
                            let res_f = flat.record_block_with_exp_em_acc(
                                blk, rw, fw, exp_f, now, &em_f, 11, &mut acc_f,
                            );
                            assert_eq!(res_t, res_f);
                        }
                    }
                    let (dt, pt) = acc_t.flush();
                    let (df, pf) = acc_f.flush();
                    assert_eq!(
                        (dt, pt),
                        (df, pf),
                        "record delta mismatch w={width} now={now}"
                    );
                    for (ht, &d) in hist_tot.iter_mut().zip(&dt) {
                        *ht += i64::from(d);
                    }
                }
                tiled.cur_wf = wf;
                tiled.last_now = now;
                flat.cur_wf = wf;
                flat.last_now = now;
                prev_wf = wf;
                band_hist_f.push(
                    hist_tot
                        .iter()
                        .map(|&v| u32::try_from(v).unwrap())
                        .collect(),
                );
            }

            // 1. Verify `BandCntWalker` across all historical frames!
            let mut w_t = BandCntWalker::new(&tiled);
            let mut w_f = BandCntWalker::new(&flat);
            for &(tf, twf) in frames.iter().rev() {
                w_t.step_to(tf, twf);
                w_f.step_to(tf, twf);
                assert_eq!(
                    w_t.cnt(),
                    w_f.cnt(),
                    "BandCntWalker cnt mismatch w={width} tf={tf}"
                );
                assert_eq!(
                    w_t.blk_ge4(),
                    w_f.blk_ge4(),
                    "BandCntWalker blk_ge4 mismatch w={width} tf={tf}"
                );
            }

            // 2. Verify `BandDeltaPlan`, `CloseWindowSlots`, and `update_since_block_with_slots`!
            for &(tf, twf) in &[frames[8], frames[12], frames[17]] {
                let dp_t = tiled.build_delta_plan(tf, twf);
                let dp_f = flat.build_delta_plan(tf, twf);
                let sl_t = tiled.build_close_window_slots(tf, twf);
                let sl_f = flat.build_close_window_slots(tf, twf);
                let mut since_t = [None; 4];
                let mut since_f = [None; 4];
                let mut sat_t = false;
                let mut sat_f = false;
                for blk in 0..num_blocks {
                    let c_t = tiled.cnt_at_frame_block_ge_with_plan(blk, &dp_t, 4);
                    let c_f = flat.cnt_at_frame_block_ge_with_plan(blk, &dp_f, 4);
                    assert_eq!(c_t, c_f, "delta plan mismatch w={width} tf={tf} blk={blk}");
                    if let Some((cnt, act)) = c_t {
                        let pt = tiled.paused_in_win_mask_with_cur(blk, tf, twf, None);
                        let pf = flat.paused_in_win_mask_with_cur(blk, tf, twf, None);
                        assert_eq!(pt, pf);
                        let et = tiled.close_edges_masks_with_slots(
                            blk, &cnt, act, act, pt, tf, twf, 4, &sl_t,
                        );
                        let ef = flat.close_edges_masks_with_slots(
                            blk, &cnt, act, act, pf, tf, twf, 4, &sl_f,
                        );
                        assert_eq!(et, ef, "close_edges mismatch w={width} tf={tf} blk={blk}");
                        tiled.update_since_block_with_slots(
                            blk,
                            7,
                            &cnt,
                            act,
                            act,
                            pt,
                            tf,
                            twf,
                            &sl_t,
                            &mut since_t,
                            &mut sat_t,
                        );
                        flat.update_since_block_with_slots(
                            blk,
                            7,
                            &cnt,
                            act,
                            act,
                            pf,
                            tf,
                            twf,
                            &sl_f,
                            &mut since_f,
                            &mut sat_f,
                        );
                    }
                }
                assert_eq!(since_t, since_f, "tier_since mismatch w={width} tf={tf}");
            }

            // 3. Verify `coarse_tiles_band_multi_level` (both lvl=6-only and multi-level) when width % 64 == 0!
            if width.is_multiple_of(RING_BLOCK) {
                let lvls_6 = vec![1_u8 << 6; frames.len()];
                let fmask = (1_u32 << frames.len()) - 1;
                let ct6_t = tiled.coarse_tiles_band_multi_level::<20>(
                    0,
                    width,
                    rows,
                    11,
                    frames,
                    &lvls_6,
                    fmask,
                    &band_hist_f,
                    &band_wrote,
                );
                let ct6_f = flat.coarse_tiles_band_multi_level::<20>(
                    0,
                    width,
                    rows,
                    11,
                    frames,
                    &lvls_6,
                    fmask,
                    &band_hist_f,
                    &band_wrote,
                );
                assert_eq!(ct6_t, ct6_f, "coarse_tiles lvl=6 mismatch w={width}");

                let lvls_all = vec![0x7F_u8; frames.len()];
                let cta_t = tiled.coarse_tiles_band_multi_level::<20>(
                    0,
                    width,
                    rows,
                    11,
                    frames,
                    &lvls_all,
                    fmask,
                    &band_hist_f,
                    &band_wrote,
                );
                let cta_f = flat.coarse_tiles_band_multi_level::<20>(
                    0,
                    width,
                    rows,
                    11,
                    frames,
                    &lvls_all,
                    fmask,
                    &band_hist_f,
                    &band_wrote,
                );
                assert_eq!(cta_t, cta_f, "coarse_tiles multi-lvl mismatch w={width}");
            }

            // 4. Verify `copy_block_from` and `try_reattach_detached_blocks` on tiled storage!
            let mut child = BitSlicedBand::new_tiled(pixels, tile_blocks);
            child.cur_wf = tiled.cur_wf;
            child.last_now = tiled.last_now;
            let mut det = vec![0_u64; num_blocks.div_ceil(64)];
            for blk in (0..num_blocks).step_by(3) {
                child.copy_block_from(&tiled, blk, 1, tiled.last_now);
                det[blk >> 6] |= 1_u64 << (blk & 63);
            }
            let expected_re = det.iter().map(|w| w.count_ones() as usize).sum::<usize>();
            let got_re = tiled.try_reattach_detached_blocks(&child, &mut det, 10);
            assert_eq!(
                got_re, expected_re,
                "expected all identical blocks to reattach w={width}"
            );
            assert!(det.iter().all(|&w| w == 0));
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        reason = "comprehensive differential fuzz test of Wave 199 fused tile_hist vs coarse_tiles_band_multi_level"
    )]
    fn wave199_fused_tile_hist_matches_coarse_tiles_band_multi_level_bit_exact() {
        let mut rng = 0x199A_F00D_CAFE_55AA_u64;
        let mut next_u64 = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };

        // Verify `swar_pop16` and `swar_pop16_sum` on edge cases + random masks.
        for m in [
            0_u64,
            !0_u64,
            0x0000_0000_0000_FFFF,
            0x0000_0000_FFFF_0000,
            0x0000_FFFF_0000_0000,
            0xFFFF_0000_0000_0000,
            0x5555_5555_5555_5555,
            0xAAAA_AAAA_AAAA_AAAA,
            0x8001_0001_8000_0003,
        ] {
            let p = swar_pop16(m);
            let b = p.to_le_bytes();
            assert_eq!(
                u16::from_le_bytes([b[0], b[1]]),
                (m & 0xFFFF).count_ones() as u16
            );
            assert_eq!(
                u16::from_le_bytes([b[2], b[3]]),
                ((m >> 16) & 0xFFFF).count_ones() as u16
            );
            assert_eq!(
                u16::from_le_bytes([b[4], b[5]]),
                ((m >> 32) & 0xFFFF).count_ones() as u16
            );
            assert_eq!(
                u16::from_le_bytes([b[6], b[7]]),
                (m >> 48).count_ones() as u16
            );
            assert_eq!(swar_pop16_sum(p), m.count_ones().cast_signed());
        }
        for _ in 0..256 {
            let m = next_u64();
            let p = swar_pop16(m);
            let b = p.to_le_bytes();
            assert_eq!(
                u16::from_le_bytes([b[0], b[1]]),
                (m & 0xFFFF).count_ones() as u16
            );
            assert_eq!(
                u16::from_le_bytes([b[2], b[3]]),
                ((m >> 16) & 0xFFFF).count_ones() as u16
            );
            assert_eq!(
                u16::from_le_bytes([b[4], b[5]]),
                ((m >> 32) & 0xFFFF).count_ones() as u16
            );
            assert_eq!(
                u16::from_le_bytes([b[6], b[7]]),
                (m >> 48).count_ones() as u16
            );
            assert_eq!(swar_pop16_sum(p), m.count_ones().cast_signed());
        }

        for &(width, rows, tile_rows) in &[
            (64_usize, 16_usize, 2_usize),
            (192, 16, 2),
            (320, 8, 2),   // partial bottom band (like 1080p band 67)
            (1920, 16, 2), // full 1080p band (30 blocks/row, 480 blocks)
        ] {
            let pixels = width * rows;
            let num_blocks = pixels / RING_BLOCK;
            let tw = width / COARSE_TILE;
            let tile_blocks = ((tile_rows * width) / RING_BLOCK).max(1);
            let mut bs_fused = BitSlicedBand::new_tiled(pixels, tile_blocks);
            let mut bs_ref = BitSlicedBand::new_tiled(pixels, tile_blocks);
            bs_fused.enable_tile_hist(width);

            // Multi-batch schedule including:
            // - Batch 0: ramp up past lvl 6, pauses, and single-frame expirations
            // - Batch 1: VFR multi-frame expiry jump + empty frames + sparse updates
            // - Batch 2: >= 64-frame jump (fast-drain) followed by fresh activity
            let batches: &[&[(FrameNumber, FrameNumber)]] = &[
                &[
                    (1, 1),
                    (2, 1),
                    (3, 1),
                    (4, 1),
                    (5, 1),
                    (6, 1),
                    (7, 1),
                    (8, 1),
                    (9, 2),
                    (10, 3),
                    (11, 4),
                    (12, 5),
                ],
                &[
                    (13, 6),
                    (14, 7),
                    (15, 7),
                    (16, 10),
                    (17, 11),
                    (18, 12),
                    (19, 13),
                    (20, 16),
                    (21, 17),
                    (22, 18),
                    (23, 19),
                    (24, 20),
                ],
                &[
                    (95, 90),
                    (96, 90),
                    (97, 90),
                    (98, 90),
                    (99, 90),
                    (100, 90),
                    (101, 90),
                    (102, 91),
                    (103, 92),
                    (104, 93),
                ],
            ];

            let mut prev_wf = 1_u32;
            let mut band_ge = [0_i32; 7];
            for (batch_idx, frames) in batches.iter().enumerate() {
                let start_frame = frames[0].0;
                let end_frame = frames[frames.len() - 1].0;
                let first_wf = frames[0].1;
                let last_wf = frames[frames.len() - 1].1;
                bs_fused.begin_batch_frames(start_frame, end_frame, first_wf);
                bs_ref.begin_batch_frames(start_frame, end_frame, first_wf);

                let mut band_hist_f: Vec<Vec<u32>> = Vec::with_capacity(frames.len());
                let mut band_wrote = vec![[false; 12]; 1];
                let mut snapped: Vec<[Option<Vec<u16>>; 7]> = Vec::with_capacity(frames.len());

                for (fi, &(now, wf)) in frames.iter().enumerate() {
                    bs_fused.clear_tile_hist_dirty();
                    let is_empty_frame = fi % 4 == 2;
                    let mut delta_fused = [0_i32; 11];
                    let mut delta_ref = [0_i32; 11];
                    if is_empty_frame {
                        bs_fused.expire_tile(0, num_blocks, prev_wf, wf, 7, &mut delta_fused);
                        bs_ref.expire_tile(0, num_blocks, prev_wf, wf, 7, &mut delta_ref);
                    } else {
                        band_wrote[0][fi] = true;
                        let mut acc_f = BsDeltaAcc::ZERO;
                        let mut acc_r = BsDeltaAcc::ZERO;
                        let multi_exp = wf > prev_wf && wf != prev_wf + 1;
                        if multi_exp {
                            for blk in 0..num_blocks {
                                let (rw, fw) = if (blk + now as usize).is_multiple_of(3) {
                                    let m = next_u64();
                                    if (now + batch_idx as u32) & 1 != 0 {
                                        (m, 0)
                                    } else {
                                        (0, m)
                                    }
                                } else {
                                    (0, 0)
                                };
                                let rf = bs_fused
                                    .record_block_acc(blk, rw, fw, now, prev_wf, wf, 7, &mut acc_f);
                                let rr = bs_ref
                                    .record_block_acc(blk, rw, fw, now, prev_wf, wf, 7, &mut acc_r);
                                assert_eq!(rf, rr);
                            }
                        } else {
                            for tile in 0..bs_fused.num_tiles {
                                let b0 = tile * bs_fused.tile_blocks;
                                let b1 = (b0 + bs_fused.tile_blocks).min(num_blocks);
                                let em_f = bs_fused.ensure_tile_epoch(tile, now, wf);
                                let em_r = bs_ref.ensure_tile_epoch(tile, now, wf);
                                for blk in b0..b1 {
                                    let t_blk = blk - b0;
                                    let (rw, fw) = if (blk + now as usize).is_multiple_of(2) {
                                        let m = next_u64();
                                        if now & 1 != 0 { (m, 0) } else { (0, m) }
                                    } else if (blk + now as usize).is_multiple_of(5) {
                                        let r = next_u64() & 0x0F0F_0F0F_0F0F_0F0F;
                                        let f = next_u64() & !r & 0xF0F0_F0F0_F0F0_F0F0;
                                        (r, f)
                                    } else {
                                        (0, 0)
                                    };
                                    let exp_f = if wf == prev_wf + 1 {
                                        bs_fused.starts_at(prev_wf, blk)
                                    } else {
                                        0
                                    };
                                    let exp_r = if wf == prev_wf + 1 {
                                        bs_ref.starts_at(prev_wf, blk)
                                    } else {
                                        0
                                    };
                                    assert_eq!(exp_f, exp_r);
                                    if (rw | fw) == 0 {
                                        if exp_f != 0 {
                                            bs_fused.dec_block_exp_acc_t::<true>(
                                                blk, exp_f, 7, &mut acc_f,
                                            );
                                            bs_ref.dec_block_exp_acc(blk, exp_r, 7, &mut acc_r);
                                        }
                                    } else {
                                        let rf = bs_fused
                                            .record_block_tile_with_exp_em_acc_t::<true>(
                                                blk, t_blk, rw, fw, exp_f, now, &em_f, 7,
                                                &mut acc_f,
                                            );
                                        let rr = bs_ref.record_block_tile_with_exp_em_acc(
                                            blk, t_blk, rw, fw, exp_r, now, &em_r, 7, &mut acc_r,
                                        );
                                        assert_eq!(rf, rr);
                                    }
                                }
                            }
                        }
                        let (df, pf) = acc_f.flush();
                        let (dr, pr) = acc_r.flush();
                        assert_eq!((df, pf), (dr, pr), "delta mismatch w={width} now={now}");
                        delta_fused = df;
                        delta_ref = dr;
                    }
                    assert_eq!(delta_fused, delta_ref);
                    for lvl in 0..7 {
                        band_ge[lvl] += delta_fused[lvl];
                    }
                    prev_wf = wf;
                    band_hist_f.push(
                        band_ge
                            .iter()
                            .map(|&v| u32::try_from(v).expect("non-negative"))
                            .collect(),
                    );

                    // Snapshot using dirty-level reuse exactly as `run_wcag_stage_p1b` does!
                    let dirty = bs_fused.tile_hist_dirty();
                    let mut frame_snap: [Option<Vec<u16>>; 7] = core::array::from_fn(|_| None);
                    for lvl in 0..7 {
                        if band_ge[lvl] == 0 {
                            continue;
                        }
                        if fi > 0 && ((dirty >> lvl) & 1) == 0 && snapped[fi - 1][lvl].is_some() {
                            frame_snap[lvl] = snapped[fi - 1][lvl].clone();
                        } else {
                            let mut row = Vec::new();
                            bs_fused.append_tile_hist_level_u16(lvl, &mut row);
                            assert_eq!(row.len(), tw);
                            let sum: u32 = row.iter().map(|&v| u32::from(v)).sum();
                            assert_eq!(
                                sum,
                                u32::try_from(band_ge[lvl]).unwrap(),
                                "tile_hist sum != band_ge w={width} now={now} lvl={lvl}"
                            );
                            frame_snap[lvl] = Some(row);
                        }
                    }
                    snapped.push(frame_snap);
                }

                bs_fused.cur_wf = last_wf;
                bs_fused.last_now = end_frame;
                bs_ref.cur_wf = last_wf;
                bs_ref.last_now = end_frame;

                // Compare ALL 7 levels across ALL frames against `coarse_tiles_band_multi_level`!
                let lvls_all = vec![0x7F_u8; frames.len()];
                let fmask = (1_u32 << frames.len()) - 1;
                let ref_rows = bs_ref.coarse_tiles_band_multi_level::<12>(
                    0,
                    width,
                    rows,
                    7,
                    frames,
                    &lvls_all,
                    fmask,
                    &band_hist_f,
                    &band_wrote,
                );
                let mut ref_grid: Vec<[Vec<u16>; 7]> = (0..frames.len())
                    .map(|_| core::array::from_fn(|_| vec![0_u16; tw]))
                    .collect();
                for (f_u8, lvl_u8, row) in ref_rows {
                    ref_grid[usize::from(f_u8)][usize::from(lvl_u8)] = row;
                }
                for fi in 0..frames.len() {
                    for lvl in 0..7 {
                        let got = snapped[fi][lvl].clone().unwrap_or_else(|| vec![0_u16; tw]);
                        assert_eq!(
                            got, ref_grid[fi][lvl],
                            "fused tile_hist mismatch w={width} rows={rows} batch={batch_idx} fi={fi} lvl={lvl}"
                        );
                    }
                }
            }

            // Also verify late `enable_tile_hist` on an already-populated band matches identically!
            bs_ref.enable_tile_hist(width);
            assert_eq!(
                bs_ref.tile_hist, bs_fused.tile_hist,
                "late enable_tile_hist mismatch w={width}"
            );

            // Also verify `copy_block_from` preserves `tile_hist` invariant!
            let mut copy_bs = BitSlicedBand::new_tiled(pixels, tile_blocks);
            copy_bs.enable_tile_hist(width);
            copy_bs.cur_wf = bs_fused.cur_wf;
            copy_bs.last_now = bs_fused.last_now;
            for blk in 0..num_blocks {
                copy_bs.copy_block_from(&bs_fused, blk, 1, bs_fused.last_now);
            }
            assert_eq!(
                copy_bs.tile_hist, bs_fused.tile_hist,
                "copy_block_from tile_hist mismatch w={width}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "multi-batch differential test for advance_empty_batch vs full band stepping"
    )]
    fn wave199_advance_empty_batch_matches_full_band_stepping_bit_exact() {
        let width = 192_usize;
        let rows = 16_usize;
        let pixels = width * rows;
        let num_blocks = pixels / RING_BLOCK;
        let tile_blocks = (2 * width) / RING_BLOCK;
        let mut bs_skip = BitSlicedBand::new_tiled(pixels, tile_blocks);
        let mut bs_full = BitSlicedBand::new_tiled(pixels, tile_blocks);
        bs_skip.enable_tile_hist(width);
        bs_full.enable_tile_hist(width);

        // Batch 1: seed activity + pause, then let all runs expire completely so cnt == 0.
        bs_skip.begin_batch_frames(1, 10, 1);
        bs_full.begin_batch_frames(1, 10, 1);
        let mut prev_wf = 1_u32;
        for (now, wf) in [
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1),
            (5, 5),
            (6, 5),
            (7, 5),
            (8, 8),
            (9, 9),
            (10, 10),
        ] {
            let mut acc_s = BsDeltaAcc::ZERO;
            let mut acc_f = BsDeltaAcc::ZERO;
            for blk in 0..num_blocks {
                let (rw, fw) = if now == 1 || now == 3 {
                    (0x00FF_00FF_00FF_00FF, 0)
                } else if now == 2 {
                    (0, 0x00FF_00FF_00FF_00FF)
                } else if now == 6 {
                    // Same direction after pause!
                    (0x00FF_00FF_00FF_00FF, 0)
                } else {
                    (0, 0)
                };
                bs_skip.record_block_acc(blk, rw, fw, now, prev_wf, wf, 7, &mut acc_s);
                bs_full.record_block_acc(blk, rw, fw, now, prev_wf, wf, 7, &mut acc_f);
            }
            prev_wf = wf;
        }
        bs_skip.cur_wf = 10;
        bs_skip.last_now = 10;
        bs_full.cur_wf = 10;
        bs_full.last_now = 10;
        // Verify band is completely empty (`cnt == 0` everywhere, `tile_hist == 0`).
        assert!(bs_skip.core.iter().all(|c| c.cnt == [0; 6]));
        assert!(bs_skip.tile_hist.iter().all(|&w| w == 0));

        // Batches 2..8: empty batches spanning > 70 frames (forcing `band_epoch` rebase & ring wrap!).
        for b in 0..7_u32 {
            let start_frame = 11 + b * 12;
            let end_frame = start_frame + 11;
            let first_wf = start_frame.saturating_sub(2);
            let last_wf = end_frame.saturating_sub(2);
            // Fast path: `advance_empty_batch`.
            bs_skip.advance_empty_batch(start_frame, end_frame, first_wf, last_wf);
            // Full path: `begin_batch_frames` + per-frame `expire_tile` + commit `(end_frame, last_wf)`.
            bs_full.begin_batch_frames(start_frame, end_frame, first_wf);
            let mut f_wf = bs_full.cur_wf;
            for f in start_frame..=end_frame {
                let wf = f.saturating_sub(2);
                let mut delta = [0_i32; 11];
                bs_full.expire_tile(0, num_blocks, f_wf, wf, 7, &mut delta);
                assert_eq!(delta, [0; 11]);
                f_wf = wf;
            }
            bs_full.cur_wf = last_wf;
            bs_full.last_now = end_frame;

            assert_eq!(bs_skip.cur_wf, bs_full.cur_wf);
            assert_eq!(bs_skip.last_now, bs_full.last_now);
            assert_eq!(bs_skip.band_epoch, bs_full.band_epoch);
            assert_eq!(bs_skip.slot_frame, bs_full.slot_frame);
            assert_eq!(bs_skip.tile_has_start, bs_full.tile_has_start);
            assert_eq!(bs_skip.tile_hist, bs_full.tile_hist);
            assert_eq!(bs_skip.pause_undo.len(), bs_full.pause_undo.len());
            for blk in 0..num_blocks {
                assert_eq!(bs_skip.core[blk].cnt, bs_full.core[blk].cnt);
                assert_eq!(bs_skip.core[blk].last_tr_off, bs_full.core[blk].last_tr_off);
                assert_eq!(bs_skip.core[blk].has_dir, bs_full.core[blk].has_dir);
                assert_eq!(bs_skip.core[blk].last_dir, bs_full.core[blk].last_dir);
                assert_eq!(bs_skip.core[blk].pause_any, bs_full.core[blk].pause_any);
            }
        }

        // Batch 9: resume transitions (including same-direction paused starts) and verify identical results!
        let f0 = 95_u32;
        let f1 = 100_u32;
        bs_skip.begin_batch_frames(f0, f1, 93);
        bs_full.begin_batch_frames(f0, f1, 93);
        let mut p_wf = bs_skip.cur_wf;
        for f in f0..=f1 {
            let wf = f - 2;
            let mut acc_s = BsDeltaAcc::ZERO;
            let mut acc_f = BsDeltaAcc::ZERO;
            for blk in 0..num_blocks {
                let (rw, fw) = if f & 1 != 0 {
                    (0x00FF_00FF_00FF_00FF, 0)
                } else {
                    (0, 0x00FF_00FF_00FF_00FF)
                };
                let rs = bs_skip.record_block_acc(blk, rw, fw, f, p_wf, wf, 7, &mut acc_s);
                let rf = bs_full.record_block_acc(blk, rw, fw, f, p_wf, wf, 7, &mut acc_f);
                assert_eq!(rs, rf, "resumed record mismatch f={f} blk={blk}");
            }
            assert_eq!(acc_s.flush(), acc_f.flush(), "resumed delta mismatch f={f}");
            p_wf = wf;
        }
        assert_eq!(bs_skip.tile_hist, bs_full.tile_hist);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "multi-batch twin epoch alignment and reattach parity test"
    )]
    fn wave204_align_twin_epoch_unlocks_reattach_bit_exact() {
        let num_blocks = 120;
        let pixels = num_blocks * 64;
        let mut parent = BitSlicedBand::new_tiled(pixels, 60);
        let mut child = BitSlicedBand::new_tiled(pixels, 60);
        let mut ref_child = BitSlicedBand::new_tiled(pixels, 60);
        let mut detached = vec![0_u64; num_blocks.div_ceil(64)];

        // Batch 1 (frames 1..=20): both start at epoch 1; detach blocks 3 and 70 on frame 5
        // with differing transitions.
        parent.begin_batch_frames_with_undo(1, 20, 1, false);
        child.begin_batch_frames_with_undo(1, 20, 1, false);
        ref_child.begin_batch_frames_with_undo(1, 20, 1, false);
        let mut old_wf = 0_u32;
        for f in 1..=20_u32 {
            let wf = f.saturating_sub(15).max(1);
            let mut acc_p = BsDeltaAcc::ZERO;
            let mut acc_c = BsDeltaAcc::ZERO;
            let mut acc_r = BsDeltaAcc::ZERO;
            for blk in [3_usize, 70] {
                let (pr, pf) = if f % 2 == 1 {
                    (0x000F_u64, 0)
                } else {
                    (0, 0x000F_u64)
                };
                let (cr, cf) = if f == 5 {
                    (0x000F_u64, 0x00F0_u64)
                } else {
                    (pr, pf)
                };
                if f == 5 {
                    child.copy_block_from(&parent, blk, 1, f - 1);
                    detached[blk >> 6] |= 1_u64 << (blk & 63);
                }
                parent.record_block_acc(blk, pr, pf, f, old_wf, wf, 7, &mut acc_p);
                if (detached[blk >> 6] >> (blk & 63)) & 1 != 0 {
                    child.record_block_acc(blk, cr, cf, f, old_wf, wf, 7, &mut acc_c);
                }
                ref_child.record_block_acc(blk, cr, cf, f, old_wf, wf, 7, &mut acc_r);
            }
            old_wf = wf;
        }
        parent.last_now = 20;
        parent.cur_wf = old_wf;
        child.last_now = 20;
        child.cur_wf = old_wf;
        ref_child.last_now = 20;
        ref_child.cur_wf = old_wf;

        // Batches 2..=4 (frames 21..=80): identical transitions re-converge blocks 3 and 70 once
        // frame 5 leaves the 64-frame ring (`f >= 69`). Simulate realistic epoch drift by rebasing
        // `child` at frame 50 (`epoch = 35`) so when batch 4 (`65..=80, first_wf = 50`) rebases
        // `parent` (`80 - 1 >= 63 => epoch = 50`), `child` stays at `35` (`80 - 35 < 63`)!
        let mut wf_prev = old_wf;
        for (f0, f1) in [(21_u32, 40_u32), (41, 62), (63, 80)] {
            let batch_wf = f0.saturating_sub(15).max(1);
            parent.begin_batch_frames_with_undo(f0, f1, batch_wf, false);
            child.begin_batch_frames_with_undo(f0, f1, batch_wf, false);
            ref_child.begin_batch_frames_with_undo(f0, f1, batch_wf, false);
            if f0 == 41 {
                // Rebase child to `epoch = 26` mid-stream while parent stays at `epoch = 1`.
                child.align_twin_epoch(batch_wf, batch_wf, false);
                ref_child.align_twin_epoch(batch_wf, batch_wf, false);
            }
            for f in f0..=f1 {
                let wf = f.saturating_sub(15).max(1);
                let mut acc_p = BsDeltaAcc::ZERO;
                let mut acc_c = BsDeltaAcc::ZERO;
                let mut acc_r = BsDeltaAcc::ZERO;
                for blk in [3_usize, 70] {
                    let (rw, fw) = if f >= 75 {
                        if f % 2 == 1 {
                            (0x00FF_u64, 0)
                        } else {
                            (0, 0x00FF_u64)
                        }
                    } else {
                        (0, 0)
                    };
                    if rw != 0 || fw != 0 || wf > wf_prev {
                        parent.record_block_acc(blk, rw, fw, f, wf_prev, wf, 7, &mut acc_p);
                        child.record_block_acc(blk, rw, fw, f, wf_prev, wf, 7, &mut acc_c);
                        ref_child.record_block_acc(blk, rw, fw, f, wf_prev, wf, 7, &mut acc_r);
                    }
                }
                wf_prev = wf;
            }
            parent.last_now = f1;
            parent.cur_wf = wf_prev;
            child.last_now = f1;
            child.cur_wf = wf_prev;
            ref_child.last_now = f1;
            ref_child.cur_wf = wf_prev;
        }

        // Also exercise the `pause_any == 0` with stale `blk_newest_pause >= first_wf` case on blk 70.
        parent.core[70].blk_newest_pause = 76;
        parent.core[70].pause_any = 0;
        child.core[70].blk_newest_pause = 70;
        child.core[70].pause_any = 0;

        // Batch 5 (`81..=95`, `first_wf = 66`): `parent` is at epoch 50, `child` is at epoch 26 ->
        // after `begin_batch_frames_with_undo`, `parent` stays at 50 (`95 - 50 = 45 < 63`),
        // `child` rebases to `66` (`95 - 26 = 69 >= 63`), so epochs STILL differ (`50 != 66`)!
        let first_wf = 66_u32;
        parent.begin_batch_frames_with_undo(81, 95, first_wf, false);
        child.begin_batch_frames_with_undo(81, 95, first_wf, false);
        ref_child.begin_batch_frames_with_undo(81, 95, first_wf, false);

        assert_ne!(parent.band_epoch(), child.band_epoch());
        let before = parent.try_reattach_detached_blocks(&child, &mut detached, first_wf);
        assert_eq!(
            before, 0,
            "mismatched epochs must block reattach before alignment"
        );

        // Align twin epochs up to max_epoch <= first_wf (66), then reattach!
        let target_ep = parent.band_epoch().max(child.band_epoch()).min(first_wf);
        parent.align_twin_epoch(target_ep, first_wf, false);
        child.align_twin_epoch(target_ep, first_wf, false);
        assert_eq!(parent.band_epoch(), child.band_epoch());
        let after = parent.try_reattach_detached_blocks(&child, &mut detached, first_wf);
        assert_eq!(
            after, 2,
            "epoch alignment + pause_any==0 must reattach both converged blocks"
        );
        assert!(detached.iter().all(|&w| w == 0));

        // Continue recording frames 81..=95 with reattached parent vs independent `ref_child` and
        // verify 100% bit-exact deltas, pause counts, and final state.
        for f in 81..=95_u32 {
            let wf = f - 15;
            let mut acc_p = BsDeltaAcc::ZERO;
            let mut acc_r = BsDeltaAcc::ZERO;
            for blk in [3_usize, 70] {
                let (rw, fw) = if f % 3 == 0 {
                    (0x0F0F_u64, 0)
                } else {
                    (0, 0x0F0F_u64)
                };
                let rp = parent.record_block_acc(blk, rw, fw, f, wf_prev, wf, 7, &mut acc_p);
                let rr = ref_child.record_block_acc(blk, rw, fw, f, wf_prev, wf, 7, &mut acc_r);
                assert_eq!(rp, rr, "post-reattach record mismatch f={f} blk={blk}");
            }
            assert_eq!(
                acc_p.flush(),
                acc_r.flush(),
                "post-reattach delta mismatch f={f}"
            );
            wf_prev = wf;
        }
        for blk in [3_usize, 70] {
            assert_eq!(parent.core[blk].cnt, ref_child.core[blk].cnt);
            assert_eq!(parent.core[blk].has_dir, ref_child.core[blk].has_dir);
            assert_eq!(parent.core[blk].last_dir, ref_child.core[blk].last_dir);
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "exhaustive Wave 229b verification of fused dec_and_inc_acc/tile, 176B BsDecAcc, commit_tile_starts_bmp, and expire_tile"
    )]
    fn wave229b_fused_dec_and_inc_acc_tile_bs_dec_acc_and_commit_bmp_bit_exact() {
        assert_eq!(core::mem::size_of::<BitSlicedCore>(), 128);
        assert_eq!(core::mem::size_of::<BsDecAcc>(), 176);

        // 1. Exhaustive verification of `dec_and_inc_acc` AND `dec_and_inc_tile` (`TRACK_TILE = true`)
        //    across all counts `0..=63` for both `MAX_RING = 7` and `MAX_RING = 11`, including
        //    boundary transitions (`5 -> 6`, `6 -> 5`, `3 -> 4`, `4 -> 3`, `10 -> 11`, `11 -> 10`,
        //    `62 -> 63`, `63 -> 62`), exact `may_be_ge6` return, and exact 4×16-bit `tile_hist` + dirty!
        let pack_counts = |vals: &[u8; 64]| -> [u64; 6] {
            let mut c = [0_u64; 6];
            for (bit, &v) in vals.iter().enumerate() {
                for (p, plane) in c.iter_mut().enumerate() {
                    if ((v >> p) & 1) != 0 {
                        *plane |= 1_u64 << bit;
                    }
                }
            }
            c
        };
        let pack_tile_hist_ref = |vals: &[u8; 64], bpr: usize, bx: usize| -> Vec<u64> {
            let mut hist = vec![0_u64; 7 * bpr];
            for lvl in 0..7 {
                let mut m = 0_u64;
                for (bit, &v) in vals.iter().enumerate() {
                    if usize::from(v) > lvl {
                        m |= 1_u64 << bit;
                    }
                }
                hist[lvl * bpr + bx] = swar_pop16(m);
            }
            hist
        };
        let mut rng = 0x229B_F00D_CAFE_BABE_u64;
        let mut next_u64 = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };

        // Targeted boundary cases for `may_be_ge6` and `tile_hist`:
        let boundary_cases: &[([u8; 64], u64, u64)] = &[
            // 5 -> 6 flips may_be_ge6 from false to true
            (
                {
                    let mut v = [0_u8; 64];
                    v[7] = 5;
                    v
                },
                0,
                1_u64 << 7,
            ),
            // 6 -> 5 flips may_be_ge6 from true to false
            (
                {
                    let mut v = [0_u8; 64];
                    v[7] = 6;
                    v
                },
                1_u64 << 7,
                0,
            ),
            // 6 -> 5 on lane 7 while lane 9 does 5 -> 6 keeps may_be_ge6 true
            (
                {
                    let mut v = [0_u8; 64];
                    v[7] = 6;
                    v[9] = 5;
                    v
                },
                1_u64 << 7,
                1_u64 << 9,
            ),
            // Untouched lane at 6 while lane 0 does 0 -> 1 and lane 1 does 1 -> 0 keeps may_be_ge6 true
            (
                {
                    let mut v = [0_u8; 64];
                    v[1] = 1;
                    v[20] = 6;
                    v
                },
                1_u64 << 1,
                1_u64 << 0,
            ),
            // Untouched lane at 5 while lane 0 does 2 -> 3 and lane 1 does 3 -> 2 stays false
            (
                {
                    let mut v = [0_u8; 64];
                    v[0] = 2;
                    v[1] = 3;
                    v[20] = 5;
                    v
                },
                1_u64 << 1,
                1_u64 << 0,
            ),
            // All 64 lanes spanning 0..64 with disjoint dec & inc across all four 16-pixel sub-tiles
            (
                core::array::from_fn(|i| u8::try_from(i).expect("0..64 fits u8")),
                0xAAAA_AAAA_AAAA_AAAA, // odd lanes (1, 3, ..., 63) decrement
                0x5555_5555_5555_5555, // even lanes (0, 2, ..., 62) increment
            ),
        ];

        for case_idx in 0..(boundary_cases.len() + 200) {
            let (init_vals, dec, inc) = if case_idx < boundary_cases.len() {
                boundary_cases[case_idx]
            } else {
                let mut vals = [0_u8; 64];
                let mut dec_m = 0_u64;
                let mut inc_m = 0_u64;
                let max_v: u8 = if case_idx % 3 == 0 {
                    5
                } else if case_idx % 3 == 1 {
                    15
                } else {
                    63
                };
                for (bit, slot) in vals.iter_mut().enumerate() {
                    let r = next_u64();
                    let v = u8::try_from(r % (u64::from(max_v) + 1)).expect("<= 63 fits u8");
                    *slot = v;
                    match (r >> 8) & 3 {
                        1 if v >= 1 => dec_m |= 1_u64 << bit,
                        2 if v < 63 => inc_m |= 1_u64 << bit,
                        _ => {}
                    }
                }
                (vals, dec_m, inc_m)
            };

            let mut ref_vals = init_vals;
            let mut exp_delta_7 = [0_i32; 11];
            let mut exp_delta_11 = [0_i32; 11];
            let mut exp_dirty = 0_u8;
            for bit in 0..64 {
                let old_v = init_vals[bit];
                let new_v = if (dec >> bit) & 1 != 0 {
                    old_v - 1
                } else if (inc >> bit) & 1 != 0 {
                    old_v + 1
                } else {
                    old_v
                };
                ref_vals[bit] = new_v;
                for lvl in 0..11 {
                    let old_above = usize::from(old_v) > lvl;
                    let new_above = usize::from(new_v) > lvl;
                    let diff = i32::from(new_above) - i32::from(old_above);
                    if lvl < 7 {
                        exp_delta_7[lvl] += diff;
                        if old_above != new_above {
                            exp_dirty |= 1_u8 << lvl;
                        }
                    }
                    exp_delta_11[lvl] += diff;
                }
            }
            let exp_cnt = pack_counts(&ref_vals);
            let exp_ge6 = ref_vals.iter().any(|&v| v >= 6);

            let mut c7 = pack_counts(&init_vals);
            let mut acc7 = BsDeltaAcc::ZERO;
            let got_ge6_7 = dec_and_inc_acc(&mut c7, dec, inc, 7, &mut acc7);
            assert_eq!(
                c7, exp_cnt,
                "dec_and_inc_acc<7> cnt mismatch case={case_idx}"
            );
            assert_eq!(
                acc7.flush().0,
                exp_delta_7,
                "dec_and_inc_acc<7> delta mismatch case={case_idx}"
            );
            assert_eq!(
                got_ge6_7, exp_ge6,
                "dec_and_inc_acc<7> may_be_ge6 mismatch case={case_idx}"
            );

            let mut c11 = pack_counts(&init_vals);
            let mut acc11 = BsDeltaAcc::ZERO;
            let got_ge6_11 = dec_and_inc_acc(&mut c11, dec, inc, 11, &mut acc11);
            assert_eq!(
                c11, exp_cnt,
                "dec_and_inc_acc<11> cnt mismatch case={case_idx}"
            );
            assert_eq!(
                acc11.flush().0,
                exp_delta_11,
                "dec_and_inc_acc<11> delta mismatch case={case_idx}"
            );
            assert_eq!(
                got_ge6_11, exp_ge6,
                "dec_and_inc_acc<11> may_be_ge6 mismatch case={case_idx}"
            );

            // Verify fused `dec_and_inc_tile` (`TRACK_TILE = true`) for max_ring = 7 and 11!
            let bpr = 5_usize;
            let bx = case_idx % bpr;
            let exp_hist = pack_tile_hist_ref(&ref_vals, bpr, bx);

            let mut ct7 = pack_counts(&init_vals);
            let mut dt7 = [0_i32; 11];
            let mut th7 = pack_tile_hist_ref(&init_vals, bpr, bx);
            let mut dirty7 = 0_u8;
            let got_tile_ge6_7 = dec_and_inc_tile(
                &mut ct7,
                dec,
                inc,
                7,
                &mut dt7,
                &mut th7,
                bpr,
                bx,
                &mut dirty7,
            );
            assert_eq!(
                ct7, exp_cnt,
                "dec_and_inc_tile<7> cnt mismatch case={case_idx}"
            );
            assert_eq!(
                dt7, exp_delta_7,
                "dec_and_inc_tile<7> delta mismatch case={case_idx}"
            );
            assert_eq!(
                th7, exp_hist,
                "dec_and_inc_tile<7> tile_hist mismatch case={case_idx}"
            );
            assert_eq!(
                dirty7, exp_dirty,
                "dec_and_inc_tile<7> dirty mismatch case={case_idx}"
            );
            assert_eq!(
                got_tile_ge6_7, exp_ge6,
                "dec_and_inc_tile<7> may_be_ge6 mismatch case={case_idx}"
            );

            let mut tile_cnt11 = pack_counts(&init_vals);
            let mut dt11 = [0_i32; 11];
            let mut th11 = pack_tile_hist_ref(&init_vals, bpr, bx);
            let mut dirty11 = 0_u8;
            let got_tile_ge6_11 = dec_and_inc_tile(
                &mut tile_cnt11,
                dec,
                inc,
                11,
                &mut dt11,
                &mut th11,
                bpr,
                bx,
                &mut dirty11,
            );
            assert_eq!(
                tile_cnt11, exp_cnt,
                "dec_and_inc_tile<11> cnt mismatch case={case_idx}"
            );
            assert_eq!(
                dt11, exp_delta_11,
                "dec_and_inc_tile<11> delta mismatch case={case_idx}"
            );
            assert_eq!(
                th11, exp_hist,
                "dec_and_inc_tile<11> tile_hist mismatch case={case_idx}"
            );
            assert_eq!(
                dirty11, exp_dirty,
                "dec_and_inc_tile<11> dirty mismatch case={case_idx}"
            );
            assert_eq!(
                got_tile_ge6_11, exp_ge6,
                "dec_and_inc_tile<11> may_be_ge6 mismatch case={case_idx}"
            );
        }

        // 2. Verify `commit_tile_starts_bmp` across aligned (`local0 = 0, 64`) and unaligned
        //    (`local0 = 17, 50` crossing the 64-bit word boundary) offsets vs `store_starts_tile_fast`.
        let mut bs_hoist = BitSlicedBand::new_tiled(256 * 64, 128); // 2 tiles, tbw = 2
        let mut bs_fast = BitSlicedBand::new_tiled(256 * 64, 128);
        bs_hoist.begin_batch_frames(1, 20, 1);
        bs_fast.begin_batch_frames(1, 20, 1);
        for &(tile, local0, new_bmp, frame) in &[
            (0_usize, 0_usize, 0x8000_0000_0000_0001_u64, 3_u32),
            (0, 64, 0x0F0F_00FF_0000_0003_u64, 3),
            (1, 17, 0xFFFF_0000_0000_FFFF_u64, 5), // crosses bit 64 into word 1!
            (1, 50, 0x0000_0000_003F_FFFF_u64, 5), // bits 50..72!
        ] {
            let em_h = bs_hoist.ensure_tile_epoch(tile, frame, 1);
            let em_f = bs_fast.ensure_tile_epoch(tile, frame, 1);
            let mut m = new_bmp;
            while m != 0 {
                let i = m.trailing_zeros() as usize;
                m &= m - 1;
                let mask = 0x1111_2222_3333_4444_u64 ^ (i as u64);
                bs_hoist.start_ring[em_h.now_ring_base + local0 + i] = mask;
                bs_fast.store_starts_tile_fast(frame, &em_f, local0 + i, mask);
            }
            bs_hoist.commit_tile_starts_bmp(frame, &em_h, local0, new_bmp);
        }
        assert_eq!(bs_hoist.slot_frame, bs_fast.slot_frame);
        assert_eq!(bs_hoist.tile_has_start, bs_fast.tile_has_start);
        assert_eq!(bs_hoist.start_ring, bs_fast.start_ring);

        // 3. Verify `expire_tile` (`BsDecAcc` 176 B) across empty-slot, empty-bitmap, single-tile,
        //    multi-frame, multi-tile, wide-tile (`tbw = 2`), >= 64-frame jump, and `TRACK_TILE = true`!
        for &(num_blocks, tile_blocks, track_tile) in &[
            (60_usize, 60_usize, false),
            (120, 60, false),
            (140, 128, false),
            (60, 30, true), // width = 30 * 64 = 1920
        ] {
            let mut bs_exp = BitSlicedBand::new_tiled(num_blocks * 64, tile_blocks);
            let mut bs_ref = BitSlicedBand::new_tiled(num_blocks * 64, tile_blocks);
            if track_tile {
                bs_exp.enable_tile_hist(tile_blocks * 64);
                bs_ref.enable_tile_hist(tile_blocks * 64);
            }
            bs_exp.begin_batch_frames(1, 30, 1);
            bs_ref.begin_batch_frames(1, 30, 1);
            let mut prev_wf = 0_u32;
            for f in 1..=20_u32 {
                let wf = f.saturating_sub(14).max(1);
                let mut acc_e = BsDeltaAcc::ZERO;
                let mut acc_r = BsDeltaAcc::ZERO;
                for blk in 0..num_blocks {
                    // Leave every 3rd block empty so empty-tile/sub-tile bitmap fast skips trigger.
                    let (rw, fw) = if blk % 3 == 0 {
                        (0, 0)
                    } else if f & 1 == 1 {
                        (next_u64(), 0)
                    } else {
                        (0, next_u64())
                    };
                    bs_exp.record_block_acc(blk, rw, fw, f, prev_wf, wf, 7, &mut acc_e);
                    bs_ref.record_block_acc(blk, rw, fw, f, prev_wf, wf, 7, &mut acc_r);
                }
                prev_wf = wf;
            }
            // Test empty-slot expiry, single-frame expiry, multi-frame expiry, and >=64 jump drain!
            for &(old_wf, new_wf) in &[
                (prev_wf, prev_wf + 1), // single-frame fast path
                (prev_wf + 1, prev_wf + 2),
                (prev_wf + 2, prev_wf + 6),  // multi-frame path
                (prev_wf + 6, prev_wf + 80), // >= 64-frame drain path
            ] {
                let mut d_exp = [0_i32; 11];
                let mut d_ref = [0_i32; 11];
                if track_tile {
                    // Expire tile-by-tile to hit single-tile fast path!
                    for t0 in (0..num_blocks).step_by(tile_blocks) {
                        let t1 = (t0 + tile_blocks).min(num_blocks);
                        bs_exp.expire_tile(t0, t1, old_wf, new_wf, 7, &mut d_exp);
                    }
                } else {
                    bs_exp.expire_tile(0, num_blocks, old_wf, new_wf, 7, &mut d_exp);
                }
                let mut acc_r = BsDeltaAcc::ZERO;
                for blk in 0..num_blocks {
                    bs_ref.expire_block_acc(blk, old_wf, new_wf, 7, &mut acc_r);
                }
                acc_r.flush_dec_into(&mut d_ref);
                assert_eq!(
                    d_exp, d_ref,
                    "expire_tile mismatch nb={num_blocks} tb={tile_blocks} track={track_tile} {old_wf}..{new_wf}"
                );
                assert_eq!(bs_exp.tile_hist, bs_ref.tile_hist);
                for blk in 0..num_blocks {
                    assert_eq!(bs_exp.core[blk].cnt, bs_ref.core[blk].cnt);
                }
            }
        }
    }

    #[test]
    fn tile_pos_barrett_exact_exhaustive_and_fallback() {
        // 1. Exhaustive verification across ALL tb in 1..=512 (powers of 2, primes, tb=1, tb=60)
        //    and ALL blk in 0..=4096 (covering up to 16K bands), plus key large-blk fallback cases.
        for tb in 1..=512_usize {
            let band = BitSlicedBand::new_tiled(2 * tb * RING_BLOCK, tb);
            assert_eq!(band.tile_blocks, tb);
            assert_eq!(band.num_tiles, 2);
            assert_ne!(band.tb_recip, 0);
            for blk in 0..=4096_usize {
                let expected = (blk / tb, blk % tb);
                assert_eq!(
                    band.tile_pos(blk),
                    expected,
                    "tile_pos mismatch tb={tb} blk={blk}"
                );
                assert_eq!(
                    band.tile_of(blk),
                    expected.0,
                    "tile_of mismatch tb={tb} blk={blk}"
                );
            }
            for blk in [65_534_usize, 65_535, 65_536, 65_537, 100_000, 1_000_000] {
                let expected = (blk / tb, blk % tb);
                assert_eq!(
                    band.tile_pos(blk),
                    expected,
                    "large-blk tile_pos mismatch tb={tb} blk={blk}"
                );
                assert_eq!(
                    band.tile_of(blk),
                    expected.0,
                    "large-blk tile_of mismatch tb={tb} blk={blk}"
                );
            }
        }

        // 2. Boundary Barrett tb values (65_535, 65_536) and large-tb fallback (65_537).
        for &(tb, expect_barrett) in &[
            (65_535_usize, true),
            (65_536_usize, true),
            (65_537_usize, false),
        ] {
            let band = BitSlicedBand::new_tiled(2 * tb * RING_BLOCK, tb);
            assert_eq!(band.tile_blocks, tb);
            assert_eq!(band.num_tiles, 2);
            assert_eq!(band.tb_recip != 0, expect_barrett);
            for blk in [
                0_usize,
                1,
                tb - 1,
                tb,
                tb + 1,
                65_534,
                65_535,
                65_536,
                65_537,
                2 * tb - 1,
                2 * tb,
                1_000_000,
            ] {
                let expected = (blk / tb, blk % tb);
                assert_eq!(
                    band.tile_pos(blk),
                    expected,
                    "boundary tile_pos mismatch tb={tb} blk={blk}"
                );
                assert_eq!(
                    band.tile_of(blk),
                    expected.0,
                    "boundary tile_of mismatch tb={tb} blk={blk}"
                );
            }
        }

        // 3. Single-tile fast path (`num_tiles <= 1`) and empty band (`num_blocks == 0`).
        let single = BitSlicedBand::new_tiled(60 * RING_BLOCK, 60);
        assert_eq!(single.num_tiles, 1);
        for blk in 0..60_usize {
            assert_eq!(single.tile_pos(blk), (0, blk));
            assert_eq!(single.tile_of(blk), 0);
        }
        let empty = BitSlicedBand::new_tiled(0, 60);
        assert_eq!(empty.num_tiles, 0);
        assert_eq!(empty.tile_pos(0), (0, 0));
        assert_eq!(empty.tile_of(0), 0);
    }
}
