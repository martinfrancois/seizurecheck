# Spec Delta

## ADDED Requirements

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
- **THEN** the exit code is 2, standard error says that standard output cannot be written, and the
  run leaves no report

## MODIFIED Requirements

### Requirement: No verdict for a file not analysed in full

When the command could not analyse every frame of the file, or of the time range the user gave and
its margins, or could not finish what the user asked for, it SHALL exit with code 2, print nothing
to standard output, write no report, and say on standard error what was wrong and that there is no
verdict. Among these cases are a file damaged at any frame, one with fewer than two frames, an
output that cannot be written, unless its reader stopped early (ADR 0520), and an internal error.

#### Scenario: A missing file

- **WHEN** a user runs `seizurecheck missing.mp4` and the file does not exist
- **THEN** the exit code is 2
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
- **THEN** the exit code is 2
- **AND** standard output is empty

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
