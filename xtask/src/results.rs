//! Writes the pinned reference-set results of a release and compares them with the release before.
//!
//! See `docs/adr/0238-release-results-name-each-video.md` for where each result comes from.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use seizurecheck_core::rule_set::{RULE_SETS, RuleSet, RuleSetId};
use seizurecheck_testgen::documented::{Expected, Kind, REBUILDS};
use seizurecheck_testgen::pattern::PatternSet;
use seizurecheck_testgen::trace::{RuleSet as ReferenceRuleSet, Verdict as ReferenceVerdict};
use serde_json::{Map, Value, json};

use crate::ffmpeg::cannot;
use crate::footage;

/// The test file that pins the digests, from the repository root.
pub const DIGEST_FILE: &str = "crates/seizurecheck-core/tests/flash/result_digest.rs";

/// The per-video outcomes checked by the Trace result test.
const TRACE_FILE: &str = "crates/seizurecheck-core/tests/flash/trace-reference-results.tsv";

/// The version of the format of the file this task writes. It goes up with any change to the
/// format, so that a comparison refuses a file it cannot read. Why it reads no other format:
/// `docs/adr/0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md`.
const FORMAT_VERSION: u64 = 1;

/// The identifiers of versions 0.6.0 to 0.7.1, which named no edition, and the rule set each named.
/// The comparison with the last of those releases needs them once: without them it would find none of
/// its rule sets and list no changed verdict. They go once version 1.0.0 is out. Why:
/// `docs/adr/0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md`.
const WITHOUT_EDITION: [(&str, RuleSetId); 6] = [
    ("wcag-2-3-1", RuleSetId::Wcag2_3_1),
    ("trace", RuleSetId::Trace2024),
    ("iso-9241-391", RuleSetId::Iso9241_391),
    ("itu-r-bt1702", RuleSetId::ItuRBt1702),
    ("ofcom", RuleSetId::OfcomAnnex1),
    ("nhk-jba", RuleSetId::NhkJba),
];

/// The table in [`DIGEST_FILE`]: its declared length and its body.
static TABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)const PINNED: \[\(RuleSetId, u32, &str\); (\d+)\] = \[(.*?)\n\];")
        .expect("a valid pattern")
});

/// One row of the table: the rule set's name in the code, its analysis version and the digest.
static ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\(\s*RuleSetId::(\w+),\s*(\d+),\s*"([0-9a-f]{64})",?\s*\)"#)
        .expect("a valid pattern")
});

/// A row of the pinned table.
#[derive(Debug, PartialEq, Eq)]
pub struct Pinned {
    /// The name of the `RuleSetId` variant.
    pub variant: String,
    pub analysis_version: u32,
    pub sha3_256: String,
}

/// Reads the pinned table out of the text of [`DIGEST_FILE`]. It refuses a table whose rows it
/// cannot all read, so a change of the file's layout stops this task rather than leaving rows
/// out.
pub fn pinned(text: &str) -> Result<Vec<Pinned>, String> {
    let table = TABLE.captures(text).ok_or_else(|| {
        format!("{DIGEST_FILE} has no table `const PINNED: [(RuleSetId, u32, &str); N]`")
    })?;
    let declared: usize = table[1]
        .parse()
        .map_err(|_| "the table's length is no number")?;
    let rows: Vec<Pinned> = ROW
        .captures_iter(&table[2])
        .map(|row| Pinned {
            variant: row[1].to_owned(),
            analysis_version: row[2].parse().expect("the pattern matched digits"),
            sha3_256: row[3].to_owned(),
        })
        .collect();
    if rows.len() == declared {
        Ok(rows)
    } else {
        Err(format!(
            "{DIGEST_FILE} declares {declared} rows in PINNED, and {} of them could be read",
            rows.len()
        ))
    }
}

/// The name of a rule set's `RuleSetId` variant, as the table writes it.
fn variant(rule_set: &RuleSet) -> String {
    format!("{:?}", rule_set.id)
}

fn rule_set_results(digest_file: &str) -> Result<Vec<Value>, String> {
    let pinned = pinned(digest_file)?;
    let mut rule_sets = Vec::new();
    for rule_set in &RULE_SETS {
        let row = pinned.iter().find(|row| row.variant == variant(rule_set));
        if let Some(row) = row
            && row.analysis_version != rule_set.analysis_version
        {
            return Err(format!(
                "{DIGEST_FILE} pins analysis version {} for {}, and the rule set has {}. Run the tests of seizurecheck-core.",
                row.analysis_version,
                rule_set.id.as_str(),
                rule_set.analysis_version
            ));
        }
        rule_sets.push(json!({
            "id": rule_set.id.as_str(),
            "standard": rule_set.standard,
            "edition": rule_set.edition,
            "analysis_version": rule_set.analysis_version,
            // A rule set that has no Trace video has no digest.
            "trace_results_sha3_256": row.map(|row| row.sha3_256.clone()),
        }));
    }
    if let Some(row) = pinned.iter().find(|row| {
        RULE_SETS
            .iter()
            .all(|rule_set| variant(rule_set) != row.variant)
    }) {
        return Err(format!(
            "{DIGEST_FILE} pins a digest for {}, which is not a rule set",
            row.variant
        ));
    }
    Ok(rule_sets)
}

// The flash test checks the whole file against its results. Refuse a row we cannot publish
// so a change to the pin's format cannot silently drop a verdict. See docs/adr/0238-release-results-name-each-video.md.
fn trace_results(text: &str) -> Result<Value, String> {
    let mut videos = BTreeMap::<&str, Map<String, Value>>::new();
    for (index, line) in text.lines().enumerate() {
        let mut columns = line.split('\t');
        let (id, video, verdict) = match (columns.next(), columns.next(), columns.next()) {
            (Some(id), Some(video), Some(verdict))
                if RULE_SETS.iter().any(|rule_set| rule_set.id.as_str() == id)
                    && video
                        .split_once('/')
                        .is_some_and(|(set, name)| !set.is_empty() && !name.is_empty()) =>
            {
                (id, video, verdict)
            }
            _ => {
                return Err(trace_row_error(
                    index,
                    "expected a rule set, set/test and verdict",
                ));
            }
        };
        let failures: Vec<_> = columns.collect();
        let result = match verdict {
            "pass" if failures.is_empty() => json!({"verdict": verdict}),
            "fail"
                if !failures.is_empty() && failures.iter().all(|failure| !failure.is_empty()) =>
            {
                json!({"verdict": verdict, "failures": failures})
            }
            _ => {
                return Err(trace_row_error(
                    index,
                    "expected a pass or a fail with broken limits",
                ));
            }
        };
        if videos
            .entry(video)
            .or_default()
            .insert(id.to_owned(), result)
            .is_some()
        {
            return Err(trace_row_error(
                index,
                "the video and rule set appear twice",
            ));
        }
    }
    if videos.is_empty() {
        return Err(format!(
            "cannot read Trace verdicts \"{TRACE_FILE}\": expected at least one row"
        ));
    }
    Ok(json!(videos))
}

fn trace_row_error(index: usize, problem: &str) -> String {
    format!(
        "cannot read Trace verdict \"{TRACE_FILE} line {}\": {problem}",
        index + 1
    )
}

fn pattern_expectations() -> Result<Value, String> {
    let patterns = PatternSet::synthetic().map_err(|error| {
        format!("cannot read pattern expectations \"docs/research/data/pattern-synthetic-set.json\": {error}")
    })?;
    let videos: Map<String, Value> = patterns
        .tests()
        .iter()
        .map(|test| {
            let rule_sets: Map<String, Value> = [
                (RuleSetId::ItuRBt1702, test.expect.itu),
                (RuleSetId::OfcomAnnex1, test.expect.ofcom),
                (RuleSetId::Iso9241_391, test.expect.iso),
                (RuleSetId::NhkJba, test.expect.nhk),
            ]
            .into_iter()
            .map(|(id, verdict)| {
                let verdict = match verdict {
                    ReferenceVerdict::Pass => "pass",
                    ReferenceVerdict::Fail => "fail",
                };
                (
                    id.as_str().to_owned(),
                    json!({"expected_pattern_verdict": verdict}),
                )
            })
            .collect();
            (test.id.clone(), Value::Object(rule_sets))
        })
        .collect();
    Ok(Value::Object(videos))
}

fn rebuild_expectations() -> Value {
    let videos: Map<String, Value> = REBUILDS
        .iter()
        .map(|rebuild| {
            let expected = match rebuild.expected {
                Expected::Passes => json!({"expected_verdict": "pass"}),
                Expected::Fails(kind) => {
                    let kind = match kind {
                        Kind::Luminance => "luminance flash",
                        Kind::Red => "red flash",
                    };
                    json!({"expected_verdict": "fail", "failure_kind": kind})
                }
            };
            let rule_sets: Map<String, Value> = rebuild
                .rule_sets()
                .iter()
                .map(|id| {
                    let id = match id {
                        ReferenceRuleSet::ItuR => RuleSetId::ItuRBt1702,
                        ReferenceRuleSet::Ofcom => RuleSetId::OfcomAnnex1,
                        ReferenceRuleSet::Iso => RuleSetId::Iso9241_391,
                        ReferenceRuleSet::Wcag => RuleSetId::Wcag2_3_1,
                        ReferenceRuleSet::Trace2024 => RuleSetId::Trace2024,
                        ReferenceRuleSet::NhkJba => RuleSetId::NhkJba,
                    };
                    (id.as_str().to_owned(), expected.clone())
                })
                .collect();
            (rebuild.name.to_owned(), Value::Object(rule_sets))
        })
        .collect();
    Value::Object(videos)
}

/// The results of an earlier release with the identifiers of [`WITHOUT_EDITION`] replaced by those of
/// today. A field that is not there stays away: what reads it says so.
fn with_editions(mut previous: Value) -> Value {
    for (without, id) in WITHOUT_EDITION {
        let rule_sets = previous.get_mut("rule_sets").and_then(Value::as_array_mut);
        for rule_set in rule_sets.into_iter().flatten() {
            if rule_set["id"] == without {
                rule_set["id"] = json!(id.as_str());
            }
        }
        for source in ["trace", "real_footage"] {
            let videos = previous.get_mut(source).and_then(Value::as_object_mut);
            let outcomes = videos.into_iter().flat_map(Map::values_mut);
            for outcomes in outcomes.filter_map(Value::as_object_mut) {
                if let Some(outcome) = outcomes.remove(without) {
                    outcomes.insert(id.as_str().to_owned(), outcome);
                }
            }
        }
    }
    previous
}

/// The pinned results and checked expectations of version `version`.
fn results(repository: &Path, version: &str, previous: Option<&Value>) -> Result<Value, String> {
    let digest_file = footage::read(&repository.join(DIGEST_FILE))?;
    let rule_sets = rule_set_results(&digest_file)?;
    let trace = trace_results(&footage::read(&repository.join(TRACE_FILE))?)?;
    let footage = real_footage_results(&footage::read(&repository.join(footage::RESULTS_FILE))?)?;
    let mut file = Map::new();
    file.insert("format_version".into(), json!(FORMAT_VERSION));
    file.insert("tool_version".into(), json!(version));
    if let Some(previous) = previous {
        let format = previous.get("format_version");
        if format.and_then(Value::as_u64) != Some(FORMAT_VERSION) {
            let found = format.map_or_else(
                || "no format_version".to_owned(),
                |format| format!("format_version {format}"),
            );
            return Err(format!(
                "cannot compare with the previous results: the file has {found}, and this task reads format_version {FORMAT_VERSION} only"
            ));
        }
        let previous = with_editions(previous.clone());
        file.insert("changes".into(), changes(&rule_sets, &previous)?);
        let verdicts = video_verdict_changes(&trace, &footage, &previous)?;
        file.insert("video_verdict_changes".into(), verdicts);
    }
    file.insert("rule_sets".into(), Value::Array(rule_sets));
    file.insert("trace".into(), trace);
    file.insert("real_footage".into(), footage);
    file.insert("pattern_tests".into(), pattern_expectations()?);
    file.insert("documented_rebuilds".into(), rebuild_expectations());
    Ok(Value::Object(file))
}

fn real_footage_results(text: &str) -> Result<Value, String> {
    let recorded = footage::Results::parse(text).map_err(|error| {
        format!(
            "cannot read real-footage results \"{}\": {error}",
            footage::RESULTS_FILE
        )
    })?;
    Ok(json!(recorded.clips))
}

fn video_verdict_changes(
    trace: &Value,
    footage: &Value,
    previous: &Value,
) -> Result<Value, String> {
    let mut changes = Vec::new();
    for (source, videos) in [("trace", trace), ("real_footage", footage)] {
        let earlier_videos = previous[source].as_object().ok_or_else(|| {
            format!("cannot compare previous results field \"{source}\": expected an object of video results")
        })?;
        for (video, rule_sets) in videos.as_object().expect("video results are objects") {
            let Some(earlier) = earlier_videos.get(video) else {
                continue;
            };
            for (id, outcome) in rule_sets
                .as_object()
                .expect("rule-set outcomes are objects")
            {
                let previous = &earlier[id];
                if matches!(
                    (previous["verdict"].as_str(), outcome["verdict"].as_str()),
                    (Some("pass"), Some("fail")) | (Some("fail"), Some("pass"))
                ) {
                    changes.push(json!({
                        "source": source,
                        "video": video,
                        "rule_set": id,
                        "previous": previous,
                        "current": outcome,
                    }));
                }
            }
        }
    }
    Ok(Value::Array(changes))
}

/// What changed per rule set since the file `previous`: a new rule set, a new analysis version,
/// new results. A rule set whose results changed always has a new analysis version, because the
/// test of [`DIGEST_FILE`] enforces it.
fn changes(rule_sets: &[Value], previous: &Value) -> Result<Value, String> {
    let before = previous["rule_sets"]
        .as_array()
        .ok_or("the previous file has no rule_sets")?;
    let changes: Vec<Value> = rule_sets
        .iter()
        .filter_map(|now| {
            let earlier = before.iter().find(|earlier| earlier["id"] == now["id"]);
            let same = earlier.is_some_and(|earlier| {
                earlier["analysis_version"] == now["analysis_version"]
                    && earlier["trace_results_sha3_256"] == now["trace_results_sha3_256"]
            });
            (!same).then(|| {
                json!({
                    "id": now["id"],
                    "previous_tool_version": previous["tool_version"],
                    "previous_analysis_version": earlier.map_or(Value::Null, |earlier| earlier["analysis_version"].clone()),
                    "analysis_version": now["analysis_version"],
                    "trace_results_changed": earlier.is_none_or(|earlier| earlier["trace_results_sha3_256"] != now["trace_results_sha3_256"]),
                })
            })
        })
        .collect();
    Ok(Value::Array(changes))
}

/// Writes the reference-set results of this version of the workspace to `out`.
pub fn write(repository: &Path, previous: Option<&Path>, out: &Path) -> Result<(), String> {
    let previous = previous
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|error| cannot("read", path, &error))?;
            serde_json::from_str::<Value>(&text)
                .map_err(|error| format!("{} is not JSON: {error}", path.display()))
        })
        .transpose()?;
    let results = results(repository, env!("CARGO_PKG_VERSION"), previous.as_ref())?;
    let text = serde_json::to_string_pretty(&results).expect("a JSON value can be written") + "\n";
    fs::write(out, text).map_err(|error| cannot("write", out, &error))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::env;

    use crate::repository;

    const SAMPLE: &str = r#"
const PINNED: [(RuleSetId, u32, &str); 2] = [
    (
        RuleSetId::ItuRBt1702,
        3,
        "48abeafdd7929ee591af348f6be7d2e99cd9265144da4fa6bb490d61293aeac1",
    ),
    (RuleSetId::Trace2024, 2, "6eee32b46fee116a11b168e4b136b675119fd66f94a8cb164d76d09cef1b89df"),
];
"#;

    #[test]
    fn reads_every_row_of_the_table() {
        assert_eq!(
            pinned(SAMPLE),
            Ok(vec![
                Pinned {
                    variant: "ItuRBt1702".to_owned(),
                    analysis_version: 3,
                    sha3_256: "48abeafdd7929ee591af348f6be7d2e99cd9265144da4fa6bb490d61293aeac1"
                        .to_owned(),
                },
                Pinned {
                    variant: "Trace2024".to_owned(),
                    analysis_version: 2,
                    sha3_256: "6eee32b46fee116a11b168e4b136b675119fd66f94a8cb164d76d09cef1b89df"
                        .to_owned(),
                },
            ])
        );
    }

    #[test]
    fn refuses_a_table_with_a_row_it_cannot_read() {
        let text = SAMPLE.replace("; 2]", "; 3]");
        assert!(
            pinned(&text)
                .expect_err("a row too few")
                .contains("declares 3 rows")
        );
        assert!(pinned("no table").is_err());
    }

    #[test]
    fn reads_the_table_of_the_repository_for_every_rule_set_it_pins() {
        let results = results(repository(), "9.9.9", None).expect("the results");
        let rule_sets = results["rule_sets"].as_array().expect("rule sets");
        assert_eq!(rule_sets.len(), RULE_SETS.len());
        assert_eq!(results["tool_version"], "9.9.9");
        assert!(
            rule_sets
                .iter()
                .all(|rule_set| rule_set["analysis_version"].is_u64())
        );
    }

    #[test]
    fn publishes_trace_and_real_footage_outcomes() {
        let release = results(repository(), "9.9.9", None).expect("the results");
        assert_eq!(release["format_version"], 1);
        assert_eq!(
            release["trace"]["broadcast_30fps_inf02/f003tf01_f005ico01"]["itu-r-bt1702-3"]["verdict"],
            "pass",
            "publish the verdict seizurecheck gave the Trace video"
        );
        let trace = release["trace"].as_object().expect("Trace results");
        assert_eq!(trace.len(), 346);
        assert_eq!(
            trace
                .iter()
                .filter(|(video, outcomes)| {
                    video.starts_with("scene_30fps_0p1rl/")
                        && outcomes["nhk-jba-2020"]["verdict"].is_string()
                })
                .count(),
            12
        );
        assert!(
            release["real_footage"]["DOD_100849516-720x406-800k.mp4"]["wcag-2-2-sc-2-3-1"]
                ["analysis_version"].is_u64()
        );
        assert!(
            release["real_footage"]["DOD_100849516-720x406-800k.mp4 from 1:00 to 1:10"]["wcag-2-2-sc-2-3-1"]
                ["analysis_version"].is_u64()
        );
    }

    #[test]
    fn copies_whole_file_and_time_range_versions_and_no_verdict() {
        let footage = real_footage_results(
            r#"
[clips."meadow.mp4"]
wcag-2-2-sc-2-3-1 = { verdict = "fail", analysis_version = 3 }
[clips."meadow.mp4 from 1:00 to 1:10"]
wcag-2-2-sc-2-3-1 = { verdict = "pass", analysis_version = 5 }
[clips."dark.mkv"]
no_verdict = "the file has no video"
"#,
        )
        .expect("valid recordings");
        assert_eq!(
            footage,
            json!({
                "meadow.mp4": {"wcag-2-2-sc-2-3-1": {"verdict": "fail", "analysis_version": 3}},
                "meadow.mp4 from 1:00 to 1:10": {"wcag-2-2-sc-2-3-1": {"verdict": "pass", "analysis_version": 5}},
                "dark.mkv": {"no_verdict": "the file has no video"}
            })
        );
    }

    #[test]
    fn lists_verdict_changes_only_for_matching_videos_and_rule_sets() {
        let mut previous = results(repository(), "1.0.0", None).expect("the results");
        previous["trace"]["broadcast_30fps_inf02/f003tf01_f005ico01"]["itu-r-bt1702-3"] =
            json!({"verdict": "fail", "failures": ["luminance flash"]});
        previous["real_footage"]["DOD_100849516-720x406-800k.mp4"]["wcag-2-2-sc-2-3-1"]["analysis_version"] =
            json!(8);
        previous["real_footage"]["DOD_100849516-720x406-800k.mp4 from 1:00 to 1:10"] =
            json!({"no_verdict": "the file has no video"});
        previous["real_footage"]["removed.mp4"]["trace"] = json!({"verdict": "pass"});
        let now = results(repository(), "1.1.0", Some(&previous)).expect("the results");
        assert_eq!(
            now["video_verdict_changes"],
            json!([{
                "source": "trace",
                "video": "broadcast_30fps_inf02/f003tf01_f005ico01",
                "rule_set": "itu-r-bt1702-3",
                "previous": {"verdict": "fail", "failures": ["luminance flash"]},
                "current": {"verdict": "pass"},
            }])
        );
    }

    /// The results file of version 0.7.1 names the rule sets without their edition.
    #[test]
    fn finds_the_rule_sets_of_a_release_that_named_no_edition() {
        const VIDEO: &str = "broadcast_30fps_inf02/f003tf01_f005ico01";
        const CLIP: &str = "DOD_100849516-720x406-800k.mp4";
        let mut previous = results(repository(), "0.7.1", None).expect("the results");
        // As `RuleSetId::as_str` has them at the tag v0.7.1 and now.
        let renamed = [
            ("wcag-2-3-1", "wcag-2-2-sc-2-3-1"),
            ("trace", "trace-2024"),
            ("iso-9241-391", "iso-9241-391-2016"),
            ("itu-r-bt1702", "itu-r-bt1702-3"),
            ("ofcom", "ofcom-2017"),
            ("nhk-jba", "nhk-jba-2020"),
        ];
        for (without, id) in renamed {
            for rule_set in previous["rule_sets"].as_array_mut().expect("rule sets") {
                if rule_set["id"] == id {
                    rule_set["id"] = json!(without);
                }
            }
            for source in ["trace", "real_footage"] {
                for (_, outcomes) in previous[source].as_object_mut().expect("videos") {
                    let outcomes = outcomes.as_object_mut().expect("outcomes");
                    if let Some(outcome) = outcomes.remove(id) {
                        outcomes.insert(without.to_owned(), outcome);
                    }
                }
            }
        }
        let same = results(repository(), "1.0.0", Some(&previous)).expect("the results");
        assert_eq!(same["changes"], json!([]));
        assert_eq!(same["video_verdict_changes"], json!([]));

        let mut expected = Vec::new();
        for (without, id) in renamed {
            for (source, video) in [("trace", VIDEO), ("real_footage", CLIP)] {
                let now = same[source][video][id].clone();
                let other = match now["verdict"].as_str() {
                    Some("pass") => "fail",
                    Some(_) => "pass",
                    // No set of Trace videos applies to every rule set.
                    None => continue,
                };
                previous[source][video][without]["verdict"] = json!(other);
                expected.push((source, id, other));
            }
        }
        let flipped = results(repository(), "1.0.0", Some(&previous)).expect("the results");
        let mut found: Vec<_> = flipped["video_verdict_changes"]
            .as_array()
            .expect("changes")
            .iter()
            .map(|change| {
                let text = |field: &Value| field.as_str().expect("a text").to_owned();
                (
                    text(&change["source"]),
                    text(&change["rule_set"]),
                    text(&change["previous"]["verdict"]),
                )
            })
            .collect();
        found.sort();
        let mut expected: Vec<_> = expected
            .into_iter()
            .map(|(source, id, verdict)| (source.to_owned(), id.to_owned(), verdict.to_owned()))
            .collect();
        expected.sort();
        assert!(expected.len() > renamed.len(), "{expected:?}");
        assert_eq!(found, expected);
    }

    #[test]
    fn lists_a_real_footage_verdict_flip_with_both_recorded_versions() {
        let before = json!({
            "trace": {},
            "real_footage": {"meadow.mp4": {"wcag-2-2-sc-2-3-1": {"verdict": "fail", "analysis_version": 3}}}
        });
        let trace = json!({});
        let footage = json!({
            "meadow.mp4": {"wcag-2-2-sc-2-3-1": {"verdict": "pass", "analysis_version": 5}},
            "new.mp4": {"wcag-2-2-sc-2-3-1": {"verdict": "pass", "analysis_version": 5}},
        });
        assert_eq!(
            video_verdict_changes(&trace, &footage, &before).expect("the comparison"),
            json!([{
                "source": "real_footage",
                "video": "meadow.mp4",
                "rule_set": "wcag-2-2-sc-2-3-1",
                "previous": {"verdict": "fail", "analysis_version": 3},
                "current": {"verdict": "pass", "analysis_version": 5},
            }])
        );
    }

    #[test]
    fn publishes_the_checked_pattern_and_rebuild_expectations() {
        let release = results(repository(), "9.9.9", None).expect("the results");
        assert_eq!(
            release["pattern_tests"]["pairs-5"]["nhk-jba-2020"],
            json!({"expected_pattern_verdict": "pass"})
        );
        assert_eq!(
            release["documented_rebuilds"]["citroen-yes-large-word-2012"]["ofcom-2017"],
            json!({"expected_verdict": "pass"})
        );
        assert_eq!(
            release["documented_rebuilds"]["pokemon-episode-38"]["nhk-jba-2020"],
            json!({"expected_verdict": "fail", "failure_kind": "red flash"})
        );
    }

    #[test]
    fn refuses_a_previous_file_of_another_format() {
        let current = results(repository(), "1.0.0", None).expect("the results");
        let mut without_format = current.clone();
        without_format
            .as_object_mut()
            .expect("results")
            .remove("format_version");
        let numbered = |format: Value| {
            let mut previous = current.clone();
            previous["format_version"] = format;
            previous
        };
        for (previous, found) in [
            (numbered(json!(2)), "format_version 2"),
            (numbered(json!(0)), "format_version 0"),
            (numbered(json!("1")), "format_version \"1\""),
            (numbered(Value::Null), "format_version null"),
            (without_format, "no format_version"),
            // Without any other field, so that the format is checked before any field is read.
            (json!({}), "no format_version"),
            (json!({"format_version": 3}), "format_version 3"),
        ] {
            assert_eq!(
                results(repository(), "1.1.0", Some(&previous)),
                Err(format!(
                    "cannot compare with the previous results: the file has {found}, and this task reads format_version 1 only"
                )),
                "{found}"
            );
        }
    }

    #[test]
    fn writes_no_file_when_the_previous_file_has_another_format() {
        let directory = env::temp_dir().join(format!(
            "seizurecheck-xtask-results-{}-another-format",
            std::process::id()
        ));
        // A directory of this name left by an earlier process of the same number goes first.
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir(&directory).expect("the temporary directory can be written");
        let previous = directory.join("previous.json");
        let out = directory.join("reference-results.json");
        fs::write(&previous, r#"{"format_version": 2}"#).expect("the file can be written");
        let written = write(repository(), Some(&previous), &out);
        let left = out.exists();
        let _ = fs::remove_dir_all(&directory);
        assert_eq!(
            written,
            Err(
                "cannot compare with the previous results: the file has format_version 2, and this task reads format_version 1 only"
                    .to_owned()
            )
        );
        assert!(!left, "no results file is written");
    }

    #[test]
    fn lists_the_rule_sets_whose_version_or_results_changed() {
        let mut previous = results(repository(), "1.0.0", None).expect("the results");
        let first = &mut previous["rule_sets"][0];
        let id = first["id"].clone();
        first["analysis_version"] =
            json!(first["analysis_version"].as_u64().expect("a number") - 1);
        first["trace_results_sha3_256"] = json!("00");
        previous["rule_sets"]
            .as_array_mut()
            .expect("rule sets")
            .pop();
        let now = results(repository(), "1.1.0", Some(&previous)).expect("the results");
        let changes = now["changes"].as_array().expect("changes");
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert_eq!(changes[0]["id"], id);
        assert_eq!(changes[0]["trace_results_changed"], true);
        assert_eq!(changes[0]["previous_tool_version"], "1.0.0");
        assert_eq!(changes[1]["previous_analysis_version"], Value::Null);
        let unchanged = results(
            repository(),
            "1.1.0",
            Some(&results(repository(), "1.0.0", None).expect("results")),
        )
        .expect("the results");
        assert_eq!(unchanged["changes"], json!([]));
    }
}
