## MODIFIED Requirements

### Requirement: The same outcome in every run

The decoder SHALL decode on one thread by default, and MAY use opt-in frame threads for H.264,
HEVC, VP9 and AV1 when the caller falls back to one thread on any error. In either case it SHALL
give the same file the same frames, and a refused file the same error naming the same frame and
byte, in every run and on any number of processors. Why:
`docs/adr/0200-the-decoder-runs-on-one-thread.md`, narrowed by
`docs/adr/0395-frame-threaded-decoding-with-single-thread-fallback.md`.

#### Scenario: Every fixture

- **WHEN** every decoder fixture is decoded five times
- **THEN** each gives the same frames and the same error, or none, every time

#### Scenario: Damage FFmpeg only logs

- **WHEN** the FFV1 fixture whose third frame has a wrong slice checksum is decoded twenty times
- **THEN** each decoding gives two frames and ends with an error at frame 3

#### Scenario: Frame-threaded decoding of undamaged H.264, HEVC, VP9 or AV1

- **WHEN** an undamaged H.264, HEVC, VP9 or AV1 file is decoded with `decode_threads > 1`
- **THEN** it yields the exact same frames, timestamps and notes as on one thread
