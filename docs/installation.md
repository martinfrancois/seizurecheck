# Installation

## Install from a release archive

Homebrew installs the version in the tap. The scripts install the latest release.
To install the latest release without them, follow these steps.

1. Open the [latest release](https://github.com/martinfrancois/seizurecheck/releases/latest).
   Under "Assets", download `checksums.txt` and the archive for your computer into the same folder.
   `<version>` stands for the number of the release.
   - Linux, x86-64: `seizurecheck-<version>-x86_64-unknown-linux-musl.tar.gz`
   - Linux, ARM64: `seizurecheck-<version>-aarch64-unknown-linux-musl.tar.gz`
   - macOS, Apple silicon: `seizurecheck-<version>-aarch64-apple-darwin.tar.gz`
   - macOS, Intel: `seizurecheck-<version>-x86_64-apple-darwin.tar.gz`
   - Windows, x86-64: `seizurecheck-<version>-x86_64-pc-windows-msvc.zip`
2. Open a terminal (PowerShell on Windows) in the folder containing the archive and
   `checksums.txt`. On Linux run `sha256sum seizurecheck-*.tar.gz`, on
   macOS `shasum -a 256 seizurecheck-*.tar.gz`, or in Windows PowerShell
   `Get-FileHash -Algorithm SHA256 seizurecheck-*.zip | Format-List Path, Hash`.
   The digest must match the `SHA256` line for that filename, ignoring letter case. To check who
   built it, run [`gh attestation verify`](https://cli.github.com/manual/gh_attestation_verify)
   on the archive with `--repo martinfrancois/seizurecheck`.
   If Safari unpacked the download and left a `.tar` file or a folder, the digest can't be checked.
   Turn off "Open 'safe' files after downloading" in Safari > Settings > General and download the
   archive again, or use the install script.
3. Extract the archive and open a terminal in the folder that holds the program. On macOS or
   Windows, if the system blocks the program, follow "Before the first run" in the `README.txt`
   beside it.
4. Run `./seizurecheck /path/to/video.mp4` on Linux or macOS, or
   `.\seizurecheck.exe 'C:\path to\video.mp4'` in PowerShell. Replace the example path with
   your video's path.

## Supported systems

Only the newest version of each system is officially supported.

| System | Officially supported | Processor | Oldest version the program is built for |
| --- | --- | --- | --- |
| Linux | The current Ubuntu LTS (26.04 in December 2026) | x86-64 or ARM64 | None: the program needs no system library, so other distributions work too |
| macOS | The newest macOS (27 in December 2026) | Apple silicon | macOS 11, also on Intel |
| Windows | Windows 11 | x86-64, and ARM64 through the emulation of Windows | Windows 10 on x86-64, Windows 11 on ARM64. The install script needs Windows 10 version 1803 or newer, or Windows Server 2019 |

The last column is information and no promise. On an older version the program may run, but nothing is
tested on purpose to keep it working. That includes every Mac with an Intel processor, since macOS 27
doesn't run on them. [A fix for an older system is welcome](../CONTRIBUTING.md#older-systems) as long as it has no
significant drawback.

**What is tested.** Every release runs on Ubuntu 26.04, macOS 27, macOS 26 on Intel and Windows
Server 2025. On 28 December 2026 version 0.7.1 also ran once on Windows 11 on ARM64, macOS 15,
Windows Server 2022 and Ubuntu 22.04.
[Its self-test passed on each, and one video got the same reports](https://github.com/martinfrancois/seizurecheck/actions/runs/52349497422).
Run `seizurecheck --self-test` to see whether your copy gives the expected verdicts on your computer.

## Build from source

On Debian or Ubuntu, run these commands.

```sh
# 1. The tools the build needs: a C compiler, libclang, curl, git, and xz for the FFmpeg download
sudo apt-get update
sudo apt-get install --no-install-recommends ca-certificates curl git clang libclang-dev xz-utils

# 2. Rust, through rustup
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
. "$HOME/.cargo/env"

# 3. The source and the pinned FFmpeg libraries
git clone https://github.com/martinfrancois/seizurecheck
cd seizurecheck
cargo xtask fetch-ffmpeg

# 4. The program
cargo build --release --locked -p seizurecheck-cli

# 5. Your first verdict, on a short clip that passes every rule set
./target/release/seizurecheck docs/demo/intro.mp4
```

On another system, install [rustup](https://rustup.rs), a C compiler, libclang, and `curl` and
`tar` with xz support, then run steps 3 to 5.

## If the shell cannot find seizurecheck

On macOS or Linux, open a new terminal window after installing. To run the program
in the current window, use `"$HOME/.local/bin/seizurecheck" video.mp4`.
