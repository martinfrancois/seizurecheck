# Installation

## Install from a release archive

Homebrew installs the version in the tap. The scripts install the latest release.
To use v0.2.0 directly, follow these steps.

1. Download your [v0.2.0](https://github.com/martinfrancois/seizurecheck/releases/tag/v0.2.0)
   archive and [checksums.txt][checksums] into the same folder.
   - Linux: [x86-64][linux-x64] or [ARM64][linux-arm].
   - macOS: [Apple silicon][mac-arm] or [Intel][mac-intel].
   - Windows: [x86-64 ZIP][windows].
2. Open a terminal (PowerShell on Windows) in the folder containing the archive and
   `checksums.txt`. On Linux run `sha256sum seizurecheck-*.tar.gz`, on
   macOS `shasum -a 256 seizurecheck-*.tar.gz`, or in Windows PowerShell
   `Get-FileHash -Algorithm SHA256 seizurecheck-0.2.0-x86_64-pc-windows-msvc.zip | Select-Object -ExpandProperty Hash`.
   The digest must match the `SHA256` line for that filename, ignoring letter case. To check who
   built it, run [`gh attestation verify`](https://cli.github.com/manual/gh_attestation_verify)
   on the archive with `--repo martinfrancois/seizurecheck`.
3. Extract the archive and open a terminal in the folder it creates. On macOS or Windows, if the
   system blocks the program, follow [Before the first run][first-run] in the archive's README.
4. Run `./seizurecheck /path/to/video.mp4` on Linux or macOS, or
   `.\seizurecheck.exe 'C:\path to\video.mp4'` in PowerShell. Replace the example path with
   your video's path.

[checksums]: https://github.com/martinfrancois/seizurecheck/releases/download/v0.2.0/checksums.txt
[linux-x64]: https://github.com/martinfrancois/seizurecheck/releases/download/v0.2.0/seizurecheck-0.2.0-x86_64-unknown-linux-musl.tar.gz
[linux-arm]: https://github.com/martinfrancois/seizurecheck/releases/download/v0.2.0/seizurecheck-0.2.0-aarch64-unknown-linux-musl.tar.gz
[mac-arm]: https://github.com/martinfrancois/seizurecheck/releases/download/v0.2.0/seizurecheck-0.2.0-aarch64-apple-darwin.tar.gz
[mac-intel]: https://github.com/martinfrancois/seizurecheck/releases/download/v0.2.0/seizurecheck-0.2.0-x86_64-apple-darwin.tar.gz
[windows]: https://github.com/martinfrancois/seizurecheck/releases/download/v0.2.0/seizurecheck-0.2.0-x86_64-pc-windows-msvc.zip
[first-run]: https://github.com/martinfrancois/seizurecheck/blob/v0.2.0/release/README.txt#L38-L57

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
