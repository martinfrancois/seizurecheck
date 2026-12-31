//! Runs the built `seizurecheck` binary on videos whose first picture needs more memory than there is, and
//! checks how much memory it held at most.
//! Why: `docs/adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md`.
//!
//! The system tells the peak of all programs a test program started, so this file holds one test, which runs
//! them one after the other. Windows tells no such peak.
#![cfg(unix)]

mod support;

use nix::sys::resource::{UsageWho, getrusage};

use support::{assert_unfinished, scratch, seizurecheck_as_given, stderr};

/// A lossless WebP picture of 8000 by 8000 pixels in one colour. Its codes have one symbol each, so no pixel
/// takes a bit. The memory is compared before seizurecheck finds that it is no video.
const LARGE_PICTURE: [u8; 28] =
    *b"RIFF\x14\0\0\0WEBPVP8L\x08\0\0\0\x2F\x3F\xDF\xCF\x07\x88\x88\x08";

/// The most memory a program started so far held, in bytes.
fn peak() -> u64 {
    let usage = getrusage(UsageWho::RUSAGE_CHILDREN).expect("the system tells the peak");
    let unit = if cfg!(target_vendor = "apple") {
        1
    } else {
        1024
    };
    u64::try_from(usage.max_rss()).expect("a peak is not negative") * unit
}

#[test]
fn a_picture_too_large_for_the_memory_is_refused_before_it_is_decoded() {
    let directory = scratch("a_picture_too_large_for_the_memory_is_refused_before_it_is_decoded");
    let video = directory.join("screen-8000.webp");
    std::fs::write(&video, LARGE_PICTURE).expect("the picture is written");
    assert!(seizurecheck_as_given(["--help"]).status.success());
    let before = peak();

    let output = seizurecheck_as_given([
        "--no-html",
        "--memory=1GB",
        video.to_str().expect("the path is Unicode"),
    ]);

    assert_unfinished(&output);
    assert!(
        stderr(&output).contains(
            "the analysis of pictures of 8000 by 8000 pixels needs about 71.6 GB of memory"
        ),
        "{}",
        stderr(&output)
    );
    // The picture takes 256 MB, and FFmpeg decodes it when it reads ahead.
    let held = peak() - before;
    assert!(held < 100_000_000, "{held} bytes more than --help");
}
