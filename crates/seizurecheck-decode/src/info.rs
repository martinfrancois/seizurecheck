//! What a file says about itself, for the report.

use std::num::NonZeroU32;
use std::time::Duration;

use seizurecheck_core::colour::Transfer;
use seizurecheck_core::frame::{FieldOrder, FrameFormat, TimeBase, Timestamp};

use crate::colour::ColourTags;
use crate::orientation::DisplayMatrix;

/// A crop of the stored picture, in pixels off each edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crop {
    /// Rows off the top.
    pub top: u32,
    /// Rows off the bottom.
    pub bottom: u32,
    /// Columns off the left.
    pub left: u32,
    /// Columns off the right.
    pub right: u32,
}

/// A fraction of two whole numbers above zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rational {
    /// The number above the line.
    pub numerator: u32,
    /// The number below the line.
    pub denominator: u32,
}

impl Rational {
    /// The fraction, when both numbers are above zero. FFmpeg writes a value it does not know
    /// as a fraction with a zero.
    pub(crate) fn new((numerator, denominator): (i32, i32)) -> Option<Self> {
        Some(Self {
            numerator: u32::try_from(numerator).ok().filter(|&number| number > 0)?,
            denominator: u32::try_from(denominator)
                .ok()
                .filter(|&number| number > 0)?,
        })
    }
}

/// The sequence parameter set that FFmpeg decodes the first picture of an AVC-Intra stream with,
/// where it states the full range. Such sets do so although the picture has the narrow range, so
/// [`VideoInfo::tagged`] holds the range the container states, and the frames have the narrow
/// range where it states none. Why:
/// `docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AvcIntraSet {
    /// FFmpeg supplies the set, because the stream carries none. Its BT.709 says nothing about
    /// the file either, so [`VideoInfo::tagged`] holds what the container states alone.
    SuppliedByFfmpeg,
    /// The stream carries the set. The primaries, the transfer function and the matrix it states
    /// count.
    OfTheStream,
}

/// What the container, the video stream and the first decoded frame say about a video.
///
/// Only [`Self::format`], [`Self::time_base`] and [`Self::shown_size`] describe the frames: the
/// format those [`VideoFile`](crate::VideoFile) yields as stored, the time base their timestamps,
/// and the shown size the frames the analysis gets. The rest is for the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoInfo {
    /// FFmpeg's name for the container format, for example `matroska,webm`.
    pub container: String,
    /// FFmpeg's name for the codec, for example `h264`.
    pub codec: String,
    /// FFmpeg's name for the pixel format the decoder produces, for example `yuv420p10le`.
    pub pixel_format: String,
    /// The index of the decoded video stream in the file.
    pub stream: usize,
    /// How many video streams the file has. Pictures attached to the file, such as cover art,
    /// do not count.
    pub video_streams: usize,
    /// The size, bit depth, colour description and field order every stored frame has.
    pub format: FrameFormat,
    /// Which parts of the colour description the file states. The others were filled in by the
    /// rule for files without colour tags, which a report lists as an interpretation.
    pub tagged: ColourTags,
    /// For a PNG that states a gamma, which its frames are given as [`Transfer::PngGamma`]: the
    /// transfer function FFmpeg's tag names for that value, a display gamma of 2.2 or 2.8 for
    /// two narrow ranges of values, which a player that goes by FFmpeg's tags shows. `None` for
    /// every other value and every other file.
    pub png_gamma_tag: Option<Transfer>,
    /// The sequence parameter set of an AVC-Intra stream whose full range the frames do not
    /// have here. `None` for every other video, and for AVC-Intra whose set states the narrow
    /// range or none.
    pub avc_intra_set: Option<AvcIntraSet>,
    /// The time base of the timestamps of the yielded frames. It is finer than the container's
    /// when the container cannot hold the exact frame times.
    pub time_base: TimeBase,
    /// The frames per second the file states, when it states a rate. A file with a variable
    /// frame rate states an average.
    pub frame_rate: Option<Rational>,
    /// The duration the container states. The analysis does not use it.
    pub duration: Option<Duration>,
    /// The number of frames the container states for the stream, when it states one.
    pub frame_count: Option<u64>,
    /// Whether the stream's parameters say its frames are interlaced, when they say anything.
    /// The field order of [`Self::format`] is the one of the first decoded frame. Where
    /// [`Notes::field_order_unstated`] is set, nothing in the file states which field that frame shows first.
    pub stated_field_order: Option<FieldOrder>,
    /// The width of a pixel over its height, when the file states a shape, as FFmpeg's player
    /// reads it: the shape the container states, or else the one of the first decoded frame.
    /// [`VideoFile`](crate::VideoFile) hands out the stored pixels, and
    /// [`PresentedVideo`](crate::PresentedVideo) repeats whole columns or rows to make them
    /// square. `None` where only the header of a picture format states the shape, see
    /// [`Self::pixel_shape_in_a_picture_header`].
    pub sample_aspect_ratio: Option<Rational>,
    /// Whether the first picture's header states pixels that are not square, and the container
    /// states no shape, in a picture format whose stated shape web browsers ignore: the pHYs
    /// chunk of a PNG or an APNG, the density of a JPEG or the aspect byte of a GIF. The ffmpeg
    /// program stretches such a picture, and reads a PNG's or a JPEG's shape the other way round
    /// from its specification, so the picture as shown is unclear, and its pixels are left
    /// square.
    pub pixel_shape_in_a_picture_header: bool,
    /// How the file asks a player to turn or mirror the picture, when it asks for more than
    /// showing it as stored: the container's display matrix, or else the turn FFmpeg gives the
    /// first picture, such as one an H.264 or HEVC stream states in a display orientation
    /// message. [`VideoFile`](crate::VideoFile) hands out the frames as stored, and
    /// [`PresentedVideo`](crate::PresentedVideo) turns and mirrors them as a player does.
    pub display_matrix: Option<DisplayMatrix>,
    /// The crop the container asks a player to make, when it states one: a Matroska file's
    /// `PixelCrop` elements or an MP4 file's clean aperture. The frames are not cropped.
    pub container_crop: Option<Crop>,
    /// Whether the file is an animated image, which a viewer sees in a loop.
    pub animated_image: bool,
    /// How often a file that FFmpeg opens as a GIF, an APNG or an animated WebP states that it
    /// plays, also when it holds a single frame. `None` for any other file, and for an APNG or
    /// WebP whose chunks state no count. The decoder loops every animated image all the same.
    pub play_count: Option<PlayCount>,
    /// The timecode the file states for its first frame, and where it states it, when it
    /// states one.
    pub start_timecode: Option<StartTimecode>,
}

/// The timecode a file states for its first frame. Why seizurecheck reads it and from where:
/// `docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartTimecode {
    /// The timecode as FFmpeg writes it: hours, minutes, seconds and frames, such as
    /// `10:00:00:00`, with `;` or `.` before the frames for drop frame, such as `00:59:59;28`.
    /// Where pictures before the first frame were left out, it is the container's timecode
    /// counted on by them.
    pub text: String,
    /// Where the file states it.
    pub source: TimecodeSource,
}

/// Where a file states its start timecode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimecodeSource {
    /// The container: a tag of the video stream or of the file, such as the timecode of an MXF
    /// material package, or a timecode track, such as a MOV `tmcd` track.
    Container,
    /// The video stream: the decoder read it from the first frame, such as from the group of
    /// pictures header of MPEG-2 video.
    Stream,
}

impl VideoInfo {
    /// The width and the height of the frames [`PresentedVideo`](crate::PresentedVideo) yields
    /// in the stored-picture presentation: [`Self::format`] with its pixels made square and then
    /// turned as the display matrix asks.
    #[must_use]
    pub fn shown_size(&self) -> (u32, u32) {
        let (width, height) = crate::pixel_shape::square_size(
            self.sample_aspect_ratio,
            self.format.width,
            self.format.height,
        );
        match self.display_matrix {
            Some(DisplayMatrix::Orientation(orientation)) if orientation.transposed => {
                (height, width)
            }
            Some(_) | None => (width, height),
        }
    }
}

/// How often an animated image states that it plays, counted as a browser counts the plays of
/// one page load. Why the count does not shorten the loop:
/// `docs/adr/0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayCount {
    /// The file states that it plays for ever.
    Forever,
    /// The file states that it plays this many times, the first one included.
    Times(NonZeroU32),
}

/// The frames whose stored time was not after the time of the frame before and that the decoding
/// times FFmpeg gives put one frame after the frame before. Why:
/// `docs/adr/0171-a-repeated-frame-time-shown-for-less-than-one-frame-is-placed-one-frame-on.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedFrames {
    /// How many frames were placed.
    pub count: u64,
    /// The time of the first placed frame.
    pub first: Timestamp,
    /// The time of the last placed frame.
    pub last: Timestamp,
}

/// The zero bytes after the last slice of MPEG-1 and MPEG-2 pictures that were read as stuffing,
/// because the pictures around them are numbered without a gap. Only runs long enough to stand
/// where an element of the stream was are counted. Why:
/// `docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZeroStuffing {
    /// How many pictures had such zero bytes after their last slice.
    pub pictures: u64,
    /// Where the packet of the first of them starts in the file, when the container says.
    pub first_byte: Option<u64>,
}

/// The slots of the stream's frame rate that hold no frame, although the frames before and
/// after sit on its grid. A frame that no other frame depends on can be missing there without an
/// error, or the frame before can be shown for longer. Why:
/// `docs/adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md`, as narrowed by
/// `docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmptyFrameSlots {
    /// How many slots hold no frame.
    pub count: u64,
    /// The frame rate whose grid the frames sit on: FFmpeg's `r_frame_rate` of the stream, the
    /// rate the headers of an elementary stream state, or the rate the codec states where FFmpeg's
    /// reader approximates it.
    pub frame_rate: Rational,
    /// Where the first empty slot starts.
    pub first: Timestamp,
    /// Where the last empty slot starts.
    pub last: Timestamp,
}

/// The pictures FFmpeg dropped without a message where a coded video sequence starts inside an
/// HEVC or VVC stream, as where a file joins two recordings: leading pictures that can predict from
/// pictures before that place, and pictures that still waited to be shown when it came. Of a VVC
/// stream, every other picture FFmpeg never returned counts too, also one that the stream marks as
/// not to be shown. Why:
/// `docs/adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md` and
/// `docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DroppedPictures {
    /// How many pictures.
    pub count: u64,
    /// At how many places.
    pub places: u64,
    /// The time of the first frame after the first of these places, or of the last frame where
    /// none comes after it.
    pub first: Timestamp,
    /// The same for the last of these places.
    pub last: Timestamp,
}

/// The frames of a video whose picture size changes that were enlarged to the size of the others. Why:
/// `docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnlargedFrames {
    /// How many frames.
    pub count: u64,
    /// The time of the first of them.
    pub first: Timestamp,
    /// The time of the last.
    pub last: Timestamp,
}

/// What the end of a file shows when the decoder has no verified total length or frame count
/// for the selected video stream. The decoder notes it for elementary streams, MPEG transport
/// or program streams, raw DV, AVI, IVF, FLV, ASF and animated WebP written without a length, and
/// fragmented MP4.
/// A cut at a frame boundary can leave a file that reads as a complete, shorter video. Why:
/// `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`,
/// `docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md`,
/// and `docs/adr/0236-fragmented-mp4-box-sizes-show-cuts.md`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnstatedLength {
    /// How many pictures are missing from a hole in the order the pictures are shown in, near
    /// the end of an H.264, HEVC, MPEG-1 or MPEG-2 video stream that was decoded to its end: the
    /// stream was cut after a picture coded ahead of pictures shown before it. `None` when the
    /// order shows no such hole, cannot tell, or the decoding did not reach the end.
    pub missing_at_the_end: Option<u64>,
}

/// How many pictures at the start of an H.264, HEVC or VVC video FFmpeg left out, because they may
/// depend on pictures before its first random access picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeadingPictures {
    /// This many that are shown before that picture and come after it in the file, from where each
    /// picture is shown.
    Counted(u64),
    /// This many before the recovery point of a VVC video that starts at a gradual decoding refresh
    /// picture, which can be the first of them.
    BeforeTheRecoveryPoint(u64),
    /// Possibly some, of a number seizurecheck cannot count: it does not read where one of the
    /// pictures is shown, or one comes after a picture shown later.
    Uncounted,
}

/// What the decoder had to decide while it read the frames. A report lists each count above
/// zero, because each stands for a reading the file did not spell out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// Frames that had no timestamp and got the end of the frame before as their time.
    pub estimated_timestamps: u64,
    /// The placed frames, when there are any.
    pub placed_frames: Option<PlacedFrames>,
    /// Frames with pixels that were not opaque and were put on the backdrop.
    pub transparent_frames: u64,
    /// Frames whose field order differs from the one in [`VideoInfo::format`], as happens in a
    /// video that mixes interlaced and progressive material.
    pub frames_with_other_field_order: u64,
    /// How often the frames of a looping animated image were decoded again after the first
    /// pass.
    pub repeated_passes: u64,
    /// Where the first pass of a looping animated image ends and the second starts, once the
    /// first pass was read. Every pass is as long as the first.
    pub first_pass_end: Option<Timestamp>,
    /// Packets of a Theora video that held no data and were left out. Theora stores a frame
    /// that repeats the one before this way, so the frame before stays on screen until the
    /// time of the next frame. In any other codec such a packet is an error.
    pub packets_without_data: u64,
    /// Frames of an animated PNG whose delay FFmpeg rounds to 1/100,000 s and that keep that
    /// rounded time, because no time base that fits 32 bits holds every delay of the file. Why:
    /// `docs/adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md`.
    pub rounded_frame_delays: u64,
    /// Frames of the first pass of an animated image whose stated delay was 0 or short enough
    /// that a browser shows them for 100 ms, and that the analysis got for 100 ms too. Why:
    /// `docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.
    /// A GIF image without a graphic control extension counts too, as browsers read its delay as
    /// 0. Why: `docs/adr/0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md`.
    pub lengthened_frame_delays: u64,
    /// The pictures whose zero bytes after the last slice were read as stuffing, when there
    /// were any.
    pub zero_stuffing: Option<ZeroStuffing>,
    /// Packets at the start of an MPEG-1 or MPEG-2 video that were left out because the stream
    /// starts inside a sequence, as a recording cut out of a longer stream does: every packet
    /// before the first that holds a sequence header. Why:
    /// `docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.
    pub packets_before_the_first_sequence_header: u64,
    /// B pictures at the start of an MPEG-1 or MPEG-2 video that FFmpeg left out: they come
    /// before the second I or P picture of the stream in a group not marked `closed_gop`, so
    /// they predict from a picture before the first that was decoded.
    pub b_pictures_without_a_forward_reference: u64,
    /// Whether the last picture of an MPEG-2 video stops before its last macroblock row, as in
    /// a recording that stops inside a picture, and was left out.
    pub last_picture_cut_short: bool,
    /// Packets at the start of an H.264 or HEVC video that were left out because the stream
    /// starts inside a longer stream, as a recording cut out of a broadcast does: every packet
    /// from the first picture up to the first random access picture. Why:
    /// `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
    pub packets_before_the_first_random_access_picture: u64,
    /// The pictures at the start of an H.264, HEVC or VVC video that FFmpeg left out, `None` when there
    /// were none.
    pub leading_pictures_left_out: Option<LeadingPictures>,
    /// How long the start of the video that was left out lasts: from the earliest time a packet
    /// up to the first frame states to the first frame. `None` when nothing was left out there,
    /// and when the file does not say, as a stream without times and a track with an edit list
    /// do not.
    pub start_left_out_length: Option<Timestamp>,
    /// The frames whose picture was stored in another size than [`VideoInfo::format`] and enlarged to
    /// it, when there are any.
    pub enlarged_frames: Option<EnlargedFrames>,
    /// The first pixel shape whose pixels the decoder made square, because the picture size of the
    /// video changes. The pixels of all frames are square then.
    pub pixels_made_square: Option<Rational>,
    /// Whether the stream cut a frame read so far out of a picture of another size than it did the first frame,
    /// or at another place.
    pub crop_changes: bool,
    /// Whether an interlaced frame read so far says no more than that it holds two fields, and the container
    /// does not say either which of them is shown first.
    pub field_order_unstated: bool,
    /// The slots of the frame rate that hold no frame, when the frames of a video file sit on
    /// the grid of its rate and leave some empty. Animated images are not looked at: their
    /// frames last as long as each states.
    pub empty_frame_slots: Option<EmptyFrameSlots>,
    /// The pictures FFmpeg dropped after the start of an HEVC or VVC video. Those at the start are
    /// [`Self::leading_pictures_left_out`].
    pub dropped_pictures: Option<DroppedPictures>,
    /// The frame rate on whose grid every frame read so far sits: the grid of
    /// [`EmptyFrameSlots`], else the rate the file states ([`VideoInfo::frame_rate`]), where frames sit on
    /// the grid as [`EmptyFrameSlots`] counts them, a lost frame allowed. `None` for an animated
    /// image, whose frames last as long as each states, and for frames that leave the grid of
    /// both rates. Why:
    /// `docs/adr/0430-the-report-states-the-frame-count-frame-rate-scan-codec-and-container.md`.
    pub frame_rate_held: Option<Rational>,
    /// What the end of a file shows when the selected video stream has no verified length.
    /// See [`UnstatedLength`] for the formats that get the note.
    pub unstated_length: Option<UnstatedLength>,
}

impl Notes {
    /// Whether packets or pictures at the start of the video were left out for certain, because they
    /// predict from pictures the file does not hold.
    #[must_use]
    pub fn start_left_out(&self) -> bool {
        let leading = match self.leading_pictures_left_out {
            Some(
                LeadingPictures::Counted(pictures)
                | LeadingPictures::BeforeTheRecoveryPoint(pictures),
            ) => pictures > 0,
            // The packets state a time before that of the first frame.
            Some(LeadingPictures::Uncounted) => self.start_left_out_length.is_some(),
            None => false,
        };
        self.packets_before_the_first_sequence_header > 0
            || self.b_pictures_without_a_forward_reference > 0
            || self.packets_before_the_first_random_access_picture > 0
            || leading
    }

    /// Whether pictures at the start may have been left out, which seizurecheck cannot tell.
    #[must_use]
    pub fn start_possibly_left_out(&self) -> bool {
        self.leading_pictures_left_out == Some(LeadingPictures::Uncounted) && !self.start_left_out()
    }
}
