---
status: accepted
date: 2026-12-09
decision-makers: ["implementing coding agent, on martinfrancois's request of 2026-12-09"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Each release publishes an install script for each system

## Context and Problem Statement

martinfrancois asked on 2026-12-09 to make getting and running seizurecheck easier: "please also
prioritize making it easier to install for people to ensure we don't scare away users that are
afraid of the many getting started steps or feel overwhelmed", and later "also think about quick
wins to make install easier, like a script that you execute making it a one liner in the readme".

Counted from the steps that `README.md`, `docs/releasing.md` and `release/README.txt` give at
6c998ae7 ([issue 632](https://github.com/martinfrancois/seizurecheck/issues/632) has the table), a
first verdict from the release page takes 10 steps on Linux and 11 on macOS and Windows: pick
the archive of the machine by its Rust target name, download it and `checksums.txt`, check the
SHA-256 by hand, unpack it, remove the quarantine mark on macOS or unblock the program on Windows,
and run it from its folder or put it on `PATH` first. The macOS and Windows programs are unsigned
([ADR 0294](0294-the-macos-and-windows-programs-ship-unsigned.md)). How does a reader get from
nothing to a program on `PATH` in one line, without losing the checksum check?

## Decision Drivers

* One line per system, which a reader copies from the README into a terminal, with no
  administrator rights.
* The download is checked against `checksums.txt` before anything is installed, and against the
  build provenance attestation where the machine can do that.
* The archives stay the reproducible ones `cargo xtask dist` builds
  ([ADR 0135](0135-release-archives-are-built-by-an-xtask-not-by-dist.md)); the release workflow
  keeps its steps and needs no secret.
* The licence files of FFmpeg and the other code in the program stay beside the installed program.
* An established tool over code of seizurecheck's own, unless a named limitation rules it out
  (martinfrancois, 2026-12-01).

## Considered Options

* Install scripts of seizurecheck's own, published with each release
* The shell and PowerShell installers that dist generates
* An installer service that turns a GitHub release into a script on request

## Decision Outcome

Chosen option: "Install scripts of seizurecheck's own, published with each release", because it
is the only option that installs the archives the release already publishes, checks them against
`checksums.txt`, and adds no third party to the download path.

`release/install.sh` (Linux and macOS, POSIX sh) and `release/install.ps1` (Windows PowerShell 5.1
and later) are templates. `cargo xtask installers dist` fills in the version, the repository and
the release's download address, and the release workflow writes them before `checksums.txt`, so
both are listed there and covered by the attestation. `releases/latest/download/install.sh` then
always gives the script of the newest release, which names that release's archives.

Each script:

1. picks the archive of the machine: Linux or macOS, x86-64 or ARM64, with Apple silicon found
   also from a shell that runs under Rosetta; Windows x86-64, which Windows 11 on ARM64 runs
   through its emulation and Windows 10 on ARM64 cannot, so the script refuses there;
2. downloads it and `checksums.txt` with curl or `Invoke-WebRequest`, and refuses it, installing
   nothing, unless its SHA-256 equals the line in `checksums.txt` whose name is the archive's,
   compared as text;
3. when a GitHub CLI with the `attestation` command is installed, downloads the release's
   `provenance.sigstore.json` and runs `gh attestation verify --repo martinfrancois/seizurecheck
   --bundle` on it, which needs no sign-in, and refuses the archive when that fails; otherwise it
   says that the provenance was not checked;
4. unpacks the archive next to its place, `~/.local/share/seizurecheck` with a link in
   `~/.local/bin`, or `%LOCALAPPDATA%\Programs\seizurecheck` on Windows, and then swaps it in, so
   the licence files stay beside the program and an install that fails leaves the installed
   program as it was. Upgrades replace only an installation identified by its marker. Linux and
   macOS switch the command's link with a rename. Windows keeps a marked backup until the new
   folder is in place. A personal file added beside the program stays on disk;
5. puts the folder on `PATH` when it is not there: one line in `.zshrc` for zsh, in `.bashrc` for
   bash, or on macOS in the first of `.bash_profile`, `.bash_login` and `.profile` that exists,
   which is the one a login shell reads; for another shell it prints what to add. On Windows it
   adds the folder to the user's `Path` in the registry, with the value's kind and names such as
   `%USERPROFILE%` kept as they were, and to the running PowerShell session.
   `SEIZURECHECK_NO_MODIFY_PATH`, set to any value that is not empty, turns this off.

A download with curl carries no quarantine mark, so the `xattr` step of `release/README.txt` is not
needed after the script. No Microsoft document says whether `Invoke-WebRequest` marks what it
downloads, so the Windows script unblocks the files.

### Consequences

* Good, because installing takes one typed line on each system, and the checksum check happens on
  every install instead of when the reader remembers it. The steps from an empty machine to a
  first verdict are to be measured on the first release that publishes the scripts (issue 632).
* Good, because the scripts are files of the release, in `checksums.txt` and the attestation, so
  a reader can check a script before running it as they would an archive.
* Bad, because seizurecheck maintains about 380 lines of shell and PowerShell, with tests that
  run the script of each CI platform against a fake release.
* Bad, because the checksum check proves that the archive is the one the release lists, not who
  made the release. Only the attestation check proves that, and it needs the GitHub CLI and the
  network to fetch Sigstore's keys. With `--bundle`, `gh` compares the repository's name, so it
  cannot tell a renamed or re-registered repository.
* Bad, because the script changes a shell start file or the registry. It says what it changed,
  and the opt-out exists for readers who manage `PATH` themselves.

### Confirmation

`cargo test -p xtask installers` fills the templates and runs the script of the machine's system
against a fake release served on the loopback interface. The fake archive and its `checksums.txt`
are written by the code that writes the real ones. On Linux, macOS and Windows the tests check
that the script installs the archive of that machine with its licence file beside the program,
installs it again over a changed copy and restores it, passes the archive and the attestation file to a fake `gh`, and
installs nothing when the archive's SHA-256 differs, when only a line with a similar name is
listed, when a file of the release is missing, or when `gh` refuses. On Windows one more test
installs with PowerShell 7 when the machine has it. On Linux and macOS they check the start file the `PATH` line
goes into, that it is written once in two runs, and that nothing is written when the folder is on
`PATH` already, when the opt-out is set or for another shell. The change of the Windows `Path` in
the registry is not tested, because a test must not change the user's settings. A test reads
`release.yml` and checks that it writes the scripts before `checksums.txt` and attests them.

## Pros and Cons of the Options

### Install scripts of seizurecheck's own, published with each release

The decision described above.

* Good, because it meets every driver.
* Bad, because the scripts are seizurecheck's to maintain.

### The shell and PowerShell installers that dist generates

dist (axodotdev/cargo-dist, 2,168 stars on 2026-12-09, 0.34.0 of 2026-11-02) writes `<app>-installer.sh` and
`<app>-installer.ps1`, which uv, Ruff and atuin use. Read in its templates at 0.34.0
(`cargo-dist/templates/installer/`, `cargo-dist/src/tasks.rs`) on 2026-12-09:

* Good, because the installers are maintained by dist and used widely, and they edit `PATH` and
  shell start files for more shells than this repository's script does.
* Bad, because they download `<app>-<target>.tar.gz`, a name without the version that no setting
  changes, and the release's archives are `seizurecheck-<version>-<target>.tar.gz`.
* Bad, because the checksums are written into the script from dist's own list of the archives it
  built, so dist has to build or at least list them in its own workflow
  (`build-local-artifacts = false` still expects archives under dist's names). That is the
  workflow [ADR 0135](0135-release-archives-are-built-by-an-xtask-not-by-dist.md) turned down,
  because its archives differ from build to build.
* Bad, because the PowerShell installer checks no checksum at all, and the shell installer installs
  anyway when the tool for its checksum is missing.

### An installer service that turns a GitHub release into a script on request

jpillora/installer (282 stars on 2026-12-09), webi (3,036 stars) and installer.dev read a GitHub release's file
names and serve a script that downloads the matching one. The generator godownloader, which wrote
such scripts into a repository instead, has had no release since 2019.

* Good, because nothing is written or maintained here.
* Bad, because a third party serves the script that a reader runs, outside the release and its
  attestation, and none of them checks a `checksums.txt` of this form; jpillora/installer has no
  Windows script.

## More Information

[Issue 632 about installing with one line](https://github.com/martinfrancois/seizurecheck/issues/632)
tracks the work. Of eleven widely used command-line tools with an install line, whose scripts
were read on 2026-12-09 (uv, Ruff, atuin, starship, Deno, Bun, just, zoxide, mise, pixi, rustup), three use
dist's installers and eight write their own; only mise's and dist's check a checksum, and none
checks an attestation or a signature.

Facts the scripts rely on, checked on 2026-12-09:

* curl sets no quarantine mark on macOS
  ([Apple developer forums](https://developer.apple.com/forums/thread/666452)), and macOS's tar
  copies a mark only from an archive that has one.
* Windows' `tar.exe` passes no mark of the web on
  ([libarchive issue 1768](https://github.com/libarchive/libarchive/issues/1768)), and a program
  started from a console is not checked by SmartScreen
  ([Eric Lawrence](https://textslashplain.com/2016/04/04/downloads-and-the-mark-of-the-web/)).
  `tar.exe` is part of Windows 10 from version 1803.
* `gh attestation verify` with `--bundle` skips its sign-in check
  ([`verify.go` of cli/cli](https://github.com/cli/cli/blob/ba1007a6a81227d9f4b7980fa89f5978ee1e9414/pkg/cmd/attestation/verify/verify.go#L245)).
  Run signed out with gh 2.106.0 on the attestation of uv 0.13.13's Linux archive, it exited 0, and
  1 for a changed archive or another repository name.

Look at this decision again when dist can install archives it did not build, or when the release
archives move to dist's names for another reason.
