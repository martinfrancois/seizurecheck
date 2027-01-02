//! The strength of each pixel's runs, for a relaxed tier that allows more
//! flashes while they stay gentle.
//!
//! A run's strength is the largest change between the luminance before its
//! first member and any of its members. What "before" means is decided in
//! `docs/adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md`.

#[cfg(target_arch = "x86_64")]
mod avx2;

use super::clock::FrameNumber;
use super::counting::{Counter, FlashArea, HeadSlot, RunReadings};
use super::counting_bs::{
    BitSlicedBand, eq_u6, extract_u6, ge_u6, saturating_sub_const_u6, set_const_u6, set_masks_u6,
};
use super::detection::Direction;
use crate::bands::Bands;
use crate::rule_set::StrengthLimit;

/// Compact 4-byte packed strong-run frame `(strong_frame << 1) | u32::from(strong_after_a_pause)`.
/// Stored in a Structure-of-Arrays layout separate from `before` so snapshot scans read 16 pixels
/// per 64-byte cache line and `strong_bits`-proven writes never touch `before`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct StrengthSlot(pub(crate) u32);

impl StrengthSlot {
    #[inline]
    pub(crate) const fn strong_frame(self) -> FrameNumber {
        self.0 >> 1
    }

    #[inline]
    pub(crate) const fn after_pause(self) -> bool {
        (self.0 & 1) != 0
    }
}

/// One band's mutable struct-of-arrays slices `(strong, before, run_strong)` of [`RunStrengths`].
/// `run_strong` holds 1 bit per pixel (`1` iff the pixel's current run is already recorded strong)
/// for 64-pixel-aligned bands (empty otherwise).
pub(crate) type StrengthBand<'a> = (&'a mut [StrengthSlot], &'a mut [u32], &'a mut [u64]);

/// Parent counter head-slot slice, uniformity flags, detached block bitmap, and base block index.
type ParentPlace0<'a> = (&'a [HeadSlot], &'a [bool], &'a [u64], usize);

/// Pixel-base offset and mutable dense undo log `(pixel_index, old_packed, new_packed)`.
type DenseUndoLog<'a> = (usize, &'a mut Vec<(u32, u32, u32)>);

/// 64-byte (single cache line) bit-sliced NHK strong-run state for 64 pixels.
/// Replaces 256 bytes of `StrengthSlot` + 8 bytes of `run_strong` (4.1x smaller in L2!).
#[repr(C, align(64))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BitSlicedStrengthBlock {
    /// 6-bit `(strong_frame - band_epoch + 1)` per pixel (`0` = expired / `< band_epoch`).
    pub(crate) off: [u64; 6],
    /// Bit `p` is 1 iff pixel `p`'s recorded strong run started after a pause.
    pub(crate) after_pause: u64,
    /// Bit `p` is 1 iff pixel `p`'s current run is already recorded strong.
    pub(crate) run_strong: u64,
}

/// Where the current runs of 64 pixels started, for those that started weak. A run that grows strong
/// later needs its start, and the counter's ring would have to be searched back for it, frame by
/// frame.
#[repr(C, align(64))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct WeakStarts {
    /// 6-bit `(start - epoch + 1)` per pixel, or `0` for a start that is not known: it lies before
    /// `epoch`, or in a frame that was not taken in here.
    off: [u64; 6],
    /// The pixels whose run started after a pause.
    after_pause: u64,
    /// Each block has its own, so that a new epoch of the band costs nothing here.
    epoch: FrameNumber,
}

impl WeakStarts {
    /// The runs of `pixels` start at `now`, those in `paused` after a pause. `band_epoch` is that
    /// of the band, at most 62 frames back.
    #[inline]
    fn start(&mut self, pixels: u64, paused: u64, now: FrameNumber, band_epoch: FrameNumber) {
        if self.epoch == 0 {
            self.epoch = band_epoch;
        } else if now - self.epoch >= 63 {
            self.off = self.counted_from(band_epoch);
            self.epoch = band_epoch;
        }
        set_const_u6(&mut self.off, pixels, now - self.epoch + 1);
        self.after_pause = (self.after_pause & !pixels) | (paused & pixels);
    }

    /// The starts counted from `epoch`, which is not before that of the block.
    #[inline]
    fn counted_from(&self, epoch: FrameNumber) -> [u64; 6] {
        let mut off = self.off;
        if self.epoch != 0 {
            saturating_sub_const_u6(&mut off, epoch - self.epoch);
        }
        off
    }
}

/// The largest of the numbers of the pixels in `mask`, which holds at least one.
#[inline]
fn largest_u6(planes: &[u64; 6], mut mask: u64) -> u32 {
    let mut largest = 0;
    for (bit, plane) in planes.iter().enumerate().rev() {
        if plane & mask != 0 {
            mask &= plane;
            largest |= 1 << bit;
        }
    }
    largest
}

/// Rare historical strong-run block overwrite log entry (pushed only when `need_undo` is true
/// and a write overwrites an existing strong run or a weak continuation writes `run <= target`).
#[derive(Clone, Copy, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
struct StrengthBlockUndo {
    write_frame: FrameNumber,
    old_epoch: FrameNumber,
    old_off: [u64; 6],
    old_after_pause: u64,
    /// The place of this block's next entry, or [`NO_ENTRY`].
    next: u32,
}

const NO_ENTRY: u32 = u32::MAX;

/// What the blocks of a band held before the writes of the active batch. The entries of one block
/// are chained in the order of their frames, so that a look back reads no other block's.
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub(crate) struct StrengthUndo {
    entries: Vec<StrengthBlockUndo>,
    /// The places of each block's first and last entry, or [`NO_ENTRY`].
    ends: Vec<(u32, u32)>,
}

impl StrengthUndo {
    /// The entries, 72 bytes each, that a band always has room for once it needed as many.
    const ROOM_KEPT: usize = 128;

    fn new(num_blocks: usize) -> Self {
        Self {
            entries: Vec::new(),
            ends: vec![(NO_ENTRY, NO_ENTRY); num_blocks],
        }
    }

    /// Forgets the batch before. The next one mostly has about as many entries, so that room for
    /// twice as many stays, and room beyond that halves with every batch: after a busy scene each
    /// band would otherwise hold it for the rest of the video.
    fn clear(&mut self) {
        let used = self.entries.len();
        if used != 0 {
            self.entries.clear();
            self.ends.fill((NO_ENTRY, NO_ENTRY));
        }
        let room = self.entries.capacity();
        let kept = (2 * used).max(Self::ROOM_KEPT);
        if room > kept {
            self.entries = Vec::with_capacity(kept.max(room / 2));
        }
    }

    /// Keeps `old`, which was counted from `old_epoch`, before a write to `blk` at `write_frame`.
    #[cold]
    #[inline(never)]
    fn push(
        &mut self,
        blk: usize,
        write_frame: FrameNumber,
        old_epoch: FrameNumber,
        old: &BitSlicedStrengthBlock,
    ) {
        let place = u32::try_from(self.entries.len()).expect("a batch has few entries");
        self.entries.push(StrengthBlockUndo {
            write_frame,
            old_epoch,
            old_off: old.off,
            old_after_pause: old.after_pause,
            next: NO_ENTRY,
        });
        let (first, last) = &mut self.ends[blk];
        if *last == NO_ENTRY {
            *first = place;
        } else {
            self.entries[*last as usize].next = place;
        }
        *last = place;
    }

    /// What `blk` held at `frame`, if a later frame of the batch wrote to it.
    #[inline]
    fn at(&self, blk: usize, frame: FrameNumber) -> Option<&StrengthBlockUndo> {
        let (first, last) = self.ends[blk];
        if self.entries.get(last as usize)?.write_frame <= frame {
            return None;
        }
        let mut undo = &self.entries[first as usize];
        while undo.write_frame <= frame {
            undo = &self.entries[undo.next as usize];
        }
        Some(undo)
    }
}

/// Per-band bit-sliced NHK tier strength state (128 bytes for each block, about 60 KiB at 1080p).
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub(crate) struct BitSlicedStrengthBand {
    pub(crate) blocks: Vec<BitSlicedStrengthBlock>,
    /// Band-uniform epoch for `blocks[*].off` (`0` = uninitialized).
    pub(crate) band_epoch: FrameNumber,
    /// Newest strong-run frame recorded anywhere in this band (`0` = none).
    pub(crate) band_newest_strong: FrameNumber,
    /// Rare historical block overwrites during the active batch.
    pub(crate) undo: StrengthUndo,
    /// 1 bit per 64-pixel block: set iff `blocks[blk].run_strong != 0`.
    pub(crate) run_strong_nz: Vec<u64>,
    weak_starts: Vec<WeakStarts>,
}

impl BitSlicedStrengthBand {
    pub(crate) fn new(num_blocks: usize) -> Self {
        Self {
            blocks: vec![BitSlicedStrengthBlock::default(); num_blocks],
            band_epoch: 0,
            band_newest_strong: 0,
            undo: StrengthUndo::new(num_blocks),
            run_strong_nz: vec![0_u64; num_blocks.div_ceil(64)],
            weak_starts: vec![WeakStarts::default(); num_blocks],
        }
    }

    /// Rebases `self.band_epoch` up to `new_epoch`, shifting `blocks[*].off` while preserving
    /// `blocks[*].run_strong`.
    #[inline(never)]
    fn rebase_band_epoch(&mut self, new_epoch: FrameNumber) {
        if self.band_epoch == 0 {
            self.band_epoch = new_epoch;
            return;
        }
        if new_epoch <= self.band_epoch {
            return;
        }
        if self.band_newest_strong > 0 {
            if self.band_newest_strong < new_epoch {
                for b in &mut self.blocks {
                    b.off = [0; 6];
                    b.after_pause = 0;
                }
            } else {
                let shift = new_epoch - self.band_epoch;
                for b in &mut self.blocks {
                    let any = b.off[0] | b.off[1] | b.off[2] | b.off[3] | b.off[4] | b.off[5];
                    if any != 0 {
                        saturating_sub_const_u6(&mut b.off, shift);
                    }
                }
            }
        }
        self.band_epoch = new_epoch;
    }

    /// Rebases `band_epoch` once per batch and clears prior batch's block undo log.
    #[inline]
    pub(crate) fn begin_batch_frames(&mut self, first_wf: FrameNumber, last_frame: FrameNumber) {
        if self.band_epoch == 0 {
            self.band_epoch = first_wf;
        } else if last_frame.saturating_sub(self.band_epoch) >= 63 {
            self.rebase_band_epoch(first_wf);
        }
        self.undo.clear();
    }

    #[inline]
    pub(crate) fn ensure_band_epoch(&mut self, now: FrameNumber, new_wf: FrameNumber) -> [u64; 6] {
        if self.band_epoch == 0 {
            self.band_epoch = new_wf;
        } else if now.saturating_sub(self.band_epoch) >= 63 {
            self.rebase_band_epoch(new_wf);
        }
        let now_off = now - self.band_epoch + 1;
        debug_assert!((1..=63).contains(&now_off));
        [
            if (now_off & 1) != 0 { !0_u64 } else { 0 },
            if (now_off & 2) != 0 { !0_u64 } else { 0 },
            if (now_off & 4) != 0 { !0_u64 } else { 0 },
            if (now_off & 8) != 0 { !0_u64 } else { 0 },
            if (now_off & 16) != 0 { !0_u64 } else { 0 },
            if (now_off & 32) != 0 { !0_u64 } else { 0 },
        ]
    }

    /// Returns `(strong_m, strong_wo_m)` for live tile queries (`target_frame >= band_newest_strong`).
    #[inline]
    pub(crate) fn strong_masks_live(
        &self,
        blk: usize,
        active: u64,
        wo: u64,
        window_from: FrameNumber,
    ) -> (u64, u64) {
        if self.band_newest_strong < window_from || self.band_epoch == 0 {
            return (0, 0);
        }
        let b = &self.blocks[blk];
        let ge_lo = if window_from <= self.band_epoch {
            ge_u6(&b.off, 1)
        } else {
            let lo_off = window_from - self.band_epoch + 1;
            if lo_off <= 63 {
                ge_u6(&b.off, lo_off)
            } else {
                0
            }
        };
        let sm = active & ge_lo;
        (sm, sm & wo & !b.after_pause)
    }

    /// Returns `(strong_m, strong_wo_m)` for exact historical queries at `(target_frame, target_wf)`.
    #[inline]
    pub(crate) fn strong_masks_at(
        &self,
        blk: usize,
        active: u64,
        wo: u64,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> (u64, u64) {
        if self.band_newest_strong < target_wf || self.band_epoch == 0 {
            return (0, 0);
        }
        let (off, after_pause, epoch) = if let Some(undo) = self.undo.at(blk, target_frame) {
            (undo.old_off, undo.old_after_pause, undo.old_epoch)
        } else {
            let b = &self.blocks[blk];
            (b.off, b.after_pause, self.band_epoch)
        };
        if epoch == 0 {
            return (0, 0);
        }
        let ge_lo = if target_wf <= epoch {
            ge_u6(&off, 1)
        } else {
            let lo_off = target_wf - epoch + 1;
            if lo_off <= 63 { ge_u6(&off, lo_off) } else { 0 }
        };
        let mut sm = active & ge_lo;
        if sm == 0 {
            return (0, 0);
        }
        if target_frame < self.band_newest_strong {
            if target_frame < epoch {
                return (0, 0);
            }
            let hi_off = target_frame - epoch + 1;
            if hi_off < 63 {
                sm &= !ge_u6(&off, hi_off + 1);
            }
        }
        (sm, sm & wo & !after_pause)
    }
}

/// Read-only view of a band's NHK tier strong-run state for snapshot queries.
#[derive(Clone, Copy)]
pub(crate) enum TierStrongRef<'a> {
    Dense(&'a [StrengthSlot]),
    BitSliced(&'a BitSlicedStrengthBand),
}

/// Mutable band-local NHK tier storage handed into `batch_all6` Phase 1.
pub(crate) enum All6TierBand<'a> {
    BitSliced(&'a mut BitSlicedStrengthBand, &'a mut [u32]),
    Dense(StrengthBand<'a>),
}

/// What the pixels with at least some number of runs show at one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Flashing {
    /// Those of the pixels that have a run stronger than the limit inside
    /// the counting window.
    pub(crate) strong: FlashArea,
    /// Whether any of the pixels started a run at this frame.
    pub(crate) run_started: bool,
    /// The same under the lenient reading of the direction, where a run
    /// that started after a pause is no run, see
    /// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    pub(crate) run_started_without_pauses: bool,
}

/// How strong the newest runs of every pixel are, against one limit.
#[derive(Clone, Debug)]
pub(crate) struct RunStrengths {
    limit: StrengthLimit,
    /// The pixels of a frame, until [`Self::release_pass1_buffers`].
    pixels: usize,
    /// Per-pixel 4-byte packed strong-run frame `(strong_frame << 1) | after_pause`. Empty while
    /// `bs_active`, so that a tier holds its strengths once.
    pub(crate) strong: Vec<StrengthSlot>,
    /// Per-pixel luminance that the pixel's newest run started from.
    pub(crate) before: Vec<u32>,
    /// 1 bit per pixel: `1` guarantees this pixel's current run is already recorded in `strong`
    /// (replaces 4-byte `before` writes on strong starts and skips already-strong continuations).
    pub(crate) run_strong: Vec<u64>,
    /// Compact 64-byte/block bit-sliced per-band storage used in `batch_all6` (4x smaller in L2).
    pub(crate) bs_bands: Vec<BitSlicedStrengthBand>,
    /// True while `bs_bands` holds the authoritative strong-run state (lazy sync-back to `strong`).
    pub(crate) bs_active: bool,
    /// True when this tier tracks a detector whose origin stays constant across every member of a
    /// run (`AdjacentExtrema` / NHK AE), so `before` storage is unnecessary and freed.
    pub(crate) same_origin_run: bool,
}

/// Pure 4-wide signed-`i32` SSE2 quarter `abs_diff(lhs, rhs) >= thresh_u32` mask for dense blocks
/// (`> 4` set bits in `mask`).
///
/// Requires `lhs[k] <= (1 << 30)`, `rhs[k] <= (1 << 30)`, and `1 <= thresh_u32 <= i32::MAX as u32`
/// (guaranteed for all photometry luminances `<= MAX_LIGHT` and simple SDR tier thresholds).
/// Shared out-of-line so both `HAS_UNDO` monomorphizations keep hot E-core L1I compact.
#[inline(never)]
fn abs_diff_ge_mask_i32_dense(lhs: &[u32; 64], rhs: &[u32; 64], thresh_u32: u32, mask: u64) -> u64 {
    let thresh_m1 = (thresh_u32 - 1).cast_signed();
    let mut out = 0_u64;
    for quarter in 0..4 {
        let base = quarter * 16;
        let q_mask = ((mask >> base) & 0xFFFF) as u16;
        if q_mask == 0 {
            continue;
        }
        let q1 = q_mask & q_mask.wrapping_sub(1);
        if (q1 & q1.wrapping_sub(1)) == 0 {
            let mut rem_q = q_mask;
            while rem_q != 0 {
                let off = base + rem_q.trailing_zeros() as usize;
                rem_q &= rem_q - 1;
                if lhs[off].abs_diff(rhs[off]) >= thresh_u32 {
                    out |= 1_u64 << off;
                }
            }
            continue;
        }
        let mut flags = [false; 16];
        for (i, flag) in flags.iter_mut().enumerate() {
            let idx = base + i;
            debug_assert!(lhs[idx] <= (1 << 30) && rhs[idx] <= (1 << 30));
            let diff = lhs[idx].cast_signed().wrapping_sub(rhs[idx].cast_signed());
            let sign = diff >> 31;
            let abs_d = (diff ^ sign).wrapping_sub(sign);
            *flag = abs_d > thresh_m1;
        }
        let mut packed = 0_u16;
        for (i, &hit) in flags.iter().enumerate() {
            packed |= u16::from(hit) << i;
        }
        out |= u64::from(packed & q_mask) << base;
    }
    out
}

/// The least difference of two luminances that breaks a `limit` in cd/m2 alone.
fn least_strong_change(limit: StrengthLimit) -> u32 {
    let units = u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
    let change = u32::try_from(u64::from(limit.change_cd_m2) * units)
        .expect("simple SDR tier threshold fits u32");
    if matches!(limit.comparison, crate::rule_set::Comparison::MoreThan) {
        change.saturating_add(1)
    } else {
        change
    }
}

/// Zero-`POPCNT` sparse/quarter `abs_diff(lhs, rhs) >= thresh_u32` mask over a 64-pixel block.
#[inline]
fn abs_diff_ge_mask_i32(lhs: &[u32; 64], rhs: &[u32; 64], thresh_u32: u32, mut mask: u64) -> u64 {
    let t1 = mask & mask.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 {
        let mut out = 0_u64;
        while mask != 0 {
            let off = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            if lhs[off].abs_diff(rhs[off]) >= thresh_u32 {
                out |= 1_u64 << off;
            }
        }
        return out;
    }
    if thresh_u32 == 0 {
        return mask;
    }
    abs_diff_ge_mask_i32_dense(lhs, rhs, thresh_u32, mask)
}

/// Copies `src[k]` to `dst[k]` for every lane `k` set in `mask`, using contiguous slice copies
/// for full blocks and full 16-pixel quarters.
#[inline]
fn copy_masked_u32_64(dst: &mut [u32; 64], src: &[u32; 64], mut mask: u64) {
    if mask == !0_u64 {
        dst.copy_from_slice(src);
        return;
    }
    let t1 = mask & mask.wrapping_sub(1);
    let t2 = t1 & t1.wrapping_sub(1);
    let t3 = t2 & t2.wrapping_sub(1);
    if (t3 & t3.wrapping_sub(1)) == 0 {
        while mask != 0 {
            let off = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            dst[off] = src[off];
        }
        return;
    }
    for quarter in 0..4 {
        let base = quarter * 16;
        let mut q = ((mask >> base) & 0xFFFF) as u16;
        if q == 0xFFFF {
            dst[base..base + 16].copy_from_slice(&src[base..base + 16]);
        } else {
            while q != 0 {
                let off = base + q.trailing_zeros() as usize;
                q &= q - 1;
                dst[off] = src[off];
            }
        }
    }
}

/// Out-of-line handler for continuations that just crossed the NHK strength threshold.
/// Keeping this out-of-line keeps the hot `record_tile_bs_simple` loop compact in E-core L1I.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "out-of-line bit-parallel newly_strong continuation updater for L1I compactness"
)]
fn record_newly_strong_block<const HAS_UNDO: bool>(
    sblk: &mut BitSlicedStrengthBlock,
    newly_strong: u64,
    g_blk: usize,
    now: FrameNumber,
    ep: FrameNumber,
    mut undo_pushed: bool,
    newest_strong: &mut FrameNumber,
    undo: &mut StrengthUndo,
    bs_counter: &BitSlicedBand,
    parent_counter: Option<(&BitSlicedBand, &[u64])>,
    weak_starts: &WeakStarts,
) {
    let starts = weak_starts.counted_from(ep);
    let known = newly_strong & ge_u6(&starts, 1);
    if known != 0 {
        let differs = (0..6).fold(0, |differs, bit| differs | (sblk.off[bit] ^ starts[bit]));
        let write = known & differs;
        if write != 0 {
            if HAS_UNDO && !undo_pushed {
                undo.push(g_blk, now, ep, sblk);
                undo_pushed = true;
            }
            set_masks_u6(&mut sblk.off, write, &starts);
            sblk.after_pause = (sblk.after_pause & !write) | (weak_starts.after_pause & write);
            *newest_strong = (*newest_strong).max(ep + largest_u6(&starts, write) - 1);
        }
    }
    let newly_strong = newly_strong & !known;
    if newly_strong == 0 {
        return;
    }
    let src = match parent_counter {
        Some((p, det)) if (det[g_blk >> 6] >> (g_blk & 63)) & 1 == 0 => p,
        _ => bs_counter,
    };
    if newly_strong.is_power_of_two() {
        let off = newly_strong.trailing_zeros() as usize;
        if let Some((run, after_pause)) = src.find_current_run(g_blk, off, now)
            && run >= ep
        {
            let run_off = run - ep + 1;
            debug_assert!((1..=63).contains(&run_off));
            let cur_off = extract_u6(&sblk.off, off);
            if cur_off != run_off {
                if HAS_UNDO && !undo_pushed {
                    undo.push(g_blk, now, ep, sblk);
                }
                set_const_u6(&mut sblk.off, newly_strong, run_off);
                if after_pause {
                    sblk.after_pause |= newly_strong;
                } else {
                    sblk.after_pause &= !newly_strong;
                }
                if run > *newest_strong {
                    *newest_strong = run;
                }
            }
        }
    } else {
        src.for_each_current_run_mask(g_blk, newly_strong, now, ep, |run, hit, paused| {
            let run_off = run - ep + 1;
            debug_assert!((1..=63).contains(&run_off));
            let need_write = hit & !eq_u6(&sblk.off, run_off);
            if need_write != 0 {
                if HAS_UNDO && !undo_pushed {
                    undo.push(g_blk, now, ep, sblk);
                    undo_pushed = true;
                }
                set_const_u6(&mut sblk.off, need_write, run_off);
                sblk.after_pause = (sblk.after_pause & !need_write) | (paused & need_write);
                if run > *newest_strong {
                    *newest_strong = run;
                }
            }
        });
    }
}

impl RunStrengths {
    /// The strengths of the runs of `pixels` pixels against `limit`.
    pub(crate) fn new(pixels: usize, limit: StrengthLimit) -> Self {
        Self {
            limit,
            pixels,
            strong: vec![StrengthSlot::default(); pixels],
            before: vec![0; pixels],
            run_strong: vec![0; pixels.div_ceil(64)],
            bs_bands: Vec::new(),
            bs_active: false,
            same_origin_run: false,
        }
    }

    #[inline]
    pub(crate) const fn limit(&self) -> StrengthLimit {
        self.limit
    }

    #[inline]
    pub(crate) fn is_bs_active(&self) -> bool {
        self.bs_active
    }

    /// Releases per-pixel run-strength planes once Pass 1 has finished counting all frames.
    pub(crate) fn release_pass1_buffers(&mut self) {
        self.pixels = 0;
        self.strong = Vec::new();
        self.before = Vec::new();
        self.run_strong = Vec::new();
        self.bs_bands = Vec::new();
        self.bs_active = false;
    }

    /// Unpacks `bs_bands` back into dense `strong` + `run_strong` when falling back to single-frame
    /// or non-spill paths.
    pub(crate) fn ensure_dense_synced(&mut self) {
        if !self.bs_active {
            return;
        }
        self.strong = vec![StrengthSlot::default(); self.pixels];
        let mut px_base = 0_usize;
        let mut blk_base = 0_usize;
        for band in &self.bs_bands {
            let ep = band.band_epoch;
            for (blk_idx, sblk) in band.blocks.iter().enumerate() {
                let g_blk = blk_base + blk_idx;
                if g_blk < self.run_strong.len() {
                    self.run_strong[g_blk] = sblk.run_strong;
                }
                let start = px_base + blk_idx * 64;
                let any = sblk.off[0]
                    | sblk.off[1]
                    | sblk.off[2]
                    | sblk.off[3]
                    | sblk.off[4]
                    | sblk.off[5];
                if ep != 0 && any != 0 {
                    let end = (start + 64).min(self.strong.len());
                    for bit in 0..(end - start) {
                        let off = extract_u6(&sblk.off, bit);
                        if off != 0 {
                            let f = ep + off - 1;
                            let ap = ((sblk.after_pause >> bit) & 1) != 0;
                            self.strong[start + bit] = StrengthSlot((f << 1) | u32::from(ap));
                        }
                    }
                }
            }
            blk_base += band.blocks.len();
            px_base += band.blocks.len() * 64;
        }
        self.bs_active = false;
    }

    /// Splits into bit-sliced per-band storage for `batch_all6` whenever every band is 64-pixel
    /// aligned and `limit` is a simple SDR `u32` threshold; falls back to dense otherwise.
    ///
    /// When `same_origin_run` is true (`AdjacentExtrema` / NHK AE), frees the 8.3 MiB `before`
    /// buffer and hands out empty `&mut []` `before` slices.
    pub(crate) fn split_all6_bands_mut(
        &mut self,
        bands: &Bands,
        first_wf: FrameNumber,
        allow_bs: bool,
        same_origin_run: bool,
    ) -> (StrengthLimit, Vec<All6TierBand<'_>>) {
        let units = u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
        let change_limit = u64::from(self.limit.change_cd_m2) * units;
        let simple_sdr = allow_bs
            && self.limit.bright_state_share.is_none()
            && change_limit < u64::from(i32::MAX as u32);
        // A tier whose bits hold the strengths passed this check when they took them over.
        let all_aligned = simple_sdr
            && (self.bs_active
                || bands
                    .of(&self.strong)
                    .all(|chunk| !chunk.is_empty() && chunk.len().is_multiple_of(64)));
        if !all_aligned {
            let (lim, dense) = self.split_bands_mut(bands);
            return (lim, dense.into_iter().map(All6TierBand::Dense).collect());
        }
        if !self.bs_active {
            if self.bs_bands.len() != bands.of(&self.strong).count() {
                self.bs_bands = bands
                    .of(&self.strong)
                    .map(|chunk| BitSlicedStrengthBand::new(chunk.len() / 64))
                    .collect();
            }
            // Hydrate `bs_bands` from dense `strong` / `run_strong` in case single-frame ran first.
            let mut px_base = 0_usize;
            let mut blk_base = 0_usize;
            for band in &mut self.bs_bands {
                band.band_epoch = first_wf;
                band.band_newest_strong = 0;
                band.undo.clear();
                band.run_strong_nz.fill(0);
                band.weak_starts.fill(WeakStarts::default());
                for (blk_idx, sblk) in band.blocks.iter_mut().enumerate() {
                    let g_blk = blk_base + blk_idx;
                    sblk.off = [0; 6];
                    sblk.after_pause = 0;
                    sblk.run_strong = if g_blk < self.run_strong.len() {
                        self.run_strong[g_blk]
                    } else {
                        0
                    };
                    if sblk.run_strong != 0 {
                        band.run_strong_nz[blk_idx >> 6] |= 1_u64 << (blk_idx & 63);
                    }
                    let start = px_base + blk_idx * 64;
                    for bit in 0..64 {
                        let slot = self.strong[start + bit];
                        let sf = slot.strong_frame();
                        if sf >= first_wf {
                            let off = sf - first_wf + 1;
                            if off <= 63 {
                                let b = 1_u64 << bit;
                                set_const_u6(&mut sblk.off, b, off);
                                if slot.after_pause() {
                                    sblk.after_pause |= b;
                                }
                                if sf > band.band_newest_strong {
                                    band.band_newest_strong = sf;
                                }
                            }
                        }
                    }
                }
                blk_base += band.blocks.len();
                px_base += band.blocks.len() * 64;
            }
            self.bs_active = true;
            self.strong = Vec::new();
        }
        let limit = self.limit;
        if same_origin_run {
            self.same_origin_run = true;
            if !self.before.is_empty() {
                self.before = Vec::new();
            }
            let slices = self
                .bs_bands
                .iter_mut()
                .map(|bs| All6TierBand::BitSliced(bs, &mut []))
                .collect();
            return (limit, slices);
        }
        if self.before.len() != self.pixels {
            self.before.resize(self.pixels, 0);
        }
        let slices = self
            .bs_bands
            .iter_mut()
            .zip(bands.of_mut(&mut self.before))
            .map(|(bs, before)| All6TierBand::BitSliced(bs, before))
            .collect();
        (limit, slices)
    }

    /// Splits the strength history into mutable per-band `(strong, before, run_strong)` struct-of-arrays slices.
    pub(crate) fn split_bands_mut(
        &mut self,
        bands: &Bands,
    ) -> (StrengthLimit, Vec<StrengthBand<'_>>) {
        self.ensure_dense_synced();
        let band_pixels = bands.width() * crate::bands::BAND_ROWS;
        let slices = if self.same_origin_run && self.before.is_empty() {
            if band_pixels > 0 && band_pixels.is_multiple_of(64) {
                bands
                    .of_mut(&mut self.strong)
                    .zip(self.run_strong.chunks_mut(band_pixels / 64))
                    .map(|(s, rs)| (s, &mut [][..], rs))
                    .collect()
            } else {
                bands
                    .of_mut(&mut self.strong)
                    .map(|s| (s, &mut [][..], &mut [][..]))
                    .collect()
            }
        } else if band_pixels > 0 && band_pixels.is_multiple_of(64) {
            bands
                .of_mut(&mut self.strong)
                .zip(bands.of_mut(&mut self.before))
                .zip(self.run_strong.chunks_mut(band_pixels / 64))
                .map(|((s, b), rs)| (s, b, rs))
                .collect()
        } else {
            bands
                .of_mut(&mut self.strong)
                .zip(bands.of_mut(&mut self.before))
                .map(|(s, b)| (s, b, &mut [][..]))
                .collect()
        };
        (self.limit, slices)
    }

    /// Takes the runs of a tile of 64-pixel blocks into the strengths of its band: with AVX2 where the processor
    /// has it, and block by block otherwise.
    #[expect(
        clippy::too_many_arguments,
        reason = "the tile's words and luminances with the two counters they come from"
    )]
    pub(crate) fn record_tile_bs_simple<const HAS_UNDO: bool, const SAME_ORIGIN_RUN: bool>(
        limit: StrengthLimit,
        bs_band: &mut BitSlicedStrengthBand,
        before_slice: &mut [u32],
        t_blk0: usize,
        rise: &[u64],
        fall: &[u64],
        nz_blocks: Option<u64>,
        new_start_words: &[u64],
        paused_new_words: &[u64],
        strong_bits: Option<&[u64]>,
        origins: &[u32],
        luminance: &[u32],
        now: FrameNumber,
        new_wf: FrameNumber,
        bs_counter: &BitSlicedBand,
        parent_counter: Option<(&BitSlicedBand, &[u64])>,
    ) {
        #[cfg(target_arch = "x86_64")]
        if let Some(avx2) = crate::simd::avx2() {
            let now_planes = bs_band.ensure_band_epoch(now, new_wf);
            let words = avx2::TileWords {
                first_block: t_blk0,
                rise,
                fall,
                with_any: nz_blocks,
                new_starts: new_start_words,
                paused_starts: paused_new_words,
                strong: strong_bits,
            };
            let luminances = avx2::TileLuminances {
                before: before_slice,
                origins,
                now: luminance,
                least: least_strong_change(limit),
            };
            avx2::record_tile::<HAS_UNDO, SAME_ORIGIN_RUN>(
                avx2,
                bs_band,
                words,
                luminances,
                (now, now_planes),
                bs_counter,
                parent_counter,
            );
            return;
        }
        Self::record_tile_by_block::<HAS_UNDO, SAME_ORIGIN_RUN>(
            limit,
            bs_band,
            before_slice,
            t_blk0,
            rise,
            fall,
            nz_blocks,
            new_start_words,
            paused_new_words,
            strong_bits,
            origins,
            luminance,
            now,
            new_wf,
            bs_counter,
            parent_counter,
        );
    }

    /// [`Self::record_tile_bs_simple`] for every processor: a
    /// 12-op branchless bit-sliced NHK tier update operating on 64-byte `BitSlicedStrengthBlock`s
    /// (zero scalar `while strong_new != 0` loops, 4x smaller L2 footprint, pure signed-`i32` SSE2
    /// quarter `abs_diff` check, bit-parallel `for_each_current_run_mask` for multi-pixel
    /// continuations, horizon-filtered block undo).
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "const-specialized HAS_UNDO 64-pixel bit-sliced NHK tier kernel"
    )]
    fn record_tile_by_block<const HAS_UNDO: bool, const SAME_ORIGIN_RUN: bool>(
        limit: StrengthLimit,
        bs_band: &mut BitSlicedStrengthBand,
        before_slice: &mut [u32],
        t_blk0: usize,
        rise: &[u64],
        fall: &[u64],
        nz_blocks: Option<u64>,
        new_start_words: &[u64],
        paused_new_words: &[u64],
        strong_bits: Option<&[u64]>,
        origins: &[u32],
        luminance: &[u32],
        now: FrameNumber,
        new_wf: FrameNumber,
        bs_counter: &BitSlicedBand,
        parent_counter: Option<(&BitSlicedBand, &[u64])>,
    ) {
        let n_blocks = rise.len().min(fall.len());
        let now_cm = bs_band.ensure_band_epoch(now, new_wf);
        let ep = bs_band.band_epoch;
        let weak_starts = &mut bs_band.weak_starts[t_blk0..t_blk0 + n_blocks];
        let thresh_u32 = least_strong_change(limit);
        let s_blocks = &mut bs_band.blocks[t_blk0..t_blk0 + n_blocks];
        let run_strong_nz = &mut bs_band.run_strong_nz;
        let mut newest_strong = bs_band.band_newest_strong;
        let undo = &mut bs_band.undo;
        let ns_words = &new_start_words[..n_blocks];
        let pn_words = &paused_new_words[..n_blocks];
        let strong_words = strong_bits.map(|sb| &sb[..n_blocks]);

        if SAME_ORIGIN_RUN {
            let sb = strong_words.expect("SAME_ORIGIN_RUN requires strong_bits");
            let mut chunk_off = 0_usize;
            while chunk_off < n_blocks {
                let chunk_n = (n_blocks - chunk_off).min(64);
                let mut nz = if chunk_off == 0
                    && chunk_n == n_blocks
                    && let Some(m) = nz_blocks
                {
                    #[cfg(debug_assertions)]
                    {
                        let mut chk = 0_u64;
                        for i in 0..chunk_n {
                            chk |= u64::from((rise[i] | fall[i]) != 0) << i;
                        }
                        debug_assert_eq!(m, chk, "record_tile_bs_simple nz_blocks mismatch");
                    }
                    m
                } else {
                    let mut m = 0_u64;
                    for i in 0..chunk_n {
                        m |= u64::from((rise[chunk_off + i] | fall[chunk_off + i]) != 0) << i;
                    }
                    m
                };
                while nz != 0 {
                    let i = nz.trailing_zeros() as usize;
                    nz &= nz - 1;
                    let block = chunk_off + i;
                    let mask = rise[block] | fall[block];
                    let g_blk = t_blk0 + block;
                    let bw = g_blk >> 6;
                    let bbit = 1_u64 << (g_blk & 63);
                    let sbw = sb[block];
                    let weak = ns_words[block] & !sbw;
                    if weak != 0 {
                        weak_starts[block].start(weak, pn_words[block], now, ep);
                    }
                    if sbw == 0 {
                        if (run_strong_nz[bw] & bbit) != 0 {
                            let ns = ns_words[block];
                            let sblk = &mut s_blocks[block];
                            if (sblk.run_strong & ns) != 0 {
                                sblk.run_strong &= !ns;
                                if sblk.run_strong == 0 {
                                    run_strong_nz[bw] &= !bbit;
                                }
                            }
                        }
                        continue;
                    }
                    let ns = ns_words[block];
                    let sblk = &mut s_blocks[block];
                    let mut rs = sblk.run_strong;
                    let mut undo_pushed = false;
                    if ns != 0 {
                        let strong_new = ns & sbw;
                        let weak_new = ns & !sbw;
                        if strong_new != 0 {
                            if HAS_UNDO {
                                let old_any = sblk.off[0]
                                    | sblk.off[1]
                                    | sblk.off[2]
                                    | sblk.off[3]
                                    | sblk.off[4]
                                    | sblk.off[5];
                                if (strong_new & old_any) != 0 {
                                    undo.push(g_blk, now, ep, sblk);
                                    undo_pushed = true;
                                }
                            }
                            let pn = pn_words[block];
                            set_masks_u6(&mut sblk.off, strong_new, &now_cm);
                            sblk.after_pause = (sblk.after_pause & !strong_new) | (pn & strong_new);
                            rs = (rs & !weak_new) | strong_new;
                            sblk.run_strong = rs;
                            run_strong_nz[bw] |= bbit;
                            if now > newest_strong {
                                newest_strong = now;
                            }
                        } else if (rs & weak_new) != 0 {
                            rs &= !weak_new;
                            sblk.run_strong = rs;
                            if rs == 0 {
                                run_strong_nz[bw] &= !bbit;
                            }
                        }
                    }
                    let newly_strong = ((mask & !ns) & !rs) & sbw;
                    if newly_strong != 0 {
                        sblk.run_strong = rs | newly_strong;
                        run_strong_nz[bw] |= bbit;
                        record_newly_strong_block::<HAS_UNDO>(
                            sblk,
                            newly_strong,
                            g_blk,
                            now,
                            ep,
                            undo_pushed,
                            &mut newest_strong,
                            undo,
                            bs_counter,
                            parent_counter,
                            &weak_starts[block],
                        );
                    }
                }
                chunk_off += chunk_n;
            }
            bs_band.band_newest_strong = newest_strong;
            return;
        }

        let (before_chunks, _) = before_slice[..n_blocks * 64].as_chunks_mut::<64>();
        let (orig_chunks, _) = origins[..n_blocks * 64].as_chunks::<64>();
        let (lum_chunks, _) = luminance[..n_blocks * 64].as_chunks::<64>();

        let mut chunk_off = 0_usize;
        while chunk_off < n_blocks {
            let chunk_n = (n_blocks - chunk_off).min(64);
            let mut nz = if chunk_off == 0
                && chunk_n == n_blocks
                && let Some(m) = nz_blocks
            {
                #[cfg(debug_assertions)]
                {
                    let mut chk = 0_u64;
                    for i in 0..chunk_n {
                        chk |= u64::from((rise[i] | fall[i]) != 0) << i;
                    }
                    debug_assert_eq!(m, chk, "record_tile_bs_simple nz_blocks mismatch");
                }
                m
            } else {
                let mut m = 0_u64;
                for i in 0..chunk_n {
                    m |= u64::from((rise[chunk_off + i] | fall[chunk_off + i]) != 0) << i;
                }
                m
            };
            while nz != 0 {
                let i = nz.trailing_zeros() as usize;
                nz &= nz - 1;
                let block = chunk_off + i;
                let mask = rise[block] | fall[block];
                let g_blk = t_blk0 + block;
                let bw = g_blk >> 6;
                let bbit = 1_u64 << (g_blk & 63);
                let ns = ns_words[block];
                let sblk = &mut s_blocks[block];
                let mut rs = sblk.run_strong;
                let mut undo_pushed = false;
                if ns != 0 {
                    let (strong_new, weak_new) = if let Some(sb) = strong_words {
                        let sbw = sb[block];
                        (ns & sbw, ns & !sbw)
                    } else {
                        let sn = abs_diff_ge_mask_i32(
                            &orig_chunks[block],
                            &lum_chunks[block],
                            thresh_u32,
                            ns,
                        );
                        (sn, ns & !sn)
                    };
                    if strong_new != 0 {
                        if HAS_UNDO {
                            let old_any = sblk.off[0]
                                | sblk.off[1]
                                | sblk.off[2]
                                | sblk.off[3]
                                | sblk.off[4]
                                | sblk.off[5];
                            if (strong_new & old_any) != 0 {
                                undo.push(g_blk, now, ep, sblk);
                                undo_pushed = true;
                            }
                        }
                        let pn = pn_words[block];
                        set_masks_u6(&mut sblk.off, strong_new, &now_cm);
                        sblk.after_pause = (sblk.after_pause & !strong_new) | (pn & strong_new);
                        rs = (rs & !weak_new) | strong_new;
                        sblk.run_strong = rs;
                        run_strong_nz[bw] |= bbit;
                        if now > newest_strong {
                            newest_strong = now;
                        }
                    } else if (rs & weak_new) != 0 {
                        rs &= !weak_new;
                        sblk.run_strong = rs;
                        if rs == 0 {
                            run_strong_nz[bw] &= !bbit;
                        }
                    }
                    if weak_new != 0 {
                        weak_starts[block].start(weak_new, pn_words[block], now, ep);
                        copy_masked_u32_64(
                            &mut before_chunks[block],
                            &orig_chunks[block],
                            weak_new,
                        );
                    }
                }
                let cont = (mask & !ns) & !rs;
                if cont != 0 {
                    let newly_strong = abs_diff_ge_mask_i32(
                        &before_chunks[block],
                        &lum_chunks[block],
                        thresh_u32,
                        cont,
                    );
                    if newly_strong != 0 {
                        sblk.run_strong = rs | newly_strong;
                        run_strong_nz[bw] |= bbit;
                        record_newly_strong_block::<HAS_UNDO>(
                            sblk,
                            newly_strong,
                            g_blk,
                            now,
                            ep,
                            undo_pushed,
                            &mut newest_strong,
                            undo,
                            bs_counter,
                            parent_counter,
                            &weak_starts[block],
                        );
                    }
                }
            }
            chunk_off += chunk_n;
        }
        bs_band.band_newest_strong = newest_strong;
    }

    /// Specialized simple-SDR bit-sliced tier update with 1-bit `run_strong` tracking
    /// (zero `before` writes on strong starts, zero `old_slot`/`undo` branches when `!HAS_UNDO`).
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "const-specialized HAS_UNDO bit-sliced tier kernel with 1-bit run_strong tracking"
    )]
    fn record_band_bits_bs_simple<const HAS_UNDO: bool>(
        thresh_u32: u32,
        strong_slice: &mut [StrengthSlot],
        before_slice: &mut [u32],
        run_strong: &mut [u64],
        rise: &[u64],
        fall: &[u64],
        new_start_words: &[u64],
        paused_new_words: &[u64],
        strong_bits: Option<&[u64]>,
        origins: &[u32],
        luminance: &[u32],
        now: FrameNumber,
        px_base: usize,
        mut undo_log: Option<&mut Vec<(u32, u32, u32)>>,
        find_run: impl Fn(usize, usize) -> Option<(FrameNumber, bool)>,
    ) {
        let now_even = StrengthSlot(now << 1);
        for (block, (&rw, &fw)) in rise.iter().zip(fall).enumerate() {
            let mask = rw | fw;
            if mask == 0 {
                continue;
            }
            let start = block * 64;
            let ns = new_start_words[block];
            let pn = paused_new_words[block];
            let mut rs = run_strong[block];
            if ns != 0 {
                let strong64: &mut [StrengthSlot; 64] = (&mut strong_slice[start..start + 64])
                    .try_into()
                    .expect("64-pixel aligned block");
                if let Some(sbw) = strong_bits.map(|sb| sb[block]) {
                    let mut strong_new = ns & sbw;
                    let mut weak_new = ns & !sbw;
                    rs = (rs & !weak_new) | strong_new;
                    if !HAS_UNDO && strong_new == !0_u64 && pn == 0 {
                        strong64.fill(now_even);
                    } else {
                        while strong_new != 0 {
                            let off = strong_new.trailing_zeros() as usize;
                            strong_new &= strong_new - 1;
                            let new_packed = (now << 1) | u32::from(((pn >> off) & 1) != 0);
                            if HAS_UNDO {
                                let old_packed = strong64[off].0;
                                strong64[off] = StrengthSlot(new_packed);
                                if let Some(log) = undo_log.as_deref_mut() {
                                    #[expect(
                                        clippy::cast_possible_truncation,
                                        reason = "pixel index fits u32"
                                    )]
                                    log.push((
                                        (px_base + start + off) as u32,
                                        old_packed,
                                        new_packed,
                                    ));
                                }
                            } else {
                                strong64[off] = StrengthSlot(new_packed);
                            }
                        }
                    }
                    if weak_new != 0 {
                        let before64: &mut [u32; 64] = (&mut before_slice[start..start + 64])
                            .try_into()
                            .expect("64-pixel aligned block");
                        let orig64: &[u32; 64] = origins[start..start + 64]
                            .try_into()
                            .expect("64-pixel aligned block");
                        while weak_new != 0 {
                            let off = weak_new.trailing_zeros() as usize;
                            weak_new &= weak_new - 1;
                            before64[off] = orig64[off];
                        }
                    }
                } else {
                    let before64: &mut [u32; 64] = (&mut before_slice[start..start + 64])
                        .try_into()
                        .expect("64-pixel aligned block");
                    let orig64: &[u32; 64] = origins[start..start + 64]
                        .try_into()
                        .expect("64-pixel aligned block");
                    let lum64: &[u32; 64] = luminance[start..start + 64]
                        .try_into()
                        .expect("64-pixel aligned block");
                    let mut nm = ns;
                    while nm != 0 {
                        let off = nm.trailing_zeros() as usize;
                        nm &= nm - 1;
                        let bit = 1_u64 << off;
                        let origin = orig64[off];
                        if origin.abs_diff(lum64[off]) >= thresh_u32 {
                            rs |= bit;
                            let new_packed = (now << 1) | u32::from(((pn >> off) & 1) != 0);
                            if HAS_UNDO {
                                let old_packed = strong64[off].0;
                                strong64[off] = StrengthSlot(new_packed);
                                if let Some(log) = undo_log.as_deref_mut() {
                                    #[expect(
                                        clippy::cast_possible_truncation,
                                        reason = "pixel index fits u32"
                                    )]
                                    log.push((
                                        (px_base + start + off) as u32,
                                        old_packed,
                                        new_packed,
                                    ));
                                }
                            } else {
                                strong64[off] = StrengthSlot(new_packed);
                            }
                        } else {
                            rs &= !bit;
                            before64[off] = origin;
                        }
                    }
                }
            }
            let mut cont = (mask & !ns) & !rs;
            if cont != 0 {
                let before64: &[u32; 64] = before_slice[start..start + 64]
                    .try_into()
                    .expect("64-pixel aligned block");
                let lum64: &[u32; 64] = luminance[start..start + 64]
                    .try_into()
                    .expect("64-pixel aligned block");
                while cont != 0 {
                    let off = cont.trailing_zeros() as usize;
                    cont &= cont - 1;
                    if before64[off].abs_diff(lum64[off]) >= thresh_u32 {
                        rs |= 1_u64 << off;
                        if let Some((run, after_pause)) = find_run(block, off) {
                            let local = start + off;
                            let old_slot = strong_slice[local];
                            if old_slot.strong_frame() != run {
                                let new_packed = (run << 1) | u32::from(after_pause);
                                let old_packed = old_slot.0;
                                if new_packed != old_packed {
                                    strong_slice[local] = StrengthSlot(new_packed);
                                    if HAS_UNDO && let Some(log) = undo_log.as_deref_mut() {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            reason = "pixel index fits u32"
                                        )]
                                        log.push((
                                            (px_base + local) as u32,
                                            old_packed,
                                            new_packed,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            run_strong[block] = rs;
        }
    }

    /// Bit-sliced variant of [`Self::record_band_bits`]: consumes precomputed 64-pixel
    /// `(new_start, paused_new)` masks straight from [`super::counting_bs::BitSlicedBand`]
    /// without reading `HeadSlot`s, invoking `find_run(block, bit)` ONLY on rare weak
    /// continuations that newly cross `limit`.
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "band-local SoA tier slices updated directly from bit-sliced new_start/paused_new masks"
    )]
    pub(crate) fn record_band_bits_bs(
        limit: StrengthLimit,
        strong_slice: &mut [StrengthSlot],
        before_slice: &mut [u32],
        run_strong: &mut [u64],
        rise: &[u64],
        fall: &[u64],
        new_start_words: &[u64],
        paused_new_words: &[u64],
        strong_bits: Option<&[u64]>,
        origins: &[u32],
        luminance: &[u32],
        now: FrameNumber,
        mut undo: Option<DenseUndoLog<'_>>,
        find_run: impl Fn(usize, usize) -> Option<(FrameNumber, bool)>,
    ) {
        let units = u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
        let change_limit = u64::from(limit.change_cd_m2) * units;
        let strict = matches!(limit.comparison, crate::rule_set::Comparison::MoreThan);
        if limit.bright_state_share.is_none()
            && let Ok(change_u32) = u32::try_from(change_limit)
            && !run_strong.is_empty()
            && strong_slice.len().is_multiple_of(64)
        {
            let thresh_u32 = if strict {
                change_u32.saturating_add(1)
            } else {
                change_u32
            };
            if let Some((px_base, log)) = undo {
                Self::record_band_bits_bs_simple::<true>(
                    thresh_u32,
                    strong_slice,
                    before_slice,
                    run_strong,
                    rise,
                    fall,
                    new_start_words,
                    paused_new_words,
                    strong_bits,
                    origins,
                    luminance,
                    now,
                    px_base,
                    Some(log),
                    find_run,
                );
            } else {
                Self::record_band_bits_bs_simple::<false>(
                    thresh_u32,
                    strong_slice,
                    before_slice,
                    run_strong,
                    rise,
                    fall,
                    new_start_words,
                    paused_new_words,
                    strong_bits,
                    origins,
                    luminance,
                    now,
                    0,
                    None,
                    find_run,
                );
            }
            return;
        }
        let (share_from, share_num, share_den) = match limit.bright_state_share {
            Some(share) => (
                u64::from(share.darker_state_from_cd_m2) * units,
                u64::from(share.numerator),
                u64::from(share.denominator),
            ),
            None => (u64::MAX, 0, 1),
        };
        let mut write_strong = |local: usize, run: FrameNumber, after_pause: bool| {
            let old_slot = strong_slice[local];
            if old_slot.strong_frame() == run {
                return;
            }
            let new_packed = (run << 1) | u32::from(after_pause);
            let old_packed = old_slot.0;
            if new_packed != old_packed {
                strong_slice[local] = StrengthSlot(new_packed);
                if let Some((px_base, log)) = undo.as_mut() {
                    log.push((
                        u32::try_from(*px_base + local).expect("pixel index fits u32"),
                        old_packed,
                        new_packed,
                    ));
                }
            }
        };
        let exceeds = |before_lum: u32, lum: u32| -> bool {
            let darker = u64::from(before_lum.min(lum));
            let brighter = u64::from(before_lum.max(lum));
            let change = brighter - darker;
            if darker >= share_from {
                let lhs = change * share_den;
                let rhs = darker * share_num;
                if strict { lhs > rhs } else { lhs >= rhs }
            } else if strict {
                change > change_limit
            } else {
                change >= change_limit
            }
        };
        for (block, (&rw, &fw)) in rise.iter().zip(fall).enumerate() {
            let mask = rw | fw;
            if mask == 0 {
                continue;
            }
            let start = block * 64;
            let ns = new_start_words[block];
            let pn = paused_new_words[block];
            let mut rs = if block < run_strong.len() {
                run_strong[block]
            } else {
                0
            };
            let mut nm = ns;
            while nm != 0 {
                let off = nm.trailing_zeros() as usize;
                nm &= nm - 1;
                let local = start + off;
                let origin = origins[local];
                if exceeds(origin, luminance[local]) {
                    rs |= 1_u64 << off;
                    write_strong(local, now, ((pn >> off) & 1) != 0);
                } else {
                    rs &= !(1_u64 << off);
                    before_slice[local] = origin;
                }
            }
            let mut cont = (mask & !ns) & !rs;
            while cont != 0 {
                let off = cont.trailing_zeros() as usize;
                cont &= cont - 1;
                let local = start + off;
                if exceeds(before_slice[local], luminance[local]) {
                    rs |= 1_u64 << off;
                    if let Some((run, after_pause)) = find_run(block, off) {
                        write_strong(local, run, after_pause);
                    }
                }
            }
            if block < run_strong.len() {
                run_strong[block] = rs;
            }
        }
    }

    /// Takes the transitions of frame `now` on one band from 64-pixel `(rise, fall)` words, with
    /// optional precomputed `strong_bits` (avoiding `origins`/`luminance`/`before` traffic when
    /// `run == now`) and an SDR `u32` fast path.
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "band-local SoA tier slices, (rise, fall) bitsets, optional strong_bits, origins, luminance, parent ring and undo log"
    )]
    pub(crate) fn record_band_bits(
        limit: StrengthLimit,
        strong_slice: &mut [StrengthSlot],
        before_slice: &mut [u32],
        rise: &[u64],
        fall: &[u64],
        strong_bits: Option<&[u64]>,
        origins: &[u32],
        luminance: &[u32],
        place0: &[HeadSlot],
        uniform: &[bool],
        parent_place0: Option<ParentPlace0<'_>>,
        now: FrameNumber,
        mut undo: Option<DenseUndoLog<'_>>,
    ) {
        let units = u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
        let change_limit = u64::from(limit.change_cd_m2) * units;
        let strict = matches!(limit.comparison, crate::rule_set::Comparison::MoreThan);
        if limit.bright_state_share.is_none()
            && !before_slice.is_empty()
            && let Ok(change_u32) = u32::try_from(change_limit)
        {
            let thresh_u32 = if strict {
                change_u32.saturating_add(1)
            } else {
                change_u32
            };
            if let Some((px_base, log)) = undo {
                Self::record_band_bits_simple::<true>(
                    thresh_u32,
                    strong_slice,
                    before_slice,
                    rise,
                    fall,
                    strong_bits,
                    origins,
                    luminance,
                    place0,
                    uniform,
                    parent_place0,
                    now,
                    px_base,
                    Some(log),
                );
            } else {
                Self::record_band_bits_simple::<false>(
                    thresh_u32,
                    strong_slice,
                    before_slice,
                    rise,
                    fall,
                    strong_bits,
                    origins,
                    luminance,
                    place0,
                    uniform,
                    parent_place0,
                    now,
                    0,
                    None,
                );
            }
            return;
        }
        let (share_from, share_num, share_den) = match limit.bright_state_share {
            Some(share) => (
                u64::from(share.darker_state_from_cd_m2) * units,
                u64::from(share.numerator),
                u64::from(share.denominator),
            ),
            None => (u64::MAX, 0, 1),
        };
        for (block, (&rw, &fw)) in rise.iter().zip(fall).enumerate() {
            let mut mask = rw | fw;
            if mask == 0 {
                continue;
            }
            let start = block * 64;
            let (src_heads, src_uniform) = if let Some((p_heads, p_uni, detached, blk_base)) =
                parent_place0
                && (detached[(blk_base + block) >> 6] >> ((blk_base + block) & 63)) & 1 == 0
            {
                (p_heads, p_uni)
            } else {
                (place0, uniform)
            };
            let is_uniform = src_uniform[block];
            let rep_run = src_heads[start].head;
            while mask != 0 {
                let offset = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let local = start + offset;
                let run_val = if is_uniform {
                    rep_run
                } else {
                    src_heads[local].head
                };
                let run = run_val.frame();
                let before_lum = if before_slice.is_empty() {
                    if run != now && strong_slice[local].strong_frame() == run {
                        continue;
                    }
                    origins[local]
                } else if run == now {
                    let origin = origins[local];
                    before_slice[local] = origin;
                    origin
                } else {
                    if strong_slice[local].strong_frame() == run {
                        continue;
                    }
                    before_slice[local]
                };
                let lum = luminance[local];
                let darker = u64::from(before_lum.min(lum));
                let brighter = u64::from(before_lum.max(lum));
                let change = brighter - darker;
                let exceeded = if darker >= share_from {
                    let lhs = change * share_den;
                    let rhs = darker * share_num;
                    if strict { lhs > rhs } else { lhs >= rhs }
                } else if strict {
                    change > change_limit
                } else {
                    change >= change_limit
                };
                if exceeded {
                    let new_packed = (run << 1) | u32::from(run_val.started_after_a_pause());
                    let old_packed = strong_slice[local].0;
                    if new_packed != old_packed {
                        strong_slice[local] = StrengthSlot(new_packed);
                        if let Some((px_base, log)) = undo.as_mut() {
                            log.push((
                                u32::try_from(*px_base + local).expect("pixel index fits u32"),
                                old_packed,
                                new_packed,
                            ));
                        }
                    }
                }
            }
        }
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "specialized simple-threshold band update without per-pixel uniform/undo branches"
    )]
    fn record_band_bits_simple<const HAS_UNDO: bool>(
        thresh_u32: u32,
        strong_slice: &mut [StrengthSlot],
        before_slice: &mut [u32],
        rise: &[u64],
        fall: &[u64],
        strong_bits: Option<&[u64]>,
        origins: &[u32],
        luminance: &[u32],
        place0: &[HeadSlot],
        uniform: &[bool],
        parent_place0: Option<ParentPlace0<'_>>,
        now: FrameNumber,
        px_base: usize,
        mut undo_log: Option<&mut Vec<(u32, u32, u32)>>,
    ) {
        for (block, (&rw, &fw)) in rise.iter().zip(fall).enumerate() {
            let mut mask = rw | fw;
            if mask == 0 {
                continue;
            }
            let start = block * 64;
            let (src_heads, src_uniform) = if let Some((p_heads, p_uni, detached, blk_base)) =
                parent_place0
                && (detached[(blk_base + block) >> 6] >> ((blk_base + block) & 63)) & 1 == 0
            {
                (p_heads, p_uni)
            } else {
                (place0, uniform)
            };
            let sb_word = strong_bits.map(|sb| sb[block]);
            if src_uniform[block] {
                let rep_run = src_heads[start].head;
                let run = rep_run.frame();
                let new_packed = (run << 1) | u32::from(rep_run.started_after_a_pause());
                if run == now {
                    if let Some(sbw) = sb_word {
                        let mut strong_m = mask & sbw;
                        while strong_m != 0 {
                            let local = start + strong_m.trailing_zeros() as usize;
                            strong_m &= strong_m - 1;
                            let old_packed = strong_slice[local].0;
                            if new_packed != old_packed {
                                strong_slice[local] = StrengthSlot(new_packed);
                                if HAS_UNDO && let Some(log) = undo_log.as_deref_mut() {
                                    log.push((
                                        u32::try_from(px_base + local)
                                            .expect("pixel index fits u32"),
                                        old_packed,
                                        new_packed,
                                    ));
                                }
                            }
                        }
                        let mut weak_m = mask & !sbw;
                        while weak_m != 0 {
                            let local = start + weak_m.trailing_zeros() as usize;
                            weak_m &= weak_m - 1;
                            before_slice[local] = origins[local];
                        }
                    } else {
                        while mask != 0 {
                            let local = start + mask.trailing_zeros() as usize;
                            mask &= mask - 1;
                            let origin = origins[local];
                            before_slice[local] = origin;
                            if origin.abs_diff(luminance[local]) >= thresh_u32 {
                                let old_packed = strong_slice[local].0;
                                if new_packed != old_packed {
                                    strong_slice[local] = StrengthSlot(new_packed);
                                    if HAS_UNDO && let Some(log) = undo_log.as_deref_mut() {
                                        log.push((
                                            u32::try_from(px_base + local)
                                                .expect("pixel index fits u32"),
                                            old_packed,
                                            new_packed,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                } else {
                    while mask != 0 {
                        let local = start + mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        if strong_slice[local].strong_frame() == run {
                            continue;
                        }
                        if before_slice[local].abs_diff(luminance[local]) >= thresh_u32 {
                            let old_packed = strong_slice[local].0;
                            if new_packed != old_packed {
                                strong_slice[local] = StrengthSlot(new_packed);
                                if HAS_UNDO && let Some(log) = undo_log.as_deref_mut() {
                                    log.push((
                                        u32::try_from(px_base + local)
                                            .expect("pixel index fits u32"),
                                        old_packed,
                                        new_packed,
                                    ));
                                }
                            }
                        }
                    }
                }
                continue;
            }
            if let Some(sbw) = sb_word {
                while mask != 0 {
                    let offset = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    let local = start + offset;
                    let run_val = src_heads[local].head;
                    let run = run_val.frame();
                    if run == now {
                        if (sbw >> offset) & 1 != 0 {
                            let new_packed =
                                (run << 1) | u32::from(run_val.started_after_a_pause());
                            let old_packed = strong_slice[local].0;
                            if new_packed != old_packed {
                                strong_slice[local] = StrengthSlot(new_packed);
                                if HAS_UNDO && let Some(log) = undo_log.as_deref_mut() {
                                    log.push((
                                        u32::try_from(px_base + local)
                                            .expect("pixel index fits u32"),
                                        old_packed,
                                        new_packed,
                                    ));
                                }
                            }
                        } else {
                            before_slice[local] = origins[local];
                        }
                        continue;
                    }
                    if strong_slice[local].strong_frame() == run {
                        continue;
                    }
                    if before_slice[local].abs_diff(luminance[local]) >= thresh_u32 {
                        let new_packed = (run << 1) | u32::from(run_val.started_after_a_pause());
                        let old_packed = strong_slice[local].0;
                        if new_packed != old_packed {
                            strong_slice[local] = StrengthSlot(new_packed);
                            if HAS_UNDO && let Some(log) = undo_log.as_deref_mut() {
                                log.push((
                                    u32::try_from(px_base + local).expect("pixel index fits u32"),
                                    old_packed,
                                    new_packed,
                                ));
                            }
                        }
                    }
                }
            } else {
                while mask != 0 {
                    let offset = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    let local = start + offset;
                    let run_val = src_heads[local].head;
                    let run = run_val.frame();
                    let before_lum = if run == now {
                        let origin = origins[local];
                        before_slice[local] = origin;
                        origin
                    } else {
                        if strong_slice[local].strong_frame() == run {
                            continue;
                        }
                        before_slice[local]
                    };
                    if before_lum.abs_diff(luminance[local]) >= thresh_u32 {
                        let new_packed = (run << 1) | u32::from(run_val.started_after_a_pause());
                        let old_packed = strong_slice[local].0;
                        if new_packed != old_packed {
                            strong_slice[local] = StrengthSlot(new_packed);
                            if HAS_UNDO && let Some(log) = undo_log.as_deref_mut() {
                                log.push((
                                    u32::try_from(px_base + local).expect("pixel index fits u32"),
                                    old_packed,
                                    new_packed,
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    /// Takes the transitions of frame `now`, after `counter` took them.
    ///
    /// `origins` holds the luminance each transition is measured from and
    /// `luminance` the luminance at `now`.
    #[expect(
        clippy::too_many_arguments,
        reason = "transitions, optional band flags, origins, luminance, counter, frame number and bands"
    )]
    pub(crate) fn record(
        &mut self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        origins: &[u32],
        luminance: &[u32],
        counter: &Counter,
        now: FrameNumber,
        bands: &Bands,
    ) {
        // Keep the strength history in the same band; a wrong offset reads another pixel's run.
        // See docs/adr/0276-record-relaxed-tier-strength-on-row-bands.md.
        self.ensure_dense_synced();
        self.run_strong.fill(0);
        let limit = self.limit;
        let same_origin_run = self.same_origin_run && self.before.is_empty();
        if same_origin_run {
            let jobs: Vec<_> = bands
                .of_mut(&mut self.strong)
                .enumerate()
                .filter_map(|(index, item)| {
                    if band_any.is_some_and(|flags| !flags[index]) {
                        return None;
                    }
                    Some((index, item))
                })
                .collect();
            bands.run(jobs, |(index, strong_band)| {
                let first = Bands::first_row(index) * bands.width();
                for (block, directions) in transitions[first..][..strong_band.len()]
                    .chunks(64)
                    .enumerate()
                {
                    if directions.iter().all(Option::is_none) {
                        continue;
                    }
                    let start = block * 64;
                    let newest = counter.newest_runs(first + start);
                    for (offset, direction) in directions.iter().enumerate() {
                        if direction.is_none() {
                            continue;
                        }
                        let local = start + offset;
                        let pixel = first + local;
                        let newest = newest(offset);
                        let run = newest.frame();
                        if run != now && strong_band[local].strong_frame() == run {
                            continue;
                        }
                        let (before_lum, lum) = (origins[pixel], luminance[pixel]);
                        let darker = before_lum.min(lum);
                        let brighter = before_lum.max(lum);
                        if limit.is_exceeded(darker, brighter) {
                            strong_band[local] = StrengthSlot(
                                (run << 1) | u32::from(newest.started_after_a_pause()),
                            );
                        }
                    }
                }
            });
            return;
        }
        let jobs: Vec<_> = bands
            .of_mut(&mut self.strong)
            .zip(bands.of_mut(&mut self.before))
            .enumerate()
            .filter_map(|(index, item)| {
                if band_any.is_some_and(|flags| !flags[index]) {
                    return None;
                }
                Some((index, item))
            })
            .collect();
        bands.run(jobs, |(index, (strong_band, before_band))| {
            let first = Bands::first_row(index) * bands.width();
            for (block, directions) in transitions[first..][..strong_band.len()]
                .chunks(64)
                .enumerate()
            {
                if directions.iter().all(Option::is_none) {
                    continue;
                }
                let start = block * 64;
                let newest = counter.newest_runs(first + start);
                for (offset, direction) in directions.iter().enumerate() {
                    if direction.is_none() {
                        continue;
                    }
                    let local = start + offset;
                    let pixel = first + local;
                    let newest = newest(offset);
                    let run = newest.frame();
                    let before_lum = if run == now {
                        let origin = origins[pixel];
                        before_band[local] = origin;
                        origin
                    } else {
                        if strong_band[local].strong_frame() == run {
                            continue;
                        }
                        before_band[local]
                    };
                    // A later member can lie on either side of where the run began.
                    let lum = luminance[pixel];
                    let darker = before_lum.min(lum);
                    let brighter = before_lum.max(lum);
                    if limit.is_exceeded(darker, brighter) {
                        strong_band[local] =
                            StrengthSlot((run << 1) | u32::from(newest.started_after_a_pause()));
                    }
                }
            }
        });
    }

    /// What the pixels with at least `runs` runs from `window_from` on show
    /// at frame `now`, where `counter` holds their runs. The bands of
    /// `bands` measure their own pixels, and their areas join in any order.
    pub(crate) fn measure(
        &self,
        counter: &Counter,
        runs: usize,
        window_from: FrameNumber,
        now: FrameNumber,
        bands: &Bands,
    ) -> Flashing {
        let empty = || Flashing {
            strong: FlashArea::default(),
            run_started: false,
            run_started_without_pauses: false,
        };
        let join = |all: Flashing, band: Flashing| Flashing {
            strong: all.strong.join(band.strong),
            run_started: all.run_started | band.run_started,
            run_started_without_pauses: all.run_started_without_pauses
                | band.run_started_without_pauses,
        };
        if !counter.pauses_matter(window_from) {
            // Without a pause inside the window every reading has the same
            // runs.
            let mut flashing = counter
                .fold_bands_with_runs(
                    runs,
                    window_from,
                    bands,
                    empty,
                    |flashing, pixel, column, row| {
                        flashing.run_started |= counter.run_frame(pixel, 0) == now;
                        if self.strong[pixel].strong_frame() >= window_from {
                            flashing.strong.include(column, row);
                        }
                    },
                )
                .into_iter()
                .fold(empty(), join);
            flashing.run_started_without_pauses = flashing.run_started;
            flashing.strong.under = [flashing.strong.pixels; RunReadings::COUNT];
            return flashing;
        }
        let place = runs - 1;
        counter
            .fold_bands_with_runs(
                runs,
                window_from,
                bands,
                empty,
                |flashing, pixel, column, row| {
                    let started = counter.run_frame(pixel, 0) == now;
                    flashing.run_started |= started;
                    let has_runs_without_pauses =
                        counter.run_counts_under(pixel, place, RunReadings::WITHOUT_PAUSES);
                    flashing.run_started_without_pauses |= started
                        && has_runs_without_pauses
                        && counter.run_counts_under(pixel, 0, RunReadings::WITHOUT_PAUSES);
                    let slot = self.strong[pixel];
                    let strong = slot.strong_frame();
                    if strong >= window_from {
                        // A strong run that started after a pause is no run
                        // under the lenient reading: its members continue a
                        // run older than the window, which is no strong run
                        // of the window. A newer strong run would have taken
                        // its place here.
                        let strong_without_pauses = has_runs_without_pauses && !slot.after_pause();
                        flashing.strong.include(column, row);
                        flashing.strong.count_under([
                            true,
                            strong_without_pauses,
                            true,
                            strong_without_pauses,
                        ]);
                    }
                },
            )
            .into_iter()
            .fold(empty(), join)
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::*;
    use crate::flash::counting::{
        DirectionWords, LONGEST_SLICED_BATCH, LONGEST_SLICED_WINDOW, Run,
    };
    use crate::rule_set::{Comparison, ShareOfTheDarkerState, StrengthLimit};

    #[test]
    fn a_look_back_finds_what_its_own_block_held() {
        let mut undo = StrengthUndo::new(600);
        let write = |undo: &mut StrengthUndo, blk, frame, held| {
            let old = BitSlicedStrengthBlock {
                after_pause: held,
                ..BitSlicedStrengthBlock::default()
            };
            undo.push(blk, frame, 5, &old);
        };
        let held =
            |undo: &StrengthUndo, blk, frame| undo.at(blk, frame).map(|old| old.old_after_pause);

        // The first rows of the band are written up to frame 29, the last ones only up to 15.
        write(&mut undo, 3, 12, 100);
        write(&mut undo, 4, 12, 200);
        write(&mut undo, 3, 20, 101);
        write(&mut undo, 3, 29, 102);
        write(&mut undo, 599, 11, 300);
        write(&mut undo, 599, 15, 301);
        assert_eq!(held(&undo, 3, 11), Some(100));
        assert_eq!(held(&undo, 3, 12), Some(101));
        assert_eq!(held(&undo, 3, 20), Some(102));
        assert_eq!(held(&undo, 3, 28), Some(102));
        assert_eq!(held(&undo, 3, 29), None);
        assert_eq!(held(&undo, 4, 11), Some(200));
        assert_eq!(held(&undo, 4, 12), None);
        assert_eq!(held(&undo, 599, 10), Some(300));
        assert_eq!(held(&undo, 599, 14), Some(301));
        assert_eq!(held(&undo, 599, 15), None);
        assert_eq!(held(&undo, 5, 10), None);

        // The next batch begins with nothing written.
        undo.clear();
        assert_eq!(held(&undo, 3, 11), None);
        write(&mut undo, 4, 31, 201);
        write(&mut undo, 3, 32, 103);
        assert_eq!(held(&undo, 3, 31), Some(103));
        assert_eq!(held(&undo, 3, 32), None);
        assert_eq!(held(&undo, 4, 30), Some(201));
        assert_eq!(held(&undo, 599, 10), None);
    }

    #[test]
    fn the_room_of_a_busy_batch_goes_with_the_calm_ones_after_it() {
        let mut undo = StrengthUndo::new(600);
        let fill = |undo: &mut StrengthUndo, entries: usize| {
            for entry in 0..entries {
                undo.push(entry % 600, 9, 5, &BitSlicedStrengthBlock::default());
            }
        };
        fill(&mut undo, 6_000);
        let busy = undo.entries.capacity();
        undo.clear();
        assert_eq!(
            undo.entries.capacity(),
            busy,
            "a busy scene lasts longer than a batch"
        );
        fill(&mut undo, 6_000);
        assert_eq!(undo.entries.capacity(), busy);

        undo.clear();
        for batch in 1..=20 {
            fill(&mut undo, 10);
            undo.clear();
            let room = (busy >> batch).max(StrengthUndo::ROOM_KEPT);
            assert_eq!(undo.entries.capacity(), room, "after {batch} calm batches");
        }
        assert!(undo.entries.capacity() >= 20);

        // The room that always stays also stays when half of the room before is less.
        fill(&mut undo, 200);
        undo.clear();
        fill(&mut undo, 70);
        undo.clear();
        assert_eq!(undo.entries.capacity(), 140, "twice the last batch");
        undo.clear();
        assert_eq!(undo.entries.capacity(), StrengthUndo::ROOM_KEPT);
    }

    /// A name for each way of `record_band_bits`, whether it is told the strong changes, and its
    /// empty history.
    fn ways_to_take_words(
        pixels: usize,
        limit: StrengthLimit,
    ) -> [(&'static str, bool, RunStrengths); 3] {
        // A second limit for states that no pixel is bright enough for changes no result.
        let with_share = StrengthLimit {
            bright_state_share: Some(ShareOfTheDarkerState {
                darker_state_from_cd_m2: 10_000,
                numerator: 1,
                denominator: 20,
            }),
            ..limit
        };
        [
            ("words", false, RunStrengths::new(pixels, limit)),
            ("strong bits", true, RunStrengths::new(pixels, limit)),
            ("two limits", false, RunStrengths::new(pixels, with_share)),
        ]
    }

    /// Hands a frame to `record_band_bits` in each of its ways and compares what it notes with
    /// `strengths`, which took the frame one pixel at a time.
    fn takes_the_same_from_words(
        ways: &mut [(&str, bool, RunStrengths)],
        strengths: &RunStrengths,
        (transitions, origins, luminance): (&[Option<Direction>], &[u32], &[u32]),
        counter: &Counter,
        now: FrameNumber,
    ) {
        let words = DirectionWords::of(transitions, None);
        let heads: Vec<HeadSlot> = (0..transitions.len())
            .map(|pixel| {
                let run = match counter.run_frame(pixel, 0) {
                    0 => Run::NONE,
                    frame => Run::packed(
                        frame,
                        Direction::Rising,
                        counter.started_after_a_pause(pixel, 0),
                    ),
                };
                HeadSlot {
                    head: run,
                    last: run,
                }
            })
            .collect();
        let uniform: Vec<bool> = heads
            .chunks(64)
            .map(|block| block.iter().all(|slot| slot == &block[0]))
            .collect();
        assert!(uniform[2] && !uniform[0], "both kinds of block");
        let strong_bits: Vec<u64> = (0..words.rise.len())
            .map(|block| {
                (block * 64..transitions.len().min((block + 1) * 64))
                    .filter(|&pixel| {
                        let (from, to) = (origins[pixel], luminance[pixel]);
                        strengths.limit.is_exceeded(from.min(to), from.max(to))
                    })
                    .fold(0, |bits, pixel| bits | 1 << (pixel % 64))
            })
            .collect();
        for (name, with_strong_bits, way) in ways {
            RunStrengths::record_band_bits(
                way.limit,
                &mut way.strong,
                &mut way.before,
                &words.rise,
                &words.fall,
                with_strong_bits.then_some(&strong_bits),
                origins,
                luminance,
                &heads,
                &uniform,
                None,
                now,
                None,
            );
            for (pixel, (slot, expected)) in way.strong.iter().zip(&strengths.strong).enumerate() {
                assert_eq!(slot.0, expected.0, "strength: {name}/{now}/{pixel}");
            }
            // A run that is known to be strong needs no origin any more.
            if !*with_strong_bits {
                assert_eq!(way.before, strengths.before, "origins: {name}/{now}");
            }
        }
    }

    /// The area, the area at the faster limit and the strength of the tier, measured together in
    /// blocks of 64 pixels, are those that each measure finds alone.
    #[test]
    fn the_tier_measured_in_blocks_is_the_tier_of_its_pixels() {
        const WIDTH: usize = 192;
        const PIXELS: usize = WIDTH * 35;
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        };
        let bands = Bands::new(WIDTH);
        let columns = u32::try_from(WIDTH).expect("a width");
        let random = |seed: usize, now: FrameNumber| {
            (seed ^ (now as usize * 0x9e37)).wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40
        };
        for packed in [true, false] {
            let mut counter = Counter::new(columns, PIXELS, &[6, 10], None);
            if packed {
                counter = counter.compact(&[6, 10], false);
            }
            let mut strengths = RunStrengths::new(PIXELS, limit);
            // How often there was a strong area, a flash area that is smaller without the run after a
            // pause, a start, and a strong area that is smaller without it.
            let mut seen = [0; 4];
            for now in 1..=90_u32 {
                let from = now.saturating_sub(24).max(1);
                // Some blocks turn as one, in some each pixel turns on its own, and some turn as
                // one until frame 40. A quarter of them rests for 30 frames.
                let source = |pixel: usize| match (pixel / 64) % 3 {
                    0 => pixel / 64,
                    2 if now <= 40 || pixel % 64 != 9 => 1000 + pixel / 64,
                    _ => pixel * 31,
                };
                let turn = |pixel: usize| {
                    let rests = (pixel / 64) % 4 == 3 && (15..45).contains(&now);
                    let falls = !now.is_multiple_of(2);
                    (!rests && random(source(pixel), now) % 8 != 0).then_some(if falls {
                        Direction::Falling
                    } else {
                        Direction::Rising
                    })
                };
                let transitions: Vec<_> = (0..PIXELS).map(turn).collect();
                let origins = vec![0; PIXELS];
                let light = |pixel: usize| if random(pixel, now) % 9 == 0 { 50 } else { 30 };
                let luminance: Vec<u32> = (0..PIXELS).map(|pixel| light(pixel) * 65_536).collect();
                counter.record(&transitions, None, now, from, None, &bands);
                strengths.record(
                    &transitions,
                    None,
                    &origins,
                    &luminance,
                    &counter,
                    now,
                    &bands,
                );
                assert_eq!(counter.is_packed(), packed, "frame {now}");

                let found = counter
                    .tier_frame(6, 10, from, now, &strengths.strong, &bands)
                    .expect("a width of whole blocks");
                let alone = (
                    counter.flash_area(7, from, &bands),
                    counter.flash_area(11, from, &bands),
                    strengths.measure(&counter, 7, from, now, &bands),
                );
                assert_eq!(found, alone, "frame {now}, {packed}");
                let (area, _, flashing) = found;
                seen[0] += usize::from(flashing.strong.pixels > 0);
                seen[1] += usize::from(area.under[1] < area.pixels);
                seen[2] += usize::from(flashing.run_started);
                seen[3] += usize::from(flashing.strong.under[1] < flashing.strong.pixels);
            }
            assert!(seen.iter().all(|&frames| frames > 0), "{seen:?}, {packed}");
        }
    }

    /// Every pixel that is past the limit needs its run after a pause for that, so none starts a
    /// run that counts without it. The block has one state, or a pixel that never changes.
    #[test]
    fn a_tier_over_the_limit_only_with_the_run_after_a_pause_starts_no_run_without_it() {
        const WIDTH: usize = 128;
        const PIXELS: usize = WIDTH * 16;
        const LAST: FrameNumber = 46;
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        };
        let bands = Bands::new(WIDTH);
        for (packed, mixed) in [(true, false), (true, true), (false, false), (false, true)] {
            let mut counter = Counter::new(128, PIXELS, &[6, 10], None);
            if packed {
                counter = counter.compact(&[6, 10], false);
            }
            let mut strengths = RunStrengths::new(PIXELS, limit);
            for now in 1..=LAST {
                // One run, a pause longer than the window, and seven runs.
                let turn = match now {
                    1 => Some(Direction::Rising),
                    40.. if now % 2 == 0 => Some(Direction::Rising),
                    40.. => Some(Direction::Falling),
                    _ => None,
                };
                let transitions: Vec<_> = (0..PIXELS)
                    .map(|pixel| turn.filter(|_| !mixed || pixel % 64 != 9))
                    .collect();
                let from = now.saturating_sub(24).max(1);
                counter.record(&transitions, None, now, from, None, &bands);
                strengths.record(
                    &transitions,
                    None,
                    &vec![0; PIXELS],
                    &vec![50 * 65_536; PIXELS],
                    &counter,
                    now,
                    &bands,
                );
            }
            assert_eq!(counter.is_packed(), packed);
            let (area, fast, flashing) = counter
                .tier_frame(6, 10, LAST - 24, LAST, &strengths.strong, &bands)
                .expect("a width of whole blocks");
            let changing = PIXELS - if mixed { PIXELS / 64 } else { 0 };
            assert_eq!([area.pixels, fast.pixels], [changing as u64, 0]);
            assert_eq!(area.under[1], 0, "{packed}, {mixed}");
            assert!(flashing.run_started, "{packed}, {mixed}");
            assert!(!flashing.run_started_without_pauses, "{packed}, {mixed}");
        }
    }

    #[test]
    fn strength_history_keeps_origins_and_pauses_across_partial_bands() {
        // Five pixel roles do not repeat at the 112-pixel band boundary. The third block of 64
        // pixels has one role, so that all its pixels have the same runs.
        let role = |pixel: usize| if pixel / 64 == 2 { 2 } else { pixel % 5 };
        let pixels = 7 * 35;
        let unit = 65_536;
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        };
        for threads in [1, 2, 3, 16] {
            let bands =
                Bands::with_threads(7, NonZeroUsize::new(threads).expect("positive threads"))
                    .expect("worker pool");
            let mut counter = Counter::new(7, pixels, &[6], None);
            let mut strengths = RunStrengths::new(pixels, limit);
            let mut ways = ways_to_take_words(pixels, limit);
            for (now, window_from) in [(1, 1), (2, 1), (3, 1), (20, 10)] {
                let mut transitions = vec![None; pixels];
                let mut origins = vec![0; pixels];
                let mut luminance = vec![0; pixels];
                for pixel in 0..pixels {
                    let group = role(pixel);
                    if group == 0 || now == 3 {
                        continue;
                    }
                    transitions[pixel] = Some(if group == 3 {
                        Direction::Falling
                    } else {
                        Direction::Rising
                    });
                    origins[pixel] = if now == 20 || group == 3 { 100 } else { 10 } * unit;
                    luminance[pixel] = match (now, group) {
                        (1, 3) => 80,
                        (1, _) => 30,
                        (2, 1 | 4) => 50,
                        (2, 2) => 70,
                        (2 | 20, 3) => 0,
                        (20, _) => 150,
                        _ => unreachable!(),
                    } * unit;
                }
                counter.record(&transitions, None, now, window_from, None, &bands);
                strengths.record(
                    &transitions,
                    None,
                    &origins,
                    &luminance,
                    &counter,
                    now,
                    &bands,
                );
                takes_the_same_from_words(
                    &mut ways,
                    &strengths,
                    (&transitions, &origins, &luminance),
                    &counter,
                    now,
                );
                for pixel in 0..pixels {
                    let group = role(pixel);
                    let before = if group == 0 {
                        0
                    } else if now == 20 || group == 3 {
                        100
                    } else {
                        10
                    };
                    let strong = if group == 0 || now == 1 || (now < 20 && matches!(group, 1 | 4)) {
                        0
                    } else if now == 20 {
                        20
                    } else {
                        1
                    };
                    assert_eq!(
                        strengths.before[pixel],
                        before * unit,
                        "origin: {threads}/{now}/{pixel}"
                    );
                    assert_eq!(
                        strengths.strong[pixel].strong_frame(),
                        strong,
                        "strength: {threads}/{now}/{pixel}"
                    );
                    assert_eq!(
                        strengths.strong[pixel].after_pause(),
                        now == 20 && group != 0,
                        "pause: {threads}/{now}/{pixel}"
                    );
                }
            }
        }
    }

    #[test]
    fn abs_diff_ge_mask_i32_matches_scalar_all_densities() {
        let mut state: u64 = 0x1234_5678_9ABC_DEF1;
        let mut next_u64 = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        let max_light = 1_u32 << 30;
        let thresholds = [
            0_u32,
            1,
            40 * 65_536,
            40 * 65_536 + 1,
            1 << 29,
            max_light,
            max_light + 1,
            i32::MAX.cast_unsigned(),
        ];
        let mut masks = vec![
            0_u64,
            1,
            1_u64 << 63,
            0x0000_0000_0000_000F,
            0x0000_0000_0000_001F,
            0x0000_FFFF_0000_0000,
            0xFFFF_0000_0003_0005,
            0x0001_0003_0007_FFFF,
            !0_u64,
        ];
        for _ in 0..32 {
            masks.push(next_u64());
        }

        for &thresh in &thresholds {
            let mut lhs = [0_u32; 64];
            let mut rhs = [0_u32; 64];
            for idx in 0..64 {
                match idx % 8 {
                    0 => {
                        lhs[idx] = 0;
                        rhs[idx] = thresh.min(max_light);
                    }
                    1 => {
                        lhs[idx] = thresh.min(max_light);
                        rhs[idx] = 0;
                    }
                    2 => {
                        lhs[idx] = 100_000;
                        rhs[idx] = 100_000_u32
                            .saturating_add(thresh.saturating_sub(1))
                            .min(max_light);
                    }
                    3 => {
                        lhs[idx] = max_light;
                        rhs[idx] = max_light.saturating_sub(thresh);
                    }
                    _ => {
                        lhs[idx] =
                            u32::try_from(next_u64() % u64::from(max_light + 1)).expect("fits u32");
                        rhs[idx] =
                            u32::try_from(next_u64() % u64::from(max_light + 1)).expect("fits u32");
                    }
                }
            }
            for &mask in &masks {
                let got = abs_diff_ge_mask_i32(&lhs, &rhs, thresh, mask);
                let mut expected = 0_u64;
                for idx in 0..64 {
                    if ((mask >> idx) & 1) != 0 && lhs[idx].abs_diff(rhs[idx]) >= thresh {
                        expected |= 1_u64 << idx;
                    }
                }
                assert_eq!(got, expected, "thresh={thresh} mask={mask:#x}");
            }
        }
    }

    /// The band that keeps the starts of weak runs against one that forgets them before each frame
    /// and so searches the counter's ring for every run that grows strong.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one random loop over windows, batches, frames and blocks"
    )]
    fn a_run_that_grows_strong_has_the_start_a_search_of_the_ring_finds() {
        const BLOCKS: usize = 5;
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        };
        let bands = Bands::new(BLOCKS * 64 / crate::bands::BAND_ROWS);
        let longest_window = FrameNumber::try_from(LONGEST_SLICED_WINDOW).expect("a window");
        let longest_batch = u64::try_from(LONGEST_SLICED_BATCH).expect("a batch");
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let (mut known, mut searched, mut single) = (0, 0, 0);
        for round in 0..45 {
            let window = 3 + round % (longest_window - 2);
            // In every fourth round few changes are strong, so most tiles have none.
            let few_strong = round % 4 == 0;
            let mut counters = [(); 2].map(|()| BitSlicedBand::new(BLOCKS * 64));
            let detached = [random() & 0b11111];
            let mut tiers = [(); 2].map(|()| RunStrengths::new(BLOCKS * 64, limit));
            let (mut now, mut before_from) = (1, 1);
            while now < 400 {
                let length = 1 + FrameNumber::try_from(random() % longest_batch).expect("a batch");
                let from = |frame: FrameNumber| frame.saturating_sub(window - 1).max(1);
                let last = now + length - 1;
                // Frames on their own turn the bits into one slot for each pixel. What the tier
                // does with such a frame doesn't matter here, only that runs start meanwhile.
                let on_their_own = random() % 8 == 0;
                for counter in &mut counters {
                    counter.begin_batch_frames(now, last, from(now));
                }
                for tier in &mut tiers {
                    if on_their_own {
                        tier.ensure_dense_synced();
                    } else {
                        tier.split_all6_bands_mut(&bands, from(now), true, true);
                        tier.bs_bands[0].begin_batch_frames(from(now), last);
                    }
                }
                single += u32::from(on_their_own);
                for frame in now..=last {
                    let mut words = [[0_u64; BLOCKS]; 5];
                    for block in 0..BLOCKS {
                        // Few transitions at some times, so that pixels pause.
                        let busy = if frame / 50 % 3 == 2 {
                            random() & random() & random() & random() & random()
                        } else {
                            random() & random()
                        };
                        // Most pixels go on in their direction, so runs get long.
                        let counter = &mut counters[usize::from(detached[0] >> block & 1 == 0)];
                        let falls = counter.core[block].last_dir ^ (random() & random() & random());
                        let (rise, fall) = (busy & !falls, busy & falls);
                        let (new, paused, _) = counter.record_block::<11>(
                            block,
                            rise,
                            fall,
                            frame,
                            before_from,
                            from(frame),
                            &mut [0; 11],
                        );
                        words[0][block] = rise;
                        words[1][block] = fall;
                        // What is left over where nothing changed must not be read.
                        words[2][block] = if busy == 0 { random() } else { new };
                        words[3][block] = if busy == 0 { random() } else { paused };
                        words[4][block] = busy & random() & random() & random();
                        if few_strong && random() % 32 != 0 {
                            words[4][block] = 0;
                        }
                    }
                    before_from = from(frame);
                    for counter in &mut counters {
                        counter.cur_wf = from(frame);
                        counter.last_now = frame;
                    }
                    if on_their_own {
                        continue;
                    }
                    let [child, parent] = &counters;
                    let [rise, fall, new, paused, strong] = &words;
                    let was_strong: Vec<u64> = tiers[0].bs_bands[0]
                        .blocks
                        .iter()
                        .map(|block| block.run_strong)
                        .collect();
                    tiers[1].bs_bands[0].weak_starts.fill(WeakStarts::default());
                    for tier in &mut tiers {
                        for blocks in [0..2, 2..BLOCKS] {
                            RunStrengths::record_tile_bs_simple::<true, true>(
                                limit,
                                &mut tier.bs_bands[0],
                                &mut [],
                                blocks.start,
                                &rise[blocks.clone()],
                                &fall[blocks.clone()],
                                None,
                                &new[blocks.clone()],
                                &paused[blocks.clone()],
                                Some(&strong[blocks]),
                                &[],
                                &[],
                                frame,
                                from(frame),
                                child,
                                Some((parent, &detached)),
                            );
                        }
                    }
                    let kept = &tiers[0].bs_bands[0];
                    for block in 0..BLOCKS {
                        let grown = (rise[block] | fall[block])
                            & !new[block]
                            & !was_strong[block]
                            & strong[block];
                        let has_start =
                            ge_u6(&kept.weak_starts[block].counted_from(kept.band_epoch), 1);
                        known += (grown & has_start).count_ones();
                        searched += (grown & !has_start).count_ones();
                    }
                    // Nobody asks whether a run paused once its start has left the window, and the
                    // counter forgets it then.
                    let state = |tier: &RunStrengths| {
                        let band = &tier.bs_bands[0];
                        let first = from(frame).saturating_sub(band.band_epoch) + 1;
                        let mut blocks = band.blocks.clone();
                        for block in &mut blocks {
                            block.after_pause &= ge_u6(&block.off, first);
                        }
                        (blocks, band.band_epoch, band.band_newest_strong)
                    };
                    assert_eq!(
                        state(&tiers[0]),
                        state(&tiers[1]),
                        "window {window}, frame {frame}"
                    );
                }
                if !on_their_own {
                    // Each frame of the batch, read back at its end.
                    for frame in now..=last {
                        for block in 0..BLOCKS {
                            let [kept, forgets] = [0, 1].map(|tier: usize| {
                                tiers[tier].bs_bands[0].strong_masks_at(
                                    block,
                                    !0,
                                    !0,
                                    frame,
                                    from(frame),
                                )
                            });
                            assert_eq!(kept, forgets, "window {window}, frame {frame} of {last}");
                        }
                    }
                }
                now = last + 1;
            }
        }
        assert!(
            known > 10_000 && searched > 1_000 && single > 100,
            "{known} starts known, {searched} searched, {single} times single frames"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end verification of record_tile_bs_simple across sparse, dense, twin, and undo paths"
    )]
    fn record_tile_bs_simple_matches_scalar_and_undo() {
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        };
        let unit = 65_536_u32;
        let blocks = 4_usize;
        let pixels = blocks * 64;
        let mut parent_bs = BitSlicedBand::new(pixels);
        let mut child_bs = BitSlicedBand::new(pixels);
        // Blocks 0, 2 attached to parent; blocks 1, 3 detached in child.
        let detached = [0b1010_u64];

        let mut tier_band = BitSlicedStrengthBand::new(blocks);
        let mut before = vec![0_u32; pixels];
        // Ground-truth per-frame strong state for verifying `strong_masks_at` undo!
        let mut ref_strong_frame = vec![0_u32; pixels];
        let mut ref_after_pause = vec![false; pixels];
        let mut ref_before = vec![0_u32; pixels];
        let mut ref_run_start = vec![0_u32; pixels];
        let mut ref_run_paused = vec![false; pixels];
        let mut snapshots: Vec<(FrameNumber, FrameNumber, Vec<u32>, Vec<bool>)> = Vec::new();

        // Batch frames 1..=25 (with a pause gap at frame 15!).
        let frames: &[(FrameNumber, FrameNumber)] = &[
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1),
            (5, 1),
            (15, 10),
            (16, 10),
            (17, 10),
            (18, 10),
        ];
        parent_bs.begin_batch_frames(1, 18, 1);
        child_bs.begin_batch_frames(1, 18, 1);
        tier_band.begin_batch_frames(1, 18);

        let mut prev_wf = 1_u32;
        for (step, &(now, wf)) in frames.iter().enumerate() {
            let mut rise = [0_u64; 4];
            let mut fall = [0_u64; 4];
            let mut ns_words = [0_u64; 4];
            let mut pn_words = [0_u64; 4];
            let mut origins = vec![10 * unit; pixels];
            let mut lum = vec![10 * unit; pixels];

            match now {
                1 => {
                    // Block 0: all 64 start weak; Block 1: 16-px quarter weak + 16-px strong;
                    // Block 2: 32 start weak; Block 3: 1 pixel starts weak.
                    rise[0] = !0_u64;
                    rise[1] = 0x0000_FFFF_0000_FFFF;
                    rise[2] = 0x0000_0000_FFFF_FFFF;
                    rise[3] = 1_u64 << 7;
                    lum.fill(30 * unit); // +20 cd/m2 (weak)
                    lum[96..112].fill(80 * unit); // +70 cd/m2 (strong)
                }
                2 => {
                    // Block 0: upper half starts new weak run on frame 2; lower half continues from frame 1 and crosses 40!
                    // Block 1: quarter 0 continues from frame 1 and crosses 40!
                    // Block 2: single pixel continues and crosses 40!
                    // Block 3: single pixel continues and crosses 40!
                    fall[0] = 0xFFFF_FFFF_0000_0000;
                    rise[0] = 0x0000_0000_FFFF_FFFF;
                    rise[1] = 0x0000_0000_0000_FFFF;
                    rise[2] = 1_u64 << 5;
                    rise[3] = 1_u64 << 7;
                    lum[0..32].fill(60 * unit); // +50 cd/m2 -> newly_strong (32 pixels from frame 1!)
                    origins[32..64].fill(30 * unit);
                    lum[32..64].fill(20 * unit); // weak new falling run
                    lum[64..80].fill(70 * unit); // newly_strong (16 pixels from frame 1)
                    lum[128 + 5] = 65 * unit; // single-pixel newly_strong
                    lum[192 + 7] = 75 * unit; // single-pixel newly_strong
                }
                3 => {
                    // Block 0: pixels 0..16 start strong new run (overwriting frame 1 -> tests strong_new undo!),
                    // pixels 32..64 continue weak run from frame 2 and cross 40 (multi-frame newly_strong!).
                    fall[0] = 0xFFFF_FFFF_0000_FFFF;
                    origins[0..16].fill(60 * unit);
                    lum[0..16].fill(0); // -60 cd/m2 (strong new!)
                    lum[32..64].fill(100 * unit); // |30 - 100| = 70 (newly_strong from frame 2!)
                }
                15 => {
                    // After pause (wf jumped from 1 to 10): weak paused runs start on blocks 0 & 1.
                    rise[0] = 0x00FF_00FF_00FF_00FF;
                    rise[1] = 0xFFFF_FFFF_0000_0000;
                    for p in 0..pixels {
                        origins[p] = 20 * unit;
                        lum[p] = 45 * unit; // +25 cd/m2 (weak, paused)
                    }
                }
                16 => {
                    // Continuations of paused runs cross 40 on blocks 0 & 1 (testing paused_mask in for_each_current_run_mask!).
                    rise[0] = 0x00FF_00FF_00FF_00FF;
                    rise[1] = 0xFFFF_FFFF_0000_0000;
                    lum.fill(90 * unit); // |20 - 90| = 70 (newly_strong, paused!)
                }
                17 => {
                    // Strong new runs overwrite prior paused strong runs on block 0.
                    fall[0] = 0x000F_000F_000F_000F;
                    for p in 0..pixels {
                        origins[p] = 90 * unit;
                        lum[p] = 10 * unit;
                    }
                }
                _ => {
                    // Quiet frames or mild weak transitions.
                    rise[2] = 0x0F0F_0000_0000_0000;
                    for p in 128..192 {
                        origins[p] = 50 * unit;
                        lum[p] = 60 * unit;
                    }
                }
            }

            let mut p_delta = [0_i32; 11];
            let mut c_delta = [0_i32; 11];
            for blk in 0..blocks {
                let is_det = ((detached[0] >> blk) & 1) != 0;
                let (ns, pn, _) = if is_det {
                    child_bs.record_block::<11>(
                        blk,
                        rise[blk],
                        fall[blk],
                        now,
                        prev_wf,
                        wf,
                        &mut c_delta,
                    )
                } else {
                    parent_bs.record_block::<11>(
                        blk,
                        rise[blk],
                        fall[blk],
                        now,
                        prev_wf,
                        wf,
                        &mut p_delta,
                    )
                };
                ns_words[blk] = ns;
                pn_words[blk] = pn;
            }
            parent_bs.cur_wf = wf;
            parent_bs.last_now = now;
            child_bs.cur_wf = wf;
            child_bs.last_now = now;
            prev_wf = wf;

            // Update ground truth.
            for blk in 0..blocks {
                let m = rise[blk] | fall[blk];
                for bit in 0..64 {
                    if ((m >> bit) & 1) == 0 {
                        continue;
                    }
                    let px = blk * 64 + bit;
                    let is_ns = ((ns_words[blk] >> bit) & 1) != 0;
                    let is_pn = ((pn_words[blk] >> bit) & 1) != 0;
                    let before_lum = if is_ns {
                        ref_run_start[px] = now;
                        ref_run_paused[px] = is_pn;
                        ref_before[px] = origins[px];
                        origins[px]
                    } else {
                        if ref_strong_frame[px] == ref_run_start[px] && ref_run_start[px] != 0 {
                            continue;
                        }
                        ref_before[px]
                    };
                    let darker = before_lum.min(lum[px]);
                    let brighter = before_lum.max(lum[px]);
                    if limit.is_exceeded(darker, brighter) {
                        ref_strong_frame[px] = ref_run_start[px];
                        ref_after_pause[px] = ref_run_paused[px];
                    }
                }
            }

            // Exercise HAS_UNDO=false on step 0 and HAS_UNDO=true on subsequent steps.
            if step == 0 {
                RunStrengths::record_tile_bs_simple::<false, false>(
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
                    &origins,
                    &lum,
                    now,
                    wf,
                    &child_bs,
                    Some((&parent_bs, &detached)),
                );
            } else {
                RunStrengths::record_tile_bs_simple::<true, false>(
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
                    &origins,
                    &lum,
                    now,
                    wf,
                    &child_bs,
                    Some((&parent_bs, &detached)),
                );
            }

            // Check live `strong_masks_live` immediately after each frame!
            for blk in 0..blocks {
                let (got_sm, got_swo) = tier_band.strong_masks_live(blk, !0_u64, !0_u64, wf);
                let mut exp_sm = 0_u64;
                let mut exp_swo = 0_u64;
                for bit in 0..64 {
                    let px = blk * 64 + bit;
                    if ref_strong_frame[px] >= wf {
                        exp_sm |= 1_u64 << bit;
                        if !ref_after_pause[px] {
                            exp_swo |= 1_u64 << bit;
                        }
                    }
                }
                assert_eq!(got_sm, exp_sm, "live sm mismatch at now={now} blk={blk}");
                assert_eq!(got_swo, exp_swo, "live swo mismatch at now={now} blk={blk}");
            }
            snapshots.push((now, wf, ref_strong_frame.clone(), ref_after_pause.clone()));
        }

        // Verify historical `strong_masks_at` against every saved frame snapshot via undo!
        for (target_f, target_wf, exp_sf, exp_ap) in &snapshots {
            for blk in 0..blocks {
                let (got_sm, got_swo) =
                    tier_band.strong_masks_at(blk, !0_u64, !0_u64, *target_f, *target_wf);
                let mut exp_sm = 0_u64;
                let mut exp_swo = 0_u64;
                for bit in 0..64 {
                    let px = blk * 64 + bit;
                    if exp_sf[px] >= *target_wf {
                        exp_sm |= 1_u64 << bit;
                        if !exp_ap[px] {
                            exp_swo |= 1_u64 << bit;
                        }
                    }
                }
                assert_eq!(
                    got_sm, exp_sm,
                    "historical sm mismatch at target_f={target_f} blk={blk}"
                );
                assert_eq!(
                    got_swo, exp_swo,
                    "historical swo mismatch at target_f={target_f} blk={blk}"
                );
            }
        }
    }

    /// Random runs over 260 frames, in tiles of one and two rows of a band, once with and once without what each
    /// batch keeps for a look back. Every word of the band must come out the same.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one loop over the ways to take a tile, with the pictures they need"
    )]
    fn a_tile_taken_with_vectors_leaves_the_band_that_its_blocks_leave_one_by_one() {
        fn compare<const HAS_UNDO: bool, const SAME_ORIGIN_RUN: bool>(
            measured: bool,
            blocks_a_row: usize,
        ) {
            let mut seed = 0x2545_F491_4F6C_DD1D_u64 ^ blocks_a_row as u64;
            let mut next = || {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed
            };
            let limit = StrengthLimit {
                change_cd_m2: 20,
                comparison: Comparison::MoreThan,
                bright_state_share: None,
            };
            let least = least_strong_change(limit);
            let blocks = 4 * blocks_a_row;
            let pixels = 64 * blocks;
            let mut counter = BitSlicedBand::new(pixels);
            let new = || (BitSlicedStrengthBand::new(blocks), vec![0_u32; pixels]);
            let (mut chosen, mut by_block) = (new(), new());
            let (mut grown, mut undone) = (0, 0);
            for now in 1..=260_u32 {
                let window_from = now.saturating_sub(24).max(1);
                if now % 8 == 1 {
                    counter.begin_batch_frames(now, now + 7, window_from);
                    for band in [&mut chosen.0, &mut by_block.0] {
                        band.begin_batch_frames(window_from, now + 7);
                    }
                }
                if now == 130 {
                    // The starts of the runs so far are not known, as after a tier had its other layout.
                    for band in [&mut chosen.0, &mut by_block.0] {
                        band.weak_starts.fill(WeakStarts::default());
                    }
                }
                for rows in [0..1, 1..3, 3..4] {
                    let first = rows.start * blocks_a_row;
                    let count = rows.len() * blocks_a_row;
                    let mut words = [(); 5].map(|()| vec![0_u64; count]);
                    let mut origins = vec![0; 64 * count];
                    let mut light = vec![0; 64 * count];
                    for (origin, light) in origins.iter_mut().zip(&mut light) {
                        // As many differences under the limit as over it, and some at it.
                        let random = next();
                        let low = u32::try_from(random >> 8 & 0xffff_ffff).unwrap();
                        *origin = u32::try_from(random >> 40).unwrap();
                        *light = match random % 7 {
                            0 => *origin + least,
                            1 => *origin + least - 1,
                            2 => origin.saturating_sub(least),
                            3 => 1 << 30,
                            _ => *origin + low % (2 * least),
                        };
                    }
                    for block in 0..count {
                        let sparse = (0..next() % 7).fold(u64::MAX, |bits, _| bits & next());
                        let way = next() | if next() % 3 == 0 { u64::MAX } else { 0 };
                        let (rise, fall) = if next() % 3 == 0 {
                            (0, 0)
                        } else {
                            (sparse & way, sparse & !way)
                        };
                        let from = now.saturating_sub(25).max(1);
                        let (new_starts, paused_starts, _) = counter.record_block::<11>(
                            first + block,
                            rise,
                            fall,
                            now,
                            from,
                            window_from,
                            &mut [0; 11],
                        );
                        let strong = (rise | fall) & next() & next();
                        for (words, word) in
                            words
                                .iter_mut()
                                .zip([rise, fall, new_starts, paused_starts, strong])
                        {
                            words[block] = word;
                        }
                    }
                    let [rise, fall, new_starts, paused_starts, strong] = &words;
                    let with_any = (count <= 64 && now % 2 == 0).then(|| {
                        (0..count)
                            .filter(|&block| rise[block] | fall[block] != 0)
                            .fold(0, |blocks, block| blocks | 1 << block)
                    });
                    for (at, (band, before)) in [&mut chosen, &mut by_block].into_iter().enumerate()
                    {
                        let take = [
                            RunStrengths::record_tile_bs_simple::<HAS_UNDO, SAME_ORIGIN_RUN>,
                            RunStrengths::record_tile_by_block::<HAS_UNDO, SAME_ORIGIN_RUN>,
                        ][at];
                        let before = if SAME_ORIGIN_RUN {
                            &mut [][..]
                        } else {
                            &mut before[64 * first..][..64 * count]
                        };
                        take(
                            limit,
                            band,
                            before,
                            first,
                            rise,
                            fall,
                            with_any,
                            new_starts,
                            paused_starts,
                            measured.then_some(strong),
                            &origins,
                            &light,
                            now,
                            window_from,
                            &counter,
                            None,
                        );
                    }
                }
                let case = (HAS_UNDO, SAME_ORIGIN_RUN, measured, blocks_a_row, now);
                assert!(chosen == by_block, "{case:?}");
                undone += chosen.0.undo.entries.len();
                grown += usize::from(chosen.0.blocks.iter().any(|block| block.run_strong != 0));
            }
            assert!(grown > 200, "{grown}");
            assert_eq!(undone > 200, HAS_UNDO, "{undone}");
        }

        for blocks_a_row in [1, 5, 30, 33] {
            for measured in [false, true] {
                compare::<false, false>(measured, blocks_a_row);
                compare::<true, false>(measured, blocks_a_row);
            }
            compare::<false, true>(true, blocks_a_row);
            compare::<true, true>(true, blocks_a_row);
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test proving Wave 150 #3B SAME_ORIGIN_RUN matches full before_band"
    )]
    fn wave150_nhk_ae_same_origin_run_3b_matches_full_before_band() {
        let unit = crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: crate::rule_set::Comparison::MoreThan,
            bright_state_share: None,
        };
        let thresh_u32 = 40 * unit + 1;
        let blocks = 4_usize;
        let pixels = blocks * 64;
        let mut bs_counter = BitSlicedBand::new(pixels);
        let mut ref_band = BitSlicedStrengthBand::new(blocks);
        let mut fast_band = BitSlicedStrengthBand::new(blocks);
        let mut before_ref = vec![0_u32; pixels];

        // Track AdjacentExtrema-style constant-origin runs per pixel:
        // origin only changes on direction reversal (ns == 1 and direction flips).
        let mut dir_rising = vec![false; pixels];
        let mut has_dir = vec![false; pixels];
        let mut cur_origin = vec![20 * unit; pixels];
        let mut cur_lum = vec![20 * unit; pixels];

        let frames: &[(FrameNumber, FrameNumber)] = &[
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1),
            (5, 1),
            (6, 1),
            (7, 1),
            (18, 12), // pause gap!
            (19, 12),
            (20, 12),
            (21, 13),
            (22, 14),
        ];
        bs_counter.begin_batch_frames(1, 22, 1);
        ref_band.begin_batch_frames(1, 22);
        fast_band.begin_batch_frames(1, 22);

        let mut prev_wf = 1_u32;
        let mut seed = 0x3B_150_u32;
        let mut snapshots: Vec<(FrameNumber, FrameNumber)> = Vec::new();
        for (step, &(now, wf)) in frames.iter().enumerate() {
            let mut rise = [0_u64; 4];
            let mut fall = [0_u64; 4];
            let mut strong_bits = [0_u64; 4];
            let mut origins = vec![0_u32; pixels];
            let mut lum = vec![0_u32; pixels];

            // Frame 4 has no strong change at all, so it only clears `run_strong`.
            for px in 0..pixels {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let [a, b, _, _] = seed.to_le_bytes();
                let blk = px >> 6;
                let bit = 1_u64 << (px & 63);
                if now == 4 && blk >= 2 {
                    continue;
                }
                if a.is_multiple_of(4) {
                    continue;
                }
                let want_rise = if now == 4 {
                    !dir_rising[px]
                } else if !has_dir[px] {
                    (b & 1) != 0
                } else if b.is_multiple_of(4) {
                    !dir_rising[px]
                } else {
                    dir_rising[px]
                };
                if !has_dir[px] || want_rise != dir_rising[px] {
                    // Reversal -> new origin is previous extreme `cur_lum[px]`.
                    cur_origin[px] = cur_lum[px];
                    dir_rising[px] = want_rise;
                    has_dir[px] = true;
                }
                let delta_cd = if now == 4 {
                    25_u32 // weak
                } else if b.is_multiple_of(8) {
                    55_u32 // strong immediately
                } else {
                    22_u32 // gradual step: weak on 1st frame, crosses 40 on continuation!
                };
                let next_lum = if want_rise {
                    cur_lum[px].saturating_add(delta_cd * unit).min(300 * unit)
                } else {
                    cur_lum[px].saturating_sub(delta_cd * unit)
                };
                if next_lum.abs_diff(cur_origin[px]) < 20 * unit {
                    continue;
                }
                cur_lum[px] = next_lum;
                origins[px] = cur_origin[px];
                lum[px] = next_lum;
                if want_rise {
                    rise[blk] |= bit;
                } else {
                    fall[blk] |= bit;
                }
                if next_lum.abs_diff(cur_origin[px]) >= thresh_u32 {
                    strong_bits[blk] |= bit;
                }
            }
            let mut ns_words = [0_u64; 4];
            let mut pn_words = [0_u64; 4];
            let mut delta = [0_i32; 11];
            for blk in 0..blocks {
                let (ns, pn, _) = bs_counter
                    .record_block::<11>(blk, rise[blk], fall[blk], now, prev_wf, wf, &mut delta);
                ns_words[blk] = ns;
                pn_words[blk] = pn;
            }
            bs_counter.cur_wf = wf;
            bs_counter.last_now = now;
            prev_wf = wf;

            if step == 0 {
                RunStrengths::record_tile_bs_simple::<false, false>(
                    limit,
                    &mut ref_band,
                    &mut before_ref,
                    0,
                    &rise,
                    &fall,
                    None,
                    &ns_words,
                    &pn_words,
                    Some(&strong_bits),
                    &origins,
                    &lum,
                    now,
                    wf,
                    &bs_counter,
                    None,
                );
                RunStrengths::record_tile_bs_simple::<false, true>(
                    limit,
                    &mut fast_band,
                    &mut [],
                    0,
                    &rise,
                    &fall,
                    None,
                    &ns_words,
                    &pn_words,
                    Some(&strong_bits),
                    &[],
                    &[],
                    now,
                    wf,
                    &bs_counter,
                    None,
                );
            } else {
                RunStrengths::record_tile_bs_simple::<true, false>(
                    limit,
                    &mut ref_band,
                    &mut before_ref,
                    0,
                    &rise,
                    &fall,
                    None,
                    &ns_words,
                    &pn_words,
                    Some(&strong_bits),
                    &origins,
                    &lum,
                    now,
                    wf,
                    &bs_counter,
                    None,
                );
                RunStrengths::record_tile_bs_simple::<true, true>(
                    limit,
                    &mut fast_band,
                    &mut [],
                    0,
                    &rise,
                    &fall,
                    None,
                    &ns_words,
                    &pn_words,
                    Some(&strong_bits),
                    &[],
                    &[],
                    now,
                    wf,
                    &bs_counter,
                    None,
                );
            }

            assert_eq!(
                fast_band.blocks, ref_band.blocks,
                "blocks mismatch at now={now}"
            );
            assert_eq!(
                fast_band.band_newest_strong, ref_band.band_newest_strong,
                "band_newest_strong mismatch at now={now}"
            );
            assert_eq!(
                fast_band.run_strong_nz, ref_band.run_strong_nz,
                "run_strong_nz mismatch at now={now}"
            );
            for blk in 0..blocks {
                assert_eq!(
                    fast_band.strong_masks_live(blk, !0_u64, !0_u64, wf),
                    ref_band.strong_masks_live(blk, !0_u64, !0_u64, wf),
                    "live strong masks mismatch at now={now} blk={blk}"
                );
            }
            snapshots.push((now, wf));
        }

        for &(target_f, target_wf) in &snapshots {
            for blk in 0..blocks {
                assert_eq!(
                    fast_band.strong_masks_at(blk, !0_u64, !0_u64, target_f, target_wf),
                    ref_band.strong_masks_at(blk, !0_u64, !0_u64, target_f, target_wf),
                    "historical strong masks mismatch at target_f={target_f} blk={blk}"
                );
            }
        }
    }

    /// A tier whose strengths are kept as bits holds no plane of them, and going to the bits and
    /// back keeps every pixel's newest strong run, in every band.
    #[test]
    fn a_tier_holds_its_strengths_in_one_layout_at_a_time() {
        const BANDS: usize = 3;
        const PIXELS: usize = 256 * BANDS;
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        };
        let bands = Bands::new(256 / crate::bands::BAND_ROWS);
        for same_origin_run in [false, true] {
            let mut strengths = RunStrengths::new(PIXELS, limit);
            // Runs of frames 10 to 40, every third after a pause, and pixels without one.
            for (pixel, slot) in strengths.strong.iter_mut().enumerate() {
                if pixel % 5 != 0 {
                    let frame = 10 + u32::try_from(pixel % 31).expect("a small number");
                    *slot = StrengthSlot((frame << 1) | u32::from(pixel % 3 == 0));
                }
            }
            let before = strengths.strong.clone();
            for _ in 0..2 {
                strengths.split_all6_bands_mut(&bands, 5, true, same_origin_run);
                assert!(strengths.is_bs_active());
                assert_eq!(
                    strengths.strong.capacity(),
                    0,
                    "the bits hold the strengths"
                );
                // The next batch finds the tier in this layout.
                let (_, split) = strengths.split_all6_bands_mut(&bands, 5, true, same_origin_run);
                assert_eq!(split.len(), BANDS);
                for band in &split {
                    assert!(matches!(band, All6TierBand::BitSliced(..)));
                }

                strengths.ensure_dense_synced();
                assert_eq!(strengths.strong, before);
            }
        }
    }

    #[test]
    fn run_strengths_release_pass1_buffers_frees_vectors() {
        let limit = StrengthLimit {
            change_cd_m2: 40,
            comparison: crate::rule_set::Comparison::MoreThan,
            bright_state_share: None,
        };
        let mut strengths = super::RunStrengths::new(256, limit);
        assert_eq!(strengths.strong.len(), 256);
        assert_eq!(strengths.before.len(), 256);
        assert_ne!(strengths.run_strong.len(), 0);

        strengths.release_pass1_buffers();
        assert_eq!(strengths.strong.capacity(), 0);
        assert_eq!(strengths.before.capacity(), 0);
        assert_eq!(strengths.run_strong.capacity(), 0);
        assert_eq!(strengths.bs_bands.capacity(), 0);
        assert!(!strengths.bs_active);
    }
}
