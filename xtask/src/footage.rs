//! Runs real footage through the `psecheck` command and compares the verdicts and report digests
//! with the ones pinned in the repository.
//!
//! Two kinds of footage take part. The harmless clips of the public media repository come from
//! its manifest at the commit [`LIST_FILE`] pins, so the clips' digests live in that manifest
//! alone. The footage that flashes comes from its original sources, each named in [`LIST_FILE`]
//! by address and digest. Every file is kept in the directory [`CACHE_VARIABLE`] names, outside
//! the checkout, and checked by its SHA3-256 digest before each use. [`RESULTS_FILE`] pins what
//! psecheck said about each clip, so a change to the analysis shows which real clips changed
//! verdict, and the digest of the report on each whole file, so that a run on another platform
//! shows any result that differs. The reasons are in
//! `docs/adr/0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md` and
//! `docs/adr/0290-pin-the-report-digest-of-each-whole-footage-file.md`.
//!
//! A long file that flashes names the time ranges to check in it, and a run checks those in place
//! of the whole file unless it is asked for the whole files. Several files are checked side by
//! side, and a file with frames larger than 1080p alone, so that memory stays under about 6 GB.
//! Why: `docs/adr/0155-the-real-footage-check-reads-time-ranges-side-by-side.md`. The files checked
//! alone start first, then the longest runs:
//! `docs/adr/0229-the-real-footage-check-starts-the-longest-runs-first.md`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::num::NonZeroUsize;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::thread;

use serde::{Deserialize, Serialize};

use crate::ffmpeg::{self, cannot, is_digest, is_name, sha3_256_of};
use crate::{dist, smoke};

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

/// The most files a run checks side by side unless told otherwise. An analysis of 1080p frames
/// holds about 1 GB, so four stay under about [`MOST_MEGABYTES`] with the decoders' memory.
const MOST_JOBS: NonZeroUsize = NonZeroUsize::new(4).expect("4 is not 0");

/// The most a run of the harmless clips holds at once, in megabytes: [`MOST_JOBS`] files of
/// 1080p side by side, or one larger file alone at about 4 GB. The complete check runs the clips
/// beside the tests only where this fits next to them.
pub const MOST_MEGABYTES: u64 = 6_000;

/// How many files a run checks side by side on `processors` unless told otherwise: four, or one
/// per processor when there are fewer, since each command needs a thread of its own.
#[must_use]
pub fn default_jobs(processors: NonZeroUsize) -> NonZeroUsize {
    processors.min(MOST_JOBS)
}

/// The threads of each command when `jobs` commands run side by side on `processors`: an equal
/// share, at least one, so that the commands together start no more threads than there are
/// processors. Each command otherwise starts one thread per processor. See
/// `docs/adr/0128-commands-that-run-side-by-side-share-the-processors-equally.md`.
#[must_use]
pub fn threads_per_job(processors: NonZeroUsize, jobs: NonZeroUsize) -> NonZeroUsize {
    NonZeroUsize::new(processors.get() / jobs.get()).unwrap_or(NonZeroUsize::MIN)
}

/// A file with more pixels in a frame than 1080p is checked alone: an analysis of 2160p frames
/// holds about 4 GB.
const ALONE_ABOVE_PIXELS: u64 = 1920 * 1080;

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
    /// The frame size, which decides whether the file is checked alone.
    width: u32,
    height: u32,
    #[expect(dead_code, reason = "read by people, not by the task")]
    licence: Licence,
    /// The parts of the file that flash, in seconds from its start.
    #[expect(dead_code, reason = "read by people, not by the task")]
    ranges: Vec<Range>,
    /// The time ranges a run checks in place of the whole file. None: the whole file.
    #[serde(default)]
    time_ranges: Vec<TimeRange>,
}

/// A time range of a file, as `psecheck --from` and `--to` take it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeRange {
    pub from: String,
    pub to: String,
    /// What the range holds, for readers.
    #[serde(default)]
    pub what: String,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSetResult {
    pub verdict: Verdict,
    pub analysis_version: u32,
}

/// What psecheck said about one clip.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Observation {
    /// No verdict, with the reason psecheck gave.
    NoVerdict { no_verdict: String },
    /// The result of each rule set, by its identifier.
    Verdicts(BTreeMap<String, RuleSetResult>),
}

/// The contents of [`RESULTS_FILE`]: the observation of each clip, by its name, and the report
/// digest of each whole file. A run's own observations take the same form.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Results {
    /// The recorded observation of each whole file or time range.
    #[serde(default)]
    pub(crate) clips: BTreeMap<String, Observation>,
    /// The digest of the JSON report on each whole file that got verdicts, as
    /// [`smoke::report_digest`] computes it. A time range has none: why in
    /// `docs/adr/0290-pin-the-report-digest-of-each-whole-footage-file.md`.
    #[serde(default)]
    pub(crate) report_digests: BTreeMap<String, String>,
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
    #[serde(default)]
    facts: Facts,
}

/// What the manifest says about a clip's video stream.
#[derive(Debug, Default, Deserialize)]
struct Facts {
    width: Option<u32>,
    height: Option<u32>,
    frame_count: Option<u64>,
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
    /// The pixels in a frame, when the list or the manifest says.
    pub pixels: Option<u64>,
    /// The frames of the whole file, when the manifest says.
    pub frames: Option<u64>,
    /// The time ranges a run checks in place of the whole file.
    pub time_ranges: Vec<TimeRange>,
}

/// What one run of psecheck checks: a whole clip, or one time range of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part<'a> {
    pub clip: &'a Clip,
    pub range: Option<&'a TimeRange>,
}

impl Part<'_> {
    /// The name the results know the part by: the clip's name, followed for a time range by the
    /// range.
    #[must_use]
    pub fn name(&self) -> String {
        match self.range {
            None => self.clip.name.clone(),
            Some(range) => format!("{} from {} to {}", self.clip.name, range.from, range.to),
        }
    }

    /// Whether the part is checked with no other beside it.
    #[must_use]
    pub fn alone(&self) -> bool {
        self.clip
            .pixels
            .is_none_or(|pixels| pixels == 0 || pixels > ALONE_ABOVE_PIXELS)
    }

    /// The pixels of all the frames a run of the part analyses, when the manifest states the
    /// frames of a whole clip: what the time a run takes grows with.
    fn pixels_to_analyse(&self) -> Option<u64> {
        match self.range {
            None => self
                .clip
                .pixels
                .zip(self.clip.frames)
                .map(|(pixels, frames)| pixels.saturating_mul(frames)),
            Some(_) => None,
        }
    }

    /// Unknown work first, then ranges by estimated prefix pixels times time, then whole
    /// clips by pixels times frames. Categories keep time and frame counts incomparable.
    /// The scheduler applies alone-first and stable list order around this hint.
    /// Duration misses WCAG prefix work; see `docs/adr/0271-order-footage-ranges-by-estimated-prefix-work.md`.
    #[must_use]
    pub fn start_order(&self) -> (u8, Reverse<u128>) {
        if let Some(range) = self.range {
            let prefix = self
                .clip
                .pixels
                .filter(|&pixels| pixels > 0)
                .and_then(|pixels| time_hint(&range.to)?.checked_mul(u128::from(pixels)));
            return prefix.map_or((0, Reverse(0)), |cost| (1, Reverse(cost)));
        }
        self.pixels_to_analyse()
            .map_or((0, Reverse(0)), |cost| (2, Reverse(u128::from(cost))))
    }
}

/// A scheduling hint in nanoseconds for the CLI's decimal and clock time forms. The CLI
/// remains responsible for accepting the input; an unreadable or overflowing hint is unknown.
fn time_hint(text: &str) -> Option<u128> {
    let digits = |field: &str| -> Option<u64> {
        (!field.is_empty() && field.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| field.parse().ok())
            .flatten()
    };
    let (clock, fraction) = text
        .split_once('.')
        .map_or((text, None), |(clock, fraction)| (clock, Some(fraction)));
    let mut whole = 0_u64;
    for (index, field) in clock.split(':').enumerate() {
        let value = digits(field)?;
        if index > 2 || (index > 0 && (field.len() != 2 || value >= 60)) {
            return None;
        }
        whole = whole.checked_mul(60)?.checked_add(value)?;
    }
    let (ticks, scale) = if let Some(fraction) = fraction {
        let places = u32::try_from(fraction.len()).ok()?;
        if places > 9 {
            return None;
        }
        let scale = 10_u64.pow(places);
        (
            whole.checked_mul(scale)?.checked_add(digits(fraction)?)?,
            scale,
        )
    } else {
        (whole, 1)
    };
    Some(u128::from(ticks) * (1_000_000_000 / u128::from(scale)))
}

impl Clip {
    /// What a run checks of this clip: its time ranges, or the whole clip when it has none or
    /// `whole_file` asks for it.
    #[must_use]
    pub fn parts(&self, whole_file: bool) -> Vec<Part<'_>> {
        if whole_file || self.time_ranges.is_empty() {
            return vec![Part {
                clip: self,
                range: None,
            }];
        }
        self.time_ranges
            .iter()
            .map(|range| Part {
                clip: self,
                range: Some(range),
            })
            .collect()
    }

    /// Every part a run may check, the whole clip and each of its time ranges.
    fn every_part(&self) -> impl Iterator<Item = Part<'_>> {
        self.parts(true)
            .into_iter()
            .chain(self.time_ranges.iter().map(|range| Part {
                clip: self,
                range: Some(range),
            }))
    }
}

/// The names of every part a run may check of `clips`.
fn every_part_name(clips: &[Clip]) -> BTreeSet<String> {
    clips
        .iter()
        .flat_map(Clip::every_part)
        .map(|part| part.name())
        .collect()
}

/// A time as `psecheck --from` takes it: digits, with colons and one decimal point. psecheck
/// itself checks the rest, and a range it refuses gives no verdict.
fn is_time(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b':' || byte == b'.')
        && text.bytes().filter(|&byte| byte == b'.').count() <= 1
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
            let mut ranges = BTreeSet::new();
            for range in &flashing.time_ranges {
                if !is_time(&range.from) || !is_time(&range.to) {
                    return Err(format!(
                        "{}: the time range from {:?} to {:?} needs times such as 308.5 or 5:08.5",
                        flashing.file, range.from, range.to
                    ));
                }
                if !ranges.insert((&range.from, &range.to)) {
                    return Err(format!(
                        "{}: the time range from {} to {} is listed twice",
                        flashing.file, range.from, range.to
                    ));
                }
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
            pixels: None,
            frames: None,
            time_ranges: Vec::new(),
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
                pixels: clip
                    .facts
                    .width
                    .zip(clip.facts.height)
                    .map(|(width, height)| u64::from(width) * u64::from(height)),
                frames: clip.facts.frame_count,
                time_ranges: Vec::new(),
            });
        }
        clips.extend(self.flashing.iter().map(|flashing| Clip {
            name: flashing.file.clone(),
            kind: Kind::Flashing,
            url: flashing.url.clone(),
            sha3_256: flashing.sha3_256.clone(),
            pixels: Some(u64::from(flashing.width) * u64::from(flashing.height)),
            frames: None,
            time_ranges: flashing.time_ranges.clone(),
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
        let mut checked = BTreeSet::new();
        for part in clips.iter().flat_map(Clip::every_part) {
            let clip = part.clip;
            match observed.get(&part.name()) {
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
            if observed.contains_key(&part.name()) {
                checked.insert(clip.name.as_str());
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
            if checked.contains(clip) && !differences.contains(&(*clip, *rule_set)) {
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
        if !self.report_digests.is_empty() {
            text.push_str("\n[report_digests]\n");
            for (name, digest) in &self.report_digests {
                writeln!(text, "{} = {}", key(name), quoted(digest))
                    .expect("writing to a String cannot fail");
            }
        }
        text
    }

    /// These results with the observed parts replaced, and every part that is no longer in the
    /// list left out. A clip with time ranges keeps the result of its whole file and of each
    /// range, whichever the run checked.
    #[must_use]
    pub fn recorded(&self, clips: &[Clip], observed: &Self) -> Self {
        let names = every_part_name(clips);
        let kept =
            |name: &String| names.contains(name.as_str()) && !observed.clips.contains_key(name);
        let mut recorded = Self {
            clips: self
                .clips
                .iter()
                .filter(|(name, _)| kept(name))
                .map(|(name, observation)| (name.clone(), observation.clone()))
                .collect(),
            report_digests: self
                .report_digests
                .iter()
                .filter(|(name, _)| kept(name))
                .map(|(name, digest)| (name.clone(), digest.clone()))
                .collect(),
        };
        recorded.clips.extend(observed.clips.clone());
        recorded
            .report_digests
            .extend(observed.report_digests.clone());
        recorded
    }

    /// How the observed clips differ from these results, one line per difference, and the
    /// pinned clips that are no longer in the list.
    #[must_use]
    pub fn differences(&self, clips: &[Clip], observed: &Self) -> Vec<String> {
        let mut lines = Vec::new();
        let names = every_part_name(clips);
        let pinned: BTreeSet<&String> = self
            .clips
            .keys()
            .chain(self.report_digests.keys())
            .collect();
        for name in pinned {
            if !names.contains(name.as_str()) {
                lines.push(format!(
                    "{name}: pinned in {RESULTS_FILE} but no longer in the list"
                ));
            }
        }
        for (name, now) in &observed.clips {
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
        for (name, now) in &observed.report_digests {
            match self.report_digests.get(name) {
                None => lines.push(format!("{name}: no report digest pinned in {RESULTS_FILE}")),
                Some(pinned) if pinned == now => {}
                Some(pinned) => {
                    lines.push(format!("{name}: report digest pinned {pinned}, now {now}"));
                }
            }
        }
        lines
    }

    /// Adds what psecheck said about `part`, and the digest of its report when `part` is a whole
    /// file.
    pub fn insert(
        &mut self,
        part: &Part<'_>,
        observation: Observation,
        report_digest: Option<String>,
    ) {
        if let (None, Some(digest)) = (part.range, report_digest) {
            self.report_digests.insert(part.name(), digest);
        }
        self.clips.insert(part.name(), observation);
    }
}

/// The digest of the report psecheck wrote when it gave verdicts, from its exit code and output.
pub fn report_digest(code: Option<i32>, stdout: &str) -> Result<Option<String>, String> {
    match code {
        Some(EXIT_PASS | EXIT_FAIL) => smoke::report_digest(stdout).map(Some),
        _ => Ok(None),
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

/// Runs `psecheck --threads <threads> --json - <path>`, with `--from` and `--to` for a time
/// range, and reads what it says and the digest of its report.
pub fn run_psecheck(
    psecheck: &Path,
    path: &Path,
    part: &Part<'_>,
    threads: NonZeroUsize,
) -> Result<(Observation, Option<String>), String> {
    let mut command = Command::new(psecheck);
    command.args(["--threads", &threads.to_string()]);
    if let Some(range) = part.range {
        command.args(["--from", &range.from, "--to", &range.to]);
    }
    let output = command
        .args(["--json", "-"])
        .arg(path)
        .output()
        .map_err(|error| format!("cannot start {}: {error}", psecheck.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let seen = observation(
        output.status.code(),
        &stdout,
        &String::from_utf8_lossy(&output.stderr),
        &path.display().to_string(),
        &part.clip.name,
    )?;
    Ok((seen, report_digest(output.status.code(), &stdout)?))
}

/// Runs `work` on every task, up to `jobs` at a time, and a task that is `alone` with no other
/// beside it. The tasks that are `alone` start first, so that no running tasks have to end
/// before one of them; then the rest start in the order of `start_order`, and in the order of
/// `tasks` where it ties. `done` gets each result in the order of `tasks`, as soon as the
/// results of the tasks before it are in, so the output depends neither on the number of jobs
/// nor on the start order.
///
/// # Panics
///
/// When `work` panics, once the tasks already started have ended.
pub fn side_by_side<T: Sync, R: Send, K: Ord>(
    tasks: &[T],
    jobs: NonZeroUsize,
    alone: impl Fn(&T) -> bool,
    start_order: impl Fn(&T) -> K,
    work: impl Fn(&T) -> R + Sync,
    mut done: impl FnMut(&T, R),
) {
    let mut starts: Vec<usize> = (0..tasks.len()).collect();
    starts.sort_by_key(|&index| (!alone(&tasks[index]), start_order(&tasks[index])));
    let (sender, receiver) = mpsc::channel();
    thread::scope(|scope| {
        let mut next = 0;
        let mut running = 0;
        let mut running_alone = false;
        let mut finished = BTreeMap::new();
        let mut reported = 0;
        while reported < tasks.len() {
            while let Some(&index) = starts.get(next) {
                let task = &tasks[index];
                let lone = alone(task);
                let fits = if lone {
                    running == 0
                } else {
                    !running_alone && running < jobs.get()
                };
                if !fits {
                    break;
                }
                let sender = sender.clone();
                let work = &work;
                scope.spawn(move || {
                    let result = panic::catch_unwind(AssertUnwindSafe(|| work(task)));
                    // The receiver lives until every task has sent.
                    let _ = sender.send((index, result));
                });
                running += 1;
                running_alone = lone;
                next += 1;
            }
            let (index, result) = receiver
                .recv()
                .expect("a started task sends its result before it ends");
            running -= 1;
            if running == 0 {
                running_alone = false;
            }
            match result {
                Ok(result) => finished.insert(index, result),
                Err(payload) => panic::resume_unwind(payload),
            };
            while let Some(result) = finished.remove(&reported) {
                done(&tasks[reported], result);
                reported += 1;
            }
        }
    });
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
        { "file": "clips/meadow.mp4", "sha3_256": "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a", "size": 10, "title": "Meadow", "facts": { "width": 3840, "height": 2160, "frame_count": 482 } },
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
width = 1280
height = 720
licence = {{ name = "CC BY 4.0", url = "https://creativecommons.org/licenses/by/4.0/", statement_url = "https://example.org/storm", read_on = "2026-11-14" }}
ranges = [{{ start = 0.5, end = 1.5, what = "lightning" }}]
time_ranges = [
  {{ from = "0:01", to = "0:03", what = "lightning" }},
  {{ from = "40", to = "45.5", what = "nothing" }},
]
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

    /// Results with these observations and these report digests.
    fn results(clips: BTreeMap<String, Observation>, digests: &[(&str, &str)]) -> Results {
        Results {
            clips,
            report_digests: digests
                .iter()
                .map(|(name, digest)| ((*name).to_owned(), (*digest).to_owned()))
                .collect(),
        }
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
                    pixels: Some(3840 * 2160),
                    frames: Some(482),
                    time_ranges: Vec::new(),
                },
                Clip {
                    name: "clock.webp".to_owned(),
                    kind: Kind::Harmless,
                    url: "https://example.org/media/raw/0123abc/clips/clock.webp".to_owned(),
                    sha3_256: DIGEST_B.to_owned(),
                    pixels: None,
                    frames: None,
                    time_ranges: Vec::new(),
                },
                Clip {
                    name: "storm.webm".to_owned(),
                    kind: Kind::Flashing,
                    url: "https://example.org/storm.webm".to_owned(),
                    sha3_256: DIGEST_C.to_owned(),
                    pixels: Some(1280 * 720),
                    frames: None,
                    time_ranges: vec![
                        TimeRange {
                            from: "0:01".to_owned(),
                            to: "0:03".to_owned(),
                            what: "lightning".to_owned(),
                        },
                        TimeRange {
                            from: "40".to_owned(),
                            to: "45.5".to_owned(),
                            what: "nothing".to_owned(),
                        },
                    ],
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
        let pinned = results(
            observed(&[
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
            &[],
        );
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
            pinned.differences(&clips(), &results(now, &[])),
            vec![
                "gone.mp4: pinned in docs/reference-set/real-footage-results.toml but no longer in the list".to_owned(),
                "meadow.mp4: pinned itu-r-bt1702-3 pass (3), wcag-2-3-1 fail (2), now itu-r-bt1702-3 pass (3), wcag-2-3-1 pass (3)".to_owned(),
                "storm.webm: no result pinned in docs/reference-set/real-footage-results.toml".to_owned(),
            ]
        );
    }

    #[test]
    fn recording_replaces_the_observed_clips_keeps_skipped_ones_and_drops_unlisted_ones() {
        let pinned = results(
            observed(&[
                ("meadow.mp4", verdicts(&[("wcag-2-3-1", Verdict::Fail, 2)])),
                ("clock.webp", verdicts(&[("wcag-2-3-1", Verdict::Pass, 2)])),
                ("gone.mp4", verdicts(&[("wcag-2-3-1", Verdict::Pass, 2)])),
            ]),
            &[],
        );
        let now = observed(&[("meadow.mp4", verdicts(&[("wcag-2-3-1", Verdict::Pass, 3)]))]);
        assert_eq!(
            pinned.recorded(&clips(), &results(now, &[])),
            results(
                observed(&[
                    ("meadow.mp4", verdicts(&[("wcag-2-3-1", Verdict::Pass, 3)])),
                    ("clock.webp", verdicts(&[("wcag-2-3-1", Verdict::Pass, 2)])),
                ]),
                &[],
            )
        );
    }

    #[test]
    fn writes_results_that_read_back_the_same() {
        let written = results(
            observed(&[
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
            &[("meadow.mp4", DIGEST_A)],
        );
        let text = written.to_text();
        assert!(
            text.contains(
                "\n[clips.\"meadow.mp4\"]\nitu-r-bt1702-3 = { verdict = \"pass\", analysis_version = 3 }\n"
            ),
            "{text}"
        );
        assert!(
            text.ends_with(&format!(
                "\n[report_digests]\n\"meadow.mp4\" = \"{DIGEST_A}\"\n"
            )),
            "{text}"
        );
        assert_eq!(Results::parse(&text), Ok(written));
    }

    #[test]
    fn a_whole_file_whose_report_digest_differs_or_is_not_pinned_is_a_change() {
        let passing = || verdicts(&[("itu-r-bt1702-3", Verdict::Pass, 3)]);
        let pinned = results(
            observed(&[
                ("meadow.mp4", passing()),
                ("clock.webp", passing()),
                ("storm.webm", passing()),
            ]),
            &[
                ("meadow.mp4", DIGEST_A),
                ("clock.webp", DIGEST_B),
                ("gone.mp4", DIGEST_C),
            ],
        );
        let now = results(
            observed(&[
                ("meadow.mp4", passing()),
                ("clock.webp", passing()),
                ("storm.webm", passing()),
            ]),
            &[
                ("meadow.mp4", DIGEST_A),
                ("clock.webp", DIGEST_C),
                ("storm.webm", DIGEST_B),
            ],
        );
        assert_eq!(
            pinned.differences(&clips(), &now),
            [
                "gone.mp4: pinned in docs/reference-set/real-footage-results.toml but no longer in the list".to_owned(),
                format!("clock.webp: report digest pinned {DIGEST_B}, now {DIGEST_C}"),
                "storm.webm: no report digest pinned in docs/reference-set/real-footage-results.toml".to_owned(),
            ]
        );
    }

    #[test]
    fn recording_replaces_the_report_digests_of_the_observed_files_and_keeps_skipped_ones() {
        let passing = || verdicts(&[("itu-r-bt1702-3", Verdict::Pass, 3)]);
        let pinned = results(
            observed(&[
                ("meadow.mp4", passing()),
                ("clock.webp", passing()),
                ("storm.webm", passing()),
            ]),
            &[
                ("meadow.mp4", DIGEST_A),
                ("clock.webp", DIGEST_B),
                ("storm.webm", DIGEST_C),
                ("gone.mp4", DIGEST_C),
            ],
        );
        let refused = Observation::NoVerdict {
            no_verdict: "error".to_owned(),
        };
        let now = results(
            observed(&[("meadow.mp4", passing()), ("clock.webp", refused.clone())]),
            &[("meadow.mp4", DIGEST_B)],
        );
        assert_eq!(
            pinned.recorded(&clips(), &now),
            results(
                observed(&[
                    ("meadow.mp4", passing()),
                    ("clock.webp", refused),
                    ("storm.webm", passing()),
                ]),
                &[("meadow.mp4", DIGEST_B), ("storm.webm", DIGEST_C)],
            )
        );
    }

    #[test]
    fn a_run_keeps_the_report_digest_of_a_whole_file_and_not_of_a_time_range() {
        let clips = clips();
        let storm = clips
            .iter()
            .find(|clip| clip.name == "storm.webm")
            .expect("the sample lists storm.webm");
        let mut seen = Results::default();
        for part in storm.parts(false).iter().chain(&storm.parts(true)) {
            seen.insert(part, verdicts(&[]), Some(DIGEST_A.to_owned()));
        }
        assert_eq!(
            seen.report_digests,
            BTreeMap::from([("storm.webm".to_owned(), DIGEST_A.to_owned())])
        );
        assert_eq!(seen.clips.len(), 3);
    }

    #[test]
    fn the_report_digest_leaves_out_the_tool_version_and_a_refusal_has_none() {
        let report = |tool: &str, verdict: &str| {
            format!(
                r#"{{"tool_version": "{tool}", "rule_sets": [{{"id": "wcag-2-3-1", "verdict": "{verdict}", "analysis_version": 2}}]}}"#
            )
        };
        // The SHA3-256 digests of `{"rule_sets":[{"analysis_version":2,"id":"wcag-2-3-1",
        // "verdict":"pass"}]}` and of the same text with "fail".
        let passing = "b7e88f95b9e4edc5728cef03030352b7547d519f102e320ea287fb74f964c9b1";
        let failing = "e5bc24bd84efe38e865b04725340246fa36bc52bdc178af12a0fd5e05eb2f6cc";
        let digest = |code, text: &str| report_digest(Some(code), text);
        assert_eq!(
            digest(0, &report("0.1.0", "pass")),
            Ok(Some(passing.to_owned()))
        );
        assert_eq!(
            digest(0, &report("0.2.0", "pass")),
            Ok(Some(passing.to_owned()))
        );
        assert_eq!(
            digest(1, &report("0.1.0", "fail")),
            Ok(Some(failing.to_owned()))
        );
        assert_eq!(digest(2, ""), Ok(None));
    }

    #[test]
    fn reads_the_verdicts_of_a_json_report() {
        let report = r#"{"schema_version": "2.0", "rule_sets": [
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
            pixels: None,
            frames: None,
            time_ranges: Vec::new(),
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
    fn a_clip_with_time_ranges_is_checked_in_them_unless_the_run_asks_for_whole_files() {
        let clips = clips();
        let names = |whole_file: bool| {
            clips
                .iter()
                .flat_map(|clip| clip.parts(whole_file))
                .map(|part| part.name())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(false),
            [
                "meadow.mp4",
                "clock.webp",
                "storm.webm from 0:01 to 0:03",
                "storm.webm from 40 to 45.5"
            ]
        );
        assert_eq!(names(true), ["meadow.mp4", "clock.webp", "storm.webm"]);
    }

    #[test]
    fn a_file_larger_than_1080p_or_of_unknown_size_is_checked_alone() {
        let clips = clips();
        let alone: Vec<bool> = clips
            .iter()
            .map(|clip| clip.parts(true)[0].alone())
            .collect();
        assert_eq!(alone, [true, true, false]);
    }

    #[test]
    fn refuses_a_time_range_that_is_not_written_as_times_or_is_listed_twice() {
        let unreadable = List::parse(&list_text("").replace("\"45.5\"", "\"45 s\""))
            .expect_err("a time with a unit is refused");
        assert!(
            unreadable.contains("needs times such as 308.5"),
            "{unreadable}"
        );

        let twice =
            List::parse(&list_text("").replace("\"40\", to = \"45.5\"", "\"0:01\", to = \"0:03\""))
                .expect_err("a range listed twice is refused");
        assert!(twice.contains("is listed twice"), "{twice}");
    }

    #[test]
    fn a_time_range_without_a_verdict_needs_a_finding() {
        let refused = observed(&[(
            "storm.webm from 40 to 45.5",
            Observation::NoVerdict {
                no_verdict: "error: the time range ends at 0:45.50, after the file ends".to_owned(),
            },
        )]);
        assert_eq!(
            list("").unexplained(&clips(), &refused),
            vec![String::from(
                "storm.webm: psecheck gave no verdict, and no finding in docs/reference-set/real-footage.toml says why"
            )]
        );
    }

    #[test]
    fn recording_ranges_keeps_the_result_of_the_whole_file_and_the_other_way_round() {
        let whole = verdicts(&[("wcag-2-3-1", Verdict::Fail, 2)]);
        let range = verdicts(&[("wcag-2-3-1", Verdict::Fail, 3)]);
        let pinned = results(
            observed(&[
                ("storm.webm", whole.clone()),
                ("storm.webm from 9 to 10", whole.clone()),
            ]),
            &[],
        );
        let now = observed(&[("storm.webm from 0:01 to 0:03", range.clone())]);
        assert_eq!(
            pinned.recorded(&clips(), &results(now, &[])),
            results(
                observed(&[
                    ("storm.webm", whole),
                    ("storm.webm from 0:01 to 0:03", range),
                ]),
                &[],
            )
        );
        assert_eq!(
            pinned.differences(&clips(), &Results::default()),
            [
                "storm.webm from 9 to 10: pinned in docs/reference-set/real-footage-results.toml but no longer in the list"
            ]
        );
    }

    #[test]
    fn the_commands_side_by_side_start_no_more_threads_than_there_are_processors() {
        let count = |n: usize| NonZeroUsize::new(n).expect("not 0");
        for (processors, jobs, threads) in [(24, 4, 6), (8, 4, 2), (2, 2, 1), (1, 1, 1)] {
            assert_eq!(default_jobs(count(processors)), count(jobs), "{processors}");
            assert_eq!(
                threads_per_job(count(processors), count(jobs)),
                count(threads),
                "{processors} processors"
            );
        }
        assert_eq!(threads_per_job(count(24), count(5)), count(4));
        assert_eq!(threads_per_job(count(2), count(4)), count(1));
    }

    #[test]
    fn side_by_side_gives_the_results_in_the_order_of_the_tasks_whatever_the_jobs() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Duration;

        // A task is (its number, whether it runs alone); later tasks take less time, so they
        // end first when they run side by side.
        let tasks: Vec<(u64, bool)> = (0..12).map(|number| (number, number % 5 == 2)).collect();
        for jobs in [1, 3, 8] {
            let running = AtomicUsize::new(0);
            let most = AtomicUsize::new(0);
            let alone_with_others = AtomicUsize::new(0);
            let mut order = Vec::new();
            side_by_side(
                &tasks,
                NonZeroUsize::new(jobs).expect("not 0"),
                |&(_, alone)| alone,
                |&(number, _)| Reverse(number),
                |&(number, alone)| {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(2 * (12 - number)));
                    if alone && (now != 1 || running.load(Ordering::SeqCst) != 1) {
                        alone_with_others.fetch_add(1, Ordering::SeqCst);
                    }
                    running.fetch_sub(1, Ordering::SeqCst);
                    number * 10
                },
                |&(number, _), result| order.push((number, result)),
            );
            assert_eq!(
                order,
                (0..12)
                    .map(|number| (number, number * 10))
                    .collect::<Vec<_>>(),
                "{jobs} jobs"
            );
            assert!(most.load(Ordering::SeqCst) <= jobs, "{jobs} jobs");
            assert_eq!(alone_with_others.load(Ordering::SeqCst), 0, "{jobs} jobs");
        }
    }

    #[test]
    fn side_by_side_starts_the_tasks_alone_first_then_in_the_start_order() {
        use std::sync::Mutex;

        let tasks: Vec<(u64, bool)> = vec![(1, true), (2, false), (3, false), (4, false)];
        let started = Mutex::new(Vec::new());
        let mut order = Vec::new();
        side_by_side(
            &tasks,
            NonZeroUsize::MIN,
            |&(_, alone)| alone,
            |&(number, _)| Reverse(number),
            |&(number, _)| {
                started.lock().expect("no task panicked").push(number);
                number
            },
            |&(number, _), result| order.push((number, result)),
        );
        assert_eq!(
            started.into_inner().expect("no task panicked"),
            [1, 4, 3, 2]
        );
        assert_eq!(order, [(1, 1), (2, 2), (3, 3), (4, 4)]);
    }

    #[test]
    fn a_whole_clip_of_known_frames_starts_by_its_pixels_and_one_of_unknown_frames_first() {
        let meadow = Clip {
            name: "meadow.mp4".to_owned(),
            kind: Kind::Harmless,
            url: String::new(),
            sha3_256: String::new(),
            pixels: Some(1920 * 1080),
            frames: Some(482),
            time_ranges: Vec::new(),
        };
        let fence = Clip {
            pixels: Some(1920 * 1080),
            frames: Some(180),
            ..meadow.clone()
        };
        let storm = Clip {
            kind: Kind::Flashing,
            pixels: Some(1280 * 720),
            frames: None,
            time_ranges: vec![TimeRange {
                from: "1".to_owned(),
                to: "2".to_owned(),
                what: String::new(),
            }],
            ..meadow.clone()
        };
        let whole = |clip: &Clip| clip.parts(true)[0].start_order();
        assert_eq!(
            meadow.parts(true)[0].pixels_to_analyse(),
            Some(1920 * 1080 * 482)
        );
        assert_eq!(storm.parts(false)[0].pixels_to_analyse(), None);
        assert!(whole(&meadow) < whole(&fence));
        assert!(storm.parts(false)[0].start_order() < whole(&meadow));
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

    #[test]
    fn range_queue_starts_the_longest_prefix_not_the_longest_requested_range() {
        use std::sync::Mutex;
        let clip = Clip {
            name: "prefix.mp4".to_owned(),
            kind: Kind::Flashing,
            url: String::new(),
            sha3_256: String::new(),
            pixels: Some(1280 * 720),
            frames: None,
            time_ranges: [("0", "60"), ("1:59", "2:00.5"), ("120", "120.500")]
                .into_iter()
                .map(|(from, to)| TimeRange {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    what: String::new(),
                })
                .collect(),
        };
        let parts = clip.parts(false);
        let started = Mutex::new(Vec::new());
        let mut reported = Vec::new();
        side_by_side(
            &parts,
            NonZeroUsize::MIN,
            Part::alone,
            Part::start_order,
            |part| {
                let name = part.name();
                started.lock().expect("no task panicked").push(name.clone());
                name
            },
            |_, name| reported.push(name),
        );
        assert_eq!(
            started.into_inner().expect("no task panicked"),
            [parts[1].name(), parts[2].name(), parts[0].name()]
        );
        assert_eq!(reported, parts.iter().map(Part::name).collect::<Vec<_>>());
        assert!(
            psecheck_core::time_range::Margins::for_rule_sets(&psecheck_core::rule_set::RULE_SETS)
                .from_start
        );
    }

    #[test]
    fn prefix_time_hints_cover_cli_clock_and_decimal_forms_without_rejecting_inputs() {
        for (text, nanos) in [
            ("60", 60_000_000_000),
            ("60.5", 60_500_000_000),
            ("1:00.500", 60_500_000_000),
            ("0:01:00.000000001", 60_000_000_001),
            ("1:02:03.04", 3_723_040_000_000),
            ("000", 0),
        ] {
            assert_eq!(time_hint(text), Some(nanos), "{text}");
        }
        for text in [
            "",
            "1:",
            "1:1",
            "1:60",
            "0:00:00:00",
            "1.",
            "1.0000000001",
            "-1",
            " 1",
            "1e3",
            "18446744073709551616",
            "18446744073709551615.1",
        ] {
            assert_eq!(time_hint(text), None, "{text}");
        }
        // The list still accepts this spelling for the CLI to judge; the hint is not validation.
        let text = list_text("").replace("\"45.5\"", "\"1:60\"");
        assert!(List::parse(&text).is_ok());
    }

    #[test]
    fn range_prefix_cost_weights_pixels_and_keeps_unknown_work_first() {
        let range = TimeRange {
            from: "0".into(),
            to: "60".into(),
            what: String::new(),
        };
        let clip = Clip {
            name: "prefix.mp4".into(),
            kind: Kind::Flashing,
            url: String::new(),
            sha3_256: String::new(),
            pixels: Some(3),
            frames: Some(1),
            time_ranges: vec![range.clone()],
        };
        let later = Clip {
            pixels: Some(1),
            time_ranges: vec![TimeRange {
                to: "120".into(),
                ..range.clone()
            }],
            ..clip.clone()
        };
        assert!(clip.parts(false)[0].start_order() < later.parts(false)[0].start_order());
        for unknown in [
            Clip {
                pixels: None,
                ..clip.clone()
            },
            Clip {
                pixels: Some(0),
                ..clip.clone()
            },
            Clip {
                time_ranges: vec![TimeRange {
                    to: "1:60".into(),
                    ..range.clone()
                }],
                ..clip.clone()
            },
            Clip {
                pixels: Some(u64::MAX),
                time_ranges: vec![TimeRange {
                    to: u64::MAX.to_string(),
                    ..range.clone()
                }],
                ..clip.clone()
            },
        ] {
            assert_eq!(unknown.parts(false)[0].start_order(), (0, Reverse(0)));
        }
        let unknown_whole = Clip {
            frames: None,
            ..clip.clone()
        };
        assert!(unknown_whole.parts(true)[0].start_order() < clip.parts(false)[0].start_order());
        assert!(clip.parts(false)[0].start_order() < clip.parts(true)[0].start_order());
    }
}
