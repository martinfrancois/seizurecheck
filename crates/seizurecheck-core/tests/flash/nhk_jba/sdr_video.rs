//! SDR video. The guideline's note 1 sets the nominal peaks of ITU-R
//! BT.1702, so the rule set measures SDR video on the BT.1886 display of
//! ITU-R BT.1702-3 Annex 2, with white at 200 cd/m2.

use seizurecheck_core::photometry::PhotometricModel;
use seizurecheck_core::rule_set::NHK_JBA_2020;
use seizurecheck_testgen::ColourEncoding;

use super::{Broken, Found, found};
use crate::support::{Video, analyse, grey, interpretation_ids, toggling};

/// Changes between two narrow-range greys at the frames of `changes`, on
/// the first `area_pixels` pixels of a ten by ten frame at 25 frames per
/// second.
fn flashing(
    bit_depth: u8,
    area_pixels: usize,
    (darker, brighter): (u16, u16),
    changes: &[usize],
) -> Found {
    found(
        &Video {
            width: 10,
            height: 10,
            bit_depth,
            colour_encoding: ColourEncoding::Bt709Video,
            frame_rate: (25, 1),
            background: grey(darker),
            area_pixels,
            colours: toggling(grey(darker), grey(brighter), changes, 60),
        }
        .definition(),
    )
}

/// Seven changes within a second on half of the frame: more than 3 flashes.
const SEVEN: [usize; 7] = [2, 3, 4, 5, 6, 7, 8];
/// Four changes within a second: two flashes, and four scene changes when
/// they are strong and cover the frame.
const FOUR: [usize; 4] = [2, 4, 6, 8];

// 8 bit: black is code value 16, white 235.

#[test]
fn eight_bit_code_values_around_20_cd_m2() {
    // Code 99 is 19.49 cd/m2 on a BT.1886 display and code 100 is 20.06.
    assert_eq!(flashing(8, 50, (16, 99), &SEVEN), Found::Nothing);
    assert_eq!(flashing(8, 50, (16, 100), &SEVEN), Found::RelaxedTier);
}

#[test]
fn eight_bit_code_values_around_40_cd_m2() {
    // Code 127 is 39.15 cd/m2 and code 128 is 40.003.
    assert_eq!(flashing(8, 50, (16, 127), &SEVEN), Found::RelaxedTier);
    assert_eq!(
        flashing(8, 50, (16, 128), &SEVEN),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
    assert_eq!(flashing(8, 100, (16, 127), &FOUR), Found::Nothing);
    assert_eq!(
        flashing(8, 100, (16, 128), &FOUR),
        Found::Broke(vec![Broken::SceneChanges])
    );
}

#[test]
fn eight_bit_code_values_above_160_cd_m2() {
    // Code 216 is 160.86 cd/m2. Code 226 is 19.98 cd/m2 above it. Code 217
    // is 162.80 cd/m2, and code 227 is 20.12 above that.
    assert_eq!(flashing(8, 50, (216, 226), &SEVEN), Found::Nothing);
    assert_eq!(flashing(8, 50, (217, 227), &SEVEN), Found::RelaxedTier);
}

#[test]
fn a_scene_change_has_no_condition_on_the_darker_state() {
    // Code 255, above the nominal white, is 246.67 cd/m2: 85.82 above code
    // 216. Nominal white is 39.14 cd/m2 above code 216.
    assert_eq!(
        flashing(8, 100, (216, 255), &FOUR),
        Found::Broke(vec![Broken::SceneChanges])
    );
    assert_eq!(flashing(8, 100, (216, 235), &FOUR), Found::Nothing);
}

#[test]
fn above_160_cd_m2_a_strong_change_is_still_more_than_40_cd_m2() {
    // Nominal white, code 235, is 200 cd/m2 and code 255, above it, is
    // 246.67: a change of 46.67 cd/m2, which is less than a quarter of the
    // darker state. Only the reading for HDR content would let it pass. Code
    // 216 is 160.86 cd/m2, 39.14 below nominal white.
    assert_eq!(
        flashing(8, 50, (235, 255), &SEVEN),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
    assert_eq!(flashing(8, 50, (216, 235), &SEVEN), Found::RelaxedTier);
    assert_eq!(
        flashing(8, 100, (235, 255), &FOUR),
        Found::Broke(vec![Broken::SceneChanges])
    );
}

// 10 bit: black is code value 64, white 940.

#[test]
fn ten_bit_code_values_around_20_cd_m2() {
    // Code 399 is 19.91 cd/m2 and code 400 is 20.06, the value ITU-R
    // BT.1702-3 Annex 2 gives for it.
    assert_eq!(flashing(10, 50, (64, 399), &SEVEN), Found::Nothing);
    assert_eq!(flashing(10, 50, (64, 400), &SEVEN), Found::RelaxedTier);
}

#[test]
fn ten_bit_code_values_around_40_cd_m2() {
    // Code 511 is 39.79 cd/m2 and code 512 is 40.003.
    assert_eq!(flashing(10, 50, (64, 511), &SEVEN), Found::RelaxedTier);
    assert_eq!(
        flashing(10, 50, (64, 512), &SEVEN),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
    assert_eq!(flashing(10, 100, (64, 511), &FOUR), Found::Nothing);
    assert_eq!(
        flashing(10, 100, (64, 512), &FOUR),
        Found::Broke(vec![Broken::SceneChanges])
    );
}

#[test]
fn a_verdict_on_sdr_video_names_the_bt1886_display_and_the_reading_for_sdr_content() {
    let mut video = Video::full_frame((25, 1), vec![grey(16); 3]);
    video.colour_encoding = ColourEncoding::Bt709Video;
    assert_eq!(
        interpretation_ids(&video, &NHK_JBA_2020)[..2],
        [
            "sdr-video-on-a-bt1886-display",
            "percentages-are-shares-of-the-sdr-peak"
        ]
    );
    let analysis = analyse(&video.definition(), &[NHK_JBA_2020]);
    assert_eq!(
        analysis.results[0].photometric_model,
        PhotometricModel::Bt1886
    );
}
