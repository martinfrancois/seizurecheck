//! The counted pixels of a stationary dot rectangle at each requested pair threshold.

use super::super::{DetectorKey, DotArea, HeldPattern};
use crate::bands::Bands;
use crate::flash::counting::Bounds;
use crate::pattern::area::{self, AreaScratch, FramePatterns};
use crate::pattern::band::Band;
use crate::pattern::detector::plateau::BOTH_AXES;
use crate::pattern::dot_rows::{Projection, rectangle::Rectangle};
use crate::pattern::frame_map::{self, MapPixel, MapRule, TileRole, Tiles};
use crate::pattern::motion::Class;
use crate::pattern::scan::{Chains, Staging};

#[derive(Clone, Debug)]
pub(in crate::pattern::detector) struct Dots {
    left: usize,
    top: usize,
    width: usize,
    onset: u32,
    /// Pair counts of pixels in connected patterns inside the proved rectangle.
    coverage: Vec<u8>,
    roles: Vec<TileRole>,
    tiles: Tiles,
    area: AreaScratch,
    found: FramePatterns,
}

pub(in crate::pattern::detector) struct Native<'a> {
    pub(in crate::pattern::detector) width: usize,
    pub(in crate::pattern::detector) tiles: Tiles,
    pub(in crate::pattern::detector) classes: &'a [Class],
    pub(in crate::pattern::detector) map: &'a [MapPixel],
    pub(in crate::pattern::detector) first: &'a [u32],
    pub(in crate::pattern::detector) claims: &'a [u8],
    pub(in crate::pattern::detector) area: &'a AreaScratch,
    pub(in crate::pattern::detector) pairs: &'a [u8],
    pub(in crate::pattern::detector) on_screen_from: u32,
}

impl Dots {
    pub(super) fn measure(
        frame: &[u32],
        stride: usize,
        key: DetectorKey,
        band: &Band,
        pairs: &[u8],
        onset: u32,
    ) -> Option<Self> {
        let panel = Rectangle::find(frame, stride, key.critical_difference, band)?;
        let width = panel.width;
        let size = panel.pixels.len();
        let height = size / width;
        let bands = Bands::new(width);
        let mut staged = Staging::default();
        let rows = Projection::find(&panel.pixels, width, band)?;
        let projection = rows.apply(&panel.pixels, &bands, &mut staged.dot_rows);
        let mut chains = Chains::new(width, height);
        let tiles = Tiles::new(band.tile, width, height);
        let mut map = vec![MapPixel::default(); size];
        let mut roles = Vec::new();
        frame_map::build(
            &mut chains,
            |chains: &mut Chains, direction| {
                chains.scan(
                    direction,
                    projection,
                    key.critical_difference,
                    band,
                    &bands,
                    &mut staged.samples,
                );
            },
            tiles,
            MapRule {
                strong_pairs: key.least_pairs,
                finest: band.finest,
                checkerboards_exempt: key.checkerboards_exempt,
                dot_pitch: Some(rows.pitch),
            },
            &bands,
            &mut map,
            &mut roles,
        );
        let mut area = AreaScratch::default();
        let mut found = FramePatterns::default();
        area::find(
            &map,
            None,
            &vec![onset; size],
            onset,
            &vec![Class::Stationary; tiles.count()],
            &roles,
            None,
            width,
            tiles,
            pairs,
            &bands,
            &mut area,
            &mut found,
        );
        if found.patterns.is_empty() {
            return None;
        }
        let coverage = map.into_iter().map(|pixel| pixel.pairs).collect();
        Some(Self {
            left: panel.left,
            top: panel.top,
            width,
            onset,
            coverage,
            roles,
            tiles,
            area,
            found,
        })
    }

    /// The rectangle's patterns at each pair threshold of `native.pairs`, with the pixels they
    /// add to the native count of the frame and take from it.
    pub(in crate::pattern::detector) fn areas(&mut self, native: &Native<'_>) -> Vec<DotArea> {
        let height = self.coverage.len() / self.width;
        let roles = self.roles_over(native, height);
        self.area.components(
            [self.width, height],
            self.tiles,
            &vec![Class::Stationary; self.tiles.count()],
            &roles,
            &mut self.found,
        );
        let mature = self.onset <= native.on_screen_from;
        let mut areas = self.found_areas(native, mature);
        self.count_against(native, mature, &mut areas);
        areas
    }

    /// The roles of the rectangle's tiles over the native frame: a tile is dropped when a
    /// native tile under one of its corners is not stationary, and when it holds a pixel of a
    /// native pattern that is claimed along both axes.
    fn roles_over(&self, native: &Native<'_>, height: usize) -> Vec<TileRole> {
        let mut roles = self.roles.clone();
        for (tile, role) in roles.iter_mut().enumerate() {
            let x = tile % self.tiles.columns * self.tiles.side;
            let y = tile / self.tiles.columns * self.tiles.side;
            let right = (x + self.tiles.side).min(self.width) - 1;
            let bottom = (y + self.tiles.side).min(height) - 1;
            // Native and panel tiles have equal sides but different origins.
            // A panel tile meets at most four native tiles, one at each corner.
            if [x, right].into_iter().any(|col| {
                [y, bottom].into_iter().any(|row| {
                    native.classes[native.tiles.of(self.left + col, self.top + row)]
                        != Class::Stationary
                })
            }) {
                *role = TileRole::Dropped;
            }
        }
        for y in 0..height {
            let start = (self.top + y) * native.width + self.left;
            for (x, &claim) in native.claims[start..start + self.width].iter().enumerate() {
                if claim == BOTH_AXES && native.map[start + x].pairs > 0 {
                    roles[self.tiles.of(x, y)] = TileRole::Dropped;
                }
            }
        }
        roles
    }

    /// One area per pair threshold of `native.pairs`, each with the found patterns that hold a
    /// pixel at that threshold, their bounds in the native frame.
    fn found_areas(&self, native: &Native<'_>, mature: bool) -> Vec<DotArea> {
        let left = u32::try_from(self.left).expect("a frame width");
        let top = u32::try_from(self.top).expect("a frame height");
        let mut areas: Vec<_> = native.pairs.iter().map(|_| DotArea::default()).collect();
        for pattern in &self.found.patterns {
            let bounds = Bounds {
                left: left + pattern.bounds.left,
                top: top + pattern.bounds.top,
                right: left + pattern.bounds.right,
                bottom: top + pattern.bounds.bottom,
            };
            for (area, counts) in areas.iter_mut().zip(&pattern.counts) {
                let stats = counts[0];
                if stats.pixels > 0 {
                    area.components.push(HeldPattern {
                        stats,
                        bounds,
                        mature,
                    });
                }
            }
        }
        areas
    }

    /// Counts each counted pixel of the rectangle into the area of every pair threshold its
    /// count reaches, by what the native frame holds at the same pixel. A mature rectangle counts
    /// a pixel the native frame does not keep at that threshold into `mature_added`, and a pixel
    /// the native frame holds for too short a time into `short_removed`. A rectangle that is not
    /// mature counts a pixel the native frame neither keeps nor holds for too short a time into
    /// `short_added`.
    fn count_against(&self, native: &Native<'_>, mature: bool, areas: &mut [DotArea]) {
        for (row, coverage) in self.coverage.chunks_exact(self.width).enumerate() {
            let y = self.top + row;
            for (col, &count) in coverage.iter().enumerate() {
                if count < native.pairs[0] || !self.area.counted(self.tiles.of(col, row)) {
                    continue;
                }
                let x = self.left + col;
                let i = y * native.width + x;
                let mapped = native.map[i].pairs;
                let short =
                    mapped > 0 && native.first.get(i).copied().unwrap_or(0) > native.on_screen_from;
                let kept = !short
                    && mapped >= native.pairs[0]
                    && native.area.counted(native.tiles.of(x, y));
                for (&least, area) in native
                    .pairs
                    .iter()
                    .zip(areas.iter_mut())
                    .take_while(|&(least, _)| *least <= count)
                {
                    if mature {
                        area.mature_added += u64::from(!kept || mapped < least);
                        area.short_removed += u64::from(short);
                    } else {
                        area.short_added += u64::from(!kept && !short);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_native_turn_at_a_hole_in_the_held_rows_separates_the_tiles() {
        let tiles = Tiles::new(2, 6, 2);
        let classes = [Class::Stationary; 3];
        let roles = vec![TileRole::Pattern; 3];
        let mut map = [MapPixel::with_pairs(6); 12];
        map[2] = MapPixel::default();
        let mut area = AreaScratch::default();
        let mut found = FramePatterns::default();
        area::find(
            &map,
            None,
            &[1; 12],
            1,
            &classes,
            &roles,
            None,
            6,
            tiles,
            &[6],
            &Bands::new(6),
            &mut area,
            &mut found,
        );
        let mut dots = Dots {
            left: 0,
            top: 0,
            width: 6,
            onset: 1,
            coverage: map.iter().map(|p| p.pairs).collect(),
            roles,
            tiles,
            area,
            found,
        };
        // Only this native pixel is mapped, in the middle of the three tiles.
        let mut native_map = [MapPixel::default(); 12];
        native_map[2] = MapPixel::with_pairs(6);
        let mut claims = [0; 12];
        let mut native_area = AreaScratch::default();
        area::find(
            &native_map,
            Some(&claims),
            &[1; 12],
            1,
            &classes,
            &dots.roles,
            None,
            6,
            tiles,
            &[6],
            &Bands::new(6),
            &mut native_area,
            &mut FramePatterns::default(),
        );
        for (claim, expected) in [(0, vec![11]), (BOTH_AXES, vec![4, 4])] {
            claims[2] = claim;
            let native = Native {
                width: 6,
                tiles,
                classes: &classes,
                map: &native_map,
                claims: &claims,
                first: &[1; 12],
                area: &native_area,
                pairs: &[6],
                on_screen_from: 1,
            };
            let areas = dots.areas(&native);
            let counts: Vec<_> = areas[0].components.iter().map(|c| c.stats.pixels).collect();
            assert_eq!(counts, expected);
        }
    }
}
