//! Rule 1 and its relaxed tier, rule 1 (3): more than 3 flashes within one
//! second on more than a quarter of the frame pass only with at most 5
//! flashes within one second, a luminance change of 40 cd/m2 or less, and
//! for no more than 2 seconds in a row.
//!
//! The areas that change by more than 40 cd/m2 stay below 80% of the frame
//! here, so that rule 2 on scene changes finds nothing.

use seizurecheck_core::analysis::Limit;
use seizurecheck_testgen::PAL;

use super::{
    Broken, EIGHT_BY_EIGHT, Found, GENTLE_BRIGHT, GENTLE_DARK, THIRTY, areas, areas_at, found,
    found_in, found_on, result, steps, video,
};
use crate::support::{
    BLACK, CONTENTS, Video, WHITE, grey, repeated, the_same_at_30_and_25, toggling,
};

/// The whole frame changes between the two gentle greys at the frames of
/// `changes`.
fn gentle(changes: &[usize], frames: usize) -> Found {
    found_on(
        THIRTY,
        (4, 4),
        16,
        toggling(GENTLE_DARK, GENTLE_BRIGHT, changes, frames),
    )
}

// The entry: more than 3 flashes, which are more than 6 transitions, within
// one second.

#[test]
fn three_flashes_within_a_second_are_no_finding() {
    assert_eq!(gentle(&[2, 4, 6, 8, 10, 12], 72), Found::Nothing);
}

#[test]
fn a_seventh_transition_within_the_second_needs_the_relaxed_tier() {
    assert_eq!(gentle(&[2, 4, 6, 8, 10, 12, 14], 72), Found::RelaxedTier);
}

#[test]
fn a_seventh_transition_exactly_one_second_after_the_first_is_outside_the_second() {
    assert_eq!(gentle(&[2, 4, 6, 8, 10, 12, 32], 72), Found::Nothing);
    assert_eq!(gentle(&[2, 4, 6, 8, 10, 12, 31], 72), Found::RelaxedTier);
}

#[test]
fn three_flashes_in_every_second_are_no_finding_however_long_they_go_on() {
    // A transition every 5 frames is 6 in a second, for more than 9 seconds.
    let changes: Vec<usize> = (1..60).map(|transition| transition * 5).collect();
    assert_eq!(gentle(&changes, 310), Found::Nothing);
}

#[test]
fn the_relaxed_tier_is_needed_on_more_than_a_quarter_of_the_frame() {
    let colours = toggling(GENTLE_DARK, GENTLE_BRIGHT, &[2, 3, 4, 5, 6, 7, 8], 40);
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 16, colours.clone()),
        Found::Nothing
    );
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 17, colours),
        Found::RelaxedTier
    );
}

#[test]
fn the_area_of_the_relaxed_tier_holds_at_25_frames_per_second_on_every_kind_of_content() {
    // The area is a count of pixels at one frame, so the frame rate can't
    // move its limit; the test above decides it, and this checks it at 25
    // frames per second on every kind of content, for luminance and red.
    for content in CONTENTS {
        let flashing = |(first, other): ([u16; 3], [u16; 3]), area_pixels| {
            let colours = toggling(first, other, &[2, 3, 4, 5, 6, 7, 8], 40);
            found(
                &Video {
                    width: 8,
                    height: 8,
                    area_pixels,
                    background: first,
                    ..Video::of(content, PAL.pair(), colours)
                }
                .definition(),
            )
        };
        let gentle = (content.black, content.gentle);
        assert_eq!(flashing(gentle, 16), Found::Nothing, "{content:?}");
        assert_eq!(flashing(gentle, 17), Found::RelaxedTier, "{content:?}");
        assert_eq!(flashing(content.red(), 16), Found::Nothing, "{content:?}");
        assert_eq!(
            flashing(content.red(), 17),
            Found::Broke(vec![Broken::RedFlashes]),
            "{content:?}"
        );
    }
}

// The first limit of the tier: at most 5 flashes, which are 10 transitions,
// within one second.

#[test]
fn five_flashes_within_a_second_stay_within_the_relaxed_tier() {
    assert_eq!(
        gentle(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11], 72),
        Found::RelaxedTier
    );
}

#[test]
fn an_eleventh_transition_within_the_second_breaks_the_relaxed_tier() {
    assert_eq!(
        gentle(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], 72),
        Found::Broke(vec![Broken::RelaxedFlashes])
    );
}

#[test]
fn an_eleventh_transition_exactly_one_second_after_the_first_is_outside_the_second() {
    assert_eq!(
        gentle(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 32], 72),
        Found::RelaxedTier
    );
    assert_eq!(
        gentle(&[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 31], 72),
        Found::Broke(vec![Broken::RelaxedFlashes])
    );
}

/// `fast_pixels` pixels of an eight by eight frame have eleven transitions
/// within a second, and `slow_pixels` more have seven.
fn fast_and_slow(fast_pixels: usize, slow_pixels: usize) -> Found {
    let fast = toggling(
        GENTLE_DARK,
        GENTLE_BRIGHT,
        &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
        50,
    );
    let slow = toggling(GENTLE_DARK, GENTLE_BRIGHT, &[2, 3, 4, 5, 6, 7, 8], 50);
    found(&areas(
        EIGHT_BY_EIGHT,
        GENTLE_DARK,
        vec![(fast_pixels, fast), (slow_pixels, slow)],
    ))
}

#[test]
fn more_than_five_flashes_break_the_tier_on_more_than_a_quarter_of_the_frame() {
    // 17 pixels have more than 3 flashes, and exactly a quarter of the frame
    // has more than 5.
    assert_eq!(fast_and_slow(16, 1), Found::RelaxedTier);
    assert_eq!(
        fast_and_slow(17, 0),
        Found::Broke(vec![Broken::RelaxedFlashes])
    );
}

#[test]
fn more_than_five_flashes_on_a_quarter_of_the_frame_are_no_finding() {
    assert_eq!(fast_and_slow(16, 0), Found::Nothing);
}

// The second limit of the tier: a luminance change of 40 cd/m2 or less.

/// Seven changes between two colours within a quarter of a second, on
/// `area_pixels` pixels of an eight by eight frame.
///
/// The strength of a run is the change of light it makes, so the frame rate
/// cannot move the limit.
fn flashing(bit_depth: u8, area_pixels: usize, darker: [u16; 3], brighter: [u16; 3]) -> Found {
    the_same_at_30_and_25(|frame_rate| {
        let mut video = video(
            frame_rate,
            EIGHT_BY_EIGHT,
            area_pixels,
            toggling(darker, brighter, &[2, 3, 4, 5, 6, 7, 8], 40),
        );
        video.bit_depth = bit_depth;
        found(&video.definition())
    })
}

#[test]
fn a_change_just_below_40_cd_m2_stays_within_the_relaxed_tier() {
    // 8-bit sRGB greys 58 and 135: 8.46 and 48.46 cd/m2, 39.994 apart.
    assert_eq!(flashing(8, 32, grey(58), grey(135)), Found::RelaxedTier);
}

#[test]
fn a_change_just_above_40_cd_m2_breaks_the_relaxed_tier() {
    // 8-bit sRGB greys 93 and 151: 21.89 and 61.89 cd/m2, 40.001 apart.
    assert_eq!(
        flashing(8, 32, grey(93), grey(151)),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
}

#[test]
fn a_change_of_exactly_40_cd_m2_stays_within_the_relaxed_tier() {
    // 16-bit sRGB greys 407 and 31,789: 6,300 and 2,627,740 units of
    // 1/65,536 cd/m2, exactly 2,621,440 apart.
    assert_eq!(
        flashing(16, 32, grey(407), grey(31_789)),
        Found::RelaxedTier
    );
}

#[test]
fn a_change_one_unit_above_40_cd_m2_breaks_the_relaxed_tier() {
    // 16-bit sRGB greys 522 and 31,799: 8,081 and 2,629,522 units, 2,621,441
    // apart.
    assert_eq!(
        flashing(16, 32, grey(522), grey(31_799)),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
}

#[test]
fn three_strong_flashes_within_a_second_are_no_finding() {
    let colours = toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12], 72);
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 32, colours),
        Found::Nothing
    );
}

/// `strong_pixels` pixels of an eight by eight frame have seven transitions
/// between black and white within a second, and `gentle_pixels` more have
/// seven gentle ones.
fn strong_and_gentle(strong_pixels: usize, gentle_pixels: usize) -> Found {
    let changes = [2, 3, 4, 5, 6, 7, 8];
    let strong = toggling(BLACK, WHITE, &changes, 50);
    let gentle = toggling(GENTLE_DARK, GENTLE_BRIGHT, &changes, 50);
    found(&areas(
        EIGHT_BY_EIGHT,
        GENTLE_DARK,
        vec![(strong_pixels, strong), (gentle_pixels, gentle)],
    ))
}

#[test]
fn strong_flashes_break_the_tier_on_more_than_a_quarter_of_the_frame() {
    // 17 pixels have more than 3 flashes, and exactly a quarter of the frame
    // has strong ones.
    assert_eq!(strong_and_gentle(16, 1), Found::RelaxedTier);
    assert_eq!(
        strong_and_gentle(17, 0),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
}

#[test]
fn a_run_in_steps_is_as_strong_as_its_whole_change() {
    // 8-bit sRGB greys 0, 90 and 125: 0, 20.45 and 41.02 cd/m2. Each step is
    // a transition of less than 40 cd/m2. The two steps up are one run, 41.02
    // cd/m2 above the black before it, and so are the two steps down. A run
    // starts every third frame, which is ten in a second.
    let cycle = [grey(0), grey(90), grey(125), grey(125), grey(90), grey(0)];
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 32, repeated(&cycle, 4)),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
    // One step up to grey 90 and one step back are 20.45 cd/m2 each.
    let cycle = [grey(0), grey(90), grey(90), grey(90), grey(0), grey(0)];
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 32, repeated(&cycle, 4)),
        Found::RelaxedTier
    );
}

#[test]
fn a_fall_is_as_strong_as_a_rise() {
    // 8-bit sRGB greys 0, 108, 125 and 142: 0, 29.99, 41.02 and 54.10 cd/m2.
    // The step up from black is a transition of 29.99 cd/m2. The next two
    // steps are 11.02 and 13.08 cd/m2, no transitions, so the rising run
    // stays gentle. The fall back to black is one transition of 54.10 cd/m2.
    let cycle = [grey(108), grey(125), grey(142), grey(142), grey(0), grey(0)];
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 32, repeated(&cycle, 5)),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
    // Greys 90 and 122 are 20.45 and 38.92 cd/m2: a step up of 20.45 cd/m2,
    // one of 18.48 that is no transition, and a fall of 38.92.
    let cycle = [grey(90), grey(122), grey(122), grey(122), grey(0), grey(0)];
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 32, repeated(&cycle, 5)),
        Found::RelaxedTier
    );
}

#[test]
fn a_strong_flash_counts_for_as_long_as_it_is_within_the_second() {
    // One flash between black and white, then gentle transitions between
    // black and grey 90, 20.45 cd/m2. At the fifth of them seven runs are
    // within a second, two of them strong.
    let gentle_after = |start: usize| {
        steps(
            BLACK,
            &[
                (2, WHITE),
                (4, BLACK),
                (start, grey(90)),
                (start + 2, BLACK),
                (start + 4, grey(90)),
                (start + 6, BLACK),
                (start + 8, grey(90)),
                (start + 10, BLACK),
                (start + 12, grey(90)),
            ],
            start + 50,
        )
    };
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 32, gentle_after(6)),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
    // The same flash more than a second before seven gentle transitions.
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 32, gentle_after(40)),
        Found::RelaxedTier
    );
}

// The third limit of the tier: no more than 2 seconds in a row.

/// A gentle transition of the whole frame every third frame from frame 3 up
/// to `last_regular`, which is ten in a second, and then at each of
/// `further`.
fn every_third_frame(last_regular: usize, further: &[usize], frames: usize) -> Found {
    let changes: Vec<usize> = (3..=last_regular)
        .step_by(3)
        .chain(further.iter().copied())
        .collect();
    gentle(&changes, frames)
}

#[test]
fn flashing_for_exactly_two_seconds_stays_within_the_relaxed_tier() {
    // The first transition is at frame 3 and the last at frame 63, 60 frames
    // later.
    assert_eq!(every_third_frame(63, &[], 120), Found::RelaxedTier);
}

#[test]
fn flashing_for_one_frame_more_than_two_seconds_breaks_the_relaxed_tier() {
    // The last transition is at frame 64, 61 frames after the first.
    assert_eq!(
        every_third_frame(60, &[64], 120),
        Found::Broke(vec![Broken::RelaxedDuration])
    );
}

#[test]
fn the_two_seconds_start_again_after_a_pause() {
    // Two seconds of flashing, then 36 frames without a transition, in which
    // the transitions within one second fall to none, then two seconds
    // again.
    let second_burst: Vec<usize> = (99..=159).step_by(3).collect();
    let paused = result(
        &video(
            THIRTY,
            (4, 4),
            16,
            toggling(
                GENTLE_DARK,
                GENTLE_BRIGHT,
                &(3..=63)
                    .step_by(3)
                    .chain(second_burst.iter().copied())
                    .collect::<Vec<_>>(),
                220,
            ),
        )
        .definition(),
    );
    assert_eq!(found_in(&paused), Found::RelaxedTier);
    assert_eq!(paused.warnings.len(), 2);
    // Without the pause the same flashing lasts more than five seconds.
    assert_eq!(
        every_third_frame(159, &[], 220),
        Found::Broke(vec![Broken::RelaxedDuration])
    );
}

#[test]
fn a_pause_ends_the_flashing_once_fewer_than_seven_transitions_are_within_a_second() {
    // Transitions at every third frame up to frame 45. At frame 56 the
    // seven newest, from frame 27 on, are still within one second, and at
    // frame 57 the one at frame 27 is not.
    //
    // Flashing that goes on at frame 57 never fell to six transitions within
    // a second. Its last transition at frame 66 is 63 frames after the first
    // at frame 3.
    assert_eq!(
        every_third_frame(45, &[57, 60, 63, 66], 120),
        Found::Broke(vec![Broken::RelaxedDuration])
    );
    // Flashing that goes on at frame 58 did, at frame 57. The new span
    // starts with the oldest transition within the second before frame 58,
    // the one at frame 30, and its last at frame 67 is 37 frames later.
    assert_eq!(
        every_third_frame(45, &[58, 61, 64, 67], 120),
        Found::RelaxedTier
    );
}

#[test]
fn flashing_faster_than_the_rings_hold_is_dated_from_the_start_of_its_first_second() {
    // At 60 frames per second, a quarter of the frame changes at every frame
    // from frame 1 up to `last`: 60 transitions in a second, on too small an
    // area for any limit. One more pixel has seven transitions at frames 100
    // to 106 and seven more at frames 160 to 166, so from frame 106 on more
    // than a quarter of the frame has more than 3 flashes within a second.
    //
    // The second before frame 106 starts at frame 47. A pixel's ring holds
    // its eleven newest runs, here from frame 96 on, so it can't say when
    // within that second the pixel began. The flashing is dated from frame
    // 47, where the second begins: never later than it began.
    let flashing_until = |last: usize| {
        let every_frame: Vec<usize> = (1..=last).collect();
        let later: Vec<usize> = (100..=106).chain(160..=166).collect();
        result(&areas_at(
            (60, 1),
            EIGHT_BY_EIGHT,
            GENTLE_DARK,
            vec![
                (16, toggling(GENTLE_DARK, GENTLE_BRIGHT, &every_frame, 260)),
                (1, toggling(GENTLE_DARK, GENTLE_BRIGHT, &later, 260)),
            ],
        ))
    };
    // Frame 167 is 120 frames after frame 47: two seconds.
    let two_seconds = flashing_until(167);
    assert_eq!(found_in(&two_seconds), Found::RelaxedTier);
    let one_frame_more = flashing_until(168);
    let reading = "relaxed-duration-from-the-start-of-the-second";
    for result in [&two_seconds, &one_frame_more] {
        assert!(
            result
                .interpretations
                .iter()
                .any(|interpretation| interpretation.id == reading),
            "a result that dated flashing from the start of a second says so"
        );
    }
    let [failure] = one_frame_more.failures[..] else {
        panic!("one failure expected, found {:?}", one_frame_more.failures);
    };
    let Limit::RelaxedDuration { since, until } = failure.limit else {
        panic!(
            "a failure for the duration expected, found {:?}",
            failure.limit
        );
    };
    assert_eq!((since.frame, until.frame), (47, 168));
    assert_eq!(failure.start.frame, 168);
}
