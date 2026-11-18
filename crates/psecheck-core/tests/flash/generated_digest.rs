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
//! the rule sets it reaches, as `result_digest.rs` asks, and pins the new digests here. A change
//! that only adds an interpretation a result lists, and can change no verdict, pins the new
//! digests and keeps the versions, see `docs/agents/rust-style.md`.

use std::num::NonZeroUsize;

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
use crate::support::{analyse_frames_on_threads, analyse_frames_with_patterns};

/// The frame size: odd in both directions, so that the last column and row of 4:2:0 content
/// have a chroma sample of their own. Under the default viewing condition the windows of WCAG
/// and the Trace proposal scale to 85 by 64 and 104 by 104 pixels. The 271 rows are 16 bands
/// of 16 rows, where the work on a frame splits over threads, and a last band of 15.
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
        analyse_frames_with_patterns(ViewingCondition::Default, self.frames(), &RULE_SETS)
    }

    fn analysis_on_threads(self, threads: usize) -> Analysis {
        let threads = NonZeroUsize::new(threads).expect("at least one thread");
        analyse_frames_on_threads(
            ViewingCondition::Default,
            self.frames(),
            &RULE_SETS,
            threads,
        )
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
        "cde707c4161718618533d4a0c1b92e3fd425e4d67929ac7d1acd41888b543817",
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
        "1a61ee0aaf271d485170b6c8627bfaf1454042f9541219b52f781449497ddf39",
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
        "705ae045a34149acf2e7376427fbf7b22b749161aa5bc5a2400e2f1c500788e5",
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
        "7a99b7431b5871aecff389718aee92908a086c15f8bec54b27bfdbdb4818c7df",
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
        "b1df17e4ff3d4a8b142833ae19ed5d705b6b83e0d5041b9dfd8650760e285564",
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
        "c00a34efdba06c46b1012004a0d9a16dd4d54fb1ccd0db74b731b8e32d7effa2",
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
        "9d9385c172f94b4448948c279ea0e520f07d544fb714233314e717d3d0d076a9",
    ),
];

/// The SHA3-256 digest of the flash results alone on each video of [`PINNED`], in its order.
/// They show that the pattern check changed no flash result here either.
const FLASH_PART: [&str; 7] = [
    "aac9cf60988ab13d5bf39f83fcf9826eef116cee129b51bb80c864f417636ab0",
    "83b07f00cd1aefba46530c228e722d67a66fd96ad589c95ff9736fa0df936982",
    "20649a27dcbe3cfe13e700fb2f22505f088676c4b30d39b75921e79cb99f5715",
    "384dc86a06d68b67f27540ef0c81f1be49d40c6741c999f3138c2f05a426455d",
    "4a63ffa891de5110e0deeb689f9e3352db1bc680862b7829800a146806ac8ff5",
    "0ea1d7cf2176e8cb2805af98249b14e267eaabf81e1796c52071711b46f9ce16",
    "1ff36594d6858903dc396f601e8069fd317fc57599f4c30f138d0b8d5dc475e3",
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
            let alone =
                analyse_frames_with_patterns(ViewingCondition::Default, case.frames(), &[rule_set]);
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

#[test]
fn every_number_of_threads_gives_the_same_analysis() {
    for (case, _) in &PINNED {
        let on_one_thread = case.analysis_on_threads(1);
        for threads in [2, 3, 16] {
            assert!(
                case.analysis_on_threads(threads) == on_one_thread,
                "{} gives another analysis on {threads} threads than on one",
                case.name
            );
        }
    }
}
