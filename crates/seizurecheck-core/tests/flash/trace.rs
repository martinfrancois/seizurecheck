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

use seizurecheck_core::analysis::{Analysis, CountKind, Failure, RuleSetResult};
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet, RuleSetId,
    TRACE_2024, WCAG_2_3_1,
};
use seizurecheck_testgen::TraceMedia;
use seizurecheck_testgen::trace::{
    KindVerdicts, RuleSet as TraceRuleSet, TraceTest, Verdict as TraceVerdict,
};

use crate::support::{
    BROADCAST, Fail, Pass, analyse, analyse_side_by_side, analyse_with_patterns, flash_verdict,
};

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

/// The analysis and Trace names for each rule set, in the order ITU-R BT.1702-3,
/// Ofcom, WCAG 2.3.1, ISO 9241-391 and the Trace Center 2024 proposal.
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

/// The list passes this video on its count. Its pattern `cr013alt` has the
/// first pulse three frames later than the pattern the name stands for, so
/// seven transitions span 27 frames, on an area above 25% of a window. The
/// video fails on its count.
const PATTERN_WITH_A_LATE_FIRST_PULSE: &str = "the pattern has seven transitions within a second";

/// The list has the results of these two videos the wrong way round. The
/// set's README, the file names and the expected results inside the
/// definitions all say the opposite of the list, and so does the analysis.
const ROWS_SWAPPED_IN_THE_LIST: &str = "the list swaps the results of two videos";

/// The list passes this video. Its pattern is a failing one with every step
/// scaled to just under the critical difference: `l034` shows the greys 158,
/// 177 and 194 in turn, which are 0.342, 0.440 and 0.539 of the peak
/// luminance, where the failing `f034` shows 158, 178 and 196. So its rises
/// and falls over two frames are 0.197 in steps of 0.098 and 0.099. The Trace
/// Center 2024 proposal counts "a single transition" that takes "66 ms or
/// less", and its source, section 6.4.1 and Figure 8 of Jordan and
/// Vanderheiden 2024, says that at 24, 25 and 30 frames per second such a
/// transition "may take place over one or two frames". The changes over two
/// frames count, the video has seven runs within a second, and it fails.
/// `docs/research/trace-test-media.md` and
/// `docs/adr/0194-the-66-ms-of-a-transition-start-at-the-first-frame-that-shows-the-change.md`
/// have the details. ADR0266 accepts the four Trace cases and ADR0287 the four broadcast
/// cases, whose rule texts measure the darker image against the brighter one.
const CHANGE_OVER_TWO_FRAMES: &str =
    "a change over two frames is within the proposal's qualifying duration of 66 ms";

/// The list passes this video for red flashes. Its pattern `001p` has six
/// red transitions between neighbouring frames across its sequence, and two
/// changes over two frames: frame 7 shows (60, 132, 132), which is 0.195 on
/// the CIE 1976 u'v' diagram from the saturated red (139, 50, 50) of frame 6
/// and 0.217 from the saturated red (149, 34, 68) of frame 5, and frame 9
/// shows the saturated red (158, 5, 81), 0.237 from frame 7 across the
/// (139, 50, 50) of frame 8. The proposal words its qualifying duration for
/// "a slow change in luminance or color", so a red transition has the 66 ms
/// of a luminance transition. Eight run starts span exactly one second; seven
/// fit in a half-open second, so it fails for red. ADR0266 accepts the two Trace
/// cases from source evidence and ADR0287 the two broadcast cases.
const RED_CHANGE_OVER_TWO_FRAMES: &str =
    "a red change over two frames is within the proposal's qualifying duration of 66 ms";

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
const NOT_MET: [NotMet; 31] = [
    not_met("broadcast_30fps_01", "f001y033", TraceRuleSet::ItuR, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_01", "f001y033", TraceRuleSet::Ofcom, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_01", "f001y033", TraceRuleSet::Iso, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_01", "f005y036", TraceRuleSet::ItuR, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_01", "f005y036", TraceRuleSet::Ofcom, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_01", "f005y036", TraceRuleSet::Iso, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_01", "f006l034", TraceRuleSet::ItuR, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_01", "f006l034", TraceRuleSet::Ofcom, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_01", "f006l034", TraceRuleSet::Iso, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_combo01", "f001_001p", TraceRuleSet::ItuR, RED_CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_combo01", "f001_001p", TraceRuleSet::Ofcom, RED_CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_combo01", "f001_001p", TraceRuleSet::Iso, RED_CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_combo01", "f007_001p", TraceRuleSet::ItuR, RED_CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_combo01", "f007_001p", TraceRuleSet::Ofcom, RED_CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_combo01", "f007_001p", TraceRuleSet::Iso, RED_CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_inf01", "f003y038_f005cs035", TraceRuleSet::ItuR, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_inf01", "f003y038_f005cs035", TraceRuleSet::Ofcom, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_inf01", "f003y038_f005cs035", TraceRuleSet::Iso, CHANGE_OVER_TWO_FRAMES),
    not_met("broadcast_30fps_inf02", "f003tf01_f005ico01", TraceRuleSet::ItuR, WRONG_BACKGROUND),
    not_met("broadcast_30fps_inf02", "f003tf01_f005ico01", TraceRuleSet::Ofcom, WRONG_BACKGROUND),
    not_met("broadcast_30fps_inf02", "f003tf01_f005ico01", TraceRuleSet::Iso, WRONG_BACKGROUND),
    not_met("trace24_30fps_01", "f003l032", TraceRuleSet::Trace2024, CHANGE_OVER_TWO_FRAMES),
    not_met("trace24_30fps_01", "f005y031", TraceRuleSet::Trace2024, CHANGE_OVER_TWO_FRAMES),
    not_met("trace24_30fps_01", "f011l038", TraceRuleSet::Trace2024, CHANGE_OVER_TWO_FRAMES),
    not_met("trace24_30fps_01", "f012y035", TraceRuleSet::Trace2024, CHANGE_OVER_TWO_FRAMES),
    not_met("trace24_30fps_combo01", "f003_001p", TraceRuleSet::Trace2024, RED_CHANGE_OVER_TWO_FRAMES),
    not_met("trace24_30fps_combo01", "f010_001p", TraceRuleSet::Trace2024, RED_CHANGE_OVER_TWO_FRAMES),
    not_met("trace24_30fps_inf01", "f003cr013a_a004fr013", TraceRuleSet::Trace2024, PATTERN_WITH_A_LATE_FIRST_PULSE),
    not_met("trace24_30fps_inf01", "f011cr013a_f007cr013", TraceRuleSet::Trace2024, PATTERN_WITH_A_LATE_FIRST_PULSE),
    not_met("trace24_30fps_sync01", "05m70f007_05n30ff007", TraceRuleSet::Trace2024, ROWS_SWAPPED_IN_THE_LIST),
    not_met("trace24_30fps_sync01", "05m90f033_05n10f033", TraceRuleSet::Trace2024, ROWS_SWAPPED_IN_THE_LIST),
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
/// the result digest. The videos are analysed side by side, each on its own,
/// so the number at once can't change a result.
pub fn results() -> &'static [TraceResult] {
    static RESULTS: OnceLock<Vec<TraceResult>> = OnceLock::new();
    RESULTS.get_or_init(|| {
        let media = TraceMedia::vendored().expect("the vendored Trace media");
        let tests: Vec<&TraceTest> = media
            .tests()
            .filter(|test| SETS.contains(&test.set()))
            .collect();
        analyse_side_by_side(&tests, |test| result_of(&media, test))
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

/// ADR0266 resolves these six Trace cases from Figure 8 and the source event traces.
/// Keep the CSV passes and the measured failures separate; a changed verdict or event time
/// needs new source evidence, not a replacement expectation.
#[test]
fn the_six_trace_timing_dispositions_keep_their_source_event_failures() {
    for (set, name, kind, first_frame) in [
        ("trace24_30fps_01", "f003l032", FlashKind::Luminance, 41),
        ("trace24_30fps_01", "f005y031", FlashKind::Luminance, 40),
        ("trace24_30fps_01", "f011l038", FlashKind::Luminance, 41),
        ("trace24_30fps_01", "f012y035", FlashKind::Luminance, 40),
        ("trace24_30fps_combo01", "f003_001p", FlashKind::Red, 40),
        ("trace24_30fps_combo01", "f010_001p", FlashKind::Red, 40),
    ] {
        let source = results()
            .iter()
            .find(|result| result.set == set && result.test == name)
            .expect("a named original Trace result");
        assert_eq!(source.expected, TraceVerdict::Pass, "{set}/{name}");
        let measured = &source.listed()[0];
        assert_eq!(measured.rule_set.id, TRACE_2024.id);
        assert_eq!(flash_verdict(measured), Fail, "{set}/{name}");
        let first = measured.failures.first().expect("a flash failure");
        assert_eq!(first.kind, kind, "{set}/{name}");
        assert_eq!(first.start.frame, first_frame, "{set}/{name}");
        assert_eq!(first.transitions, 7, "{set}/{name}");
        assert!(measured.failures.iter().all(|failure| failure.kind == kind));
    }
}

/// Each control changes one source row in memory, leaving the original definition and CSV
/// untouched. Removing the older red endpoint must remove only the red failure.
/// See docs/adr/0268-resolve-two-trace-kind-disagreements-with-endpoint-controls.md.
#[test]
fn the_two_trace_kind_only_cases_keep_luminance_when_the_red_endpoint_is_removed() {
    let media = TraceMedia::vendored().expect("the vendored Trace media");
    for (name, row, replacement) in [
        ("f005_001fl", 29, [149, 34, 68]),
        ("f012_002fl", 10, [139, 50, 50]),
    ] {
        let test = media
            .tests()
            .find(|test| test.set() == "trace24_30fps_combo01" && test.name() == name)
            .expect("a named original Trace definition");
        let expected = test.expected().kinds().expect("separate kind expectations");
        assert_eq!(expected.luminance, TraceVerdict::Fail, "{name}");
        assert_eq!(expected.red, TraceVerdict::Pass, "{name}");
        let original = results()
            .iter()
            .find(|result| result.set == "trace24_30fps_combo01" && result.test == name)
            .expect("a named original Trace result");
        let measured = &original.listed()[0];
        assert!(
            measured
                .failures
                .iter()
                .any(|f| f.kind == FlashKind::Luminance)
        );
        let red = measured
            .failures
            .iter()
            .find(|failure| failure.kind == FlashKind::Red)
            .expect("the original has the additional red failure");
        assert_eq!(red.start.frame, 40, "{name}");
        assert_eq!(count_at_the_start(measured, red), 7, "{name}");

        let mut control = media.definition(test).expect("a readable definition");
        assert_eq!(control.layers.len(), 1);
        let colours = &mut control.layers[0].colours;
        assert_eq!(colours[row - 1], Some([158, 5, 81]), "{name}");
        assert_eq!(colours[row], Some(replacement), "{name}");
        colours[row - 1] = Some(replacement);
        let controlled = analyse_with_patterns(&control, &[TRACE_2024]);
        let result = &controlled.results[0];
        assert_eq!(flash_verdict(result), Fail, "{name}");
        assert!(
            result
                .failures
                .iter()
                .any(|f| f.kind == FlashKind::Luminance)
        );
        assert!(
            result.failures.iter().all(|f| f.kind != FlashKind::Red),
            "{name}: the single-row control still fails for red"
        );
    }
}

/// One of the eight broadcast dispositions of
/// docs/adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md.
struct BroadcastDisposition {
    set: &'static str,
    test: &'static str,
    /// The verdict the list states for luminance flashes. Each list passes red flashes.
    listed_luminance: TraceVerdict,
    /// The verdicts the list states for luminance flashes and for red flashes, where it states
    /// one for each kind.
    listed_kinds: Option<(TraceVerdict, TraceVerdict)>,
    /// The kind of flash the list and the analysis disagree on.
    kind: FlashKind,
    /// The first frame of the measured failure of that kind.
    first_frame: u64,
    /// The interpretations each failure of that kind rests on under ITU-R BT.1702-3, Ofcom and
    /// ISO 9241-391, in that order. A listed luminance flash failure beside it rests on
    /// `LUMINANCE_RESTS_ON`, and `FALLS_8_FRAMES_APART` names the exceptions.
    rests_on: [&'static [&'static str]; 3],
    /// The layer the control changes, counted from 0.
    layer: usize,
    control: Control,
}

/// What a control changes in the source rows of a layer.
#[derive(Clone, Copy)]
enum Control {
    /// The row, counted from 1 as in the CSV, takes the colour of the row next to it.
    Row {
        row: usize,
        neighbour: usize,
        colour: [u16; 3],
    },
    /// Every saturated red of the sequence takes the colour of one of them.
    OneRed,
}

/// The saturated reds of the combined sequences: red shares of 0.8032, 0.8029 and 0.8019 in
/// linear light, at most 0.07 apart in chromaticity. The last is the one a red control keeps.
const SATURATED_REDS: [[u16; 3]; 3] = [[158, 5, 81], [149, 34, 68], [139, 50, 50]];

const NINE_FRAMES: &str = "nine-frames-are-360-ms";
const ISO_RED: &str = "red-flash-by-the-iso-definition";
const LUMINANCE_RESTS_ON: [&[&str]; 3] = [&[], &[NINE_FRAMES], &[]];
/// The videos whose falls at frames 34 and 42 are 8 frames apart. The rises are 9 or more apart,
/// so a failure at frame 42 goes only under both readings of Ofcom together and rests on neither
/// alone.
const FALLS_8_FRAMES_APART: [&str; 2] = ["f006l034", "f003y038_f005cs035"];
const RED_RESTS_ON: [&[&str]; 3] = [&[ISO_RED], &[ISO_RED], &[]];

/// A luminance control changes one row, an end of a single change that takes two frames: it
/// gives the peak of the disputed excursion the colour of the frame after it, halfway back, so
/// the excursion stays below the critical difference however long it takes. A red control gives
/// every saturated red the colour (139, 50, 50). Each other colour of the sequence is more than
/// 0.2 from the reds on both sides of it, or less than 0.2 from both, before and after, so the
/// red transitions between neighbouring frames stay where they are. What goes are the changes
/// that end more than 0.2 from one red and less than 0.2 from the next: a colour 0.195 from
/// (139, 50, 50) reached from (149, 34, 68) over two frames, or measured from (149, 34, 68) where
/// its red share turns, which is 0.001 above that of (139, 50, 50). No control creates a change
/// of the critical size between neighbouring frames. Until
/// `docs/adr/0325-the-broadcast-rule-sets-also-count-flash-transitions-between-turning-points.md`
/// the luminance controls held the first step of the fall for one more frame, and each red
/// control changed one row, which no longer removes a transition between turning points.
#[rustfmt::skip]
const BROADCAST_DISPOSITIONS: [BroadcastDisposition; 8] = [
    BroadcastDisposition { set: "broadcast_30fps_01", test: "f001y033", listed_luminance: TraceVerdict::Pass, listed_kinds: None, kind: FlashKind::Luminance, first_frame: 40, rests_on: LUMINANCE_RESTS_ON, layer: 0, control: Control::Row { row: 12, neighbour: 13, colour: [158, 158, 158] } },
    BroadcastDisposition { set: "broadcast_30fps_01", test: "f005y036", listed_luminance: TraceVerdict::Pass, listed_kinds: None, kind: FlashKind::Luminance, first_frame: 40, rests_on: LUMINANCE_RESTS_ON, layer: 0, control: Control::Row { row: 12, neighbour: 13, colour: [209, 209, 209] } },
    BroadcastDisposition { set: "broadcast_30fps_01", test: "f006l034", listed_luminance: TraceVerdict::Pass, listed_kinds: None, kind: FlashKind::Luminance, first_frame: 41, rests_on: LUMINANCE_RESTS_ON, layer: 0, control: Control::Row { row: 12, neighbour: 13, colour: [177, 177, 177] } },
    BroadcastDisposition { set: "broadcast_30fps_inf01", test: "f003y038_f005cs035", listed_luminance: TraceVerdict::Pass, listed_kinds: None, kind: FlashKind::Luminance, first_frame: 40, rests_on: LUMINANCE_RESTS_ON, layer: 1, control: Control::Row { row: 12, neighbour: 13, colour: [234, 234, 234] } },
    BroadcastDisposition { set: "broadcast_30fps_combo01", test: "f001_001p", listed_luminance: TraceVerdict::Pass, listed_kinds: Some((TraceVerdict::Pass, TraceVerdict::Pass)), kind: FlashKind::Red, first_frame: 36, rests_on: RED_RESTS_ON, layer: 0, control: Control::OneRed },
    BroadcastDisposition { set: "broadcast_30fps_combo01", test: "f007_001p", listed_luminance: TraceVerdict::Pass, listed_kinds: Some((TraceVerdict::Pass, TraceVerdict::Pass)), kind: FlashKind::Red, first_frame: 36, rests_on: RED_RESTS_ON, layer: 0, control: Control::OneRed },
    BroadcastDisposition { set: "broadcast_30fps_combo01", test: "f006_001fl", listed_luminance: TraceVerdict::Fail, listed_kinds: Some((TraceVerdict::Fail, TraceVerdict::Pass)), kind: FlashKind::Red, first_frame: 34, rests_on: RED_RESTS_ON, layer: 0, control: Control::OneRed },
    BroadcastDisposition { set: "broadcast_30fps_combo01", test: "f008_002fl", listed_luminance: TraceVerdict::Fail, listed_kinds: Some((TraceVerdict::Fail, TraceVerdict::Pass)), kind: FlashKind::Red, first_frame: 40, rests_on: [&[ISO_RED], &[NINE_FRAMES, ISO_RED], &[]], layer: 0, control: Control::OneRed },
];

impl BroadcastDisposition {
    fn original<'a>(&self, media: &'a TraceMedia) -> &'a TraceTest {
        media
            .tests()
            .find(|test| test.set() == self.set && test.name() == self.test)
            .expect("a named original Trace definition")
    }

    /// Where the list fails the video for luminance flashes, `result` holds one luminance flash
    /// failure, at frame 40 with seven transitions. Where the list passes them, it holds none.
    fn assert_luminance_as_listed(&self, result: &RuleSetResult) {
        let luminance: Vec<_> = result
            .failures
            .iter()
            .filter(|failure| failure.kind == FlashKind::Luminance)
            .map(|failure| (failure.start.frame, count_at_the_start(result, failure)))
            .collect();
        let listed: &[(u64, u32)] = if self.listed_luminance == TraceVerdict::Fail {
            &[(40, 7)]
        } else {
            &[]
        };
        assert_eq!(
            luminance, listed,
            "{}/{}, {}",
            self.set, self.test, result.rule_set.standard
        );
    }
}

/// The transitions at the first frame of `failure`, which is where it broke the limit. The
/// failure itself gives the highest count while it lasted.
fn count_at_the_start(result: &RuleSetResult, failure: &Failure) -> u32 {
    let kind = match failure.kind {
        FlashKind::Luminance => CountKind::Luminance,
        FlashKind::Red => CountKind::Red,
    };
    result
        .transition_counts
        .iter()
        .filter(|stretch| stretch.kind == kind)
        .rfind(|stretch| stretch.start.pts <= failure.start.timestamp.pts)
        .expect("a failing frame has a count")
        .count
}

/// The lists stay as published and the measured failures stay beside them. Each failure names
/// the 66 ms among the readings the analysis does not evaluate, which every flash failure does,
/// and says which evaluated readings it rests on.
#[test]
fn the_eight_broadcast_trace_dispositions_keep_the_listed_results_beside_the_measured_failures() {
    for case in &BROADCAST_DISPOSITIONS {
        let (set, name) = (case.set, case.test);
        let source = results()
            .iter()
            .find(|result| result.set == set && result.test == name)
            .expect("a named original Trace result");
        assert_eq!(source.expected, case.listed_luminance, "{set}/{name}");
        assert_eq!(
            source
                .expected_kinds
                .map(|kinds| (kinds.luminance, kinds.red)),
            case.listed_kinds,
            "{set}/{name}"
        );
        assert_eq!(
            source.rule_sets,
            [TraceRuleSet::ItuR, TraceRuleSet::Ofcom, TraceRuleSet::Iso],
            "{set}/{name}"
        );
        let readings = case.rests_on.into_iter().zip(LUMINANCE_RESTS_ON);
        for (measured, (rests_on, listed_rests_on)) in source.listed().iter().zip(readings) {
            let standard = measured.rule_set.standard;
            assert_eq!(flash_verdict(measured), Fail, "{set}/{name}, {standard}");
            let disputed: Vec<_> = measured
                .failures
                .iter()
                .filter(|failure| failure.kind == case.kind)
                .collect();
            assert_eq!(
                disputed.first().map(|failure| {
                    (failure.start.frame, count_at_the_start(measured, failure))
                }),
                Some((case.first_frame, 7)),
                "{set}/{name}, {standard}"
            );
            if case.kind == FlashKind::Red {
                case.assert_luminance_as_listed(measured);
            } else {
                assert_eq!(
                    disputed.len(),
                    measured.failures.len(),
                    "{set}/{name}, {standard}: a failure of another kind"
                );
            }
            for failure in &measured.failures {
                let close_falls = FALLS_8_FRAMES_APART.contains(&name) && failure.end.frame == 42;
                let expected: &[&str] = if close_falls {
                    &[]
                } else if failure.kind == case.kind {
                    rests_on
                } else {
                    listed_rests_on
                };
                let found: Vec<_> = measured
                    .rests_on(failure.lenient)
                    .map(|reading| reading.id)
                    .collect();
                assert_eq!(found, expected, "{set}/{name}, {standard}");
                let reading = match failure.kind {
                    FlashKind::Luminance => "transitions-within-66-ms-or-between-turning-points",
                    FlashKind::Red => "red-transitions-run-between-turning-points",
                };
                assert!(
                    measured
                        .not_evaluated_for_flash(failure)
                        .any(|interpretation| interpretation.id == reading),
                    "{set}/{name}, {standard}: the failure does not name {reading}"
                );
            }
        }
    }
}

/// Each control changes one source row in memory, leaving the original definition and CSV
/// untouched. Without its one change over two frames, the disputed kind of flash stays within
/// the limit under the applied reading as it does between neighbouring frames, and the analysis
/// gives the listed result: no flash failure, or the listed luminance flash failure alone.
#[test]
fn the_eight_broadcast_trace_dispositions_agree_with_their_lists_without_one_two_frame_change() {
    let media = TraceMedia::vendored().expect("the vendored Trace media");
    analyse_side_by_side(&BROADCAST_DISPOSITIONS, |case| {
        let (set, name) = (case.set, case.test);
        let mut control = media
            .definition(case.original(&media))
            .expect("a readable definition");
        let colours = &mut control.layers[case.layer].colours;
        match case.control {
            Control::Row {
                row,
                neighbour,
                colour,
            } => {
                assert_eq!(colours[neighbour - 1], Some(colour), "{set}/{name}");
                assert_ne!(colours[row - 1], Some(colour), "{set}/{name}");
                colours[row - 1] = Some(colour);
            }
            Control::OneRed => {
                let [.., kept] = SATURATED_REDS;
                let mut changed = 0;
                for colour in colours.iter_mut().flatten() {
                    if SATURATED_REDS.contains(colour) && *colour != kept {
                        *colour = kept;
                        changed += 1;
                    }
                }
                assert!(changed > 0, "{set}/{name}");
            }
        }
        let controlled = analyse(&control, &BROADCAST);
        assert_eq!(controlled.results.len(), 3, "{set}/{name}");
        for result in &controlled.results {
            let standard = result.rule_set.standard;
            assert!(
                result
                    .failures
                    .iter()
                    .all(|f| f.kind == FlashKind::Luminance),
                "{set}/{name}, {standard}: the single-row control still fails for red flashes"
            );
            case.assert_luminance_as_listed(result);
            assert_eq!(
                flash_verdict(result) == Fail,
                case.listed_luminance == TraceVerdict::Fail,
                "{set}/{name}, {standard}"
            );
        }
    });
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
        assert_eq!(agreeing("broadcast_30fps_01", broadcast), (37, 40));
        assert_eq!(agreeing("broadcast_30fps_combo01", broadcast), (12, 14));
        assert_eq!(agreeing("broadcast_30fps_inf01", broadcast), (9, 10));
        assert_eq!(agreeing("broadcast_30fps_inf02", broadcast), (9, 10));
        assert_eq!(agreeing("broadcast_30fps_red01", broadcast), (18, 18));
        assert_eq!(agreeing("broadcast_30fps_red02", broadcast), (30, 30));
    }
    let wcag = TraceRuleSet::Wcag;
    assert_eq!(agreeing("30fps_alternating_01", wcag), (16, 16));
    assert_eq!(agreeing("wcagc_30fps_area01", wcag), (12, 12));
    assert_eq!(agreeing("wcagc_30fps_area02", wcag), (12, 12));
    assert_eq!(agreeing("wcagc_30fps_area03", wcag), (12, 12));
    let trace = TraceRuleSet::Trace2024;
    assert_eq!(agreeing("30fps_alternating_01", trace), (16, 16));
    assert_eq!(agreeing("trace24_30fps_01", trace), (50, 54));
    assert_eq!(agreeing("trace24_30fps_area_combo01", trace), (20, 20));
    assert_eq!(agreeing("trace24_30fps_combo01", trace), (12, 14));
    assert_eq!(agreeing("trace24_30fps_inf01", trace), (14, 16));
    assert_eq!(agreeing("trace24_30fps_red01", trace), (18, 18));
    assert_eq!(agreeing("trace24_30fps_red02", trace), (30, 30));
    assert_eq!(agreeing("trace24_30fps_sync01", trace), (6, 8));
}

/// The videos of the combined sets that their lists pass for red flashes and
/// that fail for red, each for a red change over two frames, see
/// `RED_CHANGE_OVER_TWO_FRAMES`. The four of pattern `001p` are listed as
/// passing altogether and are in `NOT_MET` too. The other four fail for
/// luminance as listed, so their verdict agrees and only the kind differs.
///
/// Pattern `001fl` has six red transitions between neighbouring frames
/// within a second. Frame 31 shows (129, 107, 193), which is 0.194 from the
/// saturated red (149, 34, 68) of frame 30 and 0.201 from the saturated red
/// (158, 5, 81) of frame 29: a seventh run, 24 frames after the first.
///
/// Pattern `002fl` has six adjacent red run starts spanning exactly one second,
/// with a half-open maximum of five. Frame 12 shows (60, 132, 132), which is 0.195
/// from the saturated red (139, 50, 50) of frame 11 and 0.237 from the
/// saturated red (158, 5, 81) of frame 10, and frame 14 shows the saturated
/// red (149, 34, 68), 0.217 from frame 12 after the (139, 50, 50) of frame
/// 13. That makes seven runs within 29 frames. ADR0268 accepts the two Trace
/// kind-only cases using original-versus-control tests, and ADR0287 the two broadcast ones.
const RED_NOT_AS_LISTED: [(&str, &str); 8] = [
    ("broadcast_30fps_combo01", "f001_001p"),
    ("broadcast_30fps_combo01", "f006_001fl"),
    ("broadcast_30fps_combo01", "f007_001p"),
    ("broadcast_30fps_combo01", "f008_002fl"),
    ("trace24_30fps_combo01", "f003_001p"),
    ("trace24_30fps_combo01", "f005_001fl"),
    ("trace24_30fps_combo01", "f010_001p"),
    ("trace24_30fps_combo01", "f012_002fl"),
];

/// The combined sets list a verdict per kind of flash. A video fails for a
/// kind exactly when a failure of that kind exists, apart from the red
/// flashes of the videos in `RED_NOT_AS_LISTED`.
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
            let red_not_as_listed =
                RED_NOT_AS_LISTED.contains(&(result.set.as_str(), result.test.as_str()));
            assert_eq!(
                fails_for(FlashKind::Red),
                (expected.red == TraceVerdict::Fail) != red_not_as_listed,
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
