//! ISO 9241-391 5.2.1 limits flashes to fewer than 65 in a second. psecheck
//! merges flashes at 65 per second or faster into one flash under ISO. The
//! texts of ITU-R BT.1702-3 and Ofcom have no upper limit, so every one of
//! their transitions counts.

use psecheck_core::rule_set::{ISO_9241_391, ITU_R_BT1702_3};

use crate::support::{ALL_FAIL, BLACK, Fail, Pass, Video, WHITE, interpretation_ids, toggling};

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
fn at_144_frames_per_second_alternating_frames_merge_under_iso_only() {
    // Same-direction transitions are 13.9 ms apart, 72 flashes per second.
    assert_eq!(alternating_frames(144).verdicts(), [Fail, Fail, Pass]);
}

#[test]
fn at_240_frames_per_second_alternating_frames_merge_under_iso_only() {
    // 120 flashes per second.
    assert_eq!(alternating_frames(240).verdicts(), [Fail, Fail, Pass]);
}

#[test]
fn at_120_frames_per_second_alternating_frames_are_60_flashes_and_all_count() {
    assert_eq!(alternating_frames(120).verdicts(), ALL_FAIL);
}

#[test]
fn exactly_65_flashes_per_second_merge_under_iso() {
    // At 130 frames per second two frames are exactly 1/65 s.
    assert_eq!(alternating_frames(130).verdicts(), [Fail, Fail, Pass]);
}

#[test]
fn just_under_65_flashes_per_second_count_under_iso() {
    // At 129 frames per second there are 64.5 flashes per second.
    assert_eq!(alternating_frames(129).verdicts(), ALL_FAIL);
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
    assert_eq!(slow_flashes_then_a_burst(4).verdicts(), [Fail, Fail, Pass]);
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
    let changes = [1, 2, 4, 6, 60, 120, 180, 242, 243];
    let seven = Video::full_frame((240, 1), toggling(BLACK, WHITE, &changes, 300));
    assert_eq!(seven.verdicts(), ALL_FAIL);
    // Without the change at frame 243 ISO counts six.
    let six = Video::full_frame((240, 1), toggling(BLACK, WHITE, &changes[..8], 300));
    assert_eq!(six.verdicts(), [Fail, Fail, Pass]);
}

#[test]
fn a_verdict_that_merged_fast_flashes_says_so() {
    assert!(
        interpretation_ids(&alternating_frames(144), ISO_9241_391).contains(&"fast-flashes-merge")
    );
    assert!(
        !interpretation_ids(&alternating_frames(120), ISO_9241_391).contains(&"fast-flashes-merge")
    );
    assert!(
        !interpretation_ids(&alternating_frames(144), ITU_R_BT1702_3)
            .contains(&"fast-flashes-merge")
    );
}
