use std::fmt;

/// Why a report was refused. Each case is a contradiction in what the caller passed, so the
/// report would mislead a reader if it were written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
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
    /// A failure or a warning names an interpretation that its rule set does not list.
    UnlistedInterpretation {
        /// The rule set's identifier.
        rule_set: String,
        /// The interpretation's identifier.
        interpretation: String,
    },
    /// A failure says it rests on an interpretation alone but names none.
    RestsOnNoInterpretation {
        /// The rule set's identifier.
        rule_set: String,
    },
    /// Two entries have the same rule set.
    DuplicateRuleSet {
        /// The rule set's identifier.
        rule_set: String,
    },
}

impl fmt::Display for ReportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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
                "rule set {rule_set} has a failure that rests on an interpretation alone but names \
                 none"
            ),
            Self::DuplicateRuleSet { rule_set } => {
                write!(formatter, "rule set {rule_set} appears more than once")
            }
        }
    }
}

impl std::error::Error for ReportError {}
