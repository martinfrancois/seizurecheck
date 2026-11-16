//! The one-second window of rule 1, of its relaxed tier, of red flashes and
//! of scene changes, and the two seconds of the relaxed tier, at every rate
//! of `FRAME_RATES`, on every kind of content of `CONTENTS`, and at variable
//! frame times; and the 66 ms lookback, at every rate and at variable frame
//! times on 8-bit sRGB. All are measured on exact frame times, so the same
//! rule gives another number of frames at each rate.

use psecheck_testgen::{FRAME_RATES, FrameRate};

use super::{
    Broken, EIGHT_BY_EIGHT, Found, found, found_in, found_on, result_at_milliseconds, video,
};
use crate::support::{
    AT_MILLISECONDS, CONTENTS, Content, Video, changing_at_milliseconds, grey, repeated, toggling,
};

/// What the rule set finds when the whole of a four by four frame of
/// `content` changes between the two `colours` at the frames of `changes`,
/// and then stays still for three seconds.
fn changing_at(
    content: Content,
    frame_rate: FrameRate,
    colours: ([u16; 3], [u16; 3]),
    changes: &[usize],
) -> Found {
    let frames = changes.last().expect("a change") + 3 * frame_rate.one_second;
    let (first, other) = colours;
    found(
        &Video::of(
            content,
            frame_rate.pair(),
            toggling(first, other, changes, frames),
        )
        .definition(),
    )
}

/// Changes between black and the gentle level, which are transitions of a
/// strength the relaxed tier allows.
fn gentle(content: Content) -> ([u16; 3], [u16; 3]) {
    (content.black, content.gentle)
}

/// Changes between black and the bright level, which are scene changes.
fn cuts(content: Content) -> ([u16; 3], [u16; 3]) {
    (content.black, content.bright)
}

/// Red transitions.
fn red(content: Content) -> ([u16; 3], [u16; 3]) {
    (content.against_red, content.red)
}

/// `count` changes in a row from frame 2 on, and `count` changes of which
/// the last comes `span` frames after the first, at every rate and on every
/// kind of content. The first three of each list must give `fewer`, the
/// last three `more`.
fn on_both_sides(
    colours: fn(Content) -> ([u16; 3], [u16; 3]),
    count: usize,
    fewer: &Found,
    more: &Found,
) {
    for content in CONTENTS {
        for frame_rate in FRAME_RATES {
            let at = format!("{content:?} at {frame_rate:?}");
            let in_a_row = |count: usize| -> Vec<usize> { (2..2 + count).collect() };
            let spanning = |span: usize| -> Vec<usize> {
                let mut changes = in_a_row(count - 1);
                changes.push(2 + span);
                changes
            };
            let found =
                |changes: &[usize]| changing_at(content, frame_rate, colours(content), changes);
            assert_eq!(
                &found(&in_a_row(count - 1)),
                fewer,
                "{} in a row, {at}",
                count - 1
            );
            assert_eq!(&found(&in_a_row(count)), more, "{count} in a row, {at}");
            assert_eq!(
                &found(&spanning(frame_rate.one_second)),
                fewer,
                "spanning a second, {at}"
            );
            assert_eq!(
                &found(&spanning(frame_rate.one_second - 1)),
                more,
                "spanning one frame less, {at}"
            );
        }
    }
}

#[test]
fn more_than_three_flashes_within_a_second_need_the_relaxed_tier_at_every_frame_rate() {
    on_both_sides(gentle, 7, &Found::Nothing, &Found::RelaxedTier);
}

#[test]
fn more_than_five_flashes_within_a_second_break_the_relaxed_tier_at_every_frame_rate() {
    on_both_sides(
        gentle,
        11,
        &Found::RelaxedTier,
        &Found::Broke(vec![Broken::RelaxedFlashes]),
    );
}

#[test]
fn more_than_three_red_flashes_within_a_second_fail_at_every_frame_rate() {
    on_both_sides(
        red,
        7,
        &Found::Nothing,
        &Found::Broke(vec![Broken::RedFlashes]),
    );
}

#[test]
fn more_than_three_scene_changes_within_a_second_fail_at_every_frame_rate() {
    on_both_sides(
        cuts,
        4,
        &Found::Nothing,
        &Found::Broke(vec![Broken::SceneChanges]),
    );
}

/// A gentle transition every `step` frames from frame `step` on, and a last
/// one `span` frames after the first, at least `step` frames after the one
/// before it. The step puts 7 to 10 transitions within every second.
fn flashing_for(content: Content, frame_rate: FrameRate, span: usize) -> Found {
    let step = frame_rate.one_second.div_ceil(10);
    let last = step + span;
    let mut changes: Vec<usize> = (step..=last - step).step_by(step).collect();
    changes.push(last);
    changing_at(content, frame_rate, gentle(content), &changes)
}

#[test]
fn flashing_for_two_seconds_stays_within_the_relaxed_tier_and_one_frame_more_breaks_it() {
    for content in CONTENTS {
        for frame_rate in FRAME_RATES {
            let at = format!("{content:?} at {frame_rate:?}");
            let span = frame_rate.two_seconds;
            assert_eq!(
                flashing_for(content, frame_rate, span),
                Found::RelaxedTier,
                "{at}"
            );
            assert_eq!(
                flashing_for(content, frame_rate, span + 1),
                Found::Broke(vec![Broken::RelaxedDuration]),
                "{at}"
            );
        }
    }
}

// Variable frame times: the frames between the changes come 17, 33 and 50 ms
// apart, and a frame comes at each change.

/// What the rule set finds when the whole of a four by four frame of
/// `content` changes between the two `colours` at the milliseconds of
/// `changes`.
fn changing_at_milliseconds_of(
    content: Content,
    colours: ([u16; 3], [u16; 3]),
    changes: &[i64],
) -> Found {
    let end = changes.last().expect("a change") + 3_000;
    let (colours, times) = changing_at_milliseconds(colours, changes, &[], end);
    found_in(&result_at_milliseconds(
        &Video::of(content, AT_MILLISECONDS, colours).definition(),
        &times,
    ))
}

/// `count - 1` changes from 100 ms on, 50 ms apart and less, and a last one
/// at 1,100 ms or 1 ms before it: one second after the first, or within it.
fn last_at_one_second_or_within_it(
    colours: fn(Content) -> ([u16; 3], [u16; 3]),
    count: usize,
    fewer: &Found,
    more: &Found,
) {
    let first: [i64; 10] = [100, 117, 150, 200, 233, 250, 300, 317, 350, 400];
    for content in CONTENTS {
        let ending_at = |last: i64| {
            let mut changes = first[..count - 1].to_vec();
            changes.push(last);
            changing_at_milliseconds_of(content, colours(content), &changes)
        };
        assert_eq!(&ending_at(1_100), fewer, "{content:?}");
        assert_eq!(&ending_at(1_099), more, "{content:?}");
    }
}

#[test]
fn at_variable_frame_times_the_relaxed_tier_is_needed_within_one_second() {
    last_at_one_second_or_within_it(gentle, 7, &Found::Nothing, &Found::RelaxedTier);
}

#[test]
fn at_variable_frame_times_the_relaxed_tier_breaks_within_one_second() {
    last_at_one_second_or_within_it(
        gentle,
        11,
        &Found::RelaxedTier,
        &Found::Broke(vec![Broken::RelaxedFlashes]),
    );
}

#[test]
fn at_variable_frame_times_red_flashes_fail_within_one_second() {
    last_at_one_second_or_within_it(
        red,
        7,
        &Found::Nothing,
        &Found::Broke(vec![Broken::RedFlashes]),
    );
}

#[test]
fn at_variable_frame_times_scene_changes_fail_within_one_second() {
    last_at_one_second_or_within_it(
        cuts,
        4,
        &Found::Nothing,
        &Found::Broke(vec![Broken::SceneChanges]),
    );
}

#[test]
fn at_variable_frame_times_flashing_for_two_seconds_stays_within_the_relaxed_tier() {
    // A gentle change every 100 ms from 100 ms on, ten in a second, and the
    // last 2,000 ms after the first, or 2,001 ms.
    for content in CONTENTS {
        let flashing_until = |last: i64| {
            let mut changes: Vec<i64> = (100..last - 50).step_by(100).collect();
            changes.push(last);
            changing_at_milliseconds_of(content, gentle(content), &changes)
        };
        assert_eq!(flashing_until(2_100), Found::RelaxedTier, "{content:?}");
        assert_eq!(
            flashing_until(2_101),
            Found::Broke(vec![Broken::RelaxedDuration]),
            "{content:?}"
        );
    }
}

// The 66 ms of a transition. 8-bit sRGB greys 0, 60, 100 and 127 are 0, 9.04,
// 25.49 and 42.45 cd/m2. Grey 100 is 16.96 cd/m2 below grey 127, and grey 60
// is 9.04 above black: neither step is a transition on its own. So a rise
// from black over grey 100 to grey 127 is 42.45 cd/m2 strong when grey 127
// comes at most 66 ms after the first frame of the rise, and 25.49 when it
// comes later. The 66 ms start at the first frame that shows the change (ADR
// 0194), so a change can take one frame more than there are frames within
// 66 ms: two frames at 24 to 30 frames per second, four at 50 to 60 and
// eight at 120. At 30,000/1,001, 30, 60,000/1,001, 60 and 120 frames per
// second the rise one frame longer reaches its top 66.67 or 66.73 ms after
// its first frame, less than a millisecond over the 66 ms.

/// Up from black to grey 127 in `rise` frames, over grey 100 when `rise` is
/// 2 or more, and down over grey 60 to black in one frame more than a change
/// can take, so the fall is 33.41 cd/m2 strong. A cycle is 6 frames at 24 to
/// 30, 10 at 50 to 60 and 18 at 120 frames per second, and each holds two
/// runs. Four times over: eight runs within a second.
fn two_step_cycles(frame_rate: FrameRate, rise: usize) -> Vec<[u16; 3]> {
    let most = frame_rate.most_frames_of_a_change();
    let mut cycle = vec![grey(0)];
    cycle.resize(rise, grey(100));
    cycle.resize(most + 2, grey(127));
    cycle.resize(2 * most + 2, grey(60));
    repeated(&cycle, 4)
}

#[test]
fn a_run_is_measured_from_where_it_began_within_66_ms_and_not_from_further_back() {
    for frame_rate in FRAME_RATES {
        let rising_in = |rise| {
            found_on(
                frame_rate.pair(),
                EIGHT_BY_EIGHT,
                32,
                two_step_cycles(frame_rate, rise),
            )
        };
        let most = frame_rate.most_frames_of_a_change();
        assert_eq!(
            rising_in(most),
            Found::Broke(vec![Broken::RelaxedStrength]),
            "{frame_rate:?}"
        );
        assert_eq!(rising_in(most + 1), Found::RelaxedTier, "{frame_rate:?}");
    }
}

/// Six cycles `period` ms apart, each with black at its start, grey 100 at
/// 33 ms and grey 127 at `top` ms, then the levels and times of `tail`, and
/// a black frame at 3,000 ms. Each frame is shown from its time.
fn rising_at_milliseconds(period: i64, top: i64, tail: &[(u16, i64)]) -> (Vec<[u16; 3]>, Vec<i64>) {
    (0..6)
        .flat_map(|cycle| {
            [(0, 0), (100, 33), (127, top)]
                .iter()
                .chain(tail)
                .map(move |&(level, after)| (grey(level), period * cycle + after))
                .collect::<Vec<_>>()
        })
        .chain([(grey(0), 3_000)])
        .unzip()
}

#[test]
fn at_variable_frame_times_a_run_over_66_ms_is_measured_from_where_it_began() {
    // Every 250 ms the greys rise over grey 100 at 33 ms to grey 127 at 99
    // or 100 ms, and fall over grey 60 at 133 ms to black at 200 ms, 67 ms
    // after the first frame of the fall, so the fall is 33.41 cd/m2 strong.
    // At 99 ms grey 127 comes 66 ms after the first frame of the rise and
    // the rise is 42.45 cd/m2 strong; at 100 ms it is 25.49.
    let rising_over = |top: i64| {
        let (colours, times) = rising_at_milliseconds(250, top, &[(60, 133), (0, 200)]);
        found_in(&result_at_milliseconds(
            &video(AT_MILLISECONDS, EIGHT_BY_EIGHT, 32, colours).definition(),
            &times,
        ))
    };
    assert_eq!(rising_over(99), Found::Broke(vec![Broken::RelaxedStrength]));
    assert_eq!(rising_over(100), Found::RelaxedTier);
}

/// A rise of the whole frame from black to grey 127 in `rise` frames, over
/// grey 100 when `rise` is 2 or more, three frames of grey 127 and a fall
/// back to black in one step, about three times a second: every 8 frames at
/// 24, 9 at 25, 10 at 30, 17 at 50, 20 at 60 and 40 at 120 frames per second.
/// Six times over.
fn two_step_cuts(frame_rate: FrameRate, rise: usize) -> Vec<[u16; 3]> {
    let period = frame_rate.one_second.div_ceil(3);
    let mut cycle = vec![grey(0)];
    cycle.resize(rise, grey(100));
    cycle.resize(rise + 3, grey(127));
    cycle.resize(period, grey(0));
    repeated(&cycle, 6)
}

#[test]
fn a_scene_change_can_take_66_ms_from_its_first_frame_and_no_more() {
    // Each pixel has at most six transitions in a second, which rule 1
    // allows. When grey 127 comes at most 66 ms after the first frame of the
    // rise, the rise is 42.45 cd/m2: a scene change, and six of them
    // alternate within a second. One frame later, the first step is 25.49
    // cd/m2 and the second no transition, so only the falls are scene
    // changes, all in one direction, which is one run.
    for frame_rate in FRAME_RATES {
        let rising_in = |rise| {
            found_on(
                frame_rate.pair(),
                (10, 10),
                100,
                two_step_cuts(frame_rate, rise),
            )
        };
        let most = frame_rate.most_frames_of_a_change();
        assert_eq!(
            rising_in(most),
            Found::Broke(vec![Broken::SceneChanges]),
            "{frame_rate:?}"
        );
        assert_eq!(rising_in(most + 1), Found::Nothing, "{frame_rate:?}");
    }
}

#[test]
fn at_variable_frame_times_a_scene_change_can_take_66_ms_and_no_more() {
    // Every 334 ms the whole frame rises over grey 100 at 33 ms to grey 127
    // at 99 or 100 ms, 66 or 67 ms after the first frame of the rise, and
    // falls to black in one step at 150 ms. Any seven transitions span
    // 1,002 ms, so no second holds more than six, which rule 1 allows.
    let rising_over = |top: i64| {
        let (colours, times) = rising_at_milliseconds(334, top, &[(0, 150)]);
        found_in(&result_at_milliseconds(
            &video(AT_MILLISECONDS, (10, 10), 100, colours).definition(),
            &times,
        ))
    };
    assert_eq!(rising_over(99), Found::Broke(vec![Broken::SceneChanges]));
    assert_eq!(rising_over(100), Found::Nothing);
}
