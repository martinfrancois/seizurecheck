//! Measures how long the pattern check takes per frame and how much memory it holds, for one
//! pattern detector on 1920 by 1080 frames.
//!
//! ```text
//! cargo run --release -p seizurecheck-core --example pattern_speed
//! ```
//!
//! Each picture of the cost table in `docs/architecture/pattern-model.md` is analysed for 60
//! frames at 30 frames per second under ITU-R BT.1702-3, once with its pattern rule and once
//! without. Each line gives the time per frame with the pattern rule, and the pattern check's part
//! of it: the difference between the two, without the time to draw the frames. The memory is the
//! difference between the most memory the process held in the two runs, where the system reports
//! it in `/proc`.
//!
//! Options, each of which narrows or changes the runs:
//!
//! - `--picture <name>`: only that picture, such as `"binary noise per pixel"`;
//! - `--frames <n>`: `n` frames per run instead of 60, at least 1;
//! - `--repeat <n>`: each run `n` times, taking the fastest, so that other work on the machine
//!   weighs less;
//! - `--threads <n>`: the analysis on `n` threads instead of the calling thread alone.

use std::fmt::Write as _;
use std::num::NonZeroUsize;
use std::time::{Duration, Instant};

use seizurecheck_core::analysis::{Analyzer, AnalyzerOptions};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::{ITU_R_BT1702_3, RuleSet};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::Samples;
use seizurecheck_testgen::pattern::PatternSet;
use sha3::{Digest as _, Sha3_256};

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
        "fps": [30, 1], "frames": 1, "background": 0, "layers": [{{"pattern": {pattern},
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

/// The time `push` and `finish` take for `frames` frames of `picture` under `rule_set` on
/// `threads` threads.
fn run(picture: &[u16], rule_set: &RuleSet, frames: u32, threads: NonZeroUsize) -> Duration {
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
    let mut analyzer = Analyzer::with_options(
        std::slice::from_ref(rule_set),
        ViewingCondition::Default,
        format,
        AnalyzerOptions {
            threads,
            ..Default::default()
        },
    )
    .expect("a supported format and the threads");
    let mut spent = Duration::ZERO;
    for pts in 0..i64::from(frames) {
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

/// The options of one invocation.
struct Options {
    pictures: Vec<String>,
    frames: u32,
    repeat: usize,
    threads: NonZeroUsize,
}

fn options() -> Options {
    let mut options = Options {
        pictures: Vec::new(),
        frames: 60,
        repeat: 1,
        threads: NonZeroUsize::MIN,
    };
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = |name: &str| {
            arguments
                .next()
                .unwrap_or_else(|| panic!("{name} needs a value"))
        };
        let number = |name: &str, text: String| -> usize {
            text.parse()
                .unwrap_or_else(|_| panic!("{name} takes a whole number, not {text}"))
        };
        match argument.as_str() {
            "--picture" => {
                let name = value("--picture");
                assert!(
                    PICTURES.iter().any(|(known, _)| *known == name),
                    "there is no picture {name:?}"
                );
                options.pictures.push(name);
            }
            "--frames" => {
                let frames = number("--frames", value("--frames")).max(1);
                options.frames = u32::try_from(frames).expect("--frames fits in 32 bits");
            }
            "--repeat" => options.repeat = number("--repeat", value("--repeat")).max(1),
            "--threads" => {
                options.threads = NonZeroUsize::new(number("--threads", value("--threads")))
                    .expect("--threads takes a whole number above 0");
            }
            other => panic!("there is no option {other}"),
        }
    }
    options
}

fn hex_digest(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn picture_digest(picture: &[u16], frames: u32) -> String {
    let mut hasher = Sha3_256::new();
    hasher.update(frames.to_le_bytes());
    let mut buf = [0_u8; 2 * 2048];
    for chunk in picture.chunks(2048) {
        let mut cursor = 0;
        for &sample in chunk {
            buf[cursor..cursor + 2].copy_from_slice(&sample.to_le_bytes());
            cursor += 2;
        }
        hasher.update(&buf[..cursor]);
    }
    hex_digest(&hasher.finalize())
}

/// The fastest of `repeat` runs of `run`.
fn fastest(repeat: usize, run: impl Fn() -> Duration) -> Duration {
    (0..repeat).map(|_| run()).min().expect("at least one run")
}

fn main() {
    let options = options();
    let mut without = ITU_R_BT1702_3;
    without.pattern = None;
    let chosen = PICTURES.iter().filter(|(name, _)| {
        options.pictures.is_empty() || options.pictures.iter().any(|chosen| chosen == name)
    });
    for &(name, pattern) in chosen {
        let picture = picture(pattern);
        let digest = picture_digest(&picture, options.frames);
        let time = |rule_set| run(&picture, rule_set, options.frames, options.threads);
        reset_peak_memory();
        let flashes = fastest(options.repeat, || time(&without));
        let flash_memory = peak_memory_kb();
        reset_peak_memory();
        let both = fastest(options.repeat, || time(&ITU_R_BT1702_3));
        let both_memory = peak_memory_kb();
        let per_frame = |spent: Duration| (spent / options.frames).as_secs_f64() * 1_000.0;
        let memory = match (both_memory, flash_memory) {
            (Some(both), Some(flashes)) => format!("{} MiB", both.saturating_sub(flashes) / 1_024),
            _ => "not reported".to_owned(),
        };
        println!(
            "{name}: {:.2} ms per frame with the pattern check, \
             the pattern check {:.2} ms of it, memory {memory}, input {digest}",
            per_frame(both),
            per_frame(both.saturating_sub(flashes))
        );
    }
}
