//! The timestamps of the yielded frames.

use seizurecheck_core::frame::TimeBase;
use seizurecheck_decode::{DecodeError, Rational, TimestampProblem, VideoFile};

use crate::{error_of, fixture, frames, once, open};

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
fn an_elementary_stream_states_the_frame_rate_its_headers_give() {
    // FFmpeg's readers of elementary streams state 25 frames per second for every stream. The
    // MPEG-4 Part 2 stream of FFmpeg's encoder states a time resolution and no fixed rate, and
    // each of its pictures states its own time.
    for (name, rate) in [
        ("h264-at-30.h264", Some((30, 1))),
        ("hevc-at-50.hevc", Some((50, 1))),
        ("av1-at-30.obu", Some((30, 1))),
        ("mpeg4-at-30000-over-1001.m4v", Some((30_000, 1001))),
        ("mpeg4-bare.m4v", None),
    ] {
        let video = open(name, &once());
        let stated = video
            .info()
            .frame_rate
            .map(|rate| (rate.numerator, rate.denominator));
        assert_eq!(stated, rate, "{name}");
    }
}

#[test]
fn an_elementary_stream_at_30_frames_per_second_has_frames_one_thirtieth_of_a_second_apart() {
    for name in ["h264-at-30.h264", "av1-at-30.obu"] {
        let (times, base, end) = times(name);
        assert_eq!(base, time_base(1, 1_200_000), "{name}");
        assert_eq!(times, [0, 40_000, 80_000], "{name}");
        assert_eq!(end, Some(120_000), "{name}");
    }
}

/// The fixtures of `generate.sh`'s `high_rate`, with the frames per second each file states as
/// numerator and denominator, and its number of frames.
fn high_rate_fixtures() -> Vec<(String, (u32, u32), usize)> {
    let mut fixtures = Vec::new();
    for (name, rate, frames) in [
        ("100", (100, 1), 349),
        ("120000-over-1001", (120_000, 1001), 409),
        ("120", (120, 1), 409),
    ] {
        for file in [
            "h264-bursts-at-{}.mp4",
            "h264-bursts-at-{}.mkv",
            "hevc-bursts-at-{}.mp4",
            "hevc-bursts-at-{}.mkv",
            "prores-bursts-at-{}.mov",
        ] {
            fixtures.push((file.replace("{}", name), rate, frames));
        }
    }
    fixtures.push((
        "h264-bursts-at-120000-over-1001.mxf".to_owned(),
        (120_000, 1001),
        409,
    ));
    fixtures
}

#[test]
fn above_60_frames_per_second_every_frame_has_its_exact_time() {
    // Frame n is shown n * denominator / numerator seconds after the first, also where Matroska
    // stores the time rounded to the millisecond: at 120 frames per second frame 1 is stored at
    // 8 ms and frame 2 at 17 ms. The comparison multiplies out, so it needs no time base.
    for (name, (numerator, denominator), frames) in high_rate_fixtures() {
        let video = open(&name, &once());
        let stated = video
            .info()
            .frame_rate
            .map(|rate| (rate.numerator, rate.denominator));
        assert_eq!(stated, Some((numerator, denominator)), "{name}");
        let (times, base, end) = times(&name);
        assert_eq!(times.len(), frames, "{name}");
        let exact = |frame: usize, pts: i64| {
            let frame = i128::try_from(frame).expect("a frame number fits");
            i128::from(pts) * i128::from(base.numerator()) * i128::from(numerator)
                == frame * i128::from(denominator) * i128::from(base.denominator())
        };
        for (frame, &pts) in times.iter().enumerate() {
            assert!(
                exact(frame, pts),
                "{name}: frame {frame} at {pts} in {base:?}"
            );
        }
        let end = end.expect("the end of the last frame");
        assert!(exact(frames, end), "{name}: the end at {end} in {base:?}");
    }
}

#[test]
fn an_elementary_stream_that_states_no_frame_rate_is_refused() {
    // FFmpeg would show its frames 1/25 s apart, the rate it states for every elementary stream.
    for name in [
        "hevc-without-a-frame-rate.hevc",
        "av1-without-a-frame-rate.obu",
    ] {
        let error = VideoFile::open_with(fixture(name), &once()).err();
        assert_eq!(error, Some(DecodeError::NoFrameRate), "{name}");
        let message = error.map_or_default(|error| error.to_string());
        assert!(
            message.contains("`mkvmerge -o checked.mkv --default-duration 0:30fps <stream>`"),
            "{name}: {message}"
        );
    }
}

#[test]
fn an_elementary_stream_with_a_header_that_states_no_frame_rate_is_not_read() {
    // Each joins a part whose parameter sets state no rate and one whose sets state 50 frames per
    // second. FFmpeg would show the frames of the first part 1/25 s apart, or of the second part
    // at the rate of the first. The decoder hands out one frame of a first part with a rate
    // before it reads the sets of the second part.
    for (name, frames_before) in [
        ("unproven-frame-rate-after-none.hevc", 0),
        ("unproven-no-frame-rate-after-one.hevc", 1),
    ] {
        let (decoded, error) = error_of(name);
        assert!(
            matches!(error, DecodeError::NotRead { .. }),
            "{name}: {error:?}"
        );
        let reason = error.to_string();
        assert!(
            reason.contains(
                "a parameter set of the HEVC stream states no frame rate, and the stream stores \
                 no frame times"
            ),
            "{name}: {reason}"
        );
        assert!(
            reason.contains("`mkvmerge -o checked.mkv"),
            "{name}: {reason}"
        );
        assert_eq!(decoded, frames_before, "{name}");
    }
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

/// The times of every frame of a fixture that must decode to its end, its time base, the end of
/// its last frame and how many frames got no stored time.
fn every_time(name: &str) -> (Vec<i64>, TimeBase, Option<i64>, u64) {
    let mut video = open(name, &once());
    let time_base = video.info().time_base;
    let times = video
        .by_ref()
        .map(|frame| frame.unwrap().timestamp().pts)
        .collect();
    let end = video.end().map(|end| end.pts);
    (times, time_base, end, video.notes().estimated_timestamps)
}

#[test]
fn an_mpeg_1_elementary_stream_shows_each_frame_one_frame_period_after_the_one_before() {
    // The times FFmpeg makes up for these files hold one frame for two frame periods: the first
    // frame of a stream with B pictures, the fourth of the stream without, and the first, for
    // three periods, of the stream that starts with an open group. At 24,000/1,001 frames per
    // second FFmpeg's times step back at the third frame. One period is 48,000 ticks of
    // 1/1,200,000 s at 25 frames per second and 50,050 at 24,000/1,001.
    let at_25 = vec![
        0, 48_000, 96_000, 144_000, 192_000, 240_000, 288_000, 336_000, 384_000,
    ];
    for (name, times, end) in [
        ("mpeg1.m1v", at_25.clone(), 432_000),
        ("mpeg1-without-b-pictures.m1v", at_25, 432_000),
        (
            "mpeg1-starting-with-an-open-group.m1v",
            vec![0, 48_000, 96_000, 144_000, 192_000],
            240_000,
        ),
        (
            "mpeg1-at-24000-over-1001.m1v",
            vec![
                0, 50_050, 100_100, 150_150, 200_200, 250_250, 300_300, 350_350, 400_400,
            ],
            450_450,
        ),
    ] {
        let frames = u64::try_from(times.len()).unwrap();
        assert_eq!(
            every_time(name),
            (times, time_base(1, 1_200_000), Some(end), frames),
            "{name}"
        );
    }
}

#[test]
fn mpeg_1_video_in_avi_shows_each_frame_one_frame_period_after_the_one_before() {
    // An AVI file stores only the order of the pictures. FFmpeg times the first I picture of
    // these files at its decoding time, a frame period or more before the frames that follow it.
    for (name, base, times, end) in [
        (
            "mpeg1-in-avi.avi",
            time_base(1, 25),
            vec![0, 1, 2, 3, 4, 5, 6, 7, 8],
            9,
        ),
        // FFmpeg reads the chunks of a file without an index as they are stored.
        (
            "mpeg1-in-avi-without-an-index.avi",
            time_base(1, 25),
            vec![0, 1, 2, 3, 4, 5, 6, 7, 8],
            9,
        ),
        (
            "mpeg1-in-avi-without-b-pictures.avi",
            time_base(1, 25),
            vec![0, 1, 2, 3, 4, 5, 6, 7, 8],
            9,
        ),
        // FFmpeg leaves out the B picture that predicts from before the stream.
        (
            "mpeg1-in-avi-starting-with-an-open-group.avi",
            time_base(1, 600),
            vec![0, 24, 48, 72, 96],
            120,
        ),
        (
            "mpeg1-in-avi-copied-from-a-program-stream.avi",
            time_base(1, 600),
            vec![0, 24, 48, 72, 96, 120, 144, 168, 192],
            216,
        ),
    ] {
        let (decoded, stated, last, estimated) = every_time(name);
        assert_eq!(stated, base, "{name}");
        assert_eq!(decoded, times, "{name}");
        assert_eq!(last, Some(end), "{name}");
        assert_eq!(estimated, u64::try_from(times.len()).unwrap(), "{name}");
    }
}

#[test]
fn mpeg_1_video_in_avi_whose_decoding_times_step_otherwise_is_not_read() {
    for (name, frames) in [
        // The seventh chunk is empty, so the seventh decoding time is two periods on.
        ("mpeg1-in-avi-leaving-out-a-frame.avi", 5),
        // A period of 1,001/24,000 s is no whole number of ticks of 1/600 s.
        ("mpeg1-in-avi-at-24000-over-1001-in-ticks-of-1-600.avi", 0),
        // The AVI file steps by 1/30 s, and the sequence header states 25 frames per second.
        (
            "mpeg1-in-avi-at-another-rate-than-its-sequence-header.avi",
            0,
        ),
    ] {
        let (decoded, error) = error_of(name);
        let DecodeError::NotRead { reason, .. } = error else {
            panic!("{name} is not refused as unread: {error}");
        };
        assert_eq!(
            reason,
            "MPEG-1 video in an AVI file whose decoding times do not step by one frame period of \
             its sequence header, which seizurecheck cannot place",
            "{name}"
        );
        assert_eq!(decoded, frames, "{name}");
    }
}

#[test]
fn mpeg_1_video_in_avi_whose_index_lists_other_chunks_than_ffmpeg_reads_is_not_read() {
    // FFmpeg reads the stored chunks, and a reader that goes by the index reads the listed ones.
    let stored_order = "an AVI file that stores other chunks of the video than its index lists, \
                        or in another order, so a reader that reads the chunks in the order they \
                        are stored, as from a pipe, and one that goes by the index show different \
                        pictures";
    let lengths = "an AVI file whose index gives a chunk of the video another length than the \
                   chunk stores, so a reader that goes by the index shows other pictures";
    let stored_after = "an AVI file that stores chunks of the video after the last one its index \
                        lists, so a reader that stops where the index ends and one that reads on \
                        show different pictures";
    for (name, expected, frames) in [
        // The fifth chunk is stored but not listed, and seizurecheck refuses the file when it opens
        // it.
        (
            "mpeg1-in-avi-leaving-a-chunk-out-of-its-index.avi",
            stored_order,
            0,
        ),
        // The last chunk is stored after the last one the index lists, and seizurecheck refuses the
        // file when it opens it.
        (
            "mpeg1-in-avi-leaving-its-last-chunk-out-of-its-index.avi",
            stored_after,
            0,
        ),
        // The last entry gives the seventh chunk the length of the last one, and seizurecheck
        // refuses the file when it opens it.
        ("mpeg1-in-avi-indexing-a-chunk-twice.avi", lengths, 0),
        // The last chunk the index lists is stored as a chunk JUNK, and seizurecheck refuses the file
        // when it opens it.
        (
            "mpeg1-in-avi-indexing-a-chunk-it-does-not-store.avi",
            stored_order,
            0,
        ),
    ] {
        let (decoded, error) = error_of(name);
        let DecodeError::NotRead { reason, .. } = error else {
            panic!("{name} is not refused as unread: {error}");
        };
        assert_eq!(reason, expected, "{name}");
        assert_eq!(decoded, frames, "{name}");
    }
}

#[test]
fn a_cut_mpeg_1_elementary_stream_takes_the_rate_of_its_first_sequence_header() {
    // This stream is at 30 frames per second, but FFmpeg finds no sequence header when it opens
    // it, so it states 25. The frames start at the second group, one period of 40,000 ticks apart.
    assert_eq!(
        every_time("mpeg1-at-30-cut-before-a-long-group.m1v"),
        (
            vec![
                0, 40_000, 80_000, 120_000, 160_000, 200_000, 240_000, 280_000, 320_000, 360_000,
                400_000, 440_000, 480_000, 520_000, 560_000, 600_000, 640_000, 680_000, 720_000,
                760_000, 800_000, 840_000, 880_000, 920_000, 960_000, 1_000_000, 1_040_000,
                1_080_000, 1_120_000, 1_160_000,
            ],
            time_base(1, 1_200_000),
            Some(1_200_000),
            30
        )
    );
}

#[test]
fn mpeg_2_in_asf_shows_the_first_picture_for_one_period() {
    let expected = vec![
        0, 40, 80, 120, 160, 200, 240, 280, 320, 360, 400, 440, 480, 520, 560, 600, 640, 680, 720,
        760, 800, 840, 880, 920, 960, 1000, 1040, 1080, 1120, 1160, 1200, 1240, 1280, 1320, 1360,
        1400, 1440, 1480, 1520, 1560, 1600, 1640, 1680, 1720, 1760, 1800, 1840, 1880, 1920, 1960,
    ];
    for name in [
        "asf-mpeg2.asf",
        "asf-mpeg2-split-objects.asf",
        "asf-mpeg2-header-object.asf",
    ] {
        assert_eq!(
            every_time(name),
            (expected.clone(), time_base(1, 1000), Some(2000), 0),
            "{name}"
        );
    }
}

#[test]
fn mpeg_2_in_asf_keeps_a_gap_in_the_object_times() {
    assert_eq!(
        every_time("asf-mpeg2-missing-frame.asf"),
        (
            vec![0, 40, 80, 120, 160, 240, 280, 320],
            time_base(1, 1000),
            None,
            0
        )
    );
}

#[test]
fn mpeg_2_in_asf_with_b_pictures_takes_the_times_in_display_order() {
    assert_eq!(
        every_time("asf-mpeg2-b-pictures.asf"),
        (
            vec![0, 40, 80, 120, 160, 200, 240, 280, 320],
            time_base(1, 1000),
            None,
            0
        )
    );
}

#[test]
fn mpeg_2_in_asf_that_starts_in_an_open_group_steps_by_one_period() {
    // The file holds 12 pictures from 240 ms on, 40 ms apart, and the decoder leaves out the two B
    // pictures after the first. FFmpeg would show the first frame for four periods.
    assert_eq!(
        every_time("asf-mpeg2-cut-in-an-open-group.asf").0,
        [240, 280, 320, 360, 400, 440, 480, 520, 560, 600]
    );
}

#[test]
fn mpeg_2_in_asf_with_b_pictures_and_uneven_times_keeps_ffmpegs_times() {
    // The file holds 12 pictures at 0, 1, 2, 20, 60 ms and so on, and the decoder leaves out the two
    // B pictures after the first. Paired one by one, the frames would take times of other pictures.
    // FFmpeg gives the last frame no time.
    let mut results: Vec<_> = open("asf-mpeg2-cut-with-uneven-times.asf", &once()).collect();
    let Some(Err(DecodeError::Timestamp { problem, .. })) = results.pop() else {
        panic!("the file does not end with a timestamp error");
    };
    assert_eq!(problem, TimestampProblem::CannotEstimate);
    let times: Vec<_> = results
        .into_iter()
        .map(|frame| frame.unwrap().timestamp().pts)
        .collect();
    assert_eq!(times, [0, 60, 100, 140, 180, 220, 260, 300, 340]);
}

#[test]
fn mpeg_program_streams_and_mpeg_2_elementary_streams_keep_ffmpegs_times() {
    // A program stream stores the times, and FFmpeg's times for bare MPEG-2, with B pictures
    // or without, hold no frame longer than one frame period.
    assert_eq!(
        every_time("mpeg1-program-stream.mpg"),
        (
            every_frame_from(48_600, 9),
            time_base(1, 90_000),
            Some(81_000),
            1
        )
    );
    assert_eq!(
        every_time("mpeg2-program-stream.mpg"),
        (
            every_frame_from(48_600, 9),
            time_base(1, 90_000),
            Some(81_000),
            1
        )
    );
    assert_eq!(
        every_time("mpeg2-at-24000-over-1001.m2v"),
        (
            vec![
                50_050, 100_100, 150_150, 200_200, 250_250, 300_300, 350_350, 400_400, 450_450
            ],
            time_base(1, 1_200_000),
            Some(500_500),
            1
        )
    );
    let at_25 = vec![
        48_000, 96_000, 144_000, 192_000, 240_000, 288_000, 336_000, 384_000, 432_000,
    ];
    for name in ["mpeg2.m2v", "mpeg2-without-b-pictures.m2v"] {
        assert_eq!(
            every_time(name),
            (at_25.clone(), time_base(1, 1_200_000), Some(480_000), 1),
            "{name}"
        );
    }
}

#[test]
fn an_mpeg_elementary_stream_states_the_frame_rate_of_its_sequence_header() {
    // FFmpeg's reader of elementary streams states 25 frames per second for every stream.
    for (name, numerator, denominator) in [
        ("mpeg1.m1v", 25, 1),
        ("mpeg1-at-24000-over-1001.m1v", 24_000, 1001),
        ("mpeg2.m2v", 25, 1),
        ("mpeg2-at-24000-over-1001.m2v", 24_000, 1001),
        // It is at 30, but FFmpeg finds no sequence header when it opens the stream.
        ("mpeg1-at-30-cut-before-a-long-group.m1v", 25, 1),
    ] {
        assert_eq!(
            open(name, &once()).info().frame_rate,
            Some(Rational {
                numerator,
                denominator
            }),
            "{name}"
        );
    }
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
fn a_time_that_repeats_without_a_decoding_time_ends_the_decoding() {
    // Matroska stores 0, 33 and 33 ms at 30,000/1,001 frames per second. The second frame is
    // moved onto the frame grid at 1,001 ticks, and the third has the same stored time.
    // Matroska stores no decoding times, so nothing places the third frame.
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

/// The frame times of a 25 frames per second fixture in ticks of 1/90,000 s, 3,600 per frame.
fn every_frame_from(first: i64, frames: i64) -> Vec<i64> {
    (0..frames).map(|frame| first + frame * 3600).collect()
}

#[test]
fn a_time_that_steps_back_after_a_key_frame_takes_its_decoding_time() {
    // The shape of MP4 files made from HLS segments: the frame after each of the two key frames
    // in the decoding order stores the time 0 or 32,400 and is shown three frames later.
    let (times, base, end) = times("times-step-back-after-key-frames.mp4");
    assert_eq!(base, time_base(1, 90_000));
    assert_eq!(times, every_frame_from(0, 18));
    assert_eq!(end, Some(18 * 3600));
    let mut video = open("times-step-back-after-key-frames.mp4", &once());
    assert!(video.by_ref().all(|frame| frame.is_ok()));
    let notes = video.notes();
    let placed = notes
        .placed_frames
        .map(|placed| (placed.count, placed.first.pts, placed.last.pts));
    assert_eq!(placed, Some((2, 10_800, 43_200)));
    assert_eq!(notes.estimated_timestamps, 0);
}

#[test]
fn a_time_that_repeats_at_a_key_frame_takes_its_decoding_time() {
    let (times, _, _) = times("times-repeat-at-a-key-frame.mp4");
    assert_eq!(times, every_frame_from(0, 18));
    let mut video = open("times-repeat-at-a-key-frame.mp4", &once());
    assert!(video.by_ref().all(|frame| frame.is_ok()));
    assert_eq!(
        video.notes().placed_frames.map(|placed| placed.count),
        Some(1)
    );
}

#[test]
fn a_repeated_time_whose_decoding_time_is_one_tick_later_is_placed_one_frame_on() {
    // Frame 8 repeats the time of frame 7, 25,200, and its decoding time is 25,201. Frame 9 is at
    // 32,400, two frames after frame 7, so frame 8 is placed at 28,800. Frame 3 steps back and
    // takes its decoding time, 10,800, which is one frame on.
    let name = "times-near-repeat-before-a-key-frame.mp4";
    let (times, base, end) = times(name);
    assert_eq!(base, time_base(1, 90_000));
    assert_eq!(times, every_frame_from(0, 18));
    assert_eq!(end, Some(18 * 3600));
    let mut video = open(name, &once());
    assert!(video.by_ref().all(|frame| frame.is_ok()));
    let placed = video
        .notes()
        .placed_frames
        .map(|placed| (placed.count, placed.first.pts, placed.last.pts));
    assert_eq!(placed, Some((2, 10_800, 28_800)));
}

#[test]
fn a_frame_after_a_near_repeat_that_carries_its_place_takes_its_decoding_time() {
    // Frame 8 repeats the time 25,200 of frame 7 and is placed at 28,800. The key frame after it
    // stores 28,800 too, and its decoding time is 32,400, where frame 10 at 36,000 confirms it.
    let name = "times-early-frame-after-a-near-repeat.mp4";
    let (times, base, end) = times(name);
    assert_eq!(base, time_base(1, 90_000));
    assert_eq!(times, every_frame_from(0, 18));
    assert_eq!(end, Some(18 * 3600));
    let mut video = open(name, &once());
    assert!(video.by_ref().all(|frame| frame.is_ok()));
    let placed = video
        .notes()
        .placed_frames
        .map(|placed| (placed.count, placed.first.pts, placed.last.pts));
    assert_eq!(placed, Some((2, 28_800, 32_400)));
}

#[test]
fn near_repeats_at_the_start_and_later_with_early_frames_after_them_are_placed() {
    // Three key frames in a row at frames 0 and 9: the second repeats the time of the first, and
    // the third stores the place the second gets. The file has no edit list, so its first frame
    // is at 3,600.
    let name = "times-early-frames-after-near-repeats-at-the-start-and-later.mp4";
    let (times, _, _) = times(name);
    assert_eq!(times, every_frame_from(3600, 18));
    let mut video = open(name, &once());
    assert!(video.by_ref().all(|frame| frame.is_ok()));
    let placed = video
        .notes()
        .placed_frames
        .map(|placed| (placed.count, placed.first.pts, placed.last.pts));
    assert_eq!(placed, Some((4, 7200, 43_200)));
}

#[test]
fn a_gap_at_a_join_is_kept() {
    // HLS segments of 9 frames each, joined without the middle one. A player holds the last
    // frame before the join until the next one, and so does the analysis.
    let (times, _, _) = times("times-gap-at-a-join.mp4");
    let mut expected = every_frame_from(0, 9);
    expected.extend(every_frame_from(64_800, 9));
    assert_eq!(times, expected);
    let mut video = open("times-gap-at-a-join.mp4", &once());
    assert!(video.by_ref().all(|frame| frame.is_ok()));
    assert_eq!(video.notes().placed_frames, None);
}

#[test]
fn a_frame_one_tick_before_the_next_at_a_join_is_kept() {
    // Two segments that overlap by one frame, written to MP4 by the ffmpeg program: it moves the
    // first frame of the second segment on by one tick. The frame before is shown for that one
    // tick, by players too.
    let (times, _, _) = times("times-one-tick-apart-at-a-join.mp4");
    let mut expected = every_frame_from(0, 9);
    expected.extend(every_frame_from(28_801, 1));
    expected.extend(every_frame_from(32_400, 8));
    assert_eq!(times, expected);
}
