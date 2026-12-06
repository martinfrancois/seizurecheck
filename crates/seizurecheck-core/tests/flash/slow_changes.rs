//! Changes that take more than one frame: which of them are transitions.
//!
//! Under WCAG, ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline's flash rule, a
//! change counts once it reaches the critical difference from the pixel's last turning point,
//! however long it takes, see
//! `docs/adr/0235-wcag-luminance-transitions-follow-adjacent-extrema.md` and
//! `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`.
//! The Trace Center's proposal, and the NHK/JBA guideline for scene changes, count a change when
//! it reaches the critical difference at most 66 ms after the first frame that shows it, see
//! `docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md`.
//! At 24 to 30 frames per second that is a change over two frames, at 50 and 60 over four.
//! `frame_rates.rs` holds that limit at every frame rate; the tests here hold the cases the
//! limits were decided on.
//!
//! The greys are 8-bit sRGB on a screen of 200 cd/m2: 0, 38, 56, 68, 77, 79,
//! 88, 89, 95, 96, 100, 103, 104, 107, 110, 113, 119, 121, 129 and 255 are 0,
//! 3.88, 7.91, 11.56, 14.84, 15.64, 19.52, 19.98, 22.89, 23.39, 25.49, 27.13,
//! 27.69, 29.41, 31.19, 33.03, 36.89, 38.24, 43.91 and 200 cd/m2.

use seizurecheck_core::analysis::{Analysis, CountKind, Limit, Verdict};
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, LuminanceTransition, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS,
    RuleSet,
};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::FRAME_RATES;

use crate::support::{
    ALL_FAIL, ALL_PASS, Fail, Pass, Video, analyse, assert_keeps_every_failure_within_the_lookback,
    grey, repeated, verdicts_of, within_the_lookback_alone,
};

/// The six verdicts when only the Trace Center's proposal, with its 66 ms, passes.
const ONLY_THE_PROPOSAL_PASSES: [Verdict; 6] = [Fail, Fail, Fail, Fail, Pass, Fail];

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
    // 7.75 cd/m2, five times a second: 23.39 cd/m2 between the turning points,
    // and no two steps reach 20 cd/m2. Only the proposal's 66 ms leave it out,
    // at 30 frames per second and with each frame twice at 60.
    let three_steps_each_way = [0, 56, 79, 96, 79, 56];
    assert_eq!(
        six_verdicts((30, 1), &three_steps_each_way, 40),
        ONLY_THE_PROPOSAL_PASSES
    );
    assert_eq!(
        six_verdicts((60, 1), &each_frame_twice(&three_steps_each_way), 40),
        ONLY_THE_PROPOSAL_PASSES
    );
}

// Figure 8 of Jordan and Vanderheiden 2024, the source of the 66 ms: pulses
// on a base of 20 cd/m2 that rise by 23.93 cd/m2 and fall in one step. Each
// pulse starts every 6 frames at 30 frames per second and every 12 at 60, 5
// a second, so a rise that counts makes ten transitions a second.

#[test]
fn only_the_proposal_leaves_out_the_three_step_rise_at_30_frames_per_second() {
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
    // (16.91 and 16.22). Only the proposal leaves the rises out.
    assert_eq!(
        six_verdicts((30, 1), &[89, 104, 119, 129, 89, 89], 40),
        ONLY_THE_PROPOSAL_PASSES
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
fn only_the_proposal_leaves_out_the_five_step_rise_at_60_frames_per_second() {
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
        ONLY_THE_PROPOSAL_PASSES
    );
}

#[test]
fn a_slow_triangle_counts_between_adjacent_peaks_and_valleys() {
    // What the 66 ms leave out under the proposal: 3.75 flashes a second between black and
    // 31.19 cd/m2, with rises and falls of 133 ms. No part of a rise reaches
    // 20 cd/m2 within 66 ms of its first frame: two steps are 15.64 cd/m2 at
    // 30 frames per second, and four are 15.64 at 60.
    assert_eq!(
        six_verdicts((30, 1), &[0, 56, 79, 96, 110, 96, 79, 56], 30),
        ONLY_THE_PROPOSAL_PASSES
    );
    assert_eq!(
        six_verdicts(
            (60, 1),
            &[
                0, 38, 56, 68, 79, 88, 96, 103, 110, 103, 96, 88, 79, 68, 56, 38
            ],
            30
        ),
        ONLY_THE_PROPOSAL_PASSES
    );
    assert_eq!(
        six_verdicts(
            (60, 1),
            &each_frame_twice(&[0, 56, 79, 96, 110, 96, 79, 56]),
            30
        ),
        ONLY_THE_PROPOSAL_PASSES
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
                all_six(&Video::full_frame(frame_rate.pair(), fades(second, steps))),
                [Pass; 6],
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
            all_six(&Video::full_frame(frame_rate.pair(), colours)),
            [Pass; 6],
            "{frame_rate:?}"
        );
    }
}

#[test]
fn a_slow_rise_before_three_flashes_counts_as_their_first_transition() {
    // The example of the paper's section 6.4.1, at 24 frames per second: a
    // rise from black to 60.11 cd/m2 over 750 ms, 18 frames, then three
    // flashes to black and back. The flashes are six transitions. The rise
    // gains at most 7.28 cd/m2 in two frames, so only the proposal leaves it
    // out. The paper says such a rise does not look like a flash; ADR 0325
    // accepts the failure.
    let mut levels: Vec<u16> = vec![0; 24];
    levels.extend([
        35, 51, 63, 73, 82, 89, 96, 102, 108, 113, 119, 124, 128, 133, 137, 141, 145, 149,
    ]);
    levels.extend([0, 149, 0, 149, 0, 149]);
    levels.extend(vec![149; 48]);
    let video = Video::full_frame((24, 1), levels.into_iter().map(grey).collect());
    assert_eq!(all_six(&video), [Fail, Fail, Fail, Fail, Pass, Fail]);
    // The flashes alone are scene changes under NHK/JBA rule 2; the rise
    // makes them break rule 1 too, which within 66 ms alone they do not.
    let breaks_rule_1 = |rule_set: RuleSet| {
        analyse(&video.definition(), &[rule_set]).results[0]
            .failures
            .iter()
            .any(|failure| failure.limit != Limit::SceneChanges)
    };
    assert!(breaks_rule_1(NHK_JBA_2020));
    assert!(!breaks_rule_1(within_the_lookback_alone(NHK_JBA_2020)));
}

#[test]
fn slow_excursions_still_need_the_critical_difference() {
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
        ONLY_THE_PROPOSAL_PASSES
    );
}

/// A triangle wave between black and grey `peak`: `steps` frames up, in equal steps of code
/// value, and `steps` down.
fn triangle(peak: u16, steps: u16) -> Vec<u16> {
    let up = (0..steps).map(|step| peak * step / steps);
    let down = (0..steps).map(|step| peak - peak * step / steps);
    up.chain(down).collect()
}

#[test]
fn a_slow_triangle_fails_above_three_flashes_a_second_and_passes_at_three() {
    // Between black and 31.19 cd/m2, 40 cycles. Eight frames each way at 60 frames per second are
    // 3.75 flashes a second; ten at 60, five at 30 and four at 24 are three, which is the limit.
    assert_eq!(
        six_verdicts((60, 1), &triangle(110, 8), 40),
        [Fail, Fail, Fail, Fail, Fail, Fail]
    );
    for (frame_rate, steps) in [((60, 1), 10), ((30, 1), 5), ((24, 1), 4)] {
        assert_eq!(
            six_verdicts(frame_rate, &triangle(110, steps), 40),
            [Pass; 6],
            "{steps} frames each way at {frame_rate:?}"
        );
    }
}

#[test]
fn one_slow_change_counts_when_the_other_changes_are_fast() {
    // A sawtooth between black and 31.19 cd/m2 at 30 frames per second: a rise over eight frames,
    // 233 ms, and a fall in one, 3.33 times a second. Seven transitions start within a second,
    // and the rises take far longer than the 167 ms that seven changes in a second leave each on
    // average. The NHK/JBA guideline passes it under its relaxed tier: no change exceeds 40 cd/m2
    // and the flashing lasts less than its limit.
    assert_eq!(
        six_verdicts((30, 1), &[0, 14, 28, 41, 55, 69, 83, 96, 110], 30),
        [Fail, Fail, Fail, Fail, Pass, Pass]
    );
}

#[test]
fn a_slow_full_swing_below_three_flashes_a_second_passes_the_flash_rules() {
    // Between black and white, eight frames each way at 30 frames per second: 1.88 flashes a
    // second. Each change is far over the critical difference, and there are too few of them. The
    // NHK/JBA guideline fails it for scene changes alone: each change of the whole frame gains
    // more than 40 cd/m2 within 66 ms, and four of them can start within a second.
    let analysis = crate::support::analyse(
        &Video::full_frame(
            (30, 1),
            repeated(
                &triangle(255, 8).into_iter().map(grey).collect::<Vec<_>>(),
                20,
            ),
        )
        .definition(),
        &RULE_SETS,
    );
    let verdicts: Vec<Verdict> = analysis
        .results
        .iter()
        .map(|result| result.verdict)
        .collect();
    assert_eq!(verdicts, [Pass, Pass, Pass, Pass, Pass, Fail]);
    let nhk_limits: Vec<_> = analysis.results[5]
        .failures
        .iter()
        .map(|failure| failure.limit)
        .collect();
    assert!(
        nhk_limits
            .iter()
            .all(|limit| matches!(limit, seizurecheck_core::analysis::Limit::SceneChanges)),
        "{nhk_limits:?}"
    );
}

/// Grey 125 is 41.03 cd/m2 and grey 90 is 20.45: a change between black and grey 125 in one
/// frame is more than the 40 cd/m2 of a scene change under the NHK/JBA guideline, and each step
/// over grey 90 is less.
const SCENE_LEVEL: u16 = 125;
const HALFWAY: u16 = 90;

/// A rise from black to grey 125 and back, and again, four changes within a second at 30 frames
/// per second, then two seconds of black. A change `in_two_steps` holds grey 90 for five
/// frames, 167 ms, on its way.
fn four_changes(in_two_steps: [bool; 4]) -> Vec<[u16; 3]> {
    let mut levels = vec![0; 30];
    let mut now = 0;
    for (change, two_steps) in in_two_steps.into_iter().enumerate() {
        let to = if change % 2 == 0 { SCENE_LEVEL } else { 0 };
        if two_steps {
            levels.extend([HALFWAY; 5]);
        }
        levels.extend([to; 2]);
        now = to;
    }
    levels.extend(vec![now; 60]);
    levels.into_iter().map(grey).collect()
}

#[test]
fn the_nhk_jba_guideline_keeps_the_66_ms_for_scene_changes() {
    // Four changes of the whole frame by 41.03 cd/m2 within a second break rule 2, which allows
    // three. A change made in two steps of about 20 cd/m2, 167 ms apart, gains less than 40 cd/m2
    // within 66 ms, so it is no scene change, however far apart its turning points are: two scene
    // changes are left, and the guideline passes. The flash rule sees four transitions, too few.
    let verdict = |in_two_steps| {
        verdicts_of(
            ViewingCondition::Default,
            &Video::full_frame((30, 1), four_changes(in_two_steps)).definition(),
            &[seizurecheck_core::rule_set::NHK_JBA_2020],
        )
    };
    assert_eq!(verdict([false; 4]), [Fail]);
    assert_eq!(verdict([false, true, true, false]), [Pass]);
}

/// At 30 frames per second: one second of black, a rise to grey 110 that
/// starts at frame 30, ten frames of grey 110, then seven changes between grey
/// 110 and white four frames apart, the first a rise, and a second of white.
/// `rise` is the greys of the rise, which ends at frame 30 + `rise.len()`.
fn a_rise_before_a_burst(rise: &[u16]) -> Vec<[u16; 3]> {
    let mut greys = vec![0; 30];
    greys.extend(rise);
    greys.resize(greys.len() + 10, 110);
    for change in 0..7 {
        let level = if change % 2 == 0 { 255 } else { 110 };
        greys.resize(greys.len() + 4, level);
    }
    greys.resize(greys.len() + 30, 255);
    greys.into_iter().map(grey).collect()
}

#[test]
fn a_slow_rise_less_than_a_second_before_a_burst_leaves_the_seven_changes_failing() {
    // The rise to grey 110, 31.19 cd/m2, takes eight frames, and no two
    // frames gain 20 cd/m2: it is a transition between turning points, at
    // grey 96, and none within 66 ms. Between turning points the burst's
    // first change, a rise 13 frames later, continues that run, which is
    // dated before the second that holds the other six (ADR 0263), so that
    // count finds six. Within 66 ms the slow rise is no transition and the
    // count finds all seven. A rule set that counts under either reading
    // fails when either count breaks the limit, so it fails here as it did
    // within 66 ms alone. WCAG counts between turning points alone and
    // passes.
    let slow = [38, 56, 68, 79, 89, 96, 103, 110];
    let analysis = |greys, rule_sets: &[RuleSet]| {
        let video = Video::full_frame((30, 1), greys);
        analyse(&video.definition(), rule_sets)
    };
    let verdicts = |greys| {
        let video = Video::full_frame((30, 1), greys);
        verdicts_of(ViewingCondition::Default, &video.definition(), &RULE_SETS)
    };
    assert_eq!(
        verdicts(a_rise_before_a_burst(&slow)),
        [Fail, Fail, Pass, Fail, Fail, Fail]
    );
    // A rise in one frame is a transition under both readings, and the
    // burst's first change continues its run: six in the second.
    assert_eq!(
        verdicts(a_rise_before_a_burst(&[110])),
        [Pass, Pass, Pass, Pass, Pass, Fail]
    );
    // Without the rise the seven changes fail every rule set.
    let mut without = a_rise_before_a_burst(&[110]);
    without[..30].fill(grey(110));
    assert_eq!(verdicts(without.clone()), [Fail; 6]);
    for (what, greys) in [
        ("the slow rise", a_rise_before_a_burst(&slow)),
        ("the fast rise", a_rise_before_a_burst(&[110])),
        ("the burst alone", without),
    ] {
        let broadcast = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020];
        assert_keeps_every_failure_within_the_lookback(
            &analysis(greys.clone(), &broadcast),
            &analysis(greys, &broadcast.map(within_the_lookback_alone)),
            what,
        );
    }
}

/// The verdicts of the six rule sets on `video`.
fn all_six(video: &Video) -> [Verdict; 6] {
    verdicts_of(ViewingCondition::Default, &video.definition(), &RULE_SETS)
}

/// The largest count of luminance transitions in the count timeline of `rule_set`.
fn largest_luminance_count(analysis: &Analysis, rule_set: &RuleSet) -> u32 {
    analysis
        .result(rule_set.id)
        .expect("a result for each rule set")
        .transition_counts
        .iter()
        .filter(|stretch| stretch.kind == CountKind::Luminance)
        .map(|stretch| stretch.count)
        .max()
        .unwrap_or(0)
}

#[test]
fn the_count_of_a_rule_set_that_counts_under_either_reading_is_the_larger_of_the_two() {
    // The burst after the slow rise of the test above: six changes between
    // turning points, seven within 66 ms. The count timeline of a rule set
    // that counts under either reading shows the larger count, seven.
    let slow = [38, 56, 68, 79, 89, 96, 103, 110];
    let video = Video::full_frame((30, 1), a_rise_before_a_burst(&slow));
    let between_turning_points = |mut rule_set: RuleSet| {
        rule_set.luminance_flash.luminance_transition = LuminanceTransition::AdjacentExtrema;
        rule_set
    };
    for rule_set in [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020] {
        let count = |rule_set: RuleSet| {
            largest_luminance_count(&analyse(&video.definition(), &[rule_set]), &rule_set)
        };
        let name = rule_set.standard;
        assert_eq!(count(between_turning_points(rule_set)), 6, "{name}");
        assert_eq!(count(within_the_lookback_alone(rule_set)), 7, "{name}");
        assert_eq!(count(rule_set), 7, "{name}");
    }
}
