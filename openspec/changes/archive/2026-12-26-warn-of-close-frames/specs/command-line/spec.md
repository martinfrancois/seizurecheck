## ADDED Requirements

### Requirement: A warning when two close frames may not fit

When two frames in a row come so close that ISO 9241-391 can merge their flashes, that rule set stops
reading the count of another one. If video that flashes over the whole frame may then need more memory
than there is, standard error SHALL say so once, with the estimate and the memory there is, unless the
analysis started with a warning. The analysis SHALL go on. Why:
`docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md`.

#### Scenario: One frame shown for 1/65 second or less

- **WHEN** a user runs `seizurecheck --no-html --memory 520MB` on a video of 640 by 360 pixels in which
  one frame is shown for 0.015 seconds and every other for 0.05
- **THEN** standard error warns with about 0.6 GB and the 0.5 GB that `--memory` allows
- **AND** standard output and the exit code are those of the run with `--memory 1GB`

#### Scenario: One frame shown for a little more than 1/65 second

- **WHEN** a user runs the same command on that video with the short frame shown for 0.0155 seconds
- **THEN** standard error is empty

#### Scenario: The analysis started with a warning

- **WHEN** a user runs `seizurecheck --no-html --memory 450MB` on the video of the first scenario
- **THEN** standard error holds the warning of the start and no other

#### Scenario: The shape of the picture changes

- **WHEN** the run starts again because the shape of the picture changes, and the frames keep their size
- **THEN** a warning that it gave before does not come again

#### Scenario: No rule set that read the count of another one

- **WHEN** a user runs the command of the first scenario without ISO 9241-391
- **THEN** standard error is empty

## MODIFIED Requirements

### Requirement: ProRes decodes on several threads only with memory to spare

When the memory an analysis may take is less than the estimate for video that flashes over the whole
frame, at twice the frame rate for interlaced video, and the pictures that several decoder threads hold,
the command SHALL decode a ProRes file on one thread. These pictures SHALL NOT change a memory refusal
or the warning before the analysis starts. The warning about two close frames counts them. Why:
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

#### Scenario: Two close frames in a file that decodes on several threads

- **WHEN** the memory holds the estimate for two close frames but not the pictures of the decoder threads
  beside it, and the file has two frames that close
- **THEN** the file decodes on several threads, and standard error warns when the first of the two is read
