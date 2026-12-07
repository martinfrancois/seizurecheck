# seizurecheck: find flashes in videos that can trigger seizures

seizurecheck checks a video file against each published photosensitive epilepsy (PSE) standard
and reports a pass or a fail for each, with where, when and why. In people with photosensitive
epilepsy, some pictures can trigger seizures: fast changes between bright and dark, flashing
saturated red, and bold striped patterns. Broadcasters, web accessibility guidelines and standards bodies
set limits for it.

seizurecheck is for anyone who has a video and wants to know whether it could trigger seizures,
before it goes on air or onto a platform. It is a command-line program that reads the file on your
own machine and uploads nothing. It is free and open source under Apache-2.0, written in Rust,
with a reusable library inside. It reads video files and animated images (GIF, animated WebP,
APNG, AVIF sequences), prints a pass or a fail per standard, and on request writes a JSON report
and an HTML report with a still frame of every failure. Once built,
`./target/release/seizurecheck video.mp4` checks a file;
[Get started](#get-started) shows how to build it.

It gives one verdict per standard and no overall verdict. It never says a video is "safe". A pass
means the video meets that standard's limits as seizurecheck measures them, and nothing more.

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="docs/demo/demo-dark-still.gif">
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/demo/demo-light-still.gif">
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo/demo-dark.gif">
  <img src="docs/demo/demo-light.gif" alt="Terminal recording. seizurecheck checks slow.apng, a clip in which half the picture and then a red square change once a second: all six rule sets pass. It checks fast.apng, the same picture changing 12.5 times a second: all six fail. The Ofcom result then names the first failure: luminance flashes from 0:01.44 to 0:03.52, at least 7 transitions in one second where the limit is 6, over 56.2% of the frame where the limit is 25%. The text of the recording is below the image.">
</picture>

The recording shows the terminal only, never the clips, and seizurecheck passes it under every
rule set. Both clips are the repository's own test material, written by `cargo xtask demo-clips DIR`.

<details>
<summary>Text of the recording</summary>

```text
$ # slow.apng: half the picture, then a red square, change once a second
$ seizurecheck slow.apng | grep 'analysis version'
ITU-R BT.1702-3 (11/2023), analysis version 1: pass
Ofcom Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), analysis version 1: pass
WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1 (text of WCAG 2.2, measured with the current red definition), analysis version 1: pass
ISO 9241-391 (provisional, from the 2014 draft ISO/DIS 9241-391), analysis version 1: pass, provisional
Trace Center 2024 proposal (proposal of 17 December 2024, not a standard), analysis version 1: pass
NHK/JBA guideline (revision of 1 April 2020), analysis version 1: pass
$ # fast.apng: the same picture, changing 12.5 times a second
$ seizurecheck fast.apng | grep 'analysis version'
ITU-R BT.1702-3 (11/2023), analysis version 1: fail
Ofcom Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), analysis version 1: fail
WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1 (text of WCAG 2.2, measured with the current red definition), analysis version 1: fail
ISO 9241-391 (provisional, from the 2014 draft ISO/DIS 9241-391), analysis version 1: fail, provisional
Trace Center 2024 proposal (proposal of 17 December 2024, not a standard), analysis version 1: fail
NHK/JBA guideline (revision of 1 April 2020), analysis version 1: fail
$ seizurecheck --standard ofcom-annex-1 fast.apng | head -n 4
Ofcom Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), analysis version 1: fail
  Light measured with the sRGB curve, white at 200 cd/m2.
  The video would still fail under the lenient readings seizurecheck evaluates for this rule set.
  Luminance flashes, 0:01.44 to 0:03.52, Annex 1, paragraph 3.1.1: at least 7 transitions in one second (the limit is 6; more than 6 fails); Flash area: 56.2% of the frame (the limit is 25%; more than 25% fails)
```

</details>

Three things to know before you rely on a result:

- **Motion counts as flashing.** Harmless camera motion, pans and scrolling credits can fail a rule
  set. [When a failure may come from motion](#when-a-failure-may-come-from-motion) says how to
  tell.
- **A pass is no promise that a video is harmless to everyone.** Some people react to video that
  passes every standard. [What a pass does not cover](docs/what-a-pass-does-not-cover.md) lists
  every known case where seizurecheck can pass what a stricter reading of a standard would fail.
- **No release exists yet.** You build it from source, and verdicts from a build on macOS or
  Windows are not yet compared with Linux on a native machine. See [Status](#status).

[Why seizurecheck](#why-seizurecheck-and-when-another-tool-fits-better) ·
[Get started](#get-started) · [Usage](#usage) · [Options](#options) ·
[What it checks and what it does not](#what-it-checks-and-what-it-does-not) ·
[Status](#status) · [Contributing](#contributing) · [Licence](#licence)

## Why seizurecheck, and when another tool fits better

If you have a video and want to know whether it could trigger seizures, this table puts the
tools you may come across side by side. Each cell about another tool is a fact from that tool's
own page, checked on 2026-12-07. [What a user gets from each
tool](docs/research/existing-tools.md#what-a-user-gets-from-each-tool) has the sources. If a cell
is wrong or out of date, please [open an issue](https://github.com/martinfrancois/seizurecheck/issues).

| Tool | Cost | Where it runs | Rule sets | What it reads | Where and why it failed |
| --- | --- | --- | --- | --- | --- |
| seizurecheck | Free, Apache-2.0 | Your machine, built from source | Six, each with its own verdict: ITU-R BT.1702-3, Ofcom, WCAG 2.3.1, ISO 9241-391, Trace Center 2024 proposal, NHK/JBA | Video files in the containers it reads, GIF, animated WebP, APNG and AVIF sequences; a file it finds damaged, or one it cannot read correctly, gets no verdict, with the reason | Kind, time span, clause, measured value against the limit, area and place; HTML report with still frames |
| [HardingFPA](https://www.hardingfpa.com/) | Licence or UK rental, no prices published | Your machine: Windows or macOS | Ofcom, Japan NAB and ITU-R BT.1702 variants | MXF, MOV, AVI and MP4, live SDI or HDMI | Frame-by-frame results, colour-coded masks, PDF certificate |
| [HardingTest.com](https://hardingtest.com/) | From £30 a video | Upload to the service | Ofcom, Japan NAB 2006, ITU-R BT.1702-3 | Not stated | Timecodes of a failure in the report |
| [OnlineFlashTest.com](https://www.onlineflashtest.com/) | £50 to £350, by length | Upload to the service, up to 4 GB | Ofcom | MXF, MOV and other files, up to 1920 by 1080 | Frame by frame analysis of a failure |
| [PEAT 1.6](https://trace.umd.edu/peat/) | Free, but not for commercial broadcast, film or game material | Your machine: Windows | WCAG 2.0 Success Criterion 2.3.1 | AVI | A graph of luminance and red flash activity over time with failures marked, and a report of failures |
| [EA IRIS](https://github.com/electronicarts/IRIS) | Free, BSD-3-Clause | Your machine, built from source | None named; it says it is not meant to certify compliance | Video files | Per-frame results in CSV or JSON |
| [Flash Lint](https://github.com/rajathtirumangalam/flashlint) | Free, GPL-3.0 | Your browser, nothing uploaded | WCAG 2.3.1 and 2.3.2, on a copy 128 to 256 pixels wide | What the browser plays | Timestamps and measured values |
| [Video Audit](https://video-audit.com/free-tool) | Free in the browser; cloud tiers from $29 a month, offered as early access | Your browser, the video stays on your device; the cloud tiers upload | Free tool page names WCAG 2.2, Ofcom 2017, Trace24 and NHK/JBA; cloud tiers add ITU-R and ISO; method not published | MP4, MOV, WebM, MKV, AVI and M4V, up to about 1 GB | Timeline, frame previews with the flashing areas marked, timecodes and hazard sizes |

Where seizurecheck works differently, each with its evidence on
[What makes seizurecheck different](docs/what-makes-seizurecheck-different.md):

- A verdict per named standard and edition, where the text is silent a named interpretation with
  its decision record, and a report that lists the interpretations each verdict relied on.
- A flash measured on the pixels that flash, time from the file's own timestamps, and colour,
  HDR included, as the file describes it.
- Results on the Trace Center's published test videos, pinned in the tests: on 313 of the 334
  videos with listed flash results its flash analysis gives the listed verdict, and a page gives the evidence
  for each of the other 21. See [How it was tested](#how-it-was-tested).

Another tool fits better when:

- **You deliver to a UK broadcaster.** ITV's delivery specification, for example, asks for a PDF
  pass certificate from a device that meets Ofcom's guidance and points to the UK broadcasters'
  list of PSE test devices. seizurecheck is not on that list and does not
  seek a listing ([ADR 0007](docs/adr/0007-definite-verdict-per-standard-and-version.md)).
- **You need a result today without installing anything.** seizurecheck has no release yet, so
  you have to build it. Video Audit's free tool runs in the browser with the video staying on your
  device; Flash Lint does too, and the upload services need no install either.
- **You need to check a live source.** HardingFPA takes live SDI or HDMI. seizurecheck checks
  files only, not live sources, games or apps.

No tool's pass is a guarantee. The UK list itself says that Ofcom has stated that automatic
testing devices are "not a guarantee of compliance".

## Get started

There is no release yet, so you build seizurecheck from source. On Debian or Ubuntu:

```sh
# 1. The tools the build needs: a C compiler, libclang, curl, git, and xz for the FFmpeg download
sudo apt-get update
sudo apt-get install --no-install-recommends ca-certificates curl git clang libclang-dev xz-utils

# 2. Rust, through rustup; rust-toolchain.toml then picks the version
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
. "$HOME/.cargo/env"

# 3. The source and the pinned FFmpeg libraries
git clone https://github.com/martinfrancois/seizurecheck
cd seizurecheck
cargo xtask fetch-ffmpeg

# 4. The program
cargo build --release --locked -p seizurecheck-cli

# 5. Your first verdict
./target/release/seizurecheck video.mp4
```

In a clean Debian 13 container on 8 processors, steps 1 to 4 took about 2 minutes, downloads
included (measured on 2026-12-07). On another system you need [rustup](https://rustup.rs), a C
compiler for linking, and libclang, `curl` and `tar` with xz support for the FFmpeg libraries.

The exit code is 0 when every rule set passes, 1 when at least one fails, and 2 when there is no
verdict. [Reading the output](docs/reading-the-output.md) explains the summary, the reports and
what a verdict does and does not mean.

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

The examples write `seizurecheck` for the program. After the build it is
`./target/release/seizurecheck`; copy it into a directory on your PATH to run it from anywhere.

The input is a video file in a container seizurecheck reads, or an animated image (GIF, animated
WebP, APNG, AVIF sequence). The output is a summary, a JSON report and a self-contained HTML
report that never animates, with a still frame of every failure:
[an example](crates/seizurecheck-report/tests/data/example-report.html).

### Options

`seizurecheck --help` prints the same list. A test keeps this table and the rule set table below
in step with it.

| Option | What it does |
| --- | --- |
| `--standard <ID>` | Check only these rule sets, by their identifiers. Separate several with commas, or give the option more than once. |
| `--screen-mm <WIDTHxHEIGHT>` | The width and height of the screen's picture in whole millimetres, for example 509x286. Needs `--viewing-distance-mm`. |
| `--viewing-distance-mm <DISTANCE>` | The distance from the viewer's eyes to the screen in whole millimetres. Needs `--screen-mm`. |
| `--json <PATH>` | Write the JSON report to PATH, or to standard output in place of the summary when PATH is `-`. |
| `--html <PATH>` | Write the HTML report to PATH. |
| `--from <TIME>` | Check only the part of the file from TIME on, written as `90.5`, `1:30.5` or `1:01:30`. The verdicts then cover that part only. |
| `--to <TIME>` | Check only the part of the file up to TIME, written as for `--from`. |
| `--threads <N>` | Analyse each frame on N threads. Without it, one per processor. The verdicts are the same for every N. |
| `--memory-mb <MEGABYTES>` | The memory the analysis may take. Without it, the memory the system has available. |
| `--presentation <MODEL>` | `spatial-bob-repeat`: measure each field of interlaced video, see [Interlaced video](docs/reading-the-output.md#interlaced-video-and-field-presentation). |
| `--help` | Print the help. Takes no other argument. |
| `--version` | Print the name and version. Takes no other argument. |

### Rule sets

| Identifier | Standard | Edition | Note |
| --- | --- | --- | --- |
| `itu-r-bt1702-3` | ITU-R BT.1702 | BT.1702-3 (11/2023) | |
| `ofcom-annex-1` | Ofcom Guidance Notes, Section 2, Annex 1 | Issue of 18 July 2017 | |
| `wcag-2-3-1` | WCAG Success Criterion 2.3.1 | One check for WCAG 2.0, 2.1 and 2.2 | The binding text is the same in all three |
| `iso-9241-391` | ISO 9241-391 | Provisional | Built from the 2014 draft and secondary sources, because the published 2016 text has not been read |
| `trace-2024` | Trace Center guidelines | 2024 proposal | A proposal, not a standard |
| `nhk-jba-2020` | NHK/JBA guideline | Revision of 1 April 2020 | |

Which to choose: the one your platform, broadcaster or contract names. Without one, check all
six, which is the default, and read each verdict on its own.

### Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Every rule set you checked passes. |
| 1 | At least one rule set you checked fails. |
| 2 | No verdict: the file could not be analysed in full, for example because it is damaged, or the command could not finish what you asked for. Standard error says why. |

With `--from` or `--to`, the codes speak of the time range only, not of the file.
[Exit codes](docs/reading-the-output.md#exit-codes) lists every case of code 2.

### What to pay attention to

- **Screen size and distance.** WCAG and the Trace Center proposal limit flashes to a quarter of a
  10 degree field of view, so their verdicts assume a viewing condition: by default the video
  fills a display of 1920 by 1080 CSS pixels. State your screen and distance with `--screen-mm`
  and `--viewing-distance-mm`. [The viewing condition](docs/reading-the-output.md#the-viewing-condition)
  has the details.
- **Memory for large frames.** seizurecheck counts an analysis under all six rule sets as holding
  about 950 bytes per pixel of the frame at up to 60 frames per second: about 2 GB for 1920 by
  1080 and 8 GB for 3840 by 2160 video. Before it starts, it compares that with the memory the
  system has available and gives no verdict when it does not fit. For video that flashes over the
  whole frame it estimates about 1,415 bytes per pixel, 11.9 GB at 3840 by 2160; when only that
  does not fit, the analysis starts and seizurecheck first warns that the system may end it
  without a verdict or a message. `--memory-mb` sets the memory it may take instead, and fewer
  rule sets need less. [How many threads the analysis takes](docs/reading-the-output.md#how-many-threads-the-analysis-takes)
  has the measurements.
- **Damaged files.** seizurecheck refuses a file it finds damaged, and a file it cannot read
  correctly, with the reason and the place, and exit code 2. A file cut at a frame boundary can look whole:
  [a file without errors is no proof that it is complete](docs/reading-the-output.md#a-file-without-errors-is-no-proof-that-it-is-complete).
- **Interlaced video.** By default seizurecheck measures an interlaced frame as decoded, both
  fields woven into one picture, and never sees a change from one field to the other.
  `--presentation spatial-bob-repeat` measures the fields of the files it supports, see
  [Interlaced video](docs/reading-the-output.md#interlaced-video-and-field-presentation).
- **HDR.** seizurecheck measures SDR, PQ and HLG content in cd/m2 under each rule set's model,
  and refuses a colour description it has no model for.
  [Colour as the file describes it](docs/what-makes-seizurecheck-different.md) has the details.
- **A time range is not the file.** With `--from` or `--to`, a pass covers that range only.
  [Checking a time range](docs/reading-the-output.md#checking-a-time-range) explains the margins
  it reads around the range.

## What it checks and what it does not

It checks luminance flashes and red flashes on SDR and HDR (PQ and HLG) content against ITU-R
BT.1702-3, Ofcom's Guidance Notes Section 2 Annex 1, WCAG Success Criterion 2.3.1, the Trace
Center 2024 proposal, the NHK/JBA guideline and, provisionally, ISO 9241-391, with the kind, the
time span, the area, the limit and the place of every failure. The NHK/JBA guideline also limits
scene changes, and a pass that needed the relaxed tier of its rule 1 (3) gets a warning. Under
ITU-R BT.1702-3, Ofcom and ISO 9241-391, frames near the limit that fill at least 80% of a
five-second span get an extended-flashing warning, which changes no verdict.
The analysis also checks regular patterns, such as stripes, rings and fences, against the
pattern rules of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline, and reports each
pattern failure and pattern warning. WCAG and the Trace Center proposal have no pattern rule.

It does not check flashes on a moving object: it compares each pixel with itself from one frame
to the next and follows no object. Every report names this case.
[What a pass does not cover](docs/what-a-pass-does-not-cover.md) lists every known case where
seizurecheck can pass what a stricter reading of a standard would fail, or judges other pictures
than a player shows.

What it is not, for now: seizurecheck does not fix videos. It does not check live sources such as
screen capture, streams or cameras, and it does not test games or apps. It has no graphical front
end. It ignores audio and does not check still images.

### When a failure may come from motion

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

### How it was tested

The `seizurecheck-testgen` crate renders the Trace Center's 346 test videos to frames in memory,
with the expected verdict of each. Of the 334 videos for the five rule sets they list, the flash
analysis gives the listed verdict on 313. The tests name the other 21 and why. Nine have
demonstrable source conflicts, and six Trace timing cases have source-backed dispositions. Six
broadcast timing cases fail where their lists pass, because their flashes rise or fall over two
frames and seizurecheck counts such a change. Four additional videos agree overall but disagree
on the kind of flash, for the same reason. [Reference dispositions](docs/reference-set/trace-disagreements.md)
keep the original expectations beside the measured results and give the evidence for each case.
The lists test flashes only. Two of the 313 videos fail overall all the same, for a regular
pattern that the pattern check finds, and the same page names them.

The owner checks privately held recordings of two documented broadcasts whole, on Linux x86-64,
and both get the Ofcom fail that
[bulletin 178](https://www.ofcom.org.uk/siteassets/resources/documents/about-ofcom/bulletins/broadcast-bulletins/archive/obb178/obb178.pdf?v=332668)
and [bulletin 287](https://www.ofcom.org.uk/__data/assets/pdf_file/0020/51662/issue_287.pdf)
record. Both are failures under one rule set, so no real broadcast checks a pass. Neither
recording is shown to be the version that was transmitted, and a whole-file result does not
verify the regulator's exact failure timing. No published test videos exist for the NHK/JBA
guideline, so its limits are held by tests the project generates.

### Decisions worth knowing

- One verdict per named standard and edition, never "safe", and no listing sought:
  [ADR 0007](docs/adr/0007-definite-verdict-per-standard-and-version.md).
- Where a standard is silent, a named interpretation, and each verdict lists those it rests on:
  [ADR 0014](docs/adr/0014-fill-gaps-with-named-interpretations.md).
- Motion stays in the flash count until a reading keeps what flashes failing:
  [ADR 0140](docs/adr/0140-motion-stays-in-the-flash-count.md).
- A file it finds damaged, or one no tool writes, gets no verdict, with the reason:
  [ADR 0317](docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md).
- One pinned FFmpeg build inside the program, so a file gets the same result in every run:
  [ADR 0024](docs/adr/0024-ffmpeg-built-in-behind-a-small-interface.md).
- No telemetry: [ADR 0033](docs/adr/0033-no-telemetry.md).

[docs/README.md](docs/README.md) indexes every decision record, the analysis model, the standards
digests and the research notes.

## Status

Pre-release. `seizurecheck <file>` decodes a video file or an animated image, analyses it, prints a
pass or a fail per rule set, and writes a JSON and an HTML report on request.

Until version 1.0.0, any minor release may break options, the report, the exit codes or the
library; the changelog lists each breaking change and what to do instead.

No release exists yet. Verdicts from a build on macOS or Windows are not yet compared with Linux
on a native machine; that comparison must pass before the first release
([ADR 0297](docs/adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md)).
The decoder's tests pass on Linux, and [The crates](docs/README.md#the-crates) says what is
unverified on macOS and Windows.

## Contributing

Bug reports and fixes are welcome, above all a video that seizurecheck judges differently from
what a standard's text says. See [CONTRIBUTING.md](CONTRIBUTING.md) for how to report one, how to
claim an issue and how a change is made, [AI_CONTRIBUTION_POLICY.md](AI_CONTRIBUTION_POLICY.md)
for AI-assisted contributions, and [SECURITY.md](SECURITY.md) for reporting a vulnerability
privately.

`ci/run` runs every check CI runs, inside a container, and needs only `podman` or `docker`.
[AGENTS.md](AGENTS.md) and [docs/agents/](docs/agents/) are the working rules, for people and
coding agents alike; [CONTEXT.md](CONTEXT.md) is the glossary, [docs/adr/](docs/adr/) holds the
decisions and [openspec/](openspec/) the specifications.

## Licence

Apache-2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE). The program contains
[FFmpeg](https://ffmpeg.org), under the
[GNU Lesser General Public License, version 2.1 or later](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html).
Its source, with the changes made to it, is on the releases of
[ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static/releases), and
[docs/releasing.md](docs/releasing.md) says how to build seizurecheck with a changed FFmpeg.
