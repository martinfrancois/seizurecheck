//! The one-second window and the 66 ms lookback at every rate of
//! `FRAME_RATES`, on every kind of content of `CONTENTS`, and at variable
//! frame times. Both are measured on exact frame times, so the same rule
//! gives another number of frames at each rate, and at 24,000/1,001 and 25
//! frames per second a second ends between two frames.
//!
//! Of the five rule sets these tests read, only the Trace Center's proposal
//! limits a luminance transition to 66 ms. The others count a change between
//! turning points however long it takes, see
//! `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`.

use seizurecheck_core::rule_set::{FlashKind, RULE_SETS, RuleSetId};
use seizurecheck_testgen::{FRAME_RATES, FrameRate};

use crate::support::{
    ALL_FAIL, ALL_PASS, AT_MILLISECONDS, BLACK, CONTENTS, Content, Fail, Pass, Verdicts, Video,
    WHITE, analyse, changing_at_milliseconds, grey, repeated, toggling, verdicts_at_milliseconds,
};

/// The five verdicts when only the Trace Center's proposal, with its 66 ms, passes.
const ONLY_THE_PROPOSAL_PASSES: Verdicts = [Fail, Fail, Fail, Fail, Pass];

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
/// first. No four of the five steps add up to more than 18.98 cd/m2.
const RISE_IN_FIVE_STEPS: [u16; 6] = [108, 115, 122, 129, 135, 141];
const RISE_IN_SIX_STEPS: [u16; 7] = [108, 114, 120, 125, 131, 136, 141];
const RISE_IN_SEVEN_STEPS: [u16; 8] = [108, 113, 118, 123, 128, 133, 137, 141];
/// Eight steps, 20.84 cd/m2 in all.
const RISE_IN_EIGHT_STEPS: [u16; 9] = [108, 112, 117, 121, 124, 128, 132, 135, 138];
/// Nine steps to the same grey, and no eight of them add up to more than
/// 19.05 cd/m2: the first step is 1.79 cd/m2 and the last 2.37.
const RISE_IN_NINE_STEPS: [u16; 10] = [108, 111, 114, 118, 121, 125, 129, 132, 135, 138];

/// The rises of one to nine steps, in that order.
const RISES: [&[u16]; 9] = [
    &RISE_IN_ONE_STEP,
    &RISE_IN_TWO_STEPS,
    &RISE_IN_THREE_STEPS,
    &RISE_IN_FOUR_STEPS,
    &RISE_IN_FIVE_STEPS,
    &RISE_IN_SIX_STEPS,
    &RISE_IN_SEVEN_STEPS,
    &RISE_IN_EIGHT_STEPS,
    &RISE_IN_NINE_STEPS,
];

// The lookback runs on 8-bit sRGB only. It is a time, and the content
// changes only how bright each step is; the rises above are steps of sRGB
// greys that need 20 cd/m2 from more than one frame. Each kind of content
// has its own tests of the critical difference.

#[test]
fn under_the_proposal_a_rise_counts_up_to_66_ms_after_its_first_frame_and_one_frame_later_does_not()
{
    // The 66 ms start at the first frame of the rise, so a rise can take one
    // frame more than there are frames within 66 ms: two frames at 24 to 30
    // frames per second, where the second comes 33.3 to 41.7 ms after the
    // first and a third 66.67 to 83.4 ms after it. Four at 50 to 60, where
    // the fourth comes 50 to 60 ms after the first and a fifth 66.67 to
    // 80 ms. Eight at 120, where the eighth comes 58.33 ms after the first
    // and a ninth 66.67 ms.
    //
    // At 30,000/1,001, 30, 60,000/1,001, 60 and 120 frames per second the
    // passing rise reaches its top 66.67 or 66.73 ms after its first frame,
    // less than a millisecond over the 66 ms of ADR 0194. These pairs test
    // where that limit falls on whole frames; the other limits are tested on
    // changes between neighbouring frames, so they do not depend on it.
    for frame_rate in FRAME_RATES {
        let most = frame_rate.most_frames_of_a_change();
        for steps in 1..=most {
            assert_eq!(
                sawtooth(frame_rate.pair(), RISES[steps - 1]),
                ALL_FAIL,
                "{steps} steps at {frame_rate:?}"
            );
        }
        // The other rule sets count the slower rise too.
        assert_eq!(
            sawtooth(frame_rate.pair(), RISES[most]),
            ONLY_THE_PROPOSAL_PASSES,
            "{frame_rate:?}"
        );
    }
}

/// Eight rises 200 ms apart, each with the greys of `rise` at the
/// milliseconds of `after` from its start, and a fall back in one step at
/// the start of the next.
fn rises_at_milliseconds(rise: &[u16], after: &[i64]) -> Verdicts {
    let (colours, times): (Vec<[u16; 3]>, Vec<i64>) = (0..8)
        .flat_map(|cycle| {
            rise.iter()
                .zip(after)
                .map(move |(&level, &after)| (grey(level), 200 * cycle + after))
        })
        .chain([(grey(rise[0]), 1_600)])
        .unzip();
    verdicts_at_milliseconds(
        &Video::full_frame(AT_MILLISECONDS, colours).definition(),
        &times,
    )
}

#[test]
fn under_the_proposal_at_variable_frame_times_a_rise_counts_66_ms_after_its_first_frame_and_not_67()
{
    // The first step of the rise is shown 33 ms after the start, and the
    // second 66 or 67 ms after the first step.
    assert_eq!(
        rises_at_milliseconds(&RISE_IN_TWO_STEPS, &[0, 33, 99]),
        ALL_FAIL
    );
    assert_eq!(
        rises_at_milliseconds(&RISE_IN_TWO_STEPS, &[0, 33, 100]),
        ONLY_THE_PROPOSAL_PASSES
    );
}

#[test]
fn the_proposals_66_ms_start_at_the_first_frame_of_the_rise_however_long_the_frame_before_was_shown()
 {
    // The grey before the rise stays on screen for 100 ms. The rise takes
    // 66 ms from its first frame, so it counts, and with 67 ms it does not.
    assert_eq!(
        rises_at_milliseconds(&RISE_IN_TWO_STEPS, &[0, 100, 166]),
        ALL_FAIL
    );
    assert_eq!(
        rises_at_milliseconds(&RISE_IN_TWO_STEPS, &[0, 100, 167]),
        ONLY_THE_PROPOSAL_PASSES
    );
    // It is a time and no number of frames: three steps within the 66 ms
    // count too.
    assert_eq!(
        rises_at_milliseconds(&RISE_IN_THREE_STEPS, &[0, 100, 133, 166]),
        ALL_FAIL
    );
    assert_eq!(
        rises_at_milliseconds(&RISE_IN_THREE_STEPS, &[0, 100, 133, 167]),
        ONLY_THE_PROPOSAL_PASSES
    );
}

#[test]
fn below_15_frames_per_second_a_change_between_two_frames_still_counts() {
    // At 10 frames per second the frame before is 100 ms old. A change
    // between two frames takes no time on a screen, so it counts at any
    // frame rate: seven transitions in 0.6 s.
    let colours = toggling(BLACK, WHITE, &[1, 2, 3, 4, 5, 6, 7], 30);
    assert_eq!(Video::full_frame((10, 1), colours).verdicts(), ALL_FAIL);
    // Six transitions in a second and a seventh exactly one second after the
    // first.
    let colours = toggling(BLACK, WHITE, &[1, 2, 3, 4, 5, 6, 11], 30);
    assert_eq!(Video::full_frame((10, 1), colours).verdicts(), ALL_PASS);
}

#[test]
fn below_15_frames_per_second_a_rise_over_two_frames_does_not_count_under_the_proposal() {
    // The second frame of the rise comes 100 ms after the first.
    assert_eq!(
        sawtooth((10, 1), &RISE_IN_TWO_STEPS),
        ONLY_THE_PROPOSAL_PASSES
    );
    assert_eq!(sawtooth((10, 1), &RISE_IN_ONE_STEP), ALL_FAIL);
}

/// The frames of the decoder fixtures `*-bursts-at-100.*`, `*-bursts-at-120000-over-1001.*` and
/// `*-bursts-at-120.*` of `generate.sh`, given to the analysis at their rate: the whole frame
/// changes between black and white in two bursts of seven transitions. The first burst spans the
/// frames of one second and passes the flash count; the second spans one frame less and fails it
/// at its seventh transition. The NHK/JBA guideline also counts each of these changes as a scene
/// change and allows three a second, so under it each burst fails from its fourth change on, until
/// the last frame within one second of the fourth change from the end. The command must report the
/// same frames for the files, see `crates/seizurecheck-cli/tests/frame_rates.rs`.
#[test]
fn the_bursts_of_the_decoder_fixtures_above_60_frames_per_second_fail_in_their_second_burst() {
    for (frame_rate, changes, frames, seventh, scene_changes) in [
        (
            (100, 1),
            [
                10, 26, 42, 58, 74, 90, 110, 220, 236, 252, 268, 284, 300, 319,
            ],
            349,
            319,
            [(58, 157), (268, 348)],
        ),
        (
            (120_000, 1001),
            [
                10, 30, 50, 70, 90, 110, 130, 260, 280, 300, 320, 340, 360, 379,
            ],
            409,
            379,
            [(70, 189), (320, 408)],
        ),
        (
            (120, 1),
            [
                10, 30, 50, 70, 90, 110, 130, 260, 280, 300, 320, 340, 360, 379,
            ],
            409,
            379,
            [(70, 189), (320, 408)],
        ),
    ] {
        let colours = toggling(BLACK, WHITE, &changes, frames);
        let analysis = analyse(
            &Video::full_frame(frame_rate, colours).definition(),
            &RULE_SETS,
        );
        assert_eq!(analysis.results.len(), 6, "{frame_rate:?}");
        for result in &analysis.results {
            let at = format!("{} at {frame_rate:?}", result.rule_set.standard);
            assert_eq!(result.verdict, Fail, "{at}");
            let found: Vec<_> = result
                .failures
                .iter()
                .map(|failure| (failure.kind, failure.start.frame, failure.end.frame))
                .collect();
            let mut expected = Vec::new();
            if result.rule_set.id == RuleSetId::NhkJba {
                expected.push((FlashKind::Luminance, scene_changes[0].0, scene_changes[0].1));
                expected.push((FlashKind::Luminance, scene_changes[1].0, scene_changes[1].1));
            }
            expected.push((FlashKind::Luminance, seventh, seventh));
            assert_eq!(found, expected, "{at}");
        }
    }
}
