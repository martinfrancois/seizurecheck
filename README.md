# seizurecheck: find flashes in videos that can trigger seizures

seizurecheck checks a video or an animated image for the flashes, flashing red and striped
patterns that can trigger seizures in people with photosensitive epilepsy (PSE). Check a video
you exported, such as an MP4 or MOV, before you post it, or an animation for a website or a
game: it runs on your own machine, uploads nothing, is free and open source, and gives a pass
or a fail for each of six published rule sets.

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="docs/demo/demo-dark-still.gif">
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/demo/demo-light-still.gif">
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo/demo-dark.gif">
  <img src="docs/demo/demo-light.gif" alt="Terminal recording. seizurecheck checks intro.mp4, a clip in which half the picture and then a red square change once a second: 6 rule sets checked, 0 fail, 6 pass. It checks teaser.mp4, the same picture changing 12.5 times a second: 6 fail, 0 pass, and each rule set names its first failure with its time, the measured value and the limit, for example luminance flashes from 0:01.44 to 0:03.52, at least 7 transitions in one second where the limit is 6. WCAG 2.3.1, the Trace Center proposal and the NHK/JBA guideline, which fail more than once, add how many more failures the report holds. Each run ends with the name of its HTML report. The text of the recording is below the image.">
</picture>

The recording shows the terminal only, never the clips, and seizurecheck passes it under every
rule set. Both clips are in `docs/demo`; play only `intro.mp4`.

<details>
<summary>Text of the recording</summary>

```text
$ seizurecheck intro.mp4
6 rule sets checked: 0 fail, 6 pass. Exit code 0.

ITU-R BT.1702-3 (11/2023), analysis version 1: pass
Ofcom Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), analysis version 1: pass
WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1 (text of WCAG 2.2, measured with the current red definition), analysis version 1: pass
ISO 9241-391 (provisional, from the 2014 draft ISO/DIS 9241-391), analysis version 1: pass, provisional
Trace Center 2024 proposal (proposal of 17 December 2024, not a standard), analysis version 1: pass
NHK/JBA guideline (revision of 1 April 2020), analysis version 1: pass

Two transitions, one up and one down in luminance or into and out of saturated red, make one flash.
Assumed: the video fills a 1920 x 1080 CSS-pixel display; patterns are seen from 3.2 to 9 picture heights.
To check your own screen, add --screen-mm <width>x<height> --viewing-distance-mm <distance>, in mm.

The verdicts rest on 51 interpretations of the standards; the reports list each with its lenient reading.
seizurecheck does not check flashes on a moving object yet, so a pass says nothing about them.

Limits of a pass: https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md
How to read this: https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md
Full report:      intro.mp4.seizurecheck.html
$ seizurecheck teaser.mp4
6 rule sets checked: 6 fail, 0 pass. Exit code 1.

ITU-R BT.1702-3 (11/2023), analysis version 1: fail (1 failure)
  Luminance flashes, 0:01.44 to 0:03.52, Annex 1, Guideline 1:
    at least 7 transitions in one second (the limit is 6; more than 6 fails)
    Flash area: 56.2% of the frame (the limit is 25%; more than 25% fails)
Ofcom Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), analysis version 1: fail (1 failure)
  Luminance flashes, 0:01.44 to 0:03.52, Annex 1, paragraph 3.1.1:
    at least 7 transitions in one second (the limit is 6; more than 6 fails)
    Flash area: 56.2% of the frame (the limit is 25%; more than 25% fails)
WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1 (text of WCAG 2.2, measured with the current red definition), analysis version 1: fail (2 failures)
  Luminance flashes, 0:01.44 to 0:04.96, general flash and red flash thresholds:
    at least 7 transitions in one second (the limit is 6; more than 6 fails)
    Flash area: 100% of a 22 x 17 pixel window at column 0, row 0 (the limit is 25%; more than 25% fails)
  and 1 more failure: see the report.
ISO 9241-391 (provisional, from the 2014 draft ISO/DIS 9241-391), analysis version 1: fail, provisional (1 failure)
  Luminance flashes, 0:01.44 to 0:03.52, 5.2.1:
    at least 7 transitions in one second (the limit is 6; more than 6 fails)
    Flash area: 56.2% of the frame (the limit is 25%; more than 25% fails)
Trace Center 2024 proposal (proposal of 17 December 2024, not a standard), analysis version 1: fail (2 failures)
  Luminance flashes, 0:01.44 to 0:04.96, main provision, luminance transitions:
    at least 7 transitions in one second (the limit is 6; more than 6 fails)
    Flash area: 56.2% of the frame (fails when any pixel exceeds the count)
  and 1 more failure: see the report.
NHK/JBA guideline (revision of 1 April 2020), analysis version 1: fail (3 failures)
  Luminance flashes, 0:01.44 to 0:03.52, rule 1 (3):
    Limit: the strength of the relaxed tier, a run of more than 40 cd/m2
    at least 7 transitions in one second (the limit is 6; more than 6 fails)
    Area with a stronger run: 55.4% of the frame (the limit is 25%; more than 25% fails)
  and 2 more failures: see the report.

Two transitions, one up and one down in luminance or into and out of saturated red, make one flash.
Assumed: the video fills a 1920 x 1080 CSS-pixel display; patterns are seen from 3.2 to 9 picture heights.
To check your own screen, add --screen-mm <width>x<height> --viewing-distance-mm <distance>, in mm.

The verdicts rest on 52 interpretations of the standards; the reports list each with its lenient reading.
seizurecheck does not check flashes on a moving object yet, so a pass says nothing about them.

Limits of a pass: https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md
How to read this: https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md
Full report:      teaser.mp4.seizurecheck.html
```

</details>

Once built ([Get started](#get-started)), one command checks a file:

```sh
./target/release/seizurecheck my-video.mp4
```

Three things to know before you rely on a result:

- **Motion counts as flashing.** Camera pans and scrolling credits can fail a rule set.
  [When a failure may come from motion](#when-a-failure-may-come-from-motion) says how to tell.
- **A pass is no promise.** A pass means the video meets that standard's limits as seizurecheck
  measures them. Some people react to video that passes every standard.
  [What a pass does not cover](docs/what-a-pass-does-not-cover.md) lists the known gaps.
- **No release exists yet.** You build it from source, and builds on macOS and Windows are not
  yet compared with Linux. See [Status](#status).

[Why seizurecheck](#why-seizurecheck-and-when-another-tool-fits-better) ·
[Get started](#get-started) · [Usage](#usage) · [Options](#options) ·
[What it checks and what it does not](#what-it-checks-and-what-it-does-not) ·
[Status](#status) · [Contributing](#contributing) · [Licence](#licence)

## Why seizurecheck, and when another tool fits better

If you have a video and want to know whether it could trigger seizures, this table puts the
tools you may come across side by side. Each cell about another tool is a fact from that tool's
own page, checked on 2026-12-07. [What a user gets from each
tool](docs/research/existing-tools.md#what-a-user-gets-from-each-tool) has the sources, the
prices and the file formats. If a cell is wrong or out of date, please
[open an issue](https://github.com/martinfrancois/seizurecheck/issues).

| Tool | Free | Open source | Video stays local | No install | Runs on | Rule sets | Pass certificate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **seizurecheck** | ✅&nbsp;Yes | ✅&nbsp;Yes | ✅&nbsp;Yes | ❌&nbsp;No | Linux, macOS, Windows&nbsp;¹ | [6](#rule-sets) | ❌&nbsp;No |
| [HardingFPA](https://www.hardingfpa.com/) | ❌&nbsp;No | ? | ✅&nbsp;Yes | ❌&nbsp;No | Windows, macOS | Ofcom, NAB, BT.1702 | ✅&nbsp;Yes |
| [HardingTest.com](https://hardingtest.com/) | ❌&nbsp;No | ? | ❌&nbsp;No | ✅&nbsp;Yes | Online service | Ofcom, NAB, BT.1702 | ✅&nbsp;Yes |
| [OnlineFlashTest.com](https://www.onlineflashtest.com/) | ❌&nbsp;No | ? | ❌&nbsp;No | ✅&nbsp;Yes | Online service | Ofcom | ✅&nbsp;Yes |
| [PEAT 1.6](https://trace.umd.edu/peat/) | ✅&nbsp;Yes&nbsp;² | ❌&nbsp;No | ✅&nbsp;Yes | ❌&nbsp;No | Windows | WCAG 2.0 | ? |
| [EA IRIS](https://github.com/electronicarts/IRIS) | ✅&nbsp;Yes | ✅&nbsp;Yes | ✅&nbsp;Yes | ❌&nbsp;No | Cross-platform | None named | ❌&nbsp;No |
| [Flash Lint](https://github.com/rajathtirumangalam/flashlint) | ✅&nbsp;Yes | ✅&nbsp;Yes | ✅&nbsp;Yes | ✅&nbsp;Yes | Browser | WCAG | ? |
| [Video Audit](https://video-audit.com/free-tool) | ✅&nbsp;Yes&nbsp;³ | ❌&nbsp;No | ✅&nbsp;Yes&nbsp;³ | ✅&nbsp;Yes | Browser | WCAG, Ofcom, Trace24 proposal, NHK/JBA | ❌&nbsp;No&nbsp;³ |

✅ Yes, ❌ No, ? = not stated on the tool's own page, as of 2026-12-07. "Video stays local" means
the video is not uploaded.<br>
¹ Verdicts from a build on macOS or Windows are not yet compared with Linux, see [Status](#status).<br>
² Not for material made commercially for television, film, home entertainment or games.<br>
³ The free tool in the browser. Its cloud tiers, from $29 a month as early access, upload the
video, and the Pro tier adds a pass certificate.

Where seizurecheck works differently, with the evidence on
[What makes seizurecheck different](docs/what-makes-seizurecheck-different.md):

- One verdict per named standard and edition, listing the interpretations it relied on.
- Each failure names the clause and the measured value against the limit, with time and place.
- Flashes measured on the pixels that flash, timed by the file's timestamps, HDR included.
- Its flash analysis gives the listed verdict on 313 of the Trace Center's 334 listed test videos
  ([How it was tested](#how-it-was-tested)).

Another tool fits better when:

- **You deliver to a UK broadcaster:** ITV, for example, asks for a pass certificate from a device
  that meets Ofcom's guidance, such as HardingFPA; seizurecheck is not on the UK list of test
  devices ([ADR 0007](docs/adr/0007-definite-verdict-per-standard-and-version.md)).
- **You need a result today without installing anything:** Video Audit's free tool and Flash Lint
  run in the browser, and the video stays on your device.
- **You need to check a live source:** HardingFPA takes live SDI or HDMI; seizurecheck checks
  files only.

No tool's pass is a guarantee: the UK list of test devices says that Ofcom has stated that
automatic testing devices are "not a guarantee of compliance".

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

# 5. Your first verdict, on a short clip that passes every rule set
./target/release/seizurecheck docs/demo/intro.mp4
```

In a clean Debian 13 container on 8 processors, steps 1 to 4 took about 2 minutes, downloads
included (measured on 2026-12-07). On another system you need [rustup](https://rustup.rs), a C
compiler for linking, and libclang, `curl` and `tar` with xz support for the FFmpeg libraries.

Then check your own file, with its name in place of the one shown. A video you made or exported, such as an MP4 or MOV from a phone, a
video editor or a screen recording:

```sh
./target/release/seizurecheck my-video.mov
```

An animation for a website or a game, such as a GIF:

```sh
./target/release/seizurecheck animation.gif
```

It reads other video files the same way, such as WebM, MKV and AVI, and animated WebP, APNG and
AVIF sequences.

The exit code is 0 when every rule set passes, 1 when at least one fails, and 2 when there is no
verdict. [Reading the output](docs/reading-the-output.md) explains the summary, the reports and
what a verdict does and does not mean.

## Usage

```sh
seizurecheck video.mp4                                   # every rule set, summary on screen, HTML report
seizurecheck --standard itu-r-bt1702-3,wcag-2-3-1 video.mp4
seizurecheck --screen-mm 509x286 --viewing-distance-mm 711 video.mp4
seizurecheck --json report.json --html report.html video.mp4
seizurecheck --json - video.mp4 > report.json            # JSON in place of the summary
seizurecheck --no-html video.mp4                         # no HTML report
seizurecheck --from 5:00 --to 5:20 film.mov               # only that time range
seizurecheck --threads 4 video.mp4                       # analyse on 4 threads, same verdicts
```

The examples write `seizurecheck` for the program. After the build it is
`./target/release/seizurecheck`; copy it into a directory on your PATH to run it from anywhere.

The summary leaves the details to the HTML report, so a run writes it without being asked
([ADR 0356](docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md)). It goes to
`video.mp4.seizurecheck.html` in the current folder, because the video's folder may not take a
file, or to the temporary folder when the current one takes none, and the summary's last line
says where.
Print it from a browser to get a PDF
([issue 559](https://github.com/martinfrancois/seizurecheck/issues/559)). `--no-html` writes none.

The input is a video file or an animated image; [Get started](#get-started) names the common
formats. The output is a summary, a JSON report and a self-contained HTML report that never
animates, so that reading it is no hazard itself
([ADR 0027](docs/adr/0027-command-defaults-exit-codes-and-report.md)), with a still frame of
every failure:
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
| `--html <PATH>` | Write the HTML report to PATH. Without it, and unless `--json -` is given, a run writes it as FILE's name followed by `.seizurecheck.html` in the current folder, or in the temporary folder. |
| `--no-html` | Write no HTML report. Can't be given with `--html`. |
| `--from <TIME>` | Check only the part of the file from TIME on, written as `90.5`, `1:30.5` or `1:01:30`. The verdicts then cover that part only. |
| `--to <TIME>` | Check only the part of the file up to TIME, written as for `--from`. |
| `--threads <N>` | Analyse each frame on N threads. Without it, one per processor ([ADR 0125](docs/adr/0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md)). The verdicts are the same for every N. |
| `--memory-mb <MEGABYTES>` | The memory the analysis may take. Without it, the memory the system has available. |
| `--presentation <MODEL>` | `spatial-bob-repeat`: measure each field of interlaced video, see [Interlaced video](docs/reading-the-output.md#interlaced-video-and-field-presentation). |
| `--help` | Print the help. Takes no other argument, so that it never exits with 0 having checked nothing ([ADR 0106](docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md)). |
| `--version` | Print the name and version. Takes no other argument. |

### Rule sets

| Identifier | Standard | Edition | Note |
| --- | --- | --- | --- |
| `itu-r-bt1702-3` | ITU-R BT.1702 | BT.1702-3 (11/2023) | |
| `ofcom-annex-1` | Ofcom Guidance Notes, Section 2, Annex 1 | Issue of 18 July 2017 | |
| `wcag-2-3-1` | WCAG Success Criterion 2.3.1 | One check for WCAG 2.0, 2.1 and 2.2 | The binding text is the same in all three ([ADR 0010](docs/adr/0010-current-editions-only-one-wcag-choice.md)) |
| `iso-9241-391` | ISO 9241-391 | Provisional | Built from the 2014 draft and secondary sources, because the published 2016 text has not been read |
| `trace-2024` | Trace Center guidelines | 2024 proposal | A proposal, not a standard |
| `nhk-jba-2020` | NHK/JBA guideline | Revision of 1 April 2020 | |

Which to choose: the one your platform, broadcaster or contract names. Without one, check all
six, which is the default so that one command gives every verdict
([ADR 0027](docs/adr/0027-command-defaults-exit-codes-and-report.md)). Read each verdict on its
own: there is no verdict across rule sets
([ADR 0007](docs/adr/0007-definite-verdict-per-standard-and-version.md)).

### Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Every rule set you checked passes. |
| 1 | At least one rule set you checked fails. |
| 2 | No verdict: the file could not be analysed in full, for example because it is damaged, or the command could not finish what you asked for. Standard error says why. |

Code 2 is a code of its own so that a file seizurecheck could not read never passes an automated
check ([ADR 0027](docs/adr/0027-command-defaults-exit-codes-and-report.md)). With `--from` or
`--to`, codes 0 and 1 speak of the time range only, not of the file
([ADR 0154](docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md)).
[Exit codes](docs/reading-the-output.md#exit-codes) lists every case of code 2.

### What to pay attention to

- **Screen size and distance.** WCAG and the Trace Center proposal limit flashes to a quarter of a
  10 degree field of view, so their verdicts assume a viewing condition: by default the video
  fills a display of 1920 by 1080 CSS pixels, the size the Trace Center's WCAG test videos use
  and its proposal works out its window for
  ([ADR 0021](docs/adr/0021-viewing-condition-default-with-override.md)). State your screen and
  distance with `--screen-mm` and `--viewing-distance-mm`, and they replace the default.
  [The viewing condition](docs/reading-the-output.md#the-viewing-condition) has the details.
- **Memory for large frames.** seizurecheck counts an analysis under all six rule sets as holding
  about 950 bytes per pixel of the frame at up to 60 frames per second: about 2 GB for 1920 by
  1080 and 8 GB for 3840 by 2160 video. Before it starts, it compares that with the memory the
  system has available and gives no verdict when it does not fit
  ([ADR 0337](docs/adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md)).
  For video that flashes over the whole frame it estimates about 1,415 bytes per pixel, 11.9 GB
  at 3840 by 2160; when only that does not fit, the analysis starts and seizurecheck first warns
  that the system may end it without a verdict or a message. `--memory-mb` sets the memory it may
  take instead, and fewer rule sets need less. [How many threads the analysis takes](docs/reading-the-output.md#how-many-threads-the-analysis-takes)
  has the measurements.
- **Damaged files.** seizurecheck refuses a file it finds damaged, and a file it cannot read
  correctly, with the reason and the place, and exit code 2, because a verdict on it could miss
  pictures that were lost or judge pictures a player does not show
  ([ADR 0317](docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).
  A file cut at a frame boundary can look whole:
  [a file without errors is no proof that it is complete](docs/reading-the-output.md#a-file-without-errors-is-no-proof-that-it-is-complete).
- **Interlaced video.** By default seizurecheck measures an interlaced frame as decoded, both
  fields woven into one picture, and never sees a change from one field to the other.
  `--presentation spatial-bob-repeat` measures the fields of the files it supports; it is an
  option because it assumes how a player shows them
  ([ADR 0264](docs/adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md)),
  see [Interlaced video](docs/reading-the-output.md#interlaced-video-and-field-presentation).
- **HDR.** seizurecheck measures SDR, PQ and HLG content in cd/m2 under each rule set's model,
  and refuses a colour description it has no model for
  ([ADR 0075](docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md)).
  [Colour as the file describes it](docs/what-makes-seizurecheck-different.md) has the details.
- **A time range is not the file.** With `--from` or `--to`, a pass covers that range only.
  [Checking a time range](docs/reading-the-output.md#checking-a-time-range) explains the margins
  it reads around the range.

## What it checks and what it does not

It checks luminance flashes and red flashes on SDR and HDR (PQ and HLG) content against ITU-R
BT.1702-3, Ofcom's Guidance Notes Section 2 Annex 1, WCAG Success Criterion 2.3.1, the Trace
Center 2024 proposal, the NHK/JBA guideline and, provisionally, ISO 9241-391, with the kind, the
time span, the area, the limit and the place of every failure. The NHK/JBA guideline also limits
scene changes, and a pass that needed the relaxed tier of its rule 1 (3) gets a warning
([ADR 0087](docs/adr/0087-a-failure-names-the-limit-it-breaks-and-a-pass-through-a-tier-is-a-warning.md)).
Under ITU-R BT.1702-3, Ofcom and ISO 9241-391, frames near the limit that fill at least 80% of a
five-second span get an extended-flashing warning, which changes no verdict
([ADR 0035](docs/adr/0035-extended-flashing-is-a-warning.md)).
The analysis also checks regular patterns, such as stripes, rings and fences, against the
pattern rules of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline, and reports each
pattern failure and pattern warning. WCAG and the Trace Center proposal have no pattern rule.

It does not check flashes on a moving object: it compares each pixel with itself from one frame
to the next and follows no object. Every report names this case, because a pass can miss it
([ADR 0159](docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md)).
[What a pass does not cover](docs/what-a-pass-does-not-cover.md) lists every known case where
seizurecheck can pass what a stricter reading of a standard would fail, or judges other pictures
than a player shows.

What it is not, for now: seizurecheck does not fix videos. It does not check live sources such as
screen capture, streams or cameras, and it does not test games or apps. It has no graphical front
end. It ignores audio and does not check still images
([ADR 0026](docs/adr/0026-version-1-scope-files-in-verdicts-out.md)).

### When a failure may come from motion

seizurecheck counts motion as flashing. When an edge moves, the pixels it crosses turn brighter and
darker as they would in a flash, so harmless camera motion, pans and scrolling credits can fail a
rule set. Seven attempts to tell motion from flashing were measured, and none was adopted, because
each could let flashing content pass ([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)).
A luminance flash failure with at least as many transitions as a box of the frame has pixels, of
which at least an eighth balance as motion makes them, names the interpretation
`motion-counts-as-flashing`
([ADR 0158](docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md)).
The still frames of the HTML report let you judge it: if the picture only moves and no area turns
bright and dark in place, the failure may come from motion alone. [When a failure may come from motion](docs/reading-the-output.md#when-a-failure-may-come-from-motion)
explains the note.

### How it was tested

The `seizurecheck-testgen` crate renders the Trace Center's 346 test videos to frames in memory,
with the expected verdict of each
([ADR 0041](docs/adr/0041-render-trace-definitions-in-rust-and-check-them-against-traces-generator.md)).
Of the 334 videos for the five rule sets they list, the flash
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
verify the regulator's exact failure timing
([ADR 0347](docs/adr/0347-the-recordings-the-owner-holds-complete-the-broadcast-gate-for-the-first-release.md)).
No published test videos exist for the NHK/JBA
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
pass or a fail per rule set, writes an HTML report, and a JSON report on request.

Until version 1.0.0, any minor release may break options, the report, the exit codes or the
library; the changelog lists each breaking change and what to do instead
([ADR 0357](docs/adr/0357-breaking-changes-stay-allowed-until-1-0-0.md)).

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
