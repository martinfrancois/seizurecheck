//! Checks a video file against photosensitive epilepsy standards, from its path to the report.
//!
//! [`check`] is the whole check that the `seizurecheck` command runs, for a program that shows the
//! results its own way. It gives [`Checked`], which holds the [`Report`] with the verdict of each rule
//! set, or [`NoVerdict`], which says why the file could not be checked in full and whether another
//! file is needed. The command adds its options, the summary and the report files, and no rule that
//! decides whether a file gets a verdict. Why the library is here and what it leaves out:
//! `docs/adr/0582-one-library-function-checks-a-file.md`.
//!
//! From version 1.0.0 the items shown here are the promised Rust interface, with reading a `Report`.
//! Of [`report`] that is the types a `Report` gives and reading them, and nothing else in it. What the
//! promise covers: `docs/adr/0583-from-1-0-0-the-library-promises-only-the-check-of-a-file.md`.
//!
//! ```no_run
//! use seizurecheck::{CheckOptions, RequestedRange, RuleSetId, check};
//!
//! let mut options = CheckOptions::default();
//! options.rule_sets = vec![RuleSetId::Wcag2_3_1, RuleSetId::ItuRBt1702];
//! options.time_range = RequestedRange::between(Some("1:30"), None)?;
//! let checked = check("video.mp4".as_ref(), &options)?;
//! for rule_set in checked.report.rule_sets() {
//!     println!("{}: {:?}", rule_set.short_name, rule_set.verdict);
//! }
//! # Ok::<(), seizurecheck::NoVerdict>(())
//! ```
//!
//! [`report`] has the types of what a `Report` gives, for a program that passes them on:
//!
//! ```
//! use seizurecheck::report::{Failure, RuleSetResult};
//!
//! fn print(rule_set: &RuleSetResult) {
//!     for failure in &rule_set.failures {
//!         println!("{} from {:.2} s", rule_set.short_name, failure.start.seconds());
//!         print_measurements(failure);
//!     }
//! }
//!
//! fn print_measurements(failure: &Failure) {
//!     for measurement in &failure.measurements {
//!         let (measured, limit) = (measurement.measured.value(), measurement.limit.value());
//!         println!("{:?}: {measured}, limit {limit}", measurement.quantity);
//!     }
//! }
//! ```

mod decoder;
mod displays;
mod mapping;
mod marks;
mod memory;
mod no_verdict;
mod presentation;
// Public for the command alone, which is a crate of its own: it can change in any release.
#[doc(hidden)]
pub mod quantity;
mod run;
mod setting_names;
mod steps;
mod stills;
#[doc(hidden)]
pub mod terminal;
#[doc(hidden)]
pub mod time_range;
mod timecode;
mod times;
#[doc(hidden)]
pub fn times_at(what: &str) {
    times::at(what);
}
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
