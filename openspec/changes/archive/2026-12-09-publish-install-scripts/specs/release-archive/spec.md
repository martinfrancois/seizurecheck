## ADDED Requirements

### Requirement: A release publishes an install script for each system

`cargo xtask installers DIR` MUST write `install.sh` and `install.ps1` from their templates in
`release/` into DIR, with the version, the repository and the download address filled in, and
MUST refuse a template that lacks one of them. The release workflow MUST publish both, listed in
`checksums.txt` and covered by the attestation.
Why: `docs/adr/0378-each-release-publishes-an-install-script-for-each-system.md`.

#### Scenario: The scripts of a release are written

- **WHEN** `cargo xtask installers DIR` runs for version 1.2.3
- **THEN** `DIR/install.sh` and `DIR/install.ps1` MUST download from
  `https://github.com/martinfrancois/seizurecheck/releases/download/v1.2.3` and MUST hold no
  placeholder

### Requirement: An install script installs only a checked archive

An install script MUST install the archive of its machine only when its SHA-256 equals its line
in `checksums.txt` and, where `gh` has the `attestation` command, `gh attestation verify`
accepts it with the release's attestation file. It MUST keep the archive's other files beside the
program, and put it on `PATH` for zsh, bash or Windows unless `SEIZURECHECK_NO_MODIFY_PATH` is
not empty.
Why: `docs/adr/0378-each-release-publishes-an-install-script-for-each-system.md`.

#### Scenario: The archive matches checksums.txt

- **WHEN** a script runs on a machine without the GitHub CLI and the archive's SHA-256 equals its
  line in `checksums.txt`
- **THEN** the program MUST be installed with the archive's licence file beside it
- **AND** the script MUST say that the build provenance was not checked

#### Scenario: The archive differs from checksums.txt

- **WHEN** the archive's SHA-256 differs from its line in `checksums.txt`
- **THEN** the script MUST end with an error that says nothing was installed, and MUST install
  nothing

#### Scenario: The GitHub CLI refuses the attestation

- **WHEN** the GitHub CLI is installed and `gh attestation verify` fails
- **THEN** the script MUST end with an error that says nothing was installed, and MUST install
  nothing

#### Scenario: The install destination belongs to the user

- **WHEN** another command already occupies the intended command path, or a Windows install or
  backup folder already exists without the installer's marker
- **THEN** the script MUST refuse to replace it and leave its contents intact

#### Scenario: The script runs twice

- **WHEN** `install.sh` runs twice for a user whose `PATH` lacks `~/.local/bin` and whose shell is
  zsh
- **THEN** `.zshrc` MUST hold the line that adds `~/.local/bin` to `PATH` once
