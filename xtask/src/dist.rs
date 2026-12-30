//! Builds the release archives of the `seizurecheck` program for one target.
//!
//! `cargo xtask dist --target <target>` is the one command that makes a release archive, on a
//! maintainer's machine and in the release workflow alike. It fetches the FFmpeg build the
//! target links, refuses a build whose configure flags enable GPL or non-free parts, builds the
//! program in the release profile and packs it with the files the licences and the project's
//! records require. The archive's bytes depend only on the files it holds and the commit time;
//! `docs/releasing.md` says on which platforms a rebuild was found to give the same program. The
//! reasons are in `docs/adr/0135-release-archives-are-built-by-an-xtask-not-by-dist.md` and
//! `docs/adr/0136-five-release-archives-with-musl-linux-and-a-static-windows-runtime.md`.
//! ADR 0379 adds a ZIP of the Windows archive for package managers.

mod windows_zip;

use std::env;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::Compression;
use flate2::write::GzEncoder;
use tar::{EntryType, Header};

use crate::ffmpeg::{self, Pin, cannot};

/// One platform a release has an archive for.
#[derive(Debug, PartialEq, Eq)]
pub struct ReleaseTarget {
    /// The Rust target the program is built for, which also names the archive.
    pub rust: &'static str,
    /// The archive of the FFmpeg build in [`ffmpeg::PIN_FILE`] that the program links.
    pub ffmpeg: &'static str,
    /// Flags for rustc on top of the ones every target gets.
    pub rustflags: &'static [&'static str],
}

/// Every platform a release has an archive for. `.github/workflows/release.yml` builds each on a
/// machine of its own, and a test below keeps its list equal to this one. `published-release.yml`
/// needs a runner for each too.
pub const TARGETS: [ReleaseTarget; 5] = [
    // musl, so that one file runs on any Linux distribution.
    ReleaseTarget {
        rust: "x86_64-unknown-linux-musl",
        ffmpeg: "x86_64-unknown-linux-musl",
        rustflags: &[],
    },
    ReleaseTarget {
        rust: "aarch64-unknown-linux-musl",
        ffmpeg: "aarch64-unknown-linux-musl",
        // On a Neoverse N2 the plain code of SHA3-256 is almost twice as fast as the instructions the
        // `keccak` crate would choose: docs/adr/0504-the-linux-arm64-program-computes-sha3-256-without-the-sha-3-instructions.md.
        rustflags: &["--cfg", "keccak_backend=\"soft\""],
    },
    ReleaseTarget {
        rust: "aarch64-apple-darwin",
        ffmpeg: "aarch64-apple-darwin",
        rustflags: &[],
    },
    ReleaseTarget {
        rust: "x86_64-apple-darwin",
        ffmpeg: "x86_64-apple-darwin",
        rustflags: &[],
    },
    // The static C runtime, so that the program needs no Visual C++ runtime installed. The
    // FFmpeg build has to be compiled for the same runtime.
    ReleaseTarget {
        rust: "x86_64-pc-windows-msvc",
        ffmpeg: "x86_64-pc-windows-msvc-crt-static",
        // Request deterministic MSVC output: docs/adr/0254-windows-release-linking-requests-reproducible-output.md.
        rustflags: &["-C", "target-feature=+crt-static", "-C", "link-arg=/Brepro"],
    },
];

/// The package and the program a release ships.
pub const PACKAGE: &str = "seizurecheck-cli";
pub const PROGRAM: &str = "seizurecheck";

/// The files of the repository that every archive carries, with their name in the archive.
const REPOSITORY_FILES: [(&str, &str); 3] = [
    ("LICENSE", "LICENSE"),
    ("NOTICE", "NOTICE"),
    ("release/THIRD-PARTY.txt", "THIRD-PARTY.txt"),
];

/// The README of every archive in the repository, with placeholders that `cargo xtask dist`
/// fills in.
const README_TEMPLATE: &str = "release/README.txt";
/// The name of the README in an archive.
const README_NAME: &str = "README.txt";
/// Where the README names the tag the program was built from.
const TAG_PLACEHOLDER: &str = "{tag}";
/// Where the README names the page with the source archives and the patches of the FFmpeg build.
const SOURCES_PLACEHOLDER: &str = "{ffmpeg-sources}";

/// Where an archive is written unless `--out` names another directory, from the repository
/// root.
pub const OUT_DIRECTORY: &str = "dist";

/// The file of an FFmpeg build that states its version, sources, licence and build commands.
const BUILD_INFO: &str = "BUILD-INFO";
/// The directory of an FFmpeg build with the licence texts of FFmpeg, dav1d and zlib.
const LICENCES: &str = "licenses";
/// The directory of an FFmpeg build with the patches it applied to FFmpeg's source and the steps
/// to apply them.
const PATCHES: &str = "patches";
/// The files in [`LICENCES`] that the FFmpeg build writes with the notices that the licence texts
/// beside them do not hold, and what each holds: the notices of the FFmpeg files under licences
/// other than the LGPL with the Independent JPEG Group credit, and the copyright lines and ISC
/// notices of dav1d's files.
const NOTICES: [(&str, &str); 2] = [
    (
        "FFmpeg-NOTICES.txt",
        "the notices of the FFmpeg files under other licences",
    ),
    ("dav1d-NOTICES.txt", "the notices of dav1d's files"),
];
/// musl's copyright and licence in the repository: the `COPYRIGHT` of the musl that Rust's
/// `*-linux-musl` targets bundle. Without it the Linux archives would hold musl's code without the
/// notice its MIT licence asks for
/// (docs/adr/0344-the-linux-archives-carry-a-copy-of-musls-notice-from-the-repository.md).
const MUSL_NOTICE_SOURCE: &str = "release/musl-COPYRIGHT";
/// Its name in the archive of a program that links musl statically.
const MUSL_NOTICE_NAME: &str = "musl-COPYRIGHT";
/// Where the archive puts [`BUILD_INFO`], [`LICENCES`] and [`PATCHES`] of the FFmpeg build.
const FFMPEG_IN_ARCHIVE: &str = "ffmpeg";

/// The licence an FFmpeg build must state in its build information. A decode-only build without
/// GPL or non-free parts is under this licence, see
/// `docs/adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md`.
const FFMPEG_LICENCE: &str = "LGPL version 2.1 or later";

/// Configure switches that must not appear in the FFmpeg build. `--enable-gpl` puts FFmpeg, and
/// the program linking it, under the GPL. `--enable-nonfree` makes the build impossible to
/// redistribute. `--enable-version3` moves the licence to version 3, which the licence texts in
/// the archive do not cover.
const FORBIDDEN_SWITCHES: [&str; 3] = ["--enable-gpl", "--enable-nonfree", "--enable-version3"];

/// What an archive holds, each file with its name in the archive and whether it is a program.
#[derive(Debug, PartialEq, Eq)]
pub struct Contents {
    /// The name of the archive's top directory, which is also the archive's name without
    /// `.tar.gz`.
    pub top: String,
    pub files: Vec<ArchiveFile>,
}

/// One file of an archive.
#[derive(Debug, PartialEq, Eq)]
pub struct ArchiveFile {
    /// The path below the top directory, with `/` between the parts.
    pub name: String,
    pub source: Source,
    pub executable: bool,
}

/// Where the bytes of a file of an archive come from.
#[derive(Debug, PartialEq, Eq)]
pub enum Source {
    /// A file on disk, read when the archive is written.
    File(PathBuf),
    /// Text that `cargo xtask dist` wrote.
    Text(String),
}

/// The release target called `rust`.
pub fn target(rust: &str) -> Result<&'static ReleaseTarget, String> {
    TARGETS
        .iter()
        .find(|target| target.rust == rust)
        .ok_or_else(|| {
            let known: Vec<&str> = TARGETS.iter().map(|target| target.rust).collect();
            format!(
                "{rust} is not a release target. Release targets: {}",
                known.join(", ")
            )
        })
}

/// The file name of the archive whose top directory is `top`.
pub fn archive_name(top: &str) -> String {
    format!("{top}.tar.gz")
}

/// The top directory of the archive of `version` for the Rust target `rust`, which is also the
/// archive's name without `.tar.gz`. The install scripts in `release/` build the same name.
pub fn top_directory(version: &str, rust: &str) -> String {
    format!("{PROGRAM}-{version}-{rust}")
}

/// The file name of the program for a name that contains its Rust target, such as the target
/// itself or the name of its archive.
pub fn program_file(rust: &str) -> String {
    if rust.contains("-windows-") {
        format!("{PROGRAM}.exe")
    } else {
        PROGRAM.to_owned()
    }
}

/// Refuses an FFmpeg build whose build information does not state the LGPL, or whose configure
/// command enables GPL or non-free parts.
pub fn check_ffmpeg_licence(build_info: &str) -> Result<(), String> {
    let licence = build_info
        .lines()
        .find_map(|line| line.strip_prefix("FFmpeg licence:"))
        .map(str::trim)
        .ok_or_else(|| format!("{BUILD_INFO} has no line \"FFmpeg licence:\""))?;
    if licence != FFMPEG_LICENCE {
        return Err(format!(
            "{BUILD_INFO} states the FFmpeg licence {licence:?}, and a release needs {FFMPEG_LICENCE:?}"
        ));
    }
    let configure = configure_command(build_info)?;
    let forbidden: Vec<&str> = configure
        .split_whitespace()
        .filter(|switch| FORBIDDEN_SWITCHES.contains(switch))
        .collect();
    if forbidden.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the FFmpeg build was configured with {}, which a release must not ship: see docs/adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md",
            forbidden.join(" ")
        ))
    }
}

/// The FFmpeg configure command of the build information: the first line after `[ffmpeg]` that
/// calls `./configure`.
fn configure_command(build_info: &str) -> Result<&str, String> {
    build_info
        .lines()
        .skip_while(|line| line.trim() != "[ffmpeg]")
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .find(|line| line.contains("./configure"))
        .ok_or_else(|| format!("{BUILD_INFO} has no FFmpeg configure command under [ffmpeg]"))
}

/// The README of an archive: `template` with the tag of `version` and the page `ffmpeg_sources`
/// filled in. Each placeholder has to be there, so that an edit of the template cannot drop
/// where the source is.
fn readme(template: &str, version: &str, ffmpeg_sources: &str) -> Result<String, String> {
    for placeholder in [TAG_PLACEHOLDER, SOURCES_PLACEHOLDER] {
        if !template.contains(placeholder) {
            return Err(format!(
                "{README_TEMPLATE} lacks the placeholder {placeholder}"
            ));
        }
    }
    Ok(template
        .replace(TAG_PLACEHOLDER, &release_tag(version))
        .replace(SOURCES_PLACEHOLDER, ffmpeg_sources))
}

/// The names of the files in `directory`, sorted. A directory without files is an error, since
/// each directory of an FFmpeg build that an archive copies has to hold something.
fn file_names(directory: &Path) -> Result<Vec<String>, String> {
    // A link, to a directory or a file, may lead outside the FFmpeg build.
    let is_directory = fs::symlink_metadata(directory)
        .map_err(|error| cannot("read", directory, &error))?
        .is_dir();
    if !is_directory {
        return Err(format!("{} is not a directory", directory.display()));
    }
    let mut names: Vec<String> = fs::read_dir(directory)
        .map_err(|error| cannot("read", directory, &error))?
        .map(|entry| {
            entry
                .map_err(|error| cannot("read", directory, &error))
                .and_then(|entry| {
                    let is_file = entry
                        .file_type()
                        .map_err(|error| cannot("read", &entry.path(), &error))?
                        .is_file();
                    if !is_file {
                        return Err(format!("{} is not a file", entry.path().display()));
                    }
                    entry.file_name().into_string().map_err(|name| {
                        format!(
                            "{} has a file name that is not UTF-8: {}",
                            directory.display(),
                            name.display()
                        )
                    })
                })
        })
        .collect::<Result<_, _>>()?;
    if names.is_empty() {
        return Err(format!("{} holds no file", directory.display()));
    }
    names.sort();
    Ok(names)
}

/// The files of the archive of `version` for `target`, from the repository, the built program
/// and the unpacked FFmpeg build, whose source archives and patches are on the page
/// `ffmpeg_sources`.
pub fn contents(
    repository: &Path,
    target: &ReleaseTarget,
    version: &str,
    program: &Path,
    ffmpeg_directory: &Path,
    ffmpeg_sources: &str,
) -> Result<Contents, String> {
    let mut files = vec![ArchiveFile {
        name: program_file(target.rust),
        source: Source::File(program.to_owned()),
        executable: true,
    }];
    for (path, name) in REPOSITORY_FILES {
        files.push(ArchiveFile {
            name: name.to_owned(),
            source: Source::File(repository.join(path)),
            executable: false,
        });
    }
    let template_path = repository.join(README_TEMPLATE);
    let template = fs::read_to_string(&template_path)
        .map_err(|error| cannot("read", &template_path, &error))?;
    files.push(ArchiveFile {
        name: README_NAME.to_owned(),
        source: Source::Text(readme(&template, version, ffmpeg_sources)?),
        executable: false,
    });
    files.push(ArchiveFile {
        name: format!("{FFMPEG_IN_ARCHIVE}/{BUILD_INFO}"),
        source: Source::File(ffmpeg_directory.join(BUILD_INFO)),
        executable: false,
    });
    if target.rust.ends_with("-linux-musl") {
        files.push(ArchiveFile {
            name: MUSL_NOTICE_NAME.to_owned(),
            source: Source::File(repository.join(MUSL_NOTICE_SOURCE)),
            executable: false,
        });
    }
    for directory in [LICENCES, PATCHES] {
        let path = ffmpeg_directory.join(directory);
        let names = file_names(&path)?;
        if directory == LICENCES {
            for (file_name, description) in NOTICES {
                if !names.iter().any(|name| name == file_name) {
                    return Err(format!(
                        "{} lacks {file_name}, {description}",
                        path.display()
                    ));
                }
            }
        }
        for name in names {
            files.push(ArchiveFile {
                name: format!("{FFMPEG_IN_ARCHIVE}/{directory}/{name}"),
                source: Source::File(path.join(&name)),
                executable: false,
            });
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Contents {
        top: top_directory(version, target.rust),
        files,
    })
}

/// The directories below the top directory that the files need, each once and in order.
fn directories(contents: &Contents) -> Vec<String> {
    let mut directories: Vec<String> = contents
        .files
        .iter()
        .flat_map(|file| {
            let parts: Vec<&str> = file.name.split('/').collect();
            (1..parts.len())
                .map(|end| parts[..end].join("/"))
                .collect::<Vec<_>>()
        })
        .collect();
    directories.sort();
    directories.dedup();
    directories
}

/// Writes `contents` as a gzip-compressed tar archive in which every entry has the same owner,
/// the same time `mtime` and a mode that depends only on whether it is a program, so that the
/// bytes depend on the contents alone.
pub fn write_archive(contents: &Contents, mtime: u64, to: &Path) -> Result<(), String> {
    let file = File::create(to).map_err(|error| cannot("create", to, &error))?;
    let mut builder = tar::Builder::new(GzEncoder::new(file, Compression::best()));
    let written = (|| -> io::Result<()> {
        let mut entry = |name: &str, kind: EntryType, mode: u32, data: &[u8]| {
            let mut header = Header::new_gnu();
            header.set_entry_type(kind);
            header.set_mode(mode);
            header.set_mtime(mtime);
            header.set_uid(0);
            header.set_gid(0);
            header.set_size(u64::try_from(data.len()).expect("a file fits in 64 bits"));
            header.set_cksum();
            builder.append_data(&mut header, name, data)
        };
        entry(
            &format!("{}/", contents.top),
            EntryType::Directory,
            0o755,
            &[],
        )?;
        for directory in directories(contents) {
            entry(
                &format!("{}/{directory}/", contents.top),
                EntryType::Directory,
                0o755,
                &[],
            )?;
        }
        for file in &contents.files {
            let data = match &file.source {
                Source::File(path) => fs::read(path)?,
                Source::Text(text) => text.as_bytes().to_vec(),
            };
            let mode = if file.executable { 0o755 } else { 0o644 };
            entry(
                &format!("{}/{}", contents.top, file.name),
                EntryType::Regular,
                mode,
                &data,
            )?;
        }
        builder.into_inner()?.finish()?.flush()
    })();
    written.map_err(|error| cannot("write", to, &error))
}

/// The time every entry of the archive gets: `SOURCE_DATE_EPOCH` when it is set, otherwise the
/// commit time of the checkout.
fn archive_time(repository: &Path) -> Result<u64, String> {
    if let Some(value) = env::var_os("SOURCE_DATE_EPOCH") {
        let text = value
            .into_string()
            .map_err(|value| format!("SOURCE_DATE_EPOCH is not text: {}", value.display()))?;
        return text
            .trim()
            .parse()
            .map_err(|_| format!("SOURCE_DATE_EPOCH is not a number of seconds: {text:?}"));
    }
    // safe.directory: a container that runs as another user than the owner of the checkout
    // would otherwise refuse to read it.
    let output = Command::new("git")
        .arg("-c")
        .arg(format!("safe.directory={}", repository.display()))
        .args(["log", "-1", "--format=%ct"])
        .current_dir(repository)
        .output()
        .map_err(|error| format!("cannot start git: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        return Err(format!(
            "git cannot read the commit time of the checkout ({}). Set SOURCE_DATE_EPOCH to it.",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    text.trim()
        .parse()
        .map_err(|_| format!("git gave {text:?} as the commit time"))
}

/// The directory Cargo builds into.
pub fn target_directory(repository: &Path) -> PathBuf {
    env::var_os("CARGO_TARGET_DIR").map_or_else(|| repository.join("target"), PathBuf::from)
}

/// The directory of Cargo's downloads, whose path a build writes into the program unless it is
/// remapped.
fn cargo_home() -> Option<PathBuf> {
    env::var_os("CARGO_HOME").map(PathBuf::from).or_else(|| {
        env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(|home| PathBuf::from(home).join(".cargo"))
    })
}

/// The variable that names the Git reference the HTML report links decision records at. The
/// report crate reads it when it is compiled, in `crates/seizurecheck-report/src/html/view.rs`; a
/// test below keeps the two names equal. Why a release links its tag:
/// `docs/adr/0161-a-release-links-the-decision-records-at-its-tag.md`.
const RECORDS_AT: &str = "SEIZURECHECK_RECORDS_AT";

/// The release tag of `version`, `v<version>`, as release-please names it
/// (`docs/adr/0137-release-please-opens-the-release-pull-request-and-starts-the-release-build.md`).
fn release_tag(version: &str) -> String {
    format!("v{version}")
}

/// The flags rustc gets for `target`. The two path remappings keep the paths of the checkout
/// and of Cargo's downloads out of the program, so that its bytes do not depend on where it was
/// built.
fn rustflags(repository: &Path, target: &ReleaseTarget) -> Vec<String> {
    let mut flags = vec![format!(
        "--remap-path-prefix={}=/seizurecheck",
        repository.display()
    )];
    if let Some(home) = cargo_home() {
        flags.push(format!("--remap-path-prefix={}=/cargo", home.display()));
    }
    flags.extend(target.rustflags.iter().map(|&flag| flag.to_owned()));
    flags
}

/// Cargo gives the encoded environment variable precedence, even when it is empty.
fn inherited_rustflags(encoded: Option<&str>, plain: Option<&str>) -> String {
    encoded.map_or_else(
        || {
            plain
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join("\x1f")
        },
        str::to_owned,
    )
}

/// The Cargo command used to build the program that goes into a release archive.
fn build_command(
    repository: &Path,
    target: &ReleaseTarget,
    libraries: &Path,
    inherited_flags: &str,
) -> Command {
    let release_flags = rustflags(repository, target).join("\x1f");
    let flags = if inherited_flags.is_empty() {
        release_flags
    } else {
        format!("{inherited_flags}\x1f{release_flags}")
    };
    let mut command = ffmpeg::cargo();
    command
        .args(["build", "--locked", "--release", "--package", PACKAGE])
        .args(["--target", target.rust])
        .env(ffmpeg::DIRECTORY_VARIABLE, libraries)
        .env(RECORDS_AT, release_tag(env!("CARGO_PKG_VERSION")))
        // The encoded form, separated by 0x1F, keeps a path with a space in one flag.
        .env("CARGO_ENCODED_RUSTFLAGS", flags)
        .current_dir(repository);
    command
}

fn write_archives(
    contents: &Contents,
    target: &ReleaseTarget,
    mtime: u64,
    out: &Path,
) -> Result<Vec<PathBuf>, String> {
    let path = out.join(archive_name(&contents.top));
    write_archive(contents, mtime, &path)?;
    if target.rust == "x86_64-pc-windows-msvc" {
        let zip = out.join(format!("{}.zip", contents.top));
        windows_zip::write(&path, &zip).map_err(|error| cannot("write", &zip, &error))?;
        Ok(vec![path, zip])
    } else {
        Ok(vec![path])
    }
}

/// Builds the release archives for `target` into `out` and returns their paths.
pub fn build(
    repository: &Path,
    target: &ReleaseTarget,
    out: &Path,
) -> Result<Vec<PathBuf>, String> {
    let pin = Pin::read(repository)?;
    let archive = pin
        .archive(target.ffmpeg)
        .map_err(|problem| format!("{}: {problem}", ffmpeg::PIN_FILE))?;

    // Beside the libraries of the machine, which the checks use, so the two never mix.
    let machine_libraries = env::var_os(ffmpeg::DIRECTORY_VARIABLE).map_or_else(
        || target_directory(repository).join("ffmpeg"),
        PathBuf::from,
    );
    let libraries = ffmpeg::beside(&machine_libraries, &format!("-{}", target.ffmpeg));
    if ffmpeg::fetch(&archive, &libraries)? == ffmpeg::Fetched::Unpacked {
        ffmpeg::forget_release_bindings(repository, target.rust)?;
    }
    let build_info_path = libraries.join(BUILD_INFO);
    let build_info = fs::read_to_string(&build_info_path)
        .map_err(|error| cannot("read", &build_info_path, &error))?;
    check_ffmpeg_licence(&build_info)?;

    let encoded = env::var("CARGO_ENCODED_RUSTFLAGS").ok();
    let plain = env::var("RUSTFLAGS").ok();
    ffmpeg::run(&mut build_command(
        repository,
        target,
        &libraries,
        &inherited_rustflags(encoded.as_deref(), plain.as_deref()),
    ))?;
    let program = target_directory(repository)
        .join(target.rust)
        .join("release")
        .join(program_file(target.rust));

    let contents = contents(
        repository,
        target,
        env!("CARGO_PKG_VERSION"),
        &program,
        &libraries,
        &pin.sources(),
    )?;
    fs::create_dir_all(out).map_err(|error| cannot("create", out, &error))?;
    write_archives(&contents, target, archive_time(repository)?, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caller_flags_follow_cargo_environment_precedence() {
        assert_eq!(inherited_rustflags(None, None), "");
        assert_eq!(
            inherited_rustflags(None, Some(" -D warnings\t-C opt-level=2 ")),
            "-D\x1fwarnings\x1f-C\x1fopt-level=2"
        );
        assert_eq!(inherited_rustflags(Some(""), Some("-D warnings")), "");
        assert_eq!(
            inherited_rustflags(Some("-Lnative=library path\x1f-Dwarnings"), Some("ignored")),
            "-Lnative=library path\x1f-Dwarnings"
        );
    }

    #[test]
    fn release_command_retains_caller_flags_before_release_settings() {
        for target in &TARGETS {
            let command = build_command(
                Path::new("checkout"),
                target,
                Path::new("ffmpeg"),
                "-D\x1fwarnings\x1f-Lnative=caller library path",
            );
            let encoded = command
                .get_envs()
                .find(|(name, _)| *name == "CARGO_ENCODED_RUSTFLAGS")
                .and_then(|(_, value)| value)
                .and_then(|value| value.to_str())
                .expect("the command sets encoded Rust flags");
            assert!(encoded.starts_with("-D\x1fwarnings\x1f-Lnative=caller library path\x1f--remap-path-prefix=checkout=/seizurecheck"));
            assert_eq!(
                encoded.contains("link-arg=/Brepro"),
                target.rust == "x86_64-pc-windows-msvc"
            );
            assert_eq!(
                encoded.contains("--cfg\x1fkeccak_backend=\"soft\""),
                target.rust == "aarch64-unknown-linux-musl"
            );
        }
    }

    /// Somebody who builds a release again with another FFmpeg sets the flags by hand. The guide has one
    /// recipe for every target and one more for Linux.
    #[test]
    fn the_release_guide_names_every_flag_of_a_target() {
        let guide = fs::read_to_string(crate::repository().join("docs/releasing.md"))
            .expect("the release guide exists");
        for target in &TARGETS {
            let recipes = if target.rust.contains("linux") { 2 } else { 1 };
            for flag in target.rustflags.iter().filter(|&&flag| flag != "-C") {
                assert!(
                    guide.matches(flag).count() >= recipes,
                    "{}: {flag}",
                    target.rust
                );
            }
        }
    }

    #[test]
    fn windows_release_command_requests_deterministic_linking_and_static_crt() {
        let command = build_command(
            Path::new("checkout with spaces"),
            target("x86_64-pc-windows-msvc").expect("a release target"),
            Path::new("ffmpeg static"),
            "",
        );
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [
                "build",
                "--locked",
                "--release",
                "--package",
                "seizurecheck-cli",
                "--target",
                "x86_64-pc-windows-msvc"
            ]
        );
        let encoded = command
            .get_envs()
            .find(|(name, _)| *name == "CARGO_ENCODED_RUSTFLAGS")
            .and_then(|(_, value)| value)
            .and_then(|value| value.to_str())
            .expect("the command sets encoded Rust flags");
        let flags: Vec<_> = encoded.split('\x1f').collect();
        assert!(flags.contains(&"--remap-path-prefix=checkout with spaces=/seizurecheck"));
        assert!(
            flags
                .windows(2)
                .any(|pair| pair == ["-C", "target-feature=+crt-static"])
        );
        assert!(
            flags
                .windows(2)
                .any(|pair| pair == ["-C", "link-arg=/Brepro"])
        );
    }

    #[test]
    fn a_release_links_the_records_at_its_tag_through_the_variable_the_report_reads() {
        assert_eq!(release_tag("1.2.3"), "v1.2.3");
        let view = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../crates/seizurecheck-report/src/html/view.rs"),
        )
        .expect("the report crate's view is readable");
        assert!(
            view.contains(&format!("option_env!(\"{RECORDS_AT}\")")),
            "the report crate no longer reads {RECORDS_AT}"
        );
        let config: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../release-please-config.json"),
            )
            .expect("the release-please config is readable"),
        )
        .expect("the release-please config is JSON");
        assert_eq!(
            config["include-component-in-tag"], false,
            "a tag is v<version>"
        );
        assert_ne!(config["include-v-in-tag"], false, "a tag is v<version>");
    }

    use std::collections::BTreeSet;
    use std::io::Read as _;

    use flate2::read::GzDecoder;
    use sha3::{Digest as _, Sha3_256};
    use yaml_rust2::{Yaml, YamlLoader};

    const BUILD_INFO_SAMPLE: &str = "Decode-only static FFmpeg libraries

target:           x86_64-unknown-linux-musl
FFmpeg licence:   LGPL version 2.1 or later

[dav1d]
meson setup build --enable-gpl-looking-but-not-ffmpeg

[ffmpeg]
PKG_CONFIG_LIBDIR=$WORK/deps/lib/pkgconfig ./configure --disable-programs --enable-static --enable-libdav1d
";

    use crate::repository;

    /// A directory of its own for one test, removed when the value is dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            let path =
                env::temp_dir().join(format!("seizurecheck-dist-{}-{test}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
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
    fn accepts_the_build_information_of_an_lgpl_build() {
        assert_eq!(check_ffmpeg_licence(BUILD_INFO_SAMPLE), Ok(()));
    }

    #[test]
    fn refuses_a_build_configured_with_a_gpl_or_non_free_switch() {
        for switch in ["--enable-gpl", "--enable-nonfree", "--enable-version3"] {
            let text =
                BUILD_INFO_SAMPLE.replace("--enable-static", &format!("--enable-static {switch}"));
            let problem = check_ffmpeg_licence(&text).expect_err("a forbidden switch");
            assert!(problem.contains(switch), "{problem}");
        }
    }

    #[test]
    fn reads_the_switches_of_the_ffmpeg_command_only() {
        // `--enable-gpl-looking-but-not-ffmpeg` in the dav1d section is not an FFmpeg switch,
        // and a switch is compared whole.
        let text = BUILD_INFO_SAMPLE.replace("--enable-static", "--enable-gpl-ish");
        assert_eq!(check_ffmpeg_licence(&text), Ok(()));
    }

    #[test]
    fn refuses_build_information_without_licence_or_configure_command() {
        let without_licence = BUILD_INFO_SAMPLE.replace("FFmpeg licence:", "Licence:");
        assert!(check_ffmpeg_licence(&without_licence).is_err());
        let gpl = BUILD_INFO_SAMPLE.replace(FFMPEG_LICENCE, "GPL version 2 or later");
        assert!(
            check_ffmpeg_licence(&gpl)
                .expect_err("a GPL build")
                .contains("GPL version 2 or later")
        );
        let without_command = BUILD_INFO_SAMPLE.replace("./configure", "./build");
        assert!(
            check_ffmpeg_licence(&without_command)
                .expect_err("no configure command")
                .contains("no FFmpeg configure command")
        );
    }

    #[test]
    fn the_pin_file_has_the_ffmpeg_archive_of_every_release_target() {
        let text =
            fs::read_to_string(repository().join(ffmpeg::PIN_FILE)).expect("the pin file exists");
        let pin = Pin::parse(&text).expect("the pin file is valid");
        for target in &TARGETS {
            assert!(pin.archive(target.ffmpeg).is_ok(), "{}", target.ffmpeg);
        }
    }

    #[test]
    fn the_release_workflow_builds_every_release_target_and_no_other() {
        let path = repository().join(".github/workflows/release.yml");
        let text = fs::read_to_string(&path).expect("the release workflow exists");
        let workflow = &YamlLoader::load_from_str(&text).expect("the workflow is YAML")[0];
        let include = workflow["jobs"]["build"]["strategy"]["matrix"]["include"]
            .as_vec()
            .expect("the build job has a matrix with `include`");
        let built: BTreeSet<&str> = include
            .iter()
            .map(|entry| entry["target"].as_str().expect("each entry names a target"))
            .collect();
        let released: BTreeSet<&str> = TARGETS.iter().map(|target| target.rust).collect();
        assert_eq!(built, released);
        assert!(
            include
                .iter()
                .all(|entry| entry["runner"] != Yaml::BadValue)
        );
    }

    #[test]
    fn the_third_party_list_covers_every_release_target_and_no_other() {
        let path = repository().join("release/about.toml");
        let text = fs::read_to_string(&path).expect("the cargo-about settings exist");
        let settings: toml::Table = text.parse().expect("the settings are TOML");
        let listed: BTreeSet<&str> = settings["targets"]
            .as_array()
            .expect("the settings list `targets`")
            .iter()
            .map(|target| target.as_str().expect("each target is a string"))
            .collect();
        let released: BTreeSet<&str> = TARGETS.iter().map(|target| target.rust).collect();
        assert_eq!(listed, released);
    }

    /// cargo-about writes such a template when it finds no licence file that it knows.
    #[test]
    fn the_third_party_list_has_no_licence_without_its_copyright_holders() {
        let path = repository().join("release/THIRD-PARTY.txt");
        let text = fs::read_to_string(&path).expect("the licence list exists");
        let blank: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("<year>") || line.contains("<copyright holders>"))
            .collect();
        assert!(blank.is_empty(), "{blank:?}");
    }

    #[test]
    fn names_a_release_target_or_lists_them() {
        assert_eq!(
            target("x86_64-pc-windows-msvc").map(|t| t.ffmpeg),
            Ok("x86_64-pc-windows-msvc-crt-static")
        );
        assert!(
            target("x86_64-unknown-linux-gnu")
                .expect_err("not a release target")
                .contains("x86_64-unknown-linux-musl")
        );
    }

    const SOURCES_SAMPLE: &str = "https://example.org/ffmpeg/releases/v9.9.9-1";

    /// An unpacked FFmpeg build with one file in each directory an archive copies.
    fn sample_ffmpeg(scratch: &Scratch) -> PathBuf {
        let ffmpeg_directory = scratch.0.join("ffmpeg");
        fs::create_dir_all(ffmpeg_directory.join(LICENCES)).expect("a directory");
        fs::create_dir_all(ffmpeg_directory.join(PATCHES)).expect("a directory");
        fs::write(ffmpeg_directory.join(BUILD_INFO), BUILD_INFO_SAMPLE).expect("a file");
        fs::write(ffmpeg_directory.join(LICENCES).join("zlib-LICENSE"), "zlib").expect("a file");
        for (name, text) in [
            ("FFmpeg-NOTICES.txt", "FFmpeg's notices"),
            ("dav1d-NOTICES.txt", "dav1d's notices"),
        ] {
            fs::write(ffmpeg_directory.join(LICENCES).join(name), text).expect("a file");
        }
        fs::write(
            ffmpeg_directory.join(LICENCES).join("FFmpeg-LICENSE.md"),
            "ffmpeg",
        )
        .expect("a file");
        fs::write(ffmpeg_directory.join(PATCHES).join("series"), "series").expect("a file");
        fs::write(
            ffmpeg_directory.join(PATCHES).join("0001-a-change.patch"),
            "patch",
        )
        .expect("a file");
        ffmpeg_directory
    }

    fn sample_contents(scratch: &Scratch) -> Contents {
        let ffmpeg_directory = sample_ffmpeg(scratch);
        let program = scratch.0.join("seizurecheck.exe");
        fs::write(&program, "program").expect("a file");
        let windows = target("x86_64-pc-windows-msvc").expect("a release target");
        contents(
            repository(),
            windows,
            "1.2.3",
            &program,
            &ffmpeg_directory,
            SOURCES_SAMPLE,
        )
        .expect("the contents can be listed")
    }

    #[test]
    fn an_archive_holds_the_program_the_licences_and_the_build_information() {
        let scratch = Scratch::new("contents");
        let contents = sample_contents(&scratch);
        assert_eq!(contents.top, "seizurecheck-1.2.3-x86_64-pc-windows-msvc");
        let names: Vec<(&str, bool)> = contents
            .files
            .iter()
            .map(|file| (file.name.as_str(), file.executable))
            .collect();
        assert_eq!(
            names,
            [
                ("LICENSE", false),
                ("NOTICE", false),
                ("README.txt", false),
                ("THIRD-PARTY.txt", false),
                ("ffmpeg/BUILD-INFO", false),
                ("ffmpeg/licenses/FFmpeg-LICENSE.md", false),
                ("ffmpeg/licenses/FFmpeg-NOTICES.txt", false),
                ("ffmpeg/licenses/dav1d-NOTICES.txt", false),
                ("ffmpeg/licenses/zlib-LICENSE", false),
                ("ffmpeg/patches/0001-a-change.patch", false),
                ("ffmpeg/patches/series", false),
                ("seizurecheck.exe", true),
            ]
        );
        for (name, text) in [
            ("ffmpeg/licenses/FFmpeg-NOTICES.txt", "FFmpeg's notices"),
            ("ffmpeg/licenses/dav1d-NOTICES.txt", "dav1d's notices"),
        ] {
            let file = contents
                .files
                .iter()
                .find(|file| file.name == name)
                .expect("the notices are in the archive");
            let Source::File(path) = &file.source else {
                panic!("the notices are copied from the FFmpeg build");
            };
            assert_eq!(
                fs::read_to_string(path).expect("the notices"),
                text,
                "{name}"
            );
        }
    }

    #[test]
    fn every_archive_holds_the_notices_and_each_musl_archive_musls_notice() {
        let scratch = Scratch::new("musl");
        let ffmpeg_directory = sample_ffmpeg(&scratch);
        let program = scratch.0.join("seizurecheck");
        fs::write(&program, "program").expect("a file");
        for release in &TARGETS {
            let listed = contents(
                repository(),
                release,
                "1.2.3",
                &program,
                &ffmpeg_directory,
                SOURCES_SAMPLE,
            )
            .expect("the contents can be listed");
            let archive = scratch.0.join(format!("{}.tar.gz", release.rust));
            write_archive(&listed, 1_700_000_000, &archive).expect("an archive");
            let found = entries(&archive);
            let data = |name: &str| {
                let name = format!("seizurecheck-1.2.3-{}/{name}", release.rust);
                found
                    .iter()
                    .find(|(entry, ..)| *entry == name)
                    .map(|(_, mode, _, data)| (*mode, data.clone()))
            };
            for (name, text) in [
                ("ffmpeg/licenses/FFmpeg-NOTICES.txt", "FFmpeg's notices"),
                ("ffmpeg/licenses/dav1d-NOTICES.txt", "dav1d's notices"),
            ] {
                assert_eq!(
                    data(name),
                    Some((0o644, text.as_bytes().to_vec())),
                    "{} {name}",
                    release.rust
                );
            }
            let musl = data("musl-COPYRIGHT");
            let expected = matches!(
                release.rust,
                "x86_64-unknown-linux-musl" | "aarch64-unknown-linux-musl"
            );
            assert_eq!(musl.is_some(), expected, "{}", release.rust);
            if let Some((mode, text)) = musl {
                assert_eq!(mode, 0o644);
                // The SHA3-256 of `COPYRIGHT` in musl's release archive `musl-1.2.5.tar.gz`.
                assert_eq!(
                    crate::ffmpeg::hex(&Sha3_256::digest(&text)),
                    "63650b8687f8856e9694c497a82ea7a7b6e925c177d1f8d516a46c27b8534c92"
                );
            }
        }
    }

    #[test]
    fn refuses_an_ffmpeg_build_without_the_notices_of_its_files() {
        for (name, what) in [
            (
                "FFmpeg-NOTICES.txt",
                "the notices of the FFmpeg files under other licences",
            ),
            ("dav1d-NOTICES.txt", "the notices of dav1d's files"),
        ] {
            let scratch = Scratch::new(&format!("without-{name}"));
            let ffmpeg_directory = sample_ffmpeg(&scratch);
            fs::remove_file(ffmpeg_directory.join(LICENCES).join(name)).expect("a removal");
            assert_eq!(
                contents(
                    repository(),
                    &TARGETS[0],
                    "1.2.3",
                    &scratch.0.join("program"),
                    &ffmpeg_directory,
                    SOURCES_SAMPLE,
                ),
                Err(format!(
                    "{} lacks {name}, {what}",
                    ffmpeg_directory.join(LICENCES).display()
                ))
            );
        }
    }

    #[test]
    fn the_readme_of_an_archive_names_its_tag_and_the_ffmpeg_sources() {
        let scratch = Scratch::new("readme");
        let contents = sample_contents(&scratch);
        let readme = contents
            .files
            .iter()
            .find(|file| file.name == "README.txt")
            .expect("a README");
        let Source::Text(text) = &readme.source else {
            panic!("the README is written by dist, not copied");
        };
        assert!(text.contains(&format!("\n  {SOURCES_SAMPLE}\n")), "{text}");
        assert!(
            text.contains(
                "https://github.com/martinfrancois/seizurecheck/blob/v1.2.3/docs/releasing.md#build-with-a-changed-ffmpeg"
            ),
            "{text}"
        );
        assert!(text.contains("build seizurecheck v1.2.3 from"), "{text}");
        for guide in [
            "https://github.com/martinfrancois/seizurecheck/blob/v1.2.3/docs/reading-the-output.md",
            "https://github.com/martinfrancois/seizurecheck/blob/v1.2.3/docs/what-a-pass-does-not-cover.md",
        ] {
            assert!(text.lines().any(|line| line.trim() == guide), "{text}");
        }
        assert!(!text.contains(TAG_PLACEHOLDER) && !text.contains(SOURCES_PLACEHOLDER));
    }

    #[test]
    fn refuses_a_readme_without_either_placeholder() {
        let both = format!("{TAG_PLACEHOLDER} {SOURCES_PLACEHOLDER}");
        assert_eq!(
            readme(&both, "1.2.3", "https://s"),
            Ok("v1.2.3 https://s".to_owned())
        );
        assert_eq!(
            readme("{ffmpeg-sources}", "1.2.3", "https://s"),
            Err("release/README.txt lacks the placeholder {tag}".to_owned())
        );
        assert_eq!(
            readme("{tag}", "1.2.3", "https://s"),
            Err("release/README.txt lacks the placeholder {ffmpeg-sources}".to_owned())
        );
    }

    #[test]
    fn refuses_an_ffmpeg_build_without_patches_or_licences() {
        for directory in [PATCHES, LICENCES] {
            let scratch = Scratch::new(&format!("without-{directory}"));
            let ffmpeg_directory = sample_ffmpeg(&scratch);
            for entry in fs::read_dir(ffmpeg_directory.join(directory)).expect("the directory") {
                fs::remove_file(entry.expect("an entry").path()).expect("a removal");
            }
            let refusal = || {
                contents(
                    repository(),
                    &TARGETS[0],
                    "1.2.3",
                    &scratch.0.join("program"),
                    &ffmpeg_directory,
                    SOURCES_SAMPLE,
                )
                .expect_err("no file to copy")
            };
            let empty = ffmpeg_directory.join(directory);
            fs::create_dir(empty.join("inner")).expect("a directory");
            assert_eq!(
                refusal(),
                format!("{} is not a file", empty.join("inner").display())
            );
            fs::remove_dir(empty.join("inner")).expect("a removal");
            assert_eq!(refusal(), format!("{} holds no file", empty.display()));
            #[cfg(unix)]
            {
                use std::os::unix::fs::symlink;
                let outside = scratch.0.join("outside");
                fs::create_dir(&outside).expect("a directory");
                fs::write(outside.join("file"), "outside").expect("a file");
                symlink(outside.join("file"), empty.join("link")).expect("a link");
                assert_eq!(
                    refusal(),
                    format!("{} is not a file", empty.join("link").display())
                );
                fs::remove_file(empty.join("link")).expect("a removal");
                fs::remove_dir(&empty).expect("a removal");
                symlink(&outside, &empty).expect("a link");
                assert_eq!(refusal(), format!("{} is not a directory", empty.display()));
                fs::remove_file(&empty).expect("a removal");
            }
            #[cfg(not(unix))]
            fs::remove_dir(&empty).expect("a removal");
            let problem = refusal();
            assert!(
                problem.starts_with(&format!("cannot read {}:", empty.display())),
                "{problem}"
            );
        }
    }

    /// The sources page and the archives of the pin have to be of the same release of the same
    /// repository, so that the source an archive names is the source of the libraries it links.
    #[test]
    fn the_pinned_ffmpeg_sources_page_is_the_release_page_of_the_pin() {
        let text =
            fs::read_to_string(repository().join(ffmpeg::PIN_FILE)).expect("the pin file exists");
        let pin: toml::Table = toml::from_str(&text).expect("the pin file is TOML");
        assert_eq!(
            (pin["url"].as_str(), pin["sources"].as_str()),
            (
                Some(
                    "https://github.com/martinfrancois/ffmpeg-decode-static/releases/download/{release}/ffmpeg-decode-static-{target}.tar.xz"
                ),
                Some(
                    "https://github.com/martinfrancois/ffmpeg-decode-static/releases/tag/{release}"
                ),
            )
        );
    }

    /// The pages that link the pinned FFmpeg build. A link to another release would offer the source
    /// of a build the programs don't contain.
    #[test]
    fn the_pages_link_the_ffmpeg_build_of_the_pin() {
        let read = |path: &str| {
            fs::read_to_string(repository().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
        };
        let pin: toml::Table = toml::from_str(&read(ffmpeg::PIN_FILE)).expect("the pin is TOML");
        let release = pin["release"].as_str().expect("the pin names a release");
        for (page, link) in [
            ("README.md", "ffmpeg-decode-static/releases/tag/"),
            ("docs/what-it-reads.md", "ffmpeg-decode-static/tree/"),
        ] {
            let text = read(page);
            let linked: Vec<&str> = text
                .split(link)
                .skip(1)
                .filter_map(|rest| rest.split([')', '#']).next())
                .collect();
            assert_eq!(linked, [release], "the releases that {page} links");
        }
    }

    /// A link to one release would go on offering that release once a newer one is out.
    #[test]
    fn the_installation_guide_names_an_archive_for_every_release_target() {
        let read = |path: &str| {
            fs::read_to_string(repository().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
        };
        let releases = "github.com/martinfrancois/seizurecheck/releases/";
        for page in ["README.md", "docs/installation.md"] {
            let text = read(page);
            let linked: Vec<&str> = text.split(releases).skip(1).collect();
            assert!(!linked.is_empty(), "{page} links no release");
            for link in linked {
                assert!(link.starts_with("latest"), "{page} links {link:.40}");
            }
        }
        let guide = read("docs/installation.md");
        for target in &TARGETS {
            let mut archive = archive_name(&top_directory("<version>", target.rust));
            if target.rust.contains("windows") {
                archive = archive.replace(".tar.gz", ".zip");
            }
            assert!(guide.contains(&format!("`{archive}`")), "{archive}");
        }
    }

    fn entries(archive: &Path) -> Vec<(String, u32, u64, Vec<u8>)> {
        let mut reader =
            tar::Archive::new(GzDecoder::new(File::open(archive).expect("the archive")));
        reader
            .entries()
            .expect("entries")
            .map(|entry| {
                let mut entry = entry.expect("an entry");
                let header = entry.header();
                let name = entry.path().expect("a path").to_string_lossy().into_owned();
                let (mode, mtime) = (
                    header.mode().expect("a mode"),
                    header.mtime().expect("a time"),
                );
                let mut data = Vec::new();
                entry.read_to_end(&mut data).expect("the data");
                (name, mode, mtime, data)
            })
            .collect()
    }

    #[test]
    fn windows_also_has_a_zip_and_other_targets_keep_their_tar_archive() {
        let scratch = Scratch::new("release-formats");
        let mut contents = sample_contents(&scratch);
        for release in &TARGETS {
            contents.top = top_directory("1.2.3", release.rust);
            let paths = write_archives(&contents, release, 1_700_000_000, &scratch.0)
                .expect("the release archives");
            let mut expected = vec![scratch.0.join(format!("{}.tar.gz", contents.top))];
            if release.rust == "x86_64-pc-windows-msvc" {
                expected.push(scratch.0.join(format!("{}.zip", contents.top)));
            }
            assert_eq!(paths, expected);
            assert!(paths.iter().all(|path| path.is_file()));
        }
    }

    #[test]
    fn windows_zip_preserves_tar_entries_and_is_reproducible() {
        let scratch = Scratch::new("zip-entries");
        let contents = sample_contents(&scratch);
        let tar = scratch.0.join("windows.tar.gz");
        let first = scratch.0.join("first.zip");
        let second = scratch.0.join("second.zip");
        write_archive(&contents, 1_796_860_811, &tar).expect("the Windows tar archive");
        windows_zip::write(&tar, &first).expect("the first ZIP");
        windows_zip::write(&tar, &second).expect("the second ZIP");
        assert_eq!(
            fs::read(&first).expect("first ZIP"),
            fs::read(second).expect("second ZIP")
        );

        let mut zip =
            zip::ZipArchive::new(File::open(first).expect("the ZIP")).expect("ZIP directory");
        let expected = entries(&tar);
        assert_eq!(zip.len(), expected.len());
        for (index, (name, mode, _, data)) in expected.iter().enumerate() {
            let mut file = zip.by_index(index).expect("ZIP entry");
            assert_eq!(file.name().expect("ZIP path").as_ref(), name);
            assert_eq!(file.is_dir(), name.ends_with('/'));
            assert_eq!(file.unix_mode().expect("entry mode") & 0o777, *mode);
            assert_eq!(file.system(), zip::System::Unix);
            assert_eq!(
                file.last_modified().expect("ZIP timestamp").to_string(),
                "2026-12-10 00:00:10"
            );
            let mut actual = Vec::new();
            file.read_to_end(&mut actual).expect("ZIP payload");
            assert!(&actual == data, "payload differs for {name}");
        }
    }

    #[test]
    fn writes_the_same_bytes_from_the_same_contents() {
        let scratch = Scratch::new("bytes");
        let contents = sample_contents(&scratch);
        let first = scratch.0.join("first.tar.gz");
        let second = scratch.0.join("second.tar.gz");
        write_archive(&contents, 1_700_000_000, &first).expect("an archive");
        // Another modification time on disk must not reach the archive.
        fs::write(scratch.0.join("seizurecheck.exe"), "program").expect("a file");
        write_archive(&contents, 1_700_000_000, &second).expect("an archive");
        assert_eq!(fs::read(&first).ok(), fs::read(&second).ok());

        let found = entries(&first);
        let names: Vec<&str> = found.iter().map(|(name, ..)| name.as_str()).collect();
        assert_eq!(
            names[..5],
            [
                "seizurecheck-1.2.3-x86_64-pc-windows-msvc/",
                "seizurecheck-1.2.3-x86_64-pc-windows-msvc/ffmpeg/",
                "seizurecheck-1.2.3-x86_64-pc-windows-msvc/ffmpeg/licenses/",
                "seizurecheck-1.2.3-x86_64-pc-windows-msvc/ffmpeg/patches/",
                "seizurecheck-1.2.3-x86_64-pc-windows-msvc/LICENSE",
            ]
        );
        assert!(found.iter().all(|&(_, _, mtime, _)| mtime == 1_700_000_000));
        let program = found
            .iter()
            .find(|(name, ..)| name.ends_with("/seizurecheck.exe"))
            .expect("the program");
        assert_eq!(
            (program.1, program.3.as_slice()),
            (0o755, b"program".as_slice())
        );
        let licence = found
            .iter()
            .find(|(name, ..)| name.ends_with("/zlib-LICENSE"))
            .expect("a licence");
        assert_eq!(
            (licence.1, licence.3.as_slice()),
            (0o644, b"zlib".as_slice())
        );
        let readme = found
            .iter()
            .find(|(name, ..)| name.ends_with("/README.txt"))
            .expect("the README");
        let text = String::from_utf8(readme.3.clone()).expect("the README is UTF-8");
        assert_eq!(readme.1, 0o644);
        assert!(text.contains(SOURCES_SAMPLE), "{text}");
        let patches: Vec<(&str, u32, &[u8])> = found
            .iter()
            .filter(|(name, ..)| name.contains("/ffmpeg/patches/") && !name.ends_with('/'))
            .map(|(name, mode, _, data)| (name.as_str(), *mode, data.as_slice()))
            .collect();
        assert_eq!(
            patches,
            [
                (
                    "seizurecheck-1.2.3-x86_64-pc-windows-msvc/ffmpeg/patches/0001-a-change.patch",
                    0o644,
                    b"patch".as_slice()
                ),
                (
                    "seizurecheck-1.2.3-x86_64-pc-windows-msvc/ffmpeg/patches/series",
                    0o644,
                    b"series".as_slice()
                ),
            ]
        );
    }
}
