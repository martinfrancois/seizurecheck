//! The pattern detector: every stage of the pattern check for one luminance plane and one set of
//! parameters, with the state it keeps between frames.
//!
//! Rule sets whose parameters are equal share one detector, see "The check in one pass" in
//! `docs/architecture/pattern-model.md`. Each frame is scanned when it arrives. Its patterns are
//! measured when the next frame arrives, because a pattern pixel is on screen once the frame
//! that shows it has ended 0.5 s or more after the pixel became one.

mod bounds;
mod jump;
mod probe;
pub(crate) use bounds::{
    PreScanScratch, PreScanned, exact_dropped_for_stage, has_any_pattern_pixel_with_blocks,
    pre_scan_bound_pair, pre_scan_bound_single,
};
pub(crate) use jump::{
    PhaseState, witness_frame, witness_frame_with_blocks, witness_frame_with_blocks_serial,
};
mod held;
pub(super) mod plateau;

use std::sync::Arc;

use super::area::{self, AreaScratch, FramePatterns, PixelStats};
use super::band::Band;
use super::dot_rows::Projection;
use super::frame_map::{
    self, BandTiles, CompactMapScratch, Dropped, MapPixel, MapRule, TileRole, TileTests, Tiles,
};
use super::motion::{Class, MotionPeerDiverge, MotionWindow, Planes};
use super::scan::{
    self, BoundLines, ChainSample, Chains, DIRECTIONS, Direction, LEAST_PAIRS, Staging,
};
use super::scan_fast::FastLaneLimits;
use super::scan_q::{self, ExactLuminance, FastLaneLimitsQ, FastRowMajorQ, PlaneView};
use super::still::{GreyCodePlane, GreyCodes, Observed, StillMode, Stillness};
use super::timeline::Timeline;
use crate::bands::{BAND_ROWS, Bands};
use crate::flash::counting::Bounds;
use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
use crate::rule_set::{CriticalDifference, Interval};

/// What makes two detectors the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DetectorKey {
    /// The photometry stage whose luminance the detector reads.
    pub(crate) photometry: usize,
    /// The difference two neighbouring stripes need.
    pub(crate) critical_difference: CriticalDifference,
    /// The fewest stripe pairs any of its rule sets counts.
    pub(crate) least_pairs: u8,
    /// Whether checkerboards are not counted.
    pub(crate) checkerboards_exempt: bool,
    /// How long a pattern must have been on screen to count.
    pub(crate) time_on_screen: Interval,
}

/// A frame whose patterns are measured when the next frame arrives.
#[derive(Clone, Copy, Debug)]
struct Pending {
    number: u32,
    dropped: Dropped,
    classes_changed: bool,
}

/// A full-frame pattern established by the repeated luminance plane.
#[derive(Clone, Copy, Debug)]
pub(super) struct HeldPattern {
    pub(super) stats: PixelStats,
    pub(super) bounds: Bounds,
    pub(super) mature: bool,
}

/// A partial held observation at one pair threshold. The two increments contain
/// only pixels absent from the corresponding native count.
#[derive(Clone, Debug, Default)]
pub(super) struct DotArea {
    pub(super) components: Vec<HeldPattern>,
    pub(super) mature_added: u64,
    pub(super) short_added: u64,
    pub(super) short_removed: u64,
}

/// The patterns of one frame, as the rule sets read them.
#[derive(Debug)]
pub(crate) struct Measured<'a> {
    /// The frame's number, from 1.
    pub(crate) number: u32,
    /// What the tile tests dropped.
    pub(crate) dropped: Dropped,
    /// The patterns on screen.
    pub(crate) patterns: &'a FramePatterns,
    /// The held full-frame pattern and whether it has reached the time on screen.
    pub(super) held: Option<HeldPattern>,
    pub(super) dots: Vec<DotArea>,
    /// The pair counts the patterns' pixels are counted at, the detector's.
    pairs: &'a [u8],
}

impl Measured<'_> {
    pub(super) fn pair_index(&self, least: u8) -> usize {
        self.pairs
            .iter()
            .position(|&asked| asked == least)
            .expect("the detector counts the rule's pairs")
    }

    /// The same patterns, kept apart from the detector that measured them.
    pub(crate) fn to_owned(&self) -> OwnedMeasured {
        OwnedMeasured {
            number: self.number,
            dropped: self.dropped,
            patterns: self.patterns.clone(),
            held: self.held,
            dots: self.dots.clone(),
            pairs: self.pairs.to_vec(),
        }
    }
}

/// The patterns of one frame measured by another detector, until the rule sets read them.
#[derive(Clone, Debug)]
pub(crate) struct OwnedMeasured {
    number: u32,
    dropped: Dropped,
    patterns: FramePatterns,
    held: Option<HeldPattern>,
    dots: Vec<DotArea>,
    pairs: Vec<u8>,
}

impl OwnedMeasured {
    /// The frame's number, from 1.
    pub(crate) const fn number(&self) -> u32 {
        self.number
    }

    /// The patterns as the rule sets read them.
    pub(crate) fn as_measured(&self) -> Measured<'_> {
        Measured {
            number: self.number,
            dropped: self.dropped,
            patterns: &self.patterns,
            held: self.held,
            dots: self.dots.clone(),
            pairs: &self.pairs,
        }
    }
}

/// A peer detector whose critical difference agrees with this detector's on the
/// current frame's within-frame luminance range, after scanning this frame.
#[derive(Clone, Copy)]
pub(crate) struct SharedPeer<'a> {
    /// Peer detector already scanned on the current frame.
    pub(crate) detector: &'a PatternDetector,
    /// Whether `stillness` and `plateau` have identical history with `detector`
    /// through this frame, allowing this detector to read them directly.
    pub(crate) synced_state: bool,
}

/// Persistent per-worker scratch buffers reused across frame-parallel replay batches.
#[derive(Debug, Default)]
pub(crate) struct ReplayBatchWorkerScratch {
    pub(crate) codes: Vec<[u8; 3]>,
    pub(crate) lum_q: Vec<i16>,
    pub(crate) witness_lum_b: Vec<u32>,
    pub(crate) witness_lum_q_b: Vec<i16>,
    pub(crate) staging: Box<Staging>,
    pub(crate) replay: ReplayScratch,
}

impl ReplayBatchWorkerScratch {
    /// Releases large cold fallback buffers while keeping hot photometry/witness/scan buffers warm.
    pub(crate) fn trim_cold(&mut self) {
        self.staging.chains = None;
        self.staging.samples = Vec::new();
        if self.staging.dot_rows.capacity() > 65_536 {
            self.staging.dot_rows = Vec::new();
        }
        self.staging.witness_scratch = None;
        self.replay.staging = None;
    }
}

/// Thread-safe pool of reusable full-frame (`(Vec<MapPixel>, [u64; 2])`) and compact-band
/// (`Vec<MapPixel>`) map buffers shared between Phase-1 precompute workers and Phase-2 detectors,
/// eliminating per-frame `16.6 MiB` `mmap`/`munmap` churn and dense-frame serial `memcpy`s.
#[derive(Debug, Default)]
pub(crate) struct MapBufferPool {
    full: std::sync::Mutex<Vec<(Vec<MapPixel>, [u64; 2])>>,
    compact: std::sync::Mutex<Vec<Vec<MapPixel>>>,
}

impl MapBufferPool {
    const MAX_POOLED: usize = 8;

    pub(crate) fn take_full(&self, len: usize) -> (Vec<MapPixel>, [u64; 2]) {
        let maybe = self
            .full
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop();
        if let Some((buf, dirty)) = maybe
            && buf.len() == len
        {
            return (buf, dirty);
        }
        (vec![MapPixel::default(); len], [0; 2])
    }

    pub(crate) fn put_full(&self, buf: Vec<MapPixel>, dirty: [u64; 2]) {
        if buf.is_empty() {
            return;
        }
        let mut guard = self
            .full
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.len() < Self::MAX_POOLED {
            guard.push((buf, dirty));
        }
    }

    pub(crate) fn take_compact(&self) -> Vec<MapPixel> {
        self.compact
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop()
            .unwrap_or_default()
    }

    pub(crate) fn put_compact(&self, buf: Vec<MapPixel>) {
        if buf.capacity() == 0 {
            return;
        }
        let mut guard = self
            .compact
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.len() < Self::MAX_POOLED {
            guard.push(buf);
        }
    }

    pub(crate) fn trim(&self, max_spares: usize) {
        self.full
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .truncate(max_spares);
        self.compact
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .truncate(max_spares);
    }
}

/// Persistent per-group scratch buffers reused across frames during pattern replay and direct scans.
#[derive(Debug, Default)]
pub(crate) struct ReplayScratch {
    staging: Option<Box<Staging>>,
    compact: scan::CompactPlanes,
    edge_cache: scan::EdgeCache,
    peer_edge_cache: scan::EdgeCache,
    dirty_tiles: Vec<bool>,
    fine_mask: Vec<u64>,
    surviving_tiles: Vec<u64>,
    unchecked_surviving: Vec<u64>,
    diff_emit_tiles: Vec<u64>,
    clear_tiles: Vec<u64>,
    checked_slots: [Vec<u64>; 4],
    map_scratch: CompactMapScratch,
    batch_workers: Vec<ReplayBatchWorkerScratch>,
}

impl Clone for ReplayScratch {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl ReplayScratch {
    pub(crate) fn take_staging(&mut self) -> Box<Staging> {
        self.staging.take().unwrap_or_default()
    }

    pub(crate) fn put_staging(&mut self, staging: Box<Staging>) {
        self.staging = Some(staging);
    }
}

/// Immutable per-stage metadata needed to pre-scan one photometry group in parallel.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PrecomputedStageSpec {
    pub(crate) key: DetectorKey,
    pub(crate) band: Band,
    pub(crate) peer_cutoff: Option<u32>,
    pub(crate) history_only: bool,
    pub(crate) known_empty_map: bool,
}

/// Immutable per-stage metadata for fused `lum_q`-gated parallel witness checks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WitnessStageSpec {
    pub(crate) stage_index: usize,
    pub(crate) key: DetectorKey,
    pub(crate) band: Band,
    pub(crate) peer: Option<(usize, u32)>,
}

/// Precomputed stateless `scan_map` result for one stage in a replay batch.
#[derive(Debug)]
pub(crate) enum PrecomputedMap {
    /// Zero strong candidates, zero fine tiles, or zero surviving tiles.
    Empty { dropped: Dropped, elided: bool },
    /// Frame map elided via `!has_possible_edge` or `known_empty_map && history_only`.
    ElidedEmpty { elided: bool },
    /// Surviving tiles stored compactly across only active bands (`num_bands <= 128`).
    ActiveBands {
        band_mask: [u64; 2],
        active_bands: Vec<MapPixel>,
        roles: Vec<TileRole>,
        dropped: Dropped,
        elided: bool,
    },
    /// Surviving tiles stored in a full frame map (`num_bands > 128`).
    ActiveFull {
        band_mask: [u64; 2],
        map: Vec<MapPixel>,
        roles: Vec<TileRole>,
        dropped: Dropped,
        elided: bool,
    },
    /// Stage shares its group leader's map on this frame.
    ShareLeader,
    /// `rm_q` was ineligible (e.g. dot projection found); fall back to legacy `scan_map`.
    Fallback,
}

impl PrecomputedMap {
    /// The map and its tile roles, for a stage whose map later stages of the group can copy.
    fn as_leader(&self) -> Option<(frame_map::LeaderMapRef<'_>, &[TileRole])> {
        match self {
            Self::ActiveFull {
                band_mask,
                map,
                roles,
                ..
            } => Some((
                frame_map::LeaderMapRef::Full {
                    band_mask: *band_mask,
                    map,
                },
                roles,
            )),
            Self::ActiveBands {
                band_mask,
                active_bands,
                roles,
                ..
            } => Some((
                frame_map::LeaderMapRef::Bands {
                    band_mask: *band_mask,
                    active_bands,
                },
                roles,
            )),
            _ => None,
        }
    }
}

/// Precomputed plateau candidate lines for one stage in a replay batch.
#[derive(Clone, Debug)]
pub(crate) enum PrecomputedPlateau {
    Empty,
    Candidates {
        row_cand: Vec<bool>,
        col_cand: Vec<bool>,
    },
    Fallback,
}

/// Precomputed map and plateau inputs for one pattern stage on one frame.
#[derive(Debug)]
pub(crate) struct PrecomputedStage {
    pub(crate) map: PrecomputedMap,
    pub(crate) plateau: PrecomputedPlateau,
}

/// Precomputed output for one peer group on one frame.
#[derive(Debug)]
pub(crate) struct PrecomputedGroup {
    pub(crate) pair_identical: bool,
    pub(crate) post_agree_mask: u16,
    pub(crate) crit_a: Option<CriticalDifference>,
    pub(crate) crit_b: Option<CriticalDifference>,
    pub(crate) stages: Vec<PrecomputedStage>,
}

/// Returns whether two precomputed maps produce identical surviving pattern pixels and roles
/// (and identical `dropped` / `elided` state when `!history_only`).
fn precomputed_maps_identical(
    a: &PrecomputedMap,
    b: &PrecomputedMap,
    width: usize,
    height: usize,
    history_only: bool,
) -> bool {
    match (a, b) {
        (
            PrecomputedMap::Empty {
                dropped: da,
                elided: ea,
            },
            PrecomputedMap::Empty {
                dropped: db,
                elided: eb,
            },
        ) => history_only || (da == db && ea == eb),
        (
            PrecomputedMap::ElidedEmpty { elided: ea },
            PrecomputedMap::ElidedEmpty { elided: eb },
        ) => history_only || ea == eb,
        (
            PrecomputedMap::Empty {
                dropped,
                elided: ea,
            },
            PrecomputedMap::ElidedEmpty { elided: eb },
        )
        | (
            PrecomputedMap::ElidedEmpty { elided: ea },
            PrecomputedMap::Empty {
                dropped,
                elided: eb,
            },
        ) => history_only || (*dropped == Dropped::default() && ea == eb),
        (
            PrecomputedMap::ActiveBands {
                band_mask: bma,
                active_bands: aba,
                roles: ra,
                dropped: da,
                elided: ea,
            },
            PrecomputedMap::ActiveBands {
                band_mask: bmb,
                active_bands: abb,
                roles: rb,
                dropped: db,
                elided: eb,
            },
        ) => {
            bma == bmb
                && (history_only || (da == db && ea == eb))
                && ra == rb
                && crate::bands::same(aba, abb)
        }
        (
            PrecomputedMap::ActiveFull {
                band_mask: bma,
                map: ma,
                roles: ra,
                dropped: da,
                elided: ea,
            },
            PrecomputedMap::ActiveFull {
                band_mask: bmb,
                map: mb,
                roles: rb,
                dropped: db,
                elided: eb,
            },
        ) => {
            if bma != bmb
                || (!history_only && (da != db || ea != eb))
                || ra != rb
                || ma.len() != mb.len()
            {
                return false;
            }
            let num_bands = height.div_ceil(BAND_ROWS);
            if num_bands <= 128 {
                for band in 0..num_bands {
                    if ((bma[band >> 6] >> (band & 63)) & 1) == 0 {
                        continue;
                    }
                    let start = Bands::first_row(band) * width;
                    let end = (start + BAND_ROWS * width).min(ma.len());
                    if !crate::bands::same(&ma[start..end], &mb[start..end]) {
                        return false;
                    }
                }
                true
            } else {
                crate::bands::same(ma, mb)
            }
        }
        _ => false,
    }
}

/// Marks a precomputed map as `elided = true` so a subsequent non-`history_only` repeat forces
/// a fresh exact scan for `dropped`.
fn mark_precomputed_map_elided(map: &mut PrecomputedMap) {
    match map {
        PrecomputedMap::Empty { elided, .. }
        | PrecomputedMap::ElidedEmpty { elided }
        | PrecomputedMap::ActiveBands { elided, .. }
        | PrecomputedMap::ActiveFull { elided, .. } => *elided = true,
        PrecomputedMap::ShareLeader | PrecomputedMap::Fallback => {}
    }
}

#[cfg(test)]
thread_local! {
    static PRE_EMIT_SHARE_HITS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    static EARLY_SHARE_BYPASS_HITS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    static ZERO_DIRTY_ROLES_SKIP_HITS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    static INCREMENTAL_ROLES_HITS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
    static DIFF_EMIT_HITS: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

#[cfg(test)]
fn bump_test_counter(counter: &'static std::thread::LocalKey<core::cell::Cell<u64>>) {
    counter.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
fn read_test_counter(counter: &'static std::thread::LocalKey<core::cell::Cell<u64>>) -> u64 {
    counter.with(core::cell::Cell::get)
}

/// Extracts every strong stripe `(from, to, pairs, rising, even, period)` along `line` in
/// direction `dir` from `edges` that overlaps at least one tile marked in `surviving_tiles`.
#[expect(
    clippy::too_many_arguments,
    reason = "exact mirror of emit_surviving_map_into strong-run extraction for one line"
)]
fn collect_surviving_stripes_from_edges(
    edges: &[super::scan::Edge],
    dir: super::scan::Direction,
    line: super::scan::Line,
    limits: super::scan::ChainLimits,
    strong_pairs: u8,
    tiles: Tiles,
    surviving_tiles: &[u64],
    runs_buf: &mut Vec<(usize, usize, u8, u32, bool)>,
    out_stripes: &mut Vec<(usize, usize, u8, bool, bool, u32)>,
) {
    const EVEN_TOLERANCE: (usize, usize) = (1, 8);

    runs_buf.clear();
    let mut previous_end = 0_usize;
    let mut previous_pairs = 0_u8;
    super::scan::regular_runs(edges, limits, |raw_start, end, cut| {
        let Some(super::scan::Chain {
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
            while runs_buf.last().is_some_and(|p| p.1 > start) {
                let prev = runs_buf.last_mut().expect("non-empty runs");
                if prev.0 >= start {
                    runs_buf.pop();
                } else {
                    prev.1 = start;
                    break;
                }
            }
            if pairs >= strong_pairs {
                let even = (c_first + 3..=c_last).all(|idx| {
                    super::scan::within(
                        edges[idx].at - edges[idx - 2].at,
                        edges[idx - 1].at - edges[idx - 3].at,
                        EVEN_TOLERANCE,
                    )
                });
                runs_buf.push((start, end, pairs, period, even));
            }
        }
    });
    out_stripes.clear();
    for &(r_start, r_end, pairs, period, even) in runs_buf.iter() {
        for stripe in r_start..r_end {
            let (from, to) = (edges[stripe].at, edges[stripe + 1].at);
            let rising = edges[stripe].rising;
            let touches_surviving = (from..to).any(|pos| {
                let (col, row) = match dir {
                    super::scan::Direction::Rows => (pos, line.row),
                    super::scan::Direction::Columns => (line.column, pos),
                    super::scan::Direction::DownRight => (line.column + pos, line.row + pos),
                    super::scan::Direction::DownLeft => (line.column - pos, line.row + pos),
                };
                let t = (row / tiles.side) * tiles.columns + (col / tiles.side);
                ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0
            });
            if touches_surviving {
                out_stripes.push((from, to, pairs, rising, even, period));
            }
        }
    }
}

fn collect_surviving_stripes_from_recorded_runs(
    edges_q: &[scan_q::EdgeQ],
    runs: &[scan_q::RecordedStrongRun],
    dir: super::scan::Direction,
    line: super::scan::Line,
    tiles: Tiles,
    surviving_tiles: &[u64],
    out_stripes: &mut Vec<(usize, usize, u8, bool, bool, u32)>,
) {
    const EVEN_TOLERANCE: (usize, usize) = (1, 8);
    out_stripes.clear();
    let side = tiles.side;
    let tile_cols = tiles.columns;
    for &run in runs {
        let r_start = usize::from(run.start);
        let r_end = usize::from(run.end);
        let mut even_opt: Option<bool> = None;
        for stripe in r_start..r_end {
            let (from, to) = (edges_q[stripe].at(), edges_q[stripe + 1].at());
            let touches_surviving = (from..to).any(|pos| {
                let (col, row) = match dir {
                    super::scan::Direction::Rows => (pos, line.row),
                    super::scan::Direction::Columns => (line.column, pos),
                    super::scan::Direction::DownRight => (line.column + pos, line.row + pos),
                    super::scan::Direction::DownLeft => (line.column - pos, line.row + pos),
                };
                let t = if side == 16 {
                    (row >> 4) * tile_cols + (col >> 4)
                } else {
                    (row / side) * tile_cols + (col / side)
                };
                ((surviving_tiles[t >> 6] >> (t & 63)) & 1) != 0
            });
            if touches_surviving {
                let even = *even_opt.get_or_insert_with(|| {
                    let c_first = usize::from(run.c_first);
                    let c_last = usize::from(run.c_last);
                    (c_first + 3..=c_last).all(|idx| {
                        super::scan::within(
                            edges_q[idx].at() - edges_q[idx - 2].at(),
                            edges_q[idx - 1].at() - edges_q[idx - 3].at(),
                            EVEN_TOLERANCE,
                        )
                    })
                });
                let rising = edges_q[stripe].rising();
                out_stripes.push((from, to, run.pairs, rising, even, u32::from(run.period)));
            }
        }
    }
}

/// Outcome of [`rm_q_collect_diff_tiles`].
enum DiffTilesOutcome {
    /// Every surviving tile of Stage 1 outside `diff_emit_tiles` is 100% bit-identical to leader's
    /// emitted `MapPixel`s. `diff_count` is the exact popcount of `diff_emit_tiles`.
    Exact { diff_count: usize },
    /// Either `diff_emit_tiles` grew to `>= 25%` of surviving tiles (with `diff_count > 0`) or
    /// `rm_q` lanes were unavailable; caller should run a full emit.
    FullEmit,
}

/// Computes the exact subset `diff_emit_tiles ⊆ surviving_tiles` of Stage-1 surviving tiles whose
/// emitted [`MapPixel`]s may differ from leader's emitted map (either newly surviving vs
/// `leader_roles` or touched by a strong stripe that differs between `leader_mode` and
/// `stage_mode` on an `rm_q` lane with `peer_idx != u32::MAX || ambig`).
///
/// Removes the `MAX_DEEP_LINES = 256` bailout: while `diff_count == 0`, checks every diverged
/// surviving line so `ShareLeader` is never lost to an arbitrary line cap. Once `diff_count > 0`
/// (making `ShareLeader` impossible), aborts early and returns [`DiffTilesOutcome::FullEmit`] if
/// `diff_count * 4 >= surviving_count`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "checks all 4 rm_q lane directions across surviving tiles to build exact diff_emit_tiles or prove zero-diff"
)]
fn rm_q_collect_diff_tiles(
    lines: &mut scan::BoundLines,
    view: PlaneView<'_>,
    luminance: &[u32],
    tiles: Tiles,
    band: &Band,
    strong_pairs: u8,
    width: usize,
    height: usize,
    leader_mode: (i32, i32, bool),
    stage_mode: (i32, i32, bool),
    surviving_tiles: &[u64],
    leader_roles: &[TileRole],
    checked_slots: &mut [Vec<u64>; 4],
    unchecked_surviving: &mut Vec<u64>,
    diff_emit_tiles: &mut Vec<u64>,
) -> DiffTilesOutcome {
    if width == 0 || height == 0 {
        return DiffTilesOutcome::FullEmit;
    }
    let tile_count = tiles.count();
    let tile_words = tile_count.div_ceil(64);
    diff_emit_tiles.resize(tile_words, 0);
    diff_emit_tiles.fill(0);
    unchecked_surviving.resize(tile_words, 0);
    unchecked_surviving.fill(0);

    let mut surviving_count = 0_usize;
    let mut diff_count = 0_usize;
    for (wi, &word) in surviving_tiles.iter().enumerate().take(tile_words) {
        let mut m = word;
        let mut diff_word = 0_u64;
        while m != 0 {
            let bit = m.trailing_zeros() as usize;
            m &= m - 1;
            let t = wi * 64 + bit;
            if t >= tile_count {
                break;
            }
            surviving_count += 1;
            if leader_roles.get(t).copied().unwrap_or(TileRole::Dropped) == TileRole::Dropped {
                diff_word |= 1_u64 << bit;
                diff_count += 1;
            }
        }
        diff_emit_tiles[wi] = diff_word;
        unchecked_surviving[wi] = word & !diff_word;
    }
    if diff_count > 0 && diff_count.saturating_mul(4) >= surviving_count {
        return DiffTilesOutcome::FullEmit;
    }
    let (l_change_i, l_dark_i, l_use_peer) = leader_mode;
    let (change_i, dark_i, use_peer) = stage_mode;
    if l_use_peer == use_peer && l_change_i == change_i && l_dark_i == dark_i {
        return DiffTilesOutcome::Exact { diff_count };
    }
    if unchecked_surviving.iter().all(|&w| w == 0) {
        return DiffTilesOutcome::Exact { diff_count };
    }

    let diag_count = width + height - 1;
    let slot_counts = {
        let rm_q = lines.rm_q();
        if rm_q.row_lanes.len() < height
            || rm_q.col_lanes.len() < width
            || rm_q.dr_lanes.len() < diag_count
            || rm_q.dl_lanes.len() < diag_count
        {
            return DiffTilesOutcome::FullEmit;
        }
        [
            rm_q.row_lanes.len(),
            rm_q.col_lanes.len(),
            rm_q.dr_lanes.len(),
            rm_q.dl_lanes.len(),
        ]
    };
    for (di, &count) in slot_counts.iter().enumerate() {
        let words = count.div_ceil(64);
        checked_slots[di].resize(words, 0);
        checked_slots[di].fill(0);
    }
    let mark_range = |bits: &mut [u64], lo: usize, hi_excl: usize| {
        for s in lo..hi_excl {
            bits[s >> 6] |= 1_u64 << (s & 63);
        }
    };
    for (wi, &word) in unchecked_surviving.iter().enumerate() {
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
            if r0 >= r1 || c0 >= c1 {
                continue;
            }
            mark_range(&mut checked_slots[0], r0, r1);
            mark_range(&mut checked_slots[1], c0, c1);
            let down_right_lo = (height - 1 + c0) - (r1 - 1);
            let down_right_hi = (height - 1 + (c1 - 1)) - r0;
            mark_range(&mut checked_slots[2], down_right_lo, down_right_hi + 1);
            let down_left_lo = r0 + c0;
            let down_left_hi = (r1 - 1) + (c1 - 1);
            mark_range(&mut checked_slots[3], down_left_lo, down_left_hi + 1);
        }
    }

    let min_strong_edges = 2 * usize::from(strong_pairs);
    let recorded_ok = lines.strong_runs_valid
        && lines.s0_strong_runs_valid
        && lines.strong_runs_least == strong_pairs
        && lines.strong_runs_band == Some(*band)
        && lines.s0_strong_runs_mode == leader_mode
        && lines.strong_runs_mode == stage_mode;
    let mut edges_buf = Vec::new();
    let mut exact_scratch = Vec::new();
    let mut runs_buf = Vec::new();
    let mut wide_stripes = Vec::new();
    let mut peer_stripes = Vec::new();

    for (di, dir) in super::scan::DIRECTIONS.into_iter().enumerate() {
        let limits = super::scan::ChainLimits::new(dir, band);
        let stride = dir.stride(width);
        let slot_limit = slot_counts[di];
        for (wi, &slot_word) in checked_slots[di].iter().enumerate() {
            let mut m = slot_word;
            while m != 0 {
                let bit = m.trailing_zeros() as usize;
                m &= m - 1;
                let slot = wi * 64 + bit;
                if slot >= slot_limit {
                    break;
                }
                let line_index = match dir {
                    super::scan::Direction::Rows
                    | super::scan::Direction::Columns
                    | super::scan::Direction::DownLeft => slot,
                    super::scan::Direction::DownRight => {
                        if slot >= height - 1 {
                            slot - (height - 1)
                        } else {
                            width + (height - 2 - slot)
                        }
                    }
                };
                let gi = line_index / BAND_ROWS;
                let Some(line) = lines.all[di].get(line_index).copied() else {
                    return DiffTilesOutcome::FullEmit;
                };
                let (ambig, peer_idx, w_lo, w_hi, p_lo, p_hi, quick_ok) = {
                    let rm_q = lines.rm_q();
                    if !rm_q.valid_groups[di].get(gi).copied().unwrap_or(false) {
                        continue;
                    }
                    let (hot_lane, lo, hi) = match dir {
                        super::scan::Direction::Rows => {
                            (&rm_q.row_lanes[slot], rm_q.row_lo[slot], rm_q.row_hi[slot])
                        }
                        super::scan::Direction::Columns => {
                            (&rm_q.col_lanes[slot], rm_q.col_lo[slot], rm_q.col_hi[slot])
                        }
                        super::scan::Direction::DownRight => {
                            (&rm_q.dr_lanes[slot], rm_q.dr_lo[slot], rm_q.dr_hi[slot])
                        }
                        super::scan::Direction::DownLeft => {
                            (&rm_q.dl_lanes[slot], rm_q.dl_lo[slot], rm_q.dl_hi[slot])
                        }
                    };
                    if hot_lane.ambig {
                        (true, hot_lane.peer_idx, 0, 0, 0, 0, false)
                    } else if hot_lane.peer_idx == u32::MAX {
                        continue;
                    } else {
                        let peer = &rm_q.peer_pool[hot_lane.peer_idx as usize];
                        let w_fin = hot_lane.edges.last().is_some_and(|e| e.at() == line.length);
                        let p_fin = peer.edges.last().is_some_and(|e| e.at() == line.length);
                        let w_raw = hot_lane.edges.len() - usize::from(w_fin);
                        let p_raw = peer.edges.len() - usize::from(p_fin);
                        let (wl, wh, pl, ph) = hot_lane.final_bounds(lo, hi, &rm_q.peer_pool);
                        let ok = (w_raw + 1 < min_strong_edges && p_raw + 1 < min_strong_edges)
                            || (w_fin == p_fin
                                && hot_lane.edges == peer.edges
                                && (w_fin || (wl == pl && wh == ph)));
                        (false, hot_lane.peer_idx, wl, wh, pl, ph, ok)
                    }
                };
                if quick_ok {
                    continue;
                }
                let first = line.pixel(dir, width, 0);
                wide_stripes.clear();
                peer_stripes.clear();
                if ambig {
                    let b_a = super::scan_q::rescan_line_exact_u32(
                        luminance,
                        first,
                        stride,
                        line.length,
                        l_change_i,
                        l_dark_i,
                        &mut exact_scratch,
                    );
                    if super::scan_fast::probe_and_finish_fast(
                        &mut exact_scratch,
                        luminance,
                        first,
                        stride,
                        line.length,
                        b_a,
                        limits,
                        strong_pairs,
                    ) {
                        edges_buf.clear();
                        edges_buf.extend(exact_scratch.iter().map(|e| super::scan::Edge {
                            at: e.at(),
                            rising: e.rising(),
                            extreme: 0,
                        }));
                        collect_surviving_stripes_from_edges(
                            &edges_buf,
                            dir,
                            line,
                            limits,
                            strong_pairs,
                            tiles,
                            unchecked_surviving,
                            &mut runs_buf,
                            &mut wide_stripes,
                        );
                    }
                    let b_b = super::scan_q::rescan_line_exact_u32(
                        luminance,
                        first,
                        stride,
                        line.length,
                        change_i,
                        dark_i,
                        &mut exact_scratch,
                    );
                    if super::scan_fast::probe_and_finish_fast(
                        &mut exact_scratch,
                        luminance,
                        first,
                        stride,
                        line.length,
                        b_b,
                        limits,
                        strong_pairs,
                    ) {
                        edges_buf.clear();
                        edges_buf.extend(exact_scratch.iter().map(|e| super::scan::Edge {
                            at: e.at(),
                            rising: e.rising(),
                            extreme: 0,
                        }));
                        collect_surviving_stripes_from_edges(
                            &edges_buf,
                            dir,
                            line,
                            limits,
                            strong_pairs,
                            tiles,
                            unchecked_surviving,
                            &mut runs_buf,
                            &mut peer_stripes,
                        );
                    }
                } else if recorded_ok
                    && lines.s0_line_strong_range[di][line_index].1 != u16::MAX
                    && lines.line_strong_range[di][line_index].1 != u16::MAX
                {
                    let (s0_off, s0_cnt) = lines.s0_line_strong_range[di][line_index];
                    let (s1_off, s1_cnt) = lines.line_strong_range[di][line_index];
                    if s0_cnt == 0 && s1_cnt == 0 {
                        continue;
                    }
                    let rm_q = lines.rm_q();
                    let lane_q = match dir {
                        super::scan::Direction::Rows => &rm_q.row_lanes[slot],
                        super::scan::Direction::Columns => &rm_q.col_lanes[slot],
                        super::scan::Direction::DownRight => &rm_q.dr_lanes[slot],
                        super::scan::Direction::DownLeft => &rm_q.dl_lanes[slot],
                    };
                    let peer_edges = &rm_q.peer_pool[peer_idx as usize].edges;
                    let s0_edges: &[scan_q::EdgeQ] = if l_use_peer {
                        peer_edges
                    } else {
                        &lane_q.edges
                    };
                    let s1_edges: &[scan_q::EdgeQ] =
                        if use_peer { peer_edges } else { &lane_q.edges };
                    if s0_cnt > 0 {
                        let s0_runs = &lines.strong_runs[di]
                            [s0_off as usize..s0_off as usize + usize::from(s0_cnt)];
                        collect_surviving_stripes_from_recorded_runs(
                            s0_edges,
                            s0_runs,
                            dir,
                            line,
                            tiles,
                            unchecked_surviving,
                            &mut wide_stripes,
                        );
                    }
                    if s1_cnt > 0 {
                        let s1_runs = &lines.strong_runs[di]
                            [s1_off as usize..s1_off as usize + usize::from(s1_cnt)];
                        collect_surviving_stripes_from_recorded_runs(
                            s1_edges,
                            s1_runs,
                            dir,
                            line,
                            tiles,
                            unchecked_surviving,
                            &mut peer_stripes,
                        );
                    }
                } else {
                    {
                        let rm_q = lines.rm_q_mut();
                        let w_edges = match dir {
                            super::scan::Direction::Rows => &mut rm_q.row_lanes[slot].edges,
                            super::scan::Direction::Columns => &mut rm_q.col_lanes[slot].edges,
                            super::scan::Direction::DownRight => &mut rm_q.dr_lanes[slot].edges,
                            super::scan::Direction::DownLeft => &mut rm_q.dl_lanes[slot].edges,
                        };
                        let w_fin = w_edges.last().is_some_and(|e| e.at() == line.length);
                        let w_raw = w_edges.len() - usize::from(w_fin);
                        let w_has_strong = if w_raw + 1 < min_strong_edges {
                            false
                        } else if w_fin {
                            super::scan_q::finish_unrefined_q(w_edges, view, first, stride);
                            true
                        } else {
                            super::scan_q::probe_and_finish_q(
                                w_edges,
                                view,
                                first,
                                stride,
                                line.length,
                                (w_lo, w_hi),
                                limits,
                                strong_pairs,
                            )
                        };
                        if w_has_strong {
                            edges_buf.clear();
                            edges_buf.extend(w_edges.iter().map(|e| super::scan::Edge {
                                at: e.at(),
                                rising: e.rising(),
                                extreme: 0,
                            }));
                            collect_surviving_stripes_from_edges(
                                &edges_buf,
                                dir,
                                line,
                                limits,
                                strong_pairs,
                                tiles,
                                unchecked_surviving,
                                &mut runs_buf,
                                &mut wide_stripes,
                            );
                        }
                    }
                    {
                        let rm_q = lines.rm_q_mut();
                        let p_edges = &mut rm_q.peer_pool[peer_idx as usize].edges;
                        let p_fin = p_edges.last().is_some_and(|e| e.at() == line.length);
                        let p_raw = p_edges.len() - usize::from(p_fin);
                        let p_has_strong = if p_raw + 1 < min_strong_edges {
                            false
                        } else if p_fin {
                            super::scan_q::finish_unrefined_q(p_edges, view, first, stride);
                            true
                        } else {
                            super::scan_q::probe_and_finish_q(
                                p_edges,
                                view,
                                first,
                                stride,
                                line.length,
                                (p_lo, p_hi),
                                limits,
                                strong_pairs,
                            )
                        };
                        if p_has_strong {
                            edges_buf.clear();
                            edges_buf.extend(p_edges.iter().map(|e| super::scan::Edge {
                                at: e.at(),
                                rising: e.rising(),
                                extreme: 0,
                            }));
                            collect_surviving_stripes_from_edges(
                                &edges_buf,
                                dir,
                                line,
                                limits,
                                strong_pairs,
                                tiles,
                                unchecked_surviving,
                                &mut runs_buf,
                                &mut peer_stripes,
                            );
                        }
                    }
                }
                if wide_stripes == peer_stripes {
                    continue;
                }
                let mut mark_stripe = |from: usize, to: usize| {
                    for pos in from..to {
                        let (col, row) = match dir {
                            super::scan::Direction::Rows => (pos, line.row),
                            super::scan::Direction::Columns => (line.column, pos),
                            super::scan::Direction::DownRight => {
                                (line.column + pos, line.row + pos)
                            }
                            super::scan::Direction::DownLeft => (line.column - pos, line.row + pos),
                        };
                        let t = (row / tiles.side) * tiles.columns + (col / tiles.side);
                        let word = t >> 6;
                        let mask = 1_u64 << (t & 63);
                        if (unchecked_surviving[word] & mask) != 0 {
                            unchecked_surviving[word] &= !mask;
                            diff_emit_tiles[word] |= mask;
                            diff_count += 1;
                        }
                    }
                };
                let (mut i, mut j) = (0_usize, 0_usize);
                while i < wide_stripes.len() && j < peer_stripes.len() {
                    let ws = wide_stripes[i];
                    let ps = peer_stripes[j];
                    if ws == ps {
                        i += 1;
                        j += 1;
                    } else if ws.0 <= ps.0 {
                        mark_stripe(ws.0, ws.1);
                        i += 1;
                    } else {
                        mark_stripe(ps.0, ps.1);
                        j += 1;
                    }
                }
                while i < wide_stripes.len() {
                    mark_stripe(wide_stripes[i].0, wide_stripes[i].1);
                    i += 1;
                }
                while j < peer_stripes.len() {
                    mark_stripe(peer_stripes[j].0, peer_stripes[j].1);
                    j += 1;
                }
                if diff_count > 0 && diff_count.saturating_mul(4) >= surviving_count {
                    return DiffTilesOutcome::FullEmit;
                }
            }
        }
    }
    DiffTilesOutcome::Exact { diff_count }
}

/// Returns whether two precomputed plateau hints are guaranteed to produce identical
/// [`PlateauMotion`] updates between a leader (`crit_a`) and peer (`crit_b`) with disagreement
/// `cutoff`. When candidate lines touch blocks with `hi >= cutoff`, compares exact raw plateau
/// runs via [`plateau::candidate_lines_raw_runs_identical`] instead of conservatively bailing.
#[expect(
    clippy::too_many_arguments,
    reason = "compares two precomputed plateau hints with exact raw-run verification on bright candidate lines"
)]
fn precomputed_plateaus_identical(
    a: &PrecomputedPlateau,
    b: &PrecomputedPlateau,
    luminance: &[u32],
    crit_a: CriticalDifference,
    crit_b: CriticalDifference,
    cutoff: u32,
    block_ranges: &[(u32, u32)],
    width: usize,
    height: usize,
) -> bool {
    match (a, b) {
        (PrecomputedPlateau::Empty, PrecomputedPlateau::Empty) => true,
        (
            PrecomputedPlateau::Candidates {
                row_cand: ra,
                col_cand: ca,
            },
            PrecomputedPlateau::Candidates {
                row_cand: rb,
                col_cand: cb,
            },
        ) => {
            ra == rb
                && ca == cb
                && plateau::candidate_lines_raw_runs_identical(
                    luminance,
                    width,
                    height,
                    ra,
                    ca,
                    cutoff,
                    block_ranges,
                    crit_a,
                    crit_b,
                )
        }
        _ => false,
    }
}

/// Optional acceleration hint for [`observe_plateau`].
#[derive(Clone, Copy)]
enum PlateauHint<'a> {
    None,
    RmQ(&'a FastRowMajorQ, bool),
    Precomputed(&'a PrecomputedPlateau),
}

/// Metadata from a per-group fused `rm_q` pre-scan on raw frame luminance.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GroupRmQ {
    /// Whether `staging.bound_lines` holds a valid `rm_q` for this frame's raw luminance.
    pub(crate) ready: bool,
    /// Whether `rm_q` scanned all 4 directions and verified `Projection::find_view == None`.
    pub(crate) map_ready: bool,
    /// Whether `rm_q` scanned a peer pair and proved 100% identical edges on all 4 directions.
    pub(crate) pair_identical: bool,
}

/// One detector and its state.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "detector caches independent fast-path empty/elided/history-only state flags"
)]
pub(crate) struct PatternDetector {
    pub(crate) key: DetectorKey,
    /// The pair counts its rule sets ask for, fewest first. The first is `key.least_pairs`.
    pub(crate) pairs: Vec<u8>,
    width: usize,
    band: Band,
    tiles: Tiles,
    map: Arc<Vec<MapPixel>>,
    recent: bounds::RecentPlanes,
    probe: probe::Probe,
    last_bound: bounds::LastBound,
    /// What each tile of `map` does in the pattern area.
    roles: Vec<TileRole>,
    /// What each tile of `before` did in the pattern area (mirrors `before` rotation).
    before_roles: Vec<TileRole>,
    /// Reusable per-band tile test counts for [`frame_map::build_with_scratch`].
    band_tests: Vec<BandTiles<TileTests>>,
    /// What the tile tests dropped on the most recently scanned frame.
    last_dropped: Dropped,
    /// Both maps have no pattern pixels after consecutive clears.
    both_maps_empty: bool,
    /// Whether `map` is currently all empty (`MapPixel::default()`).
    map_is_empty: bool,
    /// Most recent frame number `>= 1` on which `map` contained at least one pattern pixel (0 if never).
    last_non_empty_frame: u32,
    /// Per-band bitmasks of bands containing non-zero `map` / `before` pixels (`<= 128` bands).
    band_has_map: [u64; 2],
    band_has_before: [u64; 2],
    /// The verified dot rows of the most recently scanned frame.
    projection: Option<Projection>,
    before: Arc<Vec<MapPixel>>,
    /// 1-slot spare map buffer + dirty band mask so `Arc::get_mut` stays zero-copy/zero-alloc
    /// in steady state even while a peer detector holds an `Arc::clone` of `map`/`before`.
    spare_map: Option<(Arc<Vec<MapPixel>>, [u64; 2])>,
    /// The frame at which each pixel became a pattern pixel, from 1; 0 for never.
    first: Vec<u32>,
    /// For an absent pixel, its last frame in the pattern, or 0 if it never appeared.
    last: Vec<u32>,
    /// Motion history starts at the first frame with a mapped pattern pixel.
    motion: Option<MotionWindow>,
    pub(crate) history_only: bool,
    /// When set alongside `history_only`, Pass 1 already proved this frame's pattern map is empty.
    pub(crate) known_empty_map: bool,
    /// When set alongside `history_only`, this frame lies strictly before `oldest_within(next_cur, TURN_MEMORY)`
    /// (or after the last queried frame), so `MotionWindow` `Counters` (`FLIP`/`DEEP`/`RETURNED`/`PULSED`/etc.)
    /// and `returned` writes expire before any queried frame and can be elided with 100% exactness.
    skip_motion_counters: bool,
    /// True when the previous frame skipped `scan_map` via `known_empty_map`, so `last_dropped`
    /// was not measured and must not be reused on a repeated frame that needs reporting.
    last_map_elided: bool,
    pub(crate) reuse_min: Option<u32>,
    /// Transiently set on a group leader when a motion-synced peer follows it, so `MotionWindow`
    /// watches for any `Levels` or `follow` disagreement at or above `cutoff`.
    pub(crate) peer_motion_watch: Option<(u32, CriticalDifference)>,
    trial: Option<Box<jump::Trial>>,
    classes: Vec<Class>,
    stillness: Stillness,
    plateau: plateau::PlateauMotion,
    hold: held::Hold,
    pending: Option<Pending>,
    area: AreaScratch,
    /// The maturity cutoff used to count the current map and its stripe ownership.
    area_cutoff: Option<u32>,
    found: FramePatterns,
    /// Persistent per-group scratch buffers reused across frames (not cloned on stand-in detach).
    replay_scratch: ReplayScratch,
}

impl PatternDetector {
    /// A detector for frames of `pixels` pixels in rows of `width`. `grey` holds the grey codes
    /// of the photometric model whose luminance the detector reads.
    pub(crate) fn new(
        key: DetectorKey,
        band: Band,
        width: usize,
        pixels: usize,
        grey: GreyCodes,
    ) -> Self {
        let tiles = Tiles::new(band.tile, width, pixels / width);
        Self {
            key,
            pairs: vec![key.least_pairs],
            width,
            band,
            tiles,
            map: Arc::new(vec![MapPixel::default(); pixels]),
            recent: bounds::RecentPlanes::default(),
            probe: probe::Probe::default(),
            last_bound: bounds::LastBound::None,
            roles: Vec::new(),
            before_roles: Vec::new(),
            band_tests: Vec::new(),
            last_dropped: Dropped::default(),
            both_maps_empty: false,
            map_is_empty: true,
            last_non_empty_frame: 0,
            band_has_map: [0; 2],
            band_has_before: [0; 2],
            projection: None,
            before: Arc::new(Vec::new()),
            spare_map: None,
            first: Vec::new(),
            last: Vec::new(),
            motion: None,
            history_only: false,
            known_empty_map: false,
            skip_motion_counters: false,
            last_map_elided: false,
            reuse_min: None,
            peer_motion_watch: None,
            trial: None,
            classes: vec![Class::Stationary; tiles.count()],
            stillness: Stillness::new(tiles, width, pixels, grey),
            plateau: plateau::PlateauMotion::default(),
            hold: held::Hold::default(),
            pending: None,
            area: AreaScratch::default(),
            area_cutoff: None,
            found: FramePatterns::default(),
            replay_scratch: ReplayScratch::default(),
        }
    }

    /// Returns an empty [`GroupRmQ`] indicating no pre-scanned `rm_q` is available.
    pub(crate) const fn empty_group_rm_q() -> GroupRmQ {
        GroupRmQ {
            ready: false,
            map_ready: false,
            pair_identical: false,
        }
    }

    /// Takes the persistent per-group scratch buffers stored on this detector.
    pub(crate) fn take_replay_scratch(&mut self) -> ReplayScratch {
        core::mem::take(&mut self.replay_scratch)
    }

    /// Returns the persistent per-group scratch buffers to this detector.
    pub(crate) fn put_replay_scratch(&mut self, scratch: ReplayScratch) {
        self.replay_scratch = scratch;
    }

    /// Takes reusable frame-parallel replay batch worker scratches stored on this detector.
    pub(crate) fn take_batch_workers(&mut self) -> Vec<ReplayBatchWorkerScratch> {
        core::mem::take(&mut self.replay_scratch.batch_workers)
    }

    /// Returns reusable frame-parallel replay batch worker scratches to this detector.
    pub(crate) fn put_batch_workers(&mut self, workers: Vec<ReplayBatchWorkerScratch>) {
        self.replay_scratch.batch_workers = workers;
    }

    /// Releases heavy Pass-1 buffers when no pending measurement awaits `finish()`.
    pub(crate) fn release_pass1_buffers(&mut self) {
        if self.pending.is_some() {
            return;
        }
        self.map = Arc::new(Vec::new());
        self.recent = bounds::RecentPlanes::default();
        self.probe = probe::Probe::default();
        self.last_bound = bounds::LastBound::None;
        self.roles = Vec::new();
        self.before_roles = Vec::new();
        self.band_tests = Vec::new();
        self.before = Arc::new(Vec::new());
        self.spare_map = None;
        self.first = Vec::new();
        self.last = Vec::new();
        self.motion = None;
        self.trial = None;
        self.classes = Vec::new();
        self.stillness.release_pass1_buffers();
        self.plateau = plateau::PlateauMotion::default();
        self.hold = held::Hold::default();
        self.area = AreaScratch::default();
        self.found = FramePatterns::default();
        self.replay_scratch = ReplayScratch::default();
    }

    /// Full stillness update (no far-history elision).
    pub(crate) const STILL_FULL: u8 = 0;
    /// Regime B (`hold_warmup <= num < k0`): update `held` + `O(1)` metadata only.
    pub(crate) const STILL_HOLD_ONLY: u8 = 1;
    /// Regime A (`num < hold_warmup` or past last queried frame): `O(1)` metadata only.
    pub(crate) const STILL_SKIP_ALL: u8 = 2;
    /// Low-bit mask extracting [`StillMode`] from the packed `still_skip_mode` byte.
    const STILL_MODE_MASK: u8 = 0x03;
    /// Independent flag bit indicating `num < oldest_within(next_cur, TURN_MEMORY)` (or past last
    /// queried frame), authorizing 100% exact elision of expiring `MotionWindow` `Counters` and
    /// `returned` writes on `history_only` frames.
    pub(crate) const MOTION_SKIP_COUNTERS: u8 = 0x04;

    /// Configures far-history stillness and motion-counter elision mode for the next `history_only` frame.
    pub(crate) const fn set_still_skip_mode(&mut self, mode: u8) {
        self.stillness.skip_mode = match mode & Self::STILL_MODE_MASK {
            Self::STILL_HOLD_ONLY => StillMode::HoldOnly,
            Self::STILL_SKIP_ALL => StillMode::SkipAll,
            _ => StillMode::Full,
        };
        self.skip_motion_counters = (mode & Self::MOTION_SKIP_COUNTERS) != 0;
    }

    /// Whether far-history stillness elision encountered a 2x `axis()` tie-band ambiguity on
    /// re-entry, requiring a safe retry of the current stretch with elision disabled.
    pub(crate) const fn stillness_skip_ambiguous(&self) -> bool {
        self.stillness.skip_ambiguous()
    }

    /// Builds a [`PrecomputedStageSpec`] for frame-parallel batch replay.
    pub(crate) const fn batch_stage_spec(
        key: DetectorKey,
        band: Band,
        peer_cutoff: Option<u32>,
        history_only: bool,
        known_empty_map: bool,
    ) -> PrecomputedStageSpec {
        PrecomputedStageSpec {
            key,
            band,
            peer_cutoff,
            history_only,
            known_empty_map,
        }
    }

    /// Runs the stateless `rm_q` pre-scan, compact map extraction, and plateau candidate filter
    /// for one peer group on one frame inside a batch-parallel worker thread.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "stateless per-group batch worker precomputation matching check_patterns_keeping and scan_with_peer_rm_q"
    )]
    pub(crate) fn precompute_group_rm_q(
        stages: &[PrecomputedStageSpec],
        luminance: &[u32],
        lum_q_ok: bool,
        block_ranges: &[(u32, u32)],
        width: usize,
        (frame_min, frame_max): (u32, u32),
        cutoff_mins: &[(u32, Option<u32>)],
        worker: &mut ReplayBatchWorkerScratch,
        map_pool: Option<&MapBufferPool>,
    ) -> PrecomputedGroup {
        let lum_q = lum_q_ok.then_some(worker.lum_q.as_slice());
        let Some(leader) = stages.first() else {
            return PrecomputedGroup {
                pair_identical: false,
                post_agree_mask: 0,
                crit_a: None,
                crit_b: None,
                stages: Vec::new(),
            };
        };
        let height = luminance.len().checked_div(width).unwrap_or(0);
        let peer0_crit = leader.key.critical_difference;
        let peer0_elides_this = leader.known_empty_map && leader.history_only;
        let cutoff_min_for = |cutoff: u32| -> Option<u32> {
            if let Some(&(_, m)) = cutoff_mins.iter().find(|&&(c, _)| c == cutoff) {
                m
            } else {
                (frame_max >= cutoff).then_some(cutoff)
            }
        };
        let mut crit_a: Option<CriticalDifference> = None;
        let mut crit_b: Option<CriticalDifference> = None;
        let mut too_many_crits = false;
        let mut need_diags = false;
        let mut need_rc = false;
        let mut min_least = u8::MAX;
        let mut cb_any = false;
        for (pos, st) in stages.iter().enumerate() {
            let crit = st.key.critical_difference;
            if !crit.has_possible_edge(frame_min, frame_max) {
                continue;
            }
            let within_disagrees = pos > 0
                && st.peer_cutoff.is_some_and(|cutoff| {
                    peer0_crit.can_disagree_within(crit, cutoff_min_for(cutoff), frame_max)
                });
            let shares_map = pos > 0
                && st.peer_cutoff.is_some()
                && !within_disagrees
                && (!peer0_elides_this || st.history_only);
            let needs_map = !(shares_map || (st.known_empty_map && st.history_only));
            need_diags |= needs_map;
            need_rc = true;
            min_least = min_least.min(st.key.least_pairs);
            cb_any |= st.key.checkerboards_exempt;
            let eff_crit = if pos > 0 && st.peer_cutoff.is_some() && !within_disagrees {
                peer0_crit
            } else {
                crit
            };
            match crit_a {
                None => crit_a = Some(eff_crit),
                Some(ca) if ca == eff_crit => {}
                Some(_) => match crit_b {
                    None => crit_b = Some(eff_crit),
                    Some(cb) if cb == eff_crit => {}
                    Some(_) => too_many_crits = true,
                },
            }
        }
        let rm_q_meta = if (need_diags || need_rc)
            && !too_many_crits
            && let Some(ca) = crit_a
        {
            Self::pre_scan_group_rm_q(
                luminance,
                lum_q,
                Some(block_ranges),
                width,
                frame_max,
                &leader.band,
                ca,
                crit_b,
                min_least,
                cb_any,
                need_diags,
                &mut worker.staging,
            )
        } else {
            Self::empty_group_rm_q()
        };
        let view = PlaneView {
            oracle: ExactLuminance::Plane(luminance),
            plane_q: lum_q,
        };
        let (plane_ptr, plane_is_q) = view.cache_key();
        let mut out_stages: Vec<PrecomputedStage> = Vec::with_capacity(stages.len());
        let mut leader_elided = false;
        let mut leader_compact_valid = false;
        let mut leader_roles_valid = false;
        let mut leader_dropped = Dropped::default();
        let mut leader_rm_q_mode: Option<(i32, i32, bool)> = None;
        let mut post_agree_mask = 0_u16;
        let num_bands = height.div_ceil(BAND_ROWS);
        for (pos, st) in stages.iter().enumerate() {
            let crit = st.key.critical_difference;
            let has_possible_edge = crit.has_possible_edge(frame_min, frame_max);
            let within_disagrees = pos > 0
                && st.peer_cutoff.is_some_and(|cutoff| {
                    peer0_crit.can_disagree_within(crit, cutoff_min_for(cutoff), frame_max)
                });
            let pair_identical_match = rm_q_meta.pair_identical
                && matches!(
                    (crit_a, crit_b),
                    (Some(ca), Some(cb))
                        if (peer0_crit == ca && crit == cb) || (peer0_crit == cb && crit == ca)
                );
            let shared_peer = pos > 0
                && st.peer_cutoff.is_some()
                && (!within_disagrees
                    || (pair_identical_match && (!leader_elided || st.history_only)));
            let rm_q_mode: Option<(i32, i32, bool)> = if rm_q_meta.ready
                && let Some(lines) = worker.staging.bound_lines.as_ref()
                && let Some((change, dark)) = scan::absolute_only(crit)
            {
                let rm_q = lines.rm_q();
                let hdr_ok = rm_q.valid_plane_ptr == plane_ptr
                    && rm_q.valid_plane_is_q == plane_is_q
                    && rm_q.valid_plane_len == luminance.len()
                    && rm_q.valid_width == width
                    && rm_q.valid_change == change;
                if hdr_ok && dark == rm_q.valid_wide_dark {
                    Some((
                        change.cast_signed(),
                        dark.min(i32::MAX as u32).cast_signed(),
                        false,
                    ))
                } else if hdr_ok && rm_q.valid_has_peer && dark == rm_q.valid_peer_dark {
                    Some((
                        change.cast_signed(),
                        dark.min(i32::MAX as u32).cast_signed(),
                        true,
                    ))
                } else if hdr_ok && shared_peer {
                    Some((
                        change.cast_signed(),
                        rm_q.valid_wide_dark.min(i32::MAX as u32).cast_signed(),
                        false,
                    ))
                } else {
                    None
                }
            } else {
                None
            };
            let plateau = if !has_possible_edge {
                PrecomputedPlateau::Empty
            } else if pos > 0
                && ((!within_disagrees && matches!(rm_q_mode, Some((_, _, false))))
                    || pair_identical_match)
                && let Some(leader_stage) = out_stages.first()
            {
                leader_stage.plateau.clone()
            } else if let Some((_, _, use_peer)) = rm_q_mode
                && let Some(lines) = worker.staging.bound_lines.as_ref()
            {
                match plateau::plateau_candidates_from_rm_q(
                    luminance,
                    width,
                    height,
                    lines.rm_q(),
                    use_peer,
                    crit,
                ) {
                    None => PrecomputedPlateau::Empty,
                    Some((row_cand, col_cand)) => {
                        PrecomputedPlateau::Candidates { row_cand, col_cand }
                    }
                }
            } else {
                PrecomputedPlateau::Fallback
            };
            let mut plateaus_match_cache: Option<bool> = None;
            let mut plateaus_match_leader = |leader_plateau: &PrecomputedPlateau, cutoff: u32| {
                *plateaus_match_cache.get_or_insert_with(|| {
                    precomputed_plateaus_identical(
                        leader_plateau,
                        &plateau,
                        luminance,
                        peer0_crit,
                        crit,
                        cutoff,
                        block_ranges,
                        width,
                        height,
                    )
                })
            };
            let mut map = if !has_possible_edge || (st.known_empty_map && st.history_only) {
                let elided = st.known_empty_map && has_possible_edge;
                if pos == 0 {
                    leader_elided = elided;
                }
                PrecomputedMap::ElidedEmpty { elided }
            } else if shared_peer && (!leader_elided || st.history_only) {
                PrecomputedMap::ShareLeader
            } else if rm_q_meta.map_ready
                && usize::from(st.key.least_pairs) >= LEAST_PAIRS
                && st.band.tile <= 32
                && scan::short_periods(&st.band)
                && let Some((change_i, dark_i, use_peer)) = rm_q_mode
                && let Some(lines) = worker.staging.bound_lines.as_mut()
            {
                if rm_q_has_any_strong_cand(lines, st.key.least_pairs, use_peer) {
                    if pos == 0 {
                        leader_rm_q_mode = Some((change_i, dark_i, use_peer));
                    }
                    // Stage-1 early `ShareLeader` bypass: when zero lanes across all 4 directions
                    // are `ambig` and every diverged lane (`peer_idx != u32::MAX`) has both
                    // `w_raw + 1 < min_edges` and `p_raw + 1 < min_edges` (conservative weak+strong
                    // threshold), Stage 0 and Stage 1 are guaranteed to have 100% identical chains
                    // across the entire frame -> skip Stage-1 `compact_planes`, `roles`, and `emit`!
                    let min_bypass_edges = if st.key.checkerboards_exempt {
                        2 * LEAST_PAIRS
                    } else {
                        2 * usize::from(st.key.least_pairs)
                    };
                    let early_share_bypass = if pos > 0
                        && pos < 16
                        && !pair_identical_match
                        && within_disagrees
                        && let Some(cutoff) = st.peer_cutoff
                        && st.key.least_pairs == leader.key.least_pairs
                        && st.key.checkerboards_exempt == leader.key.checkerboards_exempt
                        && st.band == leader.band
                        && st.history_only == leader.history_only
                        && matches!(
                            leader_rm_q_mode,
                            Some((lc, _, l_use_peer)) if lc == change_i && l_use_peer != use_peer
                        )
                        && let Some(leader_stage) = out_stages.first()
                        && !matches!(
                            leader_stage.map,
                            PrecomputedMap::Fallback | PrecomputedMap::ShareLeader
                        )
                        && plateaus_match_leader(&leader_stage.plateau, cutoff)
                    {
                        rm_q_diverged_lanes_below_min_edges(lines, min_bypass_edges)
                    } else {
                        false
                    };
                    if early_share_bypass {
                        post_agree_mask |= 1_u16 << pos;
                        #[cfg(test)]
                        {
                            bump_test_counter(&EARLY_SHARE_BYPASS_HITS);
                            bump_test_counter(&PRE_EMIT_SHARE_HITS);
                        }
                        PrecomputedMap::ShareLeader
                    } else {
                        let tiles = Tiles::new(st.band.tile, width, height);
                        let can_reuse_leader = pos > 0
                            && leader_compact_valid
                            && st.peer_cutoff.is_some()
                            && leader.key.least_pairs == st.key.least_pairs
                            && leader.band == st.band
                            && leader.key.checkerboards_exempt == st.key.checkerboards_exempt;
                        let follower_can_reuse = pos == 0
                            && stages[1..].iter().any(|f| {
                                if f.peer_cutoff.is_none()
                                    || f.key.least_pairs != st.key.least_pairs
                                    || f.band != st.band
                                    || f.key.checkerboards_exempt != st.key.checkerboards_exempt
                                {
                                    return false;
                                }
                                let f_crit = f.key.critical_difference;
                                if !f_crit.has_possible_edge(frame_min, frame_max)
                                    || (f.known_empty_map && f.history_only)
                                {
                                    return false;
                                }
                                let f_within_disagrees = f.peer_cutoff.is_some_and(|cutoff| {
                                    peer0_crit.can_disagree_within(
                                        f_crit,
                                        cutoff_min_for(cutoff),
                                        frame_max,
                                    )
                                });
                                let f_pair_identical = rm_q_meta.pair_identical
                                    && matches!(
                                        (crit_a, crit_b),
                                        (Some(ca), Some(cb))
                                            if (peer0_crit == ca && f_crit == cb)
                                                || (peer0_crit == cb && f_crit == ca)
                                    );
                                // When `f` will take `PrecomputedMap::ShareLeader` (either because
                                // `!f_within_disagrees` or `f_pair_identical`, and `f.history_only`
                                // allows sharing an elided leader), `f` will never enter
                                // `can_reuse_leader`, so Stage 0 can safely run `PresenceOnly`.
                                !(f.history_only && (!f_within_disagrees || f_pair_identical))
                            });
                        let follower_needs_exact_dropped = pos == 0
                            && st.history_only
                            && stages[1..].iter().any(|f| {
                                !f.history_only
                                    && f.peer_cutoff.is_some()
                                    && f.key.least_pairs == st.key.least_pairs
                                    && f.band == st.band
                                    && f.key.checkerboards_exempt == st.key.checkerboards_exempt
                                    && f.key
                                        .critical_difference
                                        .has_possible_edge(frame_min, frame_max)
                            });
                        let effective_history_only =
                            st.history_only && !follower_needs_exact_dropped;
                        let prune_history = |_: u64| false;
                        let mut reused_leader_unchanged = false;
                        lines.record_strong_runs = true;
                        let any_fine = if can_reuse_leader {
                            let peer_reuse_min =
                                st.peer_cutoff.and_then(|cutoff| {
                                    if crit.bright_state_contrast.is_some()
                                        || peer0_crit.bright_state_contrast.is_some()
                                    {
                                        return None;
                                    }
                                    cutoff.checked_add(crit.least_change_cd_m2.checked_mul(
                                        crate::photometry::LUMINANCE_UNITS_PER_CD_M2,
                                    )?)
                                });
                            worker.replay.peer_edge_cache.reset(lines);
                            worker.replay.dirty_tiles.clear();
                            worker.replay.dirty_tiles.resize(tiles.count(), false);
                            let _ = scan::compact_planes(
                                &mut worker.replay.compact,
                                width,
                                view,
                                crit,
                                &st.band,
                                &worker.replay.peer_edge_cache,
                                lines,
                                st.key.least_pairs,
                                st.key.checkerboards_exempt,
                                Some((
                                    &worker.replay.edge_cache,
                                    worker.replay.dirty_tiles.as_mut_slice(),
                                )),
                                Some(block_ranges),
                                peer_reuse_min,
                                Some(&mut worker.replay.fine_mask),
                                false,
                                effective_history_only
                                    .then_some(&prune_history as &dyn Fn(u64) -> bool),
                            );
                            let any_dirty = worker.replay.dirty_tiles.iter().any(|&d| d);
                            if any_dirty {
                                leader_compact_valid = false;
                                let tile_words = tiles.count().div_ceil(64);
                                if worker.replay.fine_mask.len() < tile_words {
                                    worker.replay.fine_mask.resize(tile_words, 0);
                                }
                                for (t, &is_dirty) in worker.replay.dirty_tiles.iter().enumerate() {
                                    if is_dirty {
                                        worker.replay.fine_mask[t >> 6] |= 1_u64 << (t & 63);
                                    }
                                }
                                worker.replay.fine_mask.iter().any(|&w| w != 0)
                            } else {
                                // Zero tiles changed in `compact_planes`: `worker.replay.compact`,
                                // `fine_mask`, and `surviving_tiles` are 100% unchanged from Stage 0.
                                reused_leader_unchanged = st.history_only == leader.history_only
                                    && leader_elided == effective_history_only;
                                if !reused_leader_unchanged {
                                    leader_compact_valid = false;
                                }
                                worker.replay.fine_mask.iter().any(|&w| w != 0)
                            }
                        } else if effective_history_only && !follower_can_reuse {
                            // On `history_only` frames with no follower able to reuse Stage-0
                            // compact planes, prune isolated incoherent tiles before weak passes
                            // via `PresenceOnly`, and mark `elided = true` so any non-`history_only`
                            // repeat re-scans.
                            worker.replay.edge_cache.reset(lines);
                            leader_compact_valid = false;
                            if pos == 0 {
                                leader_elided = true;
                            }
                            scan::compact_planes_presence_view(
                                &mut worker.replay.compact,
                                width,
                                view,
                                crit,
                                &st.band,
                                &worker.replay.edge_cache,
                                lines,
                                st.key.least_pairs,
                                st.key.checkerboards_exempt,
                                Some(block_ranges),
                                Some(&mut worker.replay.fine_mask),
                            )
                        } else {
                            worker.replay.edge_cache.reset(lines);
                            if pos == 0 && effective_history_only {
                                leader_elided = true;
                            }
                            let any_fine = scan::compact_planes(
                                &mut worker.replay.compact,
                                width,
                                view,
                                crit,
                                &st.band,
                                &worker.replay.edge_cache,
                                lines,
                                st.key.least_pairs,
                                st.key.checkerboards_exempt,
                                None,
                                Some(block_ranges),
                                None,
                                Some(&mut worker.replay.fine_mask),
                                false,
                                effective_history_only
                                    .then_some(&prune_history as &dyn Fn(u64) -> bool),
                            );
                            leader_compact_valid = pos == 0;
                            any_fine
                        };
                        if any_fine {
                            let rule = MapRule {
                                strong_pairs: st.key.least_pairs,
                                finest: st.band.finest,
                                checkerboards_exempt: st.key.checkerboards_exempt,
                                dot_pitch: None,
                            };
                            let elided = effective_history_only;
                            if pos == 0 {
                                leader_elided = elided;
                            }
                            let mut early_empty: Option<PrecomputedMap> = None;
                            let (roles, dropped, any_surviving, effective_elided) =
                                if reused_leader_unchanged
                                    && let Some(leader_stage) = out_stages.first()
                                {
                                    match &leader_stage.map {
                                        PrecomputedMap::Empty { dropped, elided } => {
                                            #[cfg(test)]
                                            bump_test_counter(&ZERO_DIRTY_ROLES_SKIP_HITS);
                                            early_empty = Some(PrecomputedMap::Empty {
                                                dropped: *dropped,
                                                elided: *elided,
                                            });
                                            (Vec::new(), *dropped, false, *elided)
                                        }
                                        PrecomputedMap::ElidedEmpty { elided } => {
                                            #[cfg(test)]
                                            bump_test_counter(&ZERO_DIRTY_ROLES_SKIP_HITS);
                                            early_empty = Some(PrecomputedMap::ElidedEmpty {
                                                elided: *elided,
                                            });
                                            (Vec::new(), Dropped::default(), false, *elided)
                                        }
                                        PrecomputedMap::ActiveFull {
                                            roles: l_roles,
                                            dropped: l_dropped,
                                            elided: l_elided,
                                            ..
                                        }
                                        | PrecomputedMap::ActiveBands {
                                            roles: l_roles,
                                            dropped: l_dropped,
                                            elided: l_elided,
                                            ..
                                        } => {
                                            #[cfg(test)]
                                            bump_test_counter(&ZERO_DIRTY_ROLES_SKIP_HITS);
                                            (l_roles.clone(), *l_dropped, true, *l_elided)
                                        }
                                        PrecomputedMap::ShareLeader | PrecomputedMap::Fallback => {
                                            let mut r = Vec::new();
                                            let (d, s) = frame_map::compact_roles_and_dropped(
                                                &worker.replay.compact,
                                                tiles,
                                                width,
                                                rule,
                                                &worker.replay.fine_mask,
                                                &mut r,
                                                &mut worker.replay.surviving_tiles,
                                                &mut worker.replay.map_scratch,
                                                false,
                                            );
                                            (r, d, s, elided)
                                        }
                                    }
                                } else if pos > 0
                                    && can_reuse_leader
                                    && leader_roles_valid
                                    && let Some(leader_stage) = out_stages.first()
                                {
                                    let tile_words = tiles.count().div_ceil(64);
                                    let mut r = match &leader_stage.map {
                                        PrecomputedMap::ActiveFull { roles: l_roles, .. }
                                        | PrecomputedMap::ActiveBands { roles: l_roles, .. } => {
                                            l_roles.clone()
                                        }
                                        _ => {
                                            worker.replay.surviving_tiles.resize(tile_words, 0);
                                            worker.replay.surviving_tiles.fill(0);
                                            vec![TileRole::Dropped; tiles.count()]
                                        }
                                    };
                                    let (d, s) = frame_map::compact_roles_and_dropped_incremental(
                                        &worker.replay.compact,
                                        tiles,
                                        width,
                                        rule,
                                        &worker.replay.dirty_tiles,
                                        &mut r,
                                        &mut worker.replay.surviving_tiles,
                                        leader_dropped,
                                        &mut worker.replay.map_scratch,
                                    );
                                    leader_roles_valid = false;
                                    #[cfg(test)]
                                    bump_test_counter(&INCREMENTAL_ROLES_HITS);
                                    (r, d, s, elided)
                                } else {
                                    let retain_tests = pos == 0 && follower_can_reuse;
                                    let mut r = Vec::new();
                                    let (d, s) = frame_map::compact_roles_and_dropped(
                                        &worker.replay.compact,
                                        tiles,
                                        width,
                                        rule,
                                        &worker.replay.fine_mask,
                                        &mut r,
                                        &mut worker.replay.surviving_tiles,
                                        &mut worker.replay.map_scratch,
                                        retain_tests,
                                    );
                                    if pos == 0 {
                                        leader_roles_valid = retain_tests;
                                        leader_dropped = d;
                                    }
                                    (r, d, s, elided)
                                };
                            if let Some(empty_map) = early_empty {
                                empty_map
                            } else if any_surviving {
                                if pos == 0 {
                                    leader_rm_q_mode = Some((change_i, dark_i, use_peer));
                                }
                                let next_band_mask =
                                    Self::band_mask_from_roles(&roles, tiles, height);
                                let can_diff_leader = pos > 0
                                    && pos < 16
                                    && !pair_identical_match
                                    && within_disagrees
                                    && st.peer_cutoff.is_some()
                                    && st.key.least_pairs == leader.key.least_pairs
                                    && st.key.checkerboards_exempt
                                        == leader.key.checkerboards_exempt
                                    && st.band == leader.band
                                    && matches!(leader_rm_q_mode, Some((lc, _, _)) if lc == change_i)
                                    && matches!(
                                        out_stages.first().map(|s| &s.map),
                                        Some(
                                            PrecomputedMap::ActiveFull { .. }
                                                | PrecomputedMap::ActiveBands { .. }
                                        )
                                    );
                                let diff_outcome = if can_diff_leader
                                    && let Some(leader_mode) = leader_rm_q_mode
                                    && let Some(leader_stage) = out_stages.first()
                                    && let PrecomputedMap::ActiveFull { roles: l_roles, .. }
                                    | PrecomputedMap::ActiveBands { roles: l_roles, .. } =
                                        &leader_stage.map
                                {
                                    Some(rm_q_collect_diff_tiles(
                                        lines,
                                        view,
                                        luminance,
                                        tiles,
                                        &st.band,
                                        rule.strong_pairs,
                                        width,
                                        height,
                                        leader_mode,
                                        (change_i, dark_i, use_peer),
                                        &worker.replay.surviving_tiles,
                                        l_roles,
                                        &mut worker.replay.checked_slots,
                                        &mut worker.replay.unchecked_surviving,
                                        &mut worker.replay.diff_emit_tiles,
                                    ))
                                } else {
                                    None
                                };
                                let leader_map = out_stages.first().and_then(|s| s.map.as_leader());
                                let diff_outcome = match (diff_outcome, leader_map) {
                                    (
                                        Some(DiffTilesOutcome::Exact { diff_count }),
                                        Some((leader_map, _)),
                                    ) => Some(DiffTilesOutcome::Exact {
                                        diff_count: diff_count
                                            + frame_map::add_tiles_whose_masked_pixels_differ(
                                                &worker.replay.compact,
                                                tiles,
                                                width,
                                                rule.finest,
                                                &worker.replay.surviving_tiles,
                                                leader_map,
                                                &mut worker.replay.diff_emit_tiles,
                                            ),
                                    }),
                                    (diff_outcome, _) => diff_outcome,
                                };
                                let pre_emit_share =
                                    if let Some(DiffTilesOutcome::Exact { diff_count: 0 }) =
                                        diff_outcome
                                        && st.history_only == leader.history_only
                                        && let Some(cutoff) = st.peer_cutoff
                                        && let Some(leader_stage) = out_stages.first()
                                        && let PrecomputedMap::ActiveFull {
                                            band_mask: l_bm,
                                            roles: l_roles,
                                            dropped: l_dropped,
                                            elided: l_elided,
                                            ..
                                        }
                                        | PrecomputedMap::ActiveBands {
                                            band_mask: l_bm,
                                            roles: l_roles,
                                            dropped: l_dropped,
                                            elided: l_elided,
                                            ..
                                        } = &leader_stage.map
                                        && next_band_mask == *l_bm
                                        && (st.history_only
                                            || (dropped == *l_dropped
                                                && effective_elided == *l_elided))
                                        && roles.as_slice() == l_roles.as_slice()
                                        && plateaus_match_leader(&leader_stage.plateau, cutoff)
                                    {
                                        let mark_elided = st.history_only
                                            && (dropped != *l_dropped
                                                || effective_elided != *l_elided);
                                        Some(mark_elided)
                                    } else {
                                        None
                                    };
                                if let Some(mark_elided) = pre_emit_share {
                                    if mark_elided
                                        && let Some(leader_stage) = out_stages.first_mut()
                                    {
                                        mark_precomputed_map_elided(&mut leader_stage.map);
                                        leader_elided = true;
                                    }
                                    post_agree_mask |= 1_u16 << pos;
                                    #[cfg(test)]
                                    bump_test_counter(&PRE_EMIT_SHARE_HITS);
                                    PrecomputedMap::ShareLeader
                                } else {
                                    let active_band_count = (next_band_mask[0].count_ones()
                                        + next_band_mask[1].count_ones())
                                        as usize;
                                    let use_full = num_bands > 128
                                        || if map_pool.is_some() {
                                            active_band_count.saturating_mul(2) >= num_bands
                                        } else {
                                            active_band_count.saturating_mul(4)
                                                >= num_bands.saturating_mul(3)
                                        };
                                    if let Some(DiffTilesOutcome::Exact { diff_count }) =
                                        diff_outcome
                                        && let Some((leader_map_ref, l_roles)) =
                                            out_stages.first().and_then(|s| s.map.as_leader())
                                    {
                                        let tile_words = tiles.count().div_ceil(64);
                                        worker.replay.clear_tiles.resize(tile_words, 0);
                                        worker.replay.clear_tiles[..tile_words].copy_from_slice(
                                            &worker.replay.diff_emit_tiles[..tile_words],
                                        );
                                        if roles.as_slice() != l_roles {
                                            for (t, (&lr, &sr)) in
                                                l_roles.iter().zip(roles.iter()).enumerate()
                                            {
                                                if lr != TileRole::Dropped
                                                    && sr == TileRole::Dropped
                                                {
                                                    worker.replay.clear_tiles[t >> 6] |=
                                                        1_u64 << (t & 63);
                                                }
                                            }
                                        }
                                        #[cfg(test)]
                                        bump_test_counter(&DIFF_EMIT_HITS);
                                        if use_full {
                                            let (mut full_map, prev_dirty) = map_pool.map_or_else(
                                                || {
                                                    (
                                                        vec![MapPixel::default(); luminance.len()],
                                                        [0; 2],
                                                    )
                                                },
                                                |pool| pool.take_full(luminance.len()),
                                            );
                                            frame_map::emit_surviving_map_diff_from_leader_full(
                                                lines,
                                                &worker.replay.compact,
                                                view,
                                                luminance,
                                                width,
                                                height,
                                                tiles,
                                                &st.band,
                                                rule,
                                                (change_i, dark_i, use_peer),
                                                leader_map_ref,
                                                &worker.replay.clear_tiles,
                                                &worker.replay.diff_emit_tiles,
                                                diff_count > 0,
                                                prev_dirty,
                                                next_band_mask,
                                                &mut full_map,
                                                &mut worker.replay.map_scratch,
                                            );
                                            PrecomputedMap::ActiveFull {
                                                band_mask: next_band_mask,
                                                map: full_map,
                                                roles,
                                                dropped,
                                                elided: effective_elided,
                                            }
                                        } else {
                                            let mut active_bands = map_pool
                                                .map_or_else(Vec::new, MapBufferPool::take_compact);
                                            frame_map::emit_surviving_bands_diff_from_leader_into(
                                                lines,
                                                &worker.replay.compact,
                                                view,
                                                luminance,
                                                width,
                                                height,
                                                tiles,
                                                &st.band,
                                                rule,
                                                (change_i, dark_i, use_peer),
                                                leader_map_ref,
                                                &worker.replay.clear_tiles,
                                                &worker.replay.diff_emit_tiles,
                                                diff_count > 0,
                                                next_band_mask,
                                                &mut active_bands,
                                                &mut worker.replay.map_scratch,
                                            );
                                            PrecomputedMap::ActiveBands {
                                                band_mask: next_band_mask,
                                                active_bands,
                                                roles,
                                                dropped,
                                                elided: effective_elided,
                                            }
                                        }
                                    } else if use_full {
                                        let (mut full_map, prev_dirty) = map_pool.map_or_else(
                                            || (vec![MapPixel::default(); luminance.len()], [0; 2]),
                                            |pool| pool.take_full(luminance.len()),
                                        );
                                        frame_map::emit_surviving_map_from_rm_q(
                                            lines,
                                            &worker.replay.compact,
                                            view,
                                            luminance,
                                            width,
                                            height,
                                            tiles,
                                            &st.band,
                                            rule,
                                            (change_i, dark_i, use_peer),
                                            &worker.replay.surviving_tiles,
                                            prev_dirty,
                                            next_band_mask,
                                            &mut full_map,
                                            &mut worker.replay.map_scratch,
                                        );
                                        PrecomputedMap::ActiveFull {
                                            band_mask: next_band_mask,
                                            map: full_map,
                                            roles,
                                            dropped,
                                            elided: effective_elided,
                                        }
                                    } else {
                                        let mut active_bands = map_pool
                                            .map_or_else(Vec::new, MapBufferPool::take_compact);
                                        frame_map::emit_surviving_bands_from_rm_q_into(
                                            lines,
                                            &worker.replay.compact,
                                            view,
                                            luminance,
                                            width,
                                            height,
                                            tiles,
                                            &st.band,
                                            rule,
                                            (change_i, dark_i, use_peer),
                                            &worker.replay.surviving_tiles,
                                            next_band_mask,
                                            &mut active_bands,
                                            &mut worker.replay.map_scratch,
                                        );
                                        PrecomputedMap::ActiveBands {
                                            band_mask: next_band_mask,
                                            active_bands,
                                            roles,
                                            dropped,
                                            elided: effective_elided,
                                        }
                                    }
                                }
                            } else if st.history_only {
                                PrecomputedMap::ElidedEmpty { elided: true }
                            } else {
                                PrecomputedMap::Empty {
                                    dropped,
                                    elided: effective_elided,
                                }
                            }
                        } else if st.history_only {
                            PrecomputedMap::ElidedEmpty { elided: true }
                        } else {
                            PrecomputedMap::Empty {
                                dropped: Dropped::default(),
                                elided: false,
                            }
                        }
                    }
                } else {
                    PrecomputedMap::Empty {
                        dropped: Dropped::default(),
                        elided: false,
                    }
                }
            } else {
                PrecomputedMap::Fallback
            };
            // Post-map & post-plateau identical sync preservation: when `rm_q.pair_identical` was
            // `false` (e.g. a bright specular bump >= 180 cd/m^2) yet surviving maps and plateaus
            // for leader and follower are 100% identical, preserve peer sync (`post_agree_mask`)
            // and recycle the redundant follower map buffer immediately.
            if pos > 0
                && pos < 16
                && !matches!(map, PrecomputedMap::ShareLeader)
                && !pair_identical_match
                && within_disagrees
                && let Some(cutoff) = st.peer_cutoff
                && st.key.least_pairs == leader.key.least_pairs
                && st.key.checkerboards_exempt == leader.key.checkerboards_exempt
                && st.band == leader.band
                && st.history_only == leader.history_only
                && let Some(leader_stage) = out_stages.first_mut()
                && precomputed_maps_identical(
                    &leader_stage.map,
                    &map,
                    width,
                    height,
                    st.history_only,
                )
                && plateaus_match_leader(&leader_stage.plateau, cutoff)
            {
                if st.history_only
                    && !precomputed_maps_identical(&leader_stage.map, &map, width, height, false)
                {
                    mark_precomputed_map_elided(&mut leader_stage.map);
                    leader_elided = true;
                }
                post_agree_mask |= 1_u16 << pos;
                if let Some(pool) = map_pool {
                    match map {
                        PrecomputedMap::ActiveFull { band_mask, map, .. } => {
                            pool.put_full(map, band_mask);
                        }
                        PrecomputedMap::ActiveBands { active_bands, .. } => {
                            pool.put_compact(active_bands);
                        }
                        _ => {}
                    }
                }
                map = PrecomputedMap::ShareLeader;
            }
            out_stages.push(PrecomputedStage { map, plateau });
        }
        PrecomputedGroup {
            pair_identical: rm_q_meta.pair_identical,
            post_agree_mask,
            crit_a,
            crit_b,
            stages: out_stages,
        }
    }

    /// Type-erased wrapper around [`Self::precompute_group_rm_q`] for cross-module pipelined
    /// replay batches without changing `crate::pattern` re-exports.
    #[expect(
        clippy::too_many_arguments,
        reason = "forwards directly to precompute_group_rm_q"
    )]
    pub(crate) fn precompute_group_rm_q_opaque(
        stages: &[PrecomputedStageSpec],
        luminance: &[u32],
        lum_q_ok: bool,
        block_ranges: &[(u32, u32)],
        width: usize,
        range: (u32, u32),
        cutoff_mins: &[(u32, Option<u32>)],
        worker: &mut ReplayBatchWorkerScratch,
        map_pool: Option<&MapBufferPool>,
    ) -> Box<dyn core::any::Any + Send> {
        Box::new(Self::precompute_group_rm_q(
            stages,
            luminance,
            lum_q_ok,
            block_ranges,
            width,
            range,
            cutoff_mins,
            worker,
            map_pool,
        ))
    }

    /// Returns any pooled `MapPixel` buffers inside an unconsumed opaque [`PrecomputedGroup`]
    /// back into `map_pool`.
    pub(crate) fn recycle_precomputed_group_opaque(
        opaque: Box<dyn core::any::Any + Send>,
        map_pool: &MapBufferPool,
    ) {
        if let Ok(gp) = opaque.downcast::<PrecomputedGroup>() {
            for st in gp.stages {
                match st.map {
                    PrecomputedMap::ActiveFull { band_mask, map, .. } => {
                        map_pool.put_full(map, band_mask);
                    }
                    PrecomputedMap::ActiveBands { active_bands, .. } => {
                        map_pool.put_compact(active_bands);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Reads `(pair_identical, post_agree_mask, crit_a, crit_b)` from an opaque [`PrecomputedGroup`].
    pub(crate) fn precomputed_group_meta(
        opaque: &(dyn core::any::Any + Send),
    ) -> (
        bool,
        u16,
        Option<CriticalDifference>,
        Option<CriticalDifference>,
    ) {
        let gp = opaque
            .downcast_ref::<PrecomputedGroup>()
            .expect("opaque precomputed group matches PrecomputedGroup");
        (gp.pair_identical, gp.post_agree_mask, gp.crit_a, gp.crit_b)
    }

    /// Whether stage `pos` inside an opaque [`PrecomputedGroup`] is self-contained (neither
    /// `ShareLeader` nor `Fallback`), allowing Phase 2 to execute it concurrently with its leader.
    pub(crate) fn precomputed_group_can_split_stage(
        opaque: &(dyn core::any::Any + Send),
        pos: usize,
    ) -> bool {
        let gp = opaque
            .downcast_ref::<PrecomputedGroup>()
            .expect("opaque precomputed group matches PrecomputedGroup");
        gp.stages.get(pos).is_some_and(|st| {
            !matches!(
                st.map,
                PrecomputedMap::ShareLeader | PrecomputedMap::Fallback
            )
        })
    }

    /// Extracts stage `pos` from an opaque [`PrecomputedGroup`] into a standalone single-stage
    /// opaque [`PrecomputedGroup`] for concurrent Phase-2 execution.
    pub(crate) fn take_precomputed_stage_opaque(
        opaque: &mut (dyn core::any::Any + Send),
        pos: usize,
    ) -> Option<Box<dyn core::any::Any + Send>> {
        let gp = opaque
            .downcast_mut::<PrecomputedGroup>()
            .expect("opaque precomputed group matches PrecomputedGroup");
        let slot = gp.stages.get_mut(pos)?;
        let stage = core::mem::replace(
            slot,
            PrecomputedStage {
                map: PrecomputedMap::Fallback,
                plateau: PrecomputedPlateau::Fallback,
            },
        );
        Some(Box::new(PrecomputedGroup {
            pair_identical: false,
            post_agree_mask: 0,
            crit_a: None,
            crit_b: None,
            stages: vec![stage],
        }))
    }

    /// Fused `lum_q`-gated exact witness for one photometry group of stages.
    ///
    /// Uses [`Self::pre_scan_group_rm_q`] once per group (sharing BT.1886 peer pairs when
    /// `frame_max >= cutoff`) and immediately returns `false` whenever `!rm_q_has_any_strong_cand`.
    /// Whenever `rm_q` reports `>= 1` candidate (or is ineligible, e.g. HDR / dot projection),
    /// verifies with exact `compact_planes_witness_view` + `compact_has_any_pattern` (or
    /// `has_any_pattern_pixel_with_blocks`) so every boolean is 100% bit-identical to
    /// [`has_any_pattern_pixel_with_blocks`].
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "group-level lum_q-gated exact witness reusing worker scratch and shared rm_q"
    )]
    pub(crate) fn witness_group_rm_q(
        stages: &[WitnessStageSpec],
        need_mask: u16,
        luminance: &[u32],
        lum_q_ok: bool,
        block_ranges: &[(u32, u32)],
        width: usize,
        (frame_min, frame_max): (u32, u32),
        cutoff_mins: &[(u32, Option<u32>)],
        worker: &mut ReplayBatchWorkerScratch,
        local_bands: &Bands,
    ) -> Vec<(usize, bool)> {
        if need_mask == 0 || stages.is_empty() || width == 0 || luminance.is_empty() {
            return Vec::new();
        }
        let Some(first_needed) = stages
            .iter()
            .find(|st| st.stage_index < 16 && (need_mask & (1_u16 << st.stage_index)) != 0)
        else {
            return Vec::new();
        };
        let height = luminance.len() / width;
        let lum_q = lum_q_ok.then_some(worker.lum_q.as_slice());
        let cutoff_min_for = |cutoff: u32| -> Option<u32> {
            if let Some(&(_, m)) = cutoff_mins.iter().find(|&&(c, _)| c == cutoff) {
                m
            } else {
                (frame_max >= cutoff).then_some(cutoff)
            }
        };
        let mut crit_a: Option<CriticalDifference> = None;
        let mut crit_b: Option<CriticalDifference> = None;
        let mut too_many_crits = false;
        let mut min_least = u8::MAX;
        let mut cb_any = false;
        for (pos, st) in stages.iter().enumerate() {
            if st.stage_index >= 16 || (need_mask & (1_u16 << st.stage_index)) == 0 {
                continue;
            }
            let crit = st.key.critical_difference;
            if frame_min > frame_max || !crit.has_possible_edge(frame_min, frame_max) {
                continue;
            }
            let peer_spec = st.peer.and_then(|(peer_idx, cutoff)| {
                stages[..pos]
                    .iter()
                    .find(|p| {
                        p.stage_index == peer_idx
                            && (need_mask & (1_u16 << p.stage_index)) != 0
                            && p.key.least_pairs == st.key.least_pairs
                            && p.key.checkerboards_exempt == st.key.checkerboards_exempt
                            && p.band == st.band
                    })
                    .map(|p| (p, cutoff))
            });
            let eff_crit = if let Some((peer_st, cutoff)) = peer_spec
                && !peer_st.key.critical_difference.can_disagree_within(
                    crit,
                    cutoff_min_for(cutoff),
                    frame_max,
                ) {
                peer_st.key.critical_difference
            } else {
                crit
            };
            min_least = min_least.min(st.key.least_pairs);
            cb_any |= st.key.checkerboards_exempt;
            match crit_a {
                None => crit_a = Some(eff_crit),
                Some(ca) if ca == eff_crit => {}
                Some(_) => match crit_b {
                    None => crit_b = Some(eff_crit),
                    Some(cb) if cb == eff_crit => {}
                    Some(_) => too_many_crits = true,
                },
            }
        }
        let rm_q_meta = if !too_many_crits && let Some(ca) = crit_a {
            Self::pre_scan_group_rm_q(
                luminance,
                lum_q,
                Some(block_ranges),
                width,
                frame_max,
                &first_needed.band,
                ca,
                crit_b,
                min_least,
                cb_any,
                true,
                &mut worker.staging,
            )
        } else {
            Self::empty_group_rm_q()
        };
        let view = PlaneView {
            oracle: ExactLuminance::Plane(luminance),
            plane_q: lum_q,
        };
        let (plane_ptr, plane_is_q) = view.cache_key();
        let mut computed: [Option<bool>; 16] = [None; 16];
        let mut out = Vec::with_capacity(stages.len());
        for (pos, st) in stages.iter().enumerate() {
            if st.stage_index >= 16 || (need_mask & (1_u16 << st.stage_index)) == 0 {
                continue;
            }
            let crit = st.key.critical_difference;
            let found = if frame_min > frame_max || !crit.has_possible_edge(frame_min, frame_max) {
                false
            } else {
                let peer_match = st.peer.and_then(|(peer_idx, cutoff)| {
                    stages[..pos].iter().enumerate().find_map(|(p_pos, p)| {
                        if p.stage_index != peer_idx
                            || p.key.least_pairs != st.key.least_pairs
                            || p.key.checkerboards_exempt != st.key.checkerboards_exempt
                            || p.band != st.band
                        {
                            return None;
                        }
                        let peer_val = computed[p_pos]?;
                        let peer_crit = p.key.critical_difference;
                        let within_disagrees =
                            peer_crit.can_disagree_within(crit, cutoff_min_for(cutoff), frame_max);
                        let pair_identical_match = rm_q_meta.pair_identical
                            && matches!(
                                (crit_a, crit_b),
                                (Some(ca), Some(cb))
                                    if (peer_crit == ca && crit == cb)
                                        || (peer_crit == cb && crit == ca)
                            );
                        (!within_disagrees || pair_identical_match).then_some(peer_val)
                    })
                });
                if let Some(peer_val) = peer_match {
                    peer_val
                } else {
                    let rm_q_use_peer: Option<bool> = if rm_q_meta.map_ready
                        && st.band == first_needed.band
                        && usize::from(st.key.least_pairs) >= LEAST_PAIRS
                        && st.band.tile <= 32
                        && scan::short_periods(&st.band)
                        && let Some(lines) = worker.staging.bound_lines.as_ref()
                        && let Some((change, dark)) = scan::absolute_only(crit)
                    {
                        let rm_q = lines.rm_q();
                        let hdr_ok = rm_q.valid_plane_ptr == plane_ptr
                            && rm_q.valid_plane_is_q == plane_is_q
                            && rm_q.valid_plane_len == luminance.len()
                            && rm_q.valid_width == width
                            && rm_q.valid_change == change;
                        if hdr_ok && dark == rm_q.valid_wide_dark {
                            Some(false)
                        } else if hdr_ok && rm_q.valid_has_peer && dark == rm_q.valid_peer_dark {
                            Some(true)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(use_peer) = rm_q_use_peer
                        && let Some(lines) = worker.staging.bound_lines.as_mut()
                    {
                        if rm_q_has_any_strong_cand(lines, st.key.least_pairs, use_peer) {
                            worker.replay.edge_cache.reset(lines);
                            let any_fine = scan::compact_planes_witness_view(
                                &mut worker.replay.compact,
                                width,
                                view,
                                crit,
                                &st.band,
                                &worker.replay.edge_cache,
                                lines,
                                st.key.least_pairs,
                                st.key.checkerboards_exempt,
                                Some(block_ranges),
                                Some(&mut worker.replay.fine_mask),
                            );
                            if any_fine {
                                let tiles = Tiles::new(st.band.tile, width, height);
                                let rule = MapRule {
                                    strong_pairs: st.key.least_pairs,
                                    finest: st.band.finest,
                                    checkerboards_exempt: st.key.checkerboards_exempt,
                                    dot_pitch: None,
                                };
                                frame_map::compact_has_any_pattern(
                                    &worker.replay.compact,
                                    tiles,
                                    width,
                                    rule,
                                    &worker.replay.fine_mask,
                                )
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else {
                        let scratch = worker
                            .staging
                            .witness_scratch
                            .get_or_insert_with(Default::default);
                        has_any_pattern_pixel_with_blocks(
                            luminance,
                            width,
                            (frame_min, frame_max),
                            Some(block_ranges),
                            crit,
                            &st.band,
                            st.key.least_pairs,
                            st.key.checkerboards_exempt,
                            local_bands,
                            scratch,
                        )
                    }
                }
            };
            if pos < computed.len() {
                computed[pos] = Some(found);
            }
            out.push((st.stage_index, found));
        }
        out
    }

    /// Whether the most recently scanned frame elided `scan_map` via `known_empty_map`.
    pub(crate) fn last_map_elided(&self) -> bool {
        self.last_map_elided
    }

    /// Whether this detector will reuse its previous frame map on the current frame.
    pub(crate) fn will_reuse_map(&self, number: u32, same_luminance_as_before: bool) -> bool {
        same_luminance_as_before && number > 1 && (!self.last_map_elided || self.history_only)
    }

    /// Pre-scans `rm_q` ONCE for a photometry group (single stage `PAIR = false` or diverging
    /// peer pair `PAIR = true`). When `need_diags` is `false` (only `PlateauMotion` needs scanning),
    /// skips diagonal directions (`DR`/`DL`) for maximum speed.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "group-level fused rm_q pre-scan over shared raw luminance, optional lum_q/blocks and peer limits"
    )]
    pub(crate) fn pre_scan_group_rm_q(
        luminance: &[u32],
        lum_q: Option<&[i16]>,
        block_ranges: Option<&[(u32, u32)]>,
        width: usize,
        frame_max: u32,
        band: &Band,
        crit_a: CriticalDifference,
        crit_b: Option<CriticalDifference>,
        least: u8,
        checkerboards_exempt_any: bool,
        need_diags: bool,
        staging: &mut Staging,
    ) -> GroupRmQ {
        let plane_len = luminance.len();
        if width == 0 || plane_len == 0 {
            return GroupRmQ::default();
        }
        let height = plane_len / width;
        if width < BAND_ROWS || height < BAND_ROWS {
            return GroupRmQ::default();
        }
        let sdr_lum = frame_max < (255_u32 << 16);
        if !sdr_lum || i32::try_from(frame_max).is_err() {
            return GroupRmQ::default();
        }
        let Some((change_a, dark_a)) = scan::absolute_only(crit_a) else {
            return GroupRmQ::default();
        };
        if i32::try_from(change_a).is_err() {
            return GroupRmQ::default();
        }
        let (wide_dark, peer_dark, wide_crit, has_peer) = if let Some(cb) = crit_b {
            let Some((change_b, dark_b)) = scan::absolute_only(cb) else {
                return GroupRmQ::default();
            };
            if change_a != change_b {
                return GroupRmQ::default();
            }
            if dark_b >= dark_a {
                (dark_b, dark_a, cb, true)
            } else {
                (dark_a, dark_b, crit_a, true)
            }
        } else {
            (dark_a, dark_a, crit_a, false)
        };
        let Some(ql) = FastLaneLimitsQ::try_new(
            FastLaneLimits::new(
                change_a,
                wide_dark,
                if has_peer { peer_dark } else { u32::MAX },
            ),
            width,
            height,
            sdr_lum,
        ) else {
            return GroupRmQ::default();
        };
        let view = PlaneView {
            oracle: ExactLuminance::Plane(luminance),
            plane_q: lum_q,
        };
        let no_projection = if need_diags {
            if Projection::find_view(view, width, band, block_ranges).is_some() {
                return GroupRmQ::default();
            }
            true
        } else {
            false
        };
        if !staging
            .bound_lines
            .as_ref()
            .is_some_and(|l| l.width == width && l.height == height)
        {
            staging.bound_lines = Some(BoundLines::new(width, height));
        }
        let lines = staging
            .bound_lines
            .as_mut()
            .expect("bound lines initialized");
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        // Rows & Columns always use min_interior = 2 (< 2 * LEAST_PAIRS + 1 = 5), proving any
        // skipped group has edge_ub < 2 (0 plateau runs AND 0 chains).
        let min_interior_rc = 2_usize;
        let min_edges_diag = if checkerboards_exempt_any {
            2 * LEAST_PAIRS
        } else {
            2 * usize::from(least.max(2))
        };
        let min_interior_diag = min_edges_diag.saturating_sub(2);
        let mut groups: [Vec<bool>; 4] = Default::default();
        let mut any_dir = [false; 4];
        for dir in DIRECTIONS {
            let di = dir.index();
            let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
            if di >= 2 && !need_diags {
                groups[di] = vec![false; gcount];
                continue;
            }
            let min_int = if di < 2 {
                min_interior_rc
            } else {
                min_interior_diag
            };
            let mut m = Vec::with_capacity(gcount);
            for (gi, _) in lines.all[di].chunks(BAND_ROWS).enumerate() {
                let need = match block_ranges {
                    None => true,
                    Some(ranges) => {
                        let ub = match dir {
                            Direction::Rows => {
                                scan::block_row_edge_ub(ranges, width, block_cols, gi, wide_crit)
                            }
                            Direction::Columns => scan::block_col_edge_ub(
                                ranges, height, block_cols, block_rows, gi, wide_crit,
                            ),
                            Direction::DownRight | Direction::DownLeft => scan::diag_group_edge_ub(
                                &lines.spans[di][gi],
                                ranges,
                                block_cols,
                                wide_crit,
                            ),
                        };
                        ub >= min_int
                    }
                };
                if need {
                    any_dir[di] = true;
                }
                m.push(need);
            }
            groups[di] = m;
        }
        let (plane_ptr, plane_is_q) = view.cache_key();
        {
            let rm_q = lines.rm_q_mut();
            rm_q.valid_plane_ptr = plane_ptr;
            rm_q.valid_plane_is_q = plane_is_q;
            rm_q.valid_plane_len = plane_len;
            rm_q.valid_width = width;
            rm_q.valid_change = change_a;
            rm_q.valid_wide_dark = wide_dark;
            rm_q.valid_peer_dark = peer_dark;
            rm_q.valid_has_peer = has_peer;
            rm_q.valid_least = 0;
            for (dst, src) in rm_q.valid_groups.iter_mut().zip(&groups) {
                dst.clone_from(src);
            }
        }
        if any_dir.iter().any(|&v| v) {
            if has_peer {
                scan_q::scan_all4_full_q::<true>(
                    view,
                    width,
                    height,
                    ql,
                    block_ranges,
                    block_cols,
                    any_dir[0],
                    any_dir[1],
                    any_dir[2],
                    any_dir[3],
                    &groups[0],
                    &groups[1],
                    &groups[2],
                    &groups[3],
                    false,
                    lines.rm_q_mut(),
                );
            } else {
                scan_q::scan_all4_full_q::<false>(
                    view,
                    width,
                    height,
                    ql,
                    block_ranges,
                    block_cols,
                    any_dir[0],
                    any_dir[1],
                    any_dir[2],
                    any_dir[3],
                    &groups[0],
                    &groups[1],
                    &groups[2],
                    &groups[3],
                    false,
                    lines.rm_q_mut(),
                );
            }
        } else {
            lines.rm_q_mut().peer_used = 0;
        }
        let pair_identical = has_peer && need_diags && lines.rm_q_pair_identical();
        GroupRmQ {
            ready: true,
            map_ready: need_diags && no_projection,
            pair_identical,
        }
    }

    /// Asks for the pixels with `pairs` or more to be counted apart.
    pub(crate) fn ask_for(&mut self, pairs: u8) {
        if !self.pairs.contains(&pairs) {
            self.area_cutoff = None;
            self.pairs.push(pairs);
            self.pairs.sort_unstable();
        }
    }

    /// A repeat also establishes that the pending frame was the first picture of this hold.
    pub(crate) fn repeat(&mut self, number: u32, plane: &[u32]) {
        self.hold
            .repeat(number, plane, self.width, self.key, &self.band, &self.pairs);
    }

    /// Copies `stillness` and `plateau` from `peer` when within-frame luminance
    /// ranges first diverge after detachment.
    pub(crate) fn sync_stillness_and_plateau_from(&mut self, peer: &Self) {
        self.stillness = peer.stillness.clone();
        self.plateau = peer.plateau.clone();
    }

    /// Outcome of watching a motion-synced peer critical difference during `peer`'s most recent scan.
    pub(crate) fn last_motion_peer_diverge(&self) -> &MotionPeerDiverge {
        static NONE: MotionPeerDiverge = MotionPeerDiverge::None;
        self.motion
            .as_ref()
            .map_or(&NONE, MotionWindow::last_peer_diverge)
    }

    /// Adopts `peer`'s pending measurement and non-empty frame marker on a frame where
    /// `synced_motion_with_peer` held with zero motion/level divergence (0.0 ms Phase-2 elision).
    pub(crate) fn sync_frame_from_peer_elided(&mut self, peer: &Self) {
        self.pending = peer.pending;
        self.last_non_empty_frame = peer.last_non_empty_frame;
        self.area_cutoff = None;
    }

    /// Lazily clones all frame-map, presence, motion, and optionally `stillness`/`plateau` state
    /// from `peer` on the first frame where `synced_motion_with_peer` detaches.
    pub(crate) fn sync_all_from_peer(&mut self, peer: &Self, include_stillness_and_plateau: bool) {
        self.map = Arc::clone(&peer.map);
        self.before = Arc::clone(&peer.before);
        self.band_has_map = peer.band_has_map;
        self.band_has_before = peer.band_has_before;
        self.roles.clone_from(&peer.roles);
        self.before_roles.clone_from(&peer.before_roles);
        self.projection = peer.projection;
        self.both_maps_empty = peer.both_maps_empty;
        self.map_is_empty = peer.map_is_empty;
        self.last_dropped = peer.last_dropped;
        self.last_map_elided = peer.last_map_elided;
        if self.last_non_empty_frame != 0
            || peer.last_non_empty_frame != 0
            || self.motion.is_some()
            || peer.motion.is_some()
        {
            self.first.clone_from(&peer.first);
            self.last.clone_from(&peer.last);
        }
        self.last_non_empty_frame = peer.last_non_empty_frame;
        self.motion.clone_from(&peer.motion);
        self.classes.clone_from(&peer.classes);
        self.area_cutoff = None;
        if include_stillness_and_plateau {
            self.stillness.clone_from(&peer.stillness);
            self.plateau.clone_from(&peer.plateau);
        }
    }

    /// Detaches `synced_motion_with_peer` after `peer` just pushed frame `number` via non-repeat
    /// `count_band` and reported [`MotionPeerDiverge::CountBand`]. Keeps `stillness`/`plateau`
    /// synced with `peer` and recomputes ONLY this detector's pulse tracks, `PULSED` counts, and
    /// `classes` from `staging.tracks.0` (exact pre-frame tracks).
    pub(crate) fn detach_motion_after_count_band(
        &mut self,
        peer: &Self,
        number: u32,
        luminance: &[u32],
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
    ) {
        self.sync_all_from_peer(peer, false);
        let pattern_plane = self.projection.map_or(luminance, |projection| {
            projection.apply(luminance, bands, &mut staging.dot_rows)
        });
        let window_from = timeline.oldest_within(number, super::motion::WINDOW);
        let planes = Planes {
            before: (number > 1).then_some(self.before.as_slice()),
            now: self.map.as_slice(),
            last_and_gap: None,
            luminance: pattern_plane,
            width: self.width,
            critical: self.key.critical_difference,
        };
        let classes_changed = if let Some(motion) = self.motion.as_mut() {
            motion.recompute_tracks_and_pulses_from_carried(
                number,
                planes,
                window_from,
                &staging.tracks,
                bands,
                Some(self.band_has_map),
            );
            !self.history_only && motion.classes(peer.stillness.still(), &mut self.classes)
        } else {
            false
        };
        self.pending = Some(Pending {
            number,
            dropped: self.last_dropped,
            classes_changed,
        });
    }

    /// Detaches `synced_motion_with_peer` after `peer` just pushed first-repeat frame `number`
    /// and reported [`MotionPeerDiverge::SettleRepeat`]. Restores `NO_LEVEL` on `no_level_pixels`,
    /// re-settles under this detector's critical difference, and updates `classes`.
    pub(crate) fn detach_motion_after_settle_repeat(
        &mut self,
        peer: &Self,
        number: u32,
        luminance: &[u32],
        bands: &Bands,
        staging: &mut Staging,
        no_level_pixels: &[usize],
    ) {
        self.sync_all_from_peer(peer, false);
        let pattern_plane = self.projection.map_or(luminance, |projection| {
            projection.apply(luminance, bands, &mut staging.dot_rows)
        });
        let planes = Planes {
            before: (number > 1).then_some(self.map.as_slice()),
            now: self.map.as_slice(),
            last_and_gap: None,
            luminance: pattern_plane,
            width: self.width,
            critical: self.key.critical_difference,
        };
        let classes_changed = if let Some(motion) = self.motion.as_mut() {
            motion.resync_settle_repeat_from_pixels(planes, no_level_pixels, bands);
            !self.history_only && motion.classes(peer.stillness.still(), &mut self.classes)
        } else {
            false
        };
        self.pending = Some(Pending {
            number,
            dropped: self.last_dropped,
            classes_changed,
        });
    }

    /// Returns whether this detector's full presence + motion + stillness + plateau state are
    /// observably identical to `peer`, allowing `synced_motion_with_peer` to be (re-)enabled.
    pub(crate) fn can_resync_motion_with(
        &self,
        peer: &Self,
        timeline: Option<&Timeline>,
        number: u32,
    ) -> bool {
        if !self.can_resync_stillness_and_plateau_with(peer)
            || self.last_map_elided != peer.last_map_elided
            || self.last_dropped != peer.last_dropped
            || self.projection != peer.projection
        {
            return false;
        }
        match (&self.motion, &peer.motion) {
            (None, None) => self.last_non_empty_frame == 0 && peer.last_non_empty_frame == 0,
            (Some(a), Some(b)) => {
                let Some(tl) = timeline else {
                    return false;
                };
                if number == 0 {
                    return false;
                }
                let gap_from = tl.oldest_within(number, self.key.time_on_screen);
                let oldest_motion = tl.oldest_within(number, super::motion::WINDOW);
                self.last_non_empty_frame + 1 < gap_from
                    && peer.last_non_empty_frame + 1 < gap_from
                    && self.last_non_empty_frame < oldest_motion
                    && peer.last_non_empty_frame < oldest_motion
                    && a.can_resync_with(b, oldest_motion, number)
            }
            _ => false,
        }
    }

    /// Returns whether this detector's `stillness` and `plateau` state are both empty and match
    /// `peer` (including any active trial reference state), allowing `synced_with_peer` to be
    /// re-enabled with 100% bit-exactness.
    pub(crate) fn can_resync_stillness_and_plateau_with(&self, peer: &Self) -> bool {
        self.map_is_empty
            && peer.map_is_empty
            && self.stillness.is_empty()
            && peer.stillness.is_empty()
            && !self.plateau.has_any_runs
            && !peer.plateau.has_any_runs
            && match (&self.trial, &peer.trial) {
                (None, None) => true,
                (Some(a), Some(b)) => a.allows_peer_resync(b),
                _ => false,
            }
    }

    /// Materializes deferred `plateau.claim` writes before reading [`Self::plateau_claims`].
    pub(crate) fn ensure_plateau_claims(&mut self, bands: &Bands) {
        self.plateau.ensure_claims(self.map.len(), bands);
    }

    /// The bounded flat-stripe claim state of this detector.
    pub(crate) fn plateau_claims(&self) -> &[u8] {
        &self.plateau.claim
    }

    /// Whether [`Self::plateau_claims`] currently holds any non-zero claim.
    pub(crate) const fn has_plateau_claims(&self) -> bool {
        self.plateau.has_any_claim
    }

    /// Scans frame `number`, the newest frame of `timeline`, whose luminance is `luminance`.
    #[cfg(test)]
    #[expect(
        clippy::too_many_arguments,
        reason = "frame identity, luminance bounds, repeat hint, timeline, threads and shared staging"
    )]
    pub(crate) fn scan(
        &mut self,
        number: u32,
        luminance: &[u32],
        same_luminance_as_before: bool,
        range: (u32, u32),
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
    ) {
        self.scan_with_peer(
            number,
            luminance,
            same_luminance_as_before,
            range,
            timeline,
            bands,
            staging,
            None,
            None,
        );
    }

    /// Scans frame `number`, optionally reusing `shared`'s stateless `scan_map`
    /// output (and, when `synced_state` holds, its `stillness` and `plateau`).
    #[cfg(test)]
    #[expect(
        clippy::too_many_arguments,
        reason = "frame identity, luminance bounds, repeat hint, timeline, threads, shared staging, peer and luminance arc"
    )]
    pub(crate) fn scan_with_peer(
        &mut self,
        number: u32,
        luminance: &[u32],
        same_luminance_as_before: bool,
        range: (u32, u32),
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
        shared: Option<SharedPeer<'_>>,
        luminance_arc: Option<&Arc<Vec<u32>>>,
    ) {
        let mut replay = self.take_replay_scratch();
        let rm_q = if !same_luminance_as_before || number == 1 {
            Self::pre_scan_group_rm_q(
                luminance,
                None,
                None,
                self.width,
                range.1,
                &self.band,
                self.key.critical_difference,
                None,
                self.key.least_pairs,
                self.key.checkerboards_exempt,
                true,
                staging,
            )
        } else {
            GroupRmQ::default()
        };
        self.scan_with_peer_rm_q(
            number,
            luminance,
            None,
            None,
            same_luminance_as_before,
            range,
            timeline,
            bands,
            staging,
            &mut replay,
            rm_q,
            shared,
            shared.map(|s| s.detector),
            luminance_arc,
        );
        self.put_replay_scratch(replay);
    }

    /// Scans frame `number`, accelerating both `scan_map` and `PlateauMotion::observe` with
    /// pre-scanned `rm_q` when available and falling back cleanly to legacy `Chains::detailed`
    /// + `build_detailed` + ungated `PlateauMotion::observe` otherwise.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "frame identity, luminance/lum_q/blocks, repeat hint, timeline, pool, staging, replay scratch, rm_q meta, peer and arc"
    )]
    pub(crate) fn scan_with_peer_rm_q(
        &mut self,
        number: u32,
        luminance: &[u32],
        lum_q: Option<&[i16]>,
        block_ranges: Option<&[(u32, u32)]>,
        same_luminance_as_before: bool,
        (frame_min, frame_max): (u32, u32),
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
        replay: &mut ReplayScratch,
        rm_q_meta: GroupRmQ,
        shared: Option<SharedPeer<'_>>,
        same_photo_peer: Option<&Self>,
        luminance_arc: Option<&Arc<Vec<u32>>>,
    ) {
        let Staging {
            chains,
            samples,
            dot_rows,
            tracks,
            bound_lines,
            ..
        } = staging;
        let has_before = number > 1;
        let critical = self.key.critical_difference;
        // Reusing a verdict here would miss the start of a mature pattern. See
        // docs/adr/0376-reuse-pattern-measurements-on-repeated-pictures.md.
        let can_reuse_map =
            same_luminance_as_before && has_before && (!self.last_map_elided || self.history_only);
        let synced_peer = shared.filter(|s| s.synced_state).map(|s| s.detector);
        let shared_map = shared.filter(|s| !s.detector.last_map_elided || self.history_only);
        // Stripe claims can expire on a repeat. A synced peer has already
        // advanced its claims, so follow its decision to discard the old sums
        // even when the last claim just expired.
        let can_reuse_area = synced_peer.map_or(!self.plateau.has_claim_or_stale(), |peer| {
            peer.pending.is_some() && peer.area_cutoff.is_some()
        });
        if !can_reuse_map || !can_reuse_area {
            self.area_cutoff = None;
        }
        let has_possible_edge = critical.has_possible_edge(frame_min, frame_max);
        let view = PlaneView {
            oracle: ExactLuminance::Plane(luminance),
            plane_q: lum_q,
        };
        let rm_q_mode: Option<(i32, i32, bool)> = if rm_q_meta.ready
            && let Some(lines) = bound_lines.as_ref()
            && let Some((change, dark)) = scan::absolute_only(critical)
        {
            let rm_q = lines.rm_q();
            let (plane_ptr, plane_is_q) = view.cache_key();
            let hdr_ok = rm_q.valid_plane_ptr == plane_ptr
                && rm_q.valid_plane_is_q == plane_is_q
                && rm_q.valid_plane_len == luminance.len()
                && rm_q.valid_width == self.width
                && rm_q.valid_change == change;
            if hdr_ok && dark == rm_q.valid_wide_dark {
                Some((
                    change.cast_signed(),
                    dark.min(i32::MAX as u32).cast_signed(),
                    false,
                ))
            } else if hdr_ok && rm_q.valid_has_peer && dark == rm_q.valid_peer_dark {
                Some((
                    change.cast_signed(),
                    dark.min(i32::MAX as u32).cast_signed(),
                    true,
                ))
            } else if hdr_ok && shared.is_some() {
                // `!within_frame_disagrees`: peer's wide edges agree on every pair in this frame.
                Some((
                    change.cast_signed(),
                    rm_q.valid_wide_dark.min(i32::MAX as u32).cast_signed(),
                    false,
                ))
            } else {
                None
            }
        } else {
            None
        };
        let (pattern_plane, dropped) = if can_reuse_map {
            // Motion reads stripe levels from the same projection that produced the map.
            // Other detectors share the projection buffer and may have overwritten it.
            let plane = self.projection.map_or(luminance, |projection| {
                projection.apply(luminance, bands, dot_rows)
            });
            (plane, self.last_dropped)
        } else if !has_possible_edge || (self.known_empty_map && self.history_only) {
            self.clear_map(has_before);
            self.last_map_elided = self.known_empty_map && has_possible_edge;
            (luminance, Dropped::default())
        } else if let Some(shared_peer) = shared_map {
            self.last_map_elided = shared_peer.detector.last_map_elided;
            self.copy_map_from(shared_peer.detector, has_before, luminance, bands, dot_rows)
        } else if rm_q_meta.map_ready
            && usize::from(self.key.least_pairs) >= LEAST_PAIRS
            && self.band.tile <= 32
            && scan::short_periods(&self.band)
            && let Some((change_i, dark_i, use_peer)) = rm_q_mode
            && let Some(lines) = bound_lines.as_mut()
        {
            self.last_map_elided = false;
            self.scan_map_with_rm_q(
                luminance,
                view,
                block_ranges,
                has_before,
                (change_i, dark_i, use_peer),
                lines,
                replay,
            )
        } else {
            self.last_map_elided = false;
            self.scan_map_with_max(
                luminance,
                Some(frame_max),
                has_before,
                bands,
                chains,
                samples,
                dot_rows,
            )
        };
        if !self.map_is_empty {
            self.last_non_empty_frame = number;
        }
        let plateau_hint = match rm_q_mode.zip(bound_lines.as_ref()) {
            Some(((_, _, use_peer), lines)) => PlateauHint::RmQ(lines.rm_q(), use_peer),
            None => PlateauHint::None,
        };
        let turn_from = timeline.oldest_within(number, super::motion::TURN_MEMORY);
        if self.motion.is_none() && self.map_is_empty {
            self.pending = Some(Pending {
                number,
                dropped,
                classes_changed: false,
            });
            if synced_peer.is_none() {
                // Flat stripes can acquire ownership before any tile has enough pairs for its map.
                observe_plateau(
                    &mut self.plateau,
                    luminance,
                    critical,
                    number,
                    turn_from,
                    same_luminance_as_before && has_before,
                    has_possible_edge,
                    self.history_only,
                    plateau_hint,
                    bands,
                );
            }
            return;
        }
        // An absence counts as a gap while the frame after the last showing started less than
        // the time on screen ago.
        let gap_from = timeline.oldest_within(number, self.key.time_on_screen);
        let window_from = timeline.oldest_within(number, super::motion::WINDOW);
        let classes_changed = self.update_presence_motion_and_support(
            number,
            luminance,
            luminance_arc,
            None,
            pattern_plane,
            same_luminance_as_before,
            can_reuse_map,
            has_possible_edge,
            gap_from,
            window_from,
            turn_from,
            synced_peer,
            same_photo_peer,
            tracks,
            plateau_hint,
            bands,
        );
        self.pending = Some(Pending {
            number,
            dropped,
            classes_changed,
        });
    }

    /// Like [`Self::scan_with_precomputed`], extracting `stages[stage_pos]` from an opaque
    /// [`PrecomputedGroup`] produced by [`Self::precompute_group_rm_q_opaque`].
    #[expect(
        clippy::too_many_arguments,
        reason = "forwards directly to scan_with_precomputed"
    )]
    pub(crate) fn scan_with_precomputed_opaque(
        &mut self,
        number: u32,
        luminance: &[u32],
        same_luminance_as_before: bool,
        range: (u32, u32),
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
        group_opaque: Option<&mut (dyn core::any::Any + Send)>,
        stage_pos: usize,
        shared: Option<SharedPeer<'_>>,
        same_photo_peer: Option<&Self>,
        luminance_arc: Option<&Arc<Vec<u32>>>,
        grey_codes_arc: Option<&Arc<GreyCodePlane>>,
        map_pool: Option<&MapBufferPool>,
    ) {
        let stage_pre = group_opaque.and_then(|any| {
            let gp = any
                .downcast_mut::<PrecomputedGroup>()
                .expect("opaque precomputed group matches PrecomputedGroup");
            gp.stages.get_mut(stage_pos).map(|slot| {
                core::mem::replace(
                    slot,
                    PrecomputedStage {
                        map: PrecomputedMap::Fallback,
                        plateau: PrecomputedPlateau::Fallback,
                    },
                )
            })
        });
        self.scan_with_precomputed(
            number,
            luminance,
            same_luminance_as_before,
            range,
            timeline,
            bands,
            staging,
            stage_pre,
            shared,
            same_photo_peer,
            luminance_arc,
            grey_codes_arc,
            map_pool,
        );
    }

    /// Consumes a precomputed map and plateau candidate mask produced by
    /// [`Self::precompute_group_rm_q`], advancing presence, motion, stillness, and plateau
    /// in strict frame order with 100% bit-exact parity to [`Self::scan_with_peer_rm_q`].
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "sequential consumption of precomputed batch-replay map and plateau inputs"
    )]
    pub(crate) fn scan_with_precomputed(
        &mut self,
        number: u32,
        luminance: &[u32],
        same_luminance_as_before: bool,
        (frame_min, frame_max): (u32, u32),
        timeline: &Timeline,
        bands: &Bands,
        staging: &mut Staging,
        precomputed: Option<PrecomputedStage>,
        shared: Option<SharedPeer<'_>>,
        same_photo_peer: Option<&Self>,
        luminance_arc: Option<&Arc<Vec<u32>>>,
        grey_codes_arc: Option<&Arc<GreyCodePlane>>,
        map_pool: Option<&MapBufferPool>,
    ) {
        let Staging {
            chains,
            samples,
            dot_rows,
            tracks,
            ..
        } = staging;
        let has_before = number > 1;
        let critical = self.key.critical_difference;
        let can_reuse_map =
            same_luminance_as_before && has_before && (!self.last_map_elided || self.history_only);
        let synced_peer = shared.filter(|s| s.synced_state).map(|s| s.detector);
        let shared_map = shared.filter(|s| !s.detector.last_map_elided || self.history_only);
        let can_reuse_area = synced_peer.map_or(!self.plateau.has_claim_or_stale(), |peer| {
            peer.pending.is_some() && peer.area_cutoff.is_some()
        });
        if !can_reuse_map || !can_reuse_area {
            self.area_cutoff = None;
        }
        let has_possible_edge = critical.has_possible_edge(frame_min, frame_max);
        let (pre_map, pre_plateau) = match precomputed {
            Some(p) => (Some(p.map), Some(p.plateau)),
            None => (None, None),
        };
        let (pattern_plane, dropped) = if can_reuse_map {
            let plane = self.projection.map_or(luminance, |projection| {
                projection.apply(luminance, bands, dot_rows)
            });
            (plane, self.last_dropped)
        } else if !has_possible_edge || (self.known_empty_map && self.history_only) {
            self.clear_map(has_before);
            self.last_map_elided = self.known_empty_map && has_possible_edge;
            (luminance, Dropped::default())
        } else if let Some(shared_peer) = shared_map {
            self.last_map_elided = shared_peer.detector.last_map_elided;
            self.copy_map_from(shared_peer.detector, has_before, luminance, bands, dot_rows)
        } else {
            match pre_map {
                Some(PrecomputedMap::Empty { dropped, elided }) => {
                    self.projection = None;
                    self.clear_map(has_before);
                    self.last_dropped = dropped;
                    self.last_map_elided = elided;
                    (luminance, dropped)
                }
                Some(PrecomputedMap::ElidedEmpty { elided }) => {
                    self.projection = None;
                    self.clear_map(has_before);
                    self.last_map_elided = elided;
                    (luminance, Dropped::default())
                }
                Some(PrecomputedMap::ActiveBands {
                    band_mask,
                    active_bands,
                    roles,
                    dropped,
                    elided,
                }) => {
                    self.install_active_bands(
                        has_before,
                        band_mask,
                        &active_bands,
                        roles,
                        dropped,
                        elided,
                        bands,
                    );
                    if let Some(pool) = map_pool {
                        pool.put_compact(active_bands);
                    }
                    (luminance, dropped)
                }
                Some(PrecomputedMap::ActiveFull {
                    band_mask,
                    map,
                    roles,
                    dropped,
                    elided,
                }) => {
                    let evicted = if has_before {
                        let old_before = core::mem::replace(
                            &mut self.before,
                            core::mem::replace(&mut self.map, Arc::new(map)),
                        );
                        let old_before_dirty =
                            core::mem::replace(&mut self.band_has_before, self.band_has_map);
                        if self.spare_map.is_none() && old_before.len() == self.map.len() {
                            self.spare_map = Some((old_before, old_before_dirty));
                            None
                        } else {
                            Some((old_before, old_before_dirty))
                        }
                    } else {
                        let old_map = core::mem::replace(&mut self.map, Arc::new(map));
                        Some((old_map, self.band_has_map))
                    };
                    if let (Some(pool), Some((old_arc, old_dirty))) = (map_pool, evicted)
                        && old_arc.len() == self.map.len()
                        && let Ok(vec) = Arc::try_unwrap(old_arc)
                    {
                        pool.put_full(vec, old_dirty);
                    }
                    if has_before {
                        self.before_roles = core::mem::replace(&mut self.roles, roles);
                    } else {
                        self.roles = roles;
                    }
                    self.projection = None;
                    self.both_maps_empty = false;
                    self.band_has_map = band_mask;
                    self.map_is_empty = band_mask == [0; 2];
                    self.last_dropped = dropped;
                    self.last_map_elided = elided;
                    (luminance, dropped)
                }
                Some(PrecomputedMap::ShareLeader | PrecomputedMap::Fallback) | None => {
                    self.last_map_elided = false;
                    self.scan_map_with_max(
                        luminance,
                        Some(frame_max),
                        has_before,
                        bands,
                        chains,
                        samples,
                        dot_rows,
                    )
                }
            }
        };
        if !self.map_is_empty {
            self.last_non_empty_frame = number;
        }
        let plateau_hint = match pre_plateau.as_ref() {
            Some(p) => PlateauHint::Precomputed(p),
            None => PlateauHint::None,
        };
        let turn_from = timeline.oldest_within(number, super::motion::TURN_MEMORY);
        if self.motion.is_none() && self.map_is_empty {
            self.pending = Some(Pending {
                number,
                dropped,
                classes_changed: false,
            });
            if synced_peer.is_none() {
                observe_plateau(
                    &mut self.plateau,
                    luminance,
                    critical,
                    number,
                    turn_from,
                    same_luminance_as_before && has_before,
                    has_possible_edge,
                    self.history_only,
                    plateau_hint,
                    bands,
                );
            }
            return;
        }
        let gap_from = timeline.oldest_within(number, self.key.time_on_screen);
        let window_from = timeline.oldest_within(number, super::motion::WINDOW);
        let classes_changed = self.update_presence_motion_and_support(
            number,
            luminance,
            luminance_arc,
            grey_codes_arc,
            pattern_plane,
            same_luminance_as_before,
            can_reuse_map,
            has_possible_edge,
            gap_from,
            window_from,
            turn_from,
            synced_peer,
            same_photo_peer,
            tracks,
            plateau_hint,
            bands,
        );
        self.pending = Some(Pending {
            number,
            dropped,
            classes_changed,
        });
    }

    /// Rotates `map` -> `before` (when `has_before`) and prepares a uniquely-owned `self.map`
    /// buffer of `expected_len` elements for in-place writing, returning the dirty-band mask of
    /// the recycled buffer (or `[0; 2]` if freshly zero-allocated).
    fn rotate_map_for_write(&mut self, has_before: bool) -> [u64; 2] {
        let expected_len = self.map.len();
        if has_before {
            let old_before = core::mem::replace(&mut self.before, Arc::clone(&self.map));
            let old_before_dirty = core::mem::replace(&mut self.band_has_before, self.band_has_map);
            let (cand, cand_dirty) = if let Some(spare) = self.spare_map.take() {
                if old_before.len() == expected_len {
                    self.spare_map = Some((old_before, old_before_dirty));
                }
                spare
            } else {
                (old_before, old_before_dirty)
            };
            self.map = cand;
            self.band_has_map = cand_dirty;
        }
        if Arc::strong_count(&self.map) == 1 && self.map.len() == expected_len {
            self.band_has_map
        } else {
            if self.spare_map.is_none() && self.map.len() == expected_len {
                let prev = core::mem::replace(
                    &mut self.map,
                    Arc::new(vec![MapPixel::default(); expected_len]),
                );
                self.spare_map = Some((prev, self.band_has_map));
            } else {
                self.map = Arc::new(vec![MapPixel::default(); expected_len]);
            }
            self.band_has_map = [0; 2];
            [0; 2]
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "internal helper installing compact precomputed bands across the Phase-2 band pool"
    )]
    fn install_active_bands(
        &mut self,
        has_before: bool,
        band_mask: [u64; 2],
        active_bands: &[MapPixel],
        roles: Vec<TileRole>,
        dropped: Dropped,
        elided: bool,
        bands: &Bands,
    ) {
        let width = self.width;
        let height = self.map.len() / width;
        let num_bands = height.div_ceil(BAND_ROWS);
        let prev_mask = self.rotate_map_for_write(has_before);
        let map_mut = Arc::make_mut(&mut self.map);
        let touched_mask = [prev_mask[0] | band_mask[0], prev_mask[1] | band_mask[1]];
        let touched_bands = (touched_mask[0].count_ones() + touched_mask[1].count_ones()) as usize;
        if !bands.is_single_threaded() && touched_bands >= 16 {
            let mut cursor = 0_usize;
            let mut jobs: Vec<(&mut [MapPixel], Option<&[MapPixel]>)> =
                Vec::with_capacity(touched_bands);
            for (b, dst) in map_mut.chunks_mut(BAND_ROWS * width).enumerate() {
                let had = ((prev_mask[b >> 6] >> (b & 63)) & 1) != 0;
                let has = ((band_mask[b >> 6] >> (b & 63)) & 1) != 0;
                if has {
                    let len = dst.len();
                    jobs.push((dst, Some(&active_bands[cursor..cursor + len])));
                    cursor += len;
                } else if had {
                    jobs.push((dst, None));
                }
            }
            debug_assert_eq!(cursor, active_bands.len());
            bands.run(jobs, |(dst, src)| {
                if let Some(src) = src {
                    dst.copy_from_slice(src);
                } else {
                    dst.fill(MapPixel::default());
                }
            });
        } else {
            let mut cursor = 0_usize;
            for b in 0..num_bands {
                let had = ((prev_mask[b >> 6] >> (b & 63)) & 1) != 0;
                let has = ((band_mask[b >> 6] >> (b & 63)) & 1) != 0;
                if !had && !has {
                    continue;
                }
                let start = Bands::first_row(b) * width;
                let end = (start + BAND_ROWS * width).min(map_mut.len());
                if has {
                    let len = end - start;
                    map_mut[start..end].copy_from_slice(&active_bands[cursor..cursor + len]);
                    cursor += len;
                } else {
                    map_mut[start..end].fill(MapPixel::default());
                }
            }
            debug_assert_eq!(cursor, active_bands.len());
        }
        if has_before {
            self.before_roles = core::mem::replace(&mut self.roles, roles);
        } else {
            self.roles = roles;
        }
        self.projection = None;
        self.both_maps_empty = false;
        self.band_has_map = band_mask;
        self.map_is_empty = band_mask == [0; 2];
        self.last_dropped = dropped;
        self.last_map_elided = elided;
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "fuses Phase-2a presence+hold and overlaps Phase-2b motion/stillness/plateau"
    )]
    fn update_presence_motion_and_support(
        &mut self,
        number: u32,
        luminance: &[u32],
        luminance_arc: Option<&Arc<Vec<u32>>>,
        grey_codes_arc: Option<&Arc<GreyCodePlane>>,
        pattern_plane: &[u32],
        same_luminance_as_before: bool,
        can_reuse_map: bool,
        has_possible_edge: bool,
        gap_from: u32,
        window_from: u32,
        turn_from: u32,
        synced_peer: Option<&Self>,
        same_photo_peer: Option<&Self>,
        tracks: &mut super::motion::SpareTracks,
        plateau_hint: PlateauHint<'_>,
        bands: &Bands,
    ) -> bool {
        let has_before = number > 1;
        let critical = self.key.critical_difference;
        let map_bands = Some(self.band_has_map);
        let history_only = self.history_only;
        let skip_window_counters = history_only && self.skip_motion_counters;
        self.stillness.history_only = history_only;
        let still_trivial = history_only && self.stillness.skip_mode == StillMode::SkipAll;
        if self.first.len() != luminance.len() {
            self.first.resize(luminance.len(), 0);
        }
        if self.last.len() != luminance.len() {
            self.last.resize(luminance.len(), 0);
        }

        let fused_hold = if synced_peer.is_none()
            && !still_trivial
            && self.stillness.skip_mode == StillMode::Full
            && !can_reuse_map
            && !same_luminance_as_before
            && has_before
        {
            let roles = (self.roles.len() == self.tiles.count()).then_some(self.roles.as_slice());
            let before_roles = (self.before_roles.len() == self.tiles.count())
                .then_some(self.before_roles.as_slice());
            Some(self.stillness.fused_presence_and_hold(
                number,
                gap_from,
                turn_from,
                self.map.as_slice(),
                self.before.as_slice(),
                &mut self.first,
                &mut self.last,
                self.band_has_map,
                self.band_has_before,
                roles,
                before_roles,
                luminance_arc,
                grey_codes_arc,
                same_photo_peer.map(|p| &p.stillness),
                bands,
            ))
        } else {
            self.update_presence(number, gap_from, can_reuse_map, bands);
            None
        };

        let planes = Planes {
            before: has_before.then_some(if can_reuse_map {
                self.map.as_slice()
            } else {
                self.before.as_slice()
            }),
            now: self.map.as_slice(),
            last_and_gap: (has_before && !can_reuse_map && !skip_window_counters)
                .then_some((self.last.as_slice(), gap_from)),
            luminance: pattern_plane,
            width: self.width,
            critical,
        };
        let motion = self.motion.get_or_insert_with(|| {
            MotionWindow::after_empty_frames(self.tiles, self.width, luminance.len(), number - 1)
        });
        let now_roles = (self.roles.len() == self.tiles.count()).then_some(self.roles.as_slice());
        let before_roles = if has_before {
            if can_reuse_map {
                now_roles
            } else {
                (self.before_roles.len() == self.tiles.count())
                    .then_some(self.before_roles.as_slice())
            }
        } else {
            None
        };
        let role_hints = now_roles.map(|nr| (nr, before_roles));
        if let Some(peer) = synced_peer {
            motion.push_sharing_tracks_with_options(
                number,
                planes,
                can_reuse_map,
                window_from,
                turn_from,
                bands,
                tracks,
                !history_only,
                skip_window_counters,
                map_bands,
                role_hints,
                None,
            );
            return !history_only && motion.classes(peer.stillness.still(), &mut self.classes);
        }
        let any_held_exact = !self.map_is_empty
            || (self.last_non_empty_frame != 0 && self.last_non_empty_frame + 1 >= gap_from);
        let observed = Observed {
            number,
            map: self.map.as_slice(),
            last: &self.last,
            gap_from,
            memory_from: turn_from,
            luminance,
            least_change: i64::from(critical.least_change_cd_m2)
                * i64::from(LUMINANCE_UNITS_PER_CD_M2),
        };
        let stillness = &mut self.stillness;
        let plateau = &mut self.plateau;
        let peer_stillness = same_photo_peer.map(|p| &p.stillness);
        let peer_watch = self.peer_motion_watch;
        let plateau_trivial = !plateau.has_any_runs
            && ((same_luminance_as_before && has_before)
                || !has_possible_edge
                || matches!(
                    plateau_hint,
                    PlateauHint::Precomputed(PrecomputedPlateau::Empty)
                ));
        if plateau_trivial {
            observe_plateau(
                plateau,
                luminance,
                critical,
                number,
                turn_from,
                same_luminance_as_before && has_before,
                has_possible_edge,
                history_only,
                plateau_hint,
                bands,
            );
        }
        if still_trivial {
            stillness.observe_with_hint_and_roles(
                observed,
                same_luminance_as_before,
                map_bands,
                now_roles,
                luminance_arc,
                grey_codes_arc,
                peer_stillness,
                Some(any_held_exact),
                bands,
            );
            if plateau_trivial {
                motion.push_sharing_tracks_with_options(
                    number,
                    planes,
                    can_reuse_map,
                    window_from,
                    turn_from,
                    bands,
                    tracks,
                    !history_only,
                    skip_window_counters,
                    map_bands,
                    role_hints,
                    peer_watch,
                );
            } else {
                bands.join(
                    || {
                        motion.push_sharing_tracks_with_options(
                            number,
                            planes,
                            can_reuse_map,
                            window_from,
                            turn_from,
                            bands,
                            tracks,
                            !history_only,
                            skip_window_counters,
                            map_bands,
                            role_hints,
                            peer_watch,
                        );
                    },
                    || {
                        observe_plateau(
                            plateau,
                            luminance,
                            critical,
                            number,
                            turn_from,
                            same_luminance_as_before && has_before,
                            has_possible_edge,
                            history_only,
                            plateau_hint,
                            bands,
                        );
                    },
                );
            }
            return false;
        }
        let mut run_stillness = || {
            if let Some(outcome) = fused_hold {
                stillness.finish_after_fused_hold(
                    observed,
                    luminance_arc,
                    peer_stillness,
                    outcome,
                    bands,
                );
            } else {
                stillness.observe_with_hint_and_roles(
                    observed,
                    same_luminance_as_before,
                    map_bands,
                    now_roles,
                    luminance_arc,
                    grey_codes_arc,
                    peer_stillness,
                    Some(any_held_exact),
                    bands,
                );
            }
        };
        // Motion, stillness, and plateau mutate disjoint state and read immutable planes,
        // so overlap them on the worker pool while keeping each stage deterministic.
        bands.join(
            || {
                motion.push_sharing_tracks_with_options(
                    number,
                    planes,
                    can_reuse_map,
                    window_from,
                    turn_from,
                    bands,
                    tracks,
                    !history_only,
                    skip_window_counters,
                    map_bands,
                    role_hints,
                    peer_watch,
                );
            },
            || {
                if plateau_trivial {
                    run_stillness();
                } else {
                    bands.join(run_stillness, || {
                        observe_plateau(
                            plateau,
                            luminance,
                            critical,
                            number,
                            turn_from,
                            same_luminance_as_before && has_before,
                            has_possible_edge,
                            history_only,
                            plateau_hint,
                            bands,
                        );
                    });
                }
            },
        );
        !history_only && motion.classes(self.stillness.still(), &mut self.classes)
    }

    /// Measures the patterns of the frame scanned last, which ended at `end` in ticks of the
    /// timeline, on the threads of `bands`. `None` when no frame waits.
    #[cfg(test)]
    pub(crate) fn measure(
        &mut self,
        end: i128,
        timeline: &Timeline,
        bands: &Bands,
    ) -> Option<Measured<'_>> {
        self.measure_with_claims(end, timeline, bands, None)
    }

    /// The first pass already settled this frame. Keep its motion and hold
    /// history, but force a fresh area count if the next picture repeats.
    pub(crate) fn skip_area(&mut self) {
        self.pending = None;
        self.area_cutoff = None;
    }

    /// Measures the patterns of the frame scanned last when `synced_motion_with_peer` held,
    /// reusing `peer`'s already-computed `found`/`area` directly when `pairs` match and
    /// evaluating this detector's own `hold` state against `peer`'s planes.
    pub(crate) fn measure_with_synced_peer<'a>(
        &'a mut self,
        end: i128,
        timeline: &Timeline,
        bands: &Bands,
        peer: &'a Self,
    ) -> Option<Measured<'a>> {
        let pending = self.pending.take()?;
        let on_screen_from = timeline.newest_before(end, self.key.time_on_screen);
        let claims = peer.plateau_claims();
        let reuse_peer_found = self.pairs == peer.pairs && peer.area_cutoff == Some(on_screen_from);
        let (patterns, area_ref): (&'a FramePatterns, &'a AreaScratch) = if reuse_peer_found {
            (&peer.found, &peer.area)
        } else {
            if peer.map_is_empty {
                self.area.clear(self.tiles, &mut self.found);
            } else {
                area::find(
                    &peer.map,
                    peer.plateau.has_any_claim.then_some(claims),
                    &peer.first,
                    on_screen_from,
                    &peer.classes,
                    &peer.roles,
                    Some(peer.band_has_map),
                    self.width,
                    self.tiles,
                    &self.pairs,
                    bands,
                    &mut self.area,
                    &mut self.found,
                );
            }
            (&self.found, &self.area)
        };
        let observation = self.hold.at(pending.number);
        let (held, dots) = match observation {
            Some(held::Observation::Stripes(stats))
                if peer.classes.iter().all(|c| *c == Class::Stationary) =>
            {
                let bounds = Bounds {
                    left: 0,
                    top: 0,
                    right: u32::try_from(self.width).expect("a frame width"),
                    bottom: u32::try_from(peer.map.len() / self.width).expect("a frame height"),
                };
                (
                    Some(HeldPattern {
                        stats: *stats,
                        bounds,
                        mature: stats.onset <= on_screen_from,
                    }),
                    Vec::new(),
                )
            }
            Some(held::Observation::Dots(panel)) => (
                None,
                panel.areas(&held::Native {
                    width: self.width,
                    tiles: self.tiles,
                    classes: &peer.classes,
                    map: &peer.map,
                    first: &peer.first,
                    area: area_ref,
                    claims,
                    pairs: &self.pairs,
                    on_screen_from,
                }),
            ),
            _ => (None, Vec::new()),
        };
        Some(Measured {
            dots,
            held,
            number: pending.number,
            dropped: pending.dropped,
            patterns,
            pairs: &self.pairs,
        })
    }

    /// Measures the patterns of the frame scanned last, reading `shared_claims` (`(claims, has_any)`)
    /// when this detector's plateau state is synced with a peer.
    pub(crate) fn measure_with_claims(
        &mut self,
        end: i128,
        timeline: &Timeline,
        bands: &Bands,
        shared_claims: Option<(&[u8], bool)>,
    ) -> Option<Measured<'_>> {
        let pending = self.pending.take()?;
        let on_screen_from = timeline.newest_before(end, self.key.time_on_screen);
        if shared_claims.is_none() {
            self.plateau.ensure_claims(self.map.len(), bands);
        }
        let (claims, has_any_claim) =
            shared_claims.unwrap_or((&self.plateau.claim, self.plateau.has_any_claim));
        if self.map_is_empty {
            self.area.clear(self.tiles, &mut self.found);
        } else if self.area_cutoff.is_some_and(|previous| {
            previous <= on_screen_from && on_screen_from < self.area.next_onset
        }) {
            if pending.classes_changed {
                self.area.components(
                    [self.width, self.map.len() / self.width],
                    self.tiles,
                    &self.classes,
                    &self.roles,
                    &mut self.found,
                );
            }
        } else {
            area::find(
                &self.map,
                has_any_claim.then_some(claims),
                &self.first,
                on_screen_from,
                &self.classes,
                &self.roles,
                Some(self.band_has_map),
                self.width,
                self.tiles,
                &self.pairs,
                bands,
                &mut self.area,
                &mut self.found,
            );
        }
        self.area_cutoff = Some(on_screen_from);
        let observation = self.hold.at(pending.number);
        let (held, dots) = match observation {
            Some(held::Observation::Stripes(stats))
                if self.classes.iter().all(|c| *c == Class::Stationary) =>
            {
                let bounds = Bounds {
                    left: 0,
                    top: 0,
                    right: u32::try_from(self.width).expect("a frame width"),
                    bottom: u32::try_from(self.map.len() / self.width).expect("a frame height"),
                };
                (
                    Some(HeldPattern {
                        stats: *stats,
                        bounds,
                        mature: stats.onset <= on_screen_from,
                    }),
                    Vec::new(),
                )
            }
            Some(held::Observation::Dots(panel)) => (
                None,
                panel.areas(&held::Native {
                    width: self.width,
                    tiles: self.tiles,
                    classes: &self.classes,
                    map: &self.map,
                    first: &self.first,
                    area: &self.area,
                    claims,
                    pairs: &self.pairs,
                    on_screen_from,
                }),
            ),
            _ => (None, Vec::new()),
        };
        Some(Measured {
            dots,
            held,
            number: pending.number,
            dropped: pending.dropped,
            patterns: &self.found,
            pairs: &self.pairs,
        })
    }

    fn band_mask_from_roles(roles: &[TileRole], tiles: Tiles, height: usize) -> [u64; 2] {
        let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
        if num_bands > 128 {
            return [!0; 2];
        }
        let mut mask = [0_u64; 2];
        for (idx, &role) in roles.iter().enumerate() {
            if role == TileRole::Dropped {
                continue;
            }
            let ty = idx / tiles.columns;
            let y0 = ty * tiles.side;
            let y1 = ((ty + 1) * tiles.side).min(height);
            let b0 = y0 / crate::bands::BAND_ROWS;
            let b1 = (y1.saturating_sub(1)) / crate::bands::BAND_ROWS;
            for b in b0..=b1 {
                mask[b >> 6] |= 1_u64 << (b & 63);
            }
        }
        mask
    }

    /// Shares the stateless `scan_map` result from `peer` via O(1) `Arc::clone` on a frame where
    /// both critical differences agree on every within-frame luminance pair.
    fn copy_map_from<'a>(
        &mut self,
        peer: &Self,
        has_before: bool,
        luminance: &'a [u32],
        bands: &Bands,
        dot_rows: &'a mut Vec<u32>,
    ) -> (&'a [u32], Dropped) {
        self.projection = peer.projection;
        let pattern_plane = self.projection.map_or(luminance, |projection| {
            projection.apply(luminance, bands, dot_rows)
        });
        if has_before {
            let old_before = core::mem::replace(
                &mut self.before,
                core::mem::replace(&mut self.map, Arc::clone(&peer.map)),
            );
            let old_before_dirty = core::mem::replace(&mut self.band_has_before, self.band_has_map);
            if self.spare_map.is_none()
                && Arc::strong_count(&old_before) == 1
                && old_before.len() == peer.map.len()
            {
                self.spare_map = Some((old_before, old_before_dirty));
            }
        } else {
            self.map = Arc::clone(&peer.map);
        }
        self.band_has_map = peer.band_has_map;
        if has_before {
            core::mem::swap(&mut self.before_roles, &mut self.roles);
        }
        self.roles.clear();
        self.roles.extend_from_slice(&peer.roles);
        self.both_maps_empty = false;
        self.map_is_empty = peer.map_is_empty;
        self.last_dropped = peer.last_dropped;
        (pattern_plane, peer.last_dropped)
    }

    /// Clears the current frame map when no luminance pair in the frame can reach the critical
    /// difference.
    fn clear_map(&mut self, has_before: bool) {
        let width = self.width;
        let height = self.map.len() / width;
        let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
        if has_before {
            if !(self.map_is_empty && self.both_maps_empty) {
                let prev_empty = self.map_is_empty;
                let dirty = self.rotate_map_for_write(true);
                let map_mut = Arc::make_mut(&mut self.map);
                if num_bands <= 128 {
                    for b in 0..num_bands {
                        if ((dirty[b >> 6] >> (b & 63)) & 1) != 0 {
                            let start = crate::bands::Bands::first_row(b) * width;
                            let end = (start + crate::bands::BAND_ROWS * width).min(map_mut.len());
                            map_mut[start..end].fill(MapPixel::default());
                        }
                    }
                } else {
                    map_mut.fill(MapPixel::default());
                }
                self.band_has_map = [0; 2];
                self.both_maps_empty = prev_empty;
                core::mem::swap(&mut self.before_roles, &mut self.roles);
            }
        } else if !self.map_is_empty {
            let dirty = self.rotate_map_for_write(false);
            let map_mut = Arc::make_mut(&mut self.map);
            if num_bands <= 128 {
                for b in 0..num_bands {
                    if ((dirty[b >> 6] >> (b & 63)) & 1) != 0 {
                        let start = crate::bands::Bands::first_row(b) * width;
                        let end = (start + crate::bands::BAND_ROWS * width).min(map_mut.len());
                        map_mut[start..end].fill(MapPixel::default());
                    }
                }
            } else {
                map_mut.fill(MapPixel::default());
            }
            self.band_has_map = [0; 2];
        }
        self.roles.resize(self.tiles.count(), TileRole::Dropped);
        self.roles.fill(TileRole::Dropped);
        self.map_is_empty = true;
        self.projection = None;
        self.last_dropped = Dropped::default();
    }

    /// Runs the full dot-row and four-direction chain scan into `self.map` and `self.roles`.
    fn scan_map<'a>(
        &mut self,
        luminance: &'a [u32],
        has_before: bool,
        bands: &Bands,
        chains: &mut Option<Chains>,
        samples: &mut Vec<ChainSample>,
        dot_rows: &'a mut Vec<u32>,
    ) -> (&'a [u32], Dropped) {
        self.scan_map_with_max(
            luminance, None, has_before, bands, chains, samples, dot_rows,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "luminance plane, optional frame max, history flag, worker pool and scan scratch"
    )]
    fn scan_map_with_max<'a>(
        &mut self,
        luminance: &'a [u32],
        frame_max: Option<u32>,
        has_before: bool,
        bands: &Bands,
        chains: &mut Option<Chains>,
        samples: &mut Vec<ChainSample>,
        dot_rows: &'a mut Vec<u32>,
    ) -> (&'a [u32], Dropped) {
        let critical = self.key.critical_difference;
        self.projection = Projection::find(luminance, self.width, &self.band);
        let pattern_plane = self.projection.map_or(luminance, |projection| {
            projection.apply(luminance, bands, dot_rows)
        });
        let small_hint = if self.projection.is_none() {
            frame_max.map(|m| i32::try_from(m).is_ok())
        } else {
            None
        };
        let chains =
            chains.get_or_insert_with(|| Chains::new(self.width, luminance.len() / self.width));
        let _ = self.rotate_map_for_write(has_before);
        if has_before {
            core::mem::swap(&mut self.before_roles, &mut self.roles);
        }
        let detailed = chains.detailed_with_small(
            pattern_plane,
            critical,
            &self.band,
            bands,
            samples,
            self.reuse_min,
            small_hint,
        );
        let dropped = frame_map::build_detailed(
            &detailed,
            self.tiles,
            MapRule {
                strong_pairs: self.key.least_pairs,
                finest: self.band.finest,
                checkerboards_exempt: self.key.checkerboards_exempt,
                dot_pitch: self.projection.map(|projection| projection.pitch),
            },
            bands,
            Arc::make_mut(&mut self.map).as_mut_slice(),
            &mut self.roles,
            &mut self.band_tests,
        );
        self.both_maps_empty = false;
        self.band_has_map =
            Self::band_mask_from_roles(&self.roles, self.tiles, luminance.len() / self.width);
        self.map_is_empty = self.band_has_map == [0; 2];
        self.last_dropped = dropped;
        (pattern_plane, dropped)
    }

    /// Fast `rm_q`-backed replacement for [`Self::scan_map`]: skips `Chains::detailed` and
    /// `build_detailed` completely, returning immediately on zero strong candidates or zero
    /// surviving tiles and emitting exact full [`MapPixel`] entries ONLY on surviving tiles.
    #[expect(
        clippy::too_many_arguments,
        reason = "exact luminance, view, optional block ranges, repeat flag, rm_q mode, bound lines and replay scratch"
    )]
    fn scan_map_with_rm_q<'a>(
        &mut self,
        luminance: &'a [u32],
        view: PlaneView<'_>,
        block_ranges: Option<&[(u32, u32)]>,
        has_before: bool,
        (change_i, dark_i, use_peer): (i32, i32, bool),
        lines: &mut BoundLines,
        replay: &mut ReplayScratch,
    ) -> (&'a [u32], Dropped) {
        self.projection = None;
        if !rm_q_has_any_strong_cand(lines, self.key.least_pairs, use_peer) {
            self.clear_map(has_before);
            return (luminance, Dropped::default());
        }
        replay.edge_cache.reset(lines);
        let any_fine = if self.history_only {
            self.last_map_elided = true;
            scan::compact_planes_presence_view(
                &mut replay.compact,
                self.width,
                view,
                self.key.critical_difference,
                &self.band,
                &replay.edge_cache,
                lines,
                self.key.least_pairs,
                self.key.checkerboards_exempt,
                block_ranges,
                Some(&mut replay.fine_mask),
            )
        } else {
            scan::compact_planes(
                &mut replay.compact,
                self.width,
                view,
                self.key.critical_difference,
                &self.band,
                &replay.edge_cache,
                lines,
                self.key.least_pairs,
                self.key.checkerboards_exempt,
                None,
                block_ranges,
                None,
                Some(&mut replay.fine_mask),
                false,
                None,
            )
        };
        if !any_fine {
            self.clear_map(has_before);
            return (luminance, Dropped::default());
        }
        let rule = MapRule {
            strong_pairs: self.key.least_pairs,
            finest: self.band.finest,
            checkerboards_exempt: self.key.checkerboards_exempt,
            dot_pitch: None,
        };
        let mut new_roles = Vec::new();
        let (dropped, any_surviving) = frame_map::compact_roles_and_dropped(
            &replay.compact,
            self.tiles,
            self.width,
            rule,
            &replay.fine_mask,
            &mut new_roles,
            &mut replay.surviving_tiles,
            &mut replay.map_scratch,
            false,
        );
        if !any_surviving {
            self.clear_map(has_before);
            self.last_dropped = dropped;
            return (luminance, dropped);
        }
        let height = luminance.len() / self.width;
        let prev_band_mask = self.rotate_map_for_write(has_before);
        if has_before {
            self.before_roles = core::mem::replace(&mut self.roles, new_roles);
        } else {
            self.roles = new_roles;
        }
        let next_band_mask = Self::band_mask_from_roles(&self.roles, self.tiles, height);
        frame_map::emit_surviving_map_from_rm_q(
            lines,
            &replay.compact,
            view,
            luminance,
            self.width,
            height,
            self.tiles,
            &self.band,
            rule,
            (change_i, dark_i, use_peer),
            &replay.surviving_tiles,
            prev_band_mask,
            next_band_mask,
            Arc::make_mut(&mut self.map).as_mut_slice(),
            &mut replay.map_scratch,
        );
        self.both_maps_empty = false;
        self.band_has_map = next_band_mask;
        self.map_is_empty = next_band_mask == [0; 2];
        self.last_dropped = dropped;
        (luminance, dropped)
    }

    /// Updates per-pixel `first` and `last` presence markers for frame `number`.
    #[expect(
        clippy::too_many_lines,
        reason = "presence update fast paths for repeat, frame 1, active bands, and tile-role skipping"
    )]
    fn update_presence(&mut self, number: u32, gap_from: u32, can_reuse_map: bool, bands: &Bands) {
        if can_reuse_map {
            return;
        }
        if self.first.len() != self.map.len() {
            self.first.resize(self.map.len(), 0);
        }
        if self.last.len() != self.map.len() {
            self.last.resize(self.map.len(), 0);
        }
        let width = self.width;
        let height = self.map.len() / width;
        let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
        if number == 1 {
            let map_mask = self.band_has_map;
            let tiles = self.tiles;
            let roles = &self.roles;
            let use_tile_skip = roles.len() == tiles.count();
            bands.map(&mut self.first, |start, first| {
                let first_row = start / width;
                let b = first_row / crate::bands::BAND_ROWS;
                if b < 128 && ((map_mask[b >> 6] >> (b & 63)) & 1) == 0 {
                    return;
                }
                if use_tile_skip {
                    let rows = first.len() / width;
                    for r in 0..rows {
                        let row = first_row + r;
                        let ty = row / tiles.side;
                        let row_roles = &roles[ty * tiles.columns..(ty + 1) * tiles.columns];
                        let dst_row = &mut first[r * width..(r + 1) * width];
                        let map_row = &self.map[start + r * width..start + (r + 1) * width];
                        for (tx, &role) in row_roles.iter().enumerate() {
                            if role == TileRole::Dropped {
                                continue;
                            }
                            let x0 = tx * tiles.side;
                            let x1 = (x0 + tiles.side).min(width);
                            for x in x0..x1 {
                                dst_row[x] = u32::from(map_row[x].pairs != 0);
                            }
                        }
                    }
                } else {
                    for (first, map) in first.iter_mut().zip(&self.map[start..]) {
                        *first = u32::from(map.pairs != 0);
                    }
                }
            });
            return;
        }
        let active_mask = [
            self.band_has_map[0] | self.band_has_before[0],
            self.band_has_map[1] | self.band_has_before[1],
        ];
        if num_bands <= 128 && active_mask == [0; 2] {
            return;
        }
        let tiles = self.tiles;
        let roles = &self.roles;
        let before_roles = &self.before_roles;
        let use_tile_skip = roles.len() == tiles.count() && before_roles.len() == tiles.count();
        let jobs = bands
            .of(&self.map)
            .zip(bands.of(&self.before))
            .zip(bands.of_mut(&mut self.first))
            .zip(bands.of_mut(&mut self.last))
            .enumerate()
            .collect();
        bands.run(jobs, |(b, (((map, before), first), last))| {
            if b < 128 && ((active_mask[b >> 6] >> (b & 63)) & 1) == 0 {
                return;
            }
            if use_tile_skip {
                let first_row = crate::bands::Bands::first_row(b);
                let rows = map.len() / width;
                for r in 0..rows {
                    let row = first_row + r;
                    let ty = row / tiles.side;
                    let row_off = r * width;
                    let role_base = ty * tiles.columns;
                    let now_row_roles = &roles[role_base..role_base + tiles.columns];
                    let bef_row_roles = &before_roles[role_base..role_base + tiles.columns];
                    for tx in 0..tiles.columns {
                        let now_dropped = now_row_roles[tx] == TileRole::Dropped;
                        let bef_dropped = bef_row_roles[tx] == TileRole::Dropped;
                        if now_dropped && bef_dropped {
                            continue;
                        }
                        let x0 = tx * tiles.side;
                        let x1 = (x0 + tiles.side).min(width);
                        if now_dropped {
                            for x in x0..x1 {
                                let i = row_off + x;
                                if before[i].pairs != 0 {
                                    last[i] = number - 1;
                                }
                            }
                        } else if bef_dropped {
                            for x in x0..x1 {
                                let i = row_off + x;
                                if map[i].pairs != 0 && !(last[i] != 0 && last[i] + 1 >= gap_from) {
                                    first[i] = number;
                                }
                            }
                        } else {
                            for x in x0..x1 {
                                let i = row_off + x;
                                if before[i].pairs != 0 {
                                    if map[i].pairs == 0 {
                                        last[i] = number - 1;
                                    }
                                } else if map[i].pairs != 0
                                    && !(last[i] != 0 && last[i] + 1 >= gap_from)
                                {
                                    first[i] = number;
                                }
                            }
                        }
                    }
                }
                return;
            }
            for i in 0..map.len() {
                if before[i].pairs != 0 {
                    if map[i].pairs == 0 {
                        last[i] = number - 1;
                    }
                } else if map[i].pairs != 0 && !(last[i] != 0 && last[i] + 1 >= gap_from) {
                    first[i] = number;
                }
            }
        });
    }
}

/// Returns `true` iff at least one valid `rm_q` lane across all 4 directions is ambiguous or has
/// enough edges (`raw_len + 1 >= 2 * least`) to possibly form a strong chain.
fn rm_q_has_any_strong_cand(lines: &BoundLines, least: u8, use_peer: bool) -> bool {
    let min_edges = 2 * usize::from(least);
    let rm_q = lines.rm_q();
    let width = lines.width;
    let height = lines.height;
    for dir in DIRECTIONS {
        let di = dir.index();
        let dir_lines = &lines.all[di];
        let gcount = dir_lines.len().div_ceil(BAND_ROWS);
        for gi in 0..gcount {
            if !rm_q.valid_groups[di].get(gi).copied().unwrap_or(false) {
                continue;
            }
            let gs = gi * BAND_ROWS;
            let ge = (gs + BAND_ROWS).min(dir_lines.len());
            for (offset, line) in dir_lines[gs..ge].iter().enumerate() {
                let line_index = gs + offset;
                let slot = match dir {
                    Direction::Rows | Direction::Columns | Direction::DownLeft => line_index,
                    Direction::DownRight => {
                        if line_index < width {
                            height - 1 + line_index
                        } else {
                            height - 2 - (line_index - width)
                        }
                    }
                };
                let lane = match dir {
                    Direction::Rows => &rm_q.row_lanes[slot],
                    Direction::Columns => &rm_q.col_lanes[slot],
                    Direction::DownRight => &rm_q.dr_lanes[slot],
                    Direction::DownLeft => &rm_q.dl_lanes[slot],
                };
                if lane.ambig {
                    return true;
                }
                let edges = if use_peer && lane.peer_idx != u32::MAX {
                    &rm_q.peer_pool[lane.peer_idx as usize].edges
                } else {
                    &lane.edges
                };
                let raw_len = if edges.last().is_some_and(|e| e.at() == line.length) {
                    edges.len() - 1
                } else {
                    edges.len()
                };
                if raw_len + 1 >= min_edges {
                    return true;
                }
            }
        }
    }
    false
}

/// Returns `true` iff `lines.rm_q()` has paired peer data, zero ambiguous lanes across all 4
/// directions' valid groups, and every diverged lane (`peer_idx != u32::MAX`) has both
/// `w_raw + 1 < min_edges` and `p_raw + 1 < min_edges`.
///
/// With `min_edges = if checkerboards_exempt { 2 * LEAST_PAIRS } else { 2 * least_pairs }`, this
/// proves wide and peer scans produce 100% identical strong and weak chains across the frame.
fn rm_q_diverged_lanes_below_min_edges(lines: &BoundLines, min_edges: usize) -> bool {
    let rm_q = lines.rm_q();
    if !rm_q.valid_has_peer {
        return false;
    }
    let width = lines.width;
    let height = lines.height;
    for dir in DIRECTIONS {
        let di = dir.index();
        let dir_lines = &lines.all[di];
        let gcount = dir_lines.len().div_ceil(BAND_ROWS);
        for gi in 0..gcount {
            if !rm_q.valid_groups[di].get(gi).copied().unwrap_or(false) {
                continue;
            }
            let gs = gi * BAND_ROWS;
            let ge = (gs + BAND_ROWS).min(dir_lines.len());
            for (offset, line) in dir_lines[gs..ge].iter().enumerate() {
                let line_index = gs + offset;
                let slot = match dir {
                    Direction::Rows | Direction::Columns | Direction::DownLeft => line_index,
                    Direction::DownRight => {
                        if line_index < width {
                            height - 1 + line_index
                        } else {
                            height - 2 - (line_index - width)
                        }
                    }
                };
                let (lane, lo, hi) = match dir {
                    Direction::Rows => {
                        (&rm_q.row_lanes[slot], rm_q.row_lo[slot], rm_q.row_hi[slot])
                    }
                    Direction::Columns => {
                        (&rm_q.col_lanes[slot], rm_q.col_lo[slot], rm_q.col_hi[slot])
                    }
                    Direction::DownRight => {
                        (&rm_q.dr_lanes[slot], rm_q.dr_lo[slot], rm_q.dr_hi[slot])
                    }
                    Direction::DownLeft => {
                        (&rm_q.dl_lanes[slot], rm_q.dl_lo[slot], rm_q.dl_hi[slot])
                    }
                };
                if lane.ambig {
                    return false;
                }
                if lane.peer_idx == u32::MAX {
                    continue;
                }
                let peer = &rm_q.peer_pool[lane.peer_idx as usize];
                let w_fin = lane.edges.last().is_some_and(|e| e.at() == line.length);
                let p_fin = peer.edges.last().is_some_and(|e| e.at() == line.length);
                let (wl, wh, pl, ph) = lane.final_bounds(lo, hi, &rm_q.peer_pool);
                if w_fin == p_fin && lane.edges == peer.edges && (w_fin || (wl == pl && wh == ph)) {
                    continue;
                }
                let w_raw = lane.edges.len() - usize::from(w_fin);
                let p_raw = peer.edges.len() - usize::from(p_fin);
                if w_raw + 1 >= min_edges || p_raw + 1 >= min_edges {
                    return false;
                }
            }
        }
    }
    true
}

/// Advances bounded flat-stripe motion for one frame, selecting repeat, empty,
/// `rm_q`-gated, or full observation.
#[expect(
    clippy::too_many_arguments,
    reason = "plateau state, frame luminance, critical difference, frame bounds, history_only flag, optional rm_q gate and bands"
)]
fn observe_plateau(
    plateau: &mut plateau::PlateauMotion,
    luminance: &[u32],
    critical: CriticalDifference,
    number: u32,
    turn_from: u32,
    is_repeat: bool,
    has_possible_edge: bool,
    history_only: bool,
    hint: PlateauHint<'_>,
    bands: &Bands,
) {
    if is_repeat {
        plateau.observe_repeat(luminance.len(), turn_from, history_only, bands);
    } else if !has_possible_edge {
        plateau.observe_empty(luminance.len(), history_only);
    } else {
        match hint {
            PlateauHint::RmQ(rm_q, use_peer) => {
                plateau.observe_with_rm_q(
                    luminance,
                    critical,
                    number,
                    turn_from,
                    history_only,
                    bands,
                    rm_q,
                    use_peer,
                );
            }
            PlateauHint::Precomputed(PrecomputedPlateau::Empty) => {
                plateau.observe_empty(luminance.len(), history_only);
            }
            PlateauHint::Precomputed(PrecomputedPlateau::Candidates { row_cand, col_cand }) => {
                plateau.observe_with_candidates(
                    luminance,
                    critical,
                    number,
                    turn_from,
                    history_only,
                    bands,
                    row_cand,
                    col_cand,
                );
            }
            PlateauHint::Precomputed(PrecomputedPlateau::Fallback) | PlateauHint::None => {
                plateau.observe_maybe_history(
                    luminance,
                    critical,
                    number,
                    turn_from,
                    history_only,
                    bands,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::TimeBase;
    use crate::pattern::scan::tests::CRITICAL;
    use crate::viewing_condition::ViewingCondition;

    #[test]
    fn a_repeated_map_measures_each_frame_as_a_fresh_scan_does() {
        let (width, height) = (128, 64);
        let band = Band::new(ViewingCondition::Default, 128, 64);
        let bands = Bands::new(width);
        let levels: Vec<_> = (0..=255)
            .map(|code| code * LUMINANCE_UNITS_PER_CD_M2)
            .collect();
        let key = DetectorKey {
            photometry: 0,
            critical_difference: CRITICAL,
            least_pairs: 6,
            checkerboards_exempt: true,
            time_on_screen: Interval::fraction(1, 2),
        };
        let mut cached =
            PatternDetector::new(key, band, width, width * height, GreyCodes::new(levels));
        cached.ask_for(9);
        let mut rescanned = cached.clone();
        let mut staging = Staging::default();
        let mut timeline = Timeline::new(TimeBase::new(1, 20).unwrap());
        let bright = 200 * LUMINANCE_UNITS_PER_CD_M2;
        let blank = vec![0; width * height];
        let stripes = |phase: usize| {
            (0..width * height)
                .map(|i| {
                    if ((i % width + phase) / 3).is_multiple_of(2) {
                        bright
                    } else {
                        0
                    }
                })
                .collect::<Vec<_>>()
        };
        let one = stripes(0);
        let two = stripes(1);
        // Hold past maturity, move both ways, then return after a gap.
        let sequence = [
            (&blank, 3),
            (&one, 13),
            (&two, 1),
            (&one, 16),
            (&blank, 3),
            (&one, 13),
        ];
        let mut saw_pattern = false;
        for (plane, length) in sequence {
            for repeat in 0..length {
                let pts = i64::from(timeline.frames());
                timeline.push(pts);
                let range = (0, *plane.iter().max().unwrap());
                let number = timeline.frames();
                cached.scan(
                    number,
                    plane,
                    repeat > 0,
                    range,
                    &timeline,
                    &bands,
                    &mut staging,
                );
                rescanned.scan(number, plane, false, range, &timeline, &bands, &mut staging);
                assert_eq!(
                    cached.classes, rescanned.classes,
                    "motion at frame {number}"
                );
                assert_eq!(
                    cached.plateau.claim, rescanned.plateau.claim,
                    "claims at frame {number}"
                );
                let end = i128::from(pts + 1);
                let cached = cached.measure(end, &timeline, &bands).unwrap();
                let rescanned = rescanned.measure(end, &timeline, &bands).unwrap();
                assert_eq!(cached.dropped, rescanned.dropped);
                assert_eq!(
                    cached.patterns, rescanned.patterns,
                    "areas at frame {number}"
                );
                saw_pattern |= !cached.patterns.patterns.is_empty();
            }
        }
        assert!(saw_pattern);
    }

    #[test]
    fn shared_claims_expire_on_a_repeated_picture() {
        let band = Band::new(ViewingCondition::Default, 96, 96);
        let bands = Bands::new(96);
        let levels = (0..=255)
            .map(|code| code * LUMINANCE_UNITS_PER_CD_M2)
            .collect();
        let key = DetectorKey {
            photometry: 0,
            critical_difference: CRITICAL,
            least_pairs: 6,
            checkerboards_exempt: true,
            time_on_screen: Interval::fraction(1, 2),
        };
        let mut peer = PatternDetector::new(key, band, 96, 96 * 96, GreyCodes::new(levels));
        let mut follower = peer.clone();
        let mut staging = Staging::default();
        let mut timeline = Timeline::new(TimeBase::new(1, 1000).unwrap());
        let bright = 200 * LUMINANCE_UNITS_PER_CD_M2;
        // The stripes reverse at 300 ms. Their final turn expires one second later.
        for (pts, end, shift) in [
            (0, 100, 2),
            (100, 300, 1),
            (300, 700, 2),
            (700, 1299, 2),
            (1299, 1300, 2),
            (1300, 1400, 2),
        ] {
            let plane: Vec<_> = (0..96_usize * 96)
                .map(|i| {
                    let (x, y) = (i % 96, i / 96);
                    let center = (24..72).contains(&x) && (24..72).contains(&y);
                    let phase = if center { 0 } else { shift };
                    if ((x + y + phase) / 5).is_multiple_of(2) {
                        0
                    } else {
                        bright
                    }
                })
                .collect();
            timeline.push(pts);
            let number = timeline.frames();
            let repeated = pts > 300;
            peer.scan(
                number,
                &plane,
                repeated,
                (0, bright),
                &timeline,
                &bands,
                &mut staging,
            );
            assert_eq!(
                peer.plateau.claim.contains(&plateau::BOTH_AXES),
                (300..1300).contains(&pts)
            );
            follower.scan_with_peer(
                number,
                &plane,
                repeated,
                (0, bright),
                &timeline,
                &bands,
                &mut staging,
                Some(SharedPeer {
                    detector: &peer,
                    synced_state: true,
                }),
                None,
            );
            let measured = follower
                .measure_with_claims(
                    end,
                    &timeline,
                    &bands,
                    Some((peer.plateau_claims(), peer.has_plateau_claims())),
                )
                .unwrap();
            let direct = peer.measure(end, &timeline, &bands).unwrap();
            assert_eq!(measured.patterns, direct.patterns, "areas at {pts} ms");
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test exercises stripes, checkerboards, diagonals, edge ties, ambiguous boundaries, bright >160 peers, plateaus, and repeats"
    )]
    fn rm_q_scan_map_and_plateau_match_legacy_bit_for_bit() {
        struct PlanePrep {
            blocks: Vec<(u32, u32)>,
            lum_q: Vec<i16>,
            range: (u32, u32),
        }
        let width = 128_usize;
        let height = 96_usize;
        let pixels = width * height;
        let band = Band::new(ViewingCondition::Default, 128, 96);
        let bands = Bands::new(width);
        let levels: Vec<u32> = (0..=255)
            .map(|code| code * LUMINANCE_UNITS_PER_CD_M2)
            .collect();
        let u = LUMINANCE_UNITS_PER_CD_M2;
        let crit_wide = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let crit_peer = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };

        let compute_blocks_and_q = |plane: &[u32]| -> PlanePrep {
            let bcols = width.div_ceil(BAND_ROWS);
            let brows = height.div_ceil(BAND_ROWS);
            let mut blocks = vec![(u32::MAX, 0_u32); brows * bcols];
            let mut lo = u32::MAX;
            let mut hi = 0_u32;
            for y in 0..height {
                let by = y / BAND_ROWS;
                for x in 0..width {
                    let v = plane[y * width + x];
                    lo = lo.min(v);
                    hi = hi.max(v);
                    let slot = &mut blocks[by * bcols + x / BAND_ROWS];
                    slot.0 = slot.0.min(v);
                    slot.1 = slot.1.max(v);
                }
            }
            let mut lum_q = vec![0_i16; plane.len()];
            scan_q::quantize_row(plane, &mut lum_q);
            PlanePrep {
                blocks,
                lum_q,
                range: (lo, hi),
            }
        };

        let mut rng_state = 0x5eed_cafe_1234_5678_u64;
        let mut next_u32 = || -> u32 {
            rng_state ^= rng_state << 13;
            rng_state ^= rng_state >> 7;
            rng_state ^= rng_state << 17;
            (rng_state >> 32) as u32
        };

        let mut frames: Vec<Vec<u32>> = Vec::new();
        // 0: Horizontal stripes in top half + bright (>160) stripes in bottom half (wide vs peer diverge).
        frames.push(
            (0..pixels)
                .map(|i| {
                    let (x, y) = (i % width, i / width);
                    if y < 48 {
                        if (x / 3).is_multiple_of(2) {
                            10 * u
                        } else {
                            120 * u
                        }
                    } else if (x / 4).is_multiple_of(2) {
                        170 * u
                    } else {
                        210 * u
                    }
                })
                .collect(),
        );
        // 1: Vertical stripes + 45-degree DR & DL stripes + checkerboard quadrant + noise quadrant.
        frames.push(
            (0..pixels)
                .map(|i| {
                    let (x, y) = (i % width, i / width);
                    if x < 64 && y < 48 {
                        // 2D checkerboard
                        if ((x / 3) + (y / 3)).is_multiple_of(2) {
                            5 * u
                        } else {
                            150 * u
                        }
                    } else if x >= 64 && y < 48 {
                        // Diagonal DR
                        if ((x + y) / 4).is_multiple_of(2) {
                            15 * u
                        } else {
                            140 * u
                        }
                    } else if x < 64 {
                        // Diagonal DL
                        if ((x + height - y) / 3).is_multiple_of(2) {
                            20 * u
                        } else {
                            180 * u
                        }
                    } else {
                        // Pseudo-random noise (incoherent)
                        (next_u32() % 220) * u
                    }
                })
                .collect(),
        );
        // 2: Edge tile with two competing pattern neighbours (exercises `tile_continued_from` tie-break).
        let side = usize::try_from(band.tile).unwrap();
        frames.push(
            (0..pixels)
                .map(|i| {
                    let (x, y) = (i % width, i / width);
                    let in_top_left = x < side && y < side + 2;
                    let in_bottom_right =
                        (side..2 * side).contains(&x) && (side..2 * side).contains(&y);
                    if in_top_left {
                        if (x / 2).is_multiple_of(2) {
                            0
                        } else {
                            150 * u
                        }
                    } else if in_bottom_right {
                        if (y / 2).is_multiple_of(2) {
                            0
                        } else {
                            150 * u
                        }
                    } else {
                        50 * u
                    }
                })
                .collect(),
        );
        // 3: Ambiguous quantization boundary edges (`hi - lo == 20 * u - 1, 20 * u, 20 * u + 1`).
        frames.push(
            (0..pixels)
                .map(|i| {
                    let (x, y) = (i % width, i / width);
                    let base = 40 * u + 127;
                    let delta = match y / 32 {
                        0 => 20 * u - 1,
                        1 => 20 * u,
                        _ => 20 * u + 1,
                    };
                    if (x / 3).is_multiple_of(2) {
                        base
                    } else {
                        base + delta
                    }
                })
                .collect(),
        );
        // 4..=8: Oscillating & turning flat-stripe plateaus (move -> reverse -> repeat -> disappear).
        for shift in [0_usize, 1, 0, 0] {
            frames.push(
                (0..pixels)
                    .map(|i| {
                        let (x, y) = (i % width, i / width);
                        if ((x + y + shift) / 4).is_multiple_of(2) {
                            10 * u
                        } else {
                            190 * u
                        }
                    })
                    .collect(),
            );
        }
        // 8: Uniform empty frame (clears plateaus and maps).
        frames.push(vec![80 * u; pixels]);
        // 9: Partial dropped + surviving stripes + bright region (with repeats after).
        let mixed: Vec<u32> = (0..pixels)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                if y < 32 {
                    if (x / 2).is_multiple_of(2) {
                        0
                    } else {
                        100 * u
                    }
                } else if y < 64 {
                    (next_u32() % 200) * u
                } else if (y / 3).is_multiple_of(2) {
                    165 * u
                } else {
                    205 * u
                }
            })
            .collect();
        frames.push(mixed.clone());
        // 10: Exact repeat of frame 9 (exercises history_only -> full transition on repeat).
        frames.push(mixed);

        for checkerboards_exempt in [true, false] {
            for least_pairs in [5_u8, 6_u8] {
                let key_wide = DetectorKey {
                    photometry: 0,
                    critical_difference: crit_wide,
                    least_pairs,
                    checkerboards_exempt,
                    time_on_screen: Interval::fraction(1, 2),
                };
                let key_peer = DetectorKey {
                    critical_difference: crit_peer,
                    ..key_wide
                };
                let mut fast_wide = PatternDetector::new(
                    key_wide,
                    band,
                    width,
                    pixels,
                    GreyCodes::new(levels.clone()),
                );
                let mut legacy_wide = fast_wide.clone();
                let mut fast_peer = PatternDetector::new(
                    key_peer,
                    band,
                    width,
                    pixels,
                    GreyCodes::new(levels.clone()),
                );
                let mut legacy_peer = fast_peer.clone();
                let mut fast_staging = Staging::default();
                let mut legacy_staging = Staging::default();
                let mut replay_scratch = ReplayScratch::default();
                let mut timeline = Timeline::new(TimeBase::new(1, 24).unwrap());

                for (idx, plane) in frames.iter().enumerate() {
                    let pts = i64::try_from(idx).unwrap();
                    timeline.push(pts);
                    let number = timeline.frames();
                    let same_as_prev = idx > 0 && frames[idx] == frames[idx - 1];
                    let PlanePrep {
                        blocks,
                        lum_q,
                        range,
                    } = compute_blocks_and_q(plane);
                    let history_only = idx == 9;
                    fast_wide.history_only = history_only;
                    legacy_wide.history_only = history_only;
                    fast_peer.history_only = history_only;
                    legacy_peer.history_only = history_only;

                    let rm_q = if !same_as_prev || idx == 0 {
                        PatternDetector::pre_scan_group_rm_q(
                            plane,
                            Some(&lum_q),
                            Some(&blocks),
                            width,
                            range.1,
                            &band,
                            crit_wide,
                            Some(crit_peer),
                            least_pairs,
                            checkerboards_exempt,
                            true,
                            &mut fast_staging,
                        )
                    } else {
                        GroupRmQ::default()
                    };
                    assert!(rm_q.ready || same_as_prev);

                    fast_wide.scan_with_peer_rm_q(
                        number,
                        plane,
                        Some(&lum_q),
                        Some(&blocks),
                        same_as_prev,
                        range,
                        &timeline,
                        &bands,
                        &mut fast_staging,
                        &mut replay_scratch,
                        rm_q,
                        None,
                        None,
                        None,
                    );
                    legacy_wide.scan_with_peer_rm_q(
                        number,
                        plane,
                        None,
                        None,
                        same_as_prev,
                        range,
                        &timeline,
                        &bands,
                        &mut legacy_staging,
                        &mut ReplayScratch::default(),
                        GroupRmQ::default(),
                        None,
                        None,
                        None,
                    );
                    let peer_shared = rm_q.pair_identical.then_some(SharedPeer {
                        detector: &fast_wide,
                        synced_state: false,
                    });
                    fast_peer.scan_with_peer_rm_q(
                        number,
                        plane,
                        Some(&lum_q),
                        Some(&blocks),
                        same_as_prev,
                        range,
                        &timeline,
                        &bands,
                        &mut fast_staging,
                        &mut replay_scratch,
                        rm_q,
                        peer_shared,
                        Some(&fast_wide),
                        None,
                    );
                    legacy_peer.scan_with_peer_rm_q(
                        number,
                        plane,
                        None,
                        None,
                        same_as_prev,
                        range,
                        &timeline,
                        &bands,
                        &mut legacy_staging,
                        &mut ReplayScratch::default(),
                        GroupRmQ::default(),
                        None,
                        None,
                        None,
                    );

                    for (tag, fast, legacy) in [
                        ("wide", &mut fast_wide, &mut legacy_wide),
                        ("peer", &mut fast_peer, &mut legacy_peer),
                    ] {
                        if !history_only {
                            assert_eq!(
                                fast.last_dropped, legacy.last_dropped,
                                "{tag} dropped mismatch frame {idx} cb={checkerboards_exempt} least={least_pairs}"
                            );
                        }
                        for px in 0..pixels {
                            let f = fast.map[px];
                            let l = legacy.map[px];
                            assert_eq!(
                                f.pairs, l.pairs,
                                "{tag} pairs mismatch at px {px} frame {idx} cb={checkerboards_exempt} least={least_pairs}"
                            );
                            if f.pairs > 0 {
                                assert_eq!(
                                    f, l,
                                    "{tag} MapPixel mismatch at px {px} frame {idx} cb={checkerboards_exempt} least={least_pairs}"
                                );
                            }
                        }
                        for t in 0..fast.tiles.count() {
                            let tr = t / fast.tiles.columns;
                            let tc = t % fast.tiles.columns;
                            let r0 = tr * fast.tiles.side;
                            let r1 = height.min(r0 + fast.tiles.side);
                            let c0 = tc * fast.tiles.side;
                            let c1 = width.min(c0 + fast.tiles.side);
                            let tile_has_mapped = (r0..r1)
                                .any(|r| (c0..c1).any(|c| legacy.map[r * width + c].pairs > 0));
                            if tile_has_mapped {
                                assert_eq!(
                                    fast.roles[t], legacy.roles[t],
                                    "{tag} role mismatch tile {t} frame {idx} cb={checkerboards_exempt} least={least_pairs}"
                                );
                            }
                        }
                        assert_eq!(
                            fast.plateau.claim, legacy.plateau.claim,
                            "{tag} plateau claim mismatch frame {idx} cb={checkerboards_exempt} least={least_pairs}"
                        );
                        assert_eq!(
                            fast.plateau.has_any_runs, legacy.plateau.has_any_runs,
                            "{tag} plateau has_any_runs mismatch frame {idx}"
                        );
                        assert_eq!(
                            fast.plateau.has_any_claim, legacy.plateau.has_any_claim,
                            "{tag} plateau has_any_claim mismatch frame {idx}"
                        );
                        let end = i128::from(pts + 1);
                        let f_m = fast.measure(end, &timeline, &bands).unwrap();
                        let l_m = legacy.measure(end, &timeline, &bands).unwrap();
                        if !history_only {
                            assert_eq!(f_m.dropped, l_m.dropped);
                        }
                        assert_eq!(
                            f_m.patterns, l_m.patterns,
                            "{tag} patterns mismatch frame {idx} cb={checkerboards_exempt} least={least_pairs}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test covering empty-band zero-barrier fast paths and synced_with_peer divergence"
    )]
    fn phase2_zero_barrier_fast_paths_and_synced_peer_plateau_match_legacy() {
        use crate::frame::TimeBase;
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};

        let width = 128_usize;
        let height = 64_usize;
        let pixels = width * height;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let bands = Bands::with_threads(width, std::num::NonZeroUsize::new(4).unwrap()).unwrap();
        let grey = GreyCodes::new(
            (0..=255_u32)
                .map(|c| c * LUMINANCE_UNITS_PER_CD_M2)
                .collect(),
        );
        let crit_wide = NHK_JBA_2020.luminance_flash.critical_difference;
        let crit_peer = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let cutoff = crit_wide
            .disagreement_cutoff(crit_peer)
            .expect("160 cd/m2 cutoff");

        let make_key = |crit| DetectorKey {
            photometry: 0,
            critical_difference: crit,
            least_pairs: 5,
            checkerboards_exempt: false,
            time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
        };
        let key_wide = make_key(crit_wide);
        let key_peer = make_key(crit_peer);

        let dark_l = 10_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let mid_l = 120_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let bright_lo = 175_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let bright_hi = 225_u32 * LUMINANCE_UNITS_PER_CD_M2;

        // Sequence designed to trigger:
        // - Patterned frames (populate map, held, motion tracks, marks)
        // - Repeated patterned frame
        // - Multiple consecutive empty frames (hits zero-barrier fast paths in
        //   `update_presence`, `stillness.hold`, `motion.push_sharing_tracks_with_repeat`,
        //   and `read_completed`!)
        // - Patterned dark frame (`synced_with_peer == true` skips peer plateau candidates)
        // - Bright diverging frame (breaks `synced_with_peer` mid-stream!)
        // - Post-divergence dark & empty frames (tests `PrecomputedPlateau::Fallback` safety!)
        let mut planes: Vec<Vec<u32>> = Vec::new();
        for f in 0..32_usize {
            let mut p = vec![dark_l; pixels];
            if (0..14).contains(&f) || (21..24).contains(&f) {
                let shift = if f == 13 { 0 } else { f % 4 };
                for y in 0..height {
                    for x in 0..width {
                        if ((x + shift) / 4).is_multiple_of(2) {
                            p[y * width + x] = mid_l;
                        }
                    }
                }
            } else if (24..28).contains(&f) {
                // Bright stripes above 160 cd/m2 where wide & peer disagree within-frame!
                for y in 0..height {
                    for x in 0..width {
                        p[y * width + x] = if (x / 4).is_multiple_of(2) {
                            bright_lo
                        } else {
                            bright_hi
                        };
                    }
                }
            }
            planes.push(p);
        }

        let mut fast_wide = PatternDetector::new(key_wide, band, width, pixels, grey.clone());
        let mut fast_peer = PatternDetector::new(key_peer, band, width, pixels, grey.clone());
        let mut legacy_wide = PatternDetector::new(key_wide, band, width, pixels, grey.clone());
        let mut legacy_peer = PatternDetector::new(key_peer, band, width, pixels, grey);

        let mut fast_staging = Staging::default();
        let mut legacy_staging = Staging::default();
        let mut worker = ReplayBatchWorkerScratch::default();
        let mut timeline = Timeline::new(TimeBase::new(1, 24).unwrap());
        let mut synced = true;

        for (idx, plane) in planes.iter().enumerate() {
            let pts = i64::try_from(idx).expect("idx");
            timeline.push(pts);
            let number = timeline.frames();
            let same_as_prev = idx > 0 && planes[idx - 1] == *plane;
            let frame_min = plane.iter().copied().min().unwrap_or(0);
            let frame_max = plane.iter().copied().max().unwrap_or(0);
            let min_ge_cutoff = plane.iter().copied().filter(|&v| v >= cutoff).min();
            let cutoff_mins = [(cutoff, min_ge_cutoff)];
            let block_cols = width.div_ceil(BAND_ROWS);
            let block_rows = height.div_ceil(BAND_ROWS);
            let mut block_ranges = vec![(u32::MAX, 0_u32); block_rows * block_cols];
            for y in 0..height {
                for x in 0..width {
                    let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                    let v = plane[y * width + x];
                    block_ranges[b].0 = block_ranges[b].0.min(v);
                    block_ranges[b].1 = block_ranges[b].1.max(v);
                }
            }
            worker.lum_q.resize(pixels, 0);
            super::scan_q::quantize_row(plane, &mut worker.lum_q);

            // Verify Phase-1 precomputation emits exact plateau candidates (never stale
            // `synced_with_peer` fallback) even across sync breaks at frame 24->25.
            let specs = [
                PatternDetector::batch_stage_spec(key_wide, band, None, false, false),
                PatternDetector::batch_stage_spec(key_peer, band, Some(cutoff), false, false),
            ];
            let gp = PatternDetector::precompute_group_rm_q(
                &specs,
                plane,
                true,
                &block_ranges,
                width,
                (frame_min, frame_max),
                &cutoff_mins,
                &mut worker,
                None,
            );
            let mut pre_iter = gp.stages.into_iter();
            let pre_wide = pre_iter.next();
            let pre_peer = pre_iter.next();

            let within_disagrees =
                crit_wide.can_disagree_within(crit_peer, min_ge_cutoff, frame_max);
            if synced && within_disagrees {
                fast_peer.sync_stillness_and_plateau_from(&fast_wide);
                synced = false;
            }

            fast_wide.scan_with_precomputed(
                number,
                plane,
                same_as_prev,
                (frame_min, frame_max),
                &timeline,
                &bands,
                &mut fast_staging,
                pre_wide,
                None,
                None,
                None,
                None,
                None,
            );
            let shared_peer = (!within_disagrees).then_some(SharedPeer {
                detector: &fast_wide,
                synced_state: synced,
            });
            fast_peer.scan_with_precomputed(
                number,
                plane,
                same_as_prev,
                (frame_min, frame_max),
                &timeline,
                &bands,
                &mut fast_staging,
                pre_peer,
                shared_peer,
                Some(&fast_wide),
                None,
                None,
                None,
            );

            legacy_wide.scan(
                number,
                plane,
                same_as_prev,
                (frame_min, frame_max),
                &timeline,
                &bands,
                &mut legacy_staging,
            );
            legacy_peer.scan(
                number,
                plane,
                same_as_prev,
                (frame_min, frame_max),
                &timeline,
                &bands,
                &mut legacy_staging,
            );

            let end = i128::from(pts + 1);
            let fast_wide_res = fast_wide.measure(end, &timeline, &bands).unwrap();
            let legacy_wide_res = legacy_wide.measure(end, &timeline, &bands).unwrap();
            assert_eq!(
                fast_wide_res.dropped, legacy_wide_res.dropped,
                "wide dropped frame {idx}"
            );
            assert_eq!(
                fast_wide_res.patterns, legacy_wide_res.patterns,
                "wide patterns frame {idx}"
            );

            let shared_claims =
                synced.then(|| (fast_wide.plateau_claims(), fast_wide.has_plateau_claims()));
            let fast_peer_res = fast_peer
                .measure_with_claims(end, &timeline, &bands, shared_claims)
                .unwrap();
            let legacy_peer_res = legacy_peer.measure(end, &timeline, &bands).unwrap();
            assert_eq!(
                fast_peer_res.dropped, legacy_peer_res.dropped,
                "peer dropped frame {idx}"
            );
            assert_eq!(
                fast_peer_res.patterns, legacy_peer_res.patterns,
                "peer patterns frame {idx}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test verifying Stage-1 peer reuse in precompute_group_rm_q vs independent earlier=None"
    )]
    fn stage1_peer_reuse_in_precompute_group_rm_q_matches_independent_scan_bit_exact() {
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};

        let width = 128_usize;
        let height = 96_usize;
        let pixels = width * height;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let crit_wide = NHK_JBA_2020.luminance_flash.critical_difference;
        let crit_peer = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let cutoff = crit_wide
            .disagreement_cutoff(crit_peer)
            .expect("160 cd/m2 cutoff");

        let dark_l = 12_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let mid_l = 115_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let bright_lo = 175_u32 * LUMINANCE_UNITS_PER_CD_M2;
        let bright_hi = 225_u32 * LUMINANCE_UNITS_PER_CD_M2;

        // Build 5 diverging (>160 cd/m2) test frames covering vertical stripes, mixed dark+bright,
        // diagonal stripes, checkerboards, and bright-only stripes (Stage 0 fine, Stage 1 empty).
        let mut frames: Vec<(&str, Vec<u32>)> = Vec::new();
        {
            let mut p = vec![bright_lo; pixels];
            for y in 0..height {
                for x in 0..width {
                    if (x / 4).is_multiple_of(2) {
                        p[y * width + x] = bright_hi;
                    }
                }
            }
            frames.push(("bright_only_vertical", p));
        }
        {
            let mut p = vec![dark_l; pixels];
            for y in 0..height {
                for x in 0..width {
                    if y < height / 2 {
                        p[y * width + x] = if (x / 4).is_multiple_of(2) {
                            mid_l
                        } else {
                            dark_l
                        };
                    } else {
                        p[y * width + x] = if (x / 4).is_multiple_of(2) {
                            bright_hi
                        } else {
                            bright_lo
                        };
                    }
                }
            }
            frames.push(("mixed_dark_and_bright_vertical", p));
        }
        {
            let mut p = vec![dark_l; pixels];
            for y in 0..height {
                for x in 0..width {
                    if ((x + y) / 4).is_multiple_of(2) {
                        p[y * width + x] = if x < width / 2 { bright_hi } else { mid_l };
                    } else {
                        p[y * width + x] = if x < width / 2 { bright_lo } else { dark_l };
                    }
                }
            }
            frames.push(("mixed_diagonal", p));
        }
        {
            let mut p = vec![dark_l; pixels];
            for y in 0..height {
                for x in 0..width {
                    let odd = ((x / 4) ^ (y / 4)) & 1 == 1;
                    p[y * width + x] = if y < height / 2 {
                        if odd { bright_hi } else { bright_lo }
                    } else if odd {
                        mid_l
                    } else {
                        dark_l
                    };
                }
            }
            frames.push(("checkerboard_mixed", p));
        }
        {
            let mut p = vec![dark_l; pixels];
            for y in 0..height {
                for x in 0..width {
                    let stripe = (x / 3).is_multiple_of(2);
                    p[y * width + x] = if y % 32 < 16 {
                        if stripe { bright_hi } else { bright_lo }
                    } else if stripe {
                        bright_hi
                    } else {
                        dark_l
                    };
                }
            }
            frames.push(("alternating_bands_dark_and_bright", p));
        }

        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let mut worker_reuse = ReplayBatchWorkerScratch::default();
        let mut worker_indep = ReplayBatchWorkerScratch::default();

        for (name, plane) in &frames {
            let frame_min = plane.iter().copied().min().unwrap_or(0);
            let frame_max = plane.iter().copied().max().unwrap_or(0);
            let min_ge_cutoff = plane.iter().copied().filter(|&v| v >= cutoff).min();
            let cutoff_mins = [(cutoff, min_ge_cutoff)];
            let mut block_ranges = vec![(u32::MAX, 0_u32); block_rows * block_cols];
            for y in 0..height {
                for x in 0..width {
                    let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                    let v = plane[y * width + x];
                    block_ranges[b].0 = block_ranges[b].0.min(v);
                    block_ranges[b].1 = block_ranges[b].1.max(v);
                }
            }
            worker_reuse.lum_q.resize(pixels, 0);
            super::scan_q::quantize_row(plane, &mut worker_reuse.lum_q);
            worker_indep.lum_q.clone_from(&worker_reuse.lum_q);

            for checkerboards_exempt in [false, true] {
                for (hist0, hist1) in [(false, false), (true, true), (true, false), (false, true)] {
                    let make_key = |crit| DetectorKey {
                        photometry: 0,
                        critical_difference: crit,
                        least_pairs: 5,
                        checkerboards_exempt,
                        time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
                    };
                    let key_wide = make_key(crit_wide);
                    let key_peer = make_key(crit_peer);

                    let specs_pair = [
                        PatternDetector::batch_stage_spec(key_wide, band, None, hist0, false),
                        PatternDetector::batch_stage_spec(
                            key_peer,
                            band,
                            Some(cutoff),
                            hist1,
                            false,
                        ),
                    ];
                    let gp_reuse = PatternDetector::precompute_group_rm_q(
                        &specs_pair,
                        plane,
                        true,
                        &block_ranges,
                        width,
                        (frame_min, frame_max),
                        &cutoff_mins,
                        &mut worker_reuse,
                        None,
                    );
                    let specs_indep = [PatternDetector::batch_stage_spec(
                        key_peer, band, None, hist1, false,
                    )];
                    let gp_indep = PatternDetector::precompute_group_rm_q(
                        &specs_indep,
                        plane,
                        true,
                        &block_ranges,
                        width,
                        (frame_min, frame_max),
                        &cutoff_mins,
                        &mut worker_indep,
                        None,
                    );
                    if hist1 {
                        // On `history_only` frames, `prune = Some(&|_| false)` intentionally skips
                        // weak chains on non-coherent tiles (`elided = true`); every observable
                        // map/role/band_mask/elided field and `dropped.{either,incoherent}` must
                        // still match 100% bit-for-bit.
                        let norm = |m: &PrecomputedMap| match m {
                            PrecomputedMap::Empty { dropped, elided } => {
                                format!("Empty({},{},{elided})", dropped.either, dropped.incoherent)
                            }
                            PrecomputedMap::ActiveBands {
                                band_mask,
                                active_bands,
                                roles,
                                dropped,
                                elided,
                            } => format!(
                                "ActiveBands({band_mask:?},{active_bands:?},{roles:?},{},{},{elided})",
                                dropped.either, dropped.incoherent
                            ),
                            PrecomputedMap::ActiveFull {
                                band_mask,
                                map,
                                roles,
                                dropped,
                                elided,
                            } => format!(
                                "ActiveFull({band_mask:?},{map:?},{roles:?},{},{},{elided})",
                                dropped.either, dropped.incoherent
                            ),
                            other => format!("{other:?}"),
                        };
                        assert_eq!(
                            norm(&gp_reuse.stages[1].map),
                            norm(&gp_indep.stages[0].map),
                            "Stage-1 peer reuse history_only PrecomputedMap mismatch on {name} cb={checkerboards_exempt} hist=({hist0},{hist1})"
                        );
                    } else {
                        assert_eq!(
                            format!("{:?}", gp_reuse.stages[1].map),
                            format!("{:?}", gp_indep.stages[0].map),
                            "Stage-1 peer reuse PrecomputedMap mismatch on {name} cb={checkerboards_exempt} hist=({hist0},{hist1})"
                        );
                    }
                    assert_eq!(
                        format!("{:?}", gp_reuse.stages[1].plateau),
                        format!("{:?}", gp_indep.stages[0].plateau),
                        "Stage-1 peer reuse PrecomputedPlateau mismatch on {name} cb={checkerboards_exempt} hist=({hist0},{hist1})"
                    );
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave R3 differential test exercising ActiveFull O(1)-swap and ActiveBands MapBufferPool reuse across dense/sparse frames"
    )]
    fn pooled_map_o1_swap_dense_and_sparse_match_unpooled_bit_exact() {
        use crate::frame::TimeBase;
        use crate::pattern::scan_q::quantize_row;
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (128_usize, 96_usize);
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).expect("width"),
            u32::try_from(height).expect("height"),
        );
        let bands = Bands::new(width);
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let lo = 10 * cd;
        let hi = 130 * cd;
        let key = DetectorKey {
            photometry: 0,
            critical_difference: CRITICAL,
            least_pairs: 6,
            checkerboards_exempt: true,
            time_on_screen: Interval::fraction(1, 2),
        };
        let grey = GreyCodes::new(vec![0; 256]);
        let mut pooled_det = PatternDetector::new(key, band, width, width * height, grey.clone());
        let mut legacy_det = PatternDetector::new(key, band, width, width * height, grey);
        let mut pooled_staging = Staging::default();
        let mut legacy_staging = Staging::default();
        let mut worker = ReplayBatchWorkerScratch::default();
        let map_pool = MapBufferPool::default();
        let mut timeline = Timeline::new(TimeBase::new(1, 24).expect("24 fps"));

        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let make_blocks = |plane: &[u32]| -> (Vec<(u32, u32)>, (u32, u32)) {
            let mut ranges = vec![(u32::MAX, 0_u32); block_rows * block_cols];
            let mut fmin = u32::MAX;
            let mut fmax = 0_u32;
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    fmin = fmin.min(v);
                    fmax = fmax.max(v);
                    let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                    ranges[b].0 = ranges[b].0.min(v);
                    ranges[b].1 = ranges[b].1.max(v);
                }
            }
            (ranges, (fmin, fmax))
        };

        let mut saw_active_full = false;
        let mut saw_active_bands = false;

        // 0..14: dense (>= 50% bands -> ActiveFull O(1) swap!)
        // 14..24: sparse (< 50% bands -> ActiveBands pooled!)
        // 24..34: dense again (reuses pooled full buffer with dirty-band clearing!)
        for f in 0_u32..34 {
            let shift = (f as usize % 6) * 2;
            let mut plane = vec![lo; width * height];
            for y in 0..height {
                for x in 0..width {
                    let in_pat = if (14..24).contains(&f) {
                        y < 32 // 2 of 6 bands (< 50%) -> ActiveBands
                    } else {
                        true // 6 of 6 bands (>= 50%) -> ActiveFull
                    };
                    if in_pat && ((x + shift) / 4).is_multiple_of(2) {
                        plane[y * width + x] = hi;
                    }
                }
            }
            let (block_ranges, range) = make_blocks(&plane);
            worker.lum_q.resize(plane.len(), 0);
            quantize_row(&plane, &mut worker.lum_q);
            timeline.push(i64::from(f));
            let number = timeline.frames();

            let specs = [PatternDetector::batch_stage_spec(
                key, band, None, false, false,
            )];
            let mut gp = PatternDetector::precompute_group_rm_q(
                &specs,
                &plane,
                true,
                &block_ranges,
                width,
                range,
                &[],
                &mut worker,
                Some(&map_pool),
            );
            match &gp.stages[0].map {
                PrecomputedMap::ActiveFull { .. } => saw_active_full = true,
                PrecomputedMap::ActiveBands { .. } => saw_active_bands = true,
                _ => {}
            }
            let pre_stage = gp.stages.pop();
            pooled_det.scan_with_precomputed(
                number,
                &plane,
                false,
                range,
                &timeline,
                &bands,
                &mut pooled_staging,
                pre_stage,
                None,
                None,
                None,
                None,
                Some(&map_pool),
            );
            legacy_det.scan(
                number,
                &plane,
                false,
                range,
                &timeline,
                &bands,
                &mut legacy_staging,
            );
            let m_pooled = pooled_det.measure(i128::from(f) + 1, &timeline, &bands);
            let m_legacy = legacy_det.measure(i128::from(f) + 1, &timeline, &bands);
            assert_eq!(
                format!("{:?}", m_pooled.map(|m| m.to_owned())),
                format!("{:?}", m_legacy.map(|m| m.to_owned())),
                "frame {f}: pooled ActiveFull/ActiveBands O(1)-swap must match legacy bit-exact"
            );
        }
        assert!(saw_active_full, "dense >=50% frames must emit ActiveFull");
        assert!(saw_active_bands, "sparse <50% frames must emit ActiveBands");
        assert!(
            !map_pool
                .full
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_empty(),
            "evicted full maps must recycle back into MapBufferPool"
        );
        assert!(
            !map_pool
                .compact
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_empty(),
            "consumed compact band buffers must recycle back into MapBufferPool"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 188 differential test for pre-emit NHK follower identity check on agreeing and diverging bright frames"
    )]
    fn wave188_pre_emit_follower_identity_check_matches_direct_bit_exact() {
        use crate::pattern::scan_q::quantize_row;
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (128_usize, 96_usize);
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).expect("width"),
            u32::try_from(height).expect("height"),
        );
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let crit_wide = NHK_JBA_2020.luminance_flash.critical_difference;
        let crit_peer = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let cutoff = crit_wide
            .disagreement_cutoff(crit_peer)
            .expect("160 cd/m2 cutoff");

        let itu_key = DetectorKey {
            photometry: 0,
            critical_difference: crit_wide,
            least_pairs: 6,
            checkerboards_exempt: true,
            time_on_screen: Interval::fraction(1, 2),
        };
        let nhk_key = DetectorKey {
            photometry: 0,
            critical_difference: crit_peer,
            least_pairs: 6,
            checkerboards_exempt: true,
            time_on_screen: Interval::fraction(1, 2),
        };

        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let make_blocks = |plane: &[u32]| {
            let mut ranges = vec![(u32::MAX, 0_u32); block_rows * block_cols];
            let mut fmin = u32::MAX;
            let mut fmax = 0_u32;
            let mut cmin: Option<u32> = None;
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    fmin = fmin.min(v);
                    fmax = fmax.max(v);
                    if v >= cutoff {
                        cmin = Some(cmin.map_or(v, |m| m.min(v)));
                    }
                    let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                    ranges[b].0 = ranges[b].0.min(v);
                    ranges[b].1 = ranges[b].1.max(v);
                }
            }
            (ranges, (fmin, fmax), vec![(cutoff, cmin)])
        };

        // Case (a1): Agreeing bright frame (sparse < 50% bands -> ActiveBands):
        //   - rows 0..8: bright specular bump (185 <-> 230 cd/m^2, >= 180 cd/m^2 cutoff, triggers
        //     `within_disagrees && !pair_identical`)
        //   - rows 64..96: dark high-contrast vertical stripes (15 <-> 140 cd/m^2, < 180 cutoff)
        let mut agreeing_sparse = vec![20 * cd; width * height];
        for y in 0..8 {
            for x in 0..width {
                agreeing_sparse[y * width + x] = if x < 64 { 185 * cd } else { 230 * cd };
            }
        }
        for y in 64..96 {
            for x in 0..width {
                agreeing_sparse[y * width + x] = if (x / 4).is_multiple_of(2) {
                    140 * cd
                } else {
                    15 * cd
                };
            }
        }

        // Case (a2): Agreeing bright frame (dense >= 50% bands -> ActiveFull):
        //   - rows 0..8: bright specular bump (185 <-> 230 cd/m^2, triggers
        //     `within_disagrees && !pair_identical` and sends diverged `DownRight`/`DownLeft`
        //     diagonals straight through the surviving stripe tiles below!)
        //   - rows 32..96: dark high-contrast vertical stripes (15 <-> 140 cd/m^2, 4/6 bands
        //     = 67% >= 50% -> `ActiveFull`, separated from the specular bump by rows 8..32 so
        //     the specular edge cannot harmonically merge into diagonal stripe runs!)
        let mut agreeing_dense = vec![20 * cd; width * height];
        for y in 0..8 {
            for x in 0..width {
                agreeing_dense[y * width + x] = if x < 64 { 185 * cd } else { 230 * cd };
            }
        }
        for y in 32..96 {
            for x in 0..width {
                agreeing_dense[y * width + x] = if (x / 4).is_multiple_of(2) {
                    140 * cd
                } else {
                    15 * cd
                };
            }
        }

        // Case (b): Genuinely diverging bright frame:
        //   - rows 16..48: BRIGHT stripes (190 <-> 235 cd/m^2) -> ITU detects, NHK rejects!
        //   - rows 64..96: DARK stripes (15 <-> 140 cd/m^2) -> BOTH detect!
        let mut diverging_mixed = vec![20 * cd; width * height];
        for y in 16..48 {
            for x in 0..width {
                diverging_mixed[y * width + x] = if (x / 4).is_multiple_of(2) {
                    235 * cd
                } else {
                    190 * cd
                };
            }
        }
        for y in 64..96 {
            for x in 0..width {
                diverging_mixed[y * width + x] = if (x / 4).is_multiple_of(2) {
                    140 * cd
                } else {
                    15 * cd
                };
            }
        }

        // Case (b2): Subtle harmonic diagonal / dropped-diff case:
        //   - rows 0..8: bright specular bump (185 <-> 230 cd/m^2)
        //   - rows 16..96: dark vertical stripes (15 <-> 140 cd/m^2) where `dropped` differs when
        //     `history_only == false` (must NOT share!) while surviving `MapPixel`s match when
        //     `history_only == true` (horizontal period-4 wins over diagonal run).
        let mut diverging_dropped = vec![20 * cd; width * height];
        for y in 0..8 {
            for x in 0..width {
                diverging_dropped[y * width + x] = if x < 64 { 185 * cd } else { 230 * cd };
            }
        }
        for y in 16..96 {
            for x in 0..width {
                diverging_dropped[y * width + x] = if (x / 4).is_multiple_of(2) {
                    140 * cd
                } else {
                    15 * cd
                };
            }
        }

        let mut worker_pair = ReplayBatchWorkerScratch::default();
        let mut worker_indep = ReplayBatchWorkerScratch::default();

        for (name, plane, expect_pre_share_non_hist, expect_pre_share_hist) in [
            ("agreeing_sparse", &agreeing_sparse, Some(true), Some(true)),
            ("agreeing_dense", &agreeing_dense, Some(true), Some(true)),
            (
                "diverging_mixed",
                &diverging_mixed,
                Some(false),
                Some(false),
            ),
            ("diverging_dropped", &diverging_dropped, Some(false), None),
        ] {
            let (block_ranges, range, cutoff_mins) = make_blocks(plane);
            for history_only in [false, true] {
                let expect_share = if history_only {
                    expect_pre_share_hist
                } else {
                    expect_pre_share_non_hist
                };
                worker_pair.lum_q.resize(plane.len(), 0);
                quantize_row(plane, &mut worker_pair.lum_q);
                worker_indep.lum_q.resize(plane.len(), 0);
                quantize_row(plane, &mut worker_indep.lum_q);

                let hits_before = super::read_test_counter(&super::PRE_EMIT_SHARE_HITS);
                let pair_specs = [
                    PatternDetector::batch_stage_spec(itu_key, band, None, history_only, false),
                    PatternDetector::batch_stage_spec(
                        nhk_key,
                        band,
                        Some(cutoff),
                        history_only,
                        false,
                    ),
                ];
                let gp_pair = PatternDetector::precompute_group_rm_q(
                    &pair_specs,
                    plane,
                    true,
                    &block_ranges,
                    width,
                    range,
                    &cutoff_mins,
                    &mut worker_pair,
                    None,
                );
                let hits_after = super::read_test_counter(&super::PRE_EMIT_SHARE_HITS);

                let indep_specs = [PatternDetector::batch_stage_spec(
                    nhk_key,
                    band,
                    None,
                    history_only,
                    false,
                )];
                let gp_indep = PatternDetector::precompute_group_rm_q(
                    &indep_specs,
                    plane,
                    true,
                    &block_ranges,
                    width,
                    range,
                    &[],
                    &mut worker_indep,
                    None,
                );

                match expect_share {
                    Some(true) => {
                        assert!(
                            !gp_pair.pair_identical,
                            "{name} hist={history_only}: specular step must set pair_identical=false to exercise pre-emit check"
                        );
                        assert!(
                            hits_after > hits_before,
                            "{name} hist={history_only}: pre-emit identity check must skip follower emit!"
                        );
                        assert!(
                            matches!(gp_pair.stages[1].map, PrecomputedMap::ShareLeader),
                            "{name} hist={history_only}: follower must ShareLeader"
                        );
                        assert_ne!(
                            gp_pair.post_agree_mask & (1 << 1),
                            0,
                            "{name} hist={history_only}: post_agree_mask bit 1 must be set"
                        );
                        assert!(
                            super::precomputed_maps_identical(
                                &gp_pair.stages[0].map,
                                &gp_indep.stages[0].map,
                                width,
                                height,
                                history_only,
                            ),
                            "{name} hist={history_only}: shared leader map must match independent NHK emit bit-for-bit"
                        );
                    }
                    Some(false) => {
                        assert_eq!(
                            hits_after, hits_before,
                            "{name} hist={history_only}: diverging bright frame must NOT trigger pre-emit share"
                        );
                        assert_eq!(
                            gp_pair.post_agree_mask & (1 << 1),
                            0,
                            "{name} hist={history_only}: diverging bright frame must NOT set post_agree_mask"
                        );
                        assert!(
                            super::precomputed_maps_identical(
                                &gp_pair.stages[1].map,
                                &gp_indep.stages[0].map,
                                width,
                                height,
                                history_only,
                            ),
                            "{name} hist={history_only}: diverging follower map must match independent NHK emit bit-for-bit"
                        );
                    }
                    None => {
                        let resolved_map =
                            if matches!(gp_pair.stages[1].map, PrecomputedMap::ShareLeader) {
                                &gp_pair.stages[0].map
                            } else {
                                &gp_pair.stages[1].map
                            };
                        assert!(
                            super::precomputed_maps_identical(
                                resolved_map,
                                &gp_indep.stages[0].map,
                                width,
                                height,
                                history_only,
                            ),
                            "{name} hist={history_only}: resolved follower map must match independent NHK emit bit-for-bit"
                        );
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies history-only peer reuse and update_presence tile skipping end-to-end"
    )]
    fn wave192_update_presence_tile_skip_and_history_only_peer_reuse_bit_exact() {
        use crate::bands::BAND_ROWS;
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};

        // 1. Verify `history_only` Stage-1 `can_reuse_leader` on a bright (>= 180 cd/m^2) frame
        //    with both `< 180` coherent stripes and `>= 180` bright stripes matches independent
        //    NHK scan on every observable map/role/band_mask/elided field.
        let width = 160;
        let height = 96;
        let pixels = width * height;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let crit_wide = NHK_JBA_2020.luminance_flash.critical_difference;
        let crit_peer = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let cutoff = crit_wide
            .disagreement_cutoff(crit_peer)
            .expect("160 cd/m2 cutoff");
        let mut plane = vec![10 * LUMINANCE_UNITS_PER_CD_M2; pixels];
        for y in 0..height {
            for x in 0..width {
                if (16..48).contains(&y) && (16..96).contains(&x) {
                    let light = (x / 2) % 2 == 0;
                    plane[y * width + x] =
                        (if light { 120 } else { 10 }) * LUMINANCE_UNITS_PER_CD_M2;
                } else if (48..80).contains(&y) && (80..144).contains(&x) {
                    let light = (x / 2) % 2 == 0;
                    plane[y * width + x] =
                        (if light { 230 } else { 190 }) * LUMINANCE_UNITS_PER_CD_M2;
                }
            }
        }
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let mut block_ranges = vec![(u32::MAX, 0_u32); block_cols * block_rows];
        let mut frame_min = u32::MAX;
        let mut frame_max = 0_u32;
        for y in 0..height {
            for x in 0..width {
                let v = plane[y * width + x];
                frame_min = frame_min.min(v);
                frame_max = frame_max.max(v);
                let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                block_ranges[b].0 = block_ranges[b].0.min(v);
                block_ranges[b].1 = block_ranges[b].1.max(v);
            }
        }
        let cutoff_mins = [(cutoff, Some(190 * LUMINANCE_UNITS_PER_CD_M2))];
        let mut worker_pair = super::ReplayBatchWorkerScratch::default();
        let mut worker_indep = super::ReplayBatchWorkerScratch::default();
        worker_pair.lum_q.resize(pixels, 0);
        super::scan_q::quantize_row(&plane, &mut worker_pair.lum_q);
        worker_indep.lum_q.clone_from(&worker_pair.lum_q);
        let key_wide = DetectorKey {
            photometry: 0,
            critical_difference: crit_wide,
            least_pairs: 5,
            checkerboards_exempt: true,
            time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
        };
        let key_peer = DetectorKey {
            photometry: 0,
            critical_difference: crit_peer,
            least_pairs: 5,
            checkerboards_exempt: true,
            time_on_screen: NHK_JBA_2020.pattern.unwrap().time_on_screen,
        };
        let specs_pair = [
            PatternDetector::batch_stage_spec(key_wide, band, None, true, false),
            PatternDetector::batch_stage_spec(key_peer, band, Some(cutoff), true, false),
        ];
        let gp_pair = PatternDetector::precompute_group_rm_q(
            &specs_pair,
            &plane,
            true,
            &block_ranges,
            width,
            (frame_min, frame_max),
            &cutoff_mins,
            &mut worker_pair,
            None,
        );
        let specs_indep = [PatternDetector::batch_stage_spec(
            key_peer, band, None, true, false,
        )];
        let gp_indep = PatternDetector::precompute_group_rm_q(
            &specs_indep,
            &plane,
            true,
            &block_ranges,
            width,
            (frame_min, frame_max),
            &cutoff_mins,
            &mut worker_indep,
            None,
        );
        assert!(
            super::precomputed_maps_identical(
                &gp_pair.stages[1].map,
                &gp_indep.stages[0].map,
                width,
                height,
                true,
            ),
            "history_only can_reuse_leader must match independent NHK scan bit-for-bit"
        );

        // 2. Verify `update_presence` with `before_roles` / `roles` tile skipping matches full
        //    unskipped pixel scan across active -> partial -> returned -> repeat -> empty -> active!
        let bands = Bands::with_threads(width, core::num::NonZeroUsize::new(2).unwrap()).unwrap();
        let grey = GreyCodes::new((0..256).map(|c| c * c * 200).collect());
        let mut det = PatternDetector::new(key_wide, band, width, pixels, grey);
        let mut ref_first = vec![0_u32; pixels];
        let mut ref_last = vec![0_u32; pixels];
        let mut ref_returned = vec![false; pixels];
        let mut prev_map = vec![MapPixel::default(); pixels];
        let mut staging = Staging::default();
        let mut timeline = Timeline::new(crate::frame::TimeBase::new(1, 25).unwrap());

        let make_region_plane = |x_range: core::ops::Range<usize>,
                                 y_range: core::ops::Range<usize>| {
            let mut p = vec![10 * LUMINANCE_UNITS_PER_CD_M2; pixels];
            for y in y_range {
                for x in x_range.clone() {
                    let light = (x / 2) % 2 == 0;
                    p[y * width + x] = (if light { 140 } else { 10 }) * LUMINANCE_UNITS_PER_CD_M2;
                }
            }
            p
        };
        let planes_seq = [
            make_region_plane(16..80, 16..48),  // frame 1: region A
            make_region_plane(64..128, 32..64), // frame 2: region B (overlaps A, leaves part of A)
            make_region_plane(16..80, 16..48),  // frame 3: region A returns within gap!
            make_region_plane(16..80, 16..48),  // frame 4: repeat
            make_region_plane(0..0, 0..0),      // frame 5: empty
            make_region_plane(16..80, 16..48),  // frame 6: returns after empty
        ];
        for (idx, p) in planes_seq.iter().enumerate() {
            let number = u32::try_from(idx + 1).unwrap();
            timeline.push(i64::try_from(idx).unwrap());
            let same_lum = idx == 3;
            let pmin = *p.iter().min().unwrap();
            let pmax = *p.iter().max().unwrap();
            det.scan_with_precomputed(
                number,
                p,
                same_lum,
                (pmin, pmax),
                &timeline,
                &bands,
                &mut staging,
                None,
                None,
                None,
                None,
                None,
                None,
            );
            let gap_from = timeline.oldest_within(number, key_wide.time_on_screen);
            if number == 1 {
                for i in 0..pixels {
                    ref_first[i] = u32::from(det.map[i].pairs != 0);
                    ref_returned[i] = false;
                }
            } else if same_lum {
                ref_returned.fill(false);
            } else {
                for i in 0..pixels {
                    ref_returned[i] = false;
                    if prev_map[i].pairs != 0 {
                        if det.map[i].pairs == 0 {
                            ref_last[i] = number - 1;
                        }
                    } else if det.map[i].pairs != 0 {
                        let gap = ref_last[i] != 0 && ref_last[i] + 1 >= gap_from;
                        ref_returned[i] = gap;
                        if !gap {
                            ref_first[i] = number;
                        }
                    }
                }
            }
            assert_eq!(det.first, ref_first, "frame {number}: first mismatch");
            assert_eq!(det.last, ref_last, "frame {number}: last mismatch");
            let derived_returned: Vec<bool> = (0..pixels)
                .map(|i| {
                    number > 1
                        && !same_lum
                        && prev_map[i].pairs == 0
                        && det.map[i].pairs != 0
                        && det.last[i] != 0
                        && det.last[i] + 1 >= gap_from
                })
                .collect();
            assert_eq!(
                derived_returned, ref_returned,
                "frame {number}: last_and_gap derived returned mismatch"
            );
            prev_map = det.map.as_ref().clone();
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies follower history-only reuse and MOTION_SKIP_COUNTERS across full timeline"
    )]
    fn wave197_follower_can_reuse_history_only_presence_view_and_skip_returned_match_full_bit_exact()
     {
        use crate::pattern::{Band, DetectorKey, ReplayBatchWorkerScratch};
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};
        use core::num::NonZeroUsize;

        let width = 160_usize;
        let height = 96_usize;
        let pixels = width * height;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let itu_crit = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let nhk_crit = NHK_JBA_2020.luminance_flash.critical_difference;
        let cutoff = 180 * LUMINANCE_UNITS_PER_CD_M2;
        let itu_key = DetectorKey {
            photometry: 0,
            critical_difference: itu_crit,
            least_pairs: 5,
            checkerboards_exempt: false,
            time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
        };
        let nhk_key = DetectorKey {
            photometry: 0,
            critical_difference: nhk_crit,
            least_pairs: 5,
            checkerboards_exempt: false,
            time_on_screen: NHK_JBA_2020.pattern.unwrap().time_on_screen,
        };

        // 1. Verify `precompute_group_rm_q` with `[ITU, NHK]` across:
        //    - dark frame (< 180 cd/m^2, !within_disagrees -> follower ShareLeader, leader PresenceOnly)
        //    - bright frame (>= 180 cd/m^2, pair_identical -> follower ShareLeader, leader PresenceOnly)
        //    - bright diverging frame (>= 180 cd/m^2, !pair_identical -> follower can_reuse_leader)
        //    - mixed (leader.history_only=true, follower.history_only=false)
        let build_plane = |bright_cd: u32, add_diverging_patch: bool| -> Vec<u32> {
            let mut plane = vec![10 * LUMINANCE_UNITS_PER_CD_M2; pixels];
            // Main coherent vertical stripe block.
            for y in 16..64_usize {
                for x in 16..96_usize {
                    if (x / 2).is_multiple_of(2) {
                        plane[y * width + x] = bright_cd * LUMINANCE_UNITS_PER_CD_M2;
                    }
                }
            }
            // Isolated 1-tile texture patch (pruned by PresenceOnly on history_only!).
            for y in 72..84_usize {
                for x in 120..144_usize {
                    if (x / 2).is_multiple_of(2) {
                        plane[y * width + x] = 90 * LUMINANCE_UNITS_PER_CD_M2;
                    }
                }
            }
            if add_diverging_patch {
                // High-luminance step where ITU (dark_max=160) vs NHK (dark_max=180) diverge:
                // darker = 185 cd/m^2, brighter = 210 cd/m^2.
                for y in 16..48_usize {
                    for x in 104..152_usize {
                        plane[y * width + x] = if (x / 2).is_multiple_of(2) {
                            210 * LUMINANCE_UNITS_PER_CD_M2
                        } else {
                            185 * LUMINANCE_UNITS_PER_CD_M2
                        };
                    }
                }
            }
            plane
        };

        let cases = [
            ("dark_agree", build_plane(120, false), true, true),
            ("bright_pair_identical", build_plane(200, false), true, true),
            ("bright_diverging", build_plane(200, true), true, true),
            ("mixed_hist_dark", build_plane(120, false), true, false),
            ("mixed_hist_bright_div", build_plane(200, true), true, false),
        ];
        let mut worker = ReplayBatchWorkerScratch::default();
        let mut ref_worker = ReplayBatchWorkerScratch::default();
        for (label, plane, h0, h1) in &cases {
            let mut block_ranges = Vec::new();
            let block_cols = width.div_ceil(BAND_ROWS);
            let block_rows = height.div_ceil(BAND_ROWS);
            for by in 0..block_rows {
                for bx in 0..block_cols {
                    let mut lo = u32::MAX;
                    let mut hi = 0_u32;
                    for y in (by * BAND_ROWS)..((by + 1) * BAND_ROWS).min(height) {
                        for x in (bx * BAND_ROWS)..((bx + 1) * BAND_ROWS).min(width) {
                            let v = plane[y * width + x];
                            lo = lo.min(v);
                            hi = hi.max(v);
                        }
                    }
                    block_ranges.push((lo, hi));
                }
            }
            let fmin = *plane.iter().min().unwrap();
            let fmax = *plane.iter().max().unwrap();
            let cutoff_min = plane.iter().copied().filter(|&v| v >= cutoff).min();
            let cutoff_mins = [(cutoff, cutoff_min)];
            let specs = [
                PatternDetector::batch_stage_spec(itu_key, band, None, *h0, false),
                PatternDetector::batch_stage_spec(nhk_key, band, Some(cutoff), *h1, false),
            ];
            let group = PatternDetector::precompute_group_rm_q(
                &specs,
                plane,
                false,
                &block_ranges,
                width,
                (fmin, fmax),
                &cutoff_mins,
                &mut worker,
                None,
            );
            // Reference: independent single-stage full (`history_only = false`) scans for ITU & NHK.
            let ref0 = PatternDetector::precompute_group_rm_q(
                &[PatternDetector::batch_stage_spec(
                    itu_key, band, None, false, false,
                )],
                plane,
                false,
                &block_ranges,
                width,
                (fmin, fmax),
                &cutoff_mins,
                &mut ref_worker,
                None,
            );
            let ref1 = PatternDetector::precompute_group_rm_q(
                &[PatternDetector::batch_stage_spec(
                    nhk_key, band, None, false, false,
                )],
                plane,
                false,
                &block_ranges,
                width,
                (fmin, fmax),
                &cutoff_mins,
                &mut ref_worker,
                None,
            );
            assert!(
                precomputed_maps_identical(
                    &group.stages[0].map,
                    &ref0.stages[0].map,
                    width,
                    height,
                    *h0
                ),
                "{label}: leader ITU map mismatch against independent full scan"
            );
            let follower_map = match &group.stages[1].map {
                PrecomputedMap::ShareLeader => &group.stages[0].map,
                other => other,
            };
            assert!(
                precomputed_maps_identical(follower_map, &ref1.stages[0].map, width, height, *h1),
                "{label}: follower NHK map mismatch against independent full scan"
            );
        }

        // 2. Verify `MOTION_SKIP_COUNTERS` (`skip_returned = true` in `update_presence` +
        //    `skip_window_counters = true` in `MotionWindow`) matches unelided `PatternDetector`
        //    bit-for-bit on queried frames after a > 1.0s history_only prefix!
        let bands = Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap();
        let grey = GreyCodes::new((0..256).map(|c| c * c * 200).collect());
        let mut full_det = PatternDetector::new(itu_key, band, width, pixels, grey.clone());
        let mut fast_det = PatternDetector::new(itu_key, band, width, pixels, grey);
        let mut full_staging = Staging::default();
        let mut fast_staging = Staging::default();
        let mut timeline = Timeline::new(TimeBase::new(1, 25).unwrap());
        let mut full_timeline = Timeline::new(TimeBase::new(1, 25).unwrap());
        for n in 1..=50_u32 {
            full_timeline.push(i64::from(n - 1));
        }
        let query_frame = 45_u32;
        let turn_start =
            full_timeline.oldest_within(query_frame, crate::pattern::motion::TURN_MEMORY);
        for n in 1..=50_u32 {
            timeline.push(i64::from(n - 1));
            let phase = usize::try_from(n % 4).unwrap();
            let mut plane = vec![10 * LUMINANCE_UNITS_PER_CD_M2; pixels];
            if (n % 9) != 0 {
                for y in 16..64 {
                    for x in 16..112 {
                        if usize::midpoint(x, phase).is_multiple_of(2) {
                            plane[y * width + x] = 140 * LUMINANCE_UNITS_PER_CD_M2;
                        }
                    }
                }
            }
            let same_lum = n == 12 || n == 47;
            let fmin = *plane.iter().min().unwrap();
            let fmax = *plane.iter().max().unwrap();
            let lum_arc = Arc::new(plane.clone());
            full_det.history_only = false;
            full_det.set_still_skip_mode(PatternDetector::STILL_FULL);
            full_det.scan_with_precomputed(
                n,
                &plane,
                same_lum,
                (fmin, fmax),
                &timeline,
                &bands,
                &mut full_staging,
                None,
                None,
                None,
                Some(&lum_arc),
                None,
                None,
            );
            let cur = n >= query_frame;
            let mode = if cur {
                PatternDetector::STILL_FULL
            } else if n < turn_start {
                PatternDetector::STILL_SKIP_ALL | PatternDetector::MOTION_SKIP_COUNTERS
            } else {
                PatternDetector::STILL_FULL
            };
            fast_det.history_only = !cur;
            fast_det.set_still_skip_mode(mode);
            fast_det.scan_with_precomputed(
                n,
                &plane,
                same_lum,
                (fmin, fmax),
                &timeline,
                &bands,
                &mut fast_staging,
                None,
                None,
                None,
                Some(&lum_arc),
                None,
                None,
            );
            assert_eq!(fast_det.first, full_det.first, "frame {n}: first mismatch");
            assert_eq!(fast_det.last, full_det.last, "frame {n}: last mismatch");
            if cur {
                let end = i128::from(n);
                let m_full = full_det.measure(end, &timeline, &bands).unwrap();
                let m_fast = fast_det.measure(end, &timeline, &bands).unwrap();
                assert_eq!(
                    m_fast.patterns, m_full.patterns,
                    "frame {n}: measured patterns mismatch after MOTION_SKIP_COUNTERS"
                );
                assert_eq!(
                    fast_det.classes, full_det.classes,
                    "frame {n}: classes mismatch after MOTION_SKIP_COUNTERS"
                );
            } else {
                full_det.skip_area();
                fast_det.skip_area();
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 205 soundness test for NHK early ShareLeader bypass across small/weak/strong diverged lanes and 3/4 use_full threshold"
    )]
    fn wave205_nhk_early_share_leader_bypass_soundness() {
        use super::super::scan_q::quantize_row;
        use super::{EARLY_SHARE_BYPASS_HITS, PrecomputedMap, ReplayBatchWorkerScratch};
        use crate::bands::BAND_ROWS;
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};

        let width = 160_usize;
        let height = 128_usize; // 8 bands
        let pixels = width * height;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let itu_crit = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let nhk_crit = NHK_JBA_2020.luminance_flash.critical_difference;
        let cutoff = nhk_crit
            .disagreement_cutoff(itu_crit)
            .expect("160 cd/m2 cutoff");

        let make_blocks = |plane: &[u32]| {
            let bcols = width.div_ceil(BAND_ROWS);
            let brows = height.div_ceil(BAND_ROWS);
            let mut ranges = Vec::with_capacity(bcols * brows);
            let mut fmin = u32::MAX;
            let mut fmax = 0_u32;
            let mut cutoff_min: Option<u32> = None;
            for by in 0..brows {
                for bx in 0..bcols {
                    let mut lo = u32::MAX;
                    let mut hi = 0_u32;
                    for y in (by * BAND_ROWS)..((by + 1) * BAND_ROWS).min(height) {
                        for x in (bx * BAND_ROWS)..((bx + 1) * BAND_ROWS).min(width) {
                            let v = plane[y * width + x];
                            lo = lo.min(v);
                            hi = hi.max(v);
                            if v >= cutoff {
                                cutoff_min = Some(cutoff_min.map_or(v, |m| m.min(v)));
                            }
                        }
                    }
                    fmin = fmin.min(lo);
                    fmax = fmax.max(hi);
                    ranges.push((lo, hi));
                }
            }
            (ranges, (fmin, fmax), vec![(cutoff, cutoff_min)])
        };

        let unit = LUMINANCE_UNITS_PER_CD_M2;
        // Base frame: coherent low-luminance stripes in (x in 0..48, y in 32..64) at
        // 10 vs 80 cd/m^2 (identical for ITU and NHK). Its block rows (2..4), block cols (0..3),
        // rows (32..64), cols (0..48), DR (-63..15), and DL (32..110) are completely disjoint from
        // the top-right corner (x in 136..160, y in 0..4: by=0, bx=8..10, DR=133..159, DL=136..162).
        let base_plane = || {
            let mut plane = vec![10 * unit; pixels];
            for y in 32..64_usize {
                for x in 0..48_usize {
                    if (x / 2).is_multiple_of(2) {
                        plane[y * width + x] = 80 * unit;
                    }
                }
            }
            plane
        };

        // Case A: Single 1-row-tall bright specular step on row 0 (185 -> 225):
        // Row 0 diverges (`wide` sees 1 transition -> w_raw=2, w_raw+1=3 < 4; `peer` sees 0 ->
        // p_raw=1, p_raw+1=2 < 4) while all cols/DR/DL drop immediately to 10 (identical for wide
        // & peer) -> bypass MUST fire for BOTH checkerboards_exempt = true and false!
        let mut plane_small_bump = base_plane();
        for (x, px) in plane_small_bump.iter_mut().take(width).enumerate() {
            *px = if x >= 152 { 225 * unit } else { 185 * unit };
        }

        // Case B: Bright weak-chain patch in disjoint top-right (10 -> 185 -> 225 -> 185 -> 225):
        // Diverged row lanes have w_raw = 4 (w_raw + 1 = 5: >= 4 = 2 * LEAST_PAIRS, yet < 10 = 2 * least_pairs)!
        // - When checkerboards_exempt = true (min_edges = 4): bypass MUST NOT fire!
        // - When checkerboards_exempt = false (min_edges = 10): bypass MUST fire and stay bit-exact!
        let mut plane_weak_diverge = base_plane();
        for y in 0..4_usize {
            for x in 136..160_usize {
                plane_weak_diverge[y * width + x] = match x {
                    136..142 | 148..154 => 185 * unit,
                    _ => 225 * unit,
                };
            }
        }

        // Case C: Bright strong-chain patch (8 pairs = 16 edges at 185 vs 225 cd/m^2):
        // w_raw + 1 >= 10 -> bypass MUST NOT fire for either checkerboards_exempt value!
        let mut plane_strong_diverge = base_plane();
        for y in 72..112_usize {
            for x in 16..112_usize {
                plane_strong_diverge[y * width + x] = if (x / 2).is_multiple_of(2) {
                    225 * unit
                } else {
                    185 * unit
                };
            }
        }

        let mut worker_pair = ReplayBatchWorkerScratch::default();
        let mut worker_indep = ReplayBatchWorkerScratch::default();

        for checkerboards_exempt in [true, false] {
            let itu_key = DetectorKey {
                photometry: 0,
                critical_difference: itu_crit,
                least_pairs: 5,
                checkerboards_exempt,
                time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
            };
            let nhk_key = DetectorKey {
                photometry: 0,
                critical_difference: nhk_crit,
                least_pairs: 5,
                checkerboards_exempt,
                time_on_screen: NHK_JBA_2020.pattern.unwrap().time_on_screen,
            };

            let cases: &[(&str, &[u32], bool)] = &[
                ("small_specular_bump", &plane_small_bump, true),
                (
                    "weak_diverged_lane",
                    &plane_weak_diverge,
                    !checkerboards_exempt,
                ),
                ("strong_diverged_lane", &plane_strong_diverge, false),
            ];

            for &(name, plane, expect_bypass) in cases {
                let (block_ranges, range, cutoff_mins) = make_blocks(plane);
                for history_only in [false, true] {
                    worker_pair.lum_q.resize(plane.len(), 0);
                    quantize_row(plane, &mut worker_pair.lum_q);
                    worker_indep.lum_q.resize(plane.len(), 0);
                    quantize_row(plane, &mut worker_indep.lum_q);

                    let hits_before = super::read_test_counter(&EARLY_SHARE_BYPASS_HITS);
                    let pair_specs = [
                        PatternDetector::batch_stage_spec(itu_key, band, None, history_only, false),
                        PatternDetector::batch_stage_spec(
                            nhk_key,
                            band,
                            Some(cutoff),
                            history_only,
                            false,
                        ),
                    ];
                    let gp_pair = PatternDetector::precompute_group_rm_q(
                        &pair_specs,
                        plane,
                        true,
                        &block_ranges,
                        width,
                        range,
                        &cutoff_mins,
                        &mut worker_pair,
                        None,
                    );
                    let hits_after = super::read_test_counter(&EARLY_SHARE_BYPASS_HITS);

                    let indep_specs = [PatternDetector::batch_stage_spec(
                        nhk_key,
                        band,
                        None,
                        history_only,
                        false,
                    )];
                    let gp_indep = PatternDetector::precompute_group_rm_q(
                        &indep_specs,
                        plane,
                        true,
                        &block_ranges,
                        width,
                        range,
                        &[],
                        &mut worker_indep,
                        None,
                    );

                    assert!(
                        !gp_pair.pair_identical,
                        "{name} chk={checkerboards_exempt} hist={history_only}: must have !pair_identical"
                    );
                    if expect_bypass {
                        assert!(
                            hits_after > hits_before,
                            "{name} chk={checkerboards_exempt} hist={history_only}: early ShareLeader bypass must fire"
                        );
                        assert!(
                            matches!(gp_pair.stages[1].map, PrecomputedMap::ShareLeader),
                            "{name} chk={checkerboards_exempt} hist={history_only}: follower must ShareLeader"
                        );
                        assert_ne!(
                            gp_pair.post_agree_mask & (1 << 1),
                            0,
                            "{name} chk={checkerboards_exempt} hist={history_only}: post_agree_mask bit 1 must be set"
                        );
                    } else {
                        assert_eq!(
                            hits_after, hits_before,
                            "{name} chk={checkerboards_exempt} hist={history_only}: early ShareLeader bypass MUST NOT fire on >= min_edges diverged lane"
                        );
                    }

                    let resolved_follower =
                        if matches!(gp_pair.stages[1].map, PrecomputedMap::ShareLeader) {
                            &gp_pair.stages[0].map
                        } else {
                            &gp_pair.stages[1].map
                        };
                    assert!(
                        super::precomputed_maps_identical(
                            resolved_follower,
                            &gp_indep.stages[0].map,
                            width,
                            height,
                            history_only,
                        ),
                        "{name} chk={checkerboards_exempt} hist={history_only}: follower map must match independent NHK scan bit-for-bit"
                    );
                }
            }
        }

        // Verify tightened `use_full` threshold (>= 3/4 of num_bands):
        // With 8 bands, 5 active bands (5/8 = 62.5% < 75%) stays `ActiveBands`,
        // while 6 active bands (6/8 = 75%) uses `ActiveFull`.
        let key_full = DetectorKey {
            photometry: 0,
            critical_difference: itu_crit,
            least_pairs: 5,
            checkerboards_exempt: false,
            time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
        };
        for (active_rows, expect_full) in [(5 * BAND_ROWS, false), (6 * BAND_ROWS, true)] {
            let mut plane = vec![10 * unit; pixels];
            for y in 0..active_rows {
                for x in 16..112_usize {
                    if (x / 2).is_multiple_of(2) {
                        plane[y * width + x] = 80 * unit;
                    }
                }
            }
            let (block_ranges, range, _) = make_blocks(&plane);
            worker_pair.lum_q.resize(plane.len(), 0);
            quantize_row(&plane, &mut worker_pair.lum_q);
            let specs = [PatternDetector::batch_stage_spec(
                key_full, band, None, false, false,
            )];
            let gp = PatternDetector::precompute_group_rm_q(
                &specs,
                &plane,
                true,
                &block_ranges,
                width,
                range,
                &[],
                &mut worker_pair,
                None,
            );
            assert_eq!(
                matches!(gp.stages[0].map, PrecomputedMap::ActiveFull { .. }),
                expect_full,
                "active_rows={active_rows}: use_full threshold must be >= 3/4 of num_bands without map_pool"
            );
        }
        // With `map_pool = Some(...)`, `use_full` lowers to >= 1/2 of num_bands (4/8 = 50% -> ActiveFull,
        // 3/8 = 37.5% -> ActiveBands) so busy frames swap pooled Arc pointers in 0 ms.
        let pool = super::MapBufferPool::default();
        for (active_rows, expect_full) in [(3 * BAND_ROWS, false), (4 * BAND_ROWS, true)] {
            let mut plane = vec![10 * unit; pixels];
            for y in 0..active_rows {
                for x in 16..112_usize {
                    if (x / 2).is_multiple_of(2) {
                        plane[y * width + x] = 80 * unit;
                    }
                }
            }
            let (block_ranges, range, _) = make_blocks(&plane);
            worker_pair.lum_q.resize(plane.len(), 0);
            quantize_row(&plane, &mut worker_pair.lum_q);
            let specs = [PatternDetector::batch_stage_spec(
                key_full, band, None, false, false,
            )];
            let gp = PatternDetector::precompute_group_rm_q(
                &specs,
                &plane,
                true,
                &block_ranges,
                width,
                range,
                &[],
                &mut worker_pair,
                Some(&pool),
            );
            assert_eq!(
                matches!(gp.stages[0].map, PrecomputedMap::ActiveFull { .. }),
                expect_full,
                "active_rows={active_rows}: use_full threshold must be >= 1/2 of num_bands with map_pool"
            );
            PatternDetector::recycle_precomputed_group_opaque(Box::new(gp), &pool);
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 212 differential test verifying parallel install_active_bands across >= 16 bands, partial tail band, and dirty-band clears"
    )]
    fn parallel_install_active_bands_matches_sequential_bit_exact() {
        use crate::frame::TimeBase;
        use crate::rule_set::ITU_R_BT1702_3;
        use crate::viewing_condition::ViewingCondition;
        use core::num::NonZeroUsize;

        let width = 160_usize;
        // 22 bands: 21 full 16-row bands + 1 partial 4-row tail band.
        let height = 21 * BAND_ROWS + 4;
        let pixels = width * height;
        let unit = crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let key = DetectorKey {
            photometry: 0,
            critical_difference: ITU_R_BT1702_3.luminance_flash.critical_difference,
            least_pairs: 5,
            checkerboards_exempt: true,
            time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
        };
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).expect("width"),
            u32::try_from(height).expect("height"),
        );
        let tiles = Tiles::new(band.tile, width, height);
        let seq_bands = Bands::new(width);
        let par_bands = Bands::with_threads(width, NonZeroUsize::new(4).expect("4 threads"))
            .expect("thread pool");
        let grey = GreyCodes::new(vec![0; 256]);
        let mut det_seq = PatternDetector::new(key, band, width, pixels, grey.clone());
        let mut det_par = PatternDetector::new(key, band, width, pixels, grey);
        let mut st_seq = Staging::default();
        let mut st_par = Staging::default();
        let mut timeline = Timeline::new(TimeBase::new(1, 30).expect("30 fps"));

        // Four frames exercising:
        // 1. 18 active bands (parallel copy, including partial tail band 21)
        // 2. 17 shifted active bands (parallel copy + parallel clear of old bands)
        // 3. 3 active bands with 17 prior dirty bands (touched_bands >= 16 -> parallel clear + copy)
        // 4. 2 active bands with 3 prior dirty bands (touched_bands < 16 -> sequential path)
        let active_band_sets: &[&[usize]] = &[
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 21],
            &[3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19],
            &[0, 10, 21],
            &[1, 2],
        ];
        let lum_plane = vec![40 * unit; pixels];

        for (frame_idx, active_list) in active_band_sets.iter().enumerate() {
            timeline.push(i64::try_from(frame_idx).unwrap());
            let number = timeline.frames();
            let mut band_mask = [0_u64; 2];
            let mut active_bands_data = Vec::new();
            for &b in *active_list {
                band_mask[b >> 6] |= 1_u64 << (b & 63);
                let start = Bands::first_row(b) * width;
                let end = (start + BAND_ROWS * width).min(pixels);
                let mut px =
                    MapPixel::with_pairs(u8::try_from(((b + frame_idx) % 10) + 1).unwrap());
                px.to_start = u16::try_from(b & 7).unwrap();
                px.to_end = u16::try_from((b + 3) & 7).unwrap();
                px = px.with_period(u32::try_from(64 + b * 4).unwrap());
                active_bands_data.resize(active_bands_data.len() + (end - start), px);
            }
            let roles = vec![TileRole::Dropped; tiles.count()];
            let dropped = Dropped::default();
            let make_pre = || PrecomputedStage {
                map: PrecomputedMap::ActiveBands {
                    band_mask,
                    active_bands: active_bands_data.clone(),
                    roles: roles.clone(),
                    dropped,
                    elided: false,
                },
                plateau: PrecomputedPlateau::Empty,
            };

            det_seq.scan_with_precomputed(
                number,
                &lum_plane,
                false,
                (40 * unit, 40 * unit),
                &timeline,
                &seq_bands,
                &mut st_seq,
                Some(make_pre()),
                None,
                None,
                None,
                None,
                None,
            );
            det_par.scan_with_precomputed(
                number,
                &lum_plane,
                false,
                (40 * unit, 40 * unit),
                &timeline,
                &par_bands,
                &mut st_par,
                Some(make_pre()),
                None,
                None,
                None,
                None,
                None,
            );

            assert_eq!(det_par.map, det_seq.map, "frame {frame_idx}: map mismatch");
            assert_eq!(
                det_par.before, det_seq.before,
                "frame {frame_idx}: before map mismatch"
            );
            assert_eq!(
                det_par.band_has_map, det_seq.band_has_map,
                "frame {frame_idx}: band_has_map mismatch"
            );
            assert_eq!(
                det_par.band_has_before, det_seq.band_has_before,
                "frame {frame_idx}: band_has_before mismatch"
            );
            assert_eq!(
                det_par.roles, det_seq.roles,
                "frame {frame_idx}: roles mismatch"
            );
            assert_eq!(
                det_par.map_is_empty, det_seq.map_is_empty,
                "frame {frame_idx}: map_is_empty mismatch"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 212 differential test verifying Stage-1 zero-dirty-tiles roles skip matches independent NHK scan bit-for-bit"
    )]
    fn stage1_zero_dirty_tiles_fast_path_skips_roles_and_matches_independent_bit_exact() {
        use super::super::scan_q::quantize_row;
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};
        use crate::viewing_condition::ViewingCondition;

        let width = 160_usize;
        let height = 128_usize;
        let pixels = width * height;
        let unit = crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let itu_crit = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let nhk_crit = NHK_JBA_2020.luminance_flash.critical_difference;
        let cutoff = nhk_crit
            .disagreement_cutoff(itu_crit)
            .expect("160 cd/m2 cutoff");
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).expect("width"),
            u32::try_from(height).expect("height"),
        );

        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let make_blocks = |plane: &[u32]| {
            let mut blocks = vec![(u32::MAX, 0_u32); block_rows * block_cols];
            let mut fmin = u32::MAX;
            let mut fmax = 0_u32;
            let mut cmin = u32::MAX;
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    fmin = fmin.min(v);
                    fmax = fmax.max(v);
                    if v >= cutoff {
                        cmin = cmin.min(v);
                    }
                    let b = &mut blocks[(y / BAND_ROWS) * block_cols + (x / BAND_ROWS)];
                    b.0 = b.0.min(v);
                    b.1 = b.1.max(v);
                }
            }
            let cutoff_mins = vec![(cutoff, (cmin != u32::MAX).then_some(cmin))];
            (blocks, (fmin, fmax), cutoff_mins)
        };

        // Case 1: Identical plateau + zero dirty tiles -> hits ZERO_DIRTY_ROLES_SKIP_HITS AND
        // shares leader via symmetric `pre_emit_share` (`ShareLeader` + `post_agree_mask`).
        // (4 bright edges on rows 0..4: `w_raw + 1 = 5 >= 4` misses early bypass when
        // `checkerboards_exempt = true`, yet forms no valid chain and preserves plateau.)
        let mut plane_same_plateau = vec![10 * unit; pixels];
        for y in 32..64_usize {
            for x in 0..48_usize {
                if (x / 2).is_multiple_of(2) {
                    plane_same_plateau[y * width + x] = 80 * unit;
                }
            }
        }
        for y in 0..4_usize {
            for x in 136..160_usize {
                plane_same_plateau[y * width + x] = match x {
                    136..142 | 148..154 => 185 * unit,
                    _ => 225 * unit,
                };
            }
        }

        // Case 2: Irregular bright specular cluster (11 non-periodic transitions on rows 0..4):
        // misses early bypass for BOTH `checkerboards_exempt = true/false`, hits
        // `ZERO_DIRTY_ROLES_SKIP_HITS` (0 dirty tiles in `compact_planes`), and stays bit-exact.
        let mut plane_irregular_bright = vec![10 * unit; pixels];
        for y in 32..64_usize {
            for x in 0..48_usize {
                if (x / 2).is_multiple_of(2) {
                    plane_irregular_bright[y * width + x] = 80 * unit;
                }
            }
        }
        let widths = [1_usize, 1, 10, 10, 1, 1, 14, 14, 1, 1, 18, 18];
        for y in 0..4_usize {
            let mut x = 56_usize;
            for (i, &w) in widths.iter().enumerate() {
                let val = if i % 2 == 0 { 185 * unit } else { 225 * unit };
                for dx in 0..w {
                    if x + dx < width {
                        plane_irregular_bright[y * width + x + dx] = val;
                    }
                }
                x += w;
            }
        }

        let mut worker_pair = ReplayBatchWorkerScratch::default();
        let mut worker_indep = ReplayBatchWorkerScratch::default();

        for (label, plane, expect_share_when_chk) in [
            ("same_plateau", &plane_same_plateau, true),
            ("irregular_bright", &plane_irregular_bright, false),
        ] {
            let (block_ranges, range, cutoff_mins) = make_blocks(plane);
            for checkerboards_exempt in [true, false] {
                if label == "same_plateau" && !checkerboards_exempt {
                    // When `checkerboards_exempt = false`, `same_plateau` is already caught by
                    // `early_share_bypass`; test `checkerboards_exempt = true` for zero-dirty skip.
                    continue;
                }
                let itu_key = DetectorKey {
                    photometry: 0,
                    critical_difference: itu_crit,
                    least_pairs: 5,
                    checkerboards_exempt,
                    time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
                };
                let nhk_key = DetectorKey {
                    photometry: 0,
                    critical_difference: nhk_crit,
                    least_pairs: 5,
                    checkerboards_exempt,
                    time_on_screen: NHK_JBA_2020.pattern.unwrap().time_on_screen,
                };
                for history_only in [false, true] {
                    worker_pair.lum_q.resize(plane.len(), 0);
                    quantize_row(plane, &mut worker_pair.lum_q);
                    worker_indep.lum_q.resize(plane.len(), 0);
                    quantize_row(plane, &mut worker_indep.lum_q);

                    let skip_before = super::read_test_counter(&ZERO_DIRTY_ROLES_SKIP_HITS);
                    let pair_specs = [
                        PatternDetector::batch_stage_spec(itu_key, band, None, history_only, false),
                        PatternDetector::batch_stage_spec(
                            nhk_key,
                            band,
                            Some(cutoff),
                            history_only,
                            false,
                        ),
                    ];
                    let gp_pair = PatternDetector::precompute_group_rm_q(
                        &pair_specs,
                        plane,
                        true,
                        &block_ranges,
                        width,
                        range,
                        &cutoff_mins,
                        &mut worker_pair,
                        None,
                    );
                    let skip_after = super::read_test_counter(&ZERO_DIRTY_ROLES_SKIP_HITS);

                    let indep_specs = [PatternDetector::batch_stage_spec(
                        nhk_key,
                        band,
                        None,
                        history_only,
                        false,
                    )];
                    let gp_indep = PatternDetector::precompute_group_rm_q(
                        &indep_specs,
                        plane,
                        true,
                        &block_ranges,
                        width,
                        range,
                        &[],
                        &mut worker_indep,
                        None,
                    );

                    assert!(
                        skip_after > skip_before,
                        "{label} chk={checkerboards_exempt} hist={history_only}: zero-dirty-tiles fast path must fire"
                    );
                    if expect_share_when_chk {
                        assert!(
                            matches!(gp_pair.stages[1].map, PrecomputedMap::ShareLeader),
                            "{label} chk={checkerboards_exempt} hist={history_only}: follower must ShareLeader"
                        );
                        assert_ne!(
                            gp_pair.post_agree_mask & (1 << 1),
                            0,
                            "{label} chk={checkerboards_exempt} hist={history_only}: post_agree_mask bit 1 must be set"
                        );
                    }
                    let resolved_follower =
                        if matches!(gp_pair.stages[1].map, PrecomputedMap::ShareLeader) {
                            &gp_pair.stages[0].map
                        } else {
                            &gp_pair.stages[1].map
                        };
                    assert!(
                        super::precomputed_maps_identical(
                            resolved_follower,
                            &gp_indep.stages[0].map,
                            width,
                            height,
                            history_only,
                        ),
                        "{label} chk={checkerboards_exempt} hist={history_only}: follower map must match independent NHK scan bit-for-bit"
                    );
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 220a unit test for 1A exact plateau equivalence on bright highlights and negative bright-plateau divergence"
    )]
    fn wave220a_exact_plateau_equivalence_on_bright_scenes_matches_independent_bit_exact() {
        use super::super::scan_q::quantize_row;
        use super::{
            PRE_EMIT_SHARE_HITS, PrecomputedMap, PrecomputedPlateau, ReplayBatchWorkerScratch,
        };
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};

        let width = 160_usize;
        let height = 96_usize;
        let pixels = width * height;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let itu_crit = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let nhk_crit = NHK_JBA_2020.luminance_flash.critical_difference;
        let cutoff = itu_crit
            .disagreement_cutoff(nhk_crit)
            .expect("160 cd/m2 cutoff");
        let unit = LUMINANCE_UNITS_PER_CD_M2;
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let make_blocks = |plane: &[u32]| {
            let mut blocks = vec![(u32::MAX, 0_u32); block_rows * block_cols];
            let mut fmin = u32::MAX;
            let mut fmax = 0_u32;
            let mut cmin = u32::MAX;
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    fmin = fmin.min(v);
                    fmax = fmax.max(v);
                    if v >= cutoff {
                        cmin = cmin.min(v);
                    }
                    let b = &mut blocks[(y / BAND_ROWS) * block_cols + (x / BAND_ROWS)];
                    b.0 = b.0.min(v);
                    b.1 = b.1.max(v);
                }
            }
            let cutoff_mins = vec![(cutoff, (cmin != u32::MAX).then_some(cmin))];
            (blocks, (fmin, fmax), cutoff_mins)
        };

        // Case 1 (positive): Dark flat-stripe plateau on rows 16..48 cols 0..64 PLUS a bright
        // specular transition (`175 <-> 225 cd/m^2`, darker >= 160 so `rm_q.pair_identical == false`,
        // yet only 1 bright transition -> no bright plateau run!) on the SAME rows 16..48.
        // Previously `precomputed_plateaus_identical` saw `hi >= 160` in block-rows 1..3 and
        // returned `false`. Now exact raw-run comparison proves ITU-R and NHK/JBA match 100%!
        let mut plane_same_with_bright = vec![12 * unit; pixels];
        for y in 16..48_usize {
            for x in 0..64_usize {
                if (x / 2).is_multiple_of(2) {
                    plane_same_with_bright[y * width + x] = 90 * unit;
                }
            }
            for x in 120..132_usize {
                plane_same_with_bright[y * width + x] = 175 * unit;
            }
            for x in 132..144_usize {
                plane_same_with_bright[y * width + x] = 225 * unit;
            }
        }

        // Case 2 (negative): Dark plateau on rows 16..48 cols 0..64 PLUS a genuine bright
        // flat-stripe plateau (`180 <-> 230 cd/m^2`, >= 11 periodic transitions) on rows 16..48
        // cols 80..144. NHK/JBA detects this bright plateau while ITU-R does NOT -> MUST NOT share!
        let mut plane_diverging_plateau = vec![12 * unit; pixels];
        for y in 16..48_usize {
            for x in 0..64_usize {
                if (x / 2).is_multiple_of(2) {
                    plane_diverging_plateau[y * width + x] = 90 * unit;
                }
            }
            for x in 80..144_usize {
                plane_diverging_plateau[y * width + x] = if (x / 2).is_multiple_of(2) {
                    230 * unit
                } else {
                    180 * unit
                };
            }
        }

        let itu_key = DetectorKey {
            photometry: 0,
            critical_difference: itu_crit,
            least_pairs: 5,
            checkerboards_exempt: true,
            time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
        };
        let nhk_key = DetectorKey {
            photometry: 0,
            critical_difference: nhk_crit,
            least_pairs: 5,
            checkerboards_exempt: true,
            time_on_screen: NHK_JBA_2020.pattern.unwrap().time_on_screen,
        };

        let mut worker = ReplayBatchWorkerScratch::default();
        let mut worker_indep = ReplayBatchWorkerScratch::default();

        // Positive case: both stages have Candidates on rows 16..48 with hi >= 160, yet share!
        let (blocks1, range1, cutoffs1) = make_blocks(&plane_same_with_bright);
        worker.lum_q.resize(pixels, 0);
        quantize_row(&plane_same_with_bright, &mut worker.lum_q);
        let hits_before = super::read_test_counter(&PRE_EMIT_SHARE_HITS);
        let gp1 = PatternDetector::precompute_group_rm_q(
            &[
                PatternDetector::batch_stage_spec(itu_key, band, None, true, false),
                PatternDetector::batch_stage_spec(nhk_key, band, Some(cutoff), true, false),
            ],
            &plane_same_with_bright,
            true,
            &blocks1,
            width,
            range1,
            &cutoffs1,
            &mut worker,
            None,
        );
        let hits_after = super::read_test_counter(&PRE_EMIT_SHARE_HITS);
        assert!(
            matches!(gp1.stages[0].plateau, PrecomputedPlateau::Candidates { .. }),
            "dark flat stripes must produce non-empty plateau candidates"
        );
        assert!(
            hits_after > hits_before && matches!(gp1.stages[1].map, PrecomputedMap::ShareLeader),
            "bright non-plateau bump on same row must NOT break exact plateau equivalence / ShareLeader"
        );
        assert_ne!(
            gp1.post_agree_mask & (1 << 1),
            0,
            "post_agree_mask bit 1 must be set when plateaus are proven exact-identical"
        );

        // Negative case: bright plateau run genuinely differs -> MUST NOT set post_agree_mask!
        let (blocks2, range2, cutoffs2) = make_blocks(&plane_diverging_plateau);
        worker.lum_q.resize(pixels, 0);
        quantize_row(&plane_diverging_plateau, &mut worker.lum_q);
        worker_indep.lum_q.clone_from(&worker.lum_q);
        let gp2 = PatternDetector::precompute_group_rm_q(
            &[
                PatternDetector::batch_stage_spec(itu_key, band, None, false, false),
                PatternDetector::batch_stage_spec(nhk_key, band, Some(cutoff), false, false),
            ],
            &plane_diverging_plateau,
            true,
            &blocks2,
            width,
            range2,
            &cutoffs2,
            &mut worker,
            None,
        );
        let gp2_indep = PatternDetector::precompute_group_rm_q(
            &[PatternDetector::batch_stage_spec(
                nhk_key, band, None, false, false,
            )],
            &plane_diverging_plateau,
            true,
            &blocks2,
            width,
            range2,
            &[],
            &mut worker_indep,
            None,
        );
        assert_eq!(
            gp2.post_agree_mask & (1 << 1),
            0,
            "diverging bright plateau run MUST NOT falsely agree"
        );
        assert!(
            !matches!(gp2.stages[1].map, PrecomputedMap::ShareLeader),
            "diverging bright plateau + stripes MUST NOT ShareLeader"
        );
        assert!(
            super::precomputed_maps_identical(
                &gp2.stages[1].map,
                &gp2_indep.stages[0].map,
                width,
                height,
                false,
            ),
            "diverging case must match independent NHK scan bit-for-bit"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 220a differential test for 1D incremental roles, 1B differential band emit, and >256 diverged lines without MAX_DEEP_LINES bail"
    )]
    fn wave220a_incremental_roles_and_diff_emit_match_independent_bit_exact() {
        use super::super::scan_q::quantize_row;
        use super::{
            DIFF_EMIT_HITS, INCREMENTAL_ROLES_HITS, PRE_EMIT_SHARE_HITS, PrecomputedMap,
            ReplayBatchWorkerScratch,
        };
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};

        // 320×288 gives 20×18 = 360 tiles (>256 rows!) so we exercise ActiveFull, ActiveBands,
        // incremental Stage-1 roles, differential band emit (<25% diff tiles), and >256 diverged
        // lines with 0 surviving-tile diffs (`ShareLeader` with no MAX_DEEP_LINES bail!).
        let width = 320_usize;
        let height = 288_usize;
        let pixels = width * height;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let itu_crit = ITU_R_BT1702_3.luminance_flash.critical_difference;
        let nhk_crit = NHK_JBA_2020.luminance_flash.critical_difference;
        let cutoff = itu_crit
            .disagreement_cutoff(nhk_crit)
            .expect("160 cd/m2 cutoff");
        let unit = LUMINANCE_UNITS_PER_CD_M2;
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let make_blocks = |plane: &[u32]| {
            let mut blocks = vec![(u32::MAX, 0_u32); block_rows * block_cols];
            let mut fmin = u32::MAX;
            let mut fmax = 0_u32;
            let mut cmin = u32::MAX;
            for y in 0..height {
                for x in 0..width {
                    let v = plane[y * width + x];
                    fmin = fmin.min(v);
                    fmax = fmax.max(v);
                    if v >= cutoff {
                        cmin = cmin.min(v);
                    }
                    let b = &mut blocks[(y / BAND_ROWS) * block_cols + (x / BAND_ROWS)];
                    b.0 = b.0.min(v);
                    b.1 = b.1.max(v);
                }
            }
            let cutoff_mins = vec![(cutoff, (cmin != u32::MAX).then_some(cmin))];
            (blocks, (fmin, fmax), cutoff_mins)
        };

        // Scene A (ActiveFull + small bright patch <10% tiles): dense dark stripes across rows
        // 0..256 (88% of bands -> ActiveFull!), plus a small bright stripe patch in rows 256..288
        // cols 0..48 (new surviving tiles in NHK/JBA -> exercises 1D incremental roles + 1B diff emit!).
        let mut scene_full_small_diff = vec![10 * unit; pixels];
        for y in 0..256_usize {
            for x in 0..256_usize {
                if (x / 3).is_multiple_of(2) {
                    scene_full_small_diff[y * width + x] = 95 * unit;
                }
            }
        }
        for y in 256..288_usize {
            for x in 0..48_usize {
                scene_full_small_diff[y * width + x] = if (x / 3).is_multiple_of(2) {
                    225 * unit
                } else {
                    175 * unit
                };
            }
        }

        // Scene B (ActiveBands + small bright checkerboard drop): sparse dark stripes across rows
        // 32..144 (7 of 18 bands -> ActiveBands!) with a small bright vertical-stripe overlay in
        // rows 32..48 cols 0..32 (triggers checkerboard drop or new diff tiles on 2 tiles!).
        let mut scene_bands_small_diff = vec![10 * unit; pixels];
        for y in 32..144_usize {
            for x in 0..240_usize {
                if (x / 3).is_multiple_of(2) {
                    scene_bands_small_diff[y * width + x] = 95 * unit;
                }
            }
        }
        for y in 32..48_usize {
            for x in 0..32_usize {
                scene_bands_small_diff[y * width + x] = if (y / 3).is_multiple_of(2) {
                    225 * unit
                } else {
                    175 * unit
                };
            }
        }

        // Scene C (>256 diverged rows, 0 surviving-tile diffs -> ShareLeader without MAX_DEEP_LINES!):
        // Dark stripes in rows 0..280 cols 0..96, PLUS irregular bright bumps (11 transitions, no
        // valid regular chain) on ALL 280 rows in cols 160..300 -> 280 > 256 diverged lines yet
        // ZERO surviving-tile diffs!
        let mut scene_over_256_zero_diff = vec![10 * unit; pixels];
        let irreg = [1_usize, 1, 10, 10, 1, 1, 14, 14, 1, 1, 18, 18];
        for y in 0..280_usize {
            for x in 0..96_usize {
                if (x / 3).is_multiple_of(2) {
                    scene_over_256_zero_diff[y * width + x] = 95 * unit;
                }
            }
            let mut x = 160_usize;
            for (i, &w) in irreg.iter().enumerate() {
                let val = if i % 2 == 0 { 185 * unit } else { 225 * unit };
                for dx in 0..w {
                    if x + dx < width {
                        scene_over_256_zero_diff[y * width + x + dx] = val;
                    }
                }
                x += w;
            }
        }

        // Scene D: deterministic pseudo-random patches of dark/bright stripes & diagonals.
        let mut scene_rand = vec![15 * unit; pixels];
        let mut seed = 0x5E12_0220_u64;
        let mut next_u32 = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 32) as u32
        };
        for by in 0..block_rows {
            for bx in 0..block_cols {
                let mode = next_u32() % 10;
                let r0 = by * BAND_ROWS;
                let c0 = bx * BAND_ROWS;
                for y in r0..(r0 + BAND_ROWS).min(height) {
                    for x in c0..(c0 + BAND_ROWS).min(width) {
                        scene_rand[y * width + x] = match mode {
                            0..=5 => {
                                if (x / 3).is_multiple_of(2) {
                                    90 * unit
                                } else {
                                    12 * unit
                                }
                            }
                            6 => {
                                if ((x + y) / 4).is_multiple_of(2) {
                                    220 * unit
                                } else {
                                    172 * unit
                                }
                            }
                            7 => {
                                if (y / 3).is_multiple_of(2) {
                                    225 * unit
                                } else {
                                    175 * unit
                                }
                            }
                            _ => 15 * unit,
                        };
                    }
                }
            }
        }

        let mut worker_pair = ReplayBatchWorkerScratch::default();
        let mut worker_indep = ReplayBatchWorkerScratch::default();
        let map_pool = MapBufferPool::default();

        let mut saw_incremental = false;
        let mut saw_diff_emit = false;
        let mut saw_over_256_share = false;

        for (label, plane) in [
            ("full_small_diff", &scene_full_small_diff),
            ("bands_small_diff", &scene_bands_small_diff),
            ("over_256_zero_diff", &scene_over_256_zero_diff),
            ("rand_mixed", &scene_rand),
        ] {
            let (blocks, range, cutoffs) = make_blocks(plane);
            for checkerboards_exempt in [false, true] {
                let itu_key = DetectorKey {
                    photometry: 0,
                    critical_difference: itu_crit,
                    least_pairs: 5,
                    checkerboards_exempt,
                    time_on_screen: ITU_R_BT1702_3.pattern.unwrap().time_on_screen,
                };
                let nhk_key = DetectorKey {
                    photometry: 0,
                    critical_difference: nhk_crit,
                    least_pairs: 5,
                    checkerboards_exempt,
                    time_on_screen: NHK_JBA_2020.pattern.unwrap().time_on_screen,
                };
                for history_only in [false, true] {
                    worker_pair.lum_q.resize(pixels, 0);
                    quantize_row(plane, &mut worker_pair.lum_q);
                    worker_indep.lum_q.clone_from(&worker_pair.lum_q);

                    let inc_before = super::read_test_counter(&INCREMENTAL_ROLES_HITS);
                    let diff_before = super::read_test_counter(&DIFF_EMIT_HITS);
                    let share_before = super::read_test_counter(&PRE_EMIT_SHARE_HITS);

                    let gp_pair = PatternDetector::precompute_group_rm_q(
                        &[
                            PatternDetector::batch_stage_spec(
                                itu_key,
                                band,
                                None,
                                history_only,
                                false,
                            ),
                            PatternDetector::batch_stage_spec(
                                nhk_key,
                                band,
                                Some(cutoff),
                                history_only,
                                false,
                            ),
                        ],
                        plane,
                        true,
                        &blocks,
                        width,
                        range,
                        &cutoffs,
                        &mut worker_pair,
                        Some(&map_pool),
                    );

                    if super::read_test_counter(&INCREMENTAL_ROLES_HITS) > inc_before {
                        saw_incremental = true;
                    }
                    if super::read_test_counter(&DIFF_EMIT_HITS) > diff_before {
                        saw_diff_emit = true;
                    }
                    if label == "over_256_zero_diff"
                        && super::read_test_counter(&PRE_EMIT_SHARE_HITS) > share_before
                        && matches!(gp_pair.stages[1].map, PrecomputedMap::ShareLeader)
                    {
                        saw_over_256_share = true;
                    }

                    let gp_indep = PatternDetector::precompute_group_rm_q(
                        &[PatternDetector::batch_stage_spec(
                            nhk_key,
                            band,
                            None,
                            history_only,
                            false,
                        )],
                        plane,
                        true,
                        &blocks,
                        width,
                        range,
                        &[],
                        &mut worker_indep,
                        None,
                    );

                    let resolved = if matches!(gp_pair.stages[1].map, PrecomputedMap::ShareLeader) {
                        &gp_pair.stages[0].map
                    } else {
                        &gp_pair.stages[1].map
                    };
                    assert!(
                        super::precomputed_maps_identical(
                            resolved,
                            &gp_indep.stages[0].map,
                            width,
                            height,
                            history_only,
                        ),
                        "{label} chk={checkerboards_exempt} hist={history_only}: Wave 220a follower map MUST match independent NHK scan bit-for-bit"
                    );
                    PatternDetector::recycle_precomputed_group_opaque(Box::new(gp_pair), &map_pool);
                }
            }
        }
        assert!(
            saw_incremental,
            "1D incremental compact_roles_and_dropped_incremental must fire"
        );
        assert!(
            saw_diff_emit,
            "1B differential band emit must fire on small-diff scenes"
        );
        assert!(
            saw_over_256_share,
            "1B must ShareLeader on >256 diverged lines with 0 surviving-tile diffs (no MAX_DEEP_LINES bail)"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test comparing fused update_presence+Stillness::hold against unfused reference across gaps, repeats, and peer sharing"
    )]
    fn fused_presence_and_hold_matches_unfused_reference_bit_for_bit() {
        use crate::pattern::still::{Observed, Stillness};
        use crate::pattern::{Band, DetectorKey};
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::ITU_R_BT1702_3;
        use core::num::NonZeroUsize;

        let width = 160_usize;
        let height = 96_usize;
        let pixels = width * height;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let pat = ITU_R_BT1702_3.pattern.expect("pattern");
        let key = DetectorKey {
            photometry: 0,
            critical_difference: ITU_R_BT1702_3.luminance_flash.critical_difference,
            least_pairs: 5,
            checkerboards_exempt: false,
            time_on_screen: pat.time_on_screen,
        };
        let bands = Bands::with_threads(width, NonZeroUsize::new(2).unwrap()).unwrap();
        let grey = GreyCodes::new((0..256).map(|c| c * c * 200).collect());

        for use_lum_arc in [true, false] {
            let mut det_fused = PatternDetector::new(key, band, width, pixels, grey.clone());
            let mut det_unfused = PatternDetector::new(key, band, width, pixels, grey.clone());
            let mut ref_still = Stillness::new(det_fused.tiles, width, pixels, grey.clone());
            let mut timeline = Timeline::new(crate::frame::TimeBase::new(1, 25).unwrap());

            let make_region = |x_range: core::ops::Range<usize>,
                               y_range: core::ops::Range<usize>,
                               phase: usize,
                               bright: u32| {
                let mut p = vec![10 * LUMINANCE_UNITS_PER_CD_M2; pixels];
                for y in y_range {
                    for x in x_range.clone() {
                        let light = usize::midpoint(x, phase).is_multiple_of(2);
                        p[y * width + x] =
                            (if light { bright } else { 10 }) * LUMINANCE_UNITS_PER_CD_M2;
                    }
                }
                p
            };

            let seq: [(Vec<u32>, bool); 8] = [
                (make_region(16..80, 16..48, 0, 150), false), // 1: region A
                (make_region(64..128, 32..64, 1, 140), false), // 2: shifted overlap -> fused!
                (make_region(16..80, 16..48, 0, 160), false), // 3: region A returns within gap -> fused!
                (make_region(0..0, 0..0, 0, 10), false), // 4: empty -> held pixels persist -> fused!
                (make_region(0..0, 0..0, 0, 10), false), // 5: second empty -> fused!
                (make_region(96..144, 48..80, 0, 155), false), // 6: fresh region C -> fused!
                (make_region(96..144, 48..80, 0, 155), true), // 7: repeat
                (make_region(16..80, 16..48, 1, 145), false), // 8: region A after gap -> fused!
            ];
            let mut staging_a = Staging::default();
            for (idx, (lum, same_lum)) in seq.iter().enumerate() {
                let number = u32::try_from(idx + 1).unwrap();
                timeline.push(i64::try_from(idx).unwrap());
                let gap_from = timeline.oldest_within(number, key.time_on_screen);
                let turn_from = timeline.oldest_within(number, crate::pattern::motion::TURN_MEMORY);
                let lum_arc = use_lum_arc.then(|| Arc::new(lum.clone()));
                let pmin = *lum.iter().min().unwrap();
                let pmax = *lum.iter().max().unwrap();

                // Run full detector path (which uses fused_presence_and_hold for number > 1 && !same_lum).
                det_fused.scan_with_precomputed(
                    number,
                    lum,
                    *same_lum,
                    (pmin, pmax),
                    &timeline,
                    &bands,
                    &mut staging_a,
                    None,
                    None,
                    None,
                    lum_arc.as_ref(),
                    None,
                    None,
                );

                // Run unfused reference: copy exact map/before/roles/bands produced by det_fused,
                // then execute standalone `update_presence` + `ref_still.observe_with_hint_and_roles`!
                det_unfused.before = Arc::clone(&det_fused.before);
                det_unfused.map = Arc::clone(&det_fused.map);
                det_unfused.before_roles = det_fused.before_roles.clone();
                det_unfused.roles = det_fused.roles.clone();
                det_unfused.band_has_before = det_fused.band_has_before;
                det_unfused.band_has_map = det_fused.band_has_map;
                det_unfused.map_is_empty = det_fused.map_is_empty;
                let can_reuse = *same_lum && number > 1;
                det_unfused.update_presence(number, gap_from, can_reuse, &bands);

                let obs = Observed {
                    number,
                    map: det_unfused.map.as_slice(),
                    last: &det_unfused.last,
                    gap_from,
                    memory_from: turn_from,
                    luminance: lum,
                    least_change: i64::from(key.critical_difference.least_change_cd_m2)
                        * i64::from(LUMINANCE_UNITS_PER_CD_M2),
                };
                ref_still.observe_with_hint_and_roles(
                    obs,
                    *same_lum,
                    Some(det_unfused.band_has_map),
                    Some(det_unfused.roles.as_slice()),
                    lum_arc.as_ref(),
                    None,
                    None,
                    None,
                    &bands,
                );

                assert_eq!(
                    det_fused.first, det_unfused.first,
                    "lum_arc={use_lum_arc} frame {number}: first mismatch"
                );
                assert_eq!(
                    det_fused.last, det_unfused.last,
                    "lum_arc={use_lum_arc} frame {number}: last mismatch"
                );
                assert_eq!(
                    det_fused.stillness.still(),
                    ref_still.still(),
                    "lum_arc={use_lum_arc} frame {number}: stillness mismatch"
                );
            }
        }
    }

    #[test]
    fn replay_batch_worker_scratch_trim_cold_releases_fallback_and_keeps_hot_witness_buffers() {
        let mut w = ReplayBatchWorkerScratch {
            codes: vec![[1, 2, 3]; 16],
            lum_q: vec![4; 16],
            witness_lum_b: vec![5; 16],
            witness_lum_q_b: vec![6; 16],
            ..Default::default()
        };
        w.staging.dot_rows = vec![7; 100_000];
        w.staging.witness_scratch = Some(Box::default());
        w.replay.staging = Some(Box::default());

        w.trim_cold();

        assert_eq!(w.codes.len(), 16);
        assert_eq!(w.lum_q.len(), 16);
        assert_eq!(w.witness_lum_b.len(), 16);
        assert_eq!(w.witness_lum_q_b.len(), 16);
        assert_eq!(w.staging.dot_rows.capacity(), 0);
        assert!(w.staging.witness_scratch.is_none());
        assert!(w.replay.staging.is_none());
        const {
            assert!(MapBufferPool::MAX_POOLED <= 8);
        }
    }
}
