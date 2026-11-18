## ADDED Requirements

### Requirement: A complete file whose opening FFmpeg logs an error for

The decoder SHALL set aside FFmpeg's error "AMF_DATA_TYPE_STRING parsing failed" at the opening
of an FLV file only where it is the only message and the `onMetaData` tag reads whole, holds a
string value of 1,024 bytes or more and states the size the file has. Why:
`docs/adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md`.

#### Scenario: A file of `flvmux` written to a file

- **WHEN** an FLV file whose metadata holds a string of 2,236 spaces and states the size of the
  file is decoded
- **THEN** every frame is yielded, no error, and no note on its length

#### Scenario: The same file cut short

- **WHEN** that file cut where the tag of the third frame starts is decoded
- **THEN** decoding ends with a damage error that names FFmpeg's message

#### Scenario: A NUT file written without an index

- **WHEN** a NUT file written with `-write_index 0` is decoded
- **THEN** decoding ends with a damage error that names FFmpeg's message
