//! MP4 edit lists, which seizurecheck applies to the frames of the video track itself. Why:
//! `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.
//!
//! The fixtures hold 18 frames at 25 frames per second with B-frames. The even frames before
//! frame 8 are white and all others are black, and frame n is shown from 40 * (n + 1) ms of the
//! media.

use seizurecheck_core::frame::{Pixels, Timestamp};
use seizurecheck_decode::{DecodeError, VideoFile};

use crate::{ending, error_of, fixture, not_read, once};

/// A time in microseconds, which every time of the fixtures is a whole number of.
fn microseconds(timestamp: Timestamp) -> i64 {
    let ticks = i128::from(timestamp.pts) * i128::from(timestamp.time_base.numerator()) * 1_000_000;
    let denominator = i128::from(timestamp.time_base.denominator());
    assert_eq!(ticks % denominator, 0, "{timestamp:?}");
    i64::try_from(ticks / denominator).expect("a time that fits")
}

/// Whether a frame is white: the mean of its luma samples, which the encoder keeps near 235 or
/// 16, is above the middle.
fn white(pixels: &Pixels) -> bool {
    match pixels {
        Pixels::PlanarYCbCr { y, .. } => {
            let sum: u64 = y.iter().map(|&sample| u64::from(sample)).sum();
            sum / y.len() as u64 > 125
        }
        Pixels::PlanarYCbCr8 { y, .. } => {
            let sum: u64 = y.iter().map(|&sample| u64::from(sample)).sum();
            sum / y.len() as u64 > 125
        }
        Pixels::PackedRgb(_) => panic!("a Y'CbCr frame"),
    }
}

/// The start of every frame in microseconds, whether it is white, and the end of the last
/// frame.
fn shown(name: &str) -> (Vec<(i64, bool)>, i64) {
    let mut video = VideoFile::open_with(fixture(name), &once())
        .unwrap_or_else(|error| panic!("{name} does not open: {error}"));
    let frames = video
        .by_ref()
        .map(|frame| {
            let frame = frame.unwrap_or_else(|error| panic!("{name} does not decode: {error}"));
            (microseconds(frame.timestamp()), white(frame.pixels()))
        })
        .collect();
    let end = video.end().expect("an end");
    (frames, microseconds(end))
}

/// The frames that the fixtures' edit from halfway through frame 0 shows, by their start in
/// microseconds and whether they are white: frame 0 for 20 ms, and then each frame 40 ms after
/// the one before.
const FROM_HALFWAY_THROUGH_FRAME_0: [(i64, bool); 18] = [
    (0, true),
    (20_000, false),
    (60_000, true),
    (100_000, false),
    (140_000, true),
    (180_000, false),
    (220_000, true),
    (260_000, false),
    (300_000, false),
    (340_000, false),
    (380_000, false),
    (420_000, false),
    (460_000, false),
    (500_000, false),
    (540_000, false),
    (580_000, false),
    (620_000, false),
    (660_000, false),
];

/// Where the two cut files end.
const CUT: &str =
    "the MP4 mdat box at byte 2826 states a size of 24612 bytes, and only 24512 bytes fit";
const FRAGMENTED_CUT: &str =
    "the MP4 mdat box at byte 12593 states a size of 15047 bytes, and only 14947 bytes fit";

#[test]
fn a_frame_an_edit_starts_inside_is_shown_for_the_rest_of_its_time() {
    // FFmpeg's reader leaves out frame 0 and starts with frame 1, a black one, at 0. The edit
    // lasts 690 ms, so frame 17 is shown for 30 of its 40 ms.
    let (frames, end) = shown("edit-list-starting-and-ending-inside-a-frame.mp4");
    assert_eq!(frames, FROM_HALFWAY_THROUGH_FRAME_0);
    assert_eq!(end, 690_000);
    // The step of 20 ms to frame 1 is no step of 25 frames a second, so the frames hold no
    // rate.
    let mut video = VideoFile::open_with(
        fixture("edit-list-starting-and-ending-inside-a-frame.mp4"),
        &once(),
    )
    .expect("the file opens");
    video
        .by_ref()
        .for_each(|frame| drop(frame.expect("a frame")));
    assert_eq!(video.notes().frame_rate_held, None);
}

#[test]
fn a_fragmented_file_follows_its_edit_list_too() {
    // FFmpeg applies no edit list to a fragmented file. This one's edit has no length and runs
    // to the end of the media.
    let (frames, end) = shown("edit-list-in-a-fragmented-file.mp4");
    assert_eq!(frames, FROM_HALFWAY_THROUGH_FRAME_0);
    assert_eq!(end, 700_000);
}

/// Why: `docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`.
#[test]
fn bytes_after_the_last_box_of_a_file_without_fragments_change_nothing() {
    for name in [
        "edit-list-with-zero-bytes-after-the-last-box.mp4",
        "edit-list-with-text-after-the-last-box.mp4",
    ] {
        let (frames, end) = shown(name);
        assert_eq!(frames, FROM_HALFWAY_THROUGH_FRAME_0, "{name}");
        assert_eq!(end, 690_000, "{name}");
    }
}

#[test]
fn bytes_after_the_last_box_of_a_fragmented_file_are_damage() {
    let (frames, error) =
        error_of("damaged-edit-list-in-a-fragmented-file-with-text-after-the-last-box.mp4");
    let DecodeError::Damaged { message, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(frames, 17);
    assert_eq!(
        message,
        "the MP4 box at byte 2146 states a size of 2003986804 bytes, and only 27 bytes fit"
    );
}

/// Both files are cut in the sound after their last picture, frame 49. Their edit list starts at frame
/// 25, a white one, 1 s into the media. The frames before the cut keep the times of the list.
#[test]
fn a_cut_file_whose_edit_list_can_be_read_gives_the_frames_the_list_shows() {
    for (name, cut) in [
        ("damaged-cut-with-a-late-edit-list.mp4", CUT),
        (
            "damaged-fragmented-cut-with-a-late-edit-list.mp4",
            FRAGMENTED_CUT,
        ),
    ] {
        let mut video = VideoFile::open_with(fixture(name), &once())
            .unwrap_or_else(|error| panic!("{name} does not open: {error}"));
        let frames: Vec<_> = video
            .by_ref()
            .take(17)
            .map(|frame| {
                let frame = frame.unwrap_or_else(|error| panic!("{name} does not decode: {error}"));
                (microseconds(frame.timestamp()), white(frame.pixels()))
            })
            .collect();
        let expected: Vec<_> = (0..17).map(|n| (40_000 * n, n % 2 == 0)).collect();
        assert_eq!(frames, expected, "{name}");
        let error = video.find_map(Result::err);
        let Some(DecodeError::Damaged { message, .. }) = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!(message, cut, "{name}");
    }
}

/// Without the list, the frames would have the times of the media, in which the flashing comes 1 s
/// later. Why: `docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.
#[test]
fn a_cut_file_whose_edit_list_cannot_be_read_does_not_open() {
    for (name, cut) in [
        (
            "damaged-cut-with-an-edit-list-stating-2-edits-and-holding-1.mp4",
            CUT,
        ),
        (
            "damaged-fragmented-cut-with-an-edit-list-stating-2-edits-and-holding-1.mp4",
            FRAGMENTED_CUT,
        ),
    ] {
        let (frames, error) = error_of(name);
        let DecodeError::Damaged { message, .. } = error else {
            panic!("{name} gives {error:?}");
        };
        assert_eq!(frames, 0, "{name}");
        assert_eq!(
            message,
            format!("an MP4 elst box states 2 edits and holds 12 bytes for them, and {cut}"),
            "{name}"
        );
    }
}

/// FFmpeg reads the track all the same, and its edit list decides when the flashing is shown.
#[test]
fn a_file_whose_track_lies_outside_its_movie_box_does_not_open() {
    const MISSING: &str = "FFmpeg reads the video from the track 1, and the MP4 file has no moov box \
                           with that track";

    assert_eq!(
        not_read("track-outside-the-movie-box-with-a-late-edit-list.mp4"),
        MISSING
    );
    let (frames, error) = error_of("damaged-cut-with-the-track-outside-the-movie-box.mp4");
    let DecodeError::Damaged { message, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!((frames, message), (0, format!("{MISSING}, and {CUT}")));
}

/// FFmpeg reads the composition offsets before such a cut when it opens the file, and a negative one moves
/// the times of all frames. This file is cut before them.
#[test]
fn a_file_with_an_edit_list_that_is_cut_in_a_fragment_header_does_not_open() {
    let (frames, error) = error_of("damaged-cut-in-a-fragment-header-with-an-edit-list.mp4");
    let DecodeError::Damaged { message, .. } = error else {
        panic!("{error:?}");
    };
    assert_eq!(frames, 0);
    assert_eq!(
        message,
        "the MP4 moof box at byte 1833 states a size of 176 bytes, and only 28 bytes fit"
    );
}

#[test]
fn a_second_edit_that_starts_inside_a_frame_gets_no_verdict() {
    // The first edit shows frames 0 and 1. The second starts halfway through frame 5, which
    // players show for 20 ms or leave out.
    let name = "edit-list-with-a-second-edit-starting-inside-a-frame.mp4";
    let (frames, error) = ending(name, &once());
    assert_eq!(frames, 2);
    assert!(
        matches!(error, Some(DecodeError::NotRead { .. })),
        "{error:?}"
    );
    assert_eq!(
        not_read(name),
        "an edit of the video track's edit list after the first starts inside the time a frame \
         is shown for, and players show such an edit in different ways"
    );
}

#[test]
fn an_edit_that_holds_a_frame_still_gets_no_verdict() {
    let name = "edit-list-holding-a-frame-still.mp4";
    assert_eq!(ending(name, &once()).0, 0);
    assert_eq!(
        not_read(name),
        "an edit of the video track holds one picture still for its time (a dwell), and players \
         play the media on instead"
    );
}

#[test]
fn a_fragmented_file_with_negative_composition_offsets_gets_no_verdict() {
    // FFmpeg's reader moves the times of such fragments by the largest negative offset it has
    // read so far, so the edit list cannot be laid over them.
    let name = "edit-list-in-a-fragmented-file-with-negative-composition-offsets.mp4";
    assert_eq!(ending(name, &once()).0, 0);
    assert_eq!(
        not_read(name),
        "the fragments of the video track give a sample a negative composition offset, so FFmpeg \
         moves the times of the frames by an amount seizurecheck does not know and seizurecheck cannot \
         apply the track's edit list"
    );
}

#[test]
fn seek_replay_matches_sequential_frames_for_plain_and_edit_list_mp4() {
    use seizurecheck_decode::{Presentation, PresentedVideo};

    for name in [
        "h264-420-8-bt709.mp4",
        "edit-list-starting-and-ending-inside-a-frame.mp4",
    ] {
        let all: Vec<_> =
            PresentedVideo::open_with(fixture(name), &once(), Presentation::StoredPictures)
                .unwrap()
                .map(Result::unwrap)
                .collect();
        assert!(all.len() >= 6, "{name}");
        for &target_idx in &[3, all.len() - 2, all.len() - 1] {
            let mut video =
                PresentedVideo::open_with(fixture(name), &once(), Presentation::StoredPictures)
                    .unwrap();
            let got = video
                .seek_replay_to(all[target_idx].timestamp())
                .unwrap_or_else(|| panic!("{name}: seek to index {target_idx} failed"));
            assert_eq!(got, all[target_idx], "{name}: mismatch at {target_idx}");
            if target_idx + 1 < all.len() {
                let next = video.next().expect("following frame").unwrap();
                assert_eq!(
                    next,
                    all[target_idx + 1],
                    "{name}: mismatch after {target_idx}"
                );
            }
        }
    }
}
