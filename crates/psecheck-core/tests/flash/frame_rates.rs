//! The one-second window and the 66 ms lookback at every rate of
//! `FRAME_RATES`, on every kind of content of `CONTENTS`, and at variable
//! frame times. Both are measured on exact frame times, so the same rule
//! gives another number of frames at each rate, and at 24,000/1,001 and 25
//! frames per second a second ends between two frames.

use psecheck_testgen::{FRAME_RATES, FrameRate};

use crate::support::{
    ALL_FAIL, ALL_PASS, AT_MILLISECONDS, BLACK, CONTENTS, Content, Verdicts, Video, WHITE,
    changing_at_milliseconds, grey, repeated, toggling, verdicts_at_milliseconds,
};

/// Transitions of `content` between black and its bright level at the
/// frames of `changes`, over the whole frame, and then still frames for
/// more than two seconds.
fn changing_at(content: Content, frame_rate: FrameRate, changes: &[usize]) -> Verdicts {
    let frames = changes.last().expect("a change") + 3 * frame_rate.one_second;
    let colours = toggling(content.black, content.bright, changes, frames);
    Video::of(content, frame_rate.pair(), colours).verdicts()
}

/// Seven transitions, the first at frame 2 and the seventh `span` frames
/// later.
fn seven_transitions_spanning(content: Content, frame_rate: FrameRate, span: usize) -> Verdicts {
    changing_at(content, frame_rate, &[2, 3, 4, 5, 6, 7, 2 + span])
}

#[test]
fn six_transitions_in_a_row_pass_and_seven_fail() {
    for content in CONTENTS {
        for frame_rate in FRAME_RATES {
            let at = format!("{content:?} at {frame_rate:?}");
            assert_eq!(
                changing_at(content, frame_rate, &[2, 3, 4, 5, 6, 7]),
                ALL_PASS,
                "{at}"
            );
            assert_eq!(
                changing_at(content, frame_rate, &[2, 3, 4, 5, 6, 7, 8]),
                ALL_FAIL,
                "{at}"
            );
        }
    }
}

#[test]
fn seven_transitions_spanning_one_second_pass_and_one_frame_less_fail() {
    for content in CONTENTS {
        for frame_rate in FRAME_RATES {
            let at = format!("{content:?} at {frame_rate:?}");
            let span = frame_rate.one_second;
            assert_eq!(
                seven_transitions_spanning(content, frame_rate, span),
                ALL_PASS,
                "{at}"
            );
            assert_eq!(
                seven_transitions_spanning(content, frame_rate, span - 1),
                ALL_FAIL,
                "{at}"
            );
        }
    }
}

#[test]
fn at_variable_frame_times_the_seventh_transition_one_second_after_the_first_passes() {
    // Six changes 100 to 400 ms, the seventh at 1,100 ms or 1 ms before it.
    // The frames between come 17, 33 and 50 ms apart.
    for content in CONTENTS {
        let seven_ending_at = |last: i64| {
            let (colours, times) = changing_at_milliseconds(
                (content.black, content.bright),
                &[100, 150, 233, 250, 317, 400, last],
                &[],
                3_000,
            );
            verdicts_at_milliseconds(
                &Video::of(content, AT_MILLISECONDS, colours).definition(),
                &times,
            )
        };
        assert_eq!(seven_ending_at(1_100), ALL_PASS, "{content:?}");
        assert_eq!(seven_ending_at(1_099), ALL_FAIL, "{content:?}");
    }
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
/// Five, six and seven steps to grey 141, 53.27 cd/m2 and 23.28 above the
/// first. Only 120 frames per second holds them within 66 ms.
const RISE_IN_FIVE_STEPS: [u16; 6] = [108, 115, 122, 129, 135, 141];
const RISE_IN_SIX_STEPS: [u16; 7] = [108, 114, 120, 125, 131, 136, 141];
const RISE_IN_SEVEN_STEPS: [u16; 8] = [108, 113, 118, 123, 128, 133, 137, 141];
/// Eight steps, 20.84 cd/m2 in all, and no seven of them add up to more than
/// 18.46.
const RISE_IN_EIGHT_STEPS: [u16; 9] = [108, 112, 117, 121, 124, 128, 132, 135, 138];

/// The rises of one to eight steps, in that order.
const RISES: [&[u16]; 8] = [
    &RISE_IN_ONE_STEP,
    &RISE_IN_TWO_STEPS,
    &RISE_IN_THREE_STEPS,
    &RISE_IN_FOUR_STEPS,
    &RISE_IN_FIVE_STEPS,
    &RISE_IN_SIX_STEPS,
    &RISE_IN_SEVEN_STEPS,
    &RISE_IN_EIGHT_STEPS,
];

// The lookback runs on 8-bit sRGB only. It is a time, and the content
// changes only how bright each step is; the rises above are steps of sRGB
// greys that need 20 cd/m2 from more than one frame. Each kind of content
// has its own tests of the critical difference.

#[test]
fn a_rise_within_66_ms_is_a_transition_and_one_over_more_frames_is_not() {
    // Two frames are 83.3 ms at 24, 83.4 ms at 24,000/1,001, 80 ms at 25,
    // 66.73 ms at 30,000/1,001 and 66.67 ms at 30 frames per second. Three
    // frames are 60 ms at 50, 50.05 ms at 60,000/1,001 and 50 ms at 60 frames
    // per second, four are 80, 66.73 and 66.67 ms. At 120 frames per second
    // seven frames are 58.33 ms and eight 66.67 ms.
    //
    // At 30,000/1,001, 30, 60,000/1,001, 60 and 120 frames per second the
    // passing rise takes 66.67 or 66.73 ms, less than a millisecond over the
    // 66 ms of ADR 0043. These pairs test where that limit falls on whole
    // frames; the other limits are tested on changes between neighbouring
    // frames, so they do not depend on it.
    for frame_rate in FRAME_RATES {
        for steps in 1..=frame_rate.within_66_ms {
            assert_eq!(
                sawtooth(frame_rate.pair(), RISES[steps - 1]),
                ALL_FAIL,
                "{steps} steps at {frame_rate:?}"
            );
        }
        assert_eq!(
            sawtooth(frame_rate.pair(), RISES[frame_rate.within_66_ms]),
            ALL_PASS,
            "{frame_rate:?}"
        );
    }
}

#[test]
fn at_variable_frame_times_a_rise_over_66_ms_is_a_transition_and_over_67_ms_is_not() {
    // Every 100 ms the greys rise in two steps, the first 33 ms and the
    // second `second` ms after the start, and fall back in one step at the
    // start of the next 100 ms. At 66 ms the frame at the start is within
    // the lookback of the top of the rise; at 67 ms only the frame before is.
    let rising_over = |second: i64| {
        let (colours, times): (Vec<[u16; 3]>, Vec<i64>) = (0..8)
            .flat_map(|cycle| {
                RISE_IN_TWO_STEPS
                    .iter()
                    .zip([0, 33, second])
                    .map(move |(&level, after)| (grey(level), 100 * cycle + after))
            })
            .chain([(grey(RISE_IN_TWO_STEPS[0]), 800)])
            .unzip();
        verdicts_at_milliseconds(
            &Video::full_frame(AT_MILLISECONDS, colours).definition(),
            &times,
        )
    };
    assert_eq!(rising_over(66), ALL_FAIL);
    assert_eq!(rising_over(67), ALL_PASS);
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
