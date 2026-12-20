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
use seizurecheck_testgen::{FRAME_RATES, VideoDefinition, variable_frame_times};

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

// Ofcom's nine frames: a pixel with more transitions than the limit passes
// when each two of its leading edges in the same direction are at least
// nine frames apart. seizurecheck reads them as 360 ms, nine frames at 25 frames
// per second; the lenient reading is nine frames of the video.

#[test]
fn ofcoms_nine_frames_at_30_frames_per_second_fail_on_the_360_ms_reading_alone() {
    // 9 frames are 300 ms at 30 frames per second, so seven transitions
    // fall within one second at times. Read as 9 frames of the video, the
    // allowance accepts them.
    let result = result_of(&flashes((30, 1), 9), &OFCOM_ANNEX_1);
    assert_eq!(
        outcomes(&result),
        (
            vec![(FlashKind::Luminance, vec!["nine-frames-are-360-ms"], true)],
            Pass
        )
    );
}

#[test]
fn eight_frames_at_30_frames_per_second_fail_under_both_readings() {
    // 8 frames are fewer than 9 under either reading.
    let result = result_of(&flashes((30, 1), 8), &OFCOM_ANNEX_1);
    assert_eq!(
        outcomes(&result),
        (vec![(FlashKind::Luminance, vec![], false)], Fail)
    );
}

#[test]
fn leading_edges_9_frames_apart_in_one_direction_rest_on_the_360_ms_reading_alone() {
    // Seven runs within 27 frames at 30 frames per second. A flash's leading
    // edge can be its rise or its fall, so the pixel passes the lenient
    // reading when either is 9 frames apart each time. Here the rises at
    // frames 2, 11, 20 and 29 are, and the falls at 4, 12 and 22 are not.
    let rises_apart = Video::full_frame(
        (30, 1),
        toggling(BLACK, WHITE, &[2, 4, 11, 12, 20, 22, 29], 70),
    )
    .definition();
    // The falls at frames 4, 13 and 22 are, and the rises at 2, 6, 15 and 24
    // are not.
    let falls_apart = Video::full_frame(
        (30, 1),
        toggling(BLACK, WHITE, &[2, 4, 6, 13, 15, 22, 24], 70),
    )
    .definition();
    for definition in [rises_apart, falls_apart] {
        assert_eq!(
            outcomes(&result_of(&definition, &OFCOM_ANNEX_1)),
            (
                vec![(FlashKind::Luminance, vec!["nine-frames-are-360-ms"], true)],
                Pass
            )
        );
    }
}

/// What `result` says of Ofcom's nine frames: its verdict, the ids each
/// failure rests on, each different list once, and the verdict under the
/// lenient readings.
fn ofcom_readings(result: &RuleSetResult) -> (Verdict, Vec<Vec<&'static str>>, Verdict) {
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

#[test]
fn leading_edges_9_frames_apart_pass_the_lenient_reading_at_every_rate_and_8_do_not() {
    // The reading applied counts the runs on their times, the lenient one
    // counts frames, so the rate moves the first and not the second. At 24
    // and 24,000/1,001 frames per second 8 frames are 333 ms or more, and
    // three of them a second or more, so both pass. At 25 frames per second
    // 9 frames are 360 ms and pass, and 8 are 320 ms. At the higher rates
    // both are less than 360 ms. The content can't change which leading
    // edges are 9 frames apart, so one kind of content is enough.
    let passes = (Pass, vec![], Pass);
    let rests_on_nine = (Fail, vec![vec!["nine-frames-are-360-ms"]], Pass);
    let remains = (Fail, vec![vec![]], Fail);
    // 9 frames apart and 8 frames apart, in the order of `FRAME_RATES`: 24,
    // 24,000/1,001, 25, 30,000/1,001, 30, 50, 60,000/1,001, 60 and 120
    // frames per second.
    let expected: [_; FRAME_RATES.len()] = [
        (passes.clone(), passes.clone()),
        (passes.clone(), passes.clone()),
        (passes.clone(), remains.clone()),
        (rests_on_nine.clone(), remains.clone()),
        (rests_on_nine.clone(), remains.clone()),
        (rests_on_nine.clone(), remains.clone()),
        (rests_on_nine.clone(), remains.clone()),
        (rests_on_nine.clone(), remains.clone()),
        (rests_on_nine, remains),
    ];
    for (frame_rate, (nine_apart, eight_apart)) in FRAME_RATES.into_iter().zip(expected) {
        let readings = |apart| {
            ofcom_readings(&result_of(
                &flashes(frame_rate.pair(), apart),
                &OFCOM_ANNEX_1,
            ))
        };
        assert_eq!(readings(9), nine_apart, "9 frames at {frame_rate:?}");
        assert_eq!(readings(8), eight_apart, "8 frames at {frame_rate:?}");
    }
}

#[test]
fn at_variable_frame_times_leading_edges_9_frames_apart_pass_the_lenient_reading() {
    // Frames come 17, 33 and 50 ms apart in turn, so 9 frames are 300 ms
    // wherever they start and 8 frames are less.
    let times = variable_frame_times(&[], 3_000);
    let flashes_apart = |apart: usize| {
        let changes: Vec<i64> = (0..6)
            .flat_map(|flash| [times[2 + flash * apart], times[4 + flash * apart]])
            .collect();
        let (colours, times) = changing_at_milliseconds((BLACK, WHITE), &changes, &[], 3_000);
        let definition = Video::full_frame(AT_MILLISECONDS, colours).definition();
        ofcom_readings(
            &analyse_at_milliseconds(&definition, &times, &[OFCOM_ANNEX_1])
                .results
                .remove(0),
        )
    };
    assert_eq!(
        flashes_apart(9),
        (Fail, vec![vec!["nine-frames-are-360-ms"]], Pass)
    );
    assert_eq!(flashes_apart(8), (Fail, vec![vec![]], Fail));
}

#[test]
fn a_failure_that_both_readings_of_ofcom_remove_together_rests_on_neither_alone() {
    // Greys 64, 109 and 139 are 10.25, 30.59 and 51.64 cd/m2. The rise at
    // frame 32 comes one second after the rise at frame 2, so it starts a
    // run, and the rise at frame 36 is 4 frames after it. The fall at frame
    // 42 is 8 frames after the fall at frame 34, and the other leading edges
    // are 9 frames apart.
    //
    // At frame 61, eight runs fall within one second. Without the run at
    // frame 32, seven remain. Their falls are still close, and their rises
    // are 9 frames apart: only both lenient readings together accept them.
    let definition = levels(
        100,
        &[
            (0, 64),
            (2, 109),
            (32, 139),
            (34, 64),
            (36, 139),
            (42, 64),
            (45, 139),
            (52, 64),
            (54, 139),
            (61, 64),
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
            Limit::MovingFlashes => "moving flashes",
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
        ["runs-in-a-half-open-second", "nine-frames-are-360-ms"]
    );
    assert_eq!(
        ids(result.not_evaluated_for(kind)),
        [
            "srgb-content-on-a-200-cd-m2-screen",
            "transitions-within-66-ms-or-between-turning-points",
            "flash-area-is-counted-per-pixel",
        ]
    );
}

#[test]
fn adding_synchronized_red_keeps_ofcom_pacing_on_luminance_flashes() {
    let mut rule = seizurecheck_core::rule_set::WCAG_2_3_1;
    rule.interpretations = OFCOM_ANNEX_1.interpretations;
    let result = result_of(&flashes((30, 1), 9), &rule);
    assert_eq!(
        outcomes(&result),
        (
            vec![(FlashKind::Luminance, vec!["nine-frames-are-360-ms"], true)],
            Pass
        )
    );
}

#[test]
fn skipping_a_start_after_a_pause_exchanges_two_iso_patches() {
    use crate::support::{layered, mask};
    let patch = |left, right, first, paused| {
        let colours = (0..=275)
            .map(|i| {
                grey(if i == 0 && paused {
                    64
                } else if i < first {
                    109
                } else if (i - first) % 2 == 0 {
                    139
                } else {
                    64
                })
            })
            .collect();
        (mask(20, 10, |x, _| (left..right).contains(&x)), colours)
    };
    // At frame 275 the counts are 130, 7 and 7. Ignoring the two starts
    // after pauses gives 129, 6 and 7. Each reading puts 30% over the limit.
    let video = layered(
        (144, 1),
        vec![
            patch(0, 4, 146, true),
            patch(4, 8, 269, true),
            patch(8, 10, 269, false),
        ],
    );
    let result = result_of(&video, &ISO_9241_391);
    assert_eq!(result.failures.len(), 1);
    assert_eq!(result.failures[0].start.frame, 275);
    assert_eq!(
        outcomes(&result),
        (vec![(FlashKind::Luminance, vec![], false)], Fail)
    );
}
