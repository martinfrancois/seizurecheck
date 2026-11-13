//! Measures how long the analysis takes per frame and how much memory it
//! holds, on generated 1920 by 1080 frames.
//!
//! ```text
//! cargo run --release -p psecheck-core --example analysis_speed
//! ```
//!
//! Each line is one run of 150 frames at 30 frames per second: the content,
//! the picture, the rule sets, the time per frame without the time to build
//! the frame, and the most memory the process has held up to that line, where
//! the system reports it. The figure includes the frame being analysed.

use std::time::{Duration, Instant};

use psecheck_core::analysis::{Analyzer, Verdict};
use psecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use psecheck_core::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
use psecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1, RULE_SETS, RuleSet, TRACE_2024, WCAG_2_3_1,
};
use psecheck_core::viewing_condition::ViewingCondition;

const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;
const FRAMES: u32 = 150;
const FRAMES_PER_SECOND: u32 = 30;

/// What the frames show.
#[derive(Clone, Copy)]
enum Picture {
    /// The same grey in every frame: no transition anywhere.
    Still,
    /// Black and white frames in turn: every pixel has a luminance
    /// transition in every frame, the most work the counting of luminance
    /// transitions can get.
    Flashing,
    /// Black and red frames in turn: every pixel has a luminance transition
    /// and a red transition in every frame, the most work both kinds of
    /// counting can get.
    FlashingRed,
    /// Samples from a random number generator, new in every frame.
    Noise,
}

impl Picture {
    fn name(self) -> &'static str {
        match self {
            Self::Still => "still",
            Self::Flashing => "flashing",
            Self::FlashingRed => "flashing red",
            Self::Noise => "noise",
        }
    }
}

/// A xorshift generator, so every run measures the same frames.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn format(transfer: Transfer, range: Range) -> FrameFormat {
    FrameFormat {
        width: WIDTH,
        height: HEIGHT,
        bit_depth: BitDepth::new(8).expect("8 bits are supported"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer,
            matrix: Matrix::Identity,
            range,
        },
        field_order: FieldOrder::Progressive,
    }
}

fn samples(picture: Picture, frame: i64, range: Range, random: &mut Random) -> Vec<u16> {
    let count = usize::try_from(WIDTH * HEIGHT * 3).expect("a sample count fits in usize");
    let (black, white) = match range {
        Range::Narrow => (16, 235),
        Range::Full => (0, 255),
    };
    match picture {
        Picture::Still => vec![u16::midpoint(black, white); count],
        Picture::Flashing => vec![if frame % 2 == 0 { black } else { white }; count],
        Picture::FlashingRed => {
            let red_component = if frame % 2 == 0 { black } else { white };
            [red_component, black, black].repeat(count / 3)
        }
        Picture::Noise => (0..count)
            .map(|_| {
                let step =
                    u16::try_from(random.next() % u64::from(white - black + 1)).expect("below 256");
                black + step
            })
            .collect(),
    }
}

/// Analyses one generated video and returns the time spent in `push` and
/// `finish`, and how many rule sets it fails.
fn run(picture: Picture, format: FrameFormat, rule_sets: &[RuleSet]) -> (Duration, usize) {
    let time_base = TimeBase::new(1, FRAMES_PER_SECOND).expect("a frame rate above zero");
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut analyzer =
        Analyzer::new(rule_sets, ViewingCondition::Default, format).expect("SDR content");
    let mut spent = Duration::ZERO;
    for pts in (0..FRAMES).map(i64::from) {
        let pixels = Pixels::PackedRgb(samples(picture, pts, format.colour.range, &mut random));
        let frame = Frame::new(format, Timestamp { pts, time_base }, pixels).expect("valid frame");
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
    (spent, failed)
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

fn main() {
    let srgb = format(Transfer::Srgb, Range::Full);
    let video = format(Transfer::SdrVideo, Range::Narrow);
    let broadcast = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391];
    let runs: [(&str, FrameFormat, &str, &[RuleSet]); 9] = [
        ("sRGB", srgb, "ITU-R", &[ITU_R_BT1702_3]),
        (
            "sRGB",
            srgb,
            "ITU-R and Ofcom",
            &[ITU_R_BT1702_3, OFCOM_ANNEX_1],
        ),
        ("sRGB", srgb, "ISO", &[ISO_9241_391]),
        ("sRGB", srgb, "ITU-R, Ofcom and ISO", &broadcast),
        ("sRGB", srgb, "WCAG", &[WCAG_2_3_1]),
        ("sRGB", srgb, "Trace 2024", &[TRACE_2024]),
        ("sRGB", srgb, "all five", &RULE_SETS),
        ("SDR video", video, "ITU-R, Ofcom and ISO", &broadcast),
        ("SDR video", video, "all five", &RULE_SETS),
    ];
    // Smallest first, so the peak memory printed on a line belongs to it or
    // to a run that held no more.
    for (content, format, names, rule_sets) in runs {
        for picture in [
            Picture::Still,
            Picture::Flashing,
            Picture::FlashingRed,
            Picture::Noise,
        ] {
            let (spent, failed) = run(picture, format, rule_sets);
            let per_frame = (spent / FRAMES).as_secs_f64() * 1_000.0;
            println!(
                "{content}, {}, {names}: {per_frame:.1} ms per frame, {failed} failed, peak memory {}",
                picture.name(),
                peak_memory()
            );
        }
    }
}
