## ADDED Requirements

### Requirement: Short frame delays of an animated image last 100 ms

The decoder SHALL give a frame of an animated image 100 ms where its delay is above 0 and under
11 ms in a GIF, an APNG or an animated WebP, or above 0 and at most 10 ms in an AVIF sequence, as
Chromium, Firefox and Safari all show it. Every later frame of the pass SHALL start later by what
the frames before it gained, and the decoder SHALL count these frames of the first pass. Why:
`docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

#### Scenario: Frames of 10 ms

- **WHEN** a GIF, an APNG, an animated WebP and an AVIF sequence of three frames of 10 ms each
  are decoded once
- **THEN** each yields frames at 0, 100 and 200 ms, and 3 lengthened delays are counted

#### Scenario: Frames of 20 ms and of 100 ms

- **WHEN** the same four formats with frames of 20 ms, and with frames of 100 ms, are decoded once
- **THEN** the frames keep the times the files state, and no lengthened delay is counted

#### Scenario: Delays just under and on the limit

- **WHEN** an APNG of 10.5 ms frames, an APNG and an animated WebP of 11 ms frames, and an AVIF
  sequence of 10.01 ms frames are decoded once
- **THEN** the frames of 10.5 ms last 100 ms, and the others keep the times the files state

#### Scenario: Frames of 1/10,000 s in an AVIF sequence

- **WHEN** an AVIF sequence of three frames of 1/10,000 s each is decoded
- **THEN** 53 frames are yielded at 0, 100 ... 5,200 ms, and 17 repeated passes are counted

### Requirement: A delay of 0 lasts 100 ms

The decoder SHALL give a frame of a GIF, an APNG or an animated WebP that states a delay of 0 the
100 ms browsers show, and SHALL count it with the lengthened delays. Why:
`docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

#### Scenario: Frames that state a delay of 0

- **WHEN** a GIF and an animated WebP of three frames that each state a delay of 0 are decoded
  once
- **THEN** each yields frames at 0, 100 and 200 ms, and 3 lengthened delays are counted

### Requirement: A loop takes at most 1,000 passes

The decoder SHALL end with an error that names the short frame delays and the loop tail where
the loop tail after the first pass of an animated image would take more than 1,000 passes. Why:
`docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

#### Scenario: A tail of 1,000 passes

- **WHEN** a GIF of three frames of 0.1 s each is decoded with a loop tail of 300 s
- **THEN** every frame is yielded and 1,000 repeated passes are counted

#### Scenario: A tail of more than 1,000 passes

- **WHEN** the same GIF is decoded with a loop tail of 301 s
- **THEN** the three frames of the first pass are yielded, then decoding ends with the error

## MODIFIED Requirements

### Requirement: Animated PNG delays at their stored fraction

The decoder SHALL give the frames of an APNG file the times its delays state, as FFmpeg takes
each delay, in a time base that holds every delay exactly, before a short delay is lengthened to
the 100 ms a browser shows. It SHALL end decoding with an error when FFmpeg's rounded time for a
frame is not the one the stated delays round to. This is settled in
`docs/adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md`.

#### Scenario: Delays of 1/30 s

- **WHEN** an APNG file of 31 frames with a delay of 1/30 s each is decoded once
- **THEN** the frames are in a time base of 1/30 s at 0, 1 ... 30 ticks, and the last ends at 31

#### Scenario: Delays FFmpeg reads exactly

- **WHEN** an APNG file of three frames with a delay of 1/10 s each is decoded
- **THEN** the frames keep FFmpeg's time base of 1/100,000 s

#### Scenario: A zero delay

- **WHEN** a frame states a delay of 0 s
- **THEN** it lasts 1/10 s, as browsers show it

#### Scenario: Delays of 1/46,337 s and 1/46,327 s

- **WHEN** the frames state delays of 1/46,337 s and 1/46,327 s, whose least common multiple is
  just below 2^31
- **THEN** the delays are held exactly in a time base of 1/2,146,654,199 s
