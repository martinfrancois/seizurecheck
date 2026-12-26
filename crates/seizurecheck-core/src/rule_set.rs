//! Rule sets: the limits seizurecheck checks a video against for one standard, as
//! data.
//!
//! A rule set holds numbers and names and no code path of its own. The
//! analysis reads the numbers, so a new edition of a standard is a new
//! constant here plus its tests. Each number lives in one named constant in
//! the module of its standard, with the clause it comes from.
//! `docs/adr/0054-one-pass-core-with-rule-sets-as-data.md` in the repository
//! says why.

// These numbers and comparisons decide verdicts.
#![deny(clippy::float_arithmetic)]

mod interpretation;
mod iso_9241_391;
mod itu_r_bt1702;
mod nhk_jba;
mod ofcom_annex_1;
mod trace_2024;
mod wcag_2_3_1;

use core::fmt;

use crate::colour::Transfer;
use crate::photometry::{
    ExactChromaticity, LUMINANCE_UNITS_PER_CD_M2, SdrVideoDisplay, SquaredDistance, wide_product,
};
use crate::viewing_condition::{StatedField, ViewingCondition};

pub(crate) use interpretation::MOTION_COUNTS_AS_FLASHING;
pub use interpretation::{
    EvidenceNote, Findings, Interpretation, Lenient, LenientReading, Readings, ReliedOn,
    SYNCHRONIZED_RED_PACING, Stage,
};
pub use iso_9241_391::ISO_9241_391;
pub(crate) use iso_9241_391::ISO_UNCOUNTED_RUNS;
pub use itu_r_bt1702::ITU_R_BT1702_3;
pub use nhk_jba::NHK_JBA_2020;
pub use ofcom_annex_1::OFCOM_ANNEX_1;
pub use trace_2024::TRACE_2024;
pub use wcag_2_3_1::WCAG_2_3_1;

/// Every rule set seizurecheck has, in the order of the audience that uses it most: web content
/// first, broadcasting last. The README's standards table lists them so, and every output takes
/// this order: the summary, the HTML and JSON reports and the list under `--help`. Why:
/// `docs/adr/0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md`.
pub const RULE_SETS: [RuleSet; 6] = [
    WCAG_2_3_1,
    TRACE_2024,
    ISO_9241_391,
    ITU_R_BT1702_3,
    OFCOM_ANNEX_1,
    NHK_JBA_2020,
];

/// A transition must reach the critical difference within 66 ms of the first
/// frame that shows the change, except for WCAG luminance. The number is the
/// qualifying transition duration of the Trace Center 2024 proposal, the only
/// published one, see
/// `docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md`.
pub const TRANSITION_LOOKBACK: Interval = Interval::milliseconds(66);

/// The span in which flashes are counted: "any one second" in ITU-R BT.1702-3
/// Annex 1 Guideline 1, "any one-second period" in Ofcom Annex 1 paragraph
/// 3.1.1 and in the WCAG 2.2 definition of the flash thresholds, one second
/// in ISO 9241-391:2016 5.2.1 c), a "one-second span" in the Trace
/// Center 2024 proposal, and one second in rules 1 and 2 of the NHK/JBA
/// guideline. A transition exactly one second after another is outside it,
/// and a run ends when a pixel's last transition has left it, see
/// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
pub const COUNTING_WINDOW: Interval = Interval::fraction(1, 1);

/// A flash is a pair of opposing transitions, in every rule set's text.
pub const TRANSITIONS_PER_FLASH: u32 = 2;

/// Which rule set a result belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum RuleSetId {
    /// ITU-R BT.1702.
    ItuRBt1702,
    /// Ofcom Guidance Notes, Section 2, Annex 1.
    OfcomAnnex1,
    /// ISO 9241-391:2016.
    Iso9241_391,
    /// WCAG Success Criterion 2.3.1, one rule set for WCAG 2.0, 2.1 and 2.2.
    Wcag2_3_1,
    /// The Trace Center 2024 proposal, which is not a standard.
    Trace2024,
    /// The guideline of NHK and the Japan Commercial Broadcasters
    /// Association on animation and similar visual techniques.
    NhkJba,
}

impl RuleSetId {
    /// The identifier the command line takes and the reports write. It names
    /// the document and the rule, and means the current edition, so a script
    /// that selects a rule set by it keeps working when the standard gets a
    /// newer edition. [`RuleSet::edition`] names the edition. Why:
    /// `docs/adr/0523-an-identifier-of-a-rule-set-names-the-document-and-the-rule.md`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ItuRBt1702 => "itu-r-bt1702",
            Self::OfcomAnnex1 => "ofcom",
            Self::Iso9241_391 => "iso-9241-391",
            Self::Wcag2_3_1 => "wcag-2-3-1",
            Self::Trace2024 => "trace",
            Self::NhkJba => "nhk-jba",
        }
    }

    /// Whether the rule set comes from a proposal rather than a published
    /// standard. A report says so wherever it names the rule set.
    #[must_use]
    pub const fn is_proposal(self) -> bool {
        match self {
            Self::ItuRBt1702
            | Self::OfcomAnnex1
            | Self::Iso9241_391
            | Self::Wcag2_3_1
            | Self::NhkJba => false,
            Self::Trace2024 => true,
        }
    }
}

/// A span of time as an exact fraction of a second.
///
/// Time comparisons use whole numbers only, so a frame can't move across the
/// edge of a span through rounding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interval {
    numerator: u32,
    denominator: u32,
}

impl Interval {
    /// `numerator / denominator` seconds.
    ///
    /// # Panics
    ///
    /// When `denominator` is 0. In a constant that is a compile error.
    #[must_use]
    pub const fn fraction(numerator: u32, denominator: u32) -> Self {
        assert!(denominator != 0, "an interval needs a denominator above 0");
        Self {
            numerator,
            denominator,
        }
    }

    /// A whole number of milliseconds.
    #[must_use]
    pub const fn milliseconds(milliseconds: u32) -> Self {
        Self::fraction(milliseconds, 1_000)
    }

    /// The numerator of the seconds.
    #[must_use]
    pub const fn numerator(self) -> u32 {
        self.numerator
    }

    /// The denominator of the seconds.
    #[must_use]
    pub const fn denominator(self) -> u32 {
        self.denominator
    }

    /// Whether this span is longer than `other`.
    pub(crate) fn is_longer_than(self, other: Self) -> bool {
        u64::from(self.numerator) * u64::from(other.denominator)
            > u64::from(other.numerator) * u64::from(self.denominator)
    }
}

/// A Michelson contrast, `(brighter - darker) / (brighter + darker)`, that
/// makes a change between two bright states a transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MichelsonContrast {
    /// The numerator of the contrast.
    pub numerator: u32,
    /// The denominator of the contrast.
    pub denominator: u32,
    /// Whether a contrast of exactly this value is a transition.
    pub comparison: Comparison,
}

impl MichelsonContrast {
    /// Whether the contrast between two luminances reaches this one.
    /// `brighter` must not be below `darker`. Two equal luminances have no
    /// contrast, so they reach none, black against black included.
    #[must_use]
    #[inline]
    pub fn is_reached(self, darker: u32, brighter: u32) -> bool {
        if brighter <= darker {
            return false;
        }
        let difference = u128::from(brighter - darker);
        let sum = u128::from(brighter) + u128::from(darker);
        self.comparison.is_broken(
            difference * u128::from(self.denominator),
            sum * u128::from(self.numerator),
        )
    }

    /// Whether any pair of luminances in this range reaches the contrast.
    fn possible_between(self, minimum: u32, maximum: u32) -> bool {
        self.is_reached(minimum, maximum)
    }
}

/// The least change between a darker and a brighter state that counts as a
/// transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CriticalDifference {
    /// The brighter state must exceed the darker one by this many cd/m2 or
    /// more.
    pub least_change_cd_m2: u32,
    /// That rule applies when the darker state is below this many cd/m2.
    /// `None` when the text puts no condition on the darker state, so that
    /// the rule applies to every state.
    pub darker_state_below_cd_m2: Option<u32>,
    /// The contrast that makes a transition when the darker state is not
    /// below that level. `None` when the text has no rule for such states
    /// on this content, so that they have no transition.
    pub bright_state_contrast: Option<MichelsonContrast>,
}

impl CriticalDifference {
    /// Whether the change between two luminances, both in units of 1/65,536
    /// cd/m2, reaches the critical difference. `brighter` must not be below
    /// `darker`. Two equal luminances are no change, so they never reach it.
    #[must_use]
    #[inline]
    pub fn is_reached(self, darker: u32, brighter: u32) -> bool {
        let units = u64::from(LUMINANCE_UNITS_PER_CD_M2);
        let below_the_level = self
            .darker_state_below_cd_m2
            .is_none_or(|level| u64::from(darker) < u64::from(level) * units);
        if below_the_level {
            brighter > darker
                && u64::from(brighter - darker) >= u64::from(self.least_change_cd_m2) * units
        } else {
            self.bright_state_contrast
                .is_some_and(|contrast| contrast.is_reached(darker, brighter))
        }
    }

    /// The change from `darker` that is a step between two levels of a pattern, in units of
    /// 1/65,536 cd/m2. Where the text has no rule for a bright darker state, the least change holds
    /// there too. So rule sets with the same numbers but another darker-state level get the same
    /// step, and stripes are neighbours or not whichever of them asks.
    pub(crate) fn step_from(self, darker: u32) -> u64 {
        let units = u64::from(LUMINANCE_UNITS_PER_CD_M2);
        match (self.darker_state_below_cd_m2, self.bright_state_contrast) {
            (Some(level), Some(contrast)) if u64::from(darker) >= u64::from(level) * units => {
                let numerator = 2 * u64::from(darker) * u64::from(contrast.numerator);
                numerator.div_ceil(u64::from(contrast.denominator - contrast.numerator))
            }
            _ => u64::from(self.least_change_cd_m2) * units,
        }
    }

    /// The lower of the two darker-state cutoffs in units of 1/65,536 cd/m2,
    /// when `self` and `other` have the same `least_change_cd_m2` and differ
    /// only at or above some darker-state level. Returns `None` when they are
    /// equal, their `least_change_cd_m2` differs, or their cutoff exceeds `u32`.
    pub(crate) fn disagreement_cutoff(self, other: Self) -> Option<u32> {
        if self == other || self.least_change_cd_m2 != other.least_change_cd_m2 {
            return None;
        }
        let units = u64::from(LUMINANCE_UNITS_PER_CD_M2);
        let to_units = |level: Option<u32>| level.map_or(u64::MAX, |cd| u64::from(cd) * units);
        let cutoff =
            to_units(self.darker_state_below_cd_m2).min(to_units(other.darker_state_below_cd_m2));
        u32::try_from(cutoff).ok()
    }

    /// Whether `self` and `other` (with `disagreement_cutoff == Some(cutoff)`)
    /// can disagree on any pair `(darker, brighter)` from a set whose maximum
    /// luminance is `max_luminance` and whose minimum luminance at or above
    /// `cutoff` is `min_at_or_above`.
    pub(crate) fn can_disagree_within(
        self,
        other: Self,
        min_at_or_above: Option<u32>,
        max_luminance: u32,
    ) -> bool {
        let Some(darker) = min_at_or_above else {
            return false;
        };
        if max_luminance < darker {
            return false;
        }
        let least_change =
            u64::from(self.least_change_cd_m2) * u64::from(LUMINANCE_UNITS_PER_CD_M2);
        if self.darker_state_below_cd_m2 != other.darker_state_below_cd_m2
            && u64::from(max_luminance - darker) >= least_change
        {
            return true;
        }
        self.bright_state_contrast
            .is_some_and(|contrast| contrast.possible_between(darker, max_luminance))
            || other
                .bright_state_contrast
                .is_some_and(|contrast| contrast.possible_between(darker, max_luminance))
    }

    /// Whether any pair of luminances in `min_luminance..=max_luminance` can
    /// reach this critical difference.
    pub(crate) fn has_possible_edge(self, min_luminance: u32, max_luminance: u32) -> bool {
        if min_luminance == max_luminance {
            return self.is_reached(min_luminance, max_luminance);
        }
        let units = u64::from(LUMINANCE_UNITS_PER_CD_M2);
        let cutoff = self
            .darker_state_below_cd_m2
            .map_or(u64::MAX, |cd| u64::from(cd) * units);
        if u64::from(min_luminance) < cutoff
            && u64::from(max_luminance - min_luminance)
                >= u64::from(self.least_change_cd_m2) * units
        {
            return true;
        }
        if let Some(contrast) = self.bright_state_contrast {
            let bright_min = u32::try_from(u64::from(min_luminance).max(cutoff));
            if let Ok(darker) = bright_min
                && darker <= max_luminance
                && contrast.possible_between(darker, max_luminance)
            {
                return true;
            }
        }
        false
    }

    /// Lower bound on brighter luminances that reach the critical difference against `darker`.
    #[inline]
    pub(crate) fn brighter_bound(self, darker: u32) -> ScanBound {
        let units = u64::from(LUMINANCE_UNITS_PER_CD_M2);
        let below = self
            .darker_state_below_cd_m2
            .is_none_or(|level| u64::from(darker) < u64::from(level) * units);
        if below {
            let least = (u64::from(self.least_change_cd_m2) * units).max(1);
            let needed = u64::from(darker) + least;
            return u32::try_from(needed).map_or(ScanBound::Never, ScanBound::Inclusive);
        }
        let Some(contrast) = self.bright_state_contrast else {
            return ScanBound::Never;
        };
        let (num, den) = (
            u128::from(contrast.numerator),
            u128::from(contrast.denominator),
        );
        if num >= den {
            return ScanBound::Compare;
        }
        let rhs = u128::from(darker) * (den + num);
        let factor = den - num;
        let min_b = match contrast.comparison {
            Comparison::OrMore => rhs.div_ceil(factor),
            Comparison::MoreThan => rhs / factor + 1,
        };
        u32::try_from(min_b.max(u128::from(darker) + 1))
            .map_or(ScanBound::Never, ScanBound::Inclusive)
    }

    /// Upper bound on darker luminances that reach `self` against `brighter`.
    #[inline]
    pub(crate) fn max_darker_reaching(self, brighter: u32) -> ScanBound {
        let units = u64::from(LUMINANCE_UNITS_PER_CD_M2);
        let cutoff = self
            .darker_state_below_cd_m2
            .map_or(u64::MAX, |level| u64::from(level) * units);
        let least = (u64::from(self.least_change_cd_m2) * units).max(1);
        let cand_below = if cutoff > 0 && u64::from(brighter) >= least {
            let bound = (u64::from(brighter) - least).min(cutoff - 1);
            Some(u32::try_from(bound).expect("bounded by brighter"))
        } else {
            None
        };
        if u64::from(brighter) >= cutoff
            && self
                .bright_state_contrast
                .is_some_and(|c| c.numerator >= c.denominator)
        {
            return ScanBound::Compare;
        }
        let cand_above = self.bright_state_contrast.and_then(|contrast| {
            if u64::from(brighter) < cutoff {
                return None;
            }
            let (num, den) = (
                u128::from(contrast.numerator),
                u128::from(contrast.denominator),
            );
            let rhs = u128::from(brighter) * (den - num);
            let factor = den + num;
            let max_d = match contrast.comparison {
                Comparison::OrMore => rhs / factor,
                Comparison::MoreThan => rhs.checked_sub(1)? / factor,
            };
            let max_d = max_d.min(u128::from(brighter).checked_sub(1)?);
            (max_d >= u128::from(cutoff))
                .then(|| u32::try_from(max_d).expect("bounded by brighter"))
        });
        match (cand_below, cand_above) {
            (Some(b), None) => ScanBound::Inclusive(b),
            (None, None) => ScanBound::Never,
            (Some(b), Some(a)) if u64::from(b) + 1 == cutoff => ScanBound::Inclusive(a),
            (None, Some(a)) if cutoff == 0 => ScanBound::Inclusive(a),
            _ => ScanBound::Compare,
        }
    }
}

/// An inclusive threshold for one direction of a pattern scan. Some contrasts have
/// no single threshold, so those pairs use the rule's comparison directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScanBound {
    Never,
    Inclusive(u32),
    Compare,
}

impl ScanBound {
    #[inline]
    pub(crate) fn rises(self, critical: CriticalDifference, darker: u32, brighter: u32) -> bool {
        match self {
            Self::Inclusive(minimum) => brighter >= minimum,
            Self::Never => false,
            Self::Compare => critical.is_reached(darker, brighter),
        }
    }

    #[inline]
    pub(crate) fn falls(self, critical: CriticalDifference, darker: u32, brighter: u32) -> bool {
        match self {
            Self::Inclusive(maximum) => darker <= maximum,
            Self::Never => false,
            Self::Compare => critical.is_reached(darker, brighter),
        }
    }
}

/// An angle of the viewer's field of view, as an exact fraction of a degree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisualAngle {
    numerator: u32,
    denominator: u32,
}

impl VisualAngle {
    /// `numerator / denominator` degrees.
    ///
    /// # Panics
    ///
    /// When `denominator` is 0. In a constant that is a compile error.
    #[must_use]
    pub const fn degrees(numerator: u32, denominator: u32) -> Self {
        assert!(denominator != 0, "an angle needs a denominator above 0");
        Self {
            numerator,
            denominator,
        }
    }

    /// The numerator of the degrees.
    #[must_use]
    pub const fn numerator(self) -> u32 {
        self.numerator
    }

    /// The denominator of the degrees.
    #[must_use]
    pub const fn denominator(self) -> u32 {
        self.denominator
    }
}

/// How far rising and falling transitions may be out of balance in a
/// pattern that still counts as balanced: `|rising - falling|` is at most
/// this share of `rising + falling`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BalanceLimit {
    numerator: u32,
    denominator: u32,
}

impl BalanceLimit {
    /// A limit of `numerator / denominator`.
    ///
    /// # Panics
    ///
    /// When the share is not below 1. A limit of 1 would call an area that
    /// flashes in one direction balanced. In a constant that is a compile
    /// error.
    #[must_use]
    pub const fn share(numerator: u32, denominator: u32) -> Self {
        assert!(numerator < denominator, "a balance limit is below 1");
        Self {
            numerator,
            denominator,
        }
    }

    /// Whether `rising` and `falling` transitions are in balance.
    #[must_use]
    pub fn is_balanced(self, rising: u32, falling: u32) -> bool {
        u64::from(rising.abs_diff(falling)) * u64::from(self.denominator)
            <= (u64::from(rising) + u64::from(falling)) * u64::from(self.numerator)
    }
}

/// The test for a fine, balanced pattern, whose transitions do not count.
///
/// A transition is dropped when it lies in no square block of
/// `coarse_from` a side in which every pixel has a transition in the same
/// direction at that frame, and the rising and falling transitions in the
/// box of `balance_box` a side around it are in balance. The test is decided
/// in
/// `docs/adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinePatternTest {
    /// How many CSS pixels a 10 degree field of view is wide on the display
    /// the default viewing condition assumes. It turns the two angles into
    /// pixels when no viewing condition is stated.
    pub field_width_css_pixels: u32,
    /// How wide a 10 degree field of view is on a stated screen, per unit
    /// of viewing distance, in units of 10^-12. It turns the two angles
    /// into pixels under a stated viewing condition.
    pub field_width_per_distance: u64,
    /// A square of this side or more is not fine.
    pub coarse_from: VisualAngle,
    /// The side of the box in which rising and falling transitions are
    /// compared.
    pub balance_box: VisualAngle,
    /// How far out of balance the box may be.
    pub balance: BalanceLimit,
}

/// A share of the darker state that limits a change, for darker states from
/// a level on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShareOfTheDarkerState {
    /// The share applies when the darker state is at this many cd/m2 or
    /// above.
    pub darker_state_from_cd_m2: u32,
    /// The limit is `numerator / denominator` of the darker state.
    pub numerator: u32,
    /// See `numerator`.
    pub denominator: u32,
}

/// A limit on how strong a change between a darker and a brighter state may
/// be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrengthLimit {
    /// The change in cd/m2 the limit is at.
    pub change_cd_m2: u32,
    /// Whether a change of exactly the limit breaks it.
    pub comparison: Comparison,
    /// The limit for brighter states, which takes the place of the one in
    /// cd/m2 there. `None` when the text has one limit for every state.
    pub bright_state_share: Option<ShareOfTheDarkerState>,
}

impl StrengthLimit {
    /// Whether the change between two luminances, both in units of 1/65,536
    /// cd/m2, breaks the limit. `brighter` must not be below `darker`.
    #[must_use]
    pub fn is_exceeded(self, darker: u32, brighter: u32) -> bool {
        let units = u64::from(LUMINANCE_UNITS_PER_CD_M2);
        let change = u64::from(brighter.saturating_sub(darker));
        let darker = u64::from(darker);
        let share = self
            .bright_state_share
            .filter(|share| darker >= u64::from(share.darker_state_from_cd_m2) * units);
        match share {
            Some(share) => self.comparison.is_broken(
                change * u64::from(share.denominator),
                darker * u64::from(share.numerator),
            ),
            None => self
                .comparison
                .is_broken(change, u64::from(self.change_cd_m2) * units),
        }
    }
}

/// Which transitions reach the count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Admission {
    /// Every transition counts.
    All,
    /// A transition that belongs to a fine, balanced pattern does not count.
    FinePattern(FinePatternTest),
    /// A transition counts when the pixels that make a transition in the
    /// same direction within this interval of it reach the rule's area limit
    /// in some window around the pixel. The area limit then applies to each
    /// transition and not to the flash area, see
    /// `docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md`.
    SynchronyGate(Interval),
}

/// What a rule's area limit is applied to.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaTest {
    /// The flash area: the pixels that each saw more transitions than the
    /// limit. The rule is broken when the flash area breaks the area limit.
    FlashArea,
    /// Each transition, before it is counted. The rule is broken when any
    /// pixel then saw more transitions than the limit.
    EachTransition,
}

/// The part of the frame an area limit is measured in.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// The whole frame, with no border trimmed, see
    /// `docs/adr/0036-analyse-the-whole-frame.md`.
    WholeFrame,
    /// Any window of this size, at every position in the frame. The size is
    /// the rule set's estimate of a 10 degree field of view, in CSS pixels
    /// of the display the default viewing condition assumes. The analysis
    /// scales it to the frame, and a stated viewing condition replaces it by
    /// `stated`, see `docs/adr/0049-flash-area-windows-scale-with-the-frame.md`.
    Window {
        /// The width in CSS pixels.
        width: u32,
        /// The height in CSS pixels.
        height: u32,
        /// The rule set's field on a stated screen.
        stated: StatedField,
        /// The other fields the rule set measures on a stated screen: the
        /// area limit holds in each of them as in `stated`, see
        /// `docs/adr/0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md`.
        also_stated: &'static [StatedField],
    },
}

/// How a measured value is compared with a limit. Each rule set keeps the
/// comparison of its own text, see
/// `docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md`.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    /// The limit is broken by more than the limit. A value of exactly the
    /// limit stays within it.
    MoreThan,
    /// The limit is broken by the limit itself and by more.
    OrMore,
}

impl Comparison {
    /// Whether `measured` breaks `limit`.
    fn is_broken<T: Ord + Copy>(self, measured: T, limit: T) -> bool {
        match self {
            Self::MoreThan => measured > limit,
            Self::OrMore => measured >= limit,
        }
    }
}

/// The largest flash area a rule set allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AreaLimit {
    /// Where the area is measured.
    pub region: Region,
    /// The numerator of the share of the region.
    pub numerator: u32,
    /// The denominator of the share of the region.
    pub denominator: u32,
    /// Which side of the limit the limit itself is on.
    pub comparison: Comparison,
}

impl AreaLimit {
    /// Whether `pixels` out of `region_pixels` break the limit.
    #[must_use]
    pub fn is_exceeded(&self, pixels: u64, region_pixels: u64) -> bool {
        let area = u128::from(pixels) * u128::from(self.denominator);
        let limit = u128::from(region_pixels) * u128::from(self.numerator);
        self.comparison.is_broken(area, limit)
    }

    /// The fields the limit holds in under `viewing_condition` besides its own region, each with
    /// the viewing condition it is seen in. On a stated screen those are the fields of
    /// `also_stated`, and for a range of distances also every field from the farthest one, so
    /// that a range fails what a check of either end fails. Under any other viewing condition
    /// there are none. The analysis keeps a state for each. Why:
    /// `docs/adr/0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md` and
    /// `docs/adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md`.
    #[must_use]
    pub fn other_fields(
        &self,
        viewing_condition: ViewingCondition,
    ) -> Vec<(StatedField, ViewingCondition)> {
        let Region::Window {
            stated,
            also_stated,
            ..
        } = self.region
        else {
            return Vec::new();
        };
        if !viewing_condition.is_stated() {
            return Vec::new();
        }
        let from_farthest = viewing_condition.at_the_farthest_distance();
        also_stated
            .iter()
            .map(|&field| (field, viewing_condition))
            .chain(from_farthest.into_iter().flat_map(|farthest| {
                std::iter::once(stated)
                    .chain(also_stated.iter().copied())
                    .map(move |field| (field, farthest))
            }))
            .collect()
    }
}

/// What a change of the lit area has to exceed under a rule set whose area
/// limit is a share of a window. That limit is about a hundredth of the frame
/// under the default viewing condition, no more than ordinary movement leaves
/// in the lit area, see
/// `docs/adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md`.
pub const WINDOWED_MOVING_FLASH_AREA: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 1,
    denominator: 10,
    comparison: Comparison::MoreThan,
};

/// How far a saturated red and another colour must be apart on the CIE 1976
/// u'v' diagram for a change between them to be a red transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChromaticityDistance {
    /// The numerator of the distance. 16 bits keep the exact comparison
    /// within 256 bits.
    pub numerator: u16,
    /// The denominator of the distance, not 0.
    pub denominator: u16,
    /// Whether a distance of exactly the limit is far enough.
    pub comparison: Comparison,
}

impl ChromaticityDistance {
    /// Whether two colours are far enough apart. `None` is a colour without
    /// any light. It has no place on the diagram and is far from every
    /// colour: a change between a saturated red and black counts, see
    /// `docs/adr/0048-red-flashes-use-linear-light-and-count-apart-from-luminance.md`.
    ///
    /// The distance is compared exactly, on the fractions u' and v' are,
    /// see `docs/adr/0210-red-distances-are-compared-on-the-exact-fractions.md`.
    #[inline]
    #[must_use]
    pub fn separates(
        self,
        one: Option<ExactChromaticity>,
        other: Option<ExactChromaticity>,
    ) -> bool {
        let (Some(one), Some(other)) = (one, other) else {
            return true;
        };
        if self.numerator == 1
            && self.denominator == 5
            && let Some(far) = one.near_fifth(other)
        {
            return far;
        }
        self.separates_wide(one, other)
    }

    #[cold]
    #[inline(never)]
    fn separates_wide(self, one: ExactChromaticity, other: ExactChromaticity) -> bool {
        // `distance^2 = n / d^2` against `(numerator / denominator)^2`,
        // cross-multiplied: `n * denominator^2` against
        // `(numerator * d)^2`. With `n` below 2^205 and `d` below 2^102 both
        // sides stay below 2^238.
        let SquaredDistance {
            numerator: (high, low),
            denominator,
        } = one.distance_squared(other);
        let scale = u128::from(self.denominator) * u128::from(self.denominator);
        let (carry, scaled_low) = wide_product(low, scale);
        let measured = (high * scale + carry, scaled_low);
        let limit = u128::from(self.numerator) * denominator;
        self.comparison
            .is_broken(measured, wide_product(limit, limit))
    }
    #[cfg(test)]
    pub(crate) fn wide_check(
        self,
        one: Option<ExactChromaticity>,
        other: Option<ExactChromaticity>,
    ) -> bool {
        let (Some(one), Some(other)) = (one, other) else {
            return true;
        };
        // `distance^2 = n / d^2` against `(numerator / denominator)^2`,
        // cross-multiplied: `n * denominator^2` against
        // `(numerator * d)^2`. With `n` below 2^205 and `d` below 2^102 both
        // sides stay below 2^238.
        let SquaredDistance {
            numerator: (high, low),
            denominator,
        } = one.distance_squared(other);
        let scale = u128::from(self.denominator) * u128::from(self.denominator);
        let (carry, scaled_low) = wide_product(low, scale);
        let measured = (high * scale + carry, scaled_low);
        let limit = u128::from(self.numerator) * denominator;
        self.comparison
            .is_broken(measured, wide_product(limit, limit))
    }
}

/// The kind of flash a rule or a failure is about.
///
/// Not `#[non_exhaustive]`: the command's report names every variant, so a new one must stop
/// its build, see `docs/adr/0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashKind {
    /// A pair of opposing luminance transitions.
    Luminance,
    /// A pair of opposing transitions to and from a saturated red.
    Red,
}

impl fmt::Display for FlashKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Luminance => "luminance flash",
            Self::Red => "red flash",
        })
    }
}

/// Which earlier luminance a transition is measured from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LuminanceTransition {
    /// A new extreme within the rule's lookback.
    WithinLookback,
    /// A change from the preceding qualifying peak or valley, without a duration cutoff.
    AdjacentExtrema,
    /// A transition counts when either `WithinLookback` or `AdjacentExtrema`
    /// finds it: the rule set's limits hold the count under each, and a
    /// frame fails when either count breaks them, see
    /// `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`.
    Either,
}

/// The limits of one kind of flash under one rule set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FlashRule {
    /// The clause a failure of this rule breaks.
    pub clause: &'static str,
    /// The least change that counts as a transition on SDR content.
    pub critical_difference: CriticalDifference,
    /// The least change that counts as a transition on PQ and HLG content.
    pub hdr_critical_difference: CriticalDifference,
    /// How long red changes and luminance changes using `WithinLookback` may
    /// take to reach the critical difference, from the first changed frame.
    pub lookback: Interval,
    /// How luminance transitions choose their earlier state.
    pub luminance_transition: LuminanceTransition,
    /// More flashes than this within [`COUNTING_WINDOW`] break the rule.
    pub flash_limit: u32,
    /// Flashes whose same-direction transitions are this close or closer
    /// merge into one flash. `None` when the text has no upper limit. With
    /// the 1/65 s of ISO 9241-391, seconds with fewer than 65 flashes are
    /// also counted without merging.
    pub merge_interval: Option<Interval>,
    /// Which transitions reach the count.
    pub admission: Admission,
    /// Whether successive small bursts bound the concurrent area in a viewing window.
    pub bound_concurrent_area: bool,
    /// The largest flash area the rule allows.
    pub area: AreaLimit,
}

/// Which of a rule set's two sets of numbers a verdict is measured with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Numbers {
    /// The numbers for SDR content.
    Sdr,
    /// The numbers for HDR content, which PQ and HLG content gets.
    Hdr,
}

impl Numbers {
    /// The numbers content with this transfer function gets, unless a rule
    /// set holds PQ and HLG content to its numbers for SDR content while the
    /// content stays dim, see [`RuleSet::hdr_numbers_above_cd_m2`].
    #[must_use]
    pub const fn of(transfer: Transfer) -> Self {
        match transfer {
            Transfer::Srgb
            | Transfer::SdrVideo
            | Transfer::Gamma22
            | Transfer::Gamma28
            | Transfer::PngGamma(_) => Self::Sdr,
            Transfer::Pq | Transfer::Hlg => Self::Hdr,
        }
    }
}

impl FlashRule {
    /// The critical difference of these numbers.
    #[must_use]
    pub const fn critical_difference_for(&self, numbers: Numbers) -> CriticalDifference {
        match numbers {
            Numbers::Sdr => self.critical_difference,
            Numbers::Hdr => self.hdr_critical_difference,
        }
    }

    /// The most transitions a pixel may see within [`COUNTING_WINDOW`]
    /// without joining the flash area.
    #[must_use]
    pub const fn transition_limit(&self) -> u32 {
        self.flash_limit * TRANSITIONS_PER_FLASH
    }

    /// The share of the whole frame that the lit area has to go up or down by
    /// for the warning for a possible flash on a moving object: the area limit
    /// of a rule that measures the whole frame, else [`WINDOWED_MOVING_FLASH_AREA`].
    #[must_use]
    pub fn moving_flash_area(&self) -> AreaLimit {
        match self.area.region {
            Region::WholeFrame => self.area,
            Region::Window { .. } => WINDOWED_MOVING_FLASH_AREA,
        }
    }

    pub(crate) fn bounds_concurrent_area(&self) -> bool {
        self.bound_concurrent_area
            && matches!(self.area.region, Region::Window { .. })
            && self.area_test() == AreaTest::FlashArea
    }

    /// What the area limit is applied to. Under a synchrony gate the limit
    /// is spent on admitting each transition.
    #[must_use]
    pub const fn area_test(&self) -> AreaTest {
        match self.admission {
            Admission::All | Admission::FinePattern(_) => AreaTest::FlashArea,
            Admission::SynchronyGate(_) => AreaTest::EachTransition,
        }
    }
}

/// Limits that take the place of the flash limit while flashing stays within
/// all of them.
///
/// A rule set with a relaxed tier does not fail when more than its area limit
/// has more flashes within [`COUNTING_WINDOW`] than its flash limit. It fails
/// when that flashing also breaks one of the three limits here, each measured
/// against the same area limit, and a pass through the tier draws a warning.
/// Only luminance flashes have the tier: red flashes fail at the flash limit,
/// see `docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md`.
/// How the tier turns into a verdict is decided in
/// `docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md`.
///
/// The analysis measures a tier on the whole frame, from every transition:
/// it refuses a rule set that has one next to an area limit in a window or
/// an admission rule other than [`Admission::All`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RelaxedTier {
    /// The clause a failure of the tier breaks.
    pub clause: &'static str,
    /// More flashes than this within [`COUNTING_WINDOW`] break the tier.
    pub flash_limit: u32,
    /// A run of transitions stronger than this breaks the tier, on SDR
    /// content. A run's strength is the largest change between the luminance
    /// before its first member and any of its members.
    pub strength: StrengthLimit,
    /// The same limit on PQ and HLG content.
    pub hdr_strength: StrengthLimit,
    /// Flashing above the flash limit of the rule that goes on for longer
    /// than this breaks the tier.
    pub longest: Interval,
}

impl RelaxedTier {
    /// The most transitions a pixel may see within [`COUNTING_WINDOW`] under
    /// the tier.
    #[must_use]
    pub const fn transition_limit(&self) -> u32 {
        self.flash_limit * TRANSITIONS_PER_FLASH
    }

    /// The strength limit of these numbers.
    #[must_use]
    pub const fn strength_for(&self, numbers: Numbers) -> StrengthLimit {
        strength_for(numbers, self.strength, self.hdr_strength)
    }
}

/// The one of two strength limits that belongs to `numbers`.
const fn strength_for(numbers: Numbers, sdr: StrengthLimit, hdr: StrengthLimit) -> StrengthLimit {
    match numbers {
        Numbers::Sdr => sdr,
        Numbers::Hdr => hdr,
    }
}

/// The limits for scene changes: frames in which most pixels have a strong
/// transition at once.
///
/// Scene changes are counted like the transitions of one pixel: consecutive
/// scene changes in one direction are one run, and a run counts once. An
/// inversion, in which neither direction has most of the frame, is a run of
/// its own. Like a [`RelaxedTier`], the rule belongs to a rule set that
/// measures the whole frame and admits every transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SceneChangeRule {
    /// The clause a failure of this rule breaks.
    pub clause: &'static str,
    /// A pixel takes part in a scene change with a transition stronger than
    /// this, on SDR content.
    pub strength: StrengthLimit,
    /// The same limit on PQ and HLG content.
    pub hdr_strength: StrengthLimit,
    /// A frame is a scene change when the pixels that take part break this
    /// limit.
    pub area: AreaLimit,
    /// How the transitions a scene change counts choose their earlier
    /// state. It can differ from the flash rule's, see
    /// `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`.
    /// Scene changes are counted under one reading, so it is not
    /// [`LuminanceTransition::Either`].
    pub luminance_transition: LuminanceTransition,
    /// Whether an inversion that undoes the change of the frame before it
    /// counts however long it takes, between turning points, see
    /// `docs/adr/0530-an-inversion-counts-however-long-it-takes.md`.
    pub slow_inversions: bool,
    /// More runs of scene changes than this within [`COUNTING_WINDOW`] break
    /// the rule.
    pub run_limit: u32,
}

impl SceneChangeRule {
    /// The strength limit of these numbers.
    #[must_use]
    pub const fn strength_for(&self, numbers: Numbers) -> StrengthLimit {
        strength_for(numbers, self.strength, self.hdr_strength)
    }
}

/// What a rule set's red flashes have of their own.
///
/// Everything else is the rule set's [`FlashRule`] for luminance flashes: a
/// red transition has the same lookback, and red flashes have the same flash
/// limit, merge interval, admission rule and area limit, with a count of
/// their own. `docs/adr/0068-a-red-flash-rule-holds-what-differs-from-the-luminance-rule.md`
/// says why the limits are not written down twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RedFlashRule {
    /// Whether the rule also counts synchronized areas whose pixels change
    /// monotonically along one RGB channel across a full leg, independently
    /// of the transition lookback. Under fine-pattern admission the areas
    /// are made of coarse blocks, under [`Admission::All`] of single pixels.
    /// A synchrony gate reads no gradual red change.
    pub single_channel_extrema: bool,
    /// Whether the rule also counts synchronized areas whose pixels move
    /// between turning points of their red share, independently of the
    /// transition lookback, admitted as for `single_channel_extrema`.
    pub red_share_extrema: bool,
    /// The clause a failure of this rule breaks.
    pub clause: &'static str,
    /// How far the other colour must be from the saturated red.
    pub chromaticity_distance: ChromaticityDistance,
    /// What a report says about that distance wherever a verdict rests on a
    /// red flash.
    pub distance_evidence: EvidenceNote,
}

/// Frames near the limit that fill at least 80% of a five-second span. The text names flashing for
/// more than five seconds as a possible risk without a limit. It draws a warning and never changes
/// a verdict, see `docs/adr/0035-extended-flashing-is-a-warning.md`.
///
/// A frame is near the limit for luminance flashes, and apart from them for red flashes, when the
/// pixels with at least `runs` runs of transitions of that kind within [`COUNTING_WINDOW`] are
/// over the rule set's area limit, or when the pixels over the count limit are over
/// `over_the_count_limit`. A warning covers the frames near the limit in any span of `span` in
/// which they last `near_for` or longer, see
/// `docs/adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md`,
/// `docs/adr/0448-extended-flashing-times-red-flashes-apart-from-luminance-flashes.md` and
/// `docs/adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExtendedFlashing {
    /// The clause of the text that names flashing longer than five seconds.
    pub clause: &'static str,
    /// The runs within [`COUNTING_WINDOW`] that put a pixel near the limit.
    pub runs: u32,
    /// The share of the region that the pixels over the count limit must be over to put a frame
    /// near the limit when the pixels with `runs` runs are within the area limit.
    pub over_the_count_limit: AreaLimit,
    /// The span the time near the limit is measured in.
    pub span: Interval,
    /// The time near the limit within `span` that draws the warning.
    pub near_for: Interval,
}

/// Four runs in the last second are two flashes a second, two thirds of the limit of six, see
/// ADR 0051.
const EXTENDED_FLASHING_RUNS: u32 = 4;
/// More than 1.5% of the frame over the count limit: between the box of 1.04% of the frame that
/// PEAT 1.6 gave no extended-flash warning and the box of 1.99% it gave one, see ADR 0472.
const EXTENDED_FLASHING_OVER_THE_COUNT_LIMIT: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 3,
    denominator: 200,
    comparison: Comparison::MoreThan,
};
/// Flashing for more than five seconds: ITU-R BT.1702-3 Annex 1 Guideline 1, Ofcom Annex 1
/// paragraph 2 (issue of 18 July 2017) and ISO 9241-391:2016 5.2.4.
const EXTENDED_FLASHING_SECONDS: u32 = 5;
/// The span the time near the limit is measured in.
const EXTENDED_FLASHING_SPAN: Interval = Interval::fraction(EXTENDED_FLASHING_SECONDS, 1);
/// 80% of [`EXTENDED_FLASHING_SPAN`], see ADR 0051.
const EXTENDED_FLASHING_NEAR_FOR: Interval = Interval::fraction(EXTENDED_FLASHING_SECONDS * 4, 5);

impl ExtendedFlashing {
    /// The warning of ADR 0051 for a text whose clause `clause` names extended flashing. Every
    /// rule set with the warning has these numbers.
    #[must_use]
    pub const fn of_clause(clause: &'static str) -> Self {
        Self {
            clause,
            runs: EXTENDED_FLASHING_RUNS,
            over_the_count_limit: EXTENDED_FLASHING_OVER_THE_COUNT_LIMIT,
            span: EXTENDED_FLASHING_SPAN,
            near_for: EXTENDED_FLASHING_NEAR_FOR,
        }
    }

    /// The most runs within [`COUNTING_WINDOW`] a pixel may see without being near the limit.
    #[must_use]
    pub(crate) const fn near_limit(self) -> u32 {
        self.runs.saturating_sub(1)
    }

    /// Whether a frame is near the limit for one kind of flash: `near_pixels` of its pixels have
    /// [`Self::runs`] runs of that kind or more and `over_pixels` are over the count limit, out of
    /// `region_pixels`, and `area` is the rule set's area limit.
    #[must_use]
    pub(crate) fn is_near(
        self,
        area: &AreaLimit,
        near_pixels: u64,
        over_pixels: u64,
        region_pixels: u64,
    ) -> bool {
        area.is_exceeded(near_pixels, region_pixels)
            || self
                .over_the_count_limit
                .is_exceeded(over_pixels, region_pixels)
    }

    /// Whether `near_pixels` with [`Self::runs`] runs or more out of `region_pixels` can be near
    /// the limit under `area`: the pixels over the count limit are among them, so a frame below
    /// both shares is not near the limit, whatever its count.
    #[must_use]
    pub(crate) fn may_be_near(
        self,
        area: &AreaLimit,
        near_pixels: u64,
        region_pixels: u64,
    ) -> bool {
        self.is_near(area, near_pixels, near_pixels, region_pixels)
    }
}

/// A regular pattern counts once it has been on screen for 0.5 s: ISO 9241-391:2016 5.3 d) states
/// it, and the other texts get the same time by step 1a of the interpretation procedure, see
/// `docs/adr/0098-a-pattern-counts-once-it-has-been-on-screen-for-half-a-second.md`.
pub const PATTERN_TIME_ON_SCREEN: Interval = Interval::fraction(1, 2);

/// The limits of a rule set for regular patterns: stripes, rings, spokes, spirals and rows of
/// repeated elements. The detector's own constants are in `docs/architecture/pattern-model.md`
/// and in the pattern module; a rule holds only what its text or its interpretation states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one yes-or-no statement of a text, and they vary independently"
)]
pub struct PatternRule {
    /// The clause a failure of this rule breaks.
    pub clause: &'static str,
    /// Whether the clause is a recommendation, which a failure says.
    pub recommendation: bool,
    /// The least stripe pairs of a stationary pattern that count.
    pub stationary_pairs: u8,
    /// The least stripe pairs of a changing pattern that count.
    pub changing_pairs: u8,
    /// The largest share of the frame one stationary pattern may cover. Changing tiles count
    /// toward it too, see `docs/adr/0100-pattern-motion-classes-from-polarity-flips.md`.
    pub stationary_area: AreaLimit,
    /// The largest share of the frame one changing pattern may cover.
    pub changing_area: AreaLimit,
    /// How long a pattern must have been on screen to count.
    pub time_on_screen: Interval,
    /// Whether the text itself states the time on screen. Where it does not, a large pattern
    /// shown for a shorter time gets a warning.
    pub text_states_time: bool,
    /// Whether a pattern that flows smoothly in one direction is exempt.
    pub flowing_exempt: bool,
    /// Whether checkerboards are not counted.
    pub checkerboards_exempt: bool,
    /// Whether the rule itself states its limits, as Ofcom's paragraph 5 and ISO 9241-391:2016 5.3
    /// do. Under the lenient reading of `four-rule-sets-judge-patterns` a rule set whose limits
    /// come from elsewhere, an informative attachment or another standard, judges no pattern,
    /// see `docs/adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md`.
    pub limits_in_the_rule: bool,
    /// The interpretations a pattern verdict under this rule can rely on.
    pub interpretations: &'static [Interpretation],
}

/// The limits seizurecheck checks a video against for one standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RuleSet {
    /// Which rule set this is.
    pub id: RuleSetId,
    /// The standard's name with its version, as a report prints it.
    pub standard: &'static str,
    /// The name a reader knows the rule set by, as short as it can be and still name one rule
    /// set, such as "WCAG 2.3.1". The summary, the HTML report, the JSON report and `--help` use
    /// it; the edition and the full name are in the reports.
    pub short_name: &'static str,
    /// The edition of the text the limits come from.
    pub edition: &'static str,
    /// Goes up with every change that could alter a verdict against this
    /// standard, see
    /// `docs/adr/0032-tool-version-and-analysis-version-per-standard.md`.
    pub analysis_version: u32,
    /// The display the rule set assumes for SDR video.
    pub sdr_video_display: SdrVideoDisplay,
    /// The light in cd/m2 that some pixel of PQ or HLG content must go above,
    /// in a frame the analysis measures, for the rule set to measure the
    /// content with its numbers for HDR content. Content whose every pixel
    /// stays at or below it is measured with the numbers for SDR content.
    /// `None` when all PQ and HLG content gets the numbers for HDR content.
    pub hdr_numbers_above_cd_m2: Option<u32>,
    /// The limits for luminance flashes.
    pub luminance_flash: FlashRule,
    /// What red flashes have of their own. Their other limits are those of
    /// `luminance_flash`.
    pub red_flash: RedFlashRule,
    /// The limits that take the place of the flash limit for luminance
    /// flashes, when the text has such a tier.
    pub relaxed_tier: Option<RelaxedTier>,
    /// The limits for scene changes, when the text has a rule for them.
    pub scene_change: Option<SceneChangeRule>,
    /// The limits for regular patterns, or `None` when the text has no pattern rule.
    pub pattern: Option<PatternRule>,
    /// The warning for frames near the limit over most of five seconds, when the text names it.
    pub extended_flashing: Option<ExtendedFlashing>,
    /// The interpretations a verdict under this rule set can rely on.
    pub interpretations: &'static [Interpretation],
}

impl RuleSet {
    /// Every interpretation of the rule set and of its pattern rule.
    pub fn all_interpretations(&self) -> impl Iterator<Item = &'static Interpretation> + use<> {
        let pattern = self
            .pattern
            .map_or(&[][..], |pattern| pattern.interpretations);
        let bounded = self.luminance_flash.bounds_concurrent_area();
        self.interpretations
            .iter()
            .chain(pattern)
            .map(move |reading| {
                if reading.is_sampled_flash_area() {
                    if bounded {
                        &interpretation::WCAG_FLASH_AREA_IS_COUNTED_PER_PIXEL
                    } else {
                        &interpretation::FLASH_AREA_IS_COUNTED_PER_PIXEL
                    }
                } else {
                    reading
                }
            })
    }

    /// The class of the lenient reading of `interpretation` under this rule
    /// set, see `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    /// ADR 0280 covers mixing the WCAG red reading with another standard's pacing allowance.
    #[must_use]
    pub fn lenient_of(&self, interpretation: &Interpretation) -> Lenient {
        match interpretation.lenient {
            Lenient::Evaluated(LenientReading::PatternRuleLeftOut)
                if self
                    .pattern
                    .is_some_and(|pattern| pattern.limits_in_the_rule) =>
            {
                Lenient::NoLenientReading
            }
            lenient @ (Lenient::Evaluated(_)
            | Lenient::AppliedIsLenient
            | Lenient::NeedsASecondStage(_)
            | Lenient::NoLenientReading) => lenient,
        }
    }

    /// The reading of `interpretation` that seizurecheck applies under this rule
    /// set, in the words a report names it by. It is the interpretation's
    /// own, but for the pattern rule: where leaving the rule out is a lenient
    /// reading, the rule applies with numbers from outside its text. The table
    /// of `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`
    /// gives the same words, and a test holds the two together.
    #[must_use]
    pub fn applied_reading_of(&self, interpretation: &Interpretation) -> &'static str {
        match self.lenient_of(interpretation) {
            Lenient::Evaluated(LenientReading::PatternRuleLeftOut) => {
                interpretation::PATTERN_RULE_WITH_NUMBERS_FROM_OUTSIDE
            }
            Lenient::Evaluated(_)
            | Lenient::AppliedIsLenient
            | Lenient::NeedsASecondStage(_)
            | Lenient::NoLenientReading => interpretation.applied_reading,
        }
    }

    /// Whether `interpretation` is, under this rule set, a point the text is
    /// silent on where seizurecheck takes the stricter side: its lenient
    /// reading is evaluated and [`LenientReading::takes_the_stricter_side`].
    #[must_use]
    pub fn takes_the_stricter_side(&self, interpretation: &Interpretation) -> bool {
        match self.lenient_of(interpretation) {
            Lenient::Evaluated(reading) => reading.takes_the_stricter_side(),
            Lenient::AppliedIsLenient
            | Lenient::NeedsASecondStage(_)
            | Lenient::NoLenientReading => false,
        }
    }

    /// The interpretations whose lenient reading seizurecheck evaluates for this
    /// rule set, each with that reading.
    pub fn evaluated(
        &self,
    ) -> impl Iterator<Item = (&'static Interpretation, LenientReading)> + use<> {
        let rule_set = *self;
        self.all_interpretations()
            .filter_map(
                move |interpretation| match rule_set.lenient_of(interpretation) {
                    Lenient::Evaluated(reading) => Some((interpretation, reading)),
                    Lenient::AppliedIsLenient
                    | Lenient::NeedsASecondStage(_)
                    | Lenient::NoLenientReading => None,
                },
            )
    }

    /// Whether the lenient reading of one of its interpretations weighs the
    /// allowance for leading edges in frames of the video.
    pub(crate) fn leading_edges_frames_apart(&self) -> bool {
        self.evaluated()
            .any(|(_, reading)| matches!(reading, LenientReading::LeadingEdgesFramesApart { .. }))
    }

    /// The shortest time between leading edges that the lenient reading of
    /// one of its interpretations accepts, when it has such a reading.
    #[must_use]
    pub fn leading_edges_apart(&self) -> Option<Interval> {
        self.evaluated().find_map(|(_, reading)| match reading {
            LenientReading::LeadingEdgesApart { apart } => Some(apart),
            LenientReading::LeadingEdgesFramesApart { .. }
            | LenientReading::DirectionNeverExpires
            | LenientReading::NoRedRule
            | LenientReading::PatternRuleLeftOut
            | LenientReading::PatternOverMostOfTheFrame { .. }
            | LenientReading::PatternBreachIsAWarning
            | LenientReading::WholeFrameDotProjection
            | LenientReading::ScanChainsAlone
            | LenientReading::TileMotionAlone
            | LenientReading::ChangingTilesApart
            | LenientReading::DurationFromTheOldestRun
            | LenientReading::RedShareInOwnPrimariesAlone
            | LenientReading::EachPixelAlone
            | LenientReading::SlowInversionsLeftOut => None,
        })
    }
}

#[cfg(test)]
mod critical_difference_tests {
    use super::{
        Comparison, CriticalDifference, ITU_R_BT1702_3, LUMINANCE_UNITS_PER_CD_M2,
        MichelsonContrast, NHK_JBA_2020, Numbers,
    };
    use crate::flash::detection::FastCritical;

    #[test]
    fn itu_r_and_nhk_jba_have_the_same_step_between_levels() {
        let units = LUMINANCE_UNITS_PER_CD_M2;
        for numbers in [Numbers::Sdr, Numbers::Hdr] {
            let [itu, nhk] = [ITU_R_BT1702_3, NHK_JBA_2020]
                .map(|rule_set| rule_set.luminance_flash.critical_difference_for(numbers));
            for darker in [0, 1, 159, 160, 161, 199, 1_000, 9_000] {
                let step = itu.step_from(darker * units);
                assert_eq!(step, nhk.step_from(darker * units), "{numbers:?} {darker}");
                // The contrast of 1/17 is a change by an eighth of the darker state.
                let expected = match numbers {
                    Numbers::Hdr if darker >= 160 => darker * units / 8,
                    _ => 20 * units,
                };
                assert_eq!(step, u64::from(expected), "{numbers:?} {darker}");
            }
        }
    }

    #[test]
    fn scan_thresholds_match_the_critical_difference_on_both_sides_of_the_cutoff() {
        let levels = [0, 1, 2, 3, 65_535, 65_536, 65_537, 131_072, u32::MAX];
        let contrasts = [(1, 1), (2, 1), (0, 0), (1, 0), (0, 1), (1, 2)];
        for (least_change_cd_m2, (numerator, denominator)) in [0, 1]
            .into_iter()
            .flat_map(|least| contrasts.map(|contrast| (least, contrast)))
        {
            for comparison in [Comparison::OrMore, Comparison::MoreThan] {
                for cutoff in [None, Some(0), Some(1), Some(u32::MAX)] {
                    let critical = CriticalDifference {
                        least_change_cd_m2,
                        darker_state_below_cd_m2: cutoff,
                        bright_state_contrast: Some(MichelsonContrast {
                            numerator,
                            denominator,
                            comparison,
                        }),
                    };
                    for &darker in &levels {
                        for &brighter in levels.iter().filter(|&&level| level >= darker) {
                            let expected = critical.is_reached(darker, brighter);
                            assert!(
                                darker != brighter || !expected,
                                "equal luminances reached {critical:?} at {darker}"
                            );
                            assert_eq!(
                                FastCritical::new(critical).is_reached(darker, brighter),
                                expected,
                                "detection {critical:?} {darker} {brighter}"
                            );
                            if expected {
                                assert!(
                                    critical.has_possible_edge(darker, brighter),
                                    "frame range excluded {critical:?} {darker} {brighter}"
                                );
                            }
                            let rise = critical
                                .brighter_bound(darker)
                                .rises(critical, darker, brighter);
                            let fall = critical
                                .max_darker_reaching(brighter)
                                .falls(critical, darker, brighter);
                            assert_eq!(rise, expected, "rise {critical:?} {darker} {brighter}");
                            assert_eq!(fall, expected, "fall {critical:?} {darker} {brighter}");
                        }
                    }
                }
            }
        }
    }
}
