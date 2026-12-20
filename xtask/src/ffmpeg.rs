//! Fetches the FFmpeg libraries that `seizurecheck-decode` links.
//!
//! The libraries come from a release of a decode-only FFmpeg build, one archive per platform.
//! [`PIN_FILE`] names the release and the SHA3-256 digest of each archive. This task downloads
//! the archive for the machine it runs on, compares the digest and unpacks the archive into the
//! directory the build reads the libraries from. A directory that already holds the pinned
//! archive is left as it is, without any network access, so a second run works offline. The
//! reasons are in `docs/adr/0072-the-ffmpeg-archive-is-fetched-by-an-xtask-from-one-pin-file.md`.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;
use sha3::{Digest, Sha3_256};

/// The file that names the release and the digests, from the repository root.
pub const PIN_FILE: &str = "crates/seizurecheck-decode/ffmpeg-pin.toml";

/// The environment variable that names the directory of the libraries. The build of the FFmpeg
/// bindings reads the same variable, and `.cargo/config.toml` sets it for both.
pub const DIRECTORY_VARIABLE: &str = "FFMPEG_DIR";

/// The file in the directory that says which archive was unpacked there.
const STAMP_FILE: &str = ".seizurecheck-ffmpeg-pin";

/// What the stamp file holds while a download is under way.
const INCOMPLETE: &str = "incomplete\n";

/// What the download is called until it is unpacked.
const DOWNLOAD_FILE: &str = ".download.tar.xz";

/// The crate whose build output depends on the libraries. Cargo does not notice when they
/// change, so its output is removed after every fetch.
const BINDINGS_CRATE: &str = "ffmpeg-sys-next";

const FUZZ_WORKSPACE: &str = "crates/seizurecheck-decode/fuzz";

const RELEASE_PLACEHOLDER: &str = "{release}";
const TARGET_PLACEHOLDER: &str = "{target}";
const DIGEST_HEX_DIGITS: usize = 64;
const READ_BYTES: usize = 64 * 1024;

/// The contents of [`PIN_FILE`].
#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    /// The tag of the release.
    release: String,
    /// The address of an archive, with placeholders for the tag and the target.
    url: String,
    /// The digest of the archive of each target.
    #[serde(rename = "sha3-256")]
    digests: BTreeMap<String, String>,
    /// The page of the release that holds the source archives the build was made from and the
    /// patches applied to FFmpeg, with a placeholder for the tag.
    sources: String,
}

/// One archive of the pinned release.
#[derive(Debug, PartialEq, Eq)]
pub struct Archive {
    /// The tag of the release.
    pub release: String,
    /// The platform the archive is built for, in the form of a Rust target.
    pub target: String,
    /// Where the archive is downloaded from.
    pub url: String,
    /// The SHA3-256 digest the download must have, in lower-case hexadecimal.
    pub sha3_256: String,
}

impl Pin {
    /// Reads [`PIN_FILE`] of `repository`.
    pub fn read(repository: &Path) -> Result<Self, String> {
        let path = repository.join(PIN_FILE);
        let text = fs::read_to_string(&path).map_err(|error| cannot("read", &path, &error))?;
        Self::parse(&text).map_err(|problem| format!("{PIN_FILE}: {problem}"))
    }

    /// Reads the text of a pin file.
    pub fn parse(text: &str) -> Result<Self, String> {
        let pin: Self = toml::from_str(text).map_err(|error| error.to_string())?;
        check_name("release", &pin.release)?;
        if !pin.url.starts_with("https://") {
            return Err(format!(
                "the address {:?} does not start with https://",
                pin.url
            ));
        }
        if !pin.url.contains(RELEASE_PLACEHOLDER) || !pin.url.contains(TARGET_PLACEHOLDER) {
            return Err(format!(
                "the address {:?} needs {RELEASE_PLACEHOLDER} and {TARGET_PLACEHOLDER}",
                pin.url
            ));
        }
        if !pin.sources.starts_with("https://")
            || !pin.sources.contains(RELEASE_PLACEHOLDER)
            || pin.sources.contains(TARGET_PLACEHOLDER)
        {
            return Err(format!(
                "the sources page {:?} needs to start with https:// and hold {RELEASE_PLACEHOLDER} but not {TARGET_PLACEHOLDER}",
                pin.sources
            ));
        }
        for (target, digest) in &pin.digests {
            check_name("target", target)?;
            if !is_digest(digest) {
                return Err(format!(
                    "the digest of {target} is not {DIGEST_HEX_DIGITS} lower-case hexadecimal digits"
                ));
            }
        }
        Ok(pin)
    }

    /// The page of the pinned release with the source archives and the patches of the build,
    /// which the LGPL asks a release to lead to.
    pub fn sources(&self) -> String {
        self.sources.replace(RELEASE_PLACEHOLDER, &self.release)
    }

    /// The archive for `target`, or which targets the file has when it has none for this one.
    pub fn archive(&self, target: &str) -> Result<Archive, String> {
        let Some(digest) = self.digests.get(target) else {
            let pinned: Vec<&str> = self.digests.keys().map(String::as_str).collect();
            return Err(format!(
                "no archive is pinned for {target}. Pinned: {}",
                pinned.join(", ")
            ));
        };
        Ok(Archive {
            release: self.release.clone(),
            target: target.to_owned(),
            url: self
                .url
                .replace(RELEASE_PLACEHOLDER, &self.release)
                .replace(TARGET_PLACEHOLDER, target),
            sha3_256: digest.clone(),
        })
    }
}

impl Archive {
    /// What the stamp file of a directory holding this archive says.
    fn stamp(&self) -> String {
        format!("{}\nsha3-256 {}\n", self.url, self.sha3_256)
    }
}

pub(crate) fn is_name(text: &str) -> bool {
    text.chars()
        .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character))
}

/// Refuses a name that [`is_name`] does not allow, saying what it names.
fn check_name(what: &str, name: &str) -> Result<(), String> {
    if is_name(name) {
        Ok(())
    } else {
        Err(format!(
            "the {what} {name:?} has a character outside A-Z, a-z, 0-9, '.', '_' and '-'"
        ))
    }
}

pub(crate) fn is_digest(text: &str) -> bool {
    text.len() == DIGEST_HEX_DIGITS
        && text
            .chars()
            .all(|character| matches!(character, '0'..='9' | 'a'..='f'))
}

/// The Rust target of the machine this task was built for, which is the machine it runs on.
pub fn host_target() -> String {
    let environment = if cfg!(target_env = "musl") {
        "musl"
    } else if cfg!(target_env = "msvc") {
        "msvc"
    } else {
        "gnu"
    };
    target_name(env::consts::ARCH, env::consts::OS, environment)
}

fn target_name(architecture: &str, system: &str, environment: &str) -> String {
    match system {
        "macos" => format!("{architecture}-apple-darwin"),
        "windows" => format!("{architecture}-pc-windows-{environment}"),
        _ => format!("{architecture}-unknown-{system}-{environment}"),
    }
}

/// What a directory holds, compared with the stamp of the wanted archive.
#[derive(Debug, PartialEq, Eq)]
enum Holds {
    /// The directory does not exist.
    Nothing,
    /// The wanted archive, unpacked completely.
    Wanted,
    /// Another archive, or a download that did not finish.
    Other,
    /// No file at all. A run that stopped right after it created its directory leaves one.
    Empty,
    /// Files this task did not put there.
    Foreign,
}

fn holds(directory: &Path, stamp: &str) -> io::Result<Holds> {
    if !directory.try_exists()? {
        return Ok(Holds::Nothing);
    }
    match fs::read_to_string(directory.join(STAMP_FILE)) {
        Ok(found) if found == stamp => Ok(Holds::Wanted),
        Ok(_) => Ok(Holds::Other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let empty = fs::read_dir(directory)?.next().is_none();
            Ok(if empty { Holds::Empty } else { Holds::Foreign })
        }
        Err(error) => Err(error),
    }
}

fn foreign(directory: &Path) -> String {
    format!(
        "{} exists and has no {STAMP_FILE} file, so this task did not write it and leaves it alone. Remove it, or set {DIRECTORY_VARIABLE} to another directory.",
        directory.display()
    )
}

/// Removes a directory this task wrote, and refuses to remove any other.
fn remove_own(directory: &Path, stamp: &str) -> Result<(), String> {
    match holds(directory, stamp).map_err(|error| cannot("read", directory, &error))? {
        Holds::Nothing => Ok(()),
        Holds::Wanted | Holds::Other => {
            fs::remove_dir_all(directory).map_err(|error| cannot("remove", directory, &error))
        }
        // Removing it as an empty directory fails when a file has appeared in it since.
        Holds::Empty => {
            fs::remove_dir(directory).map_err(|error| cannot("remove", directory, &error))
        }
        Holds::Foreign => Err(foreign(directory)),
    }
}

pub(crate) fn cannot(action: &str, path: &Path, error: &io::Error) -> String {
    format!("cannot {action} {}: {error}", path.display())
}

/// The SHA3-256 digest of a file, in lower-case hexadecimal.
pub(crate) fn sha3_256_of(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha3_256::new();
    let mut buffer = vec![0; READ_BYTES];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").expect("writing to a String cannot fail");
        text
    })
}

/// Runs a command and reports a failure to start or a failing exit status.
pub(crate) fn run(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let status = command
        .status()
        .map_err(|error| format!("cannot start {name}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{name} failed: {status}"))
    }
}

pub(crate) fn download(url: &str, to: &Path) -> Result<(), String> {
    let mut curl = Command::new("curl");
    if url.starts_with("https://api.github.com/repos/") && url.contains("/contents/") {
        // Ask for file bytes and keep this API header on GitHub if it returns a redirect.
        curl.args([
            "--header",
            "Accept: application/vnd.github.raw+json",
            "--max-redirs",
            "0",
        ]);
    }
    run(curl
        .args(["--fail", "--silent", "--show-error", "--location"])
        // The address is https, and a redirect must not leave it.
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--retry", "3"])
        .arg("--output")
        .arg(to)
        .arg(url))
}

/// Unpacks an archive into a directory.
///
/// tar reads the archive from its standard input and writes into its working directory. That
/// keeps every path off its command line: GNU tar, which Git for Windows puts on the search
/// path, takes `C:\...` after `-f` for a host name.
fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    let input = File::open(archive).map_err(|error| cannot("open", archive, &error))?;
    run(Command::new("tar")
        // An archive unpacked by root must not keep the user and group of the machine that
        // packed it.
        .args(["-xJf", "-", "--no-same-owner"])
        .current_dir(into)
        .stdin(Stdio::from(input)))
}

/// A path beside `directory` with `suffix` added to its name.
pub(crate) fn beside(directory: &Path, suffix: &str) -> PathBuf {
    // Collecting the parts drops a separator at the end, which would put the new path inside
    // the directory.
    let mut name = directory.components().collect::<PathBuf>().into_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// What [`fetch`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Fetched {
    /// The directory already held the pinned archive. Nothing was downloaded.
    AlreadyThere,
    /// The archive was downloaded, checked and unpacked.
    Unpacked,
}

/// Makes `directory` hold the unpacked `archive`.
///
/// The archive is unpacked beside the directory and moved into place at the end, so a run that
/// stops half-way leaves no directory that looks complete.
pub fn fetch(archive: &Archive, directory: &Path) -> Result<Fetched, String> {
    fetch_with(archive, directory, download)
}

/// [`fetch`] with the download as a parameter: `download` writes what is at an address to a
/// file.
fn fetch_with(
    archive: &Archive,
    directory: &Path,
    download: impl FnOnce(&str, &Path) -> Result<(), String>,
) -> Result<Fetched, String> {
    let stamp = archive.stamp();
    match holds(directory, &stamp).map_err(|error| cannot("read", directory, &error))? {
        Holds::Wanted => return Ok(Fetched::AlreadyThere),
        // Said before the download, which would be for nothing.
        Holds::Foreign => return Err(foreign(directory)),
        Holds::Nothing | Holds::Other | Holds::Empty => {}
    }

    let staging = beside(directory, ".partial");
    remove_own(&staging, &stamp)?;
    fs::create_dir_all(&staging).map_err(|error| cannot("create", &staging, &error))?;
    let stamp_file = staging.join(STAMP_FILE);
    fs::write(&stamp_file, INCOMPLETE).map_err(|error| cannot("write", &stamp_file, &error))?;

    let download_file = staging.join(DOWNLOAD_FILE);
    download(&archive.url, &download_file)?;
    let found =
        sha3_256_of(&download_file).map_err(|error| cannot("read", &download_file, &error))?;
    if found != archive.sha3_256 {
        return Err(format!(
            "{} has the SHA3-256 digest {found}, and {PIN_FILE} expects {}. The download is kept in {} and nothing was unpacked.",
            archive.url,
            archive.sha3_256,
            download_file.display()
        ));
    }
    unpack(&download_file, &staging)?;
    fs::remove_file(&download_file).map_err(|error| cannot("remove", &download_file, &error))?;
    fs::write(&stamp_file, &stamp).map_err(|error| cannot("write", &stamp_file, &error))?;

    remove_own(directory, &stamp)?;
    fs::rename(&staging, directory)
        .map_err(|error| cannot("move into place", directory, &error))?;
    Ok(Fetched::Unpacked)
}

/// Removes the build output of the FFmpeg bindings, which Cargo would otherwise reuse although
/// the libraries changed. `cargo clean --package` leaves the release profile alone, in which
/// `cargo xtask real-footage` builds the program.
pub fn forget_bindings(repository: &Path) -> Result<(), String> {
    forget_bindings_with(repository, &cargo)
}

/// [`forget_bindings`] with the Cargo commands `cargo` makes, which a test points at a target
/// directory of its own.
fn forget_bindings_with(repository: &Path, cargo: &dyn Fn() -> Command) -> Result<(), String> {
    let target = host_target();
    let clean = |directory: &Path, options: &[&str]| {
        let mut args = vec!["clean", "--package", BINDINGS_CRATE];
        args.extend_from_slice(options);
        run(cargo().args(&args).current_dir(directory)).map_err(|error| {
            let args = args.join(" ");
            format!(
                "{error}. Run `cargo {args}` in {} and the remaining \
                 clean commands in ADR 0072. The archive is already in place, so the next fetch \
                 skips this step.",
                directory.display()
            )
        })
    };
    clean(repository, &[])?;
    clean(repository, &["--release"])?;
    // Use the same working directory as the decoder workspace, so even a
    // relative CARGO_TARGET_DIR points at its own build of the bindings.
    let fuzz = repository.join(FUZZ_WORKSPACE);
    if fuzz.join("Cargo.toml").is_file() {
        clean(&fuzz, &["--release", "--target", &target, "--locked"])?;
    }
    Ok(())
}

/// [`forget_bindings`] for the release build of `target`, which Cargo keeps apart from the build
/// for the machine.
pub fn forget_release_bindings(repository: &Path, target: &str) -> Result<(), String> {
    run(cargo()
        .args([
            "clean",
            "--release",
            "--package",
            BINDINGS_CRATE,
            "--target",
            target,
        ])
        .current_dir(repository))
}

/// The Cargo that runs this task, so that a nested call uses the same toolchain.
pub(crate) fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST_A: &str = "bfe7663e16ba0a07efe698c6009d6c2602d6ba8192f5cdf08273eb457b1ef109";
    const DIGEST_B: &str = "cd60f53c598d54a0de40d9e35307a7c092b65fdd8dbcf3a71c389d1df5f241a0";

    const ADDRESS: &str = "https://example.org/{release}/build-{target}.tar.xz";
    const SOURCES: &str = "https://example.org/releases/{release}";

    fn pin_text(release: &str, address: &str, digests: &[(&str, &str)]) -> String {
        let mut text = format!(
            "# A comment.\nrelease = \"{release}\"\nurl = \"{address}\"\nsources = \"{SOURCES}\"\n\n[sha3-256]\n"
        );
        for (target, digest) in digests {
            writeln!(text, "{target} = \"{digest}\"").expect("writing to a String cannot fail");
        }
        text
    }

    fn sample() -> String {
        pin_text(
            "v1.2.3-4",
            ADDRESS,
            &[
                ("x86_64-unknown-linux-gnu", DIGEST_A),
                ("x86_64-pc-windows-msvc", DIGEST_B),
            ],
        )
    }

    fn problem(text: &str) -> String {
        Pin::parse(text).expect_err("the text is not a valid pin file")
    }

    /// A directory of its own for one test, removed when the value is dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            let path =
                env::temp_dir().join(format!("seizurecheck-xtask-{}-{test}", std::process::id()));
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

    /// The names of the build output of the bindings in `profile` of `target`.
    fn bindings_output(target: &Path, profile: &str) -> Vec<String> {
        let prefix = format!("{BINDINGS_CRATE}-");
        fs::read_dir(target.join(profile).join(".fingerprint"))
            .map(|entries| {
                entries
                    .map(|entry| entry.expect("the directory can be read").file_name())
                    .map(|name| name.to_string_lossy().into_owned())
                    .filter(|name| name.starts_with(&prefix))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn forgets_the_bindings_in_the_dev_and_the_release_profile() {
        let scratch = Scratch::new("forget-bindings");
        let package = scratch.0.join("package");
        fs::create_dir_all(package.join("src")).expect("the scratch directory can be written");
        fs::write(
            package.join("Cargo.toml"),
            format!(
                "[package]\nname = \"{BINDINGS_CRATE}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[workspace]\n"
            ),
        )
        .expect("the scratch directory can be written");
        fs::write(package.join("src").join("lib.rs"), "")
            .expect("the scratch directory can be written");
        let target = scratch.0.join("target");
        let cargo_here = || {
            let mut command = cargo();
            command
                .env("CARGO_TARGET_DIR", &target)
                .env("CARGO_NET_OFFLINE", "true");
            command
        };
        run(cargo_here().arg("build").current_dir(&package)).expect("the package builds");
        run(cargo_here()
            .args(["build", "--release"])
            .current_dir(&package))
        .expect("the package builds");
        assert_ne!(bindings_output(&target, "debug"), Vec::<String>::new());
        assert_ne!(bindings_output(&target, "release"), Vec::<String>::new());

        forget_bindings_with(&package, &cargo_here).expect("cargo clean runs");

        assert_eq!(bindings_output(&target, "debug"), Vec::<String>::new());
        assert_eq!(bindings_output(&target, "release"), Vec::<String>::new());
    }

    /// The second workspace links a stand-in for the bindings. Its build
    /// script reads the pin when it runs, but Cargo only watches the path.
    #[test]
    fn a_native_release_of_the_second_workspace_links_the_new_pin() {
        let scratch = Scratch::new("native-bindings");
        let root = &scratch.0;
        let fuzz = root.join(FUZZ_WORKSPACE);
        fs::create_dir_all(root.join("src")).expect("create the bindings crate");
        fs::create_dir_all(fuzz.join("src")).expect("create the second workspace");
        fs::write(
            root.join("Cargo.toml"),
            format!("[package]\nname = \"{BINDINGS_CRATE}\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[workspace]\n"),
        )
        .expect("write the test input");
        fs::write(
            root.join("build.rs"),
            r#"fn main() {
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    let dir = std::path::PathBuf::from(std::env::var_os("FFMPEG_DIR").expect("the test supplies the pin"));
    let pin = std::fs::read_to_string(dir.join("pin")).expect("write the test input");
    println!("cargo:rustc-env=PIN={pin}");
}"#,
        )
        .expect("write the test input");
        fs::write(
            root.join("src/lib.rs"),
            r#"pub const PIN: &str = env!("PIN");"#,
        )
        .expect("write the test input");
        fs::write(
            fuzz.join("Cargo.toml"),
            format!("[package]\nname = \"consumer\"\nversion = \"0.0.0\"\nedition = \"2021\"\n[workspace]\n[dependencies]\n{BINDINGS_CRATE} = {{ path = \"../../..\" }}\n"),
        )
        .expect("write the test input");
        fs::write(
            fuzz.join("src/main.rs"),
            r#"fn main() { print!("{}", ffmpeg_sys_next::PIN); }"#,
        )
        .expect("write the test input");

        let cargo_here = || {
            let mut command = cargo();
            command
                .env("CARGO_TARGET_DIR", "target")
                .env_remove("CARGO_BUILD_TARGET_DIR")
                .env("CARGO_HOME", root.join("cargo-home"))
                .env("CARGO_NET_OFFLINE", "true")
                .env(DIRECTORY_VARIABLE, root);
            command
        };
        let linked = || {
            let output = cargo_here()
                .args(["run", "--release", "--target", &host_target()])
                .current_dir(&fuzz)
                .output()
                .expect("run the consumer");
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            output.stdout
        };
        fs::write(root.join("pin"), "first").expect("write the test input");
        assert_eq!(linked(), b"first");
        fs::write(root.join("pin"), "second").expect("write the test input");
        forget_bindings_with(root, &cargo_here).expect("cargo clean runs");
        assert_eq!(linked(), b"second");
    }

    #[test]
    fn builds_the_address_of_an_archive_from_release_and_target() {
        let pin = Pin::parse(&sample()).expect("the sample is valid");
        assert_eq!(
            pin.archive("x86_64-pc-windows-msvc"),
            Ok(Archive {
                release: "v1.2.3-4".to_owned(),
                target: "x86_64-pc-windows-msvc".to_owned(),
                url: "https://example.org/v1.2.3-4/build-x86_64-pc-windows-msvc.tar.xz".to_owned(),
                sha3_256: DIGEST_B.to_owned(),
            })
        );
    }

    #[test]
    fn names_the_pinned_targets_when_one_is_missing() {
        let pin = Pin::parse(&sample()).expect("the sample is valid");
        assert_eq!(
            pin.archive("riscv64gc-unknown-linux-gnu"),
            Err(
                "no archive is pinned for riscv64gc-unknown-linux-gnu. Pinned: x86_64-pc-windows-msvc, x86_64-unknown-linux-gnu"
                    .to_owned()
            )
        );
    }

    #[test]
    fn refuses_a_key_it_does_not_know() {
        let text = format!("version = \"2\"\n{}", sample());
        assert!(
            problem(&text).contains("unknown field `version`"),
            "{}",
            problem(&text)
        );
    }

    #[test]
    fn refuses_a_file_without_release_address_or_digests() {
        assert!(
            problem("url = \"https://e.org/{release}/{target}\"\n[sha3-256]\n")
                .contains("missing field `release`")
        );
        assert!(problem("release = \"v1\"\n[sha3-256]\n").contains("missing field `url`"));
        assert!(
            problem("release = \"v1\"\nurl = \"https://e.org/{release}/{target}\"\n")
                .contains("missing field `sha3-256`")
        );
        assert!(
            problem("release = \"v1\"\nurl = \"https://e.org/{release}/{target}\"\n[sha3-256]\n")
                .contains("missing field `sources`")
        );
    }

    #[test]
    fn names_the_sources_page_of_the_pinned_release() {
        let pin = Pin::parse(&sample()).expect("the sample is valid");
        assert_eq!(pin.sources(), "https://example.org/releases/v1.2.3-4");
    }

    #[test]
    fn refuses_a_sources_page_that_is_not_https_or_not_of_one_release() {
        for page in [
            "http://e.org/{release}",
            "https://e.org/releases",
            "https://e.org/{release}/{target}",
        ] {
            let text = sample().replace(SOURCES, page);
            assert!(
                problem(&text).contains(&format!("the sources page {page:?}")),
                "{page}: {}",
                problem(&text)
            );
        }
    }

    #[test]
    fn refuses_a_second_digest_for_one_target() {
        let text = pin_text(
            "v1",
            ADDRESS,
            &[
                ("x86_64-unknown-linux-gnu", DIGEST_A),
                ("x86_64-unknown-linux-gnu", DIGEST_B),
            ],
        );
        assert!(
            problem(&text).contains("duplicate key"),
            "{}",
            problem(&text)
        );
    }

    #[test]
    fn refuses_an_address_that_is_not_https_or_lacks_a_placeholder() {
        let insecure = pin_text("v1", "http://e.org/{release}/{target}", &[]);
        assert!(problem(&insecure).contains("does not start with https://"));
        let fixed = pin_text("v1", "https://e.org/{release}/x", &[]);
        assert!(problem(&fixed).contains("needs {release} and {target}"));
    }

    #[test]
    fn refuses_a_digest_of_another_shape() {
        let short = pin_text("v1", ADDRESS, &[("a-b", &DIGEST_A[1..])]);
        assert!(problem(&short).contains("64 lower-case"));
        let upper = pin_text("v1", ADDRESS, &[("a-b", &DIGEST_A.to_uppercase())]);
        assert!(problem(&upper).contains("64 lower-case"));
    }

    #[test]
    fn refuses_names_that_could_change_the_address() {
        let release = pin_text("v1/../x", ADDRESS, &[]);
        assert!(problem(&release).contains("the release"));
        let target = pin_text("v1", ADDRESS, &[("\"a/b\"", DIGEST_A)]);
        assert!(problem(&target).contains("the target"));
    }

    #[test]
    fn names_targets_the_way_rust_does() {
        assert_eq!(
            target_name("x86_64", "linux", "gnu"),
            "x86_64-unknown-linux-gnu"
        );
        assert_eq!(
            target_name("aarch64", "linux", "musl"),
            "aarch64-unknown-linux-musl"
        );
        assert_eq!(
            target_name("aarch64", "macos", "gnu"),
            "aarch64-apple-darwin"
        );
        assert_eq!(
            target_name("x86_64", "windows", "msvc"),
            "x86_64-pc-windows-msvc"
        );
    }

    #[test]
    fn the_repository_pins_an_archive_for_this_machine() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the xtask crate sits one level below the repository root");
        let text = fs::read_to_string(repository.join(PIN_FILE)).expect("the pin file exists");
        let pin = Pin::parse(&text).expect("the pin file is valid");
        let archive = pin
            .archive(&host_target())
            .expect("the pin file has this machine's target");
        assert!(archive.url.contains(&archive.release));
    }

    #[test]
    fn hashes_a_file_with_sha3_256() {
        let scratch = Scratch::new("hash");
        let file = scratch.0.join("abc");
        fs::write(&file, "abc").expect("the file can be written");
        // The digest of "abc" in FIPS 202.
        assert_eq!(
            sha3_256_of(&file).expect("the file can be read"),
            "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"
        );
    }

    #[test]
    fn tells_what_a_directory_holds() {
        let scratch = Scratch::new("holds");
        let directory = scratch.0.join("ffmpeg");
        assert_eq!(holds(&directory, "wanted\n").ok(), Some(Holds::Nothing));
        fs::create_dir_all(&directory).expect("the directory can be created");
        assert_eq!(holds(&directory, "wanted\n").ok(), Some(Holds::Empty));
        let foreign = directory.join("someone-elses-file");
        fs::write(&foreign, "keep").expect("the file can be written");
        assert_eq!(holds(&directory, "wanted\n").ok(), Some(Holds::Foreign));
        fs::remove_file(&foreign).expect("the file can be removed");
        fs::write(directory.join(STAMP_FILE), INCOMPLETE).expect("the stamp can be written");
        assert_eq!(holds(&directory, "wanted\n").ok(), Some(Holds::Other));
        fs::write(directory.join(STAMP_FILE), "wanted\n").expect("the stamp can be written");
        assert_eq!(holds(&directory, "wanted\n").ok(), Some(Holds::Wanted));
    }

    #[test]
    fn leaves_a_directory_it_did_not_write() {
        let scratch = Scratch::new("foreign");
        let directory = scratch.0.join("ffmpeg");
        fs::create_dir_all(&directory).expect("the directory can be created");
        let kept = directory.join("someone-elses-file");
        fs::write(&kept, "keep").expect("the file can be written");

        let refusal = remove_own(&directory, "wanted\n").expect_err("the directory is foreign");

        assert!(refusal.contains("leaves it alone"), "{refusal}");
        assert!(kept.exists());
    }

    #[test]
    fn removes_an_empty_directory() {
        let scratch = Scratch::new("empty");
        let directory = scratch.0.join("ffmpeg");
        fs::create_dir_all(&directory).expect("the directory can be created");

        remove_own(&directory, "wanted\n").expect("the directory is empty");

        assert!(!directory.exists());
    }

    #[test]
    fn removes_a_directory_it_wrote() {
        let scratch = Scratch::new("own");
        let directory = scratch.0.join("ffmpeg");
        fs::create_dir_all(&directory).expect("the directory can be created");
        fs::write(directory.join(STAMP_FILE), "an older archive\n")
            .expect("the stamp can be written");

        remove_own(&directory, "wanted\n").expect("the directory has a stamp");

        assert!(!directory.exists());
    }

    #[test]
    fn does_nothing_when_the_directory_holds_the_archive() {
        let scratch = Scratch::new("current");
        let directory = scratch.0.join("ffmpeg");
        let archive = sample_archive();
        fs::create_dir_all(&directory).expect("the directory can be created");
        fs::write(directory.join(STAMP_FILE), archive.stamp()).expect("the stamp can be written");

        // The address of the sample does not exist, so a download would fail.
        assert_eq!(fetch(&archive, &directory), Ok(Fetched::AlreadyThere));
    }

    fn sample_archive() -> Archive {
        Pin::parse(&sample())
            .expect("the sample is valid")
            .archive("x86_64-unknown-linux-gnu")
            .expect("the sample has the target")
    }

    #[test]
    fn stops_before_unpacking_when_the_digest_is_not_the_pinned_one() {
        let scratch = Scratch::new("mismatch");
        let directory = scratch.0.join("ffmpeg");
        let archive = sample_archive();

        let refusal = fetch_with(&archive, &directory, |address, to| {
            assert_eq!(address, archive.url);
            fs::write(to, "not the archive").map_err(|error| error.to_string())
        })
        .expect_err("the digest differs");

        // The SHA3-256 digest of the text "not the archive".
        assert!(
            refusal.contains("a8f03802b578dc330c3b206e282adce1d6e4cc06af71073931a37eaa1a77e9d7"),
            "{refusal}"
        );
        assert!(refusal.contains(DIGEST_A), "{refusal}");
        assert!(refusal.contains("nothing was unpacked"), "{refusal}");
        assert!(!directory.exists());
        // The staging directory holds the stamp and the download, and nothing from an archive.
        let mut left: Vec<String> = fs::read_dir(beside(&directory, ".partial"))
            .expect("the staging directory is kept")
            .map(|entry| {
                entry
                    .expect("the staging directory can be listed")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        left.sort();
        assert_eq!(left, [DOWNLOAD_FILE, STAMP_FILE]);
    }

    #[test]
    fn refuses_a_foreign_directory_before_it_downloads() {
        let scratch = Scratch::new("foreign-first");
        let directory = scratch.0.join("ffmpeg");
        fs::create_dir_all(&directory).expect("the directory can be created");
        fs::write(directory.join("someone-elses-file"), "keep").expect("the file can be written");

        let refusal = fetch_with(&sample_archive(), &directory, |_, _| {
            panic!("nothing may be downloaded for a directory that is left alone")
        })
        .expect_err("the directory is foreign");

        assert!(refusal.contains("leaves it alone"), "{refusal}");
    }

    #[test]
    fn puts_a_suffix_on_the_last_part_of_a_path() {
        assert_eq!(
            beside(Path::new("target/ffmpeg"), ".partial"),
            Path::new("target/ffmpeg.partial")
        );
    }

    #[test]
    fn a_separator_at_the_end_of_a_path_does_not_move_the_suffix_inside() {
        assert_eq!(
            beside(Path::new("target/ffmpeg/"), ".partial"),
            Path::new("target/ffmpeg.partial")
        );
    }
}
