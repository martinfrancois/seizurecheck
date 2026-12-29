//! What each rule set's result holds for a stationary pattern over the whole frame: ITU-R, Ofcom,
//! ISO and NHK/JBA fail with a stationary pattern and no flash, and WCAG 2.3.1 and the Trace
//! Center 2024 proposal, whose texts have no pattern rule, hold no pattern result and pass.

use seizurecheck_core::analysis::Verdict;
use seizurecheck_core::pattern::PatternKind;
use seizurecheck_core::rule_set::{ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, RULE_SETS};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::pattern::Shape;

use crate::support::{Layered, layer, upright_stripes};

/// The kind, the clause and the recommendation flag of each pattern failure, where a rule set
/// has a pattern rule.
type PatternFailures<'a> = Option<Vec<(PatternKind, &'a str, bool)>>;

#[test]
fn a_stationary_pattern_fails_the_rule_sets_with_a_pattern_rule_only() {
    let stripes = layer(upright_stripes(20, 255, 0), Shape::Full, None);
    let analysis = Layered::hd(16, vec![stripes]).analysis(&RULE_SETS);

    let found: Vec<(&str, Verdict, usize, PatternFailures)> = analysis
        .results
        .iter()
        .map(|result| {
            let pattern = result.pattern.as_ref().map(|pattern| {
                pattern
                    .failures
                    .iter()
                    .map(|failure| (failure.kind, failure.clause, failure.recommendation))
                    .collect()
            });
            (
                result.rule_set.id.as_str(),
                result.verdict,
                result.failures.len(),
                pattern,
            )
        })
        .collect();
    let itu_clause = "Annex 1, Guideline 2, with the numbers of Attachment 1 to Annex 1";
    assert_eq!(
        found,
        [
            ("wcag-2-2-sc-2-3-1", Verdict::Pass, 0, None),
            ("trace-2024", Verdict::Pass, 0, None),
            (
                "iso-9241-391-2016",
                Verdict::Fail,
                0,
                Some(vec![(PatternKind::Stationary, "5.3", true)])
            ),
            (
                "itu-r-bt1702-3",
                Verdict::Fail,
                0,
                Some(vec![(PatternKind::Stationary, itu_clause, false)])
            ),
            (
                "ofcom-2017",
                Verdict::Fail,
                0,
                Some(vec![(
                    PatternKind::Stationary,
                    "Annex 1, paragraphs 5 and 5.1",
                    false
                )])
            ),
            (
                "nhk-jba-2020",
                Verdict::Fail,
                0,
                Some(vec![(
                    PatternKind::Stationary,
                    "rule 3, with the numbers of ITU-R BT.1702-3",
                    false
                )])
            ),
        ]
    );
}

#[test]
fn a_verdict_under_nhk_jba_relies_on_the_numbers_of_itu_r() {
    let stripes = layer(upright_stripes(20, 255, 0), Shape::Full, None);
    let analysis = Layered::hd(16, vec![stripes]).analysis(&[ITU_R_BT1702_3, NHK_JBA_2020]);
    let relies = |index: usize| {
        analysis.results[index]
            .interpretations
            .iter()
            .any(|interpretation| interpretation.id == "nhk-jba-pattern-numbers-from-itu-r")
    };
    assert_eq!([relies(0), relies(1)], [false, true]);
}

/// A pattern failure names the distances it was seen from: the default's, or the default's
/// distances at a size shown at.
#[test]
fn a_pattern_failure_at_a_size_shown_at_names_its_distances() {
    let ids = |viewing_condition| -> Vec<&'static str> {
        let stripes = layer(upright_stripes(20, 255, 0), Shape::Full, None);
        let analysis =
            Layered::hd(16, vec![stripes]).analysis_under(viewing_condition, &[ISO_9241_391]);
        assert_eq!(analysis.results[0].verdict, Verdict::Fail);
        analysis.results[0]
            .interpretations
            .iter()
            .map(|interpretation| interpretation.id)
            .collect()
    };
    let shown_at = ids(ViewingCondition::shown_at(1920, 1080).expect("a size above 0"));
    assert!(
        shown_at.contains(&"pattern-distance-at-a-size-shown-at"),
        "{shown_at:?}"
    );
    assert!(
        !shown_at.contains(&"pattern-default-viewing-distance"),
        "{shown_at:?}"
    );
    let default = ids(ViewingCondition::Default);
    assert!(
        default.contains(&"pattern-default-viewing-distance"),
        "{default:?}"
    );
    assert!(
        !default.contains(&"pattern-distance-at-a-size-shown-at"),
        "{default:?}"
    );
}
