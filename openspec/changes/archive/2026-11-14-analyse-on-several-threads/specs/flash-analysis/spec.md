# Spec Delta

## ADDED Requirements

### Requirement: Results are the same on any number of threads

The analysis core SHALL give the same analysis, every verdict, failure, warning, window and
interpretation, whatever number of threads it is asked to use. It SHALL split the work on a frame
into bands of rows that depend on the frame size alone and combine what each band found in the
order of the bands. Without a number of threads it SHALL work on the calling thread alone. See ADR 0124
and ADR 0125.

#### Scenario: One thread and several

- **WHEN** the same frames are analysed on 1, 2, 3 and 16 threads
- **THEN** the four analyses are equal

#### Scenario: No number of threads

- **WHEN** an analysis is set up without a number of threads
- **THEN** it starts no thread

#### Scenario: A system that starts no threads

- **WHEN** the system does not start the threads an analysis asks for
- **THEN** the analysis is refused with an error that says so
