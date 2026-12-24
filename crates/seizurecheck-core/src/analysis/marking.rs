//! Which pixels were over a limit at the first frame of a failure.
//!
//! The analysis of a video keeps no picture of the pixels it counted. A
//! [`Marker`] analyses the short stretch of frames before the first frame of
//! a failure once more and hands out the pixels the count of that frame held,
//! after the video has ended and only for the failures it is asked about. Why:
//! `docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md`.

use core::num::NonZeroUsize;

use crate::frame::{Frame, FrameFormat, Timestamp};
use crate::rule_set::{COUNTING_WINDOW, FlashKind, Numbers, RuleSet};
use crate::time_range::{Margins, Seconds};
use crate::viewing_condition::ViewingCondition;

use super::result::{AnalysisError, Failure, FrameArea, FrameTime, Limit};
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

impl ToMark {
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

/// The pixels over a limit at one frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkedPixels {
    width: usize,
    transitions: u32,
    over: Bits,
}

impl MarkedPixels {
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

    /// Ends the stretch and gives the pixels over the limit of each failure
    /// asked about, in their order. A failure gets none when this count found
    /// another flash area at its first frame than the analysis of the whole
    /// video, which can look back further than the stretch.
    #[must_use]
    pub fn finish(mut self) -> Vec<Option<MarkedPixels>> {
        if self.analyzer.frames > 0 {
            self.analyzer.count_runs(true);
        }
        let width = self.analyzer.frame.width;
        self.wanted
            .iter()
            .map(|wanted| {
                let failure = &wanted.failure;
                let mut together: Option<(FrameArea, u32, Bits)> = None;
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
                for found in found {
                    let over = found.over.as_ref()?;
                    match &mut together {
                        Some((area, _, all)) => {
                            *area = area.and(found.area);
                            all.or(over);
                        }
                        None => together = Some((found.area, found.transitions, over.clone())),
                    }
                }
                together.filter(|&(area, ..)| area == failure.at_start).map(
                    |(_, transitions, over)| MarkedPixels {
                        width,
                        transitions,
                        over,
                    },
                )
            })
            .collect()
    }
}
