//! MPEG recordings cut out of a longer stream: psecheck leaves out the packets before the first
//! sequence header and a last picture that stops before its last macroblock row, and decodes
//! the pictures between them as the whole stream would.
//!
//! Most fixtures are cut from `mpeg2.m2v`, whose nine packets `stuffing.rs` lists. Its groups
//! start at the frames 0, 3 and 7. The second and the third group each show a B picture before
//! their I picture, so the frames are, in the order shown and by packet: 0, 2, 1; 4, 3, 6, 5;
//! 8, 7. `tests/fixtures/generate.sh` says where each copy is cut.

use crate::{error_of, fixture, frames, once};
use psecheck_core::frame::Frame;
use psecheck_decode::{DecodeError, Notes, VideoFile, ZeroStuffing};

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

/// Checks that a cut copy decodes to the frames `kept` of the file it was cut from.
fn assert_frames_of(name: &str, cut: &[Frame], whole: &[Frame], kept: &[usize]) {
    assert_eq!(cut.len(), kept.len(), "{name}");
    for (frame, &index) in cut.iter().zip(kept) {
        assert_eq!(
            frame.pixels(),
            whole[index].pixels(),
            "{name}, frame {index}"
        );
    }
}

#[test]
fn a_recording_is_analysed_from_its_first_sequence_header() {
    let whole = frames("mpeg2.m2v", &once());
    // The copy starts with the P picture of the first group and its B picture. The second
    // group's B picture predicts from that P picture, so FFmpeg leaves it out, and the I
    // picture of the group is the first frame.
    let (cut, notes) = decoded("cut-at-the-start.m2v");
    assert_frames_of("cut-at-the-start.m2v", &cut, &whole, &[4, 5, 6, 7, 8]);
    assert_eq!(notes.packets_before_the_first_sequence_header, 2);
    assert_eq!(notes.b_pictures_without_a_forward_reference, 1);
    assert!(!notes.last_picture_cut_short);
}

#[test]
fn a_last_picture_that_stops_before_its_last_row_is_left_out() {
    let whole = frames("mpeg2.m2v", &once());
    // The last packet holds the B picture shown before the last I picture.
    let (cut, notes) = decoded("cut-in-the-last-picture.m2v");
    assert_frames_of(
        "cut-in-the-last-picture.m2v",
        &cut,
        &whole,
        &[0, 1, 2, 3, 4, 5, 6, 8],
    );
    assert!(notes.last_picture_cut_short);
    assert_eq!(notes.packets_before_the_first_sequence_header, 0);
    // A stream of six pictures of three macroblock rows that stops between the second and the
    // third slice of its last picture. FFmpeg alone would decode that picture without an error.
    let (cut, notes) = decoded("cut-before-the-last-row.m2v");
    assert_eq!(cut.len(), 5);
    assert!(notes.last_picture_cut_short);
}

#[test]
fn a_recording_cut_at_both_ends_is_analysed_between_the_cuts() {
    let whole = frames("mpeg2.m2v", &once());
    // The copy starts inside the last slice of the P picture of the first group and stops
    // inside the B picture of the last. FFmpeg's parser gives the rest of the slice and the B
    // picture after it as one packet.
    let (cut, notes) = decoded("cut-at-both-ends.m2v");
    assert_frames_of("cut-at-both-ends.m2v", &cut, &whole, &[4, 5, 6, 8]);
    assert_eq!(notes.packets_before_the_first_sequence_header, 1);
    assert_eq!(notes.b_pictures_without_a_forward_reference, 1);
    assert!(notes.last_picture_cut_short);
}

#[test]
fn a_transport_stream_cut_at_both_ends_is_analysed_between_the_cuts() {
    // The same groups in a transport stream without transport packets at its two ends. The
    // stream starts with the B picture of the first group, and the rest is as above.
    let (cut, notes) = decoded("cut-at-both-ends.ts");
    assert_eq!(cut.len(), 4);
    assert_eq!(notes.packets_before_the_first_sequence_header, 1);
    assert_eq!(notes.b_pictures_without_a_forward_reference, 1);
    assert!(notes.last_picture_cut_short);
    // The container times the frames. The I picture of the last group comes one frame late:
    // the B picture shown before it is the one left out.
    let times: Vec<i64> = cut.iter().map(|frame| frame.timestamp().pts).collect();
    assert_eq!(
        times
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .collect::<Vec<_>>(),
        [3600, 3600, 7200]
    );
}

#[test]
fn a_constant_bit_rate_recording_that_stops_inside_a_picture_ends_in_its_zero_bytes() {
    // `mpeg2-constant-bit-rate.m2v` cut in the first slice of its last picture. The zero bytes
    // after the picture before it are the last bytes of the stream that is left. The picture
    // that is cut is the first one shown of its group, and its temporal reference says so:
    // no picture is missing where the zero bytes are, and they count as stuffing with those
    // of the six pictures before.
    let whole = frames("mpeg2-constant-bit-rate.m2v", &once());
    let name = "cut-in-the-last-picture-at-a-constant-bit-rate.m2v";
    let (cut, notes) = decoded(name);
    assert_frames_of(name, &cut, &whole, &[0, 1, 2, 3, 4, 5, 6, 8]);
    assert!(notes.last_picture_cut_short);
    assert_eq!(
        notes.zero_stuffing,
        Some(ZeroStuffing {
            pictures: 7,
            first_byte: Some(290),
        })
    );
}

#[test]
fn zeros_for_a_picture_shown_before_one_that_is_analysed_are_no_end_of_a_recording() {
    // `mpeg2-constant-bit-rate.m2v` with zeros in place of the B picture of its second group
    // that is shown before the group's P picture, and cut in the picture after it. The picture
    // that is cut starts a group, so the P picture is shown before it, and its temporal
    // reference shows that a picture before it is missing.
    let (decoded, error) = error_of("unproven-zeros-for-a-b-picture-before-a-cut-last-picture.m2v");
    assert_eq!(decoded, 3);
    assert_eq!(
        error.to_string(),
        "psecheck does not read the layout of the video at frame 4, at or shortly before the \
         packet at byte 2750: zero bytes follow the last slice of a picture, and the stream does \
         not show that they are stuffing: a picture overwritten with zeros looks the same"
    );
}

#[test]
fn zeros_in_place_of_the_last_picture_leave_a_stream_that_stops_one_picture_earlier() {
    // The last packet of `mpeg1.m1v` holds the B picture shown before the last I picture. With
    // zeros in its place the I picture is shown after a gap in the numbers, as in a recording
    // that stops before the B picture. Nothing shows that the zeros are stuffing, and no
    // interpretation says so.
    let whole = frames("mpeg1.m1v", &once());
    let name = "accepted-zeros-for-the-last-picture.m1v";
    let (zeroed, notes) = decoded(name);
    assert_frames_of(name, &zeroed, &whole, &[0, 1, 2, 3, 4, 5, 6, 8]);
    assert_eq!(notes.zero_stuffing, None);
}

#[test]
fn a_recording_that_starts_at_a_group_header_is_analysed_from_the_next_sequence_header() {
    // The sequence header that loaded the flat intra matrix of the first group is gone. FFmpeg
    // takes the decoder configuration from the next header, which has the default matrices, and
    // its decoder would read the first group with them. The Matroska track stores no
    // configuration either.
    let joined = frames("mpeg2-joined.m2v", &once());
    for name in [
        "cut-before-a-group-header.m2v",
        "cut-before-a-group-header.mkv",
    ] {
        let (cut, notes) = decoded(name);
        assert_frames_of(name, &cut, &joined, &[6, 7, 8]);
        assert_eq!(notes.packets_before_the_first_sequence_header, 3, "{name}");
        assert_eq!(notes.b_pictures_without_a_forward_reference, 0, "{name}");
    }
}

#[test]
fn a_first_packet_without_a_sequence_header_is_read_with_the_one_its_container_stores() {
    // The same packets in a Matroska track that stores the sequence header with the flat
    // matrix. The file holds every table, so nothing is left out.
    let flat = frames("mpeg2-joined-with-other-quantiser-matrices.m2v", &once());
    let joined = frames("mpeg2-joined.m2v", &once());
    let name = "mpeg2-first-sequence-header-only-in-the-container.mkv";
    let (stored, notes) = decoded(name);
    assert_eq!(stored.len(), 6);
    assert_frames_of(name, &stored[..3], &flat, &[6, 7, 8]);
    assert_frames_of(name, &stored[3..], &joined, &[6, 7, 8]);
    assert_eq!(notes.packets_before_the_first_sequence_header, 0);
}

#[test]
fn colours_that_only_a_later_sequence_header_states_end_the_decoding() {
    // The first group of that track, three pictures whose stored sequence header states no
    // colours, before a sequence that states BT.709 in a sequence display extension. FFmpeg
    // tags the first two frames as the stored header says and the third as BT.709: it hands
    // that frame out after it has read the later header. The decoding ends where the tags
    // change, so no frame of the first group is read with the colours of the later header.
    let (decoded, error) = error_of("unproven-colours-only-in-a-later-sequence-header.mkv");
    assert_eq!(decoded, 2);
    let DecodeError::Changed {
        property, from, to, ..
    } = error
    else {
        panic!("the change of colour tags gives {error:?}");
    };
    assert_eq!(
        (property, from.as_str(), to.as_str()),
        (
            "the colour tags",
            "primaries not stated, transfer function not stated, matrix not stated, range narrow",
            "primaries bt709, transfer function bt709, matrix bt709, range narrow"
        )
    );
}
