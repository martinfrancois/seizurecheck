## ADDED Requirements

### Requirement: FLV tag bounds agree with the file

The decoder SHALL refuse an FLV file whose tag header, payload or following previous-tag
size exceeds the file, or whose previous-tag size disagrees with its tag length. The
initial previous-tag size SHALL be zero. A matching metadata file size SHALL NOT exempt
a file from these checks. Why: `docs/adr/0251-flv-tags-must-fit-and-agree-with-their-backward-sizes.md`.

#### Scenario: Same-length overwrite of the final GStreamer tag

- **WHEN** the final tag tail of the three-frame GStreamer fixture is replaced by the literal bytes of issue 250 without changing file length
- **THEN** the decoder yields two frames and ends with a damage error identifying the tag at byte 3225 as extending beyond the file
- **AND** the CLI exits 2 and creates no JSON report at a fresh output path

#### Scenario: Same-length overwrite of the final FFmpeg tag

- **WHEN** the final frame tag tail of the three-frame FFmpeg fixture is overwritten with the same literal bytes repeated to its length
- **THEN** the decoder yields two frames and ends with a damage error identifying the tag at byte 1341 as extending beyond the file
- **AND** the CLI exits 2 and creates no JSON report at a fresh output path

#### Scenario: Both intact writers

- **WHEN** the intact GStreamer and FFmpeg fixtures are decoded
- **THEN** each yields all three frames with no damage error and no unstated-length note

#### Scenario: The genuinely shortened GStreamer file

- **WHEN** the GStreamer fixture is cut before its third frame tag
- **THEN** it remains refused with the opening metadata error

#### Scenario: Coherent framing without a stated length

- **WHEN** an intact FLV written to a pipe has coherent tag framing but no stated total size
- **THEN** it decodes with the unstated-length note
