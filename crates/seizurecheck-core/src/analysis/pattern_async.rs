//! Frame-parallel worker pool for stateless spatial pattern-bound pre-scans.
//!
//! Pre-scan jobs execute single-threaded per frame (`Bands::new(width)`) as dynamic
//! tasks on the shared [`Bands`] pool (capped to `max_concurrent` concurrent pattern
//! tasks so flash analysis always keeps the remaining cores, while light-pattern scenes
//! automatically lend unused pattern cores back to flash bands). Completed pre-scans are
//! reordered by frame number and applied sequentially on the analyzer thread so pattern
//! state and verdicts stay bit-exact.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering},
    mpsc,
};

use super::replay::Restart;
use crate::bands::{BAND_ROWS, Bands};
use crate::frame::Timestamp;
use crate::pattern::{
    Band, BoundPlane, GroupSkipMasks, PreScanScratch, PreScanned, ScanStep, StageCleanGroups,
    pre_scan_bound_pair, pre_scan_bound_single, short_planes,
};
use crate::photometry::DualPhotoTables;
use crate::rule_set::{AreaLimit, CriticalDifference};

/// Compact bitset storing up to 256 bits inline (`[u64; 4]`, zero heap allocations for
/// resolutions up to 1080p where `rows=68, cols=120, diag=188`), falling back to a heap
/// `Vec<u64>` only when `len > 256` (e.g. 4K/8K).
#[derive(Clone, Debug)]
pub(super) enum InlineBitset {
    Inline { len: usize, words: [u64; 4] },
    Heap { len: usize, words: Vec<u64> },
}

impl InlineBitset {
    pub(super) fn new(len: usize) -> Self {
        if len <= 256 {
            Self::Inline {
                len,
                words: [0_u64; 4],
            }
        } else {
            Self::Heap {
                len,
                words: vec![0_u64; len.div_ceil(64)],
            }
        }
    }

    #[inline]
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Inline { len, .. } | Self::Heap { len, .. } => *len,
        }
    }

    #[inline]
    pub(super) fn set(&mut self, index: usize) {
        debug_assert!(index < self.len());
        let w = index / 64;
        let b = 1_u64 << (index % 64);
        match self {
            Self::Inline { words, .. } => words[w] |= b,
            Self::Heap { words, .. } => words[w] |= b,
        }
    }

    #[inline]
    pub(super) fn get(&self, index: usize) -> bool {
        debug_assert!(index < self.len());
        let w = index / 64;
        let b = 1_u64 << (index % 64);
        match self {
            Self::Inline { words, .. } => (words[w] & b) != 0,
            Self::Heap { words, .. } => (words[w] & b) != 0,
        }
    }

    #[inline]
    fn words(&self) -> &[u64] {
        match self {
            Self::Inline { words, .. } => words,
            Self::Heap { words, .. } => words,
        }
    }

    #[inline]
    fn write_bools(&self, dst: &mut Vec<bool>) {
        let len = self.len();
        dst.clear();
        dst.resize(len, false);
        for (wi, &word) in self.words().iter().enumerate() {
            let base = wi * 64;
            if base >= len {
                break;
            }
            let mut m = word;
            while m != 0 {
                let bit = m.trailing_zeros() as usize;
                m &= m - 1;
                let idx = base + bit;
                if idx < len {
                    dst[idx] = true;
                }
            }
        }
    }

    #[inline]
    fn mark_zero_spx(&self, dst: &mut [Option<u32>]) {
        let len = self.len().min(dst.len());
        for (wi, &word) in self.words().iter().enumerate() {
            let base = wi * 64;
            if base >= len {
                break;
            }
            let mut m = word;
            while m != 0 {
                let bit = m.trailing_zeros() as usize;
                m &= m - 1;
                let idx = base + bit;
                if idx < len {
                    dst[idx] = Some(0);
                }
            }
        }
    }
}

/// Zero-allocation (for `<= 256` groups) representation of [`GroupSkipMasks`] passed from the
/// analyzer thread to pattern worker threads and materialized into reusable [`WorkerScratch`]
/// buffers right before scanning.
#[derive(Clone, Debug)]
pub(super) struct CompactSkipMasks {
    full: [InlineBitset; 4],
    sampled: [InlineBitset; 4],
    stage_sampled: [Option<[InlineBitset; 4]>; 2],
    cached_spx: Vec<(u8, u8, u32, u32)>,
    no_row_plateau: InlineBitset,
}

impl CompactSkipMasks {
    pub(super) fn materialize_into(&self, dst: &mut GroupSkipMasks) {
        for d in 0..4 {
            self.full[d].write_bools(&mut dst.full[d]);
            self.sampled[d].write_bools(&mut dst.sampled[d]);
        }
        self.no_row_plateau.write_bools(&mut dst.no_row_plateau);
        let stage_count = usize::from(self.stage_sampled[0].is_some())
            + usize::from(self.stage_sampled[1].is_some());
        if dst.sampled_spx.len() < stage_count {
            dst.sampled_spx.resize_with(stage_count, || {
                [Vec::new(), Vec::new(), Vec::new(), Vec::new()]
            });
        } else {
            dst.sampled_spx.truncate(stage_count);
        }
        for (stage_idx, stage_slot) in self.stage_sampled.iter().enumerate().take(stage_count) {
            let bits_by_dir = stage_slot.as_ref().expect("stage present");
            for (bits, vec) in bits_by_dir.iter().zip(&mut dst.sampled_spx[stage_idx]) {
                let len = bits.len();
                vec.clear();
                vec.resize(len, None);
                bits.mark_zero_spx(vec);
            }
        }
        for &(stage, dir, gi, val) in &self.cached_spx {
            dst.sampled_spx[usize::from(stage)][usize::from(dir)][gi as usize] = Some(val);
        }
    }
}

fn empty_skip_masks() -> GroupSkipMasks {
    GroupSkipMasks {
        full: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        sampled: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        sampled_spx: Vec::new(),
        no_row_plateau: Vec::new(),
    }
}

/// Tracks per-line-group last-changed and last-clean frame numbers across frames so unchanged
/// 16×16 blocks proven clean on an earlier frame can skip spatial pattern scanning safely.
#[derive(Debug)]
pub(super) struct TemporalPatternTracker {
    width: usize,
    height: usize,
    block_cols: usize,
    block_rows: usize,
    enabled: bool,
    group_counts: [usize; 4],
    last_group_changed: [Vec<u32>; 4],
    right_diag_dirty: Vec<u64>,
    left_diag_dirty: Vec<u64>,
    last_clean_full: Vec<[Vec<u32>; 4]>,
    last_clean_sampled: Vec<[Vec<u32>; 4]>,
    last_sampled_spx_frame: Vec<[Vec<u32>; 4]>,
    last_sampled_spx_val: Vec<[Vec<u32>; 4]>,
    last_no_row_plateau: Vec<Vec<u32>>,
    /// Newest frame where every group in all 4 directions was marked changed.
    all_groups_changed_frame: u32,
    /// Per-stage highest frame ever recorded in `record_clean`.
    max_clean_frame: Vec<u32>,
}

impl TemporalPatternTracker {
    pub(super) fn new(width: usize, height: usize) -> Self {
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let enabled = width >= BAND_ROWS && height >= BAND_ROWS && block_cols <= 256;
        let group_counts = StageCleanGroups::group_counts(width, height);
        let last_group_changed = if enabled {
            [
                vec![0_u32; group_counts[0]],
                vec![0_u32; group_counts[1]],
                vec![0_u32; group_counts[2]],
                vec![0_u32; group_counts[3]],
            ]
        } else {
            [Vec::new(), Vec::new(), Vec::new(), Vec::new()]
        };
        let right_diag_dirty = if enabled {
            vec![0_u64; group_counts[2].div_ceil(64)]
        } else {
            Vec::new()
        };
        let left_diag_dirty = if enabled {
            vec![0_u64; group_counts[3].div_ceil(64)]
        } else {
            Vec::new()
        };
        Self {
            width,
            height,
            block_cols,
            block_rows,
            enabled,
            group_counts,
            last_group_changed,
            right_diag_dirty,
            left_diag_dirty,
            last_clean_full: Vec::new(),
            last_clean_sampled: Vec::new(),
            last_sampled_spx_frame: Vec::new(),
            last_sampled_spx_val: Vec::new(),
            last_no_row_plateau: Vec::new(),
            all_groups_changed_frame: 0,
            max_clean_frame: Vec::new(),
        }
    }

    fn ensure_stages(&mut self, count: usize) {
        if !self.enabled || self.last_clean_full.len() >= count {
            return;
        }
        let c = self.group_counts;
        while self.last_clean_full.len() < count {
            self.last_clean_full.push([
                vec![0_u32; c[0]],
                vec![0_u32; c[1]],
                vec![0_u32; c[2]],
                vec![0_u32; c[3]],
            ]);
            self.last_clean_sampled.push([
                vec![0_u32; c[0]],
                vec![0_u32; c[1]],
                vec![0_u32; c[2]],
                vec![0_u32; c[3]],
            ]);
            self.last_sampled_spx_frame.push([
                vec![0_u32; c[0]],
                vec![0_u32; c[1]],
                vec![0_u32; c[2]],
                vec![0_u32; c[3]],
            ]);
            self.last_sampled_spx_val.push([
                vec![0_u32; c[0]],
                vec![0_u32; c[1]],
                vec![0_u32; c[2]],
                vec![0_u32; c[3]],
            ]);
            self.last_no_row_plateau.push(vec![0_u32; c[0]]);
            self.max_clean_frame.push(0);
        }
    }

    #[expect(
        clippy::similar_names,
        clippy::too_many_lines,
        reason = "coordinate bounds (w_end/h_end, dl0/dl1, dr0/dr1) follow diagonal group geometry"
    )]
    pub(super) fn advance_block_changed(
        &mut self,
        frame: u32,
        block_changed: &[[u64; 4]],
        all_same_code: bool,
    ) {
        #[inline]
        fn or_shifted_left(dst: &mut [u64], src: &[u64; 4], shift: usize) {
            let word_shift = shift / 64;
            let bit_shift = shift % 64;
            let dst_len = dst.len();
            if bit_shift == 0 {
                for (i, &w) in src.iter().enumerate() {
                    if w != 0 && i + word_shift < dst_len {
                        dst[i + word_shift] |= w;
                    }
                }
            } else {
                let rshift = 64 - bit_shift;
                for (i, &w) in src.iter().enumerate() {
                    if w == 0 {
                        continue;
                    }
                    let idx = i + word_shift;
                    if idx < dst_len {
                        dst[idx] |= w << bit_shift;
                    }
                    if idx + 1 < dst_len {
                        dst[idx + 1] |= w >> rshift;
                    }
                }
            }
        }

        #[inline]
        fn shr_256(src: [u64; 4], shift: usize) -> [u64; 4] {
            if shift >= 256 {
                return [0; 4];
            }
            let word_shift = shift / 64;
            let bit_shift = shift % 64;
            let mut out = [0_u64; 4];
            if bit_shift == 0 {
                out[..(4 - word_shift)].copy_from_slice(&src[word_shift..4]);
            } else {
                let lshift = 64 - bit_shift;
                for i in 0..(4 - word_shift) {
                    let lo = src[i + word_shift] >> bit_shift;
                    let hi = if i + word_shift + 1 < 4 {
                        src[i + word_shift + 1] << lshift
                    } else {
                        0
                    };
                    out[i] = lo | hi;
                }
            }
            out
        }

        #[inline]
        fn set_bit(dst: &mut [u64], bit: usize) {
            let w = bit / 64;
            if w < dst.len() {
                dst[w] |= 1_u64 << (bit % 64);
            }
        }

        #[inline]
        fn stamp_bitset(dst: &mut [u32], bits: &[u64], frame: u32) -> usize {
            let mut count = 0_usize;
            let limit = dst.len();
            for (wi, &word) in bits.iter().enumerate() {
                let mut m = word;
                let base = wi * 64;
                while m != 0 {
                    let bit = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let gi = base + bit;
                    if gi >= limit {
                        break;
                    }
                    dst[gi] = frame;
                    count += 1;
                }
            }
            count
        }

        if !self.enabled || all_same_code {
            return;
        }
        let w_end = self.width - 1;
        let h_end = self.height - 1;
        let w_q = w_end / BAND_ROWS;
        let w_r = w_end % BAND_ROWS;
        let last_bx = self.block_cols - 1;
        let last_rx = w_end - last_bx * BAND_ROWS;
        let has_partial_last_col = last_rx < BAND_ROWS - 1;

        // Valid-column mask covering `0..self.block_cols` (`block_cols <= 256`).
        let mut valid_col_mask = [0_u64; 4];
        for (wi, slot) in valid_col_mask.iter_mut().enumerate() {
            let start = wi * 64;
            if start < self.block_cols {
                let rem = self.block_cols - start;
                *slot = if rem >= 64 {
                    u64::MAX
                } else {
                    (1_u64 << rem) - 1
                };
            }
        }
        let mut interior_col_mask = valid_col_mask;
        if has_partial_last_col {
            interior_col_mask[last_bx / 64] &= !(1_u64 << (last_bx % 64));
        }

        let mut col_dirty = [0_u64; 4];
        self.right_diag_dirty.fill(0);
        self.left_diag_dirty.fill(0);
        let dr_dirty = self.right_diag_dirty.as_mut_slice();
        let dl_dirty = self.left_diag_dirty.as_mut_slice();
        let mut rows_changed = 0_usize;

        for (by, words) in block_changed.iter().enumerate().take(self.block_rows) {
            let row_bits = [
                words[0] & valid_col_mask[0],
                words[1] & valid_col_mask[1],
                words[2] & valid_col_mask[2],
                words[3] & valid_col_mask[3],
            ];
            if (row_bits[0] | row_bits[1] | row_bits[2] | row_bits[3]) == 0 {
                continue;
            }
            // Direction 0 (rows): exact 1:1 with `by`.
            self.last_group_changed[0][by] = frame;
            rows_changed += 1;

            // Direction 1 (cols): accumulate across rows.
            for wi in 0..4 {
                col_dirty[wi] |= row_bits[wi];
            }

            let y0 = by * BAND_ROWS;
            let y1 = (y0 + BAND_ROWS - 1).min(h_end);
            let ry = y1 - y0;

            // Direction 3 (dl: x + y): interior columns have `rx == 15`.
            let interior = [
                row_bits[0] & interior_col_mask[0],
                row_bits[1] & interior_col_mask[1],
                row_bits[2] & interior_col_mask[2],
                row_bits[3] & interior_col_mask[3],
            ];
            or_shifted_left(dl_dirty, &interior, by);
            if ry >= 1 {
                or_shifted_left(dl_dirty, &interior, by + 1);
            }
            if has_partial_last_col && ((row_bits[last_bx / 64] >> (last_bx % 64)) & 1) != 0 {
                let dl0 = last_bx + by;
                let dl1 = dl0 + usize::from(last_rx + ry >= BAND_ROWS);
                for gi in dl0..=dl1 {
                    set_bit(dl_dirty, gi);
                }
            }

            // Direction 2 (dr), first half (`x1 >= y0`, i.e. `bx >= by`):
            // `dr1 = bx - by`, `dr0 = if ry == 0 { bx - by } else { (bx - by).saturating_sub(1) }`.
            let ge = shr_256(row_bits, by);
            or_shifted_left(dr_dirty, &ge, 0);
            if ry > 0 {
                let ge_m1 = shr_256(ge, 1);
                or_shifted_left(dr_dirty, &ge_m1, 0);
            }

            // Direction 2 (dr), second half (`y1 > x0`):
            // Reverse the 256-bit row so bit `bx` moves to `255 - bx`, then shift right by `255 - by`
            // so bit `bx <= by` lands at `d = by - bx`.
            if by < 256 {
                let rev = [
                    row_bits[3].reverse_bits(),
                    row_bits[2].reverse_bits(),
                    row_bits[1].reverse_bits(),
                    row_bits[0].reverse_bits(),
                ];
                let mut rev_d = shr_256(rev, 255 - by);
                // Handle `d == 0` (`bx == by`), active iff `ry > 0`.
                if (rev_d[0] & 1) != 0 {
                    rev_d[0] &= !1;
                    if ry > 0 {
                        let dr0 = (w_end + 1) / BAND_ROWS;
                        let dr1 = (w_end + ry) / BAND_ROWS;
                        for gi in dr0..=dr1 {
                            set_bit(dr_dirty, gi);
                        }
                    }
                }
                // Handle partial last column if `last_bx < by` (`d = by - last_bx >= 1`).
                if has_partial_last_col && last_bx < by {
                    let d = by - last_bx;
                    let w = d / 64;
                    let b = d % 64;
                    if w < 4 && ((rev_d[w] >> b) & 1) != 0 {
                        rev_d[w] &= !(1_u64 << b);
                        let x0 = last_bx * BAND_ROWS;
                        let x1 = x0 + last_rx;
                        let dr0 = (w_end + y0.saturating_sub(x1).max(1)) / BAND_ROWS;
                        let dr1 = (w_end + (y1 - x0)) / BAND_ROWS;
                        for gi in dr0..=dr1 {
                            set_bit(dr_dirty, gi);
                        }
                    }
                }
                if (rev_d[0] | rev_d[1] | rev_d[2] | rev_d[3]) != 0 {
                    if w_r < BAND_ROWS - 1 {
                        let rev_dm1 = shr_256(rev_d, 1);
                        or_shifted_left(dr_dirty, &rev_dm1, w_q);
                    }
                    or_shifted_left(dr_dirty, &rev_d, w_q);
                    if w_r + ry >= BAND_ROWS {
                        or_shifted_left(dr_dirty, &rev_d, w_q + 1);
                    }
                }
            } else {
                // Fallback for unusually tall frames (`block_rows > 256`).
                for (wi, &word) in row_bits.iter().enumerate() {
                    let mut m = word;
                    while m != 0 {
                        let bit = m.trailing_zeros() as usize;
                        m &= m - 1;
                        let bx = wi * 64 + bit;
                        let x0 = bx * BAND_ROWS;
                        let x1 = (x0 + BAND_ROWS - 1).min(w_end);
                        if y1 > x0 {
                            let dr0 = (w_end + y0.saturating_sub(x1).max(1)) / BAND_ROWS;
                            let dr1 = (w_end + (y1 - x0)) / BAND_ROWS;
                            for gi in dr0..=dr1 {
                                set_bit(dr_dirty, gi);
                            }
                        }
                    }
                }
            }
        }

        let cols_changed = stamp_bitset(&mut self.last_group_changed[1], &col_dirty, frame);
        let dr_changed = stamp_bitset(&mut self.last_group_changed[2], dr_dirty, frame);
        let dl_changed = stamp_bitset(&mut self.last_group_changed[3], dl_dirty, frame);
        if rows_changed == self.group_counts[0]
            && cols_changed == self.group_counts[1]
            && dr_changed == self.group_counts[2]
            && dl_changed == self.group_counts[3]
            && frame > self.all_groups_changed_frame
        {
            self.all_groups_changed_frame = frame;
        }
    }

    pub(super) fn mark_all_changed_unless_repeat(&mut self, frame: u32, all_repeated: bool) {
        if !self.enabled || all_repeated {
            return;
        }
        for dir in &mut self.last_group_changed {
            dir.fill(frame);
        }
        if frame > self.all_groups_changed_frame {
            self.all_groups_changed_frame = frame;
        }
    }

    pub(super) fn skip_masks_single(&self, stage_idx: usize) -> Option<CompactSkipMasks> {
        if !self.enabled
            || stage_idx >= self.last_clean_full.len()
            || self.max_clean_frame[stage_idx] == 0
            || self.all_groups_changed_frame > self.max_clean_frame[stage_idx]
        {
            return None;
        }
        // Zero-allocation fast-reject before constructing any skip bitsets.
        let mut any = false;
        'scan: for d in 0..4 {
            let n = self.group_counts[d];
            let changed = &self.last_group_changed[d];
            let cf = &self.last_clean_full[stage_idx][d];
            let cs = &self.last_clean_sampled[stage_idx][d];
            let sf = &self.last_sampled_spx_frame[stage_idx][d];
            for gi in 0..n {
                let lc = changed[gi];
                if (cf[gi] > 0 && lc <= cf[gi])
                    || (cs[gi] > 0 && lc <= cs[gi])
                    || (sf[gi] > 0 && lc <= sf[gi])
                {
                    any = true;
                    break 'scan;
                }
            }
        }
        if !any {
            let changed_r = &self.last_group_changed[0];
            let nrp = &self.last_no_row_plateau[stage_idx];
            for gi in 0..self.group_counts[0] {
                if nrp[gi] > 0 && changed_r[gi] <= nrp[gi] {
                    any = true;
                    break;
                }
            }
            if !any {
                return None;
            }
        }
        let c = self.group_counts;
        let mut full = [
            InlineBitset::new(c[0]),
            InlineBitset::new(c[1]),
            InlineBitset::new(c[2]),
            InlineBitset::new(c[3]),
        ];
        let mut sampled = [
            InlineBitset::new(c[0]),
            InlineBitset::new(c[1]),
            InlineBitset::new(c[2]),
            InlineBitset::new(c[3]),
        ];
        let mut cached_spx = Vec::new();
        for d in 0..4 {
            let n = c[d];
            let changed = &self.last_group_changed[d];
            let cf = &self.last_clean_full[stage_idx][d];
            let cs = &self.last_clean_sampled[stage_idx][d];
            let sf = &self.last_sampled_spx_frame[stage_idx][d];
            let sv = &self.last_sampled_spx_val[stage_idx][d];
            #[expect(
                clippy::cast_possible_truncation,
                reason = "d is in 0..4 and group count fits u32"
            )]
            let dir_u8 = d as u8;
            for gi in 0..n {
                let lc = changed[gi];
                let ok_f = cf[gi] > 0 && lc <= cf[gi];
                let ok_s = ok_f || (cs[gi] > 0 && lc <= cs[gi]);
                if ok_f {
                    full[d].set(gi);
                }
                if ok_s {
                    sampled[d].set(gi);
                } else if sf[gi] > 0 && lc <= sf[gi] {
                    cached_spx.push((
                        0_u8,
                        dir_u8,
                        u32::try_from(gi).expect("gi fits u32"),
                        sv[gi],
                    ));
                }
            }
        }
        let n_rows = c[0];
        let mut no_row_plateau = InlineBitset::new(n_rows);
        let changed_r = &self.last_group_changed[0];
        let nrp = &self.last_no_row_plateau[stage_idx];
        for gi in 0..n_rows {
            if full[0].get(gi) || (nrp[gi] > 0 && changed_r[gi] <= nrp[gi]) {
                no_row_plateau.set(gi);
            }
        }
        let stage_sampled_0 = sampled.clone();
        Some(CompactSkipMasks {
            full,
            sampled,
            stage_sampled: [Some(stage_sampled_0), None],
            cached_spx,
            no_row_plateau,
        })
    }

    #[expect(
        clippy::similar_names,
        clippy::too_many_lines,
        reason = "pair stage clean/sampled/spx slices follow parallel a/b naming"
    )]
    pub(super) fn skip_masks_pair(&self, a: usize, b: usize) -> Option<CompactSkipMasks> {
        if !self.enabled || a >= self.last_clean_full.len() || b >= self.last_clean_full.len() {
            return None;
        }
        let max_ab = self.max_clean_frame[a].min(self.max_clean_frame[b]);
        if max_ab == 0 || self.all_groups_changed_frame > max_ab {
            return None;
        }
        // Zero-allocation fast-reject before constructing any skip bitsets.
        let mut any = false;
        'scan: for d in 0..4 {
            let n = self.group_counts[d];
            let changed = &self.last_group_changed[d];
            let cfa = &self.last_clean_full[a][d];
            let cfb = &self.last_clean_full[b][d];
            let csa = &self.last_clean_sampled[a][d];
            let csb = &self.last_clean_sampled[b][d];
            let sfa = &self.last_sampled_spx_frame[a][d];
            let sfb = &self.last_sampled_spx_frame[b][d];
            for gi in 0..n {
                let lc = changed[gi];
                let ok_a = (cfa[gi] > 0 && lc <= cfa[gi])
                    || (csa[gi] > 0 && lc <= csa[gi])
                    || (sfa[gi] > 0 && lc <= sfa[gi]);
                if !ok_a {
                    continue;
                }
                let ok_b = (cfb[gi] > 0 && lc <= cfb[gi])
                    || (csb[gi] > 0 && lc <= csb[gi])
                    || (sfb[gi] > 0 && lc <= sfb[gi]);
                if ok_b {
                    any = true;
                    break 'scan;
                }
            }
        }
        if !any {
            let changed_r = &self.last_group_changed[0];
            let cfa = &self.last_clean_full[a][0];
            let cfb = &self.last_clean_full[b][0];
            let nrpa = &self.last_no_row_plateau[a];
            let nrpb = &self.last_no_row_plateau[b];
            for gi in 0..self.group_counts[0] {
                let lc = changed_r[gi];
                let ok_f = (cfa[gi] > 0 && lc <= cfa[gi]) && (cfb[gi] > 0 && lc <= cfb[gi]);
                let oka = ok_f || (nrpa[gi] > 0 && lc <= nrpa[gi]);
                let okb = ok_f || (nrpb[gi] > 0 && lc <= nrpb[gi]);
                if oka && okb {
                    any = true;
                    break;
                }
            }
            if !any {
                return None;
            }
        }
        let c = self.group_counts;
        let mut full = [
            InlineBitset::new(c[0]),
            InlineBitset::new(c[1]),
            InlineBitset::new(c[2]),
            InlineBitset::new(c[3]),
        ];
        let mut sampled = [
            InlineBitset::new(c[0]),
            InlineBitset::new(c[1]),
            InlineBitset::new(c[2]),
            InlineBitset::new(c[3]),
        ];
        let mut sampled_a = [
            InlineBitset::new(c[0]),
            InlineBitset::new(c[1]),
            InlineBitset::new(c[2]),
            InlineBitset::new(c[3]),
        ];
        let mut sampled_b = [
            InlineBitset::new(c[0]),
            InlineBitset::new(c[1]),
            InlineBitset::new(c[2]),
            InlineBitset::new(c[3]),
        ];
        let mut cached_spx = Vec::new();
        for d in 0..4 {
            let n = c[d];
            let changed = &self.last_group_changed[d];
            let cfa = &self.last_clean_full[a][d];
            let cfb = &self.last_clean_full[b][d];
            let csa = &self.last_clean_sampled[a][d];
            let csb = &self.last_clean_sampled[b][d];
            let sfa = &self.last_sampled_spx_frame[a][d];
            let sva = &self.last_sampled_spx_val[a][d];
            let sfb = &self.last_sampled_spx_frame[b][d];
            let svb = &self.last_sampled_spx_val[b][d];
            #[expect(clippy::cast_possible_truncation, reason = "d is in 0..4")]
            let dir_u8 = d as u8;
            for gi in 0..n {
                let lc = changed[gi];
                let fa = cfa[gi] > 0 && lc <= cfa[gi];
                let fb = cfb[gi] > 0 && lc <= cfb[gi];
                let ok_f = fa && fb;
                let sa = fa || (csa[gi] > 0 && lc <= csa[gi]);
                let sb = fb || (csb[gi] > 0 && lc <= csb[gi]);
                if ok_f {
                    full[d].set(gi);
                }
                if sa && sb {
                    sampled[d].set(gi);
                }
                if sa {
                    sampled_a[d].set(gi);
                } else if sfa[gi] > 0 && lc <= sfa[gi] {
                    cached_spx.push((
                        0_u8,
                        dir_u8,
                        u32::try_from(gi).expect("gi fits u32"),
                        sva[gi],
                    ));
                }
                if sb {
                    sampled_b[d].set(gi);
                } else if sfb[gi] > 0 && lc <= sfb[gi] {
                    cached_spx.push((
                        1_u8,
                        dir_u8,
                        u32::try_from(gi).expect("gi fits u32"),
                        svb[gi],
                    ));
                }
            }
        }
        let n_rows = c[0];
        let mut no_row_plateau = InlineBitset::new(n_rows);
        let changed_r = &self.last_group_changed[0];
        let nrpa = &self.last_no_row_plateau[a];
        let nrpb = &self.last_no_row_plateau[b];
        for gi in 0..n_rows {
            let ok_f = full[0].get(gi);
            let oka = ok_f || (nrpa[gi] > 0 && changed_r[gi] <= nrpa[gi]);
            let okb = ok_f || (nrpb[gi] > 0 && changed_r[gi] <= nrpb[gi]);
            if oka && okb {
                no_row_plateau.set(gi);
            }
        }
        Some(CompactSkipMasks {
            full,
            sampled,
            stage_sampled: [Some(sampled_a), Some(sampled_b)],
            cached_spx,
            no_row_plateau,
        })
    }

    pub(super) fn record_clean(&mut self, frame: u32, stage_idx: usize, clean: &StageCleanGroups) {
        if !self.enabled {
            return;
        }
        self.ensure_stages(stage_idx + 1);
        let mut any_recorded = false;
        for d in 0..4 {
            let full_dst = &mut self.last_clean_full[stage_idx][d];
            clean.full[d].for_each_set(|gi| {
                if gi < full_dst.len() && frame > full_dst[gi] {
                    full_dst[gi] = frame;
                    any_recorded = true;
                }
            });
            let samp_dst = &mut self.last_clean_sampled[stage_idx][d];
            clean.sampled[d].for_each_set(|gi| {
                if gi < samp_dst.len() && frame > samp_dst[gi] {
                    samp_dst[gi] = frame;
                    any_recorded = true;
                }
            });
        }
        for &(d_u8, gi_u16, val) in &clean.sampled_spx {
            let d = usize::from(d_u8);
            let gi = usize::from(gi_u16);
            if d < 4 && gi < self.last_sampled_spx_frame[stage_idx][d].len() {
                let dst_f = &mut self.last_sampled_spx_frame[stage_idx][d][gi];
                if frame > *dst_f {
                    *dst_f = frame;
                    self.last_sampled_spx_val[stage_idx][d][gi] = val;
                    any_recorded = true;
                }
            }
        }
        let plat_dst = &mut self.last_no_row_plateau[stage_idx];
        clean.no_row_plateau.for_each_set(|gi| {
            if gi < plat_dst.len() && frame > plat_dst[gi] {
                plat_dst[gi] = frame;
                any_recorded = true;
            }
        });
        if any_recorded && frame > self.max_clean_frame[stage_idx] {
            self.max_clean_frame[stage_idx] = frame;
        }
    }
}

/// Per-stage photometry snapshot captured on frame arrival for pattern-bound evaluation.
pub(super) struct BoundStageSnapshot {
    pub(super) photometry: usize,
    pub(super) luminance: BoundPlane,
    pub(super) block_ranges: Arc<Vec<(u32, u32)>>,
    pub(super) range: (u32, u32),
    pub(super) repeated: bool,
    pub(super) peer_index: Option<usize>,
}

/// Stateless spatial pre-scan plan for one detector or one fused peer pair.
pub(super) enum StagePreScanPlan {
    Single {
        stage_idx: usize,
        critical: CriticalDifference,
        band: Band,
        least_pairs: u8,
        checkerboards_exempt: bool,
        skip: Option<CompactSkipMasks>,
    },
    Pair {
        first_idx: usize,
        second_idx: usize,
        cutoff: u32,
        crit_a: CriticalDifference,
        crit_b: CriticalDifference,
        band: Band,
        least_pairs: u8,
        checkerboards_exempt_a: bool,
        checkerboards_exempt_b: bool,
        skip: Option<CompactSkipMasks>,
    },
}

/// One frame submitted to the pattern pre-scan worker pool.
pub(super) struct PreScanJob {
    pub(super) number: u32,
    pub(super) timestamp: Timestamp,
    pub(super) offered_end: Option<i128>,
    pub(super) snapshots: Vec<BoundStageSnapshot>,
    pub(super) plans: Vec<StagePreScanPlan>,
    pub(super) limits: Arc<[AreaLimit]>,
    pub(super) pixels: u64,
    /// What a detailed pattern pass from the next frame takes over, when one can follow.
    pub(super) restart: Option<Arc<Restart>>,
    pub(super) needs_empty_proof: bool,
    /// Whether this frame may use Sampled-Line Coherence (strictly `< time_on_screen` after a clean checkpoint).
    pub(super) allow_sampled: bool,
    pub(super) prefer_direct_compact: bool,
}

/// Completed frame pre-scan returned to the analyzer thread for ordered application.
pub(super) struct PreScanOut {
    pub(super) number: u32,
    pub(super) timestamp: Timestamp,
    pub(super) offered_end: Option<i128>,
    pub(super) snapshots: Vec<BoundStageSnapshot>,
    /// Per pattern stage, `Some(PreScanned)` when a spatial scan ran, `None` for
    /// stand-in, repeated, or agreeing-peer stages handled directly in order.
    pub(super) prescanned: Vec<Option<PreScanned>>,
    /// Per pattern stage, clean groups proven on this frame (`projection.is_none()` only).
    pub(super) clean_groups: Vec<Option<StageCleanGroups>>,
    pub(super) cancelled: bool,
    pub(super) restart: Option<Arc<Restart>>,
    /// Whether this job ran with Sampled-Line Coherence enabled (`allow_sampled`).
    pub(super) was_sampled: bool,
}

/// Consecutive frames a pattern worker may run without touching `CompactPlanes` (16.6 MiB at
/// 1080p) before releasing it, preventing calm video from pinning ~150 MiB across 9 workers
/// while avoiding reallocation churn during active stripe bursts.
const COMPACT_IDLE_TRIM_FRAMES: u32 = 64;

/// After how many frames in a row a worker looks at the size of its lists of edges. A busy scene then
/// leaves nothing behind for long, and a worker that never runs out of work fills new lists only now
/// and then. See `docs/adr/0702-a-pattern-worker-drops-the-edge-lists-of-a-busy-frame.md`.
const EDGE_LISTS_FRAMES: u32 = 16;

/// How many frames may wait in the queue with the planes that their scans read: as many as one
/// batch brings to an empty queue. A frame behind them gives its planes up, and the worker makes them
/// again. Why: `docs/adr/0744-a-frame-far-back-in-the-pattern-queue-waits-without-its-planes.md`.
const WAITING_WITH_PLANES: usize = super::batch_all6::ALL6_MAX_BATCH_FRAMES;

/// Single-threaded bands and pre-scan buffers kept warm between worker tasks.
struct WorkerScratch {
    bands: Bands,
    prescan: PreScanScratch,
    /// The colours of a few rows, for the planes of a frame that waited without them.
    codes: Vec<u8>,
    skip_scratch: GroupSkipMasks,
    compact_idle: u32,
    /// The frames since the last look at the size of the lists of edges.
    edge_lists_frames: u32,
}

impl WorkerScratch {
    fn new(width: usize) -> Self {
        Self {
            bands: Bands::new(width),
            prescan: PreScanScratch::default(),
            codes: Vec::new(),
            skip_scratch: empty_skip_masks(),
            compact_idle: 0,
            edge_lists_frames: 0,
        }
    }

    /// Gives up what only a rare frame needs before the buffers wait for the next one. They can wait
    /// long: the worker that went idle last is the first to work again. Whoever holds the lock on
    /// the work gives it back before dropping the lists, which are thousands of blocks.
    fn go_idle(&mut self) -> Option<impl Send + use<>> {
        self.prescan.trim_cold();
        self.edge_lists_frames = 0;
        self.prescan.take_large_edge_lists()
    }
}

/// How far the scans that serve two rule sets at once got in reading fewer lines. The verdicts
/// never depend on it. Why anyone counts:
/// `docs/adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md`.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SharedPatternScans {
    /// The scans that read part of the lines first, to see whether the rest is needed.
    pub part_of_the_lines_first: u64,
    /// Those of them that knew of lines that had not changed since an earlier frame.
    pub unchanged_lines_known: u64,
    /// Those of them that left such lines out, although the lines could hold a pattern.
    pub unchanged_lines_left_out: u64,
    /// Those of them that then compared the lines of the two rule sets, to give both one result.
    /// It doesn't say how the comparison ended.
    pub lines_compared: u64,
}

/// How a search goes about a frame that part of the lines may settle. Every way leads to the same
/// report, so what one search needed may only guess the cheapest way for the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// Part of the lines, and the others only if those are too little.
    PartFirst,
    /// Every line at once.
    EveryLine,
    /// Every line at once, straight for the map of the stripes.
    Map,
}

impl Reading {
    /// What a search that went about its frame in this way needed.
    fn needed(self, found: &[&PreScanned], part_was_too_little: bool) -> Self {
        let mapped = |found: &&PreScanned| {
            matches!(
                found,
                PreScanned::MappedZero(_)
                    | PreScanned::UnderMapped { .. }
                    | PreScanned::LargePresence { .. }
                    | PreScanned::OverMapped { .. }
            )
        };
        if found.iter().any(mapped) {
            Self::Map
        } else if self == Self::PartFirst && !part_was_too_little {
            Self::PartFirst
        } else {
            Self::EveryLine
        }
    }
}

/// Every so many searches that would read every line at once, one reads part of them first. Without
/// it, nothing would show again that part of them is enough: one frame that needs every line would
/// decide for the rest of the video. Why:
/// `docs/adr/0700-a-search-reads-every-line-at-once-where-the-frame-before-needed-them.md`.
const PART_FIRST_EVERY: u32 = 16;

/// Whether part of the lines was enough for the newest frame that was read that way.
#[derive(Default)]
struct NewestPart {
    /// The number of that frame, and in the lowest bit whether part of the lines was too little.
    entry: AtomicU64,
    /// The searches that came after such a frame. Frame numbers would not do instead: a repeated
    /// picture gets no search, so all numbers that ask for a trial could fall on such pictures.
    after_too_little: AtomicU32,
}

impl NewestPart {
    fn record(&self, number: u32, was_too_little: bool) {
        let entry = u64::from(number) << 1 | u64::from(was_too_little);
        self.entry.fetch_max(entry, Ordering::Relaxed);
    }

    /// How the first search of the next frame goes about it.
    fn next_reading(&self) -> Reading {
        let was_too_little = self.entry.load(Ordering::Relaxed) & 1 == 1;
        if !was_too_little {
            return Reading::PartFirst;
        }
        let before = self.after_too_little.fetch_add(1, Ordering::Relaxed);
        if before % PART_FIRST_EVERY == PART_FIRST_EVERY - 1 {
            Reading::PartFirst
        } else {
            Reading::EveryLine
        }
    }
}

// A worker owns one scratch set from submission until it returns that set.
// The same lock protects the last pop and the return, so a new job either
// starts a worker or finds one that will still check the queue.
struct Work {
    jobs: VecDeque<PreScanJob>,
    idle: Vec<WorkerScratch>,
    burst_idle: Vec<WorkerScratch>,
    burst_created: usize,
}

/// Shared quantized-luminance spare pool for one photometry stage, paired with its pixel count.
pub(super) type LumQPool = (Arc<Mutex<Vec<Vec<i16>>>>, usize);

struct SharedState {
    width: usize,
    max_concurrent: usize,
    max_burst: usize,
    flush_max_burst: usize,
    burst_active: AtomicUsize,
    work: Mutex<Work>,
    cancel: AtomicBool,
    detailed: AtomicBool,
    /// The counts of [`SharedPatternScans`].
    part_of_the_lines_first: AtomicU64,
    unchanged_lines_known: AtomicU64,
    unchanged_lines_left_out: AtomicU64,
    lines_compared: AtomicU64,
    /// Per-photometry quantized-luminance spare pools shared with [`super::stages::PhotometryStage`].
    lum_q_pools: Vec<LumQPool>,
    /// The weights of both photometries, where a worker can make the planes of a frame again.
    tables: Option<DualPhotoTables>,
    newest_part: NewestPart,
    /// Draws the way of each search from this number instead.
    #[cfg(test)]
    drawn_readings: std::sync::OnceLock<u32>,
    tx: mpsc::Sender<PreScanOut>,
}

impl SharedState {
    /// How the search `place` of the frame `number` goes about it, if a test draws that.
    #[cfg(test)]
    fn drawn_reading(&self, number: u32, place: usize) -> Option<Reading> {
        let seed = *self.drawn_readings.get()?;
        Some(drawn_reading(seed, number, place))
    }

    /// How many frames wait for a worker.
    fn waiting(&self) -> usize {
        let work = self.work.lock();
        work.unwrap_or_else(std::sync::PoisonError::into_inner)
            .jobs
            .len()
    }

    /// Takes the planes from a frame that will wait for its scans, where [`Self::make_planes`] can
    /// make them again.
    fn give_up_planes(&self, snapshots: &mut [BoundStageSnapshot]) {
        let has_both = |snapshots: &[BoundStageSnapshot]| {
            [0, 1]
                .iter()
                .all(|photometry| snapshots.iter().any(|snap| snap.photometry == *photometry))
        };
        let all_short = snapshots
            .iter()
            .all(|snap| matches!(snap.luminance, BoundPlane::Quantized { .. }));
        if self.tables.is_some() && all_short && has_both(snapshots) {
            self.return_planes(snapshots);
        }
    }

    /// Returns the planes of a frame to their pools. Whoever reads them after all makes them again
    /// ([`BoundPlane::view_in`]).
    fn return_planes(&self, snapshots: &mut [BoundStageSnapshot]) {
        for snap in snapshots {
            let exact = snap.luminance.exact_only();
            if let BoundPlane::Quantized { q, .. } = core::mem::replace(&mut snap.luminance, exact)
                && let Some((pool, pixels)) = self.lum_q_pools.get(snap.photometry)
            {
                super::stages::recycle_lum_q_into(pool, *pixels, q);
            }
        }
    }

    /// Makes the planes of a frame again that waited without them.
    fn make_planes(&self, snapshots: &mut [BoundStageSnapshot], codes: &mut Vec<u8>) {
        let Some(tables) = &self.tables else { return };
        let Some(frame) = snapshots.iter().find_map(|snap| match &snap.luminance {
            BoundPlane::OracleOnly { frame, .. } => Some(Arc::clone(frame)),
            BoundPlane::Exact(_) | BoundPlane::Quantized { .. } => None,
        }) else {
            return;
        };
        let mut planes = [0, 1].map(|photometry| {
            let spare = self.lum_q_pools.get(photometry).and_then(|(pool, _)| {
                let pool = pool.lock();
                pool.unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pop()
            });
            spare.unwrap_or_default()
        });
        short_planes(&frame, tables, codes, planes.each_mut());
        let planes = planes.map(Arc::new);
        for snap in snapshots {
            if let BoundPlane::OracleOnly {
                frame,
                photometer,
                width,
                height,
            } = &snap.luminance
            {
                snap.luminance = BoundPlane::Quantized {
                    q: Arc::clone(&planes[snap.photometry]),
                    frame: Arc::clone(frame),
                    photometer: Arc::clone(photometer),
                    width: *width,
                    height: *height,
                };
            }
        }
    }

    fn enqueue(&self, job: PreScanJob) -> (Option<WorkerScratch>, bool) {
        let mut work = self
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        work.jobs.push_back(job);
        if let Some(scratch) = work.idle.pop() {
            return (Some(scratch), false);
        }
        // Proactively wake a burst worker once queued jobs reach `burst_threshold` so burst
        // workers engage before `prep` stalls, without thrashing on small batches.
        let burst_threshold = self.max_concurrent.saturating_mul(3).max(24);
        let active = self.burst_active.load(Ordering::Relaxed);
        if work.jobs.len() >= burst_threshold && active < self.max_burst {
            let scratch = if let Some(sc) = work.burst_idle.pop() {
                Some(sc)
            } else if work.burst_created < self.max_burst {
                work.burst_created += 1;
                Some(WorkerScratch::new(self.width))
            } else {
                None
            };
            if let Some(sc) = scratch {
                self.burst_active.fetch_add(1, Ordering::Relaxed);
                return (Some(sc), true);
            }
        }
        (None, false)
    }

    fn enqueue_batch(&self, jobs: Vec<PreScanJob>) -> (Vec<WorkerScratch>, Vec<WorkerScratch>) {
        if jobs.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let mut work = self
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let added = jobs.len();
        work.jobs.extend(jobs);
        let mut normal = Vec::new();
        while normal.len() < added {
            if let Some(sc) = work.idle.pop() {
                normal.push(sc);
            } else {
                break;
            }
        }
        let mut burst = Vec::new();
        let burst_threshold = self.max_concurrent.saturating_mul(3).max(24);
        if work.jobs.len() >= burst_threshold {
            let active = self.burst_active.load(Ordering::Relaxed);
            let avail = self.max_burst.saturating_sub(active);
            let excess = work.jobs.len() - burst_threshold + 1;
            let want = avail.min(excess);
            for _ in 0..want {
                let scratch = if let Some(sc) = work.burst_idle.pop() {
                    Some(sc)
                } else if work.burst_created < self.max_burst {
                    work.burst_created += 1;
                    Some(WorkerScratch::new(self.width))
                } else {
                    None
                };
                if let Some(sc) = scratch {
                    burst.push(sc);
                } else {
                    break;
                }
            }
            if !burst.is_empty() {
                self.burst_active.fetch_add(burst.len(), Ordering::Relaxed);
            }
        }
        (normal, burst)
    }
}

/// Which of the scans that have ended the analysis sees before it has to wait for one. That
/// depends on the threads, so a test sets it.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ScansSeen {
    /// Those that have ended by then.
    #[default]
    AsTheyEnd,
    /// Every scan that has begun.
    All,
    /// None.
    None,
    /// Every scan that has begun, except those of this many newest frames.
    Behind(usize),
}

/// Dynamic frame-parallel task scheduler + ordered sequencer for pattern bounds on shared [`Bands`].
pub(super) struct AsyncPatternBounds {
    #[cfg(test)]
    seen: ScansSeen,
    bands: Arc<Bands>,
    shared: Arc<SharedState>,
    rx: mpsc::Receiver<PreScanOut>,
    caller_scratch: WorkerScratch,
    /// See [`WAITING_WITH_PLANES`].
    waiting_with_planes: usize,
    max_in_flight: usize,
    max_in_flight_bytes: Option<usize>,
    in_flight: usize,
    in_flight_bytes: usize,
    in_flight_frame_bytes: BTreeMap<u32, usize>,
    next_apply: u32,
    pending: BTreeMap<u32, PreScanOut>,
}

/// Retained luminance bytes held across distinct photometries in `snapshots` (`OracleOnly` is 0).
pub(super) fn snapshots_luminance_bytes(snapshots: &[BoundStageSnapshot]) -> usize {
    let mut total = 0_usize;
    for (idx, snap) in snapshots.iter().enumerate() {
        if snapshots[..idx]
            .iter()
            .any(|prev| prev.photometry == snap.photometry)
        {
            continue;
        }
        let bytes = match &snap.luminance {
            BoundPlane::Exact(plane) => plane.len().saturating_mul(core::mem::size_of::<u32>()),
            BoundPlane::Quantized { q, .. } => q.len().saturating_mul(core::mem::size_of::<i16>()),
            BoundPlane::OracleOnly { .. } => 0,
        };
        total = total.saturating_add(bytes);
    }
    total
}

impl core::fmt::Debug for AsyncPatternBounds {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AsyncPatternBounds")
            .field("max_concurrent", &self.shared.max_concurrent)
            .field("in_flight", &self.in_flight)
            .field("next_apply", &self.next_apply)
            .finish_non_exhaustive()
    }
}

/// Minimum default in-flight pattern-bound frames up to 1080p: two full All-6 batches plus an
/// 8-frame reserve (`48`) so batch `N + 1` can be planned and submitted while batch `N` is still
/// in flight across all thread counts (`4..=24`), as before the memory change of ADR 0685 on 4 to
/// 6 workers.
pub(super) const MIN_DEFAULT_IN_FLIGHT: usize = super::batch_all6::ALL6_MAX_BATCH_FRAMES * 2 + 8;

/// Maximum default in-flight pattern-bound frames (`4 * ALL6_MAX_BATCH_FRAMES = 80`), as before
/// the memory change of ADR 0685 for large worker pools.
pub(super) const MAX_DEFAULT_IN_FLIGHT: usize = super::batch_all6::ALL6_MAX_BATCH_FRAMES * 4;

/// Byte ceiling for queued luminance planes held across in-flight frames: `512 MiB` keeps 1080p
/// All-6 SDR (`4` bytes/pixel for two quantized `i16` planes) at the queue length used before the
/// memory change of ADR 0685 (`64` frames on 8 workers, `48` on 4 to 6 workers) while scaling
/// larger pictures, exact-`u32` fallback paths, and mixed queues strictly within the byte budget.
const MAX_IN_FLIGHT_LUM_BYTES: usize = 512 * 1024 * 1024;

/// Default frame-count cap for `max_concurrent` workers (`48` on 4 to 6 workers, `64` on 8
/// workers, `80` at most), further bounded at runtime by [`MAX_IN_FLIGHT_LUM_BYTES`].
fn default_frame_cap(max_concurrent: usize) -> usize {
    max_concurrent
        .saturating_mul(8)
        .clamp(MIN_DEFAULT_IN_FLIGHT, MAX_DEFAULT_IN_FLIGHT)
}

impl AsyncPatternBounds {
    pub(super) fn max_concurrent(&self) -> usize {
        self.shared.max_concurrent
    }

    /// The counts of the scans that have ended.
    pub(super) fn shared_pattern_scans(&self) -> SharedPatternScans {
        SharedPatternScans {
            part_of_the_lines_first: self.shared.part_of_the_lines_first.load(Ordering::Relaxed),
            unchanged_lines_known: self.shared.unchanged_lines_known.load(Ordering::Relaxed),
            unchanged_lines_left_out: self.shared.unchanged_lines_left_out.load(Ordering::Relaxed),
            lines_compared: self.shared.lines_compared.load(Ordering::Relaxed),
        }
    }

    /// Schedules up to `max_concurrent` single-threaded frame pre-scan tasks on `bands`.
    pub(super) fn new(
        max_concurrent: usize,
        width: usize,
        bands: Arc<Bands>,
        lum_q_pools: Vec<LumQPool>,
        tables: Option<DualPhotoTables>,
    ) -> Self {
        let threads = bands.thread_count();
        let max_concurrent = max_concurrent.max(1);
        let max_burst = if threads == 4 && max_concurrent == 2 {
            1
        } else {
            threads
                .saturating_sub(max_concurrent + 2)
                .min((threads / 3).max(2))
        };
        // When the analyzer thread blocks inside `take_next_blocking` (no flash work running),
        // let up to `threads - 1` Rayon workers run alongside `caller_scratch` so pattern bounds
        // never stall the first pass.
        let flush_max_burst = threads
            .saturating_sub(max_concurrent + 1)
            .min(4)
            .max(max_burst);
        let max_in_flight = default_frame_cap(max_concurrent);
        let (done_tx, done_rx) = mpsc::channel::<PreScanOut>();
        Self {
            #[cfg(test)]
            seen: ScansSeen::default(),
            bands,
            shared: Arc::new(SharedState {
                width,
                max_concurrent,
                max_burst,
                flush_max_burst,
                burst_active: AtomicUsize::new(0),
                work: Mutex::new(Work {
                    jobs: VecDeque::with_capacity(max_in_flight),
                    idle: (0..max_concurrent)
                        .map(|_| WorkerScratch::new(width))
                        .collect(),
                    burst_idle: Vec::with_capacity(flush_max_burst),
                    burst_created: 0,
                }),
                cancel: AtomicBool::new(false),
                detailed: AtomicBool::new(false),
                part_of_the_lines_first: AtomicU64::new(0),
                unchanged_lines_known: AtomicU64::new(0),
                unchanged_lines_left_out: AtomicU64::new(0),
                lines_compared: AtomicU64::new(0),
                lum_q_pools,
                tables,
                newest_part: NewestPart::default(),
                #[cfg(test)]
                drawn_readings: std::sync::OnceLock::new(),
                tx: done_tx,
            }),
            rx: done_rx,
            caller_scratch: WorkerScratch::new(width),
            waiting_with_planes: WAITING_WITH_PLANES,
            max_in_flight,
            max_in_flight_bytes: Some(MAX_IN_FLIGHT_LUM_BYTES),
            in_flight: 0,
            in_flight_bytes: 0,
            in_flight_frame_bytes: BTreeMap::new(),
            next_apply: 1,
            pending: BTreeMap::new(),
        }
    }

    #[cfg(test)]
    pub(super) fn see(&mut self, seen: ScansSeen) {
        self.seen = seen;
    }

    /// Lets each search go about its frame in a way drawn from `seed`. In half of the drawn ways
    /// every frame waits without its planes.
    #[cfg(test)]
    pub(super) fn draw_readings(&mut self, seed: u32) {
        if seed / 2 % 2 == 1 {
            self.waiting_with_planes = 0;
        }
        let set = self.shared.drawn_readings.set(seed);
        set.expect("one seed for an analysis");
    }

    /// Waits for every scan that has begun if the test asks for that. Whether the analysis may
    /// look at the scans that have ended.
    #[cfg(test)]
    fn may_look(&mut self) -> bool {
        let looks = match self.seen {
            ScansSeen::AsTheyEnd => return true,
            ScansSeen::All => true,
            ScansSeen::None => false,
            ScansSeen::Behind(frames) => self.in_flight > frames,
        };
        while looks && self.pending.len() < self.in_flight {
            let done = self.rx.recv_timeout(core::time::Duration::from_mins(1));
            let done = done.expect("every scan ends");
            self.pending.insert(done.number, done);
        }
        looks
    }

    /// Sets an explicit frame-count backpressure cap, disabling the default luminance byte cap.
    pub(super) fn limit_in_flight(&mut self, frames: usize) {
        self.max_in_flight = frames;
        self.max_in_flight_bytes = None;
    }

    #[cfg(test)]
    pub(super) fn set_max_in_flight_bytes(&mut self, bytes: usize) {
        self.max_in_flight_bytes = Some(bytes);
    }

    #[cfg(test)]
    pub(super) fn in_flight_bytes(&self) -> usize {
        self.in_flight_bytes
    }

    /// Maximum frames of `bytes_per_frame` retained luminance that fit in an empty queue.
    pub(super) fn max_frames_for(&self, bytes_per_frame: usize) -> usize {
        self.max_frames_with_reserved(bytes_per_frame, 0)
    }

    /// Maximum frames of `bytes_per_frame` retained luminance that can fit alongside
    /// `reserved_bytes` already held outside the pool (for example, deferred `ready_pattern`
    /// results awaiting application).
    pub(super) fn max_frames_with_reserved(
        &self,
        bytes_per_frame: usize,
        reserved_bytes: usize,
    ) -> usize {
        match self.max_in_flight_bytes {
            Some(budget) if bytes_per_frame > 0 => {
                let by_bytes = budget.saturating_sub(reserved_bytes) / bytes_per_frame;
                if reserved_bytes == 0 {
                    by_bytes.clamp(1, self.max_in_flight)
                } else {
                    by_bytes.min(self.max_in_flight)
                }
            }
            _ => self.max_in_flight,
        }
    }

    /// Whether another frame retaining `bytes_per_frame` of luminance would exceed the frame or
    /// luminance-byte cap.
    pub(super) fn is_full_for(&self, bytes_per_frame: usize) -> bool {
        self.remaining_capacity_for(bytes_per_frame) == 0
    }

    /// How many additional frames retaining `bytes_per_frame` of luminance fit within both the
    /// frame cap and the retained luminance-byte budget (always at least `1` when empty).
    pub(super) fn remaining_capacity_for(&self, bytes_per_frame: usize) -> usize {
        self.remaining_capacity_with_reserved(bytes_per_frame, 0)
    }

    /// Like [`Self::remaining_capacity_for`], while also charging `reserved_bytes` of retained
    /// luminance held outside the pool (such as deferred `ready_pattern` results).
    pub(super) fn remaining_capacity_with_reserved(
        &self,
        bytes_per_frame: usize,
        reserved_bytes: usize,
    ) -> usize {
        let by_frames = self.max_in_flight.saturating_sub(self.in_flight);
        if by_frames == 0 {
            return 0;
        }
        match self.max_in_flight_bytes {
            Some(budget) if bytes_per_frame > 0 => {
                let used = self.in_flight_bytes.saturating_add(reserved_bytes);
                let by_bytes = budget.saturating_sub(used) / bytes_per_frame;
                if self.in_flight == 0 && reserved_bytes == 0 {
                    by_bytes.clamp(1, by_frames)
                } else {
                    by_frames.min(by_bytes)
                }
            }
            _ => by_frames,
        }
    }

    pub(super) fn detailed(&self, active: bool) {
        self.shared.detailed.store(active, Ordering::Relaxed);
    }

    /// Signals workers to drop remaining queued jobs immediately after a frame becomes unresolved.
    pub(super) fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }

    /// Submits one frame's spatial pre-scan job. Frames with no spatial plans bypass workers.
    pub(super) fn submit(&mut self, mut job: PreScanJob) {
        let bytes = snapshots_luminance_bytes(&job.snapshots);
        self.in_flight += 1;
        self.in_flight_bytes = self.in_flight_bytes.saturating_add(bytes);
        let prev = self.in_flight_frame_bytes.insert(job.number, bytes);
        debug_assert!(
            prev.is_none(),
            "duplicate in-flight frame number {}",
            job.number
        );
        if job.plans.is_empty() || self.shared.cancel.load(Ordering::Relaxed) {
            let cancelled = self.shared.cancel.load(Ordering::Relaxed);
            let prescanned = (0..job.snapshots.len()).map(|_| None).collect();
            let clean_groups = (0..job.snapshots.len()).map(|_| None).collect();
            self.shared.return_planes(&mut job.snapshots);
            self.pending.insert(
                job.number,
                PreScanOut {
                    number: job.number,
                    timestamp: job.timestamp,
                    offered_end: job.offered_end,
                    snapshots: job.snapshots,
                    prescanned,
                    clean_groups,
                    cancelled,
                    restart: job.restart,
                    was_sampled: false,
                },
            );
            return;
        }
        if self.shared.waiting() >= self.waiting_with_planes {
            self.shared.give_up_planes(&mut job.snapshots);
        }
        let (scratch_opt, is_burst) = self.shared.enqueue(job);
        if let Some(scratch) = scratch_opt {
            let shared = Arc::clone(&self.shared);
            let bands = Arc::clone(&self.bands);
            if is_burst {
                self.bands
                    .spawn(move || drain_burst_worker(&shared, &bands, scratch));
            } else {
                self.bands
                    .spawn(move || drain_worker(&shared, &bands, scratch));
            }
        }
    }

    /// Submits a batch of spatial pre-scan jobs while locking `SharedState::work` only once.
    pub(super) fn submit_batch(&mut self, jobs: Vec<PreScanJob>) {
        if jobs.is_empty() {
            return;
        }
        let cancelled = self.shared.cancel.load(Ordering::Relaxed);
        let mut queued = Vec::with_capacity(jobs.len());
        for mut job in jobs {
            let bytes = snapshots_luminance_bytes(&job.snapshots);
            self.in_flight += 1;
            self.in_flight_bytes = self.in_flight_bytes.saturating_add(bytes);
            let prev = self.in_flight_frame_bytes.insert(job.number, bytes);
            debug_assert!(
                prev.is_none(),
                "duplicate in-flight frame number {}",
                job.number
            );
            if job.plans.is_empty() || cancelled {
                let prescanned = (0..job.snapshots.len()).map(|_| None).collect();
                let clean_groups = (0..job.snapshots.len()).map(|_| None).collect();
                self.shared.return_planes(&mut job.snapshots);
                self.pending.insert(
                    job.number,
                    PreScanOut {
                        number: job.number,
                        timestamp: job.timestamp,
                        offered_end: job.offered_end,
                        snapshots: job.snapshots,
                        prescanned,
                        clean_groups,
                        cancelled,
                        restart: job.restart,
                        was_sampled: false,
                    },
                );
            } else {
                queued.push(job);
            }
        }
        let with_planes = self
            .waiting_with_planes
            .saturating_sub(self.shared.waiting());
        for job in queued.iter_mut().skip(with_planes) {
            self.shared.give_up_planes(&mut job.snapshots);
        }
        let (normal_scratches, burst_scratches) = self.shared.enqueue_batch(queued);
        for scratch in normal_scratches {
            let shared = Arc::clone(&self.shared);
            let bands = Arc::clone(&self.bands);
            self.bands
                .spawn(move || drain_worker(&shared, &bands, scratch));
        }
        for scratch in burst_scratches {
            let shared = Arc::clone(&self.shared);
            let bands = Arc::clone(&self.bands);
            self.bands
                .spawn(move || drain_burst_worker(&shared, &bands, scratch));
        }
    }

    /// Drains any completed worker results into `pending`, invoking `on_done` immediately so
    /// [`TemporalPatternTracker`] receives clean/cached groups out-of-order with zero lag.
    /// `on_done` takes `done.clean_groups` so each frame's clean groups are recorded at most once.
    pub(super) fn drain_completed(&mut self, mut on_done: impl FnMut(&mut PreScanOut)) {
        #[cfg(test)]
        if !self.may_look() {
            return;
        }
        while let Ok(mut done) = self.rx.try_recv() {
            if !done.clean_groups.is_empty() {
                on_done(&mut done);
            }
            self.pending.insert(done.number, done);
        }
        for done in self.pending.values_mut() {
            if !done.clean_groups.is_empty() {
                on_done(done);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn wait_workers_idle(&self) {
        loop {
            let idle = {
                let work = self
                    .shared
                    .work
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                work.jobs.is_empty()
                    && work.idle.len() == self.shared.max_concurrent
                    && self.shared.burst_active.load(Ordering::Relaxed) == 0
            };
            if idle {
                break;
            }
            std::thread::yield_now();
        }
    }

    /// Non-blockingly drains completed worker results and pops the next in-order frame if ready.
    pub(super) fn try_take_ready(&mut self) -> Option<PreScanOut> {
        #[cfg(test)]
        if !self.may_look() {
            return None;
        }
        while let Ok(done) = self.rx.try_recv() {
            self.pending.insert(done.number, done);
        }
        if let Some(ready) = self.pending.remove(&self.next_apply) {
            self.next_apply += 1;
            self.in_flight -= 1;
            if let Some(bytes) = self.in_flight_frame_bytes.remove(&ready.number) {
                self.in_flight_bytes = self.in_flight_bytes.saturating_sub(bytes);
            }
            return Some(ready);
        }
        None
    }

    /// Blocks until the next in-order frame completes, or returns `None` when none remain.
    /// Helps drain queued pattern jobs on the calling thread while waiting so no core sleeps idle.
    pub(super) fn take_next_blocking(&mut self) -> Option<PreScanOut> {
        if self.in_flight == 0 {
            return None;
        }
        loop {
            while let Ok(done) = self.rx.try_recv() {
                self.pending.insert(done.number, done);
            }
            if let Some(ready) = self.pending.remove(&self.next_apply) {
                self.next_apply += 1;
                self.in_flight -= 1;
                if let Some(bytes) = self.in_flight_frame_bytes.remove(&ready.number) {
                    self.in_flight_bytes = self.in_flight_bytes.saturating_sub(bytes);
                }
                if self.in_flight == 0 {
                    drop(self.caller_scratch.go_idle());
                }
                return Some(ready);
            }
            let (queued, burst_scratches) = {
                let mut work = self
                    .shared
                    .work
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let first = work.jobs.pop_front();
                let burst_cap = self.shared.flush_max_burst;
                let active = self.shared.burst_active.load(Ordering::Relaxed);
                let extra = if first.is_some() && !work.jobs.is_empty() && active < burst_cap {
                    work.jobs.len().min(burst_cap - active)
                } else {
                    0
                };
                let mut scratches = Vec::with_capacity(extra);
                for _ in 0..extra {
                    if let Some(sc) = work.burst_idle.pop() {
                        scratches.push(sc);
                    } else if work.burst_created < burst_cap {
                        work.burst_created += 1;
                        scratches.push(WorkerScratch::new(self.shared.width));
                    } else {
                        break;
                    }
                }
                if !scratches.is_empty() {
                    self.shared
                        .burst_active
                        .fetch_add(scratches.len(), Ordering::Relaxed);
                }
                (first, scratches)
            };
            for scratch in burst_scratches {
                let shared = Arc::clone(&self.shared);
                let bands = Arc::clone(&self.bands);
                self.bands
                    .spawn(move || drain_burst_worker(&shared, &bands, scratch));
            }
            if let Some(job) = queued {
                run_pre_scan_job(&self.shared, job, &mut self.caller_scratch);
                continue;
            }
            let Ok(done) = self.rx.recv() else {
                self.in_flight = 0;
                self.in_flight_bytes = 0;
                self.in_flight_frame_bytes.clear();
                return None;
            };
            self.pending.insert(done.number, done);
        }
    }
}

impl Drop for AsyncPatternBounds {
    fn drop(&mut self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }
}

fn drain_worker(shared: &Arc<SharedState>, bands: &Arc<Bands>, mut scratch: WorkerScratch) {
    let job = {
        // Dropped after the lock.
        let _lists;
        let mut work = shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(job) = work.jobs.pop_front() else {
            _lists = scratch.go_idle();
            work.idle.push(scratch);
            return;
        };
        job
    };
    run_pre_scan_job(shared, job, &mut scratch);
    let more = {
        // Dropped after the lock.
        let _lists;
        let mut work = shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if work.jobs.is_empty() {
            _lists = scratch.go_idle();
            work.idle.push(scratch);
            return;
        }
        true
    };
    if more {
        let shared_next = Arc::clone(shared);
        let bands_next = Arc::clone(bands);
        bands.spawn(move || drain_worker(&shared_next, &bands_next, scratch));
    }
}

/// Maximum number of idle burst-worker scratch sets retained between bursts.
const MAX_BURST_IDLE: usize = 2;

/// Reusable burst worker spawned while the analyzer thread is waiting on pattern bounds;
/// returns its warm scratch to `work.burst_idle` so subsequent bursts avoid cold allocations.
fn drain_burst_worker(shared: &Arc<SharedState>, bands: &Arc<Bands>, mut scratch: WorkerScratch) {
    let job = {
        // Dropped after the lock.
        let _lists;
        let mut work = shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(job) = work.jobs.pop_front() else {
            _lists = scratch.go_idle();
            scratch.prescan.trim_for_idle_ledger();
            scratch.compact_idle = 0;
            if work.burst_idle.len() < MAX_BURST_IDLE {
                work.burst_idle.push(scratch);
            } else {
                work.burst_created = work.burst_created.saturating_sub(1);
            }
            shared.burst_active.fetch_sub(1, Ordering::Relaxed);
            return;
        };
        job
    };
    run_pre_scan_job(shared, job, &mut scratch);
    let more = {
        // Dropped after the lock.
        let _lists;
        let mut work = shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if work.jobs.is_empty() {
            _lists = scratch.go_idle();
            scratch.prescan.trim_for_idle_ledger();
            scratch.compact_idle = 0;
            if work.burst_idle.len() < MAX_BURST_IDLE {
                work.burst_idle.push(scratch);
            } else {
                work.burst_created = work.burst_created.saturating_sub(1);
            }
            shared.burst_active.fetch_sub(1, Ordering::Relaxed);
            return;
        }
        true
    };
    if more {
        let shared_next = Arc::clone(shared);
        let bands_next = Arc::clone(bands);
        bands.spawn(move || drain_burst_worker(&shared_next, &bands_next, scratch));
    }
}

fn run_pre_scan_job(shared: &SharedState, job: PreScanJob, scratch: &mut WorkerScratch) {
    let uses_before = scratch.prescan.compact_uses();
    pre_scan_job(shared, job, scratch);
    if scratch.prescan.compact_uses() != uses_before {
        scratch.compact_idle = 0;
    } else if scratch.prescan.has_compact() {
        scratch.compact_idle = scratch.compact_idle.saturating_add(1);
        if scratch.compact_idle >= COMPACT_IDLE_TRIM_FRAMES {
            scratch.prescan.trim_compact();
            scratch.compact_idle = 0;
        }
    }
    scratch.edge_lists_frames += 1;
    if scratch.edge_lists_frames >= EDGE_LISTS_FRAMES {
        drop(scratch.prescan.take_large_edge_lists());
        scratch.edge_lists_frames = 0;
    }
    // Half of the drawn ways drop the lists after every frame, however small they are.
    #[cfg(test)]
    if shared
        .drawn_readings
        .get()
        .is_some_and(|seed| seed % 2 == 1)
        && let Some(lines) = scratch.prescan.bound_lines.as_mut()
    {
        lines.drop_edge_lists();
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "the single and paired scans share one scratch area and send one result"
)]
fn pre_scan_job(shared: &SharedState, mut job: PreScanJob, scratch: &mut WorkerScratch) {
    let width = shared.width;
    let WorkerScratch {
        bands: local_bands,
        prescan: scratch,
        codes,
        skip_scratch,
        compact_idle: _,
        edge_lists_frames: _,
    } = scratch;
    let stage_count = job.snapshots.len();
    let mut prescanned: Vec<Option<PreScanned>> = (0..stage_count).map(|_| None).collect();
    let mut clean_groups: Vec<Option<StageCleanGroups>> = (0..stage_count).map(|_| None).collect();
    if shared.cancel.load(Ordering::Relaxed) {
        let _ = shared.tx.send(PreScanOut {
            number: job.number,
            timestamp: job.timestamp,
            offered_end: job.offered_end,
            snapshots: job.snapshots,
            prescanned,
            clean_groups,
            cancelled: true,
            restart: job.restart,
            was_sampled: false,
        });
        return;
    }
    shared.make_planes(&mut job.snapshots, codes);
    let limits = &job.limits;
    let pixels = job.pixels;
    // Precompute the tightest scalar pixel threshold across all active area limits so
    // `exceeds(count)` is a single integer comparison instead of iterating `limits`.
    let max_allowed: Option<u64> = limits
        .iter()
        .map(|area| {
            // Largest `count` where `!area.is_exceeded(count, pixels)` via binary search
            // is unnecessary; compute directly for `AreaLimit` or fall back if empty.
            let mut lo = 0_u64;
            let mut hi = pixels.saturating_add(1);
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                if area.is_exceeded(mid, pixels) {
                    hi = mid;
                } else {
                    lo = mid + 1;
                }
            }
            lo
        })
        .min();
    let exceeds = |count: u64| max_allowed.is_some_and(|threshold| count >= threshold);
    let is_detailed = shared.detailed.load(Ordering::Relaxed);
    let allow_sampled = job.allow_sampled && !is_detailed;
    let shortcut =
        job.restart.is_some() && is_detailed && job.snapshots.iter().all(|s| !s.repeated);
    let large = |result: &PreScanned| {
        matches!(
            result,
            PreScanned::OverMapped { .. } | PreScanned::LargePresence { .. }
        )
    };
    let mut needs_empty_proof = job.needs_empty_proof;
    let mut before = None;
    for (place, plan) in job.plans.into_iter().enumerate() {
        let reading = if allow_sampled {
            #[cfg(test)]
            let before = shared.drawn_reading(job.number, place).or(before);
            before.unwrap_or_else(|| shared.newest_part.next_reading())
        } else if job.prefer_direct_compact {
            Reading::Map
        } else {
            Reading::EveryLine
        };
        let part_first = reading == Reading::PartFirst;
        let map_at_once = reading == Reading::Map;
        let ended = |scratch: &mut PreScanScratch, found: &[&PreScanned]| {
            let too_little = scratch.take_part_was_too_little();
            if part_first && place == 0 {
                shared.newest_part.record(job.number, too_little);
            }
            reading.needed(found, too_little)
        };
        match plan {
            StagePreScanPlan::Single {
                stage_idx,
                critical,
                band,
                least_pairs,
                checkerboards_exempt,
                skip,
            } => {
                let snap = &job.snapshots[stage_idx];
                let materialized_skip = skip.as_ref().map(|compact| {
                    compact.materialize_into(skip_scratch);
                    &*skip_scratch
                });
                let (res, clean) = pre_scan_bound_single(
                    &snap.luminance,
                    width,
                    critical,
                    &band,
                    least_pairs,
                    checkerboards_exempt,
                    &snap.block_ranges,
                    snap.range,
                    needs_empty_proof,
                    part_first,
                    map_at_once,
                    materialized_skip,
                    local_bands,
                    scratch,
                    &exceeds,
                );
                before = Some(ended(scratch, &[&res]));
                clean_groups[stage_idx] = clean;
                if res.known_mapped() != Some(false) {
                    needs_empty_proof = false;
                }
                if shortcut && large(&res) {
                    for item in &mut prescanned {
                        let known = item.as_ref().and_then(PreScanned::known_mapped);
                        *item = Some(PreScanned::Unresolved(known));
                    }
                    prescanned[stage_idx] = Some(PreScanned::Unresolved(res.known_mapped()));
                    break;
                }
                let unresolved = matches!(res, PreScanned::Unresolved(_));
                prescanned[stage_idx] = Some(res);
                if unresolved {
                    break;
                }
            }
            StagePreScanPlan::Pair {
                first_idx,
                second_idx,
                cutoff,
                crit_a,
                crit_b,
                band,
                least_pairs,
                checkerboards_exempt_a,
                checkerboards_exempt_b,
                skip,
            } => {
                let snap = &job.snapshots[first_idx];
                let materialized_skip = skip.as_ref().map(|compact| {
                    compact.materialize_into(skip_scratch);
                    &*skip_scratch
                });
                scratch.take_step();
                let (res_a, res_b, clean_a, clean_b) = pre_scan_bound_pair(
                    &snap.luminance,
                    width,
                    crit_a,
                    crit_b,
                    cutoff,
                    &band,
                    least_pairs,
                    checkerboards_exempt_a,
                    checkerboards_exempt_b,
                    &snap.block_ranges,
                    snap.range,
                    needs_empty_proof,
                    part_first,
                    map_at_once,
                    materialized_skip,
                    local_bands,
                    scratch,
                    shortcut,
                    &exceeds,
                );
                let step = scratch.take_step();
                for (count, least) in [
                    (&shared.part_of_the_lines_first, ScanStep::PartFirst),
                    (&shared.unchanged_lines_known, ScanStep::UnchangedKnown),
                    (&shared.unchanged_lines_left_out, ScanStep::UnchangedLeftOut),
                    (&shared.lines_compared, ScanStep::Compared),
                ] {
                    count.fetch_add(u64::from(step >= least), Ordering::Relaxed);
                }
                before = Some(ended(scratch, &[&res_a, &res_b]));
                clean_groups[first_idx] = clean_a;
                clean_groups[second_idx] = clean_b;
                if res_a.known_mapped() != Some(false) || res_b.known_mapped() != Some(false) {
                    needs_empty_proof = false;
                }
                if shortcut && (large(&res_a) || large(&res_b)) {
                    for item in &mut prescanned {
                        let known = item.as_ref().and_then(PreScanned::known_mapped);
                        *item = Some(PreScanned::Unresolved(known));
                    }
                    prescanned[first_idx] = Some(PreScanned::Unresolved(res_a.known_mapped()));
                    prescanned[second_idx] = Some(PreScanned::Unresolved(res_b.known_mapped()));
                    break;
                }
                let unresolved = matches!(res_a, PreScanned::Unresolved(_))
                    || matches!(res_b, PreScanned::Unresolved(_));
                prescanned[first_idx] = Some(res_a);
                prescanned[second_idx] = Some(res_b);
                if unresolved {
                    break;
                }
            }
        }
    }
    shared.return_planes(&mut job.snapshots);
    let _ = shared.tx.send(PreScanOut {
        number: job.number,
        timestamp: job.timestamp,
        offered_end: job.offered_end,
        snapshots: job.snapshots,
        prescanned,
        clean_groups,
        cancelled: false,
        restart: job.restart,
        was_sampled: allow_sampled,
    });
}

/// A way for one search, spread evenly over the three.
#[cfg(test)]
fn drawn_reading(seed: u32, number: u32, place: usize) -> Reading {
    let place = u32::try_from(place).expect("few searches");
    let mixed = (seed ^ number.wrapping_mul(0x9E37_79B9) ^ place << 13).wrapping_mul(0x85EB_CA6B);
    match (mixed >> 16) % 3 {
        0 => Reading::PartFirst,
        1 => Reading::EveryLine,
        _ => Reading::Map,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AsyncPatternBounds, Bands, NewestPart, PART_FIRST_EVERY, PreScanJob, PreScanned, Reading,
        Timestamp, drain_worker,
    };
    use crate::frame::TimeBase;
    use std::sync::Arc;

    #[test]
    fn a_search_reads_every_line_at_once_after_one_that_needed_them() {
        let newest = NewestPart::default();
        assert_eq!(newest.next_reading(), Reading::PartFirst);

        newest.record(3, true);
        assert_eq!(newest.next_reading(), Reading::EveryLine);
        // An older frame that ends later says nothing new.
        newest.record(2, false);
        assert_eq!(newest.next_reading(), Reading::EveryLine);
        newest.record(4, false);
        assert_eq!(newest.next_reading(), Reading::PartFirst);
    }

    #[test]
    fn now_and_then_a_search_tries_whether_part_of_the_lines_is_enough_again() {
        let newest = NewestPart::default();
        newest.record(3, true);
        for _ in 0..3 {
            for _ in 1..PART_FIRST_EVERY {
                assert_eq!(newest.next_reading(), Reading::EveryLine);
            }
            assert_eq!(newest.next_reading(), Reading::PartFirst);
        }
    }

    /// Horizontal bars over a little more than the quarter of the picture that the limit allows, so
    /// part of the lines can't show that the area stays under it.
    #[test]
    fn a_job_reads_as_the_searches_before_it_needed() {
        use super::{BoundStageSnapshot, Ordering, StagePreScanPlan, pre_scan_job};
        use crate::pattern::{Band, BoundPlane};
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::{AreaLimit, Comparison, CriticalDifference, Region};
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (640_usize, 360_usize);
        let level = |at: usize| {
            let (row, column) = (at / width, at % width);
            let cd = match (row.checked_sub(30), column) {
                (Some(row @ 0..300), 48..248) => [20, 80][row / 20 % 2],
                _ => 178,
            };
            cd * LUMINANCE_UNITS_PER_CD_M2
        };
        let plane: Arc<Vec<u32>> = Arc::new((0..width * height).map(level).collect());
        let mut blocks = vec![(u32::MAX, 0); width.div_ceil(16) * height.div_ceil(16)];
        for (at, &value) in plane.iter().enumerate() {
            let block = &mut blocks[at / width / 16 * width.div_ceil(16) + at % width / 16];
            *block = (value.min(block.0), value.max(block.1));
        }
        let blocks = Arc::new(blocks);
        let critical = |darker_state_below_cd_m2| CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2,
            bright_state_contrast: None,
        };
        let pair = |first_idx| StagePreScanPlan::Pair {
            first_idx,
            second_idx: first_idx + 1,
            cutoff: 160 * LUMINANCE_UNITS_PER_CD_M2,
            crit_a: critical(Some(160)),
            crit_b: critical(None),
            band: Band::new(ViewingCondition::Default, 640, 360),
            least_pairs: 6,
            checkerboards_exempt_a: true,
            checkerboards_exempt_b: true,
            skip: None,
        };
        let limit = AreaLimit {
            region: Region::WholeFrame,
            numerator: 1,
            denominator: 4,
            comparison: Comparison::MoreThan,
        };
        let job = |number| PreScanJob {
            number,
            timestamp: Timestamp {
                pts: i64::from(number),
                time_base: TimeBase::new(1, 25).unwrap(),
            },
            offered_end: None,
            snapshots: (0..4)
                .map(|_| BoundStageSnapshot {
                    photometry: 0,
                    luminance: BoundPlane::Exact(Arc::clone(&plane)),
                    block_ranges: Arc::clone(&blocks),
                    range: (
                        20 * LUMINANCE_UNITS_PER_CD_M2,
                        178 * LUMINANCE_UNITS_PER_CD_M2,
                    ),
                    repeated: false,
                    peer_index: None,
                })
                .collect(),
            plans: vec![pair(0), pair(2)],
            limits: Arc::from([limit]),
            pixels: 640 * 360,
            restart: None,
            needs_empty_proof: true,
            allow_sampled: true,
            prefer_direct_compact: false,
        };
        let mut pool =
            AsyncPatternBounds::new(1, width, Arc::new(Bands::new(width)), Vec::new(), None);
        let mut after = |number| {
            pre_scan_job(&pool.shared, job(number), &mut pool.caller_scratch);
            let newest = &pool.shared.newest_part;
            [
                pool.shared.part_of_the_lines_first.load(Ordering::Relaxed),
                u64::from(newest.after_too_little.load(Ordering::Relaxed)),
            ]
        };
        // Scans that read part of the lines first, and searches that followed the frame before. The
        // second search of a frame does neither: it follows the first.
        assert_eq!(after(1), [1, 0]);
        assert_eq!(after(2), [1, 1]);
    }

    #[test]
    fn what_a_search_needed_follows_from_what_it_found() {
        let calm = PreScanned::UnderCovered {
            present: None,
            unsampled_exact: false,
        };
        let map = PreScanned::MappedZero(crate::pattern::Dropped::default());
        let part = Reading::PartFirst;
        assert_eq!(part.needed(&[&calm, &calm], false), Reading::PartFirst);
        assert_eq!(part.needed(&[&calm, &calm], true), Reading::EveryLine);
        assert_eq!(part.needed(&[&calm, &map], true), Reading::Map);
        // Nobody knows whether part of the lines would have been enough.
        assert_eq!(
            Reading::EveryLine.needed(&[&calm], false),
            Reading::EveryLine
        );
    }

    #[test]
    fn a_replacement_worker_reuses_the_returned_scratch() {
        let pool = AsyncPatternBounds::new(2, 16, Arc::new(Bands::new(16)), Vec::new(), None);
        let shared = &pool.shared;
        let job = |number| PreScanJob {
            number,
            timestamp: Timestamp {
                pts: i64::from(number),
                time_base: TimeBase::new(1, 25).unwrap(),
            },
            offered_end: None,
            snapshots: Vec::new(),
            plans: Vec::new(),
            limits: Arc::from([]),
            pixels: 256,
            restart: None,
            needs_empty_proof: false,
            allow_sampled: false,
            prefer_direct_compact: false,
        };
        // Hold both workers before either runs. The third job must wait.
        let mut first = shared.enqueue(job(1)).0.unwrap();
        let second = shared.enqueue(job(2)).0.unwrap();
        assert!(shared.enqueue(job(3)).0.is_none());
        first.prescan.dot_rows.push(42);
        drain_worker(shared, &pool.bands, first);
        let replacement = shared.enqueue(job(4)).0.unwrap();
        assert_eq!(replacement.prescan.dot_rows, [42]);
        assert!(shared.enqueue(job(5)).0.is_none());
        drain_worker(shared, &pool.bands, second);
        drain_worker(shared, &pool.bands, replacement);
        let completed: Vec<_> = pool.rx.try_iter().map(|out| out.number).collect();
        assert_eq!(completed, [1, 2, 3, 4, 5]);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test comparing bitmask tracker against exact scalar reference across shapes"
    )]
    fn bitmask_advance_block_changed_and_skip_masks_match_scalar_reference() {
        use super::{BAND_ROWS, StageCleanGroups, TemporalPatternTracker};

        fn scalar_advance(
            width: usize,
            height: usize,
            block_cols: usize,
            block_rows: usize,
            last_group_changed: &mut [Vec<u32>; 4],
            frame: u32,
            block_changed: &[[u64; 4]],
        ) {
            let w_end = width - 1;
            let h_end = height - 1;
            for (by, words) in block_changed.iter().enumerate().take(block_rows) {
                if (words[0] | words[1] | words[2] | words[3]) == 0 {
                    continue;
                }
                last_group_changed[0][by] = frame;
                let y0 = by * BAND_ROWS;
                let y1 = (y0 + BAND_ROWS - 1).min(h_end);
                for (wi, &word) in words.iter().enumerate() {
                    let mut m = word;
                    while m != 0 {
                        let bit = m.trailing_zeros() as usize;
                        m &= m - 1;
                        let bx = wi * 64 + bit;
                        if bx >= block_cols {
                            break;
                        }
                        last_group_changed[1][bx] = frame;
                        let x0 = bx * BAND_ROWS;
                        let x1 = (x0 + BAND_ROWS - 1).min(w_end);
                        let dl0 = (x0 + y0) / BAND_ROWS;
                        let dl1 = (x1 + y1) / BAND_ROWS;
                        last_group_changed[3][dl0..=dl1].fill(frame);
                        if x1 >= y0 {
                            let dr0 = x0.saturating_sub(y1) / BAND_ROWS;
                            let dr1 = (x1 - y0) / BAND_ROWS;
                            last_group_changed[2][dr0..=dr1].fill(frame);
                        }
                        if y1 > x0 {
                            let dr0 = (w_end + y0.saturating_sub(x1).max(1)) / BAND_ROWS;
                            let dr1 = (w_end + (y1 - x0)) / BAND_ROWS;
                            last_group_changed[2][dr0..=dr1].fill(frame);
                        }
                    }
                }
            }
        }

        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next_u64 = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };

        for &(width, height) in &[
            (1920, 1080),
            (1280, 720),
            (64, 64),
            (65, 65),
            (79, 49),
            (32, 96),
            (97, 17),
            (16, 16),
            (48, 81),
        ] {
            let mut tracker = TemporalPatternTracker::new(width, height);
            let counts = StageCleanGroups::group_counts(width, height);
            let mut expected = [
                vec![0_u32; counts[0]],
                vec![0_u32; counts[1]],
                vec![0_u32; counts[2]],
                vec![0_u32; counts[3]],
            ];
            let block_cols = width.div_ceil(BAND_ROWS);
            let block_rows = height.div_ceil(BAND_ROWS);
            for frame in 1..=12_u32 {
                let mut block_changed = vec![[0_u64; 4]; block_rows];
                for words in &mut block_changed {
                    match frame % 4 {
                        0 => *words = [u64::MAX; 4], // dense all-changed frame
                        1 => {
                            // sparse single bits (within valid `0..block_cols`)
                            let bx = usize::try_from(next_u64() % (block_cols as u64)).unwrap();
                            words[bx / 64] |= 1_u64 << (bx % 64);
                        }
                        2 => {
                            // random density (masked to valid `0..block_cols`)
                            for (wi, w) in words.iter_mut().enumerate() {
                                let start = wi * 64;
                                if start < block_cols {
                                    let rem = block_cols - start;
                                    let mask = if rem >= 64 {
                                        u64::MAX
                                    } else {
                                        (1_u64 << rem) - 1
                                    };
                                    *w = (next_u64() & next_u64()) & mask;
                                }
                            }
                        }
                        _ => {} // unchanged row
                    }
                }
                tracker.advance_block_changed(frame, &block_changed, false);
                scalar_advance(
                    width,
                    height,
                    block_cols,
                    block_rows,
                    &mut expected,
                    frame,
                    &block_changed,
                );
                assert_eq!(
                    tracker.last_group_changed, expected,
                    "mismatch for {width}x{height} at frame {frame}"
                );
                if frame == 3 {
                    let all_clean = StageCleanGroups::all_full(width, height);
                    tracker.record_clean(frame, 0, &all_clean);
                    tracker.record_clean(frame, 1, &all_clean);
                    // Clean at frame 3 with no changes since frame 3 -> skip masks present.
                    assert!(tracker.skip_masks_single(0).is_some());
                    assert!(tracker.skip_masks_pair(0, 1).is_some());
                }
                if frame == 4 {
                    // Frame 4 marked all blocks changed (> max_clean_frame 3) -> O(1) fast-reject!
                    assert_eq!(tracker.all_groups_changed_frame, 4);
                    assert!(tracker.skip_masks_single(0).is_none());
                    assert!(tracker.skip_masks_pair(0, 1).is_none());
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "covers burst threshold gating, ordered drain, and cancel/drop shutdown"
    )]
    fn enqueue_burst_threshold_and_take_next_blocking_drains_in_order() {
        use super::{BoundStageSnapshot, Ordering, StagePreScanPlan, drain_burst_worker};
        use crate::pattern::{Band, BoundPlane};
        use crate::rule_set::{AreaLimit, CriticalDifference};
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 32;
        let height: usize = 32;
        let bands =
            Arc::new(Bands::with_threads(width, core::num::NonZeroUsize::new(6).unwrap()).unwrap());
        let mut pool = AsyncPatternBounds::new(2, width, Arc::clone(&bands), Vec::new(), None);
        assert_eq!(pool.max_in_flight, super::MIN_DEFAULT_IN_FLIGHT);

        let plane = Arc::new(vec![0_u32; width * height]);
        let block_ranges = Arc::new(vec![(0_u32, 0_u32); 4]);
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let crit = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let limits: Arc<[AreaLimit]> = Arc::from([]);

        let make_job = |number: u32| PreScanJob {
            number,
            timestamp: Timestamp {
                pts: i64::from(number),
                time_base: TimeBase::new(1, 30).unwrap(),
            },
            offered_end: None,
            snapshots: vec![BoundStageSnapshot {
                photometry: 0,
                luminance: BoundPlane::Exact(Arc::clone(&plane)),
                block_ranges: Arc::clone(&block_ranges),
                range: (0, 0),
                repeated: false,
                peer_index: None,
            }],
            plans: vec![StagePreScanPlan::Single {
                stage_idx: 0,
                critical: crit,
                band,
                least_pairs: 5,
                checkerboards_exempt: true,
                skip: None,
            }],
            limits: Arc::clone(&limits),
            pixels: (width * height) as u64,
            restart: None,
            needs_empty_proof: false,
            allow_sampled: true,
            prefer_direct_compact: false,
        };

        // Direct enqueue test: burst stays idle below `burst_threshold = (max_concurrent * 3).max(24)`,
        // wakes once queued jobs reach `burst_threshold` (with `max_burst > 0`).
        {
            let test_pool = AsyncPatternBounds::new(3, width, Arc::clone(&bands), Vec::new(), None);
            let s1 = test_pool.shared.enqueue(make_job(1)).0.unwrap();
            let s2 = test_pool.shared.enqueue(make_job(2)).0.unwrap();
            let s3 = test_pool.shared.enqueue(make_job(3)).0.unwrap();
            // Simulate all 3 steady workers popping their jobs while still busy.
            {
                let mut work = test_pool.shared.work.lock().unwrap();
                work.jobs.clear();
            }
            // Queued len 1..=23 (< burst_threshold = 24): must NOT wake burst.
            for n in 4..=26_u32 {
                assert!(test_pool.shared.enqueue(make_job(n)).0.is_none());
            }
            assert_eq!(test_pool.shared.burst_active.load(Ordering::Relaxed), 0);
            // Queued len 24 (== burst_threshold): wakes 1 burst worker.
            let (b1_opt, b1_is_burst) = test_pool.shared.enqueue(make_job(27));
            assert!(b1_is_burst);
            let b1 = b1_opt.unwrap();
            assert_eq!(test_pool.shared.burst_active.load(Ordering::Relaxed), 1);
            // `max_burst == 6 - (3 + 2) == 1`, so job 28 does not spawn another burst worker.
            assert!(test_pool.shared.enqueue(make_job(28)).0.is_none());
            drain_worker(&test_pool.shared, &test_pool.bands, s1);
            drain_worker(&test_pool.shared, &test_pool.bands, s2);
            drain_worker(&test_pool.shared, &test_pool.bands, s3);
            drain_burst_worker(&test_pool.shared, &test_pool.bands, b1);
        }

        // Submit 64 jobs through `submit` and drain in strict order via `take_next_blocking`.
        let total = 64_u32;
        let mut received = Vec::with_capacity(total as usize);
        for n in 1..=total {
            while pool.is_full_for(width * height * 4) {
                if let Some(out) = pool.take_next_blocking() {
                    received.push(out.number);
                }
            }
            pool.submit(make_job(n));
        }
        while let Some(out) = pool.take_next_blocking() {
            received.push(out.number);
        }
        let expected: Vec<u32> = (1..=total).collect();
        assert_eq!(received, expected);

        // Cancel + drop with active queued jobs must terminate immediately with zero hangs.
        let mut cancel_pool = AsyncPatternBounds::new(2, width, bands, Vec::new(), None);
        for n in 1..=24 {
            cancel_pool.submit(make_job(n));
        }
        cancel_pool.cancel();
        let mut count = 0;
        while cancel_pool.take_next_blocking().is_some() {
            count += 1;
        }
        assert_eq!(count, 24);

        // Large-pool (`max_concurrent == 8`, 24 threads) matches the burst/flush limits before the
        // memory change of ADR 0685 (`max_burst == 8`, `flush_max_burst == 8`,
        // `max_in_flight == 64`), drains queued jobs on the calling thread, and returns striped
        // jobs in strict order.
        let (lw, lh) = (160_usize, 96_usize);
        let lband = Band::new(ViewingCondition::Default, 160, 96);
        let lo = 10 * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let hi = 200 * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let striped: Vec<u32> = (0..lw * lh)
            .map(|i| {
                if ((i % lw) / 4).is_multiple_of(2) {
                    hi
                } else {
                    lo
                }
            })
            .collect();
        let striped_plane = Arc::new(striped);
        let lblocks = lw.div_ceil(crate::bands::BAND_ROWS) * lh.div_ceil(crate::bands::BAND_ROWS);
        let striped_blocks = Arc::new(vec![(lo, hi); lblocks]);
        let striped_limits: Arc<[AreaLimit]> = Arc::from([AreaLimit {
            region: crate::rule_set::Region::WholeFrame,
            numerator: 1,
            denominator: 4,
            comparison: crate::rule_set::Comparison::MoreThan,
        }]);
        let make_striped_job = |number: u32| PreScanJob {
            number,
            timestamp: Timestamp {
                pts: i64::from(number),
                time_base: TimeBase::new(1, 30).unwrap(),
            },
            offered_end: None,
            snapshots: vec![BoundStageSnapshot {
                photometry: 0,
                luminance: BoundPlane::Exact(Arc::clone(&striped_plane)),
                block_ranges: Arc::clone(&striped_blocks),
                range: (lo, hi),
                repeated: false,
                peer_index: None,
            }],
            plans: vec![StagePreScanPlan::Single {
                stage_idx: 0,
                critical: crit,
                band: lband,
                least_pairs: 5,
                checkerboards_exempt: true,
                skip: None,
            }],
            limits: Arc::clone(&striped_limits),
            pixels: (lw * lh) as u64,
            restart: None,
            needs_empty_proof: false,
            allow_sampled: true,
            prefer_direct_compact: true,
        };
        let large_bands =
            Arc::new(Bands::with_threads(lw, core::num::NonZeroUsize::new(24).unwrap()).unwrap());
        let mut large_pool = AsyncPatternBounds::new(8, lw, large_bands, Vec::new(), None);
        assert_eq!(large_pool.shared.max_burst, 8);
        assert_eq!(large_pool.shared.flush_max_burst, 8);
        assert_eq!(large_pool.max_in_flight, 64);
        let mut drained_nums = Vec::new();
        for n in 1..=20 {
            while large_pool.is_full_for(lw * lh * 4) {
                if let Some(out) = large_pool.take_next_blocking() {
                    drained_nums.push(out.number);
                }
            }
            large_pool.submit(make_striped_job(n));
        }
        while let Some(out) = large_pool.take_next_blocking() {
            drained_nums.push(out.number);
        }
        large_pool.wait_workers_idle();
        assert_eq!(drained_nums, (1..=20_u32).collect::<Vec<_>>());

        // Calling thread drains a queued job directly in a large pool (`max_concurrent == 8`,
        // 24 threads) when no worker has been spawned for it.
        let caller_bands =
            Arc::new(Bands::with_threads(lw, core::num::NonZeroUsize::new(24).unwrap()).unwrap());
        let mut caller_pool = AsyncPatternBounds::new(8, lw, caller_bands, Vec::new(), None);
        caller_pool
            .shared
            .work
            .lock()
            .unwrap()
            .jobs
            .push_back(make_striped_job(1));
        caller_pool.in_flight = 1;
        caller_pool.next_apply = 1;
        let caller_out = caller_pool
            .take_next_blocking()
            .expect("calling thread must drain queued job in a large pool");
        assert_eq!(caller_out.number, 1);
        assert_eq!(caller_pool.shared.work.lock().unwrap().burst_created, 0);
        assert!(
            caller_pool.caller_scratch.prescan.compact_uses() > 0,
            "large-pool caller scratch must execute the drained job"
        );
    }

    #[test]
    fn run_pre_scan_job_keeps_compact_after_63_calm_frames_and_releases_on_64th() {
        use super::{BoundStageSnapshot, StagePreScanPlan, WorkerScratch, run_pre_scan_job};
        use crate::frame::TimeBase;
        use crate::pattern::{Band, BoundPlane};
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::{AreaLimit, CriticalDifference};
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (160_usize, 96_usize);
        let bands = Arc::new(Bands::new(width));
        let band = Band::new(ViewingCondition::Default, 160, 96);
        let crit = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let (lo, hi) = (
            10 * LUMINANCE_UNITS_PER_CD_M2,
            200 * LUMINANCE_UNITS_PER_CD_M2,
        );
        let striped: Vec<u32> = (0..width * height)
            .map(|i| {
                if ((i % width) / 4).is_multiple_of(2) {
                    hi
                } else {
                    lo
                }
            })
            .collect();
        let blocks =
            width.div_ceil(crate::bands::BAND_ROWS) * height.div_ceil(crate::bands::BAND_ROWS);
        let striped_plane = Arc::new(striped);
        let striped_blocks = Arc::new(vec![(lo, hi); blocks]);
        let calm_plane = Arc::new(vec![0_u32; width * height]);
        let calm_blocks = Arc::new(vec![(0_u32, 0_u32); blocks]);
        let limits: Arc<[AreaLimit]> = Arc::from([AreaLimit {
            region: crate::rule_set::Region::WholeFrame,
            numerator: 1,
            denominator: 4,
            comparison: crate::rule_set::Comparison::MoreThan,
        }]);
        let make_job = |number: u32, active: bool| PreScanJob {
            number,
            timestamp: Timestamp {
                pts: i64::from(number),
                time_base: TimeBase::new(1, 30).unwrap(),
            },
            offered_end: None,
            snapshots: vec![BoundStageSnapshot {
                photometry: 0,
                luminance: BoundPlane::Exact(Arc::clone(if active {
                    &striped_plane
                } else {
                    &calm_plane
                })),
                block_ranges: Arc::clone(if active {
                    &striped_blocks
                } else {
                    &calm_blocks
                }),
                range: if active { (lo, hi) } else { (0, 0) },
                repeated: false,
                peer_index: None,
            }],
            plans: vec![StagePreScanPlan::Single {
                stage_idx: 0,
                critical: crit,
                band,
                least_pairs: 5,
                checkerboards_exempt: true,
                skip: None,
            }],
            limits: Arc::clone(&limits),
            pixels: (width * height) as u64,
            restart: None,
            needs_empty_proof: false,
            allow_sampled: true,
            prefer_direct_compact: true,
        };

        let pool = AsyncPatternBounds::new(1, width, bands, Vec::new(), None);
        let mut scratch = WorkerScratch::new(width);
        run_pre_scan_job(&pool.shared, make_job(1, true), &mut scratch);
        assert!(scratch.prescan.has_compact());
        assert_eq!(scratch.compact_idle, 0);

        for n in 2..=64_u32 {
            run_pre_scan_job(&pool.shared, make_job(n, false), &mut scratch);
        }
        assert!(scratch.prescan.has_compact());
        assert_eq!(scratch.compact_idle, 63);

        run_pre_scan_job(&pool.shared, make_job(65, false), &mut scratch);
        assert!(!scratch.prescan.has_compact());
        assert_eq!(scratch.compact_idle, 0);
    }

    /// The search of one frame of 1280×720 pixels, whose luminance is `plane`.
    fn job_for_plane(number: u32, plane: &Arc<Vec<u32>>) -> PreScanJob {
        use super::{BoundStageSnapshot, StagePreScanPlan};
        use crate::bands::BAND_ROWS;
        use crate::frame::TimeBase;
        use crate::pattern::{Band, BoundPlane};
        use crate::rule_set::{AreaLimit, Comparison, CriticalDifference, Region};
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (1280_usize, 720_usize);
        let blocks: Vec<(u32, u32)> = (0..height.div_ceil(BAND_ROWS))
            .flat_map(|row| (0..width.div_ceil(BAND_ROWS)).map(move |column| (row, column)))
            .map(|(row, column)| {
                let values = (row * BAND_ROWS..((row + 1) * BAND_ROWS).min(height))
                    .flat_map(|y| &plane[y * width + column * BAND_ROWS..][..BAND_ROWS]);
                values.fold((u32::MAX, 0), |(low, high), &value| {
                    (low.min(value), high.max(value))
                })
            })
            .collect();
        let range = blocks.iter().fold((u32::MAX, 0), |range, block| {
            (range.0.min(block.0), range.1.max(block.1))
        });
        PreScanJob {
            number,
            timestamp: Timestamp {
                pts: i64::from(number),
                time_base: TimeBase::new(1, 30).unwrap(),
            },
            offered_end: None,
            snapshots: vec![BoundStageSnapshot {
                photometry: 0,
                luminance: BoundPlane::Exact(Arc::clone(plane)),
                block_ranges: Arc::new(blocks),
                range,
                repeated: false,
                peer_index: None,
            }],
            plans: vec![StagePreScanPlan::Single {
                stage_idx: 0,
                critical: CriticalDifference {
                    least_change_cd_m2: 20,
                    darker_state_below_cd_m2: Some(160),
                    bright_state_contrast: None,
                },
                band: Band::new(ViewingCondition::Default, 1280, 720),
                least_pairs: 5,
                checkerboards_exempt: true,
                skip: None,
            }],
            limits: Arc::from([AreaLimit {
                region: Region::WholeFrame,
                numerator: 1,
                denominator: 4,
                comparison: Comparison::MoreThan,
            }]),
            pixels: (width * height) as u64,
            restart: None,
            needs_empty_proof: false,
            allow_sampled: false,
            prefer_direct_compact: false,
        }
    }

    /// The luminance of a frame of 1280×720 pixels: still for `kind` 0, and otherwise stripes of a
    /// drawn width and direction, noise, or both next to each other.
    fn drawn_plane(kind: u32, random: &mut impl FnMut() -> u32) -> Arc<Vec<u32>> {
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let stripe = 1 + random() % 9;
        let across = [(1, 0), (0, 1), (1, 1)][random() as usize % 3];
        let edge = random() % 1280;
        let plane = (0..720_u32).flat_map(|y| (0..1280_u32).map(move |x| (x, y)));
        let light = plane.map(|(x, y)| {
            let striped = ((x * across.0 + y * across.1) / stripe).is_multiple_of(2);
            let noisy = random().is_multiple_of(2);
            match kind {
                0 => false,
                1 => striped,
                2 => noisy,
                _ => (x < edge && striped) || (x >= edge && noisy),
            }
        });
        let of = |light| LUMINANCE_UNITS_PER_CD_M2 * if light { 200 } else { 10 };
        Arc::new(light.map(of).collect())
    }

    fn random_numbers(mut seed: u32) -> impl FnMut() -> u32 {
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed >> 3
        }
    }

    fn large_lists(scratch: &super::WorkerScratch) -> bool {
        let lines = scratch.prescan.bound_lines.as_ref();
        lines.expect("a scan ran").has_large_edge_lists()
    }

    #[test]
    fn a_worker_drops_the_edge_lists_of_a_busy_frame() {
        use super::{EDGE_LISTS_FRAMES, WorkerScratch, run_pre_scan_job};
        let mut random = random_numbers(702);
        let (busy, calm) = (drawn_plane(2, &mut random), drawn_plane(0, &mut random));
        let pool = AsyncPatternBounds::new(1, 1280, Arc::new(Bands::new(1280)), Vec::new(), None);

        let mut scratch = WorkerScratch::new(1280);
        run_pre_scan_job(&pool.shared, job_for_plane(1, &busy), &mut scratch);
        assert!(large_lists(&scratch), "the frame must fill long lists");
        for number in 2..EDGE_LISTS_FRAMES {
            run_pre_scan_job(&pool.shared, job_for_plane(number, &calm), &mut scratch);
        }
        assert!(
            large_lists(&scratch),
            "new lists for each frame would cost time"
        );
        let last = job_for_plane(EDGE_LISTS_FRAMES, &calm);
        run_pre_scan_job(&pool.shared, last, &mut scratch);
        assert!(!large_lists(&scratch));
    }

    /// A worker without work may wait for the rest of the video. It can also start and find that
    /// another thread took the work.
    #[test]
    fn a_worker_without_work_drops_its_edge_lists() {
        use super::{Ordering, WorkerScratch, drain_burst_worker, drain_worker, run_pre_scan_job};
        let busy = drawn_plane(2, &mut random_numbers(702));
        let mut pool =
            AsyncPatternBounds::new(1, 1280, Arc::new(Bands::new(1280)), Vec::new(), None);
        for (burst, work_is_left) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut scratch = WorkerScratch::new(1280);
            run_pre_scan_job(&pool.shared, job_for_plane(1, &busy), &mut scratch);
            assert!(large_lists(&scratch), "the frame must fill long lists");
            if work_is_left {
                let job = job_for_plane(2, &busy);
                pool.shared.work.lock().unwrap().jobs.push_back(job);
            }
            if burst {
                pool.shared.burst_active.fetch_add(1, Ordering::Relaxed);
                drain_burst_worker(&pool.shared, &pool.bands, scratch);
            } else {
                drain_worker(&pool.shared, &pool.bands, scratch);
            }
            let mut work = pool.shared.work.lock().unwrap();
            let waiting = if burst {
                work.burst_idle.pop()
            } else {
                work.idle.pop()
            };
            let scratch = waiting.expect("the worker ran out of work");
            assert!(!large_lists(&scratch), "{burst} {work_is_left}");
        }

        // The calling thread has no work once it took the last result.
        let next = job_for_plane(pool.next_apply, &busy);
        run_pre_scan_job(&pool.shared, next, &mut pool.caller_scratch);
        assert!(large_lists(&pool.caller_scratch));
        pool.in_flight = 1;
        assert!(pool.take_next_blocking().is_some());
        assert!(!large_lists(&pool.caller_scratch));
    }

    /// Both ways see the same frames, some of them twice in a row in the same buffer.
    #[test]
    fn a_search_finds_the_same_after_the_edge_lists_were_dropped() {
        use super::{WorkerScratch, run_pre_scan_job};
        let mut random = random_numbers(859);
        let pool = AsyncPatternBounds::new(1, 1280, Arc::new(Bands::new(1280)), Vec::new(), None);
        let mut keeps = WorkerScratch::new(1280);
        let mut drops = WorkerScratch::new(1280);
        let mut plane = drawn_plane(1, &mut random);
        let mut kinds = std::collections::BTreeSet::new();
        for number in 0..60 {
            if number % 4 != 3 {
                let kind = random() % 4;
                plane = drawn_plane(kind, &mut random);
            }
            let found = [&mut keeps, &mut drops].map(|scratch| {
                scratch.edge_lists_frames = 0;
                run_pre_scan_job(&pool.shared, job_for_plane(number, &plane), scratch);
                let out = pool.rx.try_recv().expect("the search is done");
                format!("{:?}", out.prescanned)
            });
            assert_eq!(found[0], found[1], "frame {number}");
            // The name of the result, without what it holds.
            kinds.insert(found[0].split(['(', ' ']).nth(1).map(str::to_owned));
            if let Some(lines) = drops.prescan.bound_lines.as_mut() {
                lines.drop_edge_lists();
            }
        }
        assert!(kinds.len() > 1, "the frames must differ in what is found");
    }

    #[test]
    fn inline_bitset_and_compact_skip_masks_handle_inline_and_heap_fallback_identically() {
        use super::{InlineBitset, StageCleanGroups, TemporalPatternTracker, empty_skip_masks};

        // Direct InlineBitset verification across <= 256 (Inline) and > 256 (Heap).
        for &(len, expect_inline) in &[
            (0, true),
            (68, true),
            (188, true),
            (256, true),
            (257, false),
            (750, false),
        ] {
            let mut bs = InlineBitset::new(len);
            assert_eq!(matches!(bs, InlineBitset::Inline { .. }), expect_inline);
            assert_eq!(bs.len(), len);
            let mut expected = vec![false; len];
            for idx in (0..len).step_by(7) {
                bs.set(idx);
                expected[idx] = true;
            }
            if len > 0 {
                bs.set(len - 1);
                expected[len - 1] = true;
            }
            for (idx, &exp) in expected.iter().enumerate() {
                assert_eq!(bs.get(idx), exp, "len={len} idx={idx}");
            }
            let mut out = vec![true; 512]; // pre-dirtied scratch
            bs.write_bools(&mut out);
            assert_eq!(out, expected);
        }

        // End-to-end CompactSkipMasks materialization for both 1080p (inline <= 256) and
        // 4K (diag = 375 > 256, heap fallback), covering Single and Pair + cached sampled_spx.
        let mut scratch = empty_skip_masks();
        for &(width, height, expect_diag_inline) in &[(1920, 1080, true), (3840, 2160, false)] {
            let mut tracker = TemporalPatternTracker::new(width, height);
            let mut clean_a = StageCleanGroups::new(width, height);
            let mut clean_b = StageCleanGroups::new(width, height);
            let c = StageCleanGroups::group_counts(width, height);
            assert_eq!(c[2] <= 256, expect_diag_inline);

            // Populate full, sampled, cached sampled_spx (both 0 and non-zero), and no_row_plateau.
            for (d, &count) in c.iter().enumerate() {
                clean_a.full[d].set(0);
                clean_b.full[d].set(0);
                let last = count - 1;
                clean_a.sampled[d].set(last);
                clean_b.sampled[d].set(last);
                if count > 3 {
                    clean_a.push_sampled_spx(d, 2, 17);
                    clean_b.push_sampled_spx(d, 2, 29);
                    clean_a.sampled[d].set(3);
                    clean_b.push_sampled_spx(d, 3, 41);
                }
            }
            clean_a.no_row_plateau.set(1);
            clean_b.no_row_plateau.set(1);
            assert_eq!(clean_a.full[2].is_inline(), expect_diag_inline);
            tracker.record_clean(5, 0, &clean_a);
            tracker.record_clean(5, 1, &clean_b);

            let single = tracker.skip_masks_single(0).expect("single masks");
            assert_eq!(
                matches!(single.full[2], InlineBitset::Inline { .. }),
                expect_diag_inline
            );
            single.materialize_into(&mut scratch);
            assert_eq!(scratch.sampled_spx.len(), 1);
            for (d, &count) in c.iter().enumerate() {
                let last = count - 1;
                assert!(scratch.full[d][0]);
                assert!(scratch.sampled[d][0]);
                assert!(scratch.sampled[d][last]);
                assert_eq!(scratch.sampled_spx[0][d][0], Some(0));
                assert_eq!(scratch.sampled_spx[0][d][last], Some(0));
                assert_eq!(scratch.sampled_spx[0][d][2], Some(17));
                assert_eq!(scratch.sampled_spx[0][d][3], Some(0));
                assert_eq!(scratch.sampled_spx[0][d][1], None);
            }
            assert!(scratch.no_row_plateau[0]);
            assert!(scratch.no_row_plateau[1]);
            assert!(!scratch.no_row_plateau[2]);

            let pair = tracker.skip_masks_pair(0, 1).expect("pair masks");
            pair.materialize_into(&mut scratch);
            assert_eq!(scratch.sampled_spx.len(), 2);
            for (d, &count) in c.iter().enumerate() {
                let last = count - 1;
                assert!(scratch.full[d][0]);
                assert!(scratch.sampled[d][last]);
                assert!(!scratch.sampled[d][3]); // only stage a was sampled-clean at 3
                assert_eq!(scratch.sampled_spx[0][d][2], Some(17));
                assert_eq!(scratch.sampled_spx[1][d][2], Some(29));
                assert_eq!(scratch.sampled_spx[0][d][3], Some(0));
                assert_eq!(scratch.sampled_spx[1][d][3], Some(41));
            }
            assert!(scratch.no_row_plateau[0]);
            assert!(scratch.no_row_plateau[1]);
            assert!(!scratch.no_row_plateau[2]);
        }
    }

    #[test]
    fn wave228c_submit_batch_and_single_record_clean_groups() {
        use super::{AsyncPatternBounds, PreScanJob, StageCleanGroups};
        use crate::bands::Bands;
        use crate::frame::{TimeBase, Timestamp};
        use std::num::NonZeroUsize;
        use std::sync::Arc;

        // Verify `StageCleanGroups::all_full` sets exact bit counts for both inline and heap sizes.
        for &(w, h, expect_inline) in &[(1920, 1080, true), (3840, 2160, false)] {
            let cg = StageCleanGroups::all_full(w, h);
            let counts = StageCleanGroups::group_counts(w, h);
            assert_eq!(cg.full[2].is_inline(), expect_inline);
            for (d, &cnt) in counts.iter().enumerate() {
                let mut seen = 0_usize;
                cg.full[d].for_each_set(|gi| {
                    assert!(gi < cnt, "bit index {gi} out of range {cnt}");
                    seen += 1;
                });
                assert_eq!(seen, cnt, "dir {d} bit count mismatch");
            }
            let mut plat_seen = 0_usize;
            cg.no_row_plateau.for_each_set(|gi| {
                assert!(gi < counts[0]);
                plat_seen += 1;
            });
            assert_eq!(plat_seen, counts[0]);
        }

        // Verify `submit_batch` + `drain_completed` with `mem::take(&mut done.clean_groups)`
        // delivers every frame in order and never re-visits already-taken clean groups.
        let width = 64_usize;
        let bands = Arc::new(Bands::with_threads(width, NonZeroUsize::new(2).unwrap()).unwrap());
        let mut pool = AsyncPatternBounds::new(2, width, bands, Vec::new(), None);
        let tb = TimeBase::new(1, 24).unwrap();
        let limits: Arc<[crate::rule_set::AreaLimit]> = Arc::from([]);
        let jobs: Vec<PreScanJob> = (1..=16_u32)
            .map(|number| PreScanJob {
                number,
                timestamp: Timestamp {
                    pts: i64::from(number),
                    time_base: tb,
                },
                offered_end: None,
                snapshots: Vec::new(),
                plans: Vec::new(),
                limits: Arc::clone(&limits),
                pixels: 64 * 64,
                restart: None,
                needs_empty_proof: false,
                allow_sampled: false,
                prefer_direct_compact: false,
            })
            .collect();
        pool.submit_batch(jobs);
        // Inject synthetic `clean_groups` on pending items to verify single-take behavior.
        for done in pool.pending.values_mut() {
            done.clean_groups = vec![Some(StageCleanGroups::all_full(width, 64))];
        }
        let mut recorded_first = 0_usize;
        pool.drain_completed(|done| {
            let taken = core::mem::take(&mut done.clean_groups);
            assert_eq!(taken.len(), 1);
            recorded_first += 1;
        });
        assert_eq!(recorded_first, 16);

        let mut recorded_second = 0_usize;
        pool.drain_completed(|_done| {
            recorded_second += 1;
        });
        assert_eq!(
            recorded_second, 0,
            "second drain_completed must not re-record"
        );

        let mut got = Vec::new();
        while let Some(out) = pool.take_next_blocking() {
            assert!(
                out.clean_groups.is_empty(),
                "clean_groups already taken once"
            );
            got.push(out.number);
        }
        assert_eq!(got, (1..=16_u32).collect::<Vec<_>>());
    }

    #[test]
    fn default_queue_fits_full_batch_while_previous_in_flight_across_thread_counts() {
        use super::super::Analyzer;
        use super::super::batch_all6::ALL6_MAX_BATCH_FRAMES;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{BitDepth, FieldOrder, FrameFormat};
        use crate::rule_set::{ITU_R_BT1702_3, OFCOM_ANNEX_1, RULE_SETS};
        use crate::viewing_condition::ViewingCondition;
        use core::num::NonZeroUsize;

        let hd_quant_bytes = 1920 * 1080 * 4;
        for (threads, workers, expected_cap) in [
            (4, 2, 48),
            (8, 4, 48),
            (12, 6, 48),
            (16, 5, 48),
            (16, 8, 64),
            (24, 8, 64),
        ] {
            let bands =
                Arc::new(Bands::with_threads(1920, NonZeroUsize::new(threads).unwrap()).unwrap());
            let mut pool = AsyncPatternBounds::new(workers, 1920, bands, Vec::new(), None);
            assert_eq!(
                pool.max_frames_for(hd_quant_bytes),
                expected_cap,
                "1080p queue must match pre-ADR-0685 cap for threads={threads}, workers={workers}"
            );
            assert!(
                pool.max_frames_for(hd_quant_bytes) >= ALL6_MAX_BATCH_FRAMES * 2 + 4,
                "1080p queue must hold two full batches plus reserve for threads={threads}, workers={workers}"
            );
            pool.in_flight = ALL6_MAX_BATCH_FRAMES;
            pool.in_flight_bytes = ALL6_MAX_BATCH_FRAMES * hd_quant_bytes;
            assert!(
                pool.remaining_capacity_for(hd_quant_bytes) >= ALL6_MAX_BATCH_FRAMES,
                "a full All-6 batch must fit while the previous batch is still in flight (threads={threads}, workers={workers})"
            );
        }

        // Larger pictures scale down strictly within the 512 MiB luminance ceiling (minimum 1).
        let bands_8 = Arc::new(Bands::with_threads(1920, NonZeroUsize::new(24).unwrap()).unwrap());
        let pool_8 = AsyncPatternBounds::new(8, 1920, bands_8, Vec::new(), None);
        let uhd_4k = pool_8.max_frames_for(3840 * 2160 * 4);
        assert_eq!(uhd_4k, 16);
        assert!(uhd_4k * 3840 * 2160 * 4 <= super::MAX_IN_FLIGHT_LUM_BYTES);
        let uhd_8k = pool_8.max_frames_for(7680 * 4320 * 4);
        assert_eq!(uhd_8k, 4);
        assert!(uhd_8k * 7680 * 4320 * 4 <= super::MAX_IN_FLIGHT_LUM_BYTES);
        assert_eq!(pool_8.max_frames_for(15360 * 8640 * 4), 1);

        // Production analyzers report caps matching actual plane representation and photometries:
        // All-6 SDR (4 B/px), Ofcom SDR with width % 64 == 0 (2 B/px), Ofcom SDR with non-compact
        // width (4 B/px exact), and ITU-R + Ofcom SDR (8 B/px exact).
        let analyzer_queue = |rules: &[crate::rule_set::RuleSet], width, height| {
            let format = FrameFormat {
                width,
                height,
                bit_depth: BitDepth::new(8).unwrap(),
                colour: ColourDescription {
                    primaries: Primaries::Bt709,
                    transfer: Transfer::SdrVideo,
                    matrix: Matrix::Bt709,
                    range: Range::Narrow,
                },
                field_order: FieldOrder::Progressive,
            };
            let mut a = Analyzer::new(rules, ViewingCondition::Default, format).unwrap();
            a.enable_async_pattern_bounds(8);
            a.enable_pattern_replay(rules, ViewingCondition::Default);
            a.pattern_queue()
        };
        assert_eq!(analyzer_queue(&RULE_SETS, 1920, 1080), 64);
        assert_eq!(analyzer_queue(&RULE_SETS, 3840, 2160), 16);
        let itur_ofcom_cap = analyzer_queue(&[ITU_R_BT1702_3, OFCOM_ANNEX_1], 3840, 2160);
        assert_eq!(itur_ofcom_cap, 8);
        assert!(itur_ofcom_cap * 3840 * 2160 * 8 <= super::MAX_IN_FLIGHT_LUM_BYTES);
        let ofcom_compact_cap = analyzer_queue(&[OFCOM_ANNEX_1], 3840, 2160);
        assert_eq!(ofcom_compact_cap, 32);
        assert!(ofcom_compact_cap * 3840 * 2160 * 2 <= super::MAX_IN_FLIGHT_LUM_BYTES);
        let ofcom_exact_cap = analyzer_queue(&[OFCOM_ANNEX_1], 3800, 2160);
        assert_eq!(ofcom_exact_cap, 16);
        assert!(ofcom_exact_cap * 3800 * 2160 * 4 <= super::MAX_IN_FLIGHT_LUM_BYTES);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "exercises 4K mixed exact and quantized queue submissions and ordered draining under the 512 MiB cap"
    )]
    fn mixed_exact_and_quantized_queue_enforces_luminance_byte_cap() {
        use super::BoundStageSnapshot;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels};
        use crate::pattern::BoundPlane;
        use crate::photometry::{Photometer, PhotometricModel};
        use core::num::NonZeroUsize;

        let (width, height) = (3840_usize, 2160_usize);
        let pixels = width * height;
        let exact_bytes = pixels * 2 * core::mem::size_of::<u32>();
        let quant_bytes = pixels * 2 * core::mem::size_of::<i16>();
        let bands = Arc::new(Bands::with_threads(64, NonZeroUsize::new(4).unwrap()).unwrap());
        let mut pool = AsyncPatternBounds::new(8, 64, bands, Vec::new(), None);

        // Share two small backing allocations sized to 4K plane lengths to verify exact 4K byte
        // accounting across mixed exact (`u32`) and quantized (`i16`) submissions.
        let exact_plane = Arc::new(vec![0_u32; pixels]);
        let quant_plane = Arc::new(vec![0_i16; pixels]);
        let tiny_format = FrameFormat {
            width: 1,
            height: 1,
            bit_depth: BitDepth::new(8).unwrap(),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let tiny_frame = Arc::new(
            Frame::new(
                tiny_format,
                Timestamp {
                    pts: 0,
                    time_base: TimeBase::new(1, 25).unwrap(),
                },
                Pixels::PackedRgb(vec![0_u16; 3]),
            )
            .unwrap(),
        );
        let photometer = Arc::new(Photometer::new(
            PhotometricModel::OfcomTable,
            tiny_format.bit_depth,
            tiny_format.colour.range,
            tiny_format.colour.primaries,
        ));
        let empty_blocks = Arc::new(Vec::new());
        let make_job = |number: u32, exact: bool| {
            let snap = |photometry, peer_index| BoundStageSnapshot {
                photometry,
                luminance: if exact {
                    BoundPlane::Exact(Arc::clone(&exact_plane))
                } else {
                    BoundPlane::Quantized {
                        q: Arc::clone(&quant_plane),
                        frame: Arc::clone(&tiny_frame),
                        photometer: Arc::clone(&photometer),
                        width,
                        height,
                    }
                },
                block_ranges: Arc::clone(&empty_blocks),
                range: (0, 0),
                repeated: false,
                peer_index,
            };
            PreScanJob {
                number,
                timestamp: Timestamp {
                    pts: i64::from(number),
                    time_base: TimeBase::new(1, 25).unwrap(),
                },
                offered_end: None,
                // Duplicate photometry 0 must not be double-charged.
                snapshots: vec![snap(0, None), snap(1, None), snap(0, Some(0))],
                plans: Vec::new(),
                limits: Arc::from([]),
                pixels: pixels as u64,
                restart: None,
                needs_empty_proof: false,
                allow_sampled: false,
                prefer_direct_compact: false,
            }
        };

        // 8 exact 4K All-6 frames consume 506.25 MiB, leaving room for 0 exact AND 0 quantized.
        for n in 1..=8_u32 {
            assert!(!pool.is_full_for(exact_bytes));
            pool.submit(make_job(n, true));
        }
        assert_eq!(pool.in_flight_bytes, 8 * exact_bytes);
        assert!(pool.is_full_for(exact_bytes));
        assert_eq!(pool.remaining_capacity_for(quant_bytes), 0);

        // Drain 4 exact frames -> 253.125 MiB remains -> room for 8 quantized frames (506.25 MiB).
        for _ in 0..4 {
            assert!(pool.try_take_ready().is_some());
        }
        assert_eq!(pool.in_flight_bytes, 4 * exact_bytes);
        assert_eq!(pool.remaining_capacity_for(exact_bytes), 4);
        assert_eq!(pool.remaining_capacity_for(quant_bytes), 8);

        let quant_batch: Vec<_> = (9..=16_u32).map(|n| make_job(n, false)).collect();
        pool.submit_batch(quant_batch);
        assert_eq!(pool.in_flight_bytes, 4 * exact_bytes + 8 * quant_bytes);
        assert!(pool.in_flight_bytes <= super::MAX_IN_FLIGHT_LUM_BYTES);
        assert!(pool.is_full_for(quant_bytes));
        assert!(pool.is_full_for(exact_bytes));

        while pool.take_next_blocking().is_some() {}
        assert_eq!(pool.in_flight, 0);
        assert_eq!(pool.in_flight_bytes, 0);
        assert!(pool.in_flight_frame_bytes.is_empty());
    }

    /// A frame of 8 bits with the noise of `seed` and stripes, as a scan reads it under the
    /// photometric models of BT.1886 and of Ofcom.
    fn striped_noise(
        [width, height]: [u32; 2],
        subsampling: crate::frame::ChromaSubsampling,
        mut seed: u64,
    ) -> [crate::pattern::BoundPlane; 2] {
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels};
        use crate::pattern::{BoundPlane, quantize_row};
        use crate::photometry::{Photometer, PhotometricModel};

        let format = FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(8).unwrap(),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let time = Timestamp {
            pts: 0,
            time_base: TimeBase::new(1, 25).unwrap(),
        };
        let (width, height) = (width as usize, height as usize);
        let mut noise = |len: usize, level: fn(usize) -> u8| -> Vec<u8> {
            (0..len)
                .map(|at| {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    level(at) + u8::try_from(seed >> 59).unwrap()
                })
                .collect()
        };
        let y = noise(width * height, |at| [30, 190][at / 3 % 2]);
        let (chroma_width, chroma_height) = subsampling.chroma_size(width, height);
        let [cb, cr] = [0, 1].map(|_| noise(chroma_width * chroma_height, |_| 112));
        let pixels = Pixels::PlanarYCbCr8 {
            subsampling,
            y,
            cb,
            cr,
        };
        let frame = Arc::new(Frame::new(format, time, pixels).unwrap());
        [PhotometricModel::Bt1886, PhotometricModel::OfcomTable].map(|model| {
            let photometer = Arc::new(Photometer::new(
                model,
                format.bit_depth,
                format.colour.range,
                format.colour.primaries,
            ));
            let exact = BoundPlane::OracleOnly {
                frame: Arc::clone(&frame),
                photometer: Arc::clone(&photometer),
                width,
                height,
            }
            .materialize_u32(&Bands::new(width));
            let mut q = vec![0; width * height];
            quantize_row(&exact, &mut q);
            BoundPlane::Quantized {
                q: Arc::new(q),
                frame: Arc::clone(&frame),
                photometer,
                width,
                height,
            }
        })
    }

    fn tables_of(
        planes: &[crate::pattern::BoundPlane; 2],
    ) -> Option<crate::photometry::DualPhotoTables> {
        let [first, second] = planes.each_ref().map(|plane| match plane {
            crate::pattern::BoundPlane::Quantized { photometer, .. } => photometer,
            _ => panic!("a plane of 16 bits"),
        });
        crate::photometry::DualPhotoTables::new(first, second)
    }

    fn short_plane(snapshot: &super::BoundStageSnapshot) -> Option<&Arc<Vec<i16>>> {
        match &snapshot.luminance {
            crate::pattern::BoundPlane::Quantized { q, .. } => Some(q),
            _ => None,
        }
    }

    fn snapshots_of(
        planes: &[crate::pattern::BoundPlane; 2],
        photometries: &[usize],
    ) -> Vec<super::BoundStageSnapshot> {
        let snapshot = |&photometry: &usize| super::BoundStageSnapshot {
            photometry,
            luminance: planes[photometry].clone(),
            block_ranges: Arc::new(vec![(0, 255 << 16); planes[0].len()]),
            range: (0, 255 << 16),
            repeated: false,
            peer_index: None,
        };
        photometries.iter().map(snapshot).collect()
    }

    #[test]
    fn a_frame_that_waited_without_its_planes_gets_the_same_ones_again() {
        use crate::frame::ChromaSubsampling;
        use std::sync::Mutex;

        for (size, subsampling) in [
            ([208, 120], ChromaSubsampling::Cs420),
            ([51, 31], ChromaSubsampling::Cs420),
            ([50, 33], ChromaSubsampling::Cs422),
            ([33, 17], ChromaSubsampling::Cs444),
        ] {
            let planes = striped_noise(size, subsampling, 0x0742);
            let pixels = planes[0].len();
            let spares = [0, 1].map(|_| Arc::new(Mutex::new(Vec::new())));
            let pools = spares.iter().map(|spares| (Arc::clone(spares), pixels));
            let width = size[0] as usize;
            let bands = Arc::new(Bands::new(width));
            let pool =
                AsyncPatternBounds::new(1, width, bands, pools.collect(), tables_of(&planes));
            let mut snapshots = snapshots_of(&planes, &[0, 1, 0]);
            let expected: Vec<Vec<i16>> = (snapshots.iter())
                .map(|snap| short_plane(snap).unwrap().to_vec())
                .collect();
            drop(planes);

            pool.shared.give_up_planes(&mut snapshots);
            assert!(snapshots.iter().all(|snap| short_plane(snap).is_none()));
            for spares in &spares {
                let mut spares = spares.lock().unwrap();
                assert_eq!(spares.len(), 1);
                spares[0].fill(7);
            }

            let mut codes = Vec::new();
            pool.shared.make_planes(&mut snapshots, &mut codes);
            for (snap, expected) in snapshots.iter().zip(&expected) {
                assert_eq!(short_plane(snap).unwrap().as_slice(), expected, "{size:?}");
            }
            let [first, _, third] = &snapshots[..] else {
                unreachable!()
            };
            assert!(Arc::ptr_eq(
                short_plane(first).unwrap(),
                short_plane(third).unwrap()
            ));
            assert!(
                spares
                    .iter()
                    .all(|spares| spares.lock().unwrap().is_empty())
            );
        }
    }

    #[test]
    fn a_frame_under_one_photometric_model_keeps_its_plane() {
        let planes = striped_noise([48, 32], crate::frame::ChromaSubsampling::Cs420, 1);
        let bands = Arc::new(Bands::new(48));
        let pool = AsyncPatternBounds::new(1, 48, bands, Vec::new(), tables_of(&planes));
        let mut snapshots = snapshots_of(&planes, &[1, 1]);
        pool.shared.give_up_planes(&mut snapshots);
        assert!(snapshots.iter().all(|snap| short_plane(snap).is_some()));
    }

    #[test]
    fn frames_behind_those_of_one_batch_wait_without_planes_and_get_the_same_scans() {
        use super::{StagePreScanPlan, WAITING_WITH_PLANES};
        use crate::frame::ChromaSubsampling;
        use crate::pattern::Band;
        use crate::rule_set::{AreaLimit, Comparison, CriticalDifference, Region};
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (208_u32, 120_u32);
        let frames = u32::try_from(WAITING_WITH_PLANES).unwrap() + 6;
        let job = |number: u32| {
            let planes = striped_noise([width, height], ChromaSubsampling::Cs420, number.into());
            PreScanJob {
                number,
                timestamp: Timestamp {
                    pts: number.into(),
                    time_base: TimeBase::new(1, 25).unwrap(),
                },
                offered_end: None,
                snapshots: snapshots_of(&planes, &[0, 1]),
                plans: vec![StagePreScanPlan::Single {
                    stage_idx: 1,
                    critical: CriticalDifference {
                        least_change_cd_m2: 20,
                        darker_state_below_cd_m2: None,
                        bright_state_contrast: None,
                    },
                    band: Band::new(ViewingCondition::Default, width, height),
                    least_pairs: 5,
                    checkerboards_exempt: true,
                    skip: None,
                }],
                limits: Arc::from([AreaLimit {
                    region: Region::WholeFrame,
                    numerator: 1,
                    denominator: 4,
                    comparison: Comparison::OrMore,
                }]),
                pixels: u64::from(width * height),
                restart: None,
                needs_empty_proof: false,
                allow_sampled: false,
                prefer_direct_compact: false,
            }
        };
        let [found, expected] = [WAITING_WITH_PLANES, usize::MAX].map(|waiting_with_planes| {
            let tables = tables_of(&striped_noise([width, height], ChromaSubsampling::Cs420, 0));
            let one = core::num::NonZeroUsize::MIN;
            let bands = Arc::new(Bands::with_threads(width as usize, one).unwrap());
            let mut pool = AsyncPatternBounds::new(1, width as usize, bands, Vec::new(), tables);
            pool.waiting_with_planes = waiting_with_planes;
            // No worker starts, so every frame waits until the calling thread scans it.
            pool.shared.work.lock().unwrap().idle.clear();
            pool.submit_batch((1..frames).map(job).collect());
            pool.submit(job(frames));
            for (place, job) in (pool.shared.work.lock().unwrap().jobs.iter()).enumerate() {
                let has_planes = job.snapshots.iter().all(|snap| short_plane(snap).is_some());
                assert_eq!(has_planes, place < waiting_with_planes, "{}", job.number);
            }
            (1..=frames)
                .map(|number| {
                    let done = pool.take_next_blocking().expect("a scan");
                    assert_eq!(done.number, number);
                    let mut snapshots = done.snapshots.iter();
                    assert!(snapshots.all(|snap| short_plane(snap).is_none()));
                    format!("{:?}", done.prescanned)
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(found, expected);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "draws frames and jobs and compares the scans of both kinds of plane"
    )]
    fn a_scan_makes_the_plane_it_reads_from_the_frame() {
        use super::{BoundStageSnapshot, StagePreScanPlan, WorkerScratch, run_pre_scan_job};
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels};
        use crate::pattern::{
            Band, BoundPlane, PreScanScratch, exact_dropped_for_stage, quantize_row,
        };
        use crate::photometry::{DualPhotoTables, Photometer, PhotometricModel};
        use crate::rule_set::{AreaLimit, Comparison, CriticalDifference, Region};
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (208_usize, 120_usize);
        let pixels = width * height;
        let format = FrameFormat {
            width: 208,
            height: 120,
            bit_depth: BitDepth::new(8).unwrap(),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let photometers = [PhotometricModel::Bt1886, PhotometricModel::OfcomTable].map(|model| {
            Arc::new(Photometer::new(
                model,
                format.bit_depth,
                format.colour.range,
                format.colour.primaries,
            ))
        });
        let time = |number: u32| Timestamp {
            pts: i64::from(number),
            time_base: TimeBase::new(1, 25).unwrap(),
        };
        let mut seed = 0x0740_u64;
        let mut below = |limit: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            usize::try_from(seed >> 33).unwrap() % limit
        };
        let band = Band::new(ViewingCondition::Default, 208, 120);
        let critical = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let limits: Arc<[AreaLimit]> = Arc::from([AreaLimit {
            region: Region::WholeFrame,
            numerator: 1,
            denominator: 10,
            comparison: Comparison::OrMore,
        }]);
        let bands = Arc::new(Bands::new(width));
        // Each kind has a pool of its own, because a scan chooses its reading by the scans before it.
        let mut workers = [false, true].map(|_| {
            let tables = DualPhotoTables::new(&photometers[0], &photometers[1]);
            let pool = AsyncPatternBounds::new(1, width, Arc::clone(&bands), Vec::new(), tables);
            (pool, WorkerScratch::new(width))
        });
        let mut found = [0_usize; 3];
        for number in 1..=60_u32 {
            // Even, noisy and striped frames in turn, so a plane left from the last frame shows.
            let (dark, light) = (16 + below(60), 80 + below(155));
            let period = 2 + below(6);
            let kind = below(3);
            let stripes = below(height);
            let y: Vec<u8> = (0..pixels)
                .map(|at| {
                    let value = match kind {
                        0 => dark,
                        1 => dark + below(8),
                        _ if at / width < stripes && (at % width / period) % 2 == 0 => light,
                        _ => dark,
                    };
                    u8::try_from(value).unwrap()
                })
                .collect();
            let mut chroma = || -> Vec<u8> {
                let value = u8::try_from(110 + below(36)).unwrap();
                vec![value; pixels / 4]
            };
            let frame = Arc::new(
                Frame::new(
                    format,
                    time(number),
                    Pixels::PlanarYCbCr8 {
                        y,
                        cb: chroma(),
                        cr: chroma(),
                        subsampling: ChromaSubsampling::Cs420,
                    },
                )
                .unwrap(),
            );
            let exact = photometers
                .each_ref()
                .map(|photometer| crate::pattern::witness_frame(&frame, photometer, &bands));
            let snapshots = |ready: bool| -> Vec<BoundStageSnapshot> {
                (0..2)
                    .map(|photometry| {
                        let plane = &exact[photometry];
                        let (frame, photometer) =
                            (Arc::clone(&frame), Arc::clone(&photometers[photometry]));
                        let luminance = if ready {
                            let mut short = vec![0; pixels];
                            quantize_row(plane, &mut short);
                            BoundPlane::Quantized {
                                q: Arc::new(short),
                                frame,
                                photometer,
                                width,
                                height,
                            }
                        } else {
                            BoundPlane::OracleOnly {
                                frame,
                                photometer,
                                width,
                                height,
                            }
                        };
                        let blocks = (0..height.div_ceil(16) * width.div_ceil(16))
                            .map(|block| {
                                let (row, column) =
                                    (block / width.div_ceil(16), block % width.div_ceil(16));
                                let values = (row * 16..height.min(row * 16 + 16)).flat_map(|y| {
                                    plane[y * width..][column * 16..width.min(column * 16 + 16)]
                                        .iter()
                                        .copied()
                                });
                                (values.clone().min().unwrap(), values.max().unwrap())
                            })
                            .collect();
                        BoundStageSnapshot {
                            photometry,
                            luminance,
                            block_ranges: Arc::new(blocks),
                            range: (*plane.iter().min().unwrap(), *plane.iter().max().unwrap()),
                            repeated: false,
                            peer_index: None,
                        }
                    })
                    .collect()
            };
            // The scans of one photometry or of both, in either order.
            let stages: &[usize] = [&[0_usize, 1][..], &[1, 0], &[0], &[1], &[0, 0]][below(5)];
            let (allow_sampled, prefer_direct_compact) = (below(2) == 0, below(2) == 0);
            let mut scan = |ready: bool| {
                let job = PreScanJob {
                    number,
                    timestamp: time(number),
                    offered_end: None,
                    snapshots: snapshots(ready),
                    plans: stages
                        .iter()
                        .map(|&stage_idx| StagePreScanPlan::Single {
                            stage_idx,
                            critical,
                            band,
                            least_pairs: 5,
                            checkerboards_exempt: true,
                            skip: None,
                        })
                        .collect(),
                    limits: Arc::clone(&limits),
                    pixels: pixels as u64,
                    restart: None,
                    needs_empty_proof: false,
                    allow_sampled,
                    prefer_direct_compact,
                };
                let (pool, scratch) = &mut workers[usize::from(ready)];
                run_pre_scan_job(&pool.shared, job, scratch);
                pool.rx.try_recv().expect("the scans ended")
            };
            let (ready, alone) = (scan(true), scan(false));
            assert_eq!(
                format!("{:?} {:?}", alone.prescanned, alone.clean_groups),
                format!("{:?} {:?}", ready.prescanned, ready.clean_groups),
                "frame {number}"
            );
            for snapshot in &alone.snapshots {
                assert!(
                    matches!(snapshot.luminance, BoundPlane::OracleOnly { .. }),
                    "a frame that was scanned holds no plane"
                );
            }
            found[kind] += usize::from(
                alone
                    .prescanned
                    .iter()
                    .flatten()
                    .any(|scan| !matches!(scan, PreScanned::Empty)),
            );
            for (ready, alone) in ready.snapshots.iter().zip(&alone.snapshots) {
                let dropped = |snapshot: &BoundStageSnapshot| {
                    exact_dropped_for_stage(
                        &snapshot.luminance,
                        width,
                        critical,
                        &band,
                        5,
                        true,
                        &snapshot.block_ranges,
                        snapshot.range,
                        &bands,
                        &mut PreScanScratch::default(),
                        &|_| false,
                    )
                };
                assert_eq!(dropped(alone), dropped(ready), "frame {number}");
            }
        }
        assert!(found[2] > 5, "enough scans found stripes: {found:?}");
    }

    #[test]
    fn stripes_after_even_frames_get_the_report_of_one_thread() {
        use crate::analysis::{ParallelAnalyzer, ParallelOptions, Verdict};
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels};
        use crate::rule_set::RULE_SETS;
        use crate::viewing_condition::ViewingCondition;
        use core::num::NonZeroUsize;

        let (width, height) = (192_usize, 112_usize);
        let format = FrameFormat {
            width: 192,
            height: 112,
            bit_depth: BitDepth::new(8).unwrap(),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let uv_len = (width / 2) * (height / 2);
        let tb = TimeBase::new(1, 25).unwrap();
        let frames: Vec<Frame> = (0_i64..50)
            .map(|pts| {
                let mut y = vec![16_u8; width * height];
                if pts >= 15 {
                    for row in 0..height {
                        for col in (0..width).filter(|c| (c / 3).is_multiple_of(2)) {
                            y[row * width + col] = 235;
                        }
                    }
                }
                let pixels = Pixels::PlanarYCbCr8 {
                    y,
                    cb: vec![120; uv_len],
                    cr: vec![136; uv_len],
                    subsampling: ChromaSubsampling::Cs420,
                };
                Frame::new(format, Timestamp { pts, time_base: tb }, pixels).unwrap()
            })
            .collect();
        let end = Some(Timestamp {
            pts: 50,
            time_base: tb,
        });
        let run = |threads: usize| {
            let mut parallel = ParallelAnalyzer::with_options(
                &RULE_SETS,
                ViewingCondition::Default,
                format,
                ParallelOptions {
                    threads: NonZeroUsize::new(threads).unwrap(),
                    pattern_bounds: true,
                    ..ParallelOptions::default()
                },
            )
            .unwrap();
            assert_eq!(parallel.uses_bounds_pass(), threads > 1);
            parallel
                .feed(|offer| -> Result<(), ()> {
                    for frame in &frames {
                        offer(frame.clone(), None).unwrap();
                    }
                    Ok(())
                })
                .unwrap()
                .unwrap();
            assert_eq!(parallel.primary_mut().frames_in_batches > 0, threads > 1);
            parallel.replay_recent(end, |_, _| {});
            parallel.allow_retry();
            let mut stretches = parallel.replay_stretches(end);
            while !stretches.is_empty() {
                for pos in stretches.into_iter().flat_map(|(a, b)| a..=b) {
                    parallel.replay(pos, &frames[usize::try_from(pos).unwrap()]);
                    if parallel.replay_needs_retry() {
                        break;
                    }
                }
                stretches = parallel.retry_stretches();
            }
            parallel.finish(end).unwrap().expect("resolved analysis")
        };

        let report = run(4);
        assert_eq!(report, run(1));
        assert!(report.results.iter().any(|r| r.verdict == Verdict::Fail));
    }
}
