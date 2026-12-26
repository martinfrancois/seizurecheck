use std::fmt;

use crate::model::FailureKind;
use crate::not_covered::NotCoveredId;

/// Why a report was refused. Each case is a contradiction in what the caller passed, so the
/// report would mislead a reader if it were written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
    /// The displays a rule set's result was measured on contradict its failures and warnings,
    /// or the results to combine are not of one rule set measured on different displays.
    Displays {
        /// The rule set's identifier.
        rule_set: String,
        /// The consistency requirement that failed.
        reason: &'static str,
    },
    /// Two results to combine, of a video whose colours change, are not of one rule set measured in
    /// the same way.
    Colours {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// Explicit presentation metadata contradicts the report or its source mapping.
    Presentation {
        /// The consistency requirement that failed.
        reason: &'static str,
    },
    /// The input file's name holds a directory. The report names the file without its location,
    /// so that it holds no path of the machine that ran the analysis.
    NameHoldsDirectory {
        /// The name as it was given.
        name: String,
    },
    /// A rule set's verdict is a fail without a failure, or a pass with one.
    VerdictContradictsFailures {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// A failure, a warning or a stretch of the transition count ends before it starts.
    EndBeforeStart {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// A rule set's flash map has a grid that does not cover the picture, another number of
    /// cells than its grid, or no transition.
    FlashMapDoesNotFit {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// Two stretches of the transition count of one kind overlap.
    OverlappingStretches {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// A failure or a warning names an interpretation that its rule set does not list.
    UnlistedInterpretation {
        /// The rule set's identifier.
        rule_set: String,
        /// The interpretation's identifier.
        interpretation: String,
    },
    /// A failure says it rests on an interpretation alone but names none, or names one without
    /// saying so.
    RestsOnNoInterpretation {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// A failure rests on, or lists as evaluated or not evaluated, an interpretation whose
    /// lenient reading the rule set's list classes otherwise.
    LenientReadingContradictsClass {
        /// The rule set's identifier.
        rule_set: String,
        /// The interpretation's identifier.
        interpretation: String,
    },
    /// The verdict under the lenient readings is a pass while a failure remains under them, or
    /// a fail while none does.
    LenientVerdictContradictsFailures {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// A still frame names a rule set or a failure that the report does not have.
    StillForUnknownFailure {
        /// The rule set's identifier, as the still frame names it.
        rule_set: String,
        /// The failure's position in the rule set's list, from 0.
        failure: usize,
    },
    /// A still frame's pixel data does not hold three bytes for each pixel of its size.
    StillSizeMismatch {
        /// The rule set's identifier.
        rule_set: String,
        /// The failure's position in the rule set's list, from 0.
        failure: usize,
    },
    /// A still frame's outline reaches outside the still.
    OutlineOutsideStill {
        /// The rule set's identifier.
        rule_set: String,
        /// The failure's position in the rule set's list, from 0.
        failure: usize,
    },
    /// Two entries have the same rule set.
    DuplicateRuleSet {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// A failure breaks a limit that a failure of its kind can't break, such as a relaxed tier's
    /// strength on a red flash.
    LimitContradictsKind {
        /// The rule set's identifier.
        rule_set: String,
        /// The kind of the failure.
        kind: FailureKind,
    },
    /// A failure or a warning carries the findings of another kind: the pattern details on a
    /// flash, none on a pattern, an onset after the failure's start, more even or uncounted pixels
    /// than its area, uncounted pixels on another warning than an uncounted pattern, a solid angle
    /// within its limit or on another warning than a flash that is large in the view, or balanced
    /// transitions on another failure than one for luminance flashes. Or a largest flash area is
    /// over its limit, is of a kind that has a failure, or shares its kind with another.
    FindingsContradictKind {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// A stripe period of a pattern failure lacks the figure where the coarse end of the band
    /// is taken under the default viewing condition, a size shown at or a screen stated by its
    /// diagonal or seen from a range of distances, or gives one for a screen stated by its width
    /// and height and seen from one distance.
    StripePeriodContradictsViewingCondition {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// A rule set gives two count limits with the same kind and effect.
    DuplicateCountLimit {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// The list of what a pass says nothing about contradicts the rest of the report.
    NotCovered {
        /// The entry that is missing or wrong.
        id: NotCoveredId,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// A time range does not end after it starts.
    EmptyTimeRange,
    /// A failure, a warning or a stretch of the transition count reaches outside the time range
    /// the report covers.
    OutsideTheTimeRange {
        /// The rule set's identifier.
        rule_set: String,
    },
}

impl fmt::Display for ReportError {
    #[expect(
        clippy::too_many_lines,
        reason = "one arm for each variant, and a few lines of words in each"
    )]
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Presentation { reason } => write!(
                formatter,
                "cannot report presentation \"spatial-bob-repeat\": {reason}"
            ),
            Self::Displays { rule_set, reason } => write!(
                formatter,
                "rule set {rule_set} names the displays it was measured on wrongly: {reason}"
            ),
            Self::Colours { rule_set } => write!(
                formatter,
                "rule set {rule_set} was measured in two ways in two colour descriptions of the video"
            ),
            Self::NameHoldsDirectory { name } => {
                write!(formatter, "the input file name {name:?} holds a directory")
            }
            Self::VerdictContradictsFailures { rule_set } => write!(
                formatter,
                "rule set {rule_set} has a verdict that contradicts its failures: a fail needs a \
                 failure and a pass has none"
            ),
            Self::EndBeforeStart { rule_set } => write!(
                formatter,
                "rule set {rule_set} has a failure, warning or count that ends before it starts"
            ),
            Self::FlashMapDoesNotFit { rule_set } => write!(
                formatter,
                "the flash map of rule set {rule_set} does not divide the picture into its cells, \
                 or holds no transition"
            ),
            Self::OverlappingStretches { rule_set } => write!(
                formatter,
                "rule set {rule_set} has two stretches of one kind that overlap"
            ),
            Self::UnlistedInterpretation {
                rule_set,
                interpretation,
            } => write!(
                formatter,
                "rule set {rule_set} relies on interpretation {interpretation}, which it does not \
                 list"
            ),
            Self::RestsOnNoInterpretation { rule_set } => write!(
                formatter,
                "rule set {rule_set} has a failure whose rests_on_interpretation disagrees with \
                 the interpretations it rests on"
            ),
            Self::LenientReadingContradictsClass {
                rule_set,
                interpretation,
            } => write!(
                formatter,
                "rule set {rule_set} has a failure that names the lenient reading of \
                 interpretation {interpretation} against the class its list gives it"
            ),
            Self::LenientVerdictContradictsFailures { rule_set } => write!(
                formatter,
                "rule set {rule_set} has a verdict under the lenient readings that contradicts \
                 its failures"
            ),
            Self::StillForUnknownFailure { rule_set, failure } => write!(
                formatter,
                "a still frame names failure {failure} of rule set {rule_set}, which the report \
                 does not have"
            ),
            Self::StillSizeMismatch { rule_set, failure } => write!(
                formatter,
                "the still frame of failure {failure} of rule set {rule_set} has pixel data that \
                 does not match its size"
            ),
            Self::OutlineOutsideStill { rule_set, failure } => write!(
                formatter,
                "the still frame of failure {failure} of rule set {rule_set} has an outline that \
                 reaches outside it"
            ),
            Self::DuplicateRuleSet { rule_set } => {
                write!(formatter, "rule set {rule_set} appears more than once")
            }
            Self::LimitContradictsKind { rule_set, kind } => write!(
                formatter,
                "rule set {rule_set} has a failure of {} with a limit that kind can't break",
                kind.in_words().to_lowercase()
            ),
            Self::FindingsContradictKind { rule_set } => write!(
                formatter,
                "rule set {rule_set} has a failure or a warning whose findings do not fit its kind \
                 or its area, or a largest flash area that is over its limit, beside a failure of \
                 its kind or given twice"
            ),
            Self::StripePeriodContradictsViewingCondition { rule_set } => write!(
                formatter,
                "rule set {rule_set} has a pattern failure whose stripe periods do not fit the \
                 viewing condition: two figures in cycles per degree under the default one, a \
                 size shown at, a screen stated by its diagonal or a range of distances, one \
                 under a screen stated by its width and height and seen from one distance"
            ),
            Self::DuplicateCountLimit { rule_set } => write!(
                formatter,
                "rule set {rule_set} gives more than one count limit with one kind and effect"
            ),
            Self::NotCovered { id, reason } => write!(
                formatter,
                "the list of what a pass does not cover is wrong about {id}: {reason}"
            ),
            Self::EmptyTimeRange => {
                formatter.write_str("the time range does not end after it starts")
            }
            Self::OutsideTheTimeRange { rule_set } => write!(
                formatter,
                "rule set {rule_set} reports a span that reaches outside the time range"
            ),
        }
    }
}

impl std::error::Error for ReportError {}
