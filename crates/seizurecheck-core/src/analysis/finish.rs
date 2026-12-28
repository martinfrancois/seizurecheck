//! Ending an analysis: the result of each rule set, its verdict and the interpretations it
//! lists.

use crate::colour::Transfer;
use crate::flash::extended::ExtendedFlashingState;
use crate::flash::in_view::LargeInView;
use crate::flash::moving::MovingFlashState;
use crate::frame::Timestamp;
use crate::pattern::{Band, PatternResult, PatternRuleState, Timeline};
use crate::photometry::{PhotometricModel, RedTest, reads_the_red_share_in_bt709};
use crate::rule_set::{
    COUNTING_WINDOW, FlashKind, Interpretation, Lenient, LenientReading, Numbers, ReliedOn, RuleSet,
};
use crate::viewing_condition::{Screen, ViewingCondition, Window};

use super::counting::CountingStage;
use super::join::{self, Joining};
use super::marking::FlashFailures;
use super::result::{
    Analysis, AnalysisError, CountKind, CountStretch, Failure, FlashMap, FrameTime,
    LargestFlashArea, Limit, RuleSetResult, Verdict, Warning, WarningKind,
};
use super::rule_state::{RuleState, frame_pixels};
use super::spans::{Gate, Span};
use super::tier::{MovingTierUses, TierState};
use super::{Analyzer, RedDetectionStage, RedTransition, measure_patterns};

/// The warnings of a rule set in the order they begin: `tier_warnings`,
/// those of `extended`, whose last frame ends at `end` where the analysis
/// gives one, those of `moving` and those of `in_view`. The warnings for
/// extended flashing of luminance and of red flashes whose frames overlap or
/// follow each other are one, and so are those of `in_view`. Where two begin
/// at the same frame, they keep this order.
fn in_order(
    mut tier_warnings: Vec<Warning>,
    extended: [Option<ExtendedFlashingState>; 2],
    moving: Option<MovingFlashState>,
    in_view: [Option<LargeInView>; 2],
    end: Option<i64>,
) -> Vec<Warning> {
    let [luminance, red] =
        extended.map(|state| state.map_or_else(Vec::new, |state| state.finish(end)));
    tier_warnings.extend(join::warnings(luminance, red, &[]));
    tier_warnings.extend(moving.into_iter().flat_map(MovingFlashState::finish));
    let [luminance, red] = in_view.map(|state| state.map_or_else(Vec::new, LargeInView::finish));
    tier_warnings.extend(join::warnings(luminance, red, &[]));
    tier_warnings.sort_by_key(|warning| warning.start.frame);
    tier_warnings
}

/// The span of the flashes that `failure` reports, where it is for luminance flashes.
fn flashes_of_the_failure(failure: &Failure) -> Option<[Timestamp; 2]> {
    (failure.kind == FlashKind::Luminance && failure.limit != Limit::SceneChanges)
        .then_some([failure.start.timestamp, failure.end.timestamp])
}

/// The span of the flashes that `warning` reports, where they passed through the relaxed tier.
fn flashes_of_the_tier(warning: &Warning) -> Option<[Timestamp; 2]> {
    (warning.kind == WarningKind::RelaxedTier)
        .then_some([warning.start.timestamp, warning.end.timestamp])
}

/// Whether `warning` of a possible flash on a moving object is about flashes that the count found
/// from `start` to `end`: it begins and ends within a counting window of them. A window that ends
/// that close holds some of them too, see
/// `docs/adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md`.
fn is_about_the_flashes(warning: &Warning, [start, end]: [Timestamp; 2]) -> bool {
    within_a_window(warning.start.timestamp, start) && within_a_window(end, warning.end.timestamp)
}

/// Whether `later` is no more than a counting window after `earlier`.
fn within_a_window(earlier: Timestamp, later: Timestamp) -> bool {
    let ticks = i128::from(later.pts) - i128::from(earlier.pts);
    let units = i128::from(COUNTING_WINDOW.numerator()) * i128::from(later.time_base.denominator());
    ticks * i128::from(later.time_base.numerator()) * i128::from(COUNTING_WINDOW.denominator())
        <= units
}

/// Leaves out of `warnings` those for flashes that are large in the view where
/// the flashing is over the area limit, given the `failures` and the uses of
/// the relaxed tier that broke one of its limits, and joins the rest.
fn settle_large_in_view(
    warnings: &mut Vec<Warning>,
    failures: &[Failure],
    broken_tier_uses: &[Warning],
) {
    // Flashing over the area limit is in a failure, in the warning of the
    // relaxed tier or in a use of it that broke a limit, maybe outside the
    // time range. Its smaller area just before and after is a part of it.
    let over_the_area_limit: Vec<(u64, u64)> = failures
        .iter()
        .filter(|failure| failure.limit != Limit::SceneChanges)
        .map(|failure| (failure.start.frame, failure.end.frame))
        .chain(
            warnings
                .iter()
                .filter(|warning| warning.kind == WarningKind::RelaxedTier)
                .chain(broken_tier_uses)
                .map(|warning| (warning.start.frame, warning.end.frame)),
        )
        .collect();
    warnings.retain(|warning| {
        warning.kind != WarningKind::LargeInView
            || !over_the_area_limit.iter().any(|&(start, end)| {
                start <= warning.end.frame.saturating_add(1)
                    && warning.start.frame <= end.saturating_add(1)
            })
    });
    join_large_in_view(warnings, &over_the_area_limit);
}

/// Makes one warning of those for flashes that are large in the view that
/// follow each other within a counting window, without one of the spans of
/// frames in `over_the_area_limit` between them.
fn join_large_in_view(warnings: &mut Vec<Warning>, over_the_area_limit: &[(u64, u64)]) {
    let mut last: Option<usize> = None;
    let mut joined: Vec<Warning> = Vec::with_capacity(warnings.len());
    for warning in warnings.drain(..) {
        if warning.kind == WarningKind::LargeInView {
            if let Some(before) = last.map(|index| &mut joined[index])
                && within_a_window(before.end.timestamp, warning.start.timestamp)
                && !over_the_area_limit
                    .iter()
                    .any(|&(start, _)| (before.end.frame..warning.start.frame).contains(&start))
            {
                before.end = warning.end;
                before.take_area(&warning);
                continue;
            }
            last = Some(joined.len());
        }
        joined.push(warning);
    }
    *warnings = joined;
}

/// Those of the largest flash `areas` that stayed within the area limit, of the
/// kinds of flash without one of the `failures`. An area over the limit is in a
/// failure, in the warning of the relaxed tier, or in a use of the tier that
/// broke one of its limits only outside the time range. A flash that moves can
/// use the tier while its pixels stay within the limit. `tier_used` says whether
/// either kind of use was in the time range, and leaves out luminance flashes.
fn within_the_area_limit(
    mut areas: Vec<LargestFlashArea>,
    rule_set: &RuleSet,
    failures: &[Failure],
    tier_used: bool,
) -> Vec<LargestFlashArea> {
    areas.retain(|largest| {
        if tier_used && largest.kind == FlashKind::Luminance {
            return false;
        }
        !rule_set
            .luminance_flash
            .area
            .is_exceeded(largest.area_pixels, largest.region_pixels)
            && failures
                .iter()
                .all(|failure| failure.kind != largest.kind || failure.limit == Limit::SceneChanges)
    });
    areas
}

impl RedDetectionStage {
    /// When a sampled failure can begin without a new transition,
    /// the count has already marked the pair unavailable. The
    /// detector records a pair only when all candidates agree, including
    /// those outside the failing window. See ADR 0457.
    fn describe_start(
        &self,
        failure: &mut Failure,
        gate: Gate,
        meter: &crate::photometry::Photometer,
    ) {
        if failure.kind != crate::rule_set::FlashKind::Red {
            return;
        }
        if gate.limited && gate.first == Some(failure.start) {
            failure.red_transition = Some(RedTransition::RangeStart);
        } else if failure.red_transition.is_none() {
            let Ok(i) = self
                .pairs
                .binary_search_by_key(&failure.start.frame, |&(n, _)| gate.position(n))
            else {
                failure.red_transition = Some(RedTransition::NoCommonPair);
                return;
            };
            let (_, pair) = self.pairs[i];
            failure.red_transition = Some(RedTransition::Measured {
                red: meter.luminance(pair.red),
                other: meter.luminance(pair.other),
            });
        }
    }
}

impl RuleState {
    /// What this state adds to the one before it, when it joins that.
    fn joining(&self) -> Joining {
        // The second red test orders the counts whatever its
        // field, and comes last of the states of each field.
        match self.red_test {
            RedTest::Bt709 => Joining::RedTests,
            RedTest::Own if self.other_field => Joining::Fields,
            RedTest::Own => Joining::LuminanceReadings,
        }
    }
}

impl Analyzer {
    /// The failures of each rule set's limits on flashes that the frames so far have shown, in the
    /// order of the states. Frames that wait for later ones and the areas of red that a replay works
    /// out can still change them.
    pub(super) fn flash_failures_so_far(&self) -> Vec<FlashFailures> {
        let mut states: Vec<&RuleState> = self
            .rules
            .iter()
            .filter(|rule| rule.gives_the_result(&self.photometries))
            .collect();
        states.sort_by_key(|rule| rule.selection);
        let mut found: Vec<(RuleSet, Numbers, Vec<Span>)> = Vec::new();
        for rule in states {
            let [luminance, red] = rule.kinds.each_ref().map(|state| &state.spans);
            let mut failures: Vec<Span> = core::iter::once(luminance)
                .chain(rule.tier.iter().flat_map(TierState::spans_so_far))
                .chain([red])
                .chain(rule.scene.iter().map(|scene| &scene.spans))
                .chain(
                    rule.moving_counts
                        .iter()
                        .flatten()
                        .map(|moving| &moving.spans),
                )
                .flat_map(|spans| spans.clone().into_spans(self.boxes))
                .collect();
            failures.sort_by_key(|span| span.failure.start.frame);
            match found.last_mut() {
                Some((.., before)) if rule.joins_the_state_before => {
                    *before = join::failures(core::mem::take(before), failures, rule.joining());
                }
                _ => found.push((rule.rule_set, rule.numbers, failures)),
            }
        }
        found
            .into_iter()
            .map(|(rule_set, numbers, failures)| FlashFailures {
                rule_set,
                numbers,
                failures: failures_reported_once(failures).0,
            })
            .collect()
    }

    /// Ends the video and gives the result per rule set. The last frame
    /// lasts as long as the time between the last two frames, or, once a
    /// frame after a time range's margin ended the analysis, until the end of
    /// that margin.
    ///
    /// # Errors
    ///
    /// [`AnalysisError::NoFrames`] when no frame was pushed.
    pub fn finish(self) -> Result<Analysis, AnalysisError> {
        self.finish_with(None)
    }

    /// Ends the video, whose last frame stops being shown at `end`, and gives
    /// the result per rule set. The last frame then lasts until `end`, where
    /// [`Self::finish`] lets it last as long as the time between the last two
    /// frames. An `end` at or before the last frame's start changes nothing,
    /// and nor does it once a frame after a time range's margin ended the
    /// analysis: the last frame then lasts until the end of that margin.
    ///
    /// # Errors
    ///
    /// Those of [`Self::finish`], and [`AnalysisError::TimeBaseChanged`] when
    /// `end` has another time base than the frames.
    pub fn finish_at(self, end: Timestamp) -> Result<Analysis, AnalysisError> {
        self.finish_with(Some(end))
    }

    /// Ends the newest frame at the end of the margin after the time range,
    /// when a frame after it ended the analysis, else at `stated`, when either
    /// lies after the newest frame's start. Gives that end in ticks of the
    /// frames' time base.
    pub(super) fn end_last_frame(
        &mut self,
        stated: Option<Timestamp>,
    ) -> Result<Option<i64>, AnalysisError> {
        let Some(end) = self.margin_end.or(stated) else {
            return Ok(None);
        };
        let end = self
            .clock
            .end_of_newest(end)
            // The end belongs to the last frame analysed.
            .map_err(|error| {
                AnalysisError::from_clock(error, self.gate.skipped + self.frames - 1)
            })?;
        if let (Some(timeline), Some(end)) = (self.timeline.as_mut(), end) {
            timeline.end_at(end);
        }
        Ok(end)
    }

    /// [`Self::finish_at`] with the end the video states, if it states one.
    #[expect(
        clippy::too_many_lines,
        reason = "finishes the shared stages once, then assembles each rule's findings and count timeline"
    )]
    fn finish_with(mut self, stated: Option<Timestamp>) -> Result<Analysis, AnalysisError> {
        self.flush_async_pattern_bounds();
        debug_assert!(self.pattern_bounds_resolved());
        if self.frames == 0 {
            return Err(AnalysisError::NoFrames);
        }
        let end = self.end_last_frame(stated)?;
        self.gate.found_a_frame()?;
        if !self.pass1_flashes_finished {
            self.count_runs(true);
            self.pass1_flashes_finished = true;
        }
        let counting_for = self.countings_for();
        let frame_pixels = frame_pixels(self.frame);
        let timeline = self.timeline.as_ref();
        if let Some(timeline) = timeline {
            measure_patterns(
                &mut self.patterns,
                &mut self.rules,
                timeline,
                timeline.end_of_newest(),
                frame_pixels,
                self.gate,
                &self.bands,
                None,
            );
        }
        let patterns = &self.patterns;
        let countings = &self.countings;
        let red_detections = &self.red_detections;
        let transfer = self.format.colour.transfer;
        let red_share_in_bt709 = reads_the_red_share_in_bt709(self.format.colour.primaries);
        let viewing_condition = self.viewing_condition;
        let boxes = self.boxes;
        let photometries = &self.photometries;
        let mut rules = self.rules;
        rules.retain(|rule| rule.gives_the_result(photometries));
        // A state with the numbers for SDR content comes after every other.
        rules.sort_by_key(|rule| rule.selection);
        let mut found: Vec<Found> = Vec::with_capacity(rules.len());
        for mut rule in rules {
            let range_end = self
                .limits
                .and_then(|limits| limits.end_of_range())
                .map(|end| end.pts);
            let joining = rule.joining();
            let (transition_counts, held_at_the_last_frame) = rule.finish_counts(end, range_end);
            let stages = || {
                rule.kinds
                    .iter()
                    .map(|state| &countings[counting_for[state.counting]])
            };
            let mut seen = Seen {
                transfer,
                red_share_in_bt709,
                numbers: rule.numbers,
                merged: stages().any(|stage| stage.counter.has_merged())
                    || rule
                        .kinds
                        .iter()
                        .flat_map(|kind| &kind.cohorts)
                        .any(|&index| self.red_cohorts[index].merged),
                red_against_black: red_detections[rule.red_detection].against_black,
                viewing_condition,
                held_stripes: rule
                    .pattern
                    .as_ref()
                    .is_some_and(|state| state.held_stripes),
                held_dots: rule.pattern.as_ref().is_some_and(|state| state.held_dots),
                bounded_stripe_turn: rule
                    .pattern
                    .as_ref()
                    .is_some_and(|state| state.bounded_stripe_turn),
                fine_pattern_dropped: stages().any(CountingStage::dropped_a_fine_pattern),
                relaxed_tier: rule.tier.as_ref().is_some_and(|tier| tier.decided),
                relaxed_duration_from_a_full_ring: rule
                    .tier
                    .as_ref()
                    .is_some_and(|tier| tier.dated_from_a_full_ring),
                many_transitions_balanced: false,
                moving_flash_found: false,
            };
            let flash_map = flash_map(&rule, countings);
            let largest_flash_areas = rule.largest_flash_areas(frame_pixels);
            // A pattern rule has a detector, so the frames pushed made the timeline.
            let pattern = rule.pattern.zip(timeline).map(|(state, timeline)| {
                let band = patterns[state.detector].band();
                finish_pattern(state, timeline, band, frame_pixels, self.gate)
            });
            let in_view = rule.kinds.each_mut().map(|state| state.in_view.take());
            let [luminance, red] = rule.kinds.map(|state| state.spans);
            let mut tier = rule.tier;
            if let Some(tier) = &mut tier {
                tier.close();
            }
            let [mut moving, moving_red] = rule.moving_counts;
            let moving_tier = moving.as_mut().and_then(|moving| moving.tier.take());
            let moving_tier_decided = moving_tier.as_ref().is_some_and(|tier| tier.decided);
            let moving_tier_uses =
                moving_tier.map_or_else(Default::default, MovingTierUses::finish);
            let (tier_spans, tier_warnings, broken_tier_uses) =
                tier.map_or_else(Default::default, TierState::into_spans);
            let warnings = in_order(tier_warnings, rule.extended, rule.moving, in_view, end);
            let scene = rule.scene.map(|scene| scene.spans);
            let moving = [moving, moving_red]
                .into_iter()
                .flatten()
                .map(|moving| moving.spans);
            let mut failures: Vec<Span> = core::iter::once(luminance)
                .chain(tier_spans)
                .chain([red])
                .chain(scene)
                .chain(moving)
                .flat_map(|spans| spans.into_spans(boxes))
                .collect();
            let detection = &red_detections[rule.red_detection];
            for span in &mut failures {
                detection.describe_start(
                    &mut span.failure,
                    self.gate,
                    &photometries[detection.photometry].photometer,
                );
            }
            // The sort keeps the order of the kinds and limits where two
            // failures begin at the same frame.
            failures.sort_by_key(|span| span.failure.start.frame);
            seen.relaxed_tier |= moving_tier_decided;
            let state = Found {
                rule_set: rule.rule_set,
                photometric_model: rule.photometric_model,
                numbers: rule.numbers,
                window: rule.window,
                other_windows: Vec::new(),
                failures,
                transition_counts,
                held_at_the_last_frame,
                largest_flash_areas,
                warnings,
                broken_tier_uses,
                moving_tier_uses,
                pattern,
                seen,
                flash_map,
            };
            match found.last_mut() {
                // The state it joins came just before it, and either both
                // give the result or neither does.
                Some(before) if rule.joins_the_state_before => {
                    debug_assert_eq!(before.rule_set.id, state.rule_set.id);
                    if rule.other_field
                        && let Some(window) = state.window
                        && before.window != Some(window)
                        && !before.other_windows.contains(&window)
                    {
                        before.other_windows.push(window);
                    }
                    before.join(state, joining);
                }
                _ => found.push(state),
            }
        }
        let results = found.into_iter().map(Found::into_result).collect();
        Ok(Analysis {
            format: self.format,
            frames: self.frames,
            viewing_condition,
            results,
        })
    }
}

/// Where the transitions lie that the counting stages of `rule` admitted, when
/// the analysis maps them.
fn flash_map(rule: &RuleState, countings: &[CountingStage]) -> Option<FlashMap> {
    let [luminance, red] = rule.kinds.each_ref().map(|state| {
        let admits = countings[state.counting].admits();
        countings
            .iter()
            .filter(|stage| stage.admits() == admits)
            .find_map(|stage| stage.tally.as_ref())
    });
    let grid = luminance?.grid();
    let [cell_pixels, columns, rows] = [grid.cell, grid.columns, grid.rows]
        .map(|length| u32::try_from(length).expect("a grid is no larger than its frame"));
    Some(FlashMap {
        cell_pixels,
        columns,
        rows,
        luminance: luminance?.counts().to_vec(),
        red: red?.counts().to_vec(),
    })
}

/// Fail when a result holds any failure or pattern failure, else pass.
fn verdict(failures: &[Failure], pattern: Option<&PatternResult>) -> Verdict {
    if failures.is_empty() && pattern.is_none_or(|pattern| pattern.failures.is_empty()) {
        Verdict::Pass
    } else {
        Verdict::Fail
    }
}

/// Pass when every failure and pattern failure is gone under the lenient
/// readings evaluated together, else fail.
fn verdict_under_lenient_readings(
    failures: &[Failure],
    pattern: Option<&PatternResult>,
) -> Verdict {
    let remains = failures
        .iter()
        .map(|failure| failure.lenient)
        .chain(
            pattern
                .into_iter()
                .flat_map(|pattern| pattern.failures.iter().map(|failure| failure.lenient)),
        )
        .any(|lenient| !lenient.removed_together);
    if remains {
        Verdict::Fail
    } else {
        Verdict::Pass
    }
}

/// The pattern result of `state` once the video has ended, at the positions
/// in the video and with no onset before the first frame `gate` reports.
fn finish_pattern(
    state: PatternRuleState,
    timeline: &Timeline,
    band: &Band,
    frame_pixels: u64,
    gate: Gate,
) -> PatternResult {
    let found = state.finish(timeline, band, frame_pixels, |number| gate.position(number));
    gate.clip_onsets(found)
}

/// What one state of a rule set found, before it becomes the rule set's
/// result.
struct Found {
    rule_set: RuleSet,
    photometric_model: PhotometricModel,
    numbers: Numbers,
    window: Option<Window>,
    /// The windows of the states that joined this one with another field.
    other_windows: Vec<Window>,
    failures: Vec<Span>,
    transition_counts: Vec<CountStretch>,
    /// The kinds of count whose final stretch holds the moment it ends at.
    held_at_the_last_frame: Vec<CountKind>,
    /// The largest flash area of each kind, over the area limit or not, or
    /// `None` where the rule set does not measure it.
    largest_flash_areas: Option<Vec<LargestFlashArea>>,
    warnings: Vec<Warning>,
    /// The frames of each use of the relaxed tier that broke one of its
    /// limits.
    broken_tier_uses: Vec<Warning>,
    /// The warnings of the uses of the relaxed tier by flashes that move, and
    /// the frames of those that broke one of its limits.
    moving_tier_uses: [Vec<Warning>; 2],
    pattern: Option<PatternResult>,
    seen: Seen,
    flash_map: Option<FlashMap>,
}

impl Found {
    /// Takes in what the state that joins this one found under its reading
    /// of luminance transitions or its red test, as `joining` says, see
    /// [`super::join`].
    fn join(&mut self, other: Self, joining: Joining) {
        self.failures =
            join::failures(core::mem::take(&mut self.failures), other.failures, joining);
        self.broken_tier_uses.extend(other.broken_tier_uses);
        for (uses, others) in self.moving_tier_uses.iter_mut().zip(other.moving_tier_uses) {
            uses.extend(others);
        }
        self.warnings = join::warnings(
            core::mem::take(&mut self.warnings),
            other.warnings,
            &self.broken_tier_uses,
        );
        self.transition_counts = join::counts(
            join::Timelines {
                stretches: &self.transition_counts,
                held_at_the_last_frame: &self.held_at_the_last_frame,
            },
            join::Timelines {
                stretches: &other.transition_counts,
                held_at_the_last_frame: &other.held_at_the_last_frame,
            },
            joining,
        );
        for kind in other.held_at_the_last_frame {
            if !self.held_at_the_last_frame.contains(&kind) {
                self.held_at_the_last_frame.push(kind);
            }
        }
        self.largest_flash_areas = self
            .largest_flash_areas
            .take()
            .zip(other.largest_flash_areas)
            .map(|(areas, other)| join::largest_flash_areas(areas, other));
        self.seen.join(&other.seen);
        if let (Some(map), Some(other)) = (&mut self.flash_map, &other.flash_map) {
            map.join(other);
        }
    }

    /// The warnings of the rule set, with those of the relaxed tier for flashes
    /// that move. Flashes that stand still use the tier pixel by pixel too, and
    /// draw that warning alone.
    fn warnings_with_moving_tier(
        warnings: Vec<Warning>,
        broken_uses: &[Warning],
        [moving, broken_by_moving]: [Vec<Warning>; 2],
    ) -> Vec<Warning> {
        if moving.is_empty() && broken_by_moving.is_empty() {
            return warnings;
        }
        let elsewhere = |use_of_the_tier: &Warning| {
            !warnings.iter().any(|warning| {
                warning.kind == WarningKind::RelaxedTier
                    && warning.start.frame <= use_of_the_tier.start.frame
                    && use_of_the_tier.end.frame <= warning.end.frame
            })
        };
        let moving = moving.into_iter().filter(elsewhere).collect();
        join::warnings(warnings, moving, broken_uses)
    }

    /// The rule set's result, with its verdicts and the interpretations it
    /// lists.
    fn into_result(self) -> RuleSetResult {
        let Self {
            rule_set,
            failures,
            largest_flash_areas,
            warnings,
            broken_tier_uses,
            moving_tier_uses,
            pattern,
            mut seen,
            flash_map,
            ..
        } = self;
        let broken_by_moving: Vec<_> = moving_tier_uses[1]
            .iter()
            .map(|broken| [broken.start, broken.end])
            .collect();
        let mut broken_uses = broken_tier_uses;
        broken_uses.extend_from_slice(&moving_tier_uses[1]);
        let mut warnings =
            Self::warnings_with_moving_tier(warnings, &broken_uses, moving_tier_uses);
        let (mut failures, moving_flashes_elsewhere) = failures_reported_once(failures);
        for failure in &mut failures {
            failure.take_highest_count(&self.transition_counts, &self.held_at_the_last_frame);
        }
        let judged: Vec<[Timestamp; 2]> = failures
            .iter()
            .filter_map(flashes_of_the_failure)
            .chain(warnings.iter().filter_map(flashes_of_the_tier))
            .chain(in_a_failure(broken_by_moving, &failures))
            .collect();
        warnings.retain(|warning| {
            warning.kind != WarningKind::MovingFlash
                || !judged
                    .iter()
                    .any(|&flashes| is_about_the_flashes(warning, flashes))
        });
        settle_large_in_view(&mut warnings, &failures, &broken_uses);
        seen.many_transitions_balanced = failures
            .iter()
            .any(|failure| failure.interpretations().next().is_some());
        seen.moving_flash_found = failures
            .iter()
            .any(|failure| failure.limit == Limit::MovingFlashes);
        let mut interpretations = listed_interpretations(&rule_set, &seen);
        if failures.iter().any(|failure| failure.synchronized_red)
            && interpretations.iter().any(|reading| {
                matches!(
                    rule_set.lenient_of(reading),
                    Lenient::Evaluated(
                        LenientReading::LeadingEdgesApart { .. }
                            | LenientReading::LeadingEdgesFramesApart { .. }
                    )
                )
            })
        {
            interpretations.push(crate::rule_set::SYNCHRONIZED_RED_PACING);
        }
        let tier_used = !broken_uses.is_empty()
            || warnings
                .iter()
                .any(|warning| warning.kind == WarningKind::RelaxedTier);
        let largest_flash_areas = largest_flash_areas
            .map(|areas| within_the_area_limit(areas, &rule_set, &failures, tier_used));
        RuleSetResult {
            rule_set,
            verdict: verdict(&failures, pattern.as_ref()),
            verdict_under_lenient_readings: verdict_under_lenient_readings(
                &failures,
                pattern.as_ref(),
            ),
            failures,
            moving_flashes_elsewhere,
            transition_counts: self.transition_counts,
            largest_flash_areas,
            warnings,
            pattern,
            photometric_model: self.photometric_model,
            numbers: self.numbers,
            interpretations,
            window: self.window,
            other_windows: self.other_windows,
            flash_map: flash_map.filter(FlashMap::has_transitions),
        }
    }
}

/// The failures without those of moving flashes that a failure by pixel already reports, and whether
/// one of these reached beyond that failure's bounds.
///
/// A flash that stands still breaks its limit pixel by pixel too, and is reported once. One that
/// goes on when the pixels no longer see enough of it is reported to its end.
fn failures_reported_once(failures: Vec<Span>) -> (Vec<Failure>, bool) {
    let counted_by_pixel: Vec<Failure> = failures
        .iter()
        .map(|span| span.failure)
        .filter(|failure| !matches!(failure.limit, Limit::MovingFlashes | Limit::SceneChanges))
        .collect();
    let mut moving_flashes_elsewhere = false;
    let mut reported = Vec::with_capacity(failures.len());
    for Span {
        failure, moving, ..
    } in failures
    {
        let mut during = counted_by_pixel
            .iter()
            .filter(|counted| {
                moving.is_some()
                    && counted.kind == failure.kind
                    && counted.start.frame <= failure.start.frame
                    && failure.end.frame <= counted.end.frame
            })
            .peekable();
        if during.peek().is_none() {
            reported.push(failure);
        } else if let Some(reach) = moving {
            moving_flashes_elsewhere |= !during.any(|counted| reach.stays_in(counted.bounds));
        }
    }
    (reported, moving_flashes_elsewhere)
}

/// The times of those of `broken_uses` of the relaxed tier that share a frame with a failure. One
/// for the duration of the tier begins long after its flashing did. A use that broke a limit only
/// before a time range has no failure in it.
fn in_a_failure(
    broken_uses: Vec<[FrameTime; 2]>,
    failures: &[Failure],
) -> impl Iterator<Item = [Timestamp; 2]> {
    broken_uses
        .into_iter()
        .filter(|[start, end]| {
            failures
                .iter()
                .any(|failure| failure.start.frame <= end.frame && start.frame <= failure.end.frame)
        })
        .map(|frames| frames.map(|frame| frame.timestamp))
}

/// What an analysis saw of the things an interpretation can depend on.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one fact about the video, and no two exclude each other"
)]
struct Seen {
    transfer: Transfer,
    /// Whether the red share of the content is read in BT.709 primaries
    /// too, beside its own.
    red_share_in_bt709: bool,
    /// The rule set's numbers the verdict is measured with.
    numbers: Numbers,
    /// Whether fast flashes merged at some pixel.
    merged: bool,
    /// Whether some pixel changed between a saturated red and black.
    red_against_black: bool,
    viewing_condition: ViewingCondition,
    /// Whether a transition was dropped as part of a fine, balanced pattern.
    fine_pattern_dropped: bool,
    held_stripes: bool,
    held_dots: bool,
    bounded_stripe_turn: bool,
    /// Whether flashing above the flash limit went to a relaxed tier.
    relaxed_tier: bool,
    /// Whether a relaxed tier dated flashing from the first frame of a
    /// second, for want of a pixel's first run in it.
    relaxed_duration_from_a_full_ring: bool,
    /// Whether some luminance flash failure has enough of its transitions
    /// balanced to name that motion counts as flashing.
    many_transitions_balanced: bool,
    /// Whether a flash that moves across the picture failed.
    moving_flash_found: bool,
}

impl Seen {
    /// Takes in what the state that joins this one saw. Both read the same
    /// video with the same numbers.
    fn join(&mut self, other: &Self) {
        self.merged |= other.merged;
        self.red_against_black |= other.red_against_black;
        self.fine_pattern_dropped |= other.fine_pattern_dropped;
        self.held_stripes |= other.held_stripes;
        self.held_dots |= other.held_dots;
        self.bounded_stripe_turn |= other.bounded_stripe_turn;
        self.relaxed_tier |= other.relaxed_tier;
        self.relaxed_duration_from_a_full_ring |= other.relaxed_duration_from_a_full_ring;
    }
}

/// The interpretations of `rule_set` and of its pattern rule that a result
/// lists, for what the analysis `seen`.
fn listed_interpretations(rule_set: &RuleSet, seen: &Seen) -> Vec<Interpretation> {
    rule_set
        .all_interpretations()
        .filter(|interpretation| interpretation.relied_on.holds(seen))
        .copied()
        .collect()
}

impl ReliedOn {
    /// Whether a verdict relied on an interpretation with this condition.
    fn holds(self, seen: &Seen) -> bool {
        match self {
            Self::Always => true,
            Self::SrgbContent => seen.transfer == Transfer::Srgb,
            Self::SdrVideoContent => seen.transfer == Transfer::SdrVideo,
            Self::Gamma22Content => seen.transfer == Transfer::Gamma22,
            Self::Gamma28Content => seen.transfer == Transfer::Gamma28,
            Self::PngGammaContent => matches!(seen.transfer, Transfer::PngGamma(_)),
            Self::SdrContent => Numbers::of(seen.transfer) == Numbers::Sdr,
            Self::PqContent => seen.transfer == Transfer::Pq,
            Self::HlgContent => seen.transfer == Transfer::Hlg,
            Self::HdrContent => matches!(seen.transfer, Transfer::Pq | Transfer::Hlg),
            Self::RedShareInBt709Primaries => seen.red_share_in_bt709,
            Self::SdrNumbers => seen.numbers == Numbers::Sdr,
            Self::HdrNumbers => seen.numbers == Numbers::Hdr,
            Self::FastFlashesMerged => seen.merged,
            Self::RedAgainstBlack => seen.red_against_black,
            Self::DefaultViewingCondition => seen.viewing_condition == ViewingCondition::Default,
            Self::StatedViewingCondition => seen.viewing_condition.is_stated(),
            Self::ScreenDiagonal => matches!(
                seen.viewing_condition,
                ViewingCondition::Stated(stated) if matches!(stated.screen(), Screen::Diagonal(_))
            ),
            Self::DistanceRange => matches!(
                seen.viewing_condition,
                ViewingCondition::Stated(stated)
                    if stated.distance().farthest_of_a_range().is_some()
            ),
            Self::ShownAt => matches!(seen.viewing_condition, ViewingCondition::ShownAt(_)),
            Self::HeldStripes => seen.held_stripes,
            Self::HeldDots => seen.held_dots,
            Self::BoundedStripeTurn => seen.bounded_stripe_turn,
            Self::FinePatternDropped => seen.fine_pattern_dropped,
            Self::RelaxedTier => seen.relaxed_tier,
            Self::RelaxedDurationFromTheStartOfTheSecond => seen.relaxed_duration_from_a_full_ring,
            Self::ManyTransitionsBalanced => seen.many_transitions_balanced,
            Self::MovingFlashFound => seen.moving_flash_found,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{flashes_of_the_failure, flashes_of_the_tier, is_about_the_flashes};
    use crate::analysis::result::{
        Failure, FrameArea, FrameTime, LenientOutcome, Limit, Warning, WarningKind,
    };
    use crate::flash::counting::Bounds;
    use crate::frame::{TimeBase, Timestamp};
    use crate::rule_set::FlashKind;

    const BOUNDS: Bounds = Bounds {
        left: 0,
        top: 0,
        right: 2,
        bottom: 2,
    };

    /// Frame `frame` at 30 frames per second.
    fn at(frame: u32) -> FrameTime {
        FrameTime {
            frame: frame.into(),
            timestamp: Timestamp {
                pts: frame.into(),
                time_base: TimeBase::new(1, 30).expect("a time base above 0"),
            },
        }
    }

    /// A warning over the frames `start` to `end`.
    fn warning(kind: WarningKind, start: u32, end: u32) -> Warning {
        Warning {
            kind,
            clause: "2.1",
            start: at(start),
            end: at(end),
            area_pixels: 4,
            region_pixels: 4,
            bounds: BOUNDS,
        }
    }

    /// Whether a warning over the frames `start` to `end` is about a failure of `limit` over the
    /// frames 100 to 110.
    fn is_dropped(start: u32, end: u32, limit: Limit) -> bool {
        let failure = Failure {
            synchronized_red: false,
            kind: FlashKind::Luminance,
            clause: "2.1",
            limit,
            start: at(100),
            end: at(110),
            transitions: 7,
            transitions_lower_bound: false,
            area_pixels: 4,
            region_pixels: 4,
            bounds: BOUNDS,
            at_start: FrameArea::of_one_reading(4, BOUNDS),
            window: None,
            focus: None,
            red_transition: None,
            balanced_transitions: None,
            lenient: LenientOutcome::REMAINS,
        };
        flashes_of_the_failure(&failure).is_some_and(|flashes| {
            is_about_the_flashes(&warning(WarningKind::MovingFlash, start, end), flashes)
        })
    }

    #[test]
    fn a_warning_within_a_second_of_a_flash_failure_is_about_it() {
        assert!(is_dropped(70, 140, Limit::Flashes));
        assert!(!is_dropped(69, 140, Limit::Flashes));
        assert!(!is_dropped(70, 141, Limit::Flashes));
        assert!(!is_dropped(70, 140, Limit::SceneChanges));
    }

    #[test]
    fn a_warning_within_a_second_of_flashes_in_the_relaxed_tier_is_about_them() {
        let is_dropped = |start, end, kind| {
            flashes_of_the_tier(&warning(kind, 100, 110)).is_some_and(|flashes| {
                is_about_the_flashes(&warning(WarningKind::MovingFlash, start, end), flashes)
            })
        };
        assert!(is_dropped(70, 140, WarningKind::RelaxedTier));
        assert!(!is_dropped(69, 140, WarningKind::RelaxedTier));
        assert!(!is_dropped(70, 141, WarningKind::RelaxedTier));
        assert!(!is_dropped(70, 140, WarningKind::ExtendedFlashing));
    }
}
