//! The report's input model. The field names and their order are the JSON contract, and the
//! doc comments become the descriptions in the published schema.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::num::{NonZeroU32, NonZeroU64};

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Serialize, Serializer};

use crate::ReportError;
use crate::not_covered::{self, FieldsMeasured, NotCovered};

/// The version of the JSON report's schema, `MAJOR.MINOR`. A breaking change raises the major
/// number and an addition the minor number; the rule is in
/// `docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md`. Why 5.0:
/// `docs/adr/0732-the-report-of-version-1-0-0-has-schema-version-5-0.md`.
pub const SCHEMA_VERSION: &str = "5.0";

/// The page that lists every known case a pass does not cover, as a path from the repository
/// root. Every report points to it next to what seizurecheck does not check. Why:
/// `docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`.
pub const WHAT_A_PASS_DOES_NOT_COVER: &str = "docs/what-a-pass-does-not-cover.md";

/// The report of one analysis of one video file: one entry per analysed rule set, and no verdict
/// across rule sets.
///
/// Every field is always there: it is null, or an empty list, where there is nothing to give. An
/// object with a `type`, a `source` or a `status` has every field of the form that names.
///
/// A program can compare two kinds of text. Identifiers have hyphens: each `id`, and what refers
/// to one, such as `rests_on` or `rule_set`. Values of a fixed list, which this schema names, have
/// underscores. Both keep their meaning in every later release, and a release can add new ones.
/// An interpretation, an evidence note, an entry of `not_covered` or a value of a fixed list can
/// also stop appearing.
/// The names of the colours keep their meaning too, and most of them are FFmpeg's. The names of
/// the codec and the container are FFmpeg's too and can change with its version. A `record` and
/// `what_a_pass_does_not_cover` are paths in the repository at the release of `tool_version`.
///
/// These texts are for people, and their wording can change in any release: `name` and
/// `short_name` of a rule set, `edition`, `title`, `applied_reading`, `summary`, `clause`, `text`,
/// `assumption` and `reason`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[schemars(title = "seizurecheck report")]
pub struct Report {
    schema_version: SchemaVersion,
    /// The version of seizurecheck that wrote the report.
    pub(crate) tool_version: String,
    pub(crate) input: InputFile,
    pub(crate) video: Video,
    /// The measurement of an interlaced file's fields, each shown on its own, next to the
    /// measurement of its frames as decoded. Null when the fields were not measured. Otherwise each
    /// failure and warning says in `found_in` which of the two found it.
    pub(crate) presentation: Option<PresentationReport>,
    /// The part of the file the verdicts cover, or null when they cover the whole file.
    pub(crate) time_range: Option<TimeRange>,
    pub(crate) viewing_condition: ViewingCondition,
    /// Everything in this file that a pass says nothing about, one entry each: a kind of flashing
    /// seizurecheck does not look for yet, such as flashes on an object that moves across the
    /// picture, or a part of the video it did not analyse. Decide once which `id` you accept in a
    /// pass, and have a person look at a pass with any other, also one that a later release adds.
    /// An `id` appears once at most. Some rule sets have no limit on patterns, which
    /// `pattern_rule` says. `what_a_pass_does_not_cover` names the page of every known case, also
    /// of those that hold for any file.
    pub(crate) not_covered: Vec<NotCovered>,
    /// The page that lists every known case a pass does not cover, as a path in the seizurecheck
    /// repository at the release of `tool_version`, for example
    /// `docs/what-a-pass-does-not-cover.md`.
    pub(crate) what_a_pass_does_not_cover: String,
    /// How many different interpretations the verdicts of `rule_sets` rely on: each `id` of their
    /// `interpretations` counts once, however many rule sets list it. In the report since schema
    /// version 4.0.
    pub(crate) interpretation_count: u64,
    /// One entry per analysed rule set. The command writes them in seizurecheck's order of rule
    /// sets: WCAG 2.2 SC 2.3.1, Trace 2024 proposal, ISO 9241-391:2016, ITU-R BT.1702-3, Ofcom 2017,
    /// NHK/JBA 2020. A caller that looks for one rule set finds it by its `id`; the order is for
    /// reading.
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
    /// interpretation its rule set does not list, a failure says it rests on an interpretation
    /// alone without naming one or names one without saying so, a failure rests on or lists a
    /// lenient reading that its interpretation's `lenient_reading` contradicts, the verdict under
    /// the lenient readings contradicts the failures, a failure's limit or findings do not fit its
    /// kind, a largest flash area is over its limit, beside a failure of its kind or given twice,
    /// a stripe period lacks the figure where the coarse end of the band is taken under
    /// the default viewing condition, a size shown at or a screen stated by its diagonal, or
    /// gives one for a screen stated by its width and height, two stretches of
    /// one kind overlap, a rule set gives two count limits with one kind and effect, a rule
    /// set appears twice, a failure or warning names the measurement that found it, which
    /// only [`Report::measured_both_ways`] takes, or `not_covered` contradicts the video: a field
    /// that names a part left out is set without an entry for it, an entry stands without its field, or the
    /// video is interlaced and flashes between its fields have no entry.
    pub fn new(
        tool_version: impl Into<String>,
        input: InputFile,
        video: Video,
        viewing_condition: ViewingCondition,
        not_covered: Vec<NotCovered>,
        rule_sets: Vec<RuleSetResult>,
    ) -> Result<Self, ReportError> {
        if rule_sets
            .iter()
            .flat_map(RuleSetResult::measurements_named)
            .any(|named| named)
        {
            return Err(ReportError::Presentation {
                reason: "a failure or warning that names its measurement needs the field measurement",
            });
        }
        Self::checked(
            tool_version.into(),
            input,
            video,
            viewing_condition,
            not_covered,
            rule_sets,
            FieldsMeasured::No,
        )
    }

    /// Builds the report of an interlaced file measured as frames and as fields: each result
    /// from [`RuleSetResult::measured_both_ways`], and the field measurement with the model, its
    /// counts and the source picture and field of each failure found in the fields.
    ///
    /// # Errors
    ///
    /// Returns a [`ReportError`] for every reason [`Report::new`] gives except the named
    /// measurements, and when a failure or a warning does not name the measurement that found
    /// it, or when identities, counts or the time the fields were measured up to contradict the
    /// report.
    pub fn measured_both_ways(
        tool_version: impl Into<String>,
        input: InputFile,
        video: Video,
        viewing_condition: ViewingCondition,
        not_covered: Vec<NotCovered>,
        rule_sets: Vec<RuleSetResult>,
        presentation: PresentationReport,
    ) -> Result<Self, ReportError> {
        let mut report = Self::checked(
            tool_version.into(),
            input,
            video,
            viewing_condition,
            not_covered,
            rule_sets,
            if presentation.stopped.is_some() {
                FieldsMeasured::InPart
            } else {
                FieldsMeasured::ToTheEnd
            },
        )?;
        presentation.check(&report)?;
        report.presentation = Some(presentation);
        Ok(report)
    }

    /// The checks of [`Report::new`] that hold for one measurement and for two.
    fn checked(
        tool_version: String,
        input: InputFile,
        video: Video,
        viewing_condition: ViewingCondition,
        not_covered: Vec<NotCovered>,
        rule_sets: Vec<RuleSetResult>,
        fields: FieldsMeasured,
    ) -> Result<Self, ReportError> {
        if input.name.contains(['/', '\\']) {
            return Err(ReportError::NameHoldsDirectory { name: input.name });
        }
        not_covered::check(&not_covered, &video, fields)?;
        let two_viewings = viewing_condition.has_a_second_viewing_for_patterns();
        let mut seen = std::collections::BTreeSet::new();
        for rule_set in &rule_sets {
            if !seen.insert(rule_set.id.as_str()) {
                return Err(ReportError::DuplicateRuleSet {
                    rule_set: rule_set.id.clone(),
                });
            }
            rule_set.check()?;
            if let Some(map) = &rule_set.flash_map
                && !map.fits(video.width, video.height)
            {
                return Err(ReportError::FlashMapDoesNotFit {
                    rule_set: rule_set.id.clone(),
                });
            }
            if !rule_set.stripe_periods_fit(two_viewings) {
                return Err(ReportError::StripePeriodContradictsViewingCondition {
                    rule_set: rule_set.id.clone(),
                });
            }
        }
        let interpretations: std::collections::BTreeSet<&str> = rule_sets
            .iter()
            .flat_map(|rule_set| &rule_set.interpretations)
            .map(|interpretation| interpretation.id.as_str())
            .collect();
        let interpretation_count =
            u64::try_from(interpretations.len()).expect("a count of interpretations");
        Ok(Self {
            schema_version: SchemaVersion,
            tool_version,
            input,
            video,
            presentation: None,
            viewing_condition,
            not_covered,
            what_a_pass_does_not_cover: WHAT_A_PASS_DOES_NOT_COVER.to_owned(),
            interpretation_count,
            rule_sets,
            time_range: None,
        })
    }

    /// The same report, with verdicts that cover `range` of the file only. The list of what a pass
    /// says nothing about gets an entry for the rest of the file.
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
        self.not_covered.extend(not_covered::outside(&range));
        self.time_range = Some(range);
        Ok(self)
    }

    /// The entry of each analysed rule set, with its verdict, in the order they were given.
    #[must_use]
    pub fn rule_sets(&self) -> &[RuleSetResult] {
        &self.rule_sets
    }

    /// The video the rule sets were checked on.
    #[must_use]
    pub const fn video(&self) -> &Video {
        &self.video
    }

    /// How the verdicts assume the video is seen.
    #[must_use]
    pub const fn viewing_condition(&self) -> &ViewingCondition {
        &self.viewing_condition
    }

    /// Everything in this file that a pass says nothing about.
    #[must_use]
    pub fn not_covered(&self) -> &[NotCovered] {
        &self.not_covered
    }

    /// The kinds of flashing among [`Report::not_covered`] that seizurecheck does not check yet in
    /// this file, in words. Public for the summary of the command alone: it leaves out every other
    /// entry, so a program reads [`Report::not_covered`].
    #[doc(hidden)]
    #[must_use]
    pub fn not_checked(&self) -> Vec<&str> {
        self.not_covered
            .iter()
            .filter(|entry| entry.id().is_not_checked())
            .map(NotCovered::what)
            .collect()
    }

    /// The part of the file the verdicts cover, or `None` for the whole file.
    #[must_use]
    pub const fn time_range(&self) -> Option<TimeRange> {
        self.time_range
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
/// the file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct TimeRange {
    /// Where the range starts. A frame that is shown from this time on is part of it.
    pub from: Time,
    /// Where the range ends. A frame that is shown from exactly this time on is still part of it.
    pub to: Time,
    /// How long before `from` the analysis started to read, so that every window of a rule set
    /// that ends inside the range saw what it looks back over. The verdicts are those of a video
    /// that begins with the frame on screen then. A flash failure in the range is the one the
    /// whole file has there, and a warning or a pattern result at an edge of the range can
    /// differ from the whole file's. Nothing found before `from` is reported.
    pub margin_before: Time,
    /// How long after `to` the analysis went on reading, for the rule sets that decide a frame
    /// only once the frames after it are known. Nothing found there is reported.
    pub margin_after: Time,
    /// Whether `to` is where the file ends rather than a time before that, so that the
    /// summary and the HTML report can say "where the file ends". For an animated image it is
    /// where the loop ends that the image was analysed as. The JSON report leaves it out: its
    /// `to` already is that end.
    #[serde(skip)]
    #[schemars(skip)]
    pub ends_at_the_file_end: bool,
}

impl TimeRange {
    /// What follows the range in words: where the file ends, or the loop, if the range ends there.
    pub(crate) fn end_in_words(&self) -> &'static str {
        match (self.ends_at_the_file_end, self.to.pass()) {
            (false, _) => "",
            (true, None) => ", where the file ends",
            (true, Some(_)) => ", where the loop ends",
        }
    }
}

/// What was decoded from the file: the size, the number of frames and the format of the video
/// stream, so that a record of the check can be matched against what was delivered. Why:
/// `docs/adr/0430-the-report-states-the-frame-count-frame-rate-scan-codec-and-container.md`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Video {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// How many frames the analysis measured. For a check of the whole file that is every
    /// frame the file shows, and a file cut at a frame boundary has fewer than expected. For a
    /// time range it is the frames from the start of the margin before to the end of the margin
    /// after, and for a looping animated image every pass the analysis measured. Under
    /// `presentation`, the number of source pictures.
    pub frames: u64,
    /// The length of the file, from the start of the first frame to the end of the last, or to the
    /// start of the last where the file does not state how long that frame is shown. For an
    /// animated image it is the length of one pass, with each frame shown as long as browsers
    /// show it. The times in the report go on through every pass, up to `loop_duration`. Before
    /// schema version 3.0 this field held what is now in `loop_duration`. Null when decoding
    /// stopped after a time range that ended before the file, or its first pass, did.
    pub duration: Option<Time>,
    /// How long a looping animated image was analysed: every pass, to the end of the last frame
    /// measured. Null for a file that does not loop, and when decoding stopped after a time
    /// range. In the report since schema version 3.0. Why:
    /// `docs/adr/0491-the-report-gives-the-length-of-an-animated-image-and-the-pass-of-each-time.md`.
    pub loop_duration: Option<Time>,
    /// The frame rate on whose grid every frame sits, as FFmpeg gives it for the stream or as
    /// the file states it. A frame lost from the grid leaves a slot empty and keeps the rate, as
    /// `empty_frame_slots` says. Null for an animated image, whose frames last as long as each
    /// states, and for frames that sit on no stated rate's grid, as in a recording with a
    /// variable frame rate.
    pub frame_rate: Option<FrameRate>,
    /// Whether the decoded frames are progressive or interlaced, and which field comes first,
    /// as each picture states it.
    pub scan: Scan,
    /// FFmpeg's name for the codec of the video stream, for example `h264` or `mpeg2video`.
    pub codec: String,
    /// FFmpeg's name for the container format, for example `mxf` or `mov,mp4,m4a,3gp,3g2,mj2`.
    pub container: String,
    /// The index of the analysed video stream among the file's streams, counted from 0 as FFmpeg
    /// counts them.
    pub stream: u64,
    /// The timecode the file states for its first frame, or null when it states none.
    pub timecode: Option<StartTimecode>,
    /// The colour description the analysis used. Where the colours change partway, that of the first
    /// picture of the video, and an interpretation of each verdict names those that the checked frames
    /// were measured in.
    pub colour: ColourDescription,
    /// The slots of the grid of the video's frame rate that hold no frame, or null when the
    /// frames leave none empty or do not sit on such a grid.
    pub empty_frame_slots: Option<EmptyFrameSlots>,
    /// What the file shows about its end when the selected video stream has no verified total
    /// length or frame count. Null when the decoder gives no such note.
    pub unstated_length: Option<UnstatedLength>,
    /// The start of the video that was left out, because it predicts from pictures the file does not
    /// hold, as in a recording cut out of a longer stream. With `certain` false, FFmpeg possibly
    /// left out pictures near the start, for that reason or because the order count of H.264 starts
    /// again there. The verdicts say nothing about what was left out, and every time of the report
    /// counts from the first frame analysed. Null when no picture is known or suspected to be left
    /// out there.
    pub start_left_out: Option<StartLeftOut>,
    /// The pictures FFmpeg dropped inside an HEVC or VVC video, as where a file joins two recordings.
    /// The verdicts say nothing about them. In a VVC video, pictures that the stream marks as not to be
    /// shown count too. Null when none was dropped, and for any other codec. In the report for VVC
    /// since schema version 5.0: before it, null says nothing about a VVC video.
    pub dropped_pictures: Option<DroppedPictures>,
}

/// The timecode a file states for its first frame, and how the report counts on from it. Why:
/// `docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct StartTimecode {
    /// The timecode as the file states it, such as `10:00:00:00`, or `00:59:59;00` in drop
    /// frame.
    pub start: String,
    /// Where the file states it.
    pub source: TimecodeSource,
    /// The frame labels in a second of the timecode: the frame rate, or the whole number above it
    /// for 23.976, 29.97 or 59.94 frames a second. Null when the video has no frame rate, or one no
    /// timecode counts in, or when the timecode cannot be read; the times of the report then have
    /// no timecode.
    pub frames_per_second: Option<u64>,
    /// Whether the timecode leaves out frame labels to keep in step with the clock, as `;` before
    /// the frames says.
    pub drop_frame: bool,
}

/// Where a file states the timecode of its first frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimecodeSource {
    /// The container: a tag of the video stream or of the file, such as the timecode of an MXF
    /// material package, or a timecode track, such as a MOV `tmcd` track.
    Container,
    /// The video stream: the first frame, such as the group of pictures header of MPEG-2 video.
    Stream,
}

/// Whether the frames of a video are progressive or interlaced, as each decoded picture states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scan {
    /// Every frame is progressive.
    Progressive,
    /// Every frame is interlaced, its top field shown first.
    TopFieldFirst,
    /// Every frame is interlaced, its bottom field shown first.
    BottomFieldFirst,
    /// Every frame is interlaced, and the file does not say which field is shown first. In the report
    /// since schema version 5.0.
    Interlaced,
    /// The frames do not all state the same: progressive and interlaced material, or both
    /// field orders, in one stream.
    Mixed,
}

/// What the file shows about its end when the selected video stream has no verified total
/// length or frame count. This includes elementary streams, MPEG transport or program
/// streams, AVI, IVF, FLV, ASF and animated WebP written without a length, and fragmented MP4. A
/// cut at a frame boundary can leave a file that looks complete. A pass says nothing about frames
/// after its end. Why:
/// `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`,
/// `docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md`,
/// and `docs/adr/0236-fragmented-mp4-box-sizes-show-cuts.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct UnstatedLength {
    /// How many frames are missing from a hole in the order the frames are shown in, near the
    /// end of the file: the stream was cut after a frame coded ahead of frames shown before it.
    /// Null when the order shows no such hole or cannot tell.
    pub missing_at_the_end: Option<u64>,
}

/// The start of a video that was left out of the analysis. Why:
/// `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`,
/// `docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`
/// and `docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct StartLeftOut {
    /// Whether pictures were left out for certain. False when FFmpeg may have left some out and
    /// seizurecheck cannot tell.
    pub certain: bool,
    /// How long it lasts: from the earliest time the file states for a picture before the first
    /// frame analysed to that frame. Null when the file states no such time.
    pub length: Option<Time>,
}

/// The slots of the grid of a video's frame rate that hold no frame, while the frames around
/// them sit on that grid. Each such slot lost its frame, or shows the frame before it for
/// longer. A file can lose a frame and still decode without an error, and a lost frame can be
/// one that flashes, so a pass says nothing about these slots. Why:
/// `docs/adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct EmptyFrameSlots {
    /// How many slots hold no frame.
    pub count: u64,
    /// The frame rate whose grid the frames sit on, as FFmpeg gives it for the stream.
    pub frame_rate: FrameRate,
    /// Where the first slot that holds no frame starts.
    pub first: Time,
    /// Where the last slot that holds no frame starts, the same as `first` for one slot.
    pub last: Time,
}

/// The pictures FFmpeg dropped inside an HEVC or VVC video, where a coded video sequence starts after
/// the first: leading pictures that can predict from pictures before that place, and pictures that
/// still waited to be shown when it came. For a VVC video, every other picture FFmpeg never returned
/// counts too, also one that the stream marks as not to be shown. Why:
/// `docs/adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md` and
/// `docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct DroppedPictures {
    /// How many pictures were dropped.
    pub count: u64,
    /// At how many places.
    pub places: u64,
    /// The time of the first frame after the first of these places, or of the last frame where
    /// none comes after it.
    pub first: Time,
    /// The same for the last of these places, equal to `first` for one place.
    pub last: Time,
}

/// Frames per second, exact as a fraction and also as a number.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct FrameRate {
    /// The frames per second, `numerator / denominator`, for reading.
    frames_per_second: Number,
    /// Numerator of the exact frames per second.
    numerator: u64,
    /// Denominator of the exact frames per second.
    denominator: NonZeroU64,
}

impl FrameRate {
    /// `numerator / denominator` frames per second.
    #[must_use]
    pub fn new(numerator: u64, denominator: NonZeroU64) -> Self {
        Self {
            frames_per_second: Number::ratio(numerator, denominator.get()),
            numerator,
            denominator,
        }
    }

    /// The frames per second, for reading.
    #[must_use]
    pub const fn frames_per_second(self) -> f64 {
        self.frames_per_second.0
    }

    /// Numerator of the exact frames per second.
    #[must_use]
    pub const fn numerator(self) -> u64 {
        self.numerator
    }

    /// Denominator of the exact frames per second.
    #[must_use]
    pub const fn denominator(self) -> u64 {
        self.denominator.get()
    }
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
    /// Which code values the video uses.
    pub range: CodeValueRange,
}

/// The code values from black to white.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CodeValueRange {
    /// Part of them, 16 to 235 for luma with 8 bits.
    Limited,
    /// All of them.
    Full,
}

impl CodeValueRange {
    /// The name of the range in words.
    pub(crate) const fn in_words(self) -> &'static str {
        match self {
            Self::Limited => "limited",
            Self::Full => "full",
        }
    }
}

/// The screen size and viewing distance the verdicts assume. Flash area under WCAG and the
/// Trace proposal and the pattern checks depend on it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum ViewingCondition {
    /// The user stated no viewing condition, so seizurecheck used its default: the video full screen
    /// on a display of the given size in CSS pixels, and patterns seen from any distance between
    /// the two given in picture heights. Verdicts that depend on the viewing condition rest on
    /// these values, and whoever shows them must say so
    /// (`docs/adr/0021-viewing-condition-default-with-override.md`).
    Default {
        /// Width of the assumed display in CSS pixels.
        display_width_css_px: u32,
        /// Height of the assumed display in CSS pixels.
        display_height_css_px: u32,
        /// Nearest viewing distance for pattern checks, in picture heights. The fine end of the
        /// band of stripe periods is taken from here.
        pattern_nearest_viewing_distance_picture_heights: Number,
        /// Farthest viewing distance for pattern checks, in picture heights. Stripes look finer
        /// from further away, so the coarse end of the band is taken from here.
        pattern_farthest_viewing_distance_picture_heights: Number,
    },
    /// The user stated the screen and the viewing distance, each a number with its unit
    /// (`docs/adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md`).
    Stated {
        /// The screen as the user gave it, with its unit: a diagonal such as `27in`, or the
        /// width and height of its picture such as `509x286mm`.
        screen: String,
        /// The diagonal in millimetres when the user gave one, or null for a width and height.
        screen_diagonal_mm: Option<Number>,
        /// Width of the screen's picture in millimetres, to the micrometre: the width the user
        /// gave, or for a diagonal the width of a picture of the video's own shape. The flash
        /// windows and the fine end of the pattern band are taken on this picture.
        screen_width_mm: Number,
        /// Height of the screen's picture in millimetres, in the same way.
        screen_height_mm: Number,
        /// The viewing distance as the user gave it, with its unit, such as `70cm`, or the range
        /// of distances, such as `50cm..150cm`.
        distance: String,
        /// Distance from the viewer's eyes to the screen in millimetres, to the micrometre. For a
        /// range of distances, the nearest one.
        viewing_distance_mm: Number,
        /// The farthest distance of a range, in the same way, or null for one distance. Patterns
        /// are checked from every distance between the two, and the flash windows are measured
        /// from the two ends. A flash that is large in the view is measured from the nearest one
        /// (`docs/adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md`).
        /// In the report since schema version 4.0.
        farthest_viewing_distance_mm: Option<Number>,
    },
    /// The user stated the size in CSS pixels at which a web page draws the video's picture,
    /// such as `--shown-at 300x200px`, stretched where that size has another shape. WCAG and the
    /// Trace proposal measure their own window in CSS pixels, scaled to the frame in each
    /// direction on its own, and patterns are seen from any distance between the two given, in
    /// CSS pixels of the default display. In the report since schema version 1.0
    /// (`docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md`).
    ShownAt {
        /// Width at which the page draws the picture, in CSS pixels.
        shown_width_css_px: NonZeroU32,
        /// Height at which the page draws the picture, in CSS pixels.
        shown_height_css_px: NonZeroU32,
        /// Nearest viewing distance for pattern checks, in CSS pixels: the default's nearest
        /// distance on its display. The fine end of the band of stripe periods is taken from
        /// here.
        pattern_nearest_viewing_distance_css_px: u32,
        /// Farthest viewing distance for pattern checks, in CSS pixels, in the same way. The
        /// coarse end of the band is taken from here.
        pattern_farthest_viewing_distance_css_px: u32,
    },
}

impl ViewingCondition {
    /// Whether the page draws `video`'s picture stretched: a size shown at of another shape than
    /// the frame. The pattern band then takes its two ends from two scales, and the cycles per
    /// degree of a stripe period are bounds, see
    /// `docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md`.
    pub(crate) fn stretches(&self, video: &Video) -> bool {
        match self {
            Self::ShownAt {
                shown_width_css_px,
                shown_height_css_px,
                ..
            } => {
                u64::from(shown_width_css_px.get()) * u64::from(video.height)
                    != u64::from(shown_height_css_px.get()) * u64::from(video.width)
            }
            Self::Default { .. } | Self::Stated { .. } => false,
        }
    }

    /// Whether the coarse end of the pattern band comes from another viewing than the fine
    /// end: the farthest default distance or the farthest of a stated range, or a 16:9 screen of
    /// a stated diagonal turned the other way. A screen stated by its width and height and seen
    /// from one distance has one viewing.
    pub(crate) const fn has_a_second_viewing_for_patterns(&self) -> bool {
        !matches!(
            self,
            Self::Stated {
                screen_diagonal_mm: None,
                farthest_viewing_distance_mm: None,
                ..
            }
        )
    }
}

/// The result of one rule set.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct RuleSetResult {
    /// Identifier of the rule set, for example `itu-r-bt1702-3`. It names one edition of the text
    /// and never moves to another: a later edition gets an identifier of its own.
    pub id: String,
    /// The standard, or the proposal, as a reader knows it. For people, as `edition` and
    /// `short_name` are; a program finds a rule set by its `id`.
    pub name: String,
    /// The edition of the text the rule set follows, such as `issue of 18 July 2017`.
    pub edition: String,
    /// The short name a reader knows the rule set by, such as `Ofcom 2017`, as the summary, the
    /// HTML report's list of verdicts and `--help` give it.
    pub short_name: String,
    /// Whether the rule set is a published standard or a proposal.
    pub kind: RuleSetKind,
    /// The rule set's analysis version: it goes up whenever a change could alter any verdict
    /// against it.
    pub analysis_version: u32,
    /// Pass or fail against this rule set. A fail lists at least one failure; a pass lists none.
    pub verdict: Verdict,
    /// The verdict with the lenient readings seizurecheck evaluates for this rule set, of the
    /// interpretations the verdict relied on, read together: pass when seizurecheck would report
    /// none of the failures then, so when each has `removed_under_lenient_readings`. The
    /// readings seizurecheck does not evaluate stay as applied, so a pass here says that the video
    /// would pass under the lenient readings seizurecheck evaluates, and no more. `verdict` stays the verdict of the readings seizurecheck
    /// applies.
    pub verdict_under_lenient_readings: Verdict,
    /// Where and why the video broke the rule set's limits.
    pub failures: Vec<Failure>,
    /// Whether flashes that move broke the limit during one of `failures`, reach outside its
    /// area and are left out of `failures`. The verdict then names no stricter side, since they
    /// may not rest on it. Kept out of the JSON report. Why:
    /// `docs/adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md`.
    #[serde(skip)]
    #[schemars(skip)]
    pub moving_flashes_elsewhere: bool,
    /// Findings that don't change the verdict.
    pub warnings: Vec<Warning>,
    /// Every interpretation the verdict relied on.
    pub interpretations: Vec<Interpretation>,
    /// Per kind, the stretches of time in which the count this rule set compares with its limit
    /// was above zero. The count is the number of transitions within the last second that the
    /// rule set's flash area reached. Stretches where it was zero are left out.
    pub transition_counts: Vec<CountStretch>,
    /// Per kind of flash, the largest flash area that stayed within the area limit, and when: the
    /// most pixels of one frame with more transitions within the last second than the flash limit
    /// allows. Null for a rule set that does not measure it: one that measures its flash area in a
    /// window, as WCAG 2.3.1, or tests the area of each transition, as the Trace Center 2024
    /// proposal.
    ///
    /// The list leaves out a kind of flash that fails, whose area is in `failures`. It leaves out
    /// all luminance flashes, also smaller ones at another time, as soon as one used the relaxed
    /// tier, whose area is in `warnings` with the kind `relaxed_tier`. With a time range, that
    /// flash can break a limit of the tier only in the margin around the range. Then the list
    /// leaves them out too, and there is no warning of the tier. When none of these is the case, a
    /// missing kind means that no pixel had more transitions than the limit allows. Red flashes are
    /// the exception: those that build up over several frames are not included, so their area can
    /// be larger than given, or missing. In the report since schema version 4.0.
    pub largest_flash_areas: Option<Vec<LargestFlashArea>>,
    /// Per kind the rule set counts, the count above which it fails when the flash area is large
    /// enough and, for a kind with a relaxed tier, the count above which the tier applies. At
    /// most one per kind and effect.
    pub count_limits: Vec<CountLimit>,
    /// Whether `transition_counts` covers the whole video or only the failures.
    pub transition_counts_scope: CountScope,
    /// The window the area limit was measured in, in pixels of the frame, or null for a rule set
    /// that measures the whole frame. It depends on the viewing condition.
    pub window: Option<WindowSize>,
    /// The other windows the area limit was also measured in, in pixels of the frame: on a
    /// stated screen, a rectangle as tall as the 10 degree circle and of its area, and for a range
    /// of distances every window seen from the farthest distance. A frame fails when it fails in
    /// any window. Empty when there are none. In the report since schema version 2.0.
    pub other_windows: Vec<WindowSize>,
    /// Where in the picture the transitions lie that this rule set counted, added up over the
    /// video. Null when it counted none, and when the check was asked to leave the maps out. In the
    /// report since schema version 4.0.
    pub flash_map: Option<FlashMap>,
    /// How the analysis turned the stored colour values into light for this verdict: the
    /// display the file states, or the one seizurecheck assumes for it.
    pub photometric_model: PhotometricModel,
    /// The displays the file was measured on besides `photometric_model`. A file that states a
    /// display gamma of 2.2 or 2.8 reaches viewers on that display and on a television, so it is
    /// measured on both, and the rule set fails when either fails; each failure and warning then
    /// names its display in `measured_with`. Empty when the file was measured on one display.
    /// Why: `docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md`.
    pub also_measured_with: Vec<PhotometricModel>,
    /// Statements that a limit of this rule set has little published evidence behind it.
    pub evidence_notes: Vec<EvidenceNote>,
    /// Whether the rule set's text has a rule on regular patterns. Where it has none, as in WCAG
    /// 2.3.1 and the Trace Center 2024 proposal, the verdict says nothing about patterns.
    pub pattern_rule: bool,
}

/// Where in the picture the transitions lie that a rule set took into account for its flash limits,
/// added up over the video or the time range checked. The picture is divided into square cells;
/// those of the last column and the last row are cut off at its edge. Each number adds up the
/// transitions of the pixels of one cell, where changes of a pixel that go on in one direction
/// are one transition, as they are against the flash limit. Divided by the pixels of the cell it
/// gives the transitions per pixel. Fast flashes that the rule set merges into fewer transitions
/// are each in it, and so are the transitions of a cut to a brighter or darker scene. Transitions
/// the rule set leaves out, such as those of a fine pattern, are not. The separate counts of scene
/// changes, moving flashes and red areas, which are made over an area, add nothing, so a cell of 0
/// can still have flashed. Where the file was measured several ways, each cell holds the largest
/// number of any. The map shows where flashing happened, not where the
/// video fails: a cell can hold many transitions that never came with enough others within one
/// second. Why:
/// `docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FlashMap {
    /// The side of a cell in pixels of the frame.
    pub cell_pixels: NonZeroU32,
    /// The cells of a row.
    pub columns: NonZeroU32,
    /// The rows of cells.
    pub rows: NonZeroU32,
    /// The luminance transitions of each cell, row by row from the top left, or null when the
    /// rule set counted none.
    pub luminance_transitions: Option<Vec<u64>>,
    /// The red transitions of each cell, in the same order, or null when the rule set counted
    /// none.
    pub red_transitions: Option<Vec<u64>>,
}

/// Two flash maps divide the picture differently.
struct OtherGrid;

impl FlashMap {
    /// The luminance and red transitions of a cell together.
    pub(crate) fn transitions_at(&self, column: u32, row: u32) -> u64 {
        let cell = u64::from(row) * u64::from(self.columns.get()) + u64::from(column);
        let cell = usize::try_from(cell).expect("a cell of the grid");
        [&self.luminance_transitions, &self.red_transitions]
            .into_iter()
            .flatten()
            .map(|cells| cells[cell])
            .sum()
    }

    /// Whether the grid covers a picture of `width` by `height` pixels and holds a transition.
    fn fits(&self, width: u32, height: u32) -> bool {
        let cells = u64::from(self.columns.get()) * u64::from(self.rows.get());
        let kinds = [&self.luminance_transitions, &self.red_transitions];
        width.div_ceil(self.cell_pixels.get()) == self.columns.get()
            && height.div_ceil(self.cell_pixels.get()) == self.rows.get()
            && kinds.iter().any(|kind| kind.is_some())
            && kinds.into_iter().flatten().all(|counts| {
                u64::try_from(counts.len()) == Ok(cells) && counts.iter().any(|&count| count > 0)
            })
    }

    /// The map of a picture measured twice, where each cell holds the larger number.
    ///
    /// # Errors
    ///
    /// Fails when the two have other grids.
    fn joined(one: Option<Self>, other: Option<Self>) -> Result<Option<Self>, OtherGrid> {
        let (one, other) = match (one, other) {
            (Some(one), Some(other)) => (one, other),
            (one, other) => return Ok(one.or(other)),
        };
        let grid = |map: &Self| (map.cell_pixels, map.columns, map.rows);
        if grid(&one) != grid(&other) {
            return Err(OtherGrid);
        }
        let larger = |one: Option<Vec<u64>>, other: Option<Vec<u64>>| match (one, other) {
            (Some(one), Some(other)) => {
                Some(one.into_iter().zip(other).map(|(a, b)| a.max(b)).collect())
            }
            (one, other) => one.or(other),
        };
        Ok(Some(Self {
            luminance_transitions: larger(one.luminance_transitions, other.luminance_transitions),
            red_transitions: larger(one.red_transitions, other.red_transitions),
            ..one
        }))
    }
}

impl RuleSetResult {
    /// The result of one rule set for a file measured on several displays: `stated` on the
    /// display the file states, each of `others` on another one. The rule set fails when any
    /// fails. The failures and warnings of `stated` come first, then those of each of `others` in
    /// their order, each naming the display it was measured on. The transition count is the
    /// highest at each time. Without `others`, `stated` stays a result of one display and names
    /// none. Why:
    /// `docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md`.
    ///
    /// # Errors
    ///
    /// [`ReportError::Displays`] when the results are not of one rule set with the same limits
    /// and window, when two were measured on the same display, or when one already names its
    /// display or its measurement.
    pub fn measured_on_displays(stated: Self, others: Vec<Self>) -> Result<Self, ReportError> {
        let id = stated.id.clone();
        let refused = |reason| ReportError::Displays {
            rule_set: id.clone(),
            reason,
        };
        let mut displays = vec![stated.photometric_model];
        for other in &others {
            if !stated.same_rule_set(other) {
                return Err(refused("the results must be measured against one rule set"));
            }
            if displays.contains(&other.photometric_model) {
                return Err(refused(
                    "each result must be measured on a display of its own",
                ));
            }
            displays.push(other.photometric_model);
        }
        if std::iter::once(&stated).chain(&others).any(|result| {
            !result.also_measured_with.is_empty()
                || result.measurements_named().any(|named| named)
                || result.displays_named().any(|named| named)
        }) {
            return Err(refused(
                "a result to combine must not name its display or its measurement yet",
            ));
        }
        if others.is_empty() {
            return Ok(stated);
        }
        let with_display = |result: Self| {
            let model = Some(result.photometric_model);
            let failures = result.failures.into_iter().map(move |failure| Failure {
                measured_with: model,
                ..failure
            });
            let warnings = result.warnings.into_iter().map(move |warning| Warning {
                measured_with: model,
                ..warning
            });
            (failures, warnings)
        };
        let mut combined = Self {
            also_measured_with: displays[1..].to_vec(),
            ..stated.clone()
        };
        let (failures, warnings) = with_display(stated);
        combined.failures = failures.collect();
        combined.warnings = warnings.collect();
        for mut other in others {
            let other_grid =
                refused("the flash maps to combine must divide the picture the same way");
            combined.take_in(&mut other, other_grid)?;
            let (failures, warnings) = with_display(other);
            combined.failures.extend(failures);
            combined.warnings.extend(warnings);
        }
        combined.leave_out_areas_of_failing_kinds();
        combined.leave_out_large_flashes_over_the_limit();
        Ok(combined)
    }

    /// The result of one rule set for a video whose colours change partway: this one for the parts in one
    /// colour description, `other` for those in another. The rule set fails when either fails. The
    /// failures and warnings of `other` come after those listed already. The transition count is the
    /// higher one at each time. Why:
    /// `docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md`.
    ///
    /// # Errors
    ///
    /// [`ReportError::Colours`] when the results are not of one rule set with the same limits and
    /// window, were measured on different displays, or divide the picture into other cells for the
    /// flash map.
    pub fn measured_in_other_colours(mut self, mut other: Self) -> Result<Self, ReportError> {
        if !self.same_rule_set(&other)
            || self.photometric_model != other.photometric_model
            || self.also_measured_with != other.also_measured_with
        {
            return Err(ReportError::Colours { rule_set: self.id });
        }
        let other_grid = ReportError::Colours {
            rule_set: self.id.clone(),
        };
        self.take_in(&mut other, other_grid)?;
        self.failures.extend(other.failures);
        self.warnings.extend(other.warnings);
        self.leave_out_areas_of_failing_kinds();
        self.leave_out_large_flashes_over_the_limit();
        Ok(self)
    }

    /// Takes over what `other`, another measurement for the same rule set, says besides its failures and
    /// warnings: the verdicts, the higher transition count at each time, the interpretations, the
    /// evidence notes, the higher number in each cell of the flash map and the larger flash area. It
    /// fails with `other_grid` when the two maps have other cells.
    fn take_in(&mut self, other: &mut Self, other_grid: ReportError) -> Result<(), ReportError> {
        self.verdict = either(self.verdict, other.verdict);
        self.moving_flashes_elsewhere |= other.moving_flashes_elsewhere;
        self.verdict_under_lenient_readings = either(
            self.verdict_under_lenient_readings,
            other.verdict_under_lenient_readings,
        );
        self.transition_counts = higher_counts(&self.transition_counts, &other.transition_counts)?;
        for interpretation in &other.interpretations {
            let listed = |listed: &Interpretation| listed.id == interpretation.id;
            if !self.interpretations.iter().any(listed) {
                self.interpretations.push(interpretation.clone());
            }
        }
        for note in &other.evidence_notes {
            if !self
                .evidence_notes
                .iter()
                .any(|listed| listed.id == note.id)
            {
                self.evidence_notes.push(note.clone());
            }
        }
        self.flash_map = FlashMap::joined(self.flash_map.take(), other.flash_map.take())
            .map_err(|OtherGrid| other_grid)?;
        self.largest_flash_areas = larger_flash_areas(
            self.largest_flash_areas.take(),
            other.largest_flash_areas.as_deref(),
        );
        Ok(())
    }

    /// Whether `other` is a result of the same rule set with the same limits and window.
    fn same_rule_set(&self, other: &Self) -> bool {
        self.id == other.id
            && self.name == other.name
            && self.short_name == other.short_name
            && self.edition == other.edition
            && self.kind == other.kind
            && self.analysis_version == other.analysis_version
            && self.count_limits == other.count_limits
            && self.transition_counts_scope == other.transition_counts_scope
            && self.window == other.window
            && self.other_windows == other.other_windows
            && self.pattern_rule == other.pattern_rule
    }

    /// For each failure and warning, whether it names the display it was measured on.
    fn displays_named(&self) -> impl Iterator<Item = bool> + '_ {
        self.failures
            .iter()
            .map(|failure| failure.measured_with.is_some())
            .chain(
                self.warnings
                    .iter()
                    .map(|warning| warning.measured_with.is_some()),
            )
    }

    /// Checks that each failure and warning names a display the result lists when the file was
    /// measured on several, and none when it was measured on one.
    fn check_displays(&self) -> Result<(), ReportError> {
        let refused = |reason| ReportError::Displays {
            rule_set: self.id.clone(),
            reason,
        };
        if self.also_measured_with.contains(&self.photometric_model)
            || self
                .also_measured_with
                .iter()
                .enumerate()
                .any(|(at, model)| self.also_measured_with[..at].contains(model))
        {
            return Err(refused("each display is listed once"));
        }
        let listed = |model: Option<PhotometricModel>| match model {
            None => self.also_measured_with.is_empty(),
            Some(model) => {
                !self.also_measured_with.is_empty()
                    && (model == self.photometric_model || self.also_measured_with.contains(&model))
            }
        };
        if !self
            .failures
            .iter()
            .map(|failure| failure.measured_with)
            .chain(self.warnings.iter().map(|warning| warning.measured_with))
            .all(listed)
        {
            return Err(refused(
                "a failure or warning names its display exactly when the file was measured on \
                 several, and only a display the result lists",
            ));
        }
        Ok(())
    }

    /// The result of one rule set for an interlaced file measured twice: `frames` measured the
    /// frames as decoded, `fields` each field on its own. The rule set fails when either fails.
    /// The failures and warnings of `frames` come first, then those of `fields`, each naming the
    /// measurement that found it. The transition count is the higher of the two at each time.
    /// Why: `docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md`.
    ///
    /// # Errors
    ///
    /// [`ReportError::Presentation`] when the two results are not of one rule set with the same
    /// limits and window, when the fields were measured on a display the frames were not, or
    /// when one already names its measurements. [`ReportError::Displays`] when a result names
    /// its displays inconsistently.
    pub fn measured_both_ways(frames: Self, fields: Self) -> Result<Self, ReportError> {
        frames.check_displays()?;
        fields.check_displays()?;
        let same_rule_set = frames.same_rule_set(&fields)
            && std::iter::once(&fields.photometric_model)
                .chain(&fields.also_measured_with)
                .all(|display| {
                    *display == frames.photometric_model
                        || frames.also_measured_with.contains(display)
                });
        if !same_rule_set {
            return Err(ReportError::Presentation {
                reason: "the frames and the fields must be measured against one rule set",
            });
        }
        if frames
            .measurements_named()
            .chain(fields.measurements_named())
            .any(|named| named)
        {
            return Err(ReportError::Presentation {
                reason: "a result to combine must not name its measurement yet",
            });
        }
        // A single field measurement has no display tags of its own. Supply them when the
        // combined report lists several displays. Keep any tags from a multi-display pass.
        let field_display =
            (!frames.also_measured_with.is_empty()).then_some(fields.photometric_model);
        let tagged = |failures: Vec<Failure>, found_in, display: Option<PhotometricModel>| {
            failures.into_iter().map(move |failure| Failure {
                found_in: Some(found_in),
                measured_with: failure.measured_with.or(display),
                ..failure
            })
        };
        let tagged_warnings =
            |warnings: Vec<Warning>, found_in, display: Option<PhotometricModel>| {
                warnings.into_iter().map(move |warning| Warning {
                    found_in: Some(found_in),
                    measured_with: warning.measured_with.or(display),
                    ..warning
                })
            };
        let transition_counts =
            higher_counts(&frames.transition_counts, &fields.transition_counts)?;
        let flash_map = FlashMap::joined(frames.flash_map, fields.flash_map).map_err(
            |OtherGrid| ReportError::Presentation {
                reason: "the flash maps of the frames and the fields must divide the picture the \
                         same way",
            },
        )?;
        let mut interpretations = frames.interpretations;
        for interpretation in fields.interpretations {
            if !interpretations
                .iter()
                .any(|listed| listed.id == interpretation.id)
            {
                interpretations.push(interpretation);
            }
        }
        let mut evidence_notes = frames.evidence_notes;
        for note in fields.evidence_notes {
            if !evidence_notes.iter().any(|listed| listed.id == note.id) {
                evidence_notes.push(note);
            }
        }
        let largest_flash_areas = larger_flash_areas(
            frames.largest_flash_areas,
            fields.largest_flash_areas.as_deref(),
        );
        let mut combined = Self {
            verdict: either(frames.verdict, fields.verdict),
            moving_flashes_elsewhere: frames.moving_flashes_elsewhere
                || fields.moving_flashes_elsewhere,
            verdict_under_lenient_readings: either(
                frames.verdict_under_lenient_readings,
                fields.verdict_under_lenient_readings,
            ),
            failures: tagged(frames.failures, FoundIn::Frames, None)
                .chain(tagged(fields.failures, FoundIn::Fields, field_display))
                .collect(),
            warnings: tagged_warnings(frames.warnings, FoundIn::Frames, None)
                .chain(tagged_warnings(
                    fields.warnings,
                    FoundIn::Fields,
                    field_display,
                ))
                .collect(),
            interpretations,
            transition_counts,
            largest_flash_areas,
            evidence_notes,
            flash_map,
            ..frames
        };
        combined.leave_out_areas_of_failing_kinds();
        combined.leave_out_large_flashes_over_the_limit();
        Ok(combined)
    }

    /// Leaves out each warning of a flash that is large in the view where another measurement has a
    /// flash failure or a warning of the relaxed tier at the same time: there the flash is over the
    /// area limit.
    fn leave_out_large_flashes_over_the_limit(&mut self) {
        let over: Vec<(Time, Time)> = self
            .failures
            .iter()
            .filter(|failure| {
                matches!(
                    failure.kind,
                    FailureKind::LuminanceFlash | FailureKind::RedFlash
                )
            })
            .map(|failure| (failure.start, failure.end))
            .chain(
                self.warnings
                    .iter()
                    .filter(|warning| warning.kind == WarningKind::RelaxedTier)
                    .map(|warning| (warning.start, warning.end)),
            )
            .collect();
        self.warnings.retain(|warning| {
            warning.kind != WarningKind::LargeInView
                || over
                    .iter()
                    .all(|&(start, end)| start.is_after(warning.end) || warning.start.is_after(end))
        });
    }

    /// Leaves out the largest flash area of each kind that has a failure, or whose flashing passed
    /// only under the relaxed tier: that failure or warning gives a larger area.
    fn leave_out_areas_of_failing_kinds(&mut self) {
        let Self {
            failures,
            warnings,
            largest_flash_areas,
            ..
        } = self;
        let Some(areas) = largest_flash_areas else {
            return;
        };
        areas.retain(|largest| {
            failures.iter().all(|failure| failure.kind != largest.kind)
                && (largest.kind != FailureKind::LuminanceFlash
                    || warnings
                        .iter()
                        .all(|warning| warning.kind != WarningKind::RelaxedTier))
        });
    }

    /// Whether each largest flash area is of a kind of flash without a failure, one per kind, and
    /// within its area limit.
    fn largest_flash_areas_fit(&self) -> bool {
        let areas = self.largest_flash_areas.as_deref().unwrap_or_default();
        areas.iter().enumerate().all(|(index, largest)| {
            matches!(
                largest.kind,
                FailureKind::LuminanceFlash | FailureKind::RedFlash
            ) && !largest.area.is_over_its_limit()
                && self
                    .failures
                    .iter()
                    .all(|failure| failure.kind != largest.kind)
                && areas[..index]
                    .iter()
                    .all(|earlier| earlier.kind != largest.kind)
        })
    }

    /// For each failure and warning, whether it names the measurement that found it.
    fn measurements_named(&self) -> impl Iterator<Item = bool> + '_ {
        self.failures
            .iter()
            .map(|failure| failure.found_in.is_some())
            .chain(
                self.warnings
                    .iter()
                    .map(|warning| warning.found_in.is_some()),
            )
    }

    /// Checks that the lenient readings of each failure fit the classes of the interpretations
    /// and that the verdict under them fits the failures.
    fn check_lenient_readings(&self) -> Result<(), ReportError> {
        let removed = self
            .failures
            .iter()
            .all(|failure| failure.removed_under_lenient_readings);
        let expected = if self.verdict == Verdict::Fail && !removed {
            Verdict::Fail
        } else {
            Verdict::Pass
        };
        if self.verdict_under_lenient_readings != expected {
            return Err(ReportError::LenientVerdictContradictsFailures {
                rule_set: self.id.clone(),
            });
        }
        let class = |id: &String| {
            self.interpretations
                .iter()
                .find(|listed| &listed.id == id)
                .map(|listed| listed.lenient_reading)
        };
        for failure in &self.failures {
            // The readings seizurecheck evaluates read the counts of single pixels, which found
            // no flash that moves, so all but one stay open for such a failure.
            let moving = failure.limit == Limit::MovingFlashes;
            let named = failure
                .lenient_readings_evaluated
                .iter()
                .map(|id| (id, LenientReading::Evaluated))
                .chain(
                    failure
                        .lenient_readings_not_evaluated
                        .iter()
                        .map(|id| (id, LenientReading::NotEvaluated)),
                );
            for (id, expected) in named {
                let open = moving && class(id) == Some(LenientReading::Evaluated);
                if class(id) != Some(expected) && !open {
                    return Err(ReportError::LenientReadingContradictsClass {
                        rule_set: self.id.clone(),
                        interpretation: id.clone(),
                    });
                }
            }
            if let Some(id) = failure
                .rests_on
                .iter()
                .find(|id| !failure.lenient_readings_evaluated.contains(id))
            {
                return Err(ReportError::LenientReadingContradictsClass {
                    rule_set: self.id.clone(),
                    interpretation: id.clone(),
                });
            }
        }
        Ok(())
    }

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
                    .map(|stretch| (stretch.start, stretch.until)),
            )
            .chain(
                self.largest_flash_areas
                    .iter()
                    .flatten()
                    .map(|largest| (largest.at, largest.at)),
            )
    }

    /// Checks the rules [`Report::new`] documents for one entry.
    fn check(&self) -> Result<(), ReportError> {
        if (self.verdict == Verdict::Fail) == self.failures.is_empty() {
            return Err(ReportError::VerdictContradictsFailures {
                rule_set: self.id.clone(),
            });
        }
        self.check_displays()?;
        if self
            .failures
            .iter()
            .any(|failure| failure.rests_on_interpretation == failure.rests_on.is_empty())
        {
            return Err(ReportError::RestsOnNoInterpretation {
                rule_set: self.id.clone(),
            });
        }
        if let Some(failure) = self
            .failures
            .iter()
            .find(|failure| !failure.limit.fits(failure.kind))
        {
            return Err(ReportError::LimitContradictsKind {
                rule_set: self.id.clone(),
                kind: failure.kind,
            });
        }
        if !self.failures.iter().all(Failure::findings_fit)
            || !self.warnings.iter().all(Warning::findings_fit)
            || !self.largest_flash_areas_fit()
        {
            return Err(ReportError::FindingsContradictKind {
                rule_set: self.id.clone(),
            });
        }
        if self.has_two_limits_for_one_kind() {
            return Err(ReportError::DuplicateCountLimit {
                rule_set: self.id.clone(),
            });
        }
        // The two times a duration of the relaxed tier runs between may lie before a time
        // range, so they are checked here and not with the spans.
        let durations = self
            .failures
            .iter()
            .filter_map(|failure| failure.limit.duration_span());
        for (start, end) in self.spans().chain(durations) {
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
            .flat_map(|failure| {
                failure
                    .interpretations
                    .iter()
                    .chain(&failure.rests_on)
                    .chain(&failure.lenient_readings_evaluated)
                    .chain(&failure.lenient_readings_not_evaluated)
            })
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
        self.check_lenient_readings()
    }

    /// Whether two stretches of one kind overlap, which would give two counts at one time.
    fn has_overlapping_stretches(&self) -> bool {
        let mut stretches: Vec<&CountStretch> = self.transition_counts.iter().collect();
        stretches.sort_by(|first, second| {
            first
                .kind
                .cmp(&second.kind)
                .then_with(|| first.start.cmp_exact(second.start))
                .then_with(|| first.until.cmp_exact(second.until))
        });
        stretches
            .windows(2)
            .any(|pair| pair[0].kind == pair[1].kind && pair[0].until.is_after(pair[1].start))
    }

    /// Whether each stripe period of a pattern failure gives the figure where the coarse end of
    /// the band is taken exactly when the viewing condition takes it from a second viewing.
    fn stripe_periods_fit(&self, two_viewings: bool) -> bool {
        self.failures
            .iter()
            .filter_map(|failure| failure.pattern.as_ref())
            .flat_map(|found| [found.shortest_period, found.longest_period])
            .all(|period| period.cycles_per_degree_at_coarse_end.is_some() == two_viewings)
    }

    fn has_two_limits_for_one_kind(&self) -> bool {
        for (index, limit) in self.count_limits.iter().enumerate() {
            if self.count_limits[..index]
                .iter()
                .any(|earlier| earlier.kind == limit.kind && earlier.effect == limit.effect)
            {
                return true;
            }
        }
        false
    }
}

/// A fail when either verdict is a fail.
fn either(one: Verdict, other: Verdict) -> Verdict {
    if one == Verdict::Fail || other == Verdict::Fail {
        Verdict::Fail
    } else {
        Verdict::Pass
    }
}

/// Per kind, the larger flash area of two results, at the earlier time where two are equal, or
/// `None` where the rule set does not measure it.
fn larger_flash_areas(
    one: Option<Vec<LargestFlashArea>>,
    other: Option<&[LargestFlashArea]>,
) -> Option<Vec<LargestFlashArea>> {
    let (mut one, other) = one.zip(other)?;
    for new in other {
        match one.iter_mut().find(|area| area.kind == new.kind) {
            Some(area) => {
                let larger = new.area.pixels.cmp(&area.area.pixels);
                if larger.then_with(|| area.at.cmp_exact(new.at)).is_gt() {
                    *area = new.clone();
                }
            }
            None => one.push(new.clone()),
        }
    }
    one.sort_by_key(|area| area.kind == FailureKind::RedFlash);
    Some(one)
}

/// Per kind, the higher of the two counts at each time, as stretches in which it is constant.
/// Where the counts are equal, the stretch is a lower bound when either is. Each measurement's
/// stretches of one kind do not overlap, so one pass over the times where a stretch starts or
/// ends finds the stretch of each measurement that holds each piece.
fn higher_counts(
    one: &[CountStretch],
    other: &[CountStretch],
) -> Result<Vec<CountStretch>, ReportError> {
    let mut kinds: Vec<FailureKind> = Vec::new();
    for stretch in one.iter().chain(other) {
        if !kinds.contains(&stretch.kind) {
            kinds.push(stretch.kind);
        }
    }
    let mut higher = Vec::new();
    for kind in kinds {
        let mut merged: Vec<CountStretch> = Vec::new();
        let lasting = |stretches: &[CountStretch]| -> Vec<CountStretch> {
            let mut of_kind: Vec<CountStretch> = stretches
                .iter()
                .filter(|stretch| stretch.kind == kind && stretch.until.is_after(stretch.start))
                .cloned()
                .collect();
            of_kind.sort_by(|a, b| a.start.cmp_exact(b.start));
            of_kind
        };
        let measurements = [lasting(one), lasting(other)];
        let mut times: Vec<Time> = measurements
            .iter()
            .flatten()
            .flat_map(|stretch| [stretch.start, stretch.until])
            .collect();
        times.sort_by(|a, b| a.cmp_exact(*b));
        times.dedup_by(|a, b| a.cmp_exact(*b) == Ordering::Equal);
        let mut next = [0, 0];
        for pair in times.windows(2) {
            let (start, until) = (pair[0], pair[1]);
            let mut holding = Vec::new();
            for (stretches, index) in measurements.iter().zip(&mut next) {
                while stretches
                    .get(*index)
                    .is_some_and(|stretch| !stretch.until.is_after(start))
                {
                    *index += 1;
                }
                if let Some(stretch) = stretches
                    .get(*index)
                    .filter(|stretch| !stretch.start.is_after(start))
                {
                    holding.push(stretch);
                }
            }
            let Some(count) = holding.iter().map(|stretch| stretch.count).max() else {
                continue;
            };
            // A count that can be higher than it says can be the highest too.
            let lower_bound = holding.iter().any(|stretch| stretch.lower_bound);
            match merged.last_mut() {
                Some(last)
                    if last.until.cmp_exact(start) == Ordering::Equal
                        && last.count == count
                        && last.lower_bound == lower_bound =>
                {
                    last.until = until;
                }
                _ => merged.push(CountStretch {
                    kind,
                    start,
                    until,
                    count,
                    lower_bound,
                }),
            }
        }
        add_instants(&mut merged, one, other, kind)?;
        merged.sort_by(|a, b| a.start.cmp_exact(b.start));
        higher.extend(merged);
    }
    Ok(higher)
}

/// Adds the stretches of `kind` without length in `one` and `other` to `merged`, the higher
/// counts of that kind with length.
///
/// A stretch without length, such as one cut at the end of a time range, stays where no
/// stretch with length holds its time. Both measurements are cut at the same end, so a lower
/// stretch of one that holds the time of the other's instant can only come from results of two
/// different ranges.
fn add_instants(
    merged: &mut Vec<CountStretch>,
    one: &[CountStretch],
    other: &[CountStretch],
    kind: FailureKind,
) -> Result<(), ReportError> {
    let mut instants: Vec<&CountStretch> = one
        .iter()
        .chain(other)
        .filter(|stretch| {
            stretch.kind == kind && stretch.start.cmp_exact(stretch.until) == Ordering::Equal
        })
        .collect();
    instants.sort_by(|a, b| {
        a.start
            .cmp_exact(b.start)
            .then(b.count.cmp(&a.count))
            .then(b.lower_bound.cmp(&a.lower_bound))
    });
    instants.dedup_by(|later, earlier| later.start.cmp_exact(earlier.start) == Ordering::Equal);
    // The stretches with length are sorted and do not overlap, so the last one that starts by an
    // instant's time is the only one that can hold it.
    let lasting = merged.len();
    for instant in instants {
        let starts_by =
            merged[..lasting].partition_point(|stretch| !stretch.start.is_after(instant.start));
        match starts_by
            .checked_sub(1)
            .map(|index| &merged[index])
            .filter(|stretch| stretch.until.is_after(instant.start))
        {
            None => merged.push(instant.clone()),
            Some(holder)
                if holder.count > instant.count
                    || (holder.count == instant.count
                        && (holder.lower_bound || !instant.lower_bound)) => {}
            Some(_) => {
                return Err(ReportError::Presentation {
                    reason: "a count without length lies inside a lower count of the other \
                             measurement",
                });
            }
        }
    }
    Ok(())
}

/// The photometric model of a verdict: the curve from code values to light, and the brightest
/// light it gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PhotometricModel {
    /// The curve the code values were read with.
    pub curve: Curve,
    /// The white of an SDR curve, or the peak of an HDR one, in cd/m2.
    pub peak_cd_m2: u32,
    /// For the curve `png_gamma`: the value of the PNG's `gAMA` chunk, the gamma times 100,000.
    /// The curve raises each sample to the power 100,000 over it. Null for every other
    /// curve.
    pub stated_gamma: Option<u32>,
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
    /// A display with a gamma of 2.2 and black at 0, for content that states that display.
    Gamma22,
    /// A display with a gamma of 2.8 and black at 0, for content that states that display.
    Gamma28,
    /// A power of 1 / gamma with black at 0, for a PNG that states the gamma in its `gAMA`
    /// chunk, which `stated_gamma` holds.
    PngGamma,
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
///
/// The window holds the 10 degree field the area limit is measured in: the field's width and
/// height rounded up, so that it holds every pixel the field reaches into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct WindowSize {
    /// Width in pixels.
    pub width: NonZeroU32,
    /// Height in pixels.
    pub height: NonZeroU32,
    /// The area of the field the window holds, which the rule set's area limit is a share of,
    /// in whole pixels. It is rounded so that a count of whole pixels breaks the limit exactly
    /// when it breaks the limit's share of the field's exact area. It can be fewer than the
    /// window's width times its height, and the limit of an area in the window is then a smaller
    /// share of the window than the rule set's share of the field.
    pub field_pixels: NonZeroU64,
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
    /// Identifier of the note. It keeps its meaning in every later release, and it can stop
    /// appearing in one.
    pub id: String,
    /// What a reader is told, in one sentence.
    pub summary: String,
    /// Path of the decision record with the sources, in the seizurecheck repository.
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
    /// The video meets the rule set's limits as seizurecheck measures them.
    Pass,
    /// The video breaks at least one of the rule set's limits.
    Fail,
}

/// The two colours at the start of a red flash failure, or why the analysis
/// could not identify a single pair.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RedTransition {
    /// Every sampled red transition at this frame has these endpoints.
    Measured {
        /// Luminance of the saturated red on the assumed display, in cd/m².
        red_cd_m2: Number,
        /// Luminance of the other colour on that display, in cd/m².
        other_cd_m2: Number,
    },
    /// The sampled changes do not identify one common pair of colours.
    NoCommonPair,
    /// Only the count of gradual changes fails at the start.
    GradualOnly,
    /// A requested time range may have cut off the start of the failure.
    RangeStart,
}

/// One place where the video broke a rule set's limit.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Failure {
    /// What failed.
    pub kind: FailureKind,
    /// The clause of the rule set's text that the video broke. For people; `kind` and `limit` say
    /// for a program what failed.
    pub clause: String,
    /// True when the clause is a recommendation, as ISO 9241-391:2016 5.3 is: the text says the
    /// content should stay within it, and seizurecheck reports a breach as a failure.
    pub recommendation: bool,
    /// The limit of the clause that the video broke.
    pub limit: Limit,
    /// When the failure starts: the first frame checked at which the video breaks the limit. For
    /// flashes and scene changes, the transitions or scene changes counted towards it began up to
    /// one second earlier. A duration failure starts once the flashing has gone on for too long,
    /// and `limit.first_transition` gives when the flashing began. With a time range, a time before the
    /// range is given as the range's first frame.
    pub start: Time,
    /// The last frame of the failure, which is part of it. To cut the failure out of the video, cut
    /// after this frame, not at its time: `end` gives the time at which the frame starts to be shown.
    pub end: Time,
    /// Every measured value next to its limit.
    pub measurements: Vec<Measurement>,
    /// The flash area, or the pattern's area, at the failure's peak.
    pub area: Area,
    /// A display window around the densest place of pixels over the count at this
    /// Trace failure's first frame. This is a viewing aid, not the measured region
    /// or the bounds of the entire failure. Null for other rule sets.
    pub focus: Option<Window>,
    /// Identifiers of the interpretations this failure relied on besides those its rule set
    /// relies on for every failure.
    pub interpretations: Vec<String>,
    /// True when the failure rests on an interpretation alone: `rests_on` names at least one.
    pub rests_on_interpretation: bool,
    /// Identifiers of the interpretations this failure rests on alone: under the lenient reading
    /// of any one of them, seizurecheck would not report the failure. Each is in
    /// `lenient_readings_evaluated`.
    pub rests_on: Vec<String>,
    /// True when seizurecheck would not report this failure with every interpretation of
    /// `lenient_readings_evaluated` read leniently together.
    pub removed_under_lenient_readings: bool,
    /// Identifiers of the interpretations the verdict relied on that can decide this kind of
    /// failure and whose lenient reading seizurecheck evaluates.
    pub lenient_readings_evaluated: Vec<String>,
    /// Identifiers of the interpretations the verdict relied on that can decide this kind of
    /// failure and whose lenient reading seizurecheck does not evaluate for it, because it needs
    /// another pass of a stage of the analysis, or because it reads the counts of single pixels
    /// and the failure is for a flash that moves. The failure can rest on one of them.
    pub lenient_readings_not_evaluated: Vec<String>,
    /// What the pattern check found in the largest failing pattern, so a reader can see what was
    /// found. Present on a pattern failure and null on any other.
    pub pattern: Option<PatternFound>,
    /// How many of the transitions of the flash area are balanced, added up over the frames of
    /// the failure. Present on a failure for luminance flashes whose flash area has at least as
    /// many transitions as one box has pixels, and null on any other. For each limit of a relaxed tier, the flash area here is the pixels
    /// over the flash limit. The numbers describe the failure and change nothing else of it.
    pub balanced_transitions: Option<BalancedTransitions>,
    /// The luminances at the start of a red flash failure, or why they are unavailable.
    /// Null for other kinds of failure.
    pub red_transition: Option<RedTransition>,
    /// Which measurement found the failure, in a report whose `presentation` says that the
    /// fields of an interlaced file were measured as well as its frames. Null when the frames
    /// as decoded were the only measurement.
    pub found_in: Option<FoundIn>,
    /// The display the failure was measured on, in a result whose `also_measured_with` lists
    /// another display than `photometric_model`. Null when the rule set measured the file on
    /// one display.
    pub measured_with: Option<PhotometricModel>,
}

/// The measurement of an interlaced file that found a failure or a warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FoundIn {
    /// The frames as decoded, with the two fields of an interlaced frame woven into one picture.
    Frames,
    /// The fields, each shown on its own as the model in `presentation` reconstructs it.
    Fields,
}

/// How many of a failure's transitions are balanced. The frame is cut into boxes, 128 pixels a
/// side at 1920 by 1080 and scaled with the frame. A transition is balanced when the rising and
/// the falling transitions of the flash area in its box, at its frame, differ by a quarter of
/// their number or less. Motion makes balanced transitions, and so do lights that are lit in
/// turn and noise. seizurecheck counts all of them as flashing, and the still frames of the HTML
/// report show which it is. From the share that ADR 0158 gives on, the failure names the
/// interpretation that says so.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct BalancedTransitions {
    /// The transitions of the pixels of the flash area, added up over the frames of the failure.
    pub(crate) transitions: NonZeroU64,
    /// Those of them that are balanced. At most `transitions`.
    pub(crate) balanced: u64,
    /// `balanced` divided by `transitions`.
    pub(crate) share: Number,
}

impl BalancedTransitions {
    /// `balanced` of `transitions` transitions, or `None` when more are balanced than there are.
    #[must_use]
    pub fn new(transitions: NonZeroU64, balanced: u64) -> Option<Self> {
        (balanced <= transitions.get()).then(|| Self {
            transitions,
            balanced,
            share: Number::ratio(balanced, transitions.get()),
        })
    }
}

/// What the pattern check found in the largest pattern of a pattern failure, at the frame where
/// it was largest.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PatternFound {
    /// When the first pixel of the failing patterns at the failure's start became a pattern
    /// pixel. A pattern counts once it has been on screen for 0.5 s.
    pub onset: Time,
    /// The shortest period of a stripe pair among the pattern's pixels.
    pub shortest_period: StripePeriod,
    /// The longest period of a stripe pair among the pattern's pixels.
    pub longest_period: StripePeriod,
    /// The pattern's pixels whose stripes are even: each period within 1/8 of the next. At most
    /// the pixels of the pattern area.
    pub even_pixels: u32,
}

/// The period of a light and a dark stripe.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct StripePeriod {
    /// The mean period along the scan line with the shortest one, in pixels of the frame, in
    /// steps of 1/16 pixel, rounded down.
    pub pixels: Number,
    /// The same period in cycles per degree of the viewer's vision, in steps of 1/1000, at
    /// the fine end of the band. This uses the stated picture and the stated distance or the
    /// nearest of a stated range, or the nearest default distance. When the page stretches the
    /// picture, the direction in which it draws a pixel larger gives a lower bound for the
    /// stripes in their own direction.
    pub cycles_per_degree: Number,
    /// The same at the coarse end of the band, from the farthest default viewing distance or
    /// the farthest of a stated range, and for a stated diagonal on a 16:9 screen of it turned
    /// the other way. When the page stretches the picture, the direction in which it draws a
    /// pixel smaller gives an upper bound. Null for a screen stated by width and height and seen
    /// from one distance, whose one viewing gives both ends.
    pub cycles_per_degree_at_coarse_end: Option<Number>,
}

/// The limit a failure broke. A clause can have several, as rule 1 (3) of the NHK/JBA guideline
/// has.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Limit {
    /// The flash limit: more transitions within one second than the rule set allows, over the
    /// area limit. The measurements give the count.
    FlashLimit,
    /// The flash limit of a relaxed tier, such as 5 flashes within one second under the NHK/JBA
    /// guideline. The measurements give the count against it.
    RelaxedFlashes,
    /// The strength limit of a relaxed tier: flashing above the flash limit with runs stronger
    /// than this, over the area limit. The area is the pixels with a stronger run.
    RelaxedStrength {
        /// The strongest change a run may have, in cd/m2.
        change_cd_m2: u32,
        /// How a run's change breaks it.
        comparison: Comparison,
        /// For HDR content: from a darker state on, a share of the darker state takes the place
        /// of `change_cd_m2`. Null where the limit is the same for every darker state.
        darker_state_share: Option<DarkerStateShare>,
    },
    /// The duration limit of a relaxed tier: flashing above the flash limit that went on for
    /// longer than the tier allows. The measurements give the duration against the limit.
    RelaxedDuration {
        /// The first transition of the flashing.
        first_transition: Time,
        /// The latest transition of the flashing up to the end of the failure, which is part of
        /// the flashing.
        last_transition: Time,
    },
    /// The limit on scene changes within one second. The area is the most pixels that took part
    /// in one scene change of the failure, against the share a scene change needs.
    SceneChanges,
    /// The flash limit, broken by a flash that moves across the picture: too few pixels see
    /// too many transitions, but as many changes in a row each cover more than the area limit.
    /// The area is that of the smallest of these changes.
    MovingFlashes,
    /// The area limit of a pattern rule. The measurements give the stripe pairs.
    PatternArea,
}

impl FailureKind {
    /// Whether the kind is one of the pattern check's.
    const fn is_pattern(self) -> bool {
        matches!(self, Self::StationaryPattern | Self::ChangingPattern)
    }
}

impl Limit {
    /// Whether a failure of `kind` can break this limit.
    fn fits(&self, kind: FailureKind) -> bool {
        match self {
            Self::FlashLimit | Self::MovingFlashes => {
                matches!(kind, FailureKind::LuminanceFlash | FailureKind::RedFlash)
            }
            Self::RelaxedFlashes | Self::RelaxedStrength { .. } | Self::RelaxedDuration { .. } => {
                kind == FailureKind::LuminanceFlash
            }
            Self::SceneChanges => kind == FailureKind::SceneChange,
            Self::PatternArea => kind.is_pattern(),
        }
    }

    /// The times a duration of the relaxed tier runs between, or `None` for any other limit.
    const fn duration_span(&self) -> Option<(Time, Time)> {
        match *self {
            Self::RelaxedDuration {
                first_transition,
                last_transition,
            } => Some((first_transition, last_transition)),
            Self::FlashLimit
            | Self::RelaxedFlashes
            | Self::RelaxedStrength { .. }
            | Self::SceneChanges
            | Self::MovingFlashes
            | Self::PatternArea => None,
        }
    }
}

impl Failure {
    /// Whether the findings fit the failure: the pattern findings present on a pattern kind
    /// only, with an onset no later than the start and no more even pixels than the pattern
    /// area, and balanced transitions on no other kind than a luminance flash.
    fn findings_fit(&self) -> bool {
        if self.balanced_transitions.is_some() && self.kind != FailureKind::LuminanceFlash {
            return false;
        }
        if self.red_transition.is_some() != (self.kind == FailureKind::RedFlash) {
            return false;
        }
        if let Some(RedTransition::Measured {
            red_cd_m2,
            other_cd_m2,
        }) = self.red_transition
            && (red_cd_m2.value() < 0.0 || other_cd_m2.value() < 0.0)
        {
            return false;
        }
        match &self.pattern {
            None => !self.kind.is_pattern(),
            Some(found) => {
                self.kind.is_pattern()
                    && !found.onset.is_after(self.start)
                    && found.even_pixels <= self.area.pixels
            }
        }
    }
}

impl Warning {
    /// Whether the findings fit the warning's kind.
    fn findings_fit(&self) -> bool {
        self.uncounted_fits() && self.solid_angle_fits()
    }

    /// Whether the solid angle fits the warning: present on a flash that is large in the view
    /// only, and above its limit there while the area is within its own.
    fn solid_angle_fits(&self) -> bool {
        match self.solid_angle {
            None => self.kind != WarningKind::LargeInView,
            Some(angle) => {
                self.kind == WarningKind::LargeInView
                    && angle.steradians.value() > angle.limit_steradians.value()
                    && !self.area.is_over_its_limit()
            }
        }
    }

    /// Whether the uncounted pixels fit the warning: present on an uncounted pattern only, each
    /// reason with no more pixels than the warning's area.
    fn uncounted_fits(&self) -> bool {
        match self.uncounted {
            None => self.kind != WarningKind::UncountedPattern,
            Some(uncounted) => {
                self.kind == WarningKind::UncountedPattern
                    && uncounted.incoherent_pixels <= self.area.pixels
                    && uncounted.checkerboard_pixels <= self.area.pixels
            }
        }
    }
}

/// A share of the darker state that limits a change, from a level of the darker state on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DarkerStateShare {
    /// The share applies when the darker state is at this many cd/m2 or more.
    pub from_cd_m2: u32,
    /// The limit is `numerator / denominator` of the darker state.
    pub numerator: u32,
    /// See `numerator`.
    pub denominator: u32,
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
    StationaryPattern,
    /// A regular pattern that changes direction, oscillates, flashes or reverses its contrast,
    /// over the limit for changing patterns.
    ChangingPattern,
}

/// A measured value next to the limit it broke.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Measurement {
    /// What was measured.
    pub quantity: Quantity,
    /// The measured value.
    pub measured: Number,
    /// Whether the true value can be higher than the measured one. The transitions of a flash can be
    /// more where the analysis stopped counting, and are exact where this is false, also above the
    /// limit.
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
    /// Light-dark pairs of stripes in a pattern.
    StripePairs,
}

/// The largest flash area of one kind that stayed within the area limit, and when. Why:
/// `docs/adr/0531-a-pass-says-how-large-a-flash-came-within-the-area-limit.md`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct LargestFlashArea {
    /// Luminance flashes or red flashes.
    pub kind: FailureKind,
    /// The first frame that reached the area.
    pub at: Time,
    /// The pixels with more transitions within the last second than the flash limit allows,
    /// against the area limit they stayed within.
    pub area: Area,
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
    /// exceeds its count, such as the Trace 2024 proposal, has the limit 0 with `more_than`. In
    /// a window it is the rule set's share of the field the window holds, given as a share of
    /// the window's pixels. See `field_pixels` of the matching entry in `window` or `other_windows`.
    pub(crate) limit: Number,
    /// How the share breaks the limit.
    pub(crate) comparison: Comparison,
}

impl Area {
    /// Whether the area breaks its limit.
    fn is_over_its_limit(&self) -> bool {
        match self.comparison {
            Comparison::MoreThan => self.share.value() > self.limit.value(),
            Comparison::AtLeast => self.share.value() >= self.limit.value(),
        }
    }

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
        let region_pixels = window.pixels();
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

impl Window {
    /// The pixels inside the frame, even when the window extends beyond it.
    pub(crate) fn pixels(self) -> u64 {
        u64::from(self.width.get()) * u64::from(self.height.get())
    }
}

/// A finding that doesn't change the verdict.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Warning {
    /// What the warning is about.
    pub kind: WarningKind,
    /// The clause of the rule set's text it refers to.
    pub clause: String,
    /// The first frame it is about.
    pub start: Time,
    /// The last frame it is about, which is part of it, as `end` of a failure is.
    pub end: Time,
    /// The largest area the warning is about within its span, against its area limit: the flash
    /// area for extended flashing and for a relaxed tier, the largest change of the lit area for a
    /// possible flash on a moving object, estimated from a sample of the pixels, or the pixels of a
    /// pattern warning. The area is over the limit, except where extended flashing is over the
    /// count limit on a smaller area, and for a flash that is large in the view, whose area is
    /// within the limit.
    pub area: Area,
    /// Identifiers of the interpretations it relied on.
    pub interpretations: Vec<String>,
    /// For an uncounted pattern: of the pixels of `area`, those the pattern check did not count
    /// for each reason. Null for any other kind.
    pub uncounted: Option<UncountedPixels>,
    /// For a flash that is large in the view: how much of the view its largest area covers. Null
    /// for any other kind.
    pub solid_angle: Option<SolidAngle>,
    /// Which measurement raised the warning, as `found_in` of a failure says.
    pub found_in: Option<FoundIn>,
    /// The display the warning was measured on, as `measured_with` of a failure says.
    pub measured_with: Option<PhotometricModel>,
}

/// How much of the view an area on the screen covers at the report's viewing condition, from the
/// nearest distance it assumes, taken to lie in the middle of the view. For a stated range of
/// distances that is `viewing_distance_mm`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct SolidAngle {
    /// The area on the screen over the square of the distance, in steradians.
    pub steradians: Number,
    /// The most that is not large in the view, in steradians.
    pub limit_steradians: Number,
}

/// Why the stripes of an uncounted pattern were not counted, in pixels of the frame. A pixel can
/// be in both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct UncountedPixels {
    /// Pixels whose stripes do not continue from one line to the next.
    pub incoherent_pixels: u32,
    /// Pixels whose stripes cross like a checkerboard.
    pub checkerboard_pixels: u32,
}

/// What a warning is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WarningKind {
    /// Extended flashing: flashing near the rule set's limits that fills at least 80% of a
    /// five-second span. The texts mention it and set no limit, so it never changes a verdict.
    ExtendedFlashing,
    /// A possible flash on an object that moves across the picture. The lit area of the frame goes
    /// up and down by more than `limit` of `area`, more often within a second than the rule set's
    /// flash limit allows, too few pixels see enough of it for the verdict, and the places that change
    /// overlap too little to count as one flash that moves. So seizurecheck cannot judge the case. A video without this warning can still hold
    /// such a flash.
    MovingFlash,
    /// Flashing above the flash limit on an area that the rule set allows as a share of the frame
    /// and that covers more than 0.006 sr of the view, the area that a consensus of 2005 gives
    /// beside a quarter of the screen. `solid_angle` gives how much.
    LargeInView,
    /// The flashing of the warning's time span stays within the limits only under the relaxed
    /// tier of rule 1 (3) of the NHK/JBA guideline, revision of 1 April 2020. Other flashing can
    /// still fail the video.
    RelaxedTier,
    /// No pattern is over an area limit, but the patterns of a frame together are.
    PatternsAddUp,
    /// For 0.5 s or longer, stripes over 25% of the frame were not counted, because they do not
    /// continue from one line to the next or cross like a checkerboard.
    UncountedPattern,
    /// A pattern over 25% of the frame flows smoothly in one direction, which the text exempts.
    FlowingPattern,
    /// A pattern over 25% of the frame left before it had been on screen for 0.5 s, a time the
    /// text does not state.
    ShortPattern,
}

/// A named, documented choice of a measurable value where a standard bans something without
/// saying how to measure it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Interpretation {
    /// Identifier of the interpretation. It keeps its meaning in every later release, and it can
    /// stop appearing in one.
    pub id: String,
    /// What was chosen, in one line. For people, as `applied_reading` is.
    pub title: String,
    /// The reading seizurecheck applies, in a few words that fit into a sentence, such as "sRGB
    /// curve on a screen with white at 200 cd/m2". The sentences of the HTML report and the
    /// summary name the interpretation by these words, with its identifier after them.
    pub applied_reading: String,
    /// Path of the decision record in the seizurecheck repository.
    pub record: String,
    /// What seizurecheck does with the interpretation's lenient reading under this rule set.
    pub lenient_reading: LenientReading,
    /// Whether the applied reading is the stricter side of a point the standard's text is silent
    /// on. The summary and the HTML report name such a reading next to a fail when every failure
    /// rests on it. Kept out of the JSON report, whose verdicts and lists already say what a
    /// failure rests on. Why:
    /// `docs/adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md`.
    #[serde(skip)]
    #[schemars(skip)]
    pub stricter_side: bool,
}

/// What seizurecheck does with the lenient reading of an interpretation: the reading of the text
/// under which the fewest videos fail. The reasons are in
/// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LenientReading {
    /// seizurecheck evaluates the lenient reading exactly, and each failure says whether it rests on
    /// it.
    Evaluated,
    /// The reading seizurecheck applies is already the lenient one.
    Applied,
    /// seizurecheck does not evaluate the lenient reading, because it needs another pass of a stage
    /// of the analysis, or the file decoded again.
    NotEvaluated,
    /// There is no lenient reading to test: no reading seizurecheck can measure fails fewer videos.
    /// The readings weighed fail more videos of one kind and fewer of another, or there is no
    /// other reading.
    None,
}

/// A stretch of time in which a rule set's transition count was constant and above zero.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct CountStretch {
    /// What was counted.
    pub kind: FailureKind,
    /// The first frame of the stretch.
    pub start: Time,
    /// Where the count stops: the start of the first frame after the stretch, which is not part of
    /// it, or at the end of the video the end of the last frame. In two places the frame at `until`
    /// can still be part of the stretch, because the report knows no later time: where a time range
    /// ends before the video does, and at the last frame of a file that does not state how long it
    /// is shown. It is not part of it where another stretch of the same `kind` starts at that time.
    /// In these two places `until` can be equal to `start`. Where the fields of a video were
    /// measured, a count can change between the two fields of one frame, so compare the times and
    /// not the frame numbers. A failure gives its last frame in `end` instead, which is part of it.
    pub until: Time,
    /// The count during the stretch.
    pub count: u32,
    /// Whether the real count can be higher than this value, as `lower_bound` of a failure says.
    pub lower_bound: bool,
}

/// A count limit of a rule set, for one kind of count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct CountLimit {
    /// What is counted.
    pub kind: FailureKind,
    /// A count above this value has the `effect` when the flash area is large enough.
    pub limit: u32,
    /// What a count above the limit does.
    pub effect: CountEffect,
}

/// What a count above a count limit does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CountEffect {
    /// The rule set fails.
    Fails,
    /// The relaxed tier of the rule set applies, whose own limits then decide.
    RelaxedTier,
}

/// A time from the start of the video, exact as a fraction of seconds and also in seconds, with
/// the frame shown at it and that frame's timecode. Why:
/// `docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct Time {
    /// The time in seconds, `numerator / denominator`, for reading.
    seconds: Number,
    /// Numerator of the exact time in seconds.
    numerator: u64,
    /// Denominator of the exact time in seconds.
    denominator: NonZeroU64,
    /// The frame shown at this time, counted from 0 at the first frame in steps of
    /// `video.frame_rate`; the time a field starts at names the frame of that field.
    /// `video.duration` gives the frames that fit in it. Null when the video has no frame rate,
    /// and for the margins of a time range.
    frame: Option<u64>,
    /// The timecode of that frame, counted on from the timecode the file states for its first
    /// frame, as `video.timecode` gives it. Null when the file states none, or when the video has
    /// no frame rate a timecode counts in.
    timecode: Option<Timecode>,
    /// The pass of a looping animated image that holds this time, and the time in the file. Null
    /// for a file that does not loop, for lengths and margins, and when decoding stopped before
    /// the first pass ended. In the report since schema version 3.0.
    pass: Option<Pass>,
}

/// One showing of the frames of a looping animated image, and a time in it as the file counts
/// it. Why:
/// `docs/adr/0491-the-report-gives-the-length-of-an-animated-image-and-the-pass-of-each-time.md`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, JsonSchema)]
pub struct Pass {
    /// Which pass, counted from 1.
    number: u64,
    /// The time from the start of the pass in seconds, `numerator / denominator`, for reading.
    seconds: Number,
    /// Numerator of the exact time in seconds.
    numerator: u64,
    /// Denominator of the exact time in seconds.
    denominator: NonZeroU64,
}

impl Pass {
    /// Which pass, counted from 1.
    #[must_use]
    pub const fn number(self) -> u64 {
        self.number
    }

    /// The time from the start of the pass, which is the time in the file.
    #[must_use]
    pub fn in_the_file(self) -> Time {
        Time::new(self.numerator, self.denominator)
    }
}

impl Time {
    /// Whether this is the start of the first frame.
    pub(crate) const fn is_the_start(self) -> bool {
        self.numerator == 0
    }

    /// The time `numerator / denominator` seconds, for example a frame's presentation timestamp
    /// times its stream's time base, with no frame and no timecode.
    #[must_use]
    pub fn new(numerator: u64, denominator: NonZeroU64) -> Self {
        Self {
            seconds: Number::ratio(numerator, denominator.get()),
            numerator,
            denominator,
            frame: None,
            timecode: None,
            pass: None,
        }
    }

    /// The same time in a loop whose passes last `length` each, with the pass that holds it. A
    /// time at which one pass ends and the next starts lies in the next. A loop of length 0 has
    /// no passes.
    #[must_use]
    pub fn in_a_loop_of(self, length: Self) -> Self {
        let (own, of_length) = (
            u128::from(self.denominator.get()),
            u128::from(length.denominator.get()),
        );
        let at = u128::from(self.numerator) * of_length;
        let pass = u128::from(length.numerator) * own;
        if pass == 0 {
            return self;
        }
        let number = u64::try_from(at / pass)
            .unwrap_or(u64::MAX)
            .saturating_add(1);
        // Of one denominator, the usual case, the rest keeps it.
        let (rest, whole) = if own == of_length {
            (at % pass / own, own)
        } else {
            (at % pass, own * of_length)
        };
        let in_the_file = Self::fraction(rest, whole);
        Self {
            pass: Some(Pass {
                number,
                seconds: in_the_file.seconds,
                numerator: in_the_file.numerator,
                denominator: in_the_file.denominator,
            }),
            ..self
        }
    }

    /// The pass of a looping animated image that holds this time.
    #[must_use]
    pub const fn pass(self) -> Option<Pass> {
        self.pass
    }

    /// The same time at frame `frame`, whose timecode is `timecode`, if the file has one.
    #[must_use]
    pub const fn at_frame(self, frame: u64, timecode: Option<Timecode>) -> Self {
        Self {
            frame: Some(frame),
            timecode,
            ..self
        }
    }

    /// The frame at this time, counted from 0 at the first frame, when the video has a frame
    /// rate.
    #[must_use]
    pub const fn frame(self) -> Option<u64> {
        self.frame
    }

    /// The timecode of the frame at this time, when the file states a start timecode.
    #[must_use]
    pub const fn timecode(self) -> Option<Timecode> {
        self.timecode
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

    /// The time in seconds, for reading and drawing. [`Report::to_json`] also gives the exact
    /// fraction.
    #[must_use]
    pub const fn seconds(self) -> f64 {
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
        Self::fraction(
            u128::from(self.numerator) * two - u128::from(other.numerator) * one,
            one * two,
        )
    }

    /// The time `numerator / denominator`, exact where both fit in 64 bits, and rounded down to
    /// whole nanoseconds where they do not. `denominator` is not 0.
    fn fraction(numerator: u128, denominator: u128) -> Self {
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
    pub(crate) fn ratio(numerator: u64, denominator: u64) -> Self {
        #[expect(
            clippy::cast_precision_loss,
            reason = "report values for reading; pixel counts and frame times are far below 2^53, where the conversion is exact"
        )]
        Self(numerator as f64 / denominator as f64)
    }
}

impl Number {
    /// The value. It is never infinite or NaN.
    #[must_use]
    pub const fn value(self) -> f64 {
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

/// A SMPTE timecode: hours, minutes, seconds and frames, written as `10:00:03:19`, and with `;`
/// before the frames in drop frame, as in `00:01:00;02`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timecode {
    hours: u8,
    minutes: u8,
    seconds: u8,
    frames: u16,
    drop_frame: bool,
}

impl Timecode {
    /// The label `hours:minutes:seconds:frames`, or `;` before the frames for drop frame.
    #[must_use]
    pub const fn new(hours: u8, minutes: u8, seconds: u8, frames: u16, drop_frame: bool) -> Self {
        Self {
            hours,
            minutes,
            seconds,
            frames,
            drop_frame,
        }
    }
}

impl std::fmt::Display for Timecode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let separator = if self.drop_frame { ';' } else { ':' };
        write!(
            formatter,
            "{:02}:{:02}:{:02}{separator}{:02}",
            self.hours, self.minutes, self.seconds, self.frames
        )
    }
}

impl Serialize for Timecode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl JsonSchema for Timecode {
    fn schema_name() -> Cow<'static, str> {
        "Timecode".into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A SMPTE timecode, hours, minutes, seconds and frames, such as \
                            10:00:03:19, with ; before the frames in drop frame.",
            "type": "string",
            "pattern": "^[0-9]{2}:[0-9]{2}:[0-9]{2}[:;][0-9]{2,5}$",
        })
    }
}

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

/// The measurement of an interlaced file's fields, each shown on its own under a named model, and
/// the source picture and field of each failure found in the fields.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PresentationReport {
    /// Name of the selected reconstruction.
    pub model: PresentationModel,
    /// What the reconstruction assumes about presentation, without identifying a player.
    pub assumption: String,
    /// Stored-picture format before reconstruction, at the size a player shows the pictures.
    pub source_video: Video,
    /// Source field order used by this fixed-order model.
    pub source_field_order: PresentationOrder,
    /// Where the field order of the source pictures comes from.
    pub field_order_origin: FieldOrderOrigin,
    /// Prepared sample field order.
    pub analysis_field_order: PresentationOrder,
    /// Number of source pictures represented through the last sample offered to analysis.
    pub source_pictures: u64,
    /// Number of samples offered, including time-range warm-up and trailing margin.
    pub samples: u64,
    /// Independent source of picture durations, including the final picture.
    pub interval_origin: PresentationIntervalOrigin,
    /// Where and why the model stopped before the end of the file or of the time range, or null
    /// when it measured the fields to the end. The fields after that time are not measured, and
    /// `not_covered` has the entry `flashes-between-fields`.
    pub stopped: Option<FieldsStopped>,
    /// The source picture and field of each failure found in the fields.
    pub failures: Vec<PresentationFailure>,
}

/// Where the model stopped measuring the fields before the end.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FieldsStopped {
    /// The end of the last field measured.
    pub at: Time,
    /// What in the file the model could not measure, as the model's refusal or the decoder's
    /// error says it.
    pub reason: String,
}

/// Source identity of one reported presentation sample.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SourceSample {
    /// Zero-based presentation index from the beginning of the file.
    pub sample: u64,
    /// Zero-based source picture index.
    pub picture: u64,
    /// Top field, bottom field, or whole progressive picture.
    pub field: PresentationField,
    /// Exact time relative to the first presentation sample.
    pub time: Time,
}

/// Identities of a failure's endpoints and still frame under the explicit model.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PresentationFailure {
    /// The `id` of the rule set.
    pub rule_set: String,
    /// Zero-based failure index within that rule set.
    pub failure: u64,
    /// First failing sample.
    pub first: SourceSample,
    /// Last failing sample.
    pub last: SourceSample,
    /// Sample whose display focus is shown, when that failure has a focus.
    pub focus: Option<SourceSample>,
    /// Sample of the first HTML still; a longer failure's last still shows `last`.
    pub still: SourceSample,
}

/// Supported explicit reconstruction models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresentationModel {
    /// Repeat rows from the selected field at exact half-picture intervals.
    SpatialBobRepeat,
}

/// Fixed order of a source or analysis sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresentationOrder {
    /// One progressive picture per sample.
    Progressive,
    /// Top then bottom field.
    TopFieldFirst,
    /// Bottom then top field.
    BottomFieldFirst,
}

/// Evidence behind each source picture's reported field order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldOrderOrigin {
    /// The decoder's retained per-picture flags.
    DecoderOutput,
    /// The order that each picture states in its header, for a codec whose decoder flags none. In the
    /// report since schema version 5.0.
    PictureHeader,
    /// The order in which the fields are coded, for a codec whose decoder flags none and whose pictures don't
    /// say which field is shown first. In the report since schema version 5.0.
    CodedOrder,
}

/// Independent declaration establishing picture duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresentationIntervalOrigin {
    /// Exact scale/rate from the selected AVI stream header.
    AviStreamHeader,
    /// Exact MPEG-2 sequence rate.
    Mpeg2Sequence,
    /// Two clock ticks from the active H.264 sequence's video usability information.
    H264Vui,
    /// The edit rate of an MXF track, each picture one edit unit.
    MxfEditRate,
    /// The sample table of an MP4 or MOV track, every sample of one duration.
    Mp4SampleTable,
    /// The code that ran the analysis stated it, and not the file. The command never writes this value.
    CallerDeclared,
}

/// Part of the stored picture used by one sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresentationField {
    /// Even stored rows, starting at row 0.
    Top,
    /// Odd stored rows, starting at row 1.
    Bottom,
    /// An unchanged progressive picture.
    WholePicture,
}

impl std::fmt::Display for PresentationField {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::WholePicture => "whole-picture",
        })
    }
}

impl PresentationReport {
    fn check(&self, report: &Report) -> Result<(), ReportError> {
        let refuse = |reason| ReportError::Presentation { reason };
        let expected_pictures = match self.source_field_order {
            PresentationOrder::Progressive => self.samples,
            PresentationOrder::TopFieldFirst | PresentationOrder::BottomFieldFirst => {
                self.samples.div_ceil(2)
            }
        };
        if self.samples == 0
            || self.source_field_order == PresentationOrder::Progressive
            || self.source_pictures != expected_pictures
            || self.analysis_field_order != PresentationOrder::Progressive
            || self.source_video.width != report.video.width
            || self.source_video.height != report.video.height
        {
            return Err(refuse(
                "an interlaced source, counts, full-height raster and progressive output must agree \
                 with the model",
            ));
        }
        self.check_measurements(report)?;
        let mut seen = std::collections::BTreeSet::new();
        let mut times = std::collections::BTreeMap::new();
        for identity in &self.failures {
            if !seen.insert((&identity.rule_set, identity.failure)) {
                return Err(refuse("a failure identity must appear only once"));
            }
            let failure = report
                .rule_sets
                .iter()
                .find(|rule| rule.id == identity.rule_set)
                .and_then(|rule| {
                    usize::try_from(identity.failure)
                        .ok()
                        .and_then(|index| rule.failures.get(index))
                })
                .filter(|failure| failure.found_in == Some(FoundIn::Fields))
                .ok_or_else(|| {
                    refuse("source identities must name failures found in the fields")
                })?;
            if self
                .stopped
                .as_ref()
                .is_some_and(|stopped| identity.last.time.is_after(stopped.at))
            {
                return Err(refuse(
                    "a failure found in the fields must end before the model stopped",
                ));
            }
            if !self.valid_sample(&identity.first)
                || !self.valid_sample(&identity.last)
                || identity.first.sample > identity.last.sample
                || identity.first.time.cmp_exact(failure.start) != Ordering::Equal
                || identity.last.time.cmp_exact(failure.end) != Ordering::Equal
            {
                return Err(refuse(
                    "failure endpoints must name emitted samples at the reported times",
                ));
            }
            for sample in [&identity.first, &identity.last] {
                if times
                    .insert(sample.sample, sample.time)
                    .is_some_and(|time: Time| time.cmp_exact(sample.time) != Ordering::Equal)
                {
                    return Err(refuse("one presentation sample must have one exact time"));
                }
            }
            if !identity.still.same_sample(&identity.first)
                || match (&identity.focus, &failure.focus) {
                    (Some(focus), Some(_)) => !focus.same_sample(&identity.first),
                    (None, None) => false,
                    _ => true,
                }
            {
                return Err(refuse(
                    "the still and spatial focus must identify the first failing sample",
                ));
            }
        }
        if times
            .values()
            .zip(times.values().skip(1))
            .any(|(earlier, later)| earlier.cmp_exact(*later) != Ordering::Less)
        {
            return Err(refuse(
                "presentation times must increase with sample indices",
            ));
        }
        Ok(())
    }

    /// Whether every failure and warning names its measurement, and every failure found in the
    /// fields has a source identity.
    fn check_measurements(&self, report: &Report) -> Result<(), ReportError> {
        let refuse = |reason| ReportError::Presentation { reason };
        if report
            .rule_sets
            .iter()
            .flat_map(RuleSetResult::measurements_named)
            .any(|named| !named)
        {
            return Err(refuse(
                "every failure and warning must name the measurement that found it",
            ));
        }
        let expected_failures: usize = report
            .rule_sets
            .iter()
            .flat_map(|rule| &rule.failures)
            .filter(|failure| failure.found_in == Some(FoundIn::Fields))
            .count();
        if self.failures.len() != expected_failures {
            return Err(refuse(
                "every failure found in the fields needs exactly one source identity",
            ));
        }
        Ok(())
    }

    fn valid_sample(&self, sample: &SourceSample) -> bool {
        if sample.sample >= self.samples || sample.picture >= self.source_pictures {
            return false;
        }
        let (picture, field) = match self.source_field_order {
            PresentationOrder::Progressive => (sample.sample, PresentationField::WholePicture),
            PresentationOrder::TopFieldFirst | PresentationOrder::BottomFieldFirst => {
                let top = sample.sample % 2
                    == u64::from(self.source_field_order == PresentationOrder::BottomFieldFirst);
                (
                    sample.sample / 2,
                    if top {
                        PresentationField::Top
                    } else {
                        PresentationField::Bottom
                    },
                )
            }
        };
        sample.picture == picture && sample.field == field
    }
}

impl SourceSample {
    fn same_sample(&self, other: &Self) -> bool {
        self.sample == other.sample
            && self.picture == other.picture
            && self.field == other.field
            && self.time.cmp_exact(other.time) == Ordering::Equal
    }
}
