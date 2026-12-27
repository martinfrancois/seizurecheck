//! A plain analysis of the same frames, which a test holds the [`Analyzer`] against after every
//! frame.
//!
//! It follows each pixel by itself and keeps every run in a list. It uses no shortcut of the
//! analysis: no blocks, no bits, no sharing between rule sets, no kept totals and no early
//! exits. What it takes from the analysis is the settings of its stages, the conversion to R'G'B',
//! the light of a code value and the comparisons a rule set states, such as a critical difference
//! or an area limit. The turning points of the red share come from [`red::detect_share_extrema`],
//! which follows a pixel by itself too. The unbroken reading of the red share is written out here a
//! second time, as [`Stretch`], because the analysis follows only the pixels where it differs.

use std::collections::{HashMap, VecDeque};

use super::Analyzer;
use super::counting::AdmissionRule;
use super::red_cohorts::{CohortAdmission, Settings};
use super::stages::{CodeValueHistory, Detection, GradualRed, detection_for};
use crate::flash::admission::FinePatternFilter;
use crate::flash::clock::FrameNumber;
use crate::flash::detection::Direction::{self, Falling, Rising};
use crate::flash::red::{self, ExcursionSource, RedPlanes, RedShares, Restarts, ShareExtrema};
use crate::frame::Timestamp;
use crate::photometry::{Photometer, RedTest, component_changed};
use crate::rule_set::{
    AreaLimit, AreaTest, COUNTING_WINDOW, ChromaticityDistance, CriticalDifference, FlashKind,
    Interval, LuminanceTransition,
};
use crate::viewing_condition::Window;

#[path = "../../tests/agreement/scenes.rs"]
pub(super) mod scenes;
#[path = "../../tests/agreement/varied.rs"]
#[expect(
    clippy::float_arithmetic,
    reason = "a clip is chosen with floats, and only its whole code values reach the analysis"
)]
pub(super) mod varied;

type Rgb = [u16; 3];
type Transitions = Vec<Option<Direction>>;

/// One frame as the detections read it.
struct Picture {
    number: FrameNumber,
    codes: Vec<Rgb>,
    /// The luminance and the saturated-red flag of each pixel under each photometry.
    light: Vec<(Vec<u32>, Vec<bool>)>,
}

impl Picture {
    fn red_planes(&self, photometry: usize) -> RedPlanes<'_, Rgb> {
        RedPlanes {
            saturated_red: &self.light[photometry].1,
            code_values: &self.codes,
        }
    }
}

/// The two ends of the current change of one pixel's luminance.
#[derive(Clone, Copy)]
struct Swing {
    low: u32,
    high: u32,
    towards: Option<Direction>,
}

impl Swing {
    fn next(&mut self, before: u32, now: u32, critical: CriticalDifference) -> Option<Direction> {
        if before == now {
            return None;
        }
        if self.towards != Some(Falling) && now > self.high {
            self.high = now;
        }
        if self.towards != Some(Rising) && now < self.low {
            self.low = now;
        }
        let rises = critical.is_reached(self.low, now);
        let falls = critical.is_reached(now, self.high);
        let turn = match self.towards {
            None if now > before && rises => Rising,
            None if now < before && falls => Falling,
            Some(Rising) if now < self.high && falls => Falling,
            Some(Falling) if now > self.low && rises => Rising,
            Some(Rising) if now == self.high && rises => return Some(Rising),
            Some(Falling) if now == self.low && falls => return Some(Falling),
            _ => return None,
        };
        match turn {
            Rising => self.high = now,
            Falling => self.low = now,
        }
        self.towards = Some(turn);
        Some(turn)
    }
}

/// A change of one pixel along one component of its colour, in one direction.
#[derive(Clone, Copy, Default)]
struct Leg {
    component: Option<usize>,
    from: Rgb,
    from_red: bool,
    from_frame: FrameNumber,
    continuous_from: FrameNumber,
    counted: bool,
}

impl Leg {
    fn next(
        &mut self,
        (before, was_red): (Rgb, bool),
        (now, is_red): (Rgb, bool),
        number: FrameNumber,
        photometer: &Photometer,
        distance: ChromaticityDistance,
    ) -> Option<Direction> {
        let changed: Vec<usize> = (0..3)
            .filter(|&i| component_changed(photometer.table(), before[i], now[i]))
            .collect();
        let component = match changed[..] {
            [] => return None,
            [component] => component,
            _ => {
                *self = Self {
                    continuous_from: number,
                    ..Self::default()
                };
                return None;
            }
        };
        let turns = (now[component] > before[component])
            != (before[component] > self.from[component])
            && before[component] != self.from[component];
        if self.component != Some(component) || turns {
            let goes_on = self.component == Some(component) && self.counted;
            *self = Self {
                component: Some(component),
                from: before,
                from_red: was_red,
                from_frame: number - 1,
                continuous_from: if goes_on {
                    self.continuous_from
                } else {
                    number
                },
                counted: false,
            };
        }
        if self.counted || self.from_red == is_red {
            return None;
        }
        let mut from = now;
        from[component] = self.from[component];
        let ends = (photometer.chromaticity(from), photometer.chromaticity(now));
        let (Some(from), Some(now)) = ends else {
            return None;
        };
        self.counted = distance.separates(Some(from), Some(now));
        self.counted
            .then_some(if is_red { Rising } else { Falling })
    }
}

/// Every colour one pixel showed since its last red transition under the unbroken reading of the
/// red share, where a reversal that is no red transition changes nothing.
#[derive(Clone, Default)]
struct Stretch {
    /// Each colour with light since then, that of the transition included, and the last frame that
    /// showed it. Of two equal shares the later frame counts, so the earlier ones can go.
    shown: Vec<(FrameNumber, Rgb, bool)>,
    last: Option<Direction>,
    from_frame: FrameNumber,
    continuous_from: FrameNumber,
}

impl Stretch {
    /// Takes every frame, also one that shows the colour of the frame before.
    fn next(
        &mut self,
        (now, is_red): (Rgb, bool),
        number: FrameNumber,
        shares: RedShares<'_>,
        distance: ChromaticityDistance,
    ) -> Option<Direction> {
        let light = |code| {
            shares
                .photometer
                .share_light(shares.test, code)
                .map(i128::from)
        };
        if light(now) == [0; 3] {
            *self = Self {
                continuous_from: number,
                ..Self::default()
            };
            return None;
        }
        let turn = if is_red { Rising } else { Falling };
        let share = |&(at, code, _): &(FrameNumber, Rgb, bool)| (light(code), at);
        // Of two equal shares the later frame is the farther one, see `shown`.
        let farther = |one: &_, other: &_| {
            let ((one, first), (other, second)) = (share(one), share(other));
            let order =
                (one[0] * other.iter().sum::<i128>()).cmp(&(other[0] * one.iter().sum::<i128>()));
            let order = if is_red { order.reverse() } else { order };
            order.then(first.cmp(&second))
        };
        let from = self
            .shown
            .iter()
            .copied()
            .max_by(farther)
            .filter(|&(_, code, was_red)| {
                let ends = [code, now].map(|code| shares.photometer.chromaticity(code));
                self.last != Some(turn) && was_red != is_red && distance.separates(ends[0], ends[1])
            });
        if let Some((frame, ..)) = from {
            self.shown.clear();
            self.last = Some(turn);
            self.from_frame = frame;
        }
        self.shown.retain(|&(_, code, _)| code != now);
        self.shown.push((number, now, is_red));
        from.map(|_| turn)
    }
}

/// How a red reading follows gradual changes.
enum Gradual {
    Legs(Vec<Leg>),
    Shares(Vec<ShareExtrema>),
}

/// The transitions one count or counting stage holds back until later frames arrive.
struct Held {
    number: FrameNumber,
    window_from: FrameNumber,
    merge_from: Option<FrameNumber>,
    synchronised_from: FrameNumber,
    transitions: Transitions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    frame: FrameNumber,
    direction: Direction,
    after_a_pause: bool,
}

/// The runs of one counting stage, oldest first, and the last transition of each pixel.
#[derive(Default)]
struct Runs {
    of_pixels: Vec<Vec<Run>>,
    last: Vec<Option<(FrameNumber, Direction)>>,
    held: VecDeque<Held>,
    /// The newest frame counted, with its counting window.
    counted: Option<(FrameNumber, FrameNumber)>,
}

impl Runs {
    fn count(
        &mut self,
        number: FrameNumber,
        window_from: FrameNumber,
        merge_from: Option<FrameNumber>,
        transitions: &[Option<Direction>],
    ) {
        self.of_pixels.resize(transitions.len(), Vec::new());
        self.last.resize(transitions.len(), None);
        for (pixel, direction) in transitions.iter().enumerate() {
            let Some(direction) = *direction else {
                continue;
            };
            let last = self.last[pixel].replace((number, direction));
            let same = last.is_some_and(|(_, of)| of == direction);
            if same && last.is_some_and(|(at, _)| at >= window_from) {
                continue;
            }
            let runs = &mut self.of_pixels[pixel];
            if let Some(merge_from) = merge_from
                && let Some(place) = runs.iter().rposition(|run| run.direction == direction)
                && runs[place].frame >= merge_from
            {
                runs.remove(place);
            }
            runs.push(Run {
                frame: number,
                direction,
                after_a_pause: same,
            });
        }
        self.counted = Some((number, window_from));
    }

    /// Which pixels have `runs` runs or more in the counting window.
    fn with(&self, runs: usize, window_from: FrameNumber) -> Vec<bool> {
        self.of_pixels
            .iter()
            .map(|of| of.iter().filter(|run| run.frame >= window_from).count() >= runs)
            .collect()
    }
}

/// The crossings of one pixel that a synchronized count reads, newest first, each with the frame
/// its change started at.
type Crossings = Vec<(FrameNumber, FrameNumber)>;

/// One synchronized count of gradual red changes.
#[derive(Default)]
struct Together {
    of_pixels: Vec<Crossings>,
    /// How many crossings an area shared, and when the change of the oldest started.
    found: Vec<(u32, FrameNumber)>,
}

impl Together {
    /// Takes the transitions `found` at frame `number`. `start_of` gives the frame a pixel's
    /// change starts at, and since when its changes follow one another.
    fn take(
        &mut self,
        settings: &Settings,
        (number, from, merge_from): (FrameNumber, FrameNumber, Option<FrameNumber>),
        width: usize,
        found: &Transitions,
        start_of: impl Fn(usize) -> (FrameNumber, FrameNumber),
    ) {
        let window = (settings.limit.region != crate::rule_set::Region::WholeFrame)
            .then_some(settings.window);
        let admitted: Vec<bool> = match settings.admission {
            CohortAdmission::EveryPixel => found.iter().map(Option::is_some).collect(),
            CohortAdmission::CoarseBlocks(filter) => {
                in_solid_blocks(found, width, filter.block as usize)
            }
        };
        self.of_pixels.resize(found.len(), Vec::new());
        let enough = settings.exceeds(admitted.iter().filter(|&&pixel| pixel).count());
        for pixel in (0..found.len()).filter(|&pixel| found[pixel].is_some()) {
            let (start, since) = start_of(pixel);
            let crossings = &mut self.of_pixels[pixel];
            if !enough || !admitted[pixel] || start < from {
                crossings.clear();
                continue;
            }
            match crossings[..] {
                [(newest, _), ..] if newest < since.max(from) => crossings.clear(),
                [_, (second, _), ..] if merge_from.is_some_and(|from| second >= from) => {
                    crossings.truncate(1);
                }
                _ => {}
            }
            crossings.insert(0, (number, start));
            crossings.truncate(settings.cap);
        }
        if enough {
            for size in 1..=settings.cap {
                let mut areas: HashMap<&[(u32, u32)], Vec<bool>> = HashMap::new();
                for (pixel, crossings) in self.of_pixels.iter().enumerate() {
                    if found[pixel].is_some() && crossings.len() >= size {
                        areas
                            .entry(&crossings[..size])
                            .or_insert_with(|| vec![false; found.len()])[pixel] = true;
                    }
                }
                for (crossings, area) in areas {
                    let oldest = crossings[size - 1].1;
                    if oldest >= from && is_exceeded(&area, width, settings.limit, window) {
                        let size = u32::try_from(size).expect("a small count");
                        self.found.push((size, oldest));
                    }
                }
            }
        }
        self.found.retain(|&(_, oldest)| oldest >= from);
    }

    fn most(&self) -> u32 {
        self.found.iter().map(|&(size, _)| size).max().unwrap_or(0)
    }
}

/// Sums over the rectangles of a picture.
struct Sums {
    width: usize,
    height: usize,
    totals: Vec<u32>,
}

impl Sums {
    fn of(set: &[bool], width: usize) -> Self {
        let height = set.len() / width;
        let mut totals = vec![0; (width + 1) * (height + 1)];
        for row in 0..height {
            let mut of_row = 0;
            for column in 0..width {
                of_row += u32::from(set[row * width + column]);
                totals[(row + 1) * (width + 1) + column + 1] =
                    totals[row * (width + 1) + column + 1] + of_row;
            }
        }
        Self {
            width,
            height,
            totals,
        }
    }

    /// The pixels of the set from (`left`, `top`) to before (`right`, `bottom`).
    fn count(&self, left: usize, top: usize, right: usize, bottom: usize) -> u32 {
        let at = |row: usize, column: usize| self.totals[row * (self.width + 1) + column];
        at(bottom, right) + at(top, left) - at(top, right) - at(bottom, left)
    }

    /// For each place of a window of `width` by `height`, by its top left corner, whether
    /// `enough` of the set lies in it. A window that is larger than the picture ends with it.
    fn windows(&self, width: usize, height: usize, enough: impl Fn(u32) -> bool) -> Vec<bool> {
        let (width, height) = (width.min(self.width), height.min(self.height));
        let mut found = vec![false; self.width * self.height];
        for top in 0..=self.height - height {
            for left in 0..=self.width - width {
                found[top * self.width + left] =
                    enough(self.count(left, top, left + width, top + height));
            }
        }
        found
    }

    /// The pixels that some window of `width` by `height` with `enough` of the set covers.
    fn covered(&self, width: usize, height: usize, enough: impl Fn(u32) -> bool) -> Vec<bool> {
        let corners = Self::of(&self.windows(width, height, enough), self.width);
        (0..self.width * self.height)
            .map(|pixel| {
                let (row, column) = (pixel / self.width, pixel % self.width);
                let (top, left) = (
                    (row + 1).saturating_sub(height),
                    (column + 1).saturating_sub(width),
                );
                corners.count(left, top, column + 1, row + 1) > 0
            })
            .collect()
    }
}

/// Whether the pixels `set` break `limit` in the whole picture or in some `window` of it.
fn is_exceeded(set: &[bool], width: usize, limit: AreaLimit, window: Option<Window>) -> bool {
    let all = set.iter().filter(|&&pixel| pixel).count() as u64;
    let Some(window) = window else {
        return limit.is_exceeded(all, set.len() as u64);
    };
    let enough = |pixels| limit.is_exceeded(u64::from(pixels), window.field_pixels());
    // A window holds no more than the whole picture.
    limit.is_exceeded(all, window.field_pixels())
        && Sums::of(set, width)
            .windows(window.width as usize, window.height as usize, enough)
            .contains(&true)
}

/// The pixels of `transitions` in a solid block of their direction.
fn in_solid_blocks(transitions: &Transitions, width: usize, side: usize) -> Vec<bool> {
    let solid = [Rising, Falling].map(|direction| {
        let set: Vec<bool> = transitions.iter().map(|&t| t == Some(direction)).collect();
        let full = u32::try_from(side * side).expect("a small block");
        Sums::of(&set, width).covered(side, side, |pixels| pixels == full)
    });
    transitions
        .iter()
        .enumerate()
        .map(|(pixel, direction)| direction.is_some_and(|of| solid[of.index()][pixel]))
        .collect()
}

/// The transitions left without those of a fine, balanced pattern.
pub(crate) fn without_fine_patterns(
    transitions: &Transitions,
    width: usize,
    filter: FinePatternFilter,
) -> Transitions {
    if transitions.iter().all(Option::is_none) {
        return transitions.clone();
    }
    let height = transitions.len() / width;
    let solid = in_solid_blocks(transitions, width, filter.block as usize);
    let [rising, falling] = [Rising, Falling].map(|direction| {
        let set: Vec<bool> = transitions.iter().map(|&t| t == Some(direction)).collect();
        Sums::of(&set, width)
    });
    let before = filter.balance_box as usize / 2;
    let after = filter.balance_box as usize - before;
    (0..transitions.len())
        .map(|pixel| {
            let (row, column) = (pixel / width, pixel % width);
            let count = |sums: &Sums| {
                sums.count(
                    column.saturating_sub(before),
                    row.saturating_sub(before),
                    (column + after).min(width),
                    (row + after).min(height),
                )
            };
            let balanced = filter.balance.is_balanced(count(&rising), count(&falling));
            transitions[pixel].filter(|_| solid[pixel] || !balanced)
        })
        .collect()
}

/// The transitions of `held[at]` with enough of the picture in step around them.
fn in_step(
    held: &VecDeque<Held>,
    at: usize,
    width: usize,
    window: Window,
    limit: AreaLimit,
) -> Transitions {
    let own = &held[at];
    let covered = [Rising, Falling].map(|direction| {
        let mut set = vec![false; own.transitions.len()];
        for other in held {
            if other.number >= own.synchronised_from && other.synchronised_from <= own.number {
                for (pixel, &transition) in set.iter_mut().zip(&other.transitions) {
                    *pixel |= transition == Some(direction);
                }
            }
        }
        let enough = |pixels| limit.is_exceeded(u64::from(pixels), window.field_pixels());
        Sums::of(&set, width).covered(window.width as usize, window.height as usize, enough)
    });
    own.transitions
        .iter()
        .enumerate()
        .map(|(pixel, &transition)| {
            transition.filter(|direction| covered[direction.index()][pixel])
        })
        .collect()
}

/// The plain analysis of the frames an [`Analyzer`] has taken.
#[derive(Default)]
pub(super) struct Plain {
    times: Vec<Timestamp>,
    pictures: VecDeque<Picture>,
    swings: Vec<Vec<Swing>>,
    gradual: Vec<Option<Gradual>>,
    /// The frame of the last gradual red transition of each pixel, for each red detection.
    last_gradual: Vec<Vec<FrameNumber>>,
    runs: Vec<Runs>,
    together: Vec<Together>,
    /// What each pixel showed since its last transition under the unbroken reading, for each red
    /// detection that follows the red share.
    stretches: Vec<Vec<Stretch>>,
    together_unbroken: Vec<Together>,
    /// What each rule set counts at each frame since the last batch.
    counts: Vec<Counted>,
}

/// The count of one kind of flash of one rule set at one frame.
struct Counted {
    rule: usize,
    kind: usize,
    number: FrameNumber,
    /// The largest count of the runs over the limits of the rule set.
    of_runs: u32,
    /// The largest count of each synchronized count of the kind.
    of_cohorts: Vec<u32>,
}

impl Plain {
    /// The oldest frame less than `span` before the newest one, or as far as `span` if it is
    /// `inside`.
    fn oldest_within(&self, span: Interval, inside: bool) -> FrameNumber {
        let newest = self.times.last().expect("a frame");
        let first = self.times.iter().position(|time| {
            let base = time.time_base;
            let age = i128::from(newest.pts - time.pts)
                * i128::from(base.numerator())
                * i128::from(span.denominator());
            let most = i128::from(span.numerator()) * i128::from(base.denominator());
            age < most || inside && age == most
        });
        u32::try_from(first.expect("the newest frame") + 1).expect("a short clip")
    }

    /// Takes the frame `analyzer` has just taken and returns what the two disagree on.
    pub(super) fn difference(&mut self, analyzer: &Analyzer, at: Timestamp) -> Option<String> {
        self.times.push(at);
        let number = u32::try_from(self.times.len()).expect("a short clip");
        let codes: Vec<Rgb> = match &analyzer.code_values {
            CodeValueHistory::Eight(history) => history
                .now()
                .iter()
                .map(|code| code.map(u16::from))
                .collect(),
            CodeValueHistory::Planes(_) => unreachable!("the frame was measured alone"),
            CodeValueHistory::Wide(history) => history.now().to_vec(),
        };
        let light: Vec<(Vec<u32>, Vec<bool>)> = analyzer
            .photometries
            .iter()
            .map(|stage| {
                codes
                    .iter()
                    .map(|&code| stage.photometer.luminance_and_own_red(code))
                    .unzip()
            })
            .collect();
        for (index, stage) in analyzer.photometries.iter().enumerate() {
            let (luminance, _): &(Vec<u32>, Vec<bool>) = &light[index];
            if stage.luminance.now() != luminance.as_slice() {
                return Some(format!("photometry {index}: the luminance"));
            }
        }
        self.pictures.push_front(Picture {
            number,
            codes,
            light,
        });
        let luminance = match self.luminance(analyzer) {
            Ok(found) => found,
            Err(difference) => return Some(difference),
        };
        let red = match self.red(analyzer) {
            Ok(found) => found,
            Err(difference) => return Some(difference),
        };
        // The longest lookback decides which pictures stay.
        self.pictures.truncate(40);
        self.count(analyzer, &luminance, &red);
        let unbroken = self.unbroken(analyzer);
        self.synchronize(analyzer, &red, &unbroken);
        let before = self.counts.len();
        self.count_for_rule_sets(analyzer);
        self.difference_since(analyzer, before)
    }

    /// Like [`Self::difference`] for an analyzer that took the frames since the last call as a
    /// batch: the counts at each of these frames, and the runs after the last one.
    pub(super) fn batch_difference(&mut self, analyzer: &Analyzer) -> Option<String> {
        let difference = self.difference_since(analyzer, 0);
        self.counts.clear();
        difference
    }

    /// What the runs and the counts of `analyzer`, which has taken the same frames one at a time
    /// or in batches, and these ones disagree on. The gradual red changes that `analyzer` leaves
    /// for later are left out. It compares the counts of the rule sets from place `from` on.
    fn difference_since(&self, analyzer: &Analyzer, from: usize) -> Option<String> {
        assert_eq!(
            analyzer.countings.len(),
            self.runs.len(),
            "the same rule sets"
        );
        let later = analyzer
            .lazy_red_share
            .as_ref()
            .map(|later| later.red_detection);
        let is_there = |of: Detection| !later.is_some_and(|red| of == Detection::Red(red));
        (0..self.runs.len())
            .filter(|&index| is_there(analyzer.countings[index].detection))
            .find_map(|index| self.runs_difference(analyzer, index))
            .or_else(|| {
                (0..self.together.len())
                    .filter(|&index| later != Some(analyzer.red_cohorts[index].settings.detection))
                    .find_map(|index| self.synchronized_difference(analyzer, index))
            })
            .or_else(|| {
                let mut counts = self.counts[from..].iter();
                counts.find_map(|counted| self.of_rule_set(analyzer, counted, later))
            })
    }

    /// The earlier pictures a transition within `lookback` is compared with, newest first.
    fn earlier(&self, lookback: Interval) -> impl Iterator<Item = &Picture> + Clone {
        let from = self.oldest_within(lookback, true).saturating_sub(1).max(1);
        assert!(
            self.pictures
                .back()
                .is_some_and(|oldest| oldest.number <= from),
            "the pictures reach back far enough"
        );
        self.pictures
            .iter()
            .skip(1)
            .take_while(move |picture| picture.number >= from)
    }

    fn luminance(&mut self, analyzer: &Analyzer) -> Result<Vec<Transitions>, String> {
        let mut all = Vec::new();
        for (index, stage) in analyzer.detections.iter().enumerate() {
            let critical = stage.critical_difference;
            let now = &self.pictures[0].light[stage.photometry].0;
            let (mut found, mut origins) = (vec![None; now.len()], vec![0; now.len()]);
            if self.swings.len() <= index {
                self.swings.push(Vec::new());
            }
            if stage.luminance_transition == LuminanceTransition::AdjacentExtrema {
                let start = |&luminance: &u32| Swing {
                    low: luminance,
                    high: luminance,
                    towards: None,
                };
                if self.swings[index].is_empty() {
                    self.swings[index] = now.iter().map(start).collect();
                }
                if let Some(before) = self.pictures.get(1) {
                    let before = &before.light[stage.photometry].0;
                    for (pixel, swing) in self.swings[index].iter_mut().enumerate() {
                        found[pixel] = swing.next(before[pixel], now[pixel], critical);
                        origins[pixel] = match swing.towards {
                            Some(Falling) => swing.high,
                            _ => swing.low,
                        };
                    }
                }
            } else {
                let earlier: Vec<&Vec<u32>> = self
                    .earlier(stage.lookback)
                    .map(|picture| &picture.light[stage.photometry].0)
                    .collect();
                for (pixel, &now) in now.iter().enumerate() {
                    let mut before = earlier.iter().map(|plane| plane[pixel]).peekable();
                    let Some(&newest) = before.peek() else {
                        continue;
                    };
                    if newest < now {
                        origins[pixel] = before.take_while(|&l| l <= now).min().expect("newest");
                        let reached = critical.is_reached(origins[pixel], now);
                        found[pixel] = reached.then_some(Rising);
                    } else if newest > now {
                        origins[pixel] = before.take_while(|&l| l >= now).max().expect("newest");
                        let reached = critical.is_reached(now, origins[pixel]);
                        found[pixel] = reached.then_some(Falling);
                    }
                }
            }
            let shown = &analyzer.detections[detection_for(&analyzer.detections, index)];
            let transitions = shown.frame_transitions();
            for pixel in 0..found.len() {
                let theirs = transitions.of_pixels.get(pixel).copied().flatten();
                let theirs = theirs.filter(|_| transitions.any);
                if theirs != found[pixel] {
                    return Err(format!(
                        "luminance {index} pixel {pixel}: {theirs:?} for {:?}",
                        found[pixel]
                    ));
                }
                if theirs.is_some()
                    && shown.measures_origins
                    && shown.origins[pixel] != origins[pixel]
                {
                    return Err(format!(
                        "luminance {index} pixel {pixel}: from {} for {}",
                        shown.origins[pixel], origins[pixel]
                    ));
                }
            }
            all.push(found);
        }
        Ok(all)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the three ways to detect a red change, and the comparison they share"
    )]
    fn red(&mut self, analyzer: &Analyzer) -> Result<Vec<Transitions>, String> {
        let mut all = Vec::new();
        for (index, stage) in analyzer.red_detections.iter().enumerate() {
            assert_eq!(stage.test, RedTest::Own, "the clips have BT.709 primaries");
            let photometer = &*analyzer.photometries[stage.photometry].photometer;
            let pixels = self.pictures[0].codes.len();
            if self.gradual.len() <= index {
                self.gradual
                    .push(stage.gradual.as_ref().map(|gradual| match gradual {
                        GradualRed::SingleChannel(_) => Gradual::Legs(vec![Leg::default(); pixels]),
                        GradualRed::RedShare { .. } => {
                            Gradual::Shares(vec![ShareExtrema::default(); pixels])
                        }
                    }));
                self.last_gradual.push(vec![0; pixels]);
            }
            let number = self.pictures[0].number;
            let colour = |picture: &Picture, pixel: usize| {
                (
                    picture.codes[pixel],
                    picture.light[stage.photometry].1[pixel],
                )
            };
            let mut found = vec![None; pixels];
            match (&mut self.gradual[index], self.pictures.get(1)) {
                (_, None) => {}
                (Some(Gradual::Legs(legs)), Some(before)) => {
                    for (pixel, leg) in legs.iter_mut().enumerate() {
                        let now = colour(&self.pictures[0], pixel);
                        let before = colour(before, pixel);
                        found[pixel] = leg.next(before, now, number, photometer, stage.distance);
                    }
                }
                (Some(Gradual::Shares(states)), Some(before)) => {
                    let shares = RedShares {
                        photometer,
                        test: stage.test,
                    };
                    let of = stage.photometry;
                    let (before, now) = (before.red_planes(of), self.pictures[0].red_planes(of));
                    red::detect_share_extrema(
                        number,
                        states,
                        before,
                        now,
                        shares,
                        stage.distance,
                        &mut found,
                        Restarts {
                            first: 0,
                            found: &mut Vec::new(),
                        },
                    );
                }
                (None, Some(_)) => {
                    let earlier = self.earlier(stage.lookback);
                    for (pixel, found) in found.iter_mut().enumerate() {
                        let (now, is_red) = colour(&self.pictures[0], pixel);
                        let mut before = earlier.clone().map(|picture| colour(picture, pixel));
                        if before.clone().next().is_some_and(|(code, _)| code == now) {
                            continue;
                        }
                        let far = |(then, was_red): (Rgb, bool)| {
                            was_red != is_red
                                && stage.distance.separates(
                                    photometer.chromaticity(now),
                                    photometer.chromaticity(then),
                                )
                        };
                        if before.any(far) {
                            *found = Some(if is_red { Rising } else { Falling });
                        }
                    }
                }
            }
            let transitions = stage.frame_transitions();
            for (pixel, &ours) in found.iter().enumerate() {
                let theirs = transitions.of_pixels.get(pixel).copied().flatten();
                let theirs = theirs.filter(|_| transitions.any);
                if theirs != ours {
                    return Err(format!(
                        "red {index} pixel {pixel}: {theirs:?} for {ours:?}"
                    ));
                }
                if ours.is_none() {
                    continue;
                }
                if let Some(ours) = &self.gradual[index] {
                    let (from, since) = start_of(ours, pixel);
                    let (their_from, their_since) = match stage.gradual.as_ref().expect("gradual") {
                        GradualRed::SingleChannel(legs) => (
                            legs.as_slice().origin_frame(pixel),
                            legs.as_slice().continuous_from(pixel),
                        ),
                        GradualRed::RedShare { states, .. } => {
                            (states.origin_frame(pixel), states.continuous_from(pixel))
                        }
                    };
                    let last = std::mem::replace(&mut self.last_gradual[index][pixel], number);
                    // Only whether an earlier transition still belongs to this one is ever read.
                    let breaks = |since| last > 0 && last < since;
                    if from != their_from || breaks(since) != breaks(their_since) {
                        return Err(format!(
                            "red {index} pixel {pixel}: starts at {their_from} for {from}, goes on \
                             since {their_since} for {since}, last {last}"
                        ));
                    }
                }
            }
            all.push(found);
        }
        Ok(all)
    }

    /// Admits and counts the newest frame for every counting stage.
    fn count(&mut self, analyzer: &Analyzer, luminance: &[Transitions], red: &[Transitions]) {
        let number = self.pictures[0].number;
        let width = analyzer.frame.width;
        let window_from = self.oldest_within(COUNTING_WINDOW, false);
        for (index, stage) in analyzer.countings.iter().enumerate() {
            let found = match stage.detection {
                Detection::Luminance(of) => &luminance[of],
                Detection::Red(of) => &red[of],
            };
            let merge_from = stage
                .merge_interval
                .map(|span| self.oldest_within(span, true));
            let synchronised_from = match stage.admission {
                AdmissionRule::SynchronyGate { within, .. } => self.oldest_within(within, true),
                _ => number,
            };
            if self.runs.len() <= index {
                self.runs.push(Runs::default());
            }
            let runs = &mut self.runs[index];
            match stage.admission {
                AdmissionRule::All => runs.count(number, window_from, merge_from, found),
                AdmissionRule::FinePattern(filter) => {
                    let kept = without_fine_patterns(found, width, filter);
                    runs.count(number, window_from, merge_from, &kept);
                }
                AdmissionRule::SynchronyGate { window, limit, .. } => {
                    runs.held.push_back(Held {
                        number,
                        window_from,
                        merge_from,
                        synchronised_from,
                        transitions: found.clone(),
                    });
                    // A frame is decided once the newest one is no longer in step with it.
                    let first = runs.counted.map_or(1, |(counted, _)| counted + 1);
                    for decided in first..synchronised_from {
                        let at = runs.held.iter().position(|held| held.number == decided);
                        let at = at.expect("a frame that is held back");
                        let kept = in_step(&runs.held, at, width, window, limit);
                        let (from, merge_from) =
                            (runs.held[at].window_from, runs.held[at].merge_from);
                        runs.count(decided, from, merge_from, &kept);
                        let reach = runs.held[at].synchronised_from;
                        runs.held.retain(|held| held.number >= reach);
                    }
                }
            }
        }
    }

    /// What the runs of counting stage `index` and its kept totals disagree on.
    fn runs_difference(&self, analyzer: &Analyzer, index: usize) -> Option<String> {
        let stage = &analyzer.countings[index];
        let runs = &self.runs[index];
        let (_, from) = runs.counted?;
        // A stage that another one counts for has no runs of its own.
        if stage.stand_in.is_some() {
            return None;
        }
        let parent = stage.twin_parent.map(|of| {
            (
                &analyzer.countings[of].counter,
                stage.twin_detached.as_slice(),
            )
        });
        for (pixel, ours) in runs.of_pixels.iter().enumerate() {
            let ours: Vec<(FrameNumber, bool)> = ours
                .iter()
                .rev()
                .take_while(|run| run.frame >= from)
                .map(|run| (run.frame, run.after_a_pause))
                .collect();
            let (theirs, places) = stage.counter.runs_since(pixel, from, parent);
            let same = theirs
                .iter()
                .map(|&(frame, _)| frame)
                .eq(ours.iter().take(places).map(|&(frame, _)| frame))
                && theirs
                    .iter()
                    .zip(&ours)
                    .all(|(theirs, ours)| theirs.1.is_none_or(|paused| paused == ours.1));
            if !same {
                return Some(format!(
                    "counting {index} pixel {pixel} since {from}: runs {theirs:?} for {ours:?}"
                ));
            }
        }
        None
    }

    /// Follows the newest frame of every pixel under the unbroken reading of each red share.
    fn unbroken(&mut self, analyzer: &Analyzer) -> Vec<Transitions> {
        let picture = &self.pictures[0];
        let mut all = Vec::new();
        for (index, stage) in analyzer.red_detections.iter().enumerate() {
            if self.stretches.len() <= index {
                self.stretches.push(Vec::new());
            }
            if !matches!(self.gradual[index], Some(Gradual::Shares(_))) {
                all.push(Vec::new());
                continue;
            }
            let shares = RedShares {
                photometer: &analyzer.photometries[stage.photometry].photometer,
                test: stage.test,
            };
            let stretches = &mut self.stretches[index];
            stretches.resize(picture.codes.len(), Stretch::default());
            let red = &picture.light[stage.photometry].1;
            let of_pixels = stretches.iter_mut().zip(picture.codes.iter().zip(red));
            all.push(
                of_pixels
                    .map(|(stretch, (&code, &is_red))| {
                        stretch.next((code, is_red), picture.number, shares, stage.distance)
                    })
                    .collect(),
            );
        }
        all
    }

    /// Takes the newest frame into every synchronized count of gradual red changes.
    fn synchronize(&mut self, analyzer: &Analyzer, red: &[Transitions], unbroken: &[Transitions]) {
        let number = self.pictures[0].number;
        let width = analyzer.frame.width;
        let from = self.oldest_within(COUNTING_WINDOW, false);
        for (index, count) in analyzer.red_cohorts.iter().enumerate() {
            let settings = &count.settings;
            let merge_from = settings
                .merge_interval
                .map(|span| self.oldest_within(span, true));
            let dates = (number, from, merge_from);
            let of = settings.detection;
            if self.together.len() <= index {
                self.together.push(Together::default());
                self.together_unbroken.push(Together::default());
            }
            let gradual = self.gradual[of].as_ref().expect("gradual");
            self.together[index].take(settings, dates, width, &red[of], |pixel| {
                start_of(gradual, pixel)
            });
            if let Gradual::Shares(_) = gradual {
                let stretches = &self.stretches[of];
                self.together_unbroken[index].take(
                    settings,
                    dates,
                    width,
                    &unbroken[of],
                    |pixel| {
                        let stretch = &stretches[pixel];
                        (stretch.from_frame, stretch.continuous_from)
                    },
                );
            }
        }
    }

    /// What synchronized count `index` of `analyzer` and the plain one disagree on.
    fn synchronized_difference(&self, analyzer: &Analyzer, index: usize) -> Option<String> {
        let (count, most) = (&analyzer.red_cohorts[index], self.most_together(index));
        // ISO 9241-391 also counts these without merging, which this doesn't follow.
        let same = if count.settings.merge_interval.is_some() {
            count.count >= most
        } else {
            count.count == most
        };
        (!same).then(|| format!("synchronized {index}: {} for {most}", count.count))
    }

    /// The two readings of the red share count apart, and the larger count decides.
    fn most_together(&self, index: usize) -> u32 {
        let unbroken = self.together_unbroken[index].most();
        self.together[index].most().max(unbroken)
    }

    /// Notes the count of each rule set at the newest frame that its counting stage decided.
    fn count_for_rule_sets(&mut self, analyzer: &Analyzer) {
        let width = analyzer.frame.width;
        for (of_rule, rule) in analyzer.rules.iter().enumerate() {
            let flash = &rule.rule_set.luminance_flash;
            for (of_kind, kind) in rule.kinds.iter().enumerate() {
                let runs = &self.runs[kind.counting];
                let Some((number, from)) = runs.counted else {
                    continue;
                };
                if kind.kind == FlashKind::Luminance && !rule.judges(FlashKind::Luminance) {
                    continue;
                }
                let supported = |count: usize| {
                    let set = runs.with(count, from);
                    match flash.area_test() {
                        AreaTest::EachTransition => set.contains(&true),
                        AreaTest::FlashArea => is_exceeded(&set, width, flash.area, rule.window),
                    }
                };
                let most = runs.of_pixels.iter().map(Vec::len).max().unwrap_or(0);
                let of_runs = (1..=most).take_while(|&count| supported(count)).last();
                let of_cohorts = kind.cohorts.iter();
                self.counts.push(Counted {
                    rule: of_rule,
                    kind: of_kind,
                    number,
                    of_runs: u32::try_from(of_runs.unwrap_or(0)).expect("a small count"),
                    of_cohorts: of_cohorts.map(|&index| self.most_together(index)).collect(),
                });
            }
        }
    }

    /// Compares `ours` with the count the rule set reports at the same frame.
    fn of_rule_set(
        &self,
        analyzer: &Analyzer,
        ours: &Counted,
        later: Option<usize>,
    ) -> Option<String> {
        let rule = &analyzer.rules[ours.rule];
        let kind = &rule.kinds[ours.kind];
        let is_there =
            |&index: &usize| later != Some(analyzer.red_cohorts[index].settings.detection);
        let count = kind
            .cohorts
            .iter()
            .zip(&ours.of_cohorts)
            .filter(|(index, _)| is_there(index))
            .map(|(_, &count)| count)
            .fold(ours.of_runs, u32::max);
        let shown_at = self.times[ours.number as usize - 1].pts;
        let theirs = kind.counts.count_at_pts(shown_at);
        // Two small areas that flash apart don't count together, and ISO 9241-391 counts the
        // runs without merging too.
        let waits = kind.cohorts.iter().any(|index| !is_there(index));
        let merges = analyzer.countings[kind.counting].merge_interval.is_some();
        let same = theirs == count
            || waits && theirs > count
            || rule.small_bursts.is_some() && theirs < count
            || merges && theirs > count;
        (!same).then(|| {
            format!(
                "{} {:?} at frame {}: count {theirs} for {count}",
                rule.rule_set.short_name, kind.kind, ours.number
            )
        })
    }
}

/// The frame the current red change of `pixel` starts at, and since when its changes follow one
/// another.
fn start_of(gradual: &Gradual, pixel: usize) -> (FrameNumber, FrameNumber) {
    match gradual {
        Gradual::Legs(legs) => (legs[pixel].from_frame, legs[pixel].continuous_from),
        Gradual::Shares(states) => (
            states.as_slice().origin_frame(pixel),
            states.as_slice().continuous_from(pixel),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    use super::super::{Analyzer, ParallelAnalyzer};
    use super::Plain;
    use super::scenes::{self, Clip};
    use super::varied;
    use crate::frame::Frame;
    use crate::rule_set::RULE_SETS;
    use crate::viewing_condition::ViewingCondition;

    /// What the analysis of `clip`, one frame at a time and in batches, and the plain one first
    /// disagree on. It takes the frames of the longest batch into `longest`.
    fn difference(clip: &Clip, viewing: ViewingCondition, longest: &AtomicUsize) -> Option<String> {
        let format = *clip.frames[0].format();
        let mut analyzer =
            Analyzer::new(&RULE_SETS, viewing, format).expect("content the rule sets measure");
        let mut plain = Plain::default();
        let mut batches = ParallelAnalyzer::new(
            &RULE_SETS,
            viewing,
            format,
            // One thread doesn't make batches.
            NonZeroUsize::new(4).expect("four threads"),
            true,
            1 << 22,
        )
        .expect("content the rule sets measure");
        batches.set_queue_capacity(64);
        clip.ranges.iter().cloned().find_map(|range| {
            let feed = batches.feed(|offer| {
                for index in range.clone() {
                    let next = clip.frames.get(index + 1).map(Frame::timestamp);
                    offer(clip.frames[index].clone(), next).expect("frames in order");
                }
            });
            feed.expect("a feed");
            let batch = batches.primary_mut().max_committed_all6_batch;
            longest.fetch_max(batch, Ordering::Relaxed);
            let end = range.end;
            let mut frames = clip.frames[range.clone()].iter().zip(range);
            let one_at_a_time = frames.find_map(|(frame, index)| {
                analyzer.push(frame).expect("frames in order");
                let difference = plain.difference(&analyzer, frame.timestamp())?;
                Some(format!("frame {}: {difference}", index + 1))
            });
            one_at_a_time.or_else(|| {
                let difference = plain.batch_difference(batches.primary_mut())?;
                Some(format!(
                    "after the batch that ends at frame {end}: {difference}"
                ))
            })
        })
    }

    /// Holds the analysis of the clips `clip` gives for `seeds` against the plain one.
    fn check(seeds: std::ops::Range<u64>, workers: usize, clip: impl Fn(u64) -> Clip + Sync) {
        check_shown(seeds, workers, |seed| {
            (clip(seed), ViewingCondition::Default)
        });
    }

    /// The same for clips that are each seen in their own way.
    fn check_shown(
        seeds: std::ops::Range<u64>,
        workers: usize,
        clip: impl Fn(u64) -> (Clip, ViewingCondition) + Sync,
    ) {
        let next = AtomicU64::new(seeds.start);
        let batch = AtomicUsize::new(0);
        let wrong = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let seed = next.fetch_add(1, Ordering::Relaxed);
                        if seed >= seeds.end {
                            break;
                        }
                        let (clip, viewing) = clip(seed);
                        let found =
                            catch_unwind(AssertUnwindSafe(|| difference(&clip, viewing, &batch)));
                        let found = found.unwrap_or_else(|_| Some("panicked".to_owned()));
                        if let Some(difference) = found {
                            println!("DIFFERS {}\n    {difference}", clip.name);
                            wrong.lock().expect("clips").push(clip.name);
                        }
                    }
                });
            }
        });
        let wrong = wrong.into_inner().expect("clips");
        assert!(wrong.is_empty(), "{} clips differ: {wrong:#?}", wrong.len());
        let batch = batch.into_inner();
        assert!(batch >= 15, "the longest batch has {batch} frames");
    }

    #[test]
    fn the_analysis_agrees_with_a_plain_one_on_random_scenes() {
        check(1..21, 4, |seed| scenes::clip(seed, 150));
    }

    #[test]
    fn the_analysis_agrees_with_a_plain_one_on_varied_scenes() {
        check(1..21, 4, |seed| varied::clip(seed, 100));
        check(1..5, 4, |seed| varied::moving(seed, 60));
        check(1..11, 4, |seed| varied::quick(seed, 100));
        check(1..41, 4, varied::around_a_limit);
        check(1..41, 4, |seed| varied::turning(seed, 150));
        check(13..16, 3, |seed| {
            let turns_at = usize::try_from(seed).expect("a small seed");
            varied::gentle_over_a_turning_red(turns_at, 80)
        });
    }

    /// The clip of `seed` in `scenes.rs`, shown so large or so small that the block and the box of
    /// WCAG's fine patterns have the sizes of a common picture. At its own size a clip this small
    /// has blocks of one pixel, and no pattern is fine.
    fn shown_at_other_sizes(seed: u64, longest: usize) -> (Clip, ViewingCondition) {
        // The width shown for 20 pixels, for 1080, 720, 540, 360, 900, 1440 and 2160 lines.
        const SHOWN: [u32; 7] = [20, 30, 40, 60, 24, 15, 10];
        let clip = scenes::clip(seed, longest);
        let format = clip.frames[0].format();
        let shown = SHOWN[usize::try_from(seed).expect("64 bits") % SHOWN.len()];
        let [width, height] = [format.width, format.height].map(|side| side * shown / 20);
        let viewing = ViewingCondition::shown_at(width, height).expect("a size");
        (clip, viewing)
    }

    #[test]
    fn the_analysis_agrees_with_a_plain_one_on_scenes_shown_at_other_sizes() {
        check_shown(1..29, 4, |seed| shown_at_other_sizes(seed, 100));
    }

    /// Reads `SEIZURECHECK_SEEDS` too.
    #[test]
    #[ignore = "scenes shown at other sizes on many more clips, for a change to fine patterns"]
    fn the_analysis_agrees_with_a_plain_one_on_many_scenes_shown_at_other_sizes() {
        check_shown(many_seeds(), 6, |seed| shown_at_other_sizes(seed, 300));
    }

    /// Reads `SEIZURECHECK_SEEDS`, such as `5000..6000`.
    #[test]
    #[ignore = "the random scenes on many more clips, for a change to how frames are counted"]
    fn the_analysis_agrees_with_a_plain_one_on_many_random_scenes() {
        check(many_seeds(), 6, |seed| scenes::clip(seed, 400));
    }

    /// Reads `SEIZURECHECK_SEEDS` too.
    #[test]
    #[ignore = "the varied scenes on many more clips, for a change to how frames are measured"]
    fn the_analysis_agrees_with_a_plain_one_on_many_varied_scenes() {
        check(many_seeds(), 6, |seed| varied::clip(seed, 300));
    }

    /// Reads `SEIZURECHECK_SEEDS` too.
    #[test]
    #[ignore = "flashes around a limit on many more clips, for a change to how a limit is compared"]
    fn the_analysis_agrees_with_a_plain_one_on_many_flashes_around_a_limit() {
        check(many_seeds(), 6, varied::around_a_limit);
    }

    /// Reads `SEIZURECHECK_SEEDS` too.
    #[test]
    #[ignore = "cycles of colours around the edge of red on many more clips, for a change to how \
                the turning points of the red share are followed"]
    fn the_analysis_agrees_with_a_plain_one_on_many_cycles_of_colours() {
        check(many_seeds(), 6, |seed| varied::turning(seed, 360));
    }

    fn many_seeds() -> std::ops::Range<u64> {
        scenes::seeds(1_000..1_100)
    }
}
