# command-line Specification Delta

## ADDED Requirements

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
