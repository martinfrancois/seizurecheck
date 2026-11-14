//! The timestamps of the yielded frames.

use psecheck_core::frame::TimeBase;
use psecheck_decode::{DecodeError, TimestampProblem};

use crate::{frames, once, open};

/// The timestamps of every frame of a fixture, its time base, and the end of its last frame.
fn times(name: &str) -> (Vec<i64>, TimeBase, Option<i64>) {
    let mut video = open(name, &once());
    let time_base = video.info().time_base;
    let times = video
        .by_ref()
        .map(|frame| {
            let timestamp = frame.unwrap().timestamp();
            assert_eq!(timestamp.time_base, time_base, "{name}");
            timestamp.pts
        })
        .collect();
    (times, time_base, video.end().map(|end| end.pts))
}

fn time_base(numerator: u32, denominator: u32) -> TimeBase {
    TimeBase::new(numerator, denominator).unwrap()
}

#[test]
fn a_millisecond_time_base_at_30000_over_1001_gives_exact_frame_times() {
    // Matroska stores 0, 33, 67, 100 ... milliseconds. Frame n is at n * 1001 / 30000 seconds.
    let (times, base, end) = times("h264-ntsc-1ms.mkv");
    assert_eq!(base, time_base(1, 30_000));
    assert_eq!(
        times,
        (0..9).map(|frame| frame * 1001).collect::<Vec<i64>>()
    );
    assert_eq!(end, Some(9 * 1001));
}

#[test]
fn the_same_video_in_mp4_has_the_same_times() {
    let (times, base, end) = times("h264-ntsc.mp4");
    assert_eq!(base, time_base(1, 30_000));
    assert_eq!(
        times,
        (0..9).map(|frame| frame * 1001).collect::<Vec<i64>>()
    );
    assert_eq!(end, Some(9 * 1001));
}

#[test]
fn variable_frame_times_are_kept_as_stored() {
    let (times, base, end) = times("h264-vfr.mkv");
    assert_eq!(base, time_base(1, 1000));
    assert_eq!(times, [0, 40, 120, 160, 400]);
    // The last frame has the duration of one frame at the stated 25 frames per second.
    assert_eq!(end, Some(440));
}

#[test]
fn frames_with_b_frames_come_in_presentation_order() {
    let (times, base, _) = times("h264-420-8-bt709.mp4");
    assert_eq!(base, time_base(1, 12_800));
    assert_eq!(times, (0..9).map(|frame| frame * 512).collect::<Vec<i64>>());
}

#[test]
fn a_stream_without_timestamps_gets_them_from_the_frame_durations() {
    let mut video = open("h264-no-timestamps.h264", &once());
    let times: Vec<i64> = video
        .by_ref()
        .map(|frame| frame.unwrap().timestamp().pts)
        .collect();
    // 25 frames per second in FFmpeg's time base for bare streams, 1,200,000 ticks per second.
    assert_eq!(video.info().time_base, time_base(1, 1_200_000));
    assert_eq!(
        times,
        (0..9).map(|frame| frame * 48_000).collect::<Vec<i64>>()
    );
    assert_eq!(video.notes().estimated_timestamps, 9);
}

#[test]
fn a_frame_the_container_gives_no_time_follows_the_frame_before() {
    // AVI stores no presentation time. FFmpeg works out all but the last one from the decoding
    // order, and the last frame follows from the duration of the one before.
    let mut video = open("mpeg4-bframes.avi", &once());
    let times: Vec<i64> = video
        .by_ref()
        .map(|frame| frame.unwrap().timestamp().pts)
        .collect();
    assert_eq!(video.info().time_base, time_base(1, 25));
    assert_eq!(times, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(video.notes().estimated_timestamps, 1);
}

#[test]
fn files_with_timestamps_estimate_none() {
    for name in ["h264-420-8-bt709.mp4", "h264-ntsc-1ms.mkv", "vp8.webm"] {
        let mut video = open(name, &once());
        assert!(video.by_ref().all(|frame| frame.is_ok()), "{name}");
        assert_eq!(video.notes().estimated_timestamps, 0, "{name}");
    }
}

#[test]
fn a_transport_stream_keeps_its_start_time() {
    // The ffmpeg program starts a transport stream at 1.44 seconds, 129,600 ticks of 1/90,000.
    let (times, base, _) = times("mpeg2-interlaced-tff.ts");
    assert_eq!(base, time_base(1, 90_000));
    assert_eq!(
        times,
        (0..9)
            .map(|frame| 129_600 + frame * 3600)
            .collect::<Vec<i64>>()
    );
    assert_eq!(frames("mpeg2-interlaced-tff.ts", &once()).len(), 9);
}

#[test]
fn a_time_that_repeats_ends_the_decoding() {
    // Matroska stores 0, 33 and 33 ms at 30,000/1,001 frames per second. The second frame is
    // moved onto the frame grid at 1,001 ticks, and the third has the same stored time.
    let mut video = open("time-repeats.mkv", &once());
    assert_eq!(video.info().time_base, time_base(1, 30000));
    let results: Vec<_> = video.by_ref().collect();
    let Some(Err(DecodeError::Timestamp { problem, .. })) = results.last() else {
        panic!("the file does not end with a timestamp error: {results:?}");
    };
    assert_eq!(
        *problem,
        TimestampProblem::NotIncreasing {
            previous: 1001,
            current: 1001
        }
    );
}
