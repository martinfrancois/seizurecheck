//! A sequence end code after the last slice of an MPEG-1 or MPEG-2 picture: where a new
//! sequence follows that repeats the parameters of the one before and does not depend on its
//! pictures, or nothing follows, the code is left out and the file decodes to the pictures it
//! has without the code. Every other file with the code is refused.
//!
//! The fixtures are copies of `mpeg1.m1v` and `mpeg2.m2v`, which have the same groups of
//! pictures, and of the joins `mpeg1-joined.m1v` and `mpeg2-joined.m2v`.
//! `tests/fixtures/generate.sh` says what each copy changes.

use crate::{error_of, fixture, frames, once};
use psecheck_decode::{DecodeError, VideoFile};

/// The message of the damage that ends the decoding of a fixture.
fn damage(name: &str) -> String {
    match error_of(name).1 {
        DecodeError::Damaged { message, .. } => message,
        other => panic!("{name} gives {other:?}"),
    }
}

#[test]
fn a_sequence_end_code_at_the_end_or_between_joined_sequences_changes_no_picture() {
    for (plain, with_code, count) in [
        ("mpeg1.m1v", "mpeg1-ending-with-a-sequence-end-code.m1v", 9),
        ("mpeg2.m2v", "mpeg2-ending-with-a-sequence-end-code.m2v", 9),
        (
            "mpeg1-joined.m1v",
            "mpeg1-joined-with-a-sequence-end-code.m1v",
            9,
        ),
        (
            "mpeg2-joined.m2v",
            "mpeg2-joined-with-a-sequence-end-code.m2v",
            9,
        ),
    ] {
        let plain_frames = frames(plain, &once());
        let coded = frames(with_code, &once());
        assert_eq!(plain_frames.len(), count, "{plain}");
        assert_eq!(coded.len(), count, "{with_code}");
        for (coded, plain_frame) in coded.iter().zip(&plain_frames) {
            assert_eq!(coded.pixels(), plain_frame.pixels(), "{with_code}");
            assert_eq!(coded.timestamp(), plain_frame.timestamp(), "{with_code}");
        }
    }
}

#[test]
fn a_sequence_end_code_before_a_sequence_with_other_parameters_is_refused() {
    // FFmpeg would read the new sequence as a repeat of the one before and keep some of its
    // fields: it would drop or repeat a picture around a change of low_delay or of the frame
    // structure, and decode an MPEG-1 sequence with the coefficient coding of the MPEG-2 one.
    for name in [
        "unproven-sequence-end-code-before-a-low-delay-sequence.m2v",
        "unproven-sequence-end-code-after-a-low-delay-sequence.m2v",
        "unproven-sequence-end-code-before-interlaced-frames.m2v",
        "unproven-sequence-end-code-before-an-mpeg-1-sequence.m2v",
    ] {
        let message = damage(name);
        assert!(
            message.contains("has other parameters"),
            "{name}: {message}"
        );
    }
}

#[test]
fn a_sequence_end_code_left_out_is_no_stuffing() {
    // The code is part of the syntax of both standards, so a verdict on such a file relies on
    // no interpretation.
    for name in [
        "mpeg1-ending-with-a-sequence-end-code.m1v",
        "mpeg2-joined-with-a-sequence-end-code.m2v",
    ] {
        let mut video = VideoFile::open(fixture(name)).expect("the fixture opens");
        for frame in &mut video {
            frame.expect("the fixture decodes");
        }
        assert_eq!(video.notes().left_out_stuffing, None, "{name}");
    }
}

#[test]
fn a_sequence_end_code_before_an_open_group_is_refused() {
    // The B picture after the I picture of the second group predicts from the picture before
    // the code, which a decoder that starts the new sequence afresh no longer holds.
    for name in [
        "unproven-sequence-end-code-before-an-open-group.m1v",
        "unproven-sequence-end-code-before-an-open-group.m2v",
    ] {
        let message = damage(name);
        assert!(
            message.contains("the first I picture of the sequence after it is a B picture"),
            "{name}: {message}"
        );
    }
}

#[test]
fn damage_around_a_sequence_end_code_is_refused() {
    for (name, expected) in [
        // A set bit after the last macroblock, which FFmpeg's check still reads with the code
        // left out.
        (
            "damaged-bit-before-a-sequence-end-code.m1v",
            "end mismatch left=14 80",
        ),
        (
            "damaged-bit-before-a-sequence-end-code.m2v",
            "end mismatch left=15 80",
        ),
        // The slice of the last row is gone, and zero bytes follow the code. Sent to FFmpeg, the
        // code would end the slice before cleanly, and FFmpeg would not report the missing row.
        (
            "damaged-last-row-missing-before-a-sequence-end-code.m2v",
            "does not start with a sequence header",
        ),
        // The rest of a slice follows the code, not a new sequence.
        (
            "damaged-sequence-end-code-in-a-slice.m1v",
            "does not start with a sequence header",
        ),
        (
            "damaged-sequence-end-code-in-a-slice.m2v",
            "does not start with a sequence header",
        ),
        // With the code left out, the slice ends before the picture does, and FFmpeg reads
        // zeros where its data should go on.
        (
            "damaged-cut-in-the-last-slice-before-a-sequence-end-code.m1v",
            "invalid cbp",
        ),
        (
            "damaged-cut-in-the-last-slice-before-a-sequence-end-code.m2v",
            "ac-tex damaged",
        ),
    ] {
        let message = damage(name);
        assert!(message.contains(expected), "{name}: {message}");
    }
}
