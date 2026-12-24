//! Runs the built `seizurecheck` binary on a video of 7680 by 4320 pixels and on the same pictures
//! at 3840 by 2160, each pixel of the smaller one made 2 by 2 pixels in the larger one. A flash
//! area is a share of the frame and the windows scale with the frame, so both get the same verdict
//! and the same failures, with four times the pixels and twice the lengths.
//!
//! The analysis runs under the Trace proposal alone, whose estimate at 7680 by 4320 is about
//! 2.4 GB, the least of the six. The other rule sets need 5 to 36 GB there, more than a hosted
//! runner has, and are measured once in `docs/performance.md`. This file is a test program of its own with a
//! single test, so no other analysis runs beside it. Why:
//! `docs/adr/0447-an-8k-video-is-tested-under-the-trace-proposal-alone.md`.

mod support;

use std::path::Path;

use serde_json::Value;
use support::{
    Apng, BLACK, Picture, WHITE, json, rule_set, scratch, seizurecheck_as_given, stderr,
};

/// Saturated red.
const RED: [u8; 3] = [255, 0, 0];

/// The two pictures the video switches between, at `scale` times 3840 by 2160 pixels: a square
/// that turns white and black, a square that turns saturated red and black, and still upright
/// stripes of 8 white and 8 black pixels across the lower third.
fn pictures(scale: u32) -> [Picture; 2] {
    let rectangle = |(left, top, width, height): (u32, u32, u32, u32)| {
        (left * scale, top * scale, width * scale, height * scale)
    };
    let mut stripes = Picture::filled(3840 * scale, 2160 * scale, BLACK);
    for left in (0..3840).step_by(16) {
        stripes = stripes.with_rectangle(rectangle((left, 1440, 8, 720)), WHITE);
    }
    let on = stripes
        .clone()
        .with_rectangle(rectangle((960, 360, 960, 960)), WHITE)
        .with_rectangle(rectangle((2400, 360, 960, 960)), RED);
    [on, stripes]
}

/// Writes 10 frames at 30 frames per second that switch between the two pictures every frame:
/// nine changes within a third of a second, which the analysis plays as a loop.
fn write_video(path: &Path, scale: u32) {
    let [on, off] = pictures(scale);
    let mut video = Apng::create(path, on.width, on.height, 10, 30);
    for frame in 0..10 {
        video.push(if frame % 2 == 0 { &on } else { &off });
    }
    video.finish();
}

/// The report of the Trace proposal alone on the video at `path`, of `scale` times 3840 by 2160
/// pixels. The command takes a thread per processor: it runs with no other beside it, and on one
/// thread the analysis of 7680 by 4320 held 1.4 GB more.
fn trace_report(path: &Path, scale: u32) -> Value {
    let output = seizurecheck_as_given([
        path.as_os_str(),
        "--standard".as_ref(),
        "trace-2024".as_ref(),
        "--json".as_ref(),
        "-".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["video"]["width"], 3840 * scale);
    assert_eq!(report["video"]["height"], 2160 * scale);
    assert_eq!(rule_set(&report, "trace-2024")["verdict"], "fail");
    report
}

/// The failures of the Trace proposal, with each count of pixels divided by `scale` squared and
/// each length in pixels by `scale`: what the same failure says at 3840 by 2160.
fn failures(report: &Value, scale: u64) -> Vec<Value> {
    let divide = |value: &mut Value, by: u64| {
        if value.is_null() {
            return;
        }
        let number = value.as_u64().expect("a whole number of pixels");
        assert_eq!(number % by, 0, "{number} pixels at {scale} times the size");
        *value = (number / by).into();
    };
    let rectangle = |value: &mut Value| {
        if value.is_object() {
            for key in ["x", "y", "width", "height"] {
                divide(&mut value[key], scale);
            }
        }
    };
    rule_set(report, "trace-2024")["failures"]
        .as_array()
        .expect("a list of failures")
        .iter()
        .map(|failure| {
            let mut failure = failure.clone();
            rectangle(&mut failure["focus"]);
            for (object, key) in [
                ("area", "pixels"),
                ("area", "region_pixels"),
                ("balanced_transitions", "transitions"),
            ] {
                if failure[object].is_object() {
                    divide(&mut failure[object][key], scale * scale);
                }
            }
            failure
        })
        .collect()
}

/// One test, so that no other analysis runs beside the one of 7680 by 4320.
#[test]
fn a_video_of_7680_by_4320_pixels_gets_the_verdict_of_the_same_pictures_at_3840_by_2160() {
    let directory = scratch("eight-k");
    let (large_video, small_video) = (directory.join("large.png"), directory.join("small.png"));
    write_video(&large_video, 2);

    // All six rule sets are refused before the analysis starts.
    let output = seizurecheck_as_given([
        large_video.as_os_str(),
        "--memory-mb".as_ref(),
        "8000".as_ref(),
    ]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    let message = stderr(&output);
    assert!(
        message.contains(
            "the analysis of pictures of 7680 by 4320 pixels needs about 35.5 GB of memory under \
             the selected rule sets, and --memory-mb allows 8.0 GB"
        ),
        "{message}"
    );
    assert!(message.contains("There is no verdict."), "{message}");

    let large = failures(&trace_report(&large_video, 2), 2);
    write_video(&small_video, 1);
    let small = failures(&trace_report(&small_video, 1), 1);
    let kinds: Vec<_> = small
        .iter()
        .map(|failure| failure["kind"].as_str().expect("a kind"))
        .collect();
    assert_eq!(kinds, ["luminance_flash", "red_flash"], "{small:#?}");
    assert_eq!(large, small);
}
