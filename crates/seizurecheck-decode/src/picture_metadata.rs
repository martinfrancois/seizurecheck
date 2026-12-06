//! Per-picture decoder facts, retained before the stream format flattens field order.

use seizurecheck_core::frame::{FieldOrder, Frame, Timestamp};
use seizurecheck_core::presentation::{PictureInterval, PictureMetadata};

use crate::Rational;
use crate::ffi::FrameFacts;

/// A raw frame with its individual decoder flags and original timing values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedPicture {
    /// Ordinal in the raw iterator's output, including repeated animated-image passes.
    pub index: u64,
    /// The same frame raw `VideoFile` iteration returns, with its fixed stream format.
    pub frame: Frame,
    /// The decoder's flags for this picture, before flattening to that stream format.
    pub flags: PictureFlags,
    /// Original decoder timing and the changes the clock made.
    pub timing: PictureTiming,
    /// Independently established duration in the frame's resolved time base, or unknown.
    /// A positive decoder duration alone does not establish this interval.
    pub source_interval: Option<PictureInterval>,
    /// Independently corroborated facts for the explicit presentation adapter, when known.
    pub presentation_metadata: Option<PictureMetadata>,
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
) -> Option<PictureMetadata> {
    if proof
        .source_field_order
        .is_some_and(|order| order != flags.field_order())
        || (proof.source_field_order.is_none() && !flags.interlaced)
    {
        return None;
    }
    let base = base?;
    let same_time = i128::from(proof.timestamp)
        * i128::from(base.numerator)
        * i128::from(resolved.time_base.denominator())
        == i128::from(resolved.pts)
            * i128::from(resolved.time_base.numerator())
            * i128::from(base.denominator);
    let numerator = u64::from(proof.period.numerator) * u64::from(resolved.time_base.denominator());
    let denominator =
        u64::from(proof.period.denominator) * u64::from(resolved.time_base.numerator());
    if !unchanged_clock || !same_time || denominator == 0 || numerator % denominator != 0 {
        return None;
    }
    let ticks = i64::try_from(numerator / denominator)
        .ok()
        .filter(|&ticks| ticks > 0)?;
    Some(PictureMetadata {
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
