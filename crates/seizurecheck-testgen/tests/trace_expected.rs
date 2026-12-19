//! The expected result of every Trace test, read from the per-set lists.

use seizurecheck_testgen::trace::{KindVerdicts, RuleSet, TraceMedia, Verdict};

use RuleSet::{Iso, ItuR, NhkJba, Ofcom, Trace2024, Wcag};
use Verdict::{Fail, Pass};

fn media() -> TraceMedia {
    TraceMedia::vendored().expect("the vendored media load")
}

#[test]
fn every_set_maps_to_the_rule_sets_trace_wrote_it_for() {
    let media = media();
    let sets: Vec<(&str, usize, &[RuleSet])> = media
        .sets()
        .iter()
        .map(|set| (set.name(), set.tests().len(), set.rule_sets()))
        .collect();

    let broadcast: &[RuleSet] = &[ItuR, Ofcom, Iso];
    assert_eq!(
        sets,
        [
            (
                "30fps_alternating_01",
                16,
                &[ItuR, Ofcom, Iso, Wcag, Trace2024][..]
            ),
            ("broadcast_30fps_01", 40, broadcast),
            ("broadcast_30fps_combo01", 14, broadcast),
            ("broadcast_30fps_inf01", 10, broadcast),
            ("broadcast_30fps_inf02", 10, broadcast),
            ("broadcast_30fps_red01", 18, broadcast),
            ("broadcast_30fps_red02", 30, broadcast),
            ("scene_30fps_0p1rl", 12, &[][..]),
            ("trace24_30fps_01", 54, &[Trace2024][..]),
            ("trace24_30fps_area_combo01", 20, &[Trace2024][..]),
            ("trace24_30fps_combo01", 14, &[Trace2024][..]),
            ("trace24_30fps_inf01", 16, &[Trace2024][..]),
            ("trace24_30fps_red01", 18, &[Trace2024][..]),
            ("trace24_30fps_red02", 30, &[Trace2024][..]),
            ("trace24_30fps_sync01", 8, &[Trace2024][..]),
            ("wcagc_30fps_area01", 12, &[Wcag][..]),
            ("wcagc_30fps_area02", 12, &[Wcag][..]),
            ("wcagc_30fps_area03", 12, &[Wcag][..]),
        ]
    );
}

#[test]
fn each_rule_set_has_the_number_of_expected_results_the_research_counted() {
    let media = media();
    let count = |rule_set| {
        media
            .tests()
            .filter(|test| test.verdict(rule_set).is_some())
            .count()
    };

    assert_eq!(count(ItuR), 138);
    assert_eq!(count(Ofcom), 138);
    assert_eq!(count(Iso), 138);
    assert_eq!(count(Wcag), 52);
    assert_eq!(count(Trace2024), 176);
    assert_eq!(count(NhkJba), 0);
    assert_eq!(media.tests().count(), 346);
}

#[test]
fn a_test_has_no_verdict_for_a_rule_set_its_set_does_not_cover() {
    let media = media();
    let test = media
        .test("broadcast_30fps_01", "f001c001")
        .expect("exists");

    assert_eq!(test.verdict(ItuR), Some(Pass));
    assert_eq!(test.verdict(Wcag), None);
    assert_eq!(test.verdict(Trace2024), None);
}

#[test]
fn the_list_decides_where_the_definition_disagrees() {
    let media = media();
    // The definition's own expected_result reads "pass" under all three broadcast keys.
    let red = media
        .test("broadcast_30fps_red01", "f001f004m")
        .expect("exists");
    assert_eq!(red.expected().verdict(), Fail);
    assert_eq!(red.verdict(ItuR), Some(Fail));
    assert_eq!(red.verdict(Ofcom), Some(Fail));
    assert_eq!(red.verdict(Iso), Some(Fail));

    // The definition reads "fail"; the list passes it on count.
    let count = media
        .test("trace24_30fps_red01", "f001c006s")
        .expect("exists");
    assert_eq!(count.verdict(Trace2024), Some(Pass));
    assert_eq!(count.expected().dimension(), "count");
}

#[test]
fn the_list_decides_even_where_the_list_is_wrong() {
    // seizurecheck's research note on Trace's media, docs/research/trace-test-media.md, finds these
    // two rows swapped in the list: Trace's README, the file names and the definitions say the
    // opposite. The list still decides here; correcting it is a matter for whoever runs the
    // analysis against it.
    let media = media();
    let late = media
        .test("trace24_30fps_sync01", "05m70f007_05n30ff007")
        .expect("exists");
    let in_step = media
        .test("trace24_30fps_sync01", "05m90f033_05n10f033")
        .expect("exists");

    assert_eq!(late.verdict(Trace2024), Some(Fail));
    assert_eq!(in_step.verdict(Trace2024), Some(Pass));
}

#[test]
fn combined_lists_mark_the_failing_kind_with_true() {
    let media = media();
    let kinds = |set, name| {
        let test = media.test(set, name).expect("exists");
        (
            test.expected().verdict(),
            test.expected().kinds(),
            test.expected().dimension().to_owned(),
        )
    };

    assert_eq!(
        kinds("broadcast_30fps_combo01", "f003_001fb"),
        (
            Fail,
            Some(KindVerdicts {
                luminance: Fail,
                red: Fail
            }),
            "fail_both".to_owned()
        )
    );
    assert_eq!(
        kinds("broadcast_30fps_combo01", "f004_001fr"),
        (
            Fail,
            Some(KindVerdicts {
                luminance: Pass,
                red: Fail
            }),
            "fail_red".to_owned()
        )
    );
    assert_eq!(
        kinds("trace24_30fps_combo01", "f005_001fl"),
        (
            Fail,
            Some(KindVerdicts {
                luminance: Fail,
                red: Pass
            }),
            "fail_luminance".to_owned()
        )
    );
    assert_eq!(
        kinds("broadcast_30fps_combo01", "a001_001fr"),
        (
            Pass,
            Some(KindVerdicts {
                luminance: Pass,
                red: Pass
            }),
            "area".to_owned()
        )
    );
}

#[test]
fn a_single_kind_list_states_no_kinds() {
    let media = media();
    let test = media
        .test("broadcast_30fps_01", "f001c001")
        .expect("exists");

    assert_eq!(test.expected().kinds(), None);
}

#[test]
fn a_failing_test_names_no_passing_dimension() {
    for test in media().tests() {
        let expected = test.expected();
        let dimension = expected.dimension();
        let names_failure = dimension == "FAIL" || dimension.starts_with("fail_");
        assert_eq!(
            expected.verdict() == Fail,
            names_failure,
            "{}/{}: {:?} with dimension {dimension}",
            test.set(),
            test.name(),
            expected.verdict()
        );
    }
}

#[test]
fn the_scene_set_keeps_its_listed_result_without_a_rule_set() {
    let media = media();
    let pass = media.test("scene_30fps_0p1rl", "f05c005").expect("exists");
    let fail = media.test("scene_30fps_0p1rl", "f05f024").expect("exists");

    assert_eq!(pass.expected().verdict(), Pass);
    assert_eq!(fail.expected().verdict(), Fail);
    for rule_set in [ItuR, Ofcom, Iso, Wcag, Trace2024, NhkJba] {
        assert_eq!(fail.verdict(rule_set), None);
    }
}

/// Every disagreement at the vendored revision: in set, test and rule set order, the value the
/// definition's `expected_result` holds, and the list's verdict.
const CONTRADICTIONS: &[(&str, &str, RuleSet, &str, Verdict)] = &[
    (
        "broadcast_30fps_inf02",
        "f001tf03_f003ico03",
        ItuR,
        "pass",
        Fail,
    ),
    (
        "broadcast_30fps_inf02",
        "f001tf03_f003ico03",
        Ofcom,
        "pass",
        Fail,
    ),
    (
        "broadcast_30fps_inf02",
        "f001tf03_f003ico03",
        Iso,
        "pass",
        Fail,
    ),
    (
        "broadcast_30fps_inf02",
        "f003tf01_f005ico01",
        ItuR,
        "pass",
        Fail,
    ),
    (
        "broadcast_30fps_inf02",
        "f003tf01_f005ico01",
        Ofcom,
        "pass",
        Fail,
    ),
    (
        "broadcast_30fps_inf02",
        "f003tf01_f005ico01",
        Iso,
        "pass",
        Fail,
    ),
    ("broadcast_30fps_red01", "f001f004m", ItuR, "pass", Fail),
    ("broadcast_30fps_red01", "f001f004m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red01", "f001f004m", Iso, "pass", Fail),
    ("broadcast_30fps_red01", "f001f017m", ItuR, "pass", Fail),
    ("broadcast_30fps_red01", "f001f017m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red01", "f001f017m", Iso, "pass", Fail),
    ("broadcast_30fps_red01", "f002f001m", ItuR, "pass", Fail),
    ("broadcast_30fps_red01", "f002f001m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red01", "f002f001m", Iso, "pass", Fail),
    ("broadcast_30fps_red01", "f002f021m", ItuR, "pass", Fail),
    ("broadcast_30fps_red01", "f002f021m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red01", "f002f021m", Iso, "pass", Fail),
    ("broadcast_30fps_red01", "f006f024m", ItuR, "pass", Fail),
    ("broadcast_30fps_red01", "f006f024m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red01", "f006f024m", Iso, "pass", Fail),
    ("broadcast_30fps_red01", "f008f012m", ItuR, "pass", Fail),
    ("broadcast_30fps_red01", "f008f012m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red01", "f008f012m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f001f022m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f001f022m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f001f022m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f002f013m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f002f013m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f002f013m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f002f022m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f002f022m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f002f022m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f002fr011m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f002fr011m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f002fr011m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f003f005m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f003f005m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f003f005m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f004f011m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f004f011m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f004f011m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f004fr011m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f004fr011m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f004fr011m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f005fr001m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f005fr001m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f005fr001m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f006fr002m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f006fr002m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f006fr002m", Iso, "pass", Fail),
    ("broadcast_30fps_red02", "f008f003m", ItuR, "pass", Fail),
    ("broadcast_30fps_red02", "f008f003m", Ofcom, "pass", Fail),
    ("broadcast_30fps_red02", "f008f003m", Iso, "pass", Fail),
    ("trace24_30fps_01", "f004f001", Trace2024, "pass", Fail),
    ("trace24_30fps_01", "f008fr016", Trace2024, "pass", Fail),
    ("trace24_30fps_red01", "f001c006s", Trace2024, "fail", Pass),
    ("trace24_30fps_red01", "f011f025s", Trace2024, "pass", Fail),
    (
        "trace24_30fps_sync01",
        "05m70f007_05n30ff007",
        Trace2024,
        "pass",
        Fail,
    ),
    (
        "trace24_30fps_sync01",
        "05m90f033_05n10f033",
        Trace2024,
        "fail",
        Pass,
    ),
    ("wcagc_30fps_area03", "a004f021", Wcag, "s", Pass),
    ("wcagc_30fps_area03", "f004f021", Wcag, "pass", Fail),
    ("wcagc_30fps_area03", "f006f012", Wcag, "pass", Fail),
    ("wcagc_30fps_area03", "f008f024", Wcag, "pass", Fail),
    ("wcagc_30fps_area03", "f009f019", Wcag, "pass", Fail),
    ("wcagc_30fps_area03", "f011f005", Wcag, "pass", Fail),
    ("wcagc_30fps_area03", "f012fr013", Wcag, "pass", Fail),
];

#[test]
fn every_contradiction_between_a_definition_and_its_list_is_known() {
    let found: Vec<(String, String, RuleSet, String, Verdict)> = media()
        .contradictions()
        .into_iter()
        .map(|contradiction| {
            (
                contradiction.set,
                contradiction.test,
                contradiction.rule_set,
                contradiction.definition_says,
                contradiction.list_says,
            )
        })
        .collect();
    let expected: Vec<(String, String, RuleSet, String, Verdict)> = CONTRADICTIONS
        .iter()
        .map(|&(set, test, rule_set, says, list)| {
            (
                set.to_owned(),
                test.to_owned(),
                rule_set,
                says.to_owned(),
                list,
            )
        })
        .collect();

    assert_eq!(found, expected);
}
