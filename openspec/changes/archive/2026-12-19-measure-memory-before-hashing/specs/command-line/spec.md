## MODIFIED Requirements

### Requirement: The memory an analysis may take

The memory an analysis may take SHALL be the megabytes of `--memory-mb` when the user gives the
option, else what the system says the process can still get: the available memory, or less where
a control group of the process limits it, plus what the process holds already. Without the
option, the command SHALL read that allowance once before hashing the input and use it for
each attempt. When the system says nothing or reports zero, the analysis SHALL start without
the comparison.

#### Scenario: The memory allowed is stated

- **WHEN** a user runs `seizurecheck --memory-mb 1000` on a file that needs more
- **THEN** standard error says that `--memory-mb` allows 1.0 GB

#### Scenario: The memory allowed is what the system has

- **WHEN** a user checks a file that needs more memory than the system has available, without
  `--memory-mb`
- **THEN** standard error says how much memory is available

#### Scenario: Reading the file fills the group's page cache

- **GIVEN** the analysis fits within a Linux control group's remaining memory
- **WHEN** hashing the video fills enough of the group's page cache to leave less than the estimate
- **THEN** the analysis starts with the allowance from before the read
