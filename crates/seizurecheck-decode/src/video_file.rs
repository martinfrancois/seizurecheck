//! An open video file as an iterator of frames.

use std::fmt;
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use seizurecheck_core::colour::{ColourDescription, PngGamma, Transfer};
use seizurecheck_core::frame::{FieldOrder, Frame, FrameError, FrameFormat, PlanePool, Timestamp};
use seizurecheck_core::presentation::PictureMetadata;

use crate::apng::{self, Delays, Timing};
use crate::colour::{self, Medium, Tags};
use crate::composition_playlist::package_of;
use crate::error::{DecodeError, Position, TimestampProblem};
use crate::ffi::{
    Allowed, CodedPicture, Fault, FaultCause, FrameFacts, Layout, OpenFault, Picture, PixelShape,
    Source, StreamFacts,
};
use crate::frame_slots::FrameSlots;
use crate::icc;
use crate::info::{
    AvcIntraSet, DroppedPictures, EnlargedFrames, Notes, PlacedFrames, PlayCount, Rational,
    StartTimecode, TimecodeSource, UnstatedLength, VideoInfo,
};
use crate::orientation::Orientation;
use crate::picture::{Backdrop, BackdropLevels, Plan, Reading};
use crate::picture_colours::{ColourPart, PictureColours};
use crate::picture_metadata::{
    DecodedPicture, FieldCondition, PictureFlags, PictureTiming, Unproved, matches_decoder_time,
};
use crate::picture_size::{PictureSize, PictureSizes, in_black};
use crate::pixel_shape::{square_size, within_reach};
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
pub(crate) const ANIMATED_WEBP: &str = "webp_anim";
const ANIMATED_IMAGE_CONTAINERS: [&str; 3] = [GIF, APNG, ANIMATED_WEBP];

/// The brand of an AVIF image sequence, which is stored like an MP4 file.
pub(crate) const AVIF_SEQUENCE_BRAND: &str = "avis";

/// How a file is read.
#[derive(Clone, Debug)]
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
    /// decoding of undamaged H.264, HEVC, VP9, AV1 and `ProRes` files. Each thread holds a decoded
    /// picture.
    pub decode_threads: usize,
    /// The most pixels a picture may be coded with, or `None` for all that FFmpeg takes. A first picture with
    /// more ends the opening with [`DecodeError::TooManyPixels`], and a later one the decoding for the codecs
    /// whose size can change, before the decoder takes memory for it. A picture beside the video may have
    /// [`BESIDE_THE_VIDEO`](crate::BESIDE_THE_VIDEO) times as many. A picture is coded with a few pixels more
    /// than it shows, up to a whole number of blocks and to rows of 64 pixels.
    pub most_pixels: Option<u64>,
    /// The transfer function the frames are given in place of the one the file states, or
    /// `None` for the stated one. It measures the same pictures on another display, such as a
    /// television for a file that states a display gamma of 2.2. [`VideoInfo::tagged`] keeps
    /// what the file states.
    pub transfer: Option<Transfer>,
    /// The colour description that every frame is given in, or `None` for that of the first picture.
    /// Pictures stored in it keep their samples, and the others are converted to it. See
    /// [`VideoFile::colour_parts`]. A reader with one given never seeks for a replay: a seek can pass over
    /// the header of a part, and the decoder then gives its pictures the colour tags of another.
    pub colours: Option<ColourDescription>,
    /// The size in square pixels that every frame gets, or `None` for the stored size of the first
    /// picture. A smaller picture of the same shape is enlarged to it. A larger one of the same shape
    /// ends the decoding with [`DecodeError::LargerPicture`], and [`VideoFile::picture_sizes`] then
    /// finds the size to read the file at. With a size given, [`VideoInfo::sample_aspect_ratio`] is
    /// `None`, because the pixels of every frame are square. A reader with one given seeks for a
    /// replay as [`Self::sizes_change`] says.
    pub picture_size: Option<PictureSize>,
    /// Whether a size, a pixel shape or the crop is known to change in the video, for a reader without
    /// [`Self::picture_size`]. A seek can pass over the header that states it, and the decoder then gives the
    /// pictures after it those of another part. So such a reader seeks for a replay only in VP8 and VP9, where
    /// every key frame states its size and only the container states a pixel shape.
    pub sizes_change: bool,
    /// How a picture of another shape than the frames gets their size.
    pub other_shapes: OtherShapes,
    /// Where the frames get their planes and return them to. A clone of the options shares it, so
    /// every reader opened with the same options reuses the memory of the others.
    pub plane_pool: PlanePool,
}

/// How a picture of another shape than the frames gets their size. Why:
/// `docs/adr/0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OtherShapes {
    /// It ends the decoding with [`DecodeError::ShapeChanges`].
    #[default]
    Refused,
    /// It keeps its shape and is as large as the frame holds, with black beside it.
    Fitted,
    /// It fills the frame and loses its shape.
    Stretched,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            stream: None,
            backdrop: Backdrop::default(),
            loop_tail: DEFAULT_LOOP_TAIL,
            decode_threads: 1,
            most_pixels: None,
            transfer: None,
            colours: None,
            picture_size: None,
            sizes_change: false,
            other_shapes: OtherShapes::Refused,
            plane_pool: PlanePool::new(),
        }
    }
}

/// The size of a picture in stored pixels, and their shape when the file states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StoredSize {
    width: u32,
    height: u32,
    pixel_shape: Option<Rational>,
}

impl StoredSize {
    fn of(facts: &FrameFacts) -> Self {
        Self {
            width: facts.width,
            height: facts.height,
            pixel_shape: match facts.pixel_shape {
                PixelShape::Stated(shape) => shape,
                PixelShape::InAPictureHeader => None,
            },
        }
    }

    /// The size of the picture once its pixels are square, `None` for a pixel shape further from
    /// square than seizurecheck stretches a picture.
    fn square(self) -> Option<PictureSize> {
        if self.pixel_shape.is_some_and(|shape| !within_reach(shape)) {
            return None;
        }
        let (width, height) = square_size(self.pixel_shape, self.width, self.height);
        Some(PictureSize { width, height })
    }
}

impl From<PictureSize> for StoredSize {
    fn from(size: PictureSize) -> Self {
        Self {
            width: size.width,
            height: size.height,
            pixel_shape: None,
        }
    }
}

impl fmt::Display for StoredSize {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} by {}", self.width, self.height)?;
        match self.pixel_shape {
            Some(shape) if shape.numerator != shape.denominator => write!(
                formatter,
                " with a pixel shape of {}:{}",
                shape.numerator, shape.denominator
            ),
            _ => Ok(()),
        }
    }
}

/// What keeps pictures from being enlarged or measured beside enlarged ones.
#[derive(Clone, Copy)]
enum Obstacle {
    /// A picture has another shape than the frames.
    Shape(StoredSize),
    /// A picture has a pixel shape too far from square.
    PixelShape(StoredSize),
    /// Only the header of a picture states that its pixels are not square.
    ShapeInAPictureHeader,
}

/// What the pictures read so far say about the picture size. An obstacle counts only once the size
/// changes, before or after it.
#[derive(Clone, Copy, Default)]
struct Sizes {
    /// The first size that is not the size of the frames.
    other: Option<StoredSize>,
    /// The first obstacle among the pictures as large as the frames.
    obstacle: Option<Obstacle>,
}

/// What must stay the same from the first frame to the last.
struct Fixed {
    layout: Arc<Layout>,
    plan: Plan,
    tags: Tags,
    /// The size of the first picture. Its height decides the colours that its tags leave open.
    first: StoredSize,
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
    /// The picture decoded while opening, with a frame as it is stored.
    first: Option<DecodedPicture>,
    /// Ordinal of the next raw picture, across animated-image passes too.
    decoded_pictures: u64,
    /// How many frames of the current pass were decoded.
    pass_frames: u64,
    looping: Option<Loop>,
    notes: Notes,
    /// The picture the first frame was cut out of.
    first_cut_out_of: Option<CodedPicture>,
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
    /// Where the frames get their planes and return them to.
    plane_pool: PlanePool,
    /// What the pictures read so far say about the colours.
    colours: PictureColours,
    /// What the pictures read so far say about the picture size.
    sizes: Sizes,
    /// The sizes found so far, while they are looked for: a larger picture then makes the frames larger
    /// in place of ending the decoding.
    growing: Option<PictureSizes>,
}

/// The width and height of a picture as plane indices.
fn side_lengths(size: StoredSize, position: Position) -> Result<(usize, usize), DecodeError> {
    if size.width == 0 || size.height == 0 {
        return Err(DecodeError::Frame {
            position,
            error: FrameError::EmptyFrame,
        });
    }
    let length = |side| {
        usize::try_from(side).map_err(|_| DecodeError::Frame {
            position,
            error: FrameError::TooLarge,
        })
    };
    Ok((length(size.width)?, length(size.height)?))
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
        FaultCause::TooLarge(size) => DecodeError::TooManyPixels {
            size: picture_size(size),
        },
        FaultCause::TooLargeBeside(size) => DecodeError::TooManyPixelsBeside {
            size: picture_size(size),
        },
    }
}

fn open_source(
    path: &Path,
    stream: Option<usize>,
    exact: bool,
    options: &Options,
) -> Result<Source, DecodeError> {
    let allowed = Allowed {
        threads: options.decode_threads,
        pixels: options.most_pixels,
    };
    let opened = if exact {
        Source::open_for_presentation_within(path, stream, allowed)
    } else {
        Source::open_within(path, stream, allowed)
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

fn picture_size((width, height): (u32, u32)) -> PictureSize {
    PictureSize { width, height }
}

/// The tags of a picture that count as stated by its stream. Those of a set FFmpeg made up do not, and
/// neither does the full range of an AVC-Intra stream.
fn stated_tags(
    source: &Source,
    avc_intra_set: Option<AvcIntraSet>,
    picture: &FrameFacts,
    position: Position,
) -> Result<Tags, DecodeError> {
    match avc_intra_set {
        Some(set) => colour::tags_of_avc_intra(set, picture.tags, source.facts().container_colours)
            .map_err(|reason| DecodeError::NotRead { position, reason }),
        None => Ok(picture.tags),
    }
}

/// The colour tags of a picture, with the primaries and the transfer function of the ICC profile that the
/// file or its pictures hold. Fails when that profile does not settle them.
fn with_the_profiles(
    source: &Source,
    medium: Medium,
    stated: Tags,
    png_gamma: Option<PngGamma>,
    position: Position,
) -> Result<Tags, DecodeError> {
    let facts = source.facts();
    // The profile beside the pictures comes last, so that the colours of the one in the pictures count
    // as what the pictures state.
    let profiles = [source.picture_profile(), facts.icc_profile.as_deref()];
    let in_headers = facts.header_colours.iter().copied().map(Some);
    iter::once(facts.container_colours)
        .chain(in_headers)
        .flat_map(|container| profiles.map(|profile| (container, profile)))
        .try_fold(stated, |tags, (container, profile)| {
            icc::with_profile(medium, tags, png_gamma, container, profile)
        })
        .map_err(|reason| DecodeError::NotRead { position, reason })
}

/// Fails when the container states other colours than the ones a picture with `tags` is read in. A player
/// that follows the container shows other light levels than one that follows the stream. Why:
/// `docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md`.
fn agrees_with_the_container(
    source: &Source,
    tags: Tags,
    colour: ColourDescription,
    position: Position,
) -> Result<(), DecodeError> {
    let facts = source.facts();
    let disagreement = facts.container_colours.and_then(|container| {
        colour::container_disagreement(
            container,
            tags,
            colour,
            colour::TransferContext {
                mxf: facts.container == crate::ffi::MXF,
                hlg_over_bt2020: source.hlg_over_bt2020(),
            },
        )
    });
    disagreement.map_or(Ok(()), |reason| {
        Err(DecodeError::NotRead { position, reason })
    })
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
        let mut source = open_source(&path, options.stream, exact_source_timestamps, options)?;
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
        let read_at = options
            .picture_size
            .map_or_else(|| StoredSize::of(&first), StoredSize::from);
        side_lengths(read_at, start)?;
        let medium = if animated.is_some() {
            Medium::Image
        } else {
            Medium::Video
        };
        let avc_intra_set = source.avc_intra_set();
        let stated = stated_tags(&source, avc_intra_set, &first, start)?;
        let tags = with_the_profiles(&source, medium, stated, first.png_gamma, start)?;
        let (mut colour, mut tagged) =
            colour::describe(plan.components(), tags, first.height, medium)?;
        agrees_with_the_container(&source, stated, colour, start)?;
        let png_gamma_tag = first
            .png_gamma
            .and_then(|gamma| colour::with_png_gamma(gamma, &mut colour, &mut tagged));
        if let Some(transfer) = options.transfer {
            colour.transfer = transfer;
        }
        let given = options.colours.map_or(colour, |given| ColourDescription {
            transfer: options.transfer.unwrap_or(given.transfer),
            ..given
        });
        let format = FrameFormat {
            width: read_at.width,
            height: read_at.height,
            bit_depth: plan.bit_depth(),
            colour: given,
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
            avc_intra_set,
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
            sample_aspect_ratio: read_at.pixel_shape,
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
                layout,
                plan,
                tags: first.tags,
                first: StoredSize::of(&first),
            },
            info,
            clock,
            source: Some(source),
            first: None,
            decoded_pictures: 0,
            pass_frames: 0,
            looping: None,
            notes,
            first_cut_out_of: None,
            delays: timing.exact(),
            shown,
            slots: None,
            stated_grid: None,
            last: None,
            plane_pool: options.plane_pool.clone(),
            colours: PictureColours::new(colour, given, format.bit_depth),
            sizes: Sizes::default(),
            growing: None,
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
    fn check_unchanged(&mut self, picture: &Picture) -> Result<(), DecodeError> {
        let facts = picture.facts();
        let fixed = &self.fixed;
        if **picture.layout() != *fixed.layout {
            return Err(self.changed(
                "the pixel format",
                fixed.layout.name.clone(),
                picture.layout().name.clone(),
            ));
        }
        if facts.premultiplied && fixed.plan.has_alpha() {
            return Err(DecodeError::UnsupportedPixelFormat {
                format: fixed.layout.name.clone(),
                reason: "colour components that are already multiplied by the opacity",
            });
        }
        self.check_colours(facts)?;
        self.check_size(facts)
    }

    /// Fails when a picture can't be brought to the size of the frames, or they need another size.
    fn check_size(&mut self, facts: &FrameFacts) -> Result<(), DecodeError> {
        let (stored, frames) = (StoredSize::of(facts), self.frame_size());
        let as_large = (stored.width, stored.height) == (frames.width, frames.height);
        let obstacle = self.obstacle(facts, stored, frames);
        // Without a size given, the pixel shape of the first picture holds for all of its size.
        let given = self.growing.is_some() || self.options.picture_size.is_some();
        if as_large && (!given || stored.square() == frames.square()) {
            let Some(other) = self.sizes.other else {
                self.sizes.obstacle = self.sizes.obstacle.or(obstacle);
                return Ok(());
            };
            return match obstacle {
                Some(obstacle) => Err(self.refused(obstacle, stored, other.to_string())),
                None => Ok(()),
            };
        }
        if !as_large {
            self.sizes.other.get_or_insert(stored);
        }
        let sized = self.options.picture_size.is_some();
        let of_the_frames = || {
            if sized {
                format!("{frames} square pixels")
            } else {
                frames.to_string()
            }
        };
        // Frames of another size settle a change of the shape and nothing else, so any other reason
        // comes first. The search for that size stops at it too. The message compares this picture with
        // the frames if it differs from them itself.
        let lasts = |obstacle: &Obstacle| !matches!(obstacle, Obstacle::Shape(_));
        let before = self.sizes.obstacle;
        if let Some(obstacle) = obstacle.filter(lasts).or(before.filter(lasts)) {
            return Err(self.refused(obstacle, stored, of_the_frames()));
        }
        if let Some(obstacle) = obstacle.or(before) {
            return Err(self.refused(obstacle, stored, of_the_frames()));
        }
        let (Some(size), Some(largest)) = (stored.square(), frames.square()) else {
            return Err(self.refused(Obstacle::PixelShape(stored), stored, of_the_frames()));
        };
        // A picture is enlarged and its pixels are made square in one step. Rounding twice could
        // break up fine stripes.
        if largest.holds(size) && (largest.width, largest.height) == (frames.width, frames.height) {
            return Ok(());
        }
        Err(DecodeError::LargerPicture {
            position: self.here(),
            size: largest.with(size),
        })
    }

    /// Checks a picture as [`Self::check_unchanged`] does, and makes the frames as large as a larger
    /// one while the largest is looked for.
    fn check_or_grow(&mut self, picture: &Picture) -> Result<(), DecodeError> {
        let checked = match self.check_unchanged(picture) {
            Err(DecodeError::LargerPicture { size, .. }) if self.growing.is_some() => {
                self.info.format.width = size.width;
                self.info.format.height = size.height;
                self.info.sample_aspect_ratio = None;
                Ok(())
            }
            checked => checked,
        };
        if let (Ok(()), Some(sizes), Some(size)) = (
            &checked,
            self.growing.as_mut(),
            StoredSize::of(picture.facts()).square(),
        ) {
            sizes.add(size);
        }
        checked
    }

    /// The size of every frame.
    fn frame_size(&self) -> StoredSize {
        StoredSize {
            width: self.info.format.width,
            height: self.info.format.height,
            pixel_shape: self.info.sample_aspect_ratio,
        }
    }

    /// What keeps a picture from being measured among pictures of another size as it would be on its
    /// own. Why:
    /// `docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md`.
    fn obstacle(
        &self,
        facts: &FrameFacts,
        stored: StoredSize,
        frames: StoredSize,
    ) -> Option<Obstacle> {
        if facts.pixel_shape == PixelShape::InAPictureHeader {
            return Some(Obstacle::ShapeInAPictureHeader);
        }
        let (Some(size), Some(of_the_frames)) = (stored.square(), frames.square()) else {
            return Some(Obstacle::PixelShape(stored));
        };
        // The windows of WCAG and Trace follow from the shape of the frame.
        (self.options.other_shapes == OtherShapes::Refused && !size.has_the_shape_of(of_the_frames))
            .then_some(Obstacle::Shape(stored))
    }

    /// The error for a video that has an obstacle and more than one picture size: at a picture that is
    /// `stored` like this, where another one is as `elsewhere` says.
    fn refused(&self, obstacle: Obstacle, stored: StoredSize, elsewhere: String) -> DecodeError {
        let position = self.here();
        let (property, elsewhere) = match obstacle {
            Obstacle::Shape(shape) => {
                return DecodeError::ShapeChanges {
                    position,
                    here: stored.to_string(),
                    elsewhere: if shape == stored {
                        elsewhere
                    } else {
                        shape.to_string()
                    },
                };
            }
            Obstacle::PixelShape(shape) if shape != stored => {
                ("the pixel shape of the picture", shape.to_string())
            }
            Obstacle::PixelShape(_) => ("the pixel shape of the picture", elsewhere),
            Obstacle::ShapeInAPictureHeader => {
                return DecodeError::NotRead {
                    position,
                    reason:
                        "the picture size changes, and a picture states in its header that its \
                             pixels are not square. Players disagree on whether they follow that"
                            .to_owned(),
                };
            }
        };
        DecodeError::Differs {
            position,
            property,
            here: stored.to_string(),
            elsewhere,
        }
    }

    /// Fails when a picture is stored in colours that can't be measured among those of the others.
    fn check_colours(&mut self, facts: &FrameFacts) -> Result<(), DecodeError> {
        let fixed = &self.fixed;
        let colour = if facts.tags == fixed.tags && facts.height == fixed.first.height {
            self.colours.first()
        } else {
            self.colours_of(facts)?
        };
        self.colours.take(colour, self.here())
    }

    /// The colours of a picture whose tags or height differ from those of the first.
    fn colours_of(&self, facts: &FrameFacts) -> Result<ColourDescription, DecodeError> {
        // FFmpeg can give a frame the tags of another header, which only the check of the headers finds.
        // And a player can go on with the last tags stated where a picture states none, or drop them.
        let follows = |source: &Source| source.follows_the_colour_headers();
        let known = self.source.as_ref().is_some_and(follows)
            && facts.tags.state_the_properties_of(self.fixed.tags);
        if facts.tags != self.fixed.tags && !known {
            return Err(self.changed(
                "the colour tags",
                self.fixed.tags.to_string(),
                facts.tags.to_string(),
            ));
        }
        let medium = if self.info.animated_image {
            Medium::Image
        } else {
            Medium::Video
        };
        let (stated, tags) = match &self.source {
            Some(source) => {
                // After a seek the source no longer knows the set, so the one of the opening counts.
                let stated = stated_tags(source, self.info.avc_intra_set, facts, self.here())?;
                (
                    stated,
                    with_the_profiles(source, medium, stated, facts.png_gamma, self.here())?,
                )
            }
            None => (facts.tags, facts.tags),
        };
        let (mut colour, mut tagged) =
            colour::describe(self.fixed.plan.components(), tags, facts.height, medium)?;
        if let Some(source) = &self.source {
            agrees_with_the_container(source, stated, colour, self.here())?;
        }
        if let Some(gamma) = facts.png_gamma {
            colour::with_png_gamma(gamma, &mut colour, &mut tagged);
        }
        if let Some(transfer) = self.options.transfer {
            colour.transfer = transfer;
        }
        Ok(colour)
    }

    /// The parts of the video read so far that are stored in one colour description each. A video that
    /// keeps its colours has one.
    #[must_use]
    pub fn colour_parts(&self) -> &[ColourPart] {
        self.colours.parts()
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
        if let Some(time) = self
            .source
            .as_ref()
            .and_then(|source| source.asf_time(self.pass_frames))
        {
            return Ok(StoredTime {
                pts: Some(time),
                best_effort: None,
                duration: facts.duration,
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

    /// A picture as a frame of its own size, in the colours it is stored in.
    fn as_stored(
        &self,
        picture: &Picture,
        position: Position,
        timestamp: Timestamp,
    ) -> Result<(Frame, bool), DecodeError> {
        let facts = picture.facts();
        let colour = self.colours.current();
        let format = FrameFormat {
            width: facts.width,
            height: facts.height,
            colour,
            ..self.info.format
        };
        let reading = Reading {
            size: side_lengths(StoredSize::of(facts), position)?,
            grey_is_rgb: colour::grey_is_rgb(self.fixed.plan.components(), colour),
            backdrop: BackdropLevels::new(self.options.backdrop, colour.range, format.bit_depth),
        };
        let read = self.fixed.plan.read(picture, reading, &self.plane_pool)?;
        let frame = Frame::new(format, timestamp, read.pixels)
            .map_err(|error| DecodeError::Frame { position, error })?
            .returning_to(&self.plane_pool);
        Ok((frame, read.transparent))
    }

    /// The size a picture of the size `stored` gets, and that of the frames around it.
    fn size_among_the_frames(&self, stored: StoredSize) -> (PictureSize, PictureSize) {
        let frames = PictureSize {
            width: self.info.format.width,
            height: self.info.format.height,
        };
        let size = match (self.options.other_shapes, stored.square()) {
            (OtherShapes::Fitted, Some(size)) => size.fitted_into(frames),
            _ => frames,
        };
        (size, frames)
    }

    /// `frame`, a picture of the size `stored` or one of its fields, with the size and the colours that
    /// all frames have. A field comes here on its own, because repeating rows of a woven picture would
    /// give them to the other field. Why:
    /// `docs/adr/0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md`.
    pub(crate) fn as_the_frames(&self, frame: Frame, stored: StoredSize) -> Frame {
        let format = FrameFormat {
            field_order: frame.format().field_order,
            ..self.info.format
        };
        let frame = self.colours.as_the_frames(frame);
        let (size, frames) = self.size_among_the_frames(stored);
        let frame = if *frame.format() == format && size == frames {
            frame
        } else {
            Orientation::AS_STORED.show_square(&frame, (size.width, size.height))
        };
        if size == frames {
            frame
        } else {
            in_black(&frame, format)
        }
    }

    /// `picture` with a frame like all others.
    fn like_the_others(&self, picture: DecodedPicture) -> DecodedPicture {
        let (size, frames) = self.size_among_the_frames(picture.stored);
        let is_like_them = *picture.frame.format() == self.info.format && size == frames;
        let frame = self.as_the_frames(picture.frame, picture.stored);
        DecodedPicture {
            // Repeated rows and columns no longer say which field they are of.
            presentation_metadata: picture
                .presentation_metadata
                .map(|metadata| PictureMetadata {
                    known_row_parity: metadata.known_row_parity && is_like_them,
                    ..metadata
                }),
            frame,
            ..picture
        }
    }

    /// Notes a frame whose picture was stored in another size than the frames: whether its pixels were
    /// made square, and whether the picture was enlarged.
    fn note_enlarged(&mut self, facts: &FrameFacts, at: Timestamp) {
        let stored = StoredSize::of(facts);
        let frames = (self.info.format.width, self.info.format.height);
        if (stored.width, stored.height) == frames {
            return;
        }
        if let Some(size) = stored.square() {
            if (size.width, size.height) != (stored.width, stored.height)
                && self.notes.pixels_made_square.is_none()
            {
                self.notes.pixels_made_square = stored.pixel_shape;
            }
            if (size.width, size.height) == frames {
                return;
            }
        }
        let before = self.notes.enlarged_frames;
        self.notes.enlarged_frames = Some(EnlargedFrames {
            count: before.map_or(0, |before| before.count) + 1,
            first: before.map_or(at, |before| before.first),
            last: at,
        });
    }

    /// Turns a decoded picture into a frame [as it is stored](Self::as_stored). `None` means the picture
    /// starts after the end of the loop tail.
    fn frame(
        &mut self,
        picture: &Picture,
        discard: bool,
    ) -> Result<Option<DecodedPicture>, DecodeError> {
        self.check_or_grow(picture)?;
        let facts = picture.facts();
        let first = *self.first_cut_out_of.get_or_insert(facts.cut_out_of);
        self.notes.crop_changes |= facts.cut_out_of != first;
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
        self.colours.note(timestamp);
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
        let (frame, transparent) = self.as_stored(picture, position, timestamp)?;
        self.note_enlarged(facts, timestamp);
        self.notes.transparent_frames += u64::from(transparent);
        self.notes.frames_with_other_field_order +=
            u64::from(field_order(facts) != self.info.format.field_order);
        self.notes.field_order_unstated |= facts.field_order_unstated;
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
            stored: StoredSize::of(facts),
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
            &self.options,
        )?);
        self.pass_frames = 0;
        self.notes.repeated_passes += 1;
        Ok(true)
    }

    /// The sizes of the pictures, for [`Options::picture_size`], up to and with the first one shown at
    /// a time that is `past` the pictures of interest. Reads on from where the file is, and up to an
    /// error, which a second reading at the size found meets again. The size of a picture with more pixels
    /// than [`Options::most_pixels`] counts too.
    pub fn picture_sizes(mut self, past: impl Fn(Timestamp) -> bool) -> PictureSizes {
        let frames = self.frame_size();
        self.growing = Some(PictureSizes::of(frames.square().unwrap_or(PictureSize {
            width: frames.width,
            height: frames.height,
        })));
        // Every shape counts here, and none ends the search.
        self.options.other_shapes = OtherShapes::Fitted;
        loop {
            let before = self.decoded_pictures;
            let read = self.advance(true);
            if let Err(DecodeError::TooManyPixels { size }) = &read
                && let Some(sizes) = &mut self.growing
            {
                sizes.add(*size);
            }
            if let Some(sizes) = self.growing
                && (read.is_err()
                    || self.decoded_pictures == before
                    || self.last.is_some_and(&past))
            {
                return sizes;
            }
        }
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

    /// Whether a seek can pass over the header that states the size, the pixel shape or the crop of a picture.
    fn misses_a_size_after_a_seek(&self) -> bool {
        (self.options.picture_size.is_some() || self.options.sizes_change)
            && !matches!(self.info.codec.as_str(), "vp8" | "vp9")
    }

    fn seek_replay(&mut self, target: Timestamp, landing: Landing) -> Option<Frame> {
        // MP4/MOV indexes store DTS rather than PTS, so seeking to a presentation timestamp
        // near a keyframe with B-frame composition offset (`ctts > 0`) can land on that
        // keyframe whose first decoded presentation timestamp is past `target`. Backing off
        // by a few frames lands on the preceding keyframe.
        const BACKOFF_FRAMES: [i64; 5] = [0, 8, 64, 512, 4_096];

        if self.info.animated_image
            || self.options.colours.is_some()
            || self.misses_a_size_after_a_seek()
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
                    let held = self.as_the_frames(held.frame, held.stored);
                    self.first = Some(self.frame(&picture, false).ok()??);
                    return Some(held);
                }
                if pts == target.pts {
                    let picture = self.frame(&picture, false).ok()??;
                    return Some(self.as_the_frames(picture.frame, picture.stored));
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
        let picture = self.next_as_stored(|error, _| error)?;
        Some(picture.map(|picture| self.like_the_others(picture)))
    }

    /// Reads the next picture with a frame of its own size and colours, for
    /// [`Self::as_the_frames`].
    pub(crate) fn next_as_stored<E>(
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

    use super::{StoredSize, VideoFile, whole_frames};
    use crate::{Options, Rational};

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

    #[test]
    fn a_stored_size_counts_in_square_pixels() {
        let square = |width, height, numerator, denominator| {
            let size = StoredSize {
                width,
                height,
                pixel_shape: Some(Rational {
                    numerator,
                    denominator,
                }),
            };
            size.square().map(|size| (size.width, size.height))
        };
        assert_eq!(square(1440, 1080, 4, 3), Some((1920, 1080)));
        assert_eq!(square(1280, 720, 1, 1), Some((1280, 720)));
        assert_eq!(square(100, 100, 4, 1), Some((400, 100)));
        assert_eq!(square(100, 100, 5, 1), None);
    }

    /// The rows of an enlarged woven picture no longer say which field they are of.
    #[test]
    fn an_enlarged_picture_has_no_known_rows_of_its_fields() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/media/h264-interlaced-field-colours-shrink.ts"
        );
        let mut video = VideoFile::open_with_source_clock(path, &Options::default(), true)
            .expect("the video opens");
        let known: Vec<bool> = std::iter::from_fn(|| video.next_picture())
            .map(|picture| {
                let metadata = picture.expect("a picture").presentation_metadata;
                metadata.expect("a proven picture").known_row_parity
            })
            .collect();
        assert_eq!(known, [true, true, false, false]);
    }
}
