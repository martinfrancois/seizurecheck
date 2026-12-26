## MODIFIED Requirements

### Requirement: ProRes decodes on several threads only with memory to spare

The command SHALL decode a ProRes file on one thread when its memory is less than the estimate for flashing
video, at twice the frame rate for interlaced video, and the pictures of several decoder threads. It SHALL
also do so when these pictures would keep it from a faster way that holds more frames. They SHALL NOT
change a memory refusal or the warning at the start. The warning about two close frames counts them. Why:
`docs/adr/0603-prores-decodes-on-several-threads-when-their-pictures-fit.md`.

#### Scenario: One byte less than the pictures need

- **WHEN** the memory is one byte less than that estimate and the pictures together
- **THEN** the file decodes on one thread, and the analysis starts with no warning

#### Scenario: Exactly what the pictures need

- **WHEN** the memory equals that estimate and the pictures together, and is too little for a faster way
  that holds more frames
- **THEN** the file decodes on several threads

#### Scenario: The pictures would leave too little for keeping more frames

- **WHEN** the memory lets the command keep more frames at once to go faster, but not with the pictures of
  several decoder threads on top
- **THEN** it keeps more frames, and the file decodes on one thread

#### Scenario: Two close frames in a file that decodes on several threads

- **WHEN** the memory holds the estimate for flashing video and the pictures of the decoder threads
  together, and the estimate for two close frames only without them
- **AND** it is too little for a faster way that holds more frames
- **AND** the file has two frames that close
- **THEN** the file decodes on several threads, and standard error warns when the first of the two is read
