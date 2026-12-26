//! Where in the picture the transitions of a video lie: how many each cell of
//! a grid saw, added up over the frames.
//!
//! A [`Tally`] adds up the runs the count of a stage starts, frame after
//! frame, and keeps nothing for a pixel. So it can't differ from the count. Why:
//! `docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`
//! and `docs/adr/0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md`.

use std::sync::Arc;

use super::clock::FrameNumber;
use super::counting::{BandRing, Counter};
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
}

/// The pixels of a block that lie in one row of the frame and in one column of cells.
#[derive(Clone, Copy, Debug)]
struct Piece {
    /// The row, counted from that of the first pixel of the block.
    row: u32,
    column: u32,
    pixels: u64,
}

/// Which cells the blocks of a band lie in. It is worked out once, because every band is cut into
/// blocks in the same way.
#[derive(Debug)]
pub(crate) struct Places {
    grid: Grid,
    /// The first cell of the row of cells that each row of the frame lies in.
    cells: Vec<usize>,
    /// For each block of a band the row its first pixel lies in, and the first of its `pieces` and
    /// the end of them.
    blocks: Vec<[u32; 3]>,
    pieces: Vec<Piece>,
}

impl Places {
    pub(crate) fn of(grid: Grid) -> Self {
        let mut places = Self {
            grid,
            cells: (0..grid.height)
                .map(|row| row / grid.cell * grid.columns)
                .collect(),
            blocks: Vec::new(),
            pieces: Vec::new(),
        };
        let number = |place: usize| u32::try_from(place).expect("a place in a band");
        // The pieces of the blocks that begin at each column seen so far.
        let mut seen = vec![None; grid.width];
        for block in 0..(BAND_ROWS * grid.width).div_ceil(BLOCK) {
            let (row, column) = (block * BLOCK / grid.width, block * BLOCK % grid.width);
            let [from, end] = *seen[column].get_or_insert_with(|| {
                let from = places.pieces.len();
                places.pieces.extend(Self::pieces_from(grid, column));
                [from, places.pieces.len()]
            });
            places.blocks.push([row, from, end].map(number));
        }
        places
    }

    /// The pieces of a block whose first pixel lies in `column`.
    fn pieces_from(grid: Grid, column: usize) -> impl Iterator<Item = Piece> {
        let mut bit = 0;
        std::iter::from_fn(move || {
            if bit == BLOCK {
                return None;
            }
            let (row, column) = ((column + bit) / grid.width, (column + bit) % grid.width);
            let cell = column / grid.cell;
            // The block, the row or the cell ends first.
            let pixels = (BLOCK - bit).min(grid.width.min((cell + 1) * grid.cell) - column);
            let piece = Piece {
                row: u32::try_from(row).expect("a row of a block"),
                column: u32::try_from(cell).expect("a column of cells"),
                pixels: u64::MAX >> (BLOCK - pixels) << bit,
            };
            bit += pixels;
            Some(piece)
        })
    }
}

/// The runs that start in one band, or in a whole frame, by cell, for one or more maps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Started {
    maps: usize,
    /// The cells of each map in `counts`.
    cells: usize,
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
        &self.counts[map * self.cells..][..self.cells]
    }

    /// Adds the runs that start at `pixels` of block `block` of band `band` to each of `maps`, one
    /// bit for each. The band is the same at each call.
    pub(crate) fn add(
        &mut self,
        places: &Places,
        maps: u32,
        [band, block]: [usize; 2],
        pixels: u64,
    ) {
        let first = band * BAND_ROWS;
        if self.counts.is_empty() {
            let grid = places.grid;
            let last = (first + BAND_ROWS).min(grid.height) - 1;
            self.first_row = first / grid.cell;
            let rows = last / grid.cell + 1 - self.first_row;
            self.cells = rows * grid.columns;
            self.counts = vec![0; self.maps * self.cells];
        }
        let [row, from, end] = places.blocks[block].map(|place| place as usize);
        for piece in &places.pieces[from..end] {
            let here = pixels & piece.pixels;
            if here == 0 {
                continue;
            }
            let count = here.count_ones();
            let cell = places.cells[first + row + piece.row as usize] - places.cells[first]
                + piece.column as usize;
            let mut left = maps;
            while left != 0 {
                self.counts[left.trailing_zeros() as usize * self.cells + cell] += count;
                left &= left - 1;
            }
        }
    }

    /// Adds the runs that start at frame `now` in one band, or in a tile of it whose first block
    /// is `first`, for counts that share runs. `parent` has them for its own map, if it has one,
    /// and for each of `children` where that one has not left it. So a shared block is read once.
    pub(crate) fn add_shared(
        &mut self,
        places: &Places,
        [band, first]: [usize; 2],
        (map, parent): (Option<usize>, &BandRing<'_>),
        children: &[Option<Child<'_, '_>>],
        now: FrameNumber,
    ) {
        let own = map.map_or(0, |map| 1 << map);
        parent.for_each_started(now, |block, pixels| {
            let block = first + block;
            let sharing = children.iter().flatten();
            let sharing = sharing.filter(|child| !child.has_left(block));
            let maps = sharing.fold(own, |maps, child| maps | 1 << child.map);
            self.add(places, maps, [band, block], pixels);
        });
        for child in children.iter().flatten() {
            if child.left.iter().all(|&blocks| blocks == 0) {
                continue;
            }
            child.ring.for_each_started(now, |block, pixels| {
                let block = first + block;
                if child.has_left(block) {
                    self.add(places, 1 << child.map, [band, block], pixels);
                }
            });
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

/// A count that shares the runs of its parent, and its map.
#[derive(Clone, Copy)]
pub(crate) struct Child<'a, 'b> {
    pub(crate) map: usize,
    pub(crate) ring: &'a BandRing<'b>,
    /// The blocks of the band in which it has runs of its own, one bit each.
    pub(crate) left: &'a [u64],
}

impl Child<'_, '_> {
    fn has_left(&self, block: usize) -> bool {
        self.left[block / BLOCK] >> (block % BLOCK) & 1 != 0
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
        let from = started.first_row * self.grid().columns;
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
        self.add_bands(jobs, bands, |started, places, band, ring| {
            ring.for_each_started(now, |block, pixels| {
                started.add(places, 1, [band, block], pixels);
            });
        });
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
        self.add_bands(
            jobs,
            bands,
            |started, places, band, ((twin, parent), left)| {
                let child = Child {
                    map: 0,
                    ring: twin,
                    left,
                };
                started.add_shared(places, [band, 0], (None, parent), &[Some(child)], now);
            },
        );
    }

    /// Adds what `find` adds for each of the bands of `jobs`, whose number comes first.
    fn add_bands<T: Send>(
        &mut self,
        jobs: Vec<(usize, T)>,
        bands: &Bands,
        find: impl Fn(&mut Started, &Places, usize, &T) + Sync,
    ) {
        let places = &*self.places;
        let started = bands.run(jobs, |(band, job)| {
            let mut started = Started::of_maps(1);
            find(&mut started, places, band, &job);
            started
        });
        for started in &started {
            self.add(started, 0);
        }
    }
}

#[cfg(test)]
mod tests;
