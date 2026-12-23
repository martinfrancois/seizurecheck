//! HEVC streams that go on with a new coded video sequence, as where a file joins two recordings:
//! FFmpeg drops pictures there without a message, and the notes count them. Why:
//! `docs/adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md`.
//!
//! Each file is the stream of 24 frames whose packets hold the frames 0, 4, 2, 1, 3, 8, 6, 5, 7, 12,
//! 10, 9, 11 and those after them in decoding order, with a new sequence at frame 12.

use seizurecheck_core::frame::Timestamp;
use seizurecheck_decode::{DroppedPictures, Notes, Options, VideoFile};

use crate::{decoded, fixture, frames, once};

/// Checks that a joined file decodes to the frames of the whole stream but for `dropped`, the frames
/// right before frame 12.
fn assert_dropped(name: &str, dropped: usize) {
    let whole = frames("hevc-open-groups.ts", &once());
    let (joined, notes) = decoded(name);
    let kept: Vec<usize> = (0..12 - dropped).chain(12..24).collect();
    assert_eq!(joined.len(), kept.len(), "{name}");
    for (frame, &index) in joined.iter().zip(&kept) {
        assert_eq!(
            frame.pixels(),
            whole[index].pixels(),
            "{name}, frame {index}"
        );
    }
    let place = joined[12 - dropped].timestamp();
    assert_eq!(notes.dropped_pictures, Some(at_one_place(dropped, place)));
    assert_eq!(notes.leading_pictures_left_out, None, "{name}");
}

fn at_one_place(count: usize, place: Timestamp) -> DroppedPictures {
    DroppedPictures {
        count: count as u64,
        places: 1,
        first: place,
        last: place,
    }
}

#[test]
fn the_leading_pictures_of_a_broken_link_access_picture_are_counted() {
    // Frames 9, 10 and 11 can predict from before the join.
    assert_dropped("hevc-joined-at-a-broken-link.hevc", 3);
    assert_dropped("hevc-joined-at-a-broken-link.ts", 3);
}

#[test]
fn the_pictures_that_waited_at_the_end_of_a_sequence_are_counted_too() {
    // Frames 7 and 8 were decoded and not yet shown.
    assert_dropped("hevc-joined-after-an-end-of-sequence.hevc", 5);
}

#[test]
fn an_end_of_a_sequence_that_ffmpeg_overlooks_drops_nothing() {
    let (frames, notes) = decoded("hevc-end-of-sequence-behind-a-delimiter.hevc");
    assert_eq!(frames.len(), 24);
    assert_eq!(notes.dropped_pictures, None);
}

#[test]
fn a_picture_that_the_edit_list_leaves_out_is_not_counted() {
    // Of the dropped frames 9, 10 and 11 the edit shows two. No frame comes after them.
    let (shown, notes) = decoded("hevc-joined-behind-the-end-of-the-edit.mp4");
    assert_eq!(shown.len(), 9);
    let place = shown[8].timestamp();
    assert_eq!(notes.dropped_pictures, Some(at_one_place(2, place)));

    let (shown, notes) = decoded("hevc-joined-before-the-start-of-the-edit.mp4");
    assert_eq!(shown.len(), 12);
    assert_eq!(notes.dropped_pictures, None);
}

#[test]
fn a_decoder_with_threads_counts_the_same() {
    for name in [
        "hevc-joined-at-a-broken-link.hevc",
        "hevc-joined-after-an-end-of-sequence.hevc",
        "hevc-end-of-sequence-behind-a-delimiter.hevc",
        "hevc-joined-behind-the-end-of-the-edit.mp4",
        "hevc-joined-before-the-start-of-the-edit.mp4",
    ] {
        let options = Options {
            decode_threads: 4,
            ..once()
        };
        assert_eq!(
            notes_of(name, &options).expect(name).dropped_pictures,
            decoded(name).1.dropped_pictures,
            "{name}"
        );
    }
}

/// The notes at the end of a file, `None` where it does not decode.
fn notes_of(name: &str, options: &Options) -> Option<Notes> {
    let mut video = VideoFile::open_with(fixture(name), options).ok()?;
    video
        .by_ref()
        .all(|frame| frame.is_ok())
        .then(|| video.notes())
}

#[test]
fn no_other_fixture_drops_a_picture() {
    let mut read = 0;
    for entry in std::fs::read_dir(fixture("")).expect("the fixtures") {
        let name = entry.expect("a fixture").file_name();
        let name = name.to_str().expect("a name in UTF-8");
        if !name.contains("hevc") || name.starts_with("hevc-joined-") {
            continue;
        }
        if let Some(notes) = notes_of(name, &once()) {
            read += 1;
            assert_eq!(notes.dropped_pictures, None, "{name}");
        }
    }
    assert!(read > 20, "{read} HEVC fixtures decode");
}
