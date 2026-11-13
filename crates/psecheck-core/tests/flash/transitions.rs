//! What counts as a transition, shown through sequences whose verdict turns
//! on one transition being found or not. These are the cases of the worked
//! example under "Transition detection" in
//! `docs/architecture/analysis-model.md`.

use crate::support::{ALL_FAIL, ALL_PASS, Verdicts, Video, grey, repeated};

/// A full frame of grey that holds each level from its frame on, for
/// `frames` frames. `levels` lists (first frame, 8-bit sRGB grey).
fn levels(frame_rate: (u32, u32), frames: usize, levels: &[(usize, u16)]) -> Verdicts {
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
    Video::full_frame(frame_rate, colours).verdicts()
}

#[test]
fn a_small_dip_inside_a_rise_does_not_hide_the_rise() {
    // 60 frames per second. Greys 149, 162, 160, 172 are 60.11, 72.26, 70.31
    // and 82.51 cd/m2: no step reaches 20 cd/m2, and the last is 22.40 above
    // the first, 50 ms earlier. The fall back is one step. Rise and fall
    // alternate every four frames.
    let pattern = [grey(149), grey(162), grey(160), grey(172)];
    assert_eq!(
        Video::full_frame((60, 1), repeated(&pattern, 8)).verdicts(),
        ALL_FAIL
    );
}

/// 60 frames per second. Greys 0, 218, 200, 208 are 0, 140.22, 115.52 and
/// 126.15 cd/m2: a rise, a fall of 24.70, and a rise of 10.63 that is no
/// transition. The pattern starts every `period` frames.
fn rise_fall_and_small_rise(period: usize) -> Verdicts {
    let mut pattern = vec![grey(0), grey(218), grey(200)];
    pattern.resize(period, grey(208));
    Video::full_frame((60, 1), repeated(&pattern, 5)).verdicts()
}

#[test]
fn a_small_rise_after_a_fall_is_not_a_new_rising_transition() {
    // Every 20 frames: two runs per period, six in a second, and the seventh
    // exactly one second after the first. If the small rise counted, each
    // period would have four runs.
    assert_eq!(rise_fall_and_small_rise(20), ALL_PASS);
}

#[test]
fn the_same_pattern_one_frame_faster_fails_on_the_count() {
    assert_eq!(rise_fall_and_small_rise(19), ALL_FAIL);
}

// 30 frames per second. Greys 64, 109 and 139 are 10.25, 30.59 and 51.64
// cd/m2: each step is a transition on its own, 20.33 and 21.05 cd/m2.

#[test]
fn a_run_counts_at_its_first_transition() {
    // The first run rises in two steps, at frames 2 and 3. The seventh run
    // starts at frame 32, exactly one second after frame 2: six runs in the
    // second. Dated by its last member the first run would be 29 frames
    // before the seventh.
    let sequence = [
        (0, 64),
        (2, 109),
        (3, 139),
        (5, 64),
        (7, 139),
        (9, 64),
        (11, 139),
        (13, 64),
        (32, 139),
    ];
    assert_eq!(levels((30, 1), 70, &sequence), ALL_PASS);
}

#[test]
fn a_run_that_starts_inside_the_second_counts_whole() {
    // The seventh run rises in two steps, at frames 31 and 32. Its first
    // member is 29 frames after the first run.
    let sequence = [
        (0, 64),
        (2, 139),
        (4, 64),
        (6, 139),
        (8, 64),
        (10, 139),
        (12, 64),
        (31, 109),
        (32, 139),
    ];
    assert_eq!(levels((30, 1), 70, &sequence), ALL_FAIL);
}

#[test]
fn two_transitions_in_the_same_direction_are_one_run() {
    // Rise in two steps and fall in one, every five frames: two runs per
    // period although each period has three transitions. Four periods hold
    // seven runs within 17 frames.
    let pattern = [grey(64), grey(109), grey(139), grey(139), grey(139)];
    assert_eq!(
        Video::full_frame((30, 1), repeated(&pattern, 4)).verdicts(),
        ALL_FAIL
    );
    // Three periods hold six runs, where a count of single transitions
    // would find eight.
    let mut colours = repeated(&pattern, 3);
    colours.extend([grey(64); 40]);
    assert_eq!(Video::full_frame((30, 1), colours).verdicts(), ALL_PASS);
}
