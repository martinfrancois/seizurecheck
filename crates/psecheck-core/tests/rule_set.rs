//! The rule sets as data: the limits each one holds, and the two comparisons
//! that read them, at the limit itself and one step to each side.

use psecheck_core::photometry::SdrVideoDisplay;
use psecheck_core::rule_set::{
    Admission, COUNTING_WINDOW, Comparison, ISO_9241_391, ITU_R_BT1702_3, Interval, OFCOM_ANNEX_1,
    RULE_SETS, Region, RuleSetId, TRANSITION_LOOKBACK,
};

/// 20 cd/m2 in units of 1/65,536 cd/m2.
const CD_M2_20: u32 = 1_310_720;
/// 160 cd/m2 in units of 1/65,536 cd/m2.
const CD_M2_160: u32 = 10_485_760;

#[test]
fn the_rule_sets_are_itu_r_ofcom_and_iso() {
    let ids: Vec<RuleSetId> = RULE_SETS.iter().map(|rule_set| rule_set.id).collect();
    assert_eq!(
        ids,
        [
            RuleSetId::ItuRBt1702,
            RuleSetId::OfcomAnnex1,
            RuleSetId::Iso9241_391
        ]
    );
    assert_eq!(RULE_SETS, [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391]);
}

#[test]
fn each_rule_set_names_its_standard_and_edition() {
    assert_eq!(ITU_R_BT1702_3.standard, "ITU-R BT.1702-3");
    assert_eq!(ITU_R_BT1702_3.edition, "11/2023");
    assert_eq!(
        OFCOM_ANNEX_1.standard,
        "Ofcom Guidance Notes, Section 2, Annex 1"
    );
    assert_eq!(OFCOM_ANNEX_1.edition, "issue of 18 July 2017");
    assert_eq!(ISO_9241_391.standard, "ISO 9241-391");
    assert_eq!(
        ISO_9241_391.edition,
        "provisional, from the 2014 draft ISO/DIS 9241-391"
    );
}

#[test]
fn only_iso_9241_391_is_provisional() {
    let provisional: Vec<bool> = RULE_SETS
        .iter()
        .map(|rule_set| rule_set.provisional)
        .collect();
    assert_eq!(provisional, [false, false, true]);
}

#[test]
fn every_rule_set_starts_at_analysis_version_1() {
    for rule_set in RULE_SETS {
        assert_eq!(rule_set.analysis_version, 1, "{}", rule_set.standard);
    }
}

#[test]
fn itu_r_assumes_a_bt1886_display_and_the_others_ofcoms_table() {
    assert_eq!(ITU_R_BT1702_3.sdr_video_display, SdrVideoDisplay::Bt1886);
    assert_eq!(OFCOM_ANNEX_1.sdr_video_display, SdrVideoDisplay::OfcomTable);
    assert_eq!(ISO_9241_391.sdr_video_display, SdrVideoDisplay::OfcomTable);
}

#[test]
fn a_failure_cites_the_clause_of_the_flash_limits() {
    assert_eq!(
        ITU_R_BT1702_3.luminance_flash.clause,
        "Annex 1, Guideline 1"
    );
    assert_eq!(
        OFCOM_ANNEX_1.luminance_flash.clause,
        "Annex 1, paragraph 3.1.1"
    );
    assert_eq!(ISO_9241_391.luminance_flash.clause, "5.2.1");
}

#[test]
fn a_change_of_exactly_20_cd_m2_reaches_the_critical_difference() {
    for rule_set in RULE_SETS {
        let difference = rule_set.luminance_flash.critical_difference;
        assert!(difference.is_reached(0, CD_M2_20));
        assert!(difference.is_reached(5_000_000, 5_000_000 + CD_M2_20));
    }
}

#[test]
fn a_change_one_unit_below_20_cd_m2_does_not_reach_it() {
    for rule_set in RULE_SETS {
        let difference = rule_set.luminance_flash.critical_difference;
        assert!(!difference.is_reached(0, CD_M2_20 - 1));
        assert!(!difference.is_reached(5_000_000, 5_000_000 + CD_M2_20 - 1));
    }
}

#[test]
fn a_darker_state_one_unit_below_160_cd_m2_can_reach_it() {
    for rule_set in RULE_SETS {
        let difference = rule_set.luminance_flash.critical_difference;
        assert!(difference.is_reached(CD_M2_160 - 1, CD_M2_160 - 1 + CD_M2_20));
    }
}

#[test]
fn a_darker_state_of_exactly_160_cd_m2_never_reaches_it() {
    for rule_set in RULE_SETS {
        let difference = rule_set.luminance_flash.critical_difference;
        assert!(!difference.is_reached(CD_M2_160, CD_M2_160 + CD_M2_20));
        assert!(!difference.is_reached(CD_M2_160, u32::MAX));
    }
}

#[test]
fn every_rule_set_allows_three_flashes_which_are_six_transitions() {
    for rule_set in RULE_SETS {
        assert_eq!(rule_set.luminance_flash.flash_limit, 3);
        assert_eq!(rule_set.luminance_flash.transition_limit(), 6);
    }
}

#[test]
fn the_area_limit_is_more_than_a_quarter_of_the_whole_frame() {
    for rule_set in RULE_SETS {
        let area = rule_set.luminance_flash.area;
        assert_eq!(area.region, Region::WholeFrame);
        assert_eq!(area.comparison, Comparison::MoreThan);
        // A quarter of 1920 x 1080 pixels is 518,400.
        assert!(!area.is_exceeded(518_400, 2_073_600));
        assert!(area.is_exceeded(518_401, 2_073_600));
        // 30 pixels have no exact quarter: 7 are below it and 8 above.
        assert!(!area.is_exceeded(7, 30));
        assert!(area.is_exceeded(8, 30));
        assert!(!area.is_exceeded(0, 0));
    }
}

#[test]
fn an_area_limit_holds_for_the_largest_counts() {
    let area = ITU_R_BT1702_3.luminance_flash.area;
    assert!(area.is_exceeded(u64::MAX, u64::MAX));
    assert!(!area.is_exceeded(u64::MAX / 4, u64::MAX));
}

#[test]
fn only_iso_merges_fast_flashes_at_65_per_second() {
    assert_eq!(ITU_R_BT1702_3.luminance_flash.merge_interval, None);
    assert_eq!(OFCOM_ANNEX_1.luminance_flash.merge_interval, None);
    assert_eq!(
        ISO_9241_391.luminance_flash.merge_interval,
        Some(Interval::fraction(1, 65))
    );
}

#[test]
fn every_transition_counts_within_66_ms_and_one_second() {
    for rule_set in RULE_SETS {
        assert_eq!(rule_set.luminance_flash.admission, Admission::All);
        assert_eq!(rule_set.luminance_flash.lookback, TRANSITION_LOOKBACK);
    }
    assert_eq!(TRANSITION_LOOKBACK, Interval::milliseconds(66));
    assert_eq!(TRANSITION_LOOKBACK.numerator(), 66);
    assert_eq!(TRANSITION_LOOKBACK.denominator(), 1_000);
    assert_eq!(COUNTING_WINDOW, Interval::fraction(1, 1));
}
