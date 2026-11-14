//! The synthetic set of the pattern model: every test gives its expected verdict under ITU-R,
//! Ofcom, ISO and NHK/JBA, and raises the warnings it names.

use psecheck_core::analysis::{Analysis, RuleSetResult};
use psecheck_core::pattern::PatternWarningKind;
use psecheck_core::viewing_condition::ViewingCondition;
use psecheck_testgen::pattern::{ExpectedWarning, PatternSet, PatternTest};
use psecheck_testgen::trace::Verdict;

use crate::support::{
    WITH_A_PATTERN_RULE, analyse_frames, core_frame, on_four_threads, pattern_failed, warning_kinds,
};

fn analyse(test: &PatternTest) -> Analysis {
    let viewing_condition = test.viewing.map_or(ViewingCondition::Default, |viewing| {
        ViewingCondition::stated(
            viewing.screen_width_mm,
            viewing.screen_height_mm,
            viewing.viewing_distance_mm,
        )
        .expect("a screen of the set")
    });
    let frames = test
        .frames()
        .unwrap_or_else(|error| panic!("{}: {error}", test.id))
        .map(core_frame);
    analyse_frames(viewing_condition, frames, &WITH_A_PATTERN_RULE)
}

fn expected_kind(warning: ExpectedWarning) -> PatternWarningKind {
    match warning {
        ExpectedWarning::PatternsAddUp => PatternWarningKind::PatternsAddUp,
        ExpectedWarning::UncountedPattern => PatternWarningKind::UncountedPattern,
        ExpectedWarning::Flowing => PatternWarningKind::FlowingPattern,
        ExpectedWarning::Short => PatternWarningKind::ShortPattern,
    }
}

/// The warnings `test` names that `result` did not raise. Every rule set raises them, except
/// that the pattern model raises the short-pattern warning under ITU-R, Ofcom and NHK/JBA only:
/// ISO 9241-391 states the time on screen itself.
fn missing_warnings<'a>(
    test: &PatternTest,
    result: &'a RuleSetResult,
) -> Vec<(&'a str, PatternWarningKind)> {
    let id = result.rule_set.id.as_str();
    let raised = warning_kinds(result.pattern.as_ref());
    test.warns
        .iter()
        .map(|&warning| expected_kind(warning))
        .filter(|&kind| !(kind == PatternWarningKind::ShortPattern && id == "iso-9241-391"))
        .filter(|kind| !raised.contains(kind))
        .map(|kind| (id, kind))
        .collect()
}

/// What one test gave, in words, when it differs from what it should give.
fn mismatch(test: &PatternTest) -> Option<String> {
    let analysis = analyse(test);
    let expected = [
        test.expect.itu,
        test.expect.ofcom,
        test.expect.iso,
        test.expect.nhk,
    ];
    let found: Vec<Verdict> = analysis
        .results
        .iter()
        .map(|result| {
            if pattern_failed(result.pattern.as_ref()) {
                Verdict::Fail
            } else {
                Verdict::Pass
            }
        })
        .collect();
    let missing: Vec<(&str, PatternWarningKind)> = analysis
        .results
        .iter()
        .flat_map(|result| missing_warnings(test, result))
        .collect();
    (found != expected || !missing.is_empty()).then(|| {
        format!(
            "{}: verdicts ITU-R, Ofcom, ISO, NHK/JBA {found:?}, expected {expected:?}; missing warnings {missing:?}",
            test.id
        )
    })
}

#[test]
fn every_test_of_the_set_gives_its_expected_verdicts_and_warnings() {
    let set = PatternSet::synthetic().expect("the set reads");
    let mismatches: Vec<String> = on_four_threads(set.tests(), mismatch)
        .into_iter()
        .flatten()
        .collect();
    assert!(
        mismatches.is_empty(),
        "{} of {} tests differ:\n{}",
        mismatches.len(),
        set.tests().len(),
        mismatches.join("\n")
    );
}
