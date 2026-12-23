//! Decoding for seizurecheck: opens a video file or an animated image and yields the frames the
//! analysis core takes.
//!
//! [`VideoFile`] is the whole interface. Opening a file gives a [`VideoInfo`] with what the
//! container and the stream say, and iterating gives each frame as a
//! [`seizurecheck_core::frame::Frame`] with an exact integer timestamp and the colour description
//! the samples are stored with. The samples are the decoder's own: nothing here converts a
//! colour or changes a size.
//!
//! Decoding is done by FFmpeg, built without encoders and linked into the program. No type of
//! FFmpeg appears in this interface, and all the unsafe code that calls it is in one private
//! module. Why: `docs/adr/0073-decoding-is-an-iterator-of-frames-behind-one-type.md`.
//!
//! A file that cannot be decoded in full is an error, never a shorter video: a damaged packet,
//! a file that ends early, a picture the decoder had to patch, a pixel format or a colour tag
//! the analysis has no reading for. Every [`DecodeError`] means there is no verdict. The
//! reverse does not hold: a file that lost frames and is still well formed can decode without
//! an error, see `docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md`.
//!
//! The crate replaces FFmpeg's log callback for the whole process, so nothing is printed to
//! the standard error stream and an error FFmpeg only logs still ends the decoding.

mod alternative_transfer;
mod apng;
mod asf;
mod av1;
mod avi_indexes;
mod colour;
mod colour_descriptions;
mod composition_playlist;
mod display_order;
mod dolby_vision;
mod edit_list;
mod error;
mod ffi;
mod file_bytes;
mod flv_metadata;
mod frame_slots;
mod h264;
mod hevc;
mod info;
mod jpeg2000;
mod mjpeg;
mod mp4;
mod mpeg4;
mod mpeg_start_codes;
mod mpeg_video;
mod mxf;
mod orientation;
mod picture;
mod picture_metadata;
pub mod pixel_shape;
mod plays;
mod png;
mod presentation;
mod sequence_starts;
mod shown_delays;
mod stated_length;
mod stated_rates;
mod stream_start;
mod stuffing;
mod timing;
mod video_file;

pub use colour::ColourTags;
pub use composition_playlist::Package;
pub use error::{ColourProperty, DecodeError, Position, TimestampProblem};
pub use info::{
    Crop, DroppedPictures, EmptyFrameSlots, LeadingPictures, Notes, PlacedFrames, PlayCount,
    Rational, StartTimecode, TimecodeSource, UnstatedLength, VideoInfo, ZeroStuffing,
};
pub use orientation::{DisplayMatrix, Orientation};
pub use picture::Backdrop;
pub use picture_metadata::{DecodedPicture, FieldCondition, PictureFlags, PictureTiming, Unproved};
pub use presentation::{Presentation, PresentationDecodeError, PresentationState, PresentedVideo};
pub use video_file::{DEFAULT_LOOP_TAIL, Options, VideoFile};

/// The containers this crate opens, by FFmpeg's names for their readers. A file in any other
/// container is refused. Why:
/// `docs/adr/0079-only-listed-containers-are-opened.md`.
#[must_use]
pub fn containers() -> &'static [&'static str] {
    &ffi::CONTAINERS
}

/// The version of the FFmpeg libraries the program is linked with, for reports.
#[must_use]
pub fn ffmpeg_version() -> String {
    ffi::version()
}
