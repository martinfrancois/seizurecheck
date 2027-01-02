//! Flashes that move: the changes of a frame are linked to the opposite
//! changes before them that lie in the same place, or where the object that
//! shows them has moved to since.
//!
//! Each pixel's own count misses a flash on an object that moves, because no
//! pixel stays under the object for long enough. This count reads the same
//! transitions, but asks how much of the frame changes at once and how often
//! that happens in a row. The rule is decided in
//! `docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md`.
//!
//! The frame is split into square cells of [`CELL`] pixels a side, and each cell
//! holds how many of its pixels brighten and how many darken, so an area is
//! an exact number of pixels. A window is measured on the whole cells inside
//! it, which never finds more than it holds. Pixels in one cell are in the
//! same place.

#[cfg(target_arch = "x86_64")]
mod avx2;
mod pieces;

use std::collections::VecDeque;

use super::admission::PackedBandBits;
use super::clock::FrameNumber;
use super::counting::Bounds;
use super::detection::Direction;
use crate::rule_set::{AreaLimit, StrengthLimit};
use pieces::{Cells, Piece, fullest_window};

/// The side of a cell in pixels on a frame of [`CELLS_ACROSS`] of them or more
/// each way.
const CELL: usize = 8;

/// The fewest cells across the shorter side of a frame, down to cells of one
/// pixel, so that a cell stays a small part of a small frame.
const CELLS_ACROSS: usize = 8;

/// The side of a cell of a frame of `width` by `height` pixels: a power of 2,
/// at most [`CELL`].
pub(crate) fn cell_side(width: usize, height: usize) -> usize {
    let mut side = CELL;
    while side > 1 && width.min(height) < side * CELLS_ACROSS {
        side /= 2;
    }
    side
}

/// The parts of a cell in which the centre of a change is measured.
const CENTRE_UNITS: i64 = 256;

/// The most earlier changes that one is linked to, the newest ones, and how
/// many changes back they can lie. Both are far more than a row needs at the
/// frame rates of video. They keep the memory of a file with thousands of
/// frames a second in proportion to its frame rate, and not to the square of it.
const MOST_LINKS: usize = 64;
const LONGEST_LINK: usize = 1024;

/// How many pixels of each cell brighten and darken at one frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CellCounts {
    /// The side of a cell in pixels.
    side: usize,
    columns: usize,
    /// Rows of cells, each `columns` long. A cell has at most 64 pixels.
    rising: Vec<u8>,
    falling: Vec<u8>,
}

/// Per-band cell counts together with precomputed rising/falling pixel totals so frame reduction
/// can check area limits without scanning every band's cell buffers.
#[derive(Clone, Debug)]
pub(crate) struct BandCells {
    pub(crate) cells: CellCounts,
    pub(crate) rising: u64,
    pub(crate) falling: u64,
}

impl BandCells {
    pub(crate) fn empty(width: usize, rows: usize, side: usize) -> Self {
        Self {
            cells: CellCounts::empty(width, rows, side),
            rising: 0,
            falling: 0,
        }
    }

    /// The `transitions` of a band of whole rows, of `width` pixels each.
    pub(crate) fn of(width: usize, side: usize, transitions: &[Option<Direction>]) -> Self {
        let mut cells = CellCounts::empty(width, transitions.len() / width, side);
        cells.add(width, 0, transitions);
        Self {
            rising: pixels_of(&cells.rising),
            falling: pixels_of(&cells.falling),
            cells,
        }
    }

    /// Adds a tile's packed rising/falling bitsets, using `nz_blocks` when present to skip all-zero
    /// 64-pixel blocks and accumulating `(rising, falling)` totals simultaneously.
    pub(crate) fn add_bits_nz(
        &mut self,
        width: usize,
        rows: core::ops::Range<usize>,
        rising: &[u64],
        falling: &[u64],
        nz_blocks: Option<u64>,
    ) {
        #[cfg(target_arch = "x86_64")]
        if self.add_rows_at_once(width, &rows, [rising, falling]) {
            return;
        }
        self.add_bits_by_block(width, rows, rising, falling, nz_blocks);
    }

    /// [`Self::add_bits_nz`] for every processor.
    fn add_bits_by_block(
        &mut self,
        width: usize,
        rows: core::ops::Range<usize>,
        rising: &[u64],
        falling: &[u64],
        nz_blocks: Option<u64>,
    ) {
        if let Some(columns) = self.columns_with_bits(width, &rows, nz_blocks) {
            self.add_tile_rows(width, &rows, columns, |block| {
                [rising[block], falling[block]]
            });
            return;
        }
        let (r_add, f_add) = self.cells.add_bits_counted(width, rows, rising, falling);
        self.rising += r_add;
        self.falling += f_add;
    }

    /// Adds `rows` of a width of whole blocks with AVX2. Returns `false`, and adds nothing, without it and unless the
    /// rows lie in the same row of cells.
    #[cfg(target_arch = "x86_64")]
    fn add_rows_at_once(
        &mut self,
        width: usize,
        rows: &core::ops::Range<usize>,
        [rising, falling]: [&[u64]; 2],
    ) -> bool {
        if self.cells.side == CELL
            && width.is_multiple_of(64)
            && !rows.is_empty()
            && rows.start / CELL == (rows.end - 1) / CELL
            && let Some(avx2) = crate::simd::avx2()
        {
            let words = width / 64;
            let first = rows.start / CELL * self.cells.columns;
            for (bits, cells, total) in [
                (rising, &mut self.cells.rising, &mut self.rising),
                (falling, &mut self.cells.falling, &mut self.falling),
            ] {
                let bits = &bits[..rows.len() * words];
                *total += avx2::add_rows(avx2, bits, words, &mut cells[first..]);
            }
            return true;
        }
        false
    }

    /// The columns of blocks in which `nz_blocks` names a block of the tile, one bit each. `None`
    /// without `nz_blocks`, and unless the tile has at most 64 blocks, one or two rows in the same
    /// row of cells, and a width of whole blocks.
    fn columns_with_bits(
        &self,
        width: usize,
        rows: &core::ops::Range<usize>,
        nz_blocks: Option<u64>,
    ) -> Option<u64> {
        let blocks = width / 64;
        let fits = self.cells.side == CELL
            && width.is_multiple_of(64)
            && (1..=2).contains(&rows.len())
            && rows.start / CELL == (rows.end - 1) / CELL
            && blocks * rows.len() <= 64;
        let nz = nz_blocks.filter(|_| fits)?;
        Some(if rows.len() == 2 {
            (nz | nz >> blocks) & (u64::MAX >> (64 - blocks))
        } else {
            nz
        })
    }

    /// Adds one or two rows, both at once, in the `block_columns` that have a bit. `block`
    /// gives the pixels of a block of the tile that brighten and that darken.
    #[inline]
    fn add_tile_rows(
        &mut self,
        width: usize,
        rows: &core::ops::Range<usize>,
        mut block_columns: u64,
        block: impl Fn(usize) -> [u64; 2],
    ) {
        let first_cell = rows.start / CELL * self.cells.columns;
        while block_columns != 0 {
            let column = block_columns.trailing_zeros() as usize;
            block_columns &= block_columns - 1;
            let above = block(column);
            let below = if rows.len() == 2 {
                block(width / 64 + column)
            } else {
                [0; 2]
            };
            for (direction, (cells, total)) in [
                (&mut self.cells.rising, &mut self.rising),
                (&mut self.cells.falling, &mut self.falling),
            ]
            .into_iter()
            .enumerate()
            {
                if above[direction] | below[direction] != 0 {
                    let ones =
                        ones_of_each_byte(above[direction]) + ones_of_each_byte(below[direction]);
                    *total += ones.wrapping_mul(0x0101_0101_0101_0101) >> 56;
                    let cells = &mut cells[first_cell + column * 8..].as_chunks_mut::<8>().0[0];
                    *cells = (u64::from_le_bytes(*cells) + ones).to_le_bytes();
                }
            }
        }
    }

    /// [`Self::add_bits_nz`] with the transitions of a tile that `strong` holds too.
    pub(crate) fn add_strong_bits(
        &mut self,
        width: usize,
        rows: core::ops::Range<usize>,
        [rising, falling]: [&[u64]; 2],
        strong: &[u64],
        nz_blocks: Option<u64>,
    ) {
        #[cfg(target_arch = "x86_64")]
        {
            let blocks = rows.len() * width / 64;
            if blocks <= 64 {
                let mut both = [[0; 64]; 2];
                for (both, own) in both.iter_mut().zip([rising, falling]) {
                    for ((both, own), strong) in both.iter_mut().zip(own).zip(strong) {
                        *both = own & strong;
                    }
                }
                if self.add_rows_at_once(width, &rows, [&both[0][..blocks], &both[1][..blocks]]) {
                    return;
                }
            }
        }
        self.add_strong_bits_by_block(width, rows, [rising, falling], strong, nz_blocks);
    }

    /// [`Self::add_strong_bits`] for every processor.
    fn add_strong_bits_by_block(
        &mut self,
        width: usize,
        rows: core::ops::Range<usize>,
        [rising, falling]: [&[u64]; 2],
        strong: &[u64],
        nz_blocks: Option<u64>,
    ) {
        if let Some(columns) = self.columns_with_bits(width, &rows, nz_blocks) {
            self.add_tile_rows(width, &rows, columns, |block| {
                [
                    rising[block] & strong[block],
                    falling[block] & strong[block],
                ]
            });
            return;
        }
        let both = |bits: &[u64]| -> Vec<u64> {
            bits.iter()
                .zip(strong)
                .map(|(own, strong)| own & strong)
                .collect()
        };
        self.add_bits_by_block(width, rows, &both(rising), &both(falling), nz_blocks);
    }

    /// Adds row-strided packed bitsets (`words_per_row` words per row) for `rows` and updates
    /// `(rising, falling)` totals (used to backfill earlier tiles of a band when a detection
    /// diverges from its paired packed detection mid-band).
    pub(crate) fn add_bits_strided(
        &mut self,
        width: usize,
        rows: core::ops::Range<usize>,
        words_per_row: usize,
        rising: &[u64],
        falling: &[u64],
    ) {
        let (r_add, f_add) =
            self.cells
                .add_bits_strided_counted(width, rows, words_per_row, rising, falling);
        self.rising += r_add;
        self.falling += f_add;
    }

    /// Adds transitions of the band's rows in 64-pixel blocks where `changed[blk] != 0`, without
    /// allocating intermediate bitset vectors.
    pub(crate) fn add_changed(
        &mut self,
        width: usize,
        transitions: &[Option<Direction>],
        changed: &[u64],
    ) {
        let (r_add, f_add) = self.cells.add_changed_counted(width, transitions, changed);
        self.rising += r_add;
        self.falling += f_add;
    }
}

impl CellCounts {
    /// No change in `rows` rows of a frame `width` pixels wide whose cells
    /// have the side `side`.
    pub(crate) fn empty(width: usize, rows: usize, side: usize) -> Self {
        let columns = width.div_ceil(side);
        let cells = columns * rows.div_ceil(side);
        Self {
            side,
            columns,
            rising: vec![0; cells],
            falling: vec![0; cells],
        }
    }

    /// Adds one packed band (`words_per_row` words per row) into `self`, using 8-row-in-register
    /// accumulation when `side == CELL && width % 64 == 0 && first_row % CELL == 0`.
    fn add_packed_band(
        &mut self,
        width: usize,
        first_row: usize,
        rows: usize,
        words_per_row: usize,
        rise_b: &[u64],
        fall_b: &[u64],
    ) {
        if self.side == CELL && width.is_multiple_of(64) && first_row.is_multiple_of(CELL) {
            #[cfg(target_arch = "x86_64")]
            if let Some(avx2) = crate::simd::avx2() {
                let first = first_row / CELL * self.columns;
                for (bits, counts) in [(rise_b, &mut self.rising), (fall_b, &mut self.falling)] {
                    let bits = &bits[..rows * words_per_row];
                    let counts = counts[first..].chunks_exact_mut(self.columns);
                    for (bits, counts) in bits.chunks(CELL * words_per_row).zip(counts) {
                        avx2::add_rows(avx2, bits, words_per_row, counts);
                    }
                }
                return;
            }
            for (bits, counts) in [(rise_b, &mut self.rising), (fall_b, &mut self.falling)] {
                let mut r0 = 0;
                while r0 < rows {
                    let r_end = (r0 + CELL).min(rows);
                    let cell_row = (first_row + r0) / CELL;
                    let dst = &mut counts[cell_row * self.columns..][..self.columns];
                    let (chunks, _) = dst.as_chunks_mut::<8>();
                    for (w_col, cell_chunk) in chunks.iter_mut().enumerate() {
                        let mut acc = 0_u64;
                        for r in r0..r_end {
                            let w = bits[r * words_per_row + w_col];
                            if w != 0 {
                                acc += ones_of_each_byte(w);
                            }
                        }
                        if acc != 0 {
                            *cell_chunk = acc.to_le_bytes();
                        }
                    }
                    r0 = r_end;
                }
            }
        } else {
            self.add_bits_strided(
                width,
                first_row..first_row + rows,
                words_per_row,
                rise_b,
                fall_b,
            );
        }
    }

    /// Builds whole-frame cell counts directly from per-band 1-bit packed `(rise, fall)` planes,
    /// accumulating all 8 rows of each cell row in registers when `side == 8 && width % 64 == 0`.
    pub(crate) fn from_packed_bands(
        width: usize,
        height: usize,
        band_rows: usize,
        packed: &[Option<PackedBandBits>],
    ) -> Self {
        let side = cell_side(width, height);
        let mut all = Self::empty(width, height, side);
        let words_per_row = width.div_ceil(64);
        for (band, opt) in packed.iter().enumerate() {
            let Some((rise_b, fall_b)) = opt.as_ref() else {
                continue;
            };
            let first_row = band * band_rows;
            let rows = band_rows.min(height - first_row);
            all.add_packed_band(width, first_row, rows, words_per_row, rise_b, fall_b);
        }
        all
    }

    /// Assembles whole-frame cell counts from pre-totaled [`BandCells`], using `fallback_packed`
    /// only for bands where `band_uses_fallback[band]` is `true`.
    pub(crate) fn from_band_cells(
        width: usize,
        height: usize,
        band_rows: usize,
        band_cells: &[Option<BandCells>],
        fallback_packed: Option<(&[Option<PackedBandBits>], &[bool])>,
    ) -> Self {
        let side = cell_side(width, height);
        let mut all = Self::empty(width, height, side);
        let words_per_row = width.div_ceil(64);
        for (band, slot) in band_cells.iter().enumerate() {
            if let Some(bc) = slot.as_ref() {
                let from = band * (band_rows / side) * all.columns;
                all.rising[from..][..bc.cells.rising.len()].copy_from_slice(&bc.cells.rising);
                all.falling[from..][..bc.cells.falling.len()].copy_from_slice(&bc.cells.falling);
            } else if let Some((packed, uses_fallback)) = fallback_packed
                && uses_fallback.get(band).copied().unwrap_or(false)
                && let Some((rise_b, fall_b)) = packed.get(band).and_then(Option::as_ref)
            {
                let first_row = band * band_rows;
                let rows = band_rows.min(height - first_row);
                all.add_packed_band(width, first_row, rows, words_per_row, rise_b, fall_b);
            }
        }
        all
    }

    /// Adds row-strided packed bitsets (`words_per_row` words per row, padded per row) for `rows`.
    pub(crate) fn add_bits_strided(
        &mut self,
        width: usize,
        rows: core::ops::Range<usize>,
        words_per_row: usize,
        rising: &[u64],
        falling: &[u64],
    ) {
        let _ = self.add_bits_strided_counted(width, rows, words_per_row, rising, falling);
    }

    fn add_bits_strided_counted(
        &mut self,
        width: usize,
        rows: core::ops::Range<usize>,
        words_per_row: usize,
        rising: &[u64],
        falling: &[u64],
    ) -> (u64, u64) {
        let mut totals = [0_u64; 2];
        let whole_words = self.side == CELL && width.is_multiple_of(64);
        for (dir_idx, (bits, counts)) in [(rising, &mut self.rising), (falling, &mut self.falling)]
            .into_iter()
            .enumerate()
        {
            let mut dir_total = 0_u64;
            for (line, row) in rows.clone().enumerate() {
                let cells = &mut counts[row / self.side * self.columns..][..self.columns];
                let row_words = &bits[line * words_per_row..][..words_per_row];
                if whole_words {
                    for (cells, &word) in cells.as_chunks_mut::<8>().0.iter_mut().zip(row_words) {
                        if word != 0 {
                            let bytes = ones_of_each_byte(word);
                            dir_total += bytes.wrapping_mul(0x0101_0101_0101_0101) >> 56;
                            let sum = u64::from_le_bytes(*cells) + bytes;
                            *cells = sum.to_le_bytes();
                        }
                    }
                    continue;
                }
                for (w_idx, &word) in row_words.iter().enumerate() {
                    let mut seen = word;
                    if seen == 0 {
                        continue;
                    }
                    let base = w_idx * 64;
                    let taken = (width - base).min(64);
                    if taken < 64 {
                        seen &= (1_u64 << taken) - 1;
                    }
                    if self.side == CELL {
                        let bytes = ones_of_each_byte(seen);
                        dir_total += bytes.wrapping_mul(0x0101_0101_0101_0101) >> 56;
                        for (cell, ones) in cells[base / CELL..].iter_mut().zip(bytes.to_le_bytes())
                        {
                            *cell += ones;
                        }
                    } else {
                        while seen != 0 {
                            cells[(base + seen.trailing_zeros() as usize) / self.side] += 1;
                            dir_total += 1;
                            seen &= seen - 1;
                        }
                    }
                }
            }
            totals[dir_idx] = dir_total;
        }
        (totals[0], totals[1])
    }

    /// Adds contiguous 64-pixel packed `(rising, falling)` blocks for `rows` and returns
    /// `(rising_added, falling_added)`.
    fn add_bits_counted(
        &mut self,
        width: usize,
        rows: core::ops::Range<usize>,
        rising: &[u64],
        falling: &[u64],
    ) -> (u64, u64) {
        let mut totals = [0_u64; 2];
        let whole_words = self.side == CELL && width.is_multiple_of(64);
        for (dir_idx, (bits, counts)) in [(rising, &mut self.rising), (falling, &mut self.falling)]
            .into_iter()
            .enumerate()
        {
            let mut dir_total = 0_u64;
            for (line, row) in rows.clone().enumerate() {
                let cells = &mut counts[row / self.side * self.columns..][..self.columns];
                if whole_words {
                    let words = &bits[line * width / 64..][..width / 64];
                    for (cells, &word) in cells.as_chunks_mut::<8>().0.iter_mut().zip(words) {
                        if word != 0 {
                            let bytes = ones_of_each_byte(word);
                            dir_total += bytes.wrapping_mul(0x0101_0101_0101_0101) >> 56;
                            let sum = u64::from_le_bytes(*cells) + bytes;
                            *cells = sum.to_le_bytes();
                        }
                    }
                    continue;
                }
                let mut pixel = 0;
                while pixel < width {
                    let at = line * width + pixel;
                    let (word, shift) = (at / 64, at % 64);
                    let mut seen = bits[word] >> shift;
                    if shift > 0 && word + 1 < bits.len() {
                        seen |= bits[word + 1] << (64 - shift);
                    }
                    let taken = (width - pixel).min(64);
                    if taken < 64 {
                        seen &= (1 << taken) - 1;
                    }
                    if seen != 0 {
                        if self.side == CELL {
                            let bytes = ones_of_each_byte(seen);
                            dir_total += bytes.wrapping_mul(0x0101_0101_0101_0101) >> 56;
                            for (cell, ones) in
                                cells[pixel / CELL..].iter_mut().zip(bytes.to_le_bytes())
                            {
                                *cell += ones;
                            }
                        } else {
                            while seen != 0 {
                                cells[(pixel + seen.trailing_zeros() as usize) / self.side] += 1;
                                dir_total += 1;
                                seen &= seen - 1;
                            }
                        }
                    }
                    pixel += taken;
                }
            }
            totals[dir_idx] = dir_total;
        }
        (totals[0], totals[1])
    }

    /// Direct zero-allocation counting of non-zero `changed` 64-pixel blocks, returning
    /// `(rising_added, falling_added)`.
    fn add_changed_counted(
        &mut self,
        width: usize,
        transitions: &[Option<Direction>],
        changed: &[u64],
    ) -> (u64, u64) {
        let mut r_total = 0_u64;
        let mut f_total = 0_u64;
        let fast_8 = self.side == CELL && width.is_multiple_of(64);
        for (index, block) in transitions.chunks(64).enumerate() {
            if changed[index] == 0 {
                continue;
            }
            let base = index * 64;
            if fast_8 {
                let row = base / width;
                let col = base - row * width;
                let cell_off = (row / CELL) * self.columns + (col / CELL);
                let (chunks, _) = block.as_chunks::<CELL>();
                for (c_off, pixels) in chunks.iter().enumerate() {
                    let mut r = 0_u8;
                    let mut f = 0_u8;
                    for &tr in pixels {
                        r += u8::from(tr == Some(Direction::Rising));
                        f += u8::from(tr == Some(Direction::Falling));
                    }
                    self.rising[cell_off + c_off] += r;
                    self.falling[cell_off + c_off] += f;
                    r_total += u64::from(r);
                    f_total += u64::from(f);
                }
            } else {
                for (off, &tr) in block.iter().enumerate() {
                    let Some(dir) = tr else {
                        continue;
                    };
                    let px = base + off;
                    let row = px / width;
                    let col = px - row * width;
                    let cell = (row / self.side) * self.columns + (col / self.side);
                    match dir {
                        Direction::Rising => {
                            self.rising[cell] += 1;
                            r_total += 1;
                        }
                        Direction::Falling => {
                            self.falling[cell] += 1;
                            f_total += 1;
                        }
                    }
                }
            }
        }
        (r_total, f_total)
    }

    /// Adds the transitions of the rows from `first_row` on.
    pub(crate) fn add(
        &mut self,
        width: usize,
        first_row: usize,
        transitions: &[Option<Direction>],
    ) {
        for (row, line) in transitions.chunks(width).enumerate() {
            let cells = (first_row + row) / self.side * self.columns;
            let rising = &mut self.rising[cells..][..self.columns];
            let falling = &mut self.falling[cells..][..self.columns];
            let counts = rising.iter_mut().zip(falling);
            if self.side == CELL {
                // A length that the compiler knows makes this several times faster.
                let (whole, rest) = line.as_chunks::<CELL>();
                for ((rising, falling), &pixels) in counts.zip(whole) {
                    add_pixels_8(pixels, rising, falling);
                }
                if !rest.is_empty() {
                    let last = cells + self.columns - 1;
                    add_pixels(rest, &mut self.rising[last], &mut self.falling[last]);
                }
            } else {
                for ((rising, falling), pixels) in counts.zip(line.chunks(self.side)) {
                    add_pixels(pixels, rising, falling);
                }
            }
        }
    }

    /// Builds whole-frame cell counts from per-band transition slices in parallel when
    /// `bands` has multiple worker threads and `side == CELL` (so each 16-row band owns 2
    /// disjoint cell rows).
    pub(crate) fn from_transitions(
        width: usize,
        height: usize,
        transitions: &[Option<Direction>],
        band_any: &[bool],
        bands: &crate::bands::Bands,
    ) -> Self {
        let side = cell_side(width, height);
        let mut cells = Self::empty(width, height, side);
        let band_rows = crate::bands::BAND_ROWS;
        let band_pixels = width * band_rows;
        if !bands.is_single_threaded()
            && side == CELL
            && band_rows.is_multiple_of(CELL)
            && height > band_rows
        {
            let cell_rows_per_band = band_rows / CELL;
            let cell_band_len = cell_rows_per_band * cells.columns;
            let columns = cells.columns;
            let jobs: Vec<_> = transitions
                .chunks(band_pixels)
                .zip(cells.rising.chunks_mut(cell_band_len))
                .zip(cells.falling.chunks_mut(cell_band_len))
                .enumerate()
                .filter(|(b, _)| band_any.get(*b).copied().unwrap_or(true))
                .collect();
            if !jobs.is_empty() {
                bands.run(jobs, |(_, ((rows, rising_band), falling_band))| {
                    if width.is_multiple_of(CELL)
                        && rows.len().is_multiple_of(width * CELL)
                        && let Some(&first) = rows.first()
                        && rows.iter().all(|&t| t == first)
                    {
                        match first {
                            None => {}
                            Some(Direction::Rising) => rising_band.fill(64),
                            Some(Direction::Falling) => falling_band.fill(64),
                        }
                        return;
                    }
                    for (row, line) in rows.chunks(width).enumerate() {
                        let cell_off = (row / CELL) * columns;
                        let rising = &mut rising_band[cell_off..][..columns];
                        let falling = &mut falling_band[cell_off..][..columns];
                        let (whole, rest) = line.as_chunks::<CELL>();
                        for ((r_out, f_out), &pixels) in rising.iter_mut().zip(falling).zip(whole) {
                            add_pixels_8(pixels, r_out, f_out);
                        }
                        if !rest.is_empty() {
                            let last = cell_off + columns - 1;
                            add_pixels(rest, &mut rising_band[last], &mut falling_band[last]);
                        }
                    }
                });
            }
            return cells;
        }
        let fast_uniform_band =
            side == CELL && width.is_multiple_of(CELL) && band_rows.is_multiple_of(CELL);
        let cell_band_len = (band_rows / side) * cells.columns;
        for (band, rows) in transitions.chunks(band_pixels).enumerate() {
            if band_any.get(band).copied().unwrap_or(true) {
                if fast_uniform_band
                    && rows.len().is_multiple_of(width * CELL)
                    && let Some(&first) = rows.first()
                    && rows.iter().all(|&t| t == first)
                {
                    let off = band * cell_band_len;
                    let band_cells = (rows.len() / (width * CELL)) * cells.columns;
                    match first {
                        None => {}
                        Some(Direction::Rising) => {
                            cells.rising[off..off + band_cells].fill(64);
                        }
                        Some(Direction::Falling) => {
                            cells.falling[off..off + band_cells].fill(64);
                        }
                    }
                    continue;
                }
                cells.add(width, band * band_rows, rows);
            }
        }
        cells
    }
}

/// Adds how many of 8 consecutive `pixels` brighten and darken. It reads them as one word of 8
/// bytes. Where nothing changes, one comparison is all it takes.
#[inline]
fn add_pixels_8(pixels: [Option<Direction>; CELL], rising: &mut u8, falling: &mut u8) {
    const ONES: u64 = 0x0101_0101_0101_0101;
    // The compiler keeps an `Option<Direction>` as these bytes, so that turning 8 of them into a
    // word takes one load. With other numbers it would go through them one by one.
    let word = u64::from_le_bytes(pixels.map(|transition| match transition {
        Some(Direction::Rising) => 0,
        Some(Direction::Falling) => 1,
        None => 2,
    }));
    if word == 2 * ONES {
        return;
    }
    // The highest byte of the product is the sum of the 8 bytes, each 0 or 1.
    let sum = |bytes: u64| bytes.wrapping_mul(ONES).to_be_bytes()[0];
    let darker = sum(word & ONES);
    let same = sum((word >> 1) & ONES);
    *rising += 8 - darker - same;
    *falling += darker;
}

impl CellCounts {
    /// Adds the transitions of the rows from `first_row` on whose change from
    /// their origin to the luminance of the frame exceeds `limit`.
    pub(crate) fn add_strong(
        &mut self,
        width: usize,
        first_row: usize,
        transitions: &[Option<Direction>],
        [origins, now]: [&[u32]; 2],
        limit: StrengthLimit,
    ) {
        let rows = transitions
            .chunks(width)
            .zip(origins.chunks(width))
            .zip(now.chunks(width));
        for (row, ((line, origins), now)) in rows.enumerate() {
            let cells = (first_row + row) / self.side * self.columns;
            let counts = self.rising[cells..][..self.columns]
                .iter_mut()
                .zip(&mut self.falling[cells..][..self.columns]);
            let pixels = line
                .chunks(self.side)
                .zip(origins.chunks(self.side))
                .zip(now.chunks(self.side));
            for ((rising, falling), ((pixels, origins), now)) in counts.zip(pixels) {
                for ((transition, &origin), &now) in pixels.iter().zip(origins).zip(now) {
                    let Some(direction) = transition else {
                        continue;
                    };
                    let strong = limit.is_exceeded(origin.min(now), origin.max(now));
                    match direction {
                        Direction::Rising => *rising += u8::from(strong),
                        Direction::Falling => *falling += u8::from(strong),
                    }
                }
            }
        }
    }
}

/// The cell of side `side` that holds `pixel`, both counted row by row, in rows
/// of `width` pixels.
pub(crate) const fn cell_of(pixel: usize, width: usize, side: usize) -> usize {
    pixel / width / side * width.div_ceil(side) + pixel % width / side
}

/// Adds how many of `pixels` brighten and darken.
#[inline]
fn add_pixels(pixels: &[Option<Direction>], rising: &mut u8, falling: &mut u8) {
    for &transition in pixels {
        *rising += u8::from(transition == Some(Direction::Rising));
        *falling += u8::from(transition == Some(Direction::Falling));
    }
}

/// The part of a change that breaks an area limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MovingArea {
    pub(crate) pixels: u64,
    /// The rectangle around the whole change.
    pub(crate) bounds: Bounds,
    /// The window that holds `pixels`, when the limit is one of a window.
    pub(crate) window: Option<Bounds>,
}

/// Where the flashes that move and break the limit were, in whole cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reach {
    /// The rectangle around every change of their rows.
    pub(crate) around: Bounds,
    /// The side of a cell in pixels.
    pub(crate) side: u32,
}

impl Reach {
    /// The reach of both, in one video.
    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            around: self.around.union(other.around),
            side: self.side,
        }
    }

    /// Whether it lies in the cells that hold `pixels`.
    pub(crate) fn stays_in(self, pixels: Bounds) -> bool {
        let first = |pixel: u32| pixel / self.side * self.side;
        first(pixels.left) <= self.around.left
            && first(pixels.top) <= self.around.top
            && self.around.right <= pixels.right.next_multiple_of(self.side)
            && self.around.bottom <= pixels.bottom.next_multiple_of(self.side)
    }
}

/// How far an object went, in [`CENTRE_UNITS`] of a cell across and down, and
/// in what time.
type Path = ([i64; 2], i64);

/// A change that another one continues.
#[derive(Clone, Copy, Debug)]
struct Link {
    /// The number of the earlier change in the order they came.
    to: u64,
    /// The oldest frame the link was read from. The link holds only while the
    /// counting window reaches it, so that a count depends on nothing older
    /// than its window, see
    /// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
    reads: FrameNumber,
    /// The way the object went while it was shown, when the earlier change
    /// showed it and this one hid it.
    path: Option<Path>,
    /// How many cells the earlier change moves to lie on this one: the shift
    /// that the link was found with, and the way the centres went. A link in
    /// place holds for a large part of an object, and only the way finds a
    /// small part of the same object again.
    shifts: [[i64; 2]; 2],
}

/// The pixels that change in one direction at one frame and break the area
/// limit.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    direction: Direction,
    patch: Patch,
    pixels: u64,
    /// Column and row in [`CENTRE_UNITS`] of a cell.
    centre: [i64; 2],
    area: MovingArea,
    /// The pixels that change by more than a relaxed tier allows, where they
    /// break the area limit too, see [`Finder::mark_strong`].
    strong: Option<Patch>,
}

/// A part of a frame and what it follows.
#[derive(Clone, Debug)]
struct Change {
    part: Part,
    number: FrameNumber,
    /// The frame of the first change it goes on from: a light that gets
    /// brighter over several frames changes once, when it starts to.
    starts: FrameNumber,
    /// The oldest frame within the merge interval before `starts`.
    merge_from: FrameNumber,
    /// The oldest frame inside the counting window that ends with it.
    window_from: FrameNumber,
    pts: i64,
    /// The time of the frame before the change.
    before: i64,
    /// Whether it is the edge of something that moves, see
    /// [`MovingFlashes::is_an_edge`]. No row goes through an edge. Nothing
    /// else asks, or a count would depend on more than two windows.
    edge: bool,
    /// Oldest first, at most [`MOST_LINKS`].
    links: Vec<Link>,
}

/// The longest row that ends with a change.
#[derive(Clone)]
struct Row {
    length: usize,
    area: MovingArea,
    /// The rectangle around it and every change that leads to it, also those
    /// that another one took the place of.
    around: Bounds,
    /// The frame of the change before the last one.
    before: Option<FrameNumber>,
    through: Through,
}

/// The largest of `areas`.
fn largest(areas: impl Iterator<Item = MovingArea>) -> Option<MovingArea> {
    areas.max_by_key(|area| area.pixels)
}

/// The cells of a change.
#[derive(Clone, Debug)]
struct Patch {
    /// The first column and row of the rectangle around them.
    corner: [usize; 2],
    /// How many cells the rectangle is wide.
    wide: usize,
    /// The pixels of the change in each cell of the rectangle, row by row.
    cells: Vec<u8>,
    /// `Some(v)` when every cell in `cells` equals `v`, enabling O(1) overlap, centre and window sums.
    /// `None` says nothing: the sums then go through the cells.
    uniform: Option<u8>,
}

/// What a rule set asks of a flash that moves.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MovingRule {
    /// More changes in a row than this within the counting window break it.
    pub(crate) transition_limit: usize,
    pub(crate) area: AreaLimit,
    /// The pixels the area limit is a share of.
    pub(crate) region_pixels: u64,
    /// The width and height of the window, or `None` for the whole frame.
    pub(crate) window: Option<(usize, usize)>,
    /// What allows more changes than `transition_limit`, if anything does.
    pub(crate) tier: Option<MovingTier>,
}

/// What a relaxed tier asks of a flash that moves, apart from what
/// `docs/adr/0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md`
/// measures over the whole use of the tier.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MovingTier {
    /// More changes in a row than this within the counting window break it.
    pub(crate) transition_limit: usize,
    pub(crate) strength: StrengthLimit,
}

/// The rows over the limit of a rule with a relaxed tier at the newest frame.
#[derive(Clone, Debug)]
pub(crate) struct TierRows {
    /// The largest area of a row over the limit of the tier.
    pub(crate) fast: Option<MovingArea>,
    /// The largest area of a row with a change that is too strong for the tier.
    pub(crate) strong: Option<MovingArea>,
    /// The frame at which the first change of any of the rows began.
    pub(crate) since: FrameNumber,
    /// Whether one of the rows ends with a change that began at this frame.
    pub(crate) started: bool,
    /// The places of the changes of the rows in [`MovingFlashes::changes`],
    /// in order.
    changes: Vec<usize>,
    /// The oldest frame inside the counting window.
    window_from: FrameNumber,
}

/// Finds the parts of a frame that a rule set counts. A frame's parts depend
/// on that frame alone.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Finder {
    rule: MovingRule,
    width: usize,
    height: usize,
    /// The side of a cell in pixels.
    side: usize,
}

impl Finder {
    fn columns(self) -> usize {
        self.width.div_ceil(self.side)
    }

    /// The change that is too strong for the relaxed tier of the rule.
    pub(crate) fn strength(self) -> Option<StrengthLimit> {
        self.rule.tier.map(|tier| tier.strength)
    }

    /// Notes for each of the parts of a frame which of its changes are too
    /// strong for the relaxed tier, when the pixels of `strong`, the changes of
    /// the frame over [`Self::strength`], break the area limit in it.
    pub(crate) fn mark_strong(self, parts: &mut [Part], strong: &CellCounts) {
        let columns = self.columns();
        for part in parts {
            let own = match part.direction {
                Direction::Rising => &strong.rising,
                Direction::Falling => &strong.falling,
            };
            let patch = part.patch.with_the_cells_of(own, columns);
            part.strong = self.breaks_the_limit(&patch).then_some(patch);
        }
    }

    /// Whether the pixels of `patch` break the area limit.
    fn breaks_the_limit(self, patch: &Patch) -> bool {
        let pixels = pixels_of(&patch.cells);
        self.can_break(pixels) && self.area(patch, pixels).is_some()
    }

    /// Whether `other` finds the same parts in every frame, apart from how
    /// strong they are.
    pub(crate) fn finds_as(self, other: Self) -> bool {
        let area = |finder: Self| {
            (
                finder.rule.area,
                finder.rule.region_pixels,
                finder.rule.window,
            )
        };
        area(self) == area(other)
    }

    /// Whether `pixels` can break the area limit.
    pub(crate) fn can_break(self, pixels: u64) -> bool {
        self.rule.area.is_exceeded(pixels, self.rule.region_pixels)
    }

    /// The parts of a frame from pre-totaled [`BandCells`] of its bands of `band_rows` rows.
    pub(crate) fn find_in_band_cells(
        self,
        band_rows: usize,
        bands: &[Option<BandCells>],
    ) -> Vec<Part> {
        let (mut rising, mut falling) = (0_u64, 0_u64);
        for bc in bands.iter().flatten() {
            rising += bc.rising;
            falling += bc.falling;
        }
        if !self.can_break(rising) && !self.can_break(falling) {
            return Vec::new();
        }
        let cells = CellCounts::from_band_cells(self.width, self.height, band_rows, bands, None);
        self.find(&cells)
    }

    /// The parts of a frame whose changes are `cells`.
    pub(crate) fn find(self, cells: &CellCounts) -> Vec<Part> {
        let mut found = Vec::new();
        let (rising, falling) = (&cells.rising, &cells.falling);
        self.find_one_way(Direction::Rising, rising, falling, &mut found);
        self.find_one_way(Direction::Falling, falling, rising, &mut found);
        found
    }

    /// Adds the parts in `direction` that break the area limit: all of them
    /// together, and each piece of cells that touch. A change counts only
    /// when what changes the other way at the same time is at most half of
    /// it, for a piece within the rectangle around it. A picture that slides
    /// brightens as much as it darkens, and a flash does not.
    fn find_one_way(self, direction: Direction, own: &[u8], other: &[u8], found: &mut Vec<Part>) {
        let pixels = pixels_of(own);
        if !self.can_break(pixels) {
            return;
        }
        let columns = self.columns();
        let together = pixels_of(other) * 2 <= pixels;
        if together {
            let whole = Patch::around(own, columns);
            let solid = whole.uniform.is_some_and(|v| v > 0) || whole.cells.iter().all(|&c| c > 0);
            // A window holds no more of a piece than of all of them.
            let Some(area) = self.area(&whole, pixels) else {
                return;
            };
            found.push(Part::new(direction, whole, area));
            if solid {
                return;
            }
        }
        let size = match self.rule.window.map(|window| self.cells_of(window)) {
            Some(Some(size)) => size,
            Some(None) => return,
            None => [columns, own.len() / columns],
        };
        // The pieces in the place where a window holds the most of what is in no piece yet, as long as that is over
        // the limit. Many pieces are never looked for: none of them can be over it, nor all of them together.
        let mut rest = own.to_vec();
        let mut cells = None;
        let mut pieces = Vec::new();
        loop {
            let (most, [across, down]) = fullest_window(&rest, columns, size);
            let mut most = u64::from(most);
            if !self.can_break(most) {
                break;
            }
            let cells = cells.get_or_insert_with(|| Cells::of(own, columns));
            // The middle is the likeliest place of a large piece.
            let middle = down.start.midpoint(down.end);
            while self.can_break(most) {
                let first = cells
                    .first_in(middle..down.end, &across)
                    .or_else(|| cells.first_in(down.start..middle, &across))
                    .expect("the pixels of the window are in cells");
                let piece = cells.take(first);
                let mut of_piece = 0;
                for (row, run) in piece.runs() {
                    let run_in_row = &mut rest[row * columns..][..columns];
                    of_piece += pixels_of(&run_in_row[run.clone()]);
                    if down.contains(&row) {
                        let inside = run.start.max(across.start)..run.end.min(across.end);
                        most -= run_in_row.get(inside).map_or(0, pixels_of);
                    }
                    run_in_row[run].fill(0);
                }
                if self.can_break(of_piece) && !(together && of_piece == pixels) {
                    pieces.push((piece, of_piece));
                }
            }
        }
        // In the order of their first cells.
        let first_cell = |piece: &Piece| {
            let (row, run) = piece.runs().next().expect("a piece has a cell");
            (row, run.start)
        };
        pieces.sort_unstable_by_key(|(piece, _)| first_cell(piece));
        for (piece, of_piece) in pieces {
            let ([left, top], [right, bottom]) = (piece.from, piece.to);
            let against: u64 = other[top * columns..bottom * columns]
                .chunks_exact(columns)
                .map(|row| pixels_of(&row[left..right]))
                .sum();
            if against * 2 > of_piece {
                continue;
            }
            let patch = Patch::of(&piece, own, columns);
            if let Some(area) = self.area(&patch, of_piece) {
                found.push(Part::new(direction, patch, area));
            }
        }
    }

    /// The area of the `pixels` of `patch`, when it breaks the area limit.
    fn area(self, patch: &Patch, pixels: u64) -> Option<MovingArea> {
        let [left, top] = patch.corner;
        let area = MovingArea {
            pixels,
            bounds: self.rectangle(patch.corner, [left + patch.wide, top + patch.tall()]),
            window: None,
        };
        let Some(window) = self.rule.window else {
            return Some(area);
        };
        let (pixels, window) = self.densest(patch, window)?;
        Some(MovingArea {
            pixels,
            window: Some(window),
            ..area
        })
    }

    /// The pixels of the frame in the cells from `from` up to `to`.
    fn rectangle(self, from: [usize; 2], to: [usize; 2]) -> Bounds {
        let pixel = |cell: usize, end: usize| {
            u32::try_from((cell * self.side).min(end)).expect("a frame side fits 32 bits")
        };
        Bounds {
            left: pixel(from[0], self.width),
            top: pixel(from[1], self.height),
            right: pixel(to[0], self.width),
            bottom: pixel(to[1], self.height),
        }
    }

    /// How many whole cells `window` holds across and down, or `None` for a window smaller than a cell.
    fn cells_of(self, window: (usize, usize)) -> Option<[usize; 2]> {
        // A window as large as the frame holds the cells at its edges too.
        let cells = |window: usize, end: usize| {
            let cells = if window >= end {
                end.div_ceil(self.side)
            } else {
                window / self.side
            };
            (cells > 0).then_some(cells)
        };
        Some([cells(window.0, self.width)?, cells(window.1, self.height)?])
    }

    /// The window with the most pixels of `patch` and how many it holds, when
    /// they break the area limit.
    fn densest(self, patch: &Patch, window: (usize, usize)) -> Option<(u64, Bounds)> {
        let frame = [self.columns(), self.height.div_ceil(self.side)];
        let ends = [self.width, self.height];
        let patch_size = [patch.wide, patch.tall()];
        let size = self.cells_of(window)?;
        let window = [window.0, window.1];
        // How much of the patch a window holds each way, and in how many
        // places it can hold that much.
        let held = [0, 1].map(|axis| size[axis].min(patch_size[axis]));
        if let Some(first) = patch.uniform {
            let pixels = u64::from(first) * (held[0] as u64) * (held[1] as u64);
            return self.can_break(pixels).then(|| {
                let from = [0, 1].map(|axis| patch.corner[axis].min(frame[axis] - size[axis]));
                let [across, down] = [0, 1].map(|axis| {
                    let long = window[axis].min(ends[axis]);
                    let start = (from[axis] * self.side).min(ends[axis] - long);
                    let end = start + long;
                    [start, end]
                });
                (
                    pixels,
                    Bounds {
                        left: u32::try_from(across[0]).expect("a frame side fits in 32 bits"),
                        top: u32::try_from(down[0]).expect("a frame side fits in 32 bits"),
                        right: u32::try_from(across[1]).expect("a frame side fits in 32 bits"),
                        bottom: u32::try_from(down[1]).expect("a frame side fits in 32 bits"),
                    },
                )
            });
        }
        let places = [0, 1].map(|axis| patch_size[axis] - held[axis] + 1);
        let stride = patch.wide + 1;
        let mut sums = vec![0_u32; stride * (patch_size[1] + 1)];
        for (row, cells) in patch.cells.chunks_exact(patch.wide).enumerate() {
            let (above, below) = sums[row * stride..].split_at_mut(stride);
            let mut line = 0;
            for ((sum, above), &count) in below[1..].iter_mut().zip(&above[1..]).zip(cells) {
                line += u32::from(count);
                *sum = line + above;
            }
        }
        let mut best = (0_u32, [0, 0]);
        for row in 0..places[1] {
            let above = &sums[row * stride..][..stride];
            let below = &sums[(row + held[1]) * stride..][..stride];
            for column in 0..places[0] {
                let right = column + held[0];
                let pixels = below[right] + above[column] - below[column] - above[right];
                if pixels > best.0 {
                    best = (pixels, [column, row]);
                }
            }
        }
        let (pixels, place) = best;
        self.can_break(u64::from(pixels)).then(|| {
            let from =
                [0, 1].map(|axis| (patch.corner[axis] + place[axis]).min(frame[axis] - size[axis]));
            // The whole window, of which the cells are a part.
            let [across, down] = [0, 1].map(|axis| {
                let long = window[axis].min(ends[axis]);
                let start = (from[axis] * self.side).min(ends[axis] - long);
                [start, start + long]
                    .map(|end| u32::try_from(end).expect("a frame side fits 32 bits"))
            });
            let bounds = Bounds {
                left: across[0],
                top: down[0],
                right: across[1],
                bottom: down[1],
            };
            (u64::from(pixels), bounds)
        })
    }
}

/// The earlier changes that some row to a change goes through, up to
/// [`LONGEST_LINK`] changes back: one bit for each, the one before it first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Through([u64; LONGEST_LINK / 64]);

impl Through {
    /// Whether a row goes through the change that lies `back` changes back.
    fn has(&self, back: usize) -> bool {
        self.0[(back - 1) / 64] >> ((back - 1) % 64) & 1 == 1
    }

    /// Adds the change that lies `back` changes back and `its` own ones.
    fn add(&mut self, back: usize, its: &Self) {
        self.0[(back - 1) / 64] |= 1 << ((back - 1) % 64);
        let (words, bits) = (back / 64, back % 64);
        for (to, &word) in (words..self.0.len()).zip(&its.0) {
            self.0[to] |= word << bits;
            if bits > 0 && to + 1 < self.0.len() {
                self.0[to + 1] |= word >> (64 - bits);
            }
        }
    }
}

/// The rows of changes of one video under one rule.
#[derive(Clone, Debug)]
pub(crate) struct MovingFlashes {
    finder: Finder,
    /// Whether the newest frame was over the limit.
    was_over: bool,
    /// Of all rows over the limit at the newest frame, not only of the one
    /// with the largest area. `None` when the frame is not over it.
    reach: Option<Reach>,
    /// The same rows, for a rule with a relaxed tier.
    tier_rows: Option<TierRows>,
    /// The changes inside the counting window, and those before it that lie in
    /// the window of one of them, oldest first. A change inside the counting
    /// window may go on from one of those, see [`Self::started`].
    changes: VecDeque<Change>,
    /// The number of the first of `changes`, counted from the start.
    first: u64,
    /// How many of `changes` are linked to those before them.
    linked: usize,
    /// The time of the frame before.
    last: i64,
}

/// The times and frame numbers a frame is judged by.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moment {
    pub(crate) number: FrameNumber,
    pub(crate) pts: i64,
    /// The oldest frame inside the counting window.
    pub(crate) window_from: FrameNumber,
    /// The oldest frame within the merge interval, or `number` when the rule
    /// has none.
    pub(crate) merge_from: FrameNumber,
}

impl MovingFlashes {
    pub(crate) fn new(rule: MovingRule, width: usize, height: usize) -> Self {
        Self {
            finder: Finder {
                rule,
                width,
                height,
                side: cell_side(width, height),
            },
            was_over: false,
            reach: None,
            tier_rows: None,
            changes: VecDeque::new(),
            first: 0,
            linked: 0,
            last: 0,
        }
    }

    /// What finds the parts of a frame that [`Self::record`] takes.
    pub(crate) const fn finder(&self) -> Finder {
        self.finder
    }

    fn transition_limit(&self) -> usize {
        self.finder.rule.transition_limit
    }

    /// The fewest changes in a row that break the rule.
    pub(crate) fn transitions_that_break_it(&self) -> u32 {
        u32::try_from(self.transition_limit() + 1).expect("a limit of a few flashes")
    }

    /// Takes the parts of the newest frame that change and returns the
    /// largest area that every change of a row over the limit has. A row stays
    /// over the limit for as long as enough of its changes lie in the window.
    pub(crate) fn record(&mut self, parts: Vec<Part>, now: Moment) -> Option<MovingArea> {
        let before = core::mem::replace(&mut self.last, now.pts);
        if parts.is_empty() && !self.was_over {
            return None;
        }
        self.changes.extend(parts.into_iter().map(|part| Change {
            part,
            number: now.number,
            starts: now.number,
            merge_from: now.merge_from,
            window_from: now.window_from,
            pts: now.pts,
            before,
            edge: false,
            links: Vec::new(),
        }));
        self.forget(now);
        self.was_over = false;
        self.reach = None;
        self.tier_rows = None;
        if !self.can_be_over(now) {
            return None;
        }
        self.link();
        let over = self.over(now);
        self.was_over = over.is_some();
        over
    }

    /// Where all flashes that break the limit at the newest frame were, while
    /// [`Self::record`] returns the largest area alone.
    pub(crate) const fn reach(&self) -> Option<Reach> {
        self.reach
    }

    /// The rows that [`Self::record`] found over the limit at the newest
    /// frame, when the rule has a relaxed tier.
    pub(crate) const fn tier_rows(&self) -> Option<&TierRows> {
        self.tier_rows.as_ref()
    }

    /// Whether a flash of `rows` lies in a cell that `holds` holds for, see
    /// [`Self::flashing`]. Cells are counted row by row, see [`cell_of`].
    pub(crate) fn any_cell(&self, rows: &TierRows, holds: impl Fn(usize) -> bool) -> bool {
        let columns = self.finder.columns();
        let any_in = |patch: &Patch| {
            let [left, top] = patch.corner;
            (top..)
                .zip(patch.cells.chunks_exact(patch.wide))
                .any(|(row, cells)| {
                    (left..)
                        .zip(cells)
                        .any(|(column, &pixels)| pixels > 0 && holds(row * columns + column))
                })
        };
        rows.changes.iter().any(|&at| {
            any_in(&self.changes[at].part.patch)
                && any_in(&self.flashing(at, &rows.changes, rows.window_from))
        })
    }

    /// The cells of the change at `at` that belong to a flash of rows that go
    /// through `changes`: the pieces of cells that touch and that lie, in one
    /// cell or more, on or beside a change before or after it in a row. What changes
    /// once elsewhere in the frame at the same time is no part of the flash.
    fn flashing(&self, at: usize, changes: &[usize], window_from: FrameNumber) -> Patch {
        let change = &self.changes[at];
        let patch = &change.part.patch;
        let mut shared = vec![false; patch.cells.len()];
        let mut left = patch.cells.iter().filter(|&&pixels| pixels > 0).count();
        let place = |link: &Link| usize::try_from(link.to.checked_sub(self.first)?).ok();
        for &other in changes {
            let (earlier, later) = (at.min(other), at.max(other));
            let links = self.changes[later].links.iter();
            for link in links.filter(|link| link.reads >= window_from) {
                if other == at || place(link) != Some(earlier) {
                    continue;
                }
                // From a cell of this change to the same place of the other one.
                let sign = if other < at { -1 } else { 1 };
                let same = link.shifts[0] == link.shifts[1];
                for shift in &link.shifts[usize::from(same)..] {
                    let way = shift.map(|cells| sign * cells);
                    left -= patch.mark_shared(&self.changes[other].part.patch, way, &mut shared);
                    if left == 0 {
                        // Every piece then holds such a cell.
                        return patch.clone();
                    }
                }
            }
        }
        patch.pieces_with(&shared)
    }

    /// Lets go of the changes that no count from now on can reach.
    fn forget(&mut self, now: Moment) {
        let kept_from = self
            .changes
            .iter()
            .find(|change| change.number >= now.window_from)
            .map_or(now.window_from, |change| change.window_from);
        while self
            .changes
            .front()
            .is_some_and(|change| change.number < kept_from)
        {
            self.changes.pop_front();
            self.first += 1;
            self.linked = self.linked.saturating_sub(1);
        }
    }

    /// Links the changes that are not linked yet.
    fn link(&mut self) {
        for index in self.linked..self.changes.len() {
            let edge = self.is_an_edge(index);
            let links = self.links(index);
            let started = self.started(index).map(|first| {
                let first = &self.changes[first];
                (first.starts, first.merge_from)
            });
            let change = &mut self.changes[index];
            change.edge = edge;
            change.links = links;
            if let Some((starts, merge_from)) = started {
                change.starts = starts;
                change.merge_from = merge_from;
            }
        }
        self.linked = self.changes.len();
    }

    /// Whether enough changes in turn lie in the window, wherever they are.
    fn can_be_over(&self, now: Moment) -> bool {
        // The most changes in turn that end with one that darkens and with
        // one that brightens. The changes of one frame don't follow each other.
        let mut in_turn = [0_usize; 2];
        let mut before = (0, in_turn);
        let inside = |change: &&Change| change.number >= now.window_from;
        for change in self.changes.iter().filter(inside) {
            if before.0 != change.number {
                before = (change.number, in_turn);
            }
            let way = usize::from(change.part.direction == Direction::Rising);
            in_turn[way] = in_turn[way].max(before.1[1 - way] + 1);
        }
        in_turn[0].max(in_turn[1]) > self.transition_limit()
    }

    /// The largest area of a row over the limit. The area of a row is the
    /// smallest of its changes.
    fn over(&mut self, now: Moment) -> Option<MovingArea> {
        let mut rows: Vec<Option<Row>> = Vec::with_capacity(self.changes.len());
        for (at, change) in self.changes.iter().enumerate() {
            if change.edge || change.starts < now.window_from {
                // What it goes on from has left the window, as a pixel's run does.
                rows.push(None);
                continue;
            }
            let mut best = Row {
                length: 1,
                area: change.part.area,
                around: change.part.area.bounds,
                before: None,
                through: Through::default(),
            };
            let mut through = Through::default();
            for link in change.links.iter().rev() {
                if link.reads < now.window_from || link.to < self.first {
                    continue;
                }
                let index = usize::try_from(link.to - self.first).expect("a change in the window");
                let Some(row) = &rows[index] else {
                    continue;
                };
                // A row leaves out no change it could go through, or fast
                // flashes would not merge.
                if through.has(at - index) {
                    continue;
                }
                through.add(at - index, &row.through);
                best.around = best.around.union(row.around);
                // A change that follows the last one in its direction within
                // the merge interval takes its place, see
                // `docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md`.
                let merges = row
                    .before
                    .is_some_and(|before| before >= change.merge_from && before < change.starts);
                let length = row.length + usize::from(!merges);
                let area = if row.area.pixels < change.part.area.pixels {
                    row.area
                } else {
                    change.part.area
                };
                if (length, area.pixels) > (best.length, best.area.pixels) || best.before.is_none()
                {
                    best.length = length;
                    best.area = area;
                    best.before = Some(self.changes[index].starts);
                }
            }
            best.through = through;
            rows.push(Some(best));
        }
        let limit = self.transition_limit();
        let over = || rows.iter().flatten().filter(|row| row.length > limit);
        let side = u32::try_from(self.finder.side).expect("a cell is a few pixels");
        self.reach = over()
            .map(|row| row.around)
            .reduce(Bounds::union)
            .map(|around| Reach { around, side });
        let area = largest(over().map(|row| row.area))?;
        let tier = self.finder.rule.tier;
        self.tier_rows = tier.map(|tier| self.held_against(tier, &rows, now));
        Some(area)
    }

    /// What `tier` asks of the rows over the limit, of which there is one or
    /// more. `rows` holds the row that ends with each change, if any.
    fn held_against(&self, tier: MovingTier, rows: &[Option<Row>], now: Moment) -> TierRows {
        let limit = self.transition_limit();
        let over: Vec<(usize, &Row)> = rows
            .iter()
            .enumerate()
            .filter_map(|(at, row)| Some((at, row.as_ref()?)))
            .filter(|(_, row)| row.length > limit)
            .collect();
        let goes_through = |&(at, row): &(usize, &Row), change: usize| {
            let back = at.checked_sub(change);
            back.is_some_and(|back| back == 0 || back <= LONGEST_LINK && row.through.has(back))
        };
        let changes: Vec<usize> = (0..rows.len())
            .filter(|&change| over.iter().any(|row| goes_through(row, change)))
            .collect();
        let is_strong = |&change: &usize| {
            let strong = self.changes[change].part.strong.as_ref();
            strong.is_some_and(|strong| {
                let flashing = self.flashing(change, &changes, now.window_from);
                self.finder.breaks_the_limit(&strong.inside(&flashing))
            })
        };
        let strong: Vec<usize> = changes.iter().copied().filter(is_strong).collect();
        let since = changes.iter().map(|&at| self.changes[at].starts).min();
        let area = |(_, row): &(usize, &Row)| row.area;
        TierRows {
            fast: largest(
                over.iter()
                    .filter(|(_, row)| row.length > tier.transition_limit)
                    .map(area),
            ),
            strong: largest(
                over.iter()
                    .filter(|row| strong.iter().any(|&change| goes_through(row, change)))
                    .map(area),
            ),
            since: since.expect("a row has a change"),
            started: over
                .iter()
                .any(|&(at, _)| self.changes[at].starts == now.number),
            changes,
            window_from: now.window_from,
        }
    }

    /// The change that the one at `index` goes on from: the newest in the same
    /// direction and place within its counting window, when nothing changed
    /// back between them. A pixel's run goes on in the same way, see
    /// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
    fn started(&self, index: usize) -> Option<usize> {
        let new = &self.changes[index];
        let earlier = (0..index).rev().find(|&earlier| {
            let old = &self.changes[earlier];
            old.part.direction == new.part.direction
                && (new.window_from..new.number).contains(&old.number)
                && old.part.shares(&new.part, [0, 0])
        })?;
        let to = self.first + u64::try_from(earlier).expect("an index fits 64 bits");
        let back = |link: &Link| link.to == to && link.reads >= new.window_from;
        let changed_back = self
            .changes
            .range(earlier..index)
            .any(|between| between.links.iter().any(back));
        (!changed_back).then_some(earlier)
    }

    /// Whether the change at `index` is the edge of something that moves
    /// under steady light. Such an edge changes a strip on each frame, right
    /// beside the strip before and of the same shape. The strips of two edges
    /// that follow each other would otherwise look like an object that
    /// flashes while it moves. An object that flashes as a whole changes back
    /// before it changes beside its last place.
    fn is_an_edge(&self, index: usize) -> bool {
        let new = &self.changes[index];
        let same_way = |old: &&Change| old.part.direction == new.part.direction;
        let earlier = || self.changes.range(..index).rev();
        let Some(last) = earlier()
            .filter(same_way)
            .map(|old| old.number)
            .find(|&number| number < new.number)
        else {
            return false;
        };
        if last < new.window_from {
            return false;
        }
        let changed_back = |old: &Change| {
            let since = self.changes.iter().rev();
            since
                .skip_while(|change| change.number > new.number)
                .take_while(|change| change.number > last)
                .any(|change| {
                    change.part.direction != new.part.direction
                        && change.part.patch.shared(&old.part.patch, [0, 0]) > 0
                })
        };
        earlier()
            .skip_while(|old| old.number > last)
            .take_while(|old| old.number == last)
            .filter(same_way)
            .any(|old| {
                let moved = [0, 1].map(|axis| {
                    rounded(new.part.centre[axis] - old.part.centre[axis], CENTRE_UNITS)
                });
                old.part.patch.touches(&new.part.patch)
                    && !old.part.shares(&new.part, [0, 0])
                    && old.part.shares(&new.part, moved)
                    && !changed_back(old)
            })
    }

    /// The changes that the one at `index` continues.
    fn links(&self, index: usize) -> Vec<Link> {
        let new = &self.changes[index];
        let mut links = Vec::new();
        for at in (index.saturating_sub(LONGEST_LINK)..index).rev() {
            let old = &self.changes[at];
            if old.number < new.window_from || links.len() == MOST_LINKS {
                break;
            }
            if old.part.direction == new.part.direction || old.number == new.number {
                continue;
            }
            let found = if old.part.shares(&new.part, [0, 0]) {
                Some((old.number, [0, 0]))
            } else {
                self.shifts(old, new)
                    .into_iter()
                    .find(|&(_, shift)| old.part.shares(&new.part, shift))
            };
            links.extend(found.map(|(reads, shift)| {
                let way = old.way_to(new);
                let took = new.before - old.pts;
                Link {
                    to: self.first + u64::try_from(at).expect("an index fits 64 bits"),
                    reads,
                    path: way.filter(|_| took > 0).map(|way| (way, took)),
                    shifts: [shift, way.map_or(shift, in_cells)],
                }
            }));
        }
        links.reverse();
        links
    }

    /// How many cells the object of `old` can have moved until `new`, each
    /// with the oldest frame that says so, newest first. The object moves on
    /// the way it went while it was last shown: up to `old`, which hid it, or
    /// up to the change before `old`, which showed it again.
    fn shifts(&self, old: &Change, new: &Change) -> Vec<(FrameNumber, [i64; 2])> {
        let earlier = |link: &Link| {
            let index = usize::try_from(link.to.checked_sub(self.first)?).ok()?;
            Some((&self.changes[index], link.reads))
        };
        let mut shifts: Vec<(FrameNumber, [i64; 2])> = Vec::new();
        let mut add = |reads: FrameNumber, path: Option<Path>, time: i64| {
            let Some((way, took)) = path else {
                return;
            };
            let shift = way.map(|way| rounded(way * time, took * CENTRE_UNITS));
            if shift == [0, 0] {
                return;
            }
            match shifts.iter_mut().find(|(_, known)| *known == shift) {
                Some((known, _)) => *known = reads.max(*known),
                None => shifts.push((reads, shift)),
            }
        };
        for link in &old.links {
            let Some((shown, reads)) = earlier(link) else {
                continue;
            };
            add(reads, link.path, new.pts - old.before);
            for link in &shown.links {
                if let Some((_, before)) = earlier(link) {
                    add(reads.min(before), link.path, new.before - old.pts);
                }
            }
        }
        shifts.sort_by_key(|&(reads, shift)| (core::cmp::Reverse(reads), shift));
        shifts
    }
}

impl Change {
    /// The way from this change to `new`, where the object moved between them.
    /// Noise and what changes beside the object move the centres too. So a
    /// way counts only when the two fit better along it than in one place.
    fn way_to(&self, new: &Self) -> Option<[i64; 2]> {
        let way = [0, 1].map(|axis| new.part.centre[axis] - self.part.centre[axis]);
        let shift = in_cells(way);
        let shared = |shift| self.part.patch.shared(&new.part.patch, shift);
        (shift != [0, 0] && shared(shift) > shared([0, 0])).then_some(way)
    }
}

/// A way in [`CENTRE_UNITS`] in whole cells.
fn in_cells(way: [i64; 2]) -> [i64; 2] {
    way.map(|way| rounded(way, CENTRE_UNITS))
}

impl Part {
    fn new(direction: Direction, patch: Patch, area: MovingArea) -> Self {
        let pixels = pixels_of(&patch.cells);
        Self {
            direction,
            centre: patch.centre(pixels),
            patch,
            pixels,
            area,
            strong: None,
        }
    }

    /// Whether more than half of each part lies in the other once this one
    /// moves by `shift` cells across and down.
    fn shares(&self, new: &Self, shift: [i64; 2]) -> bool {
        let larger = self.pixels.max(new.pixels);
        // Spares the comparison where one is twice as large as the other.
        self.pixels.min(new.pixels) * 2 > larger
            && self.patch.shared(&new.patch, shift) * 2 > larger
    }
}

impl Patch {
    /// The cells of a frame of `columns` cells across that are not 0. At
    /// least one is not.
    fn around(frame: &[u8], columns: usize) -> Self {
        let mut across = vec![0_u8; columns];
        let (mut top, mut bottom) = (usize::MAX, 0);
        for (row, cells) in frame.chunks_exact(columns).enumerate() {
            if cells.iter().fold(0, |all, count| all | count) == 0 {
                continue;
            }
            top = top.min(row);
            bottom = row;
            for (all, count) in across.iter_mut().zip(cells) {
                *all |= count;
            }
        }
        let used = |count: &u8| *count > 0;
        let left = across.iter().position(used).expect("a cell with a pixel");
        let right = across.iter().rposition(used).expect("a cell with a pixel");
        let cells: Vec<u8> = frame[top * columns..(bottom + 1) * columns]
            .chunks_exact(columns)
            .flat_map(|row| &row[left..=right])
            .copied()
            .collect();
        let uniform = cells
            .first()
            .copied()
            .filter(|&v| cells.iter().all(|&c| c == v));
        Self {
            corner: [left, top],
            wide: right + 1 - left,
            cells,
            uniform,
        }
    }

    /// The cells of `piece`, one of the pieces of `frame`, which is `columns` cells across.
    fn of(piece: &Piece, frame: &[u8], columns: usize) -> Self {
        let cells = piece.rectangle(frame, columns);
        let uniform = cells
            .first()
            .copied()
            .filter(|&v| cells.iter().all(|&c| c == v));
        Self {
            corner: piece.from,
            wide: piece.to[0] - piece.from[0],
            cells,
            uniform,
        }
    }

    /// A patch of the same cells with the pixels that `frame`, of `columns`
    /// cells across, has in them.
    fn with_the_cells_of(&self, frame: &[u8], columns: usize) -> Self {
        let [left, top] = self.corner;
        let cells = self
            .cells
            .chunks_exact(self.wide)
            .zip(frame.chunks_exact(columns).skip(top))
            .flat_map(|(own, frame)| own.iter().zip(&frame[left..]))
            .map(|(&own, &count)| if own > 0 { count } else { 0 })
            .collect();
        Self {
            corner: self.corner,
            wide: self.wide,
            cells,
            uniform: None,
        }
    }

    /// Notes in `shared`, one for each of its cells, those that lie on a cell
    /// of `other` or beside one once they move by `way` cells across and down.
    /// An object seldom moves by whole cells, so a part of one cell can come
    /// to lie in the next one. Returns how many it added.
    fn mark_shared(&self, other: &Self, way: [i64; 2], shared: &mut [bool]) -> usize {
        const NEAR: [i64; 3] = [0, -1, 1];
        let there = |axis: usize, cell: usize, near: i64| {
            let from = i64::try_from(self.corner[axis] + cell).expect("a frame side fits 63 bits");
            let to = usize::try_from(from + way[axis] + near).ok()?;
            to.checked_sub(other.corner[axis])
        };
        let changes = |column: Option<usize>, row: Option<usize>| {
            column
                .filter(|&column| column < other.wide)
                .zip(row)
                .and_then(|(column, row)| other.cells.get(row * other.wide + column))
                .is_some_and(|&pixels| pixels > 0)
        };
        let mut added = 0;
        for (index, shared) in shared.iter_mut().enumerate() {
            if *shared || self.cells[index] == 0 {
                continue;
            }
            let (row, column) = (index / self.wide, index % self.wide);
            *shared = NEAR.iter().any(|&down| {
                let row = there(1, row, down);
                NEAR.iter()
                    .any(|&across| changes(there(0, column, across), row))
            });
            added += usize::from(*shared);
        }
        added
    }

    /// The pieces of cells that touch and hold a cell that `shared` holds.
    fn pieces_with(&self, shared: &[bool]) -> Self {
        let kept = Cells::of(&self.cells, self.wide)
            .pieces_with(|column, row| shared[row * self.wide + column]);
        let cells = self
            .cells
            .iter()
            .enumerate()
            .map(|(at, &pixels)| {
                if kept(at % self.wide, at / self.wide) {
                    pixels
                } else {
                    0
                }
            })
            .collect();
        Self {
            corner: self.corner,
            wide: self.wide,
            cells,
            uniform: None,
        }
    }

    /// Its pixels in the cells of `other`, a patch of the same rectangle.
    fn inside(&self, other: &Self) -> Self {
        let cells = self.cells.iter().zip(&other.cells);
        Self {
            corner: self.corner,
            wide: self.wide,
            cells: cells
                .map(|(&own, &other)| if other > 0 { own } else { 0 })
                .collect(),
            uniform: None,
        }
    }

    /// Whether the rectangles around the two overlap or lie side by side.
    fn touches(&self, other: &Self) -> bool {
        let (size, others) = ([self.wide, self.tall()], [other.wide, other.tall()]);
        (0..2).all(|axis| {
            self.corner[axis] <= other.corner[axis] + others[axis]
                && other.corner[axis] <= self.corner[axis] + size[axis]
        })
    }

    fn tall(&self) -> usize {
        self.cells.len() / self.wide
    }

    /// The column and row of the centre of its `pixels`, in [`CENTRE_UNITS`]
    /// of a cell.
    fn centre(&self, pixels: u64) -> [i64; 2] {
        let units = CENTRE_UNITS.unsigned_abs();
        if let Some(v) = self.uniform
            && v > 0
        {
            let w = self.wide as u64;
            let h = self.tall() as u64;
            let v64 = u64::from(v);
            let sum_x = v64 * h * (w * (2 * self.corner[0] as u64 + w - 1) / 2);
            let sum_y = v64 * w * (h * (2 * self.corner[1] as u64 + h - 1) / 2);
            return [sum_x, sum_y].map(|sum| {
                i64::try_from(sum * units / pixels).expect("a frame side fits 63 bits")
            });
        }
        let mut sums = [0_u64; 2];
        for (row, cells) in (self.corner[1] as u64..).zip(self.cells.chunks_exact(self.wide)) {
            let mut in_row = 0;
            for (column, &count) in (self.corner[0] as u64..).zip(cells) {
                in_row += u64::from(count);
                sums[0] += u64::from(count) * column;
            }
            sums[1] += in_row * row;
        }
        sums.map(|sum| i64::try_from(sum * units / pixels).expect("a frame side fits 63 bits"))
    }

    /// The pixels that both patches have in the same cells once this one
    /// moves by `shift` cells across and down.
    fn shared(&self, new: &Self, shift: [i64; 2]) -> u64 {
        let signed = |cells: usize| i64::try_from(cells).expect("a frame side fits 63 bits");
        // Where the two overlap, from the corner of each.
        let (old_size, new_size) = ([self.wide, self.tall()], [new.wide, new.tall()]);
        let mut starts = [[0_usize; 2]; 2];
        let mut size = [0_usize; 2];
        for axis in 0..2 {
            let ahead = signed(self.corner[axis]) + shift[axis] - signed(new.corner[axis]);
            let offset = usize::try_from(ahead.unsigned_abs()).expect("a shift fits a frame side");
            let (in_old, in_new) = if ahead < 0 { (offset, 0) } else { (0, offset) };
            let Some(old_left) = old_size[axis].checked_sub(in_old) else {
                return 0;
            };
            let Some(new_left) = new_size[axis].checked_sub(in_new) else {
                return 0;
            };
            starts[axis] = [in_old, in_new];
            size[axis] = old_left.min(new_left);
        }
        if let (Some(a), Some(b)) = (self.uniform, new.uniform) {
            return u64::from(a.min(b)) * (size[0] as u64) * (size[1] as u64);
        }
        let [[old_column, new_column], [old_row, new_row]] = starts;
        (0..size[1])
            .map(|row| {
                let old = &self.cells[(old_row + row) * self.wide + old_column..][..size[0]];
                let new = &new.cells[(new_row + row) * new.wide + new_column..][..size[0]];
                let both = old.iter().zip(new);
                both.map(|(&old, &new)| u32::from(old.min(new)))
                    .sum::<u32>()
            })
            .map(u64::from)
            .sum()
    }
}

/// The pixels in all of `cells`.
fn pixels_of(cells: &[u8]) -> u64 {
    // A sum of 32 bits is several times faster than one of 64. A cell has at
    // most 64 pixels, so it holds the cells of 67 million.
    cells
        .iter()
        .map(|&count| u32::from(count))
        .sum::<u32>()
        .into()
}

/// The number of ones in each byte of `word`.
const fn ones_of_each_byte(word: u64) -> u64 {
    let pairs = word - ((word >> 1) & 0x5555_5555_5555_5555);
    let fours = (pairs & 0x3333_3333_3333_3333) + ((pairs >> 2) & 0x3333_3333_3333_3333);
    (fours + (fours >> 4)) & 0x0f0f_0f0f_0f0f_0f0f
}

/// `value / by`, rounded to the nearest whole number. `by` is above 0.
fn rounded(value: i64, by: i64) -> i64 {
    (2 * value + by).div_euclid(2 * by)
}

#[cfg(test)]
mod tests {
    use super::{
        CELL, CellCounts, Cells, Finder, LONGEST_LINK, Moment, MovingArea, MovingFlashes,
        MovingRule, Part, Patch, Reach, Through, cell_of, cell_side, pixels_of,
    };
    use crate::flash::counting::Bounds;
    use crate::flash::detection::Direction;
    use crate::rule_set::{AreaLimit, Comparison, ITU_R_BT1702_3, Region, StrengthLimit};

    const WIDTH: usize = 320;
    const HEIGHT: usize = 160;

    #[test]
    fn a_reach_stays_in_the_cells_that_hold_the_pixels() {
        let bounds = |[left, top, right, bottom]: [u32; 4]| Bounds {
            left,
            top,
            right,
            bottom,
        };
        let stays = |side, cells, pixels| {
            Reach {
                around: bounds(cells),
                side,
            }
            .stays_in(bounds(pixels))
        };
        // In cells of 8 pixels, pixels 9 to 30 lie in the cells from 8 to 32.
        let pixels = [9, 9, 30, 30];
        assert!(stays(8, [8, 8, 32, 32], pixels));
        for beside in [
            [0, 8, 32, 32],
            [8, 0, 32, 32],
            [8, 8, 40, 32],
            [8, 8, 32, 40],
        ] {
            assert!(!stays(8, beside, pixels), "{beside:?}");
        }
        assert!(stays(1, pixels, pixels));
        assert!(!stays(1, [8, 9, 30, 30], pixels));
    }

    /// The largest area over a limit of six changes and a quarter of the
    /// frame, at 30 frames a second, given what each pixel of each frame does.
    fn largest(
        frames: u32,
        change: impl Fn(u32, usize, usize) -> Option<Direction>,
    ) -> Option<MovingArea> {
        over_the_limit(frames, change)
            .into_iter()
            .map(|(area, _)| area)
            .max_by_key(|area| area.pixels)
    }

    /// The largest area and the reach at each frame over the limit of [`largest`].
    fn over_the_limit(
        frames: u32,
        change: impl Fn(u32, usize, usize) -> Option<Direction>,
    ) -> Vec<(MovingArea, Reach)> {
        let rule = MovingRule {
            transition_limit: 6,
            area: ITU_R_BT1702_3.luminance_flash.area,
            region_pixels: (WIDTH * HEIGHT) as u64,
            window: None,
            tier: None,
        };
        let mut flashes = MovingFlashes::new(rule, WIDTH, HEIGHT);
        (1..=frames)
            .filter_map(|number| {
                let transitions: Vec<_> = (0..WIDTH * HEIGHT)
                    .map(|pixel| change(number, pixel % WIDTH, pixel / WIDTH))
                    .collect();
                let mut cells = CellCounts::empty(WIDTH, HEIGHT, cell_side(WIDTH, HEIGHT));
                cells.add(WIDTH, 0, &transitions);
                let now = Moment {
                    number,
                    pts: i64::from(number),
                    window_from: number.saturating_sub(29).max(1),
                    merge_from: number,
                };
                let area = flashes.record(flashes.finder().find(&cells), now)?;
                Some((area, flashes.reach().expect("over the limit")))
            })
            .collect()
    }

    /// Brighter at every even one of the changes, darker at every odd one.
    fn in_turn(change: u32) -> Direction {
        if change.is_multiple_of(2) {
            Direction::Rising
        } else {
            Direction::Falling
        }
    }

    #[test]
    fn two_halves_that_flash_in_opposite_step_are_each_a_flash() {
        // The upper half of a patch of 180 columns brightens while its lower half darkens. The
        // patch moves 5 columns a frame. Each half covers 28.1% of the frame.
        let found = largest(21, |number, column, row| {
            let left = 5 * number as usize;
            let inside = (left..left + 180).contains(&column);
            let upper = u32::from(row < HEIGHT / 2);
            (number.is_multiple_of(3) && inside).then(|| in_turn(number / 3 + upper))
        });
        assert_eq!(found.map(|area| area.pixels), Some(180 * 80));
    }

    #[test]
    fn the_changes_a_row_goes_through_move_back_with_each_change() {
        // Changes 1 and 64 back from one that lies 70 back, and one too far back to matter.
        let mut its = Through::default();
        its.add(1, &Through::default());
        its.add(64, &Through::default());
        its.add(1_000, &Through::default());
        let mut all = Through::default();
        all.add(70, &its);
        let back: Vec<usize> = (1..=LONGEST_LINK).filter(|&back| all.has(back)).collect();
        assert_eq!(back, [70, 71, 134]);
        // A whole number of words back.
        let mut all = Through::default();
        all.add(128, &its);
        let back: Vec<usize> = (1..=LONGEST_LINK).filter(|&back| all.has(back)).collect();
        assert_eq!(back, [128, 129, 192]);
    }

    #[test]
    fn cells_that_touch_are_one_piece() {
        // Two arms, of cells that touch at their corners too, that meet in the
        // last row only, and a column apart from them.
        let picture = ["1..1...2", "1.3.4..2", "1....1..", "111111.."];
        let frame: Vec<u8> = picture
            .iter()
            .flat_map(|row| row.bytes())
            .map(|cell| if cell == b'.' { 0 } else { cell - b'0' })
            .collect();
        let mut cells = Cells::of(&frame, 8);
        let pieces: Vec<_> = core::iter::from_fn(|| {
            let first = cells.first_in(0..4, &(0..8))?;
            Some(cells.take(first))
        })
        .collect();
        let found: Vec<_> = pieces
            .iter()
            .map(|piece| (piece.pixels(&frame, 8), piece.from, piece.to))
            .collect();
        assert_eq!(found, [(18, [0, 0], [6, 4]), (4, [7, 0], [8, 2])]);
        let patch = Patch::of(&pieces[0], &frame, 8);
        assert_eq!(patch.cells[..12], [1, 0, 0, 1, 0, 0, 1, 0, 3, 0, 4, 0]);
        assert_eq!(patch.centre(18)[1], 256 * (8 + 2 * 2 + 6 * 3) / 18);
    }

    /// The area over the limit at each of `frames` from the frame numbered
    /// `first` on, when the count starts there. The counting window and the
    /// merge interval hold the given numbers of frames.
    fn counted_from(
        first: u32,
        frames: &[CellCounts],
        rule: MovingRule,
        (width, height): (usize, usize),
        [window, merge]: [u32; 2],
    ) -> Vec<Option<MovingArea>> {
        let mut flashes = MovingFlashes::new(rule, width, height);
        (1_u32..)
            .zip(frames)
            .skip(first as usize - 1)
            .map(|(number, cells)| {
                let since = |frames: u32| (number + 1).saturating_sub(frames).max(first);
                let now = Moment {
                    number,
                    pts: i64::from(number),
                    window_from: since(window),
                    merge_from: since(merge),
                };
                let parts = flashes.finder().find(cells);
                // A first frame has none before it to change from.
                flashes.record(if number == first { Vec::new() } else { parts }, now)
            })
            .collect()
    }

    /// Frames of 18 by 8 cells in which whole columns of cells, from the
    /// first given one up to the second, change at the given frames.
    fn columns_that_change(
        frames: usize,
        changes: &[(usize, Direction, core::ops::Range<usize>)],
    ) -> Vec<CellCounts> {
        let mut all = vec![CellCounts::empty(144, 64, 8); frames];
        for (number, direction, columns) in changes {
            let cells = &mut all[number - 1];
            let one_way = match direction {
                Direction::Rising => &mut cells.rising,
                Direction::Falling => &mut cells.falling,
            };
            for row in one_way.as_chunks_mut::<18>().0 {
                row[columns.clone()].fill(64);
            }
        }
        all
    }

    /// More than six changes over more than 3 of the 18 columns of
    /// [`columns_that_change`].
    const THREE_COLUMNS: MovingRule = MovingRule {
        transition_limit: 6,
        area: ITU_R_BT1702_3.luminance_flash.area,
        region_pixels: 12 * 8 * 64,
        window: None,
        tier: None,
    };

    #[test]
    fn a_change_more_than_two_seconds_ago_decides_nothing() {
        use Direction::{Falling, Rising};
        let frames = columns_that_change(
            104,
            &[
                (34, Falling, 11..18),
                (52, Falling, 3..12),
                (55, Rising, 5..14),
                (59, Falling, 13..18),
                (60, Rising, 0..4),
                (61, Falling, 0..4),
                (62, Rising, 0..4),
                (63, Falling, 0..4),
                (74, Rising, 9..18),
                (83, Falling, 13..18),
                (92, Rising, 13..18),
                (94, Falling, 13..18),
                (96, Rising, 13..18),
                (98, Falling, 13..18),
                (100, Rising, 13..18),
            ],
        );
        let areas = |first| counted_from(first, &frames, THREE_COLUMNS, (144, 64), [30, 1]);
        let whole = areas(1);
        for from in 98..=104 {
            let first = from - 60;
            assert_eq!(areas(first)[60..], whole[from as usize - 1..], "{from}");
        }
    }

    #[test]
    fn a_change_counts_when_at_most_half_as_many_pixels_change_the_other_way() {
        // 8 columns brighten, and 4 columns between them and beside them darken, or a pixel more.
        let rising = Direction::Rising;
        let found = |darker: u8| {
            let mut frames = columns_that_change(
                1,
                &[
                    (1, rising, 0..6),
                    (1, rising, 7..9),
                    (1, Direction::Falling, 14..18),
                ],
            );
            frames[0].falling[6] += darker;
            MovingFlashes::new(THREE_COLUMNS, 144, 64)
                .finder()
                .find(&frames[0])
                .iter()
                .map(|part| (part.direction, part.pixels))
                .collect::<Vec<_>>()
        };
        // The pieces of 6 and of 4 columns count on their own, whatever the whole does. The piece
        // of 2 columns is within the area limit.
        let pieces = [(rising, 6 * 512), (Direction::Falling, 4 * 512)];
        assert_eq!(found(0), [&[(rising, 8 * 512)][..], &pieces].concat());
        assert_eq!(found(1), pieces);
    }

    #[test]
    fn a_change_beside_the_last_is_an_edge_when_the_last_could_have_moved_there() {
        use Direction::{Falling, Rising};
        // 4 columns change seven times in place. Before the fourth change, `beside` columns next
        // to them change the same way. More than half of 7 columns can lie in 4, but not of 8.
        let found = |beside: usize| {
            let frames = columns_that_change(
                25,
                &[
                    (2, Rising, 6..10),
                    (5, Falling, 6..10),
                    (8, Rising, 6..10),
                    (10, Falling, 10..10 + beside),
                    (11, Falling, 6..10),
                    (14, Rising, 6..10),
                    (17, Falling, 6..10),
                    (20, Rising, 6..10),
                ],
            );
            counted_from(1, &frames, THREE_COLUMNS, (144, 64), [30, 1])
                .iter()
                .any(Option::is_some)
        };
        assert!(!found(7));
        assert!(found(8));
    }

    #[test]
    fn a_flash_counts_at_thousands_of_frames_a_second() {
        use Direction::{Falling, Rising};
        // 4 of 18 columns change back and forth, on every frame or on every 1,000th, with 7,000
        // frames in the counting window.
        for every in [1, 1_000] {
            let changes: Vec<_> = (1..=7)
                .chain(8..=if every == 1 { 1_200 } else { 7 })
                .map(|change| {
                    let way = if change % 2 == 0 { Falling } else { Rising };
                    (1 + change * every, way, 2..6)
                })
                .collect();
            let last = changes.last().expect("seven changes").0;
            let frames = columns_that_change(last, &changes);
            let found = counted_from(1, &frames, THREE_COLUMNS, (144, 64), [7_000, 1]);
            let first = found.iter().position(Option::is_some);
            assert_eq!(first, Some(7 * every), "a change every {every} frames");
        }
    }

    #[test]
    fn a_count_that_starts_two_seconds_before_a_frame_says_the_same_of_it() {
        // Rectangles that light up, go dark, stay and move at random. A time range starts to read
        // two counting windows before its first frame.
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as usize % below
        };
        let rule = MovingRule {
            transition_limit: 4,
            area: ITU_R_BT1702_3.luminance_flash.area,
            region_pixels: 128 * 128 / 4,
            window: None,
            tier: None,
        };
        let mut over = 0;
        for _ in 0..400 {
            let quiet = 1 + random(5);
            let mut at = [random(12), random(12), 4 + random(8), 4 + random(8)];
            let mut way = [random(5), random(5)];
            let frames: Vec<CellCounts> = (0..120)
                .map(|_| {
                    let mut cells = CellCounts::empty(128, 128, 8);
                    if random(8) == 0 {
                        at = [random(12), random(12), 4 + random(8), 4 + random(8)];
                        way = [random(5), random(5)];
                    }
                    for axis in 0..2 {
                        at[axis] = (at[axis] + way[axis] + 14) % 16;
                    }
                    if random(quiet) == 0 {
                        let cell = |index: usize| {
                            let inside = |axis: usize, place: usize| {
                                (at[axis]..at[axis] + at[axis + 2]).contains(&place)
                            };
                            if inside(0, index % 16) && inside(1, index / 16) {
                                64
                            } else {
                                0
                            }
                        };
                        let changed: Vec<u8> = (0..256).map(cell).collect();
                        if random(2) == 0 {
                            cells.rising = changed;
                        } else {
                            cells.falling = changed;
                        }
                    }
                    cells
                })
                .collect();
            let areas = |first| counted_from(first, &frames, rule, (128, 128), [30, 3]);
            let whole = areas(1);
            over += whole.iter().flatten().count();
            for first in [20, 41] {
                let from = first as usize + 60;
                assert_eq!(areas(first)[60..], whole[from - 1..], "from frame {first}");
            }
        }
        assert!(over > 1_000, "{over} frames over the limit");
    }

    #[test]
    fn a_change_over_two_frames_counts_from_the_first() {
        // A still patch over half of the frame. Its seventh change comes 30 frames after the
        // first began, exactly one second, and 29 after the first went on.
        let changes = [2, 3, 8, 13, 18, 23, 28, 32];
        let found = |changes: &[u32]| {
            largest(32, |number, column, _| {
                let at = changes.iter().position(|&frame| frame == number)?;
                let order = u32::try_from(at.saturating_sub(1)).expect("a few changes");
                (column < WIDTH / 2).then(|| in_turn(order))
            })
        };
        assert_eq!(found(&changes), None);
        // One frame earlier, the first change lies inside the second.
        let earlier = [2, 3, 8, 13, 18, 23, 28, 31];
        assert_eq!(found(&earlier).map(|area| area.pixels), Some(160 * 160));
    }

    #[test]
    fn band_cells_and_packed_bands_match_direct_cell_counts() {
        for (width, height) in [(128_usize, 32_usize), (100_usize, 30_usize)] {
            let side = cell_side(width, height);
            let band_rows = 16_usize;
            let num_bands = height.div_ceil(band_rows);
            let words_per_row = width.div_ceil(64);
            let mut seed = 0x1357_9BDF_2468_ACE0_u64;
            let mut next = || {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed
            };
            let mut direct = CellCounts::empty(width, height, side);
            let mut packed_bands: Vec<Option<(Vec<u64>, Vec<u64>)>> = Vec::with_capacity(num_bands);
            let mut band_cells: Vec<Option<super::BandCells>> = Vec::with_capacity(num_bands);
            let mut changed_cells: Vec<Option<super::BandCells>> = Vec::with_capacity(num_bands);
            let mut uses_fallback = vec![false; num_bands];

            for (band, fallback_slot) in uses_fallback.iter_mut().enumerate() {
                let first_row = band * band_rows;
                let rows = band_rows.min(height - first_row);
                let mut tr = vec![None; rows * width];
                let mut r_words = vec![0_u64; rows * words_per_row];
                let mut f_words = vec![0_u64; rows * words_per_row];
                let mut masks = vec![0_u64; (rows * width).div_ceil(64)];
                for r in 0..rows {
                    for c in 0..width {
                        let v = next() % 7;
                        let px = r * width + c;
                        let w_idx = r * words_per_row + c / 64;
                        let bit = 1_u64 << (c % 64);
                        if v == 0 {
                            tr[px] = Some(Direction::Rising);
                            r_words[w_idx] |= bit;
                            masks[px / 64] |= 1_u64 << (px % 64);
                        } else if v == 1 {
                            tr[px] = Some(Direction::Falling);
                            f_words[w_idx] |= bit;
                            masks[px / 64] |= 1_u64 << (px % 64);
                        }
                    }
                }
                direct.add(width, first_row, &tr);

                let mut bc_changed = super::BandCells::empty(width, rows, side);
                bc_changed.add_changed(width, &tr, &masks);
                changed_cells.push(Some(bc_changed));

                if band % 2 == 0 {
                    // Use packed fallback for even bands.
                    *fallback_slot = true;
                    band_cells.push(None);
                } else {
                    let mut bc = super::BandCells::empty(width, rows, side);
                    let mut r_tile = vec![0_u64; (rows * width).div_ceil(64)];
                    let mut f_tile = vec![0_u64; (rows * width).div_ceil(64)];
                    let mut nz = 0_u64;
                    for (px, &t) in tr.iter().enumerate() {
                        match t {
                            Some(Direction::Rising) => {
                                r_tile[px / 64] |= 1_u64 << (px % 64);
                                if px / 64 < 64 {
                                    nz |= 1_u64 << (px / 64);
                                }
                            }
                            Some(Direction::Falling) => {
                                f_tile[px / 64] |= 1_u64 << (px % 64);
                                if px / 64 < 64 {
                                    nz |= 1_u64 << (px / 64);
                                }
                            }
                            None => {}
                        }
                    }
                    let nz_opt = (r_tile.len() <= 64).then_some(nz);
                    bc.add_bits_nz(width, 0..rows, &r_tile, &f_tile, nz_opt);
                    band_cells.push(Some(bc));
                }
                packed_bands.push(Some((r_words, f_words)));
            }

            let from_packed =
                CellCounts::from_packed_bands(width, height, band_rows, &packed_bands);
            let from_mixed = CellCounts::from_band_cells(
                width,
                height,
                band_rows,
                &band_cells,
                Some((&packed_bands, &uses_fallback)),
            );
            let from_changed =
                CellCounts::from_band_cells(width, height, band_rows, &changed_cells, None);
            assert_eq!(from_packed.rising, direct.rising);
            assert_eq!(from_packed.falling, direct.falling);
            assert_eq!(from_mixed.rising, direct.rising);
            assert_eq!(from_mixed.falling, direct.falling);
            assert_eq!(from_changed.rising, direct.rising);
            assert_eq!(from_changed.falling, direct.falling);
        }
    }

    /// Tiles of one and two rows, as a batch cuts a band, against counting pixel by pixel. Some
    /// tiles span two rows of cells, and wide ones have more than 64 blocks.
    #[test]
    fn a_tile_adds_its_bits_to_the_cells_of_its_pixels() {
        let mut seed = 0x5DEE_CE66_D1CE_4E5B_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for width in [64, 192, 1920, 2048, 4096, 100] {
            for first in [0, 1] {
                let rows = 16;
                let mut all = super::BandCells::empty(width, rows, CELL);
                let mut strong_ones = super::BandCells::empty(width, rows, CELL);
                let [mut all_by_block, mut strong_by_block] = [all.clone(), all.clone()];
                let cells = all.cells.rising.len();
                let mut expected = [[vec![0_u8; cells], vec![0_u8; cells]], Default::default()];
                expected[1] = expected[0].clone();
                let mut top = first;
                while top < rows {
                    let tile = top..rows.min(top + 1 + (next() % 2) as usize);
                    let words = (tile.len() * width).div_ceil(64);
                    let mut random = |sparse: u32| -> Vec<u64> {
                        let word = |_| (0..sparse).fold(next(), |bits, _| bits & next());
                        (0..words).map(word).collect()
                    };
                    let [mut rising, mut falling, strong] = [random(2), random(3), random(1)];
                    for block in 0..words {
                        // Two of three blocks have no transition.
                        if block * 7 % 3 != top % 3 {
                            (rising[block], falling[block]) = (0, 0);
                        }
                        falling[block] &= !rising[block];
                    }
                    let nz = (words <= 64).then(|| {
                        let block = |block| u64::from(rising[block] | falling[block] != 0) << block;
                        (0..words).map(block).fold(0, |all, one| all | one)
                    });
                    all.add_bits_nz(width, tile.clone(), &rising, &falling, nz);
                    let changes = [&rising[..], &falling];
                    strong_ones.add_strong_bits(width, tile.clone(), changes, &strong, nz);
                    all_by_block.add_bits_by_block(width, tile.clone(), &rising, &falling, nz);
                    strong_by_block.add_strong_bits_by_block(
                        width,
                        tile.clone(),
                        changes,
                        &strong,
                        nz,
                    );
                    for pixel in 0..tile.len() * width {
                        let bit = |bits: &[u64]| bits[pixel / 64] >> (pixel % 64) & 1 != 0;
                        let row = top + pixel / width;
                        let cell = row / CELL * width.div_ceil(CELL) + pixel % width / CELL;
                        for (way, bits) in changes.into_iter().enumerate() {
                            expected[0][way][cell] += u8::from(bit(bits));
                            expected[1][way][cell] += u8::from(bit(bits) && bit(&strong));
                        }
                    }
                    top = tile.end;
                }
                let found = [&all, &strong_ones, &all_by_block, &strong_by_block];
                for (found, [rising, falling]) in found.into_iter().zip(expected.iter().cycle()) {
                    let case = (width, first);
                    assert_eq!(&found.cells.rising, rising, "{case:?}");
                    assert_eq!(&found.cells.falling, falling, "{case:?}");
                    let totals = [found.rising, found.falling];
                    let sums = [rising, falling]
                        .map(|cells| cells.iter().map(|&cell| u64::from(cell)).sum::<u64>());
                    assert_eq!(totals, sums, "{case:?}");
                }
            }
        }
    }

    /// The largest sums of a byte, and a tile with more blocks than `nz_blocks` has bits.
    #[test]
    fn full_tiles_fill_their_cells_and_tiles_of_over_64_blocks_are_left_out() {
        let (width, full) = (2048, [u64::MAX; 64]);
        let mut all = super::BandCells::empty(width, 16, CELL);
        let mut strong_ones = super::BandCells::empty(width, 16, CELL);
        for top in (0..16).step_by(2) {
            all.add_bits_nz(width, top..top + 2, &full, &full, Some(u64::MAX));
            strong_ones.add_strong_bits(width, top..top + 2, [&full, &full], &full, Some(u64::MAX));
        }
        for found in [all, strong_ones] {
            assert!(found.cells.rising.iter().all(|&cell| cell == 64));
            assert!(found.cells.falling.iter().all(|&cell| cell == 64));
            assert_eq!([found.rising, found.falling], [2048 * 16; 2]);
        }

        let wide = super::BandCells::empty(4096, 16, CELL);
        assert_eq!(wide.columns_with_bits(4096, &(0..1), Some(1)), Some(1));
        assert_eq!(wide.columns_with_bits(4096, &(0..2), Some(1)), None);
    }

    /// Random transitions, dense and sparse, counted pixel by pixel. The frames end within a cell
    /// in some sizes, and the rows are also added from the middle of a cell on.
    #[test]
    fn each_cell_counts_the_changes_of_its_own_pixels() {
        let mut seed = 0x1019_u64;
        let mut below = |limit: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % limit
        };
        let sizes: [(usize, usize); 6] = [
            (64, 32),
            (132, 52),
            (192, 64),
            (270, 90),
            (1080, 40),
            (7, 21),
        ];
        for (width, height) in sizes {
            let threads = std::num::NonZeroUsize::new(4).expect("4 threads");
            let alone = crate::bands::Bands::new(width);
            let shared = crate::bands::Bands::with_threads(width, threads).expect("4 threads");
            let bands_with_any = vec![true; height.div_ceil(crate::bands::BAND_ROWS)];
            for none in [0, 1, 20] {
                let changes: Vec<_> = (0..width * height)
                    .map(|_| match below(2 + none) {
                        0 => Some(Direction::Rising),
                        1 => Some(Direction::Falling),
                        _ => None,
                    })
                    .collect();
                let side = cell_side(width, height);
                for first_row in [0, side, 3] {
                    let mut expected = CellCounts::empty(width, first_row + height, side);
                    for (pixel, change) in changes.iter().enumerate() {
                        let cell = (first_row + pixel / width) / side * expected.columns
                            + pixel % width / side;
                        match change {
                            Some(Direction::Rising) => expected.rising[cell] += 1,
                            Some(Direction::Falling) => expected.falling[cell] += 1,
                            None => {}
                        }
                    }
                    let mut added = CellCounts::empty(width, first_row + height, side);
                    added.add(width, first_row, &changes);
                    assert_eq!(added, expected, "{width} by {height} from row {first_row}");
                    if first_row == 0 {
                        for bands in [&alone, &shared] {
                            let whole = CellCounts::from_transitions(
                                width,
                                height,
                                &changes,
                                &bands_with_any,
                                bands,
                            );
                            assert_eq!(whole, expected, "{width} by {height}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn from_transitions_parallel_matches_serial_with_uniform_and_mixed_runs() {
        let bands_1 = crate::bands::Bands::new(192);
        let bands_4 =
            crate::bands::Bands::with_threads(192, std::num::NonZeroUsize::new(4).unwrap())
                .expect("4-thread pool");
        for &(width, height) in &[(192_usize, 64_usize), (132, 52), (64, 32)] {
            let band_rows = crate::bands::BAND_ROWS;
            let num_bands = height.div_ceil(band_rows);
            let mut tr = vec![None; width * height];
            let mut band_any = vec![false; num_bands];
            let mut seed = 0xCAFE_BABE_u64;
            for (band, any_slot) in band_any.iter_mut().enumerate() {
                if band == 1 {
                    continue; // all-empty skipped band
                }
                *any_slot = true;
                let r0 = band * band_rows;
                let r1 = (r0 + band_rows).min(height);
                for row in r0..r1 {
                    for chunk in 0..(width / 8) {
                        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                        let mode = (seed >> 60) % 4;
                        let off = row * width + chunk * 8;
                        match mode {
                            0 => {}
                            1 => tr[off..off + 8].fill(Some(Direction::Rising)),
                            2 => tr[off..off + 8].fill(Some(Direction::Falling)),
                            _ => {
                                for k in 0..8 {
                                    seed = seed
                                        .wrapping_mul(6_364_136_223_846_793_005)
                                        .wrapping_add(1);
                                    tr[off + k] = match (seed >> 61) % 3 {
                                        0 => None,
                                        1 => Some(Direction::Rising),
                                        _ => Some(Direction::Falling),
                                    };
                                }
                            }
                        }
                    }
                    for col in (width / 8 * 8)..width {
                        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                        tr[row * width + col] = match (seed >> 61) % 3 {
                            0 => None,
                            1 => Some(Direction::Rising),
                            _ => Some(Direction::Falling),
                        };
                    }
                }
            }
            let side = cell_side(width, height);
            let mut expected = CellCounts::empty(width, height, side);
            expected.add(width, 0, &tr);
            let got_1 = CellCounts::from_transitions(width, height, &tr, &band_any, &bands_1);
            let got_4 = CellCounts::from_transitions(width, height, &tr, &band_any, &bands_4);
            assert_eq!(got_1, expected);
            assert_eq!(got_4, expected);
        }
    }

    #[test]
    fn finder_solid_and_uniform_windowed_fast_paths_match_general() {
        let width = 192_usize;
        let height = 108_usize;
        let rule = MovingRule {
            transition_limit: 6,
            area: crate::rule_set::WCAG_2_3_1.luminance_flash.area,
            region_pixels: 40 * 32,
            window: Some((40, 32)),
            tier: None,
        };
        let finder = super::Finder {
            rule,
            width,
            height,
            side: cell_side(width, height),
        };
        let mut cells = CellCounts::empty(width, height, finder.side);
        let cols = cells.columns;
        // Solid uniform 8x6 cell rectangle in the middle: triggers both `solid` Pieces skip
        // and uniform `densest` fast path.
        for r in 3..9 {
            for c in 4..12 {
                cells.rising[r * cols + c] = 64;
            }
        }
        let parts = finder.find(&cells);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].direction, Direction::Rising);
        assert_eq!(parts[0].area.pixels, 64 * 5 * 4);
        assert_eq!(
            parts[0].area.window,
            Some(super::Bounds {
                left: 32,
                top: 24,
                right: 72,
                bottom: 56,
            })
        );
    }

    /// Random pictures, against a search that judges each piece of a picture by itself.
    #[test]
    fn the_parts_of_a_frame_are_its_pieces_over_the_limit() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let (mut pieces_found, mut pictures_with_none) = (0, 0);
        for case in 0..1200 {
            let [columns, rows] =
                [1 + next() % 90, 1 + next() % 40].map(|cells| usize::try_from(cells).unwrap());
            let (width, height) = (columns * 8 - usize::from(case % 3 == 0), rows * 8);
            let window = [
                None,
                Some((width, height)),
                Some((1 + width / 3, 1 + height / 2)),
                Some((width / 8 + 8, height)),
                Some((40, 7)),
            ][case % 5];
            let rule = MovingRule {
                transition_limit: 6,
                area: AreaLimit {
                    region: Region::WholeFrame,
                    numerator: 1,
                    denominator: 4 + u32::try_from(case % 40).unwrap(),
                    comparison: [Comparison::MoreThan, Comparison::OrMore][case / 5 % 2],
                },
                region_pixels: window.map_or(width * height, |window| window.0 * window.1) as u64,
                window,
                tier: None,
            };
            let finder = Finder {
                rule,
                width,
                height,
                side: 8,
            };
            // Blocks of cells, so that there are pieces of all sizes, and single cells between them.
            let blocks: Vec<u64> = (0..400).map(|_| next() % 100).collect();
            let (dense, side) = (next() % 90, 1 + usize::try_from(next() % 12).unwrap());
            let mut picture = || -> Vec<u8> {
                (0..columns * rows)
                    .map(|cell| {
                        let block = cell / columns / side * 31 + cell % columns / side;
                        if blocks[block % 400] < dense && next() % 12 != 0 {
                            (next() % 65) as u8
                        } else {
                            0
                        }
                    })
                    .collect()
            };
            let (own, other) = (picture(), picture());
            let other: Vec<u8> = other
                .iter()
                .map(|&pixels| if case % 2 == 0 { pixels / 4 } else { pixels })
                .collect();
            let (pixels, against) = (pixels_of(&own), pixels_of(&other));
            let mut expected = Vec::new();
            let together = against * 2 <= pixels;
            if together && finder.can_break(pixels) {
                let whole = Patch::around(&own, columns);
                if let Some(area) = finder.area(&whole, pixels) {
                    expected.push(Part::new(Direction::Falling, whole, area));
                }
            }
            let mut cells = Cells::of(&own, columns);
            while let Some(first) = cells.first_in(0..rows, &(0..columns)) {
                let piece = cells.take(first);
                let of_piece = piece.pixels(&own, columns);
                let against: u64 = (piece.from[1]..piece.to[1])
                    .flat_map(|row| {
                        (piece.from[0]..piece.to[0]).map(move |column| row * columns + column)
                    })
                    .map(|cell| u64::from(other[cell]))
                    .sum();
                if !finder.can_break(of_piece)
                    || against * 2 > of_piece
                    || together && of_piece == pixels
                {
                    continue;
                }
                let patch = Patch::of(&piece, &own, columns);
                if let Some(area) = finder.area(&patch, of_piece) {
                    expected.push(Part::new(Direction::Falling, patch, area));
                }
            }
            let mut found = Vec::new();
            finder.find_one_way(Direction::Falling, &own, &other, &mut found);
            assert_eq!(format!("{found:?}"), format!("{expected:?}"), "case {case}");
            pieces_found += found.len();
            pictures_with_none += usize::from(found.is_empty());
        }
        assert!(
            pieces_found > 500 && pictures_with_none > 200,
            "{pieces_found}, {pictures_with_none}"
        );
    }

    #[test]
    fn strong_changes_are_counted_in_the_cell_of_each_pixel() {
        let limit = StrengthLimit {
            change_cd_m2: 20,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        };
        // Whole cells of 8, 4 and 1 pixels, then cells that the frame cuts off.
        for [width, height] in [[128, 64], [40, 32], [7, 9], [131, 75]] {
            let side = cell_side(width, height);
            let pixels = width * height;
            let transitions: Vec<Option<Direction>> = (0..pixels)
                .map(|pixel| match pixel % 5 {
                    0 | 3 => Some(Direction::Rising),
                    1 => Some(Direction::Falling),
                    _ => None,
                })
                .collect();
            let light = |step: usize| -> Vec<u32> {
                (0..pixels)
                    .map(|pixel| u32::try_from(pixel * step % 41).expect("small") << 16)
                    .collect()
            };
            let (origins, now) = (light(7), light(11));
            let mut expected = CellCounts::empty(width, height, side);
            for pixel in 0..pixels {
                let cell = cell_of(pixel, width, side);
                if origins[pixel].abs_diff(now[pixel]) > 20 << 16 {
                    match transitions[pixel] {
                        Some(Direction::Rising) => expected.rising[cell] += 1,
                        Some(Direction::Falling) => expected.falling[cell] += 1,
                        None => {}
                    }
                }
            }
            assert!(
                expected
                    .rising
                    .iter()
                    .chain(&expected.falling)
                    .any(|&c| c > 0)
            );
            // In two parts, as the bands of a frame come.
            let mut cells = CellCounts::empty(width, height, side);
            let first = height / side / 2 * side;
            for rows in [0..first, first..height] {
                let part = rows.start * width..rows.end * width;
                let light = [&origins[part.clone()], &now[part.clone()]];
                cells.add_strong(width, rows.start, &transitions[part], light, limit);
            }
            assert_eq!(cells, expected, "{width} by {height}");
        }
    }

    #[test]
    fn uniform_patch_centre_and_shared_match_general_loop() {
        let uniform = super::Patch {
            corner: [3, 5],
            wide: 7,
            cells: vec![42; 7 * 4],
            uniform: Some(42),
        };
        let general = super::Patch {
            uniform: None,
            ..uniform.clone()
        };
        let other_uniform = super::Patch {
            corner: [5, 6],
            wide: 6,
            cells: vec![30; 6 * 5],
            uniform: Some(30),
        };
        let other_general = super::Patch {
            uniform: None,
            ..other_uniform.clone()
        };
        let pixels = 42_u64 * 7 * 4;
        assert_eq!(uniform.centre(pixels), general.centre(pixels));
        for shift in [[0, 0], [1, -1], [-2, 3], [20, 0]] {
            assert_eq!(
                uniform.shared(&other_uniform, shift),
                general.shared(&other_general, shift)
            );
            assert_eq!(
                other_uniform.shared(&uniform, shift),
                other_general.shared(&general, shift)
            );
        }

        // Also check 1920x1080 (height % BAND_ROWS == 8, divisible by CELL == 8) uniform band.
        let width = 32_usize;
        let height = 24_usize;
        let tr = vec![Some(Direction::Falling); width * height];
        let band_any = vec![true; 2];
        let bands_1 = crate::bands::Bands::new(width);
        let bands_4 =
            crate::bands::Bands::with_threads(width, std::num::NonZeroUsize::new(4).unwrap())
                .expect("4-thread pool");
        let mut expected = CellCounts::empty(width, height, cell_side(width, height));
        expected.add(width, 0, &tr);
        assert_eq!(
            CellCounts::from_transitions(width, height, &tr, &band_any, &bands_1),
            expected
        );
        assert_eq!(
            CellCounts::from_transitions(width, height, &tr, &band_any, &bands_4),
            expected
        );
    }

    #[test]
    fn the_reach_holds_each_frame_of_a_change_over_two_frames() {
        // Seven changes of a patch over 40% of the frame, the first over two frames. In the
        // first of them the patch lies 32 rows higher.
        let changes = [2, 3, 8, 13, 18, 23, 28, 31];
        let found = over_the_limit(31, |number, column, row| {
            let at = changes.iter().position(|&frame| frame == number)?;
            let order = u32::try_from(at.saturating_sub(1)).expect("a few changes");
            let top = if number == 2 { 0 } else { 32 };
            (column < 160 && (top..top + 128).contains(&row)).then(|| in_turn(order))
        });
        let around = Bounds {
            left: 0,
            top: 0,
            right: 160,
            bottom: 160,
        };
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0.pixels, 160 * 128);
        assert_eq!(found[0].1, Reach { around, side: 8 });
    }
}
