//! The Trace Center's test media for luminance flashes and red flashes under
//! the broadcast standards: every definition of the seven sets gets the
//! verdict Trace's lists expect, apart from the expectations listed in
//! `NOT_MET`.

use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use psecheck_core::analysis::Analysis;
use psecheck_core::rule_set::{FlashKind, RULE_SETS, RuleSetId};
use psecheck_testgen::TraceMedia;
use psecheck_testgen::trace::{
    KindVerdicts, RuleSet as TraceRuleSet, TraceTest, Verdict as TraceVerdict,
};

use crate::support::{Fail, Pass, analyse};

/// The sets whose lists state a result under ITU-R BT.1702-3, Ofcom and ISO
/// 9241-391: every set Trace has published for the three.
const SETS: [&str; 7] = [
    "30fps_alternating_01",
    "broadcast_30fps_01",
    "broadcast_30fps_combo01",
    "broadcast_30fps_inf01",
    "broadcast_30fps_inf02",
    "broadcast_30fps_red01",
    "broadcast_30fps_red02",
];

/// The rule sets as the analysis and as Trace's lists name them, in the
/// order of `RULE_SETS`.
const RULE_SET_NAMES: [(RuleSetId, TraceRuleSet); 3] = [
    (RuleSetId::ItuRBt1702, TraceRuleSet::ItuR),
    (RuleSetId::OfcomAnnex1, TraceRuleSet::Ofcom),
    (RuleSetId::Iso9241_391, TraceRuleSet::Iso),
];

/// A listed expectation the analysis does not meet, with the reason.
struct NotMet {
    set: &'static str,
    test: &'static str,
    rule_set: TraceRuleSet,
    reason: &'static str,
}

/// The list fails this video. Its definition sets the background to
/// (64, 64, 64), 10.25 cd/m2, under pulses of (90, 90, 90), 20.45 cd/m2. The
/// step of 10.2 cd/m2 is half the critical difference, so the video has no
/// transition at all. With the background (1, 1, 1) that the set's
/// `a003tf01_f008ico01` uses, it fails as listed. So the definition is wrong,
/// not the list, and `docs/research/trace-test-media.md` has the details.
const WRONG_BACKGROUND: &str = "the definition's background leaves no transition";

const fn not_met(
    set: &'static str,
    test: &'static str,
    rule_set: TraceRuleSet,
    reason: &'static str,
) -> NotMet {
    NotMet {
        set,
        test,
        rule_set,
        reason,
    }
}

/// Every expectation of the seven sets that the analysis does not meet. The
/// tests below fail when an entry starts to agree and when a verdict that is
/// not listed here disagrees.
#[rustfmt::skip]
const NOT_MET: [NotMet; 3] = [
    not_met("broadcast_30fps_inf02", "f003tf01_f005ico01", TraceRuleSet::ItuR, WRONG_BACKGROUND),
    not_met("broadcast_30fps_inf02", "f003tf01_f005ico01", TraceRuleSet::Ofcom, WRONG_BACKGROUND),
    not_met("broadcast_30fps_inf02", "f003tf01_f005ico01", TraceRuleSet::Iso, WRONG_BACKGROUND),
];

/// One Trace test with what its list expects and what the analysis found.
pub struct TraceResult {
    pub set: String,
    pub test: String,
    /// The verdict the set's list states.
    pub expected: TraceVerdict,
    /// The verdict per kind of flash, where the set's list states it.
    pub expected_kinds: Option<KindVerdicts>,
    pub analysis: Analysis,
}

/// Every test of `SETS`, analysed once for all tests of this file and for
/// the result digest. Four threads share the 138 videos, each of which is
/// analysed on its own, so the thread count can't change a result.
pub fn results() -> &'static [TraceResult] {
    static RESULTS: OnceLock<Vec<TraceResult>> = OnceLock::new();
    RESULTS.get_or_init(|| {
        let media = TraceMedia::vendored().expect("the vendored Trace media");
        let tests: Vec<&TraceTest> = media
            .tests()
            .filter(|test| SETS.contains(&test.set()))
            .collect();
        let next = AtomicUsize::new(0);
        let mut found: Vec<(usize, TraceResult)> = thread::scope(|scope| {
            let workers: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        let mut found = Vec::new();
                        loop {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            let Some(test) = tests.get(index) else {
                                break found;
                            };
                            let definition = media.definition(test).expect("a readable definition");
                            found.push((
                                index,
                                TraceResult {
                                    set: test.set().to_owned(),
                                    test: test.name().to_owned(),
                                    expected: test.expected().verdict(),
                                    expected_kinds: test.expected().kinds(),
                                    analysis: analyse(&definition, &RULE_SETS),
                                },
                            ));
                        }
                    })
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|worker| worker.join().expect("a worker that finished"))
                .collect()
        });
        found.sort_by_key(|&(index, _)| index);
        found.into_iter().map(|(_, result)| result).collect()
    })
}

#[test]
fn the_seven_sets_hold_138_tests() {
    assert_eq!(results().len(), 138);
    let sets: BTreeSet<&str> = results().iter().map(|result| result.set.as_str()).collect();
    assert_eq!(sets, BTreeSet::from(SETS));
}

#[test]
fn every_trace_expectation_is_met_or_listed_as_not_met() {
    let mut disagreements = BTreeSet::new();
    for result in results() {
        for (id, trace_rule_set) in RULE_SET_NAMES {
            let found = result
                .analysis
                .result(id)
                .expect("a selected rule set")
                .verdict;
            let agrees = match (result.expected, found) {
                (TraceVerdict::Pass, Pass) | (TraceVerdict::Fail, Fail) => true,
                (TraceVerdict::Pass, Fail) | (TraceVerdict::Fail, Pass) => false,
            };
            if !agrees {
                disagreements.insert((result.set.as_str(), result.test.as_str(), trace_rule_set));
            }
        }
    }
    let listed: BTreeSet<_> = NOT_MET
        .iter()
        .map(|entry| (entry.set, entry.test, entry.rule_set))
        .collect();
    let unexpected: Vec<_> = disagreements.difference(&listed).collect();
    let now_agreeing: Vec<_> = listed.difference(&disagreements).collect();
    assert!(
        unexpected.is_empty(),
        "verdicts that differ from Trace's lists: {unexpected:?}"
    );
    assert!(
        now_agreeing.is_empty(),
        "expectations listed as not met that are now met, remove them from NOT_MET: {now_agreeing:?}"
    );
}

#[test]
fn every_expectation_that_is_not_met_has_a_reason_and_names_a_test() {
    for entry in &NOT_MET {
        assert_ne!(entry.reason, "");
        assert!(
            results()
                .iter()
                .any(|result| result.set == entry.set && result.test == entry.test),
            "{}/{} is not a test of the seven sets",
            entry.set,
            entry.test
        );
    }
}

/// Agreement per set and rule set: the numbers of the model in
/// `docs/research/trace-test-media.md`.
#[test]
fn agreement_per_set() {
    let agreeing = |set: &str, rule_set: RuleSetId| -> (usize, usize) {
        let of_set: Vec<_> = results()
            .iter()
            .filter(|result| result.set == set)
            .collect();
        let agree = of_set
            .iter()
            .filter(|result| {
                let found = result
                    .analysis
                    .result(rule_set)
                    .expect("a selected rule set")
                    .verdict;
                matches!(
                    (result.expected, found),
                    (TraceVerdict::Pass, Pass) | (TraceVerdict::Fail, Fail)
                )
            })
            .count();
        (agree, of_set.len())
    };
    for (rule_set, _) in RULE_SET_NAMES {
        assert_eq!(agreeing("30fps_alternating_01", rule_set), (16, 16));
        assert_eq!(agreeing("broadcast_30fps_01", rule_set), (40, 40));
        assert_eq!(agreeing("broadcast_30fps_combo01", rule_set), (14, 14));
        assert_eq!(agreeing("broadcast_30fps_inf01", rule_set), (10, 10));
        assert_eq!(agreeing("broadcast_30fps_inf02", rule_set), (9, 10));
        assert_eq!(agreeing("broadcast_30fps_red01", rule_set), (18, 18));
        assert_eq!(agreeing("broadcast_30fps_red02", rule_set), (30, 30));
    }
}

/// The combined set lists a verdict per kind of flash. A video fails for a
/// kind exactly when a failure of that kind exists.
#[test]
fn the_combined_set_fails_for_the_kinds_its_list_names() {
    let combined: Vec<_> = results()
        .iter()
        .filter(|result| result.set == "broadcast_30fps_combo01")
        .collect();
    assert_eq!(combined.len(), 14);
    for result in combined {
        let expected = result
            .expected_kinds
            .expect("the combined set lists a verdict per kind");
        for rule_set in &result.analysis.results {
            let fails_for =
                |kind: FlashKind| rule_set.failures.iter().any(|failure| failure.kind == kind);
            assert_eq!(
                fails_for(FlashKind::Luminance),
                expected.luminance == TraceVerdict::Fail,
                "luminance flashes of {}/{} under {}",
                result.set,
                result.test,
                rule_set.rule_set.standard
            );
            assert_eq!(
                fails_for(FlashKind::Red),
                expected.red == TraceVerdict::Fail,
                "red flashes of {}/{} under {}",
                result.set,
                result.test,
                rule_set.rule_set.standard
            );
        }
    }
}

/// The two red sets hold no luminance flash: every failure there is a red
/// flash.
#[test]
fn the_red_sets_fail_for_red_flashes_alone() {
    let mut failing = 0;
    for result in results()
        .iter()
        .filter(|result| result.set.starts_with("broadcast_30fps_red"))
    {
        for rule_set in &result.analysis.results {
            for failure in &rule_set.failures {
                assert_eq!(
                    failure.kind,
                    FlashKind::Red,
                    "{}/{}",
                    result.set,
                    result.test
                );
            }
        }
        failing += usize::from(result.analysis.results[0].verdict == Fail);
    }
    // 6 of the 18 videos of the first set and 10 of the 30 of the second.
    assert_eq!(failing, 16);
}

#[test]
fn the_three_rule_sets_agree_on_every_trace_video() {
    // On 8-bit sRGB at 30 frames per second the three rule sets differ in
    // nothing that can show.
    for result in results() {
        let [itu_r, ofcom, iso] = &result.analysis.results[..] else {
            panic!("three results expected");
        };
        assert_eq!(
            itu_r.verdict, ofcom.verdict,
            "{}/{}",
            result.set, result.test
        );
        assert_eq!(itu_r.verdict, iso.verdict, "{}/{}", result.set, result.test);
    }
}
