//! The lenient readings seizurecheck evaluates. Each failure says which of its
//! rule set's interpretations it rests on: read leniently, that
//! interpretation alone would remove it. It also says whether it is gone
//! when all of them are read leniently together, and each result says
//! whether its verdict would be a pass then. The verdict itself is always
//! the one of the readings seizurecheck applies, see
//! `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.

use seizurecheck_core::analysis::{Limit, RuleSetResult, Verdict};
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, Interpretation, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet,
};
use seizurecheck_testgen::{FRAME_RATES, VideoDefinition};

use crate::nhk_jba::{EIGHT_BY_EIGHT, GENTLE_BRIGHT, GENTLE_DARK, THIRTY, areas_at, video};
use crate::red::{CYAN, JUST_RED};
use crate::support::{
    AT_MILLISECONDS, BLACK, Fail, Pass, RED, Video, WHITE, WITHOUT_A_TIER, analyse,
    analyse_at_milliseconds, changing_at_milliseconds, grey, toggling,
};

/// What the lenient readings do to one failure: its kind, the ids of the
/// interpretations it rests on, and whether all evaluated readings together
/// remove it.
type Outcome = (FlashKind, Vec<&'static str>, bool);

/// The result of `rule_set` alone on `definition`.
fn result_of(definition: &VideoDefinition, rule_set: &RuleSet) -> RuleSetResult {
    analyse(definition, &[*rule_set]).results.remove(0)
}

/// The outcome of each failure of `result`, each different one once, in the
/// order of the failures, with what the result says the verdict would be
/// under the lenient readings. The verdict itself must be a fail.
fn outcomes(result: &RuleSetResult) -> (Vec<Outcome>, Verdict) {
    assert_eq!(result.verdict, Fail, "{}", result.rule_set.id.as_str());
    let mut outcomes: Vec<Outcome> = Vec::new();
    for failure in &result.failures {
        let rests_on = result
            .rests_on(failure.lenient)
            .map(|interpretation| interpretation.id)
            .collect();
        let outcome = (failure.kind, rests_on, failure.lenient.removed_together);
        if !outcomes.contains(&outcome) {
            outcomes.push(outcome);
        }
    }
    (outcomes, result.verdict_under_lenient_readings)
}

/// The ids of `interpretations`.
fn ids<'a>(interpretations: impl Iterator<Item = &'a Interpretation>) -> Vec<&'static str> {
    interpretations
        .map(|interpretation| interpretation.id)
        .collect()
}

/// Six flashes of two frames each, with leading edges `apart` frames apart,
/// on the whole frame.
fn flashes(frame_rate: (u32, u32), apart: usize) -> VideoDefinition {
    let changes: Vec<usize> = (0..6)
        .flat_map(|flash| [2 + flash * apart, 4 + flash * apart])
        .collect();
    Video::full_frame(frame_rate, toggling(BLACK, WHITE, &changes, 6 * apart + 10)).definition()
}

/// A whole frame of grey that takes each level of `levels` from its frame
/// on, for `frames` frames at 30 frames per second.
fn levels(frames: usize, levels: &[(usize, u16)]) -> VideoDefinition {
    let colours = (0..frames)
        .map(|frame| {
            let &(_, level) = levels
                .iter()
                .rev()
                .find(|&&(from, _)| from <= frame)
                .expect("a level from frame 0 on");
            grey(level)
        })
        .collect();
    Video::full_frame((30, 1), colours).definition()
}

// The allowance of ITU-R and Ofcom for flashes whose leading edges are far
// enough apart: 334 ms at 60 Hz and 360 ms at 50 Hz under ITU-R, 9 frames
// under Ofcom. seizurecheck gives it no test of its own, so a pixel fails on its
// count. When the rises and the falls are both that far apart, seven
// transitions never fit within one second. When only one direction is, they
// can. Read leniently, a pixel whose runs in either direction are each far
// enough apart passes: at 334 ms under ITU-R, the smaller of its two
// numbers, and at 360 ms under Ofcom, its 9 frames at 25 frames per second.

/// The interpretation of ITU-R BT.1702-3 for the allowance.
const ITU_R_PACING: &str = "pacing-follows-from-the-count";

/// The interpretation of Ofcom for the allowance.
const OFCOM_PACING: &str = "ofcom-pacing-follows-from-the-count";

/// What `result` says of the allowance: its verdict, the ids each failure
/// rests on, each different list once, and the verdict under the lenient
/// readings.
fn pacing_readings(result: &RuleSetResult) -> (Verdict, Vec<Vec<&'static str>>, Verdict) {
    let mut rests_on: Vec<Vec<&'static str>> = Vec::new();
    for failure in &result.failures {
        let ids = ids(result.rests_on(failure.lenient));
        if !rests_on.contains(&ids) {
            rests_on.push(ids);
        }
    }
    (
        result.verdict,
        rests_on,
        result.verdict_under_lenient_readings,
    )
}

/// A whole frame that turns white and black at the frames of `changes`, at
/// `frame_rate`, with ten frames after the last change.
fn changes_at(frame_rate: (u32, u32), changes: &[usize]) -> VideoDefinition {
    let frames = changes.last().expect("a change") + 10;
    Video::full_frame(frame_rate, toggling(BLACK, WHITE, changes, frames)).definition()
}

/// Four rises `apart` frames apart, each fall but the last one frame before
/// the next rise, and the last fall two frames after the last rise: seven
/// changes within `2 * apart + 3` frames, with the rises paced and the falls
/// not. With `dark` the frame starts white, so the falls are paced instead.
fn one_direction_apart(frame_rate: (u32, u32), apart: usize, dark: bool) -> VideoDefinition {
    let changes = [
        2,
        1 + apart,
        2 + apart,
        1 + 2 * apart,
        2 + 2 * apart,
        1 + 3 * apart,
        2 + 3 * apart,
        4 + 3 * apart,
    ];
    let (first, other) = if dark { (WHITE, BLACK) } else { (BLACK, WHITE) };
    let frames = 4 + 3 * apart + 10;
    Video::full_frame(frame_rate, toggling(first, other, &changes, frames)).definition()
}

#[test]
fn itu_r_fails_rises_360_ms_apart_with_close_falls_resting_on_the_pacing_reading() {
    // The clips of issue 418. At 25 frames per second the rises at frames 2,
    // 11, 20 and 29 are 360 ms apart, and the changes from the fall at frame
    // 10 to the fall at frame 34 are seven within 960 ms. At 30 frames per
    // second the rises are 11 frames, 366.7 ms, apart, and at 50 frames per
    // second 18 frames, 360 ms.
    let clips = [
        ((25, 1), [2, 10, 11, 19, 20, 28, 29, 34]),
        ((30, 1), [2, 12, 13, 23, 24, 34, 35, 40]),
        ((50, 1), [2, 19, 20, 37, 38, 55, 56, 62]),
    ];
    for (frame_rate, changes) in clips {
        assert_eq!(
            pacing_readings(&result_of(
                &changes_at(frame_rate, &changes),
                &ITU_R_BT1702_3
            )),
            (Fail, vec![vec![ITU_R_PACING]], Pass),
            "{frame_rate:?}"
        );
    }
}

#[test]
fn ofcom_fails_rises_360_ms_apart_with_close_falls_resting_on_its_pacing_reading() {
    // The clip of the comment of 2026-12-03 on issue 418, at 25 frames per
    // second: the rises at frames 2, 11, 20 and 29 are 9 frames, 360 ms,
    // apart, and the falls at frames 10 and 12 only 80 ms. At 25 frames per
    // second 9 frames are 360 ms, so the failure does not rest on reading
    // the 9 frames as 360 ms.
    let clip = changes_at((25, 1), &[2, 10, 11, 12, 20, 21, 29, 30]);
    assert_eq!(
        pacing_readings(&result_of(&clip, &OFCOM_ANNEX_1)),
        (Fail, vec![vec![OFCOM_PACING]], Pass)
    );
    assert_eq!(
        pacing_readings(&result_of(&clip, &ITU_R_BT1702_3)),
        (Fail, vec![vec![ITU_R_PACING]], Pass)
    );
}

#[test]
fn flashes_with_both_edges_9_frames_apart_pass_at_25_frames_per_second() {
    // The control of issue 418: 8 frames on and 1 off, and the control of
    // its comment of 2026-12-03: 2 frames on and 7 off. Both rises and falls
    // are 9 frames apart, so seven changes span more than one second.
    for changes in [
        [2, 10, 11, 19, 20, 28, 29, 37],
        [2, 4, 11, 13, 20, 22, 29, 31],
    ] {
        let clip = changes_at((25, 1), &changes);
        for rule_set in [ITU_R_BT1702_3, OFCOM_ANNEX_1] {
            assert_eq!(
                pacing_readings(&result_of(&clip, &rule_set)),
                (Pass, vec![], Pass),
                "{changes:?} {}",
                rule_set.id.as_str()
            );
        }
    }
}

#[test]
fn leading_edges_in_one_direction_334_ms_apart_pass_the_lenient_reading_of_itu_r() {
    // The fewest whole frames that last 334 ms or more, and one frame less,
    // in the order of `FRAME_RATES`: 24, 24,000/1,001, 25, 30,000/1,001, 30,
    // 50, 60,000/1,001, 60 and 120 frames per second. 8 frames at
    // 24,000/1,001, 10 frames at 30,000/1,001 and 20 frames at 60,000/1,001
    // frames per second are 333.67 ms. The content can't change which
    // leading edges are far enough apart, so one kind of content is enough.
    let apart: [usize; FRAME_RATES.len()] = [9, 9, 9, 11, 11, 17, 21, 21, 41];
    for (frame_rate, apart) in FRAME_RATES.into_iter().zip(apart) {
        for dark in [false, true] {
            let readings = |apart| {
                pacing_readings(&result_of(
                    &one_direction_apart(frame_rate.pair(), apart, dark),
                    &ITU_R_BT1702_3,
                ))
            };
            assert_eq!(
                readings(apart),
                (Fail, vec![vec![ITU_R_PACING]], Pass),
                "{apart} frames at {frame_rate:?}, dark {dark}"
            );
            assert_eq!(
                readings(apart - 1),
                (Fail, vec![vec![]], Fail),
                "{} frames at {frame_rate:?}, dark {dark}",
                apart - 1
            );
        }
    }
}

#[test]
fn leading_edges_in_one_direction_360_ms_apart_pass_the_lenient_reading_of_ofcom() {
    // The fewest whole frames that last 360 ms or more, and one frame less,
    // in the order of `FRAME_RATES`. 9 frames at 25 and 18 at 50 frames per
    // second are exactly 360 ms.
    let apart: [usize; FRAME_RATES.len()] = [9, 9, 9, 11, 11, 18, 22, 22, 44];
    for (frame_rate, apart) in FRAME_RATES.into_iter().zip(apart) {
        for dark in [false, true] {
            let readings = |apart| {
                pacing_readings(&result_of(
                    &one_direction_apart(frame_rate.pair(), apart, dark),
                    &OFCOM_ANNEX_1,
                ))
            };
            assert_eq!(
                readings(apart),
                (Fail, vec![vec![OFCOM_PACING]], Pass),
                "{apart} frames at {frame_rate:?}, dark {dark}"
            );
            assert_eq!(
                readings(apart - 1),
                (Fail, vec![vec![]], Fail),
                "{} frames at {frame_rate:?}, dark {dark}",
                apart - 1
            );
        }
    }
}

#[test]
fn leading_edges_exactly_334_ms_and_360_ms_apart_are_far_enough() {
    // At 1,000 frames per second a frame is 1 ms.
    let readings = |apart, rule_set: &RuleSet| {
        pacing_readings(&result_of(
            &one_direction_apart((1_000, 1), apart, false),
            rule_set,
        ))
    };
    assert_eq!(
        readings(334, &ITU_R_BT1702_3),
        (Fail, vec![vec![ITU_R_PACING]], Pass)
    );
    assert_eq!(readings(333, &ITU_R_BT1702_3), (Fail, vec![vec![]], Fail));
    assert_eq!(
        readings(360, &OFCOM_ANNEX_1),
        (Fail, vec![vec![OFCOM_PACING]], Pass)
    );
    assert_eq!(readings(359, &OFCOM_ANNEX_1), (Fail, vec![vec![]], Fail));
}

#[test]
fn at_variable_frame_times_the_leading_edges_are_measured_on_their_times() {
    // Frames come 17, 33 and 50 ms apart in turn, with a frame at each
    // change. The rises are `apart` ms apart, each fall but the last comes
    // 4 ms before the next rise, and the last fall 40 ms after the last rise.
    let readings = |apart: i64, rule_set: &RuleSet| {
        let rises = [100, 100 + apart, 100 + 2 * apart, 100 + 3 * apart];
        let changes = [
            rises[0],
            rises[1] - 4,
            rises[1],
            rises[2] - 4,
            rises[2],
            rises[3] - 4,
            rises[3],
            rises[3] + 40,
        ];
        let (colours, times) = changing_at_milliseconds((BLACK, WHITE), &changes, &[], 3_000);
        let definition = Video::full_frame(AT_MILLISECONDS, colours).definition();
        pacing_readings(
            &analyse_at_milliseconds(&definition, &times, &[*rule_set])
                .results
                .remove(0),
        )
    };
    assert_eq!(
        readings(334, &ITU_R_BT1702_3),
        (Fail, vec![vec![ITU_R_PACING]], Pass)
    );
    assert_eq!(readings(333, &ITU_R_BT1702_3), (Fail, vec![vec![]], Fail));
    assert_eq!(
        readings(360, &OFCOM_ANNEX_1),
        (Fail, vec![vec![OFCOM_PACING]], Pass)
    );
    assert_eq!(readings(359, &OFCOM_ANNEX_1), (Fail, vec![vec![]], Fail));
}

#[test]
fn ofcoms_nine_frames_read_as_frames_of_the_video_are_not_evaluated() {
    // At 30 frames per second 9 frames are 300 ms. Flashes whose rises and
    // falls are both 9 frames apart put seven transitions within 900 ms, so
    // they fail, and the either-direction reading at 360 ms does not remove
    // them. Read as 9 frames of the video, the allowance would accept them,
    // but that needs a second count of the leading edges, which seizurecheck
    // does not run.
    let result = result_of(&flashes((30, 1), 9), &OFCOM_ANNEX_1);
    assert_eq!(
        outcomes(&result),
        (vec![(FlashKind::Luminance, vec![], false)], Fail)
    );
    let [failure, ..] = result.failures.as_slice() else {
        panic!("a failure: {:?}", result.failures);
    };
    assert!(ids(result.not_evaluated_for(failure.findings())).contains(&"nine-frames-are-360-ms"));
    // The same holds when only the rises are 9 frames apart: a leading edge
    // can be a rise or a fall.
    let result = result_of(&one_direction_apart((30, 1), 9, false), &OFCOM_ANNEX_1);
    assert_eq!(
        outcomes(&result),
        (vec![(FlashKind::Luminance, vec![], false)], Fail)
    );
    for failure in &result.failures {
        assert!(
            ids(result.not_evaluated_for(failure.findings())).contains(&"nine-frames-are-360-ms")
        );
    }
}

#[test]
fn a_failure_that_both_readings_of_ofcom_remove_together_rests_on_neither_alone() {
    // Greys 64, 109 and 139 are 10.25, 30.59 and 51.64 cd/m2. The rise at
    // frame 32 comes one second after the rise at frame 2, so it starts a
    // run, and the rise at frame 36 is 4 frames after it. The fall at frame
    // 42 is 8 frames after the fall at frame 34, and the rises at frames 36,
    // 47 and 58 are 11 frames, 366.7 ms, apart.
    //
    // At frame 60, eight runs fall within one second. Without the run at
    // frame 32, seven remain. Their falls are still close, and their rises
    // are 360 ms or more apart: only both lenient readings together accept
    // them.
    let definition = levels(
        100,
        &[
            (0, 64),
            (2, 109),
            (32, 139),
            (34, 64),
            (36, 139),
            (42, 64),
            (47, 139),
            (53, 64),
            (58, 139),
            (60, 64),
        ],
    );
    let result = result_of(&definition, &OFCOM_ANNEX_1);
    assert_eq!(
        outcomes(&result),
        (vec![(FlashKind::Luminance, vec![], true)], Pass)
    );
}

// A pixel's last direction expires after the counting window. Read
// leniently, it never expires: a transition in the direction of the last one
// continues that run however long ago it was.

/// A rise one second after the last rise, then `flashes` flashes 4 frames
/// long.
fn a_rise_after_a_pause(flashes: usize) -> VideoDefinition {
    let mut steps = vec![(0, 64), (2, 109), (32, 139)];
    for flash in 0..flashes {
        steps.extend([(34 + 4 * flash, 64), (36 + 4 * flash, 139)]);
    }
    levels(90, &steps)
}

#[test]
fn a_run_after_a_pause_decides_every_rule_set_without_a_tier_on_the_expiry_reading_alone() {
    // Seven runs within 12 frames, the first of them the rise at frame 32,
    // one second after the rise at frame 2. Without it six remain.
    let definition = a_rise_after_a_pause(3);
    for rule_set in WITHOUT_A_TIER {
        let (failures, verdict_under_lenient_readings) =
            outcomes(&result_of(&definition, &rule_set));
        assert_ne!(failures.len(), 0, "{}", rule_set.id.as_str());
        for (_, rests_on, removed_together) in failures {
            assert_eq!(
                (rests_on, removed_together),
                (vec!["runs-in-a-half-open-second"], true),
                "{}",
                rule_set.id.as_str()
            );
        }
        assert_eq!(
            verdict_under_lenient_readings,
            Pass,
            "{}",
            rule_set.id.as_str()
        );
    }
}

#[test]
fn a_run_after_a_pause_that_the_count_does_not_need_decides_nothing() {
    // Two flashes more: eight runs remain without the rise at frame 32.
    let definition = a_rise_after_a_pause(5);
    for rule_set in WITHOUT_A_TIER {
        let (failures, verdict_under_lenient_readings) =
            outcomes(&result_of(&definition, &rule_set));
        assert_ne!(failures.len(), 0, "{}", rule_set.id.as_str());
        for (_, rests_on, removed_together) in failures {
            assert_eq!(
                (rests_on, removed_together),
                (vec![], false),
                "{}",
                rule_set.id.as_str()
            );
        }
        assert_eq!(
            verdict_under_lenient_readings,
            Fail,
            "{}",
            rule_set.id.as_str()
        );
    }
}

/// The limit each failure of `result` breaks, by name, with the ids of the
/// interpretations it rests on and whether the lenient readings remove it
/// together, each different one once, sorted.
fn by_limit(result: &RuleSetResult) -> Vec<(&'static str, Vec<&'static str>, bool)> {
    let mut found = Vec::new();
    for failure in &result.failures {
        let limit = match failure.limit {
            Limit::Flashes => "flashes",
            Limit::RelaxedFlashes => "relaxed flashes",
            Limit::RelaxedStrength => "relaxed strength",
            Limit::RelaxedDuration { .. } => "relaxed duration",
            Limit::SceneChanges => "scene changes",
        };
        let rests_on = result
            .rests_on(failure.lenient)
            .map(|interpretation| interpretation.id)
            .collect();
        let outcome = (limit, rests_on, failure.lenient.removed_together);
        if !found.contains(&outcome) {
            found.push(outcome);
        }
    }
    found.sort();
    found
}

#[test]
fn a_run_after_a_pause_decides_the_relaxed_tier_and_no_scene_change() {
    // Greys 64 and 139 differ by 41.39 cd/m2, so under NHK/JBA every run
    // after frame 32 breaks the strength limit of the relaxed tier, and the
    // changes from frame 34 on are scene changes. The rise at frame 32 is
    // no scene change, so the scene changes rest on no reading.
    let expiry = "runs-in-a-half-open-second";
    let result = result_of(&a_rise_after_a_pause(3), &NHK_JBA_2020);
    assert_eq!(
        by_limit(&result),
        [
            ("relaxed strength", vec![expiry], true),
            ("scene changes", vec![], false),
        ]
    );
    assert_eq!(result.verdict_under_lenient_readings, Fail);
    // With two flashes more, eleven runs break the tier's flash limit of 5
    // flashes, and only ten without the rise at frame 32. The ten still
    // need the tier and break its strength limit.
    let result = result_of(&a_rise_after_a_pause(5), &NHK_JBA_2020);
    assert_eq!(
        by_limit(&result),
        [
            ("relaxed flashes", vec![expiry], true),
            ("relaxed strength", vec![], false),
            ("scene changes", vec![], false),
        ]
    );
}

#[test]
fn a_strong_run_after_a_pause_decides_the_relaxed_strength_after_it_leaves_the_ring() {
    // Grey 165 is 75.3 cd/m2, 44.7 above grey 109, so the rise at frame 32,
    // one second after the rise at frame 2, is a strong run. The gentle
    // flashes between greys 165 and 139 after it are not strong, and the
    // eleventh of their runs, at frame 54, pushes the strong one out of the
    // ring of eleven while it is still inside the counting window.
    let mut steps = vec![(0, 64), (2, 109), (32, 165)];
    for flash in 0..7 {
        steps.extend([(34 + 4 * flash, 139), (36 + 4 * flash, 165)]);
    }
    let result = result_of(&levels(120, &steps), &NHK_JBA_2020);
    let strength: Vec<_> = by_limit(&result)
        .into_iter()
        .filter(|&(limit, ..)| limit == "relaxed strength")
        .collect();
    assert_eq!(
        strength,
        [("relaxed strength", vec!["runs-in-a-half-open-second"], true)]
    );
}

// ITU-R, Ofcom and NHK/JBA have no red flash rule of their own and take
// ISO's. Read leniently, their texts limit no red flash.

#[test]
fn a_red_flash_rests_on_the_iso_definition_where_the_text_has_none() {
    // The red and the cyan are as bright, so only the colour changes.
    let definition = Video::full_frame(
        (30, 1),
        toggling(JUST_RED, CYAN, &[2, 3, 4, 5, 6, 7, 8], 40),
    )
    .definition();
    for rule_set in [ITU_R_BT1702_3, OFCOM_ANNEX_1, NHK_JBA_2020] {
        assert_eq!(
            outcomes(&result_of(&definition, &rule_set)),
            (
                vec![(
                    FlashKind::Red,
                    vec!["red-flash-by-the-iso-definition"],
                    true
                )],
                Pass
            ),
            "{}",
            rule_set.id.as_str()
        );
    }
    // ISO's own text defines the red flash.
    assert_eq!(
        outcomes(&result_of(&definition, &ISO_9241_391)),
        (vec![(FlashKind::Red, vec![], false)], Fail)
    );
}

#[test]
fn a_red_flash_that_is_also_a_luminance_flash_fails_under_both_readings() {
    let definition =
        Video::full_frame((30, 1), toggling(BLACK, RED, &[2, 3, 4, 5, 6, 7, 8], 40)).definition();
    assert_eq!(
        outcomes(&result_of(&definition, &OFCOM_ANNEX_1)),
        (
            vec![
                (FlashKind::Luminance, vec![], false),
                (
                    FlashKind::Red,
                    vec!["red-flash-by-the-iso-definition"],
                    true
                ),
            ],
            Fail
        )
    );
}

// NHK/JBA's relaxed tier lasts no more than 2 seconds. A ring full of runs
// inside the second can't say when the flashing began, so seizurecheck dates it
// from the start of that second. Read leniently, it begins with the oldest
// run the ring holds.

#[test]
fn flashing_dated_from_the_start_of_its_second_rests_on_that_date() {
    // The video of the test that dates flashing faster than the rings hold:
    // dated from frame 47, the flashing lasts one frame more than 2 seconds
    // at frame 168. The oldest run of the ring that dates it is far later.
    let every_frame: Vec<usize> = (1..=168).collect();
    let later: Vec<usize> = (100..=106).chain(160..=166).collect();
    let definition = areas_at(
        (60, 1),
        EIGHT_BY_EIGHT,
        GENTLE_DARK,
        vec![
            (16, toggling(GENTLE_DARK, GENTLE_BRIGHT, &every_frame, 260)),
            (1, toggling(GENTLE_DARK, GENTLE_BRIGHT, &later, 260)),
        ],
    );
    assert_eq!(
        outcomes(&result_of(&definition, &NHK_JBA_2020)),
        (
            vec![(
                FlashKind::Luminance,
                vec!["relaxed-duration-from-the-start-of-the-second"],
                true
            )],
            Pass
        )
    );
}

#[test]
fn flashing_dated_from_its_own_first_run_is_too_long_under_both_readings() {
    // A gentle transition every third frame from frame 3 to frame 60, and
    // one at frame 64, 61 frames after the first.
    let changes: Vec<usize> = (3..=60).step_by(3).chain([64]).collect();
    let definition = video(
        THIRTY,
        (4, 4),
        16,
        toggling(GENTLE_DARK, GENTLE_BRIGHT, &changes, 120),
    )
    .definition();
    assert_eq!(
        outcomes(&result_of(&definition, &NHK_JBA_2020)),
        (vec![(FlashKind::Luminance, vec![], false)], Fail)
    );
}

#[test]
fn a_duration_dated_from_the_oldest_run_only_under_the_direction_reading_is_not_read_with_it() {
    // At 60 frames per second, 17 of 64 pixels rise at frame 2, fade back a
    // step per frame, and rise again at frame 70, which starts a run after a
    // pause. From frame 100 they change every 4 frames up to frame 200 and
    // fall back at frame 201. One pixel more changes at every frame from
    // frame 112 to frame 200.
    //
    // The tier begins at frame 120, where the 17 pixels have seven runs from
    // frame 70 on and the one pixel nine, so no ring is full: it is dated
    // from frame 70, and the flashing lasts 131 frames, more than 2 seconds.
    // The verdict relies on no date from a full ring. Without the run at
    // frame 70 the tier begins at frame 124, where the one pixel's ring is
    // full. Dated from the start of its second the flashing still lasts more
    // than 2 seconds; dated from the oldest run, frame 100, it would not.
    // That date is a reading the verdict does not rely on, so the failure
    // remains.
    let mut fading: Vec<[u16; 3]> = Vec::new();
    for frame in 0..260_usize {
        let level = match frame {
            10..44 => 151 - u16::try_from(frame).expect("a small frame number"),
            100..=200 if (frame - 100) % 8 < 4 => 108,
            2..10 | 70..=200 => 142,
            _ => 108,
        };
        fading.push(grey(level));
    }
    let every_frame: Vec<usize> = (112..=200).collect();
    let definition = areas_at(
        (60, 1),
        EIGHT_BY_EIGHT,
        GENTLE_DARK,
        vec![
            (17, fading),
            (1, toggling(GENTLE_DARK, GENTLE_BRIGHT, &every_frame, 260)),
        ],
    );
    let result = result_of(&definition, &NHK_JBA_2020);
    let duration: Vec<_> = by_limit(&result)
        .into_iter()
        .filter(|&(limit, ..)| limit == "relaxed duration")
        .collect();
    assert_eq!(duration, [("relaxed duration", vec![], false)]);
}

// A failure that remains under every evaluated reading names the readings
// seizurecheck does not evaluate, so that nobody takes it for a failure that
// rests on no interpretation.

#[test]
fn a_failure_under_both_readings_lists_the_readings_not_evaluated() {
    let result = result_of(&flashes((30, 1), 8), &OFCOM_ANNEX_1);
    let [failure, ..] = result.failures.as_slice() else {
        panic!("a failure: {:?}", result.failures);
    };
    let kind = failure.findings();
    assert_eq!(
        ids(result.evaluated_for(kind)),
        ["runs-in-a-half-open-second", OFCOM_PACING]
    );
    assert_eq!(
        ids(result.not_evaluated_for(kind)),
        [
            "srgb-content-on-a-200-cd-m2-screen",
            "transitions-within-66-ms-or-between-turning-points",
            "nine-frames-are-360-ms",
            "flash-area-is-counted-per-pixel",
        ]
    );
}

#[test]
fn adding_synchronized_red_keeps_ofcom_pacing_on_luminance_flashes() {
    let mut rule = seizurecheck_core::rule_set::WCAG_2_3_1;
    rule.interpretations = OFCOM_ANNEX_1.interpretations;
    let result = result_of(&one_direction_apart((30, 1), 11, false), &rule);
    assert_eq!(
        outcomes(&result),
        (vec![(FlashKind::Luminance, vec![OFCOM_PACING], true)], Pass)
    );
}
