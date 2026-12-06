//! The critical difference: a change of 20 cd/m2 or more, with the darker
//! state below 160 cd/m2. With the darker state at 160 cd/m2 or above, only
//! the Trace Center 2024 proposal has a transition: at a Michelson contrast
//! of 1/17 or more.

use seizurecheck_testgen::ColourEncoding;

use crate::support::{
    ALL_FAIL, ALL_PASS, Fail, Pass, Verdicts, Video, grey, the_same_at_30_and_25, toggling,
};

/// A transition under the Trace Center 2024 proposal only.
const ONLY_TRACE_FAILS: Verdicts = [Pass, Pass, Pass, Pass, Fail];

/// Seven changes between two colours within a quarter of a second, over the
/// whole frame. The video fails when the change is a transition.
///
/// A transition compares the light of two frames, so the frame rate cannot
/// move these limits.
fn flashing(bit_depth: u8, darker: [u16; 3], brighter: [u16; 3]) -> Verdicts {
    the_same_at_30_and_25(|frame_rate| {
        Video {
            width: 4,
            height: 4,
            bit_depth,
            colour_encoding: ColourEncoding::Srgb,
            frame_rate,
            background: darker,
            area_pixels: 16,
            colours: toggling(darker, brighter, &[2, 3, 4, 5, 6, 7, 8], 40),
        }
        .verdicts()
    })
}

#[test]
fn a_change_just_above_20_cd_m2_is_a_transition() {
    // 8-bit sRGB greys 161 and 180: 71.28 and 91.28 cd/m2, 20.002 apart.
    assert_eq!(flashing(8, grey(161), grey(180)), ALL_FAIL);
}

#[test]
fn a_change_just_below_20_cd_m2_is_no_transition() {
    // 8-bit sRGB greys 32 and 95: 2.89 and 22.89 cd/m2, 19.998 apart.
    assert_eq!(flashing(8, grey(32), grey(95)), ALL_PASS);
}

#[test]
fn a_change_of_exactly_20_cd_m2_is_a_transition() {
    // 16-bit sRGB greys 60 and 22,892: 929 and 1,311,649 units of 1/65,536
    // cd/m2, exactly 1,310,720 apart.
    assert_eq!(flashing(16, grey(60), grey(22_892)), ALL_FAIL);
}

#[test]
fn a_change_one_unit_below_20_cd_m2_is_no_transition() {
    // 16-bit sRGB greys 14 and 22,886: 217 and 1,310,936 units, 1,310,719
    // apart.
    assert_eq!(flashing(16, grey(14), grey(22_886)), ALL_PASS);
}

#[test]
fn a_darker_state_just_below_160_cd_m2_can_flash() {
    // 8-bit sRGB grey 231 is 159.82 cd/m2, and white is 40.18 above it.
    assert_eq!(flashing(8, grey(231), grey(255)), ALL_FAIL);
}

#[test]
fn a_darker_state_just_above_160_cd_m2_can_flash_under_trace_only() {
    // 8-bit sRGB grey 232 is 161.39 cd/m2, and white is 38.61 above it: a
    // Michelson contrast of 0.107.
    assert_eq!(flashing(8, grey(232), grey(255)), ONLY_TRACE_FAILS);
}

#[test]
fn a_darker_state_one_unit_below_160_cd_m2_can_flash() {
    // 16-bit sRGB (59,557, 59,353, 59,353) is 10,485,759 units, one below
    // 160 cd/m2.
    assert_eq!(
        flashing(16, [59_557, 59_353, 59_353], grey(65_535)),
        ALL_FAIL
    );
}

#[test]
fn a_darker_state_of_exactly_160_cd_m2_can_flash_under_trace_only() {
    // 16-bit sRGB (60,084, 59,209, 59,209) is 10,485,760 units, exactly
    // 160 cd/m2. White is a Michelson contrast of 1/9 above it.
    assert_eq!(
        flashing(16, [60_084, 59_209, 59_209], grey(65_535)),
        ONLY_TRACE_FAILS
    );
}

#[test]
fn a_bright_change_at_a_michelson_contrast_of_exactly_1_in_17_is_a_transition_under_trace() {
    // 16-bit sRGB (63,952, 62,184, 62,184) is 11,796,480 units, exactly
    // 180 cd/m2. Against 160 cd/m2 the contrast is 20 / 340 = 1/17.
    assert_eq!(
        flashing(16, [60_084, 59_209, 59_209], [63_952, 62_184, 62_184]),
        ONLY_TRACE_FAILS
    );
}

#[test]
fn a_bright_change_one_unit_below_a_contrast_of_1_in_17_is_no_transition() {
    // 16-bit sRGB (63,927, 62,191, 62,191) is 11,796,479 units, one below
    // 180 cd/m2.
    assert_eq!(
        flashing(16, [60_084, 59_209, 59_209], [63_927, 62_191, 62_191]),
        ALL_PASS
    );
}

#[test]
fn eight_bit_greys_on_both_sides_of_a_contrast_of_1_in_17() {
    // 8-bit sRGB greys 242, 243 and 255 are 177.59, 179.25 and 200 cd/m2:
    // contrasts of 0.0594 and 0.0547 against white, around 1/17 = 0.0588.
    assert_eq!(flashing(8, grey(242), grey(255)), ONLY_TRACE_FAILS);
    assert_eq!(flashing(8, grey(243), grey(255)), ALL_PASS);
    // Greys 232, 244 and 245 are 161.39, 180.93 and 182.62 cd/m2: contrasts
    // of 0.0571 and 0.0617.
    assert_eq!(flashing(8, grey(232), grey(244)), ALL_PASS);
    assert_eq!(flashing(8, grey(232), grey(245)), ONLY_TRACE_FAILS);
}

#[test]
fn below_160_cd_m2_the_contrast_rule_does_not_apply() {
    // 8-bit sRGB greys 100 and 120 are 25.49 and 37.56 cd/m2: 12.08 apart,
    // below 20 cd/m2, at a Michelson contrast of 0.19.
    assert_eq!(flashing(8, grey(100), grey(120)), ALL_PASS);
}

#[test]
fn a_change_in_colour_alone_is_no_luminance_transition() {
    // 8-bit sRGB (0, 150, 0) is 43.63 cd/m2 and grey 127 is 42.45. Neither
    // is a saturated red.
    assert_eq!(flashing(8, grey(127), [0, 150, 0]), ALL_PASS);
}
