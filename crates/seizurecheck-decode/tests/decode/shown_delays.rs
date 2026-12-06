//! A frame delay that browsers show for 100 ms is analysed for 100 ms, and a longer one as it is.
//! Why: `docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

use std::time::Duration;

use seizurecheck_core::frame::Frame;
use seizurecheck_decode::{DecodeError, Options, TimestampProblem};

use crate::{frames, once, open};

/// When a frame starts, in microseconds.
fn microseconds(frame: &Frame) -> i64 {
    let timestamp = frame.timestamp();
    let base = timestamp.time_base;
    let ticks = i128::from(timestamp.pts) * 1_000_000 * i128::from(base.numerator());
    let denominator = i128::from(base.denominator());
    assert_eq!(ticks % denominator, 0, "a time of whole microseconds");
    i64::try_from(ticks / denominator).unwrap()
}

/// When a frame starts, in milliseconds.
fn milliseconds(frame: &Frame) -> i64 {
    let microseconds = microseconds(frame);
    assert_eq!(microseconds % 1000, 0, "a time of whole milliseconds");
    microseconds / 1000
}

/// The start of every frame of one pass, in microseconds, and the delays lengthened.
fn one_pass(name: &str) -> (Vec<i64>, u64) {
    let mut video = open(name, &once());
    let starts = video
        .by_ref()
        .map(|frame| microseconds(&frame.unwrap()))
        .collect();
    (starts, video.notes().lengthened_frame_delays)
}

/// Frames at 0, `delay` and twice `delay` microseconds.
fn every(delay: i64) -> Vec<i64> {
    vec![0, delay, 2 * delay]
}

#[test]
fn a_delay_of_10_ms_is_analysed_for_the_100_ms_browsers_show() {
    for name in [
        "gif-delays-of-10-ms.gif",
        "apng-delays-of-10-ms.apng",
        "webp-delays-of-10-ms.webp",
        "avif-delays-of-10-ms.avif",
    ] {
        assert_eq!(one_pass(name), (every(100_000), 3), "{name}");
    }
}

#[test]
fn a_delay_of_0_is_analysed_for_100_ms_and_counted() {
    for name in ["gif-delays-of-0-ms.gif", "webp-delays-of-0-ms.webp"] {
        assert_eq!(one_pass(name), (every(100_000), 3), "{name}");
    }
}

/// Browsers show a GIF image without a graphic control extension for 100 ms, where FFmpeg gives it
/// the delay of the image before. Why:
/// `docs/adr/0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md`.
#[test]
fn a_gif_image_without_a_graphic_control_extension_is_analysed_for_100_ms_and_counted() {
    let name = "gif-without-a-graphic-control-extension-before-the-second-image.gif";
    assert_eq!(one_pass(name), (vec![0, 500_000, 600_000], 1));
    // The second pass starts after the 1.1 s of the first.
    let starts: Vec<i64> = frames(name, &Options::default())
        .iter()
        .take(4)
        .map(milliseconds)
        .collect();
    assert_eq!(starts, [0, 500, 600, 1100]);
}

#[test]
fn delays_just_under_the_limit_are_lengthened_and_delays_on_it_kept() {
    // GIF states hundredths, so its 10 ms and 20 ms are the delays on both sides of its limit.
    assert_eq!(one_pass("apng-delays-of-10.5-ms.apng"), (every(100_000), 3));
    assert_eq!(one_pass("apng-delays-of-11-ms.apng"), (every(11_000), 0));
    assert_eq!(one_pass("webp-delays-of-11-ms.webp"), (every(11_000), 0));
    assert_eq!(one_pass("avif-delays-of-10.01-ms.avif"), (every(10_010), 0));
}

#[test]
fn delays_of_20_ms_and_100_ms_stay_as_they_are() {
    for name in [
        "gif-delays-of-20-ms.gif",
        "apng-delays-of-20-ms.apng",
        "webp-delays-of-20-ms.webp",
        "avif-delays-of-20-ms.avif",
    ] {
        assert_eq!(one_pass(name), (every(20_000), 0), "{name}");
    }
    for name in [
        "gif-transparent.gif",
        "apng-rgb-8.apng",
        "webp-rgba.webp",
        "avif-444-8.avif",
    ] {
        assert_eq!(one_pass(name), (every(100_000), 0), "{name}");
    }
}

#[test]
fn an_avif_sequence_of_frames_a_ten_thousandth_of_a_second_long_loops_at_100_ms_a_frame() {
    let mut video = open("avif-delays-of-a-ten-thousandth.avif", &Options::default());
    let starts: Vec<i64> = video
        .by_ref()
        .map(|frame| milliseconds(&frame.unwrap()))
        .collect();
    // A pass is 300 ms, and the tail ends 5 s after it, so the frames at 0, 100 ... 5,200 ms are
    // yielded: 17 passes after the first, where the delays as stored would take 16,666.
    assert_eq!(starts, (0..53).map(|frame| frame * 100).collect::<Vec<_>>());
    let notes = video.notes();
    assert_eq!(
        (notes.repeated_passes, notes.lengthened_frame_delays),
        (17, 3)
    );
    assert_eq!(
        frames("avif-delays-of-a-ten-thousandth.avif", &once()).len(),
        3
    );
}

#[test]
fn a_loop_of_more_than_1000_passes_is_refused() {
    let tail = |seconds| Options {
        loop_tail: Duration::from_secs(seconds),
        ..Options::default()
    };
    // A pass of this GIF lasts 300 ms, so a tail of 300 s takes 1,000 passes after the first.
    let mut video = open("gif-transparent.gif", &tail(300));
    assert!(video.by_ref().all(|frame| frame.is_ok()));
    assert_eq!(video.notes().repeated_passes, 1000);
    // The first pass is yielded, and the error comes where the second would start.
    let read: Vec<_> = open("gif-transparent.gif", &tail(301)).collect();
    assert_eq!(read.len(), 4);
    assert!(read[..3].iter().all(Result::is_ok));
    let Err(error) = &read[3] else {
        panic!("the loop is refused");
    };
    assert!(
        matches!(
            error,
            DecodeError::Timestamp {
                problem: TimestampProblem::PassTooShort,
                ..
            }
        ),
        "{error:?}"
    );
    assert!(
        error.to_string().contains(
            "the frame delays of the looping image are so short against its loop tail that the \
             tail would take more than 1000 passes"
        ),
        "{error}"
    );
}
