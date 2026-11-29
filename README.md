# seizurecheck: find flashes in videos that can trigger seizures

seizurecheck takes a video file and reports a pass or fail against each published photosensitive
epilepsy (PSE) standard, with where, when and why. It is a command-line program
with a reusable library inside, written in Rust.

It gives one verdict per standard and no overall verdict. It never says a video is "safe". A pass
means the video meets that standard's limits as seizurecheck measures them, and nothing more.
[What a pass does not cover](docs/what-a-pass-does-not-cover.md) lists every known case where
seizurecheck can pass what a stricter reading of a standard would fail, or judges other pictures than a
player shows.

seizurecheck counts motion as flashing. When an edge moves, the pixels it crosses turn brighter and
darker as they would in a flash, so harmless camera motion, pans and scrolling credits can fail a
rule set. Seven attempts to tell motion from flashing were measured, and none was adopted, because
each could let flashing content pass ([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)).
A luminance flash failure with at least as many transitions as a box of the frame has pixels, of
which at least an eighth balance as motion makes them, names the interpretation
`motion-counts-as-flashing`. The still frames of the HTML report let you judge it: if the
picture only moves and no area turns bright and dark in place, the failure may come from motion
alone. [When a failure may come from motion](docs/reading-the-output.md#when-a-failure-may-come-from-motion)
explains the note.

[What makes seizurecheck different](docs/what-makes-seizurecheck-different.md) compares its methods with
those of the tools before it, with the sources.

## Status

Pre-release. `seizurecheck <file>` decodes a video file or an animated image, analyses it, prints a
pass or a fail per rule set, and writes a JSON and an HTML report on request.

It checks luminance flashes and red flashes on SDR and HDR (PQ and HLG) content against ITU-R
BT.1702-3, Ofcom's Guidance Notes Section 2 Annex 1, WCAG Success Criterion 2.3.1, the Trace
Center 2024 proposal, the NHK/JBA guideline and, provisionally, ISO 9241-391, with the kind, the
time span, the area, the limit and the place of every failure. The NHK/JBA guideline also limits
scene changes, and a pass that needed the relaxed tier of its rule 1 (3) gets a warning. Under
ITU-R BT.1702-3, Ofcom and ISO 9241-391, frames near the limit that fill at least 80% of a
five-second span get an extended-flashing warning, which changes no verdict. WCAG and
the proposal limit flashes to a quarter of a 10 degree field of view, so their verdicts assume a
viewing condition: by default the video fills a display of 1920 by 1080 CSS pixels, and you can
state the screen size and the viewing distance instead.
The analysis also checks regular patterns, such as stripes, rings and fences, against the
pattern rules of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline, and reports each
pattern failure and pattern warning. WCAG and the Trace Center proposal have no pattern rule.

The analysis lives in the `seizurecheck-core` library. The `seizurecheck-testgen` crate renders the Trace
Center's 346 test videos to frames in memory, with the expected verdict of each. Of the 334
videos for the five rule sets they list, the flash analysis gives the listed verdict on 313. The
tests name the other 21 and why. Nine have demonstrable source conflicts, and six Trace timing
cases have source-backed dispositions. Six broadcast timing cases fail where their lists pass,
because their flashes rise or fall over two frames and seizurecheck counts such a change. Four additional videos agree
overall but disagree on the kind of flash, for the same reason. [Reference dispositions](docs/reference-set/trace-disagreements.md)
keep the original expectations beside the measured results and give the evidence for each case.
The lists test flashes only. Two of the 313 videos fail overall all the same, for a regular pattern
that the pattern check finds, and the same page names them. The owner checks privately held
recordings of two documented broadcasts whole, on Linux x86-64, and both get the Ofcom fail that
[bulletin 178](https://www.ofcom.org.uk/siteassets/resources/documents/about-ofcom/bulletins/broadcast-bulletins/archive/obb178/obb178.pdf?v=332668)
and [bulletin 287](https://www.ofcom.org.uk/__data/assets/pdf_file/0020/51662/issue_287.pdf)
record. Both are failures under one rule set, so no real broadcast checks a pass. Neither recording
is shown to be the version that was transmitted, and a whole-file result does not verify the
regulator's exact failure timing.
No published test videos exist for the NHK/JBA guideline, so its limits are held by tests the
project generates.
The `seizurecheck-report` crate writes the JSON report, with a published schema in
`crates/seizurecheck-report/schema/report.schema.json`, and the HTML report as one file that never
animates; `crates/seizurecheck-report/tests/data/example-report.html` shows one.
The `seizurecheck-decode` crate reads a video file or an animated image through a decode-only FFmpeg
build and hands out its frames with exact timestamps and the colour description. It refuses a
damaged file, and a file it cannot read correctly, with the reason and the place. Its tests pass
on Linux. On macOS and Windows they passed on an earlier state of the crate, and
[docs/agents/local-ci.md](docs/agents/local-ci.md) says what is unverified there.
No release exists yet. Verdicts from a build on macOS or Windows are not yet compared with Linux
on a native machine; that comparison must pass before the first release
([ADR 0297](docs/adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md)).

## Install

There is no release yet. Until there is one, build seizurecheck from source, see
[Build and check](#build-and-check).

Each release will have one archive per platform: Linux x86-64 and ARM64 (any distribution),
macOS on Apple silicon and Intel, and Windows x86-64. Nothing else needs to be installed. To
install one:

1. Download the archive for your platform and `checksums.txt` from the release page.
2. Check the download in the directory that holds both files:
   - Linux: `cksum --check --ignore-missing checksums.txt`. GNU coreutils 9.8 and newer check
     the SHA-256 and the SHA3-256 line. Older versions check the SHA-256 line and warn about the
     other.
   - macOS: `shasum -a 256 --check --ignore-missing checksums.txt`.
   - Windows: compare `(Get-FileHash <archive>).Hash` with the archive's SHA256 line.
3. Optionally check where it was built, with the [GitHub CLI](https://cli.github.com):
   `gh attestation verify <archive> --repo martinfrancois/seizurecheck`.
4. Unpack it with `tar -xzf <archive>` (Windows 10 and newer ship `tar`) and run `seizurecheck`
   from the directory it creates. Its `README.txt` says what macOS and Windows ask before the
   first run.

The program contains [FFmpeg](https://ffmpeg.org), under the
[LGPL, version 2.1 or later](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html). Its source,
with the changes made to it, is on the releases of
[ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static/releases), and the
`README.txt` of each archive names the release that its program was built from.
[docs/releasing.md](docs/releasing.md) says how a release is made, how to rebuild an archive, and
how to build seizurecheck with a changed FFmpeg.

## Usage

```sh
seizurecheck video.mp4                                   # every rule set, summary on screen
seizurecheck --standard itu-r-bt1702-3,wcag-2-3-1 video.mp4
seizurecheck --screen-mm 509x286 --viewing-distance-mm 711 video.mp4
seizurecheck --json report.json --html report.html video.mp4
seizurecheck --json - video.mp4 > report.json            # JSON in place of the summary
seizurecheck --from 5:00 --to 5:20 film.mov               # only that time range
seizurecheck --threads 4 video.mp4                       # analyse on 4 threads, same verdicts
```

`seizurecheck --help` lists the options and the identifier of each rule set. The exit code is 0 when
every checked rule set passes, 1 when at least one fails, and 2 when there is no verdict, for
example because the file is damaged.

seizurecheck counts an analysis under all six rule sets as holding about 950 bytes per pixel of
the frame at up to 60 frames per second: about 2 GB for 1920 by 1080 and 8 GB for 3840 by 2160
video. Before it starts, it compares that with the memory the system has available and gives no
verdict when it does not fit. For video that flashes over the whole frame it estimates about 1,415
bytes per pixel, 11.9 GB at 3840 by 2160; when only that does not fit, the analysis starts and
seizurecheck first warns that the system may end it without a verdict or a message. `--memory-mb` sets the memory it may take
instead.
[docs/reading-the-output.md](docs/reading-the-output.md) explains the exit codes, the reports and
what a verdict does and does not mean.

### Explicit field presentation

The default measures stored pictures. Select `--presentation spatial-bob-repeat` to measure
an explicit field reconstruction. Each field repeats its own rows to full height, in the
stated field order. A 25-picture-per-second interlaced source produces 50 samples per second.
This is a chosen measurement assumption, not a claim about an unknown player's output.

The supported encoded domain includes FFV1 in indexed AVI with exact stream timing and
MPEG-2 frame pictures in MPEG transport streams with explicit, unique presentation timestamps.
Picture intervals must agree exactly with the declared source cadence, including the final
picture. Reordered B pictures are supported when their timestamps and picture metadata match.
Missing timestamps, repeated fields, cadence gaps, changing field order or format, unproved
crop parity, unsupported chroma assignment and HDR return no verdict in this mode.
MPEG-2 field-coded pictures remain unsupported.

Flash and pattern analysis, time-range selection and HTML still replay use the same prepared
samples. Reports name the assumption and timing provenance, distinguish source pictures from
samples, and identify the source picture and field of each reported failure and still.
Library callers use `PresentedVideo` for this model. Raw `VideoFile` iteration retains its
stored-picture behavior. Explicit presentation requires a source that has not already been read.

## Standards it checks

| Standard | Edition | Note |
| --- | --- | --- |
| ITU-R BT.1702 | BT.1702-3 (11/2023) | |
| Ofcom Guidance Notes, Section 2, Annex 1 | Issue of 18 July 2017 | |
| WCAG Success Criterion 2.3.1 | One check for WCAG 2.0, 2.1 and 2.2 | The binding text is the same in all three |
| ISO 9241-391 | Provisional | Built from the 2014 draft and secondary sources, because the published 2016 text has not been read |
| Trace Center guidelines | 2024 proposal | A proposal, not a standard |
| NHK/JBA guideline | Revision of 1 April 2020 | |

The input is a video file in a container seizurecheck reads, or an animated image (GIF, animated
WebP, APNG). The output is a summary, a JSON report and a self-contained HTML report.

## What it is not, for now

seizurecheck does not fix videos. It does not check live sources such as screen capture, streams or
cameras, and it does not test games or apps. It has no graphical front end. It ignores audio and
does not check still images.

## Build and check

You need [rustup](https://rustup.rs), which installs the Rust version that `rust-toolchain.toml`
names, a C compiler for linking, and libclang, `curl` and `tar` for the FFmpeg libraries. On a
machine without them, use `ci/run` below.

```sh
cargo xtask fetch-ffmpeg   # once: downloads and checks the pinned FFmpeg libraries
cargo build
cargo run -p seizurecheck-cli -- --help
```

`ci/run` runs every check CI runs, inside a container, and needs only `podman` or `docker`:

```sh
ci/run
```

To run the same checks without a container, install the pinned tools with
[mise](https://mise.jdx.dev) and call the script directly:

```sh
mise trust && mise install
ci/check.sh
```

[docs/agents/local-ci.md](docs/agents/local-ci.md) has the details.

## How the project is run

- [CONTEXT.md](CONTEXT.md) is the glossary.
- [docs/adr/](docs/adr/) holds the decisions and the reasons behind them.
- [docs/README.md](docs/README.md) indexes the decision records, the analysis model, the standards
  digests, the research notes and the trace of the design interview.
- [openspec/](openspec/) holds the specifications and the changes to them.
- [AGENTS.md](AGENTS.md) and [docs/agents/](docs/agents/) are the working rules, for people and
  coding agents alike.

## Contributing

Bug reports and fixes are welcome, above all a video that seizurecheck judges differently from what a
standard's text says. [CONTRIBUTING.md](CONTRIBUTING.md) says how to report one and how a change
is made. Report a suspected vulnerability privately, as [SECURITY.md](SECURITY.md) says.

## Licence

Apache-2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE). The release programs also contain
FFmpeg, under the
[GNU Lesser General Public License, version 2.1 or later](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html),
and the other code
that each archive's `THIRD-PARTY.txt` and `ffmpeg/licenses/` list. FFmpeg's source is on the
releases of [ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static/releases),
as the install section says.
