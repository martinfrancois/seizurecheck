## ADDED Requirements

### Requirement: The loop interpretation names the play count

When the file is an animated image that states how often it plays, the interpretation that the
image was analysed as a loop SHALL say so, and SHALL say for a finite count that a reload plays
the image again. Why:
`docs/adr/0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md`.

#### Scenario: An APNG that plays once

- **WHEN** a user checks an APNG of two frames whose `num_plays` is 1
- **THEN** every verdict lists the interpretation that the file is an animated image that states
  it plays once, and a reload plays it again, so its frames were analysed as a loop
