//! Admission and counting: the stage that admits a frame's transitions under an admission
//! rule and counts the runs of each pixel, how the analysis sets one up and runs it for a
//! frame, and the counted frame as the rule sets read it.

use crate::bands::Bands;
use crate::flash::admission::{FinePatternFilter, FrameSize, Scratch, SynchronyGate};
use crate::flash::balance::{BalancedTransitions, Boxes};
use crate::flash::clock::{Clock, Edge, FrameNumber};
use crate::flash::counting::{Bounds, Counter, FlashArea, RunReadings};
use crate::flash::detection::Direction;
use crate::frame::FrameFormat;
use crate::rule_set::{
    Admission, AreaLimit, COUNTING_WINDOW, FlashKind, FlashRule, Interval, LuminanceTransition,
    Region,
};
use crate::viewing_condition::{ViewingCondition, Window};

use super::Analyzer;
use super::red_cohorts;
use super::result::FrameTime;
use super::rule_state::{frame_pixels, runs_over};
use super::spans::Gate;
use super::stages::{
    Detection, DetectionStage, FrameTransitions, PhotometryStage, RedDetectionStage, detection_for,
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
    /// `viewing_condition`.
    pub(super) fn of(
        rule: &FlashRule,
        viewing_condition: ViewingCondition,
        format: &FrameFormat,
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
                window: window_of(rule.area.region, viewing_condition, format).unwrap_or(Window {
                    width: format.width,
                    height: format.height,
                }),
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

/// The window `region` stands for on frames of `format`, or `None` for the
/// whole frame.
pub(super) fn window_of(
    region: Region,
    viewing_condition: ViewingCondition,
    format: &FrameFormat,
) -> Option<Window> {
    match region {
        Region::WholeFrame => None,
        Region::Window {
            width,
            height,
            stated,
        } => Some(viewing_condition.window(width, height, stated, format.width, format.height)),
    }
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
#[derive(Debug)]
pub(super) struct CountingStage {
    pub(super) detection: Detection,
    pub(super) transition_limit: u32,
    /// Every transition limit a rule set counting here asks the rings about:
    /// the transition limit itself, and the one of a relaxed tier. Sorted,
    /// each once.
    limits: Vec<u32>,
    /// The fewest frames between leading edges that a rule set counting
    /// here reads leniently, when one does.
    leading_edges: Option<u32>,
    merge_interval: Option<Interval>,
    admission: AdmissionRule,
    admitter: Admitter,
    /// The admitted transitions of the frame that is counted next.
    pub(super) admitted: Vec<Option<Direction>>,
    /// The frame that is counted next, under an admission rule that decides
    /// a frame as it arrives.
    waiting: Option<Waiting>,
    pub(super) counter: Counter,
    measurements: Measurements,
    /// The stage that counts in place of this one, which merges fast
    /// flashes, while no two frames have come within its merge interval:
    /// until then no run can merge, and the stage named here, the same but
    /// without a merge interval, has the same runs. `None` once this stage
    /// counts on its own. See
    /// `docs/adr/0123-rule-sets-share-a-counting-stage-while-their-runs-are-the-same.md`.
    pub(super) stand_in: Option<usize>,
}

impl CountingStage {
    /// Takes the transitions of the frame `number`. `synchronised_from` is
    /// the oldest frame within the synchrony interval before it, under an
    /// admission rule with such an interval. The fine pattern test runs on
    /// the threads of `bands`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the frame's transitions and times, and the buffers and threads the admission rules work with; a struct would be built for this call alone"
    )]
    fn offer(
        &mut self,
        found: FrameTransitions<'_>,
        number: FrameNumber,
        arrival: Arrival,
        synchronised_from: Option<FrameNumber>,
        frame: FrameSize,
        scratch: &mut Scratch,
        bands: &Bands,
    ) {
        let waiting = Waiting {
            number,
            arrival,
            has_transitions: found.any,
        };
        match &mut self.admitter {
            Admitter::All => {
                // Borrow the detection stage's transitions slice directly during
                // `count_next` and `bound_concurrent_area` without copying.
                self.waiting = Some(waiting);
            }
            Admitter::FinePattern { filter, dropped } => {
                if found.any {
                    *dropped |=
                        filter.admit(found.of_pixels, frame, scratch, &mut self.admitted, bands);
                }
                self.waiting = Some(waiting);
            }
            Admitter::SynchronyGate(gate) => gate.push(
                number,
                synchronised_from.expect("the gate has a synchrony interval"),
                arrival,
                found.of_pixels,
                found.any,
            ),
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
            Admitter::FinePattern { .. } | Admitter::SynchronyGate(_) => &self.admitted,
        }
    }

    /// Counts a ready non-synchrony-gate frame without touching shared `Scratch`,
    /// enabling concurrent execution across independent counting stages.
    fn count_ready(
        &mut self,
        detections: &[DetectionStage],
        red_detections: &[RedDetectionStage],
        bands: &Bands,
    ) -> Option<Counted> {
        if matches!(self.admitter, Admitter::SynchronyGate(_)) {
            return None;
        }
        let Waiting {
            number,
            arrival,
            has_transitions,
        } = self.waiting.take()?;
        Some(self.finish_counting(
            number,
            arrival,
            has_transitions,
            detections,
            red_detections,
            bands,
        ))
    }

    fn finish_counting(
        &mut self,
        number: FrameNumber,
        arrival: Arrival,
        has_transitions: bool,
        detections: &[DetectionStage],
        red_detections: &[RedDetectionStage],
        bands: &Bands,
    ) -> Counted {
        // A frame without a transition changes no run.
        if has_transitions {
            let admitted = match &self.admitter {
                Admitter::All => match self.detection {
                    Detection::Luminance(index) => {
                        detections[detection_for(detections, index)]
                            .frame_transitions()
                            .of_pixels
                    }
                    Detection::Red(index) => red_detections[index].frame_transitions().of_pixels,
                },
                Admitter::FinePattern { .. } | Admitter::SynchronyGate(_) => &self.admitted,
            };
            self.counter.record(
                admitted,
                number,
                arrival.window_from,
                arrival.merge_from,
                bands,
            );
        }
        let over_the_limit = runs_over(self.transition_limit);
        // Only a new run or a different window can change the pixels counted.
        if has_transitions || self.measurements.window_from != Some(arrival.window_from) {
            self.measurements.window_from = Some(arrival.window_from);
            self.measurements.areas.clear();
            self.measurements.windows.clear();
            self.measurements.over_limit =
                self.counter
                    .flash_area(over_the_limit, arrival.window_from, bands);
        }
        Counted {
            number,
            arrival,
            has_transitions,
            area: self.measurements.over_limit,
        }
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
        scratch: &mut Scratch,
        bands: &Bands,
    ) -> Option<Counted> {
        let Waiting {
            number,
            arrival,
            has_transitions,
        } = match &mut self.admitter {
            Admitter::All | Admitter::FinePattern { .. } => self.waiting.take(),
            Admitter::SynchronyGate(gate) => gate
                .next_decided(ended, frame, scratch, &mut self.admitted, bands)
                .map(|(number, arrival, has_transitions)| Waiting {
                    number,
                    arrival,
                    has_transitions,
                }),
        }?;
        Some(self.finish_counting(
            number,
            arrival,
            has_transitions,
            detections,
            red_detections,
            bands,
        ))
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

/// A frame a counting stage has counted, as the rule sets that read the stage
/// see it. It holds the stage, whose rings are as the frame left them, and
/// what the analysis lends for measuring the frame: its other stages, its
/// buffers and its threads.
pub(super) struct CountedFrame<'a> {
    pub(super) counted: Counted,
    /// The stage that counted the frame.
    pub(super) stage: &'a CountingStage,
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
    balanced_cache: BalancedCache,
    pub(super) bands: &'a Bands,
    measurements: Measurements,
}

/// Measurements share the counting stage's rings and the start of its counting window.
#[derive(Debug, Default)]
struct Measurements {
    window_from: Option<FrameNumber>,
    over_limit: FlashArea,
    areas: Vec<(usize, FlashArea)>,
    /// Cached densest-window measurements for this counted frame.
    windows: Vec<(usize, RunReadings, Window, (u32, Bounds))>,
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
            self.stage
                .counter
                .with_runs(over_the_limit, self.counted.arrival.window_from)
        })
        .flatten()
        .and_then(|over| {
            let admitted = self
                .stage
                .admitted_slice(self.detections, self.red_detections);
            self.boxes.measure(over, admitted, self.bands)
        });
        self.balanced_cache = BalancedCache::Measured(computed);
        computed
    }

    /// The pixels with at least `runs` runs within the counting window that
    /// ends at the frame, under the readings seizurecheck applies.
    pub(super) fn area_with(&mut self, runs: usize) -> FlashArea {
        if runs == runs_over(self.stage.transition_limit) {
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
        let area = self.stage.counter.flash_area_as_applied(
            runs,
            self.counted.arrival.window_from,
            self.bands,
        );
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
        let set = &mut self.scratch.set;
        set.fill(
            self.size.width,
            self.size.height,
            self.bands,
            self.stage
                .counter
                .has_runs(runs, self.counted.arrival.window_from, readings),
        );
        set.any_window_exceeds(window.width, window.height, active, self.bands, exceeds)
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
    /// The index of the counting stage that counts the transitions of
    /// `detection` within the limits of `rule` and under `admission`, in
    /// rings that can also tell when a pixel has more runs than each limit
    /// of `asked` above 0, added when no rule set before asked for it. With
    /// `leading_edges`, the rings also keep the close leading edges of that
    /// many frames.
    pub(super) fn counting_stage(
        &mut self,
        detection: Detection,
        rule: &FlashRule,
        asked: [u32; 2],
        admission: AdmissionRule,
        leading_edges: Option<u32>,
        pixels: usize,
    ) -> usize {
        let transition_limit = rule.transition_limit();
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
            let mut changed = false;
            for limit in asked.into_iter().filter(|&limit| limit > 0) {
                if let Err(at) = stage.limits.binary_search(&limit) {
                    stage.limits.insert(at, limit);
                    changed = true;
                }
            }
            // The close leading edges change no count, so the rule sets
            // that read them share the stage with those that do not.
            if let Some(frames) = leading_edges {
                assert!(
                    stage.leading_edges.is_none_or(|stage| stage == frames),
                    "one number of frames between leading edges per stage"
                );
                changed |= stage.leading_edges.replace(frames).is_none();
            }
            if changed {
                stage.counter = Counter::new(
                    self.format.width,
                    pixels,
                    &stage.limits,
                    stage.leading_edges,
                );
            }
            return index;
        }
        let mut limits: Vec<u32> = core::iter::once(transition_limit)
            .chain(asked.into_iter().filter(|&limit| limit > 0))
            .collect();
        limits.sort_unstable();
        limits.dedup();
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
            waiting: None,
            counter: Counter::new(self.format.width, pixels, &limits, leading_edges),
            measurements: Measurements::default(),
            limits,
            leading_edges,
            stand_in: None,
        });
        self.countings.len() - 1
    }

    /// Lets a stage without a merge interval count in place of each stage
    /// that is the same apart from its merge interval. This runs once every
    /// stage is set up, so that it does not depend on the order of the rule
    /// sets.
    pub(super) fn stand_in_for_merging_stages(&mut self) {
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
            self.countings[index].stand_in = stand_in;
        }
    }

    /// The index of the counting stage that counts in place of the stage at
    /// `index`: the stand-in while it has one, else the stage itself.
    fn counting_for(&self, index: usize) -> usize {
        self.countings[index].stand_in.unwrap_or(index)
    }

    /// [`Self::counting_for`] of every counting stage, in their order.
    pub(super) fn countings_for(&self) -> Vec<usize> {
        (0..self.countings.len())
            .map(|index| self.counting_for(index))
            .collect()
    }

    /// Bound motion over the source pictures of all transitions that can
    /// contribute to the sampled count. A qualified gradual excursion
    /// between extrema has no fixed lookback.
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
                    .map_or_else(|| frame_pixels(self.frame), Window::pixels);
                let key_area = rule.rule_set.luminance_flash.area;
                if let Some(&(_, _, _, found)) = cached_changes.iter().find(|&&(p, a, r, _)| {
                    p == detection.photometry && a == key_area && r == region_pixels
                }) {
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
                let admitted = if stage.waiting.is_some_and(|w| w.has_transitions) {
                    stage.admitted_slice(&self.detections, &self.red_detections)
                } else {
                    &[]
                };
                let bounded = kind.kind == FlashKind::Red
                    || detection.luminance_transition == LuminanceTransition::WithinLookback;
                let sampled = bounded
                    && !admitted.is_empty()
                    && self
                        .bands
                        .run(self.bands.of(admitted).collect(), |band| {
                            band.iter().any(Option::is_some)
                        })
                        .contains(&true);
                let sampled_from =
                    sampled.then(|| self.clock.oldest_within(detection.lookback, Edge::Inside));
                let gradual = !bounded && !admitted.is_empty() && {
                    let previous = self.photometries[detection.photometry]
                        .luminance
                        .since(number - 1)
                        .next()
                        .expect("the RGB predecessor has luminance");
                    let jobs = self
                        .bands
                        .of(admitted)
                        .zip(self.bands.of(&detection.extrema))
                        .zip(self.bands.of(previous))
                        .collect();
                    self.bands
                        .run(jobs, |((admitted, extrema), previous)| {
                            admitted.iter().zip(extrema).zip(previous).any(
                                |((transition, state), &old)| {
                                    transition.is_some() && state.origin() != old
                                },
                            )
                        })
                        .contains(&true)
                };
                let from = bursts.include_sources(number, window_from, sampled_from, gradual);
                bursts.observe(number, from, changed);
            }
        }
    }

    /// Hands the transitions of frame `number`, shown at `at`, to the
    /// admission rule of every counting stage that counts on its own.
    pub(super) fn admit_transitions(&mut self, number: FrameNumber, at: FrameTime) {
        self.part_from_stand_ins(number);
        let window_from = self.clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
        for cohort in &mut self.red_cohorts {
            cohort.advance(
                &self.red_detections[cohort.settings.detection],
                number,
                Arrival {
                    at,
                    window_from,
                    merge_from: cohort
                        .settings
                        .merge_interval
                        .map(|interval| self.clock.oldest_within(interval, Edge::Inside)),
                },
                self.frame,
                &mut self.scratch,
                &self.bands,
            );
        }
        for stage in &mut self.countings {
            if stage.stand_in.is_some() {
                continue;
            }
            let within = |interval| self.clock.oldest_within(interval, Edge::Inside);
            let arrival = Arrival {
                at,
                window_from,
                merge_from: stage.merge_interval.map(within),
            };
            let found = match stage.detection {
                Detection::Luminance(index) => {
                    self.detections[detection_for(&self.detections, index)].frame_transitions()
                }
                Detection::Red(index) => self.red_detections[index].frame_transitions(),
            };
            stage.offer(
                found,
                number,
                arrival,
                stage.admission.interval().map(within),
                self.frame,
                &mut self.scratch,
                &self.bands,
            );
        }
        self.bound_concurrent_area(number, window_from);
    }

    /// Lets every stage whose runs can merge from frame `number` on count on
    /// its own, from the runs its stand-in counted up to the frame before.
    /// A run of frame `number` can merge when an earlier frame is within the
    /// stage's merge interval.
    fn part_from_stand_ins(&mut self, number: FrameNumber) {
        for index in 0..self.countings.len() {
            let stage = &self.countings[index];
            let (Some(stand_in), Some(merge_interval)) = (stage.stand_in, stage.merge_interval)
            else {
                continue;
            };
            if self.clock.oldest_within(merge_interval, Edge::Inside) == number {
                continue;
            }
            let stand_in = &self.countings[stand_in];
            // A stage that merges fast flashes keeps no close leading edges.
            let counter = stand_in.counter.clone().without_leading_edges();
            let admitter = stand_in.admitter.clone();
            let stage = &mut self.countings[index];
            stage.counter = counter;
            stage.admitter = admitter;
            stage.stand_in = None;
        }
    }

    /// Counts the runs of every frame whose admission is decided, and has
    /// every rule set that reads the counting stage hold the frame against
    /// its limits, which opens, extends or closes its failures and warnings:
    /// [`RuleState::take_counted`]. Once the video has `ended`, every frame
    /// is decided.
    pub(super) fn count_runs(&mut self, ended: bool) {
        let counting_for = self.countings_for();
        let ready_count = self
            .countings
            .iter()
            .filter(|stage| {
                stage.waiting.is_some() && !matches!(stage.admitter, Admitter::SynchronyGate(_))
            })
            .count();
        let precounted: Vec<Option<Counted>> =
            if ready_count > 1 && !self.bands.is_single_threaded() {
                let detections = &self.detections;
                let red_detections = &self.red_detections;
                let bands = &self.bands;
                let jobs: Vec<_> = self.countings.iter_mut().collect();
                bands.run(jobs, |stage| {
                    stage.count_ready(detections, red_detections, bands)
                })
            } else {
                vec![None; self.countings.len()]
            };
        for (index, (stage, precounted)) in self.countings.iter_mut().zip(precounted).enumerate() {
            let mut precounted = precounted;
            while let Some(counted) = precounted.take().or_else(|| {
                stage.count_next(
                    ended,
                    self.frame,
                    &self.detections,
                    &self.red_detections,
                    &mut self.scratch,
                    &self.bands,
                )
            }) {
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
                    balanced_cache: BalancedCache::Unmeasured,
                    bands: &self.bands,
                    measurements,
                };
                for rule in &mut self.rules {
                    rule.take_counted(&mut frame, |state| counting_for[state.counting] == index);
                }
                stage.measurements = frame.measurements;
            }
        }
    }
}
