//! The frame map: the four scan directions combined per pixel, then tested per tile.
//!
//! `docs/architecture/pattern-model.md`, section "Frame map", is the design. A pixel's values
//! depend on its own samples, and a tile's tests on its own pixels and their neighbours across
//! the stripes, so the map of a frame depends on that frame alone.

use core::cmp::{Ordering, Reverse};
use core::ops::Range;

use super::band::{CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use super::scan::{ChainSample, Chains, DIRECTIONS, Direction, LEAST_PAIRS};
use crate::bands::Bands;

/// Stripes continue on the neighbouring parallel line and noise does not: a tile is coherent
/// when this share of its pixels with a strong chain or more has a neighbour across the stripe
/// with a strong chain of the same polarity in the same direction. 7/10 is the lowest tenth that
/// keeps every negative test of the pattern prototype passing (steps 2 and 3), see
/// `docs/adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md`.
const COHERENCE_SHARE: (u64, u64) = (7, 10);

/// Below four pixels the two-line diagonal step can cross too much of a stripe to
/// retain 7/10 polarity agreement even for ideal rows. See
/// docs/adr/0247-check-coherence-on-adjacent-diagonal-lines.md.
const FINE_DIAGONAL_PERIOD: u32 = 4 * CHAIN_PERIOD_UNITS;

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
    /// The distance to the first sample of the pixel's stripe in the primary direction,
    /// [`OUT_OF_REACH`](super::scan::OUT_OF_REACH) when it is that far or farther.
    pub(crate) to_start: u8,
    /// The distance to the last sample of that stripe, the same way.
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

    /// A pattern pixel of 6 pairs along rows, `to_start` and `to_end` from the ends of its
    /// stripe, which is light when `light`.
    #[cfg(test)]
    pub(crate) fn on_stripe(light: bool, to_start: u8, to_end: u8) -> Self {
        Self {
            pairs: 6,
            flags: if light { LIGHT } else { 0 },
            to_start,
            to_end,
            ..Self::default()
        }
    }

    /// The same pixel with `direction` as its primary direction.
    #[cfg(test)]
    pub(crate) fn along(self, direction: Direction) -> Self {
        let direction = u8::try_from(direction.index()).expect("one of four directions");
        Self {
            flags: (self.flags & !DIRECTION_BITS) | direction,
            ..self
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

    /// The tiles that hold the `rows` rows from row `first_row` on, in order. `rows` is at least
    /// one.
    pub(crate) fn of_rows(self, first_row: usize, rows: usize) -> Range<usize> {
        let first = first_row / self.side * self.columns;
        let end = (first_row + rows - 1) / self.side * self.columns + self.columns;
        first..end
    }
}

/// The pixels of a frame that the coherence or the checkerboard test dropped although their
/// period lies in the band.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Dropped {
    /// In tiles that fail the coherence test and are not an edge tile, or are two-directional.
    pub(crate) either: u64,
    /// In tiles that fail the coherence test and are not an edge tile.
    pub(crate) incoherent: u64,
    /// In two-directional tiles.
    pub(crate) two_directional: u64,
}

/// What a tile's pattern pixels do in the pattern area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TileRole {
    /// The tile tests dropped its pixels, or it has none.
    #[default]
    Dropped,
    /// It passed both tile tests. Its pixels count, and it joins the pattern tiles that share a
    /// side with it into one pattern.
    Pattern,
    /// It failed the coherence test as the edge of the pattern tile that is entry `i` of
    /// [`NEIGHBOURS`]. Its pixels count toward that tile's pattern, and it joins no other tile.
    Edge(u8),
}

/// The counts of one tile behind its two tests.
#[derive(Clone, Copy, Debug, Default)]
struct TileTests {
    /// Pixels with a strong chain in some direction.
    strong: u64,
    /// Agreement using the ordinary neighbour, or the horizontal or vertical step to
    /// an adjacent diagonal line. Each choice is counted across the whole tile.
    agreeing: [u64; 3],
    /// Of those, the pixels with close chains along rows and columns.
    rows_and_columns: u64,
    /// Of those, the pixels with close chains along both diagonals.
    diagonals: u64,
    /// Of those, the pixels whose period lies in the band.
    fine: u64,
    /// Per entry of [`NEIGHBOURS`], the strong pixels whose neighbour across the stripe on the
    /// line before agrees and lies in that tile.
    continued_from: [u64; NEIGHBOURS.len()],
}

/// A value per tile for the rows of tiles that one band of rows reaches. A step on the bands
/// fills one per band from the band's own pixels.
#[derive(Clone)]
pub(crate) struct BandTiles<T> {
    tiles: Tiles,
    /// The index of the band's first tile.
    first: usize,
    values: Vec<T>,
}

impl<T: Clone + Default> BandTiles<T> {
    /// Default values for the tiles that hold the `rows` rows from row `first_row` on.
    pub(crate) fn new(tiles: Tiles, first_row: usize, rows: usize) -> Self {
        let reached = tiles.of_rows(first_row, rows);
        Self {
            tiles,
            first: reached.start,
            values: vec![T::default(); reached.len()],
        }
    }

    /// The value of the tile that holds the pixel at `column` and `row`.
    pub(crate) fn of(&mut self, column: usize, row: usize) -> &mut T {
        self.of_tile(self.tiles.of(column, row))
    }

    /// The value of `tile`, which the band reaches.
    pub(crate) fn of_tile(&mut self, tile: usize) -> &mut T {
        &mut self.values[tile - self.first]
    }

    /// Adds the values to `sums`, which holds a value per tile of the frame, with `add`. A tile
    /// can lie in several bands; called on the bands in their order, never in the order the
    /// threads finished, it gives the same sums on any number of threads.
    pub(crate) fn add_into(&self, sums: &mut [T], add: impl Fn(&mut T, &T)) {
        for (sum, value) in sums[self.first..].iter_mut().zip(&self.values) {
            add(sum, value);
        }
    }
}

impl TileTests {
    /// Adds the counts of `other` to these.
    fn add(&mut self, other: &Self) {
        self.strong += other.strong;
        for (sum, count) in self.agreeing.iter_mut().zip(other.agreeing) {
            *sum += count;
        }
        for (sum, other) in self.continued_from.iter_mut().zip(other.continued_from) {
            *sum += other;
        }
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
    /// Verified translation along a full-frame lattice's dot rows.
    pub(crate) dot_pitch: Option<(isize, isize)>,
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

/// Builds the frame map of a frame from the chains of its four directions, writes the role of
/// each tile to `roles`, and returns what the two tile tests dropped.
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
    roles: &mut Vec<TileRole>,
) -> Dropped {
    let width = bands.width();
    let height = out.len() / width;
    let of_bands = bands.map(out, |first, of_band| {
        let first_row = first / width;
        let mut tests = BandTiles::new(tiles, first_row, of_band.len() / width);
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
    for of_band in &of_bands {
        of_band.add_into(&mut tests, TileTests::add);
    }
    let kept: Vec<(bool, bool)> = tests
        .iter()
        .map(|tile| (coherent(tile), two_directional(tile, rule)))
        .collect();
    roles.clear();
    roles.extend((0..tests.len()).map(|tile| role(tile, &tests, &kept, tiles)));
    let mut dropped = Dropped::default();
    for ((tile, &(coherent, two_directional)), &role) in tests.iter().zip(&kept).zip(&*roles) {
        if role == TileRole::Dropped {
            dropped.either += tile.fine;
        }
        if !coherent && !matches!(role, TileRole::Edge(_)) {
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
                if roles[tiles.of(column, row)] == TileRole::Dropped {
                    map.pairs = 0;
                }
            }
        }
    });
    dropped
}

/// Whether enough of the strong pixels of `tile` have a neighbour across the stripe that agrees.
fn coherent(tile: &TileTests) -> bool {
    let (numerator, denominator) = COHERENCE_SHARE;
    tile.agreeing
        .iter()
        .any(|&agreeing| denominator * agreeing >= numerator * tile.strong)
}

/// Whether `tile` has chains of close period in both pairs of crossing directions.
fn two_directional(tile: &TileTests, rule: MapRule) -> bool {
    let (numerator, denominator) = CHECKERBOARD_SHARE;
    rule.checkerboards_exempt
        && denominator * tile.rows_and_columns >= numerator * tile.strong
        && denominator * tile.diagonals >= numerator * tile.strong
}

/// The neighbours of a tile, as `(columns, rows)`: the four that share a side, then the four
/// that share a corner.
const NEIGHBOURS: [(isize, isize); 8] = [
    (-1, 0),
    (1, 0),
    (0, -1),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

/// The first entries of [`NEIGHBOURS`] that share a side with the tile.
pub(crate) const SIDES: usize = 4;

/// For each entry of [`NEIGHBOURS`], the entry that points back.
pub(crate) const OPPOSITE: [usize; 8] = [1, 0, 3, 2, 7, 6, 5, 4];

impl Tiles {
    /// The neighbours of `tile` inside the frame, each with its index in [`NEIGHBOURS`].
    pub(crate) fn neighbours(self, tile: usize) -> impl Iterator<Item = (usize, usize)> {
        NEIGHBOURS
            .into_iter()
            .enumerate()
            .filter_map(move |(index, step)| {
                self.beside(tile, step).map(|neighbour| (index, neighbour))
            })
    }

    /// The tile `across` tile columns and `down` tile rows away from `tile`, if it lies inside
    /// the frame.
    pub(crate) fn beside(self, tile: usize, (across, down): (isize, isize)) -> Option<usize> {
        let column = (tile % self.columns)
            .checked_add_signed(across)
            .filter(|&column| column < self.columns)?;
        let row = (tile / self.columns)
            .checked_add_signed(down)
            .filter(|&row| row < self.rows)?;
        Some(row * self.columns + column)
    }

    /// The entry of [`NEIGHBOURS`] that the tile of the pixel `to` is to the tile of the pixel
    /// `from`, or `None` for the same tile. The pixels must be in the same or neighbouring
    /// tiles.
    fn entry(self, from: (usize, usize), to: (usize, usize)) -> Option<usize> {
        let step = |from: usize, to: usize| match (to / self.side).cmp(&(from / self.side)) {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        };
        let offset = (step(from.0, to.0), step(from.1, to.1));
        NEIGHBOURS.iter().position(|&neighbour| neighbour == offset)
    }
}

/// The role of `tile` given the tests of every tile and which passed which test.
///
/// A pattern's last lines have no stripe beyond them, so a tile that holds only those fails the
/// coherence test, see
/// `docs/adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md`.
/// Such a tile is the edge of a pattern tile with pixels in the band that it passes the test
/// with as one block: of those, the one that most of its pixels continue from, and the first on
/// a tie.
fn role(tile: usize, tests: &[TileTests], kept: &[(bool, bool)], tiles: Tiles) -> TileRole {
    match kept[tile] {
        (true, false) => return TileRole::Pattern,
        (_, true) => return TileRole::Dropped,
        (false, false) => {}
    }
    let own = tests[tile];
    tiles
        .neighbours(tile)
        .filter(|&(_, neighbour)| {
            let mut block = own;
            block.add(&tests[neighbour]);
            kept[neighbour] == (true, false) && tests[neighbour].fine > 0 && coherent(&block)
        })
        .min_by_key(|&(index, _)| Reverse(own.continued_from[index]))
        .map_or(TileRole::Dropped, |(index, _)| {
            TileRole::Edge(u8::try_from(index).expect("eight neighbours"))
        })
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
    tests: &mut BandTiles<TileTests>,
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
    let tile = tests.of(column, row);
    tile.strong += 1;
    tile.fine += u64::from(fine);
    // The pixel `(dx, dy)` away when it is in the frame and its chain agrees with this one.
    let agreeing = |(dx, dy): (isize, isize)| {
        column
            .checked_add_signed(dx)
            .filter(|&column| column < width)
            .zip(row.checked_add_signed(dy).filter(|&row| row < height))
            .filter(|&(column, row)| {
                let neighbour = chains.at(primary, column, row);
                neighbour.pairs >= rule.strong_pairs && neighbour.light() == chain.light()
            })
    };
    // A scan-normal neighbour can lie across a gap in fine turned rows. Their verified
    // pitch offers another neighbour on the row. See docs/adr/0245-follow-the-verified-dot-row-for-coherence.md.
    let (dx, dy) = across(primary);
    let ordinary =
        agreeing((dx, dy)).is_some() || rule.dot_pitch.is_some_and(|step| agreeing(step).is_some());
    // A diagonal's perpendicular step skips a line. Count each one-line choice
    // separately so that a tile must agree on one choice throughout.
    // See docs/adr/0247-check-coherence-on-adjacent-diagonal-lines.md.
    let [horizontal, vertical] =
        if dx != 0 && dy != 0 && u32::from(chain.period) < FINE_DIAGONAL_PERIOD {
            [agreeing((dx, 0)).is_some(), agreeing((0, dy)).is_some()]
        } else {
            [ordinary; 2]
        };
    for (count, agrees) in tile
        .agreeing
        .iter_mut()
        .zip([ordinary, horizontal, vertical])
    {
        *count += u64::from(agrees);
    }
    if let Some(entry) = agreeing((-dx, -dy)).and_then(|before| tiles.entry((column, row), before))
    {
        tile.continued_from[entry] += 1;
    }
    let crossing = |one: Option<u16>, other: Option<u16>| {
        one.zip(other).is_some_and(|(one, other)| close(one, other))
    };
    let own = |direction: Direction| weak_period(samples[direction.index()]);
    tile.rows_and_columns += u64::from(crossing(own(Direction::Rows), own(Direction::Columns)));
    let diagonal = |direction| diagonal_period(chains, width, (column, row), direction);
    tile.diagonals += u64::from(crossing(
        diagonal(Direction::DownRight),
        diagonal(Direction::DownLeft),
    ));
    map
}

/// The period of `sample`'s chain when it has [`LEAST_PAIRS`] or more.
fn weak_period(sample: ChainSample) -> Option<u16> {
    (usize::from(sample.pairs) >= LEAST_PAIRS).then_some(sample.period)
}

/// The period of a chain along the diagonal `direction` through the pixel at `(column, row)`,
/// or else through the pixel to its left, or else to its right, for the checkerboard test.
///
/// Along a diagonal the samples lie 1.41 pixels apart and the lines 0.71 pixels apart, so the
/// lines through the pixels beside it pass nearer than a step along the line. A checkerboard of
/// squares of 2 pixels is one colour along one diagonal through each pixel and changes at every
/// pixel along the other, so each pixel has a chain along one diagonal of its own and along the
/// other through the pixel beside it, see
/// `docs/adr/0209-a-pixel-takes-the-diagonal-chain-of-the-pixel-beside-it-in-the-checkerboard-test.md`.
fn diagonal_period(
    chains: &Chains,
    width: usize,
    (column, row): (usize, usize),
    direction: Direction,
) -> Option<u16> {
    [
        Some(column),
        column.checked_sub(1),
        Some(column + 1).filter(|&next| next < width),
    ]
    .into_iter()
    .flatten()
    .find_map(|column| weak_period(chains.at(direction, column, row)))
}

#[cfg(test)]
mod tests {
    use super::{
        Dropped, MapPixel, MapRule, NEIGHBOURS, OPPOSITE, SIDES, TileRole, Tiles, build, close,
        diagonal_period,
    };
    use crate::bands::Bands;
    use crate::pattern::scan::Direction;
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
            dot_pitch: None,
        };
        let dropped = build(
            &chains,
            Tiles::new(16, 16, 16),
            rule,
            &Bands::new(16),
            &mut out,
            &mut Vec::new(),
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

    /// What one tile of 16 x 16 pixels drops when every pixel has chains of 6 pairs and a period
    /// of 20 pixels along the rows and the columns, in stripes 4 rows wide, and along the
    /// diagonal down and to the right where `down_right` holds for its column, and down and to
    /// the left elsewhere.
    fn one_diagonal_per_pixel(down_right: impl Fn(usize) -> bool) -> Dropped {
        let chain = |pixel: usize| ChainSample::striped(6, 320, (pixel / 16 / 4).is_multiple_of(2));
        let rows: Vec<ChainSample> = (0..256).map(chain).collect();
        let diagonal = |wanted: bool| -> Vec<ChainSample> {
            (0..256)
                .map(|pixel| {
                    if down_right(pixel % 16) == wanted {
                        chain(pixel)
                    } else {
                        ChainSample::default()
                    }
                })
                .collect()
        };
        let chains = Chains::of(16, [rows.clone(), rows, diagonal(true), diagonal(false)]);
        let rule = MapRule {
            strong_pairs: 6,
            finest: 835,
            checkerboards_exempt: true,
            dot_pitch: None,
        };
        build(
            &chains,
            Tiles::new(16, 16, 16),
            rule,
            &Bands::new(16),
            &mut vec![MapPixel::default(); 256],
            &mut Vec::new(),
        )
    }

    #[test]
    fn a_pixel_takes_the_diagonal_chain_of_the_pixel_to_its_left_or_right() {
        // The diagonals alternate from column to column, as in a checkerboard of squares of 2
        // pixels: every pixel finds the other diagonal's chain beside it.
        assert_eq!(
            one_diagonal_per_pixel(|column| column.is_multiple_of(2)).two_directional,
            256
        );
        // In blocks of 4 columns only the pixels at the 3 borders between blocks find it, 6 of
        // 16 columns, under half of the tile.
        assert_eq!(
            one_diagonal_per_pixel(|column| (column / 4).is_multiple_of(2)).two_directional,
            0
        );
    }

    #[test]
    fn a_pixel_keeps_its_own_diagonal_chain_or_takes_the_left_one_before_the_right_one() {
        // One row of 4 pixels. Down and to the right, chains of 2 pairs with periods of 20, 30
        // and 40 pixels at columns 0, 2 and 3. Down and to the left, a chain of 2 pairs with a
        // period of 25 pixels at column 1, and one of a single pair, too few, at column 3.
        let chain = |pairs: u8, period: u16| ChainSample::striped(pairs, period, true);
        let none = ChainSample::default();
        let down_right = vec![chain(2, 320), none, chain(2, 480), chain(2, 640)];
        let down_left = vec![none, chain(2, 400), none, chain(1, 320)];
        let chains = Chains::of(4, [vec![none; 4], vec![none; 4], down_right, down_left]);
        let period = |column, direction| diagonal_period(&chains, 4, (column, 0), direction);
        assert_eq!(period(0, Direction::DownRight), Some(320), "its own");
        assert_eq!(
            period(2, Direction::DownRight),
            Some(480),
            "its own before a neighbour's"
        );
        assert_eq!(
            period(1, Direction::DownRight),
            Some(320),
            "the left one before the right"
        );
        assert_eq!(
            period(0, Direction::DownLeft),
            Some(400),
            "the right one without a left"
        );
        assert_eq!(
            period(3, Direction::DownLeft),
            None,
            "a single pair, and no pixel beyond"
        );
    }

    #[test]
    fn opposite_entries_point_back_and_the_sides_come_first() {
        for (entry, &(dx, dy)) in NEIGHBOURS.iter().enumerate() {
            assert_eq!(NEIGHBOURS[OPPOSITE[entry]], (-dx, -dy));
            assert_eq!(entry < SIDES, dx == 0 || dy == 0);
        }
    }

    /// The map, the tile roles and what was dropped for a frame of `width` by `height` pixels,
    /// in tiles of 16, whose pixels where `striped` holds have upright stripes 4 pixels wide that
    /// make chains of 6 pairs along the rows.
    fn upright(
        width: usize,
        height: usize,
        striped: impl Fn(usize, usize) -> bool,
    ) -> (Vec<MapPixel>, Vec<TileRole>, Dropped) {
        let pixels = width * height;
        let rows: Vec<ChainSample> = (0..pixels)
            .map(|pixel| {
                let (column, row) = (pixel % width, pixel / width);
                if striped(column, row) {
                    ChainSample::striped(6, 128, (column / 4).is_multiple_of(2))
                } else {
                    ChainSample::default()
                }
            })
            .collect();
        let none = vec![ChainSample::default(); pixels];
        let chains = Chains::of(width, [rows, none.clone(), none.clone(), none]);
        let mut out = vec![MapPixel::default(); pixels];
        let mut roles = Vec::new();
        let rule = MapRule {
            strong_pairs: 6,
            finest: 835,
            checkerboards_exempt: true,
            dot_pitch: None,
        };
        let dropped = build(
            &chains,
            Tiles::new(16, width, height),
            rule,
            &Bands::new(width),
            &mut out,
            &mut roles,
        );
        (out, roles, dropped)
    }

    #[test]
    fn a_tile_that_holds_the_last_two_lines_of_a_pattern_is_its_edge() {
        // Rows 0 to 17: the second tile holds rows 16 and 17, and row 17 has no stripe below
        // it, so 16 of its 32 pixels agree, under 7/10. With the tile above as one block, 272 of
        // 288 agree. The tile above is entry 2 of its neighbours.
        let (out, roles, dropped) = upright(16, 32, |_, row| row < 18);
        assert_eq!(roles, [TileRole::Pattern, TileRole::Edge(2)]);
        assert_eq!(out[17 * 16].pairs, 6);
        assert_eq!(dropped, Dropped::default());
    }

    #[test]
    fn an_edge_belongs_to_the_tile_its_lines_continue_not_to_the_first_beside_it() {
        // The tile at the bottom left holds rows 16 and 17 of the stripes of the tile above it.
        // The tile at the bottom right is a pattern of its own, entry 1 of the bottom left's
        // neighbours, before the tile above, entry 2, and the bottom left passes the test as one
        // block with either. Row 16 continues the tile above.
        let (_, roles, _) = upright(32, 32, |column, row| {
            (column < 16 && row < 18) || (column >= 16 && row >= 16)
        });
        assert_eq!(
            roles,
            [
                TileRole::Pattern,
                TileRole::Dropped,
                TileRole::Edge(2),
                TileRole::Pattern
            ]
        );
    }

    #[test]
    fn two_lines_with_no_pattern_tile_beside_them_are_dropped() {
        let (out, roles, dropped) = upright(16, 16, |_, row| row < 2);
        assert_eq!(roles, [TileRole::Dropped]);
        assert_eq!(out[0].pairs, 0);
        assert_eq!(dropped.incoherent, 32);
    }
}
