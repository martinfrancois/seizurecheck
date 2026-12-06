//! The tasks of a release: `dist`, `checksums`, `smoke-test` and `reference-results`.
//! `docs/releasing.md` says when each runs.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sha2::Sha256;
use sha3::{Digest, Sha3_256};

use crate::ffmpeg::{cannot, hex};
use crate::{EXIT_USAGE, dist, results, smoke};

/// The usage lines of the release tasks.
pub const USAGE: &str = "  dist --target TARGET [--out DIR]
                build the release archive for TARGET into DIR, by default dist/
  checksums DIR
                write DIR/checksums.txt with the SHA-256 and SHA3-256 of every other file in DIR
  smoke-test [--program PATH | --archive PATH]
                run seizurecheck on a generated video and compare the report with the pinned digest;
                without an option, build the program of the checks first
  reference-results [--previous FILE] OUT
                write the reference-set results of this version to OUT, with the changes since
                FILE, the results of the release before";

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
}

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
                let archive = dist::build(repository, dist::target(&target)?, &out)?;
                let digest = crate::ffmpeg::sha3_256_of(&archive)
                    .map_err(|error| cannot("read", &archive, &error))?;
                Ok(format!("{}: SHA3-256 {digest}", archive.display()))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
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
        assert!(parse("smoke-test", arguments("--archive")).is_err());
    }

    /// The manifests of the workspace, from the repository root: the root one and the members.
    fn manifests(repository: &Path) -> Vec<String> {
        let root: toml::Table = fs::read_to_string(repository.join("Cargo.toml"))
            .expect("the root manifest")
            .parse()
            .expect("TOML");
        let members = root["workspace"]["members"].as_array().expect("members");
        std::iter::once("Cargo.toml".to_owned())
            .chain(
                members.iter().map(|member| {
                    format!("{}/Cargo.toml", member.as_str().expect("a member path"))
                }),
            )
            .collect()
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
        let mut marked = std::collections::BTreeSet::new();
        for manifest in manifests(repository) {
            let text = fs::read_to_string(repository.join(&manifest)).expect("a manifest");
            for line in text.lines() {
                // The workspace version, and each requirement on another crate of the
                // workspace, must be raised with the release, or the build breaks.
                let versioned = (line.starts_with("version = ") && manifest == "Cargo.toml")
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
        assert!(extra_files.iter().any(|file| file["path"] == "Cargo.lock"));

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
