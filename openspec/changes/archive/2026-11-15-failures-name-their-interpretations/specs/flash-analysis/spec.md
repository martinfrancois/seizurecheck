# Spec Delta

## ADDED Requirements

### Requirement: A failure says which lenient readings remove it

For each failure the analysis SHALL give the evaluated lenient readings that each remove it alone,
and whether the evaluated readings of the interpretations the verdict relied on remove it
together. A reading removes a failure when no frame of its span breaks the limit under it. Each
rule set SHALL get a verdict under the lenient readings it evaluates. The verdict and the
failures SHALL be those of the readings seizurecheck applies (ADR 0165).

#### Scenario: A reading that removes a failure alone

- **WHEN** a pixel rises after a pause longer than the counting window and that rise starts the
  run that puts the count over the limit, under a rule set without a relaxed tier
- **THEN** the failure rests on `runs-in-a-half-open-second` and is removed under the lenient
  readings together

#### Scenario: A failure two readings remove only together

- **WHEN** an Ofcom failure needs both a run started by an expired direction and leading edges
  less than 9 frames of the video apart
- **THEN** it rests on neither alone and is removed under the lenient readings together

#### Scenario: A red flash where the text has no red rule

- **WHEN** a red flash that is no luminance flash fails ITU-R BT.1702-3, Ofcom or NHK/JBA
- **THEN** the failure rests on `red-flash-by-the-iso-definition`

#### Scenario: A failure that remains

- **WHEN** a luminance flash failure remains under every evaluated reading
- **THEN** it names the interpretations of its rule set and kind that the verdict relied on and
  whose lenient readings seizurecheck does not evaluate

### Requirement: Frame numbers stop at 2^30 - 1

The analysis SHALL number frames up to 2^30 - 1 and SHALL end with an error and no verdict at a
later frame, so that no frame number wraps.

#### Scenario: The last frame number

- **WHEN** a run is stored at frame 2^30 - 1
- **THEN** it keeps its frame, its direction and its mark

#### Scenario: A frame after the last frame number

- **WHEN** a frame comes after frame 2^30 - 1
- **THEN** the analysis ends with an error
