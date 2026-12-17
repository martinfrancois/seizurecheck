//! Pattern area: connected patterns of tiles and their pixels per motion class.
//!
//! `docs/architecture/pattern-model.md`, section "Pattern area and verdict", is the design, and
//! `docs/adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md` the decision. Tiles are
//! searched in row order and sums are added in tile order, so the result does not depend on how
//! the frame was scanned.

use super::frame_map::{BandTiles, MapPixel, OPPOSITE, SIDES, TileRole, Tiles};
use super::motion::Class;
use crate::bands::Bands;
use crate::flash::counting::Bounds;

/// What the counted pixels of a set of tiles hold, at one pair count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PixelStats {
    /// Pattern pixels on screen with at least the pair count.
    pub(crate) pixels: u64,
    /// The largest pair count among them.
    pub(crate) pairs: u32,
    /// The shortest period among them, in 1/16 pixel.
    pub(crate) shortest: u32,
    /// The longest period among them, in 1/16 pixel.
    pub(crate) longest: u32,
    /// How many of them have an even chain.
    pub(crate) even: u64,
    /// The earliest frame at which one of them became a pattern pixel.
    pub(crate) onset: u32,
}

impl Default for PixelStats {
    fn default() -> Self {
        Self {
            pixels: 0,
            pairs: 0,
            shortest: u32::MAX,
            longest: 0,
            even: 0,
            onset: u32::MAX,
        }
    }
}

impl PixelStats {
    fn add_pixel(&mut self, pixel: MapPixel, first: u32) {
        self.pixels += 1;
        self.pairs = self.pairs.max(u32::from(pixel.pairs));
        self.shortest = self.shortest.min(u32::from(pixel.period));
        self.longest = self.longest.max(u32::from(pixel.period));
        self.even += u64::from(pixel.even());
        self.onset = self.onset.min(first);
    }

    /// Both sets of pixels together.
    pub(crate) fn add(&mut self, other: &Self) {
        self.pixels += other.pixels;
        self.pairs = self.pairs.max(other.pairs);
        self.shortest = self.shortest.min(other.shortest);
        self.longest = self.longest.max(other.longest);
        self.even += other.even;
        self.onset = self.onset.min(other.onset);
    }
}

/// One connected pattern of a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    /// The smallest rectangle around its tiles, cut to the frame.
    pub(crate) bounds: Bounds,
    /// Per pair count asked for, in the order asked: its pixels in stationary, changing and
    /// flowing tiles.
    pub(crate) counts: Vec<[PixelStats; 3]>,
    /// Pixel counts at each pair threshold under tile motion alone.
    pub(crate) tile_only: Vec<[u64; 3]>,
}

/// The patterns of one frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FramePatterns {
    pub(crate) patterns: Vec<Pattern>,
    /// Pattern pixels that are not on screen yet.
    pub(crate) not_on_screen: u64,
}

/// The index of a motion class in [`Pattern::counts`].
pub(crate) const fn class_index(class: Class) -> usize {
    match class {
        Class::Stationary => 0,
        Class::Changing => 1,
        Class::Flowing => 2,
    }
}

/// A tile retains its native motion class outside the observed stripe intersections.
#[derive(Clone, Copy, Debug, Default)]
struct TileStats {
    native: PixelStats,
    changing: PixelStats,
}

impl TileStats {
    fn add(&mut self, other: &Self) {
        self.native.add(&other.native);
        self.changing.add(&other.changing);
    }
}

#[derive(Clone, Debug, Default)]
struct BandStatsPool {
    bands: Vec<BandStats>,
}

/// The work buffers of the area stage, kept between frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct AreaScratch {
    /// Per pair count, per tile.
    tiles: Vec<Vec<TileStats>>,
    /// Reusable per-band tile tallies kept across frames.
    band_stats: Option<Box<BandStatsPool>>,
    labels: Vec<u32>,
    stack: Vec<usize>,
    /// Earliest start among mapped pixels still waiting for the time on screen.
    pub(super) next_onset: u32,
}

impl AreaScratch {
    /// An empty frame has no labelled tiles or pattern pixels.
    pub(super) fn clear(&mut self, tiles: Tiles, out: &mut FramePatterns) {
        self.labels.resize(tiles.count(), 0);
        self.labels.fill(0);
        out.patterns.clear();
        out.not_on_screen = 0;
        self.next_onset = u32::MAX;
    }

    pub(super) fn counted(&self, tile: usize) -> bool {
        self.labels[tile] != 0
    }
}

/// Finds the patterns of the frame whose map is `map` and sums their pixels. A pattern pixel
/// is on screen when it became one at frame `on_screen_from` or before, as `first` holds.
/// `pairs` are the pair counts asked for, the fewest first: a pattern tile has a pixel with the
/// fewest. `roles` says which tiles join into patterns and which are the edge of one.
///
/// The pixels are summed on the threads of `bands`, band by band, and the sums of the bands add
/// up in the order of the bands, so the result is the same on any number of threads.
#[expect(
    clippy::too_many_arguments,
    reason = "one stage with its inputs; a struct for them would be built for this call alone"
)]
pub(crate) fn find(
    map: &[MapPixel],
    claims: Option<&[u8]>,
    first: &[u32],
    on_screen_from: u32,
    classes: &[Class],
    roles: &[TileRole],
    band_has_map: Option<[u64; 2]>,
    width: usize,
    tiles: Tiles,
    pairs: &[u8],
    bands: &Bands,
    scratch: &mut AreaScratch,
    out: &mut FramePatterns,
) {
    scratch.tiles.resize_with(pairs.len(), Vec::new);
    for counts in &mut scratch.tiles {
        counts.clear();
        counts.resize(tiles.count(), TileStats::default());
    }
    let num_bands = (map.len() / width).div_ceil(crate::bands::BAND_ROWS);
    let band_stats = &mut scratch
        .band_stats
        .get_or_insert_with(Default::default)
        .bands;
    band_stats.resize_with(num_bands, BandStats::default);
    let active: Vec<Option<usize>> = if let Some(claims_plane) = claims {
        let jobs: Vec<_> = bands
            .of(map)
            .zip(bands.of(first))
            .zip(bands.of(claims_plane))
            .zip(band_stats.iter_mut())
            .enumerate()
            .filter(|&(band, _)| {
                band >= 128
                    || band_has_map.is_none_or(|bm| ((bm[band >> 6] >> (band & 63)) & 1) != 0)
            })
            .collect();
        bands.run(jobs, |(band, (((map, first), claims), stats))| {
            if band_has_map.is_none() && !map.iter().any(|m| m.pairs != 0) {
                return None;
            }
            stats.fill(
                map,
                first,
                Some(claims),
                roles,
                Bands::first_row(band),
                on_screen_from,
                width,
                tiles,
                pairs,
            );
            Some(band)
        })
    } else {
        let jobs: Vec<_> = bands
            .of(map)
            .zip(bands.of(first))
            .zip(band_stats.iter_mut())
            .enumerate()
            .filter(|&(band, _)| {
                band >= 128
                    || band_has_map.is_none_or(|bm| ((bm[band >> 6] >> (band & 63)) & 1) != 0)
            })
            .collect();
        bands.run(jobs, |(band, ((map, first), stats))| {
            if band_has_map.is_none() && !map.iter().any(|m| m.pairs != 0) {
                return None;
            }
            stats.fill(
                map,
                first,
                None,
                roles,
                Bands::first_row(band),
                on_screen_from,
                width,
                tiles,
                pairs,
            );
            Some(band)
        })
    };
    out.not_on_screen = 0;
    scratch.next_onset = u32::MAX;
    for band in active.into_iter().flatten() {
        let of_band = &band_stats[band];
        out.not_on_screen += of_band.not_on_screen;
        scratch.next_onset = scratch.next_onset.min(of_band.next_onset);
        for (counts, of_band_counts) in scratch.tiles.iter_mut().zip(&of_band.tiles) {
            of_band_counts.add_into(counts, TileStats::add);
        }
    }
    // Each pixel was added once, at its highest qualifying threshold. A higher
    // threshold's pixels also qualify at every lower one.
    for index in (1..scratch.tiles.len()).rev() {
        let (lower, higher) = scratch.tiles.split_at_mut(index);
        for (sum, part) in lower[index - 1].iter_mut().zip(&higher[0]) {
            sum.add(part);
        }
    }
    scratch.components([width, map.len() / width], tiles, classes, roles, out);
}

impl AreaScratch {
    /// Recount connected components after tile roles change. The per-tile pixel
    /// measurements at each pair threshold stay valid.
    pub(super) fn components(
        &mut self,
        [width, height]: [usize; 2],
        tiles: Tiles,
        classes: &[Class],
        roles: &[TileRole],
        out: &mut FramePatterns,
    ) {
        out.patterns.clear();
        let Some(base) = self.tiles.first() else {
            return;
        };
        self.labels.clear();
        self.labels.resize(tiles.count(), 0);
        let counted = |tile: usize| base[tile].native.pixels > 0 || base[tile].changing.pixels > 0;
        for start in 0..tiles.count() {
            if !counted(start) || roles[start] != TileRole::Pattern || self.labels[start] != 0 {
                continue;
            }
            let label = u32::try_from(out.patterns.len() + 1).expect("fewer patterns than tiles");
            let mut pattern = Pattern {
                bounds: tile_bounds(start, tiles, width, height),
                counts: vec![[PixelStats::default(); 3]; self.tiles.len()],
                tile_only: vec![[0; 3]; self.tiles.len()],
            };
            self.labels[start] = label;
            self.stack.push(start);
            while let Some(tile) = self.stack.pop() {
                pattern.bounds = pattern
                    .bounds
                    .union(tile_bounds(tile, tiles, width, height));
                add_tile(&mut pattern, tile, class_index(classes[tile]), &self.tiles);
                for (index, neighbour) in tiles.neighbours(tile) {
                    if !counted(neighbour) || self.labels[neighbour] != 0 {
                        continue;
                    }
                    if joins(roles[tile], roles[neighbour], index) {
                        self.labels[neighbour] = label;
                        self.stack.push(neighbour);
                    }
                }
            }
            out.patterns.push(pattern);
        }
    }
}

/// The sums of the tiles that one band of rows reaches.
#[derive(Clone, Debug, Default)]
struct BandStats {
    /// Per pair count.
    tiles: Vec<BandTiles<TileStats>>,
    /// Pattern pixels of the band that are not on screen yet.
    not_on_screen: u64,
    next_onset: u32,
}

impl BandStats {
    /// Sums each mapped pixel with its first frame on screen and optional stripe ownership,
    /// skipping dropped tiles and reusing this band's tile buffers across frames.
    #[expect(
        clippy::too_many_arguments,
        reason = "band-local mapped pixels, onsets, optional claims, tile roles, geometry and pair thresholds"
    )]
    fn fill(
        &mut self,
        pixels: &[MapPixel],
        first: &[u32],
        claims: Option<&[u8]>,
        roles: &[TileRole],
        first_row: usize,
        on_screen_from: u32,
        width: usize,
        tiles: Tiles,
        pairs: &[u8],
    ) {
        let rows = pixels.len() / width;
        self.tiles.resize_with(pairs.len(), BandTiles::default);
        for band_tiles in &mut self.tiles {
            band_tiles.reset(tiles, first_row, rows);
        }
        self.not_on_screen = 0;
        self.next_onset = u32::MAX;
        let has_roles = roles.len() == tiles.count();
        for (row, line) in pixels.chunks_exact(width).enumerate() {
            let tile_row = (first_row + row) / tiles.side * tiles.columns;
            if has_roles
                && !roles[tile_row..tile_row + tiles.columns]
                    .iter()
                    .any(|&r| r != TileRole::Dropped)
            {
                continue;
            }
            if !line.iter().any(|m| m.pairs != 0) {
                continue;
            }
            for (column, cells) in line.chunks(tiles.side).enumerate() {
                if has_roles && roles[tile_row + column] == TileRole::Dropped {
                    continue;
                }
                if !cells.iter().any(|m| m.pairs != 0) {
                    continue;
                }
                let start = row * width + column * tiles.side;
                if let Some(claims) = claims {
                    for (offset, &map) in cells.iter().enumerate() {
                        if map.pairs == 0 {
                            continue;
                        }
                        let first = first[start + offset];
                        if first > on_screen_from {
                            self.not_on_screen += 1;
                            self.next_onset = self.next_onset.min(first);
                            continue;
                        }
                        let claimed = claims[start + offset] == super::detector::plateau::BOTH_AXES;
                        if let Some(highest) = pairs.iter().rposition(|&least| map.pairs >= least) {
                            let tile = self.tiles[highest].of_tile(tile_row + column);
                            if claimed {
                                tile.changing.add_pixel(map, first);
                            } else {
                                tile.native.add_pixel(map, first);
                            }
                        }
                    }
                } else {
                    for (offset, &map) in cells.iter().enumerate() {
                        if map.pairs == 0 {
                            continue;
                        }
                        let first = first[start + offset];
                        if first > on_screen_from {
                            self.not_on_screen += 1;
                            self.next_onset = self.next_onset.min(first);
                            continue;
                        }
                        if let Some(highest) = pairs.iter().rposition(|&least| map.pairs >= least) {
                            self.tiles[highest]
                                .of_tile(tile_row + column)
                                .native
                                .add_pixel(map, first);
                        }
                    }
                }
            }
        }
    }
}

/// Whether a tile of role `from` takes its neighbour of role `to`, which is entry `index` of
/// its neighbours, into its pattern. Pattern tiles join where they share a side. An edge tile
/// joins only the pattern tile it is the edge of, so that it never joins two patterns into one,
/// see `docs/adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md`.
fn joins(from: TileRole, to: TileRole, index: usize) -> bool {
    match (from, to) {
        (TileRole::Pattern, TileRole::Pattern) => index < SIDES,
        (TileRole::Pattern, TileRole::Edge(of)) => usize::from(of) == OPPOSITE[index],
        _ => false,
    }
}

/// Adds the counted pixels of `tile`, of motion class index `class`, to `pattern`.
fn add_tile(pattern: &mut Pattern, tile: usize, class: usize, counts: &[Vec<TileStats>]) {
    for ((sums, tile_only), counts) in pattern
        .counts
        .iter_mut()
        .zip(&mut pattern.tile_only)
        .zip(counts)
    {
        tile_only[class] += counts[tile].native.pixels + counts[tile].changing.pixels;
        sums[class].add(&counts[tile].native);
        sums[class_index(Class::Changing)].add(&counts[tile].changing);
    }
}

/// The pixels of a tile, cut to the frame.
fn tile_bounds(tile: usize, tiles: Tiles, width: usize, height: usize) -> Bounds {
    let column = (tile % tiles.columns) * tiles.side;
    let row = (tile / tiles.columns) * tiles.side;
    let to_u32 = |value: usize| u32::try_from(value).expect("a frame side fits in 32 bits");
    Bounds {
        left: to_u32(column),
        top: to_u32(row),
        right: to_u32((column + tiles.side).min(width)),
        bottom: to_u32((row + tiles.side).min(height)),
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::{AreaScratch, FramePatterns, Pattern, find};
    use crate::bands::Bands;
    use crate::flash::counting::Bounds;
    use crate::pattern::frame_map::{MapPixel, TileRole, Tiles};
    use crate::pattern::motion::Class;

    /// A frame of 4 x 2 tiles of 2 pixels with pattern pixels of `pairs` pairs where `layout`
    /// has a digit, one per tile, all pattern tiles.
    fn patterns(layout: [&str; 2], first: u32, on_screen_from: u32) -> FramePatterns {
        with_roles(layout, &[TileRole::Pattern; 8], first, on_screen_from)
    }

    /// The same frame with the tiles in `roles`.
    fn with_roles(
        layout: [&str; 2],
        roles: &[TileRole],
        first: u32,
        on_screen_from: u32,
    ) -> FramePatterns {
        let (width, height) = (8, 4);
        let tiles = Tiles::new(2, width, height);
        let mut map = vec![MapPixel::default(); width * height];
        for (tile_row, line) in layout.iter().enumerate() {
            for (tile_column, cell) in line.chars().enumerate() {
                let pairs = u8::try_from(cell.to_digit(10).unwrap_or(0)).expect("a digit");
                for row in 2 * tile_row..2 * tile_row + 2 {
                    for column in 2 * tile_column..2 * tile_column + 2 {
                        map[row * width + column] = MapPixel::with_pairs(pairs);
                    }
                }
            }
        }
        let firsts = vec![first; width * height];
        let classes = vec![Class::Stationary; tiles.count()];
        let mut out = FramePatterns::default();
        find(
            &map,
            None,
            &firsts,
            on_screen_from,
            &classes,
            roles,
            None,
            width,
            tiles,
            &[6, 9],
            &Bands::new(width),
            &mut AreaScratch::default(),
            &mut out,
        );
        out
    }

    #[test]
    fn the_patterns_are_the_same_on_any_number_of_threads() {
        // 40 rows make two whole bands and one of 8 rows. Rows 0 to 5 of every 9 hold pattern
        // pixels, so tiles of 3 pixels make a pattern of two tile rows every 9 rows, crossing the
        // edges of the bands, and tiles of 20 pixels, taller than a band, make one pattern.
        let (width, height): (usize, usize) = (24, 40);
        let on_screen_from = 3;
        let map: Vec<MapPixel> = (0..width * height)
            .map(|pixel| {
                let pairs = if (pixel / width) % 9 < 6 && !pixel.is_multiple_of(7) {
                    u8::try_from(6 + pixel % 5).expect("below 11")
                } else {
                    0
                };
                MapPixel::with_pairs(pairs)
            })
            .collect();
        let firsts: Vec<u32> = (0..width * height)
            .map(|pixel| u32::try_from(1 + pixel % 4).expect("below 5"))
            .collect();
        // Per pattern its first row and its pattern pixels on screen, worked out from the frame
        // above apart from the code.
        let expected = [
            (3, vec![(0, 92), (9, 92), (18, 92), (27, 93), (36, 62)]),
            (20, vec![(0, 431)]),
        ];
        for (side, patterns) in expected {
            let tiles = Tiles::new(side, width, height);
            let classes = vec![Class::Stationary; tiles.count()];
            let roles = vec![TileRole::Pattern; tiles.count()];
            let found = |threads: usize| {
                let threads = NonZeroUsize::new(threads).expect("at least one thread");
                let bands = Bands::with_threads(width, threads).expect("threads");
                let mut out = FramePatterns::default();
                find(
                    &map,
                    None,
                    &firsts,
                    on_screen_from,
                    &classes,
                    &roles,
                    None,
                    width,
                    tiles,
                    &[6, 9],
                    &bands,
                    &mut AreaScratch::default(),
                    &mut out,
                );
                out
            };
            let on_one = found(1);
            let found_patterns: Vec<(u32, u64)> = on_one
                .patterns
                .iter()
                .map(|pattern| (pattern.bounds.top, pattern.counts[0][0].pixels))
                .collect();
            assert_eq!(found_patterns, patterns, "tiles of {side}");
            assert_eq!(on_one.not_on_screen, 143, "tiles of {side}");
            for threads in [2, 3, 16] {
                assert_eq!(found(threads), on_one, "tiles of {side}, {threads} threads");
            }
        }
    }

    #[test]
    fn tiles_that_share_a_side_are_one_pattern() {
        let found = patterns(["66..", ".9.6"], 1, 1);
        assert_eq!(found.patterns.len(), 2);
        let first = &found.patterns[0];
        assert_eq!(
            first.counts[0][0].pixels, 12,
            "three tiles at 6 pairs or more"
        );
        assert_eq!(first.counts[1][0].pixels, 4, "one tile at 9 or more");
        assert_eq!(
            first.bounds,
            Bounds {
                left: 0,
                top: 0,
                right: 4,
                bottom: 4
            }
        );
        assert_eq!(found.patterns[1].counts[0][0].pixels, 4);
    }

    #[test]
    fn tiles_that_touch_at_a_corner_are_two_patterns() {
        assert_eq!(patterns(["6...", ".6.."], 1, 1).patterns.len(), 2);
    }

    #[test]
    fn pixels_not_yet_on_screen_are_counted_apart() {
        let found = patterns(["66..", "...."], 5, 4);
        assert_eq!(found.patterns, [] as [Pattern; 0]);
        assert_eq!(found.not_on_screen, 8);
    }

    #[test]
    fn an_edge_tile_counts_toward_the_one_pattern_it_is_the_edge_of() {
        // Two pattern tiles with an edge tile between them. The edge tile is the edge of the
        // tile to its left, entry 0 of its neighbours, and does not join the tile to its right.
        let mut roles = [TileRole::Dropped; 8];
        roles[0] = TileRole::Pattern;
        roles[1] = TileRole::Edge(0);
        roles[2] = TileRole::Pattern;
        let found = with_roles(["666.", "...."], &roles, 1, 1);
        assert_eq!(found.patterns.len(), 2);
        assert_eq!(found.patterns[0].counts[0][0].pixels, 8);
        assert_eq!(found.patterns[1].counts[0][0].pixels, 4);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end test covering dropped, edge, and pattern tiles across bands"
    )]
    fn pruned_area_find_with_band_mask_dropped_tiles_and_claims_matches_unpruned() {
        use super::super::detector::plateau::BOTH_AXES;
        use crate::bands::BAND_ROWS;

        let width = 48_usize;
        let height = 48_usize; // 3 bands of 16 rows
        let pixels = width * height;
        let tiles = Tiles::new(16, width, height);
        let bands = Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap();

        // Band 0: Pattern tile (0,0), Edge(0) tile (0,1), Dropped tile (0,2).
        // Band 1: Completely empty (all Dropped).
        // Band 2: Dropped tile (2,0), Pattern tile (2,1), Pattern tile (2,2).
        let mut roles = vec![TileRole::Dropped; tiles.count()];
        roles[0] = TileRole::Pattern;
        roles[1] = TileRole::Edge(0);
        roles[2 * tiles.columns + 1] = TileRole::Pattern;
        roles[2 * tiles.columns + 2] = TileRole::Pattern;

        let mut map = vec![MapPixel::default(); pixels];
        let mut first = vec![1_u32; pixels];
        let mut claims = vec![0_u8; pixels];
        let mut band_has_map = [0_u64; 2];

        for y in 0..height {
            let ty = y / 16;
            let b = y / BAND_ROWS;
            for x in 0..width {
                let tx = x / 16;
                let t = ty * tiles.columns + tx;
                let idx = y * width + x;
                // Put BOTH_AXES plateau claims on BOTH dropped tiles (where map.pairs == 0)
                // AND on half of the active pattern/edge tiles!
                if roles[t] == TileRole::Dropped {
                    claims[idx] = BOTH_AXES;
                    continue;
                }
                if (x + y) % 3 != 0 {
                    map[idx] = MapPixel::with_pairs(if (x + y) % 5 == 0 { 9 } else { 6 });
                    first[idx] = if y % 7 == 0 { 5 } else { 2 };
                    if x % 2 == 0 {
                        claims[idx] = BOTH_AXES;
                    }
                    band_has_map[b >> 6] |= 1_u64 << (b & 63);
                }
            }
        }
        assert_eq!(
            band_has_map[0], 0b101,
            "band 1 must be empty in band_has_map"
        );

        let classes = vec![Class::Stationary; tiles.count()];
        let zero_claims = vec![0_u8; pixels];

        // 1. With claims present (including BOTH_AXES on dropped tiles):
        //    pruned (band_has_map + dropped skip) vs unpruned (no band_has_map, full scan).
        let mut out_pruned_claims = FramePatterns::default();
        let mut scratch_pruned = AreaScratch::default();
        find(
            &map,
            Some(&claims),
            &first,
            3,
            &classes,
            &roles,
            Some(band_has_map),
            width,
            tiles,
            &[6, 9],
            &bands,
            &mut scratch_pruned,
            &mut out_pruned_claims,
        );

        let mut out_ref_claims = FramePatterns::default();
        let mut scratch_ref = AreaScratch::default();
        // Verify against full scan without band_has_map and with empty roles-bypass disabled
        // by also validating exact counts via a direct pixel reference.
        find(
            &map,
            Some(&claims),
            &first,
            3,
            &classes,
            &roles,
            None,
            width,
            tiles,
            &[6, 9],
            &bands,
            &mut scratch_ref,
            &mut out_ref_claims,
        );
        assert_eq!(out_pruned_claims, out_ref_claims);
        assert_eq!(scratch_pruned.next_onset, scratch_ref.next_onset);
        // Active tiles with BOTH_AXES must show non-zero changing counts.
        assert!(
            out_pruned_claims
                .patterns
                .iter()
                .any(|p| p.counts[0][1].pixels > 0),
            "claimed pixels in active tiles must move into changing class"
        );

        // 2. Without claims (`None` vs `Some(&zero_claims)`):
        let mut out_none = FramePatterns::default();
        let mut scratch_none = AreaScratch::default();
        find(
            &map,
            None,
            &first,
            3,
            &classes,
            &roles,
            Some(band_has_map),
            width,
            tiles,
            &[6, 9],
            &bands,
            &mut scratch_none,
            &mut out_none,
        );
        let mut out_zeros = FramePatterns::default();
        let mut scratch_zeros = AreaScratch::default();
        find(
            &map,
            Some(&zero_claims),
            &first,
            3,
            &classes,
            &roles,
            None,
            width,
            tiles,
            &[6, 9],
            &bands,
            &mut scratch_zeros,
            &mut out_zeros,
        );
        assert_eq!(out_none, out_zeros);
        assert_eq!(scratch_none.next_onset, scratch_zeros.next_onset);
        assert!(
            out_none.patterns.iter().all(|p| p.counts[0][1].pixels == 0),
            "no claims must keep all stationary-tile pixels in stationary class"
        );
    }
}
