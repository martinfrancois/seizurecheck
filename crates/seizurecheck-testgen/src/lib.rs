//! Synthetic test videos for seizurecheck, rendered to frames in memory.
//!
//! A [`VideoDefinition`] describes a video as data: size, bit depth, colour encoding, frame
//! rate, a background and layers of masks with a colour per frame. [`VideoDefinition::frames`]
//! renders it one frame at a time, without any video file or encoder.
//!
//! The [`documented`] module rebuilds broadcasts whose outcome a regulator documented with a
//! flash rate and a duration, and [`broadcasts`] reads the list of those broadcasts from
//! `docs/reference-set/broadcasts.toml`.
//!
//! [`frame_rates`] holds the frame rates the threshold tests run their timed and counted limits
//! at, with the number of frames each time of the rule sets takes at each rate.
//!
//! The [`pattern`] module reads the synthetic set of regular-pattern tests from
//! `docs/research/data/pattern-synthetic-set.json` and draws each test's frames from its
//! definition, with the expected verdict per rule set. `tests/pattern_frames.rs` checks the frames
//! against digests of the frames that the set's prototype drew.
//!
//! The [`trace`] module reads the Trace Center's published test definitions, vendored under
//! `vendor/pse-test-media`, into that model and gives the expected verdict of each test per
//! rule set. Rendering reproduces Trace's own generator bit for bit; `tests/trace_frames.rs`
//! checks it against digests of frames that generator makes.

#![forbid(unsafe_code)]

pub mod broadcasts;
pub mod definition;
pub mod documented;
pub mod frame;
pub mod frame_rates;
pub mod pattern;
pub mod render;
pub mod trace;
pub mod workload;

pub use definition::{ColourEncoding, DefinitionError, Layer, Mask, Rational, VideoDefinition};
pub use frame::{Frame, Samples, SharedFrame, SharedSamples};
pub use frame_rates::{
    FIFTY, FILM, FRAME_RATES, FrameRate, HUNDRED_TWENTY, NTSC, NTSC_FILM, NTSC_SIXTY, PAL, SIXTY,
    THIRTY, variable_frame_times,
};
pub use render::Frames;
pub use trace::TraceMedia;
