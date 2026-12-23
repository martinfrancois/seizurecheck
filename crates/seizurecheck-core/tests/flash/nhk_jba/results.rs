//! What a result of the rule set holds: its failures with the limit each
//! one broke, the warning of the relaxed tier, the interpretations, and the
//! stages it shares with other rule sets.

use seizurecheck_core::analysis::{
    AnalysisError, Analyzer, Bounds, Failure, FrameTime, Limit, Verdict, Warning, WarningKind,
};
use seizurecheck_core::frame::{TimeBase, Timestamp};
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS, RuleSet,
    RuleSetId, TRACE_2024, WCAG_2_3_1,
};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{ColourEncoding, VideoDefinition};

use super::{GENTLE_BRIGHT, GENTLE_DARK, THIRTY, result, video};
use crate::support::{
    BLACK, RED, Video, WHITE, WITHOUT_A_TIER, colour_of, format_of, grey, interpretation_ids,
    rendered, toggling,
};

fn frame_at(frame: u64) -> FrameTime {
    FrameTime {
        frame,
        timestamp: Timestamp {
            pts: i64::try_from(frame).expect("a small frame number"),
            time_base: TimeBase::new(1, 30).expect("a time base"),
        },
    }
}

/// Eight of the thirty pixels of a six by five frame, more than a quarter,
/// change between two colours at the frames of `changes`.
fn eight_of_thirty_pixels(colours: ([u16; 3], [u16; 3]), changes: &[usize]) -> Video {
    video(
        THIRTY,
        (6, 5),
        8,
        toggling(colours.0, colours.1, changes, 60),
    )
}

/// The rectangle around the first eight pixels of a six by five frame.
const EIGHT_PIXELS: Bounds = Bounds {
    left: 0,
    top: 0,
    right: 6,
    bottom: 2,
};

#[test]
fn a_pass_through_the_relaxed_tier_carries_a_warning_that_says_when_and_where() {
    // The seventh transition is at frame 8. The first, at frame 2, is one
    // second old at frame 32, so frame 31 is the last with seven in a second.
    let video = eight_of_thirty_pixels((GENTLE_DARK, GENTLE_BRIGHT), &[2, 3, 4, 5, 6, 7, 8]);
    let result = result(&video.definition());
    assert_eq!(result.verdict, Verdict::Pass);
    assert_eq!(result.failures, []);
    let [warning] = result.warnings[..] else {
        panic!("one warning expected, found {:?}", result.warnings);
    };
    let Warning {
        kind,
        clause,
        start,
        end,
        area_pixels,
        region_pixels,
        bounds,
        ..
    } = warning;
    assert_eq!(kind, WarningKind::RelaxedTier);
    assert_eq!(clause, "rule 1 (3)");
    assert_eq!(start, frame_at(8));
    assert_eq!(end, frame_at(31));
    assert_eq!(area_pixels, 8);
    assert_eq!(region_pixels, 30);
    assert_eq!(bounds, EIGHT_PIXELS);
}

/// The one failure of the rule set on `video`, which must have no warning:
/// flashing that breaks the relaxed tier did not pass through it.
fn the_failure(video: &Video) -> Failure {
    let result = result(&video.definition());
    assert_eq!(result.verdict, Verdict::Fail);
    assert_eq!(result.warnings, []);
    let [failure] = result.failures[..] else {
        panic!("one failure expected, found {:?}", result.failures);
    };
    failure
}

#[test]
fn a_failure_for_more_than_five_flashes_says_when_where_and_how_many() {
    // The eleventh transition is at frame 12.
    let changes = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    let video = eight_of_thirty_pixels((GENTLE_DARK, GENTLE_BRIGHT), &changes);
    let failure = the_failure(&video);
    assert_eq!(failure.kind, FlashKind::Luminance);
    assert_eq!(failure.clause, "rule 1 (3)");
    assert_eq!(failure.limit, Limit::RelaxedFlashes);
    assert_eq!(failure.start, frame_at(12));
    assert_eq!(failure.end, frame_at(31));
    assert_eq!(failure.transitions, 11);
    assert_eq!(failure.area_pixels, 8);
    assert_eq!(failure.region_pixels, 30);
    assert_eq!(failure.bounds, EIGHT_PIXELS);
}

#[test]
fn a_failure_for_strong_flashes_says_when_and_where() {
    let video = eight_of_thirty_pixels((BLACK, WHITE), &[2, 3, 4, 5, 6, 7, 8]);
    let failure = the_failure(&video);
    assert_eq!(failure.kind, FlashKind::Luminance);
    assert_eq!(failure.clause, "rule 1 (3)");
    assert_eq!(failure.limit, Limit::RelaxedStrength);
    assert_eq!(failure.start, frame_at(8));
    assert_eq!(failure.end, frame_at(31));
    assert_eq!(failure.transitions, 7);
    assert_eq!(failure.area_pixels, 8);
    assert_eq!(failure.region_pixels, 30);
    assert_eq!(failure.bounds, EIGHT_PIXELS);
}

#[test]
fn a_failure_for_more_than_two_seconds_says_how_long_the_flashing_lasted() {
    // A transition every third frame from frame 3 to frame 60, and one at
    // frame 64. The seven newest transitions start at frame 45, which is one
    // second old at frame 75.
    let changes: Vec<usize> = (3..=60).step_by(3).chain([64]).collect();
    let video = video(
        THIRTY,
        (4, 4),
        16,
        toggling(GENTLE_DARK, GENTLE_BRIGHT, &changes, 120),
    );
    let failure = the_failure(&video);
    assert_eq!(failure.kind, FlashKind::Luminance);
    assert_eq!(failure.clause, "rule 1 (3)");
    assert_eq!(
        failure.limit,
        Limit::RelaxedDuration {
            since: frame_at(3),
            until: frame_at(64),
        }
    );
    assert_eq!(failure.start, frame_at(64));
    assert_eq!(failure.end, frame_at(74));
    // At frame 64, those from frame 36 to frame 60 and the one there.
    assert_eq!(failure.transitions, 10);
    assert_eq!(failure.area_pixels, 16);
    assert_eq!(failure.region_pixels, 16);
}

#[test]
fn a_failure_for_scene_changes_says_when_and_how_much_of_the_frame() {
    // 80 of 100 pixels change at frames 2, 4, 6 and 8. The first scene
    // change is one second old at frame 32.
    let video = video(
        THIRTY,
        (10, 10),
        80,
        toggling(BLACK, WHITE, &[2, 4, 6, 8], 60),
    );
    let failure = the_failure(&video);
    assert_eq!(failure.kind, FlashKind::Luminance);
    assert_eq!(failure.clause, "rule 2");
    assert_eq!(failure.limit, Limit::SceneChanges);
    assert_eq!(failure.start, frame_at(8));
    assert_eq!(failure.end, frame_at(31));
    assert_eq!(failure.transitions, 4);
    assert_eq!(failure.area_pixels, 80);
    assert_eq!(failure.region_pixels, 100);
    assert_eq!(
        failure.bounds,
        Bounds {
            left: 0,
            top: 0,
            right: 10,
            bottom: 10,
        }
    );
}

#[test]
fn a_failure_for_red_flashes_names_the_rule_on_red() {
    // The red primary against black: a red transition and a luminance
    // change of 42.52 cd/m2. Rule 1 (1) fails at frame 8, the relaxed tier
    // fails for the strength, and vivid red inside the flash area also refuses
    // the relaxed tier under rule 1 (3).
    let video = eight_of_thirty_pixels((BLACK, RED), &[2, 3, 4, 5, 6, 7, 8]);
    let result = result(&video.definition());
    let [denied, luminance, red] = result.failures[..] else {
        panic!("three failures expected, found {:?}", result.failures);
    };
    assert_eq!(denied.kind, FlashKind::Luminance);
    assert_eq!(denied.clause, "rule 1 (3)");
    assert_eq!(denied.limit, Limit::Flashes);
    assert_eq!(luminance.kind, FlashKind::Luminance);
    assert_eq!(luminance.limit, Limit::RelaxedStrength);
    assert_eq!(red.kind, FlashKind::Red);
    assert_eq!(red.clause, "rule 1 (1)");
    assert_eq!(red.limit, Limit::Flashes);
    assert_eq!(red.start, frame_at(8));
    assert_eq!(red.end, frame_at(31));
    assert_eq!(red.transitions, 7);
    assert_eq!(red.area_pixels, 8);

    let unevaluated = |failure: &Failure, id: &str| {
        result
            .not_evaluated_for_flash(failure)
            .any(|reading| reading.id == id)
    };
    for id in [
        "red-transitions-run-between-turning-points",
        "red-on-linear-light-counted-apart",
        "red-against-black-counts",
    ] {
        assert!(unevaluated(&denied, id), "{id}");
        assert!(!unevaluated(&luminance, id), "{id}");
    }
    assert!(!unevaluated(&denied, "red-has-no-relaxed-tier"));
}

#[test]
fn the_flash_limit_precedes_strength_without_joining_the_luminance_readings() {
    let video = eight_of_thirty_pixels((BLACK, RED), &[2, 3, 4, 5, 6, 7, 8]);
    let rule = crate::support::within_the_lookback_alone(NHK_JBA_2020);
    let analysis = crate::support::analyse(&video.definition(), &[rule]);
    let [denied, strength, red] = analysis.results[0].failures.as_slice() else {
        panic!("three failures expected");
    };
    assert_eq!(
        (denied.kind, denied.limit),
        (FlashKind::Luminance, Limit::Flashes)
    );
    assert_eq!(strength.limit, Limit::RelaxedStrength);
    assert_eq!(red.kind, FlashKind::Red);
}

#[test]
fn the_other_rule_sets_break_the_flash_limit_and_have_no_warning() {
    let video = eight_of_thirty_pixels((BLACK, WHITE), &[2, 3, 4, 5, 6, 7, 8]);
    for rule_set in [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391] {
        let analysis = crate::support::analyse(&video.definition(), &[rule_set]);
        let [failure] = analysis.results[0].failures[..] else {
            panic!("one failure expected");
        };
        assert_eq!(failure.limit, Limit::Flashes);
        assert_eq!(analysis.results[0].warnings, []);
    }
}

#[test]
fn a_verdict_lists_the_interpretations_it_relied_on() {
    let still = Video::full_frame((30, 1), vec![BLACK; 3]);
    assert_eq!(
        interpretation_ids(&still, &NHK_JBA_2020),
        [
            "srgb-content-on-a-200-cd-m2-screen",
            "percentages-are-shares-of-the-sdr-peak",
            "transitions-within-66-ms-or-between-turning-points",
            "red-transitions-run-between-turning-points",
            "scene-change-within-66-ms",
            "an-inversion-counts-however-long-it-takes",
            "runs-in-a-half-open-second",
            "flash-area-is-counted-per-pixel",
            "the-whole-frame-is-analysed",
            "scene-change-on-most-of-the-frame",
            "red-flash-by-the-iso-definition",
            "red-has-no-relaxed-tier",
            "red-on-linear-light-counted-apart",
        ]
    );
}

#[test]
fn the_reading_of_the_relaxed_tier_is_listed_when_the_tier_decided() {
    let id = "relaxed-tier-above-three-flashes";
    let three_flashes = video(
        THIRTY,
        (4, 4),
        16,
        toggling(GENTLE_DARK, GENTLE_BRIGHT, &[2, 4, 6, 8, 10, 12], 60),
    );
    assert!(!interpretation_ids(&three_flashes, &NHK_JBA_2020).contains(&id));
    let more = video(
        THIRTY,
        (4, 4),
        16,
        toggling(GENTLE_DARK, GENTLE_BRIGHT, &[2, 4, 6, 8, 10, 12, 14], 60),
    );
    assert!(interpretation_ids(&more, &NHK_JBA_2020).contains(&id));
    let broken = video(
        THIRTY,
        (4, 2),
        4,
        toggling(BLACK, WHITE, &[2, 3, 4, 5, 6, 7, 8], 60),
    );
    assert!(interpretation_ids(&broken, &NHK_JBA_2020).contains(&id));
}

#[test]
fn the_reading_of_a_full_second_is_listed_only_when_a_pixel_had_more_runs_than_are_kept() {
    // Eleven transitions within a second fill a ring, and the first frame
    // over the area limit is the seventh, where the ring holds seven runs.
    let id = "relaxed-duration-from-the-start-of-the-second";
    let changes = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    let fast = video(
        THIRTY,
        (4, 4),
        16,
        toggling(GENTLE_DARK, GENTLE_BRIGHT, &changes, 60),
    );
    assert!(!interpretation_ids(&fast, &NHK_JBA_2020).contains(&id));
}

#[test]
fn two_limits_of_the_relaxed_tier_each_have_a_failure_of_their_own() {
    // Black and white are too strong from the seventh transition, at frame
    // 8, and eleven transitions within a second are too many from frame 12.
    let changes = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    let video = eight_of_thirty_pixels((BLACK, WHITE), &changes);
    let result = result(&video.definition());
    assert_eq!(result.warnings, []);
    let [strength, flashes] = result.failures[..] else {
        panic!("two failures expected, found {:?}", result.failures);
    };
    assert_eq!(strength.limit, Limit::RelaxedStrength);
    // The seventh newest run, at frame 6, is one second old at frame 36.
    assert_eq!((strength.start, strength.end), (frame_at(8), frame_at(35)));
    assert_eq!(strength.transitions, 11);
    assert_eq!(flashes.limit, Limit::RelaxedFlashes);
    // The eleventh newest run, at frame 2, is one second old at frame 32.
    assert_eq!((flashes.start, flashes.end), (frame_at(12), frame_at(31)));
    assert_eq!(flashes.transitions, 11);
}

#[test]
fn the_rule_set_names_its_edition_and_analysis_version() {
    let still = Video::full_frame((30, 1), vec![grey(100); 3]);
    let result = result(&still.definition());
    assert_eq!(result.rule_set.standard, "NHK/JBA guideline");
    assert_eq!(result.rule_set.edition, "revision of 1 April 2020");
    // `tests/rule_set.rs` pins the number itself.
    assert_eq!(
        result.rule_set.analysis_version,
        NHK_JBA_2020.analysis_version
    );
}

/// The stages that analyse `video` against `rule_sets`, for luminance
/// transitions and for red transitions: photometry, detection and counting,
/// then red detection and red counting.
pub fn stage_counts(rule_sets: &[RuleSet], video: &Video) -> [usize; 5] {
    stage_counts_after(rule_sets, &video.definition(), 0)
}

/// The same after the first `frames` frames of `definition` are pushed.
pub fn stage_counts_after(
    rule_sets: &[RuleSet],
    definition: &VideoDefinition,
    frames: usize,
) -> [usize; 5] {
    let first = definition
        .frames()
        .expect("a definition that renders")
        .next()
        .expect("one frame");
    let mut analyzer = Analyzer::new(rule_sets, ViewingCondition::Default, format_of(&first))
        .expect("a format with pixels");
    let colour = colour_of(definition.colour_encoding);
    for frame in rendered(definition, colour).take(frames) {
        analyzer.push(&frame).expect("frames in order");
    }
    let stages = analyzer.stages();
    [
        stages.luminance,
        stages.detection,
        stages.counting,
        stages.red_detection,
        stages.red_counting,
    ]
}

/// One frame of 8-bit content in `encoding`.
fn one_frame(encoding: ColourEncoding) -> Video {
    let mut video = Video::full_frame((25, 1), vec![grey(16); 1]);
    video.colour_encoding = encoding;
    video
}

#[test]
fn the_rule_set_shares_photometry_and_the_red_stages_with_itu_r() {
    // On SDR content its critical difference has no condition on the darker
    // state, and its rings hold eleven runs, so it detects and counts
    // luminance transitions on its own: between turning points for its flash
    // rule, and within 66 ms for its flash rule and its scene changes, which
    // share that detection. Its red rule is the one of
    // ITU-R BT.1702-3, on the same display: three detection stages, and the
    // sampled count and the two counts of gradual red changes, whose area
    // limit of 1/4 is ITU-R's 25/100.
    let srgb = one_frame(ColourEncoding::Srgb);
    let video = one_frame(ColourEncoding::Bt709Video);
    for content in [&srgb, &video] {
        assert_eq!(stage_counts(&[NHK_JBA_2020], content), [1, 2, 2, 3, 3]);
        assert_eq!(
            stage_counts(&[ITU_R_BT1702_3, NHK_JBA_2020], content),
            [1, 4, 4, 3, 3]
        );
    }
    // So it adds two detection stages and two counting stages for luminance
    // transitions to those of the five other rule sets, and no stage for
    // red transitions.
    assert_eq!(stage_counts(&WITHOUT_A_TIER, &srgb), [1, 3, 4, 4, 9]);
    assert_eq!(stage_counts(&RULE_SETS, &srgb), [1, 5, 6, 4, 9]);
    assert_eq!(stage_counts(&WITHOUT_A_TIER, &video), [2, 5, 6, 7, 12]);
    assert_eq!(stage_counts(&RULE_SETS, &video), [2, 7, 8, 7, 12]);
}

/// The error of setting up an analysis of sRGB content against `rule_set`.
fn refusal(rule_set: &RuleSet) -> Option<AnalysisError> {
    let frame = Video::full_frame((30, 1), vec![BLACK; 1])
        .definition()
        .frames()
        .expect("a definition that renders")
        .next()
        .expect("one frame");
    Analyzer::new(&[*rule_set], ViewingCondition::Default, format_of(&frame)).err()
}

#[test]
fn a_tier_or_scene_changes_next_to_a_window_or_an_admission_rule_are_refused() {
    // The tier and the scene changes are measured on the whole frame, from
    // every transition. No rule set combines them with anything else, and a
    // caller who builds such a rule set gets no verdict from it.
    let refused = Some(AnalysisError::TierOrSceneChangesNotOnTheWholeFrame(
        RuleSetId::NhkJba,
    ));
    assert_eq!(refusal(&NHK_JBA_2020), None);

    let mut in_a_window = NHK_JBA_2020;
    in_a_window.luminance_flash.area = WCAG_2_3_1.luminance_flash.area;
    assert_eq!(refusal(&in_a_window), refused);
    assert_eq!(
        refusal(&in_a_window).map(|error| error.to_string()),
        Some(
            "the rule set nhk-jba-2020 has a relaxed tier or a rule for scene changes together \
             with an area limit in a window or an admission rule, which the analysis can't \
             combine"
                .to_owned()
        )
    );

    let mut with_the_fine_pattern_test = NHK_JBA_2020;
    with_the_fine_pattern_test.luminance_flash.admission = WCAG_2_3_1.luminance_flash.admission;
    assert_eq!(refusal(&with_the_fine_pattern_test), refused);

    let mut gated = NHK_JBA_2020;
    gated.luminance_flash.admission = TRACE_2024.luminance_flash.admission;
    assert_eq!(refusal(&gated), refused);

    // Either part alone is enough.
    let mut tier_alone = in_a_window;
    tier_alone.scene_change = None;
    assert_eq!(refusal(&tier_alone), refused);
    let mut scene_changes_alone = in_a_window;
    scene_changes_alone.relaxed_tier = None;
    assert_eq!(refusal(&scene_changes_alone), refused);

    // Without either, a window is what WCAG 2.3.1 has.
    let mut neither = in_a_window;
    neither.relaxed_tier = None;
    neither.scene_change = None;
    assert_eq!(refusal(&neither), None);
}

/// The limit and the clause of each failure of `rule_set` on `video`.
fn limits_under(rule_set: &RuleSet, video: &Video) -> Vec<(Limit, &'static str)> {
    crate::support::analyse(&video.definition(), &[*rule_set]).results[0]
        .failures
        .iter()
        .map(|failure| (failure.limit, failure.clause))
        .collect()
}

#[test]
fn the_tier_and_the_scene_changes_each_work_without_the_other() {
    // Four changes of the whole frame between black and white are four
    // scene changes and four transitions. Seven gentle changes are no scene
    // change, and seven transitions.
    let four_strong = Video::full_frame((30, 1), toggling(BLACK, WHITE, &[2, 4, 6, 8], 12));
    let seven_gentle = Video::full_frame(
        (30, 1),
        toggling(GENTLE_DARK, GENTLE_BRIGHT, &[2, 3, 4, 5, 6, 7, 8], 12),
    );
    assert_eq!(
        limits_under(&NHK_JBA_2020, &four_strong),
        [(Limit::SceneChanges, "rule 2")]
    );
    assert_eq!(limits_under(&NHK_JBA_2020, &seven_gentle), []);

    // Without the tier the flash limit decides, as under the other rule
    // sets, and scene changes are counted as before.
    let mut without_the_tier = NHK_JBA_2020;
    without_the_tier.relaxed_tier = None;
    assert_eq!(
        limits_under(&without_the_tier, &four_strong),
        [(Limit::SceneChanges, "rule 2")]
    );
    assert_eq!(
        limits_under(&without_the_tier, &seven_gentle),
        [(Limit::Flashes, "rule 1 (2)")]
    );

    // Without the rule for scene changes the tier decides as before.
    let mut without_scene_changes = NHK_JBA_2020;
    without_scene_changes.scene_change = None;
    assert_eq!(limits_under(&without_scene_changes, &four_strong), []);
    assert_eq!(limits_under(&without_scene_changes, &seven_gentle), []);
}
