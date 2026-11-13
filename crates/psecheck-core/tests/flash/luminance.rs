//! The critical difference: a change of 20 cd/m2 or more, with the darker
//! state below 160 cd/m2.

use psecheck_testgen::ColourEncoding;

use crate::support::{ALL_FAIL, ALL_PASS, Verdicts, Video, grey, toggling};

/// Seven changes between two colours within a quarter of a second, over the
/// whole frame. The video fails when the change is a transition.
fn flashing(bit_depth: u8, darker: [u16; 3], brighter: [u16; 3]) -> Verdicts {
    Video {
        width: 4,
        height: 4,
        bit_depth,
        colour_encoding: ColourEncoding::Srgb,
        frame_rate: (30, 1),
        background: darker,
        area_pixels: 16,
        colours: toggling(darker, brighter, &[2, 3, 4, 5, 6, 7, 8], 40),
    }
    .verdicts()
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
fn a_darker_state_just_above_160_cd_m2_can_not_flash() {
    // 8-bit sRGB grey 232 is 161.39 cd/m2, and white is 38.61 above it.
    assert_eq!(flashing(8, grey(232), grey(255)), ALL_PASS);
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
fn a_darker_state_of_exactly_160_cd_m2_can_not_flash() {
    // 16-bit sRGB (60,084, 59,209, 59,209) is 10,485,760 units, exactly
    // 160 cd/m2.
    assert_eq!(
        flashing(16, [60_084, 59_209, 59_209], grey(65_535)),
        ALL_PASS
    );
}

#[test]
fn a_change_in_colour_alone_is_no_luminance_transition() {
    // 8-bit sRGB (0, 150, 0) is 43.63 cd/m2 and grey 127 is 42.45. Neither
    // is a saturated red.
    assert_eq!(flashing(8, grey(127), [0, 150, 0]), ALL_PASS);
}
