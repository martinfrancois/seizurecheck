## MODIFIED Requirements

### Requirement: Input the analysis refuses

The analysis core SHALL refuse a format of 2^32 pixels or more for a rule set that measures
windows. It SHALL refuse a frame whose format differs from the analysis's, whose time base
differs from the first frame's, or whose timestamp is not after the one before. A refused frame
SHALL change nothing, and its message SHALL count the frames from 1. A video without frames SHALL
get no verdict. Every transfer function has a photometric model, so no content is refused for it.

#### Scenario: PQ content

- **WHEN** an analysis is set up for content with the PQ or the HLG transfer function
- **THEN** it is set up, and every selected rule set gets a verdict

#### Scenario: A timestamp that does not rise

- **WHEN** a frame has the timestamp of the frame before
- **THEN** the frame is refused, and the analysis goes on with the next valid frame

#### Scenario: The number of a refused frame

- **WHEN** the second frame of a video is refused because its timestamp does not rise
- **THEN** the message names frame 2

#### Scenario: No frames

- **WHEN** an analysis ends before any frame was given
- **THEN** it returns an error and no verdict

#### Scenario: A frame of 65,536 by 65,536 pixels

- **WHEN** an analysis against WCAG 2.3.1 or the Trace Center 2024 proposal is set up for frames
  of 65,536 by 65,536 pixels
- **THEN** it is refused as too large

### Requirement: Results are the same on any number of threads

The analysis core SHALL give the same analysis, every verdict, failure, warning, window and
interpretation, whatever number of threads it is asked to use. It SHALL split the work on a frame
into bands of rows that depend on the frame size alone and combine what each band found in the
order of the bands. Without a number of threads it SHALL work on the calling thread alone. See ADR 0124
and ADR 0125.

#### Scenario: One thread and several

- **WHEN** the same frames are analysed on 1, 2, 3 and 16 threads
- **THEN** the four analyses are equal

#### Scenario: Red areas that reach their extreme on different frames

- **WHEN** two areas of 20% of the frame each flash red in step under Ofcom Annex 1, one of them
  reaches its extreme colour two frames after the other, only the count between turning points
  finds more than three flashes in a second, and the video ends during the flashing
- **THEN** the analysis on 1, 4 and 8 threads fails

#### Scenario: Red areas side by side with different colours on the way

- **WHEN** columns of 8 pixels alternate between two red flashes with different colours between low
  and red under Ofcom Annex 1, the first rise takes 100 ms and the other changes are quick, only
  the count between turning points finds more than three flashes in a second, and the video ends
  on the frame of the seventh change
- **THEN** the analysis on 1, 4 and 8 threads fails

#### Scenario: No number of threads

- **WHEN** an analysis is set up without a number of threads
- **THEN** it starts no thread

#### Scenario: A system that starts no threads

- **WHEN** the system does not start the threads an analysis asks for
- **THEN** the analysis is refused with an error that says so and gives the reason of the operating
  system, such as "Resource temporarily unavailable" at a process limit
