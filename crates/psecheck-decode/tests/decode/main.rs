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
mod colour_descriptions;
mod digests;
mod end_codes;
mod facts;
mod images;
mod lossless;
mod mpeg_set;
mod other_streams;
mod refusals;
mod stuffing;
mod times;

use std::path::PathBuf;

use psecheck_core::frame::Frame;
use psecheck_decode::{DecodeError, Options, VideoFile};

/// The path of a fixture.
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/media")
        .join(name)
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

/// What a fixture has that psecheck does not read, which ends its decoding. The file is not
/// called damaged.
fn not_read(name: &str) -> String {
    match error_of(name).1 {
        DecodeError::NotRead { reason, .. } => reason,
        other => panic!("{name} gives {other:?}"),
    }
}

/// The error that ends the decoding of a fixture, and how many frames came before it.
fn error_of(name: &str) -> (usize, DecodeError) {
    let mut video = match VideoFile::open(fixture(name)) {
        Ok(video) => video,
        Err(error) => return (0, error),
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
                return (decoded, error);
            }
            None => panic!("{name} decodes to its end without an error"),
        }
    }
}
