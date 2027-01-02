//! Where in the picture the transitions of a video lie: how many each cell of
//! a grid saw, added up over the frames.
//!
//! A [`Tally`] adds up the runs the count of a stage starts, frame after
//! frame, and keeps nothing for a pixel. So it can't differ from the count. Why:
//! `docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`
//! and `docs/adr/0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md`.

use std::sync::Arc;

use super::clock::FrameNumber;
use super::counting::Counter;
use crate::bands::{BAND_ROWS, Bands};

mod batch;

pub(crate) use batch::{RunStarts, Waiting};

/// The most cells along the longer side of a frame.
const MOST_CELLS: usize = 32;

/// The pixels of a block, one bit each.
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

    /// Adds the pieces of a block whose first pixel lies in `column` to `pieces`.
    fn cut(self, column: usize, pieces: &mut Vec<Piece>) {
        let mut bit = 0;
        while bit < BLOCK {
            let (row, column) = ((column + bit) / self.width, (column + bit) % self.width);
            let cell = column / self.cell;
            // The block, the row or the cell ends first.
            let end = self.width.min((cell + 1) * self.cell);
            let pixels = (end - column).min(BLOCK - bit);
            pieces.push(Piece {
                row,
                column: cell,
                pixels: u64::MAX >> (BLOCK - pixels) << bit,
            });
            bit += pixels;
        }
    }
}

/// The pixels of a block that lie in one row of the frame and in one column of cells.
#[derive(Clone, Copy, Debug)]
struct Piece {
    /// The row, counted from that of the first pixel of the block.
    row: usize,
    /// The column of cells.
    column: usize,
    pixels: u64,
}

/// Which cells the blocks of a band lie in. Every band is cut into blocks in the same way, so this
/// is worked out once for a [`Tally`], and [`Started::add`], which runs for each block with a run
/// that starts, divides nothing.
#[derive(Debug)]
pub(crate) struct Places {
    grid: Grid,
    /// The first cell of the row of cells that each row of the frame lies in.
    first_cells: Vec<usize>,
    /// For each block of a band the row of its first pixel, and where its `pieces` begin and end.
    blocks: Vec<[usize; 3]>,
    /// The pieces of blocks that begin in the same column are the same, so they are here once.
    pieces: Vec<Piece>,
}

impl Places {
    pub(crate) fn of(grid: Grid) -> Self {
        let mut pieces = Vec::new();
        let mut of_column = vec![None; grid.width];
        let blocks = (0..(BAND_ROWS * grid.width).div_ceil(BLOCK))
            .map(|block| {
                let (row, column) = (block * BLOCK / grid.width, block * BLOCK % grid.width);
                let [from, to] = *of_column[column].get_or_insert_with(|| {
                    let from = pieces.len();
                    grid.cut(column, &mut pieces);
                    [from, pieces.len()]
                });
                [row, from, to]
            })
            .collect();
        Self {
            grid,
            first_cells: (0..grid.height)
                .map(|row| row / grid.cell * grid.columns)
                .collect(),
            blocks,
            pieces,
        }
    }
}

/// The runs that start in one band, or in a whole frame, by cell, for one or more maps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Started {
    maps: usize,
    /// How many cells of each map are in `counts`.
    cells: usize,
    /// The first cell of each map in `counts`.
    first_cell: usize,
    /// Whole rows of cells, map after map, or nothing where no run starts.
    counts: Vec<u32>,
}

impl Started {
    pub(crate) fn of_maps(maps: usize) -> Self {
        Self {
            maps,
            ..Self::default()
        }
    }

    /// Whole rows of cells of map `map`.
    fn of_map(&self, map: usize) -> &[u32] {
        &self.counts[map * self.cells..][..self.cells]
    }

    /// Makes the counts of band `band` where there are none yet, and gives their first cell.
    #[inline]
    fn make_room(&mut self, places: &Places, band: usize) -> usize {
        if self.counts.is_empty() {
            let first = band * BAND_ROWS;
            let last = (first + BAND_ROWS).min(places.grid.height) - 1;
            self.first_cell = places.first_cells[first];
            self.cells = places.first_cells[last] + places.grid.columns - self.first_cell;
            self.counts = vec![0; self.maps * self.cells];
        }
        self.first_cell
    }

    /// Adds the runs of map `map` that start at `pixels` of block `block` of band `band`.
    /// The band is the same at each call.
    pub(crate) fn add(&mut self, places: &Places, [map, band, block]: [usize; 3], pixels: u64) {
        let first = band * BAND_ROWS;
        self.make_room(places, band);
        let counts = &mut self.counts[map * self.cells..][..self.cells];
        let [row, from, to] = places.blocks[block];
        for piece in &places.pieces[from..to] {
            let here = pixels & piece.pixels;
            // The last block of a band can reach past the band, but no pixel there starts a run.
            if here != 0 {
                let cells = places.first_cells[first + row + piece.row] - self.first_cell;
                counts[cells + piece.column] += here.count_ones();
            }
        }
    }

    /// Adds the runs of one band to those of the whole frame. The bands are joined on the worker
    /// threads, so that the thread that commits the frames has one list to add and to free.
    pub(crate) fn join(&mut self, grid: Grid, band: &Self) {
        if band.counts.is_empty() {
            return;
        }
        let cells = grid.columns * grid.rows;
        if self.counts.is_empty() {
            *self = Self {
                maps: band.maps,
                cells,
                first_cell: 0,
                counts: vec![0; band.maps * cells],
            };
        }
        for (map, counts) in self.counts.chunks_mut(cells).enumerate() {
            for (count, &more) in counts[band.first_cell..].iter_mut().zip(band.of_map(map)) {
                *count += more;
            }
        }
    }
}

/// How many counted transitions the pixels of each cell saw so far.
#[derive(Clone, Debug)]
pub(crate) struct Tally {
    places: Arc<Places>,
    counts: Vec<u64>,
    /// The newest frame whose transitions the map has.
    newest: Option<FrameNumber>,
}

impl Tally {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        let grid = Grid::of(width, height);
        Self {
            places: Arc::new(Places::of(grid)),
            counts: vec![0; grid.columns * grid.rows],
            newest: None,
        }
    }

    pub(crate) fn grid(&self) -> Grid {
        self.places.grid
    }

    /// For a batch, which adds up what starts while it also borrows the stage of the map.
    pub(crate) fn places(&self) -> Arc<Places> {
        Arc::clone(&self.places)
    }

    pub(crate) fn counts(&self) -> &[u64] {
        &self.counts
    }

    /// Whether the transitions of the frame `now` are in the map already, for
    /// a stage that also counts the last frame of a batch on its own.
    pub(crate) fn has_taken(&self, now: FrameNumber) -> bool {
        self.newest == Some(now)
    }

    /// Notes that a batch handed what the frames up to `now` started to
    /// [`Self::add`].
    pub(crate) fn took(&mut self, now: FrameNumber) {
        self.newest = Some(now);
    }

    /// Adds what one band or a whole frame found for map `map` at a reported frame.
    pub(crate) fn add(&mut self, started: &Started, map: usize) {
        for (count, &more) in self.counts[started.first_cell..]
            .iter_mut()
            .zip(started.of_map(map))
        {
            *count += u64::from(more);
        }
    }

    /// Adds the runs that start at frame `now`, the last one `counter` recorded.
    /// The runs of the frames before a time range go on into it, but only its
    /// own transitions are `reported`.
    pub(crate) fn take(
        &mut self,
        counter: &mut Counter,
        now: FrameNumber,
        reported: bool,
        bands: &Bands,
    ) {
        self.took(now);
        if !reported {
            return;
        }
        let rings = counter.band_rings_raw(bands).into_iter().enumerate();
        let jobs = rings.filter(|(_, ring)| ring.has_started(now)).collect();
        self.add_bands(jobs, bands, |ring, each| ring.for_each_started(now, each));
    }

    /// The same for a `twin` with a parent. The runs of a block are in the parent until the bit
    /// of the block in `detached`, which has the blocks of each band, is set.
    pub(crate) fn take_twin(
        &mut self,
        twin: &mut Counter,
        (parent, detached): (&mut Counter, &[Vec<u64>]),
        now: FrameNumber,
        reported: bool,
        bands: &Bands,
    ) {
        self.took(now);
        if !reported {
            return;
        }
        let twins = twin.band_rings_raw(bands).into_iter();
        let pairs = twins.zip(parent.band_rings_raw(bands)).zip(detached);
        let jobs = pairs
            .enumerate()
            .filter(|(_, ((twin, parent), _))| twin.has_started(now) || parent.has_started(now))
            .collect();
        self.add_bands(jobs, bands, |((twin, parent), detached), each| {
            twin.for_each_started_of_twin((parent, detached.as_slice(), 0), now, each);
        });
    }

    /// Adds the runs that `find` names in each of the bands of `jobs`, whose number comes first.
    fn add_bands<T: Send>(
        &mut self,
        jobs: Vec<(usize, T)>,
        bands: &Bands,
        find: impl Fn(&T, &mut dyn FnMut(usize, u64)) + Sync,
    ) {
        let places = &*self.places;
        let started = bands.run(jobs, |(band, job)| {
            let mut started = Started::of_maps(1);
            find(&job, &mut |block, pixels| {
                started.add(places, [0, band, block], pixels);
            });
            started
        });
        for started in &started {
            self.add(started, 0);
        }
    }
}

#[cfg(test)]
mod tests;
