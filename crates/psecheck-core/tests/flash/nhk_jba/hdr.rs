//! PQ and HLG content: the guideline's reading for HDR content, at 10 bit in
//! BT.2020 primaries and narrow range. No published HDR test media exist, so
//! these tests are the evidence for every HDR limit of the rule set.
//!
//! With the darker state below 160 cd/m2 the numbers are those of SDR
//! content: a change of 20 cd/m2 or more is a transition, and the relaxed
//! tier and a scene change are at more than 40 cd/m2. From 160 cd/m2 on they
//! are shares of the darker state: more than 1/8 for a transition and more
//! than 1/4 for the relaxed tier and a scene change. At 160 cd/m2 the two
//! readings meet, since 20 is 1/8 of 160 and 40 is 1/4 of it, so the tests
//! that tell them apart use darker states far from 160 cd/m2.
//!
//! The luminances in the comments are those of the PQ and HLG formulas of
//! ITU-R BT.2100, with HLG on a display of 1,000 cd/m2, evaluated outside
//! this code base with 60-digit decimal arithmetic.

use psecheck_core::photometry::PhotometricModel;
use psecheck_core::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, RULE_SETS};
use psecheck_testgen::ColourEncoding;

use super::{Broken, Found, found};
use crate::support::{Video, analyse, grey, interpretation_ids, toggling};

const PQ: ColourEncoding = ColourEncoding::Bt2100Pq;
const HLG: ColourEncoding = ColourEncoding::Bt2100Hlg;

/// Changes between two colours at the frames of `changes`, on the first
/// `area_pixels` pixels of a ten by ten frame at 25 frames per second.
fn video(
    encoding: ColourEncoding,
    area_pixels: usize,
    (darker, brighter): ([u16; 3], [u16; 3]),
    changes: &[usize],
) -> Video {
    Video {
        width: 10,
        height: 10,
        bit_depth: 10,
        colour_encoding: encoding,
        frame_rate: (25, 1),
        background: darker,
        area_pixels,
        colours: toggling(darker, brighter, changes, 60),
    }
}

/// Seven changes within a second: more than 3 flashes.
const SEVEN: [usize; 7] = [2, 3, 4, 5, 6, 7, 8];
/// Four changes within a second: two flashes, and four scene changes when
/// they are strong and cover the frame.
const FOUR: [usize; 4] = [2, 4, 6, 8];

/// What the rule set finds when half of the frame changes seven times
/// between two greys: nothing when the change is no transition, the relaxed
/// tier when it is one, and a broken tier when it is too strong.
fn flashing(encoding: ColourEncoding, darker: u16, brighter: u16) -> Found {
    found(&video(encoding, 50, (grey(darker), grey(brighter)), &SEVEN).definition())
}

/// The same between two colours.
fn flashing_colours(encoding: ColourEncoding, darker: [u16; 3], brighter: [u16; 3]) -> Found {
    found(&video(encoding, 50, (darker, brighter), &SEVEN).definition())
}

/// What the rule set finds when the whole frame changes four times between
/// two greys: nothing, or a failure of rule 2 when each change is a scene
/// change.
fn cuts(encoding: ColourEncoding, darker: u16, brighter: u16) -> Found {
    found(&video(encoding, 100, (grey(darker), grey(brighter)), &FOUR).definition())
}

const TOO_STRONG: fn() -> Found = || Found::Broke(vec![Broken::RelaxedStrength]);
const BROKE_RULE_2: fn() -> Found = || Found::Broke(vec![Broken::SceneChanges]);

// PQ, 10 bit: black is code value 64 and the peak of 10,000 cd/m2 is 940.

#[test]
fn pq_20_cd_m2_above_black() {
    // Code 376 is 19.80 cd/m2 and code 377 is 20.07.
    assert_eq!(flashing(PQ, 64, 376), Found::Nothing);
    assert_eq!(flashing(PQ, 64, 377), Found::RelaxedTier);
}

#[test]
fn pq_20_cd_m2_above_a_darker_state_below_160_cd_m2() {
    // Code 509 is 99.91 cd/m2, code 525 is 119.73 and code 526 is 121.08.
    assert_eq!(flashing(PQ, 509, 525), Found::Nothing);
    assert_eq!(flashing(PQ, 509, 526), Found::RelaxedTier);
}

#[test]
fn pq_an_eighth_of_a_darker_state_of_1_000_cd_m2() {
    // Code 723 is 1,004.19 cd/m2, and an eighth more is 1,129.72. Code 734
    // is 1,126.75 cd/m2 and code 735 is 1,138.60.
    assert_eq!(flashing(PQ, 723, 734), Found::Nothing);
    assert_eq!(flashing(PQ, 723, 735), Found::RelaxedTier);
}

#[test]
fn pq_20_cd_m2_between_bright_states_is_no_transition() {
    // Code 725 is 1,025.44 cd/m2: 21.25 cd/m2 above code 723, and a fiftieth
    // of it. Code 633 is 388.83 cd/m2 and code 643 is 432.47: 43.64 cd/m2
    // apart, less than the eighth of 48.60.
    assert_eq!(flashing(PQ, 723, 725), Found::Nothing);
    assert_eq!(flashing(PQ, 633, 643), Found::Nothing);
}

/// A darker state of exactly 160 cd/m2 and a brighter one of exactly 180:
/// exactly an eighth, which is not "more than 1/8". One unit of 1/65,536
/// cd/m2 below 160, the same change of exactly 20 cd/m2 is "20 cd/m2 or
/// more".
#[test]
fn pq_exactly_an_eighth_at_exactly_160_cd_m2() {
    // (624, 505, 435) is exactly 10,485,760 units and (516, 576, 545)
    // exactly 11,796,480.
    assert_eq!(
        flashing_colours(PQ, [624, 505, 435], [516, 576, 545]),
        Found::Nothing
    );
    // (451, 578, 348) is 10,485,759 units and (570, 550, 624) 11,796,479.
    assert_eq!(
        flashing_colours(PQ, [451, 578, 348], [570, 550, 624]),
        Found::RelaxedTier
    );
}

#[test]
fn pq_the_relaxed_tier_allows_40_cd_m2_above_black() {
    // Code 431 is 39.86 cd/m2 and code 432 is 40.35.
    assert_eq!(flashing(PQ, 64, 431), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 64, 432), TOO_STRONG());
}

#[test]
fn pq_the_relaxed_tier_allows_40_cd_m2_above_a_darker_state_below_160_cd_m2() {
    // Code 509 is 99.91 cd/m2, code 538 is 138.48 and code 539 is 140.03.
    // The change of 38.57 cd/m2 is more than a quarter of the darker state,
    // which does not matter below 160 cd/m2.
    assert_eq!(flashing(PQ, 509, 538), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 509, 539), TOO_STRONG());
}

#[test]
fn pq_the_relaxed_tier_allows_a_quarter_of_a_darker_state_of_1_000_cd_m2() {
    // Code 723 is 1,004.19 cd/m2, and a quarter more is 1,255.24. Code 744
    // is 1,251.04 cd/m2, a change of 246.84 that is far above 40 cd/m2, and
    // code 745 is 1,264.19.
    assert_eq!(flashing(PQ, 723, 744), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 723, 745), TOO_STRONG());
}

#[test]
fn pq_the_relaxed_tier_on_both_sides_of_160_cd_m2() {
    // Code 551 is 159.97 cd/m2, where the limit is 40 cd/m2 more, 199.97.
    // Code 552 is 161.75 cd/m2, where it is a quarter more, 202.18. Code 571
    // is 199.30 cd/m2, code 572 is 201.49 and code 573 is 203.70.
    assert_eq!(flashing(PQ, 551, 571), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 551, 572), TOO_STRONG());
    assert_eq!(flashing(PQ, 552, 572), Found::RelaxedTier);
    assert_eq!(flashing(PQ, 552, 573), TOO_STRONG());
}

#[test]
fn pq_a_scene_change_is_more_than_40_cd_m2_above_black() {
    assert_eq!(cuts(PQ, 64, 431), Found::Nothing);
    assert_eq!(cuts(PQ, 64, 432), BROKE_RULE_2());
}

#[test]
fn pq_a_scene_change_is_more_than_a_quarter_of_a_darker_state_of_1_000_cd_m2() {
    assert_eq!(cuts(PQ, 723, 744), Found::Nothing);
    assert_eq!(cuts(PQ, 723, 745), BROKE_RULE_2());
}

// HLG, 10 bit, on a display with peak 1,000 cd/m2 at code value 940.

#[test]
fn hlg_20_cd_m2_above_black() {
    // Code 361 is 19.96 cd/m2 and code 362 is 20.12.
    assert_eq!(flashing(HLG, 64, 361), Found::Nothing);
    assert_eq!(flashing(HLG, 64, 362), Found::RelaxedTier);
}

#[test]
fn hlg_20_cd_m2_above_a_darker_state_below_160_cd_m2() {
    // Code 616 is 100.29 cd/m2, code 643 is 119.57 and code 644 is 120.36.
    assert_eq!(flashing(HLG, 616, 643), Found::Nothing);
    assert_eq!(flashing(HLG, 616, 644), Found::RelaxedTier);
}

#[test]
fn hlg_an_eighth_of_a_bright_darker_state() {
    // Code 800 is 356.30 cd/m2, and an eighth more is 400.84. Code 816 is
    // 400.13 cd/m2, a change of 43.83 that is far above 20 cd/m2, and code
    // 817 is 403.05.
    assert_eq!(flashing(HLG, 800, 816), Found::Nothing);
    assert_eq!(flashing(HLG, 800, 817), Found::RelaxedTier);
    // Code 920 is 861.28 cd/m2, and an eighth more is 968.94. Code 935 is
    // 963.31 cd/m2 and code 936 is 970.54.
    assert_eq!(flashing(HLG, 920, 935), Found::Nothing);
    assert_eq!(flashing(HLG, 920, 936), Found::RelaxedTier);
}

#[test]
fn hlg_exactly_an_eighth_just_above_160_cd_m2() {
    // (648, 697, 710) is 10,485,824 units, 160.001 cd/m2, and
    // (712, 706, 617) is 11,796,552 units, exactly 9/8 of it.
    assert_eq!(
        flashing_colours(HLG, [648, 697, 710], [712, 706, 617]),
        Found::Nothing
    );
}

#[test]
fn hlg_the_relaxed_tier_allows_40_cd_m2_below_160_cd_m2() {
    // Code 460 is 39.80 cd/m2 and code 461 is 40.04.
    assert_eq!(flashing(HLG, 64, 460), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 64, 461), TOO_STRONG());
    // Code 616 is 100.29 cd/m2, code 666 is 139.35 and code 667 is 140.2935,
    // 40.002 above code 616.
    assert_eq!(flashing(HLG, 616, 666), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 616, 667), TOO_STRONG());
}

#[test]
fn hlg_the_relaxed_tier_allows_a_quarter_of_a_bright_darker_state() {
    // Code 800 is 356.30 cd/m2, and a quarter more is 445.37. Code 830 is
    // 443.10 cd/m2, a change of 86.80, and code 831 is 446.35.
    assert_eq!(flashing(HLG, 800, 830), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 800, 831), TOO_STRONG());
}

#[test]
fn hlg_the_relaxed_tier_on_both_sides_of_160_cd_m2() {
    // Code 686 is 159.57 cd/m2, where the limit is 40 cd/m2 more, 199.57.
    // Code 687 is 160.66 cd/m2, where it is a quarter more, 200.82. Code 718
    // is 198.95 cd/m2, code 719 is 200.34 and code 720 is 201.74.
    assert_eq!(flashing(HLG, 686, 718), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 686, 719), TOO_STRONG());
    assert_eq!(flashing(HLG, 687, 719), Found::RelaxedTier);
    assert_eq!(flashing(HLG, 687, 720), TOO_STRONG());
}

#[test]
fn hlg_a_scene_change_on_both_sides_of_each_limit() {
    assert_eq!(cuts(HLG, 64, 460), Found::Nothing);
    assert_eq!(cuts(HLG, 64, 461), BROKE_RULE_2());
    assert_eq!(cuts(HLG, 800, 830), Found::Nothing);
    assert_eq!(cuts(HLG, 800, 831), BROKE_RULE_2());
}

// Red flashes, the stages and the interpretations.

/// A saturated red of PQ content in BT.2020 primaries, 76.69 cd/m2.
const PQ_RED: [u16; 3] = [600, 300, 300];

#[test]
fn pq_red_flashes_fail_without_a_tier() {
    // Against `PQ_RED`, (544, 457, 311) is 0.20000012 away on the u'v'
    // diagram and (552, 466, 211) 0.19999989. Both are within 8 cd/m2 of the
    // red, so no luminance transition happens.
    assert_eq!(
        flashing_colours(PQ, PQ_RED, [544, 457, 311]),
        Found::Broke(vec![Broken::RedFlashes])
    );
    assert_eq!(
        flashing_colours(PQ, PQ_RED, [552, 466, 211]),
        Found::Nothing
    );
}

#[test]
fn on_hdr_content_the_rule_set_detects_and_counts_transitions_together_with_itu_r() {
    // More than 1/8 of the darker state is a Michelson contrast of more
    // than 1/17, the rule of ITU-R BT.1702-3 Guideline 1, and the level of
    // 160 cd/m2 and the 20 cd/m2 below it are the same too.
    assert_eq!(
        NHK_JBA_2020.luminance_flash.hdr_critical_difference,
        ITU_R_BT1702_3.luminance_flash.hdr_critical_difference
    );
    // The two find the same transitions under the same transition limit. The
    // rings of eleven places of NHK/JBA hold the seven of ITU-R in their
    // first seven places, so one set of rings serves both, in either order
    // of selection.
    for encoding in [PQ, HLG] {
        let still = video(encoding, 100, (grey(64), grey(64)), &[]);
        for rule_sets in [
            [ITU_R_BT1702_3, NHK_JBA_2020],
            [NHK_JBA_2020, ITU_R_BT1702_3],
        ] {
            let stages = super::results::stage_counts(&rule_sets, &still);
            assert_eq!(stages, [1, 1, 1, 1, 1]);
        }
        let stages = super::results::stage_counts(&RULE_SETS, &still);
        assert_eq!(stages, [1, 3, 4, 2, 3]);
    }
}

#[test]
fn a_result_on_hdr_content_names_the_model_of_the_content() {
    for (encoding, model) in [(PQ, PhotometricModel::Pq), (HLG, PhotometricModel::Hlg)] {
        let still = video(encoding, 100, (grey(64), grey(64)), &[]);
        let analysis = analyse(&still.definition(), &[NHK_JBA_2020]);
        assert_eq!(analysis.results[0].photometric_model, model);
    }
}

#[test]
fn a_verdict_on_hdr_content_lists_the_reading_for_hdr_content() {
    let pq = video(PQ, 100, (grey(64), grey(64)), &[]);
    assert_eq!(
        interpretation_ids(&pq, &NHK_JBA_2020),
        [
            "pq-at-its-absolute-luminance",
            "hdr-reading-for-pq-and-hlg-content",
            "transition-within-66-ms",
            "runs-in-a-half-open-second",
            "flash-area-is-counted-per-pixel",
            "the-whole-frame-is-analysed",
            "scene-change-on-most-of-the-frame",
            "red-flash-by-the-iso-definition",
            "red-has-no-relaxed-tier",
            "red-on-linear-light-counted-apart",
        ]
    );
    let hlg = video(HLG, 100, (grey(64), grey(64)), &[]);
    assert_eq!(
        interpretation_ids(&hlg, &NHK_JBA_2020)[..2],
        [
            "hlg-on-a-1000-cd-m2-display",
            "hdr-reading-for-pq-and-hlg-content"
        ]
    );
}
