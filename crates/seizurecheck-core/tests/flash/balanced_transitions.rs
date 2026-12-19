//! The balanced transitions of a luminance flash failure: how many of the
//! transitions of its flash area lie in boxes where about as many pixels
//! turned brighter as darker in the same frame, see
//! `docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`.
//!
//! The frames are black and white at 30 frames per second, so every change
//! of a pixel is a transition and a pixel is in the flash area from its
//! seventh transition within one second on. A box is 16 pixels a side on
//! frames of 240 by 135, 32 on 480 by 270 and 8 on 120 by 68. Where a comment
//! does not derive a number, it comes from a model of the definition
//! outside this code base.

use std::num::NonZeroUsize;

use seizurecheck_core::analysis::{Analysis, BalancedTransitions, Failure, Limit, RuleSetResult};
use seizurecheck_core::rule_set::{FlashKind, ITU_R_BT1702_3, RULE_SETS, RuleSet, TRACE_2024};
use seizurecheck_core::viewing_condition::ViewingCondition;

use crate::fine_patterns::{frames_sized, noise};
use crate::motion_acceptance::in_lit_group;
use crate::support::{
    BLACK, Video, WHITE, analyse, analyse_frames_on_threads, in_block, layered, mask, toggling,
};
use crate::synchrony::CHANGES;

/// The interpretation a failure names when at least an eighth of its
/// transitions are balanced.
const MOTION_COUNTS_AS_FLASHING: &str = "motion-counts-as-flashing";

/// Frames of 240 by 135 pixels, an eighth of 1920 by 1080 a side.
const SMALL: (u32, u32) = (240, 135);

/// What ITU-R BT.1702-3 reports about a video with one luminance flash
/// failure.
#[derive(Debug, PartialEq, Eq)]
struct Reported {
    /// The first and the last frame of the failure.
    frames: (u64, u64),
    /// The transitions of the flash area over those frames.
    transitions: u64,
    /// Those of them in boxes that balance.
    balanced: u64,
    /// Whether the failure names the interpretation that motion counts as
    /// flashing.
    named: bool,
}

/// Whether `failure` names the interpretation.
fn names_it(failure: &Failure) -> bool {
    failure
        .interpretations()
        .any(|interpretation| interpretation.id == MOTION_COUNTS_AS_FLASHING)
}

/// Whether `result` lists the interpretation.
fn lists_it(result: &RuleSetResult) -> bool {
    result
        .interpretations
        .iter()
        .any(|interpretation| interpretation.id == MOTION_COUNTS_AS_FLASHING)
}

/// The analysis of `frames` frames of `width` by `height` pixels on
/// `threads` threads. `white` says for a frame, a column and a row whether
/// the pixel is white.
fn analysis_on_threads(
    (width, height): (u32, u32),
    frames: u64,
    white: impl Fn(u64, u64, u64) -> bool,
    rule_sets: &[RuleSet],
    threads: usize,
) -> Analysis {
    let columns = u64::from(width);
    analyse_frames_on_threads(
        ViewingCondition::Default,
        frames_sized(width, height, frames, |frame, index| {
            white(frame, index % columns, index / columns)
        }),
        rule_sets,
        NonZeroUsize::new(threads).expect("at least one thread"),
    )
}

/// What ITU-R BT.1702-3 reports about the one failure of `analysis`.
fn reported(analysis: &Analysis) -> Reported {
    let result = &analysis.results[0];
    let [failure] = result.failures[..] else {
        panic!("one failure expected, found {:?}", result.failures);
    };
    assert_eq!(failure.kind, FlashKind::Luminance);
    assert_eq!(failure.limit, Limit::Flashes);
    let BalancedTransitions {
        transitions,
        balanced,
        ..
    } = failure
        .balanced_transitions
        .expect("a failure with transitions");
    let named = names_it(&failure);
    assert_eq!(
        lists_it(result),
        named,
        "a rule set lists the interpretation when a failure names it, and only then"
    );
    Reported {
        frames: (failure.start.frame, failure.end.frame),
        transitions,
        balanced,
        named,
    }
}

/// What ITU-R BT.1702-3 reports about such frames, analysed on one thread.
fn itu_r(size: (u32, u32), frames: u64, white: impl Fn(u64, u64, u64) -> bool) -> Reported {
    reported(&analysis_on_threads(
        size,
        frames,
        white,
        &[ITU_R_BT1702_3],
        1,
    ))
}

/// Whether a light that changes every two frames is lit at `frame`.
fn lit(frame: u64) -> bool {
    (frame / 2) % 2 == 1
}

#[test]
fn a_flash_of_the_whole_frame_has_no_balanced_transition() {
    // The frame changes at every frame. Its seventh transition is at frame 7,
    // and each of the 13 frames from there on has 240 x 135 = 32,400
    // transitions of one direction.
    assert_eq!(
        itu_r(SMALL, 20, |frame, _, _| frame % 2 == 1),
        Reported {
            frames: (7, 19),
            transitions: 421_200,
            balanced: 0,
            named: false,
        }
    );
}

#[test]
fn lights_in_two_groups_that_are_lit_in_turn_balance_in_full() {
    // Squares of 4 pixels, a quarter of them in each group, so half of the
    // frame changes every two frames: 16,200 pixels, of which as many rise
    // as fall in every box but those of the last row, which is 7 pixels
    // high and holds one row of squares of the first group and three rows of
    // pixels of one of the second. Those boxes have 32 transitions one way
    // and 24 the other, a difference of a seventh. The seventh change is at
    // frame 14, and 13 changes lie from there to frame 39.
    assert_eq!(
        itu_r(SMALL, 40, |frame, column, row| {
            in_lit_group(column, row, 4, 2, (frame / 2) % 2)
        }),
        Reported {
            frames: (14, 39),
            transitions: 210_600,
            balanced: 210_600,
            named: true,
        }
    );
}

/// Whether the pixel at `column` and `row` is ink of bold text: square dots
/// of `side` pixels in a checkerboard, which cover half of every box whose
/// side is an even multiple of `side`.
fn ink(column: u64, row: u64, side: u64) -> bool {
    (column / side + row / side).is_multiple_of(2)
}

#[test]
fn text_that_flashes_against_its_background_balances_in_full() {
    // Black text on white turns into white text on black and back every two
    // frames, so the text and its background flash in opposite directions.
    // Every pixel changes, and in every box half of them turn brighter and
    // half darker, also in the last row of boxes, 7 pixels high, whose rows
    // of dots of 4 pixels hold as many ink as background pixels in 16
    // columns. The seventh change is at frame 14, and 13 changes of the whole
    // frame, 32,400 pixels each, lie from there to frame 39.
    assert_eq!(
        itu_r(SMALL, 40, |frame, column, row| {
            ink(column, row, 4) != lit(frame)
        }),
        Reported {
            frames: (14, 39),
            transitions: 421_200,
            balanced: 421_200,
            named: true,
        }
    );
}

#[test]
fn a_pan_across_a_texture_balances_for_the_most_part() {
    // Random blocks of 4 pixels that move 4 pixels to the left at every
    // frame. 85.2% of the transitions are balanced.
    assert_eq!(
        itu_r(SMALL, 40, |frame, column, row| {
            noise(0, (row / 4) * 4096 + (column + 4 * frame) / 4)
        }),
        Reported {
            frames: (11, 39),
            transitions: 437_940,
            balanced: 373_116,
            named: true,
        }
    );
}

#[test]
fn new_noise_in_every_frame_balances_for_the_most_part() {
    // Random blocks of 2 pixels, new in every frame. 83.5% of the
    // transitions are balanced.
    assert_eq!(
        itu_r(SMALL, 40, |frame, column, row| {
            noise(frame, (row / 2) * 4096 + column / 2)
        }),
        Reported {
            frames: (11, 39),
            transitions: 429_580,
            balanced: 358_506,
            named: true,
        }
    );
}

/// The first 128 rows of a small frame, 8 rows of 15 boxes. In each box the
/// first 10 rows and `more` pixels of the next are lit when the rest of the
/// box is dark, and both change every two frames.
fn boxes_split_in_two(more: u64) -> Reported {
    itu_r(SMALL, 40, move |frame, column, row| {
        let first_part = row % 16 < 10 || (row % 16 == 10 && column % 16 < more);
        row < 128 && first_part == lit(frame)
    })
}

#[test]
fn a_box_balances_when_its_directions_differ_by_a_quarter_or_less() {
    // 160 pixels of a box go one way and 96 the other: they differ by 64, a
    // quarter of 256. Each of the 13 changes has 240 x 128 = 30,720
    // transitions.
    assert_eq!(
        boxes_split_in_two(0),
        Reported {
            frames: (14, 39),
            transitions: 399_360,
            balanced: 399_360,
            named: true,
        }
    );
    // 161 against 95 differ by 66, more than a quarter.
    assert_eq!(
        boxes_split_in_two(1),
        Reported {
            frames: (14, 39),
            transitions: 399_360,
            balanced: 0,
            named: false,
        }
    );
}

/// The first 8 rows of boxes of a frame with boxes of `side` pixels: the
/// first `checkerboard` columns of boxes hold a checkerboard of squares of
/// `square` pixels that swaps its colours, and the `flash` columns next to
/// them flash as one area. With `one_more`, the first pixel of the row under
/// them flashes too. All change every two frames.
fn checkerboard_and_flash(
    side: u64,
    square: u64,
    (checkerboard, flash): (u64, u64),
    one_more: bool,
) -> impl Fn(u64, u64, u64) -> bool {
    move |frame, column, row| {
        if row < 8 * side && column < checkerboard * side {
            (column / square + row / square).is_multiple_of(2) == lit(frame)
        } else if row < 8 * side && column < (checkerboard + flash) * side {
            lit(frame)
        } else {
            one_more && column == 0 && row == 8 * side && lit(frame)
        }
    }
}

#[test]
fn a_failure_names_the_interpretation_from_one_eighth_on() {
    // 16 x 128 = 2,048 pixels of the checkerboard and seven times as many of
    // the area that flashes as one, half of the frame, at each of 13
    // changes: an eighth of 212,992.
    assert_eq!(
        itu_r(SMALL, 40, checkerboard_and_flash(16, 4, (1, 7), false)),
        Reported {
            frames: (14, 39),
            transitions: 212_992,
            balanced: 26_624,
            named: true,
        }
    );
    // One more pixel that flashes, 13 more transitions, and the balanced
    // ones are less than an eighth.
    assert_eq!(
        itu_r(SMALL, 40, checkerboard_and_flash(16, 4, (1, 7), true)),
        Reported {
            frames: (14, 39),
            transitions: 213_005,
            balanced: 26_624,
            named: false,
        }
    );
}

/// The numbers of threads the analysis is compared on. A frame is split into
/// bands of 16 rows, and 16 threads are more than the 5 bands of the smallest
/// frame here.
const THREADS: [usize; 4] = [1, 2, 3, 16];

#[test]
fn boxes_add_up_over_the_bands_of_a_frame_on_every_number_of_threads() {
    // Frames of 480 by 270 with boxes of 32 pixels, two bands high. In the
    // first 8 rows and 14 columns of boxes, the upper half of each box is
    // lit when the lower half is dark, so each band holds transitions of one
    // direction alone and a box balances only once its two bands are added:
    // 448 x 256 = 114,688 transitions at each of 13 changes.
    for threads in THREADS {
        let analysis = analysis_on_threads(
            (480, 270),
            40,
            |frame, column, row| row < 256 && column < 448 && (row % 32 < 16) == lit(frame),
            &[ITU_R_BT1702_3],
            threads,
        );
        assert_eq!(
            reported(&analysis),
            Reported {
                frames: (14, 39),
                transitions: 1_490_944,
                balanced: 1_490_944,
                named: true,
            },
            "{threads} threads"
        );
    }
}

#[test]
fn a_band_holds_boxes_of_several_rows_on_every_number_of_threads() {
    // Frames of 120 by 68 with boxes of 8 pixels, two rows of boxes to a
    // band: 56 x 64 = 3,584 pixels of the checkerboard and as many of the
    // area that flashes as one, at each of 13 changes.
    for threads in THREADS {
        let analysis = analysis_on_threads(
            (120, 68),
            40,
            checkerboard_and_flash(8, 2, (7, 7), false),
            &[ITU_R_BT1702_3],
            threads,
        );
        assert_eq!(
            reported(&analysis),
            Reported {
                frames: (14, 39),
                transitions: 93_184,
                balanced: 46_592,
                named: true,
            },
            "{threads} threads"
        );
    }
}

/// The luminance flash failures of each rule set seizurecheck has, with whether
/// the rule set lists the interpretation. Every rule set must have one.
fn luminance_flash_failures(analysis: &Analysis) -> Vec<(Vec<Failure>, bool)> {
    assert_eq!(analysis.results.len(), RULE_SETS.len());
    analysis
        .results
        .iter()
        .map(|result| {
            let failures: Vec<Failure> = result
                .failures
                .iter()
                .copied()
                .filter(|failure| {
                    failure.kind == FlashKind::Luminance && failure.limit != Limit::SceneChanges
                })
                .collect();
            assert!(
                !failures.is_empty(),
                "{:?} has no luminance flash failure",
                result.rule_set.id
            );
            (failures, lists_it(result))
        })
        .collect()
}

#[test]
fn every_rule_set_finds_no_balanced_transition_in_a_flash_of_the_whole_frame() {
    let analysis = analysis_on_threads(SMALL, 45, |frame, _, _| frame % 2 == 1, &RULE_SETS, 1);
    for (failures, listed) in luminance_flash_failures(&analysis) {
        for failure in failures {
            let balanced = failure
                .balanced_transitions
                .expect("a failure with transitions");
            assert_eq!(balanced.balanced, 0, "{failure:?}");
            assert!(!names_it(&failure), "{failure:?}");
        }
        assert!(!listed);
    }
}

#[test]
fn every_rule_set_finds_lights_that_are_lit_in_turn_balanced_in_full() {
    // Squares of 2 pixels on frames of 480 by 270, which every rule set
    // fails. A box of 32 pixels holds as many squares of each group. The
    // last row of boxes is 14 pixels high and holds four rows of squares of
    // one group and three of the other, a difference of a seventh.
    let analysis = analysis_on_threads(
        (480, 270),
        60,
        |frame, column, row| in_lit_group(column, row, 2, 2, (frame / 2) % 2),
        &RULE_SETS,
        1,
    );
    for (failures, listed) in luminance_flash_failures(&analysis) {
        for failure in failures {
            let balanced = failure
                .balanced_transitions
                .expect("a failure with transitions");
            assert_eq!(balanced.balanced, balanced.transitions, "{failure:?}");
            assert!(names_it(&failure), "{failure:?}");
        }
        assert!(listed);
    }
}

#[test]
fn every_rule_set_names_the_interpretation_on_text_that_flashes_against_its_background() {
    // Dots of 2 pixels on frames of 480 by 270, inverted every two frames.
    // A box of 32 pixels holds as many ink as background pixels, and so does
    // the last row of boxes, 14 pixels high.
    let analysis = analysis_on_threads(
        (480, 270),
        60,
        |frame, column, row| ink(column, row, 2) != lit(frame),
        &RULE_SETS,
        1,
    );
    for (failures, listed) in luminance_flash_failures(&analysis) {
        for failure in failures {
            let balanced = failure
                .balanced_transitions
                .expect("a failure with transitions");
            assert_eq!(balanced.balanced, balanced.transitions, "{failure:?}");
            assert!(names_it(&failure), "{failure:?}");
        }
        assert!(listed);
    }
}

#[test]
fn a_red_flash_failure_has_no_balanced_transitions() {
    // (205, 78, 78) is a saturated red, and (25, 134, 134) is as bright and
    // far from it, so the changes are red flashes and no luminance flashes.
    let red = Video::full_frame(
        (30, 1),
        toggling(
            [205, 78, 78],
            [25, 134, 134],
            &[2, 3, 4, 5, 6, 7, 8, 9, 10],
            40,
        ),
    );
    let analysis = analyse(&red.definition(), &RULE_SETS);
    for result in &analysis.results {
        assert!(!result.failures.is_empty(), "{:?}", result.rule_set.id);
        for failure in &result.failures {
            assert_eq!(failure.kind, FlashKind::Red);
            assert_eq!(failure.balanced_transitions, None);
        }
        assert!(!lists_it(result));
    }
}

#[test]
fn a_failure_for_scene_changes_has_no_balanced_transitions() {
    // Four changes of the whole frame are two flashes, which the flash limit
    // allows, and four scene changes, one more than the NHK/JBA guideline
    // allows within one second.
    let cuts = Video {
        width: 10,
        height: 10,
        area_pixels: 100,
        ..Video::full_frame((30, 1), toggling(BLACK, WHITE, &[2, 4, 6, 8], 72))
    };
    let result = crate::nhk_jba::result(&cuts.definition());
    let [failure] = result.failures[..] else {
        panic!("one failure expected, found {:?}", result.failures);
    };
    assert_eq!(failure.limit, Limit::SceneChanges);
    assert_eq!(failure.balanced_transitions, None);
    assert!(!lists_it(&result));
}

/// The balanced transitions of the one luminance flash failure under the
/// Trace Center 2024 proposal of frames of 1920 by 1080, where a patch of
/// `pixels` pixels changes at the 7 frames of [`CHANGES`] and so fails. Two
/// areas of 43,264 pixels, a quarter of a window of 416 by 416, change with
/// it in the same direction, the first at the first 3 of these frames and
/// the second at the last 4, so the synchrony gate admits each transition of
/// the patch while the areas stay under the count.
fn trace_patch(pixels: u32) -> Option<BalancedTransitions> {
    let frames = CHANGES[6] + 6;
    let block = |top, pixels| {
        mask(1920, 1080, move |column, row| {
            in_block((600, top), 416, pixels, column, row)
        })
    };
    let definition = layered(
        (30, 1),
        vec![
            (
                block(400, 43_264),
                toggling(BLACK, WHITE, &CHANGES[..3], frames),
            ),
            (
                block(504, 43_264),
                toggling(WHITE, BLACK, &CHANGES[3..], frames),
            ),
            (block(608, pixels), toggling(BLACK, WHITE, &CHANGES, frames)),
        ],
    );
    let analysis = analyse(&definition, &[TRACE_2024]);
    let [failure] = analysis.results[0].failures[..] else {
        panic!("one failure expected, found {:?}", analysis.results[0]);
    };
    assert_eq!(failure.kind, FlashKind::Luminance);
    assert!(!names_it(&failure));
    failure.balanced_transitions
}

#[test]
fn a_failure_with_fewer_transitions_than_a_box_has_pixels_has_no_balanced_transitions() {
    // The patch's seventh transition is the only one of the failure, all in
    // one direction. A box is 128 x 128 = 16,384 pixels at 1920 by 1080.
    assert_eq!(
        trace_patch(16_384),
        Some(BalancedTransitions {
            transitions: 16_384,
            balanced: 0,
            motion: 0,
        })
    );
    assert_eq!(trace_patch(16_383), None);
}

#[test]
fn motion_share_distinguishes_a_panned_texture_from_lights_lit_in_turn() {
    // Random 4-pixel blocks panned 4 pixels per frame never repeat within five steps,
    // so almost every transition in the flash area is explained by motion.
    let pan = analysis_on_threads(
        SMALL,
        40,
        |frame, column, row| noise(0, (row / 4) * 4096 + (column + 4 * frame) / 4),
        &[ITU_R_BT1702_3],
        1,
    );
    let [pan_failure] = pan.results[0].failures[..] else {
        panic!("one failure expected, found {:?}", pan.results[0].failures);
    };
    let pan_bt = pan_failure
        .balanced_transitions
        .expect("pan failure has balanced transitions");
    assert!(
        pan_bt.motion * 100 >= pan_bt.transitions * 90,
        "expected panned texture motion share near 100%, got {pan_bt:?}"
    );
    // The same video analysed on 4 threads produces the exact same counts.
    let pan_par = analysis_on_threads(
        SMALL,
        40,
        |frame, column, row| noise(0, (row / 4) * 4096 + (column + 4 * frame) / 4),
        &[ITU_R_BT1702_3],
        4,
    );
    assert_eq!(
        pan_par.results[0].failures[0].balanced_transitions,
        Some(pan_bt),
    );

    // Lights in two groups lit in turn fail with balanced transitions, but none are motion.
    let lights = analysis_on_threads(
        SMALL,
        40,
        |frame, column, row| in_lit_group(column, row, 4, 2, (frame / 2) % 2),
        &[ITU_R_BT1702_3],
        1,
    );
    let [lights_failure] = lights.results[0].failures[..] else {
        panic!(
            "one failure expected, found {:?}",
            lights.results[0].failures
        );
    };
    let lights_bt = lights_failure
        .balanced_transitions
        .expect("lights failure has balanced transitions");
    assert_eq!(
        lights_bt.motion, 0,
        "lights lit in turn are not motion: {lights_bt:?}"
    );
}
