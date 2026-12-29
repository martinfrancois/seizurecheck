# seizurecheck: find flashes in videos that can trigger seizures

seizurecheck checks a video or an animated image for the flashes, flashing red and striped
patterns that can trigger seizures in people with photosensitive epilepsy (PSE).

- **Reads** a video you exported, such as an MP4 or MOV, or an animated GIF.
- **Gives** a pass or a fail under each of [six published rule sets](#rule-sets), and says where and why it fails.
- **Fast:** checks a two-hour 1080p film across all rule sets in about 16 minutes (7.6× real time, 191 fps, on 24 cores; [how long a film takes](#how-long-a-film-takes)).
- **Runs** on your own machine, uploads nothing and sends no telemetry.
- **Costs** nothing: [free and open source](#licence).

**Passes**

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="docs/demo/pass-dark-still.gif">
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/demo/pass-light-still.gif">
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo/pass-dark.gif">
  <img src="docs/demo/pass-light.gif" alt="Terminal recording. seizurecheck checks intro.mp4, a clip in which half the picture and then a red square change once a second. It passes 6 of 6 rule sets with exit code 0, and lists each rule set with a green tick and the word pass. Then it names its HTML report. The text of both recordings is below the images.">
</picture>

**Fails**

<picture>
  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: dark)" srcset="docs/demo/fail-dark-still.gif">
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/demo/fail-light-still.gif">
  <source media="(prefers-color-scheme: dark)" srcset="docs/demo/fail-dark.gif">
  <img src="docs/demo/fail-light.gif" alt="Terminal recording. seizurecheck checks teaser.mp4, a clip that changes 12.5 times a second. It fails 6 of 6 rule sets with exit code 1. Each rule set, marked with a red cross and the word fail, gives the time span of its first failure, what failed, and each measured value with its limit, such as 13 transitions a second where the maximum is 6. Three of them say how many more failures the report holds. Then it names its HTML report. The text of both recordings is below the images.">
</picture>

<details>
<summary>Text of the recordings</summary>

```text
$ seizurecheck intro.mp4
✔ Passes 6 of 6 rule sets  exit code 0

✔ WCAG 2.2 SC 2.3.1    pass
✔ Trace 2024 proposal  pass
✔ ISO 9241-391:2016    pass
✔ ITU-R BT.1702-3      pass
✔ Ofcom 2017           pass
✔ NHK/JBA 2020         pass

Video        125 frames over 0:05.00, 128×72, 25 fps, progressive, h264 in mov,mp4,m4a,3gp,3g2,mj2
Screen       assumed 1920×1080 full screen, patterns seen from 3–9 screen heights away
             set yours (example): --screen 23in --distance 71cm
Not checked  some flashes on an object that moves across the picture; a pass says nothing about them
             https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md
Report       intro.mp4.seizurecheck.html
Help         https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md
```

```text
$ seizurecheck teaser.mp4
✘ Fails 6 of 6 rule sets                                                              exit code 1

✘ WCAG 2.2 SC 2.3.1    fail  0:01.44–0:04.96  luminance flashes: 13 transitions a second (max 6),
                                              100% of a 23×18 px window (max 23.369565%)
                                              frames 36–124 (89 frames)  +1 more failure
✘ Trace 2024 proposal  fail  0:01.44–0:04.96  luminance flashes: 13 transitions a second (max 6),
                                              56.2% of the frame (any pixel over the count fails)
                                              frames 36–124 (89 frames)  +1 more failure
✘ ISO 9241-391:2016    fail  0:01.44–0:03.52  luminance flashes: 13 transitions a second (max 6),
                                              56.2% of the frame (max 25%)
                                              frames 36–88 (53 frames)
✘ ITU-R BT.1702-3      fail  0:01.44–0:03.52  luminance flashes: 13 transitions a second (max 6),
                                              56.2% of the frame (max 25%)
                                              frames 36–88 (53 frames)
✘ Ofcom 2017           fail  0:01.44–0:03.52  luminance flashes: 13 transitions a second (max 6),
                                              56.2% of the frame (max 25%)
                                              frames 36–88 (53 frames)
✘ NHK/JBA 2020         fail  0:01.44–0:03.52  luminance flashes (relaxed tier): 13 transitions a
                                              second (more than 6), runs of more than 40 cd/m2 on
                                              55.4% of the frame (max 25%)
                                              frames 36–88 (53 frames)  +3 more failures

Video        125 frames over 0:05.00, 128×72, 25 fps, progressive, h264 in mov,mp4,m4a,3gp,3g2,mj2
Screen       assumed 1920×1080 full screen, patterns seen from 3–9 screen heights away
             set yours (example): --screen 23in --distance 71cm
Not checked  some flashes on an object that moves across the picture; a pass says nothing about them
             https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md
Report       teaser.mp4.seizurecheck.html
Help         https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md
```

</details>

Once [installed](#get-started), check a video in a terminal.

```sh
seizurecheck my-video.mp4
```

Before you rely on a result:

- **Motion counts as flashing.** Camera pans and scrolling credits can fail a rule set.
  [How to tell](#when-a-failure-may-come-from-motion).
- **A pass is no promise.** A pass means the video meets that standard's limits as seizurecheck
  measures them. Some people react to video that passes every standard.
  [What a pass does not cover](docs/what-a-pass-does-not-cover.md) lists the known gaps.
- **Check the edited video.** A filter designed to reduce flashing
  [can leave the same flash failures in place](https://github.com/martinfrancois/seizurecheck/issues/470).
  The HTML report links each failure and warning to [what to change](docs/fixing-a-failure.md).

[Choosing a tool](#choosing-a-tool) · [Get started](#get-started) · [Usage](#usage) ·
[What it checks](#what-it-checks) · [Status](#status) · [Licence](#licence) ·
[Contributing](#contributing)

## Choosing a tool

Each cell about another tool comes from that tool's own pages and repository, checked on
2026-12-18, and "Open source" also from a search of GitHub and GitLab. The [sources](docs/research/existing-tools.md#what-a-user-gets-from-each-tool) give each
tool's formats; please [report a cell](https://github.com/martinfrancois/seizurecheck/issues) that is wrong
or out of date.

Bold marks every Yes, the widest platform coverage and the most rule sets.

| Tool | Free | Open source | Runs on | Reads | Rule sets | Pass certificate |
| --- | --- | --- | --- | --- | --- | --- |
| seizurecheck | **✅&nbsp;Yes** | **✅&nbsp;Yes** | Installed: Linux, macOS, Windows | MP4, MOV, MKV, WebM, AVI, MXF, GIF [and&nbsp;more](#what-it-reads) | **6: [WCAG, Trace 2024 proposal, ISO, BT.1702, Ofcom, NHK/JBA](#rule-sets)** | ❌&nbsp;No |
| [HardingFPA](https://www.hardingfpa.com/) | ❌&nbsp;No | ❌&nbsp;No | Installed: Windows, macOS | MP4, MOV, AVI, MXF | 3: BT.1702, Ofcom, Japan (NAB)&nbsp;³ | **✅&nbsp;Yes** |
| [PEAT 1.6](https://trace.umd.edu/peat/) | **✅&nbsp;Yes**&nbsp;¹ | ❌&nbsp;No | Installed: Windows | AVI, uncompressed or with a codec installed on the computer | 1: WCAG | ❌&nbsp;No |
| [EA IRIS](https://github.com/electronicarts/IRIS) | **✅&nbsp;Yes** | **✅&nbsp;Yes** | Installed: cross-platform | None named; its tests use MP4, AVI | 0: none named | ❌&nbsp;No |
| [HardingTest.com](https://hardingtest.com/) | ❌&nbsp;No | ❌&nbsp;No | **Website (upload)** | MP4, MOV, MXF, AVI, MKV, [10&nbsp;more under Accepted Formats, no&nbsp;AV1](https://hardingtest.com/sign-up) | 3: BT.1702, Ofcom, Japan (NAB)&nbsp;³ | **✅&nbsp;Yes** |
| [OnlineFlashTest.com](https://www.onlineflashtest.com/) | ❌&nbsp;No | ❌&nbsp;No | **Website (upload)** | MXF, MOV, [others through FFmpeg or DirectShow](https://www.onlineflashtest.com/AcceptedFormats.aspx) | 1: Ofcom | **✅&nbsp;Yes** |
| [Video Audit](https://video-audit.com/free-tool) | **✅&nbsp;Yes**&nbsp;² | ❌&nbsp;No | **In the browser, no upload**&nbsp;² | MP4, MOV, WebM, MKV, AVI, M4V | 4: WCAG, Trace 2024 proposal, Ofcom, NHK/JBA | ❌&nbsp;No&nbsp;² |
| [Flash Lint](https://github.com/rajathtirumangalam/flashlint) | **✅&nbsp;Yes** | **✅&nbsp;Yes** | **In the browser, no upload** | What your browser plays | 1: WCAG | ❌&nbsp;No |

¹ Not for material made commercially for television, film, home entertainment or games.<br>
² The free tool in the browser; its [pricing page](https://video-audit.com/pricing#plans) lists
fewer rule sets for it: WCAG, Trace 2024 proposal and part of Ofcom. Its cloud tiers, from $29 a
month as early access, upload the video, and the Pro tier adds a pass certificate.<br>
³ Harding's "Japan (NAB)" is the 2006 edition of the NHK/JBA guideline. NAB was the
[former English name](https://web.archive.org/web/20240527221510/https://www.abu.org.my/portfolio-item/the-japan-commercial-broadcasters-association/)
of the Japan Commercial Broadcasters Association (JBA, 日本民間放送連盟), which publishes the
guideline with NHK. seizurecheck checks the 2020 revision, which adds a reading for HDR video.

### Where seizurecheck works differently

The evidence for each point is on
[What makes seizurecheck different](docs/what-makes-seizurecheck-different.md).

- A verdict for each named standard and edition, never one overall "safe"
  ([ADR 0007](docs/adr/0007-definite-verdict-per-standard-and-version.md)).
- Each failure names the clause and the measured value against the limit, with time and place.
- Its flash analysis gives the listed verdict on 317 of the Trace Center's 334 listed test videos
  ([How it was tested](#how-it-was-tested)).

### When another tool fits better

No tool's pass is a guarantee. The UK broadcasters' list of test devices notes: ["Ofcom has stated
that use of automatic testing devices is not a guarantee of compliance with the Broadcasting
Code"](https://clearcast.co.uk/wp-content/uploads/2024/02/DPP-Supplement-PSE-Test-Devices-v3.4.1-1.pdf#page=1).
Another tool fits better when:

- **You want to check a file in your browser.**
  [Video Audit's free tool](https://video-audit.com/free-tool) and
  [Flash Lint's live tool](https://rajathtirumangalam.github.io/flashlint/) run in the browser, and
  the video stays on your device.
- **You deliver to a UK broadcaster.**
  [ITV](https://assets.ctfassets.net/870j9u9p7ed7/2OA0ey8lWCqz7Ofk5seQRW/9f7485edc3188709cee3cf8e7b74415c/ITV_AS11_PROGRAMME_DELIVERY_SPECIFICATION_Version_6.4_AUGUST_2024.pdf#page=23),
  for example, asks for a pass certificate from a device that meets Ofcom's guidance, such as
  [HardingFPA Desktop](https://www.hardingfpa.com/hardingfpa-for-broadcast/broadcast-industry/hardingfpa-desktop/).
  seizurecheck is not on the
  [UK list of test devices](https://clearcast.co.uk/wp-content/uploads/2024/02/DPP-Supplement-PSE-Test-Devices-v3.4.1-1.pdf#page=2).
- **You check a live source.** HardingFPA takes live SDI or HDMI; seizurecheck checks files only.

## Get started

### 1. Install seizurecheck

Open Terminal from your apps on macOS or Linux, or PowerShell from Start on Windows. Run the install command for your system.

**macOS or Linux with Homebrew**

```sh
brew install martinfrancois/tap/seizurecheck
```

**macOS or Linux without Homebrew**

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/martinfrancois/seizurecheck/releases/latest/download/install.sh | sh
```

Open a new terminal window if the installer asks.

**Windows PowerShell**

```powershell
irm https://github.com/martinfrancois/seizurecheck/releases/latest/download/install.ps1 | iex
```

### 2. Check your video

```sh
seizurecheck video.mp4
```

Replace `video.mp4` with your video's path. To enter it, type `seizurecheck` and a space, drag your video into the terminal, then press Enter.

[Other installation options and troubleshooting](docs/installation.md)

### What it reads

- A video you made or exported: MP4 or MOV from a phone, filmed upright or sideways, a video
  editor or a screen recording.
- Any picture shape: upright, square or widescreen. For viewers on an upright phone,
  [state its screen](docs/reading-the-output.md#stating-a-phone-screen).
- Pictures up to 8K, 7680 by 4320, tested from file to verdict
  ([picture sizes](docs/what-it-reads.md#picture-sizes)).
- An animation for a website or a game: GIF, animated WebP, APNG or AVIF.
- Other video files: MKV, WebM, AVI, MXF, QT, 3GP, MPEG transport streams (TS, M2TS), MPEG
  program streams (MPG, PS, VOB), FLV, ASF and WMV, Ogg, NUT, IVF and raw DV.
- Bare H.264, HEVC, AV1 (`.obu`), MPEG-1, MPEG-2 (`.m2v`) and MPEG-4 Part 2 streams.
- High frame rates: 100, 119.88 and 120 frames a second are tested from file to verdict
  ([frame rates](docs/what-it-reads.md#frame-rates)).

The video inside can be H.264, AVC-Intra included, HEVC, AV1, VP8, VP9, ProRes, DNxHD, DNxHR,
MPEG-1, MPEG-2, MPEG-4 Part 2, DV, DVCPRO50, DVCPRO HD, Motion JPEG, FFV1, Theora, WMV2,
JPEG 2000 in MXF or uncompressed. seizurecheck goes by what a file holds, not by its name. It
refuses RealMedia, GXF and AV1 in its Annex B form, and files that name other files to read, such as
playlists and image sequences ([ADR 0079](docs/adr/0079-only-listed-containers-are-opened.md)).
[What it reads](docs/what-it-reads.md) lists each container, the codecs the tests cover and each
refusal with its way round.

A still PNG, JPEG or WebP image opens, but with one frame it has no flashes to count, so
seizurecheck refuses it with [exit code 2](docs/reading-the-output.md#exit-codes).

## Usage

The examples use `seizurecheck` on your PATH. From the extracted folder, use `./seizurecheck`
on Linux or macOS, or `.\seizurecheck.exe` in Windows PowerShell.

```sh
seizurecheck video.mp4                                   # every rule set, summary on screen, HTML report
seizurecheck --rule-set ofcom-2017,trace-2024 video.mp4  # only these rule sets
seizurecheck --screen 27in --distance 70cm video.mp4     # a known screen, seen from 70 cm
seizurecheck --screen 55in --distance 2m..5m video.mp4   # viewers from 2 to 5 m away
seizurecheck --shown-at 300x200px banner.gif             # a GIF a web page shows at 300 by 200 CSS pixels
seizurecheck --shown-at 640x360px hero.mp4               # a banner video with no full-screen control
seizurecheck --no-html video.mp4                         # no HTML report
seizurecheck --json report.json --html report.html video.mp4
seizurecheck --json - video.mp4 > report.json            # JSON in place of the summary
seizurecheck --from 5:00 --to 5:20 film.mov              # only that time range
seizurecheck --threads 4 video.mp4                       # analyse on 4 threads, same verdicts
seizurecheck --self-test                                 # does this copy give the reference verdicts here?
```

To check many files, [run it over a folder](docs/reading-the-output.md#check-a-folder-of-files). To
check uploads in a service, [read the exit code and the report](docs/automatic-pipeline.md).

### What a run writes

- **Summary.** In the terminal: the verdicts, the first failure of each rule set, and what it
  assumed, with the option that changes it.
- **HTML report.** Written to the current folder, or to the temporary folder when the current one
  takes no file ([ADR 0356](docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md)).
  - It never animates ([ADR 0027](docs/adr/0027-command-defaults-exit-codes-and-report.md)).
  - It shows the first and the last frame of every failure as stills
    ([an example](crates/seizurecheck-report/tests/data/example-report.html)).
  - For the first failures of each rule set it marks the pixels over the limit
    ([ADR 0511](docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md)).
  - For each rule set a map shows where the picture flashed over the whole video
    ([how to read it](docs/reading-the-output.md#the-flash-map)).
  - For a PDF, print it from a browser
    ([issue 559](https://github.com/martinfrancois/seizurecheck/issues/559)).
- **JSON report.** Only with `--json`.

### What can change a result

| Condition | What seizurecheck does, and why | Option |
| --- | --- | --- |
| [Screen size](docs/reading-the-output.md#the-viewing-condition) | WCAG and the Trace proposal assume a 1920 by 1080 CSS-pixel display, the Trace Center's test video size; the summary names it ([ADR 0021](docs/adr/0021-viewing-condition-default-with-override.md)). For [content of a web page](docs/reading-the-output.md#checking-content-of-a-web-page), state the size the page shows it at, and [record what the page draws](docs/recording-web-content.md) without losing frames. | `--shown-at`, `--screen`, `--distance` |
| [Viewing distance](docs/reading-the-output.md#the-viewing-condition) | Patterns are seen from 3 to 9 picture heights, the range published for home television; the summary names it ([ADR 0339](docs/adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md), [ADR 0431](docs/adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md)). | `--screen`, `--distance` |
| [Memory](docs/reading-the-output.md#how-much-memory-the-analysis-takes) | Needs 2.6 to 3.3 GB at 1920 by 1080, 9.6 to 12.5 GB at 3840 by 2160, more above 60 frames a second; uses more to go faster when it is free; refuses up front what it estimates cannot fit, warns when it might not ([ADR 0572](docs/adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md)). | `--memory`, fewer rule sets |
| [HDR](docs/architecture/analysis-model.md#which-display-each-rule-set-assumes) | Measures SDR, PQ and HLG in cd/m2; refuses a colour description it has no model for ([ADR 0075](docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md)). | |
| [Damaged file](docs/reading-the-output.md#damaged-and-cut-files) | No verdict for damage it finds, with the reason and the place: a verdict could miss lost pictures ([ADR 0317](docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)). | |
| [Time range](docs/reading-the-output.md#checking-a-time-range) | Checks the whole file; with a range, a pass covers that range only ([ADR 0154](docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md)). | `--from`, `--to` |
| [Interlaced video](docs/reading-the-output.md#interlaced-video) | Measures the frames as decoded and, where the field model admits the file, each field on its own; a rule set fails when either fails ([ADR 0364](docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md)). | |

### Options

`seizurecheck --help` prints the same list.

| Option | What it does |
| --- | --- |
| `--rule-set <ID>` | Check only these [rule sets](#rule-sets), in upper or lower case. Separate several with commas, or give the option more than once. |
| `--screen <SIZE>` | The screen's diagonal, such as `27in`, or its picture's width and height, such as `509x286mm`, in `mm`, `cm`, `m` or `in` ([ADR 0369](docs/adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md)). Needs `--distance`. |
| `--distance <LENGTH>` | The distance from the viewer's eyes to the screen, such as `70cm`, or the nearest and the farthest of several viewers, such as `50cm..150cm` ([ADR 0590](docs/adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md)). Needs `--screen`. |
| `--shown-at <SIZE>` | The size in CSS pixels at which a web page draws the file's picture, such as `300x200px` for a GIF or `640x360px` for a banner video ([ADR 0370](docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md), [which size to state](docs/reading-the-output.md#checking-content-of-a-web-page)). Not with `--screen` or `--distance`. |
| `--html <PATH>` | Write the HTML report to PATH instead of the default name. |
| `--no-html` | Write no HTML report. Can't be given with `--html`. |
| `--json <PATH>` | Write the JSON report to PATH; `-` prints it in place of the summary. |
| `--from <TIME>` | Check from TIME on, written as `90.5`, `1:30.5` or `1:01:30`, as a timecode such as `10:00:03:19`, or as a frame number such as `94f`. |
| `--to <TIME>` | Check up to TIME, written as for `--from`. |
| `--threads <N>` | Analyse on N threads; one per processor by default ([ADR 0125](docs/adr/0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md)). Same verdicts for every N. |
| `--memory <SIZE>` | The memory the analysis may take, such as `4GB` or `1500MB`. By default, what the system has available. |
| `--color <WHEN>` | `auto` colours the summary when standard output is a terminal and `NO_COLOR` is unset or empty; `always` or `never` decide it. A verdict is a symbol and a word either way. |
| `-h`, `--help` | Print help. With a file, exit with code 3 ([ADR 0106](docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md)). |
| `-V`, `--version` | Print the name and version. Use alone. |
| `--self-test` | Check the short reference clips built into the program and say whether each gives its expected verdict on your machine. Use alone ([what it shows](docs/reading-the-output.md#the-self-test)). |

### Exit codes

The codes of a run that checks a file. With 2 and 3, standard error says why.
[The self-test](docs/reading-the-output.md#the-self-test) has codes of its own.

| Code | Meaning |
| --- | --- |
| 0 | Every rule set you checked passes. With `--from` or `--to`: in that range ([ADR 0154](docs/adr/0154-the-command-checks-a-time-range-given-with-from-and-to.md)). |
| 1 | At least one rule set you checked fails. With `--from` or `--to`: in that range. |
| 2 | No verdict: the file is refused, for example because it is damaged or seizurecheck does not read its format. Use another copy or export the video again ([every case](docs/reading-the-output.md#exit-codes)). |
| 3 | No verdict: the run could not finish, for example because of a wrong option, a missing file, too little memory or a report that can't be written. Fix that and run it again ([ADR 0521](docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md)). |

## What it checks

### Rule sets

Pick the rule set your platform, broadcaster or contract names; without one, all six run, each
with its own verdict ([ADR 0027](docs/adr/0027-command-defaults-exit-codes-and-report.md),
[ADR 0007](docs/adr/0007-definite-verdict-per-standard-and-version.md)). An identifier names one edition
and never moves to another ([ADR 0731](docs/adr/0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md)).
All six check luminance and red flashes, SDR and HDR. Their texts leave
[questions open](docs/open-questions-in-the-standards.md), each with the reading seizurecheck applies.

| Identifier | Rule set and edition | Who it is for | Patterns | Also |
| --- | --- | --- | --- | --- |
| `wcag-2-2-sc-2-3-1` | Success Criterion 2.3.1 of [WCAG 2.0](https://www.w3.org/TR/WCAG20/#seizure-does-not-violate), [2.1](https://www.w3.org/TR/WCAG21/#three-flashes-or-below-threshold) and [2.2](https://www.w3.org/TR/WCAG22/#three-flashes-or-below-threshold), one check for all three, red flashes as WCAG 2.2 defines them ([ADR 0010](docs/adr/0010-current-editions-only-one-wcag-choice.md)); a pass can fail [the red formula of WCAG 2.0](docs/what-a-pass-does-not-cover.md#red-flashes-under-the-wcag-2-0-formula) | Websites and apps; US and EU accessibility rules [point to WCAG](docs/research/sources.md#law-naming-wcag-versions-context-for-the-editions-decision) | ❌&nbsp;No | Success Criterion 2.3.1 is Level A; 2.3.2, 2.2.2 and 2.3.3 are not checked ([issue 393](https://github.com/martinfrancois/seizurecheck/issues/393)) |
| `trace-2024` | [Trace Center 2024 proposal](https://github.com/traceRERC/pseGuidelines/blob/48d0c20f22a3333f64f444159b52c8c9eb097c71/pseGuidelines.md), not a standard | Phones, large screens, HDR and high frame rates ([digest](docs/standards/trace-2024-proposal.md)) | ❌&nbsp;No | |
| `iso-9241-391-2016` | [ISO 9241-391:2016](https://www.iso.org/standard/56350.html), first edition of 1 February 2016 | Any screen content; it names games ([digest](docs/standards/iso-9241-391-2016.md)) | ✅&nbsp;Yes | Extended-flashing warning&nbsp;¹ |
| `itu-r-bt1702-3` | [ITU-R BT.1702-3](https://www.itu.int/rec/R-REC-BT.1702-3-202311-I/en) (11/2023) | Television; UK delivery rules accept it ([digest](docs/standards/itu-r-bt-1702-3.md)) | ✅&nbsp;Yes | Extended-flashing warning&nbsp;¹ |
| `ofcom-2017` | [Ofcom Guidance Notes, Section 2, Annex 1](https://www.ofcom.org.uk/siteassets/resources/documents/tv-radio-and-on-demand/broadcast-guidance/programme-guidance/broadcast-code-guidance/section-2-guidance-notes.pdf#page=19), issue of 18 July 2017 | UK television ([digest](docs/standards/ofcom-annex-1-2017.md)) | ✅&nbsp;Yes | Extended-flashing warning&nbsp;¹ |
| `nhk-jba-2020` | [NHK/JBA guideline](https://j-ba.or.jp/stance/jba103852.html), revision of 1 April 2020 | Japanese television, animation included ([digest](docs/standards/nhk-jba-2020.md)) | ✅&nbsp;Yes | Scene changes |

¹ When flashing near the limit fills 80% of any five seconds; it changes no verdict
([ADR 0035](docs/adr/0035-extended-flashing-is-a-warning.md)).

### Limits

[What a pass does not cover](docs/what-a-pass-does-not-cover.md) lists every known case where a
pass can be wrong. For now, seizurecheck leaves out
([ADR 0026](docs/adr/0026-version-1-scope-files-in-verdicts-out.md)):

- Some flashes on an object that moves across the picture: one that moves half its width or more between two
  flashes can pass, and so can one that turns slowly to or from a saturated red. Every report names this case
  ([ADR 0465](docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md)), and a large one that passes
  can draw a warning ([ADR 0463](docs/adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md)).
- Live sources: screen capture, streams and cameras.
- Games and apps while they run.
- Still images and audio.
- A graphical front end.

seizurecheck finds hazards. It does not write a corrected copy of a video
([ADR 0366](docs/adr/0366-seizurecheck-finds-hazards-and-writes-no-corrected-copy-of-a-video.md)).

### How long a film takes

| Rule sets | Elapsed time&nbsp;¹ | Playback speed | Frames/s |
| --- | ---: | ---: | ---: |
| All six rule sets (default) | 15m 45s | 7.6× | 191 |
| Ofcom Annex 1 (`--rule-set ofcom-2017`) | 11m 01s | 10.9× | 272 |

¹ Measured on 29 December 2026 with the Linux program built for version 1.0.0, 24 threads, `--memory 32GB`, and an HTML and a JSON
report, on a 24-core Intel Core Ultra 9 285 desktop checking the two-hour 1080p H.264 copy of
[*Dominion*](https://dominionmovement.com/download) (1920×1080, 25 fps, 179,995 frames, 4.6 GB MP4). The
runs held up to about 4.2 and 2.3 GB of memory. The first needs about 17 GB available to go this fast. See
[the measurements of the film](docs/performance.md#full-dominion-at-version-100) for full
hardware details, methodology and reproduction steps. Times vary with frame count, resolution (4K
has four times as many pixels as 1080p), processor core count, selected rule sets and pattern
density.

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

- **The Trace Center's [test videos](https://github.com/traceRERC/pse-test-media).** On 317 of the 334 with listed flash verdicts, the flash
  analysis gives the listed verdict.
  [Reference dispositions](docs/reference-set/trace-disagreements.md) give the evidence for the
  other 17.
- **Two broadcasts Ofcom ruled on.** The maintainer's recordings of both get the Ofcom fail that
  [bulletin 178](https://www.ofcom.org.uk/siteassets/resources/documents/about-ofcom/bulletins/broadcast-bulletins/archive/obb178/obb178.pdf?v=332668#page=5)
  and
  [bulletin 287](https://www.ofcom.org.uk/__data/assets/pdf_file/0020/51662/issue_287.pdf#page=7)
  record
  ([what this shows and what it does not](docs/adr/0347-the-recordings-the-owner-holds-complete-the-broadcast-gate-for-the-first-release.md)).
- **NHK/JBA.** No published test videos exist; tests the project generates hold its limits.

## Status

- **Release binaries.** The [latest release](https://github.com/martinfrancois/seizurecheck/releases/latest)
  has binaries for five targets. The [installation guide](docs/installation.md#install-from-a-release-archive) lists the downloads.
- **Platform comparison.** For v0.1.0, Linux, Windows and macOS gave the same verdicts and
  report digests on [55 public footage checks](https://github.com/martinfrancois/seizurecheck/pull/631#issuecomment-7565443522).
  The main macOS run covered 53. A [separate run](https://github.com/martinfrancois/seizurecheck/actions/runs/48353993795)
  checked the two 4K files on both Apple silicon and Intel.
- **Your copy on your machine.** `seizurecheck --self-test` checks reference clips built into the
  program, without a network, and says whether each gives its expected verdict
  ([what it shows](docs/reading-the-output.md#the-self-test)).
- **Breaking changes.** From 1.0.0 on, only a new major version may break something that worked as
  intended. [The list](docs/adr/0730-from-1-0-0-on-a-fix-is-breaking-only-if-it-changes-the-reports-contract.md)
  covers the options, the defaults that can change a verdict, the exit codes, the JSON report, the rule
  sets, the file formats and the newest version of each supported operating system. A fix is no such
  change, so any release may judge a video differently. It then raises the analysis version of that
  standard, which every report names. The exception is a fix that changes the form or meaning of a
  field in the JSON report: it waits for a new major version. In any release a new rule set can also
  join the default check, and a new edition of a standard can take the place of the older one
  ([all rule sets or named ones](docs/automatic-pipeline.md#all-rule-sets-or-named-ones)).

## Licence

- seizurecheck: Apache-2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE).
- The [FFmpeg](https://ffmpeg.org) inside the program:
  [LGPL 2.1 or later](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html). Its source with
  the changes is on the [release page of the FFmpeg build](https://github.com/martinfrancois/ffmpeg-decode-static/releases/tag/v9.0.3-5) it uses, and you
  can [build seizurecheck with a changed FFmpeg](docs/releasing.md#build-with-a-changed-ffmpeg).
- The self-test's clips from the Trace Center's test media: BSD 3-Clause, with the text in
  [NOTICE](NOTICE).
- Each archive lists the other code it ships and its licences in `THIRD-PARTY.txt` and `ffmpeg/licenses/`.

## Contributing

Bug reports and fixes are welcome, above all a video that seizurecheck judges differently from
what a standard's text says. [CONTRIBUTING.md](CONTRIBUTING.md) says how; report a vulnerability
privately through [SECURITY.md](SECURITY.md).
