//! Stripes in SDR video, PQ and HLG: a pair of stripes counts when the two differ by the rule
//! set's flash critical difference, so the same code values can be a pattern under one rule set
//! and not under another.
//!
//! ITU-R BT.1702-3 and the NHK/JBA guideline read SDR video on a BT.1886 display, Ofcom and
//! ISO 9241-391 with the curve of Ofcom's voltage table. Where the darker stripe is at 160 cd/m2
//! or above, ITU-R counts a Michelson contrast of more than 1/17 on HDR content, Ofcom and ISO
//! take that rule (ADR 0333), and NHK/JBA counts a difference of more than 1/8 of the darker
//! stripe, which is the same limit. On SDR content NHK/JBA counts 20 cd/m2 at any level, and
//! ITU-R, Ofcom and ISO count nothing at that level. The
//! luminances in the comments are those of the flash tests of the same code values in
//! `tests/flash/sdr_video.rs` and `tests/flash/hdr.rs`.

use seizurecheck_core::analysis::Verdict::{Fail, Pass};
use seizurecheck_testgen::ColourEncoding;

use seizurecheck_core::rule_set::Findings;
use seizurecheck_core::viewing_condition::ViewingCondition;

use crate::support::{
    ALL_FAIL, ALL_PASS, Layered, Verdicts, WITH_A_PATTERN_RULE, found, layer, upright_stripes,
};
use seizurecheck_testgen::pattern::Shape;

/// The pattern verdicts of ITU-R, Ofcom, ISO and NHK/JBA on upright stripes with a period of 20
/// pixels over the whole 1920 x 1080 frame, still for 16 frames at 30 frames per second, between
/// the code values `dark` and `light` of `encoding` at `bit_depth`.
pub fn stripes(encoding: ColourEncoding, bit_depth: u8, dark: u16, light: u16) -> Verdicts {
    Layered {
        encoding,
        bit_depth,
        ..Layered::hd(
            16,
            vec![layer(upright_stripes(20, light, dark), Shape::Full, None)],
        )
    }
    .found()
    .verdicts
}

/// Stripes on Ofcom's table and none on a BT.1886 display.
const ONLY_OFCOMS_TABLE: Verdicts = [Pass, Fail, Fail, Pass];
/// Stripes only for ITU-R and NHK/JBA: SDR video stripes that count on a BT.1886 display and
/// not on Ofcom's table.
const ITU_R_AND_NHK_JBA: Verdicts = [Fail, Pass, Pass, Fail];
/// Stripes only for NHK/JBA, whose SDR limit of 20 cd/m2 holds at any level.
const ONLY_NHK_JBA: Verdicts = [Pass, Pass, Pass, Fail];

const SDR: ColourEncoding = ColourEncoding::Bt709Video;
pub const PQ: ColourEncoding = ColourEncoding::Bt2100Pq;
pub const HLG: ColourEncoding = ColourEncoding::Bt2100Hlg;

#[test]
fn pq_stripes_up_to_200_cd_m2_count_20_cd_m2_above_a_darker_stripe_of_160_cd_m2_or_more() {
    // Code 561 is 178.61 cd/m2 and code 571 199.30: 20.69 cd/m2 apart, less than the eighth of
    // 22.33 that the reading for HDR content needs. No pixel goes above 200 cd/m2, so NHK/JBA
    // counts the pair with its numbers for SDR content.
    assert_eq!(stripes(PQ, 10, 561, 571), ONLY_NHK_JBA);
}

#[test]
fn sdr_video_stripes_on_both_sides_of_20_cd_m2() {
    // Black is code value 16. Code 89 is 19.91 cd/m2 above it on Ofcom's table and 14.32 cd/m2
    // on a BT.1886 display. Code 90 is 20.47 cd/m2 above black on the table, and code 99 is
    // 19.49 cd/m2 on a BT.1886 display, code 100 20.06.
    assert_eq!(stripes(SDR, 8, 16, 89), ALL_PASS);
    assert_eq!(stripes(SDR, 8, 16, 90), ONLY_OFCOMS_TABLE);
    assert_eq!(stripes(SDR, 8, 16, 99), ONLY_OFCOMS_TABLE);
    assert_eq!(stripes(SDR, 8, 16, 100), ALL_FAIL);
}

#[test]
fn sdr_video_stripes_with_the_darker_on_both_sides_of_160_cd_m2() {
    // Code 213 is 159.48 cd/m2 on Ofcom's table and code 214 161.21. On a BT.1886 display code
    // 215 is 158.93 cd/m2 and code 216 160.86, and white, code 235, is a Michelson contrast of
    // 0.108 above it: no difference counts at that level under the SDR limits of ITU-R, Ofcom
    // and ISO. White is more than 20 cd/m2 above code 216, so NHK/JBA counts the pair.
    assert_eq!(stripes(SDR, 8, 213, 235), ALL_FAIL);
    assert_eq!(stripes(SDR, 8, 214, 235), ITU_R_AND_NHK_JBA);
    assert_eq!(stripes(SDR, 8, 215, 235), ITU_R_AND_NHK_JBA);
    assert_eq!(stripes(SDR, 8, 216, 235), ONLY_NHK_JBA);
}

#[test]
fn pq_stripes_with_the_darker_on_both_sides_of_160_cd_m2() {
    // Code 551 is 159.97 cd/m2, code 552 161.75 and code 563 182.58: 22.61 cd/m2 above the
    // darker stripe below 160 cd/m2, and a Michelson contrast of 0.0605 above it at 161.75,
    // more than the 1/17 every rule set needs there on HDR content.
    assert_eq!(stripes(PQ, 10, 551, 563), ALL_FAIL);
    assert_eq!(stripes(PQ, 10, 552, 563), ALL_FAIL);
}

#[test]
fn pq_stripes_on_both_sides_of_a_michelson_contrast_of_1_17() {
    // Code 723 is 1,004.19 cd/m2. Code 734, 1,126.75 cd/m2, is a contrast of 0.0575 above it,
    // and code 735, 1,138.60 cd/m2, one of 0.0627.
    assert_eq!(stripes(PQ, 10, 723, 734), ALL_PASS);
    assert_eq!(stripes(PQ, 10, 723, 735), ALL_FAIL);
}

#[test]
fn hlg_stripes_with_the_darker_on_both_sides_of_160_cd_m2() {
    // Code 686 is 159.57 cd/m2, code 687 160.66 and code 706 183.06: a Michelson contrast of
    // 0.0652 above 160.66.
    assert_eq!(stripes(HLG, 10, 686, 706), ALL_FAIL);
    assert_eq!(stripes(HLG, 10, 687, 706), ALL_FAIL);
}

#[test]
fn hlg_stripes_on_both_sides_of_a_michelson_contrast_of_1_17() {
    // Code 920 is 861.28 cd/m2. Code 935, 963.31 cd/m2, is a contrast of 0.0559 above it, and
    // code 936, 970.54 cd/m2, one of 0.0596.
    assert_eq!(stripes(HLG, 10, 920, 935), ALL_PASS);
    assert_eq!(stripes(HLG, 10, 920, 936), ALL_FAIL);
}

/// A pattern failure of Ofcom or ISO 9241-391 on bright HDR stripes rests on the limit the two
/// take from ITU-R BT.1702-3 (ADR 0333), and names it among the readings whose lenient side is
/// not evaluated. ITU-R states the limit for bright states itself, and NHK/JBA has a reading of
/// its own for HDR content, so neither names it.
#[test]
fn a_pattern_failure_on_bright_hdr_stripes_names_the_limit_ofcom_and_iso_take_from_itu_r() {
    // Codes 723 and 735 are 1,004.19 and 1,138.60 cd/m2 under PQ, a Michelson contrast of
    // 0.0627.
    let analysis = Layered {
        encoding: PQ,
        bit_depth: 10,
        ..Layered::hd(
            16,
            vec![layer(upright_stripes(20, 735, 723), Shape::Full, None)],
        )
    }
    .analysis_under(ViewingCondition::Default, &WITH_A_PATTERN_RULE);
    assert_eq!(found(&analysis).verdicts, ALL_FAIL);
    let named: Vec<bool> = analysis
        .results
        .iter()
        .map(|result| {
            result
                .not_evaluated_for(Findings::PATTERNS)
                .any(|reading| reading.id == "hdr-limits-from-itu-r")
        })
        .collect();
    assert_eq!(named, [false, true, true, false]);
}
