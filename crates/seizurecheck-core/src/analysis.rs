//! The analysis: frames in, one verdict per rule set out.
//!
//! An [`Analyzer`] takes the frames of one video in order and checks every
//! selected rule set in the same pass. Rule sets whose limits are equal share
//! the work: photometry runs once per photometric model, transition detection
//! once per critical difference or chromaticity distance, and counting once
//! per kind of flash, transition limit, ring size, merge rule and admission
//! rule. The area test, a relaxed tier, scene changes, the failures and the
//! warnings are kept per rule set.
//! `docs/adr/0054-one-pass-core-with-rule-sets-as-data.md` in the repository
//! says why.
//!
//! A verdict covers luminance flashes, red flashes, scene changes where a
//! rule set limits them and, for the rule sets whose text has a pattern
//! rule, regular patterns. The pattern check shares the photometry stages
//! and runs one pattern detector per photometric model, critical difference
//! and pattern parameters, see `docs/architecture/pattern-model.md`.

// Every number here is compared with a limit of a standard.
#![deny(clippy::float_arithmetic)]

use std::sync::Arc;

use crate::bands::Bands;
use crate::flash::admission::{FrameSize, Scratch};
use crate::flash::balance::Boxes;
use crate::flash::clock::{Clock, Edge, FIRST_FRAME_NUMBER, FrameNumber};
use crate::flash::moving::{Levels, LitArea, Samples};
use crate::frame::{Frame, FrameFormat, StripeLines, Timestamp};
use crate::pattern::{
    Band, DetectorKey, GreyCodes, MapBufferPool, MotionPeerDiverge, PatternDetector, SharedPeer,
    Staging, Timeline,
};
use crate::photometry::Photometer;
use crate::rule_set::{COUNTING_WINDOW, Interval};
use crate::time_range::{Limits, Place};
use crate::viewing_condition::ViewingCondition;

mod batch;
pub(crate) mod batch_all6;
mod counting;
mod finish;
mod join;
mod lazy_red_share;
mod marking;
pub use marking::{FlashFailures, MarkedPixels, Marker, SecondCount, ToMark};
mod parallel;
pub use parallel::{ParallelAnalyzer, ParallelOptions};
mod pattern_async;
#[doc(hidden)]
pub use pattern_async::SharedPatternScans;
#[cfg(test)]
pub(crate) mod plain;
mod red_cohorts;
mod red_histories;
mod rendezvous;
mod replay;
mod result;
mod rule_state;
mod setup;
pub use setup::AnalyzerOptions;
mod spans;
mod stages;
mod tier;

use counting::CountingStage;
use pattern_async::{
    AsyncPatternBounds, BoundStageSnapshot, PreScanJob, PreScanOut, StagePreScanPlan,
    TemporalPatternTracker,
};
use rule_state::{RuleState, frame_pixels};
use setup::Lengths;
use spans::Gate;
use stages::{
    CodeValueHistory, CriticalStandIn, DetectionStage, PhotometryStage, RedDetectionStage,
};

pub use crate::flash::balance::BalancedTransitions;
pub use crate::flash::counting::Bounds;
pub use crate::viewing_condition::Window;
pub use result::{
    Analysis, AnalysisError, CountKind, CountStretch, Failure, FlashMap, FrameArea, FrameTime,
    LargestFlashArea, LenientOutcome, Limit, NotChecked, ReadingArea, RedTransition, RuleSetResult,
    Stages, Verdict, Warning, WarningKind, not_checked, unchecked_field_order,
};

/// Borrowed or owned frame input for batched pattern replay.
enum BatchFrame<'a> {
    Borrowed(&'a Frame),
    Owned(Frame),
    Shared(Arc<Frame>),
}

impl BatchFrame<'_> {
    fn as_frame(&self) -> &Frame {
        match self {
            Self::Borrowed(frame) => frame,
            Self::Owned(frame) => frame,
            Self::Shared(frame) => frame,
        }
    }
}

/// One frame passed into [`Analyzer::analyse_patterns_batch`].
struct BatchReplayInput<'a> {
    frame: &'a Frame,
    current: bool,
    needs_area: bool,
    presence_bits: u16,
}

/// One frame entry prepared for Phase-1 replay precomputation (borrowing or owning its [`Frame`]).
struct ReplayBatchEntry<'a> {
    number: u32,
    frame: BatchFrame<'a>,
    current: bool,
    needs_area: bool,
    presence_bits: u16,
    still_skip_mode: u8,
}

/// Control flow returned by the per-frame callback of [`Analyzer::analyse_patterns_batch`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BatchFrameAction {
    Continue,
    Stop,
}

struct BatchPhotoPlan {
    photo_idx: usize,
    cutoffs: Vec<u32>,
    groups: Vec<Vec<usize>>,
}

/// Plain-data spec input converted into `PatternDetector::batch_stage_spec` inside Phase 1.
#[derive(Clone, Copy)]
struct ReplayStageSpecInput {
    key: crate::pattern::DetectorKey,
    band: crate::pattern::Band,
    peer_cutoff: Option<u32>,
    history_only: bool,
    known_empty_map: bool,
}

type DualPrecomputeItem = (
    usize,
    Vec<Vec<ReplayStageSpecInput>>,
    Vec<Vec<ReplayStageSpecInput>>,
    Vec<u32>,
    Vec<u32>,
    bool,
);

type SinglePrecomputeItem = (usize, usize, Vec<Vec<ReplayStageSpecInput>>, Vec<u32>);

type PrecomputedFramePhoto = (
    Arc<Vec<u32>>,
    Arc<crate::pattern::GreyCodePlane>,
    stages::SerialPhotoReplay,
    Vec<Box<dyn core::any::Any + Send>>,
);

/// Pure, self-contained Phase-1 inputs carrying ZERO borrows of [`Analyzer`], so Phase 1 of
/// batch `B+1` can run on `worker_bands` concurrently with Phase 2 of batch `B` on `&mut Analyzer`.
struct PreparedReplayBatch<'a> {
    width: usize,
    photo_plans: Vec<BatchPhotoPlan>,
    photometers: Vec<Arc<crate::photometry::Photometer>>,
    grey_codes: Vec<Arc<GreyCodes>>,
    grey_code_pools: Vec<Arc<crate::pattern::GreyCodePool>>,
    raw_repeat: Vec<bool>,
    entries: Vec<ReplayBatchEntry<'a>>,
    dual_items: Vec<DualPrecomputeItem>,
    single_items: Vec<SinglePrecomputeItem>,
    map_pool: Arc<MapBufferPool>,
}

struct ReplayBatchFrameMeta {
    number: u32,
    timestamp: Timestamp,
    current: bool,
    needs_area: bool,
    presence_bits: u16,
    still_skip_mode: u8,
}

/// Output of stateless Phase-1 precomputation for one replay batch, ready to be consumed
/// sequentially by Phase 2 on `&mut Analyzer` (or recycled cleanly on early stop/retry).
struct PrecomputedReplayBatch {
    photo_plans: Vec<BatchPhotoPlan>,
    raw_repeat: Vec<bool>,
    meta: Vec<ReplayBatchFrameMeta>,
    per_frame: Vec<Vec<Option<PrecomputedFramePhoto>>>,
    verify_ok: bool,
}

struct BatchWorkerGuard<'a> {
    pool: &'a std::sync::Mutex<Vec<crate::pattern::ReplayBatchWorkerScratch>>,
    max_pool: usize,
    worker: Option<crate::pattern::ReplayBatchWorkerScratch>,
}

impl Drop for BatchWorkerGuard<'_> {
    fn drop(&mut self) {
        if let Some(mut w) = self.worker.take() {
            w.trim_cold();
            let mut guard = self
                .pool
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.len() < self.max_pool {
                guard.push(w);
            }
        }
    }
}

fn frames_raw_equal(a: &Frame, b: &Frame) -> bool {
    if core::ptr::eq(a, b) {
        return true;
    }
    if a.format() != b.format() {
        return false;
    }
    match (a.pixels(), b.pixels()) {
        (
            crate::frame::Pixels::PlanarYCbCr8 {
                subsampling: sa,
                y: ya,
                cb: cba,
                cr: cra,
            },
            crate::frame::Pixels::PlanarYCbCr8 {
                subsampling: sb,
                y: yb,
                cb: cbb,
                cr: crb,
            },
        ) => {
            sa == sb
                && crate::bands::same(ya, yb)
                && crate::bands::same(cba, cbb)
                && crate::bands::same(cra, crb)
        }
        (
            crate::frame::Pixels::PlanarYCbCr {
                subsampling: sa,
                y: ya,
                cb: cba,
                cr: cra,
            },
            crate::frame::Pixels::PlanarYCbCr {
                subsampling: sb,
                y: yb,
                cb: cbb,
                cr: crb,
            },
        ) => {
            sa == sb
                && crate::bands::same(ya, yb)
                && crate::bands::same(cba, cbb)
                && crate::bands::same(cra, crb)
        }
        (crate::frame::Pixels::PackedRgb(pa), crate::frame::Pixels::PackedRgb(pb)) => {
            crate::bands::same(pa, pb)
        }
        _ => false,
    }
}

/// The bound of each pattern stage as `(dropped, young, on_screen)`, or `None` when detailed history is
/// required, and the evicted luminance planes, each with its photometry stage.
type PatternBounds = (
    Option<Vec<(crate::pattern::Dropped, u64, u64)>>,
    Vec<(usize, crate::pattern::BoundPlane)>,
);

/// One pattern detector slot: either active or standing in behind another whose
/// critical difference agrees on every luminance pair seen so far.
#[derive(Debug)]
struct PatternStage {
    key: DetectorKey,
    pairs: Vec<u8>,
    band: Band,
    width: usize,
    pixels: usize,
    stand_in: Option<CriticalStandIn>,
    /// Earlier stage whose critical difference agrees below `cutoff`, retained
    /// after detachment so agreeing frames still share per-frame work.
    peer: Option<CriticalStandIn>,
    /// Whether this detached stage's `stillness` and `plateau` still match
    /// `peer`'s (true until some single frame can disagree within-frame).
    synced_with_peer: bool,
    /// Whether this detached stage's entire Phase-2 state (`map`, `before`, `first`, `last`,
    /// `motion`, `classes`, `stillness`, `plateau`) still matches `peer`'s in detailed/replay mode.
    synced_motion_with_peer: bool,
    /// Whether the most recent non-repeat frame had bit-identical edges between `peer` and this
    /// stage (`!within_frame_disagrees || pair_identical`), preserved across repeated frames.
    last_frame_pair_identical: bool,
    detector: Option<PatternDetector>,
}

impl PatternStage {
    fn ask_for(&mut self, pairs: u8) {
        if !self.pairs.contains(&pairs) {
            self.pairs.push(pairs);
            self.pairs.sort_unstable();
        }
    }

    fn can_stand_in_for(&self, other: &Self) -> Option<u32> {
        (self.stand_in.is_none()
            && self.key.photometry == other.key.photometry
            && self.key.least_pairs == other.key.least_pairs
            && self.key.checkerboards_exempt == other.key.checkerboards_exempt
            && self.key.time_on_screen == other.key.time_on_screen)
            .then(|| {
                self.key
                    .critical_difference
                    .disagreement_cutoff(other.key.critical_difference)
            })
            .flatten()
    }

    fn activate(&mut self, grey: GreyCodes) {
        let mut detector = PatternDetector::new(self.key, self.band, self.width, self.pixels, grey);
        for &pairs in &self.pairs {
            detector.ask_for(pairs);
        }
        self.detector = Some(detector);
    }

    fn band(&self) -> &Band {
        &self.band
    }
}

/// Checks the frames of one video against the selected rule sets.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent per-video state flags for resolution, repeat tracking, colour presence, and sampling checkpointing"
)]
#[derive(Debug)]
pub struct Analyzer {
    pass: MeasurementPass,
    unresolved: bool,
    /// Set once Pass-1 buffers have been released so offering further frames returns
    /// [`AnalysisError::Pass1BuffersReleased`] instead of silently recounting on emptied state.
    pub(super) pass1_released: bool,
    /// Set once end-of-stream flash counting (`count_runs(true)`) has run, so finishing pending
    /// Pass-1 stages early before replay skips a duplicate flush inside `finish_with`.
    pub(super) pass1_flashes_finished: bool,
    offered_end: Option<Timestamp>,
    format: FrameFormat,
    frame: FrameSize,
    viewing_condition: ViewingCondition,
    clock: Clock,
    frames: u64,
    /// The R'G'B' code values of the newest frames. A red transition reads
    /// the chromaticity of a pixel from them, and only for a pixel whose
    /// saturated-red flag changed, see
    /// `docs/adr/0067-red-detection-keeps-code-values-and-measures-chromaticity-on-demand.md`.
    code_values: CodeValueHistory,
    /// Whether the newest frame has the exact same R'G'B' code values as the
    /// frame immediately before it.
    same_code_values_as_before: bool,
    /// Whether any frame seen so far contained a non-grey pixel (`r != g || g != b`).
    ever_non_grey: bool,
    photometries: Vec<PhotometryStage>,
    detections: Vec<DetectionStage>,
    red_detections: Vec<RedDetectionStage>,
    red_cohorts: Vec<red_cohorts::Cohorts>,
    tier_red: Vec<tier::RedHistory>,
    countings: Vec<CountingStage>,
    /// Cached `counting_for` map (`index -> stand_in.unwrap_or(index)`), rebuilt whenever
    /// `countings` changes length or a stand-in detaches.
    countings_for_cache: Arc<[usize]>,
    rules: Vec<RuleState>,
    /// The lit areas the warnings for a possible flash on a moving object
    /// read, each once.
    lit_areas: Vec<LitArea>,
    /// The pixels the lit areas are measured on, when there are any.
    samples: Option<Arc<Samples>>,
    /// The bands that conversion, photometry, detection and counting split
    /// the frame into, and the threads that work on them.
    bands: Arc<Bands>,
    /// The boxes in which the transitions of a flash area are held against
    /// each other.
    boxes: Boxes,
    scratch: Scratch,
    /// The timestamps of every frame, when a rule set checks patterns.
    timeline: Option<Timeline>,
    patterns: Vec<PatternStage>,
    /// The time range the analysis is limited to, when it is.
    limits: Option<Limits>,
    /// The frames whose findings are reported.
    gate: Gate,
    /// The rows and columns in which the pattern check reads the newest frame, where it does not read
    /// the frame as it is. Only the full pass sets them: the shortened one ends at such a frame.
    stripe_lines: Option<Arc<StripeLines>>,
    /// The staging plane the pattern detectors share.
    pattern_staging: Staging,
    /// Shared pool of reusable `MapPixel` buffers across Phase-1 precompute and Phase-2 replay.
    map_pool: Arc<MapBufferPool>,
    /// Optional frame-parallel worker pool for pattern-bound pre-scans.
    async_pattern: Option<AsyncPatternBounds>,
    /// The most frames in one batch, when fewer than the batches can hold.
    most_batch_frames: Option<usize>,
    /// Timestamp of the last full (unsampled) pattern checkpoint submitted, so sampled frames
    /// stay strictly `< min(time_on_screen)` apart (guaranteeing no `UncountedPattern` can be missed).
    pattern_last_full_ts: Option<Timestamp>,
    /// Set when an inconclusive frame occurs while sampling is active; forces subsequent in-flight
    /// sampled frames to remain inconclusive until the next clean unsampled checkpoint closes the span.
    pattern_need_clean_checkpoint: bool,
    /// Tracks unchanged 16×16 blocks across frames to skip clean pattern line groups safely.
    pattern_temporal: TemporalPatternTracker,
    /// The lengths of the lists of states and stages before the states that
    /// measure HDR content with the numbers for SDR content, while there are
    /// such states.
    before_sdr_numbers: Option<Lengths>,
    /// The end of the margin after the time range, once a frame after it
    /// ended the analysis: the newest frame lasts until then, as in a video
    /// that holds only the frames read
    /// (`docs/adr/0214-the-last-frame-lasts-as-long-as-the-file-says.md`).
    margin_end: Option<Timestamp>,
    /// The pattern bound results held back behind inconclusive frames, when a detailed pass
    /// over stretches of the video can settle them.
    ledger: Option<Box<replay::Ledger>>,
    /// Deferred 8-bit `RedShare` state evaluated lazily after Pass 1 (`OfcomTable` when present).
    lazy_red_share: Option<Box<lazy_red_share::LazyRedShare>>,
    /// Second deferred 8-bit `RedShare` state (`BT.1886` when both photometries are present).
    lazy_red_share_extra: Option<Box<lazy_red_share::LazyRedShare>>,
    /// Dedicated background worker for in-memory pattern window checkpoint rolling and replay.
    async_window: Option<replay::AsyncWindowReplay>,
    /// Pattern failure frame captures produced during async window merges, awaiting sink delivery.
    pending_replay_captures: Vec<(u64, Arc<Frame>)>,
    /// The pattern failures found by the replay from memory, for their still frames.
    window_stills: Option<replay::PatternStills>,
    /// Cached static All-6 photometry/red tables built once per video.
    all6_static: Option<Arc<batch_all6::All6StaticTables>>,
    /// Last frame processed by an All-6 batch (`(frame_number, frame)`), enabling `YCbCr420`
    /// temporal pre-diff on `f == 0` of the following batch.
    last_batch_frame: Option<(u32, Arc<Frame>)>,
    /// Reusable per-band `Vec<u64>` spares for All-6 packed transition bitsets (`packed_wcag`,
    /// `gradual_wcag`, `packed_trace`, `packed_last_lum`), eliminating per-batch heap churn.
    packed_u64_pool: Vec<Vec<Vec<u64>>>,
    /// Largest All-6 batch committed through production `commit_all6_p2` (test observation only).
    #[cfg(test)]
    pub(crate) max_committed_all6_batch: usize,
    /// Whole snapshots of a flash area that a batch of all rule sets asked for: one for each
    /// counter and frame, with edges, tier and boxes. Leaves out those of the last frame of a batch
    /// without the spill (test observation only).
    #[cfg(test)]
    pub(crate) whole_snapshots_asked_for: usize,
    /// How many rectangles near a limit the batches of all rule sets asked for only outside of
    /// those a warning has already (test observation only).
    #[cfg(test)]
    pub(crate) bounds_asked_for_in_part: usize,
    /// Largest single-standard band batch committed through production `run_band_batch`
    /// (test observation only).
    #[cfg(test)]
    pub(crate) max_committed_band_batch: usize,
    /// Frames committed in batches of either kind (test observation only).
    #[cfg(test)]
    pub(crate) frames_in_batches: usize,
    /// Whether `run_band_batch` executed its `SoA` + compact-bitset fast path
    /// (test observation only).
    #[cfg(test)]
    pub(crate) used_soa_bits_band_batch: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
/// The stages included in this measurement.
enum MeasurementPass {
    #[default]
    /// Measure flashes and patterns in full detail.
    Both,
    /// Measure flashes and prove the pattern limits from their shared photometry.
    FlashAndBounds,
}

impl MeasurementPass {
    const fn uses_bounds(self) -> bool {
        matches!(self, Self::FlashAndBounds)
    }
}

/// What [`Analyzer::offer`] did with a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offered {
    /// The frame lies before the time range and its margin: it was counted,
    /// not analysed.
    Skipped,
    /// The frame was analysed.
    Analysed,
    /// The frame lies after the time range and its margin. It was not
    /// analysed, and no later frame will be: the caller can stop decoding.
    Ended,
}

/// Frame verification callback run in parallel during Phase-1 replay precomputation.
type ReplayFrameVerifyFn<'a> = dyn Fn(u64, &Frame) -> bool + Sync + 'a;

impl Analyzer {
    /// The failures of every limit on flashes and scene changes.
    fn flash_spans(&self) -> impl Iterator<Item = &spans::Spans> + '_ {
        self.rules.iter().flat_map(|rule| {
            rule.kinds
                .iter()
                .map(|kind| &kind.spans)
                .chain(rule.scene.iter().map(|scene| &scene.spans))
                .chain(rule.tier.iter().flat_map(tier::TierState::failures))
                .chain(
                    rule.moving_counts
                        .iter()
                        .flatten()
                        .map(|moving| &moving.spans),
                )
        })
    }

    /// Whether every frame evaluated by the bounds pass is fully decided.
    fn pattern_bounds_resolved(&self) -> bool {
        !self.unresolved
    }

    fn check_pattern_bounds(&mut self, timestamp: Timestamp) {
        let timeline = self
            .timeline
            .get_or_insert_with(|| Timeline::new(timestamp.time_base));
        timeline.push(timestamp.pts);
        let number = timeline.frames();
        if self.unresolved {
            return;
        }
        self.part_from_pattern_stand_ins();
        let snapshots = self.pattern_bound_snapshots();
        let limits = self.pattern_area_limits();
        let pixels = frame_pixels(self.frame);
        let offered_end = self
            .offered_end
            .filter(|t| t.time_base == timestamp.time_base && t.pts > timestamp.pts)
            .map(|t| i128::from(t.pts));
        let timeline = self
            .timeline
            .as_ref()
            .expect("the newest timestamp was pushed");
        let (result, recycled) = run_pattern_bounds(
            &mut self.patterns,
            &mut self.pattern_staging,
            number,
            timeline,
            offered_end,
            &snapshots,
            &limits,
            pixels,
            &self.bands,
        );
        drop(snapshots);
        for (photometry, plane) in recycled {
            self.photometries[photometry].recycle_bound_plane(plane);
        }
        self.apply_pattern_bounds(number, timestamp, pixels, result);
    }

    /// Configured concurrency limit for asynchronous pattern-bound pre-scans (`0` when inactive).
    pub(super) fn async_pattern_workers(&self) -> usize {
        self.async_pattern
            .as_ref()
            .map_or(0, AsyncPatternBounds::max_concurrent)
    }

    /// How many frames can wait for their pattern bounds (`0` when inactive).
    pub(super) fn pattern_queue(&self) -> usize {
        let frame_bytes = self.default_pattern_frame_bytes();
        self.async_pattern
            .as_ref()
            .map_or(0, |pool| pool.max_frames_for(frame_bytes))
    }

    /// The counts of the scans that served two rule sets at once, until the buffers of the first
    /// pass are released.
    pub(super) fn shared_pattern_scans(&self) -> SharedPatternScans {
        self.async_pattern.as_ref().map_or_else(
            SharedPatternScans::default,
            AsyncPatternBounds::shared_pattern_scans,
        )
    }

    fn distinct_pattern_photometries(&self) -> usize {
        let mut seen = vec![false; self.photometries.len()];
        for stage in &self.patterns {
            seen[stage.key.photometry] = true;
        }
        seen.into_iter().filter(|&used| used).count().max(1)
    }

    /// Luminance bytes retained per queued frame when submitting quantized `i16` planes.
    pub(super) fn quantized_pattern_frame_bytes(&self) -> usize {
        self.frame
            .width
            .saturating_mul(self.frame.height)
            .saturating_mul(self.distinct_pattern_photometries())
            .saturating_mul(core::mem::size_of::<i16>())
    }

    /// Luminance bytes retained per queued frame when submitting exact `u32` planes.
    pub(super) fn exact_pattern_frame_bytes(&self) -> usize {
        self.frame
            .width
            .saturating_mul(self.frame.height)
            .saturating_mul(self.distinct_pattern_photometries())
            .saturating_mul(core::mem::size_of::<u32>())
    }

    /// Expected luminance bytes per queued frame for reporting [`Self::pattern_queue`].
    fn default_pattern_frame_bytes(&self) -> usize {
        let common_sdr = self.limits.is_none()
            && self.before_sdr_numbers.is_none()
            && self.code_values.of_bytes().is_some()
            && self
                .red_detections
                .iter()
                .all(|r| r.test == crate::photometry::RedTest::Own)
            && self.photometries.iter().all(|p| {
                p.saturated_red_in_bt709.is_none()
                    && p.photometer.has_fast_own_8()
                    && p.photometer.table().iter().all(|&v| v < (255_u32 << 16))
            });
        let all6_shape = self.photometries.len() == 2
            && self.detections.len() == 7
            && self.tier_red.len() <= 1
            && !self.rules.iter().any(|rule| rule.other_field);
        let ofcom_shape = self.photometries.len() == 1
            && self.patterns.len() == 1
            && self.detections.len() == 2
            && self.photometries[0].cutoffs.is_empty();
        if common_sdr && (all6_shape || (ofcom_shape && self.batch_takes_compact_bits())) {
            self.quantized_pattern_frame_bytes()
        } else {
            self.exact_pattern_frame_bytes()
        }
    }

    /// Enables asynchronous frame-parallel pattern-bound pre-scans up to `workers` concurrent tasks.
    pub(super) fn enable_async_pattern_bounds(&mut self, workers: usize) {
        if self.patterns.is_empty() {
            return;
        }
        // Pass-1 bound application runs sequentially on the analyzer thread, so pooling 2
        // full-frame maps suffices without retaining 8 x 16.6 MiB idle maps through Pass 1.
        self.map_pool = Arc::new(MapBufferPool::with_cap(2));
        for stage in &mut self.patterns {
            if let Some(det) = stage.detector.as_mut() {
                det.set_bound_map_pool(Arc::clone(&self.map_pool));
            }
        }
        let lum_q_pools = self
            .photometries
            .iter()
            .map(|p| (Arc::clone(&p.lum_q_spares), p.luminance.pixels()))
            .collect();
        let tables = match self.photometries.as_slice() {
            [first, second] => {
                crate::photometry::DualPhotoTables::new(&first.photometer, &second.photometer)
                    .filter(crate::photometry::DualPhotoTables::short_form_fits)
            }
            _ => None,
        };
        self.async_pattern = Some(AsyncPatternBounds::new(
            workers,
            self.frame.width,
            Arc::clone(&self.bands),
            lum_q_pools,
            tables,
        ));
    }

    /// Lets at most `frames` frames wait for their pattern bounds, and at least one.
    pub(super) fn limit_pattern_queue(&mut self, frames: usize) {
        if let Some(pool) = &mut self.async_pattern {
            pool.limit_in_flight(frames.max(1));
        }
    }

    /// Waits for all in-flight asynchronous pattern-bound pre-scans and applies them in order.
    pub(super) fn flush_async_pattern_bounds(&mut self) {
        self.join_async_window();
        self.drain_async_pattern_bounds(true);
    }

    /// Drains ready asynchronous pattern-bound results (`blocking == false`), or blocks until all
    /// submitted frames have been applied in strict frame order (`blocking == true`).
    fn drain_async_pattern_bounds(&mut self, blocking: bool) {
        loop {
            let next = {
                let Some(pool) = self.async_pattern.as_mut() else {
                    return;
                };
                if blocking {
                    pool.take_next_blocking()
                } else {
                    pool.try_take_ready()
                }
            };
            let Some(done) = next else {
                return;
            };
            self.apply_prescanned_pattern_frame(done);
        }
    }

    fn needs_pattern_stand_in_change(&self) -> bool {
        for stage in &self.patterns {
            if let Some(stand_in) = stage.stand_in {
                let stage_critical = stage.key.critical_difference;
                let stand_in_critical = self.patterns[stand_in.index].key.critical_difference;
                let photometry = &self.photometries[stage.key.photometry];
                if stand_in_critical.can_disagree_within(
                    stage_critical,
                    photometry.min_at_or_above(stand_in.cutoff),
                    photometry.video_max_luminance,
                ) {
                    return true;
                }
            }
            if stage.synced_with_peer
                && let Some(peer) = stage.peer
            {
                let stage_critical = stage.key.critical_difference;
                let peer_critical = self.patterns[peer.index].key.critical_difference;
                let photometry = &self.photometries[stage.key.photometry];
                if peer_critical.can_disagree_within(
                    stage_critical,
                    photometry.frame_min_at_or_above(peer.cutoff),
                    photometry.frame_max_luminance,
                ) {
                    return true;
                }
            }
        }
        false
    }

    fn build_prescan_plans(&mut self, snapshots: &[BoundStageSnapshot]) -> Vec<StagePreScanPlan> {
        if !self.patterns.is_empty()
            && snapshots.len() == self.patterns.len()
            && self.patterns.iter().zip(snapshots).all(|(stage, snap)| {
                !stage
                    .key
                    .critical_difference
                    .has_possible_edge(snap.range.0, snap.range.1)
            })
            && let Some(timeline) = self.timeline.as_ref()
            && timeline.frames() > 0
        {
            self.pattern_last_full_ts = Some(timeline.timestamp(timeline.frames()));
        }
        let mut handled = vec![false; self.patterns.len()];
        let mut plans = Vec::with_capacity(self.patterns.len());
        for index in 0..self.patterns.len() {
            if handled[index] {
                continue;
            }
            let snap = &snapshots[index];
            let stage = &self.patterns[index];
            if stage.detector.is_none() || snap.repeated || snap.peer_index.is_some() {
                handled[index] = true;
                continue;
            }
            let paired_follower = ((index + 1)..self.patterns.len()).find(|&other| {
                !handled[other]
                    && self.patterns[other].detector.is_some()
                    && self.patterns[other]
                        .peer
                        .is_some_and(|peer| peer.index == index)
                    && snapshots[other].peer_index.is_none()
                    && !snapshots[other].repeated
                    && snapshots[other].photometry == snap.photometry
                    && self.patterns[other].key.least_pairs == stage.key.least_pairs
            });
            if let Some(follower) = paired_follower {
                let cutoff = self.patterns[follower]
                    .peer
                    .expect("paired follower has a peer")
                    .cutoff;
                plans.push(StagePreScanPlan::Pair {
                    first_idx: index,
                    second_idx: follower,
                    cutoff,
                    crit_a: stage.key.critical_difference,
                    crit_b: self.patterns[follower].key.critical_difference,
                    band: stage.band,
                    least_pairs: stage.key.least_pairs,
                    checkerboards_exempt_a: stage.key.checkerboards_exempt,
                    checkerboards_exempt_b: self.patterns[follower].key.checkerboards_exempt,
                    skip: self.pattern_temporal.skip_masks_pair(index, follower),
                });
                handled[index] = true;
                handled[follower] = true;
            } else {
                plans.push(StagePreScanPlan::Single {
                    stage_idx: index,
                    critical: stage.key.critical_difference,
                    band: stage.band,
                    least_pairs: stage.key.least_pairs,
                    checkerboards_exempt: stage.key.checkerboards_exempt,
                    skip: self.pattern_temporal.skip_masks_single(index),
                });
                handled[index] = true;
            }
        }
        plans
    }

    fn record_prescanned_clean_groups(&mut self, done: &mut PreScanOut) {
        if done.cancelled || self.unresolved {
            return;
        }
        record_clean_groups_into(&mut self.pattern_temporal, &self.patterns, done);
    }

    pub(super) fn drain_completed_pattern_clean_groups(&mut self) {
        if self.unresolved {
            return;
        }
        let Some(pool) = self.async_pattern.as_mut() else {
            return;
        };
        let temporal = &mut self.pattern_temporal;
        let patterns = &self.patterns;
        pool.drain_completed(|done| {
            if !done.cancelled {
                record_clean_groups_into(temporal, patterns, done);
            }
        });
    }

    #[expect(
        clippy::too_many_lines,
        reason = "commits a pre-scanned pattern frame in order, handling sampling checkpoints, ledger backlog, and window advancement"
    )]
    fn apply_prescanned_pattern_frame(&mut self, done: PreScanOut) {
        let PreScanOut {
            number,
            timestamp,
            offered_end,
            snapshots,
            prescanned,
            clean_groups,
            cancelled,
            restart,
            was_sampled,
        } = done;
        if cancelled || self.unresolved {
            for snap in snapshots {
                self.photometries[snap.photometry].recycle_bound_plane(snap.luminance);
            }
            return;
        }
        for (stage_idx, cg_opt) in clean_groups.iter().enumerate() {
            if let Some(cg) = cg_opt {
                self.pattern_temporal.record_clean(number, stage_idx, cg);
            } else if let Some(peer) = snapshots[stage_idx].peer_index
                && let Some(peer_cg) = clean_groups.get(peer).and_then(Option::as_ref)
                && self.patterns[stage_idx].key.least_pairs == self.patterns[peer].key.least_pairs
                && self.patterns[stage_idx].band == self.patterns[peer].band
            {
                self.pattern_temporal
                    .record_clean(number, stage_idx, peer_cg);
            }
        }
        let limits = self.pattern_area_limits();
        let pixels = frame_pixels(self.frame);
        let timeline = self
            .timeline
            .as_ref()
            .expect("timeline holds every submitted frame");
        let can_probe = self
            .ledger
            .as_ref()
            .is_some_and(|ledger| ledger.worth_probing(number))
            && self
                .rules
                .iter()
                .filter_map(|r| r.rule_set.pattern)
                .all(|p| {
                    p.changing_pairs == 6 && !p.stationary_area.is_exceeded(pixels * 2 / 5, pixels)
                });
        let prev_unverified = self.ledger.as_ref().map_or(0, |l| l.last_unverified_mask);
        let unverified_mask = compute_unverified_dropped_mask(
            was_sampled,
            &prescanned,
            &snapshots,
            &self.patterns,
            prev_unverified,
        );
        let prescanned_presence =
            prescanned_proven_presence_mask(&prescanned, &snapshots, &self.patterns);
        let mut scratch_pool = self
            .ledger
            .as_deref_mut()
            .map_or_default(|l| core::mem::take(&mut l.bound_scratches));
        let aux_owner = self.patterns.iter().position(|s| s.detector.is_some());
        let mut staging_aux = aux_owner.map_or_else(Box::<Staging>::default, |idx| {
            let det = self.patterns[idx]
                .detector
                .as_mut()
                .expect("aux_owner has detector");
            let mut replay = det.take_replay_scratch();
            let st = replay.take_staging();
            det.put_replay_scratch(replay);
            st
        });
        let (mut result, recycled) = apply_prescanned_bounds(
            can_probe,
            &mut self.patterns,
            &mut self.pattern_staging,
            Some(&mut staging_aux),
            &mut scratch_pool,
            number,
            timeline,
            offered_end,
            &snapshots,
            prescanned,
            &limits,
            pixels,
            &self.bands,
        );
        drop_idle_chains(
            [&mut self.pattern_staging, &mut staging_aux],
            1,
            &self.bands,
        );
        if let Some(idx) = aux_owner
            && let Some(det) = self.patterns[idx].detector.as_mut()
        {
            let mut replay = det.take_replay_scratch();
            replay.put_staging(staging_aux);
            det.put_replay_scratch(replay);
        }
        let mut extra_recycled = Vec::new();
        if let Some(ledger) = self.ledger.as_deref_mut() {
            extra_recycled = verify_and_update_sampled_dropped(
                number,
                was_sampled,
                unverified_mask,
                &mut result,
                &snapshots,
                &self.patterns,
                &mut self.pattern_need_clean_checkpoint,
                ledger,
                &mut scratch_pool,
                &self.bands,
                &limits,
                pixels,
            );
            ledger.bound_scratches = scratch_pool;
        }
        self.note_restart(
            number,
            &snapshots,
            result.is_some(),
            restart,
            prescanned_presence,
        );
        for snap in snapshots {
            self.photometries[snap.photometry].recycle_bound_plane(snap.luminance);
        }
        for (photometry, plane) in recycled.into_iter().chain(extra_recycled) {
            self.photometries[photometry].recycle_bound_plane(plane);
        }
        self.apply_pattern_bounds(number, timestamp, pixels, result);
        if let (Some(pool), Some(ledger)) = (&self.async_pattern, &self.ledger) {
            pool.detailed(ledger.detailed_run());
        }
        if self.unresolved
            && let Some(pool) = &self.async_pattern
        {
            pool.cancel();
        }
    }

    fn pattern_can_probe_rules(&self) -> bool {
        let pixels = frame_pixels(self.frame);
        self.rules
            .iter()
            .filter_map(|r| r.rule_set.pattern)
            .all(|p| {
                p.changing_pairs == 6 && !p.stationary_area.is_exceeded(pixels * 2 / 5, pixels)
            })
    }
}

/// Bitmask of pattern stages (`0..8`) whose `Dropped` count on this frame was not certified
/// because `was_sampled == true` returned `PreScanned::UnderCovered` (or reused one via
/// `peer_index`, `stand_in`, or `repeated`). `prev_unverified_mask` also marks the stages whose
/// count on the previous frame was certified later, while the detector kept the bound from before.
fn compute_unverified_dropped_mask(
    was_sampled: bool,
    prescanned: &[Option<crate::pattern::PreScanned>],
    snapshots: &[BoundStageSnapshot],
    patterns: &[PatternStage],
    prev_unverified_mask: u8,
) -> u8 {
    if !was_sampled && prev_unverified_mask == 0 {
        return 0;
    }
    let mut mask = 0_u8;
    for i in 0..patterns.len().min(8) {
        let unverified = match prescanned.get(i).and_then(Option::as_ref) {
            Some(crate::pattern::PreScanned::UnderCovered {
                unsampled_exact, ..
            }) => was_sampled && !*unsampled_exact,
            Some(_) => false,
            None => {
                if let Some(si) = patterns[i].stand_in {
                    ((mask >> si.index) & 1) != 0
                } else if let Some(p) = snapshots[i].peer_index {
                    ((mask >> p) & 1) != 0
                } else if snapshots[i].repeated {
                    ((prev_unverified_mask >> i) & 1) != 0
                } else {
                    false
                }
            }
        };
        if unverified {
            mask |= 1_u8 << i;
        }
    }
    mask
}

/// Extracts all proven per-stage presence bits (2 bits per stage: `1` = proven empty,
/// `2` = proven non-empty, `0` = unknown) from Pass-1 `prescanned` results and frame luminance
/// ranges before `prescanned` is consumed.
///
/// Soundness: `PreScanned::UnderCovered(None)` and `PreScanned::Unresolved(None)` are NEVER
/// marked empty (sub-area patterns such as 10% stripes still feed `Motion`/`Stillness`).
/// Only proven-zero variants (`Empty`, `MappedZero`, `UnderCovered(Some(false))`,
/// `Unresolved(Some(false))`, or `!has_possible_edge`) record an empty bit (`1`).
fn prescanned_proven_presence_mask(
    prescanned: &[Option<crate::pattern::PreScanned>],
    snapshots: &[BoundStageSnapshot],
    patterns: &[PatternStage],
) -> u16 {
    let mut mask = 0_u16;
    let count = patterns.len().min(8);
    for (i, stage) in patterns.iter().take(count).enumerate() {
        let known = prescanned
            .get(i)
            .and_then(Option::as_ref)
            .and_then(crate::pattern::PreScanned::known_mapped)
            .or_else(|| {
                snapshots.get(i).and_then(|snap| {
                    (!stage
                        .key
                        .critical_difference
                        .has_possible_edge(snap.range.0, snap.range.1))
                    .then_some(false)
                })
            });
        if let Some(mapped) = known {
            mask |= (1 + u16::from(mapped)) << (i * 2);
        }
    }
    for (i, stage) in patterns.iter().take(count).enumerate() {
        if ((mask >> (i * 2)) & 3) != 0 || prescanned.get(i).and_then(Option::as_ref).is_some() {
            continue;
        }
        let src = if let Some(si) = stage.stand_in {
            Some(si.index)
        } else {
            snapshots.get(i).and_then(|s| s.peer_index)
        };
        if let Some(p) = src
            && p < 8
        {
            let bits = (mask >> (p * 2)) & 3;
            if bits != 0 {
                mask |= bits << (i * 2);
            }
        }
    }
    mask
}

#[derive(Clone, Copy, PartialEq)]
struct ExactDroppedKey {
    plane: crate::pattern::PlaneId,
    critical: crate::rule_set::CriticalDifference,
    band: crate::pattern::Band,
    least_pairs: u8,
    checkerboards_exempt: bool,
}

struct ExactDroppedReq<'a> {
    key: ExactDroppedKey,
    luminance: &'a crate::pattern::BoundPlane,
    block_ranges: &'a [(u32, u32)],
    range: (u32, u32),
}

/// Evaluates `exact_dropped_for_stage` over `reqs`, deduplicating identical `(plane, stage params)`
/// keys, reusing pooled `PreScanScratch` instances, and running distinct keys in parallel across
/// `bands`.
#[expect(
    clippy::too_many_lines,
    reason = "deduplicates exact dropped requests and evaluates them across a bounded scratch pool"
)]
fn eval_exact_dropped_batch(
    reqs: &[ExactDroppedReq<'_>],
    width: usize,
    local_bands: &Bands,
    batch_bands: Option<(&Bands, usize)>,
    scratch_pool: &mut Vec<crate::pattern::PreScanScratch>,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> Vec<crate::pattern::Dropped> {
    const MAX_BOUND_SCRATCHES: usize = 2;
    const MAX_EXACT_CONCURRENT: usize = 4;
    if reqs.is_empty() {
        return Vec::new();
    }
    let mut unique_indices: Vec<usize> = Vec::with_capacity(reqs.len());
    let mut req_to_unique: Vec<usize> = Vec::with_capacity(reqs.len());
    for (idx, req) in reqs.iter().enumerate() {
        if let Some(pos) = unique_indices.iter().position(|&u| reqs[u].key == req.key) {
            req_to_unique.push(pos);
        } else {
            req_to_unique.push(unique_indices.len());
            unique_indices.push(idx);
        }
    }
    let run_bands = batch_bands
        .filter(|&(bb, min_items)| !bb.is_single_threaded() && unique_indices.len() >= min_items)
        .map(|(bb, _)| bb)
        .or_else(|| {
            (!local_bands.is_single_threaded() && unique_indices.len() >= 2).then_some(local_bands)
        });
    let unique_results: Vec<crate::pattern::Dropped> = if let Some(par_bands) = run_bands {
        struct ScratchGuard<'a> {
            pool: &'a std::sync::Mutex<Vec<crate::pattern::PreScanScratch>>,
            scratch: Option<crate::pattern::PreScanScratch>,
        }
        impl Drop for ScratchGuard<'_> {
            fn drop(&mut self) {
                if let Some(mut sc) = self.scratch.take() {
                    sc.trim_cold();
                    let mut guard = self
                        .pool
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if guard.len() < MAX_EXACT_CONCURRENT {
                        guard.push(sc);
                    }
                }
            }
        }
        let pool_mtx = std::sync::Mutex::new(core::mem::take(scratch_pool));
        let mut out = Vec::with_capacity(unique_indices.len());
        for chunk in unique_indices.chunks(MAX_EXACT_CONCURRENT) {
            let chunk_out = par_bands.run(chunk.to_vec(), |i| {
                let req = &reqs[i];
                let checked_out = pool_mtx
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .pop()
                    .unwrap_or_default();
                let mut guard = ScratchGuard {
                    pool: &pool_mtx,
                    scratch: Some(checked_out),
                };
                let per_item_bands = Bands::new(width);
                crate::pattern::exact_dropped_for_stage(
                    req.luminance,
                    width,
                    req.key.critical,
                    &req.key.band,
                    req.key.least_pairs,
                    req.key.checkerboards_exempt,
                    req.block_ranges,
                    req.range,
                    &per_item_bands,
                    guard.scratch.as_mut().expect("checked out"),
                    exceeds,
                )
            });
            out.extend(chunk_out);
        }
        let mut returned = pool_mtx
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        returned.truncate(MAX_BOUND_SCRATCHES);
        for sc in &mut returned {
            sc.trim_for_idle_ledger();
        }
        *scratch_pool = returned;
        out
    } else {
        let mut scratch = scratch_pool.pop().unwrap_or_default();
        let out = unique_indices
            .into_iter()
            .map(|i| {
                let req = &reqs[i];
                crate::pattern::exact_dropped_for_stage(
                    req.luminance,
                    width,
                    req.key.critical,
                    &req.key.band,
                    req.key.least_pairs,
                    req.key.checkerboards_exempt,
                    req.block_ranges,
                    req.range,
                    local_bands,
                    &mut scratch,
                    exceeds,
                )
            })
            .collect();
        scratch.trim_for_idle_ledger();
        if scratch_pool.len() < MAX_BOUND_SCRATCHES {
            scratch_pool.push(scratch);
        }
        out
    };
    req_to_unique
        .into_iter()
        .map(|u| unique_results[u])
        .collect()
}

/// Maintains 100% bit-exact `UncountedPattern` (`Dropped`) warnings under Sampled-Line Coherence
/// without escalating `dropped.either > limit` frames to full detailed replay.
///
/// Frames between unsampled checkpoints (`< min(time_on_screen)`) are briefly retained in
/// `ledger.sampled_pending`. When the next checkpoint is clean (`!exceeds(dropped.either)` on
/// all stages), all pending sampled frames are immediately released with zero extra work.
/// Only when a checkpoint (or any frame) sees `exceeds(dropped.either)` or `result.is_none()`
/// are the `<= 11` preceding unverified sampled frames walked backwards with stateless
/// `exact_dropped_for_stage` until `!exceeds(d.either)`, patching `ledger.backlog` in place.
///
/// Soundness vs submission-side hysteresis separation:
/// - `ledger.in_dropped_span` enforces the EXACT consumption-side invariant: after any
///   `triggers_retro` frame, EVERY subsequent completed frame (even if already submitted with
///   `was_sampled == true`) is inline-verified with `eval_exact_dropped_batch` until a clean
///   (`!triggers_retro`) frame completes and establishes an exact clean checkpoint.
///   So are the unverified stages of the frame that opens the span.
/// - The exact count corrects the frame in the ledger, not the bound that the detector keeps. A
///   frame that repeats the picture gets that bound, so it takes the exact count of the frame
///   before from `ledger.exact_dropped`.
/// - `pattern_need_clean_checkpoint` is purely a submission-side performance heuristic (disabling
///   sampling + enabling `prefer_direct_compact` for future submissions ~144–192 frames ahead).
///   Gating it to `ledger.consecutive_retro >= 3` prevents a transient 1–2 frame spike from
///   flooding the async pipeline with ~192 unsampled frames while preserving 100% bit-exact
///   `UncountedPattern` verdicts via `ledger.in_dropped_span`.
#[expect(
    clippy::too_many_arguments,
    reason = "frame metadata, sampled state, pattern stages, ledger, scratch pool, bands and area limits"
)]
fn verify_and_update_sampled_dropped(
    number: u32,
    was_sampled: bool,
    unverified_mask: u8,
    result: &mut Option<Vec<(crate::pattern::Dropped, u64, u64)>>,
    snapshots: &[BoundStageSnapshot],
    patterns: &[PatternStage],
    pattern_need_clean_checkpoint: &mut bool,
    ledger: &mut replay::Ledger,
    scratch_pool: &mut Vec<crate::pattern::PreScanScratch>,
    bands: &Bands,
    limits: &[crate::rule_set::AreaLimit],
    pixels: u64,
) -> Vec<(usize, crate::pattern::BoundPlane)> {
    verify_and_update_sampled_dropped_with_bands(
        number,
        was_sampled,
        unverified_mask,
        result,
        snapshots,
        patterns,
        pattern_need_clean_checkpoint,
        ledger,
        scratch_pool,
        bands,
        None,
        limits,
        pixels,
    )
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "frame metadata, sampled state, pattern stages, ledger, scratch pool, local/batch bands and area limits"
)]
fn verify_and_update_sampled_dropped_with_bands(
    number: u32,
    was_sampled: bool,
    mut unverified_mask: u8,
    result: &mut Option<Vec<(crate::pattern::Dropped, u64, u64)>>,
    snapshots: &[BoundStageSnapshot],
    patterns: &[PatternStage],
    pattern_need_clean_checkpoint: &mut bool,
    ledger: &mut replay::Ledger,
    scratch_pool: &mut Vec<crate::pattern::PreScanScratch>,
    local_bands: &Bands,
    batch_bands: Option<(&Bands, usize)>,
    limits: &[crate::rule_set::AreaLimit],
    pixels: u64,
) -> Vec<(usize, crate::pattern::BoundPlane)> {
    const SUBMISSION_HYSTERESIS_FRAMES: u32 = 3;

    let exceeds = |count: u64| limits.iter().any(|area| area.is_exceeded(count, pixels));
    let width = local_bands.width();
    let of_previous = core::mem::take(&mut ledger.exact_dropped);

    let over_a_limit = |bounds: &[(crate::pattern::Dropped, u64, u64)]| {
        bounds.iter().any(|(dropped, _, _)| exceeds(dropped.either))
    };

    // If this frame is an unsampled checkpoint (that repeated an unverified sampled frame) OR
    // we are already inside a dropped/inconclusive span OR another stage opens one here, verify its
    // own unverified stages inline so it stays certified without ever being poisoned to `None`.
    if (!was_sampled || ledger.in_dropped_span || result.as_deref().is_some_and(over_a_limit))
        && unverified_mask != 0
        && let Some(bounds) = result.as_mut()
    {
        let mut stage_indices: Vec<usize> = Vec::new();
        let mut reqs: Vec<ExactDroppedReq<'_>> = Vec::new();
        for (s, stage) in patterns.iter().enumerate().take(8) {
            if ((unverified_mask >> s) & 1) != 0 {
                let snap = &snapshots[s];
                if snap.repeated
                    && let Some(dropped) = of_previous[s]
                {
                    bounds[s].0 = dropped;
                    ledger.exact_dropped[s] = Some(dropped);
                    continue;
                }
                stage_indices.push(s);
                reqs.push(ExactDroppedReq {
                    key: ExactDroppedKey {
                        plane: snap.luminance.id(),
                        critical: stage.key.critical_difference,
                        band: stage.band,
                        least_pairs: stage.key.least_pairs,
                        checkerboards_exempt: stage.key.checkerboards_exempt,
                    },
                    luminance: &snap.luminance,
                    block_ranges: &snap.block_ranges,
                    range: snap.range,
                });
            }
        }
        let dropped = eval_exact_dropped_batch(
            &reqs,
            width,
            local_bands,
            batch_bands,
            scratch_pool,
            &exceeds,
        );
        for (s, d) in stage_indices.into_iter().zip(dropped) {
            bounds[s].0 = d;
            ledger.exact_dropped[s] = Some(d);
        }
        unverified_mask = 0;
    }
    // The detector keeps the bound from before the exact count, and a repeat of the picture takes
    // it over. So the repeat stays unverified where that bound hides pixels over a limit. The bound
    // itself stays as it is, because it also says how the frame was proved, and peers copy that.
    let hidden = (0..)
        .zip(&ledger.exact_dropped)
        .filter(|(_, dropped)| dropped.is_some_and(|dropped| exceeds(dropped.either)))
        .fold(unverified_mask, |mask, (s, _)| mask | 1_u8 << s);

    let triggers_retro = result.as_deref().is_none_or(over_a_limit);

    if !was_sampled || unverified_mask == 0 || triggers_retro || ledger.in_dropped_span {
        if triggers_retro {
            ledger.in_dropped_span = true;
            ledger.consecutive_retro = ledger.consecutive_retro.saturating_add(1);
            if ledger.consecutive_retro >= SUBMISSION_HYSTERESIS_FRAMES {
                *pattern_need_clean_checkpoint = true;
            }
            let mut retro_stages: u8 = if let Some(bounds) = result.as_ref() {
                let mut m = 0_u8;
                for (s, &(d, _, _)) in bounds.iter().enumerate().take(8) {
                    if exceeds(d.either) {
                        m |= 1_u8 << s;
                    }
                }
                m
            } else {
                u8::try_from((1_u16 << patterns.len().min(8)) - 1).unwrap_or(u8::MAX)
            };
            // Hybrid retroactive verification:
            // 1. Check the newest pending frame first (in parallel across its unique stages) so a
            //    transient spike starting on `number` stops immediately with zero wasted work.
            // 2. If any stage still exceeds, batch all remaining `(pending_frame, stage)` requests
            //    into one deduplicated parallel `bands.run` wave and apply patches in exact
            //    reverse order stopping each stage at its first `!exceeds(d.either)`.
            let mut patches: Vec<(u32, usize, crate::pattern::Dropped)> = Vec::new();
            let pending_len = ledger.sampled_pending.len();
            if retro_stages != 0 && pending_len > 0 {
                let newest_idx = pending_len - 1;
                {
                    let pending = &ledger.sampled_pending[newest_idx];
                    let mut job_stages: Vec<usize> = Vec::new();
                    let mut reqs: Vec<ExactDroppedReq<'_>> = Vec::new();
                    for (s, stage) in patterns.iter().enumerate().take(8) {
                        if ((retro_stages >> s) & 1) == 0 {
                            continue;
                        }
                        if ((pending.unverified_mask >> s) & 1) != 0 {
                            if let Some((_, lum, blocks, range)) =
                                pending.stages.get(s).and_then(Option::as_ref)
                            {
                                job_stages.push(s);
                                reqs.push(ExactDroppedReq {
                                    key: ExactDroppedKey {
                                        plane: lum.id(),
                                        critical: stage.key.critical_difference,
                                        band: stage.band,
                                        least_pairs: stage.key.least_pairs,
                                        checkerboards_exempt: stage.key.checkerboards_exempt,
                                    },
                                    luminance: lum,
                                    block_ranges: blocks,
                                    range: *range,
                                });
                            }
                        } else if !exceeds(ledger.stored_dropped_either(pending.number, s)) {
                            retro_stages &= !(1_u8 << s);
                        }
                    }
                    let dropped = eval_exact_dropped_batch(
                        &reqs,
                        width,
                        local_bands,
                        batch_bands,
                        scratch_pool,
                        &exceeds,
                    );
                    let num = pending.number;
                    for (s, d) in job_stages.into_iter().zip(dropped) {
                        patches.push((num, s, d));
                        if !exceeds(d.either) {
                            retro_stages &= !(1_u8 << s);
                        }
                    }
                }
                if retro_stages != 0 && pending_len > 1 {
                    let mut active_scan_mask = retro_stages;
                    let mut job_meta: Vec<(usize, usize)> = Vec::new();
                    let mut reqs: Vec<ExactDroppedReq<'_>> = Vec::new();
                    for idx in (0..newest_idx).rev() {
                        if active_scan_mask == 0 {
                            break;
                        }
                        let pending = &ledger.sampled_pending[idx];
                        for (s, stage) in patterns.iter().enumerate().take(8) {
                            if ((active_scan_mask >> s) & 1) == 0 {
                                continue;
                            }
                            if ((pending.unverified_mask >> s) & 1) != 0 {
                                if let Some((_, lum, blocks, range)) =
                                    pending.stages.get(s).and_then(Option::as_ref)
                                {
                                    job_meta.push((idx, s));
                                    reqs.push(ExactDroppedReq {
                                        key: ExactDroppedKey {
                                            plane: lum.id(),
                                            critical: stage.key.critical_difference,
                                            band: stage.band,
                                            least_pairs: stage.key.least_pairs,
                                            checkerboards_exempt: stage.key.checkerboards_exempt,
                                        },
                                        luminance: lum,
                                        block_ranges: blocks,
                                        range: *range,
                                    });
                                }
                            } else if !exceeds(ledger.stored_dropped_either(pending.number, s)) {
                                active_scan_mask &= !(1_u8 << s);
                            }
                        }
                    }
                    let dropped = eval_exact_dropped_batch(
                        &reqs,
                        width,
                        local_bands,
                        batch_bands,
                        scratch_pool,
                        &exceeds,
                    );
                    let mut computed: Vec<[Option<crate::pattern::Dropped>; 8]> =
                        vec![[None; 8]; newest_idx];
                    for ((idx, s), d) in job_meta.into_iter().zip(dropped) {
                        computed[idx][s] = Some(d);
                    }
                    for idx in (0..newest_idx).rev() {
                        if retro_stages == 0 {
                            break;
                        }
                        let pending = &ledger.sampled_pending[idx];
                        for (s, comp_opt) in
                            computed[idx].iter().enumerate().take(patterns.len().min(8))
                        {
                            if ((retro_stages >> s) & 1) == 0 {
                                continue;
                            }
                            if ((pending.unverified_mask >> s) & 1) != 0 {
                                if let Some(d) = *comp_opt {
                                    patches.push((pending.number, s, d));
                                    if !exceeds(d.either) {
                                        retro_stages &= !(1_u8 << s);
                                    }
                                }
                            } else if !exceeds(ledger.stored_dropped_either(pending.number, s)) {
                                retro_stages &= !(1_u8 << s);
                            }
                        }
                    }
                }
            }
            for (n, s, d) in patches {
                ledger.patch_dropped(n, s, d);
            }
        } else {
            // Clean unsampled (or inline-verified) frame ends any dropped/inconclusive span.
            ledger.in_dropped_span = false;
            ledger.consecutive_retro = 0;
            *pattern_need_clean_checkpoint = false;
        }
        ledger.last_unverified_mask = hidden;
        return ledger.flush_sampled_pending();
    }

    // Fast sampled frame (`was_sampled && !triggers_retro && !ledger.in_dropped_span`):
    // retain luminance planes ONLY for stages with `unverified_mask` bit set.
    if unverified_mask != 0 {
        let stages = (0..patterns.len().min(8))
            .map(|s| {
                if ((unverified_mask >> s) & 1) != 0 {
                    let snap = &snapshots[s];
                    Some((
                        snap.photometry,
                        snap.luminance.clone(),
                        Arc::clone(&snap.block_ranges),
                        snap.range,
                    ))
                } else {
                    None
                }
            })
            .collect();
        ledger.sampled_pending.push_back(replay::PendingSampled {
            number,
            unverified_mask,
            stages,
        });
    }
    ledger.last_unverified_mask = unverified_mask;
    Vec::new()
}

/// Applies pre-scanned pattern outputs on disjoint [`Analyzer`] fields so the heavy
/// `apply_prescanned_bounds` + `note_restart_parts` + `ledger.hold` work overlaps
/// Phase 1b and next-batch Phase 1 inside `bands.join`. Returns recycled luminance planes
/// to return to `self.photometries` after `bands.join`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "disjoint Analyzer fields for concurrent pattern bound commit inside bands.join"
)]
fn apply_prescanned_pattern_parts(
    ready: Vec<PreScanOut>,
    patterns: &mut [PatternStage],
    pattern_staging: &mut Staging,
    pattern_need_clean_checkpoint: &mut bool,
    ledger: &mut replay::Ledger,
    timeline: &Timeline,
    format: FrameFormat,
    frame: FrameSize,
    gate: Gate,
    bands: &Bands,
    limits: &[crate::rule_set::AreaLimit],
    can_probe_rules: bool,
) -> Vec<(usize, crate::pattern::BoundPlane)> {
    let pixels = frame_pixels(frame);
    let mut to_recycle: Vec<(usize, crate::pattern::BoundPlane)> = Vec::new();
    let mut recycled_stage: Vec<crate::pattern::BoundPlane> = Vec::new();
    let aux_owner = patterns.iter().position(|s| s.detector.is_some());
    let mut staging_aux = aux_owner.map_or_else(Box::<Staging>::default, |idx| {
        let det = patterns[idx]
            .detector
            .as_mut()
            .expect("aux_owner has detector");
        let mut replay = det.take_replay_scratch();
        let st = replay.take_staging();
        det.put_replay_scratch(replay);
        st
    });
    let mut scratch_pool = core::mem::take(&mut ledger.bound_scratches);
    let frames = ready.len();
    for done in ready {
        let PreScanOut {
            number,
            timestamp,
            offered_end,
            snapshots,
            prescanned,
            cancelled,
            restart,
            was_sampled,
            ..
        } = done;
        if cancelled {
            for snap in snapshots {
                to_recycle.push((snap.photometry, snap.luminance));
            }
            continue;
        }
        let unverified_mask = compute_unverified_dropped_mask(
            was_sampled,
            &prescanned,
            &snapshots,
            patterns,
            ledger.last_unverified_mask,
        );
        let prescanned_presence =
            prescanned_proven_presence_mask(&prescanned, &snapshots, patterns);
        let can_probe = can_probe_rules && ledger.worth_probing(number);
        let mut result = apply_prescanned_bounds_into(
            can_probe,
            patterns,
            pattern_staging,
            Some(&mut staging_aux),
            &mut scratch_pool,
            &mut recycled_stage,
            &mut to_recycle,
            number,
            timeline,
            offered_end,
            &snapshots,
            prescanned,
            limits,
            pixels,
            bands,
            None,
        );
        let extra_recycled = verify_and_update_sampled_dropped_with_bands(
            number,
            was_sampled,
            unverified_mask,
            &mut result,
            &snapshots,
            patterns,
            pattern_need_clean_checkpoint,
            ledger,
            &mut scratch_pool,
            bands,
            None,
            limits,
            pixels,
        );
        replay::note_restart_parts(
            ledger,
            timeline,
            patterns,
            format,
            bands,
            number,
            &snapshots,
            result.is_some(),
            restart,
            prescanned_presence,
        );
        for snap in snapshots {
            to_recycle.push((snap.photometry, snap.luminance));
        }
        to_recycle.extend(extra_recycled);
        let reported = gate.reports(FrameTime {
            frame: gate.position(number),
            timestamp,
        });
        ledger.hold(number, reported, result);
    }
    drop_idle_chains([pattern_staging, &mut staging_aux], frames, bands);
    if let Some(idx) = aux_owner
        && let Some(det) = patterns[idx].detector.as_mut()
    {
        let mut replay = det.take_replay_scratch();
        replay.put_staging(staging_aux);
        det.put_replay_scratch(replay);
    }
    ledger.bound_scratches = scratch_pool;
    to_recycle
}

impl Analyzer {
    /// Runs Flash detection/admission/counting concurrently with `check_pattern_bounds`
    /// on the shared thread pool, or via the asynchronous frame-parallel pattern workers
    /// when configured, then applies both results in deterministic order.
    #[expect(
        clippy::too_many_lines,
        reason = "takes the pattern stages, runs the flash steps beside the pattern bounds, inline or on the asynchronous workers, and applies both in frame order; the two paths share the taken stages and the timeline"
    )]
    fn analyse_flash_and_bounds(&mut self, number: FrameNumber, at: FrameTime, need_detect: bool) {
        let timestamp = at.timestamp;
        let timeline = self
            .timeline
            .get_or_insert_with(|| Timeline::new(timestamp.time_base));
        timeline.push(timestamp.pts);
        let pattern_number = timeline.frames();
        if self.unresolved {
            if let Some(pool) = &self.async_pattern {
                pool.cancel();
            }
            if need_detect {
                self.detect_transitions(number);
            }
            self.track_scene_changes(number, at);
            self.admit_and_count_with_extra_lazy(number, at);
            return;
        }
        if self.async_pattern.is_some() {
            if self.needs_pattern_stand_in_change() {
                self.flush_async_pattern_bounds();
                if self.unresolved {
                    if need_detect {
                        self.detect_transitions(number);
                    }
                    self.track_scene_changes(number, at);
                    self.admit_and_count_with_extra_lazy(number, at);
                    return;
                }
                self.part_from_pattern_stand_ins();
            }
            // Enforce bounded in-flight memory before submitting another exact-plane frame.
            let frame_bytes = self.exact_pattern_frame_bytes();
            while self
                .async_pattern
                .as_ref()
                .is_some_and(|pool| pool.is_full_for(frame_bytes))
            {
                let next = self
                    .async_pattern
                    .as_mut()
                    .and_then(AsyncPatternBounds::take_next_blocking);
                let Some(done) = next else {
                    break;
                };
                self.apply_prescanned_pattern_frame(done);
                if self.unresolved {
                    if need_detect {
                        self.detect_transitions(number);
                    }
                    self.track_scene_changes(number, at);
                    self.admit_and_count_with_extra_lazy(number, at);
                    return;
                }
            }
            let snapshots = self.pattern_bound_snapshots();
            self.drain_completed_pattern_clean_groups();
            self.pattern_temporal
                .mark_all_changed_unless_repeat(pattern_number, self.same_code_values_as_before);
            let plans = self.build_prescan_plans(&snapshots);
            let limits: Arc<[crate::rule_set::AreaLimit]> = self.pattern_area_limits().into();
            let pixels = frame_pixels(self.frame);
            let offered_end = self
                .offered_end
                .filter(|t| t.time_base == timestamp.time_base && t.pts > timestamp.pts)
                .map(|t| i128::from(t.pts));
            let restart = self.restart_after_newest();
            let needs_empty_proof = restart.is_some();
            if let Some(pool) = self.async_pattern.as_mut() {
                pool.submit(PreScanJob {
                    number: pattern_number,
                    timestamp,
                    offered_end,
                    snapshots,
                    plans,
                    limits,
                    pixels,
                    restart,
                    needs_empty_proof,
                    allow_sampled: false,
                    prefer_direct_compact: false,
                });
            }
            if need_detect {
                self.detect_transitions(number);
            }
            self.track_scene_changes(number, at);
            self.admit_and_count_with_extra_lazy(number, at);
            self.drain_async_pattern_bounds(false);
            return;
        }
        self.part_from_pattern_stand_ins();
        let snapshots = self.pattern_bound_snapshots();
        let limits = self.pattern_area_limits();
        let pixels = frame_pixels(self.frame);
        let offered_end = self
            .offered_end
            .filter(|t| t.time_base == timestamp.time_base && t.pts > timestamp.pts)
            .map(|t| i128::from(t.pts));
        let mut patterns = core::mem::take(&mut self.patterns);
        let mut pattern_staging = core::mem::take(&mut self.pattern_staging);
        let timeline = self
            .timeline
            .take()
            .expect("the newest timestamp was pushed");
        let bands = Arc::clone(&self.bands);
        let ((), (result, recycled)) = bands.join(
            || {
                if need_detect {
                    self.detect_transitions(number);
                }
                self.track_scene_changes(number, at);
                self.admit_and_count_with_extra_lazy(number, at);
            },
            || {
                run_pattern_bounds(
                    &mut patterns,
                    &mut pattern_staging,
                    pattern_number,
                    &timeline,
                    offered_end,
                    &snapshots,
                    &limits,
                    pixels,
                    &bands,
                )
            },
        );
        self.patterns = patterns;
        self.pattern_staging = pattern_staging;
        self.timeline = Some(timeline);
        drop(snapshots);
        for (photometry, plane) in recycled {
            self.photometries[photometry].recycle_bound_plane(plane);
        }
        self.apply_pattern_bounds(pattern_number, timestamp, pixels, result);
    }

    fn pattern_area_limits(&self) -> Vec<crate::rule_set::AreaLimit> {
        self.rules
            .iter()
            .filter_map(|r| r.rule_set.pattern)
            .flat_map(|p| [p.stationary_area, p.changing_area])
            .collect()
    }

    fn min_pattern_time_on_screen(&self) -> Option<crate::rule_set::Interval> {
        self.rules
            .iter()
            .filter_map(|r| r.rule_set.pattern.map(|p| p.time_on_screen))
            .min_by(|a, b| {
                (u64::from(a.numerator()) * u64::from(b.denominator()))
                    .cmp(&(u64::from(b.numerator()) * u64::from(a.denominator())))
            })
    }

    fn should_sample_pattern_with_override(
        &mut self,
        ts: Timestamp,
        next: Option<Timestamp>,
        force_unsampled: bool,
    ) -> bool {
        let Some(limit) = self.min_pattern_time_on_screen() else {
            return false;
        };
        if force_unsampled
            || self.ledger.is_none()
            || self.patterns.len() > 8
            || self.pattern_need_clean_checkpoint
            || self.pattern_last_full_ts == Some(ts)
        {
            self.pattern_last_full_ts = Some(ts);
            return false;
        }
        let can_sample = next.is_some_and(|next_ts| {
            self.pattern_last_full_ts.is_some_and(|prev_ts| {
                prev_ts.time_base == next_ts.time_base
                    && next_ts.pts > prev_ts.pts
                    && (i128::from(next_ts.pts) - i128::from(prev_ts.pts))
                        * i128::from(prev_ts.time_base.numerator())
                        * i128::from(limit.denominator())
                        < i128::from(limit.numerator())
                            * i128::from(prev_ts.time_base.denominator())
            })
        });
        if !can_sample {
            self.pattern_last_full_ts = Some(ts);
        }
        can_sample
    }

    fn pattern_bound_snapshots(&self) -> Vec<BoundStageSnapshot> {
        self.patterns
            .iter()
            .map(|stage| {
                let photo = &self.photometries[stage.key.photometry];
                let peer_agrees = stage.peer.is_some_and(|peer| {
                    let peer_stage = &self.patterns[peer.index];
                    !peer_stage.key.critical_difference.can_disagree_within(
                        stage.key.critical_difference,
                        photo.frame_min_at_or_above(peer.cutoff),
                        photo.frame_max_luminance,
                    )
                });
                BoundStageSnapshot {
                    photometry: stage.key.photometry,
                    luminance: crate::pattern::BoundPlane::Exact(
                        photo
                            .luminance
                            .now_arc()
                            .expect("current frame luminance exists"),
                    ),
                    block_ranges: Arc::clone(&photo.block_ranges),
                    range: (photo.frame_min_luminance, photo.frame_max_luminance),
                    repeated: photo.same_luminance_as_before,
                    peer_index: peer_agrees
                        .then(|| stage.peer.expect("peer_agrees implies peer").index),
                }
            })
            .collect()
    }

    fn apply_pattern_bounds(
        &mut self,
        number: u32,
        timestamp: Timestamp,
        pixels: u64,
        result: Option<Vec<(crate::pattern::Dropped, u64, u64)>>,
    ) {
        let reported = self.gate.reports(FrameTime {
            frame: self.gate.position(number),
            timestamp,
        });
        if let Some(ledger) = self.ledger.as_deref_mut() {
            ledger.hold(number, reported, result);
            self.drain_ledger();
        } else if let Some(bounds) = result {
            track_bounds(&mut self.rules, number, reported, pixels, &bounds);
        } else {
            self.unresolved = true;
        }
    }

    /// Chooses which stages this worker measures.
    fn measure_part(&mut self, pass: MeasurementPass) {
        self.pass = pass;
        if pass.uses_bounds() {
            for stage in &mut self.patterns {
                if let Some(det) = stage.detector.as_mut() {
                    det.release_bound_maps();
                }
            }
        }
    }

    /// Drops the states that measure HDR content with the numbers for SDR
    /// content, and the stages only they read, once some pixel went above
    /// the level of each of them: no such state can give a result any more.
    fn drop_the_sdr_numbers_once_exceeded(&mut self) {
        let Some(before) = self.before_sdr_numbers else {
            return;
        };
        let photometries = &self.photometries;
        if !self.rules[before.rules..]
            .iter()
            .all(|rule| rule.ruled_out(photometries))
        {
            return;
        }
        self.flush_async_pattern_bounds();
        self.rules.truncate(before.rules);
        self.detections.truncate(before.detections);
        self.red_detections.truncate(before.red_detections);
        self.red_cohorts.truncate(before.red_cohorts);
        self.tier_red.truncate(before.tier_red);
        self.countings.truncate(before.countings);
        self.refresh_countings_for_cache();
        self.patterns.truncate(before.patterns);
        self.lit_areas.truncate(before.lit_areas);
        self.before_sdr_numbers = None;
    }

    /// Takes the next frame of the video.
    ///
    /// The stages run in the order of the analysis model: photometry,
    /// transition detection, scene changes, admission, counting, flash area,
    /// a relaxed tier, failures. De-interlacing, a spatial filter and motion
    /// compensation would come before photometry. They are open points of
    /// the analysis model and do nothing: a frame is measured as it was
    /// decoded.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::FormatChanged`] when the frame's format is not the
    /// one the analysis was started with. [`AnalysisError::TimeBaseChanged`]
    /// and [`AnalysisError::TimestampNotIncreasing`] when the timestamp does
    /// not continue the frames before. [`AnalysisError::TooManyFrames`] when
    /// the video has more frames than the analysis can number.
    /// [`AnalysisError::Pass1BuffersReleased`] when internal state was already
    /// released. A refused frame changes nothing.
    pub fn push(&mut self, frame: &Frame) -> Result<(), AnalysisError> {
        if self.pass1_released {
            return Err(AnalysisError::Pass1BuffersReleased);
        }
        if self.limits.is_some() {
            // Without the next frame's time no frame can be skipped.
            return self.offer(frame, None).map(|_| ());
        }
        self.analyse(frame)
    }

    /// Takes the next frame of the video, followed by a frame shown at `next`,
    /// or by none when it is the last frame. Without a time range every frame
    /// is analysed, as by [`Analyzer::push`].
    ///
    /// # Errors
    ///
    /// The errors of [`Analyzer::push`], also for a frame that is skipped:
    /// a frame whose time base differs from the first frame's or whose
    /// timestamp is not after the frame before it.
    pub fn offer(
        &mut self,
        frame: &Frame,
        next: Option<Timestamp>,
    ) -> Result<Offered, AnalysisError> {
        if self.pass1_released {
            return Err(AnalysisError::Pass1BuffersReleased);
        }
        // The bounds read each frame as it is.
        if self.pass.uses_bounds()
            && (frame.stripe_lines().is_some()
                || self
                    .offered_end
                    .is_some_and(|expected| expected != frame.timestamp()))
        {
            self.unresolved = true;
            if let Some(pool) = &self.async_pattern {
                pool.cancel();
            }
        }
        self.offered_end = next;
        let Some(limits) = &mut self.limits else {
            self.analyse(frame)?;
            return Ok(Offered::Analysed);
        };
        let position = self.gate.skipped + self.frames;
        let timestamp = frame.timestamp();
        let time = limits.time_of(timestamp, position)?;
        let next_time = next
            .map(|next| limits.time_of(next, position + 1))
            .transpose()?;
        match limits.place(time, next_time) {
            Place::Before => {
                if self.frames > 0 {
                    // Frames are skipped only before the first analysed one.
                    return Err(AnalysisError::TimestampNotIncreasing { frame: position });
                }
                if next_time.is_some_and(|next| next <= time) {
                    return Err(AnalysisError::TimestampNotIncreasing {
                        frame: position + 1,
                    });
                }
                self.gate.skipped += 1;
                Ok(Offered::Skipped)
            }
            Place::After => {
                self.margin_end = limits.end_of_margin();
                Ok(Offered::Ended)
            }
            Place::Analysed { reported } => {
                let at = FrameTime {
                    frame: position,
                    timestamp,
                };
                if reported {
                    self.gate.first.get_or_insert(at);
                } else if self.gate.first.is_some() && self.gate.last.is_none() {
                    self.gate.last = Some(position - 1);
                }
                self.analyse(frame)?;
                Ok(Offered::Analysed)
            }
        }
    }

    /// Analyses the next frame.
    fn analyse(&mut self, frame: &Frame) -> Result<(), AnalysisError> {
        let position = self.gate.skipped + self.frames;
        if *frame.format() != self.format {
            return Err(AnalysisError::FormatChanged { frame: position });
        }
        let number = self
            .clock
            .advance(frame.timestamp())
            .map_err(|error| AnalysisError::from_clock(error, position))?;

        let keep_from = self.oldest_frame_reached();
        if self.countings.iter().any(|s| s.counter.is_bitsliced()) {
            self.materialize_all_twins();
        }
        let fused_detected = self.measure_and_detect_fused(frame, number, keep_from);
        if !fused_detected {
            self.measure(frame, number, keep_from);
        }
        self.drop_the_sdr_numbers_once_exceeded();
        let levels = self.levels_of_current(frame);
        if self.pass == MeasurementPass::FlashAndBounds && !self.patterns.is_empty() {
            let at = FrameTime {
                frame: position,
                timestamp: frame.timestamp(),
            };
            self.analyse_flash_and_bounds(number, at, !fused_detected);
            self.track_moving_flashes(&levels, number, at);
            self.frames += 1;
            return Ok(());
        }
        if !fused_detected {
            self.detect_transitions(number);
        }
        let at = FrameTime {
            frame: position,
            timestamp: frame.timestamp(),
        };
        self.track_scene_changes(number, at);
        // Detection and counting work on bands of rows. Admission runs between them on the
        // whole frame, so a step that needs sums over the whole frame belongs there. The
        // photometry history still holds the frame before, which every lookback reaches.
        self.admit_and_count_with_extra_lazy(number, at);
        // This reads which luminance stayed the same, before the stripe lines can change that.
        self.track_moving_flashes(&levels, number, at);
        if self.pass == MeasurementPass::FlashAndBounds {
            self.check_pattern_bounds(frame.timestamp());
        } else {
            self.read_stripes_in(frame.stripe_lines());
            self.check_patterns(frame.timestamp());
        }
        self.frames += 1;
        Ok(())
    }

    /// Lets the pattern check read the newest frame in the rows and columns `lines`, or as it is.
    fn read_stripes_in(&mut self, lines: Option<&Arc<StripeLines>>) {
        if self.stripe_lines.as_ref() != lines {
            // The same frame in other rows and columns is another picture.
            for photometry in &mut self.photometries {
                photometry.same_luminance_as_before = false;
            }
            self.stripe_lines = lines.cloned();
        }
    }

    /// Luminance of the lit-area samples for the newest frame, reusing already-measured
    /// photometry planes and skipping photometries whose luminance did not change.
    fn levels_of_current(&self, frame: &Frame) -> Levels {
        let Some(samples) = &self.samples else {
            return Levels::default();
        };
        if self.lit_areas.iter().all(|area| {
            self.photometries[area.photometry].same_luminance_as_before && area.is_initialized()
        }) {
            return Levels::default();
        }
        let frame_px = self.frame.width * self.frame.height;
        let needed: Vec<bool> = (0..self.photometries.len())
            .map(|index| {
                self.lit_areas.iter().any(|area| {
                    area.photometry == index
                        && !(self.photometries[index].same_luminance_as_before
                            && area.is_initialized())
                })
            })
            .collect();
        let all_planes_ready = self
            .photometries
            .iter()
            .zip(&needed)
            .all(|(stage, &need)| !need || stage.luminance.now().len() == frame_px);
        if all_planes_ready {
            let planes: Vec<Option<&[u32]>> = self
                .photometries
                .iter()
                .zip(&needed)
                .map(|(stage, &need)| need.then(|| stage.luminance.now()))
                .collect();
            samples.read_from_planes(&planes)
        } else {
            let photometers: Vec<Option<&Photometer>> = self
                .photometries
                .iter()
                .zip(&needed)
                .map(|(stage, &need)| need.then_some(&*stage.photometer))
                .collect();
            samples.measure(frame, &photometers)
        }
    }

    /// Takes the newest frame, whose samples have the luminance `levels`,
    /// into the warnings for a possible flash on a moving object.
    fn track_moving_flashes(&mut self, levels: &Levels, number: FrameNumber, at: FrameTime) {
        let Some(samples) = &self.samples else {
            return;
        };
        for lit_area in &mut self.lit_areas {
            if self.photometries[lit_area.photometry].same_luminance_as_before
                && lit_area.is_initialized()
            {
                lit_area.repeat();
            } else {
                lit_area.advance(samples, levels, number);
            }
        }
        let window_from = self.clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
        let gate = self.gate;
        for state in self
            .rules
            .iter_mut()
            .filter_map(|rule| rule.moving.as_mut())
        {
            state.track(
                &self.lit_areas[state.lit_area],
                samples,
                (number, at),
                window_from,
                gate.reports(at),
                |at| gate.clip(at),
            );
        }
    }

    /// The oldest frame the newest frame is compared with by any detection
    /// stage. The frames before it are no longer needed.
    fn oldest_frame_reached(&self) -> FrameNumber {
        let lookbacks = self.detections.iter().map(|stage| stage.lookback);
        let red_lookbacks = self.red_detections.iter().map(|stage| stage.lookback);
        lookbacks
            .chain(red_lookbacks)
            .map(|lookback| oldest_frame_compared(&self.clock, lookback))
            .min()
            .unwrap_or(FrameNumber::MAX)
    }

    /// Measures the patterns of the frame before, which ends where the frame
    /// at `timestamp` starts, then scans the newest frame for patterns.
    fn check_patterns(&mut self, timestamp: Timestamp) {
        self.check_patterns_keeping(timestamp, None);
    }

    /// [`Self::check_patterns`], keeping the patterns measured in `kept` when given.
    #[expect(
        clippy::too_many_lines,
        reason = "the direct and replay passes advance the same pattern stages in frame order"
    )]
    fn check_patterns_keeping(
        &mut self,
        timestamp: Timestamp,
        kept: Option<&mut Vec<replay::Replayed>>,
    ) {
        if self.patterns.is_empty() {
            return;
        }
        let timeline = self
            .timeline
            .get_or_insert_with(|| Timeline::new(timestamp.time_base));
        timeline.push(timestamp.pts);
        let number = timeline.frames();
        // The luminance of the frame in the rows and columns the pattern check reads, per photometry
        // that measures patterns.
        let stretched: Vec<Option<Arc<Vec<u32>>>> = match &self.stripe_lines {
            Some(lines) => (0..self.photometries.len())
                .map(|index| {
                    let is_read = self.patterns.iter().any(|s| s.key.photometry == index);
                    let luminance = &self.photometries[index].luminance;
                    is_read.then(|| Arc::new(lines.picture(luminance.now())))
                })
                .collect(),
            None => vec![None; self.photometries.len()],
        };
        for stage in &mut self.patterns {
            let Some(detector) = stage.detector.as_mut() else {
                continue;
            };
            let photometry = &self.photometries[stage.key.photometry];
            if photometry.same_luminance_as_before
                && photometry.frame_min_luminance < photometry.frame_max_luminance
            {
                let stretched = stretched[stage.key.photometry].as_deref();
                let luminance = stretched.map_or(photometry.luminance.now(), Vec::as_slice);
                detector.repeat(number, luminance);
            }
        }
        let replaying = kept.is_some();
        let frame_pixels = frame_pixels(self.frame);
        measure_patterns(
            &mut self.patterns,
            &mut self.rules,
            timeline,
            i128::from(timestamp.pts),
            frame_pixels,
            self.gate,
            &self.bands,
            kept,
        );
        self.part_from_pattern_stand_ins();
        let timeline = self
            .timeline
            .as_ref()
            .expect("the timeline was created above");
        // Each family reads its own maps and shares one set of scan buffers.
        // A detector follows its peer immediately so it can reuse the chains.
        let family = |i: usize, stage: &PatternStage| stage.peer.map_or(i, |p| p.index);
        let mut order: Vec<_> = self.patterns.iter_mut().enumerate().collect();
        order.sort_by_key(|(i, stage)| family(*i, stage));
        let groups = order
            .chunk_by_mut(|(i, a), (j, b)| family(*i, a) == family(*j, b))
            .collect::<Vec<_>>();
        let photometries = &self.photometries;
        let pool = &self.bands;
        let scan = |staging: &mut Staging,
                    replay: &mut _,
                    group: &mut [(usize, &mut PatternStage)]| {
            let Some((_, leader)) = group.first() else {
                return;
            };
            let photometry = &photometries[leader.key.photometry];
            let stretched = stretched[leader.key.photometry].as_ref();
            let lum_now = stretched.map_or(photometry.luminance.now(), |plane| plane.as_slice());
            let width = leader.width;
            let height = lum_now.len().checked_div(width).unwrap_or(0);
            // Both describe the frame as it is.
            let (lum_q, block_ranges) = if stretched.is_none() {
                let ranges = photometry.valid_block_ranges(width, height);
                (photometry.replay_lum_q(), ranges)
            } else {
                (None, None)
            };
            let peer0_crit = leader.key.critical_difference;
            let peer0_elides_this = leader
                .detector
                .as_ref()
                .is_some_and(|d| d.known_empty_map && d.history_only);
            let mut crit_a: Option<crate::rule_set::CriticalDifference> = None;
            let mut crit_b: Option<crate::rule_set::CriticalDifference> = None;
            let mut too_many_crits = false;
            let mut need_diags = false;
            let mut need_rc = false;
            let mut min_least = u8::MAX;
            let mut cb_any = false;
            for (pos, (_, stage)) in group.iter().enumerate() {
                let Some(det) = stage.detector.as_ref() else {
                    continue;
                };
                let crit = stage.key.critical_difference;
                if !crit.has_possible_edge(
                    photometry.frame_min_luminance,
                    photometry.frame_max_luminance,
                ) {
                    continue;
                }
                let within_disagrees = stage.peer.is_some_and(|peer| {
                    peer0_crit.can_disagree_within(
                        crit,
                        photometry.frame_min_at_or_above(peer.cutoff),
                        photometry.frame_max_luminance,
                    )
                });
                let shares_map = pos > 0
                    && stage.peer.is_some()
                    && !within_disagrees
                    && (!peer0_elides_this || det.history_only);
                let shares_plateau =
                    pos > 0 && stage.peer.is_some() && !within_disagrees && stage.synced_with_peer;
                let reuse_map = det.will_reuse_map(number, photometry.same_luminance_as_before);
                let needs_map =
                    !(reuse_map || shares_map || (det.known_empty_map && det.history_only));
                let needs_plat =
                    !(shares_plateau || (photometry.same_luminance_as_before && number > 1));
                if !needs_map && !needs_plat {
                    continue;
                }
                need_diags |= needs_map;
                need_rc |= needs_plat;
                min_least = min_least.min(stage.key.least_pairs);
                cb_any |= stage.key.checkerboards_exempt;
                let eff_crit = if pos > 0 && stage.peer.is_some() && !within_disagrees {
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
            let rm_q = if (need_diags || need_rc)
                && !too_many_crits
                && let Some(ca) = crit_a
            {
                PatternDetector::pre_scan_group_rm_q(
                    lum_now,
                    lum_q,
                    block_ranges,
                    width,
                    photometry.frame_max_luminance,
                    leader.band(),
                    ca,
                    crit_b,
                    min_least,
                    cb_any,
                    need_diags,
                    staging,
                )
            } else {
                PatternDetector::empty_group_rm_q()
            };
            let peer_watch = sync_group_peers_before_scan(
                group,
                photometry,
                number,
                timeline,
                rm_q.pair_identical,
                0,
                crit_a,
                crit_b,
            );
            let mut previous = None;
            for position in 0..group.len() {
                let (before, after) = group.split_at_mut(position);
                let (index, stage) = &mut after[0];
                let Some(detector) = stage.detector.as_mut() else {
                    continue;
                };
                let photometry = &photometries[stage.key.photometry];
                if position > 0
                    && stage.synced_motion_with_peer
                    && stage.peer.is_some_and(|peer| before[0].0 == peer.index)
                {
                    let peer_det = before[0]
                        .1
                        .detector
                        .as_ref()
                        .expect("a peer pattern detector is active");
                    match peer_det.last_motion_peer_diverge() {
                        MotionPeerDiverge::None => {
                            detector.sync_frame_from_peer_elided(peer_det);
                            detector.check_trial_with_synced_motion(
                                number,
                                photometry.same_luminance_as_before,
                                timeline,
                                peer_det,
                            );
                        }
                        MotionPeerDiverge::CountBand(_) => {
                            detector.detach_motion_after_count_band(
                                peer_det, number, lum_now, timeline, pool, staging,
                            );
                            stage.synced_motion_with_peer = false;
                            detector.check_trial(
                                number,
                                photometry.same_luminance_as_before,
                                timeline,
                                Some(peer_det),
                            );
                        }
                        MotionPeerDiverge::SettleRepeat(pixels) => {
                            detector.detach_motion_after_settle_repeat(
                                peer_det, number, lum_now, pool, staging, pixels,
                            );
                            stage.synced_motion_with_peer = false;
                            detector.check_trial(
                                number,
                                photometry.same_luminance_as_before,
                                timeline,
                                Some(peer_det),
                            );
                        }
                    }
                    continue;
                }
                let shared = stage.peer.and_then(|peer| {
                    let peer_stage = &before[0].1;
                    let peer_det = peer_stage
                        .detector
                        .as_ref()
                        .expect("a peer pattern detector is active");
                    let within_frame_disagrees =
                        peer_stage.key.critical_difference.can_disagree_within(
                            stage.key.critical_difference,
                            photometry.frame_min_at_or_above(peer.cutoff),
                            photometry.frame_max_luminance,
                        );
                    let use_peer = !within_frame_disagrees
                        || (stage.last_frame_pair_identical
                            && before[0].0 == peer.index
                            && (!peer_det.last_map_elided() || detector.history_only));
                    use_peer.then_some(SharedPeer {
                        detector: peer_det,
                        synced_state: stage.synced_with_peer,
                    })
                });
                let critical = stage.key.critical_difference;
                detector.reuse_min = stage.peer.and_then(|peer| {
                    if previous != Some(peer.index)
                        || shared.is_some()
                        || critical.bright_state_contrast.is_some()
                        || before[0]
                            .1
                            .key
                            .critical_difference
                            .bright_state_contrast
                            .is_some()
                    {
                        return None;
                    }
                    peer.cutoff.checked_add(
                        critical
                            .least_change_cd_m2
                            .checked_mul(crate::photometry::LUMINANCE_UNITS_PER_CD_M2)?,
                    )
                });
                previous = (stage.peer.is_none()
                    && !photometry.same_luminance_as_before
                    && critical.has_possible_edge(
                        photometry.frame_min_luminance,
                        photometry.frame_max_luminance,
                    ))
                .then_some(*index);
                let same_photo_peer = stage.peer.and_then(|peer| {
                    (before.first().is_some_and(|b| b.0 == peer.index))
                        .then(|| before[0].1.detector.as_ref())
                        .flatten()
                });
                let lum_arc = stretched
                    .cloned()
                    .or_else(|| photometry.luminance.now_arc());
                detector.peer_motion_watch = (position == 0).then_some(peer_watch).flatten();
                detector.scan_with_peer_rm_q(
                    number,
                    lum_now,
                    lum_q,
                    block_ranges,
                    photometry.same_luminance_as_before,
                    (
                        photometry.frame_min_luminance,
                        photometry.frame_max_luminance,
                    ),
                    timeline,
                    pool,
                    staging,
                    replay,
                    rm_q,
                    shared,
                    same_photo_peer,
                    lum_arc.as_ref(),
                );
                detector.peer_motion_watch = None;
                detector.reuse_min = None;
                detector.check_trial(
                    number,
                    photometry.same_luminance_as_before,
                    timeline,
                    shared.filter(|s| s.synced_state).map(|s| s.detector),
                );
            }
        };
        if replaying && groups.len() > 1 && !pool.is_single_threaded() && frame_pixels <= 2_100_000
        {
            pool.run(groups, |group| {
                let mut replay = group
                    .first_mut()
                    .and_then(|(_, stage)| stage.detector.as_mut())
                    .map_or_default(PatternDetector::take_replay_scratch);
                let mut owned_staging = replay.take_staging();
                scan(&mut owned_staging, &mut replay, group);
                replay.put_staging(owned_staging);
                if let Some((_, stage)) = group.first_mut()
                    && let Some(det) = stage.detector.as_mut()
                {
                    det.put_replay_scratch(replay);
                }
            });
        } else if replaying && groups.len() > 1 {
            for group in groups {
                let mut replay = group
                    .first_mut()
                    .and_then(|(_, stage)| stage.detector.as_mut())
                    .map_or_default(PatternDetector::take_replay_scratch);
                let mut owned_staging = replay.take_staging();
                scan(&mut owned_staging, &mut replay, group);
                replay.put_staging(owned_staging);
                if let Some((_, stage)) = group.first_mut()
                    && let Some(det) = stage.detector.as_mut()
                {
                    det.put_replay_scratch(replay);
                }
            }
        } else {
            for group in groups {
                let mut replay = group
                    .first_mut()
                    .and_then(|(_, stage)| stage.detector.as_mut())
                    .map_or_default(PatternDetector::take_replay_scratch);
                scan(&mut self.pattern_staging, &mut replay, group);
                if let Some((_, stage)) = group.first_mut()
                    && let Some(det) = stage.detector.as_mut()
                {
                    det.put_replay_scratch(replay);
                }
            }
        }
    }

    /// Whether this analyzer is eligible for frame-parallel batch pattern replay.
    fn can_batch_pattern_replay(&self) -> bool {
        if self.bands.is_single_threaded()
            || self.patterns.is_empty()
            || frame_pixels(self.frame) > 2_100_000
            || self.format.bit_depth.bits() != 8
        {
            return false;
        }
        self.patterns.iter().all(|stage| {
            let photo = &self.photometries[stage.key.photometry].photometer;
            photo.has_fast_own_8() && photo.table().iter().all(|&v| v < (255_u32 << 16))
        })
    }

    /// Target frame count per in-window parallel replay batch, bounded to keep Pass-1
    /// concurrent `AsyncWindowReplay` memory overhead low at 1080p.
    fn batch_replay_chunk_size(&self) -> usize {
        let mut num_photos = 0_usize;
        for pi in 0..self.photometries.len() {
            if self.patterns.iter().any(|s| s.key.photometry == pi) {
                num_photos += 1;
            }
        }
        let threads = self.bands.thread_count();
        (threads / num_photos.max(1)).clamp(2, 4)
    }

    /// Finishes pending Pass-1 flash counting stages (`SynchronyGate`) before releasing Pass-1
    /// buffers so their run rings, gate frames, spares, and kept twin or stand-in stages can be
    /// reclaimed before pattern replay starts.
    ///
    /// Deferred when a rule with whole-frame red cohorts reads a pending stage while
    /// `lazy_red_share` is still unsettled; `replay_stretches_parallel` re-runs release once
    /// deferred red-share settles.
    fn flush_pending_flashes_for_release(&mut self) {
        if self.frames == 0 || self.pass1_flashes_finished {
            return;
        }
        let counting_for = self.countings_for();
        let lazy_unresolved = self
            .lazy_red_share
            .as_deref()
            .is_some_and(|l| !l.is_settled())
            || self
                .lazy_red_share_extra
                .as_deref()
                .is_some_and(|l| !l.is_settled());
        let pending_needs_lazy = lazy_unresolved
            && self.rules.iter().any(|rule| {
                rule.window.is_none()
                    && !rule.kinds[1].cohorts.is_empty()
                    && rule
                        .kinds
                        .iter()
                        .any(|k| self.countings[counting_for[k.counting]].is_pending_for_end())
            });
        if !pending_needs_lazy {
            self.count_runs(true);
            self.pass1_flashes_finished = true;
        }
    }

    /// Releases dead Pass-1 flash, detection, counting, tier, and batch buffers before
    /// `flush_async_pattern_bounds` runs at end-of-stream so draining in-flight pattern frames
    /// does not peak on top of dead Pass-1 flash state.
    pub(super) fn release_pass1_flash_only(&mut self) {
        self.pass1_released = true;
        self.flush_pending_flashes_for_release();
        let mut keep_counting = vec![false; self.countings.len()];
        for (ci, stage) in self.countings.iter().enumerate() {
            if stage.is_pending_for_end() {
                keep_counting[ci] = true;
                if let Some(parent) = stage.twin_parent {
                    keep_counting[parent] = true;
                }
                if let Some(stand_in) = stage.stand_in {
                    keep_counting[stand_in] = true;
                }
            }
        }
        if keep_counting.iter().all(|&keep| !keep) {
            for history in &mut self.tier_red {
                history.release();
            }
        }
        let clear_transitions = self.countings.iter().all(|c| !c.is_waiting());
        self.code_values.clear();
        self.all6_static = None;
        self.last_batch_frame = None;
        self.packed_u64_pool = Vec::new();
        self.scratch = Scratch::default();
        for (ci, stage) in self.countings.iter_mut().enumerate() {
            if !keep_counting[ci] {
                stage.release_pass1_buffers();
            }
        }
        for rule in &mut self.rules {
            if !keep_counting[rule.kinds[0].counting]
                && let Some(tier) = rule.tier.as_mut()
            {
                tier.release_pass1_buffers();
            }
        }
        for det in &mut self.detections {
            det.release_pass1_buffers(clear_transitions);
        }
        for red in &mut self.red_detections {
            red.release_pass1_buffers(clear_transitions);
        }
        for cohort in &mut self.red_cohorts {
            cohort.release_pass1_buffers();
        }
        crate::flash::admission::drain_sync_scratch_pool();
    }

    /// Releases dead Pass-1 flash, detection, counting, photometry, pattern-bound, and batch
    /// buffers before `use_window` (`replay_recent_arc`), while keeping `patterns[*].band`/`key`/
    /// `stand_in`, `photometries[*].photometer`/`levels`/`cutoffs`, `ledger`, and `timeline`
    /// intact for in-window pattern replay.
    ///
    /// Flash, counting, detection, tier, and batch pools are freed *before*
    /// `flush_async_pattern_bounds` so end-of-stream pattern draining does not peak on top of
    /// dead Pass-1 flash state.
    pub(super) fn release_pass1_flash_buffers(&mut self) {
        self.release_pass1_flash_only();
        self.flush_async_pattern_bounds();
        self.async_window = None;
        if let Some(ledger) = self.ledger.as_deref_mut() {
            ledger.bound_scratches = Vec::new();
            let _ = ledger.flush_sampled_pending();
        }
        self.async_pattern = None;
        for photo in &mut self.photometries {
            photo.release_pass1_buffers();
        }
        self.pattern_temporal = TemporalPatternTracker::new(0, 0);
        self.pattern_staging = Staging::default();
        for stage in &mut self.patterns {
            if let Some(det) = stage.detector.as_mut() {
                det.release_pass1_buffers();
            }
        }
    }

    /// Releases dead Pass-1 buffers right before parallel pattern replay while preserving
    /// every field read by replay setup and [`Self::finish`] (`levels`, `rules`, `has_merged`,
    /// `against_black`, `red_cohorts[*].merged`/`count`/`area`, `patterns[*].band`/`key`,
    /// `timeline`, and any pending end-of-stream counting stages).
    #[expect(
        clippy::too_many_lines,
        reason = "parallelizes deallocation of every independent Pass-1 subsystem before replay"
    )]
    pub(super) fn release_pass1_buffers(&mut self) {
        self.pass1_released = true;
        self.flush_pending_flashes_for_release();
        self.map_pool.trim(0);
        let mut keep_counting = vec![false; self.countings.len()];
        for (ci, stage) in self.countings.iter().enumerate() {
            if stage.is_pending_for_end() {
                keep_counting[ci] = true;
                if let Some(parent) = stage.twin_parent {
                    keep_counting[parent] = true;
                }
                if let Some(stand_in) = stage.stand_in {
                    keep_counting[stand_in] = true;
                }
            }
        }
        if keep_counting.iter().all(|&keep| !keep) {
            for history in &mut self.tier_red {
                history.release();
            }
        }
        let clear_transitions = self.countings.iter().all(|c| !c.is_waiting());
        let drop_lazy_primary = self
            .lazy_red_share
            .as_deref()
            .is_some_and(lazy_red_share::LazyRedShare::is_settled);
        let drop_lazy_extra = self
            .lazy_red_share_extra
            .as_deref()
            .is_some_and(lazy_red_share::LazyRedShare::is_settled);

        for rule in &mut self.rules {
            if !keep_counting[rule.kinds[0].counting]
                && let Some(tier) = rule.tier.as_mut()
            {
                tier.release_pass1_buffers();
            }
        }
        if self.bands.thread_count() >= 4 {
            enum ReleaseTask<'a> {
                AsyncPattern(Box<AsyncPatternBounds>),
                AsyncWindow(Box<replay::AsyncWindowReplay>),
                CodeValues(&'a mut CodeValueHistory),
                Photometry(&'a mut PhotometryStage),
                PatternTemporal(Box<TemporalPatternTracker>),
                PatternStaging(Box<Staging>),
                All6Static(Arc<batch_all6::All6StaticTables>),
                LastBatchFrame((u32, Arc<Frame>)),
                PackedU64Band(Vec<Vec<u64>>),
                Scratch(Box<Scratch>),
                Counting(&'a mut CountingStage),
                Detection(&'a mut DetectionStage),
                RedDetection(&'a mut RedDetectionStage),
                RedCohort(&'a mut red_cohorts::Cohorts),
                LazyRed(&'a mut lazy_red_share::LazyRedShare),
                Pattern(&'a mut PatternDetector),
            }

            let packed_bands = core::mem::take(&mut self.packed_u64_pool);
            let mut tasks: Vec<ReleaseTask<'_>> = Vec::with_capacity(
                12 + packed_bands.len()
                    + self.photometries.len()
                    + self.countings.len()
                    + self.detections.len()
                    + self.red_detections.len()
                    + self.red_cohorts.len()
                    + self.patterns.len(),
            );
            if let Some(ap) = self.async_pattern.take() {
                tasks.push(ReleaseTask::AsyncPattern(Box::new(ap)));
            }
            if let Some(aw) = self.async_window.take() {
                tasks.push(ReleaseTask::AsyncWindow(Box::new(aw)));
            }
            tasks.push(ReleaseTask::CodeValues(&mut self.code_values));
            for photo in &mut self.photometries {
                tasks.push(ReleaseTask::Photometry(photo));
            }
            tasks.push(ReleaseTask::PatternTemporal(Box::new(core::mem::replace(
                &mut self.pattern_temporal,
                TemporalPatternTracker::new(0, 0),
            ))));
            tasks.push(ReleaseTask::PatternStaging(Box::new(core::mem::take(
                &mut self.pattern_staging,
            ))));
            if let Some(st) = self.all6_static.take() {
                tasks.push(ReleaseTask::All6Static(st));
            }
            if let Some(lf) = self.last_batch_frame.take() {
                tasks.push(ReleaseTask::LastBatchFrame(lf));
            }
            for band_buf in packed_bands {
                tasks.push(ReleaseTask::PackedU64Band(band_buf));
            }
            tasks.push(ReleaseTask::Scratch(Box::new(core::mem::take(
                &mut self.scratch,
            ))));
            for (ci, stage) in self.countings.iter_mut().enumerate() {
                if !keep_counting[ci] {
                    tasks.push(ReleaseTask::Counting(stage));
                }
            }
            for det in &mut self.detections {
                tasks.push(ReleaseTask::Detection(det));
            }
            for red in &mut self.red_detections {
                tasks.push(ReleaseTask::RedDetection(red));
            }
            for cohort in &mut self.red_cohorts {
                tasks.push(ReleaseTask::RedCohort(cohort));
            }
            if drop_lazy_primary && let Some(lazy) = self.lazy_red_share.as_deref_mut() {
                tasks.push(ReleaseTask::LazyRed(lazy));
            }
            if drop_lazy_extra && let Some(lazy) = self.lazy_red_share_extra.as_deref_mut() {
                tasks.push(ReleaseTask::LazyRed(lazy));
            }
            for stage in &mut self.patterns {
                if let Some(det) = stage.detector.as_mut() {
                    tasks.push(ReleaseTask::Pattern(det));
                }
            }
            self.bands.run_fine(tasks, |task| match task {
                ReleaseTask::AsyncPattern(v) => drop(v),
                ReleaseTask::AsyncWindow(v) => drop(v),
                ReleaseTask::CodeValues(v) => v.clear(),
                ReleaseTask::Photometry(v) => v.release_pass1_buffers(),
                ReleaseTask::PatternTemporal(v) => drop(v),
                ReleaseTask::PatternStaging(v) => drop(v),
                ReleaseTask::All6Static(v) => drop(v),
                ReleaseTask::LastBatchFrame(v) => drop(v),
                ReleaseTask::PackedU64Band(v) => drop(v),
                ReleaseTask::Scratch(v) => drop(v),
                ReleaseTask::Counting(v) => v.release_pass1_buffers(),
                ReleaseTask::Detection(v) => v.release_pass1_buffers(clear_transitions),
                ReleaseTask::RedDetection(v) => v.release_pass1_buffers(clear_transitions),
                ReleaseTask::RedCohort(v) => v.release_pass1_buffers(),
                ReleaseTask::LazyRed(v) => v.release_pass1_buffers(),
                ReleaseTask::Pattern(v) => v.release_pass1_buffers(),
            });
            crate::flash::admission::drain_sync_scratch_pool();
            return;
        }

        self.async_pattern = None;
        self.async_window = None;
        self.code_values.clear();
        for photo in &mut self.photometries {
            photo.release_pass1_buffers();
        }
        self.pattern_temporal = TemporalPatternTracker::new(0, 0);
        self.pattern_staging = Staging::default();
        self.all6_static = None;
        self.last_batch_frame = None;
        self.packed_u64_pool = Vec::new();
        self.scratch = Scratch::default();
        for (ci, stage) in self.countings.iter_mut().enumerate() {
            if !keep_counting[ci] {
                stage.release_pass1_buffers();
            }
        }
        for det in &mut self.detections {
            det.release_pass1_buffers(clear_transitions);
        }
        for red in &mut self.red_detections {
            red.release_pass1_buffers(clear_transitions);
        }
        for cohort in &mut self.red_cohorts {
            cohort.release_pass1_buffers();
        }
        if drop_lazy_primary && let Some(lazy) = self.lazy_red_share.as_deref_mut() {
            lazy.release_pass1_buffers();
        }
        if drop_lazy_extra && let Some(lazy) = self.lazy_red_share_extra.as_deref_mut() {
            lazy.release_pass1_buffers();
        }
        for stage in &mut self.patterns {
            if let Some(det) = stage.detector.as_mut() {
                det.release_pass1_buffers();
            }
        }
        crate::flash::admission::drain_sync_scratch_pool();
    }

    /// Suppresses eager transitions on `lazy_red_share_extra` before [`Self::admit_and_count`],
    /// then records its Pass-1 metadata right after counting completes.
    fn admit_and_count_with_extra_lazy(&mut self, number: FrameNumber, at: FrameTime) {
        if let Some(extra) = self.lazy_red_share_extra.as_ref() {
            let ri = extra.red_detection;
            let stage = &mut self.red_detections[ri];
            if stage.any_transition {
                stage.transitions.fill(None);
                stage.any_transition = false;
            }
            stage.transition_count = 0;
            stage.dir_counts = None;
            stage.band_any.clear();
            if let Some(stages::GradualRed::RedShare {
                states,
                last_dark,
                unbroken,
            }) = &mut stage.gradual
            {
                unbroken.clear();
                if number == 1 {
                    *states = crate::flash::red::ShareStates::Empty;
                    *last_dark = Vec::new();
                }
            }
        }
        self.admit_and_count(number, at);
        if let Some(mut extra) = self.lazy_red_share_extra.take() {
            let window_from = self
                .clock
                .oldest_within(crate::rule_set::COUNTING_WINDOW, Edge::Outside);
            let pi = extra.photometry;
            let any_red_own = self.photometries[pi]
                .summaries
                .last()
                .is_some_and(|s| s.any_red_own);
            let mut red_pop = 0_u32;
            let mut red_bands: Vec<lazy_red_share::RedBitBand> = Vec::new();
            if any_red_own {
                let sat = self.photometries[pi].saturated_red.now();
                let mut words = vec![0_u64; sat.len().div_ceil(64)];
                for (wi, chunk) in sat.chunks(64).enumerate() {
                    let mut word = 0_u64;
                    for (b, &flag) in chunk.iter().enumerate() {
                        if flag {
                            word |= 1_u64 << b;
                        }
                    }
                    if word != 0 {
                        red_pop += word.count_ones();
                        words[wi] = word;
                    }
                }
                if red_pop > 0 {
                    red_bands.push(lazy_red_share::RedBitBand { w0: 0, words });
                }
            }
            let clock = &self.clock;
            let red_cohorts = &self.red_cohorts;
            extra.record_frame(
                number,
                at.timestamp,
                window_from,
                red_pop,
                Some(&red_bands),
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
    }

    /// Total number of pending replay stretches across all deferred `LazyRedShare` instances.
    pub(super) fn lazy_red_pending_stretch_count(&self) -> usize {
        self.lazy_red_share
            .as_deref()
            .map_or(0, lazy_red_share::LazyRedShare::pending_stretch_count)
            + self
                .lazy_red_share_extra
                .as_deref()
                .map_or(0, lazy_red_share::LazyRedShare::pending_stretch_count)
    }

    /// Trims per-photometry replay spare buffers (`luminance.spares` and `lum_q_spares`) to at
    /// most `max_spares` entries each. `map_pool` keeps its own capacity bound so concurrent
    /// parallel replay workers sharing one pool do not evict warm maps mid-batch.
    pub(super) fn trim_replay_spares(&mut self, max_spares: usize) {
        for photo in &mut self.photometries {
            photo.trim_replay_spares(max_spares);
        }
    }

    /// Pre-scans `items` in parallel across `(frame, photometry)` tasks on `self.bands`, then
    /// consumes each frame sequentially in exact order, invoking `on_frame` after each frame so
    /// the caller can check trial deadlines, drain `kept`, and stop early on retry/cancel.
    /// Always recycles any unconsumed luminance buffers before returning.
    fn analyse_patterns_batch<F>(
        &mut self,
        items: &[BatchReplayInput<'_>],
        kept: &mut Vec<replay::Replayed>,
        on_frame: F,
    ) -> Result<usize, AnalysisError>
    where
        F: FnMut(
            &mut Self,
            &mut Vec<replay::Replayed>,
            usize,
        ) -> Result<BatchFrameAction, AnalysisError>,
    {
        self.analyse_patterns_batch_with(items, kept, None, None, None, on_frame)
    }

    /// Prepares pure, self-contained Phase-1 inputs for a replay batch without running Phase 1 yet.
    /// The returned [`PreparedReplayBatch`] borrows ZERO [`Analyzer`] state, so Phase 1 of batch
    /// `B+1` can run on `worker_bands` in parallel with Phase 2 of batch `B` on `&mut self`.
    #[expect(
        clippy::too_many_lines,
        reason = "builds photometry plans, repeat flags, stage specs and spare buffers for Phase 1"
    )]
    fn prepare_replay_batch<'a>(
        &mut self,
        entries: Vec<ReplayBatchEntry<'a>>,
        frame_offset: u64,
        allow_dual_split: bool,
        step_bands: Option<&Bands>,
    ) -> Result<PreparedReplayBatch<'a>, AnalysisError> {
        for (idx, item) in entries.iter().enumerate() {
            if *item.frame.as_frame().format() != self.format {
                return Err(AnalysisError::FormatChanged {
                    frame: self.frames + frame_offset + u64::try_from(idx).unwrap_or(0),
                });
            }
        }

        // Build peer-family groups and group them by photometry index.
        let family = |i: usize, stage: &PatternStage| stage.peer.map_or(i, |p| p.index);
        let mut stage_order: Vec<usize> = (0..self.patterns.len()).collect();
        stage_order.sort_by_key(|&i| (family(i, &self.patterns[i]), i));
        let mut families: Vec<Vec<usize>> = Vec::new();
        for idx in stage_order {
            let fam = family(idx, &self.patterns[idx]);
            if families
                .last()
                .is_some_and(|g| family(g[0], &self.patterns[g[0]]) == fam)
            {
                families.last_mut().expect("non-empty").push(idx);
            } else {
                families.push(vec![idx]);
            }
        }
        let mut photo_plans: Vec<BatchPhotoPlan> = Vec::new();
        for fam in families {
            let photo_idx = self.patterns[fam[0]].key.photometry;
            if let Some(plan) = photo_plans.iter_mut().find(|p| p.photo_idx == photo_idx) {
                plan.groups.push(fam);
            } else {
                photo_plans.push(BatchPhotoPlan {
                    photo_idx,
                    cutoffs: self.photometries[photo_idx].cutoff_values(),
                    groups: vec![fam],
                });
            }
        }
        // Schedule heavier photometries (more stages, e.g. BT.1886 ITU-R + NHK/JBA) first.
        photo_plans.sort_by_key(|p| {
            let stages: usize = p.groups.iter().map(Vec::len).sum();
            core::cmp::Reverse(stages)
        });

        let batch_len = entries.len();
        let num_plans = photo_plans.len();
        let mut raw_repeat = vec![false; batch_len];
        for f in 1..batch_len {
            let cur_hist_only = !entries[f].current;
            let prev_hist_only = !entries[f - 1].current;
            raw_repeat[f] = (cur_hist_only || !prev_hist_only)
                && frames_raw_equal(entries[f].frame.as_frame(), entries[f - 1].frame.as_frame());
        }

        let photometers: Vec<Arc<crate::photometry::Photometer>> = photo_plans
            .iter()
            .map(|p| Arc::clone(&self.photometries[p.photo_idx].photometer))
            .collect();
        let grey_codes: Vec<Arc<GreyCodes>> = photo_plans
            .iter()
            .map(|p| self.photometries[p.photo_idx].grey_codes())
            .collect();
        let grey_code_pools: Vec<Arc<crate::pattern::GreyCodePool>> = photo_plans
            .iter()
            .map(|p| Arc::clone(&self.photometries[p.photo_idx].grey_code_pool))
            .collect();

        let build_group_specs = |plan: &BatchPhotoPlan, item: &ReplayBatchEntry<'_>| {
            let history_only = !item.current;
            plan.groups
                .iter()
                .map(|stage_indices| {
                    stage_indices
                        .iter()
                        .map(|&si| {
                            let stage = &self.patterns[si];
                            let known_empty_map = history_only
                                && si < 8
                                && ((item.presence_bits >> (2 * si)) & 3) == 1;
                            ReplayStageSpecInput {
                                key: stage.key,
                                band: stage.band,
                                peer_cutoff: stage.peer.map(|p| p.cutoff),
                                history_only,
                                known_empty_map,
                            }
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };

        let mut dual_items = Vec::new();
        let mut single_items = Vec::new();
        if num_plans == 2 {
            let non_repeat_count = raw_repeat.iter().filter(|&&r| !r).count();
            let bands_for_split = step_bands.unwrap_or(&self.bands);
            let split_dual = allow_dual_split
                && !bands_for_split.is_single_threaded()
                && non_repeat_count <= bands_for_split.thread_count();
            dual_items.reserve(non_repeat_count);
            for (f, item) in entries.iter().enumerate() {
                if raw_repeat[f] {
                    continue;
                }
                let specs_a = build_group_specs(&photo_plans[0], item);
                let specs_b = build_group_specs(&photo_plans[1], item);
                let lum_a = self.photometries[photo_plans[0].photo_idx]
                    .luminance
                    .take_buffer();
                let lum_b = self.photometries[photo_plans[1].photo_idx]
                    .luminance
                    .take_buffer();
                dual_items.push((f, specs_a, specs_b, lum_a, lum_b, split_dual));
            }
        } else {
            single_items.reserve(batch_len * num_plans);
            for (plan_idx, plan) in photo_plans.iter().enumerate() {
                for (f, item) in entries.iter().enumerate() {
                    if raw_repeat[f] {
                        continue;
                    }
                    let group_specs = build_group_specs(plan, item);
                    let lum_buf = self.photometries[plan.photo_idx].luminance.take_buffer();
                    single_items.push((f, plan_idx, group_specs, lum_buf));
                }
            }
        }

        Ok(PreparedReplayBatch {
            width: self.frame.width,
            photo_plans,
            photometers,
            grey_codes,
            grey_code_pools,
            raw_repeat,
            entries,
            dual_items,
            single_items,
            map_pool: Arc::clone(&self.map_pool),
        })
    }

    /// Runs stateless Phase-1 YCbCr->RGB photometry + `precompute_group_rm_q` across `bands`.
    /// It needs nothing of the analyzer, so it may run beside both phases of the previous batch.
    #[expect(
        clippy::too_many_lines,
        reason = "handles fused dual-photo (with optional split) and general multi-photo Phase 1"
    )]
    fn run_precompute_replay_batch(
        prepared: PreparedReplayBatch<'_>,
        bands: &Bands,
        worker_pool: &std::sync::Mutex<Vec<crate::pattern::ReplayBatchWorkerScratch>>,
        max_pool: usize,
        verify: Option<&ReplayFrameVerifyFn<'_>>,
    ) -> PrecomputedReplayBatch {
        let PreparedReplayBatch {
            width,
            photo_plans,
            photometers,
            grey_codes,
            grey_code_pools,
            raw_repeat,
            entries,
            dual_items,
            single_items,
            map_pool,
        } = prepared;
        let map_pool_ref = map_pool.as_ref();
        let batch_len = entries.len();
        let num_plans = photo_plans.len();
        let mut per_frame: Vec<Vec<Option<PrecomputedFramePhoto>>> = (0..batch_len)
            .map(|_| (0..num_plans).map(|_| None).collect())
            .collect();
        let verify_failed = std::sync::atomic::AtomicBool::new(false);

        if num_plans == 2 {
            // Fuse YCbCr->RGB once per 8-bit frame across both photometries (e.g. BT.1886 + OfcomTable).
            let photo_a = &photometers[0];
            let photo_b = &photometers[1];
            let grey_a = &grey_codes[0];
            let grey_b = &grey_codes[1];
            let grey_pool_a = &grey_code_pools[0];
            let grey_pool_b = &grey_code_pools[1];
            let cutoffs_a = &photo_plans[0].cutoffs;
            let cutoffs_b = &photo_plans[1].cutoffs;
            let entries_ref = &entries;
            let verify_failed_ref = &verify_failed;
            let dual_results = bands.run_fine(
                dual_items,
                |(f, specs_a, specs_b, mut lum_a, mut lum_b, split_dual)| {
                    let frame = entries_ref[f].frame.as_frame();
                    if let Some(verify_fn) = verify {
                        if verify_failed_ref.load(std::sync::atomic::Ordering::Relaxed) {
                            return None;
                        }
                        if !verify_fn(u64::from(entries_ref[f].number - 1), frame) {
                            verify_failed_ref.store(true, std::sync::atomic::Ordering::Relaxed);
                            return None;
                        }
                    }
                    if split_dual {
                        // Tail/small-batch split: release measurement scratch before `bands.join`
                        // so no Rayon thread holds more than 1 worker scratch at a time while
                        // dispatching `2 × batch_len` precompute tasks across heterogeneous cores.
                        let mut gbuf_a = grey_pool_a.take_buf(grey_a.is_u8(), lum_a.len());
                        let mut gbuf_b = grey_pool_b.take_buf(grey_b.is_u8(), lum_b.len());
                        let (serial_a, serial_b, lum_q_a, lum_q_b) = {
                            let checked_out = worker_pool
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .pop()
                                .unwrap_or_default();
                            let mut guard = BatchWorkerGuard {
                                pool: worker_pool,
                                max_pool,
                                worker: Some(checked_out),
                            };
                            let worker = guard.worker.as_mut().expect("checked out");
                            worker.lum_q.resize(lum_a.len(), 0);
                            worker.witness_lum_q_b.resize(lum_b.len(), 0);
                            let (sa, sb) = stages::measure_dual_photo_plane_serial(
                                frame,
                                photo_a,
                                cutoffs_a,
                                photo_b,
                                cutoffs_b,
                                &mut worker.codes,
                                &mut lum_a,
                                Some(worker.lum_q.as_mut_slice()),
                                Some((grey_a.as_ref(), &mut gbuf_a)),
                                &mut lum_b,
                                Some(worker.witness_lum_q_b.as_mut_slice()),
                                Some((grey_b.as_ref(), &mut gbuf_b)),
                            );
                            let lqa = core::mem::take(&mut worker.lum_q);
                            let lqb = core::mem::take(&mut worker.witness_lum_q_b);
                            (sa, sb, lqa, lqb)
                        };
                        let grey_arc_a = grey_pool_a.freeze(gbuf_a);
                        let grey_arc_b = grey_pool_b.freeze(gbuf_b);
                        let lum_first = &lum_a;
                        let lum_second = &lum_b;
                        let (groups_a, groups_b) = bands.join(
                            || {
                                let checked_out = worker_pool
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                                    .pop()
                                    .unwrap_or_default();
                                let mut guard = BatchWorkerGuard {
                                    pool: worker_pool,
                                    max_pool,
                                    worker: Some(checked_out),
                                };
                                let worker = guard.worker.as_mut().expect("checked out");
                                let prev = core::mem::replace(&mut worker.lum_q, lum_q_a);
                                let mut groups_a = Vec::with_capacity(specs_a.len());
                                for specs in &specs_a {
                                    let built: Vec<_> = specs
                                        .iter()
                                        .map(|s| {
                                            PatternDetector::batch_stage_spec(
                                                s.key,
                                                s.band,
                                                s.peer_cutoff,
                                                s.history_only,
                                                s.known_empty_map,
                                            )
                                        })
                                        .collect();
                                    groups_a.push(PatternDetector::precompute_group_rm_q_opaque(
                                        &built,
                                        lum_first,
                                        serial_a.lum_q_ok,
                                        &serial_a.block_ranges,
                                        width,
                                        (serial_a.frame_min, serial_a.frame_max),
                                        &serial_a.cutoff_mins,
                                        worker,
                                        Some(map_pool_ref),
                                    ));
                                }
                                if prev.capacity() > worker.lum_q.capacity() {
                                    worker.lum_q = prev;
                                } else if prev.capacity() > worker.witness_lum_q_b.capacity() {
                                    worker.witness_lum_q_b = prev;
                                }
                                groups_a
                            },
                            || {
                                let checked_out = worker_pool
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                                    .pop()
                                    .unwrap_or_default();
                                let mut guard = BatchWorkerGuard {
                                    pool: worker_pool,
                                    max_pool,
                                    worker: Some(checked_out),
                                };
                                let worker = guard.worker.as_mut().expect("checked out");
                                let prev = core::mem::replace(&mut worker.lum_q, lum_q_b);
                                let mut groups_b = Vec::with_capacity(specs_b.len());
                                for specs in &specs_b {
                                    let built: Vec<_> = specs
                                        .iter()
                                        .map(|s| {
                                            PatternDetector::batch_stage_spec(
                                                s.key,
                                                s.band,
                                                s.peer_cutoff,
                                                s.history_only,
                                                s.known_empty_map,
                                            )
                                        })
                                        .collect();
                                    groups_b.push(PatternDetector::precompute_group_rm_q_opaque(
                                        &built,
                                        lum_second,
                                        serial_b.lum_q_ok,
                                        &serial_b.block_ranges,
                                        width,
                                        (serial_b.frame_min, serial_b.frame_max),
                                        &serial_b.cutoff_mins,
                                        worker,
                                        Some(map_pool_ref),
                                    ));
                                }
                                if prev.capacity() > worker.lum_q.capacity() {
                                    worker.lum_q = prev;
                                } else if prev.capacity() > worker.witness_lum_q_b.capacity() {
                                    worker.witness_lum_q_b = prev;
                                }
                                groups_b
                            },
                        );
                        Some((
                            f,
                            (Arc::new(lum_a), grey_arc_a, serial_a, groups_a),
                            (Arc::new(lum_b), grey_arc_b, serial_b, groups_b),
                        ))
                    } else {
                        let checked_out = worker_pool
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .pop()
                            .unwrap_or_default();
                        let mut guard = BatchWorkerGuard {
                            pool: worker_pool,
                            max_pool,
                            worker: Some(checked_out),
                        };
                        let worker = guard.worker.as_mut().expect("checked out");
                        worker.lum_q.resize(lum_a.len(), 0);
                        worker.witness_lum_q_b.resize(lum_b.len(), 0);
                        let mut gbuf_a = grey_pool_a.take_buf(grey_a.is_u8(), lum_a.len());
                        let mut gbuf_b = grey_pool_b.take_buf(grey_b.is_u8(), lum_b.len());
                        let (serial_a, serial_b) = stages::measure_dual_photo_plane_serial(
                            frame,
                            photo_a,
                            cutoffs_a,
                            photo_b,
                            cutoffs_b,
                            &mut worker.codes,
                            &mut lum_a,
                            Some(worker.lum_q.as_mut_slice()),
                            Some((grey_a.as_ref(), &mut gbuf_a)),
                            &mut lum_b,
                            Some(worker.witness_lum_q_b.as_mut_slice()),
                            Some((grey_b.as_ref(), &mut gbuf_b)),
                        );
                        let grey_arc_a = grey_pool_a.freeze(gbuf_a);
                        let grey_arc_b = grey_pool_b.freeze(gbuf_b);
                        let mut groups_a = Vec::with_capacity(specs_a.len());
                        for specs in &specs_a {
                            let built: Vec<_> = specs
                                .iter()
                                .map(|s| {
                                    PatternDetector::batch_stage_spec(
                                        s.key,
                                        s.band,
                                        s.peer_cutoff,
                                        s.history_only,
                                        s.known_empty_map,
                                    )
                                })
                                .collect();
                            groups_a.push(PatternDetector::precompute_group_rm_q_opaque(
                                &built,
                                &lum_a,
                                serial_a.lum_q_ok,
                                &serial_a.block_ranges,
                                width,
                                (serial_a.frame_min, serial_a.frame_max),
                                &serial_a.cutoff_mins,
                                worker,
                                Some(map_pool_ref),
                            ));
                        }
                        core::mem::swap(&mut worker.lum_q, &mut worker.witness_lum_q_b);
                        let mut groups_b = Vec::with_capacity(specs_b.len());
                        for specs in &specs_b {
                            let built: Vec<_> = specs
                                .iter()
                                .map(|s| {
                                    PatternDetector::batch_stage_spec(
                                        s.key,
                                        s.band,
                                        s.peer_cutoff,
                                        s.history_only,
                                        s.known_empty_map,
                                    )
                                })
                                .collect();
                            groups_b.push(PatternDetector::precompute_group_rm_q_opaque(
                                &built,
                                &lum_b,
                                serial_b.lum_q_ok,
                                &serial_b.block_ranges,
                                width,
                                (serial_b.frame_min, serial_b.frame_max),
                                &serial_b.cutoff_mins,
                                worker,
                                Some(map_pool_ref),
                            ));
                        }
                        core::mem::swap(&mut worker.lum_q, &mut worker.witness_lum_q_b);
                        Some((
                            f,
                            (Arc::new(lum_a), grey_arc_a, serial_a, groups_a),
                            (Arc::new(lum_b), grey_arc_b, serial_b, groups_b),
                        ))
                    }
                },
            );
            if let Some(verify_fn) = verify
                && !verify_failed.load(std::sync::atomic::Ordering::Relaxed)
            {
                let repeat_indices: Vec<usize> = raw_repeat
                    .iter()
                    .enumerate()
                    .filter_map(|(f, &is_rep)| is_rep.then_some(f))
                    .collect();
                if !repeat_indices.is_empty() {
                    bands.run_fine(repeat_indices, |f| {
                        if !verify_failed_ref.load(std::sync::atomic::Ordering::Relaxed)
                            && !verify_fn(
                                u64::from(entries_ref[f].number - 1),
                                entries_ref[f].frame.as_frame(),
                            )
                        {
                            verify_failed_ref.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                    });
                }
            }
            for (f, out_a, out_b) in dual_results.into_iter().flatten() {
                per_frame[f][0] = Some(out_a);
                per_frame[f][1] = Some(out_b);
            }
        } else {
            let entries_ref = &entries;
            if let Some(verify_fn) = verify {
                let verify_failed_ref = &verify_failed;
                let frame_indices: Vec<usize> = (0..batch_len).collect();
                bands.run_fine(frame_indices, |f| {
                    if !verify_failed_ref.load(std::sync::atomic::Ordering::Relaxed)
                        && !verify_fn(
                            u64::from(entries_ref[f].number - 1),
                            entries_ref[f].frame.as_frame(),
                        )
                    {
                        verify_failed_ref.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                });
            }
            let plans_ref = &photo_plans;
            let photos_ref = &photometers;
            let greys_ref = &grey_codes;
            let grey_pools_ref = &grey_code_pools;
            let raw_results = if verify_failed.load(std::sync::atomic::Ordering::Relaxed) {
                Vec::new()
            } else {
                bands.run_fine(single_items, |(f, plan_idx, group_specs, mut lum_buf)| {
                    let frame = entries_ref[f].frame.as_frame();
                    let photometer = photos_ref[plan_idx].as_ref();
                    let grey_c = greys_ref[plan_idx].as_ref();
                    let grey_pool = &grey_pools_ref[plan_idx];
                    let cutoffs = &plans_ref[plan_idx].cutoffs;
                    let checked_out = worker_pool
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .pop()
                        .unwrap_or_default();
                    let mut guard = BatchWorkerGuard {
                        pool: worker_pool,
                        max_pool,
                        worker: Some(checked_out),
                    };
                    let worker = guard.worker.as_mut().expect("checked out");
                    worker.lum_q.resize(lum_buf.len(), 0);
                    let mut gbuf = grey_pool.take_buf(grey_c.is_u8(), lum_buf.len());
                    let serial = stages::measure_photo_plane_serial(
                        frame,
                        photometer,
                        cutoffs,
                        &mut worker.codes,
                        &mut lum_buf,
                        Some(worker.lum_q.as_mut_slice()),
                        Some((grey_c, &mut gbuf)),
                    );
                    let grey_arc = grey_pool.freeze(gbuf);
                    let mut group_outs = Vec::with_capacity(group_specs.len());
                    for specs in &group_specs {
                        let built: Vec<_> = specs
                            .iter()
                            .map(|s| {
                                PatternDetector::batch_stage_spec(
                                    s.key,
                                    s.band,
                                    s.peer_cutoff,
                                    s.history_only,
                                    s.known_empty_map,
                                )
                            })
                            .collect();
                        group_outs.push(PatternDetector::precompute_group_rm_q_opaque(
                            &built,
                            &lum_buf,
                            serial.lum_q_ok,
                            &serial.block_ranges,
                            width,
                            (serial.frame_min, serial.frame_max),
                            &serial.cutoff_mins,
                            worker,
                            Some(map_pool_ref),
                        ));
                    }
                    (f, plan_idx, Arc::new(lum_buf), grey_arc, serial, group_outs)
                })
            };
            for (f, plan_idx, lum_arc, grey_arc, serial, group_outs) in raw_results {
                per_frame[f][plan_idx] = Some((lum_arc, grey_arc, serial, group_outs));
            }
        }

        let meta = entries
            .into_iter()
            .map(|e| ReplayBatchFrameMeta {
                number: e.number,
                timestamp: e.frame.as_frame().timestamp(),
                current: e.current,
                needs_area: e.needs_area,
                presence_bits: e.presence_bits,
                still_skip_mode: e.still_skip_mode,
            })
            .collect();

        PrecomputedReplayBatch {
            photo_plans,
            raw_repeat,
            meta,
            per_frame,
            verify_ok: !verify_failed.load(std::sync::atomic::Ordering::Relaxed),
        }
    }

    /// Recycles all luminance and quantized spare buffers held by an unconsumed
    /// [`PrecomputedReplayBatch`] (e.g. when pipelined Phase 2 of the previous batch triggered a
    /// trial retry or error).
    fn recycle_precomputed_replay_batch(
        &mut self,
        pre: PrecomputedReplayBatch,
        max_spares: Option<usize>,
    ) {
        let PrecomputedReplayBatch {
            photo_plans,
            per_frame,
            ..
        } = pre;
        for frame_slots in per_frame {
            for (plan_idx, slot) in frame_slots.into_iter().enumerate() {
                if let Some((lum_arc, grey_arc, _, group_outs)) = slot {
                    drop(grey_arc);
                    self.photometries[photo_plans[plan_idx].photo_idx]
                        .luminance
                        .recycle(lum_arc);
                    for gp in group_outs {
                        PatternDetector::recycle_precomputed_group_opaque(gp, &self.map_pool);
                    }
                }
            }
        }
        if let Some(cap) = max_spares {
            self.trim_replay_spares(cap);
        }
    }

    /// Consumes a [`PrecomputedReplayBatch`] sequentially in exact frame order (Phase 2), invoking
    /// `on_frame` after each frame and always recycling any unconsumed luminance buffers.
    #[expect(
        clippy::too_many_lines,
        reason = "sequential Phase-2 consumption matching exact pattern detector state transitions"
    )]
    fn consume_precomputed_replay_batch<F>(
        &mut self,
        pre: PrecomputedReplayBatch,
        kept: &mut Vec<replay::Replayed>,
        phase2_bands: Option<&Bands>,
        max_spares: Option<usize>,
        mut on_frame: F,
    ) -> Result<usize, AnalysisError>
    where
        F: FnMut(
            &mut Self,
            &mut Vec<replay::Replayed>,
            usize,
            u32,
        ) -> Result<BatchFrameAction, AnalysisError>,
    {
        enum Phase2Job<'b, 's> {
            Group {
                group: &'b mut [(usize, &'s mut PatternStage)],
                gp: Option<Box<dyn core::any::Any + Send>>,
                peer_watch: Option<(u32, crate::rule_set::CriticalDifference)>,
            },
            Detached {
                stage: &'b mut PatternStage,
                sp: Option<Box<dyn core::any::Any + Send>>,
            },
        }
        let PrecomputedReplayBatch {
            photo_plans,
            raw_repeat,
            meta,
            mut per_frame,
            verify_ok: _,
        } = pre;
        let num_plans = photo_plans.len();
        let family = |i: usize, stage: &PatternStage| stage.peer.map_or(i, |p| p.index);
        let frame_pixels = frame_pixels(self.frame);
        let mut consumed = 0_usize;
        let mut result: Result<(), AnalysisError> = Ok(());
        for (f, item) in meta.iter().enumerate() {
            for (i, stage) in self.patterns.iter_mut().enumerate() {
                if let Some(detector) = stage.detector.as_mut() {
                    detector.history_only = !item.current;
                    detector.known_empty_map =
                        !item.current && i < 8 && ((item.presence_bits >> (2 * i)) & 3) == 1;
                    detector.set_still_skip_mode(if item.current {
                        PatternDetector::STILL_FULL
                    } else {
                        item.still_skip_mode
                    });
                    if !item.needs_area {
                        detector.skip_area();
                    }
                }
            }
            let position = self.frames;
            let number = match self.clock.advance(item.timestamp) {
                Ok(number) => number,
                Err(error) => {
                    result = Err(AnalysisError::from_clock(error, position));
                    break;
                }
            };
            let mut plan_groups_pre: Vec<Option<Vec<_>>> = Vec::with_capacity(num_plans);
            if raw_repeat[f] {
                for plan in &photo_plans {
                    self.photometries[plan.photo_idx].repeat_pattern_replay(number);
                    plan_groups_pre.push(None);
                }
            } else {
                for (plan_idx, plan) in photo_plans.iter().enumerate() {
                    let (lum_arc, grey_arc, serial, group_outs) = per_frame[f][plan_idx]
                        .take()
                        .expect("non-repeat frame has precomputed photometry");
                    self.photometries[plan.photo_idx].install_precomputed_replay(
                        number,
                        lum_arc,
                        Some(grey_arc),
                        serial.frame_min,
                        serial.frame_max,
                        &serial.cutoff_mins,
                        serial.block_ranges,
                    );
                    plan_groups_pre.push(Some(group_outs));
                }
            }

            let timestamp = item.timestamp;
            let timeline = self
                .timeline
                .get_or_insert_with(|| Timeline::new(timestamp.time_base));
            timeline.push(timestamp.pts);
            let pat_number = timeline.frames();
            for stage in &mut self.patterns {
                let Some(detector) = stage.detector.as_mut() else {
                    continue;
                };
                let photometry = &self.photometries[stage.key.photometry];
                if photometry.same_luminance_as_before
                    && photometry.frame_min_luminance < photometry.frame_max_luminance
                {
                    detector.repeat(pat_number, photometry.luminance.now());
                }
            }
            measure_patterns(
                &mut self.patterns,
                &mut self.rules,
                timeline,
                i128::from(timestamp.pts),
                frame_pixels,
                self.gate,
                phase2_bands.unwrap_or(&self.bands),
                Some(kept),
            );
            self.part_from_pattern_stand_ins();

            let timeline = self
                .timeline
                .as_ref()
                .expect("the timeline was created above");
            let mut pre_by_leader: Vec<Option<Box<dyn core::any::Any + Send>>> =
                (0..self.patterns.len()).map(|_| None).collect();
            for (plan, maybe_groups) in photo_plans.iter().zip(plan_groups_pre) {
                if let Some(group_outs) = maybe_groups {
                    for (stage_indices, gp) in plan.groups.iter().zip(group_outs) {
                        if let Some(&leader) = stage_indices.first() {
                            pre_by_leader[leader] = Some(gp);
                        }
                    }
                }
            }
            let mut order: Vec<(usize, &mut PatternStage)> =
                self.patterns.iter_mut().enumerate().collect();
            order.sort_by_key(|(i, stage)| (family(*i, stage), *i));
            let groups: Vec<&mut [(usize, &mut PatternStage)]> = order
                .chunk_by_mut(|(i, a), (j, b)| family(*i, a) == family(*j, b))
                .collect();
            let photometries = &self.photometries;
            let pool: &Bands = phase2_bands.unwrap_or(&self.bands);
            let map_pool = self.map_pool.as_ref();
            let run_group =
                |staging: &mut Staging,
                 group: &mut [(usize, &mut PatternStage)],
                 mut group_pre: Option<Box<dyn core::any::Any + Send>>,
                 peer_watch: Option<(u32, crate::rule_set::CriticalDifference)>| {
                    let Some((_, leader)) = group.first() else {
                        if let Some(gp) = group_pre {
                            PatternDetector::recycle_precomputed_group_opaque(gp, map_pool);
                        }
                        return;
                    };
                    let photometry = &photometries[leader.key.photometry];
                    let lum_now = photometry.luminance.now();
                    let lum_arc = photometry.luminance.now_arc();
                    let grey_arc = photometry.replay_grey_codes.as_ref();
                    let mut previous = None;
                    for position in 0..group.len() {
                        let (before, after) = group.split_at_mut(position);
                        let (stage_idx, stage) = &mut after[0];
                        let Some(detector) = stage.detector.as_mut() else {
                            continue;
                        };
                        if position > 0
                            && stage.synced_motion_with_peer
                            && stage.peer.is_some_and(|peer| before[0].0 == peer.index)
                        {
                            let peer_det = before[0]
                                .1
                                .detector
                                .as_ref()
                                .expect("a peer pattern detector is active");
                            match peer_det.last_motion_peer_diverge() {
                                MotionPeerDiverge::None => {
                                    detector.sync_frame_from_peer_elided(peer_det);
                                    detector.check_trial_with_synced_motion(
                                        pat_number,
                                        photometry.same_luminance_as_before,
                                        timeline,
                                        peer_det,
                                    );
                                }
                                MotionPeerDiverge::CountBand(_) => {
                                    detector.detach_motion_after_count_band(
                                        peer_det, pat_number, lum_now, timeline, pool, staging,
                                    );
                                    stage.synced_motion_with_peer = false;
                                    detector.check_trial(
                                        pat_number,
                                        photometry.same_luminance_as_before,
                                        timeline,
                                        Some(peer_det),
                                    );
                                }
                                MotionPeerDiverge::SettleRepeat(pixels) => {
                                    detector.detach_motion_after_settle_repeat(
                                        peer_det, pat_number, lum_now, pool, staging, pixels,
                                    );
                                    stage.synced_motion_with_peer = false;
                                    detector.check_trial(
                                        pat_number,
                                        photometry.same_luminance_as_before,
                                        timeline,
                                        Some(peer_det),
                                    );
                                }
                            }
                            continue;
                        }
                        let shared = stage.peer.and_then(|peer| {
                            let peer_stage = &before[0].1;
                            let peer_det = peer_stage
                                .detector
                                .as_ref()
                                .expect("a peer pattern detector is active");
                            let within_frame_disagrees =
                                peer_stage.key.critical_difference.can_disagree_within(
                                    stage.key.critical_difference,
                                    photometry.frame_min_at_or_above(peer.cutoff),
                                    photometry.frame_max_luminance,
                                );
                            let use_peer = !within_frame_disagrees
                                || (stage.last_frame_pair_identical
                                    && before[0].0 == peer.index
                                    && (!peer_det.last_map_elided() || detector.history_only));
                            use_peer.then_some(SharedPeer {
                                detector: peer_det,
                                synced_state: stage.synced_with_peer,
                            })
                        });
                        let critical = stage.key.critical_difference;
                        detector.reuse_min = stage.peer.and_then(|peer| {
                            if previous != Some(peer.index)
                                || shared.is_some()
                                || critical.bright_state_contrast.is_some()
                                || before[0]
                                    .1
                                    .key
                                    .critical_difference
                                    .bright_state_contrast
                                    .is_some()
                            {
                                return None;
                            }
                            peer.cutoff.checked_add(
                                critical
                                    .least_change_cd_m2
                                    .checked_mul(crate::photometry::LUMINANCE_UNITS_PER_CD_M2)?,
                            )
                        });
                        previous = (stage.peer.is_none()
                            && !photometry.same_luminance_as_before
                            && critical.has_possible_edge(
                                photometry.frame_min_luminance,
                                photometry.frame_max_luminance,
                            ))
                        .then_some(*stage_idx);
                        let same_photo_peer = stage.peer.and_then(|peer| {
                            (before.first().is_some_and(|b| b.0 == peer.index))
                                .then(|| before[0].1.detector.as_ref())
                                .flatten()
                        });
                        detector.peer_motion_watch =
                            (position == 0).then_some(peer_watch).flatten();
                        detector.scan_with_precomputed_opaque(
                            pat_number,
                            lum_now,
                            photometry.same_luminance_as_before,
                            (
                                photometry.frame_min_luminance,
                                photometry.frame_max_luminance,
                            ),
                            timeline,
                            pool,
                            staging,
                            group_pre.as_deref_mut(),
                            position,
                            shared,
                            same_photo_peer,
                            lum_arc.as_ref(),
                            grey_arc,
                            Some(map_pool),
                        );
                        detector.peer_motion_watch = None;
                        detector.reuse_min = None;
                        detector.check_trial(
                            pat_number,
                            photometry.same_luminance_as_before,
                            timeline,
                            shared.filter(|s| s.synced_state).map(|s| s.detector),
                        );
                    }
                    if let Some(gp) = group_pre {
                        PatternDetector::recycle_precomputed_group_opaque(gp, map_pool);
                    }
                };
            let run_detached_stage =
                |staging: &mut Staging,
                 stage: &mut PatternStage,
                 mut stage_pre: Option<Box<dyn core::any::Any + Send>>| {
                    let Some(detector) = stage.detector.as_mut() else {
                        if let Some(sp) = stage_pre {
                            PatternDetector::recycle_precomputed_group_opaque(sp, map_pool);
                        }
                        return;
                    };
                    let photometry = &photometries[stage.key.photometry];
                    let lum_now = photometry.luminance.now();
                    let lum_arc = photometry.luminance.now_arc();
                    let grey_arc = photometry.replay_grey_codes.as_ref();
                    detector.peer_motion_watch = None;
                    detector.reuse_min = None;
                    detector.scan_with_precomputed_opaque(
                        pat_number,
                        lum_now,
                        photometry.same_luminance_as_before,
                        (
                            photometry.frame_min_luminance,
                            photometry.frame_max_luminance,
                        ),
                        timeline,
                        pool,
                        staging,
                        stage_pre.as_deref_mut(),
                        0,
                        None,
                        None,
                        lum_arc.as_ref(),
                        grey_arc,
                        Some(map_pool),
                    );
                    detector.check_trial(
                        pat_number,
                        photometry.same_luminance_as_before,
                        timeline,
                        None,
                    );
                    if let Some(sp) = stage_pre {
                        PatternDetector::recycle_precomputed_group_opaque(sp, map_pool);
                    }
                };
            let can_split_detached = pool.thread_count() >= 3 && frame_pixels <= 2_100_000;
            let mut jobs: Vec<Phase2Job<'_, '_>> = Vec::with_capacity(groups.len() + 1);
            for group in groups {
                let mut gp = group
                    .first()
                    .and_then(|(leader_idx, _)| pre_by_leader[*leader_idx].take());
                let Some((_, leader)) = group.first() else {
                    if let Some(gp) = gp {
                        PatternDetector::recycle_precomputed_group_opaque(gp, map_pool);
                    }
                    continue;
                };
                let photometry = &photometries[leader.key.photometry];
                let (pair_identical, post_agree_mask, crit_a, crit_b) = gp.as_deref().map_or(
                    (false, 0, None, None),
                    PatternDetector::precomputed_group_meta,
                );
                let peer_watch = sync_group_peers_before_scan(
                    group,
                    photometry,
                    pat_number,
                    timeline,
                    pair_identical,
                    post_agree_mask,
                    crit_a,
                    crit_b,
                );
                let split_this_group = can_split_detached
                    && group.len() >= 2
                    && peer_watch.is_none()
                    && group[1..].iter().enumerate().all(|(off, (_, st))| {
                        let pos = off + 1;
                        !st.synced_with_peer
                            && !st.synced_motion_with_peer
                            && !st.last_frame_pair_identical
                            && match gp.as_deref() {
                                Some(any) => {
                                    PatternDetector::precomputed_group_can_split_stage(any, pos)
                                }
                                None => st.detector.as_ref().is_some_and(|d| {
                                    d.will_reuse_map(
                                        pat_number,
                                        photometry.same_luminance_as_before,
                                    )
                                }),
                            }
                    });
                if split_this_group {
                    let (head, tail) = group.split_at_mut(1);
                    let mut tail_pres: Vec<Option<Box<dyn core::any::Any + Send>>> =
                        Vec::with_capacity(tail.len());
                    for off in 0..tail.len() {
                        let sp = gp.as_deref_mut().and_then(|any| {
                            PatternDetector::take_precomputed_stage_opaque(any, off + 1)
                        });
                        tail_pres.push(sp);
                    }
                    jobs.push(Phase2Job::Group {
                        group: head,
                        gp,
                        peer_watch: None,
                    });
                    for ((_, st), sp) in tail.iter_mut().zip(tail_pres) {
                        jobs.push(Phase2Job::Detached { stage: st, sp });
                    }
                } else {
                    jobs.push(Phase2Job::Group {
                        group,
                        gp,
                        peer_watch,
                    });
                }
            }
            if jobs.len() > 1 && !pool.is_single_threaded() && frame_pixels <= 2_100_000 {
                pool.run(jobs, |job| match job {
                    Phase2Job::Group {
                        group,
                        gp,
                        peer_watch,
                    } => {
                        let mut replay = group
                            .first_mut()
                            .and_then(|(_, stage)| stage.detector.as_mut())
                            .map_or_default(PatternDetector::take_replay_scratch);
                        let mut owned_staging = replay.take_staging();
                        run_group(&mut owned_staging, group, gp, peer_watch);
                        replay.put_staging(owned_staging);
                        if let Some((_, stage)) = group.first_mut()
                            && let Some(det) = stage.detector.as_mut()
                        {
                            det.put_replay_scratch(replay);
                        }
                    }
                    Phase2Job::Detached { stage, sp } => {
                        let mut replay = stage
                            .detector
                            .as_mut()
                            .map_or_default(PatternDetector::take_replay_scratch);
                        let mut owned_staging = replay.take_staging();
                        run_detached_stage(&mut owned_staging, stage, sp);
                        replay.put_staging(owned_staging);
                        if let Some(det) = stage.detector.as_mut() {
                            det.put_replay_scratch(replay);
                        }
                    }
                });
            } else {
                for job in jobs {
                    match job {
                        Phase2Job::Group {
                            group,
                            gp,
                            peer_watch,
                        } => run_group(&mut self.pattern_staging, group, gp, peer_watch),
                        Phase2Job::Detached { stage, sp } => {
                            run_detached_stage(&mut self.pattern_staging, stage, sp);
                        }
                    }
                }
            }
            self.frames += 1;
            consumed += 1;
            match on_frame(self, kept, f, item.number) {
                Ok(BatchFrameAction::Continue) => {}
                Ok(BatchFrameAction::Stop) => break,
                Err(err) => {
                    result = Err(err);
                    break;
                }
            }
        }

        // Recycle any unconsumed luminance buffers (e.g. after trial retry or cancellation).
        for frame_slots in per_frame {
            for (plan_idx, slot) in frame_slots.into_iter().enumerate() {
                if let Some((lum_arc, grey_arc, _, group_outs)) = slot {
                    drop(grey_arc);
                    self.photometries[photo_plans[plan_idx].photo_idx]
                        .luminance
                        .recycle(lum_arc);
                    for gp in group_outs {
                        PatternDetector::recycle_precomputed_group_opaque(gp, &self.map_pool);
                    }
                }
            }
        }
        if let Some(cap) = max_spares {
            self.trim_replay_spares(cap);
        }

        result.map(|()| consumed)
    }

    /// Like [`Self::analyse_patterns_batch`], with optional Phase-2 `Bands` override (to avoid
    /// nested Rayon oversubscription when many stretch workers are active), optional shared
    /// worker scratch pool (capped to `max_pool`), and optional replay spare cap.
    fn analyse_patterns_batch_with<F>(
        &mut self,
        items: &[BatchReplayInput<'_>],
        kept: &mut Vec<replay::Replayed>,
        phase2_bands: Option<&Bands>,
        shared_worker_pool: Option<(
            &std::sync::Mutex<Vec<crate::pattern::ReplayBatchWorkerScratch>>,
            usize,
        )>,
        max_spares: Option<usize>,
        mut on_frame: F,
    ) -> Result<usize, AnalysisError>
    where
        F: FnMut(
            &mut Self,
            &mut Vec<replay::Replayed>,
            usize,
        ) -> Result<BatchFrameAction, AnalysisError>,
    {
        if items.is_empty() {
            return Ok(0);
        }
        let entries: Vec<ReplayBatchEntry<'_>> = items
            .iter()
            .enumerate()
            .map(|(idx, item)| ReplayBatchEntry {
                number: u32::try_from(idx).unwrap_or(0),
                frame: BatchFrame::Borrowed(item.frame),
                current: item.current,
                needs_area: item.needs_area,
                presence_bits: item.presence_bits,
                still_skip_mode: PatternDetector::STILL_FULL,
            })
            .collect();
        let prepared = self.prepare_replay_batch(entries, 0, true, phase2_bands)?;
        let local_worker_pool = if shared_worker_pool.is_none() {
            let saved_workers = self
                .patterns
                .iter_mut()
                .find_map(|s| s.detector.as_mut())
                .map_or_default(PatternDetector::take_batch_workers);
            Some(std::sync::Mutex::new(saved_workers))
        } else {
            None
        };
        let (worker_pool, max_pool) = match shared_worker_pool {
            Some((pool, cap)) => (pool, cap),
            None => (
                local_worker_pool.as_ref().expect("initialized above"),
                self.bands.thread_count().clamp(1, 2),
            ),
        };
        let pre =
            Self::run_precompute_replay_batch(prepared, &self.bands, worker_pool, max_pool, None);
        if let Some(local_pool) = local_worker_pool {
            let returned_workers = local_pool
                .into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(det) = self.patterns.iter_mut().find_map(|s| s.detector.as_mut()) {
                det.put_batch_workers(returned_workers);
            }
        }
        self.consume_precomputed_replay_batch(
            pre,
            kept,
            phase2_bands,
            max_spares,
            |analyzer, kept, idx, _| on_frame(analyzer, kept, idx),
        )
    }

    /// Re-enables `synced_with_peer` and `synced_motion_with_peer` on detached peer stages in
    /// detailed/replay mode whenever both peer and follower currently hold empty/compatible state.
    pub(super) fn try_resync_pattern_peers(&mut self) {
        if self.ledger.is_some() {
            return;
        }
        let timeline = self.timeline.as_ref();
        let number = timeline.map_or(0, Timeline::frames);
        for index in 0..self.patterns.len() {
            if self.patterns[index].stand_in.is_some() {
                continue;
            }
            let Some(peer) = self.patterns[index].peer else {
                continue;
            };
            let (before, after) = self.patterns.split_at_mut(index);
            if let (Some(peer_det), Some(self_det)) = (
                before[peer.index].detector.as_ref(),
                after[0].detector.as_ref(),
            ) {
                if !after[0].synced_with_peer
                    && self_det.can_resync_stillness_and_plateau_with(peer_det)
                {
                    after[0].synced_with_peer = true;
                }
                if after[0].synced_with_peer
                    && !after[0].synced_motion_with_peer
                    && self_det.can_resync_motion_with(peer_det, timeline, number)
                {
                    after[0].synced_motion_with_peer = true;
                }
            }
        }
    }

    /// Detaches any pattern stage whose stand-in can now disagree with it on
    /// the luminances seen up through the newest frame. In Pass-1 ledger mode, also breaks
    /// `stillness`/`plateau` sharing once a single frame can disagree within-frame; in detailed /
    /// replay mode (`self.ledger.is_none()`), per-frame peer sync and detach run in
    /// [`sync_group_peers_before_scan`] AFTER `pair_identical` is known.
    fn part_from_pattern_stand_ins(&mut self) {
        let detailed = self.ledger.is_none();
        for index in 0..self.patterns.len() {
            if let Some(stand_in) = self.patterns[index].stand_in {
                let stage_critical = self.patterns[index].key.critical_difference;
                let stand_in_critical = self.patterns[stand_in.index].key.critical_difference;
                let photometry = &self.photometries[self.patterns[index].key.photometry];
                if !stand_in_critical.can_disagree_within(
                    stage_critical,
                    photometry.min_at_or_above(stand_in.cutoff),
                    photometry.video_max_luminance,
                ) {
                    continue;
                }
                let mut cloned = self.patterns[stand_in.index]
                    .detector
                    .as_ref()
                    .expect("a stand-in pattern detector is active")
                    .clone();
                cloned.key = self.patterns[index].key;
                // The stand-in's note that this frame has no pattern doesn't hold for this rule set.
                cloned.known_empty_map = false;
                self.patterns[index].detector = Some(cloned);
                self.patterns[index].stand_in = None;
                self.patterns[index].synced_with_peer = true;
                self.patterns[index].synced_motion_with_peer = detailed;
                self.patterns[index].last_frame_pair_identical = false;
            }
            if !detailed
                && self.patterns[index].synced_with_peer
                && let Some(peer) = self.patterns[index].peer
            {
                let stage_critical = self.patterns[index].key.critical_difference;
                let peer_critical = self.patterns[peer.index].key.critical_difference;
                let photometry = &self.photometries[self.patterns[index].key.photometry];
                if peer_critical.can_disagree_within(
                    stage_critical,
                    photometry.frame_min_at_or_above(peer.cutoff),
                    photometry.frame_max_luminance,
                ) {
                    let (before, after) = self.patterns.split_at_mut(index);
                    let peer_det = before[peer.index]
                        .detector
                        .as_ref()
                        .expect("a peer pattern detector is active");
                    after[0]
                        .detector
                        .as_mut()
                        .expect("a detached pattern detector is active")
                        .sync_stillness_and_plateau_from(peer_det);
                    after[0].synced_with_peer = false;
                }
            }
        }
    }
}

/// Reconciles `synced_with_peer` and `synced_motion_with_peer` for every follower in `group`
/// right before `group[0]` (the leader) scans frame `number`, checking `pair_identical` (or
/// `stage.last_frame_pair_identical` on repeated frames) BEFORE ever detaching or cloning.
/// Returns the optional `(cutoff, follower_critical)` watch for the leader's `MotionWindow`.
#[expect(
    clippy::too_many_arguments,
    reason = "peer group, photometry, frame timing, rm_q pair agreement and post-map agreement mask"
)]
fn sync_group_peers_before_scan(
    group: &mut [(usize, &mut PatternStage)],
    photometry: &stages::PhotometryStage,
    number: u32,
    timeline: &Timeline,
    pair_identical: bool,
    post_agree_mask: u16,
    crit_a: Option<crate::rule_set::CriticalDifference>,
    crit_b: Option<crate::rule_set::CriticalDifference>,
) -> Option<(u32, crate::rule_set::CriticalDifference)> {
    if group.len() <= 1 {
        return None;
    }
    let (head, tail) = group.split_at_mut(1);
    let (leader_idx, leader_stage) = &head[0];
    let peer_det = leader_stage.detector.as_ref()?;
    let peer_crit = leader_stage.key.critical_difference;
    let mut peer_watch: Option<(u32, crate::rule_set::CriticalDifference)> = None;
    for (offset, (_, stage)) in tail.iter_mut().enumerate() {
        let pos = offset + 1;
        let Some(peer) = stage.peer else {
            continue;
        };
        if peer.index != *leader_idx {
            continue;
        }
        let Some(self_det) = stage.detector.as_mut() else {
            continue;
        };
        let stage_crit = stage.key.critical_difference;
        let within_disagrees = peer_crit.can_disagree_within(
            stage_crit,
            photometry.frame_min_at_or_above(peer.cutoff),
            photometry.frame_max_luminance,
        );
        let fresh_pair_agrees = (pos < 16 && (post_agree_mask & (1_u16 << pos)) != 0)
            || (pair_identical
                && matches!(
                    (crit_a, crit_b),
                    (Some(ca), Some(cb))
                        if (peer_crit == ca && stage_crit == cb)
                            || (peer_crit == cb && stage_crit == ca)
                ));
        let pair_identical_match = if photometry.same_luminance_as_before && number > 1 {
            let reuse_prev = stage.last_frame_pair_identical
                && (!peer_det.last_map_elided() || self_det.history_only);
            reuse_prev || fresh_pair_agrees
        } else {
            fresh_pair_agrees
        };
        let frame_agrees = !within_disagrees || pair_identical_match;
        stage.last_frame_pair_identical = frame_agrees;
        let same_mode = self_det.history_only == peer_det.history_only;
        if frame_agrees && same_mode {
            if !stage.synced_with_peer && self_det.can_resync_stillness_and_plateau_with(peer_det) {
                stage.synced_with_peer = true;
            }
            if stage.synced_with_peer
                && !stage.synced_motion_with_peer
                && self_det.can_resync_motion_with(peer_det, Some(timeline), number)
            {
                stage.synced_motion_with_peer = true;
            }
        }
        if !frame_agrees {
            if stage.synced_motion_with_peer {
                self_det.sync_all_from_peer(peer_det, true);
                stage.synced_motion_with_peer = false;
                stage.synced_with_peer = false;
            } else if stage.synced_with_peer {
                self_det.sync_stillness_and_plateau_from(peer_det);
                stage.synced_with_peer = false;
            }
        } else if !same_mode && stage.synced_motion_with_peer {
            self_det.sync_all_from_peer(peer_det, false);
            stage.synced_motion_with_peer = false;
        }
        if stage.synced_motion_with_peer {
            let want = (peer.cutoff, stage_crit);
            match peer_watch {
                None => peer_watch = Some(want),
                Some(existing) if existing == want => {}
                Some(_) => {
                    self_det.sync_all_from_peer(peer_det, false);
                    stage.synced_motion_with_peer = false;
                }
            }
        }
    }
    peer_watch
}

type GroupBoundsOut = (
    Vec<(usize, Option<(crate::pattern::Dropped, u64, u64)>)>,
    Vec<(usize, crate::pattern::BoundPlane)>,
);

/// Applies pre-scanned bounds for one photometry-independent group of active pattern stages.
#[expect(
    clippy::too_many_arguments,
    reason = "disjoint photometry group, staging, scratch pool, frame snapshots and thread pool"
)]
fn apply_prescanned_group(
    can_probe: bool,
    group: &mut [(usize, &mut PatternStage, Option<crate::pattern::PreScanned>)],
    staging: &mut Staging,
    scratch_pool: &mut Vec<crate::pattern::PreScanScratch>,
    number: u32,
    timeline: &Timeline,
    offered_end: Option<i128>,
    snapshots: &[BoundStageSnapshot],
    exceeds: &(impl Fn(u64) -> bool + Sync),
    bands: &Bands,
    compact_bands: Option<(&Bands, usize)>,
) -> GroupBoundsOut {
    let mut results = Vec::with_capacity(group.len());
    let mut recycled_all = Vec::new();
    let mut recycled_stage = Vec::new();
    let mut group_unresolved = false;
    for pos in 0..group.len() {
        let (before, after) = group.split_at_mut(pos);
        let (index, stage, ps_opt) = &mut after[0];
        let index = *index;
        let snap = &snapshots[index];
        let synced_with_peer = stage.synced_with_peer;
        let detector = stage
            .detector
            .as_mut()
            .expect("group holds only active pattern detectors");
        recycled_stage.clear();
        detector.begin_probe(
            number,
            &snap.luminance,
            can_probe && !snap.repeated,
            &mut recycled_stage,
        );
        let result = if group_unresolved {
            detector.record_unresolved_bound(
                number,
                &snap.luminance,
                &snap.block_ranges,
                snap.range,
                snap.repeated,
                ps_opt.take(),
                bands,
                &mut recycled_stage,
            );
            None
        } else {
            let peer_synced = stage.peer.and_then(|peer| {
                before
                    .iter()
                    .find(|(i, _, _)| *i == peer.index)
                    .and_then(|(_, s, _)| s.detector.as_ref())
                    .map(|det| (det, synced_with_peer))
            });
            let areas = if let Some(ps) = ps_opt.take() {
                detector.apply_prescanned_bound(
                    number,
                    timeline,
                    offered_end,
                    &snap.luminance,
                    &snap.block_ranges,
                    ps,
                    peer_synced,
                    bands,
                    compact_bands,
                    staging,
                    scratch_pool,
                    &mut recycled_stage,
                    exceeds,
                )
            } else {
                let peer = snap.peer_index.map(|peer_idx| {
                    (
                        before
                            .iter()
                            .find(|(i, _, _)| *i == peer_idx)
                            .and_then(|(_, s, _)| s.detector.as_ref())
                            .expect("an agreeing peer pattern detector is active"),
                        synced_with_peer,
                    )
                });
                detector.check_bound(
                    number,
                    timeline,
                    offered_end,
                    &snap.luminance,
                    &snap.block_ranges,
                    snap.range,
                    snap.repeated,
                    peer,
                    bands,
                    compact_bands,
                    staging,
                    scratch_pool,
                    &mut recycled_stage,
                    exceeds,
                )
            };
            if areas.is_none() {
                group_unresolved = true;
            }
            areas.map(|(d, y)| (d, y, detector.certified_mature(number)))
        };
        for plane in recycled_stage.drain(..) {
            recycled_all.push((snap.photometry, plane));
        }
        results.push((index, result));
    }
    (results, recycled_all)
}

/// Drops the chains that no exact search used during the last frames, `frames` of them new, beside the
/// analysis: giving that much memory back takes a while.
fn drop_idle_chains(stagings: [&mut Staging; 2], frames: usize, bands: &Bands) {
    for staging in stagings {
        if let Some(chains) = staging.take_idle_chains(frames) {
            bands.spawn(move || drop(chains));
        }
    }
}

/// Applies pre-scanned spatial pattern-bound results for frame `number` in strict frame order,
/// short-circuiting already-unresolved frames and parallelizing independent photometry groups
/// (e.g. `BT.1886` || `OfcomTable`) on heavy certified frames.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "pattern stages, shared/aux staging, scratch pool, timeline, snapshots, prescanned bounds, limits and pool"
)]
fn apply_prescanned_bounds_into(
    can_probe: bool,
    patterns: &mut [PatternStage],
    staging: &mut Staging,
    staging_aux: Option<&mut Staging>,
    scratch_pool: &mut Vec<crate::pattern::PreScanScratch>,
    recycled_stage: &mut Vec<crate::pattern::BoundPlane>,
    recycled_out: &mut Vec<(usize, crate::pattern::BoundPlane)>,
    number: u32,
    timeline: &Timeline,
    offered_end: Option<i128>,
    snapshots: &[BoundStageSnapshot],
    mut prescanned: Vec<Option<crate::pattern::PreScanned>>,
    limits: &[crate::rule_set::AreaLimit],
    pixels: u64,
    bands: &Bands,
    shared_bands: Option<(&Bands, usize)>,
) -> Option<Vec<(crate::pattern::Dropped, u64, u64)>> {
    let exceeds = |count| limits.iter().any(|area| area.is_exceeded(count, pixels));
    let mut any_unresolved = prescanned
        .iter()
        .any(|p| matches!(p, Some(crate::pattern::PreScanned::Unresolved(_))));

    let join_bands = shared_bands
        .map(|(b, _)| b)
        .or_else(|| (!bands.is_single_threaded()).then_some(bands));
    let suppress_light_join = shared_bands.is_some();
    if !any_unresolved && let Some(par_join_bands) = join_bands {
        let mut first_heavy_photo: Option<usize> = None;
        let mut has_two_heavy_photos = false;
        for (index, stage) in patterns.iter().enumerate() {
            if stage.detector.is_none() {
                continue;
            }
            let heavy = match prescanned[index].as_ref() {
                Some(
                    crate::pattern::PreScanned::Empty
                    | crate::pattern::PreScanned::UnderCovered { .. }
                    | crate::pattern::PreScanned::MappedZero(_)
                    | crate::pattern::PreScanned::UnderMapped { .. }
                    | crate::pattern::PreScanned::Unresolved(_),
                ) => false,
                Some(
                    crate::pattern::PreScanned::LargePresence { .. }
                    | crate::pattern::PreScanned::OverMapped { .. },
                ) => true,
                None => {
                    !suppress_light_join
                        && !snapshots[index].repeated
                        && snapshots[index].range.0 != snapshots[index].range.1
                }
            };
            if heavy {
                let photo = snapshots[index].photometry;
                match first_heavy_photo {
                    None => first_heavy_photo = Some(photo),
                    Some(p0) if p0 != photo => {
                        has_two_heavy_photos = true;
                        break;
                    }
                    _ => {}
                }
            }
        }
        if has_two_heavy_photos && let Some(photo_a) = first_heavy_photo {
            let can_partition = patterns.iter().enumerate().all(|(i, stage)| {
                if stage.detector.is_none() {
                    return true;
                }
                let in_a = snapshots[i].photometry == photo_a;
                let peer_ok = stage
                    .peer
                    .is_none_or(|p| (snapshots[p.index].photometry == photo_a) == in_a);
                let snap_peer_ok = snapshots[i]
                    .peer_index
                    .is_none_or(|p| (snapshots[p].photometry == photo_a) == in_a);
                peer_ok && snap_peer_ok
            });
            if can_partition {
                let mut group_a: Vec<(
                    usize,
                    &mut PatternStage,
                    Option<crate::pattern::PreScanned>,
                )> = Vec::with_capacity(patterns.len());
                let mut group_b: Vec<(
                    usize,
                    &mut PatternStage,
                    Option<crate::pattern::PreScanned>,
                )> = Vec::with_capacity(patterns.len());
                for (index, stage) in patterns.iter_mut().enumerate() {
                    if stage.detector.is_some() {
                        let ps = prescanned[index].take();
                        if snapshots[index].photometry == photo_a {
                            group_a.push((index, stage, ps));
                        } else {
                            group_b.push((index, stage, ps));
                        }
                    }
                }
                let mid = scratch_pool.len() / 2;
                let mut pool_b = scratch_pool.split_off(mid);
                let mut fallback_aux = Staging::default();
                let staging_b = staging_aux.unwrap_or(&mut fallback_aux);
                let ((res_a, recycled_a), (res_b, recycled_b)) = par_join_bands.join(
                    || {
                        apply_prescanned_group(
                            can_probe,
                            &mut group_a,
                            staging,
                            scratch_pool,
                            number,
                            timeline,
                            offered_end,
                            snapshots,
                            &exceeds,
                            bands,
                            shared_bands,
                        )
                    },
                    || {
                        apply_prescanned_group(
                            can_probe,
                            &mut group_b,
                            staging_b,
                            &mut pool_b,
                            number,
                            timeline,
                            offered_end,
                            snapshots,
                            &exceeds,
                            bands,
                            shared_bands,
                        )
                    },
                );
                scratch_pool.extend(pool_b);
                recycled_out.extend(recycled_a);
                recycled_out.extend(recycled_b);
                let mut bounds: Vec<Option<(crate::pattern::Dropped, u64, u64)>> =
                    vec![None; patterns.len()];
                for (index, r) in res_a.into_iter().chain(res_b) {
                    bounds[index] = r;
                }
                for (index, stage) in patterns.iter().enumerate() {
                    if stage.detector.is_none() {
                        let stand_in = stage
                            .stand_in
                            .expect("an inactive detector has a stand-in")
                            .index;
                        bounds[index] = bounds[stand_in];
                    }
                }
                return bounds.into_iter().collect();
            }
        }
    }

    let n_stages = patterns.len();
    let mut bounds_stack = [None; 8];
    let mut bounds_heap: Vec<Option<(crate::pattern::Dropped, u64, u64)>> = if n_stages > 8 {
        vec![None; n_stages]
    } else {
        Vec::new()
    };
    let bounds: &mut [Option<(crate::pattern::Dropped, u64, u64)>] = if n_stages <= 8 {
        &mut bounds_stack[..n_stages]
    } else {
        &mut bounds_heap
    };

    for index in 0..n_stages {
        let snap = &snapshots[index];
        let (before, after) = patterns.split_at_mut(index);
        let stage = &mut after[0];
        let synced_with_peer = stage.synced_with_peer;
        let result = if let Some(detector) = stage.detector.as_mut() {
            recycled_stage.clear();
            detector.begin_probe(
                number,
                &snap.luminance,
                can_probe && !snap.repeated,
                recycled_stage,
            );
            let res = if any_unresolved {
                detector.record_unresolved_bound(
                    number,
                    &snap.luminance,
                    &snap.block_ranges,
                    snap.range,
                    snap.repeated,
                    prescanned[index].take(),
                    bands,
                    recycled_stage,
                );
                None
            } else {
                let peer_synced = stage.peer.and_then(|peer| {
                    before
                        .get(peer.index)
                        .and_then(|s| s.detector.as_ref())
                        .map(|det| (det, synced_with_peer))
                });
                let areas = if let Some(ps) = prescanned[index].take() {
                    detector.apply_prescanned_bound(
                        number,
                        timeline,
                        offered_end,
                        &snap.luminance,
                        &snap.block_ranges,
                        ps,
                        peer_synced,
                        bands,
                        shared_bands,
                        staging,
                        scratch_pool,
                        recycled_stage,
                        &exceeds,
                    )
                } else {
                    let peer = snap.peer_index.map(|peer_idx| {
                        (
                            before[peer_idx]
                                .detector
                                .as_ref()
                                .expect("an agreeing peer pattern detector is active"),
                            synced_with_peer,
                        )
                    });
                    detector.check_bound(
                        number,
                        timeline,
                        offered_end,
                        &snap.luminance,
                        &snap.block_ranges,
                        snap.range,
                        snap.repeated,
                        peer,
                        bands,
                        shared_bands,
                        staging,
                        scratch_pool,
                        recycled_stage,
                        &exceeds,
                    )
                };
                if areas.is_none() {
                    any_unresolved = true;
                }
                areas.map(|(d, y)| (d, y, detector.certified_mature(number)))
            };
            for plane in recycled_stage.drain(..) {
                recycled_out.push((snap.photometry, plane));
            }
            res
        } else {
            bounds[stage
                .stand_in
                .expect("an inactive detector has a stand-in")
                .index]
        };
        bounds[index] = result;
    }
    if any_unresolved {
        return None;
    }
    let mut out = Vec::with_capacity(n_stages);
    for slot in bounds.iter() {
        out.push((*slot)?);
    }
    Some(out)
}

/// Applies pre-scanned spatial pattern-bound results for frame `number` in strict frame order.
#[expect(
    clippy::too_many_arguments,
    reason = "pattern stages, shared/aux staging, timeline, snapshots, prescanned bounds, limits and pool"
)]
fn apply_prescanned_bounds(
    can_probe: bool,
    patterns: &mut [PatternStage],
    staging: &mut Staging,
    staging_aux: Option<&mut Staging>,
    scratch_pool: &mut Vec<crate::pattern::PreScanScratch>,
    number: u32,
    timeline: &Timeline,
    offered_end: Option<i128>,
    snapshots: &[BoundStageSnapshot],
    prescanned: Vec<Option<crate::pattern::PreScanned>>,
    limits: &[crate::rule_set::AreaLimit],
    pixels: u64,
    bands: &Bands,
) -> PatternBounds {
    let mut recycled_stage = Vec::new();
    let mut recycled_all = Vec::new();
    let out = apply_prescanned_bounds_into(
        can_probe,
        patterns,
        staging,
        staging_aux,
        scratch_pool,
        &mut recycled_stage,
        &mut recycled_all,
        number,
        timeline,
        offered_end,
        snapshots,
        prescanned,
        limits,
        pixels,
        bands,
        None,
    );
    (out, recycled_all)
}

/// Evaluates all pattern bounds for frame `number`, returning either per-stage
/// `(dropped, young)` results or `None` when detailed history is required, plus
/// evicted luminance planes to return to photometry reuse pools.
#[expect(
    clippy::too_many_arguments,
    reason = "pattern stages, shared staging, timeline, snapshots, limits and thread pool"
)]
#[expect(
    clippy::too_many_lines,
    reason = "one pass over the pattern stages in order, where a stage reuses a peer, fuses its scan with a follower or scans alone; the cases share the split stage borrows and the recycled planes"
)]
fn run_pattern_bounds(
    patterns: &mut [PatternStage],
    staging: &mut Staging,
    number: u32,
    timeline: &Timeline,
    offered_end: Option<i128>,
    snapshots: &[BoundStageSnapshot],
    limits: &[crate::rule_set::AreaLimit],
    pixels: u64,
    bands: &Bands,
) -> PatternBounds {
    let exceeds = |count| limits.iter().any(|area| area.is_exceeded(count, pixels));
    let mut bounds: Vec<Option<(crate::pattern::Dropped, u64)>> = vec![None; patterns.len()];
    let mut evaluated = vec![false; patterns.len()];
    let mut scratch_pool: Vec<crate::pattern::PreScanScratch> = Vec::new();
    let mut recycled_all = Vec::new();
    let mut recycled_stage = Vec::new();
    for index in 0..patterns.len() {
        if evaluated[index] {
            continue;
        }
        evaluated[index] = true;
        let snap = &snapshots[index];
        // When a bright frame prevents whole-frame peer reuse for a following detector on the
        // same luminance plane (e.g. ITU-R BT.1702-3 + NHK/JBA on BT.1886), fuse both scans
        // so non-row gathers and agreeing lines run once.
        let paired_follower = if patterns[index].detector.is_some() && !snap.repeated {
            let least_a = patterns[index].key.least_pairs;
            ((index + 1)..patterns.len()).find(|&other| {
                !evaluated[other]
                    && patterns[other].detector.is_some()
                    && patterns[other].peer.is_some_and(|peer| peer.index == index)
                    && snapshots[other].peer_index.is_none()
                    && !snapshots[other].repeated
                    && snapshots[other].photometry == snap.photometry
                    && patterns[other].key.least_pairs == least_a
            })
        } else {
            None
        };
        if let Some(follower) = paired_follower {
            let cutoff = patterns[follower]
                .peer
                .expect("paired follower has a peer")
                .cutoff;
            let (left, right) = patterns.split_at_mut(follower);
            let first = left[index]
                .detector
                .as_mut()
                .expect("first paired detector is active");
            let second = right[0]
                .detector
                .as_mut()
                .expect("second paired detector is active");
            recycled_stage.clear();
            let areas = crate::pattern::PatternDetector::check_bound_pair(
                first,
                second,
                cutoff,
                number,
                timeline,
                offered_end,
                &snap.luminance,
                &snap.block_ranges,
                snap.range,
                bands,
                staging,
                &mut scratch_pool,
                &mut recycled_stage,
                &exceeds,
            );
            for plane in recycled_stage.drain(..) {
                recycled_all.push((snap.photometry, plane));
            }
            let (res_a, res_b) = areas.map_or((None, None), |(a, b)| (Some(a), Some(b)));
            bounds[index] = res_a;
            bounds[follower] = res_b;
            evaluated[follower] = true;
            continue;
        }
        let (before, after) = patterns.split_at_mut(index);
        let stage = &mut after[0];
        let result = if let Some(detector) = stage.detector.as_mut() {
            let synced_with_peer = stage.synced_with_peer;
            let peer = snap.peer_index.map(|peer_idx| {
                (
                    before[peer_idx]
                        .detector
                        .as_ref()
                        .expect("an agreeing peer pattern detector is active"),
                    synced_with_peer,
                )
            });
            recycled_stage.clear();
            let areas = detector.check_bound(
                number,
                timeline,
                offered_end,
                &snap.luminance,
                &snap.block_ranges,
                snap.range,
                snap.repeated,
                peer,
                bands,
                None,
                staging,
                &mut scratch_pool,
                &mut recycled_stage,
                &exceeds,
            );
            for plane in recycled_stage.drain(..) {
                recycled_all.push((snap.photometry, plane));
            }
            areas
        } else {
            bounds[stage
                .stand_in
                .expect("an inactive detector has a stand-in")
                .index]
        };
        bounds[index] = result;
    }
    (
        bounds
            .into_iter()
            .map(|b| b.map(|(d, y)| (d, y, 0)))
            .collect(),
        recycled_all,
    )
}

/// Hands the bound results of frame `number` to the rule sets that read patterns.
fn track_bounds(
    rules: &mut [RuleState],
    number: u32,
    reported: bool,
    pixels: u64,
    bounds: &[(crate::pattern::Dropped, u64, u64)],
) {
    for rule in rules {
        if let Some(state) = &mut rule.pattern {
            let (dropped, young, mature) = bounds[state.detector];
            state.track_below_limits(number, dropped, young, mature, pixels, reported);
        }
    }
}

/// Records clean pattern groups from one completed pre-scan into `temporal`, taking
/// `done.clean_groups` so each frame's clean groups are recorded at most once.
fn record_clean_groups_into(
    temporal: &mut pattern_async::TemporalPatternTracker,
    patterns: &[PatternStage],
    done: &mut PreScanOut,
) {
    let clean_groups = core::mem::take(&mut done.clean_groups);
    if clean_groups.is_empty() {
        return;
    }
    for (stage_idx, cg_opt) in clean_groups.iter().enumerate() {
        if let Some(cg) = cg_opt {
            temporal.record_clean(done.number, stage_idx, cg);
        } else if let Some(peer) = done.snapshots[stage_idx].peer_index
            && let Some(peer_cg) = clean_groups.get(peer).and_then(Option::as_ref)
            && patterns[stage_idx].key.least_pairs == patterns[peer].key.least_pairs
            && patterns[stage_idx].band == patterns[peer].band
        {
            temporal.record_clean(done.number, stage_idx, peer_cg);
        }
    }
}

/// The index of the pattern stage currently serving `index`.
fn pattern_for(stages: &[PatternStage], index: usize) -> usize {
    stages[index]
        .stand_in
        .map_or(index, |stand_in| stand_in.index)
}

/// Measures the patterns of the frame each detector scanned last, which
/// ended at `end` in ticks of the timeline, and hands them to the rule sets
/// that read the detector, with whether `gate` reports the frame. The
/// pixels are measured on the threads of `bands`. With `kept`, the
/// patterns go there instead, for rule sets of another analysis.
#[expect(
    clippy::too_many_arguments,
    reason = "detectors, their readers, the frame's end and size, the gate, threads and the replay's list"
)]
fn measure_patterns(
    detectors: &mut [PatternStage],
    rules: &mut [RuleState],
    timeline: &Timeline,
    end: i128,
    frame_pixels: u64,
    gate: Gate,
    bands: &Bands,
    kept: Option<&mut Vec<replay::Replayed>>,
) {
    let mapping: Vec<usize> = (0..detectors.len())
        .map(|index| pattern_for(detectors, index))
        .collect();
    let mut replayed = kept
        .is_some()
        .then(|| replay::Replayed::new(mapping.clone()));
    for index in 0..detectors.len() {
        let (before, after) = detectors.split_at_mut(index);
        let stage = &mut after[0];
        let Some(detector) = stage.detector.as_mut() else {
            continue;
        };
        let measured = if stage.synced_motion_with_peer {
            let peer = stage.peer.expect("synced stage has a peer");
            let peer_det = before[peer.index]
                .detector
                .as_mut()
                .expect("a peer pattern detector is active");
            peer_det.ensure_plateau_claims(bands);
            detector.measure_with_synced_peer(end, timeline, bands, peer_det)
        } else {
            let shared_claims = stage.synced_with_peer.then(|| {
                let peer = stage.peer.expect("synced stage has a peer");
                let peer_det = before[peer.index]
                    .detector
                    .as_mut()
                    .expect("a peer pattern detector is active");
                peer_det.ensure_plateau_claims(bands);
                (peer_det.plateau_claims(), peer_det.has_plateau_claims())
            });
            detector.measure_with_claims(end, timeline, bands, shared_claims)
        };
        let Some(measured) = measured else {
            continue;
        };
        if let Some(replayed) = &mut replayed {
            replayed.keep(index, measured.to_owned());
            continue;
        }
        let reported = gate.reports(FrameTime {
            frame: gate.position(measured.number),
            timestamp: timeline.timestamp(measured.number),
        });
        for state in rules.iter_mut().filter_map(|rule| rule.pattern.as_mut()) {
            if mapping[state.detector] == index {
                state.track(&measured, frame_pixels, reported);
            }
        }
    }
    if let (Some(kept), Some(replayed)) = (kept, replayed)
        && !replayed.is_empty()
    {
        kept.push(replayed);
    }
}

/// The oldest frame the newest frame is compared with under `lookback`: the
/// frame before the oldest frame at most `lookback` old.
///
/// A screen shows a frame until the next one replaces it. So the frame
/// before the oldest one inside the lookback was on screen when the lookback
/// began, and a change away from it first shows inside the lookback. Reading
/// it makes the lookback run from the first frame that shows a change, which
/// is how the source of the 66 ms measures them. Without it a change over two
/// frames would count at 60 frames per second and not at 30, and a video
/// below 15 frames per second would have no transition at all, see
/// `docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md`.
/// The first frames of a video have no frame before the oldest one, and
/// are compared from the first frame.
fn oldest_frame_compared(clock: &Clock, lookback: Interval) -> FrameNumber {
    clock
        .oldest_within(lookback, Edge::Inside)
        .saturating_sub(1)
        .max(FIRST_FRAME_NUMBER)
}

#[cfg(test)]
mod tests {
    use super::Analyzer;
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
    use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, RuleSet};
    use crate::viewing_condition::ViewingCondition;

    fn run_sequence(
        rule_sets: &[RuleSet],
        frames: &[Vec<u16>],
        width: u32,
        height: u32,
    ) -> Vec<super::RuleSetResult> {
        let format = FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 30).expect("30 fps");
        let mut analyzer =
            Analyzer::new(rule_sets, ViewingCondition::Default, format).expect("analyzer");
        for (i, samples) in frames.iter().enumerate() {
            let pts = i64::try_from(i).expect("pts");
            let frame = Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PackedRgb(samples.clone()),
            )
            .expect("frame");
            analyzer.push(&frame).expect("push");
        }
        analyzer.finish().expect("finish").results
    }

    fn stripe_frame(width: usize, height: usize, dark: u16, light: u16, shift: usize) -> Vec<u16> {
        let mut out = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                let v = if ((x + shift) / 4).is_multiple_of(2) {
                    light
                } else {
                    dark
                };
                out.extend_from_slice(&[v, v, v]);
            }
            let _ = y;
        }
        out
    }

    #[test]
    fn detached_nhk_pattern_sharing_matches_independent_analyzers() {
        // 160 cd/m2 in sRGB (white = 200 cd/m2) is ~231 in 8-bit.
        // 232 (~162 cd/m2) vs 255 (200 cd/m2) differs by ~38 cd/m2 with darker >= 160 cd/m2,
        // which NHK/JBA counts and ITU-R BT.1702-3 does not.
        let (width, height) = (128, 64);

        // Scenario 1: cross-frame pulse above 160 cd/m2 (detaches stand_in, keeps synced_with_peer
        // because no single frame has both >= 160 and >= +20 above it — dark stripes at 0, light
        // stripes pulsing between 232 and 255).
        let mut cross_frame = Vec::new();
        for f in 0..24 {
            let light = if (f / 2) % 2 == 0 { 232 } else { 255 };
            cross_frame.push(stripe_frame(width, height, 0, light, 0));
        }

        // Scenario 2: bright within-frame stripes (232 vs 255 -> within-frame disagreement, breaks
        // synced_with_peer), followed by dark stripes (0 vs 200 -> within-frame agreement, shares
        // scan_map while keeping independent stillness/plateau/motion), then bright again.
        let mut mixed = Vec::new();
        for f in 0..10 {
            mixed.push(stripe_frame(width, height, 232, 255, f % 2));
        }
        for f in 0..12 {
            mixed.push(stripe_frame(width, height, 0, 200, f % 2));
        }
        for f in 0..10 {
            mixed.push(stripe_frame(width, height, 232, 255, 0));
            let _ = f;
        }

        for frames in [&cross_frame, &mixed] {
            let w = u32::try_from(width).expect("width fits in u32");
            let h = u32::try_from(height).expect("height fits in u32");
            let combined = run_sequence(&[ITU_R_BT1702_3, NHK_JBA_2020], frames, w, h);
            let itu_alone = run_sequence(&[ITU_R_BT1702_3], frames, w, h);
            let nhk_alone = run_sequence(&[NHK_JBA_2020], frames, w, h);
            assert_eq!(combined[0], itu_alone[0], "ITU-R mismatch");
            assert_eq!(combined[1], nhk_alone[0], "NHK/JBA mismatch");
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test exercises repeats, history_only->active transitions, stand-in detachment, surviving/dropped tiles, plateaus, early-stop recycling, and end-to-end ParallelAnalyzer parity"
    )]
    fn batch_parallel_replay_matches_sequential_bit_for_bit() {
        use core::num::NonZeroUsize;
        use std::sync::Arc;

        use super::{BatchFrameAction, BatchReplayInput, ParallelAnalyzer};
        use crate::bands::Bands;
        use crate::frame::ChromaSubsampling;
        use crate::rule_set::RULE_SETS;

        let width = 128_usize;
        let height = 96_usize;
        let format = FrameFormat {
            width: u32::try_from(width).expect("width"),
            height: u32::try_from(height).expect("height"),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 24).expect("24 fps");
        let cw = width.div_ceil(2);
        let ch = height.div_ceil(2);

        let make_yuv = |pts: i64, kind: u8| -> Frame {
            let mut y = vec![16_u8; width * height];
            let mut cb = vec![128_u8; cw * ch];
            let mut cr = vec![128_u8; cw * ch];
            match kind {
                // Dark uniform (empty map, no possible edges).
                0 => {
                    y.fill(24);
                }
                // Horizontal + vertical stripes + checkerboard quadrant + moving plateau.
                1 | 2 => {
                    let shift = usize::from(kind - 1);
                    for r in 0..height {
                        for c in 0..width {
                            y[r * width + c] = if r < 48 && c < 64 {
                                if ((c + shift) / 4).is_multiple_of(2) {
                                    200
                                } else {
                                    20
                                }
                            } else if r < 48 {
                                if ((c / 3) + (r / 3)).is_multiple_of(2) {
                                    195
                                } else {
                                    25
                                }
                            } else if c < 64 {
                                if ((r + shift) / 4).is_multiple_of(2) {
                                    200
                                } else {
                                    20
                                }
                            } else if ((c + r + shift) / 4).is_multiple_of(2) {
                                190
                            } else {
                                20
                            };
                        }
                    }
                }
                // Bright (> 160 cd/m2) stripes: detaches NHK/JBA stand-in and forces within-frame
                // disagreement (ITU-R ignores 215 vs 235; NHK/JBA counts it) plus noisy dropped tiles.
                3 | 4 => {
                    let shift = usize::from(kind - 3);
                    let mut rng = 0x9e37_79b9_7f4a_7c15_u64 ^ u64::from(kind);
                    for r in 0..height {
                        for c in 0..width {
                            y[r * width + c] = if r < 48 {
                                if ((c + shift) / 4).is_multiple_of(2) {
                                    235
                                } else {
                                    212
                                }
                            } else if c < 64 {
                                if ((c + shift) / 5).is_multiple_of(2) {
                                    235
                                } else {
                                    16
                                }
                            } else {
                                rng ^= rng << 13;
                                rng ^= rng >> 7;
                                rng ^= rng << 17;
                                if (rng & 1) == 0 { 220 } else { 20 }
                            };
                        }
                    }
                }
                // Reversing bounded flat stripes for PlateauMotion candidate verification.
                _ => {
                    let shift = usize::from(kind - 5);
                    for r in 0..height {
                        for c in 0..width {
                            y[r * width + c] = if (8..120).contains(&c) && (8..88).contains(&r) {
                                if ((c + shift) / 5).is_multiple_of(2) {
                                    230
                                } else {
                                    16
                                }
                            } else {
                                120
                            };
                        }
                    }
                }
            }
            // Non-grey tint in last chroma row so all frames stay non-grey.
            cb[(ch - 1) * cw..ch * cw].fill(104);
            cr[(ch - 1) * cw..ch * cw].fill(152);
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
            .expect("valid YCbCr8 frame")
        };

        // Sequence exercises: empty -> stripes -> repeats -> history_only->active repeat ->
        // bright >160 detachment & divergence -> re-agreement -> reversing plateaus -> empty.
        let kinds: [u8; 40] = [
            0, 0, 1, 1, 2, 1, 1, 1, // 0..8
            3, 3, 4, 3, 3, 2, 2, 1, // 8..16 (bright detach + repeat)
            5, 6, 5, 5, 6, 5, 6, 5, // 16..24 (reversing bounded flat stripes)
            0, 0, 0, 1, 1, 1, 3, 4, // 24..32 (gap + repeat + bright)
            3, 3, 2, 1, 1, 0, 0, 0, // 32..40
        ];
        // Mix of history_only (`current == false`) and active (`current == true`), including
        // exact repeats across `history_only -> active` (e.g. 6->7, 11->12, 28->29, 32->33).
        let currents: [bool; 40] = [
            false, false, false, true, true, true, false, true, //
            false, true, true, false, true, true, false, true, //
            false, false, true, true, true, true, true, true, //
            false, false, false, false, false, true, true, true, //
            false, true, true, false, true, true, false, false,
        ];
        let presence_bits: [u16; 40] = core::array::from_fn(|i| {
            // Mark empty frames as known_empty_map (code 1 on stages 0..4).
            if kinds[i] == 0 { 0x0055 } else { 0 }
        });

        let frames: Vec<Frame> = kinds
            .iter()
            .enumerate()
            .map(|(i, &k)| make_yuv(i64::try_from(i).expect("pts"), k))
            .collect();

        // 1. Direct differential comparison: multi-threaded `analyse_patterns_batch` (B = 8,
        // including a mid-batch `BatchFrameAction::Stop` at frame 19) vs single-threaded
        // sequential `analyse_patterns` across all 6 standards.
        let seq_bands = Arc::new(Bands::new(width));
        let par_bands = Arc::new(
            Bands::with_threads(width, NonZeroUsize::new(16).expect("16 threads")).expect("pool"),
        );
        let mut seq =
            Analyzer::new_patterns_only(&RULE_SETS, ViewingCondition::Default, format, seq_bands)
                .expect("seq analyzer");
        let mut par =
            Analyzer::new_patterns_only(&RULE_SETS, ViewingCondition::Default, format, par_bands)
                .expect("par analyzer");
        assert!(par.can_batch_pattern_replay());
        assert_eq!(par.batch_replay_chunk_size(), 4);

        let mut seq_kept = Vec::new();
        for (i, frame) in frames.iter().enumerate() {
            let current = currents[i];
            let needs_area = i > 0 && currents[i - 1];
            let bits = presence_bits[i];
            for (s, stage) in seq.patterns.iter_mut().enumerate() {
                if let Some(det) = stage.detector.as_mut() {
                    det.history_only = !current;
                    det.known_empty_map = !current && s < 8 && ((bits >> (2 * s)) & 3) == 1;
                    if !needs_area {
                        det.skip_area();
                    }
                }
            }
            seq.analyse_patterns(frame, Some(&mut seq_kept))
                .expect("seq frame");
        }
        seq.end_patterns(None, &mut seq_kept).expect("seq end");

        let mut par_kept = Vec::new();
        let mut idx = 0_usize;
        let mut did_early_stop = false;
        while idx < frames.len() {
            let end = (idx + 8).min(frames.len());
            let items: Vec<BatchReplayInput<'_>> = (idx..end)
                .map(|i| BatchReplayInput {
                    frame: &frames[i],
                    current: currents[i],
                    needs_area: i > 0 && currents[i - 1],
                    presence_bits: presence_bits[i],
                })
                .collect();
            let consumed = par
                .analyse_patterns_batch(&items, &mut par_kept, |_, _, off| {
                    let abs = idx + off;
                    if abs == 19 && !did_early_stop {
                        did_early_stop = true;
                        return Ok(BatchFrameAction::Stop);
                    }
                    Ok(BatchFrameAction::Continue)
                })
                .expect("par batch");
            idx += consumed;
        }
        assert!(did_early_stop, "mid-batch early stop must have exercised");
        par.end_patterns(None, &mut par_kept).expect("par end");

        assert_eq!(
            format!("{par_kept:?}"),
            format!("{seq_kept:?}"),
            "batch-parallel replay Measured/Dropped/Held/Dots must match sequential bit-for-bit"
        );

        // 2. End-to-end ParallelAnalyzer (16 threads -> B = 8) vs single-threaded Analyzer
        // across all 6 standards with in-memory window replay.
        let mut direct =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("direct");
        for f in &frames {
            direct.push(f).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(16).expect("16 threads"),
            true,
            1 << 22,
        )
        .expect("parallel");
        parallel.keep_recent(1 << 24);
        parallel
            .feed_with_pictures(
                |offer| {
                    for (i, frame) in frames.iter().enumerate() {
                        let next = frames.get(i + 1).map(Frame::timestamp);
                        offer(frame.clone(), next).expect("offer");
                    }
                },
                |_, _| {},
            )
            .expect("feed_with_pictures");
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
        assert_eq!(
            actual, expected,
            "end-to-end 16-thread batch replay report mismatch"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end differential test over 40 mixed stripe, repeat, and unresolved frames"
    )]
    fn apply_prescanned_bounds_parallel_photometries_matches_single_threaded_bit_exact() {
        use std::num::NonZeroUsize;
        use std::sync::Arc;

        use crate::bands::Bands;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{ChromaSubsampling, FieldOrder, TimeBase};
        use crate::pattern::{BoundPlane, Staging, Timeline};
        use crate::rule_set::RULE_SETS;

        let width = 128_usize;
        let height = 96_usize;
        let pixels = width * height;
        let format = FrameFormat {
            width: u32::try_from(width).unwrap(),
            height: u32::try_from(height).unwrap(),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                matrix: Matrix::Bt709,
                range: Range::Narrow,
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 30).expect("30fps");
        let make_frame = |idx: i64, stripe_rows: usize, hi: u8| {
            let mut y = vec![16_u8; pixels];
            for row in 0..stripe_rows {
                for x in 0..width {
                    y[row * width + x] = if (x / 2) % 2 == 0 { hi } else { 16 };
                }
            }
            Arc::new(
                Frame::new(
                    format,
                    Timestamp {
                        pts: idx,
                        time_base,
                    },
                    Pixels::PlanarYCbCr8 {
                        subsampling: ChromaSubsampling::Cs420,
                        y,
                        cb: vec![128_u8; (width / 2) * (height / 2)],
                        cr: vec![128_u8; (width / 2) * (height / 2)],
                    },
                )
                .expect("frame"),
            )
        };
        // Mix heavy two-photometry stripe frames (LargePresence/OverMapped), UnderCovered frames,
        // repeated frames, and empty frames so both parallel photometry-0||photometry-1
        // `apply_prescanned_bounds` and `mature_pixels` bridge pre-scan are exercised.
        let mut frames = Vec::new();
        for i in 0_i64..40 {
            let (rows, hi) = match i {
                4..=9 => (height / 4, 220), // UnderCovered / Luminance bridge frames
                10..=22 => (height, 235),   // Heavy stripes + repeats on both BT.1886 & OfcomTable
                28..=34 => (height, 180),   // Medium-brightness stripes
                _ => (0, 16),               // Clean empty gaps
            };
            frames.push(make_frame(i, rows, hi));
        }

        let mut seq_a = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("seq");
        let mut par_a = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("par");
        let par_bands =
            Bands::with_threads(width, NonZeroUsize::new(4).expect("4 threads")).expect("pool");
        let seq_bands = Bands::new(width);
        let limits = seq_a.pattern_area_limits();
        let frame_px = super::frame_pixels(seq_a.frame);

        // Activate all pattern stages in both analyzers so Photometry 0 (stages 0,1) and
        // Photometry 1 (stage 2) run independently.
        for a in [&mut seq_a, &mut par_a] {
            for idx in 0..a.patterns.len() {
                if a.patterns[idx].detector.is_none() {
                    let pi = a.patterns[idx].key.photometry;
                    let grey =
                        crate::pattern::GreyCodes::new(a.photometries[pi].photometer.grey_levels());
                    a.patterns[idx].stand_in = None;
                    a.patterns[idx].activate(grey);
                }
            }
        }

        let mut timeline = Timeline::new(time_base);
        let mut seq_scratch_pool = Vec::new();
        let mut par_scratch_pool = Vec::new();
        let mut par_staging_aux = Staging::default();
        let mut prescan_scratch = crate::pattern::PreScanScratch::default();

        for (i, frame) in frames.iter().enumerate() {
            let number = u32::try_from(i + 1).expect("u32");
            timeline.push(frame.timestamp().pts);
            let offered_end = Some(i128::from(frame.timestamp().pts + 1));

            let mut rgb = vec![[0_u8; 3]; pixels];
            crate::conversion::rgb_band_into_8(frame, 0, &mut rgb);
            let mut planes = Vec::new();
            let mut blocks_vec = Vec::new();
            let mut ranges_vec = Vec::new();
            for ph in &seq_a.photometries {
                let mut lum = vec![0_u32; pixels];
                let mut red = vec![false; pixels];
                let (lo, hi, _) = ph
                    .photometer
                    .measure_band_own_8(&rgb, &mut lum, &mut red)
                    .expect("8-bit");
                let bcols = width.div_ceil(crate::bands::BAND_ROWS);
                let brows = height.div_ceil(crate::bands::BAND_ROWS);
                let mut blks = vec![(u32::MAX, 0_u32); brows * bcols];
                for r in 0..height {
                    for c in 0..width {
                        let v = lum[r * width + c];
                        let slot = &mut blks
                            [(r / crate::bands::BAND_ROWS) * bcols + (c / crate::bands::BAND_ROWS)];
                        slot.0 = slot.0.min(v);
                        slot.1 = slot.1.max(v);
                    }
                }
                planes.push(BoundPlane::Exact(Arc::new(lum)));
                blocks_vec.push(Arc::new(blks));
                ranges_vec.push((lo, hi));
            }
            let repeated = i > 0 && frames[i].pixels() == frames[i - 1].pixels();
            let snapshots: Vec<super::BoundStageSnapshot> = seq_a
                .patterns
                .iter()
                .map(|st| {
                    let pi = st.key.photometry;
                    super::BoundStageSnapshot {
                        photometry: pi,
                        luminance: planes[pi].clone(),
                        block_ranges: Arc::clone(&blocks_vec[pi]),
                        range: ranges_vec[pi],
                        repeated,
                        peer_index: None,
                    }
                })
                .collect();

            let exceeds = |count: u64| limits.iter().any(|area| area.is_exceeded(count, frame_px));
            let prescanned: Vec<Option<crate::pattern::PreScanned>> = seq_a
                .patterns
                .iter()
                .enumerate()
                .map(|(si, st)| {
                    if repeated {
                        return None;
                    }
                    let snap = &snapshots[si];
                    // Force one Unresolved frame midway to test unresolved short-circuit too!
                    if i == 25 && si == 0 {
                        return Some(crate::pattern::PreScanned::Unresolved(None));
                    }
                    if i == 25 && si > 0 {
                        return None;
                    }
                    let (res, _) = crate::pattern::pre_scan_bound_single(
                        &snap.luminance,
                        width,
                        st.key.critical_difference,
                        &st.band,
                        st.key.least_pairs,
                        st.key.checkerboards_exempt,
                        &snap.block_ranges,
                        snap.range,
                        false,
                        false,
                        false,
                        None,
                        &seq_bands,
                        &mut prescan_scratch,
                        &exceeds,
                    );
                    Some(res)
                })
                .collect();

            let (seq_res, _) = super::apply_prescanned_bounds(
                false,
                &mut seq_a.patterns,
                &mut seq_a.pattern_staging,
                None,
                &mut seq_scratch_pool,
                number,
                &timeline,
                offered_end,
                &snapshots,
                prescanned.clone(),
                &limits,
                frame_px,
                &seq_bands,
            );
            let (par_res, _) = super::apply_prescanned_bounds(
                false,
                &mut par_a.patterns,
                &mut par_a.pattern_staging,
                Some(&mut par_staging_aux),
                &mut par_scratch_pool,
                number,
                &timeline,
                offered_end,
                &snapshots,
                prescanned,
                &limits,
                frame_px,
                &par_bands,
            );
            assert_eq!(
                par_res, seq_res,
                "frame {number}: parallel vs seq bounds mismatch"
            );
            for (si, (ss, ps)) in seq_a.patterns.iter().zip(par_a.patterns.iter()).enumerate() {
                assert_eq!(
                    ps.detector.as_ref().and_then(|d| d.bound_presence(number)),
                    ss.detector.as_ref().and_then(|d| d.bound_presence(number)),
                    "frame {number} stage {si}: bound_presence mismatch"
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test for pipelined Phase 1(B+1) || Phase 2(B) across synced_with_peer flip and 160 cd/m2 cutoff crossing"
    )]
    fn pipelined_phase1_phase2_replay_matches_sequential_across_sync_break_and_cutoff_crossing() {
        use std::num::NonZeroUsize;
        use std::sync::{Arc, Mutex};

        use crate::bands::Bands;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{ChromaSubsampling, FieldOrder, TimeBase};
        use crate::rule_set::RULE_SETS;

        let width = 128_usize;
        let height = 96_usize;
        let pixels = width * height;
        let format = FrameFormat {
            width: u32::try_from(width).unwrap(),
            height: u32::try_from(height).unwrap(),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                matrix: Matrix::Bt709,
                range: Range::Narrow,
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 30).expect("30fps");
        // Narrow Y=16 (~0 cd/m2), Y=155 (~115 cd/m2 < 160), Y=200 (~185 cd/m2 > 160), Y=235 (~250 cd/m2 > 160).
        let make_yuv = |pts: i64, kind: u8| -> Frame {
            let mut y = vec![16_u8; pixels];
            match kind {
                0 => {} // Empty dark frame
                1 => {
                    // Dark vertical stripes (< 160 cd/m2: stand-in / synced_with_peer stays true).
                    let shift = usize::try_from(pts % 4).unwrap();
                    for row in 0..height {
                        for col in 0..width {
                            y[row * width + col] = if ((col + shift) / 4).is_multiple_of(2) {
                                155
                            } else {
                                16
                            };
                        }
                    }
                }
                2 => {
                    // Bright diverging vertical stripes (> 160 cd/m2: detaches stand-in & flips synced_with_peer!).
                    let shift = usize::try_from(pts % 4).unwrap();
                    for row in 0..height {
                        for col in 0..width {
                            y[row * width + col] = if ((col + shift) / 4).is_multiple_of(2) {
                                235
                            } else {
                                200
                            };
                        }
                    }
                }
                _ => {
                    // Mixed dark + bright diagonal stripes (tests Stage-1 peer reuse after sync break).
                    for row in 0..height {
                        for col in 0..width {
                            let odd = ((col + row) / 4).is_multiple_of(2);
                            y[row * width + col] = if row < height / 2 {
                                if odd { 235 } else { 200 }
                            } else if odd {
                                155
                            } else {
                                16
                            };
                        }
                    }
                }
            }
            Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y,
                    cb: vec![128_u8; (width / 2) * (height / 2)],
                    cr: vec![128_u8; (width / 2) * (height / 2)],
                },
            )
            .expect("valid YCbCr8 frame")
        };

        // 56 frames split into batches of 16, 16, 16, 8:
        // - B0 (0..16): dark stripes only (< 160 cd/m2 -> synced_with_peer stays true!)
        // - B1 (16..32): crosses 160 cd/m2 at frame 20 (mid-batch!) -> detaches stand-in & flips
        //   synced_with_peer = false WHILE Phase 1(B2) is already prepared with stale synced_with_peer!
        // - B2 (32..48): mix of dark stripes, repeats, empty frames, and bright diverging stripes
        // - B3 (48..56): 8-frame tail batch (8 <= 16 threads -> exercises dual-photo split!)
        let mut frames = Vec::with_capacity(56);
        for i in 0..56_i64 {
            let kind = match i {
                0..=19 => u8::from(i % 7 != 0),
                20..=27 => 2,
                28..=31 => 1,
                32..=39 => {
                    if i == 35 {
                        1
                    } else if i % 2 == 0 {
                        3
                    } else {
                        1
                    }
                }
                40..=47 => {
                    if i % 3 == 0 {
                        0
                    } else {
                        2
                    }
                }
                _ => 3,
            };
            frames.push(make_yuv(i, kind));
        }
        // Make frame 35 an exact raw repeat of frame 34.
        frames[35] = Frame::new(
            format,
            Timestamp { pts: 35, time_base },
            frames[34].pixels().clone(),
        )
        .expect("repeat frame");

        // 1. Sequential single-threaded baseline.
        let seq_bands = Arc::new(Bands::new(width));
        let mut seq =
            Analyzer::new_patterns_only(&RULE_SETS, ViewingCondition::Default, format, seq_bands)
                .expect("seq analyzer");
        let mut seq_kept = Vec::new();
        for frame in &frames {
            seq.analyse_patterns(frame, Some(&mut seq_kept))
                .expect("seq analyse");
        }
        seq.end_patterns(None, &mut seq_kept).expect("seq end");

        // 2. Pipelined Phase 2(B) || Phase 1(B+1) on 16-thread shared pool.
        let par_bands = Arc::new(
            Bands::with_threads(width, NonZeroUsize::new(16).expect("16 threads")).expect("pool"),
        );
        let mut pipe = Analyzer::new_patterns_only(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            Arc::clone(&par_bands),
        )
        .expect("pipe analyzer");
        let worker_pool = Mutex::new(Vec::new());
        let mut pipe_kept = Vec::new();
        let batch_ranges = [0..16_usize, 16..32, 32..48, 48..56];

        let make_entries =
            |range: core::ops::Range<usize>| -> Vec<super::ReplayBatchEntry<'static>> {
                range
                    .map(|i| super::ReplayBatchEntry {
                        number: u32::try_from(i + 1).expect("num"),
                        frame: super::BatchFrame::Owned(frames[i].clone()),
                        current: true,
                        needs_area: true,
                        presence_bits: 0,
                        still_skip_mode: crate::pattern::PatternDetector::STILL_FULL,
                    })
                    .collect()
            };

        // Prime B0 with Phase 1(B0).
        let prep0 = pipe
            .prepare_replay_batch(
                make_entries(batch_ranges[0].clone()),
                0,
                true,
                Some(&par_bands),
            )
            .expect("prep B0");
        let mut ready =
            Analyzer::run_precompute_replay_batch(prep0, &par_bands, &worker_pool, 16, None);

        // Pipeline Phase 2(B_k) || Phase 1(B_{k+1}) for k = 0, 1, 2.
        // Crucially, B2 is prepared BEFORE Phase 2(B1) flips `synced_with_peer` and crosses 160 cd/m2!
        for next_range in &batch_ranges[1..] {
            let prev_len = u64::try_from(ready.meta.len()).unwrap();
            let batch_next_input = pipe
                .prepare_replay_batch(
                    make_entries(next_range.clone()),
                    prev_len,
                    true,
                    Some(&par_bands),
                )
                .expect("prep next");
            let (p2_res, computed_next) = par_bands.join(
                || {
                    pipe.consume_precomputed_replay_batch(
                        ready,
                        &mut pipe_kept,
                        None,
                        Some(36),
                        |_, _, _, _| Ok(super::BatchFrameAction::Continue),
                    )
                },
                || {
                    Analyzer::run_precompute_replay_batch(
                        batch_next_input,
                        &par_bands,
                        &worker_pool,
                        16,
                        None,
                    )
                },
            );
            p2_res.expect("Phase 2 succeeded");
            ready = computed_next;
        }
        // Drain final batch B3.
        pipe.consume_precomputed_replay_batch(
            ready,
            &mut pipe_kept,
            None,
            Some(36),
            |_, _, _, _| Ok(super::BatchFrameAction::Continue),
        )
        .expect("Phase 2 final");
        pipe.end_patterns(None, &mut pipe_kept).expect("pipe end");

        assert!(
            pipe.patterns
                .iter()
                .any(|s| !s.synced_with_peer && s.peer.is_some()),
            "test fixture must flip synced_with_peer from true -> false across 160 cd/m2"
        );
        assert_eq!(
            format!("{pipe_kept:?}"),
            format!("{seq_kept:?}"),
            "pipelined Phase 1(B+1) || Phase 2(B) must match sequential replay 100% bit-for-bit"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies pattern_need_clean_checkpoint hysteresis gating and end-to-end bit-exact UncountedPattern verdicts"
    )]
    fn pattern_need_clean_checkpoint_hysteresis_gates_transient_spikes_and_stays_bit_exact() {
        use std::num::NonZeroUsize;
        use std::sync::Arc;

        use crate::analysis::ParallelAnalyzer;
        use crate::bands::Bands;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{ChromaSubsampling, FieldOrder, TimeBase};
        use crate::pattern::{BoundPlane, Dropped};
        use crate::rule_set::RULE_SETS;

        let width = 128_usize;
        let height = 96_usize;
        let pixels = width * height;
        let format = FrameFormat {
            width: u32::try_from(width).unwrap(),
            height: u32::try_from(height).unwrap(),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                matrix: Matrix::Bt709,
                range: Range::Narrow,
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 24).expect("24fps");

        // 1. Direct unit check of `verify_and_update_sampled_dropped` hysteresis state machine:
        //    - Frame 1 (1st retro spike): `in_dropped_span = true`, `consecutive_retro = 1`,
        //      `pattern_need_clean_checkpoint` stays `false` (no 192-frame pipeline flood!).
        //    - Frame 2 (clean): clears `in_dropped_span = false` and `consecutive_retro = 0`.
        //    - Frames 3, 4 (2 consecutive retro spikes): `pattern_need_clean_checkpoint` STILL `false`,
        //      `in_dropped_span = true`.
        //    - Frame 5 (3rd consecutive retro spike): `pattern_need_clean_checkpoint` turns `true`!
        //    - Frame 6 (clean): clears `in_dropped_span`, `consecutive_retro`, AND `pattern_need_clean_checkpoint`.
        {
            let mut analyzer =
                Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
            analyzer.enable_async_pattern_bounds(2);
            analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
            let limits = analyzer.pattern_area_limits();
            let frame_px = super::frame_pixels(analyzer.frame);
            let bands = Bands::new(width);
            let dark_plane = Arc::new(vec![0_u32; pixels]);
            let block_ranges = Arc::new(vec![
                (0_u32, 0_u32);
                width.div_ceil(crate::bands::BAND_ROWS)
                    * height.div_ceil(crate::bands::BAND_ROWS)
            ]);
            let snapshots: Vec<super::BoundStageSnapshot> = analyzer
                .patterns
                .iter()
                .map(|st| super::BoundStageSnapshot {
                    photometry: st.key.photometry,
                    luminance: BoundPlane::Exact(Arc::clone(&dark_plane)),
                    block_ranges: Arc::clone(&block_ranges),
                    range: (0, 0),
                    repeated: false,
                    peer_index: None,
                })
                .collect();
            let mut scratch_pool = Vec::new();
            let clean_bounds = || {
                Some(
                    (0..analyzer.patterns.len())
                        .map(|_| (Dropped::default(), 0_u64, 0_u64))
                        .collect::<Vec<_>>(),
                )
            };
            let retro_bounds = || {
                Some(
                    (0..analyzer.patterns.len())
                        .map(|_| {
                            (
                                Dropped {
                                    either: frame_px,
                                    incoherent: frame_px,
                                    two_directional: 0,
                                },
                                0_u64,
                                0_u64,
                            )
                        })
                        .collect::<Vec<_>>(),
                )
            };

            let ledger = analyzer.ledger.as_deref_mut().expect("ledger");
            let mut need_clean = false;

            // Spike 1 (single-frame transient): `in_dropped_span` turns true, `need_clean` stays false!
            let mut res = retro_bounds();
            let _ = super::verify_and_update_sampled_dropped(
                1,
                true,
                0,
                &mut res,
                &snapshots,
                &analyzer.patterns,
                &mut need_clean,
                ledger,
                &mut scratch_pool,
                &bands,
                &limits,
                frame_px,
            );
            assert!(ledger.in_dropped_span);
            assert_eq!(ledger.consecutive_retro, 1);
            assert!(
                !need_clean,
                "1-frame spike must not set pattern_need_clean_checkpoint"
            );

            // Next frame is clean (even with `was_sampled = true`, `in_dropped_span` verifies it inline!).
            let mut res = clean_bounds();
            let _ = super::verify_and_update_sampled_dropped(
                2,
                true,
                1,
                &mut res,
                &snapshots,
                &analyzer.patterns,
                &mut need_clean,
                ledger,
                &mut scratch_pool,
                &bands,
                &limits,
                frame_px,
            );
            assert!(!ledger.in_dropped_span);
            assert_eq!(ledger.consecutive_retro, 0);
            assert!(!need_clean);

            // Sustained 3-frame spike: frames 3 & 4 keep `need_clean == false`, frame 5 sets `need_clean == true`.
            for n in 3..=5_u32 {
                let mut res = retro_bounds();
                let _ = super::verify_and_update_sampled_dropped(
                    n,
                    true,
                    0,
                    &mut res,
                    &snapshots,
                    &analyzer.patterns,
                    &mut need_clean,
                    ledger,
                    &mut scratch_pool,
                    &bands,
                    &limits,
                    frame_px,
                );
                assert!(ledger.in_dropped_span);
                assert_eq!(ledger.consecutive_retro, n - 2);
                assert_eq!(need_clean, n >= 5);
            }

            // Clean frame 6 immediately clears everything.
            let mut res = clean_bounds();
            let _ = super::verify_and_update_sampled_dropped(
                6,
                true,
                1,
                &mut res,
                &snapshots,
                &analyzer.patterns,
                &mut need_clean,
                ledger,
                &mut scratch_pool,
                &bands,
                &limits,
                frame_px,
            );
            assert!(!ledger.in_dropped_span);
            assert_eq!(ledger.consecutive_retro, 0);
            assert!(!need_clean);
        }

        // 2. End-to-end differential test: 64-frame stream containing 1-frame spike, 2-frame spike,
        //    and 18-frame sustained high-dropped checkerboard run (> 0.5 s at 24 fps -> triggers
        //    `UncountedPattern`), verifying `ParallelAnalyzer` (with sampled-line coherence) matches
        //    direct unsampled `Analyzer` 100% bit-for-bit!
        let make_frame = |pts: i64, checker: bool| -> Frame {
            let mut y = vec![16_u8; pixels];
            if checker {
                for row in 0..height {
                    for col in 0..width {
                        let odd = ((row / 3) ^ (col / 3)) & 1 == 1;
                        y[row * width + col] = if odd { 225 } else { 20 };
                    }
                }
            }
            Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y,
                    cb: vec![128_u8; (width / 2) * (height / 2)],
                    cr: vec![128_u8; (width / 2) * (height / 2)],
                },
            )
            .expect("frame")
        };
        let frames: Vec<Frame> = (0..64_i64)
            .map(|pts| {
                // 1-frame spike at 6, 2-frame spike at 18..=19, sustained 18-frame span at 30..=47.
                let checker = pts == 6 || (18..=19).contains(&pts) || (30..=47).contains(&pts);
                make_frame(pts, checker)
            })
            .collect();

        let mut direct =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("direct");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(8).expect("8 threads"),
            true,
            1 << 22,
        )
        .expect("parallel");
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
        assert_eq!(
            actual, expected,
            "hysteresis-gated sampled coherence must match direct unsampled Analysis bit-for-bit"
        );
    }

    fn narrow_format(width: u32, height: u32) -> FrameFormat {
        FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                matrix: Matrix::Bt709,
                range: Range::Narrow,
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
            },
            field_order: FieldOrder::Progressive,
        }
    }

    /// What the pattern detectors say of a frame of a checkerboard that is over the limits.
    #[derive(Clone, Copy)]
    enum Said {
        /// The dropped pixels that the scan found for the first stage and for the others. `None`
        /// where it read a part of the lines and saw nothing over a limit.
        Scanned([Option<u64>; 2]),
        /// The frame repeats the picture, and the bound says what the last scan found.
        Repeated,
        /// The frame repeats the picture, and the bound was inconclusive.
        Inconclusive,
    }

    /// For each frame that was not inconclusive, whether `verify_and_update_sampled_dropped` leaves
    /// the dropped pixels of each stage over a limit.
    fn checkerboard_dropped(frames: &[Said]) -> Vec<Vec<bool>> {
        use crate::bands::{BAND_ROWS, Bands};
        use crate::pattern::{BoundPlane, Dropped, PreScanned};
        use crate::rule_set::RULE_SETS;

        let (width, height) = (128_usize, 96_usize);
        let format = narrow_format(128, 96);
        let mut analyzer =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("an analysis");
        analyzer.part_from_pattern_stand_ins();
        analyzer.enable_async_pattern_bounds(2);
        analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        let limits = analyzer.pattern_area_limits();
        let pixels = super::frame_pixels(analyzer.frame);
        let bands = Bands::new(width);
        let light = [20, 225].map(|cd| cd * crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
        let squares = (0..height)
            .flat_map(|row| (0..width).map(move |column| light[(row / 3 + column / 3) % 2]))
            .collect();
        let squares = std::sync::Arc::new(squares);
        let blocks = width.div_ceil(BAND_ROWS) * height.div_ceil(BAND_ROWS);
        let blocks = std::sync::Arc::new(vec![(light[0], light[1]); blocks]);
        let stages = analyzer.patterns.len();
        let (mut need_clean, mut scratch) = (false, Vec::new());
        let ledger = analyzer.ledger.as_deref_mut().expect("a ledger");
        let (mut over, mut last_scan) = (Vec::new(), [None; 2]);
        for (number, said) in (1_u32..).zip(frames) {
            let repeated = !matches!(said, Said::Scanned(_));
            let snapshots: Vec<super::BoundStageSnapshot> = analyzer
                .patterns
                .iter()
                .map(|stage| super::BoundStageSnapshot {
                    photometry: stage.key.photometry,
                    luminance: BoundPlane::Exact(std::sync::Arc::clone(&squares)),
                    block_ranges: std::sync::Arc::clone(&blocks),
                    range: (light[0], light[1]),
                    repeated,
                    peer_index: None,
                })
                .collect();
            if let Said::Scanned(found) = said {
                last_scan = *found;
            }
            let found = |stage: usize| last_scan[stage.min(1)];
            let scans: Vec<Option<PreScanned>> = (0..stages)
                .map(|stage| {
                    (!repeated).then(|| PreScanned::UnderCovered {
                        present: Some(true),
                        unsampled_exact: found(stage).is_some(),
                    })
                })
                .collect();
            let unverified = super::compute_unverified_dropped_mask(
                !repeated,
                &scans,
                &snapshots,
                &analyzer.patterns,
                ledger.last_unverified_mask,
            );
            let mut bounds = (!matches!(said, Said::Inconclusive)).then(|| {
                (0..stages)
                    .map(|stage| {
                        let either = found(stage).unwrap_or(0);
                        let dropped = Dropped {
                            either,
                            incoherent: either,
                            two_directional: 0,
                        };
                        (dropped, 0, 0)
                    })
                    .collect::<Vec<_>>()
            });
            let _ = super::verify_and_update_sampled_dropped(
                number,
                !repeated,
                unverified,
                &mut bounds,
                &snapshots,
                &analyzer.patterns,
                &mut need_clean,
                ledger,
                &mut scratch,
                &bands,
                &limits,
                pixels,
            );
            let exceeds = |count: u64| limits.iter().any(|area| area.is_exceeded(count, pixels));
            over.extend(bounds.map(|bounds| {
                let dropped = bounds.iter().map(|(dropped, _, _)| dropped.either);
                dropped.map(exceeds).collect()
            }));
        }
        over
    }

    #[test]
    fn a_repeat_takes_over_the_exact_count_of_dropped_pixels() {
        // The scan of the second frame misses the squares and the exact count finds them. The frames
        // after it repeat the bound from before the exact count.
        let all = Said::Scanned([Some(128 * 96); 2]);
        let missed = Said::Scanned([None; 2]);
        for repeats in [
            &[Said::Repeated; 3][..],
            &[Said::Inconclusive, Said::Repeated, Said::Repeated],
            &[Said::Repeated, Said::Inconclusive, Said::Repeated],
        ] {
            let over = checkerboard_dropped(&[&[all, missed], repeats].concat());
            assert!(over.len() >= 4);
            assert!(over.iter().flatten().all(|over| *over), "{over:?}");
        }
    }

    #[test]
    fn a_frame_over_a_limit_in_one_stage_counts_the_dropped_pixels_of_the_others() {
        // Only the first stage sees the squares on the first frame.
        let first_stage = Said::Scanned([Some(128 * 96), None]);
        let over = checkerboard_dropped(&[first_stage, Said::Repeated]);
        assert_eq!(over.len(), 2);
        assert!(over.iter().flatten().all(|over| *over), "{over:?}");
    }

    /// Spots of dark grey and of red on a grey ground, which change every three frames for two
    /// seconds. Some scans of a part of the lines miss the dark spots.
    fn spots(rate: u32) -> Vec<Frame> {
        use crate::frame::ChromaSubsampling;

        let (width, height) = (64_usize, 18_usize);
        let format = narrow_format(64, 18);
        let time_base = TimeBase::new(1, rate).expect("a rate");
        let calm = 16;
        let picture = |frame: usize| {
            let spot = [[60, 128, 128], [63, 102, 240]][frame.saturating_sub(calm) / 3 % 2];
            let colour = move |row: usize, column: usize| {
                let within = row < 12 && column >= 10;
                if frame >= calm
                    && within
                    && (row * 7 + column * 3 + row * column).is_multiple_of(5)
                {
                    spot
                } else {
                    // Groups begin once the video has colour.
                    [115, 128, if row < 2 { 140 } else { 128 }]
                }
            };
            let plane = |component: usize, step: usize| -> Vec<u8> {
                (0..height)
                    .step_by(step)
                    .flat_map(|row| (0..width).step_by(step).map(move |column| (row, column)))
                    .map(|(row, column)| colour(row, column)[component])
                    .collect()
            };
            let pixels = Pixels::PlanarYCbCr8 {
                subsampling: ChromaSubsampling::Cs420,
                y: plane(0, 1),
                cb: plane(1, 2),
                cr: plane(2, 2),
            };
            let pts = i64::try_from(frame).expect("few frames");
            Frame::new(format, Timestamp { pts, time_base }, pixels).expect("a frame")
        };
        let seconds = usize::try_from(rate).expect("a small rate") * 2;
        (0..calm + seconds + calm).map(picture).collect()
    }

    /// Upright stripes for two seconds, with a grey pixel at every other place of every other row.
    /// They swap light and dark at each picture. A scan of a part of the lines reads no line that has
    /// stripes.
    fn stripes_with_grey_pixels(rate: u32) -> Vec<Frame> {
        use crate::frame::ChromaSubsampling;

        let (width, height) = (128_usize, 16_usize);
        let format = narrow_format(128, 16);
        let time_base = TimeBase::new(1, rate).expect("a rate");
        let calm = 16;
        let seconds = usize::try_from(rate).expect("a small rate") * 2;
        let picture = |frame: usize| {
            let shown = (calm..calm + seconds).contains(&frame);
            let luma = |row: usize, column: usize| {
                let striped = shown && row < 11 && (2..width - 6).contains(&column);
                match (row % 2 + column % 2, ((column + 2) / 4 + frame) % 2) {
                    _ if !striped => 90,
                    (0, _) => 82,
                    (_, 0) => 16,
                    (_, _) => 235,
                }
            };
            let pixels = Pixels::PlanarYCbCr8 {
                subsampling: ChromaSubsampling::Cs420,
                y: (0..height)
                    .flat_map(|row| (0..width).map(move |column| luma(row, column)))
                    .collect(),
                cb: vec![128; width * height / 4],
                // Groups begin once the video has colour.
                cr: (0..width * height / 4)
                    .map(|at| if at < width / 2 { 140 } else { 128 })
                    .collect(),
            };
            let pts = i64::try_from(frame).expect("few frames");
            Frame::new(format, Timestamp { pts, time_base }, pixels).expect("a frame")
        };
        (0..calm + seconds + calm).map(picture).collect()
    }

    #[test]
    fn an_uncounted_pattern_is_the_same_whichever_scans_are_seen() {
        for rate in [12, 24, 25, 30] {
            let found = whichever_scans_are_seen(rate, &spots(rate));
            assert!(found.contains("UncountedPattern"), "{rate} fps");
        }
    }

    #[test]
    fn stripes_on_lines_that_a_scan_left_out_are_an_uncounted_pattern() {
        for rate in [24, 25, 30] {
            let found = whichever_scans_are_seen(rate, &stripes_with_grey_pixels(rate));
            assert!(found.contains("UncountedPattern"), "{rate} fps");
        }
    }

    /// A batch counts a plane once for all who ask for it. Frames without a plane are told apart by
    /// where the frame and its photometer lie, and several of both often lie the same distance apart.
    #[test]
    fn a_batch_counts_every_frame_under_every_display() {
        use super::{ExactDroppedKey, ExactDroppedReq, eval_exact_dropped_batch};
        use crate::bands::Bands;
        use crate::pattern::{Band, BoundPlane};
        use crate::photometry::{LUMINANCE_UNITS_PER_CD_M2, Photometer, PhotometricModel};
        use crate::rule_set::ITU_R_BT1702_3;
        use std::sync::Arc;

        let pictures = stripes_with_grey_pixels(24);
        let format = *pictures[0].format();
        let (width, height) = (pictures[0].width(), pictures[0].height());
        // A grey picture and one with stripes in turn, and one display and another in turn.
        let frames: Vec<Frame> = (0..16).map(|at| pictures[at % 2 * 16].clone()).collect();
        let frames: Vec<_> = frames.into_iter().map(Arc::new).collect();
        let displays = [PhotometricModel::Bt1886, PhotometricModel::OfcomTable];
        let photometers: Vec<Photometer> = (0..16)
            .map(|at| {
                let colour = format.colour;
                Photometer::new(
                    displays[at % 2],
                    format.bit_depth,
                    colour.range,
                    colour.primaries,
                )
            })
            .collect();
        let photometers: Vec<_> = photometers.into_iter().map(Arc::new).collect();
        let planes: Vec<BoundPlane> = (0..256)
            .map(|at| BoundPlane::OracleOnly {
                frame: Arc::clone(&frames[at / 16]),
                photometer: Arc::clone(&photometers[at % 16]),
                width,
                height,
            })
            .collect();
        let range = (0, 200 * LUMINANCE_UNITS_PER_CD_M2);
        let blocks = vec![range; width.div_ceil(16) * height.div_ceil(16)];
        let rule = ITU_R_BT1702_3.pattern.expect("a pattern rule");
        let requests: Vec<_> = planes
            .iter()
            .map(|luminance| ExactDroppedReq {
                key: ExactDroppedKey {
                    plane: luminance.id(),
                    critical: ITU_R_BT1702_3.luminance_flash.critical_difference,
                    band: Band::new(ViewingCondition::Default, format.width, format.height),
                    least_pairs: rule.changing_pairs,
                    checkerboards_exempt: rule.checkerboards_exempt,
                },
                luminance,
                block_ranges: &blocks,
                range,
            })
            .collect();
        let bands = Bands::new(width);
        let count = |requests: &[ExactDroppedReq<'_>]| {
            let over = |pixels: u64| pixels > (width * height / 4) as u64;
            eval_exact_dropped_batch(requests, width, &bands, None, &mut Vec::new(), &over)
        };
        let alone: Vec<_> = requests.chunks(1).flat_map(count).collect();
        assert_eq!(alone[0].either, 0, "a grey picture");
        assert!(alone[16].either > 0, "stripes with grey pixels");
        assert_eq!(count(&requests), alone);
    }

    /// Two seconds of pictures that change at random points: patches of stripes and squares of any
    /// direction, width and strength on a grey ground, some with single pixels of noise. Together
    /// they cover a tenth to four fifths of the picture, so some lie close to the limits of area.
    fn random_patches(seed: u32) -> Vec<Frame> {
        let (width, height) = (128_usize, 96_usize);
        let mut state = seed.wrapping_mul(0x9E37_79B9) | 1;
        let mut draw = move |below: usize| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            usize::try_from(state >> 8).expect("24 bits") % below
        };
        let mut luma = vec![90_u8; width * height];
        (0..48_i64)
            .map(|pts| {
                if pts == 0 || draw(6) == 0 {
                    // Half of the changes leave the other patches as they are, with their stripes.
                    let more = pts > 0 && draw(2) == 0;
                    if !more {
                        luma.fill(90);
                    }
                    for _ in 0..=(if more { 0 } else { draw(3) }) {
                        let (across, down) = (24 + draw(80), 24 + draw(60));
                        let (left, top) = (draw(width - across + 1), draw(height - down + 1));
                        let (kind, stripe, noise) = (draw(5), 2 + draw(6), draw(3));
                        // Only NHK/JBA sees stripes whose dark state is the brightest of these.
                        let dark = [16, 40, 120, 217][draw(4)];
                        let light = dark + [45, 80, 110][draw(3)];
                        for row in top..top + down {
                            for column in left..left + across {
                                let along = match kind {
                                    0 => column / stripe,
                                    1 => row / stripe,
                                    2 => (row + column) / stripe,
                                    3 => (row + width - column) / stripe,
                                    _ => row / stripe + column / stripe,
                                };
                                let grain = if noise == 0 && draw(7) == 0 {
                                    draw(60)
                                } else {
                                    0
                                };
                                let value = if along % 2 == 0 { dark } else { light };
                                let value = (value + grain).min(235);
                                luma[row * width + column] =
                                    u8::try_from(value).expect("a code value");
                            }
                        }
                    }
                }
                small_frame(pts, luma.clone())
            })
            .collect()
    }

    /// A frame of 128 x 96 pixels at 24 fps with a little colour, because groups begin once the
    /// video has some.
    fn small_frame(pts: i64, y: Vec<u8>) -> Frame {
        let chroma = |first| {
            let value = |at| if at < 64 { first } else { 128 };
            (0..y.len() / 4).map(value).collect()
        };
        let pixels = Pixels::PlanarYCbCr8 {
            subsampling: crate::frame::ChromaSubsampling::Cs420,
            cb: chroma(128),
            cr: chroma(140),
            y,
        };
        let time_base = TimeBase::new(1, 24).expect("a rate");
        let timestamp = Timestamp { pts, time_base };
        Frame::new(narrow_format(128, 96), timestamp, pixels).expect("a frame")
    }

    /// Stripes on just under a quarter of the picture stay below every area limit. After a second
    /// the same come beside them, and the two add up to more than the 40% for stripes that stand
    /// still, which gives a warning. The first ones have not changed since a scan that read them, but
    /// they still count. Between the two lie bars of uneven widths, which are no pattern. With them, a
    /// scan has to probe the lines of the stripes to stay under a limit. A spot there changes in every
    /// frame, because a repeated picture gets no scan.
    #[test]
    fn stripes_that_stay_count_when_others_come() {
        let uneven = |along: usize| {
            let widths = [1, 5, 2, 7, 1, 3, 6, 2].into_iter().cycle();
            let ends = widths.scan(0, |end, width| {
                *end += width;
                Some(*end)
            });
            ends.take_while(|&end| end <= along).count()
        };
        let found_with_others_from = |first: i64, upright: bool| {
            let frame = |pts: i64| {
                let level = |at: usize| {
                    let (row, column) = (at / 128, at % 128);
                    let (across, along) = if upright {
                        (row, column)
                    } else {
                        (column, row)
                    };
                    let bar = match across / 32 {
                        0 if along < 92 => along / 4,
                        1 if across >= 48 && along < 16 => {
                            return [90, 99][usize::from(pts % 2 == 0)];
                        }
                        1 => uneven(along),
                        2 if along < 92 && pts >= first => along / 4,
                        _ => return 90,
                    };
                    [16, 200][bar % 2]
                };
                small_frame(pts, (0..128 * 96).map(level).collect())
            };
            whichever_scans_are_seen(24, &(0..48).map(frame).collect::<Vec<_>>())
        };
        for upright in [false, true] {
            let both = found_with_others_from(24, upright);
            assert!(both.contains("PatternsAddUp"), "upright {upright}: {both}");
            let one = found_with_others_from(48, upright);
            assert!(!one.contains("PatternsAddUp"), "upright {upright}: {one}");
        }
    }

    /// Frames that all need no exact search, analysed in groups or one after another. Both sets of
    /// chains stay for as many frames as `CHAINS_IDLE_FRAMES` says and then go.
    #[test]
    fn the_analysis_drops_both_sets_of_chains_after_enough_calm_frames() {
        use crate::analysis::ParallelAnalyzer;
        use crate::pattern::{CHAINS_IDLE_FRAMES, Staging};
        use crate::rule_set::{OFCOM_ANNEX_1, RULE_SETS};

        let calm = |pts: i64| {
            let spot = [90, 99][usize::from(pts % 2 == 0)];
            let level = |at: usize| if at < 64 { spot } else { 90 };
            small_frame(pts, (0..128 * 96).map(level).collect())
        };
        let mut largest = Vec::new();
        for rule_sets in [&RULE_SETS[..], &[OFCOM_ANNEX_1]] {
            let threads = std::num::NonZeroUsize::new(8).expect("some threads");
            let mut parallel = ParallelAnalyzer::new(
                rule_sets,
                ViewingCondition::Default,
                narrow_format(128, 96),
                threads,
                true,
                1 << 22,
            )
            .expect("an analysis");
            let mut both_after = |frames: std::ops::Range<usize>, new: bool| {
                let feed = parallel.feed(|offer| {
                    for at in frames {
                        let at = i64::try_from(at).expect("a small number");
                        let next = calm(at + 1).timestamp();
                        offer(calm(at), Some(next)).expect("a frame in order");
                    }
                });
                feed.expect("every frame");
                let primary = parallel.primary_mut();
                largest.push(primary.max_committed_all6_batch);
                let mut stages = primary.patterns.iter_mut();
                let detector = stages.find_map(|stage| stage.detector.as_mut());
                let detector = detector.expect("a detector keeps the second set");
                let mut replay = detector.take_replay_scratch();
                let mut second = replay.take_staging();
                if new {
                    primary.pattern_staging = Staging::with_chains(128, 96);
                    *second = Staging::with_chains(128, 96);
                }
                let both = [primary.pattern_staging.has_chains(), second.has_chains()];
                replay.put_staging(second);
                detector.put_replay_scratch(replay);
                both
            };
            // The first groups are short, because the video has just begun.
            let start = 48;
            both_after(0..start, true);
            let last = start + CHAINS_IDLE_FRAMES;
            assert_eq!(both_after(start..last - 1, false), [true; 2]);
            assert_eq!(both_after(last - 1..last, false), [false; 2]);
        }
        let [_, in_groups, _, _, alone, _] = largest[..] else {
            panic!("three feeds for each");
        };
        assert!(in_groups > 1 && alone <= 1, "{largest:?}");
    }

    #[test]
    fn random_patterns_are_the_same_however_each_scan_reads_them() {
        let (mut failed, mut warned) = (0, 0);
        for seed in 1..=12 {
            let found = whichever_scans_are_seen(24, &random_patches(seed));
            failed += usize::from(found.contains("PatternFailure"));
            warned += usize::from(found.contains("PatternWarning"));
        }
        assert!(failed > 0 && warned > 0, "{failed} failed, {warned} warned");
    }

    /// Compares all rule sets in groups with one frame at a time, whichever scans the analysis sees
    /// early, however each scan reads its frame, and also when each drops its lists of edges
    /// afterwards. Returns what they find.
    fn whichever_scans_are_seen(rate: u32, frames: &[Frame]) -> String {
        use super::pattern_async::ScansSeen;
        use crate::analysis::{ParallelAnalyzer, ParallelOptions};
        use crate::rule_set::RULE_SETS;

        let format = *frames[0].format();
        let mut alone =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("an analysis");
        for frame in frames {
            alone.push(frame).expect("a frame in order");
        }
        let expected = alone.finish().expect("an analysis");
        let threads = |count| std::num::NonZeroUsize::new(count).expect("some threads");
        let full = ParallelOptions {
            threads: threads(8),
            pattern_bounds: true,
            image_bytes: 1 << 22,
            recent_bytes: 1 << 24,
            ..ParallelOptions::default()
        };
        // The command with little memory: the frames kept for the exact count span several groups.
        let small = ParallelOptions {
            threads: threads(4),
            pattern_bounds: true,
            queue_capacity: 4,
            pattern_workers: Some(2),
            pattern_queue: Some(8),
            batch_frames: Some(4),
            ..ParallelOptions::default()
        };
        let drawn = (0..4).map(|seed| (ScansSeen::AsTheyEnd, Some(seed)));
        let seen = [ScansSeen::All, ScansSeen::None, ScansSeen::AsTheyEnd];
        let ways: Vec<_> = seen
            .map(|seen| (seen, None))
            .into_iter()
            .chain(drawn)
            .collect();
        for (pass, options) in [("full", full), ("small", small)] {
            for &(seen, seed) in &ways {
                let mut parallel = ParallelAnalyzer::with_options(
                    &RULE_SETS,
                    ViewingCondition::Default,
                    format,
                    options,
                )
                .expect("an analysis");
                parallel.see_scans(seen);
                if let Some(seed) = seed {
                    parallel.draw_pattern_readings(seed);
                }
                let feed = parallel.feed_with_pictures(
                    |offer| {
                        for (index, frame) in frames.iter().enumerate() {
                            let next = frames.get(index + 1).map(Frame::timestamp);
                            offer(frame.clone(), next).expect("a frame in order");
                        }
                    },
                    |_, _| {},
                );
                feed.expect("every frame");
                parallel.replay_recent(None, |_, _| {});
                for (first, last) in parallel.replay_stretches(None) {
                    for at in first..=last {
                        parallel.replay(at, &frames[usize::try_from(at).expect("few frames")]);
                    }
                }
                // Both faults were in the scans of frames that are analysed in groups.
                let largest = parallel.primary_mut().max_committed_all6_batch;
                let grouped = match pass {
                    "small" => largest == 4,
                    _ => largest > 4,
                };
                assert!(
                    grouped,
                    "{rate} fps, {pass} pass: {largest} frames in a group"
                );
                let found = parallel.finish(None).expect("an analysis");
                assert_eq!(
                    found.as_ref(),
                    Some(&expected),
                    "{rate} fps, {pass} pass, {seen:?}, drawn from {seed:?}"
                );
            }
        }
        format!("{expected:?}")
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end differential test for Stage-2 dynamic peer re-sync across bright/empty/dark transitions"
    )]
    fn stage2_dynamic_peer_resync_and_arc_map_sharing_match_standalone_nhk_bit_exact() {
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{BitDepth, ChromaSubsampling, FieldOrder, Pixels, TimeBase};
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};

        let width = 128_usize;
        let height = 96_usize;
        let pixels = width * height;
        let format = FrameFormat {
            width: u32::try_from(width).unwrap(),
            height: u32::try_from(height).unwrap(),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                matrix: Matrix::Bt709,
                range: Range::Narrow,
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 30).expect("30fps");

        let make_frame = |idx: u32, lo: u8, hi: u8, striped: bool| -> Frame {
            let mut y = vec![lo; pixels];
            if striped {
                let shift = usize::try_from(idx % 4).unwrap();
                for row in 0..height {
                    for col in 0..width {
                        if ((col + shift) / 4).is_multiple_of(2) {
                            y[row * width + col] = hi;
                        }
                    }
                }
            }
            Frame::new(
                format,
                Timestamp {
                    pts: i64::from(idx),
                    time_base,
                },
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y,
                    cb: vec![128_u8; (width / 2) * (height / 2)],
                    cr: vec![128_u8; (width / 2) * (height / 2)],
                },
            )
            .expect("valid frame")
        };

        // Narrow BT.1886: Y=16 (~0 cd/m2), Y=155 (~80 cd/m2), Y=218 (~165 cd/m2 > 160), Y=235 (200 cd/m2).
        // 0..10: dark stripes (< 160 cd/m2: ITU + NHK stand-in / synced)
        // 10..20: bright diverging stripes (> 160 cd/m2: detaches & sets synced_with_peer = false)
        // 20..42: 22 empty black frames (> 0.5 s time_on_screen: dynamic re-sync back to true!)
        // 42..56: dark stripes again (must stay synced_with_peer == true and share Arc map!)
        // 56..64: second bright diverging burst (clean re-detachment!)
        let mut frames = Vec::new();
        for idx in 0_u32..64 {
            let frame = match idx {
                0..10 | 42..56 => make_frame(idx, 16, 155, true),
                20..42 => make_frame(idx, 16, 16, false),
                _ => make_frame(idx, 218, 235, true),
            };
            frames.push(frame);
        }

        let paired_rules = [ITU_R_BT1702_3, NHK_JBA_2020];
        let mut paired = Analyzer::new(&paired_rules, ViewingCondition::Default, format)
            .expect("paired analyzer");
        let mut standalone = Analyzer::new(&[NHK_JBA_2020], ViewingCondition::Default, format)
            .expect("standalone nhk");

        let mut saw_detached = false;
        let mut saw_resynced = false;
        let mut saw_resynced_active = false;
        let mut saw_re_detached = false;
        for (idx, frame) in frames.iter().enumerate() {
            paired.push(frame).expect("paired push");
            standalone.push(frame).expect("standalone push");
            if let Some(peer_stage) = paired.patterns.iter().find(|s| s.peer.is_some()) {
                if (10..20).contains(&idx)
                    && peer_stage.stand_in.is_none()
                    && !peer_stage.synced_with_peer
                {
                    saw_detached = true;
                }
                if (36..42).contains(&idx)
                    && peer_stage.stand_in.is_none()
                    && peer_stage.synced_with_peer
                {
                    saw_resynced = true;
                }
                if (42..56).contains(&idx)
                    && peer_stage.stand_in.is_none()
                    && peer_stage.synced_with_peer
                {
                    saw_resynced_active = true;
                }
                if (56..64).contains(&idx)
                    && peer_stage.stand_in.is_none()
                    && !peer_stage.synced_with_peer
                {
                    saw_re_detached = true;
                }
            }
        }
        assert!(saw_detached, "bright burst must break synced_with_peer");
        assert!(
            saw_resynced,
            "empty gap past time_on_screen must dynamically re-sync Stage-2 peer"
        );
        assert!(
            saw_resynced_active,
            "dark stripes after empty gap must stay synced_with_peer"
        );
        assert!(
            saw_re_detached,
            "second bright burst must cleanly break synced_with_peer again"
        );

        let paired_report = paired.finish().expect("paired finish");
        let standalone_report = standalone.finish().expect("standalone finish");
        let paired_nhk = paired_report
            .result(NHK_JBA_2020.id)
            .expect("paired nhk verdict");
        let standalone_nhk = standalone_report
            .result(NHK_JBA_2020.id)
            .expect("standalone nhk verdict");
        assert_eq!(
            paired_nhk, standalone_nhk,
            "dynamically re-synced NHK/JBA must match standalone NHK/JBA 100% bit-for-bit"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave R2 differential test across <160, >=180 background highlight (pair_identical), CountBand motion divergence, full divergence, repeats, and empty-gap resync"
    )]
    fn wave_r2_stage2_synced_motion_pair_identical_divergence_and_resync_match_standalone_nhk() {
        use super::{BatchFrameAction, BatchReplayInput};
        use crate::bands::Bands;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{BitDepth, ChromaSubsampling, FieldOrder, Pixels, TimeBase};
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};
        use std::sync::Arc;

        let width = 128_usize;
        let height = 96_usize;
        let format = FrameFormat {
            width: u32::try_from(width).expect("width"),
            height: u32::try_from(height).expect("height"),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                matrix: Matrix::Bt709,
                range: Range::Narrow,
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 24).expect("24 fps");

        // BT.1886 narrow Y levels:
        // Y=16 (~0 cd/m2), Y=155 (~80 cd/m2 < 160), Y=218 (~165 cd/m2 >= 160),
        // Y=235 (200 cd/m2 >= 180).
        let make_frame = |pts: i64, pixel_fn: &dyn Fn(usize, usize) -> u8| {
            let mut y = vec![16_u8; width * height];
            for row in 0..height {
                for col in 0..width {
                    y[row * width + col] = pixel_fn(col, row);
                }
            }
            Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y,
                    cb: vec![128_u8; (width / 2) * (height / 2)],
                    cr: vec![128_u8; (width / 2) * (height / 2)],
                },
            )
            .expect("valid frame")
        };

        // 0..10:   < 160 cd/m2 vertical stripes (0 vs 80 cd/m2)
        // 10..20:  >= 180 cd/m2 flat highlight patch + < 160 cd/m2 vertical stripes
        //          (`within_frame_disagrees == true`, `pair_identical == true` -> MUST stay synced!)
        // 20..22:  exact repeat of frame 19 (tests `last_frame_pair_identical` across repeats!)
        // 22..36:  (0 vs 200) -> (0 vs 165) -> (0 vs 200) pulsing stripes (`pair_identical == true`,
        //          yet `MotionWindow::follow` diverges at darker=165>=160 -> `CountBand` lazy detach
        //          while keeping `synced_with_peer == true`!)
        // 36..48:  >= 160 cd/m2 bright diverging stripes (165 vs 200 -> `!pair_identical`, detaches!)
        // 48..78:  30 empty dark frames (> 1.0 s TURN_MEMORY -> re-syncs BOTH `synced_with_peer`
        //          AND `synced_motion_with_peer`!)
        // 78..92:  dark moving stripes + >= 180 background highlight (stays synced_motion_with_peer!)
        let mut frames = Vec::new();
        for idx in 0_i64..92 {
            let frame = match idx {
                0..10 => {
                    let shift = usize::try_from((idx % 4) * 2).expect("shift");
                    make_frame(idx, &|x, _| {
                        if ((x + shift) / 4).is_multiple_of(2) {
                            155
                        } else {
                            16
                        }
                    })
                }
                10..20 => {
                    let shift = usize::try_from((idx % 4) * 2).expect("shift");
                    make_frame(idx, &|x, y| {
                        if x >= 96 && y < 12 {
                            // Flat 165 cd/m2 highlight patch
                            218
                        } else if x >= 96 && y >= 80 {
                            // Flat 200 cd/m2 highlight patch separated by dark 0 cd/m2:
                            // `frame_min_at_or_above(160)=165, frame_max=200` -> `within_frame_disagrees=true`,
                            // yet every spatial edge crosses 0 cd/m2 -> `pair_identical=true`!
                            235
                        } else if x < 80 && ((x + shift) / 4).is_multiple_of(2) {
                            155
                        } else {
                            16
                        }
                    })
                }
                20..22 => {
                    // Exact repeat of frame 19
                    let shift = usize::try_from((19 % 4) * 2).expect("shift");
                    make_frame(idx, &|x, y| {
                        if x >= 96 && y < 12 {
                            218
                        } else if x >= 96 && y >= 80 {
                            235
                        } else if x < 80 && ((x + shift) / 4).is_multiple_of(2) {
                            155
                        } else {
                            16
                        }
                    })
                }
                22..36 => {
                    // Alternating light stripe level between 235 (200 cd/m2) and 218 (165 cd/m2)
                    // against dark stripe 16 (0 cd/m2): every spatial edge is (0, >=165) ->
                    // `pair_identical == true`, while `follow` sees (165, 200) -> diverges!
                    let hi = if idx % 2 == 0 { 235 } else { 218 };
                    make_frame(idx, &|x, _| {
                        if (x / 4).is_multiple_of(2) { hi } else { 16 }
                    })
                }
                36..48 => {
                    let shift = usize::try_from((idx % 4) * 2).expect("shift");
                    make_frame(idx, &|x, _| {
                        if ((x + shift) / 4).is_multiple_of(2) {
                            235
                        } else {
                            218
                        }
                    })
                }
                48..78 => make_frame(idx, &|_, _| 16),
                _ => {
                    let shift = usize::try_from((idx % 4) * 2).expect("shift");
                    make_frame(idx, &|x, y| {
                        if x >= 96 && y < 12 {
                            218
                        } else if x >= 96 && y >= 80 {
                            235
                        } else if x < 80 && ((x + shift) / 4).is_multiple_of(2) {
                            155
                        } else {
                            16
                        }
                    })
                }
            };
            frames.push(frame);
        }

        let paired_rules = [ITU_R_BT1702_3, NHK_JBA_2020];
        let mut standalone = Analyzer::new(&[NHK_JBA_2020], ViewingCondition::Default, format)
            .expect("standalone nhk");
        let mut paired_direct =
            Analyzer::new(&paired_rules, ViewingCondition::Default, format).expect("paired direct");

        let mut stayed_synced_on_highlight = false;
        let mut stayed_synced_on_highlight_repeat = false;
        let mut detached_motion_only_on_pulse = false;
        let mut detached_both_on_bright_stripes = false;
        let mut resynced_motion_after_gap = false;

        for (idx, frame) in frames.iter().enumerate() {
            standalone.push(frame).expect("standalone push");
            paired_direct.push(frame).expect("paired direct push");
            if let Some(peer_stage) = paired_direct.patterns.iter().find(|s| s.peer.is_some()) {
                if (12..20).contains(&idx)
                    && peer_stage.stand_in.is_none()
                    && peer_stage.synced_with_peer
                    && peer_stage.synced_motion_with_peer
                {
                    stayed_synced_on_highlight = true;
                }
                if (20..22).contains(&idx)
                    && peer_stage.stand_in.is_none()
                    && peer_stage.synced_with_peer
                    && peer_stage.synced_motion_with_peer
                {
                    stayed_synced_on_highlight_repeat = true;
                }
                if (24..36).contains(&idx)
                    && peer_stage.stand_in.is_none()
                    && peer_stage.synced_with_peer
                    && !peer_stage.synced_motion_with_peer
                {
                    detached_motion_only_on_pulse = true;
                }
                if (36..48).contains(&idx)
                    && peer_stage.stand_in.is_none()
                    && !peer_stage.synced_with_peer
                    && !peer_stage.synced_motion_with_peer
                {
                    detached_both_on_bright_stripes = true;
                }
                if (78..92).contains(&idx)
                    && peer_stage.stand_in.is_none()
                    && peer_stage.synced_with_peer
                    && peer_stage.synced_motion_with_peer
                {
                    resynced_motion_after_gap = true;
                }
            }
        }
        assert!(
            stayed_synced_on_highlight,
            "pair_identical >=180 background highlight must keep Stage 2 fully motion-synced"
        );
        assert!(
            stayed_synced_on_highlight_repeat,
            "repeat of pair_identical >=180 frame must keep Stage 2 fully motion-synced"
        );
        assert!(
            detached_motion_only_on_pulse,
            "165<->200 pulse on (0, hi) stripes must trigger CountBand motion-only detach while keeping stillness/plateau synced"
        );
        assert!(
            detached_both_on_bright_stripes,
            "bright diverging stripes (165 vs 200) must detach both synced_with_peer and synced_motion_with_peer"
        );
        assert!(
            resynced_motion_after_gap,
            "empty gap >= TURN_MEMORY must dynamically re-sync both synced_with_peer and synced_motion_with_peer"
        );

        let standalone_report = standalone.finish().expect("standalone finish");
        let direct_report = paired_direct.finish().expect("paired direct finish");
        assert_eq!(
            direct_report.result(NHK_JBA_2020.id),
            standalone_report.result(NHK_JBA_2020.id),
            "paired direct NHK/JBA with synced_motion_with_peer must match standalone NHK 100% bit-exact"
        );

        // Also verify batch-parallel replay (`analyse_patterns_batch`) matches direct 100% bit-exact!
        let bands = Arc::new(
            Bands::with_threads(width, core::num::NonZeroUsize::new(4).expect("4 threads"))
                .expect("bands"),
        );
        let mut batch_analyzer =
            Analyzer::new_patterns_only(&paired_rules, ViewingCondition::Default, format, bands)
                .expect("batch analyzer");
        let mut seq_analyzer = Analyzer::new_patterns_only(
            &paired_rules,
            ViewingCondition::Default,
            format,
            Arc::new(Bands::new(width)),
        )
        .expect("seq analyzer");
        let mut batch_kept = Vec::new();
        let mut seq_kept = Vec::new();
        for chunk in frames.chunks(12) {
            let items: Vec<BatchReplayInput<'_>> = chunk
                .iter()
                .map(|f| BatchReplayInput {
                    frame: f,
                    current: true,
                    needs_area: true,
                    presence_bits: 0,
                })
                .collect();
            batch_analyzer
                .analyse_patterns_batch(&items, &mut batch_kept, |_, _, _| {
                    Ok(BatchFrameAction::Continue)
                })
                .expect("batch replay");
        }
        for f in &frames {
            seq_analyzer
                .analyse_patterns(f, Some(&mut seq_kept))
                .expect("seq replay");
        }
        assert_eq!(batch_kept.len(), seq_kept.len());
        for (i, (b, s)) in batch_kept.iter().zip(&seq_kept).enumerate() {
            assert_eq!(
                format!("{b:?}"),
                format!("{s:?}"),
                "batch-parallel Wave R2 replay must match sequential bit-exact at frame {i}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end test covering dark stripes, bright edge sync preservation, speckle repeat, and diverging stripes"
    )]
    fn wave_178_post_map_identical_preserves_sync_and_detaches_on_real_divergence() {
        use super::{BatchFrameAction, BatchReplayInput};
        use crate::bands::Bands;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{
            BitDepth, ChromaSubsampling, FieldOrder, Frame, Pixels, TimeBase, Timestamp,
        };
        use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020};
        use std::sync::Arc;

        let width = 128_usize;
        let height = 96_usize;
        let format = FrameFormat {
            width: u32::try_from(width).expect("width"),
            height: u32::try_from(height).expect("height"),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 30).expect("30 fps");
        let make_frame = |idx: i64, luma: &dyn Fn(usize, usize) -> u8| -> Frame {
            let mut y = vec![16_u8; width * height];
            for row in 0..height {
                for col in 0..width {
                    y[row * width + col] = luma(col, row);
                }
            }
            Frame::new(
                format,
                Timestamp {
                    pts: idx,
                    time_base,
                },
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y,
                    cb: vec![128_u8; (width / 2) * (height / 2)],
                    cr: vec![128_u8; (width / 2) * (height / 2)],
                },
            )
            .expect("valid frame")
        };

        // 0..8:   dark moving stripes (< 160 cd/m2)
        // 8..18:  adjacent 218/235 (~165 vs 200 cd/m2) single bright step in rows 0..8
        //         (`rm_q.pair_identical == false`!) + dark moving stripes in rows 32..96
        //         (identical surviving maps & empty plateau on bright rows -> MUST stay synced!)
        // 18..20: bright incoherent noise on `history_only=true` (pruned by `PresenceOnly`)
        //         followed by exact repeat on `history_only=false` (tests `elided` repeat guard!)
        // 20..30: bright diverging 218 vs 235 stripes across full frame -> MUST detach immediately!
        // 30..40: dark moving stripes after real divergence
        let mut frames = Vec::new();
        for idx in 0_i64..40 {
            let frame = match idx {
                0..8 => {
                    let shift = usize::try_from((idx % 4) * 2).expect("shift");
                    make_frame(idx, &|x, y| {
                        if y >= 32 && ((x + shift) / 4).is_multiple_of(2) {
                            155
                        } else {
                            16
                        }
                    })
                }
                8..18 => {
                    let shift = usize::try_from((idx % 4) * 2).expect("shift");
                    make_frame(idx, &|x, y| {
                        if y < 8 {
                            // Single adjacent 218 -> 235 bright step: makes `rm_q.pair_identical`
                            // false without producing any periodic stripe or plateau run.
                            if x < 64 { 218 } else { 235 }
                        } else if y >= 32 && ((x + shift) / 4).is_multiple_of(2) {
                            155
                        } else {
                            16
                        }
                    })
                }
                18..20 => {
                    // Exact same bright incoherent speckle frame repeated across
                    // `history_only=true` (18) -> `history_only=false` (19).
                    make_frame(idx, &|x, y| {
                        if y < 16 && x < 48 {
                            if (x / 2).is_multiple_of(2) && (y / 2).is_multiple_of(2) {
                                235
                            } else {
                                218
                            }
                        } else {
                            16
                        }
                    })
                }
                20..30 => {
                    let shift = usize::try_from((idx % 4) * 2).expect("shift");
                    make_frame(idx, &|x, _| {
                        if ((x + shift) / 4).is_multiple_of(2) {
                            235
                        } else {
                            218
                        }
                    })
                }
                _ => {
                    let shift = usize::try_from((idx % 4) * 2).expect("shift");
                    make_frame(idx, &|x, y| {
                        if y >= 32 && ((x + shift) / 4).is_multiple_of(2) {
                            155
                        } else {
                            16
                        }
                    })
                }
            };
            frames.push(frame);
        }

        let paired_rules = [ITU_R_BT1702_3, NHK_JBA_2020];
        let bands = Arc::new(
            Bands::with_threads(width, core::num::NonZeroUsize::new(4).expect("4 threads"))
                .expect("bands"),
        );
        let mut batch_analyzer =
            Analyzer::new_patterns_only(&paired_rules, ViewingCondition::Default, format, bands)
                .expect("batch analyzer");
        let mut seq_analyzer = Analyzer::new_patterns_only(
            &paired_rules,
            ViewingCondition::Default,
            format,
            Arc::new(Bands::new(width)),
        )
        .expect("seq analyzer");

        let mut batch_kept = Vec::new();
        let mut seq_kept = Vec::new();
        let mut preserved_sync_on_bright_step = false;
        let mut detached_on_bright_stripes = false;

        let is_current = |idx: usize| idx != 18;
        let mut global_idx = 0_usize;
        for chunk in frames.chunks(8) {
            let items: Vec<BatchReplayInput<'_>> = chunk
                .iter()
                .enumerate()
                .map(|(offset, f)| {
                    let idx = global_idx + offset;
                    BatchReplayInput {
                        frame: f,
                        current: is_current(idx),
                        needs_area: idx == 0 || is_current(idx - 1),
                        presence_bits: 0,
                    }
                })
                .collect();
            let base = global_idx;
            batch_analyzer
                .analyse_patterns_batch(&items, &mut batch_kept, |analyzer, _, local| {
                    let idx = base + local;
                    if let Some(peer_stage) = analyzer.patterns.iter().find(|s| s.peer.is_some()) {
                        if (10..18).contains(&idx)
                            && peer_stage.stand_in.is_none()
                            && peer_stage.synced_with_peer
                            && peer_stage.synced_motion_with_peer
                        {
                            preserved_sync_on_bright_step = true;
                        }
                        if (21..30).contains(&idx)
                            && peer_stage.stand_in.is_none()
                            && !peer_stage.synced_with_peer
                            && !peer_stage.synced_motion_with_peer
                        {
                            detached_on_bright_stripes = true;
                        }
                    }
                    Ok(BatchFrameAction::Continue)
                })
                .expect("batch replay");
            global_idx += chunk.len();
        }

        for (idx, f) in frames.iter().enumerate() {
            let current = is_current(idx);
            let needs_area = idx == 0 || is_current(idx - 1);
            for stage in &mut seq_analyzer.patterns {
                if let Some(det) = stage.detector.as_mut() {
                    det.history_only = !current;
                    det.known_empty_map = false;
                    if !needs_area {
                        det.skip_area();
                    }
                }
            }
            seq_analyzer
                .analyse_patterns(f, Some(&mut seq_kept))
                .expect("seq replay");
        }

        assert!(
            preserved_sync_on_bright_step,
            "post-map identical check must preserve synced_motion_with_peer on bright frame with non-periodic 218->235 edge"
        );
        assert!(
            detached_on_bright_stripes,
            "diverging bright stripes (218 vs 235) must immediately detach peer sync"
        );
        assert_eq!(batch_kept.len(), seq_kept.len());
        for (i, (b, s)) in batch_kept.iter().zip(&seq_kept).enumerate() {
            assert_eq!(
                format!("{b:?}"),
                format!("{s:?}"),
                "post-map sync preservation + history_only PresenceOnly elision must match sequential bit-exact at item {i}"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end test verifying no-edge checkpoint cadence reset and pending flush"
    )]
    fn free_no_edge_checkpoint_reset_refreshes_sampling_cadence_and_flushes_pending() {
        use std::sync::Arc;

        use crate::bands::Bands;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{FieldOrder, TimeBase};
        use crate::pattern::{BoundPlane, Dropped};
        use crate::rule_set::RULE_SETS;

        let width = 128_usize;
        let height = 96_usize;
        let pixels = width * height;
        let format = FrameFormat {
            width: u32::try_from(width).unwrap(),
            height: u32::try_from(height).unwrap(),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                matrix: Matrix::Bt709,
                range: Range::Narrow,
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 24).expect("24fps");
        let ts = |pts: i64| Timestamp { pts, time_base };

        let mut analyzer =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
        analyzer.part_from_pattern_stand_ins();
        analyzer.enable_async_pattern_bounds(2);
        analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);

        let dark_plane = Arc::new(vec![0_u32; pixels]);
        let block_ranges = Arc::new(vec![
            (0_u32, 0_u32);
            width.div_ceil(crate::bands::BAND_ROWS)
                * height.div_ceil(crate::bands::BAND_ROWS)
        ]);
        let cd = crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let stage_photos: Vec<usize> = analyzer
            .patterns
            .iter()
            .map(|st| st.key.photometry)
            .collect();
        let make_snaps = |lo: u32, hi: u32| -> Vec<super::BoundStageSnapshot> {
            stage_photos
                .iter()
                .map(|&photometry| super::BoundStageSnapshot {
                    photometry,
                    luminance: BoundPlane::Exact(Arc::clone(&dark_plane)),
                    block_ranges: Arc::clone(&block_ranges),
                    range: (lo, hi),
                    repeated: false,
                    peer_index: None,
                })
                .collect()
        };

        // Frame 0 (pts=0, has contrast): first frame must be unsampled checkpoint.
        analyzer
            .timeline
            .get_or_insert_with(|| crate::pattern::Timeline::new(time_base))
            .push(0);
        let _ = analyzer.build_prescan_plans(&make_snaps(10 * cd, 200 * cd));
        assert!(
            !analyzer.should_sample_pattern_with_override(ts(0), Some(ts(1)), false),
            "frame 0 must be unsampled"
        );
        assert_eq!(analyzer.pattern_last_full_ts, Some(ts(0)));

        // Frames 1..=9 (pts=1..=9, < 0.5s at 24fps): sampled.
        for pts in 1..=9_i64 {
            analyzer.timeline.as_mut().unwrap().push(pts);
            let _ = analyzer.build_prescan_plans(&make_snaps(10 * cd, 200 * cd));
            assert!(
                analyzer.should_sample_pattern_with_override(ts(pts), Some(ts(pts + 1)), false),
                "frame {pts} must be sampled"
            );
        }

        // Frame 10 (pts=10, flat/dark `!has_possible_edge` on all stages): free checkpoint reset!
        analyzer.timeline.as_mut().unwrap().push(10);
        let _ = analyzer.build_prescan_plans(&make_snaps(5 * cd, 5 * cd));
        assert_eq!(
            analyzer.pattern_last_full_ts,
            Some(ts(10)),
            "flat !has_possible_edge frame must reset pattern_last_full_ts"
        );
        assert!(
            !analyzer.should_sample_pattern_with_override(ts(10), Some(ts(11)), false),
            "flat !has_possible_edge frame acts as a free unsampled clean checkpoint"
        );

        // Frames 11..=20 (pts=11..=20, next <= 21 -> 21 - 10 = 11 < 12 ticks = 0.5s):
        // without the reset at pts=10, pts=11 (next=12) would have forced a full checkpoint!
        for pts in 11..=20_i64 {
            analyzer.timeline.as_mut().unwrap().push(pts);
            let _ = analyzer.build_prescan_plans(&make_snaps(10 * cd, 200 * cd));
            assert!(
                analyzer.should_sample_pattern_with_override(ts(pts), Some(ts(pts + 1)), false),
                "frame {pts} must remain sampled thanks to free reset at pts=10"
            );
        }

        // Frame 21 (next=22 -> 22 - 10 = 12 >= 12 ticks = 0.5s): scheduled full checkpoint.
        analyzer.timeline.as_mut().unwrap().push(21);
        let _ = analyzer.build_prescan_plans(&make_snaps(10 * cd, 200 * cd));
        assert!(
            !analyzer.should_sample_pattern_with_override(ts(21), Some(ts(22)), false),
            "frame 21 must trigger next scheduled checkpoint"
        );

        // Verify `verify_and_update_sampled_dropped` flushes `sampled_pending` when a sampled
        // frame completes with `unverified_mask == 0 && !triggers_retro`.
        let limits = analyzer.pattern_area_limits();
        let frame_px = super::frame_pixels(analyzer.frame);
        let bands = Bands::new(width);
        let snaps = make_snaps(5 * cd, 5 * cd);
        let mut scratch_pool = Vec::new();
        let mut need_clean = false;
        let ledger = analyzer.ledger.as_deref_mut().expect("ledger");
        let clean_bounds = || {
            Some(
                (0..analyzer.patterns.len())
                    .map(|_| (Dropped::default(), 0_u64, 0_u64))
                    .collect::<Vec<_>>(),
            )
        };
        let mut res1 = clean_bounds();
        let _ = super::verify_and_update_sampled_dropped(
            1,
            true,
            1,
            &mut res1,
            &snaps,
            &analyzer.patterns,
            &mut need_clean,
            ledger,
            &mut scratch_pool,
            &bands,
            &limits,
            frame_px,
        );
        assert_eq!(ledger.sampled_pending.len(), 1);
        let mut res2 = clean_bounds();
        let recycled = super::verify_and_update_sampled_dropped(
            2,
            true,
            0,
            &mut res2,
            &snaps,
            &analyzer.patterns,
            &mut need_clean,
            ledger,
            &mut scratch_pool,
            &bands,
            &limits,
            frame_px,
        );
        assert!(
            ledger.sampled_pending.is_empty() && !recycled.is_empty(),
            "sampled frame with unverified_mask == 0 must flush pending sampled planes"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 188 soundness test covering PreScanned::Empty, MappedZero, UnderCovered(None), peer_index, !has_possible_edge, and repeated frames"
    )]
    fn wave188_free_pass1_empty_presence_recording_soundness() {
        use crate::bands::Bands;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{BitDepth, FieldOrder, FrameFormat, TimeBase};
        use crate::pattern::{BoundPlane, Dropped, PreScanned};
        use crate::rule_set::RULE_SETS;
        use std::sync::Arc;

        let width = 128_usize;
        let height = 96_usize;
        let pixels = width * height;
        let format = FrameFormat {
            width: u32::try_from(width).unwrap(),
            height: u32::try_from(height).unwrap(),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                matrix: Matrix::Bt709,
                range: Range::Narrow,
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 24).expect("24fps");
        let mut analyzer =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
        analyzer.enable_async_pattern_bounds(2);
        analyzer.enable_pattern_replay(&RULE_SETS, ViewingCondition::Default);
        let n_stages = analyzer.patterns.len();
        assert!(
            n_stages >= 3,
            "RULE_SETS must have at least 3 pattern stages"
        );
        // Pick a `(leader_idx, peer_idx)` pair where `peer_idx` stands in for `leader_idx` (or
        // shares `peer_index = Some(leader_idx)`), plus a distinct active independent stage
        // (`detector.is_some()` and `stand_in.is_none()`).
        let (leader_idx, peer_idx) = analyzer
            .patterns
            .iter()
            .enumerate()
            .find_map(|(i, st)| st.stand_in.map(|si| (si.index, i)))
            .unwrap_or((0, 1));
        let indep_idx = analyzer
            .patterns
            .iter()
            .enumerate()
            .find_map(|(i, st)| {
                (i != leader_idx && i != peer_idx && st.detector.is_some() && st.stand_in.is_none())
                    .then_some(i)
            })
            .expect("RULE_SETS must have an independent active stage distinct from leader/peer");

        let dark_plane = Arc::new(vec![0_u32; pixels]);
        let block_ranges = Arc::new(vec![
            (0_u32, 0_u32);
            width.div_ceil(crate::bands::BAND_ROWS)
                * height.div_ceil(crate::bands::BAND_ROWS)
        ]);
        let cd = crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        let make_snaps = |lo: u32, hi: u32, repeated: bool, peer_target: Option<usize>| {
            analyzer
                .patterns
                .iter()
                .enumerate()
                .map(|(i, st)| super::BoundStageSnapshot {
                    photometry: st.key.photometry,
                    luminance: BoundPlane::Exact(Arc::clone(&dark_plane)),
                    block_ranges: Arc::clone(&block_ranges),
                    range: (lo, hi),
                    repeated,
                    peer_index: if i == peer_idx { peer_target } else { None },
                })
                .collect::<Vec<_>>()
        };

        // 1. Direct check of `prescanned_proven_presence_mask`:
        //    - `leader_idx`: `PreScanned::Empty` -> bit 1 (proven empty)
        //    - `peer_idx`: `None` with `peer_index = Some(leader_idx)` -> inherits bit 1 (proven empty!)
        //    - `indep_idx`: `PreScanned::UnderCovered(None)` (10% stripe!) -> MUST stay 0 (unknown!)
        let snaps_mixed = make_snaps(10 * cd, 150 * cd, false, Some(leader_idx));
        let mut prescanned: Vec<Option<PreScanned>> = vec![None; n_stages];
        prescanned[leader_idx] = Some(PreScanned::Empty);
        prescanned[indep_idx] = Some(PreScanned::UnderCovered {
            present: None,
            unsampled_exact: false,
        });
        let mz_idx = (0..n_stages).find(|&i| i != leader_idx && i != indep_idx && i != peer_idx);
        if let Some(m) = mz_idx {
            prescanned[m] = Some(PreScanned::MappedZero(Dropped::default()));
        }
        let mask =
            super::prescanned_proven_presence_mask(&prescanned, &snaps_mixed, &analyzer.patterns);
        assert_eq!(
            (mask >> (leader_idx * 2)) & 3,
            1,
            "PreScanned::Empty must record empty bit (1)"
        );
        assert_eq!(
            (mask >> (peer_idx * 2)) & 3,
            1,
            "agreeing within-frame peer must inherit proven empty bit (1)"
        );
        assert_eq!(
            (mask >> (indep_idx * 2)) & 3,
            0,
            "UnderCovered(None) (e.g. 10% stripe) MUST NEVER record empty bit"
        );
        if let Some(m) = mz_idx {
            assert_eq!(
                (mask >> (m * 2)) & 3,
                1,
                "PreScanned::MappedZero must record empty bit (1)"
            );
        }

        // 2. Verify `note_restart_parts` records free empty bits even when `certified == false`
        //    (e.g. another stage was unresolved) and propagates across repeated frames, while
        //    NEVER marking `UnderCovered(None)` as empty.
        let timeline = analyzer
            .timeline
            .get_or_insert_with(|| crate::pattern::Timeline::new(time_base));
        timeline.push(0);
        timeline.push(1);
        timeline.push(2);
        let bands = Bands::new(width);

        // Frame 1: leader Empty, peer inherits, indep UnderCovered(None).
        let ledger = analyzer.ledger.as_deref_mut().expect("ledger");
        let timeline = analyzer.timeline.as_ref().expect("timeline");
        super::replay::note_restart_parts(
            ledger,
            timeline,
            &analyzer.patterns,
            format,
            &bands,
            1,
            &snaps_mixed,
            false,
            None,
            mask,
        );
        let p1 = ledger.presence_at(1);
        assert_eq!(
            (p1 >> (leader_idx * 2)) & 3,
            1,
            "frame 1 leader stage must be recorded proven empty"
        );
        assert_eq!(
            (p1 >> (peer_idx * 2)) & 3,
            1,
            "frame 1 peer stage must be recorded proven empty"
        );
        assert_eq!(
            (p1 >> (indep_idx * 2)) & 3,
            0,
            "frame 1 independent stage (UnderCovered(None)) must remain unknown (0)"
        );

        // Frame 2: repeated of frame 1 -> inherits proven empty bits, keeps indep_idx unknown!
        let snaps_rep = make_snaps(10 * cd, 150 * cd, true, Some(leader_idx));
        super::replay::note_restart_parts(
            ledger,
            timeline,
            &analyzer.patterns,
            format,
            &bands,
            2,
            &snaps_rep,
            false,
            None,
            0,
        );
        let p2 = ledger.presence_at(2);
        assert_eq!(
            (p2 >> (leader_idx * 2)) & 3,
            1,
            "repeated frame 2 leader stage must inherit proven empty"
        );
        assert_eq!(
            (p2 >> (peer_idx * 2)) & 3,
            1,
            "repeated frame 2 peer stage must inherit proven empty"
        );
        assert_eq!(
            (p2 >> (indep_idx * 2)) & 3,
            0,
            "repeated frame 2 independent stage must still remain unknown (0)"
        );

        // Frame 3: flat `!has_possible_edge` frame with `prescanned = [None; _]` and `certified = false`
        // -> ALL active stages record proven empty (1)!
        let snaps_flat = make_snaps(5 * cd, 5 * cd, false, None);
        super::replay::note_restart_parts(
            ledger,
            timeline,
            &analyzer.patterns,
            format,
            &bands,
            3,
            &snaps_flat,
            false,
            None,
            0,
        );
        let p3 = ledger.presence_at(3);
        for i in 0..n_stages.min(8) {
            assert_eq!(
                (p3 >> (i * 2)) & 3,
                1,
                "flat !has_possible_edge frame 3 stage {i} must record proven empty (1)"
            );
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies parallel Pass-1 buffer release and parallel verify on repeat and non-repeat frames"
    )]
    fn wave218a_parallel_verify_and_parallel_release_pass1_buffers() {
        use std::num::NonZeroUsize;
        use std::sync::Mutex;

        use crate::bands::Bands;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{ChromaSubsampling, FieldOrder, TimeBase};
        use crate::rule_set::RULE_SETS;

        let width = 64_usize;
        let height = 32_usize;
        let format = FrameFormat {
            width: u32::try_from(width).unwrap(),
            height: u32::try_from(height).unwrap(),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 25).expect("valid tb");
        let make_frame = |pts: i64, luma: u8| -> Frame {
            Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y: vec![luma; width * height],
                    cb: vec![128_u8; (width / 2) * (height / 2)],
                    cr: vec![128_u8; (width / 2) * (height / 2)],
                },
            )
            .expect("valid frame")
        };

        let mut analyzer = Analyzer::with_options(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            super::AnalyzerOptions {
                threads: NonZeroUsize::new(4).expect("4 threads"),
                ..Default::default()
            },
        )
        .expect("4-thread analyzer");
        let f0 = make_frame(0, 64);
        let f1 = make_frame(1, 180);
        let f2 = make_frame(2, 180); // raw repeat of f1
        analyzer.analyse(&f0).expect("analyse f0");
        analyzer.analyse(&f1).expect("analyse f1");
        analyzer.analyse(&f2).expect("analyse f2");

        // Verify parallel release_pass1_buffers (>= 4 threads) clears Pass-1 scratch while preserving
        // post-Pass-1 metadata.
        analyzer.release_pass1_buffers();
        assert!(analyzer.all6_static.is_none());
        assert_eq!(analyzer.packed_u64_pool, Vec::<Vec<Vec<u64>>>::new());
        assert!(analyzer.timeline.is_some());

        // Verify parallel `verify` in `run_precompute_replay_batch` accepts valid batches and catches
        // tampered frames on both non-repeat (pos 0) and raw-repeat (pos 2) entries.
        let par_bands =
            Bands::with_threads(width, NonZeroUsize::new(4).expect("4")).expect("bands");
        let worker_pool: Mutex<Vec<crate::pattern::ReplayBatchWorkerScratch>> =
            Mutex::new(Vec::new());
        let make_entries = || {
            [(&f0, 1_u32), (&f1, 2_u32), (&f2, 3_u32)]
                .into_iter()
                .map(|(frame, number)| super::ReplayBatchEntry {
                    number,
                    frame: super::BatchFrame::Borrowed(frame),
                    current: true,
                    needs_area: true,
                    presence_bits: 0,
                    still_skip_mode: crate::pattern::PatternDetector::STILL_FULL,
                })
                .collect::<Vec<_>>()
        };

        let prep_ok = analyzer
            .prepare_replay_batch(make_entries(), 0, true, Some(&par_bands))
            .expect("prep_ok");
        assert!(prep_ok.raw_repeat[2], "f2 must be flagged raw_repeat of f1");
        let computed_ok = Analyzer::run_precompute_replay_batch(
            prep_ok,
            &par_bands,
            &worker_pool,
            4,
            Some(&|_pos, _frame| true),
        );
        assert!(computed_ok.verify_ok);
        analyzer.recycle_precomputed_replay_batch(computed_ok, Some(4));

        let prep_bad_non_repeat = analyzer
            .prepare_replay_batch(make_entries(), 0, true, Some(&par_bands))
            .expect("prep_bad_non_repeat");
        let computed_bad_non_repeat = Analyzer::run_precompute_replay_batch(
            prep_bad_non_repeat,
            &par_bands,
            &worker_pool,
            4,
            Some(&|pos, _frame| pos != 0),
        );
        assert!(
            !computed_bad_non_repeat.verify_ok,
            "parallel verify must reject tampered non-repeat frame"
        );
        analyzer.recycle_precomputed_replay_batch(computed_bad_non_repeat, Some(4));

        let prep_bad_repeat = analyzer
            .prepare_replay_batch(make_entries(), 0, true, Some(&par_bands))
            .expect("prep_bad_repeat");
        assert!(prep_bad_repeat.raw_repeat[2]);
        let computed_bad_repeat = Analyzer::run_precompute_replay_batch(
            prep_bad_repeat,
            &par_bands,
            &worker_pool,
            4,
            Some(&|pos, _frame| pos != 2),
        );
        assert!(
            !computed_bad_repeat.verify_ok,
            "parallel verify must reject tampered raw-repeat frame"
        );
        analyzer.recycle_precomputed_replay_batch(computed_bad_repeat, Some(4));
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies parallel detached Phase-2 parity against single-threaded exact replay"
    )]
    fn wave220a_parallel_detached_phase2_matches_single_threaded_bit_exact() {
        use std::num::NonZeroUsize;
        use std::sync::Mutex;

        use crate::bands::Bands;
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{ChromaSubsampling, FieldOrder, TimeBase};
        use crate::rule_set::RULE_SETS;

        let width = 128_usize;
        let height = 96_usize;
        let format = FrameFormat {
            width: u32::try_from(width).unwrap(),
            height: u32::try_from(height).unwrap(),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 24).expect("24 fps");

        // Build 8 frames where bright stripes (>= 160 cd/m^2, Y=215 vs Y=235) cause NHK/JBA to
        // detach from ITU-R on frames 0..5 (including a raw repeat on frame 3), followed by dark
        // stripes on frames 6..7 that re-agree.
        let make_striped = |pts: i64, phase: usize, bright: bool| {
            let mut y = vec![32_u8; width * height];
            let (lo, hi) = if bright {
                (215_u8, 235_u8)
            } else {
                (32_u8, 160_u8)
            };
            for r in 0..height {
                for c in 0..width {
                    if r < height / 2 {
                        y[r * width + c] = if ((c + phase) / 4).is_multiple_of(2) {
                            hi
                        } else {
                            lo
                        };
                    } else if ((c + phase) / 4).is_multiple_of(2) {
                        y[r * width + c] = 160;
                    }
                }
            }
            Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y,
                    cb: vec![128_u8; (width / 2) * (height / 2)],
                    cr: vec![128_u8; (width / 2) * (height / 2)],
                },
            )
            .expect("valid frame")
        };

        let frames = [
            make_striped(0, 0, true),
            make_striped(1, 2, true),
            make_striped(2, 4, true),
            make_striped(3, 4, true), // raw repeat while detached
            make_striped(4, 6, true),
            make_striped(5, 0, true),
            make_striped(6, 2, false),
            make_striped(7, 4, false),
        ];

        let run_batch = |threads: usize| {
            let mut analyzer = Analyzer::with_options(
                &RULE_SETS,
                ViewingCondition::Default,
                format,
                super::AnalyzerOptions {
                    threads: NonZeroUsize::new(threads).expect("threads"),
                    ..Default::default()
                },
            )
            .expect("threaded analyzer");
            let pool = Bands::with_threads(width, NonZeroUsize::new(threads).expect("threads"))
                .expect("bands");
            let worker_pool: Mutex<Vec<crate::pattern::ReplayBatchWorkerScratch>> =
                Mutex::new(Vec::new());
            let entries: Vec<_> = frames
                .iter()
                .enumerate()
                .map(|(i, frame)| super::ReplayBatchEntry {
                    number: u32::try_from(i + 1).unwrap(),
                    frame: super::BatchFrame::Borrowed(frame),
                    current: i >= 2,
                    needs_area: i >= 2,
                    presence_bits: 0,
                    still_skip_mode: crate::pattern::PatternDetector::STILL_FULL,
                })
                .collect();
            let prep = analyzer
                .prepare_replay_batch(entries, 0, true, Some(&pool))
                .expect("prep");
            let pre = Analyzer::run_precompute_replay_batch(prep, &pool, &worker_pool, 4, None);
            let mut kept = Vec::new();
            let consumed = analyzer
                .consume_precomputed_replay_batch(
                    pre,
                    &mut kept,
                    Some(&pool),
                    Some(4),
                    |_an, _kept, _f, _num| Ok(super::BatchFrameAction::Continue),
                )
                .expect("consume");
            assert_eq!(consumed, frames.len());
            (kept, analyzer.finish().expect("finish"))
        };

        let (kept_1t, rep_1t) = run_batch(1);
        let (kept_4t, rep_4t) = run_batch(4);
        assert_eq!(
            format!("{kept_1t:?}"),
            format!("{kept_4t:?}"),
            "3-way concurrent detached Phase 2 must produce bit-identical replayed measurements"
        );
        assert_eq!(
            rep_1t, rep_4t,
            "3-way concurrent detached Phase 2 must produce bit-identical AnalysisReport"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 232a test verifying single/pair #3A unsampled_exact tag and compute_unverified_dropped_mask propagation"
    )]
    fn wave232a_3a_unsampled_exact_clears_unverified_dropped_mask() {
        use crate::bands::{BAND_ROWS, Bands};
        use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
        use crate::frame::{BitDepth, FieldOrder, FrameFormat, TimeBase};
        use crate::pattern::{
            BoundPlane, PreScanScratch, PreScanned, pre_scan_bound_pair, pre_scan_bound_single,
        };
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::rule_set::RULE_SETS;
        use crate::viewing_condition::ViewingCondition;
        use std::sync::Arc;

        let width = 256_usize;
        let height = 160_usize;
        let pixels = (width * height) as u64;
        let format = FrameFormat {
            width: u32::try_from(width).expect("u32 width"),
            height: u32::try_from(height).expect("u32 height"),
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let analyzer =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("analyzer");
        let limits = analyzer.pattern_area_limits();
        let exceeds = |count: u64| limits.iter().any(|area| area.is_exceeded(count, pixels));

        // Build a small localized stripe patch (`y in 0..16, x in 0..64`, 2.5% of frame area)
        // on a uniform dark background so `#3A` (`regularity_span_block_union`) resolves it
        // with zero line subsampling even when `allow_sampled == true`.
        let lo = 10 * LUMINANCE_UNITS_PER_CD_M2;
        let hi = 120 * LUMINANCE_UNITS_PER_CD_M2;
        let mut lum = vec![lo; width * height];
        for y in 0..16 {
            for x in 0..64 {
                if (x / 2) % 2 == 0 {
                    lum[y * width + x] = hi;
                }
            }
        }
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let mut block_ranges = vec![(u32::MAX, 0_u32); block_cols * block_rows];
        for y in 0..height {
            for x in 0..width {
                let v = lum[y * width + x];
                let slot = &mut block_ranges[(y / BAND_ROWS) * block_cols + (x / BAND_ROWS)];
                slot.0 = slot.0.min(v);
                slot.1 = slot.1.max(v);
            }
        }
        let plane = BoundPlane::Exact(Arc::new(lum));
        let blocks_arc = Arc::new(block_ranges);
        let bands = Bands::new(width);
        let mut scratch = PreScanScratch::default();

        let stage0 = &analyzer.patterns[0];
        let (res_single, _) = pre_scan_bound_single(
            &plane,
            width,
            stage0.key.critical_difference,
            &stage0.band,
            stage0.key.least_pairs,
            stage0.key.checkerboards_exempt,
            &blocks_arc,
            (lo, hi),
            false,
            true, // allow_sampled
            false,
            None,
            &bands,
            &mut scratch,
            &exceeds,
        );
        assert!(
            matches!(
                res_single,
                PreScanned::UnderCovered {
                    unsampled_exact: true,
                    ..
                }
            ),
            "localized #3A stripe patch must return UnderCovered with unsampled_exact=true, got {res_single:?}"
        );

        // Also check pair pre-scan (`pre_scan_bound_pair`) with `allow_sampled == true`.
        let peer_idx = analyzer
            .patterns
            .iter()
            .position(|s| s.peer.is_some())
            .expect("peer stage");
        let leader_idx = analyzer.patterns[peer_idx].peer.unwrap().index;
        let cutoff = analyzer.patterns[peer_idx].peer.unwrap().cutoff;
        let (res_a, res_b, _, _) = pre_scan_bound_pair(
            &plane,
            width,
            analyzer.patterns[leader_idx].key.critical_difference,
            analyzer.patterns[peer_idx].key.critical_difference,
            cutoff,
            &analyzer.patterns[leader_idx].band,
            analyzer.patterns[leader_idx].key.least_pairs,
            analyzer.patterns[leader_idx].key.checkerboards_exempt,
            analyzer.patterns[peer_idx].key.checkerboards_exempt,
            &blocks_arc,
            (lo, hi),
            false,
            true, // allow_sampled
            false,
            None,
            &bands,
            &mut scratch,
            false,
            &exceeds,
        );
        assert!(
            matches!(
                res_a,
                PreScanned::UnderCovered {
                    unsampled_exact: true,
                    ..
                }
            ) && matches!(
                res_b,
                PreScanned::UnderCovered {
                    unsampled_exact: true,
                    ..
                }
            ),
            "pair #3A stripe patch must set unsampled_exact=true on both stages, got ({res_a:?}, {res_b:?})"
        );

        // Verify `compute_unverified_dropped_mask`:
        // 1. `#3A` `unsampled_exact: true` clears the unverified bit even when `was_sampled == true`.
        // 2. Sampled-only `unsampled_exact: false` STILL sets the unverified bit and propagates
        //    through `peer_index` and `repeated` frames.
        let n_stages = analyzer.patterns.len();
        let make_snaps = |repeated: bool, peer_target: Option<usize>| {
            (0..n_stages)
                .map(|i| super::pattern_async::BoundStageSnapshot {
                    photometry: analyzer.patterns[i].key.photometry,
                    luminance: plane.clone(),
                    block_ranges: Arc::clone(&blocks_arc),
                    range: (lo, hi),
                    repeated,
                    peer_index: if i == peer_idx { peer_target } else { None },
                })
                .collect::<Vec<_>>()
        };
        let snaps = make_snaps(false, Some(leader_idx));
        let mut prescanned: Vec<Option<PreScanned>> = vec![None; n_stages];
        prescanned[leader_idx] = Some(res_a);
        let mask_exact = super::compute_unverified_dropped_mask(
            true,
            &prescanned,
            &snaps,
            &analyzer.patterns,
            0,
        );
        assert_eq!(
            mask_exact, 0,
            "#3A unsampled_exact UnderCovered must clear unverified_mask for leader and agreeing peer"
        );

        prescanned[leader_idx] = Some(PreScanned::UnderCovered {
            present: None,
            unsampled_exact: false,
        });
        let mask_sampled = super::compute_unverified_dropped_mask(
            true,
            &prescanned,
            &snaps,
            &analyzer.patterns,
            0,
        );
        assert_ne!(
            mask_sampled & (1_u8 << leader_idx),
            0,
            "sampled-only UnderCovered must remain unverified when was_sampled=true"
        );
        assert_ne!(
            mask_sampled & (1_u8 << peer_idx),
            0,
            "agreeing peer of sampled-only UnderCovered must inherit unverified bit"
        );
        let snaps_rep = make_snaps(true, None);
        let empty_pre: Vec<Option<PreScanned>> = vec![None; n_stages];
        let mask_rep = super::compute_unverified_dropped_mask(
            true,
            &empty_pre,
            &snaps_rep,
            &analyzer.patterns,
            mask_sampled,
        );
        assert_eq!(
            mask_rep & (1_u8 << leader_idx),
            1_u8 << leader_idx,
            "repeated frame must preserve prior unverified bit"
        );
        let mask_unsampled_job = super::compute_unverified_dropped_mask(
            false,
            &prescanned,
            &snaps,
            &analyzer.patterns,
            0,
        );
        assert_eq!(
            mask_unsampled_job, 0,
            "was_sampled=false job must never mark UnderCovered unverified"
        );
        let _ = TimeBase::new(1, 24);
    }

    #[test]
    fn trim_replay_spares_preserves_shared_map_pool_entries() {
        use super::{MapBufferPool, replay};
        use crate::rule_set::RULE_SETS;
        use std::sync::Arc;

        let format = FrameFormat {
            width: 64,
            height: 64,
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let mut analyzer = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).unwrap();
        let cap = replay::SHARED_REPLAY_MAP_POOL_CAP;
        assert_eq!(cap, 6);
        let shared = Arc::new(MapBufferPool::with_cap(cap));
        for _ in 0..8 {
            shared.put_full(vec![crate::pattern::MapPixel::default(); 8], [0; 2]);
            shared.put_compact(vec![crate::pattern::MapPixel::default(); 4]);
        }
        analyzer.map_pool = Arc::clone(&shared);
        analyzer.trim_replay_spares(1);
        assert_eq!(
            shared.pooled_counts(),
            (cap, cap),
            "trim_replay_spares must not evict entries from the shared replay MapBufferPool"
        );
    }
}
