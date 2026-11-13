//! Test definitions, and the glue that feeds rendered frames to the analysis.

use psecheck_core::analysis::{Analysis, Analyzer, Verdict};
use psecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use psecheck_core::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
use psecheck_core::rule_set::{FlashKind, RULE_SETS, RuleSet};
use psecheck_testgen::{ColourEncoding, Layer, Mask, Rational, Samples, VideoDefinition};

pub use psecheck_core::analysis::Verdict::{Fail, Pass};

/// The verdicts of ITU-R BT.1702-3, Ofcom and ISO 9241-391, in that order.
pub type Verdicts = [Verdict; 3];

pub const ALL_PASS: Verdicts = [Pass, Pass, Pass];
pub const ALL_FAIL: Verdicts = [Fail, Fail, Fail];

/// The kinds of flash that the failures of ITU-R BT.1702-3, Ofcom and ISO
/// 9241-391 have, in that order.
pub type Kinds = [Vec<FlashKind>; 3];

/// The same kinds of flash under each of the three rule sets.
pub fn all_fail_for(kinds: &[FlashKind]) -> Kinds {
    [kinds.to_vec(), kinds.to_vec(), kinds.to_vec()]
}

pub const BLACK: [u16; 3] = [0, 0, 0];
pub const WHITE: [u16; 3] = [255, 255, 255];
/// The red primary of 8-bit sRGB: 42.52 cd/m2, a red share of 1.
pub const RED: [u16; 3] = [255, 0, 0];

pub fn grey(code: u16) -> [u16; 3] {
    [code, code, code]
}

/// A test video: an area of the frame shows one colour per frame, and the
/// rest stays at the background colour.
#[derive(Clone, Debug)]
pub struct Video {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub colour_encoding: ColourEncoding,
    /// Frames per second as a fraction.
    pub frame_rate: (u32, u32),
    pub background: [u16; 3],
    /// How many pixels show `colours`: the first ones in row order.
    pub area_pixels: usize,
    pub colours: Vec<[u16; 3]>,
}

impl Video {
    /// Four by four pixels of 8-bit sRGB that all show `colours`.
    pub fn full_frame(frame_rate: (u32, u32), colours: Vec<[u16; 3]>) -> Self {
        Self {
            width: 4,
            height: 4,
            bit_depth: 8,
            colour_encoding: ColourEncoding::Srgb,
            frame_rate,
            background: BLACK,
            area_pixels: 16,
            colours,
        }
    }

    pub fn definition(&self) -> VideoDefinition {
        let pixels = usize::try_from(self.width * self.height).expect("a small frame");
        let covered = (0..pixels).map(|pixel| pixel < self.area_pixels).collect();
        VideoDefinition {
            width: self.width,
            height: self.height,
            bit_depth: self.bit_depth,
            colour_encoding: self.colour_encoding,
            frame_rate: Rational {
                numerator: self.frame_rate.0,
                denominator: self.frame_rate.1,
            },
            lead_in: 0,
            background: self.background,
            layers: vec![Layer {
                mask: Mask::new(self.width, self.height, covered).expect("one value per pixel"),
                colours: self.colours.iter().copied().map(Some).collect(),
            }],
        }
    }

    /// The verdicts of the three rule sets.
    pub fn verdicts(&self) -> Verdicts {
        verdicts(&self.definition())
    }

    /// The kinds of flash the three rule sets fail for.
    pub fn kinds(&self) -> Kinds {
        kinds(&self.definition())
    }
}

/// One colour per frame for a pixel that starts at `first` and changes to the
/// other colour at each frame listed in `changes`, for `frames` frames.
pub fn toggling(
    first: [u16; 3],
    other: [u16; 3],
    changes: &[usize],
    frames: usize,
) -> Vec<[u16; 3]> {
    (0..frames)
        .map(|frame| {
            let so_far = changes.iter().filter(|&&change| change <= frame).count();
            if so_far % 2 == 0 { first } else { other }
        })
        .collect()
}

/// `pattern` repeated `times` times.
pub fn repeated(pattern: &[[u16; 3]], times: usize) -> Vec<[u16; 3]> {
    pattern.repeat(times)
}

/// The frame format the analysis reads a test generator frame as.
pub fn format_of(frame: &psecheck_testgen::Frame) -> FrameFormat {
    let (transfer, range) = match frame.colour_encoding {
        ColourEncoding::Srgb => (Transfer::Srgb, Range::Full),
        ColourEncoding::Bt709Video => (Transfer::SdrVideo, Range::Narrow),
    };
    FrameFormat {
        width: frame.width,
        height: frame.height,
        bit_depth: BitDepth::new(frame.bit_depth).expect("a bit depth the generator renders"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer,
            matrix: Matrix::Identity,
            range,
        },
        field_order: FieldOrder::Progressive,
    }
}

/// A test generator frame as a frame of the analysis.
pub fn core_frame(frame: psecheck_testgen::Frame) -> Frame {
    let format = format_of(&frame);
    let timestamp = Timestamp {
        pts: frame.timestamp,
        time_base: TimeBase::new(frame.time_base.numerator, frame.time_base.denominator)
            .expect("a frame rate above zero"),
    };
    let samples = match frame.samples {
        Samples::Eight(samples) => samples.into_iter().map(u16::from).collect(),
        Samples::Sixteen(samples) => samples,
    };
    Frame::new(format, timestamp, Pixels::PackedRgb(samples)).expect("a rendered frame is valid")
}

/// Renders `definition` and analyses it against `rule_sets`.
pub fn analyse(definition: &VideoDefinition, rule_sets: &[RuleSet]) -> Analysis {
    let mut frames = definition
        .frames()
        .expect("a definition that renders")
        .map(core_frame)
        .peekable();
    let format = *frames.peek().expect("at least one frame").format();
    let mut analyzer = Analyzer::new(rule_sets, format).expect("content the rule sets can measure");
    for frame in frames {
        analyzer.push(&frame).expect("frames in order");
    }
    analyzer.finish().expect("at least one frame")
}

/// The ids of the interpretations a verdict of `rule_set` on `video` relied
/// on.
pub fn interpretation_ids(video: &Video, rule_set: RuleSet) -> Vec<&'static str> {
    analyse(&video.definition(), &[rule_set]).results[0]
        .interpretations
        .iter()
        .map(|interpretation| interpretation.id)
        .collect()
}

/// The verdicts of the three rule sets on `definition`.
///
/// The rule sets are analysed together, where they share work, and each on
/// its own. Both must give the same result, or the sharing is wrong.
pub fn verdicts(definition: &VideoDefinition) -> Verdicts {
    let together = analyse(definition, &RULE_SETS);
    for (rule_set, shared) in RULE_SETS.iter().zip(&together.results) {
        let alone = analyse(definition, &[*rule_set]);
        assert_eq!(
            &alone.results[0], shared,
            "{} gives another result on its own than together with the other rule sets",
            rule_set.standard
        );
    }
    [
        together.results[0].verdict,
        together.results[1].verdict,
        together.results[2].verdict,
    ]
}

/// The kinds of flash each of the three rule sets fails for on `definition`,
/// in the order of the failures and each kind once. A rule set that passes
/// has none.
pub fn kinds(definition: &VideoDefinition) -> Kinds {
    // Analysed together and alone, like the verdicts.
    verdicts(definition);
    let analysis = analyse(definition, &RULE_SETS);
    [0, 1, 2].map(|rule_set| {
        let mut kinds: Vec<FlashKind> = Vec::new();
        for failure in &analysis.results[rule_set].failures {
            if !kinds.contains(&failure.kind) {
                kinds.push(failure.kind);
            }
        }
        kinds
    })
}
