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
use crate::analysis::FrameTime;
use crate::flash::counting::Bounds;
use crate::rule_set::{AreaLimit, PatternRule};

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
}

impl PatternRuleState {
    pub(crate) fn new(rule: PatternRule, detector: usize) -> Self {
        Self {
            rule,
            detector,
            stationary: Spans::default(),
            changing: Spans::default(),
            add_up: Spans::default(),
            flowing: Spans::default(),
            uncounted: Spans::default(),
            short: Spans::default(),
        }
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
        let sum = |counts: &[PixelStats; 3], classes: &[Class]| {
            classes
                .iter()
                .fold(PixelStats::default(), |mut sum, &class| {
                    sum.add(&counts[class_index(class)]);
                    sum
                })
        };
        let mut over = [None::<Sighting>, None];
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
                    sum(&pattern.counts[stationary_at], stationary_classes),
                    self.rule.stationary_area,
                ),
                (
                    sum(&pattern.counts[changing_at], changing_classes),
                    self.rule.changing_area,
                ),
            ];
            for (kind, (stats, limit)) in kinds.into_iter().enumerate() {
                totals[kind] += stats.pixels;
                if limit.is_exceeded(stats.pixels, frame_pixels) {
                    over[kind] = Some(combine(over[kind], stats, pattern.bounds, limit));
                }
            }
            let flow = pattern.counts[changing_at][class_index(Class::Flowing)];
            let limit = self.rule.changing_area;
            if self.rule.flowing_exempt && limit.is_exceeded(flow.pixels, frame_pixels) {
                flowing = Some(combine(flowing, flow, pattern.bounds, limit));
            }
        }
        let number = measured.number;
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

/// A sighting with no pattern behind it.
fn plain(pixels: u64, split: (u64, u64), limit: AreaLimit) -> Sighting {
    Sighting {
        pixels,
        bounds: None,
        stats: PixelStats::default(),
        split,
        limit,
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
