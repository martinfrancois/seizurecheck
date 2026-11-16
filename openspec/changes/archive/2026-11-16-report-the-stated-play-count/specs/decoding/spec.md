## ADDED Requirements

### Requirement: The play count an animated image states

The decoder SHALL report how often a GIF, an APNG or an animated WebP states that it plays, as
browsers read it: for ever, or a number of plays with the first one counted. It SHALL report no
count for any other file, and the count SHALL NOT change which frames are yielded. Why:
`docs/adr/0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md`.

#### Scenario: Images that play for ever

- **WHEN** a GIF that stores a count of 0, an APNG with `num_plays` 0 and a WebP whose `ANIM`
  chunk stores 0 are opened
- **THEN** each reports that it plays for ever

#### Scenario: A GIF that stores a count of 2

- **WHEN** a GIF whose `NETSCAPE2.0` extension stores a count of 2 is read
- **THEN** it reports 3 plays

#### Scenario: A GIF with two extensions

- **WHEN** a GIF whose first `NETSCAPE2.0` extension stores 4 and whose last stores 0 is read
- **THEN** it reports that it plays for ever

#### Scenario: A GIF without the extension

- **WHEN** a GIF without a `NETSCAPE2.0` or `ANIMEXTS1.0` extension is read
- **THEN** it reports 1 play

#### Scenario: A video file

- **WHEN** an MP4 file is opened
- **THEN** no play count is reported
