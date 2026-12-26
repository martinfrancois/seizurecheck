//! The tasks of a release: `dist`, `installers`, `checksums`, `smoke-test`,
//! `reference-results` and `release-notes`.
//! `docs/releasing.md` says when each runs.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sha2::Sha256;
use sha3::{Digest, Sha3_256};

use crate::ffmpeg::{Pin, cannot, hex};
use crate::{EXIT_USAGE, dist, installers, results, smoke};

/// The usage lines of the release tasks.
pub const USAGE: &str = "  dist --target TARGET [--out DIR]
                build the release archives for TARGET into DIR, by default dist/
  installers DIR
                write install.sh and install.ps1 of this version into DIR, the scripts that
                download, check and install the release archive of the user's machine
  checksums DIR
                write DIR/checksums.txt with the SHA-256 and SHA3-256 of every other file in DIR
  smoke-test [--program PATH | --archive PATH]
                run seizurecheck on a generated video and compare the report with the pinned digest;
                without an option, build the program of the checks first
  reference-results [--previous FILE] OUT
                write the reference-set results of this version to OUT, with the changes since
                FILE, the results of the release before
  release-notes OUT
                write to OUT the paragraph that the release notes end with: the licence of the
                FFmpeg in the programs and where its source is";

/// The name of the checksum file, which the release publishes beside the archives.
pub const CHECKSUMS: &str = "checksums.txt";

/// Runs the release task `task` with `arguments`.
pub fn run(task: &str, repository: &Path, arguments: Vec<String>) -> ExitCode {
    let outcome = match parse(task, arguments) {
        Ok(call) => call.run(repository),
        Err(problem) => {
            eprintln!("{problem}\n\nusage:\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    match outcome {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

/// A release task with its arguments read.
#[derive(Debug, PartialEq, Eq)]
enum Call {
    Dist {
        target: String,
        out: Option<PathBuf>,
    },
    Installers {
        directory: PathBuf,
    },
    Checksums {
        directory: PathBuf,
    },
    SmokeTest {
        program: Option<PathBuf>,
        archive: Option<PathBuf>,
    },
    ReferenceResults {
        previous: Option<PathBuf>,
        out: PathBuf,
    },
    ReleaseNotes {
        out: PathBuf,
    },
}

/// The names of the release tasks, which `main` hands to [`run`].
pub const TASKS: [&str; 6] = [
    "dist",
    "installers",
    "checksums",
    "smoke-test",
    "reference-results",
    "release-notes",
];

fn parse(task: &str, arguments: Vec<String>) -> Result<Call, String> {
    let mut options: Vec<(String, String)> = Vec::new();
    let mut positional = Vec::new();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        if argument.starts_with("--") {
            let value = arguments
                .next()
                .ok_or_else(|| format!("{argument} needs a value"))?;
            options.push((argument, value));
        } else {
            positional.push(argument);
        }
    }
    let mut take = |name: &str| {
        options
            .iter()
            .position(|(option, _)| option == name)
            .map(|index| options.remove(index).1)
    };
    let call = match task {
        "dist" => Call::Dist {
            target: take("--target").ok_or("dist needs --target")?,
            out: take("--out").map(PathBuf::from),
        },
        "installers" => Call::Installers {
            directory: PathBuf::from(positional.pop().ok_or("installers needs a directory")?),
        },
        "checksums" => Call::Checksums {
            directory: PathBuf::from(positional.pop().ok_or("checksums needs a directory")?),
        },
        "smoke-test" => Call::SmokeTest {
            program: take("--program").map(PathBuf::from),
            archive: take("--archive").map(PathBuf::from),
        },
        "reference-results" => Call::ReferenceResults {
            previous: take("--previous").map(PathBuf::from),
            out: PathBuf::from(
                positional
                    .pop()
                    .ok_or("reference-results needs a file to write")?,
            ),
        },
        "release-notes" => Call::ReleaseNotes {
            out: PathBuf::from(
                positional
                    .pop()
                    .ok_or("release-notes needs a file to write")?,
            ),
        },
        _ => return Err(format!("{task} is not a release task")),
    };
    if let Some((option, _)) = options.first() {
        return Err(format!("{task} does not take {option}"));
    }
    if !positional.is_empty() {
        return Err(format!("{task} does not take {}", positional.join(" ")));
    }
    Ok(call)
}

impl Call {
    fn run(self, repository: &Path) -> Result<String, String> {
        match self {
            Self::Dist { target, out } => {
                let out = out.unwrap_or_else(|| repository.join(dist::OUT_DIRECTORY));
                let mut lines = Vec::new();
                for archive in dist::build(repository, dist::target(&target)?, &out)? {
                    let digest = crate::ffmpeg::sha3_256_of(&archive)
                        .map_err(|error| cannot("read", &archive, &error))?;
                    lines.push(format!("{}: SHA3-256 {digest}", archive.display()));
                }
                Ok(lines.join("\n"))
            }
            Self::Installers { directory } => {
                let written = installers::write(repository, &directory)?;
                Ok(written
                    .iter()
                    .map(|path| format!("wrote {}", path.display()))
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            Self::Checksums { directory } => {
                let path = write_checksums(&directory)?;
                Ok(format!("wrote {}", path.display()))
            }
            Self::SmokeTest { program, archive } => {
                let program = match (program, archive) {
                    (None, None) => smoke::Program::Build,
                    (Some(path), None) => smoke::Program::Path(path),
                    (None, Some(path)) => smoke::Program::Archive(path),
                    (Some(_), Some(_)) => {
                        return Err("smoke-test takes --program or --archive, not both".to_owned());
                    }
                };
                smoke::check(repository, program)
            }
            Self::ReferenceResults { previous, out } => {
                results::write(repository, previous.as_deref(), &out)?;
                Ok(format!("wrote {}", out.display()))
            }
            Self::ReleaseNotes { out } => {
                let pin = Pin::read(repository)?;
                fs::write(&out, release_note(&pin.sources()))
                    .map_err(|error| cannot("write", &out, &error))?;
                Ok(format!("wrote {}", out.display()))
            }
        }
    }
}

/// The lines of the checksum file for the files `files`, each a name and its contents: a
/// SHA-256 and a SHA3-256 line per file in the tagged form that `cksum --check` of GNU
/// coreutils reads, in the order of the names.
pub fn checksum_lines(files: &[(String, Vec<u8>)]) -> String {
    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    sorted
        .into_iter()
        .fold(String::new(), |mut lines, (name, data)| {
            writeln!(lines, "SHA256 ({name}) = {}", hex(&Sha256::digest(data)))
                .expect("writing to a String cannot fail");
            writeln!(
                lines,
                "SHA3-256 ({name}) = {}",
                hex(&Sha3_256::digest(data))
            )
            .expect("writing to a String cannot fail");
            lines
        })
}

/// Writes [`CHECKSUMS`] into `directory` for every other file in it.
fn write_checksums(directory: &Path) -> Result<PathBuf, String> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory).map_err(|error| cannot("read", directory, &error))? {
        let entry = entry.map_err(|error| cannot("read", directory, &error))?;
        let name = entry.file_name().into_string().map_err(|name| {
            format!("{} in {} is not UTF-8", name.display(), directory.display())
        })?;
        if name == CHECKSUMS || !entry.path().is_file() {
            continue;
        }
        let data = fs::read(entry.path()).map_err(|error| cannot("read", &entry.path(), &error))?;
        files.push((name, data));
    }
    if files.is_empty() {
        return Err(format!("{} holds no file to list", directory.display()));
    }
    let path = directory.join(CHECKSUMS);
    fs::write(&path, checksum_lines(&files)).map_err(|error| cannot("write", &path, &error))?;
    Ok(path)
}

/// The paragraph that ends the notes of a release: the line that FFmpeg's licence checklist
/// (<https://ffmpeg.org/legal.html>, item 9) asks for on a page with a download link, with
/// `ffmpeg_sources` as the page of the source.
fn release_note(ffmpeg_sources: &str) -> String {
    format!(
        "This software uses code of [FFmpeg](https://ffmpeg.org) licensed under the \
         [LGPLv2.1](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html) and its source can be \
         downloaded from [the release page of the FFmpeg build]({ffmpeg_sources}), with the changes \
         made to it. The `README.txt` of each archive says how to build seizurecheck with a \
         changed FFmpeg.\n"
    )
}

/// Checks that the release workflow runs `writes` before it writes `checksums.txt`, and attests
/// `files`.
#[cfg(test)]
pub(crate) fn assert_listed_and_attested(writes: &str, files: &[&str]) {
    let workflow =
        std::fs::read_to_string(crate::repository().join(".github/workflows/release.yml"))
            .expect("the release workflow");
    let lines: Vec<&str> = workflow.lines().map(str::trim).collect();
    let at = |line: &str| {
        lines
            .iter()
            .position(|written| *written == line)
            .unwrap_or_else(|| panic!("release.yml has no line {line}"))
    };
    assert!(
        at(writes) < at("ci/run cargo xtask checksums dist"),
        "what `{writes}` writes is listed in checksums.txt"
    );
    // The lines below `subject-path: |` up to the next empty line are the attested files.
    let subjects: Vec<&str> = lines[at("subject-path: |") + 1..]
        .iter()
        .take_while(|line| !line.is_empty())
        .copied()
        .collect();
    for file in files {
        assert!(subjects.contains(file), "{file} in {subjects:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn the_release_workflow_publishes_the_schema_of_the_json_report() {
        const SCHEMA: &str = "crates/seizurecheck-report/schema/report.schema.json";
        assert_listed_and_attested(&format!("cp {SCHEMA} dist/"), &["dist/report.schema.json"]);
        assert!(crate::repository().join(SCHEMA).is_file());
        for page in ["docs/reading-the-output.md", "docs/automatic-pipeline.md"] {
            let text = std::fs::read_to_string(crate::repository().join(page)).expect(page);
            assert!(
                text.contains("releases/download/v<tool_version>/report.schema.json"),
                "{page} gives the address of the schema"
            );
        }
    }

    #[test]
    fn reads_the_arguments_of_each_task() {
        assert_eq!(
            parse("dist", arguments("--target x86_64-unknown-linux-musl")),
            Ok(Call::Dist {
                target: "x86_64-unknown-linux-musl".to_owned(),
                out: None
            })
        );
        assert_eq!(
            parse(
                "reference-results",
                arguments("--previous old.json new.json")
            ),
            Ok(Call::ReferenceResults {
                previous: Some(PathBuf::from("old.json")),
                out: PathBuf::from("new.json")
            })
        );
        assert!(parse("dist", arguments("--out x")).is_err());
        assert!(parse("dist", arguments("--target a --colour red")).is_err());
        assert!(parse("checksums", arguments("a b")).is_err());
        assert_eq!(
            parse("installers", arguments("dist")),
            Ok(Call::Installers {
                directory: PathBuf::from("dist")
            })
        );
        assert!(parse("installers", arguments("")).is_err());
        assert!(parse("smoke-test", arguments("--archive")).is_err());
        assert_eq!(
            parse("release-notes", arguments("notes.md")),
            Ok(Call::ReleaseNotes {
                out: PathBuf::from("notes.md")
            })
        );
        assert!(parse("release-notes", arguments("")).is_err());
        for task in TASKS {
            let problem = parse(task, Vec::new()).err().unwrap_or_default();
            assert!(
                !problem.contains("is not a release task"),
                "{task}: {problem}"
            );
        }
        assert!(parse("release-notes", arguments("a b")).is_err());
    }

    #[test]
    fn the_release_notes_link_the_ffmpeg_licence_and_the_pinned_sources() {
        // A repository of its own, whose pin names a sources page this test knows.
        let scratch =
            std::env::temp_dir().join(format!("seizurecheck-release-notes-{}", std::process::id()));
        let pin_file = scratch.join(crate::ffmpeg::PIN_FILE);
        fs::create_dir_all(pin_file.parent().expect("a parent")).expect("a directory");
        fs::write(
            &pin_file,
            "release = \"v7.8.9-1\"\n\
             url = \"https://example.org/download/{release}/build-{target}.tar.xz\"\n\
             sources = \"https://example.org/releases/{release}\"\n\
             [sha3-256]\n",
        )
        .expect("a pin file");
        let out = scratch.join("notes.md");
        let written = Call::ReleaseNotes { out: out.clone() }.run(&scratch);
        let text = fs::read_to_string(&out);
        let _ = fs::remove_dir_all(&scratch);
        assert_eq!(written, Ok(format!("wrote {}", out.display())));
        assert_eq!(
            text.expect("the notes"),
            "This software uses code of [FFmpeg](https://ffmpeg.org) licensed under the \
             [LGPLv2.1](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html) and its \
             source can be downloaded from \
             [the release page of the FFmpeg build](https://example.org/releases/v7.8.9-1), with \
             the changes made to it. The `README.txt` of each archive says how to build \
             seizurecheck with a changed FFmpeg.\n"
        );
    }

    /// Each `Cargo.lock` under the repository root, as a path with `/` from that root. Every
    /// one belongs to a workspace of its own: the root one, and the fuzz target's, which
    /// cargo-fuzz keeps apart. Dot directories and build output (`target`, `dist`) are left
    /// out, and symbolic links are not followed.
    fn lock_files(repository: &Path) -> Vec<String> {
        fn walk(directory: &Path, prefix: &str, found: &mut Vec<String>) {
            let mut entries: Vec<_> = fs::read_dir(directory)
                .expect("a directory")
                .map(|entry| entry.expect("an entry"))
                .collect();
            entries.sort_by_key(fs::DirEntry::file_name);
            for entry in entries {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let kind = entry.file_type().expect("a file type");
                if kind.is_dir() && !name.starts_with('.') && name != "target" && name != "dist" {
                    walk(&entry.path(), &format!("{prefix}{name}/"), found);
                } else if kind.is_file() && name == "Cargo.lock" {
                    found.push(format!("{prefix}{name}"));
                }
            }
        }
        let mut found = Vec::new();
        walk(repository, "", &mut found);
        found
    }

    /// The manifests of each workspace, from the repository root: the root one of the workspace
    /// first, then its members.
    fn manifests(repository: &Path, locks: &[String]) -> Vec<(String, bool)> {
        let mut manifests = Vec::new();
        for lock in locks {
            let directory = lock.strip_suffix("Cargo.lock").expect("a lock file");
            let root_manifest = format!("{directory}Cargo.toml");
            let root: toml::Table = fs::read_to_string(repository.join(&root_manifest))
                .expect("the manifest beside the lock file")
                .parse()
                .expect("TOML");
            manifests.push((root_manifest.clone(), true));
            let members = root["workspace"]["members"].as_array().expect("members");
            for member in members {
                let member = format!("{directory}{}/Cargo.toml", member.as_str().expect("a path"));
                if member != format!("{directory}./Cargo.toml") {
                    manifests.push((member, false));
                }
            }
        }
        manifests
    }

    #[test]
    fn release_please_raises_every_version_of_the_workspace() {
        let repository = crate::repository();
        let config: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(repository.join("release-please-config.json")).expect("the config"),
        )
        .expect("JSON");
        let extra_files = config["packages"]["."]["extra-files"]
            .as_array()
            .expect("extra files");
        let generic: std::collections::BTreeSet<&str> = extra_files
            .iter()
            .filter(|file| file["type"] == "generic")
            .map(|file| file["path"].as_str().expect("a path"))
            .collect();
        let found = lock_files(repository);
        let mut marked = std::collections::BTreeSet::new();
        for (manifest, workspace_root) in manifests(repository, &found) {
            let text = fs::read_to_string(repository.join(&manifest)).expect("a manifest");
            for line in text.lines() {
                // The version of each workspace's root manifest, and each requirement on another
                // crate of the workspace, must be raised with the release, or the build breaks.
                let versioned = (line.starts_with("version = ") && workspace_root)
                    || (line.contains("path = \"") && line.contains("version = \"="));
                if versioned {
                    assert!(
                        line.ends_with("# x-release-please-version"),
                        "{manifest}: {line} lacks the release-please marker"
                    );
                    marked.insert(manifest.clone());
                }
            }
        }
        let marked: std::collections::BTreeSet<&str> = marked.iter().map(String::as_str).collect();
        assert_eq!(
            generic, marked,
            "release-please-config.json must list every marked manifest"
        );
        // Each lock file records the version of every crate of its workspace, so
        // `cargo fetch --locked` fails on a lock file the release leaves at the old version.
        // This checks that release-please is told to raise each one; it does not run
        // release-please.
        let locks: std::collections::BTreeSet<&str> = extra_files
            .iter()
            .filter(|file| {
                file["type"] == "toml" && file["jsonpath"] == "$.package[?(!@.source)].version"
            })
            .map(|file| file["path"].as_str().expect("a path"))
            .collect();
        assert_eq!(
            locks,
            found.iter().map(String::as_str).collect(),
            "release-please-config.json must raise the crates of every Cargo.lock"
        );

        let manifest: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(repository.join(".release-please-manifest.json"))
                .expect("the release-please manifest"),
        )
        .expect("JSON");
        assert_eq!(manifest["."], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn lists_both_digests_of_each_file_in_the_order_of_the_names() {
        let lines = checksum_lines(&[
            ("b.tar.gz".to_owned(), b"abc".to_vec()),
            ("a.json".to_owned(), Vec::new()),
        ]);
        // The digests of "" and "abc" in FIPS 180-4 and FIPS 202.
        assert_eq!(
            lines,
            "SHA256 (a.json) = e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\n\
             SHA3-256 (a.json) = a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a\n\
             SHA256 (b.tar.gz) = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n\
             SHA3-256 (b.tar.gz) = 3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532\n"
        );
    }
}
