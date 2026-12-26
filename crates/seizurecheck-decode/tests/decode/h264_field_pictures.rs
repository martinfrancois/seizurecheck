//! H.264 streams coded as field pictures: seizurecheck reads each frame whose two fields come
//! right after each other, and refuses a stream with a field that has no other field, because
//! FFmpeg leaves its frame out without a message. Why:
//! `docs/adr/0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md`.

use crate::support::h264_field_pictures::{SIZE, Stream, fixtures};
use crate::{decoded, error_of};
use seizurecheck_core::frame::{Frame, Pixels};
use seizurecheck_decode::DecodeError;

/// The stream of field pictures a fixture holds, by its name without the extension.
pub(crate) fn stream(name: &str) -> Stream {
    fixtures()
        .into_iter()
        .find(|(known, _)| *known == name)
        .unwrap_or_else(|| panic!("{name} is no stream of field pictures"))
        .1
}

/// Checks that the frames hold, line by line, the levels their fields were written with.
pub(crate) fn assert_levels(name: &str, frames: &[Frame], levels: &[(u8, u8)]) {
    assert_eq!(frames.len(), levels.len(), "{name}");
    let (width, height) = SIZE;
    for (index, (frame, &(top, bottom))) in frames.iter().zip(levels).enumerate() {
        let Pixels::PlanarYCbCr8 { y, .. } = frame.pixels() else {
            panic!("{name} gives samples of more than 8 bits");
        };
        assert_eq!(y.len(), width * height);
        for (line, samples) in y.chunks(width).enumerate() {
            let level = if line % 2 == 0 { top } else { bottom };
            assert!(
                samples.iter().all(|&sample| sample == level),
                "{name}, frame {index}, line {line}"
            );
        }
    }
}

#[test]
fn a_whole_stream_of_field_and_frame_pictures_decodes_to_its_levels() {
    let name = "h264-field-and-frame-pictures";
    let levels = stream(name).levels();
    for container in ["h264", "ts", "mp4"] {
        let file = format!("{name}.{container}");
        assert_levels(&file, &decoded(&file).0, &levels);
    }
}

#[test]
fn a_frame_whose_first_field_starts_the_order_count_again_decodes_to_its_levels() {
    let name = "h264-order-count-starts-again-in-a-first-field";
    let levels = stream(name).levels();
    assert_eq!(levels.len(), 8);
    assert_levels(name, &decoded(&format!("{name}.h264")).0, &levels);
}

#[test]
fn a_field_without_the_other_field_of_its_frame_ends_the_decoding() {
    // Frame 4 has the number 3, the frames that no other depends on have the number of the next
    // frame, and frame 9 has the number 7. In the streams that lost a first field, the second one
    // is left alone. The second field of frame 6 and the picture of frame 7 have one number. In the last
    // two, FFmpeg leaves out a frame because the numbers of two fields that look like a pair differ.
    for (name, parity, number) in [
        (
            "field-and-frame-pictures-without-a-second-field.h264",
            "top",
            3,
        ),
        (
            "field-and-frame-pictures-without-a-second-field.ts",
            "top",
            3,
        ),
        (
            "field-and-frame-pictures-without-a-second-field.mp4",
            "top",
            3,
        ),
        (
            "field-and-frame-pictures-without-a-first-field.h264",
            "bottom",
            3,
        ),
        (
            "field-and-frame-pictures-without-a-second-field-nothing-depends-on.h264",
            "top",
            5,
        ),
        (
            "field-and-frame-pictures-without-a-first-field-nothing-depends-on.h264",
            "bottom",
            5,
        ),
        (
            "field-and-frame-pictures-without-the-last-field.h264",
            "top",
            7,
        ),
        (
            "field-pictures-two-fields-lost-around-number-0.h264",
            "top",
            15,
        ),
        (
            "order-count-starts-again-in-a-first-field-and-the-second-keeps-its-number.h264",
            "top",
            2,
        ),
    ] {
        let (_, error) = error_of(&format!("damaged-h264-{name}"));
        let DecodeError::Damaged { message, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!(
            message,
            format!(
                "the H.264 stream has a {parity} field with frame number {number} and no other \
                 field of its frame after it, so at least one field is missing, there or before it"
            ),
            "{name}"
        );
    }
}
