//! Writes the reference-set results of a release: per rule set, its analysis version and the
//! digest of its detailed results on the Trace Center's test videos, and what changed since the
//! release before.
//!
//! The digests come from the table that the test of
//! `crates/psecheck-core/tests/flash/result_digest.rs` pins next to each analysis version. That
//! test fails whenever a result changes without the table, so the table is the record of the
//! results on every commit, and this task copies it rather than running the analysis again. The
//! reasons are in
//! `docs/adr/0139-each-release-publishes-the-reference-set-results-from-the-pinned-digests.md`.

use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use psecheck_core::rule_set::{RULE_SETS, RuleSet};
use regex::Regex;
use serde_json::{Map, Value, json};

use crate::ffmpeg::cannot;

/// The test file that pins the digests, from the repository root.
pub const DIGEST_FILE: &str = "crates/psecheck-core/tests/flash/result_digest.rs";

/// The version of the format of the file this task writes. It goes up with any change to the
/// format, so that a comparison with an older file knows what it reads.
const FORMAT_VERSION: u64 = 1;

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

/// The reference-set results of version `version`, from the text of [`DIGEST_FILE`], with the
/// changes since `previous` when the file of the release before is given.
pub fn results(
    version: &str,
    digest_file: &str,
    previous: Option<&Value>,
) -> Result<Value, String> {
    let pinned = pinned(digest_file)?;
    let mut rule_sets = Vec::new();
    for rule_set in &RULE_SETS {
        let row = pinned.iter().find(|row| row.variant == variant(rule_set));
        if let Some(row) = row
            && row.analysis_version != rule_set.analysis_version
        {
            return Err(format!(
                "{DIGEST_FILE} pins analysis version {} for {}, and the rule set has {}. Run the tests of psecheck-core.",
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
    let mut file = Map::new();
    file.insert("format_version".into(), json!(FORMAT_VERSION));
    file.insert("tool_version".into(), json!(version));
    if let Some(previous) = previous {
        file.insert("changes".into(), changes(&rule_sets, previous)?);
    }
    file.insert("rule_sets".into(), Value::Array(rule_sets));
    Ok(Value::Object(file))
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
    let digest_path = repository.join(DIGEST_FILE);
    let digest_file =
        fs::read_to_string(&digest_path).map_err(|error| cannot("read", &digest_path, &error))?;
    let previous = previous
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|error| cannot("read", path, &error))?;
            serde_json::from_str::<Value>(&text)
                .map_err(|error| format!("{} is not JSON: {error}", path.display()))
        })
        .transpose()?;
    let results = results(env!("CARGO_PKG_VERSION"), &digest_file, previous.as_ref())?;
    let text = serde_json::to_string_pretty(&results).expect("a JSON value can be written") + "\n";
    fs::write(out, text).map_err(|error| cannot("write", out, &error))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let text = fs::read_to_string(repository().join(DIGEST_FILE)).expect("the digest file");
        let results = results("9.9.9", &text, None).expect("the results");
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
    fn lists_the_rule_sets_whose_version_or_results_changed() {
        let text = fs::read_to_string(repository().join(DIGEST_FILE)).expect("the digest file");
        let mut previous = results("1.0.0", &text, None).expect("the results");
        let first = &mut previous["rule_sets"][0];
        let id = first["id"].clone();
        first["analysis_version"] =
            json!(first["analysis_version"].as_u64().expect("a number") - 1);
        first["trace_results_sha3_256"] = json!("00");
        previous["rule_sets"]
            .as_array_mut()
            .expect("rule sets")
            .pop();
        let now = results("1.1.0", &text, Some(&previous)).expect("the results");
        let changes = now["changes"].as_array().expect("changes");
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert_eq!(changes[0]["id"], id);
        assert_eq!(changes[0]["trace_results_changed"], true);
        assert_eq!(changes[0]["previous_tool_version"], "1.0.0");
        assert_eq!(changes[1]["previous_analysis_version"], Value::Null);
        let unchanged = results(
            "1.1.0",
            &text,
            Some(&results("1.0.0", &text, None).expect("results")),
        )
        .expect("the results");
        assert_eq!(unchanged["changes"], json!([]));
    }
}
