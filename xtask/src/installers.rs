//! Writes the install scripts that each release publishes: `install.sh` for Linux and macOS and
//! `install.ps1` for Windows, from the templates in `release/`, with the version, the repository
//! and the address of the release's files filled in. See
//! `docs/adr/0378-each-release-publishes-an-install-script-for-each-system.md`.

use std::fs;
use std::path::{Path, PathBuf};

use crate::ffmpeg::cannot;

/// The templates in the repository, each published under its file name.
pub const TEMPLATES: [&str; 2] = ["release/install.sh", "release/install.ps1"];

const VERSION_PLACEHOLDER: &str = "{version}";
const REPOSITORY_PLACEHOLDER: &str = "{repository}";
const DOWNLOAD_PLACEHOLDER: &str = "{download}";

/// The GitHub repository the release lives in, as `account/name`, from the workspace's
/// `repository` field.
pub fn repository_name() -> Result<&'static str, String> {
    let address = env!("CARGO_PKG_REPOSITORY");
    address
        .strip_prefix("https://github.com/")
        .filter(|name| name.split('/').count() == 2)
        .ok_or_else(|| format!("the workspace's repository {address} is no GitHub repository"))
}

/// The address the files of release `version` are downloaded from.
pub fn download_address(version: &str) -> String {
    format!(
        "{}/releases/download/v{version}",
        env!("CARGO_PKG_REPOSITORY")
    )
}

/// `template` with the placeholders filled in. Each placeholder has to be there, so that an edit
/// of a template cannot leave the script without the version or the address it downloads from.
pub fn fill(
    name: &str,
    template: &str,
    version: &str,
    repository: &str,
    download: &str,
) -> Result<String, String> {
    for placeholder in [
        VERSION_PLACEHOLDER,
        REPOSITORY_PLACEHOLDER,
        DOWNLOAD_PLACEHOLDER,
    ] {
        if !template.contains(placeholder) {
            return Err(format!("{name} lacks the placeholder {placeholder}"));
        }
    }
    Ok(template
        .replace(VERSION_PLACEHOLDER, version)
        .replace(REPOSITORY_PLACEHOLDER, repository)
        .replace(DOWNLOAD_PLACEHOLDER, download))
}

/// Writes the install scripts of this version into `out`, which may not exist yet, and returns
/// their paths.
pub fn write(repository: &Path, out: &Path) -> Result<Vec<PathBuf>, String> {
    let version = env!("CARGO_PKG_VERSION");
    let name = repository_name()?;
    fs::create_dir_all(out).map_err(|error| cannot("create", out, &error))?;
    let mut written = Vec::new();
    for template_path in TEMPLATES {
        let path = repository.join(template_path);
        let template = fs::read_to_string(&path).map_err(|error| cannot("read", &path, &error))?;
        let script = fill(
            template_path,
            &template,
            version,
            name,
            &download_address(version),
        )?;
        let file_name = path.file_name().ok_or("a template has a file name")?;
        let target = out.join(file_name);
        fs::write(&target, script).map_err(|error| cannot("write", &target, &error))?;
        written.push(target);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::{BufRead, BufReader, Write as _};
    use std::net::TcpListener;
    use std::process::Command;
    use std::thread;

    use crate::dist::{self, ArchiveFile, Contents, Source};

    #[test]
    fn fills_every_placeholder_and_refuses_a_template_without_one() {
        let filled = fill(
            "t",
            "{version} {repository} {download}/{version}",
            "1.2.3",
            "o/n",
            "https://x/v1.2.3",
        );
        assert_eq!(filled, Ok("1.2.3 o/n https://x/v1.2.3/1.2.3".to_owned()));
        for template in [
            "{repository} {download}",
            "{version} {download}",
            "{version} {repository}",
        ] {
            assert!(fill("t", template, "1", "o/n", "d").is_err(), "{template}");
        }
    }

    #[test]
    fn the_scripts_download_from_the_release_of_their_version() {
        assert_eq!(repository_name(), Ok("martinfrancois/seizurecheck"));
        let out = scratch("written");
        let written = write(crate::repository(), &out).expect("the scripts are written");
        assert_eq!(written, [out.join("install.sh"), out.join("install.ps1")]);
        let version = env!("CARGO_PKG_VERSION");
        let address =
            format!("https://github.com/martinfrancois/seizurecheck/releases/download/v{version}");
        let lines = [
            (
                "install.sh",
                [
                    format!("VERSION='{version}'"),
                    format!("DOWNLOAD='{address}'"),
                    "REPOSITORY='martinfrancois/seizurecheck'".to_owned(),
                ],
            ),
            (
                "install.ps1",
                [
                    format!("$version = '{version}'"),
                    format!("$download = '{address}'"),
                    "$repository = 'martinfrancois/seizurecheck'".to_owned(),
                ],
            ),
        ];
        for (name, expected) in lines {
            let script = fs::read_to_string(out.join(name)).expect("a script");
            for line in expected {
                assert!(
                    script.lines().any(|written| written.trim() == line),
                    "{name}: {line}"
                );
            }
            assert!(
                !script.contains("{version}")
                    && !script.contains("{repository}")
                    && !script.contains("{download}"),
                "{name} holds a placeholder"
            );
        }
        fs::remove_dir_all(&out).expect("the scratch directory is removed");
    }

    #[test]
    fn the_release_workflow_lists_and_attests_the_scripts() {
        let workflow =
            fs::read_to_string(crate::repository().join(".github/workflows/release.yml"))
                .expect("the release workflow");
        let lines: Vec<&str> = workflow.lines().map(str::trim).collect();
        let at = |line: &str| {
            lines
                .iter()
                .position(|written| *written == line)
                .unwrap_or_else(|| panic!("release.yml has no line {line}"))
        };
        assert!(
            at("ci/run cargo xtask installers dist") < at("ci/run cargo xtask checksums dist"),
            "the scripts are listed in checksums.txt"
        );
        // The lines below `subject-path: |` up to the next empty line are the attested files.
        let subjects: Vec<&str> = lines[at("subject-path: |") + 1..]
            .iter()
            .take_while(|line| !line.is_empty())
            .copied()
            .collect();
        for script in ["dist/install.sh", "dist/install.ps1"] {
            assert!(subjects.contains(&script), "{script} in {subjects:?}");
        }
    }

    /// A fresh directory for one test.
    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "seizurecheck-installers-{name}-{}",
            std::process::id()
        ));
        if path.exists() {
            fs::remove_dir_all(&path).expect("an old scratch directory is removed");
        }
        fs::create_dir_all(&path).expect("a scratch directory");
        path
    }

    /// The Rust target of the release archive for the machine the tests run on, which the
    /// install script has to pick by itself.
    fn this_target() -> &'static str {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("linux", "x86_64") => "x86_64-unknown-linux-musl",
            ("linux", "aarch64") => "aarch64-unknown-linux-musl",
            ("macos", "aarch64") => "aarch64-apple-darwin",
            ("macos", "x86_64") => "x86_64-apple-darwin",
            ("windows", _) => "x86_64-pc-windows-msvc",
            (os, architecture) => panic!("no release archive for {os} on {architecture}"),
        }
    }

    const PROGRAM: &str = "#!/bin/sh\necho 'the program of the fake release ran'\n";
    const LICENCE: &str = "the licence of the fake release\n";
    const BUNDLE: &str = "{\"the attestation\": \"of the fake release\"}\n";

    /// A release of version 9.8.7 for this machine, served on the loopback interface.
    struct Release {
        root: PathBuf,
        directory: PathBuf,
        archive: String,
        download: String,
    }

    impl Release {
        /// The archive, written by the code that writes the real ones, with a program that
        /// prints a line and a licence file; `checksums.txt` as the release writes it; and an
        /// attestation file that only the fake `gh` of [`Gh`] reads.
        fn new(name: &str) -> Self {
            let root = scratch(name);
            let directory = root.join("release");
            fs::create_dir_all(&directory).expect("a release directory");
            let contents = Contents {
                top: dist::top_directory("9.8.7", this_target()),
                files: vec![
                    ArchiveFile {
                        name: dist::program_file(this_target()),
                        source: Source::Text(PROGRAM.to_owned()),
                        executable: true,
                    },
                    ArchiveFile {
                        name: "LICENSE".to_owned(),
                        source: Source::Text(LICENCE.to_owned()),
                        executable: false,
                    },
                ],
            };
            let archive = dist::archive_name(&contents.top);
            dist::write_archive(&contents, 0, &directory.join(&archive)).expect("an archive");
            fs::write(directory.join("provenance.sigstore.json"), BUNDLE)
                .expect("the attestation file is written");
            let release = Self {
                download: serve(directory.clone()),
                root,
                directory,
                archive,
            };
            release.list(&[&release.archive]);
            release
        }

        /// Writes `checksums.txt` with the lines of the archive's bytes under each of `names`.
        fn list(&self, names: &[&str]) {
            let data = fs::read(self.directory.join(&self.archive)).expect("the archive");
            let files: Vec<(String, Vec<u8>)> = names
                .iter()
                .map(|name| ((*name).to_owned(), data.clone()))
                .collect();
            fs::write(
                self.directory.join("checksums.txt"),
                crate::release::checksum_lines(&files),
            )
            .expect("the checksum file is written");
        }

        /// A new, empty home folder.
        fn home(&self, name: &str) -> PathBuf {
            let home = self.root.join(name);
            fs::create_dir_all(&home).expect("a home directory");
            home
        }
    }

    impl Drop for Release {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    /// Serves the files of `directory` over HTTP on a port of the loopback interface until the
    /// test ends, and returns the address. Nothing leaves the machine.
    fn serve(directory: PathBuf) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!("http://{}", listener.local_addr().expect("an address"));
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut request = String::new();
                let mut reader = BufReader::new(&stream);
                if reader.read_line(&mut request).is_err() {
                    continue;
                }
                // The rest of the request's head, which the answer does not depend on.
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
                    line.clear();
                }
                let path = request.split_whitespace().nth(1).unwrap_or("/");
                let file = directory.join(path.trim_start_matches('/'));
                let mut stream = &stream;
                let _ = match fs::read(&file) {
                    Ok(body) => stream
                        .write_all(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            )
                            .as_bytes(),
                        )
                        .and_then(|()| stream.write_all(&body)),
                    Err(_) => stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    ),
                };
            }
        });
        address
    }

    /// The GitHub CLI the script finds on `PATH`. A real `gh` of the machine is never found: the
    /// fake release carries no real attestation.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Gh {
        Absent,
        /// A fake `gh` whose `attestation verify` exits with this code, after copying the archive
        /// and the attestation file it was given and writing its other arguments into the home
        /// folder.
        Exits(u8),
    }

    /// The programs `install.sh` calls, which a folder of links offers on `PATH`, so that a `gh`
    /// of the machine stays out of reach.
    #[cfg(unix)]
    const UNIX_TOOLS: [&str; 20] = [
        "curl",
        "tar",
        "gzip",
        "uname",
        "mktemp",
        "cut",
        "sha256sum",
        "shasum",
        "rm",
        "mv",
        "ln",
        "mkdir",
        "grep",
        "sysctl",
        "env",
        "cp",
        "cmp",
        "find",
        "readlink",
        "sort",
    ];

    /// A folder in `home` for `PATH` with the fake `gh` of `gh`, and on Linux and macOS links to
    /// the [`UNIX_TOOLS`] the machine has.
    fn tools(home: &Path, gh: Gh) -> PathBuf {
        let tools = home.join("tools");
        // Made anew for each run, so that no fake program of an earlier run stays.
        if tools.exists() {
            fs::remove_dir_all(&tools).expect("the tools of an earlier run are removed");
        }
        fs::create_dir_all(&tools).expect("a tools directory");
        #[cfg(unix)]
        for tool in UNIX_TOOLS {
            let found = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
                .iter()
                .map(|directory| Path::new(directory).join(tool))
                .find(|path| path.is_file());
            if let Some(path) = found {
                let link = tools.join(tool);
                if !link.exists() {
                    std::os::unix::fs::symlink(path, link).expect("a link to a tool");
                }
            }
        }
        let (archive, bundle, arguments) = (
            home.join("gh-archive"),
            home.join("gh-bundle"),
            home.join("gh-arguments"),
        );
        // `gh attestation verify ARCHIVE --repo REPOSITORY --bundle BUNDLE`.
        let (name, script) = match gh {
            Gh::Absent => return tools,
            Gh::Exits(code) if cfg!(windows) => (
                "gh.cmd",
                format!(
                    "@echo Verifying artifact provenance 1>&2\r\n\
                     @if \"%3\"==\"--help\" exit /b 0\r\n\
                     @copy /y %3 \"{}\" >nul\r\n\
                     @copy /y %7 \"{}\" >nul\r\n\
                     @echo %1 %2 %4 %5 %6> \"{}\"\r\n\
                     @exit /b {code}\r\n",
                    archive.display(),
                    bundle.display(),
                    arguments.display()
                ),
            ),
            Gh::Exits(code) => (
                "gh",
                format!(
                    "#!/bin/sh\n\
                     [ \"$3\" = --help ] && exit 0\n\
                     cp \"$3\" '{}'\n\
                     cp \"$7\" '{}'\n\
                     echo \"$1 $2 $4 $5 $6\" > '{}'\n\
                     exit {code}\n",
                    archive.display(),
                    bundle.display(),
                    arguments.display()
                ),
            ),
        };
        let path = tools.join(name);
        fs::write(&path, script).expect("the fake gh is written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .expect("the fake gh can run");
        }
        tools
    }

    /// How the script runs.
    struct Run<'a> {
        home: &'a Path,
        version: &'a str,
        gh: Gh,
        /// Whether the script may change the start file of the shell.
        modify_path: bool,
        /// The user's shell on Linux and macOS.
        #[cfg(unix)]
        shell: &'a str,
        /// Whether `~/.local/bin` is on `PATH` already, on Linux and macOS.
        #[cfg(unix)]
        bin_on_path: bool,
        /// Whether `mv` fails to rename the new folder into its place, on Linux and macOS.
        #[cfg(unix)]
        failing_rename: bool,
        /// The PowerShell program on Windows.
        #[cfg(windows)]
        powershell: Option<PathBuf>,
    }

    impl<'a> Run<'a> {
        fn new(home: &'a Path) -> Self {
            Self {
                home,
                version: "9.8.7",
                gh: Gh::Absent,
                // Windows keeps the user's Path in the registry, which a test must not change.
                modify_path: !cfg!(windows),
                #[cfg(unix)]
                shell: "/bin/zsh",
                #[cfg(unix)]
                bin_on_path: false,
                #[cfg(unix)]
                failing_rename: false,
                #[cfg(windows)]
                powershell: None,
            }
        }

        /// Runs the install script of this system against `release`. Returns whether it
        /// succeeded and what it printed.
        fn install(&self, release: &Release) -> (bool, String) {
            let template_path = if cfg!(windows) {
                TEMPLATES[1]
            } else {
                TEMPLATES[0]
            };
            let template =
                fs::read_to_string(crate::repository().join(template_path)).expect("the template");
            let script = fill(
                template_path,
                &template,
                self.version,
                "martinfrancois/seizurecheck",
                &release.download,
            )
            .expect("the template is filled in");
            let script_path = self.home.join(if cfg!(windows) {
                "install.ps1"
            } else {
                "install.sh"
            });
            fs::write(&script_path, script).expect("the script is written");

            let tools = tools(self.home, self.gh);
            #[cfg(unix)]
            if self.failing_rename {
                use std::os::unix::fs::PermissionsExt as _;
                let mv = tools.join("mv");
                let real = fs::canonicalize(&mv).expect("the machine's mv");
                fs::remove_file(&mv).expect("the link to mv is removed");
                fs::write(
                    &mv,
                    format!(
                        "#!/bin/sh\ncase \"$2\" in */.seizurecheck.*/seizurecheck) exit 1 ;; esac\nexec '{}' \"$@\"\n",
                        real.display()
                    ),
                )
                .expect("the failing mv is written");
                fs::set_permissions(&mv, fs::Permissions::from_mode(0o755))
                    .expect("the failing mv can run");
            }
            #[cfg(windows)]
            let mut command = {
                let root = std::env::var("SystemRoot").expect("Windows names its folder");
                let powershell = self.powershell.clone().unwrap_or_else(|| {
                    PathBuf::from(format!(
                        "{root}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"
                    ))
                });
                // As the README's command runs it: the text handed to `iex`, with only Windows'
                // own folders and the tools on Path, so that no other gh is found.
                let mut command = Command::new(powershell);
                command
                    .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"])
                    .arg(format!(
                        "Get-Content -Raw '{}' | iex",
                        script_path.display()
                    ))
                    .env("LOCALAPPDATA", self.home)
                    .env(
                        "Path",
                        format!(
                            "{};{root}\\System32;{root}\\System32\\WindowsPowerShell\\v1.0",
                            tools.display()
                        ),
                    );
                command
            };
            #[cfg(unix)]
            let mut command = {
                let mut path = tools.into_os_string();
                if self.bin_on_path {
                    path.push(":");
                    path.push(self.home.join(".local").join("bin"));
                }
                let mut command = Command::new("/bin/sh");
                command
                    .arg(&script_path)
                    .env("HOME", self.home)
                    .env("SHELL", self.shell)
                    .env("PATH", path)
                    .env_remove("XDG_DATA_HOME")
                    .env_remove("ZDOTDIR");
                command
            };
            if self.modify_path {
                command.env_remove("SEIZURECHECK_NO_MODIFY_PATH");
            } else {
                command.env("SEIZURECHECK_NO_MODIFY_PATH", "1");
            }
            let output = command.output().expect("the shell starts");
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            (output.status.success(), text)
        }
    }

    /// Where the script of this system puts the program, and the folder with its files.
    fn installed(home: &Path) -> (PathBuf, PathBuf) {
        if cfg!(windows) {
            let folder = home.join("Programs").join("seizurecheck");
            (folder.join("seizurecheck.exe"), folder)
        } else {
            (
                home.join(".local").join("bin").join("seizurecheck"),
                home.join(".local").join("share").join("seizurecheck"),
            )
        }
    }

    /// Checks that the program and the licence of the fake release are installed in `home`.
    fn assert_installed(home: &Path, output: &str) {
        let (program, _) = installed(home);
        let program = fs::canonicalize(&program).unwrap_or_else(|_| panic!("{output}"));
        assert_eq!(
            fs::read_to_string(&program).expect("the program"),
            PROGRAM,
            "{output}"
        );
        assert_eq!(
            fs::read_to_string(program.with_file_name("LICENSE")).expect("the licence"),
            LICENCE,
            "the licence lies beside the program"
        );
        if !cfg!(windows) {
            let ran = Command::new(installed(home).0)
                .output()
                .expect("the program starts");
            assert_eq!(
                String::from_utf8_lossy(&ran.stdout),
                "the program of the fake release ran\n"
            );
        }
    }

    /// Checks that the script refused with `reason` and left nothing in `home`.
    fn assert_refused((success, output): (bool, String), home: &Path, reason: &str) {
        assert!(!success, "{output}");
        assert!(output.contains(reason), "{output}");
        assert!(output.contains("Nothing was installed"), "{output}");
        let (program, folder) = installed(home);
        assert!(!program.exists() && !folder.exists(), "{output}");
    }

    #[test]
    fn the_install_script_installs_the_checked_archive_of_this_machine() {
        let release = Release::new("install");
        // Without gh the attestation file is not needed, so a release without one installs.
        fs::remove_file(release.directory.join("provenance.sigstore.json"))
            .expect("the attestation file is removed");
        let home = release.home("home");
        let (success, output) = Run::new(&home).install(&release);
        assert!(success, "{output}");
        assert!(
            output.contains("the SHA-256 matches checksums.txt"),
            "{output}"
        );
        assert!(
            output.contains("the build provenance was not checked"),
            "{output}"
        );
        assert_installed(&home, &output);

        // Again over a changed copy of the installed release, as the README's line does for an
        // update: the copy is replaced.
        let program = fs::canonicalize(installed(&home).0).expect("the installed program");
        fs::write(&program, "changed").expect("the installed program is changed");
        let (again, output) = Run::new(&home).install(&release);
        assert!(again, "{output}");
        assert_installed(&home, &output);
    }

    #[cfg(unix)]
    #[test]
    fn the_install_script_replaces_only_its_own_folders_and_keeps_the_installed_one_on_failure() {
        let release = Release::new("replace");
        let home = release.home("home");
        let data = installed(&home).1;
        let (success, output) = Run::new(&home).install(&release);
        assert!(success, "{output}");
        let link = installed(&home).0;
        let earlier = fs::read_link(&link).expect("the installed link");
        // A personal directory, including one with a name that resembles a staging or backup
        // directory, stays untouched on reinstall.
        let top = dist::top_directory("9.8.7", this_target());
        for name in [top.clone(), format!(".{top}.new"), format!(".{top}.old")] {
            let other = data.join(name);
            fs::create_dir(&other).expect("a personal directory");
            fs::write(other.join("notes"), "keep").expect("personal notes");
        }
        let (success, output) = Run::new(&home).install(&release);
        assert!(success, "{output}");
        assert!(!earlier.exists(), "the earlier installation is removed");
        for name in [top.clone(), format!(".{top}.new"), format!(".{top}.old")] {
            assert_eq!(
                fs::read_to_string(data.join(name).join("notes")).unwrap(),
                "keep"
            );
        }

        let licence = fs::canonicalize(installed(&home).0)
            .expect("the installed program")
            .with_file_name("LICENSE");
        fs::write(&licence, "the installed one").expect("the installed licence is changed");
        let mut run = Run::new(&home);
        run.failing_rename = true;
        let (success, output) = run.install(&release);
        assert!(!success, "{output}");
        assert!(
            output.contains("could not move the program into"),
            "{output}"
        );
        assert_eq!(
            fs::read_to_string(&licence).expect("the installed licence"),
            "the installed one",
            "the installed release is left as it was"
        );
        // Nothing removes the old link while the new release is prepared. A failed download
        // on retry still leaves the earlier program in place.
        fs::remove_file(release.directory.join("checksums.txt")).expect("checksums.txt is removed");
        let (success, output) = Run::new(&home).install(&release);
        assert!(!success, "{output}");
        assert!(output.contains("could not download"), "{output}");
        assert_eq!(fs::read_to_string(&licence).unwrap(), "the installed one");
        release.list(&[&release.archive]);
        let personal = licence.with_file_name("my-notes");
        fs::write(&personal, "keep").unwrap();
        let (success, output) = Run::new(&home).install(&release);
        assert!(success, "{output}");
        assert_installed(&home, &output);
        assert_eq!(fs::read_to_string(personal).unwrap(), "keep");
    }

    #[cfg(unix)]
    #[test]
    fn the_install_script_preserves_an_existing_command() {
        let release = Release::new("bin-collision");
        let home = release.home("home");
        let link = installed(&home).0;
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        fs::write(&link, "my program").unwrap();
        assert!(!Run::new(&home).install(&release).0);
        assert_eq!(fs::read_to_string(&link).unwrap(), "my program");

        fs::remove_file(&link).unwrap();
        fs::create_dir(&link).unwrap();
        assert!(!Run::new(&home).install(&release).0);
        assert_eq!(fs::read_dir(&link).unwrap().count(), 0);

        fs::remove_dir(&link).unwrap();
        let custom = home.join("my-command");
        std::os::unix::fs::symlink(&custom, &link).unwrap();
        assert!(!Run::new(&home).install(&release).0);
        assert_eq!(fs::read_link(&link).unwrap(), custom);
    }

    #[cfg(windows)]
    #[test]
    fn the_windows_install_script_preserves_personal_folders_and_recovers_its_backup() {
        let release = Release::new("folder-collision");
        let home = release.home("home");
        let (program, folder) = installed(&home);
        let backup = folder.with_file_name("seizurecheck.previous");
        fs::create_dir_all(&folder).unwrap();
        fs::write(&program, "my program").unwrap();
        assert!(!Run::new(&home).install(&release).0);
        assert_eq!(fs::read_to_string(&program).unwrap(), "my program");
        fs::rename(&folder, &backup).unwrap();
        assert!(!Run::new(&home).install(&release).0);
        assert!(backup.join("seizurecheck.exe").is_file());
        fs::rename(&backup, folder.with_file_name("personal")).unwrap();

        let (success, output) = Run::new(&home).install(&release);
        assert!(success, "{output}");
        fs::rename(&folder, &backup).unwrap();
        fs::remove_file(release.directory.join("checksums.txt")).unwrap();
        let (success, output) = Run::new(&home).install(&release);
        assert!(!success, "{output}");
        assert_eq!(fs::read_to_string(program).unwrap(), PROGRAM);
        assert!(!backup.exists());

        release.list(&[&release.archive]);
        let personal = folder.join("my-notes");
        fs::write(&personal, "keep").unwrap();
        let (success, output) = Run::new(&home).install(&release);
        assert!(!success && output.contains("extra file"), "{output}");
        assert_eq!(fs::read_to_string(personal).unwrap(), "keep");
    }

    #[cfg(windows)]
    #[test]
    fn the_install_script_runs_in_powershell_7_too() {
        let powershell = PathBuf::from(r"C:\Program Files\PowerShell\7\pwsh.exe");
        if !powershell.is_file() {
            // The hosted Windows runners have it; a machine without it has nothing to check.
            return;
        }
        let release = Release::new("powershell-7");
        let home = release.home("home");
        let mut run = Run::new(&home);
        run.powershell = Some(powershell);
        let (success, output) = run.install(&release);
        assert!(success, "{output}");
        assert_installed(&home, &output);
    }

    #[test]
    fn the_install_script_installs_nothing_that_differs_from_checksums_txt() {
        let release = Release::new("refused");
        let mut changed = fs::read(release.directory.join(&release.archive)).expect("the archive");
        changed.push(0);
        fs::write(release.directory.join(&release.archive), changed).expect("the changed archive");
        let home = release.home("home");
        assert_refused(
            Run::new(&home).install(&release),
            &home,
            "but checksums.txt gives",
        );
    }

    #[test]
    fn the_install_script_reads_only_the_line_of_its_archive_in_checksums_txt() {
        let release = Release::new("listed");
        // A line whose name differs from the archive's only where the archive's has dots.
        let other = release.archive.replace('.', "x");
        release.list(&[&other]);
        let home = release.home("home");
        assert_refused(
            Run::new(&home).install(&release),
            &home,
            "checksums.txt has no SHA-256 line for",
        );
    }

    #[test]
    fn the_install_script_installs_nothing_when_a_file_of_the_release_is_missing() {
        let release = Release::new("missing");
        let home = release.home("home");
        let mut run = Run::new(&home);
        run.version = "9.8.6";
        let (success, output) = run.install(&release);
        assert!(!success, "{output}");
        assert!(output.contains("could not download"), "{output}");
        let (program, folder) = installed(&home);
        assert!(!program.exists() && !folder.exists(), "{output}");
    }

    #[test]
    fn the_install_script_installs_only_what_gh_confirms_was_built_by_the_repository() {
        let release = Release::new("attestation");
        let confirmed = release.home("confirmed");
        let mut run = Run::new(&confirmed);
        run.gh = Gh::Exits(0);
        let (success, output) = run.install(&release);
        assert!(success, "{output}");
        assert!(
            output.contains("gh confirmed that martinfrancois/seizurecheck built the archive"),
            "{output}"
        );
        assert_eq!(
            fs::read_to_string(confirmed.join("gh-arguments"))
                .expect("gh ran")
                .trim(),
            "attestation verify --repo martinfrancois/seizurecheck --bundle"
        );
        assert_eq!(
            fs::read(confirmed.join("gh-archive")).expect("gh got the archive"),
            fs::read(release.directory.join(&release.archive)).expect("the archive")
        );
        assert_eq!(
            fs::read_to_string(confirmed.join("gh-bundle")).expect("gh got the attestation"),
            BUNDLE
        );
        assert_installed(&confirmed, &output);

        let refused = release.home("refused");
        let mut run = Run::new(&refused);
        run.gh = Gh::Exits(1);
        assert_refused(
            run.install(&release),
            &refused,
            "gh attestation verify did not confirm",
        );
    }

    /// The lines of a start file that put `~/.local/bin` on `PATH`.
    #[cfg(unix)]
    fn path_lines(file: &Path) -> usize {
        fs::read_to_string(file)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == "export PATH=\"$HOME/.local/bin:$PATH\"")
            .count()
    }

    #[cfg(unix)]
    #[test]
    fn the_install_script_puts_local_bin_on_path_once_in_the_start_file_of_the_shell() {
        let release = Release::new("path");

        let zsh = release.home("zsh");
        for _ in 0..2 {
            let (success, output) = Run::new(&zsh).install(&release);
            assert!(success, "{output}");
        }
        assert_eq!(path_lines(&zsh.join(".zshrc")), 1);

        // On macOS a login shell reads the first of .bash_profile, .bash_login and .profile, so
        // the line goes into the .profile there is rather than into a new .bash_profile.
        let bash = release.home("bash");
        fs::write(bash.join(".profile"), "# the user's own\n").expect("a .profile");
        let mut run = Run::new(&bash);
        run.shell = "/bin/bash";
        let (success, output) = run.install(&release);
        assert!(success, "{output}");
        let expected = if cfg!(target_os = "macos") {
            ".profile"
        } else {
            ".bashrc"
        };
        assert_eq!(path_lines(&bash.join(expected)), 1, "{output}");
        assert!(!bash.join(".bash_profile").exists() || expected == ".bash_profile");

        // Already on PATH: no start file changes.
        let on_path = release.home("on-path");
        let mut run = Run::new(&on_path);
        run.bin_on_path = true;
        let (success, output) = run.install(&release);
        assert!(success, "{output}");
        assert!(!on_path.join(".zshrc").exists(), "{output}");
        assert!(
            output.contains("run it with: seizurecheck my-video.mp4"),
            "{output}"
        );

        // The opt-out and a shell the script does not know: no start file, and the full path.
        for (name, shell, modify_path) in [
            ("opt-out", "/bin/zsh", false),
            ("fish", "/usr/bin/fish", true),
        ] {
            let home = release.home(name);
            let mut run = Run::new(&home);
            run.shell = shell;
            run.modify_path = modify_path;
            let (success, output) = run.install(&release);
            assert!(success, "{output}");
            assert!(!home.join(".zshrc").exists(), "{output}");
            assert!(
                output.contains(&format!(
                    "run the program as: \"{}\" my-video.mp4",
                    installed(&home).0.display()
                )),
                "{output}"
            );
        }
    }
}
