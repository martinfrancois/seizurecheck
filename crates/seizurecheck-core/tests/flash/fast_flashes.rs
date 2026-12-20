//! ISO 9241-391 5.2.1 limits flashes to fewer than 65 in a second. seizurecheck
//! checks that count and also merges nearby runs under ISO. The
//! Trace Center 2024 proposal merges transitions in the same direction that
//! are 15 ms or less apart. The texts of ITU-R BT.1702-3, Ofcom and WCAG
//! have no upper limit, so every one of their transitions counts.
//!
//! The tests run at 120 frames per second and above and at variable frame
//! times, not over `FRAME_RATES`: at 60 frames per second and below,
//! transitions in one direction are two frames apart, 33 ms or more, so none
//! merge.

use seizurecheck_core::rule_set::{ISO_9241_391, ITU_R_BT1702_3, TRACE_2024, WCAG_2_3_1};

use crate::support::{
    ALL_FAIL, AT_MILLISECONDS, BLACK, Fail, Pass, Verdicts, Video, WHITE, interpretation_ids,
    toggling, verdicts_at_milliseconds,
};

/// Only the Trace proposal passes. ISO's plain count fails at onset.
const TRACE_PASSES: Verdicts = [Fail, Fail, Fail, Fail, Pass];

/// One bright and one dark frame in turn at a frame rate given as a
/// fraction, for about one and a half seconds.
fn alternating_frames_at(frame_rate: (u32, u32)) -> Video {
    let frames = usize::try_from(frame_rate.0 * 3 / (frame_rate.1 * 2)).expect("a frame count");
    let changes: Vec<usize> = (1..frames).collect();
    Video::full_frame(frame_rate, toggling(BLACK, WHITE, &changes, frames))
}

/// One bright and one dark frame in turn, for one and a half seconds.
fn alternating_frames(frames_per_second: u32) -> Video {
    let frames = usize::try_from(frames_per_second * 3 / 2).expect("a frame count");
    let changes: Vec<usize> = (1..frames).collect();
    Video::full_frame(
        (frames_per_second, 1),
        toggling(BLACK, WHITE, &changes, frames),
    )
}

#[test]
fn at_144_frames_per_second_alternating_frames_merge_under_iso_and_trace() {
    // Same-direction transitions are 13.9 ms apart, 72 flashes per second.
    assert_eq!(alternating_frames(144).verdicts(), TRACE_PASSES);
}

#[test]
fn at_240_frames_per_second_alternating_frames_merge_under_iso_and_trace() {
    // 120 flashes per second, same-direction transitions 8.3 ms apart.
    assert_eq!(alternating_frames(240).verdicts(), TRACE_PASSES);
}

#[test]
fn at_120_frames_per_second_alternating_frames_are_60_flashes_and_all_count() {
    assert_eq!(alternating_frames(120).verdicts(), ALL_FAIL);
}

#[test]
fn just_under_65_flashes_per_second_count_under_iso() {
    // At 129 frames per second two frames are 15.50 ms, 64.5 flashes per
    // second.
    let video = alternating_frames(129);
    assert_eq!(video.verdicts(), ALL_FAIL);
    assert!(!interpretation_ids(&video, &ISO_9241_391).contains(&"fast-flashes-merge"));
}

#[test]
fn at_variable_frame_times_transitions_15_ms_apart_merge_and_16_ms_apart_count() {
    // Bright and dark frames in turn for 1.5 s, with gaps of 7 ms and then
    // `second` ms: transitions in the same direction are 7 + `second` ms
    // apart.
    let alternating = |second: i64| {
        let times: Vec<i64> = (0..1_500)
            .map(|frame: i64| frame / 2 * (7 + second) + frame % 2 * 7)
            .take_while(|&time| time <= 1_500)
            .collect();
        let changes: Vec<usize> = (1..times.len()).collect();
        let colours = toggling(BLACK, WHITE, &changes, times.len());
        verdicts_at_milliseconds(
            &Video::full_frame(AT_MILLISECONDS, colours).definition(),
            &times,
        )
    };
    assert_eq!(alternating(8), TRACE_PASSES);
    assert_eq!(alternating(9), ALL_FAIL);
}

#[test]
fn exactly_65_flashes_per_second_merge_under_iso() {
    // At 130 frames per second two frames are exactly 1/65 s, which is
    // 15.38 ms: longer than the 15 ms of the Trace Center 2024 proposal.
    let video = alternating_frames(130);
    assert_eq!(video.verdicts(), ALL_FAIL);
    assert!(interpretation_ids(&video, &ISO_9241_391).contains(&"fast-flashes-merge"));
}

#[test]
fn transitions_exactly_15_ms_apart_merge_under_trace() {
    // At 400/3 frames per second two frames are exactly 15 ms, 66.7 flashes
    // per second.
    assert_eq!(alternating_frames_at((400, 3)).verdicts(), TRACE_PASSES);
}

#[test]
fn transitions_just_over_15_ms_apart_count_under_trace() {
    // At 133 frames per second two frames are 15.04 ms, 66.5 flashes per
    // second.
    assert_eq!(alternating_frames(133).verdicts(), ALL_FAIL);
}

/// At 144 frames per second: `slow` transitions 20 frames apart, then 40
/// alternating frames, all within one second.
fn slow_flashes_then_a_burst(slow: usize) -> Video {
    let mut changes: Vec<usize> = (1..=slow).map(|transition| transition * 20).collect();
    changes.extend(slow * 20 + 20..slow * 20 + 60);
    Video::full_frame((144, 1), toggling(BLACK, WHITE, &changes, 400))
}

#[test]
fn a_fast_burst_also_counts_plainly_next_to_slower_flashes() {
    // Two slow flashes are four transitions, and the burst adds two: six.
    assert_eq!(slow_flashes_then_a_burst(4).verdicts(), TRACE_PASSES);
}

#[test]
fn a_fast_burst_does_not_hide_three_slower_flashes() {
    // Three slow flashes are six transitions, and the burst adds two: eight.
    // The plain count has 46 runs, also within the bounds.
    assert_eq!(slow_flashes_then_a_burst(6).verdicts(), ALL_FAIL);
}

#[test]
fn a_merged_run_stays_among_the_newest_runs() {
    // At 240 frames per second. The rise at frame 4 merges into the rise at
    // frame 1, 12.5 ms before it, and so becomes newer than the fall at
    // frame 2. The fall at frame 6 is 16.7 ms after that fall and counts.
    // The second before frame 243 then holds seven runs, at the frames 4, 6,
    // 60, 120, 180, 242 and 243, and the fall at frame 2 is older than it.
    // The Trace Center 2024 proposal merges within 15 ms and counts the
    // same here.
    let changes = [1, 2, 4, 6, 60, 120, 180, 242, 243];
    let seven = Video::full_frame((240, 1), toggling(BLACK, WHITE, &changes, 300));
    assert_eq!(seven.verdicts(), ALL_FAIL);
    // Without frame 243 the merge gives six. The plain count failed earlier.
    let six = Video::full_frame((240, 1), toggling(BLACK, WHITE, &changes[..8], 300));
    assert_eq!(six.verdicts(), TRACE_PASSES);
}

#[test]
fn a_verdict_that_merged_fast_flashes_says_so() {
    assert!(
        interpretation_ids(&alternating_frames(144), &ISO_9241_391).contains(&"fast-flashes-merge")
    );
    assert!(
        !interpretation_ids(&alternating_frames(120), &ISO_9241_391)
            .contains(&"fast-flashes-merge")
    );
    assert!(
        !interpretation_ids(&alternating_frames(144), &ITU_R_BT1702_3)
            .contains(&"fast-flashes-merge")
    );
    for frames_per_second in [144, 240] {
        assert!(
            interpretation_ids(&alternating_frames(frames_per_second), &TRACE_2024)
                .contains(&"fast-flashes-within-15-ms-merge")
        );
    }
    assert!(
        !interpretation_ids(&alternating_frames(120), &TRACE_2024)
            .contains(&"fast-flashes-within-15-ms-merge")
    );
    assert_eq!(
        interpretation_ids(&alternating_frames(144), &WCAG_2_3_1),
        interpretation_ids(&alternating_frames(120), &WCAG_2_3_1)
    );
}

#[test]
fn iso_counts_two_short_bursts_in_the_same_second() {
    use crate::support::{GREY, RED};
    for colour in [(BLACK, WHITE), (GREY, RED)] {
        for rate in [120, 144] {
            for runs in [4, 10] {
                let changes: Vec<_> = [1, 1 + rate as usize / 2]
                    .into_iter()
                    .flat_map(|start| start..start + runs)
                    .collect();
                let video =
                    Video::full_frame((rate, 1), toggling(colour.0, colour.1, &changes, 150));
                assert_eq!(video.verdicts()[3], Fail);
            }
        }
    }
}

#[test]
fn the_upper_bound_ends_a_failure_without_erasing_its_onset() {
    use crate::support::analyse;
    for fps in [130, 144, 240] {
        let result = analyse(&alternating_frames(fps).definition(), &[ISO_9241_391]);
        let failures = &result.results[0].failures;
        assert_eq!(failures.len(), 1);
        assert_eq!((failures[0].start.frame, failures[0].end.frame), (7, 129));
    }
}

#[test]
fn two_staggered_patches_each_need_to_be_inside_the_bounds_at_the_same_time() {
    use crate::support::{GREY, RED, layered, mask, verdicts};
    for (low, high) in [(BLACK, WHITE), (GREY, RED)] {
        let patch = |x, changes: Vec<usize>, frames| {
            (
                mask(20, 10, |column, _| (x..x + 4).contains(&column)),
                toggling(low, high, &changes, frames),
            )
        };
        let staggered = layered(
            (144, 1),
            vec![
                patch(0, (1..432).collect(), 432),
                patch(16, (145..432).collect(), 432),
            ],
        );
        assert_eq!(verdicts(&staggered)[3], Pass);
        let mixed = layered(
            (240, 1),
            vec![
                patch(
                    0,
                    [1, 15, 29, 43, 57, 71]
                        .into_iter()
                        .chain(81..=220)
                        .collect(),
                    240,
                ),
                patch(16, (211..240).step_by(4).collect(), 240),
            ],
        );
        assert_eq!(verdicts(&mixed)[3], Fail);

        // Only A qualifies after merging and only B before merging.
        // The two patches cannot be pooled to reach 40%.
        let separate = layered(
            (240, 1),
            vec![
                patch(
                    0,
                    [1, 15, 29, 43, 57, 71]
                        .into_iter()
                        .chain(81..=220)
                        .collect(),
                    240,
                ),
                patch(16, (211..219).collect(), 240),
            ],
        );
        assert_eq!(verdicts(&separate)[3], Pass);
    }
}

#[test]
fn the_plain_count_keeps_runs_from_before_the_first_merge() {
    use crate::support::{BROADCAST, analyse_at_milliseconds};
    // The packed counter holds 20 slow runs before the first short gap.
    // The seven places in the unpacked ring alone cannot recover them.
    let times: Vec<_> = (0..=20)
        .map(|i| i * 25)
        .chain((1..=115).map(|i| 500 + i * 4))
        .collect();
    let changes: Vec<_> = (1..times.len()).collect();
    let video = Video::full_frame(
        AT_MILLISECONDS,
        toggling(BLACK, WHITE, &changes, times.len()),
    );
    let result = analyse_at_milliseconds(&video.definition(), &times, &BROADCAST);
    assert_eq!(
        result.results[2],
        analyse_at_milliseconds(&video.definition(), &times, &[ISO_9241_391]).results[0]
    );
}

#[test]
fn the_balance_measurement_uses_the_area_that_failed() {
    use crate::support::analyse;
    for width in [4, 63, 64] {
        let mut video = alternating_frames(144);
        video.width = width;
        video.area_pixels = width as usize * 4;
        let result = analyse(&video.definition(), &[ISO_9241_391]);
        let failure = &result.results[0].failures[0];
        let count = failure
            .balanced_transitions
            .expect("changes in the plain area");
        assert_eq!(count.transitions, (129 - 7 + 1) * u64::from(width) * 4);
        assert_eq!(count.balanced, 0);
    }
}

#[test]
fn iso_honours_a_custom_limit_of_flashes() {
    use crate::support::analyse;
    // The counter keeps its starts packed for the first limit alone.
    for (limit, first) in [(4, 9), (8, 17)] {
        let mut rule = ISO_9241_391;
        rule.luminance_flash.flash_limit = limit;
        let result = analyse(&alternating_frames(144).definition(), &[rule]);
        let failures = &result.results[0].failures;
        assert_eq!(failures.len(), 1);
        assert_eq!(
            (failures[0].start.frame, failures[0].end.frame),
            (first, 129)
        );
    }
}

#[test]
fn losing_early_starts_would_qualify_two_patches_together() {
    use crate::support::{layered, mask, verdicts_at_milliseconds};
    // A has 130 starts before B begins. Losing the first 20 on unpacking
    // would make A and B each qualify in the plain count at frame 137.
    let times: Vec<_> = (0..=20)
        .map(|i| i * 25)
        .chain((1..=118).map(|i| 500 + i * 4))
        .collect();
    for width in [63, 64] {
        let patch = |x, changes: Vec<usize>| {
            (
                mask(width, 16, |column, _| (x..x + 12).contains(&column)),
                toggling(BLACK, WHITE, &changes, times.len()),
            )
        };
        let video = layered(
            AT_MILLISECONDS,
            vec![
                patch(0, (1..=130).collect()),
                patch(48, (131..=138).collect()),
            ],
        );
        assert_eq!(verdicts_at_milliseconds(&video, &times)[3], Pass);
    }
}
