## ADDED Requirements

### Requirement: Animated image delays shown for 100 ms are listed

When the decoder gives frames of an animated image the 100 ms browsers show for a delay of 0 or a
short delay, each verdict SHALL list that as an interpretation, with the number of such frame
delays. Why:
`docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.

#### Scenario: A GIF of 10 ms frames

- **WHEN** a user checks a GIF of three frames of 10 ms each
- **THEN** every verdict lists the interpretation that 3 frame delays were 0 or so short that
  Chromium, Firefox and Safari show the frame for 100 ms

#### Scenario: An APNG whose frames state a delay of 0

- **WHEN** a user checks an APNG of two frames that each state a delay of 0
- **THEN** the video lasts 5.2 s, two frames of 100 ms and the loop tail, and every verdict lists
  the interpretation that 2 frame delays were 0 or so short that browsers show them for 100 ms
