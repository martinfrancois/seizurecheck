//! The rule sets as data: the limits each one holds, and the two comparisons
//! that read them, at the limit itself and one step to each side.

use std::path::Path;

use seizurecheck_core::colour::{Primaries, Range, Transfer};
use seizurecheck_core::frame::{BitDepth, TimeBase, Timestamp};
use seizurecheck_core::photometry::{
    Chromaticity, ExactChromaticity, Photometer, PhotometricModel, SdrVideoDisplay,
};
use seizurecheck_core::rule_set::{
    Admission, AreaLimit, AreaTest, BalanceLimit, COUNTING_WINDOW, ChromaticityDistance,
    Comparison, Findings, FinePatternTest, ISO_9241_391, ITU_R_BT1702_3, Interpretation, Interval,
    Lenient, MichelsonContrast, NHK_JBA_2020, Numbers, OFCOM_ANNEX_1, RULE_SETS, Region, ReliedOn,
    RuleSet, RuleSetId, SYNCHRONIZED_RED_PACING, ShareOfTheDarkerState, Stage, StrengthLimit,
    TRACE_2024, TRANSITION_LOOKBACK, VisualAngle, WCAG_2_3_1,
};
use seizurecheck_core::viewing_condition::{
    Distance, Length, Screen, StatedField, ViewingCondition,
};

/// The three rule sets with the limits of ITU-R BT.1702 on the whole frame:
/// 20 cd/m2 or more with the darker state below 160 cd/m2, and nothing
/// beyond three flashes within one second.
const BROADCAST: [RuleSet; 3] = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391];

/// 20 cd/m2 in units of 1/65,536 cd/m2.
const CD_M2_20: u32 = 1_310_720;
/// 159 cd/m2 in units of 1/65,536 cd/m2.
const CD_M2_159: u32 = 10_420_224;
/// 160 cd/m2 in units of 1/65,536 cd/m2.
const CD_M2_160: u32 = 10_485_760;
/// 180 cd/m2 in units of 1/65,536 cd/m2.
const CD_M2_180: u32 = 11_796_480;

/// 40 cd/m2 in units of 1/65,536 cd/m2.
const CD_M2_40: u32 = 2_621_440;
/// 200 cd/m2 in units of 1/65,536 cd/m2.
const CD_M2_200: u32 = 13_107_200;
/// 250 cd/m2 in units of 1/65,536 cd/m2.
const CD_M2_250: u32 = 16_384_000;

/// The NHK/JBA reading for HDR content: more than 40 cd/m2, and from a
/// darker state of 160 cd/m2 on more than 1/4 of the darker state.
const NHK_JBA_HDR_STRENGTH: StrengthLimit = StrengthLimit {
    change_cd_m2: 40,
    comparison: Comparison::MoreThan,
    bright_state_share: Some(ShareOfTheDarkerState {
        darker_state_from_cd_m2: 160,
        numerator: 1,
        denominator: 4,
    }),
};

/// One order for every output, the README's: the audience that uses a rule set most comes
/// first, web content before broadcasting (issue 575).
#[test]
fn the_rule_sets_come_in_the_order_of_the_readme() {
    let ids: Vec<RuleSetId> = RULE_SETS.iter().map(|rule_set| rule_set.id).collect();
    assert_eq!(
        ids,
        [
            RuleSetId::Wcag2_3_1,
            RuleSetId::Trace2024,
            RuleSetId::Iso9241_391,
            RuleSetId::ItuRBt1702,
            RuleSetId::OfcomAnnex1,
            RuleSetId::NhkJba,
        ]
    );
    assert_eq!(
        RULE_SETS,
        [
            WCAG_2_3_1,
            TRACE_2024,
            ISO_9241_391,
            ITU_R_BT1702_3,
            OFCOM_ANNEX_1,
            NHK_JBA_2020,
        ]
    );
}

/// The short names, as the summary, the HTML report's list of verdicts and `--help` give them
/// and as the README's table names the rule sets.
#[test]
fn each_rule_set_has_the_short_name_of_the_readme() {
    let names: Vec<&str> = RULE_SETS
        .iter()
        .map(|rule_set| rule_set.short_name)
        .collect();
    assert_eq!(
        names,
        [
            "WCAG 2.3.1",
            "Trace 2024 proposal",
            "ISO 9241-391",
            "ITU-R BT.1702-3",
            "Ofcom",
            "NHK/JBA",
        ]
    );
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
    assert_eq!(ISO_9241_391.standard, "ISO 9241-391:2016");
    assert_eq!(ISO_9241_391.edition, "first edition of 1 February 2016");
    assert_eq!(NHK_JBA_2020.standard, "NHK/JBA guideline");
    assert_eq!(NHK_JBA_2020.edition, "revision of 1 April 2020");
}

#[test]
fn the_wcag_rule_set_is_one_choice_for_wcag_2_0_to_2_2() {
    assert_eq!(
        WCAG_2_3_1.standard,
        "WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1"
    );
    assert_eq!(
        WCAG_2_3_1.edition,
        "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red formula"
    );
}

#[test]
fn the_trace_rule_set_is_labelled_a_proposal() {
    assert_eq!(TRACE_2024.standard, "Trace Center 2024 proposal");
    assert_eq!(
        TRACE_2024.edition,
        "proposal of 17 December 2024, not a standard"
    );
}

/// Every rule set starts at analysis version 1 with the first release
/// (docs/adr/0329-the-version-numbers-restart-at-the-first-release.md) and
/// raises it whenever a change could alter one of its verdicts
/// (docs/adr/0032-tool-version-and-analysis-version-per-standard.md).
#[test]
fn the_rule_sets_pin_their_analysis_versions() {
    assert_eq!(ITU_R_BT1702_3.analysis_version, 8);
    assert_eq!(OFCOM_ANNEX_1.analysis_version, 8);
    assert_eq!(ISO_9241_391.analysis_version, 8);
    assert_eq!(WCAG_2_3_1.analysis_version, 7);
    assert_eq!(TRACE_2024.analysis_version, 6);
    assert_eq!(NHK_JBA_2020.analysis_version, 8);
}

#[test]
fn itu_r_and_nhk_jba_assume_a_bt1886_display_and_the_others_ofcoms_table() {
    assert_eq!(ITU_R_BT1702_3.sdr_video_display, SdrVideoDisplay::Bt1886);
    assert_eq!(NHK_JBA_2020.sdr_video_display, SdrVideoDisplay::Bt1886);
    assert_eq!(OFCOM_ANNEX_1.sdr_video_display, SdrVideoDisplay::OfcomTable);
    assert_eq!(ISO_9241_391.sdr_video_display, SdrVideoDisplay::OfcomTable);
}

#[test]
fn wcag_and_the_trace_proposal_assume_a_bt1886_display_as_itu_r_does() {
    assert_eq!(WCAG_2_3_1.sdr_video_display, SdrVideoDisplay::Bt1886);
    assert_eq!(TRACE_2024.sdr_video_display, SdrVideoDisplay::Bt1886);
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
    assert_eq!(
        WCAG_2_3_1.luminance_flash.clause,
        "general flash and red flash thresholds"
    );
    assert_eq!(
        TRACE_2024.luminance_flash.clause,
        "main provision, luminance transitions"
    );
    assert_eq!(NHK_JBA_2020.luminance_flash.clause, "rule 1 (2)");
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
    for rule_set in BROADCAST {
        let difference = rule_set.luminance_flash.critical_difference;
        assert!(difference.is_reached(CD_M2_160 - 1, CD_M2_160 - 1 + CD_M2_20));
    }
}

#[test]
fn a_darker_state_of_exactly_160_cd_m2_never_reaches_it_outside_the_trace_proposal() {
    for rule_set in [ITU_R_BT1702_3, OFCOM_ANNEX_1, WCAG_2_3_1, ISO_9241_391] {
        let difference = rule_set.luminance_flash.critical_difference;
        assert_eq!(difference.bright_state_contrast, None);
        assert!(!difference.is_reached(CD_M2_160, CD_M2_160 + CD_M2_20));
        assert!(!difference.is_reached(CD_M2_160, u32::MAX));
    }
}

#[test]
fn the_trace_proposal_asks_bright_states_for_a_michelson_contrast_of_1_17_or_more() {
    let difference = TRACE_2024.luminance_flash.critical_difference;
    assert_eq!(
        difference.bright_state_contrast,
        Some(MichelsonContrast {
            numerator: 1,
            denominator: 17,
            comparison: Comparison::OrMore,
        })
    );
    // 160 and 180 cd/m2: 20 / 340 is exactly 1/17.
    assert!(difference.is_reached(CD_M2_160, CD_M2_180));
    assert!(!difference.is_reached(CD_M2_160, CD_M2_180 - 1));
    // One unit below 160 cd/m2 the rule of 20 cd/m2 applies.
    assert!(difference.is_reached(CD_M2_160 - 1, CD_M2_160 - 1 + CD_M2_20));
    assert!(!difference.is_reached(CD_M2_160 - 1, CD_M2_160 - 2 + CD_M2_20));
}

#[test]
fn a_michelson_contrast_is_compared_as_its_text_words_it() {
    let at_least = MichelsonContrast {
        numerator: 1,
        denominator: 17,
        comparison: Comparison::OrMore,
    };
    let more_than = MichelsonContrast {
        comparison: Comparison::MoreThan,
        ..at_least
    };
    // 16 and 18 are exactly 1/17 apart: 2 / 34.
    assert!(at_least.is_reached(16, 18));
    assert!(!more_than.is_reached(16, 18));
    assert!(more_than.is_reached(16, 19));
    assert!(!at_least.is_reached(17, 19));
    assert!(at_least.is_reached(0, u32::MAX));
    assert!(!at_least.is_reached(u32::MAX, u32::MAX));
}

#[test]
fn nhk_jba_has_no_condition_on_the_darker_state() {
    let difference = NHK_JBA_2020.luminance_flash.critical_difference;
    assert_eq!(difference.least_change_cd_m2, 20);
    assert_eq!(difference.darker_state_below_cd_m2, None);
    assert!(difference.is_reached(CD_M2_160, CD_M2_160 + CD_M2_20));
    assert!(!difference.is_reached(CD_M2_160, CD_M2_160 + CD_M2_20 - 1));
    assert!(difference.is_reached(u32::MAX - CD_M2_20, u32::MAX));
    assert!(!difference.is_reached(u32::MAX - CD_M2_20 + 1, u32::MAX));
}

#[test]
fn every_rule_set_allows_three_flashes_which_are_six_transitions() {
    for rule_set in RULE_SETS {
        assert_eq!(rule_set.luminance_flash.flash_limit, 3);
        assert_eq!(rule_set.luminance_flash.transition_limit(), 6);
    }
}

#[test]
fn wcag_measures_more_than_a_quarter_of_a_341_by_256_window() {
    let rule = WCAG_2_3_1.luminance_flash;
    // On a stated screen the window is the rectangle of technique G176 for
    // a known display: 0.1745 by 0.1309 times the viewing distance.
    assert_eq!(
        rule.area.region,
        Region::Window {
            width: 341,
            height: 256,
            stated: StatedField {
                width_per_distance: 174_500_000_000,
                height_per_distance: 130_900_000_000,
            },
            // The rectangle as high as a 10 degree circle and of its area:
            // `pi / 2 * tan(5 degrees)` = 0.137426871302716... by
            // `2 * tan(5 degrees)` = 0.174977327051848..., rounded down.
            also_stated: &[StatedField {
                width_per_distance: 137_426_871_302,
                height_per_distance: 174_977_327_051,
            }],
        }
    );
    assert_eq!(rule.area.comparison, Comparison::MoreThan);
    assert_eq!(rule.area_test(), AreaTest::FlashArea);
    // A quarter of 341 x 256 pixels is 21,824.
    assert!(!rule.area.is_exceeded(21_824, 87_296));
    assert!(rule.area.is_exceeded(21_825, 87_296));
}

#[test]
fn the_trace_proposal_measures_a_quarter_or_more_of_a_416_by_416_window_per_transition() {
    let rule = TRACE_2024.luminance_flash;
    // On a stated screen the window is the square with the area of a 10
    // degree circle: `sqrt(pi) * tan(5 degrees)` = 0.155069618577100...
    // times the viewing distance a side, rounded down.
    assert_eq!(
        rule.area.region,
        Region::Window {
            width: 416,
            height: 416,
            stated: StatedField {
                width_per_distance: 155_069_618_577,
                height_per_distance: 155_069_618_577,
            },
            // The rectangle as high as the circle and of its area, standing
            // up and lying down.
            also_stated: &[
                StatedField {
                    width_per_distance: 137_426_871_302,
                    height_per_distance: 174_977_327_051,
                },
                StatedField {
                    width_per_distance: 174_977_327_051,
                    height_per_distance: 137_426_871_302,
                },
            ],
        }
    );
    assert_eq!(rule.area.comparison, Comparison::OrMore);
    assert_eq!(rule.area_test(), AreaTest::EachTransition);
    // A quarter of 416 x 416 pixels is 43,264.
    assert!(!rule.area.is_exceeded(43_263, 173_056));
    assert!(rule.area.is_exceeded(43_264, 173_056));
    // A window without an exact quarter: 277 x 277 pixels are 76,729, and a
    // quarter of them 19,182.25.
    assert!(!rule.area.is_exceeded(19_182, 76_729));
    assert!(rule.area.is_exceeded(19_183, 76_729));
}

#[test]
fn only_a_stated_screen_adds_fields_and_only_to_the_rule_sets_that_measure_a_window() {
    let far = Length::millimetres(711);
    let seen_from = |distance: Distance| {
        ViewingCondition::stated(Screen::millimetres(509, 286), distance)
            .expect("a screen and a distance")
    };
    let one_distance = seen_from(far.into());
    let range = seen_from(Distance::Range {
        nearest: Length::millimetres(500),
        farthest: far,
    });
    let shown_at = ViewingCondition::shown_at(640, 360).expect("a size");

    for rule_set in RULE_SETS {
        let area = rule_set.luminance_flash.area;
        let id = rule_set.id.as_str();
        let (from_one, from_a_range) = match rule_set.id {
            RuleSetId::Wcag2_3_1 => (1, 3),
            RuleSetId::Trace2024 => (2, 5),
            _ => (0, 0),
        };

        let fields = area.other_fields(one_distance);
        assert_eq!(fields.len(), from_one, "{id}");
        assert!(
            fields.iter().all(|&(_, seen_in)| seen_in == one_distance),
            "{id}"
        );

        // From the nearest distance the same fields, and every field from the farthest one.
        let fields = area.other_fields(range);
        assert_eq!(fields.len(), from_a_range, "{id}");
        let (from_nearest, from_farthest) = fields.split_at(from_one);
        assert!(
            from_nearest.iter().all(|&(_, seen_in)| seen_in == range),
            "{id}"
        );
        assert!(
            from_farthest
                .iter()
                .all(|&(_, seen_in)| seen_in == one_distance),
            "{id}"
        );

        for viewing_condition in [ViewingCondition::Default, shown_at] {
            assert!(
                area.other_fields(viewing_condition).is_empty(),
                "{id} {viewing_condition:?}"
            );
        }
    }
}

#[test]
fn the_area_limit_is_more_than_a_quarter_of_the_whole_frame() {
    for rule_set in BROADCAST.into_iter().chain([NHK_JBA_2020]) {
        assert_eq!(rule_set.luminance_flash.area_test(), AreaTest::FlashArea);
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
fn iso_merges_fast_flashes_at_65_per_second_and_the_trace_proposal_within_15_ms() {
    assert_eq!(ITU_R_BT1702_3.luminance_flash.merge_interval, None);
    assert_eq!(OFCOM_ANNEX_1.luminance_flash.merge_interval, None);
    assert_eq!(WCAG_2_3_1.luminance_flash.merge_interval, None);
    assert_eq!(NHK_JBA_2020.luminance_flash.merge_interval, None);
    assert_eq!(
        ISO_9241_391.luminance_flash.merge_interval,
        Some(Interval::fraction(1, 65))
    );
    assert_eq!(
        TRACE_2024.luminance_flash.merge_interval,
        Some(Interval::milliseconds(15))
    );
}

#[test]
fn only_frames_as_close_as_the_merge_interval_can_hold_flashes_that_merge() {
    // 1/65 s is 15 ms and 5/13 ms, 200 of these ticks, and 15 ms are 195 of them.
    let merging = |ticks: i64| {
        let at = |pts| Timestamp {
            pts,
            time_base: TimeBase::new(1, 13_000).expect("a time base"),
        };
        RULE_SETS
            .into_iter()
            .filter(|rule_set| rule_set.can_merge_flashes_of(at(-100), at(ticks - 100)))
            .map(|rule_set| rule_set.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(merging(201), [""; 0]);
    assert_eq!(merging(200), ["iso-9241-391"]);
    assert_eq!(merging(196), ["iso-9241-391"]);
    assert_eq!(merging(195), ["trace", "iso-9241-391"]);
    assert_eq!(merging(1), ["trace", "iso-9241-391"]);
}

#[test]
fn the_broadcast_rule_sets_and_nhk_jba_count_every_transition() {
    for rule_set in BROADCAST.into_iter().chain([NHK_JBA_2020]) {
        assert_eq!(rule_set.luminance_flash.admission, Admission::All);
    }
}

#[test]
fn wcag_drops_fine_balanced_patterns() {
    assert_eq!(
        WCAG_2_3_1.luminance_flash.admission,
        Admission::FinePattern(FinePatternTest {
            field_width_css_pixels: 341,
            field_width_per_distance: 174_500_000_000,
            coarse_from: VisualAngle::degrees(1, 10),
            balance_box: VisualAngle::degrees(2, 10),
            balance: BalanceLimit::share(1, 4),
        })
    );
}

#[test]
fn a_pattern_is_balanced_up_to_a_quarter_of_its_transitions() {
    let balance = BalanceLimit::share(1, 4);
    // 5 against 3: the difference of 2 is a quarter of 8.
    assert!(balance.is_balanced(5, 3));
    assert!(balance.is_balanced(3, 5));
    // 7 against 4: the difference of 3 is more than a quarter of 11.
    assert!(!balance.is_balanced(7, 4));
    assert!(!balance.is_balanced(4, 7));
    // 13 against 7: the difference of 6 is more than a quarter of 20.
    assert!(!balance.is_balanced(13, 7));
    assert!(balance.is_balanced(18, 18));
    // An area that changes in one direction is never balanced.
    assert!(!balance.is_balanced(1, 0));
    assert!(!balance.is_balanced(0, 36));
}

#[test]
fn the_trace_proposal_admits_transitions_in_step_within_20_ms() {
    assert_eq!(
        TRACE_2024.luminance_flash.admission,
        Admission::SynchronyGate(Interval::milliseconds(20))
    );
}

#[test]
fn every_transition_counts_within_66_ms_and_one_second() {
    for rule_set in RULE_SETS {
        assert_eq!(rule_set.luminance_flash.lookback, TRANSITION_LOOKBACK);
    }
    assert_eq!(TRANSITION_LOOKBACK, Interval::milliseconds(66));
    assert_eq!(TRANSITION_LOOKBACK.numerator(), 66);
    assert_eq!(TRANSITION_LOOKBACK.denominator(), 1_000);
    assert_eq!(COUNTING_WINDOW, Interval::fraction(1, 1));
}

#[test]
fn an_area_limit_can_fail_at_the_limit_itself() {
    // No rule set of today reads its area limit this way. The comparison
    // exists for the texts that say "or more".
    let area = AreaLimit {
        comparison: Comparison::OrMore,
        ..ITU_R_BT1702_3.luminance_flash.area
    };
    assert!(!area.is_exceeded(518_399, 2_073_600));
    assert!(area.is_exceeded(518_400, 2_073_600));
}

/// Whether `distance` separates two points of the diagram, each given as u'
/// and v' in units of 1/65,536.
fn separates(distance: ChromaticityDistance, one: (u16, u16), other: (u16, u16)) -> bool {
    let point = |(u, v)| Some(ExactChromaticity::from(Chromaticity { u, v }));
    distance.separates(point(one), point(other))
}

#[test]
fn a_red_failure_cites_the_clause_on_red() {
    assert_eq!(ITU_R_BT1702_3.red_flash.clause, "Annex 1, Guideline 1");
    assert_eq!(NHK_JBA_2020.red_flash.clause, "rule 1 (1)");
    assert_eq!(OFCOM_ANNEX_1.red_flash.clause, "Annex 1, paragraph 3");
    assert_eq!(ISO_9241_391.red_flash.clause, "5.2.3");
    assert_eq!(
        WCAG_2_3_1.red_flash.clause,
        "general flash and red flash thresholds"
    );
    assert_eq!(
        TRACE_2024.red_flash.clause,
        "main provision, red transitions"
    );
}

#[test]
fn a_red_transition_needs_a_distance_of_0_2_compared_as_each_text_words_it() {
    for rule_set in RULE_SETS {
        let distance = rule_set.red_flash.chromaticity_distance;
        // The Trace Center 2024 proposal writes "0.2 units or greater", the
        // others more than 0.2.
        let comparison = if rule_set.id == RuleSetId::Trace2024 {
            Comparison::OrMore
        } else {
            Comparison::MoreThan
        };
        assert_eq!(
            distance,
            ChromaticityDistance {
                numerator: 1,
                denominator: 5,
                comparison,
            },
            "{}",
            rule_set.standard
        );
        // 0.2 is 13,107.2 units, 171,798,691.84 square units. 10,572 and
        // 7,748 units are 171,798,688 square units, the largest sum of two
        // squares under it, and 9,626 and 8,896 units are 171,798,692.
        assert!(!separates(distance, (20_000, 30_000), (30_572, 37_748)));
        assert!(separates(distance, (20_000, 30_000), (29_626, 38_896)));
        // 13,107 units are 0.199997 and 13,108 units 0.200012.
        assert!(!separates(distance, (20_000, 30_000), (33_107, 30_000)));
        assert!(separates(distance, (20_000, 30_000), (33_108, 30_000)));
        assert!(!separates(distance, (20_000, 30_000), (20_000, 16_893)));
        assert!(separates(distance, (20_000, 30_000), (20_000, 16_892)));
        // 9,268 units in each direction are 13,106.9 along the diagonal, and
        // 9,269 are 13,108.3.
        assert!(!separates(distance, (20_000, 30_000), (29_268, 39_268)));
        assert!(separates(distance, (20_000, 30_000), (29_269, 39_269)));
        assert!(!separates(distance, (20_000, 30_000), (20_000, 30_000)));
    }
}

#[test]
fn the_two_comparisons_differ_at_a_distance_that_points_can_have() {
    // A quarter of the diagram is 16,384 units, which two points can be
    // apart exactly.
    let quarter = |comparison| ChromaticityDistance {
        numerator: 1,
        denominator: 4,
        comparison,
    };
    let from = (10_000, 30_000);
    let exactly = (26_384, 30_000);
    assert!(!separates(quarter(Comparison::MoreThan), from, exactly));
    assert!(separates(quarter(Comparison::OrMore), from, exactly));
    let one_unit_less = (26_383, 30_000);
    assert!(!separates(quarter(Comparison::OrMore), from, one_unit_less));
    let one_unit_more = (26_385, 30_000);
    assert!(separates(
        quarter(Comparison::MoreThan),
        from,
        one_unit_more
    ));
}

#[test]
fn black_is_far_from_every_colour() {
    for rule_set in RULE_SETS {
        let distance = rule_set.red_flash.chromaticity_distance;
        // The red primary of BT.709.
        let red = Some(ExactChromaticity::from(Chromaticity {
            u: 29_537,
            v: 34_268,
        }));
        assert!(distance.separates(None, red));
        assert!(distance.separates(red, None));
    }
}

#[test]
fn a_chromaticity_distance_holds_for_the_largest_values() {
    let distance = ITU_R_BT1702_3.red_flash.chromaticity_distance;
    assert!(separates(distance, (0, 0), (u16::MAX, u16::MAX)));
    let one = ChromaticityDistance {
        numerator: u16::MAX,
        denominator: u16::MAX,
        comparison: Comparison::OrMore,
    };
    // A distance of 1 is 65,536 units.
    assert!(!separates(one, (0, 0), (u16::MAX, 0)));
    assert!(separates(one, (0, 0), (u16::MAX, 363)));
    // PQ light of 10,000 cd/m2 makes the denominators of the fractions nearly
    // the largest any content gives, and white the largest of them. A limit over
    // 65,535 scales the comparison the most.
    let pq = Photometer::new(
        PhotometricModel::Pq,
        BitDepth::new(16).expect("16 bits"),
        Range::Full,
        Primaries::Bt2020,
    );
    let white = pq.chromaticity([u16::MAX; 3]);
    let red = pq.chromaticity([u16::MAX, 0, 0]);
    let blue = pq.chromaticity([0, 0, u16::MAX]);
    // Every red has the chromaticity of the red primary.
    let dim_red = pq.chromaticity([32_768, 0, 0]);
    let a_fifth = ChromaticityDistance {
        numerator: 13_107,
        denominator: 65_535,
        comparison: Comparison::MoreThan,
    };
    let widest = ChromaticityDistance {
        numerator: u16::MAX,
        denominator: 1,
        comparison: Comparison::OrMore,
    };
    assert!(a_fifth.separates(white, red));
    assert!(!a_fifth.separates(white, white));
    assert!(distance.separates(red, blue));
    assert!(!distance.separates(red, dim_red));
    assert!(!widest.separates(red, blue));
    assert!(widest.separates(red, None));
}

#[test]
fn every_red_rule_says_that_its_distance_rests_on_thin_evidence() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rule_set in RULE_SETS {
        let note = rule_set.red_flash.distance_evidence;
        assert_eq!(note.id, "red-distance-has-thin-evidence");
        assert!(note.summary.contains("0.2"), "{}", note.summary);
        assert!(note.summary.contains("thin evidence"), "{}", note.summary);
        assert_eq!(
            note.record,
            "docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md"
        );
        assert!(repository.join(note.record).is_file());
    }
}

/// The rule for HDR content, per rule set: ITU-R BT.1702-3 Guideline 1 has a
/// contrast rule of "more than 1/17" for bright HDR images (ADR 0052), WCAG's
/// Understanding page "1/17 or greater", the Trace proposal its own rule with
/// a reference of 200 cd/m2, and Ofcom and ISO 9241-391 no HDR rule, so they
/// take Guideline 1's (ADR 0333). The NHK/JBA reading for HDR content says
/// "more than 1/8 of the dark part", which is a contrast of more than 1/17.
#[test]
fn each_rule_set_has_an_explicit_rule_for_hdr_content() {
    let more_than = Some(MichelsonContrast {
        numerator: 1,
        denominator: 17,
        comparison: Comparison::MoreThan,
    });
    let or_more = Some(MichelsonContrast {
        numerator: 1,
        denominator: 17,
        comparison: Comparison::OrMore,
    });
    let contrast = |rule_set: RuleSet| {
        rule_set
            .luminance_flash
            .hdr_critical_difference
            .bright_state_contrast
    };
    assert_eq!(contrast(ITU_R_BT1702_3), more_than);
    assert_eq!(contrast(NHK_JBA_2020), more_than);
    assert_eq!(contrast(WCAG_2_3_1), or_more);
    assert_eq!(contrast(TRACE_2024), or_more);
    assert_eq!(contrast(OFCOM_ANNEX_1), more_than);
    assert_eq!(contrast(ISO_9241_391), more_than);
    for rule_set in RULE_SETS {
        let hdr = rule_set.luminance_flash.hdr_critical_difference;
        assert_eq!(hdr.least_change_cd_m2, 20, "{}", rule_set.standard);
        assert_eq!(
            hdr.darker_state_below_cd_m2,
            Some(160),
            "{}",
            rule_set.standard
        );
    }
}

/// Content that states a display gamma of 2.2 is SDR content.
#[test]
fn content_that_states_a_display_gamma_of_2_2_gets_the_numbers_for_sdr_content() {
    assert_eq!(Numbers::of(Transfer::Gamma22), Numbers::Sdr);
}

/// Ofcom and ISO 9241-391 list the interpretation that gives them ITU-R's
/// limit for bright HDR states, for the findings the critical difference
/// decides: luminance flashes and regular patterns, not red flashes. The
/// other rule sets state a limit of their own and do not list it.
#[test]
fn ofcom_and_iso_list_the_hdr_limit_they_take_from_itu_r() {
    let taken = |rule_set: RuleSet| {
        rule_set
            .interpretations
            .iter()
            .find(|interpretation| interpretation.id == "hdr-limits-from-itu-r")
    };
    for rule_set in [OFCOM_ANNEX_1, ISO_9241_391] {
        let interpretation = taken(rule_set).expect("the rule set lists the interpretation");
        assert_eq!(interpretation.relied_on, ReliedOn::HdrContent);
        assert_eq!(
            interpretation.applies_to,
            Findings::LUMINANCE_FLASHES.union(Findings::PATTERNS)
        );
        assert_eq!(
            interpretation.record,
            "docs/adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md"
        );
    }
    for rule_set in [ITU_R_BT1702_3, WCAG_2_3_1, TRACE_2024, NHK_JBA_2020] {
        assert_eq!(taken(rule_set), None, "{}", rule_set.standard);
    }
}

#[test]
fn the_content_picks_the_critical_difference() {
    for rule_set in RULE_SETS {
        let rule = rule_set.luminance_flash;
        for transfer in [Transfer::Srgb, Transfer::SdrVideo] {
            assert_eq!(
                rule.critical_difference_for(Numbers::of(transfer)),
                rule.critical_difference,
                "{} {transfer}",
                rule_set.standard
            );
        }
        for transfer in [Transfer::Pq, Transfer::Hlg] {
            assert_eq!(
                rule.critical_difference_for(Numbers::of(transfer)),
                rule.hdr_critical_difference,
                "{} {transfer}",
                rule_set.standard
            );
        }
    }
}

/// 160 and 180 cd/m2 are exactly 1/17 apart, the one point where ITU-R and
/// WCAG differ: ITU-R and NHK/JBA need more than 1/17, and so do Ofcom and
/// ISO 9241-391, which take ITU-R's rule (ADR 0333). WCAG and the Trace
/// proposal need 1/17 or more. One unit below 160 cd/m2 the rule of
/// 20 cd/m2 applies.
#[test]
fn bright_hdr_states_need_a_michelson_contrast_compared_as_each_text_words_it() {
    let hdr = |rule_set: RuleSet| rule_set.luminance_flash.hdr_critical_difference;
    for rule_set in [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020] {
        assert!(!hdr(rule_set).is_reached(CD_M2_160, CD_M2_180));
        assert!(hdr(rule_set).is_reached(CD_M2_160, CD_M2_180 + 1));
    }
    for rule_set in [WCAG_2_3_1, TRACE_2024] {
        assert!(hdr(rule_set).is_reached(CD_M2_160, CD_M2_180));
        assert!(!hdr(rule_set).is_reached(CD_M2_160, CD_M2_180 - 1));
    }
    for rule_set in RULE_SETS {
        assert!(hdr(rule_set).is_reached(CD_M2_160 - 1, CD_M2_180 - 1));
        assert!(!hdr(rule_set).is_reached(CD_M2_160 - 1, CD_M2_180 - 2));
    }
}

/// The NHK/JBA reading for HDR content has the level of 160 cd/m2 too. At
/// 159 cd/m2 an eighth of the darker state is less than 20 cd/m2, and a
/// change one unit below 20 cd/m2 is no transition.
#[test]
fn the_nhk_jba_reading_for_hdr_content_asks_for_20_cd_m2_up_to_160_cd_m2() {
    let hdr = NHK_JBA_2020.luminance_flash.hdr_critical_difference;
    assert!(!hdr.is_reached(CD_M2_159, CD_M2_159 + CD_M2_20 - 1));
    assert!(hdr.is_reached(CD_M2_159, CD_M2_159 + CD_M2_20));
    assert_eq!(hdr, ITU_R_BT1702_3.luminance_flash.hdr_critical_difference);
}

/// 10,000 cd/m2 is 655,360,000 units, and the comparisons hold for it.
#[test]
fn the_hdr_critical_differences_hold_at_the_pq_peak() {
    // Two luminances in the ratio 8 to 9 are exactly 1/17 apart. The
    // brighter one, 655,359,993 units, is 7 units below 10,000 cd/m2.
    let darker = 8 * 72_817_777;
    let brighter = 9 * 72_817_777;
    let hdr = |rule_set: RuleSet| rule_set.luminance_flash.hdr_critical_difference;
    assert!(!hdr(ITU_R_BT1702_3).is_reached(darker, brighter));
    assert!(hdr(WCAG_2_3_1).is_reached(darker, brighter));
    assert!(hdr(ITU_R_BT1702_3).is_reached(darker, brighter + 1));
}

#[test]
fn only_nhk_jba_has_a_relaxed_tier_and_a_rule_for_scene_changes() {
    let others = RULE_SETS
        .into_iter()
        .filter(|rule_set| rule_set.id != RuleSetId::NhkJba);
    for rule_set in others {
        assert_eq!(rule_set.relaxed_tier, None, "{}", rule_set.standard);
        assert_eq!(rule_set.scene_change, None, "{}", rule_set.standard);
    }
    assert!(NHK_JBA_2020.relaxed_tier.is_some());
    assert!(NHK_JBA_2020.scene_change.is_some());
}

#[test]
fn the_relaxed_tier_allows_five_flashes_of_40_cd_m2_for_two_seconds() {
    let tier = NHK_JBA_2020.relaxed_tier.expect("a relaxed tier");
    assert_eq!(tier.clause, "rule 1 (3)");
    assert_eq!(tier.flash_limit, 5);
    assert_eq!(tier.transition_limit(), 10);
    assert_eq!(
        tier.strength,
        StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        }
    );
    assert_eq!(tier.hdr_strength, NHK_JBA_HDR_STRENGTH);
    assert_eq!(tier.longest, Interval::fraction(2, 1));
}

#[test]
fn a_scene_change_is_more_than_40_cd_m2_on_80_percent_of_the_frame() {
    let rule = NHK_JBA_2020.scene_change.expect("a rule for scene changes");
    assert_eq!(rule.clause, "rule 2");
    assert_eq!(
        rule.strength,
        StrengthLimit {
            change_cd_m2: 40,
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        }
    );
    assert_eq!(rule.hdr_strength, NHK_JBA_HDR_STRENGTH);
    assert_eq!(rule.run_limit, 3);
    assert_eq!(rule.area.region, Region::WholeFrame);
    assert_eq!(rule.area.comparison, Comparison::OrMore);
    // 80% of 1920 x 1080 pixels are 1,658,880.
    assert!(!rule.area.is_exceeded(1_658_879, 2_073_600));
    assert!(rule.area.is_exceeded(1_658_880, 2_073_600));
    // 49 pixels have no exact 80%: 39 are below it and 40 above.
    assert!(!rule.area.is_exceeded(39, 49));
    assert!(rule.area.is_exceeded(40, 49));
}

#[test]
fn a_change_of_exactly_40_cd_m2_stays_within_a_limit_of_more_than_40() {
    let limit = NHK_JBA_2020.relaxed_tier.expect("a relaxed tier").strength;
    assert!(!limit.is_exceeded(0, CD_M2_40));
    assert!(limit.is_exceeded(0, CD_M2_40 + 1));
    assert!(!limit.is_exceeded(CD_M2_160, CD_M2_160 + CD_M2_40));
    assert!(limit.is_exceeded(CD_M2_160, CD_M2_160 + CD_M2_40 + 1));
    assert!(!limit.is_exceeded(CD_M2_40, CD_M2_40));
    assert!(limit.is_exceeded(0, u32::MAX));
}

#[test]
fn a_strength_limit_can_break_at_the_limit_itself() {
    // No rule set of today reads a strength this way. The comparison exists
    // for a text that says "or more", such as the threshold of the Trace
    // Center's set for scene changes.
    let limit = StrengthLimit {
        change_cd_m2: 40,
        comparison: Comparison::OrMore,
        bright_state_share: None,
    };
    assert!(!limit.is_exceeded(0, CD_M2_40 - 1));
    assert!(limit.is_exceeded(0, CD_M2_40));
    let with_a_share = StrengthLimit {
        comparison: Comparison::OrMore,
        ..NHK_JBA_HDR_STRENGTH
    };
    assert!(!with_a_share.is_exceeded(CD_M2_200, CD_M2_250 - 1));
    assert!(with_a_share.is_exceeded(CD_M2_200, CD_M2_250));
}

/// The NHK/JBA reading for HDR content: a strong change is more than
/// 40 cd/m2 with the darker state below 160 cd/m2, and more than 1/4 of the
/// darker state from 160 cd/m2 on.
#[test]
fn on_hdr_content_a_strong_change_is_a_share_of_a_darker_state_from_160_cd_m2_on() {
    let limit = NHK_JBA_HDR_STRENGTH;
    // Below 160 cd/m2 the limit is 40 cd/m2, also one unit below the level.
    assert!(!limit.is_exceeded(0, CD_M2_40));
    assert!(limit.is_exceeded(0, CD_M2_40 + 1));
    assert!(!limit.is_exceeded(CD_M2_160 - 1, CD_M2_160 - 1 + CD_M2_40));
    assert!(limit.is_exceeded(CD_M2_160 - 1, CD_M2_160 + CD_M2_40));
    // At 159 cd/m2 a quarter of the darker state is less than 40 cd/m2, and
    // a change of 40 cd/m2 stays within the limit.
    assert!(!limit.is_exceeded(CD_M2_159, CD_M2_159 + CD_M2_40));
    // At 160 cd/m2 a quarter of the darker state is 40 cd/m2.
    assert!(!limit.is_exceeded(CD_M2_160, CD_M2_200));
    assert!(limit.is_exceeded(CD_M2_160, CD_M2_200 + 1));
    // Four units above it a quarter is one unit more than 40 cd/m2.
    assert!(!limit.is_exceeded(CD_M2_160 + 4, CD_M2_200 + 4 + 1));
    assert!(limit.is_exceeded(CD_M2_160 + 4, CD_M2_200 + 4 + 2));
    // From 200 cd/m2 a strong change is more than 50 cd/m2.
    assert!(!limit.is_exceeded(CD_M2_200, CD_M2_250));
    assert!(limit.is_exceeded(CD_M2_200, CD_M2_250 + 1));
    // 8,000 and 10,000 cd/m2, the PQ peak, are exactly a quarter apart.
    assert!(!limit.is_exceeded(524_288_000, 655_360_000));
    assert!(limit.is_exceeded(524_287_999, 655_360_000));
    // Nothing overflows at the largest luminances the type holds.
    assert!(!limit.is_exceeded(u32::MAX, u32::MAX));
    assert!(limit.is_exceeded(CD_M2_160, u32::MAX));
}

#[test]
fn the_content_picks_the_strength_limit() {
    let tier = NHK_JBA_2020.relaxed_tier.expect("a relaxed tier");
    let scene_change = NHK_JBA_2020.scene_change.expect("a rule for scene changes");
    for transfer in [Transfer::Srgb, Transfer::SdrVideo] {
        assert_eq!(
            tier.strength_for(Numbers::of(transfer)),
            tier.strength,
            "{transfer}"
        );
        assert_eq!(
            scene_change.strength_for(Numbers::of(transfer)),
            scene_change.strength,
            "{transfer}"
        );
    }
    for transfer in [Transfer::Pq, Transfer::Hlg] {
        assert_eq!(
            tier.strength_for(Numbers::of(transfer)),
            tier.hdr_strength,
            "{transfer}"
        );
        assert_eq!(
            scene_change.strength_for(Numbers::of(transfer)),
            scene_change.hdr_strength,
            "{transfer}"
        );
    }
}

#[test]
fn each_rule_set_has_a_stable_identifier_for_the_command_line_and_reports() {
    let identifiers: Vec<&str> = RULE_SETS
        .iter()
        .map(|rule_set| rule_set.id.as_str())
        .collect();
    assert_eq!(
        identifiers,
        [
            "wcag-2-3-1",
            "trace",
            "iso-9241-391",
            "itu-r-bt1702",
            "ofcom",
            "nhk-jba",
        ]
    );
}

#[test]
fn only_the_trace_rule_set_is_a_proposal() {
    let proposals: Vec<bool> = RULE_SETS
        .iter()
        .map(|rule_set| rule_set.id.is_proposal())
        .collect();
    assert_eq!(proposals, [false, true, false, false, false, false]);
}

/// The record that gives every interpretation the class of its lenient reading.
const LENIENT_READINGS_RECORD: &str =
    "docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md";

/// The class of a lenient reading in the words of the record's table.
fn class_in_words(lenient: Lenient) -> String {
    match lenient {
        Lenient::Evaluated(_) => "evaluated exactly".to_owned(),
        Lenient::AppliedIsLenient => "applied reading is the lenient one".to_owned(),
        Lenient::NoLenientReading => "no reading to test".to_owned(),
        Lenient::NeedsASecondStage(stage) => {
            let stage = match stage {
                Stage::Photometry => "photometry",
                Stage::TransitionDetection => "transition detection",
                Stage::Counting => "count",
                Stage::WindowSearch => "window search",
                Stage::PatternCheck => "pattern check",
            };
            format!("not evaluated: needs a second {stage}")
        }
    }
}

/// The name of a rule set in the record's table.
fn short_name(id: RuleSetId) -> &'static str {
    match id {
        RuleSetId::ItuRBt1702 => "ITU-R",
        RuleSetId::OfcomAnnex1 => "Ofcom",
        RuleSetId::Wcag2_3_1 => "WCAG",
        RuleSetId::Iso9241_391 => "ISO",
        RuleSetId::Trace2024 => "Trace",
        RuleSetId::NhkJba => "NHK/JBA",
        other => panic!(
            "a rule set the record's table does not name: {}",
            other.as_str()
        ),
    }
}

/// One row of the table of interpretations in the record, cell by cell.
struct RecordRow {
    id: String,
    applied_reading: String,
    class: String,
    source: String,
    rule_sets: Vec<String>,
}

/// The rows of the table of interpretations in the record.
fn record_rows() -> Vec<RecordRow> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(LENIENT_READINGS_RECORD);
    let record = std::fs::read_to_string(path).expect("the record is readable");
    record
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split(" | ").map(str::trim).collect();
            let [id, applied_reading, _, class, source, sets] = cells[..] else {
                panic!("a row of six cells: {line}");
            };
            RecordRow {
                id: id.trim_matches('`').to_owned(),
                applied_reading: applied_reading.to_owned(),
                class: class.to_owned(),
                source: source.to_owned(),
                rule_sets: sets.split(", ").map(str::to_owned).collect(),
            }
        })
        .collect()
}

/// One row of the table: an interpretation, the class of its lenient reading, the file name
/// of its record, and the rule sets it has that class under.
type ClassRow = (String, String, String, Vec<String>);

/// Every interpretation a result of `rule_set` can list: those of the rule set and of its pattern
/// rule, and the one the analysis adds to a synchronized red failure under a rule set whose
/// leading-edge allowance has an evaluated lenient reading.
fn every_listed_interpretation(rule_set: &RuleSet) -> Vec<&'static Interpretation> {
    rule_set
        .all_interpretations()
        .chain(
            rule_set
                .leading_edges_apart()
                .map(|_| &SYNCHRONIZED_RED_PACING),
        )
        .collect()
}

/// The interpretations whose applied reading takes the stricter side where the text is silent,
/// which the summary and the HTML report name next to a fail when every failure rests on one.
/// A choice of how to measure and a reading that leaves out a rule the text states are not among
/// them, see `docs/adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md`.
#[test]
fn the_stricter_sides_are_the_readings_of_points_the_text_is_silent_on() {
    let mut ids: Vec<&str> = RULE_SETS
        .iter()
        .flat_map(|rule_set| {
            rule_set
                .all_interpretations()
                .filter(move |interpretation| rule_set.takes_the_stricter_side(interpretation))
                .map(|interpretation| interpretation.id)
        })
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(
        ids,
        [
            "a-flash-that-moves-counts",
            "an-inversion-counts-however-long-it-takes",
            "changing-tiles-count-toward-the-stationary-limit",
            "nhk-jba-pattern-numbers-from-itu-r",
            "nine-frames-are-360-ms",
            "ofcom-pacing-follows-from-the-count",
            "pacing-follows-from-the-count",
            "pattern-recommendation-is-a-failure",
            "relaxed-duration-from-the-start-of-the-second",
            "runs-in-a-half-open-second",
        ]
    );
    // seizurecheck does not evaluate the allowance on synchronized red, so no failure rests on it.
    for rule_set in RULE_SETS {
        assert!(!rule_set.takes_the_stricter_side(&SYNCHRONIZED_RED_PACING));
    }
}

#[test]
fn the_record_gives_every_interpretation_the_class_the_code_gives_it() {
    let mut from_code: Vec<ClassRow> = Vec::new();
    for rule_set in RULE_SETS {
        for interpretation in every_listed_interpretation(&rule_set) {
            let class = class_in_words(rule_set.lenient_of(interpretation));
            let record = interpretation
                .record
                .rsplit('/')
                .next()
                .expect("a path")
                .to_owned();
            let name = short_name(rule_set.id).to_owned();
            match from_code
                .iter_mut()
                .find(|(id, listed, _, _)| *id == interpretation.id && *listed == class)
            {
                Some((_, _, _, sets)) => sets.push(name),
                None => from_code.push((interpretation.id.to_owned(), class, record, vec![name])),
            }
        }
    }
    let from_record: Vec<ClassRow> = record_rows()
        .into_iter()
        .map(|row| {
            let file = row
                .source
                .split_once("](")
                .and_then(|(_, rest)| rest.strip_suffix(')'))
                .unwrap_or_else(|| panic!("a link to the record: {}", row.source))
                .to_owned();
            (row.id, row.class, file, row.rule_sets)
        })
        .collect();
    // The table names the rule sets of a row in the order the record was written in, which
    // need not be `RULE_SETS`'s, so the rows are compared as sets.
    let sorted = |mut rows: Vec<ClassRow>| {
        for (_, _, _, sets) in &mut rows {
            sets.sort();
        }
        rows.sort();
        rows
    };
    assert_eq!(
        sorted(from_record),
        sorted(from_code),
        "the table of {LENIENT_READINGS_RECORD} and the classes in the code differ. Each \
         interpretation needs a class in the code and a row per class in the table."
    );
}

/// One row of the table by its reading: an interpretation, the reading seizurecheck applies in the
/// words of the column "Applied reading", and the rule sets it has that reading under.
type ReadingRow = (String, String, Vec<String>);

#[test]
fn the_record_gives_every_interpretation_the_applied_reading_the_code_gives_it() {
    // A report names an interpretation in a sentence by these words, see
    // `docs/adr/0166-report-sentences-name-an-interpretation-by-its-reading.md`, so the table
    // is the one place they are written for a reader.
    let mut from_code: Vec<ReadingRow> = Vec::new();
    for rule_set in RULE_SETS {
        for interpretation in every_listed_interpretation(&rule_set) {
            let applied = rule_set.applied_reading_of(interpretation).to_owned();
            let name = short_name(rule_set.id).to_owned();
            match from_code
                .iter_mut()
                .find(|(id, reading, _)| *id == interpretation.id && *reading == applied)
            {
                Some((_, _, sets)) => sets.push(name),
                None => from_code.push((interpretation.id.to_owned(), applied, vec![name])),
            }
        }
    }
    let from_record: Vec<ReadingRow> = record_rows()
        .into_iter()
        .map(|row| (row.id, row.applied_reading, row.rule_sets))
        .collect();
    let sorted = |mut rows: Vec<ReadingRow>| {
        for (_, _, sets) in &mut rows {
            sets.sort();
        }
        rows.sort();
        rows
    };
    assert_eq!(
        sorted(from_record),
        sorted(from_code),
        "the table of {LENIENT_READINGS_RECORD} and the applied readings in the code differ"
    );
}

/// The page that lists every known case a pass does not cover. Every report links it.
const PASS_LIMITS_PAGE: &str = "docs/what-a-pass-does-not-cover.md";

/// The heading of the page's group of readings that can pass what another reading fails, which holds every
/// interpretation whose applied reading is the lenient one.
const LENIENT_GROUP: &str = "## Readings that can pass what another reading fails";

/// The heading of the page's group of what seizurecheck does not look for.
const NOT_LOOKED_FOR_GROUP: &str = "## What seizurecheck does not look for";

/// One row of a table on the page: its first cell, which names the case, and its cell of rule
/// sets.
struct PageRow {
    group: String,
    case: String,
    rule_sets: Vec<String>,
}

/// The rows of every table of cases on the page, with the heading of the group each one is under.
fn page_rows() -> Vec<PageRow> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(PASS_LIMITS_PAGE);
    let page = std::fs::read_to_string(path).expect("the page is readable");
    let mut group = String::new();
    let mut rows = Vec::new();
    let mut in_cases = false;
    for line in page.lines() {
        if line.starts_with("## ") {
            line.clone_into(&mut group);
        }
        if line.starts_with("| Case |") {
            in_cases = true;
        } else if !line.starts_with('|') {
            in_cases = false;
        } else if in_cases && !line.starts_with("| --- |") {
            let cells: Vec<&str> = line.trim_matches('|').split(" | ").map(str::trim).collect();
            let [case, _, _, sets, _] = cells[..] else {
                panic!("a row of five cells: {line}");
            };
            rows.push(PageRow {
                group: group.clone(),
                case: case.to_owned(),
                rule_sets: sets.split(", ").map(str::to_owned).collect(),
            });
        }
    }
    rows
}

/// The identifiers a cell names in backticks.
fn identifiers_in(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

#[test]
fn the_page_of_what_a_pass_does_not_cover_has_a_row_for_every_applied_reading_that_is_the_lenient_one()
 {
    // The class lives in the code alone: `RuleSet::lenient_of`. A reading that a change makes
    // the lenient one gets its row in that change, with the rule sets it has that class under.
    let mut from_code: Vec<(String, Vec<String>)> = Vec::new();
    for rule_set in RULE_SETS {
        for interpretation in rule_set.all_interpretations() {
            if rule_set.lenient_of(interpretation) != Lenient::AppliedIsLenient {
                continue;
            }
            let name = short_name(rule_set.id).to_owned();
            match from_code
                .iter_mut()
                .find(|(id, _)| *id == interpretation.id)
            {
                Some((_, sets)) => sets.push(name),
                None => from_code.push((interpretation.id.to_owned(), vec![name])),
            }
        }
    }
    assert!(
        !from_code.is_empty(),
        "the code classes no applied reading as the lenient one"
    );
    let rows = page_rows();
    for (id, sets) in from_code {
        let row = rows
            .iter()
            .find(|row| {
                row.group == LENIENT_GROUP && identifiers_in(&row.case).contains(&id.as_str())
            })
            .unwrap_or_else(|| {
                panic!(
                    "{PASS_LIMITS_PAGE} has no row for `{id}` under \"{LENIENT_GROUP}\", though \
                     the code says its applied reading is the lenient one"
                )
            });
        assert_eq!(
            row.rule_sets, sets,
            "the row for `{id}` on {PASS_LIMITS_PAGE} names other rule sets than the code"
        );
    }
}

#[test]
fn the_page_of_what_a_pass_does_not_cover_has_a_row_for_everything_a_report_names_as_not_checked() {
    use seizurecheck_core::analysis::{not_checked, unchecked_field_order};
    use seizurecheck_core::frame::FieldOrder::{BottomFieldFirst, TopFieldFirst};

    let rows = page_rows();
    let mut limits = not_checked(true);
    limits.push(unchecked_field_order(Some(BottomFieldFirst), TopFieldFirst).unwrap());
    limits.push(unchecked_field_order(Some(TopFieldFirst), BottomFieldFirst).unwrap());
    for item in limits {
        assert!(
            rows.iter().any(|row| row.group == NOT_LOOKED_FOR_GROUP
                && row.case.to_lowercase().contains(item.in_words())),
            "{PASS_LIMITS_PAGE} has no row for \"{}\" under \"{NOT_LOOKED_FOR_GROUP}\", \
             though a report names it as not checked",
            item.in_words()
        );
    }
}

#[test]
fn the_page_of_what_a_pass_does_not_cover_names_only_interpretations_the_code_has() {
    let known: Vec<&str> = RULE_SETS
        .iter()
        .flat_map(RuleSet::all_interpretations)
        .map(|interpretation| interpretation.id)
        .collect();
    for row in page_rows() {
        for id in identifiers_in(&row.case) {
            assert!(
                known.contains(&id),
                "{PASS_LIMITS_PAGE} names `{id}`, which is no interpretation of any rule set"
            );
        }
    }
}

const OPEN_QUESTIONS_PAGE: &str = "docs/open-questions-in-the-standards.md";

/// The one interpretation that no rule set lists: a result adds it when a run gives cause.
const ADDED_BY_A_RUN: &str = "leading-edge-spacing-on-synchronized-red";

/// The rows of the page of open questions that name an interpretation: the identifiers and the
/// rule sets of each.
fn open_question_rows() -> Vec<(Vec<String>, Vec<String>)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(OPEN_QUESTIONS_PAGE);
    let page = std::fs::read_to_string(path).expect("the page is readable");
    let mut rows = Vec::new();
    for line in page.lines().filter(|line| line.starts_with("| ")) {
        let cells: Vec<&str> = line.trim_matches('|').split(" | ").map(str::trim).collect();
        // The table of the six texts has three columns and names no interpretation.
        let [_, sets, _, reading, _, _] = cells[..] else {
            continue;
        };
        let ids = identifiers_in(reading);
        if !ids.is_empty() {
            rows.push((
                ids.into_iter().map(str::to_owned).collect(),
                sets.split(", ").map(str::to_owned).collect(),
            ));
        }
    }
    rows
}

#[test]
fn the_page_of_open_questions_has_every_interpretation_once_with_its_rule_sets() {
    let rows = open_question_rows();
    let mut on_page: Vec<&str> = rows
        .iter()
        .flat_map(|(ids, _)| ids.iter().map(String::as_str))
        .collect();
    on_page.sort_unstable();
    let mut in_code: Vec<&str> = RULE_SETS
        .iter()
        .flat_map(RuleSet::all_interpretations)
        .map(|interpretation| interpretation.id)
        .chain([ADDED_BY_A_RUN])
        .collect();
    in_code.sort_unstable();
    in_code.dedup();
    assert_eq!(
        on_page, in_code,
        "{OPEN_QUESTIONS_PAGE} names every interpretation of the code once, and no other"
    );

    for (ids, sets) in rows {
        let in_code: Vec<&str> = RULE_SETS
            .iter()
            .filter(|rule_set| {
                rule_set
                    .all_interpretations()
                    .any(|interpretation| ids.iter().any(|id| id == interpretation.id))
            })
            .map(|rule_set| short_name(rule_set.id))
            .collect();
        assert_eq!(
            sets, in_code,
            "the row with {ids:?} on {OPEN_QUESTIONS_PAGE} names other rule sets than the code"
        );
    }
}
