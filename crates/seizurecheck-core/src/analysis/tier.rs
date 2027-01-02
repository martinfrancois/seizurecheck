//! The relaxed tier of a rule set, which decides for luminance flashes in place of the flash
//! limit, with its uses under the lenient readings.

use crate::bands::Bands;
use crate::flash::balance::BalancedTransitions;
use crate::flash::clock::{Clock, FrameNumber};
use crate::flash::counting::{BatchOverSnap, Bounds, Counter, FlashArea, RunReadings};
use crate::flash::moving_count::{MovingArea, MovingFlashes, cell_of, cell_side};
use crate::flash::tier::RunStrengths;
use crate::frame::Timestamp;
use crate::rule_set::{FlashKind, FlashRule, LenientReading, Readings, RelaxedTier, StrengthLimit};

use super::counting::{Counted, CountedFrame};
use super::marking::Marking;
use super::result::{Failure, FrameTime, LenientOutcome, Limit, Warning, WarningKind};
use super::rule_state::runs_over;
use super::spans::{Found, Gate, Judged, Spans};
use super::stages::detection_for;

/// One unbroken span of frames in which the flash area is over the area
/// limit of a rule set with a relaxed tier.
#[derive(Debug)]
struct TierUse {
    /// The warning the span draws when it breaks no limit of the tier, over
    /// the frames of the span that are reported.
    warning: Option<Warning>,
    /// The oldest transition within the counting window of the first frame.
    since: FrameTime,
    /// The latest transition of the flash area.
    until: FrameTime,
    /// Whether any frame of the span broke a limit of the tier.
    broke_a_limit: bool,
}

/// One unbroken span of frames in which the flash area is over the area
/// limit of a rule set with a relaxed tier, under a combination of lenient
/// readings: its flashing dates the same way as a [`TierUse`] does.
#[derive(Clone, Copy, Debug)]
struct LenientTierUse {
    since: Timestamp,
    until: Timestamp,
}

/// A combination of the lenient readings that change a relaxed tier: of the
/// direction, and of the date of flashing from a full ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TierReadings {
    direction_never_expires: bool,
    from_the_oldest_run: bool,
}

impl TierReadings {
    /// The combinations other than the reading applied, in the order of
    /// [`TierState::lenient`].
    const LENIENT: [Self; 3] = [
        Self {
            direction_never_expires: true,
            from_the_oldest_run: false,
        },
        Self {
            direction_never_expires: false,
            from_the_oldest_run: true,
        },
        Self {
            direction_never_expires: true,
            from_the_oldest_run: true,
        },
    ];

    fn of(readings: Readings) -> Self {
        Self {
            direction_never_expires: readings.contains(LenientReading::DirectionNeverExpires),
            from_the_oldest_run: readings.contains(LenientReading::DurationFromTheOldestRun),
        }
    }

    fn pixels(self) -> RunReadings {
        RunReadings {
            direction_never_expires: self.direction_never_expires,
            leading_edges_apart: false,
        }
    }
}

/// A red pixel in the luminance flash area, under the applied reading and
/// under the reading that drops the first run after a pause.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum RedOverlap {
    #[default]
    None,
    AfterPause,
    InBoth,
}

impl RedOverlap {
    const fn any(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Each test keeps its own dates. A newer BT.709 transition at a pixel
/// must not extend the life of an older transition in the original primaries.
#[derive(Clone, Copy, Default)]
struct TierOverlap {
    own: RedOverlap,
    bt709: RedOverlap,
}

impl TierOverlap {
    fn under(self, readings: Readings) -> RedOverlap {
        if readings.contains(LenientReading::RedShareInOwnPrimariesAlone) {
            self.own
        } else {
            self.own.max(self.bt709)
        }
    }
}

/// Tiers share dates only when they read the same red detection stages.
#[derive(Debug, Default)]
pub(super) struct RedHistory {
    pub(super) detections: Vec<usize>,
    pub(super) bands: Vec<RedBand>,
    pub(super) bt709: Vec<RedBand>,
    /// The newest of those dates in each cell of the frame, under either test,
    /// for the flashes that move. It is up to date with the frame that the
    /// rule sets are at, while a batch takes `bands` ahead of them.
    pub(super) cells: Vec<FrameNumber>,
}

impl RedHistory {
    /// Takes the newest dates in the cells from `first_cell` on.
    pub(super) fn record_cells(&mut self, first_cell: usize, dates: &[FrameNumber]) {
        let until = first_cell + dates.len();
        if self.cells.len() < until {
            self.cells.resize(until, 0);
        }
        for (cell, &date) in self.cells[first_cell..until].iter_mut().zip(dates) {
            *cell = (*cell).max(date);
        }
    }

    /// Lets go of every date.
    pub(super) fn release(&mut self) {
        self.bands = Vec::new();
        self.bt709 = Vec::new();
        self.cells = Vec::new();
    }

    /// The first frame of a gradual change must still be in the window.
    /// Sampled changes are dated by the frame on which they are detected.
    pub(super) fn record_frame(
        &mut self,
        detections: &[super::stages::RedDetectionStage],
        width: usize,
        number: FrameNumber,
    ) {
        use super::stages::GradualRed;
        use crate::flash::red::ExcursionSource as _;

        let band_pixels = width * crate::bands::BAND_ROWS;
        for &index in &self.detections {
            let stage = &detections[index];
            if !stage.any_transition && !stage.differs_at(number) {
                continue;
            }
            let bands = match stage.test {
                crate::photometry::RedTest::Own => &mut self.bands,
                crate::photometry::RedTest::Bt709 => &mut self.bt709,
            };
            let pixels = stage.transitions.len();
            bands.resize_with(pixels.div_ceil(band_pixels), RedBand::default);
            let height = pixels / width;
            let side = cell_side(width, height);
            self.cells
                .resize(width.div_ceil(side) * height.div_ceil(side), 0);
            let mut dates = RedDates {
                bands,
                cells: &mut self.cells,
                size: [width, side],
            };
            for (band, differences) in stage.differences(number).enumerate() {
                for of in differences {
                    if let Some(change) = of.unbroken {
                        let pixel = band * band_pixels + of.pixel as usize;
                        dates.record_one(pixel, change.origin_frame, pixels);
                    }
                }
            }
            if !stage.any_transition {
                continue;
            }
            // The source of the dates is chosen here, outside the loop over the pixels.
            match &stage.gradual {
                None => dates.record(stage, |_| number),
                Some(GradualRed::SingleChannel(legs)) => {
                    let legs = legs.as_slice();
                    dates.record(stage, |pixel| legs.origin_frame(pixel));
                }
                Some(GradualRed::RedShare { states, .. }) => match states.origins_slice() {
                    Some(origins) => dates.record(stage, |pixel| origins[pixel]),
                    None => dates.record(stage, |pixel| states.origin_frame(pixel)),
                },
            }
        }
    }
}

/// Where the red dates of one test go.
struct RedDates<'a> {
    bands: &'a mut [RedBand],
    cells: &'a mut [FrameNumber],
    /// The width of the frame and the side of a cell, in pixels.
    size: [usize; 2],
}

impl RedDates<'_> {
    /// Takes a change at one of the `pixels` of the frame.
    fn record_one(&mut self, pixel: usize, date: FrameNumber, pixels: usize) {
        let [width, side] = self.size;
        let band_pixels = width * crate::bands::BAND_ROWS;
        let band = pixel / band_pixels;
        let len = band_pixels.min(pixels - band * band_pixels);
        self.bands[band].record(pixel % band_pixels, date, len);
        let cell = &mut self.cells[cell_of(pixel, width, side)];
        *cell = (*cell).max(date);
    }

    /// Takes the transitions of the newest frame of `stage`, each with the
    /// date that `date_of` gives its pixel.
    fn record(
        &mut self,
        stage: &super::stages::RedDetectionStage,
        date_of: impl Fn(usize) -> FrameNumber,
    ) {
        let [width, side] = self.size;
        let band_pixels = width * crate::bands::BAND_ROWS;
        let band_any = stage.band_any_slice();
        for (band, events) in stage.transitions.chunks(band_pixels).enumerate() {
            if band_any.is_some_and(|active| !active[band]) {
                continue;
            }
            let dst = &mut self.bands[band];
            if dst.dates.is_empty() {
                if band_any.is_none() && !events.iter().any(Option::is_some) {
                    continue;
                }
                dst.resize(events.len());
            }
            let base = band * band_pixels;
            for (offset, event) in events.iter().enumerate() {
                if event.is_some() {
                    let date = date_of(base + offset);
                    dst.take(offset, date);
                    let cell = &mut self.cells[cell_of(base + offset, width, side)];
                    *cell = (*cell).max(date);
                }
            }
        }
    }
}

/// The most recent qualifying red date at each pixel. One transition
/// suffices, even in a band that never contributes a large enough group
/// of pixels to a red flash.
#[derive(Debug, Default)]
pub(super) struct RedBand {
    newest: FrameNumber,
    dates: Vec<FrameNumber>,
    /// The newest date of each block of 64 pixels. Few blocks have a recent one, so this tells
    /// nearly all of them apart without reading the dates of their pixels.
    newest_of_blocks: Vec<FrameNumber>,
}

impl RedBand {
    pub(super) fn record(&mut self, pixel: usize, date: FrameNumber, len: usize) {
        if self.dates.is_empty() {
            self.resize(len);
        }
        self.take(pixel, date);
    }

    fn resize(&mut self, pixels: usize) {
        self.dates.resize(pixels, 0);
        self.newest_of_blocks.resize(pixels.div_ceil(64), 0);
    }

    fn take(&mut self, pixel: usize, date: FrameNumber) {
        for newest in [
            &mut self.dates[pixel],
            &mut self.newest_of_blocks[pixel / 64],
            &mut self.newest,
        ] {
            *newest = (*newest).max(date);
        }
    }

    /// Whether a pixel of `pixels` is in both changes: its red date is `from` or later, and
    /// `luminance` finds its oldest required run, which started after a pause or not. Asks only for
    /// the pixels that `reaching` marks in their block of 64. Both count from the start of `pixels`,
    /// which is the start of a block.
    pub(super) fn overlap(
        &self,
        from: FrameNumber,
        pixels: core::ops::Range<usize>,
        mut reaching: impl FnMut(usize) -> u64,
        mut luminance: impl FnMut(usize) -> Option<bool>,
    ) -> RedOverlap {
        if self.newest < from || self.dates.is_empty() {
            return RedOverlap::None;
        }
        debug_assert!(pixels.start.is_multiple_of(64));
        let mut found = RedOverlap::None;
        let blocks = &self.newest_of_blocks[pixels.start / 64..pixels.end.div_ceil(64)];
        for (block, &newest) in blocks.iter().enumerate() {
            if newest < from {
                continue;
            }
            let mut open = reaching(block);
            if open == 0 {
                continue;
            }
            let first = block * 64;
            let dates = &self.dates[pixels.clone()][first..];
            for (offset, &date) in dates.iter().take(64).enumerate() {
                open &= !(u64::from(date < from) << offset);
            }
            open &= !0 >> (64 - dates.len().min(64));
            while open != 0 {
                let offset = open.trailing_zeros() as usize;
                open &= open - 1;
                if let Some(after_pause) = luminance(first + offset) {
                    if !after_pause {
                        return RedOverlap::InBoth;
                    }
                    found = RedOverlap::AfterPause;
                }
            }
        }
        found
    }
}

/// Which limits of a relaxed tier one frame breaks under one combination of
/// readings.
#[derive(Clone, Copy, Debug, Default)]
struct TierBreaks {
    flashes: bool,
    strength: bool,
    duration: bool,
}

/// The relaxed tier of one rule set, with what was found so far.
#[derive(Debug)]
pub(super) struct TierState {
    tier: RelaxedTier,
    red_history: usize,
    pub(super) strengths: RunStrengths,
    /// Frame number whose strengths were already recorded inside `measure_and_detect_fused`.
    pub(super) fused_strength_frame: Option<FrameNumber>,
    /// The use of the tier that includes the newest frame.
    open: Option<TierUse>,
    /// Whether the flash area was ever over the area limit, so that the tier
    /// decided.
    pub(super) decided: bool,
    /// Whether a use of the tier was dated from the first frame of its
    /// first second, because a ring was full of runs of that second.
    pub(super) dated_from_a_full_ring: bool,
    flashes: Spans,
    strength: Spans,
    duration: Spans,
    denied_by_red: Spans,
    warnings: Vec<Warning>,
    /// The frames of each use of the tier that broke one of its limits, as
    /// its warning would have named them.
    broken_uses: Vec<Warning>,
    /// The use of the tier that includes the newest frame under each
    /// combination of [`TierReadings::LENIENT`], in its order.
    lenient: [Option<LenientTierUse>; TierReadings::LENIENT.len()],
    /// The lenient readings the rule set evaluates.
    evaluated: Vec<LenientReading>,
}

impl TierState {
    pub(super) fn transition_limit(&self) -> u32 {
        self.tier.transition_limit()
    }

    /// Releases per-pixel run-strength buffers once Pass 1 has finished counting all frames.
    pub(super) fn release_pass1_buffers(&mut self) {
        self.strengths.release_pass1_buffers();
    }

    /// The failures of each limit of the tier.
    pub(super) fn failures(&self) -> [&Spans; 4] {
        [
            &self.flashes,
            &self.strength,
            &self.duration,
            &self.denied_by_red,
        ]
    }

    pub(super) fn new(
        tier: RelaxedTier,
        strength: StrengthLimit,
        pixels: usize,
        evaluated: Vec<LenientReading>,
        red_history: usize,
    ) -> Self {
        Self {
            tier,
            red_history,
            strengths: RunStrengths::new(pixels, strength),
            fused_strength_frame: None,
            open: None,
            decided: false,
            dated_from_a_full_ring: false,
            flashes: Spans::default(),
            strength: Spans::default(),
            duration: Spans::default(),
            denied_by_red: Spans::default(),
            warnings: Vec::new(),
            broken_uses: Vec::new(),
            lenient: [None; TierReadings::LENIENT.len()],
            evaluated,
        }
    }

    /// Closes any open tier use and records no tier failures on a frame proven
    /// not to exceed the entry flash area limit.
    pub(super) fn take_not_over(&mut self) {
        self.close();
        for spans in [
            &mut self.flashes,
            &mut self.strength,
            &mut self.duration,
            &mut self.denied_by_red,
        ] {
            spans.track(None);
        }
        self.lenient = [None; TierReadings::LENIENT.len()];
    }

    /// Whether `tier_snap.since` can be read on the next frame (false once `open` and all
    /// `lenient` spans are already open, skipping `update_since` on >99% of storm frames).
    pub(crate) fn needs_since(&self) -> bool {
        self.open.is_none() || self.lenient.iter().any(Option::is_none)
    }

    /// Exact equivalent of [`Self::take_counted`] for a frame of a band-persistent
    /// batch whose entry flash area, fast area, strength flags, balanced transitions,
    /// and all four `flashing_since` dates were captured inline in Phase 1 while the
    /// band rings and strengths were L2-hot.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "batch tier step takes precomputed Phase-1 snapshot, rule, clock, frame metadata and gate"
    )]
    pub(super) fn take_counted_batch(
        &mut self,
        rule: &FlashRule,
        snap: &BatchOverSnap,
        balanced: Option<BalancedTransitions>,
        red_overlap: RedOverlap,
        frame_pixels: u64,
        number: FrameNumber,
        at: FrameTime,
        window_from: FrameNumber,
        clock: &Clock,
        gate: Gate,
    ) {
        let area = snap.area;
        let newest = Judged {
            at,
            number,
            window_from,
            frame_pixels,
            balanced,
        };
        let Some(bounds) = newest.over(area, rule.area) else {
            self.take_not_over();
            return;
        };
        let tier_snap = snap
            .tier
            .as_ref()
            .expect("tiered batch snapshot includes relaxed-tier measurements");
        let fast = tier_snap.fast_area;
        let flashing = tier_snap.flashing;
        self.decided = true;
        let tier_use = match &mut self.open {
            Some(tier_use) => tier_use,
            open @ None => {
                let since = tier_snap.since[0].expect("the flash area has a pixel");
                self.dated_from_a_full_ring |= since.ring_was_full;
                open.insert(TierUse {
                    warning: None,
                    since: FrameTime {
                        frame: gate.position(since.frame),
                        timestamp: clock.timestamp_of(since.frame),
                    },
                    until: newest.at,
                    broke_a_limit: false,
                })
            }
        };
        if gate.reports(newest.at) {
            tier_use.warn(self.tier.clause, newest, area.pixels, bounds);
        }
        if flashing.run_started {
            tier_use.until = newest.at;
        }

        let found = |limit, transitions| Found {
            kind: FlashKind::Luminance,
            clause: self.tier.clause,
            limit,
            transitions,
        };
        let entry_transitions = rule.transition_limit() + 1;
        let too_fast = newest.over(fast, rule.area).map(|bounds| {
            let found = found(Limit::RelaxedFlashes, self.tier.transition_limit() + 1);
            newest.failure(found, fast.pixels, bounds, LenientOutcome::REMAINS)
        });
        let too_strong = newest.over(flashing.strong, rule.area).map(|bounds| {
            let found = found(Limit::RelaxedStrength, entry_transitions);
            newest.failure(
                found,
                flashing.strong.pixels,
                bounds,
                LenientOutcome::REMAINS,
            )
        });
        let (since, until) = (tier_use.since, tier_use.until);
        let too_long = clock
            .is_longer_apart(since.timestamp, until.timestamp, self.tier.longest)
            .then(|| {
                let limit = Limit::RelaxedDuration {
                    since: gate.clip(since),
                    until: gate.clip(until),
                };
                newest.failure(
                    found(limit, entry_transitions),
                    area.pixels,
                    bounds,
                    LenientOutcome::REMAINS,
                )
            });
        let denied = red_overlap.any().then(|| {
            newest.failure(
                found(Limit::Flashes, entry_transitions),
                area.pixels,
                bounds,
                LenientOutcome::REMAINS,
            )
        });
        tier_use.broke_a_limit |=
            too_fast.is_some() || too_strong.is_some() || too_long.is_some() || denied.is_some();

        let mut breaks = [None; TierReadings::LENIENT.len()];
        for (index, readings) in TierReadings::LENIENT.into_iter().enumerate() {
            let pixels = readings.pixels();
            let is_over = |a: FlashArea| {
                rule.area
                    .is_exceeded(a.pixels_under(pixels), newest.frame_pixels)
            };
            if !is_over(area) {
                self.lenient[index] = None;
                continue;
            }
            let l_use = match &mut self.lenient[index] {
                Some(l_use) => l_use,
                open @ None => {
                    let since_idx = usize::from(readings.direction_never_expires)
                        + 2 * usize::from(readings.from_the_oldest_run);
                    let since = tier_snap.since[since_idx].expect("the flash area has a pixel");
                    open.insert(LenientTierUse {
                        since: clock.timestamp_of(since.frame),
                        until: newest.at.timestamp,
                    })
                }
            };
            let started = if readings.direction_never_expires {
                flashing.run_started_without_pauses
            } else {
                flashing.run_started
            };
            if started {
                l_use.until = newest.at.timestamp;
            }
            breaks[index] = Some(TierBreaks {
                flashes: is_over(fast),
                strength: is_over(flashing.strong),
                duration: clock.is_longer_apart(l_use.since, l_use.until, self.tier.longest),
            });
        }

        let too_fast = self.with_lenient(too_fast, &breaks, |b| b.flashes);
        let too_strong = self.with_lenient(too_strong, &breaks, |b| b.strength);
        let too_long = self.with_lenient(too_long, &breaks, |b| b.duration);
        // The batch path only runs for content with a single red test.
        let denied = self.with_lenient_denied(
            denied,
            &breaks,
            TierOverlap {
                own: red_overlap,
                bt709: RedOverlap::None,
            },
        );
        self.flashes.track(gate.pass(too_fast));
        self.strength.track(gate.pass(too_strong));
        self.duration.track(gate.pass(too_long));
        self.denied_by_red.track(gate.pass(denied));
    }

    /// Ends the use of the tier that the frame before was in. It draws a
    /// warning when it stayed within every limit.
    pub(super) fn close(&mut self) {
        let Some(tier_use) = self.open.take() else {
            return;
        };
        if tier_use.broke_a_limit {
            self.broken_uses.extend(tier_use.warning);
        } else {
            self.warnings.extend(tier_use.warning);
        }
    }

    /// Takes `frame` into the tier. The stage of the luminance transitions
    /// of `rule` counted the frame, and `detection` is the index of the
    /// detection stage that found those transitions. Records how strong the
    /// runs of the frame's transitions are, then applies the tier.
    pub(super) fn take_counted(
        &mut self,
        rule: &FlashRule,
        detection: usize,
        frame: &mut CountedFrame<'_>,
        marking: Option<&mut Marking>,
    ) {
        let Counted {
            number,
            arrival,
            has_transitions,
            area,
        } = frame.counted;
        let frame_pixels = frame.pixels();
        // A rule set with a tier admits every transition, so the frame is
        // counted as it arrives: the detection stage and the clock still
        // hold it.
        if has_transitions && self.fused_strength_frame != Some(number) {
            let detection = &frame.detections[detection_for(frame.detections, detection)];
            self.strengths.record(
                frame
                    .stage
                    .admitted_slice(frame.detections, frame.red_detections),
                detection.band_any_slice(),
                &detection.origins,
                frame.photometries[detection.photometry].luminance.now(),
                &frame.stage.counter,
                number,
                frame.bands,
            );
        }
        let over = area.bounds.is_some() && rule.area.is_exceeded(area.pixels, frame_pixels);
        let balanced = if over { frame.balanced() } else { None };
        let red_overlap = if over {
            let place = runs_over(frame.stage.transition_limit) - 1;
            let size = frame.bands.width() * crate::bands::BAND_ROWS;
            let history = &frame.tier_red[self.red_history];
            let in_bands = |bands: &[RedBand]| {
                let mut found = RedOverlap::None;
                for (band, red) in bands.iter().enumerate() {
                    let overlap = red.overlap(
                        arrival.window_from,
                        0..red.dates.len(),
                        |_| !0,
                        |offset| {
                            frame.stage.counter.tier_pixel(
                                band * size + offset,
                                place,
                                number,
                                arrival.window_from,
                            )
                        },
                    );
                    found = found.max(overlap);
                    if found == RedOverlap::InBoth {
                        break;
                    }
                }
                found
            };
            TierOverlap {
                own: in_bands(&history.bands),
                bt709: in_bands(&history.bt709),
            }
        } else {
            TierOverlap::default()
        };
        // The counted area holds its pixels under the reading applied only, and the lenient
        // readings of the tier need each count of its own.
        let together = if over {
            self.strengths.ensure_dense_synced();
            frame.stage.counter.tier_frame(
                runs_over(frame.stage.transition_limit) - 1,
                runs_over(self.tier.transition_limit()) - 1,
                arrival.window_from,
                number,
                &self.strengths.strong,
                frame.bands,
            )
        } else {
            None
        };
        let area = if let Some((measured, _, _)) = together {
            measured
        } else if over {
            frame.area_under_readings(runs_over(frame.stage.transition_limit))
        } else {
            area
        };
        let newest = Judged {
            at: arrival.at,
            number,
            window_from: arrival.window_from,
            frame_pixels,
            balanced,
        };
        self.track(
            together,
            rule,
            &frame.stage.counter,
            area,
            red_overlap,
            frame.clock,
            newest,
            frame.gate,
            frame.bands,
            marking,
        );
    }

    /// Applies the tier to the newest frame: `counter` holds the runs of
    /// the luminance transitions of `rule`, `area` its flash area at the
    /// frame, and `clock` the frame times.
    ///
    /// The duration runs from the oldest transition within the counting
    /// window of the first frame over the area limit to the latest
    /// transition of the flash area while it stays over it, see
    /// `docs/adr/0086-a-relaxed-tier-measures-strength-and-duration-from-the-run-rings.md`.
    #[expect(
        clippy::too_many_arguments,
        reason = "one step with its inputs; a struct for them would be built for this call alone"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "the relaxed readings advance together from the same run rings"
    )]
    fn track(
        &mut self,
        together: Option<(FlashArea, FlashArea, crate::flash::tier::Flashing)>,
        rule: &FlashRule,
        counter: &Counter,
        area: FlashArea,
        red_overlap: TierOverlap,
        clock: &Clock,
        newest: Judged,
        gate: Gate,
        bands: &Bands,
        marking: Option<&mut Marking>,
    ) {
        let entry_runs = runs_over(rule.transition_limit());
        let Some(bounds) = newest.over(area, rule.area) else {
            self.take_not_over();
            return;
        };
        self.decided = true;
        let window_from = newest.window_from;
        let flashing = together.map_or_else(
            || {
                self.strengths
                    .measure(counter, entry_runs, window_from, newest.number, bands)
            },
            |v| v.2,
        );
        let tier_use = match &mut self.open {
            Some(tier_use) => tier_use,
            open @ None => {
                let since = counter
                    .flashing_since_parallel(
                        entry_runs,
                        window_from,
                        RunReadings::default(),
                        false,
                        bands,
                    )
                    .expect("the flash area has a pixel");
                self.dated_from_a_full_ring |= since.ring_was_full;
                open.insert(TierUse {
                    warning: None,
                    since: FrameTime {
                        frame: gate.position(since.frame),
                        timestamp: clock.timestamp_of(since.frame),
                    },
                    until: newest.at,
                    broke_a_limit: false,
                })
            }
        };
        if gate.reports(newest.at) {
            tier_use.warn(self.tier.clause, newest, area.pixels, bounds);
        }
        if flashing.run_started {
            tier_use.until = newest.at;
        }

        let found = |limit, transitions| Found {
            kind: FlashKind::Luminance,
            clause: self.tier.clause,
            limit,
            transitions,
        };
        let entry_transitions = rule.transition_limit() + 1;
        let fast = together.map_or_else(
            || counter.flash_area(runs_over(self.tier.transition_limit()), window_from, bands),
            |v| v.1,
        );
        let too_fast = newest.over(fast, rule.area).map(|bounds| {
            let found = found(Limit::RelaxedFlashes, self.tier.transition_limit() + 1);
            newest.failure(found, fast.pixels, bounds, LenientOutcome::REMAINS)
        });
        let too_strong = newest.over(flashing.strong, rule.area).map(|bounds| {
            let found = found(Limit::RelaxedStrength, entry_transitions);
            newest.failure(
                found,
                flashing.strong.pixels,
                bounds,
                LenientOutcome::REMAINS,
            )
        });
        let (since, until) = (tier_use.since, tier_use.until);
        let too_long = clock
            .is_longer_apart(since.timestamp, until.timestamp, self.tier.longest)
            .then(|| {
                // A time range reports the times of its own frames only.
                let limit = Limit::RelaxedDuration {
                    since: gate.clip(since),
                    until: gate.clip(until),
                };
                newest.failure(
                    found(limit, entry_transitions),
                    area.pixels,
                    bounds,
                    LenientOutcome::REMAINS,
                )
            });
        let denied = red_overlap.under(Readings::NONE).any().then(|| {
            newest.failure(
                found(Limit::Flashes, entry_transitions),
                area.pixels,
                bounds,
                LenientOutcome::REMAINS,
            )
        });
        tier_use.broke_a_limit |=
            too_fast.is_some() || too_strong.is_some() || too_long.is_some() || denied.is_some();
        let breaks = self.track_lenient(
            &LenientInputs {
                rule,
                counter,
                area,
                fast,
                strong: flashing.strong,
                run_started: flashing.run_started,
                run_started_without_pauses: flashing.run_started_without_pauses,
                clock,
                newest,
            },
            entry_runs,
            bands,
        );
        let too_fast = self.with_lenient(too_fast, &breaks, |breaks| breaks.flashes);
        let too_strong = self.with_lenient(too_strong, &breaks, |breaks| breaks.strength);
        let too_long = self.with_lenient(too_long, &breaks, |breaks| breaks.duration);
        let denied = self.with_lenient_denied(denied, &breaks, red_overlap);
        if let Some(marking) = marking
            && marking.wants(newest.at)
        {
            self.strengths.ensure_dense_synced();
            let strong = &self.strengths.strong;
            let fast_runs = runs_over(self.tier.transition_limit());
            let entry = counter.has_runs(entry_runs, window_from, RunReadings::default());
            let rapid = counter.has_runs(fast_runs, window_from, RunReadings::default());
            if let Some(failure) = &too_fast {
                marking.mark(failure, fast.pixels, Some(rapid));
            }
            if let Some(failure) = &too_strong {
                let is_strong =
                    |pixel: usize| entry(pixel) && strong[pixel].strong_frame() >= window_from;
                marking.mark(failure, flashing.strong.pixels, Some(is_strong));
            }
            for failure in [&too_long, &denied].into_iter().flatten() {
                marking.mark(failure, area.pixels, Some(&entry));
            }
        }
        self.flashes.track(gate.pass(too_fast));
        self.strength.track(gate.pass(too_strong));
        self.duration.track(gate.pass(too_long));
        self.denied_by_red.track(gate.pass(denied));
    }

    /// The spans of the tier's failures so far, in the order [`Self::into_spans`] gives them.
    pub(super) fn spans_so_far(&self) -> [&Spans; 4] {
        [
            &self.denied_by_red,
            &self.flashes,
            &self.strength,
            &self.duration,
        ]
    }

    /// The spans of the tier's failures, in the order of its limits, its
    /// warnings and the frames of its uses that broke a limit, once every
    /// frame is tracked.
    ///
    /// When no use of the tier was dated from a full ring, the verdict does
    /// not rely on `relaxed-duration-from-the-start-of-the-second`, so the
    /// failures are read together without its lenient reading, even where
    /// it would change a use under the lenient reading of the direction.
    /// Without it, the direction is the only reading that changes the tier,
    /// and a failure is gone together exactly when that one alone removes it.
    pub(super) fn into_spans(self) -> (Vec<Spans>, Vec<Warning>, Vec<Warning>) {
        const _: () = assert!(
            TierReadings::LENIENT.len() == 3,
            "two readings change the tier: a third needs its own place here"
        );
        let mut spans = vec![self.flashes, self.strength, self.duration];
        if !self.dated_from_a_full_ring {
            let failures = spans
                .iter_mut()
                .flat_map(|spans| spans.closed.iter_mut().chain(spans.open.as_mut()))
                .map(|span| &mut span.failure);
            for failure in failures {
                failure.lenient.removed_together = failure
                    .lenient
                    .rests_on
                    .contains(LenientReading::DirectionNeverExpires);
            }
        }
        // Flash-limit failures precede tier limits on a tie. Their lenient
        // outcome also depends on red, so keep it out of the duration adjustment.
        spans.insert(0, self.denied_by_red);
        (spans, self.warnings, self.broken_uses)
    }

    /// Takes the newest frame, whose flash area is over the area limit, into
    /// the uses of the tier under each combination of
    /// [`TierReadings::LENIENT`], and says which limits it breaks under each.
    fn track_lenient(
        &mut self,
        inputs: &LenientInputs<'_>,
        entry_runs: usize,
        bands: &Bands,
    ) -> [Option<TierBreaks>; TierReadings::LENIENT.len()] {
        let &LenientInputs {
            rule,
            counter,
            area,
            fast,
            strong,
            run_started,
            run_started_without_pauses,
            clock,
            newest,
        } = inputs;
        let mut breaks = [None; TierReadings::LENIENT.len()];
        for (index, readings) in TierReadings::LENIENT.into_iter().enumerate() {
            let pixels = readings.pixels();
            let is_over = |area: FlashArea| {
                rule.area
                    .is_exceeded(area.pixels_under(pixels), newest.frame_pixels)
            };
            if !is_over(area) {
                self.lenient[index] = None;
                continue;
            }
            let tier_use = match &mut self.lenient[index] {
                Some(tier_use) => tier_use,
                open @ None => {
                    let since = counter
                        .flashing_since_parallel(
                            entry_runs,
                            newest.window_from,
                            pixels,
                            readings.from_the_oldest_run,
                            bands,
                        )
                        .expect("the flash area has a pixel");
                    open.insert(LenientTierUse {
                        since: clock.timestamp_of(since.frame),
                        until: newest.at.timestamp,
                    })
                }
            };
            let started = if readings.direction_never_expires {
                run_started_without_pauses
            } else {
                run_started
            };
            if started {
                tier_use.until = newest.at.timestamp;
            }
            breaks[index] = Some(TierBreaks {
                flashes: is_over(fast),
                strength: is_over(strong),
                duration: clock.is_longer_apart(tier_use.since, tier_use.until, self.tier.longest),
            });
        }
        breaks
    }

    /// `failure` with what the lenient readings the rule set evaluates do to
    /// it. `limit` picks, from what [`TierState::track_lenient`] found under
    /// each combination of [`TierReadings::LENIENT`], whether the frame
    /// breaks the limit of the failure.
    #[expect(
        clippy::large_types_passed_by_value,
        reason = "it hands the same failure back"
    )]
    fn with_lenient(
        &self,
        failure: Option<Failure>,
        breaks: &[Option<TierBreaks>; TierReadings::LENIENT.len()],
        limit: fn(TierBreaks) -> bool,
    ) -> Option<Failure> {
        let still_breaks = |readings: Readings| {
            let combination = TierReadings::of(readings);
            if combination == TierReadings::of(Readings::NONE) {
                return true;
            }
            let index = TierReadings::LENIENT
                .iter()
                .position(|&lenient| lenient == combination)
                .expect("every combination of the tier's readings");
            breaks[index].is_some_and(limit)
        };
        failure.map(|failure| Failure {
            lenient: LenientOutcome::of_frame(&self.evaluated, still_breaks),
            ..failure
        })
    }

    #[expect(
        clippy::large_types_passed_by_value,
        reason = "it hands the same failure back"
    )]
    fn with_lenient_denied(
        &self,
        failure: Option<Failure>,
        breaks: &[Option<TierBreaks>; TierReadings::LENIENT.len()],
        overlap: TierOverlap,
    ) -> Option<Failure> {
        let still_breaks = |readings: Readings| {
            let overlap = overlap.under(readings);
            if !overlap.any() {
                return false;
            }
            let combination = TierReadings::of(readings);
            if combination == TierReadings::of(Readings::NONE) {
                return true;
            }
            let index = TierReadings::LENIENT
                .iter()
                .position(|&lenient| lenient == combination)
                .expect("every combination of the tier's readings");
            breaks[index].is_some()
                && (!combination.direction_never_expires || overlap == RedOverlap::InBoth)
        };
        failure.map(|failure| Failure {
            lenient: LenientOutcome::of_frame(&self.evaluated, still_breaks),
            ..failure
        })
    }
}

/// The uses of a relaxed tier by flashes that move, of one rule set, see
/// `docs/adr/0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md`.
#[derive(Debug)]
pub(super) struct MovingTierUses {
    tier: RelaxedTier,
    /// The index of the red dates that refuse the tier.
    red_history: usize,
    open: Option<TierUse>,
    /// Whether the tier decided about any flash that moves.
    pub(super) decided: bool,
    warnings: Vec<Warning>,
    broken_uses: Vec<Warning>,
}

impl MovingTierUses {
    pub(super) const fn new(tier: RelaxedTier, red_history: usize) -> Self {
        Self {
            tier,
            red_history,
            open: None,
            decided: false,
            warnings: Vec::new(),
            broken_uses: Vec::new(),
        }
    }

    /// Takes the newest frame, at which `flashes` found `area` over the flash
    /// limit of a rule set that allows `transition_limit` changes. Returns the
    /// area that breaks a limit of the tier, and how many changes break it.
    #[expect(
        clippy::too_many_arguments,
        reason = "one step with its inputs; a struct for them would be built for this call alone"
    )]
    pub(super) fn judge(
        &mut self,
        area: Option<MovingArea>,
        transition_limit: u32,
        flashes: &MovingFlashes,
        tier_red: &[RedHistory],
        clock: &Clock,
        newest: Judged,
        gate: Gate,
    ) -> Option<(MovingArea, u32)> {
        let Some((area, rows)) = area.zip(flashes.tier_rows()) else {
            self.close();
            return None;
        };
        self.decided = true;
        let tier_use = self.open.get_or_insert_with(|| TierUse {
            warning: None,
            since: FrameTime {
                frame: gate.position(rows.since),
                timestamp: clock.timestamp_of(rows.since),
            },
            until: newest.at,
            broke_a_limit: false,
        });
        if gate.reports(newest.at) {
            tier_use.warn(self.tier.clause, newest, area.pixels, area.bounds);
        }
        if rows.started {
            tier_use.until = newest.at;
        }
        let too_long = clock.is_longer_apart(
            tier_use.since.timestamp,
            tier_use.until.timestamp,
            self.tier.longest,
        );
        let red = || {
            let dates = &tier_red[self.red_history].cells;
            let is_red = |cell: usize| dates.get(cell).is_some_and(|&at| at >= newest.window_from);
            !dates.is_empty() && flashes.any_cell(rows, is_red)
        };
        // Without the tier, the flash limit of the rule holds.
        let refused = if too_long || red() {
            Some(area)
        } else {
            rows.strong
        };
        let broken = refused
            .map(|area| (area, transition_limit + 1))
            .or_else(|| {
                rows.fast
                    .map(|area| (area, self.tier.transition_limit() + 1))
            });
        tier_use.broke_a_limit |= broken.is_some();
        broken
    }

    /// Ends the use that the frame before was in.
    fn close(&mut self) {
        let Some(tier_use) = self.open.take() else {
            return;
        };
        if tier_use.broke_a_limit {
            self.broken_uses.extend(tier_use.warning);
        } else {
            self.warnings.extend(tier_use.warning);
        }
    }

    /// The warnings of the uses within every limit, and the frames of those
    /// that broke one, once every frame is taken.
    pub(super) fn finish(mut self) -> [Vec<Warning>; 2] {
        self.close();
        [self.warnings, self.broken_uses]
    }
}

impl TierUse {
    /// Takes the newest frame, which is reported, into the warning of the
    /// use, which it starts when it has none.
    fn warn(&mut self, clause: &'static str, newest: Judged, area_pixels: u64, bounds: Bounds) {
        let warning = self.warning.get_or_insert(Warning {
            kind: WarningKind::RelaxedTier,
            clause,
            start: newest.at,
            end: newest.at,
            area_pixels,
            region_pixels: newest.frame_pixels,
            bounds,
        });
        warning.end = newest.at;
        warning.area_pixels = warning.area_pixels.max(area_pixels);
        warning.bounds = warning.bounds.union(bounds);
    }
}

/// What the uses of a relaxed tier under lenient readings take from one
/// frame.
#[derive(Clone, Copy)]
struct LenientInputs<'a> {
    rule: &'a FlashRule,
    counter: &'a Counter,
    /// The pixels over the flash limit, which may use the tier.
    area: FlashArea,
    /// The pixels over the tier's flash limit.
    fast: FlashArea,
    /// The pixels over the flash limit with a strong run.
    strong: FlashArea,
    /// Whether a pixel over the flash limit started a run at this frame.
    run_started: bool,
    /// The same under the lenient reading of the direction, with the runs
    /// that count under it.
    run_started_without_pauses: bool,
    clock: &'a Clock,
    newest: Judged,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overlap_asks_only_for_recent_pixels_with_enough_runs() {
        // Every fifth pixel has a recent red date.
        let len = 7 * 64 + 32;
        let mut red = RedBand::default();
        for pixel in 0..len {
            red.record(pixel, if pixel % 5 == 0 { 20 } else { 9 }, len);
        }
        // `with_runs` holds the pixels with enough runs, and whether each started after a pause.
        let check = |with_runs: &[(usize, bool)], pixels: core::ops::Range<usize>| {
            let run_at = |offset: usize| {
                let place = pixels.start + offset;
                with_runs
                    .iter()
                    .find(|(pixel, _)| *pixel == place)
                    .map(|(_, paused)| *paused)
            };
            let all = red.overlap(10, pixels.clone(), |_| !0, run_at);
            let mut looked_at = Vec::new();
            let some = red.overlap(
                10,
                pixels.clone(),
                |block| {
                    let has_run = |offset: &usize| run_at(block * 64 + offset).is_some();
                    (0..64)
                        .filter(has_run)
                        .fold(0, |bits, offset| bits | 1 << offset)
                },
                |offset| {
                    looked_at.push(offset);
                    run_at(offset)
                },
            );
            assert_eq!(some, all, "{with_runs:?} in {pixels:?}");
            (some, looked_at)
        };
        assert_eq!(check(&[], 0..len), (RedOverlap::None, vec![]));
        assert_eq!(
            check(&[(200, true)], 0..len),
            (RedOverlap::AfterPause, vec![200])
        );
        assert_eq!(check(&[(201, false)], 0..len), (RedOverlap::None, vec![]));
        assert_eq!(
            check(&[(200, true), (450, false)], 0..len),
            (RedOverlap::InBoth, vec![200, 450])
        );
        assert_eq!(
            check(&[(200, true), (450, false)], 128..256),
            (RedOverlap::AfterPause, vec![200 - 128])
        );
        assert_eq!(
            check(&[(475, false)], 384..len),
            (RedOverlap::InBoth, vec![475 - 384])
        );
    }

    #[test]
    fn an_overlap_asks_for_no_block_without_a_recent_date() {
        let len = 5 * 64;
        let mut red = RedBand::default();
        for (pixel, date) in [(3, 9), (70, 9), (130, 12), (131, 10), (319, 10)] {
            red.record(pixel, date, len);
        }
        // An older date of a later transition changes nothing.
        red.record(130, 4, len);
        let asked = |from: FrameNumber| {
            let mut blocks = Vec::new();
            let mut offsets = Vec::new();
            let found = red.overlap(
                from,
                64..len,
                |block| {
                    blocks.push(block);
                    !0
                },
                |offset| {
                    offsets.push(offset);
                    Some(true)
                },
            );
            (found, blocks, offsets)
        };
        assert_eq!(
            asked(10),
            (RedOverlap::AfterPause, vec![1, 3], vec![66, 67, 255])
        );
        assert_eq!(asked(11), (RedOverlap::AfterPause, vec![1], vec![66]));
        assert_eq!(asked(13), (RedOverlap::None, vec![], vec![]));
    }
}
