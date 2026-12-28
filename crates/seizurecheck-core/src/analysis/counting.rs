//! Admission and counting: the stage that admits a frame's transitions under an admission
//! rule and counts the runs of each pixel, how the analysis sets one up and runs it for a
//! frame, and the counted frame as the rule sets read it.

use std::sync::Arc;

use crate::bands::Bands;
use crate::flash::admission::{
    FinePatternFilter, FrameSize, PackedBandBits, Scratch, SynchronyGate,
};
use crate::flash::balance::{BalancedTransitions, Boxes};
use crate::flash::clock::{Clock, Edge, FrameNumber};
use crate::flash::counting::tally::{CountFound, Parent, PixelsPerCount, RunTally};
use crate::flash::counting::{
    Bounds, Counter, EdgeAllowance, FlashArea, PACING_FRAMES, RunReadings, WindowBandCheck,
    WithRuns,
};
use crate::flash::detection::{Direction, pack_bools_into_bits};
use crate::flash::extended::BoundsNeeded;
use crate::flash::map::Tally;
use crate::flash::window::CoarseTiles;
use crate::frame::FrameFormat;
use crate::rule_set::{
    Admission, AreaLimit, AreaTest, COUNTING_WINDOW, Comparison, FlashKind, FlashRule, Interval,
    LuminanceTransition, Region,
};
use crate::viewing_condition::{ViewingCondition, Window};

use super::Analyzer;
use super::red_cohorts;
use super::result::FrameTime;
use super::rule_state::{frame_pixels, runs_at, runs_over};
use super::spans::Gate;
use super::stages::{
    Detection, DetectionStage, FrameTransitions, PhotometryStage, RedDetectionStage, detection_for,
};

/// The limit in [`CountingStage::area_checks`] of an area that is broken by
/// more pixels than its region has.
const EVERY_PIXEL: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 1,
    denominator: 1,
    comparison: Comparison::MoreThan,
};

/// The frame a counting stage counts next, under an admission rule that
/// decides a frame as it arrives.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    number: FrameNumber,
    arrival: Arrival,
    /// Whether the frame has a transition, which the stage's `admitted`
    /// then holds.
    has_transitions: bool,
}

/// What the counting stage needs to know about a frame. It travels with the
/// frame while the synchrony gate holds the frame back.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arrival {
    pub(super) at: FrameTime,
    /// The oldest frame inside the counting window that ends at this frame.
    pub(super) window_from: FrameNumber,
    /// The oldest frame within the merge interval before this frame, when
    /// the stage merges fast flashes.
    pub(super) merge_from: Option<FrameNumber>,
}

/// An admission rule in pixels of the frame. Two rule sets share a counting
/// stage only when theirs are equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AdmissionRule {
    All,
    FinePattern(FinePatternFilter),
    SynchronyGate {
        within: Interval,
        window: Window,
        limit: AreaLimit,
    },
}

impl AdmissionRule {
    /// The admission rule of `rule` for frames of `format` under
    /// `viewing_condition`, measured in `window`, or on the whole frame.
    pub(super) fn of(
        rule: &FlashRule,
        viewing_condition: ViewingCondition,
        format: &FrameFormat,
        window: Option<Window>,
    ) -> Self {
        match rule.admission {
            Admission::All => Self::All,
            Admission::FinePattern(test) => {
                let pixels = |angle| {
                    viewing_condition.pixels_of_angle(
                        angle,
                        test.field_width_css_pixels,
                        test.field_width_per_distance,
                        format.width,
                        format.height,
                    )
                };
                // The smallest square that is not fine has the angle rounded
                // up to whole pixels. The balance box is rounded down and
                // holds at least two pixels a side, so that it can hold both
                // directions.
                let (_, block) = pixels(test.coarse_from);
                let (balance_box, _) = pixels(test.balance_box);
                Self::FinePattern(FinePatternFilter {
                    block,
                    balance_box: balance_box.max(2),
                    balance: test.balance,
                })
            }
            Admission::SynchronyGate(within) => Self::SynchronyGate {
                within,
                // On the whole frame the gate has one window, the frame.
                window: window.unwrap_or_else(|| Window::whole(format.width, format.height)),
                limit: rule.area,
            },
        }
    }

    /// The span of time the rule asks the clock about, when it has one.
    fn interval(self) -> Option<Interval> {
        match self {
            Self::All | Self::FinePattern(_) => None,
            Self::SynchronyGate { within, .. } => Some(within),
        }
    }
}

/// The window `limit` uses on frames of `format`, or `None` for the
/// whole frame.
pub(super) fn window_of(
    limit: &AreaLimit,
    viewing_condition: ViewingCondition,
    format: &FrameFormat,
) -> Option<Window> {
    match limit.region {
        Region::WholeFrame => None,
        Region::Window {
            width,
            height,
            stated,
            ..
        } => Some(
            viewing_condition
                .field(width, height, stated, format.width, format.height)
                .window_for(limit),
        ),
    }
}

/// The windows of the other fields of `limit` on frames of `format`, each with
/// the viewing condition it belongs to, whose distance also sizes the angles
/// of the state that measures in it. [`AreaLimit::other_fields`] says which
/// fields those are.
pub(super) fn other_windows_of(
    limit: &AreaLimit,
    viewing_condition: ViewingCondition,
    format: &FrameFormat,
) -> Vec<(Window, ViewingCondition)> {
    let Region::Window { width, height, .. } = limit.region else {
        return Vec::new();
    };
    limit
        .other_fields(viewing_condition)
        .into_iter()
        .map(|(field, seen_in)| {
            let field = seen_in.field(width, height, field, format.width, format.height);
            (field.window_for(limit), seen_in)
        })
        .collect()
}

/// The state an admission rule keeps between frames.
#[derive(Clone, Debug)]
enum Admitter {
    All,
    FinePattern {
        filter: FinePatternFilter,
        /// Whether the filter dropped any transition so far.
        dropped: bool,
    },
    SynchronyGate(SynchronyGate<Arrival>),
}

/// A frame whose runs a counting stage has counted.
#[derive(Clone, Copy, Debug)]
pub(super) struct Counted {
    pub(super) number: FrameNumber,
    pub(super) arrival: Arrival,
    /// Whether the frame has an admitted transition, which the stage's
    /// `admitted` then holds.
    pub(super) has_transitions: bool,
    /// The pixels with more runs than the stage's transition limit.
    pub(super) area: FlashArea,
}

/// The run rings for one kind of transition, transition limit, ring size,
/// merge rule and admission rule.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent per-stage fast-path flags for admission borrowing, transition presence, and bounds deferral"
)]
#[derive(Debug)]
pub(super) struct CountingStage {
    pub(super) detection: Detection,
    pub(super) transition_limit: u32,
    /// Every transition limit a rule set counting here asks the rings about:
    /// the transition limit itself, and the one of a relaxed tier. Sorted,
    /// each once.
    limits: Vec<u32>,
    /// The allowances for leading edges far enough apart that a rule set
    /// counting here reads leniently, when one does.
    leading_edges: Option<EdgeAllowance>,
    pub(super) merge_interval: Option<Interval>,
    pub(super) admission: AdmissionRule,
    admitter: Admitter,
    /// The admitted transitions of the frame that is counted next.
    pub(super) admitted: Vec<Option<Direction>>,
    /// For [`Admitter::FinePattern`], true when the current frame had no balanced
    /// pixels so `admitted_slice` borrows directly from the detection stage.
    admitted_from_detection: bool,
    /// The frame that is counted next, under an admission rule that decides
    /// a frame as it arrives.
    waiting: Option<Waiting>,
    /// Whether the newest frame offered has a transition and the admission
    /// rule decides it as it arrives, so that `admitted_slice` holds its
    /// admitted transitions.
    offered_transitions: bool,
    pub(super) counter: Counter,
    /// The real run counts, kept while a rule set's count is near its limit.
    pub(super) run_tally: RunTally,
    /// Frame number already recorded into `counter` during `measure_and_detect_fused`.
    pub(super) fused_recorded_frame: Option<FrameNumber>,
    measurements: Measurements,
    /// `(area_limit, region_pixels)` for every `AreaTest::FlashArea` rule reading
    /// this stage; used to skip computing `FlashArea::bounds` when the exact O(1)
    /// active pixel count cannot exceed any rule's area threshold.
    pub(super) area_checks: Vec<(AreaLimit, u64)>,
    /// True when any rule reading this stage uses `AreaTest::EachTransition` and
    /// therefore needs `bounds` whenever at least one pixel exceeds the limit.
    pub(super) needs_any_nonzero_bounds: bool,
    /// True when every rule reading this stage is a windowed `AreaTest::FlashArea`
    /// rule, so `finish_counting` can defer `FlashArea::bounds` until a window
    /// actually exceeds the area limit.
    windowed_only: bool,
    /// The stage that counts in place of this one, which merges fast
    /// flashes, while no two frames have come within its merge interval:
    /// until then no run can merge, and the stage named here, the same but
    /// without a merge interval, has the same runs. `None` once this stage
    /// counts on its own. See
    /// `docs/adr/0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md`.
    pub(super) stand_in: Option<usize>,
    /// Optional parent counting stage whose packed 8-byte `HeadSlot`s are shared
    /// block-by-block for attached 64-pixel blocks until a block diverges.
    pub(super) twin_parent: Option<usize>,
    /// Per-band 64-pixel-block detachment bitsets (`bit b == 1` means block `b`
    /// diverged and maintains its own `HeadSlot`s).
    pub(super) twin_detached: Vec<Vec<u64>>,
    /// Last frame number for which each band's attached blocks were copied from
    /// `twin_parent` into `counter` for a pixel-level query.
    pub(super) twin_band_synced: Vec<FrameNumber>,
    /// The frame a twin has counted but not yet put on its map, and whether it is reported.
    /// The runs of the attached blocks are in the parent, which another thread may hold, so
    /// [`Analyzer::map_the_twins`] does it when every stage has counted the frame.
    twin_to_map: Option<(FrameNumber, bool)>,
    /// The buffers the admission rule works in, the stage's own so that the
    /// stages admit and count a frame at the same time.
    scratch: Scratch,
    /// The frames whose fine patterns were looked for pixel by pixel.
    #[cfg(test)]
    pub(super) frames_filtered_by_pixel: usize,
    /// Adds up where the admitted transitions lie, on one stage of each
    /// detection and admission rule, when the analysis maps the flashes.
    pub(super) tally: Option<Tally>,
}

impl CountingStage {
    /// The transitions the stage admits, which every stage with the same key
    /// admits too.
    pub(super) fn admits(&self) -> (Detection, AdmissionRule) {
        (self.detection, self.admission)
    }

    /// Whether this stage admits every transition directly without spatial filtering or gating.
    pub(super) fn is_admit_all(&self) -> bool {
        matches!(self.admitter, Admitter::All)
    }

    /// Whether this stage still has pending frames that `count_runs(true)` must flush at `finish()`.
    pub(super) fn is_pending_for_end(&self) -> bool {
        match &self.admitter {
            Admitter::All | Admitter::FinePattern { .. } => self.waiting.is_some(),
            Admitter::SynchronyGate(gate) => gate.has_undecided(),
        }
    }

    /// Whether this stage has a frame waiting in `self.waiting`.
    pub(super) fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// Releases heavy Pass-1 pixel buffers on an idle counting stage while preserving
    /// `counter.has_merged()` and `dropped_a_fine_pattern()` for `finish()`.
    pub(super) fn release_pass1_buffers(&mut self) {
        self.admitted = Vec::new();
        self.scratch = Scratch::default();
        self.twin_detached = Vec::new();
        self.twin_band_synced = Vec::new();
        self.run_tally = RunTally::default();
        if let Admitter::SynchronyGate(gate) = &mut self.admitter {
            gate.release_pass1_buffers();
        }
        self.counter.release_pass1_buffers();
    }

    /// Returns whether a `FinePattern` admitter has dropped any pixel so far.
    pub(super) fn fine_pattern_dropped(&self) -> bool {
        matches!(self.admitter, Admitter::FinePattern { dropped: true, .. })
    }

    /// Sets the `FinePattern` admitter's `dropped` flag.
    pub(super) fn set_fine_pattern_dropped(&mut self, value: bool) {
        if let Admitter::FinePattern { dropped, .. } = &mut self.admitter {
            *dropped = value;
        }
    }

    /// Switches the counter to bit slices for a batch whose first frame has the window
    /// `window_from`. A frame that still waits here is counted first and has an older window.
    pub(super) fn enable_or_convert_bitsliced(&mut self, bands: &Bands, window_from: FrameNumber) {
        let waiting = match &self.admitter {
            Admitter::All | Admitter::FinePattern { .. } => {
                self.waiting.as_ref().map(|waiting| waiting.arrival)
            }
            Admitter::SynchronyGate(gate) => gate.oldest_undecided(),
        };
        let window_from =
            waiting.map_or(window_from, |arrival| arrival.window_from.min(window_from));
        self.counter.enable_or_convert_bitsliced(bands, window_from);
    }

    /// Invalidates cached per-frame measurements when a batch advances the counter
    /// without running `finish_counting`.
    pub(super) fn invalidate_measurements(&mut self) {
        self.measurements.window_from = None;
    }

    /// Optional fast-flash merge interval of this counting stage.
    pub(super) const fn merge_interval(&self) -> Option<Interval> {
        self.merge_interval
    }

    /// Takes the transitions of the frame `number`. `synchronised_from` is
    /// the oldest frame within the synchrony interval before it, under an
    /// admission rule with such an interval. The fine pattern test runs on
    /// the threads of `bands`.
    fn offer(
        &mut self,
        found: FrameTransitions<'_>,
        number: FrameNumber,
        arrival: Arrival,
        synchronised_from: Option<FrameNumber>,
        frame: FrameSize,
        bands: &Bands,
    ) {
        let waiting = Waiting {
            number,
            arrival,
            has_transitions: found.any,
        };
        self.offered_transitions =
            found.any && !matches!(self.admitter, Admitter::SynchronyGate(_));
        match &mut self.admitter {
            Admitter::All => {
                // Borrow the detection stage's transitions slice directly during
                // `count_next` and `bound_concurrent_area` without copying.
                self.waiting = Some(waiting);
            }
            Admitter::FinePattern { filter, dropped } => {
                if found.any
                    && filter.supports_word_filter()
                    && crate::bands::BAND_ROWS == 16
                    && found.dir_counts.is_some_and(|[r, f]| r > 0 && f > 0)
                    && let Some((plan, rings)) = self.counter.prepare_fused_record(
                        number,
                        arrival.window_from,
                        arrival.merge_from,
                        bands,
                    )
                {
                    let (dropped_any, recorded) = filter.filter_words(
                        found.of_pixels,
                        found.band_any,
                        frame,
                        &mut self.admitted,
                        bands,
                        plan,
                        rings,
                    );
                    self.counter.finish_fused_record(plan, recorded);
                    self.fused_recorded_frame = Some(number);
                    *dropped |= dropped_any;
                    self.admitted_from_detection = !dropped_any;
                } else if found.any {
                    #[cfg(test)]
                    {
                        self.frames_filtered_by_pixel += 1;
                    }
                    let (dropped_any, kept_same) = filter.admit_fast(
                        found.of_pixels,
                        found.band_any,
                        found.dir_counts,
                        frame,
                        &mut self.scratch,
                        &mut self.admitted,
                        bands,
                    );
                    *dropped |= dropped_any;
                    self.admitted_from_detection = kept_same;
                } else {
                    self.admitted_from_detection = true;
                }
                self.waiting = Some(waiting);
            }
            Admitter::SynchronyGate(gate) => {
                let sync_from = synchronised_from.expect("the gate has a synchrony interval");
                if found.any {
                    gate.push(
                        number,
                        sync_from,
                        arrival,
                        found.of_pixels,
                        found.any,
                        found.dir_counts,
                        bands,
                    );
                } else {
                    gate.push_packed(number, sync_from, arrival, Vec::new(), [0, 0]);
                }
            }
        }
    }

    /// Returns the admitted transitions slice for the current frame, borrowing
    /// directly from the detection stage for [`Admitter::All`].
    pub(super) fn admitted_slice<'a>(
        &'a self,
        detections: &'a [DetectionStage],
        red_detections: &'a [RedDetectionStage],
    ) -> &'a [Option<Direction>] {
        match &self.admitter {
            Admitter::All => match self.detection {
                Detection::Luminance(index) => {
                    detections[detection_for(detections, index)]
                        .frame_transitions()
                        .of_pixels
                }
                Detection::Red(index) => red_detections[index].frame_transitions().of_pixels,
            },
            Admitter::FinePattern { .. } if self.admitted_from_detection => match self.detection {
                Detection::Luminance(index) => {
                    detections[detection_for(detections, index)]
                        .frame_transitions()
                        .of_pixels
                }
                Detection::Red(index) => red_detections[index].frame_transitions().of_pixels,
            },
            Admitter::FinePattern { .. } | Admitter::SynchronyGate(_) => &self.admitted,
        }
    }

    fn finish_counting(
        &mut self,
        decided: Waiting,
        detections: &[DetectionStage],
        red_detections: &[RedDetectionStage],
        gate: Gate,
        bands: &Bands,
    ) -> Counted {
        let Waiting {
            number,
            arrival,
            has_transitions,
        } = decided;
        self.run_tally.drop_before(number);
        let to_record = self.fused_recorded_frame != Some(number);
        let to_map = self
            .tally
            .as_ref()
            .is_some_and(|tally| !tally.has_taken(number));
        // A frame without a transition changes no run.
        if has_transitions && (to_record || to_map) {
            let detected = match self.detection {
                Detection::Luminance(index) => {
                    detections[detection_for(detections, index)].frame_transitions()
                }
                Detection::Red(index) => red_detections[index].frame_transitions(),
            };
            let (admitted, band_any) = match &self.admitter {
                Admitter::All => (detected.of_pixels, detected.band_any),
                Admitter::FinePattern { .. } if self.admitted_from_detection => {
                    (detected.of_pixels, detected.band_any)
                }
                Admitter::FinePattern { .. } => (self.admitted.as_slice(), detected.band_any),
                Admitter::SynchronyGate(_) => (self.admitted.as_slice(), None),
            };
            if to_record {
                self.counter.record(
                    admitted,
                    band_any,
                    number,
                    arrival.window_from,
                    arrival.merge_from,
                    bands,
                );
            }
            if to_map && let Some(tally) = &mut self.tally {
                let reported = gate.reports(arrival.at);
                if self.twin_parent.is_some() {
                    self.twin_to_map = Some((number, reported));
                } else {
                    tally.take(&mut self.counter, number, reported, bands);
                }
            }
        }
        self.counter
            .count_iso_starts(number, arrival.window_from, has_transitions);
        let over_the_limit = runs_over(self.transition_limit);
        // Only a new run or a different window can change the pixels counted.
        if has_transitions || self.measurements.window_from != Some(arrival.window_from) {
            self.measurements.window_from = Some(arrival.window_from);
            self.measurements.areas.clear();
            self.measurements.areas_under.clear();
            self.measurements.areas_paced.clear();
            self.measurements.windows.clear();
            self.measurements.coarse.clear();
            let over_limit = if let Some(pixels) = self
                .counter
                .active_pixels(over_the_limit, arrival.window_from)
                && (pixels == 0
                    || self.windowed_only
                    || (!self.needs_any_nonzero_bounds
                        && !self.area_checks.is_empty()
                        && !self
                            .area_checks
                            .iter()
                            .any(|&(limit, region)| limit.is_exceeded(pixels, region))))
            {
                FlashArea {
                    pixels,
                    bounds: None,
                    under: [pixels; RunReadings::COUNT],
                }
            } else {
                self.counter.flash_area_as_applied_cached(
                    over_the_limit,
                    arrival.window_from,
                    bands,
                )
            };
            self.measurements.over_limit = over_limit;
        }
        Counted {
            number,
            arrival,
            has_transitions,
            area: self
                .counter
                .with_iso_area(over_the_limit, self.measurements.over_limit),
        }
    }

    /// The first place of the rings that the tally reads at the window that
    /// starts at `window_from`, where it runs. Outside bit slices it begins one
    /// transition below the limit it tells. A flash that is only large in the view gives no count.
    fn place_the_tally_reads(&mut self, window_from: FrameNumber) -> Option<usize> {
        let near_runs = runs_at(self.transition_limit);
        let pixels = self.counter.active_pixels(near_runs, window_from)?;
        self.breaks_an_area_limit(pixels).then(|| near_runs - 1)
    }

    /// Whether a flash of `pixels` breaks the area limit of a rule set that
    /// reads this stage. One that is only large in the view does not.
    pub(super) fn breaks_an_area_limit(&self, pixels: u64) -> bool {
        self.area_checks
            .iter()
            .any(|&(limit, region)| limit != EVERY_PIXEL && limit.is_exceeded(pixels, region))
    }

    /// Whether a flash of `pixels` is large in the view for a rule set that
    /// warns of it.
    pub(super) fn is_large_in_view(&self, pixels: u64) -> bool {
        self.area_checks
            .iter()
            .any(|&(limit, region)| limit == EVERY_PIXEL && limit.is_exceeded(pixels, region))
    }

    /// Takes the runs up to frame `number`, whose counting window starts at
    /// `window_from`, into the tally. `parent` has the runs of the blocks a
    /// twin counter shares, where they were not copied into this counter.
    pub(super) fn tally_runs(
        &mut self,
        parent: Parent<'_>,
        number: FrameNumber,
        window_from: FrameNumber,
        merge_from: Option<FrameNumber>,
        bands: &Bands,
    ) {
        self.counter.settle_the_last_place(bands);
        self.run_tally.advance(
            &self.counter,
            parent,
            number,
            window_from,
            merge_from,
            self.tallied_from(),
            bands,
        );
    }

    /// The number of runs a tally begins at. One of bit slices takes the counts over whole, so it
    /// needs no head start.
    pub(super) fn tallied_from(&self) -> usize {
        runs_at(self.transition_limit) + usize::from(self.counter.is_bitsliced())
    }

    /// Counts the admitted transitions of the next frame whose admission is
    /// decided, and returns that frame with its flash area. The synchrony
    /// gate decides a frame when later frames have arrived, or when the
    /// video has `ended`.
    fn count_next(
        &mut self,
        ended: bool,
        frame: FrameSize,
        detections: &[DetectionStage],
        red_detections: &[RedDetectionStage],
        gate: Gate,
        bands: &Bands,
    ) -> Option<Counted> {
        let decided = match &mut self.admitter {
            Admitter::All | Admitter::FinePattern { .. } => self.waiting.take(),
            Admitter::SynchronyGate(gate) => gate
                .next_decided(ended, frame, &mut self.scratch, &mut self.admitted, bands)
                .map(|(number, arrival, has_transitions)| Waiting {
                    number,
                    arrival,
                    has_transitions,
                }),
        }?;
        Some(self.finish_counting(decided, detections, red_detections, gate, bands))
    }

    /// Returns this stage's [`SynchronyGate`] when it uses one.
    pub(super) fn sync_gate(&self) -> Option<&SynchronyGate<Arrival>> {
        let Admitter::SynchronyGate(gate) = &self.admitter else {
            return None;
        };
        Some(gate)
    }

    /// Returns a mutable reference to this stage's [`SynchronyGate`] when it uses one.
    pub(super) fn sync_gate_mut(&mut self) -> Option<&mut SynchronyGate<Arrival>> {
        let Admitter::SynchronyGate(gate) = &mut self.admitter else {
            return None;
        };
        Some(gate)
    }

    /// Borrows this stage's [`SynchronyGate`], admission [`Scratch`], and [`Counter`] disjointly
    /// for concurrent zero-unpack Trace Phase 1b processing.
    pub(super) fn split_sync_gate_and_counter(
        &mut self,
    ) -> Option<(
        &mut SynchronyGate<Arrival>,
        &mut crate::flash::admission::Scratch,
        &mut Counter,
    )> {
        let Admitter::SynchronyGate(gate) = &mut self.admitter else {
            return None;
        };
        Some((gate, &mut self.scratch, &mut self.counter))
    }

    /// Whether the admission rule dropped a transition as part of a fine,
    /// balanced pattern.
    pub(super) fn dropped_a_fine_pattern(&self) -> bool {
        matches!(self.admitter, Admitter::FinePattern { dropped: true, .. })
    }

    /// Whether this stage can count in place of `merging` while no run of
    /// `merging` can merge: it is the same stage without a merge interval.
    /// The admission rule decides a frame as it arrives, so that this stage
    /// has counted every frame before the first one that can merge.
    fn can_stand_in_for(&self, merging: &Self) -> bool {
        self.merge_interval.is_none()
            && merging.merge_interval.is_some()
            && merging.admission.interval().is_none()
            && self.detection == merging.detection
            && self.transition_limit == merging.transition_limit
            && self.limits == merging.limits
            && self.admission == merging.admission
    }
}

/// Cached lazy result of measuring balanced transitions on a counted frame.
#[derive(Clone, Copy, Debug)]
enum BalancedCache {
    Unmeasured,
    Measured(Option<BalancedTransitions>),
}

/// Original and optionally filtered per-band packed transition bitsets for balance queries.
type PackedBalanceBands<'a> = (
    &'a [Option<PackedBandBits>],
    Option<&'a [Option<PackedBandBits>]>,
);

/// Packed WCAG luminance transitions passed into `advance_phase2_admitted_stages`.
pub(super) type PackedWcagInput<'a> = (
    usize,
    &'a [Option<PackedBandBits>],
    &'a [Option<Vec<u64>>],
    [usize; 2],
    bool,
);

/// Sparse red transitions `(detection_idx, events, dir_counts)` for Phase 2 admitted stages.
pub(super) type SparseRedInput<'a> = (usize, &'a [(usize, Direction)], [usize; 2]);

/// Pre-resolved WCAG Phase 1b failure details `(over, against_black, balanced)`.
type WcagResolvedFailure = (
    super::spans::OverTheLimit,
    bool,
    Option<crate::flash::balance::BalancedTransitions>,
);

/// Pre-resolved WCAG Phase 1b stage result `(counting_idx, count, failure)`.
type WcagResolvedSlot = Option<(usize, CountFound, Option<WcagResolvedFailure>)>;

/// The largest count that enough of the frame's pixels have for `flash`:
/// more than its area limit, or any where the limit is spent on admitting
/// each transition.
pub(super) fn largest_in_frame(
    pixels: &PixelsPerCount,
    flash: &FlashRule,
    frame_pixels: u64,
) -> CountFound {
    match flash.area_test() {
        AreaTest::EachTransition => pixels.largest(|pixels| pixels > 0),
        AreaTest::FlashArea => {
            pixels.largest(|pixels| flash.area.is_exceeded(pixels, frame_pixels))
        }
    }
}

/// A frame a counting stage has counted, as the rule sets that read the stage
/// see it. It holds the stage, whose rings are as the frame left them, and
/// what the analysis lends for measuring the frame: its other stages, its
/// buffers and its threads.
pub(super) struct CountedFrame<'a> {
    pub(super) counted: Counted,
    /// The stage that counted the frame.
    pub(super) stage: &'a mut CountingStage,
    size: FrameSize,
    /// The frames whose findings are reported.
    pub(super) gate: Gate,
    pub(super) clock: &'a Clock,
    pub(super) detections: &'a [DetectionStage],
    pub(super) red_detections: &'a [RedDetectionStage],
    pub(super) photometries: &'a [PhotometryStage],
    pub(super) red_cohorts: &'a [red_cohorts::Cohorts],
    scratch: &'a mut Scratch,
    boxes: Boxes,
    packed_balance: Option<PackedBalanceBands<'a>>,
    balanced_cache: BalancedCache,
    pub(super) bands: &'a Bands,
    pub(super) tier_red: &'a [super::tier::RedHistory],
    measurements: Measurements,
}

/// The flash area of a frame under the lenient readings of its pixels' runs.
#[derive(Clone, Copy, Debug)]
pub(super) struct AreaUnderReadings {
    area: FlashArea,
    /// The counts under each combination of [`RunReadings`] when the
    /// allowance for leading edges is weighed in frames of the video too, or
    /// none where that changes no count.
    in_frames: Option<[u64; RunReadings::COUNT]>,
}

impl AreaUnderReadings {
    /// The area with the counts under each combination of [`RunReadings`],
    /// and with the leading edges weighed in frames too when `in_frames`.
    pub(super) fn counted(self, in_frames: bool) -> FlashArea {
        FlashArea {
            under: self
                .in_frames
                .filter(|_| in_frames)
                .unwrap_or(self.area.under),
            ..self.area
        }
    }
}

/// Measurements share the counting stage's rings and the start of its counting window.
#[derive(Debug, Default)]
struct Measurements {
    window_from: Option<FrameNumber>,
    over_limit: FlashArea,
    areas: Vec<(usize, FlashArea)>,
    /// Lazily populated lenient-readings flash areas, computed only on failing frames.
    areas_under: Vec<(usize, FlashArea)>,
    /// The same with the leading edges a time apart, per time.
    areas_paced: Vec<(Interval, AreaUnderReadings)>,
    /// Cached densest-window measurements for this counted frame.
    windows: Vec<(usize, RunReadings, Window, (u32, Bounds))>,
    /// Cached coarse tile counts of the pixels with a number of runs under
    /// some readings.
    coarse: Vec<(usize, RunReadings, CoarseTiles)>,
}

impl CountedFrame<'_> {
    /// Whether the result reports the frame.
    pub(super) fn is_reported(&self) -> bool {
        self.gate.reports(self.counted.arrival.at)
    }

    /// The pixels of the frame.
    pub(super) fn pixels(&self) -> u64 {
        frame_pixels(self.size)
    }

    /// The pixels that [`Counted::area`] counts, which under ISO come from the
    /// count before merging where that one is the larger. `None` when no pixel
    /// is over the flash limit.
    pub(super) fn over_the_limit(&self) -> Option<WithRuns<'_>> {
        self.stage.counter.with_runs(
            runs_over(self.stage.transition_limit),
            self.counted.arrival.window_from,
            self.measurements.over_limit.pixels,
        )
    }

    /// How many of the frame's transitions at the pixels over the flash limit
    /// are balanced, computed lazily on the first failing rule set that asks.
    pub(super) fn balanced(&mut self) -> Option<BalancedTransitions> {
        if let BalancedCache::Measured(cached) = self.balanced_cache {
            return cached;
        }
        let over_the_limit = runs_over(self.stage.transition_limit);
        let computed = (self.counted.has_transitions
            && matches!(self.stage.detection, Detection::Luminance(_)))
        .then(|| {
            self.stage.counter.with_runs(
                over_the_limit,
                self.counted.arrival.window_from,
                self.measurements.over_limit.pixels,
            )
        })
        .flatten()
        .and_then(|over| {
            if let Some((packed, filtered)) = self.packed_balance {
                self.boxes
                    .measure_packed(over, packed, filtered, self.bands)
            } else {
                let admitted = self
                    .stage
                    .admitted_slice(self.detections, self.red_detections);
                self.boxes.measure(over, admitted, self.bands)
            }
        });
        self.balanced_cache = BalancedCache::Measured(computed);
        computed
    }

    /// Exact count of pixels with at least `runs` runs within the counting window
    /// in O(1) when the monotonic frame histogram is available.
    pub(super) fn active_pixels(&mut self, runs: usize) -> Option<u64> {
        self.stage
            .counter
            .active_pixels(runs, self.counted.arrival.window_from)
            .map(|pixels| {
                self.stage
                    .counter
                    .with_iso_area(
                        runs,
                        FlashArea {
                            pixels,
                            ..FlashArea::default()
                        },
                    )
                    .pixels
            })
    }

    /// Takes the runs of the frame into the stage's tally.
    pub(super) fn tally_runs(&mut self) {
        let Counted {
            number, arrival, ..
        } = self.counted;
        self.stage.tally_runs(
            None,
            number,
            arrival.window_from,
            arrival.merge_from,
            self.bands,
        );
    }

    /// The largest transition count that enough pixels have for the limits
    /// of `flash`, measured in `window` where the rule set has one. The
    /// frame must be the last one the tally took in.
    pub(super) fn largest_tallied(
        &mut self,
        flash: &FlashRule,
        window: Option<Window>,
    ) -> CountFound {
        let frame_pixels = self.pixels();
        let CountingStage {
            counter, run_tally, ..
        } = &mut *self.stage;
        let mut found = match (flash.area_test(), window) {
            (AreaTest::FlashArea, Some(window)) => {
                run_tally.largest_in_window(window, flash.area, self.size.height, self.bands)
            }
            _ => largest_in_frame(&run_tally.pixels_per_count(), flash, frame_pixels),
        };
        if let Some(plain) = counter.pixels_per_plain_count() {
            let plain = largest_in_frame(&plain, flash, frame_pixels);
            found.count = found.count.max(plain.count);
        }
        found
    }

    /// The pixels with at least `runs` runs within the counting window that
    /// ends at the frame, under the readings seizurecheck applies.
    pub(super) fn area_with(&mut self, runs: usize) -> FlashArea {
        if runs == runs_over(self.stage.transition_limit) && self.counted.area.bounds.is_some() {
            let area = self.counted.area;
            return FlashArea {
                under: [area.pixels; RunReadings::COUNT],
                ..area
            };
        }
        if let Some(&(_, area)) = self
            .measurements
            .areas
            .iter()
            .find(|&&(measured, _)| measured == runs)
        {
            return area;
        }
        let area = self.stage.counter.flash_area_as_applied_cached(
            runs,
            self.counted.arrival.window_from,
            self.bands,
        );
        let area = self.stage.counter.with_iso_area(runs, area);
        self.measurements.areas.push((runs, area));
        area
    }

    /// The most pixels with at least `runs` runs under `readings` that one
    /// window of the size of `window` holds, and the place of the first such
    /// window in row order.
    pub(super) fn densest_window(
        &mut self,
        runs: usize,
        readings: RunReadings,
        window: Window,
        active: Option<(u64, Bounds)>,
    ) -> (u32, Bounds) {
        if let Some(&(_, _, _, found)) = self
            .measurements
            .windows
            .iter()
            .find(|&&(r, rd, w, _)| r == runs && rd == readings && w == window)
        {
            return found;
        }
        let found = if let Some(found) = self.window_from_bounds(window, readings, active) {
            found
        } else {
            let set = &mut self.scratch.set;
            set.fill(
                self.size.width,
                self.size.height,
                self.bands,
                self.stage
                    .counter
                    .has_runs(runs, self.counted.arrival.window_from, readings),
            );
            set.densest_window_on(window.width, window.height, active, self.bands)
        };
        self.measurements
            .windows
            .push((runs, readings, window, found));
        found
    }

    /// The pixels with at least `runs` runs within the counting window that
    /// ends at the frame, under every combination of lenient readings, computed
    /// lazily on failing frames.
    pub(super) fn area_under_readings(&mut self, runs: usize) -> FlashArea {
        if let Some(&(_, area)) = self
            .measurements
            .areas_under
            .iter()
            .find(|&&(measured, _)| measured == runs)
        {
            return area;
        }
        let area =
            self.stage
                .counter
                .flash_area(runs, self.counted.arrival.window_from, self.bands);
        let area = self.stage.counter.with_iso_area(runs, area);
        self.measurements.areas_under.push((runs, area));
        area
    }

    /// The pixels over the limit under every combination of lenient readings,
    /// for a rule that accepts leading edges `apart` apart. Computed lazily
    /// on failing frames.
    pub(super) fn area_with_edges_apart(&mut self, apart: Interval) -> AreaUnderReadings {
        if let Some(&(_, area)) = self
            .measurements
            .areas_paced
            .iter()
            .find(|&&(measured, _)| measured == apart)
        {
            return area;
        }
        debug_assert_eq!(
            self.stage.transition_limit, 6,
            "the leading edges are weighed among 7 runs"
        );
        let runs = runs_over(self.stage.transition_limit);
        let window_from = self.counted.arrival.window_from;
        // Where 9 frames last as long as the time between leading edges, 4 runs
        // of a direction that far apart take 3 times 334 ms or more. The
        // counting window is shorter, so weighing them in frames changes no
        // count.
        let area = if self.stage.counter.is_packed()
            && self.clock.frames_last(window_from, PACING_FRAMES, apart)
        {
            AreaUnderReadings {
                area: self.area_under_readings(runs),
                in_frames: None,
            }
        } else {
            let applied = self.area_with(runs);
            let closest = self.clock.closest_before_each(window_from, apart);
            let kept = self
                .stage
                .counter
                .paced_pixels(window_from, &closest, self.bands);
            AreaUnderReadings {
                area: FlashArea {
                    under: kept.by_time,
                    ..applied
                },
                in_frames: Some(kept.by_frames),
            }
        };
        self.measurements.areas_paced.push((apart, area));
        area
    }

    /// The densest window holding pixels with `runs` under `readings`, returning
    /// `None` without building a full-resolution integral when a `16×16` coarse
    /// tile upper bound proves no window can satisfy `exceeds`.
    pub(super) fn densest_window_if_exceeds(
        &mut self,
        runs: usize,
        readings: RunReadings,
        window: Window,
        active: Option<(u64, Bounds)>,
        exceeds: impl Fn(u32) -> bool,
    ) -> Option<(u32, Bounds)> {
        if let Some(&(_, _, _, found)) = self
            .measurements
            .windows
            .iter()
            .find(|&&(r, rd, w, _)| r == runs && rd == readings && w == window)
        {
            return exceeds(found.0).then_some(found);
        }
        if let Some(found) = self.window_from_bounds(window, readings, active) {
            self.measurements
                .windows
                .push((runs, readings, window, found));
            return exceeds(found.0).then_some(found);
        }
        let crop = if readings == RunReadings::default() {
            match self.stage.counter.window_band_bounds(
                runs,
                self.counted.arrival.window_from,
                window.width,
                window.height,
                false,
                &exceeds,
            ) {
                WindowBandCheck::NoneExceeds => return None,
                WindowBandCheck::ActiveBands(mask) => self
                    .stage
                    .counter
                    .coarse_has_runs_masked(
                        runs,
                        self.counted.arrival.window_from,
                        readings,
                        Some(&mask),
                        self.bands,
                    )
                    .candidate_pixels(window.width, window.height, &exceeds)?,
                WindowBandCheck::DefinitelyExceeds | WindowBandCheck::Unknown => self
                    .coarse_has_runs(runs, readings)
                    .candidate_pixels(window.width, window.height, &exceeds)?,
            }
        } else {
            self.coarse_has_runs(runs, readings).candidate_pixels(
                window.width,
                window.height,
                &exceeds,
            )?
        };
        self.fill_crop(runs, readings, crop);
        let (count, mut bounds) =
            self.scratch
                .set
                .densest_window_on(window.width, window.height, None, self.bands);
        if !exceeds(count) {
            return None;
        }
        bounds.left += crop.left;
        bounds.right += crop.left;
        bounds.top += crop.top;
        bounds.bottom += crop.top;
        let found = (count, bounds);
        self.measurements
            .windows
            .push((runs, readings, window, found));
        Some(found)
    }

    fn fill_crop(&mut self, runs: usize, readings: RunReadings, crop: Bounds) {
        let member =
            self.stage
                .counter
                .has_runs_at(runs, self.counted.arrival.window_from, readings);
        self.scratch.set.fill_coords(
            (crop.right - crop.left) as usize,
            (crop.bottom - crop.top) as usize,
            self.bands,
            |x, y| member(x + crop.left as usize, y + crop.top as usize),
        );
    }

    /// Whether any window of `window` holds enough pixels with `runs` under
    /// `readings` to satisfy `exceeds`, stopping as soon as one qualifies.
    pub(super) fn any_window_exceeds(
        &mut self,
        runs: usize,
        readings: RunReadings,
        window: Window,
        active: Option<(u64, Bounds)>,
        exceeds: impl Fn(u32) -> bool + Sync,
    ) -> bool {
        if let Some(&(_, _, _, (count, _))) = self
            .measurements
            .windows
            .iter()
            .find(|&&(r, rd, w, _)| r == runs && rd == readings && w == window)
        {
            return exceeds(count);
        }
        if let Some((count, _)) = self.window_from_bounds(window, readings, active) {
            return exceeds(count);
        }
        // Cover the frame by windows, sliding the last in each row
        // and column back to the frame edge. Some window must contain
        // at least the average share of all active pixels.
        if window.width != 0
            && window.height != 0
            && let Some(total) = active.map(|(count, _)| count).or_else(|| {
                if readings == RunReadings::default() {
                    self.active_pixels(runs)
                } else {
                    None
                }
            })
        {
            let columns = self.size.width.div_ceil(window.width as usize);
            let rows = self.size.height.div_ceil(window.height as usize);
            let lower = total.div_ceil((columns * rows) as u64);
            if exceeds(u32::try_from(lower).expect("a window count fits in 32 bits")) {
                return true;
            }
        }
        let masked_coarse = if readings == RunReadings::default() {
            match self.stage.counter.window_band_bounds(
                runs,
                self.counted.arrival.window_from,
                window.width,
                window.height,
                true,
                &exceeds,
            ) {
                WindowBandCheck::NoneExceeds => return false,
                WindowBandCheck::DefinitelyExceeds => return true,
                WindowBandCheck::ActiveBands(mask) => {
                    Some(self.stage.counter.coarse_has_runs_masked(
                        runs,
                        self.counted.arrival.window_from,
                        readings,
                        Some(&mask),
                        self.bands,
                    ))
                }
                WindowBandCheck::Unknown => None,
            }
        } else {
            None
        };
        let coarse = if let Some(ref c) = masked_coarse {
            c
        } else {
            self.coarse_has_runs(runs, readings)
        };
        if let Some(decided) = coarse.any_window_exceeds(window.width, window.height, &exceeds) {
            return decided;
        }
        let Some(crop) = coarse.candidate_pixels(window.width, window.height, &exceeds) else {
            return false;
        };
        self.fill_crop(runs, readings, crop);
        self.scratch
            .set
            .any_window_exceeds(window.width, window.height, None, self.bands, exceeds)
    }

    /// The coarse tile counts of the pixels with at least `runs` runs under
    /// `readings`, measured once per counted frame.
    fn coarse_has_runs(&mut self, runs: usize, readings: RunReadings) -> &CoarseTiles {
        let cached = self
            .measurements
            .coarse
            .iter()
            .position(|&(r, rd, _)| r == runs && rd == readings);
        let index = cached.unwrap_or_else(|| {
            let coarse = self.stage.counter.coarse_has_runs(
                runs,
                self.counted.arrival.window_from,
                readings,
                self.bands,
            );
            self.measurements.coarse.push((runs, readings, coarse));
            self.measurements.coarse.len() - 1
        });
        &self.measurements.coarse[index].2
    }

    /// The first densest window when the active pixels fill the frame or fit in one window.
    fn window_from_bounds(
        &self,
        window: Window,
        readings: RunReadings,
        active: Option<(u64, Bounds)>,
    ) -> Option<(u32, Bounds)> {
        let (pixels, bounds) = active?;
        if readings != RunReadings::default() {
            return None;
        }
        let width = window
            .width
            .min(u32::try_from(self.size.width).expect("a frame width fits"));
        let height = window
            .height
            .min(u32::try_from(self.size.height).expect("a frame height fits"));
        let (count, left, top) = if pixels == self.pixels() {
            (width * height, 0, 0)
        } else if bounds.right - bounds.left <= width && bounds.bottom - bounds.top <= height {
            (
                u32::try_from(pixels).expect("the pixels fit in one window"),
                bounds.right.saturating_sub(width),
                bounds.bottom.saturating_sub(height),
            )
        } else {
            return None;
        };
        Some((
            count,
            Bounds {
                left,
                top,
                right: left + width,
                bottom: top + height,
            },
        ))
    }
}

impl Analyzer {
    /// Whether 9 frames last as long as the time between leading edges of
    /// each rule set that reads one, among the frames of `clock` from
    /// `window_from` on. Then a batch, whose stages count close leading edges
    /// in frames, answers for that time.
    pub(super) fn nine_frames_pace(&self, clock: &Clock, window_from: FrameNumber) -> bool {
        self.rules
            .iter()
            .filter_map(|rule| rule.rule_set.leading_edges_apart())
            .all(|apart| clock.frames_last(window_from, PACING_FRAMES, apart))
    }

    /// How many of the next `most` frames can be counted before a stage read
    /// for its leading edges can go over an area limit, as
    /// [`Self::frames_before_a_failure`] says.
    pub(super) fn frames_before_a_paced_failure(&self, most: usize) -> Option<usize> {
        self.frames_before_a_failure(most, |stage| stage.leading_edges.is_some())
    }

    /// How many of the next `most` frames can be counted before one of the stages that `counts`
    /// names can go over an area limit: a pixel starts at most one run in a frame. `None` when a
    /// stage no longer knows its counts.
    pub(super) fn frames_before_a_failure(
        &self,
        most: usize,
        counts: impl Fn(&CountingStage) -> bool,
    ) -> Option<usize> {
        let mut frames = most;
        for stage in &self.countings {
            if !counts(stage) || stage.stand_in.is_some() {
                continue;
            }
            let limit = usize::try_from(stage.transition_limit).ok()?;
            for step in 1..=frames {
                let may_fail = match limit.checked_sub(step) {
                    None => true,
                    Some(place) => stage.breaks_an_area_limit(stage.counter.hist_total_at(place)?),
                };
                if may_fail {
                    frames = step - 1;
                    break;
                }
            }
        }
        Some(frames)
    }

    /// The areas from which on a frame counted for `rule` needs the bounds of
    /// its flash area: the area limit in a region of `region_pixels`, and
    /// the area that is large in the view, which a warning gives.
    fn area_checks_of(&self, rule: &FlashRule, region_pixels: u64) -> Vec<(AreaLimit, u64)> {
        (rule.area_test() == AreaTest::FlashArea)
            .then_some((rule.area, region_pixels))
            .into_iter()
            .chain(
                self.most_pixels_not_large_in_view(rule)
                    .map(|pixels| (EVERY_PIXEL, pixels)),
            )
            .collect()
    }

    /// The index of the counting stage that counts the transitions of
    /// `detection` within the limits of `rule` and under `admission`, in
    /// rings that can also tell when a pixel has more runs than each limit
    /// of `asked` above 0, added when no rule set before asked for it. With
    /// `leading_edges`, the rings also answer for those allowances. `window`
    /// is the window the rule measures in, or none for the whole frame.
    #[expect(
        clippy::too_many_arguments,
        reason = "one caller, and each argument is a part of the stage it finds or adds"
    )]
    pub(super) fn counting_stage(
        &mut self,
        detection: Detection,
        rule: &FlashRule,
        asked: [u32; 2],
        admission: AdmissionRule,
        window: Option<Window>,
        leading_edges: Option<EdgeAllowance>,
        pixels: usize,
    ) -> usize {
        let transition_limit = rule.transition_limit();
        let region_pixels = window.map_or_else(|| frame_pixels(self.frame), Window::field_pixels);
        let rule_needs_any = rule.area_test() == AreaTest::EachTransition;
        let rule_windowed_only = rule.area_test() == AreaTest::FlashArea
            && !matches!(rule.area.region, Region::WholeFrame);
        let checks = self.area_checks_of(rule, region_pixels);
        if let Some(index) = self.countings.iter().position(|stage| {
            stage.detection == detection
                && stage.transition_limit == transition_limit
                && stage.merge_interval == rule.merge_interval
                && stage.admission == admission
        }) {
            // The first places of a larger ring hold the same runs as a
            // smaller ring, so one ring serves every limit of every rule set
            // that counts here. The rings are still empty here.
            let stage = &mut self.countings[index];
            stage.needs_any_nonzero_bounds |= rule_needs_any;
            stage.windowed_only &= rule_windowed_only;
            for check in checks {
                if !stage.area_checks.contains(&check) {
                    stage.area_checks.push(check);
                }
            }
            let mut changed = false;
            for limit in asked.into_iter().filter(|&limit| limit > 0) {
                if let Err(at) = stage.limits.binary_search(&limit) {
                    stage.limits.insert(at, limit);
                    changed = true;
                }
            }
            // The close leading edges change no count, so the rule sets
            // that read them share the stage with those that do not.
            let widest = stage.leading_edges.max(leading_edges);
            changed |= widest != stage.leading_edges;
            stage.leading_edges = widest;
            if changed {
                let mut counter = Counter::new(
                    self.format.width,
                    pixels,
                    &stage.limits,
                    stage.leading_edges,
                )
                .compact(
                    &stage.limits,
                    matches!(admission, AdmissionRule::FinePattern(_)),
                );
                if stage.windowed_only {
                    counter.enable_band_hist();
                }
                stage.counter = counter;
            }
            return index;
        }
        let mut limits: Vec<u32> = core::iter::once(transition_limit)
            .chain(asked.into_iter().filter(|&limit| limit > 0))
            .collect();
        limits.sort_unstable();
        limits.dedup();
        let mut counter = Counter::new(self.format.width, pixels, &limits, leading_edges)
            .compact(&limits, matches!(admission, AdmissionRule::FinePattern(_)));
        if rule_windowed_only {
            counter.enable_band_hist();
        }
        self.countings.push(CountingStage {
            detection,
            transition_limit,
            merge_interval: rule.merge_interval,
            admission,
            admitter: match admission {
                AdmissionRule::All => Admitter::All,
                AdmissionRule::FinePattern(filter) => Admitter::FinePattern {
                    filter,
                    dropped: false,
                },
                AdmissionRule::SynchronyGate { window, limit, .. } => {
                    Admitter::SynchronyGate(SynchronyGate::new(window, limit))
                }
            },
            admitted: Vec::new(),
            admitted_from_detection: false,
            waiting: None,
            offered_transitions: false,
            counter,
            run_tally: RunTally::default(),
            fused_recorded_frame: None,
            measurements: Measurements::default(),
            area_checks: checks,
            needs_any_nonzero_bounds: rule_needs_any,
            windowed_only: rule_windowed_only,
            limits,
            leading_edges,
            stand_in: None,
            twin_parent: None,
            twin_detached: Vec::new(),
            twin_band_synced: Vec::new(),
            twin_to_map: None,
            scratch: Scratch::default(),
            #[cfg(test)]
            frames_filtered_by_pixel: 0,
            tally: None,
        });
        self.refresh_countings_for_cache();
        self.countings.len() - 1
    }

    /// Lets a stage without a merge interval count in place of each stage
    /// that is the same apart from its merge interval. This runs once every
    /// stage is set up, so that it does not depend on the order of the rule
    /// sets.
    #[expect(
        clippy::too_many_lines,
        reason = "pairs both merging stand-ins and block-shared twin counters in one setup pass"
    )]
    pub(super) fn stand_in_for_merging_stages(&mut self) {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum TwinGroup {
            Lum(usize, crate::rule_set::LuminanceTransition),
            Red(bool),
        }
        let kept = self
            .before_sdr_numbers
            .map_or(self.countings.len(), |before| before.countings);
        for index in 0..self.countings.len() {
            let merging = &self.countings[index];
            // A stage that stays when the states with the numbers for SDR
            // content go never counts through one that goes with them.
            let candidates = if index < kept {
                &self.countings[..kept]
            } else {
                &self.countings[..]
            };
            let stand_in = candidates
                .iter()
                .position(|stage| stage.can_stand_in_for(merging));
            if let Some(stand_in_idx) = stand_in {
                let needs_any = self.countings[index].needs_any_nonzero_bounds;
                let win_only = self.countings[index].windowed_only;
                let checks = self.countings[index].area_checks.clone();
                let target = &mut self.countings[stand_in_idx];
                target.needs_any_nonzero_bounds |= needs_any;
                target.windowed_only &= win_only;
                for check in checks {
                    if !target.area_checks.contains(&check) {
                        target.area_checks.push(check);
                    }
                }
            }
            if self.countings[index].merge_interval
                == crate::rule_set::ISO_9241_391.luminance_flash.merge_interval
            {
                self.countings[stand_in.unwrap_or(index)]
                    .counter
                    .retain_iso_starts();
            }
            self.countings[index].stand_in = stand_in;
        }
        self.refresh_countings_for_cache();
        // Attach block-shared twin counters among packed `AdmitAll` whole-frame
        // luminance counters on the same photometry (e.g., ITU-R B / NHK A / NHK B
        // sharing ITU-R A's 8-byte HeadSlots, and Ofcom B sharing Ofcom A's).
        if self.countings.len() > 4 {
            let mut windowed = vec![false; self.countings.len()];
            for rule in &self.rules {
                if rule.window.is_some() {
                    for kind in &rule.kinds {
                        let ci = self.counting_for(kind.counting);
                        windowed[kind.counting] = true;
                        windowed[ci] = true;
                    }
                }
            }
            let num_bands = self.frame.height.div_ceil(crate::bands::BAND_ROWS);
            let band_pixels = self.frame.width * crate::bands::BAND_ROWS;
            let total_pixels = self.frame.width * self.frame.height;
            let mut twin_counts = vec![0_usize; self.countings.len()];
            let is_eligible = |stage: &CountingStage, idx: usize| -> Option<TwinGroup> {
                if stage.stand_in.is_some()
                    || stage.merge_interval.is_some()
                    || !stage.is_admit_all()
                    || stage.needs_any_nonzero_bounds
                    || windowed[idx]
                    || !stage.counter.is_packed_direct_only()
                {
                    return None;
                }
                match stage.detection {
                    Detection::Luminance(di) => Some(TwinGroup::Lum(
                        self.detections[di].photometry,
                        self.detections[di].luminance_transition,
                    )),
                    Detection::Red(ri) => {
                        Some(TwinGroup::Red(self.red_detections[ri].gradual.is_some()))
                    }
                }
            };
            for index in 0..self.countings.len() {
                let Some(group) = is_eligible(&self.countings[index], index) else {
                    continue;
                };
                let limit_parent = if index < kept { kept.min(index) } else { index };
                // Pair every eligible packed `AdmitAll` counter on the same photometry
                // (or matching red group) under the earliest root parent (up to 4 twins):
                // e.g. ITU-R AE <- {ITU-R LB, NHK AE, NHK LB}, Ofcom AE <- Ofcom LB,
                // ITU-R Red <- Ofcom Red.
                let same_mode_parent = (0..limit_parent).find(|&cand| {
                    self.countings[cand].twin_parent.is_none()
                        && twin_counts[cand] < 4
                        && is_eligible(&self.countings[cand], cand) == Some(group)
                });
                let has_later_same_mode = (index + 1..self.countings.len())
                    .any(|later| is_eligible(&self.countings[later], later) == Some(group));
                let parent = same_mode_parent.or_else(|| {
                    if has_later_same_mode {
                        return None;
                    }
                    let TwinGroup::Lum(photo, _) = group else {
                        return None;
                    };
                    (0..limit_parent).find(|&cand| {
                        self.countings[cand].twin_parent.is_none()
                            && twin_counts[cand] < 4
                            && matches!(
                                is_eligible(&self.countings[cand], cand),
                                Some(TwinGroup::Lum(p, _)) if p == photo
                            )
                    })
                });
                if let Some(pi) = parent {
                    twin_counts[pi] += 1;
                    let detached = (0..num_bands)
                        .map(|b| {
                            let len = band_pixels.min(total_pixels - b * band_pixels);
                            vec![0_u64; len.div_ceil(64).div_ceil(64)]
                        })
                        .collect();
                    let stage = &mut self.countings[index];
                    stage.twin_parent = Some(pi);
                    stage.twin_detached = detached;
                    stage.twin_band_synced = vec![0; num_bands];
                }
            }
        }
    }

    /// Permanently copies all attached blocks from `twin_parent` into `ci` and
    /// detaches the twin relationship so `ci` owns its complete `HeadSlot` array.
    pub(super) fn materialize_twin(&mut self, ci: usize) {
        let Some(pi) = self.countings[ci].twin_parent.take() else {
            return;
        };
        let detached = core::mem::take(&mut self.countings[ci].twin_detached);
        self.countings[ci].twin_band_synced.clear();
        let starts = [ci, pi].map(|index| self.countings[index].counter.is_initialized());
        assert_eq!(
            starts[0], starts[1],
            "both counters of a pair start together"
        );
        if !starts[0] {
            return;
        }
        let num_bands = self.countings[ci].counter.num_bands();
        let (parent, child) = if pi < ci {
            let (left, right) = self.countings.split_at_mut(ci);
            (&left[pi], &mut right[0])
        } else {
            let (left, right) = self.countings.split_at_mut(pi);
            (&right[0], &mut left[ci])
        };
        for (b, band_detached) in detached.iter().enumerate().take(num_bands) {
            child
                .counter
                .sync_twin_band_from(&parent.counter, b, band_detached, &self.bands);
        }
    }

    /// The first counter whose kept histograms differ from a recount of its runs.
    #[cfg(test)]
    pub(super) fn histogram_error(&self) -> Option<String> {
        self.countings.iter().enumerate().find_map(|(ci, stage)| {
            let parent = stage
                .twin_parent
                .map(|pi| (&self.countings[pi].counter, stage.twin_detached.as_slice()));
            stage
                .counter
                .histogram_error(parent)
                .map(|error| format!("counting {ci}: {error}"))
        })
    }

    /// Materializes every active twin counter into a standalone counter.
    pub(super) fn materialize_all_twins(&mut self) {
        for ci in 0..self.countings.len() {
            if self.countings[ci].twin_parent.is_some() {
                self.materialize_twin(ci);
            }
        }
        let bands = &*self.bands;
        for stage in &mut self.countings {
            stage.counter.materialize_from_bs_in(Some(bands));
        }
    }

    /// Materializes only counting stages that still have pending end-of-stream frames to flush,
    /// avoiding single-threaded dense unpack on idle bit-sliced counters during `finish_with`.
    fn materialize_pending_for_end(&mut self) {
        let mut need = vec![false; self.countings.len()];
        for (ci, stage) in self.countings.iter().enumerate() {
            let pending = match &stage.admitter {
                Admitter::All | Admitter::FinePattern { .. } => stage.waiting.is_some(),
                Admitter::SynchronyGate(gate) => gate.has_undecided(),
            };
            if pending {
                need[ci] = true;
            }
        }
        for (ci, &needs) in need.iter().enumerate() {
            if needs && self.countings[ci].twin_parent.is_some() {
                self.materialize_twin(ci);
            }
        }
        let bands = &*self.bands;
        for (ci, stage) in self.countings.iter_mut().enumerate() {
            if need[ci] {
                stage.counter.materialize_from_bs_in(Some(bands));
            }
        }
    }

    /// Whether the counting stage at `index` has recorded a run before, or its detection found
    /// a transition in the newest frame.
    fn has_runs_or_a_transition(&self, index: usize) -> bool {
        let stage = &self.countings[index];
        stage.counter.is_initialized()
            || match stage.detection {
                Detection::Luminance(di) => {
                    self.detections[detection_for(&self.detections, di)].any_transition
                }
                Detection::Red(ri) => self.red_detections[ri].any_transition,
            }
    }

    /// Synchronizes only those bands of twin counters that will undergo pixel-level
    /// queries (`area_of`, `tier_frame`, `flashing_since`, `extended`) on frame `number`,
    /// or materializes any twin whose frame was not recorded through its twin parent.
    fn sync_twins_for_queries(&mut self, number: FrameNumber, window_from: FrameNumber) {
        let frame_px = frame_pixels(self.frame);
        for ci in 0..self.countings.len() {
            let Some(pi) = self.countings[ci].twin_parent else {
                continue;
            };
            if self.countings[ci].fused_recorded_frame != Some(number) {
                // A change of the twin parent alone also ends the sharing. The twin has no such
                // run, and a shared block would give it one.
                if !self.has_runs_or_a_transition(ci) && !self.has_runs_or_a_transition(pi) {
                    continue;
                }
                self.materialize_twin(ci);
                continue;
            }
            let mut sync_from_place = self.countings[ci].place_the_tally_reads(window_from);
            let over_runs = runs_over(self.countings[ci].transition_limit);
            let over_active = self.countings[ci]
                .counter
                .active_pixels(over_runs, window_from);
            let mut sync_all_bands = over_active.is_none();
            if let Some(px) = over_active
                && px > 0
                && (self.countings[ci].needs_any_nonzero_bounds
                    || self.countings[ci].area_checks.is_empty()
                    || self.countings[ci]
                        .area_checks
                        .iter()
                        .any(|&(limit, region)| limit.is_exceeded(px, region)))
            {
                let place = over_runs - 1;
                sync_from_place = Some(sync_from_place.map_or(place, |cur| cur.min(place)));
            }
            for rule in &self.rules {
                if self.counting_for(rule.kinds[0].counting) == ci
                    && let Some(tier) = rule.tier.as_ref()
                    && tier.fused_strength_frame != Some(number)
                {
                    sync_all_bands = true;
                }
                for (state, ext) in rule.kinds.iter().zip(&rule.extended) {
                    let Some(ext) = ext.as_ref() else {
                        continue;
                    };
                    if self.counting_for(state.counting) != ci {
                        continue;
                    }
                    let near_runs = runs_over(ext.near_limit());
                    let near_active = self.countings[ci]
                        .counter
                        .active_pixels(near_runs, window_from);
                    let region = rule.window.map_or(frame_px, Window::field_pixels);
                    if near_active.is_none() {
                        sync_all_bands = true;
                    } else if let Some(px) = near_active
                        && ext
                            .rule()
                            .may_be_near(&rule.rule_set.luminance_flash.area, px, region)
                    {
                        let p = near_runs - 1;
                        sync_from_place = Some(sync_from_place.map_or(p, |cur| cur.min(p)));
                    }
                }
            }
            if !sync_all_bands && sync_from_place.is_none() {
                continue;
            }
            let num_bands = self.countings[ci].counter.num_bands();
            let (parent, child) = if pi < ci {
                let (left, right) = self.countings.split_at_mut(ci);
                (&left[pi], &mut right[0])
            } else {
                let (left, right) = self.countings.split_at_mut(pi);
                (&right[0], &mut left[ci])
            };
            for b in 0..num_bands {
                if child.twin_band_synced[b] == number {
                    continue;
                }
                let needs = sync_all_bands
                    || sync_from_place
                        .is_some_and(|p| child.counter.band_active_at(b, p, window_from));
                if needs {
                    child.counter.sync_twin_band_from(
                        &parent.counter,
                        b,
                        &child.twin_detached[b],
                        &self.bands,
                    );
                    child.twin_band_synced[b] = number;
                }
            }
        }
    }

    /// The index of the counting stage that counts in place of the stage at
    /// `index`: the stand-in while it has one, else the stage itself.
    fn counting_for(&self, index: usize) -> usize {
        self.countings[index].stand_in.unwrap_or(index)
    }

    /// Whether a warning for extended flashing reads the rings of the counting stage at
    /// `index`.
    pub(super) fn extended_reads(&self, index: usize) -> bool {
        self.rules.iter().any(|rule| {
            rule.kinds
                .iter()
                .zip(&rule.extended)
                .any(|(state, ext)| ext.is_some() && self.counting_for(state.counting) == index)
        })
    }

    /// Whether the flash area of the pixels with the runs that put a pixel near the limit must
    /// be measured when `active` pixels of the counting stage at `index` have them: when they
    /// may put a frame near the limit of a warning for extended flashing that reads the stage.
    pub(super) fn near_area_may_matter(&self, index: usize, active: u64) -> bool {
        let frame_px = frame_pixels(self.frame);
        self.rules.iter().any(|rule| {
            let region = rule.window.map_or(frame_px, Window::field_pixels);
            rule.kinds.iter().zip(&rule.extended).any(|(state, ext)| {
                ext.as_ref().is_some_and(|ext| {
                    self.counting_for(state.counting) == index
                        && ext.rule().may_be_near(
                            &rule.rule_set.luminance_flash.area,
                            active,
                            region,
                        )
                })
            })
        })
    }

    /// What the warnings for extended flashing need to know of the bounds of the flash area of the
    /// next `frames`: when each begins, and how many pixels the counting stage at `index` has with
    /// each number of runs or more.
    pub(super) fn near_bounds_needed(
        &self,
        index: usize,
        counting_for: &[usize],
        frames: &[(FrameTime, [u64; 12])],
    ) -> Vec<BoundsNeeded> {
        let mut needed = vec![BoundsNeeded::Nothing; frames.len()];
        for rule in &self.rules {
            rule.add_bounds_needed(
                index,
                counting_for,
                frames,
                frame_pixels(self.frame),
                &mut needed,
            );
        }
        needed
    }

    /// Rebuilds the cached `countings_for` mapping whenever `countings` changes length or
    /// any stage's `stand_in` changes.
    pub(super) fn refresh_countings_for_cache(&mut self) {
        let map: Vec<usize> = (0..self.countings.len())
            .map(|index| self.counting_for(index))
            .collect();
        self.countings_for_cache = Arc::from(map);
    }

    /// [`Self::counting_for`] of every counting stage, in their order (cached, zero heap allocs).
    pub(super) fn countings_for(&self) -> Arc<[usize]> {
        debug_assert_eq!(self.countings_for_cache.len(), self.countings.len());
        debug_assert!(
            self.countings_for_cache
                .iter()
                .enumerate()
                .all(|(i, &mapped)| mapped == self.counting_for(i))
        );
        Arc::clone(&self.countings_for_cache)
    }

    /// Bound motion over the source pictures of all transitions that can
    /// contribute to the sampled count. A qualified gradual excursion
    /// between extrema has no fixed lookback.
    #[expect(
        clippy::too_many_lines,
        reason = "one pass over the rules that caches the changed bounds of each limit for the rules after it"
    )]
    fn bound_concurrent_area(&mut self, number: FrameNumber, window_from: FrameNumber) {
        if !self.code_values.holds_frame_since(number - 1) {
            return;
        }
        let mut cached_changes: Vec<(usize, AreaLimit, u64, Option<Bounds>)> = Vec::new();
        for rule in &mut self.rules {
            let judges_luminance = rule.judges(FlashKind::Luminance);
            let Some(bursts) = &mut rule.small_bursts else {
                continue;
            };
            let detection = &self.detections[detection_for(&self.detections, rule.detection)];
            let changed = if self.same_code_values_as_before {
                None
            } else {
                let region_pixels = rule
                    .window
                    .map_or_else(|| frame_pixels(self.frame), Window::field_pixels);
                let key_area = rule.rule_set.luminance_flash.area;
                if let Some(&(_, _, _, found)) = cached_changes.iter().find(|&&(p, a, r, _)| {
                    p == detection.photometry && a == key_area && r == region_pixels
                }) {
                    found
                } else if let Some((fused_frame, f_area, f_region, found)) =
                    self.photometries[detection.photometry].fused_changed_bounds
                    && fused_frame == number
                    && f_area == key_area
                    && f_region == region_pixels
                {
                    cached_changes.push((detection.photometry, key_area, region_pixels, found));
                    found
                } else {
                    let found = self.code_values.picture_changes(
                        &bursts[0],
                        &self.bands,
                        number,
                        self.photometries[detection.photometry].photometer.table(),
                    );
                    cached_changes.push((detection.photometry, key_area, region_pixels, found));
                    found
                }
            };
            for (kind, bursts) in rule.kinds.iter().zip(bursts) {
                // A state that judges no luminance flashes reads no bound for them.
                if kind.kind == FlashKind::Luminance && !judges_luminance {
                    continue;
                }
                let stage = &self.countings[kind.counting];
                let stage = stage.stand_in.map_or(stage, |index| &self.countings[index]);
                // A no-transition arrival leaves the preceding admission plane in place.
                let admitted = if stage.offered_transitions {
                    stage.admitted_slice(&self.detections, &self.red_detections)
                } else {
                    &[]
                };
                let bounded = kind.kind == FlashKind::Red
                    || detection.luminance_transition == LuminanceTransition::WithinLookback;
                let sampled = bounded
                    && !admitted.is_empty()
                    && (stage.is_admit_all()
                        || stage.admitted_from_detection
                        || self
                            .bands
                            .run(self.bands.of(admitted).collect(), |band| {
                                band.iter().any(Option::is_some)
                            })
                            .contains(&true));
                let sampled_from =
                    sampled.then(|| self.clock.oldest_within(detection.lookback, Edge::Inside));
                let gradual = !bounded && !admitted.is_empty() && {
                    if let Some(any_gradual) = detection.any_gradual {
                        if !any_gradual {
                            false
                        } else if stage.is_admit_all() || stage.admitted_from_detection {
                            true
                        } else {
                            let previous = self.photometries[detection.photometry]
                                .luminance
                                .since(number - 1)
                                .next()
                                .expect("the RGB predecessor has luminance");
                            let jobs: Vec<_> = self
                                .bands
                                .of(admitted)
                                .zip(detection.extrema.bands(&self.bands))
                                .zip(self.bands.of(previous))
                                .enumerate()
                                .filter(|(band_idx, _)| {
                                    detection
                                        .band_gradual
                                        .get(*band_idx)
                                        .copied()
                                        .unwrap_or(true)
                                })
                                .map(|(_, slices)| slices)
                                .collect();
                            self.bands
                                .run(jobs, |((admitted, extrema), previous)| {
                                    admitted.iter().zip(previous).enumerate().any(
                                        |(i, (transition, &old))| {
                                            transition.is_some() && extrema.origin_at(i) != old
                                        },
                                    )
                                })
                                .contains(&true)
                        }
                    } else {
                        let previous = self.photometries[detection.photometry]
                            .luminance
                            .since(number - 1)
                            .next()
                            .expect("the RGB predecessor has luminance");
                        let jobs: Vec<_> = self
                            .bands
                            .of(admitted)
                            .zip(detection.extrema.bands(&self.bands))
                            .zip(self.bands.of(previous))
                            .collect();
                        self.bands
                            .run(jobs, |((admitted, extrema), previous)| {
                                admitted.iter().zip(previous).enumerate().any(
                                    |(i, (transition, &old))| {
                                        transition.is_some() && extrema.origin_at(i) != old
                                    },
                                )
                            })
                            .contains(&true)
                    }
                };
                let from = bursts.include_sources(number, window_from, sampled_from, gradual);
                bursts.observe(number, from, changed);
            }
        }
    }

    /// Hands the transitions of frame `number`, shown at `at`, to the
    /// admission rule of every counting stage that counts on its own, and
    /// counts the runs of every frame whose admission is then decided:
    /// [`Self::count_runs`] while the video goes on.
    #[expect(
        clippy::too_many_lines,
        reason = "the parallel jobs borrow disjoint parts of the same frame until the ordered join"
    )]
    pub(super) fn admit_and_count(&mut self, number: FrameNumber, at: FrameTime) {
        self.part_from_stand_ins(number);
        for history in &mut self.tier_red {
            history.record_frame(&self.red_detections, self.frame.width, number);
        }
        self.count_moving_flashes(number, at);
        let window_from = self.clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
        self.sync_twins_for_queries(number, window_from);
        let clock = &self.clock;
        let within = |interval| clock.oldest_within(interval, Edge::Inside);
        let (frame, detections, red_detections) =
            (self.frame, &self.detections, &self.red_detections);
        let bands = &*self.bands;
        // Each count and stage keeps state and buffers of its own and reads
        // the frame's transitions alone, so they take the frame at the same
        // time, and each stage counts its first decided frame right away. A
        // stage that a stand-in counts for is offered nothing and decides no
        // frame.
        let cohorts = self.red_cohorts.len();
        let next = self.offered_end.filter(|t| {
            self.pass.uses_bounds()
                && t.time_base == at.timestamp.time_base
                && t.pts > at.timestamp.pts
        });
        let counting_for = self.countings_for();
        let mut early: Vec<Vec<&mut super::rule_state::RuleState>> =
            (0..self.countings.len()).map(|_| Vec::new()).collect();
        let mut blocked = vec![false; self.countings.len()];
        for rule in &mut self.rules {
            let kind = &rule.kinds[0];
            let index = counting_for[kind.counting];
            blocked[index] |= rule.small_bursts.is_some() || !kind.cohorts.is_empty();
            early[index].push(rule);
        }
        let deferred_ri = self.lazy_red_share.as_ref().map(|l| l.red_detection);
        let jobs: Vec<Admitting<'_>> = self
            .red_cohorts
            .iter_mut()
            .map(Admitting::Cohort)
            .chain(
                self.countings
                    .iter_mut()
                    .zip(early)
                    .enumerate()
                    .map(|(i, (stage, targets))| Admitting::Stage(i, stage, targets)),
            )
            .collect();
        let all_trivial = jobs.len() <= 6
            && jobs.iter().all(|job| match job {
                Admitting::Cohort(cohort) => {
                    deferred_ri == Some(cohort.settings.detection)
                        || !red_detections[cohort.settings.detection]
                            .frame_transitions()
                            .any
                }
                Admitting::Stage(_, stage, _) => {
                    stage.stand_in.is_some()
                        || (stage.is_admit_all() && stage.fused_recorded_frame == Some(number))
                }
            });
        let run_job = |scratch: &mut Scratch, job: Admitting<'_>| match job {
            Admitting::Cohort(cohort) => {
                if deferred_ri == Some(cohort.settings.detection) {
                    cohort.count = 0;
                    cohort.area = None;
                    return None;
                }
                let arrival = Arrival {
                    at,
                    window_from,
                    merge_from: cohort.settings.merge_interval.map(within),
                };
                cohort.advance(
                    &red_detections[cohort.settings.detection],
                    number,
                    arrival,
                    frame,
                    bands,
                );
                None
            }
            Admitting::Stage(index, stage, mut targets) => {
                if stage.stand_in.is_none() {
                    let arrival = Arrival {
                        at,
                        window_from,
                        merge_from: stage.merge_interval.map(within),
                    };
                    let mut found = match stage.detection {
                        Detection::Luminance(index) => {
                            detections[detection_for(detections, index)].frame_transitions()
                        }
                        Detection::Red(index) => red_detections[index].frame_transitions(),
                    };
                    if found.any
                        && let AdmissionRule::SynchronyGate {
                            within: gap,
                            window,
                            limit,
                        } = stage.admission
                        && within(gap) == number
                        && next.is_some_and(|t| clock.is_longer_apart(at.timestamp, t, gap))
                        && found.dir_counts.is_some_and(|counts| {
                            counts
                                .into_iter()
                                .all(|n| !limit.is_exceeded(n as u64, window.field_pixels()))
                        })
                    {
                        found.any = false;
                        found.dir_counts = Some([0, 0]);
                    }
                    stage.offer(
                        found,
                        number,
                        arrival,
                        stage.admission.interval().map(within),
                        frame,
                        bands,
                    );
                }
                let first =
                    stage.count_next(false, frame, detections, red_detections, self.gate, bands);
                if first.is_none()
                    || blocked[index]
                    || targets.is_empty()
                    || !matches!(stage.detection, Detection::Luminance(_))
                    || !stage.is_admit_all()
                {
                    return first;
                }
                let mut next = first;
                while let Some(counted) = next {
                    let measurements = core::mem::take(&mut stage.measurements);
                    let mut frame = CountedFrame {
                        counted,
                        stage,
                        size: self.frame,
                        gate: self.gate,
                        clock: &self.clock,
                        detections: &self.detections,
                        red_detections: &self.red_detections,
                        photometries: &self.photometries,
                        red_cohorts: &[],
                        scratch,
                        boxes: self.boxes,
                        packed_balance: None,
                        balanced_cache: BalancedCache::Unmeasured,
                        bands: &self.bands,
                        tier_red: &self.tier_red,
                        measurements,
                    };
                    for rule in &mut targets {
                        rule.take_counted(&mut frame, |state| {
                            counting_for[state.counting] == index
                        });
                    }
                    stage.measurements = frame.measurements;
                    next = stage.count_next(
                        false,
                        self.frame,
                        &self.detections,
                        &self.red_detections,
                        self.gate,
                        &self.bands,
                    );
                }
                None
            }
        };
        let mut first = if all_trivial {
            let mut scratch = Scratch::default();
            jobs.into_iter()
                .map(|job| run_job(&mut scratch, job))
                .collect()
        } else {
            bands.run_scratch(jobs, Scratch::default, run_job)
        };
        let first = first.split_off(cohorts);
        self.map_the_twins();
        // Counting a frame changes nothing the bound reads, and the rule sets
        // read the bound.
        self.bound_concurrent_area(number, window_from);
        self.take_counted(first, false);
        if let Some(mut lazy) = self.lazy_red_share.take() {
            let pi = lazy.photometry;
            let any_red_own = self.photometries[pi]
                .summaries
                .last()
                .is_some_and(|s| s.any_red_own);
            let mut red_pop = 0_u32;
            let mut red_bands: Vec<super::lazy_red_share::RedBitBand> = Vec::new();
            if any_red_own {
                let sat = self.photometries[pi].saturated_red.now();
                let mut words = vec![0_u64; sat.len().div_ceil(64)];
                pack_bools_into_bits(sat, &mut words);
                red_pop = words.iter().map(|word| word.count_ones()).sum();
                if red_pop > 0 {
                    red_bands.push(super::lazy_red_share::RedBitBand { w0: 0, words });
                }
            }
            let clock = &self.clock;
            let red_cohorts = &self.red_cohorts;
            lazy.record_frame(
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
            self.lazy_red_share = Some(lazy);
        }
    }

    /// The longest merge interval of the stages that a stand-in counts for.
    pub(super) fn shares_a_count_until(&self) -> Option<Interval> {
        self.countings
            .iter()
            .filter(|stage| stage.stand_in.is_some())
            .filter_map(|stage| stage.merge_interval)
            .reduce(|one, other| {
                if other.is_longer_than(one) {
                    other
                } else {
                    one
                }
            })
    }

    /// Lets every stage whose runs can merge from frame `number` on count on
    /// its own, from the runs its stand-in counted up to the frame before.
    /// A run of frame `number` can merge when an earlier frame is within the
    /// stage's merge interval.
    pub(super) fn part_from_stand_ins(&mut self, number: FrameNumber) {
        let mut any_detached = false;
        for index in 0..self.countings.len() {
            let stage = &self.countings[index];
            let (Some(stand_in), Some(merge_interval)) = (stage.stand_in, stage.merge_interval)
            else {
                continue;
            };
            if self.clock.oldest_within(merge_interval, Edge::Inside) == number {
                continue;
            }
            if let Some(pi) = self.countings[stand_in].twin_parent
                && self.countings[pi].counter.is_initialized()
            {
                self.countings[stand_in]
                    .counter
                    .ensure_allocated(&self.bands);
                let num_bands = self.countings[stand_in].twin_detached.len();
                let [child, parent] = self
                    .countings
                    .get_disjoint_mut([stand_in, pi])
                    .expect("distinct twin stages");
                for b in 0..num_bands {
                    child.counter.sync_twin_band_from(
                        &parent.counter,
                        b,
                        &child.twin_detached[b],
                        &self.bands,
                    );
                }
            }
            let stand_in = &mut self.countings[stand_in];
            // A stage that merges fast flashes keeps no close leading edges.
            let counter = stand_in.counter.separate_for_merging(
                Some(merge_interval)
                    == crate::rule_set::ISO_9241_391.luminance_flash.merge_interval,
            );
            let admitter = stand_in.admitter.clone();
            let run_tally = stand_in.run_tally.clone();
            let stage = &mut self.countings[index];
            stage.counter = counter;
            stage.run_tally = run_tally;
            stage.admitter = admitter;
            stage.stand_in = None;
            any_detached = true;
        }
        if any_detached {
            self.refresh_countings_for_cache();
        }
    }

    /// Counts the runs of every frame whose admission is decided, and has
    /// every rule set that reads the counting stage hold the frame against
    /// its limits, which opens, extends or closes its failures and warnings:
    /// [`RuleState::take_counted`]. Once the video has `ended`, every frame
    /// is decided.
    pub(super) fn count_runs(&mut self, ended: bool) {
        if ended {
            self.materialize_pending_for_end();
        }
        let (frame, detections, red_detections) =
            (self.frame, &self.detections, &self.red_detections);
        let (gate, bands) = (self.gate, &*self.bands);
        let first = bands.run(self.countings.iter_mut().collect(), |stage| {
            stage.count_next(ended, frame, detections, red_detections, gate, bands)
        });
        self.map_the_twins();
        self.take_counted(first, ended);
    }

    /// Adds the runs that start at the frame the stages have just counted to the map of each twin.
    /// The parent has counted the frame too, because both count each frame as it arrives.
    fn map_the_twins(&mut self) {
        for index in 0..self.countings.len() {
            let stage = &mut self.countings[index];
            let Some((number, reported)) = stage.twin_to_map.take() else {
                continue;
            };
            let parent = stage.twin_parent.expect("only a twin waits for its parent");
            let [twin, parent] = self
                .countings
                .get_disjoint_mut([index, parent])
                .expect("a twin is not its own parent");
            let tally = twin.tally.as_mut().expect("a stage with a map");
            let shared = (&mut parent.counter, twin.twin_detached.as_slice());
            tally.take_twin(&mut twin.counter, shared, number, reported, &self.bands);
        }
    }
}

/// Outcome of K-frame L2-hot `Phase 1b` for WCAG's luminance `FinePattern` stage on frame `f`.
pub(super) enum WcagPhase1bFrame {
    /// `Phase 1b` recorded and resolved this frame (passing or failing) using exact 16×16
    /// coarse bounds and 41-frame `spill` historical queries.
    Resolved {
        ci: usize,
        admitted_any: bool,
        admitted_gradual: bool,
        count: CountFound,
        failure: Option<(
            super::spans::OverTheLimit,
            bool,
            Option<crate::flash::balance::BalancedTransitions>,
        )>,
    },
}

/// One Trace 2024 luminance frame decided and resolved in zero-unpack L2-hot `Phase 1b`.
#[derive(Clone, Copy)]
pub(super) struct TracePhase1bDecided {
    pub(super) at: FrameTime,
    pub(super) count: CountFound,
    pub(super) failure: Option<super::rule_state::TraceBatchFailure>,
}

impl Analyzer {
    /// Advances all non-`AdmitAll` counting stages (`FinePattern` and `SynchronyGate`),
    /// updates `SmallBursts` concurrent-area bounds, and feeds their counted frames into
    /// rule states for one frame of a multi-frame All-6 batch without
    /// reading dense `detections[*].transitions` planes.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "ordered per-frame admission, SmallBursts update and rule evaluation for WCAG and Trace inside batch_all6"
    )]
    pub(super) fn advance_phase2_admitted_stages(
        &mut self,
        number: FrameNumber,
        at: FrameTime,
        window_from: FrameNumber,
        next_ts: Option<crate::frame::Timestamp>,
        packed_wcag: PackedWcagInput<'_>,
        wcag_phase1b: &[Option<WcagPhase1bFrame>; 2],
        mut packed_trace: (usize, Vec<Option<PackedBandBits>>, [usize; 2], bool),
        trace_phase1b: [Option<(usize, &[TracePhase1bDecided])>; 2],
        sparse_red: &[SparseRedInput<'_>],
        photo_changed: &[Option<Bounds>],
        unpack_scratch: &mut Vec<Option<Direction>>,
    ) {
        let width = self.frame.width;
        let height = self.frame.height;
        let pixels = width * height;
        let words_per_row = width.div_ceil(64);
        let clock = &self.clock;
        let within = |interval| clock.oldest_within(interval, Edge::Inside);
        let next = next_ts.filter(|t| {
            self.pass.uses_bounds()
                && t.time_base == at.timestamp.time_base
                && t.pts > at.timestamp.pts
        });
        let counting_for = self.countings_for();

        let unpack_into = |packed: &[Option<PackedBandBits>],
                           filtered: Option<&[Option<PackedBandBits>]>,
                           dst: &mut Vec<Option<Direction>>| {
            dst.clear();
            dst.resize(pixels, None);
            for (band, orig_opt) in packed.iter().enumerate() {
                let src = filtered
                    .and_then(|fb| fb[band].as_ref())
                    .or(orig_opt.as_ref());
                let Some((rise_b, fall_b)) = src else {
                    continue;
                };
                let start_row = band * crate::bands::BAND_ROWS;
                let rows = crate::bands::BAND_ROWS.min(height - start_row);
                for r in 0..rows {
                    let w_off = r * words_per_row;
                    let p_off = (start_row + r) * width;
                    for wi in 0..words_per_row {
                        let mut rb = rise_b[w_off + wi];
                        let base = p_off + (wi << 6);
                        while rb != 0 {
                            let b = rb.trailing_zeros() as usize;
                            rb &= rb - 1;
                            dst[base + b] = Some(Direction::Rising);
                        }
                        let mut fb = fall_b[w_off + wi];
                        while fb != 0 {
                            let b = fb.trailing_zeros() as usize;
                            fb &= fb - 1;
                            dst[base + b] = Some(Direction::Falling);
                        }
                    }
                }
            }
        };

        let mut admitted_gradual_by_ci = vec![false; self.countings.len()];
        let mut admitted_sampled_by_ci = vec![false; self.countings.len()];
        let mut wcag_packed_filtered: Option<(usize, Option<Vec<Option<PackedBandBits>>>)> = None;
        let mut wcag_resolved: [WcagResolvedSlot; 2] = [None, None];
        let mut first_counted: Vec<(usize, Option<Counted>)> = Vec::new();

        for ci in 0..self.countings.len() {
            if self.countings[ci].stand_in.is_some() || self.countings[ci].is_admit_all() {
                continue;
            }
            let mut handled_wcag = false;
            for (slot, wp) in wcag_phase1b.iter().enumerate() {
                if let Some(WcagPhase1bFrame::Resolved {
                    ci: wci,
                    admitted_any,
                    admitted_gradual,
                    count,
                    failure,
                }) = *wp
                    && wci == ci
                {
                    admitted_sampled_by_ci[ci] = admitted_any;
                    admitted_gradual_by_ci[ci] = admitted_gradual;
                    wcag_resolved[slot] = Some((ci, count, failure));
                    handled_wcag = true;
                    break;
                }
            }
            if handled_wcag {
                continue;
            }
            if trace_phase1b
                .iter()
                .any(|tp| matches!(*tp, Some((tci, _)) if tci == ci))
            {
                continue;
            }
            let arrival = Arrival {
                at,
                window_from,
                merge_from: self.countings[ci].merge_interval.map(within),
            };
            let detection = self.countings[ci].detection;
            let admission = self.countings[ci].admission;
            match admission {
                AdmissionRule::FinePattern(filter) => match detection {
                    Detection::Luminance(di) => {
                        debug_assert_eq!(di, packed_wcag.0, "WCAG luminance detection matches");
                        let (_, packed, gradual_bits, dir_counts, any) = packed_wcag;
                        if !any {
                            let stage = &mut self.countings[ci];
                            stage.offered_transitions = false;
                            stage.admitted_from_detection = true;
                            stage.waiting = Some(Waiting {
                                number,
                                arrival,
                                has_transitions: false,
                            });
                        } else if filter.supports_word_filter() && crate::bands::BAND_ROWS == 16 {
                            let stage = &mut self.countings[ci];
                            stage.counter.ensure_allocated(&self.bands);
                            let (plan, rings) = stage
                                .counter
                                .prepare_fused_record(
                                    number,
                                    arrival.window_from,
                                    arrival.merge_from,
                                    &self.bands,
                                )
                                .expect("allocated counter prepares fused record");
                            let out = filter.filter_packed_words(
                                packed,
                                gradual_bits,
                                dir_counts[0] > 0 && dir_counts[1] > 0,
                                self.frame,
                                &self.bands,
                                plan,
                                rings,
                            );
                            stage.counter.finish_fused_record(plan, out.recorded);
                            stage.fused_recorded_frame = Some(number);
                            if let Admitter::FinePattern { dropped, .. } = &mut stage.admitter {
                                *dropped |= out.dropped_any;
                            }
                            if let Some(tally) = &mut stage.tally {
                                let reported = self.gate.reports(at);
                                tally.take(&mut stage.counter, number, reported, &self.bands);
                            }
                            stage.offered_transitions = true;
                            stage.admitted_from_detection = false;
                            admitted_gradual_by_ci[ci] = out.admitted_gradual;
                            admitted_sampled_by_ci[ci] = out.admitted_any;
                            wcag_packed_filtered =
                                Some((ci, out.dropped_any.then_some(out.filtered_bands)));
                            stage.waiting = Some(Waiting {
                                number,
                                arrival,
                                has_transitions: true,
                            });
                        } else {
                            unpack_into(packed, None, unpack_scratch);
                            let stage = &mut self.countings[ci];
                            #[cfg(test)]
                            {
                                stage.frames_filtered_by_pixel += 1;
                            }
                            let (dropped_any, kept_same) = filter.admit_fast(
                                unpack_scratch,
                                None,
                                Some(dir_counts),
                                self.frame,
                                &mut stage.scratch,
                                &mut stage.admitted,
                                &self.bands,
                            );
                            if kept_same {
                                stage.admitted.clear();
                                stage.admitted.extend_from_slice(unpack_scratch);
                            }
                            if let Admitter::FinePattern { dropped, .. } = &mut stage.admitter {
                                *dropped |= dropped_any;
                            }
                            stage.offered_transitions = true;
                            stage.admitted_from_detection = false;
                            admitted_sampled_by_ci[ci] = stage.admitted.iter().any(Option::is_some);
                            let mut adm_grad = false;
                            for (band, g_opt) in gradual_bits.iter().enumerate() {
                                let Some(gbits) = g_opt else {
                                    continue;
                                };
                                let start_row = band * crate::bands::BAND_ROWS;
                                let rows = crate::bands::BAND_ROWS.min(height - start_row);
                                'band_g: for r in 0..rows {
                                    let w_off = r * words_per_row;
                                    let p_off = (start_row + r) * width;
                                    for wi in 0..words_per_row {
                                        let mut gb = gbits[w_off + wi];
                                        let base = p_off + (wi << 6);
                                        while gb != 0 {
                                            let b = gb.trailing_zeros() as usize;
                                            gb &= gb - 1;
                                            if stage.admitted[base + b].is_some() {
                                                adm_grad = true;
                                                break 'band_g;
                                            }
                                        }
                                    }
                                }
                                if adm_grad {
                                    break;
                                }
                            }
                            admitted_gradual_by_ci[ci] = adm_grad;
                            stage.waiting = Some(Waiting {
                                number,
                                arrival,
                                has_transitions: true,
                            });
                        }
                    }
                    Detection::Red(ri) => {
                        let (_, events, dir_counts) = sparse_red
                            .iter()
                            .find(|&&(id, ..)| id == ri)
                            .copied()
                            .expect("WCAG red detection present in batch");
                        if events.is_empty() {
                            let stage = &mut self.countings[ci];
                            stage.offered_transitions = false;
                            stage.admitted_from_detection = true;
                            stage.waiting = Some(Waiting {
                                number,
                                arrival,
                                has_transitions: false,
                            });
                        } else if dir_counts[0] == 0 || dir_counts[1] == 0 {
                            let stage = &mut self.countings[ci];
                            stage.counter.record_sparse_events(
                                events,
                                number,
                                arrival.window_from,
                                arrival.merge_from,
                                &self.bands,
                            );
                            stage.fused_recorded_frame = Some(number);
                            if let Some(tally) = &mut stage.tally {
                                let reported = self.gate.reports(at);
                                tally.take(&mut stage.counter, number, reported, &self.bands);
                            }
                            stage.offered_transitions = true;
                            stage.admitted_from_detection = false;
                            admitted_sampled_by_ci[ci] = true;
                            stage.waiting = Some(Waiting {
                                number,
                                arrival,
                                has_transitions: true,
                            });
                        } else if filter.supports_word_filter() && crate::bands::BAND_ROWS == 16 {
                            let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
                            let band_pixels = width * crate::bands::BAND_ROWS;
                            let mut packed_red: Vec<Option<PackedBandBits>> = vec![None; num_bands];
                            for &(px, dir) in events {
                                let band = px / band_pixels;
                                let local_px = px - band * band_pixels;
                                let r = local_px / width;
                                let col = local_px - r * width;
                                let entry = packed_red[band].get_or_insert_with(|| {
                                    let b_rows = crate::bands::BAND_ROWS
                                        .min(height - band * crate::bands::BAND_ROWS);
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
                            let empty_gradual: Vec<Option<Vec<u64>>> = vec![None; num_bands];
                            let stage = &mut self.countings[ci];
                            stage.counter.ensure_allocated(&self.bands);
                            let (plan, rings) = stage
                                .counter
                                .prepare_fused_record(
                                    number,
                                    arrival.window_from,
                                    arrival.merge_from,
                                    &self.bands,
                                )
                                .expect("allocated counter prepares fused record");
                            let out = filter.filter_packed_words(
                                &packed_red,
                                &empty_gradual,
                                true,
                                self.frame,
                                &self.bands,
                                plan,
                                rings,
                            );
                            stage.counter.finish_fused_record(plan, out.recorded);
                            stage.fused_recorded_frame = Some(number);
                            if let Admitter::FinePattern { dropped, .. } = &mut stage.admitter {
                                *dropped |= out.dropped_any;
                            }
                            if let Some(tally) = &mut stage.tally {
                                let reported = self.gate.reports(at);
                                tally.take(&mut stage.counter, number, reported, &self.bands);
                            }
                            stage.offered_transitions = true;
                            stage.admitted_from_detection = false;
                            admitted_sampled_by_ci[ci] = out.admitted_any;
                            stage.waiting = Some(Waiting {
                                number,
                                arrival,
                                has_transitions: true,
                            });
                        } else {
                            unpack_scratch.clear();
                            unpack_scratch.resize(pixels, None);
                            for &(px, dir) in events {
                                unpack_scratch[px] = Some(dir);
                            }
                            let stage = &mut self.countings[ci];
                            #[cfg(test)]
                            {
                                stage.frames_filtered_by_pixel += 1;
                            }
                            let (dropped_any, kept_same) = filter.admit_fast(
                                unpack_scratch,
                                None,
                                Some(dir_counts),
                                self.frame,
                                &mut stage.scratch,
                                &mut stage.admitted,
                                &self.bands,
                            );
                            if kept_same {
                                stage.admitted.clear();
                                stage.admitted.extend_from_slice(unpack_scratch);
                            }
                            if let Admitter::FinePattern { dropped, .. } = &mut stage.admitter {
                                *dropped |= dropped_any;
                            }
                            stage.offered_transitions = true;
                            stage.admitted_from_detection = false;
                            admitted_sampled_by_ci[ci] = stage.admitted.iter().any(Option::is_some);
                            stage.waiting = Some(Waiting {
                                number,
                                arrival,
                                has_transitions: true,
                            });
                        }
                    }
                },
                AdmissionRule::SynchronyGate {
                    within: gap,
                    window,
                    limit,
                } => {
                    let sync_from = within(gap);
                    let single_frame_reject = |counts: [usize; 2]| -> bool {
                        sync_from == number
                            && next.is_some_and(|t| clock.is_longer_apart(at.timestamp, t, gap))
                            && counts
                                .into_iter()
                                .all(|n| !limit.is_exceeded(n as u64, window.field_pixels()))
                    };
                    match detection {
                        Detection::Luminance(di) => {
                            debug_assert_eq!(
                                di, packed_trace.0,
                                "Trace luminance detection matches"
                            );
                            let dir_counts = packed_trace.2;
                            let any = packed_trace.3;
                            let stage = &mut self.countings[ci];
                            stage.offered_transitions = false;
                            let Admitter::SynchronyGate(gate) = &mut stage.admitter else {
                                unreachable!()
                            };
                            if !any || single_frame_reject(dir_counts) {
                                gate.push_packed(number, sync_from, arrival, Vec::new(), [0, 0]);
                            } else {
                                let moved = core::mem::take(&mut packed_trace.1);
                                gate.push_packed(number, sync_from, arrival, moved, dir_counts);
                            }
                        }
                        Detection::Red(ri) => {
                            let (_, events, dir_counts) = sparse_red
                                .iter()
                                .find(|&&(id, ..)| id == ri)
                                .copied()
                                .expect("Trace red detection present in batch");
                            let stage = &mut self.countings[ci];
                            stage.offered_transitions = false;
                            let Admitter::SynchronyGate(gate) = &mut stage.admitter else {
                                unreachable!()
                            };
                            if events.is_empty() || single_frame_reject(dir_counts) {
                                gate.push_packed(number, sync_from, arrival, Vec::new(), [0, 0]);
                            } else if self.frame.width.is_multiple_of(64)
                                && crate::bands::BAND_ROWS == 16
                            {
                                let width = self.frame.width;
                                let height = self.frame.height;
                                let words_per_row = width / 64;
                                let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
                                let mut packed: Vec<
                                    Option<crate::flash::admission::PackedBandBits>,
                                > = vec![None; num_bands];
                                for &(px, dir) in events {
                                    let row = px / width;
                                    let col = px % width;
                                    let band = row / crate::bands::BAND_ROWS;
                                    let local_row = row % crate::bands::BAND_ROWS;
                                    let rows_in_band = crate::bands::BAND_ROWS
                                        .min(height - band * crate::bands::BAND_ROWS);
                                    let (rising, falling) = packed[band].get_or_insert_with(|| {
                                        (
                                            vec![0_u64; rows_in_band * words_per_row],
                                            vec![0_u64; rows_in_band * words_per_row],
                                        )
                                    });
                                    let word_idx = local_row * words_per_row + (col >> 6);
                                    let bit = 1_u64 << (col & 63);
                                    match dir {
                                        Direction::Rising => rising[word_idx] |= bit,
                                        Direction::Falling => falling[word_idx] |= bit,
                                    }
                                }
                                gate.push_packed(number, sync_from, arrival, packed, dir_counts);
                            } else {
                                unpack_scratch.clear();
                                unpack_scratch.resize(pixels, None);
                                for &(px, dir) in events {
                                    unpack_scratch[px] = Some(dir);
                                }
                                gate.push(
                                    number,
                                    sync_from,
                                    arrival,
                                    unpack_scratch,
                                    true,
                                    Some(dir_counts),
                                    &self.bands,
                                );
                            }
                        }
                    }
                }
                AdmissionRule::All => unreachable!(),
            }
            let counted = self.countings[ci].count_next(
                false,
                self.frame,
                &self.detections,
                &self.red_detections,
                self.gate,
                &self.bands,
            );
            first_counted.push((ci, counted));
        }

        // Update `SmallBursts` concurrent-area bounds (e.g. WCAG) before `rule.take_counted`.
        for rule in &mut self.rules {
            let judges_luminance = rule.judges(FlashKind::Luminance);
            let Some(bursts) = &mut rule.small_bursts else {
                continue;
            };
            let det = &self.detections[detection_for(&self.detections, rule.detection)];
            let changed = if self.same_code_values_as_before {
                None
            } else {
                photo_changed[det.photometry]
            };
            for (kind, bursts) in rule.kinds.iter().zip(bursts) {
                if kind.kind == FlashKind::Luminance && !judges_luminance {
                    continue;
                }
                let ci = counting_for[kind.counting];
                let bounded = kind.kind == FlashKind::Red
                    || det.luminance_transition == LuminanceTransition::WithinLookback;
                let sampled = bounded && admitted_sampled_by_ci[ci];
                let sampled_from =
                    sampled.then(|| self.clock.oldest_within(det.lookback, Edge::Inside));
                let gradual = !bounded && admitted_gradual_by_ci[ci];
                let from = bursts.include_sources(number, window_from, sampled_from, gradual);
                bursts.observe(number, from, changed);
            }
        }

        // Feed resolved `Phase 1b` WCAG frames (luminance & red) directly into WCAG rules (~5 ns!).
        for (slot, res) in wcag_resolved.into_iter().enumerate() {
            if let Some((wci, resolved_count, resolved_failure)) = res {
                for rule in &mut self.rules {
                    let only_small = rule
                        .small_bursts
                        .as_ref()
                        .is_some_and(|bursts| bursts[slot].covers(window_from));
                    let c = if only_small {
                        CountFound::default()
                    } else {
                        resolved_count
                    };
                    let f_opt = if only_small { None } else { resolved_failure };
                    rule.take_counted_wcag_batch_resolved(
                        wci,
                        &counting_for,
                        at,
                        c,
                        f_opt,
                        &self.red_cohorts,
                        self.gate,
                    );
                }
            }
        }

        // Feed resolved `Phase 1b` Trace frames (luminance & red) directly into Trace rules (~5 ns!).
        let frame_px = frame_pixels(self.frame);
        for (tci, decided) in trace_phase1b.into_iter().flatten() {
            for dec in decided {
                for rule in &mut self.rules {
                    rule.take_counted_trace_batch_resolved(
                        tci,
                        &counting_for,
                        dec.at,
                        dec.count,
                        dec.failure,
                        frame_px,
                        self.gate,
                    );
                }
            }
        }

        // Feed counted frames of Set B stages into rules in stage order.
        for (ci, first) in first_counted {
            let packed_bal = wcag_packed_filtered
                .as_ref()
                .filter(|(wci, _)| *wci == ci)
                .map(|(_, filt)| (packed_wcag.1, filt.as_deref()));
            let mut next = first;
            while let Some(counted) = next {
                let stage = &mut self.countings[ci];
                let measurements = core::mem::take(&mut stage.measurements);
                let mut frame = CountedFrame {
                    counted,
                    stage,
                    size: self.frame,
                    gate: self.gate,
                    clock: &self.clock,
                    detections: &self.detections,
                    red_detections: &self.red_detections,
                    photometries: &self.photometries,
                    red_cohorts: &self.red_cohorts,
                    scratch: &mut self.scratch,
                    boxes: self.boxes,
                    packed_balance: packed_bal,
                    balanced_cache: BalancedCache::Unmeasured,
                    bands: &self.bands,
                    tier_red: &self.tier_red,
                    measurements,
                };
                for rule in &mut self.rules {
                    rule.take_counted(&mut frame, |state| counting_for[state.counting] == ci);
                }
                let measurements = frame.measurements;
                self.countings[ci].measurements = measurements;
                next = self.countings[ci].count_next(
                    false,
                    self.frame,
                    &self.detections,
                    &self.red_detections,
                    self.gate,
                    &self.bands,
                );
            }
        }
    }

    /// Has the rule sets take `first`, the first frame each counting stage
    /// counted, in the order of the stages, and counts each further frame
    /// of a stage after they took its previous one. A stage counts in its
    /// own rings and buffers, and the rule sets that read one stage's frames
    /// touch no other stage, so the first frames could be counted at the
    /// same time.
    fn take_counted(&mut self, first: Vec<Option<Counted>>, ended: bool) {
        let counting_for = self.countings_for();
        for ((index, stage), first) in self.countings.iter_mut().enumerate().zip(first) {
            let mut next = first;
            while let Some(counted) = next {
                let measurements = core::mem::take(&mut stage.measurements);
                let mut frame = CountedFrame {
                    counted,
                    stage,
                    size: self.frame,
                    gate: self.gate,
                    clock: &self.clock,
                    detections: &self.detections,
                    red_detections: &self.red_detections,
                    photometries: &self.photometries,
                    red_cohorts: &self.red_cohorts,
                    scratch: &mut self.scratch,
                    boxes: self.boxes,
                    packed_balance: None,
                    balanced_cache: BalancedCache::Unmeasured,
                    bands: &self.bands,
                    tier_red: &self.tier_red,
                    measurements,
                };
                for rule in &mut self.rules {
                    rule.take_counted(&mut frame, |state| counting_for[state.counting] == index);
                }
                stage.measurements = frame.measurements;
                next = stage.count_next(
                    ended,
                    self.frame,
                    &self.detections,
                    &self.red_detections,
                    self.gate,
                    &self.bands,
                );
            }
        }
    }
}

/// A count or a counting stage that takes the transitions of a frame.
enum Admitting<'a> {
    Cohort(&'a mut red_cohorts::Cohorts),
    Stage(
        usize,
        &'a mut CountingStage,
        Vec<&'a mut super::rule_state::RuleState>,
    ),
}
