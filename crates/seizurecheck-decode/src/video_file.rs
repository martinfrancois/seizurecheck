//! An open video file as an iterator of frames.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use seizurecheck_core::colour::Transfer;
use seizurecheck_core::frame::{FieldOrder, Frame, FrameError, FrameFormat, PlanePool, Timestamp};

use crate::apng::{self, Delays, Timing};
use crate::colour::{self, Medium, Tags};
use crate::composition_playlist::package_of;
use crate::error::{DecodeError, Position, TimestampProblem};
use crate::ffi::{
    Fault, FaultCause, FrameFacts, Layout, OpenFault, Picture, PixelShape, Source, StreamFacts,
};
use crate::frame_slots::FrameSlots;
use crate::info::{
    DroppedPictures, Notes, PlacedFrames, PlayCount, Rational, StartTimecode, TimecodeSource,
    UnstatedLength, VideoInfo,
};
use crate::picture::{Backdrop, BackdropLevels, Plan, Reading};
use crate::picture_metadata::{
    DecodedPicture, FieldCondition, PictureFlags, PictureTiming, Unproved, matches_decoder_time,
};
use crate::plays;
use crate::sequence_starts::Dropped;
use crate::shown_delays::{self, ShownDelays};
use crate::timing::{Clock, StoredTime};

/// How long the frames of a looping animated image are repeated after its first pass, unless
/// [`Options::loop_tail`] says otherwise.
///
/// A viewer sees the last frame followed by the first, so the flashes across that seam count.
/// The longest span a rule set looks at is the five seconds of extended flashing, see
/// `docs/adr/0035-extended-flashing-is-a-warning.md`. Why this length:
/// `docs/adr/0078-animated-images-are-analysed-as-loops.md`.
pub const DEFAULT_LOOP_TAIL: Duration = Duration::from_secs(5);

/// The most passes after the first that the loop of an animated image may take. With the delays
/// browsers show, a pass lasts more than 10 ms, so the default tail takes at most 500. Why:
/// `docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.
pub(crate) const MOST_PASSES: u32 = 1_000;

/// The containers FFmpeg reads animated images from, by its names for them.
pub(crate) const GIF: &str = "gif";
pub(crate) const APNG: &str = "apng";
const ANIMATED_WEBP: &str = "webp_anim";
const ANIMATED_IMAGE_CONTAINERS: [&str; 3] = [GIF, APNG, ANIMATED_WEBP];

/// The brand of an AVIF image sequence, which is stored like an MP4 file.
pub(crate) const AVIF_SEQUENCE_BRAND: &str = "avis";

/// How a file is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The index of the video stream to decode. `None` takes the stream FFmpeg picks, which is
    /// the one the ffmpeg and ffplay programs show.
    pub stream: Option<usize>,
    /// What stands behind the transparent parts of a picture.
    pub backdrop: Backdrop,
    /// How long the frames of a looping animated image are repeated after its first pass.
    /// Zero reads the frames once.
    pub loop_tail: Duration,
    /// Decoder thread count. `1` (the default) disables frame threading for deterministic error
    /// reporting; callers that retry with `1` on any error may pass a larger count for faster
    /// decoding of undamaged H.264, HEVC, VP9 and AV1 files.
    pub decode_threads: usize,
    /// The transfer function the frames are given in place of the one the file states, or
    /// `None` for the stated one. It measures the same pictures on another display, such as a
    /// television for a file that states a display gamma of 2.2. [`VideoInfo::tagged`] keeps
    /// what the file states.
    pub transfer: Option<Transfer>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            stream: None,
            backdrop: Backdrop::default(),
            loop_tail: DEFAULT_LOOP_TAIL,
            decode_threads: 1,
            transfer: None,
        }
    }
}

/// What must stay the same from the first frame to the last.
struct Fixed {
    layout: Arc<Layout>,
    plan: Plan,
    tags: Tags,
    reading: Reading,
}

/// The loop of an animated image, in ticks of the time base of the yielded frames.
#[derive(Clone, Copy)]
struct Loop {
    /// From the start of one pass to the start of the next.
    length: i64,
    /// Frames at or after this time are not yielded.
    stop: i64,
}

/// The timecode of the first frame: the one the container states, else the one the decoder read
/// from the first frame.
///
/// The container's belongs to the first picture of the file. Where pictures before the first frame
/// were left out, or may have been, it is counted on by them, and there is none when `notes` does not
/// say how long they last. Why: `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
fn start_timecode(
    stated: Option<String>,
    first: &Picture,
    notes: &Notes,
    rate: Option<Rational>,
) -> Option<StartTimecode> {
    let Some(text) = stated else {
        return first.timecode().map(|text| StartTimecode {
            text,
            source: TimecodeSource::Stream,
        });
    };
    let text = if notes.start_left_out() || notes.start_possibly_left_out() {
        let rate = rate?;
        let frames = whole_frames(notes.start_left_out_length?, rate)?;
        crate::ffi::timecode_after(&text, rate, frames)?
    } else {
        text
    };
    Some(StartTimecode {
        text,
        source: TimecodeSource::Container,
    })
}

/// How many frames at `rate` last `length`. `None` when it is no whole number of them, give or take
/// the tick by which rounding can move the difference of two times.
fn whole_frames(length: Timestamp, rate: Rational) -> Option<u32> {
    // One tick, one frame and the length, in the same unit.
    let tick = u128::from(length.time_base.numerator()) * u128::from(rate.numerator);
    let frame = u128::from(length.time_base.denominator()) * u128::from(rate.denominator);
    let length = u128::try_from(length.pts).ok()?.checked_mul(tick)?;
    let frames = (length + frame / 2) / frame;
    let off = length.abs_diff(frames.checked_mul(frame)?);
    // With frames of fewer ticks, a tick could turn one number of frames into another.
    let rounded = off <= tick && 4 * tick <= frame;
    (off == 0 || rounded).then_some(frames)?.try_into().ok()
}

/// A video file or an animated image, open for decoding.
///
/// The value is an iterator of the file's frames in presentation order. After the first error it
/// yields nothing more: frames after a damaged one would give a verdict about a video nobody has.
///
/// ```no_run
/// use seizurecheck_decode::VideoFile;
///
/// let video = VideoFile::open("video.mp4")?;
/// println!("{} by {} pixels", video.info().format.width, video.info().format.height);
/// for frame in video {
///     let frame = frame?;
///     println!("frame at {} ticks", frame.timestamp().pts);
/// }
/// # Ok::<(), seizurecheck_decode::DecodeError>(())
/// ```
pub struct VideoFile {
    exact_source_timestamps: bool,
    path: PathBuf,
    options: Options,
    info: VideoInfo,
    pub(crate) container_field_order: Option<FieldOrder>,
    fixed: Fixed,
    clock: Clock,
    /// `None` after the last frame or an error.
    source: Option<Source>,
    /// The frame decoded while opening.
    first: Option<DecodedPicture>,
    /// Ordinal of the next raw picture, across animated-image passes too.
    decoded_pictures: u64,
    /// How many frames of the current pass were decoded.
    pass_frames: u64,
    looping: Option<Loop>,
    notes: Notes,
    /// The exact times of an animated PNG whose delays FFmpeg rounds.
    delays: Option<Delays>,
    /// The delays of an animated image as a browser shows them.
    shown: Option<ShownDelays>,
    /// The grid of the stream's frame rate and the slots left empty on it, for a video file
    /// with such a rate.
    slots: Option<FrameSlots>,
    /// The grid of the rate the file states, when it differs from the rate of [`Self::slots`],
    /// so that the report can give that rate when the frames sit on its grid only.
    stated_grid: Option<FrameSlots>,
    /// The time of the frame yielded last.
    last: Option<Timestamp>,
    /// Optional reusable pool for decoded frame planes.
    plane_pool: Option<PlanePool>,
}

fn field_order(facts: &FrameFacts) -> FieldOrder {
    PictureFlags::of(facts).field_order()
}

fn stopped(frame: u64, fault: Fault) -> DecodeError {
    let position = Position {
        frame,
        byte: fault.byte,
    };
    let message = fault.message;
    match fault.cause {
        FaultCause::Damaged => DecodeError::Damaged { position, message },
        FaultCause::NotRead => DecodeError::NotRead {
            position,
            reason: message,
        },
        FaultCause::Interrupted => DecodeError::Interrupted { message },
    }
}

fn open_source(
    path: &Path,
    stream: Option<usize>,
    exact: bool,
    decode_threads: usize,
) -> Result<Source, DecodeError> {
    let opened = if exact {
        Source::open_for_presentation_with_threads(path, stream, decode_threads)
    } else {
        Source::open_with_threads(path, stream, decode_threads)
    };
    opened.map_err(|fault| opening_error(path, fault))
}

pub(crate) fn opening_error(path: &Path, fault: OpenFault) -> DecodeError {
    match fault {
        OpenFault::Unreadable(message) => match package_of(path) {
            Some(package) => DecodeError::CompositionPlaylist { package },
            None => DecodeError::Open {
                path: path.to_path_buf(),
                message,
            },
        },
        OpenFault::Interrupted(message) => DecodeError::Interrupted { message },
        OpenFault::Step { operation, message } => DecodeError::OpenStep {
            path: path.to_path_buf(),
            operation,
            message,
        },
        OpenFault::NoVideo(reason) => DecodeError::NoVideoStream { reason },
        OpenFault::NoDecoder(codec) => DecodeError::UnsupportedCodec { codec },
        OpenFault::Stopped(fault) => stopped(0, fault),
    }
}

/// What an animated image states that FFmpeg does not hand on: the exact delays of an animated
/// PNG, the delays browsers read in a GIF, how often the image plays, and how many of its frames
/// have a delay of 0.
fn stated_by_the_image(
    path: &Path,
    container: &str,
) -> Result<(Timing, Option<PlayCount>, u64), DecodeError> {
    let parts = |stated: plays::Stated| (stated.timing, stated.plays, stated.zero_delays);
    let read = match container {
        APNG => apng::read(path).map(|apng| (apng.timing, apng.plays, apng.zero_delays)),
        GIF => plays::of_gif(path).map(parts),
        ANIMATED_WEBP => plays::of_webp(path).map(parts),
        _ => Ok(parts(plays::Stated::default())),
    };
    read.map_err(|error| opening_error(path, error.into()))
}

/// Notes what the source left out of the start of its stream. An MPEG stream is read in one
/// pass, so its source holds the whole count, and the counts never go down on a later pass.
fn note_left_out(notes: &mut Notes, source: &Source) {
    notes.zero_stuffing = source.zero_stuffing().or(notes.zero_stuffing);
    let left_out = source.left_out();
    notes.packets_before_the_first_sequence_header = left_out
        .packets_before_the_first_sequence_header
        .max(notes.packets_before_the_first_sequence_header);
    notes.b_pictures_without_a_forward_reference = left_out
        .b_pictures_without_a_forward_reference
        .max(notes.b_pictures_without_a_forward_reference);
    notes.last_picture_cut_short |= left_out.last_picture_cut_short;
    notes.packets_before_the_first_random_access_picture = source
        .left_out_before_the_first_random_access_picture()
        .max(notes.packets_before_the_first_random_access_picture);
    notes.leading_pictures_left_out = source
        .leading_pictures_left_out()
        .or(notes.leading_pictures_left_out);
}

/// What the decoder notes before the first frame: the packets without data it passed over to
/// reach it, the delays it rounds, the delays of 0 that FFmpeg lengthens, and whether the format
/// states the length.
fn opening_notes(
    packets_without_data: u64,
    timing: &Timing,
    zero_delays: u64,
    length_unstated: bool,
) -> Notes {
    Notes {
        packets_without_data,
        rounded_frame_delays: timing.rounded(),
        lengthened_frame_delays: zero_delays,
        unstated_length: length_unstated.then(UnstatedLength::default),
        ..Notes::default()
    }
}

/// The frame delays of an animated image as a browser shows them, for the time base the clock
/// would read without them. Without a time base there is nothing to lengthen, and the clock
/// refuses the file.
fn shown_delays(
    animated: Option<shown_delays::Format>,
    timing: &Timing,
    facts: &StreamFacts,
) -> Option<ShownDelays> {
    let (time_base, _) = timing.clock_base(facts.time_base, facts.frame_rate);
    Some(ShownDelays::new(time_base?, animated?))
}

/// Which delays a browser lengthens in the file, when it is an animated image.
fn animated(facts: &StreamFacts) -> Option<shown_delays::Format> {
    if ANIMATED_IMAGE_CONTAINERS.contains(&facts.container.as_str()) {
        Some(shown_delays::Format::Image)
    } else if facts.major_brand.as_deref() == Some(AVIF_SEQUENCE_BRAND) {
        Some(shown_delays::Format::AvifSequence)
    } else {
        None
    }
}

/// The clock of the file's frames, given how they get their times.
fn clock_of(
    timing: &Timing,
    facts: &StreamFacts,
    shown: Option<&ShownDelays>,
    start: Position,
) -> Result<Clock, DecodeError> {
    // FFmpeg would time every frame by the 25 frames per second it states for an elementary
    // stream. Why: `docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md`,
    // as narrowed by `docs/adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md`.
    if facts.timed_by_the_frame_rate && facts.frame_rate.is_none() {
        return Err(DecodeError::NoFrameRate);
    }
    let (time_base, frame_rate) = timing.clock_base(facts.time_base, facts.frame_rate);
    let time_base = shown.map_or(time_base, ShownDelays::time_base);
    Clock::new(time_base, frame_rate).map_err(|problem| DecodeError::Timestamp {
        position: start,
        problem,
    })
}

impl VideoFile {
    /// Opens a file with the default [`Options`].
    ///
    /// # Errors
    ///
    /// As for [`Self::open_with`].
    pub fn open(path: impl AsRef<Path>) -> Result<Self, DecodeError> {
        Self::open_with(path, &Options::default())
    }

    /// Opens a file and decodes its first frame, which tells what every frame looks like.
    ///
    /// # Errors
    ///
    /// A [`DecodeError`] when the file cannot be read, has no video stream or no frame, uses a
    /// codec, a pixel format or a colour tag this crate has no reading for, or is damaged before
    /// the end of its first frame.
    pub fn open_with(path: impl AsRef<Path>, options: &Options) -> Result<Self, DecodeError> {
        Self::open_with_source_clock(path, options, false)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "keeps first-picture format, clock and source-proof initialization together"
    )]
    pub(crate) fn open_with_source_clock(
        path: impl AsRef<Path>,
        options: &Options,
        exact_source_timestamps: bool,
    ) -> Result<Self, DecodeError> {
        let path = path.as_ref().to_path_buf();
        let mut source = open_source(
            &path,
            options.stream,
            exact_source_timestamps,
            options.decode_threads,
        )?;
        let facts = source.facts().clone();
        let start = Position {
            frame: 0,
            byte: None,
        };
        let (timing, plays, zero_delays) = stated_by_the_image(&path, &facts.container)?;
        let animated = animated(&facts);
        let shown = shown_delays(animated, &timing, &facts);
        let clock = clock_of(&timing, &facts, shown.as_ref(), start)?;
        let picture = source
            .next_picture()
            .map_err(|fault| stopped(0, fault))?
            .ok_or_else(|| DecodeError::NoVideoStream {
                reason: "its video stream holds no frame".to_owned(),
            })?;

        let first = *picture.facts();
        let layout = Arc::clone(picture.layout());
        let plan = Plan::new(&layout)?;
        if first.width == 0 || first.height == 0 {
            return Err(DecodeError::Frame {
                position: start,
                error: FrameError::EmptyFrame,
            });
        }
        let too_large = |_| DecodeError::Frame {
            position: start,
            error: FrameError::TooLarge,
        };
        let size = (
            usize::try_from(first.width).map_err(too_large)?,
            usize::try_from(first.height).map_err(too_large)?,
        );
        let medium = if animated.is_some() {
            Medium::Image
        } else {
            Medium::Video
        };
        let (mut colour, mut tagged) =
            colour::describe(plan.components(), first.tags, first.height, medium)?;
        // A player that follows the container shows other light levels than one that follows
        // the stream. Why:
        // `docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md`.
        if let Some(reason) = facts.container_colours.and_then(|container| {
            colour::container_disagreement(
                container,
                first.tags,
                colour,
                colour::TransferContext {
                    mxf: facts.container == crate::ffi::MXF,
                    hlg_over_bt2020: source.hlg_over_bt2020(),
                },
            )
        }) {
            return Err(DecodeError::NotRead {
                position: start,
                reason,
            });
        }
        let png_gamma_tag = first
            .png_gamma
            .and_then(|gamma| colour::with_png_gamma(gamma, &mut colour, &mut tagged));
        if let Some(transfer) = options.transfer {
            colour.transfer = transfer;
        }
        let format = FrameFormat {
            width: first.width,
            height: first.height,
            bit_depth: plan.bit_depth(),
            colour,
            field_order: field_order(&first),
        };
        let packets_without_data = source.packets_without_data();
        let length_unstated = facts.length_unstated;
        let mut notes = opening_notes(packets_without_data, &timing, zero_delays, length_unstated);
        note_left_out(&mut notes, &source);
        notes.start_left_out_length = (notes.start_left_out() || notes.start_possibly_left_out())
            .then(|| source.time_before(first.pts))
            .flatten()
            .and_then(|ticks| ticks.checked_mul(clock.stored_tick()))
            .map(|pts| Timestamp {
                pts,
                time_base: clock.time_base(),
            });
        let start_timecode = start_timecode(facts.timecode, &picture, &notes, facts.frame_rate);
        let info = VideoInfo {
            animated_image: animated.is_some(),
            container: facts.container,
            codec: facts.codec,
            pixel_format: layout.name.clone(),
            stream: facts.stream,
            video_streams: facts.video_streams,
            format,
            tagged,
            png_gamma_tag,
            time_base: clock.time_base(),
            frame_rate: facts.frame_rate,
            duration: facts
                .duration
                .and_then(|microseconds| u64::try_from(microseconds).ok())
                .map(Duration::from_micros),
            frame_count: u64::try_from(facts.frames)
                .ok()
                .filter(|&frames| frames > 0),
            stated_field_order: facts.field_order,
            sample_aspect_ratio: match first.pixel_shape {
                PixelShape::Stated(shape) => shape,
                PixelShape::InAPictureHeader => None,
            },
            pixel_shape_in_a_picture_header: first.pixel_shape == PixelShape::InAPictureHeader,
            display_matrix: source.display_matrix(),
            container_crop: facts.container_crop,
            play_count: plays,
            start_timecode,
        };
        let mut file = Self {
            exact_source_timestamps,
            path,
            options: options.clone(),
            container_field_order: facts.container_field_order,
            fixed: Fixed {
                reading: Reading {
                    size,
                    grey_is_rgb: colour::grey_is_rgb(plan.components(), colour),
                    backdrop: BackdropLevels::new(options.backdrop, colour.range, plan.bit_depth()),
                },
                layout,
                plan,
                tags: first.tags,
            },
            info,
            clock,
            source: Some(source),
            first: None,
            decoded_pictures: 0,
            pass_frames: 0,
            looping: None,
            notes,
            delays: timing.exact(),
            shown,
            slots: None,
            stated_grid: None,
            last: None,
            plane_pool: None,
        };
        // An animated image states how long each frame lasts, so it has no grid of slots.
        if !file.info.animated_image {
            let grid =
                |rate| FrameSlots::new(rate, file.clock.time_base(), file.clock.stored_tick());
            file.slots = facts.base_frame_rate.map(grid);
            file.stated_grid = file
                .info
                .frame_rate
                .filter(|&stated| facts.base_frame_rate != Some(stated))
                .map(grid);
        }
        file.first = file.frame(&picture, false)?;
        Ok(file)
    }

    /// Attaches a reusable sample plane pool to avoid per-frame allocations.
    pub fn set_plane_pool(&mut self, pool: PlanePool) {
        self.plane_pool = Some(pool);
    }

    /// What the file says about itself and what every frame looks like.
    #[must_use]
    pub fn info(&self) -> &VideoInfo {
        &self.info
    }

    /// What the decoder had to decide for the frames yielded so far.
    #[must_use]
    pub fn notes(&self) -> Notes {
        let timestamp = |pts| Timestamp {
            pts,
            time_base: self.clock.time_base(),
        };
        Notes {
            estimated_timestamps: self.clock.estimated(),
            placed_frames: self.clock.placed().map(|placed| PlacedFrames {
                count: placed.count,
                first: timestamp(placed.first),
                last: timestamp(placed.last),
            }),
            empty_frame_slots: self.slots.as_ref().and_then(FrameSlots::empty),
            frame_rate_held: [self.slots.as_ref(), self.stated_grid.as_ref()]
                .into_iter()
                .flatten()
                .find_map(FrameSlots::rate_held),
            lengthened_frame_delays: self.notes.lengthened_frame_delays
                + self.shown.as_ref().map_or(0, ShownDelays::lengthened),
            ..self.notes
        }
    }

    /// The time at which the last yielded frame stops being shown, when the file gives that
    /// frame a duration. A timestamp says when a frame appears, so this is the only way to learn
    /// how long the last frame of a video stays on screen. Packets without data that follow the
    /// last frame of a Theora video add no time: they are counted in
    /// [`Notes::packets_without_data`] and nowhere else.
    #[must_use]
    pub fn end(&self) -> Option<Timestamp> {
        self.clock.end().map(|pts| Timestamp {
            pts,
            time_base: self.clock.time_base(),
        })
    }

    /// Notes the pictures FFmpeg dropped up to the frame yielded last, at the time of that frame
    /// where they are more than before.
    fn note_dropped(&mut self, dropped: Dropped) {
        let before = self.notes.dropped_pictures;
        let Some(here) = self.last else {
            return;
        };
        self.notes.dropped_pictures = (dropped.pictures > 0).then(|| {
            let last = match before {
                Some(before) if dropped.pictures <= before.count => before.last,
                _ => here,
            };
            DroppedPictures {
                count: dropped.pictures,
                places: dropped.places,
                first: before.map_or(last, |before| before.first),
                last,
            }
        });
    }

    fn here(&self) -> Position {
        Position {
            frame: self.pass_frames,
            byte: self.source.as_ref().and_then(Source::byte),
        }
    }

    fn changed(&self, property: &'static str, from: String, to: String) -> DecodeError {
        DecodeError::Changed {
            position: self.here(),
            property,
            from,
            to,
        }
    }

    /// Fails when a picture differs from the first one in something a frame format holds.
    fn check_unchanged(&self, picture: &Picture) -> Result<(), DecodeError> {
        let facts = picture.facts();
        let fixed = &self.fixed;
        let format = &self.info.format;
        if (facts.width, facts.height) != (format.width, format.height) {
            return Err(self.changed(
                "the picture size",
                format!("{} by {}", format.width, format.height),
                format!("{} by {}", facts.width, facts.height),
            ));
        }
        if **picture.layout() != *fixed.layout {
            return Err(self.changed(
                "the pixel format",
                fixed.layout.name.clone(),
                picture.layout().name.clone(),
            ));
        }
        if facts.tags != fixed.tags {
            return Err(self.changed(
                "the colour tags",
                fixed.tags.to_string(),
                facts.tags.to_string(),
            ));
        }
        if facts.premultiplied && fixed.plan.has_alpha() {
            return Err(DecodeError::UnsupportedPixelFormat {
                format: fixed.layout.name.clone(),
                reason: "colour components that are already multiplied by the opacity",
            });
        }
        Ok(())
    }

    /// The time FFmpeg read for a picture, the exact time the file states for it when FFmpeg
    /// rounds the delays, or none when FFmpeg made the time up.
    fn stored_time(&self, facts: &FrameFacts) -> Result<StoredTime, TimestampProblem> {
        if let Some(duration) = self
            .source
            .as_ref()
            .and_then(Source::frame_duration_in_place_of_made_up_times)
        {
            // Each frame starts where the frame before ended, one frame period later. Why:
            // `docs/adr/0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md`.
            return Ok(StoredTime {
                pts: None,
                best_effort: None,
                duration,
            });
        }
        let Some(delays) = &self.delays else {
            return Ok(StoredTime {
                pts: facts.pts.or_else(|| self.source.as_ref()?.program_time()),
                best_effort: facts.best_effort,
                duration: facts.duration,
            });
        };
        let (start, duration) = delays.time_of(self.pass_frames, facts.pts, facts.duration)?;
        Ok(StoredTime {
            pts: Some(start),
            best_effort: Some(start),
            duration,
        })
    }

    /// Turns a decoded picture into a frame. `None` means the picture starts after the end of
    /// the loop tail.
    fn frame(
        &mut self,
        picture: &Picture,
        discard: bool,
    ) -> Result<Option<DecodedPicture>, DecodeError> {
        self.check_unchanged(picture)?;
        let facts = picture.facts();
        let position = self.here();
        let mut stored = self
            .stored_time(facts)
            .map_err(|problem| DecodeError::Timestamp { position, problem })?;
        // The clock and the shown delays move on only for a frame that is yielded.
        let mut shown = self.shown.clone();
        if let Some(shown) = shown.as_mut() {
            stored = shown
                .time(stored)
                .map_err(|problem| DecodeError::Timestamp { position, problem })?;
        }
        let mut clock = self.clock.clone();
        let pts = clock
            .stamp(stored)
            .map_err(|problem| DecodeError::Timestamp { position, problem })?;
        if self.looping.is_some_and(|looping| pts >= looping.stop) {
            return Ok(None);
        }
        let clock_estimated = clock.estimated() > self.clock.estimated();
        let clock_repaired = clock.placed().map_or(0, |placed| placed.count)
            > self.clock.placed().map_or(0, |placed| placed.count);
        self.clock = clock;
        self.shown = shown;
        let timestamp = Timestamp {
            pts,
            time_base: self.clock.time_base(),
        };
        self.last = Some(timestamp);
        self.note_dropped(facts.dropped);
        for grid in [self.slots.as_mut(), self.stated_grid.as_mut()]
            .into_iter()
            .flatten()
        {
            if picture.after_an_edit_boundary() {
                grid.restart();
            }
            grid.frame(pts);
        }
        if discard {
            self.pass_frames += 1;
            self.decoded_pictures += 1;
            return Ok(None);
        }
        let read = self
            .fixed
            .plan
            .read(picture, self.fixed.reading, self.plane_pool.as_ref())?;
        let frame = Frame::new(self.info.format, timestamp, read.pixels)
            .map_err(|error| DecodeError::Frame { position, error })?;
        self.notes.transparent_frames += u64::from(read.transparent);
        self.notes.frames_with_other_field_order +=
            u64::from(field_order(facts) != self.info.format.field_order);
        self.pass_frames += 1;
        let decoder_time_base = self
            .source
            .as_ref()
            .and_then(|source| source.facts().time_base);
        let flags = PictureFlags::of(facts);
        let metadata = self
            .source
            .as_ref()
            .ok_or_else(|| Unproved::new(FieldCondition::ReadFormat, "the file is closed"))
            .and_then(|source| source.presentation_proof(facts, self.decoded_pictures))
            .and_then(|proof| {
                crate::picture_metadata::source_metadata(
                    proof,
                    flags,
                    decoder_time_base,
                    timestamp,
                    !clock_estimated && !clock_repaired,
                )
            });
        let decoded = DecodedPicture {
            index: self.decoded_pictures,
            frame,
            flags: PictureFlags::of(facts),
            timing: PictureTiming {
                decoder_pts: facts.pts,
                decoder_best_effort: facts.best_effort,
                decoder_duration: facts.duration,
                decoder_time_base,
                clock_estimated,
                clock_repaired,
                ticks_per_decoder_tick: self.clock.stored_tick(),
                matches_decoder_timestamp: matches_decoder_time(
                    facts,
                    decoder_time_base,
                    timestamp,
                ),
            },
            source_interval: metadata
                .as_ref()
                .ok()
                .and_then(|metadata| metadata.interval),
            presentation_metadata: metadata,
        };
        self.decoded_pictures += 1;
        Ok(Some(decoded))
    }

    /// At the end of a pass: opens the file again when it is a looping image whose tail has not
    /// been reached. Returns whether there is another pass.
    fn repeat(&mut self) -> Result<bool, DecodeError> {
        // A single picture does not change when it loops.
        if !self.info.animated_image || self.pass_frames < 2 || self.options.loop_tail.is_zero() {
            return Ok(false);
        }
        let timestamp = |problem| DecodeError::Timestamp {
            position: Position {
                frame: self.pass_frames,
                byte: None,
            },
            problem,
        };
        let (Some(start), Some(end)) = (self.clock.start(), self.clock.end()) else {
            return Err(timestamp(TimestampProblem::LoopLengthUnknown));
        };
        let looping = if let Some(looping) = self.looping {
            looping
        } else {
            let looping = self
                .clock
                .ticks(self.options.loop_tail)
                .and_then(|tail| {
                    Some(Loop {
                        length: end.checked_sub(start)?,
                        stop: end.checked_add(tail)?,
                    })
                })
                .ok_or_else(|| timestamp(TimestampProblem::OutOfRange))?;
            // The tail after the first pass, `stop - end`, must fit in that many passes.
            if looping.length.saturating_mul(i64::from(MOST_PASSES)) < looping.stop - end {
                return Err(timestamp(TimestampProblem::PassTooShort));
            }
            self.notes.first_pass_end = self.end();
            looping
        };
        if end >= looping.stop {
            return Ok(false);
        }
        self.clock.repeat_after(looping.length).map_err(timestamp)?;
        if let Some(shown) = self.shown.as_mut() {
            shown.next_pass();
        }
        self.looping = Some(looping);
        self.source = Some(open_source(
            &self.path,
            Some(self.info.stream),
            self.exact_source_timestamps,
            self.options.decode_threads,
        )?);
        self.pass_frames = 0;
        self.notes.repeated_passes += 1;
        Ok(true)
    }

    fn advance(&mut self, discard: bool) -> Result<Option<DecodedPicture>, DecodeError> {
        loop {
            let Some(source) = self.source.as_mut() else {
                return Ok(None);
            };
            let frames = self.pass_frames;
            let without_data = source.packets_without_data();
            let picture = source.next_picture();
            self.notes.packets_without_data += source.packets_without_data() - without_data;
            note_left_out(&mut self.notes, source);
            match picture.map_err(|fault| stopped(frames, fault))? {
                Some(picture) => return self.frame(&picture, discard),
                None if self.repeat()? => {}
                None => {
                    let dropped = self
                        .source
                        .as_ref()
                        .map(Source::dropped_at_a_sequence_start);
                    self.note_dropped(dropped.unwrap_or_default());
                    let missing = self.source.as_ref().and_then(Source::missing_at_the_end);
                    if let Some(unstated) = &mut self.notes.unstated_length {
                        unstated.missing_at_the_end = missing;
                    }
                    return Ok(None);
                }
            }
        }
    }
}

/// Which picture a seek returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Landing {
    /// The picture with the timestamp asked for.
    At,
    /// The picture on screen at that time: the last one with that timestamp or an earlier one.
    OnScreenAt,
}

impl VideoFile {
    pub(crate) fn skip_for_replay(&mut self) -> bool {
        if self.first.is_some() || self.info.animated_image {
            return self.next().is_some_and(|p| p.is_ok());
        }
        let seen = self.decoded_pictures;
        if self.advance(true).is_ok() && self.decoded_pictures > seen {
            return true;
        }
        self.source = None;
        false
    }

    /// Seeks to a keyframe at or before `target` and decodes forward until the picture whose
    /// stamped timestamp equals `target`, returning it. Retries with progressively earlier seek
    /// margins when DTS-indexed demuxers overshoot `target` due to B-frame composition offsets.
    /// Returns `None` if seeking is not supported for this stream, if every attempt overshoots
    /// `target`, or if decoding fails.
    pub(crate) fn seek_replay_to(&mut self, target: Timestamp) -> Option<Frame> {
        self.seek_replay(target, Landing::At)
    }

    /// Like [`Self::seek_replay_to`], returning the picture on screen at `target`. No picture
    /// needs to have the timestamp `target` itself.
    pub(crate) fn seek_replay_from(&mut self, target: Timestamp) -> Option<Frame> {
        self.seek_replay(target, Landing::OnScreenAt)
    }

    fn seek_replay(&mut self, target: Timestamp, landing: Landing) -> Option<Frame> {
        // MP4/MOV indexes store DTS rather than PTS, so seeking to a presentation timestamp
        // near a keyframe with B-frame composition offset (`ctts > 0`) can land on that
        // keyframe whose first decoded presentation timestamp is past `target`. Backing off
        // by a few frames lands on the preceding keyframe.
        const BACKOFF_FRAMES: [i64; 5] = [0, 8, 64, 512, 4_096];

        if self.info.animated_image
            || self.shown.is_some()
            || self.delays.is_some()
            || self.clock.time_base() != target.time_base
        {
            return None;
        }
        let stored_tick = self.clock.stored_tick();
        if stored_tick <= 0 {
            return None;
        }
        // Two pictures must come before the one a search on a time ends at: a keyframe the seek
        // lands on can share a timestamp with the picture before it. It then gets the time of the
        // picture it repeats, which only a search for an exact time notices. That search needs one.
        let (earlier_needed, most_skipped) = match landing {
            Landing::At => (1, 4_096),
            Landing::OnScreenAt => (2, 1_000),
        };
        let stream_pts = target.pts.div_euclid(stored_tick);
        let frame_ticks = self.clock.frame_stored_ticks();
        for backoff_frames in BACKOFF_FRAMES {
            let backoff_ticks = backoff_frames.saturating_mul(frame_ticks);
            let source = self.source.as_mut()?;
            if !source.seek_for_replay(stream_pts, backoff_ticks) {
                return None;
            }
            self.first = None;
            self.clock.reset_after_seek();
            // Decode forward from a keyframe strictly before `target`, discarding pre-target pixels.
            // Requiring at least one earlier frame preserves `self.clock`'s repeat-timestamp state
            // so a seek landing on a keyframe that shares a timestamp with the preceding frame
            // backs off instead of returning the wrong picture.
            let mut overshot = false;
            // The picture before the newest one, with the clock before it.
            let mut on_screen = None;
            for earlier in 0..=most_skipped {
                let source = self.source.as_mut()?;
                let picture = source.next_picture().ok()??;
                self.check_unchanged(&picture).ok()?;
                let facts = picture.facts();
                let stored = self.stored_time(facts).ok()?;
                let mut clock = self.clock.clone();
                let pts = clock.stamp(stored).ok()?;
                let past = pts > target.pts && landing == Landing::At;
                if past || (earlier < earlier_needed && pts >= target.pts) {
                    overshot = true;
                    break;
                }
                if pts > target.pts {
                    // The next picture was read to tell that `held` is on screen until then.
                    let (held, clock_before) = on_screen?;
                    self.clock = clock_before;
                    self.pass_frames -= 1;
                    self.decoded_pictures -= 1;
                    let held = self.frame(&held, false).ok()??;
                    self.first = Some(self.frame(&picture, false).ok()??);
                    return Some(held.frame);
                }
                if pts == target.pts {
                    return Some(self.frame(&picture, false).ok()??.frame);
                }
                let clock_before = std::mem::replace(&mut self.clock, clock);
                on_screen = (landing == Landing::OnScreenAt).then_some((picture, clock_before));
                self.pass_frames += 1;
                self.decoded_pictures += 1;
            }
            if !overshot {
                return None;
            }
        }
        None
    }

    /// Reads the next raw picture together with its individual decoder facts.
    ///
    /// This advances the same iterator as [`Iterator::next`]. Raw frame formats stay fixed;
    /// `flags` retains each picture's actual decoder flags. After an error, neither method
    /// yields another picture. Decoder facts alone do not establish presentation admission.
    pub fn next_picture(&mut self) -> Option<Result<DecodedPicture, DecodeError>> {
        self.next_picture_with(|error, _| error)
    }

    pub(crate) fn next_picture_with<E>(
        &mut self,
        on_error: impl FnOnce(DecodeError, Option<&Source>) -> E,
    ) -> Option<Result<DecodedPicture, E>> {
        if let Some(frame) = self.first.take() {
            return Some(Ok(frame));
        }
        let next = self
            .advance(false)
            .map_err(|error| on_error(error, self.source.as_ref()))
            .transpose();
        if !matches!(next, Some(Ok(_))) {
            // Closes the file. Nothing follows the last frame or an error.
            self.source = None;
        }
        next
    }
}

impl Iterator for VideoFile {
    type Item = Result<Frame, DecodeError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_picture()
            .map(|picture| picture.map(|picture| picture.frame))
    }
}

impl std::iter::FusedIterator for VideoFile {}

#[cfg(test)]
mod tests {
    use seizurecheck_core::frame::{TimeBase, Timestamp};

    use super::whole_frames;
    use crate::info::Rational;

    #[test]
    fn a_length_is_a_number_of_frames_give_or_take_a_tick() {
        let frames = |pts, (numerator, denominator), rate: (i32, i32)| {
            let time_base = TimeBase::new(numerator, denominator).expect("a time base");
            whole_frames(
                Timestamp { pts, time_base },
                Rational::new(rate).expect("a rate"),
            )
        };
        assert_eq!(frames(10_800, (1, 90_000), (25, 1)), Some(3));
        // Three frames at 29.97 a second are 100.1 ms.
        assert_eq!(frames(100, (1, 1000), (30_000, 1001)), Some(3));
        assert_eq!(frames(101, (1, 1000), (30_000, 1001)), Some(3));
        assert_eq!(frames(102, (1, 1000), (30_000, 1001)), None);
        assert_eq!(frames(5_400, (1, 90_000), (25, 1)), None);
        // A tick of a third of a frame says no number of frames unless it is exact.
        assert_eq!(frames(4, (1, 75), (25, 1)), None);
        assert_eq!(frames(3, (1, 75), (25, 1)), Some(1));
    }
}
