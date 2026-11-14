//! Rebuilds of broadcasts with a documented outcome, analysed under the rule
//! set the regulator applied.
//!
//! Each rebuild in `psecheck_testgen::documented` takes the flash rate,
//! duration and, where stated, the colours and area from a published finding,
//! and fills what the finding leaves out by the rule of
//! `docs/adr/0103-rebuilds-of-documented-broadcasts-take-the-weakest-stimulus-the-finding-allows.md`.
//! A rebuild that fails shows that flashing at the described rate and for the
//! described time fails with luminance and area values psecheck chose. It
//! proves less than the broadcast itself would, see `docs/reference-set/`.

#[expect(
    dead_code,
    reason = "the glue of the flash tests; this file uses only rendering and analysis"
)]
#[path = "flash/support.rs"]
mod support;

use core::ops::Range;

use psecheck_core::analysis::{Failure, Verdict};
use psecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, OFCOM_ANNEX_1, RuleSet, TRACE_2024, WCAG_2_3_1,
};
use psecheck_testgen::documented::{self, Expected, Kind, REBUILDS, Rebuild};
use psecheck_testgen::trace::RuleSet as ListedRuleSet;

use support::analyse;

/// The rule set of the analysis that a rebuild's list name stands for, or
/// `None` for one this build does not have yet.
fn rule_set(listed: ListedRuleSet) -> Option<RuleSet> {
    match listed {
        ListedRuleSet::ItuR => Some(ITU_R_BT1702_3),
        ListedRuleSet::Ofcom => Some(OFCOM_ANNEX_1),
        ListedRuleSet::Wcag => Some(WCAG_2_3_1),
        ListedRuleSet::Iso => Some(ISO_9241_391),
        ListedRuleSet::Trace2024 => Some(TRACE_2024),
        ListedRuleSet::NhkJba => None,
    }
}

fn flash_kind(kind: Kind) -> FlashKind {
    match kind {
        Kind::Luminance => FlashKind::Luminance,
        Kind::Red => FlashKind::Red,
    }
}

/// Whether a failure shares at least one frame with `frames`.
fn overlaps(failure: &Failure, frames: &Range<u64>) -> bool {
    failure.start.frame < frames.end && failure.end.frame >= frames.start
}

/// What a failure says, for a message.
fn describe(failure: &Failure) -> String {
    format!(
        "{} from frame {} to {}, {} transitions over {} of {} pixels",
        failure.kind,
        failure.start.frame,
        failure.end.frame,
        failure.transitions,
        failure.area_pixels,
        failure.region_pixels
    )
}

/// Renders a rebuild, analyses it under each rule set it was judged against,
/// and checks the verdict, the kind of each failure and where it lies.
fn check(rebuild: &Rebuild) {
    let definition = rebuild.definition();
    let over_limits = rebuild.frames_over_limits();
    for &listed in rebuild.rule_sets() {
        let rule_set = rule_set(listed)
            .unwrap_or_else(|| panic!("{}: {listed:?} is not on this build", rebuild.name));
        let analysis = analyse(&definition, &[rule_set]);
        let result = &analysis.results[0];
        let failures: Vec<String> = result.failures.iter().map(describe).collect();
        match rebuild.expected {
            Expected::Fails(kind) => {
                assert_eq!(
                    result.verdict,
                    Verdict::Fail,
                    "{} passes {}",
                    rebuild.name,
                    rule_set.standard
                );
                for failure in &result.failures {
                    assert_eq!(
                        failure.kind,
                        flash_kind(kind),
                        "{} under {}: {failures:?}",
                        rebuild.name,
                        rule_set.standard
                    );
                    assert!(
                        over_limits.iter().any(|frames| overlaps(failure, frames)),
                        "{} under {}: a failure outside the frames {over_limits:?} the finding \
                         names: {failures:?}",
                        rebuild.name,
                        rule_set.standard
                    );
                }
                for frames in &over_limits {
                    assert!(
                        result
                            .failures
                            .iter()
                            .any(|failure| overlaps(failure, frames)),
                        "{} under {}: no failure in the frames {frames:?}: {failures:?}",
                        rebuild.name,
                        rule_set.standard
                    );
                }
            }
            Expected::Passes => assert_eq!(
                result.verdict,
                Verdict::Pass,
                "{} under {}: {failures:?}",
                rebuild.name,
                rule_set.standard
            ),
        }
    }
}

#[test]
fn every_rebuild_has_a_test_here() {
    let names: Vec<&str> = REBUILDS.iter().map(|rebuild| rebuild.name).collect();
    assert_eq!(
        names,
        [
            "pokemon-episode-38",
            "the-x-factor-2009",
            "bbc-news-at-ten-2010",
            "itv-news-2011",
            "clubaholic-trailer-2014",
            "south-east-today-2014",
            "the-voice-uk-2015",
            "big-church-day-out-2015",
            "geo-news-2019",
            "citroen-yes-small-words-2012",
            "citroen-yes-large-word-2012",
            "dolce-gabbana-watches-2007",
        ]
    );
}

#[test]
fn pokemon_episode_38_fails_every_rule_set_with_red_flashes() {
    check(&documented::POKEMON_EPISODE_38);
}

#[test]
fn the_x_factor_2009_fails_ofcom() {
    check(&documented::THE_X_FACTOR_2009);
}

#[test]
fn bbc_news_at_ten_2010_fails_ofcom() {
    check(&documented::BBC_NEWS_AT_TEN_2010);
}

#[test]
fn itv_news_2011_fails_ofcom() {
    check(&documented::ITV_NEWS_2011);
}

#[test]
fn clubaholic_trailer_2014_fails_ofcom_only_in_its_bright_part() {
    check(&documented::CLUBAHOLIC_TRAILER_2014);
}

#[test]
fn south_east_today_2014_fails_ofcom() {
    check(&documented::SOUTH_EAST_TODAY_2014);
}

#[test]
fn the_voice_uk_2015_fails_ofcom_twice() {
    check(&documented::THE_VOICE_UK_2015);
}

#[test]
fn big_church_day_out_2015_fails_ofcom_twice() {
    check(&documented::BIG_CHURCH_DAY_OUT_2015);
}

#[test]
fn geo_news_2019_fails_ofcom_in_each_sequence() {
    check(&documented::GEO_NEWS_2019);
}

#[test]
fn citroen_small_yes_words_fail_ofcom() {
    check(&documented::CITROEN_YES_SMALL_WORDS_2012);
}

#[test]
fn citroen_large_yes_on_its_own_passes_ofcom() {
    check(&documented::CITROEN_YES_LARGE_WORD_2012);
}

#[test]
fn dolce_gabbana_flashing_within_a_quarter_of_the_screen_passes_ofcom() {
    check(&documented::DOLCE_GABBANA_WATCHES_2007);
}
