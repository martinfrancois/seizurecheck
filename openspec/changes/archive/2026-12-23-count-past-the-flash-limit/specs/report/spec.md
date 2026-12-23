## MODIFIED Requirements

### Requirement: A count can be a lower bound

A measured value SHALL say when it is a lower bound, because the analysis stopped counting there or
can have missed transitions.

#### Scenario: A count that stopped at the limit

- **WHEN** the analysis counted transitions up to one more than the limit of 6 and stopped
- **THEN** the measurement gives 7 and says that it is a lower bound

#### Scenario: A flash of twelve a second

- **WHEN** the whole frame flashes between black and white 12 times a second for two seconds
- **THEN** the measurement gives 24 and says that it is no lower bound

### Requirement: Count saturation is disclosed

Each count stretch SHALL state whether its count is a lower bound. A count SHALL be exact
under the applied reading unless the analysis says that the real one can be higher.
HTML SHALL disclose saturation and qualify its highest count with "at least" when any series saturates.
Counts SHALL follow frame judgements, cover only reported frames and end at the next frame's
start or stated video end. Without a stated end, the last frame's start SHALL end the timeline.

#### Scenario: The retained history fills

- **WHEN** an ITU-R flash count goes past seven with more transitions arriving
- **THEN** the timeline reports eight, nine and so on, each exact
- **AND** the verdict remains unchanged

#### Scenario: A reported time range

- **WHEN** analysis reads margins around a requested range
- **THEN** its chart contains only reported frames, with counts informed by the margins

#### Scenario: The range ends between frame timestamps

- **WHEN** a 30 fps video's reported range ends at 0.61 s while the count is nonzero
- **THEN** the mapped stretch ends at exactly 0.61 s
- **AND** the report passes time-range validation
