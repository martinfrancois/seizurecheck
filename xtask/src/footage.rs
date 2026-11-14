//! Runs real footage through the `psecheck` command and compares the verdicts with the ones
//! pinned in the repository.
//!
//! Two kinds of footage take part. The harmless clips of the public media repository come from
//! its manifest at the commit [`LIST_FILE`] pins, so the clips' digests live in that manifest
//! alone. The footage that flashes comes from its original sources, each named in [`LIST_FILE`]
//! by address and digest. Every file is kept in the directory [`CACHE_VARIABLE`] names, outside
//! the checkout, and checked by its SHA3-256 digest before each use. [`RESULTS_FILE`] pins what
//! psecheck said about each clip, so a change to the analysis shows which real clips changed
//! verdict. The reasons are in
//! `docs/adr/0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::dist;
use crate::ffmpeg::{self, cannot, is_digest, is_name, sha3_256_of};

/// The list of real footage, from the repository root.
pub const LIST_FILE: &str = "docs/reference-set/real-footage.toml";

/// The verdicts psecheck gave each clip, from the repository root.
pub const RESULTS_FILE: &str = "docs/reference-set/real-footage-results.toml";

/// The environment variable that names the directory the clips are kept in.
pub const CACHE_VARIABLE: &str = "PSECHECK_FOOTAGE";

const COMMIT_PLACEHOLDER: &str = "{commit}";
const FILE_PLACEHOLDER: &str = "{file}";
/// The file of the media repository that lists its clips.
const MANIFEST_FILE: &str = "manifest.json";
/// What a download is called until its digest has been checked.
const PARTIAL_SUFFIX: &str = ".partial";

/// The exit codes of `psecheck`, as `docs/reading-the-output.md` defines them. They repeat the
/// constants of `crates/psecheck-cli/src/no_verdict.rs`, a binary crate this task can't import.
const EXIT_PASS: i32 = 0;
const EXIT_FAIL: i32 = 1;
const EXIT_NO_VERDICT: i32 = 2;

/// The contents of [`LIST_FILE`].
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    media: Media,
    harmless: Harmless,
    #[serde(default)]
    flashing: Vec<Flashing>,
    #[serde(default)]
    finding: Vec<Finding>,
}

/// The public media repository, pinned at one commit.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Media {
    /// The repository's page, for readers.
    #[expect(dead_code, reason = "read by people, not by the task")]
    repository: String,
    /// The commit whose manifest and clips are used.
    commit: String,
    /// The digest of the manifest at that commit.
    manifest_sha3_256: String,
    /// Where a file of the repository is downloaded from, with placeholders for the commit and
    /// the file's path in the repository.
    download: String,
}

/// What every harmless clip is expected to get.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Harmless {
    /// The verdict expected under every rule set.
    expected: Verdict,
    /// Why, for readers.
    #[expect(dead_code, reason = "read by people, not by the task")]
    basis: String,
}

/// Footage that flashes, fetched from its original source.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Flashing {
    /// The name the file is kept under in the cache and known by in the results.
    file: String,
    #[expect(dead_code, reason = "read by people, not by the task")]
    title: String,
    #[expect(dead_code, reason = "read by people, not by the task")]
    credit: String,
    /// The page the file is published on.
    #[expect(dead_code, reason = "read by people, not by the task")]
    page: String,
    /// The address of the file itself.
    url: String,
    #[expect(dead_code, reason = "read by people, not by the task")]
    size: u64,
    sha3_256: String,
    #[expect(dead_code, reason = "read by people, not by the task")]
    licence: Licence,
    /// The parts of the file that flash, in seconds from its start.
    #[expect(dead_code, reason = "read by people, not by the task")]
    ranges: Vec<Range>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(dead_code, reason = "read by people, not by the task")]
struct Licence {
    name: String,
    url: String,
    statement_url: String,
    read_on: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(dead_code, reason = "read by people, not by the task")]
struct Range {
    start: f64,
    end: f64,
    what: String,
}

/// A difference between what a clip is expected to get and what psecheck gave it, written down
/// so that a run can tell a known difference from a new one.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Finding {
    clip: String,
    /// The rule set whose verdict differs, or none when psecheck gave no verdict at all.
    rule_set: Option<String>,
    /// What the finding is, for readers.
    #[expect(dead_code, reason = "read by people, not by the task")]
    note: String,
}

/// A pass or a fail, as the JSON report writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Pass,
    Fail,
}

impl Verdict {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
        }
    }
}

/// One rule set's result for one clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSetResult {
    pub verdict: Verdict,
    pub analysis_version: u32,
}

/// What psecheck said about one clip.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum Observation {
    /// No verdict, with the reason psecheck gave.
    NoVerdict { no_verdict: String },
    /// The result of each rule set, by its identifier.
    Verdicts(BTreeMap<String, RuleSetResult>),
}

/// The contents of [`RESULTS_FILE`]: the observation of each clip, by its name.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Results {
    #[serde(default)]
    clips: BTreeMap<String, Observation>,
}

/// The part of the media repository's manifest this task reads.
#[derive(Debug, Deserialize)]
struct Manifest {
    clips: Vec<ManifestClip>,
}

#[derive(Debug, Deserialize)]
struct ManifestClip {
    file: String,
    sha3_256: String,
}

/// Which list a clip comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Harmless,
    Flashing,
}

/// One file to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    /// The file's name in the cache and in the results.
    pub name: String,
    pub kind: Kind,
    pub url: String,
    pub sha3_256: String,
}

impl List {
    /// Reads the text of [`LIST_FILE`].
    pub fn parse(text: &str) -> Result<Self, String> {
        let list: Self = toml::from_str(text).map_err(|error| error.to_string())?;
        if !list.media.download.starts_with("https://")
            || !list.media.download.contains(COMMIT_PLACEHOLDER)
            || !list.media.download.contains(FILE_PLACEHOLDER)
        {
            return Err(format!(
                "the media download address {:?} must start with https:// and hold {COMMIT_PLACEHOLDER} and {FILE_PLACEHOLDER}",
                list.media.download
            ));
        }
        if !is_name(&list.media.commit) || !is_digest(&list.media.manifest_sha3_256) {
            return Err(
                "the media commit must be a plain name and the manifest digest 64 lower-case hexadecimal digits"
                    .to_owned(),
            );
        }
        for flashing in &list.flashing {
            if !flashing.url.starts_with("https://") {
                return Err(format!(
                    "{}: the address {:?} does not start with https://",
                    flashing.file, flashing.url
                ));
            }
            if !is_digest(&flashing.sha3_256) {
                return Err(format!(
                    "{}: the digest is not 64 lower-case hexadecimal digits",
                    flashing.file
                ));
            }
        }
        Ok(list)
    }

    /// The manifest of the pinned commit: where it is downloaded from and its digest.
    pub fn manifest(&self) -> Clip {
        Clip {
            name: format!("pse-reference-media-{}-{MANIFEST_FILE}", self.media.commit),
            kind: Kind::Harmless,
            url: self.media_url(MANIFEST_FILE),
            sha3_256: self.media.manifest_sha3_256.clone(),
        }
    }

    fn media_url(&self, file: &str) -> String {
        self.media
            .download
            .replace(COMMIT_PLACEHOLDER, &self.media.commit)
            .replace(FILE_PLACEHOLDER, file)
    }

    /// Every clip: the harmless ones from the manifest's text, in its order, then the ones
    /// that flash, in the list's order.
    pub fn clips(&self, manifest: &str) -> Result<Vec<Clip>, String> {
        let manifest: Manifest = serde_json::from_str(manifest)
            .map_err(|error| format!("cannot read the media manifest: {error}"))?;
        let mut clips = Vec::new();
        for clip in manifest.clips {
            let name = clip.file.rsplit('/').next().unwrap_or_default().to_owned();
            clips.push(Clip {
                url: self.media_url(&clip.file),
                name,
                kind: Kind::Harmless,
                sha3_256: clip.sha3_256,
            });
        }
        clips.extend(self.flashing.iter().map(|flashing| Clip {
            name: flashing.file.clone(),
            kind: Kind::Flashing,
            url: flashing.url.clone(),
            sha3_256: flashing.sha3_256.clone(),
        }));
        let mut names = BTreeSet::new();
        for clip in &clips {
            if !is_name(&clip.name) || !is_digest(&clip.sha3_256) {
                return Err(format!(
                    "the clip {:?} needs a name of A-Z, a-z, 0-9, '.', '_' and '-' and a digest of 64 lower-case hexadecimal digits",
                    clip.name
                ));
            }
            if !names.insert(clip.name.as_str()) {
                return Err(format!("two clips are called {}", clip.name));
            }
        }
        for finding in &self.finding {
            if !names.contains(finding.clip.as_str()) {
                return Err(format!(
                    "a finding names the clip {}, which is not in the list",
                    finding.clip
                ));
            }
        }
        Ok(clips)
    }

    /// The differences between what the observed clips are expected to get and what psecheck
    /// gave them that no finding explains, and the findings that no longer match a difference.
    pub fn unexplained(
        &self,
        clips: &[Clip],
        observed: &BTreeMap<String, Observation>,
    ) -> Vec<String> {
        let mut differences = BTreeSet::new();
        for clip in clips {
            match observed.get(&clip.name) {
                Some(Observation::NoVerdict { .. }) => {
                    differences.insert((clip.name.as_str(), None));
                }
                // Footage that flashes has no expected verdict, only the expectation of one.
                Some(Observation::Verdicts(results)) if clip.kind == Kind::Harmless => {
                    for (rule_set, result) in results {
                        if result.verdict != self.harmless.expected {
                            differences.insert((clip.name.as_str(), Some(rule_set.as_str())));
                        }
                    }
                }
                Some(Observation::Verdicts(_)) | None => {}
            }
        }
        let known: BTreeSet<(&str, Option<&str>)> = self
            .finding
            .iter()
            .map(|finding| (finding.clip.as_str(), finding.rule_set.as_deref()))
            .collect();
        let mut problems = Vec::new();
        for (clip, rule_set) in &differences {
            if !known.contains(&(*clip, *rule_set)) {
                problems.push(match rule_set {
                    None => format!(
                        "{clip}: psecheck gave no verdict, and no finding in {LIST_FILE} says why"
                    ),
                    Some(rule_set) => format!(
                        "{clip}: {rule_set} is not {}, and no finding in {LIST_FILE} says why",
                        self.harmless.expected.as_str()
                    ),
                });
            }
        }
        for (clip, rule_set) in &known {
            if observed.contains_key(*clip) && !differences.contains(&(*clip, *rule_set)) {
                problems.push(format!(
                    "{clip}: the finding about {} in {LIST_FILE} no longer matches what psecheck gives; remove it",
                    rule_set.unwrap_or("the missing verdict")
                ));
            }
        }
        problems
    }
}

impl Results {
    /// Reads the text of [`RESULTS_FILE`].
    pub fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|error| error.to_string())
    }

    /// The text of [`RESULTS_FILE`] for these results, in a fixed order.
    pub fn to_text(&self) -> String {
        let mut text = String::from(
            "# What psecheck said about each clip of docs/reference-set/real-footage.toml.\n\
             # Written by `cargo xtask real-footage --record`; docs/reference-set/real-footage.md says\n\
             # when to record again.\n",
        );
        for (name, observation) in &self.clips {
            write!(text, "\n[clips.{}]\n", key(name)).expect("writing to a String cannot fail");
            match observation {
                Observation::NoVerdict { no_verdict } => {
                    writeln!(text, "no_verdict = {}", quoted(no_verdict))
                        .expect("writing to a String cannot fail");
                }
                Observation::Verdicts(results) => {
                    for (rule_set, result) in results {
                        writeln!(
                            text,
                            "{} = {{ verdict = \"{}\", analysis_version = {} }}",
                            key(rule_set),
                            result.verdict.as_str(),
                            result.analysis_version
                        )
                        .expect("writing to a String cannot fail");
                    }
                }
            }
        }
        text
    }

    /// These results with the observed clips replaced, and every clip that is no longer in the
    /// list left out.
    #[must_use]
    pub fn recorded(&self, clips: &[Clip], observed: &BTreeMap<String, Observation>) -> Self {
        let names: BTreeSet<&str> = clips.iter().map(|clip| clip.name.as_str()).collect();
        let mut recorded: BTreeMap<String, Observation> = self
            .clips
            .iter()
            .filter(|(name, _)| names.contains(name.as_str()))
            .map(|(name, observation)| (name.clone(), observation.clone()))
            .collect();
        recorded.extend(
            observed
                .iter()
                .map(|(name, observation)| (name.clone(), observation.clone())),
        );
        Self { clips: recorded }
    }

    /// How the observed clips differ from these results, one line per difference, and the
    /// pinned clips that are no longer in the list.
    #[must_use]
    pub fn differences(
        &self,
        clips: &[Clip],
        observed: &BTreeMap<String, Observation>,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        let names: BTreeSet<&str> = clips.iter().map(|clip| clip.name.as_str()).collect();
        for name in self.clips.keys() {
            if !names.contains(name.as_str()) {
                lines.push(format!(
                    "{name}: pinned in {RESULTS_FILE} but no longer in the list"
                ));
            }
        }
        for (name, now) in observed {
            match self.clips.get(name) {
                None => lines.push(format!("{name}: no result pinned in {RESULTS_FILE}")),
                Some(pinned) if pinned == now => {}
                Some(pinned) => lines.push(format!(
                    "{name}: pinned {}, now {}",
                    describe(pinned),
                    describe(now)
                )),
            }
        }
        lines
    }
}

/// An observation in one line, such as `itu-r-bt1702-3 pass (3), wcag-2-3-1 fail (2)`.
#[must_use]
pub fn describe(observation: &Observation) -> String {
    match observation {
        Observation::NoVerdict { no_verdict } => format!("no verdict: {no_verdict}"),
        Observation::Verdicts(results) => results
            .iter()
            .map(|(rule_set, result)| {
                format!(
                    "{rule_set} {} ({})",
                    result.verdict.as_str(),
                    result.analysis_version
                )
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// A key as TOML writes it: bare when TOML allows that, quoted otherwise.
fn key(text: &str) -> String {
    let bare = !text.is_empty()
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_-".contains(character));
    if bare { text.to_owned() } else { quoted(text) }
}

/// A string as TOML writes it, with quotes and escapes.
fn quoted(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

/// The part of psecheck's JSON report this task reads.
#[derive(Deserialize)]
struct Report {
    rule_sets: Vec<ReportedRuleSet>,
}

#[derive(Deserialize)]
struct ReportedRuleSet {
    id: String,
    verdict: Verdict,
    analysis_version: u32,
}

/// What a run of `psecheck --json - <file>` says, from its exit code and its output. `path`
/// is the file psecheck read, which a reason for no verdict may name; it is replaced by `name`
/// so that the results hold no path of one machine.
pub fn observation(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    path: &str,
    name: &str,
) -> Result<Observation, String> {
    match code {
        Some(EXIT_PASS | EXIT_FAIL) => {
            let report: Report = serde_json::from_str(stdout)
                .map_err(|error| format!("cannot read psecheck's JSON report: {error}"))?;
            Ok(Observation::Verdicts(
                report
                    .rule_sets
                    .into_iter()
                    .map(|rule_set| {
                        (
                            rule_set.id,
                            RuleSetResult {
                                verdict: rule_set.verdict,
                                analysis_version: rule_set.analysis_version,
                            },
                        )
                    })
                    .collect(),
            ))
        }
        Some(EXIT_NO_VERDICT) => Ok(Observation::NoVerdict {
            no_verdict: stderr.trim().replace(path, name),
        }),
        Some(other) => Err(format!(
            "psecheck ended with code {other} and said: {}",
            stderr.trim()
        )),
        None => Err("psecheck was stopped by a signal, which is how the system ends a program when memory runs out".to_owned()),
    }
}

/// Where a clip is now.
#[derive(Debug, PartialEq, Eq)]
pub enum Present {
    /// In the cache, with the listed digest.
    At(PathBuf),
    /// Not in the cache, and not downloaded because the run is offline.
    Skipped,
}

/// Makes the cache hold `clip` with its listed digest, downloading it unless `offline`.
/// A file with another digest is an error and stays where it is.
pub fn ensure(
    clip: &Clip,
    cache: &Path,
    offline: bool,
    download: impl FnOnce(&str, &Path) -> Result<(), String>,
) -> Result<Present, String> {
    let path = cache.join(&clip.name);
    if !path
        .try_exists()
        .map_err(|error| cannot("read", &path, &error))?
    {
        if offline {
            return Ok(Present::Skipped);
        }
        let partial = cache.join(format!("{}{PARTIAL_SUFFIX}", clip.name));
        download(&clip.url, &partial)?;
        check_digest(clip, &partial)
            .map_err(|problem| format!("{problem} The next run downloads it again."))?;
        fs::rename(&partial, &path).map_err(|error| cannot("move into place", &path, &error))?;
        return Ok(Present::At(path));
    }
    check_digest(clip, &path).map_err(|problem| {
        format!("{problem} The file is left as it is; remove it to download it again.")
    })?;
    Ok(Present::At(path))
}

fn check_digest(clip: &Clip, path: &Path) -> Result<(), String> {
    let found = sha3_256_of(path).map_err(|error| cannot("read", path, &error))?;
    if found == clip.sha3_256 {
        Ok(())
    } else {
        Err(format!(
            "{} has the SHA3-256 digest {found}, and the list expects {} for {}.",
            path.display(),
            clip.sha3_256,
            clip.url
        ))
    }
}

/// The clips a selection names, in the order of `clips` and each once: every clip for an empty
/// selection, the clips of a kind for `harmless` or `flashing`, and single clips by name.
pub fn selected<'a>(clips: &'a [Clip], selection: &[String]) -> Result<Vec<&'a Clip>, String> {
    if let Some(name) = selection
        .iter()
        .find(|name| !clips.iter().any(|clip| clip.is_named_by(name)))
    {
        return Err(format!("no clip is called {name}"));
    }
    Ok(clips
        .iter()
        .filter(|clip| selection.is_empty() || selection.iter().any(|name| clip.is_named_by(name)))
        .collect())
}

impl Clip {
    /// Whether a selection names this clip, by its kind or by its name.
    fn is_named_by(&self, name: &str) -> bool {
        match name {
            "harmless" => self.kind == Kind::Harmless,
            "flashing" => self.kind == Kind::Flashing,
            _ => self.name == name,
        }
    }
}

/// Runs `psecheck --json - <path>` and reads what it says.
pub fn run_psecheck(psecheck: &Path, path: &Path, name: &str) -> Result<Observation, String> {
    let output = Command::new(psecheck)
        .args(["--json", "-"])
        .arg(path)
        .output()
        .map_err(|error| format!("cannot start {}: {error}", psecheck.display()))?;
    observation(
        output.status.code(),
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
        &path.display().to_string(),
        name,
    )
}

/// Builds the `psecheck` command in the release profile and returns where it is.
pub fn build_psecheck(repository: &Path) -> Result<PathBuf, String> {
    let output = ffmpeg::cargo()
        .args([
            "build",
            "--locked",
            "--release",
            "--package",
            dist::PACKAGE,
            "--message-format=json-render-diagnostics",
        ])
        .current_dir(repository)
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|error| format!("cannot start cargo: {error}"))?;
    if !output.status.success() {
        return Err(format!("cargo build failed: {}", output.status));
    }
    executable(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| format!("cargo built no executable called {}", dist::PROGRAM))
}

/// The path of the `psecheck` executable in Cargo's JSON messages.
fn executable(messages: &str) -> Option<PathBuf> {
    messages.lines().find_map(|line| {
        let message: serde_json::Value = serde_json::from_str(line).ok()?;
        (message["reason"] == "compiler-artifact" && message["target"]["name"] == dist::PROGRAM)
            .then(|| message["executable"].as_str().map(PathBuf::from))
            .flatten()
    })
}

/// Reads a file of the repository, or says which one could not be read.
pub fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| cannot("read", path, &error))
}

/// Writes a file, or says which one could not be written.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|error| cannot("write", path, &error))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::env;

    const DIGEST_A: &str = "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a";
    const DIGEST_B: &str = "bfe7663e16ba0a07efe698c6009d6c2602d6ba8192f5cdf08273eb457b1ef109";
    const DIGEST_C: &str = "cd60f53c598d54a0de40d9e35307a7c092b65fdd8dbcf3a71c389d1df5f241a0";

    const MANIFEST: &str = r#"{
      "schema_version": 1,
      "clips": [
        { "file": "clips/meadow.mp4", "sha3_256": "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a", "size": 10, "title": "Meadow" },
        { "file": "clips/clock.webp", "sha3_256": "bfe7663e16ba0a07efe698c6009d6c2602d6ba8192f5cdf08273eb457b1ef109", "size": 20 }
      ]
    }"#;

    fn list_text(findings: &str) -> String {
        format!(
            r#"
[media]
repository = "https://example.org/media"
commit = "0123abc"
manifest_sha3_256 = "{DIGEST_C}"
download = "https://example.org/media/raw/{{commit}}/{{file}}"

[harmless]
expected = "pass"
basis = "ordinary footage"

[[flashing]]
file = "storm.webm"
title = "Storm"
credit = "Someone"
page = "https://example.org/storm"
url = "https://example.org/storm.webm"
size = 30
sha3_256 = "{DIGEST_C}"
licence = {{ name = "CC BY 4.0", url = "https://creativecommons.org/licenses/by/4.0/", statement_url = "https://example.org/storm", read_on = "2026-11-14" }}
ranges = [{{ start = 0.5, end = 1.5, what = "lightning" }}]
{findings}"#
        )
    }

    fn list(findings: &str) -> List {
        List::parse(&list_text(findings)).expect("the sample list is valid")
    }

    fn clips() -> Vec<Clip> {
        list("")
            .clips(MANIFEST)
            .expect("the sample manifest is valid")
    }

    fn verdicts(results: &[(&str, Verdict, u32)]) -> Observation {
        Observation::Verdicts(
            results
                .iter()
                .map(|(rule_set, verdict, analysis_version)| {
                    (
                        (*rule_set).to_owned(),
                        RuleSetResult {
                            verdict: *verdict,
                            analysis_version: *analysis_version,
                        },
                    )
                })
                .collect(),
        )
    }

    fn observed(entries: &[(&str, Observation)]) -> BTreeMap<String, Observation> {
        entries
            .iter()
            .map(|(name, observation)| ((*name).to_owned(), observation.clone()))
            .collect()
    }

    /// A directory of its own for one test, removed when the value is dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            let path = env::temp_dir().join(format!(
                "psecheck-xtask-footage-{}-{test}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("the temporary directory can be written");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            // A directory that stays behind does not make a test wrong.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn takes_the_harmless_clips_from_the_manifest_and_the_flashing_ones_from_the_list() {
        assert_eq!(
            clips(),
            vec![
                Clip {
                    name: "meadow.mp4".to_owned(),
                    kind: Kind::Harmless,
                    url: "https://example.org/media/raw/0123abc/clips/meadow.mp4".to_owned(),
                    sha3_256: DIGEST_A.to_owned(),
                },
                Clip {
                    name: "clock.webp".to_owned(),
                    kind: Kind::Harmless,
                    url: "https://example.org/media/raw/0123abc/clips/clock.webp".to_owned(),
                    sha3_256: DIGEST_B.to_owned(),
                },
                Clip {
                    name: "storm.webm".to_owned(),
                    kind: Kind::Flashing,
                    url: "https://example.org/storm.webm".to_owned(),
                    sha3_256: DIGEST_C.to_owned(),
                },
            ]
        );
    }

    #[test]
    fn downloads_the_manifest_of_the_pinned_commit() {
        let manifest = list("").manifest();
        assert_eq!(
            manifest.url,
            "https://example.org/media/raw/0123abc/manifest.json"
        );
        assert_eq!(manifest.sha3_256, DIGEST_C);
    }

    #[test]
    fn refuses_a_list_with_a_key_it_does_not_know_or_an_address_without_https() {
        let unknown = List::parse(&format!("speed = 1\n{}", list_text("")))
            .expect_err("an unknown key is refused");
        assert!(unknown.contains("unknown field `speed`"), "{unknown}");

        let plain = List::parse(&list_text("").replace(
            "url = \"https://example.org/storm.webm\"",
            "url = \"http://example.org/storm.webm\"",
        ))
        .expect_err("an address without https is refused");
        assert!(plain.contains("does not start with https://"), "{plain}");
    }

    #[test]
    fn refuses_two_clips_with_one_name_and_a_finding_about_an_unknown_clip() {
        let twice =
            List::parse(&list_text("").replace("storm.webm\"\ntitle", "clock.webp\"\ntitle"))
                .expect("the list itself is valid")
                .clips(MANIFEST)
                .expect_err("two clips with one name are refused");
        assert_eq!(twice, "two clips are called clock.webp");

        let unknown = list("[[finding]]\nclip = \"lake.mp4\"\nnote = \"n\"\n")
            .clips(MANIFEST)
            .expect_err("a finding about an unknown clip is refused");
        assert_eq!(
            unknown,
            "a finding names the clip lake.mp4, which is not in the list"
        );
    }

    #[test]
    fn a_harmless_clip_that_fails_needs_a_finding() {
        let now = observed(&[(
            "meadow.mp4",
            verdicts(&[
                ("itu-r-bt1702-3", Verdict::Pass, 3),
                ("wcag-2-3-1", Verdict::Fail, 2),
            ]),
        )]);
        assert_eq!(
            list("").unexplained(&clips(), &now),
            vec![String::from(
                "meadow.mp4: wcag-2-3-1 is not pass, and no finding in docs/reference-set/real-footage.toml says why"
            )]
        );
        let explained =
            list("[[finding]]\nclip = \"meadow.mp4\"\nrule_set = \"wcag-2-3-1\"\nnote = \"n\"\n");
        assert_eq!(explained.unexplained(&clips(), &now), Vec::<String>::new());
    }

    #[test]
    fn a_flashing_clip_may_fail_but_needs_a_finding_for_no_verdict() {
        let failing = observed(&[(
            "storm.webm",
            verdicts(&[("ofcom-annex-1", Verdict::Fail, 3)]),
        )]);
        assert_eq!(
            list("").unexplained(&clips(), &failing),
            Vec::<String>::new()
        );
        let refused = observed(&[(
            "storm.webm",
            Observation::NoVerdict {
                no_verdict: "error: no reading".to_owned(),
            },
        )]);
        assert_eq!(
            list("").unexplained(&clips(), &refused),
            vec![String::from(
                "storm.webm: psecheck gave no verdict, and no finding in docs/reference-set/real-footage.toml says why"
            )]
        );
        let explained = list("[[finding]]\nclip = \"storm.webm\"\nnote = \"n\"\n");
        assert_eq!(
            explained.unexplained(&clips(), &refused),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_finding_that_no_longer_matches_must_go_but_one_about_a_skipped_clip_stays() {
        let findings =
            list("[[finding]]\nclip = \"meadow.mp4\"\nrule_set = \"wcag-2-3-1\"\nnote = \"n\"\n");
        let passing = observed(&[("meadow.mp4", verdicts(&[("wcag-2-3-1", Verdict::Pass, 3)]))]);
        assert_eq!(
            findings.unexplained(&clips(), &passing),
            vec![String::from(
                "meadow.mp4: the finding about wcag-2-3-1 in docs/reference-set/real-footage.toml no longer matches what psecheck gives; remove it"
            )]
        );
        assert_eq!(
            findings.unexplained(&clips(), &BTreeMap::new()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reports_every_change_from_the_pinned_results() {
        let pinned = Results {
            clips: observed(&[
                (
                    "meadow.mp4",
                    verdicts(&[
                        ("itu-r-bt1702-3", Verdict::Pass, 3),
                        ("wcag-2-3-1", Verdict::Fail, 2),
                    ]),
                ),
                (
                    "clock.webp",
                    verdicts(&[("itu-r-bt1702-3", Verdict::Pass, 3)]),
                ),
                (
                    "gone.mp4",
                    verdicts(&[("itu-r-bt1702-3", Verdict::Pass, 3)]),
                ),
            ]),
        };
        let now = observed(&[
            (
                "meadow.mp4",
                verdicts(&[
                    ("itu-r-bt1702-3", Verdict::Pass, 3),
                    ("wcag-2-3-1", Verdict::Pass, 3),
                ]),
            ),
            (
                "clock.webp",
                verdicts(&[("itu-r-bt1702-3", Verdict::Pass, 3)]),
            ),
            (
                "storm.webm",
                Observation::NoVerdict {
                    no_verdict: "error".to_owned(),
                },
            ),
        ]);
        assert_eq!(
            pinned.differences(&clips(), &now),
            vec![
                "gone.mp4: pinned in docs/reference-set/real-footage-results.toml but no longer in the list".to_owned(),
                "meadow.mp4: pinned itu-r-bt1702-3 pass (3), wcag-2-3-1 fail (2), now itu-r-bt1702-3 pass (3), wcag-2-3-1 pass (3)".to_owned(),
                "storm.webm: no result pinned in docs/reference-set/real-footage-results.toml".to_owned(),
            ]
        );
    }

    #[test]
    fn recording_replaces_the_observed_clips_keeps_skipped_ones_and_drops_unlisted_ones() {
        let pinned = Results {
            clips: observed(&[
                ("meadow.mp4", verdicts(&[("wcag-2-3-1", Verdict::Fail, 2)])),
                ("clock.webp", verdicts(&[("wcag-2-3-1", Verdict::Pass, 2)])),
                ("gone.mp4", verdicts(&[("wcag-2-3-1", Verdict::Pass, 2)])),
            ]),
        };
        let now = observed(&[("meadow.mp4", verdicts(&[("wcag-2-3-1", Verdict::Pass, 3)]))]);
        assert_eq!(
            pinned.recorded(&clips(), &now),
            Results {
                clips: observed(&[
                    ("meadow.mp4", verdicts(&[("wcag-2-3-1", Verdict::Pass, 3)])),
                    ("clock.webp", verdicts(&[("wcag-2-3-1", Verdict::Pass, 2)])),
                ]),
            }
        );
    }

    #[test]
    fn writes_results_that_read_back_the_same() {
        let results = Results {
            clips: observed(&[
                (
                    "meadow.mp4",
                    verdicts(&[
                        ("itu-r-bt1702-3", Verdict::Pass, 3),
                        ("wcag-2-3-1", Verdict::Fail, 2),
                    ]),
                ),
                (
                    "clock.webp",
                    Observation::NoVerdict {
                        no_verdict: "error: \"clock.webp\" has no frames".to_owned(),
                    },
                ),
            ]),
        };
        let text = results.to_text();
        assert!(
            text.contains(
                "\n[clips.\"meadow.mp4\"]\nitu-r-bt1702-3 = { verdict = \"pass\", analysis_version = 3 }\n"
            ),
            "{text}"
        );
        assert_eq!(Results::parse(&text), Ok(results));
    }

    #[test]
    fn reads_the_verdicts_of_a_json_report() {
        let report = r#"{"schema_version": "1.2", "rule_sets": [
            {"id": "itu-r-bt1702-3", "verdict": "pass", "analysis_version": 3, "failures": []},
            {"id": "wcag-2-3-1", "verdict": "fail", "analysis_version": 2, "failures": [{}]}
        ]}"#;
        assert_eq!(
            observation(Some(1), report, "", "/cache/meadow.mp4", "meadow.mp4"),
            Ok(verdicts(&[
                ("itu-r-bt1702-3", Verdict::Pass, 3),
                ("wcag-2-3-1", Verdict::Fail, 2),
            ]))
        );
    }

    #[test]
    fn a_refused_file_is_recorded_with_its_reason_without_the_cache_path() {
        assert_eq!(
            observation(
                Some(2),
                "",
                "error: cannot decode /cache/clock.webp: no decoder\n",
                "/cache/clock.webp",
                "clock.webp"
            ),
            Ok(Observation::NoVerdict {
                no_verdict: "error: cannot decode clock.webp: no decoder".to_owned(),
            })
        );
    }

    #[test]
    fn any_other_exit_is_an_error() {
        let killed = observation(None, "", "", "/c/a", "a").expect_err("a signal is an error");
        assert_eq!(
            killed,
            "psecheck was stopped by a signal, which is how the system ends a program when memory runs out"
        );
        let crashed =
            observation(Some(101), "", "panicked", "/c/a", "a").expect_err("a crash is an error");
        assert_eq!(crashed, "psecheck ended with code 101 and said: panicked");
    }

    #[test]
    fn an_offline_run_skips_a_clip_it_does_not_have() {
        let scratch = Scratch::new("offline");
        let clip = &clips()[0];
        let present = ensure(clip, &scratch.0, true, |_, _| {
            panic!("an offline run downloads nothing")
        });
        assert_eq!(present, Ok(Present::Skipped));
    }

    #[test]
    fn a_download_is_checked_and_then_kept() {
        let scratch = Scratch::new("download");
        // The SHA3-256 digest of the three bytes "abc".
        let clip = Clip {
            name: "abc.bin".to_owned(),
            kind: Kind::Flashing,
            url: "https://example.org/abc.bin".to_owned(),
            sha3_256: "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532".to_owned(),
        };
        let present = ensure(&clip, &scratch.0, false, |url, to| {
            assert_eq!(url, "https://example.org/abc.bin");
            fs::write(to, "abc").map_err(|error| error.to_string())
        });
        assert_eq!(present, Ok(Present::At(scratch.0.join("abc.bin"))));
        let again = ensure(&clip, &scratch.0, true, |_, _| {
            panic!("a file in the cache is not downloaded again")
        });
        assert_eq!(again, Ok(Present::At(scratch.0.join("abc.bin"))));
    }

    #[test]
    fn a_file_with_another_digest_is_refused_and_left_alone() {
        let scratch = Scratch::new("digest");
        let clip = &clips()[0];
        fs::write(scratch.0.join("meadow.mp4"), "abc").expect("the scratch file can be written");
        let error = ensure(clip, &scratch.0, true, |_, _| {
            panic!("nothing is downloaded")
        })
        .expect_err("another digest is refused");
        assert!(
            error.contains("has the SHA3-256 digest 3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"),
            "{error}"
        );
        assert!(
            error.ends_with("remove it to download it again."),
            "{error}"
        );
        assert!(scratch.0.join("meadow.mp4").exists());

        let download = ensure(&clips()[1], &scratch.0, false, |_, to| {
            fs::write(to, "abc").map_err(|error| error.to_string())
        })
        .expect_err("a download with another digest is refused");
        assert!(
            download.contains("clock.webp.partial has the SHA3-256 digest"),
            "{download}"
        );
        assert!(
            download.ends_with("The next run downloads it again."),
            "{download}"
        );
        assert!(!scratch.0.join("clock.webp").exists());
    }

    #[test]
    fn a_selection_keeps_the_list_order_and_names_each_clip_once() {
        let clips = clips();
        let names = |selection: &[&str]| {
            let selection: Vec<String> = selection.iter().map(|name| (*name).to_owned()).collect();
            selected(&clips, &selection).map(|chosen| {
                chosen
                    .iter()
                    .map(|clip| clip.name.clone())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            names(&[]),
            Ok(vec![
                "meadow.mp4".to_owned(),
                "clock.webp".to_owned(),
                "storm.webm".to_owned()
            ])
        );
        assert_eq!(
            names(&["storm.webm", "harmless", "meadow.mp4"]),
            Ok(vec![
                "meadow.mp4".to_owned(),
                "clock.webp".to_owned(),
                "storm.webm".to_owned()
            ])
        );
        assert_eq!(names(&["flashing"]), Ok(vec!["storm.webm".to_owned()]));
        assert_eq!(
            names(&["meadow.mp4", "lake.mp4"]),
            Err("no clip is called lake.mp4".to_owned())
        );
    }

    #[test]
    fn finds_the_executable_in_cargo_s_messages() {
        let messages = r#"{"reason":"compiler-artifact","target":{"name":"psecheck_core"},"executable":null}
{"reason":"compiler-artifact","target":{"name":"psecheck"},"executable":"/target/release/psecheck"}
{"reason":"build-finished","success":true}"#;
        assert_eq!(
            executable(messages),
            Some(PathBuf::from("/target/release/psecheck"))
        );
    }
}
