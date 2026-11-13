//! A typed reader for the files of Trace's test media.
//!
//! Every structure rejects fields it does not know, so a change in Trace's format stops the
//! reader instead of being skipped. The meaning of each file follows Trace's generator,
//! `generate_frames.py` and `generate_video.py` at the vendored commit.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io::Cursor;

use serde::Deserialize;

use super::{ExpectedResult, KindVerdicts, RuleSet, Verdict};
use crate::definition::Mask;

/// Why a file of Trace's media can't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError {
    message: String,
}

impl FormatError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for FormatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for FormatError {}

/// `video_config.json`: the generator's settings, which every definition inherits.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeneratorConfig {
    /// The codec `OpenCV` writes with, `FFV1`.
    pub codec: String,
    /// The container's file extension, `avi`.
    pub video_extension: String,
    /// How many copies of the first frame come before the sequence.
    pub padding: u32,
    /// A note in the file.
    pub comment1: String,
}

/// One definition, `video_creation/<set>/<test>.json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinitionFile {
    /// Frames per second.
    pub framerate: u32,
    /// The colour model of the masks, the patterns and the background.
    pub colormodel: ColourModel,
    /// The background colour as written, for example `(90,90,90,255)`. Trace's generator treats
    /// it as optional; this reader requires it, as every vendored definition sets it.
    pub bgcolor: String,
    /// The layers, in the order the generator composites them, bottom first.
    pub pattern: Vec<LayerFiles>,
    /// What the definition says the result is. The set's list decides instead; see
    /// [`super::TraceMedia::contradictions`].
    pub expected_result: JsonExpectedResults,
    /// The definition format's version, in newer definitions.
    pub version: Option<String>,
    /// Named stretches of frames that the failure details refer to.
    pub events: Option<BTreeMap<String, Event>>,
    /// Which events make the test fail, per rule set and kind.
    pub failure_details: Option<FailureDetails>,
}

impl DefinitionFile {
    /// The background's R'G'B' code values.
    ///
    /// # Errors
    ///
    /// A [`FormatError`] when `bgcolor` is not four numbers from 0 to 255 in parentheses, or
    /// when its alpha is not 255. The generator composites over the background and keeps only
    /// colour, so a translucent background would need a rule this reader does not have.
    pub fn background(&self) -> Result<[u8; 3], FormatError> {
        let invalid = || FormatError::new(format!("bgcolor {} is not (r,g,b,255)", self.bgcolor));
        let inner = self
            .bgcolor
            .trim()
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(')'))
            .ok_or_else(invalid)?;
        let values = inner
            .split(',')
            .map(|value| value.trim().parse::<u8>())
            .collect::<Result<Vec<u8>, _>>()
            .map_err(|_| invalid())?;
        match values[..] {
            [r, g, b, u8::MAX] => Ok([r, g, b]),
            _ => Err(invalid()),
        }
    }
}

/// The colour models a definition can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ColourModel {
    /// 8-bit sRGB with an alpha channel.
    #[serde(rename = "sRGBA")]
    Srgba,
}

/// One layer of a definition: paths relative to the definition's directory.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerFiles {
    /// The mask, a PNG whose non-transparent pixels the layer covers.
    pub spatial: String,
    /// The pattern, a CSV with one colour per frame.
    pub temporal_color: String,
}

/// The `expected_result` object of a definition, one value per key as written.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonExpectedResults {
    /// ISO 9241-391.
    pub iso: String,
    /// ITU-R BT.1702. The key names an edition "-4" that ITU has not published.
    pub itu_r1702_4: String,
    /// The Ofcom guidance notes.
    pub ofcom2017: String,
    /// The Trace Center 2024 proposal.
    pub trace24: String,
    /// WCAG 2.2 Success Criterion 2.3.1.
    pub wcag2_2: String,
}

impl JsonExpectedResults {
    /// The value written for a rule set, or `None` for NHK/JBA, which has no key.
    #[must_use]
    pub fn for_rule_set(&self, rule_set: RuleSet) -> Option<&str> {
        match rule_set {
            RuleSet::ItuR => Some(&self.itu_r1702_4),
            RuleSet::Ofcom => Some(&self.ofcom2017),
            RuleSet::Iso => Some(&self.iso),
            RuleSet::Wcag => Some(&self.wcag2_2),
            RuleSet::Trace2024 => Some(&self.trace24),
            RuleSet::NhkJba => None,
        }
    }
}

/// Reads a value of `expected_result`: the verdict, and per kind where the value names one.
/// `None` for a value that is not one of Trace's words, such as `s`.
pub(crate) fn json_verdict(value: &str) -> Option<(Verdict, Option<KindVerdicts>)> {
    let kinds = |luminance, red| Some(KindVerdicts { luminance, red });
    match value {
        "pass" => Some((Verdict::Pass, kinds(Verdict::Pass, Verdict::Pass))),
        "fail" => Some((Verdict::Fail, None)),
        "fail_luminance" => Some((Verdict::Fail, kinds(Verdict::Fail, Verdict::Pass))),
        "fail_red" => Some((Verdict::Fail, kinds(Verdict::Pass, Verdict::Fail))),
        "fail_both" => Some((Verdict::Fail, kinds(Verdict::Fail, Verdict::Fail))),
        _ => None,
    }
}

/// A named stretch of frames in a definition.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// What kind of flash the event is.
    #[serde(rename = "type")]
    pub kind: EventKind,
    /// The first frame, counted in the pattern.
    #[serde(rename = "firstFrame")]
    pub first_frame: u32,
    /// The last frame, where given.
    #[serde(rename = "lastFrame")]
    pub last_frame: Option<u32>,
}

/// The kinds of event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    /// A luminance flash.
    Luminance,
    /// A red flash.
    Red,
}

/// The `failure_details` object: per rule set key, which events fail it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FailureDetails {
    /// ISO 9241-391.
    pub iso: Option<KindDetails>,
    /// ITU-R BT.1702.
    pub itu_r1702_4: Option<KindDetails>,
    /// The Ofcom guidance notes.
    pub ofcom2017: Option<KindDetails>,
    /// The Trace Center 2024 proposal.
    pub trace24: Option<KindDetails>,
    /// WCAG 2.2 Success Criterion 2.3.1.
    pub wcag2_2: Option<KindDetails>,
}

/// Failure details for one rule set.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindDetails {
    /// Luminance flashes.
    pub luminance: KindDetail,
    /// Red flashes.
    pub red: KindDetail,
}

/// Failure details for one rule set and kind.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindDetail {
    /// Whether flashes of this kind make the test fail.
    pub present: bool,
    /// The events that do.
    pub event_ids: Option<Vec<String>>,
}

/// One row of a pattern CSV.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PatternRow {
    /// A row number, which the generator ignores.
    #[serde(rename = "sRGBA")]
    _index: u32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
    /// Trace's note of the colour's relative luminance in some patterns, a number or `n/a`,
    /// which the generator ignores.
    #[serde(rename = "Y")]
    _relative_luminance: Option<String>,
}

/// One row of a set's list.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListRow {
    filename: String,
    pass: ListBool,
    dimension: String,
}

/// One row of a combined set's list. The headers say `pass_luminance` and `pass_red`, but
/// `TRUE` marks the kind that fails: `f003_001fb` reads `TRUE,TRUE,fail_both`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CombinedListRow {
    filename: String,
    #[serde(rename = "pass_luminance")]
    luminance_fails: ListBool,
    #[serde(rename = "pass_red")]
    red_fails: ListBool,
    dimension: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum ListBool {
    #[serde(rename = "TRUE")]
    True,
    #[serde(rename = "FALSE")]
    False,
}

/// One row of a set's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEntry {
    /// The test's name, which is also the definition's file name without `.json`.
    pub filename: String,
    /// The expected result the row states.
    pub expected: ExpectedResult,
}

/// Reads `video_config.json`.
///
/// # Errors
///
/// A [`FormatError`] when the text is not the expected JSON object.
pub fn read_generator_config(json: &str) -> Result<GeneratorConfig, FormatError> {
    serde_json::from_str(json).map_err(|error| FormatError::new(error.to_string()))
}

/// Reads a definition.
///
/// # Errors
///
/// A [`FormatError`] when the text is not a definition, including when it has a field the
/// format does not know.
pub fn read_definition(json: &str) -> Result<DefinitionFile, FormatError> {
    serde_json::from_str(json).map_err(|error| FormatError::new(error.to_string()))
}

/// Reads a pattern: per frame, the colour the layer shows, or `None` where the row's alpha is 0
/// and the generator leaves the layer undrawn.
///
/// # Errors
///
/// A [`FormatError`] for a malformed row, a column the format does not know, or an alpha other
/// than 0 or 255. The generator would blend a partial alpha; no Trace pattern has one.
pub fn read_pattern(csv: &[u8]) -> Result<Vec<Option<[u8; 3]>>, FormatError> {
    csv::Reader::from_reader(csv)
        .deserialize::<PatternRow>()
        .map(|row| {
            let row = row.map_err(|error| FormatError::new(error.to_string()))?;
            match row.a {
                0 => Ok(None),
                u8::MAX => Ok(Some([row.r, row.g, row.b])),
                alpha => Err(FormatError::new(format!(
                    "alpha {alpha} is neither 0 nor 255"
                ))),
            }
        })
        .collect()
}

/// Reads a set's list, in either of its two layouts.
///
/// # Errors
///
/// A [`FormatError`] for a malformed row or a column the layout does not know.
pub fn read_list(csv: &[u8]) -> Result<Vec<ListEntry>, FormatError> {
    let mut reader = csv::Reader::from_reader(csv);
    let combined = reader
        .headers()
        .map_err(|error| FormatError::new(error.to_string()))?
        .iter()
        .any(|header| header == "pass_luminance");
    if combined {
        reader
            .deserialize::<CombinedListRow>()
            .map(|row| {
                let row = row.map_err(|error| FormatError::new(error.to_string()))?;
                let kinds = KindVerdicts {
                    luminance: failing_if(row.luminance_fails),
                    red: failing_if(row.red_fails),
                };
                let verdict = if kinds.luminance == Verdict::Fail || kinds.red == Verdict::Fail {
                    Verdict::Fail
                } else {
                    Verdict::Pass
                };
                Ok(ListEntry {
                    filename: row.filename,
                    expected: ExpectedResult::new(verdict, Some(kinds), row.dimension),
                })
            })
            .collect()
    } else {
        reader
            .deserialize::<ListRow>()
            .map(|row| {
                let row = row.map_err(|error| FormatError::new(error.to_string()))?;
                let verdict = match row.pass {
                    ListBool::True => Verdict::Pass,
                    ListBool::False => Verdict::Fail,
                };
                Ok(ListEntry {
                    filename: row.filename,
                    expected: ExpectedResult::new(verdict, None, row.dimension),
                })
            })
            .collect()
    }
}

fn failing_if(marked: ListBool) -> Verdict {
    match marked {
        ListBool::True => Verdict::Fail,
        ListBool::False => Verdict::Pass,
    }
}

/// Reads a mask PNG the way the generator does: Pillow converts it to RGBA, and every pixel
/// whose alpha is not 0 is covered. Anti-aliased edges, with alphas from 32 to 191 in Trace's
/// masks, count as covered in full.
///
/// # Errors
///
/// A [`FormatError`] when the bytes are not a PNG this reader supports: 16-bit PNGs are
/// rejected because no Trace mask uses them.
///
/// # Panics
///
/// Only on a target whose `usize` is narrower than 32 bits.
pub fn read_mask(png: &[u8]) -> Result<Mask, FormatError> {
    let png_error = |error: png::DecodingError| FormatError::new(error.to_string());
    let mut decoder = png::Decoder::new(Cursor::new(png));
    // Palette entries, transparency chunks and depths below 8 bits become plain 8-bit samples.
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(png_error)?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| FormatError::new("the PNG is too large"))?;
    let mut buffer = vec![0; size];
    let info = reader.next_frame(&mut buffer).map_err(png_error)?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err(FormatError::new(format!(
            "a mask of bit depth {:?} is not supported",
            info.bit_depth
        )));
    }
    let channels = info.color_type.samples();
    let alpha = match info.color_type {
        png::ColorType::GrayscaleAlpha | png::ColorType::Rgba => Some(channels - 1),
        _ => None,
    };
    let width = usize::try_from(info.width).expect("a u32 fits in usize");
    let covered = buffer[..info.buffer_size()]
        .chunks_exact(info.line_size)
        .flat_map(|line| line[..width * channels].chunks_exact(channels))
        .map(|pixel| alpha.is_none_or(|index| pixel[index] != 0))
        .collect();
    Mask::new(info.width, info.height, covered).map_err(|error| FormatError::new(error.to_string()))
}
