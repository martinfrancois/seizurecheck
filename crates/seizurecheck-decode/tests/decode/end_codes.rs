//! A sequence end code after the last slice of an MPEG-1 or MPEG-2 picture: where a new
//! sequence follows that repeats the parameters of the one before and does not depend on its
//! pictures, or nothing follows, the code is left out and the file decodes to the pictures it
//! has without the code. Every other file with the code is refused.
//!
//! A code that does not end a packet right after a slice, a sequence header that changes more
//! than its quantiser matrices, with or without a code before it or in the decoder
//! configuration, a picture or a start code cut between two Matroska packets, a packet with more
//! than one frame, and user data that turns on FFmpeg's workaround for the `TMPGEnc` encoder
//! refuse the file too. A refusal calls the file damaged only where it is.
//!
//! Most fixtures are copies of `mpeg1.m1v` and `mpeg2.m2v`, which have the same groups of
//! pictures, and of the joins `mpeg1-joined.m1v` and `mpeg2-joined.m2v`; others join an MPEG-2
//! stream that uses other coding tools to an MPEG-1 one, or two MPEG-2 streams of another size,
//! chroma format, colour description or quantiser matrices. `tests/fixtures/generate.sh` says
//! how each is made.

use crate::{damage, fixture, frames, not_read, once};
use seizurecheck_decode::VideoFile;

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
        let message = not_read(name);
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
        assert_eq!(video.notes().zero_stuffing, None, "{name}");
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
        let message = not_read(name);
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
            "the last macroblock row of a picture has no slice",
        ),
        // The rest of a slice follows the code, not a new sequence. With the code left out,
        // FFmpeg reads the slice before it to an end it does not have.
        ("damaged-sequence-end-code-in-a-slice.m1v", "ac-tex damaged"),
        ("damaged-sequence-end-code-in-a-slice.m2v", "ac-tex damaged"),
        // With the code left out, the slice ends before the picture does, and FFmpeg reads
        // zeros where its data should go on. MPEG-1 stops at the invalid motion code before
        // reaching the coded block pattern.
        (
            "damaged-cut-in-the-last-slice-before-a-sequence-end-code.m1v",
            "Invalid data found when processing input",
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

#[test]
fn a_sequence_end_code_that_does_not_end_a_packet_after_a_slice_is_refused() {
    // The code stands at the start of a Matroska packet or alone in one, and an MPEG-1 sequence
    // follows an MPEG-2 sequence with other coefficient coding. FFmpeg reads past such a code
    // and decodes the MPEG-1 pictures with the coding of the MPEG-2 ones.
    for name in [
        "unproven-sequence-end-code-at-the-start-of-a-packet.mkv",
        "unproven-sequence-end-code-alone-in-a-packet.mkv",
    ] {
        let message = not_read(name);
        assert!(
            message.contains("FFmpeg reads past such a code"),
            "{name}: {message}"
        );
    }
}

#[test]
fn user_data_before_a_sequence_end_code_is_refused() {
    // The syntax has no user data after the last slice of a picture, whether the stream goes
    // on after the code or ends with it.
    for name in [
        "unproven-sequence-end-code-after-user-data.m2v",
        "unproven-user-data-and-a-sequence-end-code-at-the-end.m2v",
    ] {
        let message = not_read(name);
        assert_eq!(
            message,
            "user data follows the start of a packet, where the syntax of MPEG-1 and MPEG-2 \
             video has none",
            "{name}"
        );
    }
}

#[test]
fn a_sequence_error_code_is_damage() {
    // A transport writes the code where it lost data.
    let message = damage("unproven-sequence-end-code-after-a-sequence-error-code.m2v");
    assert_eq!(
        message,
        "a sequence error code, which marks data lost on the way"
    );
}

#[test]
fn a_sequence_header_with_other_values_is_refused() {
    // Without a code before it, FFmpeg reads a sequence header as a repeat of the one before and
    // keeps settings it would change: an MPEG-1 sequence after an MPEG-2 one, a sequence that
    // sets low_delay, and the size, chroma format and colour description. An MPEG-1 stream in
    // a Matroska track whose decoder configuration is an MPEG-2 sequence is such a stream too.
    for name in [
        "unproven-mpeg-1-sequence-after-mpeg-2-without-an-end-code.m2v",
        "unproven-mpeg-2-configuration-for-an-mpeg-1-stream.mkv",
        "unproven-low-delay-sequence-without-an-end-code.m2v",
        "size-changes.m2v",
        "pixel-format-changes.m2v",
        "colour-changes.m2v",
    ] {
        let message = not_read(name);
        assert!(
            message.contains("FFmpeg reads it as a repeat"),
            "{name}: {message}"
        );
    }
}

#[test]
fn a_picture_or_a_start_code_cut_between_two_packets_is_refused() {
    // FFmpeg reads each Matroska packet on its own: it misses a start code cut between two, and
    // drops the slices of a packet whose picture header is in the packet before.
    for name in [
        "unproven-start-code-cut-between-two-packets.mkv",
        "unproven-picture-cut-before-its-first-slice.mkv",
    ] {
        let message = not_read(name);
        assert!(
            message.contains("FFmpeg reads each packet on its own"),
            "{name}: {message}"
        );
    }
}

#[test]
fn a_packet_with_more_than_one_frame_is_refused() {
    // FFmpeg decodes the first picture of a Matroska packet and may drop a second with no more
    // than a warning.
    let message = not_read("unproven-two-frames-in-one-packet.mkv");
    assert!(message.contains("holds more than one picture"), "{message}");
}

#[test]
fn user_data_that_turns_on_an_encoder_workaround_in_ffmpeg_is_refused() {
    // FFmpeg decodes every picture after the mark with another DC precision and intra matrix.
    let message = not_read("unproven-encoder-mark-in-user-data.m1v");
    assert!(message.contains("names the TMPGEnc encoder"), "{message}");
}

#[test]
fn a_sequence_header_may_load_other_quantiser_matrices() {
    // The standards let a repeated sequence header change only its matrices, and FFmpeg loads
    // them anew at each header.
    assert_eq!(
        frames("mpeg2-joined-with-other-quantiser-matrices.m2v", &once()).len(),
        9
    );
}
