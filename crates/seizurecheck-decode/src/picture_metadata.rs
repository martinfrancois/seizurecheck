//! Per-picture decoder facts, retained before the stream format flattens field order.

use std::borrow::Cow;
use std::fmt;

use seizurecheck_core::frame::{FieldOrder, Frame, Timestamp};
use seizurecheck_core::presentation::{PictureInterval, PictureMetadata};

use crate::Rational;
use crate::ffi::FrameFacts;
use crate::video_file::StoredSize;

/// A raw frame with its individual decoder flags and original timing values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedPicture {
    /// Ordinal in the raw iterator's output, including repeated animated-image passes.
    pub index: u64,
    /// The same frame raw `VideoFile` iteration returns, with its fixed stream format.
    pub frame: Frame,
    /// The size the picture is stored in.
    pub(crate) stored: StoredSize,
    /// The decoder's flags for this picture, before flattening to that stream format. For a codec whose decoder
    /// flags no fields, what seizurecheck reads from the picture itself.
    pub flags: PictureFlags,
    /// Original decoder timing and the changes the clock made.
    pub timing: PictureTiming,
    /// Independently established duration in the frame's resolved time base, or unknown.
    /// A positive decoder duration alone does not establish this interval.
    pub source_interval: Option<PictureInterval>,
    /// Independently corroborated facts for the explicit presentation adapter, or the condition
    /// of the field model the file does not show for this picture.
    pub presentation_metadata: Result<PictureMetadata, Unproved>,
}

/// A condition of the field model that a file must show for each picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldCondition {
    /// seizurecheck reads the timing and the field order of this container and codec.
    ReadFormat,
    /// The file states the time of each picture and how long it lasts, the last one included.
    ExactTiming,
    /// Row 0 of the decoded picture is the first row stored, and nothing crops or turns it.
    UncroppedPicture,
    /// The file states which field of each picture comes first.
    FieldOrder,
}

impl fmt::Display for FieldCondition {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::ReadFormat => "seizurecheck does not read the field timing of this file",
            Self::ExactTiming => "the field model cannot prove the exact time of each picture",
            Self::UncroppedPicture => {
                "the top row of the picture is not known to be the top row stored"
            }
            Self::FieldOrder => "the file does not state the field order",
        })
    }
}

/// Why the field model cannot measure a picture: the condition the file does not show, and what
/// in the file showed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unproved {
    /// The condition that fails.
    pub condition: FieldCondition,
    /// What in the file showed it, in words.
    pub found: Cow<'static, str>,
}

impl Unproved {
    pub(crate) fn new(condition: FieldCondition, found: impl Into<Cow<'static, str>>) -> Self {
        Self {
            condition,
            found: found.into(),
        }
    }
}

impl fmt::Display for Unproved {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} ({})", self.condition, self.found)
    }
}

/// Flags reported by the decoder for an individual picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureFlags {
    /// Whether the decoder marks the picture as interlaced.
    pub interlaced: bool,
    /// Whether the decoder marks its top field as first.
    pub top_field_first: bool,
    /// Extra field periods reported by the decoder. This does not override container timing.
    pub repeated_fields: i32,
}

impl PictureFlags {
    pub(crate) fn of(facts: &FrameFacts) -> Self {
        Self {
            interlaced: facts.interlaced,
            top_field_first: facts.top_field_first,
            repeated_fields: facts.repeated_fields,
        }
    }

    /// Classifies the decoder's field flags.
    ///
    /// An absent interlaced flag alone does not prove that the source explicitly declared
    /// progressive pictures. Presentation admission needs source evidence as well.
    #[must_use]
    pub fn field_order(self) -> FieldOrder {
        match (self.interlaced, self.top_field_first) {
            (false, _) => FieldOrder::Progressive,
            (true, true) => FieldOrder::TopFieldFirst,
            (true, false) => FieldOrder::BottomFieldFirst,
        }
    }
}

/// Decoder-supplied timing values and the clock's treatment of one picture. For the video track
/// of an MP4 or MOV file, the three decoder values are those of the edit list seizurecheck applies,
/// which takes the place of FFmpeg's own reading of the list. Why:
/// `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureTiming {
    /// Decoder PTS, in `decoder_time_base` ticks. It is not labelled as file-stored evidence.
    pub decoder_pts: Option<i64>,
    /// The decoder's best-effort timestamp, in the same ticks.
    pub decoder_best_effort: Option<i64>,
    /// Decoder-reported duration, in the same ticks. Positive does not mean independently stated.
    pub decoder_duration: i64,
    /// The decoder stream's time base, when known.
    pub decoder_time_base: Option<Rational>,
    /// Whether seizurecheck's clock supplied a time from the preceding frame.
    pub clock_estimated: bool,
    /// Whether the clock placed a non-increasing timestamp at another time.
    pub clock_repaired: bool,
    /// How many resolved ticks one decoder tick represents.
    pub ticks_per_decoder_tick: i64,
    /// Whether the resolved time equals the decoder PTS, or its best-effort time when PTS is absent.
    pub matches_decoder_timestamp: bool,
}

pub(crate) fn matches_decoder_time(
    facts: &FrameFacts,
    base: Option<Rational>,
    resolved: Timestamp,
) -> bool {
    let (Some(pts), Some(base)) = (facts.pts.or(facts.best_effort), base) else {
        return false;
    };
    // An i64 and two u32 factors fit in i128, including a negative minimum timestamp.
    i128::from(pts) * i128::from(base.numerator) * i128::from(resolved.time_base.denominator())
        == i128::from(resolved.pts)
            * i128::from(resolved.time_base.numerator())
            * i128::from(base.denominator)
}

pub(crate) fn source_metadata(
    proof: crate::ffi::SourcePresentationProof,
    flags: PictureFlags,
    base: Option<Rational>,
    resolved: Timestamp,
    unchanged_clock: bool,
) -> Result<PictureMetadata, Unproved> {
    let timing = |found: &'static str| Unproved::new(FieldCondition::ExactTiming, found);
    match proof.source_field_order {
        Some(order) if order != flags.field_order() => {
            return Err(Unproved::new(
                FieldCondition::FieldOrder,
                format!(
                    "the stream states {} for a picture the decoder marks {}",
                    order_words(order),
                    order_words(flags.field_order())
                ),
            ));
        }
        None if !flags.interlaced => {
            return Err(Unproved::new(
                FieldCondition::FieldOrder,
                "the decoder marks a picture as progressive, and nothing else in the file states \
                 a field order for it",
            ));
        }
        _ => {}
    }
    let base = base.ok_or_else(|| timing("the stream has no time base"))?;
    let same_time = i128::from(proof.timestamp)
        * i128::from(base.numerator)
        * i128::from(resolved.time_base.denominator())
        == i128::from(resolved.pts)
            * i128::from(resolved.time_base.numerator())
            * i128::from(base.denominator);
    if !unchanged_clock || !same_time {
        return Err(timing(
            "seizurecheck's clock supplied or moved the time of a picture, so its stored time is \
             not the time it is shown at",
        ));
    }
    let numerator = u64::from(proof.period.numerator) * u64::from(resolved.time_base.denominator());
    let denominator =
        u64::from(proof.period.denominator) * u64::from(resolved.time_base.numerator());
    let ticks = (denominator != 0 && numerator % denominator == 0)
        .then(|| i64::try_from(numerator / denominator).ok())
        .flatten()
        .filter(|&ticks| ticks > 0)
        .ok_or_else(|| {
            timing("the stated picture period is not a whole number of ticks of the time base")
        })?;
    Ok(PictureMetadata {
        field_order: flags.field_order(),
        repeated_fields: flags.repeated_fields,
        interval: Some(PictureInterval {
            ticks,
            origin: proof.origin,
        }),
        exact_timestamp: true,
        known_row_parity: proof.known_row_parity,
        chroma_field_layout: proof.chroma_field_layout,
    })
}

/// A field order in words.
fn order_words(order: FieldOrder) -> &'static str {
    match order {
        FieldOrder::Progressive => "progressive",
        FieldOrder::TopFieldFirst => "top field first",
        FieldOrder::BottomFieldFirst => "bottom field first",
    }
}
