//! Explicit reconstruction of fields before analysis.
//!
//! This module measures a declared presentation. It does not identify the display used by
//! an unknown player. Raw frames remain valid inputs to the analyzer without this adapter.

#![deny(clippy::float_arithmetic)]

use std::sync::Arc;

use crate::colour::Transfer;
use crate::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameError, FrameFormat, Pixels, TimeBase,
    Timestamp,
};

/// Where an independently established picture interval came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntervalOrigin {
    /// The caller explicitly supplied the source contract.
    CallerDeclared,
    /// The AVI video stream header's scale and rate.
    AviStreamHeader,
    /// The MPEG-2 sequence header and sequence extension.
    Mpeg2Sequence,
    /// Two clock ticks from the active H.264 sequence's video usability information.
    H264Vui,
    /// The edit rate of an MXF track, each picture one edit unit.
    MxfEditRate,
    /// The sample table of an MP4 or MOV track, which gives every sample the same duration.
    Mp4SampleTable,
}

/// A positive source-picture duration, in ticks of its timestamp's time base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureInterval {
    /// The number of ticks. Zero and negative intervals are refused by preparation.
    pub ticks: i64,
    /// The source of this duration, including the last picture's duration.
    pub origin: IntervalOrigin,
}

/// Source evidence assigning vertically subsampled chroma to fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromaFieldLayout {
    /// No field assignment has been established for vertically subsampled planes.
    Unknown,
    /// Interlaced 4:2:0 as H.262 (6.1.1.8) and H.264 (6.2) lay out a frame of two fields: even
    /// chroma rows belong to the top field, odd rows to the bottom.
    AlternateFieldRows420,
}

/// Facts needed to admit a source picture to explicit presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureMetadata {
    /// Actual flags of this picture, independent of stream-level field order.
    pub field_order: FieldOrder,
    /// Additional field periods requested by the source.
    pub repeated_fields: i32,
    /// Independently established source duration, or unknown.
    pub interval: Option<PictureInterval>,
    /// True only when the timestamp was not guessed, repaired or rounded.
    pub exact_timestamp: bool,
    /// True only when row 0 is an uncropped top-field row, with no rotation or row reordering.
    pub known_row_parity: bool,
    /// The proven assignment of vertically subsampled chroma, when reconstruction needs it.
    pub chroma_field_layout: ChromaFieldLayout,
}

/// A raw picture and the source facts needed to prepare it once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePicture {
    /// The unchanged decoded or caller-supplied picture.
    pub frame: Frame,
    /// Per-picture facts; unknown facts do not admit field reconstruction.
    pub metadata: PictureMetadata,
}

/// Which part of a source picture a presentation sample reconstructs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceField {
    /// A progressive picture, emitted once.
    WholePicture,
    /// Rows 0, 2, 4 and so on.
    Top,
    /// Rows 1, 3, 5 and so on.
    Bottom,
}

/// Identity of a sample in the source and in the prepared sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleOrigin {
    /// Zero-based index in the prepared sequence.
    pub sample: u64,
    /// Zero-based index in the source picture sequence.
    pub picture: u64,
    /// The selected field, or whole progressive picture.
    pub field: SourceField,
}

/// A prepared frame with source identity and duration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentationSample {
    frame: Frame,
    origin: SampleOrigin,
    interval: PictureInterval,
}

impl PresentationSample {
    /// The full-height progressive input to analysis.
    #[must_use]
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// Consumes this sample and returns the full-height progressive frame.
    #[must_use]
    pub fn into_frame(self) -> Frame {
        self.frame
    }

    /// The source picture and field.
    #[must_use]
    pub fn origin(&self) -> SampleOrigin {
        self.origin
    }

    /// Duration in ticks of the prepared frame's time base.
    #[must_use]
    pub fn interval(&self) -> PictureInterval {
        self.interval
    }
}

/// One streaming, fixed-order spatial-bob-repeat presentation.
#[derive(Default)]
pub struct SpatialBobRepeat {
    order: Option<(FieldOrder, BitDepth)>,
    interval: Option<PictureInterval>,
    next_time: Option<Timestamp>,
    pictures: u64,
    samples: u64,
}

impl SpatialBobRepeat {
    /// Prepares one source picture, preserving a fixed order and exact consecutive cadence. The size and
    /// the colours can change from one picture to the next, as each sample is made from one picture.
    ///
    /// # Errors
    /// Returns [`PresentationError`] for unsupported metadata, pixels, changed state or
    /// unrepresentable timing. No state is advanced when preparation fails.
    pub fn prepare(
        &mut self,
        picture: &SourcePicture,
    ) -> Result<Vec<PresentationSample>, PresentationError> {
        let metadata = picture.metadata;
        let interval = metadata
            .interval
            .ok_or(PresentationError::UnknownDuration)?;
        if interval.ticks <= 0 || !metadata.exact_timestamp {
            return Err(PresentationError::InexactTiming);
        }
        if metadata.repeated_fields != 0 {
            return Err(PresentationError::RepeatedFields);
        }
        if !metadata.known_row_parity {
            return Err(PresentationError::UnknownRowParity);
        }
        let mut format = *picture.frame.format();
        if matches!(format.colour.transfer, Transfer::Pq | Transfer::Hlg) {
            return Err(PresentationError::UnsupportedColour);
        }
        format.field_order = metadata.field_order;
        let order = (format.field_order, format.bit_depth);
        if self.order.is_some_and(|old| old != order)
            || self.interval.is_some_and(|old| old != interval)
        {
            return Err(PresentationError::ChangedSource);
        }
        let time = picture.frame.timestamp();
        if self.next_time.is_some_and(|expected| expected != time) {
            return Err(PresentationError::InexactTiming);
        }
        let next_time = Timestamp {
            pts: time
                .pts
                .checked_add(interval.ticks)
                .ok_or(PresentationError::Overflow)?,
            time_base: time.time_base,
        };
        let fields: &[SourceField] = match metadata.field_order {
            FieldOrder::Progressive => &[SourceField::WholePicture],
            FieldOrder::TopFieldFirst => &[SourceField::Top, SourceField::Bottom],
            FieldOrder::BottomFieldFirst => &[SourceField::Bottom, SourceField::Top],
        };
        let (first_time, sample_interval) = if metadata.field_order == FieldOrder::Progressive {
            (time, interval)
        } else {
            field_clock(time, interval)?
        };
        let mut prepared = Vec::with_capacity(fields.len());
        for (offset, &field) in fields.iter().enumerate() {
            let timestamp = Timestamp {
                pts: if offset == 0 {
                    first_time.pts
                } else {
                    first_time
                        .pts
                        .checked_add(sample_interval.ticks)
                        .ok_or(PresentationError::Overflow)?
                },
                time_base: first_time.time_base,
            };
            let frame = if field == SourceField::WholePicture {
                whole_picture(&picture.frame, format, time)?
            } else {
                bob(
                    &picture.frame,
                    field,
                    timestamp,
                    metadata.chroma_field_layout,
                )?
            };
            prepared.push(PresentationSample {
                frame,
                origin: SampleOrigin {
                    sample: self
                        .samples
                        .checked_add(offset as u64)
                        .ok_or(PresentationError::Overflow)?,
                    picture: self.pictures,
                    field,
                },
                interval: sample_interval,
            });
        }
        let pictures = self
            .pictures
            .checked_add(1)
            .ok_or(PresentationError::Overflow)?;
        let samples = self
            .samples
            .checked_add(fields.len() as u64)
            .ok_or(PresentationError::Overflow)?;
        self.order = Some(order);
        self.interval = Some(interval);
        self.next_time = Some(next_time);
        self.pictures = pictures;
        self.samples = samples;
        Ok(prepared)
    }
}

/// The picture as one sample, with its lines for the pattern check.
fn whole_picture(
    picture: &Frame,
    format: FrameFormat,
    time: Timestamp,
) -> Result<Frame, PresentationError> {
    let whole =
        Frame::new(format, time, picture.pixels().clone()).map_err(PresentationError::Frame)?;
    match picture.stripe_lines() {
        Some(lines) => whole
            .with_stripe_lines(Arc::clone(lines))
            .map_err(PresentationError::Frame),
        None => Ok(whole),
    }
}

fn field_clock(
    time: Timestamp,
    interval: PictureInterval,
) -> Result<(Timestamp, PictureInterval), PresentationError> {
    if interval.ticks % 2 == 0 {
        return Ok((
            time,
            PictureInterval {
                ticks: interval.ticks / 2,
                ..interval
            },
        ));
    }
    let mut numerator = time.time_base.numerator();
    let mut denominator = time.time_base.denominator();
    let (mut a, mut b) = (numerator, denominator);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    numerator /= a;
    denominator /= a;
    // Reduce first: an even numerator admits a half tick without a larger denominator.
    if numerator.is_multiple_of(2) {
        numerator /= 2;
    } else {
        denominator = denominator
            .checked_mul(2)
            .ok_or(PresentationError::Overflow)?;
    }
    let time_base = TimeBase::new(numerator, denominator).map_err(PresentationError::Frame)?;
    let pts = time.pts.checked_mul(2).ok_or(PresentationError::Overflow)?;
    Ok((Timestamp { pts, time_base }, interval))
}

fn bob(
    frame: &Frame,
    field: SourceField,
    timestamp: Timestamp,
    chroma_layout: ChromaFieldLayout,
) -> Result<Frame, PresentationError> {
    let mut format = *frame.format();
    // Lines chosen for the whole picture do not fit one of its fields.
    let stretched = frame.stripe_lines().is_some();
    if stretched || format.height < 2 || !format.height.is_multiple_of(2) {
        return Err(PresentationError::UnsupportedPixels);
    }
    let parity = usize::from(field == SourceField::Bottom);
    let pixels = match frame.pixels() {
        Pixels::PackedRgb(source) => Pixels::PackedRgb(repeat_rows(
            source,
            frame.width() * 3,
            frame.height(),
            parity,
        )),
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y,
            cb,
            cr,
        } => Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: repeat_rows(y, frame.width(), frame.height(), parity),
            cb: repeat_rows(cb, frame.width(), frame.height(), parity),
            cr: repeat_rows(cr, frame.width(), frame.height(), parity),
        },
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs422,
            y,
            cb,
            cr,
        } => Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs422,
            y: repeat_rows(y, frame.width(), frame.height(), parity),
            cb: repeat_rows(cb, frame.width().div_ceil(2), frame.height(), parity),
            cr: repeat_rows(cr, frame.width().div_ceil(2), frame.height(), parity),
        },
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y,
            cb,
            cr,
        } if chroma_layout == ChromaFieldLayout::AlternateFieldRows420
            && frame.width().is_multiple_of(2)
            && frame.height().is_multiple_of(4) =>
        {
            Pixels::PlanarYCbCr {
                subsampling: ChromaSubsampling::Cs444,
                y: repeat_rows(y, frame.width(), frame.height(), parity),
                cb: repeat_field_chroma(cb, frame.width(), frame.height(), parity),
                cr: repeat_field_chroma(cr, frame.width(), frame.height(), parity),
            }
        }
        Pixels::PlanarYCbCr8 {
            subsampling: ChromaSubsampling::Cs444,
            y,
            cb,
            cr,
        } => Pixels::PlanarYCbCr8 {
            subsampling: ChromaSubsampling::Cs444,
            y: repeat_rows(y, frame.width(), frame.height(), parity),
            cb: repeat_rows(cb, frame.width(), frame.height(), parity),
            cr: repeat_rows(cr, frame.width(), frame.height(), parity),
        },
        Pixels::PlanarYCbCr8 {
            subsampling: ChromaSubsampling::Cs422,
            y,
            cb,
            cr,
        } => Pixels::PlanarYCbCr8 {
            subsampling: ChromaSubsampling::Cs422,
            y: repeat_rows(y, frame.width(), frame.height(), parity),
            cb: repeat_rows(cb, frame.width().div_ceil(2), frame.height(), parity),
            cr: repeat_rows(cr, frame.width().div_ceil(2), frame.height(), parity),
        },
        Pixels::PlanarYCbCr8 {
            subsampling: ChromaSubsampling::Cs420,
            y,
            cb,
            cr,
        } if chroma_layout == ChromaFieldLayout::AlternateFieldRows420
            && frame.width().is_multiple_of(2)
            && frame.height().is_multiple_of(4) =>
        {
            Pixels::PlanarYCbCr8 {
                subsampling: ChromaSubsampling::Cs444,
                y: repeat_rows(y, frame.width(), frame.height(), parity),
                cb: repeat_field_chroma(cb, frame.width(), frame.height(), parity),
                cr: repeat_field_chroma(cr, frame.width(), frame.height(), parity),
            }
        }
        Pixels::PlanarYCbCr { .. } | Pixels::PlanarYCbCr8 { .. } => {
            return Err(PresentationError::UnsupportedPixels);
        }
    };
    format.field_order = FieldOrder::Progressive;
    Frame::new(format, timestamp, pixels).map_err(PresentationError::Frame)
}

fn repeat_rows<T: Copy>(source: &[T], row_length: usize, height: usize, parity: usize) -> Vec<T> {
    let mut samples = Vec::with_capacity(source.len());
    for row in 0..height {
        let selected = field_row(row, parity);
        samples.extend_from_slice(&source[selected * row_length..(selected + 1) * row_length]);
    }
    samples
}

fn field_row(row: usize, parity: usize) -> usize {
    if row < parity {
        parity
    } else {
        row - (row - parity) % 2
    }
}

fn repeat_field_chroma<T: Copy>(
    source: &[T],
    width: usize,
    height: usize,
    parity: usize,
) -> Vec<T> {
    let mut samples = Vec::with_capacity(width * height);
    let chroma_width = width / 2;
    for row in 0..height {
        // H.262 6.1.1.3/6.1.1.8 and H.264 6.2 assign alternate chroma rows to fields. Progressive
        // y/2 would mix the fields; see docs/adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md.
        let chroma_row = 2 * (field_row(row, parity) / 4) + parity;
        for column in 0..width {
            samples.push(source[chroma_row * chroma_width + column / 2]);
        }
    }
    samples
}

/// Why a source picture cannot be measured under this presentation assumption. The message leaves
/// out the cause when [`source`](std::error::Error::source) gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentationError {
    /// No independent source duration was supplied.
    UnknownDuration,
    /// Timing was guessed, repaired, discontinuous or nonpositive.
    InexactTiming,
    /// The source requests extra fields.
    RepeatedFields,
    /// The field parity of the first stored row is unknown.
    UnknownRowParity,
    /// The bit depth, the field order or the duration changed within the source.
    ChangedSource,
    /// The field layout is not supported by this reconstruction.
    UnsupportedPixels,
    /// The declared presentation currently admits SDR only.
    UnsupportedColour,
    /// Exact timing or identity does not fit its integer representation.
    Overflow,
    /// The reconstructed frame did not satisfy the frame contract.
    Frame(FrameError),
}

impl std::fmt::Display for PresentationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("cannot prepare presentation \"spatial-bob-repeat\"")?;
        let reason = match self {
            Self::UnknownDuration => {
                "each picture needs an independently established duration, including the last picture"
            }
            Self::InexactTiming => {
                "picture times must be exact, consecutive and separated by a positive declared duration"
            }
            Self::RepeatedFields => {
                "repeated fields are not supported; each interlaced picture must represent exactly two fields"
            }
            Self::UnknownRowParity => {
                "row 0 must be a known uncropped top-field row without rotation or row reordering"
            }
            Self::ChangedSource => {
                "the bit depth, the field order and the duration of the pictures must stay the same"
            }
            Self::UnsupportedPixels => {
                "field reconstruction needs a picture that is not stretched, in even-height RGB, 4:4:4 or 4:2:2, or 4:2:0 with proven field chroma rows, even width and height divisible by four"
            }
            Self::UnsupportedColour => {
                "this presentation supports SDR; PQ and HLG require a separate reconstruction policy"
            }
            Self::Overflow => {
                "exact sample timing or source identity exceeds the supported integer range"
            }
            Self::Frame(_) => return Ok(()),
        };
        write!(formatter, ": {reason}")
    }
}

impl std::error::Error for PresentationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Frame(error) => Some(error),
            _ => None,
        }
    }
}
