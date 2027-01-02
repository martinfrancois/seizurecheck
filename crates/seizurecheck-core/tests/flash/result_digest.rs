//! A digest of the detailed results on Trace's test media, per rule set.
//!
//! It serves two ends. A platform that computes anything differently gets
//! another digest and fails. And a change that alters any result must pin its
//! new digest beside the rule set's analysis version, which goes up as
//! `docs/adr/0032-tool-version-and-analysis-version-per-standard.md` and
//! `docs/adr/0329-the-version-numbers-restart-at-the-first-release.md` say.
//!
//! A rule set with a pattern rule digests its pattern result after its
//! flash result. [`FLASH_PART`] pins the flash result alone, which is the
//! same as before the pattern check came.

use std::fmt::Write;

use seizurecheck_core::analysis::{Failure, Limit, RuleSetResult, Verdict, Warning, WarningKind};
use seizurecheck_core::pattern::{PatternFailure, PatternResult, PatternWarning};
use seizurecheck_core::rule_set::RuleSetId;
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
/// them. If that is intended, put the new digest here in the same change,
/// with `analysis_version` of the rule set as ADR 0032 and ADR 0329 say.
/// `cargo xtask reference-results` reads this table, see
/// `docs/adr/0139-each-release-publishes-the-reference-set-results-from-the-pinned-digests.md`.
const PINNED: [(RuleSetId, u32, &str); 6] = [
    (
        RuleSetId::ItuRBt1702,
        11,
        "d104cbfc9a10258e61168f3d43c6b8499826ee8b05ad6b0e1c5483a59c386bf5",
    ),
    (
        RuleSetId::OfcomAnnex1,
        11,
        "479efbdfdc2e8cd13dc891cd1f581b77a120d5921e01d8cfd057dff1c6a10ef5",
    ),
    (
        RuleSetId::Wcag2_3_1,
        9,
        "001354e956cd6c972e288e113a1d963cb94e15367f2bfc64af6dd2827e3e2067",
    ),
    (
        RuleSetId::Iso9241_391,
        11,
        "9588097c6e3bf9f1d9a031a52ea2887dac23185a70b152fa5238f59cc0c8f919",
    ),
    (
        RuleSetId::Trace2024,
        8,
        "c04553e097b1fa1d3c86c238c5aa83ea350c59bb278754d71899f6064bcffea5",
    ),
    (
        RuleSetId::NhkJba,
        11,
        "4ae5ca39ce5ac0a7dd1ff7c497c2f25a734b432faf68a4216ef812e390e704af",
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
        Limit::MovingFlashes => "; moving flashes".to_owned(),
    }
}

/// The SHA3-256 digest of the flash results alone, per rule set. They show
/// what the pattern check adds to [`PINNED`] and that it changes no flash
/// result. A change of the flash check changes both tables.
const FLASH_PART: [(RuleSetId, &str); 6] = [
    (
        RuleSetId::ItuRBt1702,
        "c8d738d0a0f80312335dd3bd207ccc2f143885d57287a1f462034849ba61cab7",
    ),
    (
        RuleSetId::OfcomAnnex1,
        "51882cecbed1048b9721195542727a335c6fc7406821013a0878d7b40dbe0d12",
    ),
    (
        RuleSetId::Wcag2_3_1,
        "001354e956cd6c972e288e113a1d963cb94e15367f2bfc64af6dd2827e3e2067",
    ),
    (
        RuleSetId::Iso9241_391,
        "c8aa434a75ad7f25d66c0351f5c50c930392a1af2d16605c003426229ae2431d",
    ),
    (
        RuleSetId::Trace2024,
        "c04553e097b1fa1d3c86c238c5aa83ea350c59bb278754d71899f6064bcffea5",
    ),
    (
        RuleSetId::NhkJba,
        "5db05c8fd4c93a84bc812106496b595b88e0d9e2fb55206b94a6d601cbf96835",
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
        WarningKind::ExtendedFlashing => "extended flashing",
        WarningKind::MovingFlash => "moving flash",
        WarningKind::LargeInView => "large in the view",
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
         periods {}..{} sixteenths, {}..{} millicycles per degree, {:?}..{:?} from afar; \
         {even_pixels} even\n",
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
        shortest_period.millicycles_per_degree_at_coarse_end,
        longest_period.millicycles_per_degree_at_coarse_end,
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
    for (set, test, frames, result) in results_for(id) {
        let flash_lines = flash_text(set, test, frames, result);
        whole.update(&flash_lines);
        whole.update(pattern_text(set, test, result));
        flash.update(flash_lines);
    }
    (hex(&whole.finalize()), hex(&flash.finalize()))
}

fn results_for(
    id: RuleSetId,
) -> impl Iterator<Item = (&'static str, &'static str, u64, &'static RuleSetResult)> {
    let regular = results().iter().filter_map(move |trace| {
        let result = trace.analysis.result(id)?;
        Some((
            trace.set.as_str(),
            trace.test.as_str(),
            trace.analysis.frames,
            result,
        ))
    });
    // Trace's set for scene changes names no standard. Only the NHK/JBA
    // guideline has a rule for them, so only its digests cover the set.
    let scenes = (id == RuleSetId::NhkJba)
        .then(trace_scene::results)
        .into_iter()
        .flatten()
        .map(move |scene| {
            let result = scene.analysis.result(id).expect("a selected rule set");
            (
                trace_scene::SET,
                scene.test.as_str(),
                scene.analysis.frames,
                result,
            )
        });
    regular.chain(scenes)
}

// The release copies these verdicts. Check them against the same results as the digests
// so the published verdicts cannot drift. See docs/adr/0238-release-results-name-each-video.md.
fn per_video_results() -> String {
    let mut text = String::new();
    for (id, _, _) in PINNED {
        for (set, test, _, result) in results_for(id) {
            let verdict = match result.verdict {
                Verdict::Pass => "pass",
                Verdict::Fail => "fail",
            };
            write!(text, "{}\t{set}/{test}\t{verdict}", id.as_str()).expect("writing to a string");
            let flash = result.failures.iter().map(|failure| {
                let limit = match failure.limit {
                    Limit::Flashes => failure.kind.to_string(),
                    Limit::RelaxedFlashes => "relaxed tier, flashes".to_owned(),
                    Limit::RelaxedStrength => "relaxed tier, strength".to_owned(),
                    Limit::RelaxedDuration { .. } => "relaxed tier, duration".to_owned(),
                    Limit::SceneChanges => "scene changes".to_owned(),
                    Limit::MovingFlashes => "moving flashes".to_owned(),
                };
                format!("{limit} ({})", failure.clause)
            });
            let pattern = result
                .pattern
                .iter()
                .flat_map(|pattern| &pattern.failures)
                .map(|failure| format!("{:?} pattern ({})", failure.kind, failure.clause));
            let failures: std::collections::BTreeSet<_> = flash.chain(pattern).collect();
            for failure in failures {
                write!(text, "\t{failure}").expect("writing to a string");
            }
            text.push('\n');
        }
    }
    text
}

#[test]
fn the_pinned_verdicts_match_the_results_on_the_trace_media() {
    let found = per_video_results();
    let pinned = include_str!("trace-reference-results.tsv").replace("\r\n", "\n");
    let difference = found
        .lines()
        .zip(pinned.lines())
        .find(|(found, pinned)| found != pinned);
    assert!(
        found == pinned,
        "Trace verdicts differ from trace-reference-results.tsv. First differing row (found, pinned): \
         {difference:?}. Found {} rows, pinned {}. See docs/releasing.md for how to record them.",
        found.lines().count(),
        pinned.lines().count()
    );
}

#[test]
#[ignore = "writes the checked-in Trace results"]
fn record_the_verdicts_on_the_trace_media() {
    the_results_on_the_trace_media_have_not_changed_without_a_new_analysis_version();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/flash/trace-reference-results.tsv"
    );
    std::fs::write(path, per_video_results()).expect("write the Trace results");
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
        "the results or an analysis version changed; a change of results needs a new digest, with \
         the analysis version as ADR 0032 and ADR 0329 say, and both are pinned here"
    );
}

/// Display focus is pinned separately so the existing verdict, area and span digests
/// still demonstrate that adding it changed none of those results. See ADR 0253.
#[test]
fn trace_display_focus_has_its_own_digest() {
    let mut digest = Sha3_256::new();
    for (set, test, _, result) in results_for(RuleSetId::Trace2024) {
        for failure in &result.failures {
            digest.update(format!(
                "{set}/{test}; {:?}; {}; {}; {:?}\n",
                failure.kind, failure.clause, failure.start.frame, failure.focus
            ));
        }
    }
    assert_eq!(
        hex(&digest.finalize()),
        "fd2d5c9c0594d45f31be4cc608cb4709dc9ddcdf1d4be917dd13c12262a6ceb5"
    );
}

/// Keep the verdict and span digests independent of the red endpoint evidence.
#[test]
fn trace_red_transition_luminances_have_their_own_digest() {
    let mut digest = Sha3_256::new();
    for (id, _, _) in PINNED {
        for (set, test, _, result) in results_for(id) {
            for failure in &result.failures {
                if let Some(change) = failure.red_transition {
                    digest.update(format!(
                        "{id:?}/{set}/{test}; {}; {change:?}\n",
                        failure.start.frame
                    ));
                }
            }
        }
    }
    assert_eq!(
        hex(&digest.finalize()),
        "8f0a1e20e1d7fcd736eb6661a0ad9ad61a8f9fc25e7e8c105d8afc65af88ad7e"
    );
}
