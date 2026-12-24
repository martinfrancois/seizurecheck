//! The Trace Center 2024 proposal, "Proposed Photosensitive Epilepsy Hazard
//! guidance" by Jordan and Vanderheiden: luminance and red flashes on SDR,
//! PQ and HLG content.
//!
//! This is a proposal and not a standard. Its text is `pseGuidelines.md` in
//! <https://github.com/traceRERC/pseGuidelines>, read at the commit of
//! 17 December 2024. The names in quotes below are the headings of its
//! definitions.

use super::interpretation::{
    A_FLASH_THAT_MOVES_COUNTS, FAST_FLASHES_WITHIN_15_MS_MERGE,
    FLASH_WINDOWS_FROM_BOTH_ENDS_OF_A_RANGE, GAMMA_2_2_CONTENT_ON_A_GAMMA_2_2_DISPLAY,
    GAMMA_2_8_CONTENT_ON_A_GAMMA_2_8_DISPLAY, HLG_ON_A_1000_CD_M2_DISPLAY,
    MOTION_COUNTS_AS_FLASHING, PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA,
    PQ_AT_ITS_ABSOLUTE_LUMINANCE, RED_AGAINST_BLACK_COUNTS, RED_DISTANCE_HAS_THIN_EVIDENCE,
    RED_ON_LINEAR_LIGHT_COUNTED_APART, RED_SHARE_IN_BT709_PRIMARIES, RUNS_IN_A_HALF_OPEN_SECOND,
    SDR_VIDEO_IS_TELEVISION_ON_A_BT1886_DISPLAY, TEN_DEGREE_FIELD_ALSO_AS_TALL_AS_THE_CIRCLE,
    TEN_DEGREE_FIELD_AS_A_SQUARE, TRANSITION_WITHIN_66_MS, TRANSITIONS_PASS_A_SYNCHRONY_GATE,
    WINDOW_SCALES_WITH_THE_FRAME, WINDOW_SCALES_WITH_THE_SIZE_SHOWN_AT,
};
use super::{
    Admission, AreaLimit, ChromaticityDistance, Comparison, CriticalDifference, FlashRule,
    Interval, MichelsonContrast, RedFlashRule, Region, RuleSet, RuleSetId, TRANSITION_LOOKBACK,
};
use crate::photometry::{SDR_WHITE_CD_M2, SdrVideoDisplay};
use crate::viewing_condition::{
    SQUARE_OF_A_TEN_DEGREE_CIRCLE, TEN_DEGREE_CIRCLE_LYING, TEN_DEGREE_CIRCLE_STANDING,
};

/// "Critical transition difference", luminance: a difference of 10% of the
/// reference luminance, which the main provision asks transitions to "equal
/// or exceed".
const LEAST_CHANGE_PERCENT: u32 = 10;

/// "Critical transition difference", luminance: the 10% rule applies when
/// the lower state is below 80% of the reference luminance.
const DARKER_STATE_BELOW_PERCENT: u32 = 80;

/// "Reference luminance", PQ and HLG HDR: a reference of 200 cd/m2 with the
/// BT.2100 transfer functions, the reference white HDR content is taken to
/// be mastered with.
const HDR_REFERENCE_CD_M2: u32 = 200;

/// "Critical transition difference", luminance: with the lower state at 80%
/// of the reference luminance or above, a Michelson contrast of 1/17, which
/// transitions "equal or exceed".
const BRIGHT_STATE_CONTRAST: MichelsonContrast = MichelsonContrast {
    numerator: 1,
    denominator: 17,
    comparison: Comparison::OrMore,
};

/// The main provision: no one-second span with "more than 6" transition
/// counts, which are three flashes.
const FLASH_LIMIT: u32 = 3;

/// "Fast flashes": transitions in the same direction "separated by 15 ms or
/// less" merge into one.
const FAST_FLASH_MILLISECONDS: u32 = 15;

/// "Sufficiently synchronized": areas that change in the same direction
/// "within 20 ms of each other" are added together.
const SYNCHRONY_MILLISECONDS: u32 = 20;

/// "Potentially hazardous area threshold", screens of unknown type and size:
/// any subarea of 416 by 416 CSS pixels.
const WINDOW_SIDE_CSS_PIXELS: u32 = 416;

/// "Potentially hazardous area threshold": a combined area that "equals or
/// exceeds" 25% of the window. A file does not say where it is shown, so
/// the limit for screens of unknown type and size applies, see
/// `docs/adr/0049-flash-area-windows-scale-with-the-frame.md`.
const AREA_LIMIT: AreaLimit = AreaLimit {
    region: Region::Window {
        width: WINDOW_SIDE_CSS_PIXELS,
        height: WINDOW_SIDE_CSS_PIXELS,
        // "Known screen size and typical viewing distance": 25% of a 10
        // degree field, which the proposal sizes as the square with the area
        // of a 10 degree circle.
        stated: SQUARE_OF_A_TEN_DEGREE_CIRCLE,
        // The circle itself is round: a column or a band through its middle
        // fills a quarter of it before it fills a quarter of the square.
        also_stated: &[TEN_DEGREE_CIRCLE_STANDING, TEN_DEGREE_CIRCLE_LYING],
    },
    numerator: 25,
    denominator: 100,
    comparison: Comparison::OrMore,
};

/// "Critical transition difference", red: a change between a saturated red
/// and a state "0.2 units or greater" away on the CIE 1976 UCS diagram. The
/// limit itself counts, which is this text's own boundary, see
/// `docs/adr/0017-each-rule-set-keeps-its-own-boundaries.md`.
const RED_CHROMATICITY_DISTANCE: ChromaticityDistance = ChromaticityDistance {
    numerator: 1,
    denominator: 5,
    comparison: Comparison::OrMore,
};

/// The Trace Center 2024 proposal.
pub const TRACE_2024: RuleSet = RuleSet {
    id: RuleSetId::Trace2024,
    standard: "Trace Center 2024 proposal",
    short_name: "Trace 2024 proposal",
    edition: "proposal of 17 December 2024, not a standard",
    analysis_version: 6,
    // "Reference luminance": SDR television is measured with the BT.1886
    // EOTF, with white at 200 cd/m2 and black at 0. That SDR video is SDR
    // television is the interpretation
    // `sdr-video-is-television-on-a-bt1886-display`.
    sdr_video_display: SdrVideoDisplay::Bt1886,
    // The text sets no level of light for its numbers for HDR content.
    hdr_numbers_above_cd_m2: None,
    luminance_flash: FlashRule {
        bound_concurrent_area: false,
        clause: "main provision, luminance transitions",
        // The reference luminance is relative luminance 1.0 for sRGB and
        // 200 cd/m2 for SDR television: the white of the SDR screen.
        critical_difference: CriticalDifference {
            least_change_cd_m2: SDR_WHITE_CD_M2 * LEAST_CHANGE_PERCENT / 100,
            darker_state_below_cd_m2: Some(SDR_WHITE_CD_M2 * DARKER_STATE_BELOW_PERCENT / 100),
            bright_state_contrast: Some(BRIGHT_STATE_CONTRAST),
        },
        // The same shares of the HDR reference luminance, on the displayed
        // light of PQ and HLG content.
        hdr_critical_difference: CriticalDifference {
            least_change_cd_m2: HDR_REFERENCE_CD_M2 * LEAST_CHANGE_PERCENT / 100,
            darker_state_below_cd_m2: Some(HDR_REFERENCE_CD_M2 * DARKER_STATE_BELOW_PERCENT / 100),
            bright_state_contrast: Some(BRIGHT_STATE_CONTRAST),
        },
        // "Qualifying duration": 66 ms or less to reach the critical
        // difference.
        lookback: TRANSITION_LOOKBACK,
        luminance_transition: super::LuminanceTransition::WithinLookback,
        flash_limit: FLASH_LIMIT,
        merge_interval: Some(Interval::milliseconds(FAST_FLASH_MILLISECONDS)),
        admission: Admission::SynchronyGate(Interval::milliseconds(SYNCHRONY_MILLISECONDS)),
        area: AREA_LIMIT,
    },
    red_flash: RedFlashRule {
        single_channel_extrema: false,
        red_share_extrema: false,
        clause: "main provision, red transitions",
        chromaticity_distance: RED_CHROMATICITY_DISTANCE,
        distance_evidence: RED_DISTANCE_HAS_THIN_EVIDENCE,
    },
    // The text has no tier above the flash limit and no rule for scene
    // changes.
    relaxed_tier: None,
    scene_change: None,
    // The text has no rule for regular patterns.
    pattern: None,
    // The text does not name flashing that lasts longer than five seconds.
    extended_flashing: None,
    interpretations: &[
        SDR_VIDEO_IS_TELEVISION_ON_A_BT1886_DISPLAY,
        GAMMA_2_2_CONTENT_ON_A_GAMMA_2_2_DISPLAY,
        GAMMA_2_8_CONTENT_ON_A_GAMMA_2_8_DISPLAY,
        PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA,
        PQ_AT_ITS_ABSOLUTE_LUMINANCE,
        HLG_ON_A_1000_CD_M2_DISPLAY,
        TRANSITION_WITHIN_66_MS,
        RUNS_IN_A_HALF_OPEN_SECOND,
        FAST_FLASHES_WITHIN_15_MS_MERGE,
        TRANSITIONS_PASS_A_SYNCHRONY_GATE,
        MOTION_COUNTS_AS_FLASHING,
        A_FLASH_THAT_MOVES_COUNTS,
        WINDOW_SCALES_WITH_THE_FRAME,
        WINDOW_SCALES_WITH_THE_SIZE_SHOWN_AT,
        TEN_DEGREE_FIELD_AS_A_SQUARE,
        TEN_DEGREE_FIELD_ALSO_AS_TALL_AS_THE_CIRCLE,
        FLASH_WINDOWS_FROM_BOTH_ENDS_OF_A_RANGE,
        RED_ON_LINEAR_LIGHT_COUNTED_APART,
        RED_SHARE_IN_BT709_PRIMARIES,
        RED_AGAINST_BLACK_COUNTS,
    ],
};
