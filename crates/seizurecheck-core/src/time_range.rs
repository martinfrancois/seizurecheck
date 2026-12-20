//! A time range: the part of a video an analysis reports on, and the
//! margins of video it reads around that part.
//!
//! A window of a rule set that ends inside the range reaches back before
//! it, each run in that window began against the pixel's last transition in
//! the counting window before the run, and the synchrony gate of the Trace
//! Center 2024 proposal decides a frame only once the frames just after it
//! have arrived. So the analysis reads a margin before the range and a
//! margin after it, and reports only what it finds on the frames of the
//! range itself. The margins come from the rule sets' own data, so a rule set
//! that looks further back widens them with no change here. Why it works
//! this way:
//! `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`
//! in the repository.

use core::cmp::Ordering;
use core::fmt;
use core::num::NonZeroU64;

use crate::analysis::AnalysisError;
use crate::frame::Timestamp;
use crate::pattern::MOTION_LOOKBACK;
use crate::rule_set::{Admission, COUNTING_WINDOW, Interval, LuminanceTransition, RuleSet};

/// A time from the first frame of a video, exact, as a fraction of seconds.
#[derive(Clone, Copy, Debug)]
pub struct Seconds {
    numerator: u64,
    denominator: NonZeroU64,
}

impl Seconds {
    /// The time 0, the first frame of a video.
    pub const ZERO: Self = Self {
        numerator: 0,
        denominator: NonZeroU64::MIN,
    };

    /// `numerator / denominator` seconds.
    #[must_use]
    pub const fn new(numerator: u64, denominator: NonZeroU64) -> Self {
        Self {
            numerator,
            denominator,
        }
    }

    /// The numerator of the seconds.
    #[must_use]
    pub const fn numerator(self) -> u64 {
        self.numerator
    }

    /// The denominator of the seconds.
    #[must_use]
    pub const fn denominator(self) -> NonZeroU64 {
        self.denominator
    }

    /// An interval as a time.
    ///
    /// # Panics
    ///
    /// Never: an interval's denominator is above 0.
    #[must_use]
    pub fn of_interval(interval: Interval) -> Self {
        Self {
            numerator: u64::from(interval.numerator()),
            denominator: NonZeroU64::new(u64::from(interval.denominator()))
                .expect("an interval has a denominator above 0"),
        }
    }

    /// The sum of two times, or `None` when it can't be written in 64 bits.
    #[must_use]
    pub fn checked_add(self, other: Self) -> Option<Self> {
        let denominator = u128::from(self.denominator.get()) * u128::from(other.denominator.get());
        let numerator = u128::from(self.numerator) * u128::from(other.denominator.get())
            + u128::from(other.numerator) * u128::from(self.denominator.get());
        let divisor = gcd(numerator, denominator);
        Some(Self {
            numerator: u64::try_from(numerator / divisor).ok()?,
            denominator: NonZeroU64::new(u64::try_from(denominator / divisor).ok()?)?,
        })
    }

    /// `self` less `other`, or `None` when `other` is the later time.
    #[must_use]
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        let denominator = u128::from(self.denominator.get()) * u128::from(other.denominator.get());
        let numerator = (u128::from(self.numerator) * u128::from(other.denominator.get()))
            .checked_sub(u128::from(other.numerator) * u128::from(self.denominator.get()))?;
        let divisor = gcd(numerator, denominator);
        Some(Self {
            numerator: u64::try_from(numerator / divisor).ok()?,
            denominator: NonZeroU64::new(u64::try_from(denominator / divisor).ok()?)?,
        })
    }
}

/// The greatest common divisor, for keeping a sum of fractions small.
fn gcd(mut one: u128, mut other: u128) -> u128 {
    while other != 0 {
        (one, other) = (other, one % other);
    }
    one.max(1)
}

impl PartialEq for Seconds {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Seconds {}

impl PartialOrd for Seconds {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Seconds {
    /// Compares exactly, so that 1/2 s and 2/4 s are the same time.
    fn cmp(&self, other: &Self) -> Ordering {
        (u128::from(self.numerator) * u128::from(other.denominator.get()))
            .cmp(&(u128::from(other.numerator) * u128::from(self.denominator.get())))
    }
}

/// The part of a video an analysis reports on: the frames whose time, from
/// the first frame of the video, is at least `from` and at most `to`, or
/// before `to` for a range [without its end](Self::without_its_end). A range
/// without `to` goes on to the end of the video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeRange {
    from: Seconds,
    to: Option<Seconds>,
    /// Whether a frame shown at `to` lies after the range.
    open_end: bool,
}

/// Why a time range can't be analysed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeRangeError {
    /// The range ends where it starts.
    Empty,
    /// The range ends before it starts.
    Reversed,
}

impl fmt::Display for TimeRangeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "the time range ends where it starts, so it holds no time",
            Self::Reversed => "the time range ends before it starts",
        })
    }
}

impl core::error::Error for TimeRangeError {}

impl TimeRange {
    /// The range from `from` to `to`, or to the end of the video when `to`
    /// is `None`.
    ///
    /// # Errors
    ///
    /// [`TimeRangeError::Empty`] when `to` equals `from`,
    /// [`TimeRangeError::Reversed`] when it is earlier.
    pub fn new(from: Seconds, to: Option<Seconds>) -> Result<Self, TimeRangeError> {
        match to.map(|to| to.cmp(&from)) {
            Some(Ordering::Equal) => Err(TimeRangeError::Empty),
            Some(Ordering::Less) => Err(TimeRangeError::Reversed),
            _ => Ok(Self {
                from,
                to,
                open_end: false,
            }),
        }
    }

    /// Where the range starts.
    #[must_use]
    pub const fn from(self) -> Seconds {
        self.from
    }

    /// Where the range ends, or `None` at the end of the video.
    #[must_use]
    pub const fn to(self) -> Option<Seconds> {
        self.to
    }

    /// The same range without the moment `to` itself: a frame shown at `to`
    /// lies after it. A range that ends where the next frame's times begin
    /// leaves that frame out.
    #[must_use]
    pub const fn without_its_end(self) -> Self {
        Self {
            open_end: true,
            ..self
        }
    }

    /// Whether a frame shown at `time` is in the range.
    #[must_use]
    pub fn holds(self, time: Seconds) -> bool {
        time >= self.from
            && self
                .to
                .is_none_or(|to| if self.open_end { time < to } else { time <= to })
    }
}

/// What an analysis of a time range reads besides the range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Margins {
    /// Read from the first input frame to retain turning points of unlimited age.
    /// When true, this takes precedence over `before`.
    pub from_start: bool,
    /// The analysis starts with the frame on screen this long before the
    /// range starts.
    pub before: Seconds,
    /// The analysis reads every frame up to this long after the range ends.
    pub after: Seconds,
}

impl Margins {
    /// The margins `rule_sets` need, so that every window a frame of the
    /// range looks back over, and every frame its decision waits for, is
    /// read. Transitions between turning points need turning points of
    /// unlimited age, so a rule set that counts them, luminance or red, sets
    /// `from_start`, which overrides the finite span below.
    ///
    /// Before the range, what a counted frame looks back over: the counting
    /// window, plus one more counting window, over which a transition at the
    /// start of the first looked back for the pixel's last transition to
    /// tell whether it starts a run, plus every interval the transitions at
    /// the start of that second window looked back over in turn (the
    /// lookback, the merge interval and the synchrony interval). With less
    /// than the two counting windows a range counts a run where the whole
    /// video continues one. For a rule set with a relaxed tier, add the
    /// longest the tier allows flashing and one more counting window, which
    /// is how long flashing can take to reach the tier. For a rule set that
    /// names extended flashing, at least the span its warning looks back
    /// over plus what each counted frame of that span looks back over. For a
    /// rule set with a pattern rule, at least the time on screen plus the
    /// longest finite retention of its motion evidence. An earlier opposing
    /// observation has no fixed age bound, so this does not promise whole-video
    /// equivalence for patterns at range boundaries. After the range, the synchrony
    /// interval is the only span an analysis waits for before deciding a frame.
    ///
    /// # Panics
    ///
    /// When the margins don't fit in 64 bits, which takes intervals of
    /// billions of seconds.
    #[must_use]
    pub fn for_rule_sets(rule_sets: &[RuleSet]) -> Self {
        let sum = |from: Seconds, parts: &[Option<Interval>]| {
            parts
                .iter()
                .flatten()
                .map(|&interval| Seconds::of_interval(interval))
                .try_fold(from, Seconds::checked_add)
                .expect("a few seconds fit in 64 bits")
        };
        let mut before = Seconds::ZERO;
        let mut after = Seconds::ZERO;
        for rule_set in rule_sets {
            let rule = &rule_set.luminance_flash;
            let synchrony = synchrony_interval(rule_set);
            let counted_frame = sum(
                Seconds::ZERO,
                &[
                    Some(COUNTING_WINDOW),
                    Some(COUNTING_WINDOW),
                    Some(rule.lookback),
                    rule.merge_interval,
                    synchrony,
                ],
            );
            let tier = rule_set.relaxed_tier.map(|tier| tier.longest);
            before = before.max(sum(counted_frame, &[tier, tier.map(|_| COUNTING_WINDOW)]));
            if let Some(extended) = rule_set.extended_flashing {
                before = before.max(sum(counted_frame, &[Some(extended.span)]));
            }
            if let Some(pattern) = rule_set.pattern {
                before = before.max(sum(
                    Seconds::ZERO,
                    &[Some(pattern.time_on_screen), Some(MOTION_LOOKBACK)],
                ));
            }
            after = after.max(sum(Seconds::ZERO, &[synchrony]));
        }
        Self {
            from_start: rule_sets.iter().any(|rule_set| {
                rule_set.luminance_flash.luminance_transition != LuminanceTransition::WithinLookback
                    || rule_set.red_flash.single_channel_extrema
                    || rule_set.red_flash.red_share_extrema
                    || rule_set.scene_change.is_some_and(|scene| {
                        scene.luminance_transition != LuminanceTransition::WithinLookback
                    })
            }),
            before,
            after,
        }
    }
}

/// The synchrony interval of a rule set's admission rule, when it has one.
fn synchrony_interval(rule_set: &RuleSet) -> Option<Interval> {
    match rule_set.luminance_flash.admission {
        Admission::All | Admission::FinePattern(_) => None,
        Admission::SynchronyGate(within) => Some(within),
    }
}

/// Where a frame lies against a time range and its margins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// Before the margin: decoded, never analysed.
    Before,
    /// Analysed. `reported` when it is in the range itself.
    Analysed { reported: bool },
    /// After the margin: neither this frame nor any later one is analysed.
    After,
}

/// A time range, its margins and the first frame of the video, which is
/// time 0.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub(crate) range: TimeRange,
    margins: Margins,
    first: Option<Timestamp>,
}

impl Limits {
    pub(crate) fn new(range: TimeRange, margins: Margins) -> Self {
        Self {
            range,
            margins,
            first: None,
        }
    }

    /// The time of the frame at `position` with `timestamp`, from the first
    /// frame. The first call names the first frame.
    ///
    /// # Errors
    ///
    /// When the time base differs from the first frame's, or the frame is
    /// shown before it.
    pub(crate) fn time_of(
        &mut self,
        timestamp: Timestamp,
        position: u64,
    ) -> Result<Seconds, AnalysisError> {
        let first = *self.first.get_or_insert(timestamp);
        let time_base = timestamp.time_base;
        if time_base != first.time_base {
            return Err(AnalysisError::TimeBaseChanged { frame: position });
        }
        timestamp
            .pts
            .checked_sub(first.pts)
            .and_then(|ticks| u64::try_from(ticks).ok())
            .and_then(|ticks| ticks.checked_mul(u64::from(time_base.numerator())))
            .and_then(|numerator| {
                Some(Seconds::new(
                    numerator,
                    NonZeroU64::new(u64::from(time_base.denominator()))?,
                ))
            })
            .ok_or(AnalysisError::TimestampNotIncreasing { frame: position })
    }

    /// Where the margin after the range ends, in the first frame's time base,
    /// rounded up to a whole tick: the end of a video that holds only the
    /// frames read. `None` for a range without an end, before the first
    /// frame, or when the end can't be written in 64 bits.
    pub(crate) fn end_of_margin(&self) -> Option<Timestamp> {
        self.timestamp_at(self.range.to?.checked_add(self.margins.after)?)
    }

    /// The reported range's end, rounded up to a tick of the frame time base.
    pub(crate) fn end_of_range(&self) -> Option<Timestamp> {
        self.timestamp_at(self.range.to?)
    }

    fn timestamp_at(&self, end: Seconds) -> Option<Timestamp> {
        let first = self.first?;
        let time_base = first.time_base;
        // The end is n / d seconds, which is n * den / (d * num) ticks of num / den seconds.
        let numerator = u128::from(end.numerator) * u128::from(time_base.denominator());
        let denominator = u128::from(end.denominator.get()) * u128::from(time_base.numerator());
        let ticks = i64::try_from(numerator.div_ceil(denominator)).ok()?;
        Some(Timestamp {
            pts: first.pts.checked_add(ticks)?,
            time_base,
        })
    }

    /// Where the frame shown at `time`, followed by a frame shown at `next`,
    /// lies. The analysis starts with the frame on screen when the margin
    /// before begins: the frame is skipped only when the next one is shown
    /// by then.
    pub(crate) fn place(&self, time: Seconds, next: Option<Seconds>) -> Place {
        if !self.margins.from_start
            && let Some(next) = next
            && self
                .range
                .from
                .checked_sub(self.margins.before)
                .is_some_and(|start| next <= start)
        {
            return Place::Before;
        }
        if let Some(to) = self.range.to
            && to
                .checked_add(self.margins.after)
                .is_some_and(|end| time > end)
        {
            return Place::After;
        }
        Place::Analysed {
            reported: self.range.holds(time),
        }
    }
}
