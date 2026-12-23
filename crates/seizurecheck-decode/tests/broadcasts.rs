//! The real broadcasts of `docs/reference-set/broadcasts.toml`, checked where the maintainer's
//! files are present.
//!
//! The files are copyrighted and stay outside the repository. Set `SEIZURECHECK_BROADCASTS` to the
//! directory that holds them, each named after its id in the list with any extension. For each
//! listed broadcast the test prints a notice when its file is missing. A file that is present
//! must match the SHA3-256 digest pinned for it, in the list or in the directory's `pins.toml`,
//! and then it must get every verdict the list
//! expects. `docs/reference-set/README.md` describes the procedure, and
//! `docs/adr/0104-the-list-of-real-broadcasts-is-a-toml-file-and-their-files-are-found-by-id.md`
//! the reasons.

use std::env;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::thread;

use seizurecheck_core::analysis::{Analysis, Analyzer, AnalyzerOptions, Verdict as CoreVerdict};
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RuleSet, TRACE_2024,
    WCAG_2_3_1,
};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_decode::VideoFile;
use seizurecheck_testgen::broadcasts::{Broadcast, Broadcasts, Kind};
use seizurecheck_testgen::trace::{RuleSet as ListedRuleSet, Verdict};
use sha3::{Digest, Sha3_256};

/// The variable that names the directory with the maintainer's files.
const DIRECTORY: &str = "SEIZURECHECK_BROADCASTS";

/// The file in that directory that pins the SHA3-256 digests of recordings whose identity stays
/// out of the repository. Without it a recording the list does not pin fails as unpinned.
/// `docs/adr/0286-privately-held-recordings-are-pinned-beside-the-files.md` says why.
const PINS: &str = "pins.toml";

/// The list with the digests of the pins file in `directory` added, or the list as it is when
/// the directory has no pins file.
fn pinned_in(list: Broadcasts, directory: &Path) -> Result<Broadcasts, String> {
    let path = directory.join(PINS);
    match fs::read_to_string(&path) {
        Ok(text) => list
            .pinned(&text)
            .map_err(|error| format!("{}: {error}", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(list),
        Err(error) => Err(format!("can't read {}: {error}", path.display())),
    }
}

/// What became of one listed broadcast.
enum Outcome {
    /// The file was there, matched its digest and got every expected verdict.
    Checked,
    /// Nothing was checked, for this reason.
    Skipped(String),
    /// The file was there and something did not match.
    Wrong(String),
}

/// Writes a line to the standard error stream directly. The test harness captures what
/// `eprintln!` prints and shows it only for a failing test; a skip must be visible on a passing
/// run too, so nobody reads it as a pass.
fn notice(line: &str) {
    let mut stderr = io::stderr().lock();
    // A notice that can't be written changes no result.
    let _ = writeln!(stderr, "{line}");
}

/// The rule set of the analysis that a list key stands for.
const fn rule_set(listed: ListedRuleSet) -> RuleSet {
    match listed {
        ListedRuleSet::ItuR => ITU_R_BT1702_3,
        ListedRuleSet::Ofcom => OFCOM_ANNEX_1,
        ListedRuleSet::Iso => ISO_9241_391,
        ListedRuleSet::Wcag => WCAG_2_3_1,
        ListedRuleSet::Trace2024 => TRACE_2024,
        ListedRuleSet::NhkJba => NHK_JBA_2020,
    }
}

fn flash_kind(kind: Kind) -> FlashKind {
    match kind {
        Kind::Luminance => FlashKind::Luminance,
        Kind::Red => FlashKind::Red,
    }
}

/// The files in `directory` whose name without its extension is `id`, in name order.
fn files_named(directory: &Path, id: &str) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_file() && path.file_stem().is_some_and(|stem| stem == id) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// The SHA3-256 digest of a file as lowercase hexadecimal digits.
fn digest(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha3_256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .fold(String::new(), |mut text, byte| {
            write!(text, "{byte:02x}").expect("writing to a string cannot fail");
            text
        }))
}

/// Checks one broadcast against the files in `directory`.
fn check(entry: &Broadcast, directory: Option<&Path>) -> Outcome {
    let Some(directory) = directory else {
        return Outcome::Skipped(format!("{DIRECTORY} is not set"));
    };
    let files = match files_named(directory, &entry.id) {
        Ok(files) => files,
        Err(error) => {
            return Outcome::Wrong(format!("can't read {}: {error}", directory.display()));
        }
    };
    let path = match files.as_slice() {
        [] => {
            return Outcome::Skipped(format!(
                "no file named {}.* in {}",
                entry.id,
                directory.display()
            ));
        }
        [path] => path,
        _ => return Outcome::Wrong(format!("{} files are named {}.*", files.len(), entry.id)),
    };
    let actual = match digest(path) {
        Ok(actual) => actual,
        Err(error) => return Outcome::Wrong(format!("can't read {}: {error}", path.display())),
    };
    match &entry.sha3_256 {
        None => {
            return Outcome::Wrong(format!(
                "{} has no pinned digest; if it is the documented broadcast, add {} = \
                 \"{actual}\" under [sha3_256] in {}",
                path.display(),
                entry.id,
                directory.join(PINS).display()
            ));
        }
        Some(pinned) if *pinned != actual => {
            return Outcome::Wrong(format!(
                "{} has the digest {actual}, not the pinned {pinned}",
                path.display()
            ));
        }
        Some(_) => {}
    }
    let expected: Vec<(RuleSet, Verdict)> = entry
        .expected
        .iter()
        .map(|(&listed, &verdict)| (rule_set(listed), verdict))
        .collect();
    if expected.is_empty() {
        return Outcome::Skipped("the finding supports no verdict under any rule set".to_owned());
    }
    analyse(entry, path, &expected)
}

/// Files run sequentially; cap their analysis at four workers to leave capacity for other tests.
fn broadcast_threads(available: NonZeroUsize) -> NonZeroUsize {
    available.min(NonZeroUsize::new(4).unwrap())
}

#[test]
fn sequential_broadcasts_use_up_to_four_available_workers() {
    for (available, expected) in [(1, 1), (2, 2), (4, 4), (24, 4)] {
        assert_eq!(
            broadcast_threads(NonZeroUsize::new(available).unwrap()).get(),
            expected,
        );
    }
}

/// Decodes the file, analyses it and compares each verdict with the list.
fn analyse(entry: &Broadcast, path: &Path, expected: &[(RuleSet, Verdict)]) -> Outcome {
    let rule_sets: Vec<RuleSet> = expected.iter().map(|(rule_set, _)| *rule_set).collect();
    let threads = broadcast_threads(thread::available_parallelism().unwrap_or(NonZeroUsize::MIN));
    let analysis = match analyse_file(path, &rule_sets, threads) {
        Ok(analysis) => analysis,
        Err(error) => return Outcome::Wrong(error),
    };
    let mut wrong = Vec::new();
    for ((rule_set, verdict), result) in expected.iter().zip(&analysis.results) {
        let actual = match result.verdict {
            CoreVerdict::Pass => Verdict::Pass,
            CoreVerdict::Fail => Verdict::Fail,
        };
        if actual != *verdict {
            wrong.push(format!(
                "{}: {actual:?}, the list expects {verdict:?}",
                rule_set.standard
            ));
        } else if let (Verdict::Fail, Some(kind)) = (verdict, entry.kind)
            && !result
                .failures
                .iter()
                .any(|failure| failure.kind == flash_kind(kind))
        {
            wrong.push(format!(
                "{}: fails with no {} as the finding describes",
                rule_set.standard,
                flash_kind(kind)
            ));
        }
    }
    if wrong.is_empty() {
        Outcome::Checked
    } else {
        Outcome::Wrong(wrong.join("; "))
    }
}

/// Analyses every decoded frame with the caller's worker budget.
fn analyse_file(
    path: &Path,
    rule_sets: &[RuleSet],
    threads: NonZeroUsize,
) -> Result<Analysis, String> {
    let video = VideoFile::open(path)
        .map_err(|error| format!("can't decode {}: {error}", path.display()))?;
    let mut analyzer = Analyzer::with_options(
        rule_sets,
        ViewingCondition::Default,
        video.info().format,
        AnalyzerOptions {
            threads,
            ..Default::default()
        },
    )
    .map_err(|error| format!("can't analyse: {error}"))?;
    for frame in video {
        frame
            .map_err(|error| error.to_string())
            .and_then(|frame| analyzer.push(&frame).map_err(|error| error.to_string()))
            .map_err(|error| format!("can't analyse {}: {error}", path.display()))?;
    }
    analyzer
        .finish()
        .map_err(|error| format!("can't analyse: {error}"))
}

#[test]
fn broadcast_workers_preserve_complete_public_fixture_analyses() {
    let rule_sets = [
        OFCOM_ANNEX_1,
        ITU_R_BT1702_3,
        ISO_9241_391,
        WCAG_2_3_1,
        TRACE_2024,
        NHK_JBA_2020,
    ];
    // Exercise both a luminance failure and a passing file through the decoder.
    for (name, verdict) in [
        ("flashing-border.mkv", CoreVerdict::Fail),
        (STAND_IN, CoreVerdict::Pass),
    ] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media")
            .join(name);
        let serial = analyse_file(&path, &rule_sets, NonZeroUsize::MIN).unwrap();
        assert_eq!(serial.results[0].verdict, verdict, "{name}: Ofcom");
        let parallel = analyse_file(
            &path,
            &rule_sets,
            broadcast_threads(NonZeroUsize::new(4).unwrap()),
        )
        .unwrap();
        assert_eq!(
            serial, parallel,
            "{name}: complete analysis at one and four workers"
        );
    }
}

// The harness itself, with a decoder fixture in place of a broadcast. The fixture has three
// frames, too few for any flash, so it passes every rule set.

/// The fixture that stands in for a broadcast.
const STAND_IN: &str = "ffv1-gray-8.mkv";

/// The SHA3-256 digest of the stand-in's bytes, computed with Python's `hashlib.sha3_256`.
const STAND_IN_DIGEST: &str = "07ee0068aa4d86f249a99a33be5049b7a63e2333ad164db7d47d07cce55c7d78";

/// A list of the stand-in alone, with the digest and the Ofcom verdict given.
fn stand_in_list(sha3_256: &str, ofcom: &str) -> Broadcasts {
    let text = format!(
        r#"
[[broadcast]]
id = "stand-in"
title = "A decoder fixture"
broadcaster = "none"
shown = "never"
precision = "C"
pass = false
time_range = ""
kind = "luminance"
expected = {{ ofcom = "{ofcom}" }}
rebuilds = []
obtain = ""
sha3_256 = "{sha3_256}"

[broadcast.finding]
by = "nobody"
reference = "none"
date = "2026-11-14"
url = "https://example.org/"
outcome = "none"
states = "none"
checked = "report"
"#
    );
    Broadcasts::parse(&text).expect("a valid entry")
}

/// A list entry for the stand-in, with the digest and the Ofcom verdict given.
fn stand_in_entry(sha3_256: &str, ofcom: &str) -> Broadcast {
    stand_in_list(sha3_256, ofcom).all()[0].clone()
}

/// Writes `text` as the pins file of `directory`.
fn write_pins(directory: &Path, text: &str) {
    fs::write(directory.join(PINS), text).expect("the pins file writes");
}

/// The stand-in's entry after the pins file of `directory` is read, or why it can't be.
fn pinned_stand_in(sha3_256: &str, ofcom: &str, directory: &Path) -> Result<Broadcast, String> {
    pinned_in(stand_in_list(sha3_256, ofcom), directory).map(|list| list.all()[0].clone())
}

/// A directory of its own for one test, holding the stand-in as `stand-in.mkv`.
fn directory_with_stand_in(test: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("broadcasts")
        .join(test);
    fs::create_dir_all(&directory).expect("a directory under the target directory");
    fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media")
            .join(STAND_IN),
        directory.join("stand-in.mkv"),
    )
    .expect("the fixture copies");
    directory
}

#[test]
fn a_broadcast_is_skipped_when_no_directory_is_named() {
    let entry = stand_in_entry(STAND_IN_DIGEST, "pass");
    assert!(
        matches!(check(&entry, None), Outcome::Skipped(reason) if reason == "SEIZURECHECK_BROADCASTS is not set")
    );
}

#[test]
fn a_broadcast_is_skipped_when_its_file_is_missing() {
    let directory = directory_with_stand_in("missing");
    let mut entry = stand_in_entry(STAND_IN_DIGEST, "pass");
    entry.id = "another-broadcast".to_owned();
    assert!(
        matches!(check(&entry, Some(&directory)), Outcome::Skipped(reason) if reason.starts_with("no file named another-broadcast.* in "))
    );
}

#[test]
fn a_present_file_without_a_listed_digest_fails_and_names_its_digest() {
    let directory = directory_with_stand_in("no-digest");
    let entry = stand_in_entry("", "pass");
    assert!(
        matches!(check(&entry, Some(&directory)), Outcome::Wrong(problem)
            if problem.contains(&format!("add stand-in = \"{STAND_IN_DIGEST}\" under [sha3_256] in "))
                && problem.ends_with(PINS))
    );
}

#[test]
fn a_digest_pinned_beside_the_files_identifies_a_file_the_list_does_not_pin() {
    let directory = directory_with_stand_in("pinned");
    write_pins(
        &directory,
        &format!("[sha3_256]\nstand-in = \"{STAND_IN_DIGEST}\"\n"),
    );
    let passes = pinned_stand_in("", "pass", &directory).expect("the pins file reads");
    assert!(matches!(check(&passes, Some(&directory)), Outcome::Checked));
    let fails = pinned_stand_in("", "fail", &directory).expect("the pins file reads");
    assert!(
        matches!(check(&fails, Some(&directory)), Outcome::Wrong(problem) if problem == "Ofcom Guidance Notes, Section 2, Annex 1: Pass, the list expects Fail")
    );
}

#[test]
fn a_file_that_differs_from_its_pin_fails() {
    let directory = directory_with_stand_in("pinned-other");
    write_pins(
        &directory,
        &format!("[sha3_256]\nstand-in = \"{}\"\n", "0".repeat(64)),
    );
    let entry = pinned_stand_in("", "pass", &directory).expect("the pins file reads");
    assert!(
        matches!(check(&entry, Some(&directory)), Outcome::Wrong(problem) if problem.contains(&format!("has the digest {STAND_IN_DIGEST}, not the pinned 000")))
    );
}

#[test]
fn a_directory_without_a_pins_file_keeps_the_list_as_it_is() {
    let directory = directory_with_stand_in("no-pins");
    assert_eq!(
        pinned_stand_in("", "pass", &directory),
        Ok(stand_in_entry("", "pass"))
    );
}

#[test]
fn a_pins_file_that_does_not_fit_the_list_is_refused() {
    let directory = directory_with_stand_in("bad-pins");
    let digest = format!("\"{STAND_IN_DIGEST}\"");
    for (list_digest, pins, problem) in [
        (
            STAND_IN_DIGEST,
            format!("[sha3_256]\nstand-in = {digest}\n"),
            "stand-in has a digest in the list and in the pins file".to_owned(),
        ),
        (
            "",
            format!("[sha3_256]\nanother = {digest}\n"),
            "another is pinned but not listed".to_owned(),
        ),
        (
            "",
            "[sha3_256]\nstand-in = \"ABC\"\n".to_owned(),
            "stand-in: the digest \"ABC\" is not 64 lowercase hexadecimal digits".to_owned(),
        ),
        (
            "",
            "[sha3_256]\nstand-in = \"\"\n".to_owned(),
            "stand-in: the digest \"\" is not 64 lowercase hexadecimal digits".to_owned(),
        ),
        (
            "",
            format!("[sha256]\nstand-in = {digest}\n"),
            "not a pins file: ".to_owned(),
        ),
    ] {
        write_pins(&directory, &pins);
        let refused = pinned_stand_in(list_digest, "pass", &directory)
            .expect_err("a pins file that does not fit is refused");
        assert!(refused.contains(&problem), "{pins}: {refused}");
    }
}

#[test]
fn a_present_file_with_another_digest_fails() {
    let directory = directory_with_stand_in("other-digest");
    let entry = stand_in_entry(&"0".repeat(64), "pass");
    assert!(
        matches!(check(&entry, Some(&directory)), Outcome::Wrong(problem) if problem.contains(&format!("has the digest {STAND_IN_DIGEST}, not the pinned 000")))
    );
}

#[test]
fn a_present_file_with_its_digest_is_checked_against_the_listed_verdict() {
    let directory = directory_with_stand_in("checked");
    let passes = stand_in_entry(STAND_IN_DIGEST, "pass");
    assert!(matches!(check(&passes, Some(&directory)), Outcome::Checked));
    let fails = stand_in_entry(STAND_IN_DIGEST, "fail");
    assert!(
        matches!(check(&fails, Some(&directory)), Outcome::Wrong(problem) if problem == "Ofcom Guidance Notes, Section 2, Annex 1: Pass, the list expects Fail")
    );
}

#[test]
fn every_present_broadcast_gets_its_documented_verdicts() {
    let listed = Broadcasts::listed().expect("the list in docs/reference-set reads");
    let directory = env::var_os(DIRECTORY).map(PathBuf::from);
    let list = match directory.as_deref() {
        Some(directory) => {
            pinned_in(listed, directory).unwrap_or_else(|problem| panic!("{problem}"))
        }
        None => listed,
    };
    let mut wrong = Vec::new();
    for entry in list.all() {
        match check(entry, directory.as_deref()) {
            Outcome::Checked => notice(&format!("checked {}", entry.id)),
            Outcome::Skipped(reason) => notice(&format!("skipped {}: {reason}", entry.id)),
            Outcome::Wrong(problem) => wrong.push(format!("{}: {problem}", entry.id)),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
