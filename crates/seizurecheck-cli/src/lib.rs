//! Checks a video file against photosensitive epilepsy standards, from its path to the report.
//!
//! This library is an internal part of the `seizurecheck` command, which calls [`check_with`]. It gives
//! [`Checked`], which holds the [`Report`] with the verdict of each rule set, or [`NoVerdict`], which says
//! why the file could not be checked in full and whether another file is needed. The command adds its
//! options, the summary and the report files, and no rule that decides whether a file gets a verdict. Why the
//! library is here and what it leaves out: `docs/adr/0582-one-library-function-checks-a-file.md`.
//!
//! Any release can change every item here. Another program starts the command and reads its exit code and
//! its JSON report: `docs/adr/0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md`.

mod colours;
mod decoder;
mod displays;
mod fingerprint;
mod mapping;
mod marks;
mod memory;
mod no_verdict;
mod presentation;
// Public for the command alone, which is a crate of its own.
#[doc(hidden)]
pub mod quantity;
mod run;
mod setting_names;
mod shapes;
mod steps;
mod stills;
#[doc(hidden)]
pub mod terminal;
#[doc(hidden)]
pub mod time_range;
mod timecode;
mod waiting;

#[doc(hidden)]
pub use mapping::offered_rule_sets;
pub use no_verdict::{EXIT_FAIL, EXIT_PASS, EXIT_REFUSED, EXIT_UNFINISHED, NoVerdict};
pub use run::{CheckOptions, Checked, HtmlWriter, check, check_with};
pub use seizurecheck_core::rule_set::RuleSetId;
pub use seizurecheck_core::viewing_condition::{
    Distance, Length, LengthUnit, Screen, ViewingCondition, ViewingConditionError,
};
pub use seizurecheck_report::{self as report, Report, ReportError, Verdict};
#[doc(hidden)]
pub use setting_names::SettingNames;
pub use steps::{Progress, Silent};
pub use time_range::RequestedRange;
