//! Red flashes on SDR video. The red share and the chromaticity come from
//! linear light, so they depend on the display a rule set assumes: ITU-R
//! BT.1702-3, WCAG 2.3.1 and the Trace Center 2024 proposal measure on a
//! BT.1886 display, whose black gives no light, and Ofcom and ISO 9241-391
//! with the curve of Ofcom's voltage table, whose black gives 0.07 cd/m2.

use seizurecheck_core::analysis::{Analysis, Analyzer, Bounds};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::FlashKind::Red;
use seizurecheck_core::rule_set::{ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::ColourEncoding;

use crate::support::{
    ALL_FAIL, ALL_PASS, BROADCAST, BroadcastVerdicts, Fail, Pass, Verdicts, Video, all_fail_for,
    interpretation_ids, toggling,
};

/// The rule sets that assume a BT.1886 display fail: ITU-R BT.1702-3, WCAG
/// 2.3.1 and the Trace Center 2024 proposal.
const ONLY_BT1886: Verdicts = [Fail, Pass, Fail, Pass, Fail];

/// Seven changes between two narrow-range 8-bit colours within a quarter of
/// a second, over the whole frame.
fn flashing(first: [u16; 3], other: [u16; 3]) -> Video {
    Video {
        colour_encoding: ColourEncoding::Bt709Video,
        background: first,
        ..Video::full_frame((25, 1), toggling(first, other, &[2, 3, 4, 5, 6, 7, 8], 40))
    }
}

/// Black is code value 16.
const VIDEO_BLACK: [u16; 3] = [16, 16, 16];

/// (16, 30, 30) is a dark cyan, below 1 cd/m2 on both displays.
const DARK_CYAN: [u16; 3] = [16, 30, 30];

#[test]
fn a_dark_red_is_a_saturated_red_on_a_bt1886_display_only() {
    // (25, 16, 16): on a BT.1886 display green and blue give no light, the
    // red share is 1, and the cyan is 0.3195 away. On Ofcom's table the
    // light of black leaves a red share of 0.7917.
    assert_eq!(flashing([25, 16, 16], DARK_CYAN).verdicts(), ONLY_BT1886);
}

#[test]
fn one_code_value_more_is_a_saturated_red_on_both_displays() {
    // (26, 16, 16) has a red share of 0.8142 on Ofcom's table, where the
    // cyan is 0.2100 away.
    let video = flashing([26, 16, 16], DARK_CYAN);
    assert_eq!(video.verdicts(), ALL_FAIL);
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
}

#[test]
fn video_black_is_black_on_a_bt1886_display_only() {
    // (26, 16, 16) against black. On a BT.1886 display black gives no light
    // and the change counts. On Ofcom's table black is a grey of 0.07 cd/m2,
    // 0.1543 from this red.
    let video = flashing([26, 16, 16], VIDEO_BLACK);
    assert_eq!(video.verdicts(), ONLY_BT1886);
    assert!(interpretation_ids(&video, &ITU_R_BT1702_3).contains(&"red-against-black-counts"));
    assert!(!interpretation_ids(&video, &OFCOM_ANNEX_1).contains(&"red-against-black-counts"));
}

#[test]
fn a_brighter_red_against_video_black_fails_under_every_rule_set() {
    // (40, 16, 16) is 0.2241 from the grey that black is on Ofcom's table.
    // Only the BT.1886 display needs the rule for black.
    let video = flashing([40, 16, 16], VIDEO_BLACK);
    assert_eq!(video.kinds(), all_fail_for(&[Red]));
    assert!(interpretation_ids(&video, &ITU_R_BT1702_3).contains(&"red-against-black-counts"));
    assert!(!interpretation_ids(&video, &ISO_9241_391).contains(&"red-against-black-counts"));
}

// The distance of 0.2. Rounded to 1/65,536, u' and v' put 0.2 between 171,798,691 and
// 171,798,692 square units. 171,798,688 is the largest square distance under it that two
// rounded points can have, because 689, 690 and 691 are no sum of two squares. On each display
// one pair below sits at 688 and one at 692. seizurecheck compares the exact fractions instead, and
// their distances, with and without the rounding of the lookup tables and the matrix, lie on the
// same side of 0.2 as the rounded ones. Every colour of the pairs is a saturated red, or a colour
// with a red share under 0.6, on both displays, and the two states differ by less than 14 cd/m2.

/// ITU-R BT.1702-3, WCAG 2.3.1 and the Trace Center 2024 proposal pass on a BT.1886 display, and
/// Ofcom and ISO 9241-391 fail on Ofcom's table.
const ONLY_OFCOMS_TABLE: Verdicts = [Pass, Fail, Pass, Fail, Pass];

#[test]
fn on_a_bt1886_display_the_nearest_distances_to_0_2_pass_and_fail() {
    // (231, 22, 20) and (166, 83, 144) are 0.1999984 apart, 171,798,688 square units after
    // rounding. On Ofcom's table they are 0.2045 apart.
    let under = flashing([231, 22, 20], [166, 83, 144]);
    assert_eq!(under.verdicts(), ONLY_OFCOMS_TABLE);
    // (94, 39, 35) and (56, 32, 57) are 0.2000014 apart, 171,798,692 square units. On Ofcom's
    // table they are 0.1674 apart.
    let over = flashing([94, 39, 35], [56, 32, 57]);
    assert_eq!(over.verdicts(), ONLY_BT1886);
    assert_eq!(
        over.kinds(),
        [vec![Red], vec![], vec![Red], vec![], vec![Red]]
    );
}

#[test]
fn on_ofcoms_table_the_nearest_distances_to_0_2_pass_and_fail() {
    // (221, 27, 27) and (231, 21, 200) are 0.1999938 apart, 171,798,688 square units. On a
    // BT.1886 display they are 0.1985 apart.
    assert_eq!(flashing([221, 27, 27], [231, 21, 200]).verdicts(), ALL_PASS);
    // (162, 33, 37) and (182, 44, 168) are 0.2000030 apart, 171,798,692 square units. On a
    // BT.1886 display they are 0.2090 apart.
    let over = flashing([162, 33, 37], [182, 44, 168]);
    assert_eq!(over.kinds(), all_fail_for(&[Red]));
}

#[test]
fn a_distance_just_over_0_2_fails_after_the_rounding() {
    // On a BT.1886 display (210, 25, 29) and (173, 105, 144) are 0.2000196 apart, 0.2000166
    // from the integer tristimulus values, and rounding u' and v' would make them 0.1999990
    // apart, 171,796,986 square units. On Ofcom's table they are 0.2034 apart.
    assert_eq!(
        flashing([210, 25, 29], [173, 105, 144]).verdicts(),
        ALL_FAIL
    );
    // On Ofcom's table (129, 16, 16) and (111, 63, 92) are 0.2000220 apart, 0.2000189 from the
    // integer tristimulus values, and rounding would make them 0.1999999, 171,798,548 square
    // units. On a BT.1886 display they are 0.1916 apart.
    assert_eq!(
        flashing([129, 16, 16], [111, 63, 92]).verdicts(),
        ONLY_OFCOMS_TABLE
    );
}

// 4:2:0 video. A chroma sample belongs to all four pixels of its two by two
// block, and luma is per pixel.

/// Neutral chroma.
const GREY_CHROMA: (u16, u16) = (128, 128);

/// With a luma of 60 this chroma gives R'G'B' (171, 32, 9): a red share of
/// 0.9957 on a BT.1886 display and of 0.9870 on Ofcom's table, 0.2546 and
/// 0.2468 from the grey of the same luma, and less than 15 cd/m2 above it.
/// With a luma of 180 it gives (255, 152, 129), a red share of 0.7022 and
/// 0.6644, about 1 cd/m2 from the grey of that luma.
const RED_CHROMA: (u16, u16) = (100, 200);

/// Four by four pixels of 8-bit BT.709 video in narrow range.
fn format_420() -> FrameFormat {
    FrameFormat {
        width: 4,
        height: 4,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
            matrix: Matrix::Bt709,
            range: Range::Narrow,
        },
        field_order: FieldOrder::Progressive,
    }
}

/// A frame with 4:2:0 chroma: `luma` per pixel, and `chroma` per two by two
/// block.
fn frame_420(luma: [u16; 16], chroma: [(u16, u16); 4], pts: i64) -> Frame {
    let pixels = Pixels::PlanarYCbCr {
        subsampling: ChromaSubsampling::Cs420,
        y: luma.to_vec(),
        cb: chroma.iter().map(|&(cb, _)| cb).collect(),
        cr: chroma.iter().map(|&(_, cr)| cr).collect(),
    };
    let timestamp = Timestamp {
        pts,
        time_base: TimeBase::new(1, 25).expect("a time base"),
    };
    Frame::new(format_420(), timestamp, pixels).expect("a valid frame")
}

/// Forty frames in which the chroma of the two upper blocks changes between
/// grey and red at each of the frames 2 to 8, seven times within a quarter
/// of a second. The luma never changes. The analysis is against the three
/// rule sets that measure the whole frame: on four by four pixels the
/// windows of the other two are one pixel.
fn upper_blocks_flashing_red(luma: [u16; 16]) -> Analysis {
    let mut analyzer =
        Analyzer::new(&BROADCAST, ViewingCondition::Default, format_420()).expect("SDR video");
    for pts in 0..40_i64 {
        let changes_so_far = pts.clamp(1, 8) - 1;
        let upper = if changes_so_far % 2 == 1 {
            RED_CHROMA
        } else {
            GREY_CHROMA
        };
        let frame = frame_420(luma, [upper, upper, GREY_CHROMA, GREY_CHROMA], pts);
        analyzer.push(&frame).expect("frames in order");
    }
    analyzer.finish().expect("forty frames")
}

fn verdicts_of(analysis: &Analysis) -> BroadcastVerdicts {
    core::array::from_fn(|rule_set| analysis.results[rule_set].verdict)
}

/// A luma of 60 everywhere but in the upper right block, whose four pixels
/// have a luma of 180: only the four pixels of the upper left block turn
/// into a saturated red.
const UPPER_LEFT_BLOCK_DARK: [u16; 16] = [
    60, 60, 180, 180, //
    60, 60, 180, 180, //
    60, 60, 60, 60, //
    60, 60, 60, 60,
];

#[test]
fn the_four_pixels_of_a_block_share_its_chroma_sample() {
    // Four of sixteen pixels are a quarter of the frame, which passes. They
    // are four because every pixel of the block takes the block's sample.
    let analysis = upper_blocks_flashing_red(UPPER_LEFT_BLOCK_DARK);
    assert_eq!(verdicts_of(&analysis), [Pass; 3]);
}

#[test]
fn a_fifth_pixel_with_a_luma_of_its_own_turns_red_and_fails() {
    // The pixel in the second row and the fourth column takes the chroma
    // sample of the upper right block, at its own column and row halved. With
    // a luma of 60 it is the fifth saturated red.
    let mut luma = UPPER_LEFT_BLOCK_DARK;
    luma[7] = 60;
    let analysis = upper_blocks_flashing_red(luma);
    assert_eq!(verdicts_of(&analysis), [Fail; 3]);
    for result in &analysis.results {
        let [failure] = result.failures[..] else {
            panic!("one failure expected, found {:?}", result.failures);
        };
        assert_eq!(failure.kind, Red);
        assert_eq!(failure.area_pixels, 5);
        assert_eq!(
            failure.bounds,
            Bounds {
                left: 0,
                top: 0,
                right: 4,
                bottom: 2,
            }
        );
    }
}

/// The two 10-bit video signals in issue 426 and a bright control.
fn faint_red_against(other: u16) -> Analysis {
    let format = FrameFormat {
        bit_depth: BitDepth::new(10).expect("10 bits"),
        width: 160,
        height: 96,
        ..format_420()
    };
    let mut analyzer = Analyzer::new(
        &seizurecheck_core::rule_set::RULE_SETS,
        ViewingCondition::Default,
        format,
    )
    .expect("SDR video");
    for pts in 0..50 {
        let (y, cb, cr) = if pts % 4 < 2 {
            (66, 511, 516)
        } else {
            (other, 512, 512)
        };
        let pixels = Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: vec![y; 160 * 96],
            cb: vec![cb; 160 * 96],
            cr: vec![cr; 160 * 96],
        };
        let timestamp = Timestamp {
            pts,
            time_base: TimeBase::new(1, 25).expect("25 frames per second"),
        };
        analyzer
            .push(&Frame::new(format, timestamp, pixels).expect("frame"))
            .expect("ordered");
    }
    analyzer.finish().expect("fifty frames")
}

#[test]
fn red_transition_luminances_use_the_actual_ten_bit_colours() {
    use seizurecheck_core::analysis::RedTransition;

    // BT.1886 gives red code 72 a light of 167 units, of which 21.26% gives
    // luminance. Neutral code 65 gives one unit, and code 940 gives 200 cd/m².
    for (code, other) in [(64, 0), (65, 1), (940, 200 * 65_536)] {
        let analysis = faint_red_against(code);
        for result in &analysis.results {
            let failure = result.failures.iter().find(|f| f.kind == Red);
            if [ISO_9241_391.id, OFCOM_ANNEX_1.id].contains(&result.rule_set.id) {
                assert!(failure.is_none());
                if code != 940 {
                    assert_eq!(result.verdict, Pass);
                }
            } else {
                assert_eq!(result.verdict, Fail);
                assert_eq!(
                    failure.expect("a red flash failure").red_transition,
                    Some(RedTransition::Measured { red: 36, other })
                );
            }
        }
    }
}
