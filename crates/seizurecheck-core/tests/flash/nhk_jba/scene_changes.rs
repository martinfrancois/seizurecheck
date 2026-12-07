//! Rule 2: scene changes. A scene change is a frame in which at least 80% of
//! the pixels have a transition above 40 cd/m2. Consecutive scene changes
//! count once while at least 80% of the frame goes in the same direction in
//! each of them, and more than 3 within one second fail. A scene change in
//! which neither direction holds that much is an inversion, which always
//! counts.
//!
//! Four changes of a pixel are two flashes, which rule 1 allows, so every
//! failure here comes from rule 2 unless a test says otherwise.

use seizurecheck_core::analysis::{CountKind, Limit, RuleSetResult};
use seizurecheck_core::rule_set::NHK_JBA_2020;
use seizurecheck_testgen::{FILM, PAL, VideoDefinition};

use super::{Broken, Found, THIRTY, areas, found, found_in, found_on, result, steps, video};
use crate::support::{
    BLACK, CONTENTS, Content, Video, WHITE, analyse, grey, in_content, layered, mask,
    the_same_at_30_and_25, toggling,
};

/// Ten by ten pixels: each pixel is one percent of the frame.
const TEN_BY_TEN: (u32, u32) = (10, 10);

const BROKE_RULE_2: fn() -> Found = || Found::Broke(vec![Broken::SceneChanges]);

/// What the rule set finds on a video, and the frame at which its failure
/// of rule 2 starts.
type FoundFrom = (Found, Option<u64>);

/// No failure and no warning.
const NOTHING: FoundFrom = (Found::Nothing, None);

/// A failure of rule 2 alone that starts at `frame`.
fn broke_rule_2_from(frame: u64) -> FoundFrom {
    (BROKE_RULE_2(), Some(frame))
}

/// The most scene changes within one second in the count timeline of
/// `result`.
fn most_scene_changes(result: &RuleSetResult) -> u32 {
    result
        .transition_counts
        .iter()
        .filter(|stretch| stretch.kind == CountKind::SceneChange)
        .map(|stretch| stretch.count)
        .max()
        .unwrap_or(0)
}

fn found_from(definition: &VideoDefinition) -> FoundFrom {
    let result = result(definition);
    let start = result
        .failures
        .iter()
        .find(|failure| failure.limit == Limit::SceneChanges)
        .map(|failure| failure.start.frame);
    (found_in(&result), start)
}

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
/// frames of `changes`, in opposite directions: when one goes up, the other
/// goes down.
fn opposed_video(first_pixels: usize, second_pixels: usize, changes: &[usize]) -> VideoDefinition {
    areas(
        TEN_BY_TEN,
        BLACK,
        vec![
            (first_pixels, toggling(BLACK, WHITE, changes, 72)),
            (second_pixels, toggling(WHITE, BLACK, changes, 72)),
        ],
    )
}

/// What the rule set finds on [`opposed_video`].
fn opposed(first_pixels: usize, second_pixels: usize, changes: &[usize]) -> Found {
    found(&opposed_video(first_pixels, second_pixels, changes))
}

/// Four changes within a second.
const FOUR_CHANGES: [usize; 4] = [2, 4, 6, 8];

#[test]
fn pixels_that_change_in_either_direction_add_up_to_a_scene_change() {
    // 50% of the frame goes up while 30% goes down, and back: 80% of the
    // frame changes each time.
    assert_eq!(opposed(50, 30, &FOUR_CHANGES), BROKE_RULE_2());
    assert_eq!(opposed(30, 50, &FOUR_CHANGES), BROKE_RULE_2());
    // 50% and 29% are 79% of the frame.
    assert_eq!(opposed(50, 29, &FOUR_CHANGES), Found::Nothing);
}

// Inversions: scene changes in which neither direction alone holds 80% of
// the frame.

#[test]
fn a_fourth_inversion_with_equal_parts_within_the_second_fails() {
    // Each scene change has 40% of the frame going up and 40% going down.
    assert_eq!(opposed(40, 40, &FOUR_CHANGES), BROKE_RULE_2());
    assert_eq!(opposed(40, 40, &[2, 4, 6]), Found::Nothing);
}

#[test]
fn an_inversion_counts_the_same_one_pixel_in_a_hundred_to_either_side_of_equal_halves() {
    for (first, second) in [(50, 50), (51, 49), (49, 51)] {
        assert_eq!(
            opposed(first, second, &FOUR_CHANGES),
            BROKE_RULE_2(),
            "{first} and {second} pixels, four swaps"
        );
        assert_eq!(
            opposed(first, second, &[2, 4, 6]),
            Found::Nothing,
            "{first} and {second} pixels, three swaps"
        );
    }
}

/// Which pixels of a twelve by twelve frame start dark.
type Picture = fn(u32, u32) -> bool;

/// A checkerboard of two by two squares, a frame whose left two thirds
/// start dark and its right third bright, and a frame that is dark all over.
const PICTURES: [(&str, Picture); 3] = [
    ("checkerboard", |column, row| {
        (column / 6 + row / 6) % 2 == 0
    }),
    ("two thirds and one third", |column, _| column < 8),
    ("whole frame", |_, _| true),
];

/// What the rule set finds when the dark and the bright pixels of `picture`
/// swap the black and the bright level of `content` at the frames of
/// `changes`.
fn inverting(
    content: Content,
    frame_rate: (u32, u32),
    picture: Picture,
    changes: &[usize],
    frames: usize,
) -> FoundFrom {
    let starts_dark = mask(12, 12, picture);
    let starts_bright = mask(12, 12, |column, row| !picture(column, row));
    let swapping = layered(
        frame_rate,
        vec![
            (
                starts_dark,
                toggling(content.black, content.bright, changes, frames),
            ),
            (
                starts_bright,
                toggling(content.bright, content.black, changes, frames),
            ),
        ],
    );
    found_from(&in_content(swapping, content, frame_rate, content.black))
}

/// What the rule set finds on four seconds of 8-bit sRGB at 24 frames per
/// second in which the dark and the bright pixels of `picture` swap every
/// `step` frames.
fn swapping_every(step: usize, picture: Picture) -> FoundFrom {
    let changes: Vec<usize> = (step..96).step_by(step).collect();
    inverting(CONTENTS[0], FILM.pair(), picture, &changes, 96)
}

#[test]
fn four_swaps_a_second_fail_whatever_share_of_the_frame_goes_each_way() {
    // Every 6 frames: the fourth, at frame 24, comes 18 frames after the
    // first. Each pixel has two flashes a second, which rule 1 allows.
    for (name, picture) in PICTURES {
        assert_eq!(swapping_every(6, picture), broke_rule_2_from(24), "{name}");
    }
}

#[test]
fn six_swaps_a_second_fail_whatever_share_of_the_frame_goes_each_way() {
    // Every 4 frames, the fourth at frame 16: each pixel has six
    // transitions within a second, three flashes, which rule 1 still allows.
    for (name, picture) in PICTURES {
        assert_eq!(swapping_every(4, picture), broke_rule_2_from(16), "{name}");
    }
}

#[test]
fn three_swaps_a_second_pass_whatever_share_of_the_frame_goes_each_way() {
    // Every 8 frames: the fourth comes exactly one second after the first.
    for (name, picture) in PICTURES {
        assert_eq!(swapping_every(8, picture), NOTHING, "{name}");
    }
}

#[test]
fn inversions_count_at_25_frames_per_second_on_every_kind_of_content() {
    // Whether a scene change is an inversion is a count of pixels at one
    // frame, so the frame rate can't move it; the tests above decide it,
    // and this checks it at 25 frames per second on every kind of content.
    let (_, checkerboard) = PICTURES[0];
    for content in CONTENTS {
        let inverting =
            |changes: &[usize]| inverting(content, PAL.pair(), checkerboard, changes, 72);
        assert_eq!(inverting(&[2, 4, 6]), NOTHING, "{content:?}");
        assert_eq!(
            inverting(&FOUR_CHANGES),
            broke_rule_2_from(8),
            "{content:?}"
        );
    }
}

/// 8-bit sRGB greys 0, 127, 180, 224 and 255: 0, 42.45, 91.28, 149.08 and
/// 200 cd/m2, each more than 40 cd/m2 above the one before.
const STAIRS: [u16; 5] = [0, 127, 180, 224, 255];

/// The first `up` pixels of a ten by ten frame climb the stairs from black
/// to white at frames 2, 4, 6 and 8, and the next `down` pixels go down
/// them from white to black at the same frames. Every pixel changes in one
/// direction only.
fn staircases_video(up: usize, down: usize) -> VideoDefinition {
    let at = |stair: usize| grey(STAIRS[stair]);
    let climbing: Vec<(usize, [u16; 3])> = (1..=4).map(|step| (2 * step, at(step))).collect();
    let descending: Vec<(usize, [u16; 3])> = (1..=4).map(|step| (2 * step, at(4 - step))).collect();
    areas(
        TEN_BY_TEN,
        BLACK,
        vec![
            (up, steps(BLACK, &climbing, 72)),
            (down, steps(WHITE, &descending, 72)),
        ],
    )
}

/// What the rule set finds on [`staircases_video`].
fn staircases(up: usize, down: usize) -> FoundFrom {
    found_from(&staircases_video(up, down))
}

#[test]
fn scene_changes_continue_one_another_only_with_80_percent_of_the_frame_in_one_direction() {
    // 80% of the frame goes the same way in all four: one run.
    assert_eq!(staircases(80, 20), NOTHING);
    assert_eq!(staircases(20, 80), NOTHING);
    // With 79% neither direction is a scene change of its own, so each of
    // the four is an inversion, the fourth at frame 8.
    assert_eq!(staircases(79, 21), broke_rule_2_from(8));
    assert_eq!(staircases(21, 79), broke_rule_2_from(8));
    // The 80% are of the frame, not of the pixels that take part. With a
    // fifth of the frame black throughout, 80% going up are one run. 64%
    // going up against 16% going down are four in five of the pixels that
    // take part, and each of the four is an inversion.
    assert_eq!(staircases(80, 0), NOTHING);
    assert_eq!(staircases(64, 16), broke_rule_2_from(8));
    // The staircases that pass are one run, not none and not two or three.
    for (up, down) in [(80, 20), (20, 80), (80, 0)] {
        let result = result(&staircases_video(up, down));
        assert_eq!(most_scene_changes(&result), 1, "{up} up and {down} down");
    }
}

/// The most scene changes within one second, and the frame at which rule 2
/// fails `definition`, when 40% of the frame make a scene change. No
/// built-in rule set has a share below half the frame, and a caller of the
/// library can set one.
fn at_40_percent(definition: &VideoDefinition) -> (u32, Option<u64>) {
    let mut rule_set = NHK_JBA_2020;
    let scene_change = rule_set
        .scene_change
        .as_mut()
        .expect("the rule set has a rule for scene changes");
    scene_change.area.numerator = 2;
    scene_change.area.denominator = 5;
    let analysis = analyse(definition, &[rule_set]);
    let result = &analysis.results[0];
    assert!(
        result
            .failures
            .iter()
            .all(|failure| failure.limit == Limit::SceneChanges),
        "{:?}",
        result.failures
    );
    let start = result.failures.first().map(|failure| failure.start.frame);
    (most_scene_changes(result), start)
}

#[test]
fn both_directions_at_a_share_below_half_the_frame_make_an_inversion() {
    // The 60% that go one way and the 40% that go the other are each a
    // scene change alone, so neither gives the direction. The fourth swap
    // fails. The count stops at one above the limit of three.
    let fourth_at_frame_8 = (4, Some(8));
    assert_eq!(
        at_40_percent(&opposed_video(60, 40, &FOUR_CHANGES)),
        fourth_at_frame_8
    );
    assert_eq!(at_40_percent(&opposed_video(60, 40, &[2, 4, 6])), (3, None));
    // So does the fourth step of two staircases, in which the larger part
    // goes the same way every time, up or down.
    assert_eq!(at_40_percent(&staircases_video(60, 40)), fourth_at_frame_8);
    assert_eq!(at_40_percent(&staircases_video(40, 60)), fourth_at_frame_8);
    // With 39% going the other way, only the 61% are a scene change alone:
    // one run.
    assert_eq!(at_40_percent(&staircases_video(61, 39)), (1, None));
    assert_eq!(at_40_percent(&staircases_video(39, 61)), (1, None));
}

/// The two halves of a ten by ten frame each show one grey of `STAIRS` from
/// frame 0 on and change to the next listed one every two frames.
fn halves(levels: &[(usize, usize)]) -> FoundFrom {
    let half = |of: fn(&(usize, usize)) -> usize| {
        let changes: Vec<(usize, [u16; 3])> = levels
            .iter()
            .enumerate()
            .map(|(index, level)| (2 * index, grey(STAIRS[of(level)])))
            .collect();
        steps(BLACK, &changes, 72)
    };
    found_from(&areas(
        TEN_BY_TEN,
        BLACK,
        vec![(50, half(|level| level.0)), (50, half(|level| level.1))],
    ))
}

#[test]
fn a_scene_change_in_one_direction_does_not_continue_an_inversion() {
    // One half rises while the other falls, then both rise twice, fall to
    // black and rise to white: the inversion, one run of rises, the fall
    // and the last rise, at frame 10, are four.
    assert_eq!(
        halves(&[(0, 4), (1, 2), (2, 3), (3, 4), (0, 0), (4, 4)]),
        broke_rule_2_from(10)
    );
    // With a rise of both halves in place of the inversion, the first
    // three scene changes are one run, and three runs pass.
    assert_eq!(
        halves(&[(0, 0), (1, 1), (2, 2), (3, 3), (0, 0), (4, 4)]),
        NOTHING
    );
}

#[test]
fn an_inversion_does_not_continue_a_scene_change_in_one_direction() {
    // Both halves rise, then one rises while the other falls, then both
    // rise and both fall to black: the rise, the inversion, the second
    // rise and the fall are four.
    assert_eq!(
        halves(&[(0, 0), (1, 1), (2, 0), (3, 1), (0, 0)]),
        broke_rule_2_from(8)
    );
    // With a rise of both halves in place of the inversion, the three
    // rises are one run, and two runs pass.
    assert_eq!(halves(&[(0, 0), (1, 1), (2, 2), (3, 3), (0, 0)]), NOTHING);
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
