//! Where in the picture the transitions of a video lie: how many each cell of
//! a grid saw, added up over the frames.
//!
//! A [`Tally`] takes the transitions a counting stage admits, frame after
//! frame, and counts them as the rings do: a run of transitions in one
//! direction counts once, when it starts. It keeps the runs itself, 64 pixels
//! at a time, because the rings forget the oldest runs and the batches write
//! them in several forms. Why:
//! `docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`.

use super::admission::PackedBandBits;
use super::clock::FrameNumber;
use super::detection::Direction;
use crate::bands::{BAND_ROWS, Bands};

/// The most cells along the longer side of a frame.
const MOST_CELLS: usize = 32;

/// The pixels whose state a [`Block`] holds, one bit each.
const BLOCK: usize = 64;

/// The square cells of a frame. Those of the last column and the last row are
/// smaller where the side of a cell does not divide the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grid {
    width: usize,
    height: usize,
    /// The side of a cell in pixels.
    pub(crate) cell: usize,
    pub(crate) columns: usize,
    pub(crate) rows: usize,
}

impl Grid {
    pub(crate) fn of(width: usize, height: usize) -> Self {
        let cell = width.max(height).div_ceil(MOST_CELLS);
        Self {
            width,
            height,
            cell,
            columns: width.div_ceil(cell),
            rows: height.div_ceil(cell),
        }
    }

    /// The words of 64 pixels that hold one row of the frame.
    fn words_per_row(self) -> usize {
        self.width.div_ceil(BLOCK)
    }

    /// Adds the pixels `started` holds, in word `word` of row `row` of the
    /// frame, to the cells of `counts`, whose first row of cells is
    /// `first_row`.
    fn add(self, counts: &mut [u32], first_row: usize, row: usize, word: usize, started: u64) {
        let cells = (row / self.cell - first_row) * self.columns;
        let mut left = started;
        while left != 0 {
            let column = (word * BLOCK + left.trailing_zeros() as usize) / self.cell;
            // The bits of the word that lie before the next cell.
            let end = (column + 1) * self.cell - word * BLOCK;
            let here = if end >= BLOCK {
                left
            } else {
                left & ((1 << end) - 1)
            };
            counts[cells + column] += here.count_ones();
            left ^= here;
        }
    }
}

/// The `len` bits of `words` from bit `from` on.
fn bits_at(words: &[u64], from: usize, len: usize) -> u64 {
    let (word, shift) = (from / BLOCK, from % BLOCK);
    let mut bits = words[word] >> shift;
    if shift + len > BLOCK {
        bits |= words[word + 1] << (BLOCK - shift);
    }
    if len < BLOCK {
        bits &= (1 << len) - 1;
    }
    bits
}

/// A frame whose transitions a map takes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MapFrame {
    pub(crate) number: FrameNumber,
    /// The first frame of the counting window that ends at this one.
    pub(crate) window_from: FrameNumber,
    /// Whether the result reports the frame. The runs of the frames before a
    /// time range go on into it, but only its own transitions count.
    pub(crate) reported: bool,
}

/// The last transitions of 64 pixels of one row, stored bit-sliced relative to this block's
/// `epoch` (`off == 0` means older than `epoch` or never transitioned; `off in 1..=255` means
/// frame `epoch + off - 1`). Uses 80 bytes per 64 pixels (1.25 B/px) with zero heap allocations
/// and keeps every block independent so tile-major batching across frames never aliases epochs.
#[derive(Clone, Copy, Debug, Default)]
struct BitSlicedBlock {
    /// The pixels whose last transition brightens.
    rising: u64,
    /// 8-bit unsigned `(last_transition_frame - epoch + 1)` per pixel (`0` = expired).
    off: [u64; 8],
    /// Base frame for `off` (`0` = uninitialized).
    epoch: FrameNumber,
}

impl BitSlicedBlock {
    #[inline]
    fn take(&mut self, rise: u64, fall: u64, frame: MapFrame) -> u64 {
        let changed = rise | fall;
        if self.epoch == 0 {
            self.epoch = frame.window_from.max(1);
        } else if frame.number < self.epoch || frame.number - self.epoch > 254 {
            let new_epoch = frame.window_from.max(1);
            if new_epoch >= self.epoch {
                self.rebase(new_epoch - self.epoch);
            } else {
                self.off = [0; 8];
            }
            self.epoch = new_epoch;
        }
        let epoch = self.epoch;
        let recent = if frame.window_from <= epoch {
            self.off[0]
                | self.off[1]
                | self.off[2]
                | self.off[3]
                | self.off[4]
                | self.off[5]
                | self.off[6]
                | self.off[7]
        } else {
            let thresh = frame.window_from - epoch + 1;
            if thresh > 255 {
                0
            } else {
                let mut ge = u64::MAX;
                for (bit, &plane) in self.off.iter().enumerate() {
                    if (thresh >> bit) & 1 != 0 {
                        ge &= plane;
                    } else {
                        ge |= plane;
                    }
                }
                ge
            }
        };
        let continues = recent & ((rise & self.rising) | (fall & !self.rising));
        let now_off = frame.number - epoch + 1;
        debug_assert!((1..=255).contains(&now_off));
        let keep = !changed;
        for (bit, plane) in self.off.iter_mut().enumerate() {
            let set = if (now_off >> bit) & 1 != 0 {
                changed
            } else {
                0
            };
            *plane = (*plane & keep) | set;
        }
        self.rising = (self.rising | rise) & !fall;
        changed & !continues
    }

    #[inline]
    fn rebase(&mut self, delta: u32) {
        if delta >= 255 {
            self.off = [0; 8];
            return;
        }
        let mut borrow = 0_u64;
        let mut diff = [0_u64; 8];
        for bit in 0..8 {
            let a = self.off[bit];
            let d = if (delta >> bit) & 1 != 0 { u64::MAX } else { 0 };
            diff[bit] = a ^ d ^ borrow;
            borrow = (!a & d) | (!(a ^ d) & borrow);
        }
        let keep = !borrow;
        for bit in 0..8 {
            self.off[bit] = diff[bit] & keep;
        }
    }
}

/// Storage for one band's last-transition state: empty before the first transition, 8-bit
/// bit-sliced blocks for all frame rates up to 254 fps, or exact 32-bit packed entries
/// `(frame << 1) | rising` for extreme frame rates (> 254 frames in a 1-second window).
#[derive(Clone, Debug, Default)]
enum BandStorage {
    #[default]
    Empty,
    BitSliced(Vec<BitSlicedBlock>),
    Wide {
        words_per_row: usize,
        /// Per pixel `(last_frame << 1) | u32::from(rising)`, `0` = none.
        entries: Vec<u32>,
    },
}

/// The transitions of one frame that start a run in one band, by cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Started {
    /// The first row of cells of `counts`.
    first_row: usize,
    /// Whole rows of cells, or nothing where no run starts.
    counts: Vec<u32>,
}

/// The runs of the pixels of one band.
#[derive(Clone, Debug, Default)]
pub(crate) struct BandRuns {
    storage: BandStorage,
}

impl BandRuns {
    /// Ensures `self.storage` can represent `frame` (initializing bit-sliced blocks or promoting
    /// to `Wide` if the counting window spans more than 254 frames).
    fn prepare(&mut self, grid: Grid, band: usize, frame: MapFrame) {
        let words = grid.words_per_row();
        let first = band * BAND_ROWS;
        let last = (first + BAND_ROWS).min(grid.height) - 1;
        let rows = last + 1 - first;
        let min_epoch = frame.window_from.max(1);
        let fits_bitsliced = frame.number >= min_epoch && frame.number - min_epoch <= 254;
        match &mut self.storage {
            BandStorage::Empty => {
                if fits_bitsliced {
                    self.storage =
                        BandStorage::BitSliced(vec![BitSlicedBlock::default(); words * rows]);
                } else {
                    self.storage = BandStorage::Wide {
                        words_per_row: words,
                        entries: vec![0_u32; words * rows * BLOCK],
                    };
                }
            }
            BandStorage::BitSliced(blocks) => {
                if fits_bitsliced {
                    return;
                }
                // Promote losslessly to exact 32-bit per-pixel `(frame << 1) | rising`.
                let mut entries = vec![0_u32; blocks.len() * BLOCK];
                for (blk_idx, block) in blocks.iter().enumerate() {
                    if block.epoch == 0 {
                        continue;
                    }
                    let any = block.off[0]
                        | block.off[1]
                        | block.off[2]
                        | block.off[3]
                        | block.off[4]
                        | block.off[5]
                        | block.off[6]
                        | block.off[7];
                    let mut mask = any;
                    let base = blk_idx * BLOCK;
                    while mask != 0 {
                        let bit = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        let mut off = 0_u32;
                        for (p, &plane) in block.off.iter().enumerate() {
                            off |= u32::from((plane >> bit) & 1 != 0) << p;
                        }
                        let f = block.epoch + off - 1;
                        let rising = u32::from((block.rising >> bit) & 1 != 0);
                        entries[base + bit] = (f << 1) | rising;
                    }
                }
                self.storage = BandStorage::Wide {
                    words_per_row: words,
                    entries,
                };
            }
            BandStorage::Wide { .. } => {}
        }
    }

    /// Takes the transitions `rise` and `fall` of a whole band, whose rows
    /// start at a word each.
    pub(crate) fn take_rows(
        &mut self,
        grid: Grid,
        band: usize,
        [rise, fall]: [&[u64]; 2],
        frame: MapFrame,
    ) -> Started {
        let words = grid.words_per_row();
        let mut started = Started::default();
        for (index, (&rise, &fall)) in rise.iter().zip(fall).enumerate() {
            if rise | fall != 0 {
                let place = [band, index / words, index % words];
                self.take_word(grid, place, [rise, fall], frame, &mut started);
            }
        }
        started
    }

    /// Takes the transitions `rise` and `fall` of the rows of band `band` from
    /// `row` on, one bit for each pixel with nothing between the rows.
    pub(crate) fn take_tile(
        &mut self,
        grid: Grid,
        [band, row]: [usize; 2],
        [rise, fall]: [&[u64]; 2],
        frame: MapFrame,
        started: &mut Started,
    ) {
        let rows = (rise.len() * BLOCK / grid.width).min(grid.height - band * BAND_ROWS - row);
        for line in 0..rows {
            for word in 0..grid.words_per_row() {
                let from = line * grid.width + word * BLOCK;
                let len = BLOCK.min(grid.width - word * BLOCK);
                let [rise, fall] = [bits_at(rise, from, len), bits_at(fall, from, len)];
                if rise | fall != 0 {
                    let place = [band, row + line, word];
                    self.take_word(grid, place, [rise, fall], frame, started);
                }
            }
        }
    }

    fn take_word(
        &mut self,
        grid: Grid,
        [band, row, word]: [usize; 3],
        [rise, fall]: [u64; 2],
        frame: MapFrame,
        started: &mut Started,
    ) {
        self.prepare(grid, band, frame);
        let words = grid.words_per_row();
        let first = band * BAND_ROWS;
        let last = (first + BAND_ROWS).min(grid.height) - 1;
        let runs = match &mut self.storage {
            BandStorage::Empty => unreachable!("prepare initializes storage"),
            BandStorage::BitSliced(blocks) => blocks[row * words + word].take(rise, fall, frame),
            BandStorage::Wide {
                words_per_row,
                entries,
            } => {
                let base = (row * *words_per_row + word) * BLOCK;
                let mut changed = rise | fall;
                let mut out = 0_u64;
                while changed != 0 {
                    let bit = changed.trailing_zeros() as usize;
                    let mask = 1_u64 << bit;
                    changed ^= mask;
                    let is_rising = (rise & mask) != 0;
                    let prev = entries[base + bit];
                    let prev_frame = prev >> 1;
                    let prev_rising = (prev & 1) != 0;
                    let continues =
                        prev != 0 && prev_frame >= frame.window_from && prev_rising == is_rising;
                    if !continues {
                        out |= mask;
                    }
                    entries[base + bit] = (frame.number << 1) | u32::from(is_rising);
                }
                out
            }
        };
        if runs == 0 {
            return;
        }
        if started.counts.is_empty() {
            started.first_row = first / grid.cell;
            let rows = last / grid.cell + 1 - started.first_row;
            started.counts = vec![0; rows * grid.columns];
        }
        grid.add(
            &mut started.counts,
            started.first_row,
            first + row,
            word,
            runs,
        );
    }

    /// Takes the transitions of a whole band, one for each pixel.
    pub(crate) fn take_each(
        &mut self,
        grid: Grid,
        band: usize,
        transitions: &[Option<Direction>],
        frame: MapFrame,
    ) -> Started {
        let mut started = Started::default();
        for (row, line) in transitions.chunks(grid.width).enumerate() {
            for (word, pixels) in line.chunks(BLOCK).enumerate() {
                let bits = |direction| {
                    pixels.iter().rev().fold(0_u64, |bits, &transition| {
                        bits << 1 | u64::from(transition == Some(direction))
                    })
                };
                let [rise, fall] = [bits(Direction::Rising), bits(Direction::Falling)];
                if rise | fall != 0 {
                    self.take_word(grid, [band, row, word], [rise, fall], frame, &mut started);
                }
            }
        }
        started
    }
}

/// How many counted transitions the pixels of each cell saw so far.
#[derive(Clone, Debug)]
pub(crate) struct Tally {
    grid: Grid,
    /// One for each band of the frame.
    runs: Vec<BandRuns>,
    counts: Vec<u64>,
    /// The newest frame whose transitions the map has.
    newest: Option<FrameNumber>,
}

impl Tally {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        let grid = Grid::of(width, height);
        Self {
            grid,
            runs: vec![BandRuns::default(); height.div_ceil(BAND_ROWS)],
            counts: vec![0; grid.columns * grid.rows],
            newest: None,
        }
    }

    pub(crate) fn grid(&self) -> Grid {
        self.grid
    }

    /// The runs of each band, for a batch that takes its frames band by band
    /// and hands what it found to [`Self::add`].
    pub(crate) fn runs_mut(&mut self) -> &mut [BandRuns] {
        &mut self.runs
    }

    pub(crate) fn counts(&self) -> &[u64] {
        &self.counts
    }

    /// Lets go of the runs once no frame follows.
    pub(crate) fn release_runs(&mut self) {
        self.runs = Vec::new();
    }

    /// Whether the transitions of the frame `now` are in the map already, for
    /// a stage that also counts the last frame of a batch on its own.
    pub(crate) fn has_taken(&self, now: FrameNumber) -> bool {
        self.newest == Some(now)
    }

    /// Notes that a batch took the frames up to `now` through
    /// [`Self::runs_mut`].
    pub(crate) fn took(&mut self, now: FrameNumber) {
        self.newest = Some(now);
    }

    /// Adds what one band found at a reported frame.
    pub(crate) fn add(&mut self, started: &Started) {
        let from = started.first_row * self.grid.columns;
        for (count, &more) in self.counts[from..].iter_mut().zip(&started.counts) {
            *count += u64::from(more);
        }
    }

    /// Takes the transitions of a frame, one for each pixel, in the bands
    /// `band_any` names, or in all of them.
    pub(crate) fn take_each(
        &mut self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        frame: MapFrame,
        bands: &Bands,
    ) {
        let grid = self.grid;
        let jobs: Vec<_> = self
            .runs
            .iter_mut()
            .zip(bands.of(transitions))
            .enumerate()
            .filter(|(band, _)| band_any.is_none_or(|any| any[*band]))
            .collect();
        let started = bands.run(jobs, |(band, (runs, transitions))| {
            runs.take_each(grid, band, transitions, frame)
        });
        if frame.reported {
            for started in &started {
                self.add(started);
            }
        }
        self.took(frame.number);
    }

    /// Takes the transitions of consecutive frames in packed bands, whose
    /// rows start at a word each.
    pub(crate) fn take_packed(
        &mut self,
        frames: &[(MapFrame, Vec<Option<&PackedBandBits>>)],
        bands: &Bands,
    ) {
        let grid = self.grid;
        let jobs: Vec<_> = self.runs.iter_mut().enumerate().collect();
        let started = bands.run(jobs, |(band, runs)| {
            let mut by_frame = Vec::new();
            for (frame, packed) in frames {
                let Some((rise, fall)) = packed.get(band).copied().flatten() else {
                    continue;
                };
                let started = runs.take_rows(grid, band, [rise, fall], *frame);
                if frame.reported {
                    by_frame.push(started);
                }
            }
            by_frame
        });
        started
            .iter()
            .flatten()
            .for_each(|started| self.add(started));
        if let Some((frame, _)) = frames.last() {
            self.took(frame.number);
        }
    }

    /// Takes the transitions of a frame, given with the index of their pixel.
    pub(crate) fn take_sparse(&mut self, transitions: &[(usize, Direction)], frame: MapFrame) {
        let width = self.grid.width;
        let word_of = |pixel: usize| (pixel / width, pixel % width / BLOCK);
        for together in transitions.chunk_by(|&(one, _), &(next, _)| word_of(one) == word_of(next))
        {
            let (row, word) = word_of(together[0].0);
            let [mut rise, mut fall] = [0; 2];
            for &(pixel, direction) in together {
                let bit = 1 << (pixel % width % BLOCK);
                match direction {
                    Direction::Rising => rise |= bit,
                    Direction::Falling => fall |= bit,
                }
            }
            let mut started = Started::default();
            self.runs[row / BAND_ROWS].take_word(
                self.grid,
                [row / BAND_ROWS, row % BAND_ROWS, word],
                [rise, fall],
                frame,
                &mut started,
            );
            if frame.reported {
                self.add(&started);
            }
        }
        self.took(frame.number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frames before the newest one that a counting window of these tests
    /// covers.
    const WINDOW: FrameNumber = 5;

    fn frame(number: FrameNumber) -> MapFrame {
        MapFrame {
            number,
            window_from: number.saturating_sub(WINDOW),
            reported: true,
        }
    }

    /// The transitions of each pixel over some frames, from a fixed generator.
    /// Some frames are quiet, so that runs also end because of the window.
    fn transitions(pixels: usize) -> Vec<Vec<Option<Direction>>> {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        (0..60)
            .map(|number| {
                (0..pixels)
                    .map(|_| {
                        state ^= state << 13;
                        state ^= state >> 7;
                        state ^= state << 17;
                        match (number / 8 % 3, state % 7) {
                            (0, 0 | 1) | (1, 0) => Some(Direction::Rising),
                            (0, 2) | (1, 1) => Some(Direction::Falling),
                            _ => None,
                        }
                    })
                    .collect()
            })
            .collect()
    }

    /// The runs that start in each cell, found pixel by pixel.
    fn one_by_one(grid: Grid, frames: &[Vec<Option<Direction>>]) -> Vec<u64> {
        let mut counts = vec![0; grid.columns * grid.rows];
        for pixel in 0..grid.width * grid.height {
            let mut last: Option<(FrameNumber, Direction)> = None;
            for (number, transitions) in (1_u32..).zip(frames) {
                let Some(direction) = transitions[pixel] else {
                    continue;
                };
                let goes_on = last.is_some_and(|(at, before)| {
                    before == direction && at >= frame(number).window_from
                });
                if !goes_on {
                    let (row, column) = (pixel / grid.width, pixel % grid.width);
                    counts[row / grid.cell * grid.columns + column / grid.cell] += 1;
                }
                last = Some((number, direction));
            }
        }
        counts
    }

    fn bits(transitions: &[Option<Direction>], direction: Direction) -> Vec<u64> {
        transitions
            .chunks(BLOCK)
            .map(|pixels| {
                pixels.iter().enumerate().fold(0, |bits, (bit, &found)| {
                    bits | u64::from(found == Some(direction)) << bit
                })
            })
            .collect()
    }

    fn packed_bands(width: usize, transitions: &[Option<Direction>]) -> Vec<PackedBandBits> {
        let rows = |band: &[Option<Direction>], direction| {
            band.chunks(width)
                .flat_map(|row| bits(row, direction))
                .collect()
        };
        transitions
            .chunks(width * BAND_ROWS)
            .map(|band| {
                (
                    rows(band, Direction::Rising),
                    rows(band, Direction::Falling),
                )
            })
            .collect()
    }

    #[test]
    fn a_grid_has_32_square_cells_along_the_longer_side() {
        let sizes = [(1920, 1080), (1080, 1920), (720, 576), (128, 24), (4, 4)];
        let grids = sizes.map(|(width, height)| {
            let grid = Grid::of(width, height);
            [grid.cell, grid.columns, grid.rows]
        });
        let expected = [
            [60, 32, 18],
            [60, 18, 32],
            [23, 32, 26],
            [4, 32, 6],
            [1, 4, 4],
        ];
        assert_eq!(grids, expected);
    }

    #[test]
    fn every_form_of_the_transitions_counts_the_starts_of_the_runs() {
        for (width, height) in [(150, 40), (128, 33)] {
            let frames = transitions(width * height);
            let grid = Grid::of(width, height);
            let expected = one_by_one(grid, &frames);
            assert!(expected.iter().all(|&count| count > 0));
            let bands = Bands::new(width);
            let mut maps = [(); 4].map(|()| Tally::new(width, height));
            for (number, transitions) in (1..).zip(&frames) {
                let [each, packed, tiles, sparse] = &mut maps;
                each.take_each(transitions, None, frame(number), &bands);
                let rows = packed_bands(width, transitions);
                let rows = rows.iter().map(Some).collect();
                packed.take_packed(&[(frame(number), rows)], &bands);
                for (band, pixels) in transitions.chunks(width * BAND_ROWS).enumerate() {
                    // Whole words of the 128 pixel frame also come two rows at
                    // a time.
                    let step = if width == 128 { 2 } else { BAND_ROWS };
                    let mut started = Started::default();
                    for (tile, pixels) in pixels.chunks(width * step).enumerate() {
                        tiles.runs_mut()[band].take_tile(
                            grid,
                            [band, tile * step],
                            [
                                &bits(pixels, Direction::Rising),
                                &bits(pixels, Direction::Falling),
                            ],
                            frame(number),
                            &mut started,
                        );
                    }
                    tiles.add(&started);
                }
                let events: Vec<_> = transitions
                    .iter()
                    .enumerate()
                    .filter_map(|(pixel, &found)| Some((pixel, found?)))
                    .collect();
                sparse.take_sparse(&events, frame(number));
            }
            for map in &maps {
                assert_eq!(map.counts(), expected);
            }
        }
    }

    #[test]
    fn a_frame_that_is_not_reported_starts_a_run_but_is_not_counted() {
        let rising = vec![Some(Direction::Rising); 16];
        let bands = Bands::new(4);
        let mut map = Tally::new(4, 4);
        let unreported = MapFrame {
            reported: false,
            ..frame(1)
        };
        map.take_each(&rising, None, unreported, &bands);
        map.take_each(&rising, None, frame(2), &bands);
        assert_eq!(map.counts(), [0; 16]);
        let falling = vec![Some(Direction::Falling); 16];
        map.take_each(&falling, None, frame(3), &bands);
        assert_eq!(map.counts(), [1; 16]);
    }

    fn one_by_one_with_window(
        grid: Grid,
        frames: &[Vec<Option<Direction>>],
        window: FrameNumber,
    ) -> Vec<u64> {
        let mut counts = vec![0; grid.columns * grid.rows];
        for pixel in 0..grid.width * grid.height {
            let mut last: Option<(FrameNumber, Direction)> = None;
            for (number, transitions) in (1_u32..).zip(frames) {
                let Some(direction) = transitions[pixel] else {
                    continue;
                };
                let window_from = number.saturating_sub(window);
                let goes_on =
                    last.is_some_and(|(at, before)| before == direction && at >= window_from);
                if !goes_on {
                    let (row, column) = (pixel / grid.width, pixel % grid.width);
                    counts[row / grid.cell * grid.columns + column / grid.cell] += 1;
                }
                last = Some((number, direction));
            }
        }
        counts
    }

    fn run_tiled_batches(
        grid: Grid,
        width: usize,
        height: usize,
        frames: &[Vec<Option<Direction>>],
        window: u32,
    ) -> Tally {
        let mut tally = Tally::new(width, height);
        for (batch_idx, batch) in frames.chunks(16).enumerate() {
            let base_num = u32::try_from(batch_idx * 16 + 1).unwrap();
            let num_bands = height.div_ceil(BAND_ROWS);
            for band in 0..num_bands {
                let band_rows = BAND_ROWS.min(height - band * BAND_ROWS);
                for row_off in (0..band_rows).step_by(2) {
                    let tile_rows = 2.min(band_rows - row_off);
                    for (f_off, transitions) in batch.iter().enumerate() {
                        let number = base_num + u32::try_from(f_off).unwrap();
                        let mf = MapFrame {
                            number,
                            window_from: number.saturating_sub(window),
                            reported: true,
                        };
                        let start_px = (band * BAND_ROWS + row_off) * width;
                        let slice = &transitions[start_px..start_px + tile_rows * width];
                        let mut started = Started::default();
                        tally.runs_mut()[band].take_tile(
                            grid,
                            [band, row_off],
                            [
                                &bits(slice, Direction::Rising),
                                &bits(slice, Direction::Falling),
                            ],
                            mf,
                            &mut started,
                        );
                        tally.add(&started);
                    }
                }
            }
        }
        tally
    }

    #[test]
    fn bitsliced_rebasing_and_wide_promotion_match_pixel_by_pixel() {
        let (width, height) = (128, 33);
        let pixels = width * height;
        let mut state = 0x1234_5678_9ABC_DEF1_u64;
        let frames: Vec<Vec<Option<Direction>>> = (0..620)
            .map(|number| {
                (0..pixels)
                    .map(|_| {
                        state ^= state << 13;
                        state ^= state >> 7;
                        state ^= state << 17;
                        match (number / 20 % 4, state % 19) {
                            (0 | 2, 0) => Some(Direction::Rising),
                            (0 | 1, 1) => Some(Direction::Falling),
                            _ => None,
                        }
                    })
                    .collect()
            })
            .collect();
        let grid = Grid::of(width, height);
        let bands = Bands::new(width);

        // Case 1: 25-frame window over 620 frames forces multiple 8-bit epoch rebases, including
        // tile-outer / frame-inner batches matching `batch_all6`.
        let expected_rebased = one_by_one_with_window(grid, &frames, 25);
        let mut rebased = Tally::new(width, height);
        let mut rebased_packed = Tally::new(width, height);
        for (number, transitions) in (1_u32..).zip(&frames) {
            let mf = MapFrame {
                number,
                window_from: number.saturating_sub(25),
                reported: true,
            };
            rebased.take_each(transitions, None, mf, &bands);
            let rows = packed_bands(width, transitions);
            let rows = rows.iter().map(Some).collect();
            rebased_packed.take_packed(&[(mf, rows)], &bands);
        }
        let rebased_tiled = run_tiled_batches(grid, width, height, &frames, 25);
        assert_eq!(rebased.counts(), expected_rebased);
        assert_eq!(rebased_packed.counts(), expected_rebased);
        assert_eq!(rebased_tiled.counts(), expected_rebased);
        assert!(
            rebased
                .runs
                .iter()
                .all(|b| matches!(b.storage, BandStorage::BitSliced(_)))
        );
        assert!(
            rebased_tiled
                .runs
                .iter()
                .all(|b| matches!(b.storage, BandStorage::BitSliced(_)))
        );

        // Case 2: 300-frame window exceeds 8-bit span (> 254) and promotes losslessly to Wide.
        let expected_wide = one_by_one_with_window(grid, &frames, 300);
        let mut wide = Tally::new(width, height);
        let mut wide_packed = Tally::new(width, height);
        for (number, transitions) in (1..).zip(&frames) {
            let mf = MapFrame {
                number,
                window_from: number.saturating_sub(300),
                reported: true,
            };
            wide.take_each(transitions, None, mf, &bands);
            let rows = packed_bands(width, transitions);
            let rows = rows.iter().map(Some).collect();
            wide_packed.take_packed(&[(mf, rows)], &bands);
        }
        assert_eq!(wide.counts(), expected_wide);
        assert_eq!(wide_packed.counts(), expected_wide);
        assert!(
            wide.runs
                .iter()
                .all(|b| matches!(b.storage, BandStorage::Wide { .. }))
        );
    }

    #[test]
    fn bitsliced_tally_1080p_stays_compact_without_per_block_heap_allocations() {
        assert!(
            core::mem::size_of::<BitSlicedBlock>() <= 80,
            "BitSlicedBlock grew beyond 80 bytes: {}",
            core::mem::size_of::<BitSlicedBlock>()
        );
        let (width, height) = (1920, 1080);
        let mut tally = Tally::new(width, height);
        let words = width.div_ceil(BLOCK);
        let rise = vec![0x5555_5555_5555_5555_u64; words * BAND_ROWS];
        let fall = vec![0xAAAA_AAAA_AAAA_AAAA_u64; words * BAND_ROWS];
        let grid = tally.grid;
        for number in 1_u32..=300 {
            let mf = MapFrame {
                number,
                window_from: number.saturating_sub(25),
                reported: true,
            };
            for (band, runs) in tally.runs_mut().iter_mut().enumerate() {
                let rows = BAND_ROWS.min(height - band * BAND_ROWS);
                let _ = runs.take_rows(
                    grid,
                    band,
                    [&rise[..rows * words], &fall[..rows * words]],
                    mf,
                );
            }
        }
        let total_bytes: usize = tally
            .runs
            .iter()
            .map(|b| match &b.storage {
                BandStorage::BitSliced(blocks) => {
                    blocks.capacity() * core::mem::size_of::<BitSlicedBlock>()
                }
                BandStorage::Empty => 0,
                BandStorage::Wide { .. } => panic!("25 fps 1080p must stay BitSliced"),
            })
            .sum();
        assert!(
            total_bytes <= 3 * 1024 * 1024,
            "1080p flash map Tally exceeded 3 MiB: {total_bytes} bytes"
        );

        // Above 254 fps (> 254 frames per 1 s window), Wide promotion uses one flat u32 per pixel
        // (~7.91 MiB at 1080p) with zero per-block heap vectors.
        let wide_mf = MapFrame {
            number: 301,
            window_from: 1,
            reported: true,
        };
        for (band, runs) in tally.runs_mut().iter_mut().enumerate() {
            let rows = BAND_ROWS.min(height - band * BAND_ROWS);
            let _ = runs.take_rows(
                grid,
                band,
                [&rise[..rows * words], &fall[..rows * words]],
                wide_mf,
            );
        }
        let wide_bytes: usize = tally
            .runs
            .iter()
            .map(|b| match &b.storage {
                BandStorage::Wide { entries, .. } => {
                    entries.capacity() * core::mem::size_of::<u32>()
                }
                _ => panic!(">254-frame window 1080p must promote to Wide"),
            })
            .sum();
        assert!(
            wide_bytes <= 8 * 1024 * 1024,
            "1080p Wide flash map Tally exceeded 8 MiB: {wide_bytes} bytes"
        );
    }
}
