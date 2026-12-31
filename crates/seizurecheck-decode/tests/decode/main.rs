//! Decodes the fixtures in `tests/fixtures/media` and checks every frame.
//!
//! How the fixtures are made and what each is for: `tests/fixtures/README.md`.

#[path = "../support/mod.rs"]
#[expect(
    dead_code,
    reason = "the tests use a part of the code they share with the example"
)]
mod support;

mod alternative_transfer;
mod asf_frames;
mod avi_indexes;
mod chroma;
mod coded_alpha;
mod coefficients;
mod colour_changes;
mod colour_descriptions;
mod constant_luminance;
mod contradictions;
mod cut_recordings;
mod digests;
mod dnx;
mod dolby_vision;
mod edit_lists;
mod end_codes;
mod every_run;
mod facts;
mod field_pictures;
mod frame_slots;
mod growing_offsets;
mod h264_field_pictures;
mod h264_order;
mod hevc_order;
mod images;
mod imf;
mod jpeg2000_whole_chroma;
mod lossless;
mod macroblock_syntax;
mod made_up_sets;
mod most_pixels;
mod motion_codes;
mod mpeg_set;
mod orientation;
mod other_streams;
mod picture_profiles;
mod presentation;
mod quantisers;
mod refusals;
mod sequence_starts;
mod shown_delays;
mod shown_whole;
mod sizes;
mod starts_inside_a_stream;
mod stated_length;
mod stuffing;
mod times;
mod unstated_length;
mod vvc_left_out;
mod vvc_order;

use std::path::PathBuf;

use seizurecheck_core::frame::Frame;
use seizurecheck_decode::{DecodeError, Notes, Options, VideoFile};

/// The directory of the fixtures.
fn media() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media")
}

/// The path of a fixture.
fn fixture(name: &str) -> PathBuf {
    media().join(name)
}

/// The names of all fixtures, sorted.
fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(media())
        .expect("the fixture directory exists")
        .map(|entry| {
            entry
                .expect("the fixture directory can be listed")
                .file_name()
                .into_string()
                .expect("fixture names are UTF-8")
        })
        .collect();
    names.sort();
    names
}

/// The options that read the frames of a file once, also when it is a looping image.
fn once() -> Options {
    Options {
        loop_tail: std::time::Duration::ZERO,
        ..Options::default()
    }
}

/// Opens a fixture that must open.
fn open(name: &str, options: &Options) -> VideoFile {
    VideoFile::open_with(fixture(name), options)
        .unwrap_or_else(|error| panic!("{name} does not open: {error}"))
}

/// The frames of a fixture and what the decoder notes once it has read them all.
fn decoded(name: &str) -> (Vec<Frame>, Notes) {
    let mut video = VideoFile::open_with(fixture(name), &once())
        .unwrap_or_else(|error| panic!("{name} does not open: {error}"));
    let frames = video
        .by_ref()
        .collect::<Result<_, _>>()
        .unwrap_or_else(|error| panic!("{name} does not decode: {error}"));
    (frames, video.notes())
}

/// Every frame of a fixture that must decode to its end.
fn frames(name: &str, options: &Options) -> Vec<Frame> {
    open(name, options)
        .collect::<Result<_, _>>()
        .unwrap_or_else(|error| panic!("{name} does not decode: {error}"))
}

/// The message of the damage that ends the decoding of a fixture.
fn damage(name: &str) -> String {
    match error_of(name).1 {
        DecodeError::Damaged { message, .. } => message,
        other => panic!("{name} gives {other:?}"),
    }
}

/// What a fixture has that seizurecheck does not read, which ends its decoding. The file is not
/// called damaged.
fn not_read(name: &str) -> String {
    match error_of(name).1 {
        DecodeError::NotRead { reason, .. } => reason,
        other => panic!("{name} gives {other:?}"),
    }
}

/// The error that ends the decoding of a fixture, and how many frames came before it.
fn error_of(name: &str) -> (usize, DecodeError) {
    match ending(name, &Options::default()) {
        (decoded, Some(error)) => (decoded, error),
        (_, None) => panic!("{name} decodes to its end without an error"),
    }
}

/// How many frames a fixture decodes to, and the error that ends the decoding, if any.
fn ending(name: &str, options: &Options) -> (usize, Option<DecodeError>) {
    let mut video = match VideoFile::open_with(fixture(name), options) {
        Ok(video) => video,
        Err(error) => return (0, Some(error)),
    };
    let mut decoded = 0;
    loop {
        match video.next() {
            Some(Ok(_)) => decoded += 1,
            Some(Err(error)) => {
                assert!(
                    video.next().is_none(),
                    "{name} yields a frame after its error"
                );
                return (decoded, Some(error));
            }
            None => return (decoded, None),
        }
    }
}
