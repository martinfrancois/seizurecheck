//! A file that states neither its length nor its number of frames, and a hole in the
//! order its pictures are shown in near its end, which shows that it was cut there. Why:
//! `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.
//!
//! `h264-b-pictures.h264`, `hevc-b-pictures.hevc` and `mpeg2-b-pictures.m2v` hold 24 frames
//! with B pictures, and `h264-open-groups.h264` 72 frames whose picture order count wraps every
//! 32 frames. Each `cut-after-a-picture-shown-later` copy keeps the packets before one that
//! `tests/fixtures/generate.sh` names, and leaves out two pictures shown before the last picture
//! it keeps.

use crate::decoded;
use seizurecheck_decode::UnstatedLength;

/// What the decoder notes about the end of a fixture it read to its end.
fn unstated_length(name: &str) -> Option<UnstatedLength> {
    decoded(name).1.unstated_length
}

#[test]
fn a_stream_cut_after_a_picture_shown_later_names_the_pictures_it_skips() {
    for (name, frames) in [
        ("cut-after-a-picture-shown-later.h264", 17),
        ("cut-after-a-picture-shown-later.hevc", 20),
        ("cut-after-a-picture-shown-later.m2v", 20),
        ("cut-after-a-picture-shown-later-past-a-wrap.h264", 70),
    ] {
        let (decoded, notes) = decoded(name);
        assert_eq!(decoded.len(), frames, "{name}");
        assert_eq!(
            notes.unstated_length,
            Some(UnstatedLength {
                missing_at_the_end: Some(2)
            }),
            "{name}"
        );
    }
}

#[test]
fn a_complete_stream_with_b_pictures_names_no_hole() {
    for name in [
        "h264-b-pictures.h264",
        "hevc-b-pictures.hevc",
        "mpeg2-b-pictures.m2v",
        "h264-open-groups.h264",
        // FFmpeg leaves out the two B pictures its only group shows first.
        "starts-with-an-open-group.m2v",
        "mpeg2.m2v",
        "h264-no-timestamps.h264",
        "hevc-bare.hevc",
        "mpeg2-interlaced-tff.ts",
    ] {
        assert_eq!(
            unstated_length(name),
            Some(UnstatedLength::default()),
            "{name}"
        );
    }
}

#[test]
fn an_mpeg_recording_that_lost_its_last_picture_names_it() {
    for name in [
        "cut-at-both-ends.m2v",
        "cut-at-both-ends.ts",
        "cut-in-the-last-picture.m2v",
        "cut-in-the-last-picture-at-a-constant-bit-rate.m2v",
        "accepted-zeros-for-the-last-picture.m1v",
    ] {
        assert_eq!(
            unstated_length(name),
            Some(UnstatedLength {
                missing_at_the_end: Some(1)
            }),
            "{name}"
        );
    }
}

#[test]
fn a_stream_cut_where_the_order_shows_nothing_still_names_the_format() {
    // Its nine frames are all intra coded, so the order of the eight left has no hole.
    assert_eq!(
        unstated_length("unnoticed-cut-at-a-frame-boundary.h264"),
        Some(UnstatedLength::default())
    );
}

#[test]
fn a_raw_dv_file_gets_the_note() {
    // Raw DV is a run of frames without a header that states how many there are.
    assert_eq!(
        unstated_length("dv25-pal.dv"),
        Some(UnstatedLength::default())
    );
}

#[test]
fn a_format_that_states_its_length_gets_no_note() {
    for name in ["h264-420-8-bt709.mp4", "h264-missing-frame.mkv"] {
        assert_eq!(unstated_length(name), None, "{name}");
    }
}

#[test]
fn an_ogg_file_gets_no_note() {
    // The last page of an Ogg stream carries a flag that ends the stream.
    assert_eq!(unstated_length("theora.ogv"), None);
}
