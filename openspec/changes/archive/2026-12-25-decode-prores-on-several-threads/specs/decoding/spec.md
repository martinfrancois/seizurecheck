# Decoding

## MODIFIED Requirements

### Requirement: The same outcome in every run

The decoder SHALL decode on one thread by default, and MAY use opt-in frame threads for H.264,
HEVC, VP9, AV1 and ProRes when the caller falls back to one thread on any error. In either case it
SHALL give the same file the same frames, and a refused file the same error naming the same frame and
byte, in every run and on any number of processors. Why:
`docs/adr/0200-the-decoder-runs-on-one-thread.md`, narrowed by ADR 0395 and ADR 0603.

#### Scenario: Every fixture

- **WHEN** every decoder fixture is decoded five times
- **THEN** each gives the same frames and the same error, or none, every time

#### Scenario: Damage FFmpeg only logs

- **WHEN** the FFV1 fixture whose third frame has a wrong slice checksum is decoded twenty times
- **THEN** each decoding gives two frames and ends with an error at frame 3

#### Scenario: ProRes on several threads

- **WHEN** a ProRes file is checked with `--threads 1` and with `--threads 8`
- **THEN** both runs give the same report

#### Scenario: Damaged ProRes on several threads

- **WHEN** a ProRes file whose picture 200 is damaged is checked with `--threads 1` and with
  `--threads 8`
- **THEN** both runs refuse the file with the same message, which names frame 200
