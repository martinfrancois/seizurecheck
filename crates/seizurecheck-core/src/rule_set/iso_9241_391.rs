//! ISO 9241-391:2016: luminance and red flashes and regular patterns on SDR,
//! PQ and HLG content.
//!
//! The limits come from the published text, first edition of 1 February 2016,
//! restated here in our own words and never quoted, see
//! `docs/adr/0351-the-iso-rule-set-follows-the-published-2016-text.md`. The text
//! has no HDR rule; the HDR limits are those of ITU-R BT.1702-3, see
//! `docs/adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md`.

use super::interpretation::{
    A_CHECKERBOARD_HAS_CROSSING_CHAINS, A_FLASH_THAT_MOVES_COUNTS,
    A_FLIP_THAT_KEEPS_BOTH_STRIPE_ENDS_IS_DEEP, A_SHORT_ABSENCE_MAKES_A_FLASHING_PATTERN,
    A_STRIPE_THE_FRAME_EDGE_CUTS_COUNTS,
    A_TILE_IS_CHANGING_WHEN_THE_EDGES_OF_ITS_NEIGHBOURHOOD_TURN,
    A_TILE_WHOSE_STRIPES_MOVE_TO_AND_FRO_IS_CHANGING,
    AN_EDGE_TILE_COUNTS_TOWARD_THE_PATTERN_NEXT_TO_IT, AN_END_TILE_IS_JUDGED_WITH_THE_TILE_AHEAD,
    ANY_STRIPES_COUNT, BOUNDED_FLAT_STRIPE_TURNS, CHANGING_TILES_COUNT_TOWARD_THE_STATIONARY_LIMIT,
    CLEARLY_DISCERNIBLE_IS_DIFFERENCE_AND_BAND, EVERY_EDGE_NEEDS_THE_CRITICAL_DIFFERENCE,
    FOUR_RULE_SETS_JUDGE_PATTERNS, HELD_DOT_RECTANGLE, HELD_TEXTURED_STRIPES,
    MOTION_CLASSES_FROM_POLARITY_FLIPS, NO_KIND_OF_PICTURE_IS_EXEMPT,
    PATTERN_AREA_IS_ONE_CONNECTED_PATTERN, PATTERN_BAND_0_41_TO_18_5_CYCLES_PER_DEGREE,
    PATTERN_BAND_ENDS_WIDENED, PATTERN_BAND_OVER_A_RANGE_OF_DISTANCES,
    PATTERN_COARSE_END_ON_A_16_9_SCREEN, PATTERN_DEFAULT_VIEWING_DISTANCE,
    PATTERN_DISTANCE_AT_A_SIZE_SHOWN_AT, PATTERN_RECOMMENDATION_IS_A_FAILURE,
    PATTERNS_ARE_CHAINS_OF_EDGES, PATTERNS_ARE_ONE_WHEN_TILES_TOUCH, PERIODS_MAY_DIFFER_BY_3_8,
    STRIPES_CONTINUE_ON_THE_NEXT_LINE, STRIPES_DIFFER_BY_THE_FLASH_CRITICAL_DIFFERENCE,
};
use super::interpretation::{
    FAST_FLASHES_MERGE, FLASH_AREA_IS_COUNTED_PER_PIXEL, GAMMA_2_2_CONTENT_ON_THE_OFCOM_TABLE,
    GAMMA_2_8_CONTENT_ON_THE_OFCOM_TABLE, HDR_LIMITS_FROM_ITU_R, HLG_ON_A_1000_CD_M2_DISPLAY,
    MOTION_COUNTS_AS_FLASHING, PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA,
    PQ_AT_ITS_ABSOLUTE_LUMINANCE, RED_AGAINST_BLACK_COUNTS, RED_DISTANCE_HAS_THIN_EVIDENCE,
    RED_ON_LINEAR_LIGHT_COUNTED_APART, RED_SHARE_IN_BT709_PRIMARIES,
    RED_TRANSITIONS_RUN_BETWEEN_TURNING_POINTS, RUNS_IN_A_HALF_OPEN_SECOND,
    SDR_VIDEO_ON_THE_OFCOM_TABLE, SRGB_CONTENT_ON_A_200_CD_M2_SCREEN, THE_WHOLE_FRAME_IS_ANALYSED,
    TRANSITIONS_WITHIN_66_MS_OR_BETWEEN_TURNING_POINTS,
};
use super::{
    Admission, AreaLimit, ChromaticityDistance, Comparison, CriticalDifference, ExtendedFlashing,
    FlashRule, Interval, PATTERN_TIME_ON_SCREEN, PatternRule, RedFlashRule, Region, RuleSet,
    RuleSetId, TRANSITION_LOOKBACK, itu_r_bt1702,
};
use crate::photometry::SdrVideoDisplay;

/// 5.2.1 a): opposing changes in luminance of at least 20 cd/m2.
const LEAST_CHANGE_CD_M2: u32 = 20;

/// 5.2.1 a): the darker image is below 160 cd/m2.
const DARKER_STATE_BELOW_CD_M2: u32 = 160;

/// 5.2.1 a): the two numbers above. The text has no rule for a darker image
/// at 160 cd/m2 or above.
const CRITICAL_DIFFERENCE: CriticalDifference = CriticalDifference {
    least_change_cd_m2: LEAST_CHANGE_CD_M2,
    darker_state_below_cd_m2: Some(DARKER_STATE_BELOW_CD_M2),
    bright_state_contrast: None,
};

/// 5.2.1 c): more than 3 flashes in any one second.
const FLASH_LIMIT: u32 = 3;

/// 5.2.1 c): and fewer than 65 flashes in that second.
/// ADR 0456 checks this count independently of the merge in ADR 0047.
const FASTEST_COUNTED_FLASHES_PER_SECOND: u32 = 65;

/// First transition count outside the ISO rule set's plain count in a rolling second.
pub(crate) const ISO_UNCOUNTED_RUNS: u32 = 2 * FASTEST_COUNTED_FLASHES_PER_SECOND;

/// 5.2.1 b): the flashes together cover more than one quarter of the screen.
const AREA_LIMIT: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 1,
    denominator: 4,
    comparison: Comparison::MoreThan,
};

/// 5.2.3 a): a red flash changes between a saturated red and a colour more
/// than 0.2 away on the CIE 1976 UCS diagram. The rule sets
/// whose texts give no number for red use this constant.
pub(super) const RED_CHROMATICITY_DISTANCE: ChromaticityDistance = ChromaticityDistance {
    numerator: 1,
    denominator: 5,
    comparison: Comparison::MoreThan,
};

/// 5.3 b): a stationary pattern counts with more than 8 pairs of stripes, so from 9 pairs.
const STATIONARY_PATTERN_PAIRS: u8 = 9;

/// 5.3 b): a pattern that changes counts with more than 5 pairs, so from 6.
const CHANGING_PATTERN_PAIRS: u8 = 6;

/// 5.3 b): a stationary pattern covers more than 40% of the screen.
const STATIONARY_PATTERN_AREA: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 2,
    denominator: 5,
    comparison: Comparison::MoreThan,
};

/// 5.3 b): a changing pattern covers more than 25% of the screen.
const CHANGING_PATTERN_AREA: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 1,
    denominator: 4,
    comparison: Comparison::MoreThan,
};

/// ISO 9241-391:2016.
pub const ISO_9241_391: RuleSet = RuleSet {
    id: RuleSetId::Iso9241_391,
    standard: "ISO 9241-391:2016",
    short_name: "ISO 9241-391:2016",
    edition: "first edition of 1 February 2016",
    analysis_version: 11,
    // Annex F, informative, gives the relation between signal voltage and
    // screen luminance as the same 31-row table as Ofcom's voltage table.
    sdr_video_display: SdrVideoDisplay::OfcomTable,
    // The text sets no level of light for its numbers for HDR content.
    hdr_numbers_above_cd_m2: None,
    luminance_flash: FlashRule {
        bound_concurrent_area: false,
        clause: "5.2.1",
        critical_difference: CRITICAL_DIFFERENCE,
        // The text has no rule for HDR content and ends at a screen of
        // 200 cd/m2. Without the contrast rule no change between two states
        // of 160 cd/m2 or more would count, however large, see
        // `docs/adr/0333-ofcom-and-iso-take-the-hdr-flash-limits-of-itu-r-bt1702.md`.
        hdr_critical_difference: CriticalDifference {
            bright_state_contrast: Some(itu_r_bt1702::HDR_BRIGHT_STATE_CONTRAST),
            ..CRITICAL_DIFFERENCE
        },
        lookback: TRANSITION_LOOKBACK,
        // The text names no time for a transition, see
        // docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md.
        luminance_transition: super::LuminanceTransition::Either,
        flash_limit: FLASH_LIMIT,
        merge_interval: Some(Interval::fraction(1, FASTEST_COUNTED_FLASHES_PER_SECOND)),
        admission: Admission::All,
        area: AREA_LIMIT,
    },
    red_flash: RedFlashRule {
        // Nor for a red transition: gradual red changes count as WCAG counts
        // them, but per pixel, see ADR 0325.
        single_channel_extrema: true,
        red_share_extrema: true,
        clause: "5.2.3",
        chromaticity_distance: RED_CHROMATICITY_DISTANCE,
        distance_evidence: RED_DISTANCE_HAS_THIN_EVIDENCE,
    },
    // The text has no tier above the flash limit and no rule for scene
    // changes.
    relaxed_tier: None,
    scene_change: None,
    pattern: Some(PatternRule {
        clause: "5.3",
        recommendation: true,
        stationary_pairs: STATIONARY_PATTERN_PAIRS,
        changing_pairs: CHANGING_PATTERN_PAIRS,
        stationary_area: STATIONARY_PATTERN_AREA,
        changing_area: CHANGING_PATTERN_AREA,
        // 5.3 d) states the time: 0.5 s or longer.
        time_on_screen: PATTERN_TIME_ON_SCREEN,
        text_states_time: true,
        // Note 1 to 5.3: a pattern that flows smoothly in one direction is not harmful.
        flowing_exempt: true,
        // Note 2 to 5.3: checkerboards are not counted.
        checkerboards_exempt: true,
        // 5.3 b) states its stripe pairs and areas.
        limits_in_the_rule: true,
        interpretations: &[
            FOUR_RULE_SETS_JUDGE_PATTERNS,
            PATTERN_RECOMMENDATION_IS_A_FAILURE,
            STRIPES_DIFFER_BY_THE_FLASH_CRITICAL_DIFFERENCE,
            EVERY_EDGE_NEEDS_THE_CRITICAL_DIFFERENCE,
            CLEARLY_DISCERNIBLE_IS_DIFFERENCE_AND_BAND,
            PATTERN_BAND_0_41_TO_18_5_CYCLES_PER_DEGREE,
            PATTERN_DEFAULT_VIEWING_DISTANCE,
            PATTERN_DISTANCE_AT_A_SIZE_SHOWN_AT,
            PATTERN_COARSE_END_ON_A_16_9_SCREEN,
            PATTERN_BAND_OVER_A_RANGE_OF_DISTANCES,
            PATTERN_BAND_ENDS_WIDENED,
            PATTERNS_ARE_CHAINS_OF_EDGES,
            PERIODS_MAY_DIFFER_BY_3_8,
            ANY_STRIPES_COUNT,
            STRIPES_CONTINUE_ON_THE_NEXT_LINE,
            A_STRIPE_THE_FRAME_EDGE_CUTS_COUNTS,
            NO_KIND_OF_PICTURE_IS_EXEMPT,
            A_CHECKERBOARD_HAS_CROSSING_CHAINS,
            A_SHORT_ABSENCE_MAKES_A_FLASHING_PATTERN,
            PATTERN_AREA_IS_ONE_CONNECTED_PATTERN,
            PATTERNS_ARE_ONE_WHEN_TILES_TOUCH,
            MOTION_CLASSES_FROM_POLARITY_FLIPS,
            CHANGING_TILES_COUNT_TOWARD_THE_STATIONARY_LIMIT,
            AN_EDGE_TILE_COUNTS_TOWARD_THE_PATTERN_NEXT_TO_IT,
            A_FLIP_THAT_KEEPS_BOTH_STRIPE_ENDS_IS_DEEP,
            AN_END_TILE_IS_JUDGED_WITH_THE_TILE_AHEAD,
            A_TILE_WHOSE_STRIPES_MOVE_TO_AND_FRO_IS_CHANGING,
            A_TILE_IS_CHANGING_WHEN_THE_EDGES_OF_ITS_NEIGHBOURHOOD_TURN,
            BOUNDED_FLAT_STRIPE_TURNS,
            HELD_TEXTURED_STRIPES,
            HELD_DOT_RECTANGLE,
        ],
    }),
    extended_flashing: Some(ExtendedFlashing::of_clause("5.2.4")),
    interpretations: &[
        SRGB_CONTENT_ON_A_200_CD_M2_SCREEN,
        SDR_VIDEO_ON_THE_OFCOM_TABLE,
        GAMMA_2_2_CONTENT_ON_THE_OFCOM_TABLE,
        GAMMA_2_8_CONTENT_ON_THE_OFCOM_TABLE,
        PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA,
        PQ_AT_ITS_ABSOLUTE_LUMINANCE,
        HLG_ON_A_1000_CD_M2_DISPLAY,
        HDR_LIMITS_FROM_ITU_R,
        TRANSITIONS_WITHIN_66_MS_OR_BETWEEN_TURNING_POINTS,
        RED_TRANSITIONS_RUN_BETWEEN_TURNING_POINTS,
        RUNS_IN_A_HALF_OPEN_SECOND,
        FAST_FLASHES_MERGE,
        FLASH_AREA_IS_COUNTED_PER_PIXEL,
        MOTION_COUNTS_AS_FLASHING,
        A_FLASH_THAT_MOVES_COUNTS,
        THE_WHOLE_FRAME_IS_ANALYSED,
        RED_ON_LINEAR_LIGHT_COUNTED_APART,
        RED_SHARE_IN_BT709_PRIMARIES,
        RED_AGAINST_BLACK_COUNTS,
    ],
};

#[cfg(test)]
mod tests {
    use super::ISO_9241_391;
    use crate::rule_set::interpretation::{
        A_PATTERN_COUNTS_AFTER_HALF_A_SECOND, CHECKERBOARDS_ARE_NOT_COUNTED,
        PATTERN_INTERPRETATIONS, PATTERN_RECOMMENDATION_IS_A_FAILURE,
    };

    #[test]
    fn iso_lists_the_shared_pattern_interpretations_with_the_recommendation() {
        // A pattern interpretation added to the shared list fails this until ISO lists it too,
        // or the text states it.
        let stated = [
            A_PATTERN_COUNTS_AFTER_HALF_A_SECOND,
            CHECKERBOARDS_ARE_NOT_COUNTED,
        ];
        let rule = ISO_9241_391.pattern.expect("ISO has a pattern rule");
        // The recommendation follows the first of the shared list, which says who judges patterns.
        let mut expected = vec![
            PATTERN_INTERPRETATIONS[0],
            PATTERN_RECOMMENDATION_IS_A_FAILURE,
        ];
        expected.extend(
            PATTERN_INTERPRETATIONS[1..]
                .iter()
                .filter(|interpretation| !stated.contains(interpretation))
                .copied(),
        );
        assert_eq!(rule.interpretations, expected);
    }
}
