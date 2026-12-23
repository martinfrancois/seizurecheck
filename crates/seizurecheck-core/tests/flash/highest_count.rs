//! The highest transition count of a failure: how far over the limit the
//! flashing went. See `docs/adr/0532-a-failure-reports-its-highest-count.md`.

use seizurecheck_core::analysis::{CountKind, Limit, RuleSetResult};
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet, TRACE_2024,
    WCAG_2_3_1,
};
use seizurecheck_testgen::VideoDefinition;

use crate::support::{BLACK, Video, WHITE, analyse, grey, layered, mask, toggling};

const EVERY_RULE_SET: [RuleSet; 6] = [
    ITU_R_BT1702_3,
    OFCOM_ANNEX_1,
    ISO_9241_391,
    NHK_JBA_2020,
    TRACE_2024,
    WCAG_2_3_1,
];

/// The frames at which `flashes` flashes a second change the picture, over
/// `seconds` from frame `from` on, at `rate` frames per second.
fn changes(flashes: usize, rate: usize, from: usize, seconds: usize) -> Vec<usize> {
    (0..2 * flashes * seconds)
        .map(|change| from + change * rate / (2 * flashes))
        .collect()
}

/// The transitions that every failure of luminance flashes gives, and
/// whether there can be more. The relaxed tiers fail one flash twice.
fn transitions(result: &RuleSetResult) -> (u32, bool) {
    let mut given: Vec<_> = result
        .failures
        .iter()
        .filter(|failure| failure.kind == FlashKind::Luminance)
        .filter(|failure| !matches!(failure.limit, Limit::SceneChanges | Limit::MovingFlashes))
        .map(|failure| (failure.transitions, failure.transitions_lower_bound))
        .collect();
    given.dedup();
    let [transitions] = given[..] else {
        panic!("{}: {:#?}", result.rule_set.standard, result.failures);
    };
    transitions
}

fn full_frame(flashes: usize, rate: u32) -> VideoDefinition {
    let frames = 4 * rate as usize;
    let changes = changes(flashes, rate as usize, 5, 2);
    Video::full_frame((rate, 1), toggling(BLACK, WHITE, &changes, frames)).definition()
}

#[test]
fn a_failure_gives_the_transitions_of_its_flash_rate() {
    for rate in [25, 50, 60] {
        for flashes in [4, 8, 12] {
            let analysis = analyse(&full_frame(flashes, rate), &EVERY_RULE_SET);
            for result in &analysis.results {
                assert_eq!(
                    transitions(result),
                    (2 * u32::try_from(flashes).unwrap(), false),
                    "{} at {flashes} flashes a second of {rate} frames",
                    result.rule_set.standard
                );
            }
        }
    }
}

#[test]
fn the_count_is_of_the_pixels_over_the_area_limit() {
    // A fifth of the frame flashes ten times a second, and half of it five
    // times. Only the slower flash fills more than a quarter.
    let frames = 200;
    let video = layered(
        (50, 1),
        vec![
            (
                mask(10, 10, |_, row| row < 2),
                toggling(BLACK, WHITE, &changes(10, 50, 5, 2), frames),
            ),
            (
                mask(10, 10, |_, row| (4..9).contains(&row)),
                toggling(BLACK, WHITE, &changes(5, 50, 5, 2), frames),
            ),
        ],
    );
    let analysis = analyse(
        &video,
        &[ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020],
    );
    for result in &analysis.results {
        assert_eq!(
            transitions(result),
            (10, false),
            "{}",
            result.rule_set.standard
        );
    }
}

#[test]
fn a_failure_gives_the_highest_count_while_it_lasted() {
    // Four flashes a second for two seconds that go over into nine.
    let mut slow_then_fast = changes(4, 50, 5, 2);
    slow_then_fast.extend(changes(9, 50, 105, 1));
    let video =
        Video::full_frame((50, 1), toggling(BLACK, WHITE, &slow_then_fast, 250)).definition();
    for result in &analyse(&video, &EVERY_RULE_SET).results {
        // The relaxed tier has a failure for each of its limits, and some end
        // before the faster flashing.
        let highest = result
            .failures
            .iter()
            .map(|failure| (failure.transitions, failure.transitions_lower_bound))
            .max();
        assert_eq!(highest, Some((18, false)), "{}", result.rule_set.standard);
        let counts: Vec<_> = result
            .transition_counts
            .iter()
            .filter(|stretch| stretch.kind == CountKind::Luminance)
            .collect();
        assert!(
            counts.iter().all(|stretch| !stretch.lower_bound),
            "{counts:?}"
        );
        // The count of the slower flash stands before the faster one's.
        let first_eight = counts.iter().position(|stretch| stretch.count == 8);
        let first_nine = counts.iter().position(|stretch| stretch.count == 9);
        assert!(first_eight < first_nine, "{counts:?}");
    }
}

#[test]
fn a_failure_that_begins_at_the_last_frame_gives_its_count() {
    // Gentle flashes, four a second, break the NHK/JBA limit on duration
    // about two seconds after they began, and the video ends around there.
    let mut at_the_last_frame = 0;
    for frames in 50..70 {
        let changes = changes(4, 25, 5, 3);
        let changes: Vec<_> = changes.into_iter().filter(|&at| at < frames).collect();
        let colours = toggling(BLACK, grey(100), &changes, frames);
        let video = Video::full_frame((25, 1), colours).definition();
        let analysis = analyse(&video, &[NHK_JBA_2020]);
        for failure in &analysis.results[0].failures {
            assert!(
                matches!(failure.limit, Limit::RelaxedDuration { .. }),
                "{failure:#?}"
            );
            assert_eq!(
                (failure.transitions, failure.transitions_lower_bound),
                (8, false),
                "{frames} frames"
            );
            at_the_last_frame += u32::from(failure.start.frame + 1 == frames as u64);
        }
    }
    assert!(at_the_last_frame > 0);
}

#[test]
fn scene_changes_are_counted_up_to_one_more_than_the_limit() {
    let colours = toggling(BLACK, WHITE, &[5, 10, 15, 20, 25], 60);
    let video = Video::full_frame((30, 1), colours).definition();
    let analysis = analyse(&video, &[NHK_JBA_2020]);
    let given: Vec<_> = analysis.results[0]
        .failures
        .iter()
        .map(|failure| {
            (
                failure.limit,
                failure.transitions,
                failure.transitions_lower_bound,
            )
        })
        .collect();
    assert_eq!(given, [(Limit::SceneChanges, 4, true)]);
}
