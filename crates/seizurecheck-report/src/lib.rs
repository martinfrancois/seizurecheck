//! Reports of seizurecheck: the result of one analysis, written for people and for programs.
//!
//! The crate has its own input model, so it does not depend on the analysis core. The caller
//! fills a [`Report`] with one [`RuleSetResult`] per analysed rule set, plus the input file, the
//! video and the viewing condition, and [`Report::new`] checks that the content is consistent.
//!
//! [`Report::to_json`] writes the JSON form. Its shape is a public contract: the document carries
//! [`SCHEMA_VERSION`], the repository holds the JSON Schema that [`json_schema`] generates, and
//! `docs/adr/` records what counts as a breaking change.
//!
//! [`Report::to_html`] writes one HTML file for people, with the still frames the caller decoded.
//! It holds no script and nothing that moves.
//!
//! The report gives one verdict per rule set and never one across rule sets. It never calls a
//! video safe: a pass means the video meets that rule set's limits as seizurecheck measures them.

#![forbid(unsafe_code)]

mod error;
mod html;
mod model;

pub use error::ReportError;
pub use html::{Still, StillImage};
pub use model::{
    Area, BalancedTransitions, ColourDescription, Comparison, CountEffect, CountLimit, CountScope,
    CountStretch, Curve, DarkerStateShare, EmptyFrameSlots, EvidenceNote, Failure, FailureKind,
    FrameRate, InputFile, Interpretation, LenientReading, Limit, Measurement, Number, PatternFound,
    PhotometricModel, PresentationFailure, PresentationReport, Quantity, Region, Report,
    RuleSetKind, RuleSetResult, SCHEMA_VERSION, Sha3Digest, SourceSample, StripePeriod, Time,
    TimeRange, UncountedPixels, UnstatedLength, Verdict, Video, ViewingCondition,
    WHAT_A_PASS_DOES_NOT_COVER, Warning, WarningKind, Window, WindowSize,
};

/// The address of the page that lists every known case a pass does not cover, at the release
/// tag of a release build and on `main` for any other build, as the HTML report links it.
#[must_use]
pub fn what_a_pass_does_not_cover_url() -> String {
    html::repository_url(WHAT_A_PASS_DOES_NOT_COVER)
}

/// The JSON Schema of the JSON report, as the repository publishes it in
/// `crates/seizurecheck-report/schema/report.schema.json`.
#[must_use]
pub fn json_schema() -> String {
    let schema = schemars::schema_for!(Report);
    pretty_json(&schema)
}

/// Writes a value as JSON indented by two spaces, with a final line feed, so that files and
/// command output end the way text files do.
fn pretty_json<T: serde::Serialize + ?Sized>(value: &T) -> String {
    // The report types serialise without error: every map key is a string, and no custom
    // serialiser returns an error.
    let mut text = serde_json::to_string_pretty(value).expect("report types always serialise");
    text.push('\n');
    text
}

pub use model::{
    FieldOrderOrigin, PresentationField, PresentationIntervalOrigin, PresentationModel,
    PresentationOrder,
};
