## MODIFIED Requirements

### Requirement: The frames kept while the file is read

When an HTML report is written, the analysis runs with pattern bounds, and the memory set aside for the
pictures is enough for one of 6 bytes for each pixel, the analysis SHALL keep each first and last frame of a
flash failure that it knows while it reads the file. It knows some only afterwards: some of red flashes, and
under the Trace Center 2024 proposal most of those from 20 ms before the last frame on. Without an HTML
report it SHALL keep none.

#### Scenario: The last frame of a flash failure needs no second reading

- **WHEN** the frames of a video are analysed under WCAG 2.3.1, Ofcom Annex 1 and ITU-R BT.1702-3 with pattern
  bounds, with pictures wanted and memory for them, and luminance flash failures end inside the video and at
  its last frame
- **THEN** the analysis hands out the first and the last frame of each of them

## ADDED Requirements

### Requirement: The frames that are read from the file again

The detailed replay of the patterns SHALL hand out frames of pattern failures too, as
`docs/adr/0671-the-replay-hands-out-the-last-frame-of-a-pattern-failure.md` describes. The command SHALL read from
the file again each frame that the HTML report needs and that neither the analysis nor the replay kept.

#### Scenario: A pattern failure that the replay measures

- **WHEN** stripes fail Ofcom Annex 1 for the first half of a video that is checked with an HTML report on 8 threads
- **THEN** the report shows the last frame of the failure, and no frame is read from the file again for it

#### Scenario: A check without pattern bounds

- **WHEN** a user checks a file with `--html` on fewer than four threads, or under WCAG 2.3.1 alone, which has no
  rule for patterns, and finds a flash failure
- **THEN** the analysis keeps no frame of it, and the command reads its still frames from the file again
