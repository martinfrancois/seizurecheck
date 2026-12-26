//! Where in the picture the transitions of a video lie: how many each cell of
//! a grid saw, added up over the frames.
//!
//! A [`Tally`] adds up the runs the count of a stage starts, frame after
//! frame, and keeps nothing for a pixel. So it can't differ from the count. Why:
//! `docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`
//! and `docs/adr/0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md`.

use super::clock::FrameNumber;
use super::counting::Counter;
use crate::bands::{BAND_ROWS, Bands};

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

    /// Adds the pixels `started` of block `block` of band `band` to the cells of
    /// `counts`, whose first row of cells is `first_row`.
    fn add(self, counts: &mut [u32], first_row: usize, [band, block]: [usize; 2], started: u64) {
        let first = band * BAND_ROWS * self.width + block * BLOCK;
        let mut left = started;
        while left != 0 {
            let bit = left.trailing_zeros() as usize;
            let (row, column) = ((first + bit) / self.width, (first + bit) % self.width);
            let cell = column / self.cell;
            // The bits of the block that lie before the next cell or the next row.
            let end = bit + self.width.min((cell + 1) * self.cell) - column;
            let here = if end >= BLOCK {
                left
            } else {
                left & ((1 << end) - 1)
            };
            counts[(row / self.cell - first_row) * self.columns + cell] += here.count_ones();
            left ^= here;
        }
    }
}

/// The runs that start in one band, or in a whole frame, by cell, for one or more maps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Started {
    maps: usize,
    /// The first row of cells of each map in `counts`.
    first_row: usize,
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
        let cells = self.counts.len() / self.maps.max(1);
        &self.counts[map * cells..][..cells]
    }

    /// Adds the runs of map `map` that start at `pixels` of block `block` of band `band`.
    /// The band is the same at each call.
    pub(crate) fn add(&mut self, grid: Grid, [map, band, block]: [usize; 3], pixels: u64) {
        if self.counts.is_empty() {
            let first = band * BAND_ROWS;
            let last = (first + BAND_ROWS).min(grid.height) - 1;
            self.first_row = first / grid.cell;
            let rows = last / grid.cell + 1 - self.first_row;
            self.counts = vec![0; self.maps * rows * grid.columns];
        }
        let cells = self.counts.len() / self.maps;
        let counts = &mut self.counts[map * cells..][..cells];
        grid.add(counts, self.first_row, [band, block], pixels);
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
                first_row: 0,
                counts: vec![0; band.maps * cells],
            };
        }
        for (map, counts) in self.counts.chunks_mut(cells).enumerate() {
            let from = band.first_row * grid.columns;
            for (count, &more) in counts[from..].iter_mut().zip(band.of_map(map)) {
                *count += more;
            }
        }
    }
}

/// How many counted transitions the pixels of each cell saw so far.
#[derive(Clone, Debug)]
pub(crate) struct Tally {
    grid: Grid,
    counts: Vec<u64>,
    /// The newest frame whose transitions the map has.
    newest: Option<FrameNumber>,
}

impl Tally {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        let grid = Grid::of(width, height);
        Self {
            grid,
            counts: vec![0; grid.columns * grid.rows],
            newest: None,
        }
    }

    pub(crate) fn grid(&self) -> Grid {
        self.grid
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
        let from = started.first_row * self.grid.columns;
        for (count, &more) in self.counts[from..].iter_mut().zip(started.of_map(map)) {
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
        let grid = self.grid;
        let started = bands.run(jobs, |(band, job)| {
            let mut started = Started::of_maps(1);
            find(&job, &mut |block, pixels| {
                started.add(grid, [0, band, block], pixels);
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
