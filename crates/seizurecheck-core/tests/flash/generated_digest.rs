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
        "a1d42c990148044e69dbcb0981163e546c476e11b8f261c445e28f48d01ece12",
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
        "fe56aa75ba56355946982685b8aab6bf358fcea9c99f42ee4b0b9f5483bba823",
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
        "be50a5e58a42dd671ee18f50984e876945d05e5526943e5d4a37cb557aef527f",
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
        "457502b8a7bab4392d9d671025b3b0d0600d0908aa9faa84fb8213431de84557",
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
        "9ebad9c6d9cb69918b2face52e75233f6d0da19afc7503093715e8cc08e4addf",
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
        "9a9e1cf84ae347eb72ff108ad21c48cc1c2de2afbcb16b1126b05c9baf3e1fef",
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
        "17fc0145b50831408fb165a3b4332513713d5f9e4e0fe7e52049de040d898daf",
    ),
];

/// The SHA3-256 digest of the flash results alone on each video of [`PINNED`], in its order.
/// They show that the pattern check changed no flash result here either.
const FLASH_PART: [&str; 7] = [
    "9227a532f5e2cbe05efd6700890391f631fbd8bb4899bb9500ae095f0ff6397a",
    "3289202baf15527b3ce87b94ff76c010f337f45d50aaa289739951cd75e1179c",
    "1a3e70d65824af95300b9b8dce559ed56632088cc8a6afaecdbc67712f69c9d7",
    "332cc50183fece897636f40f3742e3255c7c39be117992ff6a074eb0fa20ea89",
    "53a2dc9a616482b90214bfd33d105685ee37f65da7aee173e9d79a77bb9a3f1a",
    "c37cfb7ff648f6fbbf42029b8809274ac14684057dad54f1be1feb43a648421e",
    "739ccf0c3babe5951d2378674dd4065f372e0b7d6c6f889ede2c921d2a8dc266",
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
