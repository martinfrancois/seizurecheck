//! The NHK/JBA guideline on animation and similar visual techniques, as
//! revised on 1 April 2020: luminance flashes, red flashes, scene changes and
//! regular patterns on SDR content, and on PQ and HLG content by its reading
//! for HDR content.
//!
//! The guideline is short and leaves much to its reader. What seizurecheck reads
//! into it is decided in
//! `docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md`,
//! and `docs/standards/nhk-jba-2020.md` restates the text clause by clause.
//! Rule 3 on regular patterns gives no numbers, so its limits are those of
//! ITU-R BT.1702-3, see
//! `docs/adr/0093-four-rule-sets-judge-regular-patterns-with-itu-r-numbers-for-nhk-jba.md`.

use super::interpretation::{
    A_CHECKERBOARD_HAS_CROSSING_CHAINS, A_FLASH_THAT_MOVES_COUNTS,
    A_FLIP_THAT_KEEPS_BOTH_STRIPE_ENDS_IS_DEEP, A_PATTERN_COUNTS_AFTER_HALF_A_SECOND,
    A_SHORT_ABSENCE_MAKES_A_FLASHING_PATTERN, A_STRIPE_THE_FRAME_EDGE_CUTS_COUNTS,
    A_TILE_IS_CHANGING_WHEN_THE_EDGES_OF_ITS_NEIGHBOURHOOD_TURN,
    A_TILE_WHOSE_STRIPES_MOVE_TO_AND_FRO_IS_CHANGING,
    AN_EDGE_TILE_COUNTS_TOWARD_THE_PATTERN_NEXT_TO_IT, AN_END_TILE_IS_JUDGED_WITH_THE_TILE_AHEAD,
    AN_INVERSION_COUNTS_HOWEVER_LONG_IT_TAKES, ANY_STRIPES_COUNT, BOUNDED_FLAT_STRIPE_TURNS,
    CHANGING_TILES_COUNT_TOWARD_THE_STATIONARY_LIMIT, CHECKERBOARDS_ARE_NOT_COUNTED,
    CLEARLY_DISCERNIBLE_IS_DIFFERENCE_AND_BAND, EVERY_EDGE_NEEDS_THE_CRITICAL_DIFFERENCE,
    FLASH_AREA_IS_COUNTED_PER_PIXEL, FOUR_RULE_SETS_JUDGE_PATTERNS,
    GAMMA_2_2_CONTENT_ON_A_GAMMA_2_2_DISPLAY, GAMMA_2_8_CONTENT_ON_A_GAMMA_2_8_DISPLAY,
    HDR_READING_FOR_PQ_AND_HLG_CONTENT, HELD_DOT_RECTANGLE, HELD_TEXTURED_STRIPES,
    HLG_ON_A_1000_CD_M2_DISPLAY, MOTION_CLASSES_FROM_POLARITY_FLIPS, MOTION_COUNTS_AS_FLASHING,
    NHK_JBA_PATTERN_NUMBERS_FROM_ITU_R, NO_KIND_OF_PICTURE_IS_EXEMPT,
    PATTERN_AREA_IS_ONE_CONNECTED_PATTERN, PATTERN_BAND_0_41_TO_18_5_CYCLES_PER_DEGREE,
    PATTERN_BAND_ENDS_WIDENED, PATTERN_BAND_OVER_A_RANGE_OF_DISTANCES,
    PATTERN_COARSE_END_ON_A_16_9_SCREEN, PATTERN_DEFAULT_VIEWING_DISTANCE,
    PATTERN_DISTANCE_AT_A_SIZE_SHOWN_AT, PATTERNS_ARE_CHAINS_OF_EDGES,
    PATTERNS_ARE_ONE_WHEN_TILES_TOUCH, PERCENTAGES_ARE_SHARES_OF_THE_SDR_PEAK,
    PERIODS_MAY_DIFFER_BY_3_8, PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA,
    PQ_AT_ITS_ABSOLUTE_LUMINANCE, RED_AGAINST_BLACK_COUNTS, RED_DISTANCE_HAS_THIN_EVIDENCE,
    RED_FLASH_BY_THE_ISO_DEFINITION, RED_HAS_NO_RELAXED_TIER, RED_ON_LINEAR_LIGHT_COUNTED_APART,
    RED_SHARE_IN_BT709_PRIMARIES, RED_TRANSITIONS_RUN_BETWEEN_TURNING_POINTS,
    RELAXED_DURATION_FROM_THE_START_OF_THE_SECOND, RELAXED_TIER_ABOVE_THREE_FLASHES,
    RUNS_IN_A_HALF_OPEN_SECOND, SCENE_CHANGE_ON_MOST_OF_THE_FRAME, SCENE_CHANGE_WITHIN_66_MS,
    SDR_VIDEO_ON_A_BT1886_DISPLAY, SRGB_CONTENT_ON_A_200_CD_M2_SCREEN,
    STRIPES_CONTINUE_ON_THE_NEXT_LINE, STRIPES_DIFFER_BY_THE_FLASH_CRITICAL_DIFFERENCE,
    THE_WHOLE_FRAME_IS_ANALYSED, TRANSITIONS_WITHIN_66_MS_OR_BETWEEN_TURNING_POINTS,
};
use super::{
    Admission, AreaLimit, ChromaticityDistance, Comparison, CriticalDifference, FlashRule,
    Interval, MichelsonContrast, PATTERN_TIME_ON_SCREEN, PatternRule, RedFlashRule, Region,
    RelaxedTier, RuleSet, RuleSetId, SceneChangeRule, ShareOfTheDarkerState, StrengthLimit,
    TRANSITION_LOOKBACK, iso_9241_391, itu_r_bt1702,
};
use crate::photometry::SdrVideoDisplay;

/// Note 1: for measurement, the nominal peak level of an SDR signal is
/// assumed to be shown at 200 cd/m2.
const SDR_PEAK_CD_M2: u32 = 200;

/// Rule 1 (2): flashing is judged from a luminance change of 10 percent or
/// more.
const FLASH_CHANGE_PERCENT: u32 = 10;

/// Rule 1 (3): above the criterion of (2), the luminance change is kept to
/// 20 percent or less.
const RELAXED_CHANGE_PERCENT: u32 = 20;

/// Rule 2: an abrupt scene change is one whose luminance change exceeds
/// 20 percent.
const SCENE_CHANGE_PERCENT: u32 = 20;

/// A percentage of the guideline in cd/m2. The text does not say what its
/// percentages are shares of. Its own reading for HDR content puts 20 cd/m2
/// where the SDR text says 10 percent and 40 cd/m2 where it says 20 percent,
/// which are those shares of the peak of note 1.
const fn share_of_the_sdr_peak(percent: u32) -> u32 {
    SDR_PEAK_CD_M2 * percent / 100
}

/// The reading for HDR content: the limits in cd/m2 hold while the dark part
/// of the flash is below this level, and shares of the dark part take their
/// place from it on.
const HDR_DARKER_STATE_BELOW_CD_M2: u32 = 160;

/// The reading for HDR content, rule 1 (2): a change of 20 cd/m2 or more
/// with the dark part below 160 cd/m2.
const HDR_FLASH_CHANGE_CD_M2: u32 = 20;

/// The reading for HDR content, rule 1 (2): with the dark part at 160 cd/m2
/// or more, a change of more than 1/8 of the dark part. That is a Michelson
/// contrast of more than 1/17: `8 * (brighter - darker) > darker` and
/// `17 * (brighter - darker) > brighter + darker` both come to
/// `8 * brighter > 9 * darker`. Stated as the contrast, the limit equals the
/// one of ITU-R BT.1702-3 and shares its detection.
const HDR_BRIGHT_STATE_CONTRAST: MichelsonContrast = MichelsonContrast {
    numerator: 1,
    denominator: 17,
    comparison: Comparison::MoreThan,
};

/// The reading for HDR content, rule 1 (3) and rule 2: 40 cd/m2 with the
/// dark part below 160 cd/m2.
const HDR_STRONG_CHANGE_CD_M2: u32 = 40;

/// The reading for HDR content, rule 1 (3) and rule 2: 1/4 of the dark part
/// when that is 160 cd/m2 or more.
const HDR_STRONG_CHANGE_SHARE: ShareOfTheDarkerState = ShareOfTheDarkerState {
    darker_state_from_cd_m2: HDR_DARKER_STATE_BELOW_CD_M2,
    numerator: 1,
    denominator: 4,
};

/// Rule 1: flashing more than 3 times per second is to be avoided.
const FLASH_LIMIT: u32 = 3;

/// Rule 1 (2): the area that flashes at the same time exceeds one quarter of
/// the screen.
const AREA_LIMIT: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 1,
    denominator: 4,
    comparison: Comparison::MoreThan,
};

/// Rule 1 (3): above the criterion of (2), at most 5 flashes per second.
const RELAXED_FLASH_LIMIT: u32 = 5;

/// Rule 1 (3): above the criterion of (2), never for more than 2 seconds in
/// a row.
const RELAXED_LONGEST: Interval = Interval::fraction(2, 1);

/// Rule 2: inversions and abrupt scene changes no more than 3 times per
/// second.
const SCENE_CHANGE_LIMIT: u32 = 3;

/// How much of the frame a scene change involves. The guideline gives no
/// number. 80% is the published reading of Harding FPA's mode for Japan, see
/// `docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md`.
const SCENE_CHANGE_AREA: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 80,
    denominator: 100,
    comparison: Comparison::OrMore,
};

/// Rule 1 (1): flashing of "vivid red" is to be treated with particular care.
/// The text gives no number, so the distance is the constant of ISO 9241-391
/// itself, see
/// `docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md`.
const RED_CHROMATICITY_DISTANCE: ChromaticityDistance = iso_9241_391::RED_CHROMATICITY_DISTANCE;

/// The NHK/JBA guideline, revision of 1 April 2020.
pub const NHK_JBA_2020: RuleSet = RuleSet {
    id: RuleSetId::NhkJba,
    standard: "NHK/JBA guideline",
    short_name: "NHK/JBA 2020",
    edition: "revision of 1 April 2020",
    analysis_version: 10,
    // Note 1 sets the nominal peaks of ITU-R BT.1702, whose Annex 2 gives
    // SDR screen luminance through BT.1886.
    sdr_video_display: SdrVideoDisplay::Bt1886,
    // Rules 1 (2) and (3) give their reading for HDR content for HDR video
    // with bright regions above 200 cd/m2, the peak of an SDR signal in note
    // 1. A file that never goes above it gets the numbers for SDR content, see
    // docs/adr/0211-nhk-jba-holds-pq-and-hlg-content-up-to-200-cd-m2-to-the-sdr-numbers.md
    hdr_numbers_above_cd_m2: Some(SDR_PEAK_CD_M2),
    luminance_flash: FlashRule {
        bound_concurrent_area: false,
        clause: "rule 1 (2)",
        critical_difference: CriticalDifference {
            least_change_cd_m2: share_of_the_sdr_peak(FLASH_CHANGE_PERCENT),
            // The SDR text names no level for the darker state. Only the
            // reading for HDR content has one.
            darker_state_below_cd_m2: None,
            // Without a level, no darker state is at or above it.
            bright_state_contrast: None,
        },
        hdr_critical_difference: CriticalDifference {
            least_change_cd_m2: HDR_FLASH_CHANGE_CD_M2,
            darker_state_below_cd_m2: Some(HDR_DARKER_STATE_BELOW_CD_M2),
            bright_state_contrast: Some(HDR_BRIGHT_STATE_CONTRAST),
        },
        lookback: TRANSITION_LOOKBACK,
        // The text names no time for a transition, see
        // docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md.
        luminance_transition: super::LuminanceTransition::Either,
        flash_limit: FLASH_LIMIT,
        // The text has no upper limit on the flash rate.
        merge_interval: None,
        admission: Admission::All,
        area: AREA_LIMIT,
    },
    red_flash: RedFlashRule {
        // Nor for a red transition: gradual red changes count as WCAG counts
        // them, but per pixel, see ADR 0325.
        single_channel_extrema: true,
        red_share_extrema: true,
        clause: "rule 1 (1)",
        chromaticity_distance: RED_CHROMATICITY_DISTANCE,
        distance_evidence: RED_DISTANCE_HAS_THIN_EVIDENCE,
    },
    relaxed_tier: Some(RelaxedTier {
        clause: "rule 1 (3)",
        flash_limit: RELAXED_FLASH_LIMIT,
        strength: StrengthLimit {
            change_cd_m2: share_of_the_sdr_peak(RELAXED_CHANGE_PERCENT),
            // "20 percent or less" is kept, so more than that breaks it.
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        },
        hdr_strength: StrengthLimit {
            change_cd_m2: HDR_STRONG_CHANGE_CD_M2,
            // "40 cd/m2 or less" and "1/4 of the dark part or less" are kept.
            comparison: Comparison::MoreThan,
            bright_state_share: Some(HDR_STRONG_CHANGE_SHARE),
        },
        longest: RELAXED_LONGEST,
    }),
    scene_change: Some(SceneChangeRule {
        clause: "rule 2",
        strength: StrengthLimit {
            change_cd_m2: share_of_the_sdr_peak(SCENE_CHANGE_PERCENT),
            // The rule names changes that exceed 20 percent.
            comparison: Comparison::MoreThan,
            bright_state_share: None,
        },
        hdr_strength: StrengthLimit {
            change_cd_m2: HDR_STRONG_CHANGE_CD_M2,
            // The reading names changes that exceed either limit.
            comparison: Comparison::MoreThan,
            bright_state_share: Some(HDR_STRONG_CHANGE_SHARE),
        },
        area: SCENE_CHANGE_AREA,
        run_limit: SCENE_CHANGE_LIMIT,
        // A scene change is a cut, and the flash rule's turning points are
        // a reading of what a flash is, so its changes keep the 66 ms, see
        // docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md.
        luminance_transition: super::LuminanceTransition::WithinLookback,
        // The rule asks for an abrupt change of a scene change and not of an
        // inversion, see docs/adr/0530-an-inversion-counts-however-long-it-takes.md.
        slow_inversions: true,
    }),
    // Rule 3 asks that regular patterns not take up most of the screen and
    // gives no numbers. Every number is ITU-R's, by step 1a.
    pattern: Some(PatternRule {
        clause: "rule 3, with the numbers of ITU-R BT.1702-3",
        recommendation: false,
        stationary_pairs: itu_r_bt1702::PATTERN_PAIRS,
        changing_pairs: itu_r_bt1702::PATTERN_PAIRS,
        stationary_area: itu_r_bt1702::STATIONARY_PATTERN_AREA,
        changing_area: itu_r_bt1702::CHANGING_PATTERN_AREA,
        time_on_screen: PATTERN_TIME_ON_SCREEN,
        text_states_time: false,
        // ITU-R exempts a pattern that flows smoothly in one direction.
        flowing_exempt: true,
        // The text is silent on checkerboards; ISO's note decides by step 1a.
        checkerboards_exempt: true,
        // Rule 3 gives no number, and ITU-R's apply by step 1a.
        limits_in_the_rule: false,
        interpretations: &[
            FOUR_RULE_SETS_JUDGE_PATTERNS,
            NHK_JBA_PATTERN_NUMBERS_FROM_ITU_R,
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
            CHECKERBOARDS_ARE_NOT_COUNTED,
            A_CHECKERBOARD_HAS_CROSSING_CHAINS,
            A_PATTERN_COUNTS_AFTER_HALF_A_SECOND,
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
    // The text does not name flashing that lasts longer than five seconds.
    extended_flashing: None,
    interpretations: &[
        SRGB_CONTENT_ON_A_200_CD_M2_SCREEN,
        SDR_VIDEO_ON_A_BT1886_DISPLAY,
        GAMMA_2_2_CONTENT_ON_A_GAMMA_2_2_DISPLAY,
        GAMMA_2_8_CONTENT_ON_A_GAMMA_2_8_DISPLAY,
        PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA,
        PQ_AT_ITS_ABSOLUTE_LUMINANCE,
        HLG_ON_A_1000_CD_M2_DISPLAY,
        PERCENTAGES_ARE_SHARES_OF_THE_SDR_PEAK,
        HDR_READING_FOR_PQ_AND_HLG_CONTENT,
        TRANSITIONS_WITHIN_66_MS_OR_BETWEEN_TURNING_POINTS,
        RED_TRANSITIONS_RUN_BETWEEN_TURNING_POINTS,
        SCENE_CHANGE_WITHIN_66_MS,
        AN_INVERSION_COUNTS_HOWEVER_LONG_IT_TAKES,
        RUNS_IN_A_HALF_OPEN_SECOND,
        FLASH_AREA_IS_COUNTED_PER_PIXEL,
        MOTION_COUNTS_AS_FLASHING,
        A_FLASH_THAT_MOVES_COUNTS,
        THE_WHOLE_FRAME_IS_ANALYSED,
        RELAXED_TIER_ABOVE_THREE_FLASHES,
        RELAXED_DURATION_FROM_THE_START_OF_THE_SECOND,
        SCENE_CHANGE_ON_MOST_OF_THE_FRAME,
        RED_FLASH_BY_THE_ISO_DEFINITION,
        RED_HAS_NO_RELAXED_TIER,
        RED_ON_LINEAR_LIGHT_COUNTED_APART,
        RED_SHARE_IN_BT709_PRIMARIES,
        RED_AGAINST_BLACK_COUNTS,
    ],
};

#[cfg(test)]
mod tests {
    use super::NHK_JBA_2020;
    use crate::rule_set::interpretation::{
        NHK_JBA_PATTERN_NUMBERS_FROM_ITU_R, PATTERN_INTERPRETATIONS,
    };

    #[test]
    fn nhk_jba_lists_the_shared_pattern_interpretations_with_the_numbers_of_itu_r() {
        // A pattern interpretation added to the shared list fails this until NHK/JBA lists it
        // too.
        let rule = NHK_JBA_2020.pattern.expect("NHK/JBA has a pattern rule");
        // The numbers follow the first of the shared list, which says who judges patterns.
        let mut expected = vec![
            PATTERN_INTERPRETATIONS[0],
            NHK_JBA_PATTERN_NUMBERS_FROM_ITU_R,
        ];
        expected.extend_from_slice(&PATTERN_INTERPRETATIONS[1..]);
        assert_eq!(rule.interpretations, expected);
    }
}
