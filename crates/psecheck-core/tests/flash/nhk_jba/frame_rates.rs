//! The one-second window, the two seconds of the relaxed tier and the 66 ms
//! lookback at 24, 30,000/1,001 and 60 frames per second. All are measured
//! on exact frame times, so the same rule gives another number of frames at
//! each rate.

use super::{Broken, EIGHT_BY_EIGHT, Found, GENTLE_BRIGHT, GENTLE_DARK, THIRTY, found_on};
use crate::support::{BLACK, WHITE, grey, repeated, toggling};

const TWENTY_FOUR: (u32, u32) = (24, 1);
const NTSC: (u32, u32) = (30_000, 1_001);
const SIXTY: (u32, u32) = (60, 1);

/// Gentle transitions of the whole frame at the frames of `changes`.
fn gentle(frame_rate: (u32, u32), changes: &[usize]) -> Found {
    let frames = changes.last().expect("a change") + 150;
    found_on(
        frame_rate,
        (4, 4),
        16,
        toggling(GENTLE_DARK, GENTLE_BRIGHT, changes, frames),
    )
}

/// Seven transitions, the first at frame 2 and the seventh `span` frames
/// later.
fn seven_transitions_spanning(frame_rate: (u32, u32), span: usize) -> Found {
    gentle(frame_rate, &[2, 3, 4, 5, 6, 7, 2 + span])
}

#[test]
fn seven_transitions_spanning_exactly_one_second_are_no_finding() {
    assert_eq!(seven_transitions_spanning(TWENTY_FOUR, 24), Found::Nothing);
    assert_eq!(seven_transitions_spanning(SIXTY, 60), Found::Nothing);
}

#[test]
fn seven_transitions_spanning_one_frame_less_than_a_second_need_the_relaxed_tier() {
    assert_eq!(
        seven_transitions_spanning(TWENTY_FOUR, 23),
        Found::RelaxedTier
    );
    assert_eq!(seven_transitions_spanning(SIXTY, 59), Found::RelaxedTier);
}

#[test]
fn thirty_frames_at_30000_over_1001_are_longer_than_a_second() {
    // 30 frames last 1.001 s, 29 frames 0.9676 s.
    assert_eq!(seven_transitions_spanning(NTSC, 30), Found::Nothing);
    assert_eq!(seven_transitions_spanning(NTSC, 29), Found::RelaxedTier);
}

/// Eleven transitions, the first at frame 2 and the eleventh `span` frames
/// later.
fn eleven_transitions_spanning(frame_rate: (u32, u32), span: usize) -> Found {
    gentle(frame_rate, &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 2 + span])
}

#[test]
fn eleven_transitions_spanning_exactly_one_second_stay_within_the_relaxed_tier() {
    assert_eq!(
        eleven_transitions_spanning(TWENTY_FOUR, 24),
        Found::RelaxedTier
    );
    assert_eq!(eleven_transitions_spanning(SIXTY, 60), Found::RelaxedTier);
    // 30 frames at 30,000/1,001 last 1.001 s.
    assert_eq!(eleven_transitions_spanning(NTSC, 30), Found::RelaxedTier);
}

#[test]
fn eleven_transitions_spanning_one_frame_less_than_a_second_break_the_relaxed_tier() {
    let broke = Found::Broke(vec![Broken::RelaxedFlashes]);
    assert_eq!(eleven_transitions_spanning(TWENTY_FOUR, 23), broke);
    assert_eq!(eleven_transitions_spanning(SIXTY, 59), broke);
    assert_eq!(eleven_transitions_spanning(NTSC, 29), broke);
}

/// A gentle transition every `step` frames from frame `step` on, and a last
/// one `span` frames after the first, at least `step` frames after the one
/// before it.
fn flashing_for(frame_rate: (u32, u32), step: usize, span: usize) -> Found {
    let last = step + span;
    let mut changes: Vec<usize> = (step..=last - step).step_by(step).collect();
    changes.push(last);
    gentle(frame_rate, &changes)
}

#[test]
fn two_seconds_are_48_frames_at_24_frames_per_second() {
    // A transition every third frame is 8 in a second.
    assert_eq!(flashing_for(TWENTY_FOUR, 3, 48), Found::RelaxedTier);
    assert_eq!(
        flashing_for(TWENTY_FOUR, 3, 49),
        Found::Broke(vec![Broken::RelaxedDuration])
    );
}

#[test]
fn two_seconds_are_120_frames_at_60_frames_per_second() {
    // A transition every sixth frame is 10 in a second.
    assert_eq!(flashing_for(SIXTY, 6, 120), Found::RelaxedTier);
    assert_eq!(
        flashing_for(SIXTY, 6, 121),
        Found::Broke(vec![Broken::RelaxedDuration])
    );
}

#[test]
fn sixty_frames_at_30000_over_1001_are_longer_than_two_seconds() {
    // 59 frames last 1.9686 s, 60 frames 2.002 s.
    assert_eq!(flashing_for(NTSC, 3, 59), Found::RelaxedTier);
    assert_eq!(
        flashing_for(NTSC, 3, 60),
        Found::Broke(vec![Broken::RelaxedDuration])
    );
}

/// Four changes of a ten by ten frame between black and white, the first at
/// frame 2 and the fourth `span` frames later.
fn four_scene_changes_spanning(frame_rate: (u32, u32), span: usize) -> Found {
    found_on(
        frame_rate,
        (10, 10),
        100,
        toggling(BLACK, WHITE, &[2, 3, 4, 2 + span], span + 150),
    )
}

#[test]
fn four_scene_changes_spanning_exactly_one_second_pass() {
    assert_eq!(four_scene_changes_spanning(TWENTY_FOUR, 24), Found::Nothing);
    assert_eq!(four_scene_changes_spanning(SIXTY, 60), Found::Nothing);
    // 30 frames at 30,000/1,001 last 1.001 s.
    assert_eq!(four_scene_changes_spanning(NTSC, 30), Found::Nothing);
}

#[test]
fn four_scene_changes_spanning_one_frame_less_than_a_second_fail() {
    let broke = Found::Broke(vec![Broken::SceneChanges]);
    assert_eq!(four_scene_changes_spanning(TWENTY_FOUR, 23), broke);
    assert_eq!(four_scene_changes_spanning(SIXTY, 59), broke);
    assert_eq!(four_scene_changes_spanning(NTSC, 29), broke);
}

// The lookback. 8-bit sRGB greys 0, 60, 100 and 127 are 0, 9.04, 25.49 and
// 42.45 cd/m2. A rise from black over grey 100 to grey 127 takes two frames,
// and so does a fall from grey 127 over grey 60 to black: 33.3 ms at 60
// frames per second and 66.7 ms at 30.

/// Up in two steps and down in two steps, with a run every `run_every`
/// frames, four times over.
fn two_step_cycles(run_every: usize) -> Vec<[u16; 3]> {
    let mut cycle = vec![grey(0), grey(100)];
    cycle.resize(run_every + 1, grey(127));
    cycle.push(grey(60));
    cycle.resize(2 * run_every, grey(0));
    repeated(&cycle, 4)
}

#[test]
fn at_60_frames_per_second_a_run_over_two_frames_is_measured_from_where_it_began() {
    // The second step of each run is within 66 ms of the level before the
    // first, 42.45 cd/m2 away: the run is above 40 cd/m2. A run starts every
    // sixth frame, which is ten in a second.
    assert_eq!(
        found_on(SIXTY, EIGHT_BY_EIGHT, 32, two_step_cycles(6)),
        Found::Broke(vec![Broken::RelaxedStrength])
    );
}

#[test]
fn at_30_frames_per_second_the_second_step_comes_too_late_to_belong_to_the_run() {
    // The second step is 16.96 cd/m2 up, or 9.04 down, from the frame before
    // it, and the level before the first step is 66.7 ms old. So it is no
    // transition, and the runs are 25.49 and 33.41 cd/m2 strong. A run
    // starts every third frame.
    assert_eq!(
        found_on(THIRTY, EIGHT_BY_EIGHT, 32, two_step_cycles(3)),
        Found::RelaxedTier
    );
}

/// A rise of the whole frame from black over grey 100 to grey 127 and a fall
/// back to black in one step, once every `period` frames, six times over.
fn two_step_cuts(period: usize) -> Vec<[u16; 3]> {
    let mut cycle = vec![grey(0), grey(100), grey(127), grey(127), grey(127)];
    cycle.resize(period, grey(0));
    repeated(&cycle, 6)
}

#[test]
fn at_60_frames_per_second_a_scene_change_can_take_two_frames() {
    // The second step up is 42.45 cd/m2 above the black 33.3 ms before it:
    // a scene change. With the falls, six scene changes alternate within a
    // second. Each pixel has six transitions in that second, which rule 1
    // allows.
    assert_eq!(
        found_on(SIXTY, (10, 10), 100, two_step_cuts(20)),
        Found::Broke(vec![Broken::SceneChanges])
    );
}

#[test]
fn at_30_frames_per_second_a_rise_over_two_frames_is_no_scene_change() {
    // The first step is 25.49 cd/m2 and the second is no transition. Only
    // the falls are scene changes, all in one direction, which is one run.
    assert_eq!(
        found_on(THIRTY, (10, 10), 100, two_step_cuts(20)),
        Found::Nothing
    );
}
