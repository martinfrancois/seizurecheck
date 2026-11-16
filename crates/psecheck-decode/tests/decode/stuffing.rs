//! Zero bytes after the last slice of an MPEG-1 or MPEG-2 picture: where the pictures shown
//! around them are numbered without a gap they are stuffing and the file decodes, and every
//! other file with zeros there is refused: psecheck cannot tell them from a picture overwritten
//! with zeros.
//!
//! Most fixtures are copies of `mpeg1.m1v` or `mpeg2.m2v`: three groups of pictures at time
//! codes 00:00:00:00, 00:00:00:03 and 00:00:00:07. In the order the stream stores them, its
//! nine packets hold these pictures, by temporal reference and type: 0 I, 2 P, 1 B; 1 I, 0 B,
//! 3 P, 2 B; 1 I, 0 B. Each picture has two slices. `tests/fixtures/generate.sh` says what each
//! copy changes.

use crate::{damage, fixture, frames, not_read, once};
use psecheck_decode::{VideoFile, ZeroStuffing};

/// What psecheck says of zero bytes that the stream does not show to be stuffing.
const UNPROVEN: &str = "zero bytes follow the last slice of a picture, and the stream does not \
                        show that they are stuffing: a picture overwritten with zeros looks the \
                        same";

#[test]
fn zero_stuffing_between_pictures_that_are_numbered_on_is_no_damage() {
    // 324 zero bytes after the last picture of the first group, as in the clip of issue 38,
    // after the second picture of the second group, before the last packet of the last group
    // and after it. The pictures shown after the zeros have the temporal references that
    // follow, and the stream ends with every picture the last group numbers.
    for (plain, stuffed) in [
        (
            "mpeg1.m1v",
            [
                "mpeg1-zero-stuffing-after-the-last-slice.m1v",
                "mpeg1-zero-stuffing-in-the-middle-of-a-group.m1v",
                "mpeg1-zero-stuffing-in-the-last-group.m1v",
                "mpeg1-zero-stuffing-after-the-last-picture.m1v",
            ]
            .as_slice(),
        ),
        (
            "mpeg2.m2v",
            [
                "mpeg2-zero-stuffing-after-the-last-slice.m2v",
                "mpeg2-zero-stuffing-in-the-middle-of-a-group.m2v",
            ]
            .as_slice(),
        ),
    ] {
        let plain = frames(plain, &once());
        assert_eq!(plain.len(), 9);
        for name in stuffed {
            let stuffed = frames(name, &once());
            assert_eq!(stuffed.len(), 9, "{name}");
            for (stuffed, plain) in stuffed.iter().zip(&plain) {
                assert_eq!(stuffed.pixels(), plain.pixels(), "{name}");
                assert_eq!(stuffed.timestamp(), plain.timestamp(), "{name}");
            }
        }
    }
}

#[test]
fn the_zero_stuffing_of_an_encoder_at_a_constant_bit_rate_is_no_damage() {
    // FFmpeg's MPEG-2 encoder at 200 kbit/s fills up 8 of the 9 pictures of this small stream.
    // The second picture is the first of them, and starts at byte 290.
    let name = "mpeg2-constant-bit-rate.m2v";
    let mut video = VideoFile::open(fixture(name)).expect("the fixture opens");
    let mut decoded = 0;
    for frame in &mut video {
        frame.expect("the fixture decodes");
        decoded += 1;
    }
    assert_eq!(decoded, 9);
    assert_eq!(
        video.notes().zero_stuffing,
        Some(ZeroStuffing {
            pictures: 8,
            first_byte: Some(290),
        })
    );
}

#[test]
fn zeros_in_place_of_a_whole_joined_clip_or_a_sequence_end_code_are_stuffing() {
    // Without the zeros, both files are the join without the middle clip byte for byte: a
    // stream the standard allows, which every player shows the same. The pictures around the
    // zeros are numbered without a gap and the time codes count them, so the files get a
    // verdict, with the zeros listed as read as stuffing.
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
    // without the zeros, a stream the standard allows, of five pictures.
    let frames = frames(
        "accepted-zeros-and-a-matching-time-code-for-the-last-picture.m1v",
        &once(),
    );
    assert_eq!(frames.len(), 5);
}

#[test]
fn the_notes_count_the_pictures_with_stuffing_and_say_where_the_first_is() {
    // The stuffing follows the third packet of mpeg1.m1v, which starts at byte 452.
    let notes = |name| {
        let mut video = VideoFile::open(fixture(name)).expect("the fixture opens");
        for frame in &mut video {
            frame.expect("the fixture decodes");
        }
        video.notes().zero_stuffing
    };
    assert_eq!(
        notes("mpeg1-zero-stuffing-after-the-last-slice.m1v"),
        Some(ZeroStuffing {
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
fn a_set_bit_far_into_the_zero_bytes_is_refused_although_ffmpeg_decodes_it() {
    // One set bit after 100 zero bytes. FFmpeg looks at the first 23 bits after the last
    // macroblock only.
    assert_eq!(
        not_read("damaged-bit-late-in-the-stuffing-after-the-last-slice.m1v"),
        "a slice has more bits after 23 zero bits in a row, which the standards allow only \
         before a start code. FFmpeg reads nothing after such zero bits in a slice"
    );
}

#[test]
fn zero_bytes_between_two_slices_that_are_too_few_for_a_picture_are_no_damage() {
    // 16 zero bytes between the two slices of the sixth picture of mpeg2.m2v. The headers of an
    // MPEG-2 picture take 17, so no other picture can have started there.
    let name = "mpeg2-zero-stuffing-between-two-slices.m2v";
    let plain = frames("mpeg2.m2v", &once());
    let stuffed = frames(name, &once());
    assert_eq!(stuffed.len(), 9);
    for (stuffed, plain) in stuffed.iter().zip(&plain) {
        assert_eq!(stuffed.pixels(), plain.pixels());
        assert_eq!(stuffed.timestamp(), plain.timestamp());
    }
    // The pictures' numbers had nothing to show, so no interpretation is listed.
    let mut video = VideoFile::open(fixture(name)).expect("the fixture opens");
    for frame in &mut video {
        frame.expect("the fixture decodes");
    }
    assert_eq!(video.notes().zero_stuffing, None);
}

#[test]
fn zeros_from_the_middle_of_a_picture_to_the_middle_of_the_next_are_refused() {
    // Zeros from the second slice of one P picture to the second slice of the next. FFmpeg
    // decodes one picture out of the two halves that are left, with no error.
    assert_eq!(
        not_read("damaged-zeros-from-the-middle-of-a-picture-to-the-middle-of-the-next.m2v"),
        "as many zero bytes stand between two slices of a picture as the headers of a picture \
         take, where psecheck cannot tell stuffing from the end of one picture and the start \
         of the next overwritten with zeros"
    );
}

#[test]
fn a_stream_cut_short_after_zero_stuffing_is_refused_for_the_cut() {
    // The zero bytes after the picture before the last wait for the last picture, which stops
    // in its first slice. The file is refused for the cut, not for the zero bytes.
    assert_eq!(
        damage("damaged-constant-bit-rate-cut-in-the-last-picture.m2v"),
        "the last macroblock row of a picture has no slice: the picture is cut short"
    );
}

#[test]
fn a_picture_overwritten_with_zeros_is_refused() {
    // The zeros follow the last slice of the picture before. Neither the numbers of the pictures
    // shown after them nor the next group's time code count on.
    for name in [
        "damaged-zeros-for-a-picture-in-the-middle-of-a-group.m1v",
        "damaged-zeros-for-a-picture-in-the-middle-of-a-group.m2v",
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
    // Zeros in place of the first slice follow the picture header. Zeros in place of the second
    // follow the first slice, and the pictures around them are numbered without a gap, so they
    // read as stuffing; FFmpeg then finds no macroblocks for the second row.
    assert_eq!(
        not_read("damaged-zeros-for-the-first-slice-of-a-picture.m1v"),
        "4 or more zero bytes follow a picture header, where psecheck cannot tell stuffing from \
         a part of the stream overwritten with zeros"
    );
    let message = damage("damaged-zeros-for-the-last-slice-of-a-picture.m1v");
    assert!(message.contains("MVs not available"), "{message}");
}
