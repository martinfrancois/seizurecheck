//! Why a file could not be decoded.

use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use seizurecheck_core::frame::FrameError;

use crate::composition_playlist::Package;
use crate::picture_size::PictureSize;

/// Where in a file decoding stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// How many frames of the file were decoded before decoding stopped, which is also the
    /// number of the frame that was not decoded, counted from 0. A message counts from 1: it
    /// names the first frame "frame 1". In a repeated pass over a looping animated image the
    /// count starts again, so it is always a frame of the file.
    pub frame: u64,
    /// The byte offset of the last packet read from the file when decoding stopped, when the
    /// container knows it. A decoder can read a few packets ahead of the frame it hands out, so
    /// the damage is in this packet or in one read shortly before it.
    pub byte: Option<u64>,
}

impl fmt::Display for Position {
    /// Writes the frame counted from 1, as a reader counts: the first frame is frame 1.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "at frame {}", self.frame + 1)?;
        match self.byte {
            Some(byte) => write!(
                formatter,
                ", at or shortly before the packet at byte {byte}"
            ),
            None => Ok(()),
        }
    }
}

/// A colour property of a file, which says how its stored values relate to light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColourProperty {
    /// The red, green and blue the content is mastered in.
    Primaries,
    /// The curve between signal level and light.
    TransferFunction,
    /// How R'G'B' is stored.
    Matrix,
    /// Which code values stand for black and white.
    Range,
}

impl ColourProperty {
    /// The tags read by the matching functions in colour.rs.
    fn choices(self) -> &'static str {
        match self {
            Self::Primaries => "bt709, smpte170m, smpte240m, bt470bg, bt2020, smpte431 or smpte432",
            Self::TransferFunction => {
                "bt709, smpte170m, smpte240m, bt470bg, bt2020-10, bt2020-12, \
                bt470m, iec61966-2-1, smpte2084 or arib-std-b67"
            }
            Self::Matrix => "fcc, ycgco, bt709, bt470bg, smpte170m, bt2020nc or bt2020c",
            Self::Range => "limited or full range",
        }
    }
}

impl fmt::Display for ColourProperty {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Primaries => "primaries",
            Self::TransferFunction => "transfer function",
            Self::Matrix => "matrix",
            Self::Range => "range",
        })
    }
}

/// Why a timestamp could not be given to a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimestampProblem {
    /// The frame has no timestamp, and neither the frame before nor the stated frame rate gives
    /// a duration to estimate one from.
    CannotEstimate,
    /// The frame's time is not after the time of the frame before, and its decoding time does
    /// not place it one frame after that frame either.
    NotIncreasing {
        /// The time of the frame before, in ticks of the time base of the yielded frames.
        previous: i64,
        /// The time of this frame, in the same ticks.
        current: i64,
    },
    /// The frame before had a stored time that did not rise and was placed one frame after the
    /// frame before it by its decoding time, and this frame does not follow one frame later.
    NotOneFrameAfterAPlacedFrame {
        /// The time the frame before was placed at, in ticks of the time base of the yielded
        /// frames.
        placed: i64,
        /// The time of this frame, in the same ticks.
        current: i64,
    },
    /// The frame before had a stored time that did not rise and was placed one frame after the
    /// frame before it by its decoding time, and this frame has no timestamp of its own to
    /// confirm that place.
    NoTimestampAfterAPlacedFrame {
        /// The time the frame before was placed at, in ticks of the time base of the yielded
        /// frames.
        placed: i64,
    },
    /// The time does not fit a 64-bit tick count.
    OutOfRange,
    /// The file's time base is not a fraction above zero.
    InvalidTimeBase,
    /// A looping animated image has a last frame without a duration, so the time at which the
    /// loop starts again is unknown.
    LoopLengthUnknown,
    /// The delay an animated PNG or a GIF states for the frame does not give the time FFmpeg read
    /// for it, so the two do not count the same frames.
    DelayNotAsRead,
    /// A pass of the looping image is so short against the loop tail that the tail would take
    /// more passes than seizurecheck analyses, even with the delays a browser shows.
    PassTooShort,
}

impl fmt::Display for TimestampProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CannotEstimate => formatter.write_str(
                "the frame has no timestamp and the file gives no duration to estimate one from",
            ),
            Self::NotIncreasing { previous, current } => write!(
                formatter,
                "the frame's time of {current} ticks is not after the {previous} ticks of the \
                 frame before, and the file gives it no other time one frame after that frame, \
                 so when the frame is shown is unclear"
            ),
            Self::NotOneFrameAfterAPlacedFrame { placed, current } => write!(
                formatter,
                "the frame before had a time that did not rise and was placed at {placed} ticks \
                 by its decoding time, and this frame's time of {current} ticks is not one frame \
                 after that, so when the frames are shown is unclear"
            ),
            Self::NoTimestampAfterAPlacedFrame { placed } => write!(
                formatter,
                "the frame before had a time that did not rise and was placed at {placed} ticks \
                 by its decoding time, and this frame has no timestamp of its own to confirm \
                 that, so when the frames are shown is unclear"
            ),
            Self::OutOfRange => formatter.write_str("the frame's time does not fit 64 bits"),
            Self::InvalidTimeBase => {
                formatter.write_str("the file's time base is not a fraction above zero")
            }
            Self::LoopLengthUnknown => formatter.write_str(
                "the last frame of the looping image has no duration, so the loop has no length",
            ),
            Self::DelayNotAsRead => formatter.write_str(
                "the frame's delay in the file does not match the time FFmpeg read for the frame",
            ),
            Self::PassTooShort => write!(
                formatter,
                "the frame delays of the looping image are so short against its loop tail that \
                 the tail would take more than {} passes",
                crate::video_file::MOST_PASSES
            ),
        }
    }
}

/// Why a file was not decoded, or why decoding stopped.
///
/// Every variant means the same thing for a caller that gives a verdict: the file was not
/// analysed in full, so there is no verdict. Only after [`LargerPicture`](Self::LargerPicture) and
/// [`ShapeChanges`](Self::ShapeChanges) can the caller read the file again and get one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DecodeError {
    /// The file could not be opened or is not a container this crate reads.
    Open {
        /// The path that was asked for.
        path: PathBuf,
        /// What went wrong, in the words of the operating system or of FFmpeg.
        message: String,
    },
    /// The file is the composition playlist of a package, which names the files that hold the
    /// video.
    CompositionPlaylist {
        /// The kind of package.
        package: Package,
    },
    /// The reader identified the container but failed while opening the video stream.
    OpenStep {
        /// The path that was asked for.
        path: PathBuf,
        /// What the reader was trying to do.
        operation: String,
        /// What FFmpeg reported.
        message: String,
    },
    /// The file has no video to analyse.
    NoVideoStream {
        /// What the file has instead.
        reason: String,
    },
    /// The build has no decoder for the video's codec.
    UnsupportedCodec {
        /// FFmpeg's name for the codec.
        codec: String,
    },
    /// The decoder produces a pixel format the analysis core has no frame for.
    UnsupportedPixelFormat {
        /// FFmpeg's name for the pixel format.
        format: String,
        /// What about the format has no place in a frame.
        reason: &'static str,
    },
    /// The file states a colour property the analysis core has no description for.
    UnsupportedColour {
        /// Which property.
        property: ColourProperty,
        /// FFmpeg's name for the stated value.
        tag: String,
    },
    /// Matrix 10 needs a reconstruction curve not supplied by this transfer tag.
    UnsupportedConstantLuminanceTransfer {
        /// The stated transfer tag, or that it was absent.
        tag: String,
    },
    /// The file is damaged or cut short, or the decoder had to make up part of a picture.
    Damaged {
        /// Where decoding stopped.
        position: Position,
        /// What FFmpeg reported.
        message: String,
    },
    /// The video's layout or reconstruction arithmetic is not supported by this crate, so
    /// nothing shows that FFmpeg decodes the pictures correctly. The file need not be damaged.
    NotRead {
        /// Where reading stopped.
        position: Position,
        /// What the video has that is not read.
        reason: String,
    },
    /// The system failed to read the file or had no memory left. That says nothing about the file,
    /// so another run can succeed.
    Interrupted {
        /// What failed, in the words of the operating system or of FFmpeg.
        message: String,
    },
    /// A picture has more pixels than [`Options::most_pixels`](crate::Options::most_pixels) allows. That
    /// says nothing about the file, so opening it with a higher limit can succeed.
    TooManyPixels {
        /// The size the picture is coded in.
        size: PictureSize,
    },
    /// A picture of another stream than the video has more than four times those pixels. FFmpeg decodes the
    /// first pictures of every stream before the video can be read.
    TooManyPixelsBeside {
        /// The size the picture is coded in.
        size: PictureSize,
    },
    /// A property that must hold for the whole video changed between two frames.
    Changed {
        /// Where the change is.
        position: Position,
        /// Which property changed.
        property: &'static str,
        /// Its value in the frames before.
        from: String,
        /// Its value in this frame.
        to: String,
    },
    /// A property that must hold for the whole video differs between two pictures, which need not
    /// follow each other.
    Differs {
        /// Where one of them is.
        position: Position,
        /// Which property differs.
        property: &'static str,
        /// Its value in that picture.
        here: String,
        /// Its value in the other one, which can be the largest picture of the video.
        elsewhere: String,
    },
    /// A picture has another shape than the others. Reading the file again with
    /// [`Options::other_shapes`](crate::Options::other_shapes) and
    /// [`Options::picture_size`](crate::Options::picture_size) puts every picture in frames of one shape.
    ShapeChanges {
        /// Where one of them is.
        position: Position,
        /// The size of that picture.
        here: String,
        /// The size of the other one, or of the frames.
        elsewhere: String,
    },
    /// A picture of the same shape as the frames has another size, and the frames are smaller or their
    /// pixels are not square. Reading the file again with this size in
    /// [`Options::picture_size`](crate::Options::picture_size) enlarges each picture to it.
    LargerPicture {
        /// Where the picture is.
        position: Position,
        /// The size of the larger picture, in square pixels.
        size: PictureSize,
    },
    /// A frame could not be given a timestamp.
    Timestamp {
        /// Which frame.
        position: Position,
        /// What is wrong with its time.
        problem: TimestampProblem,
    },
    /// The stream stores no frame times and its headers state no frame rate, so nothing says
    /// when its frames are shown.
    NoFrameRate,
    /// The analysis core refused a decoded frame.
    Frame {
        /// Which frame.
        position: Position,
        /// The core's reason.
        error: FrameError,
    },
}

impl DecodeError {
    /// Whether the error is about what is in the file, so that decoding it again fails the same way
    /// on every machine. `false` when the system stopped the run, which says nothing about the file.
    ///
    /// The match names every variant, so a new one does not compile until it is sorted here. Why:
    /// `docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md`.
    #[must_use]
    pub fn is_about_the_content(&self) -> bool {
        match self {
            Self::Open { .. }
            | Self::CompositionPlaylist { .. }
            | Self::OpenStep { .. }
            | Self::NoVideoStream { .. }
            | Self::UnsupportedCodec { .. }
            | Self::UnsupportedPixelFormat { .. }
            | Self::UnsupportedColour { .. }
            | Self::UnsupportedConstantLuminanceTransfer { .. }
            | Self::Damaged { .. }
            | Self::NotRead { .. }
            | Self::Changed { .. }
            | Self::Differs { .. }
            | Self::LargerPicture { .. }
            | Self::ShapeChanges { .. }
            | Self::Timestamp { .. }
            | Self::NoFrameRate
            | Self::Frame { .. } => true,
            Self::Interrupted { .. }
            | Self::TooManyPixels { .. }
            | Self::TooManyPixelsBeside { .. } => false,
        }
    }
}

/// What to do with an elementary stream whose headers state no frame rate for some of its frames.
pub(crate) const PUT_IT_IN_A_CONTAINER: &str = "Put the stream in a container that stores the \
     times, at the rate it was made at, and check that file: for example `mkvmerge -o checked.mkv \
     --default-duration 0:30fps <stream>` for 30 frames per second";

/// A stream-copy cut is one possible source of ambiguous frame times.
pub(crate) const STREAM_COPY_HINT: &str = "Frame times like these often come from a cut made with \
    stream copy (`ffmpeg -c copy`). Check a time range of the original file, or cut it again and \
    re-encode the video";

/// Add context at the point of display. Callers that inspect the original diagnostic
/// still get the same message and position.
fn explain(formatter: &mut fmt::Formatter<'_>, reason: Option<&str>, message: &str) -> fmt::Result {
    if let Some(reason) = reason {
        write!(formatter, "{reason}. ")?;
    }
    formatter.write_str(message)
}

fn opening_reason(message: &str) -> Option<&'static str> {
    match message {
        "Invalid data found when processing input" => Some(
            "no readable video header. Check that this is a complete video in a supported format",
        ),
        _ if message.contains(": moov atom not found") => {
            Some("the reader found no MP4 header describing the tracks")
        }
        _ if message.contains(": Format not on whitelist ") => {
            Some("seizurecheck does not read this file format")
        }
        _ => None,
    }
}

fn damage_reason(message: &str) -> Option<&'static str> {
    // One damaged picture can produce several diagnostics. Show one reason and
    // keep every diagnostic in its original order.
    let mut lines = message.split("; ");
    if lines
        .clone()
        .any(|line| line.starts_with("flv: Missing AMF_END_OF_OBJECT "))
    {
        return Some("the FLV metadata has no end marker");
    }
    lines.find_map(diagnostic_reason)
}

fn diagnostic_reason(message: &str) -> Option<&'static str> {
    match message {
        "nut: read_timestamp failed." => Some("the reader cannot find the time of a NUT packet"),
        "the container marks the packet as corrupt" => {
            Some("part of a packet is missing or damaged")
        }
        "Invalid data found when processing input" | "Generic error in an external library" => {
            Some("the decoder cannot read the data for this frame")
        }
        _ if message.starts_with("Truncating packet of size ") => {
            Some("the file ends inside a packet")
        }
        _ if message.starts_with("matroska,webm: Invalid track number ") => {
            Some("the file refers to a track it does not contain")
        }
        _ if message.starts_with("gif: LZW decode failed") => {
            Some("the compressed GIF picture is cut or damaged")
        }
        _ if message.starts_with("webp_anim: invalid symbol ") => {
            Some("the compressed WebP picture is damaged")
        }
        _ if message.starts_with("ffv1: slice CRC mismatch") => {
            Some("part of the picture fails its checksum")
        }
        _ if message.starts_with("apng: CRC mismatch in chunk") => {
            Some("a block of PNG data fails its checksum")
        }
        _ if message.starts_with("flv: Keyframe index parsing failed") => {
            Some("the reader cannot read the index of keyframes in the FLV metadata")
        }
        _ if message.starts_with("flv: AMF_DATA_TYPE_STRING parsing failed") => {
            Some("the reader cannot read a string in the FLV metadata")
        }
        _ if message.starts_with("h264: non-existing PPS ") => {
            Some("the H.264 picture refers to missing decoder settings")
        }
        _ if message.starts_with("h264: error while decoding MB ") => {
            Some("part of the H.264 picture is cut or damaged")
        }
        _ if message.starts_with("h264: Invalid NAL unit size") => {
            Some("a block of H.264 video has an invalid length")
        }
        _ if message.starts_with("h264: data partitioning is not implemented") => {
            Some("the decoder does not support the way this H.264 picture is split")
        }
        _ if message.starts_with("mpeg1video: ") || message.starts_with("mpeg2video: ") => {
            if message.contains(": ac-tex damaged ") || message.contains(": invalid cbp ") {
                Some("the coded MPEG picture is cut or damaged")
            } else {
                Some("the decoder cannot read the MPEG picture")
            }
        }
        _ => None,
    }
}

fn explain_damage(
    formatter: &mut fmt::Formatter<'_>,
    position: &Position,
    message: &str,
) -> fmt::Result {
    write!(formatter, "the file is damaged {position}: ")?;
    // Before the first packet, the NUT reader calls find_duration
    // when find_and_decode_index cannot read the final index. A
    // later seek uses the same timestamp reader (ADR 0234).
    if position.frame == 0
        && position.byte.is_none()
        && message
            .split("; ")
            .any(|line| line == "nut: read_timestamp failed.")
    {
        return write!(
            formatter,
            "the final NUT index is missing or unreadable. This happens both when a \
             recording ends early and when it was written without an index. \
             FFmpeg reported: {message}"
        );
    }
    explain(formatter, damage_reason(message), message)
}

/// Writes why a colour property of the video cannot be read, and what to do about it.
fn explain_colour(
    formatter: &mut fmt::Formatter<'_>,
    property: ColourProperty,
    tag: &str,
) -> fmt::Result {
    if property == ColourProperty::Primaries
        && let Some(matrix) = tag.strip_prefix("not stated for the ")
    {
        return write!(
            formatter,
            "the {matrix} does not identify the colour primaries. \
            Export the video with its actual primaries stated"
        );
    }
    write!(
        formatter,
        "unsupported {property} {tag}. Export the video with a matching \
        colour conversion and tag. For this property seizurecheck reads {}",
        property.choices()
    )
}

impl fmt::Display for DecodeError {
    #[expect(
        clippy::too_many_lines,
        reason = "one sentence for each kind of error, kept in one place"
    )]
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // Who prints the error names the file, so the path is not written a second time.
            Self::Open { message, .. } => {
                formatter.write_str("cannot open the file: ")?;
                explain(formatter, opening_reason(message), message)
            }
            Self::OpenStep {
                operation, message, ..
            } => {
                write!(
                    formatter,
                    "cannot open the file: cannot {operation}. {message}"
                )
            }
            Self::CompositionPlaylist { package } => write!(
                formatter,
                "no video to analyse: the file is the composition playlist of {package}"
            ),
            Self::NoVideoStream { reason } => write!(formatter, "no video to analyse: {reason}"),
            Self::UnsupportedCodec { codec } => {
                write!(formatter, "no decoder for the codec {codec}")
            }
            Self::UnsupportedPixelFormat { format, reason } => {
                write!(
                    formatter,
                    "unsupported pixel format {format}: it has {reason}"
                )
            }
            Self::UnsupportedConstantLuminanceTransfer { tag } => write!(
                formatter,
                "cannot decode constant-luminance transfer \"{tag}\": expected bt709, smpte170m, bt2020-10 or bt2020-12"
            ),
            Self::UnsupportedColour { property, tag } => explain_colour(formatter, *property, tag),
            Self::Damaged { position, message } => explain_damage(formatter, position, message),
            Self::Interrupted { message } => formatter.write_str(message),
            Self::TooManyPixels { size } => write!(
                formatter,
                "a picture of the video has {size} pixels, which is more than the memory allows to decode"
            ),
            Self::TooManyPixelsBeside { size } => write!(
                formatter,
                "a picture beside the video, such as cover art, has {size} pixels, which is more than the \
                 memory allows to decode"
            ),
            Self::NotRead { position, reason }
                if reason == "Not yet implemented in FFmpeg, patches welcome" =>
            {
                write!(
                    formatter,
                    "the video uses a feature the decoder does not support {position}. \
                     Export the video with a different codec. {reason}"
                )
            }
            Self::NotRead { position, reason } => write!(
                formatter,
                "seizurecheck does not read the layout of the video {position}: {reason}"
            ),
            Self::LargerPicture { position, size } => write!(
                formatter,
                "the picture size changes {position}, so the file has to be read again at a size of {size}"
            ),
            Self::ShapeChanges {
                position,
                here,
                elsewhere,
            } => write!(
                formatter,
                "the shape of the picture changes within the video: it is {elsewhere} in one picture and \
                 {here} {position}"
            ),
            Self::Differs {
                position,
                property,
                here,
                elsewhere,
            } => write!(
                formatter,
                "{property} changes within the video: it is {elsewhere} in one picture and {here} {position}"
            ),
            Self::Changed {
                position,
                property,
                from,
                to,
            } => {
                let verb = if *property == "the colour tags" {
                    "change"
                } else {
                    "changes"
                };
                write!(
                    formatter,
                    "{property} {verb} from {from} to {to} {position}"
                )
            }
            Self::Timestamp { position, problem } => {
                write!(formatter, "{problem} {position}")?;
                if matches!(problem, TimestampProblem::NotIncreasing { .. })
                    || matches!(problem, TimestampProblem::NotOneFrameAfterAPlacedFrame { placed, current } if current <= placed)
                {
                    write!(formatter, ". {STREAM_COPY_HINT}")?;
                }
                Ok(())
            }
            Self::Frame { position, .. } => {
                write!(formatter, "the analysis can't take the picture {position}")
            }
            Self::NoFrameRate => write!(
                formatter,
                "the stream stores no frame times and its headers state no frame rate, so \
                 nothing says when its frames are shown. {PUT_IT_IN_A_CONTAINER}"
            ),
        }
    }
}

impl Error for DecodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Frame { error, .. } => Some(error),
            _ => None,
        }
    }
}
