//! JPEG 2000 outside MXF whose three components have one size, so that they can be Y'CbCr 4:4:4 or
//! R'G'B'. Only a JP2 header, or the matrix of R'G'B', says which.
//!
//! In each file the whole picture changes between the levels 60 and 150 of its first component every
//! two frames. `tests/fixtures/generate.sh` says how each file is made.

use seizurecheck_core::frame::{Frame, Pixels};
use seizurecheck_decode::DecodeError;

use crate::{error_of, frames, not_read, once};

/// The level of the first component in each of the 12 frames.
const LEVELS: [u16; 12] = [60, 60, 150, 150, 60, 60, 150, 150, 60, 60, 150, 150];

/// The components of a frame, each of one level all over the picture.
#[derive(Debug, PartialEq, Eq)]
enum Levels {
    Rgb([u16; 3]),
    YCbCr([u16; 3]),
}

fn levels(frame: &Frame) -> Levels {
    fn level<T: Copy + PartialEq + Into<u16>>(plane: &[T]) -> u16 {
        assert!(plane.iter().all(|&sample| sample == plane[0]));
        plane[0].into()
    }
    match frame.pixels() {
        Pixels::PackedRgb(samples) => {
            let &[r, g, b, ..] = &samples[..] else {
                panic!("a frame without samples");
            };
            assert!(samples.chunks(3).all(|pixel| pixel == [r, g, b]));
            Levels::Rgb([r, g, b])
        }
        Pixels::PlanarYCbCr { y, cb, cr, .. } => Levels::YCbCr([level(y), level(cb), level(cr)]),
        Pixels::PlanarYCbCr8 { y, cb, cr, .. } => Levels::YCbCr([level(y), level(cb), level(cr)]),
    }
}

fn assert_levels(name: &str, expected: impl Fn(u16) -> Levels) {
    let decoded: Vec<_> = frames(name, &once()).iter().map(levels).collect();
    assert_eq!(decoded, LEVELS.map(expected), "{name}");
}

#[test]
fn ycbcr_with_a_jp2_header_is_read_as_ycbcr() {
    for name in [
        // A header in each packet.
        "jpeg2000-444-8-flash.mov",
        // One header for the track, which FFmpeg does not look at.
        "jpeg2000-444-8-flash-gstreamer.mj2",
    ] {
        assert_levels(name, |level| Levels::YCbCr([level, 128, 128]));
    }
}

#[test]
fn rgb_that_its_file_names_is_read_as_rgb() {
    for name in [
        "jpeg2000-rgb-8-flash.mov",
        "jpeg2000-rgb-8-flash-gstreamer.mj2",
        // Matroska states the matrix of R'G'B' in place of a header.
        "jpeg2000-rgb-8-flash-without-a-header.mkv",
    ] {
        assert_levels(name, |level| Levels::Rgb([level, 30, 30]));
    }
}

#[test]
fn a_file_that_says_neither_is_refused() {
    for name in [
        "jpeg2000-444-8-flash-without-a-header.mov",
        "jpeg2000-444-8-flash-without-a-header.mkv",
        "jpeg2000-444-8-flash-without-a-header.avi",
        "jpeg2000-rgb-8-flash-without-a-header.mov",
        // Two headers for the track, of which FFmpeg hands over the first.
        "jpeg2000-rgb-8-flash-with-two-descriptions.mj2",
    ] {
        let reason = not_read(name);
        assert!(
            reason.contains("as R'G'B', so seizurecheck cannot tell their colours"),
            "{name}: {reason}"
        );
    }
}

#[test]
fn a_palette_is_refused() {
    let reason = not_read("jpeg2000-palette-flash.mov");
    assert!(
        reason.contains("JPEG 2000 video with a palette"),
        "{reason}"
    );
}

#[test]
fn a_packet_that_names_other_samples_than_the_first_is_refused() {
    // FFmpeg keeps the format of the first picture for the fourth, which names Y'CbCr.
    let (decoded, error) = error_of("jpeg2000-444-8-after-rgb-8.mov");
    let DecodeError::NotRead { reason, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(decoded, 3);
    assert!(reason.contains("cannot tell their colours"), "{reason}");
}
