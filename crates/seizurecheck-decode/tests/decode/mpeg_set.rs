//! MPEG-1 and MPEG-2 video gets a verdict only inside the set of layouts seizurecheck reads itself:
//! `docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.
//! seizurecheck refuses each `unproven-` file here by naming what it does not read. FFmpeg decodes
//! each without an error, but for the field picture in a progressive sequence and the stream
//! that starts inside a sequence. A file is called damaged only where a part of a picture is
//! missing.
//!
//! `tests/fixtures/generate.sh` says how each file is made.

use std::path::Path;

use crate::{damage, error_of, fixture, frames, not_read, once};
use seizurecheck_decode::{DecodeError, Position, VideoFile};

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
            "a field picture whose picture coding extension sets top_field_first, \
             repeat_first_field or progressive_frame, or that stands in a progressive sequence",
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
    ] {
        assert_eq!(not_read(name), expected, "{name}");
    }
}

#[test]
fn a_zero_coefficient_escape_is_damaged_at_its_packet() {
    // The forbidden zero escape forms an embedded start code in the first picture.
    // Coefficient validation rejects it before the start-code comparison, without a frame.
    let (decoded, error) = error_of("unproven-start-code-in-the-data-of-a-slice.m2v");
    assert_eq!(decoded, 0);
    assert_eq!(
        error,
        DecodeError::Damaged {
            position: Position {
                frame: 0,
                byte: Some(0),
            },
            message: "Invalid data found when processing input".to_owned(),
        }
    );
}

#[test]
fn a_recording_with_no_i_picture_after_a_sequence_header_is_refused_in_seizurechecks_words() {
    // FFmpeg logs an error for the first picture while it opens the file. seizurecheck reads the
    // packets itself, finds no sequence header that an I picture follows, and says what it does
    // not read in the packet that came closest to a start: the second, whose sequence header a
    // P picture follows.
    let (decoded, error) = error_of("unproven-cut-recording-without-an-i-picture.m2v");
    assert_eq!(decoded, 0);
    assert_eq!(
        error,
        DecodeError::NotRead {
            position: Position {
                frame: 0,
                byte: Some(209),
            },
            reason: "the video stream, or a sequence after a sequence end code, starts with a \
                     picture that is not an I picture, as a recording cut out of a longer \
                     stream does. Such a picture predicts from pictures the file does not hold"
                .to_owned(),
        }
    );
    assert_eq!(
        error.to_string(),
        "seizurecheck does not read the layout of the video at frame 1, at or shortly before the \
         packet at byte 209: the video stream, or a sequence after a sequence end code, starts \
         with a picture that is not an I picture, as a recording cut out of a longer stream \
         does. Such a picture predicts from pictures the file does not hold"
    );
}

#[test]
fn a_cut_recording_is_not_read_from_its_second_sequence_header() {
    // The two packets of the file above, then the whole of `mpeg2.m2v`, which starts with a
    // sequence header and an I picture. FFmpeg took the decoder configuration, the frame rate
    // and the colours from the first sequence header while it opened the file, so seizurecheck
    // does not start at a later one: it refuses the packet with the first.
    let (decoded, error) =
        error_of("unproven-cut-recording-with-a-sequence-header-before-a-p-picture.m2v");
    assert_eq!(decoded, 0);
    assert!(
        matches!(
            error,
            DecodeError::NotRead {
                position: Position {
                    frame: 0,
                    byte: Some(209),
                },
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn a_display_extension_before_the_first_sequence_header_is_not_left_out() {
    // A sequence display extension that states BT.2020 and PQ and a P picture, then the whole
    // of `mpeg2.m2v`, which states no colours. FFmpeg takes the colours of the stream from
    // that extension while it opens the file, and its decoder keeps them for a sequence that
    // states none. Left out, the packet would tag every frame as BT.2020 and PQ.
    let (decoded, error) = error_of(
        "unproven-cut-recording-with-a-display-extension-before-the-first-sequence-header.m2v",
    );
    assert_eq!(decoded, 0);
    assert_eq!(
        error.to_string(),
        "seizurecheck does not read the layout of the video at frame 1, at or shortly before the \
         packet at byte 0: a sequence extension or a sequence display extension stands before \
         the first sequence header of the video stream. FFmpeg takes the order of the frames, \
         the frame rate or the colours of the whole stream from it, so seizurecheck cannot leave \
         out what stands before that sequence header"
    );
}

#[test]
fn a_picture_cut_short_is_damage() {
    // A picture without the slice of its last macroblock row before a sequence end code, where
    // the stream goes on. FFmpeg lets the row go missing without an error where the picture has
    // an odd number of rows. The same picture at the end of a stream is a recording that stops
    // inside a picture, which `cut_recordings.rs` tests.
    assert_eq!(
        damage("damaged-last-row-missing-before-a-sequence-end-code.m2v"),
        "the last macroblock row of a picture has no slice: the picture is cut short"
    );
    // An MPEG-1 slice may go on into the next rows, so seizurecheck does not look for a slice in
    // each. FFmpeg finds the macroblocks no slice decoded, and `explode` fails the packet.
    assert_eq!(
        damage("damaged-last-slice-missing.m1v"),
        "Invalid data found when processing input"
    );
}

#[test]
fn an_mpeg_1_stream_that_stops_inside_the_slice_of_its_last_picture_is_damaged() {
    // Unlike an MPEG-2 recording, whose last picture is left out where it stops inside it. The
    // last slice goes from byte 2110 to the end, byte 2360.
    let whole = std::fs::read(fixture("mpeg1-at-24000-over-1001.m1v")).expect("the fixture reads");
    for (length, message) in [
        (2120, "mpeg1video: ac-tex damaged at 0 1"),
        (2352, "mpeg1video: end mismatch left=-1 0 at 0 2"),
    ] {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mpeg1-cut-{length}.m1v"));
        std::fs::write(&path, &whole[..length]).expect("the copy is written");
        assert_eq!(
            damage(path.to_str().expect("the path is UTF-8")),
            message,
            "cut to {length} bytes"
        );
    }
}

#[test]
fn zero_bytes_before_a_start_code_of_the_headers_are_stuffing() {
    // Before the first start code of the stream, and before its first group header, where they
    // end the decoder configuration FFmpeg's demuxer hands on. FFmpeg logs the last four bytes
    // of the configuration as a start code, which seizurecheck counts as it does.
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

/// How many frames a fixture decodes to, and how many of its B pictures FFmpeg left out for the
/// lack of a picture to predict from.
fn frames_and_b_pictures_left_out(name: &str) -> (usize, u64) {
    let mut video = VideoFile::open(fixture(name)).expect("the fixture opens");
    let mut frames = 0;
    for frame in &mut video {
        frame.expect("the fixture decodes");
        frames += 1;
    }
    (frames, video.notes().b_pictures_without_a_forward_reference)
}

#[test]
fn a_b_picture_before_the_second_reference_picture_is_decoded_only_in_a_closed_group() {
    // The stream stores I1 B0 P3 B2 I1 B0. In an open group FFmpeg leaves out the first B
    // picture, which predicts from a picture before the stream, and the notes count it as left
    // out.
    assert_eq!(
        frames_and_b_pictures_left_out("mpeg2-starting-with-an-open-group.m2v"),
        (5, 1)
    );
    assert_eq!(frames_and_b_pictures_left_out("mpeg2.m2v"), (9, 0));
    // These start with I6 B4 B5 in a group marked closed, and every macroblock of B4 and B5
    // predicts from I6 alone: in the first two, two of each picture by being skipped, in the
    // interlaced one some with field prediction. The mark is true, and FFmpeg decodes both
    // pictures.
    for name in [
        "mpeg1-b-pictures-predicting-backward-in-a-closed-group.m1v",
        "mpeg2-b-pictures-predicting-backward-in-a-closed-group.m2v",
        "mpeg2-field-predicted-b-pictures-predicting-backward-in-a-closed-group.m2v",
    ] {
        assert_eq!(frames_and_b_pictures_left_out(name), (8, 0), "{name}");
    }
}

#[test]
fn a_b_picture_without_motion_vectors_first_in_a_closed_group_is_not_read() {
    // The stream with a true mark above, with B4 written by hand as intra macroblocks only.
    // FFmpeg gives a picture without predictions no motion vectors, and seizurecheck cannot tell it
    // from a picture whose vectors FFmpeg could not keep.
    let (decoded, error) =
        error_of("unproven-b-picture-of-intra-macroblocks-first-in-a-closed-group.m1v");
    assert_eq!(decoded, 0);
    assert_eq!(
        error,
        DecodeError::NotRead {
            position: Position {
                frame: 0,
                byte: Some(1002),
            },
            reason: "FFmpeg gave no motion vectors seizurecheck can read for a B picture at the \
                     start of the stream in a group marked closed, so seizurecheck cannot show that \
                     the picture does not predict from a picture before its group"
                .to_owned(),
        }
    );
}

#[test]
fn pictures_before_the_start_of_an_edit_list_may_be_predicted_from() {
    // The file stores I0 P3 B1 B2 and its edit list starts at B1. FFmpeg decodes and returns I0,
    // the edit list leaves it out, so B1 is the first frame and rightly predicts from I0.
    assert_eq!(
        frames_and_b_pictures_left_out(
            "mpeg2-edit-list-starting-at-a-b-picture-after-its-i-picture.mp4"
        ),
        (11, 0)
    );
    // The second group of the MPEG-2 stream with a true mark above, I6 B4 B5, in an MP4 file
    // whose edit list starts at I6. FFmpeg decodes B4 and B5, which predict from I6 alone, and
    // the edit list leaves them out.
    assert_eq!(
        frames_and_b_pictures_left_out(
            "mpeg2-edit-list-hiding-b-pictures-predicting-backward-in-a-closed-group.mp4"
        ),
        (6, 0)
    );
}

#[test]
fn a_b_picture_that_predicts_from_before_a_group_marked_closed_is_damage() {
    // The first three start as above, but every macroblock of B4 and B5 predicts from the
    // picture before I6. The fourth is mpeg2.m2v from its second group on, I1 B0 P3 B2, with the
    // group marked closed: 5 of the 8 macroblocks of B0 predict from the picture before I1.
    // FFmpeg would show grey in their place. Each comes with the frames yielded before the
    // damage and the byte of the packet it is at.
    for (name, decoded_before, byte) in [
        (
            "damaged-b-pictures-predicting-forward-in-a-closed-group.m1v",
            0,
            1002,
        ),
        (
            "damaged-b-pictures-predicting-forward-in-a-closed-group.m2v",
            0,
            1031,
        ),
        (
            "damaged-field-predicted-b-pictures-predicting-forward-in-a-closed-group.m2v",
            0,
            1359,
        ),
        (
            "damaged-b-picture-first-in-a-group-marked-closed.m2v",
            0,
            218,
        ),
        // I6 B4 B5 too, but B4 predicts from I6 only and is yielded, and every macroblock of B5
        // predicts from the picture before I6.
        (
            "damaged-b-picture-predicting-forward-after-one-predicting-backward-in-a-closed-group.m2v",
            1,
            1247,
        ),
        // The second group of the MPEG-2 stream above, I6 B4 B5, in an MP4 file whose edit list
        // starts at I6. The edit list leaves B4 and B5 out, but it could start inside the time a
        // picture is shown for, so the decoder checks them too and stops at B4.
        (
            "damaged-edit-list-hiding-b-pictures-predicting-forward-in-a-closed-group.mp4",
            0,
            1075,
        ),
    ] {
        let (decoded, error) = error_of(name);
        assert_eq!(u64::try_from(decoded), Ok(decoded_before), "{name}");
        assert_eq!(
            error,
            DecodeError::Damaged {
                position: Position {
                    frame: decoded_before,
                    byte: Some(byte),
                },
                message: "a B picture at the start of the stream predicts from a picture before \
                          its group of pictures, which was not decoded, although the group is \
                          marked closed"
                    .to_owned(),
            },
            "{name}"
        );
    }
}
