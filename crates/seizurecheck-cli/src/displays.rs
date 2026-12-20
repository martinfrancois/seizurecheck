//! The displays a file is measured on. A file that states a display gamma of 2.2 or 2.8 reaches
//! viewers on that display, in a player that follows the tag, and on a television, which shows
//! every SDR signal through the BT.1886 display. Each counts some transitions the other does not,
//! so the file is measured on both, and a rule set fails when either fails. Why:
//! `docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md`.
//!
//! A PNG that states a gamma in its `gAMA` chunk reaches viewers that follow the chunk and
//! viewers that pass over it and show the sRGB curve. Where FFmpeg's tag names a display gamma
//! for the value, players that go by the tag show that gamma, and a television shows BT.1886. The
//! file is measured with the power it states and with each of the others. Why:
//! `docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md`.
//!
//! A rule set whose model of another display is one it has measured already, as Ofcom's curve
//! stands for both a stated display gamma and a television, does not measure it again.

use seizurecheck_core::colour::Transfer;
use seizurecheck_core::photometry::PhotometricModel;
use seizurecheck_core::rule_set::RuleSet;
use seizurecheck_report::{Curve, Interpretation, LenientReading, RuleSetResult, Verdict};

use crate::mapping::Entry;

/// The interpretation a result of a file that states a display gamma, measured on several
/// displays, relies on. Its lenient reading, the stated display alone, is evaluated: it leaves
/// out every failure measured on another display.
const ALSO_ON_A_TELEVISION: &str = "stated-display-gamma-also-on-a-television";

/// The decision record of [`ALSO_ON_A_TELEVISION`].
const TELEVISION_RECORD: &str =
    "docs/adr/0433-a-file-that-states-a-display-gamma-is-also-measured-on-a-television.md";

/// The interpretation a result of a PNG that states a gamma relies on. Its lenient reading, the
/// stated power alone, is evaluated: it leaves out every failure measured another way.
const PNG_GAMMA_ALSO_AS_OTHER_VIEWERS_SHOW_IT: &str =
    "stated-png-gamma-also-as-other-viewers-show-it";

/// The decision record of [`PNG_GAMMA_ALSO_AS_OTHER_VIEWERS_SHOW_IT`].
const PNG_GAMMA_RECORD: &str = "docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md";

/// The transfer functions the frames of a file with the transfer function `stated` are given to
/// measure it again, in the order the report lists them. `png_gamma_tag` is the transfer function
/// FFmpeg's tag names for the gamma of a PNG, as the decoder reports it. Empty when the file is
/// measured on its own display alone.
pub fn other_displays(stated: Transfer, png_gamma_tag: Option<Transfer>) -> Vec<Transfer> {
    match stated {
        Transfer::Gamma22 | Transfer::Gamma28 => vec![Transfer::SdrVideo],
        Transfer::PngGamma(_) => png_gamma_tag
            .into_iter()
            .flat_map(|tag| [tag, Transfer::SdrVideo])
            .chain([Transfer::Srgb])
            .collect(),
        Transfer::Srgb | Transfer::SdrVideo | Transfer::Pq | Transfer::Hlg => Vec::new(),
    }
}

/// What the progress line says while the frames are measured again on `display`.
pub const fn pass_label(display: Transfer) -> &'static str {
    match display {
        Transfer::SdrVideo => "analysing on a television",
        Transfer::Srgb => "analysing on the sRGB curve",
        Transfer::Gamma22 => "analysing with a gamma of 2.2",
        Transfer::Gamma28 => "analysing with a gamma of 2.8",
        Transfer::PngGamma(_) => "analysing with the gamma the PNG states",
        Transfer::Pq => "analysing on the PQ curve",
        Transfer::Hlg => "analysing on an HLG display",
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
        Transfer::Gamma22
        | Transfer::PngGamma(_)
        | Transfer::Srgb
        | Transfer::SdrVideo
        | Transfer::Pq
        | Transfer::Hlg => None,
    }
}

/// The rule sets of `rule_sets` that measure the file again with the transfer function `other`:
/// those whose model of it differs from their model of the file's own transfer function,
/// `stated`, and of each display measured before it, `earlier`.
pub fn measured_again(
    rule_sets: &[RuleSet],
    stated: Transfer,
    earlier: &[Transfer],
    other: Transfer,
) -> Vec<RuleSet> {
    rule_sets
        .iter()
        .filter(|rule_set| {
            let model =
                |transfer| PhotometricModel::for_content(transfer, rule_set.sdr_video_display);
            let again = model(other);
            again != model(stated) && earlier.iter().all(|&before| model(before) != again)
        })
        .copied()
        .collect()
}

/// What the summary says of a file with the transfer function `stated` that `rule_sets` measured
/// again, or `None` when none did. `png_gamma_tag` is as for [`other_displays`].
pub fn notice(
    stated: Transfer,
    png_gamma_tag: Option<Transfer>,
    rule_sets: &[RuleSet],
) -> Option<String> {
    let others = other_displays(stated, png_gamma_tag);
    let measured = others
        .iter()
        .enumerate()
        .any(|(at, &other)| !measured_again(rule_sets, stated, &others[..at], other).is_empty());
    if !measured {
        return None;
    }
    let gamma_of = |tag| match tag {
        Transfer::Gamma28 => "2.8",
        _ => "2.2",
    };
    match stated {
        Transfer::Gamma22 | Transfer::Gamma28 => Some(format!(
            "Measured on the display the file states, a gamma of {}, and on the BT.1886 display \
             of a television; a rule set fails when either fails.",
            gamma_of(stated)
        )),
        Transfer::PngGamma(gamma) => Some(match png_gamma_tag {
            Some(tag) => format!(
                "Measured with the power the PNG states, a gamma of {gamma}, with the display \
                 gamma of {} that FFmpeg's tag names for it, on the BT.1886 display of a \
                 television and on the sRGB curve of viewers that pass over its gAMA chunk; a \
                 rule set fails when any fails.",
                gamma_of(tag)
            ),
            None => format!(
                "Measured with the power the PNG states, a gamma of {gamma}, and on the sRGB \
                 curve of viewers that pass over its gAMA chunk; a rule set fails when either \
                 fails."
            ),
        }),
        Transfer::Srgb | Transfer::SdrVideo | Transfer::Pq | Transfer::Hlg => None,
    }
}

/// Each rule set's entry for a file measured with its own transfer function, `stated`, and
/// again on each display of `others`, whose entries hold the rule sets measured again only.
/// The failures of the file's own measurement come first, then those of each display in turn,
/// each naming its display, with their still frames in the same order.
///
/// # Errors
///
/// When a rule set of another display is not in `stated`, or the report refuses to combine them.
pub fn combined(stated: &[Entry], others: &[Vec<Entry>]) -> Result<Vec<Entry>, String> {
    if let Some(stray) = others.iter().flatten().find(|other| {
        !stated
            .iter()
            .any(|entry| entry.result.id == other.result.id)
    }) {
        return Err(format!(
            "another display measured {}, which the file's own did not",
            stray.result.id
        ));
    }
    stated
        .iter()
        .map(|entry| {
            let again: Vec<&Entry> = others
                .iter()
                .flatten()
                .filter(|other| other.result.id == entry.result.id)
                .collect();
            if again.is_empty() {
                return Ok(entry.clone());
            }
            let result = RuleSetResult::measured_on_displays(
                entry.result.clone(),
                again.iter().map(|other| other.result.clone()).collect(),
            )
            .map_err(|error| format!("the report is inconsistent: {error}"))?;
            Ok(Entry {
                result,
                stills: entry
                    .stills
                    .iter()
                    .chain(again.iter().flat_map(|other| &other.stills))
                    .copied()
                    .collect(),
            })
        })
        .collect()
}

/// `entries` with the interpretation that each result measured on several displays relies on.
/// It comes after the fields join the frames, so that a failure of the fields measured another
/// way rests on it too.
pub fn with_the_lenient_reading(entries: Vec<Entry>) -> Vec<Entry> {
    entries
        .into_iter()
        .map(|entry| {
            if entry.result.also_measured_with.is_empty() {
                entry
            } else {
                Entry {
                    result: measured_several_ways(entry.result),
                    ..entry
                }
            }
        })
        .collect()
}

/// `result` with the interpretation that it was measured on other displays than its own.
/// Under its lenient reading, the file's own display alone, each failure measured another way is
/// left out.
fn measured_several_ways(mut result: RuleSetResult) -> RuleSetResult {
    let stated = result.photometric_model;
    let interpretation = if stated.curve == Curve::PngGamma {
        Interpretation {
            id: PNG_GAMMA_ALSO_AS_OTHER_VIEWERS_SHOW_IT.to_owned(),
            title: "A PNG that states a gamma is measured with the power of that gamma and \
                    again on the sRGB curve, which viewers that pass over its gAMA chunk show; \
                    where FFmpeg's tag names a display gamma for the value, also with that \
                    gamma and on the BT.1886 display of a television. The rule set fails when \
                    any fails."
                .to_owned(),
            applied_reading: "the stated power, the sRGB curve, and the tag's display gamma and \
                              a television where FFmpeg names one"
                .to_owned(),
            record: PNG_GAMMA_RECORD.to_owned(),
            lenient_reading: LenientReading::Evaluated,
            stricter_side: false,
        }
    } else {
        Interpretation {
            id: ALSO_ON_A_TELEVISION.to_owned(),
            title: "A file that states a display gamma is measured on that display and again on \
                    the BT.1886 display of a television, which shows every SDR signal through \
                    that display; the rule set fails when either fails."
                .to_owned(),
            applied_reading: "the stated display and a television's BT.1886 display".to_owned(),
            record: TELEVISION_RECORD.to_owned(),
            lenient_reading: LenientReading::Evaluated,
            stricter_side: false,
        }
    };
    let id = interpretation.id.clone();
    result.interpretations.push(interpretation);
    for failure in &mut result.failures {
        failure.lenient_readings_evaluated.push(id.clone());
        if failure.measured_with != Some(stated) {
            failure.rests_on.push(id.clone());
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
    use seizurecheck_core::colour::PngGamma;
    use seizurecheck_core::rule_set::{RULE_SETS, RuleSet};

    use super::*;

    fn png(scaled: u32) -> Transfer {
        Transfer::PngGamma(PngGamma::new(scaled).expect("a gamma"))
    }

    #[test]
    fn a_stated_display_gamma_and_a_png_gamma_are_measured_again() {
        assert_eq!(
            other_displays(Transfer::Gamma22, None),
            [Transfer::SdrVideo]
        );
        assert_eq!(
            other_displays(Transfer::Gamma28, None),
            [Transfer::SdrVideo]
        );
        assert_eq!(other_displays(png(55_556), None), [Transfer::Srgb]);
        assert_eq!(
            other_displays(png(45_455), Some(Transfer::Gamma22)),
            [Transfer::Gamma22, Transfer::SdrVideo, Transfer::Srgb]
        );
        assert_eq!(
            other_displays(png(35_714), Some(Transfer::Gamma28)),
            [Transfer::Gamma28, Transfer::SdrVideo, Transfer::Srgb]
        );
        for transfer in [
            Transfer::Srgb,
            Transfer::SdrVideo,
            Transfer::Pq,
            Transfer::Hlg,
        ] {
            assert_eq!(other_displays(transfer, None), [], "{transfer}");
            assert_eq!(notice(transfer, None, &RULE_SETS), None, "{transfer}");
        }
    }

    /// The fields of a file that states a display gamma of 2.8 stay on the television, where
    /// they were measured before it got a display of its own; those of 2.2 stay on that display.
    #[test]
    fn the_fields_keep_the_display_they_were_measured_on() {
        assert_eq!(for_the_fields(Transfer::Gamma28), Some(Transfer::SdrVideo));
        for transfer in [
            Transfer::Gamma22,
            png(55_556),
            Transfer::Srgb,
            Transfer::SdrVideo,
            Transfer::Pq,
            Transfer::Hlg,
        ] {
            assert_eq!(for_the_fields(transfer), None, "{transfer}");
        }
    }

    fn ids(rule_sets: &[RuleSet]) -> Vec<&'static str> {
        rule_sets
            .iter()
            .map(|rule_set| rule_set.id.as_str())
            .collect()
    }

    /// Ofcom's curve stands for both displays, so Ofcom and ISO 9241-391 measure the file once,
    /// and a check of those alone says nothing of a television.
    #[test]
    fn the_rule_sets_on_the_bt1886_display_measure_the_file_again() {
        let every: Vec<RuleSet> = RULE_SETS.to_vec();
        for stated in [Transfer::Gamma22, Transfer::Gamma28] {
            assert_eq!(
                ids(&measured_again(&every, stated, &[], Transfer::SdrVideo)),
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
            assert!(notice(stated, None, &every).is_some(), "{stated}");
            assert_eq!(notice(stated, None, &ofcom_curve), None, "{stated}");
        }
    }

    /// Every rule set measures a PNG gamma on the sRGB curve too. Where FFmpeg's tag names a
    /// display gamma of 2.2, the rule sets on the BT.1886 display measure that gamma and a
    /// television as well, and Ofcom and ISO 9241-391 measure Ofcom's curve once, for both.
    #[test]
    fn a_png_gamma_is_measured_on_each_display_a_rule_set_has_not_measured() {
        let every: Vec<RuleSet> = RULE_SETS.to_vec();
        let stated = png(45_455);
        let others = other_displays(stated, Some(Transfer::Gamma22));
        let again: Vec<Vec<&str>> = others
            .iter()
            .enumerate()
            .map(|(at, &other)| ids(&measured_again(&every, stated, &others[..at], other)))
            .collect();
        let all: Vec<&str> = ids(&every);
        assert_eq!(
            again,
            [
                all.clone(),
                vec!["wcag-2-3-1", "trace-2024", "itu-r-bt1702-3", "nhk-jba-2020"],
                all,
            ]
        );
        assert!(
            notice(stated, Some(Transfer::Gamma22), &every)
                .is_some_and(|notice| notice.contains("a gamma of 0.45455"))
        );
        assert_eq!(
            notice(png(55_556), None, &every).as_deref(),
            Some(
                "Measured with the power the PNG states, a gamma of 0.55556, and on the sRGB \
                 curve of viewers that pass over its gAMA chunk; a rule set fails when either \
                 fails."
            )
        );
    }
}
