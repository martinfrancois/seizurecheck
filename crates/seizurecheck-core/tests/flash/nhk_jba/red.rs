//! Rule 1 (1): red flashes get no relaxed tier. More than 3 within one
//! second on more than a quarter of the frame fail, whatever their strength.

use seizurecheck_testgen::ColourEncoding;

use super::{Broken, EIGHT_BY_EIGHT, Found, THIRTY, found, found_in, found_on, result, video};
use crate::red::{CYAN, JUST_OVER_0_2, JUST_RED, JUST_UNDER_0_2, NEARLY_RED};
use crate::support::{RED, grey, repeated, toggling};

/// A saturated red of 8-bit sRGB and a colour just more than 0.2 away from
/// it on the u'v' diagram. The two differ by 0.01 cd/m2, so no change
/// between them is a luminance transition.
const RED_AT_EQUAL_LUMINANCE: ([u16; 3], [u16; 3]) = JUST_OVER_0_2;

/// The first `area_pixels` pixels of an eight by eight frame change between
/// the two colours at the frames of `changes`.
fn red_flashing(area_pixels: usize, changes: &[usize]) -> Found {
    let (red, other) = RED_AT_EQUAL_LUMINANCE;
    found_on(
        THIRTY,
        EIGHT_BY_EIGHT,
        area_pixels,
        toggling(other, red, changes, 72),
    )
}

#[test]
fn three_red_flashes_within_a_second_are_no_finding() {
    assert_eq!(red_flashing(64, &[2, 4, 6, 8, 10, 12]), Found::Nothing);
}

#[test]
fn a_seventh_red_transition_within_the_second_fails_without_a_tier() {
    assert_eq!(
        red_flashing(64, &[2, 4, 6, 8, 10, 12, 14]),
        Found::Broke(vec![Broken::RedFlashes])
    );
}

#[test]
fn red_that_is_left_through_a_near_colour_counts_in_both_directions() {
    // The colours of `transitions_into_red_that_are_never_left_by_a_transition_are_one_run` of
    // `flash/red.rs`: the red is a peak of the red share and the cyan the next valley, so the
    // change between them counts as well, 15 red transitions a second.
    let colours = repeated(&[CYAN, RED, NEARLY_RED, NEARLY_RED], 12);
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 64, colours),
        Found::Broke(vec![Broken::RedFlashes])
    );
}

#[test]
fn a_seventh_red_transition_exactly_one_second_after_the_first_is_outside_the_second() {
    assert_eq!(red_flashing(64, &[2, 4, 6, 8, 10, 12, 32]), Found::Nothing);
    assert_eq!(
        red_flashing(64, &[2, 4, 6, 8, 10, 12, 31]),
        Found::Broke(vec![Broken::RedFlashes])
    );
}

#[test]
fn red_flashes_fail_on_more_than_a_quarter_of_the_frame() {
    let changes = [2, 3, 4, 5, 6, 7, 8];
    assert_eq!(red_flashing(16, &changes), Found::Nothing);
    assert_eq!(
        red_flashing(17, &changes),
        Found::Broke(vec![Broken::RedFlashes])
    );
}

#[test]
fn red_flashes_that_the_relaxed_tier_would_allow_as_luminance_flashes_still_fail() {
    // The red primary is 42.52 cd/m2 and grey 60 is 9.04: a luminance change
    // of 33.48 cd/m2, within the relaxed tier, and a red transition, because
    // the two are 0.259 apart on the u'v' diagram.
    let colours = toggling(grey(60), RED, &[2, 4, 6, 8, 10, 12, 14], 72);
    let result = result(&video(THIRTY, EIGHT_BY_EIGHT, 32, colours).definition());
    assert_eq!(
        found_in(&result),
        Found::Broke(vec![Broken::LuminanceFlashes, Broken::RedFlashes])
    );
    // Vivid red inside the flash area denies the relaxed tier, so no relaxed-tier warning is issued.
    assert_eq!(result.warnings, []);
}

#[test]
fn a_saturated_red_and_the_distance_from_it_are_those_of_the_other_rule_sets() {
    // The share of 0.8 and the distance of 0.2 on both sides, with the
    // colours of `red.rs`: seven changes within a quarter of a second.
    let flashing = |(first, other): ([u16; 3], [u16; 3])| {
        found_on(
            THIRTY,
            EIGHT_BY_EIGHT,
            64,
            toggling(first, other, &[2, 3, 4, 5, 6, 7, 8], 40),
        )
    };
    let fails = Found::Broke(vec![Broken::RedFlashes]);
    assert_eq!(flashing((JUST_RED, CYAN)), fails);
    assert_eq!(flashing((NEARLY_RED, CYAN)), Found::Nothing);
    assert_eq!(flashing(JUST_OVER_0_2), fails);
    assert_eq!(flashing(JUST_UNDER_0_2), Found::Nothing);
}

#[test]
fn a_red_change_just_over_0_2_on_sdr_video_fails() {
    // On the BT.1886 display of the rule set, (210, 25, 29) and (173, 105, 144) are 0.2000166
    // apart from the integer tristimulus values. Rounding u' and v' would put them at 0.1999990.
    let mut flashing = video(
        THIRTY,
        EIGHT_BY_EIGHT,
        64,
        toggling([210, 25, 29], [173, 105, 144], &[2, 3, 4, 5, 6, 7, 8], 40),
    );
    flashing.colour_encoding = ColourEncoding::Bt709Video;
    assert_eq!(
        found(&flashing.definition()),
        Found::Broke(vec![Broken::RedFlashes])
    );
}
