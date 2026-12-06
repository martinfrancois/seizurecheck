## MODIFIED Requirements

### Requirement: No verdict for a file not analysed in full

When the command could not analyse every frame of the file, or of the time range and its margins
when the user gave one, or could not finish what the user asked for, it SHALL exit with code 2,
print nothing to standard output, write no report, and say on standard error what was wrong and
that there is no verdict. Among these cases are a damaged file, also when earlier frames were
analysed, a file with fewer than two frames, an output that cannot be written, and an internal
error.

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
