## MODIFIED Requirements

### Requirement: What the counts cover

Each entry SHALL identify whole-video or failures-only count coverage. The CLI SHALL report
nonzero counts for every reported frame, including passing frames, with whole-video coverage.
Flash counts SHALL be the largest run count supported by the rule's required area or viewing
window. For per-transition area admission, each counted transition SHALL have passed admission.
Scene-change counts SHALL count admitted runs. Zero stretches SHALL be omitted.

#### Scenario: A passing video approaches the limit

- **WHEN** six area-qualified alternating transitions enter then leave a one-second window
- **THEN** the count rises through one to six and falls through five to one
- **AND** the entry has whole-video coverage and a passing verdict

#### Scenario: An isolated pixel flashes

- **WHEN** transitions occur only on one pixel and do not meet the required area
- **THEN** they produce no nonzero count stretch

#### Scenario: Counts known only for the failures

- **WHEN** a report producer supplies only failure counts
- **THEN** the entry identifies failures-only coverage
- **AND** HTML explains the missing below-limit counts

#### Scenario: Counts of the whole video

- **WHEN** the analysis knows the count for the whole video
- **THEN** the entry says that its stretches cover the whole video

## REMOVED Requirements

### Requirement: Failures of one kind that overlap make one count line

**Reason**: The CLI now maps measured count timelines independently of failures.
**Migration**: Use the measured per-kind timeline; overlapping tier failures do not create count stretches.

## ADDED Requirements

### Requirement: Count saturation is disclosed

Each count stretch SHALL state whether its count is a lower bound. Counts below the retained
capacity SHALL be exact under the applied reading. A count at capacity SHALL be a lower bound.
HTML SHALL disclose saturation and qualify its highest count with "at least" when any series saturates.
Counts SHALL follow frame judgements, cover only reported frames and end at the next frame's
start or stated video end. Without a stated end, the last frame's start SHALL end the timeline.

#### Scenario: The retained history fills

- **WHEN** an ITU-R flash count reaches seven with more transitions arriving
- **THEN** the timeline reports seven as a lower bound
- **AND** the failure measurements and verdict remain unchanged

#### Scenario: A reported time range

- **WHEN** analysis reads margins around a requested range
- **THEN** its chart contains only reported frames, with counts informed by the margins

#### Scenario: The range ends between frame timestamps

- **WHEN** a 30 fps video's reported range ends at 0.61 s while the count is nonzero
- **THEN** the mapped stretch ends at exactly 0.61 s
- **AND** the report passes time-range validation
