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
//! Each video of `video` changes seven times within a quarter of a second
//! between two colours, over the whole frame. Seven red transitions fail
//! every rule set, and seven luminance transitions the five rule sets
//! without a relaxed tier. The longer sequences further down state their own
//! timing. The luminances in the comments are those of the
//! analysis, from the PQ and HLG formulas of ITU-R BT.2100 evaluated outside
//! this code base with 60-digit decimal arithmetic.

use seizurecheck_core::analysis::{Analysis, CountKind, Verdict};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{BitDepth, ChromaSubsampling, Frame, FrameFormat, Pixels};
use seizurecheck_core::photometry::{Photometer, PhotometricModel};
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
    // (398, 495, 768) is exactly 10,485,760 units and (516, 576, 545)
    // exactly 11,796,480. Neither is a saturated red.
    assert_eq!(colours(PQ, [398, 495, 768], [516, 576, 545]), EXACTLY_1_17);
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

/// The chromaticity comes from the content's own primaries (ADR 0048).
/// Against `PQ_RED`, (544, 457, 311) is 0.20000012 away on the u'v' diagram
/// and (552, 466, 211) 0.19999989. Both are within 8 cd/m2 of the red, so no
/// luminance transition happens.
///
/// The red rule is read under each red test apart (ADR 0334). `PQ_RED` is a
/// saturated red in its own primaries. The other two are saturated reds in
/// BT.709 primaries only, with own shares of 0.7030 and 0.7225 and shares of
/// 0.8288 and 0.8498 there, so the pair counts under the own test alone.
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

/// The verdicts of all rule sets on `video`, read as narrow-range PQ of BT.709 primaries.
fn verdicts_in_bt709_primaries(video: &Video) -> Vec<Verdict> {
    let bt709 = ColourDescription {
        primaries: Primaries::Bt709,
        transfer: Transfer::Pq,
        matrix: Matrix::Identity,
        range: Range::Narrow,
    };
    let analysis = analyse_as(
        ViewingCondition::Default,
        &video.definition(),
        bt709,
        &RULE_SETS,
    );
    analysis
        .results
        .iter()
        .map(|result| result.verdict)
        .collect()
}

/// A saturated red and the same red with more blue, at 8 bit, are 0.116 apart in BT.709 primaries,
/// too close for a red flash. Their luminances are 354.5 and 396.1 cd/m2, a Michelson contrast of
/// 0.0555, below 1/17.
#[test]
fn a_change_of_blue_alone_in_a_bright_pq_red_of_bt709_primaries_makes_no_red_flash() {
    let video = video(PQ, 8, [181, 142, 83], [181, 142, 168]);
    assert_eq!(verdicts_in_bt709_primaries(&video), [Pass; 6]);
}

/// At 8 bit in narrow range every code from 235 up gives the light of nominal peak, so a white with
/// a red code above the others looks like grey 245. After 1.6 seconds of it, the first of seven red
/// transitions leaves it by way of a colour that is no saturated red and less than 0.2 from both.
/// The red has 478.2 cd/m2 and grey 163 has 475.8 cd/m2, no luminance transition.
#[test]
fn a_red_flash_after_a_white_above_nominal_fails_whatever_its_codes() {
    const RED: [u16; 3] = [200, 16, 16];
    let after = |white: [u16; 3]| {
        let mut colours = vec![grey(190); 2];
        colours.extend([RED; 3]);
        colours.extend([grey(190); 3]);
        colours.extend([grey(200); 3]);
        colours.extend([white; 40]);
        colours.extend([[200, 163, 163]; 7]);
        colours.extend([RED, grey(163), RED, grey(163), RED, grey(163)]);
        colours.extend([RED; 30]);
        Video {
            colours,
            ..video(PQ, 8, grey(190), RED)
        }
    };
    for white in [grey(245), [255, 242, 241], [255, 254, 254], [255, 235, 235]] {
        let failing: Vec<bool> = verdicts_in_bt709_primaries(&after(white))
            .iter()
            .map(|verdict| *verdict == Fail)
            .collect();
        // The Trace Center proposal alone compares sampled frames only, and passes.
        let expected: Vec<bool> = RULE_SETS
            .iter()
            .map(|rule_set| rule_set.red_flash.red_share_extrema)
            .collect();
        assert_eq!(failing, expected, "{white:?}");
    }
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

/// A failure for red flashes and none for luminance flashes under all six
/// rule sets.
fn red_alone() -> (Verdicts, Kinds, Found) {
    (
        ALL_FAIL,
        all_fail_for(&[FlashKind::Red]),
        Found::Broke(vec![Broken::RedFlashes]),
    )
}

/// No failure under any rule set.
fn nothing() -> (Verdicts, Kinds, Found) {
    (ALL_PASS, Kinds::default(), Found::Nothing)
}

// The red share and the chromaticity distance compare one pair of states,
// so the frame rate can't move them. The tests on `video` run at 25 frames
// per second, the tests of 8-bit sRGB in `red.rs` at 30.

// Content in BT.2020 primaries has two red tests: the red share in its own
// primaries, and the share of the same light in BT.709 primaries, where
// every red with an own share of 0.8 has one too (ADR 0334). The red rule
// is read under each test apart, and the flag of a pixel that
// `Photometer::measure` gives is set when either share is 0.8 or more. The
// BT.709 shares in the comments were computed outside this code base with
// the matrix in units of 1/65,536 that the analysis uses, each entry
// rounded from exact fractions of the chromaticities.

/// The verdicts of all six rule sets on `video`, the NHK/JBA guideline last.
fn six_verdicts(video: &Video) -> [Verdict; 6] {
    let analysis = analyse(&video.definition(), &RULE_SETS);
    core::array::from_fn(|index| analysis.results[index].verdict)
}

#[test]
fn pq_red_share_on_both_sides_of_0_8_in_bt709_primaries_against_black() {
    // With green and blue at code 250, 2.954 cd/m2 each, red code 340 is
    // 12.12 cd/m2 of light, a share of 0.79803 in BT.709 primaries and of
    // 0.67230 in the content's own, and code 341 12.29, shares of 0.80139
    // and 0.67539. Their luminances are 5.36 and 5.41 cd/m2, so black is no
    // luminance transition away, and black has no place on the u'v'
    // diagram.
    let black = grey(64);
    assert_eq!(red_flashing(PQ, [341, 250, 250], black), red_alone());
    assert_eq!(red_flashing(PQ, [340, 250, 250], black), nothing());
}

#[test]
fn a_pq_red_against_black_fails_on_both_sides_of_an_own_share_of_0_8() {
    // Red codes 389 and 390 have shares of 0.79897 and 0.80105 in the
    // content's own primaries, and of 0.92557 and 0.92751 in BT.709
    // primaries, at 8.35 and 8.43 cd/m2.
    let black = grey(64);
    assert_eq!(red_flashing(PQ, [390, 250, 250], black), red_alone());
    assert_eq!(red_flashing(PQ, [389, 250, 250], black), red_alone());
}

#[test]
fn hlg_red_share_on_both_sides_of_0_8_in_bt709_primaries_against_black() {
    // HLG measures the red share in scene light (ADR 0090). With green and
    // blue at code 200, red code 340 is a share of 0.79893 in BT.709
    // primaries and of 0.67312 in the content's own, and code 341 shares of
    // 0.80065 and 0.67471. Their luminances are 6.28 and 6.31 cd/m2.
    let black = grey(64);
    assert_eq!(red_flashing(HLG, [341, 200, 200], black), red_alone());
    assert_eq!(red_flashing(HLG, [340, 200, 200], black), nothing());
}

/// One leg of a gradual flash of PQ content that keeps red at code 460:
/// from (460, 380, 260), a red with a share of 0.824 in BT.709 primaries and
/// of 0.699 in the content's own, at 29.22 cd/m2, to (460, 410, 530), 0.2128
/// away on the u'v' diagram at 43.18 cd/m2. Only the first two steps are
/// saturated reds. Green rises early and blue late, both at every step, and
/// two samples on opposite sides of the saturated-red test up to eight
/// steps apart are at most 0.0505 apart.
const GRADUAL_PQ_LEG: [[u16; 2]; 17] = [
    [380, 260],
    [386, 263],
    [389, 270],
    [391, 279],
    [393, 289],
    [395, 302],
    [397, 316],
    [398, 332],
    [400, 349],
    [401, 368],
    [403, 387],
    [404, 408],
    [405, 430],
    [406, 454],
    [408, 478],
    [409, 504],
    [410, 530],
];

/// The rule sets that count red transitions between turning points of the
/// red share (ADR 0291, ADR 0325) read that share in BT.709 primaries too.
/// Legs of 16 frames at 120 frames per second are 3.75 flashes a second, and
/// no comparison within 66 ms reaches 0.2, so the Trace Center 2024 proposal
/// passes.
#[test]
fn a_gradual_pq_red_flash_counts_between_turning_points_of_the_bt709_share() {
    let colours = (0..=16 * 16)
        .map(|position: usize| {
            let step = position % 16;
            let [green, blue] = GRADUAL_PQ_LEG[if (position / 16).is_multiple_of(2) {
                step
            } else {
                16 - step
            }];
            [460, green, blue]
        })
        .collect();
    let gradual = Video {
        frame_rate: (120, 1),
        colours,
        ..video(PQ, 10, [460, 380, 260], [460, 380, 260])
    };
    assert_eq!(gradual.verdicts(), [Fail, Fail, Fail, Fail, Pass]);
    assert_eq!(
        gradual.kinds(),
        [
            vec![FlashKind::Red],
            vec![FlashKind::Red],
            vec![FlashKind::Red],
            vec![FlashKind::Red],
            vec![]
        ]
    );
    assert_eq!(
        found(&gradual.definition()),
        Found::Broke(vec![Broken::RedFlashes])
    );
}

/// The reading under the content's own primaries stays as it is beside the
/// one under BT.709 primaries (ADR 0334). Four frames of
/// the red (400, 64, 64), one of (400, 64, 355) and one of (400, 343, 64),
/// at 30 frames per second. The shares in the content's own primaries are
/// 1, 0.6444 and 0.6815, those in BT.709 primaries 1.0940, 0.7751 and
/// 0.8031, so the third colour is a saturated red in BT.709 primaries only.
/// The second colour is 0.1885 from the first and 0.2089 from the third,
/// and the third 0.2605 from the first. Under the own test the third colour
/// falls from the first, two frames back, and the first rises from the
/// third: ten transitions a second. Under the BT.709 test alone the third
/// colour rises from the second and nothing falls, since the first is a
/// saturated red there too and the second is too close to it: one run. The
/// luminance stays between 7.1 and 15.7 cd/m2.
#[test]
fn a_fall_from_a_red_of_its_own_primaries_counts_before_a_rise_in_bt709_primaries() {
    let cycle = [
        [400, 64, 64],
        [400, 64, 64],
        [400, 64, 64],
        [400, 64, 64],
        [400, 64, 355],
        [400, 343, 64],
    ];
    let flashing = Video {
        frame_rate: (30, 1),
        colours: cycle.into_iter().cycle().take(8 * 6 + 1).collect(),
        ..video(PQ, 10, [400, 64, 64], [400, 64, 64])
    };
    assert_eq!(flashing.verdicts(), ALL_FAIL);
    assert_eq!(flashing.kinds(), all_fail_for(&[FlashKind::Red]));
    assert_eq!(
        found(&flashing.definition()),
        Found::Broke(vec![Broken::RedFlashes])
    );
}

/// The transitions of the two red tests are counted apart, so a transition
/// of the BT.709 test does not join a run of the own test (ADR 0334). At 30
/// frames per second, five frames of the blue (64, 64, 748), one of
/// (544, 457, 311), then `PQ_RED` and the blue in turn, with changes at
/// frames 6, 11, 16, 21, 26, 31 and `last_rise`. (544, 457, 311) is a
/// saturated red in BT.709 primaries only, with shares of 0.7030 and 0.8288.
/// The blue is 0.4432 from it and 0.5299 from `PQ_RED`, and the three are at
/// 77.35, 76.36 and 76.69 cd/m2.
///
/// Under the own test the seven changes are seven runs. With the last at
/// frame 35 the first and the last are 29 frames apart, less than a second,
/// which fails. With the last at frame 36 they are a second apart, which
/// passes. Under the BT.709 test the first run starts a frame earlier, at
/// the change to (544, 457, 311), so that test passes both.
fn seven_red_runs_after_a_red_of_bt709_primaries_only(last_rise: usize) -> [Verdict; 6] {
    const BLUE: [u16; 3] = [64, 64, 748];
    let mut colours = vec![BLUE; 5];
    colours.push([544, 457, 311]);
    for change in [11, 16, 21, 26, 31, last_rise] {
        let colour = if colours.len().is_multiple_of(2) {
            PQ_RED
        } else {
            BLUE
        };
        colours.resize(change, colour);
    }
    colours.resize(last_rise + 30, PQ_RED);
    six_verdicts(&Video {
        frame_rate: (30, 1),
        colours,
        ..video(PQ, 10, BLUE, BLUE)
    })
}

#[test]
fn a_red_of_bt709_primaries_only_does_not_join_a_run_of_the_own_test() {
    assert_eq!(
        seven_red_runs_after_a_red_of_bt709_primaries_only(35),
        [Fail; 6]
    );
    assert_eq!(
        seven_red_runs_after_a_red_of_bt709_primaries_only(36),
        [Pass; 6]
    );
}

/// Four runs under each red test are not seven. At 25 frames per second,
/// three frames each of (544, 457, 311), `PQ_RED`, (544, 457, 311),
/// `PQ_RED`, (544, 457, 311), the blue (64, 64, 748), (544, 457, 311), the
/// blue and (544, 457, 311). Under the own test `PQ_RED` rises and falls
/// twice, four runs. Under the BT.709 test the first two colours are both
/// saturated reds, and (544, 457, 311) falls to the blue and rises from it
/// twice, four runs. In one count the eight changes would be seven runs
/// within 0.84 s. The three colours are within 1 cd/m2 of each other, so no
/// change is a luminance transition or a scene change, and every rule set
/// passes.
///
/// The last colour stays to frame 36. The runs of the own test begin at
/// frames 3, 6, 9 and 12 and those of the BT.709 test at frames 15, 18, 21
/// and 24, so the red count rises to four at frame 12 and stays there: from
/// frame 28 on, a second after frame 3, the own test has fewer runs within
/// a second, one at frame 36, and the BT.709 test still its four.
#[test]
fn the_runs_of_the_two_red_tests_do_not_add_up() {
    const RED_IN_BT709: [u16; 3] = [544, 457, 311];
    const BLUE: [u16; 3] = [64, 64, 748];
    let states = [
        RED_IN_BT709,
        PQ_RED,
        RED_IN_BT709,
        PQ_RED,
        RED_IN_BT709,
        BLUE,
        RED_IN_BT709,
        BLUE,
        RED_IN_BT709,
    ];
    let shown = Video {
        frame_rate: (25, 1),
        colours: states
            .into_iter()
            .flat_map(|state| [state; 3])
            .chain([RED_IN_BT709; 10])
            .collect(),
        ..video(PQ, 10, RED_IN_BT709, RED_IN_BT709)
    };
    let analysis = analyse(&shown.definition(), &RULE_SETS);
    for result in &analysis.results {
        assert_eq!(result.verdict, Pass, "{}", result.rule_set.standard);
        // The red counts, each from its first frame up to the frame it ends at.
        let red_counts: Vec<(i64, i64, u32)> = result
            .transition_counts
            .iter()
            .filter(|stretch| stretch.kind == CountKind::Red)
            .map(|stretch| (stretch.start.pts, stretch.end.pts, stretch.count))
            .collect();
        assert_eq!(
            red_counts,
            [(3, 6, 1), (6, 9, 2), (9, 12, 3), (12, 36, 4)],
            "{}",
            result.rule_set.standard
        );
    }
}

/// Two colours that are saturated reds in BT.709 primaries only make no red
/// transition between them: a red transition has one saturated red and one
/// colour that is none under the same test (ADR 0334). (514, 447, 64) and (573, 64, 501) have red
/// shares of 0.8084 and 0.8212 in BT.709 primaries and less than 0.8 in the
/// content's own, and are 0.2047 apart at 60.6 and 58.9 cd/m2. Such a pair
/// needs light outside the P3 gamut.
#[test]
fn two_reds_of_bt709_primaries_only_make_no_red_transition() {
    let photometer = Photometer::new(
        PhotometricModel::Pq,
        BitDepth::new(10).expect("10 bit is supported"),
        Range::Narrow,
        Primaries::Bt2020,
    );
    assert!(photometer.measure([514, 447, 64]).saturated_red);
    assert!(photometer.measure([573, 64, 501]).saturated_red);
    let shown = video(PQ, 10, [514, 447, 64], [573, 64, 501]);
    let analysis = analyse(&shown.definition(), &RULE_SETS);
    assert_eq!(analysis.results.len(), 6);
    for result in &analysis.results {
        assert_eq!(result.verdict, Pass, "{}", result.rule_set.standard);
        // Not one red transition is counted.
        assert!(
            result
                .transition_counts
                .iter()
                .all(|stretch| stretch.kind != CountKind::Red),
            "{}",
            result.rule_set.standard
        );
    }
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
