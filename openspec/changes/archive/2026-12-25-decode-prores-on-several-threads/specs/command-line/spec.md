# Command line

## ADDED Requirements

### Requirement: ProRes decodes on several threads only with memory to spare

When the memory an analysis may take is less than the estimate for video that flashes over the whole
frame, at twice the frame rate for interlaced video, and the pictures that several decoder threads hold,
the command SHALL decode a ProRes file on one thread. These pictures SHALL NOT change a memory refusal
or a memory warning. Why:
`docs/adr/0603-prores-decodes-on-several-threads-when-their-pictures-fit.md`.

#### Scenario: One byte less than the pictures need

- **WHEN** the memory is one byte less than that estimate and the pictures together
- **THEN** the file decodes on one thread, and the analysis starts with no warning

#### Scenario: Exactly what the pictures need

- **WHEN** the memory equals that estimate and the pictures together
- **THEN** the file decodes on several threads

#### Scenario: The pictures would leave too little for keeping more frames

- **WHEN** the memory lets the command keep more frames at once to go faster, but not with the pictures of
  several decoder threads on top
- **THEN** it keeps more frames, and the file decodes on one thread
