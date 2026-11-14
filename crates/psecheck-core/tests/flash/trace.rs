//! The Trace Center's test media for luminance flashes and red flashes:
//! every definition of the sets below gets the flash verdict Trace's lists
//! expect under every rule set its set applies to, apart from the
//! expectations listed in `NOT_MET`. The lists are about flashes, so the
//! verdict compared is that of the flash check alone. The lists state no
//! result for the NHK/JBA guideline. It is analysed on the videos for the
//! broadcast standards all the same, and the result digest pins what it
//! finds there.

use std::collections::BTreeSet;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use psecheck_core::analysis::{Analysis, RuleSetResult};
use psecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet, RuleSetId,
    TRACE_2024, WCAG_2_3_1,
};
use psecheck_testgen::TraceMedia;
use psecheck_testgen::trace::{
    KindVerdicts, RuleSet as TraceRuleSet, TraceTest, Verdict as TraceVerdict,
};

use crate::support::{Fail, Pass, analyse_with_patterns, flash_verdict};

/// The sets whose lists state a result for luminance flashes or red
/// flashes: every set Trace has published for the five rule sets. The first
/// applies to all five, the `broadcast` sets to ITU-R BT.1702-3, Ofcom and
/// ISO 9241-391, the `wcagc` sets to WCAG, and the `trace24` sets to the
/// Trace Center 2024 proposal.
const SETS: [&str; 17] = [
    "30fps_alternating_01",
    "broadcast_30fps_01",
    "broadcast_30fps_combo01",
    "broadcast_30fps_inf01",
    "broadcast_30fps_inf02",
    "broadcast_30fps_red01",
    "broadcast_30fps_red02",
    "trace24_30fps_01",
    "trace24_30fps_area_combo01",
    "trace24_30fps_combo01",
    "trace24_30fps_inf01",
    "trace24_30fps_red01",
    "trace24_30fps_red02",
    "trace24_30fps_sync01",
    "wcagc_30fps_area01",
    "wcagc_30fps_area02",
    "wcagc_30fps_area03",
];

/// The rule sets as the analysis and as Trace's lists name them, in the
/// order of `RULE_SETS`.
const RULE_SET_NAMES: [(RuleSet, TraceRuleSet); 5] = [
    (ITU_R_BT1702_3, TraceRuleSet::ItuR),
    (OFCOM_ANNEX_1, TraceRuleSet::Ofcom),
    (WCAG_2_3_1, TraceRuleSet::Wcag),
    (ISO_9241_391, TraceRuleSet::Iso),
    (TRACE_2024, TraceRuleSet::Trace2024),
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

/// The list fails this video for an area above 25% of a 341 by 256 window.
/// Its mask, `f011_on_341x256` or `f012_on_341x256`, has 21,282 or 21,402
/// pixels, and a quarter of the window is 21,824. The video stays below the
/// limit, so the mask is wrong, not the list.
const MASK_BELOW_A_QUARTER: &str = "the mask covers less than 25% of a window";

/// The list passes this video on its count. Its pattern `cr013alt` has the
/// first pulse three frames later than the pattern the name stands for, so
/// seven transitions span 27 frames, on an area above 25% of a window. The
/// video fails on its count.
const PATTERN_WITH_A_LATE_FIRST_PULSE: &str = "the pattern has seven transitions within a second";

/// The list has the results of these two videos the wrong way round. The
/// set's README, the file names and the expected results inside the
/// definitions all say the opposite of the list, and so does the analysis.
const ROWS_SWAPPED_IN_THE_LIST: &str = "the list swaps the results of two videos";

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

/// Every expectation of the sets that the analysis does not meet. The tests
/// below fail when an entry starts to agree and when a verdict that is not
/// listed here disagrees.
#[rustfmt::skip]
const NOT_MET: [NotMet; 11] = [
    not_met("broadcast_30fps_inf02", "f003tf01_f005ico01", TraceRuleSet::ItuR, WRONG_BACKGROUND),
    not_met("broadcast_30fps_inf02", "f003tf01_f005ico01", TraceRuleSet::Ofcom, WRONG_BACKGROUND),
    not_met("broadcast_30fps_inf02", "f003tf01_f005ico01", TraceRuleSet::Iso, WRONG_BACKGROUND),
    not_met("trace24_30fps_inf01", "f003cr013a_a004fr013", TraceRuleSet::Trace2024, PATTERN_WITH_A_LATE_FIRST_PULSE),
    not_met("trace24_30fps_inf01", "f011cr013a_f007cr013", TraceRuleSet::Trace2024, PATTERN_WITH_A_LATE_FIRST_PULSE),
    not_met("trace24_30fps_sync01", "05m70f007_05n30ff007", TraceRuleSet::Trace2024, ROWS_SWAPPED_IN_THE_LIST),
    not_met("trace24_30fps_sync01", "05m90f033_05n10f033", TraceRuleSet::Trace2024, ROWS_SWAPPED_IN_THE_LIST),
    not_met("wcagc_30fps_area01", "f011f014", TraceRuleSet::Wcag, MASK_BELOW_A_QUARTER),
    not_met("wcagc_30fps_area02", "f012fr014", TraceRuleSet::Wcag, MASK_BELOW_A_QUARTER),
    not_met("wcagc_30fps_area03", "f011f005", TraceRuleSet::Wcag, MASK_BELOW_A_QUARTER),
    not_met("wcagc_30fps_area03", "f012fr013", TraceRuleSet::Wcag, MASK_BELOW_A_QUARTER),
];

/// One Trace test with what its list expects and what the analysis found.
pub struct TraceResult {
    pub set: String,
    pub test: String,
    /// The verdict the set's list states.
    pub expected: TraceVerdict,
    /// The verdict per kind of flash, where the set's list states it.
    pub expected_kinds: Option<KindVerdicts>,
    /// The rule sets the set's list applies to, as Trace names them and in
    /// the order of the first results of `analysis`.
    pub rule_sets: Vec<TraceRuleSet>,
    /// The results of those rule sets and, after them, the result of the
    /// NHK/JBA guideline on the videos for ITU-R BT.1702-3.
    pub analysis: Analysis,
}

impl TraceResult {
    /// The results of the rule sets the set's list applies to.
    fn listed(&self) -> &[RuleSetResult] {
        &self.analysis.results[..self.rule_sets.len()]
    }

    /// Whether the analysis found the listed verdict under each rule set the
    /// list applies to.
    fn agreement(&self) -> impl Iterator<Item = (TraceRuleSet, bool)> {
        self.rule_sets
            .iter()
            .zip(self.listed())
            .map(|(&rule_set, result)| {
                let agrees = matches!(
                    (self.expected, flash_verdict(result)),
                    (TraceVerdict::Pass, Pass) | (TraceVerdict::Fail, Fail)
                );
                (rule_set, agrees)
            })
    }
}

/// Analyses `test` against the rule sets its set applies to. A video for
/// ITU-R BT.1702-3 is also analysed against the NHK/JBA guideline, which
/// shares part of its limits and of its work.
fn result_of(media: &TraceMedia, test: &TraceTest) -> TraceResult {
    let (mut rule_sets, names): (Vec<RuleSet>, Vec<TraceRuleSet>) = RULE_SET_NAMES
        .into_iter()
        .filter(|&(_, name)| test.verdict(name).is_some())
        .unzip();
    if names.contains(&TraceRuleSet::ItuR) {
        rule_sets.push(NHK_JBA_2020);
    }
    let definition = media.definition(test).expect("a readable definition");
    TraceResult {
        set: test.set().to_owned(),
        test: test.name().to_owned(),
        expected: test.expected().verdict(),
        expected_kinds: test.expected().kinds(),
        rule_sets: names,
        analysis: analyse_with_patterns(&definition, &rule_sets),
    }
}

/// Every test of `SETS`, analysed once for all tests of this file and for
/// the result digest. Four threads share the videos, each of which is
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
                            found.push((index, result_of(&media, test)));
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
fn the_seventeen_sets_hold_334_tests() {
    assert_eq!(results().len(), 334);
    let sets: BTreeSet<&str> = results().iter().map(|result| result.set.as_str()).collect();
    assert_eq!(sets, BTreeSet::from(SETS));
}

#[test]
fn every_trace_expectation_is_met_or_listed_as_not_met() {
    let mut disagreements = BTreeSet::new();
    for result in results() {
        for (rule_set, agrees) in result.agreement() {
            if !agrees {
                disagreements.insert((result.set.as_str(), result.test.as_str(), rule_set));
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
            results().iter().any(|result| result.set == entry.set
                && result.test == entry.test
                && result.rule_sets.contains(&entry.rule_set)),
            "{}/{} is not a test of the sets for {:?}",
            entry.set,
            entry.test,
            entry.rule_set
        );
    }
}

/// How many of a set's tests get the listed verdict under `rule_set`, and
/// how many tests the set has.
fn agreeing(set: &str, rule_set: TraceRuleSet) -> (usize, usize) {
    let of_set: Vec<bool> = results()
        .iter()
        .filter(|result| result.set == set)
        .flat_map(TraceResult::agreement)
        .filter(|&(name, _)| name == rule_set)
        .map(|(_, agrees)| agrees)
        .collect();
    (
        of_set.iter().filter(|&&agrees| agrees).count(),
        of_set.len(),
    )
}

/// Agreement per set and rule set: the numbers of the model in
/// `docs/research/trace-test-media.md`.
#[test]
fn agreement_per_set() {
    for broadcast in [TraceRuleSet::ItuR, TraceRuleSet::Ofcom, TraceRuleSet::Iso] {
        assert_eq!(agreeing("30fps_alternating_01", broadcast), (16, 16));
        assert_eq!(agreeing("broadcast_30fps_01", broadcast), (40, 40));
        assert_eq!(agreeing("broadcast_30fps_combo01", broadcast), (14, 14));
        assert_eq!(agreeing("broadcast_30fps_inf01", broadcast), (10, 10));
        assert_eq!(agreeing("broadcast_30fps_inf02", broadcast), (9, 10));
        assert_eq!(agreeing("broadcast_30fps_red01", broadcast), (18, 18));
        assert_eq!(agreeing("broadcast_30fps_red02", broadcast), (30, 30));
    }
    let wcag = TraceRuleSet::Wcag;
    assert_eq!(agreeing("30fps_alternating_01", wcag), (16, 16));
    assert_eq!(agreeing("wcagc_30fps_area01", wcag), (11, 12));
    assert_eq!(agreeing("wcagc_30fps_area02", wcag), (11, 12));
    assert_eq!(agreeing("wcagc_30fps_area03", wcag), (10, 12));
    let trace = TraceRuleSet::Trace2024;
    assert_eq!(agreeing("30fps_alternating_01", trace), (16, 16));
    assert_eq!(agreeing("trace24_30fps_01", trace), (54, 54));
    assert_eq!(agreeing("trace24_30fps_area_combo01", trace), (20, 20));
    assert_eq!(agreeing("trace24_30fps_combo01", trace), (14, 14));
    assert_eq!(agreeing("trace24_30fps_inf01", trace), (14, 16));
    assert_eq!(agreeing("trace24_30fps_red01", trace), (18, 18));
    assert_eq!(agreeing("trace24_30fps_red02", trace), (30, 30));
    assert_eq!(agreeing("trace24_30fps_sync01", trace), (6, 8));
}

/// The combined sets list a verdict per kind of flash. A video fails for a
/// kind exactly when a failure of that kind exists.
#[test]
fn the_combined_sets_fail_for_the_kinds_their_lists_name() {
    let combined: Vec<_> = results()
        .iter()
        .filter(|result| result.set.ends_with("_30fps_combo01"))
        .collect();
    // 14 videos for the broadcast standards and 14 for the proposal.
    assert_eq!(combined.len(), 28);
    for result in combined {
        let expected = result
            .expected_kinds
            .expect("a combined set lists a verdict per kind");
        for rule_set in result.listed() {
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

/// The red sets hold no luminance flash: every failure there is a red flash.
#[test]
fn the_red_sets_fail_for_red_flashes_alone() {
    let failing = |prefix: &str| {
        let mut failing = 0;
        for result in results()
            .iter()
            .filter(|result| result.set.starts_with(prefix))
        {
            for rule_set in result.listed() {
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
            failing += usize::from(flash_verdict(&result.analysis.results[0]) == Fail);
        }
        failing
    };
    // 6 of the 18 videos of the first set and 10 of the 30 of the second.
    assert_eq!(failing("broadcast_30fps_red"), 16);
    assert_eq!(failing("trace24_30fps_red"), 16);
}

#[test]
fn every_set_is_analysed_against_the_rule_sets_it_applies_to() {
    let rule_sets_of = |set: &str| {
        let result = results()
            .iter()
            .find(|result| result.set == set)
            .expect("a set with tests");
        let ids: Vec<RuleSetId> = result
            .analysis
            .results
            .iter()
            .map(|result| result.rule_set.id)
            .collect();
        ids
    };
    assert_eq!(
        rule_sets_of("30fps_alternating_01"),
        [
            RuleSetId::ItuRBt1702,
            RuleSetId::OfcomAnnex1,
            RuleSetId::Wcag2_3_1,
            RuleSetId::Iso9241_391,
            RuleSetId::Trace2024,
            RuleSetId::NhkJba,
        ]
    );
    assert_eq!(
        rule_sets_of("broadcast_30fps_01"),
        [
            RuleSetId::ItuRBt1702,
            RuleSetId::OfcomAnnex1,
            RuleSetId::Iso9241_391,
            RuleSetId::NhkJba,
        ]
    );
    assert_eq!(rule_sets_of("wcagc_30fps_area01"), [RuleSetId::Wcag2_3_1]);
    assert_eq!(rule_sets_of("trace24_30fps_01"), [RuleSetId::Trace2024]);

    // How many videos each rule set is checked on, which is also what its
    // result digest covers.
    let videos = |id| {
        results()
            .iter()
            .filter(|result| result.analysis.result(id).is_some())
            .count()
    };
    assert_eq!(videos(RuleSetId::ItuRBt1702), 138);
    assert_eq!(videos(RuleSetId::OfcomAnnex1), 138);
    assert_eq!(videos(RuleSetId::Iso9241_391), 138);
    assert_eq!(videos(RuleSetId::Wcag2_3_1), 52);
    assert_eq!(videos(RuleSetId::Trace2024), 176);
    assert_eq!(videos(RuleSetId::NhkJba), 138);
}

#[test]
fn itu_r_ofcom_and_iso_agree_on_every_trace_video() {
    // On 8-bit sRGB at 30 frames per second the three rule sets differ in
    // nothing that can show.
    for result in results() {
        let verdict = |id| result.analysis.result(id).map(flash_verdict);
        let itu_r = verdict(RuleSetId::ItuRBt1702);
        assert_eq!(
            itu_r,
            verdict(RuleSetId::OfcomAnnex1),
            "{}/{}",
            result.set,
            result.test
        );
        assert_eq!(
            itu_r,
            verdict(RuleSetId::Iso9241_391),
            "{}/{}",
            result.set,
            result.test
        );
    }
}
