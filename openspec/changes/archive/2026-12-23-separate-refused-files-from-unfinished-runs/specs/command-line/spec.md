# Spec Delta

## ADDED Requirements

### Requirement: No complete report without a verdict

When a run that checks a file exits with code 2 or 3, standard output SHALL NOT hold a complete JSON
report or a complete summary. It SHALL be empty, except when writing to it failed partway: then it
MAY hold the start of what was being written. A JSON report ends with a line feed. Without that last
byte it is not complete, although a parser can read it.

#### Scenario: The disk fills up during the JSON report

- **WHEN** a user runs `seizurecheck --json - video.mp4 > report.json`, and the disk takes only the
  first part of the report
- **THEN** the exit code is 3 and standard error says that standard output cannot be written
- **AND** `report.json` does not hold a complete report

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

## MODIFIED Requirements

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
`--standard` takes, its short name, its name and its edition, taken from the rule sets
themselves, and SHALL name the FFmpeg version built into the program and its licence. When
either comes with any other argument, the command SHALL check no file and exit with code 3.

#### Scenario: Short help option

- **WHEN** a user runs `seizurecheck -h`
- **THEN** the output and exit code match `seizurecheck --help`

#### Scenario: Help is requested

- **WHEN** a user runs `seizurecheck --help`
- **THEN** standard output lists `wcag-2-3-1` first and `nhk-jba-2020` last, `itu-r-bt1702-3`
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

### Requirement: A stated viewing condition

The command SHALL take a stated viewing condition as `--screen <size>` together with
`--distance <length>`. A size SHALL be a diagonal, one number, or the picture's width and height,
two numbers joined by `x`; a length SHALL be one number. Under "Screen" the summary SHALL give the
stated condition, or what a rule set with a window or a pattern rule assumed and an example of
both options. Refer to ADRs 0021, 0070, 0339 and 0369.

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
is read, with a message that lists the identifiers the command offers.

#### Scenario: An unknown identifier

- **WHEN** a user runs `seizurecheck --standard wcag-2-2 video.mp4`
- **THEN** the exit code is 3
- **AND** standard error lists the six identifiers the command offers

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

- **WHEN** a user gives `--standard` an identifier that holds control characters, or an option
  of that name
- **THEN** the exit code is 3
- **AND** standard error quotes the argument with each control character shown as its escape
- **AND** a refusal of clap, which spans several lines, is printed on one line with the line
  feeds within it shown as `\n`

#### Scenario: A quoted FFmpeg message with control characters

- **WHEN** a run ends without a verdict for a reason that holds control characters
- **THEN** standard error shows each of them as its escape and the rest of the reason as it is

### Requirement: No analysis without the memory it needs

Before the analysis starts, the command SHALL estimate the memory the analysis needs in one pass
from the picture size, the selected rule sets and the stated frame rate. When the frames' estimate
exceeds the memory the analysis may take, the run SHALL end with exit code 3 before the analysis
starts and say on standard error the picture size, the memory needed, the memory there is and what
the user can do. Why:
`docs/adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md`.

#### Scenario: A picture too large for the memory allowed

- **WHEN** a user runs `seizurecheck --memory-mb 1000` on a GIF whose screen is 8000 by 8000
  pixels
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error names the file, the picture size of 8000 by 8000 pixels, the memory the
  analysis needs, the 1.0 GB that `--memory-mb` allows and `--standard`, and says there is no
  verdict

#### Scenario: An analysis that needs exactly the memory allowed

- **WHEN** the estimate equals the memory the analysis may take
- **THEN** the analysis starts

#### Scenario: An analysis that needs one byte more than allowed

- **WHEN** the estimate is one byte more than the memory the analysis may take
- **THEN** the run ends with exit code 3 before the analysis starts

#### Scenario: A small video within the memory allowed

- **WHEN** a user runs `seizurecheck --memory-mb 1000` on a video of 640 by 360 pixels at 20 frames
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

- **WHEN** a user runs `seizurecheck --memory-mb 650` on a raw DV file of DV25 PAL, on an AVI file
  of the same pictures, and on a raw DV file of DV25 NTSC
- **THEN** standard error warns with about 0.7 GB and about 0.8 GB for both PAL files and about
  0.6 GB and about 0.8 GB for the NTSC file, and each analysis starts

### Requirement: A memory allowance is a whole number of megabytes

`--memory-mb` SHALL take a whole number of megabytes of 1,000,000 bytes from 1 to the most whose bytes fit in
64 bits, and SHALL end the run with exit code 3 for any other value.

#### Scenario: The least and the most megabytes there are

- **WHEN** a user runs `seizurecheck --memory-mb 1` on a flashing video of 640 by 360 pixels
- **THEN** the exit code is 3
- **AND** standard error says that `--memory-mb` allows 0.0 GB
- **WHEN** a user runs `seizurecheck --memory-mb 18446744073709` on the same video
- **THEN** the exit code is 1

#### Scenario: A memory allowance outside 1 to 18446744073709 megabytes

- **WHEN** a user gives `--memory-mb` the value 0, 1.5, 2GB or 18446744073710
- **THEN** the exit code is 3
- **AND** standard error says that the value is not a whole number of megabytes from 1 to
  18446744073709

### Requirement: No HTML report on request

`--no-html` SHALL write no HTML report, and the summary's value labelled "Report" SHALL say so.
Given with `--html`, it SHALL end the run with exit code 3.

#### Scenario: No HTML report

- **WHEN** a user runs `seizurecheck --no-html video.mp4`
- **THEN** no HTML report is written, and the summary's value labelled "Report" starts with "not
  written, as --no-html asked"
- **AND** `seizurecheck --no-html --html report.html video.mp4` ends with exit code 3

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

- **WHEN** a user runs `seizurecheck --standard wcag-2-3-1 --shown-at 300x200px` on a 300 by 200
  animation whose 150 by 120 patch flashes
- **THEN** WCAG passes
- **AND** with a 200 by 150 patch WCAG fails

#### Scenario: The summary names the size

- **WHEN** a user runs `seizurecheck --standard itu-r-bt1702-3 --shown-at 300x200px video.mp4`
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

- **WHEN** standard output goes to a file on a disk with no space left
- **THEN** the exit code is 3, standard error says that standard output cannot be written, and the
  run leaves no report
