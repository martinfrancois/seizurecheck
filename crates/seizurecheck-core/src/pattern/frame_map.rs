//! The frame map: the four scan directions combined per pixel, then tested per tile.
//!
//! `docs/architecture/pattern-model.md`, section "Frame map", is the design. A pixel's values
//! depend on its own samples, and a tile's tests on its own pixels and their neighbours across
//! the stripes, so the map of a frame depends on that frame alone. The directions come one after
//! the other, and each pixel keeps of them what the tests need, see
//! `docs/adr/0326-the-frame-map-is-built-one-direction-at-a-time.md`.

use core::cmp::{Ordering, Reverse};
use core::ops::Range;

use super::band::{Band, CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use super::scan::{
    BoundLines, Chain, ChainLimits, ChainSample, Chains, DIRECTIONS, Direction, Edge, LEAST_PAIRS,
    OUT_OF_REACH, PERIOD_HIGH_BITS, joined_period, split_period,
};
use super::scan_fast::{self, FastEdge};
use super::scan_q::{self, EdgeQ, PlaneView, RecordedStrongRun};
use crate::bands::{BAND_ROWS, Bands};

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
    /// its chain is even. Bits 4 to 7: bits 16 to 19 of the period.
    flags: u8,
    /// The distance to the first sample of the pixel's stripe in the primary direction,
    /// [`OUT_OF_REACH`](super::scan::OUT_OF_REACH) when it is that far or farther.
    pub(crate) to_start: u16,
    /// The distance to the last sample of that stripe, the same way.
    pub(crate) to_end: u16,
    /// The low 16 bits of the period, see [`Self::period`].
    period_low: u16,
}

const DIRECTION_BITS: u8 = 0b11;
const LIGHT: u8 = 0b100;
const EVEN: u8 = 0b1000;

impl MapPixel {
    /// A pattern pixel of `pairs` pairs, with the direction, light and even bits of `flags`,
    /// `to_start` and `to_end` from the ends of its stripe and a mean period of `period`.
    pub(crate) fn new(pairs: u8, flags: u8, to_start: u16, to_end: u16, period: u32) -> Self {
        let mut pixel = Self {
            pairs,
            ..Self::default()
        };
        pixel.set_stripe(flags, to_start, to_end, period);
        pixel
    }

    /// Sets everything but the pairs, as [`Self::new`] does.
    pub(crate) fn set_stripe(&mut self, flags: u8, to_start: u16, to_end: u16, period: u32) {
        let (period_low, high) = split_period(period);
        self.flags = (flags & !PERIOD_HIGH_BITS) | high;
        self.to_start = to_start;
        self.to_end = to_end;
        self.period_low = period_low;
    }

    /// The primary direction's mean period in 1/16 pixel, rounded down, at most
    /// [`LONGEST_CHAIN_PERIOD`](super::scan::LONGEST_CHAIN_PERIOD).
    pub(crate) fn period(self) -> u32 {
        joined_period(self.period_low, self.flags)
    }

    /// The same pixel with a mean period of `period`.
    #[cfg(test)]
    pub(crate) fn with_period(self, period: u32) -> Self {
        let mut pixel = self;
        pixel.set_stripe(self.flags, self.to_start, self.to_end, period);
        pixel
    }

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
            to_start: u16::from(to_start),
            to_end: u16::from(to_end),
            ..Self::default()
        }
    }

    /// The same pixel `to_start` and `to_end` from the ends of its stripe.
    #[cfg(test)]
    pub(crate) fn reaching(self, to_start: u16, to_end: u16) -> Self {
        Self {
            to_start,
            to_end,
            ..self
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

    /// The rows and the columns of `tile` inside a frame of `width` by `height` pixels.
    fn pixels(self, tile: usize, width: usize, height: usize) -> (Range<usize>, Range<usize>) {
        let row = tile / self.columns * self.side;
        let column = tile % self.columns * self.side;
        (
            row..height.min(row + self.side),
            column..width.min(column + self.side),
        )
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
fn close(a: u32, b: u32) -> bool {
    let difference = a.abs_diff(b);
    let (numerator, denominator) = CHECKERBOARD_PERIOD_TOLERANCE;
    difference <= CHAIN_PERIOD_UNITS.max(numerator * a.max(b) / denominator)
}

/// Whether a chain of mean period `period`, in 1/16 pixel, is no finer than the band whose
/// shortest period is `finest`, in 1/256 pixel. The mean is rounded down, so the test adds the
/// 1/16 back.
fn reaches_band(period: u32, finest: u64) -> bool {
    (PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) * (u64::from(period) + 1) > finest
}

/// The shortest period of the band whose shortest is `finest`, in 1/256 pixel, as the compact
/// samples hold it, in 1/16 pixel: [`reaches_band`] holds from it on.
fn compact_min_period(finest: u64) -> u16 {
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    u16::try_from((finest / fine_unit).min(1 << 14)).expect("at most 16,384")
}

/// The least share of the light pixels, and of the dark ones, that must stay in the pattern on
/// their own around a tile whose masked pixels count, see [`masked_count`].
const SHOWN_SHARE: (u32, u32) = (1, 4);

/// A masked pixel: it has a strong chain along rows and one along columns, one of them in the
/// band and the other finer than it. The finer one is the shorter, so the pixel is too fine to
/// count by itself. Where single rows of upright stripes lie a pixel or two apart, the pixels
/// between the places of an edge are masked: they alternate down the column, and they belong to
/// the stripes along the row all the same, see
/// `docs/adr/0451-pixels-between-shifted-rows-stay-in-their-stripes.md`.
#[derive(Clone, Copy, Debug)]
struct Masked {
    row: usize,
    column: usize,
    /// The map pixel of the chain in the band, with that chain's own pairs.
    stripe: MapPixel,
}

/// The pixels of a tile per direction, rows then columns, and per kind of stripe, dark then
/// light: those that stay in the pattern on their own, and the masked ones.
#[derive(Clone, Copy, Debug, Default)]
struct Shown {
    alone: [[u32; 2]; 2],
    masked: [[u32; 2]; 2],
}

/// Whether the masked pixels of `tile` count, for those of the stripes along rows and along
/// columns: `tile` and the tile on each side of it along the stripes' chain show the light and the
/// dark stripes without them. In rows of dots half a pitch apart every pixel of a dot is masked,
/// and the ground between dots alone makes no stripes. A tile can lie inside one stripe, so the
/// tile alone would miss the other kind.
///
/// `of` counts the pixels of a tile, whether the tile tests keep it or not, and `seen` holds the
/// counts so far.
fn masked_count(
    tile: usize,
    tiles: Tiles,
    seen: &mut Vec<Option<Shown>>,
    of: impl Fn(usize) -> Shown,
) -> [bool; 2] {
    seen.resize(tiles.count(), None);
    let mut shown = |tile: usize| *seen[tile].get_or_insert_with(|| of(tile));
    let own = shown(tile);
    [(1, 0), (0, 1)].map(|(across, down)| {
        let direction = usize::from(down != 0);
        if own.masked[direction] == [0; 2] {
            return false;
        }
        let around = [
            Some(own),
            tiles.beside(tile, (-across, -down)).map(&mut shown),
            tiles.beside(tile, (across, down)).map(&mut shown),
        ];
        let (numerator, denominator) = SHOWN_SHARE;
        (0..2).all(|kind| {
            let sum = |of: fn(&Shown) -> &[[u32; 2]; 2]| -> u32 {
                around
                    .iter()
                    .flatten()
                    .map(|shown| of(shown)[direction][kind])
                    .sum()
            };
            let (alone, masked) = (sum(|shown| &shown.alone), sum(|shown| &shown.masked));
            denominator * alone >= numerator * (alone + masked)
        })
    })
}

/// The map pixel of the chain in the band where one of the strong chains along rows, whose map
/// pixel is `rows`, and along columns, `columns`, lies in it and the other is finer.
fn masked_stripe(rows: MapPixel, columns: ChainSample, finest: u64) -> Option<MapPixel> {
    match (
        reaches_band(rows.period(), finest),
        reaches_band(columns.period(), finest),
    ) {
        (true, false) => Some(rows),
        (false, true) => Some(stripe_of(Direction::Columns, columns)),
        _ => None,
    }
}

/// The map pixel of `chain`, a sample of `direction`, alone.
fn stripe_of(direction: Direction, chain: ChainSample) -> MapPixel {
    let direction = u8::try_from(direction.index()).expect("four directions");
    let light = if chain.light() { LIGHT } else { 0 };
    let even = if chain.even() { EVEN } else { 0 };
    MapPixel::new(
        chain.pairs,
        direction | light | even,
        chain.to_start,
        chain.to_end,
        chain.period(),
    )
}

/// The masked pixels of a frame, read before the columns that `chains` holds join the map `out`,
/// which holds the rows alone.
fn masked_by_columns(
    chains: &Chains,
    rule: MapRule,
    bands: &Bands,
    out: &[MapPixel],
) -> Vec<Masked> {
    let width = bands.width();
    let jobs = bands
        .of(out)
        .zip(bands.of(chains.samples()))
        .enumerate()
        .collect();
    bands
        .run(jobs, |(band, (map, columns))| {
            let first = Bands::first_row(band) * width;
            let mut masked = Vec::new();
            for (offset, (map, column)) in map.iter().zip(columns).enumerate() {
                if map.pairs.min(column.pairs) >= rule.strong_pairs.max(1)
                    && let Some(stripe) = masked_stripe(*map, *column, rule.finest)
                {
                    let pixel = first + offset;
                    masked.push(Masked {
                        row: pixel / width,
                        column: pixel % width,
                        stripe,
                    });
                }
            }
            masked
        })
        .concat()
}

/// Leaves in `masked` the pixels that count, as [`masked_count`] says, for the map `out` of a
/// frame `width` pixels wide whose other pixels are settled.
fn retain_masked_that_count(
    masked: &mut Vec<Masked>,
    tiles: Tiles,
    width: usize,
    out: &[MapPixel],
) {
    if masked.is_empty() {
        return;
    }
    let tile_of = |masked: &Masked| tiles.of(masked.column, masked.row);
    masked.sort_unstable_by_key(tile_of);
    let shown = |tile: usize| {
        let mut shown = Shown::default();
        let first = masked.partition_point(|masked| tile_of(masked) < tile);
        for Masked { stripe, .. } in masked[first..]
            .iter()
            .take_while(|masked| tile_of(masked) == tile)
        {
            shown.masked[stripe.primary()][usize::from(stripe.light())] += 1;
        }
        let (rows, columns) = tiles.pixels(tile, width, out.len() / width);
        for row in rows {
            for pixel in &out[row * width..][columns.clone()] {
                if pixel.pairs != 0 && pixel.primary() < 2 {
                    shown.alone[pixel.primary()][usize::from(pixel.light())] += 1;
                }
            }
        }
        shown
    };
    let mut seen = Vec::new();
    let mut counts = Vec::with_capacity(masked.len());
    for of_tile in masked.chunk_by(|one, other| tile_of(one) == tile_of(other)) {
        let count = masked_count(tile_of(&of_tile[0]), tiles, &mut seen, shown);
        counts.extend(of_tile.iter().map(|masked| count[masked.stripe.primary()]));
    }
    let mut counts = counts.into_iter();
    masked.retain(|_| counts.next() == Some(true));
}

/// Calls `each` with the pixel and the direction in the band, 0 for rows or 1 for columns, of
/// every masked pixel of `tile` in the compact samples `planes`.
fn for_each_compact_masked(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    tile: usize,
    min_period: u16,
    mut each: impl FnMut(usize, usize),
) {
    let strong = 1_u16 << 15;
    let (rows, columns) = tiles.pixels(tile, width, planes[0].len() / width);
    for row in rows {
        let pixels = row * width + columns.start..row * width + columns.end;
        let (along, down) = (&planes[0][pixels.clone()], &planes[1][pixels.clone()]);
        let is_masked = |along: u16, down: u16| {
            along & down & strong != 0
                && (along & 0x3fff >= min_period) != (down & 0x3fff >= min_period)
        };
        // Few tiles hold any, so a row is asked as a whole first.
        if !along
            .iter()
            .zip(down)
            .fold(false, |any, (&along, &down)| any | is_masked(along, down))
        {
            continue;
        }
        for ((pixel, &along), &down) in pixels.zip(along).zip(down) {
            if is_masked(along, down) {
                each(pixel, usize::from(along & 0x3fff < min_period));
            }
        }
    }
}

/// The pixels of `tile` in the compact samples `planes`.
fn compact_shown(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    tile: usize,
    min_period: u16,
) -> Shown {
    let light = |direction: usize, pixel: usize| usize::from(planes[direction][pixel] >> 14 & 1);
    let mut shown = Shown::default();
    for_each_compact_masked(
        planes,
        tiles,
        width,
        tile,
        min_period,
        |pixel, direction| {
            shown.masked[direction][light(direction, pixel)] += 1;
        },
    );
    let (rows, columns) = tiles.pixels(tile, width, planes[0].len() / width);
    for row in rows {
        for pixel in row * width + columns.start..row * width + columns.end {
            // The pixel's direction with the shortest strong period, the first on a tie.
            let primary = (0..4)
                .filter(|&direction| planes[direction][pixel] >= 1 << 15)
                .map(|direction| (planes[direction][pixel] & 0x3fff, direction))
                .min();
            if let Some((period, direction @ 0..2)) = primary
                && period >= min_period
            {
                shown.alone[direction][light(direction, pixel)] += 1;
            }
        }
    }
    shown
}

/// [`masked_count`] for a tile of the compact samples `planes`, or `None` for one without masked
/// pixels.
fn compact_masked_count(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    tile: usize,
    min_period: u16,
    seen: &mut Vec<Option<Shown>>,
) -> Option<[bool; 2]> {
    let mut any = false;
    for_each_compact_masked(planes, tiles, width, tile, min_period, |_, _| any = true);
    any.then(|| {
        masked_count(tile, tiles, seen, |tile| {
            compact_shown(planes, tiles, width, tile, min_period)
        })
    })
}

/// Marks the masked pixels of `tile` that count in `presence`, a bit per pixel, from the compact
/// samples `planes`, and returns how many they are. The tile tests kept the tile.
fn mark_masked_presence(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    tile: usize,
    min_period: u16,
    seen: &mut Vec<Option<Shown>>,
    presence: &mut [u32],
) -> u64 {
    let Some(count) = compact_masked_count(planes, tiles, width, tile, min_period, seen) else {
        return 0;
    };
    let mut marked = 0;
    for_each_compact_masked(
        planes,
        tiles,
        width,
        tile,
        min_period,
        |pixel, direction| {
            if count[direction] {
                presence[pixel / 32] |= 1 << (pixel % 32);
                marked += 1;
            }
        },
    );
    marked
}

/// The tiles whose bits are set in `words`, of `count` tiles.
fn tiles_in(words: &[u64], count: usize) -> impl Iterator<Item = usize> {
    words
        .iter()
        .enumerate()
        .flat_map(|(index, &word)| {
            std::iter::successors(Some(word), |&word| Some(word & word.wrapping_sub(1)))
                .take_while(|&word| word != 0)
                .map(move |word| index * 64 + word.trailing_zeros() as usize)
        })
        .take_while(move |&tile| tile < count)
}

/// Adds to `diff_tiles` the tiles of `surviving_tiles` whose masked pixels count in the compact
/// samples `planes` and not in the map `leader`, or the other way round, and returns how many it
/// added. The stripes of a tile outside `diff_tiles` are the leader's, but whether its masked
/// pixels count depends on the tiles beside it too.
pub(super) fn add_tiles_whose_masked_pixels_differ(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    finest: u64,
    surviving_tiles: &[u64],
    leader: LeaderMapRef<'_>,
    diff_tiles: &mut [u64],
) -> usize {
    let min_period = compact_min_period(finest);
    let height = planes[0].len() / width;
    let starts = match leader {
        LeaderMapRef::Full { .. } => None,
        LeaderMapRef::Bands { band_mask, .. } => {
            Some(band_starts_for_mask(band_mask, width, height).0)
        }
    };
    let in_leader = |pixel: usize| {
        let map = match (leader, &starts) {
            (LeaderMapRef::Bands { active_bands, .. }, Some(starts)) => {
                let band = pixel / width / BAND_ROWS;
                active_bands[starts[band] + pixel - Bands::first_row(band) * width]
            }
            (
                LeaderMapRef::Full { map, .. }
                | LeaderMapRef::Bands {
                    active_bands: map, ..
                },
                _,
            ) => map[pixel],
        };
        map.pairs != 0
    };
    let mut seen = Vec::new();
    let mut added = 0;
    for tile in tiles_in(surviving_tiles, tiles.count()) {
        if diff_tiles[tile / 64] >> (tile % 64) & 1 != 0 {
            continue;
        }
        let Some(count) = compact_masked_count(planes, tiles, width, tile, min_period, &mut seen)
        else {
            continue;
        };
        let mut differs = false;
        for_each_compact_masked(
            planes,
            tiles,
            width,
            tile,
            min_period,
            |pixel, direction| {
                differs |= count[direction] != in_leader(pixel);
            },
        );
        if differs {
            diff_tiles[tile / 64] |= 1 << (tile % 64);
            added += 1;
        }
    }
    added
}

/// Takes the masked pixels that count in the tiles of `surviving_tiles` out of the map `out`,
/// which holds the rows alone. A pixel whose columns lie in the band is left empty, so that
/// [`take_masked_columns`] finds the columns' stripe in it.
fn take_masked_rows(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    surviving_tiles: &[u64],
    min_period: u16,
    out: &mut MapOutput<'_>,
    masked: &mut Vec<Masked>,
) {
    masked.clear();
    let mut seen = Vec::new();
    for tile in tiles_in(surviving_tiles, tiles.count()) {
        let Some(count) = compact_masked_count(planes, tiles, width, tile, min_period, &mut seen)
        else {
            continue;
        };
        for_each_compact_masked(
            planes,
            tiles,
            width,
            tile,
            min_period,
            |pixel, direction| {
                if !count[direction] {
                    return;
                }
                let (row, column) = (pixel / width, pixel % width);
                let of_rows = out.pixel_mut(row, column, width);
                masked.push(Masked {
                    row,
                    column,
                    stripe: *of_rows,
                });
                if direction == 1 {
                    of_rows.pairs = 0;
                }
            },
        );
    }
}

/// Follows [`take_masked_rows`] once the columns are in the map: where they lie in the band, the
/// masked pixel takes their stripe and the map gets back that of the rows, which is shorter.
fn take_masked_columns(width: usize, finest: u64, out: &mut MapOutput<'_>, masked: &mut [Masked]) {
    for masked in masked {
        if !reaches_band(masked.stripe.period(), finest) {
            let of_columns = out.pixel_mut(masked.row, masked.column, width);
            core::mem::swap(of_columns, &mut masked.stripe);
        }
    }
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
    /// In its low four bits, the entry of [`NEIGHBOURS`] that the pixel's neighbour before it
    /// across the stripe lies in, in the primary direction so far, plus one; 0 when there is none
    /// or it lies in the pixel's own tile. In its high four bits, the top four of the 20 bits of
    /// [`Self::held`]'s period.
    continued_from: u8,
    /// The low 16 bits of the period of the pixel's own chain along rows until the columns come,
    /// with [`HELD_ROWS`], then that of its own chain down and to the right until the other
    /// diagonal comes, with [`HELD_DOWN_RIGHT`].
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
    let mut masked = Vec::new();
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
            if direction == Direction::Columns {
                masked = masked_by_columns(chains, rule, bands, out);
            }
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
    finish_tile_roles(band_tests, tiles, rule, &mut masked, bands, out, roles)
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
    if rule.strong_pairs > 0 && detailed.is_empty() {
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
    let masked = bands.run_scratch(
        jobs,
        <[Vec<ChainSample>; 3]>::default,
        |temp, (b, (chunk, tests))| {
            let first_row = crate::bands::Bands::first_row(b);
            let rows = chunk.len() / width;
            tests.reset(tiles, first_row, rows);
            let halo = rule
                .dot_pitch
                .map_or(1, |(_, dy)| dy.unsigned_abs().max(1).min(height));
            let start = first_row.saturating_sub(halo);
            let end = (first_row + rows + halo).min(height);
            let (planes, wrote) =
                detailed.read(width, b, halo, start, end, rule.strong_pairs > 0, temp);
            let mut masked = Vec::new();
            if wrote[0] || wrote[1] || wrote[2] || wrote[3] {
                read_all(
                    planes,
                    wrote,
                    width,
                    (first_row, start),
                    tiles,
                    rule,
                    chunk,
                    (tests, &mut masked),
                );
            } else {
                chunk.fill(MapPixel::default());
            }
            masked
        },
    );
    let mut masked = masked.concat();
    finish_tile_roles(band_tests, tiles, rule, &mut masked, bands, out, roles)
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "planes, active-plane flags, row bounds, tile geometry, map rule, output chunk, tile tests and masked pixels"
)]
fn read_all(
    planes: [&[ChainSample]; 4],
    wrote: [bool; 4],
    width: usize,
    (first_row, start): (usize, usize),
    tiles: Tiles,
    rule: MapRule,
    chunk: &mut [MapPixel],
    (tests, masked): (&mut BandTiles<TileTests>, &mut Vec<Masked>),
) {
    let height = planes[0].len() / width;
    chunk.fill(MapPixel::default());
    let empty_sample = ChainSample::default();
    for (row, of_row) in (first_row..).zip(chunk.chunks_exact_mut(width)) {
        let local = row - start;
        let row_off = local * width;
        let horizontal = if wrote[0] {
            &planes[0][row_off..][..width]
        } else {
            &[]
        };
        let vertical = if wrote[1] {
            &planes[1][row_off..][..width]
        } else {
            &[]
        };
        let down_right = if wrote[2] {
            &planes[2][row_off..][..width]
        } else {
            &[]
        };
        let down_left = if wrote[3] {
            &planes[3][row_off..][..width]
        } else {
            &[]
        };
        let tile_row = row / tiles.side;
        let edge = row % tiles.side == 0 || row % tiles.side + 1 == tiles.side;
        for (tx, pixels) in of_row.chunks_mut(tiles.side).enumerate() {
            let x0 = tx * tiles.side;
            let x1 = x0 + pixels.len();
            let mut tile_max = 0_u8;
            if wrote[0] {
                for &s in &horizontal[x0..x1] {
                    tile_max = tile_max.max(s.pairs);
                }
            }
            if wrote[1] && tile_max < rule.strong_pairs {
                for &s in &vertical[x0..x1] {
                    tile_max = tile_max.max(s.pairs);
                }
            }
            if wrote[2] && tile_max < rule.strong_pairs {
                for &s in &down_right[x0..x1] {
                    tile_max = tile_max.max(s.pairs);
                }
            }
            if wrote[3] && tile_max < rule.strong_pairs {
                for &s in &down_left[x0..x1] {
                    tile_max = tile_max.max(s.pairs);
                }
            }
            if tile_max < rule.strong_pairs {
                continue;
            }
            let tile = tests.of_tile(tile_row * tiles.columns + tx);
            for (offset, map) in pixels.iter_mut().enumerate() {
                let x = x0 + offset;
                let s0 = if wrote[0] {
                    horizontal[x]
                } else {
                    empty_sample
                };
                let s1 = if wrote[1] { vertical[x] } else { empty_sample };
                let s2 = if wrote[2] {
                    down_right[x]
                } else {
                    empty_sample
                };
                let s3 = if wrote[3] { down_left[x] } else { empty_sample };
                let pairs = s0.pairs.max(s1.pairs).max(s2.pairs).max(s3.pairs);
                if pairs < rule.strong_pairs {
                    continue;
                }
                if s0.pairs.min(s1.pairs) >= rule.strong_pairs.max(1)
                    && let Some(stripe) =
                        masked_stripe(stripe_of(Direction::Rows, s0), s1, rule.finest)
                {
                    masked.push(Masked {
                        row,
                        column: x,
                        stripe,
                    });
                }
                let mut winner = 0;
                let mut best = u32::MAX;
                for (i, &s) in [s0, s1, s2, s3].iter().enumerate() {
                    if s.pairs >= rule.strong_pairs && s.period() < best {
                        best = s.period();
                        winner = i;
                    }
                }
                let direction = DIRECTIONS[winner];
                let plane = planes[winner];
                let mut part = Partial::default();
                read_pixel(
                    (width, plane),
                    (direction, plane[row_off + x]),
                    (height, start),
                    (x, local),
                    (tiles, edge || offset == 0),
                    rule,
                    (map, &mut part),
                );
                map.pairs = pairs;
                if rule.checkerboards_exempt {
                    if wrote[0] && wrote[1] && crossing(weak_period(s0), weak_period(s1)) {
                        part.bits |= ROWS_AND_COLUMNS;
                    }
                    if wrote[2] && wrote[3] {
                        let nearby = |p: &[ChainSample]| {
                            own_then_beside(x, width).find_map(|k| weak_period(p[k]))
                        };
                        if crossing(nearby(down_right), nearby(down_left)) {
                            part.bits |= DIAGONALS;
                        }
                    }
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
    #[inline]
    fn bits(mut test: impl FnMut(usize) -> bool) -> u16 {
        let raw = core::array::from_fn::<_, 16, _>(|index| u16::from(test(index)));
        let mut mask = 0_u16;
        for (index, bit) in raw.into_iter().enumerate() {
            mask |= bit << index;
        }
        mask
    }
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
    let down_right_next = &right[first + 1 - width..][..16];
    let down_left_next = &left[first + 1 + width..][..16];
    let down_right_row = &right[first - width..][..16];
    let down_left_row = &left[first + width..][..16];
    let down_right_prev = &right[first - 1..][..16];
    let down_left_prev = &left[first - 1..][..16];
    let down_right_col = &right[first + 1..][..16];
    let down_left_col = &left[first + 1..][..16];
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
        #[expect(
            clippy::needless_bitwise_bool,
            reason = "evaluate all sixteen lanes without a branch on each period"
        )]
        {
            (v != 0) & (w != 0) & close(u32::from(a), u32::from(b))
        }
    };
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
        | (use_c & bits(|i| same(dr[i], down_right_next[i])))
        | (use_d & bits(|i| same(dl[i], down_left_next[i])));
    let alt = (use_c | use_d) & bits(|i| u32::from(best[i]) < FINE_DIAGONAL_PERIOD);
    let across = (ordinary & !alt)
        | (alt
            & ((use_c & bits(|i| same(dr[i], down_right_col[i])))
                | (use_d & bits(|i| same(dl[i], down_left_col[i])))));
    let along = (ordinary & !alt)
        | (alt
            & ((use_c & bits(|i| same(dr[i], down_right_row[i])))
                | (use_d & bits(|i| same(dl[i], down_left_row[i])))));
    let cross_ab = active & bits(|i| cross(row[i], col[i]));
    let cross_cd = active
        & bits(|i| {
            cross(
                near(dr[i], down_right_prev[i], down_right_col[i]),
                near(dl[i], down_left_prev[i], down_left_col[i]),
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

#[inline]
fn count_compact_pixel(
    planes: &[Vec<u16>; 4],
    (width, height): (usize, usize),
    (row, col): (usize, usize),
    rule: MapRule,
    fine_unit: u64,
    test: &mut TileTests,
    presence: &mut [u32],
) {
    let pixel = row * width + col;
    let [horizontal, vertical, down_right, down_left] = planes.each_ref().map(|plane| plane[pixel]);
    let strong = 1u16 << 15;
    let mut best = u32::MAX;
    let mut dir = 0;
    for (index, sample) in [horizontal, vertical, down_right, down_left]
        .into_iter()
        .enumerate()
    {
        let period = u32::from(sample & 0x3fff);
        if sample >= strong && period < best {
            best = period;
            dir = index;
        }
    }
    test.strong += 1;
    if (u64::from(best) + 1) * fine_unit > rule.finest {
        test.fine += 1;
        if !presence.is_empty() {
            presence[pixel / 32] |= 1 << (pixel % 32);
        }
    }
    let selected = &planes[dir];
    let light = selected[pixel] & (1 << 14);
    let agrees = |q: usize| {
        let next = selected[q];
        next >= strong && next & (1 << 14) == light
    };
    let ordinary = match dir {
        0 => row + 1 < height && agrees(pixel + width),
        1 => col + 1 < width && agrees(pixel + 1),
        2 => col + 1 < width && row > 0 && agrees(pixel + 1 - width),
        _ => col + 1 < width && row + 1 < height && agrees(pixel + 1 + width),
    };
    test.agreeing[0] += u64::from(ordinary);
    if dir >= 2 && best < FINE_DIAGONAL_PERIOD {
        test.agreeing[1] += u64::from(col + 1 < width && agrees(pixel + 1));
        test.agreeing[2] += u64::from(if dir == 2 {
            row > 0 && agrees(pixel - width)
        } else {
            row + 1 < height && agrees(pixel + width)
        });
    } else {
        test.agreeing[1] += u64::from(ordinary);
        test.agreeing[2] += u64::from(ordinary);
    }
    if rule.checkerboards_exempt {
        let cross = |one: u16, two: u16| {
            one != 0 && two != 0 && close(u32::from(one & 0x3fff), u32::from(two & 0x3fff))
        };
        test.rows_and_columns += u64::from(cross(horizontal, vertical));
        let near = |sample: u16, plane: &[u16]| {
            if sample != 0 {
                sample
            } else if col > 0 && plane[pixel - 1] != 0 {
                plane[pixel - 1]
            } else if col + 1 < width {
                plane[pixel + 1]
            } else {
                0
            }
        };
        test.diagonals += u64::from(cross(
            near(down_right, &planes[2]),
            near(down_left, &planes[3]),
        ));
    }
}

/// Packs 8 `{0, 1}` bytes into an 8-bit mask in 1 multiply + 1 shift (zero carry into bit 56).
#[inline]
fn pack_8_u8(flags: [u8; 8]) -> u32 {
    const PACK8_MUL: u64 = 0x0102_0408_1020_4080;
    (u64::from_le_bytes(flags).wrapping_mul(PACK8_MUL) >> 56) as u32
}

/// Evaluates an entire interior `16×16` tile (where every row has a 1-pixel border in all 4
/// directions) using baseline-SSE2 `i16` lane ops (`pminsw`, `pcmpeqw`, `pcmpgtw`, `paddb`)
/// and `[u8; 16]` per-lane accumulators reduced ONCE per tile (zero `bits()`, zero per-row popcnt).
#[inline]
#[expect(
    clippy::cast_possible_wrap,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "branchless 16-lane SSE2 auto-vectorized i16 arithmetic; rank(x) is in 0..=32767 = i16::MAX and dr/dl name diagonal planes"
)]
fn interior_tile_16x16(
    planes: &[Vec<u16>; 4],
    r0: usize,
    c0: usize,
    width: usize,
    min_period: u16,
    test: &mut TileTests,
    presence: &mut [u32],
    clear_presence: bool,
) {
    #[inline]
    fn rank_i16(x: u16) -> i16 {
        ((x & 0x3fff) | ((!x & 0x8000) >> 1)) as i16
    }

    #[inline]
    fn same_u8(x: u16, y: u16) -> u8 {
        u8::from((x ^ y) < 16384)
    }

    #[inline]
    fn near_u16(v: u16, a: u16, b: u16) -> u16 {
        if v != 0 {
            v
        } else if a != 0 {
            a
        } else {
            b
        }
    }

    #[inline]
    #[expect(
        clippy::needless_bitwise_bool,
        reason = "branch-free 16-lane checkerboard period check"
    )]
    fn cross_u8(v: u16, w: u16) -> u8 {
        let a = v & 0x3fff;
        let b = w & 0x3fff;
        u8::from((v != 0) & (w != 0) & close(u32::from(a), u32::from(b)))
    }

    let [rows, cols, right, left] = planes;
    let write_presence = !presence.is_empty();
    let min_period_i = min_period.min(16384) as i16;
    let fine_diag_i = i16::try_from(FINE_DIAGONAL_PERIOD).expect("fine diagonal period fits i16");

    let mut c_strong = [0_u8; 16];
    let mut c_fine = [0_u8; 16];
    let mut c_ord = [0_u8; 16];
    let mut c_acr = [0_u8; 16];
    let mut c_alo = [0_u8; 16];
    let mut c_cab = [0_u8; 16];
    let mut c_ccd = [0_u8; 16];

    for row in r0..r0 + 16 {
        let first = row * width + c0;
        if clear_presence && write_presence {
            presence[first / 32] &= !(0xffff_u32 << (first % 32));
        }
        let r_sl: &[u16; 16] = rows[first..first + 16].try_into().unwrap();
        let c_sl: &[u16; 16] = cols[first..first + 16].try_into().unwrap();
        let dr_sl: &[u16; 16] = right[first..first + 16].try_into().unwrap();
        let dl_sl: &[u16; 16] = left[first..first + 16].try_into().unwrap();

        let mut any_r = 0_u16;
        let mut any_c = 0_u16;
        let mut any_dr = 0_u16;
        let mut any_dl = 0_u16;
        for i in 0..16 {
            any_r |= r_sl[i];
            any_c |= c_sl[i];
            any_dr |= dr_sl[i];
            any_dl |= dl_sl[i];
        }
        if (any_r | any_c | any_dr | any_dl) < 32768 {
            continue;
        }

        let mut rr = [0_i16; 16];
        let mut cr = [0_i16; 16];
        let mut drr = [0_i16; 16];
        let mut dlr = [0_i16; 16];
        let mut best = [0_i16; 16];
        let mut active = [0_u8; 16];
        let mut fine = [0_u8; 16];
        let mut use_a = [0_u8; 16];
        let mut use_b = [0_u8; 16];
        let mut use_c = [0_u8; 16];
        let mut use_d = [0_u8; 16];
        let mut any_fine_row = 0_u8;
        let mut any_cd = 0_u8;
        let mut any_a = 0_u8;
        let mut any_b = 0_u8;
        for i in 0..16 {
            let a = rank_i16(r_sl[i]);
            let b = rank_i16(c_sl[i]);
            let c = rank_i16(dr_sl[i]);
            let d = rank_i16(dl_sl[i]);
            let mn = a.min(b).min(c.min(d));
            rr[i] = a;
            cr[i] = b;
            drr[i] = c;
            dlr[i] = d;
            best[i] = mn;
            let act = u8::from(mn < 16384);
            let fn_bit = act & u8::from(mn >= min_period_i);
            let ua = act & u8::from(a == mn);
            let ub = (act ^ ua) & u8::from(b == mn);
            let uc = (act ^ ua ^ ub) & u8::from(c == mn);
            let ud = act ^ ua ^ ub ^ uc;
            active[i] = act;
            fine[i] = fn_bit;
            use_a[i] = ua;
            use_b[i] = ub;
            use_c[i] = uc;
            use_d[i] = ud;
            c_strong[i] += act;
            c_fine[i] += fn_bit;
            any_fine_row |= fn_bit;
            any_a |= ua;
            any_b |= ub;
            any_cd |= uc | ud;
        }

        if write_presence && any_fine_row != 0 {
            let bits = pack_8_u8(fine[0..8].try_into().unwrap())
                | (pack_8_u8(fine[8..16].try_into().unwrap()) << 8);
            presence[first / 32] |= bits << (first % 32);
        }

        let mut ord = [0_u8; 16];
        if any_a != 0 {
            let row_next: &[u16; 16] = rows[first + width..first + width + 16].try_into().unwrap();
            for i in 0..16 {
                ord[i] |= use_a[i] & same_u8(r_sl[i], row_next[i]);
            }
        }
        if any_b != 0 {
            let col_next: &[u16; 16] = cols[first + 1..first + 17].try_into().unwrap();
            for i in 0..16 {
                ord[i] |= use_b[i] & same_u8(c_sl[i], col_next[i]);
            }
        }
        if any_cd != 0 {
            let dr_next: &[u16; 16] = right[first + 1 - width..first + 17 - width]
                .try_into()
                .unwrap();
            let dl_next: &[u16; 16] = left[first + 1 + width..first + 17 + width]
                .try_into()
                .unwrap();
            let dr_col: &[u16; 16] = right[first + 1..first + 17].try_into().unwrap();
            let dl_col: &[u16; 16] = left[first + 1..first + 17].try_into().unwrap();
            let dr_row: &[u16; 16] = right[first - width..first + 16 - width].try_into().unwrap();
            let dl_row: &[u16; 16] = left[first + width..first + 16 + width].try_into().unwrap();
            for i in 0..16 {
                let o = ord[i]
                    | (use_c[i] & same_u8(dr_sl[i], dr_next[i]))
                    | (use_d[i] & same_u8(dl_sl[i], dl_next[i]));
                let alt = (use_c[i] | use_d[i]) & u8::from(best[i] < fine_diag_i);
                let acr = (o & (alt ^ 1))
                    | (alt
                        & ((use_c[i] & same_u8(dr_sl[i], dr_col[i]))
                            | (use_d[i] & same_u8(dl_sl[i], dl_col[i]))));
                let alo = (o & (alt ^ 1))
                    | (alt
                        & ((use_c[i] & same_u8(dr_sl[i], dr_row[i]))
                            | (use_d[i] & same_u8(dl_sl[i], dl_row[i]))));
                c_ord[i] += o;
                c_acr[i] += acr;
                c_alo[i] += alo;
            }
        } else {
            for i in 0..16 {
                let o = ord[i];
                c_ord[i] += o;
                c_acr[i] += o;
                c_alo[i] += o;
            }
        }

        if any_r != 0 && any_c != 0 {
            for i in 0..16 {
                c_cab[i] += active[i] & cross_u8(r_sl[i], c_sl[i]);
            }
        }

        let dr_prev: &[u16; 16] = right[first - 1..first + 15].try_into().unwrap();
        let dl_prev: &[u16; 16] = left[first - 1..first + 15].try_into().unwrap();
        let dr_col: &[u16; 16] = right[first + 1..first + 17].try_into().unwrap();
        let dl_col: &[u16; 16] = left[first + 1..first + 17].try_into().unwrap();
        if (any_dr | dr_prev[0] | dr_col[15]) != 0 && (any_dl | dl_prev[0] | dl_col[15]) != 0 {
            for i in 0..16 {
                c_ccd[i] += active[i]
                    & cross_u8(
                        near_u16(dr_sl[i], dr_prev[i], dr_col[i]),
                        near_u16(dl_sl[i], dl_prev[i], dl_col[i]),
                    );
            }
        }
    }

    let sum16 = |a: [u8; 16]| -> u64 { a.into_iter().map(u64::from).sum() };
    test.strong += sum16(c_strong);
    test.fine += sum16(c_fine);
    test.agreeing[0] += sum16(c_ord);
    test.agreeing[1] += sum16(c_acr);
    test.agreeing[2] += sum16(c_alo);
    test.rows_and_columns += sum16(c_cab);
    test.diagonals += sum16(c_ccd);
}

/// Evaluates one tile `(tile_row, tile_col)` from `planes` into `test` (and optionally
/// `presence`), running tile-outer so all 4 planes for a `16×16` tile stay resident in L1D.
#[inline]
#[expect(
    clippy::too_many_arguments,
    reason = "tile-outer helper over 4 compact planes, geometry, rule, output test and optional presence"
)]
fn eval_compact_tile(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    height: usize,
    tile_row: usize,
    tile_col: usize,
    rule: MapRule,
    fine_unit: u64,
    min_period: u16,
    test: &mut TileTests,
    presence: &mut [u32],
    clear_presence: bool,
) {
    let [rows, cols, right, left] = planes;
    let r0 = tile_row * tiles.side;
    let r1 = height.min(r0 + tiles.side);
    let c0 = tile_col * tiles.side;
    let c1 = width.min(c0 + tiles.side);
    let tile_w = c1 - c0;
    let aligned_16 = tiles.side == 16 && width.is_multiple_of(16);
    let interior_cols =
        aligned_16 && tile_col != 0 && tile_col + 1 < tiles.columns && rule.checkerboards_exempt;
    if interior_cols && r0 > 0 && r0 + 16 < height {
        interior_tile_16x16(
            planes,
            r0,
            c0,
            width,
            min_period,
            test,
            presence,
            clear_presence,
        );
        return;
    }
    let write_presence = !presence.is_empty();
    for row in r0..r1 {
        let first = row * width + c0;
        if clear_presence && write_presence {
            if aligned_16 {
                presence[first / 32] &= !(0xffff_u32 << (first % 32));
            } else {
                for p in first..first + tile_w {
                    presence[p / 32] &= !(1 << (p % 32));
                }
            }
        }
        if interior_cols && row > 0 && row + 1 < height {
            let bits = interior_row(planes, first, width, min_period, test);
            if write_presence {
                presence[first / 32] |= bits << (first % 32);
            }
            continue;
        }
        let mut bits = 0_u32;
        for i in 0..tile_w {
            let p = first + i;
            bits |= u32::from((rows[p] | cols[p] | right[p] | left[p]) >> 15) << i;
        }
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            count_compact_pixel(
                planes,
                (width, height),
                (row, c0 + i),
                rule,
                fine_unit,
                test,
                presence,
            );
        }
    }
}

/// The tile tests of one frame while its planes are drawn, to find the tiles whose weak chains
/// can change the map.
#[derive(Debug, Default)]
pub(super) struct TilesInDoubt {
    tests: Vec<TileTests>,
    kept: Vec<(bool, bool)>,
}

impl TilesInDoubt {
    /// Forgets the tests of the last frame.
    pub(super) fn start(&mut self, tiles: Tiles) {
        self.tests.clear();
        self.tests.resize(tiles.count(), TileTests::default());
    }

    /// Tests the tiles marked in `which` afresh on `planes`.
    pub(super) fn test(
        &mut self,
        planes: &[Vec<u16>; 4],
        tiles: Tiles,
        width: usize,
        rule: MapRule,
        which: &[u64],
    ) {
        let height = planes[0].len() / width;
        let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
        let min_period = compact_min_period(rule.finest);
        for tile in tiles_in(which, tiles.count()) {
            let test = &mut self.tests[tile];
            *test = TileTests::default();
            eval_compact_tile(
                planes,
                tiles,
                width,
                height,
                tile / tiles.columns,
                tile % tiles.columns,
                rule,
                fine_unit,
                min_period,
                test,
                &mut [],
                false,
            );
        }
    }

    /// The tested tiles that hold pixels in the band, as bits in `words` words, and how many
    /// such pixels they hold.
    pub(super) fn fine(&self, words: usize) -> (Vec<u64>, u64) {
        let mut tiles = vec![0; words];
        let mut pixels = 0;
        for (tile, test) in self.tests.iter().enumerate() {
            tiles[tile / 64] |= u64::from(test.fine != 0) << (tile % 64);
            pixels += test.fine;
        }
        (tiles, pixels)
    }

    /// The pixels in the band that the tile tests drop in the tiles marked in `which`, and in
    /// `stay` the tiles that stay.
    ///
    /// With `rule` exempting no checkerboards, `stay` holds every tile that can stay whatever
    /// the weak chains are: they decide only whether a tile is two-directional. That can take a
    /// tile away, and with it the edge tiles beside it, but never add one. So the weak chains of
    /// all other tiles change neither the map nor the dropped pixels, and the pixels returned
    /// are the fewest that can be dropped.
    pub(super) fn dropped(
        &mut self,
        tiles: Tiles,
        rule: MapRule,
        which: &[u64],
        stay: &mut Vec<u64>,
    ) -> u64 {
        self.kept.clear();
        self.kept.extend(
            self.tests
                .iter()
                .map(|test| (coherent(test), two_directional(test, rule))),
        );
        stay.clear();
        stay.resize(which.len(), 0);
        let mut dropped = 0;
        for tile in tiles_in(which, tiles.count()) {
            let fine = self.tests[tile].fine;
            if fine == 0 {
                continue;
            }
            if role(tile, &self.tests, &self.kept, tiles) == TileRole::Dropped {
                dropped += fine;
            } else {
                stay[tile / 64] |= 1 << (tile % 64);
            }
        }
        dropped
    }
}

/// Returns `true` iff `tile_index` has at least one strong fine pixel and satisfies `coherent`
/// using ONLY the strong runs (`value >= 32768`) in `planes` (weak runs are never read).
pub(super) fn compact_tile_is_coherent(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    rule: MapRule,
    tile_index: usize,
) -> bool {
    let height = planes[0].len() / width;
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    let min_period = compact_min_period(rule.finest);
    let tile_row = tile_index / tiles.columns;
    let tile_col = tile_index % tiles.columns;
    let mut test = TileTests::default();
    let strong_only_rule = MapRule {
        checkerboards_exempt: false,
        ..rule
    };
    eval_compact_tile(
        planes,
        tiles,
        width,
        height,
        tile_row,
        tile_col,
        strong_only_rule,
        fine_unit,
        min_period,
        &mut test,
        &mut [],
        false,
    );
    test.fine > 0 && coherent(&test)
}

/// Returns `true` iff at least one fine pixel survives tile coherence/two-directional filtering.
///
/// By [`role`], a tile can be `TileRole::Edge` only if an adjacent tile is `TileRole::Pattern`
/// with `fine > 0`. Therefore `∃ surviving pixel ⟺ ∃ tile t: fine > 0 && coherent(t) &&
/// !two_directional(t)`, allowing immediate early exit on the very first qualifying fine tile
/// with zero `presence` allocation or neighbor scan.
pub(super) fn compact_has_any_pattern(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    rule: MapRule,
    fine_mask: &[u64],
) -> bool {
    let height = planes[0].len() / width;
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    let min_period = compact_min_period(rule.finest);
    let tile_count = tiles.count();
    for (wi, &word) in fine_mask.iter().enumerate() {
        let mut m = word;
        while m != 0 {
            let bit = m.trailing_zeros() as usize;
            m &= m - 1;
            let index = wi * 64 + bit;
            if index >= tile_count {
                break;
            }
            let tile_row = index / tiles.columns;
            let tile_col = index % tiles.columns;
            let mut test = TileTests::default();
            eval_compact_tile(
                planes,
                tiles,
                width,
                height,
                tile_row,
                tile_col,
                rule,
                fine_unit,
                min_period,
                &mut test,
                &mut [],
                false,
            );
            if test.fine > 0 && coherent(&test) && !two_directional(&test, rule) {
                return true;
            }
        }
    }
    false
}

/// Only presence and the dropped areas enter the bounded history. A tile's link to one
/// particular neighbour affects detailed motion tracking but never its acceptance.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "4 compact planes, tile geometry, rule, prior cache, dirty/fine masks and retain flag"
)]
pub(super) fn compact_presence(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    rule: MapRule,
    prior: &mut Option<(Vec<TileTests>, Vec<u32>)>,
    dirty: &[bool],
    fine_mask: Option<&[u64]>,
    retain: bool,
) -> (Dropped, u64, Vec<u32>) {
    let [rows, ..] = planes;
    let n = rows.len();
    let (mut tests, mut presence) = prior.take().unwrap_or_else(|| {
        (
            vec![TileTests::default(); tiles.count()],
            vec![0_u32; n.div_ceil(32)],
        )
    });
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    let min_period = compact_min_period(rule.finest);
    let height = n / width;
    let tile_count = tiles.count();
    if !dirty.is_empty() {
        for (index, &is_dirty) in dirty.iter().enumerate() {
            if !is_dirty {
                continue;
            }
            let tile_row = index / tiles.columns;
            let tile_col = index % tiles.columns;
            let test = &mut tests[index];
            *test = TileTests::default();
            eval_compact_tile(
                planes,
                tiles,
                width,
                height,
                tile_row,
                tile_col,
                rule,
                fine_unit,
                min_period,
                test,
                &mut presence,
                true,
            );
        }
    } else if let Some(fm) = fine_mask {
        for (wi, &word) in fm.iter().enumerate() {
            let mut m = word;
            while m != 0 {
                let bit = m.trailing_zeros() as usize;
                m &= m - 1;
                let index = wi * 64 + bit;
                if index >= tile_count {
                    break;
                }
                let tile_row = index / tiles.columns;
                let tile_col = index % tiles.columns;
                eval_compact_tile(
                    planes,
                    tiles,
                    width,
                    height,
                    tile_row,
                    tile_col,
                    rule,
                    fine_unit,
                    min_period,
                    &mut tests[index],
                    &mut presence,
                    false,
                );
            }
        }
    } else {
        for (index, test) in tests.iter_mut().enumerate().take(tile_count) {
            let tile_row = index / tiles.columns;
            let tile_col = index % tiles.columns;
            eval_compact_tile(
                planes,
                tiles,
                width,
                height,
                tile_row,
                tile_col,
                rule,
                fine_unit,
                min_period,
                test,
                &mut presence,
                false,
            );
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
    let aligned_16 = tiles.side == 16 && width.is_multiple_of(16);
    let mut dropped = Dropped::default();
    let mut mapped = 0;
    let mut seen = Vec::new();
    for (i, (test, &(coherent, two))) in tests.iter().zip(&kept).enumerate() {
        if test.fine == 0 {
            continue;
        }
        let tile_role = role(i, &tests, &kept, tiles);
        if tile_role == TileRole::Dropped {
            dropped.either += test.fine;
            let row = i / tiles.columns * tiles.side;
            let col = i % tiles.columns * tiles.side;
            if aligned_16 {
                for y in row..height.min(row + tiles.side) {
                    let first = y * width + col;
                    presence[first / 32] &= !(0xffff_u32 << (first % 32));
                }
            } else {
                for y in row..height.min(row + tiles.side) {
                    let first = y * width + col;
                    let last = y * width + width.min(col + tiles.side);
                    for p in first..last {
                        presence[p / 32] &= !(1 << (p % 32));
                    }
                }
            }
        } else {
            mapped += test.fine;
            if test.fine < test.strong {
                mapped += mark_masked_presence(
                    planes,
                    tiles,
                    width,
                    i,
                    min_period,
                    &mut seen,
                    &mut presence,
                );
            }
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

/// Reusable scratch buffers for `compact_roles_and_dropped` and `emit_surviving_map_from_rm_q`.
#[derive(Debug, Default)]
pub(super) struct CompactMapScratch {
    tile_tests: Vec<TileTests>,
    tile_kept: Vec<(bool, bool)>,
    touched_tiles: Vec<usize>,
    tile_tests_retained: bool,
    recheck_bits: Vec<u64>,
    recheck_tiles: Vec<usize>,
    too_fine_tiles: Vec<u64>,
    masked: Vec<Masked>,
    active_lines: [Vec<u64>; 4],
    edges_buf: Vec<Edge>,
    exact_scratch: Vec<FastEdge>,
    runs_buf: Vec<StrongRun>,
    tile_min_pairs: Vec<u8>,
    tile_max_period: Vec<u32>,
}

/// Conservative lower bound on `pairs` and upper bound on `period` already written to every pixel
/// of each surviving tile by earlier directions (`Rows`, `Columns`). Any diagonal run with
/// `pairs <= tile_min_pairs[t]` and `period >= tile_max_period[t]` cannot change any pixel in
/// tile `t` (nor introduce a new too-fine pixel) under [`write_map_pixel`].
#[derive(Clone, Copy)]
struct TileDominance<'a> {
    global_min_pairs: u8,
    global_max_period: u32,
    tile_min_pairs: &'a [u8],
    tile_max_period: &'a [u32],
}

impl TileDominance<'_> {
    #[inline]
    const fn dominates_all(self, pairs: u8, period: u32) -> bool {
        self.global_min_pairs >= pairs && self.global_max_period <= period
    }

    #[inline]
    fn dominates_tile(self, tile: usize, pairs: u8, period: u32) -> bool {
        self.tile_min_pairs[tile] >= pairs && self.tile_max_period[tile] <= period
    }
}

/// Scans surviving tiles in `out` row-by-row to compute [`TileDominance`] before diagonal
/// directions run. Any tile containing a pixel with `pairs == 0` gets `min_pairs = 0`, which
/// never dominates any strong run (`pairs >= 1`).
fn compute_tile_dominance<'a>(
    out: &MapOutput<'_>,
    tiles: Tiles,
    width: usize,
    height: usize,
    surviving_tiles: &[u64],
    min_pairs: &'a mut Vec<u8>,
    max_period: &'a mut Vec<u32>,
) -> TileDominance<'a> {
    let tile_count = tiles.count();
    min_pairs.resize(tile_count, 0);
    max_period.resize(tile_count, u32::MAX);
    let mut global_min = u8::MAX;
    let mut global_max = 0_u32;
    let side = tiles.side;
    let tile_cols = tiles.columns;
    for (wi, &word) in surviving_tiles.iter().enumerate() {
        let mut m = word;
        let base_t = wi * 64;
        while m != 0 {
            let bit = m.trailing_zeros() as usize;
            m &= m - 1;
            let t = base_t + bit;
            if t >= tile_count {
                break;
            }
            let r0 = (t / tile_cols) * side;
            let r1 = height.min(r0 + side);
            let c0 = (t % tile_cols) * side;
            let c1 = width.min(c0 + side);
            let mut t_min = u8::MAX;
            let mut t_max = 0_u32;
            'tile: for row in r0..r1 {
                for px in out.row_range(row, c0, c1, width) {
                    if px.pairs == 0 {
                        t_min = 0;
                        t_max = u32::MAX;
                        break 'tile;
                    }
                    t_min = t_min.min(px.pairs);
                    t_max = t_max.max(px.period());
                }
            }
            min_pairs[t] = t_min;
            max_period[t] = t_max;
            global_min = global_min.min(t_min);
            if t_min > 0 {
                global_max = global_max.max(t_max);
            } else {
                global_max = u32::MAX;
            }
        }
    }
    TileDominance {
        global_min_pairs: global_min,
        global_max_period: global_max,
        tile_min_pairs: min_pairs.as_slice(),
        tile_max_period: max_period.as_slice(),
    }
}

#[derive(Clone, Copy, Debug)]
struct StrongRun {
    start: usize,
    end: usize,
    pairs: u8,
    period: u32,
    even: bool,
}

/// Computes `TileTests::continued_from` on a single tile's border pixels from `planes`, matching
/// `read_all` + `read_pixel` bit-for-bit. Called lazily only when two or more pattern neighbours
/// qualify as an edge tile's parent.
fn tile_continued_from(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    height: usize,
    tile_row: usize,
    tile_col: usize,
) -> [u64; NEIGHBOURS.len()] {
    let mut cf = [0_u64; NEIGHBOURS.len()];
    let r0 = tile_row * tiles.side;
    let r1 = height.min(r0 + tiles.side);
    let c0 = tile_col * tiles.side;
    let c1 = width.min(c0 + tiles.side);
    let strong = 1_u16 << 15;
    for row in r0..r1 {
        let row_edge = row == r0 || row + 1 == r0 + tiles.side;
        let base = row * width;
        for col in c0..c1 {
            if !row_edge && col != c0 {
                continue;
            }
            let p = base + col;
            let samples = [planes[0][p], planes[1][p], planes[2][p], planes[3][p]];
            if (samples[0] | samples[1] | samples[2] | samples[3]) < strong {
                continue;
            }
            let mut best = u32::MAX;
            let mut dir = 0_usize;
            for (idx, s) in samples.into_iter().enumerate() {
                if s >= strong {
                    let per = u32::from(s & 0x3fff);
                    if per < best {
                        best = per;
                        dir = idx;
                    }
                }
            }
            let (dx, dy) = across(DIRECTIONS[dir]);
            if let Some((bcol, brow)) = col
                .checked_add_signed(-dx)
                .filter(|&c| c < width)
                .zip(row.checked_add_signed(-dy).filter(|&r| r < height))
            {
                let q = brow * width + bcol;
                let cur_s = planes[dir][p];
                let prev_s = planes[dir][q];
                if prev_s >= strong
                    && (prev_s & (1 << 14)) == (cur_s & (1 << 14))
                    && let Some(entry) = tiles.entry((col, row), (bcol, brow))
                {
                    cf[entry] += 1;
                }
            }
        }
    }
    cf
}

/// Computes the [`TileRole`] for one tile `t` with `own.fine > 0` from cached `tile_tests` and
/// `tile_kept`, lazily computing [`tile_continued_from`] only when `>= 2` coherent non-checkerboard
/// neighbours qualify as an edge tile's parent.
#[expect(
    clippy::too_many_arguments,
    reason = "tile index, own stats, cached neighbour tables, compact planes and frame geometry"
)]
#[inline]
fn compute_compact_tile_role(
    t: usize,
    own: TileTests,
    is_coherent: bool,
    is_two_dir: bool,
    tile_tests: &[TileTests],
    tile_kept: &[(bool, bool)],
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    height: usize,
) -> TileRole {
    match (is_coherent, is_two_dir) {
        (true, false) => TileRole::Pattern,
        (_, true) => TileRole::Dropped,
        (false, false) => {
            let mut cands = [0_u8; NEIGHBOURS.len()];
            let mut cand_len = 0_usize;
            for (index, neighbour) in tiles.neighbours(t) {
                if tile_tests[neighbour].fine > 0 && tile_kept[neighbour] == (true, false) {
                    let mut block = own;
                    block.add(&tile_tests[neighbour]);
                    if coherent(&block) {
                        cands[cand_len] = u8::try_from(index).expect("eight neighbours");
                        cand_len += 1;
                    }
                }
            }
            match cand_len {
                0 => TileRole::Dropped,
                1 => TileRole::Edge(cands[0]),
                _ => {
                    let cf = tile_continued_from(
                        planes,
                        tiles,
                        width,
                        height,
                        t / tiles.columns,
                        t % tiles.columns,
                    );
                    let best = cands[..cand_len]
                        .iter()
                        .copied()
                        .min_by_key(|&idx| Reverse(cf[usize::from(idx)]))
                        .expect("at least two candidates");
                    TileRole::Edge(best)
                }
            }
        }
    }
}

/// Evaluates only the tiles marked in `fine_mask` from `planes`, writing exact `TileRole`s for
/// every tile with `fine > 0` (`TileRole::Dropped` for tiles with `fine == 0`), exact `Dropped`
/// counts, and the `surviving_tiles` bitmask (`roles[t] != TileRole::Dropped`).
/// When `retain_tests` is `true`, leaves `scratch.tile_tests` and `scratch.tile_kept` populated
/// for a subsequent [`compact_roles_and_dropped_incremental`] call on the same frame.
/// Returns `(dropped, any_surviving)`.
#[expect(
    clippy::too_many_arguments,
    reason = "compact planes, geometry, rule, fine tile mask, output roles/surviving bitmask, retain flag and reusable scratch"
)]
pub(super) fn compact_roles_and_dropped(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    rule: MapRule,
    fine_mask: &[u64],
    roles: &mut Vec<TileRole>,
    surviving_tiles: &mut Vec<u64>,
    scratch: &mut CompactMapScratch,
    retain_tests: bool,
) -> (Dropped, bool) {
    let height = planes[0].len() / width;
    let tile_count = tiles.count();
    let tile_words = tile_count.div_ceil(64);
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    let min_period = compact_min_period(rule.finest);
    if scratch.tile_tests.len() != tile_count {
        scratch.tile_tests.clear();
        scratch.tile_tests.resize(tile_count, TileTests::default());
        scratch.tile_kept.clear();
        scratch.tile_kept.resize(tile_count, (false, false));
        scratch.tile_tests_retained = false;
    } else if scratch.tile_tests_retained {
        for &t in &scratch.touched_tiles {
            scratch.tile_tests[t] = TileTests::default();
            scratch.tile_kept[t] = (false, false);
        }
        scratch.tile_tests_retained = false;
    }
    scratch.touched_tiles.clear();
    for (wi, &word) in fine_mask.iter().enumerate() {
        let mut m = word;
        while m != 0 {
            let bit = m.trailing_zeros() as usize;
            m &= m - 1;
            let index = wi * 64 + bit;
            if index >= tile_count {
                break;
            }
            let tile_row = index / tiles.columns;
            let tile_col = index % tiles.columns;
            let test = &mut scratch.tile_tests[index];
            *test = TileTests::default();
            eval_compact_tile(
                planes,
                tiles,
                width,
                height,
                tile_row,
                tile_col,
                rule,
                fine_unit,
                min_period,
                test,
                &mut [],
                false,
            );
            scratch.tile_kept[index] = (coherent(test), two_directional(test, rule));
            scratch.touched_tiles.push(index);
        }
    }
    roles.resize(tile_count, TileRole::Dropped);
    roles.fill(TileRole::Dropped);
    surviving_tiles.resize(tile_words, 0);
    surviving_tiles.fill(0);
    let mut dropped = Dropped::default();
    let mut any_surviving = false;
    for &t in &scratch.touched_tiles {
        let own = scratch.tile_tests[t];
        if own.fine == 0 {
            continue;
        }
        let (is_coherent, is_two_dir) = scratch.tile_kept[t];
        let tile_role = compute_compact_tile_role(
            t,
            own,
            is_coherent,
            is_two_dir,
            &scratch.tile_tests,
            &scratch.tile_kept,
            planes,
            tiles,
            width,
            height,
        );
        if tile_role == TileRole::Dropped {
            dropped.either += own.fine;
        } else {
            roles[t] = tile_role;
            surviving_tiles[t >> 6] |= 1_u64 << (t & 63);
            any_surviving = true;
        }
        if !is_coherent && !matches!(tile_role, TileRole::Edge(_)) {
            dropped.incoherent += own.fine;
        }
        if is_two_dir {
            dropped.two_directional += own.fine;
        }
    }
    if retain_tests {
        scratch.tile_tests_retained = true;
    } else {
        for &t in &scratch.touched_tiles {
            scratch.tile_tests[t] = TileTests::default();
            scratch.tile_kept[t] = (false, false);
        }
    }
    (dropped, any_surviving)
}

/// Incrementally updates `roles`, `surviving_tiles`, and `dropped` from a leader stage whose
/// `tile_tests` and `tile_kept` were retained in `scratch` (`retain_tests = true`).
/// Re-evaluates `eval_compact_tile` ONLY on tiles marked in `dirty`, and recomputes roles and
/// exact `Dropped` deltas ONLY on `dirty` tiles and their 8-neighbours, matching a full
/// [`compact_roles_and_dropped`] call 100% bit-for-bit.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "incremental Stage-1 tile role and Dropped delta update over dirty tiles and their 8-neighbours"
)]
pub(super) fn compact_roles_and_dropped_incremental(
    planes: &[Vec<u16>; 4],
    tiles: Tiles,
    width: usize,
    rule: MapRule,
    dirty: &[bool],
    roles: &mut [TileRole],
    surviving_tiles: &mut [u64],
    mut dropped: Dropped,
    scratch: &mut CompactMapScratch,
) -> (Dropped, bool) {
    let height = planes[0].len() / width;
    let tile_count = tiles.count();
    let tile_words = tile_count.div_ceil(64);
    debug_assert!(
        scratch.tile_tests_retained
            && scratch.tile_tests.len() == tile_count
            && roles.len() == tile_count
            && surviving_tiles.len() >= tile_words
    );
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    let min_period = compact_min_period(rule.finest);

    scratch.recheck_bits.resize(tile_words, 0);
    scratch.recheck_bits.fill(0);
    scratch.recheck_tiles.clear();
    let mut mark_recheck = |t: usize| {
        let word = &mut scratch.recheck_bits[t >> 6];
        let mask = 1_u64 << (t & 63);
        if (*word & mask) == 0 {
            *word |= mask;
            scratch.recheck_tiles.push(t);
        }
    };
    for (t, &is_dirty) in dirty.iter().enumerate().take(tile_count) {
        if !is_dirty {
            continue;
        }
        mark_recheck(t);
        for (_, n) in tiles.neighbours(t) {
            mark_recheck(n);
        }
    }

    // 1. Subtract old `dropped` contributions of every tile in `dirty ∪ 8-neighbours`.
    for &t in &scratch.recheck_tiles {
        let own = scratch.tile_tests[t];
        if own.fine == 0 {
            continue;
        }
        let (is_coherent, is_two_dir) = scratch.tile_kept[t];
        let old_role = roles[t];
        if old_role == TileRole::Dropped {
            dropped.either -= own.fine;
        }
        if !is_coherent && !matches!(old_role, TileRole::Edge(_)) {
            dropped.incoherent -= own.fine;
        }
        if is_two_dir {
            dropped.two_directional -= own.fine;
        }
    }

    // 2. Re-evaluate `eval_compact_tile` ONLY on tiles whose compact pixels (or 1-px border) changed.
    for (t, &is_dirty) in dirty.iter().enumerate().take(tile_count) {
        if !is_dirty {
            continue;
        }
        let tile_row = t / tiles.columns;
        let tile_col = t % tiles.columns;
        let test = &mut scratch.tile_tests[t];
        *test = TileTests::default();
        eval_compact_tile(
            planes,
            tiles,
            width,
            height,
            tile_row,
            tile_col,
            rule,
            fine_unit,
            min_period,
            test,
            &mut [],
            false,
        );
        scratch.tile_kept[t] = (coherent(test), two_directional(test, rule));
        scratch.touched_tiles.push(t);
    }

    // 3. Recompute roles, `surviving_tiles`, and add new `dropped` contributions for `recheck_tiles`.
    for &t in &scratch.recheck_tiles {
        let own = scratch.tile_tests[t];
        if own.fine == 0 {
            roles[t] = TileRole::Dropped;
            surviving_tiles[t >> 6] &= !(1_u64 << (t & 63));
            continue;
        }
        let (is_coherent, is_two_dir) = scratch.tile_kept[t];
        let tile_role = compute_compact_tile_role(
            t,
            own,
            is_coherent,
            is_two_dir,
            &scratch.tile_tests,
            &scratch.tile_kept,
            planes,
            tiles,
            width,
            height,
        );
        if tile_role == TileRole::Dropped {
            dropped.either += own.fine;
            roles[t] = TileRole::Dropped;
            surviving_tiles[t >> 6] &= !(1_u64 << (t & 63));
        } else {
            roles[t] = tile_role;
            surviving_tiles[t >> 6] |= 1_u64 << (t & 63);
        }
        if !is_coherent && !matches!(tile_role, TileRole::Edge(_)) {
            dropped.incoherent += own.fine;
        }
        if is_two_dir {
            dropped.two_directional += own.fine;
        }
    }

    let any_surviving = surviving_tiles.iter().take(tile_words).any(|&w| w != 0);
    (dropped, any_surviving)
}

/// Borrowed reference to a leader stage's precomputed [`MapPixel`] storage for differential
/// Stage-1 cloning.
#[derive(Clone, Copy)]
pub(super) enum LeaderMapRef<'a> {
    Full {
        band_mask: [u64; 2],
        map: &'a [MapPixel],
    },
    Bands {
        band_mask: [u64; 2],
        active_bands: &'a [MapPixel],
    },
}

fn band_starts_for_mask(mask: [u64; 2], width: usize, height: usize) -> ([usize; 128], usize) {
    let num_bands = height.div_ceil(BAND_ROWS);
    debug_assert!(
        num_bands <= 128,
        "compact band storage requires <= 128 bands"
    );
    let mut band_starts = [0_usize; 128];
    let mut total_pixels = 0_usize;
    for (b, slot) in band_starts.iter_mut().enumerate().take(num_bands) {
        if ((mask[b >> 6] >> (b & 63)) & 1) != 0 {
            *slot = total_pixels;
            let r0 = Bands::first_row(b);
            let rows = (height - r0).min(BAND_ROWS);
            total_pixels += rows * width;
        }
    }
    (band_starts, total_pixels)
}

fn clear_copied_diff_tiles(
    out: &mut MapOutput<'_>,
    tiles: Tiles,
    width: usize,
    height: usize,
    leader_band_mask: [u64; 2],
    next_band_mask: [u64; 2],
    clear_tiles: &[u64],
) {
    let tile_count = tiles.count();
    let num_bands = height.div_ceil(BAND_ROWS);
    let copied_mask = [
        leader_band_mask[0] & next_band_mask[0],
        leader_band_mask[1] & next_band_mask[1],
    ];
    for (wi, &word) in clear_tiles.iter().enumerate() {
        let mut m = word;
        while m != 0 {
            let bit = m.trailing_zeros() as usize;
            m &= m - 1;
            let t = wi * 64 + bit;
            if t >= tile_count {
                break;
            }
            let r0 = (t / tiles.columns) * tiles.side;
            let r1 = height.min(r0 + tiles.side);
            let c0 = (t % tiles.columns) * tiles.side;
            let c1 = width.min(c0 + tiles.side);
            for row in r0..r1 {
                if num_bands <= 128 {
                    let b = row >> 4;
                    if ((copied_mask[b >> 6] >> (b & 63)) & 1) == 0 {
                        continue;
                    }
                }
                out.row_range_mut(row, c0, c1, width)
                    .fill(MapPixel::default());
            }
        }
    }
}

/// Differential compact-band Stage-1 emitter: clones leader's overlapping bands into `buf`,
/// zeros only `clear_tiles`, and runs `emit_surviving_map_into` clipped strictly to
/// `diff_emit_tiles`. Produces 100% bit-exact output relative to
/// [`emit_surviving_bands_from_rm_q_into`].
#[expect(
    clippy::too_many_arguments,
    reason = "differential band clone + clipped surviving-tile emit from pre-scanned rm_q and leader map"
)]
pub(super) fn emit_surviving_bands_diff_from_leader_into(
    lines: &mut BoundLines,
    compact: &[Vec<u16>; 4],
    view: PlaneView<'_>,
    luminance: &[u32],
    width: usize,
    height: usize,
    tiles: Tiles,
    band: &Band,
    rule: MapRule,
    rm_q_mode: (i32, i32, bool),
    leader_map: LeaderMapRef<'_>,
    clear_tiles: &[u64],
    diff_emit_tiles: &[u64],
    any_diff_emit: bool,
    next_band_mask: [u64; 2],
    buf: &mut Vec<MapPixel>,
    scratch: &mut CompactMapScratch,
) {
    let num_bands = height.div_ceil(BAND_ROWS);
    let (s1_starts, total_pixels) = band_starts_for_mask(next_band_mask, width, height);
    if buf.len() < total_pixels {
        buf.resize(total_pixels, MapPixel::default());
    } else {
        buf.truncate(total_pixels);
    }
    let leader_bm = match leader_map {
        LeaderMapRef::Full { band_mask, .. } | LeaderMapRef::Bands { band_mask, .. } => band_mask,
    };
    let leader_starts = match leader_map {
        LeaderMapRef::Bands { band_mask, .. } => {
            Some(band_starts_for_mask(band_mask, width, height).0)
        }
        LeaderMapRef::Full { .. } => None,
    };
    for b in 0..num_bands {
        if ((next_band_mask[b >> 6] >> (b & 63)) & 1) == 0 {
            continue;
        }
        let r0 = Bands::first_row(b);
        let len = (height - r0).min(BAND_ROWS) * width;
        let dst = &mut buf[s1_starts[b]..s1_starts[b] + len];
        if ((leader_bm[b >> 6] >> (b & 63)) & 1) != 0 {
            match leader_map {
                LeaderMapRef::Full { map, .. } => {
                    let src_start = r0 * width;
                    dst.copy_from_slice(&map[src_start..src_start + len]);
                }
                LeaderMapRef::Bands { active_bands, .. } => {
                    let src_start = leader_starts.expect("leader bands starts")[b];
                    dst.copy_from_slice(&active_bands[src_start..src_start + len]);
                }
            }
        } else {
            dst.fill(MapPixel::default());
        }
    }
    let mut out = MapOutput::CompactBands {
        band_starts: &s1_starts,
        buf,
    };
    clear_copied_diff_tiles(
        &mut out,
        tiles,
        width,
        height,
        leader_bm,
        next_band_mask,
        clear_tiles,
    );
    if any_diff_emit {
        emit_surviving_map_into(
            lines,
            compact,
            view,
            luminance,
            width,
            height,
            tiles,
            band,
            rule,
            rm_q_mode,
            diff_emit_tiles,
            &mut out,
            scratch,
        );
    }
}

/// Differential full-frame Stage-1 emitter: clones leader's overlapping bands into `map`, clears
/// dirty pool bands and `clear_tiles`, and runs `emit_surviving_map_into` clipped strictly to
/// `diff_emit_tiles`. Produces 100% bit-exact output relative to [`emit_surviving_map_from_rm_q`].
#[expect(
    clippy::too_many_arguments,
    reason = "differential full-frame clone + clipped surviving-tile emit from pre-scanned rm_q and leader map"
)]
pub(super) fn emit_surviving_map_diff_from_leader_full(
    lines: &mut BoundLines,
    compact: &[Vec<u16>; 4],
    view: PlaneView<'_>,
    luminance: &[u32],
    width: usize,
    height: usize,
    tiles: Tiles,
    band: &Band,
    rule: MapRule,
    rm_q_mode: (i32, i32, bool),
    leader_map: LeaderMapRef<'_>,
    clear_tiles: &[u64],
    diff_emit_tiles: &[u64],
    any_diff_emit: bool,
    prev_band_mask: [u64; 2],
    next_band_mask: [u64; 2],
    map: &mut [MapPixel],
    scratch: &mut CompactMapScratch,
) {
    let num_bands = height.div_ceil(BAND_ROWS);
    let leader_bm = match leader_map {
        LeaderMapRef::Full { band_mask, .. } | LeaderMapRef::Bands { band_mask, .. } => band_mask,
    };
    if num_bands <= 128 {
        let leader_starts = match leader_map {
            LeaderMapRef::Bands { band_mask, .. } => {
                Some(band_starts_for_mask(band_mask, width, height).0)
            }
            LeaderMapRef::Full { .. } => None,
        };
        for b in 0..num_bands {
            let in_s1 = ((next_band_mask[b >> 6] >> (b & 63)) & 1) != 0;
            let in_l = ((leader_bm[b >> 6] >> (b & 63)) & 1) != 0;
            let in_prev = ((prev_band_mask[b >> 6] >> (b & 63)) & 1) != 0;
            let start = Bands::first_row(b) * width;
            let end = (start + BAND_ROWS * width).min(map.len());
            if in_s1 && in_l {
                match leader_map {
                    LeaderMapRef::Full { map: l_map, .. } => {
                        map[start..end].copy_from_slice(&l_map[start..end]);
                    }
                    LeaderMapRef::Bands { active_bands, .. } => {
                        let src_start = leader_starts.expect("leader bands starts")[b];
                        map[start..end]
                            .copy_from_slice(&active_bands[src_start..src_start + (end - start)]);
                    }
                }
            } else if in_prev || in_s1 {
                map[start..end].fill(MapPixel::default());
            }
        }
    } else {
        match leader_map {
            LeaderMapRef::Full { map: l_map, .. } => {
                map.copy_from_slice(l_map);
            }
            LeaderMapRef::Bands { .. } => {
                unreachable!("ActiveBands is only created when num_bands <= 128");
            }
        }
    }
    let mut out = MapOutput::Full(map);
    clear_copied_diff_tiles(
        &mut out,
        tiles,
        width,
        height,
        leader_bm,
        next_band_mask,
        clear_tiles,
    );
    if any_diff_emit {
        emit_surviving_map_into(
            lines,
            compact,
            view,
            luminance,
            width,
            height,
            tiles,
            band,
            rule,
            rm_q_mode,
            diff_emit_tiles,
            &mut out,
            scratch,
        );
    }
}

enum MapOutput<'a> {
    Full(&'a mut [MapPixel]),
    CompactBands {
        band_starts: &'a [usize; 128],
        buf: &'a mut [MapPixel],
    },
}

impl MapOutput<'_> {
    #[inline]
    fn pixel_mut(&mut self, row: usize, col: usize, width: usize) -> &mut MapPixel {
        match self {
            Self::Full(map) => &mut map[row * width + col],
            Self::CompactBands { band_starts, buf } => {
                let idx = band_starts[row >> 4] + (row & 15) * width + col;
                &mut buf[idx]
            }
        }
    }

    #[inline]
    fn row_range(&self, row: usize, c0: usize, c1: usize, width: usize) -> &[MapPixel] {
        match self {
            Self::Full(map) => &map[row * width + c0..row * width + c1],
            Self::CompactBands { band_starts, buf } => {
                let base = band_starts[row >> 4] + (row & 15) * width;
                &buf[base + c0..base + c1]
            }
        }
    }

    #[inline]
    fn row_range_mut(&mut self, row: usize, c0: usize, c1: usize, width: usize) -> &mut [MapPixel] {
        match self {
            Self::Full(map) => &mut map[row * width + c0..row * width + c1],
            Self::CompactBands { band_starts, buf } => {
                let base = band_starts[row >> 4] + (row & 15) * width;
                &mut buf[base + c0..base + c1]
            }
        }
    }

    #[inline]
    fn slice_and_start(
        &mut self,
        row: usize,
        col: usize,
        width: usize,
    ) -> (&mut [MapPixel], usize) {
        match self {
            Self::Full(map) => (map, row * width + col),
            Self::CompactBands { band_starts, buf } => {
                (buf, band_starts[row >> 4] + (row & 15) * width + col)
            }
        }
    }
}

#[inline]
fn write_map_pixel(
    cur: &mut MapPixel,
    pairs: u8,
    flags: u8,
    to_start: u16,
    to_end: u16,
    period: impl Into<u32>,
) {
    let period = period.into();
    if cur.pairs == 0 {
        *cur = MapPixel::new(pairs, flags, to_start, to_end, period);
    } else {
        cur.pairs = cur.pairs.max(pairs);
        if period < cur.period() {
            cur.set_stripe(flags, to_start, to_end, period);
        }
    }
}

/// Emits every strong run in `runs` along `line` (in direction `dir`) clipped tile-by-tile to
/// `surviving_tiles` with zero per-pixel integer divisions and records every surviving tile that
/// received a too-fine pixel (`(period + 1) * fine_unit <= finest`) in `too_fine_tiles`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "tile-clipped zero-division MapPixel emission specialized across all 4 scan directions"
)]
fn emit_line_runs_clipped(
    dir: Direction,
    di: usize,
    line: super::scan::Line,
    edges: &[Edge],
    runs: &[StrongRun],
    width: usize,
    tiles: Tiles,
    surviving_tiles: &[u64],
    fine_unit: u64,
    finest: u64,
    out: &mut MapOutput<'_>,
    too_fine_tiles: &mut [u64],
    any_too_fine_tile: &mut bool,
) {
    let dir_bits = u8::try_from(di).expect("four directions");
    let side = tiles.side;
    let side_is_16 = side == 16;
    let tile_cols = tiles.columns;
    let linear_in_tile = side_is_16 || matches!(out, MapOutput::Full(_));

    match dir {
        Direction::Rows => {
            let tile_row_base = (if side_is_16 {
                line.row >> 4
            } else {
                line.row / side
            }) * tile_cols;
            for &run in runs {
                let even_bit = if run.even { EVEN } else { 0 };
                let run_too_fine = (u64::from(run.period) + 1) * fine_unit <= finest;
                for stripe in run.start..run.end {
                    let (from, to) = (edges[stripe].at, edges[stripe + 1].at);
                    let flags = dir_bits | if edges[stripe].rising { LIGHT } else { 0 } | even_bit;
                    let span_len = to - from;
                    let mut pos = from;
                    let mut tc = if side_is_16 { pos >> 4 } else { pos / side };
                    let mut next_edge = (tc + 1) * side;
                    while pos < to {
                        let chunk_end = to.min(next_edge);
                        let t = tile_row_base + tc;
                        if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0 {
                            if run_too_fine {
                                too_fine_tiles[t >> 6] |= 1_u64 << (t & 63);
                                *any_too_fine_tile = true;
                            }
                            let base_off = pos - from;
                            let slice = out.row_range_mut(line.row, pos, chunk_end, width);
                            for (k, cur) in slice.iter_mut().enumerate() {
                                let offset = base_off + k;
                                let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                let to_end =
                                    u16::try_from(span_len - 1 - offset).unwrap_or(OUT_OF_REACH);
                                write_map_pixel(
                                    cur, run.pairs, flags, to_start, to_end, run.period,
                                );
                            }
                        }
                        pos = chunk_end;
                        tc += 1;
                        next_edge += side;
                    }
                }
            }
        }
        Direction::Columns => {
            let tile_col = if side_is_16 {
                line.column >> 4
            } else {
                line.column / side
            };
            for &run in runs {
                let even_bit = if run.even { EVEN } else { 0 };
                let run_too_fine = (u64::from(run.period) + 1) * fine_unit <= finest;
                for stripe in run.start..run.end {
                    let (from, to) = (edges[stripe].at, edges[stripe + 1].at);
                    let flags = dir_bits | if edges[stripe].rising { LIGHT } else { 0 } | even_bit;
                    let span_len = to - from;
                    let mut pos = from;
                    let mut tr = if side_is_16 { pos >> 4 } else { pos / side };
                    let mut next_edge = (tr + 1) * side;
                    while pos < to {
                        let chunk_end = to.min(next_edge);
                        let t = tr * tile_cols + tile_col;
                        if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0 {
                            if run_too_fine {
                                too_fine_tiles[t >> 6] |= 1_u64 << (t & 63);
                                *any_too_fine_tile = true;
                            }
                            if linear_in_tile {
                                let (buf, mut idx) = out.slice_and_start(pos, line.column, width);
                                for row in pos..chunk_end {
                                    let offset = row - from;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    write_map_pixel(
                                        &mut buf[idx],
                                        run.pairs,
                                        flags,
                                        to_start,
                                        to_end,
                                        run.period,
                                    );
                                    idx += width;
                                }
                            } else {
                                for row in pos..chunk_end {
                                    let offset = row - from;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    let cur = out.pixel_mut(row, line.column, width);
                                    write_map_pixel(
                                        cur, run.pairs, flags, to_start, to_end, run.period,
                                    );
                                }
                            }
                        }
                        pos = chunk_end;
                        tr += 1;
                        next_edge += side;
                    }
                }
            }
        }
        Direction::DownRight => {
            let stride = width + 1;
            for &run in runs {
                let even_bit = if run.even { EVEN } else { 0 };
                let run_too_fine = (u64::from(run.period) + 1) * fine_unit <= finest;
                for stripe in run.start..run.end {
                    let (from, to) = (edges[stripe].at, edges[stripe + 1].at);
                    let flags = dir_bits | if edges[stripe].rising { LIGHT } else { 0 } | even_bit;
                    let span_len = to - from;
                    let mut pos = from;
                    while pos < to {
                        let row = line.row + pos;
                        let col = line.column + pos;
                        let (tr, tc, step) = if side_is_16 {
                            let tr = row >> 4;
                            let tc = col >> 4;
                            let step = (to - pos).min(16 - (row & 15)).min(16 - (col & 15));
                            (tr, tc, step)
                        } else {
                            let tr = row / side;
                            let tc = col / side;
                            let step_r = side - (row - tr * side);
                            let step_c = side - (col - tc * side);
                            (tr, tc, (to - pos).min(step_r).min(step_c))
                        };
                        let t = tr * tile_cols + tc;
                        if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0 {
                            if run_too_fine {
                                too_fine_tiles[t >> 6] |= 1_u64 << (t & 63);
                                *any_too_fine_tile = true;
                            }
                            let base_off = pos - from;
                            if linear_in_tile {
                                let (buf, mut idx) = out.slice_and_start(row, col, width);
                                for k in 0..step {
                                    let offset = base_off + k;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    write_map_pixel(
                                        &mut buf[idx],
                                        run.pairs,
                                        flags,
                                        to_start,
                                        to_end,
                                        run.period,
                                    );
                                    idx += stride;
                                }
                            } else {
                                for k in 0..step {
                                    let offset = base_off + k;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    let cur = out.pixel_mut(row + k, col + k, width);
                                    write_map_pixel(
                                        cur, run.pairs, flags, to_start, to_end, run.period,
                                    );
                                }
                            }
                        }
                        pos += step;
                    }
                }
            }
        }
        Direction::DownLeft => {
            let stride = width.saturating_sub(1);
            for &run in runs {
                let even_bit = if run.even { EVEN } else { 0 };
                let run_too_fine = (u64::from(run.period) + 1) * fine_unit <= finest;
                for stripe in run.start..run.end {
                    let (from, to) = (edges[stripe].at, edges[stripe + 1].at);
                    let flags = dir_bits | if edges[stripe].rising { LIGHT } else { 0 } | even_bit;
                    let span_len = to - from;
                    let mut pos = from;
                    while pos < to {
                        let row = line.row + pos;
                        let col = line.column - pos;
                        let (tr, tc, step) = if side_is_16 {
                            let tr = row >> 4;
                            let tc = col >> 4;
                            let step = (to - pos).min(16 - (row & 15)).min((col & 15) + 1);
                            (tr, tc, step)
                        } else {
                            let tr = row / side;
                            let tc = col / side;
                            let step_r = side - (row - tr * side);
                            let step_c = (col - tc * side) + 1;
                            (tr, tc, (to - pos).min(step_r).min(step_c))
                        };
                        let t = tr * tile_cols + tc;
                        if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0 {
                            if run_too_fine {
                                too_fine_tiles[t >> 6] |= 1_u64 << (t & 63);
                                *any_too_fine_tile = true;
                            }
                            let base_off = pos - from;
                            if linear_in_tile {
                                let (buf, mut idx) = out.slice_and_start(row, col, width);
                                for k in 0..step {
                                    let offset = base_off + k;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    write_map_pixel(
                                        &mut buf[idx],
                                        run.pairs,
                                        flags,
                                        to_start,
                                        to_end,
                                        run.period,
                                    );
                                    idx += stride;
                                }
                            } else {
                                for k in 0..step {
                                    let offset = base_off + k;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    let cur = out.pixel_mut(row + k, col - k, width);
                                    write_map_pixel(
                                        cur, run.pairs, flags, to_start, to_end, run.period,
                                    );
                                }
                            }
                        }
                        pos += step;
                    }
                }
            }
        }
    }
}

#[inline]
fn recorded_run_even_bit(edges_q: &[EdgeQ], run: RecordedStrongRun) -> u8 {
    const EVEN_TOLERANCE: (usize, usize) = (1, 8);
    let c_first = usize::from(run.c_first);
    let c_last = usize::from(run.c_last);
    if (c_first + 3..=c_last).all(|idx| {
        super::scan::within(
            edges_q[idx].at() - edges_q[idx - 2].at(),
            edges_q[idx - 1].at() - edges_q[idx - 3].at(),
            EVEN_TOLERANCE,
        )
    }) {
        EVEN
    } else {
        0
    }
}

/// Emits every recorded strong run in `runs` along `line` directly from already-refined `EdgeQ`s,
/// clipped tile-by-tile to `surviving_tiles` with zero per-pixel integer divisions and lazy `even`
/// computation (computed at most once per run, only when a stripe intersects a surviving tile).
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "tile-clipped zero-division MapPixel emission directly from recorded EdgeQ strong runs across all 4 directions"
)]
fn emit_line_recorded_runs_clipped(
    dir: Direction,
    di: usize,
    line: super::scan::Line,
    edges_q: &[EdgeQ],
    runs: &[RecordedStrongRun],
    width: usize,
    tiles: Tiles,
    surviving_tiles: &[u64],
    fine_unit: u64,
    finest: u64,
    out: &mut MapOutput<'_>,
    too_fine_tiles: &mut [u64],
    any_too_fine_tile: &mut bool,
    tile_dom: Option<TileDominance<'_>>,
) {
    let dir_bits = u8::try_from(di).expect("four directions");
    let side = tiles.side;
    let side_is_16 = side == 16;
    let tile_cols = tiles.columns;
    let linear_in_tile = side_is_16 || matches!(out, MapOutput::Full(_));

    match dir {
        Direction::Rows => {
            let tile_row_base = (if side_is_16 {
                line.row >> 4
            } else {
                line.row / side
            }) * tile_cols;
            for &run in runs {
                let r_start = usize::from(run.start);
                let r_end = usize::from(run.end);
                let r_from = edges_q[r_start].at();
                let r_to = edges_q[r_end].at();
                if r_from >= r_to {
                    continue;
                }
                let tc0 = if side_is_16 {
                    r_from >> 4
                } else {
                    r_from / side
                };
                let tc1 = if side_is_16 {
                    (r_to - 1) >> 4
                } else {
                    (r_to - 1) / side
                };
                let mut hits = false;
                for tc in tc0..=tc1 {
                    let t = tile_row_base + tc;
                    if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0 {
                        hits = true;
                        break;
                    }
                }
                if !hits {
                    continue;
                }
                let even_bit = recorded_run_even_bit(edges_q, run);
                let run_too_fine = (u64::from(run.period) + 1) * fine_unit <= finest;
                for stripe in r_start..r_end {
                    let (from, to) = (edges_q[stripe].at(), edges_q[stripe + 1].at());
                    let flags =
                        dir_bits | if edges_q[stripe].rising() { LIGHT } else { 0 } | even_bit;
                    let span_len = to - from;
                    let mut pos = from;
                    let mut tc = if side_is_16 { pos >> 4 } else { pos / side };
                    let mut next_edge = (tc + 1) * side;
                    while pos < to {
                        let chunk_end = to.min(next_edge);
                        let t = tile_row_base + tc;
                        if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0 {
                            if run_too_fine {
                                too_fine_tiles[t >> 6] |= 1_u64 << (t & 63);
                                *any_too_fine_tile = true;
                            }
                            let base_off = pos - from;
                            let slice = out.row_range_mut(line.row, pos, chunk_end, width);
                            for (k, cur) in slice.iter_mut().enumerate() {
                                let offset = base_off + k;
                                let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                let to_end =
                                    u16::try_from(span_len - 1 - offset).unwrap_or(OUT_OF_REACH);
                                write_map_pixel(
                                    cur, run.pairs, flags, to_start, to_end, run.period,
                                );
                            }
                        }
                        pos = chunk_end;
                        tc += 1;
                        next_edge += side;
                    }
                }
            }
        }
        Direction::Columns => {
            let tile_col = if side_is_16 {
                line.column >> 4
            } else {
                line.column / side
            };
            for &run in runs {
                let r_start = usize::from(run.start);
                let r_end = usize::from(run.end);
                let r_from = edges_q[r_start].at();
                let r_to = edges_q[r_end].at();
                if r_from >= r_to {
                    continue;
                }
                let tr0 = if side_is_16 {
                    r_from >> 4
                } else {
                    r_from / side
                };
                let tr1 = if side_is_16 {
                    (r_to - 1) >> 4
                } else {
                    (r_to - 1) / side
                };
                let mut hits = false;
                for tr in tr0..=tr1 {
                    let t = tr * tile_cols + tile_col;
                    if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0 {
                        hits = true;
                        break;
                    }
                }
                if !hits {
                    continue;
                }
                let even_bit = recorded_run_even_bit(edges_q, run);
                let run_too_fine = (u64::from(run.period) + 1) * fine_unit <= finest;
                for stripe in r_start..r_end {
                    let (from, to) = (edges_q[stripe].at(), edges_q[stripe + 1].at());
                    let flags =
                        dir_bits | if edges_q[stripe].rising() { LIGHT } else { 0 } | even_bit;
                    let span_len = to - from;
                    let mut pos = from;
                    let mut tr = if side_is_16 { pos >> 4 } else { pos / side };
                    let mut next_edge = (tr + 1) * side;
                    while pos < to {
                        let chunk_end = to.min(next_edge);
                        let t = tr * tile_cols + tile_col;
                        if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0 {
                            if run_too_fine {
                                too_fine_tiles[t >> 6] |= 1_u64 << (t & 63);
                                *any_too_fine_tile = true;
                            }
                            if linear_in_tile {
                                let (buf, mut idx) = out.slice_and_start(pos, line.column, width);
                                for row in pos..chunk_end {
                                    let offset = row - from;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    write_map_pixel(
                                        &mut buf[idx],
                                        run.pairs,
                                        flags,
                                        to_start,
                                        to_end,
                                        run.period,
                                    );
                                    idx += width;
                                }
                            } else {
                                for row in pos..chunk_end {
                                    let offset = row - from;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    let cur = out.pixel_mut(row, line.column, width);
                                    write_map_pixel(
                                        cur, run.pairs, flags, to_start, to_end, run.period,
                                    );
                                }
                            }
                        }
                        pos = chunk_end;
                        tr += 1;
                        next_edge += side;
                    }
                }
            }
        }
        Direction::DownRight => {
            let stride = width + 1;
            for &run in runs {
                let run_period = u32::from(run.period);
                if tile_dom.is_some_and(|dom| dom.dominates_all(run.pairs, run_period)) {
                    continue;
                }
                let r_start = usize::from(run.start);
                let r_end = usize::from(run.end);
                let mut even_bit_opt: Option<u8> = None;
                let run_too_fine = (u64::from(run.period) + 1) * fine_unit <= finest;
                for stripe in r_start..r_end {
                    let (from, to) = (edges_q[stripe].at(), edges_q[stripe + 1].at());
                    let base_flags = dir_bits | if edges_q[stripe].rising() { LIGHT } else { 0 };
                    let span_len = to - from;
                    let mut pos = from;
                    while pos < to {
                        let row = line.row + pos;
                        let col = line.column + pos;
                        let (tr, tc, step) = if side_is_16 {
                            let tr = row >> 4;
                            let tc = col >> 4;
                            let step = (to - pos).min(16 - (row & 15)).min(16 - (col & 15));
                            (tr, tc, step)
                        } else {
                            let tr = row / side;
                            let tc = col / side;
                            let step_r = side - (row - tr * side);
                            let step_c = side - (col - tc * side);
                            (tr, tc, (to - pos).min(step_r).min(step_c))
                        };
                        let t = tr * tile_cols + tc;
                        if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0
                            && !tile_dom
                                .is_some_and(|dom| dom.dominates_tile(t, run.pairs, run_period))
                        {
                            let even_bit = *even_bit_opt
                                .get_or_insert_with(|| recorded_run_even_bit(edges_q, run));
                            let flags = base_flags | even_bit;
                            if run_too_fine {
                                too_fine_tiles[t >> 6] |= 1_u64 << (t & 63);
                                *any_too_fine_tile = true;
                            }
                            let base_off = pos - from;
                            if linear_in_tile {
                                let (buf, mut idx) = out.slice_and_start(row, col, width);
                                for k in 0..step {
                                    let offset = base_off + k;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    write_map_pixel(
                                        &mut buf[idx],
                                        run.pairs,
                                        flags,
                                        to_start,
                                        to_end,
                                        run.period,
                                    );
                                    idx += stride;
                                }
                            } else {
                                for k in 0..step {
                                    let offset = base_off + k;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    let cur = out.pixel_mut(row + k, col + k, width);
                                    write_map_pixel(
                                        cur, run.pairs, flags, to_start, to_end, run.period,
                                    );
                                }
                            }
                        }
                        pos += step;
                    }
                }
            }
        }
        Direction::DownLeft => {
            let stride = width.saturating_sub(1);
            for &run in runs {
                let run_period = u32::from(run.period);
                if tile_dom.is_some_and(|dom| dom.dominates_all(run.pairs, run_period)) {
                    continue;
                }
                let r_start = usize::from(run.start);
                let r_end = usize::from(run.end);
                let mut even_bit_opt: Option<u8> = None;
                let run_too_fine = (u64::from(run.period) + 1) * fine_unit <= finest;
                for stripe in r_start..r_end {
                    let (from, to) = (edges_q[stripe].at(), edges_q[stripe + 1].at());
                    let base_flags = dir_bits | if edges_q[stripe].rising() { LIGHT } else { 0 };
                    let span_len = to - from;
                    let mut pos = from;
                    while pos < to {
                        let row = line.row + pos;
                        let col = line.column - pos;
                        let (tr, tc, step) = if side_is_16 {
                            let tr = row >> 4;
                            let tc = col >> 4;
                            let step = (to - pos).min(16 - (row & 15)).min((col & 15) + 1);
                            (tr, tc, step)
                        } else {
                            let tr = row / side;
                            let tc = col / side;
                            let step_r = side - (row - tr * side);
                            let step_c = (col - tc * side) + 1;
                            (tr, tc, (to - pos).min(step_r).min(step_c))
                        };
                        let t = tr * tile_cols + tc;
                        if ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0
                            && !tile_dom
                                .is_some_and(|dom| dom.dominates_tile(t, run.pairs, run_period))
                        {
                            let even_bit = *even_bit_opt
                                .get_or_insert_with(|| recorded_run_even_bit(edges_q, run));
                            let flags = base_flags | even_bit;
                            if run_too_fine {
                                too_fine_tiles[t >> 6] |= 1_u64 << (t & 63);
                                *any_too_fine_tile = true;
                            }
                            let base_off = pos - from;
                            if linear_in_tile {
                                let (buf, mut idx) = out.slice_and_start(row, col, width);
                                for k in 0..step {
                                    let offset = base_off + k;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    write_map_pixel(
                                        &mut buf[idx],
                                        run.pairs,
                                        flags,
                                        to_start,
                                        to_end,
                                        run.period,
                                    );
                                    idx += stride;
                                }
                            } else {
                                for k in 0..step {
                                    let offset = base_off + k;
                                    let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                                    let to_end = u16::try_from(span_len - 1 - offset)
                                        .unwrap_or(OUT_OF_REACH);
                                    let cur = out.pixel_mut(row + k, col - k, width);
                                    write_map_pixel(
                                        cur, run.pairs, flags, to_start, to_end, run.period,
                                    );
                                }
                            }
                        }
                        pos += step;
                    }
                }
            }
        }
    }
}

/// Emits exact full [`MapPixel`] entries for every surviving tile in `surviving_tiles` directly
/// from `lines.rm_q()`'s already-scanned `EdgeQ` lists into a reusable compact buffer `buf`
/// containing ONLY the bands marked in `next_band_mask` (`num_bands <= 128`).
#[expect(
    clippy::too_many_arguments,
    reason = "emits compact surviving-band MapPixels directly from pre-scanned rm_q and compact planes"
)]
pub(super) fn emit_surviving_bands_from_rm_q_into(
    lines: &mut BoundLines,
    compact: &[Vec<u16>; 4],
    view: PlaneView<'_>,
    luminance: &[u32],
    width: usize,
    height: usize,
    tiles: Tiles,
    band: &Band,
    rule: MapRule,
    rm_q_mode: (i32, i32, bool),
    surviving_tiles: &[u64],
    next_band_mask: [u64; 2],
    buf: &mut Vec<MapPixel>,
    scratch: &mut CompactMapScratch,
) {
    let num_bands = height.div_ceil(BAND_ROWS);
    debug_assert!(
        num_bands <= 128,
        "compact band storage requires <= 128 bands"
    );
    let mut band_starts = [0_usize; 128];
    let mut total_pixels = 0_usize;
    for (b, slot) in band_starts.iter_mut().enumerate().take(num_bands) {
        if ((next_band_mask[b >> 6] >> (b & 63)) & 1) != 0 {
            *slot = total_pixels;
            let r0 = Bands::first_row(b);
            let rows = (height - r0).min(BAND_ROWS);
            total_pixels += rows * width;
        }
    }
    buf.clear();
    buf.resize(total_pixels, MapPixel::default());
    let mut out = MapOutput::CompactBands {
        band_starts: &band_starts,
        buf,
    };
    emit_surviving_map_into(
        lines,
        compact,
        view,
        luminance,
        width,
        height,
        tiles,
        band,
        rule,
        rm_q_mode,
        surviving_tiles,
        &mut out,
        scratch,
    );
}

/// Emits exact full [`MapPixel`] entries for every surviving tile in `surviving_tiles` directly
/// from `lines.rm_q()`'s already-scanned `EdgeQ` lists, clearing only dirty bands of `map`.
/// Produces 100% bit-exact `MapPixel` values on every pixel with `pairs > 0` (and `pairs == 0`
/// everywhere else) relative to `Chains::detailed` + [`build_detailed`].
#[expect(
    clippy::too_many_arguments,
    reason = "emits full MapPixel on surviving tiles directly from pre-scanned rm_q and compact planes"
)]
pub(super) fn emit_surviving_map_from_rm_q(
    lines: &mut BoundLines,
    compact: &[Vec<u16>; 4],
    view: PlaneView<'_>,
    luminance: &[u32],
    width: usize,
    height: usize,
    tiles: Tiles,
    band: &Band,
    rule: MapRule,
    rm_q_mode: (i32, i32, bool),
    surviving_tiles: &[u64],
    prev_band_mask: [u64; 2],
    next_band_mask: [u64; 2],
    map: &mut [MapPixel],
    scratch: &mut CompactMapScratch,
) {
    let num_bands = height.div_ceil(BAND_ROWS);
    if num_bands <= 128 {
        let clear_mask = [
            prev_band_mask[0] | next_band_mask[0],
            prev_band_mask[1] | next_band_mask[1],
        ];
        for b in 0..num_bands {
            if ((clear_mask[b >> 6] >> (b & 63)) & 1) != 0 {
                let start = Bands::first_row(b) * width;
                let end = (start + BAND_ROWS * width).min(map.len());
                map[start..end].fill(MapPixel::default());
            }
        }
    } else {
        map.fill(MapPixel::default());
    }
    let mut out = MapOutput::Full(map);
    emit_surviving_map_into(
        lines,
        compact,
        view,
        luminance,
        width,
        height,
        tiles,
        band,
        rule,
        rm_q_mode,
        surviving_tiles,
        &mut out,
        scratch,
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "shared surviving-tile MapPixel emitter with recorded-run fast path and legacy fallback"
)]
fn emit_surviving_map_into(
    lines: &mut BoundLines,
    compact: &[Vec<u16>; 4],
    view: PlaneView<'_>,
    luminance: &[u32],
    width: usize,
    height: usize,
    tiles: Tiles,
    band: &Band,
    rule: MapRule,
    (change_i, dark_i, use_peer): (i32, i32, bool),
    surviving_tiles: &[u64],
    out: &mut MapOutput<'_>,
    scratch: &mut CompactMapScratch,
) {
    if lines.strong_runs_valid
        && lines.strong_runs_least == rule.strong_pairs
        && lines.strong_runs_band == Some(*band)
        && lines.strong_runs_mode == (change_i, dark_i, use_peer)
    {
        emit_surviving_map_from_recorded_runs(
            lines,
            compact,
            view,
            luminance,
            width,
            height,
            tiles,
            band,
            rule,
            (change_i, dark_i, use_peer),
            surviving_tiles,
            out,
            scratch,
        );
        return;
    }
    emit_surviving_map_legacy_into(
        lines,
        compact,
        view,
        luminance,
        width,
        height,
        tiles,
        band,
        rule,
        (change_i, dark_i, use_peer),
        surviving_tiles,
        out,
        scratch,
    );
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "emits MapPixels straight from compact_planes recorded strong runs + already-refined EdgeQ slices"
)]
fn emit_surviving_map_from_recorded_runs(
    lines: &mut BoundLines,
    compact: &[Vec<u16>; 4],
    view: PlaneView<'_>,
    luminance: &[u32],
    width: usize,
    height: usize,
    tiles: Tiles,
    band: &Band,
    rule: MapRule,
    (change_i, dark_i, use_peer): (i32, i32, bool),
    surviving_tiles: &[u64],
    out: &mut MapOutput<'_>,
    scratch: &mut CompactMapScratch,
) {
    const EVEN_TOLERANCE: (usize, usize) = (1, 8);

    let tile_count = tiles.count();
    let tile_words = tile_count.div_ceil(64);
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    scratch.too_fine_tiles.resize(tile_words, 0);
    scratch.too_fine_tiles.fill(0);
    let mut any_too_fine_tile = false;
    let min_strong_edges = 2 * usize::from(rule.strong_pairs);

    let mut diag_dom_bounds: Option<(u8, u32)> = None;
    for (di, dir) in DIRECTIONS.into_iter().enumerate() {
        match dir {
            Direction::Rows | Direction::DownLeft => {}
            Direction::Columns => take_masked_rows(
                compact,
                tiles,
                width,
                surviving_tiles,
                compact_min_period(rule.finest),
                out,
                &mut scratch.masked,
            ),
            Direction::DownRight => {
                take_masked_columns(width, rule.finest, out, &mut scratch.masked);
            }
        }
        // The masked columns are settled above, so the bounds hold for the map as it is now.
        if di == 2
            && (!lines.active_strong_lines[2].is_empty()
                || !lines.active_strong_lines[3].is_empty())
        {
            let dom = compute_tile_dominance(
                out,
                tiles,
                width,
                height,
                surviving_tiles,
                &mut scratch.tile_min_pairs,
                &mut scratch.tile_max_period,
            );
            diag_dom_bounds = Some((dom.global_min_pairs, dom.global_max_period));
        }
        let limits = ChainLimits::new(dir, band);
        let stride = dir.stride(width);
        let active_len = lines.active_strong_lines[di].len();
        for idx in 0..active_len {
            let line_index = lines.active_strong_lines[di][idx] as usize;
            let (off, cnt) = lines.line_strong_range[di][line_index];
            if cnt == 0 {
                continue;
            }
            let line = lines.all[di][line_index];
            let slot = dir.slot(line_index, width, height);
            if cnt != u16::MAX {
                let rm_q = lines.rm_q();
                let lane_q = rm_q.lane(dir, slot);
                let edges_q: &[EdgeQ] = if use_peer && lane_q.peer_idx != u32::MAX {
                    &rm_q.peer_pool[lane_q.peer_idx as usize].edges
                } else {
                    &lane_q.edges
                };
                let start_idx = off as usize;
                let runs = &lines.strong_runs[di][start_idx..start_idx + usize::from(cnt)];
                let tile_dom = (di >= 2).then_some(diag_dom_bounds).flatten().map(
                    |(global_min_pairs, global_max_period)| TileDominance {
                        global_min_pairs,
                        global_max_period,
                        tile_min_pairs: scratch.tile_min_pairs.as_slice(),
                        tile_max_period: scratch.tile_max_period.as_slice(),
                    },
                );
                emit_line_recorded_runs_clipped(
                    dir,
                    di,
                    line,
                    edges_q,
                    runs,
                    width,
                    tiles,
                    surviving_tiles,
                    fine_unit,
                    rule.finest,
                    out,
                    &mut scratch.too_fine_tiles,
                    &mut any_too_fine_tile,
                    tile_dom,
                );
                continue;
            }

            // Rare single-line fallback (`ambig == true`, `cache.restore`, or index overflow).
            let first = line.pixel(dir, width, 0);
            let (ambig, peer_idx, w_lo, w_hi, p_lo, p_hi) = {
                let rm_q = lines.rm_q();
                let (lane_q, l_lo, l_hi) = rm_q.lane_and_bounds(dir, slot);
                let (wl, wh, pl, ph) = lane_q.final_bounds(l_lo, l_hi, &rm_q.peer_pool);
                (lane_q.ambig, lane_q.peer_idx, wl, wh, pl, ph)
            };
            scratch.edges_buf.clear();
            if ambig {
                let exact_bounds = scan_q::rescan_line_exact_u32(
                    luminance,
                    first,
                    stride,
                    line.length,
                    change_i,
                    dark_i,
                    &mut scratch.exact_scratch,
                );
                if !scan_fast::probe_and_finish_fast(
                    &mut scratch.exact_scratch,
                    luminance,
                    first,
                    stride,
                    line.length,
                    exact_bounds,
                    limits,
                    rule.strong_pairs,
                ) {
                    continue;
                }
                scratch
                    .edges_buf
                    .extend(scratch.exact_scratch.iter().map(|e| Edge {
                        at: e.at(),
                        rising: e.rising(),
                        extreme: 0,
                    }));
            } else {
                let rm_q = lines.rm_q_mut();
                let (edges_q, b_q) = if use_peer && peer_idx != u32::MAX {
                    (&mut rm_q.peer_pool[peer_idx as usize].edges, (p_lo, p_hi))
                } else {
                    let e = &mut rm_q.lane_mut(dir, slot).edges;
                    (e, (w_lo, w_hi))
                };
                let already_finalized = edges_q.last().is_some_and(|e| e.at() == line.length);
                let raw_len = if already_finalized {
                    edges_q.len() - 1
                } else {
                    edges_q.len()
                };
                if raw_len + 1 < min_strong_edges {
                    continue;
                }
                if already_finalized {
                    scan_q::finish_unrefined_q(edges_q, view, first, stride);
                } else if !scan_q::probe_and_finish_q(
                    edges_q,
                    view,
                    first,
                    stride,
                    line.length,
                    b_q,
                    limits,
                    rule.strong_pairs,
                ) {
                    continue;
                }
                scratch.edges_buf.extend(edges_q.iter().map(|e| Edge {
                    at: e.at(),
                    rising: e.rising(),
                    extreme: 0,
                }));
            }
            scratch.runs_buf.clear();
            let mut previous_end = 0_usize;
            let mut previous_pairs = 0_u8;
            let edges = &scratch.edges_buf;
            super::scan::regular_runs(edges, limits, |raw_start, end, cut| {
                let Some(Chain {
                    first: c_first,
                    last: c_last,
                    pairs,
                    period,
                }) = super::scan::in_band(edges, raw_start, end, cut, limits)
                else {
                    return;
                };
                let start = if previous_pairs >= pairs {
                    previous_end.max(raw_start)
                } else {
                    raw_start
                };
                previous_end = end;
                previous_pairs = pairs;
                if start < end {
                    while scratch.runs_buf.last().is_some_and(|p| p.end > start) {
                        let prev = scratch.runs_buf.last_mut().expect("non-empty runs");
                        if prev.start >= start {
                            scratch.runs_buf.pop();
                        } else {
                            prev.end = start;
                            break;
                        }
                    }
                    if pairs >= rule.strong_pairs {
                        let even = (c_first + 3..=c_last).all(|idx| {
                            super::scan::within(
                                edges[idx].at - edges[idx - 2].at,
                                edges[idx - 1].at - edges[idx - 3].at,
                                EVEN_TOLERANCE,
                            )
                        });
                        scratch.runs_buf.push(StrongRun {
                            start,
                            end,
                            pairs,
                            period,
                            even,
                        });
                    }
                }
            });
            if !scratch.runs_buf.is_empty() {
                emit_line_runs_clipped(
                    dir,
                    di,
                    line,
                    &scratch.edges_buf,
                    &scratch.runs_buf,
                    width,
                    tiles,
                    surviving_tiles,
                    fine_unit,
                    rule.finest,
                    out,
                    &mut scratch.too_fine_tiles,
                    &mut any_too_fine_tile,
                );
            }
        }
    }

    if any_too_fine_tile {
        for (wi, &word) in scratch.too_fine_tiles.iter().enumerate() {
            let mut m = word;
            while m != 0 {
                let bit = m.trailing_zeros() as usize;
                m &= m - 1;
                let t = wi * 64 + bit;
                if t >= tile_count {
                    break;
                }
                let r0 = (t / tiles.columns) * tiles.side;
                let r1 = height.min(r0 + tiles.side);
                let c0 = (t % tiles.columns) * tiles.side;
                let c1 = width.min(c0 + tiles.side);
                for row in r0..r1 {
                    let row_slice = out.row_range_mut(row, c0, c1, width);
                    for px in row_slice {
                        if px.pairs != 0 && (u64::from(px.period()) + 1) * fine_unit <= rule.finest
                        {
                            px.pairs = 0;
                        }
                    }
                }
            }
        }
    }
    for masked in &scratch.masked {
        *out.pixel_mut(masked.row, masked.column, width) = masked.stripe;
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "legacy surviving-tile MapPixel emitter fallback for both full-frame and compact-band output"
)]
fn emit_surviving_map_legacy_into(
    lines: &mut BoundLines,
    compact: &[Vec<u16>; 4],
    view: PlaneView<'_>,
    luminance: &[u32],
    width: usize,
    height: usize,
    tiles: Tiles,
    band: &Band,
    rule: MapRule,
    (change_i, dark_i, use_peer): (i32, i32, bool),
    surviving_tiles: &[u64],
    out: &mut MapOutput<'_>,
    scratch: &mut CompactMapScratch,
) {
    const EVEN_TOLERANCE: (usize, usize) = (1, 8);

    let tile_count = tiles.count();
    let tile_words = tile_count.div_ceil(64);
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    scratch.too_fine_tiles.resize(tile_words, 0);
    scratch.too_fine_tiles.fill(0);
    let mut any_too_fine_tile = false;
    for (di, bits) in scratch.active_lines.iter_mut().enumerate() {
        let words = lines.all[di].len().div_ceil(64);
        bits.resize(words, 0);
        bits.fill(0);
    }
    let strong = 1_u16 << 15;
    for (wi, &word) in surviving_tiles.iter().enumerate() {
        let mut m = word;
        while m != 0 {
            let bit = m.trailing_zeros() as usize;
            m &= m - 1;
            let t = wi * 64 + bit;
            if t >= tile_count {
                break;
            }
            let r0 = (t / tiles.columns) * tiles.side;
            let r1 = height.min(r0 + tiles.side);
            let c0 = (t % tiles.columns) * tiles.side;
            let c1 = width.min(c0 + tiles.side);
            for row in r0..r1 {
                let base = row * width;
                let mut row_any = false;
                for col in c0..c1 {
                    let px = base + col;
                    if compact[0][px] >= strong {
                        row_any = true;
                    }
                    if compact[1][px] >= strong {
                        scratch.active_lines[1][col >> 6] |= 1_u64 << (col & 63);
                    }
                    if compact[2][px] >= strong {
                        let dr = if col >= row {
                            col - row
                        } else {
                            width + (row - col) - 1
                        };
                        scratch.active_lines[2][dr >> 6] |= 1_u64 << (dr & 63);
                    }
                    if compact[3][px] >= strong {
                        let dl = col + row;
                        scratch.active_lines[3][dl >> 6] |= 1_u64 << (dl & 63);
                    }
                }
                if row_any {
                    scratch.active_lines[0][row >> 6] |= 1_u64 << (row & 63);
                }
            }
        }
    }

    let min_strong_edges = 2 * usize::from(rule.strong_pairs);
    for (di, dir) in DIRECTIONS.into_iter().enumerate() {
        match dir {
            Direction::Rows | Direction::DownLeft => {}
            Direction::Columns => take_masked_rows(
                compact,
                tiles,
                width,
                surviving_tiles,
                compact_min_period(rule.finest),
                out,
                &mut scratch.masked,
            ),
            Direction::DownRight => {
                take_masked_columns(width, rule.finest, out, &mut scratch.masked);
            }
        }
        let limits = ChainLimits::new(dir, band);
        let stride = dir.stride(width);
        let line_count = lines.all[di].len();
        let active_words = scratch.active_lines[di].len();
        for wi in 0..active_words {
            let mut m = scratch.active_lines[di][wi];
            while m != 0 {
                let bit = m.trailing_zeros() as usize;
                m &= m - 1;
                let line_index = wi * 64 + bit;
                if line_index >= line_count {
                    break;
                }
                let line = lines.all[di][line_index];
                let first = line.pixel(dir, width, 0);
                let slot = dir.slot(line_index, width, height);
                let gi = line_index / BAND_ROWS;
                let group_valid = lines.rm_q().valid_groups[di]
                    .get(gi)
                    .copied()
                    .unwrap_or(false);
                if !group_valid {
                    continue;
                }
                let (ambig, peer_idx, w_lo, w_hi, p_lo, p_hi) = {
                    let rm_q = lines.rm_q();
                    let (lane_q, l_lo, l_hi) = rm_q.lane_and_bounds(dir, slot);
                    let (wl, wh, pl, ph) = lane_q.final_bounds(l_lo, l_hi, &rm_q.peer_pool);
                    (lane_q.ambig, lane_q.peer_idx, wl, wh, pl, ph)
                };
                let use_peer_edges = use_peer && peer_idx != u32::MAX;
                scratch.edges_buf.clear();
                if ambig {
                    let exact_bounds = scan_q::rescan_line_exact_u32(
                        luminance,
                        first,
                        stride,
                        line.length,
                        change_i,
                        dark_i,
                        &mut scratch.exact_scratch,
                    );
                    if !scan_fast::probe_and_finish_fast(
                        &mut scratch.exact_scratch,
                        luminance,
                        first,
                        stride,
                        line.length,
                        exact_bounds,
                        limits,
                        rule.strong_pairs,
                    ) {
                        continue;
                    }
                    scratch
                        .edges_buf
                        .extend(scratch.exact_scratch.iter().map(|e| Edge {
                            at: e.at(),
                            rising: e.rising(),
                            extreme: 0,
                        }));
                } else {
                    let rm_q = lines.rm_q_mut();
                    let (edges_q, b_q) = if use_peer_edges {
                        (&mut rm_q.peer_pool[peer_idx as usize].edges, (p_lo, p_hi))
                    } else {
                        let e = &mut rm_q.lane_mut(dir, slot).edges;
                        (e, (w_lo, w_hi))
                    };
                    let already_finalized = edges_q.last().is_some_and(|e| e.at() == line.length);
                    let raw_len = if already_finalized {
                        edges_q.len() - 1
                    } else {
                        edges_q.len()
                    };
                    if raw_len + 1 < min_strong_edges {
                        continue;
                    }
                    if already_finalized {
                        scan_q::finish_unrefined_q(edges_q, view, first, stride);
                    } else if !scan_q::probe_and_finish_q(
                        edges_q,
                        view,
                        first,
                        stride,
                        line.length,
                        b_q,
                        limits,
                        rule.strong_pairs,
                    ) {
                        continue;
                    }
                    scratch.edges_buf.extend(edges_q.iter().map(|e| Edge {
                        at: e.at(),
                        rising: e.rising(),
                        extreme: 0,
                    }));
                }
                scratch.runs_buf.clear();
                let mut previous_end = 0_usize;
                let mut previous_pairs = 0_u8;
                let edges = &scratch.edges_buf;
                super::scan::regular_runs(edges, limits, |raw_start, end, cut| {
                    let Some(Chain {
                        first: c_first,
                        last: c_last,
                        pairs,
                        period,
                    }) = super::scan::in_band(edges, raw_start, end, cut, limits)
                    else {
                        return;
                    };
                    let start = if previous_pairs >= pairs {
                        previous_end.max(raw_start)
                    } else {
                        raw_start
                    };
                    previous_end = end;
                    previous_pairs = pairs;
                    if start < end {
                        while scratch.runs_buf.last().is_some_and(|p| p.end > start) {
                            let prev = scratch.runs_buf.last_mut().expect("non-empty runs");
                            if prev.start >= start {
                                scratch.runs_buf.pop();
                            } else {
                                prev.end = start;
                                break;
                            }
                        }
                        if pairs >= rule.strong_pairs {
                            let even = (c_first + 3..=c_last).all(|idx| {
                                super::scan::within(
                                    edges[idx].at - edges[idx - 2].at,
                                    edges[idx - 1].at - edges[idx - 3].at,
                                    EVEN_TOLERANCE,
                                )
                            });
                            scratch.runs_buf.push(StrongRun {
                                start,
                                end,
                                pairs,
                                period,
                                even,
                            });
                        }
                    }
                });
                if !scratch.runs_buf.is_empty() {
                    emit_line_runs_clipped(
                        dir,
                        di,
                        line,
                        &scratch.edges_buf,
                        &scratch.runs_buf,
                        width,
                        tiles,
                        surviving_tiles,
                        fine_unit,
                        rule.finest,
                        out,
                        &mut scratch.too_fine_tiles,
                        &mut any_too_fine_tile,
                    );
                }
            }
        }
    }

    if any_too_fine_tile {
        for (wi, &word) in scratch.too_fine_tiles.iter().enumerate() {
            let mut m = word;
            while m != 0 {
                let bit = m.trailing_zeros() as usize;
                m &= m - 1;
                let t = wi * 64 + bit;
                if t >= tile_count {
                    break;
                }
                let r0 = (t / tiles.columns) * tiles.side;
                let r1 = height.min(r0 + tiles.side);
                let c0 = (t % tiles.columns) * tiles.side;
                let c1 = width.min(c0 + tiles.side);
                for row in r0..r1 {
                    let row_slice = out.row_range_mut(row, c0, c1, width);
                    for px in row_slice {
                        if px.pairs != 0 && (u64::from(px.period()) + 1) * fine_unit <= rule.finest
                        {
                            px.pairs = 0;
                        }
                    }
                }
            }
        }
    }
    for masked in &scratch.masked {
        *out.pixel_mut(masked.row, masked.column, width) = masked.stripe;
    }
}

/// Combines per-band tile counts into tile roles, clears pixels in dropped tiles and puts the
/// masked pixels that count into the others.
fn finish_tile_roles(
    of_bands: &[BandTiles<TileTests>],
    tiles: Tiles,
    rule: MapRule,
    masked: &mut Vec<Masked>,
    bands: &Bands,
    out: &mut [MapPixel],
    roles: &mut Vec<TileRole>,
) -> Dropped {
    let width = bands.width();
    retain_masked_that_count(masked, tiles, width, out);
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
    if dropped.either != 0 {
        let side = tiles.side;
        bands.map(out, |first, of_band| {
            let first_row = first / width;
            for (row, of_row) in (first_row..).zip(of_band.chunks_exact_mut(width)) {
                let row_roles = &roles[(row / side) * tiles.columns..];
                for (tile_col, chunk) in of_row.chunks_mut(side).enumerate() {
                    if row_roles[tile_col] == TileRole::Dropped {
                        for map in chunk {
                            map.pairs = 0;
                        }
                    }
                }
            }
        });
    }
    for masked in masked {
        let tile = tiles.of(masked.column, masked.row);
        if tests[tile].fine != 0 && roles[tile] != TileRole::Dropped {
            out[masked.row * width + masked.column] = masked.stripe;
        }
    }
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
                    (height, 0),
                    at,
                    (tiles, crosses_row || (dx != 0 && offset == 0)),
                    rule,
                    (&mut of_row[column], &mut partial[column]),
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
    (height, start): (usize, usize),
    (column, row): (usize, usize),
    (tiles, at_tile_edge): (Tiles, bool),
    rule: MapRule,
    (map, partial): (&mut MapPixel, &mut Partial),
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
    if chain.pairs < rule.strong_pairs || !(first_strong || chain.period() < map.period()) {
        return;
    }
    let mut flags = u8::try_from(direction.index()).expect("four directions");
    if chain.light() {
        flags |= LIGHT;
    }
    if chain.even() {
        flags |= EVEN;
    }
    map.set_stripe(flags, chain.to_start, chain.to_end, chain.period());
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
    let [horizontal, vertical] = if dx != 0 && dy != 0 && chain.period() < FINE_DIAGONAL_PERIOD {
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
    let entry = at_tile_edge
        .then(|| agreeing((-dx, -dy)))
        .flatten()
        .and_then(|before| tiles.entry((column, row + start), (before.0, before.1 + start)))
        .map_or(0, |entry| {
            u8::try_from(entry + 1).expect("eight neighbours")
        });
    partial.continued_from = (partial.continued_from & HELD_HIGH_BITS) | entry;
}

/// Whether both periods exist and are close.
fn crossing(one: Option<u32>, other: Option<u32>) -> bool {
    one.zip(other).is_some_and(|(one, other)| close(one, other))
}

/// Keeps `period` in `partial` with the bit `which` until the direction that crosses its own
/// comes.
fn hold(partial: &mut Partial, which: u8, period: Option<u32>) {
    if let Some(period) = period {
        let [low, high, top, _] = period.to_le_bytes();
        debug_assert!(top <= 0x0f, "a period of 20 bits");
        partial.bits |= which;
        partial.held = u16::from_le_bytes([low, high]);
        partial.continued_from = (partial.continued_from & !HELD_HIGH_BITS) | (top << 4);
    }
}

/// The period that `partial` keeps with the bit `which`, if any.
fn held(partial: Partial, which: u8) -> Option<u32> {
    (partial.bits & which != 0)
        .then(|| (u32::from(partial.continued_from >> 4) << 16) | u32::from(partial.held))
}

/// The bits of [`Partial::continued_from`] that hold the top of [`Partial::held`]'s period.
const HELD_HIGH_BITS: u8 = 0xf0;

/// Finishes the map pixel `map` from what its pixel kept of the four directions, `partial`, and
/// adds its share of the tile tests to `tile`.
#[inline]
fn count_pixel(map: &mut MapPixel, partial: Partial, tile: &mut TileTests, rule: MapRule) {
    let fine = (PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) * (u64::from(map.period()) + 1)
        > rule.finest;
    if !fine {
        map.pairs = 0;
    }
    tile.strong += 1;
    tile.fine += u64::from(fine);
    for (index, count) in tile.agreeing.iter_mut().enumerate() {
        *count += u64::from(partial.bits & (AGREEING << index) != 0);
    }
    if let Some(entry) = usize::from(partial.continued_from & !HELD_HIGH_BITS).checked_sub(1) {
        tile.continued_from[entry] += 1;
    }
    tile.rows_and_columns += u64::from(partial.bits & ROWS_AND_COLUMNS != 0);
    tile.diagonals += u64::from(partial.bits & DIAGONALS != 0);
}

/// The period of `sample`'s chain when it has [`LEAST_PAIRS`] or more, for the checkerboard
/// test.
fn weak_period(sample: ChainSample) -> Option<u32> {
    (usize::from(sample.pairs) >= LEAST_PAIRS).then(|| sample.period())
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
fn diagonal_period(chains: &Chains, width: usize, (column, row): (usize, usize)) -> Option<u32> {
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

pub(super) fn coherent_fine(
    tiles: Tiles,
    width: usize,
    height: usize,
    raster: &[[u16; 4]],
    touched: &[usize],
    rule: MapRule,
) -> Vec<usize> {
    let mut all = vec![[0u16; 5]; tiles.count()];
    let mut active = Vec::new();
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    for &p in touched {
        let row = p / width;
        let col = p % width;
        let tile = tiles.of(col, row);
        let counts = &mut all[tile];
        if counts[0] == 0 {
            active.push(tile);
        }
        counts[0] += 1;
        let mut best = u32::MAX;
        let mut dir = 0;
        for (j, v) in raster[p].into_iter().enumerate() {
            let period = u32::from(v & 0x3fff);
            if v >= 32768 && period < best {
                best = period;
                dir = j;
            }
        }
        counts[1] += u16::from((u64::from(best) + 1) * fine_unit > rule.finest);
        let value = raster[p][dir] & 0xc000;
        let agrees = |q: usize| raster[q][dir] & 0xc000 == value;
        let ordinary = match dir {
            0 => row + 1 < height && agrees(p + width),
            1 => col + 1 < width && agrees(p + 1),
            2 => col + 1 < width && row > 0 && agrees(p + 1 - width),
            _ => col + 1 < width && row + 1 < height && agrees(p + 1 + width),
        };
        counts[2] += u16::from(ordinary);
        if dir >= 2 && best < FINE_DIAGONAL_PERIOD {
            counts[3] += u16::from(col + 1 < width && agrees(p + 1));
            counts[4] += u16::from(if dir == 2 {
                row > 0 && agrees(p - width)
            } else {
                row + 1 < height && agrees(p + width)
            });
        } else {
            counts[3] += u16::from(ordinary);
            counts[4] += u16::from(ordinary);
        }
    }
    active.retain(|&tile| {
        let c = all[tile];
        c[1] > 0
            && coherent(&TileTests {
                strong: c[0].into(),
                agreeing: [c[2].into(), c[3].into(), c[4].into()],
                ..TileTests::default()
            })
    });
    active
}
pub(super) fn keeps_middle_tile(
    planes: &[Vec<ChainSample>; 4],
    side: usize,
    rule: MapRule,
) -> bool {
    let extent = 3 * side;
    let tiles = Tiles::new(
        u32::try_from(side).expect("tile side fits u32"),
        extent,
        extent,
    );
    let mut tests = BandTiles::<TileTests>::new(tiles, side, side);
    let mut pixels = vec![MapPixel::default(); extent * side];
    read_all(
        planes.each_ref().map(Vec::as_slice),
        [true; 4],
        extent,
        (side, 0),
        tiles,
        rule,
        &mut pixels,
        (&mut tests, &mut Vec::new()),
    );
    let tile = tests.of_tile(4);
    tile.fine > 0 && coherent(tile) && !two_directional(tile, rule)
}

#[cfg(test)]
mod tests {
    use super::{
        Dropped, HELD_HIGH_BITS, HELD_ROWS, MapPixel, MapRule, NEIGHBOURS, OPPOSITE, Partial,
        SIDES, TileRole, Tiles, close, crossing, diagonal_period, held, hold,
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

    #[test]
    fn a_held_period_past_4096_pixels_keeps_all_its_bits() {
        // Rectangles of 2,500 x 1,600 pixels: periods of 5,000 and 3,200 pixels are not close,
        // though 4,095.9375 pixels, the longest 16 bits hold, and 3,200 would be.
        assert!(!close(80_000, 51_200));
        assert!(close(65_535, 51_200));
        let mut partial = Partial {
            continued_from: 3,
            ..Partial::default()
        };
        hold(&mut partial, HELD_ROWS, Some(80_000));
        assert_eq!(held(partial, HELD_ROWS), Some(80_000));
        assert_eq!(
            partial.continued_from & !HELD_HIGH_BITS,
            3,
            "the neighbour's entry stays"
        );
        assert!(!crossing(held(partial, HELD_ROWS), Some(51_200)));
    }

    #[test]
    fn compact_rows_respect_crossing_and_diagonal_period_limits() {
        // The middle row has a one-pixel border around its sixteen samples.
        let width = 18;
        let first = width + 1;
        let mut planes = core::array::from_fn(|_| vec![0; width * 3]);
        let strong = 1 << 15;
        // One crossing at each limit and one just beyond it.
        for (i, (a, b)) in [(20, 36), (20, 37), (320, 426), (320, 427)]
            .into_iter()
            .enumerate()
        {
            planes[0][first + i] = strong | a;
            planes[1][first + i] = strong | b;
        }
        // Only the ordinary diagonal neighbour agrees. At four pixels the
        // other two counts use that neighbour too.
        for (i, period) in [(8, 63), (12, 64)] {
            planes[2][first + i] = strong | period;
            planes[2][first + i + 1 - width] = strong | period;
        }
        let mut counts = super::TileTests::default();
        super::interior_row(&planes, first, width, 0, &mut counts);
        assert_eq!(counts.rows_and_columns, 2);
        assert_eq!(counts.agreeing, [2, 1, 1]);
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

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 220b differential test across all 4 directions, side=16 and non-16, partial edges, compact/full output, and fine+coarse overlap"
    )]
    fn wave220b_tile_clipped_emit_and_too_fine_guard_match_reference_bit_exact() {
        use super::{
            BAND_ROWS, CHAIN_PERIOD_UNITS, DIRECTIONS, EVEN, Edge, LIGHT, MapOutput, OUT_OF_REACH,
            PERIOD_UNITS, StrongRun, band_starts_for_mask, emit_line_runs_clipped, write_map_pixel,
        };

        let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
        let finest = 500_u64;
        let too_fine_period = u16::try_from((finest / fine_unit).saturating_sub(1)).unwrap();
        let coarse_period = u16::try_from(finest / fine_unit + 20).unwrap();
        let wide_period = coarse_period + 40;

        let configs = [
            // Standard 16×16 aligned tiles
            (64_usize, 48_usize, 16_usize),
            // Partial-edge 16×16 tiles
            (53_usize, 37_usize, 16_usize),
            // Non-16 tile sides (both aligned and partial edges)
            (50_usize, 42_usize, 8_usize),
            (53_usize, 37_usize, 12_usize),
            (60_usize, 45_usize, 20_usize),
            (70_usize, 50_usize, 24_usize),
        ];

        let mut seed = 0x220B_C119_u64;
        let mut next_u64 = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            seed
        };

        for (width, height, side) in configs {
            let tiles = Tiles::new(u32::try_from(side).unwrap(), width, height);
            let tile_count = tiles.count();
            let tile_words = tile_count.div_ceil(64);
            let bound = super::super::scan::BoundLines::new(width, height);

            // Pseudo-random surviving mask (~50% tiles surviving, including edge tiles).
            let mut surviving = vec![0_u64; tile_words];
            for t in 0..tile_count {
                if (next_u64() & 1) != 0 {
                    surviving[t >> 6] |= 1_u64 << (t & 63);
                }
            }
            // Ensure at least one surviving tile exists.
            surviving[0] |= 1;

            // Compute active 16-row band mask covering every surviving tile (for CompactBands test).
            let mut band_mask = [0_u64; 2];
            for t in 0..tile_count {
                if ((surviving[t >> 6] >> (t & 63)) & 1) == 0 {
                    continue;
                }
                let r0 = (t / tiles.columns) * side;
                let r1 = height.min(r0 + side);
                for b in (r0 >> 4)..=((r1 - 1) >> 4) {
                    band_mask[b >> 6] |= 1_u64 << (b & 63);
                }
            }

            // Build synthetic lines + runs across all 4 directions, mixing:
            // - coarse-only runs
            // - too-fine-only runs
            // - overlapping coarse-then-too-fine and too-fine-then-coarse runs
            let mut line_specs = Vec::new();
            for (di, dir) in DIRECTIONS.into_iter().enumerate() {
                for (li, &line) in bound.all[di].iter().enumerate() {
                    if line.length < 4 || (li % 3 == 2) {
                        continue;
                    }
                    let mut edges = Vec::new();
                    let mut pos = (li % 3).min(line.length - 1);
                    let mut rising = (li & 1) == 0;
                    while pos < line.length {
                        edges.push(Edge {
                            at: pos,
                            rising,
                            extreme: 0,
                        });
                        rising = !rising;
                        let step = 2 + usize::try_from(next_u64() % 7).unwrap();
                        pos = (pos + step).min(line.length);
                        if pos == line.length {
                            edges.push(Edge {
                                at: line.length,
                                rising,
                                extreme: 0,
                            });
                            break;
                        }
                    }
                    if edges.len() < 2 {
                        continue;
                    }
                    let n_stripes = edges.len() - 1;
                    let period = match (di + li) % 4 {
                        0 => coarse_period,
                        1 => too_fine_period,
                        2 => wide_period,
                        _ => coarse_period + 5,
                    };
                    let pairs = u8::try_from(5 + (li % 4)).unwrap();
                    let even = (li & 2) == 0;
                    let mut runs = vec![StrongRun {
                        start: 0,
                        end: n_stripes,
                        pairs,
                        period: u32::from(period),
                        even,
                    }];
                    // Add an overlapping second run in reverse fine/coarse order on every 5th line.
                    if li % 5 == 0 && n_stripes >= 2 {
                        let alt_period = if period == too_fine_period {
                            coarse_period
                        } else {
                            too_fine_period
                        };
                        runs.push(StrongRun {
                            start: 0,
                            end: n_stripes / 2,
                            pairs: pairs + 1,
                            period: u32::from(alt_period),
                            even: !even,
                        });
                    }
                    line_specs.push((dir, di, line, edges, runs));
                }
            }

            // Reference direct per-pixel emission + full surviving-tile post-pass.
            let mut ref_full = vec![MapPixel::default(); width * height];
            for (dir, di, line, edges, runs) in &line_specs {
                let dir_bits = u8::try_from(*di).unwrap();
                for &run in runs {
                    let even_bit = if run.even { EVEN } else { 0 };
                    for stripe in run.start..run.end {
                        let (from, to) = (edges[stripe].at, edges[stripe + 1].at);
                        let flags =
                            dir_bits | if edges[stripe].rising { LIGHT } else { 0 } | even_bit;
                        let span_len = to - from;
                        for offset in 0..span_len {
                            let pos = from + offset;
                            let (col, row) = match dir {
                                Direction::Rows => (pos, line.row),
                                Direction::Columns => (line.column, pos),
                                Direction::DownRight => (line.column + pos, line.row + pos),
                                Direction::DownLeft => (line.column - pos, line.row + pos),
                            };
                            let t = (row / side) * tiles.columns + (col / side);
                            if ((surviving[t >> 6] >> (t & 63)) & 1) == 0 {
                                continue;
                            }
                            let to_start = u16::try_from(offset).unwrap_or(OUT_OF_REACH);
                            let to_end =
                                u16::try_from(span_len - 1 - offset).unwrap_or(OUT_OF_REACH);
                            let cur = &mut ref_full[row * width + col];
                            write_map_pixel(cur, run.pairs, flags, to_start, to_end, run.period);
                        }
                    }
                }
            }
            for t in 0..tile_count {
                if ((surviving[t >> 6] >> (t & 63)) & 1) == 0 {
                    continue;
                }
                let r0 = (t / tiles.columns) * side;
                let r1 = height.min(r0 + side);
                let c0 = (t % tiles.columns) * side;
                let c1 = width.min(c0 + side);
                for row in r0..r1 {
                    for px in &mut ref_full[row * width + c0..row * width + c1] {
                        if px.pairs != 0 && (u64::from(px.period()) + 1) * fine_unit <= finest {
                            px.pairs = 0;
                        }
                    }
                }
            }

            // Test 1: Tile-clipped emit into MapOutput::Full + `too_fine_tiles` post-pass.
            let mut fast_full = vec![MapPixel::default(); width * height];
            let mut too_fine = vec![0_u64; tile_words];
            let mut any_too_fine = false;
            {
                let mut out = MapOutput::Full(&mut fast_full);
                for (dir, di, line, edges, runs) in &line_specs {
                    emit_line_runs_clipped(
                        *dir,
                        *di,
                        *line,
                        edges,
                        runs,
                        width,
                        tiles,
                        &surviving,
                        fine_unit,
                        finest,
                        &mut out,
                        &mut too_fine,
                        &mut any_too_fine,
                    );
                }
                if any_too_fine {
                    for (wi, &word) in too_fine.iter().enumerate() {
                        let mut m = word;
                        while m != 0 {
                            let bit = m.trailing_zeros() as usize;
                            m &= m - 1;
                            let t = wi * 64 + bit;
                            if t >= tile_count {
                                break;
                            }
                            let r0 = (t / tiles.columns) * side;
                            let r1 = height.min(r0 + side);
                            let c0 = (t % tiles.columns) * side;
                            let c1 = width.min(c0 + side);
                            for row in r0..r1 {
                                for px in out.row_range_mut(row, c0, c1, width) {
                                    if px.pairs != 0
                                        && (u64::from(px.period()) + 1) * fine_unit <= finest
                                    {
                                        px.pairs = 0;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            assert_eq!(
                fast_full, ref_full,
                "MapOutput::Full tile-clipped emit mismatch on {width}x{height} side={side}"
            );

            // Test 2: Tile-clipped emit into MapOutput::CompactBands + `too_fine_tiles` post-pass.
            let (band_starts, total_px) = band_starts_for_mask(band_mask, width, height);
            let mut fast_bands = vec![MapPixel::default(); total_px];
            let mut too_fine_b = vec![0_u64; tile_words];
            let mut any_too_fine_b = false;
            {
                let mut out = MapOutput::CompactBands {
                    band_starts: &band_starts,
                    buf: &mut fast_bands,
                };
                for (dir, di, line, edges, runs) in &line_specs {
                    emit_line_runs_clipped(
                        *dir,
                        *di,
                        *line,
                        edges,
                        runs,
                        width,
                        tiles,
                        &surviving,
                        fine_unit,
                        finest,
                        &mut out,
                        &mut too_fine_b,
                        &mut any_too_fine_b,
                    );
                }
                if any_too_fine_b {
                    for (wi, &word) in too_fine_b.iter().enumerate() {
                        let mut m = word;
                        while m != 0 {
                            let bit = m.trailing_zeros() as usize;
                            m &= m - 1;
                            let t = wi * 64 + bit;
                            if t >= tile_count {
                                break;
                            }
                            let r0 = (t / tiles.columns) * side;
                            let r1 = height.min(r0 + side);
                            let c0 = (t % tiles.columns) * side;
                            let c1 = width.min(c0 + side);
                            for row in r0..r1 {
                                for px in out.row_range_mut(row, c0, c1, width) {
                                    if px.pairs != 0
                                        && (u64::from(px.period()) + 1) * fine_unit <= finest
                                    {
                                        px.pairs = 0;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let num_bands = height.div_ceil(BAND_ROWS);
            for b in 0..num_bands {
                if ((band_mask[b >> 6] >> (b & 63)) & 1) == 0 {
                    continue;
                }
                let r0 = Bands::first_row(b);
                let len = (height - r0).min(BAND_ROWS) * width;
                let s = band_starts[b];
                assert_eq!(
                    &fast_bands[s..s + len],
                    &ref_full[r0 * width..r0 * width + len],
                    "MapOutput::CompactBands tile-clipped emit mismatch on {width}x{height} side={side} band={b}"
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test comparing recorded strong-run emission against legacy across synthetic and random frames"
    )]
    fn wave221b_recorded_strong_runs_emit_matches_legacy_bit_exact() {
        use super::super::scan::{self, BoundLines, CompactPlanes, EdgeCache};
        use super::super::scan_q::{ExactLuminance, PlaneView};
        use super::{
            BAND_ROWS, Band, CompactMapScratch, MapOutput, PERIOD_UNITS, compact_roles_and_dropped,
            emit_surviving_map_from_recorded_runs, emit_surviving_map_legacy_into, scan_fast,
            scan_q,
        };
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::CriticalDifference;

        let u = LUMINANCE_UNITS_PER_CD_M2;
        let crit_itu = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_nhk = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };

        let make_band = |side: u32, finest: u64, coarsest: u64| Band {
            pixels_per_degree: 60.0,
            pixels_per_degree_at_coarse_end: None,
            finest,
            coarsest: coarsest * PERIOD_UNITS,
            coarsest_along_a_line: coarsest * PERIOD_UNITS,
            tile: side,
        };

        let mut frames: Vec<(usize, usize, u32, Vec<u32>)> = Vec::new();

        // 1. Synthetic frame with overlapping runs (5-pair run trimmed by an overlapping 7-pair
        //    run of different period), uneven stripes (`even = false`), diagonals, and bright
        //    (> 160 cd/m^2) stripes so Stage 0 (ITU) and Stage 1 (NHK) diverge.
        {
            let (w, h) = (192, 128);
            let mut lum = vec![40 * u; w * h];
            // Rows 0..48: 5-pair run of period 6px (x=4..34) immediately followed by 7-pair run
            // of period 10px (x=34..104) with overlap edge, plus uneven stripes (x=112..180).
            for r in 0..48 {
                for c in 4..34 {
                    lum[r * w + c] = if ((c - 4) / 3) % 2 == 0 {
                        20 * u
                    } else {
                        120 * u
                    };
                }
                for c in 34..104 {
                    lum[r * w + c] = if ((c - 34) / 5) % 2 == 0 {
                        20 * u
                    } else {
                        130 * u
                    };
                }
                let mut x = 112;
                let mut light = true;
                for k in 0..14 {
                    let sw = if k % 2 == 0 { 2 } else { 5 };
                    for c in x..(x + sw).min(w) {
                        lum[r * w + c] = if light { 140 * u } else { 30 * u };
                    }
                    x += sw;
                    light = !light;
                }
            }
            // Rows 48..96: vertical stripes + bright (>160 cd/m^2) NHK-only stripes.
            for r in 48..96 {
                for c in 0..96 {
                    lum[r * w + c] = if ((r - 48) / 3) % 2 == 0 {
                        30 * u
                    } else {
                        140 * u
                    };
                }
                for c in 96..w {
                    lum[r * w + c] = if ((c - 96) / 4) % 2 == 0 {
                        180 * u
                    } else {
                        220 * u
                    };
                }
            }
            // Rows 96..128: DR + DL diagonal stripes.
            for r in 96..h {
                for c in 0..96 {
                    lum[r * w + c] = if ((r + c) / 3) % 2 == 0 {
                        25 * u
                    } else {
                        135 * u
                    };
                }
                for c in 96..w {
                    lum[r * w + c] = if ((r + w - c) / 3) % 2 == 0 {
                        175 * u
                    } else {
                        225 * u
                    };
                }
            }
            frames.push((w, h, 16, lum.clone()));
            frames.push((w, h, 24, lum));
        }

        // 2. Deterministic pseudo-random striped patches across all 4 orientations and bright tiers.
        for seed in [1_u64, 7_u64, 42_u64] {
            let (w, h) = (160, 128);
            let mut lum = vec![50 * u; w * h];
            let mut s = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let mut next = || {
                s = s
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                usize::try_from(s >> 32).unwrap()
            };
            for _ in 0..18 {
                let x0 = next() % (w - 48);
                let y0 = next() % (h - 48);
                let bw = 32 + (next() % 32);
                let bh = 32 + (next() % 32);
                let dir = next() % 4;
                let half_p = 2 + (next() % 5);
                let bright = (next() % 3) == 0;
                let (lo_v, hi_v) = if bright {
                    (175 * u, 225 * u)
                } else {
                    (25 * u, 130 * u)
                };
                for r in y0..(y0 + bh).min(h) {
                    for c in x0..(x0 + bw).min(w) {
                        let coord = match dir {
                            0 => c,
                            1 => r,
                            2 => r + c,
                            _ => r + w - c,
                        };
                        lum[r * w + c] = if (coord / half_p) % 2 == 0 {
                            lo_v
                        } else {
                            hi_v
                        };
                    }
                }
            }
            frames.push((w, h, 16, lum));
        }

        // 3. Stripes whose single lines lie `apart` pixels apart, upright and level, and dots,
        // which are lines half a period apart: their edges hold masked pixels. The band starts
        // above the 2 pixels at which single lines alternate, as it does at 1920 x 1080.
        let first_masked = frames.len();
        for (period, wide, apart) in [
            (20, 10, 2),
            (12, 4, 2),
            (12, 3, 2),
            (16, 8, 1),
            (16, 8, 3),
            (8, 1, 4),
            // Each stripe fills a column of tiles.
            (32, 16, 2),
            // Every other column of tiles holds masked pixels alone, beside tiles that hold none.
            (64, 32, 16),
        ] {
            for level in [false, true] {
                // Room for five pairs of stripes, which make a chain strong here.
                let w = std::cmp::max(160, 16 + 7 * period);
                let h = w - 16;
                let mut lum = vec![90 * u; w * h];
                for r in 8..h - 8 {
                    for c in 8..w - 8 {
                        let (along, line) = if level { (r, c) } else { (c, r) };
                        let light = (along + line % 2 * apart) % period < wide;
                        lum[r * w + c] = if light { 150 * u } else { 20 * u };
                    }
                }
                frames.push((w, h, 16, lum.clone()));
                frames.push((w, h, 24, lum));
            }
        }

        let mut total_recorded_runs = 0_usize;
        let (mut put, mut left_out) = (0_usize, 0_usize);
        for (idx, (width, height, side, lum)) in frames.iter().enumerate() {
            let (width, height, side) = (*width, *height, *side);
            let band = if idx < first_masked {
                make_band(side, 64, 16)
            } else {
                make_band(side, 783, 80)
            };
            let tiles = Tiles::new(side, width, height);
            let rule = MapRule {
                strong_pairs: 5,
                finest: band.finest,
                checkerboards_exempt: true,
                dot_pitch: None,
            };
            let view = PlaneView {
                oracle: ExactLuminance::Plane(lum.as_slice()),
                plane_q: None,
            };
            let mut lines = BoundLines::new(width, height);
            let mut compact = CompactPlanes::default();
            let mut cache0 = EdgeCache::default();
            let mut cache1 = EdgeCache::default();
            cache0.reset(&lines);
            cache1.reset(&lines);
            let mut fine_mask = Vec::new();
            let mut roles = Vec::new();
            let mut surviving = Vec::new();
            let mut scratch = CompactMapScratch::default();

            let (change_itu, dark_itu) = scan::absolute_only(crit_itu).expect("abs itu");
            let (_change_nhk, dark_nhk) = scan::absolute_only(crit_nhk).expect("abs nhk");
            // Pre-scan pair rm_q (wide = NHK, peer = ITU), then run Stage 0 (ITU) and Stage 1 (NHK).
            let ql = scan_q::FastLaneLimitsQ::try_new(
                scan_fast::FastLaneLimits::new(change_itu, dark_nhk, dark_itu),
                width,
                height,
                true,
            )
            .expect("sdr limits");
            let g0 = vec![true; lines.all[0].len().div_ceil(BAND_ROWS)];
            let g1 = vec![true; lines.all[1].len().div_ceil(BAND_ROWS)];
            let g2 = vec![true; lines.all[2].len().div_ceil(BAND_ROWS)];
            let g3 = vec![true; lines.all[3].len().div_ceil(BAND_ROWS)];
            {
                let (ptr, is_q) = view.cache_key();
                let rm_q = lines.rm_q_mut();
                rm_q.valid_plane_ptr = ptr;
                rm_q.valid_plane_is_q = is_q;
                rm_q.valid_plane_len = lum.len();
                rm_q.valid_width = width;
                rm_q.valid_change = change_itu;
                rm_q.valid_wide_dark = dark_nhk;
                rm_q.valid_peer_dark = dark_itu;
                rm_q.valid_has_peer = true;
                rm_q.valid_least = 0;
                rm_q.valid_groups[0] = g0.clone();
                rm_q.valid_groups[1] = g1.clone();
                rm_q.valid_groups[2] = g2.clone();
                rm_q.valid_groups[3] = g3.clone();
                scan_q::scan_all4_q::<scan_q::FullPass>(
                    true,
                    view,
                    width,
                    height,
                    ql,
                    None,
                    width.div_ceil(BAND_ROWS),
                    true,
                    true,
                    true,
                    true,
                    &g0,
                    &g1,
                    &g2,
                    &g3,
                    false,
                    rm_q,
                );
            }

            // Stage 0: ITU (`use_peer = true`).
            lines.record_strong_runs = true;
            let any0 = scan::compact_planes(
                &mut compact,
                width,
                view,
                crit_itu,
                &band,
                &cache0,
                &mut lines,
                rule.strong_pairs,
                rule.checkerboards_exempt,
                None,
                None,
                None,
                Some(&mut fine_mask),
                false,
                None,
            );
            assert!(any0, "frame {idx} must produce Stage-0 fine patterns");
            assert!(lines.strong_runs_valid, "Stage 0 must record strong runs");
            total_recorded_runs += lines.strong_runs.iter().map(Vec::len).sum::<usize>();
            let (_, any_surv0) = compact_roles_and_dropped(
                &compact,
                tiles,
                width,
                rule,
                &fine_mask,
                &mut roles,
                &mut surviving,
                &mut scratch,
                false,
            );
            assert!(any_surv0, "frame {idx} Stage 0 must have surviving tiles");
            let mut rec_map0 = vec![MapPixel::default(); lum.len()];
            let mut leg_map0 = vec![MapPixel::default(); lum.len()];
            let mode0 = (
                change_itu.cast_signed(),
                dark_itu.min(i32::MAX as u32).cast_signed(),
                true,
            );
            {
                let mut out_rec = MapOutput::Full(&mut rec_map0);
                emit_surviving_map_from_recorded_runs(
                    &mut lines,
                    &compact,
                    view,
                    lum,
                    width,
                    height,
                    tiles,
                    &band,
                    rule,
                    mode0,
                    &surviving,
                    &mut out_rec,
                    &mut scratch,
                );
                let mut out_leg = MapOutput::Full(&mut leg_map0);
                emit_surviving_map_legacy_into(
                    &mut lines,
                    &compact,
                    view,
                    lum,
                    width,
                    height,
                    tiles,
                    &band,
                    rule,
                    mode0,
                    &surviving,
                    &mut out_leg,
                    &mut scratch,
                );
            }
            assert_eq!(
                rec_map0, leg_map0,
                "Stage 0 recorded-run emit vs legacy mismatch on frame {idx} ({width}x{height} side={side})"
            );
            // The map built one direction at a time and the presence bits hold the same pixels.
            let mut built = vec![MapPixel::default(); lum.len()];
            super::build(
                &mut Chains::new(width, height),
                |chains, direction| {
                    let bands = Bands::new(width);
                    chains.scan(direction, lum, crit_itu, &band, &bands, &mut Vec::new());
                },
                tiles,
                rule,
                &Bands::new(width),
                &mut built,
                &mut Vec::new(),
            );
            let mut detailed = vec![MapPixel::default(); lum.len()];
            super::build_detailed(
                &Chains::new(width, height).detailed(
                    lum,
                    crit_itu,
                    &band,
                    &Bands::new(width),
                    &mut Vec::new(),
                    None,
                ),
                tiles,
                rule,
                &Bands::new(width),
                &mut detailed,
                &mut Vec::new(),
                &mut Vec::new(),
            );
            assert_eq!(detailed, built, "frame {idx}");
            let (_, mapped, presence) = super::compact_presence(
                &compact,
                tiles,
                width,
                rule,
                &mut None,
                &[],
                Some(&fine_mask),
                false,
            );
            assert_eq!(mapped, built.iter().filter(|p| p.pairs != 0).count() as u64);
            for (at, (emitted, built)) in rec_map0.iter().zip(&built).enumerate() {
                let present = presence[at / 32] >> (at % 32) & 1 != 0;
                assert_eq!(present, built.pairs != 0, "frame {idx}, pixel {at}");
                assert_eq!(emitted.pairs, built.pairs, "frame {idx}, pixel {at}");
                if present {
                    assert_eq!(emitted, built, "frame {idx}, pixel {at}");
                }
            }
            for tile in super::tiles_in(&surviving, tiles.count()) {
                let period = super::compact_min_period(rule.finest);
                super::for_each_compact_masked(&compact, tiles, width, tile, period, |at, _| {
                    if built[at].pairs == 0 {
                        left_out += 1;
                    } else {
                        put += 1;
                    }
                });
            }

            // Stage 1: NHK (`use_peer = false`, peer reuse over Stage 0).
            let mut dirty = vec![false; tiles.count()];
            let _ = scan::compact_planes(
                &mut compact,
                width,
                view,
                crit_nhk,
                &band,
                &cache1,
                &mut lines,
                rule.strong_pairs,
                rule.checkerboards_exempt,
                Some((&cache0, dirty.as_mut_slice())),
                None,
                Some(180 * u),
                Some(&mut fine_mask),
                false,
                None,
            );
            assert!(
                lines.strong_runs_valid,
                "Stage 1 must keep strong runs valid"
            );
            for (t, &d) in dirty.iter().enumerate() {
                if d {
                    fine_mask[t >> 6] |= 1_u64 << (t & 63);
                }
            }
            let (_, any_surv1) = compact_roles_and_dropped(
                &compact,
                tiles,
                width,
                rule,
                &fine_mask,
                &mut roles,
                &mut surviving,
                &mut scratch,
                false,
            );
            assert!(any_surv1, "frame {idx} Stage 1 must have surviving tiles");
            let mut rec_map1 = vec![MapPixel::default(); lum.len()];
            let mut leg_map1 = vec![MapPixel::default(); lum.len()];
            let mode1 = (
                change_itu.cast_signed(),
                dark_nhk.min(i32::MAX as u32).cast_signed(),
                false,
            );
            {
                let mut out_rec = MapOutput::Full(&mut rec_map1);
                emit_surviving_map_from_recorded_runs(
                    &mut lines,
                    &compact,
                    view,
                    lum,
                    width,
                    height,
                    tiles,
                    &band,
                    rule,
                    mode1,
                    &surviving,
                    &mut out_rec,
                    &mut scratch,
                );
                let mut out_leg = MapOutput::Full(&mut leg_map1);
                emit_surviving_map_legacy_into(
                    &mut lines,
                    &compact,
                    view,
                    lum,
                    width,
                    height,
                    tiles,
                    &band,
                    rule,
                    mode1,
                    &surviving,
                    &mut out_leg,
                    &mut scratch,
                );
            }
            assert_eq!(
                rec_map1, leg_map1,
                "Stage 1 recorded-run emit vs legacy mismatch on frame {idx} ({width}x{height} side={side})"
            );
        }
        assert!(
            total_recorded_runs > 0,
            "must have exercised recorded strong runs"
        );
        assert!(
            put > 0 && left_out > 0,
            "{put} masked pixels put, {left_out} not"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test covering full, partial, and non-dominated diagonal tile emission"
    )]
    fn tile_dominance_diagonal_skip_matches_undominated_emit_bit_exact() {
        use super::{
            CHAIN_PERIOD_UNITS, Direction, MapOutput, PERIOD_UNITS, compute_tile_dominance,
            emit_line_recorded_runs_clipped,
        };
        use crate::pattern::scan_q::{EdgeQ, RecordedStrongRun};

        let width = 64_usize;
        let height = 48_usize;
        let tiles = Tiles::new(16, width, height);
        let tile_count = tiles.count();
        let surviving = vec![!0_u64; tile_count.div_ceil(64)];
        let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
        let finest = 500_u64;

        // Pre-fill surviving tiles with a mix of:
        // - tile 0: fully covered with pairs=20, period=160 (dominates pairs<=20, period>=160)
        // - tile 1: partially covered (one pixel pairs=0 -> must NOT dominate!)
        // - tile 2: fully covered with pairs=10, period=200 (dominated only by weaker/coarser)
        // - tile 3: fully covered with pairs=20, period=300 (period > diag period 240 -> must NOT dominate!)
        let mut base_map = vec![MapPixel::default(); width * height];
        for row in 0..16 {
            for col in 0..16 {
                base_map[row * width + col] = MapPixel::new(20, 0, 1, 1, 160);
            }
            for col in 16..32 {
                if !(row == 7 && col == 23) {
                    base_map[row * width + col] = MapPixel::new(20, 0, 1, 1, 160);
                }
            }
            for col in 32..48 {
                base_map[row * width + col] = MapPixel::new(10, 0, 1, 1, 200);
            }
            for col in 48..64 {
                base_map[row * width + col] = MapPixel::new(20, 0, 1, 1, 300);
            }
        }
        // Build diagonal runs across DownRight and DownLeft with mixed pairs/periods.
        let edges_q: Vec<EdgeQ> = (0..=16)
            .map(|i| EdgeQ::for_test(i * 3, i % 2 == 0))
            .collect();
        let runs = [
            RecordedStrongRun {
                start: 0,
                end: 16,
                c_first: 0,
                c_last: 16,
                pairs: 12,
                period: 240,
            },
            RecordedStrongRun {
                start: 0,
                end: 16,
                c_first: 0,
                c_last: 16,
                pairs: 25,
                period: 180,
            },
        ];

        let mut with_dom = base_map.clone();
        let mut without_dom = base_map;
        let mut tf_with = vec![0_u64; surviving.len()];
        let mut tf_without = vec![0_u64; surviving.len()];
        let mut any_tf_with = false;
        let mut any_tf_without = false;
        let mut min_pairs = Vec::new();
        let mut max_period = Vec::new();
        let bound = super::super::scan::BoundLines::new(width, height);

        let dom_bounds = {
            let out = MapOutput::Full(&mut with_dom);
            let dom = compute_tile_dominance(
                &out,
                tiles,
                width,
                height,
                &surviving,
                &mut min_pairs,
                &mut max_period,
            );
            assert_eq!(dom.tile_min_pairs[0], 20);
            assert_eq!(dom.tile_max_period[0], 160);
            assert_eq!(dom.tile_min_pairs[1], 0);
            assert_eq!(dom.tile_min_pairs[2], 10);
            assert_eq!(dom.tile_min_pairs[3], 20);
            assert_eq!(dom.tile_max_period[3], 300);
            (dom.global_min_pairs, dom.global_max_period)
        };
        let dom = super::TileDominance {
            global_min_pairs: dom_bounds.0,
            global_max_period: dom_bounds.1,
            tile_min_pairs: &min_pairs,
            tile_max_period: &max_period,
        };

        for (di, dir) in [(2, Direction::DownRight), (3, Direction::DownLeft)] {
            for &line in &bound.all[di] {
                if line.length < 48 {
                    continue;
                }
                let mut out_a = MapOutput::Full(&mut with_dom);
                emit_line_recorded_runs_clipped(
                    dir,
                    di,
                    line,
                    &edges_q,
                    &runs,
                    width,
                    tiles,
                    &surviving,
                    fine_unit,
                    finest,
                    &mut out_a,
                    &mut tf_with,
                    &mut any_tf_with,
                    Some(dom),
                );
                let mut out_b = MapOutput::Full(&mut without_dom);
                emit_line_recorded_runs_clipped(
                    dir,
                    di,
                    line,
                    &edges_q,
                    &runs,
                    width,
                    tiles,
                    &surviving,
                    fine_unit,
                    finest,
                    &mut out_b,
                    &mut tf_without,
                    &mut any_tf_without,
                    None,
                );
            }
        }
        assert_eq!(with_dom, without_dom);
        assert_eq!(tf_with, tf_without);
        assert_eq!(any_tf_with, any_tf_without);
    }

    #[test]
    fn build_detailed_handles_pure_vertical_and_horizontal_stripes_with_empty_buckets() {
        use super::{Band, build_detailed};
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::ITU_R_BT1702_3;
        use crate::viewing_condition::ViewingCondition;

        let width = 160_usize;
        let height = 96_usize;
        let band = Band::new(ViewingCondition::Default, 160, 96);
        let tiles = Tiles::new(band.tile, width, height);
        let bands = Bands::new(width);
        let critical = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let rule = MapRule {
            strong_pairs: 5,
            finest: band.finest,
            checkerboards_exempt: false,
            dot_pitch: None,
        };

        for vertical_stripes in [true, false] {
            let mut lum = vec![0_u32; width * height];
            for y in 0..height {
                for x in 0..width {
                    let coord = if vertical_stripes { x } else { y };
                    lum[y * width + x] = if (coord / 6).is_multiple_of(2) {
                        200 * LUMINANCE_UNITS_PER_CD_M2
                    } else {
                        0
                    };
                }
            }
            let mut chains = Chains::new(width, height);
            let mut samples = Vec::new();
            let detailed = chains.detailed_with_small(
                &lum,
                critical,
                &band,
                &bands,
                &mut samples,
                None,
                Some(true),
            );
            let mut map = vec![MapPixel::default(); width * height];
            let mut roles = Vec::new();
            let mut band_tests = Vec::new();
            let _ = build_detailed(
                &detailed,
                tiles,
                rule,
                &bands,
                &mut map,
                &mut roles,
                &mut band_tests,
            );
            assert!(
                map.iter().any(|p| p.pairs >= rule.strong_pairs),
                "expected detected stripes for vertical_stripes={vertical_stripes}"
            );
        }
    }
}
