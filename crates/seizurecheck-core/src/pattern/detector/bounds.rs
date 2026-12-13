//! Bounds on pattern area that need no motion classes. An inconclusive frame requires
//! the detailed detector's history for the video.

use std::collections::VecDeque;
use std::sync::Arc;

use super::{
    BandTiles, ChainSample, Chains, Dropped, MapPixel, MapRule, PatternDetector, Projection,
    Staging, TileRole, TileTests, Tiles, Timeline, frame_map, plateau,
};
use crate::bands::Bands;
use crate::pattern::scan;

/// The number of earlier pictures kept for an exact presence check. An interval containing
/// more pictures goes through the detailed detector when its mapped area reaches a limit.
pub(crate) const RETAINED_PLANES: usize = 32;

/// Compact representation of an earlier frame's pattern presence.
#[derive(Clone, Debug, Default)]
enum RecentData {
    /// Proven to have zero mapped pattern pixels (`!has_possible_edge` or `covered == 0`).
    #[default]
    Empty,
    /// Shared luminance plane retained without copying; scanned lazily if `mature_pixels` runs.
    Luminance(Arc<Vec<u32>>),
    /// Packed 1-bit-per-pixel presence map (`map[i].pairs > 0`).
    Presence(Arc<Vec<u32>>),
}

#[derive(Clone, Debug, Default)]
struct RecentPlane {
    mapped: Option<bool>,
    number: u32,
    data: RecentData,
}

impl RecentPlane {
    /// Packs `map[i].pairs > 0` into 1 bit per pixel, returning any replaced luminance buffer.
    fn store_presence(&mut self, map: &[MapPixel]) -> Option<Arc<Vec<u32>>> {
        let bits = pack_presence(map);
        let old = core::mem::replace(&mut self.data, RecentData::Presence(bits));
        match old {
            RecentData::Luminance(plane) => Some(plane),
            RecentData::Empty | RecentData::Presence(_) => None,
        }
    }
}

fn pack_presence(map: &[MapPixel]) -> Arc<Vec<u32>> {
    Arc::new(
        map.chunks(32)
            .map(|pixels| {
                pixels.iter().enumerate().fold(0, |word, (bit, pixel)| {
                    word | (u32::from(pixel.pairs > 0) << bit)
                })
            })
            .collect(),
    )
}

#[derive(Clone, Debug, Default)]
pub(super) struct RecentPlanes(VecDeque<RecentPlane>);

impl RecentPlanes {
    fn push(&mut self, number: u32, data: RecentData, recycled: &mut Vec<Arc<Vec<u32>>>) {
        if self.0.len() == RETAINED_PLANES
            && let Some(evicted) = self.0.pop_front()
            && let RecentData::Luminance(plane) = evicted.data
        {
            recycled.push(plane);
        }
        self.0.push_back(RecentPlane {
            number,
            data,
            mapped: None,
        });
    }

    fn push_repeat(&mut self, number: u32, recycled: &mut Vec<Arc<Vec<u32>>>) {
        let (data, mapped) = self.0.back().map_or((RecentData::Empty, None), |prev| {
            (prev.data.clone(), prev.mapped)
        });
        self.push(number, data, recycled);
        if let Some(back) = self.0.back_mut() {
            back.mapped = mapped;
        }
    }

    fn set_back(&mut self, data: RecentData, recycled: &mut Vec<Arc<Vec<u32>>>) {
        if let Some(back) = self.0.back_mut()
            && let RecentData::Luminance(plane) = core::mem::replace(&mut back.data, data)
        {
            recycled.push(plane);
        }
    }
}

/// Certification summary of the most recently bounded frame, reused in O(1) on exact repeats.
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum LastBound {
    #[default]
    None,
    /// Certified empty (`!has_possible_edge` or `covered == 0`).
    Empty,
    /// Certified below every rule's area limit without `scan_map` (`0 < covered <= limit`).
    UnderCovered,
    /// Certified via `scan_map` with `mapped <= limit` and exact `dropped`.
    UnderMapped(Dropped),
    /// Exceeded `mapped` limit; `self.map` already holds this frame's map with exact `dropped`.
    OverMapped {
        dropped: Dropped,
        mapped: u64,
        cross_checked: bool,
    },
}

/// Active row and column bitsets and mapped pixel count built from exact `map` (`p.pairs > 0`).
fn map_active_masks_and_count(map: &[MapPixel], width: usize) -> (u64, Vec<u64>, Vec<u64>) {
    let height = map.len() / width;
    let mut rows = vec![0_u64; height.div_ceil(64)];
    let mut cols = vec![0_u64; width.div_ceil(64)];
    let mut mapped = 0_u64;
    for (row, slice) in map.chunks_exact(width).enumerate() {
        let mut any = false;
        for (col, pixel) in slice.iter().enumerate() {
            if pixel.pairs > 0 {
                mapped += 1;
                cols[col / 64] |= 1_u64 << (col % 64);
                any = true;
            }
        }
        if any {
            rows[row / 64] |= 1_u64 << (row % 64);
        }
    }
    (mapped, rows, cols)
}

/// Active row and column bitsets built from exact `map` (`p.pairs > 0`).
fn map_active_masks(map: &[MapPixel], width: usize) -> (Vec<u64>, Vec<u64>) {
    let (_, rows, cols) = map_active_masks_and_count(map, width);
    (rows, cols)
}

/// Reusable per-worker scratch buffers for stateless spatial bound and frame-map pre-scans.
#[derive(Debug, Default)]
pub(crate) struct PreScanScratch {
    pub(crate) bound_lines: Option<scan::BoundLines>,
    pub(crate) dot_rows: Vec<u32>,
    chains: Option<Chains>,
    samples: Vec<ChainSample>,
    map: Vec<MapPixel>,
    roles: Vec<TileRole>,
    band_tests: Vec<BandTiles<TileTests>>,
    union_marks: [Vec<u64>; 2],
    edge_cache: [scan::EdgeCache; 2],
    compact: [Vec<u16>; 4],
    raster: Vec<[u16; 4]>,
    touched: Vec<usize>,
}

/// Result of the stateless spatial pre-scan for one pattern detector on one frame.
#[derive(Debug)]
pub(crate) enum PreScanned {
    /// Proven to have zero possible stripe edges or `covered == 0`.
    Empty,
    /// Certified below every rule's area limit without `scan_map`, by the sum of the covered
    /// pixels over the directions or by the pixels any direction covers, and checked against
    /// cross-active plateaus.
    UnderCovered(Option<bool>),
    /// `scan_map` ran and produced `mapped == 0`.
    MappedZero(Dropped),
    /// `scan_map` ran with `0 < mapped <= limit`, checked against cross-active plateaus,
    /// and packed into a 1-bit presence map.
    UnderMapped {
        dropped: Dropped,
        presence: Arc<Vec<u32>>,
    },
    LargePresence {
        dropped: Dropped,
        mapped: u64,
        presence: Arc<Vec<u32>>,
    },
    /// `scan_map` ran with `mapped > limit`; caller must check `mature_pixels` in frame order.
    OverMapped {
        dropped: Dropped,
        mapped: u64,
        map: Vec<MapPixel>,
        roles: Vec<TileRole>,
        active_rows: Vec<u64>,
        active_cols: Vec<u64>,
        needs_cross_check: bool,
    },
    /// Spatial bound + plateau cross-check was inconclusive; detailed history is required.
    /// Carries `Some(mapped > 0)` when `scan_map` already ran before the plateau cross-check.
    Unresolved(Option<bool>),
}

impl PreScanned {
    /// Whether the spatial pre-scan already proved the frame's pattern map empty or nonempty.
    pub(crate) fn known_mapped(&self) -> Option<bool> {
        match self {
            Self::Empty | Self::MappedZero(_) => Some(false),
            Self::UnderCovered(mapped) | Self::Unresolved(mapped) => *mapped,
            Self::UnderMapped { presence, .. } | Self::LargePresence { presence, .. } => {
                Some(presence.iter().any(|&word| word != 0))
            }
            Self::OverMapped { mapped, .. } => Some(*mapped > 0),
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "source plane, projected plane, detector parameters, covered bounds, worker scratch and limit"
)]
fn finish_prescan_from_covered(
    luminance: &[u32],
    pattern_plane: &[u32],
    width: usize,
    critical: crate::rule_set::CriticalDifference,
    band: &crate::pattern::Band,
    least_pairs: u8,
    checkerboards_exempt: bool,
    projection: Option<Projection>,
    block_ranges: &[(u32, u32)],
    covered_bounds: &(scan::CoveredBounds, bool),
    cache: &scan::EdgeCache,
    peer: Option<&scan::EdgeCache>,
    prior: &mut Option<(Vec<TileTests>, Vec<u32>)>,
    retain: bool,
    compact: &mut [Vec<u16>; 4],
    raster: &mut Vec<[u16; 4]>,
    touched: &mut Vec<usize>,
    lines: Option<&scan::BoundLines>,
    bands: &Bands,
    chains: &mut Option<Chains>,
    samples: &mut Vec<ChainSample>,
    map: &mut Vec<MapPixel>,
    roles: &mut Vec<TileRole>,
    band_tests: &mut Vec<BandTiles<TileTests>>,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> PreScanned {
    let (covered_bounds, sum_exceeded) = covered_bounds;
    if covered_bounds.covered == 0 {
        return PreScanned::Empty;
    }
    let needs_cross_check = projection.is_some() || covered_bounds.any_row_plateau;
    let blocks = Some(block_ranges);
    let cross_check = |rows: &[u64], cols: &[u64]| {
        needs_cross_check
            && plateau::possible_cross_active(luminance, width, critical, bands, rows, cols, blocks)
    };
    let rule = MapRule {
        strong_pairs: least_pairs,
        finest: band.finest,
        checkerboards_exempt,
        dot_pitch: projection.map(|p| p.pitch),
    };
    if !exceeds(covered_bounds.covered as u64) {
        if cross_check(&covered_bounds.active_rows, &covered_bounds.active_cols) {
            if !sum_exceeded {
                return PreScanned::Unresolved(None);
            }
        } else {
            let present = if least_pairs >= 2 && projection.is_none() && !*sum_exceeded {
                lines.and_then(|lines| cache.sparse_presence(lines, band, rule, raster, touched))
            } else {
                None
            };
            return PreScanned::UnderCovered(present);
        }
    }
    let tiles = Tiles::new(band.tile, width, luminance.len() / width);
    if least_pairs >= 2 && projection.is_none() && band.tile <= 32 && scan::short_periods(band) {
        let mut dirty = Vec::new();
        let reuse = peer.filter(|_| prior.is_some()).map(|prev| {
            dirty.resize(tiles.count(), false);
            (prev, dirty.as_mut_slice())
        });
        scan::compact_planes(
            compact,
            width,
            pattern_plane,
            critical,
            band,
            cache,
            lines.unwrap(),
            least_pairs,
            reuse,
        );
        let result =
            frame_map::compact_presence(compact, tiles, width, rule, prior, &dirty, retain);
        return finish_compact_presence(
            result,
            width,
            luminance.len() / width,
            needs_cross_check.then_some(cross_check),
            exceeds,
        );
    }
    let chains = chains.get_or_insert_with(|| Chains::new(width, luminance.len() / width));
    if map.len() != luminance.len() {
        map.resize(luminance.len(), MapPixel::default());
    }
    let dropped = frame_map::build_with_scratch(
        chains,
        |chains, direction| {
            if least_pairs != 0 {
                chains.scan_cached(
                    direction,
                    pattern_plane,
                    critical,
                    band,
                    cache,
                    lines.expect("coverage supplied lines"),
                );
            } else {
                chains.scan(direction, pattern_plane, critical, band, bands, samples);
            }
        },
        tiles,
        rule,
        bands,
        map,
        roles,
        band_tests,
    );
    finish_detailed_map(
        dropped,
        map,
        roles,
        width,
        needs_cross_check,
        cross_check,
        exceeds,
    )
}

fn finish_detailed_map(
    dropped: Dropped,
    map: &[MapPixel],
    roles: &[TileRole],
    width: usize,
    needs_cross_check: bool,
    cross_check: impl Fn(&[u64], &[u64]) -> bool,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> PreScanned {
    let (mapped, active_rows, active_cols) = map_active_masks_and_count(map, width);
    if mapped == 0 {
        return PreScanned::MappedZero(dropped);
    }
    if !exceeds(mapped) {
        if cross_check(&active_rows, &active_cols) {
            return PreScanned::Unresolved(Some(true));
        }
        let presence = pack_presence(map);
        return PreScanned::UnderMapped { dropped, presence };
    }
    PreScanned::OverMapped {
        dropped,
        mapped,
        map: map.to_vec(),
        roles: roles.to_vec(),
        active_rows,
        active_cols,
        needs_cross_check,
    }
}

fn finish_compact_presence(
    (dropped, mapped, packed): (Dropped, u64, Vec<u32>),
    width: usize,
    height: usize,
    cross_check: Option<impl Fn(&[u64], &[u64]) -> bool>,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> PreScanned {
    if mapped == 0 {
        return PreScanned::MappedZero(dropped);
    }
    if let Some(cross_check) = cross_check {
        let mut active_rows = vec![0u64; height.div_ceil(64)];
        let mut active_cols = vec![0u64; width.div_ceil(64)];
        for (index, &word) in packed.iter().enumerate() {
            let mut remaining = word;
            while remaining != 0 {
                let pixel = index * 32 + remaining.trailing_zeros() as usize;
                let row = pixel / width;
                let col = pixel % width;
                active_rows[row / 64] |= 1 << (row % 64);
                active_cols[col / 64] |= 1 << (col % 64);
                remaining &= remaining - 1;
            }
        }
        if cross_check(&active_rows, &active_cols) {
            return PreScanned::Unresolved(Some(true));
        }
    }
    if exceeds(mapped) {
        return PreScanned::LargePresence {
            dropped,
            mapped,
            presence: Arc::new(packed),
        };
    }
    PreScanned::UnderMapped {
        dropped,
        presence: Arc::new(packed),
    }
}

/// Runs the stateless spatial bound (and, if needed, frame map) pre-scan for one detector.
#[expect(
    clippy::too_many_arguments,
    reason = "luminance plane, detector parameters, block ranges, local bands/scratch and area limit"
)]
pub(crate) fn pre_scan_bound_single(
    luminance: &[u32],
    width: usize,
    critical: crate::rule_set::CriticalDifference,
    band: &crate::pattern::Band,
    least_pairs: u8,
    checkerboards_exempt: bool,
    block_ranges: &[(u32, u32)],
    range: (u32, u32),
    bands: &Bands,
    scratch: &mut PreScanScratch,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> PreScanned {
    if !critical.has_possible_edge(range.0, range.1) {
        return PreScanned::Empty;
    }
    let PreScanScratch {
        bound_lines,
        dot_rows,
        chains,
        samples,
        map,
        roles,
        band_tests,
        union_marks,
        edge_cache,
        compact,
        raster,
        touched,
    } = scratch;
    let projection = Projection::find(luminance, width, band);
    let plane = projection.map_or(luminance, |p| p.apply(luminance, bands, dot_rows));
    let cov_block_ranges = projection.is_none().then_some(block_ranges);
    let [bounds] = if least_pairs == 0 {
        [(
            scan::covered_pixels_bounded(
                plane,
                width,
                critical,
                band,
                least_pairs,
                cov_block_ranges,
                bands,
                bound_lines,
                exceeds,
            ),
            false,
        )]
    } else {
        scan::covered_union(
            plane,
            width,
            [critical],
            None,
            band,
            least_pairs,
            cov_block_ranges,
            bound_lines,
            union_marks,
            edge_cache,
            exceeds,
        )
    };
    finish_prescan_from_covered(
        luminance,
        plane,
        width,
        critical,
        band,
        least_pairs,
        checkerboards_exempt,
        projection,
        block_ranges,
        &bounds,
        &edge_cache[0],
        None,
        &mut None,
        false,
        compact,
        raster,
        touched,
        bound_lines.as_ref(),
        bands,
        chains,
        samples,
        map,
        roles,
        band_tests,
        exceeds,
    )
}

/// Runs the fused stateless spatial bound (and, if needed, frame map) pre-scan for a peer pair.
#[expect(
    clippy::too_many_arguments,
    reason = "shared plane, two critical differences, cutoff, band, block ranges, scratch and limit"
)]
pub(crate) fn pre_scan_bound_pair(
    luminance: &[u32],
    width: usize,
    crit_a: crate::rule_set::CriticalDifference,
    crit_b: crate::rule_set::CriticalDifference,
    cutoff: u32,
    band: &crate::pattern::Band,
    least_pairs: u8,
    checkerboards_exempt_a: bool,
    checkerboards_exempt_b: bool,
    block_ranges: &[(u32, u32)],
    range: (u32, u32),
    bands: &Bands,
    scratch: &mut PreScanScratch,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> (PreScanned, PreScanned) {
    if !crit_a.has_possible_edge(range.0, range.1) && !crit_b.has_possible_edge(range.0, range.1) {
        return (PreScanned::Empty, PreScanned::Empty);
    }
    let PreScanScratch {
        bound_lines,
        dot_rows,
        chains,
        samples,
        map,
        roles,
        band_tests,
        union_marks,
        edge_cache,
        compact,
        raster,
        touched,
    } = scratch;
    let projection = Projection::find(luminance, width, band);
    let plane = projection.map_or(luminance, |p| p.apply(luminance, bands, dot_rows));
    let cov_block_ranges = projection.is_none().then_some(block_ranges);
    let (cov_a, cov_b) = if least_pairs == 0 {
        let (a, b) = scan::covered_pixels_bounded_pair(
            plane,
            width,
            crit_a,
            crit_b,
            cutoff,
            band,
            least_pairs,
            cov_block_ranges,
            bands,
            bound_lines,
            exceeds,
        );
        ((a, false), (b, false))
    } else {
        let [a, b] = scan::covered_union(
            plane,
            width,
            [crit_a, crit_b],
            Some(cutoff),
            band,
            least_pairs,
            cov_block_ranges,
            bound_lines,
            union_marks,
            edge_cache,
            exceeds,
        );
        (a, b)
    };
    let mut prior = None;
    let retain =
        checkerboards_exempt_a == checkerboards_exempt_b && exceeds(cov_b.0.covered as u64);
    let mut finish = |critical, checkerboards_exempt, coverage, index: usize, peer, keep| {
        finish_prescan_from_covered(
            luminance,
            plane,
            width,
            critical,
            band,
            least_pairs,
            checkerboards_exempt,
            projection,
            block_ranges,
            coverage,
            &edge_cache[index],
            peer,
            &mut prior,
            keep,
            compact,
            raster,
            touched,
            bound_lines.as_ref(),
            bands,
            chains,
            samples,
            map,
            roles,
            band_tests,
            exceeds,
        )
    };
    let res_a = finish(crit_a, checkerboards_exempt_a, &cov_a, 0, None, retain);
    if matches!(res_a, PreScanned::Unresolved(_)) {
        return (res_a, PreScanned::Unresolved(None));
    }
    let res_b = finish(
        crit_b,
        checkerboards_exempt_b,
        &cov_b,
        1,
        Some(&edge_cache[0]),
        false,
    );
    (res_a, res_b)
}

impl PatternDetector {
    /// Applies a pre-scanned spatial bound result in exact frame order.
    #[expect(
        clippy::too_many_arguments,
        reason = "frame metadata, pre-scanned result, staging, recycled planes and limit predicate"
    )]
    pub(crate) fn apply_prescanned_bound(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &Arc<Vec<u32>>,
        block_ranges: &[(u32, u32)],
        prescanned: PreScanned,
        bands: &Bands,
        staging: &mut Staging,
        recycled: &mut Vec<Arc<Vec<u32>>>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        let areas = self.apply_prescanned_bound_inner(
            number,
            timeline,
            end,
            luminance,
            block_ranges,
            prescanned,
            bands,
            staging,
            recycled,
            exceeds,
        );
        self.settle_bound(number, luminance, areas, recycled)
    }

    /// Keeps the bound history exact for later frames when frame `number` is inconclusive:
    /// the frame's picture stays in `recent` and no repeat reuses a stale certification.
    fn settle_bound(
        &mut self,
        number: u32,
        luminance: &Arc<Vec<u32>>,
        areas: Option<(Dropped, u64)>,
        recycled: &mut Vec<Arc<Vec<u32>>>,
    ) -> Option<(Dropped, u64)> {
        if areas.is_none() {
            self.last_bound = LastBound::None;
            if self
                .recent
                .0
                .back()
                .is_none_or(|entry| entry.number != number)
            {
                self.recent.push(
                    number,
                    RecentData::Luminance(Arc::clone(luminance)),
                    recycled,
                );
            }
        }
        areas
    }

    /// Whether the first pass already proved the map of this frame empty or nonempty.
    pub(crate) fn bound_presence(&self, number: u32) -> Option<bool> {
        let latest = self.recent.0.back().filter(|r| r.number == number)?;
        match &latest.data {
            RecentData::Empty => Some(false),
            RecentData::Presence(bits) => Some(bits.iter().any(|&word| word != 0)),
            RecentData::Luminance(_) => latest.mapped,
        }
    }

    /// Whether frame `number`, the newest bounded, is proven to have no pattern pixel.
    pub(crate) fn bound_map_empty(&self, number: u32) -> bool {
        self.recent
            .0
            .back()
            .is_some_and(|entry| entry.number == number && matches!(entry.data, RecentData::Empty))
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "frame metadata, pre-scanned result, staging, recycled planes and limit predicate"
    )]
    fn apply_prescanned_bound_inner(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &Arc<Vec<u32>>,
        block_ranges: &[(u32, u32)],
        prescanned: PreScanned,
        bands: &Bands,
        staging: &mut Staging,
        recycled: &mut Vec<Arc<Vec<u32>>>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        match prescanned {
            PreScanned::Empty => {
                self.recent.push(number, RecentData::Empty, recycled);
                self.last_bound = LastBound::Empty;
                Some((Dropped::default(), 0))
            }
            PreScanned::UnderCovered(mapped) => {
                self.recent.push(
                    number,
                    RecentData::Luminance(Arc::clone(luminance)),
                    recycled,
                );
                self.recent.0.back_mut().unwrap().mapped = mapped;
                self.last_bound = LastBound::UnderCovered;
                Some((Dropped::default(), 0))
            }
            PreScanned::MappedZero(dropped) => {
                self.recent.push(number, RecentData::Empty, recycled);
                self.last_bound = LastBound::UnderMapped(dropped);
                Some((dropped, 0))
            }
            PreScanned::UnderMapped { dropped, presence } => {
                self.recent
                    .push(number, RecentData::Presence(presence), recycled);
                self.last_bound = LastBound::UnderMapped(dropped);
                Some((dropped, 0))
            }
            PreScanned::LargePresence {
                dropped,
                mapped,
                presence,
            } => {
                self.recent
                    .push(number, RecentData::Presence(presence), recycled);
                let mature =
                    self.mature_pixels(number, timeline, end?, bands, staging, recycled, exceeds)?;
                if exceeds(mature) && self.probe.certified(number) != mature {
                    self.last_bound = LastBound::None;
                    return None;
                }
                self.last_bound = LastBound::OverMapped {
                    dropped,
                    mapped,
                    cross_checked: true,
                };
                Some((dropped, mapped - mature))
            }
            PreScanned::OverMapped {
                dropped,
                mapped,
                map,
                roles,
                active_rows,
                active_cols,
                needs_cross_check,
            } => {
                self.map = map;
                self.roles = roles;
                self.recent.push(
                    number,
                    RecentData::Luminance(Arc::clone(luminance)),
                    recycled,
                );
                self.recent.0.back_mut().unwrap().mapped = Some(mapped > 0);
                let mature =
                    self.mature_pixels(number, timeline, end?, bands, staging, recycled, exceeds)?;
                if exceeds(mature) && self.probe.certified(number) != mature {
                    self.last_bound = LastBound::None;
                    return None;
                }
                let cross_checked = mature > 0;
                if cross_checked
                    && needs_cross_check
                    && plateau::possible_cross_active(
                        luminance,
                        self.width,
                        self.key.critical_difference,
                        bands,
                        &active_rows,
                        &active_cols,
                        Some(block_ranges),
                    )
                {
                    self.last_bound = LastBound::None;
                    return None;
                }
                self.last_bound = LastBound::OverMapped {
                    dropped,
                    mapped,
                    cross_checked,
                };
                Some((dropped, mapped - mature))
            }
            PreScanned::Unresolved(mapped) => {
                if mapped.is_some() {
                    self.recent.push(
                        number,
                        RecentData::Luminance(Arc::clone(luminance)),
                        recycled,
                    );
                    self.recent.0.back_mut().unwrap().mapped = mapped;
                }
                self.last_bound = LastBound::None;
                None
            }
        }
    }
    /// Returns the dropped area and the young pixel count needed for short-pattern warnings.
    /// A zero count also stands for an area below every rule's limit. Mature patterns, held
    /// observations and bounded stripe turns need the detailed pass when a bound is inconclusive.
    #[expect(
        clippy::too_many_arguments,
        reason = "the source frame, timing, block envelopes, peer result and shared scan buffers"
    )]
    pub(crate) fn check_bound(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &Arc<Vec<u32>>,
        block_ranges: &[(u32, u32)],
        range: (u32, u32),
        repeated: bool,
        peer: Option<&Self>,
        bands: &Bands,
        staging: &mut Staging,
        recycled: &mut Vec<Arc<Vec<u32>>>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        let areas = self.check_bound_inner(
            number,
            timeline,
            end,
            luminance,
            block_ranges,
            range,
            repeated,
            peer,
            bands,
            staging,
            recycled,
            exceeds,
        );
        self.settle_bound(number, luminance, areas, recycled)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the source frame, timing, block envelopes, peer result and shared scan buffers"
    )]
    fn check_bound_inner(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &Arc<Vec<u32>>,
        block_ranges: &[(u32, u32)],
        range: (u32, u32),
        repeated: bool,
        peer: Option<&Self>,
        bands: &Bands,
        staging: &mut Staging,
        recycled: &mut Vec<Arc<Vec<u32>>>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        let lum: &[u32] = luminance.as_slice();
        if repeated && range.0 != range.1 {
            self.repeat(number, lum);
            if self.hold.at(number).is_some() {
                self.recent.push_repeat(number, recycled);
                return None;
            }
        }
        // On an agreeing within-frame peer that already certified this frame, reuse its
        // per-frame bound outcome directly without re-scanning the 8 MB plane.
        if let Some(peer) = peer {
            return self.check_bound_from_peer(
                number,
                timeline,
                end,
                luminance,
                block_ranges,
                peer,
                bands,
                staging,
                recycled,
                exceeds,
            );
        }
        // O(1) exact repeat-frame certification when hold did not trigger.
        if repeated && !matches!(self.last_bound, LastBound::None) {
            self.recent.push_repeat(number, recycled);
            return match self.last_bound {
                LastBound::Empty | LastBound::UnderCovered => Some((Dropped::default(), 0)),
                LastBound::UnderMapped(dropped) => Some((dropped, 0)),
                LastBound::OverMapped {
                    dropped,
                    mapped,
                    cross_checked,
                } => {
                    let mature = self
                        .mature_pixels(number, timeline, end?, bands, staging, recycled, exceeds)?;
                    if exceeds(mature) && self.probe.certified(number) != mature {
                        self.last_bound = LastBound::None;
                        return None;
                    }
                    if mature > 0 && !cross_checked {
                        let (active_rows, active_cols) = map_active_masks(&self.map, self.width);
                        if plateau::possible_cross_active(
                            lum,
                            self.width,
                            self.key.critical_difference,
                            bands,
                            &active_rows,
                            &active_cols,
                            Some(block_ranges),
                        ) {
                            self.last_bound = LastBound::None;
                            return None;
                        }
                        self.last_bound = LastBound::OverMapped {
                            dropped,
                            mapped,
                            cross_checked: true,
                        };
                    }
                    Some((dropped, mapped - mature))
                }
                LastBound::None => unreachable!(),
            };
        }
        let critical = self.key.critical_difference;
        if !critical.has_possible_edge(range.0, range.1) {
            self.recent.push(number, RecentData::Empty, recycled);
            self.last_bound = LastBound::Empty;
            return Some((Dropped::default(), 0));
        }
        let projection = Projection::find(lum, self.width, &self.band);
        let plane = projection.map_or(lum, |p| p.apply(lum, bands, &mut staging.dot_rows));
        let cov_block_ranges = projection.is_none().then_some(block_ranges);
        let covered_bounds = scan::covered_pixels_bounded(
            plane,
            self.width,
            critical,
            &self.band,
            self.key.least_pairs,
            cov_block_ranges,
            bands,
            &mut staging.bound_lines,
            exceeds,
        );
        self.finish_bound_from_covered(
            number,
            timeline,
            end,
            luminance,
            block_ranges,
            projection.is_some(),
            &covered_bounds,
            bands,
            staging,
            recycled,
            exceeds,
        )
    }

    /// Evaluates bounds for two detectors sharing one luminance plane (a peer pair
    /// whose critical differences disagree only above `cutoff`) in a single fused
    /// scan over the plane.
    #[expect(
        clippy::too_many_arguments,
        reason = "two detectors, shared plane, cutoff, timeline, staging, recycled planes and limit"
    )]
    pub(crate) fn check_bound_pair(
        first: &mut Self,
        second: &mut Self,
        cutoff: u32,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &Arc<Vec<u32>>,
        block_ranges: &[(u32, u32)],
        range: (u32, u32),
        bands: &Bands,
        staging: &mut Staging,
        recycled: &mut Vec<Arc<Vec<u32>>>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<((Dropped, u64), (Dropped, u64))> {
        let lum: &[u32] = luminance.as_slice();
        let crit_a = first.key.critical_difference;
        let crit_b = second.key.critical_difference;
        if !crit_a.has_possible_edge(range.0, range.1)
            && !crit_b.has_possible_edge(range.0, range.1)
        {
            first.recent.push(number, RecentData::Empty, recycled);
            first.last_bound = LastBound::Empty;
            second.recent.push(number, RecentData::Empty, recycled);
            second.last_bound = LastBound::Empty;
            return Some(((Dropped::default(), 0), (Dropped::default(), 0)));
        }
        let projection = Projection::find(lum, first.width, &first.band);
        let plane = projection.map_or(lum, |p| p.apply(lum, bands, &mut staging.dot_rows));
        let cov_block_ranges = projection.is_none().then_some(block_ranges);
        let (cov_a, cov_b) = scan::covered_pixels_bounded_pair(
            plane,
            first.width,
            crit_a,
            crit_b,
            cutoff,
            &first.band,
            first.key.least_pairs,
            cov_block_ranges,
            bands,
            &mut staging.bound_lines,
            exceeds,
        );
        let res_a = first.finish_bound_from_covered(
            number,
            timeline,
            end,
            luminance,
            block_ranges,
            projection.is_some(),
            &cov_a,
            bands,
            staging,
            recycled,
            exceeds,
        );
        let res_a = first.settle_bound(number, luminance, res_a, recycled);
        let res_b = second.finish_bound_from_covered(
            number,
            timeline,
            end,
            luminance,
            block_ranges,
            projection.is_some(),
            &cov_b,
            bands,
            staging,
            recycled,
            exceeds,
        );
        let res_b = second.settle_bound(number, luminance, res_b, recycled);
        Some((res_a?, res_b?))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "frame metadata, covered bounds, staging, recycled planes and limit predicate"
    )]
    fn finish_bound_from_covered(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &Arc<Vec<u32>>,
        block_ranges: &[(u32, u32)],
        projected: bool,
        covered_bounds: &scan::CoveredBounds,
        bands: &Bands,
        staging: &mut Staging,
        recycled: &mut Vec<Arc<Vec<u32>>>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        let lum: &[u32] = luminance.as_slice();
        let critical = self.key.critical_difference;
        if covered_bounds.covered == 0 {
            self.recent.push(number, RecentData::Empty, recycled);
            self.last_bound = LastBound::Empty;
            return Some((Dropped::default(), 0));
        }
        self.recent.push(
            number,
            RecentData::Luminance(Arc::clone(luminance)),
            recycled,
        );
        if !exceeds(covered_bounds.covered as u64) {
            if (projected || covered_bounds.any_row_plateau)
                && plateau::possible_cross_active(
                    lum,
                    self.width,
                    critical,
                    bands,
                    &covered_bounds.active_rows,
                    &covered_bounds.active_cols,
                    Some(block_ranges),
                )
            {
                self.last_bound = LastBound::None;
                return None;
            }
            self.last_bound = LastBound::UnderCovered;
            return Some((Dropped::default(), 0));
        }

        let (_, dropped) = self.scan_map(
            lum,
            false,
            bands,
            &mut staging.chains,
            &mut staging.samples,
            &mut staging.dot_rows,
        );
        let mapped = self.map.iter().filter(|p| p.pairs > 0).count() as u64;
        if mapped == 0 {
            self.recent.set_back(RecentData::Empty, recycled);
            self.last_bound = LastBound::UnderMapped(dropped);
            return Some((dropped, 0));
        }
        if let Some(back) = self.recent.0.back_mut() {
            back.mapped = Some(true);
        }
        let (active_rows, active_cols) = map_active_masks(&self.map, self.width);
        if !exceeds(mapped) {
            if (projected || covered_bounds.any_row_plateau)
                && plateau::possible_cross_active(
                    lum,
                    self.width,
                    critical,
                    bands,
                    &active_rows,
                    &active_cols,
                    Some(block_ranges),
                )
            {
                self.last_bound = LastBound::None;
                return None;
            }
            let presence = pack_presence(&self.map);
            self.recent
                .set_back(RecentData::Presence(presence), recycled);
            self.last_bound = LastBound::UnderMapped(dropped);
            return Some((dropped, 0));
        }
        let mature =
            self.mature_pixels(number, timeline, end?, bands, staging, recycled, exceeds)?;
        if exceeds(mature) && self.probe.certified(number) != mature {
            self.last_bound = LastBound::None;
            return None;
        }
        let cross_checked = mature > 0;
        if cross_checked
            && (projected || covered_bounds.any_row_plateau)
            && plateau::possible_cross_active(
                lum,
                self.width,
                critical,
                bands,
                &active_rows,
                &active_cols,
                Some(block_ranges),
            )
        {
            self.last_bound = LastBound::None;
            return None;
        }
        self.last_bound = LastBound::OverMapped {
            dropped,
            mapped,
            cross_checked,
        };
        // Pixels too young for a pattern are counted across the frame, before motion
        // classes or pair thresholds enter the detailed calculation.
        Some((dropped, mapped - mature))
    }

    /// Reuses an agreeing peer detector's current-frame spatial bound outcome.
    #[expect(
        clippy::too_many_arguments,
        reason = "current frame, block ranges, peer state, history and limit predicate"
    )]
    fn check_bound_from_peer(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &Arc<Vec<u32>>,
        block_ranges: &[(u32, u32)],
        peer: &Self,
        bands: &Bands,
        staging: &mut Staging,
        recycled: &mut Vec<Arc<Vec<u32>>>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        self.last_bound = peer.last_bound;
        match peer.last_bound {
            LastBound::Empty => {
                self.recent.push(number, RecentData::Empty, recycled);
                Some((Dropped::default(), 0))
            }
            LastBound::UnderCovered => {
                self.recent.push(
                    number,
                    RecentData::Luminance(Arc::clone(luminance)),
                    recycled,
                );
                self.recent.0.back_mut().unwrap().mapped =
                    peer.recent.0.back().and_then(|r| r.mapped);
                Some((Dropped::default(), 0))
            }
            LastBound::UnderMapped(dropped) => {
                let data = peer
                    .recent
                    .0
                    .back()
                    .map_or(RecentData::Empty, |entry| entry.data.clone());
                self.recent.push(number, data, recycled);
                Some((dropped, 0))
            }
            LastBound::OverMapped {
                dropped,
                mapped,
                cross_checked,
            } => {
                self.map.copy_from_slice(&peer.map);
                self.roles.clone_from(&peer.roles);
                let src = peer.recent.0.back().filter(|r| r.number == number);
                let data = match src.map(|p| &p.data) {
                    Some(RecentData::Presence(bits)) => RecentData::Presence(Arc::clone(bits)),
                    _ => RecentData::Luminance(Arc::clone(luminance)),
                };
                self.recent.push(number, data, recycled);
                self.recent.0.back_mut().unwrap().mapped = Some(mapped > 0);
                let mature =
                    self.mature_pixels(number, timeline, end?, bands, staging, recycled, exceeds)?;
                if exceeds(mature) && self.probe.certified(number) != mature {
                    self.last_bound = LastBound::None;
                    return None;
                }
                if mature > 0 && !cross_checked {
                    let (active_rows, active_cols) = map_active_masks(&self.map, self.width);
                    if plateau::possible_cross_active(
                        luminance,
                        self.width,
                        self.key.critical_difference,
                        bands,
                        &active_rows,
                        &active_cols,
                        Some(block_ranges),
                    ) {
                        self.last_bound = LastBound::None;
                        return None;
                    }
                    self.last_bound = LastBound::OverMapped {
                        dropped,
                        mapped,
                        cross_checked: true,
                    };
                }
                Some((dropped, mapped - mature))
            }
            LastBound::None => None,
        }
    }

    fn past_presence(
        &mut self,
        plane: &[u32],
        bands: &Bands,
        staging: &mut Staging,
        scratch_map: &mut Vec<MapPixel>,
    ) -> Arc<Vec<u32>> {
        // Preserve the current map for repeated frames while scanning an older picture.
        if scratch_map.len() != self.map.len() {
            scratch_map.resize(self.map.len(), MapPixel::default());
        }
        core::mem::swap(&mut self.map, scratch_map);
        self.scan_map(
            plane,
            false,
            bands,
            &mut staging.chains,
            &mut staging.samples,
            &mut staging.dot_rows,
        );
        let packed = pack_presence(&self.map);
        core::mem::swap(&mut self.map, scratch_map);
        packed
    }

    /// Follow each current pixel backwards over the same gaps as `update_presence`.
    /// Once an appearance reaches the maturity cutoff, earlier appearances cannot change
    /// its age class. The oldest possible link goes back one further gap from the cutoff.
    #[expect(
        clippy::too_many_arguments,
        reason = "timeline, scan buffers, recycled plane sink and early-exit limit"
    )]
    fn mature_pixels(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: i128,
        bands: &Bands,
        staging: &mut Staging,
        recycled: &mut Vec<Arc<Vec<u32>>>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<u64> {
        let span = self.key.time_on_screen;
        let cutoff = timeline.newest_before(end, span);
        if cutoff == 0 {
            return Some(0);
        }
        if cutoff >= number {
            if let Some(RecentPlane {
                data: RecentData::Presence(bits),
                ..
            }) = self.recent.0.back()
            {
                return Some(bits.iter().map(|w| u64::from(w.count_ones())).sum());
            }
            return Some(self.map.iter().filter(|p| p.pairs > 0).count() as u64);
        }
        let first = timeline
            .oldest_within(cutoff + 1, span)
            .saturating_sub(1)
            .max(1);
        let start = self.recent.0.front()?.number;
        if start > first || (number - start) as usize + 1 != self.recent.0.len() {
            return None;
        }
        let mut recent = core::mem::take(&mut self.recent);
        let current = recent.0.back_mut().expect("current frame");
        let prescanned = matches!(current.data, RecentData::Presence(_));
        if !prescanned && let Some(plane) = current.store_presence(&self.map) {
            recycled.push(plane);
        }
        let RecentData::Presence(words) = &current.data else {
            unreachable!("stored the current map");
        };
        let now = Arc::clone(words);
        let mut scratch_map = Vec::new();
        let mut last_scanned: Option<(usize, Arc<Vec<u32>>)> = None;
        let mut mature_mask = Vec::new();
        let trial = self.probe.ready(number);
        let roles = core::mem::take(&mut self.roles);
        let result = linked_bits(
            &now,
            number,
            cutoff,
            |n| timeline.oldest_within(n, span).saturating_sub(1),
            |past| {
                let frame = &mut recent.0[(past - start) as usize];
                debug_assert_eq!(frame.number, past);
                match &frame.data {
                    RecentData::Empty => None,
                    RecentData::Presence(bits) => Some(Arc::clone(bits)),
                    RecentData::Luminance(plane) => {
                        let ptr = Arc::as_ptr(plane) as usize;
                        let bits = if let Some((prev_ptr, prev_bits)) = &last_scanned
                            && *prev_ptr == ptr
                        {
                            Arc::clone(prev_bits)
                        } else {
                            let packed =
                                self.past_presence(plane, bands, staging, &mut scratch_map);
                            last_scanned = Some((ptr, Arc::clone(&packed)));
                            packed
                        };
                        if let RecentData::Luminance(old) = core::mem::replace(
                            &mut frame.data,
                            RecentData::Presence(Arc::clone(&bits)),
                        ) {
                            recycled.push(old);
                        }
                        Some(bits)
                    }
                }
            },
            &|n| !trial && exceeds(n),
            &mut mature_mask,
        );
        self.recent = recent;
        self.roles = roles;
        if let Some(mature) = result
            && trial
            && exceeds(mature)
            && mature <= self.map.len() as u64 * 2 / 5
        {
            if prescanned {
                let lum = Arc::clone(&self.probe.history.back()?.1);
                self.scan_map(
                    &lum,
                    false,
                    bands,
                    &mut staging.chains,
                    &mut staging.samples,
                    &mut staging.dot_rows,
                );
            }
            let upper = self.test_motion(number, timeline, bands, staging, &mature_mask);

            if upper.is_some_and(|n| !exceeds(n)) {
                self.probe.mature = mature;
            }
        }
        result
    }
}

/// All appearances after the cutoff are within one gap of the current frame.
/// A current pixel is mature exactly when one of those appearances reaches
/// one at or before the cutoff. Earlier appearances reach at least as far,
/// so extend the union of old maps once as we walk the newer ones backwards.
#[cfg(test)]
fn linked_pixels(
    now: &[u32],
    number: u32,
    cutoff: u32,
    oldest: impl Fn(u32) -> u32,
    presence: impl FnMut(u32) -> Option<Arc<Vec<u32>>>,
    exceeds: &impl Fn(u64) -> bool,
) -> Option<u64> {
    linked_bits(
        now,
        number,
        cutoff,
        oldest,
        presence,
        exceeds,
        &mut Vec::new(),
    )
}

fn linked_bits(
    now: &[u32],
    number: u32,
    cutoff: u32,
    oldest: impl Fn(u32) -> u32,
    mut presence: impl FnMut(u32) -> Option<Arc<Vec<u32>>>,
    exceeds: &impl Fn(u64) -> bool,
    mask: &mut Vec<u32>,
) -> Option<u64> {
    let mut earlier = vec![0_u32; now.len()];
    let mut linked = vec![0_u32; now.len()];
    let mut past = cutoff;
    let mut changed = false;
    for frame in (cutoff + 1..=number).rev() {
        let from = oldest(frame).max(1);
        while past >= from {
            if let Some(bits) = presence(past) {
                for (union, &word) in earlier.iter_mut().zip(bits.iter()) {
                    *union |= word;
                }
                changed = true;
            }
            past -= 1;
        }
        if frame == number {
            for ((hit, &word), &old) in linked.iter_mut().zip(now).zip(&earlier) {
                *hit = word & old;
            }
            let direct = bit_count(&linked);
            if exceeds(direct) {
                return None;
            }
            if past < oldest(cutoff + 1).max(1) {
                *mask = linked;
                return Some(direct);
            }
            changed = false;
        } else if changed && let Some(bits) = presence(frame) {
            for (((hit, &word), &old), &bridge) in
                linked.iter_mut().zip(now).zip(&earlier).zip(bits.iter())
            {
                *hit |= word & old & bridge;
            }
        }
    }
    *mask = linked;
    Some(bit_count(mask))
}

fn bit_count(words: &[u32]) -> u64 {
    words.iter().map(|word| u64::from(word.count_ones())).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::TimeBase;
    use crate::rule_set::Interval;

    #[test]
    fn packed_presence_keeps_word_boundaries_and_clears_on_reuse() {
        let mut recent = RecentPlanes::default();
        let mut recycled = Vec::new();
        let plane = Arc::new(vec![7; 67]);
        let mut map = vec![super::super::MapPixel::default(); plane.len()];
        for i in [0, 30, 31, 32, 63, 66] {
            map[i] = super::super::MapPixel::with_pairs(3);
        }
        recent.push(1, RecentData::Luminance(Arc::clone(&plane)), &mut recycled);
        let first = recent.0.back_mut().unwrap();
        let replaced = first.store_presence(&map);
        assert!(replaced.is_some());
        let RecentData::Presence(bits) = &first.data else {
            panic!("expected packed presence");
        };
        assert_eq!(bits.as_slice(), [0xc000_0001, 0x8000_0001, 4]);
        for (i, pixel) in map.iter().enumerate() {
            let mut now = [0; 3];
            now[i / 32] = 1 << (i % 32);
            let linked = linked_pixels(&now, 3, 1, |_| 1, |_| Some(Arc::clone(bits)), &|_| false);
            assert_eq!(linked, Some(u64::from(pixel.pairs > 0)));
        }
        for n in 2..=u32::try_from(RETAINED_PLANES).unwrap() + 1 {
            recent.push(n, RecentData::Luminance(Arc::clone(&plane)), &mut recycled);
        }
        let newest = recent.0.back().unwrap();
        let RecentData::Luminance(newest_plane) = &newest.data else {
            panic!("expected retained luminance");
        };
        assert_eq!(newest_plane.as_slice(), plane.as_slice());
    }

    #[test]
    fn reverse_presence_matches_forward_history_across_variable_frame_gaps() {
        let mut timeline = Timeline::new(TimeBase::new(1, 30).unwrap());
        let times = [0, 1, 4, 10, 16, 17, 28, 31, 37, 49, 50, 53, 64, 66];
        for time in times {
            timeline.push(time);
        }
        let span = Interval::fraction(1, 2);
        let number = timeline.frames();
        let cutoff = timeline.newest_before(68, span);
        let first = timeline
            .oldest_within(cutoff + 1, span)
            .saturating_sub(1)
            .max(1);
        let oldest: Vec<_> = (first..=number)
            .map(|n| timeline.oldest_within(n, span).saturating_sub(1))
            .collect();
        for mask in 0..(1u32 << (number - 1)) {
            let presence = |n: u32| n == number || (mask & (1 << (n - 1))) != 0;
            let (mut onset, mut last) = (0, 0u32);
            for n in 1..=number {
                if presence(n) {
                    if last == 0 || last + 1 < timeline.oldest_within(n, span) {
                        onset = n;
                    }
                    last = n;
                }
            }
            let mature = linked_pixels(
                &[1],
                number,
                cutoff,
                |n| oldest[(n - first) as usize],
                |n| presence(n).then(|| Arc::new(vec![1])),
                &|_| false,
            )
            .unwrap();
            assert_eq!(mature, u64::from(onset <= cutoff), "presence {mask:b}");
        }
    }

    #[test]
    fn packed_maturity_matches_the_detector_on_each_contiguous_map() {
        use super::super::{Band, DetectorKey, GreyCodes, LUMINANCE_UNITS_PER_CD_M2};
        use crate::pattern::scan::tests::CRITICAL;
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (131, 63);
        let span = Interval::fraction(1, 2);
        let key = DetectorKey {
            photometry: 0,
            critical_difference: CRITICAL,
            least_pairs: 6,
            checkerboards_exempt: true,
            time_on_screen: span,
        };
        let levels = (0..=255)
            .map(|code| code * LUMINANCE_UNITS_PER_CD_M2)
            .collect();
        let band = Band::new(ViewingCondition::Default, 131, 63);
        let bands = Bands::new(width);
        let mut detector =
            PatternDetector::new(key, band, width, width * height, GreyCodes::new(levels));
        let mut timeline = Timeline::new(TimeBase::new(1, 30).unwrap());
        let mut returned = Vec::new();
        let mut history = Vec::new();

        // Use each pixel index as its history across the first 13 maps.
        // A partial last word checks padding. Equal counts alone would
        // miss an onset assigned to the wrong pixel.
        for pair in [0, 1, 4, 10, 16, 17, 28, 31, 37, 49, 50, 53, 64, 66, 68].windows(2) {
            timeline.push(pair[0]);
            let number = timeline.frames();
            detector.before.clone_from(&detector.map);
            for (i, pixel) in detector.map.iter_mut().enumerate() {
                let present = number == 14 || i & (1 << (number - 1)) != 0;
                *pixel = if present {
                    super::super::MapPixel::with_pairs(6)
                } else {
                    MapPixel::default()
                };
            }
            let gap_from = timeline.oldest_within(number, span);
            detector.update_presence(number, gap_from, false, &bands, &mut returned);
            let now = pack_presence(&detector.map);
            let cutoff = timeline.newest_before(i128::from(pair[1]), span);
            if cutoff > 0 && cutoff < number {
                let mut mask = Vec::new();
                let count = linked_bits(
                    &now,
                    number,
                    cutoff,
                    |n| timeline.oldest_within(n, span).saturating_sub(1),
                    |n| Some(Arc::clone(&history[(n - 1) as usize])),
                    &|_| false,
                    &mut mask,
                );
                let mut expected = 0;
                for (i, (pixel, &first)) in detector.map.iter().zip(&detector.first).enumerate() {
                    let mature = pixel.pairs > 0 && first <= cutoff;
                    expected += u64::from(mature);
                    assert_eq!(
                        mask[i / 32] & (1 << (i % 32)) != 0,
                        mature,
                        "frame {number}, pixel {i}"
                    );
                }
                assert_eq!(count, Some(expected));
            }
            history.push(now);
        }
    }
}
