# seizurecheck: find flashes in videos that can trigger seizures

seizurecheck checks a video or an animated image for the flashes, flashing red and striped
patterns that can trigger seizures in people with photosensitive epilepsy (PSE).

- **Reads** a video you exported, such as an MP4 or MOV, or an animated GIF.
- **Gives** a pass or a fail under each of [six published rule sets](#rule-sets), and says where and why it fails.
- **Runs** on your own machine, uploads nothing and sends no telemetry.
- **Costs** nothing: [free and open source](#licence).

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="docs/demo/demo-dark-still.gif">
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/demo/demo-light-still.gif">
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo/demo-dark.gif">
  <img src="docs/demo/demo-light.gif" alt="Terminal recording. seizurecheck checks intro.mp4, a clip in which half the picture and then a red square change once a second: 6 rule sets checked, 0 fail, 6 pass. It checks teaser.mp4, the same picture changing 12.5 times a second: 6 fail, 0 pass, and each rule set names its first failure with its time, the measured value and the limit, for example luminance flashes from 0:01.44 to 0:03.52, at least 7 transitions in one second where the limit is 6. WCAG 2.3.1, the Trace Center proposal and the NHK/JBA guideline, which fail more than once, add how many more failures the report holds. Each run ends with the name of its HTML report. The text of the recording is below the image.">
</picture>

<details>
<summary>Text of the recording</summary>

```text
$ seizurecheck intro.mp4
6 rule sets checked: 0 fail, 6 pass. Exit code 0.

ITU-R BT.1702-3 (11/2023), analysis version 1: pass
Ofcom Guidance Notes, Section 2, Annex 1 (issue of 18 July 2017), analysis version 1: pass
WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1 (text of WCAG 2.2, measured with the current red definition), analysis version 1: pass
ISO 9241-391:2016 (first edition of 1 February 2016), analysis version 1: pass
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
ISO 9241-391:2016 (first edition of 1 February 2016), analysis version 1: fail (1 failure)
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

Before you rely on a result:

- **Motion counts as flashing.** Camera pans and scrolling credits can fail a rule set.
  [How to tell](#when-a-failure-may-come-from-motion).
- **A pass is no promise.** A pass means the video meets that standard's limits as seizurecheck
  measures them. Some people react to video that passes every standard.
  [What a pass does not cover](docs/what-a-pass-does-not-cover.md) lists the known gaps.
- **No release exists yet.** You build it from source. See [Status](#status).

[Choosing a tool](#choosing-a-tool) · [Get started](#get-started) · [Usage](#usage) ·
[What it checks](#what-it-checks) · [Status](#status) · [Licence](#licence) ·
[Contributing](#contributing)

## Choosing a tool

Each cell about another tool comes from that tool's own pages and repository, checked on
2026-12-07, and "Open source" also from a search of GitHub and GitLab; "?" means the pages do not
say. The [sources](docs/research/existing-tools.md#what-a-user-gets-from-each-tool) give each
tool's formats; please [report a cell](https://github.com/martinfrancois/seizurecheck/issues) that is wrong
or out of date.

| Tool | Free | Open source | Runs on | Reads | Rule sets | Pass certificate |
| --- | --- | --- | --- | --- | --- | --- |
| seizurecheck | ✅&nbsp;Yes | ✅&nbsp;Yes | Installed: Linux, macOS, Windows&nbsp;¹ | MP4, MOV, GIF [and&nbsp;more](#get-started) | 6: [WCAG, Trace 2024 proposal, ISO, BT.1702, Ofcom, NHK/JBA](#rule-sets) | ❌&nbsp;No |
| [HardingFPA](https://www.hardingfpa.com/) | ❌&nbsp;No | ❌&nbsp;No | Installed: Windows, macOS | MP4, MOV, AVI, MXF | 3: BT.1702, Ofcom, Japan (NAB) | ✅&nbsp;Yes |
| [PEAT 1.6](https://trace.umd.edu/peat/) | ✅&nbsp;Yes&nbsp;² | ❌&nbsp;No | Installed: Windows | AVI (uncompressed RGB) | 1: WCAG | ❌&nbsp;No |
| [EA IRIS](https://github.com/electronicarts/IRIS) | ✅&nbsp;Yes | ✅&nbsp;Yes | Installed: cross-platform | MP4, AVI (tested) | 0: none named | ❌&nbsp;No |
| [HardingTest.com](https://hardingtest.com/) | ❌&nbsp;No | ❌&nbsp;No | Website (upload) | ? | 3: BT.1702, Ofcom, Japan (NAB) | ✅&nbsp;Yes |
| [OnlineFlashTest.com](https://www.onlineflashtest.com/) | ❌&nbsp;No | ❌&nbsp;No | Website (upload) | MOV, MXF | 1: Ofcom | ✅&nbsp;Yes |
| [Video Audit](https://video-audit.com/free-tool) | ✅&nbsp;Yes&nbsp;³ | ❌&nbsp;No | In the browser, no upload&nbsp;³ | MP4, MOV, WebM +3&nbsp;more | 4: WCAG, Trace 2024 proposal, Ofcom, NHK/JBA | ❌&nbsp;No&nbsp;³ |
| [Flash Lint](https://github.com/rajathtirumangalam/flashlint) | ✅&nbsp;Yes | ✅&nbsp;Yes | In the browser, no upload | What your browser plays | 1: WCAG | ❌&nbsp;No |

¹ Verdicts from a build on macOS or Windows are not yet compared with Linux, see [Status](#status).<br>
² Not for material made commercially for television, film, home entertainment or games.<br>
³ The free tool in the browser. Its cloud tiers, from $29 a month as early access, upload the
video, and the Pro tier adds a pass certificate.

### Where seizurecheck works differently

The evidence for each point is on
[What makes seizurecheck different](docs/what-makes-seizurecheck-different.md).

- A verdict for each named standard and edition, never one overall "safe"
  ([ADR 0007](docs/adr/0007-definite-verdict-per-standard-and-version.md)).
- Each failure names the clause and the measured value against the limit, with time and place.
- Its flash analysis gives the listed verdict on 313 of the Trace Center's 334 listed test videos
  ([How it was tested](#how-it-was-tested)).

### When another tool fits better

No tool's pass is a guarantee: Ofcom calls automatic testing devices ["not a guarantee of
compliance"](https://www.thedpp.com/downloads). Another tool fits better when:

- **You need a result today without installing anything.** [Video Audit's free tool](https://video-audit.com/free-tool) and
  [Flash Lint](https://github.com/rajathtirumangalam/flashlint) run in the browser, and the video stays on your device.
- **You deliver to a UK broadcaster.** [ITV](https://assets.ctfassets.net/870j9u9p7ed7/2OA0ey8lWCqz7Ofk5seQRW/9f7485edc3188709cee3cf8e7b74415c/ITV_AS11_PROGRAMME_DELIVERY_SPECIFICATION_Version_6.4_AUGUST_2024.pdf), for example, asks for a pass certificate from a device
  that meets Ofcom's guidance, such as [HardingFPA](https://www.hardingfpa.com/). seizurecheck is
  not on the [UK list of test devices](https://www.thedpp.com/downloads).
- **You check a live source.** HardingFPA takes live SDI or HDMI; seizurecheck checks files only.

## Get started

No release exists yet, so you build seizurecheck from source, here on Debian or Ubuntu. Steps 1 to
4 took about 2 minutes in a Debian 13 container on 8 processors, downloads included (2026-12-07):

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

Then check your own file, with its name in place of `my-video.mp4`:

```sh
./target/release/seizurecheck my-video.mp4
```

It reads:

- a video you made or exported: MP4 or MOV from a phone, a video editor or a screen recording;
- an animation for a website or a game: GIF, animated WebP, APNG or AVIF;
- other video files, such as WebM, MKV and AVI.

The terminal shows the verdicts, and the HTML report holds the details;
[Reading the output](docs/reading-the-output.md) explains both.

## Usage

The examples write `seizurecheck` for `./target/release/seizurecheck`. Copy the program into a
directory on your PATH to run it by that name from anywhere.

```sh
seizurecheck video.mp4                                   # every rule set, summary on screen, HTML report
seizurecheck --standard wcag-2-3-1,trace-2024 video.mp4  # only these rule sets
seizurecheck --screen-mm 509x286 --viewing-distance-mm 711 video.mp4
seizurecheck --no-html video.mp4                         # no HTML report
seizurecheck --json report.json --html report.html video.mp4
seizurecheck --json - video.mp4 > report.json            # JSON in place of the summary
seizurecheck --from 5:00 --to 5:20 film.mov              # only that time range
seizurecheck --threads 4 video.mp4                       # analyse on 4 threads, same verdicts
```

### What a run writes

- **Summary.** In the terminal: the verdicts, the first failure of each rule set, and what it
  assumed, with the option that changes it.
- **HTML report.** Written to the current folder, or to the temporary folder when the current one
  takes no file ([ADR 0356](docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md)).
  - It never animates ([ADR 0027](docs/adr/0027-command-defaults-exit-codes-and-report.md)).
  - It shows a still frame of every failure
    ([an example](crates/seizurecheck-report/tests/data/example-report.html)).
  - For a PDF, print it from a browser
    ([issue 559](https://github.com/martinfrancois/seizurecheck/issues/559)).
- **JSON report.** Only with `--json`.

### What can change a result

| Condition | What seizurecheck does, and why | Option |
| --- | --- | --- |
| [Screen size](docs/reading-the-output.md#the-viewing-condition) | WCAG and the Trace proposal assume a 1920 by 1080 CSS-pixel display, the Trace Center's test video size; the summary names it ([ADR 0021](docs/adr/0021-viewing-condition-default-with-override.md)). | `--screen-mm`, `--viewing-distance-mm` |
| [Viewing distance](docs/reading-the-output.md#the-viewing-condition) | Patterns are seen from 3.2 to 9 picture heights, the two published for home television; the summary names it ([ADR 0339](docs/adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md)). | `--screen-mm`, `--viewing-distance-mm` |
| [Memory](docs/reading-the-output.md#how-many-threads-the-analysis-takes) | About 2 GB at 1920 by 1080, 8 GB at 3840 by 2160; refuses up front what it estimates cannot fit, warns when it might not ([ADR 0337](docs/adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md)). | `--memory-mb`, fewer rule sets |
| [HDR](docs/what-makes-seizurecheck-different.md) | Measures SDR, PQ and HLG in cd/m2; refuses a colour description it has no model for ([ADR 0075](docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md)). | |
| [Damaged file](docs/reading-the-output.md#a-file-without-errors-is-no-proof-that-it-is-complete) | No verdict for damage it finds, with the reason and the place: a verdict could miss lost pictures ([ADR 0317](docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)). | |
| [Time range](docs/reading-the-output.md#checking-a-time-range) | Checks the whole file; with a range, a pass covers that range only ([ADR 0154](docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md)). | `--from`, `--to` |
| [Interlaced video](docs/reading-the-output.md#interlaced-video-and-field-presentation) | Measures each frame as decoded, both fields woven; measuring fields assumes how a player shows them ([ADR 0264](docs/adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md)). | `--presentation` |

### Options

`seizurecheck --help` prints the same list.

| Option | What it does |
| --- | --- |
| `--standard <ID>` | Check only these [rule sets](#rule-sets). Separate several with commas, or give the option more than once. |
| `--screen-mm <WIDTHxHEIGHT>` | The width and height of the screen's picture in whole millimetres, such as 509x286. Needs `--viewing-distance-mm`. |
| `--viewing-distance-mm <DISTANCE>` | The distance from the viewer's eyes to the screen in whole millimetres. Needs `--screen-mm`. |
| `--html <PATH>` | Write the HTML report to PATH instead of the default name. |
| `--no-html` | Write no HTML report. Can't be given with `--html`. |
| `--json <PATH>` | Write the JSON report to PATH; `-` prints it in place of the summary. |
| `--from <TIME>` | Check from TIME on, written as `90.5`, `1:30.5` or `1:01:30`. |
| `--to <TIME>` | Check up to TIME, written as for `--from`. |
| `--threads <N>` | Analyse on N threads; one per processor by default ([ADR 0125](docs/adr/0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md)). Same verdicts for every N. |
| `--memory-mb <MEGABYTES>` | The memory the analysis may take. By default, what the system has available. |
| `--presentation <MODEL>` | `spatial-bob-repeat` measures each field of [interlaced video](docs/reading-the-output.md#interlaced-video-and-field-presentation). |
| `--help` | Print the help. Takes no other argument, so `--help` given with a file is an error, not a pass ([ADR 0106](docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md)). |
| `--version` | Print the name and version. Takes no other argument. |

### Exit codes

The codes of a run that checks a file:

| Code | Meaning |
| --- | --- |
| 0 | Every rule set you checked passes. With `--from` or `--to`: in that range ([ADR 0154](docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md)). |
| 1 | At least one rule set you checked fails. With `--from` or `--to`: in that range. |
| 2 | No verdict: a file it could not analyse in full, or a run that could not finish; standard error says why ([every case](docs/reading-the-output.md#exit-codes)). Never read as a pass ([ADR 0027](docs/adr/0027-command-defaults-exit-codes-and-report.md)). |

## What it checks

### Rule sets

Pick the rule set your platform, broadcaster or contract names; without one, all six run, each
with its own verdict ([ADR 0027](docs/adr/0027-command-defaults-exit-codes-and-report.md),
[ADR 0007](docs/adr/0007-definite-verdict-per-standard-and-version.md)). All six check luminance and
red flashes, SDR and HDR.

| Identifier | Rule set and edition | Who it is for | Patterns | Also |
| --- | --- | --- | --- | --- |
| `wcag-2-3-1` | [WCAG 2.0, 2.1 and 2.2, Success Criterion 2.3.1](https://www.w3.org/WAI/WCAG22/Understanding/three-flashes-or-below-threshold.html), one check for all three ([ADR 0010](docs/adr/0010-current-editions-only-one-wcag-choice.md)) | Websites and apps; US and EU accessibility rules [point to WCAG](docs/research/sources.md#law-naming-wcag-versions-context-for-the-editions-decision) | ❌&nbsp;No | |
| `trace-2024` | [Trace Center 2024 proposal](https://pmc.ncbi.nlm.nih.gov/articles/PMC11872230/), not a standard | Phones, large screens, HDR and high frame rates ([digest](docs/standards/trace-2024-proposal.md)) | ❌&nbsp;No | |
| `iso-9241-391` | [ISO 9241-391:2016](https://www.iso.org/standard/56350.html), first edition of 1 February 2016 | Any screen content; it names games ([digest](docs/standards/iso-9241-391-2016.md)) | ✅&nbsp;Yes | Extended-flashing warning&nbsp;¹ |
| `itu-r-bt1702-3` | [ITU-R BT.1702-3](https://www.itu.int/rec/R-REC-BT.1702/en) (11/2023) | Television; UK delivery rules accept it ([digest](docs/standards/itu-r-bt-1702-3.md)) | ✅&nbsp;Yes | Extended-flashing warning&nbsp;¹ |
| `ofcom-annex-1` | [Ofcom Guidance Notes, Section 2, Annex 1](https://www.ofcom.org.uk/siteassets/resources/documents/tv-radio-and-on-demand/broadcast-guidance/programme-guidance/broadcast-code-guidance/section-2-guidance-notes.pdf), issue of 18 July 2017 | UK television ([digest](docs/standards/ofcom-annex-1-2017.md)) | ✅&nbsp;Yes | Extended-flashing warning&nbsp;¹ |
| `nhk-jba-2020` | [NHK/JBA guideline](https://j-ba.or.jp/stance/jba103852.html), revision of 1 April 2020 | Japanese television, animation included ([digest](docs/standards/nhk-jba-2020.md)) | ✅&nbsp;Yes | Scene changes |

¹ When flashing near the limit fills 80% of any five seconds; it changes no verdict
([ADR 0035](docs/adr/0035-extended-flashing-is-a-warning.md)).

### Limits

[What a pass does not cover](docs/what-a-pass-does-not-cover.md) lists every known case where a
pass can be wrong. For now, seizurecheck leaves out
([ADR 0026](docs/adr/0026-version-1-scope-files-in-verdicts-out.md)):

- Flashes on a moving object: it compares each pixel with itself and follows no object. Every
  report names this case ([ADR 0159](docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md)).
- Live sources: screen capture, streams and cameras.
- Games and apps while they run.
- Still images and audio.
- Fixing a video, and a graphical front end.

### When a failure may come from motion

When an edge moves, the pixels it crosses turn brighter and darker as in a flash, so a pan or
scrolling credits can fail. Every way to tell the two apart that was tried also let some flashing
pass ([issue 37](https://github.com/martinfrancois/seizurecheck/issues/37),
[ADR 0140](docs/adr/0140-motion-stays-in-the-flash-count.md)).

To tell:

1. Look for `motion-counts-as-flashing` on a luminance flash failure: seizurecheck adds it when
   the failure looks like motion
   ([ADR 0158](docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md)).
2. Open the still frames of that failure in the HTML report.
3. If the picture only moves and no area turns bright and dark in place, the failure may come
   from motion alone. [More on the note](docs/reading-the-output.md#when-a-failure-may-come-from-motion).

### How it was tested

- **The Trace Center's [test videos](https://github.com/traceRERC/pse-test-media).** On 313 of the 334 with listed flash verdicts, the flash
  analysis gives the listed verdict.
  [Reference dispositions](docs/reference-set/trace-disagreements.md) give the evidence for the
  other 21.
- **Two broadcasts Ofcom ruled on.** The maintainer's recordings of both get the
  Ofcom fail that [bulletin 178](https://www.ofcom.org.uk/siteassets/resources/documents/about-ofcom/bulletins/broadcast-bulletins/archive/obb178/obb178.pdf?v=332668)
  and [bulletin 287](https://www.ofcom.org.uk/__data/assets/pdf_file/0020/51662/issue_287.pdf)
  record ([what this shows and what it does not](docs/adr/0347-the-recordings-the-owner-holds-complete-the-broadcast-gate-for-the-first-release.md)).
- **NHK/JBA.** No published test videos exist; tests the project generates hold its limits.

## Status

- **No release yet.** You build from source ([Get started](#get-started)).
- **Linux only compared so far.** Verdicts from macOS and Windows builds are not yet compared with
  Linux on a native machine
  ([ADR 0297](docs/adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md)).
- **Breaking changes until 1.0.0.** Any minor release may change options, the report, the exit
  codes or the library; the changelog lists each change and what to do instead
  ([ADR 0357](docs/adr/0357-breaking-changes-stay-allowed-until-1-0-0.md)).

## Licence

- seizurecheck: Apache-2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE).
- The [FFmpeg](https://ffmpeg.org) inside the program:
  [LGPL 2.1 or later](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html). Its source with
  the changes is on the releases of
  [ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static/releases);
  [docs/releasing.md](docs/releasing.md) says how to build seizurecheck with a changed FFmpeg.

## Contributing

Bug reports and fixes are welcome, above all a video that seizurecheck judges differently from
what a standard's text says. [CONTRIBUTING.md](CONTRIBUTING.md) says how; report a vulnerability
privately through [SECURITY.md](SECURITY.md).
