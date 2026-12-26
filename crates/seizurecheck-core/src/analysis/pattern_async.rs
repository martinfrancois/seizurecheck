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
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    mpsc,
};

use super::replay::Restart;
use crate::bands::{BAND_ROWS, Bands};
use crate::frame::Timestamp;
use crate::pattern::{
    Band, BoundPlane, GroupSkipMasks, PreScanScratch, PreScanned, ScanStep, StageCleanGroups,
    pre_scan_bound_pair, pre_scan_bound_single,
};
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

/// Single-threaded bands and pre-scan buffers kept warm between worker tasks.
struct WorkerScratch {
    bands: Bands,
    prescan: PreScanScratch,
    skip_scratch: GroupSkipMasks,
    /// The newest frame handed in when the large buffers were last freed.
    trimmed_at: u32,
}

impl WorkerScratch {
    fn new(width: usize) -> Self {
        Self {
            bands: Bands::new(width),
            prescan: PreScanScratch::default(),
            skip_scratch: empty_skip_masks(),
            trimmed_at: 0,
        }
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

// A worker owns one scratch set from submission until it returns that set.
// The same lock protects the last pop and the return, so a new job either
// starts a worker or finds one that will still check the queue.
struct Work {
    jobs: VecDeque<PreScanJob>,
    idle: Vec<WorkerScratch>,
    burst_idle: Vec<WorkerScratch>,
    burst_created: usize,
    /// The newest frame handed in.
    newest: u32,
    /// Whether more frames can come, so that a resting worker may keep its large buffers.
    more_to_come: bool,
}

/// For how many frames a resting worker keeps the large buffers that only some frames need. The
/// queue is often empty for a moment. Where each frame needs the buffers, freeing them then would
/// ask the system for the same pages again with the next frame.
const FRAMES_KEPT_WARM: u32 = 128;

impl Work {
    /// Notes that the frames up to `newest` were handed in.
    fn hand_in(&mut self, newest: u32) {
        self.newest = self.newest.max(newest);
        self.more_to_come = true;
    }

    /// Takes a worker back once the queue is empty.
    fn rest(&mut self, scratch: WorkerScratch) {
        self.idle.push(scratch);
        self.trim_resting();
    }

    /// Takes a burst worker back once the queue is empty.
    fn rest_burst(&mut self, scratch: WorkerScratch) {
        if self.burst_idle.len() < MAX_BURST_IDLE {
            self.burst_idle.push(scratch);
        } else {
            self.burst_created = self.burst_created.saturating_sub(1);
        }
        self.trim_resting();
    }

    /// Frees the large buffers of every resting worker that has kept them long enough, also of
    /// those that no later frame wakes.
    fn trim_resting(&mut self) {
        for scratch in self.idle.iter_mut().chain(&mut self.burst_idle) {
            if !self.more_to_come || self.newest - scratch.trimmed_at >= FRAMES_KEPT_WARM {
                scratch.prescan.trim_cold();
                scratch.trimmed_at = self.newest;
            }
        }
    }
}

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
    tx: mpsc::Sender<PreScanOut>,
}

impl SharedState {
    fn enqueue(&self, job: PreScanJob) -> (Option<WorkerScratch>, bool) {
        let mut work = self
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        work.hand_in(job.number);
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
        for job in jobs {
            work.hand_in(job.number);
            work.jobs.push_back(job);
        }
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

/// Dynamic frame-parallel task scheduler + ordered sequencer for pattern bounds on shared [`Bands`].
pub(super) struct AsyncPatternBounds {
    bands: Arc<Bands>,
    shared: Arc<SharedState>,
    rx: mpsc::Receiver<PreScanOut>,
    caller_scratch: WorkerScratch,
    max_in_flight: usize,
    in_flight: usize,
    next_apply: u32,
    pending: BTreeMap<u32, PreScanOut>,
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
    pub(super) fn new(max_concurrent: usize, width: usize, bands: Arc<Bands>) -> Self {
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
        // let up to `threads - 1` Rayon workers run alongside `caller_scratch` so low-core
        // pools (e.g. 4 threads: 1 steady + 2 burst + 1 caller) keep all cores busy without
        // exceeding L3-friendly burst limits on large machines.
        let flush_max_burst = threads
            .saturating_sub(max_concurrent + 1)
            .min(4)
            .max(max_burst);
        let max_in_flight = (max_concurrent * 8).clamp(48, 80);
        let (done_tx, done_rx) = mpsc::channel::<PreScanOut>();
        Self {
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
                    newest: 0,
                    more_to_come: true,
                }),
                cancel: AtomicBool::new(false),
                detailed: AtomicBool::new(false),
                part_of_the_lines_first: AtomicU64::new(0),
                unchanged_lines_known: AtomicU64::new(0),
                unchanged_lines_left_out: AtomicU64::new(0),
                lines_compared: AtomicU64::new(0),
                tx: done_tx,
            }),
            rx: done_rx,
            caller_scratch: WorkerScratch::new(width),
            max_in_flight,
            in_flight: 0,
            next_apply: 1,
            pending: BTreeMap::new(),
        }
    }

    /// Lowers the backpressure cap, so that pattern results trail the committed frames by at
    /// most `frames` however slowly the workers run.
    #[cfg(test)]
    pub(super) fn limit_in_flight(&mut self, frames: usize) {
        self.max_in_flight = frames;
    }

    /// Whether the number of in-flight frames has reached the backpressure cap.
    pub(super) fn is_full(&self) -> bool {
        self.in_flight >= self.max_in_flight
    }

    /// How many additional frames can be submitted before reaching `max_in_flight`.
    pub(super) fn remaining_capacity(&self) -> usize {
        self.max_in_flight.saturating_sub(self.in_flight)
    }

    pub(super) fn detailed(&self, active: bool) {
        self.shared.detailed.store(active, Ordering::Relaxed);
    }

    /// Signals workers to drop remaining queued jobs immediately after a frame becomes unresolved.
    pub(super) fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }

    /// Submits one frame's spatial pre-scan job. Frames with no spatial plans bypass workers.
    pub(super) fn submit(&mut self, job: PreScanJob) {
        self.in_flight += 1;
        if job.plans.is_empty() || self.shared.cancel.load(Ordering::Relaxed) {
            let cancelled = self.shared.cancel.load(Ordering::Relaxed);
            let prescanned = (0..job.snapshots.len()).map(|_| None).collect();
            let clean_groups = (0..job.snapshots.len()).map(|_| None).collect();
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
        for job in jobs {
            self.in_flight += 1;
            if job.plans.is_empty() || cancelled {
                let prescanned = (0..job.snapshots.len()).map(|_| None).collect();
                let clean_groups = (0..job.snapshots.len()).map(|_| None).collect();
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

    /// Frees the large buffers of the resting workers, and of the others once they rest, until
    /// another frame comes.
    pub(super) fn free_large_buffers(&self) {
        let mut work = self
            .shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        work.more_to_come = false;
        work.trim_resting();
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
        while let Ok(done) = self.rx.try_recv() {
            self.pending.insert(done.number, done);
        }
        if let Some(ready) = self.pending.remove(&self.next_apply) {
            self.next_apply += 1;
            self.in_flight -= 1;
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
                pre_scan_job(&self.shared, job, &mut self.caller_scratch);
                continue;
            }
            let Ok(done) = self.rx.recv() else {
                self.in_flight = 0;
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
        let mut work = shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(job) = work.jobs.pop_front() else {
            work.rest(scratch);
            return;
        };
        job
    };
    pre_scan_job(shared, job, &mut scratch);
    let more = {
        let mut work = shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if work.jobs.is_empty() {
            work.rest(scratch);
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
        let mut work = shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(job) = work.jobs.pop_front() else {
            work.rest_burst(scratch);
            shared.burst_active.fetch_sub(1, Ordering::Relaxed);
            return;
        };
        job
    };
    pre_scan_job(shared, job, &mut scratch);
    let more = {
        let mut work = shared
            .work
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if work.jobs.is_empty() {
            work.rest_burst(scratch);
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

#[expect(
    clippy::too_many_lines,
    reason = "the single and paired scans share one scratch area and send one result"
)]
fn pre_scan_job(shared: &SharedState, job: PreScanJob, scratch: &mut WorkerScratch) {
    let width = shared.width;
    let WorkerScratch {
        bands: local_bands,
        prescan: scratch,
        skip_scratch,
        trimmed_at: _,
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
    for plan in job.plans {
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
                    allow_sampled,
                    job.prefer_direct_compact && !allow_sampled,
                    materialized_skip,
                    local_bands,
                    scratch,
                    &exceeds,
                );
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
                    allow_sampled,
                    job.prefer_direct_compact && !allow_sampled,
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

#[cfg(test)]
mod tests {
    use super::{AsyncPatternBounds, Bands, PreScanJob, Timestamp, drain_worker};
    use crate::frame::TimeBase;
    use std::sync::Arc;

    /// A frame of 16 by 16 pixels without a pattern stage.
    fn job(number: u32) -> PreScanJob {
        PreScanJob {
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
        }
    }

    /// Workers that hold a large buffer each, for the frames `numbers`.
    fn with_large_buffers(
        pool: &AsyncPatternBounds,
        numbers: core::ops::RangeInclusive<u32>,
    ) -> Vec<super::WorkerScratch> {
        numbers
            .map(|number| {
                let mut worker = pool.shared.enqueue(job(number)).0.expect("a free worker");
                worker.prescan.dot_rows = vec![1; 100_000];
                worker
            })
            .collect()
    }

    /// How many resting workers hold a large buffer.
    fn large_buffers(pool: &AsyncPatternBounds) -> usize {
        let work = pool.shared.work.lock().expect("no worker panicked");
        let large = |worker: &&super::WorkerScratch| worker.prescan.dot_rows.capacity() > 65_536;
        work.idle
            .iter()
            .chain(&work.burst_idle)
            .filter(large)
            .count()
    }

    #[test]
    fn resting_workers_keep_their_large_buffers_for_some_frames() {
        let pool = AsyncPatternBounds::new(3, 16, Arc::new(Bands::new(16)));
        for worker in with_large_buffers(&pool, 1..=3) {
            drain_worker(&pool.shared, &pool.bands, worker);
        }
        assert_eq!(large_buffers(&pool), 3);
        // One worker takes every later frame. The two that no frame wakes free theirs as well.
        for (number, kept) in [(2, 3), (127, 3), (128, 0)] {
            let worker = pool.shared.enqueue(job(number)).0.expect("a free worker");
            drain_worker(&pool.shared, &pool.bands, worker);
            assert_eq!(large_buffers(&pool), kept, "frame {number}");
        }
    }

    #[test]
    fn no_worker_keeps_a_large_buffer_after_the_last_frame() {
        let pool = AsyncPatternBounds::new(3, 16, Arc::new(Bands::new(16)));
        let mut workers = with_large_buffers(&pool, 1..=3).into_iter();
        let mut end_one = || {
            let worker = workers.next().expect("a worker");
            drain_worker(&pool.shared, &pool.bands, worker);
        };
        end_one();
        end_one();
        assert_eq!(large_buffers(&pool), 2);
        pool.free_large_buffers();
        assert_eq!(large_buffers(&pool), 0);
        // The third one comes to rest later.
        end_one();
        assert_eq!(large_buffers(&pool), 0);
    }

    #[test]
    fn a_replacement_worker_reuses_the_returned_scratch() {
        let pool = AsyncPatternBounds::new(2, 16, Arc::new(Bands::new(16)));
        let shared = &pool.shared;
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
        let mut pool = AsyncPatternBounds::new(2, width, Arc::clone(&bands));
        assert!((48..=80).contains(&pool.max_in_flight));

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
            let test_pool = AsyncPatternBounds::new(3, width, Arc::clone(&bands));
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
            while pool.is_full() {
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
        let mut cancel_pool = AsyncPatternBounds::new(2, width, bands);
        for n in 1..=24 {
            cancel_pool.submit(make_job(n));
        }
        cancel_pool.cancel();
        let mut count = 0;
        while cancel_pool.take_next_blocking().is_some() {
            count += 1;
        }
        assert_eq!(count, 24);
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
        let mut pool = AsyncPatternBounds::new(2, width, bands);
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
}
