//! ITU-R BT.1702-3 (11/2023), luminance and red flashes on SDR, PQ and HLG
//! content.

use super::interpretation::PATTERN_INTERPRETATIONS;
use super::interpretation::{
    A_FLASH_THAT_MOVES_COUNTS, FLASH_AREA_IS_COUNTED_PER_PIXEL,
    GAMMA_2_2_CONTENT_ON_A_GAMMA_2_2_DISPLAY, GAMMA_2_8_CONTENT_ON_A_GAMMA_2_8_DISPLAY,
    GUIDELINE_1_DECIDES_THE_BRIGHT_IMAGE_BOUNDARY, HLG_ON_A_1000_CD_M2_DISPLAY,
    MOTION_COUNTS_AS_FLASHING, PACING_FOLLOWS_FROM_THE_COUNT,
    PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA, PQ_AT_ITS_ABSOLUTE_LUMINANCE,
    RED_AGAINST_BLACK_COUNTS, RED_DISTANCE_HAS_THIN_EVIDENCE, RED_FLASH_BY_THE_ISO_DEFINITION,
    RED_ON_LINEAR_LIGHT_COUNTED_APART, RED_SHARE_IN_BT709_PRIMARIES,
    RED_TRANSITIONS_RUN_BETWEEN_TURNING_POINTS, RUNS_IN_A_HALF_OPEN_SECOND,
    SDR_VIDEO_ON_A_BT1886_DISPLAY, SRGB_CONTENT_ON_A_200_CD_M2_SCREEN, THE_WHOLE_FRAME_IS_ANALYSED,
    TRANSITIONS_WITHIN_66_MS_OR_BETWEEN_TURNING_POINTS,
};
use super::{
    Admission, AreaLimit, ChromaticityDistance, Comparison, CriticalDifference, ExtendedFlashing,
    FlashRule, MichelsonContrast, PATTERN_TIME_ON_SCREEN, PatternRule, RedFlashRule, Region,
    RuleSet, RuleSetId, TRANSITION_LOOKBACK, iso_9241_391,
};
use crate::photometry::SdrVideoDisplay;

/// Annex 1, Guideline 1: a flash is a pair of opposing changes in luminance
/// "of 20 cd/m2 or more".
const LEAST_CHANGE_CD_M2: u32 = 20;

/// Annex 1, Guideline 1: the 20 cd/m2 rule applies when the darker image is
/// "below 160 cd/m2". Above that the guideline has a contrast rule for HDR
/// programmes only, so SDR content has no transition there.
const DARKER_STATE_BELOW_CD_M2: u32 = 160;

/// Annex 1, Guideline 1: the two numbers above. Guideline 1 has a contrast
/// rule for brighter images for HDR programmes only, so SDR content has none.
const CRITICAL_DIFFERENCE: CriticalDifference = CriticalDifference {
    least_change_cd_m2: LEAST_CHANGE_CD_M2,
    darker_state_below_cd_m2: Some(DARKER_STATE_BELOW_CD_M2),
    bright_state_contrast: None,
};

/// Annex 1, Guideline 1: for HDR programmes with a darker image "not less
/// than 160 cd/m2", a flash is a pair of opposing changes with a Michelson
/// contrast of "more than 1/17". A contrast of exactly 1/17 is not one, see
/// `docs/adr/0052-itu-r-guideline-1-wording-decides-the-hdr-flash-boundary.md`.
/// The rule sets whose texts have no rule for HDR content use this constant.
pub(super) const HDR_BRIGHT_STATE_CONTRAST: MichelsonContrast = MichelsonContrast {
    numerator: 1,
    denominator: 17,
    comparison: Comparison::MoreThan,
};

/// Annex 1, Guideline 1: a sequence is not permitted with "more than three
/// flashes" within any one second.
const FLASH_LIMIT: u32 = 3;

/// Annex 1, Guideline 1: the combined area of concurrent flashes must not be
/// "more than 25%" of the displayed screen area.
const AREA_LIMIT: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 25,
    denominator: 100,
    comparison: Comparison::MoreThan,
};

/// Annex 1, Guideline 1: "a transition to or from a saturated red is also
/// potentially harmful", irrespective of luminance. The text gives no number,
/// so the distance is the constant of ISO 9241-391 itself, see
/// `docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md`.
const RED_CHROMATICITY_DISTANCE: ChromaticityDistance = iso_9241_391::RED_CHROMATICITY_DISTANCE;

/// Attachment 1 to Annex 1 (informative), for Guideline 2: a regular pattern is harmful with
/// "more than five light and dark pairs" of stripes, so it counts from 6 pairs, stationary or
/// changing.
pub(super) const PATTERN_PAIRS: u8 = 6;

/// Attachment 1 to Annex 1: a stationary pattern must not cover "more than 40% of the displayed
/// screen area".
pub(super) const STATIONARY_PATTERN_AREA: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 40,
    denominator: 100,
    comparison: Comparison::MoreThan,
};

/// Attachment 1 to Annex 1: a pattern that changes, oscillates, flashes or reverses in contrast
/// must not cover "more than 25% of the displayed screen area".
pub(super) const CHANGING_PATTERN_AREA: AreaLimit = AreaLimit {
    region: Region::WholeFrame,
    numerator: 25,
    denominator: 100,
    comparison: Comparison::MoreThan,
};

/// ITU-R BT.1702-3 (11/2023).
///
/// The guideline also accepts flashes whose leading edges are 360 ms or more
/// apart at 50 Hz and 334 ms or more at 60 Hz. The allowance has no test of
/// its own: flashes whose rises and falls are both that far apart never put
/// seven transitions within one second, and flashes paced in one direction
/// only fail on their count, see
/// `docs/adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md`.
pub const ITU_R_BT1702_3: RuleSet = RuleSet {
    id: RuleSetId::ItuRBt1702,
    standard: "ITU-R BT.1702-3",
    short_name: "ITU-R BT.1702-3",
    edition: "11/2023",
    analysis_version: 10,
    // Annex 2 Table 1 gives SDR screen luminance through BT.1886.
    sdr_video_display: SdrVideoDisplay::Bt1886,
    // The text sets no level of light for its numbers for HDR content.
    hdr_numbers_above_cd_m2: None,
    luminance_flash: FlashRule {
        bound_concurrent_area: false,
        clause: "Annex 1, Guideline 1",
        critical_difference: CRITICAL_DIFFERENCE,
        // Annex 2 Table 1 gives PQ and HLG screen luminance, so the same
        // numbers apply to the displayed light of HDR content, with the
        // contrast rule for brighter images.
        hdr_critical_difference: CriticalDifference {
            bright_state_contrast: Some(HDR_BRIGHT_STATE_CONTRAST),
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
        clause: "Annex 1, Guideline 1",
        chromaticity_distance: RED_CHROMATICITY_DISTANCE,
        distance_evidence: RED_DISTANCE_HAS_THIN_EVIDENCE,
    },
    // The text has no tier above the flash limit and no rule for scene
    // changes.
    relaxed_tier: None,
    scene_change: None,
    pattern: Some(PatternRule {
        clause: "Annex 1, Guideline 2, with the numbers of Attachment 1 to Annex 1",
        recommendation: false,
        stationary_pairs: PATTERN_PAIRS,
        changing_pairs: PATTERN_PAIRS,
        stationary_area: STATIONARY_PATTERN_AREA,
        changing_area: CHANGING_PATTERN_AREA,
        time_on_screen: PATTERN_TIME_ON_SCREEN,
        text_states_time: false,
        // Attachment 1 to Annex 1 exempts a pattern that flows smoothly in one direction.
        flowing_exempt: true,
        // The texts are silent on checkerboards; ISO's note decides by step 1a.
        checkerboards_exempt: true,
        // The numbers come from the informative Attachment 1 to Annex 1.
        limits_in_the_rule: false,
        interpretations: PATTERN_INTERPRETATIONS,
    }),
    extended_flashing: Some(ExtendedFlashing::of_clause("Annex 1, Guideline 1")),
    interpretations: &[
        SRGB_CONTENT_ON_A_200_CD_M2_SCREEN,
        SDR_VIDEO_ON_A_BT1886_DISPLAY,
        GAMMA_2_2_CONTENT_ON_A_GAMMA_2_2_DISPLAY,
        GAMMA_2_8_CONTENT_ON_A_GAMMA_2_8_DISPLAY,
        PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA,
        PQ_AT_ITS_ABSOLUTE_LUMINANCE,
        HLG_ON_A_1000_CD_M2_DISPLAY,
        GUIDELINE_1_DECIDES_THE_BRIGHT_IMAGE_BOUNDARY,
        TRANSITIONS_WITHIN_66_MS_OR_BETWEEN_TURNING_POINTS,
        RED_TRANSITIONS_RUN_BETWEEN_TURNING_POINTS,
        RUNS_IN_A_HALF_OPEN_SECOND,
        PACING_FOLLOWS_FROM_THE_COUNT,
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
