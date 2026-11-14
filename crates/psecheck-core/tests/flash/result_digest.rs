//! A digest of the detailed results on Trace's test media, per rule set.
//!
//! It serves two ends. A platform that computes anything differently gets
//! another digest and fails. And a change that alters any result must raise
//! the rule set's analysis version, because the digests and the version are
//! pinned side by side here, see
//! `docs/adr/0032-tool-version-and-analysis-version-per-standard.md`.
//!
//! A rule set with a pattern rule digests its pattern result after its
//! flash result. [`FLASH_PART`] pins the flash result alone, which is the
//! same as before the pattern check came.

use std::fmt::Write;

use psecheck_core::analysis::{Failure, Limit, RuleSetResult, Verdict, Warning, WarningKind};
use psecheck_core::pattern::{PatternFailure, PatternResult, PatternWarning};
use psecheck_core::rule_set::RuleSetId;
use sha3::{Digest, Sha3_256};

use crate::nhk_jba::trace_scene;
use crate::support::flash_verdict;
use crate::trace::results;

/// The analysis version and the SHA3-256 digest of the results, per rule
/// set.
///
/// A digest covers the Trace videos whose set applies to the rule set. The
/// one of the NHK/JBA guideline covers the videos for ITU-R BT.1702-3 and
/// the 12 of Trace's set for scene changes. When a digest changes, some
/// verdict, failure, warning, window or list of interpretations changed on
/// them. If that is intended, raise `analysis_version` of the rule set, and
/// put the new version and the new digest here in the same change.
/// `cargo xtask reference-results` reads this table, see
/// `docs/adr/0139-each-release-publishes-the-reference-set-results-from-the-pinned-digests.md`.
const PINNED: [(RuleSetId, u32, &str); 6] = [
    (
        RuleSetId::ItuRBt1702,
        4,
        "54e7a422172f209e4b828f5f81c6641db5f2a8737a5a9841a03a137150c9374d",
    ),
    (
        RuleSetId::OfcomAnnex1,
        4,
        "76b2255f62393cc89eac03eb5f09c17add88033a2ff665d823efca0add89e272",
    ),
    (
        RuleSetId::Wcag2_3_1,
        2,
        "9feda3210fa362c965b5995da5b6a6ed482fe8e3efcfc0f9bf23ffe977ba9f31",
    ),
    (
        RuleSetId::Iso9241_391,
        4,
        "35376efb014ab2b568fea3050a4ec684c198225482f73e9a8535e3f36c1c9594",
    ),
    (
        RuleSetId::Trace2024,
        2,
        "6eee32b46fee116a11b168e4b136b675119fd66f94a8cb164d76d09cef1b89df",
    ),
    (
        RuleSetId::NhkJba,
        2,
        "5de1804d3000933398c6d3ea57de422cf3c694b679cfc50c40276da6cf2d43d1",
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

/// The SHA3-256 digest of the flash results alone, per rule set: the
/// digests [`PINNED`] held before the pattern check, at analysis version 3
/// of ITU-R, Ofcom and ISO and version 1 of the NHK/JBA guideline. They
/// show that the pattern check changed no flash result. A change of the
/// flash check changes both tables.
const FLASH_PART: [(RuleSetId, &str); 6] = [
    (
        RuleSetId::ItuRBt1702,
        "48abeafdd7929ee591af348f6be7d2e99cd9265144da4fa6bb490d61293aeac1",
    ),
    (
        RuleSetId::OfcomAnnex1,
        "5806ab83cebd1ed5d000fa3da2c582ddc7f563b61c49924fb7e2101e6bde0059",
    ),
    (
        RuleSetId::Wcag2_3_1,
        "9feda3210fa362c965b5995da5b6a6ed482fe8e3efcfc0f9bf23ffe977ba9f31",
    ),
    (
        RuleSetId::Iso9241_391,
        "1492d1e8f1e4e34ff19d80a6ba76bf31ad36eaa1238c4d396c5b17320643678f",
    ),
    (
        RuleSetId::Trace2024,
        "6eee32b46fee116a11b168e4b136b675119fd66f94a8cb164d76d09cef1b89df",
    ),
    (
        RuleSetId::NhkJba,
        "bd35645bd70903c54052de52b687996a15745138b8332c3d90416480c5e85160",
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

/// Everything the flash check's result holds, as text that reads the same
/// on every platform.
pub fn flash_text(set: &str, test: &str, frames: u64, result: &RuleSetResult) -> String {
    let verdict = match flash_verdict(result) {
        Verdict::Pass => "pass",
        Verdict::Fail => "fail",
    };
    let interpretations: Vec<&str> = result
        .interpretations
        .iter()
        .filter(|interpretation| result.rule_set.interpretations.contains(interpretation))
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

fn pattern_failure_line(failure: &PatternFailure) -> String {
    let PatternFailure {
        kind,
        clause,
        recommendation,
        start,
        end,
        onset,
        area_pixels,
        region_pixels,
        bounds,
        pairs,
        shortest_period,
        longest_period,
        even_pixels,
        ..
    } = failure;
    format!(
        "  {kind:?}; {clause}; recommendation {recommendation}; frames {}..={} from {}; \
         {area_pixels}/{region_pixels} pixels; columns {}..{}, rows {}..{}; {pairs} pairs; \
         periods {}..{} sixteenths, {}..{} millicycles per degree; {even_pixels} even\n",
        start.frame,
        end.frame,
        onset.frame,
        bounds.left,
        bounds.right,
        bounds.top,
        bounds.bottom,
        shortest_period.sixteenths_of_a_pixel,
        longest_period.sixteenths_of_a_pixel,
        shortest_period.millicycles_per_degree,
        longest_period.millicycles_per_degree,
    )
}

fn pattern_warning_line(warning: &PatternWarning) -> String {
    let PatternWarning {
        kind,
        start,
        end,
        area_pixels,
        region_pixels,
        bounds,
        incoherent_pixels,
        two_directional_pixels,
        ..
    } = warning;
    let bounds = bounds.map_or_else(String::new, |bounds| {
        format!(
            "; columns {}..{}, rows {}..{}",
            bounds.left, bounds.right, bounds.top, bounds.bottom
        )
    });
    format!(
        "  {kind:?}; frames {}..={}; {area_pixels}/{region_pixels} pixels; \
         {incoherent_pixels} incoherent, {two_directional_pixels} two-directional{bounds}\n",
        start.frame, end.frame,
    )
}

/// Everything the pattern check's result holds, as text that reads the same
/// on every platform.
fn pattern_text(set: &str, test: &str, result: &RuleSetResult) -> String {
    let Some(PatternResult {
        failures, warnings, ..
    }) = &result.pattern
    else {
        // A rule set without a pattern rule adds nothing, so its digest is
        // its flash digest.
        return String::new();
    };
    let interpretations: Vec<&str> = result
        .interpretations
        .iter()
        .filter(|interpretation| !result.rule_set.interpretations.contains(interpretation))
        .map(|interpretation| interpretation.id)
        .collect();
    let mut lines = format!("{set}/{test}: {}\n", interpretations.join(", "));
    lines.extend(failures.iter().map(pattern_failure_line));
    lines.extend(warnings.iter().map(pattern_warning_line));
    lines
}

/// Everything a result holds, as text that reads the same on every platform:
/// the flash check's result, then the pattern check's.
pub fn result_text(set: &str, test: &str, frames: u64, result: &RuleSetResult) -> String {
    flash_text(set, test, frames, result) + &pattern_text(set, test, result)
}

/// The digest of the results and the digest of the flash results alone,
/// of the Trace videos whose set applies to the rule set.
fn digests(id: RuleSetId) -> (String, String) {
    let mut whole = Sha3_256::new();
    let mut flash = Sha3_256::new();
    for trace in results() {
        let Some(result) = trace.analysis.result(id) else {
            continue;
        };
        let flash_lines = flash_text(&trace.set, &trace.test, trace.analysis.frames, result);
        whole.update(&flash_lines);
        whole.update(pattern_text(&trace.set, &trace.test, result));
        flash.update(flash_lines);
    }
    // Trace's set for scene changes names no standard. Only the NHK/JBA
    // guideline has a rule for them, so only its digests cover the set.
    if id == RuleSetId::NhkJba {
        for scene in trace_scene::results() {
            let result = scene.analysis.result(id).expect("a selected rule set");
            let flash_lines =
                flash_text(trace_scene::SET, &scene.test, scene.analysis.frames, result);
            whole.update(&flash_lines);
            whole.update(pattern_text(trace_scene::SET, &scene.test, result));
            flash.update(flash_lines);
        }
    }
    (hex(&whole.finalize()), hex(&flash.finalize()))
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
    let found: Vec<(RuleSetId, u32, String, String)> = PINNED
        .iter()
        .map(|&(id, _, _)| {
            let result = results()
                .iter()
                .find_map(|trace| trace.analysis.result(id))
                .expect("a set that applies to the rule set");
            let (whole, flash) = digests(id);
            (id, result.rule_set.analysis_version, whole, flash)
        })
        .collect();
    let pinned: Vec<(RuleSetId, u32, String, String)> = PINNED
        .iter()
        .zip(FLASH_PART)
        .map(|(&(id, version, whole), (flash_id, flash))| {
            assert_eq!(
                id, flash_id,
                "the two tables list the rule sets in one order"
            );
            (id, version, whole.to_owned(), flash.to_owned())
        })
        .collect();
    assert_eq!(
        found, pinned,
        "the results or an analysis version changed; a change of results needs a new analysis \
         version, and both are pinned here"
    );
}
