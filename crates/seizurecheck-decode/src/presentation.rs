//! A single presentation iterator for analysis and still replay.

use std::collections::VecDeque;
use std::fmt;

use crate::pixel_shape;
use crate::video_file::StoredSize;
use crate::{
    ColourPart, DecodeError, DisplayMatrix, Notes, Orientation, Rational, Unproved, VideoFile,
    VideoInfo,
};
use seizurecheck_core::frame::{FieldOrder, Frame, FrameFormat, Timestamp};
use seizurecheck_core::presentation::{
    IntervalOrigin, PresentationError, PresentationSample, SampleOrigin, SourceField,
    SourcePicture, SpatialBobRepeat,
};

/// Which sequence the caller explicitly chooses to measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presentation {
    /// The unchanged stored-picture iterator.
    #[default]
    StoredPictures,
    /// Full-height same-field row repetition at twice the source-picture cadence.
    SpatialBobRepeat,
}

/// What gives the field order of the source pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldOrderSource {
    /// The decoder's flags on each picture.
    Decoder,
    /// The order that each picture states in its header, as in Canopus video, whose decoders flag none.
    PictureHeader,
    /// The order in which the fields are coded, as for Motion JPEG and uncompressed Avid video, whose decoders flag
    /// none and whose pictures don't say which field is shown first.
    CodedOrder,
}

impl FieldOrderSource {
    /// The source for a codec by the name that FFmpeg gives it.
    fn of(codec: &str) -> Self {
        match codec {
            "hq_hqa" | "hqx" => Self::PictureHeader,
            "mjpeg" | "mjpegb" | "avrn" | "avui" => Self::CodedOrder,
            _ => Self::Decoder,
        }
    }
}

/// A bounded snapshot describing the samples already handed to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresentationState {
    /// Format of the source pictures, at the size a player shows them.
    pub source_format: FrameFormat,
    /// Format of the prepared analysis samples, at the size a player shows them.
    pub analysis_format: FrameFormat,
    /// The fixed field order used by the assumption.
    pub field_order: FieldOrder,
    /// Where that order comes from.
    pub field_order_source: FieldOrderSource,
    /// Independent source-picture interval provenance.
    pub interval_origin: IntervalOrigin,
    /// Number of samples handed to the caller, starting at the beginning of the source.
    pub samples: u64,
    /// Number of source pictures represented by those samples.
    pub source_pictures: u64,
}

impl PresentationState {
    /// Maps an emitted sample to its source without retaining a per-picture table.
    #[must_use]
    pub fn source_at(self, sample: u64) -> Option<SampleOrigin> {
        if sample >= self.samples {
            return None;
        }
        let (picture, field) = match self.field_order {
            FieldOrder::Progressive => (sample, SourceField::WholePicture),
            FieldOrder::TopFieldFirst | FieldOrder::BottomFieldFirst => {
                let top = sample % 2 == u64::from(self.field_order == FieldOrder::BottomFieldFirst);
                (
                    sample / 2,
                    if top {
                        SourceField::Top
                    } else {
                        SourceField::Bottom
                    },
                )
            }
        };
        Some(SampleOrigin {
            sample,
            picture,
            field,
        })
    }
}

/// A decoding failure or an unsupported explicit presentation. An error of the decoder or the core
/// reads as it does on its own, and [`source`](std::error::Error::source) gives its cause.
#[derive(Debug)]
pub enum PresentationDecodeError {
    /// The unchanged decoder error.
    Decode(DecodeError),
    /// The file is readable, and it does not show a condition the model needs: which one, and
    /// what in the file showed it.
    UnprovedSource(Unproved),
    /// Explicit presentation was selected after source pictures had already been read.
    AlreadyReadSource {
        /// Ordinal of the next source picture, counted from the file's beginning.
        picture: u64,
    },
    /// A picture that the decoder marks as progressive comes after one that it marks as interlaced.
    TurnsProgressive,
    /// The core adapter refused the requested reconstruction.
    Prepare(PresentationError),
}

impl fmt::Display for PresentationDecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Decode(error) => error.fmt(formatter),
            Self::UnprovedSource(why) => write!(
                formatter,
                "cannot prepare presentation \"spatial-bob-repeat\": {why}"
            ),
            Self::AlreadyReadSource { picture } => write!(
                formatter,
                "cannot prepare presentation \"spatial-bob-repeat\": the source has already yielded {picture} pictures; open it again before selecting field presentation"
            ),
            Self::TurnsProgressive => formatter.write_str(
                "a progressive picture comes after the interlaced ones, and the field model measures \
                 interlaced pictures alone",
            ),
            Self::Prepare(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for PresentationDecodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Decode(error) => error.source(),
            Self::Prepare(error) => error.source(),
            Self::UnprovedSource(_) | Self::AlreadyReadSource { .. } | Self::TurnsProgressive => {
                None
            }
        }
    }
}

/// Decoding followed by the explicitly selected presentation model, with the fields of a picture of
/// another size then enlarged each on its own, and every frame stretched to square pixels as the file's
/// pixel shape asks and turned and mirrored as its display matrix asks.
///
/// This iterator is also used for still replay. It retains at most one prepared source picture.
pub struct PresentedVideo {
    video: VideoFile,
    /// How a player turns or mirrors the picture, when the file asks for a multiple of 90
    /// degrees. A turn by another angle leaves the frames as stored.
    orientation: Option<Orientation>,
    /// The width of a pixel over its height, which a player makes square, when the file states
    /// it. A shape further from square than [`pixel_shape::MOST_STRETCH`] leaves the frames as
    /// stored.
    shape: Option<Rational>,
    presentation: Presentation,
    adapter: SpatialBobRepeat,
    pending: VecDeque<PresentationSample>,
    /// The size the picture of the pending samples is stored in.
    stored: Option<StoredSize>,
    /// Whether the decoder marks that picture as interlaced.
    interlaced: bool,
    /// The snapshot with the formats of the stored pictures, before [`Self::shown`].
    state: Option<PresentationState>,
    end: Option<Timestamp>,
    failed: bool,
}

impl PresentedVideo {
    /// Opens a file with source timestamp handling required by the selected presentation.
    /// Raw stored-picture decoding keeps the ordinary open path.
    ///
    /// # Errors
    /// Returns the decoder's opening error when the file cannot be read.
    pub fn open_with(
        path: impl AsRef<std::path::Path>,
        options: &crate::Options,
        presentation: Presentation,
    ) -> Result<Self, DecodeError> {
        let video = VideoFile::open_with_source_clock(
            path,
            options,
            presentation == Presentation::SpatialBobRepeat,
        )?;
        Ok(Self::new(video, presentation))
    }

    /// Selects a presentation without changing raw `VideoFile` iteration.
    /// Explicit field presentation requires a source whose pictures have not yet been read;
    /// otherwise its first iteration returns [`PresentationDecodeError::AlreadyReadSource`].
    /// Stored-picture mode continues from the source's current position.
    /// The field model proves the timing of an MXF, MP4, MOV or MPEG transport stream file only
    /// when the source was opened for it, as [`Self::open_with`] does; such a file opened
    /// otherwise is refused with [`PresentationDecodeError::UnprovedSource`].
    #[must_use]
    pub fn new(video: VideoFile, presentation: Presentation) -> Self {
        let orientation = match video.info().display_matrix {
            Some(DisplayMatrix::Orientation(orientation)) => Some(orientation),
            Some(DisplayMatrix::Angle(_) | DisplayMatrix::Distortion) | None => None,
        };
        let shape = video.info().sample_aspect_ratio;
        Self {
            video,
            orientation,
            shape,
            presentation,
            adapter: SpatialBobRepeat::default(),
            pending: VecDeque::new(),
            stored: None,
            interlaced: false,
            state: None,
            end: None,
            failed: false,
        }
    }

    /// The unchanged source description. Its format is the one of the stored frames, before
    /// the turn.
    #[must_use]
    pub fn info(&self) -> &VideoInfo {
        self.video.info()
    }

    /// The display order the selected track states in MOV, MP4 or MXF before probing.
    /// Only the field pass reads it. The measured order comes from the decoded pictures.
    #[must_use]
    pub fn container_field_order(&self) -> Option<FieldOrder> {
        self.video.container_field_order
    }

    /// Decoder notes through the last source picture read, at times on the clock of the frames this
    /// iterator gives.
    #[must_use]
    pub fn notes(&self) -> Notes {
        let mut notes = self.video.notes();
        let ends = [
            notes
                .placed_frames
                .as_mut()
                .map(|frames| [&mut frames.first, &mut frames.last]),
            notes
                .enlarged_frames
                .as_mut()
                .map(|frames| [&mut frames.first, &mut frames.last]),
            notes
                .empty_frame_slots
                .as_mut()
                .map(|slots| [&mut slots.first, &mut slots.last]),
            notes
                .dropped_pictures
                .as_mut()
                .map(|pictures| [&mut pictures.first, &mut pictures.last]),
        ];
        let others = [&mut notes.first_pass_end, &mut notes.start_left_out_length];
        let times = ends.into_iter().flatten().flatten();
        for time in times.chain(others.into_iter().flatten()) {
            *time = self.on_the_clock_of_the_frames(*time);
        }
        notes
    }

    /// A time of the video on the clock of the frames this iterator gives. Where a picture lasts an odd
    /// number of ticks, a tick of its fields is half as long.
    fn on_the_clock_of_the_frames(&self, time: Timestamp) -> Timestamp {
        match self.end.map(|end| end.time_base) {
            Some(time_base) if time_base != time.time_base => Timestamp {
                pts: time.pts.saturating_mul(2),
                time_base,
            },
            _ => time,
        }
    }

    /// The parts of the video with one colour description each, as [`VideoFile::colour_parts`], at
    /// times on the clock of the frames this iterator gives.
    #[must_use]
    pub fn colour_parts(&self) -> Vec<ColourPart> {
        let on_the_clock = |part: &ColourPart| ColourPart {
            first: self.on_the_clock_of_the_frames(part.first),
            ..*part
        };
        self.video.colour_parts().iter().map(on_the_clock).collect()
    }

    /// Snapshot through the last emitted sample, absent for stored-picture measurement. Its
    /// formats have the size of the frames this iterator gives, stretched to square pixels and
    /// turned, so a report compares the source pictures and the fields at one size.
    #[must_use]
    pub fn state(&self) -> Option<PresentationState> {
        self.state.map(|state| PresentationState {
            source_format: self.shown_format(state.source_format),
            analysis_format: self.shown_format(state.analysis_format),
            ..state
        })
    }

    /// End of the last emitted sample, from independently established source duration.
    #[must_use]
    pub fn end(&self) -> Option<Timestamp> {
        match self.presentation {
            Presentation::StoredPictures => self.video.end(),
            Presentation::SpatialBobRepeat => self.end,
        }
    }

    fn advance(&mut self) -> Result<Option<Frame>, PresentationDecodeError> {
        if self.pending.is_empty() {
            let Some(picture) = self.video.next_as_stored(|error, source| {
                // A missing or wrapped PES time can stop both clocks in the field
                // pass. Keep the MPEG evidence before the file closes.
                if matches!(
                    error,
                    DecodeError::Timestamp {
                        problem: crate::TimestampProblem::CannotEstimate
                            | crate::TimestampProblem::NotIncreasing { .. },
                        ..
                    }
                ) && let Some(why) = source.and_then(crate::ffi::Source::transport_refusal)
                {
                    return PresentationDecodeError::UnprovedSource(why);
                }
                PresentationDecodeError::Decode(error)
            }) else {
                return Ok(None);
            };
            let picture = picture?;
            if picture.index != self.state.map_or(0, |state| state.source_pictures) {
                return Err(PresentationDecodeError::AlreadyReadSource {
                    picture: picture.index,
                });
            }
            // What else the picture lacks, such as a proof of its times, says less.
            if self.interlaced && !picture.flags.interlaced {
                return Err(PresentationDecodeError::TurnsProgressive);
            }
            let metadata = picture
                .presentation_metadata
                .map_err(PresentationDecodeError::UnprovedSource)?;
            self.interlaced = picture.flags.interlaced;
            self.stored = Some(picture.stored);
            let prepared = self
                .adapter
                .prepare(&SourcePicture {
                    frame: picture.frame,
                    metadata,
                })
                .map_err(PresentationDecodeError::Prepare)?;
            if self.state.is_none() {
                let first = &prepared[0];
                let source_format = self.video.info().format;
                self.state = Some(PresentationState {
                    source_format,
                    analysis_format: FrameFormat {
                        field_order: first.frame().format().field_order,
                        ..source_format
                    },
                    field_order: metadata.field_order,
                    field_order_source: FieldOrderSource::of(&self.video.info().codec),
                    interval_origin: first.interval().origin,
                    samples: 0,
                    source_pictures: 0,
                });
            }
            self.pending.extend(prepared);
        }
        let sample = self
            .pending
            .pop_front()
            .expect("one picture prepares at least one sample");
        let timestamp = sample.frame().timestamp();
        self.end = Some(Timestamp {
            pts: timestamp.pts.checked_add(sample.interval().ticks).ok_or(
                PresentationDecodeError::Prepare(PresentationError::Overflow),
            )?,
            time_base: timestamp.time_base,
        });
        let state = self
            .state
            .as_mut()
            .expect("a prepared picture establishes its state");
        state.samples = sample.origin().sample + 1;
        state.source_pictures = sample.origin().picture + 1;
        let stored = self
            .stored
            .expect("a prepared picture was stored in some size");
        Ok(Some(self.video.as_the_frames(sample.into_frame(), stored)))
    }
}

impl Iterator for PresentedVideo {
    type Item = Result<Frame, PresentationDecodeError>;

    fn next(&mut self) -> Option<Self::Item> {
        let frame = self.next_as_stored()?;
        Some(frame.map(|frame| self.shown(frame)))
    }
}

impl PresentedVideo {
    /// Advances past one picture in a file already checked in full.
    /// Returns false at the end or on decode error. Skipped pictures
    /// do not contribute pixel statistics to the replay decoder's notes.
    pub fn skip_replay_picture(&mut self) -> bool {
        if self.presentation == Presentation::StoredPictures {
            self.video.skip_for_replay()
        } else {
            self.next().is_some_and(|p| p.is_ok())
        }
    }

    /// Seeks to `target` for verified pattern replay of stored pictures, returning the frame
    /// at `target` (oriented if the stream carries a display matrix), or `None` when seeking
    /// is unavailable, overshoots, or fails to decode `target` (in which case the caller
    /// reopens the file sequentially from frame 0).
    pub fn seek_replay_to(&mut self, target: Timestamp) -> Option<Frame> {
        if self.presentation != Presentation::StoredPictures {
            return None;
        }
        self.video
            .seek_replay_to(target)
            .map(|frame| self.shown(frame))
    }

    /// Seeks like [`Self::seek_replay_to`] and returns the frame on screen at `target`, for a
    /// stretch of stored pictures that starts at a time no frame has to have. The next frames
    /// follow it. Returns `None` where seeking is unavailable or fails, or where `target` lies
    /// further than 1,000 frames behind the keyframe before it.
    pub fn seek_replay_from(&mut self, target: Timestamp) -> Option<Frame> {
        if self.presentation != Presentation::StoredPictures {
            return None;
        }
        self.video
            .seek_replay_from(target)
            .map(|frame| self.shown(frame))
    }

    /// The format of a frame of `format` once [`Self::shown`] has stretched and turned it.
    fn shown_format(&self, format: FrameFormat) -> FrameFormat {
        let square = pixel_shape::square_size(self.shape, format.width, format.height);
        self.orientation
            .unwrap_or(Orientation::AS_STORED)
            .shown_format(format, square)
    }

    /// `frame` as a player shows it: stretched to square pixels and then turned and mirrored.
    /// Without either, the windows and the pattern band of a phone video stored on its side or
    /// of a picture of wide pixels would be those of another shape. Why:
    /// docs/adr/0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md and
    /// docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md.
    fn shown(&self, frame: Frame) -> Frame {
        let format = *frame.format();
        let square = pixel_shape::square_size(self.shape, format.width, format.height);
        match self.orientation {
            Some(orientation) => orientation.show_square(&frame, square),
            None if square != (format.width, format.height) => {
                Orientation::AS_STORED.show_square(&frame, square)
            }
            None => frame,
        }
    }

    /// The next frame of the selected presentation, before the turn.
    fn next_as_stored(&mut self) -> Option<Result<Frame, PresentationDecodeError>> {
        if self.failed {
            return None;
        }
        let next = match self.presentation {
            Presentation::StoredPictures => {
                return self
                    .video
                    .next()
                    .map(|frame| frame.map_err(PresentationDecodeError::Decode));
            }
            Presentation::SpatialBobRepeat => self.advance(),
        };
        match next {
            Ok(frame) => frame.map(Ok),
            Err(error) => {
                self.failed = true;
                Some(Err(error))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use seizurecheck_core::frame::BitDepth;

    #[test]
    fn every_codec_of_the_field_model_has_the_source_of_its_field_order() {
        use crate::ffi::{AVI_FIELD_CODECS, FIELD_CODECS};
        use FieldOrderSource::{CodedOrder, Decoder, PictureHeader};

        let sources = [
            ("mpeg2video", Decoder),
            ("h264", Decoder),
            ("prores", Decoder),
            ("dnxhd", Decoder),
            ("ffv1", Decoder),
            ("hq_hqa", PictureHeader),
            ("hqx", PictureHeader),
            ("mjpeg", CodedOrder),
            ("mjpegb", CodedOrder),
            ("avrn", CodedOrder),
            ("avui", CodedOrder),
        ];
        for codec in AVI_FIELD_CODECS.into_iter().chain(FIELD_CODECS) {
            let name = codec.name();
            let source = sources.iter().find(|(codec, _)| *codec == name);
            let (_, source) = source.unwrap_or_else(|| panic!("{name} has no source here"));
            assert_eq!(FieldOrderSource::of(name), *source, "{name}");
        }
    }

    #[test]
    fn a_sample_names_its_picture_and_field_without_a_table() {
        for (field_order, even, odd) in [
            (
                FieldOrder::TopFieldFirst,
                SourceField::Top,
                SourceField::Bottom,
            ),
            (
                FieldOrder::BottomFieldFirst,
                SourceField::Bottom,
                SourceField::Top,
            ),
        ] {
            let format = FrameFormat {
                width: 720,
                height: 576,
                bit_depth: BitDepth::new(8).expect("8 bits"),
                colour: ColourDescription {
                    matrix: Matrix::Bt601,
                    range: Range::Narrow,
                    primaries: Primaries::Bt601Line625,
                    transfer: Transfer::SdrVideo,
                },
                field_order,
            };
            let state = PresentationState {
                source_format: format,
                analysis_format: format,
                field_order,
                interval_origin: IntervalOrigin::CallerDeclared,
                field_order_source: FieldOrderSource::Decoder,
                samples: 200,
                source_pictures: 100,
            };
            let source = |sample| {
                state
                    .source_at(sample)
                    .map(|origin| (origin.sample, origin.picture, origin.field))
            };
            assert_eq!(source(0), Some((0, 0, even)));
            assert_eq!(source(198), Some((198, 99, even)));
            assert_eq!(source(199), Some((199, 99, odd)));
            assert_eq!(source(200), None);
        }
    }
}
