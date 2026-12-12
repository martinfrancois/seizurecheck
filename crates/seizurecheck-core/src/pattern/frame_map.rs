//! The frame map: the four scan directions combined per pixel, then tested per tile.
//!
//! `docs/architecture/pattern-model.md`, section "Frame map", is the design. A pixel's values
//! depend on its own samples, and a tile's tests on its own pixels and their neighbours across
//! the stripes, so the map of a frame depends on that frame alone. The directions come one after
//! the other, and each pixel keeps of them what the tests need, see
//! `docs/adr/0326-the-frame-map-is-built-one-direction-at-a-time.md`.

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
pub(crate) struct TileTests {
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
#[derive(Clone, Debug, Default)]
pub(crate) struct BandTiles<T> {
    /// The index of the band's first tile.
    first: usize,
    values: Vec<T>,
}

impl<T: Clone + Default> BandTiles<T> {
    /// Default values for the tiles that hold the `rows` rows from row `first_row` on.
    pub(crate) fn new(tiles: Tiles, first_row: usize, rows: usize) -> Self {
        let reached = tiles.of_rows(first_row, rows);
        Self {
            first: reached.start,
            values: vec![T::default(); reached.len()],
        }
    }

    /// Resets this buffer in place for the tiles covering `rows` rows from `first_row`,
    /// reusing the backing allocation across frames.
    pub(crate) fn reset(&mut self, tiles: Tiles, first_row: usize, rows: usize) {
        let reached = tiles.of_rows(first_row, rows);
        self.first = reached.start;
        self.values.resize(reached.len(), T::default());
        self.values.fill(T::default());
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

/// What a pixel keeps of the directions the frame map has read so far, beside its map pixel,
/// which holds the most pairs of any direction and the chain of the primary direction so far.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Partial {
    /// [`STRONG`], the three agreements of [`TileTests::agreeing`] for the primary direction so
    /// far, which period [`Self::held`] holds, and the two results of the checkerboard test.
    bits: u8,
    /// The entry of [`NEIGHBOURS`] that the pixel's neighbour before it across the stripe lies
    /// in, in the primary direction so far, plus one; 0 when there is none or it lies in the
    /// pixel's own tile.
    continued_from: u8,
    /// The period of the pixel's own chain along rows until the columns come, with
    /// [`HELD_ROWS`], then that of its own chain down and to the right until the other diagonal
    /// comes, with [`HELD_DOWN_RIGHT`].
    held: u16,
}

/// The pixel has a strong chain in a direction read so far.
const STRONG: u8 = 1;
/// The first of three bits, one per entry of [`TileTests::agreeing`].
const AGREEING: u8 = 1 << 1;
/// [`Partial::held`] holds the period of the pixel's chain along rows. Only the columns read it;
/// the bit stays set after the period down and to the right takes its place.
const HELD_ROWS: u8 = 1 << 4;
/// [`Partial::held`] holds the period of the pixel's chain down and to the right.
const HELD_DOWN_RIGHT: u8 = 1 << 7;
/// The pixel has close chains along rows and columns.
const ROWS_AND_COLUMNS: u8 = 1 << 5;
/// The pixel has close chains along both diagonals.
const DIAGONALS: u8 = 1 << 6;

/// Builds the frame map of a frame from the chains of its four directions, writes the role of
/// each tile to `roles`, and returns what the two tile tests dropped. `scan` fills `chains` with
/// the samples of the direction it is given. The directions come in the order of
/// [`DIRECTIONS`], and each pixel keeps of each what the map and the tile tests need.
///
/// The pixels go to the threads of `bands` band by band. Each band counts the tile tests of its
/// own pixels, and the counts add up in the order of the bands, so the result is the same on any
/// number of threads.
pub(crate) fn build(
    chains: &mut Chains,
    scan: impl FnMut(&mut Chains, Direction),
    tiles: Tiles,
    rule: MapRule,
    bands: &Bands,
    out: &mut [MapPixel],
    roles: &mut Vec<TileRole>,
) -> Dropped {
    let mut band_tests = Vec::new();
    build_with_scratch(
        chains,
        scan,
        tiles,
        rule,
        bands,
        out,
        roles,
        &mut band_tests,
    )
}

/// Like [`build`], reusing per-band `TileTests` buffers across frames.
#[expect(
    clippy::too_many_arguments,
    reason = "chains, scanner, tiles, rule, bands, map output, role output and reusable band tests"
)]
pub(crate) fn build_with_scratch(
    chains: &mut Chains,
    mut scan: impl FnMut(&mut Chains, Direction),
    tiles: Tiles,
    rule: MapRule,
    bands: &Bands,
    out: &mut [MapPixel],
    roles: &mut Vec<TileRole>,
    band_tests: &mut Vec<BandTiles<TileTests>>,
) -> Dropped {
    let width = bands.width();
    let height = out.len() / width;
    let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
    band_tests.resize_with(num_bands, BandTiles::default);
    let mut partial = core::mem::take(&mut chains.partial);
    partial.resize(out.len(), Partial::default());
    let mut any_non_empty = false;
    let can_skip_empty = rule.strong_pairs > 0;
    let band_pixels = width * crate::bands::BAND_ROWS;
    for (index, direction) in DIRECTIONS.into_iter().enumerate() {
        scan(chains, direction);
        let last = index == LAST;
        if !can_skip_empty && chains.is_empty() {
            // A zero-pair threshold reads the empty samples as strong chains.
            chains.clear_samples();
        }
        if can_skip_empty && chains.is_empty() {
            if index == 0 {
                bands.map_two(out, &mut partial, |_, of_band, partial| {
                    of_band.fill(MapPixel::default());
                    partial.fill(Partial::default());
                });
                continue;
            }
            if !last {
                continue;
            }
            if !any_non_empty {
                chains.partial = partial;
                roles.clear();
                roles.resize(tiles.count(), TileRole::Dropped);
                return Dropped::default();
            }
            let jobs = bands
                .of_mut(out)
                .zip(bands.of(&partial))
                .zip(band_tests.iter_mut())
                .enumerate()
                .collect();
            bands.run(jobs, |(band, ((of_band, partial), tests))| {
                let first_row = (band * band_pixels) / width;
                tests.reset(tiles, first_row, of_band.len() / width);
                finish_without_last(width, first_row, tiles, rule, (of_band, partial), tests);
            });
            continue;
        }
        let chains = &*chains;
        any_non_empty = true;
        if last {
            let jobs = bands
                .of_mut(out)
                .zip(bands.of_mut(&mut partial))
                .zip(band_tests.iter_mut())
                .enumerate()
                .collect();
            bands.run(jobs, |(band, ((of_band, partial), tests))| {
                let first_row = (band * band_pixels) / width;
                tests.reset(tiles, first_row, of_band.len() / width);
                read_direction::<3>(
                    chains,
                    height,
                    first_row,
                    tiles,
                    rule,
                    (of_band, partial),
                    Some(tests),
                );
            });
        } else {
            bands.map_two(out, &mut partial, |first, of_band, partial| {
                let read = match index {
                    0 => read_direction::<0>,
                    1 => read_direction::<1>,
                    _ => read_direction::<2>,
                };
                read(
                    chains,
                    height,
                    first / width,
                    tiles,
                    rule,
                    (of_band, partial),
                    None,
                );
            });
        }
    }
    chains.partial = partial;
    finish_tile_roles(band_tests, tiles, rule, width, bands, out, roles)
}

pub(super) fn build_detailed(
    detailed: &super::scan::Detailed<'_>,
    tiles: Tiles,
    rule: MapRule,
    bands: &Bands,
    out: &mut [MapPixel],
    roles: &mut Vec<TileRole>,
    band_tests: &mut Vec<BandTiles<TileTests>>,
) -> Dropped {
    let width = bands.width();
    let height = out.len() / width;
    if rule.strong_pairs > 0 && (detailed.is_empty() || !detailed.has_any_strong()) {
        out.fill(MapPixel::default());
        roles.clear();
        roles.resize(tiles.count(), TileRole::Dropped);
        return Dropped::default();
    }
    let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
    band_tests.resize_with(num_bands, BandTiles::default);
    let jobs = bands
        .of_mut(out)
        .zip(band_tests.iter_mut())
        .enumerate()
        .collect();
    if rule.strong_pairs == 0 {
        bands.run_scratch(
            jobs,
            || {
                (
                    <[Vec<ChainSample>; 3]>::default(),
                    Vec::<ChainSample>::new(),
                )
            },
            |(temp, zeros), (b, (chunk, tests))| {
                let first_row = crate::bands::Bands::first_row(b);
                let rows = chunk.len() / width;
                tests.reset(tiles, first_row, rows);
                let halo = rule
                    .dot_pitch
                    .map_or(1, |(_, dy)| dy.unsigned_abs().max(1).min(height));
                let start = first_row.saturating_sub(halo);
                let end = (first_row + rows + halo).min(height);
                let planes = detailed.read(width, start, end, temp, zeros);
                read_all(planes, width, (first_row, start), tiles, rule, chunk, tests);
            },
        );
    } else {
        let words_per_row = width.div_ceil(64);
        bands.run_scratch(jobs, Vec::<u64>::new, |mask, (b, (chunk, tests))| {
            let first_row = crate::bands::Bands::first_row(b);
            let rows = chunk.len() / width;
            tests.reset(tiles, first_row, rows);
            chunk.fill(MapPixel::default());
            if !detailed.band_has_strong(b) {
                return;
            }
            let need_words = rows * words_per_row;
            if mask.len() < need_words {
                mask.resize(need_words, 0);
            }
            if !detailed.mark_strong_in_band(
                b,
                first_row,
                rows,
                width,
                rule.strong_pairs,
                words_per_row,
                &mut mask[..need_words],
            ) {
                return;
            }
            read_strong_direct(
                detailed,
                &mask[..need_words],
                words_per_row,
                width,
                height,
                first_row,
                rows,
                tiles,
                rule,
                Some(chunk),
                tests,
            );
        });
    }
    finish_tile_roles(band_tests, tiles, rule, width, bands, out, roles)
}

/// Builds frame maps for two same-band detectors from their fused [`Detailed`] views,
/// copying band outputs and tile test counts directly on every band where `!band_differs[b]`.
#[expect(
    clippy::too_many_arguments,
    reason = "two Detailed views, band diff mask, geometry, rule, threads and paired map/role/test outputs"
)]
pub(crate) fn build_detailed_pair(
    detailed_a: &super::scan::Detailed<'_>,
    detailed_b: &super::scan::Detailed<'_>,
    band_differs: &[bool],
    tiles: Tiles,
    rule: MapRule,
    bands: &Bands,
    out_a: &mut [MapPixel],
    roles_a: &mut Vec<TileRole>,
    band_tests_a: &mut Vec<BandTiles<TileTests>>,
    out_b: &mut [MapPixel],
    roles_b: &mut Vec<TileRole>,
    band_tests_b: &mut Vec<BandTiles<TileTests>>,
) -> (Dropped, Dropped) {
    if rule.strong_pairs == 0 {
        return bands.join(
            || build_detailed(detailed_a, tiles, rule, bands, out_a, roles_a, band_tests_a),
            || build_detailed(detailed_b, tiles, rule, bands, out_b, roles_b, band_tests_b),
        );
    }
    let width = bands.width();
    let height = out_a.len() / width;
    let empty_a = detailed_a.is_empty() || !detailed_a.has_any_strong();
    let empty_b = detailed_b.is_empty() || !detailed_b.has_any_strong();
    if empty_a || empty_b {
        return bands.join(
            || build_detailed(detailed_a, tiles, rule, bands, out_a, roles_a, band_tests_a),
            || build_detailed(detailed_b, tiles, rule, bands, out_b, roles_b, band_tests_b),
        );
    }
    let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
    band_tests_a.resize_with(num_bands, BandTiles::default);
    band_tests_b.resize_with(num_bands, BandTiles::default);
    let words_per_row = width.div_ceil(64);
    let jobs: Vec<_> = bands
        .of_mut(out_a)
        .zip(band_tests_a.iter_mut())
        .zip(bands.of_mut(out_b))
        .zip(band_tests_b.iter_mut())
        .enumerate()
        .collect();
    bands.run_scratch(
        jobs,
        Vec::<u64>::new,
        |mask, (b, (((chunk_a, tests_a), chunk_b), tests_b))| {
            let first_row = crate::bands::Bands::first_row(b);
            let rows = chunk_a.len() / width;
            tests_a.reset(tiles, first_row, rows);
            chunk_a.fill(MapPixel::default());
            let need_words = rows * words_per_row;
            if mask.len() < need_words {
                mask.resize(need_words, 0);
            }
            if detailed_a.band_has_strong(b)
                && detailed_a.mark_strong_in_band(
                    b,
                    first_row,
                    rows,
                    width,
                    rule.strong_pairs,
                    words_per_row,
                    &mut mask[..need_words],
                )
            {
                read_strong_direct(
                    detailed_a,
                    &mask[..need_words],
                    words_per_row,
                    width,
                    height,
                    first_row,
                    rows,
                    tiles,
                    rule,
                    Some(chunk_a),
                    tests_a,
                );
            }
            if !band_differs[b] {
                chunk_b.copy_from_slice(chunk_a);
                tests_b.clone_from(tests_a);
                return;
            }
            tests_b.reset(tiles, first_row, rows);
            chunk_b.fill(MapPixel::default());
            if detailed_b.band_has_strong(b)
                && detailed_b.mark_strong_in_band(
                    b,
                    first_row,
                    rows,
                    width,
                    rule.strong_pairs,
                    words_per_row,
                    &mut mask[..need_words],
                )
            {
                read_strong_direct(
                    detailed_b,
                    &mask[..need_words],
                    words_per_row,
                    width,
                    height,
                    first_row,
                    rows,
                    tiles,
                    rule,
                    Some(chunk_b),
                    tests_b,
                );
            }
        },
    );
    bands.join(
        || finish_tile_roles(band_tests_a, tiles, rule, width, bands, out_a, roles_a),
        || finish_tile_roles(band_tests_b, tiles, rule, width, bands, out_b, roles_b),
    )
}

/// Checks whether [`build_detailed`] would produce any non-dropped tile role, without
/// writing the full frame `MapPixel` plane or clearing dropped tiles.
pub(crate) fn has_non_empty_detailed(
    detailed: &super::scan::Detailed<'_>,
    tiles: Tiles,
    rule: MapRule,
    height: usize,
    bands: &Bands,
    band_tests: &mut Vec<BandTiles<TileTests>>,
) -> bool {
    let width = bands.width();
    if detailed.is_empty() || (rule.strong_pairs > 0 && !detailed.has_any_strong()) {
        return false;
    }
    let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
    band_tests.resize_with(num_bands, BandTiles::default);
    let jobs: Vec<_> = band_tests.iter_mut().enumerate().collect();
    if rule.strong_pairs == 0 {
        bands.run_scratch(
            jobs,
            || {
                (
                    <[Vec<ChainSample>; 3]>::default(),
                    Vec::<ChainSample>::new(),
                    Vec::<MapPixel>::new(),
                )
            },
            |(temp, zeros, chunk), (b, tests)| {
                let first_row = crate::bands::Bands::first_row(b);
                let rows = (height - first_row).min(crate::bands::BAND_ROWS);
                tests.reset(tiles, first_row, rows);
                let halo = rule
                    .dot_pitch
                    .map_or(1, |(_, dy)| dy.unsigned_abs().max(1).min(height));
                let start = first_row.saturating_sub(halo);
                let end = (first_row + rows + halo).min(height);
                let planes = detailed.read(width, start, end, temp, zeros);
                chunk.resize(rows * width, MapPixel::default());
                read_all(planes, width, (first_row, start), tiles, rule, chunk, tests);
            },
        );
    } else {
        let words_per_row = width.div_ceil(64);
        bands.run_scratch(jobs, Vec::<u64>::new, |mask, (b, tests)| {
            let first_row = crate::bands::Bands::first_row(b);
            let rows = (height - first_row).min(crate::bands::BAND_ROWS);
            tests.reset(tiles, first_row, rows);
            if !detailed.band_has_strong(b) {
                return;
            }
            let need_words = rows * words_per_row;
            if mask.len() < need_words {
                mask.resize(need_words, 0);
            }
            if !detailed.mark_strong_in_band(
                b,
                first_row,
                rows,
                width,
                rule.strong_pairs,
                words_per_row,
                &mut mask[..need_words],
            ) {
                return;
            }
            read_strong_direct(
                detailed,
                &mask[..need_words],
                words_per_row,
                width,
                height,
                first_row,
                rows,
                tiles,
                rule,
                None,
                tests,
            );
        });
    }
    let mut tests = vec![TileTests::default(); tiles.count()];
    for of_band in band_tests.iter() {
        of_band.add_into(&mut tests, TileTests::add);
    }
    let kept: Vec<(bool, bool)> = tests
        .iter()
        .map(|tile| (coherent(tile), two_directional(tile, rule)))
        .collect();
    (0..tests.len()).any(|tile| role(tile, &tests, &kept, tiles) != TileRole::Dropped)
}

#[expect(
    clippy::too_many_arguments,
    reason = "detailed scan planes, row-aligned strong bitmask, geometry, tiles, rule, optional output band and band tests"
)]
fn read_strong_direct(
    detailed: &super::scan::Detailed<'_>,
    mask: &[u64],
    words_per_row: usize,
    width: usize,
    height: usize,
    first_row: usize,
    rows: usize,
    tiles: Tiles,
    rule: MapRule,
    mut chunk: Option<&mut [MapPixel]>,
    tests: &mut BandTiles<TileTests>,
) {
    let side = tiles.side;
    for r in 0..rows {
        let row_mask = &mask[r * words_per_row..(r + 1) * words_per_row];
        if !row_mask.iter().any(|&w| w != 0) {
            continue;
        }
        let row = first_row + r;
        let tile_row = row / side;
        let edge_row = row % side == 0 || row % side + 1 == side;
        let mut of_row = chunk
            .as_deref_mut()
            .map(|c| &mut c[r * width..(r + 1) * width]);
        for (w_idx, &bits) in row_mask.iter().enumerate() {
            let mut m = bits;
            while m != 0 {
                let bit = m.trailing_zeros() as usize;
                m &= m - 1;
                let x = w_idx * 64 + bit;
                let sr = detailed.sample_at(0, width, x, row);
                let sc = detailed.sample_at(1, width, x, row);
                let sd = detailed.sample_at(2, width, x, row);
                let sl = detailed.sample_at(3, width, x, row);
                let samples = [sr, sc, sd, sl];
                let pairs = sr.pairs.max(sc.pairs).max(sd.pairs).max(sl.pairs);
                let mut winner = 0;
                let mut best = u32::MAX;
                for (i, &s) in samples.iter().enumerate() {
                    if s.pairs >= rule.strong_pairs && u32::from(s.period) < best {
                        best = u32::from(s.period);
                        winner = i;
                    }
                }
                let chain = samples[winner];
                let direction = DIRECTIONS[winner];
                let mut flags = u8::try_from(winner).expect("four directions");
                if chain.light() {
                    flags |= LIGHT;
                }
                if chain.even() {
                    flags |= EVEN;
                }
                let mut map = MapPixel {
                    pairs,
                    flags,
                    to_start: chain.to_start,
                    to_end: chain.to_end,
                    period: chain.period,
                };
                let agreeing = |(dx, dy): (isize, isize)| {
                    x.checked_add_signed(dx)
                        .filter(|&nx| nx < width)
                        .zip(row.checked_add_signed(dy).filter(|&ny| ny < height))
                        .filter(|&(nx, ny)| {
                            let neighbour = detailed.sample_at(winner, width, nx, ny);
                            neighbour.pairs >= rule.strong_pairs
                                && neighbour.light() == chain.light()
                        })
                };
                let (dx, dy) = across(direction);
                let ordinary = agreeing((dx, dy)).is_some()
                    || rule.dot_pitch.is_some_and(|step| agreeing(step).is_some());
                let [horizontal, vertical] =
                    if dx != 0 && dy != 0 && u32::from(chain.period) < FINE_DIAGONAL_PERIOD {
                        [agreeing((dx, 0)).is_some(), agreeing((0, dy)).is_some()]
                    } else {
                        [ordinary; 2]
                    };
                let agreements = [ordinary, horizontal, vertical]
                    .into_iter()
                    .enumerate()
                    .fold(0, |acc, (index, agrees)| {
                        acc | (u8::from(agrees) * (AGREEING << index))
                    });
                let mut part = Partial {
                    bits: STRONG | agreements,
                    continued_from: (edge_row || x % side == 0)
                        .then(|| agreeing((-dx, -dy)))
                        .flatten()
                        .and_then(|before| tiles.entry((x, row), before))
                        .map_or(0, |entry| {
                            u8::try_from(entry + 1).expect("eight neighbours")
                        }),
                    held: 0,
                };
                if crossing(weak_period(sr), weak_period(sc)) {
                    part.bits |= ROWS_AND_COLUMNS;
                }
                let nearby_d = own_then_beside(x, width)
                    .find_map(|k| weak_period(detailed.sample_at(2, width, k, row)));
                let nearby_l = own_then_beside(x, width)
                    .find_map(|k| weak_period(detailed.sample_at(3, width, k, row)));
                if crossing(nearby_d, nearby_l) {
                    part.bits |= DIAGONALS;
                }
                let tile = tests.of_tile(tile_row * tiles.columns + x / side);
                count_pixel(&mut map, part, tile, rule);
                if let Some(row_out) = of_row.as_deref_mut() {
                    row_out[x] = map;
                }
            }
        }
    }
}

fn read_all(
    planes: [&[ChainSample]; 4],
    width: usize,
    (first_row, start): (usize, usize),
    tiles: Tiles,
    rule: MapRule,
    chunk: &mut [MapPixel],
    tests: &mut BandTiles<TileTests>,
) {
    let height = planes[0].len() / width;
    chunk.fill(MapPixel::default());
    for (row, of_row) in (first_row..).zip(chunk.chunks_exact_mut(width)) {
        let local = row - start;
        let [r, c, d, l] = planes.map(|p| &p[local * width..][..width]);
        let tile_row = row / tiles.side;
        let edge = row % tiles.side == 0 || row % tiles.side + 1 == tiles.side;
        for (tx, pixels) in of_row.chunks_mut(tiles.side).enumerate() {
            let x0 = tx * tiles.side;
            let tile = tests.of_tile(tile_row * tiles.columns + tx);
            for (offset, map) in pixels.iter_mut().enumerate() {
                let x = x0 + offset;
                let pairs = r[x].pairs.max(c[x].pairs).max(d[x].pairs).max(l[x].pairs);
                if pairs < rule.strong_pairs {
                    continue;
                }
                let mut winner = 0;
                let mut best = u32::MAX;
                for (i, &s) in [r[x], c[x], d[x], l[x]].iter().enumerate() {
                    if s.pairs >= rule.strong_pairs && u32::from(s.period) < best {
                        best = u32::from(s.period);
                        winner = i;
                    }
                }
                let direction = DIRECTIONS[winner];
                let plane = planes[winner];
                let mut part = Partial::default();
                read_pixel(
                    (width, plane),
                    (direction, plane[local * width + x]),
                    height,
                    (x, local),
                    (tiles, edge || offset == 0),
                    rule,
                    (map, &mut part),
                    start,
                );
                map.pairs = pairs;
                if crossing(weak_period(r[x]), weak_period(c[x])) {
                    part.bits |= ROWS_AND_COLUMNS;
                }
                let nearby =
                    |p: &[ChainSample]| own_then_beside(x, width).find_map(|k| weak_period(p[k]));
                if crossing(nearby(d), nearby(l)) {
                    part.bits |= DIAGONALS;
                }
                count_pixel(map, part, tile, rule);
            }
        }
    }
}

// A complete interior tile has a one-pixel border in each direction. Read
// the neighbouring positions as parallel slices so each lane selects its
// direction. Each bit in a mask corresponds to one pixel on the row.
#[inline]
fn interior_row(
    planes: &[Vec<u16>; 4],
    first: usize,
    width: usize,
    min_period: u16,
    test: &mut TileTests,
) -> u32 {
    let [rows, cols, right, left] = planes;
    let row = &rows[first..][..16];
    let col = &cols[first..][..16];
    let dr = &right[first..][..16];
    let dl = &left[first..][..16];
    let mut any = 0u16;
    for i in 0..16 {
        any |= row[i] | col[i] | dr[i] | dl[i];
    }
    if any < 32768 {
        return 0;
    }
    let row_next = &rows[first + width..][..16];
    let col_next = &cols[first + 1..][..16];
    let dr_next = &right[first + 1 - width..][..16];
    let dl_next = &left[first + 1 + width..][..16];
    let dr_row = &right[first - width..][..16];
    let dl_row = &left[first + width..][..16];
    let dr_prev = &right[first - 1..][..16];
    let dl_prev = &left[first - 1..][..16];
    let dr_col = &right[first + 1..][..16];
    let dl_col = &left[first + 1..][..16];
    let rank = |x: u16| (x & 0x3fff) | ((!x & 0x8000) >> 1);
    let same = |x: u16, y: u16| (x ^ y) < 16384;
    let near = |v: u16, a: u16, b: u16| {
        if v != 0 {
            v
        } else if a != 0 {
            a
        } else {
            b
        }
    };
    let cross = |v: u16, w: u16| {
        let a = v & 0x3fff;
        let b = w & 0x3fff;
        (v != 0) & (w != 0) & (a.abs_diff(b) <= 16u16.max(a.max(b) >> 2))
    };
    #[inline(always)]
    fn bits(mut f: impl FnMut(usize) -> bool) -> u16 {
        let mut raw = [0u16; 16];
        for i in 0..16 {
            raw[i] = u16::from(f(i));
        }
        let mut mask = 0u16;
        for i in 0..16 {
            mask |= raw[i] << i;
        }
        mask
    }
    let mut best = [0u16; 16];
    for i in 0..16 {
        best[i] = rank(row[i])
            .min(rank(col[i]))
            .min(rank(dr[i]).min(rank(dl[i])));
    }
    let active = bits(|i| best[i] < 16384);
    let fine = active & bits(|i| best[i] >= min_period);
    let use_a = active & bits(|i| rank(row[i]) == best[i]);
    let use_b = (active ^ use_a) & bits(|i| rank(col[i]) == best[i]);
    let use_c = (active ^ use_a ^ use_b) & bits(|i| rank(dr[i]) == best[i]);
    let use_d = active ^ use_a ^ use_b ^ use_c;
    let ordinary = (use_a & bits(|i| same(row[i], row_next[i])))
        | (use_b & bits(|i| same(col[i], col_next[i])))
        | (use_c & bits(|i| same(dr[i], dr_next[i])))
        | (use_d & bits(|i| same(dl[i], dl_next[i])));
    let alt = (use_c | use_d) & bits(|i| best[i] < 64);
    let across = (ordinary & !alt)
        | (alt
            & ((use_c & bits(|i| same(dr[i], dr_col[i])))
                | (use_d & bits(|i| same(dl[i], dl_col[i])))));
    let along = (ordinary & !alt)
        | (alt
            & ((use_c & bits(|i| same(dr[i], dr_row[i])))
                | (use_d & bits(|i| same(dl[i], dl_row[i])))));
    let cross_ab = active & bits(|i| cross(row[i], col[i]));
    let cross_cd = active
        & bits(|i| {
            cross(
                near(dr[i], dr_prev[i], dr_col[i]),
                near(dl[i], dl_prev[i], dl_col[i]),
            )
        });
    test.strong += u64::from(active.count_ones());
    test.rows_and_columns += u64::from(cross_ab.count_ones());
    test.diagonals += u64::from(cross_cd.count_ones());
    test.fine += u64::from(fine.count_ones());
    test.agreeing[0] += u64::from(ordinary.count_ones());
    test.agreeing[1] += u64::from(across.count_ones());
    test.agreeing[2] += u64::from(along.count_ones());
    u32::from(fine)
}

/// Only presence and the dropped areas enter the bounded history. A tile's link to one
/// particular neighbour affects detailed motion tracking but never its acceptance.
pub(super) fn compact_presence(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    rule: MapRule,
    prior: &mut Option<(Vec<TileTests>, Vec<u32>)>,
    dirty: &[bool],
    retain: bool,
) -> (Dropped, u64, Vec<u32>) {
    let [rows, cols, right, left] = planes;
    let n = rows.len();
    let (mut tests, mut presence) = prior.take().unwrap_or_else(|| {
        (
            vec![TileTests::default(); tiles.count()],
            vec![0_u32; n.div_ceil(32)],
        )
    });
    let strong = 1u16 << 15;
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    let height = n / width;
    for row in 0..height {
        let offset = row * width;
        for (tile_col, chunk) in rows[offset..offset + width].chunks(tiles.side).enumerate() {
            let index = row / tiles.side * tiles.columns + tile_col;
            let first = offset + tile_col * tiles.side;
            let test = &mut tests[index];
            if !dirty.is_empty() {
                if !dirty[index] {
                    continue;
                }
                if row % tiles.side == 0 {
                    *test = TileTests::default();
                }
                for p in first..first + chunk.len() {
                    presence[p / 32] &= !(1 << (p % 32));
                }
            }
            if tiles.side == 16
                && width % 16 == 0
                && tile_col != 0
                && tile_col + 1 < tiles.columns
                && row > 0
                && row + 1 < height
                && rule.checkerboards_exempt
            {
                let min_period = (rule.finest / fine_unit).min(16384) as u16;
                let bits = interior_row(planes, first, width, min_period, test);
                presence[first / 32] |= bits << (first % 32);
                continue;
            }
            let mut bits = 0u32;
            for i in 0..chunk.len() {
                let p = first + i;
                bits |= u32::from((rows[p] | cols[p] | right[p] | left[p]) >> 15) << i;
            }
            while bits != 0 {
                let i = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let a = chunk[i];
                let col = tile_col * tiles.side + i;
                let p = offset + col;
                let b = cols[p];
                let c = right[p];
                let d = left[p];

                let mut best = u32::MAX;
                let mut dir = 0;
                for (j, x) in [a, b, c, d].into_iter().enumerate() {
                    let period = u32::from(x & 0x3fff);
                    if (x >= strong) & (period < best) {
                        best = period;
                        dir = j;
                    }
                }
                test.strong += 1;
                if (u64::from(best) + 1) * fine_unit > rule.finest {
                    test.fine += 1;
                    presence[p / 32] |= 1 << (p % 32);
                }
                let selected = &planes[dir];
                let light = selected[p] & (1 << 14);
                let agrees = |q: usize| {
                    let next = selected[q];
                    (next >= strong) & (next & (1 << 14) == light)
                };
                let ordinary = match dir {
                    0 => row + 1 < height && agrees(p + width),
                    1 => col + 1 < width && agrees(p + 1),
                    2 => col + 1 < width && row > 0 && agrees(p + 1 - width),
                    _ => col + 1 < width && row + 1 < height && agrees(p + 1 + width),
                };
                test.agreeing[0] += u64::from(ordinary);
                if dir >= 2 && best < FINE_DIAGONAL_PERIOD {
                    test.agreeing[1] += u64::from(col + 1 < width && agrees(p + 1));
                    test.agreeing[2] += u64::from(if dir == 2 {
                        row > 0 && agrees(p - width)
                    } else {
                        row + 1 < height && agrees(p + width)
                    });
                } else {
                    test.agreeing[1] += u64::from(ordinary);
                    test.agreeing[2] += u64::from(ordinary);
                }
                if rule.checkerboards_exempt {
                    let cross = |one: u16, two: u16| {
                        one != 0 && two != 0 && close(one & 0x3fff, two & 0x3fff)
                    };
                    test.rows_and_columns += u64::from(cross(a, b));
                    let near = |x: u16, plane: &[u16]| {
                        if x != 0 {
                            x
                        } else if col > 0 && plane[p - 1] != 0 {
                            plane[p - 1]
                        } else if col + 1 < width {
                            plane[p + 1]
                        } else {
                            0
                        }
                    };
                    test.diagonals += u64::from(cross(near(c, right), near(d, left)));
                }
            }
        }
    }
    // The final role depends on neighbouring tiles. Preserve every tile before
    // applying the role so a changed neighbour can restore a dropped tile.
    if retain {
        *prior = Some((tests.clone(), presence.clone()));
    }
    let kept: Vec<_> = tests
        .iter()
        .map(|t| (coherent(t), two_directional(t, rule)))
        .collect();
    let mut dropped = Dropped::default();
    let mut mapped = 0;
    for (i, (test, &(coherent, two))) in tests.iter().zip(&kept).enumerate() {
        if test.fine == 0 {
            continue;
        }
        let tile_role = role(i, &tests, &kept, tiles);
        if tile_role == TileRole::Dropped {
            dropped.either += test.fine;
            let row = i / tiles.columns * tiles.side;
            let col = i % tiles.columns * tiles.side;
            for y in row..height.min(row + tiles.side) {
                let first = y * width + col;
                let last = y * width + width.min(col + tiles.side);
                for p in first..last {
                    presence[p / 32] &= !(1 << (p % 32));
                }
            }
        } else {
            mapped += test.fine;
        }
        if !coherent && !matches!(tile_role, TileRole::Edge(_)) {
            dropped.incoherent += test.fine;
        }
        if two {
            dropped.two_directional += test.fine;
        }
    }
    (dropped, mapped, presence)
}

/// Combines per-band tile counts into tile roles and clears pixels in dropped tiles.
fn finish_tile_roles(
    of_bands: &[BandTiles<TileTests>],
    tiles: Tiles,
    rule: MapRule,
    width: usize,
    bands: &Bands,
    out: &mut [MapPixel],
    roles: &mut Vec<TileRole>,
) -> Dropped {
    let mut tests = vec![TileTests::default(); tiles.count()];
    for of_band in of_bands {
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
    if dropped.either == 0 {
        return dropped;
    }
    let needs_clear: Vec<bool> = tests
        .iter()
        .zip(&*roles)
        .map(|(t, &r)| r == TileRole::Dropped && t.fine > 0)
        .collect();
    let side = tiles.side;
    bands.map(out, |first, of_band| {
        let first_row = first / width;
        let rows = of_band.len() / width;
        let tile_range = tiles.of_rows(first_row, rows);
        if !needs_clear[tile_range].iter().any(|&c| c) {
            return;
        }
        for (row, of_row) in (first_row..).zip(of_band.chunks_exact_mut(width)) {
            let row_clear = &needs_clear[(row / side) * tiles.columns..];
            for (tile_col, chunk) in of_row.chunks_mut(side).enumerate() {
                if row_clear[tile_col] {
                    for map in chunk {
                        map.pairs = 0;
                    }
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

/// The place of the last direction in [`DIRECTIONS`], which finishes each pixel.
const LAST: usize = DIRECTIONS.len() - 1;

/// Reads the samples of the direction that `chains` holds on the rows of one band, from row
/// `first_row` on, into their map pixels `of_band` and what they keep, `partial`. The first
/// direction starts every pixel afresh; the last one finishes each pixel and adds its share of
/// the tile tests to `tests`, which only the last one is given. `DIRECTION` is the direction's
/// place in [`DIRECTIONS`], so that each one gets a loop of its own.
///
/// A pixel without a chain in the direction changes nothing in the directions between, and in
/// the last one only when it has a strong chain, whose checkerboard test that direction
/// finishes. Under a rule that counts a chain of no pairs as strong, no pixel is skipped.
/// Finishes each pixel and counts tile tests when the last direction produced
/// zero chains (so no pixel has a diagonal period in the last direction).
fn finish_without_last(
    width: usize,
    first_row: usize,
    tiles: Tiles,
    rule: MapRule,
    (of_band, partial): (&mut [MapPixel], &[Partial]),
    tests: &mut BandTiles<TileTests>,
) {
    let side = tiles.side;
    let rows = of_band
        .chunks_exact_mut(width)
        .zip(partial.chunks_exact(width));
    for (row, (of_row, partial)) in (first_row..).zip(rows) {
        let row_tile = (row / side) * tiles.columns;
        for (tile_col, (map_chunk, partial_chunk)) in of_row
            .chunks_mut(side)
            .zip(partial.chunks(side))
            .enumerate()
        {
            let tile = tests.of_tile(row_tile + tile_col);
            for (map, &part) in map_chunk.iter_mut().zip(partial_chunk) {
                if part.bits & STRONG == 0 {
                    map.pairs = 0;
                } else {
                    count_pixel(map, part, tile, rule);
                }
            }
        }
    }
}

fn read_direction<const DIRECTION: usize>(
    chains: &Chains,
    height: usize,
    first_row: usize,
    tiles: Tiles,
    rule: MapRule,
    (of_band, partial): (&mut [MapPixel], &mut [Partial]),
    mut tests: Option<&mut BandTiles<TileTests>>,
) {
    let direction = DIRECTIONS[DIRECTION];
    let (first, last) = (DIRECTION == 0, DIRECTION == LAST);
    // A chain with fewer pairs changes nothing: one with none, unless the rule asks for none.
    let fewest = rule.strong_pairs.min(1);
    debug_assert_eq!(
        chains.direction(),
        direction,
        "the samples of this direction"
    );
    let width = chains.width();
    if first {
        of_band.fill(MapPixel::default());
        partial.fill(Partial::default());
    }
    let rows = of_band
        .chunks_exact_mut(width)
        .zip(partial.chunks_exact_mut(width));
    for (row, (of_row, partial)) in (first_row..).zip(rows) {
        let samples = &chains.samples()[row * width..][..width];
        let (dx, dy) = across(direction);
        let tile_row = row / tiles.side;
        let crosses_row = row
            .checked_add_signed(-dy)
            .is_some_and(|neighbour| neighbour / tiles.side != tile_row);
        for (tile_column, samples) in samples.chunks(tiles.side).enumerate() {
            let first_column = tile_column * tiles.side;
            let end_column = first_column + samples.len();
            if !samples.iter().any(|c| c.pairs >= fewest) {
                if !last {
                    continue;
                }
                if !partial[first_column..end_column]
                    .iter()
                    .any(|p| p.bits & STRONG != 0)
                {
                    let row_slice = &mut of_row[first_column..end_column];
                    if row_slice.iter().any(|m| m.pairs != 0) {
                        for pixel in row_slice {
                            pixel.pairs = 0;
                        }
                    }
                    continue;
                }
            }
            let mut counts = tests
                .as_deref_mut()
                .map(|tests| tests.of_tile(tile_row * tiles.columns + tile_column));
            for (offset, &chain) in samples.iter().enumerate() {
                let column = first_column + offset;
                if chain.pairs < fewest && !(last && partial[column].bits & STRONG != 0) {
                    if last && of_row[column].pairs != 0 {
                        // The most pairs of a direction without a strong chain.
                        of_row[column].pairs = 0;
                    }
                    continue;
                }
                let at = (column, row);
                read_pixel(
                    (width, chains.samples()),
                    (direction, chain),
                    height,
                    at,
                    (tiles, crosses_row || (dx != 0 && offset == 0)),
                    rule,
                    (&mut of_row[column], &mut partial[column]),
                    0,
                );
                if !last {
                    continue;
                }
                if partial[column].bits & STRONG == 0 {
                    of_row[column].pairs = 0;
                    continue;
                }
                let own = diagonal_period(chains, width, at);
                let down_right = own_then_beside(column, width)
                    .find_map(|column| held(partial[column], HELD_DOWN_RIGHT));
                if crossing(down_right, own) {
                    partial[column].bits |= DIAGONALS;
                }
                if let Some(counts) = counts.as_deref_mut() {
                    count_pixel(&mut of_row[column], partial[column], counts, rule);
                }
            }
        }
    }
}

/// Reads `chain`, the sample of `direction`, which `chains` holds, at the pixel `(column, row)`,
/// into the pixel's map pixel `map` and what it keeps, `partial`.
///
/// The primary direction is the one with the shortest period among those with a strong chain,
/// the first on a tie, so a later direction takes its place only with a shorter period. The
/// neighbours across the stripe lie in the plane of the primary direction, so they are read
/// whenever a direction takes that place, and its agreements replace those of the one before.
#[expect(
    clippy::inline_always,
    reason = "inlined into the loop of each direction, the steps of the other directions drop out: \
              one loop for all four took 5.9% more cycles than four planes on binary noise, \
              one per direction 0.6% fewer"
)]
#[inline(always)]
fn read_pixel(
    (width, samples): (usize, &[ChainSample]),
    (direction, chain): (Direction, ChainSample),
    height: usize,
    (column, row): (usize, usize),
    (tiles, at_tile_edge): (Tiles, bool),
    rule: MapRule,
    (map, partial): (&mut MapPixel, &mut Partial),
    start: usize,
) {
    map.pairs = map.pairs.max(chain.pairs);
    match direction {
        Direction::Rows => hold(partial, HELD_ROWS, weak_period(chain)),
        Direction::Columns => {
            if crossing(held(*partial, HELD_ROWS), weak_period(chain)) {
                partial.bits |= ROWS_AND_COLUMNS;
            }
        }
        Direction::DownRight => hold(partial, HELD_DOWN_RIGHT, weak_period(chain)),
        Direction::DownLeft => {}
    }
    let first_strong = partial.bits & STRONG == 0;
    if chain.pairs < rule.strong_pairs || !(first_strong || chain.period < map.period) {
        return;
    }
    let mut flags = u8::try_from(direction.index()).expect("four directions");
    if chain.light() {
        flags |= LIGHT;
    }
    if chain.even() {
        flags |= EVEN;
    }
    map.flags = flags;
    map.to_start = chain.to_start;
    map.to_end = chain.to_end;
    map.period = chain.period;
    // The pixel `(dx, dy)` away when it is in the frame and its chain agrees with this one.
    let agreeing = |(dx, dy): (isize, isize)| {
        column
            .checked_add_signed(dx)
            .filter(|&column| column < width)
            .zip(row.checked_add_signed(dy).filter(|&row| row < height))
            .filter(|&(column, row)| {
                let neighbour = samples[row * width + column];
                neighbour.pairs >= rule.strong_pairs && neighbour.light() == chain.light()
            })
    };
    // A scan-normal neighbour can lie across a gap in fine turned rows. Their verified
    // pitch offers another neighbour on the row. See docs/adr/0245-follow-the-verified-dot-row-for-coherence.md.
    let (dx, dy) = across(direction);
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
    let agreements = [ordinary, horizontal, vertical]
        .into_iter()
        .enumerate()
        .fold(0, |bits, (index, agrees)| {
            bits | (u8::from(agrees) * (AGREEING << index))
        });
    partial.bits = (partial.bits & !(0b111 * AGREEING)) | STRONG | agreements;
    partial.continued_from = at_tile_edge
        .then(|| agreeing((-dx, -dy)))
        .flatten()
        .and_then(|before| tiles.entry((column, row + start), (before.0, before.1 + start)))
        .map_or(0, |entry| {
            u8::try_from(entry + 1).expect("eight neighbours")
        });
}

/// Whether both periods exist and are close.
fn crossing(one: Option<u16>, other: Option<u16>) -> bool {
    one.zip(other).is_some_and(|(one, other)| close(one, other))
}

/// Keeps `period` in `partial` with the bit `which` until the direction that crosses its own
/// comes.
fn hold(partial: &mut Partial, which: u8, period: Option<u16>) {
    if let Some(period) = period {
        partial.bits |= which;
        partial.held = period;
    }
}

/// The period that `partial` keeps with the bit `which`, if any.
fn held(partial: Partial, which: u8) -> Option<u16> {
    (partial.bits & which != 0).then_some(partial.held)
}

/// Finishes the map pixel `map` from what its pixel kept of the four directions, `partial`, and
/// adds its share of the tile tests to `tile`.
#[inline]
fn count_pixel(map: &mut MapPixel, partial: Partial, tile: &mut TileTests, rule: MapRule) {
    let fine =
        (PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) * (u64::from(map.period) + 1) > rule.finest;
    if !fine {
        map.pairs = 0;
    }
    tile.strong += 1;
    tile.fine += u64::from(fine);
    for (index, count) in tile.agreeing.iter_mut().enumerate() {
        *count += u64::from(partial.bits & (AGREEING << index) != 0);
    }
    if let Some(entry) = usize::from(partial.continued_from).checked_sub(1) {
        tile.continued_from[entry] += 1;
    }
    tile.rows_and_columns += u64::from(partial.bits & ROWS_AND_COLUMNS != 0);
    tile.diagonals += u64::from(partial.bits & DIAGONALS != 0);
}

/// The period of `sample`'s chain when it has [`LEAST_PAIRS`] or more.
fn weak_period(sample: ChainSample) -> Option<u16> {
    (usize::from(sample.pairs) >= LEAST_PAIRS).then_some(sample.period)
}

/// The period of a chain along the diagonal that `chains` holds, through the pixel at
/// `(column, row)`, or else through the pixel to its left, or else to its right, for the
/// checkerboard test.
///
/// Along a diagonal the samples lie 1.41 pixels apart and the lines 0.71 pixels apart, so the
/// lines through the pixels beside it pass nearer than a step along the line. A checkerboard of
/// squares of 2 pixels is one colour along one diagonal through each pixel and changes at every
/// pixel along the other, so each pixel has a chain along one diagonal of its own and along the
/// other through the pixel beside it, see
/// `docs/adr/0209-a-pixel-takes-the-diagonal-chain-of-the-pixel-beside-it-in-the-checkerboard-test.md`.
fn diagonal_period(chains: &Chains, width: usize, (column, row): (usize, usize)) -> Option<u16> {
    own_then_beside(column, width).find_map(|column| weak_period(chains.at(column, row)))
}

/// `column`, then the column to its left and the column to its right, those of them that lie in
/// a frame `width` pixels wide: the order in which the checkerboard test takes a pixel's chain
/// along a diagonal.
fn own_then_beside(column: usize, width: usize) -> impl Iterator<Item = usize> {
    [
        Some(column),
        column.checked_sub(1),
        Some(column + 1).filter(|&next| next < width),
    ]
    .into_iter()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::{
        Dropped, MapPixel, MapRule, NEIGHBOURS, OPPOSITE, SIDES, TileRole, Tiles, close,
        diagonal_period,
    };
    use crate::bands::Bands;
    use crate::pattern::scan::Direction;
    use crate::pattern::scan::{ChainSample, Chains};

    /// The frame map of the chains whose samples of each direction are `planes`, on frames
    /// `width` pixels wide, from [`super::build`].
    fn build(
        width: usize,
        planes: &[Vec<ChainSample>; 4],
        tiles: Tiles,
        rule: MapRule,
        out: &mut [MapPixel],
        roles: &mut Vec<TileRole>,
    ) -> Dropped {
        let mut chains = Chains::new(width, planes[0].len() / width);
        super::build(
            &mut chains,
            |chains, direction| chains.hold(direction, &planes[direction.index()]),
            tiles,
            rule,
            &Bands::new(width),
            out,
            roles,
        )
    }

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
        let planes = [rows.clone(), columns, rows.clone(), rows];
        let mut out = vec![MapPixel::default(); 256];
        let rule = MapRule {
            strong_pairs: 6,
            finest: 835,
            checkerboards_exempt: true,
            dot_pitch: None,
        };
        let dropped = build(
            16,
            &planes,
            Tiles::new(16, 16, 16),
            rule,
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

    /// One tile of 16 x 16 pixels whose rows hold the chains of [`rows_map`] in stripes 4 rows
    /// wide, which continue across, and whose columns hold `columns`, under a rule that asks for
    /// `strong_pairs` pairs.
    fn rows_then(columns: &[ChainSample], strong_pairs: u8) -> (Vec<MapPixel>, Dropped) {
        let rows: Vec<ChainSample> = (0..256_usize)
            .map(|pixel| ChainSample::striped(6, 320, (pixel / 16 / 4).is_multiple_of(2)))
            .collect();
        let none = vec![ChainSample::default(); 256];
        let planes = [rows, columns.to_vec(), none.clone(), none];
        let mut out = vec![MapPixel::default(); 256];
        let rule = MapRule {
            strong_pairs,
            finest: 835,
            checkerboards_exempt: true,
            dot_pitch: None,
        };
        let dropped = build(
            16,
            &planes,
            Tiles::new(16, 16, 16),
            rule,
            &mut out,
            &mut Vec::new(),
        );
        (out, dropped)
    }

    /// Chains of `pairs` pairs and a period of `period` 16ths of a pixel along the columns of a
    /// tile of 16 x 16 pixels, with polarity alternating on every column, so that they do not
    /// continue across.
    fn alternating_columns(pairs: u8, period: u16) -> Vec<ChainSample> {
        (0..256_usize)
            .map(|pixel| ChainSample::striped(pairs, period, (pixel % 16).is_multiple_of(2)))
            .collect()
    }

    #[test]
    fn a_later_direction_takes_the_primary_place_only_with_a_shorter_period() {
        // On a tie the rows stay primary, and their neighbours across agree. The map pixel
        // keeps the most pairs of any direction, the 7 of the columns.
        let (out, dropped) = rows_then(&alternating_columns(7, 320), 6);
        assert_eq!(out[0].primary(), Direction::Rows.index());
        assert_eq!(out[0].pairs, 7);
        assert_eq!(dropped.either, 0);
        // A shorter period along the columns takes the place, and the neighbours of the columns
        // replace those of the rows: none agrees, so the tile is dropped.
        let (out, dropped) = rows_then(&alternating_columns(6, 160), 6);
        assert_eq!(out[0].primary(), Direction::Columns.index());
        assert_eq!(dropped.incoherent, 256);
    }

    #[test]
    fn a_rule_that_asks_for_no_pairs_counts_a_direction_without_chains() {
        // A rule may ask for chains of no pairs. Then the columns, which hold none, are strong
        // with a period of 0 and take the primary place from the rows. A period of 0 is not
        // fine, so the pixel leaves the pattern.
        let (out, dropped) = rows_then(&[ChainSample::default(); 256], 0);
        assert_eq!(out[0].primary(), Direction::Columns.index());
        assert_eq!(out[0].pairs, 0);
        assert_eq!(dropped, Dropped::default());
    }

    #[test]
    fn a_zero_pair_threshold_reads_the_empty_columns_after_striped_rows() {
        use crate::pattern::{band::Band, scan::tests::CRITICAL};
        use crate::viewing_condition::ViewingCondition;

        let width = 64;
        let bands = Bands::new(width);
        let band = Band::new(ViewingCondition::Default, 64, 64);
        let stripes: Vec<_> = (0..width * width)
            .map(|i| {
                if (i % width / 2).is_multiple_of(2) {
                    0
                } else {
                    200 * crate::photometry::LUMINANCE_UNITS_PER_CD_M2
                }
            })
            .collect();
        let mut staged = Vec::new();
        let mut out = vec![MapPixel::default(); stripes.len()];
        super::build(
            &mut Chains::new(width, width),
            |chains, direction| {
                chains.scan(direction, &stripes, CRITICAL, &band, &bands, &mut staged);
            },
            Tiles::new(band.tile, width, width),
            MapRule {
                strong_pairs: 0,
                finest: 835,
                checkerboards_exempt: true,
                dot_pitch: None,
            },
            &bands,
            &mut out,
            &mut Vec::new(),
        );
        let middle = out[width * width / 2 + width / 2];
        assert_eq!(middle.primary(), Direction::Columns.index());
        assert_eq!(middle.pairs, 0);
    }

    /// What one tile of 16 x 16 pixels drops when every pixel has chains of 6 pairs, in stripes 4
    /// rows wide, with a period of 20 pixels along the rows and the columns, and of 40 pixels
    /// along the diagonal down and to the right where `down_right` holds for its column, and
    /// down and to the left elsewhere.
    fn one_diagonal_per_pixel(down_right: impl Fn(usize) -> bool) -> Dropped {
        let chain = |pixel: usize| ChainSample::striped(6, 320, (pixel / 16 / 4).is_multiple_of(2));
        let rows: Vec<ChainSample> = (0..256).map(chain).collect();
        let diagonal = |wanted: bool| -> Vec<ChainSample> {
            (0..256)
                .map(|pixel| {
                    if down_right(pixel % 16) == wanted {
                        // A period of 40 pixels: the period along rows held before cannot
                        // stand in for it.
                        ChainSample::striped(6, 640, (pixel / 16 / 4).is_multiple_of(2))
                    } else {
                        ChainSample::default()
                    }
                })
                .collect()
        };
        let planes = [rows.clone(), rows, diagonal(true), diagonal(false)];
        let rule = MapRule {
            strong_pairs: 6,
            finest: 835,
            checkerboards_exempt: true,
            dot_pitch: None,
        };
        build(
            16,
            &planes,
            Tiles::new(16, 16, 16),
            rule,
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
        // Down and to the right in every third column from the second: the pixels down and to
        // the left find that chain beside them in all columns but the last.
        assert_eq!(
            one_diagonal_per_pixel(|column| column % 3 == 1).two_directional,
            256
        );
        // Down and to the left in every third column from the second: the pixels down and to
        // the right find that chain beside them in all columns but the last, and only 5 of 16
        // columns have one of their own.
        assert_eq!(
            one_diagonal_per_pixel(|column| column % 3 != 1).two_directional,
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
        let period = |column, direction| {
            let mut chains = Chains::new(4, 1);
            let samples = if direction == Direction::DownRight {
                &down_right
            } else {
                &down_left
            };
            chains.hold(direction, samples);
            diagonal_period(&chains, 4, (column, 0))
        };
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
        let planes = [rows, none.clone(), none.clone(), none];
        let mut out = vec![MapPixel::default(); pixels];
        let mut roles = Vec::new();
        let rule = MapRule {
            strong_pairs: 6,
            finest: 835,
            checkerboards_exempt: true,
            dot_pitch: None,
        };
        let dropped = build(
            width,
            &planes,
            Tiles::new(16, width, height),
            rule,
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
