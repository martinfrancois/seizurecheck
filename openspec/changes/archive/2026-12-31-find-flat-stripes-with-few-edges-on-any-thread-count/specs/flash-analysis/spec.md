## MODIFIED Requirements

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

#### Scenario: Flat steps with few edges in a row

- **WHEN** steps of two flat levels, with five or six edges in each row, move to and fro in 8-bit
  SDR video
- **THEN** the analysis on 1, 4 and 24 threads names the same interpretations

#### Scenario: No number of threads

- **WHEN** an analysis is set up without a number of threads
- **THEN** it starts no thread

#### Scenario: A system that starts no threads

- **WHEN** the system does not start the threads an analysis asks for
- **THEN** the analysis is refused with an error that says so and gives the reason of the operating
  system, such as "Resource temporarily unavailable" at a process limit
