//! A digest of the detailed results on generated content that Trace's test media do not cover:
//! Y'CbCr with subsampled chroma at 8 and 10 bit, SDR video, PQ and HLG, frame rates other than
//! 30, a frame rate fast enough for fast flashes to merge, and frames that come closer together
//! in the middle of a video.
//!
//! Every frame shows four pictures at once, one per quarter: black and white in turn, black and
//! red in turn, noise, and grey squares that move sideways. So every stage of the analysis has
//! work in every frame, every rule set has failures to report, and WCAG and the Trace proposal
//! have windows.
//!
//! The digests pin the results as they are. A change that is meant to leave every result as it
//! is, such as one that makes the analysis faster or splits its work over threads, must leave
//! them as they are. A change that alters a result on purpose raises the analysis versions of
//! the rule sets it reaches, as `result_digest.rs` asks, and pins the new digests here.

use psecheck_core::analysis::Analysis;
use psecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use psecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use psecheck_core::rule_set::{ISO_9241_391, RULE_SETS, ReliedOn, TRACE_2024};
use psecheck_core::viewing_condition::ViewingCondition;
use psecheck_testgen::workload::{Encoding, Palette, Picture, Workload, planes_420};
use sha3::{Digest, Sha3_256};

use crate::result_digest::{flash_text, hex, result_text};
use crate::support::analyse_frames;

/// The frame size: odd in both directions, so that the last column and row of 4:2:0 content
/// have a chroma sample of their own. Under the default viewing condition the windows of WCAG
/// and the Trace proposal scale to 85 by 64 and 104 by 104 pixels.
const WIDTH: u32 = 483;
const HEIGHT: u32 = 271;

/// One generated video.
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    bits: u8,
    colour: ColourDescription,
    /// The time base, as a numerator and a denominator.
    time_base: (u32, u32),
    /// The timestamp of each frame, in ticks of the time base.
    pts: fn(i64) -> i64,
    frames: i64,
    /// Whether some frames come so close together that fast flashes merge under ISO 9241-391
    /// and the Trace proposal.
    fast_flashes_merge: bool,
}

impl Case {
    fn format(&self) -> FrameFormat {
        FrameFormat {
            width: WIDTH,
            height: HEIGHT,
            bit_depth: BitDepth::new(self.bits).expect("a supported bit depth"),
            colour: self.colour,
            field_order: FieldOrder::Progressive,
        }
    }

    fn encoding(&self) -> Encoding {
        match self.colour.matrix {
            Matrix::Identity => Encoding::Rgb,
            Matrix::Bt2020NonConstant => Encoding::YCbCrBt2020,
            _ => Encoding::YCbCrBt709,
        }
    }

    /// The frames of the case, drawn one at a time.
    fn frames(self) -> impl Iterator<Item = Frame> {
        let format = self.format();
        let (width, height) = (WIDTH as usize, HEIGHT as usize);
        let mut workload = Workload::new(
            Picture::Quarters,
            width,
            height,
            Palette::new(self.bits, self.encoding()),
        );
        let time_base =
            TimeBase::new(self.time_base.0, self.time_base.1).expect("a time base above zero");
        (0..self.frames).map(move |index| {
            let colours = workload.next_frame();
            let pixels = if format.colour.matrix == Matrix::Identity {
                Pixels::PackedRgb(colours.into_iter().flatten().collect())
            } else {
                let [y, cb, cr] = planes_420(&colours, width, height);
                Pixels::PlanarYCbCr {
                    subsampling: ChromaSubsampling::Cs420,
                    y,
                    cb,
                    cr,
                }
            };
            let timestamp = Timestamp {
                pts: (self.pts)(index),
                time_base,
            };
            Frame::new(format, timestamp, pixels).expect("a valid frame")
        })
    }

    fn analysis(self) -> Analysis {
        analyse_frames(ViewingCondition::Default, self.frames(), &RULE_SETS)
    }
}

/// One frame per tick.
fn every_tick(index: i64) -> i64 {
    index
}

/// Frames 33 ms apart, apart from three frames 5 ms apart from frame 20 on: fast flashes merge
/// there under ISO 9241-391 and the Trace proposal, and the lookback reaches further back.
fn closer_in_the_middle(index: i64) -> i64 {
    match index {
        ..=20 => 33 * index,
        21 | 22 => 660 + 5 * (index - 20),
        _ => 670 + 33 * (index - 22),
    }
}

/// Seven videos and the SHA3-256 digest of the results of all six rule sets on each, analysed
/// together.
const PINNED: [(Case, &str); 7] = [
    (
        Case {
            name: "sRGB, 8 bit, 30 frames per second",
            bits: 8,
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            time_base: (1, 30),
            pts: every_tick,
            frames: 45,
            fast_flashes_merge: false,
        },
        "391e56de214ee84e4d23694e617b8be6138b03ae008569fb331202d3036f0f81",
    ),
    (
        Case {
            name: "sRGB, 8 bit, 144 frames per second",
            bits: 8,
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            time_base: (1, 144),
            pts: every_tick,
            frames: 160,
            fast_flashes_merge: true,
        },
        "a124c461e645128a862f30042a82364f7c0e2bd3602c589cf6c5caa1c0150901",
    ),
    (
        Case {
            name: "sRGB, 8 bit, frames that come closer in the middle",
            bits: 8,
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            time_base: (1, 1_000),
            pts: closer_in_the_middle,
            frames: 45,
            fast_flashes_merge: true,
        },
        "117492ac4c4a5cf66d9cd1e2d7787869f5bf60e8a74433e27a69128ae2a629e1",
    ),
    (
        Case {
            name: "SDR video, BT.709, 8 bit 4:2:0, 30,000/1,001 frames per second",
            bits: 8,
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            time_base: (1_001, 30_000),
            pts: every_tick,
            frames: 45,
            fast_flashes_merge: false,
        },
        "291361ae1370191af568226008756c4c8e1126c0aa6577e3b4bb1f5dd4e82443",
    ),
    (
        Case {
            name: "SDR video, BT.2020, 10 bit 4:2:0, 25 frames per second",
            bits: 10,
            colour: ColourDescription {
                primaries: Primaries::Bt2020,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt2020NonConstant,
                range: Range::Narrow,
            },
            time_base: (1, 25),
            pts: every_tick,
            frames: 40,
            fast_flashes_merge: false,
        },
        "c6b11ef15eff93d59aa02a614c13bdacd8033f56ec7df8e3dca24f3d5390ec92",
    ),
    (
        Case {
            name: "PQ, 10 bit 4:2:0, 60 frames per second",
            bits: 10,
            colour: ColourDescription {
                primaries: Primaries::Bt2020,
                transfer: Transfer::Pq,
                matrix: Matrix::Bt2020NonConstant,
                range: Range::Narrow,
            },
            time_base: (1, 60),
            pts: every_tick,
            frames: 80,
            fast_flashes_merge: false,
        },
        "d4bb0ca61ac7a26e1e58d6b6ccb7f14116df8adaa74b432137c44e2a18d66d35",
    ),
    (
        Case {
            name: "HLG, 10 bit 4:2:0, 50 frames per second",
            bits: 10,
            colour: ColourDescription {
                primaries: Primaries::Bt2020,
                transfer: Transfer::Hlg,
                matrix: Matrix::Bt2020NonConstant,
                range: Range::Narrow,
            },
            time_base: (1, 50),
            pts: every_tick,
            frames: 70,
            fast_flashes_merge: false,
        },
        "783481d7e6fde85b66326060990a3585f97bfc62167613da768ede19934e62a6",
    ),
];

/// The SHA3-256 digest of the flash results alone on each video of [`PINNED`], in its order:
/// the digests it held before the pattern check. They show that the pattern check changed no
/// flash result here either.
const FLASH_PART: [&str; 7] = [
    "63ec68a79ba44fc02905d0822392580c3efc2842989cd544509b376c2aa1e647",
    "ef01d80507f22ff3bb45886fd1be75b0926752336a3cadef9bfdf4f1fff2a684",
    "6e29f98ca09bad6da156f9b28e8ceed9501457d8c260c8ee3ceca3ee3ae28d45",
    "c6cb0835f8728a949993205dfad3b44d3e9e547a3a7b4625dbb17f0a367378af",
    "72f94f8f6f48d888eae044e6137c902ecc18a1bdc074dd50d36872a0ddcf3e5f",
    "36c9c0c900bdecce498783f2c41c863740c1538a3dbeb90a7f44e733cf264c62",
    "f556c58358dce3cc880de59544e74659c7aae0a154c3dc2e3cc5f234649743b9",
];

/// The SHA3-256 digest of everything the results of an analysis hold, and of their flash
/// results alone.
fn digests(case: &Case, analysis: &Analysis) -> (String, String) {
    let mut whole = Sha3_256::new();
    let mut flash = Sha3_256::new();
    for result in &analysis.results {
        whole.update(result_text("generated", case.name, analysis.frames, result));
        flash.update(flash_text("generated", case.name, analysis.frames, result));
    }
    (hex(&whole.finalize()), hex(&flash.finalize()))
}

#[test]
fn the_results_on_generated_content_have_not_changed() {
    let found: Vec<(&str, (String, String))> = PINNED
        .iter()
        .map(|(case, _)| (case.name, digests(case, &case.analysis())))
        .collect();
    let pinned: Vec<(&str, (String, String))> = PINNED
        .iter()
        .zip(FLASH_PART)
        .map(|((case, digest), flash)| (case.name, ((*digest).to_owned(), flash.to_owned())))
        .collect();
    assert_eq!(
        found, pinned,
        "a result on generated content changed; a change of results needs new analysis \
         versions, see result_digest.rs"
    );
}

/// Every rule set fails on every video, and fast flashes merge under ISO 9241-391 and the Trace
/// proposal exactly on the videos whose frames come close enough together. So the digests pin failures
/// of every rule set, and the merge.
#[test]
fn the_generated_videos_reach_what_they_are_meant_to_cover() {
    for (case, _) in &PINNED {
        let analysis = case.analysis();
        for result in &analysis.results {
            assert!(
                !result.failures.is_empty(),
                "{} has no failure to pin on {}",
                result.rule_set.standard,
                case.name
            );
            let merges = case.fast_flashes_merge
                && [ISO_9241_391.id, TRACE_2024.id].contains(&result.rule_set.id);
            assert_eq!(
                result
                    .interpretations
                    .iter()
                    .any(|interpretation| interpretation.relied_on == ReliedOn::FastFlashesMerged),
                merges,
                "whether fast flashes merge under {} on {}",
                result.rule_set.standard,
                case.name
            );
        }
    }
}

/// A rule set finds the same alone as together with the other five, on the videos where fast
/// flashes merge and on PQ content, where ITU-R BT.1702-3 and NHK/JBA share a detection stage.
/// Work that rule sets share must not change what any of them finds.
#[test]
fn every_rule_set_finds_alone_what_it_finds_with_the_others() {
    let cases = PINNED
        .iter()
        .map(|(case, _)| case)
        .filter(|case| case.fast_flashes_merge || case.colour.transfer == Transfer::Pq);
    for case in cases {
        let together = case.analysis();
        for with_the_others in &together.results {
            let rule_set = with_the_others.rule_set;
            let alone = analyse_frames(ViewingCondition::Default, case.frames(), &[rule_set]);
            assert_eq!(
                alone.results,
                std::slice::from_ref(with_the_others),
                "{} alone on {}",
                rule_set.standard,
                case.name
            );
        }
    }
}
