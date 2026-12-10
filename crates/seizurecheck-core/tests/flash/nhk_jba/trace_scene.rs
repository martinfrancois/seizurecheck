//! The Trace Center's experimental set for scene changes,
//! `scene_30fps_0p1rl`. Its lists name no standard, and its changes are built
//! around a threshold of 0.1 of relative luminance, which is 20 cd/m2, where
//! the guideline's rule 2 asks for more than 40 cd/m2. So the set can't say
//! whether the rule set is right. It can say whether the logic of rule 2 is
//! the one Trace expects: with Trace's threshold in place of the
//! guideline's, a video has a failure of rule 2 exactly when its list fails
//! it.

use std::sync::OnceLock;

use seizurecheck_core::analysis::{Analysis, Limit};
use seizurecheck_core::rule_set::{Comparison, NHK_JBA_2020, RuleSet, StrengthLimit};
use seizurecheck_testgen::TraceMedia;
use seizurecheck_testgen::trace::Verdict as TraceVerdict;

use crate::support::{analyse, analyse_side_by_side, analyse_with_patterns};

pub const SET: &str = "scene_30fps_0p1rl";

/// One video of the set, analysed with the rule set as it is and with
/// Trace's threshold for a scene change.
pub struct SceneResult {
    pub test: String,
    pub expected: TraceVerdict,
    pub analysis: Analysis,
    pub with_traces_threshold: Analysis,
}

/// The rule set with a scene change from 20 cd/m2 on: 0.1 of the relative
/// luminance of sRGB content on a screen with white at 200 cd/m2.
fn with_traces_threshold() -> RuleSet {
    let mut rule_set = NHK_JBA_2020;
    let scene_change = rule_set
        .scene_change
        .as_mut()
        .expect("the rule set has a rule for scene changes");
    scene_change.strength = StrengthLimit {
        change_cd_m2: 20,
        comparison: Comparison::OrMore,
        bright_state_share: None,
    };
    rule_set
}

/// Every video of the set, analysed once for the tests of this file and for
/// the result digest.
pub fn results() -> &'static [SceneResult] {
    static RESULTS: OnceLock<Vec<SceneResult>> = OnceLock::new();
    RESULTS.get_or_init(|| {
        let media = TraceMedia::vendored().expect("the vendored Trace media");
        let tests: Vec<_> = media.tests().filter(|test| test.set() == SET).collect();
        let threshold = with_traces_threshold();
        analyse_side_by_side(&tests, |&test| {
            let definition = media.definition(test).expect("a readable definition");
            SceneResult {
                test: test.name().to_owned(),
                expected: test.expected().verdict(),
                analysis: analyse_with_patterns(&definition, &[NHK_JBA_2020]),
                with_traces_threshold: analyse(&definition, &[threshold]),
            }
        })
    })
}

fn breaks_rule_2(analysis: &Analysis) -> bool {
    analysis.results[0]
        .failures
        .iter()
        .any(|failure| failure.limit == Limit::SceneChanges)
}

#[test]
fn the_set_holds_12_videos_of_which_4_are_listed_as_failing() {
    assert_eq!(results().len(), 12);
    let failing = results()
        .iter()
        .filter(|result| result.expected == TraceVerdict::Fail)
        .count();
    assert_eq!(failing, 4);
}

#[test]
fn with_traces_threshold_rule_2_fails_exactly_the_videos_the_list_fails() {
    for result in results() {
        assert_eq!(
            breaks_rule_2(&result.with_traces_threshold),
            result.expected == TraceVerdict::Fail,
            "{SET}/{}",
            result.test
        );
    }
}

#[test]
fn with_the_guidelines_threshold_no_video_of_the_set_breaks_rule_2() {
    // No video of the set has more than two changes above 40 cd/m2, and
    // rule 2 allows three scene changes within a second. The largest change
    // of the set is 0.210 of relative luminance, 42.0 cd/m2.
    for result in results() {
        assert!(!breaks_rule_2(&result.analysis), "{SET}/{}", result.test);
    }
}
