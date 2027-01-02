//! Band-persistent multi-frame batch execution for all six standards together
//! (two photometries, seven luminance detections, seven red detections, three
//! pattern detectors, block-shared twin counters, relaxed-tier strengths, scene
//! changes, WCAG fine-pattern filtering, and Trace synchrony gating).
//!
//! Processing a batch of `K` consecutive frames per horizontal band keeps every
//! heavy per-pixel state (`Extrema`, `ShareStates`, `ChannelLeg`, primary twin
//! `Counter` rings, and `RunStrengths`) resident in each core's private L2 cache
//! across all `K` frames, cutting DRAM traffic by ~3-4x while remaining
//! bit-for-bit identical to single-frame analysis.

use core::ops::Range;
use std::collections::VecDeque;
use std::sync::Arc;

use super::counting::{Arrival, TracePhase1bDecided, WcagPhase1bFrame};
use super::oldest_frame_compared;

/// Maximum consecutive frames grouped into one L2-tiled All-6 band-persistent batch.
/// Keeping `k <= 20` keeps per-band `lum_q_outs` (`2.46 MiB` of `i16`) + `lum_ring` (`0.18 MiB`)
/// + `lum_tail_outs` (`0.49 MiB`) comfortably inside the 4 MiB E-core shared L2.
pub(super) const ALL6_MAX_BATCH_FRAMES: usize = 20;
const _: () = assert!(ALL6_MAX_BATCH_FRAMES <= crate::flash::counting::LONGEST_SLICED_BATCH);

/// Static per-video photometry and red-flash lookup tables built once and reused across batches.
pub(super) struct All6StaticTables {
    classes_8: [[u8; 256]; 2],
    sc_clamp_low: Option<u8>,
    sc_luts: [red::SingleChannelLut; 2],
    sc_lut_covers: [[bool; 2]; 2],
    sc_pairs: Vec<(usize, usize)>,
    dual_photo_tables: crate::photometry::DualPhotoTables,
    max_gb_for_red: [u8; 2],
    share_pairs_key: Vec<(usize, usize)>,
    deferred_red_mask_key: u8,
    share_pair_tables: Vec<red::SharePairTables>,
    share_single_tables: Vec<Option<red::SharePairTables>>,
}

impl Drop for All6StaticTables {
    fn drop(&mut self) {
        drain_p1b_integral_pool_inner();
    }
}

impl core::fmt::Debug for All6StaticTables {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("All6StaticTables")
            .field("sc_clamp_low", &self.sc_clamp_low)
            .field("sc_pairs", &self.sc_pairs)
            .field("max_gb_for_red", &self.max_gb_for_red)
            .field("share_pairs_key", &self.share_pairs_key)
            .finish_non_exhaustive()
    }
}

impl All6StaticTables {
    #[expect(
        clippy::too_many_lines,
        reason = "builds static per-video photometry, saturated-red, share-pair, and single-channel lookup tables once"
    )]
    fn build(
        photometries: &[super::stages::PhotometryStage],
        red_detections: &[super::stages::RedDetectionStage],
        share_pairs: &[(usize, usize)],
        deferred_red_mask: u8,
    ) -> Self {
        let photometers = [&*photometries[0].photometer, &*photometries[1].photometer];
        let tables_256: [&[u32; 256]; 2] = [
            photometers[0]
                .table()
                .try_into()
                .expect("8-bit fast own photometry"),
            photometers[1]
                .table()
                .try_into()
                .expect("8-bit fast own photometry"),
        ];
        let classes_8 = [
            red::light_classes_8(tables_256[0]).expect("8-bit table has classes"),
            red::light_classes_8(tables_256[1]).expect("8-bit table has classes"),
        ];
        let sc_clamp_low = match (
            red::class_clamp_8(&classes_8[0]),
            red::class_clamp_8(&classes_8[1]),
        ) {
            (Some((lo0, 255)), Some((lo1, 255))) if lo0 == lo1 => Some(lo0),
            _ => None,
        };
        let sc_luts = [
            red::SingleChannelLut::new(tables_256[0]),
            red::SingleChannelLut::new(tables_256[1]),
        ];
        let sc_lut_covers = [
            [true, sc_luts[0].covers(&sc_luts[1])],
            [sc_luts[1].covers(&sc_luts[0]), true],
        ];
        let mut sc_pairs: Vec<(usize, usize)> = Vec::new();
        let mut sc_paired = vec![false; red_detections.len()];
        for i in 0..red_detections.len() {
            if sc_paired[i]
                || red_detections[i].test != RedTest::Own
                || !matches!(
                    red_detections[i].gradual,
                    Some(GradualRed::SingleChannel(_))
                )
            {
                continue;
            }
            let p_i = red_detections[i].photometry;
            for j in (i + 1)..red_detections.len() {
                if sc_paired[j]
                    || red_detections[j].test != RedTest::Own
                    || !matches!(
                        red_detections[j].gradual,
                        Some(GradualRed::SingleChannel(_))
                    )
                {
                    continue;
                }
                let p_j = red_detections[j].photometry;
                if p_i != p_j {
                    let pair = if sc_lut_covers[p_i][p_j] {
                        (i, j)
                    } else if sc_lut_covers[p_j][p_i] {
                        (j, i)
                    } else {
                        (i, j)
                    };
                    sc_pairs.push(pair);
                    sc_paired[i] = true;
                    sc_paired[j] = true;
                    break;
                }
            }
        }
        let dual_photo_tables =
            crate::photometry::DualPhotoTables::new(photometers[0], photometers[1])
                .expect("8-bit fast own dual photometry tables");
        let max_gb_for_red = [
            red::compute_max_gb_for_red(tables_256[0]),
            red::compute_max_gb_for_red(tables_256[1]),
        ];
        let share_pair_tables: Vec<red::SharePairTables> = share_pairs
            .iter()
            .map(|&(lo, hi)| {
                let p_lo = red_detections[lo].photometry;
                let p_hi = red_detections[hi].photometry;
                red::SharePairTables::new(
                    tables_256[p_lo],
                    tables_256[p_hi],
                    photometers[p_lo],
                    photometers[p_hi],
                    red_detections[lo].distance,
                    red_detections[hi].distance,
                    true,
                )
            })
            .collect();
        let share_single_tables: Vec<Option<red::SharePairTables>> = red_detections
            .iter()
            .enumerate()
            .map(|(ri, det)| {
                let is_paired = share_pairs.iter().any(|&(lo, hi)| lo == ri || hi == ri);
                if !is_paired
                    && (deferred_red_mask & (1_u8 << ri)) == 0
                    && matches!(det.gradual, Some(GradualRed::RedShare { .. }))
                {
                    let p = det.photometry;
                    Some(red::SharePairTables::new(
                        tables_256[p],
                        tables_256[p],
                        photometers[p],
                        photometers[p],
                        det.distance,
                        det.distance,
                        true,
                    ))
                } else {
                    None
                }
            })
            .collect();
        Self {
            classes_8,
            sc_clamp_low,
            sc_luts,
            sc_lut_covers,
            sc_pairs,
            dual_photo_tables,
            max_gb_for_red,
            share_pairs_key: share_pairs.to_vec(),
            deferred_red_mask_key: deferred_red_mask,
            share_pair_tables,
            share_single_tables,
        }
    }
}
use super::pattern_async::PreScanJob;
use super::red_cohorts::{
    Part as CountedBy, SparseRedEvent, add_differences, pixel_number, put_differences_last,
};
use super::rule_state::{links_moving_red, runs_over};
use super::spans::OverTheLimit;
use super::stages::{
    CodeValueHistory, Detection, FrameSummary, GradualRed, planes_of, planes_of_mut, red_is_within,
};
use super::tier::{RedBand, RedHistory, RedOverlap};
use super::{Analyzer, FrameTime, MeasurementPass, frame_pixels};
use crate::bands::BAND_ROWS;
use crate::flash::admission::PackedBandBits;
use crate::flash::clock::{ClockError, Edge, FrameNumber};
use crate::flash::concurrent::{changed_bounds_from_mask_64, changed_bounds_masked_8_soa};
use crate::flash::counting::tally::{CountFound, PixelsPerCount};
use crate::flash::counting::{
    BandRecordPlan, BandRing, BatchOverSnap, Bounds, FlashArea, Recorded, RunReadings,
    SnapBlockCache, TwinBandBits, TwinDepScratch,
};
use crate::flash::counting::{Counter, WindowBandCheck};
use crate::flash::detection::{
    Direction, ExtremaSliceMut, TurningBandBits, compare_turns, detect_short_turns_bits,
    detect_turns_and_joint_bits, pack_bools_into_bits, pack_flags_64,
};
use crate::flash::extended::BoundsNeeded;
use crate::flash::map::{Grid, RunStarts, Started, Tally, Waiting};
use crate::flash::marked::marked_blocks;
use crate::flash::moving::{Levels, Samples};
use crate::flash::moving_count::{BandCells, CellCounts, Finder, Part, cell_of, cell_side};
use crate::flash::red::{self, Broken, Excursion, RedPlanes, RedShares, UnbrokenFrame};
use crate::flash::scene::{SceneChanges, StrongBlock, StrongTurns};
use crate::flash::tier::{All6TierBand, BitSlicedStrengthBand, RunStrengths, TierStrongRef};
use crate::frame::{Frame, Timestamp};
use crate::photometry::RedTest;
use crate::rule_set::{
    AreaLimit, AreaTest, COUNTING_WINDOW, Comparison, CriticalDifference, LuminanceTransition,
    MichelsonContrast, StrengthLimit,
};
use crate::viewing_condition::Window;

pub(super) struct All6FramePlan {
    number: FrameNumber,
    position: u64,
    timestamp: Timestamp,
    next: Option<Timestamp>,
    window_from: FrameNumber,
    hist_span: usize,
    keep_from: FrameNumber,
    joint_from: FrameNumber,
    plain_from: FrameNumber,
    red_froms: Vec<FrameNumber>,
}

struct All6TierMeta {
    rule_idx: usize,
    batch_count_pos: usize,
    twin_parent_pos: Option<usize>,
    det_idx: usize,
    photometry_idx: usize,
    limit: StrengthLimit,
    fast_place: usize,
}

struct All6SceneMeta {
    rule_idx: usize,
    det_idx: usize,
    photometry_idx: usize,
    strength: StrengthLimit,
}

pub(super) struct All6BatchPlan {
    pub(super) frames: Vec<All6FramePlan>,
    /// `[d_turns_cut, d_turns_all]` on `photo_turns` (typically photometry 0 = BT.1886).
    turns: [usize; 2],
    photo_turns: usize,
    /// `[d_trace, d_cut, d_all]` on `photo_turns`.
    joint: [usize; 3],
    /// `[d_long, d_short]` on `photo_plain` (typically photometry 1 = Ofcom).
    plain: [usize; 2],
    photo_plain: usize,
    /// Whole-frame `AdmitAll` counters executed in Phase 1 (indices into `self.countings`).
    batch_counts: Vec<usize>,
    /// For each entry in `batch_counts`, optional parent position inside `batch_counts`.
    twin_parent_pos: Vec<Option<usize>>,
    /// Precomputed twin groups: `(parent_bpos, child_bpos_arr, num_children)` for every root in `batch_counts`.
    twin_groups: Vec<(usize, [usize; 4], usize)>,
    /// Per `batch_counts` entry, optional extended-flashing near place (`runs - 1`).
    near_place: Vec<Option<usize>>,
    /// Per `batch_counts` entry, whether `area_of(near_place)` is needed on frame `f`.
    need_near_area: Vec<[bool; ALL6_MAX_BATCH_FRAMES]>,
    /// Per `batch_counts` entry, fail ring place (`transition_limit` as `usize`).
    fail_place: Vec<usize>,
    /// Per `batch_counts` entry, leading-edge frames (`Some(ef)` for ITU-R and Ofcom).
    edge_frames: Vec<Option<u32>>,
    /// Per `batch_counts` entry, whether `over_snapshot_tile` may be needed on frame `f`.
    need_over_area: Vec<[bool; ALL6_MAX_BATCH_FRAMES]>,
    /// Pre-batch conservative `need_over_area` before lazy clearing, so Phase 1 knows when
    /// to log sparse `RunStrengths` undo entries or capture intermediate packed bitsets.
    need_lazy_over: Vec<[bool; ALL6_MAX_BATCH_FRAMES]>,
    /// Whether every `batch_counts` counter has a valid 39-frame `spill` history for this batch.
    spill_ok: bool,
    /// Per `batch_counts` entry, whether intermediate-frame `over` snapshots are resolved lazily
    /// in Phase 2 via `spill` (zero Phase-1 `over_snapshot_tile`).
    lazy_over_bpos: Vec<bool>,
    /// Optional `SmallBursts` `(AreaLimit, region_pixels)` per photometry (`[0, 1]`).
    photo_burst_limit: [Option<(AreaLimit, u64)>; 2],
    /// Red detections whose transitions feed a `RedCohorts` stage.
    red_is_gradual: Vec<bool>,
    /// Red detections whose transitions feed a Phase-2 non-`AdmitAll` counter (WCAG/Trace red).
    red_needs_sparse_dirs: Vec<bool>,
    /// Red detections requiring directional counts.
    red_needs_count: Vec<bool>,
    /// Paired `(lo, hi)` `RedShare8` indices when `hi` photometry red is a subset of `lo`.
    share_pairs: Vec<(usize, usize)>,
    /// Paired `(a, b)` `Sampled` red indices on the same photometry with `1/5` distance.
    sampled_fifth_pairs: Vec<(usize, usize)>,
    /// Whether photometry 1's saturated-red predicate is a subset of photometry 0's.
    dual_photo_b_subset_of_a: bool,
    /// Bitmask of deferred 8-bit `RedShare` stages skipped during Pass 1 (bit `ri` set).
    deferred_red_mask: u8,
    /// Per-photometry flag indicating whether Pass 1 must pack sparse 1-bit saturated-red bands.
    deferred_red_photo: [bool; 2],
}

impl All6BatchPlan {
    /// The number of the batch's last frame.
    fn last_number(&self) -> FrameNumber {
        self.frames.last().expect("a batch has frames").number
    }
}

/// Reusable per-worker 2-tier `(new_start, paused_new)` bitmask buffer (2×64 words = 1 KiB).
/// Keeping this on `All6WorkerScratch` eliminates 2 KiB of stack zeroing per tile-frame.
struct TierWordBuf([[u64; 64]; 2]);

impl Default for TierWordBuf {
    fn default() -> Self {
        Self([[0_u64; 64]; 2])
    }
}

#[derive(Default)]
struct All6WorkerScratch {
    code_r_ring: [Vec<u8>; 3],
    code_g_ring: [Vec<u8>; 3],
    code_b_ring: [Vec<u8>; 3],
    lum_ring: [[Vec<u32>; 3]; 2],
    tile_blocks: [Vec<(u32, u32)>; 2],
    prev_tile_blocks: [Vec<(u32, u32)>; 2],
    red_bits_ring: [[Vec<u64>; 3]; 2],
    pre_prev_red_bits: [Vec<u64>; 2],
    pre_older_red_bits: [Vec<u64>; 2],
    tr_rise: [Vec<u64>; 7],
    tr_fall: [Vec<u64>; 7],
    tr_lgrad: Vec<u64>,
    org_turns_all: Vec<u32>,
    org_joint_all: Vec<u32>,
    org_joint_trace: Vec<u32>,
    strong_turns_all: Vec<u64>,
    strong_joint_all: Vec<u64>,
    strong_turns_dirty: bool,
    strong_joint_dirty: bool,
    det_dirty: [bool; 7],
    red_rise: [Vec<u64>; 8],
    red_fall: [Vec<u64>; 8],
    red_dirty: [bool; 8],
    changed_masks: Vec<u64>,
    light_changed_masks: Vec<u64>,
    sc_single_masks: Vec<u64>,
    sc_multi_masks: Vec<u64>,
    sc_toward_masks: Vec<u64>,
    beyond_caches: [red::BeyondCache; 2],
    tile_newest: Vec<Vec<FrameNumber>>,
    dep_scratch: TwinDepScratch,
    snap_caches: [Vec<SnapBlockCache>; 12],
    tier_ns_buf: TierWordBuf,
    tier_pn_buf: TierWordBuf,
    tier_fallback_ns: Vec<u64>,
    tier_fallback_pn: Vec<u64>,
}

struct All6BandFrameOut {
    same_code: bool,
    /// Per-16px-block-column bitset of changed RGB blocks in this 16-row band (supports up to 256 block cols = 4096 px).
    block_changed: [u64; 4],
    min_lum: [u32; 2],
    max_lum: [u32; 2],
    any_red: [bool; 2],
    deferred_red_popcount: [u32; 2],
    deferred_red_w0: [usize; 2],
    deferred_red_bits: [Vec<u64>; 2],
    same_lum: [bool; 2],
    cutoff_min: [[u32; 4]; 2],
    changed_bounds: [Option<Bounds>; 2],
    det_any: [bool; 7],
    det_gradual: [bool; 7],
    det_counts: [[usize; 2]; 7],
    /// Compact 2-bit packed transitions for WCAG (`turns[0]`) and Trace (`joint[0]`).
    packed_wcag: Option<PackedBandBits>,
    gradual_wcag: Option<Vec<u64>>,
    packed_trace: Option<PackedBandBits>,
    /// What the tiles so far have written of `packed_wcag`, `gradual_wcag` and `packed_trace`.
    written_wcag: WrittenWords,
    written_gradual: WrittenWords,
    written_trace: WrittenWords,
    /// Compact 2-bit luminance transitions captured on `f == k - 1` (and intermediate frames
    /// where `need_lazy_over` is set for `di != turns[0]`), for lazy Phase-2 `Boxes`.
    packed_last_lum: Vec<(u8, PackedBandBits)>,
    /// Sparse `(global_px, old_strong_packed, new_strong_packed)` undo entries per tier
    /// (`ft_idx`), recorded only on frames `f > 0` when an earlier frame in the batch may fail.
    tier_undo: Vec<TierUndoLog>,
    red_detected: [red::Detected; 8],
    red_overlap: [RedOverlap; 12],
    red_counts: [[usize; 2]; 8],
    sparse_red_cohorts: Vec<(u8, Vec<SparseRedEvent>)>,
    sparse_red_dirs: Vec<(u8, Vec<(usize, Direction)>)>,
    count_recorded: [Option<Recorded>; 12],
    near_areas: Vec<(u8, FlashArea)>,
    over_snaps: Vec<(u8, BatchOverSnap)>,
    scene_counts: [(u64, u64); 4],
    /// The blocks with strong transitions between turning points, where a rule set counts slow
    /// inversions.
    strong_turns: Vec<StrongBlock>,
    /// The pixels in `strong_turns`.
    strong_turn_pixels: u64,
    /// The transitions of each detection stage in cells, where a rule set
    /// links the flashes that move (skipped for `d_tcut`/`d_trace` and non-split
    /// `d_tall`/`d_jcut`/`d_jall`, which derive from `packed_wcag`/`packed_trace`).
    cells: [Option<BandCells>; 7],
    /// The transitions of each red detection stage in cells, where it has any
    /// and a rule set links them, with the place of the stage.
    red_cells: Vec<(usize, BandCells)>,
    /// The transitions that are too strong for the relaxed tier of a rule set,
    /// in cells, with the place of the rule set's state.
    strong_cells: Vec<(usize, BandCells)>,
    /// The newest red date in each cell of the band that refuses the relaxed
    /// tier, empty when the frame has none.
    tier_red_cells: Vec<FrameNumber>,
    tall_differs_from_tcut: bool,
    joint_differs_from_trace: bool,
    sample_lum: [Vec<u32>; 2],
    /// The runs that start, for each stage with a map of the flashes.
    started: Started,
}

struct All6BandFusedOut {
    tasks: Vec<Option<BatchOverSnap>>,
    bounds: Vec<Option<Bounds>>,
}

type BlockRangeArc = Arc<Vec<(u32, u32)>>;
type TierUndoLog = (u8, Vec<(u32, u32, u32)>);
type SparseRedFrame = (Vec<(usize, Direction)>, [usize; 2]);
type SparseCohortEntry = (usize, Vec<Vec<SparseRedEvent>>);
type PreBandRedOverride<'a> = (&'a [Vec<bool>; 2], &'a [Vec<bool>; 2]);
type NextAll6Batch<'a> = (&'a [(Arc<Frame>, Option<Timestamp>)], All6BatchPlan);
type All6P1bAndNextOut = (All6P1bOut, Option<All6P1Raw>, Vec<(u64, Arc<Frame>)>);
type WcagResolvedEntry = (
    u32,
    Option<(
        OverTheLimit,
        bool,
        Option<crate::flash::balance::BalancedTransitions>,
    )>,
);
const LUM_CUTOFF_160: u32 = 160 * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
type FusedSnapsOut = (Vec<Option<BatchOverSnap>>, Vec<Option<Bounds>>);
type SingleFrameReduction = (ReducedBatchFrame, Vec<Vec<(usize, Recorded)>>);

#[derive(Clone, Copy)]
struct All6FusedSnapsContext<'a> {
    fs: &'a All6FusedSnapsPlan,
    k_prev: usize,
    ci_to_p1: &'a [Option<usize>],
    tier_metas_prev: &'a [All6TierMeta],
    wcag_packed_ref: &'a [Vec<Option<PackedBandBits>>],
    reduced_ref: &'a [ReducedBatchFrame],
}

struct FusedSnapsBandPlan<'a> {
    ctx: All6FusedSnapsContext<'a>,
    active_band_flags: Vec<bool>,
    ci_use_walker: Vec<bool>,
    bounds_by_frame: Vec<Vec<usize>>,
}

struct All6BandOut {
    sc_detached: [bool; 8],
    has_tier_undo: bool,
    frames: Vec<std::sync::Mutex<All6BandFrameOut>>,
    fused_snap_out: Option<All6BandFusedOut>,
}

/// The transitions of red detection `index` in the lists of a frame.
fn events_of(lists: &mut Vec<(u8, Vec<SparseRedEvent>)>, index: u8) -> &mut Vec<SparseRedEvent> {
    let at = lists.iter().position(|&(of, _)| of == index);
    let at = at.unwrap_or_else(|| {
        lists.push((index, Vec::new()));
        lists.len() - 1
    });
    &mut lists[at].1
}

enum All6RedIter<'a> {
    Sampled,
    SingleChannel {
        legs: core::slice::ChunksMut<'a, red::ChannelLeg>,
        active: core::slice::IterMut<'a, Vec<u64>>,
    },
    RedShare8 {
        hot: core::slice::ChunksMut<'a, red::HotShare8>,
        origins: core::slice::ChunksMut<'a, FrameNumber>,
        cold: core::slice::ChunksMut<'a, red::ColdShare8>,
        min_ratio: core::slice::ChunksMut<'a, u16>,
        unbroken: core::slice::IterMut<'a, red::Unbroken>,
        block_max_ratio: Option<core::slice::ChunksMut<'a, u16>>,
        block_dark_mask: Option<core::slice::ChunksMut<'a, u64>>,
        block_uv_mask: Option<core::slice::ChunksMut<'a, u64>>,
    },
    Deferred,
}

enum All6RedSlice<'a> {
    Sampled,
    SingleChannel {
        legs: &'a mut [red::ChannelLeg],
        active: &'a mut [u64],
    },
    RedShare8 {
        hot: &'a mut [red::HotShare8],
        origins: &'a mut [FrameNumber],
        cold: &'a mut [red::ColdShare8],
        min_ratio: &'a mut [u16],
        unbroken: &'a mut red::Unbroken,
        block_max_ratio: Option<&'a mut [u16]>,
        block_dark_mask: Option<&'a mut [u64]>,
        block_uv_mask: Option<&'a mut [u64]>,
    },
    Deferred,
}

struct All6BandJob<'a> {
    band: usize,
    len: usize,
    lum_q_outs: [[&'a mut [i16]; ALL6_MAX_BATCH_FRAMES]; 2],
    lum_tail_outs: [[&'a mut [u32]; ALL6_MAX_BATCH_FRAMES]; 2],
    block_outs: [[&'a mut [(u32, u32)]; ALL6_MAX_BATCH_FRAMES]; 2],
    /// The red, green and blue of the frames kept for the next batch.
    code_tail_outs: [[&'a mut [u8]; 3]; ALL6_MAX_BATCH_FRAMES],
    red_tail_outs: [[&'a mut [bool]; ALL6_MAX_BATCH_FRAMES]; 2],
    ext_turns_cut: ExtremaSliceMut<'a>,
    ext_turns_all: ExtremaSliceMut<'a>,
    ext_plain_long: ExtremaSliceMut<'a>,
    split: &'a mut [u64],
    reds: [All6RedSlice<'a>; 8],
    counts: Vec<BandRing<'a>>,
    twin_detached: [Option<&'a mut [u64]>; 12],
    tiers: Vec<All6TierBand<'a>>,
    tier_red: &'a mut RedBand,
    packed_pool: &'a mut Vec<Vec<u64>>,
}

impl<'a> All6BandJob<'a> {
    /// Where the count at `bpos` has the runs it started. `parents` has the place of the parent of
    /// each twin.
    fn run_starts(&self, bpos: usize, parents: &[Option<usize>]) -> RunStarts<'_, 'a> {
        RunStarts {
            own: &self.counts[bpos],
            parent: parents[bpos].map(|parent| {
                let detached = self.twin_detached[bpos].as_deref();
                (&self.counts[parent], detached.expect("twin detached"))
            }),
        }
    }
}

#[inline]
fn take_packed_u64(pool: &mut Vec<Vec<u64>>, words: usize) -> Vec<u64> {
    if let Some(mut v) = pool.pop()
        && v.len() == words
    {
        v.fill(0);
        v
    } else {
        vec![0_u64; words]
    }
}

#[inline]
fn take_packed_pair(pool: &mut Vec<Vec<u64>>, words: usize) -> PackedBandBits {
    (take_packed_u64(pool, words), take_packed_u64(pool, words))
}

/// A vector that can still hold the words of an earlier frame. [`WrittenWords`] clears those that
/// no tile writes.
#[inline]
fn take_used_u64(pool: &mut Vec<Vec<u64>>, words: usize) -> Vec<u64> {
    match pool.pop() {
        Some(used) if used.len() == words => used,
        _ => vec![0_u64; words],
    }
}

/// How many words of a band's bits are written, in a vector from [`take_used_u64`]. The tiles of a
/// band come from the top down, and nearly all of them write their bits, so clearing the whole
/// vector first would write nearly every word twice.
#[derive(Clone, Copy, Debug, Default)]
struct WrittenWords(usize);

impl WrittenWords {
    /// Clears the words of `bits` from the last tile that wrote any up to `until`.
    fn clear_until<const N: usize>(&mut self, bits: [&mut Vec<u64>; N], until: usize) {
        if self.0 < until {
            for bits in bits {
                bits[self.0..until].fill(0);
            }
            self.0 = until;
        }
    }

    /// The words of `tile` in `bits`, which the caller writes. Clears what earlier tiles left out.
    fn words_of<'a, const N: usize>(
        &mut self,
        bits: [&'a mut Vec<u64>; N],
        tile: core::ops::Range<usize>,
    ) -> [&'a mut [u64]; N] {
        let bits = bits.map(|bits| {
            if self.0 < tile.start {
                bits[self.0..tile.start].fill(0);
            }
            &mut bits[tile.clone()]
        });
        self.0 = tile.end;
        bits
    }
}

type PerFrameRecords = Vec<Vec<(usize, Recorded)>>;

#[derive(Clone, Copy)]
struct BposFrameStat {
    hist_totals: [u64; 12],
    active_near: u64,
    active_fail: u64,
    paused_ub: u64,
    newest_pause: FrameNumber,
}

struct BposApplyJob<'a> {
    bpos: usize,
    stage: &'a mut super::counting::CountingStage,
    per_f_records: PerFrameRecords,
    near_p: Option<usize>,
    fail_p: usize,
    has_parent: bool,
}

/// Raw Phase-1 outputs for one All-6 batch (already reduced into per-frame summaries and
/// applied per-counter `AdmitAll` stats inside `run_all6_p1_parts`, overlapping with prior Phase 1b).
pub(super) struct All6P1Raw {
    plan: All6BatchPlan,
    tier_metas: Vec<All6TierMeta>,
    scene_metas: Vec<All6SceneMeta>,
    sc_detached: Vec<[bool; 8]>,
    band_tier_undo: BandTierUndo,
    reduced_frames: Vec<ReducedBatchFrame>,
    bpos_frame_stats: Vec<Vec<BposFrameStat>>,
    bpos_all_attached: [bool; 12],
    lum_q_outs: [Vec<Vec<i16>>; 2],
    lum_tail_outs: [Vec<Vec<u32>>; 2],
    batch_frames: Vec<Arc<Frame>>,
    block_outs: [Vec<Vec<(u32, u32)>>; 2],
    code_tail_outs: Vec<Vec<[u8; 3]>>,
    red_tail_outs: [Vec<Vec<bool>>; 2],
    tail_start: usize,
}

/// Snapshotted whole-frame `AdmitAll` counter measurements for one frame and one `batch_counts`
/// position, captured in `prepare_all6_p1b` before `p1(N+1)` mutates the counter rings or tiers.
struct PrecomputedAll6Count {
    hist_totals: [u64; 12],
    near_area: Option<FlashArea>,
    over_snap: Option<BatchOverSnap>,
    balanced: Option<crate::flash::balance::BalancedTransitions>,
    red_overlap: RedOverlap,
    /// How many pixels have each count, or `None` where the count of every
    /// rule set is so low that its rings tell it.
    tallied: Option<PixelsPerCount>,
}

struct FusedSnapTask {
    f: usize,
    bpos: usize,
    ci: usize,
    parent_ci: Option<usize>,
    ring: usize,
    place: usize,
    ef: Option<u32>,
    tier: Option<(usize, usize, bool)>,
    balance_di: Option<usize>,
    balance_only: bool,
    target_frame: FrameNumber,
    target_wf: FrameNumber,
}

struct BoundsSnapJob {
    f: usize,
    bpos: usize,
    ci: usize,
    parent_ci: Option<usize>,
    place: usize,
    target_frame: FrameNumber,
    target_wf: FrameNumber,
    is_near: bool,
    needed: BoundsNeeded,
}

/// Adds a reading of bounds to those of its frame, which begin at `of_frame`. A reading of the same
/// pixels takes over what this one needs, and its index comes back.
fn add_bounds_job(
    jobs: &mut Vec<BoundsSnapJob>,
    of_frame: usize,
    job: BoundsSnapJob,
) -> Option<usize> {
    let same = |other: &BoundsSnapJob| {
        other.ci == job.ci && other.parent_ci == job.parent_ci && other.place == job.place
    };
    let Some(shared) = jobs[of_frame..].iter().position(same) else {
        jobs.push(job);
        return None;
    };
    let shared = of_frame + shared;
    jobs[shared].needed = jobs[shared].needed.and(job.needed);
    Some(shared)
}

type BandTierUndo = Vec<Vec<Vec<(u8, Vec<(u32, u32, u32)>)>>>;

struct All6FusedSnapsPlan {
    tasks: Vec<FusedSnapTask>,
    tasks_by_frame: Vec<Vec<usize>>,
    bounds_jobs: Vec<BoundsSnapJob>,
    bounds_aliases: Vec<(usize, usize, bool, usize)>,
    reuse_bounds_from_task: Vec<(usize, usize, bool, usize)>,
    reuse_balance_pairs: Vec<(usize, usize, usize)>,
    band_tier_undo: BandTierUndo,
    wcag_di: usize,
}

/// Prepared state for running Phase 1b (`cohorts`, `WCAG`, `Trace`) concurrently with `p1(N+1)`
/// and subsequently committing ordered Phase-2 updates for batch `N`.
pub(super) struct All6PreparedP1b {
    plan: All6BatchPlan,
    tier_metas: Vec<All6TierMeta>,
    scene_metas: Vec<All6SceneMeta>,
    counting_for: Arc<[usize]>,
    reduced_frames: Vec<ReducedBatchFrame>,
    remaining_lum_q: [VecDeque<Arc<Vec<i16>>>; 2],
    remaining_frames: VecDeque<Arc<Frame>>,
    block_arcs: [Vec<BlockRangeArc>; 2],
    pub(super) can_overlap_next: bool,
    early_pattern_submitted: usize,
    wcag_packed_all_frames: Vec<Vec<Option<PackedBandBits>>>,
    wcag_gradual_all_frames: Vec<Vec<Option<Vec<u64>>>>,
    wcag_both_dirs_frames: Vec<bool>,
    wcag_any_frames: Vec<bool>,
    trace_packed_all_frames: Vec<Vec<Option<PackedBandBits>>>,
    trace_counts_frames: Vec<[usize; 2]>,
    all_sparse_cohorts: Vec<Vec<SparseCohortEntry>>,
    ready_pattern: Vec<super::pattern_async::PreScanOut>,
    merge_froms: Vec<Vec<Option<FrameNumber>>>,
    trace_sync_froms: Vec<FrameNumber>,
    trace_single_reject: Vec<bool>,
    wcag_p1b_ready: Option<(
        usize,
        crate::flash::admission::FinePatternFilter,
        Window,
        AreaLimit,
    )>,
    wcag_red_p1b_ready: Option<(
        usize,
        crate::flash::admission::FinePatternFilter,
        Window,
        AreaLimit,
    )>,
    wcag_red_sparse: Vec<SparseRedFrame>,
    trace_p1b_ready: Option<(usize, Window)>,
    trace_red_p1b_ready: Option<(usize, Window)>,
    trace_red_sparse: Vec<SparseRedFrame>,
    trace_red_sync_froms: Vec<FrameNumber>,
    trace_red_single_reject: Vec<bool>,
    rec_plans: Vec<BandRecordPlan>,
    trace_span_open_init: bool,
    trace_red_span_open_init: bool,
    precomputed_all6: Vec<Vec<PrecomputedAll6Count>>,
    fused_snaps: Option<All6FusedSnapsPlan>,
    pub(super) clock_after: crate::flash::clock::Clock,
    pub(super) frames_after: u64,
    pub(super) offered_end_after: Option<Timestamp>,
    pre_prev_band_red_after: [Vec<bool>; 2],
    pre_older_band_red_after: [Vec<bool>; 2],
}

type WcagP1bOut = (
    Vec<bool>,
    Vec<bool>,
    Vec<CountFound>,
    Vec<
        Option<(
            OverTheLimit,
            bool,
            Option<crate::flash::balance::BalancedTransitions>,
        )>,
    >,
);

/// Outputs of Phase 1b (`RedCohorts`, `WCAG` lum/red, `Trace` lum/red) for one batch.
pub(super) struct All6P1bOut {
    cohort_results: Vec<Vec<(u32, Option<OverTheLimit>)>>,
    wcag_done_opt: Option<WcagP1bOut>,
    wcag_red_done_opt: Option<WcagP1bOut>,
    trace_done_opt: Option<Vec<Vec<TracePhase1bDecided>>>,
    trace_red_done_opt: Option<Vec<Vec<TracePhase1bDecided>>>,
    recycled_trace_packed: Vec<Vec<Option<PackedBandBits>>>,
}

impl Analyzer {
    /// Whether the next All-6 batch can safely execute Phase 1 concurrently with the current
    /// batch's Phase 1b (`cohorts`, `WCAG`, `Trace`).
    pub(super) fn can_pipeline_all6(&self) -> bool {
        !self.unresolved && self.detections.iter().all(|d| d.stand_in.is_none())
    }

    /// Verifies exactness preconditions and builds a multi-frame band-persistent batch plan
    /// for the full 6-standard configuration (2 photometries, 7 luminance detections, 7 red
    /// detections, 3 pattern stages, twin-grouped whole-frame counters, WCAG/Trace admitters).
    pub(super) fn plan_all6_batch(
        &self,
        batch: &[(Arc<Frame>, Option<Timestamp>)],
    ) -> Option<All6BatchPlan> {
        self.plan_all6_batch_at(batch, &self.clock, self.frames, self.offered_end)
    }

    /// Like [`Self::plan_all6_batch`], validating against an explicit `(clock, frames, offered_end)`
    /// state so batch `N+1` can be planned and overlapped with batch `N`'s Phase 1b before batch
    /// `N`'s Phase-2 commit advances `self.clock` and `self.frames`.
    #[expect(
        clippy::too_many_lines,
        reason = "validates all 6-standard stage invariants, derives exact k_safe, and simulates lookbacks"
    )]
    pub(super) fn plan_all6_batch_at(
        &self,
        batch: &[(Arc<Frame>, Option<Timestamp>)],
        clock: &crate::flash::clock::Clock,
        frames: u64,
        offered_end: Option<Timestamp>,
    ) -> Option<All6BatchPlan> {
        if batch.is_empty()
            // Each batch job updates a single red history for its band.
            || self.tier_red.len() > 1
            // The plan knows one field for each rule set.
            || self.rules.iter().any(|rule| rule.other_field)
            || self.limits.is_some()
            || self.before_sdr_numbers.is_some()
            || self.pass != MeasurementPass::FlashAndBounds
            || self.async_pattern.is_none()
            || self.unresolved
            || frames < 1
            || !self.ever_non_grey
            || self.photometries.len() != 2
            || self.detections.len() != 7
            || !self.supports_fused_pass(&batch[0].0)
        {
            return None;
        }
        if self
            .photometries
            .iter()
            .any(|p| p.saturated_red_in_bt709.is_some())
        {
            return None;
        }
        // Pre-quantized `i16` (`lum >> 8`) band outputs require SDR luminance below the bound.
        if self.photometries.iter().any(|p| {
            p.photometer
                .table()
                .iter()
                .any(|&v| v >= crate::photometry::SHORT_FORM_BOUND)
        }) {
            return None;
        }
        if self
            .patterns
            .iter()
            .any(|p| p.stand_in.is_none() && p.detector.is_none())
        {
            return None;
        }

        // Discover the three luminance detection groups dynamically.
        let crit_cut = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_all = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let crit_trace = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: Some(MichelsonContrast {
                numerator: 1,
                denominator: 17,
                comparison: Comparison::OrMore,
            }),
        };

        let turns = self.detections.iter().enumerate().find_map(|(all, d)| {
            if d.luminance_transition != LuminanceTransition::AdjacentExtrema
                || d.critical_difference != crit_all
            {
                return None;
            }
            let peer = d.peer?;
            let cut = peer.index;
            let dc = &self.detections[cut];
            (dc.photometry == d.photometry
                && dc.luminance_transition == LuminanceTransition::AdjacentExtrema
                && dc.critical_difference == crit_cut)
                .then_some([cut, all])
        })?;
        let photo_turns = self.detections[turns[0]].photometry;
        let photo_plain = 1 - photo_turns;

        let joint = self.detections.iter().enumerate().find_map(|(trace, d)| {
            if d.photometry != photo_turns
                || d.luminance_transition != LuminanceTransition::WithinLookback
                || d.critical_difference != crit_trace
            {
                return None;
            }
            let cut = self.detections.iter().position(|o| {
                o.photometry == photo_turns
                    && o.luminance_transition == LuminanceTransition::WithinLookback
                    && o.lookback == d.lookback
                    && o.critical_difference == crit_cut
            })?;
            let all = self.detections.iter().position(|o| {
                o.photometry == photo_turns
                    && o.luminance_transition == LuminanceTransition::WithinLookback
                    && o.lookback == d.lookback
                    && o.critical_difference == crit_all
            })?;
            Some([trace, cut, all])
        })?;

        let plain = {
            let long = self.detections.iter().position(|d| {
                d.photometry == photo_plain
                    && d.luminance_transition == LuminanceTransition::AdjacentExtrema
                    && d.critical_difference == crit_cut
                    && !d.measures_origins
            })?;
            let short = self.detections.iter().position(|d| {
                d.photometry == photo_plain
                    && d.luminance_transition == LuminanceTransition::WithinLookback
                    && d.critical_difference == crit_cut
                    && !d.measures_origins
            })?;
            [long, short]
        };

        // Ensure all 7 detections are distinct and covered by these three groups.
        let mut covered = [false; 7];
        for di in [
            turns[0], turns[1], joint[0], joint[1], joint[2], plain[0], plain[1],
        ] {
            if covered[di] {
                return None;
            }
            covered[di] = true;
        }
        if !covered.iter().all(|&c| c) {
            return None;
        }
        if self.detections[turns[0]].extrema.is_empty()
            || (self.detections[turns[1]].extrema.is_empty()
                && self.detections[turns[1]].stand_in.is_none())
            || self.detections[plain[0]].extrema.is_empty()
        {
            return None;
        }

        let mut deferred_red_mask = 0_u8;
        let mut deferred_red_photo = [false; 2];
        for lazy in [
            self.lazy_red_share.as_deref(),
            self.lazy_red_share_extra.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if lazy.red_detection < 8 {
                deferred_red_mask |= 1_u8 << lazy.red_detection;
            }
            if lazy.photometry < 2 {
                deferred_red_photo[lazy.photometry] = true;
            }
        }
        // Validate red detections and discover share pairs.
        if self.red_detections.len() > 8 {
            return None;
        }
        for (ri, r) in self.red_detections.iter().enumerate() {
            if r.test != RedTest::Own {
                return None;
            }
            if (deferred_red_mask & (1_u8 << ri)) != 0 {
                continue;
            }
            match &r.gradual {
                None => {}
                Some(GradualRed::SingleChannel(legs)) => {
                    if legs.is_empty() || r.single_channel_active.is_empty() {
                        return None;
                    }
                }
                Some(GradualRed::RedShare {
                    states: red::ShareStates::EightOwn { hot, .. },
                    ..
                }) => {
                    if hot.is_empty() {
                        return None;
                    }
                }
                Some(GradualRed::RedShare { .. }) => return None,
            }
        }
        let dual_photo_b_subset_of_a = red_is_within(&self.photometries, 1, 0);
        let mut share_pairs: Vec<(usize, usize)> = Vec::new();
        let mut paired = vec![false; self.red_detections.len()];
        for hi in 0..self.red_detections.len() {
            if paired[hi]
                || (deferred_red_mask & (1_u8 << hi)) != 0
                || !matches!(
                    self.red_detections[hi].gradual,
                    Some(GradualRed::RedShare { .. })
                )
            {
                continue;
            }
            if let Some(lo) = (0..hi).find(|&lo| {
                !paired[lo]
                    && (deferred_red_mask & (1_u8 << lo)) == 0
                    && matches!(
                        self.red_detections[lo].gradual,
                        Some(GradualRed::RedShare { .. })
                    )
                    && self.red_detections[lo].distance == self.red_detections[hi].distance
                    && self.red_detections[hi].photometry != self.red_detections[lo].photometry
                    && red_is_within(
                        &self.photometries,
                        self.red_detections[hi].photometry,
                        self.red_detections[lo].photometry,
                    )
            }) {
                paired[lo] = true;
                paired[hi] = true;
                share_pairs.push((lo, hi));
            }
        }

        // Validate counting stages and partition into Phase-1 `AdmitAll` vs Phase-2 admitters.
        let counting_for = self.countings_for();
        let mut batch_counts = Vec::new();
        let mut ci_to_batch: Vec<Option<usize>> = vec![None; self.countings.len()];
        let mut red_needs_sparse_dirs = vec![false; self.red_detections.len()];
        let mut red_needs_count = vec![false; self.red_detections.len()];
        for (ci, stage) in self.countings.iter().enumerate() {
            if stage.stand_in.is_some() {
                continue;
            }
            if stage.is_admit_all() {
                if stage.merge_interval.is_some()
                    || stage.needs_any_nonzero_bounds
                    || !stage.counter.is_packed_batch_ready()
                {
                    return None;
                }
                // Whole-frame `AdmitAll` counters must not belong to windowed or burst-gated rules.
                if self.rules.iter().any(|r| {
                    (r.window.is_some()
                        || r.small_bursts.is_some()
                        || r.rule_set.luminance_flash.area_test() != AreaTest::FlashArea)
                        && r.kinds.iter().any(|k| counting_for[k.counting] == ci)
                }) {
                    return None;
                }
                ci_to_batch[ci] = Some(batch_counts.len());
                batch_counts.push(ci);
            } else {
                match stage.detection {
                    Detection::Luminance(di) => {
                        if di != turns[0] && di != joint[0] {
                            return None;
                        }
                    }
                    Detection::Red(ri) => {
                        if self.red_detections[ri].gradual.is_some() {
                            return None;
                        }
                        red_needs_sparse_dirs[ri] = true;
                        red_needs_count[ri] = true;
                    }
                }
            }
        }
        if self.photometries.iter().any(|p| p.cutoffs.len() > 4)
            || self.rules.iter().filter(|r| r.scene.is_some()).count() > 4
        {
            return None;
        }
        // The batch finds the strong turns of slow inversions with those of the relaxed tier.
        let strong_turns = self
            .rules
            .iter()
            .filter(|rule| rule.detection == turns[1])
            .find_map(|rule| rule.tier.as_ref())
            .map(|tier| tier.strengths.limit());
        if self
            .rules
            .iter()
            .filter_map(|r| r.scene.as_ref())
            .any(|scene| {
                scene.turns.is_some_and(|index| {
                    index != turns[1] || strong_turns != Some(scene.changes.strength())
                })
            })
        {
            return None;
        }
        if batch_counts.is_empty() || batch_counts.len() > 12 {
            return None;
        }
        for cohort in &self.red_cohorts {
            if (deferred_red_mask & (1_u8 << cohort.settings.detection)) == 0 {
                red_needs_count[cohort.settings.detection] = true;
            }
        }
        let red_is_gradual: Vec<bool> = self
            .red_detections
            .iter()
            .enumerate()
            .map(|(ri, r)| r.gradual.is_some() && (deferred_red_mask & (1_u8 << ri)) == 0)
            .collect();

        // Map active twin parents inside `batch_counts`.
        // `direct == 1` counters store identical `HeadSlot` state regardless of `leading_edge_frames()`
        // (which is query-only via `unpack_close`), so Ofcom Red (`C11`) pairs cleanly under ITU-R/NHK
        // Red (`C8`).
        let mut twin_parent_pos: Vec<Option<usize>> = vec![None; batch_counts.len()];
        for (bpos, &ci) in batch_counts.iter().enumerate() {
            let stage = &self.countings[ci];
            if let Some(pi) = stage.twin_parent {
                // A pair that shares runs takes a batch together and in one layout, or not at
                // all.
                let (counter, parent) = (&stage.counter, &self.countings[pi].counter);
                if !counter.is_packed_direct_only()
                    || !parent.is_packed_direct_only()
                    || counter.can_enable_bitsliced() != parent.can_enable_bitsliced()
                {
                    return None;
                }
                twin_parent_pos[bpos] = Some(ci_to_batch[pi]?);
            }
        }

        // Verify pre-batch history planes exist.
        let code_hist = self.code_values.of_bytes()?;
        let prev_num = u32::try_from(frames).ok()?;
        if prev_num < 1 {
            return None;
        }
        code_hist.frame_slice(prev_num)?;
        for p in &self.photometries {
            p.luminance.frame_slice(prev_num)?;
            p.saturated_red.frame_slice(prev_num)?;
        }
        let has_pre_older = code_hist.frame_slice(prev_num - 1).is_some()
            && self.photometries.iter().all(|p| {
                p.luminance.frame_slice(prev_num - 1).is_some()
                    && p.saturated_red.frame_slice(prev_num - 1).is_some()
            });

        // Cap `k_safe` at `min(fp_place) + 1` (= 7 for standard 6-transition rules) while NEVER
        // clamping below it during failing flash storms:
        // - Passing batches (95% of frames): `step <= fp_place` always holds, so `need_over_area`
        //   stays 100% `false` (zero speculative Phase-1 `over_snapshot_tile` overhead!), and
        //   speculative `need_near_area` runs on at most 1–2 frames instead of 8.
        // - Failing storms (e.g. c02/c08): `k_safe` stays 7 (zero single-frame `fallback`!) and
        //   `need_over_area[bpos][f]` is set `true` ONLY for the specific failing counter(s) on
        //   intermediate frames `f < k_safe - 1`, while `f == k_safe - 1` still runs lazy Phase-2
        //   `over_snapshot_parallel` and lazy Phase-2 `near_area`!
        let mut min_fp_place = usize::MAX;
        let mut fail_place = Vec::with_capacity(batch_counts.len());
        let mut edge_frames = Vec::with_capacity(batch_counts.len());
        for &ci in &batch_counts {
            let stage = &self.countings[ci];
            let fp_place = usize::try_from(stage.transition_limit).ok()?;
            min_fp_place = min_fp_place.min(fp_place);
            fail_place.push(fp_place);
            edge_frames.push(stage.counter.leading_edge_frames());
        }
        // Ensure at most one tiered rule maps to any Phase-1 `batch_counts` entry.
        let mut tier_seen = vec![false; batch_counts.len()];
        for rule in &self.rules {
            if rule.tier.is_some() {
                let ci = counting_for[rule.kinds[0].counting];
                let bpos = ci_to_batch[ci]?;
                if tier_seen[bpos] {
                    return None;
                }
                tier_seen[bpos] = true;
            }
        }
        let mut k_safe = batch.len().min(ALL6_MAX_BATCH_FRAMES);
        if k_safe == 0 {
            return None;
        }
        let all_spill_eligible = batch_counts
            .iter()
            .all(|&ci| self.countings[ci].counter.is_spill_eligible());
        let max_spill_span = if self.frame.width.is_multiple_of(64) {
            48
        } else {
            38
        };

        // Simulate the clock across `0..k_safe` to validate timestamps, lookbacks, and merge intervals.
        let longest_window = batch_counts
            .iter()
            .map(|&ci| self.countings[ci].counter.longest_window_of_a_batch())
            .min()?;
        let mut sim_clock = clock.clone();
        let mut expected_ts = offered_end;
        let mut frame_plans: Vec<All6FramePlan> = Vec::with_capacity(k_safe);
        let mut nine_frames_pace = true;
        let base_pos = self.gate.skipped + frames;
        let joint_lookback = self.detections[joint[0]].lookback;
        let plain_lookback = self.detections[plain[1]].lookback;
        for (idx, (frame, next)) in batch[..k_safe].iter().enumerate() {
            if *frame.format() != self.format {
                return None;
            }
            let ts = frame.timestamp();
            if expected_ts.is_some_and(|exp| exp != ts) {
                return None;
            }
            expected_ts = *next;
            let number = match sim_clock.advance(ts) {
                Ok(n) => n,
                Err(
                    ClockError::TimeBaseChanged
                    | ClockError::NotIncreasing
                    | ClockError::TooManyFrames,
                ) => return None,
            };
            let window_from = sim_clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
            if all_spill_eligible
                && idx >= 1
                && number.saturating_sub(frame_plans[0].window_from) > max_spill_span
            {
                break;
            }
            let hist_span = (number.checked_sub(window_from)? as usize) + 1;
            if !(1..=longest_window).contains(&hist_span) {
                return None;
            }
            for &ci in &batch_counts {
                if let Some(ef) = self.countings[ci].counter.leading_edge_frames()
                    && window_from > number.saturating_sub(ef).saturating_add(1)
                {
                    return None;
                }
            }
            nine_frames_pace &= self.nine_frames_pace(&sim_clock, window_from);
            // Ensure no merging stand-in (e.g. ISO) detaches mid-batch.
            for stage in &self.countings {
                if stage.stand_in.is_some()
                    && let Some(interval) = stage.merge_interval()
                    && sim_clock.oldest_within(interval, Edge::Inside) != number
                {
                    return None;
                }
            }
            let joint_from = oldest_frame_compared(&sim_clock, joint_lookback);
            let plain_from = oldest_frame_compared(&sim_clock, plain_lookback);
            if !(1..=2).contains(&number.checked_sub(joint_from)?)
                || !(1..=2).contains(&number.checked_sub(plain_from)?)
            {
                return None;
            }
            let mut keep_from = joint_from.min(plain_from);
            let mut red_froms = Vec::with_capacity(self.red_detections.len());
            for r in &self.red_detections {
                let rfrom = oldest_frame_compared(&sim_clock, r.lookback);
                if !(1..=2).contains(&number.checked_sub(rfrom)?) {
                    return None;
                }
                keep_from = keep_from.min(rfrom);
                red_froms.push(rfrom);
            }
            if number.checked_sub(keep_from)? > 2 {
                return None;
            }
            if idx == 0 && !has_pre_older && number - keep_from > 1 {
                return None;
            }
            frame_plans.push(All6FramePlan {
                number,
                position: base_pos + idx as u64,
                timestamp: ts,
                next: *next,
                window_from,
                hist_span,
                keep_from,
                joint_from,
                plain_from,
                red_froms,
            });
        }
        if !nine_frames_pace {
            frame_plans.truncate(self.frames_before_a_paced_failure(frame_plans.len())?);
        }
        k_safe = frame_plans.len();
        if k_safe == 0 {
            return None;
        }
        // Bit-sliced 64-slot ring (`width % 64 == 0`) has no `SPILL_BASE = 24` gap and handles
        // up to `max_spill_span = 48` losslessly; legacy `heads+spill` keeps `hist_span >= 24` & `<= 38`.
        let spill_ok = all_spill_eligible
            && (self.frame.width.is_multiple_of(64)
                || frame_plans
                    .iter()
                    .all(|fp| fp.window_from == 1 || fp.hist_span >= 24))
            && frame_plans[k_safe - 1]
                .number
                .saturating_sub(frame_plans[0].window_from)
                <= max_spill_span;
        // Without the spill, a pixel's newest start keeps only the starts of its own window, so an
        // earlier frame of the batch cannot read its whole window any more. A tally reads it, so
        // the batch ends with the first frame that can need one. Where that is the next frame, the
        // frames are analysed one by one.
        if !spill_ok {
            for &ci in &batch_counts {
                let counter = &self.countings[ci].counter;
                let total_at = |place| counter.hist_total_at(place).unwrap_or(u64::MAX);
                for rule in &self.rules {
                    k_safe = k_safe.min(rule.frames_to_a_tally(
                        ci,
                        &counting_for,
                        total_at,
                        frame_pixels(self.frame),
                    ));
                }
            }
            if k_safe <= 1 {
                return None;
            }
            frame_plans.truncate(k_safe);
        }
        let mut need_over_area = vec![[false; ALL6_MAX_BATCH_FRAMES]; batch_counts.len()];
        let mut currently_exceeding = vec![false; batch_counts.len()];
        for (bpos, &ci) in batch_counts.iter().enumerate() {
            let stage = &self.countings[ci];
            let fp_place = fail_place[bpos];
            let active_now = stage.counter.hist_total_at(fp_place)?;
            currently_exceeding[bpos] = stage.breaks_an_area_limit(active_now);
            // Without the spill nothing can look back at an earlier frame of the batch, so Phase 1
            // also takes a whole snapshot for the rectangle of a warning of a flash large in the
            // view.
            let needs_a_snapshot = |active| {
                stage.breaks_an_area_limit(active) || (!spill_ok && stage.is_large_in_view(active))
            };
            let mut first_risk_step = k_safe;
            for step in 1..k_safe {
                if step > fp_place {
                    first_risk_step = step;
                    break;
                }
                let prior_place = fp_place - step;
                let active = stage.counter.hist_total_at(prior_place)?;
                if needs_a_snapshot(active) {
                    first_risk_step = step;
                    break;
                }
            }
            need_over_area[bpos][(first_risk_step - 1)..(k_safe - 1)].fill(true);
        }

        let mut has_tier_bpos = vec![false; batch_counts.len()];
        for rule in &self.rules {
            if rule.tier.is_some()
                && let Some(bpos) = ci_to_batch[counting_for[rule.kinds[0].counting]]
            {
                has_tier_bpos[bpos] = true;
            }
        }
        let need_lazy_over = need_over_area.clone();
        // Non-tier, non-edge counters (those of ISO without ITU-R or Ofcom) resolve exceeding
        // frames in O(1) via `hist_total_at(fp_place)` + 2-band `bounds_at_frame` whenever
        // `newest_after_a_pause < window_from`, so skip Phase-1 `over_snapshot_tile` for them
        // even when `currently_exceeding` is true! Keep L2-hot Phase-1 `over_snapshot_tile`
        // for ITU-R/Ofcom/NHK when already exceeding to avoid cold Phase-2 RAM scans.
        let lazy_over_bpos: Vec<bool> = (0..batch_counts.len())
            .map(|bpos| {
                spill_ok
                    && (!currently_exceeding[bpos]
                        || (edge_frames[bpos].is_none() && !has_tier_bpos[bpos]))
            })
            .collect();
        if spill_ok {
            for (bpos, &lazy) in lazy_over_bpos.iter().enumerate() {
                if lazy {
                    need_over_area[bpos] = [false; ALL6_MAX_BATCH_FRAMES];
                }
            }
        }

        // Compute per-photometry `SmallBursts` limit (e.g. WCAG on photometry 0).
        let mut photo_burst_limit: [Option<(AreaLimit, u64)>; 2] = [None; 2];
        for rule in &self.rules {
            if rule.small_bursts.is_some() {
                let p = self.detections[rule.detection].photometry;
                let region_pixels = rule
                    .window
                    .map_or_else(|| frame_pixels(self.frame), Window::field_pixels);
                let cand = (rule.rule_set.luminance_flash.area, region_pixels);
                if let Some(prev) = photo_burst_limit[p] {
                    if prev != cand {
                        return None;
                    }
                } else {
                    photo_burst_limit[p] = Some(cand);
                }
            }
        }

        // Compute `near_place` and `need_near_area` for each Phase-1 `AdmitAll` counter.
        let mut near_place: Vec<Option<usize>> = vec![None; batch_counts.len()];
        for rule in &self.rules {
            for (state, ext) in rule.kinds.iter().zip(&rule.extended) {
                let Some(ext) = ext else {
                    continue;
                };
                let ci = counting_for[state.counting];
                let Some(bpos) = ci_to_batch[ci] else {
                    continue;
                };
                let place = runs_over(ext.near_limit()) - 1;
                if let Some(prev) = near_place[bpos]
                    && prev != place
                {
                    return None;
                }
                near_place[bpos] = Some(place);
            }
        }
        let mut need_near_area = vec![[false; ALL6_MAX_BATCH_FRAMES]; batch_counts.len()];
        if !spill_ok {
            for (bpos, &ci) in batch_counts.iter().enumerate() {
                let Some(np) = near_place[bpos] else {
                    continue;
                };
                let stage = &self.countings[ci];
                // Only compute `near_area` in Phase 1 on intermediate frames `0..k_safe - 1`;
                // frame `k_safe - 1` computes `near_area` lazily in Phase 2 ONLY when a warning
                // needs it, see `near_bounds_needed`.
                for (f, need) in need_near_area[bpos].iter_mut().enumerate().take(k_safe - 1) {
                    let step = f + 1;
                    *need = if step <= np {
                        let active = stage.counter.hist_total_at(np - step).unwrap_or(u64::MAX);
                        self.near_area_may_matter(ci, active)
                    } else {
                        true
                    };
                }
            }
        }

        let mut sampled_fifth_pairs: Vec<(usize, usize)> = Vec::new();
        let mut sampled_paired = vec![false; self.red_detections.len()];
        for a in 0..self.red_detections.len() {
            let ra = &self.red_detections[a];
            if sampled_paired[a]
                || ra.gradual.is_some()
                || ra.distance.numerator != 1
                || ra.distance.denominator != 5
            {
                continue;
            }
            for b in (a + 1)..self.red_detections.len() {
                let rb = &self.red_detections[b];
                if !sampled_paired[b]
                    && rb.gradual.is_none()
                    && rb.photometry == ra.photometry
                    && rb.distance.numerator == 1
                    && rb.distance.denominator == 5
                {
                    sampled_paired[a] = true;
                    sampled_paired[b] = true;
                    sampled_fifth_pairs.push((a, b));
                    break;
                }
            }
        }

        let mut twin_groups: Vec<(usize, [usize; 4], usize)> =
            Vec::with_capacity(batch_counts.len());
        for bpos in 0..batch_counts.len() {
            if twin_parent_pos[bpos].is_some() {
                continue;
            }
            let mut children = [0_usize; 4];
            let mut n_children = 0_usize;
            for (other, &tp) in twin_parent_pos.iter().enumerate() {
                if tp == Some(bpos) {
                    children[n_children] = other;
                    n_children += 1;
                }
            }
            twin_groups.push((bpos, children, n_children));
        }

        Some(All6BatchPlan {
            frames: frame_plans,
            turns,
            photo_turns,
            joint,
            plain,
            photo_plain,
            batch_counts,
            twin_parent_pos,
            twin_groups,
            near_place,
            need_near_area,
            fail_place,
            edge_frames,
            need_over_area,
            need_lazy_over,
            spill_ok,
            lazy_over_bpos,
            photo_burst_limit,
            red_is_gradual,
            red_needs_sparse_dirs,
            red_needs_count,
            share_pairs,
            sampled_fifth_pairs,
            dual_photo_b_subset_of_a,
            deferred_red_mask,
            deferred_red_photo,
        })
    }

    /// Runs Phase 1 (the 68-band L2-persistent kernel) for one planned All-6 batch.
    pub(super) fn run_all6_p1(
        &mut self,
        batch: &[(Arc<Frame>, Option<Timestamp>)],
        plan: All6BatchPlan,
    ) -> All6P1Raw {
        self.materialize_detection_stand_ins();
        for &ci in &plan.batch_counts {
            let was_bs = self.countings[ci].counter.is_bitsliced();
            self.countings[ci].enable_or_convert_bitsliced(&self.bands, plan.frames[0].window_from);
            self.countings[ci].counter.ensure_allocated(&self.bands);
            debug_assert!(
                !self.countings[ci].counter.is_bitsliced()
                    || self.countings[ci]
                        .counter
                        .bit_slices_reach(plan.last_number())
            );
            if !was_bs
                && self.countings[ci].counter.is_bitsliced()
                && let Some(pi) = self.countings[ci].twin_parent
            {
                let [parent, child] = self
                    .countings
                    .get_disjoint_mut([pi, ci])
                    .expect("distinct parent and child");
                if parent.counter.is_bitsliced() {
                    child
                        .counter
                        .recompute_bs_hist_totals(Some((&parent.counter, &child.twin_detached)));
                }
            }
        }
        let static_tables = self.get_or_init_all6_static(&plan.share_pairs);
        let counting_for = self.countings_for();
        let mut ci_to_batch: Vec<Option<usize>> = vec![None; self.countings.len()];
        for (bpos, &ci) in plan.batch_counts.iter().enumerate() {
            ci_to_batch[ci] = Some(bpos);
        }
        let mut p1_countings: Vec<&mut super::counting::CountingStage> =
            Vec::with_capacity(plan.batch_counts.len());
        for (ci, st) in self.countings.iter_mut().enumerate() {
            if ci_to_batch[ci].is_some() {
                p1_countings.push(st);
            }
        }
        let prev_num = u32::try_from(self.frames).expect("frame count fits u32");
        let prev_frame_0 = self
            .last_batch_frame
            .as_ref()
            .filter(|(n, _)| *n == prev_num)
            .map(|(_, f)| f.as_ref());
        let next_last_frame = batch
            .last()
            .zip(plan.frames.last())
            .map(|((f, _), fp)| (fp.number, Arc::clone(f)));
        let bands = &*self.bands;
        let samples = self.samples.as_deref();
        let sample_photo_read: [bool; 2] =
            core::array::from_fn(|pi| self.lit_areas.iter().any(|area| area.photometry == pi));
        let (raw, _) = run_all6_p1_parts(
            bands,
            self.frame,
            self.boxes,
            &static_tables,
            &mut self.code_values,
            &mut self.photometries,
            &mut self.detections,
            &mut self.red_detections,
            &mut self.tier_red,
            &mut p1_countings,
            &mut self.rules,
            &mut self.packed_u64_pool,
            samples,
            sample_photo_read,
            &counting_for,
            &ci_to_batch,
            prev_num,
            prev_frame_0,
            None,
            None,
            batch,
            plan,
        );
        self.last_batch_frame = next_last_frame;
        raw
    }

    fn get_or_init_all6_static(&mut self, share_pairs: &[(usize, usize)]) -> Arc<All6StaticTables> {
        let mut deferred_red_mask = 0_u8;
        for lazy in [
            self.lazy_red_share.as_deref(),
            self.lazy_red_share_extra.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if lazy.red_detection < 8 {
                deferred_red_mask |= 1_u8 << lazy.red_detection;
            }
        }
        if let Some(cached) = self.all6_static.as_ref()
            && cached.share_pairs_key.as_slice() == share_pairs
            && cached.deferred_red_mask_key == deferred_red_mask
        {
            return Arc::clone(cached);
        }
        let built = Arc::new(All6StaticTables::build(
            &self.photometries,
            &self.red_detections,
            share_pairs,
            deferred_red_mask,
        ));
        self.all6_static = Some(Arc::clone(&built));
        built
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "Phase 1 band-persistent All-6 kernel on disjoint Analyzer fields so it can run concurrently with Phase 1b of the prior batch"
)]
fn run_all6_p1_parts(
    bands: &crate::bands::Bands,
    frame: crate::flash::admission::FrameSize,
    boxes_val: crate::flash::balance::Boxes,
    static_tables: &All6StaticTables,
    code_values: &mut CodeValueHistory,
    photometries: &mut [super::stages::PhotometryStage],
    detections: &mut [super::stages::DetectionStage],
    red_detections: &mut [super::stages::RedDetectionStage],
    tier_red: &mut [RedHistory],
    p1_countings: &mut [&mut super::counting::CountingStage],
    rules: &mut [super::rule_state::RuleState],
    packed_u64_pool: &mut Vec<Vec<Vec<u64>>>,
    samples: Option<&Samples>,
    sample_photo_read: [bool; 2],
    counting_for: &[usize],
    ci_to_batch: &[Option<usize>],
    prev_num: FrameNumber,
    prev_frame_0: Option<&Frame>,
    pre_band_red_override: Option<PreBandRedOverride<'_>>,
    fused_snaps_ctx: Option<All6FusedSnapsContext<'_>>,
    batch: &[(Arc<Frame>, Option<Timestamp>)],
    plan: All6BatchPlan,
) -> (All6P1Raw, Option<FusedSnapsOut>) {
    type ChannelTriple<'a> = (&'a mut [u8], &'a [u8], &'a [u8]);
    type RedBitsTriple<'a> = (&'a mut [u64], &'a [u64], &'a [u64]);

    let k = plan.frames.len();
    let width = frame.width;
    let height = frame.height;
    let pixels = width * height;
    let block_cols = width.div_ceil(BAND_ROWS);
    let num_bands = height.div_ceil(BAND_ROWS);
    let band_pixels = width * BAND_ROWS;
    let last_plan = &plan.frames[k - 1];
    let tail_keep_count = ((last_plan.number - last_plan.keep_from) as usize + 1).min(k);
    let tail_start = k - tail_keep_count;
    let num_reds = red_detections.len();
    let num_batch_counts = plan.batch_counts.len();
    for detection in detections.iter_mut() {
        detection.reads_its_own_transitions();
    }
    let links_moving: [bool; 7] = core::array::from_fn(|di| {
        rules.iter().any(|rule| {
            rule.moving_counts[0].is_some()
                && super::stages::detection_for(detections, rule.detection) == di
        })
    });

    let links_moving_red: [bool; 8] = core::array::from_fn(|ri| links_moving_red(rules, ri));

    // Check whether batch `N`'s `fused_snaps` can execute band-locally at the top of batch
    // `N+1`'s `bands.run_scratch_fine` (before `begin_batch_frames_with_undo` mutates band `b`).
    // Fall back to standalone `run_all6_fused_snaps` only when a referenced counter is dense
    // (e.g., non-64-aligned narrow frames) or a tier is transitioning between Dense and BitSliced.
    let mut standalone_fused_out: Option<FusedSnapsOut> = None;
    let mut fused_band_plan: Option<FusedSnapsBandPlan<'_>> = None;
    if let Some(ctx) = fused_snaps_ctx {
        if can_fuse_snaps_into_p1(
            &ctx,
            p1_countings,
            rules,
            counting_for,
            ci_to_batch,
            &plan,
            width,
        ) {
            fused_band_plan = Some(prepare_fused_snaps_band_plan(
                ctx,
                &ctx.fs.bounds_jobs,
                p1_countings,
                num_bands,
            ));
        } else {
            standalone_fused_out = Some(run_all6_fused_snaps(
                bands,
                frame,
                boxes_val,
                p1_countings,
                rules,
                ctx,
            ));
        }
    }

    // Allocate/recycle output planes: `2 B/px` quantized `i16` for all `k` frames and
    // `4 B/px` exact `u32` ONLY for the `tail_keep_count` frames kept in photometry history.
    let mut lum_q_outs: [Vec<Vec<i16>>; 2] = [
        (0..k)
            .map(|_| photometries[0].take_lum_q_buffer())
            .collect(),
        (0..k)
            .map(|_| photometries[1].take_lum_q_buffer())
            .collect(),
    ];
    let mut lum_tail_outs: [Vec<Vec<u32>>; 2] = [
        (0..tail_keep_count)
            .map(|_| photometries[0].luminance.take_buffer())
            .collect(),
        (0..tail_keep_count)
            .map(|_| photometries[1].luminance.take_buffer())
            .collect(),
    ];
    let batch_frames: Vec<Arc<Frame>> = batch[..k].iter().map(|(f, _)| Arc::clone(f)).collect();
    let block_len = num_bands * block_cols;
    let mut block_outs: [Vec<Vec<(u32, u32)>>; 2] = [
        (0..k)
            .map(|_| photometries[0].take_block_range_buffer(block_len))
            .collect(),
        (0..k)
            .map(|_| photometries[1].take_block_range_buffer(block_len))
            .collect(),
    ];
    code_values.split_into_planes(bands);
    let mut code_tail_outs: Vec<Vec<[u8; 3]>> = {
        let CodeValueHistory::Planes(code_hist) = code_values else {
            unreachable!()
        };
        (0..tail_keep_count)
            .map(|_| code_hist.take_buffer())
            .collect()
    };
    let mut red_tail_outs: [Vec<Vec<bool>>; 2] = [
        (0..tail_keep_count)
            .map(|_| photometries[0].saturated_red.take_buffer())
            .collect(),
        (0..tail_keep_count)
            .map(|_| photometries[1].saturated_red.take_buffer())
            .collect(),
    ];

    // Snapshot zero-copy shared handles for pre-batch history frames.
    let (pre_older_code, pre_prev_code) = {
        let CodeValueHistory::Planes(code_hist) = &*code_values else {
            unreachable!()
        };
        let prev = code_hist.frame_arc(prev_num).expect("checked in plan");
        let older = code_hist
            .frame_arc(prev_num - 1)
            .unwrap_or_else(|| Arc::clone(&prev));
        (older, prev)
    };
    let mut pre_prev_lum: Vec<Arc<Vec<u32>>> = Vec::with_capacity(2);
    let mut pre_older_lum: Vec<Arc<Vec<u32>>> = Vec::with_capacity(2);
    let mut pre_prev_red: Vec<Arc<Vec<bool>>> = Vec::with_capacity(2);
    let mut pre_older_red: Vec<Arc<Vec<bool>>> = Vec::with_capacity(2);
    let mut pre_prev_band_red: [Vec<bool>; 2] = [vec![true; num_bands], vec![true; num_bands]];
    let mut pre_older_band_red: [Vec<bool>; 2] = [vec![true; num_bands], vec![true; num_bands]];
    for pi in 0..2 {
        let p = &photometries[pi];
        let pl = p.luminance.frame_arc(prev_num).expect("checked in plan");
        let ol = p
            .luminance
            .frame_arc(prev_num - 1)
            .unwrap_or_else(|| Arc::clone(&pl));
        let pr = p
            .saturated_red
            .frame_arc(prev_num)
            .expect("checked in plan");
        let or = p
            .saturated_red
            .frame_arc(prev_num - 1)
            .unwrap_or_else(|| Arc::clone(&pr));
        pre_prev_lum.push(pl);
        pre_older_lum.push(ol);
        pre_prev_red.push(pr);
        pre_older_red.push(or);
        if let Some((ov_prev, ov_older)) = pre_band_red_override {
            if ov_prev[pi].len() == num_bands {
                pre_prev_band_red[pi].clone_from(&ov_prev[pi]);
            }
            if ov_older[pi].len() == num_bands {
                pre_older_band_red[pi].clone_from(&ov_older[pi]);
            }
        } else {
            for s in &p.summaries {
                if s.number == prev_num - 1 && s.band_any_red_own.len() == num_bands {
                    pre_older_band_red[pi].clone_from(&s.band_any_red_own);
                }
                if s.number == prev_num && s.band_any_red_own.len() == num_bands {
                    pre_prev_band_red[pi].clone_from(&s.band_any_red_own);
                }
            }
        }
    }

    let det_measures_origins: [bool; 7] =
        core::array::from_fn(|di| detections[di].measures_origins);

    // Ensure `turns[1].different` is sized, and drop stale dense transition planes in O(1)
    // since Phase 2 never reads dense `detections[*].transitions` or `red_detections[*].transitions`.
    let init_turns = detections[plan.turns[1]].different.is_empty();
    let split_stride = band_pixels.div_ceil(64);
    detections[plan.turns[1]]
        .different
        .resize(num_bands * split_stride, 0);
    for det in detections.iter_mut() {
        det.transitions.clear();
    }
    for red in red_detections.iter_mut() {
        red.transitions.clear();
    }

    // Prepare per-photometry read-only tables and watched cutoffs.
    let photometers = [&*photometries[0].photometer, &*photometries[1].photometer];
    let tables_256: [&[u32; 256]; 2] = [
        photometers[0]
            .table()
            .try_into()
            .expect("8-bit fast own photometry"),
        photometers[1]
            .table()
            .try_into()
            .expect("8-bit fast own photometry"),
    ];
    let classes_8 = &static_tables.classes_8;
    let sc_clamp_low = static_tables.sc_clamp_low;
    let sc_luts_ref = &static_tables.sc_luts;
    let sc_lut_covers = static_tables.sc_lut_covers;
    let sc_pairs_ref = static_tables.sc_pairs.as_slice();
    let photo_cutoffs: [Vec<u32>; 2] = [
        photometries[0].cutoffs.iter().map(|c| c.cutoff).collect(),
        photometries[1].cutoffs.iter().map(|c| c.cutoff).collect(),
    ];

    // Red metadata & single-channel stand-in state.
    let mut no_tier = RedHistory::default();
    let history = tier_red.first_mut().unwrap_or(&mut no_tier);
    let mut red_for_tier = vec![false; red_detections.len()];
    for &index in &history.detections {
        red_for_tier[index] = true;
    }
    let tier_red = &mut history.bands;
    let red_photos: Vec<usize> = red_detections.iter().map(|r| r.photometry).collect();
    let red_distances: Vec<_> = red_detections.iter().map(|r| r.distance).collect();
    let red_sc_stand_in: Vec<Option<usize>> = red_detections
        .iter()
        .map(|r| r.single_channel_stand_in)
        .collect();
    let red_sc_detached_init: Vec<Vec<bool>> = red_detections
        .iter()
        .map(|r| r.single_channel_detached.clone())
        .collect();

    // Map `batch_counts` metadata & tier/scene metadata.
    let batch_count_dets: Vec<Detection> = p1_countings.iter().map(|st| st.detection).collect();

    let mut tier_metas: Vec<All6TierMeta> = Vec::new();
    let mut tier_iters: Vec<std::vec::IntoIter<All6TierBand<'_>>> = Vec::new();
    let mut bpos_to_tier: [Option<usize>; 12] = [None; 12];
    let mut scene_metas: Vec<All6SceneMeta> = Vec::new();
    let first_wf_init = plan.frames[0].window_from;
    let turns_strong_limit_init = rules
        .iter()
        .filter_map(|r| r.scene.as_ref())
        .find(|s| s.detection == plan.turns[1])
        .map(|s| s.changes.strength())
        .or_else(|| {
            rules
                .iter()
                .find(|r| r.tier.is_some() && r.detection == plan.turns[1])
                .and_then(|r| r.tier.as_ref())
                .map(|t| t.strengths.limit())
        });
    let count_slow_inversions = rules.iter().any(|rule| {
        rule.scene
            .as_ref()
            .is_some_and(|scene| scene.turns.is_some())
    });
    for (ri, rule) in rules.iter_mut().enumerate() {
        if let Some(tier) = rule.tier.as_mut() {
            let lum_ci = counting_for[rule.kinds[0].counting];
            let bpos = ci_to_batch[lum_ci].expect("tier rule uses Phase-1 AdmitAll counter");
            let fast_place = runs_over(tier.transition_limit()) - 1;
            let allow_bs = p1_countings[bpos].counter.bs_band(0).is_some();
            let same_origin_run = rule.detection == plan.turns[1]
                && turns_strong_limit_init == Some(tier.strengths.limit());
            let (limit, slices) = tier.strengths.split_all6_bands_mut(
                bands,
                first_wf_init,
                allow_bs,
                same_origin_run,
            );
            bpos_to_tier[bpos] = Some(tier_metas.len());
            tier_metas.push(All6TierMeta {
                rule_idx: ri,
                batch_count_pos: bpos,
                twin_parent_pos: plan.twin_parent_pos[bpos],
                det_idx: rule.detection,
                photometry_idx: detections[rule.detection].photometry,
                limit,
                fast_place,
            });
            tier_iters.push(slices.into_iter());
        }
        if let Some(scene) = rule.scene.as_ref() {
            scene_metas.push(All6SceneMeta {
                rule_idx: ri,
                det_idx: scene.detection,
                photometry_idx: detections[scene.detection].photometry,
                strength: scene.changes.strength(),
            });
        }
    }
    // Where batch `N+1` keeps each tier of batch `N`.
    let ft_prev_to_next: Vec<Option<usize>> =
        fused_band_plan.as_ref().map_or_else(Vec::new, |fp| {
            fp.ctx
                .tier_metas_prev
                .iter()
                .map(|tm_prev| {
                    tier_metas
                        .iter()
                        .position(|tm_next| tm_next.rule_idx == tm_prev.rule_idx)
                })
                .collect()
        });
    let ft_prev_to_next_ref = ft_prev_to_next.as_slice();
    let fused_plan_ref = fused_band_plan.as_ref();

    // Build per-band mutable iterators.
    let mut lum_q_iters: [Vec<core::slice::ChunksMut<'_, i16>>; 2] = {
        let [l0, l1] = &mut lum_q_outs;
        [
            l0.iter_mut().map(|v| bands.of_mut(v)).collect(),
            l1.iter_mut().map(|v| bands.of_mut(v)).collect(),
        ]
    };
    let mut lum_tail_iters: [Vec<core::slice::ChunksMut<'_, u32>>; 2] = {
        let [l0, l1] = &mut lum_tail_outs;
        [
            l0.iter_mut().map(|v| bands.of_mut(v)).collect(),
            l1.iter_mut().map(|v| bands.of_mut(v)).collect(),
        ]
    };
    let mut block_iters: [Vec<core::slice::ChunksMut<'_, (u32, u32)>>; 2] = {
        let [b0, b1] = &mut block_outs;
        [
            b0.iter_mut().map(|v| v.chunks_mut(block_cols)).collect(),
            b1.iter_mut().map(|v| v.chunks_mut(block_cols)).collect(),
        ]
    };
    let mut code_tail_iters: Vec<_> = code_tail_outs
        .iter_mut()
        .map(|frame| planes_of_mut(frame).map(|plane| bands.of_mut(plane)))
        .collect();
    let mut red_tail_iters: [Vec<core::slice::ChunksMut<'_, bool>>; 2] = {
        let [r0, r1] = &mut red_tail_outs;
        [
            r0.iter_mut().map(|v| bands.of_mut(v)).collect(),
            r1.iter_mut().map(|v| bands.of_mut(v)).collect(),
        ]
    };

    // Split stateful extrema and split-bit slices across bands.
    let mut ext_turns_cut_iter = None;
    let mut ext_turns_all_iter = None;
    let mut ext_plain_long_iter = None;
    let mut split_iter = None;
    for (di, d) in detections.iter_mut().enumerate() {
        if di == plan.turns[0] {
            ext_turns_cut_iter = Some(d.extrema.bands_mut_q(bands));
        } else if di == plan.turns[1] {
            ext_turns_all_iter = Some(d.extrema.bands_mut_q(bands));
            split_iter = Some(d.different.chunks_mut(split_stride));
        } else if di == plan.plain[0] {
            ext_plain_long_iter = Some(d.extrema.bands_mut_q(bands));
        }
    }
    let mut ext_turns_cut_iter = ext_turns_cut_iter.expect("turns[0] extrema");
    let mut ext_turns_all_iter = ext_turns_all_iter.expect("turns[1] extrema");
    let mut ext_plain_long_iter = ext_plain_long_iter.expect("plain[0] extrema");
    let mut split_iter = split_iter.expect("turns[1] split");

    let mut red_state_iters = Vec::with_capacity(num_reds);
    for (ri, r) in red_detections.iter_mut().enumerate() {
        let iter = if (plan.deferred_red_mask & (1_u8 << ri)) != 0 {
            if let Some(GradualRed::RedShare {
                states,
                last_dark,
                unbroken,
            }) = &mut r.gradual
                && !states.is_empty()
            {
                *states = red::ShareStates::Empty;
                *last_dark = Vec::new();
                *unbroken = Vec::new();
            }
            All6RedIter::Deferred
        } else {
            match &mut r.gradual {
                None => All6RedIter::Sampled,
                Some(GradualRed::SingleChannel(legs)) => All6RedIter::SingleChannel {
                    legs: bands.of_mut(legs),
                    active: r.single_channel_active.iter_mut(),
                },
                Some(GradualRed::RedShare {
                    states, unbroken, ..
                }) => match states {
                    red::ShareStates::EightOwn {
                        hot,
                        origins,
                        cold,
                        min_ratio,
                        block_max_ratio,
                        block_dark_mask,
                        block_uv_mask,
                    } => {
                        unbroken.resize_with(num_bands, red::Unbroken::default);
                        All6RedIter::RedShare8 {
                            hot: bands.of_mut(hot),
                            origins: bands.of_mut(origins),
                            cold: bands.of_mut(cold),
                            min_ratio: bands.of_mut(min_ratio),
                            unbroken: unbroken.iter_mut(),
                            block_max_ratio: width
                                .is_multiple_of(64)
                                .then(|| block_max_ratio.chunks_mut(band_pixels / 64)),
                            block_dark_mask: width
                                .is_multiple_of(64)
                                .then(|| block_dark_mask.chunks_mut(band_pixels / 64)),
                            block_uv_mask: width
                                .is_multiple_of(64)
                                .then(|| block_uv_mask.chunks_mut(band_pixels / 64)),
                        }
                    }
                    _ => unreachable!("checked EightOwn in plan"),
                },
            }
        };
        red_state_iters.push(iter);
    }

    let mut count_iters: Vec<std::vec::IntoIter<BandRing<'_>>> =
        Vec::with_capacity(num_batch_counts);
    let mut twin_detached_iters: Vec<Option<core::slice::IterMut<'_, Vec<u64>>>> =
        Vec::with_capacity(num_batch_counts);
    // The place among the batch's counts of each stage with a map of the flashes, and where the
    // cells of the map lie.
    let mut mapped_counts = Vec::new();
    for (bpos, stage) in p1_countings.iter_mut().enumerate() {
        if let Some(map) = &stage.tally {
            mapped_counts.push((bpos, map.places()));
        }
        count_iters.push(stage.counter.band_rings_raw(bands).into_iter());
        twin_detached_iters
            .push(plan.twin_parent_pos[bpos].map(|_| stage.twin_detached.iter_mut()));
    }

    // Assemble the `num_bands` independent jobs.
    if packed_u64_pool.len() < num_bands {
        packed_u64_pool.resize_with(num_bands, Vec::new);
    }
    let mut packed_pool_iter = packed_u64_pool.iter_mut();
    let mut jobs = Vec::with_capacity(num_bands);
    tier_red.resize_with(num_bands, RedBand::default);
    for (band, red_band) in tier_red.iter_mut().enumerate() {
        let first = band * band_pixels;
        let len = band_pixels.min(pixels - first);
        let mut lum_q_b: [[&mut [i16]; ALL6_MAX_BATCH_FRAMES]; 2] =
            core::array::from_fn(|_| core::array::from_fn(|_| &mut [][..]));
        for pi in 0..2 {
            for (dst, it) in lum_q_b[pi].iter_mut().zip(lum_q_iters[pi].iter_mut()) {
                *dst = it.next().expect("band");
            }
        }
        let mut lum_tail_b: [[&mut [u32]; ALL6_MAX_BATCH_FRAMES]; 2] =
            core::array::from_fn(|_| core::array::from_fn(|_| &mut [][..]));
        for pi in 0..2 {
            for (dst, it) in lum_tail_b[pi].iter_mut().zip(lum_tail_iters[pi].iter_mut()) {
                *dst = it.next().expect("band");
            }
        }
        let mut block_b: [[&mut [(u32, u32)]; ALL6_MAX_BATCH_FRAMES]; 2] =
            core::array::from_fn(|_| core::array::from_fn(|_| &mut [][..]));
        for pi in 0..2 {
            for (dst, it) in block_b[pi].iter_mut().zip(block_iters[pi].iter_mut()) {
                *dst = it.next().expect("band");
            }
        }
        let mut code_tail_b: [[&mut [u8]; 3]; ALL6_MAX_BATCH_FRAMES] =
            core::array::from_fn(|_| core::array::from_fn(|_| &mut [][..]));
        for (dst, planes) in code_tail_b.iter_mut().zip(code_tail_iters.iter_mut()) {
            *dst = planes.each_mut().map(|plane| plane.next().expect("band"));
        }
        let mut red_tail_b: [[&mut [bool]; ALL6_MAX_BATCH_FRAMES]; 2] =
            core::array::from_fn(|_| core::array::from_fn(|_| &mut [][..]));
        for pi in 0..2 {
            for (dst, it) in red_tail_b[pi].iter_mut().zip(red_tail_iters[pi].iter_mut()) {
                *dst = it.next().expect("band");
            }
        }
        let mut reds: [All6RedSlice<'_>; 8] = [const { All6RedSlice::Sampled }; 8];
        for (dst, state_iter) in reds.iter_mut().zip(red_state_iters.iter_mut()) {
            *dst = match state_iter {
                All6RedIter::Sampled => All6RedSlice::Sampled,
                All6RedIter::SingleChannel { legs, active } => All6RedSlice::SingleChannel {
                    legs: legs.next().expect("band"),
                    active: active.next().expect("band"),
                },
                All6RedIter::RedShare8 {
                    hot,
                    origins,
                    cold,
                    min_ratio,
                    unbroken,
                    block_max_ratio,
                    block_dark_mask,
                    block_uv_mask,
                } => All6RedSlice::RedShare8 {
                    unbroken: unbroken.next().expect("band"),
                    hot: hot.next().expect("band"),
                    origins: origins.next().expect("band"),
                    cold: cold.next().expect("band"),
                    min_ratio: min_ratio.next().expect("band"),
                    block_max_ratio: block_max_ratio.as_mut().map(|it| it.next().expect("band")),
                    block_dark_mask: block_dark_mask.as_mut().map(|it| it.next().expect("band")),
                    block_uv_mask: block_uv_mask.as_mut().map(|it| it.next().expect("band")),
                },
                All6RedIter::Deferred => All6RedSlice::Deferred,
            };
        }
        let counts = count_iters
            .iter_mut()
            .map(|it| it.next().expect("band"))
            .collect();
        let mut twin_detached: [Option<&mut [u64]>; 12] = [const { None }; 12];
        for (dst, opt) in twin_detached.iter_mut().zip(twin_detached_iters.iter_mut()) {
            *dst = opt
                .as_mut()
                .map(|it| it.next().expect("band").as_mut_slice());
        }
        let tiers = tier_iters
            .iter_mut()
            .map(|it| it.next().expect("band"))
            .collect();
        jobs.push(All6BandJob {
            band,
            len,
            lum_q_outs: lum_q_b,
            lum_tail_outs: lum_tail_b,
            block_outs: block_b,
            code_tail_outs: code_tail_b,
            red_tail_outs: red_tail_b,
            ext_turns_cut: ext_turns_cut_iter.next().expect("band"),
            ext_turns_all: ext_turns_all_iter.next().expect("band"),
            ext_plain_long: ext_plain_long_iter.next().expect("band"),
            split: split_iter.next().expect("band"),
            reds,
            counts,
            twin_detached,
            tiers,
            tier_red: red_band,
            packed_pool: packed_pool_iter.next().expect("band packed pool"),
        });
    }

    // Borrow immutable references for the parallel band-persistent Phase 1 kernel.
    let plan_ref = &plan;
    let mapped_counts_ref = &mapped_counts;
    let batch_numbers: Vec<FrameNumber> = plan.frames.iter().map(|fp| fp.number).collect();
    let batch_numbers_ref = &batch_numbers;
    let box_cols = boxes_val.columns();
    let pre_older_code_ref = planes_of(&pre_older_code);
    let pre_prev_code_ref = planes_of(&pre_prev_code);
    let pre_prev_lum_ref: [&[u32]; 2] = [pre_prev_lum[0].as_slice(), pre_prev_lum[1].as_slice()];
    let pre_older_lum_ref: [&[u32]; 2] = [pre_older_lum[0].as_slice(), pre_older_lum[1].as_slice()];
    let pre_prev_red_ref: [&[bool]; 2] = [pre_prev_red[0].as_slice(), pre_prev_red[1].as_slice()];
    let pre_older_red_ref: [&[bool]; 2] =
        [pre_older_red[0].as_slice(), pre_older_red[1].as_slice()];
    let pre_prev_band_red_ref = &pre_prev_band_red;
    let pre_older_band_red_ref = &pre_older_band_red;
    let photo_cutoffs_ref = &photo_cutoffs;
    let red_photos_ref = &red_photos;
    let red_distances_ref = &red_distances;
    let red_sc_stand_in_ref = &red_sc_stand_in;
    let red_sc_detached_init_ref = &red_sc_detached_init;
    let batch_count_dets_ref = &batch_count_dets;
    let tier_metas_ref = &tier_metas;
    let scene_metas_ref = &scene_metas;
    let joint_scene_idx = scene_metas.iter().position(|s| s.det_idx == plan.joint[2]);
    let turns_scene_idx = scene_metas.iter().position(|s| s.det_idx == plan.turns[1]);
    let turns_strong_limit = turns_scene_idx
        .map(|idx| scene_metas[idx].strength)
        .or_else(|| {
            tier_metas
                .iter()
                .find(|t| t.det_idx == plan.turns[1])
                .map(|t| t.limit)
        });
    let share_pair_tables_ref = &static_tables.share_pair_tables;
    let share_single_tables_ref = &static_tables.share_single_tables;
    let dual_photo_tables_ref = &static_tables.dual_photo_tables;
    let max_gb_for_red = &static_tables.max_gb_for_red;

    let band_results: Vec<All6BandOut> =
            bands
                .run_scratch_fine(jobs, All6WorkerScratch::default, |scratch, mut job| {
                    let band = job.band;
                    let first_row = band * BAND_ROWS;
                    let first = band * band_pixels;
                    let len = job.len;
                    let band_px_w0 = first >> 6;
                    let band_px_w_len = if len == 0 {
                        0
                    } else {
                        ((first + len - 1) >> 6) - band_px_w0 + 1
                    };
                    let rows = len / width;
                    let words_per_row = width.div_ceil(64);
                    // Sub-tile rows (2 rows = 3,840 px = 60 blocks at 1080p) so ALL per-pixel
                    // stateful arrays (`Extrema`, `ShareStates`, `SingleChannel`, twin `Counter`s,
                    // `RunStrengths`) fit ~675 KB/core inside shared 4 MB E-core L2 caches across
                    // all K frames without thrashing!
                    let tile_rows = if width.is_multiple_of(64) && BAND_ROWS == 16 && rows >= 2 {
                        2
                    } else {
                        rows
                    };
                    let num_tiles = rows.div_ceil(tile_rows);

                    let mut init_sc_detached = [true; 8];
                    for (ri, init) in red_sc_detached_init_ref.iter().enumerate() {
                        if ri < 8 && !init.is_empty() {
                            init_sc_detached[ri] = init[band];
                        }
                    }
                    let mut band_sc_detached = init_sc_detached;
                    let mut tile_stayed_attached: [[bool; 8]; 8] = [[false; 8]; 8];

                    // Reset pooled per-band block range envelopes L1-hot before merging tiles.
                    for blocks in &mut job.block_outs {
                        for row in &mut blocks[..k] {
                            row.fill((u32::MAX, 0_u32));
                        }
                    }

                    let band_samples = samples.map_or(&[][..], |s| s.band_samples(band));
                    let mut frames_out: Vec<std::sync::Mutex<All6BandFrameOut>> = (0..k)
                        .map(|_| {
                            std::sync::Mutex::new(All6BandFrameOut {
                                same_code: true,
                                block_changed: [0; 4],
                                min_lum: [u32::MAX; 2],
                                max_lum: [0; 2],
                                any_red: [false; 2],
                                deferred_red_popcount: [0; 2],
                                deferred_red_w0: [0; 2],
                                deferred_red_bits: [Vec::new(), Vec::new()],
                                same_lum: [true; 2],
                                cutoff_min: [[u32::MAX; 4]; 2],
                                changed_bounds: [None; 2],
                                det_any: [false; 7],
                                det_gradual: [false; 7],
                                det_counts: [[0; 2]; 7],
                                packed_wcag: None,
                                gradual_wcag: None,
                                packed_trace: None,
                                written_wcag: WrittenWords::default(),
                                written_gradual: WrittenWords::default(),
                                written_trace: WrittenWords::default(),
                                packed_last_lum: Vec::new(),
                                tier_undo: Vec::new(),
                                red_detected: [red::Detected::default(); 8],
                                red_overlap: [RedOverlap::None; 12],
                                red_counts: [[0; 2]; 8],
                                sparse_red_cohorts: Vec::new(),
                                sparse_red_dirs: Vec::new(),
                                count_recorded: core::array::from_fn(|_| None),
                                near_areas: Vec::new(),
                                over_snaps: Vec::new(),
                                scene_counts: [(0, 0); 4],
                                strong_turns: Vec::new(),
                                strong_turn_pixels: 0,
                                cells: [const { None }; 7],
                                red_cells: Vec::new(),
                                strong_cells: Vec::new(),
                                tier_red_cells: Vec::new(),
                                tall_differs_from_tcut: false,
                                joint_differs_from_trace: false,
                                sample_lum: [
                                    if sample_photo_read[0] {
                                        vec![0_u32; band_samples.len()]
                                    } else {
                                        Vec::new()
                                    },
                                    if sample_photo_read[1] {
                                        vec![0_u32; band_samples.len()]
                                    } else {
                                        Vec::new()
                                    },
                                ],
                                started: Started::of_maps(mapped_counts_ref.len()),
                            })
                        })
                        .collect();

                    if scratch.tile_newest.len() < num_batch_counts {
                        scratch.tile_newest.resize_with(num_batch_counts, Vec::new);
                    }

                    let [d_tcut, d_tall] = plan_ref.turns;
                    let [d_trace, d_jcut, d_jall] = plan_ref.joint;
                    let [d_plong, d_pshort] = plan_ref.plain;

                    let first_batch_num = plan_ref.frames[0].number;
                    let last_batch_num = plan_ref.frames[k - 1].number;
                    let first_batch_wf = plan_ref.frames[0].window_from;
                    let last_batch_wf = plan_ref.frames[k - 1].window_from;
                    let mut record_pause_undo = [false; 12];
                    for bpos in 0..num_batch_counts {
                        if plan_ref.spill_ok
                            && plan_ref.lazy_over_bpos[bpos]
                            && plan_ref.need_lazy_over[bpos][..k.saturating_sub(1)]
                                .iter()
                                .any(|&x| x)
                        {
                            record_pause_undo[bpos] = true;
                            if let Some(ppos) = plan_ref.twin_parent_pos[bpos] {
                                record_pause_undo[ppos] = true;
                            }
                        }
                    }
                    // Execute batch `N`'s historical over/tier/balance/bounds snapshots on band `b`
                    // BEFORE `begin_batch_frames_with_undo` mutates band `b` for batch `N+1`!
                    let fused_snap_out = fused_plan_ref.and_then(|fp| {
                        if !fp.active_band_flags[band] {
                            return None;
                        }
                        let countings = job
                            .counts
                            .iter()
                            .zip(&job.twin_detached[..num_batch_counts])
                            .map(|(ring, detached)| {
                                CountingOnBand::of_ring(ring, detached.as_deref())
                            })
                            .collect();
                        let mut strong: Vec<Option<StrongOnBand<'_>>> =
                            ft_prev_to_next_ref.iter().map(|_| None).collect();
                        for (ft_next, tier) in job.tiers.iter_mut().enumerate() {
                            if let Some(ft_prev) =
                                ft_prev_to_next_ref.iter().position(|&n| n == Some(ft_next))
                            {
                                strong[ft_prev] = Some(StrongOnBand::of_tier(tier));
                            }
                        }
                        Some(run_fused_snaps_on_band(
                            band,
                            first_row,
                            rows,
                            width,
                            boxes_val,
                            fp,
                            countings,
                            &mut strong,
                        ))
                    });

                    for (bpos, ring) in job.counts.iter_mut().enumerate() {
                        ring.begin_batch_frames_with_undo(
                            first_batch_num,
                            last_batch_num,
                            first_batch_wf,
                            record_pause_undo[bpos],
                        );
                    }
                    // Align twin-family `band_epoch` up to `max_epoch <= first_batch_wf` BEFORE
                    // re-attachment so `same_epoch` holds in `try_reattach_detached_blocks_bs` and
                    // first detach skips 480-block rebases in `copy_block_from`.
                    if first_batch_wf > 0 {
                        for ppos in 0..num_batch_counts {
                            if plan_ref.twin_parent_pos[ppos].is_some() {
                                continue;
                            }
                            let p_ep = job.counts[ppos].bs_band_epoch();
                            let mut max_ep = p_ep;
                            let mut any_child = false;
                            for (bpos, &tp) in plan_ref.twin_parent_pos.iter().enumerate() {
                                if tp == Some(ppos) {
                                    any_child = true;
                                    max_ep = max_ep.max(job.counts[bpos].bs_band_epoch());
                                }
                            }
                            if !any_child {
                                continue;
                            }
                            let target_ep = max_ep.min(first_batch_wf);
                            if target_ep == 0 {
                                continue;
                            }
                            if p_ep < target_ep {
                                job.counts[ppos].align_twin_epoch_bs(
                                    target_ep,
                                    first_batch_wf,
                                    false,
                                );
                            }
                            for (bpos, &tp) in plan_ref.twin_parent_pos.iter().enumerate() {
                                if tp == Some(ppos)
                                    && job.counts[bpos].bs_band_epoch() < target_ep
                                {
                                    let all_attached = job.twin_detached[bpos]
                                        .as_deref()
                                        .is_some_and(|d| d.iter().all(|&w| w == 0));
                                    job.counts[bpos].align_twin_epoch_bs(
                                        target_ep,
                                        first_batch_wf,
                                        all_attached,
                                    );
                                }
                            }
                        }
                    }
                    // Periodic twin block re-attachment (once per batch, O(detached blocks)):
                    // re-attach any detached block whose live state has re-converged with its
                    // parent so subsequent tiles/batches regain the 2x faster `all_attached` path.
                    for bpos in 0..num_batch_counts {
                        let Some(ppos) = plan_ref.twin_parent_pos[bpos] else {
                            continue;
                        };
                        let Some(detached) = job.twin_detached[bpos].as_deref_mut() else {
                            continue;
                        };
                        if detached.iter().all(|&w| w == 0) {
                            continue;
                        }
                        job.counts[ppos].try_reattach_detached_blocks_bs(
                            &job.counts[bpos],
                            detached,
                            first_batch_wf,
                        );
                    }
                    for tier_band in &mut job.tiers {
                        if let All6TierBand::BitSliced(bs_band, _) = tier_band {
                            bs_band.begin_batch_frames(first_batch_wf, last_batch_num);
                        }
                    }

                    // Bit slices still have the starts of every frame after the last one, so the maps
                    // take them in one go.
                    let maps_wait = mapped_counts_ref
                        .iter()
                        .all(|&(bpos, _)| job.run_starts(bpos, &plan_ref.twin_parent_pos).are_sliced());

                    let mut waiting_maps: Vec<Waiting> = mapped_counts_ref
                        .iter()
                        .filter(|_| maps_wait)
                        .map(|_| Waiting::new())
                        .collect();

                    for tile_idx in 0..num_tiles {
                        let row_off = tile_idx * tile_rows;
                        let t_rows = tile_rows.min(rows - row_off);
                        let t_px0 = row_off * width;
                        let t_len = t_rows * width;
                        let t_px1 = t_px0 + t_len;
                        let t_first = first + t_px0;
                        let t_first_row = first_row + row_off;
                        let t_blk0 = t_px0 / 64;
                        let t_blocks = t_len.div_ceil(64);
                        let t_blk1 = t_blk0 + t_blocks;
                        let tile_sample_start = band_samples.partition_point(|&(px, _)| px < t_px0);
                        let tile_sample_end = band_samples.partition_point(|&(px, _)| px < t_px1);
                        let tile_samples = &band_samples[tile_sample_start..tile_sample_end];

                        // Copy the two boundary history frames once per tile into slots 0 (older)
                        // and 1 (prev) so all K frames read contiguous SoA tile rings branch-free.
                        let rings = [
                            &mut scratch.code_r_ring,
                            &mut scratch.code_g_ring,
                            &mut scratch.code_b_ring,
                        ];
                        for (channel, ring) in rings.into_iter().enumerate() {
                            for slot in ring.iter_mut() {
                                slot.resize(t_len, 0);
                            }
                            for (slot, frame) in [pre_older_code_ref, pre_prev_code_ref]
                                .into_iter()
                                .enumerate()
                            {
                                ring[slot].copy_from_slice(&frame[channel][t_first..][..t_len]);
                            }
                        }
                        for pi in 0..2 {
                            for slot in &mut scratch.lum_ring[pi] {
                                slot.resize(t_len, 0);
                            }
                            for slot in &mut scratch.red_bits_ring[pi] {
                                slot.resize(t_blocks, 0);
                            }
                            scratch.pre_prev_red_bits[pi].resize(t_blocks, 0);
                            if pre_prev_band_red_ref[pi][band] {
                                pack_bools_into_bits(
                                    &pre_prev_red_ref[pi][t_first..][..t_len],
                                    &mut scratch.pre_prev_red_bits[pi][..t_blocks],
                                );
                            } else {
                                scratch.pre_prev_red_bits[pi][..t_blocks].fill(0);
                            }
                            scratch.pre_older_red_bits[pi].resize(t_blocks, 0);
                            if pre_older_band_red_ref[pi][band] {
                                pack_bools_into_bits(
                                    &pre_older_red_ref[pi][t_first..][..t_len],
                                    &mut scratch.pre_older_red_bits[pi][..t_blocks],
                                );
                            } else {
                                scratch.pre_older_red_bits[pi][..t_blocks].fill(0);
                            }
                        }
                        for di in 0..7 {
                            scratch.tr_rise[di].resize(t_blocks, 0);
                            scratch.tr_fall[di].resize(t_blocks, 0);
                            scratch.det_dirty[di] = true;
                        }
                        scratch.tr_lgrad.resize(t_blocks, 0);
                        scratch.org_turns_all.resize(t_len, 0);
                        scratch.org_joint_all.resize(t_len, 0);
                        scratch.strong_turns_all.resize(t_blocks, 0);
                        scratch.strong_joint_all.resize(t_blocks, 0);
                        scratch.strong_turns_dirty = true;
                        scratch.strong_joint_dirty = true;
                        if det_measures_origins[plan_ref.joint[0]] {
                            scratch.org_joint_trace.resize(t_len, 0);
                        }
                        for ri in 0..num_reds {
                            scratch.red_rise[ri].resize(t_blocks, 0);
                            scratch.red_fall[ri].resize(t_blocks, 0);
                            scratch.red_dirty[ri] = true;
                        }
                        scratch.changed_masks.resize(t_blocks, 0);
                        scratch.light_changed_masks.resize(t_blocks, 0);
                        scratch.sc_single_masks.resize(t_blocks, 0);
                        scratch.sc_multi_masks.resize(t_blocks, 0);
                        scratch.sc_toward_masks.resize(t_blocks, 0);
                        for (bpos, ring) in job.counts.iter().enumerate() {
                            scratch.tile_newest[bpos].resize(ring.ring_len() * t_blocks, 0);
                        }

                        // Borrow L2-hot tile views of all Phase-1 `BandRing`s across all K frames (stack-allocated!).
                        let mut tile_counts_arr: [Option<BandRing<'_>>; 12] =
                            [const { None }; 12];
                        for (bpos, (ring, buf)) in job
                            .counts
                            .iter_mut()
                            .zip(scratch.tile_newest.iter_mut())
                            .enumerate()
                        {
                            tile_counts_arr[bpos] = Some(ring.slice_tile(
                                t_px0,
                                t_px1,
                                t_blk0,
                                t_blk1,
                                buf,
                            ));
                        }
                        let tile_counts = &mut tile_counts_arr[..num_batch_counts];

                        let mut tile_red_ring = [
                            [
                                pre_older_band_red_ref[0][band],
                                pre_prev_band_red_ref[0][band],
                                false,
                            ],
                            [
                                pre_older_band_red_ref[1][band],
                                pre_prev_band_red_ref[1][band],
                                false,
                            ],
                        ];
                        let mut sc_detached = init_sc_detached;
                        let mut near_newest = [0_u32; 12];
                        let mut fail_newest = [0_u32; 12];
                        for bpos in 0..num_batch_counts {
                            let tc = tile_counts[bpos].as_ref().expect("tile count");
                            if let Some(np) = plan_ref.near_place[bpos] {
                                near_newest[bpos] = tc.max_newest_at(np);
                            }
                            fail_newest[bpos] = tc.max_newest_at(plan_ref.fail_place[bpos]);
                        }
                        // How many pixels of the tile have the runs that fail a limit, for the counts
                        // of luminance changes whose runs are in bit slices.
                        let pixels_over = |counts: &[Option<BandRing<'_>>],
                                           detached: &[Option<&mut [u64]>],
                                           bpos: usize| {
                            let of_count = |bpos: usize| counts[bpos].as_ref().expect("tile count");
                            let parent = plan_ref.twin_parent_pos[bpos].map(|parent| {
                                let own_blocks = detached[bpos].as_deref().expect("twin detached");
                                (of_count(parent), own_blocks)
                            });
                            of_count(bpos).pixels_over(plan_ref.fail_place[bpos], parent)
                        };
                        let mut tile_over: [Option<i32>; 12] = [None; 12];
                        for bpos in 0..num_batch_counts {
                            let tc = tile_counts[bpos].as_ref().expect("tile count");
                            if !matches!(batch_count_dets_ref[bpos], Detection::Luminance(_))
                                || !tc.is_bitsliced()
                            {
                                continue;
                            }
                            tile_over[bpos] = if tc.may_have_runs_at(plan_ref.fail_place[bpos]) {
                                pixels_over(tile_counts, &job.twin_detached, bpos)
                            } else {
                                Some(0)
                            };
                            debug_assert_eq!(
                                tile_over[bpos],
                                pixels_over(tile_counts, &job.twin_detached, bpos)
                            );
                        }
                        let mut tier_band_had_over = [false; 12];
                        let bcols = width.div_ceil(BAND_ROWS);
                        scratch.tile_blocks[0].resize(bcols, (u32::MAX, 0));
                        scratch.tile_blocks[1].resize(bcols, (u32::MAX, 0));
                        scratch.prev_tile_blocks[0].resize(bcols, (u32::MAX, 0));
                        scratch.prev_tile_blocks[1].resize(bcols, (u32::MAX, 0));
                        let mut tile_blk_valid = false;
                        let mut tile_cm_valid = [false; 2];
                        let mut tile_cm = [[u32::MAX; 4]; 2];

                        for (f, fp) in plan_ref.frames.iter().enumerate() {
                            let frame = &batch[f].0;
                            let number = fp.number;
                            let now_slot = (f + 2) % 3;
                            let prev_slot = (f + 1) % 3;
                            let older_slot = f % 3;

                            let (now_r, prev_r, older_r): ChannelTriple<'_> = split_ring_3(
                                &mut scratch.code_r_ring,
                                now_slot,
                                prev_slot,
                                older_slot,
                            );
                            let (now_g, prev_g, older_g): ChannelTriple<'_> = split_ring_3(
                                &mut scratch.code_g_ring,
                                now_slot,
                                prev_slot,
                                older_slot,
                            );
                            let (now_b, prev_b, older_b): ChannelTriple<'_> = split_ring_3(
                                &mut scratch.code_b_ring,
                                now_slot,
                                prev_slot,
                                older_slot,
                            );
                            let now_r = &mut now_r[..t_len];
                            let now_g = &mut now_g[..t_len];
                            let now_b = &mut now_b[..t_len];
                            let prev_r = &prev_r[..t_len];
                            let prev_g = &prev_g[..t_len];
                            let prev_b = &prev_b[..t_len];
                            let older_r = &older_r[..t_len];
                            let older_g = &older_g[..t_len];
                            let older_b = &older_b[..t_len];

                            // 1+2. Decode this tile's 8-bit Y'CbCr -> SoA R'G'B' + build 5 change/SC
                            // masks, skipping unchanged 16×2 Y'CbCr420 blocks against the previous frame.
                            let prev_frame_opt: Option<&Frame> = if f == 0 {
                                prev_frame_0
                            } else {
                                Some(&batch[f - 1].0)
                            };
                            let (any_diff, any_light_diff) = if let Some(pf) = prev_frame_opt
                                && let Some(res) =
                                    crate::conversion::rgb_soa_and_masks_band_8_ycbcr_diff(
                                        frame,
                                        pf,
                                        t_first_row,
                                        prev_r,
                                        prev_g,
                                        prev_b,
                                        now_r,
                                        now_g,
                                        now_b,
                                        sc_clamp_low,
                                        &mut scratch.changed_masks[..t_blocks],
                                        &mut scratch.light_changed_masks[..t_blocks],
                                        &mut scratch.sc_single_masks[..t_blocks],
                                        &mut scratch.sc_multi_masks[..t_blocks],
                                        &mut scratch.sc_toward_masks[..t_blocks],
                                    )
                            {
                                res
                            } else {
                                crate::conversion::rgb_band_into_8_soa(
                                    frame,
                                    t_first_row,
                                    now_r,
                                    now_g,
                                    now_b,
                                );
                                build_changed_and_sc_masks_8_soa(
                                    prev_r,
                                    prev_g,
                                    prev_b,
                                    now_r,
                                    now_g,
                                    now_b,
                                    sc_clamp_low,
                                    &mut scratch.changed_masks[..t_blocks],
                                    &mut scratch.light_changed_masks[..t_blocks],
                                    &mut scratch.sc_single_masks[..t_blocks],
                                    &mut scratch.sc_multi_masks[..t_blocks],
                                    &mut scratch.sc_toward_masks[..t_blocks],
                                )
                            };
                            let same_code = any_diff == 0;
                            let same_light = any_light_diff == 0;
                            let changed_mask = &scratch.changed_masks[..t_blocks];
                            let light_changed_mask = &scratch.light_changed_masks[..t_blocks];

                            if f >= tail_start {
                                let planes = &mut job.code_tail_outs[f - tail_start];
                                for (plane, now) in planes.iter_mut().zip([&*now_r, now_g, now_b]) {
                                    plane[t_px0..t_px1].copy_from_slice(now);
                                }
                            }

                            // Borrow L2-hot 3-slot `u32` tile luminance ring for both photometries.
                            // The frames kept for the next batch lie in their planes at once.
                            let [lum_ring_0, lum_ring_1] = &mut scratch.lum_ring;
                            let [lum_tail_0, lum_tail_1] = &mut job.lum_tail_outs;
                            let (now_lum_0, r_prev_lum_0, r_older_lum_0) =
                                ring_or_kept(lum_ring_0, lum_tail_0, f, tail_start, t_px0..t_px1);
                            let prev_lum_0: &[u32] = if f == 0 {
                                &pre_prev_lum_ref[0][t_first..][..t_len]
                            } else {
                                r_prev_lum_0
                            };
                            let older_lum_0: &[u32] = if f == 0 {
                                &pre_older_lum_ref[0][t_first..][..t_len]
                            } else if f == 1 {
                                &pre_prev_lum_ref[0][t_first..][..t_len]
                            } else {
                                r_older_lum_0
                            };

                            let (now_lum_1, r_prev_lum_1, r_older_lum_1) =
                                ring_or_kept(lum_ring_1, lum_tail_1, f, tail_start, t_px0..t_px1);
                            let prev_lum_1: &[u32] = if f == 0 {
                                &pre_prev_lum_ref[1][t_first..][..t_len]
                            } else {
                                r_prev_lum_1
                            };
                            let older_lum_1: &[u32] = if f == 0 {
                                &pre_older_lum_ref[1][t_first..][..t_len]
                            } else if f == 1 {
                                &pre_prev_lum_ref[1][t_first..][..t_len]
                            } else {
                                r_older_lum_1
                            };

                            let [red_ring_0, red_ring_1] = &mut scratch.red_bits_ring;
                            let (now_red_0, r_prev_red_0, r_older_red_0): RedBitsTriple<'_> =
                                split_ring_3(red_ring_0, now_slot, prev_slot, older_slot);
                            let now_red_0 = &mut now_red_0[..t_blocks];
                            let prev_red_0: &[u64] = if f == 0 {
                                &scratch.pre_prev_red_bits[0][..t_blocks]
                            } else {
                                &r_prev_red_0[..t_blocks]
                            };
                            let older_red_0: &[u64] = if f == 0 {
                                &scratch.pre_older_red_bits[0][..t_blocks]
                            } else if f == 1 {
                                &scratch.pre_prev_red_bits[0][..t_blocks]
                            } else {
                                &r_older_red_0[..t_blocks]
                            };

                            let (now_red_1, r_prev_red_1, r_older_red_1): RedBitsTriple<'_> =
                                split_ring_3(red_ring_1, now_slot, prev_slot, older_slot);
                            let now_red_1 = &mut now_red_1[..t_blocks];
                            let prev_red_1: &[u64] = if f == 0 {
                                &scratch.pre_prev_red_bits[1][..t_blocks]
                            } else {
                                &r_prev_red_1[..t_blocks]
                            };
                            let older_red_1: &[u64] = if f == 0 {
                                &scratch.pre_older_red_bits[1][..t_blocks]
                            } else if f == 1 {
                                &scratch.pre_prev_red_bits[1][..t_blocks]
                            } else {
                                &r_older_red_1[..t_blocks]
                            };

                            let [b_all_0, b_all_1] = &mut job.block_outs;
                            let block_row_0 = &mut *b_all_0[f];
                            let block_row_1 = &mut *b_all_1[f];
                            let [lq_all_0, lq_all_1] = &mut job.lum_q_outs;
                            let (prev_lum_q_0, now_lum_q_0): (Option<&[i16]>, &mut [i16]) =
                                if f > 0 {
                                    let (before, after) = lq_all_0.split_at_mut(f);
                                    (
                                        Some(&before[f - 1][t_px0..t_px1]),
                                        &mut after[0][t_px0..t_px1],
                                    )
                                } else {
                                    (None, &mut lq_all_0[0][t_px0..t_px1])
                                };
                            let (prev_lum_q_1, now_lum_q_1): (Option<&[i16]>, &mut [i16]) =
                                if f > 0 {
                                    let (before, after) = lq_all_1.split_at_mut(f);
                                    (
                                        Some(&before[f - 1][t_px0..t_px1]),
                                        &mut after[0][t_px0..t_px1],
                                    )
                                } else {
                                    (None, &mut lq_all_1[0][t_px0..t_px1])
                                };

                            // 3. Measure BOTH photometries + merge 16×16 block envelopes + L1-hot `cutoff_min` + fused `lum_q`.
                            let any_red: [bool; 2];
                            let same_lum: [bool; 2];
                            let mut photo_changed: [Option<Bounds>; 2] = [None; 2];
                            let [cm_0, cm_1] = &mut frames_out[f]
                                .get_mut()
                                .expect("unpoisoned")
                                .cutoff_min;
                            if same_light {
                                let [tile_blk_0, tile_blk_1] = &mut scratch.tile_blocks;
                                let tile_blk_0 = &mut tile_blk_0[..bcols];
                                let tile_blk_1 = &mut tile_blk_1[..bcols];
                                now_lum_0.copy_from_slice(prev_lum_0);
                                now_lum_1.copy_from_slice(prev_lum_1);
                                if let Some(plq0) = prev_lum_q_0 {
                                    now_lum_q_0.copy_from_slice(plq0);
                                } else {
                                    crate::pattern::quantize_row(now_lum_0, now_lum_q_0);
                                }
                                if let Some(plq1) = prev_lum_q_1 {
                                    now_lum_q_1.copy_from_slice(plq1);
                                } else {
                                    crate::pattern::quantize_row(now_lum_1, now_lum_q_1);
                                }
                                now_red_0.copy_from_slice(prev_red_0);
                                now_red_1.copy_from_slice(prev_red_1);
                                any_red = [
                                    tile_red_ring[0][prev_slot]
                                        && (f > 0 || now_red_0.iter().any(|&w| w != 0)),
                                    tile_red_ring[1][prev_slot]
                                        && (f > 0 || now_red_1.iter().any(|&w| w != 0)),
                                ];
                                same_lum = [true, true];
                                if !tile_blk_valid {
                                    tile_blk_0.fill((u32::MAX, 0));
                                    tile_blk_1.fill((u32::MAX, 0));
                                    compute_block_ranges(now_lum_0, width, tile_blk_0);
                                    compute_block_ranges(now_lum_1, width, tile_blk_1);
                                    tile_blk_valid = true;
                                }
                                crate::photometry::widen_ranges(block_row_0, tile_blk_0);
                                crate::photometry::widen_ranges(block_row_1, tile_blk_1);
                                if photo_cutoffs_ref[0]
                                    .iter()
                                    .zip(cm_0.iter())
                                    .any(|(&c, &m)| m > c)
                                {
                                    if !tile_cm_valid[0] {
                                        tile_cm[0] = [u32::MAX; 4];
                                        crate::photometry::update_cutoff_mins_sse2(
                                            now_lum_0,
                                            &photo_cutoffs_ref[0],
                                            &mut tile_cm[0],
                                        );
                                        tile_cm_valid[0] = true;
                                    }
                                    for (dst, &src) in cm_0
                                        .iter_mut()
                                        .zip(tile_cm[0].iter())
                                        .take(photo_cutoffs_ref[0].len())
                                    {
                                        *dst = (*dst).min(src);
                                    }
                                }
                                if photo_cutoffs_ref[1]
                                    .iter()
                                    .zip(cm_1.iter())
                                    .any(|(&c, &m)| m > c)
                                {
                                    if !tile_cm_valid[1] {
                                        tile_cm[1] = [u32::MAX; 4];
                                        crate::photometry::update_cutoff_mins_sse2(
                                            now_lum_1,
                                            &photo_cutoffs_ref[1],
                                            &mut tile_cm[1],
                                        );
                                        tile_cm_valid[1] = true;
                                    }
                                    for (dst, &src) in cm_1
                                        .iter_mut()
                                        .zip(tile_cm[1].iter())
                                        .take(photo_cutoffs_ref[1].len())
                                    {
                                        *dst = (*dst).min(src);
                                    }
                                }
                            } else {
                                tile_cm_valid = [false; 2];
                                let has_prev_blk = tile_blk_valid;
                                if has_prev_blk {
                                    core::mem::swap(
                                        &mut scratch.tile_blocks,
                                        &mut scratch.prev_tile_blocks,
                                    );
                                }
                                let [tile_blk_0, tile_blk_1] = &mut scratch.tile_blocks;
                                let tile_blk_0 = &mut tile_blk_0[..bcols];
                                let tile_blk_1 = &mut tile_blk_1[..bcols];
                                tile_blk_0.fill((u32::MAX, 0));
                                tile_blk_1.fill((u32::MAX, 0));
                                let prev_blk_0 = has_prev_blk
                                    .then_some(&scratch.prev_tile_blocks[0][..bcols]);
                                let prev_blk_1 = has_prev_blk
                                    .then_some(&scratch.prev_tile_blocks[1][..bcols]);
                                let res = if let Some(r) = photometers[0]
                                    .measure_strip_dual_own_8_with_blocks_bits_soa(
                                        photometers[1],
                                        dual_photo_tables_ref,
                                        plan_ref.dual_photo_b_subset_of_a,
                                        now_r,
                                        now_g,
                                        now_b,
                                        width,
                                        light_changed_mask,
                                        now_lum_0,
                                        now_lum_q_0,
                                        now_red_0,
                                        tile_blk_0,
                                        prev_blk_0,
                                        prev_lum_0,
                                        prev_lum_q_0,
                                        prev_red_0,
                                        tile_red_ring[0][prev_slot],
                                        now_lum_1,
                                        now_lum_q_1,
                                        now_red_1,
                                        tile_blk_1,
                                        prev_blk_1,
                                        prev_lum_1,
                                        prev_lum_q_1,
                                        prev_red_1,
                                        tile_red_ring[1][prev_slot],
                                        &photo_cutoffs_ref[0],
                                        cm_0,
                                        &photo_cutoffs_ref[1],
                                        cm_1,
                                    ) {
                                    crate::photometry::widen_ranges(block_row_0, tile_blk_0);
                                    crate::photometry::widen_ranges(block_row_1, tile_blk_1);
                                    tile_blk_valid = true;
                                    r
                                } else {
                                    tile_blk_valid = false;
                                    let now_aos: Vec<[u8; 3]> = (0..t_len)
                                        .map(|i| [now_r[i], now_g[i], now_b[i]])
                                        .collect();
                                    let mut tmp_red_0 = vec![false; t_len];
                                    let mut tmp_red_1 = vec![false; t_len];
                                    let mut tmp_prev_0 = vec![false; t_len];
                                    let mut tmp_prev_1 = vec![false; t_len];
                                    if tile_red_ring[0][prev_slot] {
                                        unpack_bits_into_bools(prev_red_0, &mut tmp_prev_0);
                                    }
                                    if tile_red_ring[1][prev_slot] {
                                        unpack_bits_into_bools(prev_red_1, &mut tmp_prev_1);
                                    }
                                    let r = photometers[0]
                                        .measure_strip_dual_own_8_with_blocks(
                                            photometers[1],
                                            dual_photo_tables_ref,
                                            plan_ref.dual_photo_b_subset_of_a,
                                            &now_aos,
                                            width,
                                            Some(changed_mask),
                                            now_lum_0,
                                            &mut tmp_red_0,
                                            block_row_0,
                                            Some(prev_lum_0),
                                            Some(&tmp_prev_0),
                                            tile_red_ring[0][prev_slot],
                                            now_lum_1,
                                            &mut tmp_red_1,
                                            block_row_1,
                                            Some(prev_lum_1),
                                            Some(&tmp_prev_1),
                                            tile_red_ring[1][prev_slot],
                                            &photo_cutoffs_ref[0],
                                            cm_0,
                                            &photo_cutoffs_ref[1],
                                            cm_1,
                                        )
                                        .expect("8-bit fast own dual photometry");
                                    if r[0].1 {
                                        pack_bools_into_bits(&tmp_red_0, now_red_0);
                                    } else {
                                        now_red_0.fill(0);
                                    }
                                    if r[1].1 {
                                        pack_bools_into_bits(&tmp_red_1, now_red_1);
                                    } else {
                                        now_red_1.fill(0);
                                    }
                                    crate::pattern::quantize_row(now_lum_0, now_lum_q_0);
                                    crate::pattern::quantize_row(now_lum_1, now_lum_q_1);
                                    r
                                };
                                any_red = [res[0].1, res[1].1];
                                same_lum = [res[0].2, res[1].2];
                                for pi in 0..2 {
                                    if let Some((limit, region_pixels)) =
                                        plan_ref.photo_burst_limit[pi]
                                    {
                                        let already_too_large = frames_out[f]
                                            .get_mut()
                                            .expect("unpoisoned")
                                            .changed_bounds[pi]
                                            .is_some_and(|b| {
                                                let area = u64::from(b.right - b.left)
                                                    * u64::from(b.bottom - b.top);
                                                limit.is_exceeded(area, region_pixels)
                                            });
                                        if !already_too_large {
                                            let too_large = |cand: Bounds| {
                                                let area = u64::from(cand.right - cand.left)
                                                    * u64::from(cand.bottom - cand.top);
                                                limit.is_exceeded(area, region_pixels)
                                            };
                                            photo_changed[pi] = if sc_clamp_low.is_some()
                                                && width.is_multiple_of(64)
                                            {
                                                let fast = changed_bounds_from_mask_64(
                                                    width,
                                                    t_first_row,
                                                    light_changed_mask,
                                                    too_large,
                                                );
                                                #[cfg(debug_assertions)]
                                                {
                                                    let slow = changed_bounds_masked_8_soa(
                                                        width,
                                                        t_first_row,
                                                        prev_r,
                                                        prev_g,
                                                        prev_b,
                                                        now_r,
                                                        now_g,
                                                        now_b,
                                                        changed_mask,
                                                        tables_256[pi],
                                                        too_large,
                                                    );
                                                    debug_assert_eq!(
                                                        fast, slow,
                                                        "changed_bounds_from_mask_64 mismatch pi={pi}"
                                                    );
                                                }
                                                fast
                                            } else {
                                                changed_bounds_masked_8_soa(
                                                    width,
                                                    t_first_row,
                                                    prev_r,
                                                    prev_g,
                                                    prev_b,
                                                    now_r,
                                                    now_g,
                                                    now_b,
                                                    changed_mask,
                                                    tables_256[pi],
                                                    too_large,
                                                )
                                            };
                                        }
                                    }
                                }
                            }
                            tile_red_ring[0][now_slot] = any_red[0];
                            tile_red_ring[1][now_slot] = any_red[1];
                            if f >= tail_start {
                                let dst0 = &mut job.red_tail_outs[0][f - tail_start][t_px0..t_px1];
                                if any_red[0] {
                                    unpack_bits_into_bools(now_red_0, dst0);
                                } else {
                                    dst0.fill(false);
                                }
                                let dst1 = &mut job.red_tail_outs[1][f - tail_start][t_px0..t_px1];
                                if any_red[1] {
                                    unpack_bits_into_bools(now_red_1, dst1);
                                } else {
                                    dst1.fill(false);
                                }
                            }

                            let fo = frames_out[f].get_mut().expect("unpoisoned");
                            if !tile_samples.is_empty() {
                                if sample_photo_read[0] {
                                    let dst = &mut fo.sample_lum[0][tile_sample_start..tile_sample_end];
                                    for (out, &(px, _)) in dst.iter_mut().zip(tile_samples) {
                                        *out = now_lum_0[px - t_px0];
                                    }
                                }
                                if sample_photo_read[1] {
                                    let dst = &mut fo.sample_lum[1][tile_sample_start..tile_sample_end];
                                    for (out, &(px, _)) in dst.iter_mut().zip(tile_samples) {
                                        *out = now_lum_1[px - t_px0];
                                    }
                                }
                            }
                            fo.same_code &= same_code;
                            // When both photometries share the same low black clamp (`sc_clamp_low`),
                            // bit `p == 0` in `light_changed_mask` proves clamped `(r,g,b)` — and
                            // therefore SDR luminance in BOTH photometries — is bit-identical to the
                            // previous frame, so sub-black letterbox/crush noise (`<= low`) does not
                            // dirty `TemporalPatternTracker` groups.
                            let (any_block_changed, block_mask) = if sc_clamp_low.is_some() {
                                (!same_light, light_changed_mask)
                            } else {
                                (!same_code, changed_mask)
                            };
                            if any_block_changed {
                                let bcols = width.div_ceil(BAND_ROWS);
                                if bcols <= 256 {
                                    if width.is_multiple_of(64) {
                                        let wpr = width / 64;
                                        for w in 0..wpr {
                                            let mut m = 0_u64;
                                            for r in 0..t_rows {
                                                m |= block_mask[r * wpr + w];
                                            }
                                            if m != 0 {
                                                let base_bx = w * 4;
                                                let mut bits = 0_u64;
                                                if (m & 0x0000_0000_0000_FFFF) != 0 {
                                                    bits |= 1_u64 << 0;
                                                }
                                                if (m & 0x0000_0000_FFFF_0000) != 0 {
                                                    bits |= 1_u64 << 1;
                                                }
                                                if (m & 0x0000_FFFF_0000_0000) != 0 {
                                                    bits |= 1_u64 << 2;
                                                }
                                                if (m & 0xFFFF_0000_0000_0000) != 0 {
                                                    bits |= 1_u64 << 3;
                                                }
                                                fo.block_changed[base_bx >> 6] |=
                                                    bits << (base_bx & 63);
                                            }
                                        }
                                    } else {
                                        for r in 0..t_rows {
                                            let row_px0 = r * width;
                                            for bx in 0..bcols {
                                                let p0 = row_px0 + bx * BAND_ROWS;
                                                let p1 = (p0 + BAND_ROWS).min(row_px0 + width);
                                                let mut p = p0;
                                                let mut hit = false;
                                                while p < p1 {
                                                    let w = block_mask[p >> 6];
                                                    let lo = p & 63;
                                                    let take = (64 - lo).min(p1 - p);
                                                    let mask = if take == 64 {
                                                        u64::MAX
                                                    } else {
                                                        ((1_u64 << take) - 1) << lo
                                                    };
                                                    if (w & mask) != 0 {
                                                        hit = true;
                                                        break;
                                                    }
                                                    p += take;
                                                }
                                                if hit {
                                                    fo.block_changed[bx >> 6] |= 1_u64 << (bx & 63);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            for pi in 0..2 {
                                fo.any_red[pi] |= any_red[pi];
                                fo.same_lum[pi] &= same_lum[pi];
                                if let Some(cb) = photo_changed[pi] {
                                    fo.changed_bounds[pi] = Some(
                                        fo.changed_bounds[pi].map_or(cb, |prev| prev.union(cb)),
                                    );
                                }
                            }

                            // 4. All 7 red detections on this 2-row tile (L2-resident, bit-packed!).
                            let mut red_detected = [red::Detected::default(); 8];
                            let mut red_done = [false; 8];
                            let now_reds: [&[u64]; 2] = [now_red_0, now_red_1];
                            let prev_reds: [&[u64]; 2] = [prev_red_0, prev_red_1];
                            let older_reds: [&[u64]; 2] = [older_red_0, older_red_1];
                            for dpi in 0..2 {
                                if !plan_ref.deferred_red_photo[dpi] || !any_red[dpi] {
                                    continue;
                                }
                                let bits = now_reds[dpi];
                                let mut sum = 0_u32;
                                let last_blk = t_blocks - 1;
                                let rem = t_len & 63;
                                let tail_mask = if rem == 0 {
                                    !0_u64
                                } else {
                                    (1_u64 << rem) - 1
                                };
                                let shift = t_first & 63;
                                let g_base = t_first >> 6;
                                if fo.deferred_red_bits[dpi].is_empty() {
                                    fo.deferred_red_w0[dpi] = band_px_w0;
                                    fo.deferred_red_bits[dpi].resize(band_px_w_len, 0);
                                }
                                let mask = &mut fo.deferred_red_bits[dpi];
                                let rel = g_base - band_px_w0;
                                if shift == 0 {
                                    if rem == 0 {
                                        mask[rel..rel + t_blocks]
                                            .copy_from_slice(&bits[..t_blocks]);
                                        for &w in &bits[..t_blocks] {
                                            sum += w.count_ones();
                                        }
                                    } else {
                                        if last_blk > 0 {
                                            mask[rel..rel + last_blk]
                                                .copy_from_slice(&bits[..last_blk]);
                                            for &w in &bits[..last_blk] {
                                                sum += w.count_ones();
                                            }
                                        }
                                        let w = bits[last_blk] & tail_mask;
                                        if w != 0 {
                                            sum += w.count_ones();
                                            mask[rel + last_blk] |= w;
                                        }
                                    }
                                } else {
                                    let rshift = 64 - shift;
                                    for (bi, &raw_w) in bits[..t_blocks].iter().enumerate() {
                                        let w = if bi == last_blk {
                                            raw_w & tail_mask
                                        } else {
                                            raw_w
                                        };
                                        if w != 0 {
                                            sum += w.count_ones();
                                            mask[rel + bi] |= w << shift;
                                            let hi = w >> rshift;
                                            if hi != 0 {
                                                mask[rel + bi + 1] |= hi;
                                            }
                                        }
                                    }
                                }
                                fo.deferred_red_popcount[dpi] += sum;
                            }
                            let mut dmask = plan_ref.deferred_red_mask;
                            while dmask != 0 {
                                let dri = dmask.trailing_zeros() as usize;
                                dmask &= dmask - 1;
                                red_done[dri] = true;
                            }

                            for (sp_idx, &(lo, hi)) in plan_ref.share_pairs.iter().enumerate() {
                                let p_lo = red_photos_ref[lo];
                                let p_hi = red_photos_ref[hi];
                                if !same_code {
                                    let (left_r, right_r) = job.reds.split_at_mut(hi);
                                    let All6RedSlice::RedShare8 {
                                        hot: h_lo,
                                        origins: o_lo,
                                        cold: c_lo,
                                        min_ratio: m_lo,
                                        unbroken: u_lo,
                                        block_max_ratio: bmr_lo,
                                        block_dark_mask: bdm_lo,
                                        block_uv_mask: bum_lo,
                                    } = &mut left_r[lo]
                                    else {
                                        unreachable!()
                                    };
                                    let All6RedSlice::RedShare8 {
                                        hot: h_hi,
                                        origins: o_hi,
                                        cold: c_hi,
                                        min_ratio: m_hi,
                                        unbroken: u_hi,
                                        block_max_ratio: bmr_hi,
                                        block_dark_mask: bdm_hi,
                                        block_uv_mask: bum_hi,
                                    } = &mut right_r[0]
                                    else {
                                        unreachable!()
                                    };
                                    let [rr_lo, rr_hi] = scratch
                                        .red_rise
                                        .get_disjoint_mut([lo, hi])
                                        .expect("distinct share_pair indices");
                                    let [rf_lo, rf_hi] = scratch
                                        .red_fall
                                        .get_disjoint_mut([lo, hi])
                                        .expect("distinct share_pair indices");
                                    let rr_lo = &mut rr_lo[..t_blocks];
                                    let rf_lo = &mut rf_lo[..t_blocks];
                                    let rr_hi = &mut rr_hi[..t_blocks];
                                    let rf_hi = &mut rf_hi[..t_blocks];
                                    if scratch.red_dirty[lo] {
                                        rr_lo.fill(0);
                                        rf_lo.fill(0);
                                        scratch.red_dirty[lo] = false;
                                    }
                                    if scratch.red_dirty[hi] {
                                        rr_hi.fill(0);
                                        rf_hi.fill(0);
                                        scratch.red_dirty[hi] = false;
                                    }
                                    let t_blk0 = t_px0 / 64;
                                    let t_blk1 = t_px1 / 64;
                                    let mut first_band = red::ShareBand {
                                        hot: &mut h_lo[t_px0..t_px1],
                                        origins: &mut o_lo[t_px0..t_px1],
                                        cold: &mut c_lo[t_px0..t_px1],
                                        min_ratio: &mut m_lo[t_px0..t_px1],
                                        block_max_ratio: bmr_lo
                                            .as_deref_mut()
                                            .map(|m| &mut m[t_blk0..t_blk1]),
                                        block_dark_mask: bdm_lo
                                            .as_deref_mut()
                                            .map(|m| &mut m[t_blk0..t_blk1]),
                                        block_uv_mask: bum_lo
                                            .as_deref_mut()
                                            .map(|m| &mut m[t_blk0..t_blk1]),
                                        table: tables_256[p_lo],
                                        flags: &[],
                                        prev_flags: &[],
                                        flags_bits: Some(now_reds[p_lo]),
                                        prev_flags_bits: Some(prev_reds[p_lo]),
                                        no_red_now: !any_red[p_lo],
                                        no_red_prev: !tile_red_ring[p_lo][prev_slot],
                                        photometer: photometers[p_lo],
                                        distance: red_distances_ref[lo],
                                        transitions: &mut [],
                                        rise: Some(rr_lo),
                                        fall: Some(rf_lo),
                                        restarts: u_lo.restarts_from(t_px0),
                                    };
                                    let mut second_band = red::ShareBand {
                                        hot: &mut h_hi[t_px0..t_px1],
                                        origins: &mut o_hi[t_px0..t_px1],
                                        cold: &mut c_hi[t_px0..t_px1],
                                        min_ratio: &mut m_hi[t_px0..t_px1],
                                        block_max_ratio: bmr_hi
                                            .as_deref_mut()
                                            .map(|m| &mut m[t_blk0..t_blk1]),
                                        block_dark_mask: bdm_hi
                                            .as_deref_mut()
                                            .map(|m| &mut m[t_blk0..t_blk1]),
                                        block_uv_mask: bum_hi
                                            .as_deref_mut()
                                            .map(|m| &mut m[t_blk0..t_blk1]),
                                        table: tables_256[p_hi],
                                        flags: &[],
                                        prev_flags: &[],
                                        flags_bits: Some(now_reds[p_hi]),
                                        prev_flags_bits: Some(prev_reds[p_hi]),
                                        no_red_now: !any_red[p_hi],
                                        no_red_prev: !tile_red_ring[p_hi][prev_slot],
                                        photometer: photometers[p_hi],
                                        distance: red_distances_ref[hi],
                                        transitions: &mut [],
                                        rise: Some(rr_hi),
                                        fall: Some(rf_hi),
                                        restarts: u_hi.restarts_from(t_px0),
                                    };
                                    let [ca, cb] = scratch
                                        .beyond_caches
                                        .get_disjoint_mut([p_lo, p_hi])
                                        .expect("distinct share_pair photometries");
                                    let sp_tbl = &share_pair_tables_ref[sp_idx];
                                    let (any_lo, any_hi) = red::share_pair_with_tables_soa(
                                        number,
                                        prev_r,
                                        prev_g,
                                        prev_b,
                                        now_r,
                                        now_g,
                                        now_b,
                                        Some(changed_mask),
                                        &mut first_band,
                                        &mut second_band,
                                        sp_tbl,
                                        ca,
                                        cb,
                                    );
                                    red_detected[lo] = red::Detected {
                                        any: any_lo,
                                        ..red::Detected::default()
                                    };
                                    red_detected[hi] = red::Detected {
                                        any: any_hi,
                                        ..red::Detected::default()
                                    };
                                    scratch.red_dirty[lo] |= any_lo;
                                    scratch.red_dirty[hi] |= any_hi;
                                }
                                red_done[lo] = true;
                                red_done[hi] = true;
                            }

                            if !same_code {
                                for &(ra, rb) in &plan_ref.sampled_fifth_pairs {
                                    if fp.red_froms[ra] != fp.red_froms[rb] {
                                        continue;
                                    }
                                    let pi = red_photos_ref[ra];
                                    let rfrom = fp.red_froms[ra];
                                    let use_older = number - rfrom >= 2;
                                    let earlier_any_red = tile_red_ring[pi][prev_slot]
                                        || (use_older && tile_red_ring[pi][older_slot]);
                                    if !any_red[pi] && !earlier_any_red {
                                        red_detected[ra] = red::Detected::default();
                                        red_detected[rb] = red::Detected::default();
                                    } else {
                                        let [rr_a, rr_b] = scratch
                                            .red_rise
                                            .get_disjoint_mut([ra, rb])
                                            .expect("distinct sampled_fifth_pair indices");
                                        let [rf_a, rf_b] = scratch
                                            .red_fall
                                            .get_disjoint_mut([ra, rb])
                                            .expect("distinct sampled_fifth_pair indices");
                                        let rr_a = &mut rr_a[..t_blocks];
                                        let rf_a = &mut rf_a[..t_blocks];
                                        let rr_b = &mut rr_b[..t_blocks];
                                        let rf_b = &mut rf_b[..t_blocks];
                                        if scratch.red_dirty[ra] {
                                            rr_a.fill(0);
                                            rf_a.fill(0);
                                            scratch.red_dirty[ra] = false;
                                        }
                                        if scratch.red_dirty[rb] {
                                            rr_b.fill(0);
                                            rf_b.fill(0);
                                            scratch.red_dirty[rb] = false;
                                        }
                                        let earlier_codes_arr: [(&[u8], &[u8], &[u8]); 2] = [
                                            (prev_r, prev_g, prev_b),
                                            (older_r, older_g, older_b),
                                        ];
                                        let earlier_reds_arr: [&[u64]; 2] =
                                            [prev_reds[pi], older_reds[pi]];
                                        let n_earlier = if use_older { 2 } else { 1 };
                                        let (da, db) = red::detect_pair_fifth_8_soa(
                                            now_r,
                                            now_g,
                                            now_b,
                                            now_reds[pi],
                                            &earlier_codes_arr[..n_earlier],
                                            &earlier_reds_arr[..n_earlier],
                                            Some(changed_mask),
                                            photometers[pi],
                                            red_distances_ref[ra],
                                            red_distances_ref[rb],
                                            &mut scratch.beyond_caches[pi],
                                            rr_a,
                                            rf_a,
                                            rr_b,
                                            rf_b,
                                        );
                                        red_detected[ra] = da;
                                        red_detected[rb] = db;
                                        scratch.red_dirty[ra] |= da.any;
                                        scratch.red_dirty[rb] |= db.any;
                                    }
                                    red_done[ra] = true;
                                    red_done[rb] = true;
                                }

                                for ri in 0..num_reds {
                                    if ri < 8
                                        && !sc_detached[ri]
                                        && let Some(peer_ri) = red_sc_stand_in_ref[ri]
                                    {
                                        let peer_p = red_photos_ref[peer_ri];
                                        if any_red[peer_p] || tile_red_ring[peer_p][prev_slot] {
                                            let [peer_slot, child_slot] = job
                                                .reds
                                                .get_disjoint_mut([peer_ri, ri])
                                                .expect("distinct red stages");
                                            if let (
                                                All6RedSlice::SingleChannel {
                                                    legs: p_legs,
                                                    active: p_act,
                                                },
                                                All6RedSlice::SingleChannel {
                                                    legs: c_legs,
                                                    active: c_act,
                                                },
                                            ) = (peer_slot, child_slot)
                                            {
                                                c_legs[t_px0..t_px1]
                                                    .copy_from_slice(&p_legs[t_px0..t_px1]);
                                                c_act[t_blk0..t_blk1]
                                                    .copy_from_slice(&p_act[t_blk0..t_blk1]);
                                            }
                                            sc_detached[ri] = true;
                                            band_sc_detached[ri] = true;
                                        }
                                    }
                                }

                                // Fused dual-photometry SingleChannel scan for detached pairs
                                // (e.g., BT.1886 + Ofcom): shares mask/RGB reads & channel decode
                                // whenever both stages are detached (including when `single_channel_stand_in`
                                // was never set because Frame 1 was black/greyscale).
                                if let Some(low) = sc_clamp_low {
                                    for &(ri_a, ri_b) in sc_pairs_ref {
                                        let det_a = ri_a >= 8
                                            || red_sc_stand_in_ref[ri_a].is_none()
                                            || sc_detached[ri_a];
                                        let det_b = ri_b >= 8
                                            || red_sc_stand_in_ref[ri_b].is_none()
                                            || sc_detached[ri_b];
                                        if !red_done[ri_a] && !red_done[ri_b] && det_a && det_b {
                                            let p_a = red_photos_ref[ri_a];
                                            let p_b = red_photos_ref[ri_b];
                                            let [slot_a, slot_b] = job
                                                .reds
                                                .get_disjoint_mut([ri_a, ri_b])
                                                .expect("distinct single-channel pair");
                                            if let (
                                                All6RedSlice::SingleChannel {
                                                    legs: legs_a,
                                                    active: act_a,
                                                },
                                                All6RedSlice::SingleChannel {
                                                    legs: legs_b,
                                                    active: act_b,
                                                },
                                            ) = (slot_a, slot_b)
                                            {
                                                let [rise_a, rise_b] = scratch
                                                    .red_rise
                                                    .get_disjoint_mut([ri_a, ri_b])
                                                    .expect("distinct single-channel rise");
                                                let [fall_a, fall_b] = scratch
                                                    .red_fall
                                                    .get_disjoint_mut([ri_a, ri_b])
                                                    .expect("distinct single-channel fall");
                                                let rise_a = &mut rise_a[..t_blocks];
                                                let fall_a = &mut fall_a[..t_blocks];
                                                let rise_b = &mut rise_b[..t_blocks];
                                                let fall_b = &mut fall_b[..t_blocks];
                                                if scratch.red_dirty[ri_a] {
                                                    rise_a.fill(0);
                                                    fall_a.fill(0);
                                                    scratch.red_dirty[ri_a] = false;
                                                }
                                                if scratch.red_dirty[ri_b] {
                                                    rise_b.fill(0);
                                                    fall_b.fill(0);
                                                    scratch.red_dirty[ri_b] = false;
                                                }
                                                let no_red_a = !any_red[p_a]
                                                    && !tile_red_ring[p_a][prev_slot];
                                                let no_red_b = !any_red[p_b]
                                                    && !tile_red_ring[p_b][prev_slot];
                                                let (any_a, any_b) =
                                                    red::detect_single_channel_pair_8_soa(
                                                        number,
                                                        &mut legs_a[t_px0..t_px1],
                                                        &mut act_a[t_blk0..t_blk1],
                                                        &mut legs_b[t_px0..t_px1],
                                                        &mut act_b[t_blk0..t_blk1],
                                                        prev_r,
                                                        prev_g,
                                                        prev_b,
                                                        now_r,
                                                        now_g,
                                                        now_b,
                                                        prev_reds[p_a],
                                                        now_reds[p_a],
                                                        prev_reds[p_b],
                                                        now_reds[p_b],
                                                        RedShares {
                                                            photometer: photometers[p_a],
                                                            test: RedTest::Own,
                                                        },
                                                        RedShares {
                                                            photometer: photometers[p_b],
                                                            test: RedTest::Own,
                                                        },
                                                        low,
                                                        &sc_luts_ref[p_a],
                                                        &sc_luts_ref[p_b],
                                                        sc_lut_covers[p_a][p_b],
                                                        no_red_a,
                                                        no_red_b,
                                                        red_distances_ref[ri_a],
                                                        red_distances_ref[ri_b],
                                                        &scratch.sc_single_masks[..t_blocks],
                                                        &scratch.sc_multi_masks[..t_blocks],
                                                        &scratch.sc_toward_masks[..t_blocks],
                                                        rise_a,
                                                        fall_a,
                                                        rise_b,
                                                        fall_b,
                                                    );
                                                red_detected[ri_a] = red::Detected {
                                                    any: any_a,
                                                    ..red::Detected::default()
                                                };
                                                red_detected[ri_b] = red::Detected {
                                                    any: any_b,
                                                    ..red::Detected::default()
                                                };
                                                scratch.red_dirty[ri_a] |= any_a;
                                                scratch.red_dirty[ri_b] |= any_b;
                                                red_done[ri_a] = true;
                                                red_done[ri_b] = true;
                                            }
                                        }
                                    }
                                }
                            }

                            for ri in 0..num_reds {
                                if red_done[ri] || same_code {
                                    continue;
                                }
                                let pi = red_photos_ref[ri];
                                let rr_slice = &mut scratch.red_rise[ri][..t_blocks];
                                let rf_slice = &mut scratch.red_fall[ri][..t_blocks];
                                let found = match &mut job.reds[ri] {
                                    All6RedSlice::Sampled => {
                                        let rfrom = fp.red_froms[ri];
                                        let use_older = number - rfrom >= 2;
                                        let earlier_any_red = tile_red_ring[pi][prev_slot]
                                            || (use_older && tile_red_ring[pi][older_slot]);
                                        if !any_red[pi] && !earlier_any_red {
                                            red::Detected::default()
                                        } else {
                                            if scratch.red_dirty[ri] {
                                                rr_slice.fill(0);
                                                rf_slice.fill(0);
                                                scratch.red_dirty[ri] = false;
                                            }
                                            let dist = red_distances_ref[ri];
                                            if dist.numerator == 1
                                                && dist.denominator == 5
                                                && dist.comparison
                                                    == crate::rule_set::Comparison::MoreThan
                                            {
                                                let earlier_codes_arr: [(&[u8], &[u8], &[u8]); 2] = [
                                                    (prev_r, prev_g, prev_b),
                                                    (older_r, older_g, older_b),
                                                ];
                                                let earlier_reds_arr: [&[u64]; 2] =
                                                    [prev_reds[pi], older_reds[pi]];
                                                let n_earlier = if use_older { 2 } else { 1 };
                                                red::detect_sampled_fifth_8_soa(
                                                    now_r,
                                                    now_g,
                                                    now_b,
                                                    now_reds[pi],
                                                    &earlier_codes_arr[..n_earlier],
                                                    &earlier_reds_arr[..n_earlier],
                                                    Some(changed_mask),
                                                    photometers[pi],
                                                    dist,
                                                    &mut scratch.beyond_caches[pi],
                                                    rr_slice,
                                                    rf_slice,
                                                )
                                            } else {
                                                let now_aos: Vec<[u8; 3]> = (0..t_len)
                                                    .map(|i| [now_r[i], now_g[i], now_b[i]])
                                                    .collect();
                                                let prev_aos: Vec<[u8; 3]> = (0..t_len)
                                                    .map(|i| [prev_r[i], prev_g[i], prev_b[i]])
                                                    .collect();
                                                let older_aos: Vec<[u8; 3]> = (0..t_len)
                                                    .map(|i| [older_r[i], older_g[i], older_b[i]])
                                                    .collect();
                                                let mut now_b = vec![false; t_len];
                                                let mut prev_b = vec![false; t_len];
                                                let mut older_b = vec![false; t_len];
                                                if any_red[pi] {
                                                    unpack_bits_into_bools(now_reds[pi], &mut now_b);
                                                }
                                                if tile_red_ring[pi][prev_slot] {
                                                    unpack_bits_into_bools(prev_reds[pi], &mut prev_b);
                                                }
                                                if use_older && tile_red_ring[pi][older_slot] {
                                                    unpack_bits_into_bools(older_reds[pi], &mut older_b);
                                                }
                                                let now_planes = RedPlanes {
                                                    saturated_red: &now_b,
                                                    code_values: &now_aos,
                                                };
                                                let earlier_arr = [
                                                    RedPlanes {
                                                        saturated_red: &prev_b,
                                                        code_values: &prev_aos,
                                                    },
                                                    RedPlanes {
                                                        saturated_red: &older_b,
                                                        code_values: &older_aos,
                                                    },
                                                ];
                                                let earlier = if use_older {
                                                    &earlier_arr[..2]
                                                } else {
                                                    &earlier_arr[..1]
                                                };
                                                let mut tmp_tr = vec![None; t_len];
                                                let d = red::detect(
                                                    now_planes,
                                                    earlier,
                                                    photometers[pi],
                                                    dist,
                                                    &mut tmp_tr,
                                                );
                                                if d.any {
                                                    pack_tr_into_bits(&tmp_tr, rr_slice, rf_slice);
                                                }
                                                d
                                            }
                                        }
                                    }
                                    All6RedSlice::Deferred => red::Detected::default(),
                                    All6RedSlice::SingleChannel { legs, active } => {
                                        if scratch.red_dirty[ri] {
                                            rr_slice.fill(0);
                                            rf_slice.fill(0);
                                            scratch.red_dirty[ri] = false;
                                        }
                                        let any = if ri < 8
                                            && red_sc_stand_in_ref[ri].is_some()
                                            && !sc_detached[ri]
                                        {
                                            false
                                        } else {
                                            let no_red_either =
                                                !any_red[pi] && !tile_red_ring[pi][prev_slot];
                                            if let Some(low) = sc_clamp_low {
                                                red::detect_single_channel_8_with_masks_soa(
                                                    number,
                                                    &mut legs[t_px0..t_px1],
                                                    &mut active[t_blk0..t_blk1],
                                                    prev_r,
                                                    prev_g,
                                                    prev_b,
                                                    now_r,
                                                    now_g,
                                                    now_b,
                                                    prev_reds[pi],
                                                    now_reds[pi],
                                                    RedShares {
                                                        photometer: photometers[pi],
                                                        test: RedTest::Own,
                                                    },
                                                    &classes_8[pi],
                                                    low,
                                                    max_gb_for_red[pi],
                                                    &sc_luts_ref[pi],
                                                    no_red_either,
                                                    red_distances_ref[ri],
                                                    &scratch.sc_single_masks[..t_blocks],
                                                    &scratch.sc_multi_masks[..t_blocks],
                                                    &scratch.sc_toward_masks[..t_blocks],
                                                    rr_slice,
                                                    rf_slice,
                                                )
                                            } else {
                                                let now_aos: Vec<[u8; 3]> = (0..t_len)
                                                    .map(|i| [now_r[i], now_g[i], now_b[i]])
                                                    .collect();
                                                let prev_aos: Vec<[u8; 3]> = (0..t_len)
                                                    .map(|i| [prev_r[i], prev_g[i], prev_b[i]])
                                                    .collect();
                                                let mut now_b = vec![false; t_len];
                                                let mut prev_b = vec![false; t_len];
                                                if any_red[pi] {
                                                    unpack_bits_into_bools(now_reds[pi], &mut now_b);
                                                }
                                                if tile_red_ring[pi][prev_slot] {
                                                    unpack_bits_into_bools(prev_reds[pi], &mut prev_b);
                                                }
                                                let mut tmp_tr = vec![None; t_len];
                                                let any = red::detect_single_channel(
                                                    number,
                                                    &mut legs[t_px0..t_px1],
                                                    &mut active[t_blk0..t_blk1],
                                                    RedPlanes {
                                                        saturated_red: &prev_b,
                                                        code_values: &prev_aos,
                                                    },
                                                    RedPlanes {
                                                        saturated_red: &now_b,
                                                        code_values: &now_aos,
                                                    },
                                                    RedShares {
                                                        photometer: photometers[pi],
                                                        test: RedTest::Own,
                                                    },
                                                    Some(&classes_8[pi]),
                                                    no_red_either,
                                                    red_distances_ref[ri],
                                                    Some(changed_mask),
                                                    &mut tmp_tr,
                                                );
                                                if any {
                                                    pack_tr_into_bits(&tmp_tr, rr_slice, rf_slice);
                                                }
                                                any
                                            }
                                        };
                                        red::Detected {
                                            any,
                                            ..red::Detected::default()
                                        }
                                    }
                                    All6RedSlice::RedShare8 {
                                        hot,
                                        origins,
                                        cold,
                                        min_ratio,
                                        unbroken,
                                        block_max_ratio,
                                        block_dark_mask,
                                        block_uv_mask,
                                    } => {
                                        if scratch.red_dirty[ri] {
                                            rr_slice.fill(0);
                                            rf_slice.fill(0);
                                            scratch.red_dirty[ri] = false;
                                        }
                                        let mut single_band = red::ShareBand {
                                            hot: &mut hot[t_px0..t_px1],
                                            origins: &mut origins[t_px0..t_px1],
                                            cold: &mut cold[t_px0..t_px1],
                                            min_ratio: &mut min_ratio[t_px0..t_px1],
                                            block_max_ratio: block_max_ratio
                                                .as_deref_mut()
                                                .map(|m| &mut m[t_blk0..t_blk1]),
                                            block_dark_mask: block_dark_mask
                                                .as_deref_mut()
                                                .map(|m| &mut m[t_blk0..t_blk1]),
                                            block_uv_mask: block_uv_mask
                                                .as_deref_mut()
                                                .map(|m| &mut m[t_blk0..t_blk1]),
                                            table: tables_256[pi],
                                            flags: &[],
                                            prev_flags: &[],
                                            flags_bits: Some(now_reds[pi]),
                                            prev_flags_bits: Some(prev_reds[pi]),
                                            no_red_now: !any_red[pi],
                                            no_red_prev: !tile_red_ring[pi][prev_slot],
                                            photometer: photometers[pi],
                                            distance: red_distances_ref[ri],
                                            transitions: &mut [],
                                            rise: Some(rr_slice),
                                            fall: Some(rf_slice),
                                            restarts: unbroken.restarts_from(t_px0),
                                        };
                                        let single_tables = share_single_tables_ref[ri]
                                            .as_ref()
                                            .expect("unpaired RedShare8 table");
                                        let any = red::share_single_with_tables_soa(
                                            number,
                                            prev_r,
                                            prev_g,
                                            prev_b,
                                            now_r,
                                            now_g,
                                            now_b,
                                            Some(changed_mask),
                                            &mut single_band,
                                            single_tables,
                                            &mut scratch.beyond_caches[pi],
                                        );
                                        red::Detected {
                                            any,
                                            ..red::Detected::default()
                                        }
                                    }
                                };
                                red_detected[ri] = found;
                                scratch.red_dirty[ri] |= found.any;
                            }

                            for ri in 0..num_reds {
                                let found = red_detected[ri];
                                fo.red_detected[ri].include(found);
                                let differences = match &mut job.reds[ri] {
                                    All6RedSlice::RedShare8 {
                                        hot,
                                        origins,
                                        cold,
                                        unbroken,
                                        ..
                                    } if !same_code && !unbroken.is_idle() => {
                                        let pi = red_photos_ref[ri];
                                        let [rises, falls] =
                                            [&scratch.red_rise[ri], &scratch.red_fall[ri]];
                                        let is_in = |bits: &[u64], place: usize| {
                                            (bits[place >> 6] >> (place & 63)) & 1 != 0
                                        };
                                        unbroken.advance(
                                            UnbrokenFrame {
                                                number,
                                                window_from: fp.window_from,
                                                shares: RedShares {
                                                    photometer: photometers[pi],
                                                    test: RedTest::Own,
                                                },
                                                distance: red_distances_ref[ri],
                                            },
                                            t_px0..t_px1,
                                            |i| {
                                                let i = i - t_px0;
                                                let code = |r: &[u8], g: &[u8], b: &[u8]| {
                                                    [r[i], g[i], b[i]].map(u16::from)
                                                };
                                                (
                                                    code(prev_r, prev_g, prev_b),
                                                    code(now_r, now_g, now_b),
                                                    any_red[pi] && is_in(now_reds[pi], i),
                                                )
                                            },
                                            |i| Broken::of_8(hot[i], origins[i], cold[i]),
                                            |i| {
                                                let i = i - t_px0;
                                                if !found.any {
                                                    None
                                                } else if is_in(rises, i) {
                                                    Some(Direction::Rising)
                                                } else {
                                                    is_in(falls, i).then_some(Direction::Falling)
                                                }
                                            },
                                        )
                                    }
                                    _ => &[],
                                };
                                if !differences.is_empty() {
                                    let ri_u8 = u8::try_from(ri).expect("ri fits u8");
                                    let events = events_of(&mut fo.sparse_red_cohorts, ri_u8);
                                    add_differences(events, first, differences);
                                    if red_for_tier[ri] {
                                        for of in differences {
                                            if let Some(change) = of.unbroken {
                                                let pixel = of.pixel as usize;
                                                let date = change.origin_frame;
                                                job.tier_red.record(pixel, date, len);
                                                record_red_cell(
                                                    &mut fo.tier_red_cells,
                                                    pixel,
                                                    date,
                                                    [width, rows, cell_side(width, height)],
                                                );
                                            }
                                        }
                                    }
                                }
                                if found.any {
                                    let rr_slice = &scratch.red_rise[ri][..t_blocks];
                                    let rf_slice = &scratch.red_fall[ri][..t_blocks];
                                    if plan_ref.red_needs_count[ri] {
                                        let mut rise_c = 0_usize;
                                        let mut fall_c = 0_usize;
                                        for (&rw, &fw) in rr_slice.iter().zip(rf_slice) {
                                            rise_c += rw.count_ones() as usize;
                                            fall_c += fw.count_ones() as usize;
                                        }
                                        fo.red_counts[ri][0] += rise_c;
                                        fo.red_counts[ri][1] += fall_c;
                                    }
                                    if links_moving_red[ri] {
                                        in_the_band(
                                            &mut fo.red_cells,
                                            ri,
                                            [width, rows, cell_side(width, height)],
                                        )
                                        .add_bits_nz(
                                            width,
                                            row_off..row_off + t_rows,
                                            rr_slice,
                                            rf_slice,
                                            None,
                                        );
                                    }
                                    if plan_ref.red_is_gradual[ri] {
                                        let ri_u8 = u8::try_from(ri).expect("ri fits u8");
                                        let events =
                                            events_of(&mut fo.sparse_red_cohorts, ri_u8);
                                        let first_event = events.len();
                                        let src_ri = if let Some(peer_ri) = red_sc_stand_in_ref[ri]
                                            && !sc_detached[ri]
                                        {
                                            peer_ri
                                        } else {
                                            ri
                                        };
                                        match &job.reds[src_ri] {
                                            All6RedSlice::SingleChannel { legs, .. } => {
                                                let legs_t = &legs[t_px0..t_px1];
                                                for (blk_i, (&rw, &fw)) in
                                                    rr_slice.iter().zip(rf_slice).enumerate()
                                                {
                                                    let mut w = rw | fw;
                                                    if w == 0 {
                                                        continue;
                                                    }
                                                    let base = blk_i * 64;
                                                    while w != 0 {
                                                        let off = w.trailing_zeros() as usize;
                                                        w &= w - 1;
                                                        let i = base + off;
                                                        let direction = if ((rw >> off) & 1) != 0 {
                                                            Direction::Rising
                                                        } else {
                                                            Direction::Falling
                                                        };
                                                        events.push(SparseRedEvent {
                                                            pixel: pixel_number(t_first + i),
                                                            direction,
                                                            origin_frame: legs_t[i].origin_frame(),
                                                            continuous_from: legs_t[i]
                                                                .continuous_from(),
                                                            part: CountedBy::Broken,
                                                        });
                                                    }
                                                }
                                            }
                                            All6RedSlice::RedShare8 { origins, cold, .. } => {
                                                let org_t = &origins[t_px0..t_px1];
                                                let cold_t = &cold[t_px0..t_px1];
                                                for (blk_i, (&rw, &fw)) in
                                                    rr_slice.iter().zip(rf_slice).enumerate()
                                                {
                                                    let mut w = rw | fw;
                                                    if w == 0 {
                                                        continue;
                                                    }
                                                    let base = blk_i * 64;
                                                    while w != 0 {
                                                        let off = w.trailing_zeros() as usize;
                                                        w &= w - 1;
                                                        let i = base + off;
                                                        let direction = if ((rw >> off) & 1) != 0 {
                                                            Direction::Rising
                                                        } else {
                                                            Direction::Falling
                                                        };
                                                        events.push(SparseRedEvent {
                                                            pixel: pixel_number(t_first + i),
                                                            direction,
                                                            origin_frame: org_t[i],
                                                            continuous_from: cold_t[i]
                                                                .continuous_from,
                                                            part: CountedBy::Broken,
                                                        });
                                                    }
                                                }
                                            }
                                            All6RedSlice::Sampled | All6RedSlice::Deferred => {}
                                        }
                                        if red_for_tier[ri] {
                                            for event in &events[first_event..] {
                                                let pixel = event.pixel() - first;
                                                job.tier_red.record(pixel, event.origin_frame, len);
                                                record_red_cell(
                                                    &mut fo.tier_red_cells,
                                                    pixel,
                                                    event.origin_frame,
                                                    [width, rows, cell_side(width, height)],
                                                );
                                            }
                                        }
                                        put_differences_last(events, first_event);
                                    } else if red_for_tier[ri] {
                                        for (block, (&rise, &fall)) in rr_slice.iter().zip(rf_slice).enumerate() {
                                            let mut changed = rise | fall;
                                            while changed != 0 {
                                                let pixel = t_px0 + block * 64 + changed.trailing_zeros() as usize;
                                                changed &= changed - 1;
                                                job.tier_red.record(pixel, number, len);
                                                record_red_cell(
                                                    &mut fo.tier_red_cells,
                                                    pixel,
                                                    number,
                                                    [width, rows, cell_side(width, height)],
                                                );
                                            }
                                        }
                                    }
                                    if plan_ref.red_needs_sparse_dirs[ri] {
                                        let ri_u8 = u8::try_from(ri).expect("ri fits u8");
                                        let dst = if let Some((_, evs)) = fo
                                            .sparse_red_dirs
                                            .iter_mut()
                                            .find(|(k_id, _)| *k_id == ri_u8)
                                        {
                                            evs
                                        } else {
                                            fo.sparse_red_dirs.push((ri_u8, Vec::new()));
                                            &mut fo.sparse_red_dirs.last_mut().expect("pushed").1
                                        };
                                        for (blk_i, (&rw, &fw)) in
                                            rr_slice.iter().zip(rf_slice).enumerate()
                                        {
                                            let mut w = rw | fw;
                                            if w == 0 {
                                                continue;
                                            }
                                            let base = blk_i * 64;
                                            while w != 0 {
                                                let off = w.trailing_zeros() as usize;
                                                w &= w - 1;
                                                let i = base + off;
                                                let direction = if ((rw >> off) & 1) != 0 {
                                                    Direction::Rising
                                                } else {
                                                    Direction::Falling
                                                };
                                                dst.push((t_first + i, direction));
                                            }
                                        }
                                    }
                                }
                            }

                            // 5. All 7 luminance detections on this 2-row tile (compact 2-bit `(rise, fall)`).
                            let mut det_any = [false; 7];
                            let mut det_gradual = [false; 7];
                            let mut det_counts = [[0_usize; 2]; 7];
                            let mut det_nz_blocks = [0_u64; 7];
                            let mut tall_diff_tile = false;

                            let now_lum_q_0: &[i16] = &job.lum_q_outs[0][f][t_px0..t_px1];
                            let now_lum_q_1: &[i16] = &job.lum_q_outs[1][f][t_px0..t_px1];
                            let tile_or_band_0: &[(u32, u32)] = if tile_blk_valid {
                                &scratch.tile_blocks[0][..bcols]
                            } else {
                                block_row_0
                            };
                            let tile_or_band_1: &[(u32, u32)] = if tile_blk_valid {
                                &scratch.tile_blocks[1][..bcols]
                            } else {
                                block_row_1
                            };
                            let (
                                turns_now,
                                turns_now_q,
                                turns_prev,
                                turns_older,
                                turns_same,
                                turns_blocks,
                            ) = if plan_ref.photo_turns == 0 {
                                (
                                    now_lum_0 as &[u32],
                                    now_lum_q_0,
                                    prev_lum_0,
                                    older_lum_0,
                                    same_lum[0],
                                    tile_or_band_0,
                                )
                            } else {
                                (
                                    now_lum_1 as &[u32],
                                    now_lum_q_1,
                                    prev_lum_1,
                                    older_lum_1,
                                    same_lum[1],
                                    tile_or_band_1,
                                )
                            };
                            let (
                                plain_now,
                                plain_now_q,
                                plain_prev,
                                plain_older,
                                plain_same,
                                plain_blocks,
                            ) = if plan_ref.photo_plain == 0 {
                                (
                                    now_lum_0 as &[u32],
                                    now_lum_q_0,
                                    prev_lum_0,
                                    older_lum_0,
                                    same_lum[0],
                                    tile_or_band_0,
                                )
                            } else {
                                (
                                    now_lum_1 as &[u32],
                                    now_lum_q_1,
                                    prev_lum_1,
                                    older_lum_1,
                                    same_lum[1],
                                    tile_or_band_1,
                                )
                            };
                            let turns_below_cutoff =
                                crate::photometry::all_ranges_below(turns_blocks, LUM_CUTOFF_160);
                            let plain_below_cutoff =
                                crate::photometry::all_ranges_below(plain_blocks, LUM_CUTOFF_160);

                            // 5a. BT.1886 group (block-structured `detect_turns_and_joint_bits`).
                            let mut inline_scene_done = [false; 4];
                            if !turns_same {
                                let joint_older_opt =
                                    (number - fp.joint_from >= 2).then_some(turns_older);
                                let [r_tcut, r_tall, r_trace, r_jcut, r_jall] = scratch
                                    .tr_rise
                                    .get_disjoint_mut([d_tcut, d_tall, d_trace, d_jcut, d_jall])
                                    .expect("5 distinct BT.1886 rise bitsets");
                                let [f_tcut, f_tall, f_trace, f_jcut, f_jall] = scratch
                                    .tr_fall
                                    .get_disjoint_mut([d_tcut, d_tall, d_trace, d_jcut, d_jall])
                                    .expect("5 distinct BT.1886 fall bitsets");
                                let joint_scene_strength =
                                    joint_scene_idx.map(|idx| scene_metas_ref[idx].strength);
                                if scratch.det_dirty[d_jall] {
                                    r_jall[..t_blocks].fill(0);
                                    f_jall[..t_blocks].fill(0);
                                }
                                if scratch.det_dirty[d_jcut] {
                                    r_jcut[..t_blocks].fill(0);
                                    f_jcut[..t_blocks].fill(0);
                                }
                                if scratch.det_dirty[d_trace] {
                                    r_trace[..t_blocks].fill(0);
                                    f_trace[..t_blocks].fill(0);
                                }
                                if scratch.strong_turns_dirty && turns_strong_limit.is_some() {
                                    scratch.strong_turns_all[..t_blocks].fill(0);
                                    scratch.strong_turns_dirty = false;
                                }
                                if scratch.strong_joint_dirty && joint_scene_strength.is_some() {
                                    scratch.strong_joint_all[..t_blocks].fill(0);
                                    scratch.strong_joint_dirty = false;
                                }
                                if let Some(idx) = joint_scene_idx {
                                    inline_scene_done[idx] = true;
                                }
                                if let Some(idx) = turns_scene_idx {
                                    inline_scene_done[idx] = true;
                                }
                                let scene_needs_org_tall = scene_metas_ref
                                    .iter()
                                    .enumerate()
                                    .any(|(idx, sm)| {
                                        sm.det_idx == d_tall
                                            && !(idx < inline_scene_done.len()
                                                && inline_scene_done[idx])
                                    });
                                let scene_needs_org_jall = scene_metas_ref
                                    .iter()
                                    .enumerate()
                                    .any(|(idx, sm)| {
                                        sm.det_idx == d_jall
                                            && !(idx < inline_scene_done.len()
                                                && inline_scene_done[idx])
                                    });
                                let tier_needs_org_tall =
                                    tier_metas_ref.iter().enumerate().any(|(ft_idx, tm)| {
                                        tm.det_idx == d_tall
                                            && !(matches!(
                                                job.tiers[ft_idx],
                                                All6TierBand::BitSliced(..)
                                            ) && turns_strong_limit == Some(tm.limit))
                                    });
                                let need_org_tall = scene_needs_org_tall || tier_needs_org_tall;
                                let need_org_jall = scene_needs_org_jall
                                    || tier_metas_ref.iter().any(|tm| tm.det_idx == d_jall);
                                let skip_strong_org_tall = !scene_needs_org_tall
                                    && turns_strong_limit.is_some()
                                    && tier_metas_ref
                                        .iter()
                                        .filter(|tm| tm.det_idx == d_tall)
                                        .all(|tm| turns_strong_limit == Some(tm.limit));
                                let skip_strong_org_jall = !scene_needs_org_jall
                                    && joint_scene_strength.is_some()
                                    && tier_metas_ref
                                        .iter()
                                        .filter(|tm| tm.det_idx == d_jall)
                                        .all(|tm| joint_scene_strength == Some(tm.limit));
                                let buffers = [
                                    TurningBandBits {
                                        extrema: job.ext_turns_cut.sub(t_px0, t_px1),
                                        rise: &mut r_tcut[..t_blocks],
                                        fall: &mut f_tcut[..t_blocks],
                                        origins: None,
                                    },
                                    TurningBandBits {
                                        extrema: job.ext_turns_all.sub(t_px0, t_px1),
                                        rise: &mut r_tall[..t_blocks],
                                        fall: &mut f_tall[..t_blocks],
                                        origins: need_org_tall
                                            .then(|| &mut scratch.org_turns_all[..t_len]),
                                    },
                                ];
                                let res = detect_turns_and_joint_bits(
                                    buffers,
                                    &mut job.split[t_blk0..t_blk1],
                                    init_turns && f == 0,
                                    turns_prev,
                                    turns_now,
                                    Some(turns_now_q),
                                    joint_older_opt,
                                    light_changed_mask,
                                    Some(&mut scratch.tr_lgrad[..t_blocks]),
                                    &mut r_jall[..t_blocks],
                                    &mut f_jall[..t_blocks],
                                    need_org_jall.then(|| &mut scratch.org_joint_all[..t_len]),
                                    &mut r_jcut[..t_blocks],
                                    &mut f_jcut[..t_blocks],
                                    &mut r_trace[..t_blocks],
                                    &mut f_trace[..t_blocks],
                                    det_measures_origins[d_trace]
                                        .then(|| &mut scratch.org_joint_trace[..t_len]),
                                    turns_strong_limit,
                                    turns_strong_limit
                                        .map(|_| &mut scratch.strong_turns_all[..t_blocks]),
                                    joint_scene_strength,
                                    joint_scene_strength
                                        .map(|_| &mut scratch.strong_joint_all[..t_blocks]),
                                    [skip_strong_org_tall, skip_strong_org_jall],
                                    turns_below_cutoff,
                                );
                                det_any[d_tcut] = res.found_tcut.0;
                                det_gradual[d_tcut] = res.found_tcut.1;
                                det_counts[d_tcut] = res.tcut_counts;
                                det_any[d_tall] = res.found_tall.0;
                                det_gradual[d_tall] = res.found_tall.1;
                                tall_diff_tile = res.tall_differs_from_tcut;
                                det_any[d_jall] = res.any_jall;
                                det_any[d_jcut] = res.any_jcut;
                                det_any[d_trace] = res.any_trace;
                                det_counts[d_trace] = res.trace_counts;
                                scratch.det_dirty[d_jall] = res.any_jall;
                                scratch.det_dirty[d_jcut] = res.any_jcut;
                                scratch.det_dirty[d_trace] = res.any_trace;
                                scratch.strong_turns_dirty = res.any_strong_turns;
                                scratch.strong_joint_dirty = res.any_strong_joint;
                                if let Some(t_idx) = turns_scene_idx {
                                    fo.scene_counts[t_idx].0 += res.turns_scene[0];
                                    fo.scene_counts[t_idx].1 += res.turns_scene[1];
                                }
                                if count_slow_inversions && res.any_strong_turns {
                                    let strong = &scratch.strong_turns_all[..t_blocks];
                                    let strong = strong.iter().enumerate();
                                    for (block, &strong) in strong.filter(|(_, strong)| **strong != 0)
                                    {
                                        fo.strong_turns.push(StrongBlock {
                                            block: u32::try_from(t_blk0 + block)
                                                .expect("blocks fit u32"),
                                            rising: strong & r_tall[block],
                                            falling: strong & f_tall[block],
                                        });
                                    }
                                    fo.strong_turn_pixels +=
                                        res.turns_scene[0] + res.turns_scene[1];
                                }
                                if let Some(s_idx) = joint_scene_idx {
                                    fo.scene_counts[s_idx].0 += res.joint_scene[0];
                                    fo.scene_counts[s_idx].1 += res.joint_scene[1];
                                }
                            } else if init_turns && f == 0 {
                                compare_turns(
                                    &job.ext_turns_cut.sub(t_px0, t_px1),
                                    &job.ext_turns_all.sub(t_px0, t_px1),
                                    &mut job.split[t_blk0..t_blk1],
                                );
                            }

                            for (s_idx, smeta) in scene_metas_ref.iter().enumerate() {
                                if s_idx < inline_scene_done.len() && inline_scene_done[s_idx] {
                                    continue;
                                }
                                if det_any[smeta.det_idx] {
                                    let org_slice = if smeta.det_idx == d_tall {
                                        &scratch.org_turns_all[..t_len]
                                    } else if smeta.det_idx == d_jall {
                                        &scratch.org_joint_all[..t_len]
                                    } else {
                                        &scratch.org_joint_trace[..t_len]
                                    };
                                    let lum_slice: &[u32] = if smeta.photometry_idx == 0 {
                                        now_lum_0
                                    } else {
                                        now_lum_1
                                    };
                                    let (r, fl) = SceneChanges::count_band_bits(
                                        smeta.strength,
                                        &scratch.tr_rise[smeta.det_idx][..t_blocks],
                                        &scratch.tr_fall[smeta.det_idx][..t_blocks],
                                        org_slice,
                                        lum_slice,
                                    );
                                    fo.scene_counts[s_idx].0 += r;
                                    fo.scene_counts[s_idx].1 += fl;
                                }
                            }

                            // 5b. Ofcom group (`detect_short_turns_bits`: older, before, now!).
                            if !plain_same {
                                let use_plain_older = number - fp.plain_from >= 2;
                                let plain_older_eff = if use_plain_older {
                                    plain_older
                                } else {
                                    plain_prev
                                };
                                let [r_long, r_short] = scratch
                                    .tr_rise
                                    .get_disjoint_mut([d_plong, d_pshort])
                                    .expect("2 distinct Ofcom rise bitsets");
                                let [f_long, f_short] = scratch
                                    .tr_fall
                                    .get_disjoint_mut([d_plong, d_pshort])
                                    .expect("2 distinct Ofcom fall bitsets");
                                let (al, gl, ashort) = detect_short_turns_bits(
                                    job.ext_plain_long.sub(t_px0, t_px1),
                                    [&mut r_long[..t_blocks], &mut r_short[..t_blocks]],
                                    [&mut f_long[..t_blocks], &mut f_short[..t_blocks]],
                                    plain_older_eff,
                                    plain_prev,
                                    plain_now,
                                    Some(plain_now_q),
                                    Some(light_changed_mask),
                                    plain_below_cutoff,
                                    !fo.det_gradual[d_plong],
                                );
                                det_any[d_plong] = al;
                                det_gradual[d_plong] = gl;
                                det_any[d_pshort] = ashort;
                            }

                            let has_nz64 = t_blocks <= 64;
                            if has_nz64 {
                                for di in 0..7 {
                                    if det_any[di] {
                                        det_nz_blocks[di] = marked_blocks(
                                            &scratch.tr_rise[di][..t_blocks],
                                            &scratch.tr_fall[di][..t_blocks],
                                        );
                                    }
                                }
                            }

                            for di in 0..7 {
                                fo.det_any[di] |= det_any[di];
                                fo.det_gradual[di] |= det_gradual[di];
                                fo.det_counts[di][0] += det_counts[di][0];
                                fo.det_counts[di][1] += det_counts[di][1];
                            }

                            // Track moving-count band cells only for detections not already held
                            // in `packed_wcag` (`d_tcut`) or `packed_trace` (`d_trace`), and lazily
                            // split `d_tall`/`d_jcut`/`d_jall` only when they diverge above 160 cd/m2.
                            let moving_cell_side = cell_side(width, height);
                            if links_moving[d_tall] {
                                if tall_diff_tile && !fo.tall_differs_from_tcut {
                                    fo.tall_differs_from_tcut = true;
                                    if row_off > 0
                                        && let Some((rw, fw)) = fo.packed_wcag.as_mut()
                                    {
                                        let before_tile = row_off * words_per_row;
                                        fo.written_wcag.clear_until([rw, fw], before_tile);
                                        fo.cells[d_tall]
                                            .get_or_insert_with(|| {
                                                BandCells::empty(width, rows, moving_cell_side)
                                            })
                                            .add_bits_strided(
                                                width,
                                                0..row_off,
                                                words_per_row,
                                                rw,
                                                fw,
                                            );
                                    }
                                }
                                if fo.tall_differs_from_tcut && det_any[d_tall] {
                                    fo.cells[d_tall]
                                        .get_or_insert_with(|| {
                                            BandCells::empty(width, rows, moving_cell_side)
                                        })
                                        .add_bits_nz(
                                            width,
                                            row_off..row_off + t_rows,
                                            &scratch.tr_rise[d_tall][..t_blocks],
                                            &scratch.tr_fall[d_tall][..t_blocks],
                                            has_nz64.then_some(det_nz_blocks[d_tall]),
                                        );
                                }
                            }
                            let joint_diff_tile = !turns_same
                                && !turns_below_cutoff
                                && (det_any[d_jall] || det_any[d_jcut] || det_any[d_trace]);
                            if links_moving[d_jall] || links_moving[d_jcut] {
                                if joint_diff_tile && !fo.joint_differs_from_trace {
                                    fo.joint_differs_from_trace = true;
                                    if row_off > 0
                                        && let Some((rt, ft)) = fo.packed_trace.as_mut()
                                    {
                                        let before_tile = row_off * words_per_row;
                                        fo.written_trace.clear_until([rt, ft], before_tile);
                                        for di in [d_jcut, d_jall] {
                                            if links_moving[di] {
                                                fo.cells[di]
                                                    .get_or_insert_with(|| {
                                                        BandCells::empty(
                                                            width,
                                                            rows,
                                                            moving_cell_side,
                                                        )
                                                    })
                                                    .add_bits_strided(
                                                        width,
                                                        0..row_off,
                                                        words_per_row,
                                                        rt,
                                                        ft,
                                                    );
                                            }
                                        }
                                    }
                                }
                                if fo.joint_differs_from_trace {
                                    for di in [d_jcut, d_jall] {
                                        if links_moving[di] && det_any[di] {
                                            fo.cells[di]
                                                .get_or_insert_with(|| {
                                                    BandCells::empty(width, rows, moving_cell_side)
                                                })
                                                .add_bits_nz(
                                                    width,
                                                    row_off..row_off + t_rows,
                                                    &scratch.tr_rise[di][..t_blocks],
                                                    &scratch.tr_fall[di][..t_blocks],
                                                    has_nz64.then_some(det_nz_blocks[di]),
                                                );
                                        }
                                    }
                                }
                            }
                            for di in [d_plong, d_pshort] {
                                if links_moving[di] && det_any[di] {
                                    fo.cells[di]
                                        .get_or_insert_with(|| {
                                            BandCells::empty(width, rows, moving_cell_side)
                                        })
                                        .add_bits_nz(
                                            width,
                                            row_off..row_off + t_rows,
                                            &scratch.tr_rise[di][..t_blocks],
                                            &scratch.tr_fall[di][..t_blocks],
                                            has_nz64.then_some(det_nz_blocks[di]),
                                        );
                                }
                            }

                            // Copy compact 2-bit bitsets for WCAG (`d_tcut`) & Trace (`d_trace`).
                            let band_words = rows * words_per_row;
                            let tile_words =
                                row_off * words_per_row..(row_off + t_rows) * words_per_row;
                            if det_any[d_tcut] {
                                let (rise, fall) = fo.packed_wcag.get_or_insert_with(|| {
                                    [(); 2].map(|()| take_used_u64(job.packed_pool, band_words)).into()
                                });
                                let [r_dst, f_dst] =
                                    fo.written_wcag.words_of([rise, fall], tile_words.clone());
                                copy_tile_bits_into(
                                    &scratch.tr_rise[d_tcut][..t_blocks],
                                    &scratch.tr_fall[d_tcut][..t_blocks],
                                    width,
                                    t_rows,
                                    words_per_row,
                                    r_dst,
                                    f_dst,
                                );
                                if det_gradual[d_tcut] {
                                    let gradual = fo
                                        .gradual_wcag
                                        .get_or_insert_with(|| take_used_u64(job.packed_pool, band_words));
                                    let [g_dst] =
                                        fo.written_gradual.words_of([gradual], tile_words.clone());
                                    copy_tile_mask_into(
                                        &scratch.tr_lgrad[..t_blocks],
                                        width,
                                        t_rows,
                                        words_per_row,
                                        g_dst,
                                    );
                                }
                            }
                            if det_any[d_trace] {
                                let (rise, fall) = fo.packed_trace.get_or_insert_with(|| {
                                    [(); 2].map(|()| take_used_u64(job.packed_pool, band_words)).into()
                                });
                                let [r_dst, f_dst] =
                                    fo.written_trace.words_of([rise, fall], tile_words);
                                copy_tile_bits_into(
                                    &scratch.tr_rise[d_trace][..t_blocks],
                                    &scratch.tr_fall[d_trace][..t_blocks],
                                    width,
                                    t_rows,
                                    words_per_row,
                                    r_dst,
                                    f_dst,
                                );
                            }

                            // 6. Phase-1 twin-grouped `AdmitAll` counters on this 2-row tile (L2-resident!).
                            let rec_plan =
                                BandRecordPlan::for_packed(number, fp.window_from, fp.hist_span);
                            // The tiles before this one in the band have changed the same counts.
                            let before_tile: [i32; 12] = core::array::from_fn(|bpos| {
                                let recorded = fo.count_recorded[bpos].as_ref();
                                recorded.map_or(0, |rec| rec.change_at(plan_ref.fail_place[bpos]))
                            });
                            let mut tier_ns_pn_valid = [false; 2];
                            let same_lum_pair = |a: usize, b: usize| -> bool {
                                if a == b {
                                    return true;
                                }
                                turns_below_cutoff
                                    && ((a == d_jcut && b == d_jall)
                                        || (a == d_jall && b == d_jcut))
                            };

                            for &(bpos, children, n_children) in &plan_ref.twin_groups {
                                if n_children == 0 {
                                    match batch_count_dets_ref[bpos] {
                                        Detection::Luminance(di) => {
                                            let tc = tile_counts[bpos]
                                                .as_mut()
                                                .expect("tile count");
                                            if det_any[di] {
                                                tc.record_bits_into_nz(
                                                    &scratch.tr_rise[di][..t_blocks],
                                                    &scratch.tr_fall[di][..t_blocks],
                                                    has_nz64.then_some(det_nz_blocks[di]),
                                                    rec_plan,
                                                    &mut fo.count_recorded[bpos],
                                                    &mut scratch.dep_scratch,
                                                );
                                            } else if tc.is_bitsliced()
                                                && !tc.try_skip_empty_tile_bs(rec_plan)
                                            {
                                                tc.expire_tile_bs(
                                                    rec_plan,
                                                    &mut fo.count_recorded[bpos],
                                                );
                                            }
                                        }
                                        Detection::Red(ri) => {
                                            let tc = tile_counts[bpos]
                                                .as_mut()
                                                .expect("tile count");
                                            if red_detected[ri].any {
                                                tc.record_bits_into(
                                                    &scratch.red_rise[ri][..t_blocks],
                                                    &scratch.red_fall[ri][..t_blocks],
                                                    rec_plan,
                                                    &mut fo.count_recorded[bpos],
                                                    &mut scratch.dep_scratch,
                                                );
                                            } else if tc.is_bitsliced()
                                                && !tc.try_skip_empty_tile_bs(rec_plan)
                                            {
                                                tc.expire_tile_bs(
                                                    rec_plan,
                                                    &mut fo.count_recorded[bpos],
                                                );
                                            }
                                        }
                                    }
                                } else {
                                    match batch_count_dets_ref[bpos] {
                                        Detection::Luminance(p_di) => {
                                            let parent_any = det_any[p_di];
                                            if !parent_any
                                                && children[..n_children].iter().all(|&c_idx| {
                                                    let Detection::Luminance(c_di) =
                                                        batch_count_dets_ref[c_idx]
                                                    else {
                                                        unreachable!()
                                                    };
                                                    !det_any[c_di]
                                                })
                                            {
                                                let p_ref = tile_counts[bpos]
                                                    .as_ref()
                                                    .expect("parent ring");
                                                if !p_ref.is_bitsliced() {
                                                    continue;
                                                }
                                                if p_ref.can_skip_empty_tile_bs(rec_plan)
                                                    && children[..n_children].iter().all(|&c_idx| {
                                                        tile_counts[c_idx]
                                                            .as_ref()
                                                            .expect("child ring")
                                                            .can_skip_empty_tile_bs(rec_plan)
                                                    })
                                                {
                                                    tile_counts[bpos]
                                                        .as_mut()
                                                        .expect("parent ring")
                                                        .advance_empty_tile_bs(rec_plan);
                                                    for &c_idx in &children[..n_children] {
                                                        tile_counts[c_idx]
                                                            .as_mut()
                                                            .expect("child ring")
                                                            .advance_empty_tile_bs(rec_plan);
                                                    }
                                                    continue;
                                                }
                                            }
                                            let parent_rise = &scratch.tr_rise[p_di][..t_blocks];
                                            let parent_fall = &scratch.tr_fall[p_di][..t_blocks];
                                            let parent_nz = has_nz64.then_some(det_nz_blocks[p_di]);
                                            let (left_c, right_c) =
                                                tile_counts.split_at_mut(bpos + 1);
                                            let parent_ring =
                                                left_c[bpos].as_mut().expect("parent ring");
                                            let mut twin_opt: [Option<TwinBandBits<'_, '_, '_>>; 4] =
                                                [None, None, None, None];
                                            let mut rem_c = right_c;
                                            let mut rem_d = &mut job.twin_detached[bpos + 1..];
                                            let mut base = bpos + 1;
                                            for (ti, &child_idx) in
                                                children[..n_children].iter().enumerate()
                                            {
                                                let rel = child_idx - base;
                                                let (_, tail_c) = rem_c.split_at_mut(rel);
                                                let (ring_opt, rest_c) =
                                                    tail_c.split_first_mut().expect("child ring");
                                                let ring = ring_opt.as_mut().expect("child ring");
                                                rem_c = rest_c;
                                                let (_, tail_d) = rem_d.split_at_mut(rel);
                                                let (head_d, rest_d) = tail_d
                                                    .split_first_mut()
                                                    .expect("child detached");
                                                let detached =
                                                    head_d.as_deref_mut().expect("detached slice");
                                                rem_d = rest_d;
                                                base = child_idx + 1;
                                                let Detection::Luminance(c_di) =
                                                    batch_count_dets_ref[child_idx]
                                                else {
                                                    unreachable!(
                                                        "luminance twin child must be luminance"
                                                    );
                                                };
                                                twin_opt[ti] = Some(TwinBandBits {
                                                    ring,
                                                    rise: &scratch.tr_rise[c_di][..t_blocks],
                                                    fall: &scratch.tr_fall[c_di][..t_blocks],
                                                    any: det_any[c_di],
                                                    nz_blocks: has_nz64
                                                        .then_some(det_nz_blocks[c_di]),
                                                    known_same_inputs: same_lum_pair(p_di, c_di),
                                                    detached,
                                                });
                                            }
                                            match n_children {
                                                1 => {
                                                    let mut tb = twin_opt[0].take().unwrap();
                                                    let child_bpos = children[0];
                                                    let tier_slot = if t_blocks <= 64 {
                                                        tier_metas_ref
                                                            .iter()
                                                            .take(2)
                                                            .position(|tm| tm.batch_count_pos == child_bpos)
                                                    } else {
                                                        None
                                                    };
                                                    // The tier notes the start of every run that
                                                    // starts weak, also in tiles without a strong
                                                    // change.
                                                    let out_ns_pn = tier_slot
                                                        .filter(|&ts| {
                                                            det_any[tier_metas_ref[ts].det_idx]
                                                        })
                                                        .map(|ts| {
                                                            (
                                                                &mut scratch.tier_ns_buf.0[ts]
                                                                    [..t_blocks],
                                                                &mut scratch.tier_pn_buf.0[ts]
                                                                    [..t_blocks],
                                                            )
                                                        });
                                                    let populated = parent_ring
                                                        .record_twin_pair_bits_into_with_ns_pn(
                                                            parent_rise,
                                                            parent_fall,
                                                            parent_any,
                                                            parent_nz,
                                                            t_blk0,
                                                            &mut tb,
                                                            rec_plan,
                                                            &mut fo.count_recorded,
                                                            bpos,
                                                            child_bpos,
                                                            &mut scratch.dep_scratch,
                                                            out_ns_pn,
                                                        );
                                                    if let Some(ts) = tier_slot {
                                                        tier_ns_pn_valid[ts] = populated;
                                                    }
                                                }
                                                2 => {
                                                    let mut tb = [
                                                        twin_opt[0].take().unwrap(),
                                                        twin_opt[1].take().unwrap(),
                                                    ];
                                                    parent_ring.record_twin_group_bits_into_nz(
                                                        parent_rise,
                                                        parent_fall,
                                                        parent_any,
                                                        parent_nz,
                                                        t_blk0,
                                                        &mut tb,
                                                        rec_plan,
                                                        &mut fo.count_recorded,
                                                        bpos,
                                                        &children[..2],
                                                        &mut scratch.dep_scratch,
                                                    );
                                                }
                                                3 => {
                                                    let mut tb = [
                                                        twin_opt[0].take().unwrap(),
                                                        twin_opt[1].take().unwrap(),
                                                        twin_opt[2].take().unwrap(),
                                                    ];
                                                    parent_ring.record_twin_group_bits_into_nz(
                                                        parent_rise,
                                                        parent_fall,
                                                        parent_any,
                                                        parent_nz,
                                                        t_blk0,
                                                        &mut tb,
                                                        rec_plan,
                                                        &mut fo.count_recorded,
                                                        bpos,
                                                        &children[..3],
                                                        &mut scratch.dep_scratch,
                                                    );
                                                }
                                                4 => {
                                                    let mut tb = [
                                                        twin_opt[0].take().unwrap(),
                                                        twin_opt[1].take().unwrap(),
                                                        twin_opt[2].take().unwrap(),
                                                        twin_opt[3].take().unwrap(),
                                                    ];
                                                    parent_ring.record_twin_group_bits_into_nz(
                                                        parent_rise,
                                                        parent_fall,
                                                        parent_any,
                                                        parent_nz,
                                                        t_blk0,
                                                        &mut tb,
                                                        rec_plan,
                                                        &mut fo.count_recorded,
                                                        bpos,
                                                        &children[..4],
                                                        &mut scratch.dep_scratch,
                                                    );
                                                }
                                                _ => unreachable!("twin group <= 4 children"),
                                            }
                                        }
                                        Detection::Red(p_ri) => {
                                            let parent_any = red_detected[p_ri].any;
                                            if !parent_any
                                                && children[..n_children].iter().all(|&c_idx| {
                                                    let Detection::Red(c_ri) =
                                                        batch_count_dets_ref[c_idx]
                                                    else {
                                                        unreachable!()
                                                    };
                                                    !red_detected[c_ri].any
                                                })
                                            {
                                                let p_ref = tile_counts[bpos]
                                                    .as_ref()
                                                    .expect("parent ring");
                                                if !p_ref.is_bitsliced() {
                                                    continue;
                                                }
                                                if p_ref.can_skip_empty_tile_bs(rec_plan)
                                                    && children[..n_children].iter().all(|&c_idx| {
                                                        tile_counts[c_idx]
                                                            .as_ref()
                                                            .expect("child ring")
                                                            .can_skip_empty_tile_bs(rec_plan)
                                                    })
                                                {
                                                    tile_counts[bpos]
                                                        .as_mut()
                                                        .expect("parent ring")
                                                        .advance_empty_tile_bs(rec_plan);
                                                    for &c_idx in &children[..n_children] {
                                                        tile_counts[c_idx]
                                                            .as_mut()
                                                            .expect("child ring")
                                                            .advance_empty_tile_bs(rec_plan);
                                                    }
                                                    continue;
                                                }
                                            }
                                            let parent_rise = &scratch.red_rise[p_ri][..t_blocks];
                                            let parent_fall = &scratch.red_fall[p_ri][..t_blocks];
                                            let (left_c, right_c) =
                                                tile_counts.split_at_mut(bpos + 1);
                                            let parent_ring =
                                                left_c[bpos].as_mut().expect("parent ring");
                                            let mut twin_opt: [Option<TwinBandBits<'_, '_, '_>>; 4] =
                                                [None, None, None, None];
                                            let mut rem_c = right_c;
                                            let mut rem_d = &mut job.twin_detached[bpos + 1..];
                                            let mut base = bpos + 1;
                                            for (ti, &child_idx) in
                                                children[..n_children].iter().enumerate()
                                            {
                                                let rel = child_idx - base;
                                                let (_, tail_c) = rem_c.split_at_mut(rel);
                                                let (ring_opt, rest_c) =
                                                    tail_c.split_first_mut().expect("child ring");
                                                let ring = ring_opt.as_mut().expect("child ring");
                                                rem_c = rest_c;
                                                let (_, tail_d) = rem_d.split_at_mut(rel);
                                                let (head_d, rest_d) = tail_d
                                                    .split_first_mut()
                                                    .expect("child detached");
                                                let detached =
                                                    head_d.as_deref_mut().expect("detached slice");
                                                rem_d = rest_d;
                                                base = child_idx + 1;
                                                let Detection::Red(c_ri) =
                                                    batch_count_dets_ref[child_idx]
                                                else {
                                                    unreachable!("red twin child must be red");
                                                };
                                                twin_opt[ti] = Some(TwinBandBits {
                                                    ring,
                                                    rise: &scratch.red_rise[c_ri][..t_blocks],
                                                    fall: &scratch.red_fall[c_ri][..t_blocks],
                                                    any: red_detected[c_ri].any,
                                                    nz_blocks: None,
                                                    known_same_inputs: p_ri == c_ri,
                                                    detached,
                                                });
                                            }
                                            match n_children {
                                                1 => {
                                                    let mut tb = twin_opt[0].take().unwrap();
                                                    let child_bpos = children[0];
                                                    let tier_slot = if t_blocks <= 64 {
                                                        tier_metas_ref
                                                            .iter()
                                                            .take(2)
                                                            .position(|tm| tm.batch_count_pos == child_bpos)
                                                    } else {
                                                        None
                                                    };
                                                    let out_ns_pn = if let Some(ts) = tier_slot
                                                        && tb.any
                                                    {
                                                        Some((
                                                            &mut scratch.tier_ns_buf.0[ts]
                                                                [..t_blocks],
                                                            &mut scratch.tier_pn_buf.0[ts]
                                                                [..t_blocks],
                                                        ))
                                                    } else {
                                                        None
                                                    };
                                                    let populated = parent_ring
                                                        .record_twin_pair_bits_into_with_ns_pn(
                                                            parent_rise,
                                                            parent_fall,
                                                            parent_any,
                                                            None,
                                                            t_blk0,
                                                            &mut tb,
                                                            rec_plan,
                                                            &mut fo.count_recorded,
                                                            bpos,
                                                            child_bpos,
                                                            &mut scratch.dep_scratch,
                                                            out_ns_pn,
                                                        );
                                                    if let Some(ts) = tier_slot {
                                                        tier_ns_pn_valid[ts] = populated;
                                                    }
                                                }
                                                2 => {
                                                    let mut tb = [
                                                        twin_opt[0].take().unwrap(),
                                                        twin_opt[1].take().unwrap(),
                                                    ];
                                                    parent_ring.record_twin_group_bits_into(
                                                        parent_rise,
                                                        parent_fall,
                                                        parent_any,
                                                        t_blk0,
                                                        &mut tb,
                                                        rec_plan,
                                                        &mut fo.count_recorded,
                                                        bpos,
                                                        &children[..2],
                                                        &mut scratch.dep_scratch,
                                                    );
                                                }
                                                3 => {
                                                    let mut tb = [
                                                        twin_opt[0].take().unwrap(),
                                                        twin_opt[1].take().unwrap(),
                                                        twin_opt[2].take().unwrap(),
                                                    ];
                                                    parent_ring.record_twin_group_bits_into(
                                                        parent_rise,
                                                        parent_fall,
                                                        parent_any,
                                                        t_blk0,
                                                        &mut tb,
                                                        rec_plan,
                                                        &mut fo.count_recorded,
                                                        bpos,
                                                        &children[..3],
                                                        &mut scratch.dep_scratch,
                                                    );
                                                }
                                                4 => {
                                                    let mut tb = [
                                                        twin_opt[0].take().unwrap(),
                                                        twin_opt[1].take().unwrap(),
                                                        twin_opt[2].take().unwrap(),
                                                        twin_opt[3].take().unwrap(),
                                                    ];
                                                    parent_ring.record_twin_group_bits_into(
                                                        parent_rise,
                                                        parent_fall,
                                                        parent_any,
                                                        t_blk0,
                                                        &mut tb,
                                                        rec_plan,
                                                        &mut fo.count_recorded,
                                                        bpos,
                                                        &children[..4],
                                                        &mut scratch.dep_scratch,
                                                    );
                                                }
                                                _ => unreachable!("twin group <= 4 children"),
                                            }
                                        }
                                    }
                                }
                            }

                            // Where the `AdmitAll` counts start a run, for the maps that don't wait
                            // for the end of the batch.
                            let maps = mapped_counts_ref.iter().enumerate();
                            for (map, &(bpos, ref places)) in maps.filter(|_| !maps_wait) {
                                let any = match batch_count_dets_ref[bpos] {
                                    Detection::Luminance(di) => det_any[di],
                                    Detection::Red(ri) => red_detected[ri].any,
                                };
                                if !any {
                                    continue;
                                }
                                let of_count = |bpos: usize| {
                                    tile_counts[bpos].as_ref().expect("tile count")
                                };
                                let add = |block, pixels| {
                                    fo.started.add(places, [map, band, t_blk0 + block], pixels);
                                };
                                if let Some(parent) = plan_ref.twin_parent_pos[bpos] {
                                    let detached =
                                        job.twin_detached[bpos].as_deref().expect("twin detached");
                                    of_count(bpos).for_each_started_of_twin(
                                        (of_count(parent), detached, t_blk0),
                                        number,
                                        add,
                                    );
                                } else {
                                    of_count(bpos).for_each_started(number, add);
                                }
                            }

                            for bpos in 0..num_batch_counts {
                                if let Some(rec) = fo.count_recorded[bpos].as_ref() {
                                    if let Some(np) = plan_ref.near_place[bpos] {
                                        near_newest[bpos] =
                                            near_newest[bpos].max(rec.newest_at(np));
                                    }
                                    fail_newest[bpos] = fail_newest[bpos]
                                        .max(rec.newest_at(plan_ref.fail_place[bpos]));
                                    if let Some(over) = tile_over[bpos].as_mut() {
                                        *over += rec.change_at(plan_ref.fail_place[bpos])
                                            - before_tile[bpos];
                                    }
                                }
                                debug_assert!(
                                    tile_over[bpos].is_none()
                                        || tile_over[bpos]
                                            == pixels_over(tile_counts, &job.twin_detached, bpos)
                                );
                                // A bit-sliced tile doesn't report a run that reaches this
                                // place, so its area is always looked up.
                                if let Some(np) = plan_ref.near_place[bpos]
                                    && plan_ref.need_near_area[bpos][f]
                                    && (near_newest[bpos] >= fp.window_from
                                        || tile_counts[bpos]
                                            .as_ref()
                                            .is_some_and(BandRing::is_bitsliced))
                                {
                                    let area = if let Some(ppos) = plan_ref.twin_parent_pos[bpos] {
                                        let detached = job.twin_detached[bpos]
                                            .as_deref()
                                            .expect("twin detached");
                                        tile_counts[bpos]
                                            .as_ref()
                                            .expect("tile count")
                                            .area_of_twin(
                                                tile_counts[ppos].as_ref().expect("parent count"),
                                                detached,
                                                t_blk0,
                                                np,
                                                fp.window_from,
                                                width,
                                                t_first_row,
                                            )
                                    } else {
                                        tile_counts[bpos]
                                            .as_ref()
                                            .expect("tile count")
                                            .area_of(
                                                np,
                                                fp.window_from,
                                                width,
                                                t_first_row,
                                            )
                                    };
                                    if area.pixels > 0 {
                                        let key = u8::try_from(bpos).expect("bpos fits u8");
                                        if let Some((_, existing)) = fo
                                            .near_areas
                                            .iter_mut()
                                            .find(|(k_id, _)| *k_id == key)
                                        {
                                            *existing = existing.join(area);
                                        } else {
                                            fo.near_areas.push((key, area));
                                        }
                                    }
                                }
                            }

                            // 7. NHK relaxed-tier `RunStrengths` on this 2-row tile (L2-resident!).
                            for (ft_idx, t_slots) in job.tiers.iter_mut().enumerate() {
                                let tmeta = &tier_metas_ref[ft_idx];
                                let bpos = tmeta.batch_count_pos;
                                // Intersect while the tile still holds this frame's runs.
                                // Keep only the answer for the later whole-frame area check.
                                if fail_newest[bpos] >= fp.window_from
                                    && tile_over[bpos] != Some(0)
                                    && fo.red_overlap[bpos] != RedOverlap::InBoth
                                {
                                    let place = plan_ref.fail_place[bpos];
                                    let counter_of = |tile_block: usize| {
                                        let block = t_blk0 + tile_block;
                                        let source = match tmeta.twin_parent_pos {
                                            Some(parent) if job.twin_detached[bpos]
                                                .as_deref().expect("twin detached")[block / 64]
                                                & (1_u64 << (block % 64)) == 0 => parent,
                                            _ => bpos,
                                        };
                                        tile_counts[source].as_ref().expect("tile counter")
                                    };
                                    let overlap = job.tier_red.overlap(
                                        fp.window_from,
                                        t_px0..t_px1,
                                        |block| counter_of(block).tier_block(block, place),
                                        |pixel| {
                                            counter_of(pixel / 64)
                                                .tier_pixel(pixel, place, number, fp.window_from)
                                        },
                                    );
                                    fo.red_overlap[bpos] = fo.red_overlap[bpos].max(overlap);
                                }
                                let had_over = if ft_idx < tier_band_had_over.len() {
                                    tier_band_had_over[ft_idx]
                                } else {
                                    plan_ref.need_lazy_over[bpos][..f].iter().any(|&x| x)
                                };
                                if ft_idx < tier_band_had_over.len()
                                    && plan_ref.need_lazy_over[bpos][f]
                                    && fail_newest[bpos] >= fp.window_from
                                {
                                    tier_band_had_over[ft_idx] = true;
                                }
                                if !det_any[tmeta.det_idx] {
                                    continue;
                                }
                                let org_slice = if tmeta.det_idx == d_tall {
                                    &scratch.org_turns_all[..t_len]
                                } else if tmeta.det_idx == d_jall {
                                    &scratch.org_joint_all[..t_len]
                                } else {
                                    &scratch.org_joint_trace[..t_len]
                                };
                                let lum_slice: &[u32] = if tmeta.photometry_idx == 0 {
                                    now_lum_0
                                } else {
                                    now_lum_1
                                };
                                let need_undo = f > 0
                                    && plan_ref.spill_ok
                                    && plan_ref.lazy_over_bpos[bpos]
                                    && had_over;
                                let strong_bits_arg: Option<&[u64]> = if tmeta.det_idx == d_tall
                                    && turns_strong_limit == Some(tmeta.limit)
                                {
                                    Some(&scratch.strong_turns_all[..t_blocks])
                                } else if tmeta.det_idx == d_jall
                                    && joint_scene_idx.is_some_and(|idx| {
                                        scene_metas_ref[idx].strength == tmeta.limit
                                    }) {
                                    Some(&scratch.strong_joint_all[..t_blocks])
                                } else {
                                    None
                                };
                                let any_strong = if strong_bits_arg.is_none() {
                                    true
                                } else if tmeta.det_idx == d_tall {
                                    scratch.strong_turns_dirty
                                } else {
                                    scratch.strong_joint_dirty
                                };
                                if any_strong && links_moving[tmeta.det_idx] {
                                    let changes = [
                                        &scratch.tr_rise[tmeta.det_idx][..t_blocks],
                                        &scratch.tr_fall[tmeta.det_idx][..t_blocks],
                                    ];
                                    let measured;
                                    let strong = if let Some(strong) = strong_bits_arg {
                                        strong
                                    } else {
                                        measured = strong_bits(
                                            changes,
                                            org_slice,
                                            lum_slice,
                                            tmeta.limit,
                                        );
                                        &measured
                                    };
                                    in_the_band(
                                        &mut fo.strong_cells,
                                        tmeta.rule_idx,
                                        [width, rows, moving_cell_side],
                                    )
                                    .add_strong_bits(
                                        width,
                                        row_off..row_off + t_rows,
                                        changes,
                                        strong,
                                        has_nz64.then_some(det_nz_blocks[tmeta.det_idx]),
                                    );
                                }
                                let tc = tile_counts[tmeta.batch_count_pos]
                                    .as_ref()
                                    .expect("tile count");
                                if tc.is_bitsliced() {
                                    let same_origin =
                                        tmeta.det_idx == d_tall && strong_bits_arg.is_some();
                                    let p_bs_arg = tmeta.twin_parent_pos.map(|ppos| {
                                        let p_ring = tile_counts[ppos]
                                            .as_ref()
                                            .expect("parent count");
                                        let detached = job.twin_detached[tmeta.batch_count_pos]
                                            .as_deref()
                                            .expect("twin detached");
                                        (p_ring, detached)
                                    });
                                    let r_sl = &scratch.tr_rise[tmeta.det_idx][..t_blocks];
                                    let f_sl = &scratch.tr_fall[tmeta.det_idx][..t_blocks];
                                    let (ns_sl, pn_sl): (&[u64], &[u64]) =
                                        if ft_idx < 2 && tier_ns_pn_valid[ft_idx] {
                                            (
                                                &scratch.tier_ns_buf.0[ft_idx][..t_blocks],
                                                &scratch.tier_pn_buf.0[ft_idx][..t_blocks],
                                            )
                                        } else {
                                            if scratch.tier_fallback_ns.len() < t_blocks {
                                                scratch.tier_fallback_ns.resize(t_blocks, 0);
                                                scratch.tier_fallback_pn.resize(t_blocks, 0);
                                            }
                                            let ns_m = &mut scratch.tier_fallback_ns[..t_blocks];
                                            let pn_m = &mut scratch.tier_fallback_pn[..t_blocks];
                                            if has_nz64 {
                                                let mut nz = det_nz_blocks[tmeta.det_idx];
                                                while nz != 0 {
                                                    let b = nz.trailing_zeros() as usize;
                                                    nz &= nz - 1;
                                                    let (ns, pn) = tc.bs_starts_and_paused_at(
                                                        p_bs_arg, b, number,
                                                    );
                                                    ns_m[b] = ns;
                                                    pn_m[b] = pn;
                                                }
                                            } else {
                                                for b in 0..t_blocks {
                                                    if (r_sl[b] | f_sl[b]) != 0 {
                                                        let (ns, pn) = tc.bs_starts_and_paused_at(
                                                            p_bs_arg, b, number,
                                                        );
                                                        ns_m[b] = ns;
                                                        pn_m[b] = pn;
                                                    }
                                                }
                                            }
                                            (&*ns_m, &*pn_m)
                                        };
                                    let tier_nz =
                                        has_nz64.then_some(det_nz_blocks[tmeta.det_idx]);
                                    match t_slots {
                                        All6TierBand::BitSliced(bs_band, before_band) => {
                                            let bs_counter = tc.bs_ref().expect("bitsliced counter");
                                            let parent_counter = p_bs_arg.map(|(p_ring, det)| {
                                                (p_ring.bs_ref().expect("parent bs"), det)
                                            });
                                            let before_tile = if before_band.is_empty() {
                                                &mut [][..]
                                            } else {
                                                &mut before_band[t_px0..t_px1]
                                            };
                                            match (need_undo, same_origin) {
                                                (true, true) => {
                                                    RunStrengths::record_tile_bs_simple::<true, true>(
                                                        tmeta.limit,
                                                        bs_band,
                                                        before_tile,
                                                        t_blk0,
                                                        r_sl,
                                                        f_sl,
                                                        tier_nz,
                                                        ns_sl,
                                                        pn_sl,
                                                        strong_bits_arg,
                                                        org_slice,
                                                        lum_slice,
                                                        number,
                                                        fp.window_from,
                                                        bs_counter,
                                                        parent_counter,
                                                    );
                                                }
                                                (false, true) => {
                                                    RunStrengths::record_tile_bs_simple::<false, true>(
                                                        tmeta.limit,
                                                        bs_band,
                                                        before_tile,
                                                        t_blk0,
                                                        r_sl,
                                                        f_sl,
                                                        tier_nz,
                                                        ns_sl,
                                                        pn_sl,
                                                        strong_bits_arg,
                                                        org_slice,
                                                        lum_slice,
                                                        number,
                                                        fp.window_from,
                                                        bs_counter,
                                                        parent_counter,
                                                    );
                                                }
                                                (true, false) => {
                                                    RunStrengths::record_tile_bs_simple::<true, false>(
                                                        tmeta.limit,
                                                        bs_band,
                                                        before_tile,
                                                        t_blk0,
                                                        r_sl,
                                                        f_sl,
                                                        tier_nz,
                                                        ns_sl,
                                                        pn_sl,
                                                        strong_bits_arg,
                                                        org_slice,
                                                        lum_slice,
                                                        number,
                                                        fp.window_from,
                                                        bs_counter,
                                                        parent_counter,
                                                    );
                                                }
                                                (false, false) => {
                                                    RunStrengths::record_tile_bs_simple::<false, false>(
                                                        tmeta.limit,
                                                        bs_band,
                                                        before_tile,
                                                        t_blk0,
                                                        r_sl,
                                                        f_sl,
                                                        tier_nz,
                                                        ns_sl,
                                                        pn_sl,
                                                        strong_bits_arg,
                                                        org_slice,
                                                        lum_slice,
                                                        number,
                                                        fp.window_from,
                                                        bs_counter,
                                                        parent_counter,
                                                    );
                                                }
                                            }
                                        }
                                        All6TierBand::Dense(dense_slots) => {
                                            let undo_arg = if need_undo {
                                                let key =
                                                    u8::try_from(ft_idx).expect("ft_idx fits u8");
                                                let log = if let Some((_, v)) = fo
                                                    .tier_undo
                                                    .iter_mut()
                                                    .find(|(k_id, _)| *k_id == key)
                                                {
                                                    v
                                                } else {
                                                    fo.tier_undo.push((key, Vec::new()));
                                                    &mut fo.tier_undo.last_mut().expect("pushed").1
                                                };
                                                Some((band * band_pixels + t_px0, log))
                                            } else {
                                                None
                                            };
                                            let rs_tile = if dense_slots.2.len() >= t_blk1 {
                                                &mut dense_slots.2[t_blk0..t_blk1]
                                            } else {
                                                &mut [][..]
                                            };
                                            RunStrengths::record_band_bits_bs(
                                                tmeta.limit,
                                                &mut dense_slots.0[t_px0..t_px1],
                                                &mut dense_slots.1[t_px0..t_px1],
                                                rs_tile,
                                                r_sl,
                                                f_sl,
                                                ns_sl,
                                                pn_sl,
                                                strong_bits_arg,
                                                org_slice,
                                                lum_slice,
                                                number,
                                                undo_arg,
                                                |b, bit| {
                                                    tc.find_current_run_bs(
                                                        p_bs_arg, b, bit, number,
                                                    )
                                                },
                                            );
                                        }
                                    }
                                } else {
                                    let All6TierBand::Dense(dense_slots) = t_slots else {
                                        unreachable!(
                                            "non-bitsliced counter with bitsliced tier band"
                                        );
                                    };
                                    let undo_arg = if need_undo {
                                        let key = u8::try_from(ft_idx).expect("ft_idx fits u8");
                                        let log = if let Some((_, v)) =
                                            fo.tier_undo.iter_mut().find(|(k_id, _)| *k_id == key)
                                        {
                                            v
                                        } else {
                                            fo.tier_undo.push((key, Vec::new()));
                                            &mut fo.tier_undo.last_mut().expect("pushed").1
                                        };
                                        Some((band * band_pixels + t_px0, log))
                                    } else {
                                        None
                                    };
                                    if dense_slots.2.len() >= t_blk1 {
                                        dense_slots.2[t_blk0..t_blk1].fill(0);
                                    }
                                    let (place0, uniform) = tc.place0_and_uniform();
                                    let parent_place0 = tmeta.twin_parent_pos.map(|ppos| {
                                        let (p_heads, p_uni) = tile_counts[ppos]
                                            .as_ref()
                                            .expect("parent count")
                                            .place0_and_uniform();
                                        let detached = job.twin_detached[tmeta.batch_count_pos]
                                            .as_deref()
                                            .expect("twin detached");
                                        (p_heads, p_uni, detached, t_blk0)
                                    });
                                    RunStrengths::record_band_bits(
                                        tmeta.limit,
                                        &mut dense_slots.0[t_px0..t_px1],
                                        &mut dense_slots.1[t_px0..t_px1],
                                        &scratch.tr_rise[tmeta.det_idx][..t_blocks],
                                        &scratch.tr_fall[tmeta.det_idx][..t_blocks],
                                        strong_bits_arg,
                                        org_slice,
                                        lum_slice,
                                        place0,
                                        uniform,
                                        parent_place0,
                                        number,
                                        undo_arg,
                                    );
                                }
                            }

                            // 8. Capture compact 2-bit luminance transitions on `f == k - 1` (and
                            // on intermediate frames where `need_lazy_over` is set for `di != d_tcut`),
                            // ONLY for bands where a luminance counter has `fail_newest >= window_from`,
                            // and there only for tiles with a pixel over its limit: nothing reads the
                            // others.
                            {
                                let is_last = f + 1 == k;
                                let mut packed_di = [false; 7];
                                for bpos in 0..num_batch_counts {
                                    if (is_last
                                        || (plan_ref.lazy_over_bpos[bpos]
                                            && plan_ref.need_lazy_over[bpos][f]))
                                        && fail_newest[bpos] >= fp.window_from
                                        && tile_over[bpos] != Some(0)
                                        && let Detection::Luminance(di) = batch_count_dets_ref[bpos]
                                        && det_any[di]
                                        && di != d_tcut
                                        && !packed_di[di]
                                    {
                                        packed_di[di] = true;
                                        let key = u8::try_from(di).expect("di fits u8");
                                        let entry = if let Some((_, pair)) = fo
                                            .packed_last_lum
                                            .iter_mut()
                                            .find(|(k_id, _)| *k_id == key)
                                        {
                                            pair
                                        } else {
                                            fo.packed_last_lum.push((
                                                key,
                                                take_packed_pair(job.packed_pool, band_words),
                                            ));
                                            &mut fo.packed_last_lum.last_mut().expect("pushed").1
                                        };
                                        copy_tile_bits_into(
                                            &scratch.tr_rise[di][..t_blocks],
                                            &scratch.tr_fall[di][..t_blocks],
                                            width,
                                            t_rows,
                                            words_per_row,
                                            &mut entry.0[row_off * words_per_row..],
                                            &mut entry.1[row_off * words_per_row..],
                                        );
                                    }
                                }
                            }
                            // 8b. On intermediate frames `f < k - 1`, compute `over_snapshot_tile` ONLY
                            // for the specific counter(s) `bpos` whose pre-batch histogram proved they
                            // may exceed `fail_place` on frame `f` (zero speculative work on passing frames!).
                            if f + 1 < k {
                                let mut snap_cache_valid = [false; 12];
                                let mut snap_returned_none = [false; 12];
                                for bpos in 0..num_batch_counts {
                                    if !plan_ref.need_over_area[bpos][f]
                                        || fail_newest[bpos] < fp.window_from
                                    {
                                        continue;
                                    }
                                    let fp_place = plan_ref.fail_place[bpos];
                                    if let Some(ppos) = plan_ref.twin_parent_pos[bpos]
                                        && snap_returned_none[ppos]
                                        && plan_ref.fail_place[ppos] <= fp_place
                                        && t_blk0 < t_blk1
                                    {
                                        let detached = job.twin_detached[bpos]
                                            .as_deref()
                                            .expect("twin detached");
                                        let bw0 = t_blk0 >> 6;
                                        let bw1 = (t_blk1 - 1) >> 6;
                                        let all_attached = (bw0..=bw1).all(|bw| {
                                            let word_start = bw * 64;
                                            let mut need = !0_u64;
                                            if t_blk0 > word_start {
                                                need &= !0_u64 << (t_blk0 - word_start);
                                            }
                                            if t_blk1 < word_start + 64 {
                                                need &= (1_u64 << (t_blk1 - word_start)) - 1;
                                            }
                                            (detached[bw] & need) == 0
                                        });
                                        if all_attached {
                                            continue;
                                        }
                                    }
                                    let parent_arg = plan_ref.twin_parent_pos[bpos].map(|ppos| {
                                        let detached = job.twin_detached[bpos]
                                            .as_deref()
                                            .expect("twin detached");
                                        (
                                            tile_counts[ppos].as_ref().expect("parent count"),
                                            detached,
                                            t_blk0,
                                        )
                                    });
                                    let key_u8 = u8::try_from(bpos).expect("bpos fits u8");
                                    let since_already_sat = bpos_to_tier[bpos].is_some()
                                        && fo
                                            .over_snaps
                                            .iter()
                                            .find(|(k_id, _)| *k_id == key_u8)
                                            .and_then(|(_, snap)| snap.tier.as_ref())
                                            .is_some_and(|t| {
                                                t.since.iter().all(|s| {
                                                    matches!(
                                                        s,
                                                        Some(v)
                                                            if v.frame == fp.window_from
                                                                && v.ring_was_full
                                                    )
                                                })
                                            });
                                    let tier_arg = bpos_to_tier[bpos].map(|ft_idx| {
                                        let tmeta = &tier_metas_ref[ft_idx];
                                        let strong_ref = match &job.tiers[ft_idx] {
                                            All6TierBand::BitSliced(bs_band, _) => {
                                                TierStrongRef::BitSliced(bs_band)
                                            }
                                            All6TierBand::Dense(slots) => {
                                                TierStrongRef::Dense(&slots.0[t_px0..t_px1])
                                            }
                                        };
                                        (tmeta.fast_place, strong_ref, number, !since_already_sat)
                                    });
                                    let boxes_arg = if let Detection::Luminance(di) =
                                        batch_count_dets_ref[bpos]
                                        && det_any[di]
                                    {
                                        Some((
                                            boxes_val,
                                            &scratch.tr_rise[di][..t_blocks],
                                            &scratch.tr_fall[di][..t_blocks],
                                        ))
                                    } else {
                                        None
                                    };
                                    let need_write = plan_ref.twin_parent_pos[bpos].is_none()
                                        && (bpos + 1..num_batch_counts).any(|c| {
                                            plan_ref.twin_parent_pos[c] == Some(bpos)
                                                && plan_ref.need_over_area[c][f]
                                                && plan_ref.fail_place[c] == fp_place
                                                && fail_newest[c] >= fp.window_from
                                        });
                                    let (write_cache, read_cache) = if need_write {
                                        scratch.snap_caches[bpos]
                                            .resize(t_blocks, SnapBlockCache::default());
                                        snap_cache_valid[bpos] = true;
                                        (Some(&mut scratch.snap_caches[bpos][..t_blocks]), None)
                                    } else {
                                        let rc = plan_ref.twin_parent_pos[bpos].and_then(|ppos| {
                                            (snap_cache_valid[ppos]
                                                && plan_ref.fail_place[ppos] == fp_place)
                                                .then(|| {
                                                    (
                                                        &scratch.snap_caches[ppos][..t_blocks],
                                                        plan_ref.edge_frames[ppos],
                                                    )
                                                })
                                        });
                                        (None, rc)
                                    };
                                    if let Some(snap) = tile_counts[bpos]
                                        .as_ref()
                                        .expect("tile count")
                                        .over_snapshot_tile(
                                        parent_arg,
                                        fp_place,
                                        plan_ref.edge_frames[bpos],
                                        tier_arg,
                                        boxes_arg,
                                        fp.window_from,
                                        width,
                                        t_first_row,
                                        write_cache,
                                        read_cache,
                                    ) {
                                        let key = u8::try_from(bpos).expect("bpos fits u8");
                                        if let Some((_, existing)) = fo
                                            .over_snaps
                                            .iter_mut()
                                            .find(|(k_id, _)| *k_id == key)
                                        {
                                            existing.merge_from(snap, box_cols);
                                        } else {
                                            fo.over_snaps.push((key, snap));
                                        }
                                    } else {
                                        snap_returned_none[bpos] = true;
                                    }
                                }
                            }
                        }

                        // Drop tile borrows and write updated `block_newest` back ONCE for all K frames.
                        drop(tile_counts_arr);
                        for (bpos, ring) in job.counts.iter_mut().enumerate() {
                            ring.commit_tile_newest(t_blk0, t_blk1, &scratch.tile_newest[bpos]);
                        }
                        // A batch has no frame that isn't reported, as no time range is set, so the
                        // maps may take the runs of all its frames with the last one.
                        if maps_wait && let Some(last) = frames_out.last_mut() {
                            let started = &mut last.get_mut().expect("unpoisoned").started;
                            let maps = mapped_counts_ref.iter().zip(&mut waiting_maps);
                            for (map, (&(bpos, ref places), waiting)) in maps.enumerate() {
                                let starts = job.run_starts(bpos, &plan_ref.twin_parent_pos);
                                let (place, blocks) = ([map, band], t_blk0..t_blk1);
                                started.add_tile(
                                    places,
                                    waiting,
                                    place,
                                    starts,
                                    blocks,
                                    batch_numbers_ref,
                                );
                            }
                        }
                        if let Some(tile_slot) = tile_stayed_attached.get_mut(tile_idx) {
                            for (dst, &detached) in tile_slot.iter_mut().zip(&sc_detached).take(num_reds) {
                                *dst = !detached;
                            }
                        }
                    }

                    for ring in &mut job.counts {
                        ring.finish_batch_frames(last_batch_num, last_batch_wf);
                    }

                    if maps_wait && let Some(last) = frames_out.last_mut() {
                        let started = &mut last.get_mut().expect("unpoisoned").started;
                        let maps = mapped_counts_ref.iter().zip(&mut waiting_maps);
                        for (map, ((_, places), waiting)) in maps.enumerate() {
                            started.finish_tiles(places, waiting, [map, band]);
                        }
                    }

                    // If any tile detached a single-channel red stand-in during the batch, copy
                    // the still-attached tiles from peer so the whole band is cleanly detached.
                    for ri in 0..num_reds.min(8) {
                        if !init_sc_detached[ri]
                            && band_sc_detached[ri]
                            && let Some(peer_ri) = red_sc_stand_in_ref[ri]
                        {
                            let [peer_slot, child_slot] = job
                                .reds
                                .get_disjoint_mut([peer_ri, ri])
                                .expect("distinct red stages");
                            if let (
                                All6RedSlice::SingleChannel {
                                    legs: p_legs,
                                    active: p_act,
                                },
                                All6RedSlice::SingleChannel {
                                    legs: c_legs,
                                    active: c_act,
                                },
                            ) = (peer_slot, child_slot)
                            {
                                for (tile_idx, attached) in
                                    tile_stayed_attached.iter().enumerate().take(num_tiles.min(8))
                                {
                                    if attached[ri] {
                                        let row_off = tile_idx * tile_rows;
                                        let t_rows = tile_rows.min(rows - row_off);
                                        let t_px0 = row_off * width;
                                        let t_px1 = t_px0 + t_rows * width;
                                        let t_blk0 = t_px0 / 64;
                                        let t_blk1 = t_blk0 + (t_rows * width).div_ceil(64);
                                        c_legs[t_px0..t_px1].copy_from_slice(&p_legs[t_px0..t_px1]);
                                        c_act[t_blk0..t_blk1]
                                            .copy_from_slice(&p_act[t_blk0..t_blk1]);
                                    }
                                }
                            }
                        }
                    }

                    // Compute per-frame band min/max luminance from the 120-entry `block_outs`
                    // (`cutoff_min` was already accumulated L1-hot during tile processing).
                    let mut has_tier_undo = false;
                    for (f, fo_m) in frames_out.iter_mut().enumerate() {
                        let fo = fo_m.get_mut().expect("unpoisoned");
                        has_tier_undo |= !fo.tier_undo.is_empty();
                        let band_words = rows * words_per_row;
                        for (bits, written) in [
                            (&mut fo.packed_wcag, &mut fo.written_wcag),
                            (&mut fo.packed_trace, &mut fo.written_trace),
                        ] {
                            if let Some((rise, fall)) = bits {
                                written.clear_until([rise, fall], band_words);
                            }
                        }
                        if let Some(gradual) = &mut fo.gradual_wcag {
                            fo.written_gradual.clear_until([gradual], band_words);
                        }
                        for pi in 0..2 {
                            let block_row = &*job.block_outs[pi][f];
                            let mut lo = u32::MAX;
                            let mut hi = 0_u32;
                            for &(blo, bhi) in block_row {
                                lo = lo.min(blo);
                                hi = hi.max(bhi);
                            }
                            fo.min_lum[pi] = lo;
                            fo.max_lum[pi] = hi;
                        }
                    }

                    All6BandOut {
                        sc_detached: band_sc_detached,
                        has_tier_undo,
                        frames: frames_out,
                        fused_snap_out,
                    }
                });

    // Drop pre-batch history Arcs before returning raw Phase-1 outputs.
    drop(pre_older_code);
    drop(pre_prev_code);
    drop(pre_prev_lum);
    drop(pre_older_lum);
    drop(pre_prev_red);
    drop(pre_older_red);

    let cutoff_lens = [photo_cutoffs[0].len(), photo_cutoffs[1].len()];
    let num_reds = red_detections.len();
    let num_batch_counts = plan.batch_counts.len();
    let num_scenes = scene_metas.len();
    let box_cols = boxes_val.columns();
    let total_box_rows = height.div_ceil(boxes_val.side());
    let finders: Vec<[Option<(usize, Finder)>; 2]> = rules
        .iter()
        .map(|rule| {
            let stages = [
                super::stages::detection_for(detections, rule.detection),
                rule.red_detection,
            ];
            core::array::from_fn(|kind| {
                let moving = rule.moving_counts[kind].as_ref()?;
                Some((stages[kind], moving.flashes.finder()))
            })
        })
        .collect();
    let wcag_di = plan.turns[0];
    let tall_di = plan.turns[1];
    let trace_di = plan.joint[0];
    let jcut_di = plan.joint[1];
    let jall_di = plan.joint[2];
    let mut band_results = band_results;
    let fused_band_outs: Vec<All6BandFusedOut> = if fused_band_plan.is_some() {
        band_results
            .iter_mut()
            .filter_map(|bo| bo.fused_snap_out.take())
            .collect()
    } else {
        Vec::new()
    };
    let ((sc_detached, band_tier_undo, reduced_frames, bpos_records), fused_snaps_out) =
        if let Some(fp) = fused_band_plan.as_ref() {
            let num_tasks = fp.ctx.fs.tasks.len();
            let num_bounds = fp.ctx.fs.bounds_jobs.len();
            if !fused_band_outs.is_empty() && !bands.is_single_threaded() {
                let (red_out, f_out) = bands.join(
                    || {
                        reduce_band_results_direct(
                            bands,
                            &band_results,
                            k,
                            width,
                            height,
                            num_bands,
                            cutoff_lens,
                            num_reds,
                            num_batch_counts,
                            num_scenes,
                            box_cols,
                            total_box_rows,
                            [wcag_di, tall_di, trace_di, jcut_di, jall_di],
                            &finders,
                            samples,
                            sample_photo_read,
                        )
                    },
                    || {
                        fold_fused_band_outs(
                            fused_band_outs,
                            num_tasks,
                            num_bounds,
                            box_cols,
                            total_box_rows,
                        )
                    },
                );
                (red_out, Some(f_out))
            } else {
                let red_out = reduce_band_results_direct(
                    bands,
                    &band_results,
                    k,
                    width,
                    height,
                    num_bands,
                    cutoff_lens,
                    num_reds,
                    num_batch_counts,
                    num_scenes,
                    box_cols,
                    total_box_rows,
                    [wcag_di, tall_di, trace_di, jcut_di, jall_di],
                    &finders,
                    samples,
                    sample_photo_read,
                );
                let f_out = fold_fused_band_outs(
                    fused_band_outs,
                    num_tasks,
                    num_bounds,
                    box_cols,
                    total_box_rows,
                );
                (red_out, Some(f_out))
            }
        } else {
            let red_out = reduce_band_results_direct(
                bands,
                &band_results,
                k,
                width,
                height,
                num_bands,
                cutoff_lens,
                num_reds,
                num_batch_counts,
                num_scenes,
                box_cols,
                total_box_rows,
                [wcag_di, tall_di, trace_di, jcut_di, jall_di],
                &finders,
                samples,
                sample_photo_read,
            );
            (red_out, standalone_fused_out)
        };

    // Apply whole-frame `AdmitAll` counter records in parallel across all independent
    // `batch_counts` stages right after `reduce_band_results_direct` (overlapped with
    // prior Phase 1b; `commit_all6_p2(N-1)` never reads `is_admit_all()` counters).
    let all_rec_plans: Vec<BandRecordPlan> = plan
        .frames
        .iter()
        .map(|fp| BandRecordPlan::for_packed(fp.number, fp.window_from, fp.hist_span))
        .collect();
    let all_rec_plans_ref = &all_rec_plans;
    let bpos_jobs: Vec<BposApplyJob<'_>> = p1_countings
        .iter_mut()
        .zip(bpos_records)
        .enumerate()
        .map(|(bpos, (stage, per_f_records))| BposApplyJob {
            bpos,
            stage,
            per_f_records,
            near_p: plan.near_place[bpos],
            fail_p: plan.fail_place[bpos],
            has_parent: plan.twin_parent_pos[bpos].is_some(),
        })
        .collect();
    let apply_one_bpos = |job: BposApplyJob<'_>| {
        let BposApplyJob {
            bpos,
            stage,
            per_f_records,
            near_p,
            fail_p,
            has_parent,
        } = job;
        let mut per_f_stats: Vec<BposFrameStat> = Vec::with_capacity(k);
        stage.counter.apply_batch_frames_bs(
            all_rec_plans_ref,
            per_f_records,
            |counter, _f, _rec_plan| {
                let hist_totals: [u64; 12] =
                    core::array::from_fn(|i| counter.hist_total_at(i).unwrap_or(0));
                let active_near = near_p
                    .and_then(|np| counter.hist_total_at(np))
                    .unwrap_or(u64::MAX);
                let active_fail = counter.hist_total_at(fail_p).unwrap_or(u64::MAX);
                let paused_ub = counter.hist_paused_total();
                let newest_pause = counter.newest_after_a_pause();
                per_f_stats.push(BposFrameStat {
                    hist_totals,
                    active_near,
                    active_fail,
                    paused_ub,
                    newest_pause,
                });
            },
        );
        if let Some(last_plan) = all_rec_plans_ref.last() {
            stage.fused_recorded_frame = Some(last_plan.now);
            stage.invalidate_measurements();
        }
        let all_attached = has_parent
            && stage
                .twin_detached
                .iter()
                .all(|w| w.iter().all(|&x| x == 0));
        (bpos, per_f_stats, all_attached)
    };
    let bpos_results: Vec<_> = if bpos_jobs.len() <= 1 || bands.is_single_threaded() {
        bpos_jobs.into_iter().map(apply_one_bpos).collect()
    } else {
        bands.run(bpos_jobs, apply_one_bpos)
    };
    let mut bpos_frame_stats: Vec<Vec<BposFrameStat>> = vec![Vec::new(); num_batch_counts];
    let mut bpos_all_attached = [false; 12];
    for (bpos, stats, all_attached) in bpos_results {
        bpos_frame_stats[bpos] = stats;
        bpos_all_attached[bpos] = all_attached;
    }

    (
        All6P1Raw {
            plan,
            tier_metas,
            scene_metas,
            sc_detached,
            band_tier_undo,
            reduced_frames,
            bpos_frame_stats,
            bpos_all_attached,
            lum_q_outs,
            lum_tail_outs,
            batch_frames,
            block_outs,
            code_tail_outs,
            red_tail_outs,
            tail_start,
        },
        fused_snaps_out,
    )
}

impl Analyzer {
    /// Submits frames early to `AsyncPatternBounds`, applies whole-frame `AdmitAll` counter
    /// records and snapshots lazy `near`/`over`/`balanced` measurements BEFORE `p1(N+1)`
    /// mutates counter rings or tier strengths, and prepares all Phase-1b inputs
    /// (`RedCohorts`, `WCAG`, `Trace`).
    #[expect(
        clippy::too_many_lines,
        reason = "prepares early pattern jobs, precomputed AdmitAll snapshots, and Phase 1b inputs"
    )]
    pub(super) fn prepare_all6_p1b(&mut self, raw: All6P1Raw) -> All6PreparedP1b {
        let All6P1Raw {
            plan,
            tier_metas,
            scene_metas,
            sc_detached,
            band_tier_undo,
            mut reduced_frames,
            bpos_frame_stats,
            bpos_all_attached,
            mut lum_q_outs,
            mut lum_tail_outs,
            batch_frames,
            mut block_outs,
            code_tail_outs,
            mut red_tail_outs,
            tail_start,
        } = raw;

        let k = plan.frames.len();
        let width = self.frame.width;
        let height = self.frame.height;
        let num_bands = height.div_ceil(BAND_ROWS);
        let num_reds = self.red_detections.len();
        let num_batch_counts = plan.batch_counts.len();
        let box_cols = self.boxes.columns();
        let batch_count_dets: Vec<Detection> = plan
            .batch_counts
            .iter()
            .map(|&ci| self.countings[ci].detection)
            .collect();
        let mut bpos_to_tier: [Option<usize>; 12] = [None; 12];
        for (ft_idx, tmeta) in tier_metas.iter().enumerate() {
            bpos_to_tier[tmeta.batch_count_pos] = Some(ft_idx);
        }

        // Update per-band single-channel stand-in detachment flags.
        for ri in 0..num_reds {
            if ri < 8 && self.red_detections[ri].single_channel_stand_in.is_some() {
                let flags = &mut self.red_detections[ri].single_channel_detached;
                flags.resize(num_bands, true);
                for (b, detached) in sc_detached.iter().enumerate() {
                    flags[b] = detached[ri];
                }
            }
        }

        // Convert `lum_q_outs` / `block_outs` into `Arc`s and push exact tail `lum`/`code`/`red`
        // history planes so `p1(N+1)` always has exact `prev` & `older` `u32` planes immediately.
        let mut remaining_lum_q: [VecDeque<Arc<Vec<i16>>>; 2] = [
            lum_q_outs[0].drain(..).map(Arc::new).collect(),
            lum_q_outs[1].drain(..).map(Arc::new).collect(),
        ];
        let mut remaining_frames: VecDeque<Arc<Frame>> = batch_frames.into();
        let block_arcs: [Vec<BlockRangeArc>; 2] = [
            block_outs[0].drain(..).map(Arc::new).collect(),
            block_outs[1].drain(..).map(Arc::new).collect(),
        ];
        {
            let CodeValueHistory::Planes(code_hist) = &mut self.code_values else {
                unreachable!()
            };
            for (idx, plane) in code_tail_outs.into_iter().enumerate() {
                let fp = &plan.frames[tail_start + idx];
                code_hist.push_plane(fp.number, fp.keep_from, Arc::new(plane));
            }
        }
        for pi in 0..2 {
            for (idx, plane) in lum_tail_outs[pi].drain(..).enumerate() {
                let fp = &plan.frames[tail_start + idx];
                self.photometries[pi].luminance.push_plane(
                    fp.number,
                    fp.keep_from,
                    Arc::new(plane),
                );
            }
            for (idx, plane) in red_tail_outs[pi].drain(..).enumerate() {
                let fp = &plan.frames[tail_start + idx];
                self.photometries[pi].saturated_red.push_plane(
                    fp.number,
                    fp.keep_from,
                    Arc::new(plane),
                );
            }
        }

        let area_limits: Arc<[AreaLimit]> = self.pattern_area_limits().into();
        let frame_px = frame_pixels(self.frame);
        let wcag_di = plan.turns[0];

        let mut wcag_packed_all_frames: Vec<Vec<Option<PackedBandBits>>> = Vec::with_capacity(k);
        let mut wcag_gradual_all_frames: Vec<Vec<Option<Vec<u64>>>> = Vec::with_capacity(k);
        let mut wcag_both_dirs_frames: Vec<bool> = Vec::with_capacity(k);
        let mut wcag_any_frames: Vec<bool> = Vec::with_capacity(k);
        let mut trace_packed_all_frames: Vec<Vec<Option<PackedBandBits>>> = Vec::with_capacity(k);
        let mut trace_counts_frames: Vec<[usize; 2]> = Vec::with_capacity(k);
        let mut trace_any_frames: Vec<bool> = Vec::with_capacity(k);
        let mut all_sparse_cohorts: Vec<Vec<(usize, Vec<Vec<SparseRedEvent>>)>> =
            Vec::with_capacity(k);
        for rf in &mut reduced_frames {
            wcag_packed_all_frames.push(core::mem::take(&mut rf.wcag_packed));
            wcag_gradual_all_frames.push(core::mem::take(&mut rf.wcag_gradual));
            wcag_both_dirs_frames.push(rf.wcag_both_dirs);
            wcag_any_frames.push(rf.wcag_any);
            trace_packed_all_frames.push(core::mem::take(&mut rf.trace_packed));
            trace_counts_frames.push(rf.trace_counts);
            trace_any_frames.push(rf.trace_any);
            all_sparse_cohorts.push(core::mem::take(&mut rf.sparse_cohorts));
        }

        // Early Pattern submission BEFORE Phase 1b starts so Pattern workers overlap the
        // entire WCAG/Trace/Cohorts Phase 1b window instead of stalling idle until Phase 2.
        let mut early_pattern_submitted = 0_usize;
        let mut ready_pattern: Vec<super::pattern_async::PreScanOut> = Vec::new();
        let mut ready_pattern_bytes = 0_usize;
        if !self.unresolved && self.async_pattern.is_some() {
            // Non-blockingly pop completed results to free queue slots immediately. When a replay
            // ledger is active, record their clean groups right away for `build_prescan_plans` and
            // defer heavy `apply_prescanned_bounds` + `note_restart` into `bands.join` alongside
            // `p1b(N)` and `p1(N+1)`.
            let defer_pattern = self.ledger.is_some();
            while !self.unresolved {
                let next = self
                    .async_pattern
                    .as_mut()
                    .and_then(super::pattern_async::AsyncPatternBounds::try_take_ready);
                let Some(mut done) = next else {
                    break;
                };
                if defer_pattern {
                    self.record_prescanned_clean_groups(&mut done);
                    ready_pattern_bytes = ready_pattern_bytes.saturating_add(
                        super::pattern_async::snapshots_luminance_bytes(&done.snapshots),
                    );
                    ready_pattern.push(done);
                } else {
                    self.apply_prescanned_pattern_frame(done);
                }
            }
            self.drain_completed_pattern_clean_groups();
            if !self.unresolved {
                // Verify no frame in this batch triggers `needs_pattern_stand_in_change`.
                let mut sim_check: Vec<super::stages::VideoWide> = self
                    .photometries
                    .iter()
                    .map(super::stages::PhotometryStage::video_wide)
                    .collect();
                let mut stand_in_changes = false;
                for rf in &reduced_frames {
                    for (pi, sim) in sim_check.iter_mut().enumerate().take(2) {
                        sim.advance(rf.max_lum[pi], &rf.cutoff_min[pi]);
                    }
                    for stage in &self.patterns {
                        let pi = stage.key.photometry;
                        if let Some(stand_in) = stage.stand_in {
                            let stage_critical = stage.key.critical_difference;
                            let stand_in_critical =
                                self.patterns[stand_in.index].key.critical_difference;
                            if stand_in_critical.can_disagree_within(
                                stage_critical,
                                sim_check[pi].min_at_or_above(stand_in.cutoff),
                                sim_check[pi].video_max_luminance(),
                            ) {
                                stand_in_changes = true;
                                break;
                            }
                        }
                        if stage.synced_with_peer
                            && let Some(peer) = stage.peer
                        {
                            let stage_critical = stage.key.critical_difference;
                            let peer_critical = self.patterns[peer.index].key.critical_difference;
                            if peer_critical.can_disagree_within(
                                stage_critical,
                                sim_check[pi].frame_min_at_or_above(peer.cutoff),
                                rf.max_lum[pi],
                            ) {
                                stand_in_changes = true;
                                break;
                            }
                        }
                    }
                    if stand_in_changes {
                        break;
                    }
                }
                if !stand_in_changes {
                    let quant_frame_bytes = self.quantized_pattern_frame_bytes();
                    if defer_pattern {
                        while !self.unresolved
                            && self.async_pattern.as_ref().is_some_and(|pool| {
                                let target = k.min(pool.max_frames_with_reserved(
                                    quant_frame_bytes,
                                    ready_pattern_bytes,
                                ));
                                pool.remaining_capacity_with_reserved(
                                    quant_frame_bytes,
                                    ready_pattern_bytes,
                                ) < target
                            })
                        {
                            let next = self.async_pattern.as_mut().and_then(
                                super::pattern_async::AsyncPatternBounds::take_next_blocking,
                            );
                            let Some(mut done) = next else {
                                break;
                            };
                            self.record_prescanned_clean_groups(&mut done);
                            ready_pattern_bytes = ready_pattern_bytes.saturating_add(
                                super::pattern_async::snapshots_luminance_bytes(&done.snapshots),
                            );
                            ready_pattern.push(done);
                        }
                    }
                    self.drain_completed_pattern_clean_groups();
                    let mut sim_vw: Vec<super::stages::VideoWide> = self
                        .photometries
                        .iter()
                        .map(super::stages::PhotometryStage::video_wide)
                        .collect();
                    let restart_stages: Vec<(bool, bool)> = self
                        .patterns
                        .iter()
                        .map(|stage| {
                            (
                                stage.stand_in.is_none() && stage.peer.is_some(),
                                stage.synced_with_peer,
                            )
                        })
                        .collect();
                    let max_submit = self
                        .async_pattern
                        .as_ref()
                        .map_or(0, |pool| {
                            pool.remaining_capacity_with_reserved(
                                quant_frame_bytes,
                                ready_pattern_bytes,
                            )
                        })
                        .min(k);
                    let mut batch_jobs: Vec<PreScanJob> = Vec::with_capacity(max_submit);
                    for f in 0..max_submit {
                        let fp = &plan.frames[f];
                        let rf = &reduced_frames[f];
                        for (pi, sim) in sim_vw.iter_mut().enumerate().take(2) {
                            sim.advance(rf.max_lum[pi], &rf.cutoff_min[pi]);
                        }
                        let timeline = self.timeline.get_or_insert_with(|| {
                            crate::pattern::Timeline::new(fp.timestamp.time_base)
                        });
                        timeline.push(fp.timestamp.pts);
                        let pattern_number = timeline.frames();
                        let q0 = remaining_lum_q[0].pop_front().expect("remaining lum_q 0");
                        let q1 = remaining_lum_q[1].pop_front().expect("remaining lum_q 1");
                        let frame_arc =
                            remaining_frames.pop_front().expect("remaining batch frame");
                        let bound_planes = [
                            crate::pattern::BoundPlane::Quantized {
                                q: q0,
                                frame: Arc::clone(&frame_arc),
                                photometer: Arc::clone(&self.photometries[0].photometer),
                                width,
                                height,
                            },
                            crate::pattern::BoundPlane::Quantized {
                                q: q1,
                                frame: frame_arc,
                                photometer: Arc::clone(&self.photometries[1].photometer),
                                width,
                                height,
                            },
                        ];
                        let snapshots: Vec<super::pattern_async::BoundStageSnapshot> = self
                            .patterns
                            .iter()
                            .map(|stage| {
                                let pi = stage.key.photometry;
                                let peer_agrees = stage.peer.is_some_and(|peer| {
                                    let peer_stage = &self.patterns[peer.index];
                                    !peer_stage.key.critical_difference.can_disagree_within(
                                        stage.key.critical_difference,
                                        sim_vw[pi].frame_min_at_or_above(peer.cutoff),
                                        rf.max_lum[pi],
                                    )
                                });
                                super::pattern_async::BoundStageSnapshot {
                                    photometry: pi,
                                    luminance: bound_planes[pi].clone(),
                                    block_ranges: Arc::clone(&block_arcs[pi][f]),
                                    range: (rf.min_lum[pi], rf.max_lum[pi]),
                                    repeated: rf.same_lum[pi],
                                    peer_index: peer_agrees.then(|| {
                                        stage.peer.expect("peer_agrees implies peer").index
                                    }),
                                }
                            })
                            .collect();
                        for (pi, bp) in bound_planes.into_iter().enumerate() {
                            self.photometries[pi].recycle_bound_plane(bp);
                        }
                        self.pattern_temporal.advance_block_changed(
                            pattern_number,
                            &rf.block_changed,
                            rf.all_same_code || (rf.same_lum[0] && rf.same_lum[1]),
                        );
                        let plans = self.build_prescan_plans(&snapshots);
                        let offered_end = fp
                            .next
                            .filter(|t| {
                                t.time_base == fp.timestamp.time_base && t.pts > fp.timestamp.pts
                            })
                            .map(|t| i128::from(t.pts));
                        let restart = self.ledger.as_ref().map(|_| {
                            Arc::new(super::replay::Restart {
                                photometries: sim_vw.clone(),
                                ever_non_grey: self.ever_non_grey,
                                stages: restart_stages.clone(),
                            })
                        });
                        let needs_empty_proof = self
                            .ledger
                            .as_ref()
                            .is_some_and(|l| l.needs_empty_proof_at(pattern_number));
                        let allow_sampled =
                            self.should_sample_pattern_with_override(fp.timestamp, fp.next, false);
                        let prefer_direct_compact = self.pattern_need_clean_checkpoint;
                        batch_jobs.push(PreScanJob {
                            number: pattern_number,
                            timestamp: fp.timestamp,
                            offered_end,
                            snapshots,
                            plans,
                            limits: Arc::clone(&area_limits),
                            pixels: frame_px,
                            restart,
                            needs_empty_proof,
                            allow_sampled,
                            prefer_direct_compact,
                        });
                        early_pattern_submitted += 1;
                    }
                    if !batch_jobs.is_empty()
                        && let Some(pool) = self.async_pattern.as_mut()
                    {
                        pool.submit_batch(batch_jobs);
                    }
                }
            }
        }

        // Zero-rollback L2-hot WCAG & Trace Phase 1b: filter `FinePattern` / `SynchronyGate` +
        // record into `C0` & `C2` in parallel L2-hot band passes overlapped with `RedCohorts`!
        let counting_for = self.countings_for();
        let wcag_p1b_cfg: Option<(
            usize,
            crate::flash::admission::FinePatternFilter,
            Window,
            AreaLimit,
        )> = if width.is_multiple_of(64)
            && crate::bands::BAND_ROWS == 16
            && plan.frames[k - 1]
                .number
                .saturating_sub(plan.frames[0].window_from)
                <= 48
        {
            self.countings.iter().enumerate().find_map(|(ci, st)| {
                if st.stand_in.is_some()
                    || st.detection != Detection::Luminance(plan.turns[0])
                    || !st.counter.is_spill_eligible()
                {
                    return None;
                }
                let super::counting::AdmissionRule::FinePattern(filter) = st.admission else {
                    return None;
                };
                if !filter.supports_word_filter() {
                    return None;
                }
                let mut win_area: Option<(Window, AreaLimit)> = None;
                for rule in &self.rules {
                    for ks in &rule.kinds {
                        if counting_for[ks.counting] != ci {
                            continue;
                        }
                        if ks.kind != crate::rule_set::FlashKind::Luminance
                            || !ks.cohorts.is_empty()
                            || rule.tier.is_some()
                            || rule.extended.iter().any(Option::is_some)
                            || rule.rule_set.luminance_flash.area_test() != AreaTest::FlashArea
                            || rule.rule_set.luminance_flash.transition_limit() != 6
                        {
                            return None;
                        }
                        let w = rule.window?;
                        let a = rule.rule_set.luminance_flash.area;
                        if let Some(prev) = win_area {
                            if prev != (w, a) {
                                return None;
                            }
                        } else {
                            win_area = Some((w, a));
                        }
                    }
                }
                win_area.map(|(w, a)| (ci, filter, w, a))
            })
        } else {
            None
        };

        let wcag_p1b_ready = if let Some((wci, filter, wcag_win, wcag_area)) = wcag_p1b_cfg {
            let can_bs = self.countings[wci].counter.can_enable_bitsliced();
            let hist_ok = can_bs
                || plan
                    .frames
                    .iter()
                    .all(|fp| fp.window_from == 1 || fp.hist_span >= 24);
            if hist_ok {
                self.countings[wci]
                    .enable_or_convert_bitsliced(&self.bands, plan.frames[0].window_from);
                self.countings[wci].counter.ensure_allocated(&self.bands);
                self.countings[wci]
                    .counter
                    .is_spill_ready()
                    .then_some((wci, filter, wcag_win, wcag_area))
            } else {
                None
            }
        } else {
            None
        };

        // Check preconditions for zero-serial Phase 1b WCAG Red (`C1`).
        let wcag_red_p1b_cfg: Option<(
            usize,
            usize,
            crate::flash::admission::FinePatternFilter,
            Window,
            AreaLimit,
        )> = if width.is_multiple_of(64)
            && crate::bands::BAND_ROWS == 16
            && plan.frames[k - 1]
                .number
                .saturating_sub(plan.frames[0].window_from)
                <= 48
        {
            self.countings.iter().enumerate().find_map(|(ci, st)| {
                let Detection::Red(ri) = st.detection else {
                    return None;
                };
                if st.stand_in.is_some()
                    || !plan.red_needs_sparse_dirs[ri]
                    || !st.counter.is_spill_eligible()
                    || st.merge_interval.is_some()
                    || wcag_p1b_ready.is_some_and(|(wci, ..)| wci == ci)
                {
                    return None;
                }
                let super::counting::AdmissionRule::FinePattern(filter) = st.admission else {
                    return None;
                };
                if !filter.supports_word_filter() {
                    return None;
                }
                let mut win_area: Option<(Window, AreaLimit)> = None;
                for rule in &self.rules {
                    for ks in &rule.kinds {
                        if counting_for[ks.counting] != ci {
                            continue;
                        }
                        if ks.kind != crate::rule_set::FlashKind::Red
                            || rule.tier.is_some()
                            || rule.extended.iter().any(Option::is_some)
                            || rule.rule_set.luminance_flash.area_test() != AreaTest::FlashArea
                            || rule.rule_set.luminance_flash.transition_limit() != 6
                        {
                            return None;
                        }
                        let w = rule.window?;
                        let a = rule.rule_set.luminance_flash.area;
                        if let Some(prev) = win_area {
                            if prev != (w, a) {
                                return None;
                            }
                        } else {
                            win_area = Some((w, a));
                        }
                    }
                }
                win_area.map(|(w, a)| (ci, ri, filter, w, a))
            })
        } else {
            None
        };

        let (wcag_red_p1b_ready, wcag_red_ri) =
            if let Some((wci, ri, filter, wcag_win, wcag_area)) = wcag_red_p1b_cfg {
                let can_bs = self.countings[wci].counter.can_enable_bitsliced();
                let hist_ok = can_bs
                    || plan
                        .frames
                        .iter()
                        .all(|fp| fp.window_from == 1 || fp.hist_span >= 24);
                if hist_ok {
                    self.countings[wci]
                        .enable_or_convert_bitsliced(&self.bands, plan.frames[0].window_from);
                    self.countings[wci].counter.ensure_allocated(&self.bands);
                    if self.countings[wci].counter.is_spill_ready() {
                        (Some((wci, filter, wcag_win, wcag_area)), Some(ri))
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            };

        // Check preconditions for zero-unpack L2-hot Trace C2 Phase 1b.
        let trace_p1b_cfg: Option<(usize, crate::rule_set::Interval, Window, AreaLimit)> =
            if width.is_multiple_of(64) && width <= 4096 && crate::bands::BAND_ROWS == 16 {
                self.countings.iter().enumerate().find_map(|(ci, st)| {
                    if st.stand_in.is_some()
                        || st.detection != Detection::Luminance(plan.joint[0])
                        || !st.counter.is_spill_eligible()
                        || st.transition_limit != 6
                        || st.counter.leading_edge_frames().is_some()
                        || wcag_p1b_ready.is_some_and(|(wci, ..)| wci == ci)
                    {
                        return None;
                    }
                    let super::counting::AdmissionRule::SynchronyGate {
                        within: gap,
                        window: gate_win,
                        limit: gate_limit,
                    } = st.admission
                    else {
                        return None;
                    };
                    st.sync_gate()?;
                    let mut found_rule = false;
                    for rule in &self.rules {
                        for ks in &rule.kinds {
                            if counting_for[ks.counting] != ci {
                                continue;
                            }
                            if ks.kind != crate::rule_set::FlashKind::Luminance
                            || !ks.cohorts.is_empty()
                            || rule.tier.is_some()
                            || rule.extended.iter().any(Option::is_some)
                            || rule.small_bursts.is_some()
                            || rule.rule_set.luminance_flash.area_test() != AreaTest::EachTransition
                            || rule.rule_set.luminance_flash.transition_limit() != 6
                            || rule.evaluated.iter().any(|ev| {
                                matches!(
                                    ev,
                                    crate::rule_set::LenientReading::LeadingEdgesFramesApart { .. }
                                )
                            })
                        {
                            return None;
                        }
                            found_rule = true;
                        }
                    }
                    found_rule.then_some((ci, gap, gate_win, gate_limit))
                })
            } else {
                None
            };

        // Check preconditions for zero-serial Phase 1b Trace Red (`C3`).
        let trace_red_p1b_cfg: Option<(
            usize,
            usize,
            crate::rule_set::Interval,
            Window,
            AreaLimit,
        )> = if width.is_multiple_of(64) && width <= 4096 && crate::bands::BAND_ROWS == 16 {
            self.countings.iter().enumerate().find_map(|(ci, st)| {
                let Detection::Red(ri) = st.detection else {
                    return None;
                };
                if st.stand_in.is_some()
                    || !plan.red_needs_sparse_dirs[ri]
                    || !st.counter.is_spill_eligible()
                    || st.transition_limit != 6
                    || st.counter.leading_edge_frames().is_some()
                    || wcag_p1b_ready.is_some_and(|(wci, ..)| wci == ci)
                    || wcag_red_p1b_ready.is_some_and(|(wci, ..)| wci == ci)
                    || trace_p1b_cfg.is_some_and(|(tci, ..)| tci == ci)
                {
                    return None;
                }
                let super::counting::AdmissionRule::SynchronyGate {
                    within: gap,
                    window: gate_win,
                    limit: gate_limit,
                } = st.admission
                else {
                    return None;
                };
                st.sync_gate()?;
                let mut found_rule = false;
                for rule in &self.rules {
                    for ks in &rule.kinds {
                        if counting_for[ks.counting] != ci {
                            continue;
                        }
                        if ks.kind != crate::rule_set::FlashKind::Red
                            || !ks.cohorts.is_empty()
                            || rule.tier.is_some()
                            || rule.extended.iter().any(Option::is_some)
                            || rule.small_bursts.is_some()
                            || rule.rule_set.luminance_flash.area_test() != AreaTest::EachTransition
                            || rule.rule_set.luminance_flash.transition_limit() != 6
                            || rule.evaluated.iter().any(|ev| {
                                matches!(
                                    ev,
                                    crate::rule_set::LenientReading::LeadingEdgesFramesApart { .. }
                                )
                            })
                        {
                            return None;
                        }
                        found_rule = true;
                    }
                }
                found_rule.then_some((ci, ri, gap, gate_win, gate_limit))
            })
        } else {
            None
        };

        let mut merge_froms: Vec<Vec<Option<FrameNumber>>> =
            vec![Vec::with_capacity(k); self.red_cohorts.len()];
        let mut trace_sync_froms: Vec<FrameNumber> = Vec::with_capacity(k);
        let mut trace_single_reject: Vec<bool> = Vec::with_capacity(k);
        let mut trace_merge_ok = true;
        let mut trace_red_sync_froms: Vec<FrameNumber> = Vec::with_capacity(k);
        let mut trace_red_single_reject: Vec<bool> = Vec::with_capacity(k);
        let mut trace_red_merge_ok = true;
        let mut clock_after = self.clock.clone();
        let need_sim_queries =
            !self.red_cohorts.is_empty() || trace_p1b_cfg.is_some() || trace_red_p1b_cfg.is_some();
        let trace_merge_iv = trace_p1b_cfg.and_then(|(tci, ..)| self.countings[tci].merge_interval);
        let trace_red_merge_iv =
            trace_red_p1b_cfg.and_then(|(tci, ..)| self.countings[tci].merge_interval);
        for (f, fp) in plan.frames.iter().enumerate() {
            let _ = clock_after.advance(fp.timestamp);
            if !need_sim_queries {
                continue;
            }
            for (c_idx, cohort) in self.red_cohorts.iter().enumerate() {
                merge_froms[c_idx].push(
                    cohort
                        .settings
                        .merge_interval
                        .map(|iv| clock_after.oldest_within(iv, Edge::Inside)),
                );
            }
            if let Some((_, gap, gate_win, gate_limit)) = trace_p1b_cfg {
                let sf = clock_after.oldest_within(gap, Edge::Inside);
                trace_sync_froms.push(sf);
                if let Some(iv) = trace_merge_iv {
                    let mf = clock_after.oldest_within(iv, Edge::Inside);
                    if mf != fp.number {
                        trace_merge_ok = false;
                    }
                }
                let next = fp.next.filter(|t| {
                    self.pass.uses_bounds()
                        && t.time_base == fp.timestamp.time_base
                        && t.pts > fp.timestamp.pts
                });
                let counts = trace_counts_frames[f];
                let rej = !trace_any_frames[f]
                    || (sf == fp.number
                        && next.is_some_and(|t| clock_after.is_longer_apart(fp.timestamp, t, gap))
                        && counts
                            .into_iter()
                            .all(|n| !gate_limit.is_exceeded(n as u64, gate_win.field_pixels())));
                trace_single_reject.push(rej);
            }
            if let Some((_, ri, gap, gate_win, gate_limit)) = trace_red_p1b_cfg {
                let sf = clock_after.oldest_within(gap, Edge::Inside);
                trace_red_sync_froms.push(sf);
                if let Some(iv) = trace_red_merge_iv {
                    let mf = clock_after.oldest_within(iv, Edge::Inside);
                    if mf != fp.number {
                        trace_red_merge_ok = false;
                    }
                }
                let next = fp.next.filter(|t| {
                    self.pass.uses_bounds()
                        && t.time_base == fp.timestamp.time_base
                        && t.pts > fp.timestamp.pts
                });
                let counts = reduced_frames[f].red_total_counts[ri];
                let empty = reduced_frames[f].sparse_reds_dirs[ri].is_empty();
                let rej = empty
                    || (sf == fp.number
                        && next.is_some_and(|t| clock_after.is_longer_apart(fp.timestamp, t, gap))
                        && counts
                            .into_iter()
                            .all(|n| !gate_limit.is_exceeded(n as u64, gate_win.field_pixels())));
                trace_red_single_reject.push(rej);
            }
        }

        let max_trace_decided = trace_sync_froms
            .last()
            .copied()
            .unwrap_or(0)
            .saturating_sub(1);
        let trace_p1b_ready =
            if trace_merge_ok && let Some((tci, _gap, gate_win, _gate_limit)) = trace_p1b_cfg {
                if let Some(gate) = self.countings[tci].sync_gate_mut() {
                    gate.pack_dense_frames(self.frame);
                }
                let can_bs = self.countings[tci].counter.can_enable_bitsliced();
                let longest_window = self.countings[tci].counter.longest_window_of_a_batch();
                let batch_hist_ok = can_bs
                    || plan
                        .frames
                        .iter()
                        .all(|fp| fp.window_from == 1 || fp.hist_span >= 24);
                let gate_ok = batch_hist_ok
                    && self.countings[tci].sync_gate().is_some_and(|gate| {
                        gate.all_packed_and_undecided(|num, arr| {
                            let span = num.saturating_sub(arr.window_from) as usize + 1;
                            arr.merge_from.is_none_or(|m| m == num)
                                && (1..=longest_window).contains(&span)
                                && (can_bs || arr.window_from == 1 || span >= 24)
                                && max_trace_decided.saturating_sub(arr.window_from) <= 48
                        })
                    });
                if gate_ok {
                    self.countings[tci]
                        .enable_or_convert_bitsliced(&self.bands, plan.frames[0].window_from);
                    let counter = &mut self.countings[tci].counter;
                    counter.ensure_allocated(&self.bands);
                    // Frames that waited in the gate are decided with those of this batch, so they
                    // can be more than a batch may have.
                    (counter.is_spill_ready() && counter.bit_slices_reach(max_trace_decided))
                        .then_some((tci, gate_win))
                } else {
                    None
                }
            } else {
                None
            };

        let max_trace_red_decided = trace_red_sync_froms
            .last()
            .copied()
            .unwrap_or(0)
            .saturating_sub(1);
        let (trace_red_p1b_ready, trace_red_ri) = if trace_red_merge_ok
            && let Some((tci, ri, _gap, gate_win, _gate_limit)) = trace_red_p1b_cfg
        {
            if let Some(gate) = self.countings[tci].sync_gate_mut() {
                gate.pack_dense_frames(self.frame);
            }
            let can_bs = self.countings[tci].counter.can_enable_bitsliced();
            let longest_window = self.countings[tci].counter.longest_window_of_a_batch();
            let batch_hist_ok = can_bs
                || plan
                    .frames
                    .iter()
                    .all(|fp| fp.window_from == 1 || fp.hist_span >= 24);
            let gate_ok = batch_hist_ok
                && self.countings[tci].sync_gate().is_some_and(|gate| {
                    gate.all_packed_and_undecided(|num, arr| {
                        let span = num.saturating_sub(arr.window_from) as usize + 1;
                        arr.merge_from.is_none_or(|m| m == num)
                            && (1..=longest_window).contains(&span)
                            && (can_bs || arr.window_from == 1 || span >= 24)
                            && max_trace_red_decided.saturating_sub(arr.window_from) <= 48
                    })
                });
            if gate_ok {
                self.countings[tci]
                    .enable_or_convert_bitsliced(&self.bands, plan.frames[0].window_from);
                let counter = &mut self.countings[tci].counter;
                counter.ensure_allocated(&self.bands);
                if counter.is_spill_ready() && counter.bit_slices_reach(max_trace_red_decided) {
                    (Some((tci, gate_win)), Some(ri))
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

        let wcag_red_sparse: Vec<SparseRedFrame> = if let Some(ri) = wcag_red_ri {
            let take_events = trace_red_ri != Some(ri);
            reduced_frames
                .iter_mut()
                .map(|rf| {
                    let ev = if take_events {
                        core::mem::take(&mut rf.sparse_reds_dirs[ri])
                    } else {
                        rf.sparse_reds_dirs[ri].clone()
                    };
                    (ev, rf.red_total_counts[ri])
                })
                .collect()
        } else {
            Vec::new()
        };
        let trace_red_sparse: Vec<SparseRedFrame> = if let Some(ri) = trace_red_ri {
            reduced_frames
                .iter_mut()
                .map(|rf| {
                    (
                        core::mem::take(&mut rf.sparse_reds_dirs[ri]),
                        rf.red_total_counts[ri],
                    )
                })
                .collect()
        } else {
            Vec::new()
        };

        let rec_plans: Vec<BandRecordPlan> =
            if wcag_p1b_ready.is_some() || wcag_red_p1b_ready.is_some() {
                plan.frames
                    .iter()
                    .map(|fp| BandRecordPlan::for_packed(fp.number, fp.window_from, fp.hist_span))
                    .collect()
            } else {
                Vec::new()
            };

        let wcag_p1b_ci: Option<usize> = wcag_p1b_ready.map(|(wci, _, _, _)| wci);
        let trace_p1b_ci: Option<usize> = trace_p1b_ready.map(|(tci, _)| tci);
        let trace_span_open_init = trace_p1b_ci.is_some_and(|tci| {
            self.rules
                .iter()
                .any(|r| r.has_open_span_for(tci, &counting_for))
        });
        let trace_red_span_open_init = trace_red_p1b_ready.is_some_and(|(tci, _)| {
            self.rules
                .iter()
                .any(|r| r.has_open_span_for(tci, &counting_for))
        });

        // `lum_tail_outs` was already pushed above, so `self.photometries[*].luminance` holds
        // exact `prev` & `older` `u32` planes for `p1(N+1)`. Overlap next Phase 1 whenever all
        // frames were early-submitted to Pattern and the pipeline is eligible.
        let can_overlap_next = early_pattern_submitted == k && self.can_pipeline_all6();

        // Build the deduplicated list of historical failure/tier/balance snapshot tasks using
        // `bpos_frame_stats` & `bpos_all_attached` already computed in parallel inside `run_all6_p1_parts`.
        // `sim_tier_needs_since` runs here AFTER `commit_all6_p2(N-1)` updated tier states.

        let mut sim_tier_needs_since: Vec<bool> = tier_metas
            .iter()
            .map(|tm| {
                self.rules[tm.rule_idx]
                    .tier
                    .as_ref()
                    .expect("tier")
                    .needs_since()
            })
            .collect();
        let mut fused_tasks: Vec<FusedSnapTask> = Vec::new();
        let mut tasks_by_frame: Vec<Vec<usize>> = (0..k).map(|_| Vec::new()).collect();
        let mut bounds_jobs: Vec<BoundsSnapJob> = Vec::new();
        let mut bounds_aliases: Vec<(usize, usize, bool, usize)> = Vec::new();
        let mut reuse_bounds_from_task: Vec<(usize, usize, bool, usize)> = Vec::new();
        let mut reuse_balance_pairs: Vec<(usize, usize, usize)> = Vec::new();
        let mut precomputed_all6: Vec<Vec<PrecomputedAll6Count>> = Vec::with_capacity(k);
        let near_bounds_needed: Vec<Vec<BoundsNeeded>> = plan
            .batch_counts
            .iter()
            .zip(&bpos_frame_stats)
            .map(|(&ci, stats)| {
                let frames: Vec<(FrameTime, [u64; 12])> = plan
                    .frames
                    .iter()
                    .zip(stats)
                    .map(|(fp, stat)| {
                        let at = FrameTime {
                            frame: fp.position,
                            timestamp: fp.timestamp,
                        };
                        (at, stat.hist_totals)
                    })
                    .collect();
                self.near_bounds_needed(ci, &counting_for, &frames)
            })
            .collect();
        for f in 0..k {
            let fp = &plan.frames[f];
            let number = fp.number;
            let is_last_f = f + 1 == k;
            let det_any_frame: [bool; 7] =
                core::array::from_fn(|di| reduced_frames[f].det_band_any[di].any());
            let frame_bounds_start = bounds_jobs.len();
            let frame_alias_start = bounds_aliases.len();

            let mut frame_pre = Vec::with_capacity(num_batch_counts);
            let mut has_balance_task = [false; 12];
            let mut saved_balanced: [Option<Option<crate::flash::balance::BalancedTransitions>>;
                12] = [None; 12];
            for (bpos, &ci) in plan.batch_counts.iter().enumerate() {
                let BposFrameStat {
                    hist_totals,
                    active_near,
                    active_fail,
                    paused_ub,
                    newest_pause,
                } = bpos_frame_stats[bpos][f];
                let raw_parent_ci = plan.twin_parent_pos[bpos].map(|ppos| plan.batch_counts[ppos]);
                let (eff_ci, eff_parent_ci) = if bpos_all_attached[bpos] {
                    (
                        raw_parent_ci.expect("all_attached implies twin parent"),
                        None,
                    )
                } else {
                    (ci, raw_parent_ci)
                };
                let mut near_area = reduced_frames[f].near_present[bpos]
                    .then_some(reduced_frames[f].near_totals[bpos]);
                let mut lazy_snap: Option<BatchOverSnap> = None;
                let mut balanced = None;
                if let Some(np) = plan.near_place[bpos]
                    && (is_last_f || plan.spill_ok)
                {
                    let needed = near_bounds_needed[bpos][f];
                    if needed != BoundsNeeded::Nothing {
                        if plan.spill_ok {
                            let job = BoundsSnapJob {
                                f,
                                bpos,
                                ci: eff_ci,
                                parent_ci: eff_parent_ci,
                                place: np,
                                target_frame: number,
                                target_wf: fp.window_from,
                                is_near: true,
                                needed,
                            };
                            if let Some(shared) =
                                add_bounds_job(&mut bounds_jobs, frame_bounds_start, job)
                            {
                                bounds_aliases.push((f, bpos, true, shared));
                            }
                            near_area = Some(FlashArea {
                                pixels: active_near,
                                bounds: None,
                                under: [0; 4],
                            });
                        } else {
                            if let Some(ppos) = plan.twin_parent_pos[bpos] {
                                let pi = plan.batch_counts[ppos];
                                let [child_stage, parent_stage] = self
                                    .countings
                                    .get_disjoint_mut([ci, pi])
                                    .expect("distinct twin stages");
                                for b in 0..num_bands {
                                    child_stage.counter.sync_twin_band_from(
                                        &parent_stage.counter,
                                        b,
                                        &child_stage.twin_detached[b],
                                        &self.bands,
                                    );
                                }
                            }
                            near_area =
                                Some(self.countings[ci].counter.flash_area_as_applied_cached(
                                    np + 1,
                                    fp.window_from,
                                    &self.bands,
                                ));
                        }
                    }
                }
                let want_lazy_or_last = is_last_f || (plan.spill_ok && plan.lazy_over_bpos[bpos]);
                if want_lazy_or_last {
                    let fp_place = plan.fail_place[bpos];
                    let breaks_a_limit = self.countings[ci].breaks_an_area_limit(active_fail);
                    if breaks_a_limit || self.countings[ci].is_large_in_view(active_fail) {
                        let ef = plan.edge_frames[bpos];
                        let wo_lb = active_fail.saturating_sub(paused_ub);
                        let wo_proven_exceeds = newest_pause < fp.window_from
                            || (!self.countings[ci].area_checks.is_empty()
                                && self.countings[ci]
                                    .area_checks
                                    .iter()
                                    .all(|&(limit, region)| limit.is_exceeded(wo_lb, region)));
                        if plan.spill_ok {
                            let need_bal_di = match batch_count_dets[bpos] {
                                Detection::Luminance(di) if breaks_a_limit && det_any_frame[di] => {
                                    Some(di)
                                }
                                _ => None,
                            };
                            let reuse_ppos = need_bal_di.and_then(|_di| {
                                plan.twin_parent_pos[bpos].filter(|&ppos| {
                                    has_balance_task[ppos]
                                        && plan.fail_place[ppos] == fp_place
                                        && bpos_all_attached[bpos]
                                })
                            });
                            // A warning of a flash that is only large in the view gives its pixels,
                            // which the histogram has, and the rectangle around them.
                            if !breaks_a_limit
                                || (ef.is_none()
                                    && bpos_to_tier[bpos].is_none()
                                    && wo_proven_exceeds)
                            {
                                let job = BoundsSnapJob {
                                    f,
                                    bpos,
                                    ci: eff_ci,
                                    parent_ci: eff_parent_ci,
                                    place: fp_place,
                                    target_frame: number,
                                    target_wf: fp.window_from,
                                    is_near: false,
                                    needed: BoundsNeeded::All,
                                };
                                if let Some(shared) =
                                    add_bounds_job(&mut bounds_jobs, frame_bounds_start, job)
                                {
                                    bounds_aliases.push((f, bpos, false, shared));
                                }
                                lazy_snap = Some(BatchOverSnap {
                                    area: FlashArea {
                                        pixels: active_fail,
                                        bounds: None,
                                        under: [0, wo_lb, 0, 0],
                                    },
                                    first_box_row: 0,
                                    box_counts: Vec::new(),
                                    tier: None,
                                });
                                if let Some(ppos) = reuse_ppos {
                                    reuse_balance_pairs.push((f, bpos, ppos));
                                    has_balance_task[bpos] = true;
                                } else if let Some(di) = need_bal_di {
                                    let real_ring = (0..=16)
                                        .take_while(|&p| {
                                            self.countings[ci].counter.hist_total_at(p).is_some()
                                        })
                                        .count();
                                    let idx = fused_tasks.len();
                                    fused_tasks.push(FusedSnapTask {
                                        f,
                                        bpos,
                                        ci: eff_ci,
                                        parent_ci: eff_parent_ci,
                                        ring: real_ring,
                                        place: fp_place,
                                        ef: None,
                                        tier: None,
                                        balance_di: Some(di),
                                        balance_only: true,
                                        target_frame: number,
                                        target_wf: fp.window_from,
                                    });
                                    tasks_by_frame[f].push(idx);
                                    has_balance_task[bpos] = true;
                                }
                            } else {
                                let tier_spec = bpos_to_tier[bpos].map(|ft_idx| {
                                    (
                                        ft_idx,
                                        tier_metas[ft_idx].fast_place,
                                        sim_tier_needs_since[ft_idx],
                                    )
                                });
                                let bal_di_for_task = if let Some(ppos) = reuse_ppos {
                                    reuse_balance_pairs.push((f, bpos, ppos));
                                    has_balance_task[bpos] = true;
                                    None
                                } else {
                                    if need_bal_di.is_some() {
                                        has_balance_task[bpos] = true;
                                    }
                                    need_bal_di
                                };
                                let real_ring = (0..=16)
                                    .take_while(|&p| {
                                        self.countings[ci].counter.hist_total_at(p).is_some()
                                    })
                                    .count();
                                let idx = fused_tasks.len();
                                fused_tasks.push(FusedSnapTask {
                                    f,
                                    bpos,
                                    ci: eff_ci,
                                    parent_ci: eff_parent_ci,
                                    ring: real_ring,
                                    place: fp_place,
                                    ef,
                                    tier: tier_spec,
                                    balance_di: bal_di_for_task,
                                    balance_only: false,
                                    target_frame: number,
                                    target_wf: fp.window_from,
                                });
                                tasks_by_frame[f].push(idx);
                            }
                        } else {
                            // Non-spill fallback (`!plan.spill_ok && is_last_f`).
                            let tier_arg = bpos_to_tier[bpos].map(|ft_idx| {
                                let tmeta = &tier_metas[ft_idx];
                                let tier_state =
                                    self.rules[tmeta.rule_idx].tier.as_mut().expect("tier");
                                tier_state.strengths.ensure_dense_synced();
                                let slots = tier_state.strengths.strong.as_slice();
                                (
                                    tmeta.fast_place,
                                    slots,
                                    number,
                                    sim_tier_needs_since[ft_idx],
                                )
                            });
                            if let Some(pi) = raw_parent_ci {
                                let [child_stage, parent_stage] = self
                                    .countings
                                    .get_disjoint_mut([ci, pi])
                                    .expect("distinct twin stages");
                                lazy_snap = child_stage.counter.over_snapshot_parallel(
                                    Some((&mut parent_stage.counter, &child_stage.twin_detached)),
                                    fp_place,
                                    tier_arg,
                                    fp.window_from,
                                    &self.bands,
                                );
                            } else {
                                lazy_snap = self.countings[ci].counter.over_snapshot_parallel(
                                    None,
                                    fp_place,
                                    tier_arg,
                                    fp.window_from,
                                    &self.bands,
                                );
                            }
                            if lazy_snap.is_some()
                                && let Detection::Luminance(di) = batch_count_dets[bpos]
                                && det_any_frame[di]
                            {
                                let reused = plan.twin_parent_pos[bpos].and_then(|ppos| {
                                    (batch_count_dets[ppos] == Detection::Luminance(di)
                                        && plan.fail_place[ppos] == fp_place
                                        && bpos_all_attached[bpos])
                                        .then(|| saved_balanced[ppos])
                                        .flatten()
                                });
                                balanced = if let Some(prev_b) = reused {
                                    prev_b
                                } else {
                                    let packed_src: &[Option<PackedBandBits>] =
                                        if di == plan.turns[0] {
                                            wcag_packed_all_frames[f].as_slice()
                                        } else {
                                            reduced_frames[f].packed_last_lum_all[di].as_slice()
                                        };
                                    if let Some(pi) = raw_parent_ci {
                                        let child_stage = &self.countings[ci];
                                        let parent_stage = &self.countings[pi];
                                        self.boxes.measure_packed_at_frame(
                                            &child_stage.counter,
                                            Some((
                                                &parent_stage.counter,
                                                &child_stage.twin_detached,
                                            )),
                                            fp_place,
                                            number,
                                            fp.window_from,
                                            packed_src,
                                            None,
                                            &self.bands,
                                        )
                                    } else {
                                        self.boxes.measure_packed_at_frame(
                                            &self.countings[ci].counter,
                                            None,
                                            fp_place,
                                            number,
                                            fp.window_from,
                                            packed_src,
                                            None,
                                            &self.bands,
                                        )
                                    }
                                };
                                saved_balanced[bpos] = Some(balanced);
                            }
                        }
                    }
                }
                let mut red_overlap = RedOverlap::None;
                if let Some(ft_idx) = bpos_to_tier[bpos] {
                    let rule = &self.rules[tier_metas[ft_idx].rule_idx];
                    let fail_runs = rule.runs_over_the_flash_limit();
                    let over_limit = rule
                        .rule_set
                        .luminance_flash
                        .area
                        .is_exceeded(hist_totals[fail_runs - 1], frame_px);
                    if over_limit {
                        red_overlap = reduced_frames[f].red_overlap[bpos];
                        let wo_lb = active_fail.saturating_sub(paused_ub);
                        let wo_proven_over = newest_pause < fp.window_from
                            || rule
                                .rule_set
                                .luminance_flash
                                .area
                                .is_exceeded(wo_lb, frame_px);
                        if !wo_proven_over {
                            sim_tier_needs_since[ft_idx] = true;
                        }
                    } else {
                        sim_tier_needs_since[ft_idx] = true;
                    }
                }
                let mut over_from_p1 = reduced_frames[f].over_totals[bpos].take();
                if !is_last_f
                    && let Some(snap) = over_from_p1.as_ref()
                    && !snap.box_counts.is_empty()
                {
                    balanced = self.boxes.finalize(&snap.box_counts);
                }
                let over_snap = lazy_snap.or_else(|| over_from_p1.take());
                let slices = self.countings[ci].counter.is_bitsliced();
                let needs_tally = self.rules.iter().any(|rule| {
                    rule.needs_tally(ci, &counting_for, &hist_totals, frame_px, slices)
                });
                // The plan ends a batch before its counters can lose a start
                // that a tally needs, and `p1(N+1)` may overwrite the oldest
                // ones.
                let tallied = needs_tally.then(|| {
                    let mut tally = core::mem::take(&mut self.countings[ci].run_tally);
                    tally.drop_before(number);
                    let stage = &self.countings[ci];
                    let parent = raw_parent_ci
                        .map(|pi| (&self.countings[pi].counter, stage.twin_detached.as_slice()));
                    tally.advance(
                        &stage.counter,
                        parent,
                        number,
                        fp.window_from,
                        None,
                        stage.tallied_from(),
                        &self.bands,
                    );
                    let tallied = tally.pixels_per_count();
                    self.countings[ci].run_tally = tally;
                    tallied
                });
                frame_pre.push(PrecomputedAll6Count {
                    hist_totals,
                    near_area,
                    over_snap,
                    balanced,
                    red_overlap,
                    tallied,
                });
            }

            // Frame-local task folding & bounds deduplication (`plan.spill_ok == true`):
            // 1) Fold any `balance_only` task into a full `!balance_only` task sharing `(ci, parent_ci, place)`
            //    and matching detection (e.g., ITU-R balance folded into attached NHK tier scan).
            if tasks_by_frame[f].len() >= 2 {
                let mut kept: Vec<usize> = Vec::with_capacity(tasks_by_frame[f].len());
                let cur_list = core::mem::take(&mut tasks_by_frame[f]);
                for &t_idx in &cur_list {
                    let t_bal_only = fused_tasks[t_idx].balance_only;
                    let t_bal_di = fused_tasks[t_idx].balance_di;
                    let t_bpos = fused_tasks[t_idx].bpos;
                    let t_ci = fused_tasks[t_idx].ci;
                    let t_parent = fused_tasks[t_idx].parent_ci;
                    let t_place = fused_tasks[t_idx].place;
                    if t_bal_only
                        && let Some(di) = t_bal_di
                        && let Some(&full_idx) = cur_list.iter().find(|&&other| {
                            let ot = &fused_tasks[other];
                            !ot.balance_only
                                && ot.ci == t_ci
                                && ot.parent_ci == t_parent
                                && ot.place == t_place
                                && batch_count_dets[ot.bpos] == batch_count_dets[t_bpos]
                                && (ot.balance_di.is_none() || ot.balance_di == Some(di))
                        })
                    {
                        let full_bpos = fused_tasks[full_idx].bpos;
                        if fused_tasks[full_idx].balance_di.is_none() {
                            fused_tasks[full_idx].balance_di = Some(di);
                            reuse_balance_pairs
                                .retain(|&(pf, dst, _)| !(pf == f && dst == full_bpos));
                        }
                        for (pf, _dst, src) in &mut reuse_balance_pairs {
                            if *pf == f && *src == t_bpos {
                                *src = full_bpos;
                            }
                        }
                        reuse_balance_pairs.push((f, t_bpos, full_bpos));
                    } else {
                        kept.push(t_idx);
                    }
                }
                // Order `!balance_only` with `ef.is_some()` first so sibling tasks reuse `area`/`box_counts`.
                kept.sort_unstable_by_key(|&idx| {
                    let t = &fused_tasks[idx];
                    (t.balance_only, t.ef.is_none(), t.tier.is_none())
                });
                tasks_by_frame[f] = kept;
            }
            // 2) Eliminate `BoundsSnapJob`s covered by a full `!balance_only` task on the exact same
            //    `(ci, parent_ci, place)` (reuses `snap.area.bounds` for free!).
            if bounds_jobs.len() > frame_bounds_start && !tasks_by_frame[f].is_empty() {
                let n_frame_bounds = bounds_jobs.len() - frame_bounds_start;
                let mut remap: Vec<Result<usize, usize>> = Vec::with_capacity(n_frame_bounds);
                let mut write_idx = frame_bounds_start;
                for read_rel in 0..n_frame_bounds {
                    let read_idx = frame_bounds_start + read_rel;
                    let job = &bounds_jobs[read_idx];
                    if let Some(&src_t_idx) = tasks_by_frame[f].iter().find(|&&t_idx| {
                        let t = &fused_tasks[t_idx];
                        !t.balance_only
                            && t.ci == job.ci
                            && t.parent_ci == job.parent_ci
                            && t.place == job.place
                    }) {
                        reuse_bounds_from_task.push((job.f, job.bpos, job.is_near, src_t_idx));
                        remap.push(Err(src_t_idx));
                    } else {
                        if write_idx != read_idx {
                            bounds_jobs.swap(write_idx, read_idx);
                        }
                        remap.push(Ok(write_idx));
                        write_idx += 1;
                    }
                }
                bounds_jobs.truncate(write_idx);
                if write_idx < frame_bounds_start + n_frame_bounds {
                    let mut kept_aliases: Vec<(usize, usize, bool, usize)> = Vec::new();
                    for (af, abpos, ais_near, src_idx) in bounds_aliases.drain(frame_alias_start..)
                    {
                        match remap[src_idx - frame_bounds_start] {
                            Ok(new_idx) => kept_aliases.push((af, abpos, ais_near, new_idx)),
                            Err(src_t_idx) => {
                                reuse_bounds_from_task.push((af, abpos, ais_near, src_t_idx));
                            }
                        }
                    }
                    bounds_aliases.extend(kept_aliases);
                }
            }
            precomputed_all6.push(frame_pre);
        }

        #[cfg(test)]
        {
            let in_phase_1 = plan.need_over_area.iter().flatten();
            let later = fused_tasks.iter().filter(|task| !task.balance_only);
            self.whole_snapshots_asked_for +=
                in_phase_1.filter(|&&asked| asked).count() + later.count();
            let in_part = |job: &&BoundsSnapJob| matches!(job.needed, BoundsNeeded::Outside(_));
            self.bounds_asked_for_in_part += bounds_jobs.iter().filter(in_part).count();
        }
        let fused_snaps =
            (!fused_tasks.is_empty() || !bounds_jobs.is_empty()).then_some(All6FusedSnapsPlan {
                tasks: fused_tasks,
                tasks_by_frame,
                bounds_jobs,
                bounds_aliases,
                reuse_bounds_from_task,
                reuse_balance_pairs,
                band_tier_undo,
                wcag_di,
            });

        let frames_after = self.frames + k as u64;
        let offered_end_after = plan.frames[k - 1].next;
        let pre_prev_band_red_after = [
            reduced_frames[k - 1].band_red[0].to_vec(),
            reduced_frames[k - 1].band_red[1].to_vec(),
        ];
        let pre_older_band_red_after = if k >= 2 {
            [
                reduced_frames[k - 2].band_red[0].to_vec(),
                reduced_frames[k - 2].band_red[1].to_vec(),
            ]
        } else {
            let prev_num = u32::try_from(self.frames).expect("frame count fits u32");
            core::array::from_fn(|pi| {
                self.photometries[pi]
                    .summaries
                    .iter()
                    .find(|s| s.number == prev_num && s.band_any_red_own.len() == num_bands)
                    .map_or_else(|| vec![true; num_bands], |s| s.band_any_red_own.clone())
            })
        };

        let _ = (wcag_p1b_ci, trace_p1b_ci, box_cols);
        All6PreparedP1b {
            plan,
            tier_metas,
            scene_metas,
            counting_for,
            reduced_frames,
            remaining_lum_q,
            remaining_frames,
            block_arcs,
            can_overlap_next,
            early_pattern_submitted,
            wcag_packed_all_frames,
            wcag_gradual_all_frames,
            wcag_both_dirs_frames,
            wcag_any_frames,
            trace_packed_all_frames,
            trace_counts_frames,
            all_sparse_cohorts,
            ready_pattern,
            merge_froms,
            trace_sync_froms,
            trace_single_reject,
            wcag_p1b_ready,
            wcag_red_p1b_ready,
            wcag_red_sparse,
            trace_p1b_ready,
            trace_red_p1b_ready,
            trace_red_sparse,
            trace_red_sync_froms,
            trace_red_single_reject,
            rec_plans,
            trace_span_open_init,
            trace_red_span_open_init,
            precomputed_all6,
            fused_snaps,
            clock_after,
            frames_after,
            offered_end_after,
            pre_prev_band_red_after,
            pre_older_band_red_after,
        }
    }

    /// Executes Phase 1b (`RedCohorts`, `WCAG`, `Trace`) for batch `N`, optionally overlapped
    /// across all 24 cores via `bands.join` with Phase 1 (`run_all6_p1_parts`) for batch `N+1`
    /// and in-memory pattern window replay (`use_window_parts`).
    #[expect(
        clippy::too_many_lines,
        reason = "overlaps Phase 1b of batch N, Phase 1 of batch N+1, and pattern window replay on disjoint Analyzer borrows"
    )]
    pub(super) fn run_all6_p1b_and_next_p1(
        &mut self,
        prep: &mut All6PreparedP1b,
        next: Option<NextAll6Batch<'_>>,
        window: Option<&super::parallel::ReplayWindow>,
    ) -> All6P1bAndNextOut {
        let wcag_p1b_ci = prep.wcag_p1b_ready.map(|(wci, _, _, _)| wci);
        let wcag_red_p1b_ci = prep.wcag_red_p1b_ready.map(|(wci, _, _, _)| wci);
        let trace_p1b_ci = prep.trace_p1b_ready.map(|(tci, _)| tci);
        let trace_red_p1b_ci = prep.trace_red_p1b_ready.map(|(tci, _)| tci);
        let ready_pattern = core::mem::take(&mut prep.ready_pattern);
        let fused_snaps = prep.fused_snaps.take();
        let pat_limits = if ready_pattern.is_empty() {
            Vec::new()
        } else {
            self.pattern_area_limits()
        };
        let pat_can_probe = !ready_pattern.is_empty() && self.pattern_can_probe_rules();
        let sync_window = if self.use_async_window() {
            None
        } else {
            window.filter(|w| w.budget > 0 && !w.pictures.is_empty())
        };
        let photo_arcs: Vec<Arc<crate::photometry::Photometer>> = if sync_window.is_some() {
            self.photometries
                .iter()
                .map(|p| Arc::clone(&p.photometer))
                .collect()
        } else {
            Vec::new()
        };
        let frames_committed = self.frames;
        let next_static_tables = next
            .as_ref()
            .map(|(_, next_plan)| self.get_or_init_all6_static(&next_plan.share_pairs));
        let (p1b_out, next_raw, recycled_planes, win_replayed, fused_results) =
            if let Some((next_batch, next_plan)) = next {
                let static_tables = next_static_tables.expect("built for Some(next)");
                for &ci in &next_plan.batch_counts {
                    let was_bs = self.countings[ci].counter.is_bitsliced();
                    self.countings[ci]
                        .enable_or_convert_bitsliced(&self.bands, next_plan.frames[0].window_from);
                    self.countings[ci].counter.ensure_allocated(&self.bands);
                    debug_assert!(
                        !self.countings[ci].counter.is_bitsliced()
                            || self.countings[ci]
                                .counter
                                .bit_slices_reach(next_plan.last_number())
                    );
                    if !was_bs
                        && self.countings[ci].counter.is_bitsliced()
                        && let Some(pi) = self.countings[ci].twin_parent
                    {
                        let [parent, child] = self
                            .countings
                            .get_disjoint_mut([pi, ci])
                            .expect("distinct parent and child");
                        if parent.counter.is_bitsliced() {
                            child.counter.recompute_bs_hist_totals(Some((
                                &parent.counter,
                                &child.twin_detached,
                            )));
                        }
                    }
                }
                let counting_for_next = self.countings_for();
                let mut ci_to_batch_next: Vec<Option<usize>> = vec![None; self.countings.len()];
                for (bpos, &ci) in next_plan.batch_counts.iter().enumerate() {
                    ci_to_batch_next[ci] = Some(bpos);
                }
                let mut p1_countings: Vec<&mut super::counting::CountingStage> =
                    Vec::with_capacity(next_plan.batch_counts.len());
                let mut ci_to_p1: Vec<Option<usize>> = vec![None; self.countings.len()];
                let mut wcag_stage_ref: Option<&mut super::counting::CountingStage> = None;
                let mut wcag_red_stage_ref: Option<&mut super::counting::CountingStage> = None;
                let mut trace_stage_ref: Option<&mut super::counting::CountingStage> = None;
                let mut trace_red_stage_ref: Option<&mut super::counting::CountingStage> = None;
                for (ci, st) in self.countings.iter_mut().enumerate() {
                    if ci_to_batch_next[ci].is_some() {
                        ci_to_p1[ci] = Some(p1_countings.len());
                        p1_countings.push(st);
                    } else if wcag_p1b_ci == Some(ci) {
                        wcag_stage_ref = Some(st);
                    } else if wcag_red_p1b_ci == Some(ci) {
                        wcag_red_stage_ref = Some(st);
                    } else if trace_p1b_ci == Some(ci) {
                        trace_stage_ref = Some(st);
                    } else if trace_red_p1b_ci == Some(ci) {
                        trace_red_stage_ref = Some(st);
                    }
                }
                let wcag_stage_opt = prep.wcag_p1b_ready.map(|(_, filter, win, area)| {
                    (wcag_stage_ref.expect("wcag stage"), filter, win, area)
                });
                let wcag_red_stage_opt = prep.wcag_red_p1b_ready.map(|(_, filter, win, area)| {
                    (
                        wcag_red_stage_ref.expect("wcag red stage"),
                        filter,
                        win,
                        area,
                    )
                });
                let trace_stage_opt = prep
                    .trace_p1b_ready
                    .map(|(_, win)| (trace_stage_ref.expect("trace stage"), win));
                let trace_red_stage_opt = prep
                    .trace_red_p1b_ready
                    .map(|(_, win)| (trace_red_stage_ref.expect("trace red stage"), win));
                let bands_arc = Arc::clone(&self.bands);
                let bands = &*bands_arc;
                let frame_size = self.frame;
                let format = self.format;
                let gate_val = self.gate;
                let boxes_val = self.boxes;
                let prev_num_next = u32::try_from(prep.frames_after).expect("frame count fits u32");
                let prev_frame_next = self
                    .last_batch_frame
                    .as_ref()
                    .filter(|(n, _)| *n == prev_num_next)
                    .map(|(_, f)| f.as_ref());
                let next_last_frame = next_batch
                    .last()
                    .zip(next_plan.frames.last())
                    .map(|((f, _), fp)| (fp.number, Arc::clone(f)));
                let pre_prev_red = &prep.pre_prev_band_red_after;
                let pre_older_red = &prep.pre_older_band_red_after;
                let cohorts_mut = &mut self.red_cohorts;
                let code_values = &mut self.code_values;
                let photometries = &mut self.photometries;
                let detections = &mut self.detections;
                let red_detections = &mut self.red_detections;
                let tier_red = &mut self.tier_red;
                let rules = &mut self.rules;
                let packed_u64_pool = &mut self.packed_u64_pool;
                let samples_ref = self.samples.as_deref();
                let sample_photo_read: [bool; 2] = core::array::from_fn(|pi| {
                    self.lit_areas.iter().any(|area| area.photometry == pi)
                });
                let patterns_mut = &mut self.patterns;
                let pattern_staging_mut = &mut self.pattern_staging;
                let need_clean_mut = &mut self.pattern_need_clean_checkpoint;
                let ledger_mut = self.ledger.as_deref_mut();
                let timeline_ref = self.timeline.as_ref();
                let trace_packed_mut = if trace_stage_opt.is_some() {
                    core::mem::take(&mut prep.trace_packed_all_frames)
                } else {
                    Vec::new()
                };
                let wcag_red_sparse_ref = &prep.wcag_red_sparse;
                let trace_red_sparse_ref = &prep.trace_red_sparse;
                let trace_red_sync_ref = &prep.trace_red_sync_froms;
                let trace_red_rej_ref = &prep.trace_red_single_reject;
                let trace_red_span_open_init = prep.trace_red_span_open_init;
                let plan_frames = &prep.plan.frames;
                let sparse_ref = &prep.all_sparse_cohorts;
                let merge_ref = &prep.merge_froms;
                let packed_ref = &prep.wcag_packed_all_frames;
                let gradual_ref = &prep.wcag_gradual_all_frames;
                let both_ref = &prep.wcag_both_dirs_frames;
                let any_ref = &prep.wcag_any_frames;
                let rec_plans_ref = &prep.rec_plans;
                let trace_sync_ref = &prep.trace_sync_froms;
                let trace_rej_ref = &prep.trace_single_reject;
                let trace_counts_ref = &prep.trace_counts_frames;
                let trace_span_open_init = prep.trace_span_open_init;
                let tier_metas_ref = &prep.tier_metas;
                let reduced_ref = &prep.reduced_frames;

                let ((fused_out, next_raw), ((recycled, win_replayed), p1b_out)) = bands.join(
                    || {
                        let fused_ctx = fused_snaps.as_ref().map(|fs| All6FusedSnapsContext {
                            fs,
                            k_prev: plan_frames.len(),
                            ci_to_p1: &ci_to_p1,
                            tier_metas_prev: tier_metas_ref,
                            wcag_packed_ref: packed_ref,
                            reduced_ref,
                        });
                        let (raw_next, fused_res) = run_all6_p1_parts(
                            bands,
                            frame_size,
                            boxes_val,
                            &static_tables,
                            code_values,
                            photometries,
                            detections,
                            red_detections,
                            tier_red,
                            &mut p1_countings,
                            rules,
                            packed_u64_pool,
                            samples_ref,
                            sample_photo_read,
                            &counting_for_next,
                            &ci_to_batch_next,
                            prev_num_next,
                            prev_frame_next,
                            Some((pre_prev_red, pre_older_red)),
                            fused_ctx,
                            next_batch,
                            next_plan,
                        );
                        let fused_out = fused_snaps.zip(fused_res);
                        (fused_out, raw_next)
                    },
                    || {
                        let run_window_work =
                            sync_window.is_some() && ledger_mut.is_some() && timeline_ref.is_some();
                        if ready_pattern.is_empty() && !run_window_work {
                            let out = run_all6_p1b_parts(
                                bands,
                                frame_size,
                                gate_val,
                                boxes_val,
                                plan_frames,
                                sparse_ref,
                                merge_ref,
                                cohorts_mut,
                                wcag_stage_opt,
                                wcag_red_stage_opt,
                                trace_stage_opt,
                                trace_red_stage_opt,
                                packed_ref,
                                gradual_ref,
                                both_ref,
                                any_ref,
                                wcag_red_sparse_ref,
                                rec_plans_ref,
                                trace_sync_ref,
                                trace_rej_ref,
                                trace_counts_ref,
                                trace_packed_mut,
                                trace_span_open_init,
                                trace_red_sparse_ref,
                                trace_red_sync_ref,
                                trace_red_rej_ref,
                                trace_red_span_open_init,
                            );
                            ((Vec::new(), None), out)
                        } else {
                            let ledger =
                                ledger_mut.expect("deferred ready_pattern/window requires ledger");
                            let timeline = timeline_ref.expect("timeline holds submitted frames");
                            bands.join(
                                || {
                                    let recycled = if ready_pattern.is_empty() {
                                        Vec::new()
                                    } else {
                                        super::apply_prescanned_pattern_parts(
                                            ready_pattern,
                                            patterns_mut,
                                            pattern_staging_mut,
                                            need_clean_mut,
                                            ledger,
                                            timeline,
                                            format,
                                            frame_size,
                                            gate_val,
                                            bands,
                                            &pat_limits,
                                            pat_can_probe,
                                        )
                                    };
                                    let win_rep = if let Some(w) = sync_window
                                        && (w.near_eviction() || ledger.has_stretches())
                                    {
                                        super::replay::use_window_parts(
                                            ledger,
                                            timeline,
                                            patterns_mut,
                                            &photo_arcs,
                                            format,
                                            &bands_arc,
                                            frames_committed,
                                            &w.pictures,
                                            w.near_eviction(),
                                        )
                                    } else {
                                        None
                                    };
                                    (recycled, win_rep)
                                },
                                || {
                                    run_all6_p1b_parts(
                                        bands,
                                        frame_size,
                                        gate_val,
                                        boxes_val,
                                        plan_frames,
                                        sparse_ref,
                                        merge_ref,
                                        cohorts_mut,
                                        wcag_stage_opt,
                                        wcag_red_stage_opt,
                                        trace_stage_opt,
                                        trace_red_stage_opt,
                                        packed_ref,
                                        gradual_ref,
                                        both_ref,
                                        any_ref,
                                        wcag_red_sparse_ref,
                                        rec_plans_ref,
                                        trace_sync_ref,
                                        trace_rej_ref,
                                        trace_counts_ref,
                                        trace_packed_mut,
                                        trace_span_open_init,
                                        trace_red_sparse_ref,
                                        trace_red_sync_ref,
                                        trace_red_rej_ref,
                                        trace_red_span_open_init,
                                    )
                                },
                            )
                        }
                    },
                );
                self.last_batch_frame = next_last_frame;
                (p1b_out, Some(next_raw), recycled, win_replayed, fused_out)
            } else {
                let mut p1_countings: Vec<&mut super::counting::CountingStage> =
                    Vec::with_capacity(self.countings.len());
                let mut ci_to_p1: Vec<Option<usize>> = vec![None; self.countings.len()];
                let mut wcag_stage_ref: Option<&mut super::counting::CountingStage> = None;
                let mut wcag_red_stage_ref: Option<&mut super::counting::CountingStage> = None;
                let mut trace_stage_ref: Option<&mut super::counting::CountingStage> = None;
                let mut trace_red_stage_ref: Option<&mut super::counting::CountingStage> = None;
                for (ci, st) in self.countings.iter_mut().enumerate() {
                    if wcag_p1b_ci == Some(ci) {
                        wcag_stage_ref = Some(st);
                    } else if wcag_red_p1b_ci == Some(ci) {
                        wcag_red_stage_ref = Some(st);
                    } else if trace_p1b_ci == Some(ci) {
                        trace_stage_ref = Some(st);
                    } else if trace_red_p1b_ci == Some(ci) {
                        trace_red_stage_ref = Some(st);
                    } else {
                        ci_to_p1[ci] = Some(p1_countings.len());
                        p1_countings.push(st);
                    }
                }
                let wcag_stage_opt = prep.wcag_p1b_ready.map(|(_, filter, win, area)| {
                    (wcag_stage_ref.expect("wcag stage"), filter, win, area)
                });
                let wcag_red_stage_opt = prep.wcag_red_p1b_ready.map(|(_, filter, win, area)| {
                    (
                        wcag_red_stage_ref.expect("wcag red stage"),
                        filter,
                        win,
                        area,
                    )
                });
                let trace_stage_opt = prep
                    .trace_p1b_ready
                    .map(|(_, win)| (trace_stage_ref.expect("trace stage"), win));
                let trace_red_stage_opt = prep
                    .trace_red_p1b_ready
                    .map(|(_, win)| (trace_red_stage_ref.expect("trace red stage"), win));
                let trace_packed_mut = if trace_stage_opt.is_some() {
                    core::mem::take(&mut prep.trace_packed_all_frames)
                } else {
                    Vec::new()
                };
                let bands_arc = Arc::clone(&self.bands);
                let bands = &*bands_arc;
                let frame_size = self.frame;
                let format = self.format;
                let gate_val = self.gate;
                let boxes_val = self.boxes;
                let cohorts_mut = &mut self.red_cohorts;
                let rules = &mut self.rules;
                let tier_metas_ref = &prep.tier_metas;
                let packed_ref = &prep.wcag_packed_all_frames;
                let reduced_ref = &prep.reduced_frames;
                let k_cur = prep.plan.frames.len();
                let ((p1b_out, recycled), fused_out) = bands.join(
                    || {
                        if ready_pattern.is_empty() {
                            let out = run_all6_p1b_parts(
                                bands,
                                frame_size,
                                gate_val,
                                boxes_val,
                                &prep.plan.frames,
                                &prep.all_sparse_cohorts,
                                &prep.merge_froms,
                                cohorts_mut,
                                wcag_stage_opt,
                                wcag_red_stage_opt,
                                trace_stage_opt,
                                trace_red_stage_opt,
                                packed_ref,
                                &prep.wcag_gradual_all_frames,
                                &prep.wcag_both_dirs_frames,
                                &prep.wcag_any_frames,
                                &prep.wcag_red_sparse,
                                &prep.rec_plans,
                                &prep.trace_sync_froms,
                                &prep.trace_single_reject,
                                &prep.trace_counts_frames,
                                trace_packed_mut,
                                prep.trace_span_open_init,
                                &prep.trace_red_sparse,
                                &prep.trace_red_sync_froms,
                                &prep.trace_red_single_reject,
                                prep.trace_red_span_open_init,
                            );
                            (out, Vec::new())
                        } else {
                            let patterns_mut = &mut self.patterns;
                            let pattern_staging_mut = &mut self.pattern_staging;
                            let need_clean_mut = &mut self.pattern_need_clean_checkpoint;
                            let ledger = self
                                .ledger
                                .as_deref_mut()
                                .expect("deferred ready_pattern requires ledger");
                            let timeline = self
                                .timeline
                                .as_ref()
                                .expect("timeline holds submitted frames");
                            bands.join(
                                || {
                                    run_all6_p1b_parts(
                                        bands,
                                        frame_size,
                                        gate_val,
                                        boxes_val,
                                        &prep.plan.frames,
                                        &prep.all_sparse_cohorts,
                                        &prep.merge_froms,
                                        cohorts_mut,
                                        wcag_stage_opt,
                                        wcag_red_stage_opt,
                                        trace_stage_opt,
                                        trace_red_stage_opt,
                                        packed_ref,
                                        &prep.wcag_gradual_all_frames,
                                        &prep.wcag_both_dirs_frames,
                                        &prep.wcag_any_frames,
                                        &prep.wcag_red_sparse,
                                        &prep.rec_plans,
                                        &prep.trace_sync_froms,
                                        &prep.trace_single_reject,
                                        &prep.trace_counts_frames,
                                        trace_packed_mut,
                                        prep.trace_span_open_init,
                                        &prep.trace_red_sparse,
                                        &prep.trace_red_sync_froms,
                                        &prep.trace_red_single_reject,
                                        prep.trace_red_span_open_init,
                                    )
                                },
                                || {
                                    super::apply_prescanned_pattern_parts(
                                        ready_pattern,
                                        patterns_mut,
                                        pattern_staging_mut,
                                        need_clean_mut,
                                        ledger,
                                        timeline,
                                        format,
                                        frame_size,
                                        gate_val,
                                        bands,
                                        &pat_limits,
                                        pat_can_probe,
                                    )
                                },
                            )
                        }
                    },
                    || {
                        fused_snaps.map(|fs| {
                            let res = run_all6_fused_snaps(
                                bands,
                                frame_size,
                                boxes_val,
                                &p1_countings,
                                rules,
                                All6FusedSnapsContext {
                                    fs: &fs,
                                    k_prev: k_cur,
                                    ci_to_p1: &ci_to_p1,
                                    tier_metas_prev: tier_metas_ref,
                                    wcag_packed_ref: packed_ref,
                                    reduced_ref,
                                },
                            );
                            (fs, res)
                        })
                    },
                );
                (p1b_out, None, recycled, None, fused_out)
            };
        if let Some((fs, (mut merged_tasks, bounds_out))) = fused_results {
            for (f, bpos, is_near, src_idx) in fs.bounds_aliases {
                let bounds = bounds_out[src_idx];
                let slot = &mut prep.precomputed_all6[f][bpos];
                if is_near {
                    if let Some(area) = slot.near_area.as_mut() {
                        area.bounds = bounds;
                    }
                } else if let Some(snap) = slot.over_snap.as_mut() {
                    snap.area.bounds = bounds;
                }
            }
            for (job, bounds) in fs.bounds_jobs.into_iter().zip(bounds_out) {
                let slot = &mut prep.precomputed_all6[job.f][job.bpos];
                if job.is_near {
                    if let Some(area) = slot.near_area.as_mut() {
                        area.bounds = bounds;
                    }
                } else if let Some(snap) = slot.over_snap.as_mut() {
                    snap.area.bounds = bounds;
                }
            }
            for (f, bpos, is_near, src_t_idx) in fs.reuse_bounds_from_task {
                let bounds = merged_tasks[src_t_idx].as_ref().and_then(|s| s.area.bounds);
                let slot = &mut prep.precomputed_all6[f][bpos];
                if is_near {
                    if let Some(area) = slot.near_area.as_mut() {
                        area.bounds = bounds;
                    }
                } else if let Some(snap) = slot.over_snap.as_mut() {
                    snap.area.bounds = bounds;
                }
            }
            for (t_idx, task) in fs.tasks.into_iter().enumerate() {
                if let Some(mut snap) = merged_tasks[t_idx].take() {
                    let bal = if snap.box_counts.is_empty() {
                        None
                    } else {
                        let b = self.boxes.finalize(&snap.box_counts);
                        snap.box_counts.clear();
                        b
                    };
                    let slot = &mut prep.precomputed_all6[task.f][task.bpos];
                    if task.balance_only {
                        slot.balanced = bal;
                    } else {
                        slot.over_snap = Some(snap);
                        slot.balanced = bal;
                    }
                }
            }
            for (f, bpos, ppos) in fs.reuse_balance_pairs {
                let parent_bal = prep.precomputed_all6[f][ppos].balanced;
                if prep.precomputed_all6[f][bpos].over_snap.is_some() {
                    prep.precomputed_all6[f][bpos].balanced = parent_bal;
                }
            }
        }
        let mut win_captures = Vec::new();
        let had_recycled = !recycled_planes.is_empty();
        if had_recycled {
            for (photometry, plane) in recycled_planes {
                self.photometries[photometry].recycle_bound_plane(plane);
            }
        }
        if let Some((oldest, _)) = win_replayed
            && let Some(w) = sync_window
        {
            win_captures = self.drain_ledger_capturing(&w.pictures, oldest);
        } else if had_recycled {
            if let Some(w) = window.filter(|w| w.budget > 0 && !w.pictures.is_empty())
                && let Some(timeline) = self.timeline.as_ref()
                && let Ok(committed) = u32::try_from(self.frames)
                && let Ok(buffered) = u32::try_from(w.pictures.len())
                && let Some(earlier) = committed.min(timeline.frames()).checked_sub(buffered)
            {
                win_captures = self.drain_ledger_capturing(&w.pictures, earlier + 1);
            } else {
                self.drain_ledger();
            }
        }
        if (had_recycled || win_replayed.is_some())
            && let (Some(pool), Some(ledger)) = (&self.async_pattern, &self.ledger)
        {
            pool.detailed(ledger.detailed_run());
        }
        (p1b_out, next_raw, win_captures)
    }

    /// Runs a single non-pipelined All-6 batch end-to-end.
    pub(super) fn run_all6_batch(
        &mut self,
        batch: &[(Arc<Frame>, Option<Timestamp>)],
        plan: All6BatchPlan,
        batch_offset: usize,
        on_frame: &mut dyn FnMut(usize, &mut Self),
    ) {
        let raw = self.run_all6_p1(batch, plan);
        let mut prep = self.prepare_all6_p1b(raw);
        let (p1b_out, _, _) = self.run_all6_p1b_and_next_p1(&mut prep, None, None);
        self.commit_all6_p2(prep, p1b_out, batch_offset, on_frame);
    }
}

fn pack_sparse_red_bands(
    events: &[(usize, Direction)],
    width: usize,
    height: usize,
) -> Vec<Option<PackedBandBits>> {
    let num_bands = height.div_ceil(BAND_ROWS);
    let mut packed: Vec<Option<PackedBandBits>> = vec![None; num_bands];
    if events.is_empty() {
        return packed;
    }
    let words_per_row = width / 64;
    let band_pixels = width * BAND_ROWS;
    for &(px, dir) in events {
        let band = px / band_pixels;
        let local_px = px - band * band_pixels;
        let r = local_px / width;
        let col = local_px - r * width;
        let entry = packed[band].get_or_insert_with(|| {
            let b_rows = BAND_ROWS.min(height - band * BAND_ROWS);
            (
                vec![0_u64; b_rows * words_per_row],
                vec![0_u64; b_rows * words_per_row],
            )
        });
        let w_idx = r * words_per_row + (col >> 6);
        let bit = 1_u64 << (col & 63);
        match dir {
            Direction::Rising => entry.0[w_idx] |= bit,
            Direction::Falling => entry.1[w_idx] |= bit,
        }
    }
    packed
}

/// Compact per-band fused forward `16×16` WCAG tile-histogram snapshots for one batch (`k` frames
/// × 7 levels). All non-empty, changed level rows are appended raw as packed `u64` words (`bpr =
/// width / 64` words per row, 4 little-endian `u16` tile counts per word) into `buf_u64` without
/// eager unpacking; unchanged levels reuse the previous frame's offset in `O(1)`.
struct BandFusedTiles {
    buf_u64: Vec<u64>,
    /// Start `u64` offset in `buf_u64` for `(frame, level)`, or `u32::MAX` when all-zero.
    offsets: Vec<[u32; 7]>,
}

type FusedLoItem = (usize, u32, u32, [Option<Vec<bool>>; 6]);

/// Lazily fills a caller-owned `CoarseTiles` in place directly from Step 1's raw packed
/// `[u64; bpr]` forward `tile_hist` snapshots (zero eager unpacking, zero per-level heap allocs).
#[expect(
    clippy::too_many_arguments,
    reason = "reusable in-place coarse-tile builder from fused band u64 snapshots"
)]
fn fill_coarse_level_from_fused(
    fused_tiles: &[Option<BandFusedTiles>],
    width: usize,
    height: usize,
    ct: &mut crate::flash::window::CoarseTiles,
    f: usize,
    lvl: usize,
    active_bands: Option<&[bool]>,
    band_mask: Option<&[u32]>,
) {
    let bpr = width / 64;
    let f_bit = 1_u32 << f;
    ct.fill_from_band_counts_u64_packed(
        width,
        height,
        fused_tiles.iter().enumerate().map(|(b, ft_opt)| {
            let band_on = active_bands.is_none_or(|ab| ab[b])
                && band_mask.is_none_or(|bm| (bm[b] & f_bit) != 0);
            if band_on && let Some(ft) = ft_opt {
                let off = ft.offsets[f][lvl];
                if off == u32::MAX {
                    None
                } else {
                    let start = off as usize;
                    Some(&ft.buf_u64[start..start + bpr])
                }
            } else {
                None
            }
        }),
    );
}

static P1B_INTEGRAL_POOL: std::sync::Mutex<Vec<crate::flash::window::Integral>> =
    std::sync::Mutex::new(Vec::new());

const P1B_INTEGRAL_POOL_CAP: usize = 6;

fn drain_p1b_integral_pool_inner() {
    let mut guard = P1B_INTEGRAL_POOL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.clear();
    guard.shrink_to_fit();
}

/// Drains cached Phase-1b [`crate::flash::window::Integral`] scratch buffers so Replay does not
/// inherit dead Pass-1 RSS. Automatically invoked when [`All6StaticTables`] drops inside
/// `Analyzer::release_pass1_buffers`.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "drains automatically via All6StaticTables::drop in release_pass1_buffers and exposed for direct callers"
    )
)]
pub(in super::super) fn drain_p1b_integral_pool(_bands: &crate::bands::Bands) {
    drain_p1b_integral_pool_inner();
}

/// RAII scratch guard for [`crate::flash::window::Integral`] inside Phase 1b, reusing a bounded
/// shared pool across both parallel (`len >= 2`) and serial (`len <= 1`) paths without leaking
/// buffers into `Bands::scratch` across Replay.
struct PooledIntegral(Option<crate::flash::window::Integral>);

impl PooledIntegral {
    #[inline]
    fn checkout() -> Self {
        let val = P1B_INTEGRAL_POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop()
            .unwrap_or_default();
        Self(Some(val))
    }

    #[inline]
    fn as_mut(&mut self) -> &mut crate::flash::window::Integral {
        self.0.as_mut().expect("PooledIntegral live")
    }
}

impl Drop for PooledIntegral {
    fn drop(&mut self) {
        if !std::thread::panicking()
            && let Some(val) = self.0.take()
        {
            let mut guard = P1B_INTEGRAL_POOL
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.len() < P1B_INTEGRAL_POOL_CAP {
                guard.push(val);
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "shared Phase 1b WCAG FinePattern + multi-level coarse-tile + exact window resolver for luminance and red"
)]
fn run_wcag_stage_p1b(
    bands: &crate::bands::Bands,
    frame_size: crate::flash::admission::FrameSize,
    gate_val: super::Gate,
    boxes_val: crate::flash::balance::Boxes,
    plan_frames: &[All6FramePlan],
    w_st: &mut super::counting::CountingStage,
    filter: crate::flash::admission::FinePatternFilter,
    wcag_win: Window,
    wcag_area: AreaLimit,
    is_red: bool,
    packed_ref: &[Vec<Option<PackedBandBits>>],
    gradual_ref: &[Vec<Option<Vec<u64>>>],
    both_ref: &[bool],
    any_ref: &[bool],
    rec_plans_ref: &[BandRecordPlan],
) -> WcagP1bOut {
    let k = plan_frames.len();
    let width = frame_size.width;
    let height = frame_size.height;
    let num_bands = height.div_ceil(BAND_ROWS);
    let any_frame_has_events = any_ref.iter().any(|&a| a);

    let mut wcag_p1b_dropped = vec![false; k];
    let mut adm_any = vec![false; k];
    let mut adm_grad = vec![false; k];
    let mut filt_by_f: Vec<Vec<Option<PackedBandBits>>> =
        (0..k).map(|_| vec![None; num_bands]).collect();
    let mut recs_by_f: Vec<Vec<(usize, Recorded)>> = (0..k).map(|_| Vec::new()).collect();
    let mut band_wrote: Vec<[bool; ALL6_MAX_BATCH_FRAMES]> =
        vec![[false; ALL6_MAX_BATCH_FRAMES]; num_bands];

    let reports_f: Vec<bool> = plan_frames
        .iter()
        .map(|fp| {
            gate_val.reports(FrameTime {
                frame: fp.position,
                timestamp: fp.timestamp,
            })
        })
        .collect();
    let reports_ref = &reports_f;
    let map_places = w_st.tally.as_ref().map(Tally::places);
    // Bit slices still have the starts of every frame after the last one.
    let reported = plan_frames
        .iter()
        .zip(&reports_f)
        .filter(|&(_, &reports)| reports);
    let reported_ref: &Vec<FrameNumber> = &reported.map(|(fp, _)| fp.number).collect();

    let is_bs = w_st.counter.is_bitsliced();
    // Only enable fused 7-level `tile_hist` maintenance on luminance WCAG (`!is_red`); >95% of
    // red batches never exceed 21,824 px and fall back cleanly to `coarse_tiles_batch_multi_level`
    // on rare large red bursts.
    let use_fused_tile_hist = is_bs && !is_red && w_st.counter.enable_bs_tile_hist();
    let mut fused_tiles: Vec<Option<BandFusedTiles>> = if use_fused_tile_hist {
        (0..num_bands).map(|_| None).collect()
    } else {
        Vec::new()
    };
    let run_bands =
        any_frame_has_events || (is_bs && w_st.counter.hist_total_at(0).unwrap_or(1) > 0);
    if run_bands {
        let first_num = rec_plans_ref[0].now;
        let last_num = rec_plans_ref[k - 1].now;
        debug_assert!(!is_bs || w_st.counter.bit_slices_reach(last_num));
        let first_wf = rec_plans_ref[0].window_from;
        let last_wf = rec_plans_ref[k - 1].window_from;
        let has_hist = w_st.counter.hist_total_at(0).is_some();
        let init_ge: Vec<[i32; 7]> = (0..num_bands)
            .map(|b| {
                core::array::from_fn(|lvl| {
                    i32::try_from(w_st.counter.band_hist_total_at(b, lvl))
                        .expect("band pixels fit i32")
                })
            })
            .collect();
        let rings = w_st.counter.band_rings_raw(bands);
        let mut jobs = Vec::with_capacity(rings.len());
        for (band, mut ring) in rings.into_iter().enumerate() {
            let can_skip = is_bs
                && has_hist
                && init_ge[band][0] == 0
                && !(0..k)
                    .any(|f| any_ref[f] && packed_ref[f].get(band).is_some_and(Option::is_some));
            if can_skip {
                ring.advance_empty_bs_band(first_num, last_num, first_wf, last_wf);
            } else {
                jobs.push((band, ring));
            }
        }
        let band_p1b = if jobs.is_empty() {
            Vec::new()
        } else {
            bands.run_scratch(
                jobs,
                || (Vec::<u64>::new(), Vec::<u64>::new()),
                |scratch, (band, mut ring)| {
                    ring.begin_batch_frames(first_num, last_num, first_wf);
                    let mut started = Started::of_maps(1);
                    let mut band_ge = init_ge[band];
                    let mut per_f = Vec::with_capacity(k);
                    let mut ft = use_fused_tile_hist.then(|| BandFusedTiles {
                        buf_u64: Vec::new(),
                        offsets: vec![[u32::MAX; 7]; k],
                    });
                    let mut last_snap_off = [u32::MAX; 7];
                    let mut dirty_since_snap = 0_u8;
                    for f in 0..k {
                        if use_fused_tile_hist {
                            ring.clear_bs_tile_hist_dirty();
                        }
                        let (dropped, adm_a, adm_g, filt_b, rec) =
                            if any_ref[f] && packed_ref[f].get(band).is_some_and(Option::is_some) {
                                let (d, aa, ag) = filter.filter_band_packed_bits_into(
                                    band,
                                    &packed_ref[f],
                                    &gradual_ref[f],
                                    both_ref[f],
                                    frame_size,
                                    scratch,
                                );
                                let rec = if aa {
                                    let (sr, sf) = if d {
                                        (scratch.0.as_slice(), scratch.1.as_slice())
                                    } else {
                                        let (r, fl) =
                                            packed_ref[f][band].as_ref().expect("checked Some");
                                        (r.as_slice(), fl.as_slice())
                                    };
                                    let rec = ring.record_packed_bits(sr, sf, rec_plans_ref[f]);
                                    if let Some(places) =
                                        map_places.as_ref().filter(|_| !is_bs && reports_ref[f])
                                    {
                                        ring.for_each_started(
                                            plan_frames[f].number,
                                            |block, pixels| {
                                                started.add(places, [0, band, block], pixels);
                                            },
                                        );
                                    }
                                    rec
                                } else if is_bs {
                                    if has_hist && band_ge[0] == 0 {
                                        ring.advance_empty_frame_bs(rec_plans_ref[f]);
                                        None
                                    } else {
                                        ring.expire_band_packed(rec_plans_ref[f])
                                    }
                                } else {
                                    None
                                };
                                if is_bs
                                    && let Some(ref r) = rec
                                    && let Some(delta) = r.bs_delta
                                {
                                    for (dst, &dl) in band_ge.iter_mut().zip(&delta[..7]) {
                                        *dst += dl;
                                    }
                                }
                                let fb = if d && !is_red && (!is_bs || band_ge[6] > 0) {
                                    Some((scratch.0.clone(), scratch.1.clone()))
                                } else {
                                    None
                                };
                                (d, aa, ag, fb, rec)
                            } else {
                                let rec = if is_bs {
                                    if has_hist && band_ge[0] == 0 {
                                        ring.advance_empty_frame_bs(rec_plans_ref[f]);
                                        None
                                    } else {
                                        ring.expire_band_packed(rec_plans_ref[f])
                                    }
                                } else {
                                    None
                                };
                                if is_bs
                                    && let Some(ref r) = rec
                                    && let Some(delta) = r.bs_delta
                                {
                                    for (dst, &dl) in band_ge.iter_mut().zip(&delta[..7]) {
                                        *dst += dl;
                                    }
                                }
                                (false, false, false, None, rec)
                            };
                        if let Some(ref mut ft) = ft {
                            dirty_since_snap |= ring.bs_tile_hist_dirty();
                            let bs = ring.bs_ref().expect("bitsliced");
                            // Always snapshot `lvl == 6` (failing checks run on every frame);
                            // snapshot `lvl in 0..6` only on reporting frames (`reports_ref[f]`).
                            let mut lm: u8 = if reports_ref[f] { 0b0111_1111 } else { 1 << 6 };
                            while lm != 0 {
                                let lvl = lm.trailing_zeros() as usize;
                                lm &= lm - 1;
                                if band_ge[lvl] <= 0 {
                                    last_snap_off[lvl] = u32::MAX;
                                    dirty_since_snap &= !(1_u8 << lvl);
                                    continue;
                                }
                                if ((dirty_since_snap >> lvl) & 1) == 0
                                    && last_snap_off[lvl] != u32::MAX
                                {
                                    ft.offsets[f][lvl] = last_snap_off[lvl];
                                } else {
                                    if ft.buf_u64.is_empty() {
                                        let bpr = width / 64;
                                        let est_levels = (k - f)
                                            .saturating_mul(if reports_ref[f] { 4 } else { 1 })
                                            .max(4);
                                        ft.buf_u64.reserve(bpr * est_levels);
                                    }
                                    let off = u32::try_from(ft.buf_u64.len())
                                        .expect("tile_hist buffer offset fits u32");
                                    bs.append_tile_hist_level_u64(lvl, &mut ft.buf_u64);
                                    ft.offsets[f][lvl] = off;
                                    last_snap_off[lvl] = off;
                                    dirty_since_snap &= !(1_u8 << lvl);
                                }
                            }
                        }
                        per_f.push((dropped, adm_a, adm_g, filt_b, rec));
                    }
                    if is_bs && let Some(places) = &map_places {
                        started.add_batch(places, [0, band], RunStarts::of(&ring), reported_ref);
                    }
                    ring.finish_batch_frames(last_num, last_wf);
                    (band, per_f, ft, started)
                },
            )
        };

        for (band, per_f, ft_opt, started) in band_p1b {
            if let Some(tally) = &mut w_st.tally {
                tally.add(&started, 0);
            }
            if let Some(ft) = ft_opt {
                fused_tiles[band] = Some(ft);
            }
            for (f, (d, aa, ag, fb, rec)) in per_f.into_iter().enumerate() {
                wcag_p1b_dropped[f] |= d;
                adm_any[f] |= aa;
                adm_grad[f] |= ag;
                if fb.is_some() {
                    filt_by_f[f][band] = fb;
                }
                if aa {
                    band_wrote[band][f] = true;
                }
                if let Some(r) = rec {
                    recs_by_f[f].push((band, r));
                }
            }
        }
    } else if is_bs {
        w_st.counter.advance_empty_bs_window(
            rec_plans_ref[0].now,
            rec_plans_ref[k - 1].now,
            rec_plans_ref[0].window_from,
            rec_plans_ref[k - 1].window_from,
        );
    }
    let dropped_before = w_st.fine_pattern_dropped();
    let wcag_p1b_filtered: Vec<Option<Vec<Option<PackedBandBits>>>> = (0..k)
        .map(|f| wcag_p1b_dropped[f].then(|| core::mem::take(&mut filt_by_f[f])))
        .collect();
    let win_px = wcag_win.field_pixels();
    let mut hist_totals_f: Vec<[u64; 7]> = Vec::with_capacity(k);
    let mut band_hist_f: Vec<Vec<u32>> = Vec::with_capacity(k);
    let mut newest_pause_f: Vec<FrameNumber> = Vec::with_capacity(k);
    w_st.counter
        .apply_batch_frames_bs(rec_plans_ref, recs_by_f, |counter, _f, _rec_plan| {
            let mut totals = [u64::MAX; 7];
            for (lvl, dst) in totals.iter_mut().enumerate() {
                *dst = counter.hist_total_at(lvl).unwrap_or(u64::MAX);
            }
            hist_totals_f.push(totals);
            if wcag_area.is_exceeded(totals[0], win_px) {
                band_hist_f.push(counter.snapshot_band_hist_totals());
            } else {
                band_hist_f.push(Vec::new());
            }
            newest_pause_f.push(counter.newest_after_a_pause());
        });
    let any_dropped = dropped_before || wcag_p1b_dropped.iter().any(|&d| d);
    w_st.set_fine_pattern_dropped(any_dropped);
    w_st.fused_recorded_frame = Some(plan_frames[k - 1].number);
    if let Some(tally) = &mut w_st.tally {
        tally.took(plan_frames[k - 1].number);
    }
    w_st.invalidate_measurements();

    let exceeds = |n: u32| wcag_area.is_exceeded(u64::from(n), win_px);
    let counter_ref = &w_st.counter;
    let adm_any_ref = &adm_any;
    let filt_ref = &wcag_p1b_filtered;
    let hist_ref = &hist_totals_f;
    let band_hist_ref = &band_hist_f;
    let pause_ref = &newest_pause_f;

    let mut frame_windows: Vec<(FrameNumber, FrameNumber)> = Vec::with_capacity(k);
    let mut frame_lvls6: Vec<u8> = vec![0; k];
    let mut band_frame_mask6: Vec<u32> = vec![0; num_bands];
    for (f, fp) in plan_frames.iter().enumerate() {
        frame_windows.push((fp.number, fp.window_from));
        let f_bit = 1_u32 << f;
        if wcag_area.is_exceeded(hist_ref[f][6], win_px) {
            let wb = Counter::window_band_bounds_from_totals(
                &band_hist_ref[f],
                7,
                num_bands,
                width,
                6,
                wcag_win.width,
                wcag_win.height,
                false,
                &exceeds,
            );
            match wb {
                WindowBandCheck::NoneExceeds => {}
                WindowBandCheck::ActiveBands(ref ab) => {
                    frame_lvls6[f] = 1_u8 << 6;
                    for (b, &on) in ab.iter().enumerate() {
                        if on && band_hist_ref[f][b * 7 + 6] > 0 {
                            band_frame_mask6[b] |= f_bit;
                        }
                    }
                }
                WindowBandCheck::Unknown | WindowBandCheck::DefinitelyExceeds => {
                    frame_lvls6[f] = 1_u8 << 6;
                    for b in 0..num_bands {
                        if band_hist_ref[f][b * 7 + 6] > 0 {
                            band_frame_mask6[b] |= f_bit;
                        }
                    }
                }
            }
        }
    }

    let fused_tiles_ref = &fused_tiles;

    // Phase A: `lvl=6`-first coarse gate. Failing frames confirmed here skip `lvl 0..5`
    // band-bounds, coarse-tile scans, and allocations completely.
    let mut failed6: Vec<Option<(u32, Bounds)>> = vec![None; k];
    let mut lvl6_work: Vec<(usize, Bounds, u32)> = Vec::new();
    let coarse6: Vec<[Option<crate::flash::window::CoarseTiles>; 7]> = if use_fused_tile_hist {
        let active6: Vec<usize> = frame_lvls6
            .iter()
            .enumerate()
            .filter_map(|(f, &m)| (m != 0).then_some(f))
            .collect();
        let eval_f6 = |ct6: &mut crate::flash::window::CoarseTiles, f: usize| {
            fill_coarse_level_from_fused(
                fused_tiles_ref,
                width,
                height,
                ct6,
                f,
                6,
                None,
                Some(&band_frame_mask6),
            );
            (
                f,
                ct6.plan_densest_window(wcag_win.width, wcag_win.height, exceeds),
            )
        };
        let planned6 = if active6.len() >= 2 && !bands.is_single_threaded() {
            bands.run_init(active6, crate::flash::window::CoarseTiles::default, eval_f6)
        } else {
            let mut ct6 = crate::flash::window::CoarseTiles::default();
            active6.into_iter().map(|f| eval_f6(&mut ct6, f)).collect()
        };
        for (f, plan) in planned6 {
            match plan {
                Some(crate::flash::window::DensestPlan::Exact(px, win_bounds)) => {
                    failed6[f] = Some((px, win_bounds));
                }
                Some(crate::flash::window::DensestPlan::Crop { crop, min_lb }) => {
                    lvl6_work.push((f, crop, min_lb));
                }
                None => {}
            }
        }
        Vec::new()
    } else if frame_lvls6.iter().any(|&m| m != 0) {
        let built = counter_ref.coarse_tiles_batch_multi_level(
            &frame_windows,
            &frame_lvls6,
            &band_frame_mask6,
            band_hist_ref,
            &band_wrote,
            bands,
        );
        for (f, slot) in built.iter().enumerate() {
            if let Some(ref c7) = slot[6] {
                match c7.plan_densest_window(wcag_win.width, wcag_win.height, exceeds) {
                    Some(crate::flash::window::DensestPlan::Exact(px, win_bounds)) => {
                        failed6[f] = Some((px, win_bounds));
                    }
                    Some(crate::flash::window::DensestPlan::Crop { crop, min_lb }) => {
                        lvl6_work.push((f, crop, min_lb));
                    }
                    None => {}
                }
            }
        }
        built
    } else {
        Vec::new()
    };

    // Helper computing an L3-safe worker cap for concurrent `Integral` evaluations.
    let l3_safe_chunks = |total_bytes: usize, count: usize| -> usize {
        const L3_BUDGET_BYTES: usize = 32 * 1024 * 1024;
        let max_t = bands.thread_count().max(1);
        let avg_bytes = (total_bytes / count.max(1)).max(1);
        if avg_bytes >= 3 * 1024 * 1024 {
            (L3_BUDGET_BYTES / avg_bytes)
                .clamp(6.min(max_t), 8.min(max_t))
                .min(count)
        } else {
            (L3_BUDGET_BYTES / avg_bytes)
                .clamp(6.min(max_t), max_t)
                .min(count)
        }
    };

    // Phase A2: exact `lvl=6` densest window on tight `crop6` with L3-safe worker cap.
    if !lvl6_work.is_empty() {
        let eval_lvl6 = |set: &mut crate::flash::window::Integral,
                         inner_bands: &crate::bands::Bands,
                         (f, crop, min_lb): (usize, Bounds, u32)| {
            let fp = &plan_frames[f];
            counter_ref.fill_crop_at_frame_with_hist(
                crop,
                7,
                fp.number,
                fp.window_from,
                RunReadings::default(),
                Some(&band_hist_ref[f]),
                set,
                inner_bands,
            );
            let (densest_px, mut win_bounds) = set.densest_window_on_with_lb(
                wcag_win.width,
                wcag_win.height,
                None,
                min_lb,
                inner_bands,
            );
            if exceeds(densest_px) {
                win_bounds.left += crop.left;
                win_bounds.right += crop.left;
                win_bounds.top += crop.top;
                win_bounds.bottom += crop.top;
                Some((f, densest_px, win_bounds))
            } else {
                None
            }
        };
        let done6: Vec<Option<(usize, u32, Bounds)>> = if lvl6_work.len() <= 1
            || bands.is_single_threaded()
        {
            let mut set = PooledIntegral::checkout();
            lvl6_work
                .into_iter()
                .map(|item| eval_lvl6(set.as_mut(), bands, item))
                .collect()
        } else {
            let total_bytes: usize = lvl6_work
                .iter()
                .map(|&(_, c, _)| {
                    (((c.right - c.left) as usize) + 1) * (((c.bottom - c.top) as usize) + 1) * 4
                })
                .sum();
            let n_chunks = l3_safe_chunks(total_bytes, lvl6_work.len());
            let mut buckets: Vec<Vec<(usize, Bounds, u32)>> =
                (0..n_chunks).map(|_| Vec::new()).collect();
            for (i, item) in lvl6_work.into_iter().enumerate() {
                buckets[i % n_chunks].push(item);
            }
            bands
                .run_fine(buckets, |bucket| {
                    let mut set = PooledIntegral::checkout();
                    let local_bands = crate::bands::Bands::new(width);
                    bucket
                        .into_iter()
                        .map(|item| eval_lvl6(set.as_mut(), &local_bands, item))
                        .collect::<Vec<_>>()
                })
                .into_iter()
                .flatten()
                .collect()
        };
        for (f, px, win_bounds) in done6.into_iter().flatten() {
            failed6[f] = Some((px, win_bounds));
        }
    }

    let mut resolved_f: Vec<WcagResolvedEntry> = vec![(0, None); k];

    // Part 2 (WCAG): batch band-outer `BandCntWalker` + `blk_ge4` pass for all confirmed
    // failing frames (computes exact bounds, balanced transitions, and pause stats in ONE pass).
    let wcag_failing: Vec<(usize, u32, Bounds)> = failed6
        .iter()
        .enumerate()
        .filter_map(|(f, hit)| hit.map(|(px, wb)| (f, px, wb)))
        .collect();
    if !wcag_failing.is_empty() {
        let any_bal = !is_red && wcag_failing.iter().any(|&(f, _, _)| adm_any_ref[f]);
        let use_band_outer = counter_ref.is_bitsliced()
            && width.is_multiple_of(64)
            && (any_bal || wcag_failing.len() >= 2);
        if use_band_outer {
            let queries: Vec<crate::flash::counting::BatchFailingQuery<'_>> = wcag_failing
                .iter()
                .map(|&(f, _, win_bounds)| {
                    let fp = &plan_frames[f];
                    crate::flash::counting::BatchFailingQuery {
                        target_frame: fp.number,
                        target_wf: fp.window_from,
                        need_pause: pause_ref[f] >= fp.window_from,
                        pause_window: Some(win_bounds),
                        need_balance: !is_red && adm_any_ref[f],
                        packed: Some(packed_ref[f].as_slice()),
                        filtered: filt_ref[f].as_deref(),
                        band_hist: band_hist_ref[f].as_slice(),
                        band_hist_stride: 7,
                        band_hist_offset: 6,
                    }
                })
                .collect();
            let evals = counter_ref.batch_failing_band_eval(6, boxes_val, &queries, bands);
            let mut wo_set: Option<PooledIntegral> = None;
            let mut wo_ct = crate::flash::window::CoarseTiles::default();
            for (&(f, densest_px, win_bounds), ev) in wcag_failing.iter().zip(evals) {
                let fp = &plan_frames[f];
                let without_paused_exceeds = if pause_ref[f] < fp.window_from
                    || exceeds(ev.window_without_pause)
                    || ev.total_without_pause == ev.total_active
                {
                    true
                } else if !wcag_area.is_exceeded(ev.total_without_pause, win_px) {
                    false
                } else {
                    let crop_wo_opt = if use_fused_tile_hist {
                        if frame_lvls6[f] != 0 {
                            fill_coarse_level_from_fused(
                                fused_tiles_ref,
                                width,
                                height,
                                &mut wo_ct,
                                f,
                                6,
                                None,
                                Some(&band_frame_mask6),
                            );
                            wo_ct.candidate_pixels_any_exceeds(
                                wcag_win.width,
                                wcag_win.height,
                                exceeds,
                            )
                        } else {
                            None
                        }
                    } else {
                        coarse6
                            .get(f)
                            .and_then(|slot| slot[6].as_ref())
                            .and_then(|c7| {
                                c7.candidate_pixels_any_exceeds(
                                    wcag_win.width,
                                    wcag_win.height,
                                    exceeds,
                                )
                            })
                    };
                    if let Some(crop_wo) = crop_wo_opt {
                        let set = wo_set.get_or_insert_with(PooledIntegral::checkout).as_mut();
                        counter_ref.fill_crop_at_frame_with_hist(
                            crop_wo,
                            7,
                            fp.number,
                            fp.window_from,
                            RunReadings {
                                direction_never_expires: true,
                                leading_edges_apart: false,
                            },
                            Some(&band_hist_ref[f]),
                            set,
                            bands,
                        );
                        set.any_window_exceeds(
                            wcag_win.width,
                            wcag_win.height,
                            None,
                            bands,
                            exceeds,
                        )
                    } else {
                        false
                    }
                };
                resolved_f[f] = (
                    7,
                    Some((
                        OverTheLimit {
                            area_pixels: u64::from(densest_px),
                            bounds: ev.bounds.expect("exceeding area has bounds"),
                            window: Some(win_bounds),
                        },
                        without_paused_exceeds,
                        ev.balanced,
                    )),
                );
            }
        } else {
            let mut set = PooledIntegral::checkout();
            let mut wo_ct = crate::flash::window::CoarseTiles::default();
            for (f, densest_px, win_bounds) in wcag_failing {
                let fp = &plan_frames[f];
                let (area_bounds, without_paused_exceeds) = if pause_ref[f] < fp.window_from
                    || exceeds(counter_ref.count_window_without_paused_at_frame(
                        win_bounds,
                        7,
                        fp.number,
                        fp.window_from,
                    )) {
                    let b = counter_ref.bounds_at_frame(None, 6, fp.number, fp.window_from);
                    (b, true)
                } else {
                    let area = counter_ref.flash_area_at_frame_parallel(
                        None,
                        6,
                        None,
                        fp.number,
                        fp.window_from,
                        bands,
                    );
                    let wo = if area.under[1] == area.pixels {
                        true
                    } else if !wcag_area.is_exceeded(area.under[1], win_px) {
                        false
                    } else {
                        let crop_wo_opt = if use_fused_tile_hist {
                            if frame_lvls6[f] != 0 {
                                fill_coarse_level_from_fused(
                                    fused_tiles_ref,
                                    width,
                                    height,
                                    &mut wo_ct,
                                    f,
                                    6,
                                    None,
                                    Some(&band_frame_mask6),
                                );
                                wo_ct.candidate_pixels_any_exceeds(
                                    wcag_win.width,
                                    wcag_win.height,
                                    exceeds,
                                )
                            } else {
                                None
                            }
                        } else {
                            coarse6
                                .get(f)
                                .and_then(|slot| slot[6].as_ref())
                                .and_then(|c7| {
                                    c7.candidate_pixels_any_exceeds(
                                        wcag_win.width,
                                        wcag_win.height,
                                        exceeds,
                                    )
                                })
                        };
                        if let Some(crop_wo) = crop_wo_opt {
                            counter_ref.fill_crop_at_frame_with_hist(
                                crop_wo,
                                7,
                                fp.number,
                                fp.window_from,
                                RunReadings {
                                    direction_never_expires: true,
                                    leading_edges_apart: false,
                                },
                                Some(&band_hist_ref[f]),
                                set.as_mut(),
                                bands,
                            );
                            set.as_mut().any_window_exceeds(
                                wcag_win.width,
                                wcag_win.height,
                                None,
                                bands,
                                exceeds,
                            )
                        } else {
                            false
                        }
                    };
                    (area.bounds, wo)
                };
                let balanced = if !is_red && adm_any_ref[f] {
                    boxes_val.measure_packed_at_frame(
                        counter_ref,
                        None,
                        6,
                        fp.number,
                        fp.window_from,
                        &packed_ref[f],
                        filt_ref[f].as_deref(),
                        bands,
                    )
                } else {
                    None
                };
                resolved_f[f] = (
                    7,
                    Some((
                        OverTheLimit {
                            area_pixels: u64::from(densest_px),
                            bounds: area_bounds.expect("exceeding area has bounds"),
                            window: Some(win_bounds),
                        },
                        without_paused_exceeds,
                        balanced,
                    )),
                );
            }
        }
    }

    // Phase B: `lvl 0..5` coarse tiles + binary search ONLY for non-failing reporting frames.
    if use_fused_tile_hist {
        let mut fused_lo_work: Vec<FusedLoItem> = Vec::new();
        for f in 0..k {
            if failed6[f].is_some() || !reports_f[f] {
                continue;
            }
            let mut lo = 0_u32;
            let mut hi = 6_u32;
            let mut ab_per_lvl: [Option<Vec<bool>>; 6] = [const { None }; 6];
            for lvl in 0..6_usize {
                let lvl_u32 = u32::try_from(lvl).expect("lvl < 6");
                if !wcag_area.is_exceeded(hist_ref[f][lvl], win_px) {
                    hi = hi.min(lvl_u32);
                    break;
                }
                let wb = Counter::window_band_bounds_from_totals(
                    &band_hist_ref[f],
                    7,
                    num_bands,
                    width,
                    lvl,
                    wcag_win.width,
                    wcag_win.height,
                    true,
                    &exceeds,
                );
                match wb {
                    WindowBandCheck::NoneExceeds => {
                        hi = hi.min(lvl_u32);
                        break;
                    }
                    WindowBandCheck::DefinitelyExceeds => {
                        lo = lo.max(lvl_u32 + 1);
                    }
                    WindowBandCheck::ActiveBands(ab) => {
                        ab_per_lvl[lvl] = Some(ab);
                    }
                    WindowBandCheck::Unknown => {}
                }
            }
            if lo < hi {
                fused_lo_work.push((f, lo, hi, ab_per_lvl));
            } else {
                resolved_f[f] = (lo, None);
            }
        }
        if !fused_lo_work.is_empty() {
            let eval_fused_lo =
                |set: &mut crate::flash::window::Integral,
                 ct: &mut crate::flash::window::CoarseTiles,
                 inner_bands: &crate::bands::Bands,
                 (f, mut low, mut high, ab_per_lvl): FusedLoItem| {
                    let fp = &plan_frames[f];
                    while low < high {
                        let mid = low + (high - low).div_ceil(2);
                        let lvl = (mid - 1) as usize;
                        fill_coarse_level_from_fused(
                            fused_tiles_ref,
                            width,
                            height,
                            ct,
                            f,
                            lvl,
                            ab_per_lvl[lvl].as_deref(),
                            None,
                        );
                        match ct.eval_any_exceeds(wcag_win.width, wcag_win.height, exceeds) {
                            crate::flash::window::CoarseAnyExceeds::NoneExceeds => {
                                high = mid - 1;
                            }
                            crate::flash::window::CoarseAnyExceeds::Exceeds => {
                                low = mid;
                            }
                            crate::flash::window::CoarseAnyExceeds::Crop(crop) => {
                                counter_ref.fill_crop_at_frame_with_hist(
                                    crop,
                                    mid as usize,
                                    fp.number,
                                    fp.window_from,
                                    RunReadings::default(),
                                    Some(&band_hist_ref[f]),
                                    set,
                                    inner_bands,
                                );
                                if set.any_window_exceeds(
                                    wcag_win.width,
                                    wcag_win.height,
                                    None,
                                    inner_bands,
                                    exceeds,
                                ) {
                                    low = mid;
                                } else {
                                    high = mid - 1;
                                }
                            }
                        }
                    }
                    (f, low)
                };
            let done_lo: Vec<(usize, u32)> = if fused_lo_work.len() <= 1
                || bands.is_single_threaded()
            {
                let mut set = PooledIntegral::checkout();
                let mut ct = crate::flash::window::CoarseTiles::default();
                fused_lo_work
                    .into_iter()
                    .map(|item| eval_fused_lo(set.as_mut(), &mut ct, bands, item))
                    .collect()
            } else {
                let total_bytes: usize = fused_lo_work
                    .iter()
                    .map(|(f, low, high, ab_per_lvl)| {
                        let mid = low + (high - low).div_ceil(2);
                        let lvl = (mid - 1) as usize;
                        let mut first_b = num_bands;
                        let mut last_b = 0_usize;
                        let ab_opt = ab_per_lvl[lvl].as_deref();
                        for b in 0..num_bands {
                            if band_hist_ref[*f][b * 7 + lvl] > 0 && ab_opt.is_none_or(|ab| ab[b]) {
                                first_b = first_b.min(b);
                                last_b = b;
                            }
                        }
                        if first_b <= last_b {
                            let span_rows = ((last_b - first_b + 1) * BAND_ROWS).min(height);
                            (width + 1) * (span_rows + 1) * 4
                        } else {
                            0
                        }
                    })
                    .sum();
                let n_chunks = l3_safe_chunks(total_bytes, fused_lo_work.len());
                let mut buckets: Vec<Vec<FusedLoItem>> =
                    (0..n_chunks).map(|_| Vec::new()).collect();
                for (i, item) in fused_lo_work.into_iter().enumerate() {
                    buckets[i % n_chunks].push(item);
                }
                bands
                    .run_fine(buckets, |bucket| {
                        let mut set = PooledIntegral::checkout();
                        let mut ct = crate::flash::window::CoarseTiles::default();
                        let local_bands = crate::bands::Bands::new(width);
                        bucket
                            .into_iter()
                            .map(|item| eval_fused_lo(set.as_mut(), &mut ct, &local_bands, item))
                            .collect::<Vec<_>>()
                    })
                    .into_iter()
                    .flatten()
                    .collect()
            };
            for (f, count) in done_lo {
                resolved_f[f] = (count, None);
            }
        }
    } else {
        let mut frame_lvls_lo: Vec<u8> = vec![0; k];
        let mut band_frame_mask_lo: Vec<u32> = vec![0; num_bands];
        let mut lo_f: Vec<u32> = vec![0; k];
        let mut hi_f: Vec<u32> = vec![0; k];
        let mut any_need_lo_report = false;
        for f in 0..k {
            if failed6[f].is_some() || !reports_f[f] {
                continue;
            }
            any_need_lo_report = true;
            let f_bit = 1_u32 << f;
            let mut lo = 0_u32;
            let mut hi = 6_u32;
            let mut ab_per_lvl: [Option<Vec<bool>>; 6] = [const { None }; 6];
            let mut ambig_mask = 0_u8;
            for lvl in 0..6_usize {
                let lvl_u32 = u32::try_from(lvl).expect("lvl < 6");
                if !wcag_area.is_exceeded(hist_ref[f][lvl], win_px) {
                    hi = hi.min(lvl_u32);
                    break;
                }
                let wb = Counter::window_band_bounds_from_totals(
                    &band_hist_ref[f],
                    7,
                    num_bands,
                    width,
                    lvl,
                    wcag_win.width,
                    wcag_win.height,
                    true,
                    &exceeds,
                );
                match wb {
                    WindowBandCheck::NoneExceeds => {
                        hi = hi.min(lvl_u32);
                        break;
                    }
                    WindowBandCheck::DefinitelyExceeds => {
                        lo = lo.max(lvl_u32 + 1);
                    }
                    WindowBandCheck::ActiveBands(ab) => {
                        ambig_mask |= 1_u8 << lvl;
                        ab_per_lvl[lvl] = Some(ab);
                    }
                    WindowBandCheck::Unknown => {
                        ambig_mask |= 1_u8 << lvl;
                    }
                }
            }
            lo_f[f] = lo;
            hi_f[f] = hi;
            for lvl in (lo as usize)..(hi as usize) {
                if (ambig_mask >> lvl) & 1 != 0 {
                    frame_lvls_lo[f] |= 1_u8 << lvl;
                    if let Some(ref ab) = ab_per_lvl[lvl] {
                        for (b, &on) in ab.iter().enumerate() {
                            if on && band_hist_ref[f][b * 7 + lvl] > 0 {
                                band_frame_mask_lo[b] |= f_bit;
                            }
                        }
                    } else {
                        for b in 0..num_bands {
                            if band_hist_ref[f][b * 7 + lvl] > 0 {
                                band_frame_mask_lo[b] |= f_bit;
                            }
                        }
                    }
                }
            }
        }

        if any_need_lo_report {
            let coarse_lo = if frame_lvls_lo.iter().any(|&m| m != 0) {
                counter_ref.coarse_tiles_batch_multi_level(
                    &frame_windows,
                    &frame_lvls_lo,
                    &band_frame_mask_lo,
                    band_hist_ref,
                    &band_wrote,
                    bands,
                )
            } else {
                (0..k).map(|_| core::array::from_fn(|_| None)).collect()
            };
            let mut lo_work: Vec<(usize, u32, u32)> = Vec::new();
            for f in 0..k {
                if failed6[f].is_some() || !reports_f[f] {
                    continue;
                }
                let mut lo = lo_f[f];
                let mut hi = hi_f[f];
                for (lvl, opt_ct) in coarse_lo[f]
                    .iter()
                    .enumerate()
                    .take(hi as usize)
                    .skip(lo as usize)
                {
                    if let Some(ct) = opt_ct {
                        let lvl_u32 = u32::try_from(lvl).expect("lvl < 7");
                        let (lo_b, hi_b) = ct.max_window_bounds(wcag_win.width, wcag_win.height);
                        if !exceeds(hi_b) {
                            hi = hi.min(lvl_u32);
                            break;
                        }
                        if exceeds(lo_b) {
                            lo = lo.max(lvl_u32 + 1);
                        }
                    }
                }
                if lo < hi {
                    lo_work.push((f, lo, hi));
                } else {
                    resolved_f[f] = (lo, None);
                }
            }
            if !lo_work.is_empty() {
                let coarse_ref = &coarse_lo;
                let eval_lo =
                    |set: &mut crate::flash::window::Integral,
                     inner_bands: &crate::bands::Bands,
                     (f, mut low, mut high): (usize, u32, u32)| {
                        let fp = &plan_frames[f];
                        while low < high {
                            let mid = low + (high - low).div_ceil(2);
                            let lvl = (mid - 1) as usize;
                            if let Some(ref ct) = coarse_ref[f][lvl] {
                                if let Some(crop) = ct.candidate_pixels_any_exceeds(
                                    wcag_win.width,
                                    wcag_win.height,
                                    exceeds,
                                ) {
                                    counter_ref.fill_crop_at_frame_with_hist(
                                        crop,
                                        mid as usize,
                                        fp.number,
                                        fp.window_from,
                                        RunReadings::default(),
                                        Some(&band_hist_ref[f]),
                                        set,
                                        inner_bands,
                                    );
                                    if set.any_window_exceeds(
                                        wcag_win.width,
                                        wcag_win.height,
                                        None,
                                        inner_bands,
                                        exceeds,
                                    ) {
                                        low = mid;
                                    } else {
                                        high = mid - 1;
                                    }
                                } else {
                                    high = mid - 1;
                                }
                            } else {
                                high = mid - 1;
                            }
                        }
                        (f, low)
                    };
                let done_lo: Vec<_> = if lo_work.len() <= 1 || bands.is_single_threaded() {
                    let mut set = PooledIntegral::checkout();
                    lo_work
                        .into_iter()
                        .map(|item| eval_lo(set.as_mut(), bands, item))
                        .collect()
                } else {
                    let total_bytes: usize = lo_work
                        .iter()
                        .map(|&(f, low, high)| {
                            let mid = low + (high - low).div_ceil(2);
                            let lvl = (mid - 1) as usize;
                            coarse_ref[f][lvl]
                                .as_ref()
                                .and_then(|ct| {
                                    ct.candidate_pixels_any_exceeds(
                                        wcag_win.width,
                                        wcag_win.height,
                                        exceeds,
                                    )
                                })
                                .map_or(0, |c| {
                                    (((c.right - c.left) as usize) + 1)
                                        * (((c.bottom - c.top) as usize) + 1)
                                        * 4
                                })
                        })
                        .sum();
                    let n_chunks = l3_safe_chunks(total_bytes, lo_work.len());
                    let mut buckets: Vec<Vec<(usize, u32, u32)>> =
                        (0..n_chunks).map(|_| Vec::new()).collect();
                    for (i, item) in lo_work.into_iter().enumerate() {
                        buckets[i % n_chunks].push(item);
                    }
                    bands
                        .run_fine(buckets, |bucket| {
                            let mut set = PooledIntegral::checkout();
                            let local_bands = crate::bands::Bands::new(width);
                            bucket
                                .into_iter()
                                .map(|item| eval_lo(set.as_mut(), &local_bands, item))
                                .collect::<Vec<_>>()
                        })
                        .into_iter()
                        .flatten()
                        .collect()
                };
                for (f, count) in done_lo {
                    resolved_f[f] = (count, None);
                }
            }
        }
    }
    let counts: Vec<CountFound> = resolved_f
        .iter()
        .zip(plan_frames)
        .map(|(&(count, _), fp)| {
            if count as usize >= w_st.tallied_from() {
                w_st.run_tally.drop_before(fp.number);
                w_st.tally_runs(None, fp.number, fp.window_from, None, bands);
            }
            if count < 7 {
                return CountFound {
                    count,
                    lower_bound: false,
                };
            }
            w_st.run_tally
                .largest_in_window(wcag_win, wcag_area, height, bands)
        })
        .collect();
    let failures: Vec<_> = resolved_f.into_iter().map(|(_, fl)| fl).collect();
    (adm_any, adm_grad, counts, failures)
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "shared Phase 1b Trace SynchronyGate + band-ring + focus resolver for luminance and red"
)]
fn run_trace_stage_p1b(
    bands: &crate::bands::Bands,
    frame_size: crate::flash::admission::FrameSize,
    gate_val: super::Gate,
    boxes_val: crate::flash::balance::Boxes,
    plan_frames: &[All6FramePlan],
    t_st: &mut super::counting::CountingStage,
    trace_win: Window,
    is_red: bool,
    trace_sync_ref: &[FrameNumber],
    trace_rej_ref: &[bool],
    trace_counts_ref: &[[usize; 2]],
    trace_packed_mut: Vec<Vec<Option<PackedBandBits>>>,
    trace_span_open_init: bool,
) -> (
    Vec<Vec<TracePhase1bDecided>>,
    Vec<Vec<Option<PackedBandBits>>>,
) {
    let k = plan_frames.len();
    let width = frame_size.width;
    let height = frame_size.height;
    let full_crop = Bounds {
        left: 0,
        top: 0,
        right: u32::try_from(width).expect("width fits u32"),
        bottom: u32::try_from(height).expect("height fits u32"),
    };
    let map_places = t_st.tally.as_ref().map(Tally::places);
    let (gate, gate_scratch, counter) = t_st
        .split_sync_gate_and_counter()
        .expect("Trace stage has SynchronyGate");
    let mut recycled_packed: Vec<Vec<Option<PackedBandBits>>> = Vec::new();
    for (f, (fp, packed_f)) in plan_frames.iter().zip(trace_packed_mut).enumerate() {
        let arrival = Arrival {
            at: FrameTime {
                frame: fp.position,
                timestamp: fp.timestamp,
            },
            window_from: fp.window_from,
            merge_from: None,
        };
        if trace_rej_ref[f] {
            if !packed_f.is_empty() {
                recycled_packed.push(packed_f);
            }
            gate.push_packed(fp.number, trace_sync_ref[f], arrival, Vec::new(), [0, 0]);
        } else {
            gate.push_packed(
                fp.number,
                trace_sync_ref[f],
                arrival,
                packed_f,
                trace_counts_ref[f],
            );
        }
    }
    let decided_list: Vec<_> = gate
        .decide_batch_packed(false, frame_size, gate_scratch, bands)
        .into_iter()
        .map(|dec| {
            let trig_f = trace_sync_ref
                .iter()
                .position(|&sf| dec.number < sf)
                .expect("decided frame triggered within batch");
            (trig_f, dec)
        })
        .collect();
    recycled_packed.extend(gate.take_retired_packed());
    let t_plans: Vec<BandRecordPlan> = decided_list
        .iter()
        .map(|(_, dec)| {
            let span = (dec.number - dec.payload.window_from) as usize + 1;
            BandRecordPlan::for_packed(dec.number, dec.payload.window_from, span)
        })
        .collect();
    let trace_is_bs = counter.is_bitsliced();
    let any_trace_admitted = decided_list.iter().any(|(_, dec)| dec.any_admitted);
    let band_recs = if !decided_list.is_empty()
        && (any_trace_admitted || (trace_is_bs && counter.hist_total_at(0).unwrap_or(1) > 0))
    {
        let first_num = t_plans[0].now;
        let last_num = t_plans[t_plans.len() - 1].now;
        debug_assert!(!trace_is_bs || counter.bit_slices_reach(last_num));
        let first_wf = t_plans[0].window_from;
        let last_wf = t_plans[t_plans.len() - 1].window_from;
        let num_bands = height.div_ceil(BAND_ROWS);
        // Bit slices still have the starts of every frame after the last one.
        let reported = decided_list.iter().map(|(_, dec)| dec);
        let reported = reported.filter(|dec| gate_val.reports(dec.payload.at));
        let reported_ref: &Vec<FrameNumber> = &reported.map(|dec| dec.number).collect();
        let init_hist0: Vec<u32> = if trace_is_bs && counter.hist_total_at(0).is_some() {
            (0..num_bands)
                .map(|b| counter.band_hist_total_at(b, 0))
                .collect()
        } else {
            Vec::new()
        };
        let rings = counter.band_rings_raw(bands);
        let mut jobs = Vec::with_capacity(rings.len());
        for (band, mut ring) in rings.into_iter().enumerate() {
            let can_skip = !init_hist0.is_empty()
                && init_hist0[band] == 0
                && !decided_list.iter().any(|(_, dec)| {
                    dec.any_admitted && dec.admitted.get(band).is_some_and(Option::is_some)
                });
            if can_skip {
                ring.advance_empty_bs_band(first_num, last_num, first_wf, last_wf);
            } else {
                jobs.push((band, ring));
            }
        }
        let dec_ref = &decided_list;
        let plans_ref = &t_plans;
        let init_hist0_ref = &init_hist0;
        if jobs.is_empty() {
            Vec::new()
        } else {
            bands.run(jobs, |(band, mut ring)| {
                ring.begin_batch_frames(first_num, last_num, first_wf);
                let mut band_ge0 = init_hist0_ref
                    .get(band)
                    .copied()
                    .map(|v| i32::try_from(v).expect("band pixels fit i32"));
                let mut started = Started::of_maps(1);
                let mut per_d = Vec::with_capacity(dec_ref.len());
                for (d, (_, dec)) in dec_ref.iter().enumerate() {
                    let rec = if dec.any_admitted
                        && let Some((sr, sf)) = dec.admitted.get(band).and_then(Option::as_ref)
                    {
                        let rec =
                            ring.record_packed_bits(sr.as_slice(), sf.as_slice(), plans_ref[d]);
                        if let Some(places) = map_places
                            .as_ref()
                            .filter(|_| !trace_is_bs && gate_val.reports(dec.payload.at))
                        {
                            ring.for_each_started(dec.number, |block, pixels| {
                                started.add(places, [0, band, block], pixels);
                            });
                        }
                        rec
                    } else if trace_is_bs {
                        if band_ge0 == Some(0) {
                            ring.advance_empty_frame_bs(plans_ref[d]);
                            None
                        } else {
                            ring.expire_band_packed(plans_ref[d])
                        }
                    } else {
                        None
                    };
                    if let Some(ref mut ge0) = band_ge0
                        && let Some(ref r) = rec
                        && let Some(delta) = r.bs_delta
                    {
                        *ge0 += delta[0];
                    }
                    per_d.push(rec);
                }
                if trace_is_bs && let Some(places) = &map_places {
                    started.add_batch(places, [0, band], RunStarts::of(&ring), reported_ref);
                }
                ring.finish_batch_frames(last_num, last_wf);
                (band, per_d, started)
            })
        }
    } else {
        if trace_is_bs && !decided_list.is_empty() {
            counter.advance_empty_bs_window(
                t_plans[0].now,
                t_plans[t_plans.len() - 1].now,
                t_plans[0].window_from,
                t_plans[t_plans.len() - 1].window_from,
            );
        }
        Vec::new()
    };

    let num_dec = decided_list.len();
    let mut recs_by_d: Vec<Vec<(usize, Recorded)>> = (0..num_dec).map(|_| Vec::new()).collect();
    let mut started_by_band = Vec::with_capacity(band_recs.len());
    for (band, per_d, started) in band_recs {
        started_by_band.push(started);
        for (d, rec_opt) in per_d.into_iter().enumerate() {
            if let Some(r) = rec_opt {
                recs_by_d[d].push((band, r));
            }
        }
    }
    let num_bands = height.div_ceil(BAND_ROWS);
    let mut trace_span_open = trace_span_open_init;
    let last_decided_num = decided_list.last().map(|(_, dec)| dec.number);
    let mut count_d = Vec::with_capacity(num_dec);
    let mut active7_d = Vec::with_capacity(num_dec);
    let mut pause_d = Vec::with_capacity(num_dec);
    let mut need_focus_d = Vec::with_capacity(num_dec);
    let mut failing_ds = Vec::new();
    let mut failing_band_ge7: Vec<Vec<u32>> = Vec::new();
    for (d, ((_, dec), recs)) in decided_list.iter().zip(recs_by_d).enumerate() {
        counter.apply_batch_frame_record(t_plans[d], recs);
        let mut count = 0_u32;
        for lvl in (0..7_usize).rev() {
            if counter.hist_total_at(lvl).unwrap_or(0) > 0 {
                count = u32::try_from(lvl + 1).expect("level <= 7 fits in u32");
                break;
            }
        }
        let active7 = counter.hist_total_at(6).unwrap_or(0);
        let reported = gate_val.reports(dec.payload.at);
        let need_focus = if active7 > 0 {
            let nf = reported && !trace_span_open;
            if reported {
                trace_span_open = true;
            }
            failing_ds.push(d);
            if trace_is_bs {
                failing_band_ge7.push(
                    (0..num_bands)
                        .map(|b| counter.band_hist_total_at(b, 6))
                        .collect(),
                );
            }
            nf
        } else {
            trace_span_open = false;
            false
        };
        count_d.push(count);
        active7_d.push(active7);
        pause_d.push(counter.newest_after_a_pause());
        need_focus_d.push(need_focus);
    }
    if let Some(last_num) = last_decided_num {
        t_st.fused_recorded_frame = Some(last_num);
    }
    t_st.invalidate_measurements();
    if let Some(tally) = &mut t_st.tally {
        for started in &started_by_band {
            tally.add(started, 0);
        }
        // The map has every decided frame with a transition.
        if let Some((_, dec)) = decided_list.iter().rfind(|(_, dec)| dec.any_admitted) {
            tally.took(dec.number);
        }
    }

    let counter_ref = &t_st.counter;
    let mut failures_by_d = vec![None; decided_list.len()];
    if !failing_ds.is_empty() {
        let any_bal = !is_red && failing_ds.iter().any(|&d| decided_list[d].1.any_admitted);
        let use_band_outer = counter_ref.is_bitsliced()
            && width.is_multiple_of(64)
            && (any_bal || failing_ds.len() >= 2);
        if use_band_outer {
            let queries: Vec<crate::flash::counting::BatchFailingQuery<'_>> = failing_ds
                .iter()
                .enumerate()
                .map(|(fi, &d)| {
                    let (_, dec) = &decided_list[d];
                    let wf = dec.payload.window_from;
                    crate::flash::counting::BatchFailingQuery {
                        target_frame: dec.number,
                        target_wf: wf,
                        need_pause: pause_d[d] >= wf,
                        pause_window: None,
                        need_balance: !is_red && dec.any_admitted,
                        packed: Some(dec.admitted.as_slice()),
                        filtered: None,
                        band_hist: failing_band_ge7[fi].as_slice(),
                        band_hist_stride: 1,
                        band_hist_offset: 0,
                    }
                })
                .collect();
            let evals = counter_ref.batch_failing_band_eval(6, boxes_val, &queries, bands);
            let mut focus_set: Option<PooledIntegral> = None;
            for (&d, ev) in failing_ds.iter().zip(evals) {
                let (_, dec) = &decided_list[d];
                let active7 = active7_d[d];
                let wf = dec.payload.window_from;
                let bounds = ev.bounds.expect("active7 > 0 has bounds");
                let without_paused_exceeds = if pause_d[d] < wf {
                    true
                } else {
                    ev.any_without_pause
                };
                let focus = if need_focus_d[d] {
                    let bw = bounds.right - bounds.left;
                    let bh = bounds.bottom - bounds.top;
                    if bw <= trace_win.width && bh <= trace_win.height {
                        let fx = bounds.right.saturating_sub(trace_win.width);
                        let fy = bounds.bottom.saturating_sub(trace_win.height);
                        let fw = trace_win.width.min(full_crop.right);
                        let fh = trace_win.height.min(full_crop.bottom);
                        let left = fx.min(full_crop.right - fw);
                        let top = fy.min(full_crop.bottom - fh);
                        Some((
                            u32::try_from(active7).unwrap_or(u32::MAX),
                            Bounds {
                                left,
                                top,
                                right: left + fw,
                                bottom: top + fh,
                            },
                        ))
                    } else {
                        let set = focus_set
                            .get_or_insert_with(PooledIntegral::checkout)
                            .as_mut();
                        counter_ref.fill_crop_at_frame(
                            full_crop,
                            7,
                            dec.number,
                            wf,
                            RunReadings::default(),
                            set,
                            bands,
                        );
                        Some(set.densest_window_on(
                            trace_win.width,
                            trace_win.height,
                            Some((active7, bounds)),
                            bands,
                        ))
                    }
                } else {
                    None
                };
                failures_by_d[d] = Some((
                    OverTheLimit {
                        area_pixels: active7,
                        bounds,
                        window: None,
                    },
                    without_paused_exceeds,
                    ev.balanced,
                    focus,
                ));
            }
        } else {
            let dec_ref = &decided_list;
            let active7_ref = &active7_d;
            let pause_ref = &pause_d;
            let need_focus_ref = &need_focus_d;
            let run_one_trace = |set: &mut crate::flash::window::Integral,
                                 inner_bands: &crate::bands::Bands,
                                 d: usize| {
                let (_, dec) = &dec_ref[d];
                let active7 = active7_ref[d];
                let wf = dec.payload.window_from;
                let (area_bounds, without_paused_exceeds) = if pause_ref[d] < wf {
                    let b = counter_ref.bounds_at_frame(None, 6, dec.number, wf);
                    (b, true)
                } else {
                    let b = counter_ref.bounds_at_frame(None, 6, dec.number, wf);
                    let wo = counter_ref.any_without_pause_at_frame(6, dec.number, wf);
                    (b, wo)
                };
                let bounds = area_bounds.expect("active7 > 0 has bounds");
                let balanced = if !is_red && dec.any_admitted {
                    boxes_val.measure_packed_at_frame(
                        counter_ref,
                        None,
                        6,
                        dec.number,
                        wf,
                        &dec.admitted,
                        None,
                        inner_bands,
                    )
                } else {
                    None
                };
                let focus = if need_focus_ref[d] {
                    let bw = bounds.right - bounds.left;
                    let bh = bounds.bottom - bounds.top;
                    if bw <= trace_win.width && bh <= trace_win.height {
                        let fx = bounds.right.saturating_sub(trace_win.width);
                        let fy = bounds.bottom.saturating_sub(trace_win.height);
                        let fw = trace_win.width.min(full_crop.right);
                        let fh = trace_win.height.min(full_crop.bottom);
                        let left = fx.min(full_crop.right - fw);
                        let top = fy.min(full_crop.bottom - fh);
                        Some((
                            u32::try_from(active7).unwrap_or(u32::MAX),
                            Bounds {
                                left,
                                top,
                                right: left + fw,
                                bottom: top + fh,
                            },
                        ))
                    } else {
                        counter_ref.fill_crop_at_frame(
                            full_crop,
                            7,
                            dec.number,
                            wf,
                            RunReadings::default(),
                            set,
                            inner_bands,
                        );
                        Some(set.densest_window_on(
                            trace_win.width,
                            trace_win.height,
                            Some((active7, bounds)),
                            inner_bands,
                        ))
                    }
                } else {
                    None
                };
                (
                    d,
                    (
                        OverTheLimit {
                            area_pixels: active7,
                            bounds,
                            window: None,
                        },
                        without_paused_exceeds,
                        balanced,
                        focus,
                    ),
                )
            };
            let trace_failures_vec = if failing_ds.len() <= 1 || bands.is_single_threaded() {
                let mut set = PooledIntegral::checkout();
                failing_ds
                    .into_iter()
                    .map(|d| run_one_trace(set.as_mut(), bands, d))
                    .collect()
            } else {
                bands.run_init(
                    failing_ds,
                    || (PooledIntegral::checkout(), crate::bands::Bands::new(width)),
                    |(set, local_bands), d| run_one_trace(set.as_mut(), local_bands, d),
                )
            };
            for (d, fl) in trace_failures_vec {
                failures_by_d[d] = Some(fl);
            }
        }
    }
    let counts: Vec<CountFound> = decided_list
        .iter()
        .zip(count_d)
        .map(|((_, dec), count)| {
            if count as usize >= t_st.tallied_from() {
                t_st.run_tally.drop_before(dec.number);
                t_st.tally_runs(None, dec.number, dec.payload.window_from, None, bands);
            }
            if count < 7 {
                return CountFound {
                    count,
                    lower_bound: false,
                };
            }
            t_st.run_tally
                .pixels_per_count()
                .largest(|pixels| pixels > 0)
        })
        .collect();
    let mut by_f: Vec<Vec<TracePhase1bDecided>> = (0..k).map(|_| Vec::new()).collect();
    for ((trig_f, dec), (count, failure)) in decided_list
        .into_iter()
        .zip(counts.into_iter().zip(failures_by_d))
    {
        by_f[trig_f].push(TracePhase1bDecided {
            at: dec.payload.at,
            count,
            failure,
        });
    }
    (by_f, recycled_packed)
}

/// Takes the snapshots of batch `N` over the whole frame before batch `N+1` starts, for the
/// batches whose counters [`can_fuse_snaps_into_p1`] turns down.
fn run_all6_fused_snaps(
    bands: &crate::bands::Bands,
    frame_size: crate::flash::admission::FrameSize,
    boxes_val: crate::flash::balance::Boxes,
    p1_countings: &[&mut super::counting::CountingStage],
    rules: &mut [super::rule_state::RuleState],
    ctx: All6FusedSnapsContext<'_>,
) -> FusedSnapsOut {
    let width = frame_size.width;
    let height = frame_size.height;
    let num_bands = height.div_ceil(BAND_ROWS);
    let band_pixels = width * BAND_ROWS;
    let fs = ctx.fs;
    // The bounds are measured over the whole frame below, not band by band.
    let plan = prepare_fused_snaps_band_plan(ctx, &[], p1_countings, num_bands);

    let mut strong_of_bands: Vec<Vec<Option<StrongOnBand<'_>>>> = (0..num_bands)
        .map(|_| ctx.tier_metas_prev.iter().map(|_| None).collect())
        .collect();
    for (r_idx, rule) in rules.iter_mut().enumerate() {
        let Some(ft_idx) = ctx
            .tier_metas_prev
            .iter()
            .position(|meta| meta.rule_idx == r_idx)
        else {
            continue;
        };
        if !fs
            .tasks
            .iter()
            .any(|task| task.tier.is_some_and(|(of_task, _, _)| of_task == ft_idx))
        {
            continue;
        }
        let strengths = &mut rule.tier.as_mut().expect("tier").strengths;
        if strengths.is_bs_active() {
            for (of_band, bs_band) in strong_of_bands.iter_mut().zip(&strengths.bs_bands) {
                of_band[ft_idx] = Some(StrongOnBand::BitSliced(bs_band));
            }
        } else {
            let slots = strengths.strong.as_mut_slice();
            for (of_band, chunk) in strong_of_bands
                .iter_mut()
                .zip(slots.chunks_mut(band_pixels))
            {
                of_band[ft_idx] = Some(StrongOnBand::Dense(chunk));
            }
        }
    }
    let band_jobs: Vec<(usize, Vec<Option<StrongOnBand<'_>>>)> = strong_of_bands
        .into_iter()
        .enumerate()
        .filter(|(b, _)| plan.active_band_flags[*b])
        .collect();

    let run_bands = || -> Vec<All6BandFusedOut> {
        bands.run(band_jobs, |(band_idx, mut strong)| {
            let first_row = band_idx * BAND_ROWS;
            let countings = p1_countings
                .iter()
                .map(|stage| CountingOnBand::of_stage(stage, band_idx))
                .collect();
            run_fused_snaps_on_band(
                band_idx,
                first_row,
                BAND_ROWS.min(height - first_row),
                width,
                boxes_val,
                &plan,
                countings,
                &mut strong,
            )
        })
    };
    let run_bounds = || -> Vec<Option<Bounds>> {
        let eval_job = |job: &BoundsSnapJob| -> Option<Bounds> {
            let stage_of =
                |ci: usize| &*p1_countings[ctx.ci_to_p1[ci].expect("counting in p1_countings")];
            let stage = stage_of(job.ci);
            let parent = job
                .parent_ci
                .map(|pi| (&stage_of(pi).counter, stage.twin_detached.as_slice()));
            stage
                .counter
                .bounds_at_frame(parent, job.place, job.target_frame, job.target_wf)
        };
        if fs.bounds_jobs.len() >= 2 && !bands.is_single_threaded() {
            bands.run(fs.bounds_jobs.iter().collect(), eval_job)
        } else {
            fs.bounds_jobs.iter().map(eval_job).collect()
        }
    };
    let (band_outs, bounds) = if fs.bounds_jobs.is_empty() {
        (run_bands(), Vec::new())
    } else {
        bands.join(run_bands, run_bounds)
    };
    let (tasks, _) = fold_fused_band_outs(
        band_outs,
        fs.tasks.len(),
        0,
        boxes_val.columns(),
        height.div_ceil(boxes_val.side()),
    );
    (tasks, bounds)
}

/// Checks whether batch `N`'s `fused_snaps` can execute band-locally at the top of batch `N+1`'s
/// `run_all6_p1_parts` without any dense-counter fallback or `Dense<->BitSliced` tier conversion.
fn can_fuse_snaps_into_p1(
    ctx: &All6FusedSnapsContext<'_>,
    p1_countings: &[&mut super::counting::CountingStage],
    rules: &[super::rule_state::RuleState],
    counting_for: &[usize],
    ci_to_batch: &[Option<usize>],
    plan: &All6BatchPlan,
    width: usize,
) -> bool {
    if !width.is_multiple_of(64) || ctx.k_prev == 0 {
        return false;
    }
    let fs = ctx.fs;
    if fs.tasks_by_frame.len() != ctx.k_prev {
        return false;
    }
    let units = u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
    for task in &fs.tasks {
        let Some(p1_idx) = ctx.ci_to_p1[task.ci] else {
            return false;
        };
        if !p1_countings[p1_idx].counter.is_bitsliced() {
            return false;
        }
        if let Some(pi) = task.parent_ci {
            let Some(parent_p1) = ctx.ci_to_p1[pi] else {
                return false;
            };
            if !p1_countings[parent_p1].counter.is_bitsliced()
                || plan.twin_parent_pos[p1_idx] != Some(parent_p1)
            {
                return false;
            }
        }
        if let Some((ft_idx, _, _)) = task.tier {
            let Some(tm_prev) = ctx.tier_metas_prev.get(ft_idx) else {
                return false;
            };
            let Some(rule) = rules.get(tm_prev.rule_idx) else {
                return false;
            };
            let Some(tier) = rule.tier.as_ref() else {
                return false;
            };
            let lum_ci = counting_for[rule.kinds[0].counting];
            let Some(bpos) = ci_to_batch[lum_ci] else {
                return false;
            };
            let allow_bs = p1_countings[bpos].counter.bs_band(0).is_some();
            let change_limit = u64::from(tier.strengths.limit().change_cd_m2) * units;
            let simple_sdr = allow_bs
                && tier.strengths.limit().bright_state_share.is_none()
                && change_limit < u64::from(i32::MAX as u32);
            // If `split_all6_bands_mut` would convert between Dense and BitSliced, fall back to
            // standalone `run_all6_fused_snaps` before `split_all6_bands_mut` runs.
            if tier.strengths.is_bs_active() != simple_sdr {
                return false;
            }
        }
    }
    for bjob in &fs.bounds_jobs {
        if bjob.f >= ctx.k_prev {
            return false;
        }
        let Some(p1_idx) = ctx.ci_to_p1[bjob.ci] else {
            return false;
        };
        if !p1_countings[p1_idx].counter.is_bitsliced() {
            return false;
        }
        if let Some(pi) = bjob.parent_ci {
            let Some(parent_p1) = ctx.ci_to_p1[pi] else {
                return false;
            };
            if !p1_countings[parent_p1].counter.is_bitsliced()
                || plan.twin_parent_pos[p1_idx] != Some(parent_p1)
            {
                return false;
            }
        }
    }
    true
}

/// Precomputes active-band flags, walker eligibility, and per-frame indices of the `bounds_jobs`
/// that run band by band, for [`run_fused_snaps_on_band`].
fn prepare_fused_snaps_band_plan<'a>(
    ctx: All6FusedSnapsContext<'a>,
    bounds_jobs: &[BoundsSnapJob],
    p1_countings: &[&mut super::counting::CountingStage],
    num_bands: usize,
) -> FusedSnapsBandPlan<'a> {
    let fs = ctx.fs;
    let mut active_band_flags = vec![false; num_bands];
    let mut bounds_by_frame: Vec<Vec<usize>> = (0..ctx.k_prev).map(|_| Vec::new()).collect();
    let mut ci_frame_mask = vec![0_u32; ctx.ci_to_p1.len()];

    for (f, t_list) in fs.tasks_by_frame.iter().enumerate() {
        let fbit = 1_u32 << (f & 31);
        for &t_idx in t_list {
            let task = &fs.tasks[t_idx];
            ci_frame_mask[task.ci] |= fbit;
            if let Some(pi) = task.parent_ci {
                ci_frame_mask[pi] |= fbit;
            }
            let c_st =
                &*p1_countings[ctx.ci_to_p1[task.ci].expect("task counting in p1_countings")];
            let p_st = task.parent_ci.map(|pi| {
                &*p1_countings[ctx.ci_to_p1[pi].expect("parent counting in p1_countings")]
            });
            for (b, flag) in active_band_flags.iter_mut().enumerate() {
                if !*flag
                    && (c_st.counter.band_newest_at(b, task.place) >= task.target_wf
                        || p_st.is_some_and(|p| {
                            p.counter.band_newest_at(b, task.place) >= task.target_wf
                        }))
                {
                    *flag = true;
                }
            }
        }
    }
    for (j_idx, bjob) in bounds_jobs.iter().enumerate() {
        bounds_by_frame[bjob.f].push(j_idx);
        let fbit = 1_u32 << (bjob.f & 31);
        ci_frame_mask[bjob.ci] |= fbit;
        if let Some(pi) = bjob.parent_ci {
            ci_frame_mask[pi] |= fbit;
        }
        let c_st = &*p1_countings[ctx.ci_to_p1[bjob.ci].expect("bounds counting in p1_countings")];
        let p_st = bjob
            .parent_ci
            .map(|pi| &*p1_countings[ctx.ci_to_p1[pi].expect("parent counting in p1_countings")]);
        for (b, flag) in active_band_flags.iter_mut().enumerate() {
            if !*flag
                && (c_st.counter.band_newest_at(b, bjob.place) >= bjob.target_wf
                    || p_st
                        .is_some_and(|p| p.counter.band_newest_at(b, bjob.place) >= bjob.target_wf))
            {
                *flag = true;
            }
        }
    }
    let ci_use_walker: Vec<bool> = ci_frame_mask.iter().map(|&m| m.count_ones() >= 2).collect();
    FusedSnapsBandPlan {
        ctx,
        active_band_flags,
        ci_use_walker,
        bounds_by_frame,
    }
}

/// Computes the exact band-local bounding box of pixels with `> place` runs in
/// `[target_wf, target_frame]` for a bit-sliced band (with optional twin parent).
/// Unioning the returned `Option<Bounds>` across all bands is bit-identical to
/// `Counter::bounds_at_frame`, unless `known` gives bounds that may be taken for part of it: then
/// the blocks inside of them aren't read, and the union holds every pixel and stays
/// within the rectangle around those bounds and the area's own.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "band-local bit-sliced 3-pass bounds matching Counter::bounds_at_frame"
)]
fn bounds_at_frame_bs_band(
    bs: &crate::flash::counting_bs::BitSlicedBand,
    parent: Option<(&crate::flash::counting_bs::BitSlicedBand, &[u64])>,
    self_cnt: Option<&crate::flash::counting_bs::BandCounts>,
    parent_cnt: Option<&crate::flash::counting_bs::BandCounts>,
    width: usize,
    first_row: usize,
    rows: usize,
    place: usize,
    target_frame: FrameNumber,
    target_wf: FrameNumber,
    known: Option<Bounds>,
) -> Option<Bounds> {
    let blocks_per_row = width / 64;
    let thresh = place + 1;
    let use_fast_cnt = self_cnt.is_some() && (parent.is_none() || parent_cnt.is_some());
    let self_dp = (!use_fast_cnt).then(|| bs.build_delta_plan(target_frame, target_wf));
    let parent_dp = (!use_fast_cnt)
        .then(|| parent.map(|(p, _)| p.build_delta_plan(target_frame, target_wf)))
        .flatten();
    let block_mask = |row: usize, bx: usize| -> u64 {
        let blk = row * blocks_per_row + bx;
        if use_fast_cnt {
            let c = match parent {
                Some((_, det)) if (det[blk >> 6] >> (blk & 63)) & 1 == 0 => {
                    parent_cnt.expect("parent cnt").of(blk)
                }
                _ => self_cnt.expect("self cnt").of(blk),
            };
            crate::flash::counting_bs::cnt_ge_mask(&c, thresh)
        } else {
            match parent {
                Some((p, det)) if (det[blk >> 6] >> (blk & 63)) & 1 == 0 => p
                    .active_mask_with_plan(
                        blk,
                        parent_dp.as_ref().expect("parent delta plan"),
                        thresh,
                    ),
                _ => bs.active_mask_with_plan(
                    blk,
                    self_dp.as_ref().expect("self delta plan"),
                    thresh,
                ),
            }
        }
    };

    // Pass 1: Top-down to find `top` and initial `(left, right)`, down to the known rows.
    let [mut top, mut bottom, mut left, mut right] = known
        .map_or([usize::MAX, 0, width, 0], |known| {
            [known.top, known.bottom, known.left, known.right].map(|edge| edge as usize)
        });
    let known_rows = known.map(|_| (top - first_row, bottom - first_row));
    'top: for row in 0..known_rows.map_or(rows, |(from, _)| from) {
        for bx in 0..blocks_per_row {
            let m = block_mask(row, bx);
            if m != 0 {
                top = first_row + row;
                left = left.min(bx * 64 + m.trailing_zeros() as usize);
                right = right.max(bx * 64 + (64 - m.leading_zeros() as usize));
                for bx2 in (bx + 1..blocks_per_row).rev() {
                    let m2 = block_mask(row, bx2);
                    if m2 != 0 {
                        right = right.max(bx2 * 64 + (64 - m2.leading_zeros() as usize));
                        break;
                    }
                }
                break 'top;
            }
        }
    }
    if top == usize::MAX {
        return None;
    }

    // Pass 2: Bottom-up to find `bottom` and widen `(left, right)`, up to the known rows.
    bottom = bottom.max(top + 1);
    let top_local = top - first_row;
    'bot: for row in (known_rows.map_or(top_local + 1, |(_, to)| to)..rows).rev() {
        for bx in 0..blocks_per_row {
            let m = block_mask(row, bx);
            if m != 0 {
                bottom = first_row + row + 1;
                left = left.min(bx * 64 + m.trailing_zeros() as usize);
                right = right.max(bx * 64 + (64 - m.leading_zeros() as usize));
                for bx2 in (bx + 1..blocks_per_row).rev() {
                    let m2 = block_mask(row, bx2);
                    if m2 != 0 {
                        right = right.max(bx2 * 64 + (64 - m2.leading_zeros() as usize));
                        break;
                    }
                }
                break 'bot;
            }
        }
    }

    // Pass 3: Outer columns ONLY, on each row that the passes above may not have read in full.
    let (r0, r1) = match known {
        Some(_) => (top_local, bottom - first_row),
        None => (top_local + 1, bottom - 1 - first_row),
    };
    if (left > 0 || right < width) && r0 < r1 {
        for row in r0..r1 {
            if left > 0 {
                let bx_end = left.div_ceil(64);
                for bx in 0..bx_end {
                    let m = block_mask(row, bx);
                    if m != 0 {
                        left = left.min(bx * 64 + m.trailing_zeros() as usize);
                        break;
                    }
                }
            }
            if right < width {
                let bx_start = right / 64;
                for bx in (bx_start..blocks_per_row).rev() {
                    let m = block_mask(row, bx);
                    if m != 0 {
                        right = right.max(bx * 64 + (64 - m.leading_zeros() as usize));
                        break;
                    }
                }
            }
            if left == 0 && right == width {
                break;
            }
        }
    }

    Some(Bounds {
        left: u32::try_from(left).expect("left fits u32"),
        top: u32::try_from(top).expect("top fits u32"),
        right: u32::try_from(right).expect("right fits u32"),
        bottom: u32::try_from(bottom).expect("bottom fits u32"),
    })
}

/// What the snapshots of earlier frames read of one counter on one band.
#[derive(Clone, Copy)]
struct CountingOnBand<'a> {
    /// The newest frame recorded at each place of the ring.
    newest: &'a [FrameNumber],
    /// The runs, where the counter keeps them in bit slices.
    bit_slices: Option<&'a crate::flash::counting_bs::BitSlicedBand>,
    /// One bit per block of a twin that no longer follows its parent.
    detached: Option<&'a [u64]>,
    /// The counter of the whole frame, which alone gives access to runs that are not in bit
    /// slices. `None` during batch `N+1`, which only takes snapshots of bit slices.
    stage: Option<&'a super::counting::CountingStage>,
}

impl<'a> CountingOnBand<'a> {
    fn of_stage(stage: &'a super::counting::CountingStage, band_idx: usize) -> Self {
        Self {
            newest: stage.counter.newest_on_band(band_idx),
            bit_slices: stage.counter.bs_band(band_idx),
            detached: stage.twin_detached.get(band_idx).map(Vec::as_slice),
            stage: Some(stage),
        }
    }

    fn of_ring(ring: &'a BandRing<'_>, detached: Option<&'a [u64]>) -> Self {
        Self {
            newest: ring.newest_of_bit_slices(),
            bit_slices: ring.bs_ref(),
            detached,
            stage: None,
        }
    }

    /// Whether a pixel of the band can have more than `place` runs since `window_from`.
    fn may_count(&self, place: usize, window_from: FrameNumber) -> bool {
        self.newest.get(place).copied().unwrap_or(0) >= window_from
    }
}

/// How strong the runs of one tier are on one band. The dense form is mutable, because the
/// snapshots take back what the batch wrote, frame by frame, and write it again at the end.
enum StrongOnBand<'a> {
    BitSliced(&'a BitSlicedStrengthBand),
    Dense(&'a mut [crate::flash::tier::StrengthSlot]),
}

impl<'a> StrongOnBand<'a> {
    fn of_tier(tier: &'a mut All6TierBand<'_>) -> Self {
        match tier {
            All6TierBand::BitSliced(bs_band, _) => Self::BitSliced(bs_band),
            All6TierBand::Dense((slots, _, _)) => Self::Dense(slots),
        }
    }

    fn as_strong_ref(&self) -> TierStrongRef<'_> {
        match self {
            Self::BitSliced(bs_band) => TierStrongRef::BitSliced(bs_band),
            Self::Dense(slots) => TierStrongRef::Dense(slots),
        }
    }
}

/// The counter that a snapshot reads on one band, with its parent where it is a twin that no
/// longer follows it everywhere.
#[derive(Clone, Copy)]
struct SnapSource<'a> {
    ci: usize,
    own: CountingOnBand<'a>,
    parent: Option<(usize, CountingOnBand<'a>)>,
}

impl<'a> SnapSource<'a> {
    fn detached(&self) -> &'a [u64] {
        self.own.detached.expect("a twin has detached blocks")
    }

    /// The parent's bit slices and the blocks that do not follow them.
    fn parent_bit_slices(
        &self,
    ) -> Option<(&'a crate::flash::counting_bs::BitSlicedBand, &'a [u64])> {
        self.parent.map(|(_, parent)| {
            (
                parent.bit_slices.expect("parent bit-sliced band"),
                self.detached(),
            )
        })
    }
}

/// The counters of one band while the snapshots go back frame by frame.
struct SnapCountings<'a> {
    ci_to_p1: &'a [Option<usize>],
    ci_use_walker: &'a [bool],
    countings: Vec<CountingOnBand<'a>>,
    /// Whether every block of a twin still follows its parent, once asked.
    attached: Vec<Option<bool>>,
    walkers: Vec<Option<crate::flash::counting_bs::BandCntWalker<'a>>>,
}

impl<'a> SnapCountings<'a> {
    fn new(plan: &'a FusedSnapsBandPlan<'_>, countings: Vec<CountingOnBand<'a>>) -> Self {
        Self {
            ci_to_p1: plan.ctx.ci_to_p1,
            ci_use_walker: &plan.ci_use_walker,
            attached: vec![None; countings.len()],
            countings,
            walkers: plan.ctx.ci_to_p1.iter().map(|_| None).collect(),
        }
    }

    /// The counter to read for `ci`, or `None` where no pixel of the band can have more than
    /// `place` runs in the window. A twin that follows its parent everywhere is read from it.
    fn source(
        &mut self,
        ci: usize,
        parent_ci: Option<usize>,
        place: usize,
        window_from: FrameNumber,
    ) -> Option<SnapSource<'a>> {
        let p1 = self.ci_to_p1[ci].expect("counting in p1_countings");
        let own = self.countings[p1];
        let parent = parent_ci.map(|pi| {
            let parent_p1 = self.ci_to_p1[pi].expect("parent counting in p1_countings");
            (pi, self.countings[parent_p1])
        });
        let mut source = SnapSource { ci, own, parent };
        if let Some((pi, parent)) = parent
            && *self.attached[p1]
                .get_or_insert_with(|| source.detached().iter().all(|&word| word == 0))
        {
            source = SnapSource {
                ci: pi,
                own: parent,
                parent: None,
            };
        }
        (source.own.may_count(place, window_from)
            || source
                .parent
                .is_some_and(|(_, parent)| parent.may_count(place, window_from)))
        .then_some(source)
    }

    /// Steps the running counts of a source back to one frame, for the counters that more than
    /// one frame reads.
    fn step_to(&mut self, source: &SnapSource<'a>, frame: FrameNumber, window_from: FrameNumber) {
        for (ci, counting) in core::iter::once((source.ci, source.own)).chain(source.parent) {
            if self.ci_use_walker[ci]
                && let Some(bs) = counting.bit_slices
            {
                self.walkers[ci]
                    .get_or_insert_with(|| crate::flash::counting_bs::BandCntWalker::new(bs))
                    .step_to(frame, window_from);
            }
        }
    }

    fn walkers_of(
        &self,
        source: &SnapSource<'a>,
    ) -> [Option<&crate::flash::counting_bs::BandCntWalker<'a>>; 2] {
        [
            self.walkers[source.ci].as_ref(),
            source.parent.and_then(|(pi, _)| self.walkers[pi].as_ref()),
        ]
    }
}

/// Counts the transitions of each box of one band on the pixels with enough runs, for a counter
/// in bit slices, whose frames are a multiple of 64 pixels wide. `None` where no such pixel has
/// a transition.
#[expect(
    clippy::too_many_arguments,
    reason = "one hot loop over the marked blocks and one over all blocks, on the same counts"
)]
fn balance_boxes_on_band(
    first_row: usize,
    rows: usize,
    width: usize,
    (boxes_val, rise_b, fall_b): (crate::flash::balance::Boxes, &[u64], &[u64]),
    task: &FusedSnapTask,
    own_bs: &crate::flash::counting_bs::BitSlicedBand,
    source: &SnapSource<'_>,
    [self_walker, parent_walker]: [Option<&crate::flash::counting_bs::BandCntWalker<'_>>; 2],
) -> Option<BatchOverSnap> {
    use crate::flash::counting_bs::{BandCntWalker, add_block_to_boxes, cnt_ge_mask};

    let box_side = boxes_val.side();
    let box_cols = boxes_val.columns();
    let box_aligned = box_side.is_multiple_of(64);
    let blocks_per_row = width / 64;
    let first_box_row = first_row / box_side;
    let b_rows = (first_row + rows).div_ceil(box_side) - first_box_row;
    let thresh = task.place + 1;
    let self_cnt = self_walker.map(BandCntWalker::cnt);
    let parent_cnt = parent_walker.map(BandCntWalker::cnt);

    let mut box_counts: Vec<[u32; 2]> = Vec::new();
    let mut add = |row: usize, bx: usize, active: u64, r_mask: u64, f_mask: u64| {
        if active == 0 {
            return;
        }
        if box_counts.is_empty() {
            box_counts.resize(box_cols * b_rows, [0_u32; 2]);
        }
        let box_row = (first_row + row) / box_side - first_box_row;
        add_block_to_boxes(
            &mut box_counts[box_row * box_cols..][..box_cols],
            bx * 64,
            box_side,
            box_aligned,
            [r_mask & active, f_mask & active],
        );
    };

    let self_ge4 = if source.parent.is_none() && thresh >= 4 {
        self_walker.and_then(BandCntWalker::blk_ge4)
    } else {
        None
    };
    if let (Some(sc), Some(ge4)) = (self_cnt, self_ge4) {
        let max_blk = rows * blocks_per_row;
        let mut row = 0_usize;
        let mut row_end = blocks_per_row;
        for (bw, &word) in ge4[..max_blk.div_ceil(64)].iter().enumerate() {
            let mut m = word;
            while m != 0 {
                let blk = (bw << 6) + m.trailing_zeros() as usize;
                m &= m - 1;
                if blk >= max_blk {
                    break;
                }
                while blk >= row_end {
                    row += 1;
                    row_end += blocks_per_row;
                }
                let (r_mask, f_mask) = (rise_b[blk], fall_b[blk]);
                let cand = r_mask | f_mask;
                if cand != 0 {
                    let bx = blk + blocks_per_row - row_end;
                    add(
                        row,
                        bx,
                        cnt_ge_mask(&sc.of(blk), thresh) & cand,
                        r_mask,
                        f_mask,
                    );
                }
            }
        }
    } else {
        // Without running counts for every counter it reads, the band goes back in one step.
        let has_counts = self_cnt.is_some() && (source.parent.is_none() || parent_cnt.is_some());
        let delta_plan = |bs: &crate::flash::counting_bs::BitSlicedBand| {
            (!has_counts).then(|| bs.build_delta_plan(task.target_frame, task.target_wf))
        };
        let own = (own_bs, self_cnt, delta_plan(own_bs));
        let parent = source
            .parent_bit_slices()
            .map(|(bs, det)| ((bs, parent_cnt, delta_plan(bs)), det));
        for row in 0..rows {
            for bx in 0..blocks_per_row {
                let blk = row * blocks_per_row + bx;
                let (r_mask, f_mask) = (rise_b[blk], fall_b[blk]);
                let cand = r_mask | f_mask;
                if cand == 0 {
                    continue;
                }
                let (bs, cnt, plan) = match &parent {
                    Some((parent, det)) if (det[blk >> 6] >> (blk & 63)) & 1 == 0 => parent,
                    _ => &own,
                };
                let active = match plan {
                    Some(plan) => bs.active_mask_with_plan(blk, plan, thresh),
                    None => cnt_ge_mask(&cnt.expect("running counts").of(blk), thresh),
                } & cand;
                add(row, bx, active, r_mask, f_mask);
            }
        }
    }
    (!box_counts.is_empty()).then(|| BatchOverSnap {
        area: FlashArea::default(),
        first_box_row,
        box_counts,
        tier: None,
    })
}

/// A snapshot this band already took for a frame, which a later task of the frame may reuse.
#[derive(Clone, Copy, Default)]
struct ComputedBandTask {
    ci: usize,
    place: usize,
    ef: Option<u32>,
    bal_di: Option<usize>,
    bal_only: bool,
    t_idx: usize,
}

/// Takes the snapshot of `task` from an earlier one of the same counter and place, and returns
/// whether one holds all of it. The band can also have nothing to show for both.
fn reuse_computed_snap(
    t_idx: usize,
    task: &FusedSnapTask,
    ci: usize,
    computed: &[ComputedBandTask],
    out: &mut [Option<BatchOverSnap>],
) -> bool {
    for prev in computed
        .iter()
        .filter(|prev| prev.ci == ci && prev.place == task.place)
    {
        let prev_snap = out[prev.t_idx].as_ref();
        if !prev.bal_only && prev_snap.is_none() {
            return true;
        }
        if task.balance_only {
            if prev.bal_di == task.balance_di && task.balance_di.is_some() {
                out[t_idx] = prev_snap
                    .filter(|snap| !snap.box_counts.is_empty())
                    .map(|snap| BatchOverSnap {
                        area: FlashArea::default(),
                        first_box_row: snap.first_box_row,
                        box_counts: snap.box_counts.clone(),
                        tier: None,
                    });
                return true;
            }
        } else if let Some(snap) = prev_snap.filter(|_| !prev.bal_only)
            && task.tier.is_none()
            && (task.ef.is_none() || task.ef == prev.ef)
            && (task.balance_di.is_none() || task.balance_di == prev.bal_di)
        {
            let mut area = snap.area;
            if task.ef.is_none() {
                area.under[2] = area.under[0];
                area.under[3] = area.under[1];
            }
            let (first_box_row, box_counts) = if task.balance_di.is_some() {
                (snap.first_box_row, snap.box_counts.clone())
            } else {
                (0, Vec::new())
            };
            out[t_idx] = Some(BatchOverSnap {
                area,
                first_box_row,
                box_counts,
                tier: None,
            });
            return true;
        }
    }
    false
}

/// Runs batch `N`'s historical over-limit, tier, balance, and bounds snapshots on a single band,
/// from its newest frame back to its oldest. Leaves the tiers as it found them.
///
/// It runs at the top of batch `N+1`'s `run_all6_p1_parts`, before `begin_batch_frames_with_undo`
/// mutates the band, or for all bands at once in [`run_all6_fused_snaps`].
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "band-local fused historical snapshots sharing walkers and L2-hot counter/tier state with p1(N+1)"
)]
fn run_fused_snaps_on_band(
    band_idx: usize,
    first_row: usize,
    rows: usize,
    width: usize,
    boxes_val: crate::flash::balance::Boxes,
    fp: &FusedSnapsBandPlan<'_>,
    countings: Vec<CountingOnBand<'_>>,
    strong: &mut [Option<StrongOnBand<'_>>],
) -> All6BandFusedOut {
    let ctx = fp.ctx;
    let fs = ctx.fs;
    let k_prev = ctx.k_prev;
    let first_px = first_row * width;

    let mut out: Vec<Option<BatchOverSnap>> = vec![None; fs.tasks.len()];
    let mut bounds_out: Vec<Option<Bounds>> = vec![None; fs.bounds_jobs.len()];
    let undo_band = fs.band_tier_undo.get(band_idx);
    let mut countings = SnapCountings::new(fp, countings);

    for f in (0..k_prev).rev() {
        if f + 1 < k_prev
            && let Some(ub) = undo_band
        {
            for (ft_u8, log) in &ub[f + 1] {
                if let Some(StrongOnBand::Dense(slots)) = &mut strong[usize::from(*ft_u8)] {
                    for &(px, old_packed, _) in log.iter().rev() {
                        slots[px as usize - first_px].0 = old_packed;
                    }
                }
            }
        }
        let mut computed = [ComputedBandTask::default(); 12];
        let mut n_computed = 0_usize;

        for &t_idx in &fs.tasks_by_frame[f] {
            let task = &fs.tasks[t_idx];
            let Some(source) =
                countings.source(task.ci, task.parent_ci, task.place, task.target_wf)
            else {
                continue;
            };
            let bal_src = task.balance_di.and_then(|di| {
                let of_bands = if di == fs.wcag_di {
                    &ctx.wcag_packed_ref[f]
                } else {
                    &ctx.reduced_ref[f].packed_last_lum_all[di]
                };
                let (rise, fall) = of_bands.get(band_idx)?.as_ref()?;
                Some((boxes_val, rise.as_slice(), fall.as_slice()))
            });
            if task.balance_only && bal_src.is_none() {
                continue;
            }
            if source.parent.is_none()
                && reuse_computed_snap(t_idx, task, source.ci, &computed[..n_computed], &mut out)
            {
                continue;
            }
            countings.step_to(&source, task.target_frame, task.target_wf);
            let walkers = countings.walkers_of(&source);
            out[t_idx] = if task.balance_only
                && let Some(bal_src) = bal_src
                && let Some(bs) = source.own.bit_slices
            {
                balance_boxes_on_band(first_row, rows, width, bal_src, task, bs, &source, walkers)
            } else {
                let tier_arg = task.tier.map(|(ft_idx, fast_place, need_since)| {
                    let of_tier = strong[ft_idx].as_ref().expect("band tier slice");
                    (fast_place, of_tier.as_strong_ref(), need_since)
                });
                if let Some(bs) = source.own.bit_slices {
                    bs.over_snapshot_at_frame_band(
                        source.parent_bit_slices(),
                        walkers[0],
                        walkers[1],
                        task.ring,
                        width,
                        first_row,
                        rows,
                        task.place,
                        task.ef,
                        tier_arg,
                        bal_src,
                        task.target_frame,
                        task.target_wf,
                    )
                } else {
                    let stage = source.own.stage.expect("runs outside bit slices");
                    let parent = source.parent.map(|(_, parent)| {
                        let of_parent = parent.stage.expect("runs outside bit slices");
                        (&of_parent.counter, stage.twin_detached.as_slice())
                    });
                    stage.counter.over_snapshot_at_frame_band(
                        parent,
                        band_idx,
                        task.ring,
                        task.place,
                        task.ef,
                        tier_arg,
                        bal_src,
                        task.target_frame,
                        task.target_wf,
                    )
                }
            };
            if source.parent.is_none() && n_computed < computed.len() {
                computed[n_computed] = ComputedBandTask {
                    ci: source.ci,
                    place: task.place,
                    ef: task.ef,
                    bal_di: task.balance_di,
                    bal_only: task.balance_only,
                    t_idx,
                };
                n_computed += 1;
            }
        }

        // The bounds of the frame, from the counts already stepped to it above.
        for &j_idx in &fp.bounds_by_frame[f] {
            let bjob = &fs.bounds_jobs[j_idx];
            let band = Bounds {
                left: 0,
                top: u32::try_from(first_row).expect("a row fits 32 bits"),
                right: u32::try_from(width).expect("a column fits 32 bits"),
                bottom: u32::try_from(first_row + rows).expect("a row fits 32 bits"),
            };
            let known = match bjob.needed {
                BoundsNeeded::Outside(known) => known.intersection(band),
                _ => None,
            };
            if known == Some(band) {
                bounds_out[j_idx] = known;
                continue;
            }
            let Some(source) =
                countings.source(bjob.ci, bjob.parent_ci, bjob.place, bjob.target_wf)
            else {
                continue;
            };
            countings.step_to(&source, bjob.target_frame, bjob.target_wf);
            let [self_cnt, parent_cnt] = countings
                .walkers_of(&source)
                .map(|walker| walker.map(crate::flash::counting_bs::BandCntWalker::cnt));
            bounds_out[j_idx] = bounds_at_frame_bs_band(
                source.own.bit_slices.expect("bitsliced band"),
                source.parent_bit_slices(),
                self_cnt,
                parent_cnt,
                width,
                first_row,
                rows,
                bjob.place,
                bjob.target_frame,
                bjob.target_wf,
                known,
            );
        }
    }

    if let Some(ub) = undo_band {
        for (ft_u8, log) in ub.iter().skip(1).flatten() {
            if let Some(StrongOnBand::Dense(slots)) = &mut strong[usize::from(*ft_u8)] {
                for &(px, _, new_packed) in log {
                    slots[px as usize - first_px].0 = new_packed;
                }
            }
        }
    }

    All6BandFusedOut {
        tasks: out,
        bounds: bounds_out,
    }
}

/// Folds per-band fused snapshot outputs in ascending band order into the final
/// `(merged_tasks, merged_bounds)` matching standalone `run_all6_fused_snaps`.
fn fold_fused_band_outs(
    band_outs: Vec<All6BandFusedOut>,
    num_tasks: usize,
    num_bounds: usize,
    box_cols: usize,
    total_box_rows: usize,
) -> FusedSnapsOut {
    let mut merged_tasks: Vec<Option<BatchOverSnap>> = vec![None; num_tasks];
    let mut merged_bounds: Vec<Option<Bounds>> = vec![None; num_bounds];
    for band_out in band_outs {
        for (t_idx, snap_opt) in band_out.tasks.into_iter().enumerate() {
            if let Some(snap) = snap_opt {
                merge_over_snap_prealloc(&mut merged_tasks[t_idx], snap, box_cols, total_box_rows);
            }
        }
        for (j_idx, b_opt) in band_out.bounds.into_iter().enumerate() {
            if let Some(b) = b_opt {
                merged_bounds[j_idx] = Some(merged_bounds[j_idx].map_or(b, |prev| prev.union(b)));
            }
        }
    }
    (merged_tasks, merged_bounds)
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "Phase 1b runs RedCohorts, WCAG FinePattern (lum+red), and Trace SynchronyGate (lum+red) on disjoint Analyzer state"
)]
fn run_all6_p1b_parts(
    bands: &crate::bands::Bands,
    frame_size: crate::flash::admission::FrameSize,
    gate_val: super::Gate,
    boxes_val: crate::flash::balance::Boxes,
    plan_frames: &[All6FramePlan],
    sparse_ref: &[Vec<SparseCohortEntry>],
    merge_ref: &[Vec<Option<FrameNumber>>],
    cohorts_mut: &mut [super::red_cohorts::Cohorts],
    wcag_stage_opt: Option<(
        &mut super::counting::CountingStage,
        crate::flash::admission::FinePatternFilter,
        Window,
        AreaLimit,
    )>,
    wcag_red_stage_opt: Option<(
        &mut super::counting::CountingStage,
        crate::flash::admission::FinePatternFilter,
        Window,
        AreaLimit,
    )>,
    trace_stage_opt: Option<(&mut super::counting::CountingStage, Window)>,
    trace_red_stage_opt: Option<(&mut super::counting::CountingStage, Window)>,
    packed_ref: &[Vec<Option<PackedBandBits>>],
    gradual_ref: &[Vec<Option<Vec<u64>>>],
    both_ref: &[bool],
    any_ref: &[bool],
    wcag_red_sparse_ref: &[SparseRedFrame],
    rec_plans_ref: &[BandRecordPlan],
    trace_sync_ref: &[FrameNumber],
    trace_rej_ref: &[bool],
    trace_counts_ref: &[[usize; 2]],
    trace_packed_mut: Vec<Vec<Option<PackedBandBits>>>,
    trace_span_open_init: bool,
    trace_red_sparse_ref: &[SparseRedFrame],
    trace_red_sync_ref: &[FrameNumber],
    trace_red_rej_ref: &[bool],
    trace_red_span_open_init: bool,
) -> All6P1bOut {
    const RED_P1B_PAR_THRESHOLD: usize = 65_536;
    const COHORT_P1B_PAR_THRESHOLD: usize = 262_144;
    let k = plan_frames.len();
    let width = frame_size.width;
    let height = frame_size.height;
    let pixels = width * height;
    let num_bands = height.div_ceil(BAND_ROWS);

    let has_cohorts = !cohorts_mut.is_empty();
    let has_wcag = wcag_stage_opt.is_some();
    let has_wcag_red = wcag_red_stage_opt.is_some();
    let has_trace = trace_stage_opt.is_some();
    let has_trace_red = trace_red_stage_opt.is_some();

    let first_window_from = plan_frames.first().map_or(0, |fp| fp.window_from);
    let mut qualifying_ev: Vec<usize> = Vec::with_capacity(cohorts_mut.len());
    let mut active_cohorts = 0_usize;
    let mut active_cohort_ev = 0_usize;
    for cohort in cohorts_mut.iter() {
        let ri = cohort.settings.detection;
        let mut cohort_might_be_active = cohort.is_active_at(first_window_from);
        let mut q_ev = 0_usize;
        for f_sparse in sparse_ref {
            let total_ev = f_sparse[ri].0;
            if total_ev > 0 {
                let exceeds = cohort.settings.exceeds(total_ev);
                if exceeds || cohort_might_be_active {
                    q_ev += total_ev;
                    if exceeds {
                        cohort_might_be_active = true;
                    }
                }
            }
        }
        if q_ev > 0 {
            active_cohorts += 1;
            active_cohort_ev += q_ev;
        }
        qualifying_ev.push(q_ev);
    }
    let total_wcag_red_ev: usize = wcag_red_sparse_ref.iter().map(|(ev, _)| ev.len()).sum();
    let total_trace_red_ev: usize = trace_red_sparse_ref.iter().map(|(ev, _)| ev.len()).sum();

    let mut run_cohorts = || {
        if !has_cohorts {
            return Vec::new();
        }
        let run_one_cohort = |c_idx: usize,
                              cohort: &mut super::red_cohorts::Cohorts,
                              inner_bands: &crate::bands::Bands| {
            let ri = cohort.settings.detection;
            let mut out = Vec::with_capacity(k);
            for (f, fp) in plan_frames.iter().enumerate() {
                let arrival = Arrival {
                    at: FrameTime {
                        frame: fp.position,
                        timestamp: fp.timestamp,
                    },
                    window_from: fp.window_from,
                    merge_from: merge_ref[c_idx][f],
                };
                let (total_ev, ref band_evs) = sparse_ref[f][ri];
                cohort.advance_sparse_bands(
                    band_evs,
                    total_ev,
                    pixels,
                    fp.number,
                    arrival,
                    frame_size,
                    inner_bands,
                );
                out.push((cohort.count, cohort.area));
            }
            out
        };
        if active_cohorts <= 1
            || active_cohort_ev < COHORT_P1B_PAR_THRESHOLD
            || bands.is_single_threaded()
        {
            let local_bands = crate::bands::Bands::new(width);
            cohorts_mut
                .iter_mut()
                .enumerate()
                .map(|(c_idx, cohort)| run_one_cohort(c_idx, cohort, &local_bands))
                .collect()
        } else {
            let local_bands = crate::bands::Bands::new(width);
            let mut results: Vec<Vec<(u32, Option<OverTheLimit>)>> =
                vec![Vec::new(); cohorts_mut.len()];
            let mut active_jobs = Vec::with_capacity(active_cohorts);
            for (c_idx, cohort) in cohorts_mut.iter_mut().enumerate() {
                if qualifying_ev[c_idx] == 0 {
                    results[c_idx] = run_one_cohort(c_idx, cohort, &local_bands);
                } else {
                    active_jobs.push((c_idx, cohort));
                }
            }
            let active_done = bands.run(active_jobs, |(c_idx, cohort)| {
                let worker_bands = crate::bands::Bands::new(width);
                (c_idx, run_one_cohort(c_idx, cohort, &worker_bands))
            });
            for (c_idx, out) in active_done {
                results[c_idx] = out;
            }
            results
        }
    };

    let run_wcag_lum = || {
        let (w_st, filter, wcag_win, wcag_area) = wcag_stage_opt?;
        let out = run_wcag_stage_p1b(
            bands,
            frame_size,
            gate_val,
            boxes_val,
            plan_frames,
            w_st,
            filter,
            wcag_win,
            wcag_area,
            false,
            packed_ref,
            gradual_ref,
            both_ref,
            any_ref,
            rec_plans_ref,
        );
        Some(out)
    };

    let run_wcag_red = || {
        let (w_st, filter, wcag_win, wcag_area) = wcag_red_stage_opt?;
        let mut red_packed: Vec<Vec<Option<PackedBandBits>>> = Vec::with_capacity(k);
        let mut red_both: Vec<bool> = Vec::with_capacity(k);
        let mut red_any: Vec<bool> = Vec::with_capacity(k);
        for (events, dir_counts) in wcag_red_sparse_ref {
            red_any.push(!events.is_empty());
            red_both.push(dir_counts[0] > 0 && dir_counts[1] > 0);
            red_packed.push(pack_sparse_red_bands(events, width, height));
        }
        let empty_grad: Vec<Vec<Option<Vec<u64>>>> =
            (0..k).map(|_| vec![None; num_bands]).collect();
        let local_bands =
            (total_wcag_red_ev < RED_P1B_PAR_THRESHOLD).then(|| crate::bands::Bands::new(width));
        let eff_bands = local_bands.as_ref().unwrap_or(bands);
        let out = run_wcag_stage_p1b(
            eff_bands,
            frame_size,
            gate_val,
            boxes_val,
            plan_frames,
            w_st,
            filter,
            wcag_win,
            wcag_area,
            true,
            &red_packed,
            &empty_grad,
            &red_both,
            &red_any,
            rec_plans_ref,
        );
        Some(out)
    };

    let run_trace_lum = || {
        let (t_st, trace_win) = trace_stage_opt?;
        let out = run_trace_stage_p1b(
            bands,
            frame_size,
            gate_val,
            boxes_val,
            plan_frames,
            t_st,
            trace_win,
            false,
            trace_sync_ref,
            trace_rej_ref,
            trace_counts_ref,
            trace_packed_mut,
            trace_span_open_init,
        );
        Some(out)
    };

    let run_trace_red = || {
        let (t_st, trace_win) = trace_red_stage_opt?;
        let mut red_counts: Vec<[usize; 2]> = Vec::with_capacity(k);
        let mut red_packed: Vec<Vec<Option<PackedBandBits>>> = Vec::with_capacity(k);
        for (f, (events, counts)) in trace_red_sparse_ref.iter().enumerate() {
            red_counts.push(*counts);
            if trace_red_rej_ref[f] || events.is_empty() {
                red_packed.push(Vec::new());
            } else {
                red_packed.push(pack_sparse_red_bands(events, width, height));
            }
        }
        let local_bands =
            (total_trace_red_ev < RED_P1B_PAR_THRESHOLD).then(|| crate::bands::Bands::new(width));
        let eff_bands = local_bands.as_ref().unwrap_or(bands);
        let out = run_trace_stage_p1b(
            eff_bands,
            frame_size,
            gate_val,
            boxes_val,
            plan_frames,
            t_st,
            trace_win,
            true,
            trace_red_sync_ref,
            trace_red_rej_ref,
            &red_counts,
            red_packed,
            trace_red_span_open_init,
        );
        Some(out)
    };

    let heavy_red_pair =
        total_wcag_red_ev >= RED_P1B_PAR_THRESHOLD || total_trace_red_ev >= RED_P1B_PAR_THRESHOLD;
    let heavy_any_red = active_cohort_ev >= COHORT_P1B_PAR_THRESHOLD || heavy_red_pair;

    let run_red_pair = || {
        if has_wcag_red && has_trace_red && heavy_red_pair {
            bands.join(run_wcag_red, run_trace_red)
        } else {
            (run_wcag_red(), run_trace_red())
        }
    };
    let run_coh_and_reds = || {
        if has_cohorts && (has_wcag_red || has_trace_red) && heavy_any_red {
            let (c, (wr, tr)) = bands.join(run_cohorts, run_red_pair);
            (c, wr, tr)
        } else {
            let c = run_cohorts();
            let (wr, tr) = run_red_pair();
            (c, wr, tr)
        }
    };
    let run_wt = || {
        if has_wcag && has_trace {
            bands.join(run_wcag_lum, run_trace_lum)
        } else {
            (run_wcag_lum(), run_trace_lum())
        }
    };
    let ((cohort_results, wcag_red_done_opt, trace_red_done_opt), (wcag_done_opt, trace_done_opt)) =
        if has_wcag || has_trace {
            if heavy_any_red {
                bands.join(run_coh_and_reds, run_wt)
            } else {
                (run_coh_and_reds(), run_wt())
            }
        } else {
            (run_coh_and_reds(), (None, None))
        };

    let (trace_done_opt, mut recycled_trace_packed) = match trace_done_opt {
        Some((dec, rec)) => (Some(dec), rec),
        None => (None, Vec::new()),
    };
    let trace_red_done_opt = match trace_red_done_opt {
        Some((dec, rec)) => {
            recycled_trace_packed.extend(rec);
            Some(dec)
        }
        None => None,
    };

    All6P1bOut {
        cohort_results,
        wcag_done_opt,
        wcag_red_done_opt,
        trace_done_opt,
        trace_red_done_opt,
        recycled_trace_packed,
    }
}

impl Analyzer {
    #[inline]
    fn packed_u64_cap(&self) -> usize {
        (5440 / self.packed_u64_pool.len().max(1)).clamp(64, 80)
    }

    #[inline]
    fn recycle_packed_vec(&mut self, band: usize, v: Vec<u64>, overflow: &mut Vec<Vec<u64>>) {
        let cap = self.packed_u64_cap();
        if let Some(slot) = self.packed_u64_pool.get_mut(band)
            && slot.len() < cap
        {
            slot.push(v);
        } else {
            overflow.push(v);
        }
    }

    #[inline]
    fn recycle_packed_pair(
        &mut self,
        band: usize,
        pair: PackedBandBits,
        overflow: &mut Vec<Vec<u64>>,
    ) {
        let cap = self.packed_u64_cap();
        if let Some(slot) = self.packed_u64_pool.get_mut(band) {
            if slot.len() < cap {
                slot.push(pair.0);
            } else {
                overflow.push(pair.0);
            }
            if slot.len() < cap {
                slot.push(pair.1);
            } else {
                overflow.push(pair.1);
            }
        } else {
            overflow.push(pair.0);
            overflow.push(pair.1);
        }
    }

    fn recycle_packed_bands(
        &mut self,
        bands: Vec<Option<PackedBandBits>>,
        overflow: &mut Vec<Vec<u64>>,
    ) {
        for (band, opt) in bands.into_iter().enumerate() {
            if let Some(pair) = opt {
                self.recycle_packed_pair(band, pair, overflow);
            }
        }
    }

    /// Commits ordered per-frame Phase-2 state (`clock`, `photometries` summaries, `detections`,
    /// `red_detections`, `RedCohorts`, `WCAG`, `Trace`, whole-frame `AdmitAll` rules, async
    /// pattern draining, and `on_frame`) for batch `N`.
    #[expect(
        clippy::too_many_lines,
        reason = "ordered per-frame Phase 2 commit across all 6 standards"
    )]
    pub(super) fn commit_all6_p2(
        &mut self,
        prep: All6PreparedP1b,
        p1b_out: All6P1bOut,
        batch_offset: usize,
        on_frame: &mut dyn FnMut(usize, &mut Self),
    ) {
        #[cfg(test)]
        {
            self.max_committed_all6_batch =
                self.max_committed_all6_batch.max(prep.plan.frames.len());
            self.frames_in_batches += prep.plan.frames.len();
        }
        let All6PreparedP1b {
            plan,
            tier_metas,
            scene_metas,
            counting_for,
            reduced_frames,
            mut remaining_lum_q,
            mut remaining_frames,
            block_arcs,
            early_pattern_submitted,
            wcag_packed_all_frames,
            wcag_gradual_all_frames,
            mut trace_packed_all_frames,
            wcag_p1b_ready,
            wcag_red_p1b_ready,
            trace_p1b_ready,
            trace_red_p1b_ready,
            precomputed_all6,
            ..
        } = prep;
        let All6P1bOut {
            cohort_results,
            wcag_done_opt,
            wcag_red_done_opt,
            trace_done_opt,
            trace_red_done_opt,
            recycled_trace_packed,
        } = p1b_out;

        let k = plan.frames.len();
        let num_reds = self.red_detections.len();
        let frame_px = frame_pixels(self.frame);
        let area_limits: Arc<[AreaLimit]> = self.pattern_area_limits().into();
        let wcag_p1b_ci: Option<usize> = wcag_p1b_ready.map(|(wci, _, _, _)| wci);
        let wcag_red_p1b_ci: Option<usize> = wcag_red_p1b_ready.map(|(wci, _, _, _)| wci);
        let trace_p1b_ci: Option<usize> = trace_p1b_ready.map(|(tci, _)| tci);
        let trace_red_p1b_ci: Option<usize> = trace_red_p1b_ready.map(|(tci, _)| tci);
        let (wcag_p1b_adm_any, wcag_p1b_adm_grad, wcag_p1b_counts, wcag_p1b_failures) =
            wcag_done_opt.unwrap_or_default();
        let (wcag_red_adm_any, wcag_red_adm_grad, wcag_red_counts, wcag_red_failures) =
            wcag_red_done_opt.unwrap_or_default();
        let trace_p1b_by_f: Vec<Vec<TracePhase1bDecided>> =
            trace_done_opt.unwrap_or_else(|| (0..k).map(|_| Vec::new()).collect());
        let trace_red_p1b_by_f: Vec<Vec<TracePhase1bDecided>> =
            trace_red_done_opt.unwrap_or_else(|| (0..k).map(|_| Vec::new()).collect());

        // Phase 2: ordered per-frame commits across `f = 0..k`.
        let mut unpack_scratch: Vec<Option<Direction>> = Vec::new();
        let mut recycled_last_lum: Vec<Vec<Option<PackedBandBits>>> = Vec::new();

        let [block_arcs_0, block_arcs_1] = block_arcs;
        let width = self.frame.width;
        let height = self.frame.height;
        for (f, ((fp, rf), ((block_arc_0, block_arc_1), pre_all6_f))) in plan
            .frames
            .iter()
            .zip(reduced_frames)
            .zip(
                block_arcs_0
                    .into_iter()
                    .zip(block_arcs_1)
                    .zip(precomputed_all6),
            )
            .enumerate()
        {
            let number = fp.number;
            let advanced = self
                .clock
                .advance(fp.timestamp)
                .expect("clock validated during batch planning");
            debug_assert_eq!(advanced, number);
            self.offered_end = fp.next;
            let at = FrameTime {
                frame: fp.position,
                timestamp: fp.timestamp,
            };

            let packed_trace_all = if trace_p1b_ci.is_none() {
                core::mem::take(&mut trace_packed_all_frames[f])
            } else {
                Vec::new()
            };
            let ReducedBatchFrame {
                all_same_code,
                block_changed,
                min_lum,
                max_lum,
                any_red,
                deferred_red_popcount,
                deferred_red_bands,
                same_lum,
                mut cutoff_min,
                mut band_max,
                band_red,
                photo_changed,
                det_band_any,
                det_band_gradual,
                det_total_counts,
                red_band_any,
                red_total_counts,
                red_summary,
                sparse_reds_dirs,
                scene_totals,
                strong_turns,
                strong_turn_pixels,
                moving,
                tier_red_cells,
                levels,
                packed_last_lum_all,
                started,
                ..
            } = rf;
            // The batch updates a single red history.
            if let Some(history) = self.tier_red.first_mut() {
                for (first_cell, dates) in tier_red_cells {
                    history.record_cells(first_cell, &dates);
                }
            }
            for det_bands in packed_last_lum_all {
                if !det_bands.is_empty() {
                    recycled_last_lum.push(det_bands);
                }
            }

            let keep_summary_red = f + 4 >= k || fp.number >= plan.frames[k - 1].keep_from;
            self.same_code_values_as_before = all_same_code;
            for (pi, block_arc) in [block_arc_0, block_arc_1].into_iter().enumerate() {
                let p = &mut self.photometries[pi];
                let prev_blocks = core::mem::replace(&mut p.block_ranges, block_arc);
                p.recycle_block_ranges(prev_blocks);
                p.update_cutoffs(&cutoff_min[pi]);
                p.frame_min_luminance = min_lum[pi];
                p.frame_max_luminance = max_lum[pi];
                p.video_max_luminance = p.video_max_luminance.max(max_lum[pi]);
                p.same_luminance_as_before = same_lum[pi];
                p.fused_changed_bounds =
                    plan.photo_burst_limit[pi].map(|(limit, region_pixels)| {
                        (number, limit, region_pixels, photo_changed[pi])
                    });
                p.summaries.retain(|entry| entry.number >= fp.keep_from);
                p.summaries.push(FrameSummary {
                    number,
                    max_luminance: max_lum[pi],
                    any_red_own: any_red[pi],
                    any_red_bt709: false,
                    cutoff_min: core::mem::take(&mut cutoff_min[pi]),
                    band_max: core::mem::take(&mut band_max[pi]),
                    band_any_red_own: if keep_summary_red {
                        band_red[pi].to_vec()
                    } else {
                        Vec::new()
                    },
                });
                p.note_levels();
            }

            // Update detection summaries.
            let det_any_frame: [bool; 7] = core::array::from_fn(|di| det_band_any[di].any());
            for (rule, parts) in self.rules.iter_mut().zip(moving) {
                for (moving, parts) in rule.moving_counts.iter_mut().zip(parts) {
                    if let Some(moving) = moving {
                        moving.found = Some((number, parts));
                    }
                }
            }
            for (di, stage) in self.detections.iter_mut().enumerate() {
                stage.any_transition = det_any_frame[di];
                det_band_any[di].write_into(&mut stage.band_any);
                if stage.luminance_transition == LuminanceTransition::AdjacentExtrema {
                    stage.any_gradual = Some(det_band_gradual[di].any());
                    det_band_gradual[di].write_into(&mut stage.band_gradual);
                } else {
                    stage.any_gradual = None;
                    stage.band_gradual.clear();
                }
                stage.dir_counts =
                    (di == plan.turns[0] || di == plan.joint[0]).then_some(det_total_counts[di]);
            }
            for ri in 0..num_reds {
                let stage = &mut self.red_detections[ri];
                stage.any_transition = red_band_any[ri].any();
                red_band_any[ri].write_into(&mut stage.band_any);
                stage.transition_count = red_total_counts[ri][0] + red_total_counts[ri][1];
                stage.dir_counts = plan.red_needs_count[ri].then_some(red_total_counts[ri]);
                stage.record_summary(number, red_summary[ri]);
            }

            // Update tier strength frame markers and scene change counts (`batch_counts` records
            // were already applied in `prepare_all6_p1b`).
            for tmeta in &tier_metas {
                if let Some(tier) = self.rules[tmeta.rule_idx].tier.as_mut() {
                    tier.fused_strength_frame = Some(number);
                }
            }
            for (smeta, (rising, falling)) in scene_metas.iter().zip(scene_totals) {
                if let Some(scene) = self.rules[smeta.rule_idx].scene.as_mut() {
                    scene.fused_counts = Some((number, rising, falling));
                    if scene.turns.is_some() {
                        // Hardly any frame has enough of them, so the words are rarely made.
                        let enough = scene
                            .changes
                            .is_most_of_the_frame(strong_turn_pixels, frame_px);
                        let turns = (enough && !strong_turns.is_empty()).then(|| {
                            StrongTurns::of_blocks(&strong_turns, |band| {
                                let rows = self.frame.height - crate::bands::Bands::first_row(band);
                                (rows.min(BAND_ROWS) * self.frame.width).div_ceil(64)
                            })
                        });
                        scene.fused_turns = Some((number, turns));
                    }
                }
            }

            // Submit frame `f` to `AsyncPatternBounds` if not already early-submitted before Phase 1b.
            if f < early_pattern_submitted {
                if self.ledger.is_none() {
                    while !self.unresolved {
                        let next = self
                            .async_pattern
                            .as_mut()
                            .and_then(super::pattern_async::AsyncPatternBounds::try_take_ready);
                        let Some(done) = next else {
                            break;
                        };
                        self.apply_prescanned_pattern_frame(done);
                    }
                }
            } else {
                let q0 = remaining_lum_q[0].pop_front().expect("remaining lum_q 0");
                let q1 = remaining_lum_q[1].pop_front().expect("remaining lum_q 1");
                let frame_arc = remaining_frames.pop_front().expect("remaining batch frame");
                let bound_planes = [
                    crate::pattern::BoundPlane::Quantized {
                        q: q0,
                        frame: Arc::clone(&frame_arc),
                        photometer: Arc::clone(&self.photometries[0].photometer),
                        width,
                        height,
                    },
                    crate::pattern::BoundPlane::Quantized {
                        q: q1,
                        frame: frame_arc,
                        photometer: Arc::clone(&self.photometries[1].photometer),
                        width,
                        height,
                    },
                ];
                let timeline = self
                    .timeline
                    .get_or_insert_with(|| crate::pattern::Timeline::new(fp.timestamp.time_base));
                timeline.push(fp.timestamp.pts);
                let pattern_number = timeline.frames();

                if !self.unresolved && self.needs_pattern_stand_in_change() {
                    self.flush_async_pattern_bounds();
                    if !self.unresolved {
                        self.part_from_pattern_stand_ins();
                    }
                }
                if !self.unresolved {
                    let quant_frame_bytes = self.quantized_pattern_frame_bytes();
                    while self
                        .async_pattern
                        .as_ref()
                        .is_some_and(|pool| pool.is_full_for(quant_frame_bytes))
                    {
                        let next = self
                            .async_pattern
                            .as_mut()
                            .and_then(super::pattern_async::AsyncPatternBounds::take_next_blocking);
                        let Some(done) = next else {
                            break;
                        };
                        self.apply_prescanned_pattern_frame(done);
                        if self.unresolved {
                            break;
                        }
                    }
                    if !self.unresolved {
                        let snapshots: Vec<super::pattern_async::BoundStageSnapshot> = self
                            .patterns
                            .iter()
                            .map(|stage| {
                                let pi = stage.key.photometry;
                                let photo = &self.photometries[pi];
                                let peer_agrees = stage.peer.is_some_and(|peer| {
                                    let peer_stage = &self.patterns[peer.index];
                                    !peer_stage.key.critical_difference.can_disagree_within(
                                        stage.key.critical_difference,
                                        photo.frame_min_at_or_above(peer.cutoff),
                                        photo.frame_max_luminance,
                                    )
                                });
                                super::pattern_async::BoundStageSnapshot {
                                    photometry: pi,
                                    luminance: bound_planes[pi].clone(),
                                    block_ranges: Arc::clone(&photo.block_ranges),
                                    range: (photo.frame_min_luminance, photo.frame_max_luminance),
                                    repeated: photo.same_luminance_as_before,
                                    peer_index: peer_agrees.then(|| {
                                        stage.peer.expect("peer_agrees implies peer").index
                                    }),
                                }
                            })
                            .collect();
                        self.pattern_temporal.advance_block_changed(
                            pattern_number,
                            &block_changed,
                            all_same_code || (same_lum[0] && same_lum[1]),
                        );
                        self.drain_completed_pattern_clean_groups();
                        let plans = self.build_prescan_plans(&snapshots);
                        let offered_end = self
                            .offered_end
                            .filter(|t| {
                                t.time_base == fp.timestamp.time_base && t.pts > fp.timestamp.pts
                            })
                            .map(|t| i128::from(t.pts));
                        let restart = self.restart_after_newest();
                        let needs_empty_proof = self
                            .ledger
                            .as_ref()
                            .is_some_and(|l| l.needs_empty_proof_at(pattern_number));
                        let allow_sampled =
                            self.should_sample_pattern_with_override(fp.timestamp, fp.next, false);
                        let prefer_direct_compact = self.pattern_need_clean_checkpoint;
                        if let Some(pool) = self.async_pattern.as_mut() {
                            pool.submit(PreScanJob {
                                number: pattern_number,
                                timestamp: fp.timestamp,
                                offered_end,
                                snapshots,
                                plans,
                                limits: Arc::clone(&area_limits),
                                pixels: frame_px,
                                restart,
                                needs_empty_proof,
                                allow_sampled,
                                prefer_direct_compact,
                            });
                        }
                    }
                }
                for (pi, bp) in bound_planes.into_iter().enumerate() {
                    self.photometries[pi].recycle_bound_plane(bp);
                }
            }

            // Track scene changes and moving flashes (uses `scene.fused_counts` and `moving_counts.found`).
            self.track_scene_changes(number, at);
            self.count_moving_flashes(number, at);

            // Apply precomputed parallel RedCohorts results for frame `f`.
            for (c_idx, cohort) in self.red_cohorts.iter_mut().enumerate() {
                cohort.count = cohort_results[c_idx][f].0;
                cohort.area = cohort_results[c_idx][f].1;
            }

            // Advance WCAG (`FinePattern`) & Trace (`SynchronyGate`) + `SmallBursts` + their rules.
            let packed_wcag = (
                plan.turns[0],
                wcag_packed_all_frames[f].as_slice(),
                wcag_gradual_all_frames[f].as_slice(),
                det_total_counts[plan.turns[0]],
                det_any_frame[plan.turns[0]],
            );
            let wcag_phase1b = [
                wcag_p1b_ci.map(|wci| WcagPhase1bFrame::Resolved {
                    ci: wci,
                    admitted_any: wcag_p1b_adm_any[f],
                    admitted_gradual: wcag_p1b_adm_grad[f],
                    count: wcag_p1b_counts[f],
                    failure: wcag_p1b_failures[f],
                }),
                wcag_red_p1b_ci.map(|wci| WcagPhase1bFrame::Resolved {
                    ci: wci,
                    admitted_any: wcag_red_adm_any[f],
                    admitted_gradual: wcag_red_adm_grad[f],
                    count: wcag_red_counts[f],
                    failure: wcag_red_failures[f],
                }),
            ];
            let packed_trace = (
                plan.joint[0],
                packed_trace_all,
                det_total_counts[plan.joint[0]],
                det_any_frame[plan.joint[0]],
            );
            let trace_phase1b = [
                trace_p1b_ci.map(|tci| (tci, trace_p1b_by_f[f].as_slice())),
                trace_red_p1b_ci.map(|tci| (tci, trace_red_p1b_by_f[f].as_slice())),
            ];
            let sparse_red_slices: Vec<super::counting::SparseRedInput<'_>> = (0..num_reds)
                .filter(|&ri| plan.red_needs_sparse_dirs[ri])
                .map(|ri| (ri, sparse_reds_dirs[ri].as_slice(), red_total_counts[ri]))
                .collect();
            self.advance_phase2_admitted_stages(
                number,
                at,
                fp.window_from,
                fp.next,
                packed_wcag,
                &wcag_phase1b,
                packed_trace,
                trace_phase1b,
                &sparse_red_slices,
                &photo_changed,
                &mut unpack_scratch,
            );

            // Advance whole-frame `AdmitAll` rule states (ITU-R, Ofcom, ISO, NHK) from the
            // snapshots captured in `prepare_all6_p1b` before `p1(N+1)` ran.
            let reported = self.gate.reports(at);
            let tallies = self.countings.iter_mut().enumerate();
            let tallies = tallies.filter(|(ci, _)| plan.batch_counts.contains(ci));
            for (map, tally) in tallies
                .filter_map(|(_, stage)| stage.tally.as_mut())
                .enumerate()
            {
                if reported {
                    tally.add(&started, map);
                }
                tally.took(number);
            }
            for (bpos, (&ci, pre)) in plan.batch_counts.iter().zip(pre_all6_f).enumerate() {
                let _ = bpos;
                for rule in &mut self.rules {
                    rule.take_counted_batch_hist(
                        ci,
                        &counting_for,
                        &pre.hist_totals,
                        number,
                        at,
                        fp.window_from,
                        frame_px,
                        pre.near_area,
                        pre.over_snap.as_ref(),
                        pre.balanced,
                        pre.red_overlap,
                        &self.red_cohorts,
                        Some(&self.clock),
                        pre.tallied.as_ref(),
                        self.gate,
                    );
                }
            }
            if let Some(mut lazy) = self.lazy_red_share.take() {
                let pi = lazy.photometry;
                let clock = &self.clock;
                let red_cohorts = &self.red_cohorts;
                lazy.record_frame(
                    number,
                    fp.timestamp,
                    fp.window_from,
                    deferred_red_popcount[pi],
                    Some(&deferred_red_bands[pi]),
                    None,
                    |c_idx| {
                        red_cohorts[c_idx]
                            .settings
                            .merge_interval
                            .map(|iv| clock.oldest_within(iv, Edge::Inside))
                    },
                    &mut self.rules,
                );
                self.lazy_red_share = Some(lazy);
            }
            if let Some(mut extra) = self.lazy_red_share_extra.take() {
                let pi = extra.photometry;
                let clock = &self.clock;
                let red_cohorts = &self.red_cohorts;
                extra.record_frame(
                    number,
                    fp.timestamp,
                    fp.window_from,
                    deferred_red_popcount[pi],
                    Some(&deferred_red_bands[pi]),
                    None,
                    |c_idx| {
                        red_cohorts[c_idx]
                            .settings
                            .merge_interval
                            .map(|iv| clock.oldest_within(iv, Edge::Inside))
                    },
                    &mut self.rules,
                );
                self.lazy_red_share_extra = Some(extra);
            }

            if !self.unresolved && self.ledger.is_none() {
                self.drain_async_pattern_bounds(false);
            }
            self.track_moving_flashes(&levels, number, at);
            self.frames += 1;
            on_frame(batch_offset + f, self);
            if !self.pattern_bounds_resolved() {
                break;
            }
        }
        let mut overflow: Vec<Vec<u64>> = Vec::new();
        for bands in recycled_last_lum {
            self.recycle_packed_bands(bands, &mut overflow);
        }
        for bands in wcag_packed_all_frames {
            self.recycle_packed_bands(bands, &mut overflow);
        }
        for bands in wcag_gradual_all_frames {
            for (band, opt) in bands.into_iter().enumerate() {
                if let Some(v) = opt {
                    self.recycle_packed_vec(band, v, &mut overflow);
                }
            }
        }
        for bands in recycled_trace_packed {
            self.recycle_packed_bands(bands, &mut overflow);
        }
        if !overflow.is_empty() {
            if self.bands.is_single_threaded() {
                drop(overflow);
            } else {
                self.bands.spawn(move || drop(overflow));
            }
        }
    }
}

/// Merges a band's `BatchOverSnap` into `slot`, preallocating the full `total_box_rows * box_cols`
/// `box_counts` grid once on the first non-empty hit to eliminate quadratic band-by-band reallocs.
#[inline]
fn merge_over_snap_prealloc(
    slot: &mut Option<BatchOverSnap>,
    mut snap: BatchOverSnap,
    box_cols: usize,
    total_box_rows: usize,
) {
    if !snap.box_counts.is_empty()
        && let Some(existing) = slot.as_mut()
    {
        if existing.box_counts.is_empty() {
            let mut full = vec![[0_u32; 2]; total_box_rows * box_cols];
            let off = snap.first_box_row * box_cols;
            for (dst, &src) in full[off..].iter_mut().zip(&snap.box_counts) {
                dst[0] += src[0];
                dst[1] += src[1];
            }
            existing.first_box_row = 0;
            existing.box_counts = full;
            snap.box_counts = Vec::new();
        } else if existing.first_box_row != 0
            || existing.box_counts.len() != total_box_rows * box_cols
        {
            let mut full = vec![[0_u32; 2]; total_box_rows * box_cols];
            let off_e = existing.first_box_row * box_cols;
            for (dst, &src) in full[off_e..].iter_mut().zip(&existing.box_counts) {
                dst[0] += src[0];
                dst[1] += src[1];
            }
            existing.first_box_row = 0;
            existing.box_counts = full;
        }
    }
    if let Some(existing) = slot {
        existing.merge_from(snap, box_cols);
    } else {
        if !snap.box_counts.is_empty()
            && (snap.first_box_row != 0 || snap.box_counts.len() != total_box_rows * box_cols)
        {
            let mut full = vec![[0_u32; 2]; total_box_rows * box_cols];
            let off = snap.first_box_row * box_cols;
            for (dst, &src) in full[off..].iter_mut().zip(&snap.box_counts) {
                dst[0] += src[0];
                dst[1] += src[1];
            }
            snap.first_box_row = 0;
            snap.box_counts = full;
        }
        *slot = Some(snap);
    }
}

/// Inline `u128` per-band boolean bitmask for `num_bands <= 128` (zero heap allocations for all
/// resolutions up to 2048px tall) with general `Vec<bool>` fallback for taller frames.
#[derive(Clone, Debug)]
enum BandFlags {
    Mask { bits: u128, len: usize },
    Vec(Vec<bool>),
}

impl BandFlags {
    #[inline]
    fn new(num_bands: usize) -> Self {
        if num_bands <= 128 {
            Self::Mask {
                bits: 0,
                len: num_bands,
            }
        } else {
            Self::Vec(vec![false; num_bands])
        }
    }

    #[inline]
    fn set(&mut self, band_idx: usize, val: bool) {
        match self {
            Self::Mask { bits, .. } => {
                if val {
                    *bits |= 1_u128 << band_idx;
                }
            }
            Self::Vec(v) => v[band_idx] = val,
        }
    }

    #[inline]
    fn any(&self) -> bool {
        match self {
            Self::Mask { bits, .. } => *bits != 0,
            Self::Vec(v) => v.contains(&true),
        }
    }

    fn write_into(&self, dst: &mut Vec<bool>) {
        match *self {
            Self::Mask { bits, len } => {
                dst.resize(len, false);
                if bits == 0 {
                    dst.fill(false);
                } else {
                    for (b, slot) in dst.iter_mut().enumerate() {
                        *slot = ((bits >> b) & 1) != 0;
                    }
                }
            }
            Self::Vec(ref v) => dst.clone_from(v),
        }
    }

    fn to_vec(&self) -> Vec<bool> {
        let mut out = Vec::new();
        self.write_into(&mut out);
        out
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "per-frame reduced flags across WCAG, Trace, and shared code-value checks"
)]
struct ReducedBatchFrame {
    all_same_code: bool,
    block_changed: Vec<[u64; 4]>,
    min_lum: [u32; 2],
    max_lum: [u32; 2],
    any_red: [bool; 2],
    deferred_red_popcount: [u32; 2],
    deferred_red_bands: [Vec<super::lazy_red_share::RedBitBand>; 2],
    same_lum: [bool; 2],
    cutoff_min: [Vec<u32>; 2],
    band_max: [Vec<u32>; 2],
    band_red: [BandFlags; 2],
    photo_changed: [Option<Bounds>; 2],
    det_band_any: [BandFlags; 7],
    det_band_gradual: [BandFlags; 7],
    det_total_counts: [[usize; 2]; 7],
    packed_last_lum_all: [Vec<Option<PackedBandBits>>; 7],
    red_band_any: Vec<BandFlags>,
    red_total_counts: Vec<[usize; 2]>,
    red_overlap: [RedOverlap; 12],
    red_summary: Vec<red::Detected>,
    sparse_reds_dirs: Vec<Vec<(usize, Direction)>>,
    near_totals: Vec<FlashArea>,
    near_present: Vec<bool>,
    over_totals: Vec<Option<BatchOverSnap>>,
    scene_totals: Vec<(u64, u64)>,
    /// The blocks with strong transitions of each band, empty when no band has one.
    strong_turns: Vec<Vec<StrongBlock>>,
    /// The pixels in `strong_turns`.
    strong_turn_pixels: u64,
    /// For each rule set, the parts of the frame that its counts of luminance flashes and of red
    /// flashes that move take.
    moving: Vec<[Vec<Part>; 2]>,
    /// The newest red dates of this frame that refuse a relaxed tier, in the
    /// cells of a band from the given one on.
    tier_red_cells: Vec<(usize, Vec<FrameNumber>)>,
    /// Sample luminances extracted L1D-hot during Phase 1 for `LitArea::advance`.
    levels: Levels,
    wcag_packed: Vec<Option<PackedBandBits>>,
    wcag_gradual: Vec<Option<Vec<u64>>>,
    wcag_both_dirs: bool,
    wcag_any: bool,
    trace_packed: Vec<Option<PackedBandBits>>,
    trace_counts: [usize; 2],
    trace_any: bool,
    sparse_cohorts: Vec<(usize, Vec<Vec<SparseRedEvent>>)>,
    /// The runs that start in the whole frame, for each stage with a map of the
    /// flashes.
    started: Started,
}

type DirectBandReduction = (
    Vec<[bool; 8]>,
    BandTierUndo,
    Vec<ReducedBatchFrame>,
    Vec<Vec<Vec<(usize, Recorded)>>>,
);

/// The cells that `all` keeps for `of`, added without a change when it has none yet. The band has
/// `width` by `rows` pixels and cells of the side `side`.
fn in_the_band(
    all: &mut Vec<(usize, BandCells)>,
    of: usize,
    [width, rows, side]: [usize; 3],
) -> &mut BandCells {
    let at = all.iter().position(|&(other, _)| other == of);
    let at = at.unwrap_or_else(|| {
        all.push((of, BandCells::empty(width, rows, side)));
        all.len() - 1
    });
    &mut all[at].1
}

/// Notes that the pixel at `pixel` of a band of `width` by `rows` pixels changed to or from a
/// saturated red on `date`, in cells of the side `side`.
fn record_red_cell(
    cells: &mut Vec<FrameNumber>,
    pixel: usize,
    date: FrameNumber,
    [width, rows, side]: [usize; 3],
) {
    if cells.is_empty() {
        cells.resize(width.div_ceil(side) * rows.div_ceil(side), 0);
    }
    let cell = &mut cells[cell_of(pixel, width, side)];
    *cell = (*cell).max(date);
}

/// The transitions of a tile that exceed `limit` from their origin to the luminance of the frame.
fn strong_bits(
    [rising, falling]: [&[u64]; 2],
    origins: &[u32],
    light: &[u32],
    limit: StrengthLimit,
) -> Vec<u64> {
    let strong = |(block, (&rising, &falling)): (usize, (&u64, &u64))| {
        let mut left = rising | falling;
        let mut strong = 0;
        while left != 0 {
            let bit = left.trailing_zeros() as usize;
            left &= left - 1;
            let pixel = block * 64 + bit;
            let (origin, now) = (origins[pixel], light[pixel]);
            if limit.is_exceeded(origin.min(now), origin.max(now)) {
                strong |= 1 << bit;
            }
        }
        strong
    };
    rising.iter().zip(falling).enumerate().map(strong).collect()
}

/// Folds one frame's `num_bands` band outputs directly from `&[All6BandOut]` in exact
/// `band_idx = 0..num_bands` order with zero serial transpose and zero clones.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "single-frame band reduction preserving exact band-order merge semantics"
)]
fn reduce_single_frame_bands_ref(
    band_results: &[All6BandOut],
    frame_idx: usize,
    width: usize,
    height: usize,
    num_bands: usize,
    cutoff_lens: [usize; 2],
    num_reds: usize,
    num_batch_counts: usize,
    num_scenes: usize,
    box_cols: usize,
    total_box_rows: usize,
    det_ids: [usize; 5],
    finders: &[[Option<(usize, Finder)>; 2]],
    samples: Option<&Samples>,
    sample_photo_read: [bool; 2],
) -> SingleFrameReduction {
    let [wcag_di, tall_di, trace_di, jcut_di, jall_di] = det_ids;
    let mut frame_bpos: Vec<Vec<(usize, Recorded)>> =
        (0..num_batch_counts).map(|_| Vec::new()).collect();
    let sample_count = samples.map_or(0, Samples::count);
    let mut level_planes: Vec<Vec<u32>> = if samples.is_some() {
        vec![
            if sample_photo_read[0] {
                vec![0_u32; sample_count]
            } else {
                Vec::new()
            },
            if sample_photo_read[1] {
                vec![0_u32; sample_count]
            } else {
                Vec::new()
            },
        ]
    } else {
        Vec::new()
    };
    let mut band_cells: [Vec<Option<BandCells>>; 7] = core::array::from_fn(|_| Vec::new());
    let mut cell_totals: [[u64; 2]; 7] = [[0; 2]; 7];
    let mut strong_cells: Vec<(usize, Vec<Option<BandCells>>)> = Vec::new();
    let mut red_cells: Vec<(usize, Vec<Option<BandCells>>)> = Vec::new();
    let mut tall_band_matched = Vec::new();
    let mut joint_band_matched = Vec::new();
    let mut any_tall_diff = false;
    let mut any_joint_diff = false;
    let mut rf = ReducedBatchFrame {
        all_same_code: true,
        block_changed: Vec::with_capacity(num_bands),
        min_lum: [u32::MAX; 2],
        max_lum: [0_u32; 2],
        any_red: [false; 2],
        deferred_red_popcount: [0; 2],
        deferred_red_bands: [Vec::new(), Vec::new()],
        same_lum: [true; 2],
        cutoff_min: [
            vec![u32::MAX; cutoff_lens[0]],
            vec![u32::MAX; cutoff_lens[1]],
        ],
        band_max: [Vec::with_capacity(num_bands), Vec::with_capacity(num_bands)],
        band_red: [BandFlags::new(num_bands), BandFlags::new(num_bands)],
        photo_changed: [None; 2],
        det_band_any: core::array::from_fn(|_| BandFlags::new(num_bands)),
        det_band_gradual: core::array::from_fn(|_| BandFlags::new(num_bands)),
        det_total_counts: [[0_usize; 2]; 7],
        packed_last_lum_all: core::array::from_fn(|_| Vec::new()),
        red_band_any: (0..num_reds).map(|_| BandFlags::new(num_bands)).collect(),
        red_total_counts: vec![[0_usize; 2]; num_reds],
        red_overlap: [RedOverlap::None; 12],
        red_summary: vec![red::Detected::default(); num_reds],
        sparse_reds_dirs: (0..num_reds).map(|_| Vec::new()).collect(),
        near_totals: vec![FlashArea::default(); num_batch_counts],
        near_present: vec![false; num_batch_counts],
        over_totals: (0..num_batch_counts).map(|_| None).collect(),
        scene_totals: vec![(0_u64, 0_u64); num_scenes],
        strong_turns: Vec::new(),
        strong_turn_pixels: 0,
        moving: Vec::new(),
        tier_red_cells: Vec::new(),
        levels: Levels::default(),
        wcag_packed: Vec::with_capacity(num_bands),
        wcag_gradual: Vec::with_capacity(num_bands),
        wcag_both_dirs: false,
        wcag_any: false,
        trace_packed: Vec::with_capacity(num_bands),
        trace_counts: [0_usize; 2],
        trace_any: false,
        sparse_cohorts: (0..num_reds)
            .map(|_| (0, Vec::with_capacity(num_bands)))
            .collect(),
        started: Started::default(),
    };
    let map_grid = Grid::of(width, height);

    for (band_idx, bo) in band_results.iter().enumerate() {
        let mut f_out = bo.frames[frame_idx].lock().expect("unpoisoned");
        if let Some(samples) = samples {
            let band_samples = samples.band_samples(band_idx);
            if !band_samples.is_empty() {
                for pi in 0..2 {
                    if sample_photo_read[pi] {
                        for (&(_, sample_idx), &lum) in
                            band_samples.iter().zip(&f_out.sample_lum[pi])
                        {
                            level_planes[pi][sample_idx] = lum;
                        }
                    }
                }
            }
        }
        rf.started
            .join(map_grid, &core::mem::take(&mut f_out.started));
        rf.all_same_code &= f_out.same_code;
        rf.block_changed.push(f_out.block_changed);
        rf.wcag_packed.push(f_out.packed_wcag.take());
        rf.wcag_gradual.push(f_out.gradual_wcag.take());
        rf.trace_packed.push(f_out.packed_trace.take());
        rf.wcag_any |= f_out.det_any[wcag_di];
        rf.trace_any |= f_out.det_any[trace_di];
        for dpi in 0..2 {
            rf.deferred_red_popcount[dpi] += f_out.deferred_red_popcount[dpi];
            if !f_out.deferred_red_bits[dpi].is_empty() {
                rf.deferred_red_bands[dpi].push(super::lazy_red_share::RedBitBand {
                    w0: f_out.deferred_red_w0[dpi],
                    words: core::mem::take(&mut f_out.deferred_red_bits[dpi]),
                });
            }
        }
        for pi in 0..2 {
            rf.min_lum[pi] = rf.min_lum[pi].min(f_out.min_lum[pi]);
            rf.max_lum[pi] = rf.max_lum[pi].max(f_out.max_lum[pi]);
            rf.any_red[pi] |= f_out.any_red[pi];
            rf.same_lum[pi] &= f_out.same_lum[pi];
            rf.band_max[pi].push(f_out.max_lum[pi]);
            rf.band_red[pi].set(band_idx, f_out.any_red[pi]);
            for (dst, &src) in rf.cutoff_min[pi].iter_mut().zip(&f_out.cutoff_min[pi]) {
                *dst = (*dst).min(src);
            }
            if let Some(cb) = f_out.changed_bounds[pi] {
                rf.photo_changed[pi] = Some(rf.photo_changed[pi].map_or(cb, |prev| prev.union(cb)));
            }
        }
        for di in 0..7 {
            rf.det_band_any[di].set(band_idx, f_out.det_any[di]);
            rf.det_band_gradual[di].set(band_idx, f_out.det_gradual[di]);
            rf.det_total_counts[di][0] += f_out.det_counts[di][0];
            rf.det_total_counts[di][1] += f_out.det_counts[di][1];
        }
        if !finders.is_empty() {
            if f_out.tall_differs_from_tcut {
                if !any_tall_diff {
                    any_tall_diff = true;
                    tall_band_matched.resize(num_bands, true);
                    band_cells[tall_di].resize_with(num_bands, || None);
                }
                tall_band_matched[band_idx] = false;
                if let Some(bc) = f_out.cells[tall_di].take() {
                    cell_totals[tall_di][0] += bc.rising;
                    cell_totals[tall_di][1] += bc.falling;
                    band_cells[tall_di][band_idx] = Some(bc);
                }
            } else {
                cell_totals[tall_di][0] += f_out.det_counts[wcag_di][0] as u64;
                cell_totals[tall_di][1] += f_out.det_counts[wcag_di][1] as u64;
            }
            if f_out.joint_differs_from_trace {
                if !any_joint_diff {
                    any_joint_diff = true;
                    joint_band_matched.resize(num_bands, true);
                    band_cells[jcut_di].resize_with(num_bands, || None);
                    band_cells[jall_di].resize_with(num_bands, || None);
                }
                joint_band_matched[band_idx] = false;
                for di in [jcut_di, jall_di] {
                    if let Some(bc) = f_out.cells[di].take() {
                        cell_totals[di][0] += bc.rising;
                        cell_totals[di][1] += bc.falling;
                        band_cells[di][band_idx] = Some(bc);
                    }
                }
            } else {
                for di in [jcut_di, jall_di] {
                    cell_totals[di][0] += f_out.det_counts[trace_di][0] as u64;
                    cell_totals[di][1] += f_out.det_counts[trace_di][1] as u64;
                }
            }
            for di in 0..7 {
                if di == wcag_di
                    || di == trace_di
                    || di == tall_di
                    || di == jcut_di
                    || di == jall_di
                {
                    continue;
                }
                if let Some(bc) = f_out.cells[di].take() {
                    if band_cells[di].is_empty() {
                        band_cells[di].resize_with(num_bands, || None);
                    }
                    cell_totals[di][0] += bc.rising;
                    cell_totals[di][1] += bc.falling;
                    band_cells[di][band_idx] = Some(bc);
                }
            }
        }
        if !f_out.packed_last_lum.is_empty() {
            for (di_u8, pair) in core::mem::take(&mut f_out.packed_last_lum) {
                let slot = &mut rf.packed_last_lum_all[usize::from(di_u8)];
                if slot.is_empty() {
                    slot.resize(num_bands, None);
                }
                slot[band_idx] = Some(pair);
            }
        }
        for ri in 0..num_reds {
            rf.red_band_any[ri].set(band_idx, f_out.red_detected[ri].any);
            rf.red_summary[ri].include(f_out.red_detected[ri]);
            rf.red_total_counts[ri][0] += f_out.red_counts[ri][0];
            rf.red_total_counts[ri][1] += f_out.red_counts[ri][1];
        }
        if !f_out.sparse_red_dirs.is_empty() {
            for (ri_u8, mut dirs) in core::mem::take(&mut f_out.sparse_red_dirs) {
                if !dirs.is_empty() {
                    rf.sparse_reds_dirs[usize::from(ri_u8)].append(&mut dirs);
                }
            }
        }
        if !f_out.sparse_red_cohorts.is_empty() {
            for (ri_u8, evs) in core::mem::take(&mut f_out.sparse_red_cohorts) {
                if !evs.is_empty() {
                    let slot = &mut rf.sparse_cohorts[usize::from(ri_u8)];
                    slot.0 += evs.len();
                    slot.1.push(evs);
                }
            }
        }
        for (bpos, rec_opt) in f_out
            .count_recorded
            .iter_mut()
            .take(num_batch_counts)
            .enumerate()
        {
            if let Some(rec) = rec_opt.take() {
                frame_bpos[bpos].push((band_idx, rec));
            }
        }
        if !f_out.near_areas.is_empty() {
            for (bpos_u8, area) in core::mem::take(&mut f_out.near_areas) {
                let bpos = usize::from(bpos_u8);
                rf.near_totals[bpos] = rf.near_totals[bpos].join(area);
                rf.near_present[bpos] = true;
            }
        }
        if !f_out.tier_red_cells.is_empty() {
            let side = cell_side(width, height);
            let first_cell = band_idx * (BAND_ROWS / side) * width.div_ceil(side);
            let dates = core::mem::take(&mut f_out.tier_red_cells);
            rf.tier_red_cells.push((first_cell, dates));
        }
        for (all, of_the_band) in [
            (&mut strong_cells, core::mem::take(&mut f_out.strong_cells)),
            (&mut red_cells, core::mem::take(&mut f_out.red_cells)),
        ] {
            for (of, cells) in of_the_band {
                let at = all.iter().position(|&(other, _)| other == of);
                let at = at.unwrap_or_else(|| {
                    all.push((of, (0..num_bands).map(|_| None).collect()));
                    all.len() - 1
                });
                all[at].1[band_idx] = Some(cells);
            }
        }
        for (dst, overlap) in rf.red_overlap.iter_mut().zip(f_out.red_overlap) {
            *dst = (*dst).max(overlap);
        }
        if !f_out.over_snaps.is_empty() {
            for (key, snap) in core::mem::take(&mut f_out.over_snaps) {
                let bpos = usize::from(key);
                merge_over_snap_prealloc(&mut rf.over_totals[bpos], snap, box_cols, total_box_rows);
            }
        }
        for (s_idx, &(r, fl)) in f_out.scene_counts.iter().take(num_scenes).enumerate() {
            rf.scene_totals[s_idx].0 += r;
            rf.scene_totals[s_idx].1 += fl;
        }
        if !f_out.strong_turns.is_empty() {
            if rf.strong_turns.is_empty() {
                rf.strong_turns.resize_with(num_bands, Vec::new);
            }
            rf.strong_turns[band_idx] = core::mem::take(&mut f_out.strong_turns);
            rf.strong_turn_pixels += f_out.strong_turn_pixels;
        }
    }

    if samples.is_some() {
        rf.levels = Levels::from_luminance(level_planes);
    }
    if !finders.is_empty() {
        cell_totals[wcag_di] = [
            rf.det_total_counts[wcag_di][0] as u64,
            rf.det_total_counts[wcag_di][1] as u64,
        ];
        cell_totals[trace_di] = [
            rf.det_total_counts[trace_di][0] as u64,
            rf.det_total_counts[trace_di][1] as u64,
        ];
        let eff_di = |di: usize| {
            if di == tall_di && !any_tall_diff {
                wcag_di
            } else if (di == jcut_di || di == jall_di) && !any_joint_diff {
                trace_di
            } else {
                di
            }
        };
        let mut built_cells: [Option<CellCounts>; 7] = [const { None }; 7];
        for (index, &[finder, red_finder]) in finders.iter().enumerate() {
            let mut parts = finder.map_or_else(Vec::new, |(di, finder)| {
                let target_di = eff_di(di);
                // Most rule sets ask for the same area of the same transitions.
                let same = finders[..index].iter().position(|[earlier, _]| {
                    earlier.is_some_and(|(of, earlier)| {
                        eff_di(of) == target_di && earlier.finds_as(finder)
                    })
                });
                if let Some(same) = same {
                    return rf.moving[same][0].clone();
                }
                let [r_tot, f_tot] = cell_totals[target_di];
                if !finder.can_break(r_tot) && !finder.can_break(f_tot) {
                    return Vec::new();
                }
                let cells = built_cells[target_di].get_or_insert_with(|| {
                    if target_di == wcag_di {
                        CellCounts::from_packed_bands(width, height, BAND_ROWS, &rf.wcag_packed)
                    } else if target_di == trace_di {
                        CellCounts::from_packed_bands(width, height, BAND_ROWS, &rf.trace_packed)
                    } else if target_di == tall_di {
                        CellCounts::from_band_cells(
                            width,
                            height,
                            BAND_ROWS,
                            &band_cells[tall_di],
                            Some((&rf.wcag_packed, &tall_band_matched)),
                        )
                    } else if target_di == jcut_di || target_di == jall_di {
                        CellCounts::from_band_cells(
                            width,
                            height,
                            BAND_ROWS,
                            &band_cells[target_di],
                            Some((&rf.trace_packed, &joint_band_matched)),
                        )
                    } else {
                        CellCounts::from_band_cells(
                            width,
                            height,
                            BAND_ROWS,
                            &band_cells[target_di],
                            None,
                        )
                    }
                });
                finder.find(cells)
            });
            if let Some((_, finder)) = finder
                && finder.strength().is_some()
                && !parts.is_empty()
            {
                let strong = strong_cells
                    .iter()
                    .find(|&&(rule, _)| rule == index)
                    .map_or(&[][..], |(_, bands)| bands);
                let strong = CellCounts::from_band_cells(width, height, BAND_ROWS, strong, None);
                finder.mark_strong(&mut parts, &strong);
            }
            let red_parts = red_finder.map_or_else(Vec::new, |(ri, finder)| {
                let same = finders[..index].iter().position(|[_, earlier]| {
                    earlier.is_some_and(|(of, earlier)| of == ri && earlier.finds_as(finder))
                });
                if let Some(same) = same {
                    return rf.moving[same][1].clone();
                }
                red_cells
                    .iter()
                    .find(|&&(of, _)| of == ri)
                    .map_or_else(Vec::new, |(_, bands)| {
                        finder.find_in_band_cells(BAND_ROWS, bands)
                    })
            });
            rf.moving.push([parts, red_parts]);
        }
    }

    rf.wcag_both_dirs = rf.det_total_counts[wcag_di][0] > 0 && rf.det_total_counts[wcag_di][1] > 0;
    rf.trace_counts = rf.det_total_counts[trace_di];
    (rf, frame_bpos)
}

/// Folds each of the `k` frames in parallel directly from `&band_results` (eliminating the serial
/// `num_bands × k` transpose and `by_frame` allocation), producing bit-identical
/// `ReducedBatchFrame`s and per-counter `bpos_records[bpos][f]`.
#[expect(
    clippy::too_many_arguments,
    reason = "parallel per-frame fold of band outputs into per-frame and per-counter summaries"
)]
fn reduce_band_results_direct(
    bands: &crate::bands::Bands,
    band_results: &[All6BandOut],
    k: usize,
    width: usize,
    height: usize,
    num_bands: usize,
    cutoff_lens: [usize; 2],
    num_reds: usize,
    num_batch_counts: usize,
    num_scenes: usize,
    box_cols: usize,
    total_box_rows: usize,
    det_ids: [usize; 5],
    finders: &[[Option<(usize, Finder)>; 2]],
    samples: Option<&Samples>,
    sample_photo_read: [bool; 2],
) -> DirectBandReduction {
    let mut sc_detached: Vec<[bool; 8]> = Vec::with_capacity(num_bands);
    let mut any_tier_undo = false;
    for bo in band_results {
        sc_detached.push(bo.sc_detached);
        any_tier_undo |= bo.has_tier_undo;
    }
    let mut band_tier_undo: BandTierUndo = Vec::new();
    if any_tier_undo {
        band_tier_undo.resize_with(num_bands, || (0..k).map(|_| Vec::new()).collect());
        for (band_idx, bo) in band_results.iter().enumerate() {
            if !bo.has_tier_undo {
                continue;
            }
            for (f, f_mutex) in bo.frames.iter().enumerate() {
                let mut f_out = f_mutex.lock().expect("unpoisoned");
                if !f_out.tier_undo.is_empty() {
                    band_tier_undo[band_idx][f] = core::mem::take(&mut f_out.tier_undo);
                }
            }
        }
    }

    let reduce_one = |f: usize| {
        reduce_single_frame_bands_ref(
            band_results,
            f,
            width,
            height,
            num_bands,
            cutoff_lens,
            num_reds,
            num_batch_counts,
            num_scenes,
            box_cols,
            total_box_rows,
            det_ids,
            finders,
            samples,
            sample_photo_read,
        )
    };
    let per_frame: Vec<SingleFrameReduction> = if k >= 2 && !bands.is_single_threaded() {
        bands.run_fine((0..k).collect(), reduce_one)
    } else {
        (0..k).map(reduce_one).collect()
    };

    let mut reduced: Vec<ReducedBatchFrame> = Vec::with_capacity(k);
    let mut bpos_records: Vec<Vec<Vec<(usize, Recorded)>>> = (0..num_batch_counts)
        .map(|_| Vec::with_capacity(k))
        .collect();
    for (rf, frame_bpos) in per_frame {
        reduced.push(rf);
        for (bpos, recs) in frame_bpos.into_iter().enumerate() {
            bpos_records[bpos].push(recs);
        }
    }
    (sc_detached, band_tier_undo, reduced, bpos_records)
}

#[inline]
fn split_ring_3<T>(
    ring: &mut [Vec<T>; 3],
    now: usize,
    prev: usize,
    older: usize,
) -> (&mut [T], &[T], &[T]) {
    let [s0, s1, s2] = ring;
    match (now, prev, older) {
        (0, 2, 1) => (s0.as_mut_slice(), s2.as_slice(), s1.as_slice()),
        (1, 0, 2) => (s1.as_mut_slice(), s0.as_slice(), s2.as_slice()),
        (2, 1, 0) => (s2.as_mut_slice(), s1.as_slice(), s0.as_slice()),
        _ => unreachable!("ring slots are always (f+2)%3, (f+1)%3, f%3"),
    }
}

/// The values of a tile, given by its `pixels` in the band, in frame `f` of the batch, to write, and
/// in the two frames before it.
///
/// Those of a frame from `first_kept` on lie in its plane in `kept`, for the next batch. Those of an
/// earlier one lie in the `ring`, which holds only this tile.
fn ring_or_kept<'a, T>(
    ring: &'a mut [Vec<T>; 3],
    kept: &'a mut [&mut [T]],
    f: usize,
    first_kept: usize,
    pixels: Range<usize>,
) -> (&'a mut [T], &'a [T], &'a [T]) {
    let len = pixels.len();
    let (now, prev, older) = split_ring_3(ring, (f + 2) % 3, (f + 1) % 3, f % 3);
    let (prev, older) = (&prev[..len], &older[..len]);
    let Some(place) = f.checked_sub(first_kept) else {
        return (&mut now[..len], prev, older);
    };
    let (before, from) = kept.split_at_mut(place);
    let prev = match place.checked_sub(1) {
        Some(place) => &before[place][pixels.clone()],
        None => prev,
    };
    let older = match place.checked_sub(2) {
        Some(place) => &before[place][pixels.clone()],
        None => older,
    };
    (&mut from[0][pixels], prev, older)
}

/// Computes per-16×16-block `(min, max)` luminance across one band (used on repeated frames).
#[inline]
fn compute_block_ranges(luma: &[u32], width: usize, block_row: &mut [(u32, u32)]) {
    for row in luma.chunks_exact(width) {
        for (slot, chunk) in block_row.iter_mut().zip(row.chunks(BAND_ROWS)) {
            let mut lo = slot.0;
            let mut hi = slot.1;
            for &v in chunk {
                lo = lo.min(v);
                hi = hi.max(v);
            }
            *slot = (lo, hi);
        }
    }
}

/// Copies one tile's flat 64-pixel `(src_rise, src_fall)` bitsets into row-major
/// `(rise_dst, fall_dst)` bitsets (a direct slice copy when `width` is a multiple of 64).
fn copy_tile_bits_into(
    src_rise: &[u64],
    src_fall: &[u64],
    width: usize,
    rows: usize,
    words_per_row: usize,
    rise_dst: &mut [u64],
    fall_dst: &mut [u64],
) {
    if width.is_multiple_of(64) {
        let total_words = rows * words_per_row;
        rise_dst[..total_words].copy_from_slice(&src_rise[..total_words]);
        fall_dst[..total_words].copy_from_slice(&src_fall[..total_words]);
        return;
    }
    for r in 0..rows {
        let row_px = r * width;
        let w_off = r * words_per_row;
        for wi in 0..words_per_row {
            let px = row_px + wi * 64;
            let len = (width - wi * 64).min(64);
            let sw = px >> 6;
            let sh = px & 63;
            let mask = if len == 64 {
                !0_u64
            } else {
                (1_u64 << len) - 1
            };
            let mut rv = src_rise[sw] >> sh;
            let mut fv = src_fall[sw] >> sh;
            if sh != 0 && sh + len > 64 {
                rv |= src_rise[sw + 1] << (64 - sh);
                fv |= src_fall[sw + 1] << (64 - sh);
            }
            rise_dst[w_off + wi] = rv & mask;
            fall_dst[w_off + wi] = fv & mask;
        }
    }
}

/// Unpacks 64-pixel bitmask words into a `bool` slice.
#[inline(never)]
fn unpack_bits_into_bools(src: &[u64], dst: &mut [bool]) {
    dst.fill(false);
    let len = dst.len();
    for (blk_i, &word) in src.iter().enumerate() {
        let mut w = word;
        if w == 0 {
            continue;
        }
        let base = blk_i * 64;
        while w != 0 {
            let off = w.trailing_zeros() as usize;
            w &= w - 1;
            let idx = base + off;
            if idx < len {
                dst[idx] = true;
            }
        }
    }
}

/// Packs an `Option<Direction>` slice into `(rise, fall)` 64-pixel bitmask words (fallback paths).
#[inline(never)]
fn pack_tr_into_bits(tr_slice: &[Option<Direction>], rise: &mut [u64], fall: &mut [u64]) {
    for (blk_i, chunk) in tr_slice.chunks(64).enumerate() {
        let mut rw = 0_u64;
        let mut fw = 0_u64;
        for (k, &d) in chunk.iter().enumerate() {
            match d {
                Some(Direction::Rising) => rw |= 1_u64 << k,
                Some(Direction::Falling) => fw |= 1_u64 << k,
                None => {}
            }
        }
        rise[blk_i] = rw;
        fall[blk_i] = fw;
    }
}

/// Copies one tile's flat 64-pixel bitmask into a row-major bitmask
/// (a direct slice copy when `width` is a multiple of 64).
fn copy_tile_mask_into(
    src: &[u64],
    width: usize,
    rows: usize,
    words_per_row: usize,
    dst: &mut [u64],
) {
    if width.is_multiple_of(64) {
        let total_words = rows * words_per_row;
        dst[..total_words].copy_from_slice(&src[..total_words]);
        return;
    }
    for r in 0..rows {
        let row_px = r * width;
        let w_off = r * words_per_row;
        for wi in 0..words_per_row {
            let px = row_px + wi * 64;
            let len = (width - wi * 64).min(64);
            let sw = px >> 6;
            let sh = px & 63;
            let mask = if len == 64 {
                !0_u64
            } else {
                (1_u64 << len) - 1
            };
            let mut v = src[sw] >> sh;
            if sh != 0 && sh + len > 64 {
                v |= src[sw + 1] << (64 - sh);
            }
            dst[w_off + wi] = v & mask;
        }
    }
}

/// Builds 64-pixel `changed_masks` (and optional `sc_single_masks` / `sc_multi_masks` /
/// `sc_toward_masks` for `detect_single_channel_8_with_masks_soa`) directly over contiguous
/// `SoA` `(r, g, b)` slices using pure 16-wide baseline-SSE2 passes.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_bitwise_bool,
    reason = "SoA prev/now RGB planes, clamp threshold, and 5 preallocated 64-pixel output bitsets"
)]
#[inline(never)]
pub(super) fn build_changed_and_sc_masks_8_soa(
    prev_r: &[u8],
    prev_g: &[u8],
    prev_b: &[u8],
    now_r: &[u8],
    now_g: &[u8],
    now_b: &[u8],
    sc_clamp_low: Option<u8>,
    changed_masks: &mut [u64],
    light_changed_masks: &mut [u64],
    sc_single_masks: &mut [u64],
    sc_multi_masks: &mut [u64],
    sc_toward_masks: &mut [u64],
) -> (u64, u64) {
    let mut any_diff = 0_u64;
    let mut any_light_diff = 0_u64;
    let pixels = now_r.len();
    let num_blocks = pixels.div_ceil(64);
    if let Some(low) = sc_clamp_low {
        for blk_i in 0..num_blocks {
            let base = blk_i * 64;
            let len = (pixels - base).min(64);
            let mut ch_f = [0_u8; 64];
            let mut si_f = [0_u8; 64];
            let mut mu_f = [0_u8; 64];
            let mut tw_f = [0_u8; 64];
            let mut any = 0_u8;
            if len == 64 {
                let pr: &[u8; 64] = prev_r[base..base + 64].try_into().expect("64 pr");
                let pg: &[u8; 64] = prev_g[base..base + 64].try_into().expect("64 pg");
                let pb: &[u8; 64] = prev_b[base..base + 64].try_into().expect("64 pb");
                let nr: &[u8; 64] = now_r[base..base + 64].try_into().expect("64 nr");
                let ng: &[u8; 64] = now_g[base..base + 64].try_into().expect("64 ng");
                let nb: &[u8; 64] = now_b[base..base + 64].try_into().expect("64 nb");
                for k in 0..64 {
                    let r0 = pr[k];
                    let g0 = pg[k];
                    let b0 = pb[k];
                    let r1 = nr[k];
                    let g1 = ng[k];
                    let b1 = nb[k];
                    let d = u8::from((r0 != r1) | (g0 != g1) | (b0 != b1));
                    ch_f[k] = d;
                    any |= d;
                    let c0 = u8::from(r0.max(low) != r1.max(low));
                    let c1 = u8::from(g0.max(low) != g1.max(low));
                    let c2 = u8::from(b0.max(low) != b1.max(low));
                    let sum = c0 + c1 + c2;
                    si_f[k] = u8::from(sum == 1);
                    mu_f[k] = u8::from(sum > 1);
                    tw_f[k] = (c0 & u8::from(r1 > r0))
                        | (c1 & u8::from(g0 > g1))
                        | (c2 & u8::from(b0 > b1));
                }
            } else {
                for k in 0..len {
                    let idx = base + k;
                    let r0 = prev_r[idx];
                    let g0 = prev_g[idx];
                    let b0 = prev_b[idx];
                    let r1 = now_r[idx];
                    let g1 = now_g[idx];
                    let b1 = now_b[idx];
                    let d = u8::from((r0 != r1) | (g0 != g1) | (b0 != b1));
                    ch_f[k] = d;
                    any |= d;
                    let c0 = u8::from(r0.max(low) != r1.max(low));
                    let c1 = u8::from(g0.max(low) != g1.max(low));
                    let c2 = u8::from(b0.max(low) != b1.max(low));
                    let sum = c0 + c1 + c2;
                    si_f[k] = u8::from(sum == 1);
                    mu_f[k] = u8::from(sum > 1);
                    tw_f[k] = (c0 & u8::from(r1 > r0))
                        | (c1 & u8::from(g0 > g1))
                        | (c2 & u8::from(b0 > b1));
                }
            }
            if any == 0 {
                changed_masks[blk_i] = 0;
                light_changed_masks[blk_i] = 0;
                sc_single_masks[blk_i] = 0;
                sc_multi_masks[blk_i] = 0;
                sc_toward_masks[blk_i] = 0;
                continue;
            }
            let ch_mask = pack_flags_64(&ch_f, len);
            let si_mask = pack_flags_64(&si_f, len);
            let mu_mask = pack_flags_64(&mu_f, len);
            let light_mask = si_mask | mu_mask;
            any_diff |= ch_mask;
            any_light_diff |= light_mask;
            changed_masks[blk_i] = ch_mask;
            light_changed_masks[blk_i] = light_mask;
            sc_single_masks[blk_i] = si_mask;
            sc_multi_masks[blk_i] = mu_mask;
            sc_toward_masks[blk_i] = pack_flags_64(&tw_f, len);
        }
    } else {
        for blk_i in 0..num_blocks {
            let base = blk_i * 64;
            let len = (pixels - base).min(64);
            let mut ch_f = [0_u8; 64];
            let mut any = 0_u8;
            if len == 64 {
                let pr: &[u8; 64] = prev_r[base..base + 64].try_into().expect("64 pr");
                let pg: &[u8; 64] = prev_g[base..base + 64].try_into().expect("64 pg");
                let pb: &[u8; 64] = prev_b[base..base + 64].try_into().expect("64 pb");
                let nr: &[u8; 64] = now_r[base..base + 64].try_into().expect("64 nr");
                let ng: &[u8; 64] = now_g[base..base + 64].try_into().expect("64 ng");
                let nb: &[u8; 64] = now_b[base..base + 64].try_into().expect("64 nb");
                for k in 0..64 {
                    let d = u8::from((pr[k] != nr[k]) | (pg[k] != ng[k]) | (pb[k] != nb[k]));
                    ch_f[k] = d;
                    any |= d;
                }
            } else {
                for (k, slot) in ch_f.iter_mut().take(len).enumerate() {
                    let idx = base + k;
                    let d = u8::from(
                        (prev_r[idx] != now_r[idx])
                            | (prev_g[idx] != now_g[idx])
                            | (prev_b[idx] != now_b[idx]),
                    );
                    *slot = d;
                    any |= d;
                }
            }
            let mask = if any != 0 {
                pack_flags_64(&ch_f, len)
            } else {
                0
            };
            any_diff |= mask;
            any_light_diff |= mask;
            changed_masks[blk_i] = mask;
            light_changed_masks[blk_i] = mask;
        }
    }
    (any_diff, any_light_diff)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{
        LenientOutcome, Limit, ParallelAnalyzer, SharedPatternScans, Verdict, WarningKind,
    };
    use crate::bands::Bands;
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::frame::{BitDepth, ChromaSubsampling, FieldOrder, FrameFormat, Pixels, TimeBase};
    use crate::rule_set::{RULE_SETS, RuleSet, RuleSetId, WCAG_2_3_1};
    use crate::viewing_condition::ViewingCondition;
    use seizurecheck_testgen::workload;
    use std::num::NonZeroUsize;
    use std::slice::from_ref;

    fn test_format(width: usize, height: usize) -> FrameFormat {
        FrameFormat {
            width: u32::try_from(width).expect("width fits u32"),
            height: u32::try_from(height).expect("height fits u32"),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                matrix: Matrix::Bt709,
                range: Range::Narrow,
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
            },
            field_order: FieldOrder::Progressive,
        }
    }

    fn make_ycbcr_frame(
        format: FrameFormat,
        pts: i64,
        time_base: TimeBase,
        fill_fn: impl Fn(usize, usize) -> (u8, u8, u8),
    ) -> Frame {
        let width = usize::try_from(format.width).expect("width");
        let height = usize::try_from(format.height).expect("height");
        let mut y = vec![16_u8; width * height];
        let mut cb = vec![128_u8; (width / 2) * (height / 2)];
        let mut cr = vec![128_u8; (width / 2) * (height / 2)];
        for row in 0..height {
            for col in 0..width {
                let (yv, cbv, crv) = fill_fn(row, col);
                y[row * width + col] = yv;
                if (row & 1) == 0 && (col & 1) == 0 {
                    cb[(row / 2) * (width / 2) + (col / 2)] = cbv;
                    cr[(row / 2) * (width / 2) + (col / 2)] = crv;
                }
            }
        }
        Frame::new(
            format,
            Timestamp { pts, time_base },
            Pixels::PlanarYCbCr8 {
                subsampling: ChromaSubsampling::Cs420,
                y,
                cb,
                cr,
            },
        )
        .expect("valid test frame")
    }

    fn assert_tier_snap_eq(
        got: Option<&crate::flash::counting::BatchTierSnap>,
        exp: Option<&crate::flash::counting::BatchTierSnap>,
        idx: usize,
    ) {
        match (got, exp) {
            (None, None) => {}
            (Some(g), Some(e)) => {
                assert_eq!(g.fast_area, e.fast_area, "tier {idx} fast_area");
                assert_eq!(g.flashing, e.flashing, "tier {idx} flashing");
                for (si, (gs, es)) in g.since.iter().zip(e.since.iter()).enumerate() {
                    assert_eq!(
                        gs.map(|s| (s.frame, s.ring_was_full)),
                        es.map(|s| (s.frame, s.ring_was_full)),
                        "tier {idx} since[{si}]"
                    );
                }
            }
            _ => panic!("tier {idx} Some/None mismatch: got={got:?}, exp={exp:?}"),
        }
    }

    fn whole_batch(
        frames: &[Frame],
        next: Option<Timestamp>,
    ) -> Vec<(Arc<Frame>, Option<Timestamp>)> {
        frames
            .iter()
            .enumerate()
            .map(|(i, frame)| {
                let after = frames.get(i + 1).map(Frame::timestamp).or(next);
                (Arc::new(frame.clone()), after)
            })
            .collect()
    }

    /// Analyses three frames one by one and the next 20 as a batch, up to where the snapshots
    /// of its earlier frames are due.
    fn prepared_first_batch(
        format: FrameFormat,
        frames: &[Frame],
    ) -> (Analyzer, super::All6PreparedP1b) {
        let mut analyzer =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
        let width = usize::try_from(format.width).expect("width fits usize");
        analyzer.bands =
            Arc::new(Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap());
        analyzer.measure_part(MeasurementPass::FlashAndBounds);
        analyzer.enable_async_pattern_bounds(2);
        analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        for frame in &frames[..3] {
            analyzer.push(frame).expect("opening frame");
        }
        let batch = whole_batch(&frames[3..23], Some(frames[23].timestamp()));
        let plan = analyzer
            .plan_all6_batch(&batch)
            .expect("the first batch must plan on All-6");
        let raw = analyzer.run_all6_p1(&batch, plan);
        let prepared = analyzer.prepare_all6_p1b(raw);
        (analyzer, prepared)
    }

    fn run_direct_and_parallel(
        format: FrameFormat,
        frames: &[Frame],
    ) -> (super::super::Analysis, super::super::Analysis) {
        let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
            .expect("direct")
            .map_flashes();
        for frame in frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 22,
        )
        .expect("parallel")
        .map_flashes();
        parallel.keep_recent(1 << 24);
        parallel
            .feed_with_pictures(
                |offer| {
                    for (idx, frame) in frames.iter().enumerate() {
                        let next = frames.get(idx + 1).map(Frame::timestamp);
                        offer(frame.clone(), next).expect("offer");
                    }
                },
                |_, _| {},
            )
            .expect("feed");
        parallel.replay_recent(None, |_, _| {});
        for (first, last) in parallel.replay_stretches(None) {
            for pos in first..=last {
                parallel.replay(pos, &frames[usize::try_from(pos).expect("pos")]);
            }
        }
        let actual = parallel
            .finish(None)
            .expect("parallel finish")
            .expect("parallel resolved");
        (expected, actual)
    }

    fn gentle_flashes_with_red(
        format: FrameFormat,
        time_base: TimeBase,
        times: impl IntoIterator<Item = i64>,
        first_change: usize,
        red_frames: &[usize],
        inside: bool,
    ) -> Vec<Frame> {
        let half = usize::try_from(format.width).expect("width") / 2;
        times
            .into_iter()
            .enumerate()
            .map(|(i, pts)| {
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    let left = col < half;
                    if red_frames.contains(&i) && row < 8 && col % half < 8 && left == inside {
                        return (53, 108, 216);
                    }
                    let bright = left
                        && i >= first_change
                        && (i >= first_change + 12 || (i - first_change) % 4 < 2);
                    (if bright { 146 } else { 110 }, 128, 130)
                })
            })
            .collect()
    }

    fn red_denied_spans(analysis: &crate::analysis::Analysis) -> Vec<(u64, u64)> {
        use crate::rule_set::FlashKind;

        analysis
            .result(RuleSetId::NhkJba)
            .expect("NHK/JBA")
            .failures
            .iter()
            .filter(|failure| {
                failure.kind == FlashKind::Luminance && failure.limit == Limit::Flashes
            })
            .map(|failure| (failure.start.frame, failure.end.frame))
            .collect()
    }

    #[test]
    fn a_red_transition_expires_inside_a_batch_of_gentle_flashes() {
        // 9 frames last 360 ms, so the batch does not end before the failure.
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        for (width, inside) in [(160, true), (160, false), (128, true), (128, false)] {
            let format = test_format(width, 64);
            // The seventh change at 24 brings the left half over the limit. The
            // return from red at 6 expires at 31, exactly one second later.
            // The second patch at 38 advances the same pixels' history in this batch.
            let frames = gentle_flashes_with_red(format, time_base, 0..44, 12, &[5, 38], inside);
            let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
                .expect("direct")
                .map_flashes();
            for frame in &frames {
                direct.push(frame).expect("direct push");
            }
            let expected = direct.finish().expect("direct finish");
            let spans: &[(u64, u64)] = if inside { &[(24, 30)] } else { &[] };
            assert_eq!(red_denied_spans(&expected), spans, "width = {width}");

            let mut parallel = ParallelAnalyzer::new(
                &RULE_SETS,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                1 << 22,
            )
            .expect("parallel")
            .map_flashes();
            parallel.set_queue_capacity(64);
            for range in [0..23, 23..43, 43..44] {
                parallel.primary_mut().max_committed_all6_batch = 0;
                parallel
                    .feed(|offer| {
                        for i in range.clone() {
                            let next = frames.get(i + 1).map(Frame::timestamp);
                            offer(frames[i].clone(), next).expect("frame accepted");
                        }
                    })
                    .expect("feed");
                if range.start == 23 {
                    let primary = parallel.primary_mut();
                    // Rows of whole blocks let a batch span 48 frames from the start of
                    // its first window, and others 38.
                    let longest = if width == 128 { 20 } else { 16 };
                    assert_eq!(primary.max_committed_all6_batch, longest);
                    assert_eq!(
                        primary
                            .countings
                            .iter()
                            .any(|stage| stage.counter.is_bitsliced()),
                        width == 128
                    );
                }
            }
            parallel.replay_recent(None, |_, _| {});
            for (first, last) in parallel.replay_stretches(None) {
                for pos in first..=last {
                    parallel.replay(pos, &frames[usize::try_from(pos).expect("pos")]);
                }
            }
            let actual = parallel.finish(None).expect("finish").expect("resolved");
            assert_eq!(actual, expected, "width = {width}, inside = {inside}");
        }
    }

    /// The analysis of `frames` one at a time, and in batches when they come in `ranges`, with
    /// the frames of the longest batch in each range.
    fn run_direct_and_in_ranges(
        format: FrameFormat,
        frames: &[Frame],
        ranges: &[std::ops::Range<usize>],
    ) -> (super::super::Analysis, super::super::Analysis, Vec<usize>) {
        let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
            .expect("direct")
            .map_flashes();
        for frame in frames {
            direct.push(frame).expect("direct push");
        }
        let (batched, longest) = run_in_ranges(format, frames, ranges);
        (direct.finish().expect("direct finish"), batched, longest)
    }

    /// The analysis of `frames` in batches when they come in `ranges`, with the frames of the
    /// longest batch in each range. Recounts the runs of every counter after each range.
    fn run_in_ranges(
        format: FrameFormat,
        frames: &[Frame],
        ranges: &[std::ops::Range<usize>],
    ) -> (super::super::Analysis, Vec<usize>) {
        run_rule_sets_in_ranges(&RULE_SETS, format, frames, ranges)
    }

    /// As [`run_in_ranges`], for `rule_sets`.
    fn run_rule_sets_in_ranges(
        rule_sets: &[RuleSet],
        format: FrameFormat,
        frames: &[Frame],
        ranges: &[std::ops::Range<usize>],
    ) -> (super::super::Analysis, Vec<usize>) {
        let mut parallel = ParallelAnalyzer::new(
            rule_sets,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 22,
        )
        .expect("parallel")
        .map_flashes();
        parallel.set_queue_capacity(64);
        let mut longest = Vec::new();
        for range in ranges {
            parallel.primary_mut().max_committed_all6_batch = 0;
            parallel
                .feed(|offer| {
                    for i in range.clone() {
                        let next = frames.get(i + 1).map(Frame::timestamp);
                        offer(frames[i].clone(), next).expect("frame accepted");
                    }
                })
                .expect("feed");
            longest.push(parallel.primary_mut().max_committed_all6_batch);
            let error = parallel.primary_mut().histogram_error();
            assert_eq!(error, None, "after {range:?}");
        }
        parallel.replay_recent(None, |_, _| {});
        for (first, last) in parallel.replay_stretches(None) {
            for pos in first..=last {
                parallel.replay(pos, &frames[usize::try_from(pos).expect("pos")]);
            }
        }
        let analysis = parallel.finish(None).expect("finish").expect("resolved");
        (analysis, longest)
    }

    /// A clip that `seed` alone decides, with the ranges in which its frames come.
    ///
    /// It has 100 frames of 64 to 200 by 32 or 48 pixels at 5 to 240 frames per second, with
    /// even times, uneven times, a slower part or gaps of up to two seconds. The picture has
    /// cells of 32 pixels: cuts, fades, flashes in grey and in red, and pauses of 26 frames or
    /// more.
    fn random_clip(seed: u64) -> (FrameFormat, Vec<Frame>, Vec<std::ops::Range<usize>>, String) {
        random_clip_at(seed, None)
    }

    /// As [`random_clip`], at `rate` frames per second where it is given.
    fn random_clip_at(
        seed: u64,
        rate: Option<u32>,
    ) -> (FrameFormat, Vec<Frame>, Vec<std::ops::Range<usize>>, String) {
        const CELL: usize = 32;
        const FRAMES: usize = 100;
        const RATES: [u32; 16] = [
            5, 7, 8, 9, 10, 12, 15, 24, 25, 30, 50, 60, 100, 120, 144, 240,
        ];
        const BLACK: (u8, u8, u8) = (16, 128, 128);
        // A saturated red, a dimmer one, and one so dark that only some rule sets count it.
        const REDS: [(u8, u8, u8); 3] = [(81, 90, 240), (55, 105, 190), (24, 122, 140)];
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut below = move |limit: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 16) % limit
        };
        let small = |value: u64| u8::try_from(value).expect("8 bits");
        let index = |value: u64| usize::try_from(value).expect("an index");
        let (width, height) = (
            [64, 128, 160, 192, 200][index(below(5))],
            [32, 48][index(below(2))],
        );
        let format = test_format(width, height);
        let drawn = RATES[index(below(16))];
        let rate = rate.unwrap_or(drawn);
        let times = ["even", "uneven", "slower", "gaps"][index(below(4))];
        let time_base = TimeBase::new(1, rate * 12).expect("a rate");
        let columns = width.div_ceil(CELL);
        let rows = height.div_ceil(CELL);
        let mut cells = vec![BLACK; columns * rows];
        let mut frames = Vec::new();
        let mut pts = 0;
        while frames.len() < FRAMES {
            let scene = below(7);
            let luma = small(30 + below(200));
            let tint = [128, 130, 134][index(below(3))];
            let red = REDS[index(below(3))];
            let (step, share) = (1 + below(5), 1 + below(3));
            let lit: Vec<bool> = cells.iter().map(|_| below(share) == 0).collect();
            let length = match scene {
                0 => 26 + below(8),
                1 => 1,
                _ => 5 + below(30),
            };
            for frame in 0..length {
                let high = frame / step % 2 == 0;
                match scene {
                    // A cut to one colour.
                    1 => cells.fill((luma, 128, tint)),
                    // A fade of the whole picture, up or down.
                    2 => cells.iter_mut().for_each(|cell| {
                        cell.0 = if step % 2 == 0 {
                            cell.0.saturating_add(6).min(235)
                        } else {
                            cell.0.saturating_sub(6).max(16)
                        };
                    }),
                    // Flashes of some cells in grey, or between grey and red.
                    3..=5 if frame % step == 0 => {
                        for (cell, _) in cells.iter_mut().zip(&lit).filter(|&(_, &lit)| lit) {
                            *cell = match (scene, high) {
                                (3, true) => (luma, 128, tint),
                                (3, false) => (luma / 3 + 16, 128, tint),
                                (_, true) => red,
                                (_, false) => (luma, 128, tint),
                            };
                        }
                    }
                    // Cells of red that come and go one at a time.
                    6 if frame % step == 0 => {
                        let cell = index(below(cells.len() as u64));
                        cells[cell] = if below(2) == 0 {
                            red
                        } else {
                            (luma, 128, tint)
                        };
                    }
                    // A pause, or a frame between two changes.
                    _ => {}
                }
                frames.push(make_ycbcr_frame(format, pts, time_base, |row, col| {
                    cells[row / CELL * columns + col / CELL]
                }));
                let longer = match times {
                    "uneven" => below(24),
                    "slower" if (30..70).contains(&frames.len()) => 24,
                    "gaps" if below(20) == 0 => below(24 * u64::from(rate)),
                    _ => 11,
                };
                pts += i64::try_from(1 + longer).expect("a time");
            }
        }
        let mut ranges = Vec::new();
        let mut from = 0;
        while from < frames.len() {
            let longest = if below(3) == 0 { 2 } else { 60 };
            let to = frames.len().min(from + 1 + index(below(longest)));
            ranges.push(from..to);
            from = to;
        }
        let clip = format!("seed {seed}: {width} by {height}, {rate} fps, {times} times");
        (format, frames, ranges, clip)
    }

    /// Analyses `frames` one at a time and recounts the runs of every counter after each.
    fn recounted(
        rule_sets: &[crate::rule_set::RuleSet],
        format: FrameFormat,
        frames: &[Frame],
        clip: &str,
    ) -> super::super::Analysis {
        let mut analyzer = Analyzer::new(rule_sets, ViewingCondition::Default, format)
            .expect("an analyzer")
            .map_flashes();
        for (i, frame) in frames.iter().enumerate() {
            analyzer.push(frame).expect("a frame");
            assert_eq!(analyzer.histogram_error(), None, "{clip}, frame {i}");
        }
        analyzer.finish().expect("a result")
    }

    /// Holds the results of `frames` against all rule sets together, one at a time and in
    /// batches when they come in `ranges`, against the result of each rule set alone, and
    /// recounts the runs of every counter on the way.
    fn assert_together_as_alone(
        format: FrameFormat,
        frames: &[Frame],
        ranges: &[std::ops::Range<usize>],
        clip: &str,
    ) -> super::super::Analysis {
        let single = recounted(&RULE_SETS, format, frames, clip);
        for rule_set in &RULE_SETS {
            let alone = recounted(std::slice::from_ref(rule_set), format, frames, clip);
            assert_eq!(
                single.result(rule_set.id),
                alone.result(rule_set.id),
                "{clip}"
            );
        }
        let (batched, _) = run_in_ranges(format, frames, ranges);
        assert_eq!(batched, single, "{clip}");
        single
    }

    #[test]
    fn a_count_over_the_limit_does_not_depend_on_when_the_area_reaches_it() {
        // Two areas of a fifth of the frame each change at ten frames in a row, one after the
        // other. Only both together are more than a quarter, so ITU-R comes near its limit when
        // the first has all its transitions already. At 25 fps the frames before a gap come in a
        // batch, and the ones after it one at a time.
        for (rate, before) in [(25, 40), (30, 90), (60, 150)] {
            let time_base = TimeBase::new(1, rate).expect("a frame rate");
            for width in [128, 720] {
                let format = test_format(width, 48);
                let frames: Vec<Frame> = (1..=before + 45)
                    .map(|n: i64| {
                        let shown = n + if n > before {
                            i64::from(rate) * 3 / 2
                        } else {
                            0
                        };
                        let step = n - before - 1;
                        let changes = [step.clamp(0, 10), (step - 10).clamp(0, 10)];
                        let whole = n <= before && n % (i64::from(rate) * 2 / 5) == 1;
                        make_ycbcr_frame(format, shown, time_base, |_, column| {
                            let area = match column * 10 / width {
                                0..2 => changes[0],
                                4..6 => changes[1],
                                _ => 0,
                            };
                            let bright = whole != (area % 2 == 1);
                            (if bright { 199 } else { 82 }, 128, 128)
                        })
                    })
                    .collect();
                let clip = format!("{rate} fps, width {width}, {before} frames before");
                let gap = usize::try_from(before).expect("a place");
                let one_by_one = (gap..frames.len()).map(|frame| frame..frame + 1);
                let ranges: Vec<_> = core::iter::once(0..gap).chain(one_by_one).collect();
                let analysis = assert_together_as_alone(format, &frames, &ranges, &clip);
                let itu_r = analysis.result(RuleSetId::ItuRBt1702).expect("ITU-R");
                let failure = itu_r.failures.first().expect("a failure");
                let found = (failure.transitions, failure.transitions_lower_bound);
                assert_eq!(found, (10, false), "{clip}");
            }
        }
    }

    #[test]
    fn grey_changes_that_left_the_window_do_not_count_after_the_first_colour() {
        // Five changes in grey, a still picture, the first colour more than two seconds after the
        // last of them, and six slow changes, which all rule sets allow.
        let time_base = TimeBase::new(1, 24).expect("24 fps");
        for width in [128, 1920] {
            let format = test_format(width, 32);
            for colour in [50, 56, 62] {
                let frames: Vec<Frame> = (1..=colour + 45)
                    .map(|n: i64| {
                        let changes =
                            (n - 1).clamp(0, 5) + (n - colour - 1).div_euclid(3).clamp(0, 6);
                        let luma = if changes % 2 == 0 { 199 } else { 82 };
                        let cr = if n >= colour { 134 } else { 128 };
                        make_ycbcr_frame(format, n, time_base, |_, _| (luma, 128, cr))
                    })
                    .collect();
                let clip = format!("width {width}, first colour at {colour}");
                let (direct, batched, longest) =
                    run_direct_and_in_ranges(format, &frames, from_ref(&(0..frames.len())));
                let itu_r = direct.result(RuleSetId::ItuRBt1702).expect("ITU-R");
                assert_eq!(itu_r.verdict, Verdict::Pass, "{clip}");
                assert!(longest[0] >= 15, "{clip}: {longest:?}");
                assert_eq!(batched, direct, "{clip}");
            }
        }
    }

    #[test]
    fn a_red_change_after_a_colour_that_came_back_starts_at_the_last_frame_of_it() {
        // All colours are about as bright. The first is a weak red, 0.1957 from the brown in
        // u'v', so the change to the brown is no transition. The brown comes back after an orange
        // and holds from frame 7 to frame 16. The slow change to the full red then starts at
        // frame 16 and is no transition within 66 ms. With the six quick changes after it there
        // are seven, the last one 24 or 25 frames after frame 16.
        const WEAK_RED: (u8, u8, u8) = (90, 127, 215);
        const BROWN: (u8, u8, u8) = (126, 96, 140);
        const ORANGE: (u8, u8, u8) = (123, 88, 156);
        const FULL_RED: (u8, u8, u8) = (61, 103, 237);
        const SLOW: [(u8, u8, u8); 9] = [
            (125, 95, 149),
            (124, 95, 157),
            (121, 95, 164),
            (119, 94, 172),
            (116, 94, 179),
            (112, 95, 187),
            (107, 95, 194),
            (101, 96, 203),
            (92, 97, 213),
        ];
        let format = test_format(64, 32);
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        for (reds, verdict) in [(8, Verdict::Fail), (9, Verdict::Pass)] {
            let mut colours = vec![WEAK_RED, BROWN, BROWN, ORANGE, ORANGE, ORANGE];
            colours.extend([BROWN; 10]);
            colours.extend(SLOW);
            colours.extend([FULL_RED, BROWN]);
            colours.extend(vec![FULL_RED; reds]);
            colours.extend([BROWN, BROWN, FULL_RED, BROWN]);
            colours.extend([FULL_RED; 30]);
            let frames: Vec<Frame> = (0..)
                .zip(&colours)
                .map(|(pts, &colour)| make_ycbcr_frame(format, pts, time_base, |_, _| colour))
                .collect();
            let (direct, batched, _) =
                run_direct_and_in_ranges(format, &frames, from_ref(&(0..frames.len())));
            for rule_set in RULE_SETS.iter().filter(|of| of.id != RuleSetId::Trace2024) {
                let result = direct.result(rule_set.id).expect("a result");
                assert_eq!(
                    result.verdict, verdict,
                    "{}, {reds} reds",
                    rule_set.short_name
                );
            }
            assert_eq!(batched, direct, "{reds} reds");
        }
    }

    #[test]
    fn a_part_near_the_limit_at_some_frames_only_is_in_the_extended_flashing_warning() {
        // At 15 fps the upper half changes at every third frame for 10 s. The lowest quarter
        // changes four times within 15 frames and then not for two seconds, again and again, at
        // the frames of the upper half or one or two frames after them.
        let format = test_format(128, 64);
        let time_base = TimeBase::new(1, 15).expect("15 fps");
        for first in 1..=3 {
            let frames: Vec<Frame> = (0..150)
                .map(|n: i64| {
                    let since = n - first;
                    let in_round = (since.rem_euclid(42) / 3).min(3) + 1;
                    let changes = [n / 3, since.div_euclid(42) * 4 + in_round];
                    make_ycbcr_frame(format, n, time_base, |row, _| {
                        let so_far = match row {
                            0..32 => changes[0],
                            48.. => changes[1],
                            _ => 0,
                        };
                        (if so_far % 2 == 0 { 40 } else { 200 }, 128, 128)
                    })
                })
                .collect();
            let clip = format!("lowest quarter from frame {first}");
            let analysis = assert_together_as_alone(format, &frames, &[0..2, 2..150], &clip);
            let itu_r = analysis.result(RuleSetId::ItuRBt1702).expect("ITU-R");
            let warnings: Vec<_> = itu_r
                .warnings
                .iter()
                .filter(|warning| warning.kind == super::super::WarningKind::ExtendedFlashing)
                .map(|warning| {
                    (
                        warning.area_pixels,
                        warning.bounds.top,
                        warning.bounds.bottom,
                    )
                })
                .collect();
            // Three quarters of the frame, down to its last row.
            assert_eq!(warnings, [(128 * 48, 0, 64)], "{clip}");
        }
    }

    #[test]
    fn each_rule_set_gets_its_own_result_on_random_clips() {
        // Four clips more. With other code, a batch read an out-of-date copy of shared runs in the
        // first two, and left out a part near the limit in the others.
        for seed in (1..=60).chain([2754, 6335, 1363, 3816]) {
            let (format, frames, ranges, clip) = random_clip(seed);
            assert_together_as_alone(format, &frames, &ranges, &clip);
        }
    }

    /// The counting window has more than 26 frames, which only bit slices hold.
    #[test]
    fn each_rule_set_gets_its_own_result_on_random_clips_with_a_window_over_26_frames() {
        let mut longest = 0;
        for rate in [30, 33, 40] {
            for seed in 1..=15 {
                let (format, frames, ranges, clip) = random_clip_at(seed, Some(rate));
                assert_together_as_alone(format, &frames, &ranges, &clip);
                let whole = [0..40, 40..frames.len()];
                let (_, batches) = run_in_ranges(format, &frames, &whole);
                longest = longest.max(batches[1]);
            }
        }
        assert!(longest > 1, "{longest} frames in the longest batch");
    }

    /// 25 frames 1 ms apart leave the window in one step, one second after they came. The frames of
    /// the batch that starts there take their places in the ring of the bit slices before the runs
    /// of the 25 are taken off. ISO 9241-391 is left out, because no batch follows such frames where
    /// its merged flashes are counted.
    #[test]
    fn runs_of_a_burst_of_frames_leave_the_count_when_a_batch_starts_a_second_later() {
        let format = test_format(128, 64);
        let time_base = TimeBase::new(1, 24_000).expect("a time base");
        let frames: Vec<Frame> = (0..100)
            .map(|index: i64| {
                let pts = index.min(24) * 24 + (index - 24).max(0) * 1_000;
                // Five changes within the burst, and six once it has left the window.
                let changes = index.clamp(0, 5) + (index - 72).clamp(0, 18) / 3;
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    if row < 8 && col < 8 {
                        // Batches begin once the video has colour.
                        (63, 102, 240)
                    } else if changes % 2 == 0 {
                        (40, 128, 128)
                    } else {
                        (180, 128, 128)
                    }
                })
            })
            .collect();
        let rule_sets: Vec<RuleSet> = RULE_SETS
            .iter()
            .filter(|rule_set| rule_set.id != RuleSetId::Iso9241_391)
            .copied()
            .collect();
        let whole = 0..frames.len();
        let (batched, _) =
            run_rule_sets_in_ranges(&rule_sets, format, &frames, std::slice::from_ref(&whole));
        assert_eq!(batched, recounted(&rule_sets, format, &frames, "a burst"));
    }

    #[test]
    #[ignore = "the test before it on 6,000 other clips, for a change to counters that share runs"]
    fn each_rule_set_gets_its_own_result_on_many_random_clips() {
        let next = std::sync::atomic::AtomicU64::new(1_000);
        let (failed, verdicts) = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        let (mut failed, mut verdicts) = (Vec::new(), [[0_u32; 2]; 6]);
                        loop {
                            let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if seed >= 7_000 {
                                return (failed, verdicts);
                            }
                            let (format, frames, ranges, clip) = random_clip(seed);
                            let result = std::panic::catch_unwind(|| {
                                assert_together_as_alone(format, &frames, &ranges, &clip)
                            });
                            let Ok(result) = result else {
                                failed.push(clip);
                                continue;
                            };
                            for (rule_set, count) in RULE_SETS.iter().zip(&mut verdicts) {
                                let of_rule_set = result.result(rule_set.id).expect("a result");
                                count[usize::from(of_rule_set.verdict == Verdict::Fail)] += 1;
                            }
                        }
                    })
                })
                .collect();
            let mut all = (Vec::new(), [[0_u32; 2]; 6]);
            for worker in workers {
                let (failed, verdicts) = worker.join().expect("a worker");
                all.0.extend(failed);
                for (sum, of_worker) in all.1.iter_mut().zip(verdicts) {
                    sum[0] += of_worker[0];
                    sum[1] += of_worker[1];
                }
            }
            all
        });
        for (rule_set, [passes, fails]) in RULE_SETS.iter().zip(verdicts) {
            println!("{:?}: {passes} passes, {fails} fails", rule_set.id);
        }
        assert!(failed.is_empty(), "{} clips: {failed:#?}", failed.len());
    }

    #[test]
    fn a_second_of_fewer_than_nine_frames_gives_each_rule_set_its_own_result() {
        // Half of the frame changes between grey and red at each of some frames. A second holds
        // seven or eight frames, in the last two clips only after the fourth frame. Ofcom and
        // ISO 9241-391 then keep the runs of nine frames, and ITU-R doesn't.
        let clips = [(7, 3, 7), (8, 2, 8), (100, 3, 12), (100, 7, 6)];
        for width in [128, 160] {
            let format = test_format(width, 64);
            for (rate, first, changes) in clips {
                let time_base = TimeBase::new(1, rate).expect("a rate");
                let frames: Vec<Frame> = (0..30)
                    .map(|frame: i64| {
                        let pts = match rate {
                            100 => frame.min(3) * 4 + (frame - 3).max(0) * 13,
                            _ => frame,
                        };
                        let change = (frame - first + 1).clamp(0, changes);
                        make_ycbcr_frame(format, pts, time_base, |_, col| {
                            if col >= width / 2 || change % 2 == 0 {
                                (131, 128, 130)
                            } else {
                                (81, 90, 240)
                            }
                        })
                    })
                    .collect();
                let clip = format!("width {width}, rate {rate}, {changes} changes from {first}");
                let result = assert_together_as_alone(format, &frames, &[0..2, 2..30], &clip);
                if rate == 7 {
                    for id in [RuleSetId::OfcomAnnex1, RuleSetId::Iso9241_391] {
                        let verdict = result.result(id).expect("a result").verdict;
                        assert_eq!(verdict, Verdict::Fail, "{clip}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_red_that_one_rule_set_counts_adds_no_change_to_another() {
        // The first colour is a red too dark for a change under Ofcom, but not under ITU-R.
        // Then red and a grey of its luminance take turns, seven changes in all. Those from
        // frame 7 pass under Ofcom, and those from 10 fail at the seventh change alone. With
        // the dark red counted too, both verdicts would be the other way round.
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        for width in [128, 160] {
            let format = test_format(width, 64);
            for (first, step, verdict) in [(7, 3, Verdict::Pass), (10, 4, Verdict::Fail)] {
                let frames: Vec<Frame> = (0..60)
                    .map(|pts: i64| {
                        make_ycbcr_frame(format, pts, time_base, |_, col| {
                            if col >= width / 2 || pts == 0 {
                                (16, 128, 128)
                            } else if pts < 7 {
                                (24, 122, 140)
                            } else if pts < first {
                                (16, 128, 128)
                            } else if ((pts - first) / step).min(6) % 2 == 0 {
                                (81, 90, 240)
                            } else {
                                (131, 128, 128)
                            }
                        })
                    })
                    .collect();
                let clip = format!("width {width}, first change at {first}");
                let result = assert_together_as_alone(format, &frames, &[0..2, 2..60], &clip);
                let ofcom = result.result(RuleSetId::OfcomAnnex1).expect("Ofcom");
                assert_eq!(ofcom.verdict, verdict, "{clip}");
            }
        }
    }

    #[test]
    fn a_slow_change_that_one_counter_counts_adds_none_to_another() {
        // Half of the frame gets slowly brighter. The change is complete at frame 14, which
        // is the first with a colour, and only the counter of slow changes takes it.
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        for width in [128, 160] {
            let format = test_format(width, 64);
            let frames: Vec<Frame> = (0..60)
                .map(|pts: i64| {
                    let slow = u8::try_from(100 + 2 * pts.min(14)).expect("8 bits");
                    let up = pts >= 20 && ((pts - 20) / 3).min(6) % 2 == 0;
                    let cr = if pts >= 14 { 130 } else { 128 };
                    make_ycbcr_frame(format, pts, time_base, |_, col| {
                        if col >= width / 2 {
                            (100, 128, cr)
                        } else {
                            (if up { slow + 60 } else { slow }, 128, cr)
                        }
                    })
                })
                .collect();
            let clip = format!("width {width}");
            assert_together_as_alone(format, &frames, &[0..15, 15..60], &clip);
        }
    }

    #[test]
    fn gentle_flashing_starts_at_its_first_change_at_every_width() {
        // Half of the frame changes gently at every third frame, 48 frames from the first
        // change to the last. That is 1.92 seconds, so NHK/JBA allows it. The limit breaks at
        // the seventh change, which fills the counter of ITU-R but not that of NHK/JBA. The
        // frames are not quite grey, because grey ones are not analysed in batches.
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        for width in [128, 160, 640, 720, 854, 1280] {
            let format = test_format(width, 64);
            let frames: Vec<Frame> = (0..90)
                .map(|pts: i64| {
                    let changes = (pts.clamp(9, 60) - 9) / 3;
                    make_ycbcr_frame(format, pts, time_base, |_, col| {
                        let bright = col < width / 2 && changes % 2 == 1;
                        (if bright { 146 } else { 110 }, 128, 130)
                    })
                })
                .collect();
            // The seventh change is at 30, inside the second range.
            let ranges = [0..25, 25..45, 45..65, 65..85, 85..90];
            let (direct, batched, longest) = run_direct_and_in_ranges(format, &frames, &ranges);
            let nhk_jba = direct.result(RuleSetId::NhkJba).expect("NHK/JBA");
            assert_eq!(nhk_jba.verdict, Verdict::Pass, "width = {width}");
            assert!(!nhk_jba.warnings.is_empty(), "width = {width}");
            assert!(
                nhk_jba
                    .interpretations
                    .iter()
                    .all(|reading| reading.id != "relaxed-duration-from-the-start-of-the-second"),
                "width = {width}"
            );
            assert!(longest[1] > 1, "width = {width}");
            assert_eq!(batched, direct, "width = {width}");
        }
    }

    /// The luma of a pixel that brightens at frame 3 and, after a pause of more than a second,
    /// again at 45, then changes at every third frame up to 66. Its count of 8 falls to 7 when
    /// the change after the pause leaves the window at 70, and to 6 at 73.
    fn flashing_after_a_pause(pts: i64, [dark, middle, bright]: [u8; 3]) -> u8 {
        match pts {
            0..3 => dark,
            45.. if (pts.min(66) - 45) / 3 % 2 == 0 => bright,
            _ => middle,
        }
    }

    #[test]
    fn a_change_after_a_pause_leaves_the_window_inside_a_batch() {
        // One fifth of the columns flashes after a pause, and another one from 52 to 70 without
        // one. So both are over the limit from 70 to 72, and the change after the pause is in
        // none of these windows. The larger steps are too strong for the relaxed tier.
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        let steps = [([110, 146, 172], false), ([110, 160, 200], true)];
        for (width, (levels, too_strong)) in [160, 128]
            .into_iter()
            .flat_map(|width| steps.map(|step| (width, step)))
        {
            let format = test_format(width, 64);
            let frames: Vec<Frame> = (0..100)
                .map(|pts: i64| {
                    let lit = pts >= 52 && (pts.min(70) - 52) / 3 % 2 == 0;
                    make_ycbcr_frame(format, pts, time_base, |_, col| {
                        let luma = match col % 5 {
                            0 => flashing_after_a_pause(pts, levels),
                            2 if lit => levels[1],
                            _ => levels[0],
                        };
                        (luma, 128, 130)
                    })
                })
                .collect();
            let ranges = [0..25, 25..45, 45..65, 65..85, 85..100];
            let (direct, batched, longest) = run_direct_and_in_ranges(format, &frames, &ranges);
            assert!(longest[3] > 7, "width = {width}");
            for (rule_set, fails) in [
                (RuleSetId::ItuRBt1702, true),
                (RuleSetId::NhkJba, too_strong),
            ] {
                let failures = &direct.result(rule_set).expect("analysed").failures;
                assert_eq!(!failures.is_empty(), fails, "{rule_set:?}, {levels:?}");
                for failure in failures {
                    assert_eq!((failure.start.frame, failure.end.frame), (70, 72));
                    assert_eq!(failure.lenient, LenientOutcome::REMAINS);
                }
            }
            assert_eq!(batched, direct, "width = {width}, {levels:?}");
        }
    }

    #[test]
    fn a_moving_flash_uses_the_relaxed_tier_in_batches_as_in_single_frames() {
        // Three tenths of the frame change gently at every third frame, 3 of 160 columns further
        // on at each frame. Part of them is too strong for the tier of NHK/JBA, or saturated red
        // for one frame. The frames are not quite grey, because grey ones are not analysed in
        // batches.
        const GENTLE: u8 = 146;
        const STRONG: u8 = 200;
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        // The luma of the lit object in its upper part, how many of the 64 rows that is, the frame
        // with red in one corner, and the changes that break the tier.
        let cases = [
            (GENTLE, 64, None, None),
            (STRONG, 64, None, Some(7)),
            // Five sixths of its rows are a quarter of the frame. 52 rows are less, and 56 more.
            (STRONG, 52, None, None),
            (STRONG, 56, None, Some(7)),
            (GENTLE, 64, Some(40), Some(7)),
            (GENTLE, 64, Some(5), None),
        ];
        for (width, (upper, strong_rows, red_at, broken)) in [160, 128, 640]
            .into_iter()
            .flat_map(|width| cases.map(|case| (width, case)))
        {
            let format = test_format(width, 64);
            let frames: Vec<Frame> = (0..100)
                .map(|pts: i64| {
                    let changes = (pts.clamp(30, 60) - 30) / 3;
                    let left = usize::try_from(pts).expect("a frame") * width * 3 / 160;
                    make_ycbcr_frame(format, pts, time_base, |row, col| {
                        let along = (col + 2 * width - left % width) % width;
                        let inside = along < width * 3 / 10;
                        if inside && row < 2 && (4..6).contains(&along) && red_at == Some(pts) {
                            (81, 90, 240)
                        } else if inside && changes % 2 == 1 {
                            (if row < strong_rows { upper } else { GENTLE }, 128, 130)
                        } else {
                            (110, 128, 130)
                        }
                    })
                })
                .collect();
            let ranges = [0..25, 25..45, 45..65, 65..85, 85..100];
            let (direct, batched, longest) = run_direct_and_in_ranges(format, &frames, &ranges);
            let case = format!("{width} columns, {upper}, {strong_rows} rows, red at {red_at:?}");
            let nhk_jba = direct.result(RuleSetId::NhkJba).expect("NHK/JBA");
            let failures: Vec<_> = nhk_jba
                .failures
                .iter()
                .map(|failure| (failure.limit, failure.transitions))
                .collect();
            let expected: Vec<_> = broken
                .map(|changes| (Limit::MovingFlashes, changes))
                .into_iter()
                .collect();
            assert_eq!(failures, expected, "{case}");
            assert_eq!(nhk_jba.warnings.is_empty(), broken.is_some(), "{case}");
            assert!(longest[2] > 1, "{case}");
            assert_eq!(batched, direct, "{case}");
        }
    }

    #[test]
    fn a_moving_red_flash_fails_in_batches_as_in_single_frames() {
        // Three tenths of the frame change between a saturated red and the grey of its luminance
        // at every third frame, 3 of 160 columns further on at each frame.
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        for width in [160, 128] {
            let format = test_format(width, 64);
            let frames: Vec<Frame> = (0..100)
                .map(|pts: i64| {
                    let changes = (pts.clamp(30, 60) - 30) / 3;
                    let left = usize::try_from(pts).expect("a frame") * width * 3 / 160;
                    make_ycbcr_frame(format, pts, time_base, |_, col| {
                        let along = (col + 2 * width - left % width) % width;
                        if along < width * 3 / 10 && changes % 2 == 1 {
                            (63, 102, 240)
                        } else {
                            (131, 128, 130)
                        }
                    })
                })
                .collect();
            let ranges = [0..25, 25..45, 45..65, 65..85, 85..100];
            let (direct, batched, longest) = run_direct_and_in_ranges(format, &frames, &ranges);
            for rule_set in [
                RuleSetId::ItuRBt1702,
                RuleSetId::OfcomAnnex1,
                RuleSetId::Iso9241_391,
                RuleSetId::NhkJba,
            ] {
                let failures = &direct.result(rule_set).expect("analysed").failures;
                let found: Vec<_> = failures
                    .iter()
                    .map(|failure| (failure.kind, failure.limit))
                    .collect();
                let expected = [(crate::rule_set::FlashKind::Red, Limit::MovingFlashes)];
                assert_eq!(found, expected, "{rule_set:?}, width = {width}");
            }
            assert!(longest[2] > 1, "width = {width}");
            assert_eq!(batched, direct, "width = {width}");
        }
    }

    #[test]
    fn red_overlap_expires_one_second_after_the_return_from_red() {
        use seizurecheck_testgen::{FRAME_RATES, variable_frame_times};

        // The return from red at 6 precedes the first gentle change at 16
        // by more than 66 ms even at 120 fps. The seventh change is at 28.
        let format = test_format(128, 64);
        let check = |time_base, times: Vec<i64>, last| {
            let frames = gentle_flashes_with_red(format, time_base, times, 16, &[5], true);
            let (direct, parallel) = run_direct_and_parallel(format, &frames);
            for analysis in [&direct, &parallel] {
                assert_eq!(red_denied_spans(analysis), [(28, last)], "{time_base:?}");
            }
        };
        for rate in FRAME_RATES {
            let (numerator, denominator) = rate.pair();
            let time_base = TimeBase::new(denominator, numerator).expect("frame duration");
            let second = i64::try_from(rate.one_second).expect("frames in one second");
            check(
                time_base,
                (0..second + 9).collect(),
                u64::try_from(second + 5).expect("last frame"),
            );
        }
        // Frame 6 is at 200 ms. Frame 36 at 1199 ms still counts it, and
        // frame 37 at 1200 ms is the first to leave it out.
        check(
            TimeBase::new(1, 1000).expect("milliseconds"),
            variable_frame_times(&[1199], 1300),
            36,
        );
    }

    #[test]
    fn p5_sc_pairs_fires_after_black_frame1_and_matches_direct_bit_exact() {
        let width = 384_usize;
        let height = 256_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");

        // Opening frames 0..=4 are pure black (`ever_non_grey == false`), mirroring full Dominion
        // where Frame 1 allocates SingleChannel legs and `single_channel_stand_in` remains `None`!
        // Subsequent frames exercise single-channel red ramps, saturated red flashes, and
        // multi-band colour changes in BT.709 Y'CbCr420 8-bit.
        let frames: Vec<Frame> = (0..52_i64)
            .map(|pts| {
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    if pts <= 4 {
                        (16, 128, 128)
                    } else if pts < 26 {
                        // Gradual colour / red-chroma ramp across bands 0..16.
                        let step = u8::try_from((pts - 4) * 6).unwrap_or(120);
                        if row < 192 {
                            let y = 30_u8.saturating_add(step / 2).min(220);
                            let cb = if col < 192 {
                                128_u8.saturating_sub(step / 3)
                            } else {
                                120
                            };
                            let cr = 128_u8.saturating_add(step).min(240);
                            (y, cb, cr)
                        } else {
                            let y = 180_u8.saturating_sub(step / 2).max(24);
                            let cr = 140_u8.saturating_add(step / 2).min(240);
                            (y, 100, cr)
                        }
                    } else {
                        // Rapid alternating saturated red vs dark/white across bands to trigger
                        // SingleChannel + RedShare + Sampled red counts across batches.
                        let red_on = ((pts - 26) % 2) == 0;
                        if red_on {
                            if row < 128 {
                                (81, 90, 240)
                            } else {
                                (90, 96, 232)
                            }
                        } else if (pts % 4) == 1 {
                            (20, 128, 128)
                        } else {
                            (235, 128, 128)
                        }
                    }
                })
            })
            .collect();

        // 1. Structural proof: after black Frame 1, every SingleChannel stage has
        //    `single_channel_stand_in == None`, yet `All6StaticTables::build` pairs them in
        //    `sc_pairs` (ordered so `sc_lut_covers[p_a][p_b]` is true) and once colour arrives
        //    `plan_all6_batch` succeeds so `#1F` `detect_single_channel_pair_8_soa` actually fires!
        let mut probe =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("probe");
        probe.measure_part(MeasurementPass::FlashAndBounds);
        probe.enable_async_pattern_bounds(2);
        probe.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        for f in &frames[..=6] {
            probe.push(f).expect("push opening frame");
        }
        assert!(
            probe
                .red_detections
                .iter()
                .all(|r| r.single_channel_stand_in.is_none()),
            "black Frame 1 must leave single_channel_stand_in == None (full-Dominion scenario)"
        );
        let static_tables = probe.get_or_init_all6_static(&[]);
        assert!(
            !static_tables.sc_pairs.is_empty(),
            "All6StaticTables::sc_pairs must pair distinct-photometry SingleChannel stages"
        );
        for &(ri_a, ri_b) in &static_tables.sc_pairs {
            let p_a = probe.red_detections[ri_a].photometry;
            let p_b = probe.red_detections[ri_b].photometry;
            assert_ne!(p_a, p_b);
            assert!(
                static_tables.sc_lut_covers[p_a][p_b] || !static_tables.sc_lut_covers[p_b][p_a],
                "sc_pairs must prefer covering order"
            );
        }
        let sample_batch: Vec<(Arc<Frame>, Option<Timestamp>)> = frames[7..27]
            .iter()
            .enumerate()
            .map(|(i, f)| (Arc::new(f.clone()), frames.get(8 + i).map(Frame::timestamp)))
            .collect();
        assert!(
            probe.plan_all6_batch(&sample_batch).is_some(),
            "post-black batch must plan on All-6 so sc_pairs fires"
        );

        // 2. Bit-exact differential verification: ParallelAnalyzer (Batch All-6 firing #1F
        //    `detect_single_channel_pair_8_soa` via `sc_pairs`) vs single-frame Analyzer.
        let (expected, actual) = run_direct_and_parallel(format, &frames);
        assert_eq!(
            actual, expected,
            "P5 sc_pairs fused SingleChannel scan must match direct single-frame analysis bit-for-bit"
        );
    }

    /// 24 frames of tiles that flash by different amounts, in luminance or red. Some skip a change.
    fn tiles_that_flash_differently(width: usize, height: usize) -> (FrameFormat, Vec<Frame>) {
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        let frames = (0..24_i64)
            .map(|pts| {
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    let tile = (row / 24) * 31 + (col / 40) * 5;
                    let bright = pts % 2 == 0;
                    match (pts, tile % 7) {
                        // Weak changes that turn strong late in the batch, after the tile is
                        // over the limit, so that an earlier frame needs the older tier.
                        (_, 6) if bright => (if pts < 18 { 114 } else { 235 }, 128, 128),
                        (_, 6) => (18, 128, 128),
                        (0, _) => (16, 128, 128),
                        (1, _) => (220, 120, 140),
                        (2, _) => (20, 128, 128),
                        (_, 0) if pts % 5 == 0 => (60, 128, 128),
                        // Too dark a red for a change under Ofcom, but not under ITU-R, so
                        // the red counter of the one parts from that of the other there.
                        (_, 1) if bright && pts < 8 && tile % 14 == 1 => (24, 122, 140),
                        (_, 1) if bright => (82, 90, 240),
                        (_, 2) if bright => (90, 128, 128),
                        (_, 3) if bright && col % 3 == 0 => (170, 128, 128),
                        (_, 4) if pts > 12 => (128, 128, 128),
                        // Both states are bright, which only NHK/JBA counts.
                        (_, 5) => (if bright { 235 } else { 218 }, 128, 128),
                        _ if bright => (235, 128, 128),
                        _ => (18, 128, 128),
                    }
                })
            })
            .collect();
        (format, frames)
    }

    /// 24 frames of a diamond that flashes: each row is two columns wider than the next one away
    /// from the row in the `middle`.
    fn a_diamond_that_flashes(
        width: usize,
        height: usize,
        middle: usize,
    ) -> (FrameFormat, Vec<Frame>) {
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        let frames = (0..24_i64)
            .map(|pts| {
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    let away = row.abs_diff(middle) + col.abs_diff(width / 2);
                    match pts {
                        // Batches begin once the video has colour.
                        1 if row >= height - 2 && col < 2 => (60, 120, 140),
                        _ if away >= 126 => (60, 128, 128),
                        _ if pts % 2 == 0 => (18, 128, 128),
                        _ => (235, 128, 128),
                    }
                })
            })
            .collect();
        (format, frames)
    }

    /// The bounds of an earlier frame against the counters of the whole frame, with each block
    /// counted back by itself, from running counts, and from a mix of both. Then with a part of
    /// the frame that need not be read.
    #[test]
    fn bounds_of_earlier_frames_match_those_of_the_whole_frame() {
        let (width, height) = (384, 256);
        let tiles = tiles_that_flash_differently(width, height);
        assert!(
            bounds_of_earlier_frames_match(width, height, tiles),
            "no band has a twin that follows its parent only in part"
        );
        // Only the row in the middle reaches the outermost columns, so that leaving it out changes
        // the bounds. It is the first row of a band, then the last one.
        let first_of_a_band = 8 * BAND_ROWS;
        for middle in [first_of_a_band, first_of_a_band - 1] {
            let diamond = a_diamond_that_flashes(width, height, middle);
            bounds_of_earlier_frames_match(width, height, diamond);
        }
    }

    /// Whether a band had a twin that follows its parent only in part.
    #[expect(
        clippy::too_many_lines,
        reason = "one table of bounds and each way to read it"
    )]
    fn bounds_of_earlier_frames_match(
        width: usize,
        height: usize,
        (format, frames): (FrameFormat, Vec<Frame>),
    ) -> bool {
        let (mut analyzer, mut prep) = prepared_first_batch(format, &frames);
        let mut fs = prep.fused_snaps.take().expect("the clip is over a limit");
        let k = prep.plan.frames.len();
        let counts = &prep.plan.batch_counts;
        let parents: Vec<Option<usize>> = prep
            .plan
            .twin_parent_pos
            .iter()
            .map(|parent| parent.map(|ppos| counts[ppos]))
            .collect();

        fs.tasks.clear();
        fs.tasks_by_frame = vec![Vec::new(); k];
        fs.band_tier_undo.clear();
        fs.bounds_jobs.clear();
        for (f, of_frame) in prep.plan.frames.iter().enumerate() {
            for (bpos, &ci) in counts.iter().enumerate() {
                for place in [2, prep.plan.fail_place[bpos]] {
                    fs.bounds_jobs.push(BoundsSnapJob {
                        f,
                        bpos,
                        ci,
                        parent_ci: parents[bpos],
                        place,
                        target_frame: of_frame.number,
                        target_wf: of_frame.window_from,
                        is_near: false,
                        needed: BoundsNeeded::All,
                    });
                }
            }
        }

        let boxes = analyzer.boxes;
        let mut ci_to_p1: Vec<Option<usize>> = vec![None; analyzer.countings.len()];
        let mut p1_countings = Vec::new();
        for (ci, stage) in analyzer.countings.iter_mut().enumerate() {
            if counts.contains(&ci) {
                ci_to_p1[ci] = Some(p1_countings.len());
                p1_countings.push(stage);
            }
        }
        let stage_of = |ci: usize| &*p1_countings[ci_to_p1[ci].expect("a counter of the batch")];
        let blocks_of = |band: usize| {
            u32::try_from(BAND_ROWS.min(height - band * BAND_ROWS) * width / 64)
                .expect("few blocks")
        };
        let in_part = counts.iter().zip(&parents).any(|(&ci, parent)| {
            parent.is_some()
                && stage_of(ci)
                    .twin_detached
                    .iter()
                    .enumerate()
                    .any(|(band, blocks)| {
                        let detached: u32 = blocks.iter().map(|word| word.count_ones()).sum();
                        detached > 0 && detached < blocks_of(band)
                    })
        });
        let expected: Vec<Option<Bounds>> = fs
            .bounds_jobs
            .iter()
            .map(|job| {
                let stage = stage_of(job.ci);
                let parent = job
                    .parent_ci
                    .map(|pi| (&stage_of(pi).counter, stage.twin_detached.as_slice()));
                stage
                    .counter
                    .bounds_at_frame(parent, job.place, job.target_frame, job.target_wf)
            })
            .collect();
        assert!(
            expected.iter().any(Option::is_none),
            "every area has pixels"
        );
        assert!(
            expected
                .iter()
                .flatten()
                .any(|bounds| bounds.left % 64 != 0),
            "every area starts at the edge of a block"
        );

        let num_bands = height.div_ceil(BAND_ROWS);
        let of_parents: Vec<bool> = (0..ci_to_p1.len())
            .map(|ci| parents.contains(&Some(ci)))
            .collect();
        let read = |fs: &All6FusedSnapsPlan, walkers: &[bool]| {
            let mut plan = prepare_fused_snaps_band_plan(
                All6FusedSnapsContext {
                    fs,
                    k_prev: k,
                    ci_to_p1: &ci_to_p1,
                    tier_metas_prev: &prep.tier_metas,
                    wcag_packed_ref: &prep.wcag_packed_all_frames,
                    reduced_ref: &prep.reduced_frames,
                },
                &fs.bounds_jobs,
                &p1_countings,
                num_bands,
            );
            plan.ci_use_walker.copy_from_slice(walkers);
            let band_outs = (0..num_bands)
                .map(|band| {
                    let first_row = band * BAND_ROWS;
                    let countings = p1_countings
                        .iter()
                        .map(|stage| CountingOnBand::of_stage(stage, band))
                        .collect();
                    run_fused_snaps_on_band(
                        band,
                        first_row,
                        BAND_ROWS.min(height - first_row),
                        width,
                        boxes,
                        &plan,
                        countings,
                        &mut [],
                    )
                })
                .collect();
            fold_fused_band_outs(band_outs, 0, fs.bounds_jobs.len(), 0, 0).1
        };
        let all = vec![true; ci_to_p1.len()];
        let none = vec![false; ci_to_p1.len()];
        let of_others: Vec<bool> = of_parents.iter().map(|&parent| !parent).collect();
        for walkers in [&none, &all, &of_parents, &of_others] {
            assert_eq!(
                read(&fs, walkers),
                expected,
                "running counts for {walkers:?}"
            );
        }

        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut below = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            u32::try_from(state % limit as u64).expect("a small number")
        };
        let mut left_out = 0;
        for round in 0..40 {
            for job in &mut fs.bounds_jobs {
                let (left, top) = (below(width), below(height));
                job.needed = BoundsNeeded::Outside(Bounds {
                    left: if round % 4 == 0 { 0 } else { left },
                    top: if round % 5 == 0 { 0 } else { top },
                    right: if round % 3 == 0 {
                        u32::try_from(width).expect("a small width")
                    } else {
                        left + 1 + below(width - left as usize)
                    },
                    bottom: top + 1 + below(height - top as usize),
                });
            }
            let got = read(&fs, if round % 2 == 0 { &none } else { &all });
            for ((job, got), expected) in fs.bounds_jobs.iter().zip(got).zip(&expected) {
                let BoundsNeeded::Outside(known) = job.needed else {
                    unreachable!("each job has known bounds");
                };
                let Some(expected) = expected else {
                    continue;
                };
                let got = got.expect("the area has pixels");
                assert_eq!(got.union(known), expected.union(known), "{known:?}");
                left_out += usize::from(got != *expected);
            }
        }
        assert!(left_out > 0, "every area was read in full");
        in_part
    }

    /// Readings of the same pixels in one frame become one that covers what each of them needs, in
    /// either order. Those of other pixels or of an earlier frame stay apart.
    #[test]
    fn readings_of_the_same_pixels_share_what_they_need() {
        let job = |f, ci, parent_ci, place, needed| BoundsSnapJob {
            f,
            bpos: 0,
            ci,
            parent_ci,
            place,
            target_frame: 0,
            target_wf: 0,
            is_near: true,
            needed,
        };
        let known = |left, right| {
            BoundsNeeded::Outside(Bounds {
                left,
                top: 0,
                right,
                bottom: 8,
            })
        };
        let cases = [
            (known(0, 40), known(30, 60), known(30, 40)),
            (known(0, 40), known(10, 20), known(10, 20)),
            (known(0, 40), known(50, 60), BoundsNeeded::All),
            (known(0, 40), BoundsNeeded::All, BoundsNeeded::All),
        ];
        for (one, two, both) in cases {
            for (first, second) in [(one, two), (two, one)] {
                let mut jobs = vec![job(0, 1, None, 3, known(5, 6))];
                assert_eq!(
                    add_bounds_job(&mut jobs, 1, job(1, 1, None, 3, first)),
                    None
                );
                assert_eq!(
                    add_bounds_job(&mut jobs, 1, job(1, 2, None, 3, first)),
                    None
                );
                assert_eq!(
                    add_bounds_job(&mut jobs, 1, job(1, 1, Some(2), 3, first)),
                    None
                );
                assert_eq!(
                    add_bounds_job(&mut jobs, 1, job(1, 1, None, 6, first)),
                    None
                );
                assert_eq!(
                    add_bounds_job(&mut jobs, 1, job(1, 1, None, 3, second)),
                    Some(1)
                );
                let needed: Vec<BoundsNeeded> = jobs.iter().map(|job| job.needed).collect();
                assert_eq!(needed, [known(5, 6), both, first, first, first]);
            }
        }
    }

    /// The result of single frames, which batches must give too. Some of the batches must ask
    /// for only a part of a rectangle near a limit.
    fn same_with_bounds_asked_for_in_part(
        format: FrameFormat,
        frames: &[Frame],
    ) -> super::super::Analysis {
        let mut direct =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("direct analyzer");
        for frame in frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");
        let mut batches = in_all6_batches(format, frames);
        let primary = batches.primary_mut();
        assert!(primary.max_committed_all6_batch > 1);
        assert!(primary.bounds_asked_for_in_part > 0);
        for (first, last) in batches.replay_stretches(None) {
            for position in first..=last {
                let index = usize::try_from(position).expect("small position");
                batches.replay(position, &frames[index]);
            }
        }
        let got = batches
            .finish(None)
            .expect("batches finish")
            .expect("batches resolved");
        assert_eq!(got, expected);
        expected
    }

    /// Two spans of flashing near the limit, the second of them red, with a still picture between
    /// them. A small patch moves on every one and a half seconds and widens the bounds of each
    /// warning after it opened.
    #[test]
    fn a_warning_has_the_same_bounds_in_batches() {
        const INSIDE: (usize, usize) = (30, 30);
        const PATCHES: [(usize, usize); 16] = [
            INSIDE,
            (30, 16),
            (6, 30),
            (20, 100),
            (30, 6),
            (0, 60),
            INSIDE,
            INSIDE,
            INSIDE,
            (30, 16),
            INSIDE,
            (6, 30),
            (20, 80),
            (30, 6),
            (0, 60),
            (20, 122),
        ];
        let format = test_format(128, 64);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        let frames: Vec<Frame> = (0..570_i64)
            .map(|pts| {
                let (top, left) = PATCHES[usize::try_from(pts / 36).expect("a small number")];
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    let flashes = (8..56).contains(&row) && (20..70).contains(&col)
                        || (top..top + 4).contains(&row) && (left..left + 4).contains(&col);
                    match pts {
                        // Batches begin once the video has colour.
                        _ if row >= 62 && col < 4 => (100, 90, 150),
                        _ if !flashes => (60, 128, 128),
                        200..320 => (30, 128, 128),
                        _ if pts / 6 % 2 == 0 => (30, 128, 128),
                        0..200 => (200, 128, 128),
                        _ => (82, 90, 240),
                    }
                })
            })
            .collect();
        let expected = same_with_bounds_asked_for_in_part(format, &frames);
        let widest_of_two = expected.results.iter().any(|of| {
            let edges: Vec<[u32; 3]> = of
                .warnings
                .iter()
                .filter(|warning| warning.kind == WarningKind::ExtendedFlashing)
                .map(|warning| {
                    [
                        warning.bounds.left,
                        warning.bounds.top,
                        warning.bounds.right,
                    ]
                })
                .collect();
            edges.contains(&[6, 0, 104]) && edges.contains(&[6, 0, 126])
        });
        assert!(widest_of_two, "{:?}", expected.results[0].warnings);
    }

    /// A wide strip flashes at first in colours that only one of ITU-R and Ofcom counts as a red
    /// flash, so that the warning of that one has wider bounds. One red that both count then gives
    /// the strip the same last changes for both, and later both read the same pixels, which spread
    /// a little.
    #[test]
    fn two_warnings_with_other_bounds_share_a_reading() {
        let (itu_r, ofcom) = (RuleSetId::ItuRBt1702, RuleSetId::OfcomAnnex1);
        let cases = [
            // Too dark a red for a change under Ofcom.
            ([(24, 122, 140), (18, 128, 128)], itu_r, ofcom),
            // The dark colour is a saturated red under ITU-R, so only Ofcom counts a change to red.
            ([(50, 110, 190), (16, 128, 129)], ofcom, itu_r),
        ];
        for ([bright_strip, dark_strip], wide, narrow) in cases {
            let format = test_format(128, 64);
            let time_base = TimeBase::new(1, 24).expect("24fps");
            let frames: Vec<Frame> = (0..330_i64)
                .map(|pts| {
                    make_ycbcr_frame(format, pts, time_base, |row, col| {
                        let bright = pts / 6 % 2 == 0;
                        let large = (8..56).contains(&row) && (20..70).contains(&col);
                        let strip = row < 8 && col < 100 && pts < 120;
                        let small = row < 4 && (90..94).contains(&col) && pts >= 210;
                        let once = row < 8 && col < 100 && (132..138).contains(&pts);
                        match bright {
                            _ if once => (82, 90, 240),
                            true if large || small => (82, 90, 240),
                            true if strip => bright_strip,
                            false if strip => dark_strip,
                            _ => (18, 128, 128),
                        }
                    })
                })
                .collect();
            let expected = same_with_bounds_asked_for_in_part(format, &frames);
            let right_edges = |id: RuleSetId| -> Vec<u32> {
                let result = expected.result(id).expect("a result");
                let extended = result
                    .warnings
                    .iter()
                    .filter(|warning| warning.kind == WarningKind::ExtendedFlashing);
                extended.map(|warning| warning.bounds.right).collect()
            };
            let [of_wide, of_narrow] = [wide, narrow].map(right_edges);
            assert!(of_wide.contains(&100), "{wide:?}: {of_wide:?}");
            assert!(
                of_narrow.contains(&94) && !of_narrow.contains(&100),
                "{narrow:?}: {of_narrow:?}"
            );
        }
    }

    #[test]
    fn words_that_no_tile_writes_are_cleared() {
        const WORDS: usize = 8 * 3;
        let used = || vec![!0_u64; WORDS];
        for tiles in 0..1_u32 << 8 {
            let mut pool = vec![used(), vec![!0; 5]];
            assert_eq!(
                take_used_u64(&mut pool, WORDS),
                [0; WORDS],
                "another length"
            );
            let (mut rise, mut fall) = (take_used_u64(&mut pool, WORDS), used());
            assert_eq!(rise, used(), "an earlier frame's words");
            let mut expected = [0; WORDS];
            let mut written = WrittenWords::default();
            for tile in (0..8).filter(|tile| tiles >> tile & 1 != 0) {
                let words = tile * 3..(tile + 1) * 3;
                // Some tiles read what the tiles before them have written.
                if tile % 3 == 2 {
                    written.clear_until([&mut rise, &mut fall], words.start);
                    assert_eq!(rise[..words.start], expected[..words.start]);
                }
                for bits in written.words_of([&mut rise, &mut fall], words.clone()) {
                    bits.fill(1 << tile);
                }
                expected[words].fill(1 << tile);
            }
            written.clear_until([&mut rise, &mut fall], WORDS);
            assert_eq!([rise, fall], [expected, expected], "tiles {tiles:b}");
        }
    }

    /// Every snapshot of an earlier frame against a fresh reading of the counters at that frame:
    /// without running counts, without the snapshots of other tasks, and with a twin read
    /// through its own blocks. The unaligned width keeps its runs and tiers per pixel.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one table of tasks and one reading of each, on two widths"
    )]
    fn snapshots_of_earlier_frames_match_a_fresh_reading() {
        // A batch keeps running counts only for a counter that more than one frame reads.
        for (width, one_frame) in [(384_usize, false), (384, true), (400, false), (400, true)] {
            let height = 256_usize;
            let (format, frames) = tiles_that_flash_differently(width, height);
            let (mut analyzer, mut prep) = prepared_first_batch(format, &frames);
            let mut fs = prep.fused_snaps.take().expect("the clip is over a limit");
            let k = prep.plan.frames.len();
            let has_transitions = |di: usize| {
                if di == fs.wcag_di {
                    prep.wcag_packed_all_frames
                        .iter()
                        .flatten()
                        .any(Option::is_some)
                } else {
                    prep.reduced_frames
                        .iter()
                        .flat_map(|frame| &frame.packed_last_lum_all[di])
                        .any(Option::is_some)
                }
            };
            let balance_of: Vec<usize> = (0..7).filter(|&di| has_transitions(di)).collect();
            assert!(balance_of.len() > 1, "width {width}: {balance_of:?}");

            fs.tasks.clear();
            fs.tasks_by_frame = vec![Vec::new(); k];
            for (f, of_frame) in prep.plan.frames.iter().enumerate() {
                if one_frame && f != k / 2 {
                    continue;
                }
                let mut tasks = Vec::new();
                for (bpos, &ci) in prep.plan.batch_counts.iter().enumerate() {
                    let counter = &analyzer.countings[ci].counter;
                    let ring = (0..=16)
                        .take_while(|&place| counter.hist_total_at(place).is_some())
                        .count();
                    let tier = prep
                        .tier_metas
                        .iter()
                        .position(|meta| meta.batch_count_pos == bpos)
                        .map(|ft_idx| (ft_idx, prep.tier_metas[ft_idx].fast_place, f % 2 == 0));
                    let edges = prep.plan.edge_frames[bpos];
                    for place in [2, prep.plan.fail_place[bpos]] {
                        let first = Some(balance_of[bpos % balance_of.len()]);
                        let second = Some(balance_of[(bpos + 1) % balance_of.len()]);
                        for (balance_only, balance_di, ef, tier) in [
                            (false, first, edges, tier),
                            (false, first, None, None),
                            (false, None, None, None),
                            (true, first, None, None),
                            (true, second, None, None),
                            (true, second, None, None),
                        ] {
                            tasks.push(FusedSnapTask {
                                f,
                                bpos,
                                ci,
                                parent_ci: prep.plan.twin_parent_pos[bpos]
                                    .map(|ppos| prep.plan.batch_counts[ppos]),
                                ring,
                                place,
                                ef,
                                tier,
                                balance_di,
                                balance_only,
                                target_frame: of_frame.number,
                                target_wf: of_frame.window_from,
                            });
                        }
                    }
                }
                // What a task can reuse depends on what came before it.
                if f % 2 == 1 {
                    tasks.reverse();
                }
                for task in tasks {
                    fs.tasks_by_frame[f].push(fs.tasks.len());
                    fs.tasks.push(task);
                }
            }

            let boxes = analyzer.boxes;
            let total_box_rows = height.div_ceil(boxes.side());
            let band_pixels = width * BAND_ROWS;
            let num_bands = height.div_ceil(BAND_ROWS);
            let slots_now = |analyzer: &Analyzer| -> Vec<Vec<crate::flash::tier::StrengthSlot>> {
                prep.tier_metas
                    .iter()
                    .map(|meta| {
                        let tier = analyzer.rules[meta.rule_idx].tier.as_ref().expect("tier");
                        tier.strengths.strong.clone()
                    })
                    .collect()
            };
            let slots_before = slots_now(&analyzer);
            let mut slots_of = slots_before.clone();
            let mut expected: Vec<Option<BatchOverSnap>> = vec![None; fs.tasks.len()];
            for f in (0..k).rev() {
                for of_band in fs.band_tier_undo.iter().filter(|_| f + 1 < k) {
                    for (ft_idx, log) in &of_band[f + 1] {
                        for &(px, before, _) in log.iter().rev() {
                            if let Some(slot) = slots_of[usize::from(*ft_idx)].get_mut(px as usize)
                            {
                                slot.0 = before;
                            }
                        }
                    }
                }
                for &t_idx in &fs.tasks_by_frame[f] {
                    let task = &fs.tasks[t_idx];
                    let stage = &analyzer.countings[task.ci];
                    let parent = task.parent_ci.map(|pi| {
                        (
                            &analyzer.countings[pi].counter,
                            stage.twin_detached.as_slice(),
                        )
                    });
                    for band in 0..num_bands {
                        let packed = task.balance_di.and_then(|di| {
                            let of_bands = if di == fs.wcag_di {
                                &prep.wcag_packed_all_frames[f]
                            } else {
                                &prep.reduced_frames[f].packed_last_lum_all[di]
                            };
                            of_bands.get(band)?.as_ref()
                        });
                        let tier = task.tier.map(|(ft_idx, fast_place, need_since)| {
                            let meta = &prep.tier_metas[ft_idx];
                            let of_rule = analyzer.rules[meta.rule_idx].tier.as_ref();
                            let strengths = &of_rule.expect("tier").strengths;
                            let strong = if strengths.is_bs_active() {
                                TierStrongRef::BitSliced(&strengths.bs_bands[band])
                            } else {
                                let slots = slots_of[ft_idx].chunks(band_pixels).nth(band);
                                TierStrongRef::Dense(slots.expect("slots of the band"))
                            };
                            (fast_place, strong, need_since)
                        });
                        let balance =
                            packed.map(|(rise, fall)| (boxes, rise.as_slice(), fall.as_slice()));
                        let snap = if let Some(bs) = stage.counter.bs_band(band) {
                            let first_row = band * BAND_ROWS;
                            bs.over_snapshot_at_frame_band(
                                parent.and_then(|(of_parent, detached)| {
                                    Some((of_parent.bs_band(band)?, detached[band].as_slice()))
                                }),
                                None,
                                None,
                                task.ring,
                                width,
                                first_row,
                                BAND_ROWS.min(height - first_row),
                                task.place,
                                task.ef,
                                tier,
                                balance,
                                task.target_frame,
                                task.target_wf,
                            )
                        } else {
                            stage.counter.over_snapshot_at_frame_band(
                                parent,
                                band,
                                task.ring,
                                task.place,
                                task.ef,
                                tier,
                                balance,
                                task.target_frame,
                                task.target_wf,
                            )
                        };
                        if let Some(snap) = snap {
                            merge_over_snap_prealloc(
                                &mut expected[t_idx],
                                snap,
                                boxes.columns(),
                                total_box_rows,
                            );
                        }
                    }
                }
            }

            let mut ci_to_p1: Vec<Option<usize>> = vec![None; analyzer.countings.len()];
            let mut p1_countings = Vec::new();
            for (ci, stage) in analyzer.countings.iter_mut().enumerate() {
                if prep.plan.batch_counts.contains(&ci) {
                    ci_to_p1[ci] = Some(p1_countings.len());
                    p1_countings.push(stage);
                }
            }
            let (got, _) = run_all6_fused_snaps(
                &analyzer.bands,
                analyzer.frame,
                boxes,
                &p1_countings,
                &mut analyzer.rules,
                All6FusedSnapsContext {
                    fs: &fs,
                    k_prev: k,
                    ci_to_p1: &ci_to_p1,
                    tier_metas_prev: &prep.tier_metas,
                    wcag_packed_ref: &prep.wcag_packed_all_frames,
                    reduced_ref: &prep.reduced_frames,
                },
            );

            let box_counts = |snap: Option<&BatchOverSnap>| {
                snap.map(|snap| (snap.first_box_row, snap.box_counts.clone()))
                    .filter(|(_, counts)| counts.iter().flatten().any(|&count| count > 0))
            };
            let mut with_boxes = 0;
            let mut of_detached_twins = 0;
            for (idx, task) in fs.tasks.iter().enumerate() {
                let (got, expected) = (got[idx].as_ref(), expected[idx].as_ref());
                let of = format!(
                    "width {width}: frame {} counter {} place {} balance {:?} only {}",
                    task.f, task.bpos, task.place, task.balance_di, task.balance_only
                );
                assert_eq!(box_counts(got), box_counts(expected), "{of}");
                with_boxes += usize::from(box_counts(got).is_some());
                of_detached_twins += usize::from(
                    got.is_some()
                        && task.parent_ci.is_some()
                        && p1_countings[ci_to_p1[task.ci].unwrap()]
                            .twin_detached
                            .iter()
                            .flatten()
                            .any(|&blocks| blocks != 0),
                );
                if task.balance_only {
                    continue;
                }
                assert_eq!(
                    got.map(|snap| snap.area),
                    expected.map(|snap| snap.area),
                    "{of}"
                );
                assert_tier_snap_eq(
                    got.and_then(|snap| snap.tier.as_ref()),
                    expected.and_then(|snap| snap.tier.as_ref()),
                    idx,
                );
            }
            assert!(
                slots_now(&analyzer) == slots_before,
                "width {width}: the tiers changed"
            );
            assert!(
                with_boxes > 0,
                "width {width}: no snapshot has a transition"
            );
            assert!(of_detached_twins > 0, "width {width}: every twin follows");
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "direct fused-vs-standalone snapshot comparison plus end-to-end bit-exact differential check"
    )]
    fn p2_fused_snaps_in_p1_matches_standalone_and_direct_bit_exact() {
        let width = 384_usize;
        let height = 256_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");

        // Build a 48-frame 24fps clip with intense full-frame + half-frame luminance & red
        // flashing so Batch 1 triggers active `fused_snaps` (including `!balance_only` with NHK
        // tier & `ef`, `balance_only`, and bounds queries) right before Batch 2's `p1`!
        let frames: Vec<Frame> = (0..48_i64)
            .map(|pts| {
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    let bright = (pts % 2) == 0;
                    if pts == 0 {
                        (16, 128, 128)
                    } else if pts == 1 {
                        // Bright non-grey opening frame so stand-ins detach cleanly before Batch 1.
                        (220, 120, 140)
                    } else if pts == 2 {
                        (20, 128, 128)
                    } else if pts < 24 {
                        // Full-frame high-contrast flash alternating with deep red flash on right half.
                        if bright {
                            if col >= 192 && row < 192 {
                                (82, 90, 240)
                            } else {
                                (235, 128, 128)
                            }
                        } else {
                            (18, 128, 128)
                        }
                    } else if bright {
                        // Partial-band + offset-column flash to exercise interior bounds & box counts.
                        if (24..232).contains(&row) && (36..348).contains(&col) {
                            (230, 128, 128)
                        } else {
                            (24, 128, 128)
                        }
                    } else {
                        (20, 128, 128)
                    }
                })
            })
            .collect();

        // 1. Direct seam differential test: compare standalone `run_all6_fused_snaps` against
        //    band-fused execution inside `run_all6_p1_parts` on the EXACT same pre-batch-2 state!
        let (mut analyzer, mut prep1) = prepared_first_batch(format, &frames);
        let batch2 = whole_batch(&frames[23..43], Some(frames[43].timestamp()));

        let mut fs = prep1
            .fused_snaps
            .take()
            .expect("intense flashing batch 1 must produce fused_snaps");
        assert!(
            !fs.tasks.is_empty(),
            "batch 1 must have active fused_snaps tasks"
        );
        // Also inject explicit `BoundsSnapJob`s (covering both root and twin counters across
        // multiple frames) so both `tasks` AND `bounds_jobs` are tested head-to-head!
        let k1 = prep1.plan.frames.len();
        for &f_idx in &[0_usize, k1 / 2, k1 - 1] {
            let fp = &prep1.plan.frames[f_idx];
            for (bpos, &ci) in prep1.plan.batch_counts.iter().enumerate() {
                let parent_ci =
                    prep1.plan.twin_parent_pos[bpos].map(|ppos| prep1.plan.batch_counts[ppos]);
                fs.bounds_jobs.push(BoundsSnapJob {
                    f: f_idx,
                    bpos,
                    ci,
                    parent_ci,
                    place: 5,
                    target_frame: fp.number,
                    target_wf: fp.window_from,
                    is_near: false,
                    needed: BoundsNeeded::All,
                });
            }
        }

        let plan2 = analyzer
            .plan_all6_batch_at(
                &batch2,
                &prep1.clock_after,
                prep1.frames_after,
                prep1.offered_end_after,
            )
            .expect("batch 2 must plan on All-6");
        let static_tables = analyzer.get_or_init_all6_static(&plan2.share_pairs);
        let counting_for_next = analyzer.countings_for();
        let mut ci_to_batch_next: Vec<Option<usize>> = vec![None; analyzer.countings.len()];
        for (bpos, &ci) in plan2.batch_counts.iter().enumerate() {
            ci_to_batch_next[ci] = Some(bpos);
        }
        let mut p1_countings: Vec<&mut super::super::counting::CountingStage> =
            Vec::with_capacity(plan2.batch_counts.len());
        let mut ci_to_p1: Vec<Option<usize>> = vec![None; analyzer.countings.len()];
        for (ci, st) in analyzer.countings.iter_mut().enumerate() {
            if ci_to_batch_next[ci].is_some() {
                ci_to_p1[ci] = Some(p1_countings.len());
                p1_countings.push(st);
            }
        }
        let bands = Arc::clone(&analyzer.bands);

        let fused_ctx = All6FusedSnapsContext {
            fs: &fs,
            k_prev: k1,
            ci_to_p1: &ci_to_p1,
            tier_metas_prev: &prep1.tier_metas,
            wcag_packed_ref: &prep1.wcag_packed_all_frames,
            reduced_ref: &prep1.reduced_frames,
        };
        // Standalone reference (read-only on counters, restores any dense tier undo slots):
        let (standalone_tasks, standalone_bounds) = run_all6_fused_snaps(
            &bands,
            analyzer.frame,
            analyzer.boxes,
            &p1_countings,
            &mut analyzer.rules,
            fused_ctx,
        );
        assert!(
            can_fuse_snaps_into_p1(
                &fused_ctx,
                &p1_countings,
                &analyzer.rules,
                &counting_for_next,
                &ci_to_batch_next,
                &plan2,
                width,
            ),
            "64-aligned All-6 batch 2 must take the band-fused P2 path, not fallback"
        );

        let prev_num_next = u32::try_from(prep1.frames_after).expect("frame count fits u32");
        let (_raw2, fused_res) = run_all6_p1_parts(
            &bands,
            analyzer.frame,
            analyzer.boxes,
            &static_tables,
            &mut analyzer.code_values,
            &mut analyzer.photometries,
            &mut analyzer.detections,
            &mut analyzer.red_detections,
            &mut analyzer.tier_red,
            &mut p1_countings,
            &mut analyzer.rules,
            &mut analyzer.packed_u64_pool,
            None,
            [false; 2],
            &counting_for_next,
            &ci_to_batch_next,
            prev_num_next,
            None,
            Some((
                &prep1.pre_prev_band_red_after,
                &prep1.pre_older_band_red_after,
            )),
            Some(fused_ctx),
            &batch2,
            plan2,
        );
        let (fused_tasks, fused_bounds) = fused_res.expect("fused_snaps output present");

        assert_eq!(fused_tasks.len(), standalone_tasks.len());
        for (idx, (got, exp)) in fused_tasks.iter().zip(standalone_tasks.iter()).enumerate() {
            match (got, exp) {
                (None, None) => {}
                (Some(g), Some(e)) => {
                    assert_eq!(g.area, e.area, "task {idx} area mismatch");
                    assert_eq!(
                        g.first_box_row, e.first_box_row,
                        "task {idx} first_box_row mismatch"
                    );
                    assert_eq!(g.box_counts, e.box_counts, "task {idx} box_counts mismatch");
                    assert_tier_snap_eq(g.tier.as_ref(), e.tier.as_ref(), idx);
                }
                _ => panic!("task {idx} Some/None mismatch: got={got:?}, exp={exp:?}"),
            }
        }
        assert_eq!(
            fused_bounds, standalone_bounds,
            "fused per-band bounds_jobs must match Counter::bounds_at_frame bit-for-bit"
        );
        assert!(
            fused_bounds.iter().any(Option::is_some),
            "injected bounds_jobs must have non-empty active bounds"
        );

        // 2. Full end-to-end differential verification: overlapped ParallelAnalyzer vs direct Analyzer.
        let (expected, actual) = run_direct_and_parallel(format, &frames);
        assert_eq!(
            actual, expected,
            "P2 band-fused fused_snaps + p1 pipeline must match direct analysis bit-for-bit"
        );

        // 3. Regression test (S1): 25 fps (40 ms) All-6 batch leaving bit-sliced counters + twins
        //    active, followed by a 20 ms timestamp step while the counting window still fits <= 26
        //    frames and a new luminance/red transition. Must fall back to single-frame fused
        //    counting without panicking and match direct single-frame `Analyzer` bit-for-bit.
        let tb_ms = TimeBase::new(1, 1000).expect("ms timebase");
        let mut pts_ms = Vec::new();
        let mut t = 0_i64;
        for _ in 0..22 {
            pts_ms.push(t);
            t += 40;
        }
        // Switch to 20 ms cadence (triggers single-frame fallback while window <= 26 frames).
        t -= 20;
        for _ in 0..6 {
            pts_ms.push(t);
            t += 20;
        }
        let vfr_frames: Vec<Frame> = pts_ms
            .iter()
            .enumerate()
            .map(|(i, &pts)| {
                make_ycbcr_frame(format, pts, tb_ms, |row, col| {
                    if i == 0 {
                        (16, 128, 128)
                    } else if i == 1 {
                        (220, 120, 140)
                    } else if i % 2 == 1 {
                        if col >= 192 && row < 192 {
                            (82, 90, 240)
                        } else {
                            (235, 128, 128)
                        }
                    } else {
                        (18, 128, 128)
                    }
                })
            })
            .collect();

        // Confirm directly that the 40 ms batch runs All-6 (activating bit-sliced + twins) and
        // the subsequent 20 ms step falls back to `offer()` cleanly.
        let mut probe =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("probe");
        probe.bands = Arc::new(Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap());
        probe.measure_part(MeasurementPass::FlashAndBounds);
        probe.enable_async_pattern_bounds(2);
        probe.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        for (i, f) in vfr_frames[..3].iter().enumerate() {
            probe
                .offer(f, Some(vfr_frames[i + 1].timestamp()))
                .expect("warmup");
        }
        let vfr_batch = whole_batch(&vfr_frames[3..22], Some(vfr_frames[22].timestamp()));
        let vfr_plan = probe
            .plan_all6_batch(&vfr_batch)
            .expect("25fps 40ms segment must plan on All-6");
        probe.run_all6_batch(&vfr_batch, vfr_plan, 0, &mut |_, _| {});
        assert!(
            probe.countings.iter().any(|s| s.counter.is_bitsliced()),
            "All-6 batch must leave bit-sliced counters active"
        );
        assert!(
            probe.countings.iter().any(|s| s.twin_parent.is_some()),
            "All-6 batch must leave twin counters active"
        );
        for (i, f) in vfr_frames[22..].iter().enumerate() {
            let next = vfr_frames.get(22 + i + 1).map(Frame::timestamp);
            probe.offer(f, next).expect("single-frame fallback offer");
        }

        let (vfr_expected, vfr_actual) = run_direct_and_parallel(format, &vfr_frames);
        assert_eq!(
            vfr_actual, vfr_expected,
            "S1 single-frame fallback after bit-sliced All-6 batch must match direct analysis bit-for-bit"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "populates all All6BandFrameOut fields to prove parallel reduce bit-exactness and block pool reuse"
    )]
    fn p4_parallel_reduce_and_block_range_pool_bit_exact() {
        // 1. Differential test: single-threaded vs 4-thread parallel `reduce_band_results_direct`
        //    across 16 bands × 20 frames with all fields populated.
        let num_bands = 16_usize;
        let k = 20_usize;
        let cutoff_lens = [2_usize, 3_usize];
        let num_reds = 4_usize;
        let num_batch_counts = 6_usize;
        let num_scenes = 2_usize;
        let box_cols = 4_usize;
        let total_box_rows = 4_usize;
        let wcag_di = 0_usize;
        let trace_di = 2_usize;

        let build_band_results = || -> Vec<All6BandOut> {
            (0..num_bands)
                .map(|b| {
                    let b_u32 = u32::try_from(b).expect("b fits u32");
                    let frames: Vec<_> = (0..k)
                        .map(|f| {
                            let f_u32 = u32::try_from(f).expect("f fits u32");
                            let seed = b_u32 * 31 + f_u32 * 17;
                            let mut det_any = [false; 7];
                            let mut det_gradual = [false; 7];
                            let mut det_counts = [[0_usize; 2]; 7];
                            for di in 0..7 {
                                let di_u32 = u32::try_from(di).expect("di fits u32");
                                det_any[di] = (seed + di_u32).is_multiple_of(3);
                                det_gradual[di] = (seed + di_u32).is_multiple_of(5);
                                det_counts[di] =
                                    [((seed as usize + di) % 11), ((seed as usize + di * 3) % 7)];
                            }
                            let mut red_detected = [red::Detected::default(); 8];
                            let mut red_counts = [[0_usize; 2]; 8];
                            for ri in 0..num_reds {
                                let ri_u32 = u32::try_from(ri).expect("ri fits u32");
                                red_detected[ri] = red::Detected {
                                    any: (seed + ri_u32).is_multiple_of(2),
                                    against_black: (seed + ri_u32).is_multiple_of(7),
                                    pair: None,
                                };
                                red_counts[ri] = [(seed as usize + ri) % 5, (seed as usize) % 4];
                            }
                            let tier_undo = if (b + f).is_multiple_of(5) {
                                vec![(0_u8, vec![(seed, seed + 1, seed + 2)])]
                            } else {
                                Vec::new()
                            };
                            let mut count_recorded: [Option<Recorded>; 12] =
                                core::array::from_fn(|_| None);
                            for (bpos, slot) in
                                count_recorded.iter_mut().take(num_batch_counts).enumerate()
                            {
                                if (b + f + bpos).is_multiple_of(2) {
                                    let mut delta = [0_i32; 11];
                                    delta[0] = i32::try_from(seed % 9).expect("fits i32");
                                    delta[3] = i32::try_from((bpos + f) % 5).expect("fits i32");
                                    Recorded::accumulate_bs_delta(
                                        slot,
                                        7,
                                        f_u32 + 1,
                                        u64::from(seed % 3),
                                        (1_u16 << 0) | (1_u16 << 3),
                                        &delta,
                                    );
                                }
                            }
                            let bounds_b = Bounds {
                                left: (seed % 16),
                                top: b_u32 * 16,
                                right: 32 + (seed % 16),
                                bottom: b_u32 * 16 + 12,
                            };
                            let mut over_snaps = Vec::new();
                            if (b + f).is_multiple_of(3) {
                                over_snaps.push((
                                    1_u8,
                                    BatchOverSnap {
                                        area: FlashArea {
                                            pixels: u64::from(seed % 50) + 1,
                                            bounds: Some(bounds_b),
                                            under: [1, 2, 3, 4],
                                        },
                                        first_box_row: b / 4,
                                        box_counts: vec![[seed % 7, (seed + 1) % 5]; box_cols],
                                        tier: None,
                                    },
                                ));
                            }
                            std::sync::Mutex::new(All6BandFrameOut {
                                same_code: !seed.is_multiple_of(4),
                                block_changed: [
                                    u64::from(seed),
                                    u64::from(seed + 1),
                                    u64::from(seed + 2),
                                    u64::from(seed + 3),
                                ],
                                min_lum: [100 + seed % 50, 200 + seed % 40],
                                max_lum: [5000 + seed * 3, 6000 + seed * 2],
                                any_red: [seed.is_multiple_of(3), seed.is_multiple_of(5)],
                                deferred_red_popcount: [0; 2],
                                deferred_red_w0: [0; 2],
                                deferred_red_bits: [Vec::new(), Vec::new()],
                                same_lum: [seed.is_multiple_of(2), seed.is_multiple_of(4)],
                                cutoff_min: [
                                    [1000 + seed, 2000 + seed, u32::MAX, u32::MAX],
                                    [1100 + seed, 2100 + seed, 3100 + seed, u32::MAX],
                                ],
                                changed_bounds: [
                                    seed.is_multiple_of(2).then_some(bounds_b),
                                    seed.is_multiple_of(3).then_some(bounds_b),
                                ],
                                det_any,
                                det_gradual,
                                det_counts,
                                packed_wcag: seed
                                    .is_multiple_of(2)
                                    .then(|| (vec![u64::from(seed)], vec![u64::from(seed + 1)])),
                                gradual_wcag: seed
                                    .is_multiple_of(3)
                                    .then(|| vec![u64::from(seed + 2)]),
                                packed_trace: seed.is_multiple_of(4).then(|| {
                                    (vec![u64::from(seed + 3)], vec![u64::from(seed + 4)])
                                }),
                                written_wcag: WrittenWords::default(),
                                written_gradual: WrittenWords::default(),
                                written_trace: WrittenWords::default(),
                                packed_last_lum: if (b + f).is_multiple_of(4) {
                                    vec![(1_u8, (vec![u64::from(seed)], vec![u64::from(seed + 5)]))]
                                } else {
                                    Vec::new()
                                },
                                tier_undo,
                                red_detected,
                                red_overlap: [RedOverlap::None; 12],
                                red_counts,
                                sparse_red_cohorts: if (b + f).is_multiple_of(3) {
                                    vec![(
                                        0_u8,
                                        vec![SparseRedEvent {
                                            pixel: pixel_number(b * 128 + f),
                                            direction: if f.is_multiple_of(2) {
                                                Direction::Rising
                                            } else {
                                                Direction::Falling
                                            },
                                            origin_frame: f_u32 + 1,
                                            continuous_from: f_u32 + 2,
                                            part: CountedBy::Broken,
                                        }],
                                    )]
                                } else {
                                    Vec::new()
                                },
                                sparse_red_dirs: if (b + f).is_multiple_of(4) {
                                    vec![(1_u8, vec![(b * 128 + f, Direction::Rising)])]
                                } else {
                                    Vec::new()
                                },
                                count_recorded,
                                near_areas: if (b + f).is_multiple_of(2) {
                                    vec![(
                                        0_u8,
                                        FlashArea {
                                            pixels: u64::from(seed % 20) + 1,
                                            bounds: Some(bounds_b),
                                            under: [1, 1, 1, 1],
                                        },
                                    )]
                                } else {
                                    Vec::new()
                                },
                                over_snaps,
                                scene_counts: [
                                    (u64::from(seed % 10), u64::from(seed % 13)),
                                    (u64::from(seed % 7), u64::from(seed % 11)),
                                    (0, 0),
                                    (0, 0),
                                ],
                                strong_turns: if (b + f).is_multiple_of(3) {
                                    vec![StrongBlock {
                                        block: 1,
                                        rising: u64::from(seed),
                                        falling: !u64::from(seed),
                                    }]
                                } else {
                                    Vec::new()
                                },
                                strong_turn_pixels: u64::from(seed),
                                cells: [const { None }; 7],
                                red_cells: Vec::new(),
                                strong_cells: Vec::new(),
                                tier_red_cells: Vec::new(),
                                tall_differs_from_tcut: false,
                                joint_differs_from_trace: false,
                                sample_lum: [Vec::new(), Vec::new()],
                                started: Started::default(),
                            })
                        })
                        .collect();
                    let has_tier_undo = frames
                        .iter()
                        .any(|m| !m.lock().unwrap().tier_undo.is_empty());
                    All6BandOut {
                        sc_detached: core::array::from_fn(|i| (b + i).is_multiple_of(2)),
                        has_tier_undo,
                        frames,
                        fused_snap_out: None,
                    }
                })
                .collect()
        };

        let serial_bands = Bands::new(128);
        let par_bands = Bands::with_threads(128, NonZeroUsize::new(4).unwrap()).unwrap();
        let (s_sc, s_undo, s_red, s_recs) = reduce_band_results_direct(
            &serial_bands,
            &build_band_results(),
            k,
            128,
            num_bands * BAND_ROWS,
            num_bands,
            cutoff_lens,
            num_reds,
            num_batch_counts,
            num_scenes,
            box_cols,
            total_box_rows,
            [wcag_di, 1, trace_di, 3, 4],
            &[],
            None,
            [false, false],
        );
        let (p_sc, p_undo, p_red, p_recs) = reduce_band_results_direct(
            &par_bands,
            &build_band_results(),
            k,
            128,
            num_bands * BAND_ROWS,
            num_bands,
            cutoff_lens,
            num_reds,
            num_batch_counts,
            num_scenes,
            box_cols,
            total_box_rows,
            [wcag_di, 1, trace_di, 3, 4],
            &[],
            None,
            [false, false],
        );

        assert_eq!(p_sc, s_sc);
        assert_eq!(p_undo, s_undo);
        assert_eq!(p_recs.len(), s_recs.len());
        for (bpos, (pb, sb)) in p_recs.iter().zip(s_recs.iter()).enumerate() {
            assert_eq!(pb.len(), sb.len(), "bpos {bpos} len");
            for (f, (pf, sf)) in pb.iter().zip(sb.iter()).enumerate() {
                assert_eq!(pf.len(), sf.len(), "bpos {bpos} frame {f} len");
                for ((pbi, pr), (sbi, sr)) in pf.iter().zip(sf.iter()) {
                    assert_eq!(pbi, sbi);
                    assert_eq!(pr.bs_delta, sr.bs_delta);
                    for place in 0..7 {
                        assert_eq!(pr.newest_at(place), sr.newest_at(place));
                    }
                }
            }
        }
        assert_eq!(p_red.len(), s_red.len());
        for (f, (pr, sr)) in p_red.iter().zip(s_red.iter()).enumerate() {
            assert_eq!(pr.all_same_code, sr.all_same_code, "f={f} all_same_code");
            assert_eq!(pr.block_changed, sr.block_changed, "f={f} block_changed");
            assert_eq!(pr.min_lum, sr.min_lum, "f={f} min_lum");
            assert_eq!(pr.max_lum, sr.max_lum, "f={f} max_lum");
            assert_eq!(pr.any_red, sr.any_red, "f={f} any_red");
            assert_eq!(pr.same_lum, sr.same_lum, "f={f} same_lum");
            assert_eq!(pr.cutoff_min, sr.cutoff_min, "f={f} cutoff_min");
            assert_eq!(pr.band_max, sr.band_max, "f={f} band_max");
            assert_eq!(pr.band_red[0].to_vec(), sr.band_red[0].to_vec());
            assert_eq!(pr.band_red[1].to_vec(), sr.band_red[1].to_vec());
            assert_eq!(pr.photo_changed, sr.photo_changed, "f={f} photo_changed");
            assert_eq!(
                pr.det_total_counts, sr.det_total_counts,
                "f={f} det_total_counts"
            );
            assert_eq!(
                pr.packed_last_lum_all, sr.packed_last_lum_all,
                "f={f} packed_last_lum_all"
            );
            assert_eq!(
                pr.red_total_counts, sr.red_total_counts,
                "f={f} red_total_counts"
            );
            assert_eq!(pr.red_summary, sr.red_summary, "f={f} red_summary");
            assert_eq!(
                pr.sparse_reds_dirs, sr.sparse_reds_dirs,
                "f={f} sparse_reds_dirs"
            );
            assert_eq!(pr.near_totals, sr.near_totals, "f={f} near_totals");
            assert_eq!(pr.near_present, sr.near_present, "f={f} near_present");
            assert_eq!(pr.scene_totals, sr.scene_totals, "f={f} scene_totals");
            assert_eq!(pr.strong_turns, sr.strong_turns, "f={f} strong_turns");
            assert_eq!(
                pr.strong_turn_pixels, sr.strong_turn_pixels,
                "f={f} strong_turn_pixels"
            );
            assert_eq!(pr.wcag_packed, sr.wcag_packed, "f={f} wcag_packed");
            assert_eq!(pr.wcag_gradual, sr.wcag_gradual, "f={f} wcag_gradual");
            assert_eq!(pr.wcag_both_dirs, sr.wcag_both_dirs, "f={f} wcag_both_dirs");
            assert_eq!(pr.wcag_any, sr.wcag_any, "f={f} wcag_any");
            assert_eq!(pr.trace_packed, sr.trace_packed, "f={f} trace_packed");
            assert_eq!(pr.trace_counts, sr.trace_counts, "f={f} trace_counts");
            assert_eq!(pr.trace_any, sr.trace_any, "f={f} trace_any");
            assert_eq!(pr.over_totals.len(), sr.over_totals.len());
            for (po, so) in pr.over_totals.iter().zip(sr.over_totals.iter()) {
                match (po, so) {
                    (None, None) => {}
                    (Some(pg), Some(sg)) => {
                        assert_eq!(pg.area, sg.area);
                        assert_eq!(pg.first_box_row, sg.first_box_row);
                        assert_eq!(pg.box_counts, sg.box_counts);
                        assert_tier_snap_eq(pg.tier.as_ref(), sg.tier.as_ref(), f);
                    }
                    _ => panic!("f={f} over_totals Some/None mismatch"),
                }
            }
            for (ri, (pc, sc)) in pr
                .sparse_cohorts
                .iter()
                .zip(sr.sparse_cohorts.iter())
                .enumerate()
            {
                assert_eq!(pc.0, sc.0, "f={f} ri={ri} cohort count");
                assert_eq!(pc.1.len(), sc.1.len(), "f={f} ri={ri} cohort vecs");
                for (pv, sv) in pc.1.iter().zip(sc.1.iter()) {
                    assert_eq!(pv.len(), sv.len());
                    for (pe, se) in pv.iter().zip(sv.iter()) {
                        assert_eq!(pe.pixel, se.pixel);
                        assert_eq!(pe.direction, se.direction);
                        assert_eq!(pe.origin_frame, se.origin_frame);
                        assert_eq!(pe.continuous_from, se.continuous_from);
                    }
                }
            }
        }

        // 2. The buffers of the block ranges come back once the pattern check is done with them.
        let width = 384_usize;
        let height = 256_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        let frames: Vec<Frame> = (0..403_i64)
            .map(|pts| {
                let y = if pts % 2 == 0 { 220 } else { 20 };
                let cr = if pts == 1 || pts == 2 { 150 } else { 128 };
                make_ycbcr_frame(format, pts, time_base, |_, _| (y, 128, cr))
            })
            .collect();
        let mut analyzer =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
        analyzer.measure_part(MeasurementPass::FlashAndBounds);
        analyzer.enable_async_pattern_bounds(2);
        analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        for f in &frames[..3] {
            analyzer.push(f).expect("opening frame");
        }
        for chunk_start in (3_usize..403).step_by(20) {
            let slice = &frames[chunk_start..chunk_start + 20];
            let batch: Vec<(Arc<Frame>, Option<Timestamp>)> = slice
                .iter()
                .enumerate()
                .map(|(i, f)| (Arc::new(f.clone()), slice.get(i + 1).map(Frame::timestamp)))
                .collect();
            let plan = analyzer
                .plan_all6_batch(&batch)
                .expect("batch plans on All-6");
            analyzer.run_all6_batch(&batch, plan, chunk_start, &mut |_, _| {});
        }
        for (pi, stage) in analyzer.photometries[..2].iter_mut().enumerate() {
            let new = stage.new_block_range_buffers;
            assert!(
                (1..200).contains(&new),
                "photometry {pi}: 400 frames took {new} new buffers"
            );
            stage.release_pass1_buffers();
            assert_eq!(stage.block_ranges_in_use(), 0, "a finished pass keeps none");
        }
    }

    #[test]
    fn all6_p1b_parallel_red_bpos_wcag_lo_work_and_nonblocking_refill_match_direct() {
        let width = 384_usize;
        let height = 256_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        // Mix partial-window luminance flashes (exercising WCAG `lo_work` `candidate_pixels_any_exceeds`)
        // with saturated red flashes followed by quiet decaying frames (exercising `wr`/`tr`
        // parallel `p1b` on both active events >= 4096 and decaying `hist_total_at(0)` >= 4096).
        let frames: Vec<Frame> = (0..48_i64)
            .map(|pts| {
                let red_burst = (2..18).contains(&pts);
                let lum_burst = (6..34).contains(&pts);
                let phase = pts % 2 == 0;
                make_ycbcr_frame(format, pts, time_base, |x, y| {
                    if red_burst && x < 240 && y < 180 {
                        if phase { (81, 90, 240) } else { (16, 128, 128) }
                    } else if lum_burst && (120..300).contains(&x) && (40..200).contains(&y) {
                        if phase {
                            (235, 128, 128)
                        } else {
                            (16, 128, 128)
                        }
                    } else {
                        (100, 128, 128)
                    }
                })
            })
            .collect();

        let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
            .expect("direct")
            .map_flashes();
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = super::super::ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            core::num::NonZeroUsize::new(8).expect("8 threads"),
            true,
            1 << 24,
        )
        .expect("parallel")
        .map_flashes();
        parallel
            .feed(|offer| {
                for (i, frame) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    let _ = offer(frame.clone(), next).expect("offer");
                }
            })
            .expect("feed");
        parallel.replay_recent(None, |_, _| {});
        let stretches = parallel.replay_stretches(None);
        for (first, last) in stretches {
            for pos in first..=last {
                parallel.replay(pos, &frames[usize::try_from(pos).expect("pos")]);
            }
        }
        let actual = parallel
            .finish(None)
            .expect("parallel finish")
            .expect("resolved");
        assert_eq!(actual, expected);
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies non-reporting Gate transitions, non-fused red WCAG bursts, and PooledIntegral pool cap/drain"
    )]
    fn wave204_wf_non_reporting_skip_and_wr_non_fused_match_full_bit_exact() {
        let width = 384_usize;
        let height = 256_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        // Exercise:
        // - Non-reporting warmup frames followed by reporting frames (`Gate` transitions)
        // - Luminance WCAG bursts crossing `lvl 0..6` and `lvl == 6` (parallel `lvl6_work` + `lo_work`
        //   via `PooledIntegral::checkout()`) + quiet intervals (empty-band `advance_empty_frame_bs`)
        // - Red WCAG bursts exceeding 16,384 px (both active events and decaying `init_total_0`)
        //   with `use_fused_tile_hist == false` (`wr` non-fused path + `coarse_tiles_batch_multi_level`)
        let frames: Vec<Frame> = (0..72_i64)
            .map(|pts| {
                let red_burst = (4..20).contains(&pts) || (44..54).contains(&pts);
                let lum_burst = (8..30).contains(&pts) || (50..66).contains(&pts);
                let phase = pts % 2 == 0;
                make_ycbcr_frame(format, pts, time_base, |x, y| {
                    if red_burst && x < 256 && y < 192 {
                        if phase { (81, 90, 240) } else { (16, 128, 128) }
                    } else if lum_burst && (96..320).contains(&x) && (32..224).contains(&y) {
                        if phase {
                            (235, 128, 128)
                        } else {
                            (16, 128, 128)
                        }
                    } else {
                        (100, 128, 128)
                    }
                })
            })
            .collect();

        // Test with an explicit report window (non-reporting frames before `from` and after `to`)
        // as well as full-stream reporting.
        let fps = core::num::NonZeroU64::new(24).expect("24");
        let range = crate::time_range::TimeRange::new(
            crate::time_range::Seconds::new(12, fps),
            Some(crate::time_range::Seconds::new(58, fps)),
        )
        .expect("range");
        for report_window in [None, Some(range)] {
            let mut direct = Analyzer::with_options(
                &RULE_SETS,
                ViewingCondition::Default,
                format,
                crate::analysis::AnalyzerOptions {
                    time_range: report_window,
                    flash_maps: true,
                    ..Default::default()
                },
            )
            .expect("direct");
            for (i, frame) in frames.iter().enumerate() {
                let next = frames.get(i + 1).map(Frame::timestamp);
                direct.offer(frame, next).expect("direct offer");
            }
            let expected = direct.finish().expect("direct finish");

            let mut parallel = super::super::ParallelAnalyzer::with_options(
                &RULE_SETS,
                ViewingCondition::Default,
                format,
                super::super::ParallelOptions {
                    time_range: report_window,
                    threads: core::num::NonZeroUsize::new(4).expect("4 threads"),
                    pattern_bounds: true,
                    image_bytes: 1 << 24,
                    flash_maps: true,
                    ..Default::default()
                },
            )
            .expect("parallel");
            parallel
                .feed(|offer| {
                    for (i, frame) in frames.iter().enumerate() {
                        let next = frames.get(i + 1).map(Frame::timestamp);
                        let _ = offer(frame.clone(), next).expect("offer");
                    }
                })
                .expect("feed");
            parallel.replay_recent(None, |_, _| {});
            let stretches = parallel.replay_stretches(None);
            for (first, last) in stretches {
                for pos in first..=last {
                    parallel.replay(pos, &frames[usize::try_from(pos).expect("pos")]);
                }
            }
            let actual = parallel
                .finish(None)
                .expect("parallel finish")
                .expect("resolved");
            assert_eq!(
                actual, expected,
                "mismatch for report_window={report_window:?}"
            );
        }

        // Verify `PooledIntegral` reuse, pool cap, and `drain_p1b_integral_pool`.
        let bands = crate::bands::Bands::with_threads(
            width,
            core::num::NonZeroUsize::new(4).expect("4 threads"),
        )
        .expect("bands");
        drain_p1b_integral_pool(&bands);
        {
            let mut guards: Vec<PooledIntegral> = (0..(P1B_INTEGRAL_POOL_CAP + 4))
                .map(|_| PooledIntegral::checkout())
                .collect();
            for g in &mut guards {
                g.as_mut()
                    .fill_rows(16, 16, &crate::bands::Bands::new(16), |_, s, _| {
                        s.fill(0);
                    });
            }
        }
        {
            let pool_len = P1B_INTEGRAL_POOL
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .len();
            assert!(
                pool_len > 0 && pool_len <= P1B_INTEGRAL_POOL_CAP,
                "pool_len={pool_len} must be within 1..={P1B_INTEGRAL_POOL_CAP}"
            );
        }
        drain_p1b_integral_pool(&bands);
        {
            let pool_len = P1B_INTEGRAL_POOL
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .len();
            assert_eq!(
                pool_len, 0,
                "drain_p1b_integral_pool must empty P1B_INTEGRAL_POOL"
            );
        }
    }

    #[test]
    fn all6_wcag_counts_three_pixel_stripes_at_the_size_shown() {
        // The same scale as 1280 by 720 on the default display gives a three-pixel
        // block and a four-pixel balance box. Every stripe contains a full block.
        let viewing = ViewingCondition::shown_at(384, 264).expect("size shown");
        three_pixel_stripes_fail(test_format(256, 176), viewing, 252);
    }

    #[test]
    fn all6_wcag_counts_three_pixel_stripes_at_720p_by_default() {
        three_pixel_stripes_fail(test_format(1280, 720), ViewingCondition::Default, 1278);
    }

    /// Stripes three pixels wide over the first `columns` columns swap light and dark from frame
    /// 3 on. WCAG must fail them, alike on one thread, on four and without the other rule sets.
    fn three_pixel_stripes_fail(format: FrameFormat, viewing: ViewingCondition, columns: usize) {
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        // The first clip fails for luminance alone. In the second the dark
        // stripes are saturated red, so both kinds of flash fail.
        for (low, high, cb, cr, failures) in [(45, 225, 126, 130, 1), (16, 235, 118, 152, 2)] {
            let frames: Vec<_> = (0..16)
                .map(|pts| {
                    make_ycbcr_frame(format, pts, time_base, |_, col| {
                        let swap = pts >= 3 && pts % 2 == 1;
                        let bright = col < columns && (col % 6 < 3) != swap;
                        (if bright { high } else { low }, cb, cr)
                    })
                })
                .collect();
            let analyse = |rule_sets: &[RuleSet], threads| {
                let mut analyzer = ParallelAnalyzer::new(
                    rule_sets,
                    viewing,
                    format,
                    NonZeroUsize::new(threads).expect("thread count"),
                    true,
                    1 << 22,
                )
                .expect("analyzer");
                analyzer.keep_recent(1 << 24);
                analyzer
                    .feed(|offer| {
                        for (index, frame) in frames.iter().enumerate() {
                            let next = frames.get(index + 1).map(Frame::timestamp);
                            offer(frame.clone(), next).expect("frame accepted");
                        }
                    })
                    .expect("feed");
                if threads == 4 && rule_sets.len() > 1 {
                    assert!(analyzer.primary_mut().max_committed_all6_batch > 1);
                }
                analyzer.replay_recent(None, |_, _| {});
                for (first, last) in analyzer.replay_stretches(None) {
                    for pos in first..=last {
                        analyzer.replay(pos, &frames[usize::try_from(pos).expect("pos")]);
                    }
                }
                analyzer.finish(None).expect("finish").expect("resolved")
            };
            let serial = analyse(&RULE_SETS, 1);
            let parallel = analyse(&RULE_SETS, 4);
            let alone = analyse(&[WCAG_2_3_1], 4);
            let expected = serial.result(RuleSetId::Wcag2_3_1).expect("WCAG");
            let actual = parallel.result(RuleSetId::Wcag2_3_1).expect("WCAG");
            assert_eq!(expected.verdict, Verdict::Fail);
            assert_eq!(expected.failures.len(), failures);
            assert_eq!(expected.transition_counts[0].start.pts, 3);
            assert_eq!(actual.verdict, expected.verdict);
            assert_eq!(actual, expected);
            assert_eq!(alone.result(RuleSetId::Wcag2_3_1).expect("WCAG"), expected);
        }
    }

    /// An analyzer of all rule sets that has taken `frames` on `threads` threads.
    fn fed_on_threads(format: FrameFormat, frames: &[Frame], threads: usize) -> ParallelAnalyzer {
        let mut analyzer = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(threads).expect("thread count"),
            true,
            1 << 22,
        )
        .expect("analyzer");
        analyzer
            .feed(|offer| {
                for (index, frame) in frames.iter().enumerate() {
                    let next = frames.get(index + 1).map(Frame::timestamp);
                    offer(frame.clone(), next).expect("frame accepted");
                }
            })
            .expect("feed");
        analyzer
    }

    #[test]
    fn pictures_of_720_576_and_480_lines_do_not_filter_fine_patterns_pixel_by_pixel() {
        use super::super::counting::CountingStage;

        // The left third is fine grain in grey, which changes at every frame, and the middle third
        // fine stripes between red and dark that swap. In both, rising and falling transitions lie
        // beside each other. 854 columns are no multiple of 64.
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        for (width, height) in [(1280, 720), (1024, 576), (854, 480)] {
            let format = test_format(width, height);
            let frames: Vec<_> = (0..22_i64)
                .map(|pts| {
                    make_ycbcr_frame(format, pts, time_base, |row, col| {
                        let swap = pts % 2 == 1;
                        if col < width / 3 {
                            let grain = (row * 31 + col * 17 + row * col) % 7 < 3;
                            (if grain == swap { 40 } else { 200 }, 128, 128)
                        } else if col < width * 2 / 3 && (row / 2 % 2 == 0) == swap {
                            (81, 90, 240)
                        } else {
                            (30, 128, 128)
                        }
                    })
                })
                .collect();
            for threads in [1, 4] {
                let mut analyzer = fed_on_threads(format, &frames, threads);
                // Until a stage admits its first transition it has no rings for the runs, and a
                // frame on its own goes through the general filter. Here that is one frame.
                let stages = &analyzer.primary_mut().countings;
                for stage in stages {
                    let by_pixel = stage.frames_filtered_by_pixel;
                    assert!(
                        by_pixel <= 1,
                        "{by_pixel} frames, {:?}, {width} by {height}, {threads} threads",
                        stage.detection
                    );
                }
                assert!(
                    stages.iter().any(CountingStage::fine_pattern_dropped),
                    "{width} by {height}, {threads} threads"
                );
            }
        }
    }

    #[test]
    fn the_filters_on_words_take_the_fine_patterns_of_every_common_picture() {
        use super::super::counting::AdmissionRule;

        let rule = &crate::rule_set::WCAG_2_3_1.luminance_flash;
        for (width, height, sizes) in [
            (640, 360, [2, 2]),
            (720, 480, [2, 3]),
            (1024, 576, [2, 3]),
            (1280, 720, [3, 4]),
            (1920, 1080, [4, 6]),
            (2560, 1440, [5, 9]),
            (3840, 2160, [7, 13]),
            (4096, 2160, [8, 14]),
        ] {
            let format = test_format(width, height);
            let rule = AdmissionRule::of(rule, ViewingCondition::Default, &format, None);
            let AdmissionRule::FinePattern(filter) = rule else {
                panic!("WCAG has a test for fine patterns");
            };
            assert_eq!([filter.block, filter.balance_box], sizes);
            assert!(filter.supports_word_filter(), "{width} by {height}");
        }
    }

    #[test]
    fn a_picture_of_more_than_128_bands_filters_fine_patterns_as_one_frame_at_a_time_does() {
        use super::super::counting::CountingStage;

        // 130 bands. From 129 on a counter records the frames of a batch one by one, as with the
        // 135 bands of 2160 lines. The blocks and boxes are those of 3840 by 2160 pixels.
        let format = test_format(192, 2080);
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        let frames: Vec<_> = (0..45_i64)
            .map(|pts| {
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    let swap = pts % 2 == 1;
                    let grain = ((row * 31 + col * 17 + row * col) % 7 < 3) == swap;
                    match (row / 130, col < 96) {
                        // Blocks that all go the same way, in the first and the last band too. The
                        // one of 650 rows is large enough to fail.
                        (0 | 5..=9 | 15, _) if (10..30).contains(&pts) => {
                            (if swap { 40 } else { 200 }, 128, 128)
                        }
                        // Fine grain in grey, and between red and dark.
                        (1..=12, true) => (if grain { 40 } else { 200 }, 128, 128),
                        (3..=14, false) if grain => (81, 90, 240),
                        _ => (30, 128, 128),
                    }
                })
            })
            .collect();
        let (direct, batches) = run_direct_and_parallel(format, &frames);
        assert_eq!(batches, direct);
        let wcag = direct.result(RuleSetId::Wcag2_3_1).expect("WCAG");
        assert_eq!(wcag.verdict, Verdict::Fail);

        let mut analyzer = fed_on_threads(format, &frames, 4);
        let analyzer = analyzer.primary_mut();
        assert!(analyzer.max_committed_all6_batch > 1);
        assert!(
            analyzer
                .countings
                .iter()
                .any(CountingStage::fine_pattern_dropped)
        );
    }

    #[test]
    fn audit4b_wcag_p1b_raw_u64_lazy_binary_search_and_fine_pattern_match_direct() {
        // Exercises every Audit 4B path simultaneously:
        // - Raw `[u64; bpr]` fused `tile_hist` snapshots in Step 1 (`use_fused_tile_hist == true`)
        // - Parallel Phase B monotone binary search across `lvl 0..5` with reusable `CoarseTiles`
        //   (multiple non-failing frames simultaneously ambiguous at counts 1, 2, 3, 4, 5, 6)
        // - Phase A `lvl == 6` failures with pauses (exercising lazy `wo_ct` rebuild fallback)
        // - `FinePatternFilter::filter_band_packed_bits_into` with thin sparse
        //   stripes, which hold no solid block, and with solid blocks
        let width = 384_usize;
        let height = 256_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        let frames: Vec<Frame> = (0..64_i64)
            .map(|pts| {
                let phase = pts % 2 == 0;
                // Burst 1 (pts 2..14): sub-threshold-count flashes climbing 1..6 across distinct regions
                // Burst 2 (pts 18..36): full failing flash burst (>7 transitions) + pause gap
                // Burst 3 (pts 40..58): mixed sparse stripes (no solid block) + dense 4x4 + localized flashes
                make_ycbcr_frame(format, pts, time_base, |x, y| {
                    if (2..14).contains(&pts) && (64..288).contains(&x) && (32..208).contains(&y) {
                        if phase {
                            (235, 128, 128)
                        } else {
                            (16, 128, 128)
                        }
                    } else if (18..36).contains(&pts)
                        && (32..320).contains(&x)
                        && (16..224).contains(&y)
                    {
                        if pts == 25 || pts == 26 {
                            // Brief pause to trigger `without_paused_exceeds` checks.
                            (128, 128, 128)
                        } else if phase {
                            (235, 128, 128)
                        } else {
                            (16, 128, 128)
                        }
                    } else if (40..58).contains(&pts) {
                        if y < 96 && x % 4 == 0 {
                            if phase {
                                (235, 128, 128)
                            } else {
                                (16, 128, 128)
                            }
                        } else if y < 96 && x % 4 == 2 {
                            if phase {
                                (16, 128, 128)
                            } else {
                                (235, 128, 128)
                            }
                        } else if (96..224).contains(&y) && (80..304).contains(&x) {
                            if (pts / 2) % 2 == 0 {
                                (235, 128, 128)
                            } else {
                                (16, 128, 128)
                            }
                        } else {
                            (100, 128, 128)
                        }
                    } else {
                        (100, 128, 128)
                    }
                })
            })
            .collect();

        let (expected, actual_4t) = run_direct_and_parallel(format, &frames);
        assert_eq!(
            actual_4t, expected,
            "Audit 4B 4-thread parallel WCAG p1b + FinePatternFilter must match direct bit-for-bit"
        );

        // Also verify single-threaded `ParallelAnalyzer` (exercises serial `fused_lo_work` branch).
        let mut parallel_1t = super::super::ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(1).expect("1 thread"),
            true,
            1 << 24,
        )
        .expect("1-thread parallel")
        .map_flashes();
        parallel_1t
            .feed(|offer| {
                for (i, frame) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    let _ = offer(frame.clone(), next).expect("offer");
                }
            })
            .expect("feed");
        parallel_1t.replay_recent(None, |_, _| {});
        let stretches = parallel_1t.replay_stretches(None);
        for (first, last) in stretches {
            for pos in first..=last {
                parallel_1t.replay(pos, &frames[usize::try_from(pos).expect("pos")]);
            }
        }
        let actual_1t = parallel_1t.finish(None).expect("finish").expect("resolved");
        assert_eq!(
            actual_1t, expected,
            "Audit 4B 1-thread WCAG p1b must match direct bit-for-bit"
        );
    }
    #[test]
    fn wave227d_parallel_phase_a_lvl6_eval_any_exceeds_and_quiet_band_hist_skip_match_direct() {
        // Exercises every Wave 227d path in `run_wcag_stage_p1b`:
        // - Multiple frames in the same batch with `frame_lvls6[f] != 0` (parallel Phase A `lvl=6`
        //   via `bands.run_init` with reusable `CoarseTiles`)
        // - Ambiguous `lvl 0..5` frames hitting `CoarseTiles::eval_any_exceeds` (`Exceeds`,
        //   `NoneExceeds`, and `Crop` branches)
        // - Quiet sub-threshold frames where `!wcag_area.is_exceeded(totals[0], win_px)` skips
        //   `snapshot_band_hist_totals()`
        // - Mixed fine-pattern stripes & solid 4x4 blocks, which the fine pattern filter tells apart
        let width = 384_usize;
        let height = 256_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        let frames: Vec<Frame> = (0..64_i64)
            .map(|pts| {
                let phase = pts % 2 == 0;
                make_ycbcr_frame(format, pts, time_base, |x, y| {
                    if pts < 6 {
                        // Quiet sub-threshold opening (exercises `snapshot_band_hist_totals` skip).
                        (96, 124, 132)
                    } else if (6..26).contains(&pts) {
                        // Multi-frame failing flash burst across several bands -> triggers
                        // >= 2 frames with `frame_lvls6[f] != 0` in the same batch!
                        if (32..352).contains(&x) && (16..224).contains(&y) {
                            if phase {
                                (235, 128, 128)
                            } else {
                                (16, 128, 128)
                            }
                        } else {
                            (96, 124, 132)
                        }
                    } else if (26..40).contains(&pts) {
                        // Quiet gap so `hist_totals[0]` decays below threshold again.
                        (96, 124, 132)
                    } else if (40..54).contains(&pts) {
                        // Mixed fine checkerboard (many and few pixels in a box) and
                        // localized sub-failing flashes (eval_any_exceeds binary search).
                        if y < 64 && (x + y) % 2 == 0 {
                            if phase {
                                (235, 128, 128)
                            } else {
                                (16, 128, 128)
                            }
                        } else if (80..176).contains(&y) && (64..256).contains(&x) {
                            if (pts / 2) % 2 == 0 {
                                (235, 128, 128)
                            } else {
                                (16, 128, 128)
                            }
                        } else {
                            (96, 124, 132)
                        }
                    } else {
                        (96, 124, 132)
                    }
                })
            })
            .collect();

        let (expected, actual) = run_direct_and_parallel(format, &frames);
        assert_eq!(
            actual, expected,
            "Wave 227d parallel Phase A lvl6 + eval_any_exceeds + fine patterns must match direct bit-for-bit"
        );
    }

    #[test]
    fn wave228c_prep_parallel_bpos_and_submit_batch_match_direct() {
        // Exercises Wave 228c prep/pat_wait paths together:
        // - Parallel `apply_one_bpos` populating `bpos_frame_stats` inside `run_all6_p1_parts`
        // - Early pattern batch submission (`submit_batch`) + compact `StageCleanGroups` with
        //   single-record `drain_completed` (`mem::take`)
        // - Cached `countings_for` and end-to-end differential parity vs direct `Analyzer`
        let width = 384_usize;
        let height = 256_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        // Saturated BT.709 red in YCbCr limited range: (81, 90, 240); neutral dark: (16, 128, 128).
        let frames: Vec<Frame> = (0..72_i64)
            .map(|pts| {
                let phase = pts % 2 == 0;
                make_ycbcr_frame(format, pts, time_base, |x, y| {
                    if ((4..24).contains(&pts) && (32..160).contains(&x) && (16..112).contains(&y))
                        || ((52..66).contains(&pts)
                            && (16..352).contains(&x)
                            && (16..208).contains(&y))
                    {
                        if phase { (81, 90, 240) } else { (16, 128, 128) }
                    } else if (8..56).contains(&pts)
                        && (208..368).contains(&x)
                        && (112..240).contains(&y)
                    {
                        // Concurrent luminance flashes in bottom-right quadrant.
                        if phase {
                            (235, 128, 128)
                        } else {
                            (16, 128, 128)
                        }
                    } else {
                        (64, 124, 132)
                    }
                })
            })
            .collect();

        // Direct seam check: `run_all6_p1` populates `bpos_frame_stats` in parallel inside
        // `run_all6_p1_parts`, and `prepare_all6_p1b` early-submits the batch via `submit_batch`
        // with cached `countings_for`.
        let mut analyzer =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
        analyzer.bands =
            Arc::new(Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap());
        analyzer.measure_part(MeasurementPass::FlashAndBounds);
        analyzer.enable_async_pattern_bounds(2);
        analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        for f in &frames[..3] {
            analyzer.push(f).expect("opening frame");
        }
        let batch1: Vec<(Arc<Frame>, Option<Timestamp>)> = frames[3..23]
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let next = frames.get(3 + i + 1).map(Frame::timestamp);
                (Arc::new(f.clone()), next)
            })
            .collect();
        let plan1 = analyzer.plan_all6_batch(&batch1).expect("plan batch 1");
        let n_bpos = plan1.batch_counts.len();
        let raw1 = analyzer.run_all6_p1(&batch1, plan1);
        assert_eq!(raw1.bpos_frame_stats.len(), n_bpos);
        assert!(
            raw1.bpos_frame_stats.iter().all(|v| v.len() == 20),
            "every bpos must have 20 frame stats computed inside run_all6_p1_parts"
        );
        assert!(
            raw1.bpos_frame_stats
                .iter()
                .any(|v| v.iter().any(|s| s.hist_totals[0] > 0)),
            "at least one bpos must have nonzero hist_totals[0]"
        );

        let mut prep1 = analyzer.prepare_all6_p1b(raw1);
        assert_eq!(
            prep1.early_pattern_submitted, 20,
            "prepare_all6_p1b must early-submit all 20 frames via submit_batch"
        );
        assert_eq!(prep1.counting_for.len(), analyzer.countings.len());
        // Run Phase 1b + Phase 2 commit and verify single-record clean-group drain.
        let (p1b_out, _, _) = analyzer.run_all6_p1b_and_next_p1(&mut prep1, None, None);
        analyzer.commit_all6_p2(prep1, p1b_out, 3, &mut |_, _| {});
        analyzer.drain_completed_pattern_clean_groups();
        while let Some(mut done) = analyzer
            .async_pattern
            .as_mut()
            .and_then(crate::analysis::pattern_async::AsyncPatternBounds::take_next_blocking)
        {
            analyzer.record_prescanned_clean_groups(&mut done);
            assert!(
                done.clean_groups.is_empty(),
                "record_prescanned_clean_groups must consume clean_groups once via mem::take"
            );
        }

        // Full end-to-end differential parity check vs direct `Analyzer`.
        let (expected, actual) = run_direct_and_parallel(format, &frames);
        assert_eq!(
            actual, expected,
            "Wave 228c prep/pat_wait + parallel bpos must match direct bit-for-bit"
        );
    }

    #[test]
    fn wave228d_rank56_tier0_gate_and_changed_bounds_match_direct() {
        // Differential parity test vs direct `Analyzer`:
        // 1. Phase A (pts 0..18): weak below-cutoff flashes (Y=16 <-> Y=140) without any strong
        //    change, where the tier only notes the starts.
        // 2. Phase B (pts 18..38): strong flashes, followed by weak transitions while runs are still
        //    strong; bright >160 cd/m² oscillation and reconvergence.
        // 3. Phase C (pts 38..60): small localized burst surrounded by sub-black Y=0..=16 noise
        //    exercising O(1) `changed_bounds_from_mask_64` and hoisted `other_row_masks`.
        let width = 256_usize;
        let height = 160_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        let frames: Vec<Frame> = (0..60_i64)
            .map(|pts| {
                let even = pts % 2 == 0;
                make_ycbcr_frame(format, pts, time_base, |x, y| {
                    if pts < 18 {
                        if (32..224).contains(&x) && (16..144).contains(&y) {
                            if even {
                                (140, 128, 128)
                            } else {
                                (16, 128, 128)
                            }
                        } else {
                            let noise =
                                u8::try_from((pts + i64::try_from(x + y).unwrap()) % 17).unwrap();
                            (noise, 128, 128)
                        }
                    } else if pts < 38 {
                        if x < 128 {
                            if pts < 28 {
                                if even {
                                    (235, 128, 128)
                                } else {
                                    (16, 128, 128)
                                }
                            } else if even {
                                (125, 128, 128)
                            } else {
                                (20, 128, 128)
                            }
                        } else if pts < 28 {
                            if even {
                                (235, 128, 128)
                            } else {
                                (205, 128, 128)
                            }
                        } else if pts == 28 {
                            (80, 128, 128)
                        } else if even {
                            (145, 128, 128)
                        } else {
                            (25, 128, 128)
                        }
                    } else if (96..144).contains(&x) && (48..96).contains(&y) {
                        if even {
                            (235, 128, 128)
                        } else {
                            (16, 128, 128)
                        }
                    } else {
                        let noise =
                            u8::try_from((pts * 3 + i64::try_from(x).unwrap()) % 17).unwrap();
                        (noise, 128, 128)
                    }
                })
            })
            .collect();

        let (expected, actual) = run_direct_and_parallel(format, &frames);
        assert_eq!(
            actual, expected,
            "Wave 228d Rank 5+6 parallel All-6 must match direct Analyzer bit-for-bit"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 232a end-to-end test covering sub-black letterbox block_changed, TemporalPatternTracker, sc_clamp_low=None, and direct parity"
    )]
    fn wave232a_sub_black_letterbox_noise_keeps_block_changed_and_temporal_clean() {
        let width = 256_usize;
        let height = 160_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");

        // Top bands `by = 0, 1` (y in 0..32) and bottom bands `by = 8, 9` (y in 128..160) carry
        // frame-varying sub-black H.264 noise (`Y in 0..=16`, neutral chroma): code values change
        // on every frame (`same_code == false`), while clamped SDR luminance is bit-identical.
        // Active motion is confined to `y in 32..128, x in 64..128` (`bx in 4..8`).
        let frames: Vec<Frame> = (0..24_i64)
            .map(|pts| {
                let even = pts % 2 == 0;
                make_ycbcr_frame(format, pts, time_base, |y, x| {
                    if !(32..128).contains(&y) {
                        let noise =
                            u8::try_from((pts * 5 + i64::try_from(x + y).unwrap()) % 17).unwrap();
                        (noise, 128, 128)
                    } else if (64..128).contains(&x) {
                        if even {
                            (220, 124, 132)
                        } else {
                            (40, 124, 132)
                        }
                    } else {
                        (48, 124, 132)
                    }
                })
            })
            .collect();

        let mut analyzer =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
        analyzer.bands =
            Arc::new(Bands::with_threads(width, NonZeroUsize::new(2).unwrap()).unwrap());
        analyzer.measure_part(MeasurementPass::FlashAndBounds);
        analyzer.enable_async_pattern_bounds(2);
        analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        for f in &frames[..3] {
            analyzer.push(f).expect("opening frame");
        }
        let batch: Vec<(Arc<Frame>, Option<Timestamp>)> = frames[3..11]
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let next = frames.get(3 + i + 1).map(Frame::timestamp);
                (Arc::new(f.clone()), next)
            })
            .collect();
        let plan = analyzer.plan_all6_batch(&batch).expect("plan all6 batch");
        let raw = analyzer.run_all6_p1(&batch, plan);

        let mut tracker =
            crate::analysis::pattern_async::TemporalPatternTracker::new(width, height);
        tracker.record_clean(
            1,
            0,
            &crate::pattern::StageCleanGroups::all_full(width, height),
        );
        for (f_idx, rf) in raw.reduced_frames.iter().enumerate() {
            assert!(
                !rf.all_same_code,
                "frame {f_idx} must have changing sub-black + active codes"
            );
            for by in [0_usize, 1, 8, 9] {
                assert_eq!(
                    rf.block_changed[by], [0; 4],
                    "sub-black letterbox band {by} on frame {f_idx} must stay zero in block_changed"
                );
            }
            for (by, row) in rf.block_changed[..8].iter().enumerate().skip(2) {
                assert_eq!(
                    row[0], 0b1111_0000_u64,
                    "active band {by} on frame {f_idx} must only mark bx 4..8"
                );
            }
            tracker.advance_block_changed(
                u32::try_from(f_idx + 2).unwrap(),
                &rf.block_changed,
                rf.all_same_code || (rf.same_lum[0] && rf.same_lum[1]),
            );
        }
        let skip = tracker
            .skip_masks_single(0)
            .expect("letterbox bands must remain clean in TemporalPatternTracker");
        let mut materialized = crate::pattern::GroupSkipMasks {
            full: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            sampled: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            sampled_spx: Vec::new(),
            no_row_plateau: Vec::new(),
        };
        skip.materialize_into(&mut materialized);
        for by in [0_usize, 1, 8, 9] {
            assert!(
                materialized.full[0][by],
                "letterbox row group {by} must remain full-clean under sub-black 0..=16 noise"
            );
        }
        for (by, &clean) in materialized.full[0][..8].iter().enumerate().skip(2) {
            assert!(!clean, "active row group {by} must be marked dirty");
        }
        for bx in [0_usize, 1, 2, 3, 8, 9, 10, 11, 12, 13, 14, 15] {
            assert!(
                materialized.full[1][bx],
                "static column group {bx} must remain full-clean under sub-black 0..=16 noise"
            );
        }

        // Verify `sc_clamp_low == None` keeps raw `changed_mask` for `0..=16` code diffs.
        let prev_r = vec![4_u8; 64];
        let prev_g = vec![4_u8; 64];
        let prev_b = vec![4_u8; 64];
        let now_r = vec![12_u8; 64];
        let now_g = vec![12_u8; 64];
        let now_b = vec![12_u8; 64];
        let mut ch = [0_u64; 1];
        let mut lch = [0_u64; 1];
        let mut si = [0_u64; 1];
        let mut mu = [0_u64; 1];
        let mut tw = [0_u64; 1];
        let (any_diff, any_light_diff) = build_changed_and_sc_masks_8_soa(
            &prev_r, &prev_g, &prev_b, &now_r, &now_g, &now_b, None, &mut ch, &mut lch, &mut si,
            &mut mu, &mut tw,
        );
        assert_eq!(any_diff, u64::MAX);
        assert_eq!(any_light_diff, u64::MAX);
        assert_eq!(lch[0], ch[0]);

        // Full differential parity vs direct `Analyzer`.
        let (expected, actual) = run_direct_and_parallel(format, &frames);
        assert_eq!(
            actual, expected,
            "Wave 232a light_changed_mask block_changed must match direct Analyzer bit-for-bit"
        );
    }

    #[test]
    fn wave232a_unconditional_clean_group_drain_refreshes_non_blocking_batches() {
        let width = 256_usize;
        let height = 160_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24fps");
        // Clean dark letterbox top/bottom with localized non-pattern active box in the middle.
        let frames: Vec<Frame> = (0..15_i64)
            .map(|pts| {
                let even = pts % 2 == 0;
                make_ycbcr_frame(format, pts, time_base, |y, x| {
                    if !(32..128).contains(&y) {
                        (16, 128, 128)
                    } else if (64..128).contains(&x) {
                        if even {
                            (200, 124, 132)
                        } else {
                            (40, 124, 132)
                        }
                    } else {
                        (48, 124, 132)
                    }
                })
            })
            .collect();

        let mut analyzer =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
        analyzer.bands =
            Arc::new(Bands::with_threads(width, NonZeroUsize::new(2).unwrap()).unwrap());
        analyzer.measure_part(MeasurementPass::FlashAndBounds);
        analyzer.enable_async_pattern_bounds(2);
        analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        for f in &frames[..3] {
            analyzer.push(f).expect("opening frame");
        }
        // Reset tracker so only batch 1's async worker completions can populate clean groups.
        analyzer.pattern_temporal =
            crate::analysis::pattern_async::TemporalPatternTracker::new(width, height);

        let make_batch = |start: usize, end: usize| -> Vec<(Arc<Frame>, Option<Timestamp>)> {
            frames[start..end]
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let next = frames.get(start + i + 1).map(Frame::timestamp);
                    (Arc::new(f.clone()), next)
                })
                .collect()
        };

        // Batch 1 (`k = 4`, far below `max_in_flight >= 20` -> strictly non-blocking).
        let batch1 = make_batch(3, 7);
        let plan1 = analyzer.plan_all6_batch(&batch1).expect("plan batch 1");
        let raw1 = analyzer.run_all6_p1(&batch1, plan1);
        let mut prep1 = analyzer.prepare_all6_p1b(raw1);
        assert_eq!(prep1.early_pattern_submitted, 4);
        let (p1b_1, _, _) = analyzer.run_all6_p1b_and_next_p1(&mut prep1, None, None);
        analyzer.commit_all6_p2(prep1, p1b_1, 3, &mut |_, _| {});

        // Wait deterministically for batch 1's async pattern workers to finish and send their
        // `PreScanOut`s, WITHOUT calling `drain_completed_pattern_clean_groups()` manually.
        analyzer
            .async_pattern
            .as_ref()
            .expect("async_pattern")
            .wait_workers_idle();
        let quant_frame_bytes = analyzer.quantized_pattern_frame_bytes();
        assert!(
            analyzer
                .async_pattern
                .as_ref()
                .expect("async_pattern")
                .remaining_capacity_for(quant_frame_bytes)
                >= 4,
            "queue must remain non-blocking before batch 2"
        );

        // Batch 2 (`k = 4`, non-blocking): `prepare_all6_p1b` MUST drain batch 1's completed
        // clean groups unconditionally before `submit_batch`.
        let batch2 = make_batch(7, 11);
        let plan2 = analyzer.plan_all6_batch(&batch2).expect("plan batch 2");
        let raw2 = analyzer.run_all6_p1(&batch2, plan2);
        let mut prep2 = analyzer.prepare_all6_p1b(raw2);
        assert_eq!(prep2.early_pattern_submitted, 4);
        let skip = analyzer.pattern_temporal.skip_masks_single(0).expect(
            "unconditional drain must populate TemporalPatternTracker on non-blocking batch",
        );
        let mut materialized = crate::pattern::GroupSkipMasks {
            full: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            sampled: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            sampled_spx: Vec::new(),
            no_row_plateau: Vec::new(),
        };
        skip.materialize_into(&mut materialized);
        assert!(
            materialized.full[0][0] && materialized.full[0][9],
            "top/bottom letterbox row groups must be refreshed as full-clean before batch 2 submit_batch"
        );
        let (p1b_2, _, _) = analyzer.run_all6_p1b_and_next_p1(&mut prep2, None, None);
        analyzer.commit_all6_p2(prep2, p1b_2, 7, &mut |_, _| {});
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "exercises consecutive repeated vs clean All-6 batches with replay enabled under a 16-frame byte budget"
    )]
    fn frames_that_wait_to_be_applied_hold_no_planes_and_leave_room_for_the_next_batch() {
        use super::super::pattern_async::snapshots_luminance_bytes;
        use core::num::NonZeroUsize;

        let (width, height) = (192_usize, 128_usize);
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        let run_case = |repeated: bool| -> (usize, usize, usize, usize) {
            let frames: Vec<Frame> = (0..35_usize)
                .map(|idx| {
                    let y_val = if idx == 0 {
                        40_u8
                    } else if idx == 1 {
                        80_u8
                    } else if repeated {
                        64_u8
                    } else {
                        u8::try_from(48 + idx * 3).expect("y fits")
                    };
                    make_ycbcr_frame(
                        format,
                        i64::try_from(idx).expect("pts fits"),
                        time_base,
                        |_, _| (y_val, 120, 136),
                    )
                })
                .collect();
            let mut analyzer =
                Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
            analyzer.bands =
                Arc::new(Bands::with_threads(width, NonZeroUsize::new(4).unwrap()).unwrap());
            analyzer.measure_part(MeasurementPass::FlashAndBounds);
            analyzer.enable_async_pattern_bounds(8);
            analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
            let frame_bytes = analyzer.quantized_pattern_frame_bytes();
            let budget = 16 * frame_bytes;
            analyzer
                .async_pattern
                .as_mut()
                .expect("async_pattern")
                .set_max_in_flight_bytes(budget);
            for f in &frames[..3] {
                analyzer.push(f).expect("opening frame");
            }
            analyzer.flush_async_pattern_bounds();

            let make_batch = |start: usize, end: usize| -> Vec<(Arc<Frame>, Option<Timestamp>)> {
                frames[start..end]
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        let next = frames.get(start + i + 1).map(Frame::timestamp);
                        (Arc::new(f.clone()), next)
                    })
                    .collect()
            };

            let batch1 = make_batch(3, 19);
            let plan1 = analyzer.plan_all6_batch(&batch1).expect("plan batch 1");
            let raw1 = analyzer.run_all6_p1(&batch1, plan1);
            let mut prep1 = analyzer.prepare_all6_p1b(raw1);
            assert_eq!(prep1.early_pattern_submitted, 16);
            let (p1b_1, _, _) = analyzer.run_all6_p1b_and_next_p1(&mut prep1, None, None);
            analyzer.commit_all6_p2(prep1, p1b_1, 3, &mut |_, _| {});
            analyzer
                .async_pattern
                .as_ref()
                .expect("async_pattern")
                .wait_workers_idle();

            let batch2 = make_batch(19, 35);
            let plan2 = analyzer.plan_all6_batch(&batch2).expect("plan batch 2");
            let raw2 = analyzer.run_all6_p1(&batch2, plan2);
            let mut prep2 = analyzer.prepare_all6_p1b(raw2);
            let deferred_bytes: usize = prep2
                .ready_pattern
                .iter()
                .map(|done| snapshots_luminance_bytes(&done.snapshots))
                .sum();
            let in_flight_bytes = analyzer
                .async_pattern
                .as_ref()
                .expect("async_pattern")
                .in_flight_bytes();
            let early2 = prep2.early_pattern_submitted;
            assert_eq!(prep2.ready_pattern.len(), 16);
            assert!(
                deferred_bytes + in_flight_bytes <= budget,
                "deferred ({deferred_bytes}) + in_flight ({in_flight_bytes}) must stay within budget ({budget})"
            );
            let (p1b_2, _, _) = analyzer.run_all6_p1b_and_next_p1(&mut prep2, None, None);
            analyzer.commit_all6_p2(prep2, p1b_2, 19, &mut |_, _| {});
            analyzer.flush_async_pattern_bounds();
            assert_eq!(
                analyzer
                    .async_pattern
                    .as_ref()
                    .expect("async_pattern")
                    .in_flight_bytes(),
                0
            );
            (early2, deferred_bytes, in_flight_bytes, budget)
        };

        // A scanned frame has given its planes back, and so has a repeated frame, which has no scan.
        // So the frames in `ready_pattern` take nothing of the budget, and the next batch starts early.
        for repeated in [true, false] {
            let (early2, deferred, in_flight, budget) = run_case(repeated);
            assert_eq!(deferred, 0, "repeated: {repeated}");
            assert_eq!(early2, 16, "repeated: {repeated}");
            assert_eq!(in_flight, budget, "repeated: {repeated}");
        }
    }

    /// A batch keeps the directions of the strong turns per band and tile, and a single frame reads
    /// them from its transitions, so both have to find the same slow inversions (ADR 0530).
    #[test]
    fn all6_batches_count_slow_inversions_like_single_frames() {
        for (width, height) in [(128_usize, 64_usize), (100, 50), (640, 40)] {
            let format = test_format(width, height);
            let time_base = TimeBase::new(1, 25).expect("25 fps");
            // Black, about 20 and about 42 cd/m2. The squares of a checkerboard swap the ends every
            // 6 frames from frame 12 on, in two steps 3 frames apart, five times.
            let path = [16_u8, 100, 134];
            let frames: Vec<Frame> = (0..64_usize)
                .map(|idx| {
                    let half_swaps = (idx / 3).saturating_sub(3).min(10);
                    let place = match half_swaps % 4 {
                        0 => 0,
                        2 => 2,
                        _ => 1,
                    };
                    make_ycbcr_frame(
                        format,
                        i64::try_from(idx).expect("pts fits"),
                        time_base,
                        |row, col| {
                            let dark = (row / 10 + col / 10) % 2 == 0;
                            (path[if dark { place } else { 2 - place }], 126, 130)
                        },
                    )
                })
                .collect();

            let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
                .expect("direct analyzer");
            for frame in &frames {
                direct.push(frame).expect("direct push");
            }
            let expected = direct.finish().expect("direct finish");
            let slow = expected
                .results
                .iter()
                .find(|result| result.rule_set.id == crate::rule_set::RuleSetId::NhkJba)
                .expect("a result for NHK/JBA");
            assert!(
                slow.failures
                    .iter()
                    .any(|failure| failure.limit == crate::analysis::Limit::SceneChanges),
                "{width}x{height} must fail for its slow inversions"
            );

            let mut parallel = ParallelAnalyzer::new(
                &RULE_SETS,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                1 << 22,
            )
            .expect("parallel analyzer");
            parallel.set_queue_capacity(64);
            parallel
                .feed(|offer| {
                    for (index, frame) in frames.iter().enumerate() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        offer(frame.clone(), next).expect("frame accepted");
                    }
                })
                .expect("feed");
            assert!(
                parallel.primary_mut().max_committed_all6_batch > 1,
                "{width}x{height} must take the batch path"
            );
            for (first, last) in parallel.replay_stretches(None) {
                for position in first..=last {
                    let index = usize::try_from(position).expect("small position");
                    parallel.replay(position, &frames[index]);
                }
            }
            let got = parallel
                .finish(None)
                .expect("parallel finish")
                .expect("parallel resolved");
            assert_eq!(got, expected, "{width}x{height}");
        }
    }

    /// The shared pattern scan serves two rule sets at once. The release check and the test of the
    /// command rest on these counts
    /// (docs/adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md).
    #[test]
    fn the_shared_pattern_scan_counts_the_lines_it_leaves_out() {
        let (width, height) = (320, 180);
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 24).expect("24 fps");
        let frames: Vec<Frame> = (0..120)
            .map(|frame| {
                let luma = workload::reversing_bars(width, height, frame);
                let pts = i64::try_from(frame).expect("pts fits");
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    (luma[row * width + col], 124, 132)
                })
            })
            .collect();
        let analyse = |rule_sets: &[RuleSet]| {
            let mut parallel = ParallelAnalyzer::new(
                rule_sets,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                0,
            )
            .expect("parallel analyzer");
            parallel
                .feed(|offer| {
                    for (i, frame) in frames.iter().enumerate() {
                        let next = frames.get(i + 1).map(Frame::timestamp);
                        offer(frame.clone(), next).expect("frame accepted");
                    }
                })
                .expect("feed");
            parallel.shared_pattern_scans()
        };

        let six = analyse(&RULE_SETS);
        assert!(six.lines_compared > 0, "{six:?}");
        assert!(
            six.lines_compared <= six.unchanged_lines_left_out,
            "{six:?}"
        );
        assert!(
            six.unchanged_lines_left_out <= six.unchanged_lines_known
                && six.unchanged_lines_known <= six.part_of_the_lines_first,
            "{six:?}"
        );

        let one: Vec<RuleSet> = RULE_SETS
            .iter()
            .filter(|rule_set| rule_set.id == RuleSetId::ItuRBt1702)
            .copied()
            .collect();
        assert_eq!(analyse(&one), SharedPatternScans::default());

        let (expected, actual) = run_direct_and_parallel(format, &frames);
        assert_eq!(actual, expected);
    }

    /// Guards ADR 0401, ADR 0402 and ADR 0403 on the 25 fps 8-bit SDR BT.709 all-six fast path:
    /// production `ParallelAnalyzer::feed` must commit full 20-frame batches, keep `BitSlicedBand`
    /// counters active, keep deferred `LazyRedShare` whole-frame certification unallocated, and
    /// avoid spurious pattern replay on clean motion.
    #[test]
    fn all6_25fps_yuv8_fast_path_plans_full_batch_keeps_bitsliced_and_avoids_replay() {
        let width = 128_usize;
        let height = 64_usize;
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        // Fixed literal length: 3 opening frames + two full 20-frame batches + 1 trailing frame.
        let frames: Vec<Frame> = (0..44_usize)
            .map(|idx| {
                let shift = idx * 2;
                make_ycbcr_frame(
                    format,
                    i64::try_from(idx).expect("pts fits"),
                    time_base,
                    |row, col| {
                        let y = u8::try_from(52 + ((row + (col + shift) / 4) % 96)).expect("luma");
                        (y, 120, 136)
                    },
                )
            })
            .collect();

        let mut parallel = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            0,
        )
        .expect("parallel analyzer");
        parallel.set_queue_capacity(64);
        parallel
            .feed(|offer| {
                for (i, frame) in frames.iter().enumerate() {
                    let next = frames.get(i + 1).map(Frame::timestamp);
                    offer(frame.clone(), next).expect("frame accepted");
                }
            })
            .expect("feed");
        let primary = parallel.primary_mut();
        assert_eq!(
            primary.max_committed_all6_batch, 20,
            "production ParallelAnalyzer::feed must commit full 20-frame all-six batches (ADR 0401)"
        );
        assert!(
            primary
                .countings
                .iter()
                .any(|stage| stage.counter.is_bitsliced()),
            "all-six batch counters must keep BitSlicedBand active (ADR 0401)"
        );
        let lazy = primary
            .lazy_red_share
            .as_ref()
            .expect("all-six fast path must keep LazyRedShare active (ADR 0403)");
        assert!(
            matches!(
                &primary.red_detections[lazy.red_detection].gradual,
                Some(super::GradualRed::RedShare {
                    states: crate::flash::red::ShareStates::Empty,
                    ..
                })
            ),
            "non-red stream must keep deferred OfcomTable RedShare unallocated in Pass 1"
        );
        assert!(
            parallel.replay_stretches(None).is_empty(),
            "clean 25 fps panning stream must certify without spurious pattern replay (ADR 0402)"
        );
        let _ = parallel
            .finish(None)
            .expect("finish")
            .expect("resolved without replay");
    }

    /// A white block over 15% of the frame and a red one over 6% flash within the area limit, the
    /// red one longer. The batches give the same areas and times as single frames.
    #[test]
    fn all6_batches_give_the_largest_flash_area_like_single_frames() {
        // Where the width is no multiple of 64, no batch can hold a frame whose counting window is
        // longer than 26 frames. So the flashing starts early at 30 frames a second there, and the
        // first feed ends before such a frame. The flashing is large in the view from frame 16 on,
        // within that feed.
        for (width, height, rate, first, fed_first) in [
            (128_usize, 64_usize, 25, 12_usize, 64_usize),
            (100, 50, 25, 12, 64),
            (640, 40, 25, 12, 64),
            (128, 64, 30, 12, 64),
            (640, 40, 30, 12, 64),
            (100, 50, 30, 4, 26),
        ] {
            // Batches begin after the first frame with colour, which is that of the first flash.
            let least = fed_first - first - 1;
            let format = test_format(width, height);
            let time_base = TimeBase::new(1, rate).expect("a frame rate");
            let frames: Vec<Frame> = (0..64_usize)
                .map(|idx| {
                    let lit = |last: usize| (first..last).contains(&idx) && (idx / 2) % 2 == 0;
                    make_ycbcr_frame(
                        format,
                        i64::try_from(idx).expect("pts fits"),
                        time_base,
                        |row, col| {
                            if row < height / 2 && col < width * 3 / 10 && lit(30) {
                                (235, 128, 128)
                            } else if row >= height / 2 && col < width / 8 && lit(50) {
                                (63, 102, 240)
                            } else {
                                (16, 128, 128)
                            }
                        },
                    )
                })
                .collect();

            let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
                .expect("direct analyzer");
            for frame in &frames {
                direct.push(frame).expect("direct push");
            }
            let expected = direct.finish().expect("direct finish");
            for result in &expected.results {
                let kinds = result
                    .largest_flash_areas
                    .as_ref()
                    .map(|areas| areas.iter().map(|largest| largest.kind).collect::<Vec<_>>());
                if result.window.is_some()
                    || result.rule_set.id == crate::rule_set::RuleSetId::Trace2024
                {
                    assert_eq!(kinds, None);
                } else {
                    assert_eq!(
                        kinds,
                        Some(vec![
                            crate::rule_set::FlashKind::Luminance,
                            crate::rule_set::FlashKind::Red
                        ])
                    );
                }
            }

            let mut parallel = ParallelAnalyzer::new(
                &RULE_SETS,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                1 << 22,
            )
            .expect("parallel analyzer");
            parallel.set_queue_capacity(64);
            for part in [0..fed_first, fed_first..frames.len()] {
                parallel
                    .feed(|offer| {
                        for index in part {
                            let next = frames.get(index + 1).map(Frame::timestamp);
                            offer(frames[index].clone(), next).expect("frame accepted");
                        }
                    })
                    .expect("feed");
                let batched = parallel.primary_mut().frames_in_batches;
                assert!(
                    batched >= least,
                    "{batched} frames of {width}x{height} at {rate} in batches"
                );
            }
            // A batch of one frame has none before its last, so the count alone says too little.
            assert!(parallel.primary_mut().max_committed_all6_batch > 1);
            for (first, last) in parallel.replay_stretches(None) {
                for position in first..=last {
                    let index = usize::try_from(position).expect("small position");
                    parallel.replay(position, &frames[index]);
                }
            }
            let got = parallel
                .finish(None)
                .expect("parallel finish")
                .expect("parallel resolved");
            assert_eq!(got, expected, "{width}x{height}");
        }
    }

    /// Light lines one pixel thick, each in the second row of a tile of two rows, and a flicker of
    /// one code in those rows alone. The pattern check has to see the lines in the blocks beside the
    /// flicker as well.
    #[test]
    fn all6_batches_see_thin_lines_beside_a_flicker_in_their_rows() {
        let (width, height) = (192_usize, 96_usize);
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        let frames: Vec<Frame> = (0..50_usize)
            .map(|idx| {
                let pts = i64::try_from(idx).expect("pts fits");
                make_ycbcr_frame(format, pts, time_base, |row, col| {
                    let luma = if row % 8 == 1 { 220 } else { 30 };
                    let flickers = row % 2 == 1 && col % 64 == 0 && idx % 2 == 1;
                    (luma - u8::from(flickers), 124, 132)
                })
            })
            .collect();

        let mut direct =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("direct analyzer");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");
        for result in &expected.results {
            let reads_patterns = !matches!(
                result.rule_set.id,
                RuleSetId::Wcag2_3_1 | RuleSetId::Trace2024
            );
            let fails = result.verdict == Verdict::Fail;
            assert_eq!(fails, reads_patterns, "{}", result.rule_set.short_name);
        }

        let mut parallel = in_all6_batches(format, &frames);
        assert!(parallel.primary_mut().max_committed_all6_batch > 1);
        for (first, last) in parallel.replay_stretches(None) {
            for position in first..=last {
                let index = usize::try_from(position).expect("small position");
                parallel.replay(position, &frames[index]);
            }
        }
        let got = parallel
            .finish(None)
            .expect("parallel finish")
            .expect("parallel resolved");
        for (got, expected) in got.results.iter().zip(&expected.results) {
            assert_eq!(got.verdict, expected.verdict, "{}", got.rule_set.short_name);
        }
        assert_eq!(got, expected);
    }

    /// `frames` under every rule set on 4 threads, before the replay.
    fn in_all6_batches(format: FrameFormat, frames: &[Frame]) -> ParallelAnalyzer {
        let mut analyzer = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 22,
        )
        .expect("parallel analyzer");
        analyzer.set_queue_capacity(64);
        analyzer
            .feed(|offer| {
                for (index, frame) in frames.iter().enumerate() {
                    let next = frames.get(index + 1).map(Frame::timestamp);
                    offer(frame.clone(), next).expect("frame accepted");
                }
            })
            .expect("feed");
        analyzer
    }

    /// Beside a flash that is large in the view, a strip at the right edge of the frame goes over
    /// the flash limit for a single frame. Its place in a batch changes with each start, and all
    /// sizes but 320x160 try as many starts in a row as the longest batch has frames. The rectangle
    /// of the warning reaches the edge as in single frames, so no frame of a batch may lack its own.
    /// At 19 frames a second and 100 pixels, nothing can look back at an earlier frame of a batch.
    #[test]
    fn a_warning_in_all6_batches_holds_the_rectangle_of_every_frame() {
        for (width, height, rate, hold, step) in [
            (128_usize, 64_usize, 25, 4_usize, 1),
            (320, 160, 25, 4, 3),
            (100, 50, 25, 4, 1),
            (100, 50, 19, 3, 1),
        ] {
            let format = test_format(width, height);
            let time_base = TimeBase::new(1, rate).expect("a time base");
            for from in (20..40).step_by(step) {
                let frames: Vec<Frame> = (0..100_usize)
                    .map(|idx| {
                        let block = (8..90).contains(&idx) && (idx / 2) % 2 == 0;
                        // Its seven changes lie `6 * hold` frames apart. It stays lit after them.
                        let strip =
                            idx >= from && ((idx - from) / hold % 2 == 0 || idx >= from + 6 * hold);
                        make_ycbcr_frame(
                            format,
                            i64::try_from(idx).expect("pts fits"),
                            time_base,
                            |row, col| {
                                if row < height / 2
                                    && ((block && col < width * 3 / 10)
                                        || (strip && col >= width * 19 / 20))
                                {
                                    (235, 128, 128)
                                } else if row + 2 >= height && col < 4 {
                                    // Batches start once the video has shown a colour.
                                    (100, 90, 150)
                                } else {
                                    (16, 128, 128)
                                }
                            },
                        )
                    })
                    .collect();

                let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
                    .expect("direct analyzer");
                for frame in &frames {
                    direct.push(frame).expect("direct push");
                }
                let expected = direct.finish().expect("direct finish");
                for id in [
                    RuleSetId::ItuRBt1702,
                    RuleSetId::OfcomAnnex1,
                    RuleSetId::Iso9241_391,
                    RuleSetId::NhkJba,
                ] {
                    let of = expected
                        .results
                        .iter()
                        .find(|result| result.rule_set.id == id)
                        .expect("a result");
                    assert!(
                        of.warnings.iter().any(|warning| {
                            warning.kind == WarningKind::LargeInView
                                && warning.bounds.right as usize == width
                        }),
                        "{id:?} at {width}x{height} at {rate} from {from}: {:?}",
                        of.warnings
                    );
                }

                let mut batches = in_all6_batches(format, &frames);
                assert!(batches.primary_mut().max_committed_all6_batch > 1);
                for (first, last) in batches.replay_stretches(None) {
                    for position in first..=last {
                        let index = usize::try_from(position).expect("small position");
                        batches.replay(position, &frames[index]);
                    }
                }
                let got = batches
                    .finish(None)
                    .expect("batches finish")
                    .expect("batches resolved");
                assert_eq!(got, expected, "{width}x{height} at {rate} from {from}");
            }
        }
    }

    /// A flash that breaks no area limit and is only large in the view draws a warning with its
    /// pixels and the rectangle around them. Nothing else of the frame is worked out for it.
    #[test]
    fn a_flash_only_large_in_the_view_takes_no_whole_snapshot() {
        let (width, height) = (128_usize, 64_usize);
        let format = test_format(width, height);
        let time_base = TimeBase::new(1, 25).expect("a time base");
        // 15% and 40% of the frame.
        for (tenths, fails) in [(3_usize, false), (8, true)] {
            let frames: Vec<Frame> = (0..64_usize)
                .map(|idx| {
                    let lit = (12..50).contains(&idx) && (idx / 2) % 2 == 0;
                    make_ycbcr_frame(
                        format,
                        i64::try_from(idx).expect("pts fits"),
                        time_base,
                        |row, col| {
                            if lit && row < height / 2 && col < width * tenths / 10 {
                                (235, 128, 128)
                            } else if row + 2 >= height && col < 4 {
                                // Batches start once the video has shown a colour.
                                (100, 90, 150)
                            } else {
                                (16, 128, 128)
                            }
                        },
                    )
                })
                .collect();
            let mut analyzer = in_all6_batches(format, &frames);
            let primary = analyzer.primary_mut();
            assert!(primary.max_committed_all6_batch > 1);
            let asked = primary.whole_snapshots_asked_for;
            assert_eq!(asked > 0, fails, "{asked} at {tenths} tenths of the width");
        }
    }

    /// The counts above the limit, which the counters no longer hold in
    /// their rings, are the same in batches and in single frames.
    #[test]
    fn all6_batches_count_past_the_limit_like_single_frames() {
        for (width, height, fps) in [(128_usize, 64_usize, 25), (100, 50, 25), (160, 90, 24)] {
            let format = test_format(width, height);
            let time_base = TimeBase::new(1, fps).expect("a time base");
            let frames: Vec<Frame> = (0..160_usize)
                .map(|idx| {
                    make_ycbcr_frame(
                        format,
                        i64::try_from(idx).expect("pts fits"),
                        time_base,
                        |row, col| {
                            let left = col < width / 2;
                            // Two rates side by side, and a red flash that
                            // starts later and goes on longer.
                            if row < height / 2 && (10..70).contains(&idx) {
                                if (if left { idx } else { idx / 2 }) % 2 == 0 {
                                    (235, 128, 128)
                                } else {
                                    (16, 128, 128)
                                }
                            } else if row >= height / 2 && (40..140).contains(&idx) && idx % 3 == 0
                            {
                                (63, 102, 240)
                            } else {
                                (16, 128, 128)
                            }
                        },
                    )
                })
                .collect();

            let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
                .expect("direct analyzer")
                .map_flashes();
            for frame in &frames {
                direct.push(frame).expect("direct push");
            }
            let expected = direct.finish().expect("direct finish");
            for result in &expected.results {
                let highest = result
                    .transition_counts
                    .iter()
                    .filter(|stretch| stretch.kind == crate::analysis::CountKind::Luminance)
                    .max_by_key(|stretch| stretch.count)
                    .expect("a count");
                assert!(
                    highest.count > 12 && !highest.lower_bound,
                    "{highest:?} {}",
                    result.rule_set.standard
                );
            }

            let mut parallel = ParallelAnalyzer::new(
                &RULE_SETS,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                1 << 22,
            )
            .expect("parallel analyzer")
            .map_flashes();
            parallel.set_queue_capacity(64);
            parallel
                .feed(|offer| {
                    for (index, frame) in frames.iter().enumerate() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        offer(frame.clone(), next).expect("frame accepted");
                    }
                })
                .expect("feed");
            assert!(
                parallel.primary_mut().max_committed_all6_batch > 1,
                "{width}x{height} must take the batch path"
            );
            for (first, last) in parallel.replay_stretches(None) {
                for position in first..=last {
                    let index = usize::try_from(position).expect("small position");
                    parallel.replay(position, &frames[index]);
                }
            }
            let got = parallel
                .finish(None)
                .expect("parallel finish")
                .expect("parallel resolved");
            for (got, expected) in got.results.iter().zip(&expected.results) {
                assert_eq!(
                    got.transition_counts, expected.transition_counts,
                    "{width}x{height} {}",
                    expected.rule_set.standard
                );
            }
            assert_eq!(got, expected, "{width}x{height}");
        }
    }

    /// Below 24 frames a second, packed starts hold no more than one counting
    /// window, so a batch can overwrite starts that its earlier frames need.
    #[test]
    fn all6_batches_count_past_the_limit_below_24_frames_a_second() {
        for (width, height, fps) in [(160_usize, 64_usize, 15), (100, 50, 20)] {
            let format = test_format(width, height);
            let time_base = TimeBase::new(1, fps).expect("a time base");
            for from in 24..32_usize {
                // A change every second frame, and a burst with a change that comes later.
                let steady: Vec<usize> = (0..10).map(|change| from + 2 * change).collect();
                let burst: Vec<usize> = (from..from + 8).chain([from + 16]).collect();
                for changes in [steady, burst] {
                    let frames: Vec<Frame> = (0..80_usize)
                        .map(|idx| {
                            let lit = changes.iter().filter(|&&at| at <= idx).count() % 2 == 1;
                            make_ycbcr_frame(
                                format,
                                i64::try_from(idx).expect("pts fits"),
                                time_base,
                                |row, _| {
                                    // A patch with colour, and the rest flashes.
                                    if row < 4 {
                                        (110, 120, 136)
                                    } else if lit {
                                        (235, 128, 128)
                                    } else {
                                        (16, 128, 128)
                                    }
                                },
                            )
                        })
                        .collect();
                    let mut direct = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
                        .expect("direct analyzer")
                        .map_flashes();
                    for frame in &frames {
                        direct.push(frame).expect("direct push");
                    }
                    let expected = direct.finish().expect("direct finish");

                    let mut parallel = ParallelAnalyzer::new(
                        &RULE_SETS,
                        ViewingCondition::Default,
                        format,
                        NonZeroUsize::new(4).expect("4 threads"),
                        true,
                        1 << 22,
                    )
                    .expect("parallel analyzer")
                    .map_flashes();
                    parallel.set_queue_capacity(64);
                    parallel
                        .feed(|offer| {
                            for (index, frame) in frames.iter().enumerate() {
                                let next = frames.get(index + 1).map(Frame::timestamp);
                                offer(frame.clone(), next).expect("frame accepted");
                            }
                        })
                        .expect("feed");
                    assert!(
                        parallel.primary_mut().max_committed_all6_batch > 1,
                        "{width}x{height} must take the batch path"
                    );
                    for (first, last) in parallel.replay_stretches(None) {
                        for position in first..=last {
                            let index = usize::try_from(position).expect("small position");
                            parallel.replay(position, &frames[index]);
                        }
                    }
                    let got = parallel
                        .finish(None)
                        .expect("parallel finish")
                        .expect("parallel resolved");
                    for (got, expected) in got.results.iter().zip(&expected.results) {
                        assert_eq!(
                            got.transition_counts, expected.transition_counts,
                            "{width}x{height} at {fps}, {changes:?}, {}",
                            expected.rule_set.standard
                        );
                    }
                    assert_eq!(got, expected, "{width}x{height} at {fps}, {changes:?}");
                }
            }
        }
    }

    fn build_pause_lenient_tier_frames(format: FrameFormat, time_base: TimeBase) -> Vec<Frame> {
        (0..57_usize)
            .map(|idx| {
                let a_lit = (idx / 2).is_multiple_of(2);
                // Region C (rows 13..20, 10.9%): 7 transitions on 28..=40, so A+C (31.25%) opens
                // both the applied and without-pauses NHK tier spans and C ages out at frame 53.
                let c_changes = [28, 30, 32, 34, 36, 38, 40]
                    .into_iter()
                    .filter(|&at| idx >= at)
                    .count();
                let c_lit = c_changes % 2 == 1;
                // Region B (rows 20..28, 12.5%): rises 16 -> 140 at frame 1, pauses >1s, then
                // rises again 140 -> 235 at frame 46 so that first post-pause run counts with
                // pauses (7 runs at 52..=55, keeping A+B > 25%) but not without pauses (6 runs
                // at 52..=55, dropping A alone to 20.3% <= 25%) until its 8th transition at
                // frame 56 (the batch's `is_last_f`) re-opens the without-pauses lenient span.
                let b_y = if idx == 0 {
                    16
                } else if idx < 46 {
                    140
                } else if idx <= 52 {
                    if (idx - 46).is_multiple_of(2) {
                        235
                    } else {
                        16
                    }
                } else if idx < 56 {
                    235
                } else {
                    16
                };
                make_ycbcr_frame(
                    format,
                    i64::try_from(idx).expect("pts fits"),
                    time_base,
                    |row, _| {
                        // Keep a non-grey patch so `ever_non_grey` enables `batch_all6`.
                        if row >= 60 {
                            return (110, 120, 136);
                        }
                        let y = if row < 13 {
                            if a_lit { 235 } else { 16 }
                        } else if row < 20 {
                            if c_lit { 235 } else { 16 }
                        } else if row < 28 {
                            b_y
                        } else {
                            16
                        };
                        (y, 128, 128)
                    },
                )
            })
            .collect()
    }

    /// A frame inside a batch can stay over the standard flash area limit while dropping below it
    /// once post-pause runs are excluded, closing a lenient tier span that re-opens on the batch's
    /// final frame (`is_last_f`, resolved via `FusedSnapTask`) and requires `tier_snap.since`.
    #[test]
    fn all6_batches_compute_tier_since_when_pauses_close_and_reopen_lenient_span() {
        // Width 128 (two 64-pixel blocks) activates the bit-sliced counter path.
        let format = test_format(128, 64);
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        let frames = build_pause_lenient_tier_frames(format, time_base);

        let mut direct =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("direct analyzer");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 22,
        )
        .expect("parallel analyzer");
        parallel.set_queue_capacity(48);
        // Feed 0..51 first so both applied and lenient tier spans are already open
        // (`needs_since() == false`), then feed 51..57 as one 6-frame batch so frame 56 (where
        // the without-pauses lenient span re-opens after closing at frame 53) lands on `is_last_f`.
        for range in [0..51, 51..frames.len()] {
            if range.start == 51 {
                let primary = parallel.primary_mut();
                assert!(
                    primary
                        .countings
                        .iter()
                        .any(|stage| stage.counter.is_bitsliced()),
                    "width 128 must use bit-sliced counters"
                );
                assert!(
                    primary
                        .rules
                        .iter()
                        .filter_map(|r| r.tier.as_ref())
                        .all(|t| !t.needs_since()),
                    "tier spans must already be open before the 51..57 batch"
                );
                primary.max_committed_all6_batch = 0;
            }
            parallel
                .feed(|offer| {
                    for index in range.clone() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        offer(frames[index].clone(), next).expect("frame accepted");
                    }
                })
                .expect("feed");
        }
        assert_eq!(
            parallel.primary_mut().max_committed_all6_batch,
            6,
            "51..57 must commit as one 6-frame batch with frame 56 on is_last_f"
        );
        let got = parallel
            .finish(None)
            .expect("parallel finish")
            .expect("parallel resolved");
        assert_eq!(got, expected);
    }
}
