//! Measures how long the analysis takes per frame and how much memory it
//! holds, on generated frames. `docs/performance.md` in the repository says
//! how to read the figures and holds the latest ones.
//!
//! ```text
//! cargo run --release -p seizurecheck-core --example analysis_speed -- "all six" --frames 60
//! ```
//!
//! Each line is the fastest of the runs of one content, picture and
//! selection of rule sets, at 30 frames per second: the content, the
//! picture, the rule sets, the time per frame without the time to build the
//! frame, the frames per second that time allows, and the most memory
//! the process held during the run, where the system reports it. The memory
//! includes the frame being analysed. Where the system can't reset that
//! figure between runs, it is the most memory the process has held up to
//! that line.
//!
//! Options, each of which narrows or changes the runs:
//!
//! - a name of a selection of rule sets, such as `"NHK/JBA"` or `"all six"`:
//!   only the runs with one of the named selections;
//! - `--content <name>`: only the runs of that content, such as `sRGB` or
//!   `"PQ 10 bit"`;
//! - `--picture <name>`: only that picture, such as `noise`;
//! - `--size 2160p`: frames of 3840 by 2160 pixels instead of 1920 by 1080;
//! - `--frames <n>`: `n` frames per run instead of 150, at least 1;
//! - `--repeat <n>`: each run `n` times, printing the fastest, so that other
//!   work on the machine weighs less;
//! - `--threads <n>`: the analysis on `n` threads instead of the calling
//!   thread alone.

use std::fmt::Write as _;
use std::num::NonZeroUsize;
use std::time::{Duration, Instant};

use seizurecheck_core::analysis::{Analyzer, AnalyzerOptions, Verdict};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS, RuleSet, TRACE_2024,
    WCAG_2_3_1,
};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::workload::{Encoding, Palette, Picture, Workload, planes_420};
use sha3::{Digest as _, Sha3_256};

const FRAMES_PER_SECOND: u32 = 30;

/// The pictures measured, in this order.
const PICTURES: [Picture; 5] = [
    Picture::Still,
    Picture::Flashing,
    Picture::FlashingRed,
    Picture::Noise,
    Picture::Pan,
];

/// How the frames of one kind of content are stored: packed R'G'B' as an
/// image file decodes to, or 4:2:0 Y'CbCr as a video file decodes to.
#[derive(Clone, Copy)]
struct Content {
    name: &'static str,
    format: FrameFormat,
    encoding: Encoding,
}

fn content(
    name: &'static str,
    (width, height): (u32, u32),
    bits: u8,
    colour: ColourDescription,
) -> Content {
    Content {
        name,
        format: FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(bits).expect("a supported bit depth"),
            colour,
            field_order: FieldOrder::Progressive,
        },
        encoding: match colour.matrix {
            Matrix::Identity => Encoding::Rgb,
            Matrix::Bt2020NonConstant => Encoding::YCbCrBt2020,
            _ => Encoding::YCbCrBt709,
        },
    }
}

fn video_colour(primaries: Primaries, transfer: Transfer) -> ColourDescription {
    ColourDescription {
        primaries,
        transfer,
        matrix: match primaries {
            Primaries::Bt2020 => Matrix::Bt2020NonConstant,
            _ => Matrix::Bt709,
        },
        range: Range::Narrow,
    }
}

/// The frame with these code values, in the layout of the content.
fn frame(format: FrameFormat, timestamp: Timestamp, colours: &[[u16; 3]]) -> Frame {
    let pixels = if format.colour.matrix == Matrix::Identity {
        Pixels::PackedRgb(colours.iter().flatten().copied().collect())
    } else {
        let width = usize::try_from(format.width).expect("a width fits in usize");
        let height = usize::try_from(format.height).expect("a height fits in usize");
        let [y, cb, cr] = planes_420(colours, width, height);
        Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y,
            cb,
            cr,
        }
    };
    Frame::new(format, timestamp, pixels).expect("a valid frame")
}

fn hex_digest(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn update_colours_digest(hasher: &mut Sha3_256, colours: &[[u16; 3]]) {
    let mut buf = [0_u8; 6 * 1024];
    for chunk in colours.chunks(1024) {
        let mut cursor = 0;
        for &[r, g, b] in chunk {
            buf[cursor..cursor + 2].copy_from_slice(&r.to_le_bytes());
            buf[cursor + 2..cursor + 4].copy_from_slice(&g.to_le_bytes());
            buf[cursor + 4..cursor + 6].copy_from_slice(&b.to_le_bytes());
            cursor += 6;
        }
        hasher.update(&buf[..cursor]);
    }
}

/// What one run measured.
struct Measured {
    spent: Duration,
    failed: usize,
    input_digest: String,
}

/// Analyses one generated video and returns the time spent in `push` and
/// `finish`, and how many rule sets it fails.
fn run(
    picture: Picture,
    content: Content,
    rule_sets: &[RuleSet],
    frames: usize,
    threads: NonZeroUsize,
) -> Measured {
    let format = content.format;
    let time_base = TimeBase::new(1, FRAMES_PER_SECOND).expect("a frame rate above zero");
    let mut workload = Workload::new(
        picture,
        usize::try_from(format.width).expect("a width fits in usize"),
        usize::try_from(format.height).expect("a height fits in usize"),
        Palette::new(format.bit_depth.bits(), content.encoding),
    );
    let mut analyzer = Analyzer::with_options(
        rule_sets,
        ViewingCondition::Default,
        format,
        AnalyzerOptions {
            threads,
            ..Default::default()
        },
    )
    .expect("a supported format and the threads");
    let mut spent = Duration::ZERO;
    let mut hasher = Sha3_256::new();
    for pts in 0..i64::try_from(frames).expect("a frame count fits in i64") {
        let colours = workload.next_frame();
        update_colours_digest(&mut hasher, &colours);
        let frame = frame(format, Timestamp { pts, time_base }, &colours);
        let start = Instant::now();
        analyzer.push(&frame).expect("frames in order");
        spent += start.elapsed();
    }
    let start = Instant::now();
    let analysis = analyzer.finish().expect("at least one frame");
    spent += start.elapsed();
    let failed = analysis
        .results
        .iter()
        .filter(|result| result.verdict == Verdict::Fail)
        .count();
    Measured {
        spent,
        failed,
        input_digest: hex_digest(&hasher.finalize()),
    }
}

/// Starts the count of the most memory the process holds anew, on systems
/// that allow it through `/proc`.
fn reset_peak_memory() {
    // Writing 5 resets the peak resident set size of the process (Linux
    // 4.0 and later). Elsewhere the figure keeps growing over the runs.
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

/// The most memory the process has held so far, as the system words it, on
/// systems that report it in `/proc`.
fn peak_memory() -> String {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("VmHWM:"))
                .map(|peak| peak.trim().to_owned())
        })
        .unwrap_or_else(|| "not reported".to_owned())
}

/// The options of one invocation.
struct Options {
    selections: Vec<String>,
    contents: Vec<String>,
    pictures: Vec<String>,
    size: (u32, u32),
    frames: usize,
    repeat: usize,
    threads: NonZeroUsize,
}

fn options() -> Options {
    let mut options = Options {
        selections: Vec::new(),
        contents: Vec::new(),
        pictures: Vec::new(),
        size: (1920, 1080),
        frames: 150,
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
            "--content" => options.contents.push(value("--content")),
            "--picture" => options.pictures.push(value("--picture")),
            "--size" => {
                options.size = match value("--size").as_str() {
                    "1080p" => (1920, 1080),
                    "2160p" => (3840, 2160),
                    other => panic!("--size takes 1080p or 2160p, not {other}"),
                }
            }
            "--frames" => options.frames = number("--frames", value("--frames")).max(1),
            "--repeat" => options.repeat = number("--repeat", value("--repeat")).max(1),
            "--threads" => {
                options.threads = NonZeroUsize::new(number("--threads", value("--threads")))
                    .expect("--threads takes a whole number above 0");
            }
            other if other.starts_with("--") => panic!("there is no option {other}"),
            _ => options.selections.push(argument),
        }
    }
    options
}

/// Stops with a message when one of `chosen` names none of `known`, so that
/// a misspelt name doesn't quietly measure nothing.
fn check_names(what: &str, chosen: &[String], known: &[&str]) {
    for name in chosen {
        assert!(
            known.contains(&name.as_str()),
            "there is no {what} {name:?}"
        );
    }
}

/// Stops with a message when a name in `options` matches none of `runs`.
fn check_choices(options: &Options, runs: &[(Content, &str, &[RuleSet])]) {
    let selections: Vec<&str> = runs.iter().map(|(_, names, _)| *names).collect();
    let contents: Vec<&str> = runs.iter().map(|(content, _, _)| content.name).collect();
    let pictures = PICTURES.map(Picture::name);
    check_names("selection of rule sets", &options.selections, &selections);
    check_names("content", &options.contents, &contents);
    check_names("picture", &options.pictures, &pictures);
}

/// Whether `name` is one of `chosen`, or nothing was chosen.
fn is_chosen(chosen: &[String], name: &str) -> bool {
    chosen.is_empty() || chosen.iter().any(|chosen| chosen == name)
}

fn main() {
    let options = options();
    let size = options.size;
    let srgb = content(
        "sRGB",
        size,
        8,
        ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::Srgb,
            matrix: Matrix::Identity,
            range: Range::Full,
        },
    );
    let video = content(
        "SDR video",
        size,
        8,
        video_colour(Primaries::Bt709, Transfer::SdrVideo),
    );
    let video_10_bit = content(
        "SDR video 10 bit",
        size,
        10,
        video_colour(Primaries::Bt2020, Transfer::SdrVideo),
    );
    let pq = content(
        "PQ 10 bit",
        size,
        10,
        video_colour(Primaries::Bt2020, Transfer::Pq),
    );
    let hlg = content(
        "HLG 10 bit",
        size,
        10,
        video_colour(Primaries::Bt2020, Transfer::Hlg),
    );
    let broadcast = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391];
    let without_nhk_jba = [
        ITU_R_BT1702_3,
        OFCOM_ANNEX_1,
        WCAG_2_3_1,
        ISO_9241_391,
        TRACE_2024,
    ];
    let runs: [(Content, &str, &[RuleSet]); 17] = [
        (srgb, "ITU-R", &[ITU_R_BT1702_3]),
        (srgb, "ITU-R and Ofcom", &[ITU_R_BT1702_3, OFCOM_ANNEX_1]),
        (srgb, "ISO", &[ISO_9241_391]),
        (srgb, "NHK/JBA", &[NHK_JBA_2020]),
        (srgb, "ITU-R, Ofcom and ISO", &broadcast),
        (srgb, "WCAG", &[WCAG_2_3_1]),
        (srgb, "Trace 2024", &[TRACE_2024]),
        (srgb, "all but NHK/JBA", &without_nhk_jba),
        (srgb, "all six", &RULE_SETS),
        (video, "ITU-R, Ofcom and ISO", &broadcast),
        (video, "all but NHK/JBA", &without_nhk_jba),
        (video, "all six", &RULE_SETS),
        (video_10_bit, "all six", &RULE_SETS),
        (pq, "ITU-R, Ofcom and ISO", &broadcast),
        (pq, "all but NHK/JBA", &without_nhk_jba),
        (pq, "all six", &RULE_SETS),
        (hlg, "all six", &RULE_SETS),
    ];
    check_choices(&options, &runs);
    // Smallest first, so that where the peak can't be reset, the peak memory
    // printed on a line belongs to it or to a run that held no more.
    for (content, names, rule_sets) in runs {
        if !is_chosen(&options.selections, names) || !is_chosen(&options.contents, content.name) {
            continue;
        }
        for picture in PICTURES {
            if !is_chosen(&options.pictures, picture.name()) {
                continue;
            }
            reset_peak_memory();
            let fastest = (0..options.repeat)
                .map(|_| run(picture, content, rule_sets, options.frames, options.threads))
                .min_by_key(|measured| measured.spent)
                .expect("at least one run");
            let frames = u32::try_from(options.frames).expect("a frame count fits in u32");
            let per_frame = (fastest.spent / frames).as_secs_f64() * 1_000.0;
            println!(
                "{}, {}, {names}: {per_frame:.2} ms per frame, {:.1} frames per second, \
                 {} failed, peak memory {}, input {}",
                content.name,
                picture.name(),
                1_000.0 / per_frame,
                fastest.failed,
                peak_memory(),
                fastest.input_digest
            );
        }
    }
}
