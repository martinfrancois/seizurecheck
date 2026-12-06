//! Rule 2: scene changes. A scene change is a frame in which at least 80% of
//! the pixels have a transition above 40 cd/m2. Consecutive scene changes in
//! one direction count once, and more than 3 within one second fail.
//!
//! Four changes of a pixel are two flashes, which rule 1 allows, so every
//! failure here comes from rule 2 unless a test says otherwise.

use seizurecheck_testgen::PAL;

use super::{Broken, Found, THIRTY, areas, found, found_on, steps, video};
use crate::support::{BLACK, CONTENTS, Video, WHITE, grey, the_same_at_30_and_25, toggling};

/// Ten by ten pixels: each pixel is one percent of the frame.
const TEN_BY_TEN: (u32, u32) = (10, 10);

const BROKE_RULE_2: fn() -> Found = || Found::Broke(vec![Broken::SceneChanges]);

/// The whole frame changes between black and white at the frames of
/// `changes`.
fn cuts(changes: &[usize], frames: usize) -> Found {
    found_on(
        THIRTY,
        TEN_BY_TEN,
        100,
        toggling(BLACK, WHITE, changes, frames),
    )
}

// The count: more than 3 within one second.

#[test]
fn three_scene_changes_within_a_second_pass() {
    assert_eq!(cuts(&[2, 4, 6], 72), Found::Nothing);
}

#[test]
fn a_fourth_scene_change_within_the_second_fails() {
    assert_eq!(cuts(&[2, 4, 6, 8], 72), BROKE_RULE_2());
}

#[test]
fn a_fourth_scene_change_exactly_one_second_after_the_first_is_outside_the_second() {
    assert_eq!(cuts(&[2, 4, 6, 32], 72), Found::Nothing);
    assert_eq!(cuts(&[2, 4, 6, 31], 72), BROKE_RULE_2());
}

#[test]
fn three_scene_changes_in_every_second_pass_however_long_they_go_on() {
    // A scene change every 10 frames: the fourth comes exactly one second
    // after the first.
    let changes: Vec<usize> = (1..30).map(|change| change * 10).collect();
    assert_eq!(cuts(&changes, 310), Found::Nothing);
}

// The area: at least 80% of the frame.

/// Four changes between black and white within a second, on the first
/// `area_pixels` pixels of a `size` frame.
fn cuts_on(size: (u32, u32), area_pixels: usize) -> Found {
    found_on(
        THIRTY,
        size,
        area_pixels,
        toggling(BLACK, WHITE, &[2, 4, 6, 8], 72),
    )
}

#[test]
fn a_change_on_79_percent_of_the_frame_is_no_scene_change() {
    assert_eq!(cuts_on(TEN_BY_TEN, 79), Found::Nothing);
}

#[test]
fn a_change_on_80_percent_of_the_frame_is_a_scene_change() {
    assert_eq!(cuts_on(TEN_BY_TEN, 80), BROKE_RULE_2());
}

#[test]
fn a_frame_without_an_exact_80_percent_is_measured_in_whole_pixels() {
    // 80% of 49 pixels are 39.2.
    assert_eq!(cuts_on((7, 7), 39), Found::Nothing);
    assert_eq!(cuts_on((7, 7), 40), BROKE_RULE_2());
}

#[test]
fn eighty_percent_of_the_frame_hold_at_25_frames_per_second_on_every_kind_of_content() {
    // The share is a count of pixels at one frame, so the frame rate can't
    // move it; the tests above decide it, and this checks it at 25 frames
    // per second on every kind of content.
    for content in CONTENTS {
        let cuts = |area_pixels| {
            let colours = toggling(content.black, content.bright, &[2, 4, 6, 8], 72);
            found(
                &Video {
                    width: 10,
                    height: 10,
                    area_pixels,
                    ..Video::of(content, PAL.pair(), colours)
                }
                .definition(),
            )
        };
        assert_eq!(cuts(79), Found::Nothing, "{content:?}");
        assert_eq!(cuts(80), BROKE_RULE_2(), "{content:?}");
    }
}

// The strength: a transition above 40 cd/m2.

/// Four changes between two colours within a second, over the whole frame.
///
/// A scene change compares the light of two frames, so the frame rate cannot
/// move the limit.
fn cuts_between(bit_depth: u8, darker: [u16; 3], brighter: [u16; 3]) -> Found {
    the_same_at_30_and_25(|frame_rate| {
        let mut video = video(
            frame_rate,
            TEN_BY_TEN,
            100,
            toggling(darker, brighter, &[2, 4, 6, 8], 72),
        );
        video.bit_depth = bit_depth;
        found(&video.definition())
    })
}

#[test]
fn a_change_just_below_40_cd_m2_is_no_scene_change() {
    // 8-bit sRGB greys 58 and 135: 8.46 and 48.46 cd/m2, 39.994 apart.
    assert_eq!(cuts_between(8, grey(58), grey(135)), Found::Nothing);
}

#[test]
fn a_change_just_above_40_cd_m2_is_a_scene_change() {
    // 8-bit sRGB greys 93 and 151: 21.89 and 61.89 cd/m2, 40.001 apart.
    assert_eq!(cuts_between(8, grey(93), grey(151)), BROKE_RULE_2());
}

#[test]
fn a_change_of_exactly_40_cd_m2_is_no_scene_change() {
    // 16-bit sRGB greys 407 and 31,789: 6,300 and 2,627,740 units of
    // 1/65,536 cd/m2, exactly 2,621,440 apart.
    assert_eq!(cuts_between(16, grey(407), grey(31_789)), Found::Nothing);
}

#[test]
fn a_change_one_unit_above_40_cd_m2_is_a_scene_change() {
    // 16-bit sRGB greys 522 and 31,799: 8,081 and 2,629,522 units, 2,621,441
    // apart.
    assert_eq!(cuts_between(16, grey(522), grey(31_799)), BROKE_RULE_2());
}

// Directions.

#[test]
fn scene_changes_in_one_direction_count_once() {
    // 8-bit sRGB greys 0, 127, 180, 224 and 255: 0, 42.45, 91.28, 149.08 and
    // 200 cd/m2. Four steps up, each above 40 cd/m2, are one run. The step
    // back to black is the second.
    let up_in_four_steps = steps(
        BLACK,
        &[
            (2, grey(127)),
            (4, grey(180)),
            (6, grey(224)),
            (8, WHITE),
            (10, BLACK),
        ],
        72,
    );
    assert_eq!(
        found_on(THIRTY, TEN_BY_TEN, 100, up_in_four_steps),
        Found::Nothing
    );
    // The same five changes in turn, up and down, are five runs.
    assert_eq!(cuts(&[2, 4, 6, 8, 10], 72), BROKE_RULE_2());
}

/// The whole frame rises from black to grey 127 at frame 2 and to grey 180,
/// 48.84 cd/m2 more, at `second_rise`. Then it changes to black, to grey 180
/// and to black, two frames apart.
fn two_rises_and_three_changes(second_rise: usize) -> Found {
    let colours = steps(
        BLACK,
        &[
            (2, grey(127)),
            (second_rise, grey(180)),
            (second_rise + 2, BLACK),
            (second_rise + 4, grey(180)),
            (second_rise + 6, BLACK),
        ],
        80,
    );
    found_on(THIRTY, TEN_BY_TEN, 100, colours)
}

#[test]
fn a_scene_change_a_second_after_the_last_one_in_its_direction_counts() {
    // The rise at frame 32 comes exactly one second after the rise at frame
    // 2, which has left the counting window: it is a scene change of its
    // own, the first of four within 7 frames.
    assert_eq!(two_rises_and_three_changes(32), BROKE_RULE_2());
    // At frame 31, 29 frames after, it continues the run of frame 2, and
    // three runs follow.
    assert_eq!(two_rises_and_three_changes(31), Found::Nothing);
}

/// Two areas of a ten by ten frame change between black and white at the
/// same four frames within a second, in opposite directions: when one goes
/// up, the other goes down.
fn opposed(first_pixels: usize, second_pixels: usize) -> Found {
    let changes = [2, 4, 6, 8];
    found(&areas(
        TEN_BY_TEN,
        BLACK,
        vec![
            (first_pixels, toggling(BLACK, WHITE, &changes, 72)),
            (second_pixels, toggling(WHITE, BLACK, &changes, 72)),
        ],
    ))
}

#[test]
fn pixels_that_change_in_either_direction_add_up_to_a_scene_change() {
    // 50% of the frame goes up while 30% goes down, and back. The direction
    // of each scene change is the one of the larger part, so the four
    // alternate.
    assert_eq!(opposed(50, 30), BROKE_RULE_2());
    assert_eq!(opposed(30, 50), BROKE_RULE_2());
    // 50% and 29% are 79% of the frame.
    assert_eq!(opposed(50, 29), Found::Nothing);
}

#[test]
fn scene_changes_with_equal_parts_in_both_directions_are_one_run() {
    // Each of the four scene changes has 40% of the frame going up and 40%
    // going down. All four count in the same direction, which is one run.
    assert_eq!(opposed(40, 40), Found::Nothing);
}

/// Four scene changes within a second. At frames 2 and 6, 40% of the frame
/// goes up and 40% goes down. At frames 4 and 8 the same two areas change
/// back, and the remaining 20% goes from `third` to the other of black and
/// white with them, which gives those two scene changes its direction. In
/// between, at frame 5, the 20% go back on their own, which is no scene
/// change.
fn ties_between_scene_changes_of_one_direction(third: [u16; 3]) -> Found {
    let other = if third == WHITE { BLACK } else { WHITE };
    let changes = [2, 4, 6, 8];
    found(&areas(
        TEN_BY_TEN,
        BLACK,
        vec![
            (40, toggling(BLACK, WHITE, &changes, 72)),
            (40, toggling(WHITE, BLACK, &changes, 72)),
            (20, toggling(third, other, &[4, 5, 8], 72)),
        ],
    ))
}

#[test]
fn a_scene_change_with_equal_parts_in_both_directions_counts_as_rising() {
    // The scene changes at frames 4 and 8 are falling: 60% of the frame
    // goes down. With the ties as rising, the four alternate.
    assert_eq!(
        ties_between_scene_changes_of_one_direction(WHITE),
        BROKE_RULE_2()
    );
    // Here they are rising: 60% goes up. With the ties as rising, the four
    // are one run.
    assert_eq!(
        ties_between_scene_changes_of_one_direction(BLACK),
        Found::Nothing
    );
}

// Both rules.

#[test]
fn flashing_on_the_whole_frame_can_break_both_rules() {
    // Seven changes between black and white within a second. The fourth
    // breaks rule 2. The seventh makes more than 3 flashes, each of 200
    // cd/m2, which breaks the relaxed tier of rule 1.
    assert_eq!(
        cuts(&[2, 4, 6, 8, 10, 12, 14], 72),
        Found::Broke(vec![Broken::SceneChanges, Broken::RelaxedStrength])
    );
}
