seizurecheck: find flashes in videos that can trigger seizures
==============================================================

seizurecheck reads a video file or an animated image and gives a pass or a fail
against each published photosensitive epilepsy (PSE) standard it checks, with
where, when and why. A pass means the video stays within that standard's
limits as seizurecheck measures them, and nothing more. seizurecheck never says that a
video is safe.

Install seizurecheck
--------------------

Homebrew installs the version in the tap. The scripts below install the latest
release. Either version can differ from the one in this archive. To use the
copy you downloaded, see "Before the first run" below.

With Homebrew on Linux or macOS, run:

  brew install martinfrancois/tap/seizurecheck

Without Homebrew on macOS or Linux, open Terminal and run:

  curl --proto '=https' --tlsv1.2 -LsSf https://github.com/martinfrancois/seizurecheck/releases/latest/download/install.sh | sh

If the installer adds seizurecheck to your shell's path, open a new terminal
window. If your shell cannot find seizurecheck, use "$HOME/.local/bin/seizurecheck".

On Windows, open PowerShell from Start and run:

  irm https://github.com/martinfrancois/seizurecheck/releases/latest/download/install.ps1 | iex

You can run seizurecheck in the same PowerShell window.

Run it
------

  seizurecheck video.mp4                                  every rule set, summary on screen,
                                                          HTML report in the current folder
  seizurecheck --json report.json --html report.html video.mp4
  seizurecheck --no-html video.mp4                        no HTML report
  seizurecheck --help                                     every option and rule set

Exit code 0: every checked rule set passes. 1: at least one fails. 2: no
verdict, the file is refused, for example because it is damaged or seizurecheck
does not read its format. 3: no verdict, the run could not finish, for example
because of a wrong option, a missing file, too little memory or a report that
can't be written. With 2 and 3 the message on the screen says why.

Reading the output
  https://github.com/martinfrancois/seizurecheck/blob/{tag}/docs/reading-the-output.md

What a pass does not cover
  https://github.com/martinfrancois/seizurecheck/blob/{tag}/docs/what-a-pass-does-not-cover.md

To use these commands from any folder, put the program on your PATH. Homebrew
does this at installation. To run the downloaded copy directly, open a terminal
in the extracted folder and pass the path to your video.

  Linux or macOS:       ./seizurecheck /path/to/video.mp4
  Windows PowerShell:   .\seizurecheck.exe 'C:\path to\video.mp4'

Before the first run
--------------------

Open a terminal (PowerShell on Windows) in the folder containing the archive
and checksums.txt. Follow the checksum command for your system in the installation guide,
using this archive's filename:
https://github.com/martinfrancois/seizurecheck/blob/main/docs/installation.md#install-from-a-release-archive

Only the newest version of each system is officially supported:
https://github.com/martinfrancois/seizurecheck/blob/main/docs/installation.md#supported-systems

- Linux, x86-64 or ARM64: any distribution. The program is linked statically
  and needs no system library.

- macOS 11.0 or newer: the program is not signed or notarised by Apple, so
  macOS refuses to open a downloaded copy. If it shows a message about
  seizurecheck, do not press "Move to Trash"; close the message. Then, in the
  terminal, go to the extracted folder, the one that holds seizurecheck, remove
  the quarantine mark from the checked file and run it:

    xattr -d com.apple.quarantine seizurecheck
    ./seizurecheck --version

- Windows 10 or newer, x86-64: the program is not signed, and it needs no
  Visual C++ runtime. Start it in PowerShell, not with a double-click. If
  Windows says that it protected your PC, press "Don't run". Then, in
  PowerShell, go to the extracted folder, the one that holds seizurecheck.exe,
  remove the download mark from the checked file and run it:

    Unblock-File seizurecheck.exe
    .\seizurecheck.exe --version

What this archive holds
-----------------------

  seizurecheck (seizurecheck.exe on Windows)
                      the program
  README.txt          this file
  LICENSE             seizurecheck's licence, Apache-2.0
  NOTICE              seizurecheck's notices, with the licence of the Trace
                      Center's clips in the program's self-test
  THIRD-PARTY.txt     the licences of the Rust crates in the program
  ffmpeg/BUILD-INFO   the FFmpeg version, its configure flags, the URL and
                      SHA-256 of each source archive, and the build commands
  musl-COPYRIGHT      the licence of musl, the C library inside the program
                      (Linux only)
  ffmpeg/licenses/    the licence texts of FFmpeg, dav1d and zlib; in
                      FFmpeg-NOTICES.txt the notices of the FFmpeg files under
                      other licences, with the Independent JPEG Group credit;
                      and in dav1d-NOTICES.txt the copyright lines and the
                      ISC notices of dav1d's files
  ffmpeg/patches/     the changes made to FFmpeg's source, and how to apply
                      them

FFmpeg
------

The program contains a decode-only build of FFmpeg, under the GNU Lesser
General Public License, version 2.1 or later, with dav1d (BSD 2-Clause
licence) and zlib (zlib licence) inside it. ffmpeg/patches/ holds the changes
made to FFmpeg's source. The source archives of FFmpeg, dav1d and zlib that
it was built from, and the patch archive, are on this page:

  {ffmpeg-sources}

To run seizurecheck with a changed FFmpeg, build seizurecheck {tag} from
its source against your FFmpeg build. "Build with a changed FFmpeg" in
docs/releasing.md has the steps:

  https://github.com/martinfrancois/seizurecheck/blob/{tag}/docs/releasing.md#build-with-a-changed-ffmpeg
