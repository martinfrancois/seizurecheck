//! HDR content: PQ and HLG in BT.2020 primaries, narrow range, at 10 and 12
//! bit. No public HDR test media exist, so these tests are the evidence for
//! every HDR limit of the five rule sets.
//!
//! The rule sets differ only where the darker state is at 160 cd/m2 or
//! above, at a Michelson contrast of exactly 1/17. ITU-R BT.1702-3 needs
//! more than 1/17 (Guideline 1, ADR 0052), and so do Ofcom and ISO 9241-391,
//! whose texts have no rule for HDR content and take that one (ADR 0333).
//! WCAG 2.3.1 and the Trace Center 2024 proposal count 1/17 itself. Below
//! 160 cd/m2 every rule set needs 20 cd/m2 or more.
//!
//! Each video changes seven times within a quarter of a second between two
//! colours, over the whole frame, which fails every rule set when each change
//! is a transition. The luminances in the comments are those of the
//! analysis, from the PQ and HLG formulas of ITU-R BT.2100 evaluated outside
//! this code base with 60-digit decimal arithmetic.

use seizurecheck_core::analysis::Analysis;
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{ChromaSubsampling, Frame, FrameFormat, Pixels};
use seizurecheck_core::photometry::PhotometricModel;
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1, RULE_SETS, RuleSet,
};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{ColourEncoding, VideoDefinition};

use crate::nhk_jba::{Broken, Found, found};
use crate::support::{
    ALL_FAIL, ALL_PASS, Fail, Kinds, Pass, Verdicts, Video, WITHOUT_A_TIER, all_fail_for, analyse,
    analyse_as, analyse_frames, core_frame_as, grey, toggling,
};

/// A Michelson contrast of exactly 1/17 between bright states: WCAG 2.3.1
/// and the Trace Center 2024 proposal count 1/17 itself. ITU-R BT.1702-3
/// needs more, and Ofcom and ISO 9241-391 take its rule.
const EXACTLY_1_17: Verdicts = [Pass, Pass, Fail, Pass, Fail];

const PQ: ColourEncoding = ColourEncoding::Bt2100Pq;
const HLG: ColourEncoding = ColourEncoding::Bt2100Hlg;

/// Seven changes between `darker` and `brighter` within a quarter of a
/// second, over the whole frame, at 25 frames per second.
fn video(encoding: ColourEncoding, bit_depth: u8, darker: [u16; 3], brighter: [u16; 3]) -> Video {
    Video {
        width: 4,
        height: 4,
        bit_depth,
        colour_encoding: encoding,
        frame_rate: (25, 1),
        background: darker,
        area_pixels: 16,
        colours: toggling(darker, brighter, &[2, 3, 4, 5, 6, 7, 8], 40),
    }
}

/// The verdicts of the five rule sets on such a video between two greys at
/// 10 bit.
fn greys(encoding: ColourEncoding, darker: u16, brighter: u16) -> Verdicts {
    video(encoding, 10, grey(darker), grey(brighter)).verdicts()
}

/// The verdicts on such a video between two colours at 10 bit.
fn colours(encoding: ColourEncoding, darker: [u16; 3], brighter: [u16; 3]) -> Verdicts {
    video(encoding, 10, darker, brighter).verdicts()
}

// PQ, 10 bit: black is code value 64 and the peak of 10,000 cd/m2 is 940.

#[test]
fn pq_20_cd_m2_above_black() {
    // Code 376 is 19.80 cd/m2 and code 377 is 20.07.
    assert_eq!(greys(PQ, 64, 376), ALL_PASS);
    assert_eq!(greys(PQ, 64, 377), ALL_FAIL);
}

#[test]
fn pq_20_cd_m2_above_a_darker_state_below_160_cd_m2() {
    // Code 509 is 99.91 cd/m2, code 525 is 119.73 and code 526 is 121.08.
    assert_eq!(greys(PQ, 509, 525), ALL_PASS);
    assert_eq!(greys(PQ, 509, 526), ALL_FAIL);
}

#[test]
fn pq_darker_state_on_both_sides_of_160_cd_m2() {
    // Code 551 is 159.97 cd/m2, code 552 is 161.75 and code 563 is 182.58.
    // Below 160 cd/m2 the change of 22.61 cd/m2 is a transition under every
    // rule set. Above it the Michelson contrast of 0.0605 is more than 1/17,
    // which every rule set counts on HDR content.
    assert_eq!(greys(PQ, 551, 563), ALL_FAIL);
    assert_eq!(greys(PQ, 552, 563), ALL_FAIL);
}

#[test]
fn pq_20_cd_m2_between_bright_states_is_no_transition() {
    // Code 633 is 388.83 cd/m2 and code 643 is 432.47: 43.64 cd/m2 apart, a
    // Michelson contrast of 0.0531, below 1/17.
    assert_eq!(greys(PQ, 633, 643), ALL_PASS);
}

#[test]
fn pq_michelson_contrast_on_both_sides_of_1_17_at_1_000_cd_m2() {
    // Code 723 is 1,004.19 cd/m2. Code 734, 1,126.75 cd/m2, is a contrast
    // of 0.0575 above it, and code 735, 1,138.60 cd/m2, one of 0.0627.
    assert_eq!(greys(PQ, 723, 734), ALL_PASS);
    assert_eq!(greys(PQ, 723, 735), ALL_FAIL);
}

/// A flash between two bright states, six and a quarter times a second for
/// two seconds over the whole frame: two frames of each grey in turn at 25
/// frames per second. The darker state is above 160 cd/m2, where the texts
/// of Ofcom and ISO 9241-391 name no flash because they end at a screen of
/// 200 cd/m2. Both take the rule ITU-R BT.1702-3 gives HDR programmes
/// (ADR 0333), so the flash fails under every rule set.
fn bright_flash(encoding: ColourEncoding, darker: u16, brighter: u16) -> Video {
    let frames = 50;
    let changes: Vec<usize> = (2..frames).step_by(2).collect();
    Video {
        colours: toggling(grey(darker), grey(brighter), &changes, frames),
        ..video(encoding, 10, grey(darker), grey(brighter))
    }
}

/// The NHK/JBA guideline is the sixth rule set. Of its limits the flash
/// breaks three: 6.25 flashes a second are more than the 5 of the relaxed
/// tier, the change is above its 40 cd/m2 and above a quarter of the darker
/// state, and 12.5 changes of the whole frame a second are more than 3
/// scene changes. Two seconds are no longer than the tier allows.
fn assert_breaks_three_limits_of_nhk_jba(flash: &Video) {
    let Found::Broke(limits) = found(&flash.definition()) else {
        panic!("the NHK/JBA guideline passes the flash");
    };
    for limit in [
        Broken::RelaxedFlashes,
        Broken::RelaxedStrength,
        Broken::SceneChanges,
    ] {
        assert!(limits.contains(&limit), "{limit:?} is not in {limits:?}");
    }
    assert_eq!(limits.len(), 3, "{limits:?}");
}

#[test]
fn a_pq_flash_between_200_and_1_000_cd_m2_fails_every_rule_set() {
    // Code 571 is 199.30 cd/m2 and code 723 is 1,004.19: 804.89 cd/m2
    // apart, a Michelson contrast of 0.669.
    let flash = bright_flash(PQ, 571, 723);
    assert_eq!(flash.verdicts(), ALL_FAIL);
    assert_eq!(flash.kinds(), all_fail_for(&[FlashKind::Luminance]));
    assert_breaks_three_limits_of_nhk_jba(&flash);
}

#[test]
fn an_hlg_flash_between_200_and_1_000_cd_m2_fails_every_rule_set() {
    // Code 720 is 201.74 cd/m2 and code 940 is the peak of 1,000: 798.26
    // cd/m2 apart, a Michelson contrast of 0.664.
    let flash = bright_flash(HLG, 720, 940);
    assert_eq!(flash.verdicts(), ALL_FAIL);
    assert_eq!(flash.kinds(), all_fail_for(&[FlashKind::Luminance]));
    assert_breaks_three_limits_of_nhk_jba(&flash);
}

/// The one point where ITU-R and WCAG differ (ADR 0052): a darker state of
/// exactly 160 cd/m2 and a brighter one of exactly 180, a Michelson contrast
/// of exactly 1/17. One unit of 1/65,536 cd/m2 below, the same change of
/// exactly 20 cd/m2 falls under the rule of 20 cd/m2 or more.
#[test]
fn pq_exactly_1_17_at_exactly_160_cd_m2() {
    // (624, 505, 435) is exactly 10,485,760 units and (516, 576, 545)
    // exactly 11,796,480.
    assert_eq!(colours(PQ, [624, 505, 435], [516, 576, 545]), EXACTLY_1_17);
    // (451, 578, 348) is 10,485,759 units and (570, 550, 624) 11,796,479.
    assert_eq!(colours(PQ, [451, 578, 348], [570, 550, 624]), ALL_FAIL);
}

#[test]
fn pq_12_bit_20_cd_m2_above_black() {
    // At 12 bit black is code value 256. Code 1506 is 19.94 cd/m2 and code
    // 1507 is 20.0019.
    assert_eq!(video(PQ, 12, grey(256), grey(1506)).verdicts(), ALL_PASS);
    assert_eq!(video(PQ, 12, grey(256), grey(1507)).verdicts(), ALL_FAIL);
}

/// The interpretations whose lenient reading is not evaluated that the one
/// failure of each result of `rule_sets` on `video` names, by id.
fn not_evaluated(video: &Video, rule_sets: &[RuleSet], kind: FlashKind) -> Vec<Vec<&'static str>> {
    analyse(&video.definition(), rule_sets)
        .results
        .iter()
        .map(|result| {
            let [failure] = &result.failures[..] else {
                panic!("one failure, not {:?}", result.failures);
            };
            assert_eq!(failure.kind, kind);
            result
                .not_evaluated_for_flash(failure)
                .map(|reading| reading.id)
                .collect()
        })
        .collect()
}

/// A luminance flash failure of Ofcom or ISO 9241-391 on HDR content says
/// that the limit for bright states comes from ITU-R BT.1702-3 and that the
/// lenient reading, the texts' own limits alone, is not evaluated. ITU-R
/// states the limit itself and names no such reading.
#[test]
fn a_bright_hdr_flash_failure_under_ofcom_and_iso_names_the_limit_taken_from_itu_r() {
    for (flash, display) in [
        (bright_flash(PQ, 571, 723), "pq-at-its-absolute-luminance"),
        (bright_flash(HLG, 720, 940), "hlg-on-a-1000-cd-m2-display"),
    ] {
        let named = not_evaluated(
            &flash,
            &[OFCOM_ANNEX_1, ISO_9241_391, ITU_R_BT1702_3],
            FlashKind::Luminance,
        );
        let taken = vec![
            display,
            "hdr-limits-from-itu-r",
            "transitions-within-66-ms-or-between-turning-points",
            "flash-area-is-counted-per-pixel",
        ];
        let stated = vec![
            display,
            "transitions-within-66-ms-or-between-turning-points",
            "flash-area-is-counted-per-pixel",
        ];
        assert_eq!(named, [taken.clone(), taken, stated]);
    }
}

/// A red flash does not use the critical difference, so its failure does not
/// name the limit: (800, 400, 400) is a saturated red of 100.44 cd/m2 and
/// grey 616 is 100.29 cd/m2, 0.23 away on the u'v' diagram.
#[test]
fn a_red_flash_failure_on_hdr_content_does_not_name_the_luminance_limit() {
    let red = video(HLG, 10, [800, 400, 400], grey(616));
    let named = not_evaluated(&red, &[OFCOM_ANNEX_1, ISO_9241_391], FlashKind::Red);
    assert_eq!(named.len(), 2);
    for readings in named {
        assert!(!readings.contains(&"hdr-limits-from-itu-r"), "{readings:?}");
        assert!(
            readings.contains(&"hlg-on-a-1000-cd-m2-display"),
            "{readings:?}"
        );
    }
}

// HLG, 10 bit, on a display with peak 1,000 cd/m2 at code value 940.

#[test]
fn hlg_20_cd_m2_above_black() {
    // Code 361 is 19.96 cd/m2 and code 362 is 20.12.
    assert_eq!(greys(HLG, 64, 361), ALL_PASS);
    assert_eq!(greys(HLG, 64, 362), ALL_FAIL);
}

#[test]
fn hlg_20_cd_m2_above_a_darker_state_below_160_cd_m2() {
    // Code 616 is 100.29 cd/m2, code 643 is 119.57 and code 644 is 120.36.
    assert_eq!(greys(HLG, 616, 643), ALL_PASS);
    assert_eq!(greys(HLG, 616, 644), ALL_FAIL);
}

#[test]
fn hlg_darker_state_on_both_sides_of_160_cd_m2() {
    // Code 686 is 159.57 cd/m2, code 687 is 160.66 and code 706 is 183.06:
    // a Michelson contrast of 0.0652 above 160.66.
    assert_eq!(greys(HLG, 686, 706), ALL_FAIL);
    assert_eq!(greys(HLG, 687, 706), ALL_FAIL);
}

#[test]
fn hlg_michelson_contrast_on_both_sides_of_1_17_near_the_peak() {
    // Code 920 is 861.28 cd/m2. Code 935, 963.31 cd/m2, is a contrast of
    // 0.0559 above it, and code 936, 970.54 cd/m2, one of 0.0596.
    assert_eq!(greys(HLG, 920, 935), ALL_PASS);
    assert_eq!(greys(HLG, 920, 936), ALL_FAIL);
}

#[test]
fn hlg_exactly_1_17_just_above_160_cd_m2() {
    // (648, 697, 710) is 10,485,824 units, 160.001 cd/m2, and
    // (712, 706, 617) is 11,796,552 units, exactly 9/8 of it.
    assert_eq!(colours(HLG, [648, 697, 710], [712, 706, 617]), EXACTLY_1_17);
}

#[test]
fn hlg_12_bit_20_cd_m2_above_black() {
    // Code 1445 is 19.9957 cd/m2 and code 1446 is 20.04.
    assert_eq!(video(HLG, 12, grey(256), grey(1445)).verdicts(), ALL_PASS);
    assert_eq!(video(HLG, 12, grey(256), grey(1446)).verdicts(), ALL_FAIL);
}

// Red flashes on wide-gamut content.

/// A saturated red of PQ content in BT.2020 primaries, 76.69 cd/m2.
const PQ_RED: [u16; 3] = [600, 300, 300];

/// The red share and the chromaticity come from the content's own
/// primaries (ADR 0048). Against `PQ_RED`, (544, 457, 311) is 0.20000012
/// away on the u'v' diagram and (552, 466, 211) 0.19999989. Both are within
/// 8 cd/m2 of the red, so no luminance transition happens.
#[test]
fn pq_red_flash_on_both_sides_of_a_distance_of_0_2_in_bt2020_primaries() {
    let far = video(PQ, 10, PQ_RED, [544, 457, 311]);
    assert_eq!(far.verdicts(), ALL_FAIL);
    assert_eq!(far.kinds(), all_fail_for(&[FlashKind::Red]));
    assert_eq!(colours(PQ, PQ_RED, [552, 466, 211]), ALL_PASS);
}

/// (554, 460, 408) is 0.2000082 from `PQ_RED`. Rounded to 1/65,536, u' and
/// v' put it 0.1999995 away, under the limit, see
/// `docs/adr/0210-red-distances-are-compared-on-the-exact-fractions.md`.
#[test]
fn a_pq_red_flash_just_over_0_2_fails_where_rounding_would_pass_it() {
    assert_eq!(colours(PQ, PQ_RED, [554, 460, 408]), ALL_FAIL);
}

/// The same code values in BT.709 primaries are 0.149 apart, too close for a
/// red flash, and 16.33 cd/m2 apart in luminance.
#[test]
fn the_same_code_values_in_bt709_primaries_make_no_red_flash() {
    let definition = video(PQ, 10, PQ_RED, [554, 468, 184]).definition();
    let bt709 = ColourDescription {
        primaries: Primaries::Bt709,
        transfer: Transfer::Pq,
        matrix: Matrix::Identity,
        range: Range::Narrow,
    };
    let analysis = analyse_as(ViewingCondition::Default, &definition, bt709, &RULE_SETS);
    assert!(
        analysis
            .results
            .iter()
            .all(|result| result.failures.is_empty())
    );
}

#[test]
fn hlg_red_flash_against_a_grey_of_the_same_luminance() {
    // (800, 400, 400) is a saturated red of 100.44 cd/m2, and grey 616 is
    // 100.29 cd/m2, 0.23 away on the u'v' diagram.
    let red = video(HLG, 10, [800, 400, 400], grey(616));
    assert_eq!(red.verdicts(), ALL_FAIL);
    assert_eq!(red.kinds(), all_fail_for(&[FlashKind::Red]));
}

/// What the five rule sets and the NHK/JBA guideline find on a video of
/// `encoding` that changes seven times within a quarter of a second
/// between `first` and `other`: the five verdicts, the kinds of flash they
/// fail for, and the finding of NHK/JBA.
fn red_flashing(
    encoding: ColourEncoding,
    first: [u16; 3],
    other: [u16; 3],
) -> (Verdicts, Kinds, Found) {
    let video = video(encoding, 10, first, other);
    (video.verdicts(), video.kinds(), found(&video.definition()))
}

/// A red transition and no luminance transition under all six rule sets.
fn red_alone() -> (Verdicts, Kinds, Found) {
    (
        ALL_FAIL,
        all_fail_for(&[FlashKind::Red]),
        Found::Broke(vec![Broken::RedFlashes]),
    )
}

/// No transition under any rule set.
fn nothing() -> (Verdicts, Kinds, Found) {
    (ALL_PASS, Kinds::default(), Found::Nothing)
}

// The red share and the chromaticity distance compare one pair of states,
// so the frame rate can't move them. These tests run at 25 frames per
// second, the tests of 8-bit sRGB in `red.rs` at 30.

#[test]
fn pq_red_share_on_both_sides_of_0_8_against_black() {
    // With green and blue at code 250, 2.954 cd/m2 each, red code 389 is
    // 23.48 cd/m2 of light, a red share of 0.79897, and code 390 23.79, a
    // share of 0.80105. Their luminances are 8.35 and 8.43 cd/m2, so black
    // is no luminance transition away, and black has no place on the u'v'
    // diagram.
    let black = grey(64);
    assert_eq!(red_flashing(PQ, [390, 250, 250], black), red_alone());
    assert_eq!(red_flashing(PQ, [389, 250, 250], black), nothing());
}

#[test]
fn hlg_red_share_on_both_sides_of_0_8_against_black() {
    // HLG measures the red share in scene light (ADR 0090). With green and
    // blue at code 200, red code 448 is a share of 0.79944 and code 449 one
    // of 0.80028. Their luminances are 10.68 and 10.72 cd/m2.
    let black = grey(64);
    assert_eq!(red_flashing(HLG, [449, 200, 200], black), red_alone());
    assert_eq!(red_flashing(HLG, [448, 200, 200], black), nothing());
}

#[test]
fn hlg_red_flash_on_both_sides_of_a_distance_of_0_2() {
    // (800, 400, 400) is a saturated red of 100.44 cd/m2. In scene light
    // and BT.2020 primaries (663, 598, 598) is 0.20036 from it on the u'v'
    // diagram and (664, 598, 598) 0.19980, at 101.49 and 101.72 cd/m2.
    let red = [800, 400, 400];
    assert_eq!(red_flashing(HLG, red, [663, 598, 598]), red_alone());
    assert_eq!(red_flashing(HLG, red, [664, 598, 598]), nothing());
}

// What the result says about the content.

fn models(analysis: &Analysis) -> Vec<PhotometricModel> {
    analysis
        .results
        .iter()
        .map(|result| result.photometric_model)
        .collect()
}

#[test]
fn a_result_names_the_photometric_model_of_its_verdict() {
    let pq = analyse(
        &video(PQ, 10, grey(64), grey(377)).definition(),
        &WITHOUT_A_TIER,
    );
    assert_eq!(models(&pq), [PhotometricModel::Pq; 5]);
    let hlg = analyse(
        &video(HLG, 10, grey(64), grey(362)).definition(),
        &WITHOUT_A_TIER,
    );
    assert_eq!(models(&hlg), [PhotometricModel::Hlg; 5]);
    let mut sdr = video(PQ, 10, grey(64), grey(377));
    sdr.colour_encoding = ColourEncoding::Bt709Video;
    assert_eq!(
        models(&analyse(&sdr.definition(), &WITHOUT_A_TIER)),
        [
            PhotometricModel::Bt1886,
            PhotometricModel::OfcomTable,
            PhotometricModel::Bt1886,
            PhotometricModel::OfcomTable,
            PhotometricModel::Bt1886,
        ]
    );
}

/// The grey R'G'B' frames of `definition` as 4:4:4 Y'CbCr with neutral
/// chroma, tagged with `colour`, analysed against the five rule sets.
fn analyse_greys_as_ycbcr(definition: &VideoDefinition, colour: ColourDescription) -> Analysis {
    let frames = definition
        .frames()
        .expect("a definition that renders")
        .map(|frame| ycbcr_of_greys(frame, colour));
    analyse_frames(ViewingCondition::Default, frames, &WITHOUT_A_TIER)
}

/// A frame of greys as Y'CbCr. In narrow range a grey's Y' is its R', and
/// with neutral chroma every matrix gives that grey back.
fn ycbcr_of_greys(frame: seizurecheck_testgen::Frame, colour: ColourDescription) -> Frame {
    let rgb = core_frame_as(
        frame,
        ColourDescription {
            matrix: Matrix::Identity,
            ..colour
        },
    );
    let Pixels::PackedRgb(samples) = rgb.pixels() else {
        unreachable!("the generator renders R'G'B'")
    };
    let y: Vec<u16> = samples
        .as_chunks::<3>()
        .0
        .iter()
        .map(|[red, _, _]| *red)
        .collect();
    let neutral = vec![1 << (rgb.format().bit_depth.bits() - 1); y.len()];
    let pixels = Pixels::PlanarYCbCr {
        subsampling: ChromaSubsampling::Cs444,
        y,
        cb: neutral.clone(),
        cr: neutral,
    };
    let format = FrameFormat {
        colour,
        ..*rgb.format()
    };
    Frame::new(format, rgb.timestamp(), pixels).expect("a valid Y'CbCr frame")
}

/// PQ content without colour tags reaches the analysis as SDR video, because
/// a decoder reads Y'CbCr without tags as BT.601 video at 576 lines or fewer,
/// as this video has, and BT.709 video above, narrow range (ADR 0042). Grey
/// 572 is 201.49 cd/m2 and grey 590 245.06 cd/m2 under PQ, a Michelson
/// contrast of 0.0976 that every rule set counts. Read as SDR video on a BT.1886 display they
/// are 54.09 and 58.80 cd/m2, no transition. The result says which colour
/// description and which photometric model the verdicts rest on, so a report
/// can name them.
#[test]
fn pq_content_read_as_sdr_video_is_measured_as_sdr_video_and_says_so() {
    let definition = video(PQ, 10, grey(572), grey(590)).definition();
    let tagged = ColourDescription {
        primaries: Primaries::Bt2020,
        transfer: Transfer::Pq,
        matrix: Matrix::Bt2020NonConstant,
        range: Range::Narrow,
    };
    let as_pq = analyse_greys_as_ycbcr(&definition, tagged);
    let verdicts: Vec<_> = as_pq.results.iter().map(|result| result.verdict).collect();
    assert_eq!(verdicts, ALL_FAIL);
    assert_eq!(models(&as_pq), [PhotometricModel::Pq; 5]);

    let untagged = ColourDescription {
        primaries: Primaries::Bt601Line525,
        transfer: Transfer::SdrVideo,
        matrix: Matrix::Bt601,
        range: Range::Narrow,
    };
    let as_sdr = analyse_greys_as_ycbcr(&definition, untagged);
    let verdicts: Vec<_> = as_sdr.results.iter().map(|result| result.verdict).collect();
    assert_eq!(verdicts, ALL_PASS);
    assert_eq!(as_sdr.format.colour, untagged);
    assert_eq!(
        models(&as_sdr),
        [
            PhotometricModel::Bt1886,
            PhotometricModel::OfcomTable,
            PhotometricModel::Bt1886,
            PhotometricModel::OfcomTable,
            PhotometricModel::Bt1886,
        ]
    );
    assert_eq!(
        as_sdr.results[0].interpretations[0].id,
        "sdr-video-on-a-bt1886-display"
    );
}
