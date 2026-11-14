//! The report's input model. The field names and their order are the JSON contract, and the
//! doc comments become the descriptions in the published schema.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::num::{NonZeroU32, NonZeroU64};

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Serialize, Serializer};

use crate::ReportError;

/// The version of the JSON report's schema, `MAJOR.MINOR`. A breaking change raises the major
/// number and an addition the minor number; the rule is in
/// `docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md`.
pub const SCHEMA_VERSION: &str = "2.0";

/// The report of one analysis of one video file: one entry per analysed rule set, and no verdict
/// across rule sets.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[schemars(title = "psecheck report")]
pub struct Report {
    schema_version: SchemaVersion,
    /// The version of psecheck that wrote the report.
    pub(crate) tool_version: String,
    pub(crate) input: InputFile,
    pub(crate) video: Video,
    /// The part of the file the verdicts cover, or null when they cover the whole file. Added in
    /// schema version 2.0.
    pub(crate) time_range: Option<TimeRange>,
    pub(crate) viewing_condition: ViewingCondition,
    /// What psecheck does not check yet, for example regular patterns before it checks them. A
    /// pass says nothing about these. Added in schema version 1.2.
    pub(crate) not_checked: Vec<String>,
    /// One entry per analysed rule set, in the order they were analysed.
    pub(crate) rule_sets: Vec<RuleSetResult>,
}

impl Report {
    /// Builds a report and checks that its content is consistent. Without these checks a
    /// mapping mistake would write a report that contradicts itself; the reasons are in
    /// `docs/adr/0061-report-crate-has-its-own-input-model.md`.
    ///
    /// # Errors
    ///
    /// Returns a [`ReportError`] when the input file's name holds a directory, a verdict
    /// contradicts its failures, a span ends before it starts, a failure or warning relies on an
    /// interpretation its rule set does not list, a failure rests on an interpretation alone but
    /// names none, two stretches of one kind overlap, a rule set gives two count limits for one
    /// kind, or a rule set appears twice.
    pub fn new(
        tool_version: impl Into<String>,
        input: InputFile,
        video: Video,
        viewing_condition: ViewingCondition,
        not_checked: Vec<String>,
        rule_sets: Vec<RuleSetResult>,
    ) -> Result<Self, ReportError> {
        if input.name.contains(['/', '\\']) {
            return Err(ReportError::NameHoldsDirectory { name: input.name });
        }
        let mut seen = std::collections::BTreeSet::new();
        for rule_set in &rule_sets {
            if !seen.insert(rule_set.id.as_str()) {
                return Err(ReportError::DuplicateRuleSet {
                    rule_set: rule_set.id.clone(),
                });
            }
            rule_set.check()?;
        }
        Ok(Self {
            schema_version: SchemaVersion,
            tool_version: tool_version.into(),
            input,
            video,
            viewing_condition,
            not_checked,
            rule_sets,
            time_range: None,
        })
    }

    /// The same report, with verdicts that cover `range` of the file only.
    ///
    /// # Errors
    ///
    /// [`ReportError::EmptyTimeRange`] when the range does not end after it starts, and
    /// [`ReportError::OutsideTheTimeRange`] when a failure, a warning or a stretch of the
    /// transition count reaches outside it.
    pub fn of_time_range(mut self, range: TimeRange) -> Result<Self, ReportError> {
        if !range.to.is_after(range.from) {
            return Err(ReportError::EmptyTimeRange);
        }
        for rule_set in &self.rule_sets {
            let outside = rule_set
                .spans()
                .any(|(start, end)| range.from.is_after(start) || end.is_after(range.to));
            if outside {
                return Err(ReportError::OutsideTheTimeRange {
                    rule_set: rule_set.id.clone(),
                });
            }
        }
        self.time_range = Some(range);
        Ok(self)
    }

    /// The report as a JSON document: keys in a fixed order, indented by two spaces, ending in a
    /// line feed. Equal reports give equal bytes on every platform.
    #[must_use]
    pub fn to_json(&self) -> String {
        crate::pretty_json(self)
    }
}

/// Serialises as [`SCHEMA_VERSION`], so a report can't carry any other version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SchemaVersion;

impl Serialize for SchemaVersion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(SCHEMA_VERSION)
    }
}

impl JsonSchema for SchemaVersion {
    fn schema_name() -> Cow<'static, str> {
        "SchemaVersion".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "The version of this schema, MAJOR.MINOR. The major number goes up \
                            with a breaking change, the minor number with an addition.",
            "type": "string",
            "const": SCHEMA_VERSION,
        })
    }
}

/// The analysed file, identified without its location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct InputFile {
    /// The file name without any directory.
    pub name: String,
    /// The file's size in bytes.
    pub size_bytes: u64,
    /// The SHA3-256 fingerprint of the file's bytes.
    pub sha3_256: Sha3Digest,
}

/// A SHA3-256 digest, written as 64 lowercase hexadecimal digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sha3Digest(pub [u8; 32]);

impl std::fmt::Display for Sha3Digest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl Serialize for Sha3Digest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl JsonSchema for Sha3Digest {
    fn schema_name() -> Cow<'static, str> {
        "Sha3Digest".into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A SHA3-256 digest as 64 lowercase hexadecimal digits.",
            "type": "string",
            "pattern": "^[0-9a-f]{64}$",
        })
    }
}

/// A part of the file, in time from its first frame. The verdicts of a report with a time range
/// cover the frames shown from `from` to `to`, both included, and say nothing about the rest of
/// the file. Added in schema version 2.0.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct TimeRange {
    /// Where the range starts.
    pub from: Time,
    /// Where the range ends.
    pub to: Time,
    /// How long before `from` the analysis started to read, so that every window of a rule set
    /// that ends inside the range saw what it looks back over. The verdicts are those of a video
    /// that begins with the frame on screen then, so the whole file can give another result in
    /// the range. Nothing found before `from` is reported.
    pub margin_before: Time,
    /// How long after `to` the analysis went on reading, for the rule sets that decide a frame
    /// only once the frames after it are known. Nothing found there is reported.
    pub margin_after: Time,
}

/// What was decoded from the file.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Video {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// From the start of the first frame to the end of the last, or null when decoding stopped
    /// after a time range that ended before the file did. Null allowed since schema version 2.0.
    pub duration: Option<Time>,
    /// The colour description the analysis used.
    pub colour: ColourDescription,
}

/// The colour description the analysis used, by the names the decoder gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ColourDescription {
    /// Colour primaries, for example `bt709` or `bt2020`.
    pub primaries: String,
    /// Transfer function, for example `bt709`, `smpte2084` (PQ) or `arib-std-b67` (HLG).
    pub transfer: String,
    /// Matrix from `Y'CbCr` to `R'G'B'`, for example `bt709`, or `rgb` for RGB input.
    pub matrix: String,
    /// Code value range: `limited` or `full`.
    pub range: String,
}

/// The screen size and viewing distance the verdicts assume. Flash area under WCAG and the
/// Trace proposal and the pattern checks depend on it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum ViewingCondition {
    /// The user stated no viewing condition, so psecheck used its default: the video full screen
    /// on a display of the given size in CSS pixels, and patterns seen from the given number of
    /// picture heights. Verdicts that depend on the viewing condition rest on these values, and
    /// whoever shows them must say so (`docs/adr/0021-viewing-condition-default-with-override.md`).
    Default {
        /// Width of the assumed display in CSS pixels.
        display_width_css_px: u32,
        /// Height of the assumed display in CSS pixels.
        display_height_css_px: u32,
        /// Viewing distance for pattern checks, in picture heights.
        pattern_viewing_distance_picture_heights: Number,
    },
    /// The user stated the screen and the viewing distance.
    Stated {
        /// Width of the screen's picture in millimetres.
        screen_width_mm: u32,
        /// Height of the screen's picture in millimetres.
        screen_height_mm: u32,
        /// Distance from the viewer's eyes to the screen in millimetres.
        viewing_distance_mm: u32,
    },
}

/// The result of one rule set.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RuleSetResult {
    /// Stable identifier of the rule set, for example `itu-r-bt1702-3`.
    pub id: String,
    /// The standard and edition, or the proposal, as a reader knows it.
    pub name: String,
    /// Whether the rule set is a published standard or a proposal.
    pub kind: RuleSetKind,
    /// The rule set's analysis version: it goes up whenever a change could alter any verdict
    /// against it.
    pub analysis_version: u32,
    /// Pass or fail against this rule set. A fail lists at least one failure; a pass lists none.
    pub verdict: Verdict,
    /// True for a provisional verdict: one against a standard whose published text psecheck has
    /// not read.
    pub provisional: bool,
    /// Where and why the video broke the rule set's limits.
    pub failures: Vec<Failure>,
    /// Findings that don't change the verdict.
    pub warnings: Vec<Warning>,
    /// Every interpretation the verdict relied on.
    pub interpretations: Vec<Interpretation>,
    /// Per kind, the stretches of time in which the count this rule set compares with its limit
    /// was above zero. The count is the number of transitions within the last second that the
    /// rule set's flash area reached. Stretches where it was zero are left out.
    pub transition_counts: Vec<CountStretch>,
    /// Per kind the rule set counts, the count above which it fails when the flash area is large
    /// enough, at most one per kind. Added in schema version 1.1.
    pub count_limits: Vec<CountLimit>,
    /// Whether `transition_counts` covers the whole video or only the failures. Added in schema
    /// version 1.2.
    pub transition_counts_scope: CountScope,
    /// The window the area limit was measured in, in pixels of the frame, or null for a rule set
    /// that measures the whole frame. It depends on the viewing condition. Added in schema version
    /// 1.2.
    pub window: Option<WindowSize>,
    /// How the analysis turned the stored colour values into light for this verdict. Added in
    /// schema version 1.2.
    pub photometric_model: PhotometricModel,
    /// Statements that a limit of this rule set has little published evidence behind it. Added in
    /// schema version 1.2.
    pub evidence_notes: Vec<EvidenceNote>,
    /// Whether the rule set's text has a rule on regular patterns. Where it has none, as in WCAG
    /// 2.3.1 and the Trace Center 2024 proposal, the verdict says nothing about patterns. Added
    /// in schema version 1.3.
    pub pattern_rule: bool,
}

impl RuleSetResult {
    /// The start and end of every failure, warning and stretch of the transition count.
    fn spans(&self) -> impl Iterator<Item = (Time, Time)> + '_ {
        self.failures
            .iter()
            .map(|failure| (failure.start, failure.end))
            .chain(
                self.warnings
                    .iter()
                    .map(|warning| (warning.start, warning.end)),
            )
            .chain(
                self.transition_counts
                    .iter()
                    .map(|stretch| (stretch.start, stretch.end)),
            )
    }

    /// Checks the rules [`Report::new`] documents for one entry.
    fn check(&self) -> Result<(), ReportError> {
        if (self.verdict == Verdict::Fail) == self.failures.is_empty() {
            return Err(ReportError::VerdictContradictsFailures {
                rule_set: self.id.clone(),
            });
        }
        if self
            .failures
            .iter()
            .any(|failure| failure.rests_on_interpretation && failure.interpretations.is_empty())
        {
            return Err(ReportError::RestsOnNoInterpretation {
                rule_set: self.id.clone(),
            });
        }
        if self.has_two_limits_for_one_kind() {
            return Err(ReportError::DuplicateCountLimit {
                rule_set: self.id.clone(),
            });
        }
        for (start, end) in self.spans() {
            if start.is_after(end) {
                return Err(ReportError::EndBeforeStart {
                    rule_set: self.id.clone(),
                });
            }
        }
        if self.has_overlapping_stretches() {
            return Err(ReportError::OverlappingStretches {
                rule_set: self.id.clone(),
            });
        }
        let relied_on = self
            .failures
            .iter()
            .flat_map(|failure| &failure.interpretations)
            .chain(
                self.warnings
                    .iter()
                    .flat_map(|warning| &warning.interpretations),
            );
        for interpretation in relied_on {
            if !self
                .interpretations
                .iter()
                .any(|listed| &listed.id == interpretation)
            {
                return Err(ReportError::UnlistedInterpretation {
                    rule_set: self.id.clone(),
                    interpretation: interpretation.clone(),
                });
            }
        }
        Ok(())
    }

    /// Whether two stretches of one kind overlap, which would give two counts at one time.
    fn has_overlapping_stretches(&self) -> bool {
        let mut stretches: Vec<&CountStretch> = self.transition_counts.iter().collect();
        stretches.sort_by(|first, second| {
            first
                .kind
                .cmp(&second.kind)
                .then_with(|| first.start.cmp_exact(second.start))
                .then_with(|| first.end.cmp_exact(second.end))
        });
        stretches
            .windows(2)
            .any(|pair| pair[0].kind == pair[1].kind && pair[0].end.is_after(pair[1].start))
    }

    fn has_two_limits_for_one_kind(&self) -> bool {
        for (index, limit) in self.count_limits.iter().enumerate() {
            if self.count_limits[..index]
                .iter()
                .any(|earlier| earlier.kind == limit.kind)
            {
                return true;
            }
        }
        false
    }
}

/// The photometric model of a verdict: the curve from code values to light, and the brightest
/// light it gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PhotometricModel {
    /// The curve the code values were read with.
    pub curve: Curve,
    /// The white of an SDR curve, or the peak of an HDR one, in cd/m2.
    pub peak_cd_m2: u32,
}

/// A curve from code values to the light of a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    /// The sRGB transfer function of IEC 61966-2-1.
    Srgb,
    /// The reference display of ITU-R BT.1886.
    Bt1886,
    /// The voltage table of the Ofcom Guidance Notes, Section 2, Annex 1.
    OfcomTable,
    /// The PQ curve of ITU-R BT.2100, at the absolute luminance it codes.
    Pq,
    /// HLG on the reference display of ITU-R BT.2100.
    Hlg,
}

/// Which stretches of time `transition_counts` covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CountScope {
    /// Every stretch in which the count was above zero.
    WholeVideo,
    /// Only the failures, with the count during each. Outside them the count may have been
    /// above zero and at or below the limit.
    FailuresOnly,
}

/// The size of a window in pixels of the frame. It can be larger than the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct WindowSize {
    /// Width in pixels.
    pub width: NonZeroU32,
    /// Height in pixels.
    pub height: NonZeroU32,
}

impl WindowSize {
    fn pixels(self) -> u64 {
        u64::from(self.width.get()) * u64::from(self.height.get())
    }
}

/// A statement that a limit's number has little published evidence behind it. It is not an
/// interpretation: the number can be a standard's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct EvidenceNote {
    /// Stable identifier.
    pub id: String,
    /// What a reader is told, in one sentence.
    pub summary: String,
    /// Path of the decision record with the sources, in the psecheck repository.
    pub record: String,
}

/// Whether a rule set belongs to a published standard or to a proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuleSetKind {
    /// A published standard.
    Standard,
    /// A proposal, such as the Trace Center 2024 proposal, which is not a standard.
    Proposal,
}

/// A pass or fail of the video against one rule set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// The video meets the rule set's limits as psecheck measures them.
    Pass,
    /// The video breaks at least one of the rule set's limits.
    Fail,
}

/// One place where the video broke a rule set's limit.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Failure {
    /// What failed.
    pub kind: FailureKind,
    /// The clause of the rule set's text that the video broke.
    pub clause: String,
    /// When the failure starts.
    pub start: Time,
    /// When the failure ends.
    pub end: Time,
    /// Every measured value next to its limit.
    pub measurements: Vec<Measurement>,
    /// The flash area, or the pattern's area, at the failure's peak.
    pub area: Area,
    /// Identifiers of the interpretations this failure relied on.
    pub interpretations: Vec<String>,
    /// True when the failure exists only because of an interpretation: under the lenient
    /// reading the video would not fail here. Such a failure names at least one interpretation.
    pub rests_on_interpretation: bool,
}

/// What a failure or a stretch of the transition count is about.
// The order of the variants is the order the HTML report draws the kinds in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// Flashes of luminance.
    LuminanceFlash,
    /// Flashes to or from saturated red.
    RedFlash,
    /// Abrupt changes of the whole picture, as the NHK/JBA guideline, revision of 1 April 2020,
    /// counts them.
    SceneChange,
    /// A regular pattern that neither changes nor flows, over the limit for stationary patterns.
    /// Added in schema version 1.3.
    StationaryPattern,
    /// A regular pattern that changes direction, oscillates, flashes or reverses its contrast,
    /// over the limit for changing patterns. Added in schema version 1.3.
    ChangingPattern,
}

/// A measured value next to the limit it broke.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Measurement {
    /// What was measured.
    pub quantity: Quantity,
    /// The measured value.
    pub measured: Number,
    /// True when the analysis stopped counting at the measured value, so the true value can be
    /// higher. Added in schema version 1.2.
    pub lower_bound: bool,
    /// The rule set's limit.
    pub limit: Number,
    /// How the measured value breaks the limit.
    pub comparison: Comparison,
}

/// A measured quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Quantity {
    /// Transitions within one second. Two transitions make one flash.
    TransitionsInOneSecond,
    /// Scene changes within one second.
    SceneChangesInOneSecond,
    /// How long a state lasted, in seconds.
    DurationSeconds,
    /// Light-dark pairs of stripes in a pattern. Added in schema version 1.3.
    StripePairs,
}

/// How a measured value breaks its limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    /// The value breaks the limit when it is larger than the limit.
    MoreThan,
    /// The value breaks the limit when it equals or exceeds the limit.
    AtLeast,
}

/// A flash area or a pattern's area: pixels and their share of the region they were measured in.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Area {
    /// Pixels of the area inside the region.
    pub(crate) pixels: u32,
    /// Where the area was measured.
    pub(crate) region: Region,
    /// Pixels in the region.
    pub(crate) region_pixels: u64,
    /// `pixels` divided by `region_pixels`.
    pub(crate) share: Number,
    /// The rule set's limit as a share of the region. A rule set that fails when any pixel
    /// exceeds its count, such as the Trace 2024 proposal, has the limit 0 with `more_than`.
    pub(crate) limit: Number,
    /// How the share breaks the limit.
    pub(crate) comparison: Comparison,
}

impl Area {
    /// An area measured against the whole frame.
    #[must_use]
    pub fn whole_frame(
        pixels: u32,
        frame_pixels: NonZeroU32,
        limit: Number,
        comparison: Comparison,
    ) -> Self {
        Self::new(
            pixels,
            Region::WholeFrame,
            u64::from(frame_pixels.get()),
            limit,
            comparison,
        )
    }

    /// An area measured inside a window, such as WCAG's 341 x 256 field.
    #[must_use]
    pub fn window(pixels: u32, window: Window, limit: Number, comparison: Comparison) -> Self {
        let region_pixels = u64::from(window.width.get()) * u64::from(window.height.get());
        Self::new(
            pixels,
            Region::Window(window),
            region_pixels,
            limit,
            comparison,
        )
    }

    /// An area measured inside a window that reaches past the edge of the frame. `placed` is
    /// the part inside the frame, and the share is taken of the pixels of the `whole` window,
    /// because the area limit is a share of the whole window.
    #[must_use]
    pub fn part_of_window(
        pixels: u32,
        placed: Window,
        whole: WindowSize,
        limit: Number,
        comparison: Comparison,
    ) -> Self {
        Self::new(
            pixels,
            Region::Window(placed),
            whole.pixels(),
            limit,
            comparison,
        )
    }

    fn new(
        pixels: u32,
        region: Region,
        region_pixels: u64,
        limit: Number,
        comparison: Comparison,
    ) -> Self {
        Self {
            pixels,
            region,
            region_pixels,
            share: Number::ratio(u64::from(pixels), region_pixels),
            limit,
            comparison,
        }
    }
}

/// Where an area was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Region {
    /// The whole frame.
    WholeFrame,
    /// A window inside the frame.
    Window(Window),
}

/// A rectangle of pixels inside the frame, from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Window {
    /// Column of the left edge, 0 at the frame's left.
    pub x: u32,
    /// Row of the top edge, 0 at the frame's top.
    pub y: u32,
    /// Width in pixels.
    pub width: NonZeroU32,
    /// Height in pixels.
    pub height: NonZeroU32,
}

/// A finding that doesn't change the verdict.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Warning {
    /// What the warning is about.
    pub kind: WarningKind,
    /// The clause of the rule set's text it refers to.
    pub clause: String,
    /// When it starts.
    pub start: Time,
    /// When it ends.
    pub end: Time,
    /// Identifiers of the interpretations it relied on.
    pub interpretations: Vec<String>,
}

/// What a warning is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WarningKind {
    /// Extended flashing: flashing near the rule set's limits that fills at least 80% of a
    /// five-second span. The texts mention it and set no limit, so it never changes a verdict.
    ExtendedFlashing,
    /// The verdict is a pass under the relaxed tier of rule 1 (3) of the NHK/JBA guideline,
    /// revision of 1 April 2020.
    RelaxedTier,
    /// No pattern is over an area limit, but the patterns of a frame together are. Added in
    /// schema version 1.3.
    PatternsAddUp,
    /// For 0.5 s or longer, stripes over 25% of the frame were not counted, because they do not
    /// continue from one line to the next or cross like a checkerboard. Added in schema version
    /// 1.3.
    UncountedPattern,
    /// A pattern over 25% of the frame flows smoothly in one direction, which the text exempts.
    /// Added in schema version 1.3.
    FlowingPattern,
    /// A pattern over 25% of the frame left before it had been on screen for 0.5 s, a time the
    /// text does not state. Added in schema version 1.3.
    ShortPattern,
}

/// A named, documented choice of a measurable value where a standard bans something without
/// saying how to measure it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Interpretation {
    /// Stable identifier.
    pub id: String,
    /// What was chosen, in one line.
    pub title: String,
    /// Path of the decision record in the psecheck repository.
    pub record: String,
}

/// A stretch of time in which a rule set's transition count was constant and above zero.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct CountStretch {
    /// What was counted.
    pub kind: FailureKind,
    /// When the stretch starts.
    pub start: Time,
    /// When it ends.
    pub end: Time,
    /// The count during the stretch.
    pub count: u32,
}

/// The count above which a rule set fails, for one kind of count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CountLimit {
    /// What is counted.
    pub kind: FailureKind,
    /// A count above this value fails when the flash area is large enough.
    pub limit: u32,
}

/// A time from the start of the video, exact as a fraction of seconds and also in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct Time {
    /// The time in seconds, `numerator / denominator`, for reading.
    seconds: Number,
    /// Numerator of the exact time in seconds.
    numerator: u64,
    /// Denominator of the exact time in seconds.
    denominator: NonZeroU64,
}

impl Time {
    /// The time `numerator / denominator` seconds, for example a frame's presentation timestamp
    /// times its stream's time base.
    #[must_use]
    pub fn new(numerator: u64, denominator: NonZeroU64) -> Self {
        Self {
            seconds: Number::ratio(numerator, denominator.get()),
            numerator,
            denominator,
        }
    }

    /// The time in whole hundredths of a second, rounded down.
    pub(crate) fn hundredths(self) -> u64 {
        let hundredths = u128::from(self.numerator) * 100 / u128::from(self.denominator.get());
        u64::try_from(hundredths).unwrap_or(u64::MAX)
    }

    /// The time in whole thousandths of a second, rounded up.
    pub(crate) fn thousandths_rounded_up(self) -> u64 {
        let thousandths =
            (u128::from(self.numerator) * 1_000).div_ceil(u128::from(self.denominator.get()));
        u64::try_from(thousandths).unwrap_or(u64::MAX)
    }

    /// The time in seconds, for drawing.
    pub(crate) fn seconds(self) -> f64 {
        self.seconds.0
    }

    /// Whether `self` is a later time than `other`, compared exactly.
    pub(crate) fn is_after(self, other: Self) -> bool {
        self.cmp_exact(other) == Ordering::Greater
    }

    /// `self` minus `other`, or 0 when `other` is the later time. Exact while the result's
    /// denominator, the product of the two, fits in 64 bits, and rounded down to whole
    /// nanoseconds when it does not.
    pub(crate) fn saturating_sub(self, other: Self) -> Self {
        if !self.is_after(other) {
            return Self::new(0, NonZeroU64::MIN);
        }
        let (one, two) = (
            u128::from(self.denominator.get()),
            u128::from(other.denominator.get()),
        );
        let numerator = u128::from(self.numerator) * two - u128::from(other.numerator) * one;
        let denominator = one * two;
        match (u64::try_from(numerator), u64::try_from(denominator)) {
            (Ok(numerator), Ok(denominator)) => Self::new(
                numerator,
                NonZeroU64::new(denominator).expect("a product of two nonzero numbers"),
            ),
            _ => Self::new(
                u64::try_from(numerator * 1_000_000_000 / denominator).unwrap_or(u64::MAX),
                NonZeroU64::new(1_000_000_000).expect("not 0"),
            ),
        }
    }

    /// Orders two times exactly, so that 1/2 s and 2/4 s are the same time. The derived
    /// equality compares the fractions' parts, so `Time` has no `Ord`.
    pub(crate) fn cmp_exact(self, other: Self) -> Ordering {
        (u128::from(self.numerator) * u128::from(other.denominator.get()))
            .cmp(&(u128::from(other.numerator) * u128::from(self.denominator.get())))
    }
}

/// A finite number. JSON has no infinity or NaN, so the report holds none. A whole number is
/// written without a fraction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Number(f64);

impl Number {
    /// The number, or `None` when it is infinite or NaN.
    #[must_use]
    pub fn new(value: f64) -> Option<Self> {
        value.is_finite().then_some(Self(value))
    }

    /// `numerator / denominator`, rounded once to the nearest `f64`. IEEE 754 division is
    /// correctly rounded, so every platform gets the same value.
    fn ratio(numerator: u64, denominator: u64) -> Self {
        #[expect(
            clippy::cast_precision_loss,
            reason = "report values for reading; pixel counts and frame times are far below 2^53, where the conversion is exact"
        )]
        Self(numerator as f64 / denominator as f64)
    }
}

impl Number {
    /// The value, for formatting it to read.
    pub(crate) fn value(self) -> f64 {
        self.0
    }

    /// The value as an integer when it is whole and converts exactly.
    fn as_whole(self) -> Option<i64> {
        if self.0.fract() == 0.0 && self.0.abs() < LARGEST_EXACT_INTEGER {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "the value is whole and below 2^53, so the conversion is exact"
            )]
            Some(self.0 as i64)
        } else {
            None
        }
    }
}

impl From<u32> for Number {
    fn from(value: u32) -> Self {
        Self(f64::from(value))
    }
}

/// Below this magnitude every whole `f64` converts to `i64` exactly.
const LARGEST_EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;

impl Serialize for Number {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.as_whole() {
            Some(whole) => serializer.serialize_i64(whole),
            None => serializer.serialize_f64(self.0),
        }
    }
}

impl JsonSchema for Number {
    fn schema_name() -> Cow<'static, str> {
        "Number".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "number" })
    }
}
