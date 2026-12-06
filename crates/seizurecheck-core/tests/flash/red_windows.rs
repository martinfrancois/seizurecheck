//! Red flashes under WCAG 2.3.1 and the Trace Center 2024 proposal. A red
//! flash has the window, the admission rule and the merge interval of the
//! rule set's luminance flash, and a count of its own.
//!
//! The flashes here change between the grey (127, 127, 127), 42.45 cd/m2,
//! and the red primary, 42.52 cd/m2: a red transition and no luminance
//! transition. All frames are 1920 by 1080 pixels, where a quarter of the
//! WCAG window is 21,824 pixels and a quarter of the Trace window 43,264.

use seizurecheck_core::analysis::Bounds;
use seizurecheck_core::rule_set::FlashKind::{Luminance, Red};
use seizurecheck_core::rule_set::{FlashKind, ITU_R_BT1702_3, TRACE_2024, WCAG_2_3_1};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::VideoDefinition;

use crate::support::{
    BLACK, BOTH_FAIL, BOTH_PASS, Fail, GREY, ONLY_WCAG_FAILS, Pass, RED, WHITE, analyse,
    block_showing, checkerboard, kinds_under, toggling, verdicts_of, windowed_verdicts,
};
use crate::synchrony::{CHANGES, two_areas_between};

/// A block that changes between grey and red seven times within a quarter
/// of a second and then stays for a second.
fn red_block(at: (u32, u32), row_width: u32, pixels: u32) -> VideoDefinition {
    let colours = toggling(GREY, RED, &[2, 3, 4, 5, 6, 7, 8], 40);
    block_showing((1920, 1080), at, row_width, pixels, colours)
}

#[test]
fn a_red_area_of_exactly_a_quarter_of_the_wcag_window_passes_and_one_pixel_more_fails() {
    // 64 rows of 341 pixels are 21,824.
    assert_eq!(
        windowed_verdicts(&red_block((700, 500), 341, 21_824)),
        BOTH_PASS
    );
    let one_more = red_block((700, 500), 341, 21_825);
    assert_eq!(windowed_verdicts(&one_more), ONLY_WCAG_FAILS);

    let analysis = analyse(&one_more, &[WCAG_2_3_1]);
    let [failure] = analysis.results[0].failures[..] else {
        panic!("one failure expected");
    };
    assert_eq!(failure.kind, Red);
    assert_eq!(failure.clause, "general flash and red flash thresholds");
    assert_eq!((failure.start.frame, failure.end.frame), (8, 31));
    assert_eq!(
        (failure.area_pixels, failure.region_pixels),
        (21_825, 87_296)
    );
    assert_eq!(
        failure.window,
        Some(Bounds {
            left: 700,
            top: 309,
            right: 1041,
            bottom: 565,
        })
    );
}

#[test]
fn a_red_area_of_exactly_a_quarter_of_the_trace_window_fails_and_one_pixel_less_passes() {
    // 104 rows of 416 pixels are 43,264. A WCAG window holds 341 of the
    // columns, more than a quarter of it.
    let exactly = red_block((1_000, 300), 416, 43_264);
    assert_eq!(windowed_verdicts(&exactly), BOTH_FAIL);
    assert_eq!(
        windowed_verdicts(&red_block((1_000, 300), 416, 43_263)),
        ONLY_WCAG_FAILS
    );

    let analysis = analyse(&exactly, &[TRACE_2024]);
    let [failure] = analysis.results[0].failures[..] else {
        panic!("one failure expected");
    };
    assert_eq!(failure.kind, Red);
    assert_eq!(failure.clause, "main provision, red transitions");
    assert_eq!((failure.start.frame, failure.end.frame), (8, 31));
    assert_eq!(
        (failure.area_pixels, failure.region_pixels),
        (43_264, 173_056)
    );
    assert_eq!(failure.window, None);
}

/// The verdict of the Trace Center 2024 proposal on two red areas of half a
/// quarter of the window each, the second `late` frames after the first.
fn two_red_halves(frame_rate: (u32, u32), late: usize) -> Vec<FlashKind> {
    let halves = [(GREY, RED), (GREY, RED)];
    let definition = two_areas_between(frame_rate, &CHANGES, late, halves, 21_632);
    kinds_under(&definition, &TRACE_2024)
}

#[test]
fn red_areas_in_step_add_up_to_a_quarter_of_the_window() {
    assert_eq!(two_red_halves((30, 1), 0), [Red]);
    // One frame is 33.3 ms at 30 frames per second.
    assert_eq!(two_red_halves((30, 1), 1), []);
}

#[test]
fn a_red_area_that_changed_33_ms_ago_is_out_of_step_at_60_frames_per_second() {
    // One frame is 16.7 ms and two are 33.3 ms. The first area is still red
    // when the second turns red two frames later, and its change two frames
    // ago is inside the 66 ms a red transition looks back. It has no
    // transition at that frame, because its colour did not change there.
    assert_eq!(two_red_halves((60, 1), 1), [Red]);
    assert_eq!(two_red_halves((60, 1), 2), []);
}

#[test]
fn a_luminance_area_and_a_red_area_in_step_do_not_add_up() {
    // Half a quarter of the Trace window changes between black and white and
    // the other half between grey and red, in the same frames. Each kind has
    // a count and an area of its own under both rule sets.
    let mixed = [(BLACK, WHITE), (GREY, RED)];
    let definition = two_areas_between((30, 1), &CHANGES, 0, mixed, 21_632);
    assert_eq!(windowed_verdicts(&definition), BOTH_PASS);
    // With both halves between black and red, each half has both kinds.
    let both = [(BLACK, RED), (BLACK, RED)];
    let definition = two_areas_between((30, 1), &CHANGES, 0, both, 21_632);
    assert_eq!(windowed_verdicts(&definition), BOTH_FAIL);
    assert_eq!(kinds_under(&definition, &TRACE_2024), [Luminance, Red]);
    assert_eq!(kinds_under(&definition, &WCAG_2_3_1), [Luminance, Red]);
}

#[test]
fn a_fine_checkerboard_of_grey_and_red_does_not_count_under_wcag() {
    let itu_r_and_wcag = |side| {
        verdicts_of(
            ViewingCondition::Default,
            &checkerboard(GREY, RED, side),
            &[ITU_R_BT1702_3, WCAG_2_3_1],
        )
    };
    // Squares of 2 pixels are below 0.1 degree, squares of 4 pixels are not.
    assert_eq!(itu_r_and_wcag(2), [Fail, Pass]);
    assert_eq!(itu_r_and_wcag(4), [Fail, Fail]);
}
