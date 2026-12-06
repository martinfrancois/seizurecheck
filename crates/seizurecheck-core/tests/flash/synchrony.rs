//! The synchrony gate of the Trace Center 2024 proposal. A transition counts
//! when the pixels that change in the same direction within 20 ms of it
//! fill 25% or more of some window of 416 by 416 pixels around its pixel,
//! see
//! `docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md`.
//!
//! All frames here are 1920 by 1080 pixels, where a quarter of the window is
//! 43,264 pixels: 104 rows of 416.

use seizurecheck_core::analysis::{Bounds, Verdict};
use seizurecheck_core::rule_set::{Region, RuleSetId, TRACE_2024};
use seizurecheck_testgen::{FRAME_RATES, VideoDefinition, variable_frame_times};

use crate::support::{
    ALL_FAIL, AT_MILLISECONDS, BLACK, BOTH_FAIL, Fail, ONLY_WCAG_FAILS, Pass, Video, WHITE,
    WINDOWED, WITHOUT_A_TIER, WindowedVerdicts, analyse, in_block, layered, mask, toggling,
    verdicts, verdicts_of_at_milliseconds, windowed_verdicts,
};

/// The frames at which the first of two areas changes: seven transitions,
/// three frames apart.
pub const CHANGES: [usize; 7] = [2, 5, 8, 11, 14, 17, 20];

/// Two areas with rows of 416 pixels inside one window, 48 rows apart. The
/// first has 52 rows, 21,632 pixels, and the second has `second_pixels`
/// pixels. Each area changes between its two colours and starts at the
/// first of them: the first area at the frames of `changes`, the second
/// `late` frames after it.
pub fn two_areas_between(
    frame_rate: (u32, u32),
    changes: &[usize],
    late: usize,
    colours: [([u16; 3], [u16; 3]); 2],
    second_pixels: u32,
) -> VideoDefinition {
    let later: Vec<usize> = changes.iter().map(|change| change + late).collect();
    let frames = later.last().expect("at least one change") + 6;
    two_areas_at_scale(
        1,
        frame_rate,
        [changes, &later],
        frames,
        colours,
        second_pixels,
    )
}

/// The same two areas in a frame of 1920 by 1080 pixels divided by
/// `divisor`, where every length of them and of the window is divided by it
/// too. The first area changes at the frames of `changes[0]` and the second
/// at those of `changes[1]`, in a video of `frames` frames.
fn two_areas_at_scale(
    divisor: u32,
    frame_rate: (u32, u32),
    changes: [&[usize]; 2],
    frames: usize,
    colours: [([u16; 3], [u16; 3]); 2],
    second_pixels: u32,
) -> VideoDefinition {
    let (width, height) = (1920 / divisor, 1080 / divisor);
    let row = 416 / divisor;
    let first_pixels = 21_632 / (divisor * divisor);
    let first = mask(width, height, |column, row_index| {
        in_block(
            (600 / divisor, 400 / divisor),
            row,
            first_pixels,
            column,
            row_index,
        )
    });
    let second = mask(width, height, |column, row_index| {
        in_block(
            (600 / divisor, 500 / divisor),
            row,
            second_pixels,
            column,
            row_index,
        )
    });
    let [(first_starts, first_other), (second_starts, second_other)] = colours;
    layered(
        frame_rate,
        vec![
            (
                first,
                toggling(first_starts, first_other, changes[0], frames),
            ),
            (
                second,
                toggling(second_starts, second_other, changes[1], frames),
            ),
        ],
    )
}

// 480 by 270, a quarter of 1920 by 1080 each way: the Trace window is 104
// by 104 pixels, a quarter of it 2,704, and the two areas have 1,352 pixels
// each, 13 rows of 104. The WCAG window is 85 by 64 pixels, a quarter of it
// 1,360, so WCAG fails both halves in step or out of it.

/// Two halves of a quarter of the window in a frame of 480 by 270, the
/// second `late` frames after the first.
fn two_small_halves(frame_rate: (u32, u32), late: usize) -> WindowedVerdicts {
    let later: Vec<usize> = CHANGES.iter().map(|change| change + late).collect();
    let frames = later.last().expect("at least one change") + 6;
    windowed_verdicts(&two_areas_at_scale(
        4,
        frame_rate,
        [&CHANGES, &later],
        frames,
        [(BLACK, WHITE), (BLACK, WHITE)],
        1_352,
    ))
}

#[test]
fn up_to_20_ms_late_is_in_step_and_one_frame_more_is_not_at_every_frame_rate() {
    // A frame is 41.7 ms at 24 and at 24,000/1,001, 40 ms at 25 and
    // 33.4 ms at 30,000/1,001 frames per second: one frame late is out of
    // step. At 50 a frame is exactly 20 ms and at 60,000/1,001 and 60
    // 16.7 ms, and two frames are 40 and 33.4 or 33.3 ms. At 120 two frames
    // are 16.7 ms and three 25 ms. The gate compares the times of two areas'
    // transitions, not their light, so the content stays 8-bit sRGB.
    for frame_rate in FRAME_RATES {
        let late = frame_rate.within_20_ms;
        assert_eq!(
            two_small_halves(frame_rate.pair(), late),
            BOTH_FAIL,
            "{frame_rate:?}"
        );
        assert_eq!(
            two_small_halves(frame_rate.pair(), late + 1),
            ONLY_WCAG_FAILS,
            "{frame_rate:?}"
        );
    }
}

#[test]
fn at_variable_frame_times_20_ms_late_is_in_step_and_21_ms_is_not() {
    // The first half changes every 100 ms from 100 ms on, the second the
    // given milliseconds later. The frames between come 17, 33 and 50 ms
    // apart.
    let late_by = |late: i64| {
        let first: Vec<i64> = (1..=7).map(|change| change * 100).collect();
        let second: Vec<i64> = first.iter().map(|change| change + late).collect();
        let at: Vec<i64> = first.iter().chain(&second).copied().collect();
        let times = variable_frame_times(&at, 2_000);
        let frames_at = |changes: &[i64]| -> Vec<usize> {
            changes
                .iter()
                .map(|change| {
                    times
                        .binary_search(change)
                        .expect("a frame at every change")
                })
                .collect()
        };
        let definition = two_areas_at_scale(
            4,
            AT_MILLISECONDS,
            [&frames_at(&first), &frames_at(&second)],
            times.len(),
            [(BLACK, WHITE), (BLACK, WHITE)],
            1_352,
        );
        verdicts_of_at_milliseconds(&definition, &times, &WINDOWED)
    };
    assert_eq!(late_by(20), BOTH_FAIL);
    assert_eq!(late_by(21), ONLY_WCAG_FAILS);
}

/// Such areas that change between black and white at the frames of
/// `CHANGES`. The first starts black and the second at `second_starts`.
fn two_areas(
    frame_rate: (u32, u32),
    late: usize,
    second_starts: [u16; 3],
    second_pixels: u32,
) -> VideoDefinition {
    let other = if second_starts == BLACK { WHITE } else { BLACK };
    two_areas_between(
        frame_rate,
        &CHANGES,
        late,
        [(BLACK, WHITE), (second_starts, other)],
        second_pixels,
    )
}

/// Two halves of a quarter of the window, the second `late` frames after
/// the first.
fn two_halves(frame_rate: (u32, u32), late: usize) -> WindowedVerdicts {
    windowed_verdicts(&two_areas(frame_rate, late, BLACK, 21_632))
}

#[test]
fn two_areas_in_step_add_up_to_a_quarter_of_the_window() {
    assert_eq!(two_halves((30, 1), 0), BOTH_FAIL);
    // One pixel less, and the two are below a quarter.
    let one_less = two_areas((30, 1), 0, BLACK, 21_631);
    assert_eq!(windowed_verdicts(&one_less), ONLY_WCAG_FAILS);
}

#[test]
fn just_over_20_ms_late_is_out_of_step() {
    // At 49 frames per second a frame is 20.4 ms.
    assert_eq!(two_halves((49, 1), 1), ONLY_WCAG_FAILS);
}

#[test]
fn at_240_frames_per_second_four_frames_late_is_in_step_and_five_are_not() {
    // A frame is 4.17 ms, so the gate adds up the four frames before and
    // after a frame: four frames are 16.7 ms and five are 20.8 ms. The first
    // area changes every 12 frames, 50 ms, so that no transition of its own
    // is in step with another.
    let changes = [12, 24, 36, 48, 60, 72, 84];
    let trace = |late| {
        let halves = [(BLACK, WHITE), (BLACK, WHITE)];
        let definition = two_areas_between((240, 1), &changes, late, halves, 21_632);
        analyse(&definition, &[TRACE_2024]).results[0].verdict
    };
    assert_eq!(trace(4), Fail);
    assert_eq!(trace(5), Pass);
}

#[test]
fn opposite_directions_in_the_same_frame_do_not_add_up() {
    // The second area starts white, so it falls when the first rises.
    let opposite = two_areas((30, 1), 0, WHITE, 21_632);
    assert_eq!(windowed_verdicts(&opposite), ONLY_WCAG_FAILS);
}

/// Three areas on a 1920 by 1080 frame at 30 frames per second. Two large
/// ones of 110 rows of 416 pixels, 45,760 pixels each, change four times
/// each at frames of their own. A small one of 10 by 10 pixels between them
/// changes at all eight frames, each time in the direction of the large area
/// that changes with it.
fn small_area_between_two_large_ones(large: bool, small: bool) -> VideoDefinition {
    let upper = mask(1920, 1080, |column, row| {
        large && in_block((600, 300), 416, 45_760, column, row)
    });
    let lower = mask(1920, 1080, |column, row| {
        large && in_block((600, 420), 416, 45_760, column, row)
    });
    let between = mask(1920, 1080, |column, row| {
        small && in_block((600, 410), 10, 100, column, row)
    });
    layered(
        (30, 1),
        vec![
            // Rises at the frames 2 and 10, falls at 8 and 16.
            (upper, toggling(BLACK, WHITE, &[2, 8, 10, 16], 20)),
            // Falls at the frames 4 and 12, rises at 6 and 14.
            (lower, toggling(WHITE, BLACK, &[4, 6, 12, 14], 20)),
            // Rises at 2, 6, 10 and 14, falls at 4, 8, 12 and 16.
            (
                between,
                toggling(BLACK, WHITE, &[2, 4, 6, 8, 10, 12, 14, 16], 20),
            ),
        ],
    )
}

#[test]
fn a_small_area_in_step_with_two_large_areas_in_turn_counts_the_transitions_of_both() {
    // Each large area alone is above a quarter of the window, so each of its
    // four transitions is admitted, and with it the transition of the small
    // area in the same frame. The small area sees eight admitted transitions
    // within half a second. The other rule sets see 100 pixels over the
    // count, far below their area limits.
    let definition = small_area_between_two_large_ones(true, true);
    assert_eq!(verdicts(&definition), [Pass, Pass, Pass, Pass, Fail]);

    let analysis = analyse(&definition, &[TRACE_2024]);
    let result = analysis
        .result(RuleSetId::Trace2024)
        .expect("the selected rule set");
    let [failure] = result.failures[..] else {
        panic!("one failure expected, found {:?}", result.failures);
    };
    // The seventh transition is at frame 14. The first, at frame 2, is one
    // second old at frame 32, after the video's last frame.
    assert_eq!((failure.start.frame, failure.end.frame), (14, 19));
    assert_eq!(failure.area_pixels, 100);
    assert_eq!(
        failure.bounds,
        Bounds {
            left: 600,
            top: 410,
            right: 610,
            bottom: 420,
        }
    );
}

#[test]
fn the_small_area_alone_and_the_large_areas_alone_pass() {
    // Alone, the small area is far below a quarter of the window, and none
    // of its transitions is admitted.
    let small_alone = small_area_between_two_large_ones(false, true);
    assert_eq!(verdicts(&small_alone), [Pass; 5]);
    // The large areas have four transitions each.
    let large_alone = small_area_between_two_large_ones(true, false);
    assert_eq!(verdicts(&large_alone), [Pass; 5]);
}

#[test]
fn a_seventh_transition_in_the_last_frame_is_still_decided() {
    // The gate waits for frames more than 20 ms later before it decides a
    // frame. The last frames of a video are decided when the video ends.
    let ends_on_the_seventh =
        Video::full_frame((30, 1), toggling(BLACK, WHITE, &[1, 2, 3, 4, 5, 6, 7], 8));
    assert_eq!(ends_on_the_seventh.verdicts(), ALL_FAIL);
    let analysis = analyse(&ends_on_the_seventh.definition(), &WITHOUT_A_TIER);
    for result in &analysis.results {
        let [failure] = result.failures[..] else {
            panic!("one failure expected, found {:?}", result.failures);
        };
        assert_eq!((failure.start.frame, failure.end.frame), (7, 7));
    }
    let ends_on_the_sixth =
        Video::full_frame((30, 1), toggling(BLACK, WHITE, &[1, 2, 3, 4, 5, 6], 7));
    assert_eq!(ends_on_the_sixth.verdicts(), [Pass; 5]);
}

#[test]
fn at_high_frame_rates_a_failure_keeps_the_frame_of_its_seventh_transition() {
    // At 240 frames per second the gate decides a frame five frames later.
    // Transitions in the same direction are eight frames apart, 33.3 ms, so
    // they do not merge, and the seventh is at frame 28.
    let changes = [4, 8, 12, 16, 20, 24, 28];
    let video = Video::full_frame((240, 1), toggling(BLACK, WHITE, &changes, 60));
    let analysis = analyse(&video.definition(), &[TRACE_2024]);
    let [failure] = analysis.results[0].failures[..] else {
        panic!("one failure expected");
    };
    assert_eq!((failure.start.frame, failure.end.frame), (28, 59));
}

/// The verdict of a rule set with the gate of the Trace Center 2024
/// proposal and its area limit on the whole frame, on an eight by eight
/// frame whose first `area_pixels` pixels change seven times in step.
fn gate_on_the_whole_frame(area_pixels: usize) -> Verdict {
    let mut rule_set = TRACE_2024;
    rule_set.luminance_flash.area.region = Region::WholeFrame;
    let video = Video {
        width: 8,
        height: 8,
        area_pixels,
        ..Video::full_frame((30, 1), toggling(BLACK, WHITE, &[2, 3, 4, 5, 6, 7, 8], 40))
    };
    analyse(&video.definition(), &[rule_set]).results[0].verdict
}

#[test]
fn a_gate_without_a_window_measures_the_whole_frame() {
    // No rule set of the project pairs the gate with the whole frame. The
    // limit types allow it, and the gate then has one window, the frame:
    // 16 of 64 pixels are 25%.
    assert_eq!(gate_on_the_whole_frame(16), Fail);
    assert_eq!(gate_on_the_whole_frame(15), Pass);
}
