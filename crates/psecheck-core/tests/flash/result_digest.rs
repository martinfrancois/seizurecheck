//! A digest of the detailed results on Trace's test media, per rule set.
//!
//! It serves two ends. A platform that computes anything differently gets
//! another digest and fails. And a change that alters any result must raise
//! the rule set's analysis version, because the digest and the version are
//! pinned side by side here, see
//! `docs/adr/0032-tool-version-and-analysis-version-per-standard.md`.

use std::fmt::Write;

use psecheck_core::analysis::{Failure, RuleSetResult, Verdict};
use psecheck_core::rule_set::RuleSetId;
use sha3::{Digest, Sha3_256};

use crate::trace::results;

/// The analysis version and the SHA3-256 digest of the results, per rule set.
///
/// When a digest changes, some verdict, failure or list of interpretations
/// changed on the 138 Trace videos. If that is intended, raise
/// `analysis_version` of the rule set, and put the new version and the new
/// digest here in the same change.
const PINNED: [(RuleSetId, u32, &str); 3] = [
    (
        RuleSetId::ItuRBt1702,
        2,
        "48abeafdd7929ee591af348f6be7d2e99cd9265144da4fa6bb490d61293aeac1",
    ),
    (
        RuleSetId::OfcomAnnex1,
        2,
        "5806ab83cebd1ed5d000fa3da2c582ddc7f563b61c49924fb7e2101e6bde0059",
    ),
    (
        RuleSetId::Iso9241_391,
        2,
        "1492d1e8f1e4e34ff19d80a6ba76bf31ad36eaa1238c4d396c5b17320643678f",
    ),
];

fn failure_line(failure: &Failure) -> String {
    let Failure {
        kind,
        clause,
        start,
        end,
        transitions,
        area_pixels,
        region_pixels,
        bounds,
        ..
    } = failure;
    format!(
        "  {kind}; {clause}; frames {}..={}; pts {}..={} x {}/{} s; {transitions} transitions; \
         {area_pixels}/{region_pixels} pixels; columns {}..{}, rows {}..{}\n",
        start.frame,
        end.frame,
        start.timestamp.pts,
        end.timestamp.pts,
        start.timestamp.time_base.numerator(),
        start.timestamp.time_base.denominator(),
        bounds.left,
        bounds.right,
        bounds.top,
        bounds.bottom,
    )
}

/// Everything a result holds, as text that reads the same on every platform.
fn result_text(set: &str, test: &str, frames: u64, result: &RuleSetResult) -> String {
    let verdict = match result.verdict {
        Verdict::Pass => "pass",
        Verdict::Fail => "fail",
    };
    let interpretations: Vec<&str> = result
        .interpretations
        .iter()
        .map(|interpretation| interpretation.id)
        .collect();
    let mut lines = format!(
        "{set}/{test}: {verdict}; {frames} frames; {}\n",
        interpretations.join(", ")
    );
    for failure in &result.failures {
        lines.push_str(&failure_line(failure));
    }
    lines
}

fn digest(id: RuleSetId) -> String {
    let mut hasher = Sha3_256::new();
    for trace in results() {
        let result = trace.analysis.result(id).expect("a selected rule set");
        hasher.update(result_text(
            &trace.set,
            &trace.test,
            trace.analysis.frames,
            result,
        ));
    }
    hasher
        .finalize()
        .iter()
        .fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").expect("writing to a string");
            hex
        })
}

#[test]
fn the_results_on_the_trace_media_have_not_changed_without_a_new_analysis_version() {
    let first = &results()[0].analysis;
    let found: Vec<(RuleSetId, u32, String)> = PINNED
        .iter()
        .map(|&(id, _, _)| {
            let result = first.result(id).expect("a selected rule set");
            (id, result.rule_set.analysis_version, digest(id))
        })
        .collect();
    let pinned: Vec<(RuleSetId, u32, String)> = PINNED
        .iter()
        .map(|&(id, version, digest)| (id, version, digest.to_owned()))
        .collect();
    assert_eq!(
        found, pinned,
        "the results or an analysis version changed; a change of results needs a new analysis \
         version, and both are pinned here"
    );
}
