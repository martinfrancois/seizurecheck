//! The pieces of a picture of cells: the cells that touch each other, at a side or a corner.
//!
//! A cell is one bit here, and a row of them whole words. A piece grows from one of its cells, a row at a time,
//! down and up over the picture until nothing comes to it. That takes the same few steps for 64 cells in a row as
//! for one, and the search can stop once the cells that are left are too few for anyone who asks.

use core::ops::Range;

/// The cells of a word.
const WORD: usize = 64;

/// The cells of a picture that are in no piece yet.
pub(super) struct Cells {
    /// The words of a row.
    words: usize,
    left: Vec<u64>,
    /// No cell between two pieces.
    piece: Vec<u64>,
}

/// Cells that touch each other.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Piece {
    /// The first column and row, and those after the last.
    pub(super) from: [usize; 2],
    pub(super) to: [usize; 2],
    /// The words of a row.
    words: usize,
    /// Its cells in the rows from the first to the last.
    cells: Vec<u64>,
}

impl Cells {
    /// The cells of `picture`, rows of `columns` cells, that are not 0.
    pub(super) fn of(picture: &[u8], columns: usize) -> Self {
        let words = columns.div_ceil(WORD);
        let rows = picture.len() / columns;
        let mut left = vec![0; words * rows];
        #[cfg(target_arch = "x86_64")]
        let avx2 = crate::simd::avx2();
        for (bits, cells) in left
            .chunks_exact_mut(words)
            .zip(picture.chunks_exact(columns))
        {
            #[cfg(target_arch = "x86_64")]
            if let Some(avx2) = avx2 {
                super::avx2::with_pixels(avx2, cells, bits);
                continue;
            }
            with_pixels(cells, bits);
        }
        Self {
            words,
            left,
            piece: vec![0; words * rows],
        }
    }

    /// The column and row of the first cell that is left in `rows` and, in each, in the words of `columns`.
    pub(super) fn first_in(
        &self,
        rows: Range<usize>,
        columns: &Range<usize>,
    ) -> Option<[usize; 2]> {
        let in_row = columns.start / WORD..columns.end.div_ceil(WORD).min(self.words);
        rows.into_iter().find_map(|row| {
            let (at, cells) = in_row
                .clone()
                .map(|word| (word, self.left[row * self.words + word]))
                .find(|&(_, cells)| cells != 0)?;
            Some([at * WORD + cells.trailing_zeros() as usize, row])
        })
    }

    /// Takes out the piece of the cell in `column` and `row`, which is left.
    pub(super) fn take(&mut self, [column, row]: [usize; 2]) -> Piece {
        let words = self.words;
        self.piece[row * words + column / WORD] = 1 << (column % WORD);
        let rows = self.reach(row..row + 1);
        let places = rows.start * words..rows.end * words;
        let cells = self.piece[places.clone()].to_vec();
        for (left, piece) in self.left[places.clone()].iter_mut().zip(&cells) {
            *left &= !piece;
        }
        self.piece[places].fill(0);
        let any = |word: usize| {
            cells
                .iter()
                .skip(word)
                .step_by(words)
                .fold(0, |any, cells| any | cells)
        };
        let used = || (0..words).map(any).enumerate().filter(|&(_, any)| any != 0);
        let (left, lowest) = used().next().expect("a piece has a cell");
        let (right, highest) = used().next_back().expect("a piece has a cell");
        Piece {
            from: [left * WORD + lowest.trailing_zeros() as usize, rows.start],
            to: [
                (right + 1) * WORD - highest.leading_zeros() as usize,
                rows.end,
            ],
            words,
            cells,
        }
    }

    /// The pieces that have one of the cells for which `is_start` holds, together.
    pub(super) fn pieces_with(
        mut self,
        is_start: impl Fn(usize, usize) -> bool,
    ) -> impl Fn(usize, usize) -> bool {
        let words = self.words;
        for (word, piece) in self.piece.iter_mut().enumerate() {
            let (row, first) = (word / words, word % words * WORD);
            let mut cells = self.left[word];
            while cells != 0 {
                let cell = cells.trailing_zeros();
                cells &= cells - 1;
                *piece |= u64::from(is_start(first + cell as usize, row)) << cell;
            }
        }
        let rows = self.piece.len() / words;
        self.reach(0..rows);
        move |column, row| self.piece[row * words + column / WORD] >> (column % WORD) & 1 != 0
    }

    /// Adds to the cells of `piece`, which lie in `rows`, every cell that touches one of them, until none does.
    /// Returns the rows that it then has cells in.
    fn reach(&mut self, mut rows: Range<usize>) -> Range<usize> {
        let words = self.words;
        let last = self.left.len() / words - 1;
        for row in rows.clone() {
            self.fill_row(row);
        }
        loop {
            let mut grew = false;
            let mut row = rows.start + 1;
            while row <= last && (row <= rows.end) {
                let new = self.grow_row(row, row - 1);
                grew |= new;
                if row == rows.end {
                    if !new {
                        break;
                    }
                    rows.end += 1;
                }
                row += 1;
            }
            let mut row = rows.end - 1;
            while row > 0 && row >= rows.start {
                row -= 1;
                let new = self.grow_row(row, row + 1);
                grew |= new;
                if row < rows.start {
                    if !new {
                        break;
                    }
                    rows.start = row;
                }
            }
            if !grew {
                return rows;
            }
        }
    }

    /// Adds the cells of `row` that touch a cell of the piece in the row `beside` it, and what these reach in the
    /// row. Returns whether there are any.
    fn grow_row(&mut self, row: usize, beside: usize) -> bool {
        let words = self.words;
        let mut new = 0;
        for word in 0..words {
            let beside = &self.piece[beside * words..][..words];
            let before = word.checked_sub(1).map_or(0, |word| beside[word] >> 63);
            let after = beside.get(word + 1).map_or(0, |next| next << 63);
            let own = beside[word];
            let touched = own | own << 1 | before | own >> 1 | after;
            let at = row * words + word;
            let added = touched & self.left[at] & !self.piece[at];
            self.piece[at] |= added;
            new |= added;
        }
        if new != 0 {
            self.fill_row(row);
        }
        new != 0
    }

    /// Adds the cells next to those of the piece in `row`, up to where there is none.
    fn fill_row(&mut self, row: usize) {
        let places = row * self.words..(row + 1) * self.words;
        let (left, piece) = (&self.left[places.clone()], &mut self.piece[places]);
        // A sum carries from a cell of the piece through the cells after it, and clears them.
        let mut carry = false;
        for (&left, piece) in left.iter().zip(piece.iter_mut()) {
            let (sum, over) = left.overflowing_add(*piece);
            let (sum, again) = sum.overflowing_add(u64::from(carry));
            carry = over | again;
            *piece |= (sum ^ left) & left;
        }
        // The cells before them: 1, 2, 4 and more at once, as long as there is no gap.
        let mut after = 0;
        for (&left, piece) in left.iter().zip(piece).rev() {
            let (mut cells, mut open) = (*piece | (after << 63 & left), left);
            for step in [1, 2, 4, 8, 16, 32] {
                cells |= open & cells >> step;
                open &= open >> step;
            }
            *piece = cells;
            after = cells & 1;
        }
    }
}

impl Piece {
    /// The cells next to each other in each of its rows: the row, the first column and the one after the last.
    pub(super) fn runs(&self) -> impl Iterator<Item = (usize, Range<usize>)> {
        let words = self.words;
        self.cells.iter().enumerate().flat_map(move |(at, &cells)| {
            let (row, first) = (self.from[1] + at / words, at % words * WORD);
            let mut cells = cells;
            core::iter::from_fn(move || {
                let from = cells.trailing_zeros();
                if from as usize == WORD {
                    return None;
                }
                let long = (cells >> from).trailing_ones();
                cells &= u64::MAX.checked_shl(from + long).unwrap_or(0);
                let from = first + from as usize;
                Some((row, from..from + long as usize))
            })
        })
    }

    /// The pixels of its cells in `picture`, rows of `columns` cells.
    #[cfg(test)]
    pub(super) fn pixels(&self, picture: &[u8], columns: usize) -> u64 {
        self.runs()
            .map(|(row, run)| super::pixels_of(&picture[row * columns..][run]))
            .sum()
    }

    /// The rectangle around it in `picture`, rows of `columns` cells, with 0 in the cells of other pieces.
    pub(super) fn rectangle(&self, picture: &[u8], columns: usize) -> Vec<u8> {
        let ([left, top], [right, bottom]) = (self.from, self.to);
        let wide = right - left;
        let mut cells = vec![0; wide * (bottom - top)];
        for (row, run) in self.runs() {
            let own = &picture[row * columns..][run.clone()];
            cells[(row - top) * wide..][run.start - left..run.end - left].copy_from_slice(own);
        }
        cells
    }
}

/// Notes in `bits` which of `cells` are not 0.
fn with_pixels(cells: &[u8], bits: &mut [u64]) {
    for (bits, cells) in bits.iter_mut().zip(cells.chunks(WORD)) {
        *bits = crate::flash::mask_of(cells, |&pixels| pixels != 0);
    }
}

/// Where a window of `size` columns and rows holds the most pixels of `picture`, rows of `columns` cells. The place
/// is known to 8 columns, and the rectangle holds the window wherever it starts in them, so a window holds no more
/// than the pixels returned.
pub(super) fn fullest_window(
    picture: &[u8],
    columns: usize,
    size: [usize; 2],
) -> (u32, [Range<usize>; 2]) {
    const GROUP: usize = 8;
    let groups = columns.div_ceil(GROUP);
    // The pixels of each group in each row.
    let in_rows: Vec<u32> = picture
        .chunks_exact(columns)
        .flat_map(|row| row.chunks(GROUP))
        .map(|cells| {
            let Ok(cells) = cells.try_into() else {
                return cells.iter().map(|&pixels| u32::from(pixels)).sum();
            };
            let cells = u64::from_le_bytes(cells);
            let pairs = (cells & 0x00ff_00ff_00ff_00ff) + (cells >> 8 & 0x00ff_00ff_00ff_00ff);
            (pairs.wrapping_mul(0x0001_0001_0001_0001) >> 48) as u32
        })
        .collect();
    let rows = in_rows.len() / groups;
    let [wide, tall] = [size[0].min(columns), size[1].min(rows)];
    let held = ((wide + GROUP - 2) / GROUP + 1).min(groups);
    let places = (columns - wide) / GROUP + 1;
    let mut in_groups = vec![0_u32; groups];
    let (mut most, mut at) = (0, [0, 0]);
    for (bottom, comes) in in_rows.chunks_exact(groups).enumerate() {
        for (pixels, comes) in in_groups.iter_mut().zip(comes) {
            *pixels += comes;
        }
        let Some(top) = (bottom + 1).checked_sub(tall) else {
            continue;
        };
        let mut pixels: u32 = in_groups[..held].iter().sum();
        for place in 0..places {
            if pixels > most {
                (most, at) = (pixels, [place, top]);
            }
            pixels -= in_groups[place];
            pixels += in_groups.get(place + held).copied().unwrap_or(0);
        }
        for (pixels, leaves) in in_groups.iter_mut().zip(&in_rows[top * groups..]) {
            *pixels -= leaves;
        }
    }
    let [place, top] = at;
    let across = place * GROUP..((place + held) * GROUP).min(columns);
    (most, [across, top..top + tall])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Random pictures, against a search that goes from cell to cell.
    #[test]
    fn the_pieces_of_a_picture_are_the_cells_that_reach_each_other() {
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for columns in [1, 2, 31, 63, 64, 65, 100, 128, 240] {
            for one_in in [1, 2, 3, 5, 40] {
                let rows = 12;
                let frame: Vec<u8> = (0..columns * rows)
                    .map(|_| {
                        let pixels = (next() % 64) as u8 + 1;
                        if next() % one_in == 0 { pixels } else { 0 }
                    })
                    .collect();
                let mut piece_of = vec![None; frame.len()];
                let mut expected = Vec::new();
                for first in 0..frame.len() {
                    if frame[first] == 0 || piece_of[first].is_some() {
                        continue;
                    }
                    let mut cells = vec![first];
                    piece_of[first] = Some(expected.len());
                    let mut at = 0;
                    while let Some(&cell) = cells.get(at) {
                        let (row, column) = (cell / columns, cell % columns);
                        for row in row.saturating_sub(1)..rows.min(row + 2) {
                            for column in column.saturating_sub(1)..columns.min(column + 2) {
                                let near = row * columns + column;
                                if frame[near] != 0 && piece_of[near].is_none() {
                                    piece_of[near] = Some(expected.len());
                                    cells.push(near);
                                }
                            }
                        }
                        at += 1;
                    }
                    cells.sort_unstable();
                    expected.push(cells);
                }
                let mut left = Cells::of(&frame, columns);
                let pieces: Vec<Piece> = core::iter::from_fn(|| {
                    let first = left.first_in(0..rows, &(0..columns))?;
                    Some(left.take(first))
                })
                .collect();
                let name = format!("{columns} columns, one in {one_in}");
                assert_eq!(pieces.len(), expected.len(), "{name}");
                for (piece, cells) in pieces.iter().zip(&expected) {
                    let own: Vec<usize> = piece
                        .runs()
                        .flat_map(|(row, run)| run.map(move |column| row * columns + column))
                        .collect();
                    assert_eq!(&own, cells, "{name}");
                    let pixels: u64 = cells.iter().map(|&cell| u64::from(frame[cell])).sum();
                    assert_eq!(piece.pixels(&frame, columns), pixels, "{name}");
                    let ends = |of: fn(usize, usize) -> usize| {
                        let places = || cells.iter().map(|&cell| of(cell, columns));
                        (places().min().unwrap(), places().max().unwrap() + 1)
                    };
                    let (across, down) = (
                        ends(|cell, wide| cell % wide),
                        ends(|cell, wide| cell / wide),
                    );
                    assert_eq!(
                        (piece.from, piece.to),
                        ([across.0, down.0], [across.1, down.1]),
                        "{name}"
                    );
                }
                let start = |cell: usize| frame[cell] % 9 == 1;
                let kept = Cells::of(&frame, columns)
                    .pieces_with(|column, row| start(row * columns + column));
                let held: Vec<bool> = expected
                    .iter()
                    .map(|cells| cells.iter().any(|&cell| start(cell)))
                    .collect();
                for (cell, piece) in piece_of.iter().enumerate() {
                    let expected = piece.is_some_and(|piece: usize| held[piece]);
                    assert_eq!(kept(cell % columns, cell / columns), expected, "{name}");
                }
            }
        }
    }
}
