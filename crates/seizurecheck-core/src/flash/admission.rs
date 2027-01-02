//! Admission: which transitions of a frame reach the counting stage.
//!
//! Most rule sets count every transition. WCAG 2.3.1 drops the transitions
//! of a fine, balanced pattern, and the Trace Center 2024 proposal counts a
//! transition only when enough of a window changes in step with it.

use std::collections::VecDeque;
use std::ops::Range;

use super::clock::FrameNumber;
use super::detection::{Direction, count_directions};
use super::fine_strip::{self, FIRST_ROW, STRIP_ROWS, Strip};
use super::window::packed::PackedCover;
use super::window::{COARSE_TILE, CoarseTiles, Cover, Integral, TileCoverPlan, TileCoverScratch};
use crate::bands::{BAND_ROWS, Bands};
use crate::rule_set::{AreaLimit, BalanceLimit};
use crate::viewing_condition::Window;

const DIRECTIONS: [Direction; 2] = [Direction::Rising, Direction::Falling];

/// Buffers in which the stages count pixels in windows. They are as large
/// as a frame, so one set serves every stage in turn.
#[derive(Clone, Debug, Default)]
pub(crate) struct Scratch {
    /// The pixels a stage is counting.
    pub(crate) set: Integral,
    /// A second set, for the test that compares two: the fine pattern test
    /// holds the rising transitions in `set` and the falling ones here.
    pub(crate) other_set: Integral,
    /// The window positions whose count passed a test.
    pub(crate) cover: Cover,
    /// The pixels of the frames in step with one, and the windows that hold enough of them, for
    /// `SynchronyGate::decide_one_packed`.
    in_step: Vec<u64>,
    packed_cover: PackedCover,
    /// Reusable bitset planes for `FinePatternFilter` morphological opening (avoids per-frame `mmap`).
    fine_horiz: Vec<u64>,
    fine_eroded: Vec<u64>,
    fine_prefix: Vec<u64>,
    fine_suffix: Vec<u64>,
    /// Reusable row-sized scratch buffers for `solid_block_cover_sparse` (zero per-call heap allocs).
    fine_cur: Vec<u64>,
    fine_tmp: Vec<u64>,
    fine_v_row: Vec<u64>,
    /// Reusable flat `num_bands × tile_w` coarse tile counts (`u16`, max 256 per 16×16 tile)
    /// for `SynchronyGate::decide_one_packed`, eliminating per-band `Vec<u32>` allocations.
    tile_counts_u16: Vec<u16>,
    /// Reusable difference grids and tile state buffer for [`CoarseTiles::classify_tile_cover`].
    tile_cover: TileCoverScratch,
}

static P1B_SYNC_SCRATCH_POOL: std::sync::Mutex<Vec<Scratch>> = std::sync::Mutex::new(Vec::new());

const P1B_SYNC_SCRATCH_POOL_CAP: usize = 6;

/// Drains cached `SynchronyGate` worker [`Scratch`] buffers so Replay does not inherit
/// dead Pass-1 RSS.
pub(crate) fn drain_sync_scratch_pool() {
    let mut guard = P1B_SYNC_SCRATCH_POOL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.clear();
    guard.shrink_to_fit();
}

/// RAII scratch guard for [`SynchronyGate::decide_batch_packed`] worker threads, reusing a
/// bounded shared pool across batches without leaking into `Bands::scratch` across Replay.
struct PooledSyncScratch(Option<Scratch>);

impl PooledSyncScratch {
    #[inline]
    fn checkout() -> Self {
        let val = P1B_SYNC_SCRATCH_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop()
            .unwrap_or_default();
        Self(Some(val))
    }

    #[inline]
    fn as_mut(&mut self) -> &mut Scratch {
        self.0.as_mut().expect("PooledSyncScratch live")
    }
}

impl Drop for PooledSyncScratch {
    fn drop(&mut self) {
        if !std::thread::panicking()
            && let Some(val) = self.0.take()
        {
            let mut guard = P1B_SYNC_SCRATCH_POOL
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.len() < P1B_SYNC_SCRATCH_POOL_CAP {
                guard.push(val);
            }
        }
    }
}

#[inline]
fn swar_pop16(mut x: u64) -> u64 {
    x -= (x >> 1) & 0x5555_5555_5555_5555;
    x = (x & 0x3333_3333_3333_3333) + ((x >> 2) & 0x3333_3333_3333_3333);
    x = (x + (x >> 4)) & 0x0f0f_0f0f_0f0f_0f0f;
    (x + (x >> 8)) & 0x00ff_00ff_00ff_00ff
}

/// Row-outer band tile-count accumulation over packed `u64` transition rows: ORs all
/// `slices` sequentially per row into a stack buffer for L1-prefetched streaming, then
/// accumulates 16-bit SWAR popcounts into `counts` (`4` tiles per `u64` word).
fn fill_band_counts_row_outer(
    slices: &[&[u64]],
    rows: usize,
    words_per_row: usize,
    counts: &mut [u16],
) {
    const CHUNK: usize = 64;
    let mut acc_buf = [0_u64; CHUNK];
    let mut row_buf = [0_u64; CHUNK];
    let mut wi_base = 0_usize;
    while wi_base < words_per_row {
        let wlen = (words_per_row - wi_base).min(CHUNK);
        let acc = &mut acc_buf[..wlen];
        acc.fill(0);
        if let [single] = slices {
            for r in 0..rows {
                let off = r * words_per_row + wi_base;
                for (a, &x) in acc.iter_mut().zip(&single[off..off + wlen]) {
                    *a += swar_pop16(x);
                }
            }
        } else {
            let row_or = &mut row_buf[..wlen];
            for r in 0..rows {
                let off = r * words_per_row + wi_base;
                row_or.copy_from_slice(&slices[0][off..off + wlen]);
                for s in &slices[1..] {
                    for (dst, &src) in row_or.iter_mut().zip(&s[off..off + wlen]) {
                        *dst |= src;
                    }
                }
                for (a, &x) in acc.iter_mut().zip(row_or.iter()) {
                    *a += swar_pop16(x);
                }
            }
        }
        for (i, &a) in acc.iter().enumerate() {
            let base = (wi_base + i) * 4;
            counts[base] = (a & 0xffff) as u16;
            counts[base + 1] = ((a >> 16) & 0xffff) as u16;
            counts[base + 2] = ((a >> 32) & 0xffff) as u16;
            counts[base + 3] = (a >> 48) as u16;
        }
        wi_base += wlen;
    }
}

/// The size of a frame in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameSize {
    pub(crate) width: usize,
    pub(crate) height: usize,
}

/// The test of WCAG 2.3.1 for a fine, balanced pattern, in pixels of the
/// frame. `docs/adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md`
/// decides it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FinePatternFilter {
    /// The side of the smallest square that is not fine.
    pub(crate) block: u32,
    /// The side of the box in which rising and falling transitions are
    /// compared.
    pub(crate) balance_box: u32,
    pub(crate) balance: BalanceLimit,
}

/// `out[i] = a[i] & shr(b, shift)` across a packed row bitset.
fn and_shr(a: &[u64], b: &[u64], shift: usize, out: &mut [u64]) {
    let words = a.len();
    let ws = shift / 64;
    let bs = shift % 64;
    for i in 0..words {
        let shifted = if i + ws >= words {
            0
        } else if bs == 0 {
            b[i + ws]
        } else {
            let lo = b[i + ws] >> bs;
            let hi = if i + ws + 1 < words {
                b[i + ws + 1] << (64 - bs)
            } else {
                0
            };
            lo | hi
        };
        out[i] = a[i] & shifted;
    }
}

/// `out[i] = a[i] | shl(b, shift)` across a packed row bitset.
fn or_shl(a: &[u64], b: &[u64], shift: usize, out: &mut [u64]) {
    let words = a.len();
    let ws = shift / 64;
    let bs = shift % 64;
    for i in 0..words {
        let shifted = if i < ws {
            0
        } else if bs == 0 {
            b[i - ws]
        } else {
            let hi = b[i - ws] << bs;
            let lo = if i > ws {
                b[i - ws - 1] >> (64 - bs)
            } else {
                0
            };
            hi | lo
        };
        out[i] = a[i] | shifted;
    }
}

/// 1D horizontal erosion of width `side >= 2` on a packed row bitset (tail bits `>= width` are 0).
fn erode_row(src: &[u64], dst: &mut [u64], side: usize, cur: &mut [u64], tmp: &mut [u64]) -> bool {
    let words = src.len();
    if side == 4 {
        let mut any = false;
        for i in 0..words {
            let w0 = src[i];
            let w1 = if i + 1 < words { src[i + 1] } else { 0 };
            let a1 = w0 & ((w0 >> 1) | (w1 << 63));
            let next_a1 = if i + 1 < words {
                let w2 = if i + 2 < words { src[i + 2] } else { 0 };
                w1 & ((w1 >> 1) | (w2 << 63))
            } else {
                0
            };
            let h4 = a1 & ((a1 >> 2) | (next_a1 << 62));
            dst[i] = h4;
            any |= h4 != 0;
        }
        return any;
    }
    cur.copy_from_slice(src);
    let mut rem = side;
    let mut step = 1_usize;
    let mut done = 0_usize;
    while rem > 0 {
        if (rem & 1) != 0 {
            if done == 0 {
                dst.copy_from_slice(cur);
            } else {
                and_shr(dst, cur, done, tmp);
                dst.copy_from_slice(tmp);
            }
            done += step;
        }
        rem >>= 1;
        if rem > 0 {
            and_shr(cur, cur, step, tmp);
            cur.copy_from_slice(tmp);
            step <<= 1;
        }
    }
    dst.iter().any(|&w| w != 0)
}

/// 1D horizontal dilation of width `side >= 2` on a packed row bitset.
fn dilate_row(src: &[u64], dst: &mut [u64], side: usize, cur: &mut [u64], tmp: &mut [u64]) {
    let words = src.len();
    if side == 4 {
        for i in 0..words {
            let w0 = src[i];
            let wm1 = if i > 0 { src[i - 1] } else { 0 };
            let v1 = w0 | (w0 << 1) | (wm1 >> 63);
            let prev_v1 = if i > 0 {
                let wm2 = if i > 1 { src[i - 2] } else { 0 };
                wm1 | (wm1 << 1) | (wm2 >> 63)
            } else {
                0
            };
            dst[i] = v1 | (v1 << 2) | (prev_v1 >> 62);
        }
        return;
    }
    cur.copy_from_slice(src);
    let mut rem = side;
    let mut step = 1_usize;
    let mut done = 0_usize;
    while rem > 0 {
        if (rem & 1) != 0 {
            if done == 0 {
                dst.copy_from_slice(cur);
            } else {
                or_shl(dst, cur, done, tmp);
                dst.copy_from_slice(tmp);
            }
            done += step;
        }
        rem >>= 1;
        if rem > 0 {
            or_shl(cur, cur, step, tmp);
            cur.copy_from_slice(tmp);
            step <<= 1;
        }
    }
}

/// Single-threaded sparse-bitset equivalent of `solid_block_cover` operating ONLY on rows
/// `min_row..=max_row`, avoiding 2 MB dense scatter/memset and nested Rayon barriers.
/// Writes the dilated solid-block coverage mask into `cover_out[min_row * words..(max_row + 1) * words]`
/// and returns `true` iff at least one `side × side` solid block exists.
pub(crate) fn solid_block_cover_sparse(
    raw_bits: &[u64],
    min_row: usize,
    max_row: usize,
    frame: FrameSize,
    side: usize,
    scratch: &mut Scratch,
    cover_out: &mut Vec<u64>,
) -> bool {
    let width = frame.width;
    let height = frame.height;
    let words = width.div_ceil(64);
    if side == 0 || max_row < min_row || max_row + 1 - min_row < side || side > width {
        return false;
    }
    let plane_len = height * words;
    if scratch.fine_horiz.len() != plane_len {
        scratch.fine_horiz.resize(plane_len, 0);
    }
    if scratch.fine_eroded.len() != plane_len {
        scratch.fine_eroded.resize(plane_len, 0);
    }
    if cover_out.len() != plane_len {
        cover_out.resize(plane_len, 0);
    }
    if scratch.fine_cur.len() != words {
        scratch.fine_cur.resize(words, 0);
    }
    if scratch.fine_tmp.len() != words {
        scratch.fine_tmp.resize(words, 0);
    }
    if scratch.fine_v_row.len() != words {
        scratch.fine_v_row.resize(words, 0);
    }
    let cur = &mut scratch.fine_cur;
    let tmp = &mut scratch.fine_tmp;
    let mut any_horiz = false;
    for y in min_row..=max_row {
        let src = &raw_bits[y * words..(y + 1) * words];
        let dst = &mut scratch.fine_horiz[y * words..(y + 1) * words];
        if src.iter().any(|&w| w != 0) {
            any_horiz |= erode_row(src, dst, side, cur, tmp);
        } else {
            dst.fill(0);
        }
    }
    if !any_horiz {
        return false;
    }
    let e_start = min_row;
    let e_end = max_row + 1 - side;
    let horiz = scratch.fine_horiz.as_slice();
    let mut any_eroded = false;
    for y in e_start..=e_end {
        let e_row = &mut scratch.fine_eroded[y * words..(y + 1) * words];
        e_row.copy_from_slice(&horiz[y * words..(y + 1) * words]);
        for dy in 1..side {
            let src = &horiz[(y + dy) * words..(y + dy + 1) * words];
            for (d, &s) in e_row.iter_mut().zip(src) {
                *d &= s;
            }
        }
        any_eroded |= e_row.iter().any(|&w| w != 0);
    }
    if !any_eroded {
        return false;
    }
    let eroded = scratch.fine_eroded.as_slice();
    let v_row = &mut scratch.fine_v_row;
    for y in min_row..=max_row {
        let from = y.saturating_sub(side - 1).max(e_start);
        let to = y.min(e_end);
        v_row.fill(0);
        let mut any = false;
        for r in from..=to {
            let src = &eroded[r * words..(r + 1) * words];
            for (d, &s) in v_row.iter_mut().zip(src) {
                *d |= s;
                any |= s != 0;
            }
        }
        let c_row = &mut cover_out[y * words..(y + 1) * words];
        if any {
            dilate_row(v_row, c_row, side, cur, tmp);
        } else {
            c_row.fill(0);
        }
    }
    true
}

/// Exact bitset morphological opening (`side × side` erosion followed by dilation)
/// for pixels where `transitions[i] == Some(direction)`. Returns `None` when no
/// solid `side × side` block exists. Reuses `scratch.fine_*` planes to avoid per-frame `mmap`.
#[expect(
    clippy::too_many_lines,
    reason = "pack + horizontal/vertical erosion + vertical/horizontal dilation with early exits"
)]
fn solid_block_cover<'a>(
    transitions: &[Option<Direction>],
    direction: Direction,
    frame: FrameSize,
    side: usize,
    scratch: &'a mut Scratch,
    bands: &Bands,
) -> Option<&'a [u64]> {
    let width = frame.width;
    let height = frame.height;
    let words = width.div_ceil(64);
    let plane_len = height * words;
    scratch.fine_horiz.resize(plane_len, 0);
    let target = Some(direction);
    // Step 1: pack and horizontally erode per band.
    let jobs: Vec<_> = transitions
        .chunks(BAND_ROWS * width)
        .zip(scratch.fine_horiz.chunks_mut(BAND_ROWS * words))
        .collect();
    let any_horiz = bands
        .run_scratch(
            jobs,
            || (Vec::<u64>::new(), Vec::<u64>::new(), Vec::<u64>::new()),
            |(raw, cur, tmp), (tr_band, h_band)| {
                raw.resize(words, 0);
                cur.resize(words, 0);
                tmp.resize(words, 0);
                let mut any = false;
                for (tr_row, h_row) in tr_band
                    .chunks_exact(width)
                    .zip(h_band.chunks_exact_mut(words))
                {
                    let mut row_any = false;
                    for (word_slot, chunk) in raw.iter_mut().zip(tr_row.chunks(64)) {
                        let bits = super::mask_of(chunk, |&t| t == target);
                        *word_slot = bits;
                        row_any |= bits != 0;
                    }
                    if row_any {
                        any |= erode_row(raw, h_row, side, cur, tmp);
                    } else {
                        h_row.fill(0);
                    }
                }
                any
            },
        )
        .contains(&true);
    if !any_horiz {
        return None;
    }

    // Step 2: 1D vertical erosion `E[y] = AND_{dy=0..side} horiz[y + dy]` for `y <= height - side`.
    let e_rows = height - side + 1;
    scratch.fine_eroded.resize(plane_len, 0);
    if e_rows < height {
        scratch.fine_eroded[e_rows * words..].fill(0);
    }
    let any_eroded = if side <= 8 {
        let horiz_ref = scratch.fine_horiz.as_slice();
        let jobs: Vec<_> = scratch.fine_eroded[..e_rows * words]
            .chunks_mut(BAND_ROWS * words)
            .enumerate()
            .collect();
        bands
            .run(jobs, |(band, e_band)| {
                let r0 = band * BAND_ROWS;
                let mut any = false;
                for (offset, e_row) in e_band.chunks_exact_mut(words).enumerate() {
                    let y = r0 + offset;
                    e_row.copy_from_slice(&horiz_ref[y * words..(y + 1) * words]);
                    for dy in 1..side {
                        let src = &horiz_ref[(y + dy) * words..(y + dy + 1) * words];
                        for (dst, &s) in e_row.iter_mut().zip(src) {
                            *dst &= s;
                        }
                    }
                    any |= e_row.iter().any(|&w| w != 0);
                }
                any
            })
            .contains(&true)
    } else {
        // Van Herk / Gil-Werman prefix/suffix AND in blocks of `side` rows.
        scratch.fine_prefix.resize(plane_len, 0);
        scratch.fine_suffix.resize(plane_len, 0);
        let horiz = &scratch.fine_horiz;
        let prefix = &mut scratch.fine_prefix;
        let suffix = &mut scratch.fine_suffix;
        let eroded = &mut scratch.fine_eroded;
        for y in 0..height {
            let src = &horiz[y * words..(y + 1) * words];
            if y.is_multiple_of(side) {
                prefix[y * words..(y + 1) * words].copy_from_slice(src);
            } else {
                let (prev_part, cur_part) = prefix.split_at_mut(y * words);
                let prev = &prev_part[(y - 1) * words..y * words];
                let cur = &mut cur_part[..words];
                for ((d, &p), &s) in cur.iter_mut().zip(prev).zip(src) {
                    *d = p & s;
                }
            }
        }
        for y in (0..height).rev() {
            let src = &horiz[y * words..(y + 1) * words];
            if y + 1 == height || (y + 1).is_multiple_of(side) {
                suffix[y * words..(y + 1) * words].copy_from_slice(src);
            } else {
                let (cur_part, next_part) = suffix.split_at_mut((y + 1) * words);
                let cur = &mut cur_part[y * words..(y + 1) * words];
                let next = &next_part[..words];
                for ((d, &n), &s) in cur.iter_mut().zip(next).zip(src) {
                    *d = n & s;
                }
            }
        }
        let mut any = false;
        for y in 0..e_rows {
            let e_row = &mut eroded[y * words..(y + 1) * words];
            let s_row = &suffix[y * words..(y + 1) * words];
            let p_row = &prefix[(y + side - 1) * words..(y + side) * words];
            for ((d, &s), &p) in e_row.iter_mut().zip(s_row).zip(p_row) {
                let v = s & p;
                *d = v;
                any |= v != 0;
            }
        }
        any
    };
    if !any_eroded {
        return None;
    }

    // Step 3: 1D vertical dilation `V[y] = OR_{r=y-(side-1)..=y} E[r]` + 1D horizontal dilation.
    if side <= 8 {
        let eroded_ref = scratch.fine_eroded.as_slice();
        let jobs: Vec<_> = scratch
            .fine_horiz
            .chunks_mut(BAND_ROWS * words)
            .enumerate()
            .collect();
        bands.run_scratch(
            jobs,
            || (Vec::<u64>::new(), Vec::<u64>::new(), Vec::<u64>::new()),
            |(v_row, cur, tmp), (band, c_band)| {
                v_row.resize(words, 0);
                cur.resize(words, 0);
                tmp.resize(words, 0);
                let r0 = band * BAND_ROWS;
                for (offset, c_row) in c_band.chunks_exact_mut(words).enumerate() {
                    let y = r0 + offset;
                    let from = y.saturating_sub(side - 1);
                    let to = y.min(e_rows - 1);
                    v_row.fill(0);
                    let mut any = false;
                    for r in from..=to {
                        let src = &eroded_ref[r * words..(r + 1) * words];
                        for (d, &s) in v_row.iter_mut().zip(src) {
                            *d |= s;
                            any |= s != 0;
                        }
                    }
                    if any {
                        dilate_row(v_row, c_row, side, cur, tmp);
                    } else {
                        c_row.fill(0);
                    }
                }
            },
        );
    } else {
        // Van Herk prefix/suffix OR over `eroded[0..height]` (padded with 0 for `r >= e_rows`).
        scratch.fine_prefix.resize(plane_len, 0);
        scratch.fine_suffix.resize(plane_len, 0);
        let eroded = &scratch.fine_eroded;
        let prefix = &mut scratch.fine_prefix;
        let suffix = &mut scratch.fine_suffix;
        for y in 0..height {
            let src = &eroded[y * words..(y + 1) * words];
            if y.is_multiple_of(side) {
                prefix[y * words..(y + 1) * words].copy_from_slice(src);
            } else {
                let (prev_part, cur_part) = prefix.split_at_mut(y * words);
                let prev = &prev_part[(y - 1) * words..y * words];
                let cur = &mut cur_part[..words];
                for ((d, &p), &s) in cur.iter_mut().zip(prev).zip(src) {
                    *d = p | s;
                }
            }
        }
        for y in (0..height).rev() {
            let src = &eroded[y * words..(y + 1) * words];
            if y + 1 == height || (y + 1).is_multiple_of(side) {
                suffix[y * words..(y + 1) * words].copy_from_slice(src);
            } else {
                let (cur_part, next_part) = suffix.split_at_mut((y + 1) * words);
                let cur = &mut cur_part[y * words..(y + 1) * words];
                let next = &next_part[..words];
                for ((d, &n), &s) in cur.iter_mut().zip(next).zip(src) {
                    *d = n | s;
                }
            }
        }
        let prefix_ref = scratch.fine_prefix.as_slice();
        let suffix_ref = scratch.fine_suffix.as_slice();
        let jobs: Vec<_> = scratch
            .fine_horiz
            .chunks_mut(BAND_ROWS * words)
            .enumerate()
            .collect();
        bands.run_scratch(
            jobs,
            || (Vec::<u64>::new(), Vec::<u64>::new(), Vec::<u64>::new()),
            |(v_row, cur, tmp), (band, c_band)| {
                v_row.resize(words, 0);
                cur.resize(words, 0);
                tmp.resize(words, 0);
                let r0 = band * BAND_ROWS;
                for (offset, c_row) in c_band.chunks_exact_mut(words).enumerate() {
                    let y = r0 + offset;
                    let from = y.saturating_sub(side - 1);
                    let p_row = &prefix_ref[y * words..(y + 1) * words];
                    let any = if from / side == y / side {
                        v_row.copy_from_slice(p_row);
                        v_row.iter().any(|&w| w != 0)
                    } else {
                        let s_row = &suffix_ref[from * words..(from + 1) * words];
                        let mut any = false;
                        for ((d, &s), &p) in v_row.iter_mut().zip(s_row).zip(p_row) {
                            let v = s | p;
                            *d = v;
                            any |= v != 0;
                        }
                        any
                    };
                    if any {
                        dilate_row(v_row, c_row, side, cur, tmp);
                    } else {
                        c_row.fill(0);
                    }
                }
            },
        );
    }
    Some(&scratch.fine_horiz)
}

enum DropResult {
    Done(bool),
    NeedRestore([bool; 2]),
}

struct LocalRestoreScratch {
    horiz: Vec<u64>,
    eroded: Vec<u64>,
    raw: Vec<u64>,
    v_row: Vec<u64>,
    c_row: Vec<u64>,
    cur: Vec<u64>,
    tmp: Vec<u64>,
}

impl LocalRestoreScratch {
    fn new(words: usize) -> Self {
        Self {
            horiz: Vec::new(),
            eroded: Vec::new(),
            raw: vec![0_u64; words],
            v_row: vec![0_u64; words],
            c_row: vec![0_u64; words],
            cur: vec![0_u64; words],
            tmp: vec![0_u64; words],
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "direction, full transitions, band hints, band row range, dimensions, local scratch and band output"
)]
#[expect(
    clippy::too_many_lines,
    reason = "the horizontal erosion, vertical erosion and dilating restore of one band share its row ranges and the reused scratch rows"
)]
fn restore_band_local(
    direction: Direction,
    transitions: &[Option<Direction>],
    band_any: Option<&[bool]>,
    r0: usize,
    r1: usize,
    width: usize,
    height: usize,
    side: usize,
    words: usize,
    local: &mut LocalRestoreScratch,
    of_band: &mut [Option<Direction>],
) -> bool {
    let target = Some(direction);
    let e_rows = height - side + 1;
    let e_lo = r0.saturating_sub(side - 1);
    let e_hi_incl = (r1 - 1).min(e_rows - 1);
    if e_lo > e_hi_incl {
        return true;
    }
    let e_count = e_hi_incl - e_lo + 1;
    let h_lo = e_lo;
    let h_end = (e_hi_incl + side).min(height);
    let h_count = h_end - h_lo;
    local.horiz.resize(h_count * words, 0);
    let mut any_horiz = false;
    for offset in 0..h_count {
        let y = h_lo + offset;
        let h_row = &mut local.horiz[offset * words..(offset + 1) * words];
        if band_any.is_some_and(|flags| !flags[y / BAND_ROWS]) {
            h_row.fill(0);
            continue;
        }
        let tr_row = &transitions[y * width..(y + 1) * width];
        let mut row_any = false;
        for (word_slot, chunk) in local.raw.iter_mut().zip(tr_row.chunks(64)) {
            let bits = super::mask_of(chunk, |&t| t == target);
            *word_slot = bits;
            row_any |= bits != 0;
        }
        if row_any {
            any_horiz |= erode_row(&local.raw, h_row, side, &mut local.cur, &mut local.tmp);
        } else {
            h_row.fill(0);
        }
    }
    if !any_horiz {
        return true;
    }
    local.eroded.resize(e_count * words, 0);
    let mut any_eroded = false;
    for eo in 0..e_count {
        let e_row = &mut local.eroded[eo * words..(eo + 1) * words];
        e_row.copy_from_slice(&local.horiz[eo * words..(eo + 1) * words]);
        for dy in 1..side {
            let src = &local.horiz[(eo + dy) * words..(eo + dy + 1) * words];
            for (dst, &s) in e_row.iter_mut().zip(src) {
                *dst &= s;
            }
        }
        any_eroded |= e_row.iter().any(|&w| w != 0);
    }
    if !any_eroded {
        return true;
    }
    let tr_band = &transitions[r0 * width..r1 * width];
    let mut still_dropped = false;
    for (row_offset, (tr_row, out_row)) in tr_band
        .chunks_exact(width)
        .zip(of_band.chunks_exact_mut(width))
        .enumerate()
    {
        let mut row_has_drop = false;
        for ((need, tr_chunk), out_chunk) in local
            .raw
            .iter_mut()
            .zip(tr_row.chunks(64))
            .zip(out_row.chunks(64))
        {
            *need = super::mask_of(tr_chunk, |&t| t == target)
                & super::mask_of(out_chunk, Option::is_none);
            row_has_drop |= *need != 0;
        }
        if !row_has_drop {
            continue;
        }
        let y = r0 + row_offset;
        let from = y.saturating_sub(side - 1) - e_lo;
        let to = y.min(e_rows - 1) - e_lo;
        local.v_row.fill(0);
        let mut any = false;
        for r in from..=to {
            let src = &local.eroded[r * words..(r + 1) * words];
            for (d, &s) in local.v_row.iter_mut().zip(src) {
                *d |= s;
                any |= *d != 0;
            }
        }
        if !any {
            still_dropped = true;
            continue;
        }
        dilate_row(
            &local.v_row,
            &mut local.c_row,
            side,
            &mut local.cur,
            &mut local.tmp,
        );
        for ((&need, &cover), out_chunk) in local
            .raw
            .iter()
            .zip(&local.c_row)
            .zip(out_row.chunks_mut(64))
        {
            still_dropped |= need & !cover != 0;
            let mut restored = need & cover;
            while restored != 0 {
                let bit = restored.trailing_zeros() as usize;
                restored &= restored - 1;
                out_chunk[bit] = target;
            }
        }
    }
    still_dropped
}

fn direction_words(events: &[Option<Direction>], shift: usize) -> (u64, u64) {
    let mut rise = [0u8; 64];
    let mut fall = [0u8; 64];
    for ((a, b), &event) in rise.iter_mut().zip(&mut fall).zip(events) {
        *a = u8::from(event == Some(Direction::Rising));
        *b = u8::from(event == Some(Direction::Falling));
    }
    let r = super::detection::pack_flags_64(&rise, 64) << shift;
    let f = super::detection::pack_flags_64(&fall, 64) << shift;
    (r, f)
}

/// Packed per-band rising and falling transition bitsets (`rows * width.div_ceil(64)` `u64` words each).
pub(crate) type PackedBandBits = (Vec<u64>, Vec<u64>);

/// Result of [`FinePatternFilter::filter_packed_words`].
pub(crate) struct PackedFilterOut {
    pub(crate) dropped_any: bool,
    pub(crate) admitted_any: bool,
    pub(crate) admitted_gradual: bool,
    pub(crate) recorded: Vec<(usize, super::counting::Recorded)>,
    /// Filtered `(rise, fall)` bitsets for bands where at least one pixel was dropped.
    pub(crate) filtered_bands: Vec<Option<PackedBandBits>>,
}

#[inline]
fn extract_window_u64(row_words: &[u64], x0: usize, x1: usize, shift: usize) -> u64 {
    let w0 = x0 >> 6;
    let b0 = x0 & 63;
    let mut bits = row_words[w0] >> b0;
    if b0 != 0 && w0 + 1 < row_words.len() {
        bits |= row_words[w0 + 1] << (64 - b0);
    }
    let len = x1 - x0;
    if len < 64 {
        bits &= (1_u64 << len) - 1;
    }
    bits << shift
}

/// Clears the bits of `gone`, whose first bit is column `left`, in a row of packed words.
#[inline]
fn clear_columns(row_words: &mut [u64], left: usize, gone: u64) {
    let (word, bit) = (left >> 6, left & 63);
    row_words[word] &= !(gone << bit);
    if bit != 0
        && let Some(next) = row_words.get_mut(word + 1)
    {
        *next &= !(gone >> (64 - bit));
    }
}

impl FinePatternFilter {
    /// Whether the filters that test 64 columns at a time have room for the
    /// block and the box. Under the default viewing condition that goes up to
    /// 4096 by 2160 pixels for a wide picture. An upright one of 1440 by 2560
    /// pixels, one of 7680 by 4320 and a screen seen from very near need the
    /// general filter.
    pub(crate) const fn supports_word_filter(self) -> bool {
        self.block <= fine_strip::LARGEST_BLOCK
            && self.balance_box >= 2
            && self.balance_box <= fine_strip::LARGEST_BOX
    }

    /// Whether a transition can be dropped at all. In a block of one pixel
    /// every transition is a solid block.
    const fn can_drop(self) -> bool {
        self.block > 1
    }

    /// The columns beside a strip that the word filters load, and the
    /// columns it tests.
    const fn strip_columns(self) -> (usize, usize) {
        let margin = fine_strip::margin(self.block, self.balance_box);
        (margin, 64 - 2 * margin)
    }

    /// Whether a rising and a falling transition can lie in one box, by the
    /// columns that hold them.
    fn can_meet(self, rising: u64, falling: u64) -> bool {
        fine_strip::can_meet(self.balance_box, rising, falling)
    }

    /// Marks the transitions of a strip that the filter drops, and returns
    /// whether there is one.
    fn dropped_in(self, strip: &Strip, rows: usize, dropped: &mut [u64; BAND_ROWS]) -> bool {
        let sizes = [self.block, self.balance_box];
        fine_strip::dropped_in(sizes, self.balance, strip, rows, dropped)
    }

    /// The rows above and below a band that a block or a box can reach.
    fn strip_reach(self) -> usize {
        (self.block as usize - 1).max(self.balance_box as usize / 2)
    }

    /// Filters one 16-row band of compact 2-bit transition bitsets into a reusable caller-owned
    /// `scratch` buffer (zero heap allocation unless caller chooses to keep it), returning
    /// `(dropped, admitted_any, admitted_gradual)`. When `dropped == true`, `scratch` holds the
    /// exact filtered `(rise, fall)` slices; when `dropped == false`, `scratch` is untouched.
    #[expect(
        clippy::too_many_lines,
        reason = "loading the strips of one band and its neighbours, and clearing what they drop"
    )]
    pub(crate) fn filter_band_packed_bits_into(
        self,
        band: usize,
        packed: &[Option<PackedBandBits>],
        gradual_bits: &[Option<Vec<u64>>],
        both_dirs: bool,
        frame: FrameSize,
        scratch: &mut PackedBandBits,
    ) -> (bool, bool, bool) {
        debug_assert!(self.supports_word_filter());
        let Some((rise_band, fall_band)) = packed[band].as_ref() else {
            return (false, false, false);
        };
        let width = frame.width;
        let height = frame.height;
        let words_per_row = width.div_ceil(64);
        let start = band * BAND_ROWS;
        let rows = BAND_ROWS.min(height - start);
        let mut dropped = false;

        if both_dirs && self.can_drop() {
            let pad = self.strip_reach();
            let (margin, columns) = self.strip_columns();
            let y0 = start.saturating_sub(pad);
            let y1 = (start + rows + pad).min(height);
            let prev_rows = start - y0;
            let next_rows = y1 - (start + rows);
            let prev_band = (prev_rows > 0).then(|| packed[band - 1].as_ref()).flatten();
            let cur_band = (rise_band.as_slice(), fall_band.as_slice());
            let next_band = (next_rows > 0)
                .then(|| packed.get(band + 1).and_then(Option::as_ref))
                .flatten();
            let mut or_up = [0_u64; 64];
            let mut or_down = [0_u64; 64];
            let use_pre_or = words_per_row <= 64;
            let mut any_up_band = 0_u64;
            let mut any_down_band = 0_u64;
            if use_pre_or {
                let mut accum_rows = |r_b: &[u64], f_b: &[u64], r_start: usize, r_end: usize| {
                    let mut off = r_start * words_per_row;
                    for _ in r_start..r_end {
                        for wi in 0..words_per_row {
                            let r = r_b[off + wi];
                            let f = f_b[off + wi];
                            or_up[wi] |= r;
                            or_down[wi] |= f;
                            any_up_band |= r;
                            any_down_band |= f;
                        }
                        off += words_per_row;
                    }
                };
                if let Some((r_b, f_b)) = prev_band {
                    accum_rows(r_b, f_b, BAND_ROWS - prev_rows, BAND_ROWS);
                }
                accum_rows(cur_band.0, cur_band.1, 0, rows);
                if let Some((r_b, f_b)) = next_band {
                    accum_rows(r_b, f_b, 0, next_rows);
                }
            }
            if !use_pre_or || (any_up_band != 0 && any_down_band != 0) {
                for left in (0..width).step_by(columns) {
                    let x0 = left.saturating_sub(margin);
                    let x1 = (left + columns + margin).min(width);
                    let shift = margin + x0 - left;
                    if use_pre_or {
                        let up = extract_window_u64(&or_up[..words_per_row], x0, x1, shift);
                        if up == 0 {
                            continue;
                        }
                        let down = extract_window_u64(&or_down[..words_per_row], x0, x1, shift);
                        if !self.can_meet(up, down) {
                            continue;
                        }
                    }
                    let mut strip = Strip {
                        rising: [0; STRIP_ROWS],
                        falling: [0; STRIP_ROWS],
                    };
                    let mut any_up = 0_u64;
                    let mut any_down = 0_u64;
                    let mut load = |r_b: &[u64], f_b: &[u64], from: usize, to: Range<usize>| {
                        let mut off = from * words_per_row;
                        for row in to {
                            let r =
                                extract_window_u64(&r_b[off..off + words_per_row], x0, x1, shift);
                            let f =
                                extract_window_u64(&f_b[off..off + words_per_row], x0, x1, shift);
                            strip.rising[row] = r;
                            strip.falling[row] = f;
                            any_up |= r;
                            any_down |= f;
                            off += words_per_row;
                        }
                    };
                    let end = FIRST_ROW + rows;
                    if let Some((r_b, f_b)) = prev_band {
                        let to = FIRST_ROW - prev_rows..FIRST_ROW;
                        load(r_b, f_b, BAND_ROWS - prev_rows, to);
                    }
                    load(cur_band.0, cur_band.1, 0, FIRST_ROW..end);
                    if let Some((r_b, f_b)) = next_band {
                        load(r_b, f_b, 0, end..end + next_rows);
                    }
                    if !self.can_meet(any_up, any_down) {
                        continue;
                    }
                    let mut gone = [0_u64; BAND_ROWS];
                    if !self.dropped_in(&strip, rows, &mut gone) {
                        continue;
                    }
                    if !dropped {
                        scratch.0.clear();
                        scratch.0.extend_from_slice(rise_band);
                        scratch.1.clear();
                        scratch.1.extend_from_slice(fall_band);
                        dropped = true;
                    }
                    for (row, &gone) in gone[..rows].iter().enumerate() {
                        if gone != 0 {
                            let words = row * words_per_row..(row + 1) * words_per_row;
                            clear_columns(&mut scratch.0[words.clone()], left, gone);
                            clear_columns(&mut scratch.1[words], left, gone);
                        }
                    }
                }
            }
        }

        let (src_rise, src_fall) = if dropped {
            (scratch.0.as_slice(), scratch.1.as_slice())
        } else {
            (rise_band.as_slice(), fall_band.as_slice())
        };
        let mut band_admitted_gradual = false;
        if let Some(gbits) = gradual_bits.get(band).and_then(Option::as_ref) {
            if dropped {
                for ((&r, &f), &g) in src_rise.iter().zip(src_fall).zip(gbits) {
                    if ((r | f) & g) != 0 {
                        band_admitted_gradual = true;
                        break;
                    }
                }
            } else {
                band_admitted_gradual = true;
            }
        }
        let band_admitted_any = src_rise.iter().zip(src_fall).any(|(&r, &f)| (r | f) != 0);
        (dropped, band_admitted_any, band_admitted_gradual)
    }

    /// Exact equivalent of [`Self::filter_words`] reading compact 2-bit packed per-band
    /// `(rise, fall)` bitsets directly without allocating or scanning a full 2 MB transition plane.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "parallel packed-bitword fine-pattern filter fused with BandRing::record and gradual-origin check"
    )]
    pub(crate) fn filter_packed_words(
        self,
        packed: &[Option<PackedBandBits>],
        gradual_bits: &[Option<Vec<u64>>],
        both_dirs: bool,
        frame: FrameSize,
        bands: &Bands,
        plan: super::counting::BandRecordPlan,
        rings: Vec<super::counting::BandRing<'_>>,
    ) -> PackedFilterOut {
        debug_assert!(self.supports_word_filter());
        let width = frame.width;
        let height = frame.height;
        let words_per_row = width.div_ceil(64);
        let aligned_64 = width.is_multiple_of(64);
        let jobs: Vec<_> = rings.into_iter().enumerate().collect();
        let results = bands.run_scratch(
            jobs,
            || {
                (
                    Vec::<Option<Direction>>::new(),
                    Vec::<u64>::new(),
                    PackedBandBits::default(),
                )
            },
            |(tr_scratch, mask_scratch, filtered), (band, mut ring)| {
                let Some((rise_band, fall_band)) = packed[band].as_ref() else {
                    return (false, false, false, None, None);
                };
                let start = band * BAND_ROWS;
                let rows = BAND_ROWS.min(height - start);
                let len = rows * width;
                let (dropped, band_admitted_any, band_admitted_gradual) = self
                    .filter_band_packed_bits_into(
                        band,
                        packed,
                        gradual_bits,
                        both_dirs,
                        frame,
                        filtered,
                    );
                let out_pair = dropped.then(|| core::mem::take(filtered));
                let (src_rise, src_fall) = match &out_pair {
                    Some((r, f)) => (r.as_slice(), f.as_slice()),
                    None => (rise_band.as_slice(), fall_band.as_slice()),
                };
                let recorded = if aligned_64 {
                    if !band_admitted_any {
                        None
                    } else if let Some(rec) = ring.record_packed_bits(src_rise, src_fall, plan) {
                        Some((band, rec))
                    } else {
                        tr_scratch.clear();
                        tr_scratch.resize(len, None);
                        mask_scratch.clear();
                        mask_scratch.reserve(rows * words_per_row);
                        for row_i in 0..rows {
                            let w_off = row_i * words_per_row;
                            let p_off = row_i * width;
                            for wi in 0..words_per_row {
                                let r = src_rise[w_off + wi];
                                let f = src_fall[w_off + wi];
                                let both = r | f;
                                mask_scratch.push(both);
                                if both == 0 {
                                    continue;
                                }
                                let base = p_off + (wi << 6);
                                let mut rb = r;
                                while rb != 0 {
                                    let b = rb.trailing_zeros() as usize;
                                    rb &= rb - 1;
                                    tr_scratch[base + b] = Some(Direction::Rising);
                                }
                                let mut fb = f;
                                while fb != 0 {
                                    let b = fb.trailing_zeros() as usize;
                                    fb &= fb - 1;
                                    tr_scratch[base + b] = Some(Direction::Falling);
                                }
                            }
                        }
                        Some((
                            band,
                            ring.record(tr_scratch, Some(mask_scratch.as_slice()), plan),
                        ))
                    }
                } else {
                    tr_scratch.clear();
                    tr_scratch.resize(len, None);
                    for row_i in 0..rows {
                        let w_off = row_i * words_per_row;
                        let p_off = row_i * width;
                        for wi in 0..words_per_row {
                            let r = src_rise[w_off + wi];
                            let f = src_fall[w_off + wi];
                            if (r | f) == 0 {
                                continue;
                            }
                            let base = p_off + (wi << 6);
                            let mut rb = r;
                            while rb != 0 {
                                let b = rb.trailing_zeros() as usize;
                                rb &= rb - 1;
                                tr_scratch[base + b] = Some(Direction::Rising);
                            }
                            let mut fb = f;
                            while fb != 0 {
                                let b = fb.trailing_zeros() as usize;
                                fb &= fb - 1;
                                tr_scratch[base + b] = Some(Direction::Falling);
                            }
                        }
                    }
                    band_admitted_any.then(|| (band, ring.record(tr_scratch, None, plan)))
                };
                (
                    dropped,
                    band_admitted_any,
                    band_admitted_gradual,
                    recorded,
                    out_pair,
                )
            },
        );
        let mut dropped_any = false;
        let mut admitted_any = false;
        let mut admitted_gradual = false;
        let mut recorded = Vec::new();
        let mut filtered_bands = Vec::with_capacity(results.len());
        for (dropped, adm_any, adm_grad, rec, out_pair) in results {
            dropped_any |= dropped;
            admitted_any |= adm_any;
            admitted_gradual |= adm_grad;
            if let Some(r) = rec {
                recorded.push(r);
            }
            filtered_bands.push(out_pair);
        }
        PackedFilterOut {
            dropped_any,
            admitted_any,
            admitted_gradual,
            recorded,
            filtered_bands,
        }
    }

    /// Screen two directions together, retaining only transitions with
    /// no solid block for the balance test.
    #[expect(
        clippy::too_many_arguments,
        reason = "the source, admitted plane and pre-split counting rings"
    )]
    pub(crate) fn filter_words(
        self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        frame: FrameSize,
        admitted: &mut Vec<Option<Direction>>,
        bands: &Bands,
        plan: super::counting::BandRecordPlan,
        rings: Vec<super::counting::BandRing<'_>>,
    ) -> (bool, Vec<(usize, super::counting::Recorded)>) {
        debug_assert!(self.supports_word_filter());
        let width = frame.width;
        let height = frame.height;
        let pad = self.strip_reach();
        let (margin, columns) = self.strip_columns();
        admitted.resize(transitions.len(), None);
        let jobs = bands.of_mut(admitted).zip(rings).enumerate().collect();
        let results = bands.run(jobs, |(band, (out, mut ring))| {
            let start = band * BAND_ROWS;
            let len = out.len();
            let tr_band = &transitions[start * width..][..len];
            if band_any.is_some_and(|flags| !flags[band]) {
                return (false, None);
            }
            let rows = len / width;
            let y0 = start.saturating_sub(pad);
            let y1 = (start + rows + pad).min(height);
            let mut dropped = false;
            for left in (0..width).step_by(columns) {
                if !self.can_drop() {
                    break;
                }
                let x0 = left.saturating_sub(margin);
                let x1 = (left + columns + margin).min(width);
                let shift = margin + x0 - left;
                let mut strip = Strip {
                    rising: [0; STRIP_ROWS],
                    falling: [0; STRIP_ROWS],
                };
                let mut any_up = 0;
                let mut any_down = 0;
                for row in y0..y1 {
                    let part = &transitions[row * width + x0..row * width + x1];
                    let (r, f) = direction_words(part, shift);
                    strip.rising[row + FIRST_ROW - start] = r;
                    strip.falling[row + FIRST_ROW - start] = f;
                    any_up |= r;
                    any_down |= f;
                }
                let mut gone = [0_u64; BAND_ROWS];
                if !self.can_meet(any_up, any_down) || !self.dropped_in(&strip, rows, &mut gone) {
                    continue;
                }
                if !dropped {
                    out.copy_from_slice(tr_band);
                    dropped = true;
                }
                for (row, &gone) in gone.iter().enumerate() {
                    let mut gone = gone;
                    while gone != 0 {
                        out[row * width + left + gone.trailing_zeros() as usize] = None;
                        gone &= gone - 1;
                    }
                }
            }
            let src = if dropped { &*out } else { tr_band };
            (dropped, Some((band, ring.record(src, None, plan))))
        });
        let mut any = false;
        let mut band_dropped = Vec::with_capacity(results.len());
        let recorded = results
            .into_iter()
            .filter_map(|(dropped, record)| {
                any |= dropped;
                band_dropped.push(dropped);
                record
            })
            .collect();
        if any {
            for (band, (out, &dropped)) in bands.of_mut(admitted).zip(&band_dropped).enumerate() {
                if !dropped {
                    let start = band * BAND_ROWS * width;
                    out.copy_from_slice(&transitions[start..][..out.len()]);
                }
            }
        }
        (any, recorded)
    }

    /// Marks the events supported by a solid block of their own direction.
    /// These pixels survive the fine-pattern exception even if a different
    /// colour trajectory in the surrounding picture supplied opposite events.
    pub(crate) fn coarse_events(
        self,
        transitions: &[Option<Direction>],
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
        bands: &Bands,
    ) -> bool {
        admitted.clear();
        admitted.resize(transitions.len(), None);
        let side = usize::try_from(self.block).unwrap_or(usize::MAX);
        if side > frame.width || side > frame.height {
            return false;
        }
        if side <= 1 {
            admitted.copy_from_slice(transitions);
            return transitions.iter().any(Option::is_some);
        }
        let width = frame.width;
        let words = width.div_ceil(64);
        let mut any = false;
        for direction in DIRECTIONS {
            if !transitions.contains(&Some(direction)) {
                continue;
            }
            let Some(cover) =
                solid_block_cover(transitions, direction, frame, side, scratch, bands)
            else {
                continue;
            };
            any = true;
            bands.map(admitted, |first, pixels| {
                let first_row = first / width;
                for (row_offset, out_row) in pixels.chunks_exact_mut(width).enumerate() {
                    let cover_row = &cover[(first_row + row_offset) * words..][..words];
                    for (word_idx, &word) in cover_row.iter().enumerate() {
                        let mut bits = word;
                        let base = word_idx * 64;
                        while bits != 0 {
                            let bit = bits.trailing_zeros() as usize;
                            bits &= bits - 1;
                            out_row[base + bit] = Some(direction);
                        }
                    }
                }
            });
        }
        any
    }

    /// Like [`Self::admit`], returning `(dropped_any, kept_identical_to_input)` so the caller can
    /// borrow `transitions` directly without copying 2 MB whenever no pixels can be balanced.
    #[expect(
        clippy::too_many_arguments,
        reason = "transitions, optional per-band flags, direction counts, frame, scratch, output and bands"
    )]
    pub(crate) fn admit_fast(
        self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        dir_counts: Option<[usize; 2]>,
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
        bands: &Bands,
    ) -> (bool, bool) {
        let both_dirs = if let Some([r, f]) = dir_counts {
            r > 0 && f > 0
        } else {
            transitions.contains(&Some(Direction::Rising))
                && transitions.contains(&Some(Direction::Falling))
        };
        if !both_dirs {
            return (false, true);
        }
        let Some((balanced, band_dropped)) = self.drop_and_maybe_restore_fast(
            transitions,
            band_any,
            frame,
            scratch,
            admitted,
            bands,
        ) else {
            return (false, true);
        };
        if let DropResult::Done(dropped) = balanced {
            return (dropped, false);
        }
        let DropResult::NeedRestore(balanced) = balanced else {
            unreachable!();
        };
        let mut dropped = false;
        for direction in DIRECTIONS {
            if !balanced[direction.index()] {
                continue;
            }
            dropped |= self.restore_in_blocks_fast(
                direction,
                transitions,
                band_any,
                &band_dropped[direction.index()],
                frame,
                scratch,
                admitted,
                bands,
            );
        }
        (dropped, false)
    }

    /// The balance test, fused with local per-band block restoration when both
    /// `balance_box <= 32` and `2 <= block <= 8` (1080p: `balance_box = 6, block = 4`).
    /// Returns `None` when no tile has mixed rising/falling neighbors.
    #[expect(
        clippy::too_many_lines,
        reason = "coarse mixed-tile prefilter with single-pass drop and local morphological restoration"
    )]
    fn drop_and_maybe_restore_fast(
        self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
        bands: &Bands,
    ) -> Option<(DropResult, [Vec<bool>; 2])> {
        const MAX_LOCAL_SIDE: usize = 32;
        const MAX_LOCAL_DIM: usize = COARSE_TILE + MAX_LOCAL_SIDE + 1;
        let width = frame.width;
        let height = frame.height;
        let side = usize::try_from(self.balance_box).unwrap_or(usize::MAX);
        let before = side / 2;
        let after = side - before;
        let tw = width.div_ceil(COARSE_TILE);
        let th = height.div_ceil(COARSE_TILE);

        // Tally rising and falling counts per 16×16 tile in parallel, skipping empty bands.
        let band_slices: Vec<(usize, &[Option<Direction>])> =
            transitions.chunks(BAND_ROWS * width).enumerate().collect();
        let tile_rf: Vec<Vec<(u16, u16)>> = bands.run(band_slices, |(ty, tr_band)| {
            let mut row_tiles = vec![(0_u16, 0_u16); tw];
            if band_any.is_some_and(|flags| !flags[ty]) {
                return row_tiles;
            }
            for tr_row in tr_band.chunks_exact(width) {
                for (slot, chunk) in row_tiles.iter_mut().zip(tr_row.chunks(COARSE_TILE)) {
                    let mut r = 0_u16;
                    let mut f = 0_u16;
                    for &t in chunk {
                        r += u16::from(t == Some(Direction::Rising));
                        f += u16::from(t == Some(Direction::Falling));
                    }
                    slot.0 += r;
                    slot.1 += f;
                }
            }
            row_tiles
        });
        let r_lo = before.div_ceil(COARSE_TILE);
        let r_hi = (COARSE_TILE - 2 + after) / COARSE_TILE;
        let mut mixed_tiles = vec![false; th * tw];
        let mut band_has_mixed = vec![false; th];
        let mut any_mixed = false;
        for ty in 0..th {
            let top = ty.saturating_sub(r_lo);
            let bottom = (ty + r_hi).min(th - 1);
            for tx in 0..tw {
                let (tr, tf) = tile_rf[ty][tx];
                if (tr | tf) == 0 {
                    continue;
                }
                let left = tx.saturating_sub(r_lo);
                let right = (tx + r_hi).min(tw - 1);
                let mut nb_r = false;
                let mut nb_f = false;
                for row in &tile_rf[top..=bottom] {
                    for &(nr, nf) in &row[left..=right] {
                        nb_r |= nr > 0;
                        nb_f |= nf > 0;
                    }
                }
                if (tr > 0 && nb_f) || (tf > 0 && nb_r) {
                    mixed_tiles[ty * tw + tx] = true;
                    band_has_mixed[ty] = true;
                    any_mixed = true;
                }
            }
        }
        if !any_mixed {
            return None;
        }
        if admitted.len() != transitions.len() {
            admitted.resize(transitions.len(), None);
        }

        // Single-pass fused drop + local morphological restoration for `balance_box <= 32`
        // and `2 <= block <= 8` (1080p: `balance_box = 6, block = 4`): collapses 7 dispatches
        // into 1 and keeps all erosion/dilation bitsets L1-resident per band.
        let block_side = usize::try_from(self.block).unwrap_or(usize::MAX);
        if side <= MAX_LOCAL_SIDE
            && (2..=8).contains(&block_side)
            && block_side <= width
            && block_side <= height
        {
            let words = width.div_ceil(64);
            let mixed_ref = &mixed_tiles;
            let band_has_ref = &band_has_mixed;
            let jobs: Vec<_> = bands.of_mut(admitted.as_mut_slice()).enumerate().collect();
            let dropped_bands = bands.run_init(
                jobs,
                || LocalRestoreScratch::new(words),
                |local, (ty, of_band)| {
                    let first = ty * BAND_ROWS * width;
                    of_band.copy_from_slice(&transitions[first..][..of_band.len()]);
                    if !band_has_ref[ty] {
                        return false;
                    }
                    let r0 = ty * BAND_ROWS;
                    let r1 = (r0 + of_band.len() / width).min(height);
                    let y0 = r0.saturating_sub(before);
                    let y1 = (r1 - 1 + after).min(height);
                    let lh = y1 - y0;
                    let mut dropped_dir = [false; 2];
                    // Rising counts in the low half, falling in the high half. A box
                    // holds at most `MAX_LOCAL_DIM²` pixels, so no half carries.
                    let mut loc = [0_u32; MAX_LOCAL_DIM * MAX_LOCAL_DIM];
                    for tx in 0..tw {
                        if !mixed_ref[ty * tw + tx] {
                            continue;
                        }
                        let c0 = tx * COARSE_TILE;
                        let c1 = (c0 + COARSE_TILE).min(width);
                        let x0 = c0.saturating_sub(before);
                        let x1 = (c1 - 1 + after).min(width);
                        let lw = x1 - x0;
                        let stride = lw + 1;
                        loc[..stride].fill(0);
                        for ly in 0..lh {
                            let tr_row =
                                &transitions[(y0 + ly) * width + x0..(y0 + ly) * width + x1];
                            let (above, cur) =
                                loc[ly * stride..(ly + 2) * stride].split_at_mut(stride);
                            cur[0] = 0;
                            let mut acc = 0_u32;
                            for ((sum, &above_sum), &t) in
                                cur[1..].iter_mut().zip(&above[1..]).zip(tr_row)
                            {
                                acc += match t {
                                    Some(Direction::Rising) => 1,
                                    Some(Direction::Falling) => 1 << 16,
                                    None => 0,
                                };
                                *sum = above_sum + acc;
                            }
                        }
                        for row in r0..r1 {
                            let top = row.saturating_sub(before) - y0;
                            let bottom = (row + after).min(height) - y0;
                            let top_off = top * stride;
                            let bot_off = bottom * stride;
                            let out_row =
                                &mut of_band[(row - r0) * width + c0..(row - r0) * width + c1];
                            for (dx, transition) in out_row.iter_mut().enumerate() {
                                let Some(direction) = *transition else {
                                    continue;
                                };
                                let column = c0 + dx;
                                let left = column.saturating_sub(before) - x0;
                                let right = (column + after).min(width) - x0;
                                let counts = (loc[bot_off + right] - loc[top_off + right])
                                    - (loc[bot_off + left] - loc[top_off + left]);
                                let (rising, falling) = (counts & 0xffff, counts >> 16);
                                if self.balance.is_balanced(rising, falling) {
                                    *transition = None;
                                    dropped_dir[direction.index()] = true;
                                }
                            }
                        }
                    }
                    let mut any_still_dropped = false;
                    for direction in DIRECTIONS {
                        if !dropped_dir[direction.index()] {
                            continue;
                        }
                        any_still_dropped |= restore_band_local(
                            direction,
                            transitions,
                            band_any,
                            r0,
                            r1,
                            width,
                            height,
                            block_side,
                            words,
                            local,
                            of_band,
                        );
                    }
                    any_still_dropped
                },
            );
            return Some((
                DropResult::Done(dropped_bands.contains(&true)),
                [Vec::new(), Vec::new()],
            ));
        }

        // Fast path for `side <= 32` when `block` is outside `2..=8`.
        let of_bands = if side <= MAX_LOCAL_SIDE {
            let mixed_ref = &mixed_tiles;
            let band_has_ref = &band_has_mixed;
            bands.map(admitted.as_mut_slice(), |first, of_band| {
                of_band.copy_from_slice(&transitions[first..][..of_band.len()]);
                let ty = first / (width * BAND_ROWS);
                if !band_has_ref[ty] {
                    return [false; 2];
                }
                let r0 = ty * BAND_ROWS;
                let r1 = (r0 + of_band.len() / width).min(height);
                let y0 = r0.saturating_sub(before);
                let y1 = (r1 - 1 + after).min(height);
                let lh = y1 - y0;
                let mut balanced = [false; 2];
                let mut loc_r = [0_u16; MAX_LOCAL_DIM * MAX_LOCAL_DIM];
                let mut loc_f = [0_u16; MAX_LOCAL_DIM * MAX_LOCAL_DIM];
                for tx in 0..tw {
                    if !mixed_ref[ty * tw + tx] {
                        continue;
                    }
                    let c0 = tx * COARSE_TILE;
                    let c1 = (c0 + COARSE_TILE).min(width);
                    let x0 = c0.saturating_sub(before);
                    let x1 = (c1 - 1 + after).min(width);
                    let lw = x1 - x0;
                    let stride = lw + 1;
                    loc_r[..stride].fill(0);
                    loc_f[..stride].fill(0);
                    for ly in 0..lh {
                        let tr_row = &transitions[(y0 + ly) * width + x0..(y0 + ly) * width + x1];
                        let above_base = ly * stride;
                        let cur_base = (ly + 1) * stride;
                        loc_r[cur_base] = 0;
                        loc_f[cur_base] = 0;
                        let mut acc_r = 0_u16;
                        let mut acc_f = 0_u16;
                        for (lx, &t) in tr_row.iter().enumerate() {
                            acc_r += u16::from(t == Some(Direction::Rising));
                            acc_f += u16::from(t == Some(Direction::Falling));
                            loc_r[cur_base + lx + 1] = loc_r[above_base + lx + 1] + acc_r;
                            loc_f[cur_base + lx + 1] = loc_f[above_base + lx + 1] + acc_f;
                        }
                    }
                    for row in r0..r1 {
                        let top = row.saturating_sub(before) - y0;
                        let bottom = (row + after).min(height) - y0;
                        let top_off = top * stride;
                        let bot_off = bottom * stride;
                        let out_row =
                            &mut of_band[(row - r0) * width + c0..(row - r0) * width + c1];
                        for (dx, transition) in out_row.iter_mut().enumerate() {
                            let Some(direction) = *transition else {
                                continue;
                            };
                            let column = c0 + dx;
                            let left = column.saturating_sub(before) - x0;
                            let right = (column + after).min(width) - x0;
                            let rising = u32::from(
                                (loc_r[bot_off + right] - loc_r[top_off + right])
                                    - (loc_r[bot_off + left] - loc_r[top_off + left]),
                            );
                            let falling = u32::from(
                                (loc_f[bot_off + right] - loc_f[top_off + right])
                                    - (loc_f[bot_off + left] - loc_f[top_off + left]),
                            );
                            if self.balance.is_balanced(rising, falling) {
                                *transition = None;
                                balanced[direction.index()] = true;
                            }
                        }
                    }
                }
                balanced
            })
        } else {
            // General fallback for very large `balance_box > 32`.
            let is =
                |direction: Direction| move |pixel: usize| transitions[pixel] == Some(direction);
            let (set, other_set) = (&mut scratch.set, &mut scratch.other_set);
            bands.join(
                || set.fill(frame.width, frame.height, bands, is(Direction::Rising)),
                || other_set.fill(frame.width, frame.height, bands, is(Direction::Falling)),
            );
            let (rising_set, falling_set) = (&scratch.set, &scratch.other_set);
            let mixed_ref = &mixed_tiles;
            let band_has_ref = &band_has_mixed;
            bands.map(admitted.as_mut_slice(), |first, of_band| {
                of_band.copy_from_slice(&transitions[first..][..of_band.len()]);
                let ty = first / (width * BAND_ROWS);
                if !band_has_ref[ty] {
                    return [false; 2];
                }
                let mut balanced = [false; 2];
                let first_row = first / width;
                for (row_offset, row_slice) in of_band.chunks_exact_mut(width).enumerate() {
                    let row = first_row + row_offset;
                    let top = row.saturating_sub(before);
                    let bottom = row.saturating_add(after).min(height);
                    for (tx, chunk) in row_slice.chunks_mut(COARSE_TILE).enumerate() {
                        if !mixed_ref[ty * tw + tx] {
                            continue;
                        }
                        let c0 = tx * COARSE_TILE;
                        for (dx, transition) in chunk.iter_mut().enumerate() {
                            let Some(direction) = *transition else {
                                continue;
                            };
                            let column = c0 + dx;
                            let left = column.saturating_sub(before);
                            let right = column.saturating_add(after).min(width);
                            let rising = rising_set.count(left, top, right, bottom);
                            let falling = falling_set.count(left, top, right, bottom);
                            if self.balance.is_balanced(rising, falling) {
                                *transition = None;
                                balanced[direction.index()] = true;
                            }
                        }
                    }
                }
                balanced
            })
        };
        let mut balanced = [false; 2];
        let mut band_dropped = [vec![false; th], vec![false; th]];
        for (ty, of_band) in of_bands.iter().enumerate() {
            for d in 0..2 {
                if of_band[d] {
                    balanced[d] = true;
                    band_dropped[d][ty] = true;
                }
            }
        }
        Some((DropResult::NeedRestore(balanced), band_dropped))
    }

    /// Block restoration using reusable `scratch` bitsets and fusing Step 3 dilation directly into
    /// restoration for `side <= 8` (1080p `side = 4`), touching only bands where `drop_balanced`
    /// actually dropped pixels.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "direction, input transitions, band masks, frame, reusable scratch, output and bands"
    )]
    fn restore_in_blocks_fast(
        self,
        direction: Direction,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        band_dropped: &[bool],
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut [Option<Direction>],
        bands: &Bands,
    ) -> bool {
        let side = usize::try_from(self.block).unwrap_or(usize::MAX);
        let fits = side <= frame.width && side <= frame.height;
        if side <= 1 && fits {
            bands.map(admitted, |first, of_band| {
                let tr_band = &transitions[first..][..of_band.len()];
                for (&tr, kept) in tr_band.iter().zip(of_band.iter_mut()) {
                    if tr == Some(direction) && kept.is_none() {
                        *kept = Some(direction);
                    }
                }
            });
            return false;
        }
        if !fits {
            return true;
        }
        let width = frame.width;
        let height = frame.height;
        let words = width.div_ceil(64);
        if side <= 8 {
            // Only compute horizontal/vertical erosion over the row span that can influence bands
            // with dropped transitions, and fuse vertical+horizontal dilation into restoration.
            let num_bands = height.div_ceil(BAND_ROWS);
            let Some(first_drop_band) = band_dropped.iter().position(|&b| b) else {
                return false;
            };
            let last_drop_band = band_dropped
                .iter()
                .rposition(|&b| b)
                .expect("first_drop_band exists");
            // A pixel at `y` depends on `eroded[y-(side-1)..=y]`, which depends on
            // `horiz[y-(side-1)..=y+(side-1)]` (`side - 1 <= 7 < BAND_ROWS = 16`).
            let h_band_lo = first_drop_band.saturating_sub(1);
            let h_band_hi = (last_drop_band + 1).min(num_bands - 1);
            let e_rows = height - side + 1;
            let e_row_lo = (first_drop_band * BAND_ROWS).saturating_sub(side - 1);
            let e_row_hi = ((last_drop_band + 1) * BAND_ROWS).min(e_rows);
            scratch.fine_horiz.resize(height * words, 0);
            scratch.fine_eroded.resize(height * words, 0);
            let target = Some(direction);
            // Step 1: pack + horizontal erode on `h_band_lo..=h_band_hi`.
            let h_jobs: Vec<_> = transitions
                .chunks(BAND_ROWS * width)
                .zip(scratch.fine_horiz.chunks_mut(BAND_ROWS * words))
                .enumerate()
                .skip(h_band_lo)
                .take(h_band_hi - h_band_lo + 1)
                .collect();
            let any_horiz = bands
                .run_scratch(
                    h_jobs,
                    || (Vec::<u64>::new(), Vec::<u64>::new(), Vec::<u64>::new()),
                    |(raw, cur, tmp), (band_idx, (tr_band, h_band))| {
                        if band_any.is_some_and(|flags| !flags[band_idx]) {
                            h_band.fill(0);
                            return false;
                        }
                        raw.resize(words, 0);
                        cur.resize(words, 0);
                        tmp.resize(words, 0);
                        let mut any = false;
                        for (tr_row, h_row) in tr_band
                            .chunks_exact(width)
                            .zip(h_band.chunks_exact_mut(words))
                        {
                            let mut row_any = false;
                            for (word_slot, chunk) in raw.iter_mut().zip(tr_row.chunks(64)) {
                                let bits = super::mask_of(chunk, |&t| t == target);
                                *word_slot = bits;
                                row_any |= bits != 0;
                            }
                            if row_any {
                                any |= erode_row(raw, h_row, side, cur, tmp);
                            } else {
                                h_row.fill(0);
                            }
                        }
                        any
                    },
                )
                .contains(&true);
            if !any_horiz || e_row_lo >= e_row_hi {
                return true;
            }
            // Step 2: vertical erode on `e_row_lo..e_row_hi`.
            let horiz_ref = scratch.fine_horiz.as_slice();
            let e_jobs: Vec<_> = scratch.fine_eroded[e_row_lo * words..e_row_hi * words]
                .chunks_mut(BAND_ROWS * words)
                .enumerate()
                .collect();
            let any_eroded = bands
                .run(e_jobs, |(chunk_idx, e_band)| {
                    let r0 = e_row_lo + chunk_idx * BAND_ROWS;
                    let mut any = false;
                    for (offset, e_row) in e_band.chunks_exact_mut(words).enumerate() {
                        let y = r0 + offset;
                        e_row.copy_from_slice(&horiz_ref[y * words..(y + 1) * words]);
                        for dy in 1..side {
                            let src = &horiz_ref[(y + dy) * words..(y + dy + 1) * words];
                            for (dst, &s) in e_row.iter_mut().zip(src) {
                                *dst &= s;
                            }
                        }
                        any |= e_row.iter().any(|&w| w != 0);
                    }
                    any
                })
                .contains(&true);
            if !any_eroded {
                return true;
            }
            // Step 3 + Step 4 fused: vertical+horizontal dilate and restore ONLY on dropped bands.
            let eroded_ref = scratch.fine_eroded.as_slice();
            let r_jobs: Vec<_> = bands
                .of_mut(admitted)
                .enumerate()
                .filter(|(band_idx, _)| band_dropped[*band_idx])
                .collect();
            return bands
                .run_scratch(
                    r_jobs,
                    || {
                        (
                            Vec::<u64>::new(),
                            Vec::<u64>::new(),
                            Vec::<u64>::new(),
                            Vec::<u64>::new(),
                        )
                    },
                    |(v_row, c_row, cur, tmp), (band_idx, of_band)| {
                        v_row.resize(words, 0);
                        c_row.resize(words, 0);
                        cur.resize(words, 0);
                        tmp.resize(words, 0);
                        let first_row = band_idx * BAND_ROWS;
                        let first = first_row * width;
                        let tr_band = &transitions[first..][..of_band.len()];
                        let mut dropped = false;
                        for (row_offset, (tr_row, out_row)) in tr_band
                            .chunks_exact(width)
                            .zip(of_band.chunks_exact_mut(width))
                            .enumerate()
                        {
                            let mut row_has_drop = false;
                            for (&tr, &kept) in tr_row.iter().zip(out_row.iter()) {
                                if tr == target && kept.is_none() {
                                    row_has_drop = true;
                                    break;
                                }
                            }
                            if !row_has_drop {
                                continue;
                            }
                            let y = first_row + row_offset;
                            let from = y.saturating_sub(side - 1);
                            let to = y.min(e_rows - 1);
                            v_row.fill(0);
                            let mut any = false;
                            for r in from..=to {
                                let src = &eroded_ref[r * words..(r + 1) * words];
                                for (d, &s) in v_row.iter_mut().zip(src) {
                                    *d |= s;
                                    any |= s != 0;
                                }
                            }
                            if !any {
                                dropped = true;
                                continue;
                            }
                            dilate_row(v_row, c_row, side, cur, tmp);
                            for (col, (&tr, kept)) in
                                tr_row.iter().zip(out_row.iter_mut()).enumerate()
                            {
                                if tr != target || kept.is_some() {
                                    continue;
                                }
                                if (c_row[col >> 6] >> (col & 63)) & 1 != 0 {
                                    *kept = target;
                                } else {
                                    dropped = true;
                                }
                            }
                        }
                        dropped
                    },
                )
                .contains(&true);
        }
        let Some(cover) = solid_block_cover(transitions, direction, frame, side, scratch, bands)
        else {
            return true;
        };
        let dropped_of_bands = bands.map(admitted, |first, of_band| {
            let band_idx = first / (width * BAND_ROWS);
            if !band_dropped[band_idx] {
                return false;
            }
            let mut dropped = false;
            let first_row = first / width;
            let tr_band = &transitions[first..][..of_band.len()];
            for (row_offset, (tr_row, out_row)) in tr_band
                .chunks_exact(width)
                .zip(of_band.chunks_exact_mut(width))
                .enumerate()
            {
                let cover_row = &cover[(first_row + row_offset) * words..][..words];
                for (col, (&tr, kept)) in tr_row.iter().zip(out_row.iter_mut()).enumerate() {
                    if tr != Some(direction) || kept.is_some() {
                        continue;
                    }
                    if (cover_row[col >> 6] >> (col & 63)) & 1 != 0 {
                        *kept = Some(direction);
                    } else {
                        dropped = true;
                    }
                }
            }
            dropped
        });
        dropped_of_bands.contains(&true)
    }
}

/// Transitions stored inside one [`GateFrame`]: either a dense pixel plane or compact
/// per-band 2-bit packed bitsets pushed directly from a multi-frame batch.
#[derive(Clone, Debug)]
enum GatePlane {
    Empty,
    Dense(Vec<Option<Direction>>),
    Packed(Vec<Option<PackedBandBits>>),
}

impl GatePlane {
    #[inline]
    fn has_at(
        &self,
        x: usize,
        y: usize,
        width: usize,
        words_per_row: usize,
        dir: Direction,
    ) -> bool {
        match self {
            Self::Empty => false,
            Self::Dense(plane) => plane[y * width + x] == Some(dir),
            Self::Packed(bands) => {
                let band = y / BAND_ROWS;
                let Some((rise, fall)) = bands[band].as_ref() else {
                    return false;
                };
                let src = match dir {
                    Direction::Rising => rise,
                    Direction::Falling => fall,
                };
                let w = src[(y - band * BAND_ROWS) * words_per_row + (x >> 6)];
                ((w >> (x & 63)) & 1) != 0
            }
        }
    }
}

/// One frame the synchrony gate holds.
#[derive(Clone, Debug)]
struct GateFrame<T> {
    number: FrameNumber,
    /// The oldest frame within the synchrony interval before this one.
    synchronised_from: FrameNumber,
    /// What the caller wants back with the admitted transitions.
    payload: T,
    transitions: GatePlane,
    /// Whether a transition in each direction exists in the frame.
    has: [bool; 2],
    /// Exact pixel counts of rising and falling transitions in this frame.
    counts: [usize; 2],
    decided: bool,
}

/// The synchrony gate of the Trace Center 2024 proposal: a transition counts
/// when the pixels that change in the same direction within the synchrony
/// interval reach the area threshold in some window around its pixel.
/// `docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md`
/// decides it.
///
/// Transitions of later frames can be in step with a frame, so a frame is
/// decided once a frame further away than the synchrony interval has
/// arrived, or when the video ends.
#[derive(Clone, Debug)]
pub(crate) struct SynchronyGate<T> {
    window: Window,
    limit: AreaLimit,
    /// The frames from the oldest one a frame still to decide can be in step
    /// with, oldest first.
    frames: VecDeque<GateFrame<T>>,
    /// Planes of frames that left the gate, to be used again.
    spare: Vec<Vec<Option<Direction>>>,
    /// Packed per-band bitset frames retired from the gate, ready for buffer recycling.
    retired_packed: Vec<Vec<Option<PackedBandBits>>>,
}

impl<T: Copy> SynchronyGate<T> {
    /// A gate that admits a transition when the area in step with it breaks
    /// `limit` in a window of the size `window`.
    pub(crate) fn new(window: Window, limit: AreaLimit) -> Self {
        Self {
            window,
            limit,
            frames: VecDeque::new(),
            spare: Vec::new(),
            retired_packed: Vec::new(),
        }
    }

    /// Drains retired packed per-band bitset frames so callers can recycle their `Vec<u64>`s.
    pub(crate) fn take_retired_packed(&mut self) -> Vec<Vec<Option<PackedBandBits>>> {
        core::mem::take(&mut self.retired_packed)
    }

    /// Releases all frame and spare buffers once Pass-1 flash counting has finished.
    pub(crate) fn release_pass1_buffers(&mut self) {
        self.frames = VecDeque::new();
        self.spare = Vec::new();
        self.retired_packed = Vec::new();
    }

    /// The payload of the oldest frame still to decide.
    pub(crate) fn oldest_undecided(&self) -> Option<T> {
        self.frames.iter().find(|f| !f.decided).map(|f| f.payload)
    }

    /// Whether any frame pushed into the gate is still undecided.
    pub(crate) fn has_undecided(&self) -> bool {
        self.frames.iter().any(|f| !f.decided)
    }

    /// Takes the transitions of the frame `number`. `synchronised_from` is
    /// the oldest frame within the synchrony interval before it.
    #[expect(
        clippy::too_many_arguments,
        reason = "frame metadata, transitions, optional counts/band flags and bands"
    )]
    pub(crate) fn push(
        &mut self,
        number: FrameNumber,
        synchronised_from: FrameNumber,
        payload: T,
        transitions: &[Option<Direction>],
        has_transitions: bool,
        dir_counts: Option<[usize; 2]>,
        bands: &Bands,
    ) {
        let (plane, counts) = if has_transitions {
            let mut plane = self.spare.pop().unwrap_or_default();
            if plane.len() != transitions.len() {
                plane.resize(transitions.len(), None);
            }
            let counts = if let Some(counts) = dir_counts {
                plane.copy_from_slice(transitions);
                counts
            } else {
                let per_band = bands.map(plane.as_mut_slice(), |first, dst| {
                    let src = &transitions[first..][..dst.len()];
                    dst.copy_from_slice(src);
                    count_directions(src)
                });
                let mut total = [0_usize; 2];
                for [r, f] in per_band {
                    total[0] += r;
                    total[1] += f;
                }
                total
            };
            (GatePlane::Dense(plane), counts)
        } else {
            (GatePlane::Empty, [0; 2])
        };
        let has = [counts[0] > 0, counts[1] > 0];
        self.frames.push_back(GateFrame {
            number,
            synchronised_from,
            payload,
            has,
            counts,
            transitions: plane,
            decided: false,
        });
    }

    /// Takes compact per-band packed transitions of frame `number` in O(1) without unpacking
    /// into a 2 MB `Option<Direction>` plane.
    pub(crate) fn push_packed(
        &mut self,
        number: FrameNumber,
        synchronised_from: FrameNumber,
        payload: T,
        packed_bands: Vec<Option<PackedBandBits>>,
        counts: [usize; 2],
    ) {
        let has = [counts[0] > 0, counts[1] > 0];
        let transitions = if has == [false; 2] {
            GatePlane::Empty
        } else {
            GatePlane::Packed(packed_bands)
        };
        self.frames.push_back(GateFrame {
            number,
            synchronised_from,
            payload,
            has,
            counts,
            transitions,
            decided: false,
        });
    }

    /// Decides the oldest frame that is ready, writes its admitted
    /// transitions to `admitted` (when any are admitted) and returns its
    /// number, payload, and whether any transition was admitted. A frame
    /// is ready when the newest frame is no longer in step with it, and
    /// every frame is ready once the video has ended. The integral images
    /// of the windows are counted on the threads of `bands`.
    #[expect(
        clippy::too_many_lines,
        reason = "finds the ready frame, bounds and counts the windows of the frames in step with it, and retires the frames no later frame reaches; the steps share the in-step range"
    )]
    pub(crate) fn next_decided(
        &mut self,
        ended: bool,
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
        bands: &Bands,
    ) -> Option<(FrameNumber, T, bool)> {
        let newest_reaches_back_to = self.frames.back()?.synchronised_from;
        let index = self.frames.iter().position(|frame| !frame.decided)?;
        let (number, synchronised_from, payload, has) = {
            let frame = &self.frames[index];
            (
                frame.number,
                frame.synchronised_from,
                frame.payload,
                frame.has,
            )
        };
        if !ended && number >= newest_reaches_back_to {
            return None;
        }

        let mut admitted_cleared = false;
        let mut any_admitted = false;
        if has != [false; 2] {
            for direction in DIRECTIONS {
                if !has[direction.index()] {
                    continue;
                }
                // The frames in step with this one: those it reaches back to,
                // and the later ones that reach back to it.
                let mut total_in_step: u64 = 0;
                let in_step: Vec<&GatePlane> = self
                    .frames
                    .iter()
                    .filter(|other| {
                        other.has[direction.index()]
                            && other.number >= synchronised_from
                            && other.synchronised_from <= number
                    })
                    .map(|other| {
                        total_in_step =
                            total_in_step.saturating_add(other.counts[direction.index()] as u64);
                        &other.transitions
                    })
                    .collect();
                let window_pixels = self.window.field_pixels();
                let limit = self.limit;
                // Union size over `in_step` is bounded above by the sum of per-frame counts.
                if !limit.is_exceeded(total_in_step, window_pixels) {
                    continue;
                }
                let width = frame.width;
                let height = frame.height;
                let tw = width.div_ceil(COARSE_TILE);
                let words_per_row = width.div_ceil(64);
                let band_pixels = BAND_ROWS * width;
                let num_bands = height.div_ceil(BAND_ROWS);
                let in_step_ref = &in_step;
                let target = Some(direction);
                let all_packed = in_step_ref
                    .iter()
                    .all(|pl| matches!(pl, GatePlane::Packed(_)));
                // Coarse 16×16 tile precheck (`~33 KB`): skips both 8.3 MB `Integral::fill`
                // and 8.3 MB `Cover::mark` whenever no window can exceed `limit`.
                let band_counts: Vec<Vec<u32>> =
                    if all_packed && width.is_multiple_of(64) && COARSE_TILE == 16 {
                        // Single-threaded bitwise OR + popcount across compact 256 KB bitsets
                        // (~20 µs at 1080p, avoiding a 68-band rayon barrier).
                        (0..num_bands)
                            .map(|band| {
                                let start_row = band * BAND_ROWS;
                                let rows = BAND_ROWS.min(height - start_row);
                                let mut counts = vec![0_u32; tw];
                                let mut band_slices: Vec<&[u64]> =
                                    Vec::with_capacity(in_step_ref.len());
                                for pl in in_step_ref {
                                    if let GatePlane::Packed(pb) = pl
                                        && let Some((r, f)) = pb[band].as_ref()
                                    {
                                        band_slices.push(match direction {
                                            Direction::Rising => r.as_slice(),
                                            Direction::Falling => f.as_slice(),
                                        });
                                    }
                                }
                                if band_slices.is_empty() {
                                    return counts;
                                }
                                if let [single] = band_slices.as_slice() {
                                    for wi in 0..words_per_row {
                                        let mut acc = 0_u64;
                                        for r in 0..rows {
                                            let mut x = single[r * words_per_row + wi];
                                            if x != 0 {
                                                x -= (x >> 1) & 0x5555_5555_5555_5555;
                                                x = (x & 0x3333_3333_3333_3333)
                                                    + ((x >> 2) & 0x3333_3333_3333_3333);
                                                x = (x + (x >> 4)) & 0x0f0f_0f0f_0f0f_0f0f;
                                                acc += (x + (x >> 8)) & 0x00ff_00ff_00ff_00ff;
                                            }
                                        }
                                        let base = wi * 4;
                                        counts[base] = (acc & 0xffff) as u32;
                                        counts[base + 1] = ((acc >> 16) & 0xffff) as u32;
                                        counts[base + 2] = ((acc >> 32) & 0xffff) as u32;
                                        counts[base + 3] = (acc >> 48) as u32;
                                    }
                                } else {
                                    for wi in 0..words_per_row {
                                        let mut acc = 0_u64;
                                        for r in 0..rows {
                                            let off = r * words_per_row + wi;
                                            let mut x = 0_u64;
                                            for s in &band_slices {
                                                x |= s[off];
                                            }
                                            if x != 0 {
                                                x -= (x >> 1) & 0x5555_5555_5555_5555;
                                                x = (x & 0x3333_3333_3333_3333)
                                                    + ((x >> 2) & 0x3333_3333_3333_3333);
                                                x = (x + (x >> 4)) & 0x0f0f_0f0f_0f0f_0f0f;
                                                acc += (x + (x >> 8)) & 0x00ff_00ff_00ff_00ff;
                                            }
                                        }
                                        let base = wi * 4;
                                        counts[base] = (acc & 0xffff) as u32;
                                        counts[base + 1] = ((acc >> 16) & 0xffff) as u32;
                                        counts[base + 2] = ((acc >> 32) & 0xffff) as u32;
                                        counts[base + 3] = (acc >> 48) as u32;
                                    }
                                }
                                counts
                            })
                            .collect()
                    } else {
                        bands.run((0..num_bands).collect(), |band| {
                            let first = band * band_pixels;
                            let len = (width * height - first).min(band_pixels);
                            let mut counts = vec![0_u32; tw];
                            if let [GatePlane::Dense(single)] = in_step_ref.as_slice() {
                                let plane = &single[first..first + len];
                                for row in plane.chunks_exact(width) {
                                    for (slot, chunk) in
                                        counts.iter_mut().zip(row.chunks(COARSE_TILE))
                                    {
                                        let mut c = 0_u32;
                                        for &t in chunk {
                                            c += u32::from(t == target);
                                        }
                                        *slot += c;
                                    }
                                }
                            } else {
                                let start_row = band * BAND_ROWS;
                                for row_idx in 0..len / width {
                                    let y = start_row + row_idx;
                                    for (tx, slot) in counts.iter_mut().enumerate() {
                                        let c0 = tx * COARSE_TILE;
                                        let c1 = (c0 + COARSE_TILE).min(width);
                                        let mut c = 0_u32;
                                        for col in c0..c1 {
                                            c += u32::from(in_step_ref.iter().any(|pl| {
                                                pl.has_at(col, y, width, words_per_row, direction)
                                            }));
                                        }
                                        *slot += c;
                                    }
                                }
                            }
                            counts
                        })
                    };
                let coarse = CoarseTiles::from_band_counts(width, height, &band_counts);
                if !limit.is_exceeded(u64::from(coarse.total()), window_pixels) {
                    continue;
                }
                if !limit.is_exceeded(
                    u64::from(coarse.max_window_upper_bound(self.window.width, self.window.height)),
                    window_pixels,
                ) {
                    continue;
                }
                match coarse.classify_tile_cover(
                    self.window.width,
                    self.window.height,
                    &mut scratch.tile_cover,
                    |count| limit.is_exceeded(u64::from(count), window_pixels),
                ) {
                    TileCoverPlan::Empty => {}
                    TileCoverPlan::AllCovered => {
                        if !admitted_cleared {
                            admitted.clear();
                            admitted.resize(frame.width * frame.height, None);
                            admitted_cleared = true;
                        }
                        let own = &self.frames[index].transitions;
                        let wrote = bands.map(admitted.as_mut_slice(), |first, out_band| {
                            let mut wrote_band = false;
                            match own {
                                GatePlane::Empty => {}
                                GatePlane::Dense(plane) => {
                                    let own_band = &plane[first..][..out_band.len()];
                                    for (&t, out) in own_band.iter().zip(out_band.iter_mut()) {
                                        if t == Some(direction) {
                                            *out = Some(direction);
                                            wrote_band = true;
                                        }
                                    }
                                }
                                GatePlane::Packed(pb) => {
                                    let band = first / band_pixels;
                                    if let Some((r, f)) = pb[band].as_ref() {
                                        let src = match direction {
                                            Direction::Rising => r.as_slice(),
                                            Direction::Falling => f.as_slice(),
                                        };
                                        for (row_offset, out_row) in
                                            out_band.chunks_exact_mut(width).enumerate()
                                        {
                                            let w_off = row_offset * words_per_row;
                                            for wi in 0..words_per_row {
                                                let mut bits = src[w_off + wi];
                                                if bits != 0 {
                                                    wrote_band = true;
                                                    let base = wi << 6;
                                                    while bits != 0 {
                                                        let b = bits.trailing_zeros() as usize;
                                                        bits &= bits - 1;
                                                        out_row[base + b] = Some(direction);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            wrote_band
                        });
                        any_admitted |= wrote.contains(&true);
                    }
                    TileCoverPlan::ExactTiles { tile_w } => {
                        if !admitted_cleared {
                            admitted.clear();
                            admitted.resize(frame.width * frame.height, None);
                            admitted_cleared = true;
                        }
                        let own = &self.frames[index].transitions;
                        let state_ref = scratch.tile_cover.tile_state.as_slice();
                        let wrote = bands.map(admitted.as_mut_slice(), |first, out_band| {
                            let mut wrote_band = false;
                            let first_row = first / width;
                            match own {
                                GatePlane::Empty => {}
                                GatePlane::Dense(plane) => {
                                    let own_band = &plane[first..][..out_band.len()];
                                    for (row_offset, (own_row, out_row)) in own_band
                                        .chunks_exact(width)
                                        .zip(out_band.chunks_exact_mut(width))
                                        .enumerate()
                                    {
                                        let ty = (first_row + row_offset) / COARSE_TILE;
                                        let row_states = &state_ref[ty * tile_w..(ty + 1) * tile_w];
                                        for (tx, (own_chunk, out_chunk)) in own_row
                                            .chunks(COARSE_TILE)
                                            .zip(out_row.chunks_mut(COARSE_TILE))
                                            .enumerate()
                                        {
                                            if row_states[tx] != 1 {
                                                continue;
                                            }
                                            for (&t, out) in
                                                own_chunk.iter().zip(out_chunk.iter_mut())
                                            {
                                                if t == Some(direction) {
                                                    *out = Some(direction);
                                                    wrote_band = true;
                                                }
                                            }
                                        }
                                    }
                                }
                                GatePlane::Packed(pb) => {
                                    let band = first / band_pixels;
                                    if let Some((r, f)) = pb[band].as_ref() {
                                        let src = match direction {
                                            Direction::Rising => r.as_slice(),
                                            Direction::Falling => f.as_slice(),
                                        };
                                        for (row_offset, out_row) in
                                            out_band.chunks_exact_mut(width).enumerate()
                                        {
                                            let ty = (first_row + row_offset) / COARSE_TILE;
                                            let row_states =
                                                &state_ref[ty * tile_w..(ty + 1) * tile_w];
                                            let w_off = row_offset * words_per_row;
                                            for wi in 0..words_per_row {
                                                let mut bits = src[w_off + wi];
                                                let base = wi << 6;
                                                while bits != 0 {
                                                    let b = bits.trailing_zeros() as usize;
                                                    bits &= bits - 1;
                                                    let col = base + b;
                                                    if row_states[col / COARSE_TILE] == 1 {
                                                        out_row[col] = Some(direction);
                                                        wrote_band = true;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            wrote_band
                        });
                        any_admitted |= wrote.contains(&true);
                    }
                    TileCoverPlan::Partial { tile_w, crop } => {
                        let crop_left = crop.left as usize;
                        let crop_top = crop.top as usize;
                        let crop_w = (crop.right - crop.left) as usize;
                        let crop_h = (crop.bottom - crop.top) as usize;
                        let set = &mut scratch.set;
                        if let [plane] = in_step.as_slice() {
                            set.fill_coords(crop_w, crop_h, bands, |x, y| {
                                plane.has_at(
                                    crop_left + x,
                                    crop_top + y,
                                    width,
                                    words_per_row,
                                    direction,
                                )
                            });
                        } else {
                            set.fill_coords(crop_w, crop_h, bands, |x, y| {
                                in_step.iter().any(|plane| {
                                    plane.has_at(
                                        crop_left + x,
                                        crop_top + y,
                                        width,
                                        words_per_row,
                                        direction,
                                    )
                                })
                            });
                        }
                        let any_ambig = scratch.cover.mark(
                            set,
                            self.window.width,
                            self.window.height,
                            bands,
                            |count| limit.is_exceeded(u64::from(count), window_pixels),
                        );
                        let state_ref = scratch.tile_cover.tile_state.as_slice();
                        let any_guar = state_ref.contains(&1);
                        if !any_ambig && !any_guar {
                            continue;
                        }
                        if !admitted_cleared {
                            admitted.clear();
                            admitted.resize(frame.width * frame.height, None);
                            admitted_cleared = true;
                        }
                        let own = &self.frames[index].transitions;
                        let cover = &scratch.cover;
                        let wrote = bands.map(admitted.as_mut_slice(), |first, out_band| {
                            let mut wrote_band = false;
                            let first_row = first / width;
                            match own {
                                GatePlane::Empty => {}
                                GatePlane::Dense(plane) => {
                                    let own_band = &plane[first..][..out_band.len()];
                                    for (row_offset, (own_row, out_row)) in own_band
                                        .chunks_exact(width)
                                        .zip(out_band.chunks_exact_mut(width))
                                        .enumerate()
                                    {
                                        let row = first_row + row_offset;
                                        let ty = row / COARSE_TILE;
                                        let row_states = &state_ref[ty * tile_w..(ty + 1) * tile_w];
                                        for (tx, (own_chunk, out_chunk)) in own_row
                                            .chunks(COARSE_TILE)
                                            .zip(out_row.chunks_mut(COARSE_TILE))
                                            .enumerate()
                                        {
                                            match row_states[tx] {
                                                1 => {
                                                    for (&t, out) in
                                                        own_chunk.iter().zip(out_chunk.iter_mut())
                                                    {
                                                        if t == Some(direction) {
                                                            *out = Some(direction);
                                                            wrote_band = true;
                                                        }
                                                    }
                                                }
                                                2 if any_ambig => {
                                                    let base_col = tx * COARSE_TILE;
                                                    let cy = row - crop_top;
                                                    for (dx, (&t, out)) in own_chunk
                                                        .iter()
                                                        .zip(out_chunk.iter_mut())
                                                        .enumerate()
                                                    {
                                                        if t == Some(direction)
                                                            && cover.covers(
                                                                base_col + dx - crop_left,
                                                                cy,
                                                            )
                                                        {
                                                            *out = Some(direction);
                                                            wrote_band = true;
                                                        }
                                                    }
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                }
                                GatePlane::Packed(pb) => {
                                    let band = first / band_pixels;
                                    if let Some((r, f)) = pb[band].as_ref() {
                                        let src = match direction {
                                            Direction::Rising => r.as_slice(),
                                            Direction::Falling => f.as_slice(),
                                        };
                                        for (row_offset, out_row) in
                                            out_band.chunks_exact_mut(width).enumerate()
                                        {
                                            let row = first_row + row_offset;
                                            let ty = row / COARSE_TILE;
                                            let row_states =
                                                &state_ref[ty * tile_w..(ty + 1) * tile_w];
                                            let w_off = row_offset * words_per_row;
                                            for wi in 0..words_per_row {
                                                let mut bits = src[w_off + wi];
                                                let base = wi << 6;
                                                while bits != 0 {
                                                    let b = bits.trailing_zeros() as usize;
                                                    bits &= bits - 1;
                                                    let col = base + b;
                                                    match row_states[col / COARSE_TILE] {
                                                        1 => {
                                                            out_row[col] = Some(direction);
                                                            wrote_band = true;
                                                        }
                                                        2 if any_ambig
                                                            && cover.covers(
                                                                col - crop_left,
                                                                row - crop_top,
                                                            ) =>
                                                        {
                                                            out_row[col] = Some(direction);
                                                            wrote_band = true;
                                                        }
                                                        _ => {}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            wrote_band
                        });
                        any_admitted |= wrote.contains(&true);
                    }
                }
            }
        }

        self.frames[index].decided = true;
        // A frame stays while a frame still to decide, or a frame still to
        // come, can be in step with it.
        let needed_from = self
            .frames
            .iter()
            .find(|frame| !frame.decided)
            .map_or(newest_reaches_back_to, |frame| {
                frame.synchronised_from.min(newest_reaches_back_to)
            });
        while let Some(oldest) = self.frames.pop_front_if(|frame| frame.number < needed_from) {
            match oldest.transitions {
                GatePlane::Dense(plane) if plane.capacity() > 0 => {
                    self.spare.push(plane);
                }
                GatePlane::Packed(pb) if !pb.is_empty() && self.retired_packed.len() < 64 => {
                    self.retired_packed.push(pb);
                }
                _ => {}
            }
        }
        Some((number, payload, any_admitted))
    }

    /// Converts any queued [`GatePlane::Dense`] frames into lossless per-band [`GatePlane::Packed`]
    /// bitsets so zero-unpack Phase 1b Trace processing can start immediately on the first batch.
    pub(crate) fn pack_dense_frames(&mut self, frame: FrameSize) {
        if !frame.width.is_multiple_of(64) || BAND_ROWS != 16 {
            return;
        }
        let width = frame.width;
        let height = frame.height;
        let band_pixels = width * BAND_ROWS;
        let num_bands = height.div_ceil(BAND_ROWS);
        let pixels = width * height;
        for gf in &mut self.frames {
            if let GatePlane::Dense(plane) = &mut gf.transitions {
                if gf.has == [false; 2] {
                    let old = core::mem::replace(&mut gf.transitions, GatePlane::Empty);
                    if let GatePlane::Dense(v) = old
                        && v.capacity() > 0
                    {
                        self.spare.push(v);
                    }
                    continue;
                }
                let mut packed = Vec::with_capacity(num_bands);
                for band in 0..num_bands {
                    let first = band * band_pixels;
                    let len = band_pixels.min(pixels - first);
                    let slice = &plane[first..first + len];
                    let n_words = len / 64;
                    let mut rise = vec![0_u64; n_words];
                    let mut fall = vec![0_u64; n_words];
                    let mut any = 0_u64;
                    for (wi, chunk) in slice.as_chunks::<64>().0.iter().enumerate() {
                        let mut rw = 0_u64;
                        let mut fw = 0_u64;
                        for (k, &d) in chunk.iter().enumerate() {
                            match d {
                                Some(Direction::Rising) => rw |= 1_u64 << k,
                                Some(Direction::Falling) => fw |= 1_u64 << k,
                                None => {}
                            }
                        }
                        rise[wi] = rw;
                        fall[wi] = fw;
                        any |= rw | fw;
                    }
                    if any != 0 {
                        packed.push(Some((rise, fall)));
                    } else {
                        packed.push(None);
                    }
                }
                let old = core::mem::replace(&mut gf.transitions, GatePlane::Packed(packed));
                if let GatePlane::Dense(v) = old
                    && v.capacity() > 0
                {
                    self.spare.push(v);
                }
            }
        }
    }

    /// Returns `true` when every frame currently stored in the gate is packed or empty and
    /// every undecided frame satisfies `pred`.
    pub(crate) fn all_packed_and_undecided(&self, pred: impl Fn(FrameNumber, T) -> bool) -> bool {
        self.frames.iter().all(|f| {
            matches!(f.transitions, GatePlane::Empty | GatePlane::Packed(_))
                && (f.decided || pred(f.number, f.payload))
        })
    }

    /// Like [`Self::next_decided`], returning admitted transitions directly as compact
    /// per-band `(rise, fall)` bitsets without unpacking to `Vec<Option<Direction>>`
    /// (requires `width % 64 == 0`, `BAND_ROWS == 16`, and all queued frames packed/empty).
    /// Evaluates one undecided packed frame (`self.frames[index]`) without mutating `self`.
    /// Returns `(decided, all_covered_full)` where `all_covered_full == true` indicates every
    /// active direction on this frame was [`TileCoverPlan::AllCovered`] so `decide_batch_packed`
    /// can move `self.frames[index].transitions` directly into `decided.admitted` without cloning.
    #[expect(
        clippy::too_many_lines,
        reason = "packed zero-unpack synchrony gate evaluation mirroring next_decided across Empty/AllCovered/ExactTiles/Partial plans"
    )]
    fn decide_one_packed(
        &self,
        index: usize,
        frame: FrameSize,
        scratch: &mut Scratch,
        bands: &Bands,
    ) -> (DecidedPacked<T>, bool) {
        let (number, synchronised_from, payload, has) = {
            let frame = &self.frames[index];
            (
                frame.number,
                frame.synchronised_from,
                frame.payload,
                frame.has,
            )
        };

        let width = frame.width;
        let height = frame.height;
        let num_bands = height.div_ceil(BAND_ROWS);
        let words_per_row = width / 64;
        let tw = width / COARSE_TILE;
        let mut admitted: Vec<Option<PackedBandBits>> = Vec::new();
        let mut any_admitted = false;
        let mut all_covered_dirs = [false; 2];

        if has != [false; 2] {
            for direction in DIRECTIONS {
                if !has[direction.index()] {
                    continue;
                }
                let mut total_in_step: u64 = 0;
                let in_step: Vec<&GatePlane> = self
                    .frames
                    .iter()
                    .filter(|other| {
                        other.has[direction.index()]
                            && other.number >= synchronised_from
                            && other.synchronised_from <= number
                    })
                    .map(|other| {
                        total_in_step =
                            total_in_step.saturating_add(other.counts[direction.index()] as u64);
                        &other.transitions
                    })
                    .collect();
                let window_pixels = self.window.field_pixels();
                let limit = self.limit;
                if !limit.is_exceeded(total_in_step, window_pixels) {
                    continue;
                }
                let in_step_ref = &in_step;
                let flat_len = num_bands * tw;
                if scratch.tile_counts_u16.len() < flat_len {
                    scratch.tile_counts_u16.resize(flat_len, 0);
                }
                let fill_band = |band: usize, counts: &mut [u16]| -> bool {
                    let start_row = band * BAND_ROWS;
                    let rows = BAND_ROWS.min(height - start_row);
                    let mut stack_slices: [&[u64]; 8] = [&[]; 8];
                    let mut n_slices = 0_usize;
                    let mut extra_slices: Vec<&[u64]> = Vec::new();
                    for pl in in_step_ref {
                        if let GatePlane::Packed(pb) = pl
                            && let Some((r, f)) = pb[band].as_ref()
                        {
                            let sl = match direction {
                                Direction::Rising => r.as_slice(),
                                Direction::Falling => f.as_slice(),
                            };
                            if n_slices < 8 {
                                stack_slices[n_slices] = sl;
                                n_slices += 1;
                            } else {
                                if extra_slices.is_empty() {
                                    extra_slices.reserve(in_step_ref.len());
                                    extra_slices.extend_from_slice(&stack_slices);
                                }
                                extra_slices.push(sl);
                            }
                        }
                    }
                    if n_slices == 0 {
                        return false;
                    }
                    let slices: &[&[u64]] = if extra_slices.is_empty() {
                        &stack_slices[..n_slices]
                    } else {
                        extra_slices.as_slice()
                    };
                    fill_band_counts_row_outer(slices, rows, words_per_row, counts);
                    true
                };
                let flat = &mut scratch.tile_counts_u16[..flat_len];
                let coarse = if bands.is_single_threaded() {
                    let mut stack_refs: [Option<&[u16]>; 128] = [None; 128];
                    let mut heap_refs: Vec<Option<&[u16]>> = Vec::new();
                    let mut non_empty_stack = [false; 128];
                    let mut non_empty_heap: Vec<bool> = Vec::new();
                    if num_bands <= 128 {
                        for (band, counts) in flat.chunks_exact_mut(tw).enumerate() {
                            non_empty_stack[band] = fill_band(band, counts);
                        }
                        for band in 0..num_bands {
                            if non_empty_stack[band] {
                                stack_refs[band] = Some(&flat[band * tw..(band + 1) * tw]);
                            }
                        }
                        CoarseTiles::from_band_counts_u16(width, height, &stack_refs[..num_bands])
                    } else {
                        non_empty_heap.resize(num_bands, false);
                        for (band, counts) in flat.chunks_exact_mut(tw).enumerate() {
                            non_empty_heap[band] = fill_band(band, counts);
                        }
                        heap_refs.reserve(num_bands);
                        for band in 0..num_bands {
                            heap_refs.push(
                                non_empty_heap[band].then_some(&flat[band * tw..(band + 1) * tw]),
                            );
                        }
                        CoarseTiles::from_band_counts_u16(width, height, &heap_refs)
                    }
                } else {
                    let non_empty: Vec<bool> = bands.run(
                        flat.chunks_exact_mut(tw).enumerate().collect(),
                        |(band, counts)| fill_band(band, counts),
                    );
                    let row_refs: Vec<Option<&[u16]>> = non_empty
                        .iter()
                        .enumerate()
                        .map(|(band, &ne)| ne.then_some(&flat[band * tw..(band + 1) * tw]))
                        .collect();
                    CoarseTiles::from_band_counts_u16(width, height, &row_refs)
                };
                if !limit.is_exceeded(u64::from(coarse.total()), window_pixels) {
                    continue;
                }
                if !limit.is_exceeded(
                    u64::from(coarse.max_window_upper_bound(self.window.width, self.window.height)),
                    window_pixels,
                ) {
                    continue;
                }
                let GatePlane::Packed(_) = &self.frames[index].transitions else {
                    continue;
                };
                match coarse.classify_tile_cover(
                    self.window.width,
                    self.window.height,
                    &mut scratch.tile_cover,
                    |count| limit.is_exceeded(u64::from(count), window_pixels),
                ) {
                    TileCoverPlan::Empty => {}
                    TileCoverPlan::AllCovered => {
                        all_covered_dirs[direction.index()] = true;
                    }
                    TileCoverPlan::ExactTiles { tile_w } => {
                        let GatePlane::Packed(own_pb) = &self.frames[index].transitions else {
                            continue;
                        };
                        let tile_state = scratch.tile_cover.tile_state.as_slice();
                        if admitted.is_empty() {
                            admitted.resize(num_bands, None);
                        }
                        for (band, src_opt) in own_pb.iter().enumerate() {
                            let Some((sr, sf)) = src_opt.as_ref() else {
                                continue;
                            };
                            let src = match direction {
                                Direction::Rising => sr.as_slice(),
                                Direction::Falling => sf.as_slice(),
                            };
                            let row_states = &tile_state[band * tile_w..(band + 1) * tile_w];
                            let rows = src.len() / words_per_row;
                            let mut any_band = false;
                            let mut word_masks = [0_u64; 64];
                            for wi in 0..words_per_row {
                                let mut m = 0_u64;
                                for s in 0..4 {
                                    if row_states[wi * 4 + s] == 1 {
                                        m |= 0xFFFF_u64 << (s * 16);
                                    }
                                }
                                word_masks[wi] = m;
                            }
                            if word_masks[..words_per_row].iter().all(|&m| m == 0) {
                                continue;
                            }
                            let mut tmp = vec![0_u64; src.len()];
                            for r in 0..rows {
                                let w_off = r * words_per_row;
                                for wi in 0..words_per_row {
                                    let v = src[w_off + wi] & word_masks[wi];
                                    tmp[w_off + wi] = v;
                                    any_band |= v != 0;
                                }
                            }
                            if any_band {
                                any_admitted = true;
                                if let Some(dst_pair) = admitted[band].as_mut() {
                                    match direction {
                                        Direction::Rising => dst_pair.0 = tmp,
                                        Direction::Falling => dst_pair.1 = tmp,
                                    }
                                } else {
                                    let zeros = vec![0_u64; src.len()];
                                    admitted[band] = Some(match direction {
                                        Direction::Rising => (tmp, zeros),
                                        Direction::Falling => (zeros, tmp),
                                    });
                                }
                            }
                        }
                    }
                    TileCoverPlan::Partial { tile_w, crop } => {
                        // Whole words of each row, so that the windows are tested on the sets as they are.
                        let first_word = crop.left as usize / 64;
                        let words = (crop.right as usize).div_ceil(64) - first_word;
                        let crop_top = crop.top as usize;
                        let crop_rows = crop_top..crop.bottom as usize;
                        scratch.in_step.clear();
                        scratch.in_step.resize(crop_rows.len() * words, 0);
                        for (row, set) in crop_rows.zip(scratch.in_step.chunks_exact_mut(words)) {
                            let first = row % BAND_ROWS * words_per_row + first_word;
                            for plane in &in_step {
                                if let GatePlane::Packed(bands) = plane
                                    && let Some((rising, falling)) = &bands[row / BAND_ROWS]
                                {
                                    let of_plane = match direction {
                                        Direction::Rising => rising,
                                        Direction::Falling => falling,
                                    };
                                    for (set, pixels) in set.iter_mut().zip(&of_plane[first..]) {
                                        *set |= pixels;
                                    }
                                }
                            }
                        }
                        let any_ambig = scratch.packed_cover.mark(
                            &scratch.in_step,
                            words,
                            self.window.width,
                            self.window.height,
                            |count| limit.is_exceeded(u64::from(count), window_pixels),
                        );
                        let tile_state_ref = scratch.tile_cover.tile_state.as_slice();
                        let any_guar = tile_state_ref.contains(&1);
                        if !any_ambig && !any_guar {
                            continue;
                        }
                        if admitted.is_empty() {
                            admitted.resize(num_bands, None);
                        }
                        let GatePlane::Packed(own_pb) = &self.frames[index].transitions else {
                            continue;
                        };
                        // The pixels of the crop that lie in a window over the limit, where that is not known yet.
                        let covered = &mut scratch.in_step;
                        if any_ambig {
                            scratch.packed_cover.for_each_row(|row, pixels| {
                                covered[row * words..][..words].copy_from_slice(pixels);
                            });
                        }
                        let covered = &*covered;
                        let active_bands: Vec<usize> = own_pb
                            .iter()
                            .enumerate()
                            .filter_map(|(b, s)| s.is_some().then_some(b))
                            .collect();
                        let filtered_bands: Vec<(usize, Option<Vec<u64>>)> =
                            bands.run(active_bands, |band| {
                                let (sr, sf) = own_pb[band].as_ref().expect("active band");
                                let src = match direction {
                                    Direction::Rising => sr.as_slice(),
                                    Direction::Falling => sf.as_slice(),
                                };
                                let row_states =
                                    &tile_state_ref[band * tile_w..(band + 1) * tile_w];
                                let mut guar_masks = [0_u64; 64];
                                let mut ambig_masks = [0_u64; 64];
                                let mut any_mask = 0_u64;
                                let mut any_ambig_mask = 0_u64;
                                for wi in 0..words_per_row {
                                    let mut gm = 0_u64;
                                    let mut am = 0_u64;
                                    for s in 0..4 {
                                        match row_states[wi * 4 + s] {
                                            1 => gm |= 0xFFFF_u64 << (s * 16),
                                            2 if any_ambig => am |= 0xFFFF_u64 << (s * 16),
                                            _ => {}
                                        }
                                    }
                                    guar_masks[wi] = gm;
                                    ambig_masks[wi] = am;
                                    any_mask |= gm | am;
                                    any_ambig_mask |= am;
                                }
                                if any_mask == 0 {
                                    return (band, None);
                                }
                                let first_row = band * BAND_ROWS;
                                let mut tmp = vec![0_u64; src.len()];
                                let mut any_band = 0_u64;
                                for (row, (src, kept)) in src
                                    .chunks_exact(words_per_row)
                                    .zip(tmp.chunks_exact_mut(words_per_row))
                                    .enumerate()
                                {
                                    for ((kept, src), guar) in
                                        kept.iter_mut().zip(src).zip(&guar_masks)
                                    {
                                        *kept = src & guar;
                                    }
                                    // The crop holds every tile that is not decided.
                                    if any_ambig_mask != 0 {
                                        let row = (first_row + row - crop_top) * words;
                                        let src = &src[first_word..][..words];
                                        let ambig = &ambig_masks[first_word..][..words];
                                        for (((kept, src), ambig), covered) in kept[first_word..]
                                            .iter_mut()
                                            .zip(src)
                                            .zip(ambig)
                                            .zip(&covered[row..])
                                        {
                                            *kept |= src & ambig & covered;
                                        }
                                    }
                                    any_band |= kept.iter().fold(0, |any, kept| any | kept);
                                }
                                (band, (any_band != 0).then_some(tmp))
                            });
                        for (band, tmp_opt) in filtered_bands {
                            if let Some(tmp) = tmp_opt {
                                any_admitted = true;
                                if let Some(dst_pair) = admitted[band].as_mut() {
                                    match direction {
                                        Direction::Rising => dst_pair.0 = tmp,
                                        Direction::Falling => dst_pair.1 = tmp,
                                    }
                                } else {
                                    let zeros = vec![0_u64; tmp.len()];
                                    admitted[band] = Some(match direction {
                                        Direction::Rising => (tmp, zeros),
                                        Direction::Falling => (zeros, tmp),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        if all_covered_dirs[0] || all_covered_dirs[1] {
            if all_covered_dirs == has && !any_admitted {
                return (
                    DecidedPacked {
                        number,
                        payload,
                        admitted,
                        any_admitted: true,
                    },
                    true,
                );
            }
            if let GatePlane::Packed(own_pb) = &self.frames[index].transitions {
                if admitted.is_empty() {
                    admitted.resize(num_bands, None);
                }
                for direction in DIRECTIONS {
                    if !all_covered_dirs[direction.index()] {
                        continue;
                    }
                    for (band, src_opt) in own_pb.iter().enumerate() {
                        let Some((sr, sf)) = src_opt.as_ref() else {
                            continue;
                        };
                        let src = match direction {
                            Direction::Rising => sr.as_slice(),
                            Direction::Falling => sf.as_slice(),
                        };
                        if src.iter().all(|&w| w == 0) {
                            continue;
                        }
                        any_admitted = true;
                        let dst_pair = admitted[band].get_or_insert_with(|| {
                            (vec![0_u64; src.len()], vec![0_u64; src.len()])
                        });
                        let dst = match direction {
                            Direction::Rising => &mut dst_pair.0,
                            Direction::Falling => &mut dst_pair.1,
                        };
                        dst.copy_from_slice(src);
                    }
                }
            }
        }

        (
            DecidedPacked {
                number,
                payload,
                admitted,
                any_admitted,
            },
            false,
        )
    }

    /// Evaluates all currently ready undecided packed frames concurrently in parallel,
    /// returning them in exact frame order and retiring expired gate history once.
    pub(crate) fn decide_batch_packed(
        &mut self,
        ended: bool,
        frame: FrameSize,
        scratch: &mut Scratch,
        bands: &Bands,
    ) -> Vec<DecidedPacked<T>>
    where
        T: Send + Sync,
    {
        debug_assert!(frame.width.is_multiple_of(64) && BAND_ROWS == 16 && COARSE_TILE == 16);
        let Some(newest_reaches_back_to) = self.frames.back().map(|f| f.synchronised_from) else {
            return Vec::new();
        };
        let ready: Vec<usize> = self
            .frames
            .iter()
            .enumerate()
            .filter_map(|(idx, f)| {
                (!f.decided && (ended || f.number < newest_reaches_back_to)).then_some(idx)
            })
            .collect();
        if ready.is_empty() {
            return Vec::new();
        }
        let decided_pairs: Vec<(DecidedPacked<T>, bool)> =
            if ready.len() <= 3 || bands.is_single_threaded() {
                ready
                    .iter()
                    .map(|&idx| self.decide_one_packed(idx, frame, scratch, bands))
                    .collect()
            } else {
                bands.run_init(
                    ready.clone(),
                    || (PooledSyncScratch::checkout(), Bands::new(frame.width)),
                    |(sc, st_bands), idx| self.decide_one_packed(idx, frame, sc.as_mut(), st_bands),
                )
            };
        for &idx in &ready {
            self.frames[idx].decided = true;
        }
        let needed_from = self
            .frames
            .iter()
            .find(|frame| !frame.decided)
            .map_or(newest_reaches_back_to, |frame| {
                frame.synchronised_from.min(newest_reaches_back_to)
            });
        let mut decided = Vec::with_capacity(decided_pairs.len());
        for (&idx, (mut dec, all_covered_full)) in ready.iter().zip(decided_pairs) {
            if all_covered_full {
                let will_retire = self.frames[idx].number < needed_from;
                if let GatePlane::Packed(ref mut pb) = self.frames[idx].transitions {
                    dec.admitted = if will_retire {
                        core::mem::take(pb)
                    } else {
                        pb.clone()
                    };
                    dec.any_admitted = dec.admitted.iter().any(Option::is_some);
                } else {
                    dec.any_admitted = false;
                }
            }
            decided.push(dec);
        }
        while let Some(oldest) = self.frames.pop_front_if(|frame| frame.number < needed_from) {
            match oldest.transitions {
                GatePlane::Dense(plane) if plane.capacity() > 0 => {
                    self.spare.push(plane);
                }
                GatePlane::Packed(pb) if !pb.is_empty() && self.retired_packed.len() < 64 => {
                    self.retired_packed.push(pb);
                }
                _ => {}
            }
        }
        decided
    }
}

/// Output of [`SynchronyGate::decide_batch_packed`]: compact per-band admitted bitsets.
pub(crate) struct DecidedPacked<T> {
    pub(crate) number: FrameNumber,
    pub(crate) payload: T,
    pub(crate) admitted: Vec<Option<PackedBandBits>>,
    pub(crate) any_admitted: bool,
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use super::*;
    use crate::analysis::plain::without_fine_patterns;
    use crate::flash::counting::Counter;

    /// The blocks and boxes of the common pictures, and others a stated screen can give.
    const SIZES: [[u32; 2]; 18] = [
        [4, 6],
        [3, 4],
        [2, 3],
        [2, 2],
        [3, 5],
        [5, 9],
        [7, 13],
        [1, 2],
        [2, 4],
        [4, 7],
        [5, 8],
        [5, 10],
        [6, 10],
        [6, 11],
        [7, 12],
        [8, 14],
        [8, 15],
        [8, 16],
    ];

    fn filter_of([block, balance_box]: [u32; 2]) -> FinePatternFilter {
        FinePatternFilter {
            block,
            balance_box,
            balance: BalanceLimit::share(1, 4),
        }
    }

    fn packed(transitions: &[Option<Direction>], width: usize) -> Vec<Option<PackedBandBits>> {
        let words = width.div_ceil(64);
        let of_band = |band: &[Option<Direction>]| {
            let mut bits = [Direction::Rising, Direction::Falling]
                .map(|_| vec![0_u64; band.len() / width * words]);
            for (pixel, direction) in band.iter().enumerate() {
                if let Some(direction) = direction {
                    let (row, column) = (pixel / width, pixel % width);
                    bits[direction.index()][row * words + column / 64] |= 1 << (column % 64);
                }
            }
            let [rising, falling] = bits;
            band.iter()
                .any(Option::is_some)
                .then_some((rising, falling))
        };
        transitions.chunks(BAND_ROWS * width).map(of_band).collect()
    }

    /// Holds each way to filter `transitions` against the plain one, which counts every box and
    /// block of the picture pixel by pixel. Returns how many transitions were dropped.
    fn check_filter(
        sizes: [u32; 2],
        transitions: &[Option<Direction>],
        frame: FrameSize,
        bands: &Bands,
    ) -> usize {
        let filter = filter_of(sizes);
        assert!(filter.supports_word_filter(), "{sizes:?}");
        let expected = without_fine_patterns(&transitions.to_vec(), frame.width, filter);
        let any_dropped = transitions != expected;
        let context = format!("block and box {sizes:?}, {frame:?}");

        // The filter for a picture of any size.
        let mut general = Vec::new();
        let (dropped, same) = filter.admit_fast(
            transitions,
            None,
            None,
            frame,
            &mut Scratch::default(),
            &mut general,
            bands,
        );
        assert_eq!(dropped, any_dropped, "the general filter, {context}");
        assert!(same || general == expected, "the general filter, {context}");

        let width = u32::try_from(frame.width).unwrap();
        let mut start = Counter::new(width, transitions.len(), &[1], None);
        // The fused path starts once the first frame has allocated the rings.
        let initial = vec![Some(Direction::Rising); transitions.len()];
        start.record(&initial, None, 1, 1, None, bands);
        let mut separate = start.clone();
        separate.record(&expected, None, 2, 1, None, bands);
        let area = separate.flash_area(2, 1, bands);

        let mut counter = start.clone();
        let (plan, rings) = counter.prepare_fused_record(2, 1, None, bands).unwrap();
        let mut admitted = Vec::new();
        let flags: Vec<_> = bands
            .of(transitions)
            .map(|band| band.iter().any(Option::is_some))
            .collect();
        let (dropped, recorded) = filter.filter_words(
            transitions,
            Some(&flags),
            frame,
            &mut admitted,
            bands,
            plan,
            rings,
        );
        counter.finish_fused_record(plan, recorded);
        assert_eq!(dropped, any_dropped, "filter_words, {context}");
        assert!(!dropped || admitted == expected, "filter_words, {context}");
        assert_eq!(counter.flash_area(2, 1, bands), area, "{context}");

        let source = packed(transitions, frame.width);
        let want = packed(&expected, frame.width);
        let gradual = vec![None; source.len()];
        let mut counter = start;
        let (plan, rings) = counter.prepare_fused_record(2, 1, None, bands).unwrap();
        let out = filter.filter_packed_words(&source, &gradual, true, frame, bands, plan, rings);
        counter.finish_fused_record(plan, out.recorded);
        assert_eq!(out.dropped_any, any_dropped, "packed words, {context}");
        assert_eq!(out.admitted_any, want.iter().any(Option::is_some));
        assert_eq!(counter.flash_area(2, 1, bands), area, "{context}");
        // The filter of the batches does one band at a time and is the same.
        for (band, filtered) in out.filtered_bands.iter().enumerate() {
            let got = filtered.as_ref().or(source[band].as_ref());
            let any = |bits: &&PackedBandBits| bits.0.iter().chain(&bits.1).any(|&word| word != 0);
            assert_eq!(
                got.filter(any),
                want[band].as_ref(),
                "band {band} of the packed words, {context}"
            );
            assert_eq!(filtered.is_some(), source[band] != want[band]);
        }
        let changed = transitions.iter().zip(&expected);
        changed.filter(|(before, after)| before != after).count()
    }

    fn mixed(seed: u64, index: u64) -> u64 {
        let mut mixed = seed.wrapping_add(index).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        mixed ^= mixed >> 30;
        mixed = mixed.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed ^= mixed >> 27;
        mixed = mixed.wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^= mixed >> 31;
        mixed
    }

    /// Transitions at random. Every second pixel or every eighth has one, or solid blocks of up to
    /// 10 pixels lie on a dense mix, some over the edges of a strip, a band and the picture.
    fn random_transitions(seed: u64, kind: usize, frame: FrameSize) -> Vec<Option<Direction>> {
        let FrameSize { width, height } = frame;
        let below = |index: usize, limit: u64| mixed(seed, index as u64) % limit;
        let mut transitions: Vec<_> = (0..width * height)
            .map(|pixel| match (kind, below(pixel, 16)) {
                (0, 0..4) | (1, 0) | (2, 0..7) => Some(Direction::Rising),
                (0, 4..8) | (1, 1) | (2, 7..14) => Some(Direction::Falling),
                _ => None,
            })
            .collect();
        if kind == 2 {
            for block in 0..(width * height).div_ceil(150) {
                let at = |which: usize, limit: usize| {
                    let index = usize::MAX / 2 + block * 5 + which;
                    usize::try_from(below(index, limit as u64)).unwrap()
                };
                let direction = DIRECTIONS[at(0, 2)];
                let (left, top) = (at(1, width), at(2, height));
                for row in top..(top + 1 + at(3, 10)).min(height) {
                    for column in left..(left + 1 + at(4, 10)).min(width) {
                        transitions[row * width + column] = Some(direction);
                    }
                }
            }
        }
        transitions
    }

    #[test]
    fn every_way_to_filter_a_fine_pattern_agrees_with_the_plain_one() {
        let one = NonZeroUsize::new(1).unwrap();
        for sizes in SIZES {
            let mut dropped = [0; 3];
            // On both sides of a word and of the strips of 48 and of 56 columns, and narrower than
            // a block.
            for width in [
                1, 3, 7, 9, 31, 47, 48, 49, 55, 56, 57, 63, 64, 65, 97, 113, 193,
            ] {
                let bands = Bands::with_threads(width, one).unwrap();
                for height in [1, 7, 16, 17, 24, 35, 41] {
                    let frame = FrameSize { width, height };
                    for (kind, dropped) in dropped.iter_mut().enumerate() {
                        let seed = mixed(1020, (width * 1000 + height * 3 + kind) as u64);
                        let transitions = random_transitions(seed, kind, frame);
                        *dropped += check_filter(sizes, &transitions, frame, &bands);
                    }
                }
            }
            // In a block of one pixel nothing is fine.
            assert_eq!(
                dropped.map(|count| count > 0),
                [sizes[0] > 1; 3],
                "{sizes:?}"
            );
        }
        // Every block and box the filters have room for, on fewer pictures.
        let every = (1..=fine_strip::LARGEST_BLOCK)
            .flat_map(|block| (2..=fine_strip::LARGEST_BOX).map(move |side| [block, side]));
        for sizes in every {
            for (width, height) in [(65, 17), (113, 41)] {
                let frame = FrameSize { width, height };
                let bands = Bands::with_threads(width, one).unwrap();
                for kind in 0..3 {
                    let transitions = random_transitions(mixed(1021, kind as u64), kind, frame);
                    check_filter(sizes, &transitions, frame, &bands);
                }
            }
        }
    }

    #[test]
    fn every_way_to_filter_agrees_on_solid_blocks_across_strips_and_bands() {
        for threads in [1, 3] {
            for (sizes, width) in SIZES
                .into_iter()
                .zip([112, 113, 128, 192, 193].iter().cycle())
            {
                let frame = FrameSize {
                    width: *width,
                    height: 49,
                };
                let bands =
                    Bands::with_threads(*width, NonZeroUsize::new(threads).unwrap()).unwrap();
                // Blocks of exactly the size that counts, and one pixel narrower, around the edges
                // of the strips and at row 16. The band in the middle or the last one is empty.
                for (side, empty) in [(sizes[0], 1), (sizes[0].saturating_sub(1), 3)] {
                    let side = side as usize;
                    let transitions: Vec<_> = (0..width * 49)
                        .map(|pixel| {
                            let (row, column) = (pixel / width, pixel % width);
                            let solid = [48, 56, 96, 112]
                                .iter()
                                .any(|edge| (edge - 1..edge - 1 + side).contains(&column))
                                && [15, 32]
                                    .iter()
                                    .any(|edge| (edge - 1..edge - 1 + side).contains(&row));
                            if row / BAND_ROWS == empty {
                                None
                            } else if solid {
                                Some(Direction::Rising)
                            } else {
                                [Some(Direction::Falling), Some(Direction::Rising)]
                                    [(row + column) % 2]
                            }
                        })
                        .collect();
                    check_filter(sizes, &transitions, frame, &bands);
                }
            }
        }
    }

    #[test]
    fn a_box_at_exactly_a_quarter_is_in_balance_in_every_filter() {
        let frame = FrameSize {
            width: 113,
            height: 17,
        };
        let bands = Bands::new(frame.width);
        for sizes in SIZES {
            // In a block of one pixel nothing is fine, and a box of 2 pixels a side has too few
            // for a difference of exactly a quarter.
            let [block, side] = sizes.map(|side| side as usize);
            if block == 1 || side == 2 {
                continue;
            }
            // Each complete box sees one tile. A difference of a quarter of the transitions is
            // in balance, and one more is not.
            let eighth = (side * side / 16).max(1);
            let dropped = [(5, 0, 3, 0), (5, 1, 3, 0), (3, 0, 5, 0), (3, 0, 5, 1)].map(
                |(rising, one_up, falling, one_down)| {
                    let rising = rising * eighth + one_up;
                    let falling = falling * eighth + one_down;
                    let transitions: Vec<_> = (0..frame.width * frame.height)
                        .map(|pixel| {
                            let (row, column) = (pixel / frame.width, pixel % frame.width);
                            match row % side * side + column % side {
                                place if place < rising => Some(Direction::Rising),
                                place if place < rising + falling => Some(Direction::Falling),
                                _ => None,
                            }
                        })
                        .collect();
                    check_filter(sizes, &transitions, frame, &bands)
                },
            );
            assert!(dropped[0] > dropped[1], "{sizes:?}: {dropped:?}");
            assert!(dropped[2] > dropped[3], "{sizes:?}: {dropped:?}");
        }
    }

    #[test]
    fn fill_band_counts_row_outer_matches_column_outer_bit_exact() {
        fn ref_col_outer(slices: &[&[u64]], rows: usize, words_per_row: usize, counts: &mut [u16]) {
            for wi in 0..words_per_row {
                let mut acc = 0_u64;
                for r in 0..rows {
                    let off = r * words_per_row + wi;
                    let mut x = 0_u64;
                    for s in slices {
                        x |= s[off];
                    }
                    acc += swar_pop16(x);
                }
                let base = wi * 4;
                counts[base] = (acc & 0xffff) as u16;
                counts[base + 1] = ((acc >> 16) & 0xffff) as u16;
                counts[base + 2] = ((acc >> 32) & 0xffff) as u16;
                counts[base + 3] = (acc >> 48) as u16;
            }
        }

        for &(words_per_row, rows, n_slices) in &[
            (1_usize, 1_usize, 1_usize),
            (4, 7, 1),
            (30, 16, 1),
            (30, 16, 2),
            (30, 16, 10),
            (30, 13, 12),
            (60, 16, 5),
            (72, 16, 4),
        ] {
            let mut backing: Vec<Vec<u64>> = Vec::with_capacity(n_slices);
            for s in 0..n_slices {
                let mut v = vec![0_u64; rows * words_per_row];
                for (i, slot) in v.iter_mut().enumerate() {
                    let h = mixed(101 + s as u64, (i + words_per_row * 17) as u64);
                    *slot = if h.is_multiple_of(5) {
                        0
                    } else if h.is_multiple_of(7) {
                        !0_u64
                    } else {
                        h
                    };
                }
                backing.push(v);
            }
            let slice_refs: Vec<&[u64]> = backing.iter().map(Vec::as_slice).collect();
            let mut expected = vec![0xBEEF_u16; words_per_row * 4];
            let mut actual = vec![0xCAFE_u16; words_per_row * 4];
            ref_col_outer(&slice_refs, rows, words_per_row, &mut expected);
            fill_band_counts_row_outer(&slice_refs, rows, words_per_row, &mut actual);
            assert_eq!(
                actual, expected,
                "mismatch wpr={words_per_row} rows={rows} n_slices={n_slices}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "pool cap, drain, and parallel decide_batch_packed differential parity test"
    )]
    fn sync_scratch_pool_cap_drain_and_decide_batch_packed_parity() {
        // 1. Verify PooledSyncScratch cap (<= 8) and drain_sync_scratch_pool.
        drain_sync_scratch_pool();
        {
            let mut guards: Vec<PooledSyncScratch> = (0..(P1B_SYNC_SCRATCH_POOL_CAP + 4))
                .map(|_| PooledSyncScratch::checkout())
                .collect();
            for g in &mut guards {
                g.as_mut().tile_counts_u16.resize(64, 1);
            }
            drop(guards);
            let pool_len = P1B_SYNC_SCRATCH_POOL
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .len();
            assert!(
                pool_len > 0 && pool_len <= P1B_SYNC_SCRATCH_POOL_CAP,
                "pool_len={pool_len} must be within 1..={P1B_SYNC_SCRATCH_POOL_CAP}"
            );
        }
        drain_sync_scratch_pool();
        let after_drain = P1B_SYNC_SCRATCH_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len();
        assert_eq!(after_drain, 0, "drain_sync_scratch_pool must empty pool");

        // 2. Differential parity between parallel decide_batch_packed (pooled Scratch + reused
        // TileCoverScratch + row-outer fill_band) and serial next_decided across multiple batches.
        let frame = FrameSize {
            width: 256,
            height: 144,
        };
        let window = Window::whole(64, 48);
        let limit = AreaLimit {
            region: crate::rule_set::Region::WholeFrame,
            numerator: 1,
            denominator: 4,
            comparison: crate::rule_set::Comparison::OrMore,
        };
        let bands_par = Bands::with_threads(frame.width, NonZeroUsize::new(4).expect("4"))
            .expect("thread pool");
        let bands_ser = Bands::new(frame.width);

        let mut gate_ser: SynchronyGate<u32> = SynchronyGate::new(window, limit);
        let mut gate_par: SynchronyGate<u32> = SynchronyGate::new(window, limit);
        let mut sc_ser = Scratch::default();
        let mut sc_par = Scratch::default();

        let num_bands = frame.height.div_ceil(BAND_ROWS);
        let total_frames = 18_u32;

        let mut ser_out: Vec<(u32, Vec<Option<Direction>>)> = Vec::new();
        let mut par_out: Vec<(u32, Vec<Option<Direction>>)> = Vec::new();

        for batch in 0_u32..2 {
            let start = batch * 9;
            let end = start + 9;
            for f in start..end {
                let mut dense = vec![None; frame.width * frame.height];
                for y in 0..frame.height {
                    for x in 0..frame.width {
                        let idx = y * frame.width + x;
                        dense[idx] = match f % 6 {
                            0 => None,
                            1 => Some(Direction::Rising),
                            2 => (x < 96 && y < 72).then_some(Direction::Rising),
                            3 => {
                                if x < 80 && y < 64 {
                                    Some(Direction::Rising)
                                } else if x >= 176 && y >= 80 && (x + y).is_multiple_of(3) {
                                    Some(Direction::Falling)
                                } else {
                                    None
                                }
                            }
                            4 => {
                                let h = mixed(700 + u64::from(f), idx as u64);
                                if h.is_multiple_of(4) {
                                    Some(Direction::Rising)
                                } else if h.is_multiple_of(7) {
                                    Some(Direction::Falling)
                                } else {
                                    None
                                }
                            }
                            _ => ((48..140).contains(&x)
                                && (32..100).contains(&y)
                                && (x ^ y) & 1 == 0)
                                .then_some(Direction::Falling),
                        };
                    }
                }
                let sync_from = f.saturating_sub(2);
                let counts = count_directions(&dense);
                let has_any = counts != [0, 0];
                let packed = if has_any {
                    packed(&dense, frame.width)
                } else {
                    Vec::new()
                };
                gate_ser.push(f, sync_from, f, &dense, has_any, Some(counts), &bands_ser);
                gate_par.push_packed(f, sync_from, f, packed, counts);
            }
            let ended = end == total_frames;
            let mut adm_buf = Vec::new();
            while let Some((num, _, any)) =
                gate_ser.next_decided(ended, frame, &mut sc_ser, &mut adm_buf, &bands_ser)
            {
                let out = if any {
                    adm_buf.clone()
                } else {
                    vec![None; frame.width * frame.height]
                };
                ser_out.push((num, out));
            }
            for dec in gate_par.decide_batch_packed(ended, frame, &mut sc_par, &bands_par) {
                assert!(dec.admitted.is_empty() || dec.admitted.len() == num_bands);
                par_out.push((dec.number, unpacked(&dec, frame)));
            }
        }
        assert_eq!(par_out.len(), ser_out.len());
        for ((pn, pa), (sn, sa)) in par_out.iter().zip(ser_out.iter()) {
            assert_eq!(pn, sn);
            assert_eq!(
                pa, sa,
                "frame {pn} decide_batch_packed diverged from next_decided"
            );
        }
        drain_sync_scratch_pool();
    }

    /// The transitions that a batch admitted in a frame.
    fn unpacked<T>(decided: &DecidedPacked<T>, frame: FrameSize) -> Vec<Option<Direction>> {
        let mut dense = vec![None; frame.width * frame.height];
        let bands = dense.chunks_mut(BAND_ROWS * frame.width);
        for (band, bits) in bands.zip(&decided.admitted) {
            let Some((rising, falling)) = bits.as_ref().filter(|_| decided.any_admitted) else {
                continue;
            };
            for (at, transition) in band.iter_mut().enumerate() {
                let set = |bits: &[u64]| bits[at / 64] >> (at % 64) & 1 != 0;
                *transition = match (set(rising), set(falling)) {
                    (true, _) => Some(Direction::Rising),
                    (_, true) => Some(Direction::Falling),
                    _ => None,
                };
            }
        }
        dense
    }

    /// Two clouds of transitions, one for each direction, that thin out away from their centres.
    fn clouds(seed: u64, width: usize, height: usize) -> Vec<Option<Direction>> {
        let random = |index: u64| usize::try_from(mixed(seed, index) >> 33).expect("31 bits");
        let clouds: [[usize; 4]; 2] = [0_u64, 1].map(|cloud| {
            let at = |index| random(1 << 40 | cloud << 8 | index);
            [
                at(0) % width,
                at(1) % height,
                at(2) % 90 + 10,
                at(3) % 5 + 2,
            ]
        });
        (0..width * height)
            .map(|at| {
                let (column, row) = (at % width, at / width);
                let hit = clouds.map(|[across, down, size, dense]| {
                    let far = column.abs_diff(across).max(row.abs_diff(down));
                    random(at as u64) % (dense * size) > far * 2 + size
                });
                match hit {
                    [true, _] => Some(Direction::Rising),
                    [_, true] => Some(Direction::Falling),
                    _ => None,
                }
            })
            .collect()
    }

    /// Frames whose transitions lie in clouds of every density, so that the gate has to test single
    /// windows, in crops that start and end within a word.
    #[test]
    fn a_batch_of_packed_frames_is_admitted_like_its_frames_one_by_one() {
        let limit = AreaLimit {
            region: crate::rule_set::Region::WholeFrame,
            numerator: 1,
            denominator: 4,
            comparison: crate::rule_set::Comparison::OrMore,
        };
        // Frames of which the gate admits nothing, a part and everything.
        let [mut none, mut part, mut all] = [0; 3];
        for (case, (width, height, window)) in [
            (320, 200, Window::whole(70, 50)),
            (512, 144, Window::whole(171, 48)),
            (192, 90, Window::whole(192, 45)),
            (128, 77, Window::whole(40, 77)),
            (256, 64, Window::whole(300, 30)),
        ]
        .into_iter()
        .enumerate()
        {
            let frame = FrameSize { width, height };
            let bands = Bands::new(width);
            let mut one_by_one: SynchronyGate<u32> = SynchronyGate::new(window, limit);
            let mut batch: SynchronyGate<u32> = SynchronyGate::new(window, limit);
            let mut expected = Vec::new();
            let mut found = Vec::new();
            let mut totals = vec![0];
            let [mut of_one, mut of_batch] = [(); 2].map(|()| Scratch::default());
            for number in 1..=40_u32 {
                let transitions = clouds(u64::from(number) + 1000 * case as u64, width, height);
                let from = number.saturating_sub(number % 4).max(1);
                let counts = count_directions(&transitions);
                let any = counts != [0, 0];
                totals.push(counts[0] + counts[1]);
                one_by_one.push(
                    number,
                    from,
                    number,
                    &transitions,
                    any,
                    Some(counts),
                    &bands,
                );
                let bits = if any {
                    packed(&transitions, width)
                } else {
                    Vec::new()
                };
                batch.push_packed(number, from, number, bits, counts);
                if !number.is_multiple_of(8) {
                    continue;
                }
                let ended = number == 40;
                let mut admitted = Vec::new();
                while let Some((number, _, any)) =
                    one_by_one.next_decided(ended, frame, &mut of_one, &mut admitted, &bands)
                {
                    let none = || vec![None; width * height];
                    expected.push((number, if any { admitted.clone() } else { none() }));
                }
                for decided in batch.decide_batch_packed(ended, frame, &mut of_batch, &bands) {
                    found.push((decided.number, unpacked(&decided, frame)));
                }
                for ((number, expected), (other, found)) in expected.iter().zip(&found) {
                    assert_eq!(number, other);
                    assert!(expected == found, "case {case}, frame {number}");
                }
                assert_eq!(expected.len(), found.len());
                found.clear();
                for (number, admitted) in expected.drain(..) {
                    let total = totals[number as usize];
                    match count_directions(&admitted).iter().sum::<usize>() {
                        0 => none += 1,
                        admitted if admitted == total => all += 1,
                        _ => part += 1,
                    }
                }
            }
        }
        assert!(none > 0 && part > 50 && all > 10, "{none} {part} {all}");
    }

    #[test]
    fn synchrony_gate_release_pass1_buffers_clears_frames_and_spares() {
        let frame = FrameSize {
            width: 64,
            height: 32,
        };
        let window = Window::whole(32, 16);
        let limit = AreaLimit {
            region: crate::rule_set::Region::WholeFrame,
            numerator: 1,
            denominator: 4,
            comparison: crate::rule_set::Comparison::OrMore,
        };
        let bands = Bands::new(frame.width);
        let mut gate = SynchronyGate::new(window, limit);
        let dense = vec![Some(Direction::Rising); frame.width * frame.height];
        let counts = [dense.len(), 0];
        gate.push(1, 1, 1_u32, &dense, true, Some(counts), &bands);
        gate.push(2, 1, 2_u32, &dense, true, Some(counts), &bands);
        let mut scratch = Scratch::default();
        let mut admitted = Vec::new();
        let _ = gate.next_decided(true, frame, &mut scratch, &mut admitted, &bands);
        let has_buffers =
            !gate.frames.is_empty() || !gate.spare.is_empty() || !gate.retired_packed.is_empty();
        assert!(has_buffers);

        gate.release_pass1_buffers();
        assert_eq!(gate.frames.capacity(), 0);
        assert_eq!(gate.spare.capacity(), 0);
        assert_eq!(gate.retired_packed.capacity(), 0);
        assert!(!gate.has_undecided());
    }
}
