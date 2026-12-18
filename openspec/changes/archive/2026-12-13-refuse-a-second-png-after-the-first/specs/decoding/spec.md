## ADDED Requirements

### Requirement: A PNG file that holds a second PNG after the first

The decoder SHALL refuse a still PNG file read through FFmpeg's `png_pipe` reader when a second PNG starts after the first picture, naming the byte where it starts. This is an interpretation, settled in ADR 0412. Animated PNG files read through the `apng` reader SHALL NOT be refused for bytes after the first `IEND` chunk.

#### Scenario: A second PNG after the first

- **WHEN** `still-written-twice.png`, the still PNG fixture written twice into one file, is decoded
- **THEN** one frame is yielded and decoding ends with the reason "a second PNG starts at byte 134"

#### Scenario: A single PNG is unchanged

- **WHEN** `still.png`, a PNG file with one picture, is decoded
- **THEN** one frame is yielded and no error ends decoding

#### Scenario: An animated PNG is unchanged

- **WHEN** `apng-rgb-8.apng` is decoded once
- **THEN** every frame is yielded without an error refusing a second PNG
