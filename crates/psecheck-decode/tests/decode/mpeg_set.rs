//! MPEG-1 and MPEG-2 video gets a verdict only inside the set of layouts psecheck reads itself:
//! `docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-psecheck-reads-itself.md`.
//! psecheck refuses each `unproven-` file here by naming what it does not read. FFmpeg decodes
//! each without an error, but for the field picture and the stream that starts inside a
//! sequence. A file is called damaged only where a part of a picture is missing.
//!
//! `tests/fixtures/generate.sh` says how each file is made.

use crate::{damage, error_of, fixture, frames, not_read, once};
use psecheck_decode::{DecodeError, Position, VideoFile};

#[test]
fn a_layout_outside_the_set_is_refused_by_name() {
    for (name, expected) in [
        (
            "unproven-group-that-starts-with-a-p-picture.m2v",
            "a group of pictures that does not start with an I picture. FFmpeg predicts its \
             first picture from whatever picture it holds",
        ),
        (
            "unproven-sequence-extension-after-a-group-header.m2v",
            "a sequence extension follows a group of pictures header, where the syntax of \
             MPEG-1 and MPEG-2 video has none",
        ),
        (
            "unproven-extension-start-code-in-mpeg-1.m1v",
            "an extension start code in an MPEG-1 stream. FFmpeg decodes what follows a \
             sequence extension as MPEG-2 wherever it stands",
        ),
        (
            "unproven-field-picture.m2v",
            "a picture coded as one field of a frame (a field picture)",
        ),
        (
            "unproven-reserved-start-code.m2v",
            "the start code 000001B0, which is reserved or belongs to the system layer and has \
             no place in a video stream",
        ),
        (
            "unproven-slice-written-twice.m2v",
            "a slice that does not start after the slice before it. A slice written twice \
             hides a missing one from FFmpeg",
        ),
        (
            "unproven-codec-tag-vcr2.avi",
            "the container marks the video with the code VCR2, and FFmpeg decodes video with \
             that mark in another way than the standards say",
        ),
        (
            "unproven-start-code-in-the-data-of-a-slice.m2v",
            "FFmpeg did not find the start codes psecheck read in a packet. It read one as the \
             data of a slice, where the standards allow none, and so decodes another picture \
             than a decoder that follows them",
        ),
    ] {
        assert_eq!(not_read(name), expected, "{name}");
    }
}

#[test]
fn a_start_code_ffmpeg_reads_as_data_is_refused_at_its_packet() {
    // The first of the fixture's two pictures holds the start code. The refusal names its
    // packet, at the start of the file, and comes before a frame.
    let (decoded, error) = error_of("unproven-start-code-in-the-data-of-a-slice.m2v");
    assert_eq!(decoded, 0);
    assert!(
        matches!(
            error,
            DecodeError::NotRead {
                position: Position {
                    frame: 0,
                    byte: Some(0),
                },
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn a_recording_that_starts_inside_a_sequence_is_refused_in_psechecks_words() {
    // FFmpeg logs an error for the first pictures while it opens the file. psecheck reads the
    // first packet itself and says what it does not read. FFmpeg's demuxer hands on the
    // sequence header that comes three pictures later as the decoder configuration, so the
    // first thing outside the set is the P picture the stream starts with.
    let (decoded, error) = error_of("unproven-stream-starting-inside-a-sequence.m2v");
    assert_eq!(decoded, 0);
    assert_eq!(
        error,
        DecodeError::NotRead {
            position: Position {
                frame: 0,
                byte: Some(0),
            },
            reason: "the video stream, or a sequence after a sequence end code, starts with a \
                     picture that is not an I picture, as a recording cut out of a longer \
                     stream does. Such a picture predicts from pictures the file does not hold"
                .to_owned(),
        }
    );
    assert_eq!(
        error.to_string(),
        "psecheck does not read the layout of the video at frame 1, at or shortly before the \
         packet at byte 0: the video stream, or a sequence after a sequence end code, starts \
         with a picture that is not an I picture, as a recording cut out of a longer stream \
         does. Such a picture predicts from pictures the file does not hold"
    );
}

#[test]
fn a_picture_cut_short_is_damage() {
    // A recording that stops inside a picture, and a picture without the slice of its last
    // macroblock row, which FFmpeg lets go missing without an error where the picture has an
    // odd number of rows.
    for name in [
        "damaged-cut-in-the-last-picture.m2v",
        "damaged-last-row-missing.m2v",
    ] {
        assert_eq!(
            damage(name),
            "the last macroblock row of a picture has no slice: the picture is cut short",
            "{name}"
        );
    }
    // An MPEG-1 slice may go on into the next rows, so psecheck does not look for a slice in
    // each. FFmpeg finds the macroblocks no slice decoded.
    let message = damage("damaged-last-slice-missing.m1v");
    assert!(message.contains("Warning MVs not available"), "{message}");
}

#[test]
fn zero_bytes_before_a_start_code_of_the_headers_are_stuffing() {
    // Before the first start code of the stream, and before its first group header, where they
    // end the decoder configuration FFmpeg's demuxer hands on. FFmpeg logs the last four bytes
    // of the configuration as a start code, which psecheck counts as it does.
    let plain = frames("mpeg2.m2v", &once());
    for name in [
        "mpeg2-zero-bytes-before-the-first-start-code.m2v",
        "mpeg2-zero-bytes-before-the-first-group-header.m2v",
    ] {
        let stuffed = frames(name, &once());
        assert_eq!(stuffed.len(), 9, "{name}");
        for (stuffed, plain) in stuffed.iter().zip(&plain) {
            assert_eq!(stuffed.pixels(), plain.pixels(), "{name}");
            assert_eq!(stuffed.timestamp(), plain.timestamp(), "{name}");
        }
    }
}

/// How many frames a fixture decodes to, and how many of its B pictures rest on `closed_gop`.
fn frames_and_closed_gop_pictures(name: &str) -> (usize, u64) {
    let mut video = VideoFile::open(fixture(name)).expect("the fixture opens");
    let mut frames = 0;
    for frame in &mut video {
        frame.expect("the fixture decodes");
        frames += 1;
    }
    (frames, video.notes().closed_gop_pictures)
}

#[test]
fn a_b_picture_before_the_second_reference_picture_is_decoded_only_in_a_closed_group() {
    // The stream stores I1 B0 P3 B2 I1 B0. In an open group FFmpeg leaves out the first B
    // picture, which predicts from a picture before the stream. In a group marked closed it
    // decodes that picture, and the notes count it.
    assert_eq!(
        frames_and_closed_gop_pictures("mpeg2-starting-with-an-open-group.m2v"),
        (5, 0)
    );
    assert_eq!(
        frames_and_closed_gop_pictures("mpeg2-b-picture-first-in-a-group-marked-closed.m2v"),
        (6, 1)
    );
    assert_eq!(frames_and_closed_gop_pictures("mpeg2.m2v"), (9, 0));
}
