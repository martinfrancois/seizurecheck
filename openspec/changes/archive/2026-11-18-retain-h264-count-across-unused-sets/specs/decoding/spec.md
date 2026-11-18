## ADDED Requirements

### Requirement: H.264 counts follow active frame-number properties

Receiving an H.264 parameter set SHALL NOT clear the preceding reference-frame number.
A slice whose resolved frame-number width or gaps flag differs from that of the preceding
count SHALL start a new count. IDR pictures, unreadable slice descriptions and the existing
zero/one restart allowance SHALL retain their handling. ADR 0265 records this reset policy.

#### Scenario: An unused PPS before a missing frame

- **WHEN** a valid unused PPS is inserted before the 3-to-5 gap of the generated H.264 fixture
- **THEN** decoding ends with damage identifying frame numbers 3 and 5
- **AND** no frames are returned after that error

#### Scenario: An unused PPS in a complete file

- **WHEN** the same unused PPS is inserted into the complete nine-frame control
- **THEN** every decoded frame and timestamp equals the original file's output

#### Scenario: Equivalent descriptions under different identifiers

- **WHEN** a PPS switches SPS identifiers without changing the active number width or gaps flag
- **THEN** a subsequent 2-to-4 gap is still detected

#### Scenario: A new width is selected by a slice

- **WHEN** a new eight-bit SPS/PPS arrives while slices still use four-bit numbers
- **THEN** the four-bit count continues
- **AND** selecting the eight-bit PPS starts a new count whose later gaps are still detected

#### Scenario: The active gaps flag changes

- **WHEN** a slice switches to or from a PPS that permits gaps
- **THEN** the count restarts at that slice
- **AND** subsequent gaps under a gaps-forbidden PPS are still detected

## MODIFIED Requirements

### Requirement: A frame number an H.264 stream skips

The decoder SHALL follow H.264 frame numbers with the decoding library's parameter sets. It
SHALL reject a non-IDR picture whose number is neither that of the last frame others depend on
nor its successor. Numbers 0 and 1 and sequences permitting gaps SHALL NOT be reported. A slice
without readable sets SHALL clear the count without reporting a gap. Active number-property
changes SHALL restart the count under ADR 0265.

#### Scenario: A frame missing from an MP4 file

- **WHEN** an MP4 file holds an H.264 stream of 9 frames that each depend on the one before, and
  the fifth was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 3 to 5

#### Scenario: A frame missing from a bare stream

- **WHEN** the same stream is decoded without a container
- **THEN** decoding ends with the same error

#### Scenario: A frame missing between frames nothing depends on

- **WHEN** a stream of 9 frames holds two frames nothing depends on after each frame that others
  depend on, and its third frame that others depend on was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3

#### Scenario: A stream that starts without an IDR picture

- **WHEN** an H.264 stream holds the last 5 frames of a longer stream and starts at a key frame
  that is no IDR picture
- **THEN** 5 frames are yielded and no error

#### Scenario: A frame missing from a stream that starts without an IDR picture

- **WHEN** that stream is decoded without its third packet
- **THEN** decoding ends with an error that says the stream goes from frame number 5 to 7

#### Scenario: Parameter sets that change in the middle of a file

- **WHEN** an FLV file of 10 frames states new parameter sets for its second half, with frame
  numbers of four bits where the first half has five
- **THEN** 10 frames are yielded and no error

#### Scenario: A frame missing after the parameter sets changed

- **WHEN** that file is written without the third frame of its second half
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3

### Requirement: H.264 picture parameter sets retain sequence descriptions

Each picture parameter set SHALL retain the readable sequence description resolved when parsed,
independently of later changes to that sequence number. A newly read picture set SHALL resolve
the current description. An unbound picture set SHALL NOT bind to a sequence that arrives later
unless the picture set is read again. ADR 0258 preserves the remaining validation policy; ADR 0265 governs count resets.

#### Scenario: An existing picture set retains four-bit frame numbers

- **WHEN** PPS 0 binds SPS 0 with four-bit frame numbers, then SPS 0 is replaced with an
  eight-bit description without repeating PPS 0
- **THEN** consecutive four-bit slice numbers 0, 1 and 2 are read without a gap
- **AND** a later slice numbered 4 reports a gap from 2 to 4

#### Scenario: A replacement picture set uses the new description

- **WHEN** PPS 0 is read again after that SPS replacement
- **THEN** eight-bit numbers 17, 18 and 19 are read without a gap
- **AND** a later slice numbered 21 reports a gap from 19 to 21

#### Scenario: Picture-set identifiers retain independent bindings

- **WHEN** PPS 0 retains four-bit SPS 0, PPS 1 binds six-bit SPS 1, and PPS 2 binds the
  replacement eight-bit SPS 0
- **THEN** each slice is read with its named PPS's retained description

#### Scenario: A different sequence identifier still resets the count

- **WHEN** a PPS switches between two SPS identifiers with different frame-number widths
- **THEN** the count restarts when a slice selects the new description
- **AND** a subsequent gap within the new count is still reported

#### Scenario: An initially unreadable sequence does not bind later

- **WHEN** a PPS is read without its sequence description and that sequence arrives later
- **THEN** slices naming that unbound PPS are passed over by the frame-number check
- **AND** reading the PPS again binds the now-readable sequence for subsequent gap checks

#### Scenario: An unreadable SPS replacement leaves an existing binding intact

- **WHEN** an existing PPS has a readable sequence and that SPS number is replaced by a
  description the reader cannot use
- **THEN** the existing PPS retains its readable description and still detects a subsequent gap
