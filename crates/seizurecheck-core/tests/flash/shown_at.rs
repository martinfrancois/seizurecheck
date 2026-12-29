//! A size shown at: the caller gives the width and height in CSS pixels at which a web page
//! draws the file's picture, and each rule set's window in CSS pixels is scaled from that size to
//! the frame in each direction on its own. Why:
//! `docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md`.
//!
//! The sizes here were worked out by hand: the field's width is the CSS width times the frame's
//! width over the shown width, and its height the same with the heights. The window is the
//! field rounded up, and the area limit is a share of the field's own area: rounded down for
//! WCAG's "more than" and up for Trace's "or more".

use seizurecheck_core::analysis::{Verdict, Window};
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet, TRACE_2024, WCAG_2_3_1,
};
use seizurecheck_core::viewing_condition::{ViewingCondition, ViewingConditionError};
use seizurecheck_testgen::VideoDefinition;

use crate::support::{
    BLACK, Fail, Pass, WHITE, WINDOWED, analyse_under, checkerboard, flashing_block, layered, mask,
    seven_transitions, verdicts_of,
};

fn shown_at(width: u32, height: u32) -> ViewingCondition {
    ViewingCondition::shown_at(width, height).expect("a size above 0")
}

/// Each window as its width, its height and the pixels of the field the area limit is a share
/// of.
fn windows(
    viewing_condition: ViewingCondition,
    definition: &VideoDefinition,
) -> [(u32, u32, u64); 2] {
    let analysis = analyse_under(viewing_condition, definition, &WINDOWED);
    [0, 1].map(|index| {
        let window = analysis.results[index]
            .window
            .expect("a rule set that measures windows");
        (window.width, window.height, window.field_pixels())
    })
}

fn verdict(
    viewing_condition: ViewingCondition,
    rule_set: &RuleSet,
    definition: &VideoDefinition,
) -> Verdict {
    let [verdict] = verdicts_of(viewing_condition, definition, &[*rule_set]);
    verdict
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
fn a_size_shown_at_needs_a_width_and_a_height() {
    for (width, height) in [(0, 200), (300, 0), (0, 0)] {
        assert_eq!(
            ViewingCondition::shown_at(width, height),
            Err(ViewingConditionError::EmptyShownSize),
            "{width} by {height}"
        );
    }
    assert_eq!(
        ViewingCondition::shown_at(1, 1).map(ViewingCondition::is_stated),
        Ok(false)
    );
    assert_eq!(
        ViewingConditionError::EmptyShownSize.to_string(),
        "the size shown at needs a width and a height above 0 CSS pixels"
    );
}

#[test]
fn a_larger_css_viewport_makes_the_window_smaller() {
    // A 1920 by 1080 video full screen on a display of 2560 by 1440 CSS pixels: a CSS pixel
    // holds 0.75 pixels of the frame, so WCAG's 341 by 256 rectangle covers 255.75 by 192, in a
    // window of 256 by 192, and Trace's 416 by 416 square 312 by 312.
    let definition = flashing_block((1920, 1080), (0, 0), 416, 1);
    assert_eq!(
        windows(shown_at(2560, 1440), &definition),
        [(256, 192, 49_104), (312, 312, 97_344)]
    );
    assert_eq!(
        windows(shown_at(1920, 1080), &definition),
        [(341, 256, 87_296), (416, 416, 173_056)]
    );
    // A quarter of 255.75 by 192 is 12,276 pixels, where the default allows 21,824.
    let largest = flashing_block((1920, 1080), (0, 0), 256, 12_276);
    let smallest = flashing_block((1920, 1080), (0, 0), 256, 12_277);
    assert_eq!(verdict(shown_at(2560, 1440), &WCAG_2_3_1, &largest), Pass);
    assert_eq!(verdict(shown_at(2560, 1440), &WCAG_2_3_1, &smallest), Fail);
    assert_eq!(
        verdict(ViewingCondition::Default, &WCAG_2_3_1, &smallest),
        Pass
    );
    // Trace fails at a quarter of its square, 24,336 of 312 by 312.
    let trace_largest = flashing_block((1920, 1080), (0, 0), 312, 24_335);
    let trace_smallest = flashing_block((1920, 1080), (0, 0), 312, 24_336);
    assert_eq!(
        verdict(shown_at(2560, 1440), &TRACE_2024, &trace_largest),
        Pass
    );
    assert_eq!(
        verdict(shown_at(2560, 1440), &TRACE_2024, &trace_smallest),
        Fail
    );
}

#[test]
fn a_field_of_whole_pixels_keeps_its_whole_area() {
    // A 640 by 480 picture shown at 768 by 512 CSS pixels: WCAG's block covers 284 1/6 by 240
    // pixels, 68,200 in all, though its width is no whole number of pixels. A quarter of it,
    // 17,050, passes, as 110 rows of 155 do.
    let definition = flashing_block((640, 480), (0, 0), 155, 17_050);
    assert_eq!(
        windows(shown_at(768, 512), &definition),
        [(285, 240, 68_200), (347, 390, 135_200)]
    );
    assert_eq!(verdict(shown_at(768, 512), &WCAG_2_3_1, &definition), Pass);
    let one_more = flashing_block((640, 480), (0, 0), 155, 17_051);
    assert_eq!(verdict(shown_at(768, 512), &WCAG_2_3_1, &one_more), Fail);
}

#[test]
fn a_file_shown_at_its_own_size_gets_the_whole_css_window() {
    // A 300 by 200 picture shown at 300 by 200 CSS pixels: one pixel per CSS pixel, so the
    // windows are 341 by 256 and 416 by 416, larger than the picture, and the limit stays a
    // quarter of the whole window, 21,824 pixels under WCAG. By default the picture fills a
    // 1920 by 1080 display, 5.4 times as large, and the WCAG field is 63.1 by 47.4 pixels, in a
    // window of 64 by 48.
    let patch = |width: u32, height: u32| flashing_block((300, 200), (0, 0), width, width * height);
    assert_eq!(
        windows(shown_at(300, 200), &patch(150, 120)),
        [(341, 256, 87_296), (416, 416, 173_056)]
    );
    assert_eq!(
        windows(ViewingCondition::Default, &patch(150, 120)),
        [(64, 48, 2_993), (78, 78, 5_935)]
    );
    // 150 by 120 is 18,000 pixels, 200 by 150 is 30,000.
    assert_eq!(
        verdict(shown_at(300, 200), &WCAG_2_3_1, &patch(150, 120)),
        Pass
    );
    assert_eq!(
        verdict(shown_at(300, 200), &WCAG_2_3_1, &patch(200, 150)),
        Fail
    );
    assert_eq!(
        verdict(ViewingCondition::Default, &WCAG_2_3_1, &patch(150, 120)),
        Fail
    );
}

#[test]
fn a_size_of_another_shape_scales_each_direction_on_its_own() {
    // A 300 by 200 picture stretched to 600 by 200 has half a pixel per CSS pixel across and one
    // down: WCAG's block covers 170.5 by 256 pixels. In a 300 by 300 box it has one across and
    // two thirds down: 341 by 170.7.
    let definition = flashing_block((300, 200), (0, 0), 100, 1);
    assert_eq!(
        windows(shown_at(600, 200), &definition),
        [(171, 256, 43_648), (208, 416, 86_528)]
    );
    assert_eq!(
        windows(shown_at(300, 300), &definition),
        [(341, 171, 58_197), (416, 278, 115_371)]
    );
    assert_eq!(
        windows(shown_at(150, 100), &definition),
        [(682, 512, 349_184), (832, 832, 692_224)]
    );
}

#[test]
fn flashes_apart_on_a_stretched_picture_fail_in_the_window_the_page_shows() {
    // 40 full rows at the top and 40 at the bottom of a 300 by 256 picture flash. Stretched to
    // 450 by 256, WCAG's block covers 227 1/3 by 256 pixels, in a window of 228 by 256 that
    // holds both bands, 18,240 pixels against a quarter of 58,197 1/3. A field of the smaller
    // scale in both directions, 227 1/3 by 170 2/3, would have a window of 228 by 171 that
    // holds one band at a time, 9,120 against a quarter of 38,798 2/9.
    let bands = layered(
        (30, 1),
        vec![(
            mask(300, 256, |_, row| !(40..216).contains(&row)),
            seven_transitions(),
        )],
    );
    assert_eq!(windows(shown_at(450, 256), &bands)[0], (228, 256, 58_197));
    assert_eq!(verdict(shown_at(450, 256), &WCAG_2_3_1, &bands), Fail);
}

#[test]
fn the_smallest_and_the_largest_size_give_their_windows() {
    // 1 by 1 CSS pixel holds the whole 300 by 200 picture: 341 by 256 CSS pixels are 102,300 by
    // 51,200 pixels. The largest size gives fields under a pixel, taken as one.
    let definition = flashing_block((300, 200), (0, 0), 100, 1);
    assert_eq!(
        windows(shown_at(1, 1), &definition),
        [
            (102_300, 51_200, 5_237_760_000),
            (124_800, 83_200, 10_383_360_000)
        ]
    );
    assert_eq!(
        windows(shown_at(u32::MAX, u32::MAX), &definition),
        [(1, 1, 1), (1, 1, 1)]
    );
}

#[test]
fn the_rule_sets_without_a_window_keep_their_flash_verdicts() {
    let rule_sets = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020];
    for (pixels, expected) in [(1, Pass), (2_073_600, Fail)] {
        let definition = flashing_block((1920, 1080), (0, 0), 1920, pixels);
        let analysis = analyse_under(shown_at(300, 200), &definition, &rule_sets);
        let found: Vec<(&str, Verdict, Option<Window>)> = analysis
            .results
            .iter()
            .map(|result| (result.rule_set.id.as_str(), result.verdict, result.window))
            .collect();
        assert_eq!(
            found,
            [
                ("itu-r-bt1702-3", expected, None),
                ("ofcom-2017", expected, None),
                ("iso-9241-391-2016", expected, None),
                ("nhk-jba-2020", expected, None),
            ],
            "{pixels} pixels"
        );
    }
}

#[test]
fn what_counts_as_a_fine_pattern_follows_the_size_shown_at() {
    // Shown at 960 by 540 CSS pixels, a 1920 by 1080 frame holds 2 pixels per CSS pixel, so
    // WCAG's 0.1 degree, 3.41 CSS pixels, is 6.82 pixels: squares of 6 pixels are fine and
    // squares of 7 are not. By default squares of 4 are not fine.
    let wcag = |viewing_condition, side| {
        let board = checkerboard(BLACK, WHITE, side);
        verdict(viewing_condition, &WCAG_2_3_1, &board)
    };
    assert_eq!(wcag(shown_at(960, 540), 6), Pass);
    assert_eq!(wcag(shown_at(960, 540), 7), Fail);
    assert_eq!(wcag(ViewingCondition::Default, 4), Fail);
    // Drawn at half its width or half its height, one direction holds 2 pixels per CSS pixel
    // and the other 1. The angle is taken at 1, so squares of 4 are not fine either way.
    assert_eq!(wcag(shown_at(960, 1080), 4), Fail);
    assert_eq!(wcag(shown_at(1920, 540), 4), Fail);
}

#[test]
fn a_verdict_at_a_size_shown_at_names_its_interpretations() {
    assert_eq!(
        interpretation_ids(shown_at(2560, 1440), &WCAG_2_3_1),
        [
            "red-transition-within-66-ms",
            "luminance-extrema-ignore-subcritical-reversals",
            "runs-in-a-half-open-second",
            "wcag-concurrent-flash-area",
            "window-scales-with-the-size-shown-at",
            "red-on-linear-light-counted-apart",
        ]
    );
    assert_eq!(
        interpretation_ids(shown_at(2560, 1440), &TRACE_2024),
        [
            "transition-within-66-ms",
            "runs-in-a-half-open-second",
            "transitions-pass-a-synchrony-gate",
            "window-scales-with-the-size-shown-at",
            "red-on-linear-light-counted-apart",
        ]
    );
}
