# Command line

## MODIFIED Requirements

### Requirement: No analysis without the memory it needs

Before the analysis, the command SHALL estimate the memory of an analysis in one pass from the
picture size, the selected rule sets, the viewing condition and the stated frame rate. When the
frames' estimate exceeds the memory the analysis may take, the run SHALL end with exit code 3 before
the analysis and say on standard error the picture size, the memory needed and available, and what
the user can do. Why:
`docs/adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md`.

#### Scenario: A picture too large for the memory allowed

- **WHEN** a user runs `seizurecheck --memory 1GB` on a GIF whose screen is 8000 by 8000
  pixels
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error names the file, the picture size of 8000 by 8000 pixels, the memory the
  analysis needs, the 1.0 GB that `--memory` allows, a value of `--memory` that is enough, and
  `--rule-set`, and says there is no verdict

#### Scenario: An analysis that needs exactly the memory allowed

- **WHEN** the estimate equals the memory the analysis may take
- **THEN** the analysis starts

#### Scenario: An analysis that needs one byte more than allowed

- **WHEN** the estimate is one byte more than the memory the analysis may take
- **THEN** the run ends with exit code 3 before the analysis starts

#### Scenario: A small video within the memory allowed

- **WHEN** a user runs `seizurecheck --memory 1GB` on a video of 640 by 360 pixels at 20 frames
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

- **WHEN** a user runs `seizurecheck --memory 660MB` on a raw DV file of DV25 PAL, on an AVI file
  of the same pictures, and on a raw DV file of DV25 NTSC
- **THEN** standard error warns with about 0.7 GB and about 0.9 GB for both PAL files and about
  0.6 GB and about 0.8 GB for the NTSC file, and each analysis starts

#### Scenario: A stated screen adds the other 10 degree fields to the estimate

- **WHEN** a user runs `seizurecheck --no-html --memory 600MB` on a video of 640 by 360 pixels,
  once with the default viewing condition and once with `--screen 509x286mm --distance 711mm`
- **THEN** standard error holds no memory warning for the first run
- **AND** for the second run it warns with about 0.5 GB and about 0.7 GB, and the analysis starts

#### Scenario: A range of distances adds the fields from both ends

- **WHEN** a user runs `seizurecheck --no-html --memory 700MB --screen 509x286mm` on that video,
  once with `--distance 711mm` and once with `--distance 500mm..711mm`
- **THEN** standard error holds no memory warning for the first run
- **AND** for the second run it warns with about 0.6 GB and about 0.9 GB, and the analysis starts

### Requirement: A warning when video that flashes over the frame may not fit

When the estimate fits but a second estimate, from video that flashes over the whole frame, is
larger than the memory the analysis may take, the analysis SHALL start, and standard error SHALL
first give both estimates and the memory there is, and say that if memory runs short the system
may end the analysis with no verdict, no report and no message from seizurecheck. The warning
SHALL show control characters of the file name as escapes, as the reason for no verdict does.

#### Scenario: A small video between the two estimates

- **WHEN** a user runs `seizurecheck --memory 450MB` on that video, whose estimates are
  416,896,000 and 496,384,000 bytes
- **THEN** the exit code is 1 and standard output is the one the run with `--memory 1GB` gives
- **AND** standard error warns with both figures, both shown as about 0.5 GB, the 0.4 GB
  that `--memory` allows, that the system can end the run with no verdict, and a value of `--memory`
  that covers both estimates

#### Scenario: The second estimate exactly

- **WHEN** the memory the analysis may take equals the second estimate
- **THEN** the analysis starts with no warning

#### Scenario: One byte less than the second estimate

- **WHEN** the memory the analysis may take is one byte less than the second estimate and no less
  than the first
- **THEN** the analysis starts with the warning
