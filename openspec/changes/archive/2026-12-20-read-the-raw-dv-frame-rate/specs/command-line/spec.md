## MODIFIED Requirements

### Requirement: No analysis without the memory it needs

Before the analysis starts, the command SHALL estimate the memory the analysis will hold from the
picture size, the selected rule sets and the stated frame rate. When the frames' estimate exceeds
the memory the analysis may take, the run SHALL end with exit code 2 before the analysis starts
and say on standard error the picture size, the memory needed, the memory there is and what the
user can do. Why:
`docs/adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md`.

#### Scenario: A picture too large for the memory allowed

- **WHEN** a user runs `seizurecheck --memory-mb 1000` on a GIF whose screen is 8000 by 8000
  pixels
- **THEN** the exit code is 2
- **AND** standard output is empty
- **AND** standard error names the file, the picture size of 8000 by 8000 pixels, the memory the
  analysis needs, the 1.0 GB that `--memory-mb` allows and `--standard`, and says there is no
  verdict

#### Scenario: An analysis that needs exactly the memory allowed

- **WHEN** the estimate equals the memory the analysis may take
- **THEN** the analysis starts

#### Scenario: An analysis that needs one byte more than allowed

- **WHEN** the estimate is one byte more than the memory the analysis may take
- **THEN** the run ends with exit code 2 before the analysis starts

#### Scenario: A small video within the memory allowed

- **WHEN** a user runs `seizurecheck --memory-mb 1000` on a video of 640 by 360 pixels at 20 frames
  per second whose centre flashes and fails
- **THEN** the exit code is 1
- **AND** standard error holds no memory warning

#### Scenario: The fields of an interlaced file do not fit

- **GIVEN** an interlaced file the field model admits, whose fields come more than 60 times a
  second
- **WHEN** the frames fit in the memory the analysis may take and the fields at twice the frame
  rate do not
- **THEN** the frames give the verdict, "Note" says that the fields were not measured and why,
  and "Not checked" names flashes between the two fields of an interlaced frame

#### Scenario: A raw DV file has the estimate of the same pictures in AVI

- **WHEN** a user runs `seizurecheck --memory-mb 600` on a raw DV file of DV25 PAL, on an AVI file
  of the same pictures, and on a raw DV file of DV25 NTSC
- **THEN** standard error warns with about 0.6 GB and about 0.8 GB for both PAL files and about
  0.5 GB and about 0.7 GB for the NTSC file, and each analysis starts
