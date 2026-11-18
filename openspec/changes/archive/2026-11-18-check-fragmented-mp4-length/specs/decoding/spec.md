## ADDED Requirements

### Requirement: The length of a fragmented MP4

For fragmented MP4 decoded to its end, the decoder SHALL note unstated length unless it
verifies the selected video stream's total length or frame count against an independent
statement for that stream.

#### Scenario: A fragmented MP4 stops at a fragment boundary

- **WHEN** a fragmented MP4 without a stated total duration ends after its first or second
  complete fragment
- **THEN** the decoder yields the 3 or 6 frames present and notes unstated length with no
  missing frame count

#### Scenario: A fragmented MP4 has a random access index

- **WHEN** a fragmented MP4 of 9 frames has a random access index and no stated total duration
- **THEN** the decoder yields all 9 frames and notes unstated length with no missing frame count

#### Scenario: A box extends to EOF

- **WHEN** the last media data box of a fragmented MP4 of 9 frames has size zero
- **THEN** the decoder yields all 9 frames and notes unstated length

#### Scenario: A fragmented MP4 states a movie-wide total duration

- **WHEN** a fragmented MP4 with a 440 ms Movie Extends Header is decoded whole or cut after
  the second complete fragment without editing the header
- **THEN** the decoder yields the 9 or 6 frames present and notes unstated length with no
  missing frame count

### Requirement: Box sizes of a fragmented MP4

Decoding SHALL end with a damage error when a top-level box exceeds the file or the Movie
Extends Box exceeds its Movie Box. A top-level box whose size is zero extends to EOF.

#### Scenario: A cut inside a fragment's audio

- **WHEN** a cut after the fragment's last video sample leaves its media data box short
- **THEN** decoding ends with a damage error

#### Scenario: A broken media data size

- **WHEN** the size of a middle media data box is enlarged past EOF or shrunk to its header and leaves
  bytes that do not form valid boxes
- **THEN** decoding ends with a damage error

#### Scenario: A box size is invalid during movie discovery

- **WHEN** a fragmented MP4 has a Movie Box that extends past EOF or a Movie Extends Box
  that exceeds its parent
- **THEN** decoding ends with a damage error that names the box with the broken size
