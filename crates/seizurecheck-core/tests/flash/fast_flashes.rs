//! ISO 9241-391 5.2.1 limits flashes to fewer than 65 in a second. seizurecheck
//! merges flashes at 65 per second or faster into one flash under ISO. The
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

/// ISO 9241-391 and the Trace Center 2024 proposal merge the flashes and
/// pass.
const BOTH_MERGE: Verdicts = [Fail, Fail, Fail, Pass, Pass];
/// Only ISO 9241-391 merges the flashes. Its interval of 1/65 s is longer
/// than the 15 ms of the proposal, so nothing merges under the proposal
/// alone.
const ISO_MERGES: Verdicts = [Fail, Fail, Fail, Pass, Fail];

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
    assert_eq!(alternating_frames(144).verdicts(), BOTH_MERGE);
}

#[test]
fn at_240_frames_per_second_alternating_frames_merge_under_iso_and_trace() {
    // 120 flashes per second, same-direction transitions 8.3 ms apart.
    assert_eq!(alternating_frames(240).verdicts(), BOTH_MERGE);
}

#[test]
fn at_120_frames_per_second_alternating_frames_are_60_flashes_and_all_count() {
    assert_eq!(alternating_frames(120).verdicts(), ALL_FAIL);
}

#[test]
fn just_under_65_flashes_per_second_count_under_iso() {
    // At 129 frames per second two frames are 15.50 ms, 64.5 flashes per
    // second.
    assert_eq!(alternating_frames(129).verdicts(), ALL_FAIL);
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
    assert_eq!(alternating(8), BOTH_MERGE);
    assert_eq!(alternating(9), ALL_FAIL);
}

#[test]
fn exactly_65_flashes_per_second_merge_under_iso() {
    // At 130 frames per second two frames are exactly 1/65 s, which is
    // 15.38 ms: longer than the 15 ms of the Trace Center 2024 proposal.
    assert_eq!(alternating_frames(130).verdicts(), ISO_MERGES);
}

#[test]
fn transitions_exactly_15_ms_apart_merge_under_trace() {
    // At 400/3 frames per second two frames are exactly 15 ms, 66.7 flashes
    // per second.
    assert_eq!(alternating_frames_at((400, 3)).verdicts(), BOTH_MERGE);
}

#[test]
fn transitions_just_over_15_ms_apart_count_under_trace() {
    // At 133 frames per second two frames are 15.04 ms, 66.5 flashes per
    // second.
    assert_eq!(alternating_frames(133).verdicts(), ISO_MERGES);
}

/// At 144 frames per second: `slow` transitions 20 frames apart, then 40
/// alternating frames, all within one second.
fn slow_flashes_then_a_burst(slow: usize) -> Video {
    let mut changes: Vec<usize> = (1..=slow).map(|transition| transition * 20).collect();
    changes.extend(slow * 20 + 20..slow * 20 + 60);
    Video::full_frame((144, 1), toggling(BLACK, WHITE, &changes, 400))
}

#[test]
fn a_fast_burst_counts_as_one_flash_next_to_slower_ones() {
    // Two slow flashes are four transitions, and the burst adds two: six.
    assert_eq!(slow_flashes_then_a_burst(4).verdicts(), BOTH_MERGE);
}

#[test]
fn a_fast_burst_does_not_hide_three_slower_flashes() {
    // Three slow flashes are six transitions, and the burst adds two: eight.
    // A literal count of flashes would be above 65 and pass.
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
    // Without the change at frame 243 ISO counts six.
    let six = Video::full_frame((240, 1), toggling(BLACK, WHITE, &changes[..8], 300));
    assert_eq!(six.verdicts(), BOTH_MERGE);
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
