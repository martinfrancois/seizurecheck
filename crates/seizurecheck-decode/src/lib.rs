//! Decoding for seizurecheck: opens a video file or an animated image and yields the frames the
//! analysis core takes.
//!
//! [`VideoFile`] is the whole interface. Opening a file gives a [`VideoInfo`] with what the
//! container and the stream say, and iterating gives each frame as a
//! [`seizurecheck_core::frame::Frame`] with an exact integer timestamp and the colour description
//! the samples are stored with. The samples are the decoder's own, but for a video whose picture size or
//! colours change partway: see [`Options::picture_size`] and [`Options::colours`].
//!
//! Decoding is done by FFmpeg, built without encoders and linked into the program. No type of
//! FFmpeg appears in this interface, and all the unsafe code that calls it is in one private
//! module. Why: `docs/adr/0073-decoding-is-an-iterator-of-frames-behind-one-type.md`.
//!
//! A file that cannot be decoded in full is an error, never a shorter video: a damaged packet,
//! a file that ends early, a picture the decoder had to patch, a pixel format or a colour tag
//! the analysis has no reading for. Every [`DecodeError`] means there is no verdict, except
//! [`DecodeError::LargerPicture`] and [`DecodeError::ShapeChanges`]: the frames need another size or
//! shape than the first picture has. The caller then finds the sizes with
//! [`VideoFile::picture_sizes`] and reads the file again with [`Options::picture_size`] and
//! [`Options::other_shapes`]. The reverse does not hold: a file that lost frames and is still well
//! formed can decode without an error, see
//! `docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md`.
//!
//! Some files decode without an error and still get no verdict. The caller refuses them:
//!
//! - a file whose container asks for a crop, [`VideoInfo::container_crop`], as players differ on
//!   whether they apply it;
//! - a file whose [`VideoInfo::display_matrix`] asks for more than a turn by a multiple of 90
//!   degrees and a mirror;
//! - a pixel shape further from square than [`pixel_shape::MOST_STRETCH`], which
//!   [`PresentedVideo`] leaves as stored, or one that only a picture's header states,
//!   [`VideoInfo::pixel_shape_in_a_picture_header`];
//! - a file with fewer than two frames;
//! - a file that changes while it is read.
//!
//! `seizurecheck::check` applies them all, reads a file with a larger picture again, and is what
//! a program calls that wants the verdicts of the command. Why: `docs/adr/0582-one-library-function-checks-a-file.md`.
//!
//! The crate replaces FFmpeg's log callback for the whole process, so nothing is printed to
//! the standard error stream and an error FFmpeg only logs still ends the decoding.

mod alternative_transfer;
mod apng;
mod asf;
mod av1;
mod avi_indexes;
mod avid;
mod coded_fields;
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
mod icc;
mod info;
mod jp2_header;
mod jpeg2000;
mod mjpeg;
mod mp4;
mod mpeg4;
mod mpeg_start_codes;
mod mpeg_video;
mod mxf;
mod orientation;
mod picture;
mod picture_colours;
mod picture_metadata;
mod picture_profiles;
mod picture_size;
pub mod pixel_shape;
mod plays;
mod png;
mod presentation;
mod return_order;
mod sequence_starts;
mod shown_delays;
mod stated_length;
mod stated_rates;
mod stream_start;
mod stuffing;
mod timing;
mod video_file;
mod vvc;
mod webp;

pub use colour::ColourTags;
pub use composition_playlist::Package;
pub use error::{ColourProperty, DecodeError, Position, TimestampProblem};
pub use info::{
    AvcIntraSet, Crop, DroppedPictures, EmptyFrameSlots, EnlargedFrames, LeadingPictures, Notes,
    PlacedFrames, PlayCount, Rational, StartTimecode, TimecodeSource, UnstatedLength, VideoInfo,
    ZeroStuffing,
};
pub use orientation::{DisplayMatrix, Orientation};
pub use picture::Backdrop;
pub use picture_colours::ColourPart;
pub use picture_metadata::{DecodedPicture, FieldCondition, PictureFlags, PictureTiming, Unproved};
pub use picture_size::{PictureSize, PictureSizes};
pub use presentation::{
    FieldOrderSource, Presentation, PresentationDecodeError, PresentationState, PresentedVideo,
};
pub use video_file::{DEFAULT_LOOP_TAIL, Options, OtherShapes, VideoFile};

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
