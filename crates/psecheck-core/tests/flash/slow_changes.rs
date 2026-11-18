//! Changes that take more than one frame: which of them are transitions.
//!
//! Except for WCAG luminance between adjacent extrema, a change counts when it reaches the critical difference at most 66 ms
//! after the first frame that shows it, see
//! `docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md`.
//! At 24 to 30 frames per second that is a change over two frames, at 50 and
//! 60 over four. `frame_rates.rs` holds the limit at every frame rate; the
//! tests here hold the cases the limit was decided on.
//!
//! The greys are 8-bit sRGB on a screen of 200 cd/m2: 0, 38, 56, 68, 77, 79,
//! 88, 89, 95, 96, 100, 103, 104, 107, 110, 113, 119, 121, 129 and 255 are 0,
//! 3.88, 7.91, 11.56, 14.84, 15.64, 19.52, 19.98, 22.89, 23.39, 25.49, 27.13,
//! 27.69, 29.41, 31.19, 33.03, 36.89, 38.24, 43.91 and 200 cd/m2.

use psecheck_core::analysis::Verdict;
use psecheck_core::rule_set::RULE_SETS;
use psecheck_core::viewing_condition::ViewingCondition;
use psecheck_testgen::FRAME_RATES;

use crate::support::{ALL_FAIL, ALL_PASS, Fail, Pass, Video, grey, repeated, verdicts_of};

/// The verdicts of all six rule sets on a full frame that shows `pattern`,
/// one grey per frame, `times` times over.
fn six_verdicts(frame_rate: (u32, u32), pattern: &[u16], times: usize) -> [Verdict; 6] {
    let pattern: Vec<[u16; 3]> = pattern.iter().copied().map(grey).collect();
    let video = Video::full_frame(frame_rate, repeated(&pattern, times));
    verdicts_of(ViewingCondition::Default, &video.definition(), &RULE_SETS)
}

/// Each grey of `pattern` twice: the same pictures in a file of twice the
/// frame rate.
fn each_frame_twice(pattern: &[u16]) -> Vec<u16> {
    pattern.iter().flat_map(|&level| [level, level]).collect()
}

/// The flicker of the report that led to ADR 0194: black, one blended frame,
/// the bright level, one blended frame. No step reaches 20 cd/m2 (14.84 and
/// 16.35), the swing is 31.19.
const ONE_BLENDED_FRAME_EACH_WAY: [u16; 4] = [0, 77, 110, 77];

#[test]
fn a_flicker_with_one_blended_frame_on_each_side_fails() {
    // At 30 frames per second it flashes 7.5 times a second.
    assert_eq!(
        six_verdicts((30, 1), &ONE_BLENDED_FRAME_EACH_WAY, 60),
        [Fail; 6]
    );
    // The same swing without the blended frames, which failed before too.
    assert_eq!(six_verdicts((30, 1), &[0, 0, 110, 110], 60), [Fail; 6]);
}

#[test]
fn the_same_pictures_get_the_same_verdict_at_twice_the_frame_rate() {
    // A file at 60 frames per second that shows each picture twice puts the
    // same light on the screen as the file at 30.
    assert_eq!(
        six_verdicts((60, 1), &each_frame_twice(&ONE_BLENDED_FRAME_EACH_WAY), 60),
        [Fail; 6]
    );
    // A rise and a fall over three frames each, in steps of 7.91, 7.73 and
    // 7.75 cd/m2, five times a second: no two steps reach 20 cd/m2, so it
    // passes the other five rule sets at 30 frames per second and with each frame twice at 60.
    let three_steps_each_way = [0, 56, 79, 96, 79, 56];
    assert_eq!(
        six_verdicts((30, 1), &three_steps_each_way, 40),
        [Pass, Pass, Fail, Pass, Pass, Pass]
    );
    assert_eq!(
        six_verdicts((60, 1), &each_frame_twice(&three_steps_each_way), 40),
        [Pass, Pass, Fail, Pass, Pass, Pass]
    );
}

// Figure 8 of Jordan and Vanderheiden 2024, the source of the 66 ms: pulses
// on a base of 20 cd/m2 that rise by 23.93 cd/m2 and fall in one step. Each
// pulse starts every 6 frames at 30 frames per second and every 12 at 60, 5
// a second, so a rise that counts makes ten transitions a second.

#[test]
fn only_wcag_counts_the_three_step_rise_at_30_frames_per_second() {
    // Row C: 19.98, 33.03, 43.91 cd/m2, steps of 13.05 and 10.88.
    assert_eq!(
        six_verdicts((30, 1), &[89, 113, 129, 89, 89, 89], 40),
        [Fail; 6]
    );
    // Row D: 19.98, 25.49, 43.91 cd/m2, steps of 5.51 and 18.42.
    assert_eq!(
        six_verdicts((30, 1), &[89, 100, 129, 89, 89, 89], 40),
        [Fail; 6]
    );
    // Row E: 19.98, 27.69, 36.89, 43.91 cd/m2. No two steps reach 20 cd/m2
    // (16.91 and 16.22). Only WCAG counts both the rises and falls.
    assert_eq!(
        six_verdicts((30, 1), &[89, 104, 119, 129, 89, 89], 40),
        [Pass, Pass, Fail, Pass, Pass, Pass]
    );
}

#[test]
fn a_rise_that_starts_slowly_counts_when_its_last_two_frames_reach_the_critical_difference() {
    // 19.98, 22.89, 29.41, 43.91 cd/m2: three frames above the base, like
    // row E, and the last two gain 21.02 cd/m2 from the 22.89 before them.
    // The change away from 22.89 takes two frames, so it is a transition.
    assert_eq!(
        six_verdicts((30, 1), &[89, 95, 107, 129, 89, 89], 40),
        [Fail; 6]
    );
}

#[test]
fn a_change_over_two_frames_starts_the_run_that_a_later_change_in_its_direction_continues() {
    // Black, a rise to 31.19 cd/m2 over two frames, a hold, and from frame
    // 15 on white and 31.19 cd/m2 in turn every four frames: seven changes
    // of direction in 0.8 s. The first of them, at frame 15, rises like the
    // rise at frame 7, less than a second after it, so it continues that
    // run, which is dated at frame 7. Six runs are left within any second.
    // The NHK/JBA guideline is left out: it counts these changes of the
    // whole frame as scene changes.
    let mut levels: Vec<u16> = vec![0, 0, 0, 0, 0, 0, 77];
    levels.extend([110; 8]);
    for _ in 0..3 {
        levels.extend([255, 255, 255, 255, 110, 110, 110, 110]);
    }
    levels.extend([255; 8]);
    let five_verdicts = |levels: &[u16]| {
        Video::full_frame((30, 1), levels.iter().copied().map(grey).collect()).verdicts()
    };
    assert_eq!(five_verdicts(&levels), ALL_PASS);
    // Without the rise before it, the same flicker is seven runs in 0.8 s.
    assert_eq!(five_verdicts(&levels[10..]), ALL_FAIL);
}

#[test]
fn only_wcag_counts_the_five_step_rise_at_60_frames_per_second() {
    // 19.98, 25.49, 29.41, 33.03, 43.91 cd/m2: no three steps reach 20 cd/m2
    // (13.05 and 18.42).
    assert_eq!(
        six_verdicts(
            (60, 1),
            &[89, 100, 107, 113, 129, 89, 89, 89, 89, 89, 89, 89],
            40
        ),
        [Fail; 6]
    );
    // 19.98, 25.49, 29.41, 33.03, 38.24, 43.91 cd/m2: no four steps reach
    // 20 cd/m2 (18.26 and 18.42).
    assert_eq!(
        six_verdicts(
            (60, 1),
            &[89, 100, 107, 113, 121, 129, 89, 89, 89, 89, 89, 89],
            40
        ),
        [Pass, Pass, Fail, Pass, Pass, Pass]
    );
}

#[test]
fn wcag_counts_a_slow_triangle_between_adjacent_peaks_and_valleys() {
    // What the 66 ms leave out under the other rule sets: 3.75 flashes a second between black and
    // 31.19 cd/m2, with rises and falls of 133 ms. No part of a rise reaches
    // 20 cd/m2 within 66 ms of its first frame: two steps are 15.64 cd/m2 at
    // 30 frames per second, and four are 15.64 at 60.
    assert_eq!(
        six_verdicts((30, 1), &[0, 56, 79, 96, 110, 96, 79, 56], 30),
        [Pass, Pass, Fail, Pass, Pass, Pass]
    );
    assert_eq!(
        six_verdicts(
            (60, 1),
            &[
                0, 38, 56, 68, 79, 88, 96, 103, 110, 103, 96, 88, 79, 68, 56, 38
            ],
            30
        ),
        [Pass, Pass, Fail, Pass, Pass, Pass]
    );
    assert_eq!(
        six_verdicts(
            (60, 1),
            &each_frame_twice(&[0, 56, 79, 96, 110, 96, 79, 56]),
            30
        ),
        [Pass, Pass, Fail, Pass, Pass, Pass]
    );
}

/// A fade from black to white in `steps` frames, half a second of white,
/// a fade back and half a second of black, four times over. The code values
/// rise in equal steps.
fn fades(frames_per_second: usize, steps: usize) -> Vec<[u16; 3]> {
    let level = |step: usize| {
        let code = u16::try_from(255 * step / steps).expect("at most 255");
        grey(code)
    };
    let mut cycle: Vec<[u16; 3]> = (0..=steps).map(level).collect();
    cycle.extend(vec![grey(255); frames_per_second / 2]);
    cycle.extend((0..=steps).rev().map(level));
    cycle.extend(vec![grey(0); frames_per_second / 2]);
    repeated(&cycle, 4)
}

#[test]
fn fades_between_black_and_white_pass_at_every_frame_rate() {
    // A fade is one rise or one fall however many of its frames are
    // transitions, so four fades each way are eight runs in more than six
    // seconds.
    for frame_rate in FRAME_RATES {
        let second = frame_rate.one_second;
        for steps in [second, second / 2, second / 5] {
            assert_eq!(
                Video::full_frame(frame_rate.pair(), fades(second, steps)).verdicts(),
                ALL_PASS,
                "a fade over {steps} frames at {frame_rate:?}"
            );
        }
    }
}

#[test]
fn a_chain_of_dissolves_passes_at_every_frame_rate() {
    // Dissolves of half a second between these greys, one after the other
    // without a hold: nine changes of direction in four and a half seconds.
    const STOPS: [usize; 10] = [0, 255, 60, 220, 30, 255, 0, 200, 40, 255];
    for frame_rate in FRAME_RATES {
        let steps = frame_rate.half_second;
        let colours = STOPS
            .windows(2)
            .flat_map(|pair| {
                (0..steps).map(move |step| {
                    let code = (pair[0] * (steps - step) + pair[1] * step) / steps;
                    grey(u16::try_from(code).expect("at most 255"))
                })
            })
            .collect();
        assert_eq!(
            Video::full_frame(frame_rate.pair(), colours).verdicts(),
            ALL_PASS,
            "{frame_rate:?}"
        );
    }
}

#[test]
fn wcag_counts_a_slow_rise_before_three_flashes() {
    // The example of the paper's section 6.4.1, at 24 frames per second: a
    // rise from black to 60.11 cd/m2 over 750 ms, 18 frames, then three
    // flashes to black and back. The flashes are six transitions. The rise
    // gains at most 7.28 cd/m2 in two frames. Only WCAG counts it among
    // the rule sets without a relaxed tier.
    let mut levels: Vec<u16> = vec![0; 24];
    levels.extend([
        35, 51, 63, 73, 82, 89, 96, 102, 108, 113, 119, 124, 128, 133, 137, 141, 145, 149,
    ]);
    levels.extend([0, 149, 0, 149, 0, 149]);
    levels.extend(vec![149; 48]);
    let colours = levels.into_iter().map(grey).collect();
    assert_eq!(
        Video::full_frame((24, 1), colours).verdicts(),
        [Pass, Pass, Fail, Pass, Pass]
    );
}

#[test]
fn wcag_slow_excursions_still_need_the_critical_difference() {
    // At 60 fps these cycles flash five times a second. Grey 89 reaches
    // 19.98 cd/m2 and 90 reaches 20.45; no four steps gain 20 cd/m2.
    assert_eq!(
        six_verdicts(
            (60, 1),
            &[0, 38, 56, 68, 79, 88, 89, 88, 79, 68, 56, 38],
            24
        ),
        [Pass; 6]
    );
    assert_eq!(
        six_verdicts(
            (60, 1),
            &[0, 38, 56, 68, 79, 88, 90, 88, 79, 68, 56, 38],
            24
        ),
        [Pass, Pass, Fail, Pass, Pass, Pass]
    );
}
