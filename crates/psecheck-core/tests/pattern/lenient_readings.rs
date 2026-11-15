//! The lenient readings of the pattern rule that psecheck evaluates: leaving the rule out where
//! its numbers come from outside its text, a breach of a recommendation as a warning, most of the
//! screen as more than half of the frame, and the changing tiles kept apart from the stationary
//! limit, see `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.

use psecheck_core::analysis::{RuleSetResult, Verdict};
use psecheck_core::pattern::PatternKind;
use psecheck_core::rule_set::{ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet};
use psecheck_testgen::pattern::{Motion, Pattern, Shape};

use crate::support::{Layered, layer, upright_stripes};

/// What the lenient readings do to one pattern failure: its kind, the ids of the
/// interpretations it rests on, and whether all evaluated readings together remove it.
type Outcome = (PatternKind, Vec<&'static str>, bool);

/// The outcome of each pattern failure of `result`, each different one once, with the result's
/// verdict under the lenient readings. The result must fail.
fn outcomes(result: &RuleSetResult) -> (Vec<Outcome>, Verdict) {
    assert_eq!(
        result.verdict,
        Verdict::Fail,
        "{}",
        result.rule_set.id.as_str()
    );
    let mut outcomes: Vec<Outcome> = Vec::new();
    let failures = result
        .pattern
        .as_ref()
        .map_or(&[][..], |pattern| &pattern.failures[..]);
    for failure in failures {
        let rests_on = result
            .rests_on(failure.lenient)
            .map(|interpretation| interpretation.id)
            .collect();
        let outcome = (failure.kind, rests_on, failure.lenient.removed_together);
        if !outcomes.contains(&outcome) {
            outcomes.push(outcome);
        }
    }
    (outcomes, result.verdict_under_lenient_readings)
}

/// The outcomes of `video` under each rule set with a pattern rule, in the order given.
fn under(video: impl Fn() -> Layered, rule_sets: &[RuleSet]) -> Vec<(Vec<Outcome>, Verdict)> {
    rule_sets
        .iter()
        .map(|&rule_set| outcomes(&video().analysis(&[rule_set]).results[0]))
        .collect()
}

const FOUR_RULE_SETS: &str = "four-rule-sets-judge-patterns";
const NHK_JBA_NUMBERS: &str = "nhk-jba-pattern-numbers-from-itu-r";
const RECOMMENDATION: &str = "pattern-recommendation-is-a-failure";
const CHANGING_TILES: &str = "changing-tiles-count-toward-the-stationary-limit";

#[test]
fn a_pattern_over_the_whole_frame_rests_on_the_rule_where_its_numbers_come_from_elsewhere() {
    // Stripes over the whole frame are over every limit. ITU-R and NHK/JBA take their numbers
    // from outside their rules, and ISO's clause is a recommendation. Ofcom states its numbers,
    // so its failure remains.
    let stripes = || {
        Layered::half_hd(
            16,
            vec![layer(upright_stripes(10, 255, 0), Shape::Full, None)],
        )
    };
    let stationary = |rests_on: Vec<&'static str>| {
        let removed = !rests_on.is_empty();
        (
            vec![(PatternKind::Stationary, rests_on, removed)],
            if removed {
                Verdict::Pass
            } else {
                Verdict::Fail
            },
        )
    };
    assert_eq!(
        under(
            stripes,
            &[ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020]
        ),
        [
            stationary(vec![FOUR_RULE_SETS]),
            stationary(vec![]),
            stationary(vec![RECOMMENDATION]),
            stationary(vec![FOUR_RULE_SETS]),
        ]
    );
}

#[test]
fn a_pattern_over_less_than_half_of_the_frame_rests_on_nhk_jbas_numbers_too() {
    // Stripes over 45% of the frame: over ITU-R's 40%, which NHK/JBA takes, and not over most of
    // the screen.
    let stripes = || {
        Layered::half_hd(
            16,
            vec![layer(
                upright_stripes(10, 255, 0),
                Shape::Rect {
                    x: 0,
                    y: 0,
                    w: 432,
                    h: 540,
                },
                None,
            )],
        )
    };
    assert_eq!(
        under(stripes, &[NHK_JBA_2020]),
        [(
            vec![(
                PatternKind::Stationary,
                vec![FOUR_RULE_SETS, NHK_JBA_NUMBERS],
                true
            )],
            Verdict::Pass
        )]
    );
}

#[test]
fn turning_spokes_fail_the_stationary_limit_only_with_their_changing_tiles() {
    // The spokes of `spokes_that_turn_at_one_period_a_second_are_partly_changing`: 37.3% of the
    // frame in changing tiles, over the changing limit of 25%, and 57.8% with the stationary
    // ones, over the stationary limit of 40%. Without the changing tiles the stationary ones
    // hold 20.5%. Under Ofcom, whose text states its numbers, the changing failure remains under
    // every evaluated reading.
    let turning = || {
        Layered::hd(
            45,
            vec![layer(
                Pattern::Radial {
                    cx: 960,
                    cy: 540,
                    spokes: 60,
                    light: 255,
                    dark: 0,
                },
                Shape::Full,
                Some(Motion::Drift { num: 64, den: 15 }),
            )],
        )
    };
    assert_eq!(
        under(turning, &[OFCOM_ANNEX_1]),
        [(
            vec![
                (PatternKind::Stationary, vec![CHANGING_TILES], true),
                (PatternKind::Changing, vec![], false),
            ],
            Verdict::Fail
        )]
    );
}
