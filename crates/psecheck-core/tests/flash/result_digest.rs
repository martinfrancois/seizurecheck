//! A digest of the detailed results on Trace's test media, per rule set.
//!
//! It serves two ends. A platform that computes anything differently gets
//! another digest and fails. And a change that alters any result must raise
//! the rule set's analysis version, because the digest and the version are
//! pinned side by side here, see
//! `docs/adr/0032-tool-version-and-analysis-version-per-standard.md`.

use std::fmt::Write;

use psecheck_core::analysis::{Failure, Limit, RuleSetResult, Verdict, Warning, WarningKind};
use psecheck_core::rule_set::RuleSetId;
use sha3::{Digest, Sha3_256};

use crate::nhk_jba::trace_scene;
use crate::trace::results;

/// The analysis version and the SHA3-256 digest of the results, per rule set.
///
/// A digest covers the Trace videos whose set applies to the rule set. The
/// one of the NHK/JBA guideline covers the videos for ITU-R BT.1702-3 and
/// the 12 of Trace's set for scene changes. When a digest changes, some
/// verdict, failure, warning, window or list of interpretations changed on
/// them. If that is intended, raise `analysis_version` of the rule set, and
/// put the new version and the new digest here in the same change.
const PINNED: [(RuleSetId, u32, &str); 6] = [
    (
        RuleSetId::ItuRBt1702,
        4,
        "9d5164a0aff2e1223e4190ea182e1ab414ece7755ae175b30aba73651a32b2ee",
    ),
    (
        RuleSetId::OfcomAnnex1,
        4,
        "9ac5aaf86b88b5df89d6cad6612ba7fd5847787c921a293552f0450c73686262",
    ),
    (
        RuleSetId::Wcag2_3_1,
        3,
        "9feda3210fa362c965b5995da5b6a6ed482fe8e3efcfc0f9bf23ffe977ba9f31",
    ),
    (
        RuleSetId::Iso9241_391,
        4,
        "30933626ae23ac3847f966308e287122c2ce986376ab88cf343688d7fc8dad15",
    ),
    (
        RuleSetId::Trace2024,
        3,
        "7631519c1a62602465da183bdf05c5c76460e11600b856923a9d28bc6dfd3045",
    ),
    (
        RuleSetId::NhkJba,
        2,
        "1e43cd5b628598d6ecebc1996ab6e75b2ba7f37de8119fc8dfac32e435be6318",
    ),
];

/// The limit a failure broke, for the limits that only a rule set with a
/// relaxed tier or a rule for scene changes has. A failure of the flash
/// limit names none, so its line ends as it does without this text.
fn limit_text(limit: Limit) -> String {
    match limit {
        Limit::Flashes => String::new(),
        Limit::RelaxedFlashes => "; relaxed tier, flashes".to_owned(),
        Limit::RelaxedStrength => "; relaxed tier, strength".to_owned(),
        Limit::RelaxedDuration { since, until } => format!(
            "; relaxed tier, duration from frame {} at pts {} to frame {} at pts {}",
            since.frame, since.timestamp.pts, until.frame, until.timestamp.pts
        ),
        Limit::SceneChanges => "; scene changes".to_owned(),
        other => panic!("a limit this digest has no text for: {other:?}"),
    }
}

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
        window,
        limit,
        ..
    } = failure;
    // A rule set that measures the whole frame names no window, and its
    // line ends after the bounds.
    let window = window.map_or_else(String::new, |window| {
        format!(
            "; window columns {}..{}, rows {}..{}",
            window.left, window.right, window.top, window.bottom
        )
    });
    format!(
        "  {kind}; {clause}; frames {}..={}; pts {}..={} x {}/{} s; {transitions} transitions; \
         {area_pixels}/{region_pixels} pixels; columns {}..{}, rows {}..{}{window}{}\n",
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
        limit_text(*limit),
    )
}

fn warning_line(warning: &Warning) -> String {
    let Warning {
        kind,
        clause,
        start,
        end,
        area_pixels,
        region_pixels,
        bounds,
        ..
    } = warning;
    let kind = match kind {
        WarningKind::RelaxedTier => "relaxed tier",
        other => panic!("a warning this digest has no text for: {other:?}"),
    };
    format!(
        "  warning: {kind}; {clause}; frames {}..={}; pts {}..={}; \
         {area_pixels}/{region_pixels} pixels; columns {}..{}, rows {}..{}\n",
        start.frame,
        end.frame,
        start.timestamp.pts,
        end.timestamp.pts,
        bounds.left,
        bounds.right,
        bounds.top,
        bounds.bottom,
    )
}

/// Everything a result holds, as text that reads the same on every platform.
pub fn result_text(set: &str, test: &str, frames: u64, result: &RuleSetResult) -> String {
    let verdict = match result.verdict {
        Verdict::Pass => "pass",
        Verdict::Fail => "fail",
    };
    let interpretations: Vec<&str> = result
        .interpretations
        .iter()
        .map(|interpretation| interpretation.id)
        .collect();
    // The window a rule set measures in is part of its result. A rule set
    // that measures the whole frame has none, and its line names none.
    let window = result.window.map_or_else(String::new, |window| {
        format!("; window {} x {}", window.width, window.height)
    });
    let mut lines = format!(
        "{set}/{test}: {verdict}; {frames} frames; {}{window}\n",
        interpretations.join(", ")
    );
    for failure in &result.failures {
        lines.push_str(&failure_line(failure));
    }
    for warning in &result.warnings {
        lines.push_str(&warning_line(warning));
    }
    lines
}

fn digest(id: RuleSetId) -> String {
    let mut hasher = Sha3_256::new();
    // The videos of the sets that apply to the rule set.
    for trace in results() {
        let Some(result) = trace.analysis.result(id) else {
            continue;
        };
        hasher.update(result_text(
            &trace.set,
            &trace.test,
            trace.analysis.frames,
            result,
        ));
    }
    // Trace's set for scene changes names no standard. Only the NHK/JBA
    // guideline has a rule for them, so only its digest covers the set.
    if id == RuleSetId::NhkJba {
        for scene in trace_scene::results() {
            let result = scene.analysis.result(id).expect("a selected rule set");
            hasher.update(result_text(
                trace_scene::SET,
                &scene.test,
                scene.analysis.frames,
                result,
            ));
        }
    }
    hex(&hasher.finalize())
}

/// A digest as lowercase hexadecimal.
pub fn hex(digest: &[u8]) -> String {
    digest.iter().fold(String::new(), |mut hex, byte| {
        write!(hex, "{byte:02x}").expect("writing to a string");
        hex
    })
}

#[test]
fn the_results_on_the_trace_media_have_not_changed_without_a_new_analysis_version() {
    let found: Vec<(RuleSetId, u32, String)> = PINNED
        .iter()
        .map(|&(id, _, _)| {
            let result = results()
                .iter()
                .find_map(|trace| trace.analysis.result(id))
                .expect("a set that applies to the rule set");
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
