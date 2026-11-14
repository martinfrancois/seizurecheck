//! What each rule set's result holds for a stationary pattern over the whole frame: ITU-R, Ofcom and
//! ISO fail with a stationary pattern and no flash, and WCAG 2.3.1 and the Trace Center 2024
//! proposal, whose texts have no pattern rule, hold no pattern result and pass. So does the
//! NHK/JBA guideline, whose pattern rule psecheck does not check yet.

use psecheck_core::analysis::Verdict;
use psecheck_core::pattern::PatternKind;
use psecheck_core::rule_set::RULE_SETS;
use psecheck_testgen::pattern::Shape;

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
            (
                "itu-r-bt1702-3",
                Verdict::Fail,
                0,
                Some(vec![(PatternKind::Stationary, itu_clause, false)])
            ),
            (
                "ofcom-annex-1",
                Verdict::Fail,
                0,
                Some(vec![(
                    PatternKind::Stationary,
                    "Annex 1, paragraphs 5 and 5.1",
                    false
                )])
            ),
            ("wcag-2-3-1", Verdict::Pass, 0, None),
            (
                "iso-9241-391",
                Verdict::Fail,
                0,
                Some(vec![(PatternKind::Stationary, "5.3.1", true)])
            ),
            ("trace-2024", Verdict::Pass, 0, None),
            ("nhk-jba-2020", Verdict::Pass, 0, None),
        ]
    );
}
