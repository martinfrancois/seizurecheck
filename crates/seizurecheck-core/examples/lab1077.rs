//! Trial only: `lab1077 <width> <height> <fps> <srgb|video>` reads packed RGB of 8 bits.
use std::io::Read as _;
use std::num::NonZeroUsize;

use seizurecheck_core::analysis::{Analyzer, AnalyzerOptions};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::{ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1};
use seizurecheck_core::viewing_condition::ViewingCondition;

#[expect(clippy::cast_precision_loss, reason = "a share to print")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args[i].parse::<u32>().expect("a number");
    let (width, height, fps) = (number(0), number(1), number(2));
    let (transfer, range) = if args[3] == "srgb" {
        (Transfer::Srgb, Range::Full)
    } else {
        (Transfer::SdrVideo, Range::Full)
    };
    let format = FrameFormat {
        width,
        height,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer,
            matrix: Matrix::Identity,
            range,
        },
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(1, fps).expect("a rate");
    let options = AnalyzerOptions {
        threads: NonZeroUsize::new(1).expect("one"),
        ..Default::default()
    };
    let rules = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020];
    let mut analyzer = Analyzer::with_options(&rules, ViewingCondition::Default, format, options)
        .expect("a format");
    let mut bytes = vec![0_u8; width as usize * height as usize * 3];
    let mut input = std::io::stdin().lock();
    let mut pts = 0;
    while input.read_exact(&mut bytes).is_ok() {
        let pixels = Pixels::PackedRgb(bytes.iter().map(|&b| u16::from(b)).collect());
        let frame = Frame::new(format, Timestamp { pts, time_base }, pixels).expect("a frame");
        analyzer.push(&frame).expect("frames in order");
        pts += 1;
    }
    let analysis = analyzer.finish().expect("a frame");
    let total = f64::from(width) * f64::from(height);
    let mut line = String::new();
    for result in &analysis.results {
        let pattern = result.pattern.as_ref().expect("a pattern check");
        let mut kinds: Vec<String> = pattern
            .failures
            .iter()
            .map(|f| format!("{:?}:{:.1}%", f.kind, 100.0 * f.area_pixels as f64 / total))
            .collect();
        kinds.dedup();
        line.push(' ');
        if kinds.is_empty() {
            line.push_str("pass");
        } else {
            line.push_str(&kinds.join("+"));
        }
    }
    println!("{pts} frames{line}");
}
