//! The extended-flashing warning of ITU-R BT.1702-3, Ofcom and ISO 9241-391: flashing with four
//! or more runs in the last second over the area limit for 80% of any five seconds draws a
//! warning and leaves the verdict alone, see
//! `docs/adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md`.
//!
//! Most videos here change every 7 frames at 30 frames per second, so once the first second has
//! passed every second holds 4 or 5 runs: near the limit of 6, never over it. The tests sit on
//! both sides of the 4 s, of the 5 s span, of the four runs and of the area limit.

use psecheck_core::analysis::{Analysis, Verdict, WarningKind};
use psecheck_core::rule_set::{RULE_SETS, RuleSetId};

use crate::support::{BLACK, WHITE, analyse, layered, mask, small_toggling, toggling};

/// Frames per second of every video here.
const FPS: usize = 30;

/// The pixels of the 8 by 8 frame, a quarter of which is 16.
const OVER_A_QUARTER: usize = 17;
const A_QUARTER: usize = 16;

/// `area_pixels` of an 8 by 8 frame change every 7 frames up to frame `last_change`, then stay as
/// they are until the video has lasted `seconds`. From the fourth run at frame 28 to 8 frames after
/// the last change, every second holds four runs or more: `last_change - 19` frames near the limit
/// when the video lasts past that frame. One frame later the fourth change from the end is a second
/// old.
fn near_the_limit(area_pixels: usize, last_change: usize, seconds: usize) -> Analysis {
    changing_every(7, area_pixels, last_change, seconds * FPS)
}

/// `area_pixels` of an 8 by 8 frame change every `every` frames up to frame `last_change`, then
/// stay as they are until the video has `frames` frames. With 6 frames between changes, every
/// second from frame 24 to 11 frames after the last change holds four runs or more:
/// `last_change - 12` frames near the limit.
fn changing_every(every: usize, area_pixels: usize, last_change: usize, frames: usize) -> Analysis {
    let changes: Vec<usize> = (every..=last_change).step_by(every).collect();
    analyse(
        &small_toggling(area_pixels, &changes, frames).definition(),
        &RULE_SETS,
    )
}

/// The rule sets that pass with an extended-flashing warning, each with the clause it names.
fn warned(analysis: &Analysis) -> Vec<(RuleSetId, &'static str)> {
    for result in &analysis.results {
        assert_eq!(result.verdict, Verdict::Pass, "{:?}", result.rule_set.id);
        assert!(result.failures.is_empty(), "{:?}", result.rule_set.id);
    }
    analysis
        .results
        .iter()
        .flat_map(|result| {
            result
                .warnings
                .iter()
                .filter(|warning| warning.kind == WarningKind::ExtendedFlashing)
                .map(|warning| (result.rule_set.id, warning.clause))
        })
        .collect()
}

/// The three rule sets with a warning, each with the clause of its text that names extended
/// flashing.
const BROADCAST: [(RuleSetId, &str); 3] = [
    (RuleSetId::ItuRBt1702, "Annex 1, Guideline 1"),
    (RuleSetId::OfcomAnnex1, "Annex 1, paragraph 2"),
    (RuleSetId::Iso9241_391, "5.2.4"),
];

#[test]
fn six_seconds_of_flashing_near_the_limit_over_a_quarter_draw_a_warning() {
    assert_eq!(warned(&near_the_limit(OVER_A_QUARTER, 175, 6)), BROADCAST);
}

#[test]
fn four_seconds_of_flashing_near_the_limit_draw_no_warning() {
    // The video ends at frame 119, so only frames 28 to 119 are near the limit: 92 frames.
    assert_eq!(warned(&near_the_limit(OVER_A_QUARTER, 119, 4)), []);
}

#[test]
fn just_over_four_of_five_seconds_near_the_limit_draw_a_warning() {
    // 121 frames near the limit: 4.03 s.
    assert_eq!(warned(&near_the_limit(OVER_A_QUARTER, 140, 10)), BROADCAST);
}

#[test]
fn exactly_four_of_five_seconds_near_the_limit_draw_a_warning() {
    // 120 frames near the limit, from frame 24 to frame 143: 4 s.
    assert_eq!(
        warned(&changing_every(6, OVER_A_QUARTER, 132, 10 * FPS)),
        BROADCAST
    );
}

#[test]
fn a_video_of_five_seconds_with_four_seconds_near_the_limit_draws_a_warning() {
    assert_eq!(
        warned(&changing_every(6, OVER_A_QUARTER, 132, 5 * FPS)),
        BROADCAST
    );
}

#[test]
fn a_video_just_shorter_than_five_seconds_draws_no_warning() {
    // The same 4 s near the limit, but the video lasts 149 frames: 4.97 s.
    assert_eq!(
        warned(&changing_every(6, OVER_A_QUARTER, 132, 5 * FPS - 1)),
        []
    );
}

#[test]
fn three_runs_a_second_are_not_near_the_limit() {
    // Every second holds exactly three changes, ten frames apart, for 10 s.
    assert_eq!(
        warned(&changing_every(10, OVER_A_QUARTER, 290, 10 * FPS)),
        []
    );
}

#[test]
fn just_under_four_of_five_seconds_near_the_limit_draw_no_warning() {
    // 114 frames near the limit: 3.8 s.
    assert_eq!(warned(&near_the_limit(OVER_A_QUARTER, 133, 10)), []);
}

#[test]
fn six_seconds_near_the_limit_on_a_quarter_of_the_frame_draw_no_warning() {
    assert_eq!(warned(&near_the_limit(A_QUARTER, 175, 6)), []);
}

#[test]
fn the_warning_spans_the_frames_near_the_limit() {
    let analysis = near_the_limit(OVER_A_QUARTER, 175, 8);
    let result = analysis
        .result(RuleSetId::ItuRBt1702)
        .expect("ITU-R BT.1702-3 is analysed");
    let [warning] = result.warnings.as_slice() else {
        panic!("one warning: {:?}", result.warnings);
    };
    // The fourth run arrives with the change at frame 28. The change at frame 154 leaves the
    // second at frame 184, so frame 183 is the last with four runs.
    assert_eq!(
        (warning.start.frame, warning.end.frame),
        (28, 183),
        "{warning:?}"
    );
    assert_eq!(
        (warning.area_pixels, warning.region_pixels),
        (17, 64),
        "{warning:?}"
    );
}

/// `OVER_A_QUARTER` of an 8 by 8 frame change every 7 frames within each of `stretches`, given
/// as the first and last change, in a video of `seconds`.
fn stretches_near_the_limit(stretches: &[(usize, usize)], seconds: usize) -> Analysis {
    let changes: Vec<usize> = stretches
        .iter()
        .flat_map(|&(first, last)| (first..=last).step_by(7))
        .collect();
    analyse(
        &small_toggling(OVER_A_QUARTER, &changes, seconds * FPS).definition(),
        &RULE_SETS,
    )
}

#[test]
fn frames_near_the_limit_more_than_five_seconds_apart_do_not_add_up() {
    // Frames 28 to 92 and 221 to 285 are near the limit: 4.33 s in all, but no five seconds
    // hold both.
    assert_eq!(
        warned(&stretches_near_the_limit(&[(7, 84), (200, 277)], 10)),
        []
    );
}

#[test]
fn flashing_that_stops_for_more_than_five_seconds_draws_two_warnings() {
    let analysis = stretches_near_the_limit(&[(7, 175), (400, 568)], 20);
    let result = analysis
        .result(RuleSetId::ItuRBt1702)
        .expect("ITU-R BT.1702-3 is analysed");
    let spans: Vec<(u64, u64)> = result
        .warnings
        .iter()
        .map(|warning| (warning.start.frame, warning.end.frame))
        .collect();
    assert_eq!(spans, [(28, 183), (421, 576)], "{:?}", result.warnings);
}

#[test]
fn the_warning_has_the_largest_flash_area_of_its_frames() {
    // 17 pixels change every 7 frames up to frame 175, and 3 more with them from frame 70 to
    // frame 140, so frames 91 to 148 have 20 pixels near the limit.
    let changes = |first: usize, last: usize| -> Vec<usize> { (first..=last).step_by(7).collect() };
    let pixels = |from: u32, to: u32| {
        mask(8, 8, move |column, row| {
            (from..to).contains(&(row * 8 + column))
        })
    };
    let video = layered(
        (30, 1),
        vec![
            (
                pixels(0, 17),
                toggling(BLACK, WHITE, &changes(7, 175), 8 * FPS),
            ),
            (
                pixels(17, 20),
                toggling(BLACK, WHITE, &changes(70, 140), 8 * FPS),
            ),
        ],
    );
    let analysis = analyse(&video, &RULE_SETS);
    let result = analysis
        .result(RuleSetId::ItuRBt1702)
        .expect("ITU-R BT.1702-3 is analysed");
    let [warning] = result.warnings.as_slice() else {
        panic!("one warning: {:?}", result.warnings);
    };
    assert_eq!(
        (warning.start.frame, warning.end.frame, warning.area_pixels),
        (28, 183, 20),
        "{warning:?}"
    );
}
