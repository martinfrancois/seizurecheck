## MODIFIED Requirements

### Requirement: Progress only on a terminal

The command SHALL show one updating line only on terminal standard error. It SHALL name
the stage from opening the file through output, with activity and local counts during long
passes. It SHALL show a nondecreasing estimate for the whole check, hide it while a pass
has no known total, and reserve 100% for successful output including the final flush. It
SHALL clear the line before a diagnostic or summary and on exit.

#### Scenario: Standard error is a pipe

- **WHEN** standard error is a pipe
- **THEN** the command writes no progress to standard error for a file it analyses in full

#### Scenario: The first pass reaches its last frame

- **WHEN** the command reads the last frame and still has detailed replay to do
- **THEN** the estimate leaves room for replay and output
- **AND** the line shows replay activity, including retries, as the work proceeds

#### Scenario: Another pass starts

- **WHEN** the command restarts analysis or goes on to measure fields
- **THEN** the pass count starts afresh and the overall estimate never goes backwards

#### Scenario: The number of frames is unknown

- **WHEN** the command checks an animation whose repetitions have no stated frame count
- **THEN** it shows the count so far without a percentage during that pass

#### Scenario: A completed check has a failing verdict

- **WHEN** the command has finished the requested reports and flushed standard output
- **THEN** it shows 100% even when a rule set fails or optional HTML could not be written

#### Scenario: The last write fails

- **WHEN** writing a requested report or flushing standard output fails
- **THEN** the command never shows 100%
