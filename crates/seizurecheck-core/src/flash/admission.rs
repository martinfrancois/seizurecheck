//! Admission: which transitions of a frame reach the counting stage.
//!
//! Most rule sets count every transition. WCAG 2.3.1 drops the transitions
//! of a fine, balanced pattern, and the Trace Center 2024 proposal counts a
//! transition only when enough of a window changes in step with it.

use std::collections::VecDeque;

use super::clock::FrameNumber;
use super::detection::{Direction, count_directions};
use super::window::{COARSE_TILE, CoarseTiles, Cover, Integral};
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
    /// Reusable bitset planes for `FinePatternFilter` morphological opening (avoids per-frame `mmap`).
    fine_horiz: Vec<u64>,
    fine_eroded: Vec<u64>,
    fine_prefix: Vec<u64>,
    fine_suffix: Vec<u64>,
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

/// Open squares inside one padded strip of transitions. Every bit
/// in the returned rows belongs to a complete square of one direction.
#[inline]
fn opened<const BLOCK: usize>(mut rows: [u64; 32]) -> [u64; 32] {
    for row in &mut rows {
        let raw = *row;
        for shift in 1..BLOCK {
            *row &= raw >> shift;
        }
    }
    let mut starts = [0_u64; 32];
    for i in 0..=32 - BLOCK {
        let mut solid = rows[i];
        for step in 1..BLOCK {
            solid &= rows[i + step];
        }
        starts[i] = solid;
    }
    let mut opened = [0; 32];
    for i in 0..29 {
        let mut word = starts[i];
        for step in 1..BLOCK {
            word |= starts[i + step];
        }
        let mut out = word;
        for step in 1..BLOCK {
            out |= word << step;
        }
        opened[i + 3] = out;
    }
    opened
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

impl FinePatternFilter {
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
        const BLOCK: usize = 4;
        const SIDE: usize = 6;
        let width = frame.width;
        let height = frame.height;
        let pad = (BLOCK - 1).max(SIDE / 2);
        admitted.resize(transitions.len(), None);
        let jobs = bands.of_mut(admitted).zip(rings).enumerate().collect();
        let results = bands.run(jobs, |(band, (out, mut ring))| {
            let start = band * BAND_ROWS;
            let rows = out.len() / width;
            out.copy_from_slice(&transitions[start * width..][..out.len()]);
            if band_any.is_some_and(|flags| !flags[band]) {
                return (false, None);
            }
            let y0 = start.saturating_sub(pad);
            let y1 = (start + rows + pad).min(height);
            let mut dropped = false;
            for left in (0..width).step_by(56) {
                let x0 = left.saturating_sub(4);
                let x1 = (left + 60).min(width);
                let shift = 4 + x0 - left;
                let mut up = [0_u64; 32];
                let mut down = [0_u64; 32];
                let mut any_up = 0;
                let mut any_down = 0;
                for row in y0..y1 {
                    let part = &transitions[row * width + x0..row * width + x1];
                    let (r, f) = direction_words(part, shift);
                    up[row + 8 - start] = r;
                    down[row + 8 - start] = f;
                    any_up |= r;
                    any_down |= f;
                }
                if any_up == 0 || any_down == 0 {
                    continue;
                }
                let near = |x: u64| {
                    let pair = x | (x << 1);
                    (pair >> 2) | pair | (pair << 2)
                };
                if (near(any_up) | (any_up >> 3)) & any_down == 0 {
                    continue;
                }
                let mut possible = [0u64; 32];
                let mut relevant = 0u64;
                for row in 8..8 + rows {
                    let here = up[row] | down[row];
                    if here == 0 {
                        continue;
                    }
                    let span = |plane: &[u64; 32]| {
                        near(
                            plane[row - 3]
                                | plane[row - 2]
                                | plane[row - 1]
                                | plane[row]
                                | plane[row + 1]
                                | plane[row + 2],
                        )
                    };
                    let active = (up[row] & span(&down)) | (down[row] & span(&up));
                    possible[row] = active;
                    relevant |= active;
                }
                if relevant == 0 {
                    continue;
                }
                let strong_up = opened::<BLOCK>(up);
                let strong_down = opened::<BLOCK>(down);
                for row in 8..8 + rows {
                    let active = possible[row] & !(strong_up[row] | strong_down[row]);
                    let mut todo = (active >> 4) & ((1u64 << 56) - 1);
                    while todo != 0 {
                        let bit = todo.trailing_zeros() as usize;
                        todo &= todo - 1;
                        let mask = ((1_u64 << SIDE) - 1) << (4 + bit - SIDE / 2);
                        let mut rising = 0;
                        let mut falling = 0;
                        for dy in 0..SIDE {
                            rising += (up[row - SIDE / 2 + dy] & mask).count_ones();
                            falling += (down[row - SIDE / 2 + dy] & mask).count_ones();
                        }
                        if self.balance.is_balanced(rising, falling) {
                            dropped = true;
                            out[(row - 8) * width + left + bit] = None;
                        }
                    }
                }
            }
            (dropped, Some((band, ring.record(out, None, plan))))
        });
        let mut any = false;
        let recorded = results
            .into_iter()
            .filter_map(|(dropped, record)| {
                any |= dropped;
                record
            })
            .collect();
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

/// One frame the synchrony gate holds.
#[derive(Clone, Debug)]
struct GateFrame<T> {
    number: FrameNumber,
    /// The oldest frame within the synchrony interval before this one.
    synchronised_from: FrameNumber,
    /// What the caller wants back with the admitted transitions.
    payload: T,
    transitions: Vec<Option<Direction>>,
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
        }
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
            (plane, counts)
        } else {
            (Vec::new(), [0; 2])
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
                let in_step: Vec<&[Option<Direction>]> = self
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
                        other.transitions.as_slice()
                    })
                    .collect();
                let window_pixels = self.window.pixels();
                let limit = self.limit;
                // Union size over `in_step` is bounded above by the sum of per-frame counts.
                if !limit.is_exceeded(total_in_step, window_pixels) {
                    continue;
                }
                let width = frame.width;
                let height = frame.height;
                let tw = width.div_ceil(COARSE_TILE);
                let band_pixels = BAND_ROWS * width;
                let num_bands = height.div_ceil(BAND_ROWS);
                let in_step_ref = &in_step;
                let target = Some(direction);
                // Coarse 16×16 tile precheck (`~33 KB`): skips both 8.3 MB `Integral::fill`
                // and 8.3 MB `Cover::mark` whenever no window can exceed `limit`.
                let band_counts: Vec<Vec<u32>> = bands.run((0..num_bands).collect(), |band| {
                    let first = band * band_pixels;
                    let len = (width * height - first).min(band_pixels);
                    let mut counts = vec![0_u32; tw];
                    if in_step_ref.len() == 1 {
                        let plane = &in_step_ref[0][first..first + len];
                        for row in plane.chunks_exact(width) {
                            for (slot, chunk) in counts.iter_mut().zip(row.chunks(COARSE_TILE)) {
                                let mut c = 0_u32;
                                for &t in chunk {
                                    c += u32::from(t == target);
                                }
                                *slot += c;
                            }
                        }
                    } else {
                        for row_idx in 0..len / width {
                            let row_base = first + row_idx * width;
                            for (tx, slot) in counts.iter_mut().enumerate() {
                                let c0 = tx * COARSE_TILE;
                                let c1 = (c0 + COARSE_TILE).min(width);
                                let mut c = 0_u32;
                                for col in c0..c1 {
                                    let p = row_base + col;
                                    c += u32::from(in_step_ref.iter().any(|pl| pl[p] == target));
                                }
                                *slot += c;
                            }
                        }
                    }
                    counts
                });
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
                let set = &mut scratch.set;
                if let [plane] = in_step.as_slice() {
                    set.fill(frame.width, frame.height, bands, |pixel| {
                        plane[pixel] == Some(direction)
                    });
                } else {
                    set.fill(frame.width, frame.height, bands, |pixel| {
                        in_step.iter().any(|plane| plane[pixel] == Some(direction))
                    });
                }
                let any = scratch.cover.mark(
                    set,
                    self.window.width,
                    self.window.height,
                    bands,
                    |count| limit.is_exceeded(u64::from(count), window_pixels),
                );
                if !any {
                    continue;
                }
                if !admitted_cleared {
                    admitted.clear();
                    admitted.resize(frame.width * frame.height, None);
                    admitted_cleared = true;
                }
                let own = &self.frames[index].transitions;
                let cover = &scratch.cover;
                let width = frame.width;
                let wrote = bands.map(admitted.as_mut_slice(), |first, out_band| {
                    let mut wrote_band = false;
                    let first_row = first / width;
                    let own_band = &own[first..][..out_band.len()];
                    for (row_offset, (own_row, out_row)) in own_band
                        .chunks_exact(width)
                        .zip(out_band.chunks_exact_mut(width))
                        .enumerate()
                    {
                        let row = first_row + row_offset;
                        for (column, (transition, out)) in
                            own_row.iter().zip(out_row.iter_mut()).enumerate()
                        {
                            if *transition == Some(direction) && cover.covers(column, row) {
                                *out = Some(direction);
                                wrote_band = true;
                            }
                        }
                    }
                    wrote_band
                });
                any_admitted |= wrote.contains(&true);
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
            if oldest.transitions.capacity() > 0 {
                self.spare.push(oldest.transitions);
            }
        }
        Some((number, payload, any_admitted))
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use super::*;
    use crate::flash::counting::Counter;

    // Count each clipped 6 by 6 box directly. A solid 4 by 4 block protects
    // every transition it covers, even when the surrounding box balances.
    fn expected_admissions(
        transitions: &[Option<Direction>],
        frame: FrameSize,
    ) -> Vec<Option<Direction>> {
        let FrameSize { width, height } = frame;
        let mut expected = transitions.to_vec();
        for row in 0..height {
            let top = row.saturating_sub(3);
            let bottom = (row + 3).min(height);
            for column in 0..width {
                let index = row * width + column;
                let Some(direction) = transitions[index] else {
                    continue;
                };
                let left = column.saturating_sub(3);
                let right = (column + 3).min(width);
                let (mut rising, mut falling) = (0_u32, 0_u32);
                for box_row in top..bottom {
                    for box_column in left..right {
                        match transitions[box_row * width + box_column] {
                            Some(Direction::Rising) => rising += 1,
                            Some(Direction::Falling) => falling += 1,
                            None => {}
                        }
                    }
                }
                if rising.abs_diff(falling) * 4 <= rising + falling {
                    let protected = (top..=row).any(|y| {
                        (left..=column).any(|x| {
                            y + 4 <= height
                                && x + 4 <= width
                                && (y..y + 4).all(|r| {
                                    (x..x + 4)
                                        .all(|c| transitions[r * width + c] == Some(direction))
                                })
                        })
                    });
                    if !protected {
                        expected[index] = None;
                    }
                }
            }
        }
        expected
    }

    fn check_filter(transitions: &[Option<Direction>], frame: FrameSize, bands: &Bands) {
        let filter = FinePatternFilter {
            block: 4,
            balance_box: 6,
            balance: BalanceLimit::share(1, 4),
        };
        let expected = expected_admissions(transitions, frame);
        let width = u32::try_from(frame.width).unwrap();
        let mut counter = Counter::new(width, transitions.len(), &[1], None);
        // The fused path starts once the first frame has allocated the rings.
        let initial = vec![Some(Direction::Rising); transitions.len()];
        counter.record(&initial, None, 1, 1, None, bands);
        let mut separate = counter.clone();
        separate.record(&expected, None, 2, 1, None, bands);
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
        assert_eq!(admitted, expected, "admissions for {frame:?}");
        assert_eq!(dropped, transitions != expected, "warning for {frame:?}");
        assert_eq!(
            counter.flash_area(2, 1, bands),
            separate.flash_area(2, 1, bands)
        );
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

    #[test]
    fn packed_admission_matches_counting_at_strip_and_band_boundaries() {
        for width in [
            1_usize, 3, 6, 31, 32, 33, 55, 56, 57, 64, 111, 112, 113, 193,
        ] {
            for threads in [1, 3] {
                let bands =
                    Bands::with_threads(width, NonZeroUsize::new(threads).unwrap()).unwrap();
                for height in [1, 6, 16, 17, 33] {
                    let frame = FrameSize { width, height };
                    let mut transitions = vec![None; width * height];
                    for (i, event) in transitions.iter_mut().enumerate() {
                        *event = match mixed(686, i as u64) % 4 {
                            0 => None,
                            1 | 2 => Some(Direction::Rising),
                            _ => Some(Direction::Falling),
                        };
                    }
                    check_filter(&transitions, frame, &bands);

                    // Solid blocks cross the strip edges and the boundary at row 16.
                    // The last band is empty when the frame has 33 rows.
                    for (i, event) in transitions.iter_mut().enumerate() {
                        let (x, y) = (i % width, i / width);
                        *event = if y >= 32 {
                            None
                        } else if (14..18).contains(&y)
                            && [32, 56, 112]
                                .iter()
                                .any(|&edge| x + 2 >= edge && x < edge + 2)
                        {
                            Some(Direction::Rising)
                        } else {
                            Some(Direction::Falling)
                        };
                    }
                    check_filter(&transitions, frame, &bands);
                }
            }
        }
    }

    #[test]
    fn packed_admission_includes_exact_balance_ties() {
        let frame = FrameSize {
            width: 113,
            height: 17,
        };
        let bands = Bands::new(frame.width);
        // Each complete box sees one tile. A 20 to 12 split differs by
        // exactly a quarter of 32 transitions. A 21 to 12 split exceeds it.
        for (rising, falling) in [(18, 18), (22, 14), (23, 13), (20, 12), (21, 12)] {
            let mut transitions = vec![None; frame.width * frame.height];
            for (i, event) in transitions.iter_mut().enumerate() {
                let in_tile = (i / frame.width % 6) * 6 + (i % frame.width % 6);
                *event = if in_tile < rising {
                    Some(Direction::Rising)
                } else if in_tile < rising + falling {
                    Some(Direction::Falling)
                } else {
                    None
                };
            }
            check_filter(&transitions, frame, &bands);
        }
    }
}
