//! A stated viewing condition: the caller gives the screen's width and
//! height and the viewing distance in millimetres, and the analysis sizes
//! the window for a 10 degree field of view on that screen.
//!
//! The window is the square with the area of a 10 degree circle seen
//! head-on. Its side is `sqrt(pi) * tan(5 degrees)` = 0.15507 times the
//! viewing distance, in pixels of the frame as the screen shows it, rounded
//! down. The sizes here were worked out outside this code base in 60-digit
//! decimal arithmetic.

use seizurecheck_core::analysis::{AnalysisError, Analyzer, RuleSetResult, Window};
use seizurecheck_core::rule_set::{RULE_SETS, RuleSet, TRACE_2024, WCAG_2_3_1};
use seizurecheck_core::viewing_condition::{ViewingCondition, ViewingConditionError};
use seizurecheck_testgen::VideoDefinition;

use crate::support::{
    BLACK, BROADCAST, Fail, Pass, WHITE, WINDOWED, WindowedVerdicts, analyse, analyse_under,
    checkerboard, flashing_block, format_of, verdicts_of,
};

/// A screen of 23 inches across at 16:9, seen from 711 mm: the screen the
/// Trace Center 2024 proposal derives its window of 416 pixels from.
fn desktop() -> ViewingCondition {
    ViewingCondition::stated(509, 286, 711).expect("a screen and a distance")
}

/// A screen of one metre by one metre, seen from two metres. A frame of
/// 1000 by 1000 pixels has one pixel per millimetre on it.
fn square_metre() -> ViewingCondition {
    ViewingCondition::stated(1_000, 1_000, 2_000).expect("a screen and a distance")
}

fn windowed(viewing_condition: ViewingCondition, definition: &VideoDefinition) -> WindowedVerdicts {
    verdicts_of(viewing_condition, definition, &WINDOWED)
}

fn windows(viewing_condition: ViewingCondition, definition: &VideoDefinition) -> [Window; 2] {
    let analysis = analyse_under(viewing_condition, definition, &WINDOWED);
    [0, 1].map(|index| {
        analysis.results[index]
            .window
            .expect("a rule set that measures windows")
    })
}

const fn square(side: u32) -> Window {
    Window {
        width: side,
        height: side,
    }
}

#[test]
fn a_screen_needs_a_size_and_a_distance() {
    assert_eq!(
        ViewingCondition::stated(0, 286, 711),
        Err(ViewingConditionError::EmptyScreen)
    );
    assert_eq!(
        ViewingCondition::stated(509, 0, 711),
        Err(ViewingConditionError::EmptyScreen)
    );
    assert_eq!(
        ViewingCondition::stated(509, 286, 0),
        Err(ViewingConditionError::NoDistance)
    );
    assert_eq!(
        ViewingConditionError::EmptyScreen.to_string(),
        "the screen needs a width and a height above 0 mm"
    );
    assert_eq!(
        ViewingConditionError::NoDistance.to_string(),
        "the viewing distance must be above 0 mm"
    );
}

#[test]
fn the_result_records_the_viewing_condition() {
    let definition = flashing_block((1920, 1080), (0, 0), 416, 1);
    let default = analyse(&definition, &RULE_SETS);
    assert_eq!(default.viewing_condition, ViewingCondition::Default);
    assert!(!default.viewing_condition.is_stated());

    let stated = analyse_under(desktop(), &definition, &RULE_SETS);
    assert_eq!(stated.viewing_condition, desktop());
    let ViewingCondition::Stated(screen) = stated.viewing_condition else {
        panic!("a stated viewing condition expected");
    };
    assert_eq!(
        (
            screen.screen_width_mm(),
            screen.screen_height_mm(),
            screen.viewing_distance_mm()
        ),
        (509, 286, 711)
    );
}

#[test]
fn both_rule_sets_measure_the_same_square_under_a_stated_viewing_condition() {
    // 1080 pixels on 286 mm are 3.776 pixels per millimetre, and 0.15507
    // times 711 mm are 110.25 mm: 416.3 pixels.
    let definition = flashing_block((1920, 1080), (0, 0), 416, 1);
    assert_eq!(windows(desktop(), &definition), [square(416), square(416)]);
}

#[test]
fn on_the_desktop_screen_wcag_passes_exactly_a_quarter_and_trace_fails_it() {
    // A quarter of 416 by 416 pixels is 43,264: 104 rows of 416.
    let exactly = flashing_block((1920, 1080), (700, 500), 416, 43_264);
    assert_eq!(windowed(desktop(), &exactly), [Pass, Fail]);
    let one_less = flashing_block((1920, 1080), (700, 500), 416, 43_263);
    assert_eq!(windowed(desktop(), &one_less), [Pass, Pass]);
    let one_more = flashing_block((1920, 1080), (700, 500), 416, 43_265);
    assert_eq!(windowed(desktop(), &one_more), [Fail, Fail]);
    // By default WCAG measures 341 by 256 pixels, of which the block of
    // exactly a quarter fills 341 columns of 104 rows.
    assert_eq!(windowed(ViewingCondition::Default, &exactly), [Fail, Fail]);
}

#[test]
fn a_square_metre_from_two_metres_has_a_window_of_310_pixels() {
    // 0.15507 times 2,000 mm are 310.1 mm, at one pixel per millimetre. A
    // quarter of 310 by 310 pixels is 24,025: 77 rows of 310 and 155 more.
    let exactly = flashing_block((1_000, 1_000), (400, 300), 310, 24_025);
    assert_eq!(
        windows(square_metre(), &exactly),
        [square(310), square(310)]
    );
    assert_eq!(windowed(square_metre(), &exactly), [Pass, Fail]);
    let one_less = flashing_block((1_000, 1_000), (400, 300), 310, 24_024);
    assert_eq!(windowed(square_metre(), &one_less), [Pass, Pass]);
    let one_more = flashing_block((1_000, 1_000), (400, 300), 310, 24_026);
    assert_eq!(windowed(square_metre(), &one_more), [Fail, Fail]);
}

#[test]
fn the_same_video_seen_from_further_away_can_pass() {
    // From two metres the window of the square metre is 310 pixels a side.
    // From four metres it is 620, and a quarter of it is 96,100.
    let far = ViewingCondition::stated(1_000, 1_000, 4_000).expect("a screen and a distance");
    let definition = flashing_block((1_000, 1_000), (100, 100), 620, 96_099);
    assert_eq!(windows(far, &definition), [square(620), square(620)]);
    assert_eq!(windowed(far, &definition), [Pass, Pass]);
    assert_eq!(windowed(square_metre(), &definition), [Fail, Fail]);
}

#[test]
fn a_frame_that_does_not_fill_the_screen_is_scaled_by_its_longer_side() {
    // A frame of 500 by 1000 pixels fills the height of the square metre,
    // at one pixel per millimetre, and half its width.
    let portrait = flashing_block((500, 1_000), (100, 300), 310, 24_025);
    assert_eq!(
        windows(square_metre(), &portrait),
        [square(310), square(310)]
    );
    // A frame of 500 by 500 pixels fills the screen at half a pixel per
    // millimetre.
    let small = flashing_block((500, 500), (100, 100), 155, 1);
    assert_eq!(windows(square_metre(), &small), [square(155), square(155)]);
}

#[test]
fn a_field_larger_than_the_frame_counts_the_frame_against_a_quarter_of_the_field() {
    // A frame of 320 by 180 pixels on the desktop screen, seen from four
    // metres: 0.629 pixels per millimetre and a field of 620.3 mm, so a
    // window of 390 pixels a side. A quarter of it is 38,025 pixels, of the
    // 57,600 the frame has.
    let far = ViewingCondition::stated(509, 286, 4_000).expect("a screen and a distance");
    let exactly = flashing_block((320, 180), (0, 0), 320, 38_025);
    assert_eq!(windows(far, &exactly), [square(390), square(390)]);
    assert_eq!(windowed(far, &exactly), [Pass, Fail]);
    let one_less = flashing_block((320, 180), (0, 0), 320, 38_024);
    assert_eq!(windowed(far, &one_less), [Pass, Pass]);
    let one_more = flashing_block((320, 180), (0, 0), 320, 38_026);
    assert_eq!(windowed(far, &one_more), [Fail, Fail]);
}

#[test]
fn the_flash_check_of_the_whole_frame_rule_sets_does_not_depend_on_the_viewing_condition() {
    // Their pattern check does: the viewing condition turns pixels into degrees for the band of
    // stripe periods that count.
    let definition = flashing_block((320, 180), (0, 0), 320, 14_401);
    let default = analyse(&definition, &BROADCAST);
    let stated = analyse_under(desktop(), &definition, &BROADCAST);
    for (default, stated) in default.results.iter().zip(&stated.results) {
        assert_eq!(default.failures, stated.failures);
        assert_eq!(stated.verdict, Fail);
        assert_eq!(stated.window, None);
        let flash_interpretations = |result: &RuleSetResult| -> Vec<&str> {
            result
                .interpretations
                .iter()
                .filter(|interpretation| result.rule_set.interpretations.contains(interpretation))
                .map(|interpretation| interpretation.id)
                .collect()
        };
        assert_eq!(
            flash_interpretations(default),
            flash_interpretations(stated)
        );
    }
}

fn interpretation_ids(
    viewing_condition: ViewingCondition,
    rule_set: &RuleSet,
) -> Vec<&'static str> {
    let definition = flashing_block((1920, 1080), (0, 0), 416, 1);
    analyse_under(viewing_condition, &definition, &[*rule_set]).results[0]
        .interpretations
        .iter()
        .map(|interpretation| interpretation.id)
        .collect()
}

#[test]
fn a_verdict_says_which_viewing_condition_sized_its_window() {
    assert_eq!(
        interpretation_ids(desktop(), &WCAG_2_3_1),
        [
            "red-transition-within-66-ms",
            "luminance-extrema-ignore-subcritical-reversals",
            "runs-in-a-half-open-second",
            "wcag-concurrent-flash-area",
            "ten-degree-field-as-a-square",
            "red-on-linear-light-counted-apart",
        ]
    );
    assert_eq!(
        interpretation_ids(desktop(), &TRACE_2024),
        [
            "transition-within-66-ms",
            "runs-in-a-half-open-second",
            "transitions-pass-a-synchrony-gate",
            "ten-degree-field-as-a-square",
            "red-on-linear-light-counted-apart",
        ]
    );
    assert!(
        interpretation_ids(ViewingCondition::Default, &WCAG_2_3_1)
            .contains(&"window-scales-with-the-frame")
    );
    assert!(
        interpretation_ids(ViewingCondition::Default, &TRACE_2024)
            .contains(&"window-scales-with-the-frame")
    );
}

#[test]
fn what_counts_as_a_fine_pattern_follows_the_stated_screen() {
    // On the desktop screen 0.1 degree is 4.7 pixels: squares of 4 pixels
    // are fine and squares of 5 pixels are not. By default 0.1 degree is
    // 3.41 pixels, and squares of 4 pixels are not fine.
    let wcag = |viewing_condition, side| {
        let board = checkerboard(BLACK, WHITE, side);
        verdicts_of(viewing_condition, &board, &[WCAG_2_3_1])
    };
    assert_eq!(wcag(desktop(), 4), [Pass]);
    assert_eq!(wcag(desktop(), 5), [Fail]);
    assert_eq!(wcag(ViewingCondition::Default, 4), [Fail]);
}

#[test]
fn a_frame_of_2_to_the_32_pixels_is_refused_for_the_rule_sets_with_windows() {
    let definition = flashing_block((4, 4), (0, 0), 4, 16);
    let frame = definition
        .frames()
        .expect("a definition that renders")
        .next()
        .expect("one frame");
    let mut format = format_of(&frame);
    format.width = 65_536;
    format.height = 65_536;
    for rule_sets in [&[WCAG_2_3_1][..], &[TRACE_2024][..], &RULE_SETS[..]] {
        let error = Analyzer::new(rule_sets, ViewingCondition::Default, format)
            .expect_err("more pixels than a window can count");
        assert_eq!(error, AnalysisError::TooManyPixels);
    }
}

#[test]
fn the_default_pattern_viewing_distance_is_3_2_picture_heights() {
    assert_eq!(
        seizurecheck_core::viewing_condition::DEFAULT_PATTERN_VIEWING_DISTANCE_TENTHS_OF_PICTURE_HEIGHTS,
        32
    );
}
