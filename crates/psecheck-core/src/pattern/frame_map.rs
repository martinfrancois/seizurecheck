//! The frame map: the four scan directions combined per pixel, then tested per tile.
//!
//! `docs/architecture/pattern-model.md`, section "Frame map", is the design. A pixel's values
//! depend on its own samples, and a tile's tests on its own pixels and their neighbours across
//! the stripes, so the map of a frame depends on that frame alone.

use super::band::{CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use super::scan::{Chains, DIRECTIONS, Direction, LEAST_PAIRS};
use crate::bands::Bands;

/// Stripes continue on the neighbouring parallel line and noise does not: a tile is coherent
/// when this share of its pixels with a strong chain or more has a neighbour across the stripe
/// with a strong chain of the same polarity in the same direction. 7/10 is the lowest tenth that
/// keeps every negative test of the pattern prototype passing (steps 2 and 3), see
/// `docs/adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md`.
const COHERENCE_SHARE: (u64, u64) = (7, 10);

/// A tile is two-directional, a checkerboard, when this share of its pixels with a strong chain
/// has chains of close period along rows and columns, and the same share along both diagonals,
/// see `docs/adr/0097-checkerboards-are-not-counted.md`.
const CHECKERBOARD_SHARE: (u64, u64) = (1, 2);

/// Two periods of crossing directions are close when they differ by at most one pixel, in
/// 1/16 pixel, or by at most this share of the longer one.
const CHECKERBOARD_PERIOD_TOLERANCE: (u32, u32) = (1, 4);

/// What the frame map holds for one pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MapPixel {
    /// The largest pair count of any direction through the pixel when it is a pattern pixel,
    /// else 0.
    pub(crate) pairs: u8,
    /// Bits 0 and 1: the primary direction. Bit 2: the pixel's stripe is light in it. Bit 3:
    /// its chain is even.
    flags: u8,
    /// The distance to the first sample of the pixel's stripe in the primary direction.
    pub(crate) to_start: u8,
    /// The distance to the last sample of that stripe.
    pub(crate) to_end: u8,
    /// The primary direction's mean period in 1/16 pixel.
    pub(crate) period: u16,
}

const DIRECTION_BITS: u8 = 0b11;
const LIGHT: u8 = 0b100;
const EVEN: u8 = 0b1000;

impl MapPixel {
    /// The direction with the shortest period among those with a strong chain.
    pub(crate) fn primary(self) -> usize {
        usize::from(self.flags & DIRECTION_BITS)
    }

    /// Whether the pixel's stripe is light in the primary direction.
    pub(crate) fn light(self) -> bool {
        self.flags & LIGHT != 0
    }

    /// Whether the primary direction's chain is even.
    pub(crate) fn even(self) -> bool {
        self.flags & EVEN != 0
    }

    /// A pattern pixel of `pairs` pairs along rows, on a dark stripe one pixel wide.
    #[cfg(test)]
    pub(crate) fn with_pairs(pairs: u8) -> Self {
        Self {
            pairs,
            ..Self::default()
        }
    }

    /// The width of the pixel's stripe in the primary direction, less one.
    pub(crate) fn stripe_width(self) -> u32 {
        u32::from(self.to_start) + u32::from(self.to_end)
    }
}

/// The square tiles of a frame, from the top left corner. The tiles of the last row and column
/// can be cut by the frame's edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tiles {
    pub(crate) side: usize,
    pub(crate) columns: usize,
    pub(crate) rows: usize,
}

impl Tiles {
    pub(crate) fn new(side: u32, width: usize, height: usize) -> Self {
        let side = usize::try_from(side).expect("a tile side fits in usize");
        Self {
            side,
            columns: width.div_ceil(side),
            rows: height.div_ceil(side),
        }
    }

    /// How many tiles the frame has.
    pub(crate) fn count(self) -> usize {
        self.columns * self.rows
    }

    /// The tile that holds the pixel at `column` and `row`.
    pub(crate) fn of(self, column: usize, row: usize) -> usize {
        (row / self.side) * self.columns + column / self.side
    }
}

/// The pixels of a frame that the coherence or the checkerboard test dropped although their
/// period lies in the band.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Dropped {
    /// In tiles that fail the coherence test or are two-directional.
    pub(crate) either: u64,
    /// In tiles that fail the coherence test.
    pub(crate) incoherent: u64,
    /// In two-directional tiles.
    pub(crate) two_directional: u64,
}

/// The counts of one tile behind its two tests.
#[derive(Clone, Copy, Debug, Default)]
struct TileTests {
    /// Pixels with a strong chain in some direction.
    strong: u64,
    /// Of those, the pixels whose neighbour across the stripe agrees.
    agreeing: u64,
    /// Of those, the pixels with close chains along rows and columns.
    rows_and_columns: u64,
    /// Of those, the pixels with close chains along both diagonals.
    diagonals: u64,
    /// Of those, the pixels whose period lies in the band.
    fine: u64,
}

/// The tile tests of the rows of tiles that one band of rows reaches.
struct BandTests {
    /// The index of the band's first tile.
    first: usize,
    tests: Vec<TileTests>,
}

impl BandTests {
    /// No counts yet for the band of `rows` rows from row `first_row`.
    fn new(tiles: Tiles, first_row: usize, rows: usize) -> Self {
        let first_tile_row = first_row / tiles.side;
        let last_tile_row = (first_row + rows - 1) / tiles.side;
        Self {
            first: first_tile_row * tiles.columns,
            tests: vec![TileTests::default(); (last_tile_row - first_tile_row + 1) * tiles.columns],
        }
    }

    /// The counts of the tile that holds the pixel at `column` and `row`.
    fn of(&mut self, tiles: Tiles, column: usize, row: usize) -> &mut TileTests {
        &mut self.tests[tiles.of(column, row) - self.first]
    }
}

impl TileTests {
    /// Adds the counts of `other` to these.
    fn add(&mut self, other: Self) {
        self.strong += other.strong;
        self.agreeing += other.agreeing;
        self.rows_and_columns += other.rows_and_columns;
        self.diagonals += other.diagonals;
        self.fine += other.fine;
    }
}

/// The parameters of a frame map.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MapRule {
    /// The pairs a chain needs to be strong: the fewest a rule set counts.
    pub(crate) strong_pairs: u8,
    /// The shortest period of the band, in 1/256 pixel.
    pub(crate) finest: u64,
    /// Whether two-directional tiles are dropped.
    pub(crate) checkerboards_exempt: bool,
}

/// Whether two periods of crossing directions are close.
fn close(a: u16, b: u16) -> bool {
    let (a, b) = (u32::from(a), u32::from(b));
    let difference = a.abs_diff(b);
    let (numerator, denominator) = CHECKERBOARD_PERIOD_TOLERANCE;
    difference <= CHAIN_PERIOD_UNITS || denominator * difference <= numerator * a.max(b)
}

/// The neighbour across the stripes of a direction, as `(columns, rows)`: the next row for rows,
/// the next column for columns, and for a diagonal the nearest pixel straight across it, two
/// lines over.
fn across(direction: Direction) -> (isize, isize) {
    match direction {
        Direction::Rows => (0, 1),
        Direction::Columns => (1, 0),
        Direction::DownRight => (1, -1),
        Direction::DownLeft => (1, 1),
    }
}

/// Builds the frame map of a frame from the chains of its four directions, and returns what the
/// two tile tests dropped.
///
/// The pixels go to the threads of `bands` band by band. Each band counts the tile tests of its
/// own pixels, and the counts add up in the order of the bands, so the result is the same on any
/// number of threads.
pub(crate) fn build(
    chains: &Chains,
    tiles: Tiles,
    rule: MapRule,
    bands: &Bands,
    out: &mut [MapPixel],
) -> Dropped {
    let width = bands.width();
    let height = out.len() / width;
    let of_bands = bands.map(out, |first, of_band| {
        let first_row = first / width;
        let mut tests = BandTests::new(tiles, first_row, of_band.len() / width);
        for (row, of_row) in (first_row..).zip(of_band.chunks_exact_mut(width)) {
            for (column, map) in of_row.iter_mut().enumerate() {
                *map = map_pixel(
                    chains,
                    width,
                    height,
                    (column, row),
                    tiles,
                    rule,
                    &mut tests,
                );
            }
        }
        tests
    });
    let mut tests = vec![TileTests::default(); tiles.count()];
    for of_band in of_bands {
        for (sum, of_band) in tests[of_band.first..].iter_mut().zip(of_band.tests) {
            sum.add(of_band);
        }
    }
    let kept: Vec<(bool, bool)> = tests
        .iter()
        .map(|tile| {
            let (numerator, denominator) = COHERENCE_SHARE;
            let coherent = denominator * tile.agreeing >= numerator * tile.strong;
            let (numerator, denominator) = CHECKERBOARD_SHARE;
            let two_directional = rule.checkerboards_exempt
                && denominator * tile.rows_and_columns >= numerator * tile.strong
                && denominator * tile.diagonals >= numerator * tile.strong;
            (coherent, two_directional)
        })
        .collect();
    let mut dropped = Dropped::default();
    for (tile, &(coherent, two_directional)) in tests.iter().zip(&kept) {
        if !coherent || two_directional {
            dropped.either += tile.fine;
        }
        if !coherent {
            dropped.incoherent += tile.fine;
        }
        if two_directional {
            dropped.two_directional += tile.fine;
        }
    }
    bands.map(out, |first, of_band| {
        let first_row = first / width;
        for (row, of_row) in (first_row..).zip(of_band.chunks_exact_mut(width)) {
            for (column, map) in of_row.iter_mut().enumerate() {
                let (coherent, two_directional) = kept[tiles.of(column, row)];
                if !coherent || two_directional {
                    map.pairs = 0;
                }
            }
        }
    });
    dropped
}

/// The map pixel at `(column, row)` from the chains of its four directions, with its share of
/// the tile tests added to `tests`.
#[inline]
fn map_pixel(
    chains: &Chains,
    width: usize,
    height: usize,
    (column, row): (usize, usize),
    tiles: Tiles,
    rule: MapRule,
    tests: &mut BandTests,
) -> MapPixel {
    let samples = DIRECTIONS.map(|direction| chains.at(direction, column, row));
    let strong = samples.map(|sample| sample.pairs >= rule.strong_pairs);
    // The direction with the shortest period among the strong ones, the first on a tie.
    let Some(primary) = DIRECTIONS
        .into_iter()
        .filter(|direction| strong[direction.index()])
        .min_by_key(|direction| samples[direction.index()].period)
    else {
        return MapPixel::default();
    };
    let chain = samples[primary.index()];
    let fine = (PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) * (u64::from(chain.period) + 1)
        > rule.finest;
    let mut flags = u8::try_from(primary.index()).expect("four directions");
    if chain.light() {
        flags |= LIGHT;
    }
    if chain.even() {
        flags |= EVEN;
    }
    let map = MapPixel {
        pairs: if fine {
            samples.iter().map(|sample| sample.pairs).max().unwrap_or(0)
        } else {
            0
        },
        flags,
        to_start: chain.to_start,
        to_end: chain.to_end,
        period: chain.period,
    };
    let tile = tests.of(tiles, column, row);
    tile.strong += 1;
    tile.fine += u64::from(fine);
    let (dx, dy) = across(primary);
    let neighbour = column
        .checked_add_signed(dx)
        .filter(|&column| column < width)
        .zip(row.checked_add_signed(dy).filter(|&row| row < height))
        .map(|(column, row)| chains.at(primary, column, row));
    if neighbour.is_some_and(|neighbour| {
        neighbour.pairs >= rule.strong_pairs && neighbour.light() == chain.light()
    }) {
        tile.agreeing += 1;
    }
    let weak = samples.map(|sample| usize::from(sample.pairs) >= LEAST_PAIRS);
    let crossing = |one: Direction, other: Direction| {
        weak[one.index()]
            && weak[other.index()]
            && close(samples[one.index()].period, samples[other.index()].period)
    };
    tile.rows_and_columns += u64::from(crossing(Direction::Rows, Direction::Columns));
    tile.diagonals += u64::from(crossing(Direction::DownRight, Direction::DownLeft));
    map
}

#[cfg(test)]
mod tests {
    use super::{MapPixel, MapRule, Tiles, build, close};
    use crate::bands::Bands;
    use crate::pattern::scan::{ChainSample, Chains};

    #[test]
    fn crossing_periods_are_close_within_a_pixel_or_a_quarter() {
        assert!(close(320, 336), "one pixel apart");
        // 426 - 320 = 106, and 4 x 106 = 424 is not above 426; 4 x 107 = 428 is above 427.
        assert!(close(320, 426), "a quarter of the longer apart");
        assert!(!close(320, 427));
    }

    /// A map of 16 x 16 pixels in one tile whose rows hold chains of `pairs` pairs and a period
    /// of 20 pixels, with polarity alternating every `stripe` rows.
    fn rows_map(pairs: u8, stripe: usize, columns_too: bool) -> (Vec<MapPixel>, super::Dropped) {
        let rows: Vec<ChainSample> = (0..256)
            .map(|pixel| ChainSample::striped(pairs, 320, (pixel / 16 / stripe).is_multiple_of(2)))
            .collect();
        let columns = if columns_too {
            rows.clone()
        } else {
            vec![ChainSample::default(); 256]
        };
        let chains = Chains::of(16, [rows.clone(), columns, rows.clone(), rows]);
        let mut out = vec![MapPixel::default(); 256];
        let rule = MapRule {
            strong_pairs: 6,
            finest: 835,
            checkerboards_exempt: true,
        };
        let dropped = build(
            &chains,
            Tiles::new(16, 16, 16),
            rule,
            &Bands::new(16),
            &mut out,
        );
        (out, dropped)
    }

    #[test]
    fn a_tile_whose_stripes_continue_across_is_kept() {
        // Stripes 4 rows wide: the pixel below has the same polarity in 12 of 16 rows, and the
        // last row has no neighbour: 12 x 16 of 256 is 75%, at least 70%.
        let (out, dropped) = rows_map(6, 4, false);
        assert_eq!(out[0].pairs, 6);
        assert_eq!(dropped.either, 0);
    }

    #[test]
    fn a_tile_whose_stripes_change_on_every_line_is_dropped() {
        let (out, dropped) = rows_map(6, 1, false);
        assert_eq!(out[0].pairs, 0);
        assert_eq!(dropped.incoherent, 256);
    }

    #[test]
    fn a_tile_with_close_chains_in_both_pairs_of_directions_is_a_checkerboard() {
        let (out, dropped) = rows_map(6, 4, true);
        assert_eq!(out[0].pairs, 0);
        assert_eq!(dropped.two_directional, 256);
    }
}
