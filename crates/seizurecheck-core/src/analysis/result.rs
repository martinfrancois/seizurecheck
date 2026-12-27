//! What an analysis says: the verdict, the failures, the warnings and the counts of each rule
//! set, and the errors that stop an analysis.

use core::cmp::Reverse;

use crate::flash::balance::BalancedTransitions;
use crate::flash::clock::ClockError;
use crate::flash::counting::Bounds;
use crate::frame::{FieldOrder, FrameError, FrameFormat, Timestamp};
use crate::pattern::PatternResult;
use crate::photometry::PhotometricModel;
use crate::rule_set::{
    Findings, FlashKind, Interpretation, Lenient, LenientReading, MOTION_COUNTS_AS_FLASHING,
    Numbers, Readings, RuleSet, RuleSetId, Stage,
};
use crate::viewing_condition::{ViewingCondition, Window};
use core::fmt;

use super::spans::OverTheLimit;

/// A kind of flashing that seizurecheck does not check yet in a video. A pass means the video stays
/// within the limits the rule set checks today, and these are not among them. Remove a kind in
/// the change that starts checking it.
///
/// Not `#[non_exhaustive]`: the command's report gives every kind its identifier, so a new one
/// must stop its build, see
/// `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotChecked {
    /// A flash on an object that moves in a way the count over the whole frame
    /// does not follow: one that moves half its width or more between two
    /// changes, or that turns slowly to or from a saturated red. The words say
    /// that the flash moves with an object across the picture, so they don't
    /// read as "motion", which does count as flashing (issue 571). Why the
    /// report names it:
    /// `docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md`,
    /// `docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md` and
    /// `docs/adr/0601-a-red-flash-that-moves-is-counted-over-the-whole-frame.md`.
    MovingFlashes,
    /// A flash between the two fields of an interlaced frame: the analysis
    /// measures the frame as decoded, both fields woven into one picture at the
    /// frame's time, so a change from one field to the other is never a
    /// transition. Why the report names it: the first record of [`Self::MovingFlashes`].
    FlashesBetweenFields,
    /// A flash that shows only when a player follows the container, which states the bottom field
    /// first, while the fields were measured top field first.
    BottomFieldFirst,
    /// The same the other way round: the container states the top field first.
    TopFieldFirst,
}

impl NotChecked {
    /// The kind in words a report prints next to the verdicts.
    #[must_use]
    pub const fn in_words(self) -> &'static str {
        match self {
            Self::MovingFlashes => "some flashes on an object that moves across the picture",
            Self::FlashesBetweenFields => "flashes between the two fields of an interlaced frame",
            Self::BottomFieldFirst => {
                "flashes when a player shows the bottom field first as the container \
                 states (the fields were measured top field first)"
            }
            Self::TopFieldFirst => {
                "flashes when a player shows the top field first as the container \
                 states (the fields were measured bottom field first)"
            }
        }
    }
}

/// What seizurecheck does not check yet in a video. `between_fields` says whether a frame of the
/// video can hold two fields that were not measured each on its own.
#[must_use]
pub fn not_checked(between_fields: bool) -> Vec<NotChecked> {
    let mut items = vec![NotChecked::MovingFlashes];
    if between_fields {
        items.push(NotChecked::FlashesBetweenFields);
    }
    items
}

/// What is not checked in a track whose container states the other field order than the
/// one the fields were measured in. A container that states no order, a progressive one or the
/// measured one gives none. Why:
/// `docs/adr/0428-the-report-names-the-other-field-order-a-container-states-as-not-checked.md`.
#[must_use]
pub fn unchecked_field_order(
    container: Option<FieldOrder>,
    measured: FieldOrder,
) -> Option<NotChecked> {
    use FieldOrder::{BottomFieldFirst, TopFieldFirst};
    match (container?, measured) {
        (BottomFieldFirst, TopFieldFirst) => Some(NotChecked::BottomFieldFirst),
        (TopFieldFirst, BottomFieldFirst) => Some(NotChecked::TopFieldFirst),
        _ => None,
    }
}

/// A pass or a fail of one video against one rule set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The video stays within every limit the rule set checks.
    Pass,
    /// The video breaks a limit of the rule set.
    Fail,
}

/// A frame of the analysed video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameTime {
    /// The frame's position in the video, from 0.
    pub frame: u64,
    /// When the frame is shown.
    pub timestamp: Timestamp,
}

/// Which limit of a rule set a failure breaks.
///
/// The limits of a relaxed tier and of scene changes are decided in
/// `docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md`.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// More flashes within one second than the flash limit, on more than the
    /// area limit.
    Flashes,
    /// Under a relaxed tier: more flashes within one second than the tier
    /// allows, on more than the area limit.
    RelaxedFlashes,
    /// Under a relaxed tier: flashes with a stronger luminance change than
    /// the tier allows, on more than the area limit.
    RelaxedStrength,
    /// Under a relaxed tier: flashing above the flash limit that went on for
    /// longer than the tier allows.
    RelaxedDuration {
        /// The first transition of the flashing: the oldest within one
        /// second of the frame at which the flashing first needed the tier.
        since: FrameTime,
        /// The latest transition of the flashing up to the end of the
        /// failure.
        until: FrameTime,
    },
    /// More scene changes within one second than the rule allows.
    SceneChanges,
    /// Flashes that move across the picture: more flashes in a row within one
    /// second than the rule allows, each on more than the area limit, of which
    /// too few pixels see enough, see
    /// `docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md`.
    MovingFlashes,
}

/// The sampled red change at the first frame of a failure. The luminances
/// use the photometric model of the result, in units of 1/65,536 cd/m².
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedTransition {
    /// All sampled transitions of this red test used the same two colours.
    Measured {
        /// Luminance of the saturated red.
        red: u32,
        /// Luminance of the colour on the other side of the red test.
        other: u32,
    },
    /// The sampled comparisons give no single pair of colours.
    NoCommonPair,
    /// Only the gradual reading fails on the first frame.
    GradualOnly,
    /// The time range may have cut off the start of the failure.
    RangeStart,
}

/// The flash area at one frame of a failure, measured as the failure's own
/// area is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameArea {
    /// The pixels of the flash area, as [`Failure::area_pixels`] counts them.
    pub area_pixels: u64,
    /// The smallest rectangle around the flash areas of every reading.
    pub bounds: Bounds,
    /// The two largest flash areas of the readings that break the limit at
    /// the frame, the larger one first, which is `area_pixels`. Two readings
    /// that find the same red flash are both here.
    pub readings: [Option<ReadingArea>; 2],
}

/// The flash area of one reading of a limit, such as the count within 66 ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadingArea {
    /// The pixels, as [`Failure::area_pixels`] counts them.
    pub area_pixels: u64,
    /// The smallest rectangle around them.
    pub bounds: Bounds,
}

impl FrameArea {
    /// The area at the frame when one reading breaks the limit there.
    pub(super) fn of_one_reading(area_pixels: u64, bounds: Bounds) -> Self {
        let reading = ReadingArea {
            area_pixels,
            bounds,
        };
        Self {
            area_pixels,
            bounds,
            readings: [Some(reading), None],
        }
    }

    /// The area at the frame when two findings of one limit break it there.
    pub(super) fn and(self, other: Self) -> Self {
        let [one, two] = self.readings;
        let [three, four] = other.readings;
        let mut readings = [one, two, three, four];
        readings.sort_by_key(|reading| Reverse(reading.map(|reading| reading.area_pixels)));
        let [first, second, ..] = readings;
        Self {
            area_pixels: self.area_pixels.max(other.area_pixels),
            bounds: self.bounds.union(other.bounds),
            readings: [first, second],
        }
    }
}

/// One unbroken span of frames in which a limit of a rule set is broken.
///
/// What a failure reports is decided in
/// `docs/adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Failure {
    /// The kind of flash. A failure for scene changes is a luminance flash.
    pub kind: FlashKind,
    /// The clause of the standard that the video breaks.
    pub clause: &'static str,
    /// The limit of that clause that the video breaks.
    pub limit: Limit,
    /// The first frame at which the limit is broken.
    pub start: FrameTime,
    /// The last frame of the span.
    pub end: FrameTime,
    /// The most transitions within one second that more pixels than the area
    /// limit allows saw at one frame of the failure, see
    /// `docs/adr/0532-a-failure-reports-its-highest-count.md`. For scene
    /// changes and flashes that move, one more than the limit allows.
    pub transitions: u32,
    /// Whether the real number of transitions can be higher.
    pub transitions_lower_bound: bool,
    /// The largest flash area of the span, in pixels. Where the area limit
    /// is measured in a window, these are the pixels of the flash area
    /// inside the one window that holds the most of them. For scene changes,
    /// the most pixels that took part in one scene change of the span.
    pub area_pixels: u64,
    /// The pixels of the region the area limit is a share of: the whole
    /// frame, or the 10 degree field a window holds, see
    /// [`Window::field_pixels`]. The field can be smaller than its window,
    /// so `area_pixels` can be more than this number, and a window can be
    /// larger than the frame, see [`RuleSetResult::window`]. Where the area limit applies to each
    /// transition, as under the Trace Center 2024 proposal, the flash area
    /// was not compared with it, and `area_pixels` can be any share of this
    /// number.
    pub region_pixels: u64,
    /// The smallest rectangle around the flash area of every frame of the
    /// span. For scene changes, the whole frame.
    pub bounds: Bounds,
    /// The flash area at the first frame, `start`. The pixels
    /// [`Marker`](super::Marker) marks there are checked against it.
    pub at_start: FrameArea,
    /// The window that held the most pixels of the flash area, at the frame
    /// with the largest `area_pixels`: the first such window in row order,
    /// clipped to the frame. `None` where the flash area is measured on the
    /// whole frame, and where the area limit applies to each transition.
    pub window: Option<Bounds>,
    /// A display focus for a Trace failure at its first reported frame: the
    /// window containing the most pixels over the transition-count limit,
    /// with ties resolved in row order and its size clipped to the frame.
    /// It changes no measured area or verdict. `None` for other rule sets.
    pub focus: Option<Bounds>,
    /// How many of the transitions of the flash area are balanced, added up
    /// over the frames of the span. Under a relaxed tier the flash area is
    /// the pixels over the flash limit, for each limit of the tier. `None`
    /// for a red flash, for scene changes, and where the flash area has fewer
    /// transitions over the span than one box has pixels. It changes nothing else
    /// of the failure, see
    /// `docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`.
    pub balanced_transitions: Option<BalancedTransitions>,
    /// The red transition at the first failing frame, or why its luminances
    /// are unavailable. Present for red flash failures alone.
    pub red_transition: Option<RedTransition>,
    /// What the lenient readings the rule set evaluates do to the failure.
    pub lenient: LenientOutcome,
    /// At least one reported frame has a synchronized red-flash witness.
    pub synchronized_red: bool,
}

/// What the lenient readings a rule set evaluates do to one failure. A
/// reading removes a failure when no frame of the failure breaks its limit
/// under that reading. Decided in
/// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LenientOutcome {
    /// The readings that each remove the failure when read leniently alone.
    /// [`RuleSetResult::rests_on`] names their interpretations.
    pub rests_on: Readings,
    /// Whether the failure is removed when the readings the rule set
    /// evaluates, of the interpretations the verdict relied on, are read
    /// leniently together.
    pub removed_together: bool,
}

impl LenientOutcome {
    /// The outcome of a frame that breaks its limit under every reading.
    pub(crate) const REMAINS: Self = Self {
        rests_on: Readings::NONE,
        removed_together: false,
    };

    /// The outcome of a span that holds the frames of both: a reading
    /// removes it only when it removes every frame.
    pub(crate) fn and(self, other: Self) -> Self {
        Self {
            rests_on: self.rests_on.intersection(other.rests_on),
            removed_together: self.removed_together && other.removed_together,
        }
    }

    /// The outcome of one frame of a failure: under each reading of
    /// `evaluated` alone and under all of them together, whether the frame
    /// still breaks its limit, as `breaks` says for a set of readings.
    pub(crate) fn of_frame(
        evaluated: &[LenientReading],
        mut breaks: impl FnMut(Readings) -> bool,
    ) -> Self {
        let all = evaluated
            .iter()
            .fold(Readings::NONE, |all, &reading| all.with(reading));
        let rests_on = evaluated.iter().fold(Readings::NONE, |rests_on, &reading| {
            if breaks(Readings::NONE.with(reading)) {
                rests_on
            } else {
                rests_on.with(reading)
            }
        });
        Self {
            rests_on,
            removed_together: !breaks(all),
        }
    }
}

impl Failure {
    /// Gives the failure the highest of the `counts` of its kind while it
    /// lasted. One of them can be higher than it says, and then so can the
    /// highest. The final stretch of a kind in `held` holds the moment it
    /// ends at, where a failure can begin.
    pub(super) fn take_highest_count(&mut self, counts: &[CountStretch], held: &[CountKind]) {
        let kind = match (self.limit, self.kind) {
            (Limit::SceneChanges | Limit::MovingFlashes, _) => return,
            (_, FlashKind::Luminance) => CountKind::Luminance,
            (_, FlashKind::Red) => CountKind::Red,
        };
        let (start, end) = (self.start.timestamp.pts, self.end.timestamp.pts);
        let held = held
            .contains(&kind)
            .then(|| counts.iter().rposition(|stretch| stretch.kind == kind))
            .flatten();
        let mut during = counts
            .iter()
            .enumerate()
            .filter(|&(index, stretch)| {
                stretch.kind == kind
                    && stretch.start.pts <= end
                    && (stretch.end.pts > start
                        || stretch.start.pts == start
                        || (held == Some(index) && stretch.end.pts == start))
            })
            .map(|(_, stretch)| stretch)
            .peekable();
        if during.peek().is_none() {
            return;
        }
        let (highest, lower_bound) = during.fold((0, false), |(highest, lower_bound), stretch| {
            (
                stretch.count.max(highest),
                stretch.lower_bound | lower_bound,
            )
        });
        if highest >= self.transitions {
            self.transitions = highest;
            self.transitions_lower_bound = lower_bound;
        }
    }

    #[expect(
        clippy::large_types_passed_by_value,
        reason = "its parts move into the failure it returns"
    )]
    pub(super) fn with_synchronized_area(mut self, sampled: Option<Self>) -> Self {
        self.synchronized_red = true;
        if let Some(other) = sampled {
            self.red_transition = other.red_transition;
            let measure = |failure: Self| OverTheLimit {
                area_pixels: failure.area_pixels,
                bounds: failure.bounds,
                window: failure.window,
            };
            let both = measure(self).combine(measure(other));
            self.area_pixels = both.area_pixels;
            self.bounds = both.bounds;
            self.window = both.window;
            self.at_start = self.at_start.and(other.at_start);
            self.lenient = self.lenient.and(other.lenient);
        } else {
            self.red_transition = Some(RedTransition::GradualOnly);
        }
        self
    }

    /// The kind of finding the failure is.
    #[must_use]
    pub fn findings(&self) -> Findings {
        match (self.limit, self.kind) {
            (Limit::SceneChanges, _) => Findings::SCENE_CHANGES,
            (_, FlashKind::Luminance) => Findings::LUMINANCE_FLASHES,
            (_, FlashKind::Red) => Findings::RED_FLASHES,
        }
    }

    /// The interpretations the failure names besides those its rule set
    /// relies on for every failure: that motion counts as flashing, when
    /// enough of its transitions are balanced, as
    /// [`BalancedTransitions::name_the_interpretation`] decides. The failure
    /// does not rest on it. Whether the video would pass under a reading
    /// without motion is not known.
    pub fn interpretations(&self) -> impl Iterator<Item = Interpretation> + use<> {
        self.balanced_transitions
            .filter(|balanced| balanced.name_the_interpretation())
            .map(|_| MOTION_COUNTS_AS_FLASHING)
            .into_iter()
    }

    /// Takes in `other`, a failure of the same limit under another reading
    /// of the same flashes, whose frames begin no earlier and overlap or
    /// follow the span's: the span then holds the frames of both. Its
    /// balanced transitions are left to the caller, which knows the failures
    /// joined before.
    pub(super) fn join(&mut self, other: Self) {
        let later =
            |one: FrameTime, other: FrameTime| if other.frame > one.frame { other } else { one };
        let earlier =
            |one: FrameTime, other: FrameTime| if other.frame < one.frame { other } else { one };
        if self.limit == Limit::MovingFlashes {
            // The lowest limit broken, as within one span.
            self.transitions = self.transitions.min(other.transitions);
        }
        let limit = match (self.limit, other.limit) {
            (
                Limit::RelaxedDuration { since, until },
                Limit::RelaxedDuration {
                    since: other_since,
                    until: other_until,
                },
            ) => Limit::RelaxedDuration {
                since: earlier(since, other_since),
                until: later(until, other_until),
            },
            (limit, _) => limit,
        };
        // If both red tests fail together, prefer a measured pair. Either
        // test can show that sampled changes also broke the limit.
        if self.start == other.start
            && matches!(
                (self.red_transition, other.red_transition),
                (_, Some(RedTransition::Measured { .. }))
                    | (
                        Some(RedTransition::GradualOnly),
                        Some(RedTransition::NoCommonPair)
                    )
            )
        {
            self.red_transition = other.red_transition;
        }
        let end = later(self.end, other.end);
        if other.start.frame == self.start.frame {
            self.at_start = self.at_start.and(other.at_start);
        }
        self.extend_by(other);
        self.end = end;
        self.limit = limit;
    }

    /// Makes the span one frame longer, by what `newest` holds for that
    /// frame.
    pub(super) fn extend_by(&mut self, newest: Self) {
        self.synchronized_red |= newest.synchronized_red;
        self.lenient = self.lenient.and(newest.lenient);
        self.end = newest.end;
        self.limit = newest.limit;
        self.bounds = self.bounds.union(newest.bounds);
        self.balanced_transitions =
            BalancedTransitions::sum(self.balanced_transitions, newest.balanced_transitions);
        // Compare shares of the fields before their sides round up to
        // whole pixels. Keep the window that held the larger share.
        let larger = if self.window.is_some() && newest.window.is_some() {
            u128::from(newest.area_pixels) * u128::from(self.region_pixels)
                > u128::from(self.area_pixels) * u128::from(newest.region_pixels)
        } else {
            newest.area_pixels > self.area_pixels
        };
        if larger {
            self.area_pixels = newest.area_pixels;
            self.region_pixels = newest.region_pixels;
            self.window = newest.window;
        }
    }
}

/// What a warning is about.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarningKind {
    /// Flashing above the flash limit that the rule set does not fail,
    /// because it stayed within every limit of the relaxed tier.
    RelaxedTier,
    /// Frames near the limit that fill at least 80% of a five-second span.
    /// The text names flashing for more than five seconds as a possible risk
    /// without a limit.
    ExtendedFlashing,
    /// A possible flash on an object that moves: the lit area of the frame
    /// goes back and forth by more than the area limit, more often than the
    /// flash limit allows, and too few pixels see enough of it for the
    /// verdict.
    MovingFlash,
    /// Flashing above the flash limit on an area within the area limit, a
    /// share of the frame, that covers more than 0.006 sr of the view at the
    /// viewing condition.
    LargeInView,
}

/// One span of frames with a finding that does not change the verdict. It is
/// unbroken but for [`WarningKind::LargeInView`], which goes on over frames
/// without a finding for up to a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Warning {
    /// What the warning is about.
    pub kind: WarningKind,
    /// The clause of the standard the warning rests on.
    pub clause: &'static str,
    /// The first frame of the span.
    pub start: FrameTime,
    /// The last frame of the span.
    pub end: FrameTime,
    /// The largest flash area of the span, in pixels. For
    /// [`WarningKind::MovingFlash`], the largest change of the lit area,
    /// estimated from a sample of the pixels.
    pub area_pixels: u64,
    /// The pixels of the region the area limit is a share of: the whole
    /// frame.
    pub region_pixels: u64,
    /// The smallest rectangle around the flash area of every frame of the
    /// span.
    pub bounds: Bounds,
}

impl Warning {
    /// Takes in the area of `other`, a warning of the same kind whose frames
    /// this one covers too. For flashes that are large in the view, the clause
    /// is that of the larger area.
    pub(super) fn take_area(&mut self, other: &Self) {
        if self.kind == WarningKind::LargeInView && other.area_pixels > self.area_pixels {
            self.clause = other.clause;
        }
        self.area_pixels = self.area_pixels.max(other.area_pixels);
        self.bounds = self.bounds.union(other.bounds);
    }
}

/// What a whole-video count measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountKind {
    /// Area-qualified luminance transitions.
    Luminance,
    /// Area-qualified red transitions.
    Red,
    /// Admitted scene changes.
    SceneChange,
}

/// A nonzero count over consecutive analysed frames. The end is exclusive
/// when later than the start. Equal endpoints record a sample without a
/// known display duration, including a frame at a requested range's end.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CountStretch {
    /// What was counted.
    pub kind: CountKind,
    /// The first frame with this count.
    pub start: Timestamp,
    /// The next frame's start, or the stated video end. Without a stated
    /// end, the final stretch ends at the last frame's start. A time range
    /// clips it to its end, rounded up to a frame-time-base tick.
    pub end: Timestamp,
    /// Runs in the trailing second supported by the required area.
    pub count: u32,
    /// Whether the real count can be higher than this one.
    pub lower_bound: bool,
}

/// Where in the frame the transitions lie that a rule set counted, added up
/// over the reported frames. A transition is one of a pixel, and the
/// transitions of a pixel that go on in one direction count once, as they do
/// against the flash limit. The map says nothing about the limits: a part of
/// the frame can hold many transitions that never came with enough others at
/// the same time to fail. See
/// `docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FlashMap {
    /// The side of a cell in pixels. The cells are square, and those of the
    /// last column and the last row are cut off at the edge of the frame.
    pub cell_pixels: u32,
    /// The cells in a row.
    pub columns: u32,
    /// The rows of cells.
    pub rows: u32,
    /// The luminance transitions of the pixels of each cell, row by row from
    /// the top left.
    pub luminance: Vec<u64>,
    /// The red transitions of the pixels of each cell, in the same order.
    pub red: Vec<u64>,
}

impl FlashMap {
    /// Takes in the map of another reading of the same frames: each cell
    /// holds the larger number of the two.
    pub(super) fn join(&mut self, other: &Self) {
        for (cells, others) in [
            (&mut self.luminance, &other.luminance),
            (&mut self.red, &other.red),
        ] {
            for (cell, &other) in cells.iter_mut().zip(others) {
                *cell = (*cell).max(other);
            }
        }
    }

    /// Whether some cell holds a transition.
    pub(super) fn has_transitions(&self) -> bool {
        self.luminance
            .iter()
            .chain(&self.red)
            .any(|&count| count > 0)
    }
}

/// How close the flash area of one kind of flash came to the area limit
/// while it stayed within it: the most pixels of one frame with more
/// transitions in the trailing second than the flash limit allows, see
/// `docs/adr/0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LargestFlashArea {
    /// The kind of flash.
    pub kind: FlashKind,
    /// The first frame that reached the area.
    pub at: FrameTime,
    /// The pixels over the transition limit at that frame.
    pub area_pixels: u64,
    /// The pixels of the region the area limit is a share of: the whole
    /// frame.
    pub region_pixels: u64,
}

/// The result of one rule set.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RuleSetResult {
    /// The rule set, with its limits and its analysis version.
    pub rule_set: RuleSet,
    /// Fail when the result holds any failure or pattern failure, else pass.
    pub verdict: Verdict,
    /// The verdict with the lenient readings seizurecheck evaluates for the rule
    /// set, of the interpretations the verdict relied on, read together: Pass
    /// when each failure and pattern failure is gone then. Readings seizurecheck
    /// does not evaluate stay as applied, so a pass here is a pass under the
    /// evaluated readings only,
    /// see `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    pub verdict_under_lenient_readings: Verdict,
    /// The flash and scene change failures in the order they began. Where
    /// several begin at the same frame, the flash limit of luminance flashes
    /// comes first, then the limits of a relaxed tier in the order flashes,
    /// strength, duration, then red flashes, then scene changes, then the
    /// flashes that move, luminance flashes before red flashes.
    pub failures: Vec<Failure>,
    /// Whether flashes that move ([`Limit::MovingFlashes`]) broke the limit during a failure of
    /// `failures` and reach outside its bounds, so that they can be other flashes. `failures`
    /// leaves them out. They rest on none of the readings such a failure can rest on but the one
    /// for flashes that move, see
    /// `docs/adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md`.
    pub moving_flashes_elsewhere: bool,
    /// Nonzero, area-qualified transition and scene-change counts throughout
    /// the reported frames, including passing frames.
    pub transition_counts: Vec<CountStretch>,
    /// The largest flash area of luminance flashes, then of red flashes, of
    /// each kind that has one and whose area stayed within the area limit
    /// throughout. A kind with a failure has none here, because its failures
    /// give their areas. No luminance flash has one, also not at another time,
    /// where one used a relaxed tier in a reported frame. A scene change
    /// failure gives no flash area, so the area of luminance flashes stays
    /// beside it. `None` for a rule set that does not measure it, because it
    /// measures its area limit in a window or spends it on each transition.
    pub largest_flash_areas: Option<Vec<LargestFlashArea>>,
    /// The warnings of the flash check in the order they began. A warning
    /// never changes the verdict.
    pub warnings: Vec<Warning>,
    /// The failures and warnings of the pattern check, or `None` when the
    /// rule set's text has no pattern rule.
    pub pattern: Option<PatternResult>,
    /// The photometric model the verdict measured the video with. The
    /// content's transfer function and the rule set's display for SDR video
    /// decide it.
    pub photometric_model: PhotometricModel,
    /// The rule set's numbers the verdict measured the video with: those
    /// for HDR content on PQ and HLG content, unless the rule set holds
    /// content that stays at or below a level of light to those for SDR
    /// content, see [`RuleSet::hdr_numbers_above_cd_m2`].
    pub numbers: Numbers,
    /// The interpretations this verdict relied on.
    pub interpretations: Vec<Interpretation>,
    /// The window the area limit was measured in, in pixels of the frame,
    /// under the viewing condition of the analysis. `None` for a rule set
    /// that measures the whole frame.
    pub window: Option<Window>,
    /// The other windows the area limit was measured in on a stated screen,
    /// in pixels of the frame: the rectangles 10 degrees high with the area
    /// of a 10 degree circle that the rule set also takes for its field, see
    /// `docs/adr/0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md`,
    /// and for a range of distances every window from the farthest one. A
    /// failure was measured in [`Self::window`] or in one of these. Empty
    /// without a stated screen.
    pub other_windows: Vec<Window>,
    /// Where the transitions the rule set counted lie, each cell with the
    /// most of any reading the result rests on. `None` when no transition was
    /// counted, and unless the analysis was asked for it, see
    /// [`AnalyzerOptions::flash_maps`](super::AnalyzerOptions::flash_maps).
    pub flash_map: Option<FlashMap>,
}

/// What the analysis found, per rule set.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Analysis {
    /// The size, bit depth and colour description the video was measured
    /// with.
    pub format: FrameFormat,
    /// The number of frames analysed.
    pub frames: u64,
    /// The viewing condition the windows of the area limits were sized for.
    pub viewing_condition: ViewingCondition,
    /// One result per selected rule set, in the order they were selected.
    pub results: Vec<RuleSetResult>,
}

impl RuleSetResult {
    /// The interpretations of the rule set whose lenient reading alone
    /// removes the finding with the outcome `lenient`.
    pub fn rests_on(
        &self,
        lenient: LenientOutcome,
    ) -> impl Iterator<Item = &'static Interpretation> + use<> {
        self.rule_set
            .evaluated()
            .filter(move |&(_, reading)| lenient.rests_on.contains(reading))
            .map(|(interpretation, _)| interpretation)
    }

    /// The interpretations the verdict relied on that can decide a finding
    /// of `kind` and whose lenient reading seizurecheck evaluates.
    pub fn evaluated_for(&self, kind: Findings) -> impl Iterator<Item = &Interpretation> {
        self.relied_on_for(kind).filter(|interpretation| {
            matches!(
                self.rule_set.lenient_of(interpretation),
                Lenient::Evaluated(_)
            )
        })
    }

    /// The interpretations the verdict relied on that can decide a finding
    /// of `kind` and have a lenient reading that seizurecheck does not evaluate,
    /// because it needs a second stage.
    pub fn not_evaluated_for(&self, kind: Findings) -> impl Iterator<Item = &Interpretation> {
        self.relied_on_for(kind).filter(|interpretation| {
            matches!(
                self.rule_set.lenient_of(interpretation),
                Lenient::NeedsASecondStage(_)
            )
        })
    }

    /// A single red transition in the flash area restores the ordinary luminance
    /// limit (ADR 0407). How the rule detects red can decide that failure even
    /// when the red count stays below its own limit.
    fn flash_readings(
        &self,
        failure: &Failure,
    ) -> impl Iterator<Item = (&Interpretation, Lenient)> {
        let denied = self.rule_set.relaxed_tier.is_some()
            && failure.kind == FlashKind::Luminance
            && failure.limit == Limit::Flashes;
        let kind = failure.findings();
        self.interpretations.iter().filter_map(move |reading| {
            let lenient = self.rule_set.lenient_of(reading);
            let detects_red = reading.applies_to.contains(Findings::RED_FLASHES)
                && matches!(
                    lenient,
                    Lenient::Evaluated(LenientReading::RedShareInOwnPrimariesAlone)
                        | Lenient::NeedsASecondStage(Stage::TransitionDetection)
                );
            (reading.applies_to.contains(kind) || (denied && detects_red))
                .then_some((reading, lenient))
        })
    }

    /// The readings evaluated on the evidence for this failure. Synchronized
    /// red has its own entry for the unevaluated leading-edge allowance.
    pub fn evaluated_for_flash(&self, failure: &Failure) -> impl Iterator<Item = &Interpretation> {
        let synchronized = failure.synchronized_red;
        let moving = failure.limit == Limit::MovingFlashes;
        self.flash_readings(failure)
            .filter_map(move |(reading, lenient)| {
                let Lenient::Evaluated(choice) = lenient else {
                    return None;
                };
                let evaluated = match choice {
                    LenientReading::EachPixelAlone => true,
                    LenientReading::LeadingEdgesApart { .. }
                    | LenientReading::LeadingEdgesFramesApart { .. } => !synchronized && !moving,
                    _ => !moving,
                };
                evaluated.then_some(reading)
            })
    }

    /// The readings requiring an additional analysis for this failure.
    pub fn not_evaluated_for_flash(
        &self,
        failure: &Failure,
    ) -> impl Iterator<Item = &Interpretation> {
        let synchronized = failure.synchronized_red;
        // The other readings are read on the counts of single pixels, which
        // did not find a flash that moves.
        let moving = failure.limit == Limit::MovingFlashes;
        self.flash_readings(failure)
            .filter_map(move |(reading, lenient)| {
                let open = match lenient {
                    Lenient::NeedsASecondStage(_) => true,
                    Lenient::Evaluated(choice) => {
                        moving && choice != LenientReading::EachPixelAlone
                    }
                    Lenient::AppliedIsLenient | Lenient::NoLenientReading => false,
                };
                open.then_some(reading)
            })
            .filter(move |reading| {
                if synchronized || moving {
                    !reading.is_sampled_flash_area()
                } else {
                    reading.id != crate::rule_set::SYNCHRONIZED_RED_PACING.id
                }
            })
    }

    /// The interpretations the verdict relied on that can decide a finding
    /// of `kind`.
    fn relied_on_for(&self, kind: Findings) -> impl Iterator<Item = &Interpretation> {
        self.interpretations
            .iter()
            .filter(move |interpretation| interpretation.applies_to.contains(kind))
    }
}

impl Analysis {
    /// The result of the rule set `id`, when it was selected.
    #[must_use]
    pub fn result(&self, id: RuleSetId) -> Option<&RuleSetResult> {
        self.results.iter().find(|result| result.rule_set.id == id)
    }
}

/// How many stages an analysis runs per frame. Rule sets with equal limits
/// share a stage, so the numbers say how much work the selection costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Stages {
    /// Photometry runs once per photometric model.
    pub luminance: usize,
    /// Detection of luminance transitions runs once per photometric model,
    /// critical difference and lookback.
    pub detection: usize,
    /// Counting of luminance transitions runs once per detection stage,
    /// transition limit, ring size, merge interval and admission rule.
    pub counting: usize,
    /// Detection of red transitions runs once per photometric model, red
    /// test, chromaticity distance, lookback and reading of a red
    /// transition: the sampled one, or one of the gradual ones.
    pub red_detection: usize,
    /// Counting of red transitions runs once per red detection stage,
    /// transition limit, ring size, merge interval and admission rule.
    pub red_counting: usize,
}

/// Why a video can't be analysed. The message leaves out the cause when
/// [`source`](core::error::Error::source) gives it, see
/// `docs/adr/0581-an-error-leaves-its-cause-to-source.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AnalysisError {
    /// The format has no pixels, or more than this platform can address.
    Format(FrameError),
    /// Cinema-white P3 with HLG has no adopted display rendering model.
    HlgWithCinemaWhite,
    /// The format has 2^32 pixels or more, and a selected rule set measures
    /// windows, whose pixels are counted in 32 bits.
    TooManyPixels,
    /// A selected rule set has a relaxed tier or a rule for scene changes
    /// together with an area limit in a window or an admission rule. The
    /// analysis measures a tier and scene changes on the whole frame, from
    /// every transition.
    TierOrSceneChangesNotOnTheWholeFrame(RuleSetId),
    /// A frame's size, bit depth, colour description or field order differs
    /// from the format the analysis was started with.
    FormatChanged {
        /// The position of the refused frame, counted from 0. The message
        /// counts from 1: it names the first frame "frame 1".
        frame: u64,
    },
    /// A frame's time base differs from the first frame's.
    TimeBaseChanged {
        /// The position of the refused frame, counted from 0. The message
        /// counts from 1: it names the first frame "frame 1".
        frame: u64,
    },
    /// A frame's timestamp is not after the timestamp of the frame before.
    TimestampNotIncreasing {
        /// The position of the refused frame, counted from 0. The message
        /// counts from 1: it names the first frame "frame 1".
        frame: u64,
    },
    /// The video has more frames than the analysis can number.
    TooManyFrames,
    /// No frame was given. A video without frames gets no verdict.
    NoFrames,
    /// No frame of the video starts inside the time range the analysis was
    /// limited to.
    NoFrameInTheTimeRange,
    /// The system did not start the threads the analysis was asked to use.
    ThreadsNotStarted {
        /// Why, in the words of the operating system when it gave the reason.
        reason: String,
    },
    /// A frame was offered after the first pass's buffers were released.
    Pass1BuffersReleased,
}

impl AnalysisError {
    /// The threads did not start because of `reason`.
    pub(crate) fn threads_not_started(reason: impl fmt::Display) -> Self {
        Self::ThreadsNotStarted {
            reason: reason.to_string(),
        }
    }

    /// The clock refused the time of the frame at position `frame` with
    /// `error`.
    pub(crate) fn from_clock(error: ClockError, frame: u64) -> Self {
        match error {
            ClockError::TimeBaseChanged => Self::TimeBaseChanged { frame },
            ClockError::NotIncreasing => Self::TimestampNotIncreasing { frame },
            ClockError::TooManyFrames => Self::TooManyFrames,
        }
    }

    /// Whether the error is about the video, so that the same analysis fails the same way on every
    /// machine. `false` for an error about what the caller asked for or about the system, which says
    /// nothing about the video.
    ///
    /// The match names every variant, so a new one does not compile until it is sorted here. Why:
    /// `docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md`.
    #[must_use]
    pub fn is_about_the_content(&self) -> bool {
        match self {
            Self::Format(_)
            | Self::HlgWithCinemaWhite
            | Self::TooManyPixels
            | Self::FormatChanged { .. }
            | Self::TimeBaseChanged { .. }
            | Self::TimestampNotIncreasing { .. }
            | Self::TooManyFrames
            | Self::NoFrames => true,
            Self::TierOrSceneChangesNotOnTheWholeFrame(_)
            | Self::NoFrameInTheTimeRange
            | Self::ThreadsNotStarted { .. }
            | Self::Pass1BuffersReleased => false,
        }
    }
}

impl fmt::Display for AnalysisError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(_) => formatter.write_str("the format can't be analysed"),
            Self::HlgWithCinemaWhite => formatter.write_str(
                "cannot analyse colour combination \"smpte431/arib-std-b67\": a supported display model is required",
            ),
            Self::TooManyPixels => write!(
                formatter,
                "the frame has more than {} pixels, the most a rule set that measures windows can count",
                u32::MAX
            ),
            Self::TierOrSceneChangesNotOnTheWholeFrame(rule_set) => write!(
                formatter,
                "the rule set {} has a relaxed tier or a rule for scene changes together with an area limit in a window or an admission rule, which the analysis can't combine",
                rule_set.as_str()
            ),
            Self::FormatChanged { frame } => write!(
                formatter,
                "frame {} has another size, bit depth, colour description or field order than the video started with",
                frame + 1
            ),
            Self::TimeBaseChanged { frame } => write!(
                formatter,
                "frame {} has another time base than the first frame",
                frame + 1
            ),
            Self::TimestampNotIncreasing { frame } => write!(
                formatter,
                "the timestamp of frame {} is not after the timestamp of the frame before it",
                frame + 1
            ),
            Self::TooManyFrames => write!(
                formatter,
                "the video has more than {} frames",
                crate::flash::clock::LAST_FRAME_NUMBER
            ),
            Self::NoFrames => formatter
                .write_str("the video has no frames, so there is nothing to give a verdict on"),
            Self::NoFrameInTheTimeRange => formatter.write_str(
                "no frame of the video starts inside the time range, so there is nothing to give a verdict on",
            ),
            Self::ThreadsNotStarted { reason } => write!(
                formatter,
                "the system did not start the threads for the analysis: {reason}"
            ),
            Self::Pass1BuffersReleased => formatter.write_str(
                "frames cannot be offered after the first pass's buffers were released",
            ),
        }
    }
}

impl core::error::Error for AnalysisError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Format(error) => Some(error),
            _ => None,
        }
    }
}
