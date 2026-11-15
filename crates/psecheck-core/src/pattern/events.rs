//! Events: the failures and warnings of one rule set from the patterns of each frame.
//!
//! `docs/architecture/pattern-model.md`, sections "Pattern area and verdict" and "Failures and
//! warnings", is the design. A failure or a warning is an unbroken span of frames, like a flash
//! failure.

use super::area::{PixelStats, class_index};
use super::band::{Band, CHAIN_PERIOD_UNITS};
use super::detector::Measured;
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

/// The pattern rule of one rule set, with what was found so far.
#[derive(Debug)]
pub(crate) struct PatternRuleState {
    rule: PatternRule,
    /// The detector it reads.
    pub(crate) detector: usize,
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
    pub(crate) fn new(rule: PatternRule, detector: usize, evaluated: Vec<LenientReading>) -> Self {
        Self {
            rule,
            detector,
            evaluated,
            stationary: Spans::default(),
            changing: Spans::default(),
            add_up: Spans::default(),
            flowing: Spans::default(),
            uncounted: Spans::default(),
            short: Spans::default(),
        }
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
    fn lenient(&self, over_under: [bool; PatternReadings::COUNT]) -> LenientOutcome {
        let over_most = self.over_most().map(|(reading, _)| reading);
        LenientOutcome::of_frame(&self.evaluated, |readings| {
            PatternReadings::breaks(readings, over_under, over_most)
        })
    }

    /// Takes the patterns of the next frame. `reported` tells whether the result reports it.
    pub(crate) fn track(&mut self, measured: &Measured<'_>, frame_pixels: u64, reported: bool) {
        let index = |least| {
            measured
                .pairs
                .iter()
                .position(|&asked| asked == least)
                .expect("the detector counts the rule's pairs")
        };
        let (stationary_at, changing_at) = (
            index(self.rule.stationary_pairs),
            index(self.rule.changing_pairs),
        );
        // Changing tiles count toward the stationary limit too, and flowing ones only where the
        // text does not exempt them.
        let stationary_classes: &[Class] = if self.rule.flowing_exempt {
            &[Class::Stationary, Class::Changing]
        } else {
            &[Class::Stationary, Class::Changing, Class::Flowing]
        };
        let changing_classes: &[Class] = &[Class::Changing];
        let over_most = self.over_most();
        let mut over = [None::<Sighting>, None];
        // Per kind, whether a pattern is over under each combination of the
        // lenient readings of the area, see [`PatternReadings`].
        let mut over_under = [[false; PatternReadings::COUNT]; 2];
        let mut totals = [0_u64, 0];
        let mut flowing: Option<Sighting> = None;
        let mut on_screen = 0;
        for pattern in &measured.patterns.patterns {
            on_screen += pattern.counts[changing_at]
                .iter()
                .map(|stats| stats.pixels)
                .sum::<u64>();
            let kinds = [
                (
                    sum_of(&pattern.counts[stationary_at], stationary_classes),
                    self.rule.stationary_area,
                ),
                (
                    sum_of(&pattern.counts[changing_at], changing_classes),
                    self.rule.changing_area,
                ),
            ];
            let apart = [
                sum_of(&pattern.counts[stationary_at], &[Class::Stationary]).pixels,
                kinds[1].0.pixels,
            ];
            for (kind, (stats, limit)) in kinds.into_iter().enumerate() {
                totals[kind] += stats.pixels;
                if limit.is_exceeded(stats.pixels, frame_pixels) {
                    over[kind] = Some(combine(over[kind], stats, pattern.bounds, limit));
                    let most = over_most.map(|(_, area)| area);
                    let pixels = (stats.pixels, apart[kind]);
                    let this = PatternReadings::over_under(pixels, limit, most, frame_pixels);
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
                sighting.lenient = self.lenient(over_under);
            }
        }
        self.stationary.track(number, over[0], reported);
        self.changing.track(number, over[1], reported);
        let add_up = over
            .iter()
            .all(Option::is_none)
            .then(|| {
                [self.rule.stationary_area, self.rule.changing_area]
                    .into_iter()
                    .zip(totals)
                    .find(|&(limit, total)| limit.is_exceeded(total, frame_pixels))
                    .map(|(limit, total)| plain(total, (0, 0), limit))
            })
            .flatten();
        self.add_up.track(number, add_up, reported);
        self.flowing.track(number, flowing, reported);
        let dropped = measured.dropped;
        let limit = self.rule.changing_area;
        self.uncounted.track(
            number,
            limit.is_exceeded(dropped.either, frame_pixels).then(|| {
                let split = (dropped.incoherent, dropped.two_directional);
                plain(dropped.either, split, limit)
            }),
            reported,
        );
        let not_on_screen = measured.patterns.not_on_screen;
        let short = (!self.rule.text_states_time && limit.is_exceeded(not_on_screen, frame_pixels))
            .then(|| plain(not_on_screen, (0, 0), limit));
        // Pixels that are on screen once the span ends stayed: the pattern did not leave early,
        // see `docs/adr/0116-a-short-pattern-is-one-that-left-before-its-time-on-screen.md`.
        if short.is_none() && limit.is_exceeded(on_screen, frame_pixels) {
            self.short.forget_open();
        }
        self.short.track(number, short, reported);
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

/// A combination of the lenient readings that change which patterns are
/// over an area limit.
#[derive(Clone, Copy, Debug)]
struct PatternReadings {
    /// The changing tiles do not count toward the stationary limit.
    changing_tiles_apart: bool,
    /// A pattern counts only over most of the frame.
    over_most_of_the_frame: bool,
}

impl PatternReadings {
    /// How many combinations there are.
    const COUNT: usize = 4;

    /// Every combination, in the order of [`Self::index`].
    const ALL: [Self; Self::COUNT] = [
        Self {
            changing_tiles_apart: false,
            over_most_of_the_frame: false,
        },
        Self {
            changing_tiles_apart: true,
            over_most_of_the_frame: false,
        },
        Self {
            changing_tiles_apart: false,
            over_most_of_the_frame: true,
        },
        Self {
            changing_tiles_apart: true,
            over_most_of_the_frame: true,
        },
    ];

    fn index(self) -> usize {
        usize::from(self.changing_tiles_apart) | usize::from(self.over_most_of_the_frame) << 1
    }

    /// Whether a pattern is over `limit` under each combination, in the order of
    /// [`Self::index`]. `pixels` holds its pixels with its changing tiles and without them, and
    /// `over_most` the area of most of the frame where the rule set evaluates that reading.
    fn over_under(
        pixels: (u64, u64),
        limit: AreaLimit,
        over_most: Option<AreaLimit>,
        frame_pixels: u64,
    ) -> [bool; PatternReadings::COUNT] {
        Self::ALL.map(|readings| {
            let pixels = if readings.changing_tiles_apart {
                pixels.1
            } else {
                pixels.0
            };
            let most = over_most
                .filter(|_| readings.over_most_of_the_frame)
                .is_none_or(|area| area.is_exceeded(pixels, frame_pixels));
            most && limit.is_exceeded(pixels, frame_pixels)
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
        pairs: u32::from(shown.largest.stats.pairs),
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
    reason = "the frequency is reported and decides nothing; it is positive and far below 2^32"
)]
fn period(sixteenths: u16, band: &Band) -> StripePeriod {
    let pixels = f64::from(sixteenths) / f64::from(CHAIN_PERIOD_UNITS);
    let millicycles = if sixteenths == 0 {
        0
    } else {
        libm::floor(1_000.0 * band.pixels_per_degree / pixels + 0.5) as u32
    };
    StripePeriod {
        sixteenths_of_a_pixel: u32::from(sixteenths),
        millicycles_per_degree: millicycles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_set::NHK_JBA_2020;

    #[test]
    fn a_pattern_over_half_of_the_frame_only_with_its_changing_tiles_needs_both_readings() {
        // Under NHK/JBA: 45% of the frame in stationary tiles and 10% in changing ones, as one
        // pattern. With the changing tiles it is over half of the frame, without them it is still
        // over ITU-R's 40%. Only both readings together take it under its limit.
        let over_most = NHK_JBA_2020
            .evaluated()
            .map(|(_, reading)| reading)
            .find(|reading| matches!(reading, LenientReading::PatternOverMostOfTheFrame { .. }));
        let apart = Readings::NONE.with(LenientReading::ChangingTilesApart);
        let most = Readings::NONE.with(over_most.expect("NHK/JBA evaluates most of the frame"));
        let over_under = [true, true, true, false];
        let breaks = |readings| PatternReadings::breaks(readings, over_under, over_most);
        assert!(breaks(Readings::NONE));
        assert!(breaks(apart));
        assert!(breaks(most));
        assert!(!breaks(apart.union(most)));
        // Leaving the rule out removes it alone.
        assert!(!breaks(
            Readings::NONE.with(LenientReading::PatternRuleLeftOut)
        ));
    }
}
