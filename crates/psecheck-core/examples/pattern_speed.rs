//! Measures how long the pattern check takes per frame and how much memory it holds, for one
//! pattern detector on 1920 by 1080 frames.
//!
//! ```text
//! cargo run --release -p psecheck-core --example pattern_speed
//! ```
//!
//! Each picture of the cost table in `docs/architecture/pattern-model.md` is analysed twice for
//! 60 frames at 30 frames per second under ITU-R BT.1702-3: once with its pattern rule and once
//! without, on one thread. The time per frame of the pattern check is the difference, without
//! the time to draw the frames. The memory is the difference between the most memory the
//! process held in the two runs, where the system reports it in `/proc`.

use std::time::{Duration, Instant};

use psecheck_core::analysis::Analyzer;
use psecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use psecheck_core::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
use psecheck_core::rule_set::{ITU_R_BT1702_3, RuleSet};
use psecheck_core::viewing_condition::ViewingCondition;
use psecheck_testgen::Samples;
use psecheck_testgen::pattern::PatternSet;

const FRAMES: u32 = 60;

/// The pictures of the cost table, as layers of the pattern set's format.
const PICTURES: [(&str, &str); 6] = [
    ("uniform grey", r#"{"type": "flat", "grey": 128}"#),
    (
        "stripes, period 20 pixels",
        r#"{"type": "stripes", "a": 1, "b": 0, "period": 20, "duty": 10, "light": 255, "dark": 0}"#,
    ),
    (
        "stripes at 30 degrees, period 5 pixels",
        r#"{"type": "stripes", "a": 887, "b": 512, "period": 5120, "duty": 2560, "light": 255, "dark": 0}"#,
    ),
    (
        "checkerboard, squares of 8 pixels",
        r#"{"type": "checker", "a": 1024, "b": 0, "size": 8192, "light": 255, "dark": 0}"#,
    ),
    (
        "text-like blocks",
        r#"{"type": "text", "pitch": 30, "glyph": 20, "cell": 12, "seed": 3, "light": 255, "dark": 0}"#,
    ),
    (
        "binary noise per pixel",
        r#"{"type": "noise", "seed": 1, "binary": true, "light": 255, "dark": 0}"#,
    ),
];

/// The code values of a still picture of one full-frame layer.
fn picture(pattern: &str) -> Vec<u16> {
    let set = PatternSet::parse(&format!(
        r#"{{"schema": 1, "tests": [{{"id": "a", "note": "", "width": 1920, "height": 1080,
        "fps": [30, 1], "frames": {FRAMES}, "background": 0, "layers": [{{"pattern": {pattern},
        "shape": {{"type": "full"}}}}], "expect": {{"itu": "pass", "ofcom": "pass", "iso": "pass",
        "nhk": "pass"}}}}]}}"#
    ))
    .expect("a picture of the format");
    let test = set.get("a").expect("the picture");
    let frame = test
        .frames()
        .expect("a picture that renders")
        .next()
        .expect("a first frame");
    let Samples::Eight(samples) = frame.samples else {
        panic!("the set is 8 bit");
    };
    samples.into_iter().map(u16::from).collect()
}

/// The time `push` and `finish` take for `FRAMES` frames of `picture` under `rule_set`.
fn run(picture: &[u16], rule_set: &RuleSet) -> Duration {
    let format = FrameFormat {
        width: 1920,
        height: 1080,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::Srgb,
            matrix: Matrix::Identity,
            range: Range::Full,
        },
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(1, 30).expect("a frame rate above zero");
    let mut analyzer = Analyzer::new(
        std::slice::from_ref(rule_set),
        ViewingCondition::Default,
        format,
    )
    .expect("a supported format");
    let mut spent = Duration::ZERO;
    for pts in 0..i64::from(FRAMES) {
        let pixels = Pixels::PackedRgb(picture.to_vec());
        let frame =
            Frame::new(format, Timestamp { pts, time_base }, pixels).expect("a valid frame");
        let start = Instant::now();
        analyzer.push(&frame).expect("frames in order");
        spent += start.elapsed();
    }
    let start = Instant::now();
    analyzer.finish().expect("at least one frame");
    spent + start.elapsed()
}

/// Starts the count of the most memory the process holds anew (Linux 4.0 and later).
fn reset_peak_memory() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

/// The most memory the process has held since the last reset, in kB, where `/proc` says.
fn peak_memory_kb() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))?;
    line.trim().trim_end_matches("kB").trim().parse().ok()
}

fn main() {
    let mut without = ITU_R_BT1702_3;
    without.pattern = None;
    for (name, pattern) in PICTURES {
        let picture = picture(pattern);
        reset_peak_memory();
        let flashes = run(&picture, &without);
        let flash_memory = peak_memory_kb();
        reset_peak_memory();
        let both = run(&picture, &ITU_R_BT1702_3);
        let both_memory = peak_memory_kb();
        let per_frame = (both.saturating_sub(flashes) / FRAMES).as_secs_f64() * 1_000.0;
        let memory = match (both_memory, flash_memory) {
            (Some(both), Some(flashes)) => format!("{} MB", both.saturating_sub(flashes) / 1_024),
            _ => "not reported".to_owned(),
        };
        println!("{name}: pattern check {per_frame:.1} ms per frame, memory {memory}");
    }
}
