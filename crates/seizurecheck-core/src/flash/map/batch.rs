//! The runs that the frames of a batch start in one band, added to the maps in one go.
//!
//! The bit slices of a counter hold the pixels that started a run for each of the last 64 frames,
//! so the map can wait for the end of a batch. Then it adds up by pixel first and by cell last:
//! [`PixelSums`] counts for each bit of a word how many words have it, with the additions that a
//! counter in hardware does, and only the digits of those counts are counted over the pixels of a
//! cell. Added frame by frame, every word would be counted over each cell it reaches.

use core::ops::Range;

use super::{BAND_ROWS, BLOCK, Places, Started};
use crate::flash::clock::FrameNumber;
use crate::flash::counting::BandRing;
use crate::flash::counting_bs::{BS_RING_W, bits_from};

/// The most blocks side by side in one [`PixelSums`]: one bit for each in a word.
pub(super) const COLUMNS: usize = 64;

/// How many words [`PixelSums`] adds to each column at a time.
pub(super) const WORDS: usize = 8;

/// The digits of a count of up to 1,024: 64 frames in the 16 rows of a band.
pub(super) const DIGITS: usize = 11;

/// The most frames that [`Started::add_batch`] takes.
const MOST_FRAMES: usize = BS_RING_W;

const _: () = assert!(MOST_FRAMES * BAND_ROWS < 1 << DIGITS);

/// How many of the words added to a column have each bit, for columns of words side by side.
pub(super) struct PixelSums {
    /// Bit `b` of `digits[d][column]` is the binary digit `d` of the count for bit `b`.
    digits: [[u64; COLUMNS]; DIGITS],
    /// The words that still have to be added, and the number of rows with any.
    waiting: [[u64; COLUMNS]; WORDS],
    rows: usize,
    columns: usize,
}

/// The sum of three bits for each bit of the words: its lower and its higher digit.
#[inline]
fn add_three([a, b, c]: [u64; 3]) -> [u64; 2] {
    let differs = a ^ b;
    [differs ^ c, a & b | differs & c]
}

/// Adds the eight rows of `waiting` to the numbers in `digits`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "compiled once for every processor and once for those with AVX2"
)]
pub(super) fn add_waiting(
    digits: &mut [[u64; COLUMNS]; DIGITS],
    waiting: &[[u64; COLUMNS]; WORDS],
    columns: usize,
) {
    let [ones, twos, fours, more @ ..] = digits;
    let [row_1, row_2, row_3, row_4, row_5, row_6, row_7, row_8] = waiting;
    let mut carry = [0; COLUMNS];
    for at in 0..columns.min(COLUMNS) {
        let [one, two_1] = add_three([ones[at], row_1[at], row_2[at]]);
        let [one, two_2] = add_three([one, row_3[at], row_4[at]]);
        let [two, four_1] = add_three([twos[at], two_1, two_2]);
        let [one, two_1] = add_three([one, row_5[at], row_6[at]]);
        let [one, two_2] = add_three([one, row_7[at], row_8[at]]);
        let [two, four_2] = add_three([two, two_1, two_2]);
        let [four, eight] = add_three([fours[at], four_1, four_2]);
        (ones[at], twos[at], fours[at], carry[at]) = (one, two, four, eight);
    }
    for digit in more {
        let mut left = 0;
        for (digit, carry) in digit.iter_mut().zip(&mut carry).take(columns) {
            let higher = *digit & *carry;
            *digit ^= *carry;
            *carry = higher;
            left |= higher;
        }
        if left == 0 {
            return;
        }
    }
}

#[cfg(target_arch = "x86_64")]
fearless_simd::kernel! {
    /// As [`add_waiting`], with the instructions of a processor that has AVX2.
    pub(super) fn add_waiting_avx2(
        _avx2: Avx2,
        digits: &mut [[u64; COLUMNS]; DIGITS],
        waiting: &[[u64; COLUMNS]; WORDS],
        columns: usize,
    ) {
        add_waiting(digits, waiting, columns);
    }
}

impl PixelSums {
    pub(super) fn new() -> Self {
        Self {
            digits: [[0; COLUMNS]; DIGITS],
            waiting: [[0; COLUMNS]; WORDS],
            rows: 0,
            columns: 0,
        }
    }

    /// Begins anew, with `columns` columns.
    pub(super) fn clear(&mut self, columns: usize) {
        for digit in &mut self.digits {
            digit[..columns].fill(0);
        }
        self.columns = columns;
    }

    /// Adds one word to each column whose bit is set in `marks`.
    pub(super) fn add(&mut self, words: &[u64], marks: u64) {
        let row = &mut self.waiting[self.rows];
        let mut left = marks;
        while left != 0 {
            let column = left.trailing_zeros() as usize;
            left &= left - 1;
            row[column] = words[column];
        }
        self.rows += 1;
        if self.rows == WORDS {
            self.add_rows();
        }
    }

    /// Adds the words that wait.
    pub(super) fn add_rows(&mut self) {
        if self.rows == 0 {
            return;
        }
        #[cfg(target_arch = "x86_64")]
        if let Some(avx2) = crate::simd::avx2() {
            add_waiting_avx2(avx2, &mut self.digits, &self.waiting, self.columns);
        } else {
            add_waiting(&mut self.digits, &self.waiting, self.columns);
        }
        #[cfg(not(target_arch = "x86_64"))]
        add_waiting(&mut self.digits, &self.waiting, self.columns);
        for row in &mut self.waiting[..self.rows] {
            row[..self.columns].fill(0);
        }
        self.rows = 0;
    }

    /// The sum of the counts of the pixels `of` in `column`.
    pub(super) fn total(&self, column: usize, of: u64) -> u32 {
        let digits = (0..).zip(&self.digits);
        digits
            .map(|(digit, words)| (words[column] & of).count_ones() << digit)
            .sum()
    }
}

/// The runs that a band started in the last frames, from the bit slices of its counter. The blocks
/// of a twin are in its parent until their bit is set.
#[derive(Clone, Copy)]
pub(crate) struct RunStarts<'a, 'r> {
    pub(crate) own: &'a BandRing<'r>,
    /// The parent of a twin, and a bit for each block of the band that left it.
    pub(crate) parent: Option<(&'a BandRing<'r>, &'a [u64])>,
}

impl<'a, 'r> RunStarts<'a, 'r> {
    /// The starts of a count that is no twin.
    pub(crate) fn of(own: &'a BandRing<'r>) -> Self {
        Self { own, parent: None }
    }

    /// Whether [`Started::add_batch`] can read the starts: the frames before the last one are only
    /// in bit slices.
    pub(crate) fn are_sliced(&self) -> bool {
        self.own.is_bitsliced() && self.parent.is_none_or(|(parent, _)| parent.is_bitsliced())
    }

    /// Adds the words of the blocks from `first` on, as many as `sums` has columns. The blocks are
    /// in one tile of each ring.
    fn add_to(&self, sums: &mut PixelSums, first: usize, frame: FrameNumber) {
        let columns = sums.columns;
        let detached = self
            .parent
            .map_or(!0, |(_, detached)| bits_from(detached, first));
        let parent = self.parent.map(|(parent, _)| (parent, !detached));
        for (ring, blocks) in [(self.own, detached)].into_iter().chain(parent) {
            if let Some((words, marks)) = ring.started_words(frame, first, columns)
                && marks & blocks != 0
            {
                sums.add(words, marks & blocks);
            }
        }
    }
}

/// What the tiles of a band have given one map so far. Tiles below each other reach the same cells,
/// so their runs are added up by pixel together.
pub(crate) struct Waiting {
    sums: PixelSums,
    /// The first block that the sums are of, where there are any.
    first: Option<usize>,
}

impl Waiting {
    pub(crate) fn new() -> Self {
        Self {
            sums: PixelSums::new(),
            first: None,
        }
    }
}

impl Started {
    /// Adds the runs of map `map` that start in the `frames` of a batch in band `band`. It adds
    /// what [`Self::add`] adds when it gets each block of each of these frames.
    ///
    /// The frames lie in the last 64 that the counter recorded.
    pub(crate) fn add_batch(
        &mut self,
        places: &Places,
        place: [usize; 2],
        starts: RunStarts<'_, '_>,
        frames: &[FrameNumber],
    ) {
        let mut waiting = Waiting::new();
        let blocks = 0..starts.own.block_count();
        self.add_tile(places, &mut waiting, place, starts, blocks, frames);
        self.finish_tiles(places, &mut waiting, place);
    }

    /// [`Self::add_batch`] for the blocks `of_tile` of the band, which are whole tiles of the
    /// counter. Some of it stays in `waiting` until [`Self::finish_tiles`]. The sooner it comes
    /// after the frames of the tile, the less of the starts has left the cache.
    pub(crate) fn add_tile(
        &mut self,
        places: &Places,
        waiting: &mut Waiting,
        [map, band]: [usize; 2],
        starts: RunStarts<'_, '_>,
        of_tile: Range<usize>,
        frames: &[FrameNumber],
    ) {
        assert!(frames.len() <= MOST_FRAMES, "more frames than the ring has");
        let blocks = starts.own.block_count();
        let tiles = [Some(starts.own), starts.parent.map(|(parent, _)| parent)];
        let tiles = tiles.map(|ring| ring.map_or(usize::MAX, BandRing::blocks_of_a_tile));
        let width = places.grid.width;
        let in_a_row = width / BLOCK;
        // Blocks below each other have the same pieces where each row has whole blocks.
        let has_rows = width.is_multiple_of(BLOCK)
            && in_a_row <= COLUMNS
            && tiles
                .iter()
                .all(|&tile| tile >= blocks || tile.is_multiple_of(in_a_row));
        let cells_of = |block: usize| places.first_cells[band * BAND_ROWS + block / in_a_row];
        let mut first = of_tile.start;
        while first < of_tile.end {
            let columns = if has_rows {
                in_a_row
            } else {
                let left = tiles.map(|tile| tile - first % tile);
                left[0].min(left[1]).min(of_tile.end - first).min(COLUMNS)
            };
            let goes_on = has_rows
                && waiting
                    .first
                    .is_some_and(|waiting| cells_of(waiting) == cells_of(first));
            if !goes_on {
                self.finish_tiles(places, waiting, [map, band]);
                waiting.sums.clear(columns);
                waiting.first = Some(first);
            }
            for &frame in frames {
                starts.add_to(&mut waiting.sums, first, frame);
            }
            first += columns;
        }
    }

    /// Adds what is left in `waiting`.
    pub(crate) fn finish_tiles(
        &mut self,
        places: &Places,
        waiting: &mut Waiting,
        [map, band]: [usize; 2],
    ) {
        if let Some(first) = waiting.first.take() {
            waiting.sums.add_rows();
            self.add_sums(places, [map, band, first], &waiting.sums);
        }
    }

    /// Adds the counts of the pixels of the blocks from `first` on.
    fn add_sums(&mut self, places: &Places, [map, band, first]: [usize; 3], sums: &PixelSums) {
        if sums
            .digits
            .iter()
            .all(|row| row[..sums.columns].iter().all(|&word| word == 0))
        {
            return;
        }
        let first_row = band * BAND_ROWS;
        let first_cell = self.make_room(places, band);
        let counts = &mut self.counts[map * self.cells..][..self.cells];
        for column in 0..sums.columns {
            let [row, from, to] = places.blocks[first + column];
            for piece in &places.pieces[from..to] {
                let more = sums.total(column, piece.pixels);
                // The last block of a band can reach past the band, but no pixel there starts a run.
                if more != 0 {
                    let cells = places.first_cells[first_row + row + piece.row] - first_cell;
                    counts[cells + piece.column] += more;
                }
            }
        }
    }
}
