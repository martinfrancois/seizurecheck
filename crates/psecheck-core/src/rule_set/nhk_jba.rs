//! The NHK/JBA guideline on animation and similar visual techniques, as
//! revised on 1 April 2020: luminance flashes, red flashes and scene changes
//! on SDR content, and on PQ and HLG content by its reading for HDR content.
//!
//! The guideline is short and leaves much to its reader. What psecheck reads
//! into it is decided in
//! `docs/adr/0050-nhk-jba-limits-in-candela-with-a-relaxed-tier-and-scene-changes.md`,
//! and `docs/standards/nhk-jba-2020.md` restates the text clause by clause.
//! Its rule 3 on regular patterns is not here yet.

use super::interpretation::{
    A_FLASHING_PATCH_TAKES_THE_PIXELS_THAT_MOVED_WITH_IT, BALANCED_MOTION_IS_NOT_COUNTED,
};
use super::interpretation::{
    CONSECUTIVE_FRAMES_ARE_ALWAYS_COMPARED, FLASH_AREA_IS_COUNTED_PER_PIXEL,
    HDR_READING_FOR_PQ_AND_HLG_CONTENT, HLG_ON_A_1000_CD_M2_DISPLAY,
    PERCENTAGES_ARE_SHARES_OF_THE_SDR_PEAK, PQ_AT_ITS_ABSOLUTE_LUMINANCE, RED_AGAINST_BLACK_COUNTS,
    RED_DISTANCE_HAS_THIN_EVIDENCE, RED_FLASH_BY_THE_ISO_DEFINITION, RED_HAS_NO_RELAXED_TIER,
    RED_ON_LINEAR_LIGHT_COUNTED_APART, RELAXED_DURATION_FROM_THE_START_OF_THE_SECOND,
    RELAXED_TIER_ABOVE_THREE_FLASHES, RUNS_IN_A_HALF_OPEN_SECOND,
    SCENE_CHANGE_ON_MOST_OF_THE_FRAME, SDR_VIDEO_ON_A_BT1886_DISPLAY,
    SRGB_CONTENT_ON_A_200_CD_M2_SCREEN, THE_WHOLE_FRAME_IS_ANALYSED, TRANSITION_WITHIN_66_MS,
};
use super::{
    Admission, AreaLimit, ChromaticityDistance, Comparison, CriticalDifference, FlashRule,
    Interval, MichelsonContrast, RedFlashRule, Region, RelaxedTier, RuleSet, RuleSetId,
    SceneChangeRule, ShareOfTheDarkerState, StrengthLimit, TRANSITION_LOOKBACK, iso_9241_391,
};
use super::{BALANCED_MOTION_TEST, FLASHING_PATCH_JOIN};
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
    edition: "revision of 1 April 2020",
    provisional: false,
    analysis_version: 2,
    // Note 1 sets the nominal peaks of ITU-R BT.1702, whose Annex 2 gives
    // SDR screen luminance through BT.1886.
    sdr_video_display: SdrVideoDisplay::Bt1886,
    luminance_flash: FlashRule {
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
        flash_limit: FLASH_LIMIT,
        // The text has no upper limit on the flash rate.
        merge_interval: None,
        motion: BALANCED_MOTION_TEST,
        patch_join: Some(FLASHING_PATCH_JOIN),
        admission: Admission::All,
        area: AREA_LIMIT,
    },
    red_flash: RedFlashRule {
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
    }),
    interpretations: &[
        SRGB_CONTENT_ON_A_200_CD_M2_SCREEN,
        SDR_VIDEO_ON_A_BT1886_DISPLAY,
        PQ_AT_ITS_ABSOLUTE_LUMINANCE,
        HLG_ON_A_1000_CD_M2_DISPLAY,
        PERCENTAGES_ARE_SHARES_OF_THE_SDR_PEAK,
        HDR_READING_FOR_PQ_AND_HLG_CONTENT,
        TRANSITION_WITHIN_66_MS,
        CONSECUTIVE_FRAMES_ARE_ALWAYS_COMPARED,
        RUNS_IN_A_HALF_OPEN_SECOND,
        FLASH_AREA_IS_COUNTED_PER_PIXEL,
        BALANCED_MOTION_IS_NOT_COUNTED,
        A_FLASHING_PATCH_TAKES_THE_PIXELS_THAT_MOVED_WITH_IT,
        THE_WHOLE_FRAME_IS_ANALYSED,
        RELAXED_TIER_ABOVE_THREE_FLASHES,
        RELAXED_DURATION_FROM_THE_START_OF_THE_SECOND,
        SCENE_CHANGE_ON_MOST_OF_THE_FRAME,
        RED_FLASH_BY_THE_ISO_DEFINITION,
        RED_HAS_NO_RELAXED_TIER,
        RED_ON_LINEAR_LIGHT_COUNTED_APART,
        RED_AGAINST_BLACK_COUNTS,
    ],
};
