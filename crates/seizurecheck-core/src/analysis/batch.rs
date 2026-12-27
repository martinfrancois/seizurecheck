//! Band-persistent multi-frame batch execution for whole-frame `Admitter::All` passes.
//!
//! Processing a small batch of `K` consecutive frames per horizontal band keeps per-pixel
//! flash detection (`Extrema`, `ShareStates`, `ChannelLeg`) and run-ring (`Counter`) state
//! resident in each core's private L2 cache across all `K` frames, cutting DRAM traffic and
//! cross-core synchronization barriers while remaining bit-for-bit identical to single-frame
//! analysis.

use std::collections::VecDeque;
use std::sync::Arc;

use super::counting::Arrival;
use super::oldest_frame_compared;
use super::pattern_async::PreScanJob;
use super::red_cohorts::{CohortAdmission, Part, SparseRedEvent, add_differences, pixel_number};
use super::rule_state::{links_moving_red, runs_over};
use super::stages::{CodeValueHistory, Detection, FrameSummary, GradualRed, detection_for};
use super::{AnalysisError, Analyzer, FrameTime, MeasurementPass, Offered, frame_pixels};
use crate::bands::BAND_ROWS;
use crate::flash::clock::{ClockError, Edge, FrameNumber};
use crate::flash::counting::{
    BandRecordPlan, BandRing, BatchOverSnap, FlashArea, LONGEST_PACKED_WINDOW,
    LONGEST_SLICED_WINDOW, Recorded, TwinDepScratch,
};
use crate::flash::detection::{
    Direction, ExtremaSliceMut, count_directions, detect_short_turns, detect_short_turns_bits,
    pack_bools_into_bits, pack_flags_64,
};
use crate::flash::map::{Places, Started};
use crate::flash::moving::Levels;
use crate::flash::moving_count::{BandCells, cell_side};
use crate::flash::red::{self, Broken, Excursion, RedPlanes, RedShares, UnbrokenFrame};
use crate::frame::{Frame, Timestamp};
use crate::photometry::{LUMINANCE_UNITS_PER_CD_M2, RedTest};
use crate::rule_set::{COUNTING_WINDOW, CriticalDifference, LuminanceTransition};

/// Maximum number of consecutive frames grouped into one band-persistent batch.
pub(super) const MAX_BATCH_FRAMES: usize = 7;

struct BatchFramePlan {
    number: FrameNumber,
    position: u64,
    timestamp: Timestamp,
    next: Option<Timestamp>,
    window_from: FrameNumber,
    hist_span: usize,
    keep_from: FrameNumber,
    lum_from: FrameNumber,
    red_froms: Vec<FrameNumber>,
}

struct BatchPlan {
    frames: Vec<BatchFramePlan>,
    long_det: usize,
    short_det: usize,
    near_place: Option<usize>,
    near_counts: Vec<usize>,
    need_near_area: Vec<[bool; MAX_BATCH_FRAMES]>,
    /// For each stage, whether the flash area at each frame before the last can be large in the
    /// view. The last frame measures its own area.
    need_view_area: Vec<[bool; MAX_BATCH_FRAMES]>,
    /// Whether the counts of the batch are kept in bit slices.
    in_bit_slices: bool,
    red_needs_count: Vec<bool>,
}

#[derive(Default)]
struct BatchWorkerScratch {
    code_ring: [Vec<[u8; 3]>; 3],
    red_ring: [Vec<bool>; 3],
    tr_long: Vec<Option<Direction>>,
    tr_short: Vec<Option<Direction>>,
    tr_reds: Vec<Vec<Option<Direction>>>,
    long_dirty: bool,
    short_dirty: bool,
    red_dirty: [bool; 8],
    changed_masks: Vec<u64>,
    tr_masks_long: Vec<u64>,
    tr_masks_short: Vec<u64>,
    // SoA + compact-bitset scratch for 64-pixel-aligned 8-bit SDR fast path.
    soa_r: [Vec<u8>; 3],
    soa_g: [Vec<u8>; 3],
    soa_b: [Vec<u8>; 3],
    red_bits_ring: [Vec<u64>; 3],
    beyond_cache: red::BeyondCache,
    light_changed_masks: Vec<u64>,
    sc_single_masks: Vec<u64>,
    sc_multi_masks: Vec<u64>,
    sc_toward_masks: Vec<u64>,
    tr_rise_long: Vec<u64>,
    tr_fall_long: Vec<u64>,
    tr_rise_short: Vec<u64>,
    tr_fall_short: Vec<u64>,
    red_rise: Vec<Vec<u64>>,
    red_fall: Vec<Vec<u64>>,
    dep_scratch: TwinDepScratch,
}

/// What the loop over the pixels of a band found at one frame, besides the transitions.
#[expect(
    clippy::struct_excessive_bools,
    reason = "per-band per-frame summary flags mirror the single-frame fused band output"
)]
struct BandMeasured {
    same_code: bool,
    any_red: bool,
    deferred_red_popcount: u32,
    deferred_red_w0: usize,
    deferred_red_bits: Vec<u64>,
    same_lum: bool,
    block_changed: [u64; 4],
    det_gradual: bool,
    red_detected: Vec<red::Detected>,
}

struct BatchBandFrameOut {
    measured: BandMeasured,
    min_lum: u32,
    max_lum: u32,
    det_any: [bool; 2],
    red_counts: Vec<[usize; 2]>,
    count_recorded: Vec<Option<Recorded>>,
    near_areas: Vec<Option<FlashArea>>,
    /// The flash area of each stage that can be large in the view.
    view_areas: Vec<Option<FlashArea>>,
    /// The transitions of each detection stage in cells, where it has any.
    cells: [Option<BandCells>; 2],
    /// The transitions of each red detection stage in cells, where it has any
    /// and a rule set links them.
    red_cells: Vec<Option<BandCells>>,
    sample_lum: Vec<u32>,
    sparse_red: Vec<Vec<SparseRedEvent>>,
    /// The runs that start, for each stage with a map of the flashes.
    started: Started,
}

/// The transitions of one detector in one band at one frame, as the loop over the pixels wrote
/// them. The end of the frame reads both forms alike, so a rule about transitions stands once.
#[derive(Clone, Copy)]
enum BandTransitions<'a> {
    /// A bit for each pixel that rose and one for each that fell.
    Bits { rise: &'a [u64], fall: &'a [u64] },
    /// The direction of each pixel. `masks` has a bit for each pixel with a direction.
    Directions {
        each: &'a [Option<Direction>],
        masks: Option<&'a [u64]>,
    },
}

impl BandTransitions<'_> {
    /// The number of pixels that rose and that fell.
    fn count(self) -> [usize; 2] {
        match self {
            Self::Bits { rise, fall } => {
                [rise, fall].map(|bits| bits.iter().map(|word| word.count_ones() as usize).sum())
            }
            Self::Directions { each, .. } => count_directions(each),
        }
    }

    /// Gives `take` each pixel with a transition, in order.
    fn for_each(self, mut take: impl FnMut(usize, Direction)) {
        match self {
            Self::Bits { rise, fall } => {
                for (block, (&rise, &fall)) in rise.iter().zip(fall).enumerate() {
                    let mut changed = rise | fall;
                    while changed != 0 {
                        let bit = changed.trailing_zeros() as usize;
                        changed &= changed - 1;
                        let direction = if (rise >> bit) & 1 != 0 {
                            Direction::Rising
                        } else {
                            Direction::Falling
                        };
                        take(block * 64 + bit, direction);
                    }
                }
            }
            Self::Directions { each, .. } => {
                for (pixel, &direction) in each.iter().enumerate() {
                    if let Some(direction) = direction {
                        take(pixel, direction);
                    }
                }
            }
        }
    }

    /// Takes the transitions into the run ring of a count.
    fn record(
        self,
        ring: &mut BandRing<'_>,
        plan: BandRecordPlan,
        dep_scratch: &mut TwinDepScratch,
    ) -> Option<Recorded> {
        match self {
            Self::Bits { rise, fall } => {
                let mut recorded = None;
                ring.record_bits_into_nz(rise, fall, None, plan, &mut recorded, dep_scratch);
                recorded
            }
            Self::Directions { each, masks } => Some(ring.record(each, masks, plan)),
        }
    }

    /// The transitions in cells, for a moving count.
    fn cells(self, width: usize, height: usize, rows: usize) -> BandCells {
        let side = cell_side(width, height);
        let mut cells = BandCells::empty(width, rows, side);
        match self {
            Self::Bits { rise, fall } => cells.add_bits_nz(width, 0..rows, rise, fall, None),
            Self::Directions {
                each,
                masks: Some(masks),
            } => cells.add_changed(width, each, masks),
            Self::Directions { each, masks: None } => return BandCells::of(width, side, each),
        }
        cells
    }
}

/// What the end of a frame needs that is the same for every band and frame of a batch.
struct BandFrameEnd<'a> {
    width: usize,
    height: usize,
    plan: &'a BatchPlan,
    /// The counts with a map of the flashes, and where its cells lie.
    map_stages: &'a [(usize, Arc<Places>)],
    count_detections: &'a [Detection],
    near_count_flags: &'a [bool],
    /// For each stage, the place of the run that takes a pixel over the transition limit.
    fail_places: &'a [usize],
    red_is_gradual: &'a [bool],
    links_moving: [bool; 2],
    links_moving_red: &'a [bool],
}

/// The transitions one band has at one frame, `None` for a detector without any.
struct BandFrameTransitions<'a> {
    long: Option<BandTransitions<'a>>,
    short: Option<BandTransitions<'a>>,
    reds: Vec<Option<BandTransitions<'a>>>,
}

/// The state of a band that the end of a frame reads and changes.
struct BandFrameState<'a, 'b> {
    reds: &'a [(&'b mut [Option<Direction>], BatchRedSlice<'b>)],
    counts: &'a mut [BandRing<'b>],
    near_newest: &'a mut [FrameNumber],
    dep_scratch: &'a mut TwinDepScratch,
}

impl BandFrameEnd<'_> {
    /// The number of red changes in each direction, where a rule set needs it, and the gradual
    /// ones one by one on every frame but the last, whose state stays for the next batch.
    fn red_changes(
        &self,
        [first_row, f]: [usize; 2],
        transitions: &BandFrameTransitions<'_>,
        reds: &[(&mut [Option<Direction>], BatchRedSlice<'_>)],
    ) -> (Vec<[usize; 2]>, Vec<Vec<SparseRedEvent>>) {
        let number = self.plan.frames[f].number;
        let is_last = f + 1 == self.plan.frames.len();
        let num_reds = transitions.reds.len();
        let mut red_counts = vec![[0_usize; 2]; num_reds];
        let mut sparse_red = vec![Vec::new(); num_reds];
        for (ri, &red) in transitions.reds.iter().enumerate() {
            let first = first_row * self.width;
            let Some(red) = red else {
                if !is_last && let BatchRedSlice::RedShare8 { unbroken, .. } = &reds[ri].1 {
                    let differences = unbroken.differences(number);
                    add_differences(&mut sparse_red[ri], first, differences);
                }
                continue;
            };
            if self.plan.red_needs_count[ri] {
                red_counts[ri] = red.count();
            }
            if !is_last && self.red_is_gradual[ri] {
                let events = &mut sparse_red[ri];
                let mut event = |pixel, direction, origin_frame, continuous_from| {
                    events.push(SparseRedEvent {
                        pixel: pixel_number(first + pixel),
                        direction,
                        origin_frame,
                        continuous_from,
                        part: Part::Broken,
                    });
                };
                match &reds[ri].1 {
                    BatchRedSlice::SingleChannel { legs, .. } => red.for_each(|i, direction| {
                        let leg = &legs[i];
                        event(i, direction, leg.origin_frame(), leg.continuous_from());
                    }),
                    BatchRedSlice::RedShare8 {
                        origins,
                        cold,
                        unbroken,
                        ..
                    } => {
                        red.for_each(|i, direction| {
                            event(i, direction, origins[i], cold[i].continuous_from);
                        });
                        add_differences(events, first, unbroken.differences(number));
                    }
                    BatchRedSlice::Sampled | BatchRedSlice::Deferred => {}
                }
            }
        }
        (red_counts, sparse_red)
    }

    /// Takes the transitions of frame `f` of the batch into the counts, the maps and the near
    /// areas of band `band`, and puts together what the band says about the frame.
    fn finish(
        &self,
        [band, f]: [usize; 2],
        measured: BandMeasured,
        blocks: &[(u32, u32)],
        sample_lum: Vec<u32>,
        transitions: &BandFrameTransitions<'_>,
        state: BandFrameState<'_, '_>,
    ) -> BatchBandFrameOut {
        let fp = &self.plan.frames[f];
        let first_row = band * BAND_ROWS;
        let rows = BAND_ROWS.min(self.height - first_row);
        let (min_lum, max_lum) = blocks
            .iter()
            .fold((u32::MAX, 0), |(low, high), &(block_low, block_high)| {
                (low.min(block_low), high.max(block_high))
            });

        let BandFrameState {
            reds,
            counts,
            near_newest,
            dep_scratch,
        } = state;
        let (red_counts, sparse_red) = self.red_changes([first_row, f], transitions, reds);

        // Record into L2-hot BandRings and compute near_area when active on intermediate frames.
        let rec_plan = BandRecordPlan::for_packed(fp.number, fp.window_from, fp.hist_span);
        let num_counts = counts.len();
        let mut count_recorded = Vec::with_capacity(num_counts);
        let mut near_areas = vec![None; num_counts];
        let mut view_areas = vec![None; num_counts];
        let mut started = Started::of_maps(self.map_stages.len());
        let is_last = f + 1 == self.plan.frames.len();
        for (ci, ring) in counts.iter_mut().enumerate() {
            let found = match self.count_detections[ci] {
                Detection::Luminance(di) if di == self.plan.long_det => transitions.long,
                Detection::Luminance(di) if di == self.plan.short_det => transitions.short,
                Detection::Red(ri) => transitions.reds[ri],
                Detection::Luminance(_) => unreachable!(),
            };
            let recorded = match found {
                Some(found) => found.record(ring, rec_plan, dep_scratch),
                // Bit slices count the runs of the window, so those that leave it are taken off.
                None if ring.is_bitsliced() => ring.expire_band_packed(rec_plan),
                None => None,
            };
            if found.is_some()
                && let Some((map, (_, places))) = (0..)
                    .zip(self.map_stages)
                    .find(|(_, (stage, _))| *stage == ci)
            {
                ring.for_each_started(fp.number, |block, pixels| {
                    started.add(places, [map, band, block], pixels);
                });
            }
            if is_last {
                ring.finish_batch_frames(fp.number, fp.window_from);
            }
            if let Some(recorded) = &recorded
                && let Some(near) = self.plan.near_place
                && self.near_count_flags[ci]
            {
                near_newest[ci] = near_newest[ci].max(recorded.newest_at(near));
            }
            if !is_last
                && self.plan.need_near_area[ci][f]
                && let Some(near) = self.plan.near_place
                // Bit slices don't report a run that reaches this place, so its area is always
                // looked up.
                && (near_newest[ci] >= fp.window_from || ring.is_bitsliced())
            {
                near_areas[ci] = Some(ring.area_of(near, fp.window_from, self.width, first_row));
            }
            if self.plan.need_view_area[ci][f] {
                let place = self.fail_places[ci];
                view_areas[ci] = Some(ring.area_of(place, fp.window_from, self.width, first_row));
            }
            count_recorded.push(recorded);
        }

        let mut det_any = [false; 2];
        let mut cells = [None, None];
        for (di, found) in [
            (self.plan.long_det, transitions.long),
            (self.plan.short_det, transitions.short),
        ] {
            det_any[di] = found.is_some();
            if self.links_moving[di] {
                cells[di] = found.map(|found| found.cells(self.width, self.height, rows));
            }
        }
        let red_cells = transitions
            .reds
            .iter()
            .zip(self.links_moving_red)
            .map(|(red, &linked)| {
                red.filter(|_| linked)
                    .map(|red| red.cells(self.width, self.height, rows))
            })
            .collect();
        BatchBandFrameOut {
            measured,
            min_lum,
            max_lum,
            det_any,
            red_counts,
            count_recorded,
            near_areas,
            view_areas,
            cells,
            red_cells,
            sample_lum,
            sparse_red,
            started,
        }
    }
}

struct BatchBandOut {
    frames: Vec<BatchBandFrameOut>,
}

enum BatchRedSlice<'a> {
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
    },
    Deferred,
}

struct BatchBandJob<'a> {
    band: usize,
    len: usize,
    lum_outs: Vec<&'a mut [u32]>,
    lum_q_outs: Vec<&'a mut [i16]>,
    block_outs: Vec<&'a mut [(u32, u32)]>,
    code_tail_outs: Vec<&'a mut [[u8; 3]]>,
    red_tail_outs: Vec<&'a mut [bool]>,
    extrema: ExtremaSliceMut<'a>,
    final_long_tr: &'a mut [Option<Direction>],
    final_short_tr: &'a mut [Option<Direction>],
    reds: Vec<(&'a mut [Option<Direction>], BatchRedSlice<'a>)>,
    counts: Vec<BandRing<'a>>,
    init_near_newest: Vec<FrameNumber>,
}

pub(super) enum StreamEvent {
    Frame {
        job: (Arc<Frame>, Option<Timestamp>),
        ran_window_in_batch: bool,
    },
    ReplayCapture(u64, Arc<Frame>),
}

type StreamQueue = VecDeque<(Arc<Frame>, Option<Timestamp>)>;

impl Analyzer {
    /// Streams consecutive frames from `refill`, continuously pipelining All-6 `Phase 1b(N)`
    /// concurrently with `Phase 1(N+1)` across all worker cores, while preserving the exact
    /// Ofcom-only batch path and single-frame fallback path.
    #[expect(
        clippy::too_many_lines,
        reason = "stream loop pipelines All-6 Phase 1b with next-batch Phase 1, Ofcom batches, and single-frame fallback"
    )]
    pub(super) fn offer_stream(
        &mut self,
        mut window: Option<&mut super::parallel::ReplayWindow>,
        refill: &mut dyn FnMut(&mut StreamQueue, usize, usize),
        on_event: &mut dyn FnMut(
            StreamEvent,
            &mut Self,
            Option<&mut super::parallel::ReplayWindow>,
        ),
    ) -> Result<(), AnalysisError> {
        type PendingAll6 = (
            super::batch_all6::All6P1Raw,
            Vec<(Arc<Frame>, Option<Timestamp>)>,
        );
        let mut queue: VecDeque<(Arc<Frame>, Option<Timestamp>)> =
            VecDeque::with_capacity(super::batch_all6::ALL6_MAX_BATCH_FRAMES * 2);
        let mut pending: Option<PendingAll6> = None;
        let is_all6 = self.photometries.len() >= 2;
        let max_step = if is_all6 {
            super::batch_all6::ALL6_MAX_BATCH_FRAMES
        } else {
            MAX_BATCH_FRAMES
        };
        let max_step = self
            .most_batch_frames
            .map_or(max_step, |most| most.clamp(1, max_step));
        let min_batch_frames: u64 = if is_all6 { 1 } else { 3 };

        let res: Result<(), AnalysisError> = (|| {
            loop {
                if let Some((raw, cur_frames)) = pending.take() {
                    let mut prep = self.prepare_all6_p1b(raw);
                    let next_overlap = if prep.can_overlap_next {
                        if queue.len() < max_step {
                            let min_launch = 4.min(max_step);
                            refill(&mut queue, min_launch, max_step);
                        }
                        let slice = queue.make_contiguous();
                        let take_max = slice.len().min(max_step);
                        if take_max >= 1 {
                            self.plan_all6_batch_at(
                                &slice[..take_max],
                                &prep.clock_after,
                                prep.frames_after,
                                prep.offered_end_after,
                            )
                        } else {
                            None
                        }
                    } else {
                        None
                    };

                    if let Some(next_plan) = next_overlap {
                        let next_len = next_plan.frames.len();
                        let next_frames: Vec<_> = queue.drain(..next_len).collect();
                        let (p1b_out, next_raw, win_caps) = self.run_all6_p1b_and_next_p1(
                            &mut prep,
                            Some((&next_frames, next_plan)),
                            window.as_deref(),
                        );
                        for (frame_idx, pic) in win_caps {
                            on_event(
                                StreamEvent::ReplayCapture(frame_idx, pic),
                                self,
                                window.as_deref_mut(),
                            );
                        }
                        let mut cur_iter = cur_frames.into_iter();
                        self.commit_all6_p2(prep, p1b_out, 0, &mut |_, analyzer| {
                            let job = cur_iter.next().expect("frame per batch slot");
                            on_event(
                                StreamEvent::Frame {
                                    job,
                                    ran_window_in_batch: true,
                                },
                                analyzer,
                                window.as_deref_mut(),
                            );
                        });
                        self.step_async_window(window.as_deref());
                        for (frame_idx, pic) in self.take_replay_captures() {
                            on_event(
                                StreamEvent::ReplayCapture(frame_idx, pic),
                                self,
                                window.as_deref_mut(),
                            );
                        }
                        if !self.pattern_bounds_resolved() {
                            break;
                        }
                        pending = Some((next_raw.expect("overlap ran next p1"), next_frames));
                    } else {
                        let (p1b_out, _, win_caps) =
                            self.run_all6_p1b_and_next_p1(&mut prep, None, window.as_deref());
                        for (frame_idx, pic) in win_caps {
                            on_event(
                                StreamEvent::ReplayCapture(frame_idx, pic),
                                self,
                                window.as_deref_mut(),
                            );
                        }
                        let mut cur_iter = cur_frames.into_iter();
                        self.commit_all6_p2(prep, p1b_out, 0, &mut |_, analyzer| {
                            let job = cur_iter.next().expect("frame per batch slot");
                            on_event(
                                StreamEvent::Frame {
                                    job,
                                    ran_window_in_batch: true,
                                },
                                analyzer,
                                window.as_deref_mut(),
                            );
                        });
                        self.step_async_window(window.as_deref());
                        for (frame_idx, pic) in self.take_replay_captures() {
                            on_event(
                                StreamEvent::ReplayCapture(frame_idx, pic),
                                self,
                                window.as_deref_mut(),
                            );
                        }
                        if !self.pattern_bounds_resolved() {
                            break;
                        }
                    }
                    continue;
                }

                let target = if self.frames >= min_batch_frames {
                    max_step
                } else {
                    1
                };
                if queue.len() < target {
                    refill(&mut queue, target, target);
                }
                if queue.is_empty() {
                    break;
                }
                let slice = queue.make_contiguous();
                let take_max = slice.len().min(max_step);
                if let Some(plan) = self.plan_band_batch(&slice[..take_max]) {
                    if self.has_async_window_in_flight() {
                        self.join_async_window();
                        for (frame_idx, pic) in self.take_replay_captures() {
                            on_event(
                                StreamEvent::ReplayCapture(frame_idx, pic),
                                self,
                                window.as_deref_mut(),
                            );
                        }
                    }
                    self.unshare_counts_for(&plan);
                    let count = plan.frames.len();
                    let cur_frames: Vec<_> = queue.drain(..count).collect();
                    self.run_band_batch(&cur_frames, plan, 0, &mut |idx, analyzer| {
                        let (ref frame, next) = cur_frames[idx];
                        on_event(
                            StreamEvent::Frame {
                                job: (Arc::clone(frame), next),
                                ran_window_in_batch: false,
                            },
                            analyzer,
                            window.as_deref_mut(),
                        );
                    });
                    if !self.pattern_bounds_resolved() {
                        break;
                    }
                } else if let Some(plan) = self.plan_all6_batch(&slice[..take_max]) {
                    let count = plan.frames.len();
                    let cur_frames: Vec<_> = queue.drain(..count).collect();
                    let raw = self.run_all6_p1(&cur_frames, plan);
                    pending = Some((raw, cur_frames));
                } else {
                    if self.has_async_window_in_flight() {
                        self.join_async_window();
                        for (frame_idx, pic) in self.take_replay_captures() {
                            on_event(
                                StreamEvent::ReplayCapture(frame_idx, pic),
                                self,
                                window.as_deref_mut(),
                            );
                        }
                    }
                    let (frame, next) = queue.pop_front().expect("queue non-empty");
                    if self.offer(&frame, next)? == Offered::Ended {
                        break;
                    }
                    on_event(
                        StreamEvent::Frame {
                            job: (frame, next),
                            ran_window_in_batch: false,
                        },
                        self,
                        window.as_deref_mut(),
                    );
                    if !self.pattern_bounds_resolved() {
                        break;
                    }
                }
            }
            Ok(())
        })();
        self.join_async_window();
        for (frame_idx, pic) in self.take_replay_captures() {
            on_event(
                StreamEvent::ReplayCapture(frame_idx, pic),
                self,
                window.as_deref_mut(),
            );
        }
        res
    }

    /// Offers a batch of consecutive frames, using band-persistent multi-frame execution
    /// whenever every stage satisfies the exactness preconditions and falling back to
    /// [`Self::offer`] otherwise. `on_frame` runs after each frame is committed in order.
    #[allow(dead_code)]
    pub(super) fn offer_batch(
        &mut self,
        batch: &[(Arc<Frame>, Option<Timestamp>)],
        on_frame: &mut dyn FnMut(usize, &mut Self),
    ) -> Result<(), AnalysisError> {
        let mut cursor = 0_usize;
        let max_step = if self.photometries.len() >= 2 {
            super::batch_all6::ALL6_MAX_BATCH_FRAMES
        } else {
            MAX_BATCH_FRAMES
        };
        while cursor < batch.len() {
            let slice = &batch[cursor..batch.len().min(cursor + max_step)];
            if let Some(plan) = self.plan_band_batch(slice) {
                self.unshare_counts_for(&plan);
                let count = plan.frames.len();
                self.run_band_batch(&slice[..count], plan, cursor, on_frame);
                cursor += count;
                if !self.pattern_bounds_resolved() {
                    break;
                }
            } else if let Some(plan) = self.plan_all6_batch(slice) {
                let count = plan.frames.len();
                self.run_all6_batch(&slice[..count], plan, cursor, on_frame);
                cursor += count;
                if !self.pattern_bounds_resolved() {
                    break;
                }
            } else {
                let (ref frame, next) = batch[cursor];
                if self.offer(frame, next)? == Offered::Ended {
                    break;
                }
                on_frame(cursor, self);
                cursor += 1;
                if !self.pattern_bounds_resolved() {
                    break;
                }
            }
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_lines,
        reason = "verifies all exactness preconditions and derives the safe batch length"
    )]
    fn plan_band_batch(&self, batch: &[(Arc<Frame>, Option<Timestamp>)]) -> Option<BatchPlan> {
        if batch.len() < 2
            || self.limits.is_some()
            || self.before_sdr_numbers.is_some()
            || self.pass != MeasurementPass::FlashAndBounds
            || self.patterns.len() != 1
            || self.async_pattern.is_none()
            || self.unresolved
            || self.frames < 3
            || !self.ever_non_grey
            || !self.supports_fused_pass(&batch[0].0)
        {
            return None;
        }
        if self.photometries.len() != 1 {
            return None;
        }
        let photo = &self.photometries[0];
        if !photo.cutoffs.is_empty() || photo.saturated_red_in_bt709.is_some() {
            return None;
        }
        let pat = &self.patterns[0];
        if pat.detector.is_none() || pat.stand_in.is_some() || pat.peer.is_some() {
            return None;
        }
        if self.detections.len() != 2 {
            return None;
        }
        let ofcom_crit = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let (long_det, short_det) = if self.detections[0].luminance_transition
            == LuminanceTransition::AdjacentExtrema
            && self.detections[1].luminance_transition == LuminanceTransition::WithinLookback
        {
            (0, 1)
        } else if self.detections[1].luminance_transition == LuminanceTransition::AdjacentExtrema
            && self.detections[0].luminance_transition == LuminanceTransition::WithinLookback
        {
            (1, 0)
        } else {
            return None;
        };
        for det in &self.detections {
            if det.photometry != 0
                || det.critical_difference != ofcom_crit
                || det.measures_origins
                || det.stand_in.is_some()
            {
                return None;
            }
        }
        if self.detections[long_det].extrema.is_empty() {
            return None;
        }
        let deferred_red = self.lazy_red_share.as_ref().map(|l| l.red_detection);
        for (ri, red) in self.red_detections.iter().enumerate() {
            if red.photometry != 0 || red.test != RedTest::Own {
                return None;
            }
            if deferred_red == Some(ri) {
                continue;
            }
            match &red.gradual {
                None
                | Some(GradualRed::RedShare {
                    states: red::ShareStates::EightOwn { .. },
                    ..
                }) => {}
                Some(GradualRed::SingleChannel(legs)) => {
                    if legs.is_empty() || red.single_channel_active.is_empty() {
                        return None;
                    }
                }
                Some(GradualRed::RedShare { .. }) => return None,
            }
        }
        let mut near_place: Option<usize> = None;
        for rule in &self.rules {
            if rule.window.is_some()
                || rule.tier.is_some()
                || rule.small_bursts.is_some()
                || rule.scene.is_some()
            {
                return None;
            }
            for ext in rule.extended.iter().flatten() {
                let place = runs_over(ext.near_limit()) - 1;
                if let Some(prev) = near_place
                    && prev != place
                {
                    return None;
                }
                near_place = Some(place);
            }
        }
        // The stages whose rings the warning for extended flashing reads: every stage of
        // luminance transitions, and those of red transitions a warning reads.
        let mut near_counts = Vec::new();
        for (ci, stage) in self.countings.iter().enumerate() {
            if stage.stand_in.is_some()
                || !stage.is_admit_all()
                || stage.merge_interval.is_some()
                || stage.needs_any_nonzero_bounds
                || !stage.counter.is_packed_batch_ready()
            {
                return None;
            }
            if matches!(stage.detection, Detection::Luminance(_)) || self.extended_reads(ci) {
                near_counts.push(ci);
            }
        }
        let CodeValueHistory::Eight(code_hist) = &self.code_values else {
            return None;
        };
        let prev_num = u32::try_from(self.frames).ok()?;
        if prev_num < 2 {
            return None;
        }
        let has_pre_older = code_hist.frame_slice(prev_num - 1).is_some()
            && photo.luminance.frame_slice(prev_num - 1).is_some()
            && photo.saturated_red.frame_slice(prev_num - 1).is_some();
        code_hist.frame_slice(prev_num)?;
        photo.luminance.frame_slice(prev_num)?;
        photo.saturated_red.frame_slice(prev_num)?;

        // Derive the exact upper bound `k_safe` on how many frames can execute before any
        // intermediate frame could possibly exceed the failure area limit. A flash that can only
        // draw the warning of one large in the view does not end the batch.
        let mut k_safe = batch.len();
        for stage in &self.countings {
            let fail_place = usize::try_from(stage.transition_limit).ok()?;
            k_safe = k_safe.min(fail_place + 1);
            for step in 1..k_safe {
                let prior_place = fail_place - step;
                let active = stage.counter.hist_total_at(prior_place)?;
                if stage.breaks_an_area_limit(active) {
                    k_safe = step;
                    break;
                }
            }
        }
        if k_safe < 2 {
            return None;
        }

        // Simulate the clock across `0..k_safe` to validate timestamps, continuity, and lookbacks.
        let longest_window = self
            .countings
            .iter()
            .map(|stage| stage.counter.longest_window_of_a_batch())
            .min()?;
        let mut sim_clock = self.clock.clone();
        let mut expected_ts = self.offered_end;
        let mut frame_plans: Vec<BatchFramePlan> = Vec::with_capacity(k_safe);
        let mut nine_frames_pace = true;
        let base_pos = self.gate.skipped + self.frames;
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
                ) => {
                    return None;
                }
            };
            let window_from = sim_clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
            // The bit slices hold the window of the first frame and the frames after it.
            if frame_plans
                .first()
                .is_some_and(|first| (number - first.window_from) as usize >= LONGEST_SLICED_WINDOW)
            {
                break;
            }
            let hist_span = (number.checked_sub(window_from)? as usize) + 1;
            if !(1..=longest_window).contains(&hist_span) {
                return None;
            }
            for stage in &self.countings {
                if let Some(ef) = stage.counter.leading_edge_frames()
                    && window_from > number.saturating_sub(ef).saturating_add(1)
                {
                    return None;
                }
            }
            nine_frames_pace &= self.nine_frames_pace(&sim_clock, window_from);
            let lum_from = oldest_frame_compared(&sim_clock, self.detections[short_det].lookback);
            let lum_delta = number.checked_sub(lum_from)?;
            if !(1..=2).contains(&lum_delta) {
                return None;
            }
            let mut keep_from = lum_from;
            let mut red_froms = Vec::with_capacity(self.red_detections.len());
            for red in &self.red_detections {
                let rfrom = oldest_frame_compared(&sim_clock, red.lookback);
                let rdelta = number.checked_sub(rfrom)?;
                if !(1..=2).contains(&rdelta) {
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
            frame_plans.push(BatchFramePlan {
                number,
                position: base_pos + idx as u64,
                timestamp: ts,
                next: *next,
                window_from,
                hist_span,
                keep_from,
                lum_from,
                red_froms,
            });
        }

        k_safe = frame_plans.len();
        let in_bit_slices = self
            .countings
            .iter()
            .any(|stage| stage.counter.is_bitsliced())
            || frame_plans
                .iter()
                .any(|frame| frame.hist_span > LONGEST_PACKED_WINDOW);
        // The last frame of a batch in packed runs may fail. A failure reads the runs of single
        // pixels, which bit slices don't give, so a frame that can fail is then analysed alone.
        if in_bit_slices {
            k_safe = self.frames_before_a_failure(k_safe, |_| true)?;
        } else if !nine_frames_pace {
            k_safe = self.frames_before_a_paced_failure(k_safe)?;
        }
        frame_plans.truncate(k_safe);
        if k_safe < 2 {
            return None;
        }
        // Only the loop on compact bits records into bit slices. Where the frame with a long window
        // was cut off above, this still refuses the batch, which costs speed alone.
        if in_bit_slices
            && (!self.batch_takes_compact_bits()
                || self
                    .countings
                    .iter()
                    .any(|stage| stage.twin_parent.is_some()))
        {
            return None;
        }

        let first_window_from = frame_plans[0].window_from;
        for cohort in &self.red_cohorts {
            if cohort.settings.admission != CohortAdmission::EveryPixel
                || cohort.settings.merge_interval.is_some()
                || !cohort.is_inactive_at(first_window_from)
            {
                return None;
            }
        }

        let mut red_needs_count = vec![false; self.red_detections.len()];
        for cohort in &self.red_cohorts {
            red_needs_count[cohort.settings.detection] = true;
        }

        let mut need_near_area = vec![[false; MAX_BATCH_FRAMES]; self.countings.len()];
        if let Some(np) = near_place {
            for &ci in &near_counts {
                let stage = &self.countings[ci];
                for (f, need) in need_near_area[ci]
                    .iter_mut()
                    .enumerate()
                    .take(k_safe.saturating_sub(1))
                {
                    let step = f + 1;
                    let may_exceed = if step <= np {
                        let active = stage.counter.hist_total_at(np - step).unwrap_or(u64::MAX);
                        self.near_area_may_matter(ci, active)
                    } else {
                        true
                    };
                    *need = may_exceed;
                }
            }
        }

        // A pixel starts at most one run in a frame.
        let mut need_view_area = vec![[false; MAX_BATCH_FRAMES]; self.countings.len()];
        for (stage, needs) in self.countings.iter().zip(&mut need_view_area) {
            let fail_place = usize::try_from(stage.transition_limit).ok()?;
            for (f, need) in needs.iter_mut().enumerate().take(k_safe - 1) {
                *need = stage.is_large_in_view(stage.counter.hist_total_at(fail_place - (f + 1))?);
            }
        }

        Some(BatchPlan {
            frames: frame_plans,
            long_det,
            short_det,
            near_place,
            near_counts,
            need_near_area,
            need_view_area,
            red_needs_count,
            in_bit_slices,
        })
    }

    /// Gives each count runs of its own before the batch of `plan`. That also unpacks bit slices, so
    /// a batch in bit slices, which has no shared runs, keeps them.
    fn unshare_counts_for(&mut self, plan: &BatchPlan) {
        if !plan.in_bit_slices {
            self.materialize_all_twins();
        }
    }

    /// Whether a batch goes through the loop that keeps the transitions in compact bits.
    pub(super) fn batch_takes_compact_bits(&self) -> bool {
        let table: &[u32; 256] = self.photometries[0]
            .photometer
            .table()
            .try_into()
            .expect("8-bit fast own photometry");
        let classes = red::light_classes_8(table).expect("8-bit table has classes");
        let deferred_red = self.lazy_red_share.as_ref().map(|l| l.red_detection);
        self.frame.width.is_multiple_of(64)
            && BAND_ROWS == 16
            && table.iter().all(|&light| light < (255_u32 << 16))
            && matches!(red::class_clamp_8(&classes), Some((_, 255)))
            && self.red_detections.iter().enumerate().all(|(ri, r)| {
                deferred_red == Some(ri)
                    || matches!(r.gradual, Some(GradualRed::SingleChannel(_)))
                    || (r.gradual.is_none()
                        && r.distance.numerator == 1
                        && r.distance.denominator == 5
                        && r.distance.comparison == crate::rule_set::Comparison::MoreThan)
            })
            && self
                .countings
                .iter()
                .all(|stage| stage.counter.is_packed_direct_only())
    }

    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "band-persistent multi-frame parallel kernel followed by ordered per-frame commits"
    )]
    fn run_band_batch(
        &mut self,
        batch: &[(Arc<Frame>, Option<Timestamp>)],
        plan: BatchPlan,
        batch_offset: usize,
        on_frame: &mut dyn FnMut(usize, &mut Self),
    ) {
        enum BatchRedIter<'a> {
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
            },
            Deferred,
        }
        type CodeTriple<'a> = (&'a mut [[u8; 3]], &'a [[u8; 3]], &'a [[u8; 3]]);
        #[cfg(test)]
        {
            self.max_committed_band_batch = self.max_committed_band_batch.max(batch.len());
            self.frames_in_batches += plan.frames.len();
        }

        let k = plan.frames.len();
        let width = self.frame.width;
        let height = self.frame.height;
        let pixels = width * height;
        let block_cols = width.div_ceil(BAND_ROWS);
        let num_bands = height.div_ceil(BAND_ROWS);
        let band_pixels = width * BAND_ROWS;
        let prev_num = u32::try_from(self.frames).expect("frame count fits u32");
        let last_plan = &plan.frames[k - 1];
        let tail_keep_count = ((last_plan.number - last_plan.keep_from) as usize + 1).min(k);
        let tail_start = k - tail_keep_count;

        // Allocate/recycle output planes for the `k` frames and tail history slots.
        let mut lum_outs: Vec<Vec<u32>> = (0..k)
            .map(|_| self.photometries[0].luminance.take_buffer())
            .collect();
        let mut block_outs: Vec<Vec<(u32, u32)>> = (0..k)
            .map(|_| vec![(u32::MAX, 0_u32); num_bands * block_cols])
            .collect();
        let mut code_tail_outs: Vec<Vec<[u8; 3]>> = {
            let CodeValueHistory::Eight(code_hist) = &mut self.code_values else {
                unreachable!()
            };
            (0..tail_keep_count)
                .map(|_| code_hist.take_buffer())
                .collect()
        };
        let mut red_tail_outs: Vec<Vec<bool>> = (0..tail_keep_count)
            .map(|_| self.photometries[0].saturated_red.take_buffer())
            .collect();

        // Ensure lazily-allocated counters (e.g. red sampled on clips without red yet)
        // have backing slices before borrowing per-band handles.
        if plan.in_bit_slices {
            for stage in &mut self.countings {
                stage.enable_or_convert_bitsliced(&self.bands, plan.frames[0].window_from);
            }
        }
        for c in &mut self.countings {
            c.counter.ensure_allocated(&self.bands);
        }

        // Snapshot zero-copy shared handles for the pre-batch history frames.
        let (pre_older_code, pre_prev_code) = {
            let CodeValueHistory::Eight(code_hist) = &self.code_values else {
                unreachable!()
            };
            let prev = code_hist.frame_arc(prev_num).expect("checked in plan");
            let older = code_hist
                .frame_arc(prev_num - 1)
                .unwrap_or_else(|| Arc::clone(&prev));
            (older, prev)
        };
        let pre_prev_lum = self.photometries[0]
            .luminance
            .frame_arc(prev_num)
            .expect("checked in plan");
        let pre_older_lum = self.photometries[0]
            .luminance
            .frame_arc(prev_num - 1)
            .unwrap_or_else(|| Arc::clone(&pre_prev_lum));
        let pre_prev_red = self.photometries[0]
            .saturated_red
            .frame_arc(prev_num)
            .expect("checked in plan");
        let pre_older_red = self.photometries[0]
            .saturated_red
            .frame_arc(prev_num - 1)
            .unwrap_or_else(|| Arc::clone(&pre_prev_red));

        // Pre-batch per-band red summary flags for `red::detect` lookback skip.
        let mut pre_older_band_red = vec![true; num_bands];
        let mut pre_prev_band_red = vec![true; num_bands];
        for s in &self.photometries[0].summaries {
            if s.number == prev_num - 1 && s.band_any_red_own.len() == num_bands {
                pre_older_band_red.clone_from(&s.band_any_red_own);
            }
            if s.number == prev_num && s.band_any_red_own.len() == num_bands {
                pre_prev_band_red.clone_from(&s.band_any_red_own);
            }
        }

        let prev_long_band_any = self.detections[plan.long_det].band_any.clone();
        let prev_short_band_any = self.detections[plan.short_det].band_any.clone();
        let prev_red_band_any: Vec<Vec<bool>> = self
            .red_detections
            .iter()
            .map(|r| r.band_any.clone())
            .collect();

        // Ensure final transition planes are sized.
        for det in &mut self.detections {
            det.transitions.resize(pixels, None);
        }
        for red in &mut self.red_detections {
            red.transitions.resize(pixels, None);
        }

        // Prepare metadata and per-band mutable handles.
        let (classes_8, sc_clamp_low, sc_lut, red_175x_prefilter) = {
            let photometer = &self.photometries[0].photometer;
            let t256: &[u32; 256] = photometer
                .table()
                .try_into()
                .expect("8-bit fast own photometry");
            let classes = red::light_classes_8(t256).expect("8-bit table has classes");
            let clamp = match red::class_clamp_8(&classes) {
                Some((lo, 255)) => Some(lo),
                _ => None,
            };
            let lut = red::SingleChannelLut::new(t256);
            let prefilter = photometer.can_use_red_175x_prefilter();
            (classes, clamp, lut, prefilter)
        };
        let deferred_red = self.lazy_red_share.as_ref().map(|l| l.red_detection);
        let deferred_red_photo = self.lazy_red_share.as_ref().map(|l| l.photometry);
        let use_soa_bits = self.batch_takes_compact_bits();
        let has_sampled_red = self
            .red_detections
            .iter()
            .enumerate()
            .any(|(ri, r)| deferred_red != Some(ri) && r.gradual.is_none());
        #[cfg(test)]
        {
            self.used_soa_bits_band_batch |= use_soa_bits;
        }

        let mut lum_q_outs: Vec<Vec<i16>> = if use_soa_bits {
            (0..k)
                .map(|_| self.photometries[0].take_lum_q_buffer())
                .collect()
        } else {
            Vec::new()
        };
        let prev_frame_0: Option<Arc<Frame>> = self
            .last_batch_frame
            .as_ref()
            .filter(|(num, _)| *num == prev_num)
            .map(|(_, f)| Arc::clone(f));

        let photometer = &self.photometries[0].photometer;
        let table_256: &[u32; 256] = photometer
            .table()
            .try_into()
            .expect("8-bit fast own photometry");
        let red_distances: Vec<_> = self.red_detections.iter().map(|r| r.distance).collect();
        let red_is_gradual: Vec<bool> = self
            .red_detections
            .iter()
            .map(|r| r.gradual.is_some())
            .collect();
        let count_detections: Vec<Detection> = self.countings.iter().map(|c| c.detection).collect();
        let num_reds = self.red_detections.len();
        let num_counts = self.countings.len();

        let fail_places: Vec<usize> = self
            .countings
            .iter()
            .map(|stage| runs_over(stage.transition_limit) - 1)
            .collect();
        let near_place = plan.near_place;
        let near_count_flags: Vec<bool> = (0..num_counts)
            .map(|ci| plan.near_counts.contains(&ci))
            .collect();
        let init_near_table: Vec<Vec<FrameNumber>> = (0..num_bands)
            .map(|b| {
                (0..num_counts)
                    .map(|ci| {
                        if let Some(np) = near_place
                            && near_count_flags[ci]
                        {
                            self.countings[ci].counter.band_newest_at(b, np)
                        } else {
                            0
                        }
                    })
                    .collect()
            })
            .collect();

        let mut lum_iters: Vec<_> = lum_outs
            .iter_mut()
            .map(|buf| self.bands.of_mut(buf))
            .collect();
        let mut lum_q_iters: Vec<_> = lum_q_outs
            .iter_mut()
            .map(|buf| self.bands.of_mut(buf))
            .collect();
        let mut block_iters: Vec<_> = block_outs
            .iter_mut()
            .map(|buf| buf.chunks_mut(block_cols))
            .collect();
        let mut code_tail_iters: Vec<_> = code_tail_outs
            .iter_mut()
            .map(|buf| self.bands.of_mut(buf))
            .collect();
        let mut red_tail_iters: Vec<_> = red_tail_outs
            .iter_mut()
            .map(|buf| self.bands.of_mut(buf))
            .collect();

        for detection in &mut self.detections {
            detection.reads_its_own_transitions();
        }
        let links_moving: [bool; 2] = core::array::from_fn(|di| {
            self.rules.iter().any(|rule| {
                rule.moving_counts[0].is_some()
                    && detection_for(&self.detections, rule.detection) == di
            })
        });
        let links_moving_red: Vec<bool> = (0..num_reds)
            .map(|ri| links_moving_red(&self.rules, ri))
            .collect();
        let [long_stage, short_stage] = self
            .detections
            .get_disjoint_mut([plan.long_det, plan.short_det])
            .expect("distinct long and short detectors");
        let mut extrema_iter = if use_soa_bits {
            long_stage.extrema.bands_mut_q(&self.bands)
        } else {
            long_stage.extrema.bands_mut(&self.bands)
        };
        let mut final_long_tr_iter = self.bands.of_mut(&mut long_stage.transitions);
        let mut final_short_tr_iter = self.bands.of_mut(&mut short_stage.transitions);

        let mut red_tr_iters = Vec::with_capacity(num_reds);
        let mut red_state_iters = Vec::with_capacity(num_reds);
        for (ri, r) in self.red_detections.iter_mut().enumerate() {
            red_tr_iters.push(self.bands.of_mut(&mut r.transitions));
            let iter = if deferred_red == Some(ri) {
                BatchRedIter::Deferred
            } else {
                match &mut r.gradual {
                    None => BatchRedIter::Sampled,
                    Some(GradualRed::SingleChannel(legs)) => BatchRedIter::SingleChannel {
                        legs: self.bands.of_mut(legs),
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
                            ..
                        } => {
                            block_max_ratio.fill(red::SHARE_BMR_UNINIT);
                            unbroken.resize_with(num_bands, red::Unbroken::default);
                            BatchRedIter::RedShare8 {
                                hot: self.bands.of_mut(hot),
                                origins: self.bands.of_mut(origins),
                                cold: self.bands.of_mut(cold),
                                min_ratio: self.bands.of_mut(min_ratio),
                                unbroken: unbroken.iter_mut(),
                            }
                        }
                        _ => unreachable!(),
                    },
                }
            };
            red_state_iters.push(iter);
        }

        let map_stages: Vec<_> = (0..num_counts)
            .filter_map(|ci| Some((ci, self.countings[ci].tally.as_ref()?.places())))
            .collect();
        let mut count_iters: Vec<std::vec::IntoIter<BandRing<'_>>> = Vec::new();
        for stage in &mut self.countings {
            count_iters.push(stage.counter.band_rings_raw(&self.bands).into_iter());
        }

        let mut jobs = Vec::with_capacity(num_bands);
        for (band, init_near_newest) in init_near_table.into_iter().enumerate() {
            let extrema = extrema_iter.next().expect("band exists");
            let len = extrema.len();
            let lum_slices: Vec<_> = lum_iters
                .iter_mut()
                .map(|it| it.next().expect("band exists"))
                .collect();
            let lum_q_slices: Vec<_> = lum_q_iters
                .iter_mut()
                .map(|it| it.next().expect("band exists"))
                .collect();
            let block_slices: Vec<_> = block_iters
                .iter_mut()
                .map(|it| it.next().expect("band exists"))
                .collect();
            let code_tail_slices: Vec<_> = code_tail_iters
                .iter_mut()
                .map(|it| it.next().expect("band exists"))
                .collect();
            let red_tail_slices: Vec<_> = red_tail_iters
                .iter_mut()
                .map(|it| it.next().expect("band exists"))
                .collect();
            let final_long_tr = final_long_tr_iter.next().expect("band exists");
            let final_short_tr = final_short_tr_iter.next().expect("band exists");
            let mut reds = Vec::with_capacity(num_reds);
            for (tr_it, st_it) in red_tr_iters.iter_mut().zip(&mut red_state_iters) {
                let tr = tr_it.next().expect("band exists");
                let st = match st_it {
                    BatchRedIter::Sampled => BatchRedSlice::Sampled,
                    BatchRedIter::SingleChannel { legs, active } => BatchRedSlice::SingleChannel {
                        legs: legs.next().expect("band exists"),
                        active: active.next().expect("band exists"),
                    },
                    BatchRedIter::RedShare8 {
                        hot,
                        origins,
                        cold,
                        min_ratio,
                        unbroken,
                    } => BatchRedSlice::RedShare8 {
                        unbroken: unbroken.next().expect("band exists"),
                        hot: hot.next().expect("band exists"),
                        origins: origins.next().expect("band exists"),
                        cold: cold.next().expect("band exists"),
                        min_ratio: min_ratio.next().expect("band exists"),
                    },
                    BatchRedIter::Deferred => BatchRedSlice::Deferred,
                };
                reds.push((tr, st));
            }
            let counts: Vec<_> = count_iters
                .iter_mut()
                .map(|it| it.next().expect("band exists"))
                .collect();
            jobs.push(BatchBandJob {
                band,
                len,
                lum_outs: lum_slices,
                lum_q_outs: lum_q_slices,
                block_outs: block_slices,
                code_tail_outs: code_tail_slices,
                red_tail_outs: red_tail_slices,
                extrema,
                final_long_tr,
                final_short_tr,
                reds,
                counts,
                init_near_newest,
            });
        }

        let plan_frames = &plan.frames;
        let pre_older_code_ref: &[[u8; 3]] = &pre_older_code;
        let pre_prev_code_ref: &[[u8; 3]] = &pre_prev_code;
        let pre_older_lum_ref: &[u32] = &pre_older_lum;
        let pre_prev_lum_ref: &[u32] = &pre_prev_lum;
        let pre_older_red_ref: &[bool] = &pre_older_red;
        let pre_prev_red_ref: &[bool] = &pre_prev_red;
        let pre_older_band_red_ref: &[bool] = &pre_older_band_red;
        let pre_prev_band_red_ref: &[bool] = &pre_prev_band_red;
        let prev_long_band_any_ref: &[bool] = &prev_long_band_any;
        let prev_short_band_any_ref: &[bool] = &prev_short_band_any;
        let prev_red_band_any_ref: &[Vec<bool>] = &prev_red_band_any;
        let red_distances_ref = &red_distances;
        let samples_ref = self.samples.as_deref();
        let sample_photo_read = self.lit_areas.iter().any(|area| area.photometry == 0);
        let sc_lut_ref = &sc_lut;
        let frame_end = BandFrameEnd {
            width,
            height,
            plan: &plan,
            map_stages: &map_stages,
            count_detections: &count_detections,
            near_count_flags: &near_count_flags,
            fail_places: &fail_places,
            red_is_gradual: &red_is_gradual,
            links_moving,
            links_moving_red: &links_moving_red,
        };
        let prev_frame_0_ref = prev_frame_0.as_deref();

        let band_results = self.bands.run_scratch_fine(
            jobs,
            BatchWorkerScratch::default,
            |scratch, mut job| {
                let band = job.band;
                let band_samples = samples_ref.map_or(&[][..], |s| s.band_samples(band));
                let first = band * band_pixels;
                let first_row = band * BAND_ROWS;
                let len = job.len;
                for ring in &mut job.counts {
                    ring.begin_batch_frames(
                        plan_frames[0].number,
                        last_plan.number,
                        plan_frames[0].window_from,
                    );
                }
                let rows = len / width;
                let band_blocks = len.div_ceil(64);
                let sub_rows = if width.is_multiple_of(64) && BAND_ROWS == 16 {
                    4
                } else {
                    rows
                };

                if use_soa_bits {
                    const LUM_CUTOFF_160: u32 = 160 * LUMINANCE_UNITS_PER_CD_M2;
                    let clamp_low = sc_clamp_low.expect("use_soa_bits implies sc_clamp_low");
                    for slot in 0..3 {
                        scratch.soa_r[slot].resize(len, 0);
                        scratch.soa_g[slot].resize(len, 0);
                        scratch.soa_b[slot].resize(len, 0);
                        scratch.red_bits_ring[slot].resize(band_blocks, 0);
                    }
                    scratch.changed_masks.resize(band_blocks, 0);
                    scratch.light_changed_masks.resize(band_blocks, 0);
                    scratch.sc_single_masks.resize(band_blocks, 0);
                    scratch.sc_multi_masks.resize(band_blocks, 0);
                    scratch.sc_toward_masks.resize(band_blocks, 0);
                    scratch.tr_rise_long.resize(band_blocks, 0);
                    scratch.tr_fall_long.resize(band_blocks, 0);
                    scratch.tr_rise_short.resize(band_blocks, 0);
                    scratch.tr_fall_short.resize(band_blocks, 0);
                    if scratch.red_rise.len() < num_reds {
                        scratch.red_rise.resize_with(num_reds, Vec::new);
                        scratch.red_fall.resize_with(num_reds, Vec::new);
                    }
                    for ri in 0..num_reds {
                        scratch.red_rise[ri].resize(band_blocks, 0);
                        scratch.red_fall[ri].resize(band_blocks, 0);
                    }
                    // Hydrate pre-batch `prev` into slot 1 (and `older` into slot 0 when needed).
                    {
                        let pre_c = &pre_prev_code_ref[first..][..len];
                        let pr = &mut scratch.soa_r[1][..len];
                        let pg = &mut scratch.soa_g[1][..len];
                        let pb = &mut scratch.soa_b[1][..len];
                        for (i, &[r, g, b]) in pre_c.iter().enumerate() {
                            pr[i] = r;
                            pg[i] = g;
                            pb[i] = b;
                        }
                        if pre_prev_band_red_ref[band] {
                            pack_bools_into_bits(
                                &pre_prev_red_ref[first..][..len],
                                &mut scratch.red_bits_ring[1][..band_blocks],
                            );
                        } else {
                            scratch.red_bits_ring[1][..band_blocks].fill(0);
                        }
                    }
                    if has_sampled_red {
                        let pre_o = &pre_older_code_ref[first..][..len];
                        let or = &mut scratch.soa_r[0][..len];
                        let og = &mut scratch.soa_g[0][..len];
                        let ob = &mut scratch.soa_b[0][..len];
                        for (i, &[r, g, b]) in pre_o.iter().enumerate() {
                            or[i] = r;
                            og[i] = g;
                            ob[i] = b;
                        }
                        if pre_older_band_red_ref[band] {
                            pack_bools_into_bits(
                                &pre_older_red_ref[first..][..len],
                                &mut scratch.red_bits_ring[0][..band_blocks],
                            );
                        } else {
                            scratch.red_bits_ring[0][..band_blocks].fill(0);
                        }
                    }

                    let mut red_any_ring = [
                        pre_older_band_red_ref[band],
                        pre_prev_band_red_ref[band],
                        false,
                    ];
                    let band_px_w0 = first >> 6;
                    let band_px_w_len = if len == 0 {
                        0
                    } else {
                        ((first + len - 1) >> 6) - band_px_w0 + 1
                    };
                    let mut near_newest = job.init_near_newest;
                    let mut frame_outs = Vec::with_capacity(k);
                    let wpr = width / 64;

                    for f in 0..k {
                        let fp = &plan_frames[f];
                        let number = fp.number;
                        let is_last = f + 1 == k;
                        let frame = &batch[f].0;
                        let prev_frame_opt: Option<&Frame> = if f == 0 {
                            prev_frame_0_ref
                        } else {
                            Some(&batch[f - 1].0)
                        };
                        let now_slot = (f + 2) % 3;
                        let prev_slot = (f + 1) % 3;
                        let older_slot = f % 3;
                        let prev_band_red = red_any_ring[prev_slot];
                        let (now_r_all, prev_r_all, older_r_all) =
                            split_ring_3(&mut scratch.soa_r, now_slot, prev_slot, older_slot);
                        let (now_g_all, prev_g_all, older_g_all) =
                            split_ring_3(&mut scratch.soa_g, now_slot, prev_slot, older_slot);
                        let (now_b_all, prev_b_all, older_b_all) =
                            split_ring_3(&mut scratch.soa_b, now_slot, prev_slot, older_slot);
                        let (now_red_all, prev_red_all, older_red_all) = split_ring_3(
                            &mut scratch.red_bits_ring,
                            now_slot,
                            prev_slot,
                            older_slot,
                        );

                        let (lum_now_slice, lum_prev_slice, lum_older_slice): (
                            &mut [u32],
                            &[u32],
                            &[u32],
                        ) = if f == 0 {
                            (
                                &mut *job.lum_outs[0],
                                &pre_prev_lum_ref[first..][..len],
                                &pre_older_lum_ref[first..][..len],
                            )
                        } else if f == 1 {
                            let (prev_part, now_part) = job.lum_outs.split_at_mut(1);
                            (
                                &mut *now_part[0],
                                &*prev_part[0],
                                &pre_prev_lum_ref[first..][..len],
                            )
                        } else {
                            let (earlier_part, now_part) = job.lum_outs.split_at_mut(f);
                            (
                                &mut *now_part[0],
                                &*earlier_part[f - 1],
                                &*earlier_part[f - 2],
                            )
                        };
                        let lum_older_eff = if fp.lum_from == number - 1 {
                            lum_prev_slice
                        } else {
                            lum_older_slice
                        };
                        let (prev_lum_q_opt, lum_q_now_slice): (Option<&[i16]>, &mut [i16]) =
                            if f > 0 {
                                let (before, after) = job.lum_q_outs.split_at_mut(f);
                                (Some(&*before[f - 1]), &mut *after[0])
                            } else {
                                (None, &mut *job.lum_q_outs[0])
                            };

                        let block_row = &mut *job.block_outs[f];
                        block_row.fill((u32::MAX, 0));

                        let mut band_same_code = true;
                        let mut band_any_red = false;
                        let mut band_deferred_red_pop = 0_u32;
                        let mut band_deferred_red_bits: Vec<u64> = Vec::new();
                        let mut band_same_lum = true;
                        let mut block_changed = [0_u64; 4];
                        let mut long_any = false;
                        let mut long_gradual = false;
                        let mut short_any = false;
                        let mut red_detected = vec![red::Detected::default(); num_reds];

                        let mut row_off = 0_usize;
                        while row_off < rows {
                            let strip_rows = sub_rows.min(rows - row_off);
                            let off = row_off * width;
                            let slen = strip_rows * width;
                            let blk_off = off / 64;
                            let sblocks = slen / 64;

                            let now_r = &mut now_r_all[off..off + slen];
                            let now_g = &mut now_g_all[off..off + slen];
                            let now_b = &mut now_b_all[off..off + slen];
                            let prev_r = &prev_r_all[off..off + slen];
                            let prev_g = &prev_g_all[off..off + slen];
                            let prev_b = &prev_b_all[off..off + slen];
                            let older_r = &older_r_all[off..off + slen];
                            let older_g = &older_g_all[off..off + slen];
                            let older_b = &older_b_all[off..off + slen];

                            let s_changed = &mut scratch.changed_masks[blk_off..blk_off + sblocks];
                            let s_light =
                                &mut scratch.light_changed_masks[blk_off..blk_off + sblocks];
                            let s_single = &mut scratch.sc_single_masks[blk_off..blk_off + sblocks];
                            let s_multi = &mut scratch.sc_multi_masks[blk_off..blk_off + sblocks];
                            let s_toward = &mut scratch.sc_toward_masks[blk_off..blk_off + sblocks];

                            let (any_diff, any_light_diff) = if let Some(pf) = prev_frame_opt
                                && let Some(res) =
                                    crate::conversion::rgb_soa_and_masks_band_8_ycbcr_diff(
                                        frame,
                                        pf,
                                        first_row + row_off,
                                        prev_r,
                                        prev_g,
                                        prev_b,
                                        now_r,
                                        now_g,
                                        now_b,
                                        sc_clamp_low,
                                        s_changed,
                                        s_light,
                                        s_single,
                                        s_multi,
                                        s_toward,
                                    )
                            {
                                res
                            } else {
                                crate::conversion::rgb_band_into_8_soa(
                                    frame,
                                    first_row + row_off,
                                    now_r,
                                    now_g,
                                    now_b,
                                );
                                super::batch_all6::build_changed_and_sc_masks_8_soa(
                                    prev_r,
                                    prev_g,
                                    prev_b,
                                    now_r,
                                    now_g,
                                    now_b,
                                    sc_clamp_low,
                                    s_changed,
                                    s_light,
                                    s_single,
                                    s_multi,
                                    s_toward,
                                )
                            };
                            let s_same_code = any_diff == 0;
                            let s_same_light = any_light_diff == 0;
                            band_same_code &= s_same_code;

                            if f >= tail_start {
                                let dst = &mut job.code_tail_outs[f - tail_start][off..off + slen];
                                for i in 0..slen {
                                    dst[i] = [now_r[i], now_g[i], now_b[i]];
                                }
                            }

                            let s_now_lum = &mut lum_now_slice[off..off + slen];
                            let s_prev_lum = &lum_prev_slice[off..off + slen];
                            let s_older_lum = &lum_older_eff[off..off + slen];
                            let s_now_lum_q = &mut lum_q_now_slice[off..off + slen];
                            let s_prev_lum_q = prev_lum_q_opt.map(|p| &p[off..off + slen]);
                            let s_now_red = &mut now_red_all[blk_off..blk_off + sblocks];
                            let s_prev_red = &prev_red_all[blk_off..blk_off + sblocks];
                            let s_older_red = &older_red_all[blk_off..blk_off + sblocks];

                            let (s_max_lum, s_any_red, s_same_lum) = if s_same_light {
                                s_now_lum.copy_from_slice(s_prev_lum);
                                if let Some(plq) = s_prev_lum_q {
                                    s_now_lum_q.copy_from_slice(plq);
                                } else {
                                    crate::pattern::quantize_row(s_now_lum, s_now_lum_q);
                                }
                                let s_any_r = if prev_band_red {
                                    s_now_red.copy_from_slice(s_prev_red);
                                    s_now_red.iter().any(|&w| w != 0)
                                } else {
                                    s_now_red.fill(0);
                                    false
                                };
                                let mut smax = 0_u32;
                                for lum_row in s_now_lum.chunks_exact(width) {
                                    for (slot, chunk) in
                                        block_row.iter_mut().zip(lum_row.as_chunks::<BAND_ROWS>().0)
                                    {
                                        let mut blo = slot.0;
                                        let mut bhi = slot.1;
                                        for &l in chunk {
                                            blo = blo.min(l);
                                            bhi = bhi.max(l);
                                        }
                                        smax = smax.max(bhi);
                                        *slot = (blo, bhi);
                                    }
                                }
                                (smax, s_any_r, true)
                            } else {
                                photometer
                                    .measure_strip_own_8_with_blocks_bits_soa(
                                        red_175x_prefilter,
                                        now_r,
                                        now_g,
                                        now_b,
                                        width,
                                        s_light,
                                        s_now_lum,
                                        s_now_lum_q,
                                        s_now_red,
                                        block_row,
                                        s_prev_lum,
                                        s_prev_lum_q,
                                        s_prev_red,
                                        prev_band_red,
                                    )
                                    .expect("fast 8-bit own SoA photometry")
                            };
                            band_any_red |= s_any_red;
                            band_same_lum &= s_same_lum;

                            if !s_same_light && block_cols <= 256 {
                                for w in 0..wpr {
                                    let mut m = 0_u64;
                                    for r in 0..strip_rows {
                                        m |= s_light[r * wpr + w];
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
                                        block_changed[base_bx >> 6] |= bits << (base_bx & 63);
                                    }
                                }
                            }

                            if f >= tail_start {
                                let dst = &mut job.red_tail_outs[f - tail_start][off..off + slen];
                                if s_any_red {
                                    unpack_bits_into_bools(s_now_red, dst);
                                } else {
                                    dst.fill(false);
                                }
                            }
                            if deferred_red_photo == Some(0) && s_any_red {
                                let mut strip_pop = 0_u32;
                                for &w in s_now_red.iter() {
                                    strip_pop += w.count_ones();
                                }
                                if strip_pop != 0 {
                                    if band_deferred_red_bits.is_empty() {
                                        band_deferred_red_bits.resize(band_px_w_len, 0);
                                    }
                                    band_deferred_red_bits[blk_off..blk_off + sblocks]
                                        .copy_from_slice(s_now_red);
                                    band_deferred_red_pop += strip_pop;
                                }
                            }

                            // Red detectors (`SingleChannel`, `Sampled` > 1/5 SoA bitsets, or `Deferred`).
                            for ri in 0..num_reds {
                                let rr = &mut scratch.red_rise[ri][blk_off..blk_off + sblocks];
                                let rf = &mut scratch.red_fall[ri][blk_off..blk_off + sblocks];
                                rr.fill(0);
                                rf.fill(0);
                                match &mut job.reds[ri].1 {
                                    BatchRedSlice::Deferred => {}
                                    BatchRedSlice::SingleChannel { legs, active } => {
                                        if s_same_light {
                                            continue;
                                        }
                                        let no_red_either = !s_any_red && !prev_band_red;
                                        let any = red::detect_single_channel_8_with_masks_soa(
                                            number,
                                            &mut legs[off..off + slen],
                                            &mut active[blk_off..blk_off + sblocks],
                                            prev_r,
                                            prev_g,
                                            prev_b,
                                            now_r,
                                            now_g,
                                            now_b,
                                            s_prev_red,
                                            s_now_red,
                                            RedShares {
                                                photometer,
                                                test: RedTest::Own,
                                            },
                                            &classes_8,
                                            clamp_low,
                                            0,
                                            sc_lut_ref,
                                            no_red_either,
                                            red_distances_ref[ri],
                                            s_single,
                                            s_multi,
                                            s_toward,
                                            rr,
                                            rf,
                                        );
                                        red_detected[ri].any |= any;
                                    }
                                    BatchRedSlice::Sampled => {
                                        if s_same_code {
                                            continue;
                                        }
                                        let use_older = fp.red_froms[ri] < number - 1;
                                        let earlier_any_red = prev_band_red
                                            || (use_older && red_any_ring[older_slot]);
                                        if s_any_red || earlier_any_red {
                                            let earlier_codes_arr: [(&[u8], &[u8], &[u8]); 2] = [
                                                (prev_r, prev_g, prev_b),
                                                (older_r, older_g, older_b),
                                            ];
                                            let earlier_reds_arr: [&[u64]; 2] =
                                                [s_prev_red, s_older_red];
                                            let n_earlier = if use_older { 2 } else { 1 };
                                            let found = red::detect_sampled_fifth_8_soa(
                                                now_r,
                                                now_g,
                                                now_b,
                                                s_now_red,
                                                &earlier_codes_arr[..n_earlier],
                                                &earlier_reds_arr[..n_earlier],
                                                Some(s_changed),
                                                photometer,
                                                red_distances_ref[ri],
                                                &mut scratch.beyond_cache,
                                                rr,
                                                rf,
                                            );
                                            red_detected[ri].include(found);
                                        }
                                    }
                                    BatchRedSlice::RedShare8 { .. } => {
                                        unreachable!("checked in use_soa_bits")
                                    }
                                }
                            }

                            // Luminance detectors (`long` + `short`) via compact 2-bit bitsets.
                            let rl = &mut scratch.tr_rise_long[blk_off..blk_off + sblocks];
                            let fl = &mut scratch.tr_fall_long[blk_off..blk_off + sblocks];
                            let rs = &mut scratch.tr_rise_short[blk_off..blk_off + sblocks];
                            let fs = &mut scratch.tr_fall_short[blk_off..blk_off + sblocks];
                            if s_same_light {
                                rl.fill(0);
                                fl.fill(0);
                                rs.fill(0);
                                fs.fill(0);
                            } else {
                                let (ev_long, ev_grad, ev_short) = detect_short_turns_bits(
                                    job.extrema.sub(off, off + slen),
                                    [rl, rs],
                                    [fl, fs],
                                    s_older_lum,
                                    s_prev_lum,
                                    s_now_lum,
                                    Some(s_now_lum_q),
                                    Some(s_light),
                                    s_max_lum < LUM_CUTOFF_160,
                                    !long_gradual,
                                );
                                long_any |= ev_long;
                                long_gradual |= ev_grad;
                                short_any |= ev_short;
                            }

                            row_off += strip_rows;
                        }

                        red_any_ring[now_slot] = band_any_red;

                        if is_last {
                            let clear_long =
                                prev_long_band_any_ref.get(band).copied().unwrap_or(true);
                            if clear_long {
                                job.final_long_tr.fill(None);
                            }
                            if long_any {
                                unpack_bits_into_dirs(
                                    &scratch.tr_rise_long[..band_blocks],
                                    &scratch.tr_fall_long[..band_blocks],
                                    job.final_long_tr,
                                );
                            }
                            let clear_short =
                                prev_short_band_any_ref.get(band).copied().unwrap_or(true);
                            if clear_short {
                                job.final_short_tr.fill(None);
                            }
                            if short_any {
                                unpack_bits_into_dirs(
                                    &scratch.tr_rise_short[..band_blocks],
                                    &scratch.tr_fall_short[..band_blocks],
                                    job.final_short_tr,
                                );
                            }
                            for ri in 0..num_reds {
                                let clear_r = prev_red_band_any_ref[ri]
                                    .get(band)
                                    .copied()
                                    .unwrap_or(true);
                                if clear_r {
                                    job.reds[ri].0.fill(None);
                                }
                                if red_detected[ri].any {
                                    unpack_bits_into_dirs(
                                        &scratch.red_rise[ri][..band_blocks],
                                        &scratch.red_fall[ri][..band_blocks],
                                        job.reds[ri].0,
                                    );
                                }
                            }
                        }

                        let transitions = BandFrameTransitions {
                            long: long_any.then(|| BandTransitions::Bits {
                                rise: &scratch.tr_rise_long[..band_blocks],
                                fall: &scratch.tr_fall_long[..band_blocks],
                            }),
                            short: short_any.then(|| BandTransitions::Bits {
                                rise: &scratch.tr_rise_short[..band_blocks],
                                fall: &scratch.tr_fall_short[..band_blocks],
                            }),
                            reds: (0..num_reds)
                                .map(|ri| {
                                    red_detected[ri].any.then(|| BandTransitions::Bits {
                                        rise: &scratch.red_rise[ri][..band_blocks],
                                        fall: &scratch.red_fall[ri][..band_blocks],
                                    })
                                })
                                .collect(),
                        };
                        let sample_lum = if sample_photo_read {
                            band_samples
                                .iter()
                                .map(|&(px, _)| lum_now_slice[px])
                                .collect()
                        } else {
                            Vec::new()
                        };
                        let measured = BandMeasured {
                            same_code: band_same_code,
                            any_red: band_any_red,
                            deferred_red_popcount: band_deferred_red_pop,
                            deferred_red_w0: band_px_w0,
                            deferred_red_bits: band_deferred_red_bits,
                            same_lum: band_same_lum,
                            block_changed,
                            det_gradual: long_gradual,
                            red_detected,
                        };
                        frame_outs.push(frame_end.finish(
                            [band, f],
                            measured,
                            block_row,
                            sample_lum,
                            &transitions,
                            BandFrameState {
                                reds: &job.reds,
                                counts: &mut job.counts,
                                near_newest: &mut near_newest,
                                dep_scratch: &mut scratch.dep_scratch,
                            },
                        ));
                    }

                    return BatchBandOut { frames: frame_outs };
                }

                // Size per-worker reusable scratch buffers (all L2-resident).
                for slot in &mut scratch.code_ring {
                    slot.resize(len, [0_u8; 3]);
                }
                for slot in &mut scratch.red_ring {
                    slot.resize(len, false);
                }
                if scratch.tr_long.len() < len {
                    scratch.tr_long.resize(len, None);
                    scratch.long_dirty = true;
                }
                if scratch.tr_short.len() < len {
                    scratch.tr_short.resize(len, None);
                    scratch.short_dirty = true;
                }
                if scratch.tr_reds.len() < num_reds {
                    scratch.tr_reds.resize_with(num_reds, Vec::new);
                }
                for ri in 0..num_reds {
                    if scratch.tr_reds[ri].len() < len {
                        scratch.tr_reds[ri].resize(len, None);
                        scratch.red_dirty[ri] = true;
                    }
                }
                scratch.changed_masks.resize(band_blocks, 0);
                scratch.tr_masks_long.resize(band_blocks, 0);
                scratch.tr_masks_short.resize(band_blocks, 0);

                let mut red_any_ring = [pre_older_band_red_ref[band], pre_prev_band_red_ref[band], false];

                let band_px_w0 = first >> 6;
                let band_px_w_len = if len == 0 {
                    0
                } else {
                    ((first + len - 1) >> 6) - band_px_w0 + 1
                };
                let mut near_newest = job.init_near_newest;
                let mut frame_outs = Vec::with_capacity(k);

                for f in 0..k {
                    let fp = &plan_frames[f];
                    let number = fp.number;
                    let is_last = f + 1 == k;
                    let frame = &batch[f].0;

                    let now_slot = (f + 2) % 3;
                    let prev_slot = (f + 1) % 3;
                    let older_slot = f % 3;

                    // Zero-copy code/red slices: read pre-batch history directly on f=0,1 and
                    // write directly into tail output planes for the final `tail_keep_count` frames.
                    let (code_ring_now, code_ring_prev, code_ring_older) =
                        split_ring_3(&mut scratch.code_ring, now_slot, prev_slot, older_slot);
                    let (red_ring_now, red_ring_prev, red_ring_older) =
                        split_ring_3(&mut scratch.red_ring, now_slot, prev_slot, older_slot);

                    let (code_now_slice, code_prev_slice, code_older_slice): CodeTriple<'_> =
                        if f >= tail_start {
                        let ti = f - tail_start;
                        let (before, after) = job.code_tail_outs.split_at_mut(ti);
                        let now_s: &mut [[u8; 3]] = &mut *after[0];
                        let prev_s: &[[u8; 3]] = if f == 0 {
                            &pre_prev_code_ref[first..][..len]
                        } else if ti >= 1 {
                            &*before[ti - 1]
                        } else {
                            code_ring_prev
                        };
                        let older_s: &[[u8; 3]] = if f == 0 {
                            &pre_older_code_ref[first..][..len]
                        } else if f == 1 {
                            &pre_prev_code_ref[first..][..len]
                        } else if ti >= 2 {
                            &*before[ti - 2]
                        } else {
                            code_ring_older
                        };
                        (now_s, prev_s, older_s)
                    } else {
                        let prev_s: &[[u8; 3]] = if f == 0 {
                            &pre_prev_code_ref[first..][..len]
                        } else {
                            code_ring_prev
                        };
                        let older_s: &[[u8; 3]] = if f == 0 {
                            &pre_older_code_ref[first..][..len]
                        } else if f == 1 {
                            &pre_prev_code_ref[first..][..len]
                        } else {
                            code_ring_older
                        };
                        (code_ring_now, prev_s, older_s)
                    };

                    let (red_now_slice, red_prev_slice, red_older_slice): (
                        &mut [bool],
                        &[bool],
                        &[bool],
                    ) = if f >= tail_start {
                        let ti = f - tail_start;
                        let (before, after) = job.red_tail_outs.split_at_mut(ti);
                        let now_s: &mut [bool] = &mut *after[0];
                        let prev_s: &[bool] = if f == 0 {
                            &pre_prev_red_ref[first..][..len]
                        } else if ti >= 1 {
                            &*before[ti - 1]
                        } else {
                            red_ring_prev
                        };
                        let older_s: &[bool] = if f == 0 {
                            &pre_older_red_ref[first..][..len]
                        } else if f == 1 {
                            &pre_prev_red_ref[first..][..len]
                        } else if ti >= 2 {
                            &*before[ti - 2]
                        } else {
                            red_ring_older
                        };
                        (now_s, prev_s, older_s)
                    } else {
                        let prev_s: &[bool] = if f == 0 {
                            &pre_prev_red_ref[first..][..len]
                        } else {
                            red_ring_prev
                        };
                        let older_s: &[bool] = if f == 0 {
                            &pre_older_red_ref[first..][..len]
                        } else if f == 1 {
                            &pre_prev_red_ref[first..][..len]
                        } else {
                            red_ring_older
                        };
                        (red_ring_now, prev_s, older_s)
                    };

                    let (lum_now_slice, lum_prev_slice, lum_older_slice): (&mut [u32], &[u32], &[u32]) =
                        if f == 0 {
                            (
                                &mut *job.lum_outs[0],
                                &pre_prev_lum_ref[first..][..len],
                                &pre_older_lum_ref[first..][..len],
                            )
                        } else if f == 1 {
                            let (prev_part, now_part) = job.lum_outs.split_at_mut(1);
                            (
                                &mut *now_part[0],
                                &*prev_part[0],
                                &pre_prev_lum_ref[first..][..len],
                            )
                        } else {
                            let (earlier_part, now_part) = job.lum_outs.split_at_mut(f);
                            (
                                &mut *now_part[0],
                                &*earlier_part[f - 1],
                                &*earlier_part[f - 2],
                            )
                        };
                    let lum_older_eff = if fp.lum_from == number - 1 {
                        lum_prev_slice
                    } else {
                        lum_older_slice
                    };

                    let block_row = &mut *job.block_outs[f];
                    block_row.fill((u32::MAX, 0));

                    let long_tr_out: &mut [Option<Direction>] = if is_last {
                        &mut *job.final_long_tr
                    } else {
                        &mut scratch.tr_long[..len]
                    };
                    let short_tr_out: &mut [Option<Direction>] = if is_last {
                        &mut *job.final_short_tr
                    } else {
                        &mut scratch.tr_short[..len]
                    };
                    let clear_long = if is_last {
                        prev_long_band_any_ref.get(band).copied().unwrap_or(true)
                    } else {
                        scratch.long_dirty
                    };
                    let clear_short = if is_last {
                        prev_short_band_any_ref.get(band).copied().unwrap_or(true)
                    } else {
                        scratch.short_dirty
                    };

                    let mut band_same_code = true;
                    let mut band_any_red = false;
                    let mut band_deferred_red_pop = 0_u32;
                    let mut band_deferred_red_bits: Vec<u64> = Vec::new();
                    let mut band_same_lum = true;
                    let mut long_any = false;
                    let mut long_gradual = false;
                    let mut short_any = false;
                    let mut red_detected = vec![red::Detected::default(); num_reds];

                    let mut row_off = 0_usize;
                    while row_off < rows {
                        let strip_rows = sub_rows.min(rows - row_off);
                        let off = row_off * width;
                        let slen = strip_rows * width;
                        let blk_off = off / 64;
                        let sblocks = slen.div_ceil(64);
                        let s_now_code = &mut code_now_slice[off..off + slen];
                        let s_prev_code = &code_prev_slice[off..off + slen];
                        let s_older_code = &code_older_slice[off..off + slen];

                        crate::conversion::rgb_band_into_8(frame, first_row + row_off, s_now_code);

                        let s_masks = &mut scratch.changed_masks[blk_off..blk_off + sblocks];
                        let mut any_diff = 0_u64;
                        for ((dst, shown), seen) in s_masks
                            .iter_mut()
                            .zip(s_prev_code.chunks(64))
                            .zip(s_now_code.chunks(64))
                        {
                            let mut flags = [0_u8; 64];
                            for ((flag, x), y) in flags.iter_mut().zip(shown).zip(seen) {
                                #[expect(
                                    clippy::needless_bitwise_bool,
                                    reason = "branch-free channel comparison enables auto-vectorization"
                                )]
                                let diff = (x[0] != y[0]) | (x[1] != y[1]) | (x[2] != y[2]);
                                *flag = u8::from(diff);
                            }
                            let mask = pack_flags_64(&flags, seen.len());
                            any_diff |= mask;
                            *dst = mask;
                        }
                        let s_same_code = any_diff == 0;
                        band_same_code &= s_same_code;

                        let s_now_lum = &mut lum_now_slice[off..off + slen];
                        let s_prev_lum = &lum_prev_slice[off..off + slen];
                        let s_older_lum = &lum_older_eff[off..off + slen];
                        let s_now_red = &mut red_now_slice[off..off + slen];
                        let s_prev_red = &red_prev_slice[off..off + slen];
                        let s_older_red = &red_older_slice[off..off + slen];

                        let (_, s_any_red, s_same_lum) = if s_same_code {
                            s_now_red.copy_from_slice(s_prev_red);
                            for (lum_row, pl_row) in s_now_lum
                                .chunks_exact_mut(width)
                                .zip(s_prev_lum.chunks_exact(width))
                            {
                                for ((slot, lum_chunk), pl_chunk) in block_row
                                    .iter_mut()
                                    .zip(lum_row.chunks_mut(BAND_ROWS))
                                    .zip(pl_row.chunks(BAND_ROWS))
                                {
                                    let mut blo = slot.0;
                                    let mut bhi = slot.1;
                                    for (dst, &l) in lum_chunk.iter_mut().zip(pl_chunk) {
                                        *dst = l;
                                        blo = blo.min(l);
                                        bhi = bhi.max(l);
                                    }
                                    *slot = (blo, bhi);
                                }
                            }
                            let sred =
                                red_any_ring[prev_slot] && s_now_red.iter().any(|&flag| flag);
                            (0_u32, sred, true)
                        } else {
                            photometer
                                .measure_strip_own_8_with_blocks(
                                    s_now_code,
                                    s_now_lum,
                                    s_now_red,
                                    width,
                                    block_row,
                                    Some(s_prev_lum),
                                    Some(s_prev_red),
                                    Some(s_masks),
                                )
                                .expect("fast 8-bit own photometry")
                        };
                        band_any_red |= s_any_red;
                        band_same_lum &= s_same_lum;
                        if deferred_red_photo == Some(0) && s_any_red {
                            let mut strip_pop = 0_u32;
                            let s_first = first + off;
                            let mut pos = 0_usize;
                            while pos < slen {
                                let abs_px = s_first + pos;
                                let bit_off = abs_px & 63;
                                let step = (64 - bit_off).min(slen - pos);
                                let mut word = 0_u64;
                                for (b, &flag) in s_now_red[pos..pos + step].iter().enumerate() {
                                    if flag {
                                        word |= 1_u64 << (bit_off + b);
                                    }
                                }
                                if word != 0 {
                                    strip_pop += word.count_ones();
                                    if band_deferred_red_bits.is_empty() {
                                        band_deferred_red_bits.resize(band_px_w_len, 0);
                                    }
                                    band_deferred_red_bits[(abs_px >> 6) - band_px_w0] |= word;
                                }
                                pos += step;
                            }
                            band_deferred_red_pop += strip_pop;
                        }

                        // Red detectors on this sub-strip.
                        let now_planes = RedPlanes {
                            saturated_red: &*s_now_red,
                            code_values: &*s_now_code,
                        };
                        for ri in 0..num_reds {
                            let (red_tr_job, red_state) = &mut job.reds[ri];
                            let tr_full: &mut [Option<Direction>] = if is_last {
                                red_tr_job
                            } else {
                                &mut scratch.tr_reds[ri][..len]
                            };
                            let tr = &mut tr_full[off..off + slen];
                            let clear_r = if is_last {
                                prev_red_band_any_ref[ri].get(band).copied().unwrap_or(true)
                            } else {
                                scratch.red_dirty[ri]
                            };
                            if s_same_code {
                                if clear_r {
                                    tr.fill(None);
                                }
                                continue;
                            }
                            let found = match red_state {
                                BatchRedSlice::Deferred => red::Detected::default(),
                                BatchRedSlice::SingleChannel { legs, active } => {
                                    if clear_r {
                                        tr.fill(None);
                                    }
                                    let no_red_either = !s_any_red && !red_any_ring[prev_slot];
                                    let any = red::detect_single_channel(
                                        number,
                                        &mut legs[off..off + slen],
                                        &mut active[blk_off..blk_off + sblocks],
                                        RedPlanes {
                                            saturated_red: s_prev_red,
                                            code_values: s_prev_code,
                                        },
                                        now_planes,
                                        RedShares {
                                            photometer,
                                            test: RedTest::Own,
                                        },
                                        Some(&classes_8),
                                        no_red_either,
                                        red_distances_ref[ri],
                                        Some(s_masks),
                                        tr,
                                    );
                                    red::Detected {
                                        any,
                                        ..red::Detected::default()
                                    }
                                }
                                BatchRedSlice::RedShare8 {
                                    hot,
                                    origins,
                                    cold,
                                    min_ratio,
                                    unbroken,
                                } => {
                                    if clear_r {
                                        tr.fill(None);
                                    }
                                    let any = red::detect_share_extrema_8_own(
                                        number,
                                        &mut hot[off..off + slen],
                                        &mut origins[off..off + slen],
                                        &mut cold[off..off + slen],
                                        &mut min_ratio[off..off + slen],
                                        RedPlanes {
                                            saturated_red: s_prev_red,
                                            code_values: s_prev_code,
                                        },
                                        now_planes,
                                        table_256,
                                        !s_any_red,
                                        photometer,
                                        red_distances_ref[ri],
                                        Some(s_masks),
                                        tr,
                                        unbroken.restarts_from(off),
                                    );
                                    unbroken.advance_planes(
                                        UnbrokenFrame {
                                            number,
                                            window_from: fp.window_from,
                                            shares: RedShares {
                                                photometer,
                                                test: RedTest::Own,
                                            },
                                            distance: red_distances_ref[ri],
                                        },
                                        off..off + slen,
                                        s_prev_code,
                                        now_planes,
                                        |i| Broken::of_8(hot[i], origins[i], cold[i]),
                                        |i| tr[i - off],
                                    );
                                    red::Detected {
                                        any,
                                        ..red::Detected::default()
                                    }
                                }
                                BatchRedSlice::Sampled => {
                                    let use_older = fp.red_froms[ri] < number - 1;
                                    let earlier_any_red = red_any_ring[prev_slot]
                                        || (use_older && red_any_ring[older_slot]);
                                    if !s_any_red && !earlier_any_red {
                                        if clear_r {
                                            tr.fill(None);
                                        }
                                        red::Detected::default()
                                    } else if use_older {
                                        let earlier = [
                                            RedPlanes {
                                                saturated_red: s_prev_red,
                                                code_values: s_prev_code,
                                            },
                                            RedPlanes {
                                                saturated_red: s_older_red,
                                                code_values: s_older_code,
                                            },
                                        ];
                                        red::detect(
                                            now_planes,
                                            &earlier,
                                            photometer,
                                            red_distances_ref[ri],
                                            tr,
                                        )
                                    } else {
                                        let earlier = [RedPlanes {
                                            saturated_red: s_prev_red,
                                            code_values: s_prev_code,
                                        }];
                                        red::detect(
                                            now_planes,
                                            &earlier,
                                            photometer,
                                            red_distances_ref[ri],
                                            tr,
                                        )
                                    }
                                }
                            };
                            red_detected[ri].include(found);
                        }

                        // Luminance detectors (`long` + `short`) on this sub-strip.
                        let (ev_long, ev_grad, ev_short) = detect_short_turns(
                            job.extrema.sub(off, off + slen),
                            [
                                &mut long_tr_out[off..off + slen],
                                &mut short_tr_out[off..off + slen],
                            ],
                            [clear_long, clear_short],
                            s_older_lum,
                            s_prev_lum,
                            s_now_lum,
                            Some(s_masks),
                            Some([
                                &mut scratch.tr_masks_long[blk_off..blk_off + sblocks],
                                &mut scratch.tr_masks_short[blk_off..blk_off + sblocks],
                            ]),
                        );
                        long_any |= ev_long;
                        long_gradual |= ev_grad;
                        short_any |= ev_short;

                        row_off += strip_rows;
                    }

                    red_any_ring[now_slot] = band_any_red;
                    if !is_last {
                        let full_scratch = len == band_pixels;
                        scratch.long_dirty = long_any || (scratch.long_dirty && !full_scratch);
                        scratch.short_dirty = short_any || (scratch.short_dirty && !full_scratch);
                        for (ri, detected) in red_detected.iter().enumerate() {
                            scratch.red_dirty[ri] =
                                detected.any || (scratch.red_dirty[ri] && !full_scratch);
                        }
                    }

                    let transitions = BandFrameTransitions {
                        long: long_any.then(|| BandTransitions::Directions {
                            each: &*long_tr_out,
                            masks: Some(&scratch.tr_masks_long[..band_blocks]),
                        }),
                        short: short_any.then(|| BandTransitions::Directions {
                            each: &*short_tr_out,
                            masks: Some(&scratch.tr_masks_short[..band_blocks]),
                        }),
                        reds: (0..num_reds)
                            .map(|ri| {
                                red_detected[ri].any.then(|| BandTransitions::Directions {
                                    each: if is_last {
                                        &*job.reds[ri].0
                                    } else {
                                        &scratch.tr_reds[ri][..len]
                                    },
                                    masks: None,
                                })
                            })
                            .collect(),
                    };
                    let sample_lum = if sample_photo_read {
                        band_samples
                            .iter()
                            .map(|&(px, _)| lum_now_slice[px])
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let measured = BandMeasured {
                        same_code: band_same_code,
                        any_red: band_any_red,
                        deferred_red_popcount: band_deferred_red_pop,
                        deferred_red_w0: band_px_w0,
                        deferred_red_bits: band_deferred_red_bits,
                        same_lum: band_same_lum,
                        block_changed: [0; 4],
                        det_gradual: long_gradual,
                        red_detected,
                    };
                    frame_outs.push(frame_end.finish(
                        [band, f],
                        measured,
                        block_row,
                        sample_lum,
                        &transitions,
                        BandFrameState {
                            reds: &job.reds,
                            counts: &mut job.counts,
                            near_newest: &mut near_newest,
                            dep_scratch: &mut scratch.dep_scratch,
                        },
                    ));
                }

                BatchBandOut { frames: frame_outs }
            },
        );

        // Drop pre-batch history handles immediately so `push_plane` eviction sees refcount == 1
        // and recycles the evicted buffers into `History::spares` instead of unmapping them.
        drop(pre_older_code);
        drop(pre_prev_code);
        drop(pre_older_lum);
        drop(pre_prev_lum);
        drop(pre_older_red);
        drop(pre_prev_red);

        // Wrap output planes in Arcs.
        let lum_arcs: Vec<Arc<Vec<u32>>> = lum_outs.into_iter().map(Arc::new).collect();
        let mut lum_q_arcs: VecDeque<Arc<Vec<i16>>> =
            lum_q_outs.into_iter().map(Arc::new).collect();
        let block_arcs: Vec<Arc<Vec<(u32, u32)>>> = block_outs.into_iter().map(Arc::new).collect();
        let code_tail_arcs: Vec<Arc<Vec<[u8; 3]>>> =
            code_tail_outs.into_iter().map(Arc::new).collect();
        let red_tail_arcs: Vec<Arc<Vec<bool>>> = red_tail_outs.into_iter().map(Arc::new).collect();

        // Reorganize per-band outputs into per-frame vectors (bands are already in order 0..num_bands).
        let mut per_frame_bands: Vec<Vec<BatchBandFrameOut>> =
            (0..k).map(|_| Vec::with_capacity(num_bands)).collect();
        for mut b in band_results {
            debug_assert_eq!(b.frames.len(), k);
            for (f, item) in b.frames.drain(..).enumerate() {
                per_frame_bands[f].push(item);
            }
        }

        // Push the tail code_values & saturated_red history once for frame `k - 1`.
        {
            let CodeValueHistory::Eight(code_hist) = &mut self.code_values else {
                unreachable!()
            };
            let first_tail_num = plan.frames[tail_start].number;
            for (i, arc) in code_tail_arcs.into_iter().enumerate() {
                let n = first_tail_num + u32::try_from(i).expect("tail fits");
                code_hist.push_plane(n, last_plan.keep_from, arc);
            }
            for (i, arc) in red_tail_arcs.into_iter().enumerate() {
                let n = first_tail_num + u32::try_from(i).expect("tail fits");
                self.photometries[0]
                    .saturated_red
                    .push_plane(n, last_plan.keep_from, arc);
            }
        }

        // Commit each frame `f = 0..k` in strict order.
        let frame_px = frame_pixels(self.frame);
        let area_limits: Arc<[crate::rule_set::AreaLimit]> = self.pattern_area_limits().into();
        for (f, ((fp, lum_arc), block_arc)) in plan
            .frames
            .into_iter()
            .zip(lum_arcs)
            .zip(block_arcs)
            .enumerate()
        {
            let is_last = f + 1 == k;
            let bands_out = core::mem::take(&mut per_frame_bands[f]);
            let number = fp.number;
            let at = FrameTime {
                frame: fp.position,
                timestamp: fp.timestamp,
            };

            self.offered_end = fp.next;
            let advanced = self.clock.advance(fp.timestamp).expect("validated in plan");
            debug_assert_eq!(advanced, number);

            // Fold photometry summary for frame `f`.
            let mut all_same_code = true;
            let mut min_lum = u32::MAX;
            let mut max_lum = 0_u32;
            let mut any_red = false;
            let mut deferred_red_popcount = 0_u32;
            let mut deferred_red_bands: Vec<super::lazy_red_share::RedBitBand> = Vec::new();
            let mut same_lum = true;
            let mut band_max = Vec::with_capacity(num_bands);
            let mut band_red = Vec::with_capacity(num_bands);
            let mut frame_block_changed: Vec<[u64; 4]> = if use_soa_bits && block_cols <= 256 {
                Vec::with_capacity(num_bands)
            } else {
                Vec::new()
            };
            let mut det_band_any = [vec![false; num_bands], vec![false; num_bands]];
            let mut det_band_gradual = vec![false; num_bands];
            let mut red_band_any = vec![vec![false; num_bands]; num_reds];
            let mut red_total_counts = vec![[0_usize; 2]; num_reds];
            let mut red_summary = vec![red::Detected::default(); num_reds];
            let mut count_records: Vec<Vec<(usize, Recorded)>> =
                (0..num_counts).map(|_| Vec::new()).collect();
            let mut near_totals = vec![FlashArea::default(); num_counts];
            let mut near_present = vec![false; num_counts];
            let mut view_totals: Vec<Option<FlashArea>> = vec![None; num_counts];
            // One list per band, because each ends with what the unbroken reading changes in it.
            let mut sparse_reds: Vec<Vec<Vec<SparseRedEvent>>> =
                (0..num_reds).map(|_| Vec::new()).collect();

            let mut in_cells = [Vec::with_capacity(num_bands), Vec::with_capacity(num_bands)];
            let mut red_in_cells: Vec<Vec<Option<BandCells>>> = (0..num_reds)
                .map(|_| Vec::with_capacity(num_bands))
                .collect();
            let mut sample_plane = if sample_photo_read {
                self.samples
                    .as_ref()
                    .map_or_else(Vec::new, |s| vec![0_u32; s.count()])
            } else {
                Vec::new()
            };
            let reported = self.gate.reports(at);
            for (map, &(ci, _)) in map_stages.iter().enumerate() {
                if let Some(tally) = &mut self.countings[ci].tally {
                    if reported {
                        for out in &bands_out {
                            tally.add(&out.started, map);
                        }
                    }
                    tally.took(number);
                }
            }
            for (band_idx, mut bo) in bands_out.into_iter().enumerate() {
                if sample_photo_read && let Some(samples) = self.samples.as_ref() {
                    for (&(_, sample_idx), &lum) in
                        samples.band_samples(band_idx).iter().zip(&bo.sample_lum)
                    {
                        sample_plane[sample_idx] = lum;
                    }
                }
                for (all, cells) in in_cells.iter_mut().zip(bo.cells.iter_mut()) {
                    all.push(cells.take());
                }
                for (all, cells) in red_in_cells.iter_mut().zip(&mut bo.red_cells) {
                    all.push(cells.take());
                }
                all_same_code &= bo.measured.same_code;
                min_lum = min_lum.min(bo.min_lum);
                max_lum = max_lum.max(bo.max_lum);
                any_red |= bo.measured.any_red;
                deferred_red_popcount += bo.measured.deferred_red_popcount;
                if !bo.measured.deferred_red_bits.is_empty() {
                    deferred_red_bands.push(super::lazy_red_share::RedBitBand {
                        w0: bo.measured.deferred_red_w0,
                        words: bo.measured.deferred_red_bits,
                    });
                }
                same_lum &= bo.measured.same_lum;
                band_max.push(bo.max_lum);
                band_red.push(bo.measured.any_red);
                if use_soa_bits && block_cols <= 256 {
                    frame_block_changed.push(bo.measured.block_changed);
                }
                det_band_any[0][band_idx] = bo.det_any[0];
                det_band_any[1][band_idx] = bo.det_any[1];
                det_band_gradual[band_idx] = bo.measured.det_gradual;
                for ri in 0..num_reds {
                    red_band_any[ri][band_idx] = bo.measured.red_detected[ri].any;
                    red_summary[ri].include(bo.measured.red_detected[ri]);
                    red_total_counts[ri][0] += bo.red_counts[ri][0];
                    red_total_counts[ri][1] += bo.red_counts[ri][1];
                    if !bo.sparse_red[ri].is_empty() {
                        sparse_reds[ri].push(std::mem::take(&mut bo.sparse_red[ri]));
                    }
                }
                for (ci, rec_opt) in bo.count_recorded.into_iter().enumerate() {
                    if let Some(rec) = rec_opt {
                        count_records[ci].push((band_idx, rec));
                    }
                }
                for (ci, na) in bo.near_areas.into_iter().enumerate() {
                    if let Some(area) = na {
                        near_totals[ci] = near_totals[ci].join(area);
                        near_present[ci] = true;
                    }
                }
                for (total, area) in view_totals.iter_mut().zip(bo.view_areas) {
                    if let Some(area) = area {
                        *total = Some(total.map_or(area, |total| total.join(area)));
                    }
                }
            }

            self.same_code_values_as_before = all_same_code;
            {
                let p = &mut self.photometries[0];
                p.luminance.push_plane(number, fp.keep_from, lum_arc);
                p.block_ranges = block_arc;
                p.frame_min_luminance = min_lum;
                p.frame_max_luminance = max_lum;
                p.video_max_luminance = p.video_max_luminance.max(max_lum);
                p.same_luminance_as_before = same_lum;
                p.summaries.retain(|entry| entry.number >= fp.keep_from);
                p.summaries.push(FrameSummary {
                    number,
                    max_luminance: max_lum,
                    any_red_own: any_red,
                    any_red_bt709: false,
                    cutoff_min: Vec::new(),
                    band_max,
                    band_any_red_own: band_red,
                });
                p.note_levels();
            }

            // Update detection summaries.
            for rule in &mut self.rules {
                let luminance = &in_cells[detection_for(&self.detections, rule.detection)];
                let red = &red_in_cells[rule.red_detection];
                for (moving, bands) in rule.moving_counts.iter_mut().zip([luminance, red]) {
                    if let Some(moving) = moving {
                        let parts = moving.flashes.finder().find_in_band_cells(BAND_ROWS, bands);
                        moving.found = Some((number, parts));
                    }
                }
            }
            for (di, band_any) in det_band_any.into_iter().enumerate() {
                let stage = &mut self.detections[di];
                stage.any_transition = band_any.contains(&true);
                stage.band_any = band_any;
                if di == plan.long_det {
                    stage.any_gradual = Some(det_band_gradual.contains(&true));
                    stage.band_gradual = core::mem::take(&mut det_band_gradual);
                } else {
                    stage.any_gradual = None;
                    stage.band_gradual.clear();
                }
                stage.dir_counts = None;
            }
            for ri in 0..num_reds {
                let stage = &mut self.red_detections[ri];
                stage.any_transition = red_band_any[ri].contains(&true);
                stage.band_any = core::mem::take(&mut red_band_any[ri]);
                stage.transition_count = red_total_counts[ri][0] + red_total_counts[ri][1];
                stage.dir_counts = plan.red_needs_count[ri].then_some(red_total_counts[ri]);
                stage.record_summary(number, red_summary[ri]);
            }

            // Apply per-frame Counter records and histogram updates.
            let rec_plan = BandRecordPlan::for_packed(number, fp.window_from, fp.hist_span);
            for (ci, records) in count_records.into_iter().enumerate() {
                let stage = &mut self.countings[ci];
                stage.counter.apply_batch_frame_record(rec_plan, records);
                stage.fused_recorded_frame = Some(number);
                if !is_last {
                    stage.invalidate_measurements();
                }
            }

            // Submit frame `f` to AsyncPatternBounds (matching `analyse_flash_and_bounds`).
            let timeline = self
                .timeline
                .get_or_insert_with(|| crate::pattern::Timeline::new(fp.timestamp.time_base));
            timeline.push(fp.timestamp.pts);
            let pattern_number = timeline.frames();

            if !self.unresolved {
                let frame_bytes = if lum_q_arcs.is_empty() {
                    self.exact_pattern_frame_bytes()
                } else {
                    self.quantized_pattern_frame_bytes()
                };
                while self
                    .async_pattern
                    .as_ref()
                    .is_some_and(|pool| pool.is_full_for(frame_bytes))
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
                    let snapshots = if let Some(q_arc) = lum_q_arcs.pop_front() {
                        vec![super::pattern_async::BoundStageSnapshot {
                            photometry: 0,
                            luminance: crate::pattern::BoundPlane::Quantized {
                                q: q_arc,
                                frame: Arc::clone(&batch[f].0),
                                photometer: Arc::clone(&self.photometries[0].photometer),
                                width,
                                height,
                            },
                            block_ranges: Arc::clone(&self.photometries[0].block_ranges),
                            range: (min_lum, max_lum),
                            repeated: same_lum,
                            peer_index: None,
                        }]
                    } else {
                        self.pattern_bound_snapshots()
                    };
                    if use_soa_bits && block_cols <= 256 {
                        self.drain_completed_pattern_clean_groups();
                        self.pattern_temporal.advance_block_changed(
                            pattern_number,
                            &frame_block_changed,
                            all_same_code || same_lum,
                        );
                    } else {
                        self.pattern_temporal.mark_all_changed_unless_repeat(
                            pattern_number,
                            self.same_code_values_as_before,
                        );
                    }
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
                    let allow_sampled = if use_soa_bits {
                        self.should_sample_pattern_with_override(fp.timestamp, fp.next, false)
                    } else {
                        false
                    };
                    let prefer_direct_compact = use_soa_bits && self.pattern_need_clean_checkpoint;
                    let clean_release_mask = self.clean_release_mask();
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
                            clean_release_mask,
                        });
                    }
                } else if let Some(q_arc) = lum_q_arcs.pop_front() {
                    self.photometries[0].recycle_lum_q(q_arc);
                }
            } else if let Some(q_arc) = lum_q_arcs.pop_front() {
                self.photometries[0].recycle_lum_q(q_arc);
            }

            self.track_scene_changes(number, at);

            // Advance RedCohorts and RuleStates for frame `f`.
            if is_last {
                self.admit_and_count(number, at);
            } else {
                self.count_moving_flashes(number, at);
                let arrival = Arrival {
                    at,
                    window_from: fp.window_from,
                    merge_from: None,
                };
                let deferred_ri = self.lazy_red_share.as_ref().map(|l| l.red_detection);
                for cohort in &mut self.red_cohorts {
                    let ri = cohort.settings.detection;
                    if deferred_ri == Some(ri) {
                        cohort.count = 0;
                        cohort.area = None;
                        continue;
                    }
                    cohort.advance_sparse_bands(
                        &sparse_reds[ri],
                        sparse_reds[ri].iter().map(Vec::len).sum(),
                        pixels,
                        number,
                        arrival,
                        self.frame,
                        &self.bands,
                    );
                }
                let counting_for = self.countings_for();
                for ci in 0..num_counts {
                    let stage = &self.countings[ci];
                    let near_area = near_present[ci].then_some(near_totals[ci]);
                    let view_area = view_totals[ci].map(|area| BatchOverSnap {
                        area,
                        ..BatchOverSnap::default()
                    });
                    for rule in &mut self.rules {
                        rule.take_counted_batch_intermediate(
                            ci,
                            &counting_for,
                            stage,
                            at,
                            frame_px,
                            near_area,
                            view_area.as_ref(),
                            &self.red_cohorts,
                            self.gate,
                        );
                    }
                }
                if let Some(mut lazy) = self.lazy_red_share.take() {
                    let clock = &self.clock;
                    let red_cohorts = &self.red_cohorts;
                    lazy.record_frame(
                        number,
                        fp.timestamp,
                        fp.window_from,
                        deferred_red_popcount,
                        Some(&deferred_red_bands),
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
            }

            if !self.unresolved {
                self.drain_async_pattern_bounds(false);
            }
            let frame_levels = if self.samples.is_some() {
                Levels::from_luminance(vec![sample_plane])
            } else {
                Levels::default()
            };
            self.track_moving_flashes(&frame_levels, number, at);
            self.last_batch_frame = Some((number, Arc::clone(&batch[f].0)));
            self.frames += 1;
            on_frame(batch_offset + f, self);
            if !self.pattern_bounds_resolved() {
                while let Some(q_arc) = lum_q_arcs.pop_front() {
                    self.photometries[0].recycle_lum_q(q_arc);
                }
                break;
            }
        }
    }
}

fn unpack_bits_into_bools(bits: &[u64], flags: &mut [bool]) {
    flags.fill(false);
    for (blk_i, &word) in bits.iter().enumerate() {
        let mut w = word;
        let base = blk_i * 64;
        while w != 0 {
            let off = w.trailing_zeros() as usize;
            w &= w - 1;
            flags[base + off] = true;
        }
    }
}

fn unpack_bits_into_dirs(rise: &[u64], fall: &[u64], out: &mut [Option<Direction>]) {
    for (blk_i, (&rw, &fw)) in rise.iter().zip(fall).enumerate() {
        let base = blk_i * 64;
        let mut r = rw;
        while r != 0 {
            let off = r.trailing_zeros() as usize;
            r &= r - 1;
            out[base + off] = Some(Direction::Rising);
        }
        let mut fl = fw;
        while fl != 0 {
            let off = fl.trailing_zeros() as usize;
            fl &= fl - 1;
            out[base + off] = Some(Direction::Falling);
        }
    }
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

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use super::*;
    use crate::analysis::plain::scenes::{self, Clip};
    use crate::analysis::plain::varied;
    use crate::analysis::{
        Analysis, ParallelAnalyzer, ParallelOptions, RedTransition, Verdict, WarningKind,
    };
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::frame::{BitDepth, ChromaSubsampling, FieldOrder, FrameFormat, Pixels, TimeBase};
    use crate::rule_set::{FlashKind, ITU_R_BT1702_3, OFCOM_ANNEX_1, RULE_SETS, RuleSet};
    use crate::viewing_condition::ViewingCondition;

    fn make_yuv8_frame(
        width: u32,
        height: u32,
        pts: i64,
        fps: u32,
        top_yuv: [u8; 3],
        bot_yuv: [u8; 3],
    ) -> Frame {
        let top = height.min(16);
        make_yuv8_stripes(width, pts, fps, &[(top, top_yuv), (height - top, bot_yuv)])
    }

    /// A frame of stripes from the top to the bottom, each with its even number of rows.
    fn make_yuv8_stripes(width: u32, pts: i64, fps: u32, stripes: &[(u32, [u8; 3])]) -> Frame {
        let height = stripes.iter().map(|&(rows, _)| rows).sum();
        let colours: Vec<_> = stripes
            .iter()
            .flat_map(|&(rows, colour)| core::iter::repeat_n(colour, rows as usize))
            .collect();
        let w = width as usize;
        let h = height as usize;
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        let mut y = vec![0_u8; w * h];
        let mut cb = vec![0_u8; cw * ch];
        let mut cr = vec![0_u8; cw * ch];
        for (row, &[yv, cbv, crv]) in colours.iter().enumerate() {
            y[row * w..(row + 1) * w].fill(yv);
            let cr_row = row / 2;
            cb[cr_row * cw..(cr_row + 1) * cw].fill(cbv);
            cr[cr_row * cw..(cr_row + 1) * cw].fill(crv);
        }
        let format = FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        Frame::new(
            format,
            Timestamp {
                pts,
                time_base: TimeBase::new(1, fps).expect("valid fps"),
            },
            Pixels::PlanarYCbCr8 {
                y,
                cb,
                cr,
                subsampling: ChromaSubsampling::Cs420,
            },
        )
        .expect("valid 8-bit 4:2:0 frame")
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "end-to-end differential test covers 2-frame lookback, short tail band, warnings, fail clamp and red flashes"
    )]
    fn batch_matches_single_frame_across_25fps_lookback_short_band_warnings_and_red() {
        // Height 24 = one full 16-row band + one shorter 8-row tail band (exercises the
        // Band-67 dirty-flag invariant on non-multiple-of-16 heights).
        // Width 128 = 2 × 64-pixel aligned blocks.
        let width = 128;
        let height = 24;
        let black = [16, 128, 128];
        let green = [120, 90, 90];
        let mid_dark = [76, 128, 128];
        let mid_bright = [118, 128, 128];
        let white = [235, 128, 128];
        let red = [63, 102, 240];

        // Sequence exercising:
        // 1. Non-grey warm-up so `ever_non_grey` becomes true and batching activates.
        // 2. Two-frame gradual steps (black -> mid_dark -> mid_bright) that cross 20 cd/m²
        //    only against the `oldest_frame_compared` frame 2 frames back at 25 fps!
        // 3. Repeated identical frames (same-code path).
        // 4. Rapid flashing crossing `near_place` (extended flashing) and `fail_place` (`k_safe` clamp).
        // 5. Saturated red excursions in both the full band and the shorter tail band.
        let pattern: &[[[u8; 3]; 2]] = &[
            [black, black],
            [green, black],
            [black, black],
            [black, black],
            // 2-frame gradual step (80 ms at 25 fps) in band 0, static in band 1
            [mid_dark, black],
            [mid_bright, black],
            [mid_bright, black],
            [mid_dark, black],
            [black, black],
            // Burst crossing near_place and fail_place
            [white, white],
            [black, black],
            [white, white],
            [black, black],
            [white, white],
            [black, black],
            [white, white],
            [black, black],
            [white, white],
            [black, black],
            // Red flash burst in both bands, then tail-band-only red flash
            [red, red],
            [black, black],
            [red, red],
            [black, black],
            [red, red],
            [black, black],
            [red, red],
            [black, black],
            [black, red],
            [black, black],
            [black, red],
            [black, black],
            [black, black],
        ];

        for fps in [25_u32, 60_u32] {
            let frames: Vec<Frame> = pattern
                .iter()
                .enumerate()
                .map(|(i, &[top, bot])| {
                    make_yuv8_frame(
                        width,
                        height,
                        i64::try_from(i).expect("small index"),
                        fps,
                        top,
                        bot,
                    )
                })
                .collect();
            let format = *frames[0].format();
            let rules = [OFCOM_ANNEX_1];

            let mut direct = Analyzer::new(&rules, ViewingCondition::Default, format)
                .expect("direct analyzer")
                .map_flashes();
            for frame in &frames {
                direct.push(frame).expect("direct push");
            }
            let expected = direct.finish().expect("direct finish");

            // Confirm `plan_band_batch` activates on the 25 fps stream once warmed up.
            if fps == 25 {
                let mut probe = ParallelAnalyzer::new(
                    &rules,
                    ViewingCondition::Default,
                    format,
                    NonZeroUsize::new(4).expect("4 threads"),
                    true,
                    1 << 22,
                )
                .expect("probe analyzer");
                let batch_frames: Vec<(Arc<Frame>, Option<Timestamp>)> = frames
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (Arc::new(f.clone()), frames.get(i + 1).map(Frame::timestamp)))
                    .collect();
                for (f, next) in &batch_frames[..4] {
                    probe.primary_mut().offer(f, *next).expect("warm up");
                }
                assert!(
                    probe
                        .primary_mut()
                        .plan_band_batch(&batch_frames[4..11])
                        .is_some(),
                    "25 fps Ofcom stream must take the band-persistent batch path"
                );
            }

            let mut parallel = ParallelAnalyzer::new(
                &rules,
                ViewingCondition::Default,
                format,
                NonZeroUsize::new(4).expect("4 threads"),
                true,
                1 << 22,
            )
            .expect("parallel analyzer")
            .map_flashes();
            parallel
                .feed(|offer| {
                    for (index, frame) in frames.iter().enumerate() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                    }
                })
                .expect("parallel feed");
            let stretches = parallel.replay_stretches(None);
            for (first, last) in stretches {
                for pos in first..=last {
                    parallel.replay(pos, &frames[usize::try_from(pos).expect("small pos")]);
                }
            }
            let got = parallel
                .finish(None)
                .expect("parallel finish")
                .expect("parallel resolved");
            assert!(expected.results[0].flash_map.is_some());
            assert_eq!(
                got, expected,
                "batch output must match single-frame at {fps} fps"
            );
        }
    }

    fn make_pattern_yuv8_frame(
        width: u32,
        height: u32,
        pts: i64,
        fps: u32,
        striped: bool,
        luma_offset: u8,
    ) -> Frame {
        let w = width as usize;
        let h = height as usize;
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        let mut y = vec![0_u8; w * h];
        let mut cb = vec![128_u8; cw * ch];
        let mut cr = vec![128_u8; cw * ch];
        if striped {
            for row in 0..h {
                for col in 0..w {
                    let bright = (col / 4) % 2 == 0;
                    y[row * w + col] = if bright { 235 } else { 16 };
                }
            }
            // Add a small non-grey, non-red chroma tint in the bottom row so frames stay non-grey.
            cb[(ch - 1) * cw..ch * cw].fill(152);
            cr[(ch - 1) * cw..ch * cw].fill(104);
        } else {
            // Non-grey blue tint (`cr < 128`) so the pattern fixture does not synthesize a
            // full-screen saturated-red flash alongside the pattern bursts.
            y.fill(40_u8.saturating_add(luma_offset));
            cb.fill(160);
            cr.fill(96);
        }
        let format = FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(8).expect("8-bit"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        Frame::new(
            format,
            Timestamp {
                pts,
                time_base: TimeBase::new(1, fps).expect("valid fps"),
            },
            Pixels::PlanarYCbCr8 {
                y,
                cb,
                cr,
                subsampling: ChromaSubsampling::Cs420,
            },
        )
        .expect("valid 8-bit 4:2:0 frame")
    }

    /// The first and the last frame of each pattern failure.
    fn expected_pattern_edges(analysis: &crate::analysis::Analysis) -> BTreeSet<u64> {
        analysis
            .results
            .iter()
            .filter_map(|r| r.pattern.as_ref())
            .flat_map(|p| p.failures.iter())
            .flat_map(|f| [f.start.frame, f.end.frame])
            .collect()
    }

    fn run_all6_window_case(
        frames: &[Frame],
        threads: usize,
        window_budget: usize,
    ) -> (crate::analysis::Analysis, BTreeSet<u64>, bool, u64) {
        let format = *frames[0].format();
        let mut parallel = ParallelAnalyzer::new(
            &RULE_SETS,
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(threads).expect("non-zero threads"),
            true,
            1 << 22,
        )
        .expect("parallel analyzer");
        parallel.keep_recent(window_budget);
        // The analyzer leaves a stretch to external replay when its pattern results arrive too
        // late, because its first frame has left the window or it looks open for too long. The
        // default cap lets them trail far enough for either, so thread scheduling would decide
        // which replay runs. With 8 frames, every closed stretch here is known in time.
        parallel
            .primary_mut()
            .async_pattern
            .as_mut()
            .expect("async pattern bounds")
            .limit_in_flight(8);
        let mut captured = BTreeSet::new();
        parallel
            .feed_with_pictures(
                |offer| {
                    for (index, frame) in frames.iter().enumerate() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        assert_eq!(offer(frame.clone(), next).unwrap(), Offered::Analysed);
                    }
                },
                |pos, _| {
                    captured.insert(pos);
                },
            )
            .expect("feed_with_pictures");
        // Until here only the thread beside the analysis reads frames a second time.
        let read_by_the_thread = parallel.frames_read_from_memory();
        parallel.replay_recent(None, |pos, _| {
            captured.insert(pos);
        });
        let stretches = parallel.replay_stretches(None);
        let needed_external = !stretches.is_empty();
        for (first, last) in stretches {
            for pos in first..=last {
                parallel.replay(pos, &frames[usize::try_from(pos).expect("small pos")]);
            }
        }
        let analysis = parallel
            .finish(None)
            .expect("parallel finish")
            .expect("parallel resolved");
        (analysis, captured, needed_external, read_by_the_thread)
    }

    #[test]
    fn async_window_replay_matches_exact_on_closed_and_open_stretches() {
        // Warm-up (non-grey) -> closed stripe stretch -> clean restart -> open stripe stretch
        // extending all the way to EOF (verifies open-stretch snap_last cap and non-pop invariant).
        // 240 frames stay within the 256-frame window cap.
        let frames: Vec<Frame> = (0..240_i64)
            .map(|pts| {
                let striped = (8..50).contains(&pts) || pts >= 196;
                let offset = u8::try_from((pts % 5) * 8).expect("small offset");
                make_pattern_yuv8_frame(128, 64, pts, 24, striped, offset)
            })
            .collect();
        let format = *frames[0].format();
        let mut direct =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("direct analyzer");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");
        let expected_edges = expected_pattern_edges(&expected);
        assert!(
            expected_edges.len() >= 4,
            "test fixture must trigger pattern failures in both stretches: {expected_edges:?}"
        );

        let (async_got, async_caps, async_ext, read) = run_all6_window_case(&frames, 4, 1 << 24);

        assert!(
            read > 0,
            "4-thread All-6 stream with ReplayWindow must read frames in AsyncWindowReplay"
        );
        assert!(
            !async_ext,
            "4-thread async window should settle both closed and open stretches in memory"
        );
        assert_eq!(
            async_got, expected,
            "4-thread async window must match single-frame direct analysis"
        );
        assert!(
            expected_edges.is_subset(&async_caps),
            "async replay captures {async_caps:?} must cover the first and the last frame of each pattern failure {expected_edges:?}"
        );
    }

    #[test]
    fn async_window_replay_under_eviction_preserves_captures_and_exactness() {
        // 560 frames exceed the 224-frame near_eviction threshold and 256-frame cap, exercising
        // roll_phase_core, eviction_guard_oldest backpressure, and snapshot-first ReplayCapture
        // lookup when window.pictures evicts frames during background replay.
        let frames: Vec<Frame> = (0..560_i64)
            .map(|pts| {
                let striped = (8..52).contains(&pts)
                    || (130..180).contains(&pts)
                    || (490..536).contains(&pts);
                let offset = u8::try_from((pts % 7) * 6).expect("small offset");
                make_pattern_yuv8_frame(128, 64, pts, 24, striped, offset)
            })
            .collect();
        let format = *frames[0].format();
        let mut direct =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("direct analyzer");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");
        let expected_edges = expected_pattern_edges(&expected);
        assert!(
            expected_edges.len() >= 6,
            "eviction fixture must trigger pattern failures across all 3 bursts: {expected_edges:?}"
        );

        // 1. 256-frame window cap eviction (> 224 frames triggers near_eviction + roll_phase).
        let (async_got, async_caps, async_ext, read) = run_all6_window_case(&frames, 4, 1 << 24);
        assert!(
            read > 0,
            "256-frame eviction run must use AsyncWindowReplay"
        );
        assert_eq!(async_got, expected);
        assert!(
            !async_ext,
            "in-memory replay window should settle all stretches in memory"
        );
        assert!(
            expected_edges.is_subset(&async_caps),
            "eviction captures {async_caps:?} must cover the first and the last frame of each pattern failure {expected_edges:?}"
        );

        // 2. Tight byte budget forcing frequent eviction backpressure during async replay.
        let approx_frame_bytes = 128 * 64 * 3 / 2 + 128;
        let tight_budget = 96 * approx_frame_bytes;
        let (tight_got, tight_caps, tight_ext, tight_read) =
            run_all6_window_case(&frames, 4, tight_budget);
        assert!(
            tight_read > 0,
            "tight-budget eviction run must use AsyncWindowReplay"
        );
        assert_eq!(
            tight_got, expected,
            "tight-budget async window replay must match direct exact analysis"
        );
        assert!(
            !tight_ext,
            "tight-budget window should settle all stretches in memory"
        );
        assert!(
            expected_edges.is_subset(&tight_caps),
            "tight-budget captures {tight_caps:?} must cover the first and the last frame of each pattern failure {expected_edges:?}"
        );

        // 3. Replay starts one frame before a stretch, so a window of one frame never holds its
        // start. The analyzer then needs external replay and must still give the same result.
        // The CLI's `stills.rs` takes the pictures of such bursts, so captures are not checked.
        let (evicted_got, _, evicted_ext, _) = run_all6_window_case(&frames, 4, approx_frame_bytes);
        assert!(
            evicted_ext,
            "a one-frame window must leave the bursts to external replay"
        );
        assert_eq!(
            evicted_got, expected,
            "external replay after eviction must match direct exact analysis"
        );
    }

    #[test]
    fn a_failure_behind_a_long_stretch_hands_out_its_first_and_its_last_frame() {
        // The replay from memory leaves a stretch of more than 128 frames for later and goes on
        // with the next one. Its results then wait until the long stretch is measured, when its
        // frames have left the memory. This run replays the long stretch without pictures.
        let frames: Vec<Frame> = (0..360_i64)
            .map(|pts| {
                let striped = (8..200).contains(&pts) || (260..304).contains(&pts);
                let offset = u8::try_from((pts % 5) * 8).expect("small offset");
                make_pattern_yuv8_frame(128, 64, pts, 24, striped, offset)
            })
            .collect();
        let format = *frames[0].format();
        let mut direct =
            Analyzer::new(&RULE_SETS, ViewingCondition::Default, format).expect("direct analyzer");
        for frame in &frames {
            direct.push(frame).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");
        let later = expected_pattern_edges(&expected).split_off(&250);
        assert!(later.len() >= 2, "the second stretch must fail: {later:?}");

        let (got, handed_out, external, _) = run_all6_window_case(&frames, 4, 1 << 24);

        assert_eq!(got, expected);
        assert!(external, "the long stretch must be left for later");
        assert!(
            later.is_subset(&handed_out),
            "failures at {later:?}, frames handed out {handed_out:?}"
        );
    }

    fn clean_panning_yuv8_frames(count: usize, width: usize, height: usize) -> Vec<Frame> {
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
        let time_base = TimeBase::new(1, 25).expect("25 fps");
        (0..count)
            .map(|idx| {
                let shift = idx * 2;
                let y = (0..height)
                    .flat_map(|row| {
                        (0..width).map(move |col| {
                            u8::try_from(52 + ((row + (col + shift) / 4) % 96)).expect("luma")
                        })
                    })
                    .collect();
                Frame::new(
                    format,
                    Timestamp {
                        pts: i64::try_from(idx).expect("pts"),
                        time_base,
                    },
                    Pixels::PlanarYCbCr8 {
                        y,
                        cb: vec![120_u8; (width / 2) * (height / 2)],
                        cr: vec![136_u8; (width / 2) * (height / 2)],
                        subsampling: ChromaSubsampling::Cs420,
                    },
                )
                .expect("valid 8-bit 4:2:0 frame")
            })
            .collect()
    }

    /// 60 frames of the picture `other`, 64 rows high. Five sixteenths of the width take the
    /// colour `lit` and go back at every third frame, and move 4 columns a frame. The colours are
    /// (Y, Cb, Cr).
    fn moving_flash_yuv8_frames(width: usize, [lit, other]: [[u8; 3]; 2]) -> Vec<Frame> {
        let height = 64_usize;
        let object = width * 5 / 16;
        let still = clean_panning_yuv8_frames(60, width, height);
        still
            .iter()
            .enumerate()
            .map(|(index, frame)| {
                let shown = index.clamp(10, 40) / 3 % 2 == 0;
                let plane = |component: usize, step: usize| {
                    (0..width / step * (height / step))
                        .map(|sample| {
                            let column = sample % (width / step) * step;
                            let along = (column + 2 * width - index * 4) % width;
                            let colour = if shown && along < object { lit } else { other };
                            colour[component]
                        })
                        .collect()
                };
                let pixels = Pixels::PlanarYCbCr8 {
                    y: plane(0, 1),
                    cb: plane(1, 2),
                    cr: plane(2, 2),
                    subsampling: ChromaSubsampling::Cs420,
                };
                Frame::new(*frame.format(), frame.timestamp(), pixels).expect("a valid frame")
            })
            .collect()
    }

    /// Each frame of a batch has to reach the counts of flashes that move, not only the last one.
    /// A width of whole words of 64 pixels takes the other of the two ways through a band.
    #[test]
    fn a_flash_that_moves_fails_ofcom_in_batches_as_in_single_frames() {
        let light = (FlashKind::Luminance, [[200, 120, 136], [40, 120, 136]]);
        // A saturated red and the grey of its luminance.
        let red = (FlashKind::Red, [[63, 102, 240], [131, 128, 130]]);
        for (width, (kind, colours)) in [(160, light), (128, light), (160, red), (128, red)] {
            let frames = moving_flash_yuv8_frames(width, colours);
            let format = *frames[0].format();
            let condition = ViewingCondition::Default;
            let mut direct = Analyzer::new(&[OFCOM_ANNEX_1], condition, format).expect("direct");
            for frame in &frames {
                direct.push(frame).expect("direct push");
            }
            let direct = direct.finish().expect("direct finish");

            let threads = NonZeroUsize::new(4).expect("4 threads");
            let mut parallel =
                ParallelAnalyzer::new(&[OFCOM_ANNEX_1], condition, format, threads, true, 1 << 22)
                    .expect("parallel analyzer");
            parallel.set_queue_capacity(32);
            parallel
                .feed(|offer| {
                    for (index, frame) in frames.iter().enumerate() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        offer(frame.clone(), next).expect("frame accepted");
                    }
                })
                .expect("feed");
            assert!(parallel.primary_mut().max_committed_band_batch > 1);
            assert_eq!(
                parallel.primary_mut().used_soa_bits_band_batch,
                width.is_multiple_of(64)
            );
            parallel.replay_recent(None, |_, _| {});
            for (first, last) in parallel.replay_stretches(None) {
                for position in first..=last {
                    let index = usize::try_from(position).expect("a position");
                    parallel.replay(position, &frames[index]);
                }
            }
            let batched = parallel.finish(None).expect("finish").expect("resolved");

            let found: Vec<_> = direct.results[0]
                .failures
                .iter()
                .map(|failure| (failure.kind, failure.limit))
                .collect();
            assert_eq!(found, [(kind, crate::analysis::Limit::MovingFlashes)]);
            assert_eq!(batched, direct);
        }
    }

    /// Guards ADR 0398, ADR 0402 and ADR 0403 on the 25 fps 8-bit SDR BT.709 Ofcom-only fast path:
    /// production `ParallelAnalyzer::feed` must commit full 7-frame band batches, keep deferred
    /// `LazyRedShare` whole-frame certification active, and avoid spurious pattern replay on clean
    /// motion.
    #[test]
    fn ofcom_25fps_yuv8_fast_path_plans_full_batch_and_avoids_replay() {
        let (width, height) = (128_usize, 64_usize);
        // Fixed literal length: 3 opening frames + two full 7-frame batches + 1 trailing frame.
        let frames = clean_panning_yuv8_frames(18, width, height);
        let format = *frames[0].format();

        let mut parallel = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            format,
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            0,
        )
        .expect("parallel analyzer");
        parallel.set_queue_capacity(32);
        parallel
            .feed(|offer| {
                for (i, frame) in frames.iter().enumerate() {
                    offer(frame.clone(), frames.get(i + 1).map(Frame::timestamp))
                        .expect("frame accepted");
                }
            })
            .expect("feed");
        let primary = parallel.primary_mut();
        assert_eq!(
            primary.max_committed_band_batch, 7,
            "production ParallelAnalyzer::feed must commit full 7-frame Ofcom batches (ADR 0398)"
        );
        let lazy = primary
            .lazy_red_share
            .as_ref()
            .expect("Ofcom fast path must keep LazyRedShare active (ADR 0403)");
        assert!(
            matches!(
                &primary.red_detections[lazy.red_detection].gradual,
                Some(super::GradualRed::RedShare {
                    states: crate::flash::red::ShareStates::Empty,
                    ..
                })
            ),
            "non-red Ofcom stream must keep deferred RedShare unallocated in Pass 1"
        );
        assert!(
            parallel.replay_stretches(None).is_empty(),
            "clean 25 fps panning stream must certify without spurious pattern replay (ADR 0402)"
        );
        let _ = parallel.finish(None).expect("finish").expect("resolved");
    }

    #[test]
    fn a_batch_holds_no_more_frames_than_the_options_allow() {
        let frames = clean_panning_yuv8_frames(30, 128, 64);
        let format = *frames[0].format();
        // A queue shorter than a batch and a number below the smallest one are allowed too.
        for (rule_sets, most, queue) in [
            (&RULE_SETS[..], 4, 8),
            (&[OFCOM_ANNEX_1][..], 4, 8),
            (&RULE_SETS[..], 4, 1),
            (&RULE_SETS[..], 0, 0),
        ] {
            let mut plain = Analyzer::new(rule_sets, ViewingCondition::Default, format)
                .expect("an analysis one frame at a time");
            for frame in &frames {
                plain.push(frame).expect("frames in order");
            }
            let options = ParallelOptions {
                threads: NonZeroUsize::new(4).expect("4 threads"),
                pattern_bounds: true,
                queue_capacity: 64,
                pattern_queue: Some(queue),
                batch_frames: Some(most),
                ..ParallelOptions::default()
            };
            let mut parallel = ParallelAnalyzer::with_options(
                rule_sets,
                ViewingCondition::Default,
                format,
                options,
            )
            .expect("an analysis in batches");
            assert_eq!(parallel.pattern_queue(), queue.max(1));
            parallel
                .feed(|offer| {
                    for (i, frame) in frames.iter().enumerate() {
                        offer(frame.clone(), frames.get(i + 1).map(Frame::timestamp))
                            .expect("frame accepted");
                    }
                })
                .expect("feed");
            let primary = parallel.primary_mut();
            let longest = primary
                .max_committed_all6_batch
                .max(primary.max_committed_band_batch);
            assert_eq!(longest, most.max(1), "{} rule sets", rule_sets.len());
            assert_eq!(parallel.replay_stretches(None), [] as [(u64, u64); 0]);
            let analysis = parallel.finish(None).expect("finish").expect("resolved");
            assert_eq!(analysis, plain.finish().expect("frames"));
        }
    }

    #[test]
    fn batch_soa_bits_ofcom_matches_single_frame_bit_exact() {
        use crate::analysis::ParallelAnalyzer;
        use crate::rule_set::OFCOM_ANNEX_1;

        let width = 128_u32;
        let height = 32_u32;
        let mut frames = Vec::with_capacity(28);
        for i in 0..28_i64 {
            let (top, bot) = match i {
                0..=3 => ([40, 128, 128], [40, 128, 128]),
                4..=15 => {
                    if i % 2 == 0 {
                        ([230, 128, 128], [63, 102, 240])
                    } else {
                        ([20, 128, 128], [20, 128, 128])
                    }
                }
                16..=20 => ([120, 118, 140], [120, 118, 140]),
                _ => (
                    [80 + u8::try_from(i).unwrap() * 3, 120, 136],
                    [64, 128, 128],
                ),
            };
            frames.push(make_yuv8_frame(width, height, i, 25, top, bot));
        }

        let mut direct = Analyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            *frames[0].format(),
        )
        .expect("direct analyzer")
        .map_flashes();
        for f in &frames {
            direct.push(f).expect("direct push");
        }
        let expected = direct.finish().expect("direct finish");

        let mut parallel = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            0,
        )
        .expect("parallel analyzer")
        .map_flashes();
        parallel
            .feed(|offer| {
                for (i, frame) in frames.iter().enumerate() {
                    offer(frame.clone(), frames.get(i + 1).map(Frame::timestamp))
                        .expect("frame accepted");
                }
            })
            .expect("feed");
        assert!(
            parallel.primary_mut().max_committed_band_batch >= 2,
            "Ofcom SoA bitset batch must commit multi-frame batches"
        );
        assert!(
            parallel.primary_mut().used_soa_bits_band_batch,
            "Ofcom 8-bit 64px-aligned batch must execute the SoA + compact-bitset fast path"
        );
        for (first, last) in parallel.replay_stretches(None) {
            for pos in first..=last {
                parallel.replay(pos, &frames[usize::try_from(pos).unwrap()]);
            }
        }
        let actual = parallel.finish(None).expect("finish").expect("resolved");
        assert!(expected.results[0].flash_map.is_some());
        let highest = expected.results[0]
            .failures
            .iter()
            .map(|failure| failure.transitions);
        assert!(
            highest.max() > Some(OFCOM_ANNEX_1.luminance_flash.transition_limit() + 1),
            "the clip must go further over the limit than the rings count"
        );
        assert_eq!(actual, expected);
    }

    /// One rule set's result for `frames`, one frame at a time.
    fn one_at_a_time(rule_set: &RuleSet, frames: &[Frame]) -> Analysis {
        let format = *frames[0].format();
        let mut analyzer = Analyzer::new(
            core::slice::from_ref(rule_set),
            ViewingCondition::Default,
            format,
        )
        .expect("content the rule set measures")
        .map_flashes();
        for frame in frames {
            analyzer.push(frame).expect("frames in order");
        }
        analyzer.finish().expect("frames")
    }

    /// One rule set's result for `frames` in batches, which arrive in `ranges`, whether a batch
    /// took the loop on compact bits, and the frames of the longest batch. There is no result when
    /// the frames have to be analysed again one at a time.
    fn in_batches(
        rule_set: &RuleSet,
        frames: &[Frame],
        ranges: &[std::ops::Range<usize>],
    ) -> (Option<Analysis>, bool, usize) {
        let mut analyzer = ParallelAnalyzer::new(
            core::slice::from_ref(rule_set),
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 22,
        )
        .expect("content the rule set measures")
        .map_flashes();
        analyzer.set_queue_capacity(64);
        for range in ranges {
            analyzer
                .feed(|offer| {
                    for index in range.clone() {
                        let next = frames.get(index + 1).map(Frame::timestamp);
                        offer(frames[index].clone(), next).expect("frames in order");
                    }
                })
                .expect("a feed");
        }
        let compact = analyzer.primary_mut().used_soa_bits_band_batch;
        let longest = analyzer.primary_mut().max_committed_band_batch;
        for (first, last) in analyzer.replay_stretches(None) {
            for position in first..=last {
                analyzer.replay(position, &frames[usize::try_from(position).unwrap()]);
            }
        }
        (analyzer.finish(None).expect("frames"), compact, longest)
    }

    #[test]
    fn a_batch_of_compact_bits_reports_the_luminances_of_a_red_change() {
        // The full red and the grey are about as bright, so only the red limit is broken.
        const RED: [u8; 3] = [63, 102, 240];
        const GREY: [u8; 3] = [131, 128, 128];
        let frames: Vec<Frame> = (0..40_i64)
            .map(|i| {
                let changes = (4..24).contains(&i) && i % 2 == 0;
                let bottom = if changes { RED } else { GREY };
                make_yuv8_frame(128, 32, i, 25, GREY, bottom)
            })
            .collect();
        let (result, compact, _) =
            in_batches(&OFCOM_ANNEX_1, &frames, std::slice::from_ref(&(0..40)));
        assert!(compact);
        let result = result.expect("a result");
        let failures = &result.results[0].failures;
        assert_eq!(failures.len(), 1);
        assert!(
            matches!(
                failures[0].red_transition,
                Some(RedTransition::Measured { .. })
            ),
            "{:?}",
            failures[0].red_transition
        );
        assert_eq!(result, one_at_a_time(&OFCOM_ANNEX_1, &frames));
    }

    /// Two colours flash red in 11 of 40 bands, over the limit of a quarter, with seven
    /// transitions. Four of the other bands go through four colours in the same frames, so in the
    /// frames of the yellow only the unbroken reading has a transition there. These bands lie
    /// between and below the others, and a batch that mixes up the lists of its bands loses
    /// transitions of the bands with two colours in both readings.
    #[test]
    fn a_batch_keeps_the_red_changes_between_bands_the_unbroken_reading_changes() {
        const RED: [u8; 3] = [63, 102, 240];
        const GREY: [u8; 3] = [131, 128, 128];
        const FOUR: [[u8; 3]; 4] = [
            [68, 142, 236],
            [78, 211, 230],
            [120, 71, 203],
            [130, 65, 134],
        ];
        const BAND: u32 = 16;
        for held in 4..24 {
            let frames: Vec<Frame> = core::iter::repeat_n(0, held)
                .chain(0..16)
                .chain(core::iter::repeat_n(15, 20))
                .zip(0..)
                .map(|(step, pts)| {
                    let four = FOUR[step % 4];
                    let two = if step % 4 == 3 { GREY } else { RED };
                    let stripes = [(5, two), (3, four), (6, two), (1, four), (25, GREY)];
                    let stripes = stripes.map(|(bands, colour)| (bands * BAND, colour));
                    make_yuv8_stripes(128, pts, 25, &stripes)
                })
                .collect();
            let expected = one_at_a_time(&ITU_R_BT1702_3, &frames);
            assert_eq!(expected.results[0].failures.len(), 1, "{held}");
            let all = 0..frames.len();
            let (result, _, longest) =
                in_batches(&ITU_R_BT1702_3, &frames, core::slice::from_ref(&all));
            assert!(longest > 4, "the longest batch has {longest} frames");
            assert_eq!(result.expect("a result"), expected, "{held}");
        }
    }

    const DARK: [u8; 3] = [81, 120, 136];
    const LIGHT: [u8; 3] = [235, 120, 136];

    /// 75 frames, 64 pixels high, with two patches that change every other frame. They have a slight
    /// tint, because pictures without any colour are analysed one by one.
    /// The first patch flashes in frames `4..34` and the second in frames `9..40`, over `columns` of
    /// 24 rows. The colours are those of the frame and what the first and the second patch change to.
    fn small_flashing_frames(
        width: u32,
        columns: std::ops::Range<usize>,
        [ground, first, second]: [[u8; 3]; 3],
        rate: u32,
    ) -> Vec<Frame> {
        let still = make_yuv8_frame(width, 64, 0, rate, ground, ground);
        let width = width as usize;
        (0..75_usize)
            .map(|index| {
                let mut y = vec![ground[0]; width * 64];
                let mut cb = vec![ground[1]; width / 2 * 32];
                let mut cr = vec![ground[2]; width / 2 * 32];
                let mut change = |rows: std::ops::Range<usize>,
                                  columns: &std::ops::Range<usize>,
                                  [luma, blue, red]: [u8; 3]| {
                    for row in rows {
                        y[row * width..][columns.clone()].fill(luma);
                        let halves = columns.start / 2..columns.end / 2;
                        cb[row / 2 * (width / 2)..][halves.clone()].fill(blue);
                        cr[row / 2 * (width / 2)..][halves].fill(red);
                    }
                };
                if index % 4 < 2 && (4..34).contains(&index) {
                    change(2..22, &(4..28), first);
                }
                if index % 4 < 2 && (9..40).contains(&index) {
                    change(40..64, &columns, second);
                }
                Frame::new(
                    *still.format(),
                    Timestamp {
                        pts: i64::try_from(index).expect("a small index"),
                        ..still.timestamp()
                    },
                    Pixels::PlanarYCbCr8 {
                        y,
                        cb,
                        cr,
                        subsampling: ChromaSubsampling::Cs420,
                    },
                )
                .expect("a frame of 8 bits")
            })
            .collect()
    }

    /// The flashing covers enough of the view for the warning of a flash that is large in the
    /// view, and too little for a failure. Only a failure needs the end of a batch.
    #[test]
    fn a_flash_that_can_only_draw_a_warning_stays_in_its_batch() {
        // Only the first three frames are analysed one by one. In a picture whose width is no
        // multiple of 64, so are all from the batch on in which a counting window would be longer
        // than 26 frames.
        for (width, rate, least) in [(128, 25, 72), (100, 25, 72), (128, 30, 72), (100, 30, 18)] {
            let frames = small_flashing_frames(width, 70..86, [DARK, LIGHT, LIGHT], rate);
            let expected = one_at_a_time(&OFCOM_ANNEX_1, &frames);
            let result = &expected.results[0];
            assert_eq!(result.verdict, Verdict::Pass);
            let large: Vec<_> = result
                .warnings
                .iter()
                .filter(|warning| warning.kind == WarningKind::LargeInView)
                .collect();
            assert_eq!(large.len(), 1);
            assert_eq!(large[0].area_pixels, 20 * 24 + 24 * 16);
            assert!(large[0].end.frame > large[0].start.frame + 14);
            // This end lies in a batch too, with frames after it.
            assert!(large[0].end.frame < 66);

            let mut analyzer = ofcom_batches(&frames);
            let batched = analyzer.primary_mut().frames_in_batches;
            assert!(
                batched >= least,
                "{batched} frames in batches at {rate} a second"
            );
            assert_eq!(replayed(analyzer, &frames), Some(expected));
        }
    }

    /// The red is about as bright as the ground, so only the red flash can draw the warning. The
    /// first patch does not change.
    #[test]
    fn a_red_flash_that_can_only_draw_a_warning_stays_in_its_batch() {
        for width in [128, 100] {
            let ground = [131, 120, 136];
            let frames = small_flashing_frames(width, 70..86, [ground, ground, [63, 102, 240]], 25);
            let expected = one_at_a_time(&OFCOM_ANNEX_1, &frames);
            let result = &expected.results[0];
            assert_eq!(result.verdict, Verdict::Pass);
            let large: Vec<_> = result
                .warnings
                .iter()
                .filter(|warning| warning.kind == WarningKind::LargeInView)
                .map(|warning| (warning.clause, warning.area_pixels))
                .collect();
            assert_eq!(large, [(OFCOM_ANNEX_1.red_flash.clause, 24 * 16)]);

            let mut analyzer = ofcom_batches(&frames);
            let batched = analyzer.primary_mut().frames_in_batches;
            assert!(batched >= 72, "{batched} frames in batches");
            assert_eq!(replayed(analyzer, &frames), Some(expected));
        }
    }

    /// The second patch is so large that the flashing breaks the area limit.
    #[test]
    fn a_flash_over_the_area_limit_after_a_warning_is_reported_from_its_first_frame() {
        for rate in [25, 30] {
            let frames = small_flashing_frames(128, 40..128, [DARK, LIGHT, LIGHT], rate);
            for clip in [&frames[..], &frames[..24]] {
                let expected = one_at_a_time(&OFCOM_ANNEX_1, clip);
                assert_eq!(expected.results[0].verdict, Verdict::Fail);
                let mut analyzer = ofcom_batches(clip);
                assert!(analyzer.primary_mut().frames_in_batches > 0);
                assert_eq!(replayed(analyzer, clip), Some(expected));
            }
        }
    }

    /// Ofcom's analysis of `frames`, fed at once to four threads.
    fn ofcom_batches(frames: &[Frame]) -> ParallelAnalyzer {
        let mut analyzer = ParallelAnalyzer::new(
            &[OFCOM_ANNEX_1],
            ViewingCondition::Default,
            *frames[0].format(),
            NonZeroUsize::new(4).expect("4 threads"),
            true,
            1 << 22,
        )
        .expect("content Ofcom measures")
        .map_flashes();
        analyzer.set_queue_capacity(64);
        analyzer
            .feed(|offer| {
                for (index, frame) in frames.iter().enumerate() {
                    let next = frames.get(index + 1).map(Frame::timestamp);
                    offer(frame.clone(), next).expect("frames in order");
                }
            })
            .expect("a feed");
        analyzer
    }

    /// The result of `analyzer` after it has seen the frames again that it asks for.
    fn replayed(mut analyzer: ParallelAnalyzer, frames: &[Frame]) -> Option<Analysis> {
        for (first, last) in analyzer.replay_stretches(None) {
            for position in first..=last {
                analyzer.replay(position, &frames[usize::try_from(position).unwrap()]);
            }
        }
        analyzer.finish(None).expect("frames")
    }

    /// Compares Ofcom's result in batches with the one of one frame at a time, and gives how many
    /// of the compared clips took the loop on compact bits.
    fn compact_clips(seeds: std::ops::Range<u64>, clip: impl Fn(u64) -> Clip) -> usize {
        seeds
            .filter(|&seed| {
                let clip = clip(seed);
                let (result, compact, _) = in_batches(&OFCOM_ANNEX_1, &clip.frames, &clip.ranges);
                let Some(result) = result else {
                    return false;
                };
                assert_eq!(
                    result,
                    one_at_a_time(&OFCOM_ANNEX_1, &clip.frames),
                    "{}",
                    clip.name
                );
                compact
            })
            .count()
    }

    #[test]
    fn random_quick_flashes_take_the_loop_on_compact_bits() {
        let compact = compact_clips(1..41, |seed| varied::quick(seed, 100));
        assert!(compact >= 30, "{compact} of 40 clips");
    }

    /// Small flashes in grey and in colours at 24 to 30 frames a second, where a counting window has
    /// up to 30 frames, give the result of single frames.
    #[test]
    fn small_flashes_at_random_give_the_result_of_single_frames_at_each_length_of_the_window() {
        for seed in 1..25_usize {
            let rate = [24, 25, 28, 30][seed % 4];
            let from = seed * 5 % 60;
            let colours = [
                [DARK, LIGHT, LIGHT],
                [[131, 120, 136], [63, 102, 240], [63, 102, 240]],
                [[131, 120, 136], [200, 120, 136], [63, 102, 240]],
            ][seed % 3];
            for width in [128, 192] {
                let frames = small_flashing_frames(width, from..from + 8 + seed, colours, rate);
                let expected = one_at_a_time(&OFCOM_ANNEX_1, &frames);
                let (whole, split) = (0..75, [0..33, 33..41, 41..42, 42..75]);
                for parts in [std::slice::from_ref(&whole), &split] {
                    let (result, compact, _) = in_batches(&OFCOM_ANNEX_1, &frames, parts);
                    assert!(compact, "seed {seed}, width {width}");
                    assert_eq!(result, Some(expected.clone()), "seed {seed}, width {width}");
                }
            }
        }
    }

    /// At 30 frames a second the counts change to bit slices, and they stay in them when the video
    /// goes on at 25. A failure reads the runs of single pixels, which bit slices don't give.
    ///
    /// The flashing changes in every frame, so the first frame that can fail does. It begins at
    /// eight places, because a batch has up to seven frames.
    #[test]
    fn a_failure_after_the_frame_rate_has_fallen_gives_the_result_of_single_frames() {
        let time_base = TimeBase::new(1, 150).expect("a time base");
        let red = [[131, 120, 136], [131, 120, 136], [63, 102, 240]];
        for colours in [[DARK, LIGHT, LIGHT], red] {
            // Frame 0 is still, and both patches show their other colour in frame 9.
            let shown = small_flashing_frames(128, 0..128, colours, 25);
            for from in 75..83 {
                let frames: Vec<Frame> = (0..110)
                    .map(|index| {
                        let flashes = index >= from && (index - from) % 2 == 0;
                        let of = &shown[if flashes { 9 } else { 0 }];
                        let quick = i64::from(index.min(45));
                        let timestamp = Timestamp {
                            pts: 5 * quick + 6 * (i64::from(index) - quick),
                            time_base,
                        };
                        Frame::new(*of.format(), timestamp, of.pixels().clone()).expect("a frame")
                    })
                    .collect();
                let expected = one_at_a_time(&OFCOM_ANNEX_1, &frames);
                assert_eq!(expected.results[0].verdict, Verdict::Fail);
                let mut analyzer = ofcom_batches(&frames);
                let batched = analyzer.primary_mut().frames_in_batches;
                assert!(batched >= 70, "{batched} frames in batches");
                let found = replayed(analyzer, &frames);
                assert_eq!(found, Some(expected), "flashes from frame {from} on");
            }
        }
    }

    /// A name and the clip of a seed.
    type Kind = (&'static str, fn(u64) -> Clip);

    /// Reads `SEIZURECHECK_SEEDS`, such as `5000..6000`.
    #[test]
    #[ignore = "counts the clips of each kind that take the loop on compact bits"]
    fn how_many_random_clips_take_the_loop_on_compact_bits() {
        let seeds = scenes::seeds(1_000..1_100);
        let kinds: [Kind; 5] = [
            ("scenes", |seed| scenes::clip(seed, 300)),
            ("varied", |seed| varied::clip(seed, 250)),
            ("moving", |seed| varied::moving(seed, 200)),
            ("quick", |seed| varied::quick(seed, 300)),
            ("around a limit", varied::around_a_limit),
        ];
        std::thread::scope(|scope| {
            for (kind, clip) in kinds {
                let seeds = seeds.clone();
                scope.spawn(move || {
                    let clips = seeds.end - seeds.start;
                    println!("{kind}: {} of {clips} clips", compact_clips(seeds, clip));
                });
            }
        });
    }
}
