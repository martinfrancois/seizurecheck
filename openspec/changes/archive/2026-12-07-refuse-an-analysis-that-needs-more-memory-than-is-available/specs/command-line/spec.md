## ADDED Requirements

### Requirement: No analysis without the memory it needs

Before the analysis starts, the command SHALL estimate the memory the analysis will hold from the
picture size, the selected rule sets and the stated frame rate. When the estimate is larger than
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

### Requirement: A warning when video that flashes over the frame may not fit

When the estimate fits but a second estimate, from video that flashes over the whole frame, is
larger than the memory the analysis may take, the analysis SHALL start, and standard error SHALL
first give both estimates and the memory there is, and say that if memory runs short the system
may end the analysis with no verdict, no report and no message from seizurecheck. The warning
SHALL show control characters of the file name as escapes, as the reason for no verdict does.

#### Scenario: A small video between the two estimates

- **WHEN** a user runs `seizurecheck --memory-mb 400` on that video, whose estimates are about
  0.4 GB and about 0.5 GB
- **THEN** the exit code is 1 and standard output is the one the run with `--memory-mb 1000` gives
- **AND** standard error warns with both figures, the 0.4 GB that `--memory-mb` allows and that
  the system can end the run with no verdict

#### Scenario: The second estimate exactly

- **WHEN** the memory the analysis may take equals the second estimate
- **THEN** the analysis starts with no warning

#### Scenario: One byte less than the second estimate

- **WHEN** the memory the analysis may take is one byte less than the second estimate and no less
  than the first
- **THEN** the analysis starts with the warning

### Requirement: The memory an analysis may take

The memory an analysis may take SHALL be the megabytes of `--memory-mb` when the user gives the
option, else what the system says the process can still get: the available memory, or less where
a control group of the process limits it, plus what the process holds already. When the system
says nothing, or 0, and the option is not
given, the analysis SHALL start without the comparison.

#### Scenario: The memory allowed is stated

- **WHEN** a user runs `seizurecheck --memory-mb 1000` on a file that needs more
- **THEN** standard error says that `--memory-mb` allows 1.0 GB

#### Scenario: The memory allowed is what the system has

- **WHEN** a user checks a file that needs more memory than the system has available, without
  `--memory-mb`
- **THEN** standard error says how much memory is available

### Requirement: A memory allowance is a whole number of megabytes

`--memory-mb` SHALL take a whole number of megabytes of 1,000,000 bytes from 1 to the most whose bytes fit in
64 bits, and SHALL end the run with exit code 2 for any other value.

#### Scenario: The least and the most megabytes there are

- **WHEN** a user runs `seizurecheck --memory-mb 1` on a flashing video of 640 by 360 pixels
- **THEN** the exit code is 2
- **AND** standard error says that `--memory-mb` allows 0.0 GB
- **WHEN** a user runs `seizurecheck --memory-mb 18446744073709` on the same video
- **THEN** the exit code is 1

#### Scenario: A memory allowance outside 1 to 18446744073709 megabytes

- **WHEN** a user gives `--memory-mb` the value 0, 1.5, 2GB or 18446744073710
- **THEN** the exit code is 2
- **AND** standard error says that the value is not a whole number of megabytes from 1 to
  18446744073709

## MODIFIED Requirements

### Requirement: Progress only on a terminal

While it analyses, the command SHALL show its progress as one line on standard error that it
updates in place, and only when standard error is a terminal. It SHALL clear the line before it
prints the summary or an error.

#### Scenario: Standard error is a pipe

- **WHEN** standard error is a pipe
- **THEN** the command writes no progress to standard error for a file it analyses in full
