//! The one-second window and the 66 ms lookback at 24, 25, 30,000/1,001, 30,
//! 50 and 60 frames per second. Both are measured on exact frame times, so
//! the same rule gives another number of frames at each rate.

use crate::support::{ALL_FAIL, ALL_PASS, BLACK, Verdicts, Video, WHITE, grey, repeated, toggling};

/// Seven transitions, the first at frame 2 and the seventh `span` frames
/// later.
fn seven_transitions_spanning(frame_rate: (u32, u32), span: usize) -> Verdicts {
    let changes = [2, 3, 4, 5, 6, 7, 2 + span];
    let colours = toggling(BLACK, WHITE, &changes, span + 80);
    Video::full_frame(frame_rate, colours).verdicts()
}

#[test]
fn seven_transitions_spanning_exactly_one_second_pass() {
    assert_eq!(seven_transitions_spanning((24, 1), 24), ALL_PASS);
    assert_eq!(seven_transitions_spanning((25, 1), 25), ALL_PASS);
    assert_eq!(seven_transitions_spanning((30, 1), 30), ALL_PASS);
    assert_eq!(seven_transitions_spanning((50, 1), 50), ALL_PASS);
    assert_eq!(seven_transitions_spanning((60, 1), 60), ALL_PASS);
}

#[test]
fn seven_transitions_spanning_one_frame_less_than_a_second_fail() {
    assert_eq!(seven_transitions_spanning((24, 1), 23), ALL_FAIL);
    assert_eq!(seven_transitions_spanning((25, 1), 24), ALL_FAIL);
    assert_eq!(seven_transitions_spanning((30, 1), 29), ALL_FAIL);
    assert_eq!(seven_transitions_spanning((50, 1), 49), ALL_FAIL);
    assert_eq!(seven_transitions_spanning((60, 1), 59), ALL_FAIL);
}

#[test]
fn thirty_frames_at_30000_over_1001_are_longer_than_a_second() {
    // 30 frames last 1.001 s, 29 frames 0.9676 s.
    assert_eq!(seven_transitions_spanning((30_000, 1_001), 30), ALL_PASS);
    assert_eq!(seven_transitions_spanning((30_000, 1_001), 29), ALL_FAIL);
}

/// A rise in equal steps over the given greys, then a fall back to the first
/// in one step, eight times over. The fall is always a transition. When the
/// rise is one too, the two alternate and the video fails. When it is not,
/// every transition is a fall, which is one run.
fn sawtooth(frame_rate: (u32, u32), rise: &[u16]) -> Verdicts {
    let pattern: Vec<[u16; 3]> = rise.iter().copied().map(grey).collect();
    Video::full_frame(frame_rate, repeated(&pattern, 8)).verdicts()
}

// sRGB greys: 108 is 29.99 cd/m2, 142 is 54.10, 24.11 apart.
/// One step of 24.11 cd/m2.
const RISE_IN_ONE_STEP: [u16; 2] = [108, 142];
/// Two steps over grey 126, 41.73 cd/m2: 11.73 and 12.37 cd/m2.
const RISE_IN_TWO_STEPS: [u16; 3] = [108, 126, 142];
/// Three steps to grey 140, 52.45 cd/m2, 22.46 above the first. No two
/// steps add up to 20 cd/m2: 120 is 37.56 cd/m2 and 130 is 44.65.
const RISE_IN_THREE_STEPS: [u16; 4] = [108, 120, 130, 140];
/// Four steps. No three add up to 20 cd/m2: 118 is 36.23 cd/m2 and 134 is
/// 47.68.
const RISE_IN_FOUR_STEPS: [u16; 5] = [108, 118, 126, 134, 142];

#[test]
fn a_rise_in_one_step_is_a_transition_at_every_frame_rate() {
    for frame_rate in [(24, 1), (25, 1), (30_000, 1_001), (30, 1), (50, 1), (60, 1)] {
        assert_eq!(
            sawtooth(frame_rate, &RISE_IN_ONE_STEP),
            ALL_FAIL,
            "{frame_rate:?}"
        );
    }
}

#[test]
fn up_to_30_frames_per_second_a_rise_over_two_frames_takes_longer_than_66_ms() {
    // Two frames are 83.3 ms at 24, 80 ms at 25, 66.73 ms at 30,000/1,001
    // and 66.67 ms at 30 frames per second.
    for frame_rate in [(24, 1), (25, 1), (30_000, 1_001), (30, 1)] {
        assert_eq!(
            sawtooth(frame_rate, &RISE_IN_TWO_STEPS),
            ALL_PASS,
            "{frame_rate:?}"
        );
    }
}

#[test]
fn at_50_and_60_frames_per_second_a_rise_over_three_frames_is_within_66_ms() {
    // Three frames are 60 ms at 50 and 50 ms at 60 frames per second.
    assert_eq!(sawtooth((50, 1), &RISE_IN_THREE_STEPS), ALL_FAIL);
    assert_eq!(sawtooth((60, 1), &RISE_IN_THREE_STEPS), ALL_FAIL);
    assert_eq!(sawtooth((50, 1), &RISE_IN_TWO_STEPS), ALL_FAIL);
    assert_eq!(sawtooth((60, 1), &RISE_IN_TWO_STEPS), ALL_FAIL);
}

#[test]
fn at_50_and_60_frames_per_second_a_rise_over_four_frames_takes_longer_than_66_ms() {
    // Four frames are 80 ms at 50 and 66.67 ms at 60 frames per second.
    assert_eq!(sawtooth((50, 1), &RISE_IN_FOUR_STEPS), ALL_PASS);
    assert_eq!(sawtooth((60, 1), &RISE_IN_FOUR_STEPS), ALL_PASS);
}

#[test]
fn at_120_frames_per_second_seven_frames_are_within_66_ms_and_eight_are_not() {
    // Seven frames are 58.3 ms, eight are 66.67 ms. The first rise is
    // 23.28 cd/m2 over seven frames. The second is 20.84 cd/m2 over eight
    // frames, and no seven of its steps add up to more than 18.46.
    let seven_steps = [108, 113, 118, 123, 128, 133, 137, 141];
    let eight_steps = [108, 112, 117, 121, 124, 128, 132, 135, 138];
    assert_eq!(sawtooth((120, 1), &seven_steps), ALL_FAIL);
    assert_eq!(sawtooth((120, 1), &eight_steps), ALL_PASS);
}

#[test]
fn below_15_frames_per_second_a_change_between_two_frames_still_counts() {
    // At 10 frames per second the frame before is 100 ms old, outside the
    // 66 ms. It is compared all the same: seven transitions in 0.6 s.
    let colours = toggling(BLACK, WHITE, &[1, 2, 3, 4, 5, 6, 7], 30);
    assert_eq!(Video::full_frame((10, 1), colours).verdicts(), ALL_FAIL);
    // Six transitions in a second and a seventh exactly one second after the
    // first.
    let colours = toggling(BLACK, WHITE, &[1, 2, 3, 4, 5, 6, 11], 30);
    assert_eq!(Video::full_frame((10, 1), colours).verdicts(), ALL_PASS);
}

#[test]
fn below_15_frames_per_second_a_rise_over_two_frames_does_not_count() {
    assert_eq!(sawtooth((10, 1), &RISE_IN_TWO_STEPS), ALL_PASS);
    assert_eq!(sawtooth((10, 1), &RISE_IN_ONE_STEP), ALL_FAIL);
}
