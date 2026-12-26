//! VVC streams of which FFmpeg leaves out pictures without a message, which the notes count. Why:
//! `docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.

use seizurecheck_decode::{DroppedPictures, LeadingPictures, Options};

use crate::{decoded, frames, once};

#[test]
fn the_pictures_that_a_new_sequence_says_to_leave_out_are_counted() {
    let whole = frames("vvc.mp4", &once());
    // Frames 19 to 23 wait to be shown when the second sequence starts. FFmpeg keeps frame 23, which has the
    // same order count as the picture that starts it.
    let kept: Vec<usize> = (0..19).chain(23..48).collect();
    for name in [
        "vvc-joined-without-the-pictures-that-wait.mp4",
        "vvc-joined-without-the-pictures-that-wait.ts",
    ] {
        let (joined, notes) = decoded(name);
        assert_eq!(joined.len(), kept.len(), "{name}");
        for (frame, &index) in joined.iter().zip(&kept) {
            assert_eq!(
                frame.pixels(),
                whole[index].pixels(),
                "{name}, frame {index}"
            );
        }
        let place = joined[20].timestamp();
        let dropped = DroppedPictures {
            count: 4,
            places: 1,
            first: place,
            last: place,
        };
        assert_eq!(notes.dropped_pictures, Some(dropped), "{name}");
        assert_eq!(notes.leading_pictures_left_out, None, "{name}");
    }
}

#[test]
fn the_leading_pictures_after_the_end_of_a_sequence_are_counted() {
    let (joined, notes) = decoded("vvc-joined-after-an-end-of-sequence.ts");
    // The clean random access picture is shown after 16 pictures of the first sequence, all of which come
    // back.
    assert_eq!(joined.len(), 18);
    let dropped = notes.dropped_pictures.expect("dropped pictures");
    assert_eq!((dropped.count, dropped.places), (15, 1));
    assert_eq!(dropped.first, joined[16].timestamp());
    assert_eq!(notes.leading_pictures_left_out, None);
}

#[test]
fn the_pictures_left_out_at_the_start_are_counted_apart() {
    let (whole, _) = decoded("vvc-joined-after-an-end-of-sequence.ts");
    for (name, left_out, kept) in [
        (
            "vvc-from-a-clean-random-access-picture.ts",
            LeadingPictures::Counted(15),
            2,
        ),
        // The refresh picture itself comes before the recovery point.
        (
            "vvc-from-a-gradual-decoding-refresh-picture.ts",
            LeadingPictures::BeforeTheRecoveryPoint(16),
            1,
        ),
    ] {
        let (shown, notes) = decoded(name);
        assert_eq!(shown.len(), kept, "{name}");
        for (frame, same) in shown.iter().rev().zip(whole.iter().rev()) {
            assert_eq!(frame.pixels(), same.pixels(), "{name}");
        }
        assert_eq!(notes.leading_pictures_left_out, Some(left_out), "{name}");
        assert_eq!(notes.dropped_pictures, None, "{name}");
    }
}

#[test]
fn a_stream_whose_pictures_all_come_back_has_no_note() {
    for name in ["vvc.mp4", "vvc-first-time-alone.ts"] {
        let (_, notes) = decoded(name);
        assert_eq!(notes.dropped_pictures, None, "{name}");
        assert_eq!(notes.leading_pictures_left_out, None, "{name}");
    }
}

#[test]
fn a_decoder_with_threads_counts_the_same() {
    let name = "vvc-joined-without-the-pictures-that-wait.mp4";
    let options = Options {
        decode_threads: 4,
        ..once()
    };
    let mut video = crate::open(name, &options);
    assert!(video.by_ref().all(|frame| frame.is_ok()));
    assert_eq!(
        video.notes().dropped_pictures,
        decoded(name).1.dropped_pictures
    );
}
