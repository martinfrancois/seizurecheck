//! Pattern area: connected patterns of tiles and their pixels per motion class.
//!
//! `docs/architecture/pattern-model.md`, section "Pattern area and verdict", is the design, and
//! `docs/adr/0099-pattern-area-is-the-pixels-of-one-connected-pattern.md` the decision. Tiles are
//! searched in row order and sums are added in tile order, so the result does not depend on how
//! the frame was scanned.

use super::frame_map::{MapPixel, OPPOSITE, SIDES, TileRole, Tiles};
use super::motion::Class;
use crate::flash::counting::Bounds;

/// What the counted pixels of a set of tiles hold, at one pair count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PixelStats {
    /// Pattern pixels on screen with at least the pair count.
    pub(crate) pixels: u64,
    /// The largest pair count among them.
    pub(crate) pairs: u8,
    /// The shortest period among them, in 1/16 pixel.
    pub(crate) shortest: u16,
    /// The longest period among them, in 1/16 pixel.
    pub(crate) longest: u16,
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
            shortest: u16::MAX,
            longest: 0,
            even: 0,
            onset: u32::MAX,
        }
    }
}

impl PixelStats {
    fn add_pixel(&mut self, pixel: MapPixel, first: u32) {
        self.pixels += 1;
        self.pairs = self.pairs.max(pixel.pairs);
        self.shortest = self.shortest.min(pixel.period);
        self.longest = self.longest.max(pixel.period);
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

/// The work buffers of the area stage, kept between frames.
#[derive(Debug, Default)]
pub(crate) struct AreaScratch {
    /// Per pair count, per tile.
    tiles: Vec<Vec<PixelStats>>,
    labels: Vec<u32>,
    stack: Vec<usize>,
}

/// Finds the patterns of the frame whose map is `map` and sums their pixels. A pattern pixel
/// is on screen when it became one at frame `on_screen_from` or before, as `first` holds.
/// `pairs` are the pair counts asked for, the fewest first: a pattern tile has a pixel with the
/// fewest. `roles` says which tiles join into patterns and which are the edge of one.
#[expect(
    clippy::too_many_arguments,
    reason = "one stage with its inputs; a struct for them would be built for this call alone"
)]
pub(crate) fn find(
    map: &[MapPixel],
    first: &[u32],
    on_screen_from: u32,
    classes: &[Class],
    roles: &[TileRole],
    width: usize,
    tiles: Tiles,
    pairs: &[u8],
    scratch: &mut AreaScratch,
    out: &mut FramePatterns,
) {
    scratch.tiles.resize_with(pairs.len(), Vec::new);
    for counts in &mut scratch.tiles {
        counts.clear();
        counts.resize(tiles.count(), PixelStats::default());
    }
    out.patterns.clear();
    out.not_on_screen = 0;
    for (pixel, (&map, &first)) in map.iter().zip(first).enumerate() {
        if map.pairs == 0 {
            continue;
        }
        if first > on_screen_from {
            out.not_on_screen += 1;
            continue;
        }
        let tile = tiles.of(pixel % width, pixel / width);
        for (&least, counts) in pairs.iter().zip(&mut scratch.tiles) {
            if map.pairs >= least {
                counts[tile].add_pixel(map, first);
            }
        }
    }
    let Some(base) = scratch.tiles.first() else {
        return;
    };
    let height = map.len() / width;
    scratch.labels.clear();
    scratch.labels.resize(tiles.count(), 0);
    let counted = |tile: usize| base[tile].pixels > 0;
    for start in 0..tiles.count() {
        if !counted(start) || roles[start] != TileRole::Pattern || scratch.labels[start] != 0 {
            continue;
        }
        let label = u32::try_from(out.patterns.len() + 1).expect("fewer patterns than tiles");
        let mut pattern = Pattern {
            bounds: tile_bounds(start, tiles, width, height),
            counts: vec![[PixelStats::default(); 3]; pairs.len()],
        };
        scratch.labels[start] = label;
        scratch.stack.push(start);
        while let Some(tile) = scratch.stack.pop() {
            pattern.bounds = pattern
                .bounds
                .union(tile_bounds(tile, tiles, width, height));
            add_tile(
                &mut pattern,
                tile,
                class_index(classes[tile]),
                &scratch.tiles,
            );
            for (index, neighbour) in tiles.neighbours(tile) {
                if !counted(neighbour) || scratch.labels[neighbour] != 0 {
                    continue;
                }
                if joins(roles[tile], roles[neighbour], index) {
                    scratch.labels[neighbour] = label;
                    scratch.stack.push(neighbour);
                }
            }
        }
        out.patterns.push(pattern);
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
fn add_tile(pattern: &mut Pattern, tile: usize, class: usize, counts: &[Vec<PixelStats>]) {
    for (sums, counts) in pattern.counts.iter_mut().zip(counts) {
        sums[class].add(&counts[tile]);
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
    use super::{AreaScratch, FramePatterns, Pattern, find};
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
            &firsts,
            on_screen_from,
            &classes,
            roles,
            width,
            tiles,
            &[6, 9],
            &mut AreaScratch::default(),
            &mut out,
        );
        out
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
}
