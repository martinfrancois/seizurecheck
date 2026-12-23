# Spec Delta

## ADDED Requirements

### Requirement: The memory limit is a size with its unit

`--memory` SHALL take one number, with decimals allowed, followed without a space by `MB` for
1,000,000 bytes or `GB` for 1,000,000,000 bytes. A part of a byte is left out. Any other value
SHALL end the run with exit code 3 before the file is read, with a message that says what is wrong
and gives an example: a number without a unit, another unit, a comma, a size below one byte, and a
size whose bytes do not fit in 64 bits. See ADR 0522
(`docs/adr/0522-the-memory-limit-is-stated-in-mb-or-gb.md`).

#### Scenario: Two units and decimals

- **WHEN** a user gives `--memory` the value 1.5GB in one run and 1500MB in another
- **THEN** both runs may take 1,500,000,000 bytes

#### Scenario: A limit below what the video needs

- **WHEN** a user runs `seizurecheck --memory 1MB` on a flashing video of 640 by 360 pixels
- **THEN** the exit code is 3
- **AND** standard error says that `--memory` allows 0.0 GB

#### Scenario: A number without a unit

- **WHEN** a user gives `--memory 4`
- **THEN** the exit code is 3
- **AND** standard error includes "4 has no unit; write one of MB or GB right after the number, such
  as 4GB"

#### Scenario: A unit in powers of 1024

- **WHEN** a user gives `--memory 4GiB`
- **THEN** the exit code is 3
- **AND** standard error says that `GiB` is not a unit seizurecheck reads here and names `MB` and
  `GB`

#### Scenario: A comma between the thousands

- **WHEN** a user gives `--memory 4,000MB`
- **THEN** the exit code is 3
- **AND** standard error asks for a number without commas and does not suggest 4.000MB

## MODIFIED Requirements

### Requirement: No analysis without the memory it needs

Before the analysis starts, the command SHALL estimate the memory the analysis needs in one pass
from the picture size, the selected rule sets and the stated frame rate. When the frames' estimate
exceeds the memory the analysis may take, the run SHALL end with exit code 3 before the analysis
starts and say on standard error the picture size, the memory needed, the memory there is and what
the user can do. Why:
`docs/adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md`.

#### Scenario: A picture too large for the memory allowed

- **WHEN** a user runs `seizurecheck --memory 1GB` on a GIF whose screen is 8000 by 8000
  pixels
- **THEN** the exit code is 3
- **AND** standard output is empty
- **AND** standard error names the file, the picture size of 8000 by 8000 pixels, the memory the
  analysis needs, the 1.0 GB that `--memory` allows, a value of `--memory` that is enough, and
  `--standard`, and says there is no verdict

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

- **WHEN** a user runs `seizurecheck --memory 650MB` on a raw DV file of DV25 PAL, on an AVI file
  of the same pictures, and on a raw DV file of DV25 NTSC
- **THEN** standard error warns with about 0.7 GB and about 0.8 GB for both PAL files and about
  0.6 GB and about 0.8 GB for the NTSC file, and each analysis starts

### Requirement: A warning when video that flashes over the frame may not fit

When the estimate fits but a second estimate, from video that flashes over the whole frame, is
larger than the memory the analysis may take, the analysis SHALL start, and standard error SHALL
first give both estimates and the memory there is, and say that if memory runs short the system
may end the analysis with no verdict, no report and no message from seizurecheck. The warning
SHALL show control characters of the file name as escapes, as the reason for no verdict does.

#### Scenario: A small video between the two estimates

- **WHEN** a user runs `seizurecheck --memory 450MB` on that video, whose estimates are
  405,376,000 and 486,016,000 bytes
- **THEN** the exit code is 1 and standard output is the one the run with `--memory 1GB` gives
- **AND** standard error warns with both figures, each shown as about 0.5 GB, the 0.4 GB that
  `--memory` allows, that the system can end the run with no verdict, and a value of `--memory`
  that covers both estimates

#### Scenario: The second estimate exactly

- **WHEN** the memory the analysis may take equals the second estimate
- **THEN** the analysis starts with no warning

#### Scenario: One byte less than the second estimate

- **WHEN** the memory the analysis may take is one byte less than the second estimate and no less
  than the first
- **THEN** the analysis starts with the warning

### Requirement: The memory an analysis may take

The memory an analysis may take SHALL be the size `--memory` states when the user gives the
option, else what the system says the process can still get: the available memory, or less where
a control group of the process limits it, plus what the process holds already. Without the
option, the command SHALL read that allowance once before hashing the input and use it for
each attempt. When the system says nothing or reports zero, the analysis SHALL start without
the comparison.

#### Scenario: The memory allowed is stated

- **WHEN** a user runs `seizurecheck --memory 1GB` on a file that needs more
- **THEN** standard error says that `--memory` allows 1.0 GB

#### Scenario: The memory allowed is what the system has

- **WHEN** a user checks a file that needs more memory than the system has available, without
  `--memory`
- **THEN** standard error says how much memory is available

#### Scenario: Reading the file fills the group's page cache

- **GIVEN** the analysis fits within a Linux control group's remaining memory
- **WHEN** hashing the video fills enough of the group's page cache to leave less than the estimate
- **THEN** the analysis starts with the allowance from before the read

## REMOVED Requirements

### Requirement: A memory allowance is a whole number of megabytes

**Reason**: `--memory` replaces `--memory-mb`, and its value holds the unit.

**Migration**: Write `--memory 4GB` or `--memory 4000MB` in place of `--memory-mb 4000`.
