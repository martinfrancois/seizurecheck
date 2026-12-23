//! Rule 2: inversions that take longer than 66 ms. The guideline limits
//! inversions of the picture and abrupt scene changes, and only the scene
//! changes have to be abrupt. So an inversion counts however long it takes,
//! together with the scene changes, and a slow change in one direction or to
//! a new picture does not, see ADR 0530.
//!
//! The changes of `scene_changes.rs` take one frame. Those here take steps of
//! at most 40 cd/m2 that are more than 66 ms apart, so none of them is a
//! scene change within 66 ms unless a test says otherwise. Each pixel changes
//! at most four times within a second, two flashes, which rule 1 allows.

use seizurecheck_core::analysis::{Limit, Verdict};
use seizurecheck_core::rule_set::NHK_JBA_2020;
use seizurecheck_testgen::{ColourEncoding, FILM, PAL, VideoDefinition};

use super::{Broken, Found, THIRTY, areas, found_in, result, steps};
use crate::support::{BLACK, CONTENTS, analyse, grey, in_content, layered, mask, toggling};

/// What the rule set finds and the frame at which its failure of rule 2
/// starts.
type FoundFrom = (Found, Option<u64>);

const NOTHING: FoundFrom = (Found::Nothing, None);

fn broke_rule_2_from(frame: u64) -> FoundFrom {
    (Found::Broke(vec![Broken::SceneChanges]), Some(frame))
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

/// The greys of a pixel that takes `path` from its first grey to its last at
/// the first of `changes`, back at the second, and so on. The first step
/// comes at the change and the others `apart` frames after one another. A
/// pixel that `starts_bright` goes the other way.
fn along(
    path: &[u16],
    apart: usize,
    changes: &[usize],
    starts_bright: bool,
    frames: usize,
) -> Vec<[u16; 3]> {
    let last = path.len() - 1;
    (0..frames)
        .map(|frame| {
            let so_far = changes.iter().filter(|&&change| change <= frame).count();
            let gone = match so_far.checked_sub(1) {
                Some(latest) => ((frame - changes[latest]) / apart + 1).min(last),
                None => 0,
            };
            let from_the_start = if so_far == 0 || so_far % 2 == 1 {
                gone
            } else {
                last - gone
            };
            grey(
                path[if starts_bright {
                    last - from_the_start
                } else {
                    from_the_start
                }],
            )
        })
        .collect()
}

/// A ten by ten frame whose first `rising` pixels start dark and whose next
/// `falling` start bright, and that take `path` as [`along`] says. The rest
/// is black.
fn inversions(
    (rising, falling): (usize, usize),
    path: &[u16],
    apart: usize,
    changes: &[usize],
    frame_rate: (u32, u32),
    frames: usize,
) -> VideoDefinition {
    let pixels = |from: usize, to: usize| {
        mask(10, 10, move |column, row| {
            (from..to).contains(&usize::try_from(10 * row + column).expect("a small frame"))
        })
    };
    layered(
        frame_rate,
        vec![
            (
                pixels(0, rising),
                along(path, apart, changes, false, frames),
            ),
            (
                pixels(rising, rising + falling),
                along(path, apart, changes, true, frames),
            ),
        ],
    )
}

/// 8-bit sRGB greys 0, 91 and 127: 0, 20.92 and 42.45 cd/m2.
const TWO_STEPS: [u16; 3] = [0, 91, 127];

const HALVES: (usize, usize) = (50, 50);

/// Four seconds at 24 frames per second in which the two halves of the frame
/// swap the ends of `path` every `every` frames.
fn swapping_every(every: usize, path: &[u16], apart: usize) -> FoundFrom {
    let changes: Vec<usize> = (every..96).step_by(every).collect();
    found_from(&inversions(HALVES, path, apart, &changes, FILM.pair(), 96))
}

#[test]
fn four_inversions_a_second_fail_however_long_each_takes() {
    // In one step, and in two steps 125 ms apart. The change of the picture
    // passes 40 cd/m2 with its last step, 3 frames after the first, so the
    // fourth inversion is at frame 27.
    assert_eq!(swapping_every(6, &[0, 127], 1), broke_rule_2_from(24));
    assert_eq!(swapping_every(6, &TWO_STEPS, 3), broke_rule_2_from(27));
    // To grey 197, 111.67 cd/m2, in one step, and in three of about 37
    // cd/m2 that are 83 ms apart: two of them pass 40 cd/m2.
    assert_eq!(swapping_every(6, &[0, 197], 1), broke_rule_2_from(24));
    assert_eq!(
        swapping_every(6, &[0, 119, 164, 197], 2),
        broke_rule_2_from(26)
    );
    // In a ramp of steps of about 10 cd/m2, one at each frame.
    assert_eq!(
        swapping_every(6, &[0, 66, 91, 110, 127], 1),
        broke_rule_2_from(27)
    );
}

#[test]
fn three_slow_inversions_a_second_pass() {
    // The fourth comes exactly one second after the first.
    assert_eq!(swapping_every(8, &TWO_STEPS, 3), NOTHING);
    assert_eq!(swapping_every(8, &[0, 119, 164, 197], 2), NOTHING);
}

/// Frames at which the halves of the frame start to swap at 30 frames per
/// second: four times within a second.
const FOUR: [usize; 4] = [7, 14, 21, 28];

/// What the rule set finds when `parts` of a ten by ten frame swap the ends
/// of `path` at `changes`, in steps 3 frames, 100 ms, apart.
fn slowly(parts: (usize, usize), path: &[u16], changes: &[usize]) -> FoundFrom {
    found_from(&inversions(parts, path, 3, changes, THIRTY, 90))
}

#[test]
fn the_first_of_four_slow_inversions_counts_with_the_one_that_undoes_it() {
    // The picture inverts only at the second change, and the first was one
    // half of that inversion. The fourth is at frame 28 + 3.
    assert_eq!(slowly(HALVES, &TWO_STEPS, &FOUR), broke_rule_2_from(31));
    assert_eq!(slowly(HALVES, &TWO_STEPS, &FOUR[..3]), NOTHING);
}

#[test]
fn a_slow_inversion_has_the_strength_of_a_scene_change() {
    // Grey 123 is 39.61 cd/m2 and grey 124 is 40.31. At grey 123 the second
    // step is under 20 cd/m2, so the whole frame is lit halfway through each
    // change, which draws the warning of a possible flash on a moving object.
    let weaker = result(&inversions(HALVES, &[0, 91, 123], 3, &FOUR, THIRTY, 90));
    assert_eq!((weaker.verdict, weaker.failures), (Verdict::Pass, vec![]));
    let stronger = result(&inversions(HALVES, &[0, 91, 124], 3, &FOUR, THIRTY, 90));
    let [failure] = &stronger.failures[..] else {
        panic!("one failure, not {:?}", stronger.failures);
    };
    assert_eq!(
        (failure.limit, failure.start.frame),
        (Limit::SceneChanges, 31)
    );
}

#[test]
fn a_slow_inversion_has_the_area_of_a_scene_change() {
    assert_eq!(slowly((40, 39), &TWO_STEPS, &FOUR), NOTHING);
    assert_eq!(slowly((40, 40), &TWO_STEPS, &FOUR), broke_rule_2_from(31));
}

#[test]
fn a_slow_change_in_one_direction_does_not_count() {
    // 80% of the frame go the same way each time: a slow scene change, which
    // is not abrupt, and no inversion. With 79% neither direction is most of
    // the frame.
    for parts in [(100, 0), (0, 100), (80, 20), (20, 80)] {
        assert_eq!(slowly(parts, &TWO_STEPS, &FOUR), NOTHING, "{parts:?}");
    }
    for parts in [(79, 21), (21, 79)] {
        assert_eq!(
            slowly(parts, &TWO_STEPS, &FOUR),
            broke_rule_2_from(31),
            "{parts:?}"
        );
    }
}

/// 8-bit sRGB greys 0, 91, 127, 156 and 180: 0, 20.92, 42.45, 66.49 and 91.28
/// cd/m2. Every second one is more than 40 cd/m2 from the next.
const STAIRS: [u16; 5] = [0, 91, 127, 156, 180];

/// Four quarters of the frame go through the pictures of `quarters`, levels
/// of 0, 1 and 2 that stand for 0, 42.45 and 91.28 cd/m2, one every 7 frames.
/// Each change takes two steps `apart` frames apart, or one step for `None`.
fn pictures(quarters: [[usize; 5]; 4], apart: Option<usize>) -> FoundFrom {
    let colours = |levels: [usize; 5]| {
        let mut changes = vec![(0, grey(STAIRS[2 * levels[0]]))];
        for (index, pair) in levels.windows(2).enumerate() {
            let start = FOUR[index];
            if let Some(apart) = apart {
                changes.push((start, grey(STAIRS[pair[0] + pair[1]])));
                changes.push((start + apart, grey(STAIRS[2 * pair[1]])));
            } else {
                changes.push((start, grey(STAIRS[2 * pair[1]])));
            }
        }
        steps(BLACK, &changes, 90)
    };
    found_from(&areas(
        (10, 10),
        BLACK,
        quarters
            .into_iter()
            .map(|levels| (25, colours(levels)))
            .collect(),
    ))
}

#[test]
fn a_slow_change_to_a_new_picture_does_not_count() {
    // In every change half the frame rises and half falls, and half of the
    // pixels go the way they went before. Four abrupt ones fail.
    let new_pictures = [
        [0, 1, 2, 1, 0],
        [1, 2, 1, 0, 1],
        [2, 1, 0, 1, 2],
        [1, 0, 1, 2, 1],
    ];
    assert_eq!(pictures(new_pictures, None), broke_rule_2_from(28));
    assert_eq!(pictures(new_pictures, Some(3)), NOTHING);
}

#[test]
fn two_pictures_that_slowly_take_turns_are_inversions() {
    // Each change undoes the one before it on every pixel, whatever greys
    // the pixels go between.
    let two_pictures = [
        [0, 1, 0, 1, 0],
        [1, 2, 1, 2, 1],
        [2, 1, 2, 1, 2],
        [1, 0, 1, 0, 1],
    ];
    assert_eq!(pictures(two_pictures, Some(3)), broke_rule_2_from(31));
}

#[test]
fn a_change_that_goes_on_the_same_way_is_one_inversion() {
    // Three steps, each more than 40 cd/m2 from the ends: the last two pass
    // 40 cd/m2 and belong to one change. Four changes in three steps fail
    // and three pass.
    let three_steps = [0, 119, 164, 197];
    let at =
        |changes: &[usize]| found_from(&inversions(HALVES, &three_steps, 3, changes, THIRTY, 90));
    assert_eq!(at(&[7, 16, 25]), NOTHING);
    assert_eq!(at(&[2, 11, 20, 29]), broke_rule_2_from(32));
}

/// The limit and the first frame of each failure when the halves of the frame
/// swap black and white at `changes`, one step of `dissolve` a frame at 24
/// frames per second. The whole frame is lit halfway through, which draws the
/// warning of a possible flash on a moving object.
fn dissolving(dissolve: &[u16], changes: &[usize]) -> Vec<(Limit, u64)> {
    let video = inversions(HALVES, dissolve, 1, changes, FILM.pair(), 96);
    let failures = result(&video).failures.into_iter();
    failures
        .map(|failure| (failure.limit, failure.start.frame))
        .collect()
}

/// From black to white in six frames: past 40 cd/m2 since the turning point
/// at the third frame, and within 66 ms at the fourth.
const DISSOLVE: [u16; 7] = [0, 42, 85, 128, 170, 212, 255];

#[test]
fn an_inversion_that_becomes_a_scene_change_counts_once() {
    assert_eq!(dissolving(&DISSOLVE, &[5, 11, 17]), []);
    assert_eq!(
        dissolving(&DISSOLVE, &[5, 11, 17, 23]),
        [(Limit::SceneChanges, 25)]
    );
}

#[test]
fn three_dissolves_a_second_pass_where_the_first_is_a_scene_change_only() {
    // Only the changes that undo another one count as slow inversions, so the
    // first counts as a scene change, one frame later in its dissolve.
    let every_eighth: Vec<usize> = (12..80).step_by(8).collect();
    assert_eq!(dissolving(&DISSOLVE, &every_eighth), []);
}

#[test]
fn a_long_dissolve_counts_once_however_late_it_becomes_a_scene_change() {
    // Two a second, each of eight frames, that pass 40 cd/m2 within 66 ms more
    // than 66 ms after they pass it since their turning point.
    let long = [80, 102, 124, 146, 168, 189, 211, 233, 255];
    let every_twelfth: Vec<usize> = (12..84).step_by(12).collect();
    assert_eq!(dissolving(&long, &every_twelfth), []);
}

#[test]
fn slow_inversions_fail_no_steady_dissolve_of_three_a_second() {
    let id = "an-inversion-counts-however-long-it-takes";
    for rate in [24_u32, 25, 30, 50, 60] {
        for swaps in [2, 3] {
            let every = usize::try_from(rate.div_ceil(swaps)).expect("small");
            let frames = usize::try_from(4 * rate).expect("small");
            let changes: Vec<usize> = (every..frames).step_by(every).collect();
            for last in 1..=u16::try_from(every).expect("small") {
                let dissolve: Vec<u16> = (0..=last).map(|step| 255 * step / last).collect();
                let video = inversions(HALVES, &dissolve, 1, &changes, (rate, 1), frames);
                let result = result(&video);
                for failure in &result.failures {
                    assert!(
                        !result
                            .rests_on(failure.lenient)
                            .any(|interpretation| interpretation.id == id),
                        "{last} frames, {swaps} a second at {rate}: {failure:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_scene_change_that_goes_on_after_a_slow_inversion_counts_by_itself() {
    // An inversion in one frame, a slow one that ends at frame 15, a cut that
    // goes on the same way at frame 23, and an inversion in one frame. Each
    // is more than 40 cd/m2, and at most three of them pass.
    let half = |levels: [usize; 6], last: usize| {
        let times = [0, 7, 12, 15, 23, 29];
        let changes: Vec<_> = times
            .into_iter()
            .zip(levels.map(|level| grey(STAIRS[level])))
            .take(last)
            .collect();
        steps(BLACK, &changes, 90)
    };
    let video = |last| {
        areas(
            (10, 10),
            BLACK,
            vec![
                (50, half([0, 4, 3, 2, 0, 4], last)),
                (50, half([4, 0, 1, 2, 4, 0], last)),
            ],
        )
    };
    assert_eq!(found_from(&video(5)), NOTHING);
    assert_eq!(found_from(&video(6)), broke_rule_2_from(29));
}

#[test]
fn slow_inversions_count_together_with_scene_changes() {
    // Two inversions in one frame and two in two steps, in either order.
    let half = |starts_bright: bool, abrupt_first: bool| {
        let ends = |bright: bool| grey(if bright == starts_bright { 0 } else { 127 });
        let half_way = grey(91);
        let changes = if abrupt_first {
            vec![
                (0, ends(true)),
                (7, ends(false)),
                (14, ends(true)),
                (21, half_way),
                (24, ends(false)),
                (28, half_way),
                (31, ends(true)),
            ]
        } else {
            vec![
                (0, ends(true)),
                (7, half_way),
                (10, ends(false)),
                (14, half_way),
                (17, ends(true)),
                (21, ends(false)),
                (28, ends(true)),
            ]
        };
        steps(BLACK, &changes, 90)
    };
    for (abrupt_first, fourth) in [(true, 31), (false, 28)] {
        let video = areas(
            (10, 10),
            BLACK,
            vec![
                (50, half(false, abrupt_first)),
                (50, half(true, abrupt_first)),
            ],
        );
        assert_eq!(found_from(&video), broke_rule_2_from(fourth));
    }
}

#[test]
fn slow_inversions_count_at_every_frame_rate() {
    // Four inversions a quarter of a second apart, in two steps an eighth of
    // a second apart, or the next frame after it.
    for rate in [24_u32, 25, 30, 48, 50, 60, 120] {
        let frame = |eighths: u32| usize::try_from((rate * eighths).div_ceil(8)).expect("small");
        let changes: Vec<usize> = [2, 4, 6, 8].map(frame).to_vec();
        let frames = usize::try_from(3 * rate).expect("small");
        let at = |changes: &[usize]| {
            found_from(&inversions(
                HALVES,
                &TWO_STEPS,
                frame(1),
                changes,
                (rate, 1),
                frames,
            ))
        };
        let fourth = u64::try_from(changes[3] + frame(1)).expect("small");
        assert_eq!(at(&changes), broke_rule_2_from(fourth), "{rate}");
        assert_eq!(at(&changes[..3]), NOTHING, "{rate}");
    }
}

#[test]
fn slow_inversions_count_on_every_kind_of_content() {
    // Black, about 20 and about 42 cd/m2 in the code values of each kind.
    let paths = |encoding| match encoding {
        ColourEncoding::Srgb => TWO_STEPS,
        ColourEncoding::Bt709Video => [16, 100, 132],
        ColourEncoding::Bt2100Pq => [64, 377, 440],
        ColourEncoding::Bt2100Hlg => [64, 362, 470],
    };
    for content in CONTENTS {
        let path = paths(content.encoding);
        let at = |changes: &[usize]| {
            let video = inversions(HALVES, &path, 3, changes, PAL.pair(), 75);
            found_from(&in_content(video, content, PAL.pair(), content.black))
        };
        // The fourth change starts at frame 24 of 25 a second.
        let changes = [6, 12, 18, 24];
        assert_eq!(at(&changes), broke_rule_2_from(27), "{content:?}");
        assert_eq!(at(&changes[..3]), NOTHING, "{content:?}");
    }
}

#[test]
fn a_failure_of_slow_inversions_rests_on_that_reading() {
    let id = "an-inversion-counts-however-long-it-takes";
    let rests_on_it = |definition: &VideoDefinition| {
        let analysis = analyse(definition, &[NHK_JBA_2020]);
        let result = &analysis.results[0];
        assert_eq!(result.verdict, Verdict::Fail);
        let rests = result
            .rests_on(result.failures[0].lenient)
            .any(|interpretation| interpretation.id == id);
        (rests, result.verdict_under_lenient_readings)
    };
    let slow = inversions(HALVES, &TWO_STEPS, 3, &FOUR, THIRTY, 90);
    assert_eq!(rests_on_it(&slow), (true, Verdict::Pass));
    let abrupt = areas(
        (10, 10),
        BLACK,
        vec![
            (50, toggling(BLACK, grey(127), &FOUR, 90)),
            (50, toggling(grey(127), BLACK, &FOUR, 90)),
        ],
    );
    assert_eq!(rests_on_it(&abrupt), (false, Verdict::Fail));
}
