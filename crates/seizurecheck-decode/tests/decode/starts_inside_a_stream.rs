//! H.264 and HEVC recordings that start inside a longer stream: seizurecheck leaves out the packets
//! before the first picture that decoding can start at, and FFmpeg leaves out the pictures after
//! it that are shown before it. Why:
//! `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
//!
//! Each whole stream has 24 frames in two groups of 12. Its packets hold, in decoding order, the
//! frames 0, 4, 2, 1, 3, 8, 6, 5, 7, then in an open group 12, 10, 9, 11 and in a closed group
//! 11, 9, 10, 12, and the frames 16 to 23 after them. Each copy whose name ends in `cut-inside`
//! starts with the second packet. `tests/fixtures/generate.sh` says how each file is made.

use crate::support::h264_field_pictures;
use crate::{decoded, error_of, fixture, frames, not_read, once, open};
use seizurecheck_core::frame::{Frame, Pixels};
use seizurecheck_decode::{
    DecodeError, LeadingPictures, Presentation, PresentedVideo, StartTimecode, TimecodeSource,
};

/// Checks that a cut copy decodes to the frames of the whole stream from frame `first` on.
fn assert_frames_from(name: &str, cut: &[Frame], whole: &[Frame], first: usize) {
    assert_eq!(cut.len(), whole.len() - first, "{name}");
    for (index, (frame, original)) in cut.iter().zip(&whole[first..]).enumerate() {
        assert_eq!(
            frame.pixels(),
            original.pixels(),
            "{name}, frame {}",
            first + index
        );
    }
}

#[test]
fn a_whole_stream_leaves_nothing_out() {
    for name in [
        "h264-open-groups.ts",
        "h264-closed-groups.ts",
        "hevc-open-groups.ts",
        "hevc-closed-groups.ts",
    ] {
        let (whole, notes) = decoded(name);
        assert_eq!(whole.len(), 24, "{name}");
        assert_eq!(
            notes.packets_before_the_first_random_access_picture, 0,
            "{name}"
        );
        assert_eq!(notes.leading_pictures_left_out, None, "{name}");
    }
}

#[test]
fn an_h264_recording_in_an_open_group_is_analysed_from_its_first_recovery_point() {
    // The I picture of frame 12 is no IDR picture, and a recovery point message before it says
    // that decoding can start there. The three B pictures after it are shown before it.
    let whole = frames("h264-open-groups.ts", &once());
    let name = "h264-open-groups-cut-inside.ts";
    let (cut, notes) = decoded(name);
    assert_frames_from(name, &cut, &whole, 12);
    assert_eq!(notes.packets_before_the_first_random_access_picture, 8);
    assert_eq!(
        notes.leading_pictures_left_out,
        Some(LeadingPictures::Counted(3))
    );
}

#[test]
fn an_h264_recording_that_starts_at_a_recovery_point_names_the_pictures_shown_before_it() {
    // The same stream from the I picture of frame 12. Nothing is left out before it. After it, the
    // encoder marks a picture of the first group unused for reference, which the file does not
    // hold, and FFmpeg logs that it cannot find it.
    let whole = frames("h264-open-groups.ts", &once());
    let name = "h264-open-groups-cut-at-frame-12.ts";
    let (cut, notes) = decoded(name);
    assert_frames_from(name, &cut, &whole, 12);
    assert_eq!(notes.packets_before_the_first_random_access_picture, 0);
    assert_eq!(
        notes.leading_pictures_left_out,
        Some(LeadingPictures::Counted(3))
    );
}

#[test]
fn the_container_s_timecode_counts_on_over_the_pictures_left_out() {
    // The timecode track gives 10:00:00:00 to the first picture of the file, frame 9 of the whole
    // stream, and FFmpeg leaves out frames 9 to 11.
    let start = |name: &str| {
        let video = open(name, &once());
        assert!(video.notes().start_left_out(), "{name}");
        video.info().start_timecode.clone()
    };
    assert_eq!(
        start("h264-open-groups-cut-at-frame-12-timecode-10h.mov"),
        Some(StartTimecode {
            text: "10:00:00:03".to_owned(),
            source: TimecodeSource::Container,
        })
    );
    // An edit list starts at frame 12, and the file does not say to which picture the timecode
    // belongs.
    assert_eq!(
        start("h264-open-groups-cut-at-frame-12-timecode-10h-and-edit-list.mov"),
        None
    );
}

#[test]
fn an_h264_recording_that_starts_at_a_low_frame_number_is_analysed_too() {
    // From the I picture of frame 36. FFmpeg sees no gap in the frame numbers before it, stands
    // no frames in, and logs that the pictures after it list references it does not hold.
    let whole = frames("h264-four-open-groups.ts", &once());
    let name = "h264-four-open-groups-cut-at-frame-36.ts";
    let (cut, notes) = decoded(name);
    assert_frames_from(name, &cut, &whole, 36);
    assert_eq!(
        notes.leading_pictures_left_out,
        Some(LeadingPictures::Counted(3))
    );
}

/// The stream of field pictures a fixture holds.
fn field_pictures(name: &str) -> h264_field_pictures::Stream {
    h264_field_pictures::fixtures()
        .into_iter()
        .find(|(known, _)| *known == name)
        .unwrap_or_else(|| panic!("{name} is no stream of field pictures"))
        .1
}

#[test]
fn an_h264_recording_in_field_pictures_is_analysed_from_its_first_recovery_point() {
    // Each P field lists 7 or 8 fields, more than the file holds up to the fourth frame.
    let name = "h264-field-pictures-from-a-recovery-point";
    let (decoded, notes) = decoded(&format!("{name}.h264"));
    // No picture is shown before the first.
    assert!(!notes.start_left_out() && !notes.start_possibly_left_out());
    let levels = field_pictures(name).levels();
    assert_eq!(decoded.len(), levels.len());
    let (width, height) = h264_field_pictures::SIZE;
    for (index, (frame, (top, bottom))) in decoded.iter().zip(levels).enumerate() {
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
fn a_field_lost_after_a_recovery_point_ends_the_decoding() {
    // Both fields of a frame have one frame number, so the numbers show no gap. FFmpeg drops the
    // frame and logs that the next field lists a picture it does not hold. In the first two files the
    // stream can still hold pictures from before the start then, and in the last it keeps one frame.
    // In the second the message is about the bottom field of the frame that lost its top field.
    for name in [
        "damaged-h264-field-pictures-field-lost-at-the-start",
        "damaged-h264-field-pictures-top-field-lost-at-the-start",
        "damaged-h264-field-pictures-field-lost-later",
    ] {
        let (_, error) = error_of(&format!("{name}.h264"));
        let DecodeError::Damaged { message, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert!(
            message.contains("Missing reference picture"),
            "{name}: {message}"
        );
    }
}

#[test]
fn the_length_of_the_start_left_out_is_noted_where_the_file_states_it() {
    // At 25 frames per second one frame lasts 3,600 ticks of a transport stream. The second
    // packet of each stream holds frame 4 and the B pictures after it start at frame 1.
    for (name, frames) in [
        ("h264-open-groups-cut-inside.ts", Some(11)),
        ("h264-open-groups-cut-at-frame-12.ts", Some(3)),
        ("h264-closed-groups-cut-inside.ts", Some(11)),
        ("hevc-open-groups-cut-inside.ts", Some(11)),
        ("hevc-closed-groups-cut-inside.ts", Some(11)),
        ("h264-interlaced-open-groups-cut-inside.ts", Some(11)),
        ("h264-open-groups.ts", None),
        ("hevc-open-groups.ts", None),
        // The edit list says itself where the video starts.
        ("h264-open-groups-cut-at-frame-12.mp4", None),
    ] {
        let (_, notes) = decoded(name);
        assert_eq!(
            notes.start_left_out_length.map(|length| length.pts),
            frames.map(|frames: i64| frames * 3_600),
            "{name}"
        );
    }
}

#[test]
fn an_h264_recording_in_a_closed_group_is_analysed_from_its_first_idr_picture() {
    let whole = frames("h264-closed-groups.ts", &once());
    let name = "h264-closed-groups-cut-inside.ts";
    let (cut, notes) = decoded(name);
    assert_frames_from(name, &cut, &whole, 12);
    assert_eq!(notes.packets_before_the_first_random_access_picture, 11);
    assert_eq!(notes.leading_pictures_left_out, None);
}

#[test]
fn an_hevc_recording_in_an_open_group_is_analysed_from_its_first_clean_random_access_picture() {
    // The three pictures after the clean random access picture of frame 12 are skipped leading
    // pictures, which FFmpeg does not decode after the first picture of a stream.
    let whole = frames("hevc-open-groups.ts", &once());
    let name = "hevc-open-groups-cut-inside.ts";
    let (cut, notes) = decoded(name);
    assert_frames_from(name, &cut, &whole, 12);
    assert_eq!(notes.packets_before_the_first_random_access_picture, 8);
    assert_eq!(
        notes.leading_pictures_left_out,
        Some(LeadingPictures::Counted(3))
    );
}

#[test]
fn an_hevc_recording_in_a_closed_group_is_analysed_from_its_first_idr_picture() {
    let whole = frames("hevc-closed-groups.ts", &once());
    let name = "hevc-closed-groups-cut-inside.ts";
    let (cut, notes) = decoded(name);
    assert_frames_from(name, &cut, &whole, 12);
    assert_eq!(notes.packets_before_the_first_random_access_picture, 11);
    assert_eq!(notes.leading_pictures_left_out, None);
}

#[test]
fn a_recording_without_a_picture_that_decoding_can_start_at_gets_no_verdict() {
    // The stream's only IDR picture is cut off, and no recovery point message follows.
    assert_eq!(
        not_read("h264-without-a-start.ts"),
        "an H.264 stream that starts inside a longer stream and holds no picture that decoding \
         can start at: no IDR picture, and no picture of I slices after a recovery point \
         message that says the pictures from it on are shown whole and exact, whose parameter \
         sets the file carries up to it"
    );
}

#[test]
fn the_packets_left_out_are_noted_from_the_first_frame_on() {
    let mut video = open("h264-open-groups-cut-inside.ts", &once());
    assert_eq!(
        video.notes().packets_before_the_first_random_access_picture,
        8
    );
    assert!(video.next().is_some_and(|frame| frame.is_ok()));
    assert_eq!(
        video.notes().packets_before_the_first_random_access_picture,
        8
    );
}

#[test]
fn damage_after_the_first_random_access_picture_ends_the_decoding() {
    // The open copy without the P picture of frame 16. The frames before it in display order
    // come out, and the gap in the frame numbers ends the decoding.
    let (decoded, error) = error_of("damaged-h264-open-groups-cut-inside.ts");
    let DecodeError::Damaged { message, .. } = error else {
        panic!("damaged-h264-open-groups-cut-inside.ts gives {error:?}");
    };
    assert!(
        message.contains("at least one frame is missing"),
        "{message}"
    );
    assert!(decoded < 12, "{decoded}");
}

#[test]
fn an_error_while_the_file_opens_that_the_start_does_not_explain_ends_the_decoding() {
    // The open HEVC copy as a bare stream that ends with an access unit delimiter and no picture.
    // FFmpeg's parser logs it while the file opens, and no decoder logs it again.
    let name = "hevc-open-groups-cut-inside-ending-with-an-access-unit-delimiter.hevc";
    let (decoded, error) = error_of(name);
    let DecodeError::Damaged { message, .. } = error else {
        panic!("{name} gives {error:?}");
    };
    assert!(
        message.contains("missing picture in access unit with size 7"),
        "{message}"
    );
    assert_eq!(decoded, 0);
}

#[test]
fn the_fields_of_an_interlaced_h264_recording_are_shown_from_its_first_recovery_point() {
    // The open H.264 stream coded as interlaced frames, top field first, from its second packet.
    // The three B pictures after the I picture of frame 12 have the PES times 169200, 165600 and
    // 172800, before the 176400 of the I picture, and FFmpeg shows none of them.
    let mut shown = PresentedVideo::open_with(
        fixture("h264-interlaced-open-groups-cut-inside.ts"),
        &once(),
        Presentation::SpatialBobRepeat,
    )
    .unwrap();
    for index in 0..24 {
        let frame = shown.next().expect("24 fields").unwrap();
        assert_eq!(frame.timestamp().pts, 176_400 + index * 1_800);
    }
    assert!(shown.next().is_none());
    assert_eq!(shown.end().unwrap().pts, 219_600);
}

#[test]
fn an_h264_recording_in_avi_is_analysed_from_its_first_recovery_point() {
    // The open copy from the second packet in AVI, whose index lists the packets left out too.
    let whole = frames("h264-open-groups.ts", &once());
    let name = "h264-open-groups-cut-inside.avi";
    let (cut, notes) = decoded(name);
    assert_frames_from(name, &cut, &whole, 12);
    assert_eq!(notes.packets_before_the_first_random_access_picture, 8);
}

#[test]
fn an_edit_list_that_starts_at_the_first_random_access_picture_is_applied() {
    // The copy from the I picture of frame 12 in MP4. The edit list starts at the time of that
    // picture, after the B pictures that FFmpeg leaves out.
    let whole = frames("h264-open-groups.ts", &once());
    let name = "h264-open-groups-cut-at-frame-12.mp4";
    let (cut, notes) = decoded(name);
    assert_frames_from(name, &cut, &whole, 12);
    assert_eq!(
        notes.leading_pictures_left_out,
        Some(LeadingPictures::Counted(3))
    );
}

#[test]
fn an_edit_list_that_shows_the_video_from_before_the_first_random_access_picture_gets_no_verdict() {
    // The copy from the second packet in MP4, with the packets before the I picture of frame 12.
    // Its edit list starts at the time of the first of them.
    assert_eq!(
        not_read("h264-open-groups-cut-inside.mp4"),
        "an edit list that shows the video track from before the first picture that decoding can \
         start at, in a stream that starts inside a longer stream, so FFmpeg does not decode every \
         frame the list shows"
    );
}
