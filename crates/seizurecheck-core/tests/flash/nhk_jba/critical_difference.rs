//! Rule 1 (2): a luminance change of 10 percent or more, which is 20 cd/m2
//! or more of the 200 cd/m2 peak, with no condition on the darker state.
//!
//! Seven changes within a second on the whole frame are more than 3 flashes.
//! When each change is a transition, the relaxed tier decides and the result
//! carries its warning. When none is, the rule set finds nothing.

use seizurecheck_core::analysis::Verdict;
use seizurecheck_core::rule_set::ITU_R_BT1702_3;

use super::{Found, THIRTY, found, video};
use crate::support::{analyse, grey, the_same_at_30_and_25, toggling};

/// Seven changes between two colours within a quarter of a second, over the
/// whole frame.
///
/// A transition compares the light of two frames, so the frame rate cannot
/// move these limits.
fn flashing(bit_depth: u8, darker: [u16; 3], brighter: [u16; 3]) -> Found {
    the_same_at_30_and_25(|frame_rate| {
        let mut video = video(
            frame_rate,
            (4, 4),
            16,
            toggling(darker, brighter, &[2, 3, 4, 5, 6, 7, 8], 40),
        );
        video.bit_depth = bit_depth;
        found(&video.definition())
    })
}

#[test]
fn a_change_just_above_20_cd_m2_is_a_transition() {
    // 8-bit sRGB greys 161 and 180: 71.28 and 91.28 cd/m2, 20.002 apart.
    assert_eq!(flashing(8, grey(161), grey(180)), Found::RelaxedTier);
}

#[test]
fn a_change_just_below_20_cd_m2_is_no_transition() {
    // 8-bit sRGB greys 32 and 95: 2.89 and 22.89 cd/m2, 19.998 apart.
    assert_eq!(flashing(8, grey(32), grey(95)), Found::Nothing);
}

#[test]
fn a_change_of_exactly_20_cd_m2_is_a_transition() {
    // 16-bit sRGB greys 60 and 22,892: 929 and 1,311,649 units of 1/65,536
    // cd/m2, exactly 1,310,720 apart.
    assert_eq!(flashing(16, grey(60), grey(22_892)), Found::RelaxedTier);
}

#[test]
fn a_change_one_unit_below_20_cd_m2_is_no_transition() {
    // 16-bit sRGB greys 14 and 22,886: 217 and 1,310,936 units, 1,310,719
    // apart.
    assert_eq!(flashing(16, grey(14), grey(22_886)), Found::Nothing);
}

#[test]
fn a_darker_state_above_160_cd_m2_can_flash() {
    // 8-bit sRGB greys 237 and 249: 169.37 and 189.46 cd/m2, 20.09 apart.
    // The SDR text of the guideline names no level for the darker state.
    assert_eq!(flashing(8, grey(237), grey(249)), Found::RelaxedTier);
    // ITU-R BT.1702-3 has no transition there on SDR content.
    let itu_r = analyse(
        &video(
            THIRTY,
            (4, 4),
            16,
            toggling(grey(237), grey(249), &[2, 3, 4, 5, 6, 7, 8], 40),
        )
        .definition(),
        &[ITU_R_BT1702_3],
    );
    assert_eq!(itu_r.results[0].verdict, Verdict::Pass);
}

#[test]
fn above_160_cd_m2_a_change_just_below_20_cd_m2_is_no_transition() {
    // 8-bit sRGB greys 236 and 248: 167.76 and 187.74 cd/m2, 19.98 apart.
    assert_eq!(flashing(8, grey(236), grey(248)), Found::Nothing);
}

#[test]
fn above_160_cd_m2_a_change_of_exactly_20_cd_m2_is_a_transition() {
    // 16-bit sRGB greys 59,638 and 62,791: 10,582,506 units, which is 161.48
    // cd/m2, and 11,893,226 units, exactly 1,310,720 apart.
    assert_eq!(flashing(16, grey(59_638), grey(62_791)), Found::RelaxedTier);
}

#[test]
fn above_160_cd_m2_a_change_one_unit_below_20_cd_m2_is_no_transition() {
    // 16-bit sRGB greys 59,547 and 62,706: 10,545,998 and 11,856,717 units,
    // 1,310,719 apart.
    assert_eq!(flashing(16, grey(59_547), grey(62_706)), Found::Nothing);
}

#[test]
fn a_change_in_colour_alone_is_no_luminance_transition() {
    // 8-bit sRGB (0, 150, 0) is 43.63 cd/m2 and grey 127 is 42.45. Neither
    // is a saturated red.
    assert_eq!(flashing(8, grey(127), [0, 150, 0]), Found::Nothing);
}
