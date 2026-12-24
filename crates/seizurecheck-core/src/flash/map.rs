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

/// The last transitions of 64 pixels of one row.
#[derive(Clone, Debug, Default)]
struct Block {
    /// The pixels whose last transition brightens.
    rising: u64,
    /// The pixels that changed at the newest frame with a transition here.
    newest: u64,
    newest_at: FrameNumber,
    /// The pixels whose last transition is older, by its frame. A pixel is in
    /// one entry at most.
    older: Vec<(FrameNumber, u64)>,
}

impl Block {
    /// Takes the transitions of the frame `now` and gives the pixels in which
    /// one starts a run: its direction is not that of the pixel's last
    /// transition, or that one lies before `window_from`.
    fn take(&mut self, rise: u64, fall: u64, frame: MapFrame) -> u64 {
        let MapFrame {
            number: now,
            window_from,
            ..
        } = frame;
        let changed = rise | fall;
        if self.newest_at < window_from {
            self.newest = 0;
        }
        let mut recent = self.newest;
        self.older.retain_mut(|(at, pixels)| {
            if *at < window_from {
                return false;
            }
            recent |= *pixels;
            *pixels &= !changed;
            *pixels != 0
        });
        let continues = recent & ((rise & self.rising) | (fall & !self.rising));
        if self.newest_at == now {
            self.newest |= changed;
        } else {
            let kept = self.newest & !changed;
            if kept != 0 {
                self.older.push((self.newest_at, kept));
            }
            self.newest = changed;
            self.newest_at = now;
        }
        self.rising = (self.rising | rise) & !fall;
        changed & !continues
    }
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
    /// One for each word of each row, or none before the first transition.
    blocks: Vec<Block>,
}

impl BandRuns {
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
        let words = grid.words_per_row();
        let first = band * BAND_ROWS;
        let last = (first + BAND_ROWS).min(grid.height) - 1;
        if self.blocks.is_empty() {
            self.blocks
                .resize_with(words * (last + 1 - first), Block::default);
        }
        let runs = self.blocks[row * words + word].take(rise, fall, frame);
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
            for (number, transitions) in (1..).zip(frames) {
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
}
