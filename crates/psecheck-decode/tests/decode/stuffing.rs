//! Zero bytes after the last slice of an MPEG-1 picture: stuffing that the groups of pictures
//! show to be stuffing decodes, and every other file with zeros there is refused: psecheck
//! cannot tell them from a picture overwritten with zeros.
//!
//! The fixtures are copies of `mpeg1.m1v`: three groups of pictures at time codes 00:00:00:00,
//! 00:00:00:03 and 00:00:00:07. In the order the stream stores them, its nine packets hold
//! these pictures, by temporal reference and type: 0 I, 2 P, 1 B; 1 I, 0 B, 3 P, 2 B; 1 I, 0 B.
//! Each picture has two slices. `tests/fixtures/generate.sh` says what each copy changes.

use crate::{damage, fixture, frames, not_read, once};
use psecheck_decode::{LeftOutStuffing, VideoFile};

/// What psecheck says of zero bytes that the stream does not show to be stuffing.
const UNPROVEN: &str = "zero bytes follow the last slice of a picture, and the stream does not \
                        show that they are stuffing: a picture overwritten with zeros looks the \
                        same";

#[test]
fn zero_stuffing_that_the_next_group_confirms_is_no_damage() {
    // 324 zero bytes after the last picture of the first group, as in the clip of issue 38,
    // and after the second picture of the second group. The time code of the group after
    // each is the group's own plus its pictures.
    let plain = frames("mpeg1.m1v", &once());
    assert_eq!(plain.len(), 9);
    for name in [
        "mpeg1-zero-stuffing-after-the-last-slice.m1v",
        "mpeg1-zero-stuffing-in-the-middle-of-a-group.m1v",
    ] {
        let stuffed = frames(name, &once());
        assert_eq!(stuffed.len(), 9, "{name}");
        for (stuffed, plain) in stuffed.iter().zip(&plain) {
            assert_eq!(stuffed.pixels(), plain.pixels(), "{name}");
            assert_eq!(stuffed.timestamp(), plain.timestamp(), "{name}");
        }
    }
}

#[test]
fn zero_stuffing_that_nothing_confirms_is_refused() {
    // Nothing after the last group counts its pictures.
    for name in [
        "unproven-zero-stuffing-in-the-last-group.m1v",
        "unproven-zero-stuffing-after-the-last-picture.m1v",
    ] {
        assert_eq!(not_read(name), UNPROVEN, "{name}");
    }
}

#[test]
fn zeros_in_place_of_a_whole_joined_clip_or_a_sequence_end_code_are_stuffing() {
    // With the zeros left out, both files are the join without the middle clip byte for byte:
    // a stream the standard allows, which every player shows the same. The groups of pictures
    // cannot tell them apart, so they get a verdict, with the stuffing listed as left out.
    let joined = frames("mpeg1-joined.m1v", &once());
    assert_eq!(joined.len(), 9);
    for name in [
        "accepted-zeros-for-a-joined-clip.m1v",
        "accepted-zeros-for-a-sequence-end-code.m1v",
    ] {
        let stuffed = frames(name, &once());
        assert_eq!(stuffed.len(), 9, "{name}");
        for (stuffed, joined) in stuffed.iter().zip(&joined) {
            assert_eq!(stuffed.pixels(), joined.pixels(), "{name}");
            assert_eq!(stuffed.timestamp(), joined.timestamp(), "{name}");
        }
    }
}

#[test]
fn zeros_in_place_of_the_last_picture_with_a_time_code_to_match_are_stuffing() {
    // I0 P1 and zeros where P2 was, with the next group's time code set to count two pictures:
    // with the zeros left out, a stream the standard allows, of five pictures.
    let frames = frames(
        "accepted-zeros-and-a-matching-time-code-for-the-last-picture.m1v",
        &once(),
    );
    assert_eq!(frames.len(), 5);
}

#[test]
fn the_notes_count_the_stuffing_left_out_and_where_the_first_is() {
    // The stuffing follows the third packet of mpeg1.m1v, which starts at byte 452.
    let notes = |name| {
        let mut video = VideoFile::open(fixture(name)).expect("the fixture opens");
        for frame in &mut video {
            frame.expect("the fixture decodes");
        }
        video.notes().left_out_stuffing
    };
    assert_eq!(
        notes("mpeg1-zero-stuffing-after-the-last-slice.m1v"),
        Some(LeftOutStuffing {
            pictures: 1,
            first_byte: Some(452),
        })
    );
    assert_eq!(notes("mpeg1.m1v"), None);
}

#[test]
fn bits_after_the_last_slice_of_an_mpeg1_picture_that_are_not_all_zero_are_damage() {
    // The same 324 bytes with every bit set, and with only the first bit set.
    for name in [
        "damaged-bits-after-the-last-slice.m1v",
        "damaged-bit-in-the-stuffing-after-the-last-slice.m1v",
    ] {
        let message = damage(name);
        assert!(message.contains("end mismatch"), "{name}: {message}");
    }
}

#[test]
fn a_picture_overwritten_with_zeros_is_refused() {
    // The zeros follow the last slice of the picture before, and its group does not count its
    // pictures.
    for name in [
        "damaged-zeros-for-a-picture-in-the-middle-of-a-group.m1v",
        "damaged-zeros-for-the-first-picture-of-a-group.m1v",
        "damaged-zeros-for-the-last-picture-of-a-group.m1v",
        "damaged-zeros-for-a-whole-group.m1v",
        "damaged-zeros-for-two-pictures.m1v",
        "damaged-zeros-for-the-last-picture.m1v",
        // The time code counts what is left, but the B picture after the zeros would be shown
        // before the I picture that its temporal reference puts first.
        "damaged-zeros-and-a-matching-time-code-before-a-b-picture.m1v",
    ] {
        assert_eq!(not_read(name), UNPROVEN, "{name}");
    }
}

#[test]
fn a_sequence_header_overwritten_with_zeros_is_refused() {
    // The zeros follow the last picture of the first group, and the groups count every picture,
    // but a group header follows them: a sequence header with other quantiser matrices may
    // have been there.
    assert_eq!(
        not_read("damaged-zeros-for-a-sequence-header.m1v"),
        UNPROVEN
    );
}

#[test]
fn a_slice_overwritten_with_zeros_is_refused() {
    // Zeros in place of the first slice leave a picture whose first slice starts at its second
    // row. Zeros in place of the second follow the first slice, and the groups still count
    // every picture, so they are left out; FFmpeg then reads the first slice past its end.
    let message = damage("damaged-zeros-for-the-first-slice-of-a-picture.m1v");
    assert!(
        message.contains("first slice does not start at its first macroblock"),
        "{message}"
    );
    let message = damage("damaged-zeros-for-the-last-slice-of-a-picture.m1v");
    assert!(message.contains("overread"), "{message}");
}
