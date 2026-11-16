## ADDED Requirements

### Requirement: The same outcome in every run

The decoder SHALL decode on one thread, and SHALL give the same file the same frames, and a
refused file the same error naming the same frame and byte, in every run and on any number of
processors. Why: `docs/adr/0200-the-decoder-runs-on-one-thread.md`.

#### Scenario: Every fixture

- **WHEN** every decoder fixture is decoded five times
- **THEN** each gives the same frames and the same error, or none, every time

#### Scenario: Damage FFmpeg only logs

- **WHEN** the FFV1 fixture whose third frame has a wrong slice checksum is decoded twenty times
- **THEN** each decoding gives two frames and ends with an error at frame 3

### Requirement: A Theora header among the packets

The decoder SHALL end with an error that it does not read the video when a Theora stream has a
header among the packets of its frames. Why: `docs/adr/0200-the-decoder-runs-on-one-thread.md`.

#### Scenario: Two chained Theora streams

- **WHEN** an Ogg file holds two Theora streams one after the other
- **THEN** decoding ends with an error that it does not read the video, at the first header of
  the second stream
