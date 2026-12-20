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
//! them as they are. A change that alters a result on purpose sets the analysis versions of the
//! rule sets it reaches as `result_digest.rs` asks, and pins the new digests here. A change
//! that only adds an interpretation a result lists, and can change no verdict, pins the new
//! digests and keeps the versions, see `docs/agents/rust-style.md`.

use std::num::NonZeroUsize;
use std::sync::OnceLock;

use seizurecheck_core::analysis::Analysis;
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS, ReliedOn, TRACE_2024,
};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::workload::{Encoding, Palette, Picture, Workload, planes_420};
use sha3::{Digest, Sha3_256};

use crate::result_digest::{flash_text, hex, result_text};
use crate::support::{
    analyse_frames_with_patterns, analyse_side_by_side, analyse_side_by_side_with_workers,
    analyse_slice_on_threads, analyse_slice_with_patterns,
    assert_keeps_every_failure_within_the_lookback, within_the_lookback_alone,
};

/// The frame size: odd in both directions, so that the last column and row of 4:2:0 content
/// have a chroma sample of their own. Under the default viewing condition the fields of WCAG
/// and the Trace proposal scale to 85.8 by 64.4 and 104.7 by 104.7 pixels, in windows of 86 by
/// 65 and 105 by 105. The 271 rows are 16 bands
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
                let mut flat = Vec::with_capacity(colours.len() * 3);
                for rgb in colours {
                    flat.extend_from_slice(&rgb);
                }
                Pixels::PackedRgb(flat)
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
}

/// The analyses with the usual thread count, shared by the digest and coverage tests.
fn pinned_analyses() -> &'static [Analysis] {
    static ANALYSES: OnceLock<Vec<Analysis>> = OnceLock::new();
    ANALYSES.get_or_init(|| {
        analyse_side_by_side(&PINNED, |(case, _)| {
            analyse_frames_with_patterns(ViewingCondition::Default, case.frames(), &RULE_SETS)
        })
    })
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
        "2210eec8cf4680ecd0fd34a2071921078985ae42d476e5240c7f5940f9ee5cfb",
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
        "1f57a616b33f0d5b16a371606f4e207d0b3c9bd6058c220b1731ad55f8dab11c",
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
        "eff62147555613a5a685b2a2c7b394752e2684e84659be361a8e2c3555f6e15f",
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
        "a8a66b297b62a351100c17b0f29bca2aa0bf1abc8d608266fb3c11edbc23ff5b",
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
        "30f2f1a7c17d945a8ff97c341988d99bd6933d7ba6884e0a98079ea89a31ec07",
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
        "c2d3574655cdfe5ba708d656b50ccf65eee5dfe3f002d9d2227e5fb85945a639",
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
        "e75792bdba31f0b96381533a1e73bf14f33dbf28d1074889f16c5b949ca77e3c",
    ),
];

/// The SHA3-256 digest of the flash results alone on each video of [`PINNED`], in its order.
/// They show that the pattern check changed no flash result here either.
const FLASH_PART: [&str; 7] = [
    "df06998f13b938570496b3432249e31730e6d678c232b2425e9d794333c2241f",
    "6c17bb24b2bd40b96afe774187e01b0cde31d9d8581de36966eb17238e6ae732",
    "596f05f5645f44abdbc211b27738d5944afdf84df8b0272ef6410d89a9169ac7",
    "03586b1b5d08094358ec8fcbe80ec7b7873c47cffc508c21f601dc28abaf7773",
    "71824aef4540e148db0152c2ec0fc115c7fcf584eb9ed318785ca268f6360325",
    "6a6ab3a1a08cb88ec3c75c54f5c84c1aaa912d9b63fbeab3a9e04e5918a46a67",
    "e526d32a4369d00beb727947f614bed31260f812e4298a4f8d43d95636e60ae6",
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
        .zip(pinned_analyses())
        .map(|((case, _), analysis)| (case.name, digests(case, analysis)))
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
    for ((case, _), analysis) in PINNED.iter().zip(pinned_analyses()) {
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
    let cases: Vec<_> = PINNED
        .iter()
        .zip(pinned_analyses())
        .filter(|((case, _), _)| case.fast_flashes_merge || case.colour.transfer == Transfer::Pq)
        .collect();
    let rendered: Vec<Vec<Frame>> =
        analyse_side_by_side(&cases, |((case, _), _)| case.frames().collect());
    let work: Vec<_> = cases
        .iter()
        .zip(&rendered)
        .flat_map(|(((case, _), together), frames)| {
            together
                .results
                .iter()
                .map(move |with_the_others| (case, frames, with_the_others))
        })
        .collect();
    analyse_side_by_side(&work, |&(case, frames, with_the_others)| {
        let rule_set = with_the_others.rule_set;
        let alone = analyse_slice_with_patterns(ViewingCondition::Default, frames, &[rule_set]);
        assert_eq!(
            alone.results,
            std::slice::from_ref(with_the_others),
            "{} alone on {}",
            rule_set.standard,
            case.name
        );
    });
}

/// The broadcast rule sets count luminance transitions under either reading, so every frame
/// that fails within the lookback alone, as they counted before, fails on every pinned video.
#[test]
fn every_failure_within_the_lookback_alone_remains() {
    let broadcast = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020];
    let lookback_alone = broadcast.map(within_the_lookback_alone);
    analyse_side_by_side(&PINNED, |(case, _)| {
        let found =
            analyse_frames_with_patterns(ViewingCondition::Default, case.frames(), &broadcast);
        let alone =
            analyse_frames_with_patterns(ViewingCondition::Default, case.frames(), &lookback_alone);
        assert_keeps_every_failure_within_the_lookback(&found, &alone, case.name);
    });
}

#[test]
fn every_number_of_threads_gives_the_same_analysis() {
    let rendered: Vec<Vec<Frame>> =
        analyse_side_by_side(&PINNED, |(case, _)| case.frames().collect());
    let one = NonZeroUsize::new(1).expect("at least one thread");
    let one_thread = analyse_side_by_side(&rendered, |frames| {
        analyse_slice_on_threads(ViewingCondition::Default, frames, &RULE_SETS, one)
    });
    let cases: Vec<_> = PINNED.iter().zip(&rendered).zip(&one_thread).collect();
    let processors = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    for threads in [2, 3, 16] {
        let count = NonZeroUsize::new(threads).expect("at least one thread");
        let workers = (processors / threads).max(1);
        analyse_side_by_side_with_workers(workers, &cases, |(((case, _), frames), baseline)| {
            assert!(
                analyse_slice_on_threads(ViewingCondition::Default, frames, &RULE_SETS, count)
                    == **baseline,
                "{} gives another analysis on {threads} threads than on one",
                case.name
            );
        });
    }
}
