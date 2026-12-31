//! Fragmented MP4 files whose times FFmpeg does not move by one amount. Why:
//! `docs/adr/0736-the-shift-ffmpeg-adds-to-a-part-of-the-frame-times-is-taken-out.md`.
//!
//! The fixtures hold the same 150 frames at 25 frames per second, whose grey changes every 4
//! frames in the first second.

use seizurecheck_core::frame::{Pixels, Timestamp};
use seizurecheck_decode::{Options, Presentation, PresentedVideo, VideoFile};

use crate::{fixture, once, open};

/// The file without fragments, whose times FFmpeg moves by one amount.
const ORDINARY: &str = "growing-offsets-without-fragments.mp4";

/// The files with fragments. The first and the one with equal offsets have one shift too.
const FRAGMENTED: [&str; 10] = [
    "growing-offsets-without-an-index.mp4",
    "equal-offsets-with-an-index.mp4",
    "growing-offsets-with-an-index.mp4",
    "growing-offsets-twice.mp4",
    "growing-offsets-from-one-frame-to-two.mp4",
    "growing-offsets-beside-audio-and-a-second-video.mp4",
    "growing-offsets-with-an-index-of-each-fragment.mp4",
    "growing-offsets-after-a-sample-table.mp4",
    "negative-offsets-in-a-sample-table-before-indexed-fragments.mp4",
    "negative-offsets-in-a-sample-table-before-fragments.mp4",
];

/// Files with negative offsets in the sample table, fragments after it and an edit list.
const EDITED: [&str; 4] = [
    "negative-offsets-in-a-sample-table-with-an-edit-list.mp4",
    "negative-offsets-in-a-sample-table-with-an-edit-list-after-a-delay.mp4",
    "negative-offsets-in-a-sample-table-with-an-edit-list-from-inside-a-frame.mp4",
    "negative-offsets-in-a-sample-table-with-an-edit-list-of-two-edits.mp4",
];

/// A time in milliseconds, which every time of the fixtures is a whole number of.
fn milliseconds(timestamp: Timestamp) -> i64 {
    let ticks = i128::from(timestamp.pts) * i128::from(timestamp.time_base.numerator()) * 1_000;
    let denominator = i128::from(timestamp.time_base.denominator());
    assert_eq!(ticks % denominator, 0, "{timestamp:?}");
    i64::try_from(ticks / denominator).expect("a time that fits")
}

/// The first luma sample of a frame. Each frame is of one grey.
fn grey(pixels: &Pixels) -> u16 {
    match pixels {
        Pixels::PlanarYCbCr { y, .. } => y[0],
        Pixels::PlanarYCbCr8 { y, .. } => u16::from(y[0]),
        Pixels::PackedRgb(_) => panic!("a Y'CbCr frame"),
    }
}

/// The start of every frame after the first one's and whether it is light, and the end of the last
/// frame.
fn shown(name: &str, options: &Options) -> (Vec<(i64, bool)>, i64) {
    let mut video: VideoFile = open(name, options);
    let frames: Vec<(i64, bool)> = video
        .by_ref()
        .map(|frame| {
            let frame = frame.unwrap_or_else(|error| panic!("{name} does not decode: {error}"));
            (milliseconds(frame.timestamp()), grey(frame.pixels()) > 125)
        })
        .collect();
    let end = milliseconds(video.end().expect("an end"));
    assert_eq!(video.notes().empty_frame_slots, None, "{name}");
    let first = frames[0].0;
    let from_the_first = frames.iter().map(|&(time, light)| (time - first, light));
    (from_the_first.collect(), end - first)
}

/// What every fixture shows: frame n from 40 n ms, and the grey of the frames 1 to 4, 9 to 12, 17
/// to 20 and from 25 on is the other one.
fn expected() -> (Vec<(i64, bool)>, i64) {
    let light = |frame| matches!(frame, 1..=4 | 9..=12 | 17..=20 | 25..);
    let frames = (0..150).map(|frame| (40 * frame, light(frame)));
    (frames.collect(), 6000)
}

#[test]
fn every_frame_has_the_time_it_has_in_a_file_without_fragments() {
    for name in std::iter::once(ORDINARY).chain(FRAGMENTED) {
        assert_eq!(shown(name, &once()), expected(), "{name}");
    }
}

#[test]
fn an_edit_list_shows_the_frames_at_the_times_of_the_sample_table_and_the_fragments() {
    let [all, delayed, from_inside, two_edits] = EDITED;
    for name in [all, delayed] {
        assert_eq!(shown(name, &once()), expected(), "{name}");
    }
    let (frames, _) = expected();
    // The rest of frame 5, for 20 ms, and the frames after it.
    let rest = frames[6..].iter().map(|&(time, light)| (time - 220, light));
    let rest = std::iter::once((0, false)).chain(rest).collect();
    assert_eq!(shown(from_inside, &once()), (rest, 5780), "{from_inside}");
    // The first second, and then the media from 1.2 s.
    let later = frames[30..]
        .iter()
        .map(|&(time, light)| (time - 200, light));
    let both = frames[..25].iter().copied().chain(later).collect();
    assert_eq!(shown(two_edits, &once()), (both, 5800), "{two_edits}");
}

#[test]
fn the_second_video_track_keeps_its_times() {
    let second = Options {
        stream: Some(2),
        ..once()
    };
    let (frames, end) = shown(
        "growing-offsets-beside-audio-and-a-second-video.mp4",
        &second,
    );
    let times: Vec<i64> = frames.iter().map(|&(time, _)| time).collect();
    assert_eq!(times, (0..60).map(|frame| 100 * frame).collect::<Vec<_>>());
    assert_eq!(end, 6000);
}

#[test]
fn a_seek_to_either_side_of_the_jump_gives_the_frames_of_a_whole_read() {
    let presented = |name| {
        PresentedVideo::open_with(fixture(name), &once(), Presentation::StoredPictures)
            .unwrap_or_else(|error| panic!("{name} does not open: {error}"))
    };
    // A replay seeks only with a list of one edit.
    let [all, delayed, from_inside, _] = EDITED;
    for name in FRAGMENTED.into_iter().chain([all, delayed, from_inside]) {
        let all: Vec<_> = presented(name).map(Result::unwrap).collect();
        assert!(all.len() >= 145, "{name}");
        for target in [1, 2, 3, 4, 5, 6, 10, 11, 12, 13, 24, 25, 26, 27, 144] {
            let mut video = presented(name);
            let got = video
                .seek_replay_to(all[target].timestamp())
                .unwrap_or_else(|| panic!("{name}: the seek to frame {target} fails"));
            assert_eq!(got, all[target], "{name}: frame {target}");
            let next = video.next().map(Result::unwrap);
            assert_eq!(next.as_ref(), all.get(target + 1), "{name}: after {target}");
        }
    }
}

/// FFmpeg takes the time of each fragment of this file from the `mfra` box, less its own shift. The
/// third fragment then starts inside the second, and FFmpeg's decoder leaves out a picture.
#[test]
fn a_file_whose_fragments_overlap_for_ffmpeg_gets_no_verdict() {
    let name = "growing-offsets-with-the-mark-of-a-packager.mp4";
    let error = open(name, &once())
        .find_map(Result::err)
        .expect("an error, because FFmpeg leaves out a picture");
    assert!(error.to_string().contains("overlap in time"), "{error}");
}
