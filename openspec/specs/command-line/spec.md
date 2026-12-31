# command-line Specification

## Purpose
What the `seizurecheck` command accepts, what it prints, and which exit code it returns, so that a
person or a script can rely on the result of a run.

## Requirements

### Requirement: Version report

The command SHALL print its name and its tool version, separated by one space and followed by a
line feed, to standard output and exit with code 0 when it is called with `--version` or `-V` as its only
argument. It SHALL print nothing to standard error in that case. When either comes with any
other argument, the command SHALL check no file, print nothing to standard output, say on standard
error that `--version` takes no other argument, and exit with code 3.

#### Scenario: Short version option

- **WHEN** a user runs `seizurecheck -V`
- **THEN** the output and exit code match `seizurecheck --version`

#### Scenario: Version is requested

- **WHEN** a user runs `seizurecheck --version`
- **THEN** standard output is `seizurecheck <version>` followed by a line feed, where `<version>` is
  the tool version
- **AND** standard error is empty
- **AND** the exit code is 0

#### Scenario: The version flag comes with a file

- **WHEN** a user runs `seizurecheck --version video.mp4`
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error says that `--version` takes no other argument

### Requirement: Help lists the rule sets

`seizurecheck --help` or `seizurecheck -h` SHALL print the usage to standard output and exit with code 0. The usage SHALL
list every rule set the command offers in the order of the summary, each with the identifier
`--rule-set` takes, its short name, its name and its edition, taken from the rule sets
themselves, and SHALL name the FFmpeg version built into the program and its licence. When
either comes with any other argument, the command SHALL check no file and exit with code 3.

#### Scenario: Short help option

- **WHEN** a user runs `seizurecheck -h`
- **THEN** the output and exit code match `seizurecheck --help`

#### Scenario: Help is requested

- **WHEN** a user runs `seizurecheck --help`
- **THEN** standard output lists `wcag-2-2-sc-2-3-1` first and `nhk-jba-2020` last, `itu-r-bt1702-3`
  with "ITU-R BT.1702-3", and each rule set the command offers with its identifier, short name,
  name and edition
- **AND** the exit code is 0

#### Scenario: Help with a file

- **WHEN** a user runs `seizurecheck --help video.mp4`
- **THEN** the exit code is 3

### Requirement: One file per run

The command SHALL take exactly one video file or animated image. Without a file, with two or more
files, or with an option it does not know, it SHALL check nothing, print nothing to standard
output, say on standard error what was wrong, and exit with code 3.

#### Scenario: No file

- **WHEN** a user runs `seizurecheck` without arguments
- **THEN** standard error gives usage and points to `--help`
- **AND** the exit code is 3
- **AND** standard output is empty

#### Scenario: Two files

- **WHEN** a user runs `seizurecheck a.mp4 b.mp4`
- **THEN** the exit code is 3
- **AND** standard output is empty

### Requirement: Every rule set unless the user selects some

Without `--rule-set` the command SHALL analyse the file under every rule set it offers, but of a
standard with several editions only under the newest (ADR 0731). With `--rule-set` it SHALL analyse it under the selected rule sets only, in the order seizurecheck lists
them, each once. `--rule-set` SHALL take a rule set's identifier, in upper or lower case, or several
separated by commas, and MAY be given more than once.

#### Scenario: One rule set selected

- **WHEN** a user runs `seizurecheck --rule-set wcag-2-2-sc-2-3-1 video.mp4`
- **THEN** the output and the reports hold the WCAG 2.2 SC 2.3.1 verdict and no other

#### Scenario: Several rule sets in two ways

- **WHEN** a user runs `seizurecheck --rule-set ofcom-2017,itu-r-bt1702-3 --rule-set ofcom-2017
  video.mp4`
- **THEN** the output holds the ITU-R BT.1702-3 verdict, then the Ofcom 2017 verdict, once each

#### Scenario: No selection

- **WHEN** a user runs `seizurecheck video.mp4`
- **THEN** the output holds one verdict for each of the six rule sets, the NHK/JBA guideline
  last

#### Scenario: An identifier in upper case

- **WHEN** a user runs `seizurecheck --rule-set WCAG-2-2-SC-2-3-1 video.mp4`
- **THEN** the output holds the WCAG 2.2 SC 2.3.1 verdict and no other, and the reports give its identifier
  as `wcag-2-2-sc-2-3-1`

#### Scenario: An option that does not exist

- **WHEN** a user runs `seizurecheck --standard wcag-2-2-sc-2-3-1 video.mp4`
- **THEN** the exit code is 3, and standard error says that `--standard` is not expected and does not
  advise to pass it as a value

### Requirement: Exit code from the selected rule sets

The command SHALL exit with code 0 when the file was analysed in full and every selected rule set
passes, and with code 1 when it was analysed in full and at least one selected rule set fails. A
rule set that was not selected SHALL NOT change the exit code. Refer to ADR 0027
(`docs/adr/0027-command-defaults-exit-codes-and-report.md`).

#### Scenario: Every rule set passes

- **WHEN** a video without any change of light is checked
- **THEN** the exit code is 0

#### Scenario: A rule set fails

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked
- **THEN** the exit code is 1

#### Scenario: Only an unselected rule set fails

- **WHEN** a video whose flash fails WCAG 2.3.1 and passes ITU-R BT.1702-3 is checked with
  `--rule-set itu-r-bt1702-3`
- **THEN** the exit code is 0

### Requirement: No verdict for a file not analysed in full

When the command could not analyse every frame of the file, or of the time range the user gave and
its margins, or could not finish what the user asked for, it SHALL print nothing to standard
output, write no report, exit with code 2 or 3 (ADR 0521), and say on standard error what was
wrong and that there is no verdict. Among these cases are a file damaged at any frame, one with
fewer than two frames, an output that cannot be written, unless its reader stopped early, and an
internal error.

#### Scenario: A missing file

- **WHEN** a user runs `seizurecheck missing.mp4` and the file does not exist
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error names the file and says there is no verdict

#### Scenario: A file that is not a video

- **WHEN** a user checks a text file
- **THEN** the exit code is 2
- **AND** standard error names the file once, before "cannot open the file"

#### Scenario: A video whose layout seizurecheck does not read

- **WHEN** a user checks an MPEG-2 stream with a field picture in a progressive sequence
- **THEN** the exit code is 2
- **AND** standard error says that seizurecheck does not read the layout of the video, where, and
  what the field picture sets, and does not say that the file is damaged

#### Scenario: A file damaged in its first frame

- **WHEN** a user checks a file whose first frame cannot be decoded
- **THEN** the exit code is 2
- **AND** standard error says the file is damaged at frame 1

#### Scenario: A file damaged near its end

- **WHEN** a user checks an MP4 file cut short inside its last frame
- **THEN** the exit code is 2
- **AND** standard output is empty

#### Scenario: A still image

- **WHEN** a user checks a PNG file with one picture
- **THEN** the exit code is 2
- **AND** standard error says that a still image gets no verdict

#### Scenario: A report that cannot be written

- **WHEN** a user runs `seizurecheck --json /nonexistent/report.json video.mp4`
- **THEN** the exit code is 3
- **AND** standard output is empty

### Requirement: No complete report without a verdict

When a run that checks a file exits with code 2 or 3, standard output SHALL NOT hold a complete JSON
report or a complete summary. It SHALL be empty, except when writing to it failed partway: then it
MAY hold the start of what was being written, or a summary without the line after it that the HTML
report was removed (ADR 0606). A JSON report ends with a line feed. Without that last
byte it is not complete, although a parser can read it.

#### Scenario: The disk fills up during the JSON report

- **WHEN** a user runs `seizurecheck --json - video.mp4 > report.json`, and the disk takes only the
  first part of the report
- **THEN** the exit code is 3 and standard error says that standard output cannot be written
- **AND** `report.json` does not hold a complete report

### Requirement: No report over the file to check

A report path that names the file to check, or one path for both reports, SHALL end the run with
exit code 3 before the file is read.

#### Scenario: A report over the file to check

- **WHEN** a user runs `seizurecheck --json video.mp4 video.mp4`
- **THEN** the exit code is 3
- **AND** the file `video.mp4` is unchanged

### Requirement: A report is written to a file the run creates

The command SHALL write each report that goes to a file first to a file it creates new in the
destination's directory, named `.`, six random characters and `.seizurecheck-partial`, and then
rename it to the destination, never writing through a file or link already there. Why:
`docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md`.

#### Scenario: A link beside the report

- **WHEN** the directory of `report.json` holds a link `.report.json.seizurecheck-partial` to
  another file, and a user on Unix runs `seizurecheck --json report.json video.mp4`
- **THEN** the other file and the link are unchanged
- **AND** `report.json` is a file that holds the report

#### Scenario: Two report paths that come to name one file

- **WHEN** the path of the HTML report names the JSON report's file once that report is in place,
  as `--json REPORT` and `--html report` do on a file system that ignores case
- **THEN** the exit code is 3, and the run tries to remove the JSON report it placed, as after any
  failure

#### Scenario: A link at a report's path

- **WHEN** a user gives `--html report.html` where `report.html` is a link to the path given to
  `--json`, and no file is at that path yet
- **THEN** both reports are written, and `report.html` is a file in place of the link

#### Scenario: The permissions of a report

- **WHEN** a user on Unix, in a directory without a default ACL, with the umask 077 runs `seizurecheck --json report.json video.mp4`
- **THEN** `report.json` has the mode 0600
- **AND** under the umask 002 it has the mode 0664

#### Scenario: A report name of 255 bytes

- **WHEN** a user on Unix gives `--json` a path whose file name is 255 bytes long, on a file
  system that allows names of that length
- **THEN** the report is written there

#### Scenario: A report path over the Windows path limit

- **WHEN** a user on Windows gives `--json` a path longer than 260 UTF-16 code units
- **THEN** the report is written there

### Requirement: Summary on standard output

After a complete analysis, unless the JSON report goes to standard output, the command SHALL print
a plain-text summary to standard output. Its first line SHALL say whether the check fails or
passes with a symbol and a word, how many of the rule sets checked fail or pass, and the exit
code. One row per analysed rule set, in the order of `RULE_SETS`, SHALL give its short name and
its verdict as a symbol and a word. The summary SHALL NOT
call a video safe.

#### Scenario: A failing video

- **WHEN** a video whose whole frame flashes between black and white 10 times per second is
  checked with `--rule-set itu-r-bt1702-3`
- **THEN** the first line of standard output starts with "✘ Fails 1 of 1 rule set" and ends with
  "exit code 1"
- **AND** a row starts with "✘ ITU-R BT.1702-3  fail" and gives the luminance flash with its time
  span, "20 transitions a second (max 6)" and "100% of the frame (max 25%)"

#### Scenario: A video that passes fits one screen

- **WHEN** a grey video that never changes is checked under every rule set without a stated
  viewing condition
- **THEN** the summary takes 16 lines, or 17 for an animated image, each but the address lines at
  most 100 columns wide, and starts with "✔ Passes 6 of 6 rule sets"

### Requirement: The Video line of the summary

Below the rows of the rule sets, a footer line labelled "Video" SHALL give the frames measured,
the duration, the frame size, the frame rate, the scan, the codec, the container and, when the
file states one, the start timecode and where the file states it, in the words of the HTML
report.

#### Scenario: The line of an interlaced MXF file

- **WHEN** a user checks a file of 25 MPEG-2 frames in MXF at 25 frames per second, top field
  first, 100 by 64 pixels, whose material package starts at 00:00:00:00
- **THEN** the line labelled "Video" reads "25 frames over 0:01.00, 100×64, 25 fps, top field
  first, mpeg2video in mxf, timecode 00:00:00:00 in the container"

#### Scenario: The line of a time range

- **WHEN** a user checks an 11 s file with `--from 4.7 --to 20`
- **THEN** the line labelled "Video" gives the frames measured and "file 0:11.00 long"

### Requirement: An animated image in the summary

The summary's line labelled "Video" SHALL give the length of an animated image that was repeated as a
loop, the length of the loop and the frames measured. A failure or a warning that ends after the first
pass SHALL say in which pass it lies and from when to when in the file. Why:
`docs/adr/0491-the-report-gives-the-length-of-an-animated-image-and-the-pass-of-each-time.md`.

#### Scenario: A looping GIF that fails in its second pass

- **WHEN** a looping GIF of 3 s fails from 3.3 s to 3.4 s
- **THEN** the line labelled "Video" starts with "0:03.00 long, analysed as a loop over 0:08.60"
- **AND** the failure says "in the second pass, 0:00.30 to 0:00.40 of the file"

#### Scenario: A time range that starts after the loop

- **WHEN** a user checks the same GIF with `--from 10`
- **THEN** the run gives no verdict and says that the loop the animated image is analysed as ends at
  0:08.60

### Requirement: Each finding in the summary

On a rule set's row the summary SHALL give the first failure with its time span, its kind, "relaxed
tier" for a failure under that tier, and each value it measured with the limit it broke, an area
with its region. Each warning SHALL take a row of its own with its time span and its area against
the limit it is over. The values come from the report crate, formatted as in the HTML report;
"max N" SHALL stand only where more than N fails.

#### Scenario: A pass through the relaxed tier

- **WHEN** a video whose whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2
  is checked with `--rule-set nhk-jba-2020`
- **THEN** the NHK/JBA row says "pass"
- **AND** a row gives the warning with its time span, "flashing within the limits only under the
  relaxed tier" and "100% of the frame (limit 25%)"

#### Scenario: A relaxed-tier warning under a fail

- **WHEN** a video at 8 frames per second flashes 4 times per second over the whole frame with a
  change within the relaxed tier, and later 4 times per second over half of the frame with a
  change above 40 cd/m2, and is checked with `--rule-set nhk-jba-2020`
- **THEN** the NHK/JBA row says "fail" and gives "luminance flashes (relaxed tier)" with "8
  transitions a second (more than 6)" and "runs of more than 40 cd/m2 on 50% of the frame (max
  25%)"
- **AND** the warning of the relaxed tier speaks of the flashing of its time span and not of the
  video

#### Scenario: Scene changes

- **WHEN** a video's first failure under the NHK/JBA guideline is on scene changes of the whole
  frame
- **THEN** the failure gives "4+ scene changes a second (max 3)" and "largest scene change 100% of
  the frame (80% or more makes one)"
- **AND** the summary does not say "Limit: scene changes"

### Requirement: What the verdicts rest on, in the summary

After the rule sets the summary SHALL give, each as a value after its label, what about the file
the verdicts do not cover, such as other video streams, under "Note", the viewing condition where a
verdict depends on it under "Screen", and what seizurecheck does not check yet under "Not
checked". The summary SHALL leave the interpretations and their count to the reports.

#### Scenario: What a pass does not cover

- **WHEN** any video is checked
- **THEN** the value labelled "Not checked" starts with "some flashes on an object that moves across
  the picture" and ends with "; a pass says nothing about them"

#### Scenario: An interlaced file

- **WHEN** a video whose frames hold two interlaced fields is checked and the field model does
  not measure its fields to the end
- **THEN** the same value also names flashes between the two fields of an interlaced frame

#### Scenario: An interlaced file measured as fields to the end

- **WHEN** a video whose frames hold two interlaced fields is checked and the field model
  measures its fields to the end
- **THEN** the same value does not name flashes between the two fields of an interlaced frame
- **AND** "Note" says that the file was measured as frames and as fields and that the fields
  assume how a player shows them

#### Scenario: A container that states the other field order

- **WHEN** the fields of an interlaced file are measured top field first and its MOV, MP4 or MXF
  track states the bottom field first
- **THEN** the same value also names "flashes when a player shows the bottom field first as the
  container states (the fields were measured top field first)"

#### Scenario: The interpretations

- **WHEN** a grey video that never changes is checked under every rule set
- **THEN** the summary neither lists nor counts the interpretations, and the reports list each,
  the JSON report with its lenient reading

#### Scenario: The evidence notes

- **WHEN** a video fails ITU-R BT.1702-3 on luminance flashes alone
- **THEN** the HTML and JSON reports hold its evidence notes, such as the one on the red
  distance, and the summary does not

#### Scenario: A frame missing from the grid

- **WHEN** an H.264 video at 25 frames per second lacks the frame at 0.2 s
- **THEN** a value labelled "Note" gives the note about the empty slot

### Requirement: The summary points to what a pass does not cover

The summary SHALL give, under "Not checked", the address of the page that lists every known case a
pass does not cover, then under "Report" where the HTML report is, and on its last line under
"Help" the address of `docs/reading-the-output.md`, both addresses at the same Git reference as
the HTML report's links to decision records, whatever the verdicts. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: A pass and a fail

- **WHEN** a video that passes and one that fails are each checked by a development build
- **THEN** both summaries end with
  "https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md"
  on the line after "Not checked", "Report       " followed by the file's name and
  `.seizurecheck.html`, and the value labelled "Help",
  "https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md"

### Requirement: Colour only on a terminal

With `--color auto`, the default, the command SHALL style the summary only when standard output is
a terminal and the environment variable `NO_COLOR` is unset or empty; `--color always` and
`--color never` SHALL decide it for any output. The styles SHALL be bold for the first line and
the names of the rule sets, and red for ✘ and green for ✔ alone. A verdict SHALL always be a
symbol and a word, so the summary reads the same without styles.

#### Scenario: Output to a pipe

- **WHEN** standard output is a pipe and `--color` is not given
- **THEN** the summary holds no terminal escape sequence

#### Scenario: CLICOLOR_FORCE on a pipe

- **WHEN** standard output is a pipe, `--color` is not given and `CLICOLOR_FORCE` is set
- **THEN** the summary holds no terminal escape sequence

#### Scenario: Colour asked for

- **WHEN** a user runs `seizurecheck --color always` with `NO_COLOR` set, and standard output is
  a pipe
- **THEN** the summary holds the styles, and without them it is the summary of `--color never`

### Requirement: A stated viewing condition

The command SHALL take a stated viewing condition as `--screen <size>` together with
`--distance <length>` or `--distance <nearest>..<farthest>`. A size SHALL be a diagonal, one
number, or the picture's width and height, two numbers joined by `x`. Under "Screen" the summary
SHALL give the stated condition, or what a rule set with a window or a pattern rule assumed and an
example of both options. Refer to ADRs 0021, 0070, 0339, 0369, 0431 and 0590.

#### Scenario: A stated screen

- **WHEN** a user runs `seizurecheck --screen 23in --distance 71cm video.mp4` on a 16:9 video
- **THEN** the reports record the screen `23in`, a diagonal of 584.2 mm, a picture of 509.175 by
  286.411 mm and the distance `71cm`, 710 mm
- **AND** the value labelled "Screen" is "23in diagonal (509.2×286.4 mm), seen from 71cm (710 mm),
  as you stated"

#### Scenario: A screen in millimetres

- **WHEN** a user runs `seizurecheck --screen 509x286mm --distance 711mm video.mp4`
- **THEN** the value labelled "Screen" is "509x286mm, seen from 711mm, as you stated"

#### Scenario: The default

- **WHEN** a user checks a video under WCAG 2.3.1 without stating a screen or a size shown at
- **THEN** the value labelled "Screen" starts with "assumed 1920×1080 full screen" and its next
  line is "set yours (example): --screen 23in --distance 71cm"

#### Scenario: A rule set with a pattern rule

- **WHEN** a user checks a video under ITU-R BT.1702-3 alone without stating a screen or a size
  shown at
- **THEN** the value labelled "Screen" says "patterns seen from 3–9 screen heights away"

#### Scenario: A screen without a distance

- **WHEN** a user runs `seizurecheck --screen 27in video.mp4`
- **THEN** the exit code is 3 and the message is "seizurecheck: --screen needs --distance, the
  distance from the viewer's eyes to the screen, such as --distance 70cm. Run seizurecheck
  --help for the options."

#### Scenario: A range of distances

- **WHEN** a user runs `seizurecheck --screen 509x286mm --distance 50cm..1.5m video.mp4`
- **THEN** the value labelled "Screen" is "509x286mm, seen from 50cm..1.5m (500–1500 mm), as you
  stated"

### Requirement: Reports on request

`--json <path>` SHALL write the JSON report to the path, and `--json -` SHALL write it to standard
output in place of the summary. `--html <path>` SHALL write the HTML report to the path in place
of the one a run writes without being asked, and `--html -` SHALL end the run with code 3. Both
MAY be given in one run. The JSON report SHALL be valid against the schema in the repository.
Neither report SHALL be written when the run ends without a verdict.

#### Scenario: JSON to a file and HTML

- **WHEN** a user runs `seizurecheck --json report.json --html report.html video.mp4`
- **THEN** both files are written, the summary goes to standard output and its value labelled
  "Report" is "report.html", and the exit code is the verdict's

#### Scenario: JSON to standard output

- **WHEN** a user runs `seizurecheck --json - video.mp4`
- **THEN** standard output holds the JSON report and nothing else

### Requirement: The first and the last frame of each failure

The HTML report SHALL hold, for each failure, a still frame of the failure's first frame and,
when its last frame is another frame, a still frame of its last frame after it: the frame at the
failure's end time. Both SHALL have the same area outlined and SHALL be scaled down to at most
960 pixels wide where the video is wider.

#### Scenario: A still for a failure

- **WHEN** a 1920 by 1080 video fails one rule set with one failure of more than one frame and
  `--html` is given
- **THEN** the HTML report holds two still frames of 960 by 540 pixels, each with the flash area
  outlined

#### Scenario: A failure longer than a second

- **WHEN** a user checks with `--html` an animated PNG at 20 frames per second whose square over
  42% of the frame flashes for two seconds and then rests, and ITU-R BT.1702-3 reports a failure
  from 0.35 s to 2.65 s
- **THEN** the failure shows the frame at 0.35 s, captioned "First frame at 0:00.35, flash area
  outlined", and after it the frame at 2.65 s, captioned "Last frame at 0:02.65, flash area
  outlined"

#### Scenario: A failure of one frame

- **WHEN** a failure starts and ends at the same frame
- **THEN** the command asks for one still frame of it

### Requirement: The frames kept while the file is read

When an HTML report is written, the analysis runs with pattern bounds, and the memory set aside for the
pictures is enough for one of 6 bytes for each pixel, the analysis SHALL keep each first and last frame of a
flash failure that it knows while it reads the file. It knows some only afterwards: some of red flashes, and
under the Trace Center 2024 proposal most of those from 20 ms before the last frame on. Without an HTML
report it SHALL keep none.

#### Scenario: The last frame of a flash failure needs no second reading

- **WHEN** the frames of a video are analysed under WCAG 2.3.1, Ofcom Annex 1 and ITU-R BT.1702-3 with pattern
  bounds, with pictures wanted and memory for them, and luminance flash failures end inside the video and at
  its last frame
- **THEN** the analysis hands out the first and the last frame of each of them

### Requirement: The frames that are read from the file again

The detailed replay of the patterns SHALL hand out frames of pattern failures too, as
`docs/adr/0671-the-replay-hands-out-the-last-frame-of-a-pattern-failure.md` describes. The command SHALL read from
the file again each frame that the HTML report needs and that neither the analysis nor the replay kept.

#### Scenario: A pattern failure that the replay measures

- **WHEN** stripes fail Ofcom Annex 1 for the first half of a video that is checked with an HTML report on 8 threads
- **THEN** the report shows the last frame of the failure, and no frame is read from the file again for it

#### Scenario: A check without pattern bounds

- **WHEN** a user checks a file with `--html` on fewer than four threads, or under WCAG 2.3.1 alone, which has no
  rule for patterns, and finds a flash failure
- **THEN** the analysis keeps no frame of it, and the command reads its still frames from the file again

### Requirement: The memory of the kept pictures

While pictures kept for the HTML report wait in memory, they SHALL stay within the memory set aside for
them. Pictures that wait on the disk SHALL NOT count against it.

#### Scenario: More kept pictures than the memory set aside

- **WHEN** no folder takes a temporary file, and the pictures kept while the file is read need more memory
  than is set aside for them, and the memory has room for those the report needs once the file is read
- **THEN** the oldest are dropped and read from the file again after the analysis, and the HTML report is the
  same as with more memory

### Requirement: The input file is identified by its fingerprint

The reports SHALL identify the input file by its name without any directory, its size in bytes and
the SHA3-256 fingerprint of its bytes. A verdict SHALL rest only on the bytes that this fingerprint
covers: when a part of the file changed between two readings of it, the command SHALL give no
verdict, write no report and exit with 3. The command MAY take the fingerprint while the analysis
runs. Why: `docs/adr/0503-the-analysis-starts-beside-the-first-fingerprint.md`.

#### Scenario: A known file

- **WHEN** a user checks a file whose bytes have a known SHA3-256 digest
- **THEN** the JSON report gives that digest and the file's name without its directory

#### Scenario: A part changes while the analysis runs

- **WHEN** another program changes a part of the file between the first and the last reading of
  that part
- **THEN** the command exits with 3 and says that the file changed
- **AND** it writes no report

#### Scenario: A file grows during the check

- **WHEN** another program adds bytes to the file after its end was read for the first time and
  before it is read for the last time
- **THEN** the command exits with 3 and says that the file changed

### Requirement: What the decoder decided is listed

Each verdict SHALL list as interpretations what the decoder decided for the file and the file did
not state: colour properties without a tag, frames without a stored time, frames placed by their
decoding time with their count and where they are, transparent pixels put on a backdrop, an
animated image repeated as a loop, frames whose field order differs from the first, packets
without data, the choice of one of several video streams, a turn the file asks for, and a pixel
shape made square.

#### Scenario: An animated image

- **WHEN** a user checks an APNG file with two or more frames
- **THEN** every verdict lists the interpretation that the image was analysed as a loop

#### Scenario: A turned file with non-square pixels

- **WHEN** a user checks an MP4 file that asks for a turn of 90 degrees and states a pixel shape
  of 4:3
- **THEN** every verdict lists the interpretations `picture-turned-as-the-file-asks` and
  `picture-stretched-to-square-pixels`

#### Scenario: Frames placed by their decoding time

- **WHEN** a user checks an MP4 file in which two frames after key frames step back and take their
  decoding times
- **THEN** every verdict lists the interpretation that the decoder placed 2 frames one frame after
  the frame before, with the times of the first and the last

#### Scenario: A flash on the frame before a repeated time

- **WHEN** a user checks an MP4 file at 25 frames per second whose frame 8 repeats the stored time
  of frame 7 with a decoding time one tick later, and frame 7 is black between two white frames,
  which makes 7 transitions in one second with it and 5 without it
- **THEN** the ITU-R BT.1702-3 verdict is a fail with 7 transitions in one second, and lists 2
  placed frames

#### Scenario: A frame time that steps back with no other time

- **WHEN** a user checks a Matroska file whose time steps back at its tenth frame
- **THEN** the command exits with code 2 and says on standard error that when the frame is shown
  is unclear at frame 10

### Requirement: Rounded animated image delays are listed

When the decoder keeps FFmpeg's rounded frame delays of an animated image, each verdict SHALL
list that as an interpretation, with the number of frame delays rounded to 1/100,000 s.

#### Scenario: Animated image delays no time base holds

- **WHEN** a user checks an APNG file whose two frame delays are 65,520/65,521 s and
  65,518/65,519 s
- **THEN** every verdict lists the interpretation that 2 frame delays were rounded to 1/100,000 s

### Requirement: Animated image delays shown for 100 ms are listed

When the decoder gives frames of an animated image the 100 ms browsers show for a delay of 0 or a
short delay, each verdict SHALL list that as an interpretation, with the number of such frame
delays. Why:
`docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

#### Scenario: A GIF of 10 ms frames

- **WHEN** a user checks a GIF of three frames of 10 ms each
- **THEN** every verdict lists the interpretation that 3 frame delays were 0 or so short that
  Chromium, Firefox and Safari show the frame for 100 ms

#### Scenario: An APNG whose frames state a delay of 0

- **WHEN** a user checks an APNG of two frames that each state a delay of 0
- **THEN** the file lasts 0.2 s, two frames of 100 ms, and the loop it is analysed as 5.2 s
- **AND** every verdict lists the interpretation that 2 frame delays were 0 or so short that browsers
  show them for 100 ms

### Requirement: Progress only on a terminal

The command SHALL show one updating line only on terminal standard error. It SHALL name
the stage from opening the file through output, with activity and local counts during long
passes. It SHALL show a nondecreasing estimate for the whole check, hide it while a pass
has no known total, and reserve 100% for output written in full or until its reader stopped. It
SHALL clear the line before a diagnostic or summary and on exit.

#### Scenario: Standard error is a pipe

- **WHEN** standard error is a pipe
- **THEN** the command writes no progress to standard error for a file it analyses in full

#### Scenario: The first pass reaches its last frame

- **WHEN** the command reads the last frame and still has detailed replay to do
- **THEN** the estimate leaves room for replay and output
- **AND** the line shows replay activity, including retries, as the work proceeds

#### Scenario: Another pass starts

- **WHEN** the command restarts analysis or goes on to measure fields
- **THEN** the pass count starts afresh and the overall estimate never goes backwards

#### Scenario: The number of frames is unknown

- **WHEN** the command checks an animation whose repetitions have no stated frame count
- **THEN** it shows the count so far without a percentage during that pass

#### Scenario: A completed check has a failing verdict

- **WHEN** the command has finished the requested reports and flushed standard output
- **THEN** it shows 100% even when a rule set fails or optional HTML could not be written

#### Scenario: The last write fails

- **WHEN** writing a requested report or flushing standard output fails for any reason but a
  reader that stopped early
- **THEN** the command never shows 100%

### Requirement: A time range of the file

The command SHALL take `--from TIME` and `--to TIME` and then check only the frames whose time,
counted from the first frame of the file, is at least `--from` and at most `--to`. Without
`--from` the range SHALL start at the first frame, without `--to` or with one after the end it SHALL
run to the end of the file, and without either the command SHALL check the whole file. For an
animated image the end is that of the loop it is analysed as.

#### Scenario: A range without an end

- **WHEN** a user checks a video with `--from 4.7`
- **THEN** the JSON report's `time_range.to` is the length of the video

#### Scenario: A range that ends after the file

- **WHEN** a user checks an 11 s video with `--from 4.7 --to 20`
- **THEN** the exit code is 0 or 1 and the failures are those of `--from 4.7`
- **AND** the JSON report's `time_range.to` is 11 s, the length of the video
- **AND** the summary says that the range ends where the file ends

### Requirement: Times of a time range

TIME SHALL be seconds with an optional fraction, such as `90.5`, minutes and seconds, such as
`1:30.5`, or hours, minutes and seconds, such as `1:01:30`, and SHALL be read exactly, without
rounding. TIME SHALL also be a timecode, `hh:mm:ss:ff`, with `;` before the frames for drop
frame, counted from the file's start timecode, or a frame number such as `94f`, both counted at
the frame rate the file states, and SHALL take in each time the report gives that frame. Why:
ADR 0437.

#### Scenario: Minutes and seconds

- **WHEN** a user gives `--to 0:05`
- **THEN** the range ends at 5 s

#### Scenario: A timecode and a frame number

- **WHEN** a user checks a file at 25 frames per second whose start timecode is 10:00:00:00 with
  `--from 10:00:01:19`, or with `--from 44f`
- **THEN** the range starts with frame 44, at 1.75 s, a quarter of a frame before its slot at
  1.76 s, and both checks give the failures of `--from 1.76`

#### Scenario: A range to a frame number ends where the next frame begins

- **WHEN** a user checks a file at 30 frames per second stored in milliseconds with `--to 24f`
- **THEN** a frame stored at 825 ms, which the report gives frame 25, is not checked, while
  `--from 25f` checks it

### Requirement: Failures in a time range

The command SHALL report a failure on the frames of the time range only. The result SHALL be the
result of a video that holds only the frames the check read, from the frame on screen when the
margin before the range begins to the end of the margin after it, with the times and positions of
the file.

#### Scenario: A range around a failure

- **WHEN** a video flashes from 3 s to 4 s and a user checks it with `--from 2 --to 0:05`
- **THEN** the exit code is 1
- **AND** the JSON report holds the failures that a check of the whole file reports there

#### Scenario: A failure that starts before the range

- **WHEN** a video flashes from 3 s to 4 s and a user checks it with `--from 3.5 --to 4.5`
- **THEN** the failure is reported from 3.5 s

#### Scenario: A range after the flashing

- **WHEN** the same video is checked with `--from 4.85 --to 8`
- **THEN** the exit code is 0

#### Scenario: A range that ends on the frame before a failure

- **WHEN** the same video is checked with `--from 2` and `--to` at the start of the frame before
  its first failing frame
- **THEN** the exit code is 0
- **AND** with `--to` at the start of the first failing frame the exit code is 1

#### Scenario: A range that ends where the file ends

- **WHEN** a user checks an 11 s video with `--to 11`
- **THEN** the exit code is 0 or 1 and the JSON report's `time_range.to` is 11 s

### Requirement: A time range reports the whole file's flash failures

For the rule sets that count transitions between turning points, analysis before a time range
SHALL start at the first input frame. The Trace Center 2024 proposal SHALL read two counting
windows plus their additional lookback. Flash failures within the range SHALL match the whole
file's frames, counts and areas. Edge warnings and pattern results can differ. A relaxed-tier
duration failure SHALL start at the range boundary when flashing began earlier (ADR 0157).

#### Scenario: A range long after a pixel's last change

- **WHEN** half of the frame rises at 1 s and holds its level, the whole frame changes seven
  times in turn from 9 s, 100 ms apart, and the video is checked against ITU-R BT.1702-3 from
  8.5 s to 10 s
- **THEN** the check reads from the first frame and reports the failure that a check of the
  whole file reports, on the same frames and with the same area

#### Scenario: WCAG context before a range

- **WHEN** a range is checked against WCAG 2.3.1, ITU-R BT.1702-3, Ofcom, ISO 9241-391 or the
  NHK/JBA guideline, alone or with other rule sets
- **THEN** analysis starts at the first input frame

#### Scenario: Bounded context before a range

- **WHEN** a range is checked against the Trace Center 2024 proposal alone
- **THEN** the margin before it is 2.101 s

### Requirement: A verdict for a time range says so

When the command checks a time range, the summary SHALL follow its first line with a value
labelled "Checked" that names the range, says where the check began to read, and says that the
verdicts say nothing about the rest of the file and that a check of the whole file can differ in
the range. When the range runs to the end of the file or past it, the value SHALL say that the range
ends where the file ends, or for an animated image where the loop ends.

#### Scenario: The first line of the summary

- **WHEN** a user checks a video with `--to 2.5`
- **THEN** the first line gives the answer and the exit code, and the value labelled "Checked" on
  the lines after it is "0:00.00–0:02.50 only, read from 0:00.00; the verdicts say nothing about
  the rest of the file, and a check of the whole file can differ in this range"

#### Scenario: A range that ends after the file in the summary

- **WHEN** a user checks a video with `--to` at or after its end, or without `--to`
- **THEN** the value labelled "Checked" says that the range ends where the file ends

#### Scenario: A range that ends after the loop of an animated image

- **WHEN** a user checks an animated image of 6 s with `--from 4.7 --to 20`
- **THEN** the value labelled "Checked" starts with "0:04.70–0:11.00 only, where the loop ends"

### Requirement: A time range the file does not have gets no verdict

The command SHALL exit with code 3, print nothing to standard output, write no report and say
why on standard error when a TIME can't be read, when the range ends where it starts or before,
when it starts at or after the end of the file (for an animated image, the end of its loop), or
when no frame starts in it.

#### Scenario: An empty or reversed range

- **WHEN** a user checks a video with `--from 3 --to 0:03.0` or with `--from 3 --to 2.9`
- **THEN** the exit code is 3
- **AND** standard error says that the time range ends where it starts, or before it starts

#### Scenario: A range past the end of the file

- **WHEN** a user checks a video with `--from` at or after its end
- **THEN** the exit code is 3
- **AND** standard error says where the time range starts and where the file ends

#### Scenario: A range in which no frame starts

- **WHEN** a user checks a video at 20 frames per second with `--from 1.01 --to 1.04`
- **THEN** the exit code is 3
- **AND** standard error says that no frame of the video starts inside the time range

#### Scenario: A range in which a field starts and no frame does

- **WHEN** a user checks a top-field-first video at 25 frames per second, which the field model
  admits, with `--from 0.14 --to 0.15`
- **THEN** the exit code is 3, though the bottom field of the frame from 0.12 s starts at 0.14 s

#### Scenario: A range after the field model stopped

- **GIVEN** an interlaced file whose field model stopped at 0.72 s
- **WHEN** a user checks it with `--from 0.80 --to 0.96`
- **THEN** the frames of the range give the verdict
- **AND** "Note" says that the fields were not measured, because the model stopped before the
  time range

#### Scenario: A time that can't be read

- **WHEN** a user checks a video with `--from 1:5`
- **THEN** the exit code is 3
- **AND** standard error says that `1:5` is not a time, naming seconds, minutes and seconds, and
  hours, minutes and seconds

### Requirement: Damage after a time range

With a time range, the command SHALL NOT read the frames after the margin after the range, so
damage there SHALL NOT take the verdict away, in any run and on any number of processors.

#### Scenario: A file damaged after the range

- **WHEN** a user checks with `--to 2` a 6 s animated PNG whose last frame is damaged
- **THEN** the exit code is 0, where a check of the whole file gets code 2

#### Scenario: A video damaged a few frames after the range

- **WHEN** a user checks with `--to 0.7` an FFV1 video at 25 frames per second whose 21st frame
  is damaged, eleven times
- **THEN** every check gives the same verdict, a fail, and exit code 1

### Requirement: The number of analysis threads on request

The command SHALL take `--threads N`, with N a whole number above 0, and analyse each frame on N
threads. Without it, the command SHALL use one thread per processor the system lets it use. The
verdicts, the summary and the reports SHALL be the same for every N. A value that is not a whole
number above 0 SHALL end the run with exit code 3 before any file is read. See ADR 0125.

#### Scenario: One thread and three

- **WHEN** a user checks the same file with `--threads 1` and with `--threads 3`
- **THEN** both runs give the same exit code and the same JSON report

#### Scenario: Zero threads

- **WHEN** a user runs `seizurecheck --threads 0 video.mp4`
- **THEN** the exit code is 3
- **AND** standard output is empty

### Requirement: An identifier of no rule set is refused

An identifier of no rule set the command offers SHALL end the run with exit code 3 before any file
is read, with a message that lists the identifiers. When text with a letter names exactly one rule
set, the message SHALL suggest it, and the run SHALL NOT select it. Text names one when it holds the
identifier, is whole words and numbers in a row of it, or begins the full name. For WCAG,
`wcag-2-3-1` and the identifier with 2.0 or 2.1 are full names too. An empty identifier SHALL be
called empty.

#### Scenario: An unknown identifier

- **WHEN** a user runs `seizurecheck --rule-set itu-r-bt1702-2 video.mp4`
- **THEN** the exit code is 3
- **AND** standard error lists the six identifiers the command offers and suggests none

#### Scenario: An identifier without its edition

- **WHEN** a user runs `seizurecheck --rule-set ofcom video.mp4`
- **THEN** the exit code is 3
- **AND** standard error asks "Did you mean ofcom-2017?" and lists the six identifiers

#### Scenario: Another edition that a rule set stands for

- **WHEN** a user runs `seizurecheck --rule-set wcag-2.1 video.mp4`
- **THEN** the exit code is 3
- **AND** standard error asks "Did you mean wcag-2-2-sc-2-3-1?"

#### Scenario: A number alone

- **WHEN** a user runs `seizurecheck --rule-set 2017 video.mp4`
- **THEN** the exit code is 3
- **AND** standard error lists the six identifiers the command offers and suggests none

#### Scenario: Another criterion

- **WHEN** a user runs `seizurecheck --rule-set wcag-2.2.2 video.mp4`
- **THEN** the exit code is 3
- **AND** standard error lists the six identifiers the command offers and suggests none

#### Scenario: Part of an identifier

- **WHEN** a user runs `seizurecheck --rule-set wcag video.mp4`
- **THEN** the exit code is 3
- **AND** standard error asks "Did you mean wcag-2-2-sc-2-3-1?" and lists the six identifiers

#### Scenario: A short name of the report

- **WHEN** a user runs `seizurecheck --rule-set "NHK/JBA 2020" video.mp4`
- **THEN** the exit code is 3
- **AND** standard error asks "Did you mean nhk-jba-2020?"

#### Scenario: A comma with nothing after it

- **WHEN** a user runs `seizurecheck --rule-set wcag-2-2-sc-2-3-1, video.mp4`
- **THEN** the exit code is 3
- **AND** standard error says that an identifier is empty

### Requirement: Every limit of the NHK/JBA guideline is reported

The command SHALL report each failure of the NHK/JBA guideline with the limit it breaks, and each
pass through its relaxed tier as a warning. The decision is recorded in ADR 0147.

#### Scenario: A pass through the relaxed tier under the NHK/JBA guideline

- **WHEN** the whole frame flashes 4 times per second for 1 s with a change of 30 cd/m2 under the
  NHK/JBA guideline
- **THEN** the run exits with 0 and the report has a warning of the relaxed tier

### Requirement: The measurements of each NHK/JBA limit

A failure of the tier's flashes SHALL give the count against 10 transitions in one second; one of
the tier's strength SHALL give the strength limit and the pixels with a stronger run against 25%
of the frame; one of the tier's duration SHALL give how long the flashing lasted against 2 s; one
for scene changes SHALL give the count of scene changes against 3 in one second and the pixels of
the largest scene change against 80% of the frame.

#### Scenario: Flashing too strong for the relaxed tier

- **WHEN** the whole frame flashes 4 times per second for 1 s between 0 and 50 cd/m2 under the
  NHK/JBA guideline
- **THEN** the run exits with 1 and the failure names the tier's strength limit of 40 cd/m2 and
  100% of the frame with a stronger run

#### Scenario: Scene changes

- **WHEN** the whole frame changes between black and white 8 times in one second under the
  NHK/JBA guideline
- **THEN** the report has a failure of kind `scene_change` with at least 4 scene changes in one
  second against the limit of 3

### Requirement: A pattern finding is a verdict

A pattern finding SHALL reach the reports and the summary like any other, and the run SHALL end
with exit code 0 or 1 by the verdicts. A pattern failure SHALL give in the reports its kind,
clause, whether the clause is a recommendation, time span, stripe pairs and area against their
limits, onset, stripe periods and even stripes, and in the summary its time span, stripe pairs
and area against their limits. A pattern warning SHALL give its time span and area against the
limit it is over.

#### Scenario: A stationary pattern over the whole frame

- **WHEN** upright black and white stripes with a period of 10 pixels fill a 640 by 360 frame for
  1 s and the file is checked with every rule set
- **THEN** the exit code is 1
- **AND** ITU-R BT.1702-3, Ofcom, ISO 9241-391 and the NHK/JBA guideline fail with a stationary
  pattern over 100% of the frame, and WCAG 2.3.1 and the Trace Center 2024 proposal pass

### Requirement: The summary gives the share of balanced transitions

Where a failure for luminance flashes that the summary shows names an interpretation, the summary
SHALL give, after the values of the failure, the share of its transitions that are balanced, that
the failure may be a false alarm if motion alone made them, real if an area flashes, that they
count as flashing either way, and that the report's stills show which. Refer to ADR 0289.

#### Scenario: Lights that are lit in turn

- **WHEN** a video of lights in two groups that are lit in turn, 4 changes per second over half
  of the frame, is checked with `--rule-set itu-r-bt1702-3`
- **THEN** the failure's row ends with "100% of the transitions of this failure are balanced: it
  may be a false alarm if motion alone made them, real if an area flashes; they count as flashing
  either way, and the report's stills show which"
- **AND** the summary does not hold the words of `motion-counts-as-flashing`, which the reports
  hold

#### Scenario: A flash of the whole frame

- **WHEN** a video whose whole frame flashes 4 times per second is checked
- **THEN** the summary does not say "are balanced"

### Requirement: The motion note without an HTML report

Where no HTML report was written, as with `--no-html`, the summary's note on balanced transitions
SHALL end with how to get the stills instead of pointing at the report's stills. Refer to ADR 0289.

#### Scenario: Lights that are lit in turn, without an HTML report

- **WHEN** the video of the scenario "Lights that are lit in turn" is checked with
  `--rule-set itu-r-bt1702-3 --no-html`
- **THEN** the failure's row holds "100% of the transitions of this failure are balanced: it
  may be a false alarm if motion alone made them, real if an area flashes; they count as flashing
  either way; run again with --html PATH to write the report whose stills show which"
- **AND** the summary does not say "the report's stills show which"

### Requirement: A time range keeps the area of a failure for scene changes

When a failure for scene changes reaches into a time range from the margin before it, the JSON
report, the HTML report and, when it shows the failure, the summary SHALL give the largest scene
change of its frames in the margin too. A failure for scene changes that began more than 3 s
before the range can give a different area from the whole file's, as ADR 0173 records.

#### Scenario: A range that holds only the end of a failure for scene changes

- **WHEN** a video flashes from 3 s to 4 s and a user checks it against the NHK/JBA guideline with
  `--from 4.7 --to 8`, after the last scene change of its failure
- **THEN** the exit code is 1
- **AND** the JSON report holds one failure for scene changes, from 4.7 s, over the whole frame
- **AND** the HTML report says "Largest scene change: 100% of the frame" and the summary
  "largest scene change 100% of the frame"

### Requirement: The decoder's interpretations are not evaluated

The command SHALL class each interpretation of the decoder as not evaluated, but
`one-of-several-video-streams`, which has no reading to test, and every failure that remains
SHALL name them.

#### Scenario: A failure that remains

- **WHEN** a failure remains under every evaluated reading of a video the decoder read with an
  interpretation
- **THEN** its readings not evaluated include that interpretation

### Requirement: Zero bytes read as stuffing are listed

When the decoder reads 4 or more zero bytes after the last slice of MPEG-1 or MPEG-2 pictures
as stuffing, each verdict SHALL list that as the interpretation `zero-bytes-read-as-stuffing`,
with the number of pictures and, when the container gives it, the byte where the packet of the
first starts.

#### Scenario: One picture with zero stuffing

- **WHEN** a user checks an MPEG-1 stream with 324 zero bytes after the last slice of one
  picture, and the pictures around them are numbered without a gap
- **THEN** every verdict lists the interpretation that the zero bytes after the last slice of 1
  picture were read as stuffing, in the packet that starts at byte 452

### Requirement: What was left out of a cut MPEG recording is listed

When the decoder left out packets before the first sequence header of an MPEG-1 or MPEG-2 video,
B pictures at its start that predict from a picture before it, or a last picture that stops
before its last row, each verdict SHALL list that as the interpretation
`start-of-a-cut-recording-left-out`, `b-pictures-before-the-first-i-picture-left-out` or
`cut-last-picture-left-out`, with the number of packets or pictures, and SHALL say that a player
may show them.

#### Scenario: A transport stream cut at both ends

- **WHEN** a user checks a transport stream that starts inside a picture, 1 packet before its
  first sequence header, and stops inside its last picture
- **THEN** every verdict lists the three interpretations: the first packet of the video left
  out, 1 B picture left out, and the last picture left out

#### Scenario: A whole stream

- **WHEN** a user checks an MPEG-2 stream that starts with a sequence header and a closed group
  and ends with a whole picture
- **THEN** no verdict lists any of the three interpretations

### Requirement: What was left out of an H.264 or HEVC recording that starts inside a stream is listed

When the decoder left out packets before the first random access picture of an H.264 or HEVC
video, or pictures after it that are shown before it, each verdict SHALL list that as the
interpretation `start-before-the-first-random-access-picture-left-out` or
`leading-pictures-left-out`, with the number where it is known, and SHALL say that a player may
show them.

#### Scenario: An H.264 transport stream cut inside a group

- **WHEN** a user checks an H.264 transport stream that starts 8 packets before an I picture after
  a recovery point message
- **THEN** every verdict lists both interpretations

#### Scenario: A whole stream

- **WHEN** a user checks a stream that starts with an IDR picture
- **THEN** no verdict lists either interpretation

#### Scenario: An order count that starts again

- **WHEN** a user checks an H.264 stream that starts behind a recovery point message, whose first or second
  picture marks every earlier picture as unused for reference, and which shows no picture before its first
- **THEN** no verdict lists either interpretation

#### Scenario: An order count that starts again at a lower count

- **WHEN** the second picture of an H.264 stream that starts behind a recovery point message marks every
  earlier picture as unused for reference, and states a lower order count than the first
- **THEN** the video gets no verdict

#### Scenario: An order count that starts again in a second field

- **WHEN** the second field of the first frame of such a stream marks every earlier picture as unused for
  reference
- **THEN** the video gets no verdict

### Requirement: The summary says under its first line that the start was left out

When the decoder left out the start of a video of any codec, the summary SHALL follow its first
line, and any line labelled "Checked", with a value labelled "Left out". It SHALL say how long the
start is where the file states times, that it predicts from pictures the file does not hold, that the
verdicts say nothing about it, and that the times count from the first frame after it. Where the
decoder cannot tell whether pictures were left out, it SHALL say that some possibly were.

#### Scenario: A recording that starts 11 frames before the first frame analysed

- **WHEN** a user checks an H.264 transport stream at 25 frames per second whose first frame
  analysed comes 11 frames after the first picture it holds
- **THEN** the value labelled "Left out" starts with "the first 0:00.44 of the video"

#### Scenario: A recording that states no times

- **WHEN** a user checks an MPEG-2 elementary stream that starts inside a sequence and whose
  packets state no time
- **THEN** the value labelled "Left out" starts with "the start of the video"

#### Scenario: A recording whose leading pictures cannot be counted

- **WHEN** the decoder cannot tell whether a stream has pictures that FFmpeg leaves out after its
  first random access picture, and the file states no earlier time
- **THEN** the value labelled "Left out" starts with "possibly pictures at the start of the video"

#### Scenario: A video that starts with a picture decoding can start at

- **WHEN** a user checks a stream that starts with an IDR picture
- **THEN** the summary has no line labelled "Left out"

### Requirement: The summary says that a cut last picture was left out

When the decoder left out the last picture of an MPEG video because the file holds only part of it, the summary
SHALL give under its first line a value labelled "Left out" that says so, that a player may show that part, and that
the verdicts say nothing about it. Refer to ADR 0630.

#### Scenario: A recording that stops inside a picture

- **WHEN** a user checks an MPEG-2 recording that is cut inside its last picture
- **THEN** a value labelled "Left out" starts with "the last picture of the video"

#### Scenario: A video that ends with a whole picture

- **WHEN** a user checks a video whose last picture is whole
- **THEN** the summary has no such line

### Requirement: The loop interpretation names the play count

When the file is an animated image that states how often it plays, the interpretation that the
image was analysed as a loop SHALL say so, and SHALL say for a finite count that a reload plays
the image again. Why:
`docs/adr/0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md`.

#### Scenario: An APNG that plays once

- **WHEN** a user checks an APNG of two frames whose `num_plays` is 1
- **THEN** every verdict lists the interpretation that the file is an animated image that states
  it plays once, and a reload plays it again, so its frames were analysed as a loop

### Requirement: A file whose container states a crop gets no verdict

When the container of the checked file states a crop, the command SHALL give no verdict, exit
with code 2 and name the four edges of the crop in its message, because players differ on whether
they apply it. Why: `docs/adr/0204-a-file-whose-container-states-a-crop-gets-no-verdict.md`.

#### Scenario: A crop over a flashing border

- **WHEN** a user checks a Matroska file whose `PixelCrop` elements crop 16 columns at each side,
  where the stored picture flashes
- **THEN** the command exits with 2, names the crop, and says there is no verdict

#### Scenario: The same file without the crop

- **WHEN** a user checks the same packets in a Matroska file without `PixelCrop` elements
- **THEN** the command exits with 1

### Requirement: Clipping and replay use prepared samples

Time-range selection SHALL follow field preparation. Still replay SHALL use the same
presentation and verify source identity and exact time. The frames and the fields SHALL each
be clipped to the same time range, and the stills of each measurement SHALL replay that
measurement.

#### Scenario: Clipping begins on the second field

- **GIVEN** a time range beginning at sample 7 in a top-first sequence
- **WHEN** analysis selects the range and writes a failure still
- **THEN** both select source picture 3, bottom field, at the same exact timestamp

### Requirement: Messages show control characters as escapes

The reason for no verdict, a refusal of the arguments and the progress line on standard error
SHALL show each control character (Unicode category Cc) that a file name, an argument or a
decoder message holds as its escape, such as `\u{1b}`, `\r` or `\n`. Why:
`docs/adr/0335-messages-printed-to-a-terminal-replace-control-characters.md`.

#### Scenario: A missing file whose name holds control characters

- **WHEN** a user on Unix checks a file that does not exist, whose name holds a line feed at
  each end, the escape character, the bell, a carriage return, U+009B and U+007F
- **THEN** the exit code is 3
- **AND** standard error is the one line a missing file gets, with the name's control characters
  shown as `\n`, `\u{1b}`, `\u{7}`, `\r`, `\u{9b}` and `\u{7f}`

#### Scenario: A refused argument with control characters

- **WHEN** a user gives `--rule-set` an identifier that holds control characters, or an option
  of that name
- **THEN** the exit code is 3
- **AND** standard error quotes the argument with each control character shown as its escape
- **AND** a refusal of clap, which spans several lines, is printed on one line with the line
  feeds within it shown as `\n`

#### Scenario: A quoted FFmpeg message with control characters

- **WHEN** a run ends without a verdict for a reason that holds control characters
- **THEN** standard error shows each of them as its escape and the rest of the reason as it is

### Requirement: Standard output holds no control character from the file

The summary SHALL quote no file name but the path of the HTML report on its line labelled
"Report", with each control character written as its escape. The JSON report SHALL write each
control character inside a string as a JSON escape, U+007F to U+009F included. Why:
`docs/adr/0335-messages-printed-to-a-terminal-replace-control-characters.md` and
`docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`.

#### Scenario: A video whose name holds control characters

- **WHEN** a user on Unix checks a video that fails a selected rule set, under a UTF-8 name
  that holds control characters
- **THEN** the exit code is 1
- **AND** the summary but its line labelled "Report" is the one the same video gets under a plain
  name, and that line gives the report's name with each control character as its escape
- **AND** the JSON report on standard output holds no control character but line feeds and
  gives the file's name

### Requirement: No analysis without the memory it needs

Before the analysis, the command SHALL estimate the memory of an analysis in one pass from the
picture size, the selected rule sets, the viewing condition and the stated frame rate. When the
frames' estimate exceeds the memory the analysis may take, the run SHALL end with exit code 3 before
the analysis and say on standard error the picture size, the memory needed and available, and what
the user can do. Why:
`docs/adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md`.

#### Scenario: A picture too large for the memory allowed

- **WHEN** a user runs `seizurecheck --memory 1GB` on a GIF whose screen is 8000 by 8000
  pixels
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error names the file, the picture size of 8000 by 8000 pixels, the memory the
  analysis needs, the 1.0 GB that `--memory` allows, a value of `--memory` that is enough, and
  `--rule-set`, and says there is no verdict

#### Scenario: An analysis that needs exactly the memory allowed

- **WHEN** the estimate equals the memory the analysis may take
- **THEN** the analysis starts

#### Scenario: An analysis that needs one byte more than allowed

- **WHEN** the estimate is one byte more than the memory the analysis may take
- **THEN** the run ends with exit code 3 before the analysis starts

#### Scenario: A small video within the memory allowed

- **WHEN** a user runs `seizurecheck --memory 1GB` on a video of 640 by 360 pixels at 20 frames
  per second whose centre flashes and fails
- **THEN** the exit code is 1
- **AND** standard error holds no memory warning

#### Scenario: The fields of an interlaced file do not fit

- **GIVEN** an interlaced file the field model admits, whose fields come more than 60 times a
  second
- **WHEN** the frames fit in the memory the analysis may take and the fields at twice the frame
  rate do not
- **THEN** the frames give the verdict, "Note" says that the fields were not measured and why,
  and "Not checked" names flashes between the two fields of an interlaced frame

#### Scenario: A raw DV file has the estimate of the same pictures in AVI

- **WHEN** a user runs `seizurecheck --memory 660MB` on a raw DV file of DV25 PAL, on an AVI file
  of the same pictures, and on a raw DV file of DV25 NTSC
- **THEN** standard error warns with about 0.7 GB and about 0.9 GB for both PAL files and about
  0.6 GB and about 0.8 GB for the NTSC file, and each analysis starts

#### Scenario: A stated screen adds the other 10 degree fields to the estimate

- **WHEN** a user runs `seizurecheck --no-html --memory 600MB` on a video of 640 by 360 pixels,
  once with the default viewing condition and once with `--screen 509x286mm --distance 711mm`
- **THEN** standard error holds no memory warning for the first run
- **AND** for the second run it warns with about 0.5 GB and about 0.7 GB, and the analysis starts

#### Scenario: A range of distances adds the fields from both ends

- **WHEN** a user runs `seizurecheck --no-html --memory 700MB --screen 509x286mm` on that video,
  once with `--distance 711mm` and once with `--distance 500mm..711mm`
- **THEN** standard error holds no memory warning for the first run
- **AND** for the second run it warns with about 0.6 GB and about 0.9 GB, and the analysis starts

### Requirement: A warning when video that flashes over the frame may not fit

When the estimate fits but a second estimate, from video that flashes over the whole frame, is
larger than the memory the analysis may take, the analysis SHALL start, and standard error SHALL
first give both estimates and the memory there is, and say that if memory runs short the system
may end the analysis with no verdict, no report and no message from seizurecheck. The warning
SHALL show control characters of the file name as escapes, as the reason for no verdict does.

#### Scenario: A small video between the two estimates

- **WHEN** a user runs `seizurecheck --memory 450MB` on that video, whose estimates are
  416,896,000 and 496,384,000 bytes
- **THEN** the exit code is 1 and standard output is the one the run with `--memory 1GB` gives
- **AND** standard error warns with both figures, both shown as about 0.5 GB, the 0.4 GB
  that `--memory` allows, that the system can end the run with no verdict, and a value of `--memory`
  that covers both estimates

#### Scenario: The second estimate exactly

- **WHEN** the memory the analysis may take equals the second estimate
- **THEN** the analysis starts with no warning

#### Scenario: One byte less than the second estimate

- **WHEN** the memory the analysis may take is one byte less than the second estimate and no less
  than the first
- **THEN** the analysis starts with the warning

### Requirement: The memory an analysis may take

The memory an analysis may take SHALL be the size `--memory` states when the user gives the
option, else what the system says the process can still get: the available memory, or less where
a control group of the process limits it, plus what the process holds already. Without the
option, the command SHALL read that allowance once before hashing the input and use it for
each attempt. When the system says nothing or reports zero, the analysis SHALL start without
the comparison.

#### Scenario: The memory allowed is stated

- **WHEN** a user runs `seizurecheck --memory 1GB` on a file that needs more
- **THEN** standard error says that `--memory` allows 1.0 GB

#### Scenario: The memory allowed is what the system has

- **WHEN** a user checks a file that needs more memory than the system has available, without
  `--memory`
- **THEN** standard error says how much memory is available

#### Scenario: Reading the file fills the group's page cache

- **GIVEN** the analysis fits within a Linux control group's remaining memory
- **WHEN** hashing the video fills enough of the group's page cache to leave less than the estimate
- **THEN** the analysis starts with the allowance from before the read

### Requirement: The HTML report without being asked

Unless `--html`, `--no-html` or `--json -` is given, a run that gives a verdict SHALL write the
HTML report as the file's name followed by `.seizurecheck.html` in the working directory, or else
under that name in the temporary directory, skipping the file to check and a report already
placed. When neither directory takes it, the run SHALL keep its verdict and its exit code, and the
summary SHALL say why. Why: `docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`.

#### Scenario: A run without options

- **WHEN** a user runs `seizurecheck flashing.apng` in a directory that takes files
- **THEN** the directory holds `flashing.apng.seizurecheck.html`, with a still frame for each
  failure
- **AND** the summary's value labelled "Report" is "flashing.apng.seizurecheck.html"

#### Scenario: A working directory that takes no report

- **WHEN** the working directory holds a directory named `flashing.apng.seizurecheck.html`
- **THEN** the report is written to the temporary directory, and the summary's value labelled
  "Report" gives that path

#### Scenario: No directory takes the report

- **WHEN** neither the working directory nor the temporary directory takes the report
- **THEN** the exit code is the verdict's
- **AND** the summary's value labelled "Report" says that the report was not written, as no
  directory took it, and names `--html PATH`

#### Scenario: The JSON report on standard output

- **WHEN** a user runs `seizurecheck --json - video.mp4`
- **THEN** no HTML report is written

### Requirement: No HTML report on request

`--no-html` SHALL write no HTML report, and the summary's value labelled "Report" SHALL say so.
Given with `--html`, it SHALL end the run with exit code 3.

#### Scenario: No HTML report

- **WHEN** a user runs `seizurecheck --no-html video.mp4`
- **THEN** no HTML report is written, and the summary's value labelled "Report" starts with "not
  written, as --no-html asked"
- **AND** `seizurecheck --no-html --html report.html video.mp4` ends with exit code 3

### Requirement: How many failures the summary shows

For a rule set that fails, the summary SHALL show its first failure in time and, when there are
more, "+N more failures" after it. Without an HTML report and with failures left out, the value
labelled "Report" SHALL say how to list them all. The JSON and the HTML report SHALL keep every
failure.

#### Scenario: A rule set that fails four times

- **WHEN** a video flashes over the whole frame 10 times per second in four bursts of 1 s, after
  5 s of black and then 3 s apart, and is checked with `--rule-set itu-r-bt1702-3`
- **THEN** the rule set's one failure row starts at 0:05 and ends with "+3 more failures"
- **AND** the JSON report lists four failures

#### Scenario: A rule set that fails once

- **WHEN** such a video with one burst is checked with `--rule-set itu-r-bt1702-3`
- **THEN** the rule set has one failure row, and nothing says there are more

#### Scenario: More failures than the summary shows, and no HTML report

- **WHEN** such a video with two bursts is checked with `--rule-set itu-r-bt1702-3 --no-html`
- **THEN** the failure ends with "+1 more failure", and the value labelled "Report" is "not
  written, as --no-html asked; run again with --json - to list every failure"

### Requirement: The summary leaves the details to the reports

The summary SHALL leave to the reports the full name, edition and analysis version of each rule
set, the clause of each finding, what a flash is, the interpretations, what their lenient readings
do, the evidence notes and the photometric model of each verdict, except that a fail whose every
failure rests on a stricter side SHALL name that reading on its first row, where the HTML report
names it. Refer to ADR 0362 and ADR 0453.

#### Scenario: What the summary leaves to the reports

- **WHEN** a video fails Ofcom only because its leading edges are 9 frames apart at 30 frames per
  second
- **THEN** the HTML report says the failure rests on one interpretation alone, and the summary
  does not
- **AND** the summary's Ofcom row and the HTML report's verdict say "every failure rests on the
  stricter side seizurecheck takes where the text is silent: the 9 frames are 360 ms, 9 frames at
  25 frames per second (nine-frames-are-360-ms)"

#### Scenario: A failure that remains names no stricter side

- **WHEN** a failure remains under every lenient reading seizurecheck evaluates for it
- **THEN** neither the summary nor the HTML report says "every failure rests on"

### Requirement: An interlaced file is measured as frames and as fields

The command SHALL measure a file with a frame flagged interlaced twice when the field model of
ADR 0264 admits its first picture: as frames, both fields woven as decoded, and as the fields
of that model. A rule set SHALL fail when either measurement fails. A file the model refuses at
its first picture, or one whose fields would not fit in memory, SHALL be measured as frames
only. Refer to ADR 0364 (`docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md`).

#### Scenario: A flash between the two fields

- **GIVEN** 25 identical generated pictures at 25 a second whose top and bottom fields are white
  and black in a patch of 40% of the picture, top or bottom field first, in FFV1/AVI, MPEG-2
  in a transport stream or MXF, ProRes in MOV or H.264 in MP4
- **WHEN** the command checks it under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples and the rule set fails on a failure found in the fields

#### Scenario: A failure each measurement finds

- **GIVEN** a generated interlaced file whose woven frames show a stationary pattern and whose
  fields alternate in a patch
- **WHEN** the command checks it under ITU-R BT.1702-3
- **THEN** the rule set fails with a stationary pattern found in the frames and a luminance
  flash found in the fields

#### Scenario: A file outside the model's domain

- **GIVEN** an elementary MPEG-2 stream of field pictures without container timing, or MPEG-4 Part 2
  in MOV with interlaced frames
- **WHEN** the command checks it
- **THEN** it measures the frames only and gives a verdict
- **AND** "Not checked" names flashes between the two fields of an interlaced frame
- **AND** "Note" says the fields were not measured and which condition the file does not meet

#### Scenario: MPEG-2 frames coded as two field pictures

- **GIVEN** an MPEG-2 stream whose frames are coded as pairs of field pictures in a transport
  stream, MXF or MOV, with a one-field flash in a 40% patch, top or bottom field first
- **WHEN** the command checks it with no option
- **THEN** it measures the frames and the fields, taking the field order from the parity of the
  first coded field picture
- **AND** the rule sets report matching field-rate flash failures as for the paired frame-coded
  MPEG-2 stream

#### Scenario: Interlaced MXF and MOV

- **GIVEN** H.264 in MXF or in MOV with interlaced frames, each picture lasting one stated period
- **WHEN** the command checks it
- **THEN** it measures the frames and the fields

#### Scenario: A progressive file

- **WHEN** the command checks a file whose frames are all progressive
- **THEN** it measures the frames once and no failure names a measurement

#### Scenario: The model stops part way through the file

- **GIVEN** an MPEG-2 transport stream the model admits whose 20th picture has no timestamp
- **WHEN** the command checks it
- **THEN** the frames are measured to the end and the fields of the first 18 pictures
- **AND** a failure the fields found before that stays in the verdict
- **AND** "Note" says where the fields stopped and why, and "Not checked" names flashes between
  the two fields of an interlaced frame

### Requirement: The fields of pictures that change are measured across the change

The command SHALL measure the fields of an interlaced video on, where its pictures change their size, their
shape or their colours, and SHALL read the fields in each way in which it reads the frames. All these readings
SHALL find the same fields, or there is no verdict. The fields SHALL end where the field order changes. The record
is ADR 0622 (`docs/adr/0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md`).

#### Scenario: A flash between the fields across the change

- **WHEN** the last four fields of interlaced BT.601 pictures of 64 by 64 pixels are in turn grey and black, and so
  are the first four of BT.709 ones of 96 by 96 that follow
- **THEN** every rule set gives a fail for a flash found in the fields, which neither part gets on its own

#### Scenario: A flash between the fields of one part

- **WHEN** the fields of one part are in turn in a red and in another colour for a second, and larger black pictures,
  other colours or another shape come before or after it
- **AND** more than a second of still pictures lies before a change of the colours, where the part has no flash in its
  own colours and one in those after the change
- **THEN** each rule set gives the verdict it gives for that part on its own

#### Scenario: Progressive pictures follow

- **WHEN** larger progressive pictures follow a second of such fields
- **THEN** the frames are measured to the end, and the rule sets give a fail for the flash found in the fields
- **AND** the report says that the fields were measured up to 1 s and that a progressive picture follows

### Requirement: The summary names the measurement of each failure

For a file measured as frames and as fields, each failure the summary shows SHALL say after its
kind "in the frames" or "in the fields", and each warning SHALL end with "found in the frames" or
"found in the fields". The words of a file measured once SHALL not change, apart from the note
of an interlaced file that says why its fields were not measured.

#### Scenario: A field flash in the summary

- **WHEN** the command checks the generated field flash under WCAG 2.3.1
- **THEN** its row reads "luminance flashes in the fields" before the values

#### Scenario: The reason in the summary

- **WHEN** the command checks an interlaced MOV file of MPEG-4 Part 2 video
- **THEN** the summary says "The fields were not measured:" and the condition the file does not
  meet

### Requirement: A picture stored on its side gets the verdicts of the same picture stored upright

A file that asks for a turn by 90 degrees, in its container or in its pictures, SHALL get the
verdicts, the findings, the places and the still frames of a file that stores the same pictures
upright, under every rule set and every viewing condition. The reports SHALL differ only in the
file's name, size and digest and the interpretation of the turn. This is an interpretation,
recorded in ADR 0365 and ADR 0432.

#### Scenario: A flash stored on its side

- **WHEN** a user checks 540 by 960 pictures with a block of 120 by 120 pixels flashing, stored
  upright, and the same pictures stored as 960 by 540 with a turn of 90 degrees in MP4 and in MOV,
  and in MP4 with the turn in a display orientation message
- **THEN** every rule set passes for all four files, with equal JSON reports apart from the
  file's name, size and digest and the turn's interpretation

#### Scenario: Fine stripes stored on their side

- **WHEN** a user checks 540 by 960 pictures of horizontal stripes 2 pixels a pair, stored upright
  and stored on their side
- **THEN** every rule set passes for each file, with equal reports apart from the file's name,
  size and digest and the turn's interpretation

#### Scenario: Coarse stripes stored on their side under a stated screen

- **WHEN** a user checks 540 by 960 pictures of vertical stripes 70 pixels a pair with a screen
  of 480 by 270 mm viewed from 600 mm, stored upright and stored on their side
- **THEN** ITU-R BT.1702-3, Ofcom and NHK/JBA fail and the other rule sets pass for each file,
  with equal reports apart from the file's name, size and digest and the turn's interpretation,
  and equal still frames

#### Scenario: A flash stored on its side on a small screen

- **WHEN** a user checks the flashing block with a screen of 480 by 270 mm viewed from 200 mm,
  stored upright and stored on its side
- **THEN** WCAG 2.3.1 and the Trace 2024 proposal fail and the other rule sets pass for each file,
  with equal reports apart from the file's name, size and digest and the turn's interpretation,
  and equal still frames

#### Scenario: An interlaced picture stored on its side

- **WHEN** a user checks an interlaced file whose pictures ask for a turn by 90 degrees
- **THEN** the field model measures no field, the summary and the reports name the reason, and
  the verdicts are those of the turned frames

### Requirement: A display matrix that asks for more than a quarter turn and a mirror gets no verdict

A file whose display matrix asks for more than a turn by a multiple of 90 degrees and a mirror
SHALL get no verdict, and the message SHALL say what it asks for. Only a resampling shows such a
picture, as ADR 0365 records.

#### Scenario: A turn by 45 degrees

- **WHEN** a user checks a file whose display matrix asks for a turn by 45 degrees
- **THEN** the command gives no verdict and says on standard error that the file asks a player to
  turn the picture by 45 degrees counter-clockwise

#### Scenario: A turn by 89.6 degrees

- **WHEN** a user checks a file whose display matrix asks for a turn by 89.6 degrees
- **THEN** the command gives no verdict and says on standard error that the file asks a player to
  stretch or slant the picture, or to turn it by a fraction of a degree off a quarter turn

### Requirement: A value with its unit

Each value of `--screen` and `--distance` SHALL end in one unit, `mm`, `cm`, `m` or `in`, written
right after the last number, and SHALL take decimals with a point. A value without a unit, with
another unit, with a unit after each number, with a comma, with 0, finer than a micrometre or
longer than 1 km SHALL end the run with exit code 3 and a message that says what is wrong and
gives an example (ADR 0369).

#### Scenario: Each unit

- **WHEN** a user states `50.9x28.6cm` from `71.1cm`, `0.509x0.286m` from `0.7m`, or `20x11.25in`
  from `28in`
- **THEN** the reports record pictures of 509 by 286, 509 by 286 and 508 by 285.75 mm, seen from
  711, 700 and 711.2 mm

#### Scenario: A value without a unit

- **WHEN** a user runs `seizurecheck --screen 23 --distance 70cm video.mp4`
- **THEN** the exit code is 3 and the message includes "23 has no unit; write one of mm, cm, m or in
  right after the number, such as 23in"

#### Scenario: A unit seizurecheck does not read

- **WHEN** a user states the distance as `70CM` or `2ft`
- **THEN** the exit code is 3 and the message names the unit and lists `mm`, `cm`, `m` and `in`

### Requirement: The screen and the distance come together

`--screen` without `--distance`, or `--distance` without `--screen`, SHALL end the run with exit
code 3 and a message that names the other option with an example (ADR 0369). With `--shown-at`
either SHALL end the run with the message that refuses the mix (ADR 0370).

#### Scenario: A distance without a screen

- **WHEN** a user runs `seizurecheck --distance 70cm video.mp4`
- **THEN** the exit code is 3 and the message names `--screen` with the example `--screen 27in`

### Requirement: A size shown at on a web page

The command SHALL take `--shown-at <size>`: the width and height in whole CSS pixels at which a
web page shows the file, joined by `x` and followed by the unit `px`. A value without the unit,
with another unit, one or three numbers, a fraction of a CSS pixel, 0 or a side over
4,294,967,295 SHALL end the run with exit code 3 and a message with an example. `--shown-at`
SHALL NOT be given with `--screen` or `--distance`. Refer to ADR 0370.

#### Scenario: A GIF at its size on a page

- **WHEN** a user runs `seizurecheck --rule-set wcag-2-2-sc-2-3-1 --shown-at 300x200px` on a 300 by 200
  animation whose 150 by 120 patch flashes
- **THEN** WCAG passes
- **AND** with a 200 by 150 patch WCAG fails

#### Scenario: The summary names the size

- **WHEN** a user runs `seizurecheck --rule-set itu-r-bt1702-3 --shown-at 300x200px video.mp4`
- **THEN** the value labelled "Screen" is "shown at 300×200 CSS pixels, as you stated, patterns
  seen from 3,240–9,720 CSS pixels away" and no line suggests stating a screen

#### Scenario: A fraction of a CSS pixel

- **WHEN** a user runs `seizurecheck --shown-at 300.5x200.25px video.mp4`
- **THEN** the exit code is 3 and the message says "300.5x200.25px is not whole CSS pixels; round
  each side up, such as 301x201px"

#### Scenario: A size shown at with a screen

- **WHEN** a user runs `seizurecheck --shown-at 300x200px --screen 27in --distance 70cm video.mp4`
- **THEN** the exit code is 3 and the message is "seizurecheck: --shown-at is the size a web page
  shows the file at, and --screen and --distance describe a screen seen from a distance: give
  one or the other. Run seizurecheck --help for the options."

### Requirement: A report path that takes no file is refused before the file is read

Before it reads the file to check, for each report to a file (`--json PATH` other than `-`,
`--html PATH`) the command SHALL create the side file the final write makes in the report's
directory and remove it. On failure it SHALL exit 3, print nothing to standard output, and say
on standard error the option, the report path, the reason in words, that nothing was checked,
and that there is no verdict.

#### Scenario: A JSON report in a missing directory

- **WHEN** a user runs `seizurecheck --json <missing directory>/report.json missing.mp4` and
  neither the directory nor the file to check exists
- **THEN** the exit code is 3, standard output is empty, and standard error names `--json`
  and the report path, says the directory does not exist and that nothing was checked, and
  does not name `missing.mp4`

#### Scenario: An HTML report in a missing directory

- **WHEN** a user runs `seizurecheck --html <missing directory>/report.html missing.mp4` and
  neither the directory nor the file to check exists
- **THEN** the exit code is 3, standard output is empty, and standard error names `--html`
  and the report path, says the directory does not exist and that nothing was checked, and
  does not name `missing.mp4`

#### Scenario: A report under a regular file

- **WHEN** a user runs `seizurecheck --json <regular file>/report.json missing.mp4`, or the
  same with `--html` and `report.html`, where no file can be created in place of the regular
  file
- **THEN** the exit code is 3, standard output is empty, and standard error names the option,
  the report path and the regular file, says that no file can be created in it and that
  nothing was checked

### Requirement: No message names the side file of a report

No message of the command SHALL name a `.seizurecheck-partial` file. A report that cannot be
written, before the file is read or at the end after the analysis, SHALL name the report path
and the reason in words, and not the side file written beside it.

#### Scenario: A report that cannot be written at the end

- **WHEN** a report cannot be moved into place at the end of a run, because a directory stands
  at the HTML report's path
- **THEN** the exit code is 3, and standard error names the report path and no
  `.seizurecheck-partial` file

#### Scenario: A report under a regular file

- **WHEN** a user runs `seizurecheck --json <regular file>/report.json missing.mp4`
- **THEN** standard error names no `.seizurecheck-partial` file

### Requirement: Finding the right option

Every argument refusal SHALL start with `seizurecheck:` and end with
`Run seizurecheck --help for the options.` The command SHALL suggest a similar option
when clap finds one.

#### Scenario: A mistyped report option

- **WHEN** the user runs `seizurecheck --jsn report.json film.mp4`
- **THEN** the message suggests `--json` and ends with the help hint
- **AND** the exit code is 3

### Requirement: Help fits the terminal

The command SHALL wrap help at word boundaries to the terminal width up to 100 columns.
A URL SHALL stay intact even when wider than the terminal. The command SHALL leave one line
per option when standard output is redirected.

#### Scenario: A terminal below the cap

- **WHEN** a terminal has 99 columns
- **THEN** help wraps at 99 columns

#### Scenario: A terminal above the cap

- **WHEN** a terminal has 101 columns
- **THEN** help wraps at 100 columns

#### Scenario: Piped output

- **WHEN** the user pipes help into a text search
- **THEN** each option and its description share a line

### Requirement: Help links the guide to reading the output

Near the end of the help, seizurecheck MUST print the URL of `docs/reading-the-output.md` on
its own line. The link MUST use the same Git reference as the summary.

#### Scenario: Help from a release archive

- **WHEN** a user runs `seizurecheck --help` from the archive of version 1.2.3
- **THEN** the help includes `https://github.com/martinfrancois/seizurecheck/blob/v1.2.3/docs/reading-the-output.md` on its own line

#### Scenario: Help from a development build

- **WHEN** a user runs `seizurecheck --help` from a local build without a release tag
- **THEN** the help includes `https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md` on its own line

### Requirement: Help links the guide to recording what a web page draws

Near the end of the help, below the link to the guide to reading the output, seizurecheck MUST
print the line `Recording what a web page draws` and below it the URL of
`docs/recording-web-content.md` on its own line. The link MUST use the same Git reference as the
summary.

#### Scenario: Help from a release archive

- **WHEN** a user runs `seizurecheck --help` from the archive of version 1.2.3
- **THEN** the help includes `https://github.com/martinfrancois/seizurecheck/blob/v1.2.3/docs/recording-web-content.md` on its own line, below the line `Recording what a web page draws`

#### Scenario: Help from a development build

- **WHEN** a user runs `seizurecheck --help` from a local build without a release tag
- **THEN** the help includes `https://github.com/martinfrancois/seizurecheck/blob/main/docs/recording-web-content.md` on its own line, below the line `Recording what a web page draws`

### Requirement: The video path must lead to a regular file

The command SHALL follow links to check the input file type. If the path leads to anything
other than a regular file, the command SHALL refuse it before opening it, exit with code 3,
print nothing to standard output and write no report. Standard error SHALL name the path,
explain why a pipe cannot supply the video and tell the user to save the video to a file.

#### Scenario: A pipe on standard input

- **WHEN** a user runs `cat video.mp4 | seizurecheck /dev/stdin` on Linux
- **THEN** the command refuses the pipe without reading any bytes, with exit code 3

#### Scenario: A named pipe without a writer

- **WHEN** a user checks a named pipe and no process has opened it for writing
- **THEN** the command refuses the pipe without waiting for a writer, with exit code 3

#### Scenario: A regular file on standard input

- **WHEN** a user runs `seizurecheck /dev/stdin < video.mp4` on Linux
- **THEN** the verdicts and exit code match those of `seizurecheck video.mp4`

### Requirement: A file that states a display gamma is also measured on a television

The command SHALL measure the frames of a file that states a display gamma of 2.2 or 2.8 a second
time, given the transfer function of SDR video, under the rule sets whose photometric model of SDR
video differs from their model of the stated display. A rule set SHALL fail when either
measurement fails. When the command measures fields, it SHALL use the same distinct displays for
the fields as for the frames of each rule set. This is recorded in ADR 0433 and ADR 0459.

#### Scenario: Full-range Y'CbCr tagged code 4

- **GIVEN** a Matroska file of full-range Y'CbCr greys tagged transfer code 4 that flashes between
  the greys 232 and 255 five times a second for three seconds
- **WHEN** the command checks it
- **THEN** ITU-R BT.1702-3 and WCAG 2.3.1 fail, and each failure names the BT.1886 display

#### Scenario: Full-range Y'CbCr tagged code 5

- **GIVEN** the same file with the greys 235 and 255 and transfer code 5
- **WHEN** the command checks it
- **THEN** ITU-R BT.1702-3 and WCAG 2.3.1 fail, and each failure names the display with a gamma
  of 2.8

#### Scenario: Ofcom and ISO 9241-391 alone

- **WHEN** the command checks a file tagged code 4 under Ofcom and ISO 9241-391 only
- **THEN** it measures the file once and the summary does not say it was measured on two displays

#### Scenario: Identical frames with a flash between their fields

- **GIVEN** fifteen identical interlaced pictures at five frames per second whose two fields
  show full-range greys 232 and 255 with transfer code 4, or 235 and 255 with code 5
- **WHEN** the command checks the file
- **THEN** ITU-R BT.1702-3 and WCAG 2.3.1 fail on the fields, on BT.1886 alone for code 4
  and on gamma 2.8 alone for code 5
- **AND** under the stated-display reading alone, code 4 passes and code 5 fails

### Requirement: The summary names the display of each failure

For a file measured on two displays, the summary SHALL say in a note "Measured on the display the
file states, a gamma of 2.2, and on the BT.1886 display of a television; a rule set fails when
either fails." (with 2.8 for code 5), and each failure it shows SHALL say after its kind on which
display it was measured, for example "luminance flashes on a display with a gamma of 2.2". The
words of a file measured on one display SHALL not change.

#### Scenario: A flash the stated display alone counts

- **WHEN** the command checks an animated PNG with a `cICP` chunk of code 4 that flashes between
  black and the grey 94
- **THEN** the WCAG 2.3.1 row reads "luminance flashes on a display with a gamma of 2.2" before
  the values, and no row names the BT.1886 display

### Requirement: A PNG that states a gamma is measured with its power and as other viewers show it

The command SHALL measure the frames of a PNG that states a gamma again on the sRGB curve and,
where FFmpeg's tag names a display gamma for the value, with that gamma and on a television, each
under the rule sets whose model of it is new. A rule set SHALL fail when any measurement fails,
and each failure SHALL name its display. This is recorded in ADR 0441.

#### Scenario: The gamma FFmpeg 4 and 5 wrote

- **GIVEN** an animated PNG with a `gAMA` chunk of 50,994 and a `cHRM` chunk that flashes between
  black and the grey 80 five times a second for three seconds
- **WHEN** the command checks it
- **THEN** ITU-R BT.1702-3, WCAG 2.3.1, the Trace proposal and NHK/JBA fail, and each failure
  names the PNG gamma model of 50,994

#### Scenario: A gamma of 1 / 1.8

- **GIVEN** the same file with a `gAMA` chunk of 55,556, with or without the `cHRM` chunk
- **WHEN** the command checks it
- **THEN** the same four rule sets fail, and the summary says the file was measured with the
  power it states and on the sRGB curve

#### Scenario: A gamma beside 1 / 2.2

- **GIVEN** an animated PNG with a `gAMA` chunk of 45,554 that flashes between the greys 12 and 90
- **WHEN** the command checks it
- **THEN** the same four rule sets fail at the stated power, and each lists the 2.2 power, the
  BT.1886 display and the sRGB curve in `also_measured_with`

#### Scenario: A flash only the sRGB curve shows

- **GIVEN** an animated PNG with a `gAMA` chunk of 33,333 that flashes between black and the grey
  90
- **WHEN** the command checks it
- **THEN** the same four rule sets fail on the sRGB curve, and pass under the lenient reading of
  `stated-png-gamma-also-as-other-viewers-show-it`

### Requirement: The frames of each finding in the summary

Under each failure and warning the summary SHALL give its first and last frame and how many
frames it spans, after its first and last timecode when the file states a start timecode, such as
"timecode 10:00:01:19–10:00:02:24, frames 44–74 (31 frames)". Without a frame rate it SHALL give
neither.

#### Scenario: A failure in a file with a start timecode

- **WHEN** a user checks an MXF file at 25 frames per second whose start timecode is 10:00:00:00
- **THEN** the line under the first failure starts with "timecode 10:00:0" and gives its frames

#### Scenario: A file without a start timecode

- **WHEN** a user checks a Matroska file at 25 frames per second that states no timecode
- **THEN** the line under the first failure gives its frames and no timecode

### Requirement: A timecode or a frame number the file can't place gets no verdict

The command SHALL exit with code 3 and say why on standard error when `--from` or `--to` gives a
timecode or a frame number and the file states no frame rate, a timecode and the file states no
start timecode, or a timecode before the start timecode. It SHALL do the same after the analysis
when the frames do not keep the frame rate the file states.

#### Scenario: A timecode before the start

- **WHEN** a user checks a file whose start timecode is 10:00:00:00 with `--from 09:59:59:00`
- **THEN** the exit code is 3
- **AND** standard error says that the timecode lies before the timecode of the first frame

#### Scenario: A timecode in a file without one

- **WHEN** a user checks a file that states no timecode with `--from 00:00:01:00`
- **THEN** the exit code is 3
- **AND** standard error says that the file states no timecode for its first frame

### Requirement: A file that asks for two turns gets no verdict

A file whose container's display matrix and the pictures of its stream ask for different turns,
or whose pictures ask for different turns, SHALL get no verdict and exit with code 2, and the
message SHALL name both turns. This is an interpretation, recorded in ADR 0432.

#### Scenario: The container and the stream turn two ways

- **WHEN** a user checks `unproven-display-orientation-against-the-container.mp4`
- **THEN** the command prints that it does not read the layout of the video at frame 1, that the
  file asks in two ways how to show the picture, turned by 90 degrees clockwise and turned by 90
  degrees counter-clockwise, and that there is no verdict
- **AND** the exit code is 2

### Requirement: Pixels that are not square are measured as shown

A file whose pixels are not square SHALL get the verdicts of its picture stretched to square
pixels, under every rule set and viewing condition. A file whose pixel shape stretches the
picture more than 4 times, or whose shape only the header of a picture format states, SHALL get
no verdict and exit with code 2. This is an interpretation, recorded in ADR 0436.

#### Scenario: Fine stripes of HDV

- **WHEN** a user checks 1440 by 1080 pictures of 4:3 pixels with vertical stripes of two light
  columns and one dark one on a screen of 480 by 270 mm viewed from 864 mm
- **THEN** ITU-R BT.1702-3 fails with a stationary pattern whose shortest period is 4 pixels,
  15.08 cycles per degree
- **AND** the same pictures with square pixels pass ITU-R BT.1702-3

#### Scenario: Coarse stripes of pixels narrower than square

- **WHEN** a user checks 720 by 480 pictures of 10:11 pixels with vertical stripes 88 pixels a
  pair on a screen of 480 by 270 mm viewed from 1000 mm
- **THEN** ITU-R BT.1702-3 fails with a stationary pattern whose shortest period lies inside the
  band of the picture as shown and outside the band of the picture as stored
- **AND** the same pictures with square pixels pass ITU-R BT.1702-3

#### Scenario: A pixel shape of 5:1

- **WHEN** a user checks a file whose pixel shape is 5:1
- **THEN** the command prints that the file states a pixel shape of 5:1 that stretches the
  picture more than 4 times, and that there is no verdict
- **AND** the exit code is 2

#### Scenario: Pixels that only a PNG header states as not square

- **WHEN** a user checks an APNG file whose pHYs chunk states pixels that are not square
- **THEN** the command prints that web browsers show square pixels while the `ffmpeg` program
  stretches the picture, and that there is no verdict
- **AND** the exit code is 2

#### Scenario: An interlaced file of pixels wider than square

- **WHEN** a user checks an interlaced MPEG-2 file of 100 by 64 pixels of 256:225 with a flash
  between its fields
- **THEN** WCAG 2.3.1 fails in the fields, and the report gives the video and the source pictures
  of the field model as 114 by 64

### Requirement: Marked pictures of the first failures

With an HTML report, the command SHALL count the frames before a failure a second time and mark the
pixels over the limit at the failure's first frame, for the first three failures of each rule set
that are counted for each pixel. Without an HTML report, or without a failure to mark, it SHALL
count no frame a second time. No verdict SHALL depend on the second count.

#### Scenario: The pixels of a flashing square

- **WHEN** a user checks with `--html` a video whose square over 42% of the frame flashes on a
  ground at rest, and a rule set reports a failure
- **THEN** the marked picture is white in the square and dark grey elsewhere
- **AND** its caption gives the number of pixels of the square

### Requirement: The second count must be close to the first

The command SHALL mark the pixels of the second count only when it breaks the same limit at the failure's first
frame and is close to the analysis there. Its flash area SHALL differ by 2% or less, and each side of the
rectangle by 2% or less of the frame's side. When an area or a rectangle differs, the report SHALL give both flash
areas, that of the analysis first. The outline SHALL stay that of the analysis.

#### Scenario: A count just close enough

- **WHEN** the analysis counts 8,000 pixels at a failure's first frame and the second count 7,840
- **THEN** the marked picture shows the 7,840 pixels in white
- **AND** its caption gives both counts
- **AND** its outline is that of the still frames

#### Scenario: A count that needs earlier frames

- **WHEN** the analysis counts 8,000 pixels at a failure's first frame and the second count 7,839
- **THEN** the report marks no pixels, says that the frames could not be counted a second time with the same
  result, and gives both counts

#### Scenario: Another rectangle

- **WHEN** in a frame 1,000 pixels wide the rectangle of the second count ends 20 columns before that of the analysis
- **THEN** the report marks the pixels
- **AND** it marks none when the rectangle ends 21 columns before that of the analysis

### Requirement: The second count must hold the parts of both readings

Of the two largest readings, those of the second count SHALL be as close to those of the analysis as the flash area
must be, in either order. A missing one has 0 pixels. Or the smaller one SHALL have at least as many pixels as in the
analysis, while the marked pixels are within 2% of the largest reading. The rectangle of each of the two in the
analysis SHALL hold as many marked pixels as that reading, less 2% of the flash area. Otherwise the command SHALL
mark no pixels.

#### Scenario: A part of the picture is missing

- **WHEN** two parts of the picture break a limit at a failure's first frame, each under another reading of the
  rule set, and the second count finds only the larger part
- **THEN** the report marks no pixels, although the flash areas are as large

#### Scenario: A part of the picture is missing and another reading grew

- **WHEN** two parts of the picture break a limit at a failure's first frame, each under another reading of the
  rule set, and the second count finds only the larger part, under both readings
- **THEN** the report marks no pixels

#### Scenario: Another reading grew over the same pixels

- **WHEN** the flash areas are as large, and the second count finds more pixels than the analysis under the other
  reading, all of them within the flash area
- **THEN** the report marks the pixels, and the caption gives both counts

#### Scenario: Too few marked pixels where a reading was

- **WHEN** the analysis counts 8,000 pixels under one reading and 4,000 in another part of the picture under the
  other, and the rectangle of those 4,000 holds 3,840 marked pixels
- **THEN** the report marks the pixels
- **AND** it marks none when that rectangle holds 3,839 marked pixels

#### Scenario: Two readings change places

- **WHEN** the analysis counts 500 pixels on the left under one reading and 499 on the right under the other, and the
  second count 490 on the left and 499 on the right
- **THEN** the report marks the pixels
- **AND** it marks none when the second count finds 489 pixels on the left

### Requirement: The second count starts with the frame on screen

The second count SHALL start with the frame on screen at the time it looks back to, however long
before that time the frame came on.

#### Scenario: A picture held before the flashes

- **WHEN** a picture stays on screen for ten seconds and a square of it then flashes eight times in a
  second
- **THEN** the marked picture of the failure is white in the square

### Requirement: Failures without marks have a reason

The command SHALL pass a reason for every failure it does not mark: scene changes, a flash that
moves, a pattern, a synchronized red flash, a failure found in the fields, a file measured on
several displays, or a failure after the first three.

#### Scenario: More failures than are marked

- **WHEN** a rule set reports four flash failures that are counted for each pixel
- **THEN** the first three have a marked picture
- **AND** the fourth says that seizurecheck marks the first 3 failures of each rule set

#### Scenario: A video that is cut too often

- **WHEN** a rule set reports a failure for scene changes
- **THEN** that failure says that scene changes are counted over the whole picture

### Requirement: The summary says which pictures were dropped inside an HEVC or VVC video

When FFmpeg dropped pictures inside an HEVC or VVC video, the summary SHALL give under its first line a value
labelled "Left out" that says how many, when, that a player may show them, and that the verdicts say nothing
about them. For VVC it SHALL say that the number can include pictures that are not to be shown. With a time
range it SHALL say that the count starts at the start of the video. Each verdict SHALL list the interpretation
`pictures-dropped-at-a-sequence-start`.

#### Scenario: Two recordings joined after the end of a sequence

- **WHEN** a user checks an HEVC stream at 25 frames per second that lost 5 pictures where its eighth
  frame analysed starts a sequence
- **THEN** the value labelled "Left out" starts with "5 pictures that FFmpeg dropped at 0:00.28"

#### Scenario: A whole stream without dropped pictures

- **WHEN** a user checks an HEVC stream whose pictures all come back
- **THEN** the summary has no such line, and no verdict lists the interpretation

#### Scenario: A VVC video that lost pictures

- **WHEN** a user checks a VVC video at 25 frames per second that lost 4 pictures before the time 0.96 s
- **THEN** the value labelled "Left out" starts with "4 pictures that FFmpeg dropped at 0:00.96" and says that the
  number can include pictures that the stream marks as not to be shown

### Requirement: What was left out at the start of a VVC video is listed

When FFmpeg left out pictures at the start of a VVC video, each verdict SHALL list that as the interpretation
`leading-pictures-left-out`, with their number, and SHALL say that a player may show them. Why:
`docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.

#### Scenario: A VVC recording that starts at a gradual decoding refresh picture

- **WHEN** a user checks a VVC video that starts 16 pictures before its first recovery point
- **THEN** every verdict lists the interpretation with 16 pictures that come before the point from which every
  picture can be decoded whole

### Requirement: A reader that stops early

When the program that reads standard output stops before it has read everything, the command SHALL
print no message about it, keep the reports it wrote and exit with the code it would give had
everything been read: the code of the verdict for a check, and 0 for `--help` and `--version`.
This SHALL hold on Linux, macOS and Windows. See ADR 0520
(`docs/adr/0520-a-reader-that-stops-early-changes-nothing-about-the-run.md`).

#### Scenario: A reader that takes the first lines only

- **WHEN** a user runs `seizurecheck --json report.json video.mp4` into a program that exits
  without reading, and the video fails a rule set
- **THEN** standard error is empty
- **AND** the exit code of seizurecheck is 1
- **AND** `report.json` and the HTML report stay

#### Scenario: The JSON report without a reader

- **WHEN** a user runs `seizurecheck --json - video.mp4` into a program that exits without reading,
  and the video passes every rule set
- **THEN** standard error is empty and the exit code of seizurecheck is 0

#### Scenario: The help without a reader

- **WHEN** a user runs `seizurecheck --help` into a program that exits without reading
- **THEN** standard error is empty and the exit code of seizurecheck is 0

#### Scenario: Standard output on a full disk

- **WHEN** standard output goes to a file on a disk that has no space left, even without the HTML report
  nobody asked for
- **THEN** the exit code is 3, standard error says that standard output cannot be written, and the
  run leaves no report

### Requirement: A refused file and an unfinished run have different exit codes

A run without a verdict SHALL exit with code 2 when it refuses the file, that is when the same
check of the same bytes gives no verdict on any machine, because of what is in them. It SHALL exit
with code 3 for every other reason. `--help` SHALL list the four exit codes. The reasons of each
code are in ADR 0521
(`docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md`).

#### Scenario: A pipeline sorts two files

- **WHEN** a pipeline checks a damaged file, and then a sound file with too little memory
- **THEN** the first run exits with 2 and the second with 3

#### Scenario: A mistake in the arguments

- **WHEN** a user runs `seizurecheck --from 3s video.mp4`
- **THEN** the exit code is 3

#### Scenario: A disk that fails while the video is read

- **WHEN** the system fails to read a sound video, or has no memory left for the decoder
- **THEN** the exit code is 3
- **AND** standard error does not say that the file is damaged

#### Scenario: A name the decoder cannot take

- **WHEN** a user on Linux checks a sound video whose name is not valid UTF-8
- **THEN** the exit code is 3
- **AND** standard error asks to rename the file

#### Scenario: An internal error

- **WHEN** seizurecheck stops at an error in its own code
- **THEN** the exit code is 3

### Requirement: A file that changes during the run is not refused

Before the command refuses a file, it SHALL read its bytes again. When they differ from the bytes
the run started with, the command SHALL exit with code 3 and say that the file changed during the
run, because a file that is still being copied reads like a damaged one.

#### Scenario: A file that is still being copied

- **WHEN** a user checks an MP4 file while another program still writes it, and seizurecheck finds
  it damaged
- **THEN** the exit code is 3
- **AND** standard error says that the file changed and asks to run the check again

### Requirement: The memory limit is a size with its unit

`--memory` SHALL take one number, with decimals allowed, followed without a space by `MB` for
1,000,000 bytes or `GB` for 1,000,000,000 bytes. A part of a byte is left out. Any other value
SHALL end the run with exit code 3 before the file is read, with a message that says what is wrong
and gives an example: a number without a unit, another unit, a comma, a size below one byte, and a
size whose bytes do not fit in 64 bits. See ADR 0522
(`docs/adr/0522-the-memory-limit-is-stated-in-mb-or-gb.md`).

#### Scenario: Two units and decimals

- **WHEN** a user gives `--memory` the value 1.5GB in one run and 1500MB in another
- **THEN** both runs may take 1,500,000,000 bytes

#### Scenario: A limit below what the video needs

- **WHEN** a user runs `seizurecheck --memory 1MB` on a flashing video of 640 by 360 pixels
- **THEN** the exit code is 3
- **AND** standard error says that `--memory` allows 0.0 GB

#### Scenario: A number without a unit

- **WHEN** a user gives `--memory 4`
- **THEN** the exit code is 3
- **AND** standard error includes "4 has no unit; write one of MB or GB right after the number, such
  as 4GB"

#### Scenario: A unit in powers of 1024

- **WHEN** a user gives `--memory 4GiB`
- **THEN** the exit code is 3
- **AND** standard error says that `GiB` is not a unit seizurecheck reads here and names `MB` and
  `GB`

#### Scenario: A comma between the thousands

- **WHEN** a user gives `--memory 4,000MB`
- **THEN** the exit code is 3
- **AND** standard error asks for a number without commas and does not suggest 4.000MB

### Requirement: An identifier names one edition

The identifier of a rule set SHALL name the document, or its publisher where seizurecheck checks one
document of that publisher, the rule where the document holds several, and the edition whose text
the rule set follows. From version 1.0.0 on it SHALL NOT move to another edition. The short name
SHALL hold the edition too. See ADR 0731
(`docs/adr/0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md`).

#### Scenario: The identifiers

- **WHEN** a user runs `seizurecheck --help`
- **THEN** the rule sets have the identifiers `wcag-2-2-sc-2-3-1`, `trace-2024`,
  `iso-9241-391-2016`, `itu-r-bt1702-3`, `ofcom-2017` and `nhk-jba-2020`, each with its edition
  beside it

### Requirement: The self-test

When `--self-test` is its only argument, the command SHALL check the reference clips built into the
program, each under every rule set its source gives a verdict for, with the same program, decoder,
analysis and report as a file the user names. It SHALL use no network and write no report. See
ADR 0551.

#### Scenario: Without a network

- **WHEN** a user runs `seizurecheck --self-test` on a computer without a network
- **THEN** every case gives the expected verdict
- **AND** the working directory holds no new file

### Requirement: The result of the self-test

The self-test SHALL print to standard output how many of the cases gave the expected verdict, a case
being one clip under one rule set, and below it each case that gave another verdict and each clip
without one. It SHALL exit with code 0 when every case matches and with code 1 when one does not.

#### Scenario: Every case matches

- **WHEN** a user runs `seizurecheck --self-test` and every case gives the expected verdict
- **THEN** standard output is `Self-test: 72 of 72 cases gave the expected verdict.` followed by a
  line feed
- **AND** standard error is empty
- **AND** the exit code is 0

#### Scenario: A case gives another verdict

- **WHEN** a clip that passes a rule set in its source fails it
- **THEN** standard output names the clip, the rule set, the expected verdict and the verdict it got
- **AND** says that this copy does not give the reference verdicts on this machine
- **AND** the exit code is 1

### Requirement: The self-test takes no other argument

When `--self-test` comes with any other argument, the command SHALL check nothing, print nothing to
standard output, say on standard error that `--self-test` takes no other argument, and exit with
code 3.

#### Scenario: The self-test comes with a file

- **WHEN** a user runs `seizurecheck --self-test video.mp4`
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error says that `--self-test` takes no other argument

### Requirement: A self-test that could not finish

The self-test SHALL exit with code 3 when it has no directory for its clips, or when a clip could not
be written or checked to the end and no other case gave a wrong answer. It SHALL say why. A clip
that the program refuses SHALL count as a wrong answer, with exit code 1.

#### Scenario: No place for temporary files

- **WHEN** the directory for temporary files takes no file
- **THEN** standard error says that the self-test could not run, and why
- **AND** the exit code is 3

#### Scenario: Too little memory

- **WHEN** the check of a clip ends with exit code 3
- **THEN** standard output names the clip and gives the reason of that check
- **AND** the exit code is 3 when every other case gave the expected verdict

#### Scenario: A wrong verdict before a clip that could not be checked

- **WHEN** one clip gives another verdict and a later clip can't be written
- **THEN** standard output names both
- **AND** the exit code is 1

### Requirement: The cases of the self-test

Every rule set the command offers SHALL have a case that passes and one that fails. Each expected
verdict SHALL be the one that the Trace Center's list or seizurecheck's pattern set gives, and each
clip SHALL show the video that its source defines.

#### Scenario: A clip shows another picture than its source

- **WHEN** a frame of a clip in the repository differs from the rendered video of its source by more
  than the rounding of its colours
- **THEN** the tests fail and name the clip and the frame

### Requirement: A picture size that changes partway

The command SHALL analyse a video whose picture size changes at the size of its largest picture that the
analysis reads. When a larger picture than the first comes, it SHALL look for the largest one and then start
the analysis again. Each verdict SHALL list the interpretation `pictures-of-another-size-enlarged` with the
number of enlarged frames, their time and the size.

#### Scenario: A flash that spans the change

- **WHEN** the whole picture changes between black and grey seven times in 0.7 s, and the picture size
  changes after the third time, in either direction
- **THEN** every rule set gives a fail
- **AND** each lists four enlarged frames and the size of 96 by 72 pixels

#### Scenario: A picture that grows twice

- **WHEN** a video goes from 64 by 48 to 96 by 72 and then to 128 by 96 pixels, four frames each
- **THEN** each rule set lists eight enlarged frames and the size of 128 by 96 pixels

#### Scenario: Fine stripes before a larger picture whose pixels are not square

- **WHEN** a second of columns one pixel wide, in 480 by 270 square pixels, comes before a second of grey
  pictures of 640 by 540 pixels of 3:2
- **THEN** ITU-R BT.1702-3 gives a fail for the pattern, as for the columns on their own

#### Scenario: A larger picture after the time range

- **WHEN** the range ends in the pictures of 96 by 72 pixels, and larger ones follow after its margin
- **THEN** the video is analysed at 96 by 72 pixels

### Requirement: A picture shape that changes partway

The command SHALL analyse a video whose picture changes its shape in frames of the shape of the screen. The
rule sets with a window SHALL get each picture with black beside it, or stretched with `--shown-at`, and the others
SHALL get it stretched, each
group in a reading of its own that its verdicts name in an interpretation. When either reading gives no
verdict, there SHALL be none for any rule set. A file of one shape SHALL be read once. The record is ADR 0613.

#### Scenario: A flash that spans the change of the shape

- **WHEN** the whole picture changes between black and grey seven times in 0.7 s, and goes from 64 by 48 to 96 by
  64 pixels after the third time
- **THEN** every rule set gives a fail
- **AND** WCAG and Trace list `pictures-of-several-shapes-fitted-into-the-screen`, and the others
  `pictures-of-several-shapes-stretched`

#### Scenario: A flash in a portrait part

- **WHEN** a block, a small block or the top 30 % of a portrait picture flashes for two seconds, and black
  landscape pictures come before or after it
- **THEN** each rule set gives the verdict it gives for the portrait part on its own

#### Scenario: A flash at the area limit in a portrait part

- **WHEN** 7,663 or 7,665 pixels of a picture of 360 by 640 pixels flash for two seconds, where a quarter of the
  10 degree field is 7,663.75 pixels, and black landscape pictures come before or after it
- **THEN** WCAG 2.3.1 gives a pass for the first and a fail for the second, as for the portrait part on its own

#### Scenario: Another reason to refuse the file

- **WHEN** something that frames of another size do not settle comes with the change of the shape, such as a
  picture header that states pixels that are not square
- **THEN** there is no verdict for any rule set, the message names that reason, and no report is written

#### Scenario: A screen given by its diagonal

- **WHEN** a user checks a video whose shape changes with `--screen 27in`
- **THEN** there is no verdict, and the message asks for the width and height of the screen

#### Scenario: A near screen

- **WHEN** a user checks a video whose shape changes with `--screen 480x270mm --distance 600mm`, where stripes
  stretched to the frame can get wider than the pattern rules count
- **THEN** there is no verdict, and the message says so
- **AND** WCAG and Trace alone give one

#### Scenario: A size on a web page

- **WHEN** a user checks a video whose shape changes with `--shown-at 1920x1080px`
- **THEN** every rule set gets each picture stretched to that shape

#### Scenario: Frames that need too much memory

- **WHEN** the frames of the shape of the screen need more memory than the analysis may take
- **THEN** there is no verdict, and the message says how much they need

#### Scenario: Frames larger than any picture

- **WHEN** the frames of that shape would have more than 268,435,455 pixels
- **THEN** there is no verdict, and the message says so

### Requirement: Colours that change partway

The command SHALL analyse a video whose colour description changes once in each of its descriptions. A
failure, a warning or a count SHALL be reported from a run only where it reaches a part stored in the
description of that run. A rule set SHALL fail when one run fails it. When a run gives no verdict, there SHALL
be none for any rule set. An interpretation SHALL say that the colours change, where, and in which descriptions
the video was measured. The record is ADR 0614.

#### Scenario: A flash across the change

- **WHEN** a part in BT.601 and a part in BT.709 each pass, and a flash that spans the change has too many
  transitions in a second
- **THEN** every rule set gives a fail

#### Scenario: A part that passes on its own

- **WHEN** a part flashes in a red that is saturated only when it is converted to the description of the other
  part, and a still picture of more than a second lies between it and the change
- **THEN** each rule set gives the verdict it gives for the part on its own

#### Scenario: Gentle flashing across the change

- **WHEN** gentle flashing that starts more than a second before the change goes on past the limit of NHK/JBA
  after it
- **THEN** the failure is reported from the runs of both parts

#### Scenario: From SDR to PQ

- **WHEN** a video goes from SDR to PQ
- **THEN** there is no verdict, and the message says that the transfer function changes

### Requirement: A reason names the option for memory, rule sets and the time range

The command SHALL print its own name before each reason for no verdict. It SHALL name `--memory` for a memory limit
that is too low, `--rule-set` where fewer rule sets need less memory, and `--from and --to` where the two make no range
or the file can't place a timecode or a frame number.

#### Scenario: Too little memory in the command

- **WHEN** a user runs `seizurecheck --memory 1MB` on a video
- **THEN** standard error starts with `seizurecheck: ` and says that `--memory` allows 0.0 GB

#### Scenario: A reversed time range in the command

- **WHEN** a user runs `seizurecheck --from 3 --to 2.9` on a video
- **THEN** standard error says "seizurecheck: --from and --to: the time range ends before it starts"

### Requirement: A range of distances is written from the nearest to the farthest

`--distance` SHALL take a range as `<nearest>..<farthest>`, each end with its own unit. A range with
one end missing, with a value that `--distance` refuses alone, with equal ends or with the farthest
distance first SHALL end the run with exit code 3 and a message that says what is wrong and gives
an example. Refer to ADR 0590.

#### Scenario: A range that starts at the farther distance

- **WHEN** a user states the distance as `1.5m..50cm`
- **THEN** the exit code is 3 and the message includes "1.5m..50cm starts at the farther distance;
  write the nearest first, such as 50cm..1.5m"

#### Scenario: A range with one unit

- **WHEN** a user states the distance as `50..150cm`
- **THEN** the exit code is 3 and the message includes "50 has no unit"

### Requirement: The summary says how close a pass came to the area limit

Where a rule set passes and gives a largest flash area, the summary SHALL give it in a row of the
rule set, with its time, its share of the frame and the area limit. The row SHALL give its frame
with the timecode, or its place in a later pass of a looping image, where the row of a failure gives
them. Where a rule set fails, the summary SHALL leave it to the reports.

#### Scenario: A box just under a quarter of the frame

- **WHEN** a white box over 23.61% of the frame flashes on black at 12 frames per second and
  `--rule-set itu-r-bt1702-3` checks it
- **THEN** the row of ITU-R BT.1702-3 says "pass" and gives "0:00.58  largest luminance flash area:
  23.6% of the frame (limit 25%)"

#### Scenario: A still video

- **WHEN** a video that never changes is checked
- **THEN** the summary has no row about a flash area

### Requirement: The summary names a large flash within the area limit

The summary SHALL give a warning of a large flash within the area limit with its area and its solid
angle, each with its limit. It SHALL NOT repeat the same area as the largest flash area of the pass.

#### Scenario: A box over a tenth of the frame

- **WHEN** 10.42% of the frame flash and no screen is stated
- **THEN** the row of ITU-R BT.1702-3 says "warning: large flash within the area limit, on 10.4% of
  the frame (limit 25%), 0.021 sr of the view (over 0.006); changes no verdict"

### Requirement: A disk without room for the pictures of the report

When a picture for the HTML report or a report can't be written while pictures wait on the disk,
the command SHALL give their room back and write the report again. When they need more memory than
`--memory` or the system leaves and no folder takes the HTML report with them, that report SHALL have
no still frames, and standard error SHALL say so. An HTML report nobody asked for SHALL never take
the room of the JSON report. Why: `docs/adr/0605-the-pictures-of-the-report-leave-a-full-disk.md`.

#### Scenario: Room for the reports alone

- **WHEN** a video with failures is checked with `--html` and `--json`, or with `--json` alone, on a
  disk that has room for both reports but not for the pictures beside them
- **THEN** the exit code is the verdict's
- **AND** both reports are the same as on a disk with room

#### Scenario: No room for the HTML report

- **WHEN** a video with failures is checked with `--json` alone on a disk that has room for the JSON
  report but not for the HTML report, and the temporary directory takes no file
- **THEN** the exit code is the verdict's and the JSON report is written
- **AND** the summary's value labelled "Report" says that the HTML report was not written

#### Scenario: Neither room nor memory

- **WHEN** the pictures find no room on the disk and need more memory than the check may take
- **THEN** the HTML report is written without still frames, and the verdict stays
- **AND** a warning on standard error says that the report has none

### Requirement: A summary without room beside the HTML report

When the summary goes to a regular file whose disk has no room for all of it, and the run placed an HTML
report it was not asked for, the command SHALL remove that report and write the rest of the summary. The
last value labelled "Report" SHALL say that the report was removed. The command SHALL NOT change or
remove what the file already holds. Why:
`docs/adr/0606-the-report-nobody-asked-for-leaves-the-summary-its-room.md`.

#### Scenario: The HTML report takes the last room

- **WHEN** a user runs `seizurecheck video.mp4 >> log.txt` on a disk that has room for the HTML report
  and only for the first line of the summary, and no failure of the video has balanced transitions
- **THEN** the exit code is the verdict's, and there is no HTML report
- **AND** `log.txt` holds what it held before and one whole summary, whose value labelled "Report" says
  that the report was removed again, as its disk has no room for it and the summary

#### Scenario: The path of the HTML report is already written

- **WHEN** the disk has room for all of the summary but its last line
- **THEN** the rest of the summary follows, and after it a second value labelled "Report" that says that
  the report was removed again
- **AND** a warning on standard error says so too

#### Scenario: An HTML report that was asked for

- **WHEN** a user runs `seizurecheck --html report.html video.mp4 > summary.txt` on such a disk
- **THEN** the exit code is 3, and the run leaves no report

### Requirement: ProRes decodes on several threads only with memory to spare

The command SHALL decode a ProRes file on one thread when its memory is less than the estimate for flashing
video, at twice the frame rate for interlaced video, and the pictures of several decoder threads. It SHALL
also do so when these pictures would keep it from a faster way that holds more frames. They SHALL NOT
change a memory refusal or the warning at the start. The warning about two close frames counts them. Why:
`docs/adr/0603-prores-decodes-on-several-threads-when-their-pictures-fit.md`.

#### Scenario: One byte less than the pictures need

- **WHEN** the memory is one byte less than that estimate and the pictures together
- **THEN** the file decodes on one thread, and the analysis starts with no warning

#### Scenario: Exactly what the pictures need

- **WHEN** the memory equals that estimate and the pictures together, and is too little for a faster way
  that holds more frames
- **THEN** the file decodes on several threads

#### Scenario: The pictures would leave too little for keeping more frames

- **WHEN** the memory lets the command keep more frames at once to go faster, but not with the pictures of
  several decoder threads on top
- **THEN** it keeps more frames, and the file decodes on one thread

#### Scenario: Two close frames in a file that decodes on several threads

- **WHEN** the memory holds the estimate for flashing video and the pictures of the decoder threads
  together, and the estimate for two close frames only without them
- **AND** it is too little for a faster way that holds more frames
- **AND** the file has two frames that close
- **THEN** the file decodes on several threads, and standard error warns when the first of the two is read

### Requirement: Counts of the shared pattern scan

With `--count-shared-pattern-scans`, which the help SHALL leave out, the command SHALL write one line
to standard error after a verdict. It SHALL count the pattern scans that serve two rule sets at once
and read part of the lines first, knew of unchanged lines, left such lines out, and compared the lines
of both rule sets, each among the ones before. Reports and exit codes SHALL stay the same. Why:
`docs/adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md`.

#### Scenario: A run on one thread

- **WHEN** a video is checked with `--threads 1 --count-shared-pattern-scans --json -`
- **THEN** standard error says "shared pattern scan: part of the lines first 0, unchanged lines
  known 0, left out 0, lines of two rule sets compared 0"
- **AND** the report and the exit code are the same as without the option

#### Scenario: A regular pattern at the area limit on four threads

- **WHEN** all six rule sets check a progressive 8-bit SDR video with a little colour, of 120 frames of
  320 by 180 pixels at 24 frames a second, with
  `--threads 4 --memory 1GB --count-shared-pattern-scans --json -`
- **AND** light and dark bars change places over a quarter of the frame, on a ground that stands still
- **AND** two columns hold the same bars, too thin for a pattern
- **AND** a patch that never changes has two bright halves that only NHK/JBA tells apart
- **THEN** each of the four counts is above 0
- **AND** the report is the same as on one thread

### Requirement: AVC-Intra without parameter sets is listed

When FFmpeg decodes the first picture of an H.264 stream with a sequence parameter set it made up, each
verdict SHALL list that as the interpretation `avc-intra-without-parameter-sets`, which says that players
that use FFmpeg show the full range and that seizurecheck measured the narrow range. Why:
`docs/adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md`.

#### Scenario: A stream without parameter sets

- **WHEN** a user checks an AVC-Intra file whose stream carries no parameter sets
- **THEN** every verdict lists `avc-intra-without-parameter-sets`, and `colour-without-a-tag` for the
  colour properties the container does not state

#### Scenario: A stream with parameter sets of its own

- **WHEN** a user checks an AVC-Intra file whose stream brings its own sets before its first slice
- **THEN** no verdict lists `avc-intra-without-parameter-sets`

### Requirement: The full range of AVC-Intra is listed as not followed

When the decoder does not follow the full range that an AVC-Intra stream states in its own set, each
verdict SHALL list that as the interpretation `avc-intra-full-range-not-followed`, and
`colour-without-a-tag` SHALL not name the range. Why:
`docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.

#### Scenario: AVC-Intra that states the full range

- **WHEN** a user checks an AVC-Intra file whose own set states the full range and no other colours
- **THEN** every verdict lists `avc-intra-full-range-not-followed`, and `colour-without-a-tag` for the
  primaries, the transfer function and the matrix alone

### Requirement: Count of the frames read from memory

With `--count-frames-read-from-memory`, which the help SHALL leave out, the command SHALL write one
line to standard error after a verdict. It SHALL count the frames that the detailed pattern reading
took from the latest frames in memory, each time it read one. Reports and exit codes
SHALL stay the same. Why:
`docs/adr/0501-a-check-runs-the-command-on-more-threads-than-the-runner-has.md`.

#### Scenario: One thread

- **WHEN** a video is checked with `--threads 1 --count-frames-read-from-memory --json -`
- **THEN** standard error says "frames read from memory: 0"
- **AND** the report and the exit code are the same as without the option

#### Scenario: A pattern that moves again after a long rest, on twelve threads

- **WHEN** an SDR video of 873 frames of 960 by 90 pixels at 25 frames a second is checked with
  `--threads 12 --memory 4GB --count-frames-read-from-memory --json -`, under one rule set with a
  pattern rule or under all six
- **AND** stripes in it move, rest for 420 frames and move again, after an earlier pattern that
  needs the detailed reading
- **THEN** the count is above 0
- **AND** the report is the same as on one thread

#### Scenario: Short patterns in colour, on twelve threads

- **WHEN** an SDR video in colour of 460 frames of 960 by 90 pixels at 25 frames a second is checked with
  `--threads 12 --memory 4GB --count-frames-read-from-memory --json -` under all six rule sets
- **AND** it has patterns of 45 frames, the last one starting 100 frames before the end
- **THEN** the count is above 0
- **AND** the report is the same as on one thread

### Requirement: A warning when two close frames may not fit

When two frames in a row come so close that ISO 9241-391 can merge their flashes, that rule set stops
reading the count of another one. If video that flashes over the whole frame may then need more memory
than there is, standard error SHALL say so once, with the estimate and the memory there is, unless the
analysis started with a warning. The analysis SHALL go on. Why:
`docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md`.

#### Scenario: One frame shown for 1/65 second or less

- **WHEN** a user runs `seizurecheck --no-html --memory 520MB` on a video of 640 by 360 pixels in which
  one frame is shown for 0.015 seconds and every other for 0.05
- **THEN** standard error warns with about 0.6 GB and the 0.5 GB that `--memory` allows
- **AND** standard output and the exit code are those of the run with `--memory 1GB`

#### Scenario: One frame shown for a little more than 1/65 second

- **WHEN** a user runs the same command on that video with the short frame shown for 0.0155 seconds
- **THEN** standard error is empty

#### Scenario: The analysis started with a warning

- **WHEN** a user runs `seizurecheck --no-html --memory 450MB` on the video of the first scenario
- **THEN** standard error holds the warning of the start and no other

#### Scenario: The shape of the picture changes

- **WHEN** the run starts again because the shape of the picture changes, and the frames keep their size
- **THEN** a warning that it gave before does not come again

#### Scenario: No rule set that read the count of another one

- **WHEN** a user runs the command of the first scenario without ISO 9241-391
- **THEN** standard error is empty

### Requirement: No decoded picture far too large for the memory

The command SHALL limit the pixels of the first picture of a stream that can be the video to twice those whose
estimate fits in the memory the analysis may take, and to no less than 4096 by 2048, and those of any other video
stream, cover art included, to four times that. A picture with more SHALL end the run as an analysis without the
memory it needs does. The memory SHALL change no result otherwise. Why:
`docs/adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md`.

#### Scenario: Too little memory for one decoded picture

- **WHEN** a user runs `seizurecheck --memory 1GB` on a GIF whose screen is 8000 by 8000 pixels
- **THEN** the exit code is 3
- **AND** the program never holds the memory of one of its pictures
- **AND** standard error gives the picture size, the memory the analysis needs and the 1.0 GB that `--memory`
  allows

#### Scenario: A later picture is far too large for the memory

- **WHEN** a video starts with pictures that fit and goes on with pictures of more than the limit
- **THEN** the exit code is 3
- **AND** standard error names the size of the larger pictures and the memory the analysis needs

#### Scenario: Two video streams and little memory

- **GIVEN** a file whose first video stream has large pictures that flash and whose second has small calm ones, both
  marked as the default
- **WHEN** a user runs the command once with much memory and once with too little for the first stream
- **THEN** the first run fails the file, and the second ends with exit code 3

#### Scenario: A time range ends before the pictures that are far too large

- **WHEN** a user checks a time range that ends shortly before the first picture of more than the limit
- **THEN** the run gives the report it gives with much memory, or ends with exit code 3

#### Scenario: Cover art far too large for the memory

- **WHEN** a user runs `seizurecheck --memory 1GB` on a video whose cover art has 8000 by 8000 pixels
- **THEN** the exit code is 3
- **AND** standard error gives the size of the cover art and a value for `--memory` that allows it
