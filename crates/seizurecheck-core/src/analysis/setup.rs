//! Setting up an analysis: the state of each selected rule set, its pattern detectors and its
//! readings of gradual red changes.

use std::sync::Arc;

use super::stages::CodeValueHistory;
use crate::bands::Bands;
use crate::colour::{Primaries, Transfer};
use crate::flash::admission::{FrameSize, Scratch};
use crate::flash::balance::Boxes;
use crate::flash::clock::Clock;
use crate::flash::concurrent::SmallBursts;
use crate::flash::counting::EdgeAllowance;
use crate::flash::extended::ExtendedFlashingState;
use crate::flash::in_view::LargeInView;
use crate::flash::map::Tally;
use crate::flash::moving::{LitArea, MovingFlashState, Samples, SwingLimits};
use crate::flash::moving_count::{MovingFlashes, MovingRule, MovingTier};
use crate::flash::scene::SceneChanges;
use crate::frame::{FrameError, FrameFormat};
use crate::pattern::{Band, DetectorKey, GreyCodes, PatternRuleState, Staging};
use crate::photometry::{
    LUMINANCE_UNITS_PER_CD_M2, PhotometricModel, RedTest, reads_the_red_share_in_bt709,
};
use crate::rule_set::{
    Admission, AreaTest, COUNTING_WINDOW, CriticalDifference, FlashKind, FlashRule, Interval,
    LuminanceTransition, Numbers, PatternRule, Region, RuleSet, SceneChangeRule,
};
use crate::time_range::{Limits, Margins, TimeRange};
use crate::viewing_condition::{LARGE_IN_VIEW_MICROSTERADIANS, ViewingCondition, Window};
use core::num::NonZeroUsize;

use super::counting::{AdmissionRule, other_windows_of, window_of};
use super::red_cohorts::{self, CohortAdmission};
use super::result::{AnalysisError, Stages};
use super::rule_state::{
    DecidingLevel, KindState, MovingCountState, RuleState, SceneState, frame_pixels,
    luminance_limits_asked, red_limits_asked, runs_over,
};
use super::spans::{Counts, Gate, Spans};
use super::stages::{CriticalStandIn, Detection, GradualRed};
use super::tier::{MovingTierUses, RedHistory, TierState};
use super::{Analyzer, PatternStage};

/// The reading of luminance transitions one state of a rule set counts, the
/// red test its red rule goes by, and whether its findings join those of the
/// state before it.
#[derive(Clone, Copy, Debug)]
struct Reading {
    luminance: LuminanceTransition,
    red_test: RedTest,
    joins: bool,
    /// The window the state measures its area limit in, or `None` for the
    /// whole frame.
    window: Option<Window>,
    /// The viewing condition of that window, which also gives the angles of
    /// the admission rule: for the windows from the farthest distance of a
    /// range the screen seen from there.
    viewing_condition: ViewingCondition,
    /// Whether the window is one of the other fields of a stated screen, see
    /// `docs/adr/0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md`.
    other_field: bool,
}

/// How an analysis runs, besides what it measures. The default is the whole
/// video on the calling thread alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnalyzerOptions {
    /// The part of the video to report on, or `None` for all of it.
    ///
    /// With a range, every frame of the video goes through
    /// [`Analyzer::offer`], from the first one on: the first frame is time 0,
    /// and the frames before the margin are counted so that positions stay
    /// positions in the video.
    ///
    /// A failure or a warning that goes on across an edge of the range is
    /// reported for the frames inside the range only, with its measured
    /// values taken over those frames. The result is exactly that of a video
    /// holding only the frames read, from the start of the margin before
    /// the range to the end of the margin after it.
    pub time_range: Option<TimeRange>,
    /// What the analysis reads around the time range. `None` takes the
    /// margins the rule sets need, [`Margins::for_rule_sets`]. A flash
    /// failure is then the one the whole video has on the same frames,
    /// because no count looks back further than the margin before. A warning
    /// or a pattern result at an edge of the range can differ from the whole
    /// video's, see
    /// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
    /// With less margin the range can also miss a flash failure the whole
    /// video has. Without a time range it has no effect.
    pub margins: Option<Margins>,
    /// The threads the analysis splits the work on each frame over. It starts
    /// them and keeps them until it is finished; one is the calling thread
    /// alone, with no thread started. The work of one frame waits for all of
    /// it to end, so [`Analyzer::push`] returns once the frame is analysed.
    /// Every result is the same for every number of threads.
    pub threads: NonZeroUsize,
    /// Whether the analysis adds up where in the frame the transitions lie
    /// that each rule set takes into account, for
    /// [`RuleSetResult::flash_map`](super::RuleSetResult::flash_map).
    pub flash_maps: bool,
}

impl Default for AnalyzerOptions {
    fn default() -> Self {
        Self {
            time_range: None,
            margins: None,
            threads: NonZeroUsize::MIN,
            flash_maps: false,
        }
    }
}

/// The size of frames of `format`, or why `rule_sets` can't measure them.
fn measurable_size(
    rule_sets: &[RuleSet],
    format: &FrameFormat,
) -> Result<FrameSize, AnalysisError> {
    let frame = frame_size(format).map_err(AnalysisError::Format)?;
    // Code 11 does not establish an HLG display model. Refuse before
    // reserving detector state, see
    // docs/adr/0278-cinema-white-p3-keeps-independent-colour-tags.md.
    if format.colour.primaries == Primaries::P3Cinema && format.colour.transfer == Transfer::Hlg {
        return Err(AnalysisError::HlgWithCinemaWhite);
    }
    // The windows are counted in 32 bits. This is checked before any
    // stage reserves memory for the frame.
    if rule_sets.iter().any(measures_windows) && u32::try_from(frame_pixels(frame)).is_err() {
        return Err(AnalysisError::TooManyPixels);
    }
    if let Some(rule_set) = rule_sets.iter().find(|rule_set| {
        (rule_set.relaxed_tier.is_some() || rule_set.scene_change.is_some())
            && measures_windows(rule_set)
    }) {
        return Err(AnalysisError::TierOrSceneChangesNotOnTheWholeFrame(
            rule_set.id,
        ));
    }
    Ok(frame)
}

/// How many rule states and stages of each kind an analysis has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Lengths {
    pub(super) rules: usize,
    pub(super) detections: usize,
    pub(super) red_detections: usize,
    pub(super) red_cohorts: usize,
    pub(super) tier_red: usize,
    pub(super) countings: usize,
    pub(super) patterns: usize,
    pub(super) lit_areas: usize,
}

impl Analyzer {
    /// Sets up the analysis of a whole video whose frames all have `format`,
    /// seen under `viewing_condition`, on the calling thread alone. An empty
    /// selection of rule sets is analysed too and gives no result.
    ///
    /// The viewing condition sizes the windows of the rule sets that limit
    /// flashes to a share of the viewer's field of view. The other rule sets
    /// do not depend on it.
    ///
    /// # Errors
    ///
    /// The errors of [`Analyzer::with_options`], but not
    /// [`AnalysisError::ThreadsNotStarted`].
    pub fn new(
        rule_sets: &[RuleSet],
        viewing_condition: ViewingCondition,
        format: FrameFormat,
    ) -> Result<Self, AnalysisError> {
        Self::with_options(
            rule_sets,
            viewing_condition,
            format,
            AnalyzerOptions::default(),
        )
    }

    /// Sets up the analysis as [`Analyzer::new`] does, over the time range, on
    /// the threads and with the flash maps of `options`. All are fixed from
    /// here on: a range set later could miss frames already counted, see
    /// `docs/adr/0580-an-analysis-is-set-up-in-one-call.md`.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::Format`] when the format has no pixels or more than
    /// the platform can address. [`AnalysisError::TooManyPixels`] when it
    /// has 2^32 pixels or more and a selected rule set measures windows.
    /// [`AnalysisError::HlgWithCinemaWhite`] when cinema-white P3 uses HLG.
    /// [`AnalysisError::TierOrSceneChangesNotOnTheWholeFrame`] when a
    /// selected rule set has a relaxed tier or a rule for scene changes
    /// together with an area limit in a window or an admission rule. None
    /// of [`RULE_SETS`](crate::rule_set::RULE_SETS) has.
    /// [`AnalysisError::ThreadsNotStarted`] when the system does not start
    /// the threads.
    #[expect(
        clippy::too_many_lines,
        reason = "one long list of the fields an analyzer starts with"
    )]
    pub fn with_options(
        rule_sets: &[RuleSet],
        viewing_condition: ViewingCondition,
        format: FrameFormat,
        options: AnalyzerOptions,
    ) -> Result<Self, AnalysisError> {
        let frame = measurable_size(rule_sets, &format)?;
        let pixels = frame.width * frame.height;
        let bands = Bands::with_threads(frame.width, options.threads)
            .map_err(AnalysisError::threads_not_started)?;
        let limits = options.time_range.map(|range| {
            let margins = options
                .margins
                .unwrap_or_else(|| Margins::for_rule_sets(rule_sets));
            Limits::new(range, margins)
        });
        let mut analyzer = Self {
            format,
            frame,
            viewing_condition,
            clock: Clock::new(longest_interval(rule_sets)),
            frames: 0,
            code_values: CodeValueHistory::new(format.bit_depth, pixels),
            same_code_values_as_before: false,
            ever_non_grey: false,
            photometries: Vec::new(),
            detections: Vec::new(),
            red_detections: Vec::new(),
            red_cohorts: Vec::new(),
            tier_red: Vec::new(),
            countings: Vec::new(),
            countings_for_cache: Arc::from([]),
            rules: Vec::new(),
            lit_areas: Vec::new(),
            samples: None,
            pass: super::MeasurementPass::Both,
            unresolved: false,
            pass1_released: false,
            pass1_flashes_finished: false,
            offered_end: None,
            bands: Arc::new(bands),
            boxes: Boxes::new(format.width, format.height),
            scratch: Scratch::default(),
            timeline: None,
            patterns: Vec::new(),
            gate: Gate {
                limited: limits.is_some(),
                ..Gate::EVERY_FRAME
            },
            limits,
            stripe_lines: None,
            pattern_staging: Staging::default(),
            map_pool: Arc::default(),
            async_pattern: None,
            most_batch_frames: None,
            pattern_last_full_ts: None,
            pattern_need_clean_checkpoint: false,
            pattern_temporal: super::pattern_async::TemporalPatternTracker::new(
                frame.width,
                frame.height,
            ),
            before_sdr_numbers: None,
            margin_end: None,
            ledger: None,
            lazy_red_share: None,
            lazy_red_share_extra: None,
            async_window: None,
            pending_replay_captures: Vec::new(),
            window_stills: None,
            all6_static: None,
            last_batch_frame: None,
            packed_u64_pool: Vec::new(),
            #[cfg(test)]
            max_committed_all6_batch: 0,
            #[cfg(test)]
            whole_snapshots_asked_for: 0,
            #[cfg(test)]
            bounds_asked_for_in_part: 0,
            #[cfg(test)]
            max_committed_band_batch: 0,
            #[cfg(test)]
            frames_in_batches: 0,
            #[cfg(test)]
            used_soa_bits_band_batch: false,
        };
        // The band and the tile depend on the frame's size and the viewing
        // condition only, so one serves every detector.
        let band = Band::new(viewing_condition, format.width, format.height);
        let numbers = Numbers::of(format.colour.transfer);
        let mut held_to_sdr_numbers = Vec::new();
        for (selection, rule_set) in rule_sets.iter().enumerate() {
            let level = level_for_hdr_numbers(rule_set, numbers);
            analyzer.add_rule_set(rule_set, selection, numbers, level, band, pixels);
            if let Some(level) = level {
                held_to_sdr_numbers.push((selection, rule_set, level));
            }
        }
        // Which numbers apply is known only once a pixel goes above the level or the video
        // ends, so such a rule set is also measured with its numbers for SDR content, see
        // docs/adr/0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md
        // Those states come last, and so do the stages only they read: once every level is
        // exceeded, they go by shortening each list to its length here.
        if !held_to_sdr_numbers.is_empty() {
            analyzer.before_sdr_numbers = Some(analyzer.lengths());
        }
        for (selection, rule_set, level) in held_to_sdr_numbers {
            analyzer.add_rule_set(rule_set, selection, Numbers::Sdr, Some(level), band, pixels);
        }
        analyzer.stand_in_for_merging_stages();
        analyzer.stand_in_for_detection_stages();
        analyzer.init_pattern_stages();
        if options.flash_maps {
            analyzer = analyzer.map_flashes();
        }
        Ok(analyzer)
    }

    /// Lightweight pattern-only analyzer for detailed pattern replay stretches.
    ///
    /// Allocates only `photometries` and `patterns` (with the exact same indices and stand-in
    /// pairings as [`Self::new`] so [`Self::take_over`] matches 1-to-1) and reuses `bands`,
    /// skipping all flash detection, red detection, red cohort, bit-sliced counting, tier,
    /// scene-change, and temporal-tracker allocations.
    #[expect(
        clippy::too_many_lines,
        reason = "initializes Analyzer fields identically to Analyzer::new for pattern-only replay"
    )]
    pub(super) fn new_patterns_only(
        rule_sets: &[RuleSet],
        viewing_condition: ViewingCondition,
        format: FrameFormat,
        bands: Arc<Bands>,
    ) -> Result<Self, AnalysisError> {
        let frame = frame_size(&format).map_err(AnalysisError::Format)?;
        if format.colour.primaries == Primaries::P3Cinema && format.colour.transfer == Transfer::Hlg
        {
            return Err(AnalysisError::HlgWithCinemaWhite);
        }
        let pixels = frame.width * frame.height;
        let mut analyzer = Self {
            format,
            frame,
            viewing_condition,
            clock: Clock::new(longest_interval(rule_sets)),
            frames: 0,
            code_values: CodeValueHistory::new(format.bit_depth, pixels),
            same_code_values_as_before: false,
            ever_non_grey: false,
            photometries: Vec::new(),
            detections: Vec::new(),
            red_detections: Vec::new(),
            red_cohorts: Vec::new(),
            tier_red: Vec::new(),
            countings: Vec::new(),
            countings_for_cache: Arc::from([]),
            rules: Vec::new(),
            lit_areas: Vec::new(),
            samples: None,
            pass: super::MeasurementPass::Both,
            unresolved: false,
            pass1_released: false,
            pass1_flashes_finished: false,
            offered_end: None,
            bands,
            boxes: Boxes::new(format.width, format.height),
            scratch: Scratch::default(),
            timeline: None,
            patterns: Vec::new(),
            limits: None,
            gate: Gate::EVERY_FRAME,
            stripe_lines: None,
            pattern_staging: Staging::default(),
            map_pool: Arc::default(),
            async_pattern: None,
            most_batch_frames: None,
            pattern_last_full_ts: None,
            pattern_need_clean_checkpoint: false,
            pattern_temporal: super::pattern_async::TemporalPatternTracker::new(0, 0),
            before_sdr_numbers: None,
            margin_end: None,
            ledger: None,
            lazy_red_share: None,
            lazy_red_share_extra: None,
            async_window: None,
            pending_replay_captures: Vec::new(),
            window_stills: None,
            all6_static: None,
            last_batch_frame: None,
            packed_u64_pool: Vec::new(),
            #[cfg(test)]
            max_committed_all6_batch: 0,
            #[cfg(test)]
            whole_snapshots_asked_for: 0,
            #[cfg(test)]
            bounds_asked_for_in_part: 0,
            #[cfg(test)]
            max_committed_band_batch: 0,
            #[cfg(test)]
            frames_in_batches: 0,
            #[cfg(test)]
            used_soa_bits_band_batch: false,
        };
        let band = Band::new(viewing_condition, format.width, format.height);
        let numbers = Numbers::of(format.colour.transfer);
        let transfer = format.colour.transfer;
        let mut held_to_sdr_numbers = Vec::new();
        let add_for =
            |analyzer: &mut Self, rule_set: &RuleSet, nums: Numbers, level: Option<u32>| {
                let model = PhotometricModel::for_content(transfer, rule_set.sdr_video_display);
                let photometry = analyzer.photometry_stage(model, pixels);
                if let Some(luminance) = level {
                    analyzer.photometries[photometry].watch(luminance);
                }
                if let Some(pattern) = rule_set.pattern {
                    let critical_difference =
                        rule_set.luminance_flash.critical_difference_for(nums);
                    let _ = analyzer.pattern_detector_for(
                        pattern,
                        photometry,
                        critical_difference,
                        band,
                        pixels,
                    );
                }
            };
        for rule_set in rule_sets {
            let level = level_for_hdr_numbers(rule_set, numbers);
            add_for(&mut analyzer, rule_set, numbers, level);
            if let Some(level) = level {
                held_to_sdr_numbers.push((rule_set, level));
            }
        }
        if !held_to_sdr_numbers.is_empty() {
            analyzer.before_sdr_numbers = Some(analyzer.lengths());
        }
        for (rule_set, level) in held_to_sdr_numbers {
            add_for(&mut analyzer, rule_set, Numbers::Sdr, Some(level));
        }
        analyzer.init_pattern_stages();
        Ok(analyzer)
    }

    /// Adds `rule_set`, the one at `selection` in the rule sets selected,
    /// measured with `numbers`, with the stages it reads, sharing those
    /// another rule set added before asked for. `level`, in
    /// units of 1/65,536 cd/m2, decides between this state and the one with
    /// the other numbers, when the rule set has one for the content. `band`
    /// serves every pattern detector.
    ///
    /// A rule set that counts transitions under either reading gets a state
    /// per reading: the one between turning points, then the one within the
    /// lookback, which joins its findings to the state before it, see
    /// `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`.
    /// Content with a second red test adds a state that joins in the same
    /// way. On a stated screen, each other field of the rule set's area
    /// limit adds a state for each of those, measured in its window, that
    /// joins in the same way.
    fn add_rule_set(
        &mut self,
        rule_set: &RuleSet,
        selection: usize,
        numbers: Numbers,
        level: Option<u32>,
        band: Band,
        pixels: usize,
    ) {
        let limit = &rule_set.luminance_flash.area;
        let window = window_of(limit, self.viewing_condition, &self.format);
        let state = |luminance, joins| Reading {
            luminance,
            red_test: RedTest::Own,
            joins,
            window,
            viewing_condition: self.viewing_condition,
            other_field: false,
        };
        let mut readings = match rule_set.luminance_flash.luminance_transition {
            LuminanceTransition::Either => vec![
                state(LuminanceTransition::AdjacentExtrema, false),
                state(LuminanceTransition::WithinLookback, true),
            ],
            reading => vec![state(reading, false)],
        };
        // Content with a second red test gets one more state, which reads
        // the red rule under that test and joins its findings in the same
        // way, see
        // docs/adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md
        if reads_the_red_share_in_bt709(self.format.colour.primaries) {
            readings.push(Reading {
                red_test: RedTest::Bt709,
                joins: true,
                ..readings[0]
            });
        }
        // A frame fails when it fails in any of the fields, so the states
        // of the other fields join as a second reading does.
        let other_fields: Vec<Reading> =
            other_windows_of(limit, self.viewing_condition, &self.format)
                .into_iter()
                .flat_map(|(window, viewing_condition)| {
                    readings.iter().map(move |&reading| Reading {
                        joins: true,
                        window: Some(window),
                        viewing_condition,
                        other_field: true,
                        ..reading
                    })
                })
                .collect();
        readings.extend(other_fields);
        let first = self.rules.len();
        for reading in readings {
            self.add_rule_state(rule_set, reading, selection, numbers, level, band, pixels);
        }
        if let Some(tier) = rule_set.relaxed_tier {
            let red_history = self.tier_red_history(first);
            for state in &mut self.rules[first..] {
                if let [Some(moving), _] = &mut state.moving_counts {
                    moving.tier = Some(MovingTierUses::new(tier, red_history));
                }
                if state.red_test == RedTest::Own {
                    state.tier = Some(TierState::new(
                        tier,
                        tier.strength_for(numbers),
                        pixels,
                        state.evaluated.clone(),
                        red_history,
                    ));
                }
            }
        }
    }

    /// Both luminance readings use all the rule's red tests, including the
    /// second test in BT.709 primaries when the content calls for it.
    fn tier_red_history(&mut self, first: usize) -> usize {
        let mut detections = Vec::new();
        for state in &self.rules[first..] {
            detections.push(state.red_detection);
            for &index in &state.kinds[1].cohorts {
                detections.push(self.red_cohorts[index].settings.detection);
            }
        }
        detections.sort_unstable();
        detections.dedup();
        if let Some(index) = self
            .tier_red
            .iter()
            .position(|history| history.detections == detections)
        {
            return index;
        }
        let index = self.tier_red.len();
        self.tier_red.push(RedHistory {
            detections,
            ..RedHistory::default()
        });
        index
    }

    /// Adds the state of `rule_set` that counts luminance transitions under
    /// `reading`, with the arguments of [`Self::add_rule_set`]. A state that
    /// joins counts flashes alone: the first state of the rule set reads the
    /// scene changes and the patterns, and the first state of each red test
    /// reads the gradual red changes under that test. The state of the
    /// second red test judges red flashes alone, so it has no relaxed tier,
    /// and its warning for extended flashing follows red flashes alone.
    #[expect(
        clippy::too_many_arguments,
        reason = "the arguments of add_rule_set and the reading it chose; a struct would be built for this call alone"
    )]
    fn add_rule_state(
        &mut self,
        rule_set: &RuleSet,
        reading: Reading,
        selection: usize,
        numbers: Numbers,
        level: Option<u32>,
        band: Band,
        pixels: usize,
    ) {
        let transfer = self.format.colour.transfer;
        let model = PhotometricModel::for_content(transfer, rule_set.sdr_video_display);
        let photometry = self.photometry_stage(model, pixels);
        let decided_by = level.map(|luminance| {
            self.photometries[photometry].watch(luminance);
            DecidingLevel {
                photometry,
                luminance,
            }
        });
        // A red flash is counted within the limits of the luminance
        // flash, see
        // docs/adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md
        let rule = &rule_set.luminance_flash;
        let red_rule = &rule_set.red_flash;
        let critical_difference = rule.critical_difference_for(numbers);
        let detection = self.detection_stage(
            photometry,
            critical_difference,
            rule.lookback,
            reading.luminance,
        );
        // A relaxed tier asks how strong a transition is.
        self.detections[detection].own_measures_origins |= rule_set.relaxed_tier.is_some();
        self.detections[detection].measures_origins |= rule_set.relaxed_tier.is_some();
        let red_detection = self.red_detection_stage(
            photometry,
            red_rule.chromaticity_distance,
            rule.lookback,
            reading.red_test,
            None,
        );
        let window = reading.window;
        let admission = AdmissionRule::of(rule, reading.viewing_condition, &self.format, window);
        let mut kinds = self.kind_states(
            rule_set,
            detection,
            red_detection,
            admission,
            window,
            pixels,
        );
        // Each red test is read once in each field, beside the count per pixel: the
        // state that joins for its reading of luminance transitions shares
        // the red test of the state before it.
        let reads_red = !reading.joins || reading.red_test == RedTest::Bt709 || reading.other_field;
        if let Some(cohort_admission) = CohortAdmission::of(admission).filter(|_| reads_red) {
            kinds[1].cohorts = self.gradual_red_cohorts(
                photometry,
                rule_set,
                cohort_admission,
                reading.red_test,
                window,
            );
        }
        let scene = rule_set
            .scene_change
            .filter(|_| !reading.joins)
            .map(|scene_rule| {
                self.scene_state(
                    scene_rule,
                    photometry,
                    critical_difference,
                    rule.lookback,
                    numbers,
                )
            });
        // The second red test adds no luminance transitions to link. Each red
        // test links its own changes, once in each field.
        let moving_counts = [
            (reading.red_test == RedTest::Own)
                .then(|| self.moving_count_state(FlashKind::Luminance, rule_set, numbers, window)),
            reads_red.then(|| self.moving_count_state(FlashKind::Red, rule_set, numbers, window)),
        ];
        let evaluated: Vec<_> = rule_set.evaluated().map(|(_, reading)| reading).collect();
        let pattern = rule_set.pattern.filter(|_| !reading.joins).map(|pattern| {
            let detector =
                self.pattern_detector_for(pattern, photometry, critical_difference, band, pixels);
            PatternRuleState::new(pattern, detector, evaluated.clone())
        });
        let region = window.map_or(frame_pixels(self.frame), Window::field_pixels);
        let moving = (!reading.joins)
            .then(|| self.moving_flash_state(rule, photometry, critical_difference, window));
        self.rules.push(RuleState {
            rule_set: *rule_set,
            joins_the_state_before: reading.joins,
            other_field: reading.other_field,
            red_test: reading.red_test,
            small_bursts: SmallBursts::for_rule(rule, region),
            selection,
            photometric_model: model,
            numbers,
            decided_by,
            detection,
            red_detection,
            window,
            kinds,
            tier: None,
            scene,
            moving_counts,
            pattern,
            extended: extended_states(rule_set, reading, reads_red, region),
            moving,
            evaluated,
            marking: None,
        });
    }

    /// The state that warns of a possible flash on a moving object under
    /// `rule`, whose area is a share of `window` or of the frame.
    fn moving_flash_state(
        &mut self,
        rule: &FlashRule,
        photometry: usize,
        critical_difference: CriticalDifference,
        window: Option<Window>,
    ) -> MovingFlashState {
        let limits = SwingLimits {
            clause: rule.clause,
            frame: rule.moving_flash_area(),
            window: window.map(|window| (rule.area, window)),
            transitions: runs_over(rule.transition_limit()) - 1,
        };
        MovingFlashState::new(self.lit_area(photometry, critical_difference, rule), limits)
    }

    /// The index of the lit area under `critical_difference`, which keeps as
    /// many turns of each sample as put it over the limit of `rule`. It is
    /// added when no rule set before asked for it.
    fn lit_area(
        &mut self,
        photometry: usize,
        critical_difference: CriticalDifference,
        rule: &FlashRule,
    ) -> usize {
        self.samples
            .get_or_insert_with(|| Arc::new(Samples::of(self.frame)));
        let kept = runs_over(rule.transition_limit());
        if let Some(index) = self.lit_areas.iter().position(|area| {
            area.photometry == photometry
                && area.critical_difference == critical_difference
                && area.kept == kept
        }) {
            return index;
        }
        self.lit_areas
            .push(LitArea::new(photometry, critical_difference, kept));
        self.lit_areas.len() - 1
    }

    /// The states of the two kinds of flash of one state of `rule_set`,
    /// luminance flashes then red flashes, each with a counting stage on the
    /// detection stage given for it.
    fn kind_states(
        &mut self,
        rule_set: &RuleSet,
        detection: usize,
        red_detection: usize,
        admission: AdmissionRule,
        window: Option<Window>,
        pixels: usize,
    ) -> [KindState; 2] {
        let rule = &rule_set.luminance_flash;
        let leading_edges = rule_set.leading_edges_apart().map(|_| {
            if rule_set.leading_edges_frames_apart() {
                EdgeAllowance::TimeAndFrames
            } else {
                EdgeAllowance::Time
            }
        });
        // Red flashes have no tier.
        [
            (
                FlashKind::Luminance,
                rule.clause,
                Detection::Luminance(detection),
                luminance_limits_asked(rule_set),
            ),
            (
                FlashKind::Red,
                rule_set.red_flash.clause,
                Detection::Red(red_detection),
                red_limits_asked(rule_set),
            ),
        ]
        .map(|(kind, clause, detection, asked)| {
            let counting = self.counting_stage(
                detection,
                rule,
                asked,
                admission,
                window,
                leading_edges,
                pixels,
            );
            let in_view = self
                .most_pixels_not_large_in_view(rule)
                .map(|pixels| LargeInView::new(clause, pixels, frame_pixels(self.frame)));
            KindState::new(kind, clause, counting, in_view)
        })
    }

    /// The most pixels of a flash that is not yet large in the view, for a
    /// `rule` whose area limit is a share of the frame and allows more of
    /// them, see
    /// `docs/adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md`.
    pub(super) fn most_pixels_not_large_in_view(&self, rule: &FlashRule) -> Option<u64> {
        if rule.area_test() != AreaTest::FlashArea || rule.area.region != Region::WholeFrame {
            return None;
        }
        let pixels = self.viewing_condition.most_pixels_within(
            LARGE_IN_VIEW_MICROSTERADIANS,
            self.format.width,
            self.format.height,
        );
        let next = pixels.saturating_add(1);
        (!rule.area.is_exceeded(next, frame_pixels(self.frame))).then_some(pixels)
    }

    /// The analysis with flash maps, see [`AnalyzerOptions::flash_maps`].
    /// Before the first frame.
    #[must_use]
    pub(super) fn map_flashes(mut self) -> Self {
        let mut mapped = Vec::new();
        for stage in &mut self.countings {
            // Stages that differ in their limits or in how they merge fast
            // flashes admit the same transitions. One that another stage
            // stands in for sees none until flashes come close enough to
            // merge.
            if stage.stand_in.is_none() && !mapped.contains(&stage.admits()) {
                mapped.push(stage.admits());
                stage.tally = Some(Tally::new(self.frame.width, self.frame.height));
            }
        }
        self
    }

    /// How many rule states and stages of each kind the analysis has.
    fn lengths(&self) -> Lengths {
        Lengths {
            rules: self.rules.len(),
            detections: self.detections.len(),
            red_detections: self.red_detections.len(),
            red_cohorts: self.red_cohorts.len(),
            tier_red: self.tier_red.len(),
            countings: self.countings.len(),
            patterns: self.patterns.len(),
            lit_areas: self.lit_areas.len(),
        }
    }

    /// The index of the pattern detector `pattern` reads, which counts the
    /// pairs the rule asks about.
    fn pattern_detector_for(
        &mut self,
        pattern: PatternRule,
        photometry: usize,
        critical_difference: CriticalDifference,
        band: Band,
        pixels: usize,
    ) -> usize {
        let key = DetectorKey {
            photometry,
            critical_difference,
            least_pairs: pattern.stationary_pairs.min(pattern.changing_pairs),
            checkerboards_exempt: pattern.checkerboards_exempt,
            time_on_screen: pattern.time_on_screen,
        };
        let detector = self.pattern_detector(key, band, pixels);
        self.patterns[detector].ask_for(pattern.stationary_pairs);
        self.patterns[detector].ask_for(pattern.changing_pairs);
        detector
    }

    /// The index of the pattern detector with `key`, added when no rule set
    /// before asked for it.
    fn pattern_detector(&mut self, key: DetectorKey, band: Band, pixels: usize) -> usize {
        if let Some(index) = self.patterns.iter().position(|stage| stage.key == key) {
            return index;
        }
        self.patterns.push(PatternStage {
            key,
            pairs: vec![key.least_pairs],
            band,
            width: self.frame.width,
            pixels,
            stand_in: None,
            peer: None,
            synced_with_peer: false,
            synced_motion_with_peer: false,
            last_frame_pair_identical: false,
            detector: None,
        });
        self.patterns.len() - 1
    }

    /// Pairs pattern stages whose critical differences agree below a cutoff
    /// and allocates detectors only for the active stages.
    fn init_pattern_stages(&mut self) {
        for index in 0..self.patterns.len() {
            // Earlier stages have their final stand-ins. A stage retained after the video
            // exceeds the SDR limit also precedes every stage discarded at that limit.
            let candidate = (0..index).find_map(|cand| {
                self.patterns[cand]
                    .can_stand_in_for(&self.patterns[index])
                    .map(|cutoff| CriticalStandIn {
                        index: cand,
                        cutoff,
                    })
            });
            if let Some(stand_in) = candidate {
                let pairs = self.patterns[index].pairs.clone();
                for pair in pairs {
                    self.patterns[stand_in.index].ask_for(pair);
                }
                let photometry = self.patterns[index].key.photometry;
                self.photometries[photometry].watch_cutoff(stand_in.cutoff);
                self.patterns[index].stand_in = Some(stand_in);
                self.patterns[index].peer = Some(stand_in);
            }
        }
        for stage in &mut self.patterns {
            if stage.stand_in.is_none() {
                let grey = GreyCodes::new(
                    self.photometries[stage.key.photometry]
                        .photometer
                        .grey_levels(),
                );
                stage.activate(grey);
            }
        }
    }

    /// The state that links the changes of the whole frame, for the flashes of
    /// `kind` that move, under the numbers of `rule_set`. A red flash is held
    /// to the limits of a luminance flash, and no relaxed tier allows it more.
    fn moving_count_state(
        &self,
        kind: FlashKind,
        rule_set: &RuleSet,
        numbers: Numbers,
        window: Option<Window>,
    ) -> MovingCountState {
        let rule = &rule_set.luminance_flash;
        let (clause, relaxed_tier) = match kind {
            FlashKind::Luminance => (rule.clause, rule_set.relaxed_tier),
            FlashKind::Red => (rule_set.red_flash.clause, None),
        };
        let side = |pixels: u32| usize::try_from(pixels).expect("a frame side fits in usize");
        let changes = |limit: u32| usize::try_from(limit).expect("a limit of a few flashes");
        let moving_rule = MovingRule {
            transition_limit: changes(rule.transition_limit()),
            area: rule.area,
            region_pixels: window.map_or(frame_pixels(self.frame), Window::field_pixels),
            window: window.map(|window| (side(window.width), side(window.height))),
            tier: relaxed_tier.map(|tier| MovingTier {
                transition_limit: changes(tier.transition_limit()),
                strength: tier.strength_for(numbers),
            }),
        };
        MovingCountState {
            kind,
            clause: relaxed_tier.map_or(clause, |tier| tier.clause),
            merge_interval: rule.merge_interval,
            flashes: MovingFlashes::new(moving_rule, self.frame.width, self.frame.height),
            found: None,
            spans: Spans::default(),
            // Set once the red changes that refuse the tier are known.
            tier: None,
        }
    }

    /// The state of `scene_rule` measured with `numbers`. Scene changes ask how strong a
    /// transition is, and read transitions of their own, which can choose their earlier state
    /// apart from the flash rule's.
    fn scene_state(
        &mut self,
        scene_rule: SceneChangeRule,
        photometry: usize,
        critical_difference: CriticalDifference,
        lookback: Interval,
        numbers: Numbers,
    ) -> SceneState {
        assert!(
            scene_rule.luminance_transition != LuminanceTransition::Either,
            "scene changes are counted under one reading"
        );
        let detection = self.detection_stage(
            photometry,
            critical_difference,
            lookback,
            scene_rule.luminance_transition,
        );
        let turns = scene_rule.slow_inversions.then(|| {
            self.detection_stage(
                photometry,
                critical_difference,
                lookback,
                LuminanceTransition::AdjacentExtrema,
            )
        });
        for index in turns.into_iter().chain([detection]) {
            self.detections[index].own_measures_origins = true;
            self.detections[index].measures_origins = true;
        }
        SceneState {
            rule: scene_rule,
            detection,
            turns,
            changes: SceneChanges::new(scene_rule, scene_rule.strength_for(numbers)),
            spans: Spans::default(),
            counts: Counts::default(),
            largest: 0,
            fused_counts: None,
            fused_turns: None,
        }
    }

    /// The counts of the readings of gradual red changes that `rule_set`
    /// selects, under the red test `test`, in `window` or on the whole
    /// frame, each with a detection stage of its own.
    fn gradual_red_cohorts(
        &mut self,
        photometry: usize,
        rule_set: &RuleSet,
        admission: CohortAdmission,
        test: RedTest,
        window: Option<Window>,
    ) -> Vec<usize> {
        let window = window.unwrap_or_else(|| Window::whole(self.format.width, self.format.height));
        let red_rule = &rule_set.red_flash;
        // The order decides which reading's area a failure reports, see
        // docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md.
        let readings = [
            red_rule
                .single_channel_extrema
                .then(|| GradualRed::SingleChannel(Vec::new())),
            red_rule.red_share_extrema.then(|| GradualRed::RedShare {
                states: crate::flash::red::ShareStates::default(),
                last_dark: Vec::new(),
                unbroken: Vec::new(),
            }),
        ];
        readings
            .into_iter()
            .flatten()
            .map(|gradual| self.red_cohort(photometry, rule_set, admission, window, test, gradual))
            .collect()
    }

    fn red_cohort(
        &mut self,
        photometry: usize,
        rule_set: &RuleSet,
        admission: CohortAdmission,
        window: Window,
        test: RedTest,
        gradual: GradualRed,
    ) -> usize {
        let rule = &rule_set.luminance_flash;
        let detection = self.red_detection_stage(
            photometry,
            rule_set.red_flash.chromaticity_distance,
            rule.lookback,
            test,
            Some(gradual),
        );
        let settings = red_cohorts::Settings {
            detection,
            admission,
            limit: rule.area,
            window,
            cap: runs_over(rule.transition_limit()),
            merge_interval: rule.merge_interval,
        };
        if let Some(index) = self
            .red_cohorts
            .iter()
            .position(|cohort| cohort.settings.counts_like(&settings))
        {
            return index;
        }
        self.red_cohorts.push(red_cohorts::Cohorts::new(settings));
        self.red_cohorts.len() - 1
    }

    /// How many stages run per frame for the selected rule sets, after the
    /// frames pushed so far. A counting stage that counts through another
    /// one counts once it runs on its own, so the number can grow as frames
    /// arrive.
    #[must_use]
    pub fn stages(&self) -> Stages {
        let counting = |kind: fn(&Detection) -> bool| {
            self.countings
                .iter()
                .filter(|stage| stage.stand_in.is_none() && kind(&stage.detection))
                .count()
        };
        Stages {
            luminance: self.photometries.len(),
            detection: self.detections.len(),
            counting: counting(|detection| matches!(detection, Detection::Luminance(_))),
            red_detection: self.red_detections.len(),
            red_counting: counting(|detection| matches!(detection, Detection::Red(_)))
                + self.red_cohorts.len(),
        }
    }
}

/// The warnings for extended flashing of the state that takes `reading`: of luminance flashes,
/// then of red flashes. The state of the second red test has the warning of its red flashes
/// alone. A state that joins for its reading of luminance transitions shares the red flashes of
/// the state before it, as it shares the gradual readings, so `reads_red` is false for
/// it. The state of another field has no warning.
fn extended_states(
    rule_set: &RuleSet,
    reading: Reading,
    reads_red: bool,
    region: u64,
) -> [Option<ExtendedFlashingState>; 2] {
    [reading.red_test == RedTest::Own, reads_red].map(|judges| {
        rule_set
            .extended_flashing
            .filter(|_| judges && !reading.other_field)
            .map(|rule| ExtendedFlashingState::new(rule, region))
    })
}

/// The size of a frame with `format`.
fn frame_size(format: &FrameFormat) -> Result<FrameSize, FrameError> {
    if format.width == 0 || format.height == 0 {
        return Err(FrameError::EmptyFrame);
    }
    let width = usize::try_from(format.width).map_err(|_| FrameError::TooLarge)?;
    let height = usize::try_from(format.height).map_err(|_| FrameError::TooLarge)?;
    width.checked_mul(height).ok_or(FrameError::TooLarge)?;
    Ok(FrameSize { width, height })
}

/// Whether the rule set counts pixels in windows of the frame: for its area
/// limit, or to decide which transitions it admits.
fn measures_windows(rule_set: &RuleSet) -> bool {
    let rule = &rule_set.luminance_flash;
    matches!(rule.area.region, Region::Window { .. }) || rule.admission != Admission::All
}

/// The luminance above which `rule_set` holds the content to its numbers for HDR, in units of
/// 1/65,536 cd/m2, or `None` when it reads the content with one set of numbers.
fn level_for_hdr_numbers(rule_set: &RuleSet, numbers: Numbers) -> Option<u32> {
    match (numbers, rule_set.hdr_numbers_above_cd_m2) {
        // A level above what 32 bits hold is above every luminance: saturating keeps it so.
        (Numbers::Hdr, Some(level)) => Some(level.saturating_mul(LUMINANCE_UNITS_PER_CD_M2)),
        _ => None,
    }
}

/// The longest span of time any of the rule sets asks the clock about.
fn longest_interval(rule_sets: &[RuleSet]) -> Interval {
    rule_sets
        .iter()
        .flat_map(|rule_set| {
            let rule = &rule_set.luminance_flash;
            let synchrony = match rule.admission {
                Admission::All | Admission::FinePattern(_) => None,
                Admission::SynchronyGate(within) => Some(within),
            };
            [Some(rule.lookback), rule.merge_interval, synchrony]
        })
        .flatten()
        .fold(COUNTING_WINDOW, |longest, interval| {
            if interval.is_longer_than(longest) {
                interval
            } else {
                longest
            }
        })
}
