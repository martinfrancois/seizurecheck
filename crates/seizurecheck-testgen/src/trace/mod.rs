//! The Trace Center's photosensitive epilepsy test media: definitions, expected results and the
//! conversion of a definition into a [`VideoDefinition`].
//!
//! The media come from <https://github.com/traceRERC/pse-test-media> under the BSD-3-Clause
//! licence and are vendored, with their origin and how to update them, in `vendor/` next to this
//! crate's manifest. Each set's list (`<set>.csv`) is the authority for expected results. The
//! `expected_result` object in each definition contradicts its list in several sets;
//! [`TraceMedia::contradictions`] reports where.

pub mod format;

use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use crate::definition::{ColourEncoding, Layer, Mask, Rational, VideoDefinition};
use format::{DefinitionFile, FormatError};

/// The limits seizurecheck checks a video against for one standard, or for the Trace Center 2024
/// proposal, in the edition seizurecheck checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RuleSet {
    /// ITU-R BT.1702-3 (11/2023).
    ItuR,
    /// Ofcom Guidance Notes, Section 2, Annex 1, issue of 18 July 2017.
    Ofcom,
    /// ISO 9241-391:2016.
    Iso,
    /// WCAG Success Criterion 2.3.1, one check for WCAG 2.0, 2.1 and 2.2.
    Wcag,
    /// The Trace Center 2024 proposal, which is a proposal and not a standard.
    Trace2024,
    /// The NHK/JBA guideline as revised on 1 April 2020.
    NhkJba,
}

/// A pass or a fail of one video against one rule set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// The video meets the rule set's limits.
    Pass,
    /// The video breaks a limit of the rule set.
    Fail,
}

/// The verdict per kind of flash, where a list states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KindVerdicts {
    /// The verdict on luminance flashes alone.
    pub luminance: Verdict,
    /// The verdict on red flashes alone.
    pub red: Verdict,
}

/// The expected result of one test, as its set's list states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedResult {
    verdict: Verdict,
    kinds: Option<KindVerdicts>,
    dimension: String,
}

impl ExpectedResult {
    pub(crate) fn new(verdict: Verdict, kinds: Option<KindVerdicts>, dimension: String) -> Self {
        Self {
            verdict,
            kinds,
            dimension,
        }
    }

    /// The listed verdict.
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        self.verdict
    }

    /// The verdict per kind of flash. Only the two combined sets list it.
    #[must_use]
    pub fn kinds(&self) -> Option<KindVerdicts> {
        self.kinds
    }

    /// The list's `dimension` column as written: what makes a passing test pass, such as `area`,
    /// `count` or `luminance`, and `FAIL` or `fail_<kind>` for a failing one.
    #[must_use]
    pub fn dimension(&self) -> &str {
        &self.dimension
    }
}

/// The sets Trace has published, with the rule sets each set's expected results apply to.
///
/// From the table in Trace's `video_creation/README.md`, extended by the three newer sets: the
/// two `trace24` sets the README does not list apply to the Trace proposal like the other
/// `trace24` sets, and the scene-change set is marked experimental with no rule set. A set not
/// in this table stops [`TraceMedia::open`], so a new set gets a deliberate mapping.
const SETS: &[(&str, &[RuleSet])] = &[
    (
        "30fps_alternating_01",
        &[
            RuleSet::ItuR,
            RuleSet::Ofcom,
            RuleSet::Iso,
            RuleSet::Wcag,
            RuleSet::Trace2024,
        ],
    ),
    ("broadcast_30fps_01", BROADCAST),
    ("broadcast_30fps_combo01", BROADCAST),
    ("broadcast_30fps_inf01", BROADCAST),
    ("broadcast_30fps_inf02", BROADCAST),
    ("broadcast_30fps_red01", BROADCAST),
    ("broadcast_30fps_red02", BROADCAST),
    ("scene_30fps_0p1rl", &[]),
    ("trace24_30fps_01", TRACE_2024),
    ("trace24_30fps_area_combo01", TRACE_2024),
    ("trace24_30fps_combo01", TRACE_2024),
    ("trace24_30fps_inf01", TRACE_2024),
    ("trace24_30fps_red01", TRACE_2024),
    ("trace24_30fps_red02", TRACE_2024),
    ("trace24_30fps_sync01", TRACE_2024),
    ("wcagc_30fps_area01", WCAG),
    ("wcagc_30fps_area02", WCAG),
    ("wcagc_30fps_area03", WCAG),
];

const BROADCAST: &[RuleSet] = &[RuleSet::ItuR, RuleSet::Ofcom, RuleSet::Iso];
const TRACE_2024: &[RuleSet] = &[RuleSet::Trace2024];
const WCAG: &[RuleSet] = &[RuleSet::Wcag];

/// Trace's definitions and their expected results, loaded from a copy of the media repository.
#[derive(Debug, Clone)]
pub struct TraceMedia {
    root: PathBuf,
    padding: u32,
    sets: Vec<TraceSet>,
}

/// One set: a directory of definitions with one list.
#[derive(Debug, Clone)]
pub struct TraceSet {
    name: String,
    rule_sets: &'static [RuleSet],
    tests: Vec<TraceTest>,
}

impl TraceSet {
    /// The directory name, such as `broadcast_30fps_01`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The rule sets the set's expected results apply to. Empty for the experimental
    /// scene-change set.
    #[must_use]
    pub fn rule_sets(&self) -> &'static [RuleSet] {
        self.rule_sets
    }

    /// The tests, sorted by name.
    #[must_use]
    pub fn tests(&self) -> &[TraceTest] {
        &self.tests
    }
}

/// One test: a definition and its listed expected result.
#[derive(Debug, Clone)]
pub struct TraceTest {
    set: String,
    name: String,
    rule_sets: &'static [RuleSet],
    expected: ExpectedResult,
    file: DefinitionFile,
    /// Where the definition was read from.
    path: PathBuf,
    /// Mask and pattern per layer, resolved inside the media root.
    layers: Vec<(PathBuf, PathBuf)>,
}

impl TraceTest {
    /// The set's name.
    #[must_use]
    pub fn set(&self) -> &str {
        &self.set
    }

    /// The test's name, which is also its definition's file name without `.json`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The expected result from the set's list.
    #[must_use]
    pub fn expected(&self) -> &ExpectedResult {
        &self.expected
    }

    /// The expected verdict against `rule_set`, or `None` when the set does not test it.
    #[must_use]
    pub fn verdict(&self, rule_set: RuleSet) -> Option<Verdict> {
        self.rule_sets
            .contains(&rule_set)
            .then_some(self.expected.verdict)
    }

    /// The definition as read from its JSON file.
    #[must_use]
    pub fn definition_file(&self) -> &DefinitionFile {
        &self.file
    }

    /// The mask and the pattern file of every layer, in layer order.
    #[must_use]
    pub fn layer_files(&self) -> Vec<PathBuf> {
        self.layers
            .iter()
            .flat_map(|(mask, pattern)| [mask.clone(), pattern.clone()])
            .collect()
    }
}

/// Where a definition's `expected_result` and its set's list disagree. The list decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contradiction {
    /// The set's name.
    pub set: String,
    /// The test's name.
    pub test: String,
    /// The rule set whose key disagrees.
    pub rule_set: RuleSet,
    /// The value in the definition, as written.
    pub definition_says: String,
    /// The verdict in the list.
    pub list_says: Verdict,
}

impl TraceMedia {
    /// The copy vendored with this crate, at the commit `vendor/README.md` names.
    ///
    /// # Errors
    ///
    /// As [`TraceMedia::open`].
    pub fn vendored() -> Result<Self, TraceError> {
        Self::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/pse-test-media"))
    }

    /// Reads the generator settings, every set's list and every definition under `root`, a
    /// directory laid out like Trace's repository. Masks and patterns are read later, by
    /// [`TraceMedia::definition`].
    ///
    /// # Errors
    ///
    /// A [`TraceError`] when a file can't be read or doesn't follow the format, when
    /// `video_creation` holds a set this crate does not know, or when a list and the definitions
    /// in its directory don't name the same tests.
    pub fn open(root: &Path) -> Result<Self, TraceError> {
        let config_path = root.join("video_config.json");
        let config = format::read_generator_config(&read_text(&config_path)?)
            .map_err(|error| TraceError::format(&config_path, &error))?;
        let mut sets = Vec::new();
        for name in directory_names(&root.join("video_creation"))? {
            sets.push(read_set(root, &name)?);
        }
        Ok(Self {
            root: root.to_owned(),
            padding: config.padding,
            sets,
        })
    }

    /// The directory the media were read from.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The sets, sorted by name.
    #[must_use]
    pub fn sets(&self) -> &[TraceSet] {
        &self.sets
    }

    /// Every test of every set, in set order.
    pub fn tests(&self) -> impl Iterator<Item = &TraceTest> {
        self.sets.iter().flat_map(|set| set.tests.iter())
    }

    /// The test `name` of set `set`.
    #[must_use]
    pub fn test(&self, set: &str, name: &str) -> Option<&TraceTest> {
        self.sets
            .iter()
            .find(|candidate| candidate.name == set)?
            .tests
            .iter()
            .find(|test| test.name == name)
    }

    /// The test as a [`VideoDefinition`]: 8-bit sRGB at the definition's frame rate, the size of
    /// its masks, and the generator's padding as lead-in.
    ///
    /// # Errors
    ///
    /// A [`TraceError`] when the definition has no layer, when a mask or pattern can't be read,
    /// or when the background is not four numbers with an alpha of 255. Masks of different sizes
    /// are reported by [`VideoDefinition::frames`].
    pub fn definition(&self, test: &TraceTest) -> Result<VideoDefinition, TraceError> {
        let background = test
            .file
            .background()
            .map_err(|error| TraceError::format(&test.path, &error))?;
        let mut layers = Vec::new();
        for (mask_path, pattern_path) in &test.layers {
            let mask = read_cached_mask(mask_path)?;
            let colours = format::read_pattern(&read_bytes(pattern_path)?)
                .map_err(|error| TraceError::format(pattern_path, &error))?
                .into_iter()
                .map(|colour| colour.map(|rgb| rgb.map(u16::from)))
                .collect();
            layers.push(Layer { mask, colours });
        }
        let first = &layers
            .first()
            .ok_or_else(|| TraceError::new(&test.path, "the definition has no layer"))?
            .mask;
        Ok(VideoDefinition {
            width: first.width(),
            height: first.height(),
            // The generator writes 8-bit PNG frames.
            bit_depth: 8,
            colour_encoding: match test.file.colormodel {
                format::ColourModel::Srgba => ColourEncoding::Srgb,
            },
            frame_rate: Rational {
                numerator: test.file.framerate,
                denominator: 1,
            },
            lead_in: self.padding,
            background: background.map(u16::from),
            layers,
        })
    }

    /// Every place where a definition's `expected_result` disagrees with its set's list, for the
    /// rule sets the set tests, in set, test and rule set order. A value that is not one of
    /// Trace's words, such as `s`, counts as a disagreement.
    #[must_use]
    pub fn contradictions(&self) -> Vec<Contradiction> {
        let mut found = Vec::new();
        for test in self.tests() {
            for &rule_set in test.rule_sets {
                let Some(says) = test.file.expected_result.for_rule_set(rule_set) else {
                    continue;
                };
                if !agrees(says, &test.expected) {
                    found.push(Contradiction {
                        set: test.set.clone(),
                        test: test.name.clone(),
                        rule_set,
                        definition_says: says.to_owned(),
                        list_says: test.expected.verdict,
                    });
                }
            }
        }
        found
    }
}

fn agrees(says: &str, listed: &ExpectedResult) -> bool {
    match format::json_verdict(says) {
        None => false,
        Some((verdict, kinds)) => {
            verdict == listed.verdict
                && match (kinds, listed.kinds) {
                    (Some(said), Some(list)) => said == list,
                    _ => true,
                }
        }
    }
}

fn read_set(root: &Path, name: &str) -> Result<TraceSet, TraceError> {
    let directory = root.join("video_creation").join(name);
    let rule_sets = SETS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, rule_sets)| *rule_sets)
        .ok_or_else(|| {
            TraceError::new(
                &directory,
                format!("set {name} is not known; add it to SETS with the rule sets it tests"),
            )
        })?;
    let list_path = directory.join(format!("{name}.csv"));
    let mut entries = format::read_list(&read_bytes(&list_path)?)
        .map_err(|error| TraceError::format(&list_path, &error))?;
    entries.sort_by(|a, b| a.filename.cmp(&b.filename));

    let listed: BTreeSet<&str> = entries
        .iter()
        .map(|entry| entry.filename.as_str())
        .collect();
    if listed.len() != entries.len() {
        return Err(TraceError::new(&list_path, "a test is listed twice"));
    }
    let defined = definition_names(&directory)?;
    let unlisted: Vec<&str> = defined
        .iter()
        .map(String::as_str)
        .filter(|name| !listed.contains(name))
        .collect();
    let undefined: Vec<&str> = listed
        .iter()
        .copied()
        .filter(|name| !defined.contains(*name))
        .collect();
    if !unlisted.is_empty() || !undefined.is_empty() {
        return Err(TraceError::new(
            &directory,
            format!(
                "the list and the definitions differ: not listed {unlisted:?}, no definition {undefined:?}"
            ),
        ));
    }

    let mut tests = Vec::new();
    for entry in entries {
        let path = directory.join(format!("{}.json", entry.filename));
        let file = format::read_definition(&read_text(&path)?)
            .map_err(|error| TraceError::format(&path, &error))?;
        let base = Path::new("video_creation").join(name);
        let layers = file
            .pattern
            .iter()
            .map(|layer| {
                Ok((
                    resolve(root, &base, &layer.spatial, &path)?,
                    resolve(root, &base, &layer.temporal_color, &path)?,
                ))
            })
            .collect::<Result<_, TraceError>>()?;
        tests.push(TraceTest {
            set: name.to_owned(),
            name: entry.filename,
            rule_sets,
            expected: entry.expected,
            file,
            path,
            layers,
        });
    }
    Ok(TraceSet {
        name: name.to_owned(),
        rule_sets,
        tests,
    })
}

/// Resolves `reference`, relative to `base` inside `root`, without leaving `root`. Resolving by
/// components keeps `..` out of the result, so equal files get equal paths.
fn resolve(root: &Path, base: &Path, reference: &str, from: &Path) -> Result<PathBuf, TraceError> {
    let outside = || TraceError::new(from, format!("{reference} points outside the media"));
    let mut parts: Vec<_> = base.components().collect();
    for component in Path::new(reference).components() {
        match component {
            Component::Normal(_) => parts.push(component),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop().ok_or_else(outside)?;
            }
            Component::RootDir | Component::Prefix(_) => return Err(outside()),
        }
    }
    Ok(parts
        .iter()
        .fold(root.to_owned(), |path, part| path.join(part)))
}

fn directory_names(directory: &Path) -> Result<Vec<String>, TraceError> {
    let mut names = Vec::new();
    for entry in fs::read_dir(directory).map_err(|error| TraceError::io(directory, &error))? {
        let entry = entry.map_err(|error| TraceError::io(directory, &error))?;
        if entry.path().is_dir() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

fn definition_names(directory: &Path) -> Result<BTreeSet<String>, TraceError> {
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(directory).map_err(|error| TraceError::io(directory, &error))? {
        let path = entry
            .map_err(|error| TraceError::io(directory, &error))?
            .path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            let stem = path
                .file_stem()
                .expect("a file with an extension has a stem");
            names.insert(stem.to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

/// Definitions in the pinned Trace set often use identical masks. Share their decoded pixels.
fn read_cached_mask(path: &Path) -> Result<Mask, TraceError> {
    static CACHE: OnceLock<Mutex<HashMap<Vec<u8>, Mask>>> = OnceLock::new();
    let bytes = read_bytes(path)?;
    let decode = || format::read_mask(&bytes).map_err(|error| TraceError::format(path, &error));
    if !path.starts_with(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/vendor/pse-test-media"
    )) {
        return decode();
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(mask) = cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&bytes)
        .cloned()
    {
        return Ok(mask);
    }
    let mask = decode()?;
    Ok(cache
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(bytes)
        .or_insert(mask)
        .clone())
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, TraceError> {
    fs::read(path).map_err(|error| TraceError::io(path, &error))
}

fn read_text(path: &Path) -> Result<String, TraceError> {
    fs::read_to_string(path).map_err(|error| TraceError::io(path, &error))
}

/// Why Trace's media can't be loaded, with the file it concerns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceError {
    path: PathBuf,
    message: String,
}

impl TraceError {
    fn new(path: &Path, message: impl Into<String>) -> Self {
        Self {
            path: path.to_owned(),
            message: message.into(),
        }
    }

    fn io(path: &Path, error: &std::io::Error) -> Self {
        Self::new(path, error.to_string())
    }

    fn format(path: &Path, error: &FormatError) -> Self {
        Self::new(path, error.to_string())
    }

    /// The file or directory the error concerns.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl fmt::Display for TraceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.path.display(), self.message)
    }
}

impl Error for TraceError {}
