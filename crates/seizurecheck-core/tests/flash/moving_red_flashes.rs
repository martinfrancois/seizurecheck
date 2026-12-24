//! A red flash on an object that moves across the frame. The red changes of
//! the whole frame are linked as the luminance changes are, see
//! `docs/adr/0601-a-red-flash-that-moves-is-counted-over-the-whole-frame.md`
//! and `moving_flashes.rs`.
//!
//! The colours of these tests differ in no luminance that counts: 8-bit sRGB
//! red (255, 0, 0) has 42.52 cd/m2 and the grey (127, 127, 127) 42.44.

use core::num::NonZeroUsize;

use seizurecheck_core::analysis::{Limit, RedTransition, RuleSetResult, Verdict, WarningKind};
use seizurecheck_core::colour::{ColourDescription, Primaries};
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS, RuleSet,
    TRACE_2024, WCAG_2_3_1,
};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{ColourEncoding, VideoDefinition};

use crate::moving_flashes::{video, video_over};
use crate::support::{
    Fail, GREY, Pass, RED, WHITE, analyse, analyse_as, analyse_frames_on_threads, colour_of,
    rendered,
};

const WHOLE_FRAME: [RuleSet; 4] = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020];

const THIRTY: (u32, u32) = (30, 1);

/// 1,000 by 4 pixels in `other`. A patch of `width` columns goes 30 columns to
/// the right on each frame, so a pixel lies under it for ten frames at most.
/// It turns `red` or back to `other` on every second frame, `changes` times,
/// and is `red` at the end.
fn patch(width: u32, changes: u32, [red, other]: [[u16; 3]; 2]) -> VideoDefinition {
    video((1000, 4), THIRTY, 2 * changes + 2, |frame, column, _| {
        let left = 30 * frame;
        let is_red = (frame / 2 % 2 == 0) == changes.is_multiple_of(2);
        if is_red && (left..left + width).contains(&column) {
            red
        } else {
            other
        }
    })
}

fn verdicts<const N: usize>(
    definition: &VideoDefinition,
    rule_sets: &[RuleSet; N],
) -> [Verdict; N] {
    let results = analyse(definition, rule_sets).results;
    core::array::from_fn(|index| results[index].verdict)
}

/// What each failure is about.
fn limits(result: &RuleSetResult) -> Vec<(FlashKind, Limit)> {
    result
        .failures
        .iter()
        .map(|failure| (failure.kind, failure.limit))
        .collect()
}

#[test]
fn a_red_flash_that_moves_fails_from_its_seventh_change_in_a_second() {
    assert_eq!(
        verdicts(&patch(300, 6, [RED, GREY]), &WHOLE_FRAME),
        [Pass; 4]
    );
    let analysis = analyse(&patch(300, 7, [RED, GREY]), &WHOLE_FRAME);
    for result in &analysis.results {
        let id = result.rule_set.id.as_str();
        assert_eq!(result.verdict, Fail, "{id}");
        assert_eq!(
            limits(result),
            [(FlashKind::Red, Limit::MovingFlashes)],
            "{id}"
        );
        let failure = &result.failures[0];
        assert_eq!(failure.clause, result.rule_set.red_flash.clause, "{id}");
        assert_eq!((failure.start.frame, failure.transitions), (14, 7), "{id}");
        assert_eq!(
            (failure.area_pixels, failure.region_pixels),
            (1200, 4000),
            "{id}"
        );
        assert!(
            matches!(failure.red_transition, Some(RedTransition::Measured { .. })),
            "{id}: {:?}",
            failure.red_transition
        );
        let named: Vec<_> = result
            .rests_on(failure.lenient)
            .map(|interpretation| interpretation.id)
            .collect();
        assert_eq!(named, ["a-flash-that-moves-counts"], "{id}");
        assert_eq!(result.verdict_under_lenient_readings, Pass, "{id}");
    }
}

#[test]
fn a_moving_red_flash_over_a_quarter_of_the_frame_passes_and_over_more_fails() {
    let shown = |width| verdicts(&patch(width, 11, [RED, GREY]), &WHOLE_FRAME);
    assert_eq!(shown(250), [Pass; 4]);
    assert_eq!(shown(251), [Fail; 4]);
}

#[test]
fn a_red_flash_that_stands_still_is_reported_once() {
    let still = video((1000, 4), THIRTY, 23, |frame, column, _| {
        if column < 300 && frame / 2 % 2 == 0 {
            RED
        } else {
            GREY
        }
    });
    for result in &analyse(&still, &WHOLE_FRAME).results {
        let id = result.rule_set.id.as_str();
        assert_eq!(limits(result), [(FlashKind::Red, Limit::Flashes)], "{id}");
    }
}

#[test]
fn a_red_object_that_moves_without_flashing_passes() {
    for step in [10, 30, 60] {
        let still = |_, _| GREY;
        let steady = video_over(still, (1000, 4), THIRTY, 40, |frame, column, _| {
            let left = frame * step;
            if (left..left + 300).contains(&column) {
                RED
            } else {
                GREY
            }
        });
        assert_eq!(verdicts(&steady, &WHOLE_FRAME), [Pass; 4], "{step}");
    }
}

#[test]
fn red_areas_lit_in_turn_pass_until_they_share_more_than_half() {
    // Seven areas of 600 of 2,000 columns turn red one after the other, each
    // `600 - shared` columns to the right of the last one, and turn grey
    // before the next one turns red. At most three of them share a pixel.
    let shown = |shared: u32| {
        let definition = video((2000, 4), THIRTY, 28, |frame, column, _| {
            let left = frame / 4 * (600 - shared);
            if frame % 4 >= 2 && (left..left + 600).contains(&column) {
                RED
            } else {
                GREY
            }
        });
        verdicts(&definition, &WHOLE_FRAME)
    };
    assert_eq!(shown(240), [Pass; 4]);
    assert_eq!(shown(300), [Pass; 4]);
    assert_eq!(shown(301), [Fail; 4]);
}

/// The red (794, 421, 345) and the green (421, 612, 270) of
/// `red_primaries.rs`, of one luminance, as 10-bit video in BT.2020 primaries.
/// The red share is below 0.8 in BT.2020 primaries and above it in BT.709
/// primaries.
#[test]
fn a_red_of_bt709_primaries_alone_fails_when_it_moves() {
    let definition = VideoDefinition {
        bit_depth: 10,
        colour_encoding: ColourEncoding::Bt709Video,
        ..patch(300, 11, [[794, 421, 345], [421, 612, 270]])
    };
    let colour = ColourDescription {
        primaries: Primaries::Bt2020,
        ..colour_of(definition.colour_encoding)
    };
    let results = analyse_as(ViewingCondition::Default, &definition, colour, &WHOLE_FRAME).results;
    for result in &results {
        let id = result.rule_set.id.as_str();
        let moving = [(FlashKind::Red, Limit::MovingFlashes)];
        assert_eq!(limits(result), moving, "{id}");
    }
}

/// 640 by 360 pixels at 30 frames per second: a red disc 220 pixels wide on
/// grey, which comes and goes every second frame and moves 24 columns and four
/// rows a frame for 20 frames. It comes again from frame 50 on.
fn red_disc() -> VideoDefinition {
    video((640, 360), THIRTY, 70, |frame, column, row| {
        let shown = frame % 50;
        let across = i64::from(column) - 100 - i64::from(24 * shown);
        let down = i64::from(row) - 120 - i64::from(4 * shown);
        let inside = across * across + down * down < 110 * 110;
        if inside && shown < 20 && shown / 2 % 2 == 0 {
            RED
        } else {
            GREY
        }
    })
}

#[test]
fn a_small_moving_red_flash_fails_the_rule_sets_that_measure_a_window() {
    // The disc covers 16.5% of the frame, and more than a quarter of the
    // window of WCAG and of the Trace proposal.
    for result in &analyse(&red_disc(), &RULE_SETS).results {
        let id = result.rule_set.id.as_str();
        if [WCAG_2_3_1.id, TRACE_2024.id].contains(&result.rule_set.id) {
            assert_eq!(result.verdict, Fail, "{id}");
            let found = limits(result);
            assert!(
                found.contains(&(FlashKind::Red, Limit::MovingFlashes)),
                "{id}: {found:?}"
            );
        } else {
            assert_eq!(result.verdict, Pass, "{id}");
        }
    }
}

#[test]
fn a_moving_red_flash_leaves_out_the_area_of_red_and_keeps_that_of_luminance() {
    // 640 by 360 pixels, seven changes two frames apart. A red patch goes four
    // columns to the right on each frame, so 116 columns or more see all of its
    // changes, less than a quarter of the frame. White flashes on the 128
    // columns at the right edge.
    let shown = |width: u32| {
        let definition = video((640, 360), THIRTY, 16, |frame, column, _| {
            let lit = frame / 2 % 2 == 1;
            if lit && column >= 512 {
                WHITE
            } else if lit && (4 * frame..4 * frame + width).contains(&column) {
                RED
            } else {
                GREY
            }
        });
        analyse(&definition, &WHOLE_FRAME).results
    };
    let areas = |result: &RuleSetResult| -> Vec<(FlashKind, u64)> {
        let largest = result.largest_flash_areas.iter().flatten();
        largest.map(|area| (area.kind, area.area_pixels)).collect()
    };
    let warned = |result: &RuleSetResult| {
        let mut warnings = result.warnings.iter();
        warnings.any(|warning| warning.kind == WarningKind::LargeInView)
    };
    let luminance = (FlashKind::Luminance, 128 * 360);
    // The patch covers a quarter of the frame, which the limit allows.
    for result in &shown(160) {
        let id = result.rule_set.id.as_str();
        assert_eq!(limits(result), [], "{id}");
        assert_eq!(
            areas(result),
            [luminance, (FlashKind::Red, 116 * 360)],
            "{id}"
        );
        assert!(warned(result), "{id}");
    }
    for result in &shown(200) {
        let id = result.rule_set.id.as_str();
        let moving = [(FlashKind::Red, Limit::MovingFlashes)];
        assert_eq!(limits(result), moving, "{id}");
        assert_eq!(areas(result), [luminance], "{id}");
        // The failure covers the time of the warning, whatever its kind.
        assert!(!warned(result), "{id}");
    }
}

#[test]
fn a_moving_red_flash_gives_the_same_result_alone_together_and_on_any_threads() {
    let patch = patch(300, 11, [RED, GREY]);
    for definition in [red_disc(), patch] {
        let on = |rule_sets: &[RuleSet], threads: usize| {
            analyse_frames_on_threads(
                ViewingCondition::Default,
                rendered(&definition, colour_of(definition.colour_encoding)),
                rule_sets,
                NonZeroUsize::new(threads).expect("at least one thread"),
            )
            .results
        };
        let together = on(&RULE_SETS, 1);
        assert_eq!(on(&RULE_SETS, 5), together);
        for (rule_set, result) in RULE_SETS.iter().zip(&together) {
            for threads in [1, 3] {
                let alone = on(&[*rule_set], threads);
                assert_eq!(alone.as_slice(), core::slice::from_ref(result));
            }
        }
    }
}
