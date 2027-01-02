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
use crate::pattern::scan_q::{BoundPlane, PlaneId, PlaneView};

/// The number of earlier pictures kept for an exact presence check. An interval containing
/// more pictures goes through the detailed detector when its mapped area reaches a limit.
pub(crate) const RETAINED_PLANES: usize = 32;

/// Compact representation of an earlier frame's pattern presence.
#[derive(Clone, Debug, Default)]
enum RecentData {
    /// Proven to have zero mapped pattern pixels (`!has_possible_edge` or `covered == 0`).
    #[default]
    Empty,
    /// Shared luminance plane retained without copying alongside its optional 16×16 block
    /// `(min, max)` luminance ranges; scanned lazily if `mature_pixels` runs.
    Luminance(BoundPlane, Option<Arc<Vec<(u32, u32)>>>),
    /// Packed 1-bit-per-pixel presence map (`map[i].pairs > 0`).
    Presence(Arc<Vec<u32>>),
}

#[derive(Clone, Debug, Default)]
struct RecentPlane {
    mapped: Option<bool>,
    number: u32,
    data: RecentData,
}

fn opt_block_ranges(block_ranges: &Arc<Vec<(u32, u32)>>) -> Option<Arc<Vec<(u32, u32)>>> {
    (!block_ranges.is_empty()).then(|| Arc::clone(block_ranges))
}

impl RecentPlane {
    /// Packs `map[i].pairs > 0` into 1 bit per pixel, returning any replaced luminance buffer.
    fn store_presence(&mut self, map: &[MapPixel]) -> Option<BoundPlane> {
        let bits = pack_presence(map);
        let old = core::mem::replace(&mut self.data, RecentData::Presence(bits));
        match old {
            RecentData::Luminance(plane, _) => Some(plane),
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

#[derive(Debug, Default)]
struct RecentScratch {
    scratch_map: Vec<MapPixel>,
    earlier: Vec<u32>,
    linked: Vec<u32>,
    mature_mask: Vec<u32>,
    map_pool: Option<Arc<super::MapBufferPool>>,
}

impl Clone for RecentScratch {
    fn clone(&self) -> Self {
        Self {
            scratch_map: Vec::new(),
            earlier: Vec::new(),
            linked: Vec::new(),
            mature_mask: Vec::new(),
            map_pool: self.map_pool.clone(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct RecentPlanes(VecDeque<RecentPlane>, RecentScratch);

impl RecentPlanes {
    pub(super) fn clear_scratch_map(&mut self) {
        if self.1.scratch_map.capacity() > 0 {
            self.1.scratch_map = Vec::new();
        }
    }

    fn push(&mut self, number: u32, data: RecentData, recycled: &mut Vec<BoundPlane>) {
        if self.0.len() == RETAINED_PLANES
            && let Some(evicted) = self.0.pop_front()
            && let RecentData::Luminance(plane, _) = evicted.data
        {
            recycled.push(plane);
        }
        self.0.push_back(RecentPlane {
            number,
            data,
            mapped: None,
        });
    }

    fn push_repeat(&mut self, number: u32, recycled: &mut Vec<BoundPlane>) {
        let (data, mapped) = self.0.back().map_or((RecentData::Empty, None), |prev| {
            (prev.data.clone(), prev.mapped)
        });
        self.push(number, data, recycled);
        if let Some(back) = self.0.back_mut() {
            back.mapped = mapped;
        }
    }

    fn set_back(&mut self, data: RecentData, recycled: &mut Vec<BoundPlane>) {
        if let Some(back) = self.0.back_mut()
            && let RecentData::Luminance(plane, _) = core::mem::replace(&mut back.data, data)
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
    exact_u32: Vec<u32>,
    chains: Option<Chains>,
    samples: Vec<ChainSample>,
    map: Vec<MapPixel>,
    roles: Vec<TileRole>,
    band_tests: Vec<BandTiles<TileTests>>,
    union_marks: [Vec<u64>; 2],
    edge_cache: [scan::EdgeCache; 2],
    compact: scan::CompactPlanes,
    raster: Vec<[u16; 4]>,
    touched: Vec<usize>,
    fine_mask: Vec<u64>,
    /// The 16-bit form of a plane of which only the frame was kept ([`BoundPlane::view_in`]).
    short: Vec<i16>,
}

impl PreScanScratch {
    /// How far the scan since the last call got in reading fewer lines.
    pub(crate) fn take_step(&mut self) -> scan::ScanStep {
        self.bound_lines
            .as_mut()
            .map_or_default(|lines| std::mem::take(&mut lines.step))
    }

    /// Whether the scan since the last call read part of the lines first and that was not enough.
    pub(crate) fn take_part_was_too_little(&mut self) -> bool {
        self.bound_lines
            .as_mut()
            .is_some_and(|lines| std::mem::take(&mut lines.part_was_too_little))
    }

    /// Releases large cold fallback buffers (`exact_u32`, `chains`, `map`, `raster`, large `dot_rows`)
    /// that are only populated on rare dense/fallback frames, keeping hot `scan_q` buffers warm.
    pub(crate) fn trim_cold(&mut self) {
        if self.dot_rows.capacity() > 65_536 {
            self.dot_rows = Vec::new();
        }
        self.exact_u32 = Vec::new();
        self.short = Vec::new();
        self.chains = None;
        self.samples = Vec::new();
        self.map = Vec::new();
        self.raster = Vec::new();
        self.touched = Vec::new();
    }

    /// Releases cold fallback buffers *and* full-frame `CompactPlanes` (16.6 MiB at 1080p) when
    /// returning a scratch buffer to the infrequently used `Ledger::bound_scratches` pool.
    pub(crate) fn trim_for_idle_ledger(&mut self) {
        self.trim_cold();
        self.compact = scan::CompactPlanes::default();
    }

    /// Hands out the lists of edges when a busy frame made them large, for the caller to drop.
    pub(crate) fn take_large_edge_lists(&mut self) -> Option<impl Send + use<>> {
        self.bound_lines
            .as_mut()
            .and_then(scan::BoundLines::take_large_edge_lists)
    }

    /// Monotonic count of compact-plane scans executed with this scratch buffer.
    pub(crate) const fn compact_uses(&self) -> u64 {
        self.compact.uses()
    }

    /// Whether `compact` currently holds a heap allocation.
    pub(crate) fn has_compact(&self) -> bool {
        self.compact.is_allocated()
    }

    /// Releases `CompactPlanes` (16.6 MiB at 1080p) after a worker finishes a calm run of frames
    /// without compact scans.
    pub(crate) fn trim_compact(&mut self) {
        self.compact = scan::CompactPlanes::default();
    }
}

/// Result of the stateless spatial pre-scan for one pattern detector on one frame.
#[derive(Clone, Debug)]
pub(crate) enum PreScanned {
    /// Proven to have zero possible stripe edges, or `covered == 0` over every line, so that the
    /// tile tests drop no more pixels than the area limit.
    Empty,
    /// Certified below every rule's area limit without `scan_map`, by the sum of the covered
    /// pixels over the directions or by the pixels any direction covers, and checked against
    /// cross-active plateaus.
    ///
    /// `unsampled_exact` is `true` ONLY when the bound was proved over 100% of all 4 scan
    /// directions with zero line subsampling and zero sampled-group skips (e.g. `#3A`
    /// `regularity_span_block_union` or full all-4 scan), certifying `!exceeds(dropped.either)`
    /// even when the job ran with `allow_sampled == true`.
    UnderCovered {
        present: Option<bool>,
        unsampled_exact: bool,
    },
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
            Self::UnderCovered { present, .. } => *present,
            Self::Unresolved(mapped) => *mapped,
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
#[expect(
    clippy::too_many_lines,
    reason = "staged pre-scan dispatch keeps compact, fallback and cross-check paths in one flow"
)]
fn finish_prescan_from_covered(
    luminance: PlaneView<'_>,
    pattern_plane: PlaneView<'_>,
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
    peer_reuse_min: Option<u32>,
    prior: &mut Option<(Vec<TileTests>, Vec<u32>)>,
    retain: bool,
    compact: &mut scan::CompactPlanes,
    raster: &mut Vec<[u16; 4]>,
    touched: &mut Vec<usize>,
    fine_mask: &mut Vec<u64>,
    mut lines: Option<&mut scan::BoundLines>,
    bands: &Bands,
    chains: &mut Option<Chains>,
    samples: &mut Vec<ChainSample>,
    map: &mut Vec<MapPixel>,
    roles: &mut Vec<TileRole>,
    band_tests: &mut Vec<BandTiles<TileTests>>,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> PreScanned {
    let (covered_bounds, sum_exceeded) = covered_bounds;
    if covered_bounds.covered == 0 && !covered_bounds.skipped_candidates {
        if covered_bounds.unsampled_exact {
            return PreScanned::Empty;
        }
        // A pattern also shows on neighbouring lines, so a part of the lines proves that no pixel
        // has one. It says nothing about the pixels that the tile tests drop: stripes that no
        // neighbour shares can be on the lines left out. Some scans of every line end here too,
        // because they do not say that they read them all. That costs memory and an exact count at
        // most.
        return PreScanned::UnderCovered {
            present: Some(false),
            unsampled_exact: false,
        };
    }
    let lum_len = luminance.len();
    let needs_cross_check = projection.is_some() || covered_bounds.any_row_plateau;
    let blocks = Some(block_ranges);
    let cross_check = |rows: &[u64], cols: &[u64]| {
        needs_cross_check
            && plateau::possible_cross_active_view(
                luminance, width, critical, bands, rows, cols, blocks,
            )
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
            let present = if least_pairs >= 2
                && projection.is_none()
                && !*sum_exceeded
                && !covered_bounds.skipped_candidates
            {
                lines
                    .as_deref()
                    .and_then(|lines| cache.sparse_presence(lines, band, rule, raster, touched))
            } else {
                None
            };
            return PreScanned::UnderCovered {
                present,
                unsampled_exact: covered_bounds.unsampled_exact,
            };
        }
    }
    let tiles = Tiles::new(band.tile, width, lum_len / width);
    if least_pairs >= 2 && projection.is_none() && band.tile <= 32 && scan::short_periods(band) {
        let mut dirty = Vec::new();
        let reuse = peer.filter(|_| prior.is_some()).map(|prev| {
            dirty.resize(tiles.count(), false);
            (prev, dirty.as_mut_slice())
        });
        let is_stage0 = reuse.is_none();
        let direct_all = is_stage0 && (covered_bounds.covered * 3 >= lum_len);
        let any_fine = scan::compact_planes(
            compact,
            width,
            pattern_plane,
            critical,
            band,
            cache,
            lines.as_deref_mut().unwrap(),
            least_pairs,
            checkerboards_exempt,
            reuse,
            Some(block_ranges),
            peer_reuse_min,
            Some(fine_mask),
            direct_all,
            Some(exceeds),
        );
        if is_stage0 && !any_fine {
            return PreScanned::MappedZero(Dropped::default());
        }
        let result = frame_map::compact_presence(
            compact,
            tiles,
            width,
            rule,
            prior,
            &dirty,
            is_stage0.then_some(fine_mask.as_slice()),
            retain,
        );
        return finish_compact_presence(
            result,
            width,
            lum_len / width,
            needs_cross_check.then_some(cross_check),
            exceeds,
        );
    }
    let mut fallback_u32 = Vec::new();
    let pattern_plane_u32 = pattern_plane.oracle.materialize_into(&mut fallback_u32);
    let chains = chains.get_or_insert_with(|| Chains::new(width, lum_len / width));
    if map.len() != lum_len {
        map.resize(lum_len, MapPixel::default());
    }
    let dropped = frame_map::build_with_scratch(
        chains,
        |chains, direction| {
            if least_pairs != 0 {
                chains.scan_cached(
                    direction,
                    pattern_plane_u32,
                    critical,
                    band,
                    cache,
                    lines.as_deref().expect("coverage supplied lines"),
                );
            } else {
                chains.scan(direction, pattern_plane_u32, critical, band, bands, samples);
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
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "crate-internal pre-scan flags are passed independently by callers"
)]
#[expect(
    clippy::too_many_lines,
    reason = "single-detector pre-scan coordinates direct compact, sampled and full coverage paths"
)]
pub(crate) fn pre_scan_bound_single(
    luminance: &BoundPlane,
    width: usize,
    critical: crate::rule_set::CriticalDifference,
    band: &crate::pattern::Band,
    least_pairs: u8,
    checkerboards_exempt: bool,
    block_ranges: &[(u32, u32)],
    range: (u32, u32),
    needs_empty_proof: bool,
    allow_sampled: bool,
    prefer_direct_compact: bool,
    skip: Option<&scan::GroupSkipMasks>,
    bands: &Bands,
    scratch: &mut PreScanScratch,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> (PreScanned, Option<scan::StageCleanGroups>) {
    let lum_len = luminance.len();
    let height = lum_len / width;
    if !critical.has_possible_edge(range.0, range.1) {
        return (
            PreScanned::Empty,
            Some(scan::StageCleanGroups::all_full(width, height)),
        );
    }
    let PreScanScratch {
        bound_lines,
        dot_rows,
        exact_u32,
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
        fine_mask,
        short,
    } = scratch;
    let lum_view = luminance.view_in(short);
    let projection = Projection::find_view(lum_view, width, band, Some(block_ranges));
    let plane: PlaneView<'_> = match projection {
        None => lum_view,
        Some(p) => {
            let src = luminance.materialize_u32_into(bands, exact_u32);
            PlaneView::exact(p.apply(src, bands, dot_rows))
        }
    };
    if prefer_direct_compact
        && least_pairs >= 2
        && projection.is_none()
        && band.tile <= 32
        && scan::short_periods(band)
    {
        if !bound_lines
            .as_ref()
            .is_some_and(|l| l.width == width && l.height == height)
        {
            *bound_lines = Some(scan::BoundLines::new(width, height));
        }
        let lines = bound_lines.as_mut().unwrap();
        edge_cache[0].reset(lines);
        lines.invalidate_rm_q();
        let any_fine = scan::compact_planes(
            compact,
            width,
            plane,
            critical,
            band,
            &edge_cache[0],
            lines,
            least_pairs,
            checkerboards_exempt,
            None,
            Some(block_ranges),
            None,
            Some(fine_mask),
            true,
            Some(exceeds),
        );
        if !any_fine {
            return (PreScanned::MappedZero(Dropped::default()), None);
        }
        let tiles = Tiles::new(band.tile, width, height);
        let rule = MapRule {
            strong_pairs: least_pairs,
            finest: band.finest,
            checkerboards_exempt,
            dot_pitch: None,
        };
        let result = frame_map::compact_presence(
            compact,
            tiles,
            width,
            rule,
            &mut None,
            &[],
            Some(fine_mask.as_slice()),
            false,
        );
        let res = finish_compact_presence(
            result,
            width,
            height,
            Some(|rows: &[u64], cols: &[u64]| {
                plateau::possible_cross_active_view(
                    lum_view,
                    width,
                    critical,
                    bands,
                    rows,
                    cols,
                    Some(block_ranges),
                )
            }),
            exceeds,
        );
        return (res, None);
    }
    let cov_block_ranges = projection.is_none().then_some(block_ranges);
    let cov_skip = projection.is_none().then_some(skip).flatten();
    let ([bounds], [clean]) = if least_pairs == 0 {
        let mut fallback_u32 = Vec::new();
        let plane_u32 = plane.oracle.materialize_into(&mut fallback_u32);
        let [covered] = scan::covered_pixels_bounded(
            plane_u32,
            width,
            [critical],
            None,
            band,
            least_pairs,
            cov_block_ranges,
            bands,
            bound_lines,
            exceeds,
        );
        ([(covered, false)], [None])
    } else {
        scan::covered_union(
            plane,
            width,
            [critical],
            None,
            band,
            least_pairs,
            cov_block_ranges,
            needs_empty_proof,
            allow_sampled,
            cov_skip,
            bound_lines,
            union_marks,
            edge_cache,
            exceeds,
        )
    };
    let res = finish_prescan_from_covered(
        lum_view,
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
        None,
        &mut None,
        false,
        compact,
        raster,
        touched,
        fine_mask,
        bound_lines.as_mut(),
        bands,
        chains,
        samples,
        map,
        roles,
        band_tests,
        exceeds,
    );
    (res, clean)
}

/// Computes exact `Dropped` for a single pattern stage on one frame without cross-checking
/// plateaus or allocating motion/stillness history. Used only to retroactively verify at most
/// `< time_on_screen` sampled frames when a checkpoint observes `dropped.either > limit` or
/// an inconclusive frame.
#[expect(
    clippy::too_many_arguments,
    reason = "luminance plane, detector parameters, block ranges, bands and area limit"
)]
#[expect(
    clippy::too_many_lines,
    reason = "exact dropped count handles projection, compact and fallback frame-map paths"
)]
pub(crate) fn exact_dropped_for_stage(
    luminance: &BoundPlane,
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
) -> Dropped {
    if !critical.has_possible_edge(range.0, range.1) {
        return Dropped::default();
    }
    let lum_len = luminance.len();
    let PreScanScratch {
        bound_lines,
        dot_rows,
        exact_u32,
        chains,
        samples,
        map,
        roles,
        band_tests,
        union_marks,
        edge_cache,
        compact,
        fine_mask,
        short,
        ..
    } = scratch;
    let lum_view = luminance.view_in(short);
    let projection = Projection::find_view(lum_view, width, band, Some(block_ranges));
    let plane: PlaneView<'_> = match projection {
        None => lum_view,
        Some(p) => {
            let src = luminance.materialize_u32_into(bands, exact_u32);
            PlaneView::exact(p.apply(src, bands, dot_rows))
        }
    };
    let cov_block_ranges = projection.is_none().then_some(block_ranges);
    let ([bounds], _) = if least_pairs == 0 {
        let mut fallback_u32 = Vec::new();
        let plane_u32 = plane.oracle.materialize_into(&mut fallback_u32);
        let [covered] = scan::covered_pixels_bounded(
            plane_u32,
            width,
            [critical],
            None,
            band,
            least_pairs,
            cov_block_ranges,
            bands,
            bound_lines,
            exceeds,
        );
        ([(covered, false)], [None])
    } else {
        scan::covered_union(
            plane,
            width,
            [critical],
            None,
            band,
            least_pairs,
            cov_block_ranges,
            false,
            false,
            None,
            bound_lines,
            union_marks,
            edge_cache,
            exceeds,
        )
    };
    if !exceeds(bounds.0.covered as u64) {
        return Dropped::default();
    }
    let rule = MapRule {
        strong_pairs: least_pairs,
        finest: band.finest,
        checkerboards_exempt,
        dot_pitch: projection.map(|p| p.pitch),
    };
    let tiles = Tiles::new(band.tile, width, lum_len / width);
    if least_pairs >= 2 && projection.is_none() && band.tile <= 32 && scan::short_periods(band) {
        let any_fine = scan::compact_planes(
            compact,
            width,
            plane,
            critical,
            band,
            &edge_cache[0],
            bound_lines.as_mut().unwrap(),
            least_pairs,
            checkerboards_exempt,
            None,
            cov_block_ranges,
            None,
            Some(fine_mask),
            false,
            Some(exceeds),
        );
        if !any_fine {
            return Dropped::default();
        }
        let (dropped, _, _) = frame_map::compact_presence(
            compact,
            tiles,
            width,
            rule,
            &mut None,
            &[],
            Some(fine_mask.as_slice()),
            false,
        );
        return dropped;
    }
    let mut fallback_u32 = Vec::new();
    let plane_u32 = plane.oracle.materialize_into(&mut fallback_u32);
    let chains = chains.get_or_insert_with(|| Chains::new(width, lum_len / width));
    if map.len() != lum_len {
        map.resize(lum_len, MapPixel::default());
    }
    frame_map::build_with_scratch(
        chains,
        |chains, direction| {
            if least_pairs != 0 {
                chains.scan_cached(
                    direction,
                    plane_u32,
                    critical,
                    band,
                    &edge_cache[0],
                    bound_lines.as_ref().expect("coverage supplied lines"),
                );
            } else {
                chains.scan(direction, plane_u32, critical, band, bands, samples);
            }
        },
        tiles,
        rule,
        bands,
        map,
        roles,
        band_tests,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "luminance plane, geometry, stats, detector rule parameters, worker pool and reusable scratch"
)]
pub(crate) fn has_any_pattern_pixel_with_blocks(
    luminance: &[u32],
    width: usize,
    (min_l, max_l): (u32, u32),
    block_ranges: Option<&[(u32, u32)]>,
    critical: crate::rule_set::CriticalDifference,
    band: &crate::pattern::Band,
    least_pairs: u8,
    checkerboards_exempt: bool,
    bands: &Bands,
    scratch: &mut PreScanScratch,
) -> bool {
    if min_l > max_l || !critical.has_possible_edge(min_l, max_l) {
        return false;
    }
    let height = luminance.len() / width;
    let projection = Projection::find(luminance, width, band);
    let tiles = Tiles::new(band.tile, width, height);
    if projection.is_none() && least_pairs >= 2 && band.tile <= 32 && scan::short_periods(band) {
        let lines = match &mut scratch.bound_lines {
            Some(existing) if existing.width == width && existing.height == height => existing,
            slot => slot.insert(scan::BoundLines::new(width, height)),
        };
        scratch.edge_cache[0].reset(lines);
        lines.invalidate_rm_q();
        let any_fine = scan::compact_planes_witness(
            &mut scratch.compact,
            width,
            luminance,
            critical,
            band,
            &scratch.edge_cache[0],
            lines,
            least_pairs,
            checkerboards_exempt,
            block_ranges,
            Some(&mut scratch.fine_mask),
        );
        if !any_fine {
            return false;
        }
        let rule = MapRule {
            strong_pairs: least_pairs,
            finest: band.finest,
            checkerboards_exempt,
            dot_pitch: None,
        };
        return frame_map::compact_has_any_pattern(
            &scratch.compact,
            tiles,
            width,
            rule,
            &scratch.fine_mask,
        );
    }
    let plane = projection.map_or(luminance, |p| {
        p.apply(luminance, bands, &mut scratch.dot_rows)
    });
    let rule = MapRule {
        strong_pairs: least_pairs,
        finest: band.finest,
        checkerboards_exempt,
        dot_pitch: projection.map(|p| p.pitch),
    };
    let chains = scratch
        .chains
        .get_or_insert_with(|| Chains::new(width, height));
    if scratch.map.len() != luminance.len() {
        scratch.map.resize(luminance.len(), MapPixel::default());
    }
    let _ = frame_map::build_with_scratch(
        chains,
        |chains, direction| {
            chains.scan(
                direction,
                plane,
                critical,
                band,
                bands,
                &mut scratch.samples,
            );
        },
        tiles,
        rule,
        bands,
        &mut scratch.map,
        &mut scratch.roles,
        &mut scratch.band_tests,
    );
    scratch.map.iter().any(|p| p.pairs != 0)
}

/// Runs the fused stateless spatial bound (and, if needed, frame map) pre-scan for a peer pair.
#[expect(
    clippy::too_many_arguments,
    reason = "shared plane, two critical differences, cutoff, band, block ranges, scratch and limit"
)]
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "crate-internal pair pre-scan flags are passed independently by callers"
)]
#[expect(
    clippy::too_many_lines,
    reason = "fused peer-pair pre-scan coordinates shared projection, direct compact, reuse and clone paths"
)]
pub(crate) fn pre_scan_bound_pair(
    luminance: &BoundPlane,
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
    needs_empty_proof: bool,
    allow_sampled: bool,
    prefer_direct_compact: bool,
    skip: Option<&scan::GroupSkipMasks>,
    bands: &Bands,
    scratch: &mut PreScanScratch,
    shortcut: bool,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> (
    PreScanned,
    PreScanned,
    Option<scan::StageCleanGroups>,
    Option<scan::StageCleanGroups>,
) {
    let height = luminance.len() / width;
    if !crit_a.has_possible_edge(range.0, range.1) && !crit_b.has_possible_edge(range.0, range.1) {
        let all = scan::StageCleanGroups::all_full(width, height);
        return (
            PreScanned::Empty,
            PreScanned::Empty,
            Some(all.clone()),
            Some(all),
        );
    }
    let PreScanScratch {
        bound_lines,
        dot_rows,
        exact_u32,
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
        fine_mask,
        short,
    } = scratch;
    let lum_view = luminance.view_in(short);
    let projection = Projection::find_view(lum_view, width, band, Some(block_ranges));
    let plane: PlaneView<'_> = match projection {
        None => lum_view,
        Some(p) => {
            let src = luminance.materialize_u32_into(bands, exact_u32);
            PlaneView::exact(p.apply(src, bands, dot_rows))
        }
    };
    let change_units = crit_b
        .least_change_cd_m2
        .saturating_mul(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
    let peer_reuse_min = (crit_b.bright_state_contrast.is_none() && projection.is_none())
        .then(|| cutoff.saturating_add(change_units));
    if prefer_direct_compact
        && least_pairs >= 2
        && projection.is_none()
        && band.tile <= 32
        && scan::short_periods(band)
    {
        if !bound_lines
            .as_ref()
            .is_some_and(|l| l.width == width && l.height == height)
        {
            *bound_lines = Some(scan::BoundLines::new(width, height));
        }
        let lines = bound_lines.as_mut().unwrap();
        edge_cache[0].reset(lines);
        edge_cache[1].reset(lines);
        lines.invalidate_rm_q();
        if scan::pre_scan_rm_q_pair(
            plane,
            width,
            crit_a,
            crit_b,
            least_pairs,
            checkerboards_exempt_a || checkerboards_exempt_b,
            block_ranges,
            lines,
        ) {
            let tiles = Tiles::new(band.tile, width, height);
            let eff_min_edges = if checkerboards_exempt_a {
                2 * scan::LEAST_PAIRS
            } else {
                2 * usize::from(least_pairs)
            };
            let pair_identical = checkerboards_exempt_a == checkerboards_exempt_b
                && lines.rm_q_pair_effective_identical(eff_min_edges);
            let any_fine_a = scan::compact_planes(
                compact,
                width,
                plane,
                crit_a,
                band,
                &edge_cache[0],
                lines,
                least_pairs,
                checkerboards_exempt_a,
                None,
                Some(block_ranges),
                None,
                Some(fine_mask),
                true,
                Some(exceeds),
            );
            let mut prior = None;
            let res_a = if any_fine_a {
                let rule_a = MapRule {
                    strong_pairs: least_pairs,
                    finest: band.finest,
                    checkerboards_exempt: checkerboards_exempt_a,
                    dot_pitch: None,
                };
                let retain_a = checkerboards_exempt_a == checkerboards_exempt_b && !pair_identical;
                let result_a = frame_map::compact_presence(
                    compact,
                    tiles,
                    width,
                    rule_a,
                    &mut prior,
                    &[],
                    Some(fine_mask.as_slice()),
                    retain_a,
                );
                finish_compact_presence(
                    result_a,
                    width,
                    height,
                    Some(|rows: &[u64], cols: &[u64]| {
                        plateau::possible_cross_active_view(
                            lum_view,
                            width,
                            crit_a,
                            bands,
                            rows,
                            cols,
                            Some(block_ranges),
                        )
                    }),
                    exceeds,
                )
            } else {
                PreScanned::MappedZero(Dropped::default())
            };
            if matches!(res_a, PreScanned::Unresolved(_)) {
                return (res_a, PreScanned::Unresolved(None), None, None);
            }
            if shortcut
                && matches!(
                    res_a,
                    PreScanned::OverMapped { .. } | PreScanned::LargePresence { .. }
                )
            {
                return (
                    PreScanned::Unresolved(res_a.known_mapped()),
                    PreScanned::Unresolved(None),
                    None,
                    None,
                );
            }
            if pair_identical {
                let crit_b_subset_of_a = crit_a.bright_state_contrast.is_none()
                    && crit_b.bright_state_contrast.is_none()
                    && crit_b.least_change_cd_m2 >= crit_a.least_change_cd_m2
                    && crit_b.darker_state_below_cd_m2.unwrap_or(u32::MAX)
                        <= crit_a.darker_state_below_cd_m2.unwrap_or(u32::MAX);
                let res_b = if matches!(res_a, PreScanned::Empty | PreScanned::MappedZero(_))
                    || crit_b_subset_of_a
                    || peer_reuse_min.is_some_and(|m| range.1 < m)
                {
                    res_a.clone()
                } else {
                    let presence_opt = match &res_a {
                        PreScanned::LargePresence { presence, .. }
                        | PreScanned::UnderMapped { presence, .. } => Some(presence.as_slice()),
                        _ => None,
                    };
                    if let Some(packed) = presence_opt {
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
                        if plateau::possible_cross_active_view(
                            lum_view,
                            width,
                            crit_b,
                            bands,
                            &active_rows,
                            &active_cols,
                            Some(block_ranges),
                        ) {
                            PreScanned::Unresolved(Some(true))
                        } else {
                            res_a.clone()
                        }
                    } else {
                        res_a.clone()
                    }
                };
                return (res_a, res_b, None, None);
            }
            let rule_b = MapRule {
                strong_pairs: least_pairs,
                finest: band.finest,
                checkerboards_exempt: checkerboards_exempt_b,
                dot_pitch: None,
            };
            let res_b = if prior.is_some() {
                let mut dirty = vec![false; tiles.count()];
                let _ = scan::compact_planes(
                    compact,
                    width,
                    plane,
                    crit_b,
                    band,
                    &edge_cache[1],
                    lines,
                    least_pairs,
                    checkerboards_exempt_b,
                    Some((&edge_cache[0], dirty.as_mut_slice())),
                    Some(block_ranges),
                    peer_reuse_min,
                    Some(fine_mask),
                    true,
                    Some(exceeds),
                );
                let result_b = frame_map::compact_presence(
                    compact, tiles, width, rule_b, &mut prior, &dirty, None, false,
                );
                finish_compact_presence(
                    result_b,
                    width,
                    height,
                    Some(|rows: &[u64], cols: &[u64]| {
                        plateau::possible_cross_active_view(
                            lum_view,
                            width,
                            crit_b,
                            bands,
                            rows,
                            cols,
                            Some(block_ranges),
                        )
                    }),
                    exceeds,
                )
            } else {
                let any_fine_b = scan::compact_planes(
                    compact,
                    width,
                    plane,
                    crit_b,
                    band,
                    &edge_cache[1],
                    lines,
                    least_pairs,
                    checkerboards_exempt_b,
                    None,
                    Some(block_ranges),
                    peer_reuse_min,
                    Some(fine_mask),
                    true,
                    Some(exceeds),
                );
                if any_fine_b {
                    let result_b = frame_map::compact_presence(
                        compact,
                        tiles,
                        width,
                        rule_b,
                        &mut None,
                        &[],
                        Some(fine_mask.as_slice()),
                        false,
                    );
                    finish_compact_presence(
                        result_b,
                        width,
                        height,
                        Some(|rows: &[u64], cols: &[u64]| {
                            plateau::possible_cross_active_view(
                                lum_view,
                                width,
                                crit_b,
                                bands,
                                rows,
                                cols,
                                Some(block_ranges),
                            )
                        }),
                        exceeds,
                    )
                } else {
                    PreScanned::MappedZero(Dropped::default())
                }
            };
            return (res_a, res_b, None, None);
        }
    }
    let cov_block_ranges = projection.is_none().then_some(block_ranges);
    let cov_skip = projection.is_none().then_some(skip).flatten();
    let ((cov_a, cov_b), [clean_a, clean_b]) = if least_pairs == 0 {
        let mut fallback_u32 = Vec::new();
        let plane_u32 = plane.oracle.materialize_into(&mut fallback_u32);
        let [a, b] = scan::covered_pixels_bounded(
            plane_u32,
            width,
            [crit_a, crit_b],
            Some(cutoff),
            band,
            least_pairs,
            cov_block_ranges,
            bands,
            bound_lines,
            exceeds,
        );
        (((a, false), (b, false)), [None, None])
    } else {
        let ([a, b], cleans) = scan::covered_union(
            plane,
            width,
            [crit_a, crit_b],
            Some(cutoff),
            band,
            least_pairs,
            cov_block_ranges,
            needs_empty_proof,
            allow_sampled,
            cov_skip,
            bound_lines,
            union_marks,
            edge_cache,
            exceeds,
        );
        ((a, b), cleans)
    };
    let mut prior = None;
    let retain =
        checkerboards_exempt_a == checkerboards_exempt_b && exceeds(cov_b.0.covered as u64);
    let mut finish = |critical,
                      checkerboards_exempt,
                      coverage,
                      index: usize,
                      peer,
                      peer_reuse_min,
                      keep,
                      prior: &mut Option<(Vec<TileTests>, Vec<u32>)>,
                      fine_mask: &mut Vec<u64>,
                      bound_lines: Option<&mut scan::BoundLines>| {
        finish_prescan_from_covered(
            lum_view,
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
            peer_reuse_min,
            prior,
            keep,
            compact,
            raster,
            touched,
            fine_mask,
            bound_lines,
            bands,
            chains,
            samples,
            map,
            roles,
            band_tests,
            exceeds,
        )
    };
    let res_a = finish(
        crit_a,
        checkerboards_exempt_a,
        &cov_a,
        0,
        None,
        None,
        retain,
        &mut prior,
        fine_mask,
        bound_lines.as_mut(),
    );
    if matches!(res_a, PreScanned::Unresolved(_)) {
        return (res_a, PreScanned::Unresolved(None), clean_a, clean_b);
    }
    if shortcut
        && matches!(
            res_a,
            PreScanned::OverMapped { .. } | PreScanned::LargePresence { .. }
        )
    {
        return (
            PreScanned::Unresolved(res_a.known_mapped()),
            PreScanned::Unresolved(None),
            clean_a,
            clean_b,
        );
    }
    let crit_b_subset_of_a = crit_a.bright_state_contrast.is_none()
        && crit_b.bright_state_contrast.is_none()
        && crit_b.least_change_cd_m2 >= crit_a.least_change_cd_m2
        && crit_b.darker_state_below_cd_m2.unwrap_or(u32::MAX)
            <= crit_a.darker_state_below_cd_m2.unwrap_or(u32::MAX);
    let compact_pair_path =
        least_pairs >= 2 && projection.is_none() && band.tile <= 32 && scan::short_periods(band);
    let both_exceed = exceeds(cov_a.0.covered as u64) && exceeds(cov_b.0.covered as u64);
    let same_chk = least_pairs > 0 && checkerboards_exempt_a == checkerboards_exempt_b;
    if same_chk && both_exceed && compact_pair_path {
        let compact_identical = bound_lines.as_mut().is_some_and(|bl| {
            let identical = bl.rm_q_pair_compact_identical(
                least_pairs,
                checkerboards_exempt_a,
                prior.is_some(),
                usize::try_from(band.tile).unwrap_or(usize::MAX),
                fine_mask.as_slice(),
                !crit_b_subset_of_a,
            );
            if bl.step == scan::ScanStep::UnchangedLeftOut && bl.holds_two_rule_sets() {
                bl.step = scan::ScanStep::Compared;
            }
            identical
                && !bl.any_unread_row_group(|group| {
                    // Nobody has compared these rows. Bright stripes in them can be a pattern for one
                    // of the two rule sets only.
                    let columns = width.div_ceil(crate::bands::BAND_ROWS);
                    let blocks = &block_ranges[group * columns..(group + 1) * columns];
                    let wider = if crit_b_subset_of_a { crit_a } else { crit_b };
                    let edges = scan::block_row_edge_ub(block_ranges, width, columns, group, wider);
                    blocks
                        .iter()
                        .any(|&(_, max)| max >= cutoff.saturating_add(change_units))
                        && edges + 2 >= 2 * usize::from(least_pairs)
                        && !skip.is_some_and(|skip| skip.full[0][group])
                })
        });
        if compact_identical {
            if crit_b_subset_of_a
                || (crit_a.bright_state_contrast.is_none()
                    && crit_b.bright_state_contrast.is_none()
                    && crit_a.least_change_cd_m2 == crit_b.least_change_cd_m2
                    && peer_reuse_min.is_some_and(|m| range.1 < m))
            {
                return (res_a.clone(), res_a, clean_a, clean_b);
            }
            let crit_b_groups_covered = !cov_b.0.skipped_candidates
                || crit_b_subset_of_a
                || peer_reuse_min.is_some_and(|m| range.1 < m)
                || (crit_a.bright_state_contrast.is_none()
                    && crit_b.bright_state_contrast.is_none()
                    && crit_a.least_change_cd_m2 == crit_b.least_change_cd_m2
                    && block_ranges
                        .iter()
                        .filter(|&&(bmin, _)| bmin >= cutoff)
                        .map(|&(bmin, _)| bmin)
                        .min()
                        .is_none_or(|lo| !crit_b.has_possible_edge(lo, range.1)));
            if crit_b_groups_covered
                && matches!(
                    res_a,
                    PreScanned::Empty
                        | PreScanned::MappedZero(_)
                        | PreScanned::UnderMapped { .. }
                        | PreScanned::LargePresence { .. }
                )
            {
                let res_b = match &res_a {
                    PreScanned::Empty | PreScanned::MappedZero(_) => res_a.clone(),
                    PreScanned::LargePresence { presence, .. }
                    | PreScanned::UnderMapped { presence, .. } => {
                        let mut active_rows = vec![0u64; height.div_ceil(64)];
                        let mut active_cols = vec![0u64; width.div_ceil(64)];
                        let mut any_active = false;
                        for (index, &word) in presence.iter().enumerate() {
                            let mut remaining = word;
                            if remaining != 0 {
                                any_active = true;
                            }
                            while remaining != 0 {
                                let pixel = index * 32 + remaining.trailing_zeros() as usize;
                                let row = pixel / width;
                                let col = pixel % width;
                                active_rows[row / 64] |= 1 << (row % 64);
                                active_cols[col / 64] |= 1 << (col % 64);
                                remaining &= remaining - 1;
                            }
                        }
                        if any_active
                            && plateau::possible_cross_active_view(
                                lum_view,
                                width,
                                crit_b,
                                bands,
                                &active_rows,
                                &active_cols,
                                Some(block_ranges),
                            )
                        {
                            PreScanned::Unresolved(Some(true))
                        } else {
                            res_a.clone()
                        }
                    }
                    _ => unreachable!("matched Empty/MappedZero/UnderMapped/LargePresence"),
                };
                return (res_a, res_b, clean_a, clean_b);
            }
        }
    }
    // Two equal counts do not show that both rule sets find the same. A count can stop before it
    // has seen every line, and above the area limit a line that nobody read can still decide
    // whether a tile is a checkerboard. So the second rule set gets its own result here. Below the
    // limit that usually takes no map.
    let res_b = finish(
        crit_b,
        checkerboards_exempt_b,
        &cov_b,
        1,
        Some(&edge_cache[0]),
        peer_reuse_min,
        false,
        &mut prior,
        fine_mask,
        bound_lines.as_mut(),
    );
    (res_a, res_b, clean_a, clean_b)
}

type LastScannedPresence = (PlaneId, Arc<Vec<u32>>);

impl PatternDetector {
    /// Attaches the shared map buffer pool so replaced full maps during bound application are
    /// recycled instead of deallocated via `munmap`.
    pub(crate) fn set_bound_map_pool(&mut self, pool: Arc<super::MapBufferPool>) {
        self.recent.1.map_pool = Some(pool);
    }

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
        luminance: &BoundPlane,
        block_ranges: &Arc<Vec<(u32, u32)>>,
        prescanned: PreScanned,
        peer_synced: Option<(&Self, bool)>,
        bands: &Bands,
        compact_bands: Option<(&Bands, usize)>,
        staging: &mut Staging,
        scratch_pool: &mut Vec<PreScanScratch>,
        recycled: &mut Vec<BoundPlane>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        let areas = self.apply_prescanned_bound_inner(
            number,
            timeline,
            end,
            luminance,
            block_ranges,
            prescanned,
            peer_synced,
            bands,
            compact_bands,
            staging,
            scratch_pool,
            recycled,
            exceeds,
        );
        self.settle_bound(number, luminance, block_ranges, areas, recycled)
    }

    /// Records frame `number` in `recent` and resets `last_bound` when another stage has already
    /// rendered this frame inconclusive, skipping `mature_pixels`, plateau cross-checks, and
    /// fallback full-plane scans while preserving exact `recent` and `hold` state for later frames.
    #[expect(
        clippy::too_many_arguments,
        reason = "frame metadata, optional prescan outcome, bands and recycled plane sink"
    )]
    pub(crate) fn record_unresolved_bound(
        &mut self,
        number: u32,
        luminance: &BoundPlane,
        block_ranges: &Arc<Vec<(u32, u32)>>,
        range: (u32, u32),
        repeated: bool,
        prescanned: Option<PreScanned>,
        bands: &Bands,
        recycled: &mut Vec<BoundPlane>,
    ) {
        if repeated {
            if range.0 != range.1 {
                if self.hold.is_continuing(number) {
                    self.repeat(number, &[]);
                } else {
                    let lum_arc = luminance.materialize_u32(bands);
                    self.repeat(number, &lum_arc);
                }
            }
            self.recent.push_repeat(number, recycled);
            self.last_bound = LastBound::None;
            return;
        }
        match prescanned {
            Some(
                PreScanned::Empty
                | PreScanned::MappedZero(_)
                | PreScanned::UnderCovered {
                    present: Some(false),
                    ..
                }
                | PreScanned::Unresolved(Some(false)),
            ) => {
                self.recent.push(number, RecentData::Empty, recycled);
            }
            Some(
                PreScanned::UnderMapped { presence, .. }
                | PreScanned::LargePresence { presence, .. },
            ) => {
                self.recent
                    .push(number, RecentData::Presence(presence), recycled);
            }
            Some(PreScanned::OverMapped { mapped, .. }) => {
                self.recent.push(
                    number,
                    RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
                    recycled,
                );
                if let Some(back) = self.recent.0.back_mut() {
                    back.mapped = Some(mapped > 0);
                }
            }
            Some(
                PreScanned::UnderCovered {
                    present: mapped, ..
                }
                | PreScanned::Unresolved(mapped),
            ) => {
                self.recent.push(
                    number,
                    RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
                    recycled,
                );
                if let Some(back) = self.recent.0.back_mut() {
                    back.mapped = mapped;
                }
            }
            None => {
                self.recent.push(
                    number,
                    RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
                    recycled,
                );
            }
        }
        self.last_bound = LastBound::None;
    }

    /// Keeps the bound history exact for later frames when frame `number` is inconclusive:
    /// the frame's picture stays in `recent` and no repeat reuses a stale certification.
    fn settle_bound(
        &mut self,
        number: u32,
        luminance: &BoundPlane,
        block_ranges: &Arc<Vec<(u32, u32)>>,
        areas: Option<(Dropped, u64)>,
        recycled: &mut Vec<BoundPlane>,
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
                    RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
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
            RecentData::Luminance(_, _) => latest.mapped,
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
        luminance: &BoundPlane,
        block_ranges: &Arc<Vec<(u32, u32)>>,
        prescanned: PreScanned,
        peer_synced: Option<(&Self, bool)>,
        bands: &Bands,
        compact_bands: Option<(&Bands, usize)>,
        staging: &mut Staging,
        scratch_pool: &mut Vec<PreScanScratch>,
        recycled: &mut Vec<BoundPlane>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        match prescanned {
            PreScanned::Empty => {
                self.release_bound_maps();
                self.recent.push(number, RecentData::Empty, recycled);
                self.last_bound = LastBound::Empty;
                Some((Dropped::default(), 0))
            }
            PreScanned::UnderCovered {
                present: mapped, ..
            } => {
                self.release_bound_maps();
                if mapped == Some(false) {
                    self.recent.push(number, RecentData::Empty, recycled);
                } else {
                    self.recent.push(
                        number,
                        RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
                        recycled,
                    );
                    self.recent.0.back_mut().unwrap().mapped = mapped;
                }
                self.last_bound = LastBound::UnderCovered;
                Some((Dropped::default(), 0))
            }
            PreScanned::MappedZero(dropped) => {
                self.release_bound_maps();
                self.recent.push(number, RecentData::Empty, recycled);
                self.last_bound = LastBound::UnderMapped(dropped);
                Some((dropped, 0))
            }
            PreScanned::UnderMapped { dropped, presence } => {
                self.release_bound_maps();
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
                if let Some((peer, synced)) = peer_synced {
                    self.adopt_peer_recent_presence(peer, synced, recycled);
                }
                let mature = self.mature_pixels(
                    number,
                    timeline,
                    end?,
                    bands,
                    compact_bands,
                    staging,
                    scratch_pool,
                    recycled,
                    exceeds,
                )?;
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
                let old_map = core::mem::replace(&mut self.map, Arc::new(map));
                if let Ok(buf) = Arc::try_unwrap(old_map) {
                    if self.recent.1.scratch_map.capacity() < buf.capacity() {
                        self.recent.1.scratch_map = buf;
                    } else if let Some(pool) = self.recent.1.map_pool.as_deref() {
                        pool.put_full(buf, [!0; 2]);
                    } else if self.spare_map.is_none() {
                        self.spare_map = Some((Arc::new(buf), [!0; 2]));
                    }
                }
                self.roles = roles;
                self.recent.push(
                    number,
                    RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
                    recycled,
                );
                self.recent.0.back_mut().unwrap().mapped = Some(mapped > 0);
                if let Some((peer, synced)) = peer_synced {
                    self.adopt_peer_recent_presence(peer, synced, recycled);
                }
                let mature = self.mature_pixels(
                    number,
                    timeline,
                    end?,
                    bands,
                    compact_bands,
                    staging,
                    scratch_pool,
                    recycled,
                    exceeds,
                )?;
                if exceeds(mature) && self.probe.certified(number) != mature {
                    self.last_bound = LastBound::None;
                    return None;
                }
                let cross_checked = mature > 0;
                if cross_checked
                    && needs_cross_check
                    && plateau::possible_cross_active_view(
                        luminance.view_in(&mut Vec::new()),
                        self.width,
                        self.key.critical_difference,
                        bands,
                        &active_rows,
                        &active_cols,
                        Some(block_ranges.as_slice()),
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
                self.release_bound_maps();
                if mapped == Some(false) {
                    self.recent.push(number, RecentData::Empty, recycled);
                } else if mapped.is_some() {
                    self.recent.push(
                        number,
                        RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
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
        luminance: &BoundPlane,
        block_ranges: &Arc<Vec<(u32, u32)>>,
        range: (u32, u32),
        repeated: bool,
        peer: Option<(&Self, bool)>,
        bands: &Bands,
        compact_bands: Option<(&Bands, usize)>,
        staging: &mut Staging,
        scratch_pool: &mut Vec<PreScanScratch>,
        recycled: &mut Vec<BoundPlane>,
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
            compact_bands,
            staging,
            scratch_pool,
            recycled,
            exceeds,
        );
        self.settle_bound(number, luminance, block_ranges, areas, recycled)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the source frame, timing, block envelopes, peer result and shared scan buffers"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "bound check coordinates fast-path staging, repeated-frame reuse and detailed map resolution"
    )]
    fn check_bound_inner(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &BoundPlane,
        block_ranges: &Arc<Vec<(u32, u32)>>,
        range: (u32, u32),
        repeated: bool,
        peer: Option<(&Self, bool)>,
        bands: &Bands,
        compact_bands: Option<(&Bands, usize)>,
        staging: &mut Staging,
        scratch_pool: &mut Vec<PreScanScratch>,
        recycled: &mut Vec<BoundPlane>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        if repeated && range.0 != range.1 {
            if self.hold.is_continuing(number) {
                self.repeat(number, &[]);
            } else {
                let lum_arc = luminance.materialize_u32(bands);
                self.repeat(number, &lum_arc);
            }
            if self.hold.at(number).is_some() {
                self.recent.push_repeat(number, recycled);
                return None;
            }
        }
        // On an agreeing within-frame peer that already certified this frame, reuse its
        // per-frame bound outcome directly without re-scanning the 8 MB plane.
        if let Some((peer, synced_with_peer)) = peer {
            return self.check_bound_from_peer(
                number,
                timeline,
                end,
                luminance,
                block_ranges,
                peer,
                synced_with_peer,
                bands,
                compact_bands,
                staging,
                scratch_pool,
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
                    let mature = self.mature_pixels(
                        number,
                        timeline,
                        end?,
                        bands,
                        compact_bands,
                        staging,
                        scratch_pool,
                        recycled,
                        exceeds,
                    )?;
                    if exceeds(mature) && self.probe.certified(number) != mature {
                        self.last_bound = LastBound::None;
                        return None;
                    }
                    if mature > 0 && !cross_checked {
                        let (active_rows, active_cols) = map_active_masks(&self.map, self.width);
                        if plateau::possible_cross_active_view(
                            luminance.view_in(&mut Vec::new()),
                            self.width,
                            self.key.critical_difference,
                            bands,
                            &active_rows,
                            &active_cols,
                            Some(block_ranges.as_slice()),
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
        let lum_arc = luminance.materialize_u32(bands);
        let lum: &[u32] = lum_arc.as_slice();
        let projection = Projection::find(lum, self.width, &self.band);
        let plane = projection.map_or(lum, |p| p.apply(lum, bands, &mut staging.dot_rows));
        let cov_block_ranges = projection.is_none().then_some(block_ranges.as_slice());
        let [covered_bounds] = scan::covered_pixels_bounded(
            plane,
            self.width,
            [critical],
            None,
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
            lum,
            block_ranges,
            projection.is_some(),
            &covered_bounds,
            bands,
            compact_bands,
            staging,
            scratch_pool,
            recycled,
            exceeds,
        )
    }

    /// Evaluates bounds for two detectors sharing one luminance plane (a peer pair
    /// whose critical differences disagree only above `cutoff`) in a single fused
    /// scan over the plane.
    #[expect(
        clippy::too_many_arguments,
        reason = "two detectors, shared plane, cutoff, timeline, staging, scratch pool, recycled planes and limit"
    )]
    pub(crate) fn check_bound_pair(
        first: &mut Self,
        second: &mut Self,
        cutoff: u32,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &BoundPlane,
        block_ranges: &Arc<Vec<(u32, u32)>>,
        range: (u32, u32),
        bands: &Bands,
        staging: &mut Staging,
        scratch_pool: &mut Vec<PreScanScratch>,
        recycled: &mut Vec<BoundPlane>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<((Dropped, u64), (Dropped, u64))> {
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
        let lum_arc = luminance.materialize_u32(bands);
        let lum: &[u32] = lum_arc.as_slice();
        let projection = Projection::find(lum, first.width, &first.band);
        let plane = projection.map_or(lum, |p| p.apply(lum, bands, &mut staging.dot_rows));
        let cov_block_ranges = projection.is_none().then_some(block_ranges.as_slice());
        let [cov_a, cov_b] = scan::covered_pixels_bounded(
            plane,
            first.width,
            [crit_a, crit_b],
            Some(cutoff),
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
            lum,
            block_ranges,
            projection.is_some(),
            &cov_a,
            bands,
            None,
            staging,
            scratch_pool,
            recycled,
            exceeds,
        );
        let res_a = first.settle_bound(number, luminance, block_ranges, res_a, recycled);
        let res_b = second.finish_bound_from_covered(
            number,
            timeline,
            end,
            luminance,
            lum,
            block_ranges,
            projection.is_some(),
            &cov_b,
            bands,
            None,
            staging,
            scratch_pool,
            recycled,
            exceeds,
        );
        let res_b = second.settle_bound(number, luminance, block_ranges, res_b, recycled);
        Some((res_a?, res_b?))
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "frame metadata, covered bounds, staging, scratch pool, recycled planes and limit predicate"
    )]
    fn finish_bound_from_covered(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: Option<i128>,
        luminance: &BoundPlane,
        lum: &[u32],
        block_ranges: &Arc<Vec<(u32, u32)>>,
        projected: bool,
        covered_bounds: &scan::CoveredBounds,
        bands: &Bands,
        compact_bands: Option<(&Bands, usize)>,
        staging: &mut Staging,
        scratch_pool: &mut Vec<PreScanScratch>,
        recycled: &mut Vec<BoundPlane>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        let critical = self.key.critical_difference;
        if covered_bounds.covered == 0 {
            self.recent.push(number, RecentData::Empty, recycled);
            self.last_bound = LastBound::Empty;
            return Some((Dropped::default(), 0));
        }
        self.recent.push(
            number,
            RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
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
                    Some(block_ranges.as_slice()),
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
                    Some(block_ranges.as_slice()),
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
        let mature = self.mature_pixels(
            number,
            timeline,
            end?,
            bands,
            compact_bands,
            staging,
            scratch_pool,
            recycled,
            exceeds,
        )?;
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
                Some(block_ranges.as_slice()),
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
        luminance: &BoundPlane,
        block_ranges: &Arc<Vec<(u32, u32)>>,
        peer: &Self,
        synced_with_peer: bool,
        bands: &Bands,
        compact_bands: Option<(&Bands, usize)>,
        staging: &mut Staging,
        scratch_pool: &mut Vec<PreScanScratch>,
        recycled: &mut Vec<BoundPlane>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<(Dropped, u64)> {
        self.last_bound = peer.last_bound;
        match peer.last_bound {
            LastBound::Empty => {
                self.recent.push(number, RecentData::Empty, recycled);
                Some((Dropped::default(), 0))
            }
            LastBound::UnderCovered => {
                let is_empty = matches!(
                    peer.recent.0.back().map(|r| &r.data),
                    Some(RecentData::Empty)
                );
                if is_empty {
                    self.recent.push(number, RecentData::Empty, recycled);
                } else {
                    self.recent.push(
                        number,
                        RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
                        recycled,
                    );
                    self.recent.0.back_mut().unwrap().mapped =
                        peer.recent.0.back().and_then(|r| r.mapped);
                }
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
                self.map = Arc::clone(&peer.map);
                self.roles.clone_from(&peer.roles);
                let src = peer.recent.0.back().filter(|r| r.number == number);
                let data = match src.map(|p| &p.data) {
                    Some(RecentData::Presence(bits)) => RecentData::Presence(Arc::clone(bits)),
                    _ => RecentData::Luminance(luminance.clone(), opt_block_ranges(block_ranges)),
                };
                self.recent.push(number, data, recycled);
                self.recent.0.back_mut().unwrap().mapped = Some(mapped > 0);
                self.adopt_peer_recent_presence(peer, synced_with_peer, recycled);
                let mature = self.mature_pixels(
                    number,
                    timeline,
                    end?,
                    bands,
                    compact_bands,
                    staging,
                    scratch_pool,
                    recycled,
                    exceeds,
                )?;
                if exceeds(mature) && self.probe.certified(number) != mature {
                    self.last_bound = LastBound::None;
                    return None;
                }
                if mature > 0 && !cross_checked {
                    let (active_rows, active_cols) = map_active_masks(&self.map, self.width);
                    if plateau::possible_cross_active_view(
                        luminance.view_in(&mut Vec::new()),
                        self.width,
                        self.key.critical_difference,
                        bands,
                        &active_rows,
                        &active_cols,
                        Some(block_ranges.as_slice()),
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
        if scratch_map.len() != self.pixels {
            scratch_map.resize(self.pixels, MapPixel::default());
        }
        let mut scratch_arc = Arc::new(core::mem::take(scratch_map));
        core::mem::swap(&mut self.map, &mut scratch_arc);
        self.scan_map(
            plane,
            false,
            bands,
            &mut staging.chains,
            &mut staging.samples,
            &mut staging.dot_rows,
        );
        let packed = pack_presence(&self.map);
        core::mem::swap(&mut self.map, &mut scratch_arc);
        if let Ok(buf) = Arc::try_unwrap(scratch_arc) {
            *scratch_map = buf;
        }
        packed
    }

    /// Adopts already-computed `RecentData::Empty` / `RecentData::Presence` entries from an
    /// agreeing peer detector for matching past frames so `mature_pixels` never compact-scans
    /// the exact same past frame twice.
    fn adopt_peer_recent_presence(
        &mut self,
        peer: &Self,
        synced_with_peer: bool,
        recycled: &mut Vec<BoundPlane>,
    ) {
        let compatible_base = self.key.photometry == peer.key.photometry
            && self.band == peer.band
            && self.key.least_pairs == peer.key.least_pairs
            && self.key.checkerboards_exempt == peer.key.checkerboards_exempt;
        if !compatible_base {
            return;
        }
        let same_spatial = self.key.critical_difference == peer.key.critical_difference;
        if !synced_with_peer && !same_spatial {
            return;
        }
        let Some(peer_start) = peer.recent.0.front().map(|r| r.number) else {
            return;
        };
        for entry in &mut self.recent.0 {
            if !matches!(entry.data, RecentData::Luminance(_, _)) {
                continue;
            }
            let Some(offset) = entry.number.checked_sub(peer_start) else {
                continue;
            };
            let Some(peer_entry) = peer.recent.0.get(offset as usize) else {
                continue;
            };
            if peer_entry.number != entry.number {
                continue;
            }
            let replacement = match &peer_entry.data {
                RecentData::Empty => Some(RecentData::Empty),
                RecentData::Presence(bits) => Some(RecentData::Presence(Arc::clone(bits))),
                RecentData::Luminance(_, _) => None,
            };
            if let Some(new_data) = replacement
                && let RecentData::Luminance(old, _) = core::mem::replace(&mut entry.data, new_data)
            {
                recycled.push(old);
            }
        }
    }

    /// Follow each current pixel backwards over the same gaps as `update_presence`.
    /// Once an appearance reaches the maturity cutoff, earlier appearances cannot change
    /// its age class. The oldest possible link goes back one further gap from the cutoff.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "timeline, scan buffers, scratch pool, recycled plane sink and early-exit limit"
    )]
    fn mature_pixels(
        &mut self,
        number: u32,
        timeline: &Timeline,
        end: i128,
        bands: &Bands,
        compact_bands: Option<(&Bands, usize)>,
        staging: &mut Staging,
        scratch_pool: &mut Vec<PreScanScratch>,
        recycled: &mut Vec<BoundPlane>,
        exceeds: &(impl Fn(u64) -> bool + Sync),
    ) -> Option<u64> {
        type ScannedPresence = (PlaneId, Option<Arc<Vec<u32>>>);
        type PendingScan = (PlaneId, BoundPlane, Option<Arc<Vec<(u32, u32)>>>);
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
        // Pre-scan unique `RecentData::Luminance` frames in parallel across `bands` using compact
        // 2B/px planes (`compact_planes` + `compact_presence`) with pooled `PreScanScratch`
        // buffers instead of falling back to serial 8 MiB `materialize_u32` + 24 MiB `scratch_map`.
        let can_compact =
            self.key.least_pairs >= 2 && self.band.tile <= 32 && scan::short_periods(&self.band);
        let direct_from = timeline
            .oldest_within(number, span)
            .saturating_sub(1)
            .max(1);
        let width = self.width;
        let height = self.pixels / width;
        let band = self.band;
        let critical = self.key.critical_difference;
        let least_pairs = self.key.least_pairs;
        let checkerboards_exempt = self.key.checkerboards_exempt;
        let tiles = Tiles::new(band.tile, width, height);
        let rule = MapRule {
            strong_pairs: least_pairs,
            finest: band.finest,
            checkerboards_exempt,
            dot_pitch: None,
        };
        let expected_blocks =
            width.div_ceil(crate::bands::BAND_ROWS) * height.div_ceil(crate::bands::BAND_ROWS);
        let compact_recent_range =
            |range: core::ops::RangeInclusive<u32>,
             recent: &mut RecentPlanes,
             scratch_pool: &mut Vec<PreScanScratch>,
             recycled: &mut Vec<BoundPlane>| {
                const MAX_BOUND_SCRATCHES: usize = 2;
                if range.is_empty() {
                    return;
                }
                let mut to_scan: Vec<PendingScan> = Vec::new();
                for past in range.clone() {
                    if let RecentData::Luminance(plane, block_ranges) =
                        &recent.0[(past - start) as usize].data
                    {
                        let id = plane.id();
                        if !to_scan.iter().any(|&(p, _, _)| p == id) {
                            to_scan.push((id, plane.clone(), block_ranges.clone()));
                        }
                    }
                }
                if to_scan.is_empty() {
                    return;
                }
                let scan_one = |scratch: &mut PreScanScratch,
                                (id, plane, block_ranges): PendingScan|
                 -> ScannedPresence {
                    let view = plane.view_in(&mut scratch.short);
                    let blocks = block_ranges
                        .as_deref()
                        .map(Vec::as_slice)
                        .filter(|r| r.len() == expected_blocks);
                    if Projection::find_view(view, width, &band, blocks).is_some() {
                        return (id, None);
                    }
                    let lines = scratch
                        .bound_lines
                        .get_or_insert_with(|| scan::BoundLines::new(width, height));
                    if lines.width != width || lines.height != height {
                        *lines = scan::BoundLines::new(width, height);
                    }
                    let cache = &mut scratch.edge_cache[0];
                    cache.reset(lines);
                    lines.invalidate_rm_q();
                    let any_fine = scan::compact_planes_presence_view(
                        &mut scratch.compact,
                        width,
                        view,
                        critical,
                        &band,
                        cache,
                        lines,
                        least_pairs,
                        checkerboards_exempt,
                        blocks,
                        Some(&mut scratch.fine_mask),
                    );
                    if !any_fine {
                        return (id, Some(Arc::new(Vec::new())));
                    }
                    let mut prior = None;
                    let (_, mapped, presence) = frame_map::compact_presence(
                        &scratch.compact,
                        tiles,
                        width,
                        rule,
                        &mut prior,
                        &[],
                        Some(scratch.fine_mask.as_slice()),
                        false,
                    );
                    let bits = if mapped == 0 {
                        Some(Arc::new(Vec::new()))
                    } else {
                        Some(Arc::new(presence))
                    };
                    (id, bits)
                };
                let run_bands = compact_bands
                    .filter(|&(cb, min_items)| {
                        !cb.is_single_threaded() && to_scan.len() >= min_items
                    })
                    .map(|(cb, _)| cb)
                    .or_else(|| {
                        (!bands.is_single_threaded() && to_scan.len() >= 2).then_some(bands)
                    });
                let scanned: Vec<ScannedPresence> = if let Some(par_bands) = run_bands {
                    struct ScratchGuard<'a> {
                        pool: &'a std::sync::Mutex<Vec<PreScanScratch>>,
                        scratch: Option<PreScanScratch>,
                    }
                    impl Drop for ScratchGuard<'_> {
                        fn drop(&mut self) {
                            if let Some(mut sc) = self.scratch.take() {
                                sc.trim_for_idle_ledger();
                                let mut guard = self
                                    .pool
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                if guard.len() < MAX_BOUND_SCRATCHES {
                                    guard.push(sc);
                                }
                            }
                        }
                    }
                    let n_chunks = to_scan.len().min(MAX_BOUND_SCRATCHES);
                    let mut chunks: Vec<Vec<_>> = (0..n_chunks).map(|_| Vec::new()).collect();
                    for (idx, item) in to_scan.into_iter().enumerate() {
                        chunks[idx % n_chunks].push(item);
                    }
                    let pool_mtx = std::sync::Mutex::new(core::mem::take(scratch_pool));
                    let out: Vec<ScannedPresence> = par_bands
                        .run(chunks, |chunk| {
                            let checked_out = pool_mtx
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .pop()
                                .unwrap_or_default();
                            let mut guard = ScratchGuard {
                                pool: &pool_mtx,
                                scratch: Some(checked_out),
                            };
                            let scratch = guard.scratch.as_mut().expect("checked out");
                            chunk
                                .into_iter()
                                .map(|item| scan_one(scratch, item))
                                .collect::<Vec<_>>()
                        })
                        .into_iter()
                        .flatten()
                        .collect();
                    *scratch_pool = pool_mtx
                        .into_inner()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    out
                } else {
                    let mut scratch = scratch_pool.pop().unwrap_or_default();
                    let out = to_scan
                        .into_iter()
                        .map(|item| scan_one(&mut scratch, item))
                        .collect();
                    scratch.trim_for_idle_ledger();
                    if scratch_pool.len() < MAX_BOUND_SCRATCHES {
                        scratch_pool.push(scratch);
                    }
                    out
                };
                scratch_pool.truncate(MAX_BOUND_SCRATCHES);
                for sc in &mut *scratch_pool {
                    sc.trim_for_idle_ledger();
                }
                for past in range {
                    let frame = &mut recent.0[(past - start) as usize];
                    if let RecentData::Luminance(plane, _) = &frame.data {
                        let id = plane.id();
                        if let Some((_, Some(bits))) = scanned.iter().find(|&&(p, _)| p == id) {
                            let new_data = if bits.is_empty() {
                                RecentData::Empty
                            } else {
                                RecentData::Presence(Arc::clone(bits))
                            };
                            if let RecentData::Luminance(old, _) =
                                core::mem::replace(&mut frame.data, new_data)
                            {
                                recycled.push(old);
                            }
                        }
                    }
                }
            };
        if can_compact {
            compact_recent_range(direct_from..=cutoff, &mut recent, scratch_pool, recycled);
        }
        let mut scratch_map = core::mem::take(&mut recent.1.scratch_map);
        let mut earlier = core::mem::take(&mut recent.1.earlier);
        let mut linked = core::mem::take(&mut recent.1.linked);
        let mut mature_mask = core::mem::take(&mut recent.1.mature_mask);
        let mut last_scanned: Option<LastScannedPresence> = None;
        let trial = self.probe.ready(number);
        let roles = core::mem::take(&mut self.roles);
        let mut bridge_pre_scanned = false;
        let result = linked_bits(
            &now,
            number,
            cutoff,
            |n| timeline.oldest_within(n, span).saturating_sub(1),
            |past| {
                if can_compact && !bridge_pre_scanned && (past < direct_from || past > cutoff) {
                    bridge_pre_scanned = true;
                    if first < direct_from {
                        compact_recent_range(
                            first..=(direct_from - 1),
                            &mut recent,
                            scratch_pool,
                            recycled,
                        );
                    }
                    let any_older_present = (first..direct_from)
                        .any(|p| !matches!(recent.0[(p - start) as usize].data, RecentData::Empty));
                    if any_older_present && cutoff + 1 < number {
                        compact_recent_range(
                            (cutoff + 1)..=(number - 1),
                            &mut recent,
                            scratch_pool,
                            recycled,
                        );
                    }
                }
                let frame = &mut recent.0[(past - start) as usize];
                debug_assert_eq!(frame.number, past);
                match &frame.data {
                    RecentData::Empty => None,
                    RecentData::Presence(bits) => Some(Arc::clone(bits)),
                    RecentData::Luminance(plane, _) => {
                        let id = plane.id();
                        let bits = if let Some((prev_id, prev_bits)) = &last_scanned
                            && *prev_id == id
                        {
                            Arc::clone(prev_bits)
                        } else {
                            let mat = plane.materialize_u32(bands);
                            let packed = self.past_presence(&mat, bands, staging, &mut scratch_map);
                            last_scanned = Some((id, Arc::clone(&packed)));
                            packed
                        };
                        if let RecentData::Luminance(old, _) = core::mem::replace(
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
            &mut earlier,
            &mut linked,
            &mut mature_mask,
        );
        recent.1.scratch_map = scratch_map;
        recent.1.earlier = earlier;
        recent.1.linked = linked;
        self.recent = recent;
        self.roles = roles;
        if let Some(mature) = result
            && trial
            && exceeds(mature)
            && mature <= self.pixels as u64 * 2 / 5
        {
            if prescanned {
                let Some(last_hist) = self.probe.history.back() else {
                    self.recent.1.mature_mask = mature_mask;
                    return None;
                };
                let lum = last_hist.1.materialize_u32(bands);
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
        self.recent.1.mature_mask = mature_mask;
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
        &mut Vec::new(),
        &mut Vec::new(),
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "reuses caller-owned bitset scratch buffers to avoid per-call mmap/munmap"
)]
fn linked_bits(
    now: &[u32],
    number: u32,
    cutoff: u32,
    oldest: impl Fn(u32) -> u32,
    mut presence: impl FnMut(u32) -> Option<Arc<Vec<u32>>>,
    exceeds: &impl Fn(u64) -> bool,
    earlier: &mut Vec<u32>,
    linked: &mut Vec<u32>,
    mask: &mut Vec<u32>,
) -> Option<u64> {
    earlier.clear();
    earlier.resize(now.len(), 0);
    linked.clear();
    linked.resize(now.len(), 0);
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
            for ((hit, &word), &old) in linked.iter_mut().zip(now).zip(earlier.iter()) {
                *hit = word & old;
            }
            let direct = bit_count(linked);
            if exceeds(direct) {
                return None;
            }
            if past < oldest(cutoff + 1).max(1) {
                core::mem::swap(mask, linked);
                return Some(direct);
            }
            changed = false;
        } else if changed && let Some(bits) = presence(frame) {
            for (((hit, &word), &old), &bridge) in linked
                .iter_mut()
                .zip(now)
                .zip(earlier.iter())
                .zip(bits.iter())
            {
                *hit |= word & old & bridge;
            }
            if exceeds(bit_count(linked)) {
                return None;
            }
        }
    }
    core::mem::swap(mask, linked);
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
        recent.push(
            1,
            RecentData::Luminance(BoundPlane::Exact(Arc::clone(&plane)), None),
            &mut recycled,
        );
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
            recent.push(
                n,
                RecentData::Luminance(BoundPlane::Exact(Arc::clone(&plane)), None),
                &mut recycled,
            );
        }
        let newest = recent.0.back().unwrap();
        let RecentData::Luminance(BoundPlane::Exact(newest_plane), _) = &newest.data else {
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
        let mut history = Vec::new();

        // Use each pixel index as its history across the first 13 maps.
        // A partial last word checks padding. Equal counts alone would
        // miss an onset assigned to the wrong pixel.
        for pair in [0, 1, 4, 10, 16, 17, 28, 31, 37, 49, 50, 53, 64, 66, 68].windows(2) {
            timeline.push(pair[0]);
            let number = timeline.frames();
            detector.before = Arc::clone(&detector.map);
            for (i, pixel) in Arc::make_mut(&mut detector.map).iter_mut().enumerate() {
                let present = number == 14 || i & (1 << (number - 1)) != 0;
                *pixel = if present {
                    super::super::MapPixel::with_pairs(6)
                } else {
                    MapPixel::default()
                };
            }
            detector.band_has_map = [!0; 2];
            detector.band_has_before = [!0; 2];
            let gap_from = timeline.oldest_within(number, span);
            detector.update_presence(number, gap_from, false, &bands);
            let now = pack_presence(&detector.map);
            let cutoff = timeline.newest_before(i128::from(pair[1]), span);
            if cutoff > 0 && cutoff < number {
                let mut earlier = Vec::new();
                let mut linked = Vec::new();
                let mut mask = Vec::new();
                let count = linked_bits(
                    &now,
                    number,
                    cutoff,
                    |n| timeline.oldest_within(n, span).saturating_sub(1),
                    |n| Some(Arc::clone(&history[(n - 1) as usize])),
                    &|_| false,
                    &mut earlier,
                    &mut linked,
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

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test of #6A busted-sampled non-direct pair_clone vs independent single scans"
    )]
    fn busted_sampled_pair_clone_matches_independent_single_scans() {
        use crate::bands::Bands;
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::CriticalDifference;
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 160;
        let height: usize = 128;
        let band = crate::pattern::Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let bands = Bands::new(width);
        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let crit_a = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let crit_b = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let cutoff = cd(160);
        let exceeds = |c: u64| c > ((width * height) / 4) as u64;

        let build_block_ranges = |plane: &[u32]| -> (Vec<(u32, u32)>, (u32, u32)) {
            let bc = width.div_ceil(16);
            let br = height.div_ceil(16);
            let mut ranges = vec![(u32::MAX, 0_u32); br * bc];
            let mut g_lo = u32::MAX;
            let mut g_hi = 0_u32;
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    g_lo = g_lo.min(v);
                    g_hi = g_hi.max(v);
                    let slot = &mut ranges[(y / 16) * bc + (x / 16)];
                    slot.0 = slot.0.min(v);
                    slot.1 = slot.1.max(v);
                }
            }
            (ranges, (g_lo, g_hi))
        };

        let assert_prescanned_eq =
            |lhs: &PreScanned, rhs: &PreScanned, label: &str| match (lhs, rhs) {
                (PreScanned::Empty, PreScanned::Empty)
                | (PreScanned::UnderCovered { .. }, PreScanned::UnderCovered { .. }) => {}
                (PreScanned::MappedZero(da), PreScanned::MappedZero(db)) => {
                    assert_eq!(da.either, db.either, "{label} MappedZero.either");
                    assert_eq!(
                        da.incoherent, db.incoherent,
                        "{label} MappedZero.incoherent"
                    );
                    if exceeds(da.either) {
                        assert_eq!(
                            da.two_directional, db.two_directional,
                            "{label} MappedZero.two_directional"
                        );
                    }
                }
                (
                    PreScanned::UnderMapped {
                        dropped: da,
                        presence: pa,
                    },
                    PreScanned::UnderMapped {
                        dropped: db,
                        presence: pb,
                    },
                ) => {
                    assert_eq!(da.either, db.either, "{label} UnderMapped.either");
                    assert_eq!(
                        da.incoherent, db.incoherent,
                        "{label} UnderMapped.incoherent"
                    );
                    assert_eq!(pa, pb, "{label} UnderMapped.presence");
                }
                (
                    PreScanned::LargePresence {
                        dropped: da,
                        mapped: ma,
                        presence: pa,
                    },
                    PreScanned::LargePresence {
                        dropped: db,
                        mapped: mb,
                        presence: pb,
                    },
                ) => {
                    assert_eq!(ma, mb, "{label} LargePresence.mapped");
                    assert_eq!(da.either, db.either, "{label} LargePresence.either");
                    assert_eq!(
                        da.incoherent, db.incoherent,
                        "{label} LargePresence.incoherent"
                    );
                    if exceeds(da.either) {
                        assert_eq!(
                            da.two_directional, db.two_directional,
                            "{label} LargePresence.two_directional"
                        );
                    }
                    assert_eq!(pa, pb, "{label} LargePresence.presence");
                }
                (PreScanned::Unresolved(a), PreScanned::Unresolved(b)) => {
                    assert_eq!(a, b, "{label} Unresolved");
                }
                _ => panic!("{label}: PreScanned variant mismatch: lhs={lhs:?}, rhs={rhs:?}"),
            };

        // Case 0: Dense stripes strictly below 160 cd/m^2 -> busts sampled on BOTH crit_a & crit_b,
        // `rm_q_pair_identical()` is true, `any_row_plateau` conservatively true -> exercises #6A clone!
        let mut p_identical = vec![0_u32; width * height];
        for y in 0..height {
            for x in 0..width {
                // Soft wave (not flat plateau) with 6-pixel period so `LargePresence` without plateau.
                let phase = x % 6;
                let lum = match phase {
                    0 => cd(10) + u32::try_from(y % 5).unwrap() * 100,
                    1 => cd(45),
                    2 => cd(90),
                    3 => cd(130) + u32::try_from(y % 7).unwrap() * 100,
                    4 => cd(85),
                    _ => cd(40),
                };
                p_identical[y * width + x] = lum;
            }
        }

        // Case 1: Dense bright stripes (175..235 cd/m^2) -> busts crit_a, empty for crit_b (must NOT clone!).
        let mut p_diverge = vec![0_u32; width * height];
        for y in 0..height {
            for x in 0..width {
                let phase = x % 6;
                p_diverge[y * width + x] = match phase {
                    0 => cd(175),
                    1 => cd(195),
                    2 => cd(220),
                    3 => cd(235),
                    4 => cd(215),
                    _ => cd(190),
                };
            }
        }

        // Case 2: Dense flat 2D plateau stripes (< 160 cd/m^2) -> `Unresolved` on BOTH!
        let mut p_plateau = vec![0_u32; width * height];
        for y in 0..height {
            for x in 0..width {
                p_plateau[y * width + x] = if (x / 2).is_multiple_of(2) ^ (y / 2).is_multiple_of(2)
                {
                    cd(120)
                } else {
                    cd(20)
                };
            }
        }

        let mut scratch_pair = PreScanScratch::default();
        let mut scratch_a = PreScanScratch::default();
        let mut scratch_b = PreScanScratch::default();

        for (label, plane) in [
            ("busted_identical", &p_identical),
            ("busted_diverge", &p_diverge),
            ("busted_plateau", &p_plateau),
        ] {
            let (block_ranges, range) = build_block_ranges(plane);
            let bp = crate::pattern::BoundPlane::Exact(std::sync::Arc::new(plane.clone()));
            let (pair_a, pair_b, _, _) = pre_scan_bound_pair(
                &bp,
                width,
                crit_a,
                crit_b,
                cutoff,
                &band,
                5,
                true,
                true,
                &block_ranges,
                range,
                false,
                true,
                false,
                None,
                &bands,
                &mut scratch_pair,
                false,
                &exceeds,
            );
            let (ref_a, _) = pre_scan_bound_single(
                &bp,
                width,
                crit_a,
                &band,
                5,
                true,
                &block_ranges,
                range,
                false,
                false,
                false,
                None,
                &bands,
                &mut scratch_a,
                &exceeds,
            );
            let (ref_b, _) = pre_scan_bound_single(
                &bp,
                width,
                crit_b,
                &band,
                5,
                true,
                &block_ranges,
                range,
                false,
                false,
                false,
                None,
                &bands,
                &mut scratch_b,
                &exceeds,
            );
            assert_prescanned_eq(&pair_a, &ref_a, &format!("{label} stage_a"));
            assert_prescanned_eq(&pair_b, &ref_b, &format!("{label} stage_b"));
            if label == "busted_identical" {
                let bl = scratch_pair
                    .bound_lines
                    .as_mut()
                    .expect("bound_lines populated");
                assert!(
                    bl.rm_q_pair_identical(),
                    "busted_identical must keep rm_q_pair_identical() == true after stage_a finish"
                );
                // Even if `valid_plane_ptr` is cleared (e.g. `compact_planes` Stage 1 end),
                // `pair_identical_valid` keeps `rm_q_pair_identical()` true for the current frame.
                bl.rm_q_mut().valid_plane_ptr = 0;
                assert!(
                    bl.rm_q_pair_identical(),
                    "rm_q_pair_identical() must stay true when only valid_plane_ptr is cleared"
                );
                bl.invalidate_rm_q();
                assert!(
                    !bl.rm_q_pair_identical(),
                    "invalidate_rm_q() must clear pair_identical_valid"
                );
            } else if label == "busted_diverge" {
                let bl = scratch_pair
                    .bound_lines
                    .as_ref()
                    .expect("bound_lines populated");
                assert!(
                    !bl.rm_q_pair_identical(),
                    "busted_diverge must NOT report rm_q_pair_identical()"
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies rm_q_pair_effective_identical soundness across 2-edge bright and 4-edge weak bright cases"
    )]
    fn rm_q_pair_effective_identical_clones_2edge_bright_and_rejects_4edge_weak_bright() {
        use crate::bands::BAND_ROWS;
        use crate::pattern::{Band, scan_q::PlaneView};
        use crate::rule_set::CriticalDifference;
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 160;
        let height: usize = 96;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let bands = Bands::new(width);
        let cd = |v: u32| v * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let cutoff = cd(160);
        let crit_a = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let crit_b = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let build_block_ranges = |plane: &[u32]| {
            let mut ranges = vec![(u32::MAX, 0_u32); block_cols * block_rows];
            let mut lo = u32::MAX;
            let mut hi = 0_u32;
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    lo = lo.min(v);
                    hi = hi.max(v);
                    let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                    ranges[b].0 = ranges[b].0.min(v);
                    ranges[b].1 = ranges[b].1.max(v);
                }
            }
            (ranges, (lo, hi))
        };

        // Base frame: dark-range stripes (10..130 cd/m^2, < 160) in bottom-left `(y >= 48, x < 48)`
        // (where `x + y <= 142` and `x - y <= -1`) so Stage A & Stage B share identical strong
        // stripes there, and flat 180 cd/m^2 everywhere else.
        let mut base = vec![cd(180); width * height];
        for y in 48..height {
            for x in 0..48 {
                let phase = x % 6;
                base[y * width + x] = match phase {
                    0 => cd(10) + u32::try_from(y % 5).unwrap() * 100,
                    1 => cd(45),
                    2 => cd(90),
                    3 => cd(130) + u32::try_from(y % 7).unwrap() * 100,
                    4 => cd(85),
                    _ => cd(40),
                };
            }
        }

        // Case 1: Single bright step (180 -> 220 cd/m^2) in top-right corner triangle
        // `(y < 16, x >= 144 + y)` (where `x + y >= 144 > 142` and `x - y >= 144 > -1`, disjoint
        // from bottom-left on all 4 directions, and parallel to DR so DR has 0 crossings and
        // rows/cols/DL each have at most 1 interior crossing -> `<= 3` total edges < 4):
        // `rm_q_pair_identical()` is FALSE, `rm_q_pair_effective_identical(4)` is TRUE!
        let mut p_2edge = base.clone();
        for y in 0..16 {
            for x in (144 + y)..width {
                p_2edge[y * width + x] = cd(220);
            }
        }

        // Case 2: Bright 4-edge weak chain (`>= 2` interior crossings, `>= 4` total edges!)
        // in top-right corner `(y < 16, x >= 144)` (180 <-> 225): CANNOT form a 5-pair strong
        // chain (`10` edges), CAN form a 2-pair weak chain (`4` edges) ->
        // `rm_q_pair_effective_identical(4)` MUST be FALSE, while
        // `rm_q_pair_effective_identical(10)` (when `!checkerboards_exempt`) MUST be TRUE!
        let mut p_4edge_weak = base.clone();
        for y in 0..16 {
            for x in 144..width {
                p_4edge_weak[y * width + x] = if ((x - 144) / 4) % 2 == 0 {
                    cd(225)
                } else {
                    cd(180)
                };
            }
        }

        // Direct `pre_scan_rm_q_pair` predicate checks.
        for (label, plane, expect_eff4, expect_eff10) in [
            ("bright_2edge", &p_2edge, true, true),
            ("bright_4edge_weak", &p_4edge_weak, false, true),
        ] {
            let (block_ranges, range) = build_block_ranges(plane);
            let mut lines = scan::BoundLines::new(width, height);
            let ok = scan::pre_scan_rm_q_pair(
                PlaneView::exact(plane),
                width,
                crit_a,
                crit_b,
                5,
                true,
                &block_ranges,
                &mut lines,
            );
            assert!(ok, "{label}: pre_scan_rm_q_pair must succeed");
            assert!(
                !lines.rm_q_pair_identical(),
                "{label}: raw rm_q_pair_identical() must be false because bright line diverged"
            );
            assert_eq!(
                lines.rm_q_pair_effective_identical(2 * scan::LEAST_PAIRS),
                expect_eff4,
                "{label}: rm_q_pair_effective_identical(4)"
            );
            assert_eq!(
                lines.rm_q_pair_effective_identical(10),
                expect_eff10,
                "{label}: rm_q_pair_effective_identical(10)"
            );

            // Differential bit-exact check against independent single-stage scans in BOTH
            // direct-compact (`prefer_direct_compact = true`) and covered-union (`false`) modes,
            // and for BOTH `checkerboards_exempt = true` and `false`.
            let bp = crate::pattern::BoundPlane::Exact(std::sync::Arc::new(plane.clone()));
            let exceeds = |count: u64| count > 100;
            for prefer_direct in [true, false] {
                for chk in [true, false] {
                    let mut sc_pair = PreScanScratch::default();
                    let mut sc_a = PreScanScratch::default();
                    let mut sc_b = PreScanScratch::default();
                    let (pair_a, pair_b, _, _) = pre_scan_bound_pair(
                        &bp,
                        width,
                        crit_a,
                        crit_b,
                        cutoff,
                        &band,
                        5,
                        chk,
                        chk,
                        &block_ranges,
                        range,
                        false,
                        false,
                        prefer_direct,
                        None,
                        &bands,
                        &mut sc_pair,
                        false,
                        &exceeds,
                    );
                    let (ref_a, _) = pre_scan_bound_single(
                        &bp,
                        width,
                        crit_a,
                        &band,
                        5,
                        chk,
                        &block_ranges,
                        range,
                        false,
                        false,
                        false,
                        None,
                        &bands,
                        &mut sc_a,
                        &exceeds,
                    );
                    let (ref_b, _) = pre_scan_bound_single(
                        &bp,
                        width,
                        crit_b,
                        &band,
                        5,
                        chk,
                        &block_ranges,
                        range,
                        false,
                        false,
                        false,
                        None,
                        &bands,
                        &mut sc_b,
                        &exceeds,
                    );
                    assert_eq!(
                        format!("{pair_a:?}"),
                        format!("{ref_a:?}"),
                        "{label} direct={prefer_direct} chk={chk} stage_a"
                    );
                    assert_eq!(
                        format!("{pair_b:?}"),
                        format!("{ref_b:?}"),
                        "{label} direct={prefer_direct} chk={chk} stage_b"
                    );
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test covering coherent, incoherent, checkerboard, edge-tile, and combined frames"
    )]
    fn mature_pixels_presence_mode_and_block_ranges_match_unpruned_bit_exact() {
        use crate::bands::Bands;
        use crate::pattern::detector::DetectorKey;
        use crate::pattern::still::GreyCodes;
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::CriticalDifference;
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 640;
        let height: usize = 360;
        let band = crate::pattern::Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let tiles = Tiles::new(band.tile, width, height);
        let side = band.tile as usize;
        // Pick an integer half-period >= 4 strictly inside `[band.finest, band.coarsest]` so
        // 2D checkerboards also satisfy row/col coherence (3/4 = 75% >= 70% COHERENCE_SHARE)
        // and test two-directional exemption directly.
        let half_p = usize::try_from(band.finest.div_ceil(2 * crate::pattern::band::PERIOD_UNITS))
            .unwrap()
            .max(4);
        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let lo = cd(10);
        let hi = cd(120);
        let critical = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let least_pairs = 5_u8;

        let build_block_ranges = |plane: &[u32]| -> Arc<Vec<(u32, u32)>> {
            let bc = width.div_ceil(16);
            let br = height.div_ceil(16);
            let mut ranges = vec![(u32::MAX, 0_u32); br * bc];
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    let slot = &mut ranges[(y / 16) * bc + (x / 16)];
                    slot.0 = slot.0.min(v);
                    slot.1 = slot.1.max(v);
                }
            }
            Arc::new(ranges)
        };

        // 1. Coherent stripes inside `[side..5*side] x [side..7*side]`.
        let mut p_coherent = vec![lo; width * height];
        for y in side..(5 * side).min(height) {
            for x in side..(7 * side).min(width) {
                if (x / half_p) % 2 == 0 {
                    p_coherent[y * width + x] = hi;
                }
            }
        }

        // 2. Isolated incoherent fine tiles (one horizontal stripe row per tile so row-to-row
        //    agreement is 0, while columns/diagonals have only 1 pulse < least_pairs -> fine > 0
        //    and coherent == false -> mapped == 0).
        let mut p_incoherent = vec![lo; width * height];
        for tile_r in 1..5 {
            let y = tile_r * side + side / 2;
            if y < height {
                for x in side..(7 * side).min(width) {
                    if (x / half_p) % 2 == 0 {
                        p_incoherent[y * width + x] = hi;
                    }
                }
            }
        }

        // 3. 2D checkerboard (coherent on strong stripes, two-directional when checkerboards_exempt).
        //    Square size 7 at 640x360 matches the 20-px HD checkerboard (~86% adjacent agreement).
        let chk_sq = half_p.max(7);
        let mut p_checker = vec![lo; width * height];
        for y in side..(15 * side).min(height) {
            for x in side..(15 * side).min(width) {
                if ((x / chk_sq) + (y / chk_sq)) % 2 == 0 {
                    p_checker[y * width + x] = hi;
                }
            }
        }

        // 4. Edge-tile frame: coherent horizontal stripes across `x in [side..7*side]` on rows
        //    `[side..3*side]` (Pattern tiles), plus a single continuing stripe row at `y = 3*side`
        //    in the adjacent tile row `[3*side..4*side]` (incoherent alone with agreeing == 0, yet
        //    becomes `TileRole::Edge` next to the coherent Pattern tiles right above it!).
        let mut p_edge = vec![lo; width * height];
        for y in side..(3 * side).min(height) {
            for x in side..(7 * side).min(width) {
                if (x / half_p) % 2 == 0 {
                    p_edge[y * width + x] = hi;
                }
            }
        }
        let edge_y = 3 * side;
        if edge_y < height {
            for x in side..(7 * side).min(width) {
                if (x / half_p) % 2 == 0 {
                    p_edge[edge_y * width + x] = hi;
                }
            }
        }

        // 5. Combined frame with edge-tile pattern (top-left), checkerboard (top-right),
        //    incoherent fine noise (bottom-left), and flat zero-contrast area (bottom-right).
        let mut p_combined = vec![lo; width * height];
        let half_h = height / 2;
        let half_w = width / 2;
        for y in 0..height {
            for x in 0..width {
                let v = if y < half_h && x < half_w {
                    p_edge[y * width + x]
                } else if y < half_h && x >= half_w {
                    p_checker[y * width + (x - half_w)]
                } else if y >= half_h && x < half_w {
                    p_incoherent[(y - half_h) * width + x]
                } else {
                    lo
                };
                p_combined[y * width + x] = v;
            }
        }

        let mut checker_mapped = [0_u64; 2];
        for chk in [true, false] {
            let rule = MapRule {
                strong_pairs: least_pairs,
                finest: band.finest,
                checkerboards_exempt: chk,
                dot_pitch: None,
            };
            for (label, plane) in [
                ("coherent", &p_coherent),
                ("incoherent", &p_incoherent),
                ("checkerboard", &p_checker),
                ("edge_tile", &p_edge),
                ("combined", &p_combined),
            ] {
                let blocks = build_block_ranges(plane);
                let view = PlaneView::exact(plane);

                // New path: `compact_planes_presence_view` with `Some(blocks.as_slice())`.
                let mut sc_new = PreScanScratch::default();
                let lines_new = sc_new
                    .bound_lines
                    .get_or_insert_with(|| scan::BoundLines::new(width, height));
                let cache_new = &mut sc_new.edge_cache[0];
                cache_new.reset(lines_new);
                lines_new.invalidate_rm_q();
                let any_new = scan::compact_planes_presence_view(
                    &mut sc_new.compact,
                    width,
                    view,
                    critical,
                    &band,
                    cache_new,
                    lines_new,
                    least_pairs,
                    chk,
                    Some(blocks.as_slice()),
                    Some(&mut sc_new.fine_mask),
                );
                let (mapped_new, pres_new) = if any_new {
                    let mut prior = None;
                    let (_, m, p) = frame_map::compact_presence(
                        &sc_new.compact,
                        tiles,
                        width,
                        rule,
                        &mut prior,
                        &[],
                        Some(sc_new.fine_mask.as_slice()),
                        false,
                    );
                    if m == 0 { (0, Vec::new()) } else { (m, p) }
                } else {
                    (0_u64, Vec::new())
                };

                // Prior path: `compact_planes(..., block_ranges: None, prune_weak_if_not_exceeds: Some(&|_| false))`.
                let mut sc_old = PreScanScratch::default();
                let lines_old = sc_old
                    .bound_lines
                    .get_or_insert_with(|| scan::BoundLines::new(width, height));
                let cache_old = &mut sc_old.edge_cache[0];
                cache_old.reset(lines_old);
                lines_old.invalidate_rm_q();
                let any_old = scan::compact_planes(
                    &mut sc_old.compact,
                    width,
                    view,
                    critical,
                    &band,
                    cache_old,
                    lines_old,
                    least_pairs,
                    chk,
                    None,
                    None,
                    None,
                    Some(&mut sc_old.fine_mask),
                    false,
                    Some(&|_| false),
                );
                let (mapped_old, pres_old) = if any_old {
                    let mut prior = None;
                    let (_, m, p) = frame_map::compact_presence(
                        &sc_old.compact,
                        tiles,
                        width,
                        rule,
                        &mut prior,
                        &[],
                        Some(sc_old.fine_mask.as_slice()),
                        false,
                    );
                    if m == 0 { (0, Vec::new()) } else { (m, p) }
                } else {
                    (0_u64, Vec::new())
                };

                assert_eq!(
                    mapped_new, mapped_old,
                    "{label} chk={chk}: mapped count mismatch"
                );
                assert_eq!(
                    pres_new, pres_old,
                    "{label} chk={chk}: presence bitmask mismatch"
                );
                match label {
                    "coherent" | "edge_tile" | "combined" => {
                        assert!(
                            mapped_old > 0,
                            "{label} chk={chk}: fixture must have mapped > 0"
                        );
                    }
                    "incoherent" => {
                        assert_eq!(mapped_old, 0, "incoherent fixture must have mapped == 0");
                    }
                    "checkerboard" => {
                        checker_mapped[usize::from(chk)] = mapped_old;
                    }
                    _ => unreachable!(),
                }

                // Specifically verify the edge-tile frame actually exercises an Edge tile
                // that WitnessOnly would have dropped!
                if label == "edge_tile" {
                    let mut sc_wit = PreScanScratch::default();
                    let lines_wit = sc_wit
                        .bound_lines
                        .get_or_insert_with(|| scan::BoundLines::new(width, height));
                    let cache_wit = &mut sc_wit.edge_cache[0];
                    cache_wit.reset(lines_wit);
                    lines_wit.invalidate_rm_q();
                    let any_wit = scan::compact_planes_witness_view(
                        &mut sc_wit.compact,
                        width,
                        view,
                        critical,
                        &band,
                        cache_wit,
                        lines_wit,
                        least_pairs,
                        chk,
                        Some(blocks.as_slice()),
                        Some(&mut sc_wit.fine_mask),
                    );
                    assert!(any_wit);
                    let mut prior_wit = None;
                    let (_, mapped_wit, _) = frame_map::compact_presence(
                        &sc_wit.compact,
                        tiles,
                        width,
                        rule,
                        &mut prior_wit,
                        &[],
                        Some(sc_wit.fine_mask.as_slice()),
                        false,
                    );
                    assert!(
                        mapped_new > mapped_wit,
                        "edge_tile fixture must contain Edge pixels preserved by PresenceOnly (mapped_new={mapped_new}, mapped_wit={mapped_wit})"
                    );
                }
            }
        }

        assert!(
            checker_mapped[1] < checker_mapped[0],
            "checkerboard must drop interior tiles when chk=true (chk_true={}, chk_false={})",
            checker_mapped[1],
            checker_mapped[0]
        );

        // End-to-end `mature_pixels` test with `RecentData::Luminance(plane, Some(blocks))` vs `None`.
        let key = DetectorKey {
            photometry: 0,
            critical_difference: critical,
            least_pairs,
            checkerboards_exempt: true,
            time_on_screen: Interval::fraction(1, 10),
        };
        let bands = Bands::new(width);
        let mut timeline = Timeline::new(TimeBase::new(1, 30).unwrap());
        let frames_lum: [&Vec<u32>; 5] =
            [&p_checker, &p_combined, &p_incoherent, &p_edge, &p_combined];
        for i in 0..frames_lum.len() {
            timeline.push(i64::try_from(i).unwrap());
        }
        let end = timeline.end_of_newest();
        let grey = GreyCodes::new((0_u32..256).map(cd).collect());
        let run_mature = |with_blocks: bool| -> Option<u64> {
            let mut det = PatternDetector::new(key, band, width, width * height, grey.clone());
            let mut staging = Staging::default();
            let mut scratch_pool = Vec::new();
            let mut recycled = Vec::new();
            for (idx, plane) in frames_lum.iter().enumerate() {
                let bp = BoundPlane::Exact(Arc::new((*plane).clone()));
                let blk = with_blocks.then(|| build_block_ranges(plane));
                det.recent.push(
                    u32::try_from(idx + 1).unwrap(),
                    RecentData::Luminance(bp, blk),
                    &mut recycled,
                );
            }
            let _ = det.scan_map(
                &p_combined,
                false,
                &bands,
                &mut staging.chains,
                &mut staging.samples,
                &mut staging.dot_rows,
            );
            det.mature_pixels(
                5,
                &timeline,
                end,
                &bands,
                None,
                &mut staging,
                &mut scratch_pool,
                &mut recycled,
                &|_| false,
            )
        };
        let mature_with_blocks = run_mature(true);
        let mature_without_blocks = run_mature(false);
        assert_eq!(mature_with_blocks, mature_without_blocks);
        assert!(
            mature_with_blocks.unwrap_or(0) > 0,
            "combined sequence must produce nonzero mature pixels"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies Wave 208 pair_clone parity and OverMapped map_pool recycling"
    )]
    fn wave208_pair_clone_on_full_and_sampled_matches_single_and_recycles_overmapped_map() {
        use crate::bands::BAND_ROWS;
        use crate::pattern::{Band, MapBufferPool, scan_q::BoundPlane};
        use crate::rule_set::CriticalDifference;
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 160;
        let height: usize = 96;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let bands = Bands::new(width);
        let cd = |v: u32| v * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let cutoff = cd(160);
        let crit_a = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_b = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let build_blocks = |plane: &[u32]| -> Vec<(u32, u32)> {
            let mut out = vec![(u32::MAX, 0_u32); block_cols * block_rows];
            for r in 0..height {
                for c in 0..width {
                    let v = plane[r * width + c];
                    let b = &mut out[(r / BAND_ROWS) * block_cols + (c / BAND_ROWS)];
                    b.0 = b.0.min(v);
                    b.1 = b.1.max(v);
                }
            }
            out
        };

        // Stripe region with darker=50 cd/m2, brighter=190 cd/m2 (so range.1 >= 180 defeats
        // peer_reuse_min, while every stripe edge has darker < 160 so pair_identical == true,
        // and a flat row creates any_row_plateau == true).
        let mut plane = vec![cd(100); width * height];
        for r in 0..64 {
            for c in 0..width {
                plane[r * width + c] = if (c / 4) % 2 == 0 { cd(50) } else { cd(190) };
            }
        }
        let blocks = build_blocks(&plane);
        let range = (*plane.iter().min().unwrap(), *plane.iter().max().unwrap());
        let bp = BoundPlane::Exact(Arc::new(plane));
        let exceeds = |count: u64| count > 256;
        for allow_sampled in [false, true] {
            let mut sc_pair = PreScanScratch::default();
            let (res_a, res_b, _, _) = pre_scan_bound_pair(
                &bp,
                width,
                crit_a,
                crit_b,
                cutoff,
                &band,
                5,
                false,
                false,
                &blocks,
                range,
                false,
                allow_sampled,
                false,
                None,
                &bands,
                &mut sc_pair,
                false,
                &exceeds,
            );
            let mut sc_a = PreScanScratch::default();
            let (expected_a, _) = pre_scan_bound_single(
                &bp,
                width,
                crit_a,
                &band,
                5,
                false,
                &blocks,
                range,
                false,
                allow_sampled,
                false,
                None,
                &bands,
                &mut sc_a,
                &exceeds,
            );
            let mut sc_b = PreScanScratch::default();
            let (expected_b, _) = pre_scan_bound_single(
                &bp,
                width,
                crit_b,
                &band,
                5,
                false,
                &blocks,
                range,
                false,
                allow_sampled,
                false,
                None,
                &bands,
                &mut sc_b,
                &exceeds,
            );
            assert_eq!(res_a.known_mapped(), expected_a.known_mapped());
            assert_eq!(res_b.known_mapped(), expected_b.known_mapped());
            assert_eq!(
                core::mem::discriminant(&res_b),
                core::mem::discriminant(&expected_b),
                "allow_sampled={allow_sampled}: res_b={res_b:?} vs expected_b={expected_b:?}"
            );
        }

        // Verify OverMapped recycles replaced self.map into scratch_map and then MapBufferPool.
        let key = crate::pattern::DetectorKey {
            photometry: 0,
            critical_difference: crit_a,
            least_pairs: 5,
            checkerboards_exempt: false,
            time_on_screen: Interval::fraction(1, 30),
        };
        let grey = crate::pattern::GreyCodes::new((0_u32..256).map(cd).collect());
        let mut det = PatternDetector::new(key, band, width, width * height, grey);
        let pool = Arc::new(MapBufferPool::default());
        det.set_bound_map_pool(Arc::clone(&pool));
        let mut timeline = Timeline::new(TimeBase::new(1, 30).unwrap());
        timeline.push(0);
        timeline.push(1);
        let mut staging = Staging::default();
        let mut scratch_pool = Vec::new();
        let mut recycled = Vec::new();
        let blocks_arc = Arc::new(blocks);
        for num in [1_u32, 2_u32] {
            let om = PreScanned::OverMapped {
                dropped: Dropped::default(),
                mapped: 1000,
                map: vec![MapPixel::default(); width * height],
                roles: vec![TileRole::default(); det.tiles.count()],
                active_rows: vec![0; height.div_ceil(64)],
                active_cols: vec![0; width.div_ceil(64)],
                needs_cross_check: false,
            };
            let _ = det.apply_prescanned_bound(
                num,
                &timeline,
                Some(i128::from(num) + 1),
                &bp,
                &blocks_arc,
                om,
                None,
                &bands,
                None,
                &mut staging,
                &mut scratch_pool,
                &mut recycled,
                &exceeds,
            );
        }
        assert!(det.recent.1.scratch_map.capacity() >= width * height);
        let (reused, _) = pool.take_full(width * height);
        assert_eq!(reused.len(), width * height);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies tightened rm_q_pair_compact_identical pair_clone across !any_fine_a, disjoint weak tiles, intersecting weak tile rejection, and untrusted valid_least"
    )]
    fn wave231c_probed_clean_pair_clone_and_weak_tile_intersection() {
        use crate::bands::BAND_ROWS;
        use crate::pattern::{Band, scan_q::PlaneView};
        use crate::rule_set::CriticalDifference;
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 320;
        let height: usize = 192;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let tile_side = usize::try_from(band.tile).unwrap();
        let bands = Bands::new(width);
        let cd = |v: u32| v * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let cutoff = cd(160);
        let crit_a = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let crit_b = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let build_block_ranges = |plane: &[u32]| {
            let mut ranges = vec![(u32::MAX, 0_u32); block_cols * block_rows];
            let mut lo = u32::MAX;
            let mut hi = 0_u32;
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    lo = lo.min(v);
                    hi = hi.max(v);
                    let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                    ranges[b].0 = ranges[b].0.min(v);
                    ranges[b].1 = ranges[b].1.max(v);
                }
            }
            (ranges, (lo, hi))
        };

        let short_irreg: &[usize] = &[2, 2, 8, 8, 2, 2, 9, 9, 2, 2, 8, 8, 2, 2];
        let mut band_nofine = band;
        band_nofine.finest = 6 * 256;

        // Case 1 (`!any_fine_a`): ultra-fine (period = 2px < `band_nofine.finest = 6px`) dark
        // stripes in bottom-left `(y in 112..160, x in 0..80)` (`x + y <= 239`, `x - y <= -32`)
        // so Stage 0 `compact_planes` finds `!any_fine_a` (`MappedZero`), PLUS bright irregular
        // `>= 12`-edge lines (`180 <-> 230`) in top-right `(y in 0..16, x in 248..320)`
        // (`x + y >= 248 > 239`, disjoint on all 4 directions!) that get probed clean
        // (`wide_probed == 1`).
        let mut p_no_fine = vec![cd(180); width * height];
        for y in 112..160 {
            for x in 0..80 {
                p_no_fine[y * width + x] = if x % 2 == 0 { cd(20) } else { cd(130) };
            }
        }
        for y in 0..16 {
            let mut x = 248_usize;
            for (idx, &w) in short_irreg.iter().enumerate() {
                let val = if idx % 2 == 0 {
                    cd(230) + u32::try_from(y).unwrap() * 100
                } else {
                    cd(180)
                };
                for dx in 0..w {
                    if x + dx < width {
                        p_no_fine[y * width + x + dx] = val;
                    }
                }
                x += w;
            }
        }

        // Case 2 (`any_fine_a`, disjoint from weak tiles): dark fine stripes in bottom-left
        // `(y in 112..160, x in 0..80)` (`any_fine_a == true`, `x + y <= 239`), PLUS bright
        // irregular `>= 12`-edge texture (`wide_probed == 1`, alternating `4` and `16` periods)
        // in top-right `(y in 0..16, x in 248..320)` (`x + y >= 248 > 239`, disjoint on all 4
        // directions!).
        let mut p_disjoint = vec![cd(180); width * height];
        for y in 112..160 {
            for x in 0..80 {
                p_disjoint[y * width + x] = match x % 8 {
                    0 => cd(10) + u32::try_from(y % 5).unwrap() * 100,
                    1 => cd(40),
                    2 => cd(80),
                    3 => cd(110),
                    4 => cd(135) + u32::try_from(y % 7).unwrap() * 100,
                    5 => cd(105),
                    6 => cd(65),
                    _ => cd(35),
                };
            }
        }
        for y in 0..16 {
            let mut x = 248_usize;
            for (idx, &w) in short_irreg.iter().enumerate() {
                let val = if idx % 2 == 0 {
                    cd(230) + u32::try_from(y).unwrap() * 100
                } else {
                    cd(180)
                };
                for dx in 0..w {
                    if x + dx < width {
                        p_disjoint[y * width + x + dx] = val;
                    }
                }
                x += w;
            }
        }

        // Case 3 (NEGATIVE TEST — differing bright weak line DOES intersect a coherent fine tile!):
        // Dark horizontal strong fine stripes along Rows in `(y in 112..160, x in 0..80)` (same
        // as `p_disjoint`, so `Columns` `x in 0..80` are constant across `y in 112..160` and have
        // zero strong runs), PLUS a 3-pair bright-only vertical weak stripe patch (`180 <-> 230`,
        // 6 edges < 10 along `Columns`) in `(y in 0..24, x in 0..80)` (disjoint on DR/DL since
        // `x - y >= -23 > -32` and `x + y <= 103 < 112`, while `Columns` `x in 0..80` intersect
        // the coherent fine tiles in `(y in 112..160, x in 0..80)`!):
        // - `rm_q_pair_compact_identical(chk=true)` MUST be `false` (differing column hits weak mask!),
        // - `rm_q_pair_compact_identical(chk=false)` MUST be `true` (zero strong runs on differing cols!).
        let mut p_intersect_weak = vec![cd(180); width * height];
        for y in 112..160 {
            for x in 0..80 {
                p_intersect_weak[y * width + x] = match x % 8 {
                    0 => cd(10),
                    1 => cd(40),
                    2 => cd(80),
                    3 => cd(110),
                    4 => cd(135),
                    5 => cd(105),
                    6 => cd(65),
                    _ => cd(35),
                };
            }
        }
        for y in 0..24 {
            let val = if (y / 4) % 2 == 0 { cd(230) } else { cd(180) };
            for x in 0..80 {
                p_intersect_weak[y * width + x] = val;
            }
        }

        // Case 4 (ADVERSARIAL CHECKERBOARD TEST): dark vertical strong fine stripes in
        // `(y in 112..160, x in 0..80)` with bright `180 <-> 230` horizontal weak ripples overlaid
        // inside the same fine tiles so `crit_a` and `crit_b` actually diverge on tile roles:
        // `rm_q_pair_compact_identical(chk=true)` MUST be `false` and end-to-end pair must match
        // independent single scans bit-for-bit!
        let mut p_checkerboard_diff = vec![cd(180); width * height];
        for y in 112..160 {
            for x in 0..80 {
                let v = match y % 8 {
                    0 => cd(10),
                    1 => cd(45),
                    2 => cd(90),
                    3 => cd(130),
                    4 => cd(125),
                    5 => cd(85),
                    6 => cd(40),
                    _ => cd(15),
                };
                p_checkerboard_diff[y * width + x] = if (y % 8 == 3 || y % 8 == 4) && x < 24 {
                    if (x / 4) % 2 == 0 { cd(180) } else { cd(230) }
                } else {
                    v
                };
            }
        }

        let exceeds = |count: u64| count > 200;

        // Direct predicate assertions on Case 1 (`!any_fine_a`), Case 2 (disjoint), Case 3 (intersect),
        // Case 4 (adversarial checkerboard diff), AND untrusted `valid_least == 0`.
        for (
            label,
            plane,
            case_band,
            expect_any_fine,
            expect_compact_chk_true,
            expect_compact_chk_false,
        ) in [
            (
                "no_fine_probed_clean",
                &p_no_fine,
                band_nofine,
                false,
                true,
                true,
            ),
            ("disjoint_probed_clean", &p_disjoint, band, true, true, true),
            (
                "intersect_weak_tile",
                &p_intersect_weak,
                band,
                true,
                false,
                true,
            ),
            (
                "checkerboard_diff",
                &p_checkerboard_diff,
                band,
                true,
                false,
                false,
            ),
        ] {
            let (block_ranges, range) = build_block_ranges(plane);
            let mut bl = Some(scan::BoundLines::new(width, height));
            let mut marks = [Vec::new(), Vec::new()];
            let mut caches = [scan::EdgeCache::default(), scan::EdgeCache::default()];
            let view = PlaneView::exact(plane);
            let _ = scan::covered_union(
                view,
                width,
                [crit_a, crit_b],
                Some(cutoff),
                &case_band,
                5,
                Some(&block_ranges),
                false,
                false,
                None,
                &mut bl,
                &mut marks,
                &mut caches,
                &exceeds,
            );
            let lines = bl.as_mut().unwrap();
            let mut compact = scan::CompactPlanes::default();
            let mut fine_mask = Vec::new();
            let any_fine = scan::compact_planes(
                &mut compact,
                width,
                view,
                crit_a,
                &case_band,
                &caches[0],
                lines,
                5,
                true,
                None,
                Some(&block_ranges),
                None,
                Some(&mut fine_mask),
                false,
                Some(&exceeds),
            );
            assert_eq!(any_fine, expect_any_fine, "{label}: any_fine mismatch");
            assert!(
                !lines.rm_q_pair_effective_identical(2 * scan::LEAST_PAIRS),
                "{label}: strict rm_q_pair_effective_identical(4) must be false"
            );
            assert_eq!(
                lines.rm_q_pair_compact_identical(5, true, any_fine, tile_side, &fine_mask, false),
                expect_compact_chk_true,
                "{label}: rm_q_pair_compact_identical(chk=true)"
            );
            assert_eq!(
                lines.rm_q_pair_compact_identical(5, false, any_fine, tile_side, &fine_mask, false),
                expect_compact_chk_false,
                "{label}: rm_q_pair_compact_identical(chk=false)"
            );
            // Untrusted `valid_least == 0` must reject probed-clean `>= 10`-edge bright lines!
            if label == "no_fine_probed_clean" || label == "disjoint_probed_clean" {
                let saved_least = lines.rm_q_mut().valid_least;
                lines.rm_q_mut().valid_least = 0;
                assert!(
                    !lines.rm_q_pair_compact_identical(
                        5, true, any_fine, tile_side, &fine_mask, false
                    ),
                    "{label}: valid_least==0 must NOT trust wide_probed==1"
                );
                lines.rm_q_mut().valid_least = saved_least;
            }

            // End-to-end bit-exact differential verification against independent `pre_scan_bound_single`
            // for BOTH `chk = true` and `chk = false` and BOTH `allow_sampled = false` and `true`!
            let bp = crate::pattern::BoundPlane::Exact(std::sync::Arc::new(plane.clone()));
            for chk in [true, false] {
                for allow_sampled in [false, true] {
                    let mut sc_pair = PreScanScratch::default();
                    let mut sc_a = PreScanScratch::default();
                    let mut sc_b = PreScanScratch::default();
                    let (pair_a, pair_b, _, _) = pre_scan_bound_pair(
                        &bp,
                        width,
                        crit_a,
                        crit_b,
                        cutoff,
                        &case_band,
                        5,
                        chk,
                        chk,
                        &block_ranges,
                        range,
                        false,
                        allow_sampled,
                        false,
                        None,
                        &bands,
                        &mut sc_pair,
                        false,
                        &exceeds,
                    );
                    let (ref_a, _) = pre_scan_bound_single(
                        &bp,
                        width,
                        crit_a,
                        &case_band,
                        5,
                        chk,
                        &block_ranges,
                        range,
                        false,
                        allow_sampled,
                        false,
                        None,
                        &bands,
                        &mut sc_a,
                        &exceeds,
                    );
                    let (ref_b, _) = pre_scan_bound_single(
                        &bp,
                        width,
                        crit_b,
                        &case_band,
                        5,
                        chk,
                        &block_ranges,
                        range,
                        false,
                        allow_sampled,
                        false,
                        None,
                        &bands,
                        &mut sc_b,
                        &exceeds,
                    );
                    assert_eq!(
                        format!("{pair_a:?}"),
                        format!("{ref_a:?}"),
                        "{label} chk={chk} sampled={allow_sampled} stage_a"
                    );
                    assert_eq!(
                        format!("{pair_b:?}"),
                        format!("{ref_b:?}"),
                        "{label} chk={chk} sampled={allow_sampled} stage_b"
                    );
                }
            }
        }
    }

    /// Six wide pairs of upright bars right of an even area. Two level bands cross the light bars,
    /// and between them a thin line that only NHK/JBA compares. No column and no diagonal has six
    /// pairs, but their shorter runs decide which tiles are a checkerboard: some are for ITU-R and
    /// none for NHK/JBA.
    fn crossed_light_bars(width: usize, height: usize) -> Vec<u32> {
        let (left, bar) = (1136, 270);
        let mut picture = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let cd = if x < left {
                    60
                } else if (x - left) / bar % 2 == 1 {
                    100
                } else {
                    match y {
                        270..570 | 870..1170 => 130,
                        715..725 => 175,
                        _ => 200,
                    }
                };
                // Uneven, so that no row looks like a plateau.
                let more = u32::try_from((x * 7 + y * 13) % 97).expect("small");
                picture.push(cd * crate::photometry::LUMINANCE_UNITS_PER_CD_M2 + more);
            }
        }
        picture
    }

    /// The marked pixels of a result, when it holds them.
    fn marked(result: &PreScanned) -> Option<Vec<u32>> {
        match result {
            PreScanned::Empty | PreScanned::MappedZero(_) => Some(Vec::new()),
            PreScanned::UnderMapped { presence, .. }
            | PreScanned::LargePresence { presence, .. } => Some(presence.to_vec()),
            PreScanned::OverMapped { map, .. } => Some(pack_presence(map).to_vec()),
            PreScanned::UnderCovered { .. } | PreScanned::Unresolved(_) => None,
        }
    }

    /// The groups of lines that a scan of `after` may skip, as the analysis finds them from the
    /// scan of the frame `before`: those without a changed pixel and with a known count.
    fn unchanged_groups(
        before: &[u32],
        after: &[u32],
        width: usize,
        clean: &[scan::StageCleanGroups; 2],
    ) -> scan::GroupSkipMasks {
        let lines = scan::BoundLines::new(width, after.len() / width);
        let mut skip = scan::GroupSkipMasks {
            full: Default::default(),
            sampled: Default::default(),
            sampled_spx: vec![Default::default(), Default::default()],
            no_row_plateau: Vec::new(),
        };
        for direction in scan::DIRECTIONS {
            let d = direction.index();
            for (group, lines) in lines.all[d].chunks(crate::bands::BAND_ROWS).enumerate() {
                let same = lines.iter().all(|line| {
                    (0..line.length).all(|at| {
                        let pixel = line.pixel(direction, width, at);
                        before[pixel] == after[pixel]
                    })
                });
                let full = [0, 1].map(|stage| same && holds(&clean[stage].full[d], group));
                let known = [0, 1].map(|stage| {
                    if full[stage] || (same && holds(&clean[stage].sampled[d], group)) {
                        return Some(0);
                    }
                    let mut counts = clean[stage].sampled_spx.iter();
                    counts
                        .find(|&&(dir, at, _)| {
                            same && (usize::from(dir), usize::from(at)) == (d, group)
                        })
                        .map(|&(_, _, count)| count)
                });
                skip.full[d].push(full == [true; 2]);
                skip.sampled[d].push(known == [Some(0); 2]);
                for (stage, known) in known.into_iter().enumerate() {
                    skip.sampled_spx[stage][d].push(known);
                }
                if d == 0 {
                    let mut flat = clean
                        .iter()
                        .map(|clean| holds(&clean.no_row_plateau, group));
                    skip.no_row_plateau
                        .push(full == [true; 2] || (same && flat.all(|none| none)));
                }
            }
        }
        skip
    }

    fn holds(set: &scan::CleanBitset, group: usize) -> bool {
        set.as_words()[group / 64] >> (group % 64) & 1 == 1
    }

    /// The least and the greatest luminance of each block, and of the picture.
    fn block_ranges(picture: &[u32], width: usize) -> (Vec<(u32, u32)>, (u32, u32)) {
        let columns = width.div_ceil(16);
        let rows = (picture.len() / width).div_ceil(16);
        let mut blocks = vec![(u32::MAX, 0_u32); columns * rows];
        for (index, &value) in picture.iter().enumerate() {
            let block = &mut blocks[index / width / 16 * columns + index % width / 16];
            *block = (block.0.min(value), block.1.max(value));
        }
        let range = blocks.iter().fold((u32::MAX, 0), |all, one| {
            (all.0.min(one.0), all.1.max(one.1))
        });
        (blocks, range)
    }

    /// ITU-R BT.1702-3 and NHK/JBA on SDR video. Only NHK/JBA compares two bright stripes.
    fn itu_r_and_nhk_jba() -> [crate::rule_set::CriticalDifference; 2] {
        let itu_r = crate::rule_set::CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let nhk_jba = crate::rule_set::CriticalDifference {
            darker_state_below_cd_m2: None,
            ..itu_r
        };
        [itu_r, nhk_jba]
    }

    /// How [`Scans`] reads a picture: its width, the band of its size, and the area limit.
    struct Scans {
        width: usize,
        band: crate::pattern::Band,
        limit: u64,
        sampled: bool,
    }

    impl Scans {
        /// Scans of a frame of this size, with a quarter of its pixels as the area limit.
        fn new(width: u32, height: u32, sampled: bool) -> Self {
            let viewing_condition = crate::viewing_condition::ViewingCondition::Default;
            Self {
                width: usize::try_from(width).expect("small"),
                band: crate::pattern::Band::new(viewing_condition, width, height),
                limit: u64::from(width) * u64::from(height) / 4,
                sampled,
            }
        }

        fn alone(
            &self,
            picture: &[u32],
            critical: crate::rule_set::CriticalDifference,
        ) -> PreScanned {
            let (blocks, range) = block_ranges(picture, self.width);
            pre_scan_bound_single(
                &crate::pattern::BoundPlane::Exact(Arc::new(picture.to_vec())),
                self.width,
                critical,
                &self.band,
                6,
                true,
                &blocks,
                range,
                true,
                false,
                false,
                None,
                &crate::bands::Bands::new(self.width),
                &mut PreScanScratch::default(),
                &|count| count > self.limit,
            )
            .0
        }

        /// One scan for both, with the groups of lines that each finds clean.
        fn shared(
            &self,
            picture: &[u32],
            [first, second]: [crate::rule_set::CriticalDifference; 2],
            skip: Option<&scan::GroupSkipMasks>,
        ) -> ([PreScanned; 2], [scan::StageCleanGroups; 2]) {
            self.shared_with(
                picture,
                [first, second],
                skip,
                &mut PreScanScratch::default(),
            )
        }

        fn shared_with(
            &self,
            picture: &[u32],
            [first, second]: [crate::rule_set::CriticalDifference; 2],
            skip: Option<&scan::GroupSkipMasks>,
            scratch: &mut PreScanScratch,
        ) -> ([PreScanned; 2], [scan::StageCleanGroups; 2]) {
            let (blocks, range) = block_ranges(picture, self.width);
            let (first, second, first_clean, second_clean) = pre_scan_bound_pair(
                &crate::pattern::BoundPlane::Exact(Arc::new(picture.to_vec())),
                self.width,
                first,
                second,
                160 * crate::photometry::LUMINANCE_UNITS_PER_CD_M2,
                &self.band,
                6,
                true,
                true,
                &blocks,
                range,
                false,
                self.sampled,
                false,
                skip,
                &crate::bands::Bands::new(self.width),
                scratch,
                false,
                &|count| count > self.limit,
            );
            let clean = [first_clean, second_clean];
            (
                [first, second],
                clean.map(|clean| clean.expect("a scan with known groups")),
            )
        }

        /// One scan for both that leaves out what it knows from the frame `before`.
        fn shared_after(
            &self,
            before: &[u32],
            picture: &[u32],
            criticals: [crate::rule_set::CriticalDifference; 2],
        ) -> [PreScanned; 2] {
            let (_, clean) = self.shared(before, criticals, None);
            let skip = unchanged_groups(before, picture, self.width, &clean);
            self.shared(picture, criticals, Some(&skip)).0
        }
    }

    /// The scan says how far it got in reading fewer lines, once for each scan.
    #[test]
    fn a_shared_scan_says_which_lines_it_left_out_and_compared() {
        let (width, height) = (640, 360);
        let scans = Scans::new(640, 360, true);
        let picture = |more| bars_with_a_bright_edge((width, height), false, (48, 192, 300), more);
        let (before, after) = (picture(1), picture(0));
        let criticals = itu_r_and_nhk_jba();
        let mut scratch = PreScanScratch::default();

        let (_, clean) = scans.shared_with(&before, criticals, None, &mut scratch);
        assert_eq!(scratch.take_step(), scan::ScanStep::PartFirst);
        assert_eq!(scratch.take_step(), scan::ScanStep::EveryLine);

        let skip = unchanged_groups(&before, &after, width, &clean);
        let _ = scans.shared_with(&after, criticals, Some(&skip), &mut scratch);
        assert_eq!(scratch.take_step(), scan::ScanStep::Compared);

        let whole = Scans {
            sampled: false,
            ..scans
        };
        let _ = whole.shared_with(&after, criticals, Some(&skip), &mut scratch);
        assert_eq!(scratch.take_step(), scan::ScanStep::EveryLine);
    }

    /// The scan says once whether it read the other lines because part of them was too little.
    #[test]
    fn a_scan_says_whether_part_of_the_lines_was_too_little() {
        let picture = bars_with_a_bright_edge((640, 360), false, (48, 192, 300), 0);
        let mut scratch = PreScanScratch::default();
        let mut too_little = |sampled, limit| {
            let scans = Scans {
                limit,
                ..Scans::new(640, 360, sampled)
            };
            let _ = scans.shared_with(&picture, itu_r_and_nhk_jba(), None, &mut scratch);
            [(); 2].map(|()| scratch.take_part_was_too_little())
        };
        assert_eq!(too_little(true, 0), [true, false]);
        assert_eq!(too_little(true, 640 * 360), [false, false]);
        assert_eq!(too_little(false, 0), [false, false]);
    }

    /// Upright stripes in the upper two thirds, with a grey pixel at every other place of every other
    /// row. Some rows have stripes, and the tile tests drop them. A scan of a part of the lines reads
    /// no line with stripes.
    fn stripes_with_grey_pixels(width: usize, height: usize) -> Vec<u32> {
        let pixel = |row: usize, column: usize| {
            let striped = row * 3 < height * 2 && (2..width - 6).contains(&column);
            match (row % 2 + column % 2, (column + 2) / 4 % 2) {
                _ if !striped => 14,
                (0, _) => 11,
                (_, 0) => 1,
                (_, _) => 200,
            }
        };
        (0..height)
            .flat_map(|row| (0..width).map(move |column| pixel(row, column)))
            .map(|cd| cd * crate::photometry::LUMINANCE_UNITS_PER_CD_M2)
            .collect()
    }

    /// A scan of a part of the lines that looks for a proof that no pixel has a pattern.
    #[test]
    fn a_scan_that_leaves_out_lines_does_not_say_that_they_hold_nothing() {
        let (width, height) = (128, 16);
        let limit = |count| count > 128 * 16 / 4;
        let viewing_condition = crate::viewing_condition::ViewingCondition::Default;
        let band = crate::pattern::Band::new(viewing_condition, 128, 16);
        let bands = crate::bands::Bands::new(width);
        let picture = stripes_with_grey_pixels(width, height);
        let (blocks, range) = block_ranges(&picture, width);
        let luminance = crate::pattern::BoundPlane::Exact(Arc::new(picture));
        for critical in itu_r_and_nhk_jba() {
            let mut scratch = PreScanScratch::default();
            let mut scan = |sampled| {
                pre_scan_bound_single(
                    &luminance,
                    width,
                    critical,
                    &band,
                    6,
                    true,
                    &blocks,
                    range,
                    true,
                    sampled,
                    false,
                    None,
                    &bands,
                    &mut scratch,
                    &limit,
                )
                .0
            };
            let (part, whole) = (scan(true), scan(false));
            let PreScanned::MappedZero(dropped) = whole else {
                panic!("{whole:?}");
            };
            assert!(limit(dropped.either), "{dropped:?}");
            assert_eq!(part.known_mapped(), Some(false), "{part:?}");
            let unknown = PreScanned::UnderCovered {
                present: Some(false),
                unsampled_exact: false,
            };
            assert_eq!(format!("{part:?}"), format!("{unknown:?}"));
        }
    }

    #[test]
    fn nhk_jba_counts_its_own_pattern_when_the_lines_that_differ_did_not_change() {
        let (width, height) = (4096, 1440);
        let scans = Scans::new(4096, 1440, false);
        // A tile of this size is too large for the compact planes.
        assert!(scans.band.tile > 32);

        let picture = crossed_light_bars(width, height);
        let criticals = itu_r_and_nhk_jba();
        let expected = criticals.map(|critical| marked(&scans.alone(&picture, critical)));
        assert!(
            expected[0].is_some() && expected[1].is_some() && expected[0] != expected[1],
            "the rule sets must differ here"
        );

        // The frame before differs only in one small block of the even area.
        let mut before = picture.clone();
        for row in before.chunks_mut(width).skip(height / 2 - 8).take(16) {
            for value in &mut row[..16] {
                *value += 1;
            }
        }
        let results = [
            (false, scans.shared(&picture, criticals, None).0),
            (true, scans.shared_after(&before, &picture, criticals)),
        ];
        for (skip, found) in results {
            let found = found.map(|result| marked(&result));
            assert!(found[0] == expected[0], "ITU-R, skip {skip}");
            assert!(found[1] == expected[1], "NHK/JBA, skip {skip}");
        }
    }

    /// Bars over exactly a quarter of the frame, which both rule sets see. The line before them
    /// holds the same bars between two bright states, which only NHK/JBA sees. That line is the
    /// last of a group of 16, so no sampled line. The bars are level and `lines` counts columns,
    /// or upright and it counts rows. Two single dark columns with level bars stand on the
    /// right, too thin for a pattern. Without them the scan of one rule set alone gives no map to
    /// compare. `more` changes the dark bars and leaves the bright line as it is.
    fn bars_with_a_bright_edge(
        (width, height): (usize, usize),
        upright: bool,
        (first, lines, length): (usize, usize, usize),
        more: u32,
    ) -> Vec<u32> {
        // 15 bars over `length` in the middle of `all`: whether the one at `at` is a light one.
        let light = |at: usize, all: usize, length: usize| {
            let at = at.checked_sub((all - length) / 2)?;
            (at < length).then_some(at / (length / 15) % 2 == 1)
        };
        let mut picture = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let (line, bar) = if upright {
                    (y, light(x, width, length))
                } else {
                    (x, light(y, height, length))
                };
                let alone = (0..2).any(|index| x + 17 + index * 32 == width);
                let (cd, more) = match (bar, light(y, height, height / 3 * 2)) {
                    (Some(light), _) if (first..first + lines).contains(&line) => {
                        (if light { 80 } else { 20 }, more)
                    }
                    (Some(light), _) if line + 1 == first => (if light { 190 } else { 166 }, 0),
                    (_, Some(light)) if alone => (if light { 80 } else { 20 }, more),
                    _ => (178, 0),
                };
                picture.push(cd * crate::photometry::LUMINANCE_UNITS_PER_CD_M2 + more);
            }
        }
        picture
    }

    #[test]
    fn a_shared_scan_counts_a_bright_edge_between_the_sampled_lines() {
        let [itu_r, nhk_jba] = itu_r_and_nhk_jba();
        for (width, height, upright, bars) in [
            (640, 360, false, (48, 192, 300)),
            (640, 360, true, (48, 192, 300)),
            (1920, 1080, false, (96, 640, 810)),
            (1920, 1080, true, (96, 640, 810)),
        ] {
            let scans = Scans::new(width, height, true);
            assert_eq!((bars.1 * bars.2) as u64, scans.limit);
            let size = (scans.width, usize::try_from(height).expect("small"));
            let picture = bars_with_a_bright_edge(size, upright, bars, 0);
            let before = bars_with_a_bright_edge(size, upright, bars, 1);
            for criticals in [[itu_r, nhk_jba], [nhk_jba, itu_r]] {
                let found = scans.shared_after(&before, &picture, criticals);
                for (critical, found) in criticals.into_iter().zip(found) {
                    let bright = critical == nhk_jba;
                    let label = format!(
                        "{width} x {height}, upright {upright}, NHK/JBA {bright}, first {}",
                        critical == criticals[0]
                    );
                    let expected = marked(&scans.alone(&picture, critical)).expect("a map");
                    let pixels: u64 = expected
                        .iter()
                        .map(|word| u64::from(word.count_ones()))
                        .sum();
                    assert_eq!(pixels > scans.limit, bright, "{label}, {pixels} alone");
                    assert!(marked(&found) == Some(expected), "{label}");
                }
            }
        }
    }

    /// Upright bright bars on the right that only NHK/JBA counts, `shift` pixels along, on every
    /// other 8 rows. Together they stay below the area limit. The left is even but for a small dark
    /// spot.
    fn a_dark_spot_beside_bright_bars(shift: usize) -> Vec<u32> {
        let mut picture = Vec::with_capacity(640 * 360);
        for y in 0..360 {
            for x in 0..640 {
                let bars = x >= 160 && (160..352).contains(&y) && y % 16 < 8;
                let spot = (36..44).contains(&x) && (36..44).contains(&y);
                let cd = if bars {
                    [190, 166][(x + shift) / 12 % 2]
                } else if spot {
                    60
                } else {
                    178
                };
                picture.push(cd * crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
            }
        }
        picture
    }

    /// Bright level stripes on the left, where [`a_dark_spot_beside_bright_bars`] is even, and
    /// nothing on the right. Only NHK/JBA counts them.
    fn level_stripes_on_the_left() -> Vec<u32> {
        let mut picture = Vec::with_capacity(640 * 360);
        for y in 0..360 {
            for x in 0..640 {
                let cd = if x < 96 { [190, 166][y / 12 % 2] } else { 178 };
                picture.push(cd * crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
            }
        }
        picture
    }

    /// Scans a picture without the lines it shares with the picture before, in the scratch that
    /// `scratch_of` gives, and compares the result with that of a scan that leaves out nothing.
    fn check_scan_that_leaves_lines_out(scratch_of: impl FnOnce(&Scans) -> PreScanScratch) {
        let scans = Scans::new(640, 360, true);
        let criticals = itu_r_and_nhk_jba();
        let [before, picture] = [0, 6].map(a_dark_spot_beside_bright_bars);
        let (_, clean) = scans.shared(&before, criticals, None);
        let skip = unchanged_groups(&before, &picture, scans.width, &clean);
        let found = scans.shared_with(&picture, criticals, Some(&skip), &mut scratch_of(&scans));
        let expected = scans.shared(&picture, criticals, None);
        assert_eq!(format!("{:?}", found.0), format!("{:?}", expected.0));
    }

    /// The threads take the frames as they come, so a frame can reach one that has not scanned any
    /// frame yet and holds nothing of the lines that the scan leaves out.
    #[test]
    fn a_new_thread_reads_no_lines_that_the_shared_scan_left_out() {
        check_scan_that_leaves_lines_out(|_| PreScanScratch::default());
    }

    /// What a thread holds of the lines that the scan leaves out can be of an older frame, which
    /// showed something else there.
    #[test]
    fn a_shared_scan_reads_no_left_out_lines_of_an_older_frame() {
        check_scan_that_leaves_lines_out(|scans| {
            let mut scratch = PreScanScratch::default();
            let older = level_stripes_on_the_left();
            let _ = scans.shared_with(&older, itu_r_and_nhk_jba(), None, &mut scratch);
            scratch
        });
    }

    #[test]
    fn prescan_scratch_trim_cold_clears_coupled_raster_and_touched() {
        let mut scratch = PreScanScratch {
            raster: vec![[1, 2, 3, 4]; 128],
            touched: vec![0, 5, 42],
            exact_u32: vec![9; 1024],
            dot_rows: vec![1; 100_000],
            ..Default::default()
        };
        scratch.trim_cold();
        assert_eq!(scratch.raster.capacity(), 0);
        assert_eq!(scratch.touched.capacity(), 0);
        assert_eq!(scratch.exact_u32.capacity(), 0);
        assert_eq!(scratch.dot_rows.capacity(), 0);

        // Small dot_rows buffers stay retained.
        scratch.dot_rows = vec![42];
        scratch.trim_cold();
        assert_eq!(scratch.dot_rows, [42]);
    }

    #[test]
    fn mature_pixels_caps_bound_scratch_pool_and_trims_cold_buffers() {
        use crate::pattern::detector::DetectorKey;
        use crate::pattern::still::GreyCodes;
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::CriticalDifference;
        use crate::viewing_condition::ViewingCondition;
        use core::num::NonZeroUsize;

        let width: usize = 320;
        let height: usize = 180;
        let band = crate::pattern::Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let lo = cd(10);
        let hi = cd(120);
        let critical = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let key = DetectorKey {
            photometry: 0,
            critical_difference: critical,
            least_pairs: 5,
            checkerboards_exempt: true,
            time_on_screen: Interval::fraction(1, 2),
        };
        let bands = Bands::with_threads(width, NonZeroUsize::new(8).unwrap()).unwrap();
        let mut timeline = Timeline::new(TimeBase::new(1, 25).unwrap());
        let grey = GreyCodes::new((0_u32..256).map(cd).collect());
        let mut det = PatternDetector::new(key, band, width, width * height, grey);
        let mut staging = Staging::default();
        // Pre-seed with 6 dirty scratches to verify the pool caps at 2 and trims every entry.
        let mut scratch_pool: Vec<PreScanScratch> = (0..6)
            .map(|_| PreScanScratch {
                exact_u32: vec![1; 1024],
                raster: vec![[1, 2, 3, 4]; 64],
                ..Default::default()
            })
            .collect();
        let mut recycled = Vec::new();
        let half_p = usize::try_from(band.finest.div_ceil(2 * crate::pattern::band::PERIOD_UNITS))
            .unwrap()
            .max(4);
        let mut stripe_plane = vec![lo; width * height];
        for y in 0..height {
            for x in 0..width {
                if (x / half_p) % 2 == 0 {
                    stripe_plane[y * width + x] = hi;
                }
            }
        }
        // Push 20 unique luminance frames so compact_recent_range fans out across all 8 threads.
        for i in 0..20_u32 {
            timeline.push(i64::from(i));
            let mut frame = stripe_plane.clone();
            frame[usize::try_from(i).unwrap()] = cd(20 + i);
            det.recent.push(
                i + 1,
                RecentData::Luminance(BoundPlane::Exact(Arc::new(frame)), None),
                &mut recycled,
            );
        }
        let end = timeline.end_of_newest();
        let _ = det.scan_map(
            &stripe_plane,
            false,
            &bands,
            &mut staging.chains,
            &mut staging.samples,
            &mut staging.dot_rows,
        );
        let mature = det.mature_pixels(
            20,
            &timeline,
            end,
            &bands,
            None,
            &mut staging,
            &mut scratch_pool,
            &mut recycled,
            &|_| false,
        );
        assert!(mature.unwrap_or(0) > 0);
        assert!(
            scratch_pool.len() <= 2,
            "compact_recent_range must cap bound_scratches at 2, got {}",
            scratch_pool.len()
        );
        for sc in &scratch_pool {
            assert_eq!(sc.exact_u32.capacity(), 0);
            assert_eq!(sc.raster.capacity(), 0);
            assert!(
                sc.compact.iter().all(|p| p.capacity() == 0),
                "idle bound_scratches must release CompactPlanes"
            );
        }
    }

    #[test]
    fn release_bound_maps_drops_idle_maps_and_recovers_on_scan() {
        use crate::pattern::still::GreyCodes;
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::CriticalDifference;
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 64;
        let height: usize = 64;
        let band = crate::pattern::Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let critical = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let key = crate::pattern::DetectorKey {
            photometry: 0,
            critical_difference: critical,
            least_pairs: 5,
            checkerboards_exempt: false,
            time_on_screen: Interval::fraction(1, 25),
        };
        let grey = GreyCodes::new((0_u32..256).map(cd).collect());
        let mut det = PatternDetector::new(key, band, width, width * height, grey);
        assert_eq!(det.map.len(), width * height);
        det.release_bound_maps();
        assert_eq!(det.map.len(), 0);
        assert_eq!(det.recent.1.scratch_map.capacity(), 0);

        let mut timeline = Timeline::new(TimeBase::new(1, 25).unwrap());
        timeline.push(0);
        timeline.push(1);
        let bands = Bands::new(width);
        let mut staging = Staging::default();
        let mut scratch_pool = Vec::new();
        let mut recycled = Vec::new();
        let bp = BoundPlane::Exact(Arc::new(vec![cd(50); width * height]));
        let blocks = Arc::new(Vec::new());
        let om = PreScanned::OverMapped {
            dropped: Dropped::default(),
            mapped: 1000,
            map: vec![MapPixel::default(); width * height],
            roles: vec![TileRole::default(); det.tiles.count()],
            active_rows: vec![0; height.div_ceil(64)],
            active_cols: vec![0; width.div_ceil(64)],
            needs_cross_check: false,
        };
        let _ = det.apply_prescanned_bound(
            1,
            &timeline,
            Some(2),
            &bp,
            &blocks,
            om,
            None,
            &bands,
            None,
            &mut staging,
            &mut scratch_pool,
            &mut recycled,
            &|_| false,
        );
        assert_eq!(det.map.len(), width * height);

        let _ = det.apply_prescanned_bound(
            2,
            &timeline,
            Some(3),
            &bp,
            &blocks,
            PreScanned::Empty,
            None,
            &bands,
            None,
            &mut staging,
            &mut scratch_pool,
            &mut recycled,
            &|_| false,
        );
        assert_eq!(det.map.len(), 0);
        assert_eq!(det.roles.capacity(), 0);
        assert_eq!(det.recent.1.scratch_map.capacity(), 0);

        // `scan_map` must still re-allocate cleanly from `self.pixels` after release.
        let plane = vec![cd(50); width * height];
        let _ = det.scan_map(
            &plane,
            false,
            &bands,
            &mut staging.chains,
            &mut staging.samples,
            &mut staging.dot_rows,
        );
        assert_eq!(det.map.len(), width * height);
    }

    #[test]
    fn prescan_scratch_compact_uses_and_trim_compact() {
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::CriticalDifference;
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 160;
        let height: usize = 96;
        let band = crate::pattern::Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let critical = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let mut sc = PreScanScratch::default();
        assert!(!sc.has_compact());
        assert_eq!(sc.compact_uses(), 0);

        let half_p = usize::try_from(band.finest.div_ceil(2 * crate::pattern::band::PERIOD_UNITS))
            .unwrap()
            .max(4);
        let mut plane = vec![cd(10); width * height];
        for y in 0..height {
            for x in 0..width {
                if (x / half_p) % 2 == 0 {
                    plane[y * width + x] = cd(200);
                }
            }
        }
        let mut lines = scan::BoundLines::new(width, height);
        let mut cache = scan::EdgeCache::default();
        cache.reset(&lines);
        let _ = scan::compact_planes_presence_view(
            &mut sc.compact,
            width,
            PlaneView::exact(&plane),
            critical,
            &band,
            &cache,
            &mut lines,
            5,
            false,
            None,
            Some(&mut sc.fine_mask),
        );
        assert!(sc.has_compact());
        assert_eq!(sc.compact_uses(), 1);
        sc.trim_compact();
        assert!(!sc.has_compact());
    }
}
