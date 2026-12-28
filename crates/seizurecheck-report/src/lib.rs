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

use std::fmt::Write as _;

use schemars::generate::SchemaSettings;

mod error;
mod html;
mod model;
mod not_covered;

pub use error::ReportError;
pub use html::{
    MapFrame, Mark, MarkPicture, MarkedPicture, NotMarked, PngSource, Still, StillData, StillImage,
    TRANSITIONS_MAKE_FLASHES, TwoAreas, ValidatedPngDataUri, verdict_counts_in_words,
};
pub use model::{
    Area, BalancedTransitions, CodeValueRange, ColourDescription, Comparison, CountEffect,
    CountLimit, CountScope, CountStretch, Curve, DarkerStateShare, DroppedPictures,
    EmptyFrameSlots, EvidenceNote, Failure, FailureKind, FieldsStopped, FlashMap, FoundIn,
    FrameRate, InputFile, Interpretation, LargestFlashArea, LenientReading, Limit, Measurement,
    Number, PatternFound, PhotometricModel, PresentationFailure, PresentationReport, Quantity,
    RedTransition, Region, Report, RuleSetKind, RuleSetResult, SCHEMA_VERSION, Scan, Sha3Digest,
    SolidAngle, SourceSample, StartLeftOut, StartTimecode, StripePeriod, Time, TimeRange, Timecode,
    TimecodeSource, UncountedPixels, UnstatedLength, Verdict, Video, ViewingCondition,
    WHAT_A_PASS_DOES_NOT_COVER, Warning, WarningKind, Window, WindowSize,
};
pub use not_covered::{NotCovered, NotCoveredId};

/// The address of the page that lists every known case a pass does not cover, at the release
/// tag of a release build and on `main` for any other build, as the HTML report links it.
#[must_use]
pub fn what_a_pass_does_not_cover_url() -> String {
    html::repository_url(WHAT_A_PASS_DOES_NOT_COVER)
}

/// The page that explains the output of seizurecheck, as a path from the repository root.
pub const READING_THE_OUTPUT: &str = "docs/reading-the-output.md";

/// The address of the page that explains the output, at the same Git reference as
/// [`what_a_pass_does_not_cover_url`].
#[must_use]
pub fn reading_the_output_url() -> String {
    html::repository_url(READING_THE_OUTPUT)
}

/// The page that says how to record what a web page draws, as a path from the repository root.
pub const RECORDING_WEB_CONTENT: &str = "docs/recording-web-content.md";

/// The address of the page that says how to record what a web page draws, at the same Git
/// reference as [`what_a_pass_does_not_cover_url`].
#[must_use]
pub fn recording_web_content_url() -> String {
    html::repository_url(RECORDING_WEB_CONTENT)
}

/// The page that says what to change so each kind of failure or warning passes, as a path from
/// the repository root.
pub const FIXING_A_FAILURE: &str = "docs/fixing-a-failure.md";

/// The address of the page that says what to change, at the same Git reference as
/// [`what_a_pass_does_not_cover_url`]. The HTML report links each failure and warning to the
/// section of its kind.
#[must_use]
pub fn fixing_a_failure_url() -> String {
    html::repository_url(FIXING_A_FAILURE)
}

/// The JSON Schema of the JSON report, as the repository publishes it in
/// `crates/seizurecheck-report/schema/report.schema.json`.
#[must_use]
pub fn json_schema() -> String {
    // The report is written and never read here, so the schema describes what is written: every
    // field is there, null where it has nothing to say.
    let schema = SchemaSettings::draft2020_12()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<Report>();
    pretty_json(&schema)
}

/// Writes a value as JSON indented by two spaces, with a final line feed, so that files and
/// command output end the way text files do. Every control character is written as an escape:
/// `serde_json` escapes U+0000 to U+001F, and this U+007F to U+009F, so a file name in the report
/// can't act on a terminal that shows it
/// (`docs/adr/0335-messages-printed-to-a-terminal-replace-control-characters.md`).
fn pretty_json<T: serde::Serialize + ?Sized>(value: &T) -> String {
    // The report types serialise without error: every map key is a string, and no custom
    // serialiser returns an error.
    let mut text = serde_json::to_string_pretty(value).expect("report types always serialise");
    let is_del_or_c1 = |character: char| ('\u{7f}'..='\u{9f}').contains(&character);
    if !text.contains(is_del_or_c1) {
        text.push('\n');
        return text;
    }
    // Outside strings JSON holds only ASCII, so each of these characters is inside a string,
    // where an escape stands for the same character.
    let mut escaped = String::with_capacity(text.len() + 1);
    for character in text.chars() {
        if is_del_or_c1(character) {
            let _ = write!(escaped, "\\u{:04x}", u32::from(character));
        } else {
            escaped.push(character);
        }
    }
    escaped.push('\n');
    escaped
}

pub use model::{
    FieldOrderOrigin, PresentationField, PresentationIntervalOrigin, PresentationModel,
    PresentationOrder,
};

#[cfg(test)]
mod tests {
    use super::pretty_json;

    #[test]
    fn every_control_character_in_a_string_is_written_as_an_escape() {
        let name = "a\u{1b}[2K\u{7f}\u{80}\u{9b}8m\u{9f}\u{a0}\u{e9}";

        let json = pretty_json(&[name]);

        assert_eq!(
            json,
            "[\n  \"a\\u001b[2K\\u007f\\u0080\\u009b8m\\u009f\u{a0}\u{e9}\"\n]\n"
        );
        let read: Vec<String> = serde_json::from_str(&json).expect("the JSON is valid");
        assert_eq!(read, [name]);
    }
}
