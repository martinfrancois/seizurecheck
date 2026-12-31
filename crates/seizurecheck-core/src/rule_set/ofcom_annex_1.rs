//! Ofcom Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017),
//! luminance and red flashes on SDR, PQ and HLG content.

use super::interpretation::PATTERN_INTERPRETATIONS;
use super::interpretation::{
    A_FLASH_THAT_MOVES_COUNTS, FLASH_AREA_IS_COUNTED_PER_PIXEL,
    GAMMA_2_2_CONTENT_ON_THE_OFCOM_TABLE, GAMMA_2_8_CONTENT_ON_THE_OFCOM_TABLE,
    HDR_LIMITS_FROM_ITU_R, HLG_ON_A_1000_CD_M2_DISPLAY, MOTION_COUNTS_AS_FLASHING,
    NINE_FRAMES_ARE_360_MS, OFCOM_PACING_FOLLOWS_FROM_THE_COUNT,
    PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA, PQ_AT_ITS_ABSOLUTE_LUMINANCE,
    RED_AGAINST_BLACK_COUNTS, RED_DISTANCE_HAS_THIN_EVIDENCE, RED_FLASH_BY_THE_ISO_DEFINITION,
    RED_ON_LINEAR_LIGHT_COUNTED_APART, RED_SHARE_IN_BT709_PRIMARIES,
    RED_TRANSITIONS_RUN_BETWEEN_TURNING_POINTS, RUNS_IN_A_HALF_OPEN_SECOND,
    SDR_VIDEO_ON_THE_OFCOM_TABLE, SRGB_CONTENT_ON_A_200_CD_M2_SCREEN, THE_WHOLE_FRAME_IS_ANALYSED,
    TRANSITIONS_WITHIN_66_MS_OR_BETWEEN_TURNING_POINTS,
};
use super::{
    Admission, AreaLimit, ChromaticityDistance, Comparison, CriticalDifference, ExtendedFlashing,
    FlashRule, PATTERN_TIME_ON_SCREEN, PatternRule, RedFlashRule, Region, RuleSet, RuleSetId,
    TRANSITION_LOOKBACK, iso_9241_391, itu_r_bt1702,
};
use crate::photometry::SdrVideoDisplay;

/// Annex 1, paragraph 3: a flash is a pair of opposing changes in luminance
/// of 20 cd/m2 "or more".
const LEAST_CHANGE_CD_M2: u32 = 20;

/// Annex 1, paragraph 3: the rule "applies only when the screen luminance of
/// the darker image is below 160" cd/m2.
const DARKER_STATE_BELOW_CD_M2: u32 = 160;

/// Annex 1, paragraph 3: the two numbers above. The paragraph has no rule
/// for a darker image at 160 cd/m2 or above.
const CRITICAL_DIFFERENCE: CriticalDifference = CriticalDifference {
    least_change_cd_m2: LEAST_CHANGE_CD_M2,
    darker_state_below_cd_m2: Some(DARKER_STATE_BELOW_CD_M2),
    bright_state_contrast: None,
};

/// Annex 1, paragraph 3.1.1 (ii): "more than three flashes within any
/// one-second period".
const FLASH_LIMIT: u32 = 3;

/// Annex 1, paragraph 3.1.1 (i): the combined area of concurrent flashes
/// "occupies more than one quarter" of the displayed screen area.
const AREA_LIMIT: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 1,
    denominator: 4,
    comparison: Comparison::MoreThan,
};

/// Annex 1, paragraph 3: "a transition to or from a saturated red is also
/// potentially harmful", irrespective of luminance. The text gives no number,
/// so the distance is the constant of ISO 9241-391 itself, see
/// `docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md`.
const RED_CHROMATICITY_DISTANCE: ChromaticityDistance = iso_9241_391::RED_CHROMATICITY_DISTANCE;

/// Paragraph 5: a regular pattern is harmful with "more than five light-dark pairs of stripes",
/// so it counts from 6 pairs, stationary or changing.
const PATTERN_PAIRS: u8 = 6;

/// Paragraph 5.1 (i): a stationary pattern must not cover "more than 40% of the displayed
/// screen area".
const STATIONARY_PATTERN_AREA: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 40,
    denominator: 100,
    comparison: Comparison::MoreThan,
};

/// Paragraph 5.1 (ii): a pattern that changes, oscillates, flashes or reverses in contrast must
/// not cover "more than twenty five per cent of screen area".
const CHANGING_PATTERN_AREA: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 25,
    denominator: 100,
    comparison: Comparison::MoreThan,
};

/// Ofcom Guidance Notes, Section 2, Annex 1, issue of 18 July 2017.
///
/// Paragraph 3.1.1 also accepts flashes whose leading edges are 9 frames or
/// more apart. seizurecheck reads them as 9 frames of the United Kingdom's 25 per
/// second, 360 ms. The allowance has no test of its own: flashes whose rises
/// and falls are both that far apart never put seven transitions within one
/// second, and flashes paced in one direction only fail on their count, see
/// `docs/adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md`.
pub const OFCOM_ANNEX_1: RuleSet = RuleSet {
    id: RuleSetId::OfcomAnnex1,
    standard: "Ofcom Guidance Notes, Section 2, Annex 1",
    short_name: "Ofcom 2017",
    edition: "issue of 18 July 2017",
    analysis_version: 10,
    // Footnotes 1 and 2 and the voltage table of the annex.
    sdr_video_display: SdrVideoDisplay::OfcomTable,
    // The text sets no level of light for its numbers for HDR content.
    hdr_numbers_above_cd_m2: None,
    luminance_flash: FlashRule {
        bound_concurrent_area: false,
        clause: "Annex 1, paragraph 3.1.1",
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
        clause: "Annex 1, paragraph 3",
        chromaticity_distance: RED_CHROMATICITY_DISTANCE,
        distance_evidence: RED_DISTANCE_HAS_THIN_EVIDENCE,
    },
    // The text has no tier above the flash limit and no rule for scene
    // changes.
    relaxed_tier: None,
    scene_change: None,
    pattern: Some(PatternRule {
        clause: "Annex 1, paragraphs 5 and 5.1",
        recommendation: false,
        stationary_pairs: PATTERN_PAIRS,
        changing_pairs: PATTERN_PAIRS,
        stationary_area: STATIONARY_PATTERN_AREA,
        changing_area: CHANGING_PATTERN_AREA,
        time_on_screen: PATTERN_TIME_ON_SCREEN,
        text_states_time: false,
        // Paragraph 5 exempts a pattern that flows smoothly in one direction.
        flowing_exempt: true,
        // The text is silent on checkerboards; ISO's note decides by step 1a.
        checkerboards_exempt: true,
        // Paragraphs 5 and 5.1 state the stripe pairs and areas.
        limits_in_the_rule: true,
        interpretations: PATTERN_INTERPRETATIONS,
    }),
    extended_flashing: Some(ExtendedFlashing::of_clause("Annex 1, paragraph 2")),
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
        OFCOM_PACING_FOLLOWS_FROM_THE_COUNT,
        NINE_FRAMES_ARE_360_MS,
        FLASH_AREA_IS_COUNTED_PER_PIXEL,
        MOTION_COUNTS_AS_FLASHING,
        A_FLASH_THAT_MOVES_COUNTS,
        THE_WHOLE_FRAME_IS_ANALYSED,
        RED_FLASH_BY_THE_ISO_DEFINITION,
        RED_ON_LINEAR_LIGHT_COUNTED_APART,
        RED_SHARE_IN_BT709_PRIMARIES,
        RED_AGAINST_BLACK_COUNTS,
    ],
};
