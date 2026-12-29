//! Runs real footage through the `seizurecheck` command and compares the verdicts and report digests
//! with the ones pinned in the repository.
//!
//! Three kinds of footage take part. The harmless clips of the public media repository come from
//! its manifest at the commit [`LIST_FILE`] pins, so the clips' digests live in that manifest
//! alone. The footage that flashes comes from its original sources, each named in [`LIST_FILE`]
//! by address and digest. So do the clips that the makers of another analyser published with the
//! result they expect, which is compared with seizurecheck's:
//! `docs/adr/0490-published-test-clips-keep-the-result-their-makers-expect.md`. Every file is kept in the directory [`CACHE_VARIABLE`] names, outside
//! the checkout, and checked by its SHA3-256 digest before each use. [`RESULTS_FILE`] pins what
//! seizurecheck said about each clip, so a change to the analysis shows which real clips changed
//! verdict, and the digest of the report on each whole file, so that a run on another platform
//! shows any result that differs. The reasons are in
//! `docs/adr/0130-real-footage-is-downloaded-by-digest-and-its-verdicts-are-pinned.md` and
//! `docs/adr/0290-pin-the-report-digest-of-each-whole-footage-file.md`.
//!
//! Every file is checked whole. A long file that flashes names time ranges with results of their
//! own, and each range takes its verdicts from the whole file's report; a range marked `own_run`
//! is also checked by a run of its own, which must agree with the whole file. Why:
//! `docs/adr/0324-every-footage-file-is-checked-whole-and-its-ranges-read-from-that-report.md`.
//! Several files are checked side by side, and a file with frames larger than 1080p alone, so
//! that by the command's estimate memory stays under about 10.4 GB with the default jobs. Why:
//! `docs/adr/0155-the-real-footage-check-reads-time-ranges-side-by-side.md`. The files checked
//! alone start first, then the longest runs:
//! `docs/adr/0229-the-real-footage-check-starts-the-longest-runs-first.md`.
//!
//! A separate run checks the clips that must reach the shared pattern scan, and fails when the
//! scan knew of no unchanged lines:
//! `docs/adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md`.

// The time ranges' verdicts are derived here from exact times.
#![deny(clippy::float_arithmetic)]

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::num::{NonZeroU64, NonZeroUsize};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::thread;

use seizurecheck_core::time_range::Seconds;
use serde::{Deserialize, Serialize};

use crate::ffmpeg::{self, cannot, is_digest, is_name, sha3_256_of};
use crate::{dist, smoke};

/// The list of real footage, from the repository root.
pub const LIST_FILE: &str = "docs/reference-set/real-footage.toml";

/// The verdicts seizurecheck gave each clip, from the repository root.
pub const RESULTS_FILE: &str = "docs/reference-set/real-footage-results.toml";

/// The environment variable that names the directory the clips are kept in.
pub const CACHE_VARIABLE: &str = "SEIZURECHECK_FOOTAGE";

const COMMIT_PLACEHOLDER: &str = "{commit}";
const FILE_PLACEHOLDER: &str = "{file}";
/// The file of the media repository that lists its clips.
const MANIFEST_FILE: &str = "manifest.json";
/// What a download is called until its digest has been checked.
const PARTIAL_SUFFIX: &str = ".partial";

/// The most files a run checks side by side unless told otherwise. An analysis of 1080p frames
/// holds about 2.6 GB by the command's estimate, so four stay under [`MOST_MEGABYTES`].
const MOST_JOBS: NonZeroUsize = NonZeroUsize::new(4).expect("4 is not 0");

/// The most a run of the complete check's clips holds at once, in megabytes, by the command's own
/// estimate: [`MOST_JOBS`] files of 1080p side by side at 2,520 MB each, or the largest file
/// alone, 4096 by 2160 at 10,210 MB. The command refuses a file whose estimate the memory available
/// does not hold, so the complete check runs the clips beside the tests only where this fits next
/// to them. See
/// `docs/adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md`.
pub const MOST_MEGABYTES: u64 = 10_400;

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
    NonZeroUsize::new(processors.get() / jobs).unwrap_or(NonZeroUsize::MIN)
}

/// A file with more pixels in a frame than 1080p is checked alone: an analysis of 2160p frames
/// holds about 7 GB.
const ALONE_ABOVE_PIXELS: u64 = 1920 * 1080;

/// The threads of a run that must reach the shared pattern scan: the fewest that do. The same
/// number everywhere, so that every machine checks the same path.
pub const SHARED_PATTERN_SCAN_THREADS: NonZeroUsize = NonZeroUsize::new(4).expect("4 is not 0");

/// The option that makes `seizurecheck` count its shared pattern scans, and the parts of the line
/// it then writes to standard error, as `counted` in `crates/seizurecheck-cli/src/command.rs`
/// writes them.
const COUNT_SHARED_PATTERN_SCANS: &str = "--count-shared-pattern-scans";
const PART_OF_THE_LINES_FIRST: &str = "shared pattern scan: part of the lines first ";
const UNCHANGED_LINES_KNOWN: &str = ", unchanged lines known ";
const LEFT_OUT: &str = ", left out ";

/// The exit codes of `seizurecheck`, as `docs/reading-the-output.md` defines them. They repeat the
/// constants of `crates/seizurecheck-cli/src/no_verdict.rs`, as that crate links FFmpeg and this task does not.
const EXIT_PASS: i32 = 0;
const EXIT_FAIL: i32 = 1;
const EXIT_REFUSED: i32 = 2;

/// The contents of [`LIST_FILE`].
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    media: Media,
    harmless: Harmless,
    shared_pattern_scan: SharedPatternScan,
    #[serde(default)]
    flashing: Vec<Flashing>,
    #[serde(default)]
    published: Vec<Published>,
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
    #[serde(default)]
    mirrors: Vec<String>,
}

/// The clips that must reach the shared pattern scan.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SharedPatternScan {
    clips: Vec<String>,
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
    #[serde(default)]
    mirrors: Vec<String>,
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
    /// The time ranges with results of their own.
    #[serde(default)]
    time_ranges: Vec<TimeRange>,
}

/// A time range of a file, as `seizurecheck --from` and `--to` take it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeRange {
    pub from: String,
    pub to: String,
    /// What the range holds, for readers.
    #[serde(default)]
    pub what: String,
    /// Whether a run of its own, `seizurecheck --from --to`, checks the range. Every other range
    /// takes its verdicts from the report of its whole file.
    #[serde(default)]
    pub own_run: bool,
}

/// Test clips that the makers of another analyser published with the results they expect.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Published {
    #[expect(dead_code, reason = "read by people, not by the task")]
    title: String,
    #[expect(dead_code, reason = "read by people, not by the task")]
    credit: String,
    #[expect(dead_code, reason = "read by people, not by the task")]
    doi: String,
    /// The page the clips are published on.
    #[expect(dead_code, reason = "read by people, not by the task")]
    page: String,
    /// Where the makers say what they expect.
    #[expect(dead_code, reason = "read by people, not by the task")]
    results: String,
    #[expect(dead_code, reason = "read by people, not by the task")]
    licence: Licence,
    /// The frame size of every clip.
    width: u32,
    height: u32,
    clip: Vec<PublishedClip>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishedClip {
    /// The name the file is kept under in the cache and known by in the results.
    file: String,
    url: String,
    #[expect(dead_code, reason = "read by people, not by the task")]
    size: u64,
    /// The digest the publisher states.
    #[expect(dead_code, reason = "read by people, not by the task")]
    md5: String,
    sha3_256: String,
    /// What the clip shows, for readers.
    #[expect(dead_code, reason = "read by people, not by the task")]
    shows: String,
    /// The verdict the makers expect under each rule set they name.
    expected: BTreeMap<String, Verdict>,
    /// The screens on which the clip is checked again, with the same expectation.
    #[serde(default)]
    screens: Vec<Screen>,
}

/// A screen seen from a distance, as `seizurecheck --screen` and `--distance` take them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub screen: String,
    pub distance: String,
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

/// A difference between what a clip is expected to get and what seizurecheck gave it, written down
/// so that a run can tell a known difference from a new one.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Finding {
    clip: String,
    /// The rule set whose verdict differs, or none when seizurecheck gave no verdict at all.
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

/// What seizurecheck said about one clip.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Observation {
    /// No verdict, with the reason seizurecheck gave.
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
    Published,
}

/// One file to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    /// The file's name in the cache and in the results.
    pub name: String,
    pub kind: Kind,
    /// The primary download address followed by the catalogue mirrors in order.
    pub urls: Vec<String>,
    pub sha3_256: String,
    /// The pixels in a frame, when the list or the manifest says.
    pub pixels: Option<u64>,
    /// The frames of the whole file, when the manifest says.
    pub frames: Option<u64>,
    /// The time ranges with results of their own.
    pub time_ranges: Vec<TimeRange>,
    /// The verdicts the makers of a published clip expect, by rule set.
    pub expected: BTreeMap<String, Verdict>,
    /// The screens on which the whole clip is checked again.
    pub screens: Vec<Screen>,
}

/// What one run of seizurecheck checks: a whole clip, one time range of it, or the whole clip on a
/// stated screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part<'a> {
    pub clip: &'a Clip,
    pub range: Option<&'a TimeRange>,
    pub screen: Option<&'a Screen>,
}

impl Part<'_> {
    /// The name the results know the part by: the clip's name, followed by the time range or by
    /// the screen.
    #[must_use]
    pub fn name(&self) -> String {
        let clip = &self.clip.name;
        match (self.range, self.screen) {
            (None, None) => clip.clone(),
            (Some(range), _) => format!("{clip} from {} to {}", range.from, range.to),
            (None, Some(Screen { screen, distance })) => {
                format!("{clip} on {screen} at {distance}")
            }
        }
    }

    /// The name a finding gives the part by. A time range shares the findings of its clip, and a
    /// stated screen, which can move a verdict, has its own.
    fn finding_name(&self) -> String {
        Self {
            range: None,
            ..*self
        }
        .name()
    }

    /// The verdict expected under `rule_set`, if any: `harmless` for a harmless clip and what the
    /// makers expect for a published one. Footage that flashes has only the expectation of a
    /// verdict.
    fn expected(&self, rule_set: &str, harmless: Verdict) -> Option<Verdict> {
        match self.clip.kind {
            Kind::Harmless => Some(harmless),
            Kind::Flashing => None,
            Kind::Published => self.clip.expected.get(rule_set).copied(),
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
                .and_then(|pixels| nanoseconds(&range.to)?.checked_mul(u128::from(pixels)));
            return prefix.map_or((0, Reverse(0)), |cost| (1, Reverse(cost)));
        }
        self.pixels_to_analyse()
            .map_or((0, Reverse(0)), |cost| (2, Reverse(u128::from(cost))))
    }
}

/// A time in nanoseconds, from the decimal and clock forms the CLI takes, with up to nine
/// decimal places; `None` for any other form or a time that overflows. The CLI still decides
/// whether a range it runs is valid; the scheduler reads the time as a hint, and a range
/// whose verdicts come from the whole file needs it exactly.
fn nanoseconds(text: &str) -> Option<u128> {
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
    Some(u128::from(ticks) * (u128::from(NANOSECONDS_PER_SECOND.get()) / u128::from(scale)))
}

impl Clip {
    /// What a run checks of this clip with seizurecheck: the whole clip, then each time range that
    /// has a run of its own, then the clip on each stated screen. The other ranges take their verdicts from the whole clip's report:
    /// `docs/adr/0324-every-footage-file-is-checked-whole-and-its-ranges-read-from-that-report.md`.
    #[must_use]
    pub fn parts(&self) -> Vec<Part<'_>> {
        self.every_part()
            .filter(|part| part.range.is_none_or(|range| range.own_run))
            .collect()
    }

    /// Every part the results know of this clip: the whole clip, each of its time ranges and the
    /// clip on each stated screen.
    fn every_part(&self) -> impl Iterator<Item = Part<'_>> {
        let whole = Part {
            clip: self,
            range: None,
            screen: None,
        };
        let ranges = self.time_ranges.iter().map(move |range| Part {
            range: Some(range),
            ..whole
        });
        let screens = self.screens.iter().map(move |screen| Part {
            screen: Some(screen),
            ..whole
        });
        std::iter::once(whole).chain(ranges).chain(screens)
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

/// A time as `seizurecheck --from` takes it: digits, with colons and one decimal point. seizurecheck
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
        for address in std::iter::once(&list.media.download).chain(&list.media.mirrors) {
            if !address.starts_with("https://")
                || !address.contains(COMMIT_PLACEHOLDER)
                || !address.contains(FILE_PLACEHOLDER)
            {
                return Err(format!(
                    "the media download address {address:?} must start with https:// and hold {COMMIT_PLACEHOLDER} and {FILE_PLACEHOLDER}"
                ));
            }
        }
        if !is_name(&list.media.commit) || !is_digest(&list.media.manifest_sha3_256) {
            return Err(
                "the media commit must be a plain name and the manifest digest 64 lower-case hexadecimal digits"
                    .to_owned(),
            );
        }
        for flashing in &list.flashing {
            for address in std::iter::once(&flashing.url).chain(&flashing.mirrors) {
                if !address.starts_with("https://") {
                    return Err(format!(
                        "{}: the address {address:?} does not start with https://",
                        flashing.file
                    ));
                }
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
        for clip in list.published.iter().flat_map(|set| &set.clip) {
            if !clip.url.starts_with("https://") {
                return Err(format!(
                    "{}: the address {:?} does not start with https://",
                    clip.file, clip.url
                ));
            }
            if clip.expected.is_empty() {
                return Err(format!(
                    "{}: a published clip needs the verdict its makers expect",
                    clip.file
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
            urls: self.media_urls(MANIFEST_FILE),
            sha3_256: self.media.manifest_sha3_256.clone(),
            pixels: None,
            frames: None,
            time_ranges: Vec::new(),
            expected: BTreeMap::new(),
            screens: Vec::new(),
        }
    }

    /// The names of the clips that must reach the shared pattern scan.
    pub fn shared_pattern_scan_clips(&self) -> &[String] {
        &self.shared_pattern_scan.clips
    }

    fn media_urls(&self, file: &str) -> Vec<String> {
        std::iter::once(&self.media.download)
            .chain(&self.media.mirrors)
            .map(|url| {
                url.replace(COMMIT_PLACEHOLDER, &self.media.commit)
                    .replace(FILE_PLACEHOLDER, file)
            })
            .collect()
    }

    /// Every clip: the harmless ones from the manifest's text, in its order, then the ones
    /// that flash and the published ones, in the list's order.
    pub fn clips(&self, manifest: &str) -> Result<Vec<Clip>, String> {
        let manifest: Manifest = serde_json::from_str(manifest)
            .map_err(|error| format!("cannot read the media manifest: {error}"))?;
        let mut clips = Vec::new();
        for clip in manifest.clips {
            let name = clip.file.rsplit('/').next().unwrap_or_default().to_owned();
            clips.push(Clip {
                urls: self.media_urls(&clip.file),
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
                expected: BTreeMap::new(),
                screens: Vec::new(),
            });
        }
        clips.extend(self.flashing.iter().map(|flashing| {
            Clip {
                name: flashing.file.clone(),
                kind: Kind::Flashing,
                urls: std::iter::once(&flashing.url)
                    .chain(&flashing.mirrors)
                    .cloned()
                    .collect(),
                sha3_256: flashing.sha3_256.clone(),
                pixels: Some(u64::from(flashing.width) * u64::from(flashing.height)),
                frames: None,
                time_ranges: flashing.time_ranges.clone(),
                expected: BTreeMap::new(),
                screens: Vec::new(),
            }
        }));
        for set in &self.published {
            clips.extend(set.clip.iter().map(|clip| Clip {
                name: clip.file.clone(),
                kind: Kind::Published,
                urls: vec![clip.url.clone()],
                sha3_256: clip.sha3_256.clone(),
                pixels: Some(u64::from(set.width) * u64::from(set.height)),
                frames: None,
                time_ranges: Vec::new(),
                expected: clip.expected.clone(),
                screens: clip.screens.clone(),
            }));
        }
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
        let parts: BTreeSet<String> = clips
            .iter()
            .flat_map(Clip::every_part)
            .map(|part| part.finding_name())
            .collect();
        if self.shared_pattern_scan.clips.is_empty() {
            return Err("no clip has to reach the shared pattern scan".to_owned());
        }
        for clip in &self.shared_pattern_scan.clips {
            if !names.contains(clip.as_str()) {
                return Err(format!(
                    "the clip {clip} has to reach the shared pattern scan and is not in the list"
                ));
            }
        }
        for finding in &self.finding {
            if !parts.contains(&finding.clip) {
                return Err(format!(
                    "a finding names the clip {}, which is not in the list",
                    finding.clip
                ));
            }
        }
        Ok(clips)
    }

    /// The differences between what the observed clips are expected to get and what seizurecheck
    /// gave them that no finding explains, and the findings that no longer match a difference.
    pub fn unexplained(
        &self,
        clips: &[Clip],
        observed: &BTreeMap<String, Observation>,
    ) -> Vec<String> {
        let mut differences = BTreeMap::new();
        let mut checked = BTreeSet::new();
        let mut problems = Vec::new();
        for part in clips.iter().flat_map(Clip::every_part) {
            let Some(observation) = observed.get(&part.name()) else {
                continue;
            };
            let name = part.finding_name();
            match observation {
                Observation::NoVerdict { .. } => {
                    differences.insert((name.clone(), None), None);
                }
                Observation::Verdicts(results) => {
                    problems.extend(
                        part.clip
                            .expected
                            .keys()
                            .filter(|rule_set| !results.contains_key(*rule_set))
                            .map(|rule_set| {
                                format!("{name}: the makers expect a verdict under {rule_set}, which seizurecheck did not check")
                            }),
                    );
                    for (rule_set, result) in results {
                        let expected = part.expected(rule_set, self.harmless.expected);
                        if expected.is_some_and(|expected| expected != result.verdict) {
                            differences.insert((name.clone(), Some(rule_set.as_str())), expected);
                        }
                    }
                }
            }
            checked.insert(name);
        }
        let known: BTreeSet<(String, Option<&str>)> = self
            .finding
            .iter()
            .map(|finding| (finding.clip.clone(), finding.rule_set.as_deref()))
            .collect();
        for (difference, expected) in &differences {
            if known.contains(difference) {
                continue;
            }
            let (clip, rule_set) = difference;
            problems.push(match rule_set.zip(*expected) {
                None => format!(
                    "{clip}: seizurecheck gave no verdict, and no finding in {LIST_FILE} says why"
                ),
                Some((rule_set, expected)) => format!(
                    "{clip}: {rule_set} is not {}, and no finding in {LIST_FILE} says why",
                    expected.as_str()
                ),
            });
        }
        for (clip, rule_set) in &known {
            if checked.contains(clip) && !differences.contains_key(&(clip.clone(), *rule_set)) {
                problems.push(format!(
                    "{clip}: the finding about {} in {LIST_FILE} no longer matches what seizurecheck gives; remove it",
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
            "# What seizurecheck said about each clip of docs/reference-set/real-footage.toml.\n\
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
    /// list left out. A clip that the run did not check keeps its results.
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

    /// Adds what seizurecheck said about `part`, and the digest of its report unless `part` is a
    /// time range.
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

/// The digest of the report seizurecheck wrote when it gave verdicts, from its exit code and output.
pub fn report_digest(code: Option<i32>, stdout: &str) -> Result<Option<String>, String> {
    match code {
        Some(EXIT_PASS | EXIT_FAIL) => smoke::report_digest(stdout).map(Some),
        _ => Ok(None),
    }
}

/// An observation in one line, such as `itu-r-bt1702-3 pass (3), wcag-2-2-sc-2-3-1 fail (2)`.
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

/// The part of seizurecheck's JSON report this task reads.
#[derive(Clone, Debug, Deserialize)]
pub struct Report {
    video: ReportedVideo,
    rule_sets: Vec<ReportedRuleSet>,
}

#[derive(Clone, Debug, Deserialize)]
struct ReportedVideo {
    /// Where the file ends, when seizurecheck could tell.
    duration: Option<ReportedTime>,
}

#[derive(Clone, Debug, Deserialize)]
struct ReportedRuleSet {
    id: String,
    verdict: Verdict,
    analysis_version: u32,
    /// The report fails a rule set exactly when it lists a failure: `RuleSetResult::check` in
    /// `crates/seizurecheck-report/src/model.rs` refuses any other report.
    failures: Vec<ReportedFailure>,
}

/// A time of the report, from the first frame.
#[derive(Clone, Copy, Debug, Deserialize)]
struct ReportedTime {
    numerator: u64,
    denominator: NonZeroU64,
}

impl ReportedTime {
    fn seconds(self) -> Seconds {
        Seconds::new(self.numerator, self.denominator)
    }
}

/// The times of a failure.
#[derive(Clone, Debug, Deserialize)]
struct ReportedFailure {
    /// The time of its first frame.
    start: ReportedTime,
    /// The time of its last frame.
    end: ReportedTime,
}

/// A time of the report as exact seconds.
fn in_words(time: Seconds) -> String {
    format!("{}/{} s", time.numerator(), time.denominator())
}

/// Reads seizurecheck's JSON report from its exit code and its output, when it gave verdicts.
pub fn report(code: Option<i32>, stdout: &str) -> Result<Option<Report>, String> {
    match code {
        Some(EXIT_PASS | EXIT_FAIL) => parse_report(stdout).map(Some),
        _ => Ok(None),
    }
}

fn parse_report(stdout: &str) -> Result<Report, String> {
    serde_json::from_str(stdout)
        .map_err(|error| format!("cannot read seizurecheck's JSON report: {error}"))
}

impl Report {
    /// The verdict and analysis version of each rule set.
    fn observation(&self) -> Observation {
        Observation::Verdicts(
            self.rule_sets
                .iter()
                .map(|rule_set| {
                    (
                        rule_set.id.clone(),
                        RuleSetResult {
                            verdict: rule_set.verdict,
                            analysis_version: rule_set.analysis_version,
                        },
                    )
                })
                .collect(),
        )
    }

    /// What this report of a whole file gives `range`: under each rule set a fail when one of
    /// its failures reaches into the range, and a pass otherwise, at the rule set's analysis
    /// version. Why: `docs/adr/0324-every-footage-file-is-checked-whole-and-its-ranges-read-from-that-report.md`.
    ///
    /// # Errors
    ///
    /// When the range is one that seizurecheck refuses for this file, as [`Span::of`] says.
    pub fn range_observation(&self, range: &TimeRange) -> Result<Observation, String> {
        let span = Span::of(range, self.end())?;
        Ok(Observation::Verdicts(
            self.rule_sets
                .iter()
                .map(|rule_set| {
                    let verdict = if rule_set
                        .failures
                        .iter()
                        .any(|failure| span.reaches(failure))
                    {
                        Verdict::Fail
                    } else {
                        Verdict::Pass
                    };
                    (
                        rule_set.id.clone(),
                        RuleSetResult {
                            verdict,
                            analysis_version: rule_set.analysis_version,
                        },
                    )
                })
                .collect(),
        ))
    }

    /// Where the file ends, when the report says.
    fn end(&self) -> Option<Seconds> {
        self.video.duration.map(ReportedTime::seconds)
    }
}

/// The seconds of one billionth.
const NANOSECONDS_PER_SECOND: NonZeroU64 = NonZeroU64::new(1_000_000_000).expect("not zero");

/// A time range of the list, in the times of the report.
struct Span {
    from: Seconds,
    to: Seconds,
}

impl Span {
    /// The range, when seizurecheck would analyse it in a file that ends at `end`.
    ///
    /// # Errors
    ///
    /// When a time is not one [`nanoseconds`] reads, when the range is empty or reversed, and
    /// when it starts or ends after `end`. The task does not know the frame times, so it cannot
    /// refuse a range that holds no frame, as seizurecheck does; every range of the list is seconds
    /// long.
    fn of(range: &TimeRange, end: Option<Seconds>) -> Result<Self, String> {
        let seconds = |text: &str| {
            nanoseconds(text)
                .and_then(|nanoseconds| u64::try_from(nanoseconds).ok())
                .map(|nanoseconds| Seconds::new(nanoseconds, NANOSECONDS_PER_SECOND))
        };
        let named = || format!("the time range from {} to {}", range.from, range.to);
        let (from, to) = seconds(&range.from)
            .zip(seconds(&range.to))
            .ok_or_else(|| format!("cannot read {}", named()))?;
        seizurecheck_core::time_range::TimeRange::new(from, Some(to))
            .map_err(|error| format!("{}: {error}", named()))?;
        if let Some(end) = end
            && (from >= end || to > end)
        {
            return Err(format!(
                "{} does not lie in the file, which ends at {}",
                named(),
                in_words(end)
            ));
        }
        Ok(Self { from, to })
    }

    /// Whether `failure` reaches into the span. Its start and end are the times of its first
    /// and last frame, and the span holds the frames shown from `from` to `to`, both included, as
    /// `TimeRange::holds` in `crates/seizurecheck-core/src/time_range.rs` says. In a span that holds a
    /// frame, the two overlap exactly when one of the failure's frames is shown inside it; a span
    /// between two frames, which seizurecheck refuses, overlaps without holding one.
    fn reaches(&self, failure: &ReportedFailure) -> bool {
        failure.start.seconds() <= self.to && failure.end.seconds() >= self.from
    }
}

impl Ran {
    /// What this run of a whole file gives `range`: its lack of a verdict when it has none, else
    /// what [`Report::range_observation`] gives.
    ///
    /// # Errors
    ///
    /// When [`Report::range_observation`] refuses the range, when the run gave no verdict and
    /// [`Span::of`] refuses the range in any file, or when the run gave verdicts without a
    /// report.
    pub fn range_observation(&self, range: &TimeRange) -> Result<Observation, String> {
        match (&self.observation, &self.report) {
            (Observation::NoVerdict { .. }, _) => {
                Span::of(range, None)?;
                Ok(self.observation.clone())
            }
            (Observation::Verdicts(_), Some(report)) => report.range_observation(range),
            (Observation::Verdicts(_), None) => {
                Err("the whole file gave verdicts but no report to read them from".to_owned())
            }
        }
    }
}

/// What `whole`, the run of `clip` whole, gives each of its time ranges that have no run of
/// their own.
#[must_use]
pub fn derived_ranges<'a>(
    clip: &'a Clip,
    whole: &Ran,
) -> Vec<(Part<'a>, Result<Observation, String>)> {
    clip.every_part()
        .filter_map(|part| {
            let range = part.range.filter(|range| !range.own_run)?;
            Some((part, whole.range_observation(range)))
        })
        .collect()
}

/// How `ran`, the run of `part`, a time range with a run of its own, differs from what
/// `whole`, the run of its whole file, gives that range: its verdicts, or its lack of one, must
/// be those [`Ran::range_observation`] gives. Two runs without a verdict agree whatever their
/// reasons; each reason is compared with its own pinned result. Its failures and warnings are not compared: a run
/// of a range can cut those that cross an edge, with other times, area and counts, and give a
/// warning at an edge that the whole file lacks, as `crates/seizurecheck-core/tests/flash/time_range.rs`
/// allows.
///
/// # Errors
///
/// When the whole file gives the range no observation, see [`Ran::range_observation`].
pub fn range_run_difference(
    whole: &Ran,
    part: &Part<'_>,
    ran: &Ran,
) -> Result<Option<String>, String> {
    let Some(range) = part.range else {
        return Ok(None);
    };
    let expected = whole.range_observation(range)?;
    let agree = match (&ran.observation, &expected) {
        (Observation::NoVerdict { .. }, Observation::NoVerdict { .. }) => true,
        (seen, expected) => seen == expected,
    };
    Ok((!agree).then(|| {
        format!(
            "{}: the run gives {} and the whole file {}",
            part.name(),
            describe(&ran.observation),
            describe(&expected)
        )
    }))
}

/// What a run of `seizurecheck --json - <file>` says, from its exit code and its output. `path`
/// is the file seizurecheck read, which a reason for no verdict may name; it is replaced by `name`
/// so that the results hold no path of one machine.
pub fn observation(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    path: &str,
    name: &str,
) -> Result<Observation, String> {
    match code {
        Some(EXIT_PASS | EXIT_FAIL) => Ok(parse_report(stdout)?.observation()),
        Some(EXIT_REFUSED) => Ok(Observation::NoVerdict {
            no_verdict: stderr.trim().replace(path, name),
        }),
        Some(other) => Err(format!(
            "seizurecheck ended with code {other} and said: {}",
            stderr.trim()
        )),
        None => Err("seizurecheck was stopped by a signal, which is how the system ends a program when memory runs out".to_owned()),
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
    mut download: impl FnMut(&str, &Path) -> Result<(), String>,
) -> Result<Present, String> {
    let path = cache.join(&clip.name);
    if path
        .try_exists()
        .map_err(|error| cannot("read", &path, &error))?
    {
        return checked_cache_file(clip, path);
    }
    if offline {
        return Ok(Present::Skipped);
    }

    let mut errors = Vec::new();
    for url in &clip.urls {
        // Concurrent runs and later mirrors must each verify the same bytes they move into place.
        let staging = tempfile::tempdir_in(cache)
            .map_err(|error| cannot("create a download directory in", cache, &error))?;
        let partial = tempfile::TempPath::try_from_path(
            staging
                .path()
                .join(format!("{}{PARTIAL_SUFFIX}", clip.name)),
        )
        .map_err(|error| cannot("locate the download in", staging.path(), &error))?;
        if let Err(problem) = download(url, &partial).and_then(|()| check_digest(clip, &partial)) {
            errors.push(format!("{url}: {problem}"));
            continue;
        }
        return match partial.persist_noclobber(&path) {
            Ok(()) => Ok(Present::At(path)),
            Err(failure) if failure.error.kind() == std::io::ErrorKind::AlreadyExists => {
                checked_cache_file(clip, path)
            }
            Err(failure) => Err(cannot("move into place", &path, &failure.error)),
        };
    }
    Err(format!(
        "{} The next run downloads it again.",
        errors.join("\n")
    ))
}

fn checked_cache_file(clip: &Clip, path: PathBuf) -> Result<Present, String> {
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
            clip.name
        ))
    }
}

// A check needs examples that fail. Tears of Steel stays in the release run for its cost.
// See docs/adr/0419-require-four-flashing-files-in-the-complete-check.md.
// The published clips are ten of two seconds each.
const CHECK: [&str; 6] = [
    "harmless",
    "published",
    "Lightningblackout1.webm",
    "Arm-Stroboscope_RaumZeitPiraten.mp4",
    "DOD_100849516-720x406-800k.mp4",
    "Lightningstorm01.webm",
];

/// The clips a selection names, in the order of `clips` and each once: every clip for an empty
/// selection, the complete check for `check`, a kind for `harmless`, `flashing` or `published`, and files by name.
pub fn selected<'a>(clips: &'a [Clip], selection: &[String]) -> Result<Vec<&'a Clip>, String> {
    let mut names = Vec::new();
    for name in selection {
        if name == "check" {
            names.extend(CHECK);
        } else {
            names.push(name.as_str());
        }
    }
    if let Some(name) = names
        .iter()
        .find(|name| !clips.iter().any(|clip| clip.is_named_by(name)))
    {
        return Err(format!("no clip is called {name}"));
    }
    Ok(clips
        .iter()
        .filter(|clip| names.is_empty() || names.iter().any(|name| clip.is_named_by(name)))
        .collect())
}

impl Clip {
    /// Whether a selection names this clip, by its kind or by its name.
    fn is_named_by(&self, name: &str) -> bool {
        match name {
            "harmless" => self.kind == Kind::Harmless,
            "flashing" => self.kind == Kind::Flashing,
            "published" => self.kind == Kind::Published,
            _ => self.name == name,
        }
    }
}

/// What one run of seizurecheck gave.
#[derive(Clone, Debug)]
pub struct Ran {
    pub observation: Observation,
    /// The digest of the report, when seizurecheck gave verdicts.
    pub report_digest: Option<String>,
    /// The report, when seizurecheck gave verdicts.
    pub report: Option<Report>,
}

/// Runs `seizurecheck --threads <threads> --json - <path>`, with `--from` and `--to` for a time
/// range and the options of a stated screen, and reads what it says, its report and the report's
/// digest. With `needs_the_shared_scan` a run without that scan is an error.
pub fn run_seizurecheck(
    seizurecheck: &Path,
    path: &Path,
    part: &Part<'_>,
    threads: NonZeroUsize,
    needs_the_shared_scan: bool,
) -> Result<Ran, String> {
    let mut command = Command::new(seizurecheck);
    command.args(["--threads", &threads.to_string()]);
    if needs_the_shared_scan {
        command.arg(COUNT_SHARED_PATTERN_SCANS);
    }
    if let Some(range) = part.range {
        command.args(["--from", &range.from, "--to", &range.to]);
    }
    if let Some(screen) = part.screen {
        command.args(["--screen", &screen.screen, "--distance", &screen.distance]);
    }
    let output = command
        .args(["--json", "-"])
        .arg(path)
        .output()
        .map_err(|error| format!("cannot start {}: {error}", seizurecheck.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let code = output.status.code();
    let report = report(code, &stdout)?;
    if needs_the_shared_scan {
        reached_the_shared_scan(&stderr)?;
    }
    let observation = match &report {
        Some(report) => report.observation(),
        None => observation(
            code,
            &stdout,
            &stderr,
            &path.display().to_string(),
            &part.clip.name,
        )?,
    };
    Ok(Ran {
        observation,
        report_digest: report_digest(code, &stdout)?,
        report,
    })
}

/// Whether the shared pattern scan knew of unchanged lines, by what `seizurecheck` wrote to standard
/// error, or why that proves nothing. The two steps after that are not asked for, as no clip of the
/// list reaches them. A generated clip in `crates/seizurecheck-cli/tests/cli.rs` does.
fn reached_the_shared_scan(stderr: &str) -> Result<(), String> {
    let counts = stderr.lines().find_map(|line| {
        let (sampled, rest) = line
            .strip_prefix(PART_OF_THE_LINES_FIRST)?
            .split_once(UNCHANGED_LINES_KNOWN)?;
        let (known, _) = rest.split_once(LEFT_OUT)?;
        Some((sampled, known))
    });
    let Some((sampled, known)) = counts else {
        return Err(format!(
            "seizurecheck did not say whether the shared pattern scan ran: {}",
            stderr.trim()
        ));
    };
    let count = |text: &str| {
        text.parse::<u64>()
            .map_err(|_| format!("{text:?} is no count of shared pattern scans"))
    };
    if count(sampled)? == 0 || count(known)? == 0 {
        return Err(format!(
            "the shared pattern scan did not run with unchanged lines: {sampled} scan(s) read part \
             of the lines first and {known} knew of unchanged lines. It needs \
             {SHARED_PATTERN_SCAN_THREADS} threads and the memory docs/agents/local-ci.md names. \
             With both, the analysis no longer uses it for this clip."
        ));
    }
    Ok(())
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

/// Builds the `seizurecheck` command in the release profile and returns where it is.
pub fn build_seizurecheck(repository: &Path) -> Result<PathBuf, String> {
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

/// The path of the `seizurecheck` executable in Cargo's JSON messages.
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

[shared_pattern_scan]
clips = ["meadow.mp4"]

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
  {{ from = "0:01", to = "0:03", what = "lightning", own_run = true }},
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

    /// A failure or warning of a JSON report, from `start` to `end` seconds, each a numerator
    /// and a denominator, over `pixels`.
    fn event(start: (u64, u64), end: (u64, u64), pixels: u64) -> String {
        let time = |(numerator, denominator): (u64, u64)| {
            format!(r#"{{"numerator": {numerator}, "denominator": {denominator}}}"#)
        };
        format!(
            r#"{{"kind": "luminance_flash", "start": {}, "end": {}, "area": {{"pixels": {pixels}}}}}"#,
            time(start),
            time(end)
        )
    }

    /// One rule set of a JSON report: its identifier, verdict, analysis version, failures and
    /// warnings.
    type ReportedRules<'a> = (&'a str, &'a str, u32, Vec<String>, Vec<String>);

    /// The JSON report seizurecheck writes with these rule sets, as it reads back.
    fn report_with(rule_sets: &[ReportedRules<'_>]) -> Report {
        let rule_sets: Vec<String> = rule_sets
            .iter()
            .map(|(id, verdict, version, failures, warnings)| {
                format!(
                    r#"{{"id": "{id}", "verdict": "{verdict}", "analysis_version": {version}, "failures": [{}], "warnings": [{}]}}"#,
                    failures.join(", "),
                    warnings.join(", ")
                )
            })
            .collect();
        let text = format!(
            r#"{{"tool_version": "0.1.0", "video": {{"duration": {{"numerator": 60, "denominator": 1}}}}, "rule_sets": [{}]}}"#,
            rule_sets.join(", ")
        );
        report(Some(1), &text)
            .expect("the sample report is valid")
            .expect("a report with verdicts")
    }

    /// The run that gave `report`.
    fn ran(report: Report) -> Ran {
        Ran {
            observation: report.observation(),
            report_digest: None,
            report: Some(report),
        }
    }

    /// The part of `clip` that a run checks whole.
    fn whole_part(clip: &Clip) -> Part<'_> {
        Part {
            clip,
            range: None,
            screen: None,
        }
    }

    /// The part of `clip` that its time range at `index` makes.
    fn range_part(clip: &Clip, index: usize) -> Part<'_> {
        Part {
            clip,
            range: Some(&clip.time_ranges[index]),
            screen: None,
        }
    }

    /// The sample clip that flashes, with a range of its own run and a range without.
    fn storm(clips: &[Clip]) -> &Clip {
        clips
            .iter()
            .find(|clip| clip.name == "storm.webm")
            .expect("the sample lists storm.webm")
    }

    #[test]
    fn only_a_run_that_knew_of_unchanged_lines_reached_the_shared_pattern_scan() {
        let line = |sampled: u32, known: u32| {
            format!(
                "seizurecheck: warning: something else\n\
                 shared pattern scan: part of the lines first {sampled}, \
                 unchanged lines known {known}, left out 0, lines of two rule sets compared 0\n"
            )
        };
        assert_eq!(reached_the_shared_scan(&line(172, 168)), Ok(()));
        for (sampled, known) in [(0, 0), (172, 0)] {
            let problem = reached_the_shared_scan(&line(sampled, known))
                .expect_err("the scan knew of no unchanged lines");
            assert!(problem.contains("4 threads"), "{problem}");
        }
        for silent in ["", "shared pattern scan: part of the lines first many\n"] {
            let problem = reached_the_shared_scan(silent).expect_err("no counts");
            assert!(problem.contains("did not say"), "{problem}");
        }
    }

    #[test]
    fn the_list_names_the_clips_that_must_reach_the_shared_pattern_scan() {
        let named = |clips: &str| {
            let text =
                list_text("").replace(r#"clips = ["meadow.mp4"]"#, &format!("clips = [{clips}]"));
            List::parse(&text)
                .expect("the sample list is valid")
                .clips(MANIFEST)
        };
        assert!(named(r#""meadow.mp4", "storm.webm""#).is_ok());
        for (clips, reason) in [
            ("", "no clip has to reach the shared pattern scan"),
            (
                r#""gone.mp4""#,
                "gone.mp4 has to reach the shared pattern scan",
            ),
        ] {
            let problem = named(clips).expect_err("the scan needs a clip of the list");
            assert!(problem.contains(reason), "{problem}");
        }
    }

    /// A directory of its own for one test, removed when the value is dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            let path = env::temp_dir().join(format!(
                "seizurecheck-xtask-footage-{}-{test}",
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
                    urls: vec!["https://example.org/media/raw/0123abc/clips/meadow.mp4".to_owned()],
                    sha3_256: DIGEST_A.to_owned(),
                    pixels: Some(3840 * 2160),
                    frames: Some(482),
                    time_ranges: Vec::new(),
                    expected: BTreeMap::new(),
                    screens: Vec::new(),
                },
                Clip {
                    name: "clock.webp".to_owned(),
                    kind: Kind::Harmless,
                    urls: vec!["https://example.org/media/raw/0123abc/clips/clock.webp".to_owned()],
                    sha3_256: DIGEST_B.to_owned(),
                    pixels: None,
                    frames: None,
                    time_ranges: Vec::new(),
                    expected: BTreeMap::new(),
                    screens: Vec::new(),
                },
                Clip {
                    name: "storm.webm".to_owned(),
                    kind: Kind::Flashing,
                    urls: vec!["https://example.org/storm.webm".to_owned()],
                    sha3_256: DIGEST_C.to_owned(),
                    pixels: Some(1280 * 720),
                    frames: None,
                    time_ranges: vec![
                        TimeRange {
                            from: "0:01".to_owned(),
                            to: "0:03".to_owned(),
                            what: "lightning".to_owned(),
                            own_run: true,
                        },
                        TimeRange {
                            from: "40".to_owned(),
                            to: "45.5".to_owned(),
                            what: "nothing".to_owned(),
                            own_run: false,
                        },
                    ],
                    expected: BTreeMap::new(),
                    screens: Vec::new(),
                },
            ]
        );
    }

    #[test]
    fn downloads_the_manifest_of_the_pinned_commit() {
        let manifest = list("").manifest();
        assert_eq!(
            manifest.urls,
            ["https://example.org/media/raw/0123abc/manifest.json"]
        );
        assert_eq!(manifest.sha3_256, DIGEST_C);
    }

    #[test]
    fn media_mirrors_use_the_pinned_commit_for_the_manifest_and_its_clips() {
        let text = list_text("").replace(
            "[harmless]",
            r#"mirrors = ["https://mirror.example/{file}?ref={commit}"]

[harmless]"#,
        );
        let list = List::parse(&text).expect("the template is valid");
        assert_eq!(
            list.manifest().urls,
            [
                "https://example.org/media/raw/0123abc/manifest.json",
                "https://mirror.example/manifest.json?ref=0123abc",
            ]
        );
        let clips = list.clips(MANIFEST).expect("the manifest is valid");
        assert_eq!(
            clips[0].urls,
            [
                "https://example.org/media/raw/0123abc/clips/meadow.mp4",
                "https://mirror.example/clips/meadow.mp4?ref=0123abc",
            ]
        );
        for invalid in [
            "http://mirror.example/{file}?ref={commit}",
            "https://mirror.example/{file}",
            "https://mirror.example/{commit}",
        ] {
            let broken = text.replace("https://mirror.example/{file}?ref={commit}", invalid);
            let error = List::parse(&broken)
                .expect_err("every address must pin the file and commit over HTTPS");
            assert!(error.contains(invalid), "{error}");
        }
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

        let mirror = List::parse(&list_text("").replace(
            "size = 30",
            "mirrors = [\"http://mirror.example/storm.webm\"]\nsize = 30",
        ))
        .expect_err("a mirror without HTTPS is refused");
        assert!(
            mirror.contains("http://mirror.example/storm.webm"),
            "{mirror}"
        );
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
                ("wcag-2-2-sc-2-3-1", Verdict::Fail, 2),
            ]),
        )]);
        assert_eq!(
            list("").unexplained(&clips(), &now),
            vec![String::from(
                "meadow.mp4: wcag-2-2-sc-2-3-1 is not pass, and no finding in docs/reference-set/real-footage.toml says why"
            )]
        );
        let explained = list(
            "[[finding]]\nclip = \"meadow.mp4\"\nrule_set = \"wcag-2-2-sc-2-3-1\"\nnote = \"n\"\n",
        );
        assert_eq!(explained.unexplained(&clips(), &now), Vec::<String>::new());
    }

    #[test]
    fn a_flashing_clip_may_fail_but_needs_a_finding_for_no_verdict() {
        let failing = observed(&[("storm.webm", verdicts(&[("ofcom-2017", Verdict::Fail, 3)]))]);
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
                "storm.webm: seizurecheck gave no verdict, and no finding in docs/reference-set/real-footage.toml says why"
            )]
        );
        let explained = list("[[finding]]\nclip = \"storm.webm\"\nnote = \"n\"\n");
        assert_eq!(
            explained.unexplained(&clips(), &refused),
            Vec::<String>::new()
        );
    }

    /// A published clip whose makers expect a WCAG pass, checked on a stated screen as well.
    const PUBLISHED: &str = r#"
[[published]]
title = "Test clips"
credit = "Someone"
doi = "10.1000/clips"
page = "https://example.org/clips"
results = "https://example.org/paper"
licence = { name = "CC BY 4.0", url = "https://creativecommons.org/licenses/by/4.0/", statement_url = "https://example.org/clips", read_on = "2026-12-23" }
width = 480
height = 360

[[published.clip]]
file = "square.mp4"
url = "https://example.org/clips/square.mp4"
size = 40
md5 = "d41d8cd98f00b204e9800998ecf8427e"
sha3_256 = "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
shows = "a small square"
expected = { wcag-2-2-sc-2-3-1 = "pass" }
screens = [{ screen = "480x360mm", distance = "914mm" }]
"#;

    const SQUARE_ON_A_SCREEN: &str = "square.mp4 on 480x360mm at 914mm";

    #[test]
    fn a_published_clip_is_checked_whole_and_on_each_stated_screen() {
        let clips = list(PUBLISHED).clips(MANIFEST).expect("valid");
        let names: Vec<String> = selected(&clips, &["published".to_owned()])
            .expect("the kind is known")
            .into_iter()
            .flat_map(Clip::parts)
            .map(|part| part.name())
            .collect();
        assert_eq!(names, ["square.mp4", SQUARE_ON_A_SCREEN]);
    }

    #[test]
    fn a_published_clip_needs_a_finding_where_it_differs_from_what_its_makers_expect() {
        let finding = |clip: &str| {
            format!(
                "{PUBLISHED}\n[[finding]]\nclip = \"{clip}\"\nrule_set = \"wcag-2-2-sc-2-3-1\"\nnote = \"n\"\n"
            )
        };
        let results = |wcag| {
            verdicts(&[
                ("wcag-2-2-sc-2-3-1", wcag, 5),
                // The makers expect nothing under the other rule sets.
                ("trace-2024", Verdict::Fail, 4),
            ])
        };
        let now = observed(&[
            ("square.mp4", results(Verdict::Fail)),
            (SQUARE_ON_A_SCREEN, results(Verdict::Pass)),
        ]);
        let unexplained = |text: &str| {
            let list = list(text);
            let clips = list.clips(MANIFEST).expect("valid");
            list.unexplained(&clips, &now)
        };
        let missing = "square.mp4: wcag-2-2-sc-2-3-1 is not pass, and no finding in docs/reference-set/real-footage.toml says why";
        let stale = format!(
            "{SQUARE_ON_A_SCREEN}: the finding about wcag-2-2-sc-2-3-1 in docs/reference-set/real-footage.toml no longer matches what seizurecheck gives; remove it"
        );
        assert_eq!(unexplained(PUBLISHED), [missing]);
        assert_eq!(unexplained(&finding("square.mp4")), Vec::<String>::new());
        assert_eq!(unexplained(&finding(SQUARE_ON_A_SCREEN)), [missing, &stale]);
        // A rule set that no report has would leave the clip compared with nothing.
        let unknown = PUBLISHED.replace("wcag-2-2-sc-2-3-1", "wcag-2-3");
        assert_ne!(unknown, PUBLISHED);
        assert_eq!(
            unexplained(&unknown),
            ["square.mp4", SQUARE_ON_A_SCREEN].map(|run| format!(
                "{run}: the makers expect a verdict under wcag-2-3, which seizurecheck did not check"
            ))
        );
    }

    #[test]
    fn refuses_a_published_clip_without_an_expected_verdict_or_an_https_address() {
        for (from, to) in [
            ("{ wcag-2-2-sc-2-3-1 = \"pass\" }", "{}"),
            (
                "https://example.org/clips/square",
                "http://example.org/square",
            ),
        ] {
            let text = list_text(&PUBLISHED.replace(from, to));
            let problem = List::parse(&text).expect_err("the clip is refused");
            assert!(problem.starts_with("square.mp4: "), "{problem}");
        }
    }

    #[test]
    fn a_finding_that_no_longer_matches_must_go_but_one_about_a_skipped_clip_stays() {
        let findings = list(
            "[[finding]]\nclip = \"meadow.mp4\"\nrule_set = \"wcag-2-2-sc-2-3-1\"\nnote = \"n\"\n",
        );
        let passing = observed(&[(
            "meadow.mp4",
            verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Pass, 3)]),
        )]);
        assert_eq!(
            findings.unexplained(&clips(), &passing),
            vec![String::from(
                "meadow.mp4: the finding about wcag-2-2-sc-2-3-1 in docs/reference-set/real-footage.toml no longer matches what seizurecheck gives; remove it"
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
                        ("wcag-2-2-sc-2-3-1", Verdict::Fail, 2),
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
                    ("wcag-2-2-sc-2-3-1", Verdict::Pass, 3),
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
                "meadow.mp4: pinned itu-r-bt1702-3 pass (3), wcag-2-2-sc-2-3-1 fail (2), now itu-r-bt1702-3 pass (3), wcag-2-2-sc-2-3-1 pass (3)".to_owned(),
                "storm.webm: no result pinned in docs/reference-set/real-footage-results.toml".to_owned(),
            ]
        );
    }

    #[test]
    fn recording_replaces_the_observed_clips_keeps_skipped_ones_and_drops_unlisted_ones() {
        let pinned = results(
            observed(&[
                (
                    "meadow.mp4",
                    verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Fail, 2)]),
                ),
                (
                    "clock.webp",
                    verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Pass, 2)]),
                ),
                (
                    "gone.mp4",
                    verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Pass, 2)]),
                ),
            ]),
            &[],
        );
        let now = observed(&[(
            "meadow.mp4",
            verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Pass, 3)]),
        )]);
        assert_eq!(
            pinned.recorded(&clips(), &results(now, &[])),
            results(
                observed(&[
                    (
                        "meadow.mp4",
                        verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Pass, 3)])
                    ),
                    (
                        "clock.webp",
                        verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Pass, 2)])
                    ),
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
                        ("wcag-2-2-sc-2-3-1", Verdict::Fail, 2),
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
        let mut seen = Results::default();
        for part in &storm(&clips).parts() {
            seen.insert(part, verdicts(&[]), Some(DIGEST_A.to_owned()));
        }
        assert_eq!(
            seen.report_digests,
            BTreeMap::from([("storm.webm".to_owned(), DIGEST_A.to_owned())])
        );
        let names: Vec<&String> = seen.clips.keys().collect();
        assert_eq!(names, ["storm.webm", "storm.webm from 0:01 to 0:03"]);
    }

    #[test]
    fn the_report_digest_leaves_out_the_tool_version_and_a_refusal_has_none() {
        let report = |tool: &str, verdict: &str| {
            format!(
                r#"{{"tool_version": "{tool}", "rule_sets": [{{"id": "wcag-2-2-sc-2-3-1", "verdict": "{verdict}", "analysis_version": 2}}]}}"#
            )
        };
        // The SHA3-256 digests of `{"rule_sets":[{"analysis_version":2,"id":"wcag-2-2-sc-2-3-1",
        // "verdict":"pass"}]}` and of the same text with "fail".
        let passing = "4652583d1bf0c87f2739a47106276275507b4b01d51e58dc1f5b1b45c2aa34a8";
        let failing = "8517b28ec7eef98a3b92991bbd63d7ff919345a6b47eb8199f0052daf4776a7a";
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
        let report = r#"{"schema_version": "1.0", "video": {"duration": null}, "rule_sets": [
            {"id": "itu-r-bt1702-3", "verdict": "pass", "analysis_version": 3, "failures": [],
             "warnings": []},
            {"id": "wcag-2-2-sc-2-3-1", "verdict": "fail", "analysis_version": 2, "failures": [
                {"start": {"numerator": 1, "denominator": 2}, "end": {"numerator": 1, "denominator": 1}}
            ], "warnings": []}
        ]}"#;
        assert_eq!(
            observation(Some(1), report, "", "/cache/meadow.mp4", "meadow.mp4"),
            Ok(verdicts(&[
                ("itu-r-bt1702-3", Verdict::Pass, 3),
                ("wcag-2-2-sc-2-3-1", Verdict::Fail, 2),
            ]))
        );
        // seizurecheck always writes both lists, so a report without them is not one of its own.
        let without_lists = r#"{"video": {"duration": null}, "rule_sets": [
            {"id": "wcag-2-2-sc-2-3-1", "verdict": "pass", "analysis_version": 2}
        ]}"#;
        assert_eq!(
            observation(
                Some(0),
                without_lists,
                "",
                "/cache/meadow.mp4",
                "meadow.mp4"
            ),
            Err(
                "cannot read seizurecheck's JSON report: missing field `failures` at line 2 column 81"
                    .to_owned()
            )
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
            "seizurecheck was stopped by a signal, which is how the system ends a program when memory runs out"
        );
        let crashed =
            observation(Some(101), "", "panicked", "/c/a", "a").expect_err("a crash is an error");
        assert_eq!(
            crashed,
            "seizurecheck ended with code 101 and said: panicked"
        );
        // A run that could not finish says nothing about the clip, so it is never recorded as the
        // clip's result.
        let unfinished = observation(Some(3), "", "not enough memory", "/c/a", "a")
            .expect_err("an unfinished run is an error");
        assert_eq!(
            unfinished,
            "seizurecheck ended with code 3 and said: not enough memory"
        );
    }

    #[test]
    fn an_offline_run_skips_a_clip_it_does_not_have() {
        let scratch = Scratch::new("offline");
        let clip = clip_with_a_mirror();
        let present = ensure(&clip, &scratch.0, true, |_, _| {
            panic!("an offline run downloads nothing")
        });
        assert_eq!(present, Ok(Present::Skipped));
    }

    fn clip_with_a_mirror() -> Clip {
        let text = list_text("").replace(
            "size = 30",
            r#"mirrors = ["https://mirror.example/storm.webm"]
size = 30"#,
        );
        let list = List::parse(&text).expect("the catalogue can name an HTTPS mirror");
        let mut clip = storm(&list.clips(MANIFEST).expect("the manifest is valid")).clone();
        // SHA3-256 of the three bytes "abc".
        clip.sha3_256 =
            "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532".to_owned();
        clip
    }

    #[test]
    fn a_mirror_supplies_the_pinned_bytes_after_the_source_refuses_the_download() {
        let scratch = Scratch::new("mirror-fallback");
        let clip = clip_with_a_mirror();
        let mut requests = Vec::new();
        let present = ensure(&clip, &scratch.0, false, |url, to| {
            requests.push(url.to_owned());
            if url == "https://example.org/storm.webm" {
                fs::write(to, "incomplete transfer").expect("the partial download can be written");
                return Err("HTTP 403".to_owned());
            }
            fs::write(to, "abc").map_err(|error| error.to_string())
        });
        assert_eq!(
            requests,
            [
                "https://example.org/storm.webm",
                "https://mirror.example/storm.webm"
            ]
        );
        let cached = scratch.0.join("storm.webm");
        assert_eq!(present, Ok(Present::At(cached.clone())));
        assert_eq!(fs::read(&cached).expect("the clip is cached"), b"abc");
    }

    #[test]
    fn overlapping_downloads_keep_the_first_verified_file_in_place() {
        let clip = clip_with_a_mirror();
        for (contents, digest) in [
            ("abc", clip.sha3_256.as_str()),
            (
                "def",
                "8e0d8f672252acb0ffc5093db8653b181513bf9a2097e737b4f73533dcaf46df",
            ),
        ] {
            let scratch = Scratch::new("overlapping-downloads");
            let cached = scratch.0.join(&clip.name);
            let winner = Clip {
                sha3_256: digest.to_owned(),
                ..clip.clone()
            };
            let late = ensure(&clip, &scratch.0, false, |url, first_path| {
                assert_eq!(url, "https://example.org/storm.webm");
                fs::write(first_path, "abc").expect("the first download can be written");
                let saved = ensure(&winner, &scratch.0, false, |_, second_path| {
                    fs::write(second_path, contents).map_err(|error| error.to_string())
                });
                assert_eq!(saved, Ok(Present::At(cached.clone())));
                Ok(())
            });
            assert_eq!(
                fs::read(&cached).expect("the winner is cached"),
                contents.as_bytes()
            );
            if contents == "abc" {
                assert_eq!(late, Ok(Present::At(cached)));
            } else {
                let error = late.expect_err("the cache winner differs from this run's pin");
                assert!(error.contains(digest), "{error}");
            }
        }
    }

    #[test]
    fn unavailable_sources_and_wrong_bytes_leave_the_cache_empty() {
        let scratch = Scratch::new("mirror-errors");
        let clip = clip_with_a_mirror();
        for bad_bytes in [false, true] {
            let mut requests = Vec::new();
            let error = ensure(&clip, &scratch.0, false, |url, to| {
                requests.push(url.to_owned());
                if bad_bytes {
                    fs::write(to, "wrong").map_err(|error| error.to_string())
                } else {
                    Err("HTTP 403".to_owned())
                }
            })
            .expect_err("neither source supplied the pinned file");
            assert_eq!(requests.len(), 2);
            for url in &requests {
                assert!(error.contains(url), "{error}");
            }
            assert!(
                error.contains(if bad_bytes { "SHA3-256" } else { "HTTP 403" }),
                "{error}"
            );
            assert_eq!(
                fs::read_dir(&scratch.0)
                    .expect("the cache can be read")
                    .count(),
                0
            );
        }
    }

    #[test]
    fn a_download_is_checked_and_then_kept() {
        let scratch = Scratch::new("download");
        let clip = clip_with_a_mirror();
        let present = ensure(&clip, &scratch.0, false, |url, to| {
            assert_eq!(url, "https://example.org/storm.webm");
            fs::write(to, "abc").map_err(|error| error.to_string())
        });
        assert_eq!(present, Ok(Present::At(scratch.0.join("storm.webm"))));
        let again = ensure(&clip, &scratch.0, true, |_, _| {
            panic!("a file in the cache is not downloaded again")
        });
        assert_eq!(again, present);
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
    fn the_complete_check_keeps_all_but_tears_of_steel() {
        let mut list =
            List::parse(&read(&crate::repository().join(LIST_FILE)).expect("footage list"))
                .expect("the repository list is valid");
        // The sample manifest has different harmless clips.
        list.finding.clear();
        list.shared_pattern_scan.clips = vec!["meadow.mp4".to_owned()];
        let clips = list.clips(MANIFEST).expect("the sample manifest is valid");
        let check = selected(&clips, &["check".to_owned()]).expect("the check names listed clips");
        let omitted: Vec<_> = clips
            .iter()
            .filter(|clip| !check.contains(clip))
            .map(|clip| clip.name.as_str())
            .collect();
        assert_eq!(omitted, ["tears_of_steel_720p.mov"]);
        assert_eq!(
            check
                .iter()
                .filter(|clip| clip.kind == Kind::Flashing)
                .count(),
            4
        );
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
    fn every_clip_is_checked_whole_and_a_range_only_when_it_has_a_run_of_its_own() {
        let clips = clips();
        let names: Vec<String> = clips
            .iter()
            .flat_map(Clip::parts)
            .map(|part| part.name())
            .collect();
        assert_eq!(
            names,
            [
                "meadow.mp4",
                "clock.webp",
                "storm.webm",
                "storm.webm from 0:01 to 0:03"
            ]
        );
    }

    #[test]
    fn a_range_fails_a_rule_set_exactly_when_a_whole_file_failure_reaches_into_it() {
        let clips = clips();
        // From 40 to 45.5 s.
        let range = &storm(&clips).time_ranges[1];
        let verdict = |start, end| {
            let whole = report_with(&[(
                "wcag-2-2-sc-2-3-1",
                "fail",
                16,
                vec![event(start, end, 9)],
                vec![],
            )]);
            match whole.range_observation(range) {
                Ok(Observation::Verdicts(results)) => results["wcag-2-2-sc-2-3-1"].verdict,
                other => panic!("no verdict: {other:?}"),
            }
        };
        let cases = [
            (
                "ends at the first frame of the range",
                (39, 1),
                (40, 1),
                Verdict::Fail,
            ),
            (
                "starts at the last frame of the range",
                (91, 2),
                (46, 1),
                Verdict::Fail,
            ),
            ("crosses the start", (38, 1), (41, 1), Verdict::Fail),
            ("crosses the end", (45, 1), (47, 1), Verdict::Fail),
            ("crosses both edges", (30, 1), (50, 1), Verdict::Fail),
            ("lies inside", (42, 1), (43, 1), Verdict::Fail),
            ("one instant at the start", (40, 1), (40, 1), Verdict::Fail),
            ("one instant at the end", (91, 2), (91, 2), Verdict::Fail),
            ("ends just before", (39, 1), (3_999, 100), Verdict::Pass),
            ("starts just after", (4_551, 100), (46, 1), Verdict::Pass),
            ("lies in another range", (2, 1), (5, 2), Verdict::Pass),
        ];
        let wrong: Vec<&str> = cases
            .iter()
            .filter(|(_, start, end, expected)| verdict(*start, *end) != *expected)
            .map(|(what, ..)| *what)
            .collect();
        assert_eq!(wrong, Vec::<&str>::new());
        // A warning fails nothing, and every rule set keeps its analysis version.
        let whole = report_with(&[
            (
                "trace-2024",
                "pass",
                12,
                vec![],
                vec![event((41, 1), (42, 1), 9)],
            ),
            (
                "nhk-jba-2020",
                "fail",
                33,
                vec![event((2, 1), (3, 1), 9)],
                vec![],
            ),
        ]);
        assert_eq!(
            whole.range_observation(range),
            Ok(verdicts(&[
                ("trace-2024", Verdict::Pass, 12),
                ("nhk-jba-2020", Verdict::Pass, 33),
            ]))
        );
    }

    #[test]
    fn a_derived_range_verdict_that_differs_from_the_pinned_one_fails_the_check() {
        let clips = clips();
        let storm = storm(&clips);
        let whole = ran(report_with(&[(
            "wcag-2-2-sc-2-3-1",
            "fail",
            16,
            vec![event((42, 1), (43, 1), 9)],
            vec![],
        )]));
        let failing = verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Fail, 16)]);
        let mut now = Results::default();
        now.insert(
            &storm.parts()[0],
            failing.clone(),
            Some(DIGEST_A.to_owned()),
        );
        for (part, derived) in derived_ranges(storm, &whole) {
            now.insert(&part, derived.expect("the range is readable"), None);
        }
        let pinned = results(
            observed(&[
                ("storm.webm", failing),
                (
                    "storm.webm from 40 to 45.5",
                    verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Pass, 16)]),
                ),
            ]),
            &[("storm.webm", DIGEST_A)],
        );
        assert_eq!(
            pinned.differences(&clips, &now),
            [
                "storm.webm from 40 to 45.5: pinned wcag-2-2-sc-2-3-1 pass (16), now wcag-2-2-sc-2-3-1 fail (16)"
            ]
        );
    }

    #[test]
    fn a_whole_file_without_a_verdict_gives_none_to_the_ranges_without_a_run() {
        let clips = clips();
        let refused = Observation::NoVerdict {
            no_verdict: "error: no decoder".to_owned(),
        };
        let whole = Ran {
            observation: refused.clone(),
            report_digest: None,
            report: None,
        };
        let derived: Vec<(String, Result<Observation, String>)> =
            derived_ranges(storm(&clips), &whole)
                .into_iter()
                .map(|(part, observation)| (part.name(), observation))
                .collect();
        assert_eq!(
            derived,
            [("storm.webm from 40 to 45.5".to_owned(), Ok(refused))]
        );
        let reversed = TimeRange {
            from: "4".to_owned(),
            to: "3".to_owned(),
            what: String::new(),
            own_run: false,
        };
        assert_eq!(
            whole.range_observation(&reversed),
            Err("the time range from 4 to 3: the time range ends before it starts".to_owned())
        );
    }

    #[test]
    fn a_range_seizurecheck_would_refuse_gets_no_derived_verdict() {
        // The file ends at 60 s.
        let whole = report_with(&[("wcag-2-2-sc-2-3-1", "pass", 16, vec![], vec![])]);
        let refusal = |from: &str, to: &str| {
            whole
                .range_observation(&TimeRange {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    what: String::new(),
                    own_run: false,
                })
                .expect_err("a refused range")
        };
        assert_eq!(
            [
                refusal("1:2", "0:03"),
                refusal("0:03", "1:2"),
                refusal("3", "3"),
                refusal("4", "3"),
                refusal("59", "61"),
                refusal("60", "61"),
            ],
            [
                "cannot read the time range from 1:2 to 0:03",
                "cannot read the time range from 0:03 to 1:2",
                "the time range from 3 to 3: the time range ends where it starts, so it holds no time",
                "the time range from 4 to 3: the time range ends before it starts",
                "the time range from 59 to 61 does not lie in the file, which ends at 60/1 s",
                "the time range from 60 to 61 does not lie in the file, which ends at 60/1 s",
            ]
        );
        assert_eq!(
            whole.range_observation(&TimeRange {
                from: "59".to_owned(),
                to: "60".to_owned(),
                what: String::new(),
                own_run: false,
            }),
            Ok(verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Pass, 16)]))
        );
    }

    #[test]
    fn a_range_run_must_give_the_verdicts_or_the_lack_of_one_the_whole_file_gives_its_range() {
        let clips = clips();
        // From 0:01 to 0:03.
        let part = storm(&clips).parts()[1];
        let whole = ran(report_with(&[
            (
                "wcag-2-2-sc-2-3-1",
                "fail",
                16,
                vec![event((5, 2), (4, 1), 12)],
                vec![],
            ),
            // Fails the whole file only outside the range.
            (
                "trace-2024",
                "fail",
                12,
                vec![event((41, 1), (42, 1), 9)],
                vec![event((11, 5), (12, 5), 4)],
            ),
        ]));
        let refused_because = |reason: &str| Ran {
            observation: Observation::NoVerdict {
                no_verdict: reason.to_owned(),
            },
            report_digest: None,
            report: None,
        };
        let refused = || refused_because("error: no decoder");
        let run = |wcag: &str, failures: Vec<String>| {
            ran(report_with(&[
                ("wcag-2-2-sc-2-3-1", wcag, 16, failures, vec![]),
                ("trace-2024", "pass", 12, vec![], vec![]),
            ]))
        };
        let differences = [
            // The failure cut at the end of the range, with a smaller area, and no warning.
            range_run_difference(&whole, &part, &run("fail", vec![event((5, 2), (3, 1), 8)])),
            range_run_difference(&whole, &part, &run("pass", vec![])),
            range_run_difference(&whole, &part, &refused()),
            range_run_difference(&refused(), &part, &refused()),
            range_run_difference(&refused(), &part, &refused_because("error: cannot seek")),
            range_run_difference(&refused(), &part, &run("pass", vec![])),
        ];
        let label = "storm.webm from 0:01 to 0:03";
        assert_eq!(
            differences,
            [
                Ok(None),
                Ok(Some(format!(
                    "{label}: the run gives trace-2024 pass (12), wcag-2-2-sc-2-3-1 pass (16) and the whole file trace-2024 pass (12), wcag-2-2-sc-2-3-1 fail (16)"
                ))),
                Ok(Some(format!(
                    "{label}: the run gives no verdict: error: no decoder and the whole file trace-2024 pass (12), wcag-2-2-sc-2-3-1 fail (16)"
                ))),
                Ok(None),
                Ok(None),
                Ok(Some(format!(
                    "{label}: the run gives trace-2024 pass (12), wcag-2-2-sc-2-3-1 pass (16) and the whole file no verdict: error: no decoder"
                ))),
            ]
        );
    }

    #[test]
    fn a_file_larger_than_1080p_or_of_unknown_size_is_checked_alone() {
        let clips = clips();
        let alone: Vec<bool> = clips.iter().map(|clip| clip.parts()[0].alone()).collect();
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
                "storm.webm: seizurecheck gave no verdict, and no finding in docs/reference-set/real-footage.toml says why"
            )]
        );
    }

    #[test]
    fn a_time_range_no_longer_in_the_list_is_dropped_by_a_record_and_reported_by_a_check() {
        let whole = verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Fail, 2)]);
        let range = verdicts(&[("wcag-2-2-sc-2-3-1", Verdict::Fail, 3)]);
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
            urls: Vec::new(),
            sha3_256: String::new(),
            pixels: Some(1920 * 1080),
            frames: Some(482),
            time_ranges: Vec::new(),
            expected: BTreeMap::new(),
            screens: Vec::new(),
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
                own_run: true,
            }],
            ..meadow.clone()
        };
        let whole = |clip: &Clip| whole_part(clip).start_order();
        assert_eq!(
            whole_part(&meadow).pixels_to_analyse(),
            Some(1920 * 1080 * 482)
        );
        assert_eq!(range_part(&storm, 0).pixels_to_analyse(), None);
        assert!(whole(&meadow) < whole(&fence));
        assert!(range_part(&storm, 0).start_order() < whole(&meadow));
    }

    #[test]
    fn finds_the_executable_in_cargo_s_messages() {
        let messages = r#"{"reason":"compiler-artifact","target":{"name":"seizurecheck_core"},"executable":null}
{"reason":"compiler-artifact","target":{"name":"seizurecheck"},"executable":null}
{"reason":"compiler-artifact","target":{"name":"seizurecheck"},"executable":"/target/release/seizurecheck"}
{"reason":"build-finished","success":true}"#;
        assert_eq!(
            executable(messages),
            Some(PathBuf::from("/target/release/seizurecheck"))
        );
    }

    #[test]
    fn range_queue_starts_the_longest_prefix_not_the_longest_requested_range() {
        use std::sync::Mutex;
        let clip = Clip {
            name: "prefix.mp4".to_owned(),
            kind: Kind::Flashing,
            urls: Vec::new(),
            sha3_256: String::new(),
            pixels: Some(1280 * 720),
            frames: None,
            time_ranges: [("0", "60"), ("1:59", "2:00.5"), ("120", "120.500")]
                .into_iter()
                .map(|(from, to)| TimeRange {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    what: String::new(),
                    own_run: true,
                })
                .collect(),
            expected: BTreeMap::new(),
            screens: Vec::new(),
        };
        let parts: Vec<Part<'_>> = (0..clip.time_ranges.len())
            .map(|index| range_part(&clip, index))
            .collect();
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
            seizurecheck_core::time_range::Margins::for_rule_sets(
                &seizurecheck_core::rule_set::RULE_SETS
            )
            .from_start
        );
    }

    #[test]
    fn range_times_are_read_in_the_cli_clock_and_decimal_forms_without_rejecting_inputs() {
        for (text, nanos) in [
            ("60", 60_000_000_000),
            ("60.5", 60_500_000_000),
            ("1:00.500", 60_500_000_000),
            ("0:01:00.000000001", 60_000_000_001),
            ("1:02:03.04", 3_723_040_000_000),
            ("000", 0),
        ] {
            assert_eq!(nanoseconds(text), Some(nanos), "{text}");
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
            assert_eq!(nanoseconds(text), None, "{text}");
        }
        // The list still accepts this spelling: the CLI judges a range it runs, and a range the
        // task derives from the whole file reports the time it cannot read.
        let text = list_text("").replace("\"45.5\"", "\"1:60\"");
        assert!(List::parse(&text).is_ok());
    }

    #[test]
    fn range_prefix_cost_weights_pixels_and_keeps_unknown_work_first() {
        let range = TimeRange {
            from: "0".into(),
            to: "60".into(),
            what: String::new(),
            own_run: true,
        };
        let clip = Clip {
            name: "prefix.mp4".into(),
            kind: Kind::Flashing,
            urls: Vec::new(),
            sha3_256: String::new(),
            pixels: Some(3),
            frames: Some(1),
            time_ranges: vec![range.clone()],
            expected: BTreeMap::new(),
            screens: Vec::new(),
        };
        let later = Clip {
            pixels: Some(1),
            time_ranges: vec![TimeRange {
                to: "120".into(),
                ..range.clone()
            }],
            ..clip.clone()
        };
        assert!(range_part(&clip, 0).start_order() < range_part(&later, 0).start_order());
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
            assert_eq!(range_part(&unknown, 0).start_order(), (0, Reverse(0)));
        }
        let unknown_whole = Clip {
            frames: None,
            ..clip.clone()
        };
        assert!(whole_part(&unknown_whole).start_order() < range_part(&clip, 0).start_order());
        assert!(range_part(&clip, 0).start_order() < whole_part(&clip).start_order());
    }
}
