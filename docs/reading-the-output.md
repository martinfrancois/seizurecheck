# Reading the output of seizurecheck

What `seizurecheck <file>` tells you, and what it does not.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | The file was analysed in full, and every rule set you checked passes. With `--from` or `--to`, every rule set passes in that time range only, not in the file. |
| 1 | The file was analysed in full, and at least one rule set you checked fails. With `--from` or `--to`, at least one fails in that time range. |
| 2 | No verdict: the file is refused. It is damaged, or seizurecheck does not read what is in it. The same check gives the same answer on every machine. |
| 3 | No verdict: the run could not finish, for a reason that says nothing about the file. Fix the cause and check the file again. |

So a program that sorts files by the code sends a file with code 2 back to whoever supplied it, and
on code 3 tries again or tells the person who runs it
([ADR 0521](adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md)). Treat any
other code like 3: the system ended the program, for example with 137 in a Linux shell when memory
ran out.

When the code is 2 or 3, standard error says what was wrong, and the run leaves no report of its own
on disk, unless the system refuses to remove one. Standard output is empty, unless writing to it
failed partway, and never holds a complete report. A report an earlier run wrote to the same path
usually stays, but not when the failure came after the new report had replaced it. So read the exit
code rather than checking whether the report file exists.

A program that stops reading early changes nothing: `seizurecheck video.mp4 | head -n 1` prints the
first line, writes the report, and seizurecheck still exits with the code of the verdict. After a
pipe, though, `$?` is the code of `head`. In bash, read `${PIPESTATUS[0]}` or run `set -o pipefail`
first. In PowerShell, `Select-Object -First` leaves `$LASTEXITCODE` as an earlier command set it, so
write `(seizurecheck video.mp4) | Select-Object -First 1`.

What gives a run without a verdict:

| Code | Cause | Examples |
| --- | --- | --- |
| 2 | Damage | A file damaged at any frame, such as a Matroska, AVI, MXF, NUT or fragmented MP4 recording that [stops inside a packet](#a-recording-that-stops-inside-a-packet) |
| 2 | The format | A file that is not a video; a codec, pixel format or colour description seizurecheck has no reading for; an MPEG-1 or MPEG-2 video written in a layout seizurecheck does not read; an H.264, HEVC, AV1 or MPEG-4 Part 2 video whose headers describe the colours in more than one way, unless they state the same range and every other value in which they differ, and seizurecheck can convert between them ([ADR 0614](adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md) names the exceptions); a video whose container states other colours than its stream; an AVC-Intra video whose container states the full range, where its stream has no parameter sets or states that range too; an AVC-Intra video without parameter sets whose stream has an alternative transfer characteristics message; a PNG stream whose pictures carry different colour chunks; a Motion JPEG stream with the comment of the narrow range in some pictures but not all; an H.264 or HEVC video whose alternative transfer characteristics messages do not come alike with every coded video sequence |
| 2 | Too few pictures | A still image or a file with fewer than two frames |
| 3 | The command | A mistake in the arguments; a time range the file does not have |
| 3 | The path to the file | A file that does not exist or can't be read; a folder, a pipe or a device in place of a regular file |
| 3 | Reading the file | A disk or a network share that fails during the run; a file name that is not valid Unicode, which the decoder needs |
| 3 | A file that changed | A file that another program still writes, such as one that is being copied. Before seizurecheck refuses a file, it reads the bytes again. If they changed, the code is 3 |
| 3 | Resources | An analysis that seizurecheck estimates to need more memory than the system has available |
| 3 | The output | A report you asked for that can't be written, or standard output on a full disk |
| 3 | The program | An internal error |

seizurecheck reads regular files only. It reads the video several times to take its fingerprint,
analyse the pictures and check that the file has not changed. If your video comes from a pipe
or a device, save it to a file and check that file. On Linux, `seizurecheck /dev/stdin < video.mp4`
works when `video.mp4` is a regular file. `cat video.mp4 | seizurecheck /dev/stdin` supplies a pipe
and exits with code 3.

An error that FFmpeg's decoder for the audio or the subtitles of a file reports gives no code 2,
for example audio that starts in the middle of an audio frame in a recording cut out of a
broadcast. seizurecheck analyses the pictures alone. An error the container reports still gives
code 2, also when it is about the audio, because seizurecheck cannot tell which stream it is about.

A rule set you did not select with `--rule-set` never changes the exit code.

A service that acts on the result without a person needs more than the code:
[Use seizurecheck in an automatic pipeline](automatic-pipeline.md) has a program that reads the
code and the report.

A pass with [warnings](#failures-limits-and-warnings) still exits 0. To check for warnings in a
shell script, use `&&` so [jq](https://jqlang.org/manual/#invoking-jq) reads the new report only
when seizurecheck exits 0.

```sh
seizurecheck --no-html --json report.json video.mp4 &&
  jq -e '[.rule_sets[].warnings[]] | length == 0' report.json
```

On a valid report, `jq` exits 0 if no rule set has a warning and 1 if any does. If seizurecheck
exits with another code, the shell skips `jq` and keeps that exit code.

## Check a folder of files

seizurecheck checks one file per run. To check a folder, save one of the two scripts below in the
folder with your videos and run it there. For uploads that a service handles without a person, use
[the program for a pipeline](automatic-pipeline.md) instead. Each script

- checks one video after the other. One run already uses every processor;
- takes the files with the endings named in it, from this folder and not from the folders inside it.
  It does not list any other file, and none of them changes the code at the end;
- writes both reports of `episode 1.mp4` beside it, as `episode 1.mp4.html` and `episode 1.mp4.json`,
  and removes older ones first. Once the lists are printed, a report beside a listed video belongs to
  this check;
- prints four lists at the end: the videos that pass, that fail, that seizurecheck refuses, and those
  whose run could not finish. The reason for each of the last two is printed as it happens;
- ends with code 0 when every video passes, else with 1, also when it finds no video.

Change the endings in the script to the ones your files have, and add options such as `--rule-set`
after `seizurecheck`. If `seizurecheck` is not on your PATH, write the full path of the program in
its place: `"/path to/seizurecheck"` in the script for Linux and macOS, and
`& 'C:\path to\seizurecheck.exe'` in the one for Windows.

On Linux and macOS, save this as `check-folder.sh` and run `sh check-folder.sh`. A pattern such as
`*.[Mm][Pp]4` finds `.mp4` and `.MP4`:

```sh
passes= failures= refused= unfinished=
for video in ./*.[Mm][Pp]4 ./*.[Mm][Oo][Vv] ./*.[Mm][Xx][Ff] ./*.[Gg][Ii][Ff]; do
  [ -f "$video" ] || continue
  rm -f "$video.json" "$video.html"
  seizurecheck --json "$video.json" --html "$video.html" "$video" > /dev/null
  case $? in
    0) passes="$passes
  $video" ;;
    1) failures="$failures
  $video" ;;
    2) refused="$refused
  $video" ;;
    *) unfinished="$unfinished
  $video" ;;
  esac
done
printf '%s\n' "Passes:$passes" "Fails:$failures" \
  "Refused, needs another copy or export:$refused" \
  "Not finished, check again:$unfinished"
[ -n "$passes" ] && [ -z "$failures$refused$unfinished" ]
```

On Windows, save this as `check-folder.ps1` and run
`powershell -ExecutionPolicy Bypass -File check-folder.ps1`:

```powershell
$passes = @(); $failures = @(); $refused = @(); $unfinished = @()
$videos = Get-ChildItem -File | Where-Object { $_.Extension -in '.mp4', '.mov', '.mxf', '.gif' }
foreach ($video in $videos) {
    $json = "$($video.FullName).json"
    $html = "$($video.FullName).html"
    foreach ($report in $json, $html) { [IO.File]::Delete($report) }
    $global:LASTEXITCODE = 3  # stays when seizurecheck does not start
    seizurecheck --json $json --html $html $video.FullName | Out-Null
    switch ($LASTEXITCODE) {
        0 { $passes += "  $($video.Name)" }
        1 { $failures += "  $($video.Name)" }
        2 { $refused += "  $($video.Name)" }
        default { $unfinished += "  $($video.Name)" }
    }
}
'Passes:'; $passes
'Fails:'; $failures
'Refused, needs another copy or export:'; $refused
'Not finished, check again:'; $unfinished
if (-not $passes -or $failures -or $refused -or $unfinished) { exit 1 }
```

## The summary

The command prints a short summary and writes the details into the
[HTML report](#the-reports). For `intro.mp4`, a video that passes, it reads:

```text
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

The first line is the answer: ✘ and "Fails" when at least one rule set fails, ✔ and "Passes"
when all pass, how many of the rule sets you checked, and the exit code. Then each rule set has
one row, in this order: WCAG 2.2 SC 2.3.1, Trace 2024 proposal, ISO 9241-391:2016,
ITU-R BT.1702-3, Ofcom 2017, NHK/JBA 2020. Each name holds the edition that is checked. `--help`
lists the same short names with the full name and edition of each, and the reports give both.

A rule set that fails shows its first failure in time on its row: the time span, what failed,
and each measured value with its limit in parentheses. A line under it gives the frames it
spans, after their timecodes when the file states a timecode for its first frame (see
[Timecodes and frame numbers](#timecodes-and-frame-numbers)). For example, for the demo's
`teaser.mp4`:

```text
✘ ITU-R BT.1702-3      fail  0:01.44–0:03.52  luminance flashes: 13 transitions a second (max 6),
                                              56.2% of the frame (max 25%)
                                              frames 36–88 (53 frames)
```

The words of such a row mean this, and the glossary in [CONTEXT.md](../CONTEXT.md) has each in
full:

- A transition is a change at one pixel in one direction, brighter or darker, that reaches the
  rule set's critical difference. The red flash rules count changes to or from saturated red as
  well. Changes of one pixel in the same direction, each less than a second after the one before,
  count as one transition.
- The critical difference is the least change a rule set counts, such as 20 cd/m2 where the
  darker state is below 160 cd/m2 under ITU-R BT.1702-3.
- cd/m2, candelas per square metre, is the unit of luminance, how bright a screen is.
  seizurecheck turns each stored colour value into cd/m2 on the screen the rule set assumes, its
  [photometric model](#what-a-verdict-means).
- A flash is a pair of opposite transitions: brighter, then darker, or darker, then brighter.
  "13 transitions a second (max 6)" is more than six flashes in one second where three are allowed.
- The time span runs from the first frame checked at which the video breaks the limit to the last
  frame that still breaks it. The flashing counted towards that first frame began up to one
  second before it, as [Failures, limits and warnings](#failures-limits-and-warnings) says.
- The share is the flash area at its largest during the failure: the pixels that each saw more
  transitions in the last second than the rule set allows, as a share of the frame or of a
  [window](#the-viewing-condition).

The parentheses give what the rule set allows: "max 6" means 6 passes and more than 6 fails, and
"below 6", as for the stripe pairs of a pattern, means 6 or more fails. A failure gives the
highest count it reached. "7+" means at least 7; the count can be higher
([why](#the-transition-count-chart)). The Trace Center proposal tests the area of each transition before
it counts it, so its failures read "any pixel over the count fails" in place of an area limit. A
failure under the relaxed tier of the NHK/JBA guideline says "(relaxed tier)" and names the limit
of that tier it breaks, such as "runs of more than 40 cd/m2". Under its strength or duration
limit the count reads "(more than 6)": above 6 the tier applies, and the strength or the
duration decides. A duration failure says when the flashing began, since it starts only once the
flashing has lasted too long. A warning has a row of its own that starts with "warning:" and
changes no verdict. So does [the largest flash area of a pass](#the-largest-flash-area-of-a-pass).

A film can fail hundreds of times, so the summary shows the first failure of each rule set and
"+N more" for the rest. The HTML and the JSON report list every failure. When there is no HTML
report, as with `--no-html`, and failures are left out, the line labelled "Report" says to run
again with `--json -`, which prints every failure. A failure that motion may have made gets
[one more sentence](#when-a-failure-may-come-from-motion).

The lines after the rule sets each start with a label. "Checked" comes first, right under the
answer, when you check a [time range](#checking-a-time-range). "Left out" is there when
seizurecheck could not analyse the [start of a recording](#a-recording-that-starts-inside-a-stream),
where FFmpeg dropped pictures inside [a file that joins two
recordings](#a-file-that-joins-two-recordings), or where an MPEG recording stops inside its last picture.
"Video" gives how many frames
seizurecheck measured and how long they last, for an animated image
[the lengths of the file and of the loop](#times-of-an-animated-image), the frame size, the frame rate, whether the frames
are progressive or interlaced and which field comes first, where the file says so, and the codec and the container by
FFmpeg's names. The frame rate is "no constant frame rate" when the frames do not sit on the grid
of a rate the file states, and for an animated image, whose frames last as long as each says.
For a time range it reads "frames measured, file 0:11.00 long": the frames are those of the range
and its margins, and the length is the whole file's.
"Note" gives what seizurecheck found about the file, such as frames missing from its grid. "Screen" gives the
[viewing condition](#the-viewing-condition) the verdicts assumed, with an example of how to state
yours, or the one you stated. "Not checked" names what no verdict covers yet, with the link to
the page about it. "Report" gives the path of the HTML report, or why there is none, and "Help"
links this page.

On a terminal the ✘ is red, the ✔ green, and the first line and the names of the rule sets are
bold. The words stay in the colour of your terminal's text, and a verdict is always a symbol and
a word, so nothing depends on the colour. The summary has no colour when standard output is not a
terminal or the environment variable `NO_COLOR` is set and not empty. `--color always` and
`--color never` decide it for any output.

The summary gives what was measured against which limit. It names no interpretation, except
under a fail whose every failure rests on a stricter side, as
[What a verdict means](#what-a-verdict-means) says. Interpretations are the
choices seizurecheck made where a standard does not say how to measure, and the reports list them
under each rule set. The HTML and the
JSON report hold what the summary leaves out: the full name and edition of each rule set, its
analysis version and the clause of each failure, each interpretation with its decision record and
what its lenient reading does to each failure, the readings seizurecheck does not evaluate, the
evidence notes behind the limits, and the photometric model of each verdict. The analysis version
is a number per rule set that goes up with every change to seizurecheck that could alter a
verdict under it, so a file checked again with the same options and the same analysis version
gets the same verdict.
The HTML report also says what a flash is and how many interpretations the verdicts rest on. Why:
[ADR 0355](adr/0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md)
and [ADR 0362](adr/0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md).

## What a verdict means

seizurecheck gives one verdict per rule set and no verdict across them. A pass means the video stays
within the limits that rule set sets, as seizurecheck measures them. It does not mean the video is
harmless to everyone who watches it. Some people react to video that passes every standard.

A verdict judges the pictures alone. Ofcom's guidance notes to Rule 2.12 of the Broadcasting Code
(Issue Twelve, 2017) let an editorially justified viewer warning, a notice to the audience before
the video, stand in for the guidelines. Clause 5.2.5 of ISO 9241-391:2016 asks for one before
images that can't be corrected to meet 5.2.1 to 5.2.3, or when not every possible sequence of them
can be checked. seizurecheck can't see a viewer warning, and one changes no verdict.

A verdict covers only what seizurecheck checks today, under the readings it applies, on the pictures
FFmpeg decodes. [What a pass does not cover](what-a-pass-does-not-cover.md) lists every known case
where that falls short of a standard's text or of what a player shows, and every report links it.
What a pass leaves out in your file is in the JSON report's `not_covered`: the hazards below and each part of the
video that was not analysed. Each entry has an `id`, which never changes its meaning, and a `text` for people,
which can change in any release. A later release can add an `id`, so have a person look at a pass with one your
program does not know. [The ids](what-a-pass-does-not-cover.md#what-the-report-says-about-your-file) are on one
page. Where some kind of hazard is not checked yet, the summary and the HTML report name it as well:

- Some flashes on an object that moves across the picture, in every report. A patch that flashes while it moves
  fails when each change overlaps the last one by more than half, in place or where the patch has moved to. One
  that jumps further can pass, though it flashes over more than the area limit. So can one that turns slowly to
  or from a saturated red. A large one that passes can draw a [warning](#a-possible-flash-on-a-moving-object).
- Flashes between the two fields of an interlaced frame, when a frame of the file or its stream
  says it is interlaced and the field model did not measure the fields to the end.
  seizurecheck then measures such a frame as decoded, both fields woven into one picture at the
  frame's time. That shows how each field changes from one frame to the next, but not a change
  from one field to the other. Where the model stopped part way, the fields before the stop were
  measured and the rest were not. [Interlaced video](#interlaced-video) says which files get the
  field measurement.

A verdict rests on interpretations: where a standard does not say how to measure something,
seizurecheck makes a documented choice. Each verdict lists them, and each links to the decision record
that explains it. What the decoder had to decide for your file, such as the colour of a file
without colour tags or the loop of an animated image, is listed the same way.

Each verdict in the reports also names its photometric model: how seizurecheck turned the stored
colour values into light, such as "a BT.1886 display, white at 200 cd/m2" for SDR video under ITU-R BT.1702-3. The
same file can get a different model under another rule set, because each standard assumes its own
screen ([ADR 0042](adr/0042-photometric-model-per-standard-and-content-type.md)).

ITU-R BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA set their limits for SDR content in cd/m2, and
seizurecheck measures such content on a screen with white at 200 cd/m2. ISO 9241-391:2016 bases its
limits on data from screens of at most 200 cd/m2 (5.1, note 2), and says in its informative Annex
D (D.3) that a darker screen can lower the risk. A brighter screen shows the same file with more
light. With white at 500 cd/m2, 2.5 times as bright, a flash that seizurecheck measures between 8
and 20 cd/m2, too small a change for those limits to count, is a flash between 20 and 50 cd/m2,
which they count. seizurecheck has no setting for the screen's brightness. WCAG 2.3.1 and the
Trace Center 2024 proposal set their limits relative to the screen's white, so a brighter screen
does not change their verdicts. [Risks the rules leave](research/risks-the-rules-leave.md) has the
studies on screens brighter than 200 cd/m2.

## The reports

`--json PATH` writes the JSON report, and `--json -` writes it to standard output in place of the
summary. `schema_version` says which version of the schema a report follows, and the schema of
another version refuses it. From 1.0.0 on, each release has the schema of the reports it writes.
Take it from the release that `tool_version` names:

```text
https://github.com/martinfrancois/seizurecheck/releases/download/v<tool_version>/report.schema.json
```

`checksums.txt` of the same release has its SHA-256. A program you built from source between two
releases names the release before it. Take the schema from the commit you built.

The HTML report is one file that loads nothing, never plays the video and never animates. Each
failure shows its first frame as a still and, when it lasts more than one frame, its last frame
after it, the frame at the failure's end time. Both have the flash area, the window or the
pattern outlined, the same rectangle on each, and a caption that says which frame it is and when
it is shown, such as "Last frame at 0:02.65, flash area outlined". The last frame shows where to
cut and what is on screen by then.

Between the two stands the marked picture: the first frame in dark grey, with the pixels over the
limit in white. The outline is the smallest rectangle around the flash area of the whole failure, so
it can hold pixels that never flashed. The marked picture shows which ones were counted at the first
frame, and its caption says how many they are, what share of the frame they cover and how many
transitions each had at least. In a picture scaled down from a larger video, a pixel is white when
any pixel of the video it stands for was counted. The pixels come from a second count of the frames
before the failure. It starts a few seconds before the failure, so it can count some pixels
otherwise than the check, which knows all earlier frames. When the two differ by no more than 2% and
the comparison finds no missing part of the picture, the pixels of the second count are marked and
the caption gives both counts, that of the check first. The verdict rests on the check alone. Under
WCAG, which measures the area limit in a window, the counts compared are those of the window with
the most pixels, and the rectangle around all of them, not every pixel outside the window. The white
pixels are those of the whole frame. Most rule sets count luminance in two ways, and some red
flashes are measured with two tests. Each count in the caption is the larger of the two, and the
white pixels are those of either. seizurecheck marks the first three failures of each rule set whose
pixels it can mark. Every other failure says why it has no marked picture:

- scene changes are counted over the whole picture
- a flash that moves is on other pixels at each change
- a pattern is kept as a rectangle, not as pixels
- a red flash whose whole area changes together is not counted for each pixel
- a failure found in the fields of an interlaced file, or in a file measured on several displays,
  gets no marks
- the frames before the failure could not be counted a second time with the same result: they could
  not be read again, the second count found no failure at that frame, or it differs by more than 2%
  or lacks a part of the picture. When it differs or lacks a part, the report gives both counts

Why: [ADR 0511](adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md) and
[ADR 0676](adr/0676-pixels-are-marked-when-the-second-count-is-within-2-percent.md).

[The flash map](#the-flash-map) shows where the picture flashed over the whole video.

A run writes the HTML report without being asked, as `<file name>.seizurecheck.html`, such as
`intro.mp4.seizurecheck.html`, in the folder you run seizurecheck from. A report of an earlier run
of the same name there is replaced. When that folder takes no file, the run writes it to the
temporary folder instead (`TMPDIR` on Unix, `TMP` or `TEMP` on Windows), where on Unix only
you can read it. The summary's line labelled "Report"
gives the path. When neither folder takes it, or it had to go again because its disk had no room for the
summary, that line says why, and the verdict and the exit code stay what they are. When the path was
already written by then, a second line labelled "Report" follows the summary, and the last one counts.
`--html PATH` writes the report to that path instead; a report there that can't be written then gives exit code 3, like any report you ask for. `--no-html`
writes no HTML report. With `--json -` the run writes no HTML report unless you give `--html`.
Why: [ADR 0356](adr/0356-a-run-writes-the-html-report-without-being-asked.md).

To get a PDF, open the HTML report in a browser, choose Print, and pick "Save as PDF" as the printer
or destination: in Chrome under Destination, in Edge under Printer, in Firefox under Destination as
"Save to PDF", and in Safari with File, then Export as PDF. A PDF that seizurecheck writes itself is
[issue 559](https://github.com/martinfrancois/seizurecheck/issues/559).

Both reports identify the input file by its name, its size and the SHA3-256 fingerprint of its
bytes, never by its folder. They also give the video's format, as a delivery QC record states it:
the frame count, the frame rate, the scan, and the codec and the container by FFmpeg's names. In
the JSON report these are `video.frames`, `video.frame_rate`, `video.scan`, `video.codec`,
`video.container` and `video.stream`, the index of the analysed stream in the file.
Each time in the JSON report also has `frame` and `timecode`, as
[Timecodes and frame numbers](#timecodes-and-frame-numbers) describes, null where the video has no
constant frame rate or the file states no timecode, and `pass`, as
[Times of an animated image](#times-of-an-animated-image) describes, null for a file that does not
loop. The length of a margin has none of them.

To check that a file is the one a report judged, calculate its fingerprint and compare it with
`input.sha3_256`. OpenSSL 1.1.1 or newer does that on every system (note that `openssl` on macOS
is LibreSSL, so older macOS versions may not support `-sha3-256`):

```sh
openssl dgst -sha3-256 video.mp4
```

`sha256sum`, `shasum` on macOS and `Get-FileHash` on Windows calculate other fingerprints, so their
value never matches.

### Reading the JSON report with a program

- **`end` of a failure or a warning is its last frame**, which is part of it. `end.seconds` is the
  time at which that frame starts to be shown, so cut after the frame and not at that time. With a
  constant frame rate, the first frame you can keep is `end.frame + 1`.
- **`until` of a count in `transition_counts` is the first frame after it**, which is not part of it, or
  the end of the last frame. In two places the frame at `until` can still be part of the count: where a
  time range ends before the video does, and at the last frame of a file that doesn't state how long it
  is shown. It is not part of it where another count of the same `kind` starts at that time. Where
  the fields of an interlaced video were measured, compare the times and not the frame numbers, because
  a count can change between the two fields of a frame.
- **A time range includes both `time_range.from` and `time_range.to`.**
- **`video.duration` is the end of the last frame**, or its start where the file doesn't state how long it is
  shown. The times of a looping animated image go on after it, up to `video.loop_duration`.
- **Every field is always there.** Where there is nothing to give it is `null`, or an empty list. An
  object with a `type`, a `source` or a `status` has the fields of that form: `viewing_condition` has a
  `screen` only where its `source` is `stated`.
- **Compare identifiers and fixed values, never sentences.** An identifier has hyphens, such as the
  `id` of a rule set, an interpretation, an evidence note or an entry of `not_covered`. A value of a fixed list has
  underscores, such as `luminance_flash` in `kind`. Both keep their meaning in every later release. A
  release can add new ones, so decide what your program does with one it doesn't know. An
  interpretation, an evidence note or an entry of `not_covered` can also stop appearing in a later
  release, even one that is in every report today, so don't rely on finding a certain one. The same goes for a value of a
  fixed list. A rule set you name with `--rule-set` keeps its identifier until a new major version.
  Without that option, a newer edition can take the place of an older one in any release. The names
  of the colours keep their meaning too. The names of the codec and the container are FFmpeg's and can
  change with its version.
- **These texts are for people**, and their wording can change in any release: `name` and `short_name`
  of a rule set, `edition`, `title`, `applied_reading`, `summary`, `clause`, `text`, `assumption` and `reason`.

[The schema](../crates/seizurecheck-report/schema/report.schema.json) says the same field by field. Why:
[ADR 0631](adr/0631-the-report-says-one-thing-in-one-way.md).

### The flash map

Under each rule set that counted any transitions, the HTML report shows where in the picture they
lie, added up over the whole video or over the time range you checked. The picture is divided into
square cells, 32 along its longer side, and each cell with transitions has a white square. The
larger the square, the more luminance and red transitions the cell has for each of its pixels, and
the legend gives the numbers. Below the squares lies one darkened frame of the video: the still of
the first failure listed or, when nothing fails, a frame from the middle of the video, or its first
frame when the file states no length.

The map shows where flashing happened, not where the video fails. A cell can hold many transitions
that never came with enough others within one second, and a video that passes can have a map. Each
rule set has its own, because each counts other transitions: the Trace Center proposal, for
example, leaves out those that fail its test of the area. Fast flashes that ISO and
the Trace proposal merge into two transitions for their limits are each on the map. A cut to a brighter
or darker scene adds transitions too, so a video with hard cuts can have squares over most of the
picture. The separate counts of scene changes, moving flashes and red areas are made over an area and
not for each pixel. They add nothing to the map, so a failure can lie in a part of the picture whose
cells show little.

The JSON report has the numbers in `flash_map`: `cell_pixels`, the side of a cell in pixels of the
frame, `columns` and `rows`, and in `luminance_transitions` and `red_transitions` one sum for each
cell, row by row from the top left. A sum divided by the pixels of its cell gives the transitions
per pixel. `flash_map` is null for a rule set that counted no transition. Where a file was measured on
several displays, or in its frames and its fields, each cell holds the largest number of any.
Why: [ADR 0591](adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md).

### The transition-count chart

Under each rule set the HTML report draws a chart of its count over the whole video, or over the
time range you checked, passing frames included. The JSON report gives the same counts in
`transition_counts`. A frame's count is the most transitions in the second up to that frame that
enough pixels each reach to break the rule set's area limit, in the whole frame or in one window.
Under the Trace Center proposal one pixel is enough, since a transition counts only once it has
passed the proposal's test of its area. For the NHK/JBA guideline the chart counts scene changes
as well.

The chart takes each count at the start of its frame and holds it until the next frame starts. In
the JSON report a stretch gives its first frame in `start` and the first frame after it in `until`,
so the next stretch can start where it stops.
Stretches where the count is 0 are left out of the JSON report and drawn at 0. Where the file
states no end, the chart stops at the start of the last frame.

A count can go on above the limit, so twelve flashes a second read 24 where 6 are allowed. Some
counts are lower bounds, and the real number can be higher:

- Scene changes are counted up to 4, one above the 3 a second the guideline allows, and flashes on an
  object that moves across the picture up to one above their limit.
- Slow red flashes, whose changes build up over many frames, are counted up to one above their
  limit.

The JSON report marks such a count with `lower_bound`, and the HTML report says "at least" before the
highest count.

A count alone does not predict a failure: the relaxed tier, its strength and duration limits and
the pacing rules decide the verdict too. Lines across the chart mark the count limits, and the
NHK/JBA chart has one more for the count above which the relaxed tier applies.

### The largest flash area of a pass

A flash that breaks the count limit on less than a quarter of the frame passes the rule sets that
measure the whole frame: ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline. The count
chart leaves it out, because it counts only where the area limit is met. So the reports also give the
largest flash area that stayed within the limit, with the time of the first frame that reached it,
such as "Largest area of luminance flashes within the area limit: 24% of the frame (the area limit
is 25%) at 0:00.56 (frame 14)". The JSON report has it in `largest_flash_areas`, and the summary
gives it for a rule set that passes.

It tells you how close the pass came. A crop, a new encode or a tone mapping can make the flash
larger, and a flash over 24% of the frame leaves less room for that than one over 2%. seizurecheck
draws no line between close and far, because no standard gives one.

A kind of flash that fails has no such line, since its failures give their areas. Neither have
luminance flashes as soon as one of them used the relaxed tier, also not a smaller one at another
time. The warning gives the area of the one that used the tier. WCAG 2.3.1 and the Trace Center
proposal have no such line at all: WCAG measures the area in a window, and the proposal fails for
any pixel over the count. Their `largest_flash_areas` is null in the JSON report. An empty list
beside a pass without a warning means that no pixel flashed more often than the limit allows. With
`--from` or `--to` there is one exception: a luminance flash can use the relaxed tier within the
range and break one of its limits only in the margin around it. Then the range passes, with neither a
line for luminance flashes nor the warning of the tier. A red flash that builds up over several
frames is not included, so the area of red flashes can be larger than given, or missing.

### Trace display focus

A failure under the Trace Center proposal has a display focus, a rectangle that shows the reader
where to look. It is the proposal's window, scaled to the file, that holds the most pixels over
the count at the first frame the failure reports. Of equal windows, the topmost and then the
leftmost is taken. The HTML report outlines it on that frame's still and on the still of the
failure's last frame, and the JSON report gives it in `focus` as `x`, `y`, `width` and `height` in
pixels of the frame.

The focus only guides the eye. Other pixels over the count can lie outside it, it stays where it
is while the failure goes on, and the area the failure gives does not depend on it. For a
[time range](#checking-a-time-range), the focus is taken at the first frame of the failure inside
the range, never at a frame of the margin before it. Under every other rule set `focus` is
`null`, and the still keeps its outline of the flash area, the window or the pattern.

## Failures, limits and warnings

Under each rule set the reports list every failure, and the summary its first one: what failed
(luminance flashes, red flashes, scene changes, a stationary or a changing pattern), when, each
measured value next to its limit, and the area. The reports add the clause. Where a failure
breaks a limit other than the flash limit, the reports name it, such as "Limit: the strength of
the relaxed tier, a run of more than 40 cd/m2" under the NHK/JBA guideline, and the summary gives
the same limit with the area, such as "runs of more than 40 cd/m2 on 50% of the frame (max 25%)".
A failure of ISO 9241-391:2016 5.3 says in the reports that the clause is a recommendation:
seizurecheck reports a pattern over its limits there as a failure all the same. A pattern failure
also gives in the reports the period of its stripes and when the pattern came on screen.

A failure starts at the first frame at which the video breaks the limit, and ends at the last
frame of the unbroken stretch that breaks it. For flashes, the first frame is the one at which
enough pixels to break the area limit, or under the Trace Center proposal one pixel, each hold
more transitions in the last second than the rule set allows, such as a seventh where 6 are allowed; for scene changes, the one at which the last
second holds more scene changes than the NHK/JBA guideline allows. The flashing or the scene
changes counted towards it began up to one second earlier. To see the whole passage, look from
one second before the failure's start, or from the start of the video when the failure starts
within its first second. A duration failure under the relaxed tier of the NHK/JBA guideline is
the exception: it starts once the flashing has gone on for too long, and gives the time the
flashing began. With a [time range](#checking-a-time-range), a failure that began before the range
starts at the range's first frame, and so does the time a duration failure gives for its flashing.
[ADR 0066](adr/0066-a-failure-is-an-unbroken-span-of-frames-over-the-area-limit.md) says why a
failure starts where the limit breaks and not at the oldest transition it counts.

For red flashes, the reports give the luminance at both ends of the sampled change on
the first failing frame. Both figures are in cd/m² on the display model the rule set uses.
The saturated red can be the dimmer colour. For example, the same dark red can alternate
with black or with white. The red test has no minimum luminance, because the standards name none.
A display shows black at about 0.05 to 0.1 cd/m² or less. When both figures are well below that, the
change may be invisible on such a display, and the failure stands all the same.

In JSON, `red_transition.status` is `measured` when `red_cd_m2` and `other_cd_m2` give the
two values. HTML rounds them to six decimal places. They describe the change at the start.
Brighter and dimmer colours can occur later in the span. The other statuses explain why
the reports give no numbers.

- `no_common_pair` means the sampled changes disagree or the analysis cannot tell which
  pair counts. For example, under WCAG a change elsewhere in the picture can end the
  exemption for two small bursts. Under ISO a patch can begin to fail while it stays
  still, when the count falls from 130 changes to 129 as the oldest change expires.
- `gradual_only` means only the count of gradual changes fails at the start. The analysis
  keeps no endpoint pair for these changes.
- `range_start` means the failure reaches the first frame of the requested time range.
  Its onset may fall before that frame.

[ADR 0457](adr/0457-report-red-transition-luminances.md) explains the evidence for this choice.

What to change in the video so a failure or warning goes away is on
[Fixing a failure](fixing-a-failure.md), with one section per kind.

A warning never changes a verdict. Each warning gives its time span, its clause and the area it
concerns.

Under ITU-R BT.1702-3, Ofcom and ISO 9241-391, seizurecheck warns of extended flashing when
frames near the limit fill at least 80% of a five-second span. It times luminance flashes and
red flashes separately. For either kind a frame counts when, in the last second,

- pixels with four or more runs cover more than a quarter of the frame, or
- pixels with more than six runs cover more than 1.5% of the frame.

The 1.5% share is a provisional choice for the warning
([ADR 0472](adr/0472-extended-flashing-counts-small-areas-over-the-count-limit.md)).
For example, a box covering 5% of the frame that flashes five times a second for ten seconds
can draw a warning while the video passes.

Under those three and the NHK/JBA guideline, seizurecheck also warns of a
[large flash within the area limit](#a-large-flash-within-the-area-limit).

Other warnings cover flashing within NHK/JBA's limits only under its relaxed tier, a
[possible flash on a moving object](#a-possible-flash-on-a-moving-object), patterns that together
exceed the limit, stripes seizurecheck did not count, a flowing pattern the text exempts, or a
pattern that left before it had been on screen for 0.5 s. The relaxed-tier warning covers its own
time span only. Flashing elsewhere in the video can still make the verdict a fail.

An analyser used in delivery can fail a programme for extended flashing. Harding FPA reports it as an
"extended failure" by a limit of its own
([ADR 0035](adr/0035-extended-flashing-is-a-warning.md)). So where a broadcaster asks for a Harding
test, run that test. It can fail a video that gets this warning, and it can also report an extended
failure where seizurecheck gives no warning, because the two measure it at different levels
([ADR 0051](adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md)).

### A large flash within the area limit

ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline allow any flash on up to a quarter of
the screen. The quarter comes from a 20-inch television seen from 7 times its picture height. On a
larger or closer screen the same share covers more of the view, and the risk grows with that.

So a passing flash draws this warning when it covers more than 0.006 sr of the view, the area that the
consensus of 2005 gives. The verdict stays, because the texts limit the share alone. The JSON report
has the angle in `solid_angle`. It is the area on the screen over the square of the distance, as if
the flash were in the middle of the view. For a range of distances it is taken from the nearest one,
where the flash covers most.

Without a stated screen, seizurecheck assumes a full 1920 by 1080 display at 3 picture heights,
where 0.006 sr are 3% of a 16:9 frame. State your own with `--screen` and `--distance`
([the viewing condition](#the-viewing-condition)). A flash that also fails, or that passes through
the relaxed tier, has no such warning, because that finding reports it. That holds too where it is over the area
limit only on another display or only in the fields of an interlaced file. With a time range, a
flash over the area limit draws none either when it broke a limit of the relaxed tier only in the
margin around the range. Then only a flash that moves can still have a warning, the one of the next
section.
[ADR 0533](adr/0533-a-flash-within-the-area-limit-that-is-large-in-the-view-draws-a-warning.md) has the sources.

### A possible flash on a moving object

Every rule set can give this warning. The lit area of the picture came and went more often than the
flash limit allows, but the places that flashed that often themselves are too few to count. Two
things look like this: an object that flashes while it moves, and lights in different places that
flash in turn. An object whose flashes overlap by more than half fails instead. Here they do not, so
seizurecheck can't tell which it is and gives no verdict on it. Look at the passage yourself.

With `--from` or `--to` there is one more case: a flash that moves can break a limit of the relaxed
tier only in the [margin around the range](#checking-a-time-range), while the range holds more
changes than the flash limit allows or still counts them. The range passes, and this warning is all
that reports the flash.

The area is the most that went bright or dark at once, estimated from a sample of the pixels. ITU-R
BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline warn above a quarter of the frame. WCAG
2.3.1 and the Trace Center 2024 proposal warn above a tenth of it, because ordinary movement can
reach their own, much smaller limit. On a small screen or a distant one their own limit can be more
than a tenth of the frame, and then they warn above that. Where the rule set already fails for
luminance flashes in the same measurement, or warns of its relaxed tier, a warning that begins and
ends within a second of those flashes is left out.

A video without this warning can still hold such a flash: a smaller one, a red one whose luminance
changes too little to count, or small objects that move and flash against each other. That is why the case stays under
[what seizurecheck does not check](#what-a-verdict-means).
[ADR 0463](adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md) has the method and
its numbers.

## Timecodes and frame numbers

A time in the reports is counted from the first frame of the video, such as `0:03.76`. Next to
it the reports give the frame number and, when the file states one, the timecode, such as
`10:00:03:19 (0:03.76, frame 94)`. The HTML report writes each failure, warning and still frame
that way and gives in a failure's heading how many frames it spans. The summary adds a line under
each failure and warning, such as `timecode 10:00:01:19–10:00:02:24, frames 44–74 (31 frames)`,
and its "Video" line ends with the timecode of the first frame and where the file states it.

The frame number counts the slots of the frame rate on the "Video" line from 0 at the first
frame. A frame missing from the file keeps its number unused, so the numbers after it still match
the clock and the timecode, also in a check of a time range. A video without a constant frame
rate, such as a variable-rate phone recording or an animated image, has no frame numbers and no
timecodes. A failure or a warning ends at its last frame, so `frames 44–74` counts both ends,
31 frames.

The timecode of the first frame comes from the container where it states one: the timecode of an
MXF file's material package, a timecode track of a MOV file, or a timecode tag. Otherwise it comes
from the video stream, such as the group of pictures header of MPEG-2 video in a transport
stream. A file that states it in neither, such as most MP4 files from a phone or H.264 in a
transport stream, gets frame numbers and no timecode. seizurecheck does not read timecode in the
picture, such as VITC. The JSON report gives the timecode in `video.timecode` with `source`,
`container` or `stream`. Where the start of a recording was left out, the container's timecode is
counted on to the first frame analysed. When seizurecheck can't tell how many frames were left out,
the reports give no timecode.

A timecode counts frames at the frame rate when that is a whole number, and at 24, 30 or 60 for
23.976, 29.97 and 59.94 frames a second. A `;` before the frames, as in `00:01:00;02`, marks drop
frame at 29.97 and 59.94: the labels of the first two frames of each minute, four at 59.94, are
left out, except in every tenth minute, so the timecode keeps up with the clock. A timecode the
frame rate can't count in, such as drop frame at 25 frames a second, is given in the report with
`frames_per_second` null, and no time gets a timecode. Why:
[ADR 0437](adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md).

### Times of an animated image

A viewer sees an animated image, such as a GIF, in a loop, so seizurecheck shows it again and again
for 5 s after its end and analyses all of that
([ADR 0078](adr/0078-animated-images-are-analysed-as-loops.md)). The report gives the length of the
file and the length of that loop, such as "0:04.08 long, analysed as a loop over 0:09.12". The file's
length counts each frame for as long as browsers show it, so it can be longer than the delays in the
file add up to. The JSON report gives the two in `video.duration` and `video.loop_duration`.

Times count on from the first frame through every pass. A failure or a warning past the first pass
also says where it lies in the file, such as "in the second pass, 0:00.30 to 0:00.40 of the file".
Look at the frames there to find what fails. Where the last frame of the file and the first one
follow each other, a loop can fail although one pass of it does not. The JSON report gives the pass
of each time in `pass`, with the time in the file.
Why: [ADR 0491](adr/0491-the-report-gives-the-length-of-an-animated-image-and-the-pass-of-each-time.md).

## When a failure may come from motion

seizurecheck counts the transitions of every pixel. When an edge moves across the picture, the pixels
it crosses turn brighter and darker just as they would in a flash, so a fast pan, a credits crawl
or a moving object can fail a rule set without anything flashing. Such a failure is a false alarm.
seizurecheck can't tell which failures come from motion.
[ADR 0140](adr/0140-motion-stays-in-the-flash-count.md) says why it counts them all. The
[research notes](README.md#research-notes) describe attempts to keep motion out of the count
and the flashes they could miss. [Issue 37](https://github.com/martinfrancois/seizurecheck/issues/37)
holds further measurements.

What seizurecheck measures is a sign. Where a picture moves, about as many pixels turn brighter as turn
darker in the same frame, close to each other. Where an area flashes, its pixels turn the same way
at once. For each failure for luminance flashes the JSON report gives, in `balanced_transitions`,
how many transitions of the flash area the failure has and how many of them lie in a box of the
frame where rising and falling transitions are about even. When at least an eighth of them do, the
failure names the interpretation `motion-counts-as-flashing`, and the HTML report says under the
failure, for example:

> 61% of the transitions of this failure are balanced. Transitions are balanced where about as
> many pixels turned brighter as darker in the same frame. Motion makes such transitions: a pan,
> scrolling text or a moving object. So do areas that flash in opposite directions, such as words
> that turn from black to white while their background turns from white to black, or lights that
> are lit in turn, and so does noise. seizurecheck cannot tell them apart and counts all of them as
> flashing, so the verdict is a fail either way. Where motion alone made them, the failure may be
> a false alarm. Where an area lights up and goes dark in place, the flashing is real. The still
> frames of this report show which it is.

The JSON report ends the note with "The still frames of the HTML report show which it is."

The summary gives the share in one sentence under the failure:

```text
100% of the transitions of this failure are balanced: it may be a false alarm if motion alone
made them, real if an area flashes; they count as flashing either way, and the report's stills
show which
```

Without an HTML report, as with `--no-html`, there are no stills to open, and the sentence ends
instead with `run again with --html PATH to write the report whose stills show which`.

To judge such a failure, open the HTML report and look at the still frames of the failure. If the
picture only moves between them, as a pan or scrolling text does, and no part of it turns bright
and dark again, the failure may be the false alarm this section describes. The verdict stays a
fail, and seizurecheck has no option that turns it into a pass. If an area lights up and goes dark in
place, treat the failure as real, whatever the share says.

The note never changes a verdict, and it does not say that a failure is motion. Real flashes carry
it too. The stroboscope on a moving arm in the reference footage is one: its LED flashes fail WCAG
2.3.1 with more than half of their transitions balanced, because the arm moves while it flashes and
the pixels of the arm outnumber those of the LED. A flash on a moving picture, such as gunfire in a
film, carries it as well, and so does flashing in opposite directions: words that turn from black
to white on a background that turns from white to black flash, and all of their transitions are
balanced. Look at the still frames to see which it is.

A failure whose flash area has fewer transitions than one box holds gets no numbers and no note:
the share of a handful of pixels says nothing. The box is 128 pixels a side at 1920 by 1080.
[ADR 0158](adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md) gives
the measurements behind the box, the share of one eighth and the floor.

## Which interpretations a failure rests on

Each rule set lists the interpretations its verdict relies on. The HTML report says before the
details of the rule sets how many different ones there are over all of them, and
`interpretation_count` in the JSON report has the same number: one that several rule sets list counts once.

An interpretation has a lenient reading: the reading of the text under which the fewest videos
fail. The verdict is always the one of the readings seizurecheck applies. For some interpretations
seizurecheck also works out, exactly, what their lenient readings would do to each failure, such as
`nine-frames-are-360-ms`: seizurecheck reads Ofcom's nine frames as 360 ms, and their lenient reading
is nine frames of the video. Under each failure the HTML report says one of these things:

- The failure rests on an interpretation alone: under its lenient reading seizurecheck would not
  report it. For example, "This failure rests on one interpretation alone, and under its lenient
  reading seizurecheck would not report it: the 9 frames are 360 ms, 9 frames at 25 frames per second
  (nine-frames-are-360-ms)." When several readings each remove it alone, the report names them
  all.
- No lenient reading alone removes the failure, but all those seizurecheck evaluates for it remove it
  together.
- The failure remains under every lenient reading seizurecheck evaluates for it, or seizurecheck evaluates
  no lenient reading for that kind of failure. The report then names the interpretations whose
  lenient readings seizurecheck does not evaluate, because they would need a stage of the analysis to
  run a second time or the file decoded again, and the failure can still rest on one of them.

Each of these sentences names an interpretation by the reading seizurecheck applies, with its
identifier in parentheses, so that a reader can look it up in the list of interpretations under the
rule set or in the JSON report. The JSON report gives that reading in `applied_reading`.

For a rule set the video fails, the HTML report says whether it "would pass under the lenient readings
seizurecheck evaluates", or would still fail. That covers the evaluated readings only, never every
reading of the text. Each interpretation in the JSON report says in `lenient_reading` whether
seizurecheck evaluates its lenient reading, whether the reading it applies is already the lenient one,
whether it does not evaluate it, or whether there is no other reading to test.

Some of these readings fill a point the text is silent on, and seizurecheck takes the stricter
side, the reading under which more videos fail. `nine-frames-are-360-ms` is one. When every
failure of a rule set rests on the same such reading, the summary and the HTML report name it next
to the fail, for example "every failure rests on the stricter side seizurecheck takes where the
text is silent: the 9 frames are 360 ms, 9 frames at 25 frames per second
(nine-frames-are-360-ms)". The verdict stays a fail. A choice of how to measure, such
as reading the red share in BT.709 primaries, and a reading whose lenient side leaves out a rule
the text states, such as ITU-R's red flash rule, are never named there.
Neither is one named when a flash that moves elsewhere in the picture broke the limit during a
failure and is left out of the list, since it may not rest on that reading.
[ADR 0453](adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md) lists the stricter
sides.
[ADR 0165](adr/0165-a-failure-says-which-interpretations-it-rests-on.md) lists every
interpretation with its lenient reading and its class.

## Proposals

The Trace Center 2024 proposal is a proposal, not a standard, and the report says so next to its
verdict.

## The viewing condition

WCAG 2.3.1 and the Trace Center 2024 proposal limit flashes to a part of the viewer's field of
view, and the rule sets with a pattern rule measure stripes in cycles per degree of it, so their
verdicts depend on how large the picture is and how far away the viewer sits. A
file says neither. By default, seizurecheck fits the picture inside a landscape display of
1920 by 1080 CSS pixels. A square or upright video leaves space at the sides. A film wider
than 16:9 leaves space above and below. The check treats each pixel as square, even when
the file asks the player to stretch the picture.

On that display, WCAG uses a 341 by 256 pixel window, as in the Trace Center's WCAG test
videos. The Trace Center proposal uses a 416 by 416 pixel window
([ADR 0021](adr/0021-viewing-condition-default-with-override.md)). For patterns, seizurecheck
assumes viewers sit 3 to 9 times the screen height away, the range published for
television at home
([ADR 0339](adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md),
[ADR 0431](adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md)).
Stripes look finer from further away, so a stripe pair counts when it is in the band of widths
from any distance in that range, and a pattern failure gives its stripe period in cycles per
degree from both ends of it.

For web content, and for any video whose viewers' screens you do not know, use the WCAG verdict
in CSS pixels: of the default, or at the size a page shows the file, as
[Checking content of a web page](#checking-content-of-a-web-page) says. WCAG technique G176 gives
the 341 by 256 pixel estimate for general web content.

State a screen only for a display you know, such as a screen in a shop window or a venue, or a
phone as [Stating a phone screen](#stating-a-phone-screen) says. Give its size and the closest
distance a viewer can be from it, or the closest and the farthest. WCAG then measures the rectangle that technique G176 gives for a known display, 10 degrees wide and 7.5
degrees high, and the Trace Center proposal the square with the area of a 10 degree circle
([ADR 0070](adr/0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md),
[ADR 0367](adr/0367-wcag-gets-the-known-display-rectangle-of-technique-g176-on-a-stated-screen.md)).
Both also measure a rectangle 10 degrees high with the area of that circle, standing up, and the
Trace Center proposal lying down too, so a tall column that covers a quarter of the circle fails.
A frame fails when it fails in any of these windows. WCAG reports the flash area as a share of
the window where it found the failure. The Trace Center proposal reports a share of the whole frame.
The JSON report gives the extra windows in `other_windows`, and the HTML report names every window
([ADR 0445](adr/0445-a-stated-field-is-also-a-rectangle-as-tall-as-the-ten-degree-circle.md)).
That WCAG window can be larger than the default's, so a flash that fails by default can pass
for a stated screen. For a 1920 by 1080 video shown as large as the screen allows:

| Stated screen | Distance | WCAG window in pixels | Area against the default's 341 by 256 |
| --- | --- | --- | --- |
| 27-inch monitor, 598 by 336 mm | 700 mm | 393 by 295 | 1.3 times |
| 14-inch laptop, 310 by 174 mm | 500 mm | 542 by 407 | 2.5 times |
| 55-inch television, 1218 by 685 mm | 2,500 mm | 688 by 516 | 4.1 times |
| 6.1-inch phone held sideways, 141 by 65 mm | 300 mm | 870 by 653 | 6.5 times |

The window gets smaller as the viewer comes closer or the screen gets larger: the 27-inch
monitor gives a smaller one than the default from 608 mm or closer.

`--screen` takes the diagonal, as screens are sold, or the width and height of the screen's
picture, and `--distance` the distance from the viewer's eyes. Each value needs its unit, `mm`,
`cm`, `m` or `in`, right after the number, and takes decimals
([ADR 0369](adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md)):

| Screen | Option | What seizurecheck takes |
| --- | --- | --- |
| A diagonal | `--screen 27in` | A screen of the video's own shape, the largest picture a 27-inch screen shows; for patterns also a 16:9 screen of 27 inches turned the other way |
| Width and height | `--screen 598x336mm` or `--screen 59.8x33.6cm` | That picture; the video fills it as far as its shape allows |
| Distance | `--distance 70cm`, the same as `0.7m` or `700mm` | That distance |
| Several viewers | `--distance 50cm..150cm`, the nearest and the farthest | For patterns every distance between the two; for the flash windows of WCAG and the Trace proposal the two ends; for the warning of a [large flash](#a-large-flash-within-the-area-limit) the nearest |

Use a range when viewers sit at different distances. A run at the nearest and one at the farthest
can both pass a pattern whose stripes are too coarse for the one viewer and too fine for the other,
and a range finds it. A flash can still fail only from a distance between the ends, which
[What a pass does not cover](what-a-pass-does-not-cover.md) describes
([ADR 0590](adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md)).

A diagonal gives the smallest windows, and so the lowest flash area limits, of any screen of that
size. Stripes look finer on a smaller picture, so for patterns a diagonal also counts the coarse
stripes that a 16:9 screen of that diagonal shows, turned the other way from the video: a
vertical video as on a monitor, a landscape video as on a phone held upright
([ADR 0442](adr/0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md)).
A screen longer than 16:9, such as most phones, shows the video smaller still, and stripes too
coarse to count on the 16:9 screen can count there. State the width and height of the screen's
picture for the exact verdict.

The example below is the 23-inch screen seen from 711 mm that the Trace Center proposal works out
its 416 by 416 window for. There WCAG measures a field of 468.5 by 351.5 pixels, and the Trace
proposal one of 416.3 by 416.3, nearly its default window. `--screen 23in --distance 71cm` states nearly the same screen by its diagonal:

```sh
seizurecheck --screen 509x286mm --distance 711mm video.mp4
```

When a verdict rests on the default, the summary's line labelled "Screen" says what it assumed and
gives an example of the two options, as shown in [The summary](#the-summary). With both options
it gives each value as you stated it and, where you gave another unit or a diagonal, in
millimetres: "23in diagonal (509.2×286.4 mm), seen from 71cm (710 mm), as you stated". The JSON
report has both in `viewing_condition`, with the farthest distance of a range in
`farthest_viewing_distance_mm`. The distance or range you state replaces the range of distances the
default assumes for patterns.
The fixed values of the photometric model, such as white at 200 cd/m2, are no assumption you can
change, and only the reports give them.

### Stating a phone screen

The default display is landscape for every video, so an upright or square video is judged with
bars at its sides ([ADR 0429](adr/0429-a-portrait-or-square-video-keeps-the-landscape-default-display.md)).
For viewers who watch it full screen on a phone held upright, check it a second time with the
phone's screen and read both verdicts. For a phone 70 mm wide and 150 mm tall, seen from 30 cm:

```sh
seizurecheck video.mp4
seizurecheck --screen 70x150mm --distance 300mm video.mp4
```

The two displays fail different things. On a 1080 by 1920 video, a band of 114 full-width rows
that flashes 5 times a second fails WCAG on the default display and passes every rule set on the
phone, because the phone's 10 degree window holds more pixels. Still upright stripes over the whole
frame, 2 white and 3 black pixels a pair, pass every rule set on the default display and fail ISO,
ITU-R, Ofcom and NHK/JBA on the phone, because from 30 cm they are inside the band of stripe
widths that count.

## Checking content of a web page

WCAG's Understanding page for 2.3.1 says to check content at the largest size a user may view it.
On a web page that size is in CSS pixels, and `--shown-at` states it: the width and height at
which the page draws the file's picture at 100% zoom, in whole CSS pixels with the unit `px`
([ADR 0370](adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md)). WCAG then
measures its 341 by 256 CSS-pixel block and the Trace proposal its 416 by 416 square at that size,
scaled to the file's pixels in each direction. Which size to state:

| Content | What to state | Example |
| --- | --- | --- |
| An image: a GIF, an animated PNG or WebP | The size the page shows it at, from its `width` and `height` or its styles | `--shown-at 300x200px` |
| A video with no full-screen control, such as a banner | The size of the video element's picture | `--shown-at 640x360px` |
| A video with a full-screen control | Nothing for the default of 1920 by 1080, or the size the video's picture has full screen on the largest screen your viewers use, in CSS pixels at 100% zoom: a 16:9 video on a screen of 2560 by 1600 is drawn at 2560 by 1440 | `--shown-at 2560x1440px` |

- **Browser zoom** makes a CSS pixel larger. An image drawn at 300 by 200 CSS pixels at a zoom of
  200% covers what 600 by 400 cover at 100%: state its drawn size at that zoom, after the page
  reflows, times the zoom, `--shown-at 600x400px`, also where the page then clips the image or
  scrolls. The largest zoom the page allows is the strict choice for a flash in one place, since
  it makes the window smallest. Flashes apart from one another can fail only at a zoom where one
  window reaches them all and is still small, which can be any zoom in between, so check each
  zoom the page allows at which the image's drawn size differs. A full-screen video fills the
  screen at any zoom.
- **A larger CSS viewport makes the WCAG limit smaller.** A 1920 by 1080 video full screen on a
  display of 2560 by 1440 CSS pixels, such as a 1440p monitor at 100% scaling, gets a WCAG field
  of 255.75 by 192 pixels of the frame, in a window of 256 by 192, and a limit of 12,276 flashing
  pixels, where the default's window of 341 by 256 allows 21,824. A flash of between the two in
  one 256 by 192 window passes by default and fails with `--shown-at 2560x1440px`.
- **A small image gets the whole block.** A 300 by 200 GIF shown at 300 by 200 lies in one 341 by
  256 block, and a quarter of the block, 21,824 pixels, may flash: a flashing patch of 150 by 120
  passes and one of 200 by 150 fails. By default the same GIF fills a 1920 by 1080 display, 5.4
  times as large, and the 150 by 120 patch fails.
- **Another shape than the file's.** A size of another shape than the file is a picture the page
  stretches, as an `img` does by default, and seizurecheck scales each direction on its own, as
  the page does. When the page letterboxes the picture in its element (`object-fit: contain`) or
  crops it (`cover`), state the picture's own drawn size, not the element's: the element's size
  gives a window of another shape than the page's, which can pass a hazard as well as fail one.
  For a pattern on a stretched picture, the cycles per degree a failure gives are bounds, not
  the figure of the stripes' own direction, and the HTML report says so. The figure from the
  nearest distance is taken along the direction in which the page draws a pixel larger, so the
  stripes have at least that many; the one from the farthest along the direction in which it
  draws a pixel smaller, so they have at most that many.

The patterns are seen from the default's distances, 3,240 to 9,720 CSS pixels, 3 to 9 heights
of a 1080-pixel-high display. `--shown-at` takes no `--screen` or `--distance`: those describe a
screen in millimetres seen from a distance, and WCAG then measures another field. The summary's
line labelled "Screen" reads "shown at 300×200 CSS pixels, as you stated", and the JSON report's
`viewing_condition` has `source` `shown_at` with the size.

Check the file the page loads where there is one. For content the page draws itself, such as CSS
animation, a canvas or a script, record the screen.
[Recording what a web page draws](recording-web-content.md) says how to record without losing a
flash and how to keep the sRGB light model of a web page.

## Interlaced video

An interlaced frame holds two fields, taken one after the other: at 1080i25, 50 fields a second.
seizurecheck measures such a file in two ways and fails a rule set when either fails:

| Measurement | What it sees | What it misses |
| --- | --- | --- |
| The frames | Each frame as decoded, both fields woven into one picture at the frame's time | A flash from one field to the other, such as a strobe filmed at 50 pictures a second |
| The fields | Each field on its own, its rows repeated to full height, at twice the frame rate | Some patterns and scene changes that only the woven frame shows |

Each failure says which measurement found it: "in the frames" or "in the fields" in the summary,
`found_in` in the JSON report and a sentence under the failure in the HTML report.

The fields come from a model, spatial-bob-repeat: each field keeps its own rows and repeats them
to fill the rows of the other field, in the stated field order. It is an assumption about how a
player shows the fields, not a claim about your player. A still line one row high is in one field
only, so the fields can fail it where the frames pass. The summary and the reports name the
assumption.

The model measures a file whose time for each picture and field order it can read:

| File | Where each picture's time comes from |
| --- | --- |
| MPEG-2, H.264, ProRes, DNxHD or Canopus HQ, HQA and HQX in MXF | The edit rate of the track, one picture per edit unit |
| MPEG-2, H.264, ProRes, DNxHD, Motion JPEG, uncompressed Avid video or Canopus HQ, HQA and HQX in MOV or MP4 | The sample table of the track, every picture of one duration |
| MPEG-2 in an MPEG transport stream | A timestamp on every frame, matching the sequence's frame rate |
| H.264 frame pictures in an MPEG transport stream | A timestamp on every picture, two ticks of the active sequence clock apart |
| MPEG-2 frame pictures in an MPEG program stream | The sequence rate and picture order, checked against the time of the first picture in each packet |
| FFV1, Motion JPEG, uncompressed Avid video or Canopus HQ, HQA and HQX in an indexed AVI file | The stream header's rate, one frame per chunk |

The fields are measured in the order the decoder flags on each picture. The decoder flags none for
Motion JPEG and uncompressed Avid video, whose fields are measured in the order in which they are
coded, and for Canopus HQ, HQA and HQX, whose pictures state it. A MOV, MP4 or MXF track can state
the other order: FFmpeg's MOV writer, for one, stores bottom field first for ProRes and MPEG-2
pictures flagged top field first. A player that follows the track shows each pair of fields the
other way round, and can show a flash the measured order misses. The summary and both reports then
name flashes in that order under **Not checked**, for example "flashes when a player shows the
bottom field first as the container states (the fields were measured top field first)".

In a transport stream, MXF or MOV, seizurecheck also measures the fields when MPEG-2 codes a
frame as two field pictures in one packet. The first coded field picture tells which field comes
first.

The fields are measured on where the pictures get another size, another shape or other colours, as in a recording
that goes from 576i to 1080i. They end where interlaced pictures turn into progressive ones, and the report says
when. In a file that starts with progressive pictures no field is measured.

A picture in Apple Intermediate Codec, SpeedHQ or MagicYUV can say that it holds two fields and not which one is
shown first. Where the container does not say either, "Video" reads "interlaced, field order not stated". seizurecheck
measures only the frames of these files.

An elementary MPEG-2 stream (`.m2v`) has no container timing, so seizurecheck measures frames
only. The same limit applies to a fragmented MP4 file, a file whose pictures last for different
times and a program stream without a starting time. In an MPEG program stream the field
model requires frame pictures. A pair of separately timed field pictures does not establish
one time for the whole frame.
The report names flashes between the two fields as not checked, and the summary, the JSON report
(the entry `flashes-between-fields` of `not_covered`) and the HTML report say which condition the file does not meet, for
example "the field model cannot prove the exact time of each picture", and what in the file
showed it.

When the model stops part way through the part of the file checked, for example at a picture
without a timestamp, the failures the fields found up to there stay. The JSON report gives the
time and the reason under `presentation.stopped`, and flashes between the two fields stay in
`not_covered`. When it stops before a time range starts, the fields are not measured, and the
reports say where and why.

The fields take a second pass over the file at twice the frame rate, so an interlaced file the
model measures takes longer: a 4 s clip of standard definition took 16 s instead of 5 s. When the fields would not fit in memory, the frames keep their verdict and
the summary says the fields were not measured.
[ADR 0364](adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md) has the decision,
[ADR 0264](adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md) the model,
[ADR 0425](adr/0425-h264-transport-streams-need-a-time-for-each-frame.md) the H.264 transport clock,
[ADR 0426](adr/0426-mpeg-program-streams-time-pictures-in-display-order.md) the MPEG program clock,
[ADR 0368](adr/0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md) the container
timing and [ADR 0414](adr/0414-the-field-model-admits-mpeg-2-field-pictures.md) the checks on
MPEG-2 field pictures.

## Checking a time range

`--from TIME` and `--to TIME` check only the part of the file between the two times, counted
from its first frame and both included. A time is seconds, such as `90` or `90.5`, minutes and
seconds, such as `1:30.5`, or hours, minutes and seconds, such as `1:01:30`. It can also be a
timecode, such as `10:00:03:19`, or `00:01:00;02` in drop frame, counted from the
[timecode of the first frame](#timecodes-and-frame-numbers), or a frame number with `f` after it,
such as `94f`, so you can check the frames a failure list gives. Either option can be
left out: `--from 5:00` checks from 5 minutes to the end, `--to 30` the first 30 seconds. A `--to`
after the end of the file checks to the end. For a range that runs to the end the summary says where the
file ends, or for an animated image where its loop ends. A frame
counts as inside the range by the time it starts, the time the reports give it. A timecode or a
frame number takes in its frame even when the file rounds the frame's time: the range runs from a
quarter of a frame before the frame of `--from` to just before three quarters of a frame after
the frame of `--to`, where the next frame's times begin, and the summary states it at those
times.

```sh
seizurecheck --from 5:00 --to 5:20 film.mov
```

A verdict then covers that time range only. It is not the file's verdict and says nothing about
the rest of the file: a file whose range passes can fail elsewhere. The summary says so right
after its first line, the HTML report near its top, and the JSON report in its `time_range`, which is null
for a check of the whole file.

Under WCAG 2.3.1 and the four broadcast rule sets (ISO 9241-391, ITU-R BT.1702-3, Ofcom and
NHK/JBA), seizurecheck analyses every frame from the start of the file up to the end of the range,
and so does every check that includes one of them, the default among them. A transition in these
rule sets can start at a turning point of any age, so a flash in the range is counted as it is in a
check of the whole file only when the frames from the start are analysed. A check of a range late in
a long file therefore takes about as long as decoding and analysing the file up to the end of that
range.

Only the Trace Center 2024 proposal on its own can start later than the file's start: it reads a
margin before the range, so that the flashes just before it count. Any check that includes the Trace
Center proposal, as the default does, also reads up to 20 ms after the range. The margin before is
the longest that the Trace Center proposal looks back. It looks back over the second in which it
counts transitions, the second for which a pixel keeps the direction of its last transition, the
time a transition at its start looks back over, the 15 ms within which fast flashes merge, and the
20 ms within which changes must be in step. The JSON report gives both margins in its `time_range`,
and the summary and the HTML report say where the reading began. When the reading began at the
file's start, `margin_before` reaches back to the first frame. Nothing found before the range is
reported. A failure or a warning that goes on across an edge of the range is reported for the part
inside it. seizurecheck decides whether a pattern draws a warning over every frame it read. A
pattern that began before the range can therefore draw a warning for its part inside the range.

The verdict for a range is the verdict a video would get that holds only the frames seizurecheck
read, from where the reading began to the end of the margin after. For the Trace Center proposal on
its own, the margin before is long enough for a flash in the range to count as it does in a check
of the whole file: a count looks back one second, and each change in that second looks back one
more second to see whether it continues a change in the same direction. seizurecheck forgets a
pixel's last change after that second, so nothing older than that margin decides a flash under that
rule set.

A check of the whole file can still give another result at an edge of the range. A failure that
goes on across an edge is reported for the part inside, with its area taken over those frames. A
warning of extended flashing needs five seconds of flashing, so one whose five seconds end after
the range is not in the range's report. A
pattern that appears less than 0.5 s before the end of the frames seizurecheck read can get a
short-pattern warning in the range, where the whole file shows it for longer and fails it after
the range. An uncounted pattern that appears there gets no warning in the range, where the whole
file warns once it has lasted 0.5 s.

On the real footage, each of 26 ranges reports the failures and warnings the whole file has on
its frames, see `docs/reference-set/real-footage.md`. To know the file's verdict, check the whole
file.

Under the Trace Center proposal on its own, the frames before the margin are decoded and skipped, so
a check of a range near the end of a long file still takes the time to decode the file up to there.
Whatever the rule sets, decoding stops after the range, any margin after it and the few frames the
decoder reads ahead, so seizurecheck does not see damage later in the file, and the JSON report
gives no duration for the file. A range that ends where it starts or before, or that starts at or
after the end of the file, gets no verdict and exit code 3.

A timecode or a frame number is counted at the frame rate the file states, before seizurecheck
reads the frames. A file that states no frame rate, a timecode in a file that states none, or a
timecode before the first frame's gets no verdict and exit code 3. So does a check whose frames
then turn out not to keep the rate the file states: give that range in seconds.

## How many threads the analysis takes

seizurecheck analyses each frame on one thread per processor. When it checks a whole file on at least
four threads, it also decodes H.264, HEVC, VP9, AV1 and ProRes on several
([ADR 0395](adr/0395-frame-threaded-decoding-with-single-thread-fallback.md)). Everything else decodes
on one thread. `--threads N` holds the analysis to N threads, for example to leave the machine free for
other work. The verdicts and the reports are the same for every N, in every run and on any number of
processors.

## How much memory the analysis takes

Most of the memory the analysis holds is planes of the frame's size, which stay the same however
long the file is; the times of the frames and the failures found so far add a little with every
frame. How much it holds depends on the picture size, the selected rule sets, the frame rate, whether
a screen and a distance are stated, and how much of the picture flashes.

Before the analysis starts, seizurecheck makes two estimates and compares them with the memory the
system has available, or with what a control group of the process allows:

- The first is for ordinary video. When it does not fit, the run ends with exit code 3 and says how
  much the analysis needs and how much there is. A picture of more than 4096 by 2048 pixels that has more
  than twice the pixels that fit ends the run before it is decoded, also when the file has another video
  stream that fits. Cover art, or a video stream that can't be the one seizurecheck reads, may have four
  times as many pixels ([ADR 0737](adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md)).
- The second is for video that flashes over the whole frame. When only this one does not fit, the
  analysis starts, and standard error first warns that if memory runs short the system may end it
  with no verdict, no report and no message from seizurecheck.

A video can also bring a warning while the analysis runs. When two of its frames are 1/65 second apart
or less, ISO 9241-391 can need a count of its own from there on. Under all six rule sets that takes up to
0.6 GB more at 1920 by 1080 and 2.2 GB more at 3840 by 2160 than the second estimate below. Video with even
frame times has such frames from 65 frames per second on. Up to 80 the warning can then come with the first
ones, and from 81 on the second estimate has that count in it.
Other video can have a pair of them where it was cut or joined
([ADR 0652](adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md)).

Under all six rule sets, at up to 60 frames per second, in a run that writes a report:

| Picture | First estimate | Second estimate | Machine with 8 GB | Machine with 16 GB |
| --- | ---: | ---: | --- | --- |
| 1920 by 1080 | 2.6 GB | 3.3 GB | Starts; no warning when 3.3 GB are available | Starts; no warning when 3.3 GB are available |
| 3840 by 2160 | 9.6 GB | 12.5 GB | Exit code 3; one rule set alone needs at most 5.4 GB | Starts when 9.6 GB are available; warns below 12.5 GB |

For [the flash maps](#the-flash-map), the estimates count up to 20 bytes per pixel, 0.05 GB at 1920 by
1080 and 0.2 GB at 3840 by 2160. That is more than the maps take. A run with `--no-html` and without
`--json` makes no maps, and the estimates leave them out.

With `--screen` and `--distance`, WCAG 2.3.1 is measured in two 10 degree fields and the Trace
proposal in three, for a range of distances from both ends, and the estimates count each
([ADR 0574](adr/0574-the-memory-estimates-count-the-other-fields-of-a-stated-screen.md)).

Each frame per second above 60 adds 4 bytes per pixel to the first estimate. To the second it adds 4
for each rule set and at most 13. Under all six rule sets that is 0.5 and 1.7 GB more at 1920 by 1080
and 120 frames per second, and 2.0 and 6.5 GB more at 3840 by 2160. Both are estimates: a file can
need more than either. In the clips measured for them at 60 frames per second or fewer, ordinary video
peaked at 2.1 to 2.3 GB at 1920 by 1080, and stripes that flash over the whole frame at 2.8 to 3.1 GB. At
3840 by 2160 ordinary video peaked at 8.1 GB with the Linux program of version 0.7.0.
[ADR 0576](adr/0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md) has the
figures and how they were measured.

With more memory than the second estimate and at least four threads, seizurecheck checks the patterns of a
whole progressive video in SDR or sRGB in a faster way that holds a few frames at once. Under all six rule
sets that starts from about 2.0 GB available at 1280 by 720, 4.2 GB at 1920 by 1080 and 16.1 GB at 3840 by
2160. Ordinary clips then took a tenth to a third of the time. Red that flickers over the whole picture can
take twice as long
([ADR 0651](adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md)).
WCAG 2.3.1 and the Trace proposal have no rule for patterns, so alone they gain nothing from it.

With much more memory it keeps more frames at once to go faster still. Under all six rule sets at 1920 by
1080 on four threads it does so from about 12.0 GB available, and a flashing video then peaked at 5.4 to
6.3 GB without an HTML report.
The pictures for the HTML report wait in [a temporary file](#how-much-disk-space-the-html-report-takes).
They take memory only when there are few of them, no folder takes the file, or the disk has no room.
Neither estimate counts them, so the run can then need more than both.

A ProRes file decodes on several threads only when their pictures fit beside the second estimate: up to
0.3 GB at 1920 by 1080 and 1.1 GB at 3840 by 2160. For interlaced video that estimate counts the
fields, at twice the frame rate. With less memory it decodes on one thread, which is
slower. It also does so where these pictures would leave too little memory for one of the faster ways above
([ADR 0603](adr/0603-prores-decodes-on-several-threads-when-their-pictures-fit.md)).

To hold seizurecheck to less, for example under the limit of a service or when several checks run
side by side, state the memory each may take with `--memory`, such as `--memory 4GB` or
`--memory 1500MB`. A GB is 1,000,000,000 bytes and an MB 1,000,000 bytes, as in the messages. The
verdicts and the reports stay the same. Checking fewer rule sets with `--rule-set` needs less.

At 7680 by 4320, 8K, a clip of HEVC peaked at 4.3 to 4.8 GB under the Trace proposal and 5.4 GB under
WCAG 2.3.1. Under all six rule sets the estimate is about 37.9 GB with a report, and the analysis needs a
machine with that much memory available
([the figures](performance.md#7680-by-4320-pixels)).

## How much disk space the HTML report takes

A run that writes an HTML report keeps the pictures for it in a temporary file until the reports are
written, so it needs room for the pictures and the reports at the same time. The pictures usually
take about three quarters of the size of the HTML report, or less when several rule sets fail at the
same frames. For a film of two hours under all six rule sets that is by estimate about 3.2 GB, beside a
report of 6.0 GB in [a measured film](performance.md#full-dominion-at-version-100). It can be more, because the
file also keeps pictures of frames that no failure needs in the end. A run with `--no-html`,
or with `--json -` and no `--html`, keeps no pictures.

The file goes into the folder of the report: that of the path `--html` gives, otherwise the folder you
run seizurecheck from. When that folder takes no file, it goes to `/var/tmp` on macOS and Linux, and
otherwise to the temporary folder.

When the disk has no room for the pictures and the reports, the pictures move into memory, and the
reports are the same as on a disk with room. While the video is read, the oldest pictures are dropped if
the others need their place in memory, and are read from the video again at the end, which takes longer. The pictures take no more memory than the system has
available and `--memory` leaves. When the memory has no room for them either, the HTML report can lose
its still frames, and a warning on standard error then says so. The verdict and the JSON report stay
the same ([ADR 0605](adr/0605-the-pictures-of-the-report-leave-a-full-disk.md)).

A disk that is too small for the reports themselves is another matter. A report you asked for then ends
the run with [exit code 3](#exit-codes). An HTML report you did not ask for goes to the temporary
folder, and is left out only when that has no room either. When it takes the last room of the disk that
the summary goes to, as with `> summary.txt`, seizurecheck removes it, and the summary says so
([ADR 0606](adr/0606-the-report-nobody-asked-for-leaves-the-summary-its-room.md)).

The system deletes the temporary file when the run ends, also when you interrupt it. A run stopped
while it writes a report can leave a file in that report's folder. The name of this file starts with a
dot and ends in `.seizurecheck-partial`. You can delete it.

## The self-test

`seizurecheck --self-test` shows whether the copy you installed gives the reference verdicts on your
machine. It needs no video and no network, and it took about half a minute on a busy desktop
machine:

```console
$ seizurecheck --self-test
Self-test: 72 of 72 cases gave the expected verdict.
```

The program holds 26 clips, each shorter than two seconds. It writes each to a temporary file and
checks it as it checks your files, from the decoder to the exit code. A case is the verdict on one
clip under one rule set. The clips are

- 20 videos of the [Trace Center's test media](https://github.com/traceRERC/pse-test-media), with
  the verdicts its lists give under WCAG 2.3.1, ITU-R BT.1702, Ofcom, ISO 9241-391 and the Trace
  Center 2024 proposal. Most lie close to a limit, on the area, the brightness, the colour or the
  number of flashes;
- 6 clips of still stripes from seizurecheck's own test set, on both sides of the limits on the
  number, the area and the contrast of the stripes under ITU-R BT.1702, Ofcom, ISO 9241-391 and
  NHK/JBA.

The rule sets are not all tested on the same limits:

- WCAG 2.3.1 is tested on the number and the area of luminance flashes only. The Trace Center's
  lists have no red flash for it.
- NHK/JBA is tested on stripes only, because no published list gives verdicts on flashes for it.

| Exit code | Meaning |
| --- | --- |
| 0 | Every case gave the expected verdict. |
| 1 | At least one case did not. The lines below the count name it. Do not rely on the verdicts of this copy on this machine, and [report it](https://github.com/martinfrancois/seizurecheck/issues). |
| 3 | The self-test could not finish, for example because the folder for temporary files takes no file or a check needs more memory than the system has available. It does not show that this copy gives the reference verdicts. The lines below the count name each clip that was not checked. If they say that the check of a clip ended with a signal or another code and memory was not short, [report it](https://github.com/martinfrancois/seizurecheck/issues). |

With code 0, this copy gave the reference verdict in each of these cases on your machine. That says
nothing about any video of yours, about a limit that no clip tests, or about formats that no clip
has, such as HDR, interlaced video or a codec other than H.264.

## Damaged and cut files

seizurecheck refuses a file in which the decoder finds damage. Some damage leaves a file that is still
well formed, for example a stream that was cut at a frame boundary or lost a frame that no other
frame depends on. Such a file decodes without an error, and seizurecheck analyses the frames it has.
Check the duration and frame count in the report against what you expect: the summary's line
labelled "Video", the HTML report's "About this report" box, or `video.frames` and
`video.duration` in the JSON report. For an animated image the duration is that of one pass, while
the count covers [every pass measured](#times-of-an-animated-image). For a [time range](#checking-a-time-range) the count is the
frames of the range and its margins, not of the whole file.

Where the frames sit on the grid of the stream's frame rate and leave a slot of that grid empty, the
summary and the HTML report say how many slots hold no frame and where the first and the last are,
and the JSON report gives them in `video.empty_frame_slots`. The verdicts
stay as they are. A lost frame can be one that flashes, so a pass says nothing about these slots.
Each such slot either lost its frame or shows the frame before it for longer, as in a screen
recording whose encoder leaves out a frame that repeats the one before: the times alone do not
tell the two apart. With `--from` or `--to`, the note covers the frames seizurecheck read around the
range too, and its times say where each slot is. Frames that step by other lengths than whole
frames of the rate, or as often by two frames or more as by one, get no note, and neither does an
animated image. Why:
[ADR 0206](adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md).

An elementary stream, such as a bare `.h264`, `.hevc`, `.obu` or `.m2v` file, an MPEG transport or
program stream and a raw DV file state neither the length of the video nor its number of frames.
For such a file the summary and the HTML report say that a file cut at a frame boundary looks
complete, and the JSON report gives `video.unstated_length`. Where an H.264, HEVC, MPEG-1 or MPEG-2
video stream with B pictures was cut after a picture coded ahead of pictures shown before it, the
order its pictures are shown in has a hole near the end, and the sentence says how many frames the
hole leaves out, as `video.unstated_length.missing_at_the_end` does. The verdicts stay as they are:
they are those of the frames a player shows. Why:
[ADR 0217](adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md).

AVI, IVF, FLV, ASF, Ogg and NUT files state how long the whole file is: an index and a frame
count, a file size, a count of data packets, a flag on the last page of the video stream or an
index at the end. seizurecheck refuses a file that falls short of it as damaged, the same way as a
file cut inside a frame. A writer that writes to a pipe cannot go back to fill in the length of
an AVI, IVF, FLV or ASF file and leaves it out, and such a file gets the same note as an
elementary stream. Why:
[ADR 0222](adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md).
A GIF file ends with a trailer and an APNG file with an `IEND` chunk, and seizurecheck refuses one
that ends without it as damaged. Why:
[ADR 0304](adr/0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md).
An animated WebP states its length in its header. seizurecheck refuses one that is shorter, or that has
frames after the stated end, and passes over other data there, unless FFmpeg cannot read it. One whose writer
left the length out, as the encoder `libwebp` of FFmpeg does in a pipe, gets the note. Why:
[ADR 0615](adr/0615-an-animated-webp-is-held-against-the-length-its-header-states.md).

If a file contains two PNGs in a row, a viewer that stops at the first `IEND` chunk shows only
the first picture. seizurecheck [refuses the file](adr/0412-a-png-file-that-holds-a-second-png-after-the-first-is-refused.md)
and names the byte where the second PNG starts. You can split the file there to recover the
pictures. A still image on its own gets no verdict. If the pictures form an animation, export
it as an APNG with the intended frame times and check that file.

FFmpeg logs an error for some complete files, which seizurecheck then refuses as damaged. Two of
them look like a file cut short, and stay refused: a NUT file written without the index at its
end, and an FLV file that FFmpeg's writer wrote to a pipe with `-flvflags add_keyframe_index`,
whose metadata has no end. To check such a file, write it again with the index, or without the
flag. An FLV file of GStreamer's `flvmux` pads its metadata with a string longer than FFmpeg's
reader takes; seizurecheck reads such a file where its metadata states the size the file has. Why:
[ADR 0234](adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md).

### A recording that starts inside a stream

A capture of a broadcast starts where the recorder did, and its first pictures predict from
pictures the file does not hold. In H.264, HEVC, VVC, MPEG-1 and MPEG-2 video seizurecheck leaves those
out and analyses the frames from the first one it can decode whole. The summary then says under its
first line, next to "Left out", how long the part left out is, and the HTML report says it under
the counts. The JSON report has it in `video.start_left_out`, whose `length` is null where the
file does not say how long the part is. Where seizurecheck cannot tell whether pictures were left
out, the line says that possibly some were, and `certain` is false. Each verdict lists what was left
out as an interpretation.

A pass says nothing about that part, and a player may show pictures from it. Its flashes count
nowhere, not even with those of the frames right after it. The times of the report count from the
first frame analysed. To cover the start of the programme, check a recording that begins earlier.
Why:
[ADR 0443](adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md)
and
[ADR 0198](adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md).

### A file that joins two recordings

Where an HEVC or VVC video goes on with a new sequence in the middle of the file, as where a file
joins two recordings, FFmpeg can drop pictures without a message: some that predict from pictures
before that place, and some that still waited to be shown. seizurecheck counts them. The summary
says next to "Left out" how many there are and the time of the first frame of the new sequence,
the HTML report says it under the counts, and the JSON report has it in `video.dropped_pictures`.
The verdicts say nothing about these pictures, and a player may show them. With `--from`, the
count still starts at the start of the video. To cover them, check the recordings one by one. In a
VVC video the number can include pictures that the stream marks as not to be shown, because
seizurecheck does not read that mark. Why:
[ADR 0484](adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md) and
[ADR 0625](adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md).

### A recording that stops inside a packet

A Matroska, AVI, MXF, NUT or fragmented MP4 recording that stops inside a packet, as a recorder
leaves it when a crash or a full disk stops it, gets no verdict. seizurecheck refuses it as damaged
and analyses none of the whole frames before the cut: it would have to know which packets the
file holds whole, and it cannot tell such a cut from damage earlier in the file. Such a file has
to be repaired or written again before seizurecheck can check it. Why:
[ADR 0317](adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md).

## Frame times that repeat or step back

The analysis needs to know when each frame is shown. In some files a frame carries a time that is
not later than the frame before it, for example in MP4 files made from HLS segments, where the
frame after a key frame often carries the key frame's time. seizurecheck then places that frame one
frame after the frame before, when the file's decoding times put it exactly there and the next
frame follows one frame later. A frame that repeats the time of the frame before is placed there
too when its decoding time is less than one frame after the frame before and the next frame comes
two frames after the frame before. The frame right after such a repeat can carry the time the
repeat was placed at, or an earlier one. It is then placed one frame later again, when its
decoding time is there and the frame after it follows one frame later. Every verdict lists how
many frames got their time this way and where the first and the last are. Any other frame time
that does not rise gets no verdict, and standard error says at which frame the time is unclear.

Players do not all agree on such a frame. Some show the frame before it for no time, or for a
moment, and hold it for two frames. seizurecheck analyses every frame for one frame duration, so it
sees every frame those players show, and the one they skip or show for a moment too. At each such
frame, from the first to the last that the verdict names, the frame times can differ from such a
player's by one frame, so a count that sits exactly on a limit there can come out on the other
side in that player. Look there when a verdict is close.

A cut made with stream copy (`ffmpeg -c copy`) often explains why seizurecheck cannot place
a frame or tell which frame an MP4 or MOV edit shows. Check the [time range](#checking-a-time-range)
in the original file with `--from` and `--to`. If you need a separate clip, cut it again from
the original and re-encode the video.
