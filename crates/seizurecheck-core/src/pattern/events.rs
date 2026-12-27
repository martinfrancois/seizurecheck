//! Events: the failures and warnings of one rule set from the patterns of each frame.
//!
//! `docs/architecture/pattern-model.md`, sections "Pattern area and verdict" and "Failures and
//! warnings", is the design. A failure or a warning is an unbroken span of frames, like a flash
//! failure.

use super::area::{Pattern, PixelStats, class_index};
use super::band::{Band, CHAIN_PERIOD_UNITS};
use super::detector::{HeldPattern, Measured};
use super::motion::Class;
use super::timeline::Timeline;
use super::{
    PatternFailure, PatternKind, PatternResult, PatternWarning, PatternWarningKind, StripePeriod,
};
use crate::analysis::{FrameTime, LenientOutcome};
use crate::flash::counting::Bounds;
use crate::rule_set::{AreaLimit, LenientReading, PatternRule, Readings};

/// What was found at one frame of a span.
#[derive(Clone, Copy, Debug)]
struct Sighting {
    pixels: u64,
    bounds: Option<Bounds>,
    stats: PixelStats,
    /// For an uncounted pattern, the incoherent and the two-directional pixels.
    split: (u64, u64),
    /// The limit the pixels are over.
    limit: AreaLimit,
    /// What the lenient readings do to a failure at this frame.
    lenient: LenientOutcome,
}

/// An unbroken span of frames, numbered from 1. All its frames decide whether it raises a
/// warning, and the frames a result reports give what the result says about it.
#[derive(Clone, Copy, Debug)]
struct Span {
    start: u32,
    end: u32,
    /// The earliest onset at the first frame.
    onset: u32,
    /// Its frames that the result reports, when it has any.
    reported: Option<Reported>,
}

/// The frames of a span that a result reports: all of them, unless the analysis reports a time
/// range only.
#[derive(Clone, Copy, Debug)]
struct Reported {
    start: u32,
    end: u32,
    /// The frame with the most pixels, and what it held.
    largest: Sighting,
    bounds: Option<Bounds>,
    /// What the lenient readings do to a failure of these frames.
    lenient: LenientOutcome,
}

/// The spans of one kind of event.
#[derive(Debug, Default)]
struct Spans {
    open: Option<Span>,
    closed: Vec<Span>,
}

impl Spans {
    /// Adds frame `number` with what it held, or closes the open span where it held nothing.
    /// `reported` tells whether the result reports the frame.
    fn track(&mut self, number: u32, sighting: Option<Sighting>, reported: bool) {
        let Some(sighting) = sighting else {
            self.closed.extend(self.open.take());
            return;
        };
        let span = self.open.get_or_insert(Span {
            start: number,
            end: number,
            onset: sighting.stats.onset,
            reported: None,
        });
        span.end = number;
        if reported {
            span.reported = Some(span.reported.map_or_else(
                || Reported {
                    start: number,
                    end: number,
                    largest: sighting,
                    bounds: sighting.bounds,
                    lenient: sighting.lenient,
                },
                |shown| shown.with(number, sighting),
            ));
        }
    }

    /// Forgets the open span, as if it had never begun.
    fn forget_open(&mut self) {
        self.open = None;
    }

    fn finish(&mut self) -> Vec<Span> {
        self.closed.extend(self.open.take());
        core::mem::take(&mut self.closed)
    }
}

impl Reported {
    /// These frames and frame `number`, which held `sighting`.
    fn with(self, number: u32, sighting: Sighting) -> Self {
        let bounds = match (self.bounds, sighting.bounds) {
            (Some(one), Some(other)) => Some(one.union(other)),
            (one, other) => one.or(other),
        };
        let largest = if sighting.pixels > self.largest.pixels {
            sighting
        } else {
            self.largest
        };
        Self {
            end: number,
            largest,
            bounds,
            lenient: self.lenient.and(sighting.lenient),
            ..self
        }
    }
}

#[derive(Default)]
struct Totals {
    by_kind: [u64; 2],
    on_screen: u64,
    short: u64,
}

/// The pattern rule of one rule set, with what was found so far.
#[derive(Debug)]
pub(crate) struct PatternRuleState {
    rule: PatternRule,
    /// The detector it reads.
    pub(crate) detector: usize,
    /// A reported frame used a bounded stripe turn at a threshold of this rule.
    pub(crate) bounded_stripe_turn: bool,
    /// A reported frame used a full-frame observation of held textured stripes.
    pub(crate) held_stripes: bool,
    pub(crate) held_dots: bool,
    stationary: Spans,
    changing: Spans,
    add_up: Spans,
    flowing: Spans,
    uncounted: Spans,
    short: Spans,
    /// The lenient readings the rule set evaluates.
    evaluated: Vec<LenientReading>,
}

impl PatternRuleState {
    pub(crate) fn recent_starts(&self) -> impl Iterator<Item = u32> + '_ {
        [&self.stationary, &self.changing]
            .into_iter()
            .flat_map(|spans| spans.open.iter().chain(spans.closed.last()))
            .filter_map(|span| span.reported.map(|shown| shown.start))
    }

    /// Whether frame `number` is the last frame so far of a failure that is still open.
    pub(crate) fn may_end_at(&self, number: u32) -> bool {
        self.failures_end_at(number, |spans| spans.open.as_ref())
    }

    /// Whether frame `number` is the last frame of a failure that closed last.
    pub(crate) fn ended_at(&self, number: u32) -> bool {
        self.failures_end_at(number, |spans| spans.closed.last())
    }

    fn failures_end_at(&self, number: u32, span: fn(&Spans) -> Option<&Span>) -> bool {
        [&self.stationary, &self.changing]
            .into_iter()
            .filter_map(span)
            .any(|span| span.reported.is_some_and(|shown| shown.end == number))
    }

    pub(crate) fn new(rule: PatternRule, detector: usize, evaluated: Vec<LenientReading>) -> Self {
        Self {
            rule,
            detector,
            bounded_stripe_turn: false,
            evaluated,
            held_stripes: false,
            held_dots: false,
            stationary: Spans::default(),
            changing: Spans::default(),
            add_up: Spans::default(),
            flowing: Spans::default(),
            uncounted: Spans::default(),
            short: Spans::default(),
        }
    }

    /// The same rule before its first frame.
    pub(crate) fn afresh(&self) -> Self {
        Self::new(self.rule, self.detector, self.evaluated.clone())
    }

    /// The reading of most of the frame that the rule set evaluates, with the area a pattern must
    /// be over under it.
    fn over_most(&self) -> Option<(LenientReading, AreaLimit)> {
        self.evaluated
            .iter()
            .copied()
            .find_map(|reading| match reading {
                LenientReading::PatternOverMostOfTheFrame { area } => Some((reading, area)),
                _ => None,
            })
    }

    /// What the lenient readings the rule set evaluates do to a frame whose patterns of one kind
    /// are over the limit under the combinations of [`PatternReadings`] as `over_under` says.
    fn lenient(
        &self,
        over_under: [bool; PatternReadings::COUNT],
        omit: Option<LenientReading>,
    ) -> LenientOutcome {
        let over_most = self.over_most().map(|(reading, _)| reading);
        LenientOutcome::of_frame(&self.evaluated, |readings| {
            omit.is_none_or(|reading| !readings.contains(reading))
                && PatternReadings::breaks(readings, over_under, over_most)
        })
    }

    /// Keep the larger stationary observation and evaluate
    /// whether either one breaks the stationary limit under each lenient reading.
    fn observe_hold(
        &mut self,
        measured: &Measured<'_>,
        reported: bool,
        stationary: &mut Option<Sighting>,
        totals: &mut Totals,
        frame_pixels: u64,
    ) {
        if let Some(dots) = measured
            .dots
            .get(measured.pair_index(self.rule.stationary_pairs))
        {
            totals.by_kind[0] += dots.mature_added;
            for &held in &dots.components {
                self.stationary_hold(
                    held,
                    frame_pixels,
                    reported,
                    LenientReading::WholeFrameDotProjection,
                    stationary,
                );
            }
            let changing = &measured.dots[measured.pair_index(self.rule.changing_pairs)];
            totals.on_screen += changing.mature_added;
            totals.short = totals.short - changing.short_removed + changing.short_added;
        }
        let Some(held) = measured.held else { return };
        let stats = held.stats;
        if stats.pairs >= u32::from(self.rule.changing_pairs) {
            if held.mature {
                totals.on_screen = stats.pixels;
                totals.short = 0;
            } else {
                // Pixels already mature at the detector's least pair count retain their
                // exposure, even when this rule's changing threshold asks for more pairs.
                let native = measured
                    .patterns
                    .patterns
                    .iter()
                    .flat_map(|pattern| &pattern.counts[0])
                    .map(|class| class.pixels)
                    .sum::<u64>();
                totals.short = stats.pixels - native;
            }
        }
        self.stationary_hold(
            held,
            stats.pixels,
            reported,
            LenientReading::ScanChainsAlone,
            stationary,
        );
    }

    fn stationary_hold(
        &mut self,
        held: HeldPattern,
        frame_pixels: u64,
        reported: bool,
        omit: LenientReading,
        stationary: &mut Option<Sighting>,
    ) {
        let stats = held.stats;
        let limit = self.rule.stationary_area;
        if !held.mature
            || stats.pairs < u32::from(self.rule.stationary_pairs)
            || !limit.is_exceeded(stats.pixels, frame_pixels)
        {
            return;
        }
        if omit == LenientReading::ScanChainsAlone {
            self.held_stripes |= reported;
        } else {
            self.held_dots |= reported;
        }
        let pixels = (stats.pixels, stats.pixels);
        let most = self.over_most().map(|(_, limit)| limit);
        let under = PatternReadings::over_under([pixels; 2], limit, most, frame_pixels);
        let lenient = self.lenient(under, Some(omit));
        let lenient = stationary.map_or(lenient, |native| native.lenient.and(lenient));
        let mut combined = combine(*stationary, stats, held.bounds, limit);
        if combined.pixels == stats.pixels && combined.stats.pairs < stats.pairs {
            combined.stats = PixelStats {
                onset: combined.stats.onset,
                ..stats
            };
        }
        combined.lenient = lenient;
        *stationary = Some(combined);
    }

    /// Takes the patterns of the next frame. `reported` tells whether the result reports it.
    pub(crate) fn track(&mut self, measured: &Measured<'_>, frame_pixels: u64, reported: bool) {
        let stationary_at = measured.pair_index(self.rule.stationary_pairs);
        let changing_at = measured.pair_index(self.rule.changing_pairs);
        // Changing tiles count toward the stationary limit too, and flowing ones only where the
        // text does not exempt them.
        let stationary_classes: &[Class] = if self.rule.flowing_exempt {
            &[Class::Stationary, Class::Changing]
        } else {
            &[Class::Stationary, Class::Changing, Class::Flowing]
        };
        let over_most = self.over_most();
        let mut over = [None::<Sighting>, None];
        // Per kind, whether a pattern is over under each combination of the
        // lenient readings of the area, see [`PatternReadings`].
        let mut over_under = [[false; PatternReadings::COUNT]; 2];
        let mut totals = Totals {
            short: measured.patterns.not_on_screen,
            ..Totals::default()
        };
        let mut flowing: Option<Sighting> = None;
        for pattern in &measured.patterns.patterns {
            totals.on_screen += pattern.counts[changing_at]
                .iter()
                .map(|stats| stats.pixels)
                .sum::<u64>();
            let limits = [self.rule.stationary_area, self.rule.changing_area];
            let areas = pattern_areas(pattern, stationary_at, changing_at, stationary_classes);
            if reported {
                self.bounded_stripe_turn |= [stationary_at, changing_at].into_iter().any(|at| {
                    pattern.tile_only[at][class_index(Class::Changing)]
                        != pattern.counts[at][class_index(Class::Changing)].pixels
                });
            }
            for (kind, (area, limit)) in areas.into_iter().zip(limits).enumerate() {
                let stats = area.applied;
                totals.by_kind[kind] += stats.pixels;
                if limit.is_exceeded(stats.pixels, frame_pixels) {
                    over[kind] = Some(combine(over[kind], stats, pattern.bounds, limit));
                    let most = over_most.map(|(_, area)| area);
                    let pixels = (stats.pixels, area.apart);
                    let this = PatternReadings::over_under(
                        [pixels, area.tile_only],
                        limit,
                        most,
                        frame_pixels,
                    );
                    for (any, this) in over_under[kind].iter_mut().zip(this) {
                        *any |= this;
                    }
                }
            }
            let flow = pattern.counts[changing_at][class_index(Class::Flowing)];
            let limit = self.rule.changing_area;
            if self.rule.flowing_exempt && limit.is_exceeded(flow.pixels, frame_pixels) {
                flowing = Some(combine(flowing, flow, pattern.bounds, limit));
            }
        }
        let number = measured.number;
        for (sighting, over_under) in over.iter_mut().zip(over_under) {
            if let Some(sighting) = sighting {
                sighting.lenient = self.lenient(over_under, None);
            }
        }
        self.observe_hold(measured, reported, &mut over[0], &mut totals, frame_pixels);
        self.stationary.track(number, over[0], reported);
        self.changing.track(number, over[1], reported);
        let add_up = over
            .iter()
            .all(Option::is_none)
            .then(|| {
                [self.rule.stationary_area, self.rule.changing_area]
                    .into_iter()
                    .zip(totals.by_kind)
                    .find(|&(limit, total)| limit.is_exceeded(total, frame_pixels))
                    .map(|(limit, total)| plain(total, (0, 0), limit))
            })
            .flatten();
        self.add_up.track(number, add_up, reported);
        self.flowing.track(number, flowing, reported);
        self.track_dropped(number, measured.dropped, frame_pixels, reported);
        self.track_short(
            number,
            totals.short,
            totals.on_screen,
            frame_pixels,
            reported,
        );
    }

    /// Takes a frame whose bounds prove every pattern below the rule's limits, as
    /// [`Self::track`] would: nothing over a limit, `dropped` removed by the tile tests and
    /// `young` pixels not on screen yet.
    pub(crate) fn track_below_limits(
        &mut self,
        number: u32,
        dropped: super::frame_map::Dropped,
        young: u64,
        mature: u64,
        frame_pixels: u64,
        reported: bool,
    ) {
        for spans in [
            &mut self.stationary,
            &mut self.changing,
            &mut self.add_up,
            &mut self.flowing,
        ] {
            spans.track(number, None, reported);
        }
        self.track_dropped(number, dropped, frame_pixels, reported);
        self.track_short(number, young, mature, frame_pixels, reported);
    }

    /// Tracks pixels that left before reaching the rule's time on screen.
    pub(crate) fn track_short(
        &mut self,
        number: u32,
        young: u64,
        on_screen: u64,
        frame_pixels: u64,
        reported: bool,
    ) {
        let limit = self.rule.changing_area;
        let short = (!self.rule.text_states_time && limit.is_exceeded(young, frame_pixels))
            .then(|| plain(young, (0, 0), limit));
        // Pixels that are on screen once the span ends stayed: the pattern did not leave early,
        // see `docs/adr/0116-a-short-pattern-is-one-that-left-before-its-time-on-screen.md`.
        if short.is_none() && limit.is_exceeded(on_screen, frame_pixels) {
            self.short.forget_open();
        }
        self.short.track(number, short, reported);
    }

    /// Tracks the area removed by the tile tests even when all kept areas are below the limits.
    pub(crate) fn track_dropped(
        &mut self,
        number: u32,
        dropped: super::frame_map::Dropped,
        frame_pixels: u64,
        reported: bool,
    ) {
        let limit = self.rule.changing_area;
        self.uncounted.track(
            number,
            limit.is_exceeded(dropped.either, frame_pixels).then(|| {
                let split = (dropped.incoherent, dropped.two_directional);
                plain(dropped.either, split, limit)
            }),
            reported,
        );
    }
    /// The failures and warnings, once the video has ended. `position` gives the position in
    /// the video of the frame the timeline numbers `number`.
    pub(crate) fn finish(
        mut self,
        timeline: &Timeline,
        band: &Band,
        frame_pixels: u64,
        position: impl Fn(u32) -> u64,
    ) -> PatternResult {
        let at = |number: u32| FrameTime {
            frame: position(number),
            timestamp: timeline.timestamp(number),
        };
        let rule = self.rule;
        let failing = [
            (
                PatternKind::Stationary,
                self.stationary.finish(),
                rule.stationary_area,
            ),
            (
                PatternKind::Changing,
                self.changing.finish(),
                rule.changing_area,
            ),
        ];
        let failure_starts: Vec<u32> = failing
            .iter()
            .flat_map(|(_, spans, _)| spans.iter().map(|span| span.start))
            .collect();
        let mut failures: Vec<PatternFailure> = failing
            .into_iter()
            .flat_map(|(kind, spans, limit)| {
                spans.into_iter().filter_map(move |span| {
                    let shown = span.reported?;
                    let times = [at(shown.start), at(shown.end), at(span.onset)];
                    Some(failure(
                        (kind, limit),
                        &rule,
                        &shown,
                        times,
                        frame_pixels,
                        band,
                    ))
                })
            })
            .collect();
        // The sort keeps stationary before changing where two begin at the same frame.
        failures.sort_by_key(|failure| failure.start.frame);
        let ends = |number: u32| {
            if number < timeline.frames() {
                timeline.ticks(number + 1)
            } else {
                timeline.end_of_newest()
            }
        };
        let lasts =
            |span: &Span| timeline.newest_before(ends(span.end), rule.time_on_screen) >= span.start;
        // A short pattern is no warning where a failure starts within the time on screen after
        // it: the pattern stayed.
        let failed_soon = |span: &Span| {
            failure_starts.iter().any(|&start| {
                start >= span.start
                    && timeline.newest_before(timeline.ticks(start), rule.time_on_screen)
                        <= span.end
            })
        };
        let kinds = [
            (
                PatternWarningKind::PatternsAddUp,
                self.add_up.finish(),
                Keep::Always,
            ),
            (
                PatternWarningKind::UncountedPattern,
                self.uncounted.finish(),
                Keep::IfItLasts,
            ),
            (
                PatternWarningKind::FlowingPattern,
                self.flowing.finish(),
                Keep::Always,
            ),
            (
                PatternWarningKind::ShortPattern,
                self.short.finish(),
                Keep::IfNoFailureFollows,
            ),
        ];
        let mut warnings: Vec<PatternWarning> = kinds
            .into_iter()
            .flat_map(|(kind, spans, keep)| spans.into_iter().map(move |span| (kind, span, keep)))
            .filter(|(_, span, keep)| match keep {
                Keep::Always => true,
                Keep::IfItLasts => lasts(span),
                Keep::IfNoFailureFollows => !failed_soon(span),
            })
            .filter_map(|(kind, span, _)| {
                let shown = span.reported?;
                Some(warning(
                    kind,
                    &shown,
                    at(shown.start),
                    at(shown.end),
                    frame_pixels,
                ))
            })
            .collect();
        warnings.sort_by_key(|warning| warning.start.frame);
        PatternResult { failures, warnings }
    }
}

/// One kind's applied measurement and its pixel counts under the alternate readings.
struct PatternArea {
    applied: PixelStats,
    apart: u64,
    /// With and without counting changing tiles toward the stationary limit.
    tile_only: (u64, u64),
}

fn pattern_areas(
    pattern: &Pattern,
    stationary_at: usize,
    changing_at: usize,
    stationary_classes: &[Class],
) -> [PatternArea; 2] {
    let changing = class_index(Class::Changing);
    let stationary = class_index(Class::Stationary);
    let tile_stationary = &pattern.tile_only[stationary_at];
    let tile_changing = pattern.tile_only[changing_at][changing];
    let changing_stats = pattern.counts[changing_at][changing];
    [
        PatternArea {
            applied: sum_of(&pattern.counts[stationary_at], stationary_classes),
            apart: pattern.counts[stationary_at][stationary].pixels,
            tile_only: (
                stationary_classes
                    .iter()
                    .map(|&c| tile_stationary[class_index(c)])
                    .sum(),
                tile_stationary[stationary],
            ),
        },
        PatternArea {
            applied: changing_stats,
            apart: changing_stats.pixels,
            tile_only: (tile_changing, tile_changing),
        },
    ]
}

/// A combination of the lenient readings that change which patterns are
/// over an area limit.
#[derive(Clone, Copy, Debug)]
struct PatternReadings {
    tile_only: bool,
    /// The changing tiles do not count toward the stationary limit.
    changing_tiles_apart: bool,
    /// A pattern counts only over most of the frame.
    over_most_of_the_frame: bool,
}

impl PatternReadings {
    const APART: usize = 1;
    const MOST: usize = 2;
    const TILE_ONLY: usize = 4;
    const COUNT: usize = 8;

    fn index(self) -> usize {
        (usize::from(self.changing_tiles_apart) * Self::APART)
            | (usize::from(self.over_most_of_the_frame) * Self::MOST)
            | (usize::from(self.tile_only) * Self::TILE_ONLY)
    }

    /// For each combination, check the area with or without changing tiles and
    /// with or without the supplemental stripe reading.
    fn over_under(
        pixels: [(u64, u64); 2],
        limit: AreaLimit,
        over_most: Option<AreaLimit>,
        frame_pixels: u64,
    ) -> [bool; Self::COUNT] {
        core::array::from_fn(|index| {
            let (together, apart) = pixels[usize::from(index & Self::TILE_ONLY != 0)];
            let area = if index & Self::APART == 0 {
                together
            } else {
                apart
            };
            let most = over_most.filter(|_| index & Self::MOST != 0);
            limit.is_exceeded(area, frame_pixels)
                && most.is_none_or(|limit| limit.is_exceeded(area, frame_pixels))
        })
    }

    /// Whether a frame whose patterns are over under the combinations as
    /// `over_under` says still fails under `readings`, where `over_most` is
    /// the reading of most of the frame the rule set evaluates. A pattern
    /// breach that is read as a warning, or a rule left out, fails at no
    /// frame.
    fn breaks(
        readings: Readings,
        over_under: [bool; PatternReadings::COUNT],
        over_most: Option<LenientReading>,
    ) -> bool {
        if readings.contains(LenientReading::PatternBreachIsAWarning)
            || readings.contains(LenientReading::PatternRuleLeftOut)
        {
            return false;
        }
        let combination = Self {
            tile_only: readings.contains(LenientReading::TileMotionAlone),
            changing_tiles_apart: readings.contains(LenientReading::ChangingTilesApart),
            over_most_of_the_frame: over_most.is_some_and(|reading| readings.contains(reading)),
        };
        over_under[combination.index()]
    }
}

/// Which spans of a warning are raised.
#[derive(Clone, Copy, Debug)]
enum Keep {
    Always,
    /// Only a span that lasts the time on screen.
    IfItLasts,
    /// Only a span after which no failure starts within the time on screen.
    IfNoFailureFollows,
}

/// The failure of `kind` against `limit` of `rule` that the frames `shown` of a span raise, at
/// the frames `start` to `end`, with the onset `onset`.
fn failure(
    (kind, limit): (PatternKind, AreaLimit),
    rule: &PatternRule,
    shown: &Reported,
    [start, end, onset]: [FrameTime; 3],
    frame_pixels: u64,
    band: &Band,
) -> PatternFailure {
    PatternFailure {
        kind,
        clause: rule.clause,
        recommendation: rule.recommendation,
        start,
        end,
        onset,
        area_pixels: shown.largest.pixels,
        region_pixels: frame_pixels,
        limit,
        bounds: shown.bounds.expect("a failing pattern has tiles"),
        pairs: shown.largest.stats.pairs,
        shortest_period: period(shown.largest.stats.shortest, band),
        longest_period: period(shown.largest.stats.longest, band),
        even_pixels: shown.largest.stats.even,
        lenient: shown.lenient,
    }
}

/// The warning of `kind` that the frames `shown` of a span raise, from frame `start` to frame
/// `end`.
fn warning(
    kind: PatternWarningKind,
    span: &Reported,
    start: FrameTime,
    end: FrameTime,
    frame_pixels: u64,
) -> PatternWarning {
    PatternWarning {
        kind,
        start,
        end,
        area_pixels: span.largest.pixels,
        region_pixels: frame_pixels,
        limit: span.largest.limit,
        bounds: span.bounds,
        incoherent_pixels: span.largest.split.0,
        two_directional_pixels: span.largest.split.1,
    }
}

/// The statistics of the tiles of `classes` in `counts`, added up.
fn sum_of(counts: &[PixelStats; 3], classes: &[Class]) -> PixelStats {
    classes
        .iter()
        .fold(PixelStats::default(), |mut sum, &class| {
            sum.add(&counts[class_index(class)]);
            sum
        })
}

/// A sighting with no pattern behind it.
fn plain(pixels: u64, split: (u64, u64), limit: AreaLimit) -> Sighting {
    Sighting {
        pixels,
        bounds: None,
        stats: PixelStats::default(),
        split,
        limit,
        lenient: LenientOutcome::REMAINS,
    }
}

/// The sighting of the larger pattern, with the bounds of both.
fn combine(
    sighting: Option<Sighting>,
    stats: PixelStats,
    bounds: Bounds,
    limit: AreaLimit,
) -> Sighting {
    let mut found = match sighting {
        Some(sighting) if sighting.pixels >= stats.pixels => sighting,
        _ => Sighting {
            pixels: stats.pixels,
            bounds: None,
            stats,
            split: (0, 0),
            limit,
            lenient: LenientOutcome::REMAINS,
        },
    };
    found.bounds = Some(
        sighting
            .and_then(|sighting| sighting.bounds)
            .map_or(bounds, |old| old.union(bounds)),
    );
    found.stats.onset = sighting.map_or(stats.onset, |sighting| {
        sighting.stats.onset.min(stats.onset)
    });
    found
}

/// A period in 1/16 pixel with its frequency for the viewer.
#[expect(
    clippy::float_arithmetic,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the frequency is reported and decides nothing; it is positive, and the cast saturates at 2^32 - 1 for a frame shown at a tiny fraction of its size"
)]
fn period(sixteenths: u32, band: &Band) -> StripePeriod {
    let pixels = f64::from(sixteenths) / f64::from(CHAIN_PERIOD_UNITS);
    let millicycles = |pixels_per_degree: f64| {
        if sixteenths == 0 {
            0
        } else {
            libm::floor(1_000.0 * pixels_per_degree / pixels + 0.5) as u32
        }
    };
    StripePeriod {
        sixteenths_of_a_pixel: sixteenths,
        millicycles_per_degree: millicycles(band.pixels_per_degree),
        millicycles_per_degree_at_coarse_end: band.pixels_per_degree_at_coarse_end.map(millicycles),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_set::NHK_JBA_2020;

    #[test]
    fn tile_motion_and_changing_tiles_apart_combine_at_the_stationary_limit() {
        // One 55-pixel pattern exceeds the 40% stationary limit and the 50% most-of-frame reading.
        let over_most = NHK_JBA_2020
            .evaluated()
            .map(|(_, reading)| reading)
            .find(|reading| matches!(reading, LenientReading::PatternOverMostOfTheFrame { .. }));
        let apart = Readings::NONE.with(LenientReading::ChangingTilesApart);
        let most = Readings::NONE.with(over_most.expect("NHK/JBA evaluates most of the frame"));
        // The supplement reclassifies ten of the 45 stationary pixels.
        let stats = |pixels| PixelStats {
            pixels,
            ..PixelStats::default()
        };
        let pattern = Pattern {
            bounds: Bounds {
                left: 0,
                top: 0,
                right: 10,
                bottom: 10,
            },
            counts: vec![[stats(35), stats(20), stats(0)]],
            tile_only: vec![[45, 10, 0]],
        };
        let [stationary, _] = pattern_areas(&pattern, 0, 0, &[Class::Stationary, Class::Changing]);
        let limit = NHK_JBA_2020.pattern.unwrap().stationary_area;
        let Some(LenientReading::PatternOverMostOfTheFrame { area }) = over_most else {
            panic!("NHK/JBA evaluates most of the frame")
        };
        let over_under = PatternReadings::over_under(
            [
                (stationary.applied.pixels, stationary.apart),
                stationary.tile_only,
            ],
            limit,
            Some(area),
            100,
        );
        let breaks = |readings| PatternReadings::breaks(readings, over_under, over_most);
        assert!(breaks(Readings::NONE));
        let tile_only = Readings::NONE.with(LenientReading::TileMotionAlone);
        assert!(!breaks(apart)); // 35 stationary pixels under the applied motion reading.
        assert!(breaks(tile_only));
        assert!(breaks(tile_only.union(most)));
        assert!(breaks(tile_only.union(apart))); // Tile motion restores 45 stationary pixels.
        assert!(!breaks(tile_only.union(apart).union(most)));
        assert!(breaks(most));
        assert!(!breaks(apart.union(most)));
        // Leaving the rule out removes it alone.
        assert!(!breaks(
            Readings::NONE.with(LenientReading::PatternRuleLeftOut)
        ));
    }
}
