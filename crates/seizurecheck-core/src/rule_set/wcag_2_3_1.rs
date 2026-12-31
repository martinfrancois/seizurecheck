//! WCAG Success Criterion 2.3.1, "Three Flashes or Below Threshold":
//! luminance and red flashes on SDR, PQ and HLG content.
//!
//! The criterion reads the same in WCAG 2.0, 2.1 and 2.2, so one rule set
//! covers the three, see
//! `docs/adr/0010-current-editions-only-one-wcag-choice.md`. The limits are
//! in the definition of "general flash and red flash thresholds" and its
//! notes.

use super::interpretation::{
    A_FLASH_THAT_MOVES_COUNTS, FINE_BALANCED_PATTERNS_DO_NOT_COUNT,
    FLASH_WINDOWS_FROM_BOTH_ENDS_OF_A_RANGE, GAMMA_2_2_CONTENT_ON_A_GAMMA_2_2_DISPLAY,
    GAMMA_2_8_CONTENT_ON_A_GAMMA_2_8_DISPLAY, HDR_LIMITS_OF_THE_UNDERSTANDING_PAGE,
    HLG_ON_A_1000_CD_M2_DISPLAY, MOTION_COUNTS_AS_FLASHING,
    PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA, PQ_AT_ITS_ABSOLUTE_LUMINANCE,
    QUALIFIED_LUMINANCE_EXTREMA, RED_AGAINST_BLACK_COUNTS, RED_DISTANCE_HAS_THIN_EVIDENCE,
    RED_ON_LINEAR_LIGHT_COUNTED_APART, RED_SHARE_IN_BT709_PRIMARIES, RED_TRANSITION_WITHIN_66_MS,
    RUNS_IN_A_HALF_OPEN_SECOND, SDR_VIDEO_ON_A_BT1886_DISPLAY,
    TEN_DEGREE_FIELD_ALSO_AS_TALL_AS_THE_CIRCLE, TEN_DEGREE_FIELD_AS_THE_KNOWN_DISPLAY_RECTANGLE,
    WCAG_FLASH_AREA_IS_COUNTED_PER_PIXEL, WINDOW_SCALES_WITH_THE_FRAME,
    WINDOW_SCALES_WITH_THE_SIZE_SHOWN_AT,
};
use super::{
    Admission, AreaLimit, BalanceLimit, ChromaticityDistance, Comparison, CriticalDifference,
    FinePatternTest, FlashRule, MichelsonContrast, RedFlashRule, Region, RuleSet, RuleSetId,
    TRANSITION_LOOKBACK, VisualAngle,
};
use crate::photometry::{SDR_WHITE_CD_M2, SdrVideoDisplay};
use crate::viewing_condition::{StatedField, TEN_DEGREE_CIRCLE_STANDING};

/// Definition of a general flash: opposing changes in relative luminance of
/// "10% or more of the maximum relative luminance (1.0)".
const LEAST_CHANGE_PERCENT: u32 = 10;

/// Definition of a general flash: "the relative luminance of the darker
/// image is below 0.80".
const DARKER_STATE_BELOW_PERCENT: u32 = 80;

/// The Understanding page for 2.3.1, content in other colour spaces than
/// sRGB, citing ITU-R BT.1702: a general flash is "a change in luminance of
/// 20 cd/m2 or more where the darker image is below 160 cd/m2", and for HDR
/// content with the darker image at "160 cd/m2 or more" a Michelson contrast
/// of "1/17 or greater". WCAG's own wording decides the boundary, see
/// `docs/adr/0042-photometric-model-per-standard-and-content-type.md`.
const HDR_CRITICAL_DIFFERENCE: CriticalDifference = CriticalDifference {
    least_change_cd_m2: 20,
    darker_state_below_cd_m2: Some(160),
    bright_state_contrast: Some(MichelsonContrast {
        numerator: 1,
        denominator: 17,
        comparison: Comparison::OrMore,
    }),
};

/// The definition of the thresholds: "no more than three general flashes"
/// within any one-second period.
const FLASH_LIMIT: u32 = 3;

/// Note 1 to the definition of the thresholds: a rectangle of 341 by 256
/// pixels anywhere on the screen is a good estimate of a 10 degree field of
/// view. The Understanding page for 2.3.1 makes them CSS pixels.
const FIELD_WIDTH_CSS_PIXELS: u32 = 341;
/// See [`FIELD_WIDTH_CSS_PIXELS`].
const FIELD_HEIGHT_CSS_PIXELS: u32 = 256;

/// Technique G176, "Small Safe Area for Known Displays": on a display of
/// known size seen from a known distance, a 10 degree field is a rectangle
/// 10 degrees wide and 7.5 degrees high, the viewing distance times 0.1745
/// by the viewing distance times 0.1309. A stated viewing condition is such
/// a display, see
/// `docs/adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md`.
const KNOWN_DISPLAY_FIELD: StatedField = StatedField {
    width_per_distance: 174_500_000_000,
    height_per_distance: 130_900_000_000,
};

/// The definition of the thresholds: concurrent flashes pass when they
/// occupy "no more than" 25% of any 10 degree field of view on the screen.
const AREA_LIMIT: AreaLimit = AreaLimit {
    region: Region::Window {
        width: FIELD_WIDTH_CSS_PIXELS,
        height: FIELD_HEIGHT_CSS_PIXELS,
        stated: KNOWN_DISPLAY_FIELD,
        // The 10 degree field is round: a column through its middle fills a
        // quarter of it before it fills a quarter of the rectangle above,
        // which is 7.5 degrees high. A band of rows fills a quarter of that
        // rectangle first, so the rectangle of the circle lies down for the
        // Trace proposal alone.
        also_stated: &[TEN_DEGREE_CIRCLE_STANDING],
    },
    numerator: 25,
    denominator: 100,
    comparison: Comparison::MoreThan,
};

/// The exception in the definition of the thresholds: a fine, balanced
/// pattern, such as white noise or a checkerboard with squares "smaller than
/// 0.1 degree" on a side, does not violate them.
const FINE_SQUARES_BELOW: VisualAngle = VisualAngle::degrees(1, 10);

/// The side of the box in which rising and falling transitions are compared:
/// two squares of the largest fine size, so that a box on a fine
/// checkerboard holds both directions. This and [`BALANCE`] are seizurecheck's
/// own, because the text has no measure of "balanced", see
/// `docs/adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md`.
const BALANCE_BOX: VisualAngle = VisualAngle::degrees(2, 10);

/// A pattern is balanced when its rising and falling transitions differ by
/// a quarter of their number or less.
const BALANCE: BalanceLimit = BalanceLimit::share(1, 4);

/// Note 3 of the definition, as WCAG 2.2 words it: a red flash changes
/// between a saturated red and a state whose difference from it "is more
/// than 0.2 (unitless) in the CIE 1976 UCS chromaticity diagram".
const RED_CHROMATICITY_DISTANCE: ChromaticityDistance = ChromaticityDistance {
    numerator: 1,
    denominator: 5,
    comparison: Comparison::MoreThan,
};

/// WCAG Success Criterion 2.3.1, for WCAG 2.0, 2.1 and 2.2.
pub const WCAG_2_3_1: RuleSet = RuleSet {
    id: RuleSetId::Wcag2_3_1,
    standard: "WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1",
    short_name: "WCAG 2.2 SC 2.3.1",
    edition: "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red formula",
    analysis_version: 9,
    // The Understanding page for 2.3.1 sends content outside sRGB to the
    // limits of ITU-R BT.1702, whose Annex 2 Table 1 uses BT.1886.
    sdr_video_display: SdrVideoDisplay::Bt1886,
    // The text sets no level of light for its numbers for HDR content.
    hdr_numbers_above_cd_m2: None,
    luminance_flash: FlashRule {
        bound_concurrent_area: true,
        clause: "general flash and red flash thresholds",
        // Relative luminance 1.0 is the white of the SDR screen, so the
        // shares of the maximum are shares of that white.
        critical_difference: CriticalDifference {
            least_change_cd_m2: SDR_WHITE_CD_M2 * LEAST_CHANGE_PERCENT / 100,
            darker_state_below_cd_m2: Some(SDR_WHITE_CD_M2 * DARKER_STATE_BELOW_PERCENT / 100),
            // The Understanding page has a contrast rule for brighter
            // images, for HDR content only.
            bright_state_contrast: None,
        },
        hdr_critical_difference: HDR_CRITICAL_DIFFERENCE,
        lookback: TRANSITION_LOOKBACK,
        luminance_transition: super::LuminanceTransition::AdjacentExtrema,
        flash_limit: FLASH_LIMIT,
        // The text has no upper limit on the flash rate.
        merge_interval: None,
        admission: Admission::FinePattern(FinePatternTest {
            field_width_css_pixels: FIELD_WIDTH_CSS_PIXELS,
            field_width_per_distance: KNOWN_DISPLAY_FIELD.width_per_distance,
            coarse_from: FINE_SQUARES_BELOW,
            balance_box: BALANCE_BOX,
            balance: BALANCE,
        }),
        area: AREA_LIMIT,
    },
    red_flash: RedFlashRule {
        // Slow red oscillations escape the sampled test. See docs/adr/0280-count-synchronized-single-channel-red-excursions.md.
        single_channel_extrema: true,
        // So do gradual red flashes that change more than one component. See
        // docs/adr/0291-wcag-red-transitions-run-between-turning-points-of-the-red-share.md.
        red_share_extrema: true,
        clause: "general flash and red flash thresholds",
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
        SDR_VIDEO_ON_A_BT1886_DISPLAY,
        GAMMA_2_2_CONTENT_ON_A_GAMMA_2_2_DISPLAY,
        GAMMA_2_8_CONTENT_ON_A_GAMMA_2_8_DISPLAY,
        PNG_GAMMA_CONTENT_ON_A_POWER_OF_ITS_GAMMA,
        PQ_AT_ITS_ABSOLUTE_LUMINANCE,
        HLG_ON_A_1000_CD_M2_DISPLAY,
        HDR_LIMITS_OF_THE_UNDERSTANDING_PAGE,
        RED_TRANSITION_WITHIN_66_MS,
        QUALIFIED_LUMINANCE_EXTREMA,
        RUNS_IN_A_HALF_OPEN_SECOND,
        WCAG_FLASH_AREA_IS_COUNTED_PER_PIXEL,
        MOTION_COUNTS_AS_FLASHING,
        A_FLASH_THAT_MOVES_COUNTS,
        WINDOW_SCALES_WITH_THE_FRAME,
        WINDOW_SCALES_WITH_THE_SIZE_SHOWN_AT,
        TEN_DEGREE_FIELD_AS_THE_KNOWN_DISPLAY_RECTANGLE,
        TEN_DEGREE_FIELD_ALSO_AS_TALL_AS_THE_CIRCLE,
        FLASH_WINDOWS_FROM_BOTH_ENDS_OF_A_RANGE,
        FINE_BALANCED_PATTERNS_DO_NOT_COUNT,
        RED_ON_LINEAR_LIGHT_COUNTED_APART,
        RED_SHARE_IN_BT709_PRIMARIES,
        RED_AGAINST_BLACK_COUNTS,
    ],
};
