//! Rule 1 (1): red flashes get no relaxed tier. More than 3 within one
//! second on more than a quarter of the frame fail, whatever their strength.

use super::{Broken, EIGHT_BY_EIGHT, Found, THIRTY, found_in, found_on, result, video};
use crate::support::{RED, grey, toggling};

/// A saturated red of 8-bit sRGB and a colour just more than 0.2 away from
/// it on the u'v' diagram, 171,798,692 square units of 1/65,536. The two
/// differ by 0.01 cd/m2, so no change between them is a luminance transition.
const RED_AT_EQUAL_LUMINANCE: ([u16; 3], [u16; 3]) = ([197, 96, 37], [194, 66, 217]);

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
    assert_eq!(found_in(&result), Found::Broke(vec![Broken::RedFlashes]));
    // The luminance flashes of the same pixels pass through the tier.
    assert_eq!(result.warnings.len(), 1);
}
