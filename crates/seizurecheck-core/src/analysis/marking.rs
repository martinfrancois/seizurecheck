//! Which pixels were over a limit at the first frame of a failure.
//!
//! The analysis of a video keeps no picture of the pixels it counted. A
//! [`Marker`] analyses the short stretch of frames before the first frame of
//! a failure once more and hands out the pixels the count of that frame held,
//! after the video has ended and only for the failures it is asked about. Why:
//! `docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md`.

use core::num::NonZeroUsize;

use crate::flash::counting::Bounds;
use crate::frame::{Frame, FrameFormat, Timestamp};
use crate::rule_set::{COUNTING_WINDOW, FlashKind, Numbers, RuleSet};
use crate::time_range::{Margins, Seconds};
use crate::viewing_condition::ViewingCondition;

use super::result::{AnalysisError, Failure, FrameArea, FrameTime, Limit, ReadingArea};
use super::{Analyzer, AnalyzerOptions};

/// A failure whose first frame a [`Marker`] marks.
#[derive(Clone, Copy, Debug)]
pub struct ToMark {
    /// The rule set the failure is one of.
    pub rule_set: RuleSet,
    /// The rule set's numbers its verdict was measured with, see
    /// [`RuleSetResult::numbers`](super::RuleSetResult::numbers).
    pub numbers: Numbers,
    /// The failure, as the analysis of the whole video reported it.
    pub failure: Failure,
}

/// The failures of a rule set's limits on flashes, with what a [`ToMark`] needs beside each.
#[derive(Clone, Debug)]
pub struct FlashFailures {
    /// The rule set.
    pub rule_set: RuleSet,
    /// The rule set's numbers its verdict is measured with.
    pub numbers: Numbers,
    /// The failures in the order they begin.
    pub failures: Vec<Failure>,
}

impl ToMark {
    /// Whether a [`Marker`] gives the same pixels for `other` as for this failure, in the same
    /// frames and beside the same other failures. It reads nothing else of a failure.
    #[must_use]
    pub fn counts_as(&self, other: &Self) -> bool {
        let read = |failure: &Failure| {
            (
                failure.start,
                failure.at_start,
                failure.kind,
                failure.limit,
                failure.synchronized_red,
            )
        };
        self.rule_set == other.rule_set
            && self.numbers == other.numbers
            && read(&self.failure) == read(&other.failure)
    }

    /// Whether the limit of `failure` counts each pixel on its own at the
    /// first frame, so that the pixels over it can be marked. Scene changes
    /// are counted over the whole picture, a flash that moves is counted over
    /// pixels that change from one flash to the next, and a synchronized red
    /// flash is an area that changes together.
    #[must_use]
    pub fn counts_each_pixel(failure: &Failure) -> bool {
        !failure.synchronized_red
            && !matches!(failure.limit, Limit::SceneChanges | Limit::MovingFlashes)
    }

    /// The frames a [`Marker`] reads before and after the failure's first
    /// frame. The first one is on screen that long before, and can have come
    /// on much earlier. Only the limit on how long relaxed flashes last looks
    /// back over the time they may last. Transitions between turning points
    /// can depend on any earlier frame, and one more second lets most of them
    /// settle.
    ///
    /// # Panics
    ///
    /// As [`Margins::for_rule_sets`].
    #[must_use]
    pub fn margins(&self) -> Margins {
        let mut rule_set = flashes_alone(&self.rule_set);
        if !matches!(self.failure.limit, Limit::RelaxedDuration { .. }) {
            rule_set.relaxed_tier = None;
        }
        let mut margins = Margins::for_rule_sets(&[rule_set]);
        if core::mem::take(&mut margins.from_start) {
            margins.before = margins
                .before
                .checked_add(Seconds::of_interval(COUNTING_WINDOW))
                .expect("a few seconds fit in 64 bits");
        }
        margins
    }

    /// Whether red transitions decide the failure: a red flash, and a
    /// luminance flash that breaks the entry limit of a rule set with a
    /// relaxed tier, which red denies it.
    fn reads_red(&self) -> bool {
        self.failure.kind == FlashKind::Red
            || self.rule_set.relaxed_tier.is_some() && self.failure.limit == Limit::Flashes
    }
}

/// `rule_set` with its limits on flashes and none of the findings that mark
/// no pixel.
fn flashes_alone(rule_set: &RuleSet) -> RuleSet {
    RuleSet {
        scene_change: None,
        pattern: None,
        extended_flashing: None,
        ..*rule_set
    }
}

/// The most a second count may differ from the analysis to be marked: 1 in 50,
/// or 2%, of the flash area, and of the frame's width and height for the sides
/// of its rectangle. Why:
/// `docs/adr/0676-pixels-are-marked-when-the-second-count-is-within-2-percent.md`.
const CLOSE_SHARE: u64 = 50;

/// What a [`Marker`] found at the first frame of one failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecondCount {
    /// The pixels over the limit. Their flash area is that of the analysis or
    /// close to it, see [`MarkedPixels::area`].
    Marked(MarkedPixels),
    /// This flash area is too far from that of the analysis to mark its pixels.
    TooFar(FrameArea),
    /// This count found no failure of the limit at that frame, or cannot say
    /// which pixels it is on.
    Missing,
}

/// The pixels over a limit at one frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkedPixels {
    width: usize,
    area: FrameArea,
    transitions: u32,
    over: Bits,
}

impl MarkedPixels {
    /// The flash area of this count, measured as [`Failure::at_start`] is. The
    /// two can differ a little.
    #[must_use]
    pub fn area(&self) -> FrameArea {
        self.area
    }

    /// How many pixels are marked. Where the area limit is measured in a
    /// window, these are the pixels of the whole frame, which can be more
    /// than the failure's area.
    #[must_use]
    pub fn pixels(&self) -> u64 {
        self.over.count()
    }

    /// The fewest transitions within the counting window that put a pixel over
    /// the limit. The failure gives its highest count, which can be more.
    #[must_use]
    pub fn transitions(&self) -> u32 {
        self.transitions
    }

    /// Whether the pixel in column `x` of row `y` is marked.
    ///
    /// # Panics
    ///
    /// When the frame has no such pixel.
    #[must_use]
    pub fn is_marked(&self, x: usize, y: usize) -> bool {
        assert!(x < self.width, "a column of the frame");
        self.over.holds(y * self.width + x)
    }
}

/// One bit for each pixel of a frame, in row order.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Bits(Vec<u64>);

impl Bits {
    fn of(pixels: usize, is_over: impl Fn(usize) -> bool) -> Self {
        let word = |first: usize| {
            (first..pixels.min(first + 64)).fold(0, |word, pixel| {
                word | u64::from(is_over(pixel)) << (pixel - first)
            })
        };
        Self((0..pixels).step_by(64).map(word).collect())
    }

    fn holds(&self, pixel: usize) -> bool {
        self.0[pixel / 64] >> (pixel % 64) & 1 == 1
    }

    fn count(&self) -> u64 {
        self.0.iter().map(|word| u64::from(word.count_ones())).sum()
    }

    /// How many pixels are in the rectangle `bounds` of a frame of `width`
    /// columns.
    fn count_in(&self, bounds: Bounds, width: usize) -> u64 {
        let place = |value: u32| usize::try_from(value).expect("a place in the frame");
        let (left, right) = (place(bounds.left), place(bounds.right));
        // The word of a pixel, and the bits of that word before it.
        let split = |pixel: usize| (pixel / 64, (1_u64 << (pixel % 64)) - 1);
        let in_row = |row: usize| -> u64 {
            let (first, not_yet) = split(row * width + left);
            let (last, still) = split(row * width + right);
            (first..=last)
                .map(|word| {
                    let from = if word == first { !not_yet } else { u64::MAX };
                    let to = if word == last { still } else { u64::MAX };
                    // The rectangle can end with the last word.
                    let bits = self.0.get(word).copied().unwrap_or(0);
                    u64::from((bits & from & to).count_ones())
                })
                .sum()
        };
        (place(bounds.top)..place(bounds.bottom)).map(in_row).sum()
    }

    fn or(&mut self, other: &Self) {
        for (one, other) in self.0.iter_mut().zip(&other.0) {
            *one |= other;
        }
    }
}

/// What one state of a rule set found at the frames asked for.
#[derive(Debug, Default)]
pub(super) struct Marking {
    wanted: Vec<Timestamp>,
    pixels: usize,
    found: Vec<Found>,
}

/// One limit broken at one of the frames asked for.
#[derive(Debug)]
struct Found {
    kind: FlashKind,
    limit: Limit,
    at: FrameTime,
    area: FrameArea,
    /// The fewest transitions over the limit.
    transitions: u32,
    /// The pixels over the limit, unless the count of the frame held others.
    over: Option<Bits>,
}

impl Marking {
    pub(super) fn wants(&self, at: FrameTime) -> bool {
        self.wanted.contains(&at.timestamp)
    }

    /// Keeps the pixels over the limit `failure`, of a single frame, breaks:
    /// those `is_over` holds for, when they are as many as the `counted` ones.
    pub(super) fn mark(
        &mut self,
        failure: &Failure,
        counted: u64,
        is_over: Option<impl Fn(usize) -> bool>,
    ) {
        let over = is_over
            .map(|is_over| Bits::of(self.pixels, is_over))
            .filter(|over| over.count() == counted);
        self.found.push(Found {
            kind: failure.kind,
            limit: failure.limit,
            at: failure.start,
            area: failure.at_start,
            transitions: failure.transitions,
            over,
        });
    }
}

/// Counts a short stretch of a video once more to mark the pixels over a
/// limit at the first frame of some of its failures.
///
/// The stretch starts with the frame on screen at the earliest time that the
/// [`ToMark::margins`] of one of the failures reach, or with the first frame
/// of the video, and goes on to the last frame they reach.
#[derive(Debug)]
pub struct Marker {
    analyzer: Analyzer,
    wanted: Vec<ToMark>,
}

impl Marker {
    /// Prepares to mark the failures `wanted` in frames of `format`, seen
    /// under `viewing_condition`.
    ///
    /// # Errors
    ///
    /// The errors of [`Analyzer::with_options`].
    pub fn new(
        viewing_condition: ViewingCondition,
        format: FrameFormat,
        threads: NonZeroUsize,
        wanted: Vec<ToMark>,
    ) -> Result<Self, AnalysisError> {
        let mut rule_sets: Vec<RuleSet> = Vec::new();
        for ToMark { rule_set, .. } in &wanted {
            if rule_sets.iter().any(|known| known.id == rule_set.id) {
                continue;
            }
            let mut counted = flashes_alone(rule_set);
            let reads_red =
                |failure: &ToMark| failure.rule_set.id == rule_set.id && failure.reads_red();
            if !wanted.iter().any(reads_red) {
                // Red changes over several frames are most of the work on a frame.
                counted.red_flash.single_channel_extrema = false;
                counted.red_flash.red_share_extrema = false;
            }
            rule_sets.push(counted);
        }
        let options = AnalyzerOptions {
            threads,
            ..AnalyzerOptions::default()
        };
        let mut analyzer = Analyzer::with_options(&rule_sets, viewing_condition, format, options)?;
        let pixels = analyzer.frame.width * analyzer.frame.height;
        for rule in &mut analyzer.rules {
            // A flash that moves marks no pixel.
            rule.moving = None;
            rule.moving_counts = [None, None];
            let of_the_rule_set: Vec<Timestamp> = wanted
                .iter()
                .filter(|failure| failure.rule_set.id == rule.rule_set.id)
                .map(|failure| failure.failure.start.timestamp)
                .collect();
            if !of_the_rule_set.is_empty() {
                rule.marking = Some(Marking {
                    wanted: of_the_rule_set,
                    pixels,
                    found: Vec::new(),
                });
            }
        }
        Ok(Self { analyzer, wanted })
    }

    /// Counts the next frame of the stretch.
    ///
    /// # Errors
    ///
    /// The errors of [`Analyzer::push`].
    pub fn push(&mut self, frame: &Frame) -> Result<(), AnalysisError> {
        self.analyzer.push(frame)
    }

    /// Ends the stretch and gives what it found at the first frame of each
    /// failure asked about, in their order. The flash area can differ from the
    /// one of the analysis of the whole video, which can look back further than
    /// the stretch. The pixels are marked when the two are close.
    #[must_use]
    pub fn finish(mut self) -> Vec<SecondCount> {
        if self.analyzer.frames > 0 {
            self.analyzer.count_runs(true);
        }
        let (width, height) = (self.analyzer.frame.width, self.analyzer.frame.height);
        self.wanted
            .iter()
            .map(|wanted| {
                let failure = &wanted.failure;
                let found = self
                    .analyzer
                    .rules
                    .iter()
                    .filter(|rule| {
                        rule.rule_set.id == wanted.rule_set.id && rule.numbers == wanted.numbers
                    })
                    .filter_map(|rule| rule.marking.as_ref())
                    .flat_map(|marking| &marking.found)
                    .filter(|found| {
                        found.at.timestamp == failure.start.timestamp
                            && found.kind == failure.kind
                            && core::mem::discriminant(&found.limit)
                                == core::mem::discriminant(&failure.limit)
                    });
                let Some(found) = Together::of(found) else {
                    return SecondCount::Missing;
                };
                if !is_close(&found, failure.at_start, (width, height)) {
                    return SecondCount::TooFar(found.area);
                }
                SecondCount::Marked(MarkedPixels {
                    width,
                    area: found.area,
                    transitions: found.transitions,
                    over: found.over,
                })
            })
            .collect()
    }
}

/// What the readings that break one limit at one frame found together.
struct Together {
    area: FrameArea,
    /// The fewest transitions over the limit.
    transitions: u32,
    /// The pixels of every reading.
    over: Bits,
    /// The pixels of the largest reading in the whole frame, where `area` may
    /// have those of a window.
    largest: u64,
}

impl Together {
    /// `None` without a reading or without the pixels of one.
    fn of<'a>(found: impl Iterator<Item = &'a Found>) -> Option<Self> {
        let one = |found: &Found| {
            let over = found.over.clone()?;
            Some(Self {
                area: found.area,
                transitions: found.transitions,
                largest: over.count(),
                over,
            })
        };
        found.map(one).reduce(|all, next| {
            let (mut all, next) = (all?, next?);
            all.area = all.area.and(next.area);
            all.over.or(&next.over);
            all.largest = all.largest.max(next.largest);
            Some(all)
        })?
    }
}

/// Whether what a second count of a frame of `width` by `height` pixels
/// `found` is close enough to the `analysed` flash area to mark its pixels.
fn is_close(found: &Together, analysed: FrameArea, (width, height): (usize, usize)) -> bool {
    let Together {
        area: found,
        over,
        largest,
        ..
    } = found;
    let within =
        |one: u64, other: u64, of: u64| one.abs_diff(other).saturating_mul(CLOSE_SHARE) <= of;
    let area = analysed.area_pixels;
    let side = |found: u32, analysed: u32, length: usize| {
        let length = u64::try_from(length).expect("a frame side fits in 64 bits");
        within(found.into(), analysed.into(), length)
    };
    let around = |new: Bounds, old: Bounds| {
        side(new.left, old.left, width)
            && side(new.right, old.right, width)
            && side(new.top, old.top, height)
            && side(new.bottom, old.bottom, height)
    };
    // The largest reading is the flash area, so the smaller one can lose or
    // gain a part of the picture unseen. What it gained adds nothing when the
    // largest one holds it too.
    let pixels = |reading: Option<ReadingArea>| reading.map_or(0, |reading| reading.area_pixels);
    let same = |new: Option<ReadingArea>, old: Option<ReadingArea>| {
        within(pixels(new), pixels(old), area)
            && new
                .zip(old)
                .is_none_or(|(new, old)| around(new.bounds, old.bounds))
    };
    let ([first, new], [largest_old, old]) = (found.readings, analysed.readings);
    let gained_nothing = pixels(new) >= pixels(old) && within(over.count(), *largest, *largest);
    // Two readings of nearly the same size can change places.
    let the_same = same(new, old) || same(first, old) && same(new, largest_old);
    // A reading of the analysis whose rectangle holds too few marked pixels
    // was somewhere else.
    let holds = |reading: &ReadingArea| {
        let marked = over.count_in(reading.bounds, width);
        marked >= reading.area_pixels || within(marked, reading.area_pixels, area)
    };
    within(found.area_pixels, area, area)
        && around(found.bounds, analysed.bounds)
        && (gained_nothing || the_same)
        && analysed.readings.iter().flatten().all(holds)
}

#[cfg(test)]
mod tests {
    use super::{Bits, Found, Together, is_close};
    use crate::analysis::{Bounds, FrameArea, FrameTime, Limit, ReadingArea};
    use crate::frame::{TimeBase, Timestamp};
    use crate::rule_set::FlashKind;

    const FRAME: (usize, usize) = (200, 100);
    const LARGER: ReadingArea = ReadingArea {
        area_pixels: 1_000,
        bounds: Bounds {
            left: 20,
            top: 10,
            right: 70,
            bottom: 30,
        },
    };
    const OUTSIDE: ReadingArea = ReadingArea {
        area_pixels: 500,
        bounds: Bounds {
            left: 70,
            top: 50,
            right: 120,
            bottom: 60,
        },
    };

    fn both(smaller: ReadingArea) -> FrameArea {
        let area = |ReadingArea {
                        area_pixels,
                        bounds,
                    }| { FrameArea::of_one_reading(area_pixels, bounds) };
        area(smaller).and(area(LARGER))
    }

    /// The pixels of `readings`, which fill their rectangles, and the first `more` of the frame.
    fn marked(readings: &[ReadingArea], more: usize) -> Bits {
        Bits::of(FRAME.0 * FRAME.1, |pixel| {
            let within = |value: usize, from: u32, to: u32| {
                (from..to).contains(&u32::try_from(value).expect("a small frame"))
            };
            pixel < more
                || readings.iter().any(|ReadingArea { bounds, .. }| {
                    within(pixel % FRAME.0, bounds.left, bounds.right)
                        && within(pixel / FRAME.0, bounds.top, bounds.bottom)
                })
        })
    }

    /// A second count whose largest reading has 1,000 pixels.
    fn counted(area: FrameArea, over: Bits) -> Together {
        Together {
            area,
            transitions: 7,
            over,
            largest: 1_000,
        }
    }

    #[test]
    fn the_pixels_of_a_rectangle_are_counted_across_words() {
        let bits = marked(&[LARGER, OUTSIDE], 0);
        for (bounds, pixels) in [
            (LARGER.bounds, 1_000),
            (OUTSIDE.bounds, 500),
            (both(OUTSIDE).bounds, 1_500),
            (
                Bounds {
                    left: 60,
                    top: 29,
                    right: 75,
                    bottom: 51,
                },
                10 + 5,
            ),
        ] {
            assert_eq!(bits.count_in(bounds, FRAME.0), pixels, "{bounds:?}");
        }
    }

    /// Sets one of the values that are compared.
    type Change = fn(&mut FrameArea, u32);

    fn smaller(area: &mut FrameArea) -> &mut ReadingArea {
        area.readings[1].as_mut().expect("two readings")
    }

    #[test]
    fn a_second_count_is_close_up_to_2_percent() {
        let analysed = both(OUTSIDE);
        let close = |change: Change, value: u32| {
            let mut found = analysed;
            change(&mut found, value);
            is_close(
                &counted(found, marked(&[LARGER, OUTSIDE], 0)),
                analysed,
                FRAME,
            )
        };
        // Each has the lowest and the highest value that is close: 2% of the flash area, and 4
        // columns and 2 rows of the frame.
        let changes: [(Change, u32, u32); 8] = [
            (|area, value| area.area_pixels = value.into(), 980, 1_020),
            (|area, value| area.bounds.left = value, 16, 24),
            (|area, value| area.bounds.right = value, 116, 124),
            (|area, value| area.bounds.top = value, 8, 12),
            (|area, value| area.bounds.bottom = value, 58, 62),
            (
                |area, value| smaller(area).area_pixels = value.into(),
                480,
                520,
            ),
            (|area, value| smaller(area).bounds.left = value, 66, 74),
            (|area, value| smaller(area).bounds.bottom = value, 58, 62),
        ];
        for (index, (change, lowest, highest)) in changes.into_iter().enumerate() {
            assert!(!close(change, lowest - 1), "{index}");
            assert!(close(change, lowest), "{index}");
            assert!(close(change, highest), "{index}");
            assert!(!close(change, highest + 1), "{index}");
        }
    }

    #[test]
    fn a_smaller_reading_may_grow_within_the_pixels_of_the_largest_one() {
        let inside = ReadingArea {
            area_pixels: 500,
            bounds: Bounds {
                right: 45,
                ..LARGER.bounds
            },
        };
        let close = |found: ReadingArea, more| {
            let found = counted(both(found), marked(&[LARGER], more));
            is_close(&found, both(inside), FRAME)
        };
        assert!(close(LARGER, 0));
        assert!(close(LARGER, 20));
        assert!(!close(LARGER, 21));
        // One that shrank has lost pixels, wherever they were.
        let shrunk = |area_pixels| ReadingArea {
            area_pixels,
            ..inside
        };
        assert!(close(shrunk(480), 0));
        assert!(!close(shrunk(479), 0));
    }

    #[test]
    fn the_rectangle_of_a_reading_holds_its_pixels_less_2_percent() {
        let part = |right, bottom| ReadingArea {
            bounds: Bounds {
                right,
                bottom,
                ..OUTSIDE.bounds
            },
            ..OUTSIDE
        };
        let close = |last_rows: u32| {
            // 47 columns of 10 rows, and a part of one more column.
            let readings = [LARGER, part(117, 60), part(118, 50 + last_rows)];
            let found = counted(both(OUTSIDE), marked(&readings, 0));
            is_close(&found, both(OUTSIDE), FRAME)
        };
        assert!(close(10));
        assert!(!close(9));
    }

    #[test]
    fn two_readings_of_nearly_the_same_size_may_change_places() {
        let reading = |area_pixels, ReadingArea { bounds, .. }: ReadingArea| {
            FrameArea::of_one_reading(area_pixels, bounds)
        };
        let analysed = reading(500, LARGER).and(reading(499, OUTSIDE));
        let close = |larger| {
            let area = reading(larger, LARGER).and(reading(499, OUTSIDE));
            let found = Together {
                largest: 500,
                ..counted(area, marked(&[LARGER, OUTSIDE], 0))
            };
            is_close(&found, analysed, FRAME)
        };
        assert!(close(490));
        assert!(!close(489));
    }

    /// The smaller reading of the analysis is outside the largest one, that of the second count is
    /// inside it and as large or larger.
    #[test]
    fn a_smaller_reading_that_is_somewhere_else_is_not_close() {
        for area_pixels in [500, 1_000] {
            let found = both(ReadingArea {
                area_pixels,
                ..LARGER
            });
            let analysed = FrameArea {
                bounds: found.bounds,
                ..both(OUTSIDE)
            };
            let found = counted(found, marked(&[LARGER], 0));
            assert!(!is_close(&found, analysed, FRAME));
        }
    }

    /// A window holds only a part of the pixels of the whole frame.
    #[test]
    fn the_marked_pixels_are_compared_with_the_largest_reading_of_the_whole_frame() {
        let at = FrameTime {
            frame: 5,
            timestamp: Timestamp {
                pts: 5,
                time_base: TimeBase::new(1, 30).expect("a valid time base"),
            },
        };
        let in_window = |area_pixels| FrameArea::of_one_reading(area_pixels, LARGER.bounds);
        let found = |area_pixels, readings: &[ReadingArea]| Found {
            kind: FlashKind::Red,
            limit: Limit::Flashes,
            at,
            area: in_window(area_pixels),
            transitions: 7,
            over: Some(marked(readings, 0)),
        };
        let analysed = in_window(400).and(in_window(300));
        let close = |readings: &[ReadingArea]| {
            let found = [found(400, &[LARGER]), found(390, readings)];
            is_close(
                &Together::of(found.iter()).expect("two readings"),
                analysed,
                FRAME,
            )
        };
        assert!(close(&[LARGER]));
        // The pixels of the smaller reading outside the window are not those of the larger one.
        assert!(!close(&[OUTSIDE]));
    }
}
