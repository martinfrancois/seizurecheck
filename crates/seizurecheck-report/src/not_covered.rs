//! The one list of everything in a file that a pass says nothing about. Why:
//! `docs/adr/0630-one-list-with-ids-names-everything-a-pass-leaves-out.md`.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Serialize, Serializer};

use crate::ReportError;
use crate::html::outside_the_time_range;
use crate::model::{Scan, TimeRange, Video};

/// Something in this file that a pass says nothing about: a kind of flashing seizurecheck does not
/// look for yet, or a part of the video that was not analysed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct NotCovered {
    id: NotCoveredId,
    /// The same for a person, as a phrase or as sentences. The words can change in any release,
    /// so a program goes by `id`.
    text: String,
    /// The start of the text, up to the reason.
    #[serde(skip)]
    #[schemars(skip)]
    what: String,
    /// The end of the text, whole sentences that say why the file has the entry.
    #[serde(skip)]
    #[schemars(skip)]
    reason: Option<String>,
}

impl NotCovered {
    /// An entry that every file, or every file of its kind, has.
    #[must_use]
    pub fn new(id: NotCoveredId, what: impl Into<String>) -> Self {
        let what = what.into();
        Self {
            id,
            text: what.clone(),
            what,
            reason: None,
        }
    }

    /// The same entry with the reason this file has it, in whole sentences.
    #[must_use]
    pub fn because(mut self, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        self.text = format!("{}. {reason}", self.what);
        self.reason = Some(reason);
        self
    }

    /// What names the entry to a program.
    #[must_use]
    pub const fn id(&self) -> NotCoveredId {
        self.id
    }

    /// The entry for a person.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text without the reason.
    pub(crate) fn what(&self) -> &str {
        &self.what
    }

    /// Why this file has the entry, when the entry says it.
    pub(crate) fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
}

/// Declares [`NotCoveredId`], the identifier of each variant and the list of all of them, so that
/// no identifier can be left out of the list.
macro_rules! not_covered_ids {
    ($($(#[$doc:meta])* $variant:ident = $id:literal,)*) => {
        /// What names an entry of the list of everything a pass says nothing about. An
        /// identifier keeps its meaning in every later release.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub enum NotCoveredId {
            $($(#[$doc])* $variant,)*
        }

        impl NotCoveredId {
            /// Every identifier a report can hold.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// The identifier as the JSON report writes it.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $id,)*
                }
            }
        }
    };
}

not_covered_ids! {
    /// Some flashes on an object that moves across the picture.
    MovingFlashes = "moving-flashes",
    /// Flashes between the two fields of an interlaced frame, where the fields were not measured
    /// or not up to the end.
    FlashesBetweenFields = "flashes-between-fields",
    /// Flashes when a player shows the fields in the other order, which the container states.
    OtherFieldOrder = "other-field-order",
    /// The start of the video, left out or possibly left out.
    StartLeftOut = "start-left-out",
    /// Pictures FFmpeg dropped inside the video.
    DroppedPictures = "dropped-pictures",
    /// The last picture of the video, which is cut short.
    LastPictureLeftOut = "last-picture-left-out",
    /// Slots of the frame rate's grid that hold no frame.
    EmptyFrameSlots = "empty-frame-slots",
    /// Frames after the end of a video whose length the file does not state.
    UnstatedLength = "unstated-length",
    /// The other video streams of the file.
    OtherVideoStreams = "other-video-streams",
    /// The file outside the time range that was checked.
    OutsideTheTimeRange = "outside-the-time-range",
}

impl NotCoveredId {
    /// Whether the entry is a kind of flashing seizurecheck does not check yet, and not a part of
    /// the file it left out.
    pub(crate) const fn is_not_checked(self) -> bool {
        match self {
            Self::MovingFlashes | Self::FlashesBetweenFields | Self::OtherFieldOrder => true,
            Self::StartLeftOut
            | Self::DroppedPictures
            | Self::LastPictureLeftOut
            | Self::EmptyFrameSlots
            | Self::UnstatedLength
            | Self::OtherVideoStreams
            | Self::OutsideTheTimeRange => false,
        }
    }
}

impl std::fmt::Display for NotCoveredId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl Serialize for NotCoveredId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl JsonSchema for NotCoveredId {
    fn schema_name() -> Cow<'static, str> {
        "NotCoveredId".into()
    }

    // The known identifiers are examples and no `enum`: a program whose types are generated from this
    // schema then reads any identifier, and meets one it does not know as data and not as an error.
    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        let known: Vec<&str> = Self::ALL.iter().map(|id| id.as_str()).collect();
        json_schema!({
            "description": "What names the entry to a program. An identifier keeps its meaning in \
                            every later release. A later release can add one, and one can stop \
                            appearing. A person should \
                            look at a pass that holds an identifier the reader does not know. The \
                            examples are all identifiers of this release.",
            "type": "string",
            "examples": known,
        })
    }
}

impl Video {
    /// The entries of the list that the fields of the video ask for, each in the words of the
    /// HTML report. `of_a_time_range` says whether the verdicts cover a time range of the video
    /// alone. Public for building a report: a program reads [`crate::Report::not_covered`], which has
    /// every entry.
    #[doc(hidden)]
    #[must_use]
    pub fn not_covered(&self, of_a_time_range: bool) -> Vec<NotCovered> {
        let start = self.start_left_out.map(|start| start.in_words());
        let dropped = self
            .dropped_pictures
            .map(|dropped| dropped.in_words(&self.codec, of_a_time_range));
        let slots = self.empty_frame_slots.map(|slots| slots.in_words());
        let unstated = self.unstated_length.map(|unstated| unstated.in_words());
        [
            (NotCoveredId::StartLeftOut, start),
            (NotCoveredId::DroppedPictures, dropped),
            (NotCoveredId::EmptyFrameSlots, slots),
            (NotCoveredId::UnstatedLength, unstated),
        ]
        .into_iter()
        .filter_map(|(id, words)| words.map(|words| NotCovered::new(id, words)))
        .collect()
    }

    /// Whether each field of the video that names a part left out is set, with the entry it asks for.
    fn parts_left_out(&self) -> [(NotCoveredId, bool); 4] {
        // Every field by name, so that a new one stops the build here until someone has decided
        // whether a pass says nothing about what it names.
        let Self {
            width: _,
            height: _,
            frames: _,
            duration: _,
            loop_duration: _,
            frame_rate: _,
            scan: _,
            codec: _,
            container: _,
            stream: _,
            timecode: _,
            colour: _,
            empty_frame_slots,
            unstated_length,
            start_left_out,
            dropped_pictures,
        } = self;
        [
            (NotCoveredId::StartLeftOut, start_left_out.is_some()),
            (NotCoveredId::DroppedPictures, dropped_pictures.is_some()),
            (NotCoveredId::EmptyFrameSlots, empty_frame_slots.is_some()),
            (NotCoveredId::UnstatedLength, unstated_length.is_some()),
        ]
    }
}

/// How far the fields of the video were measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldsMeasured {
    /// Not at all: the video is not interlaced, or its fields could not be measured.
    No,
    /// Up to where the model stopped.
    InPart,
    /// To the end.
    ToTheEnd,
}

/// Checks that `entries` say what the rest of the report says: one entry for each field of
/// `video` that names a part left out and none for a field that is null, no identifier twice, no empty
/// text, and flashes between the fields exactly where they were not measured to the end.
pub(crate) fn check(
    entries: &[NotCovered],
    video: &Video,
    fields: FieldsMeasured,
) -> Result<(), ReportError> {
    let refused = |id, reason| Err(ReportError::NotCovered { id, reason });
    let mut seen = std::collections::BTreeSet::new();
    for entry in entries {
        if !seen.insert(entry.id) {
            return refused(entry.id, "it is there twice");
        }
        let empty = |text: &str| text.trim().is_empty();
        if empty(&entry.what) || entry.reason.as_deref().is_some_and(empty) {
            return refused(entry.id, "its text or its reason is empty");
        }
    }
    for (id, left_out) in video.parts_left_out() {
        match (left_out, seen.contains(&id)) {
            (true, false) => return refused(id, "the video has it and the list does not"),
            (false, true) => return refused(id, "the list has it and the video does not"),
            _ => {}
        }
    }
    let between_fields = NotCoveredId::FlashesBetweenFields;
    match (fields, seen.contains(&between_fields)) {
        (FieldsMeasured::ToTheEnd, true) => {
            return refused(between_fields, "the fields were measured to the end");
        }
        (FieldsMeasured::InPart, false) => {
            return refused(between_fields, "the fields were not measured to the end");
        }
        (FieldsMeasured::No, false) if video.scan != Scan::Progressive => {
            return refused(between_fields, "the fields were not measured");
        }
        _ => {}
    }
    // `Report::of_time_range` adds this one, with the range.
    if seen.contains(&NotCoveredId::OutsideTheTimeRange) {
        return refused(
            NotCoveredId::OutsideTheTimeRange,
            "the report has no time range yet",
        );
    }
    Ok(())
}

/// The entry for the file outside `range`, or `None` when the range is the whole file.
pub(crate) fn outside(range: &TimeRange) -> Option<NotCovered> {
    let whole_file = range.ends_at_the_file_end && range.from.is_the_start();
    (!whole_file).then(|| {
        NotCovered::new(
            NotCoveredId::OutsideTheTimeRange,
            outside_the_time_range(range),
        )
    })
}
