psecheck: PSE check for video files
====================================

psecheck reads a video file or an animated image and gives a pass or a fail
against each published photosensitive epilepsy (PSE) standard it checks, with
where, when and why. A pass means the video stays within that standard's
limits as psecheck measures them, and nothing more. psecheck never says that a
video is safe.

Run it
------

  psecheck video.mp4                                  every rule set, summary on screen
  psecheck --json report.json --html report.html video.mp4
  psecheck --help                                     every option and rule set

Exit code 0: every checked rule set passes. 1: at least one fails. 2: no
verdict, for example because the file is damaged.

The program is one file with FFmpeg built in. Copy it into a directory on
your PATH; it needs nothing else.

Before the first run
--------------------

Check the archive against checksums.txt of the release first. The project's
README says how.

- Linux, x86-64 or ARM64: any distribution. The program is linked statically
  and needs no system library.

- macOS 11.0 or newer: the program is not signed or notarised by Apple, so
  macOS refuses to open a downloaded copy. Remove the quarantine mark from the
  checked file, then run it:

    xattr -d com.apple.quarantine psecheck

- Windows 10 or newer, x86-64: the program is not signed, and it needs no
  Visual C++ runtime. If Windows blocks it, run this once in PowerShell in the
  folder of the checked file:

    Unblock-File psecheck.exe

What this archive holds
-----------------------

  psecheck (psecheck.exe on Windows)  the program
  README.txt                          this file
  LICENSE                             psecheck's licence, Apache-2.0
  NOTICE                              psecheck's notices
  THIRD-PARTY.txt                     the licences of the Rust crates in the
                                      program
  ffmpeg/BUILD-INFO                   the FFmpeg version, its configure
                                      flags, the URL and SHA-256 of each source
                                      archive, and the build commands
  ffmpeg/licenses/                    the licence texts of FFmpeg, dav1d and
                                      zlib

FFmpeg
------

The program contains a decode-only build of FFmpeg, under the GNU Lesser
General Public License, version 2.1 or later, with dav1d (BSD 2-Clause
licence) and zlib (zlib licence) inside it. ffmpeg/BUILD-INFO names the exact
source and how it was built. To run psecheck with a changed FFmpeg, build
psecheck from its source against your FFmpeg build. The source, and
docs/releasing.md with the steps, are at

  https://github.com/martinfrancois/psecheck
