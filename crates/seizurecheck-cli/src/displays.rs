//! The displays a file is measured on. A file that states a display gamma of 2.2 or 2.8 reaches
//! viewers on that display, in a player that follows the tag, and on a television, which shows
//! every SDR signal through the BT.1886 display. Each counts some transitions the other does not,
//! so the file is measured on both, and a rule set fails when either fails. A rule set whose
//! model is the same on both displays, as Ofcom's curve is, measures the file once. Why:
//! `docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md`.

use seizurecheck_core::colour::Transfer;
use seizurecheck_core::photometry::PhotometricModel;
use seizurecheck_core::rule_set::RuleSet;
use seizurecheck_report::{Interpretation, LenientReading, RuleSetResult, Verdict};

use crate::mapping::Entry;

/// The interpretation a result measured on several displays relies on. Its lenient reading, the
/// stated display alone, is evaluated: it leaves out every failure measured on another display.
const ALSO_ON_A_TELEVISION: &str = "stated-display-gamma-also-on-a-television";

/// The decision record of the displays.
const RECORD: &str =
    "docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md";

/// The display a file with the transfer function `stated` is measured on besides its own, as the
/// transfer function its frames are given for it, or `None` when its own is the only one.
pub fn television_for(stated: Transfer) -> Option<Transfer> {
    match stated {
        Transfer::Gamma22 | Transfer::Gamma28 => Some(Transfer::SdrVideo),
        Transfer::Srgb | Transfer::SdrVideo | Transfer::Pq | Transfer::Hlg => None,
    }
}

/// The transfer function the fields of an interlaced file with the transfer function `stated` are
/// given, or `None` to keep it. The fields are measured on one display: a stated gamma of 2.8 on
/// the television, where they were measured before that gamma had a model of its own, and a
/// stated gamma of 2.2 on that display, as ADR 0332 measured them. Issue 789 tracks measuring
/// them on both.
pub fn for_the_fields(stated: Transfer) -> Option<Transfer> {
    match stated {
        Transfer::Gamma28 => Some(Transfer::SdrVideo),
        Transfer::Gamma22 | Transfer::Srgb | Transfer::SdrVideo | Transfer::Pq | Transfer::Hlg => {
            None
        }
    }
}

/// The rule sets of `rule_sets` whose model of content with the transfer function `other` differs
/// from their model of content with `stated`: those that measure the file again on the display
/// of `other`.
pub fn measured_again(rule_sets: &[RuleSet], stated: Transfer, other: Transfer) -> Vec<RuleSet> {
    rule_sets
        .iter()
        .filter(|rule_set| {
            PhotometricModel::for_content(other, rule_set.sdr_video_display)
                != PhotometricModel::for_content(stated, rule_set.sdr_video_display)
        })
        .copied()
        .collect()
}

/// What the summary says of a file with the transfer function `stated` that `rule_sets` measured
/// on a television as well as on the display it states, or `None` when none did.
pub fn notice(stated: Transfer, rule_sets: &[RuleSet]) -> Option<String> {
    let television = television_for(stated)?;
    if measured_again(rule_sets, stated, television).is_empty() {
        return None;
    }
    let gamma = match stated {
        Transfer::Gamma22 => "2.2",
        Transfer::Gamma28 => "2.8",
        Transfer::Srgb | Transfer::SdrVideo | Transfer::Pq | Transfer::Hlg => return None,
    };
    Some(format!(
        "Measured on the display the file states, a gamma of {gamma}, and on the BT.1886 display \
         of a television; a rule set fails when either fails."
    ))
}

/// Each rule set's entry for a file measured on its stated display, `stated`, and on a
/// television, `television`, which holds the rule sets measured again only. The failures of the
/// stated display come first, then those of the television, each naming its display, with their
/// still frames in the same order.
///
/// # Errors
///
/// When a rule set of `television` is not in `stated`, or the report refuses to combine them.
pub fn combined(stated: &[Entry], television: &[Entry]) -> Result<Vec<Entry>, String> {
    if let Some(stray) = television.iter().find(|other| {
        !stated
            .iter()
            .any(|entry| entry.result.id == other.result.id)
    }) {
        return Err(format!(
            "the television measured {}, which the stated display did not",
            stray.result.id
        ));
    }
    stated
        .iter()
        .map(|entry| {
            let Some(other) = television
                .iter()
                .find(|other| other.result.id == entry.result.id)
            else {
                return Ok(entry.clone());
            };
            let result = RuleSetResult::measured_on_displays(
                entry.result.clone(),
                vec![other.result.clone()],
            )
            .map_err(|error| format!("the report is inconsistent: {error}"))?;
            Ok(Entry {
                result,
                stills: entry.stills.iter().chain(&other.stills).copied().collect(),
            })
        })
        .collect()
}

/// `entries` with the interpretation that each result measured on several displays relies on.
/// It comes after the fields join the frames, so that a failure of the fields measured on a
/// television rests on it too.
pub fn with_the_lenient_reading(entries: Vec<Entry>) -> Vec<Entry> {
    entries
        .into_iter()
        .map(|entry| {
            if entry.result.also_measured_with.is_empty() {
                entry
            } else {
                Entry {
                    result: also_on_a_television(entry.result),
                    ..entry
                }
            }
        })
        .collect()
}

/// `result` with the interpretation that it was measured on a television too. Under its lenient
/// reading, the stated display alone, each failure measured on another display is left out.
fn also_on_a_television(mut result: RuleSetResult) -> RuleSetResult {
    let stated = result.photometric_model;
    result.interpretations.push(Interpretation {
        id: ALSO_ON_A_TELEVISION.to_owned(),
        title: "A file that states a display gamma is measured on that display and again on the \
                BT.1886 display of a television, which shows every SDR signal through that \
                display; the rule set fails when either fails."
            .to_owned(),
        applied_reading: "the stated display and a television's BT.1886 display".to_owned(),
        record: RECORD.to_owned(),
        lenient_reading: LenientReading::Evaluated,
    });
    for failure in &mut result.failures {
        failure
            .lenient_readings_evaluated
            .push(ALSO_ON_A_TELEVISION.to_owned());
        if failure.measured_with != Some(stated) {
            failure.rests_on.push(ALSO_ON_A_TELEVISION.to_owned());
            failure.rests_on_interpretation = true;
            failure.removed_under_lenient_readings = true;
        }
    }
    result.verdict_under_lenient_readings = if result
        .failures
        .iter()
        .all(|failure| failure.removed_under_lenient_readings)
    {
        Verdict::Pass
    } else {
        Verdict::Fail
    };
    result
}

#[cfg(test)]
mod tests {
    use seizurecheck_core::rule_set::RuleSet;

    use super::*;

    #[test]
    fn only_a_stated_display_gamma_is_measured_on_a_television_too() {
        assert_eq!(television_for(Transfer::Gamma22), Some(Transfer::SdrVideo));
        assert_eq!(television_for(Transfer::Gamma28), Some(Transfer::SdrVideo));
        for transfer in [
            Transfer::Srgb,
            Transfer::SdrVideo,
            Transfer::Pq,
            Transfer::Hlg,
        ] {
            assert_eq!(television_for(transfer), None, "{transfer}");
            assert_eq!(
                notice(transfer, &seizurecheck_core::rule_set::RULE_SETS),
                None,
                "{transfer}"
            );
        }
    }

    /// The fields of a file that states a display gamma of 2.8 stay on the television, where
    /// they were measured before it got a display of its own; those of 2.2 stay on that display.
    #[test]
    fn the_fields_keep_the_display_they_were_measured_on() {
        assert_eq!(for_the_fields(Transfer::Gamma28), Some(Transfer::SdrVideo));
        for transfer in [
            Transfer::Gamma22,
            Transfer::Srgb,
            Transfer::SdrVideo,
            Transfer::Pq,
            Transfer::Hlg,
        ] {
            assert_eq!(for_the_fields(transfer), None, "{transfer}");
        }
    }

    /// Ofcom's curve stands for both displays, so Ofcom and ISO 9241-391 measure the file once,
    /// and a check of those alone says nothing of a television.
    #[test]
    fn the_rule_sets_on_the_bt1886_display_measure_the_file_again() {
        let every: Vec<RuleSet> = seizurecheck_core::rule_set::RULE_SETS.to_vec();
        for stated in [Transfer::Gamma22, Transfer::Gamma28] {
            let again: Vec<&str> = measured_again(&every, stated, Transfer::SdrVideo)
                .iter()
                .map(|rule_set| rule_set.id.as_str())
                .collect();
            assert_eq!(
                again,
                ["wcag-2-3-1", "trace-2024", "itu-r-bt1702-3", "nhk-jba-2020"],
                "{stated}"
            );
            let ofcom_curve: Vec<RuleSet> = every
                .iter()
                .filter(|rule_set| {
                    PhotometricModel::for_content(stated, rule_set.sdr_video_display)
                        == PhotometricModel::OfcomTable
                })
                .copied()
                .collect();
            assert_eq!(ofcom_curve.len(), 2);
            assert!(notice(stated, &every).is_some(), "{stated}");
            assert_eq!(notice(stated, &ofcom_curve), None, "{stated}");
        }
    }
}
