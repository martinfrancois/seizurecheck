## ADDED Requirements

### Requirement: Animated PNG delays at their stored fraction

The decoder SHALL give the frames of an APNG file the times its delays state, as FFmpeg takes
each delay, in a time base that holds every delay exactly. It SHALL end decoding with an error
when FFmpeg's rounded time for a frame is not the one the stated delays round to. This is settled
in `docs/adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md`.

#### Scenario: Delays of 1/30 s

- **WHEN** an APNG file of 31 frames with a delay of 1/30 s each is decoded once
- **THEN** the frames are in a time base of 1/30 s at 0, 1 ... 30 ticks, and the last ends at 31

#### Scenario: Delays FFmpeg reads exactly

- **WHEN** an APNG file of three frames with a delay of 1/10 s each is decoded
- **THEN** the frames keep FFmpeg's time base of 1/100,000 s

#### Scenario: A zero delay

- **WHEN** a frame states a delay of 0 s
- **THEN** it lasts 1/15 s, as FFmpeg reads it

#### Scenario: Delays of 1/46,337 s and 1/46,327 s

- **WHEN** the frames state delays of 1/46,337 s and 1/46,327 s, whose least common multiple is
  just below 2^31
- **THEN** they get the exact times in a time base of 1/2,146,654,199 s

### Requirement: Animated PNG delays no 32-bit time base holds

When no time base that fits 32 bits holds every delay of an APNG file, the decoder SHALL keep
FFmpeg's times and count the frames whose delay FFmpeg rounded.

#### Scenario: Delays of 1/65,521 s and 1/65,519 s

- **WHEN** the frames state delays of 1/65,521 s and 1/65,519 s
- **THEN** they keep FFmpeg's rounded times, and 2 rounded delays are counted
