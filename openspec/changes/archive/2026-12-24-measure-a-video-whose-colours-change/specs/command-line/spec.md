# command-line Specification Delta

## ADDED Requirements

### Requirement: Colours that change partway

The command SHALL analyse a video whose colour description changes once in each of its descriptions. A
failure, a warning or a count SHALL be reported from a run only where it reaches a part stored in the
description of that run. A rule set SHALL fail when one run fails it. When a run gives no verdict, there SHALL
be none for any rule set. An interpretation SHALL say that the colours change, where, and in which descriptions
the video was measured. The record is ADR 0614.

#### Scenario: A flash across the change

- **WHEN** a part in BT.601 and a part in BT.709 each pass, and a flash that spans the change has too many
  transitions in a second
- **THEN** every rule set gives a fail

#### Scenario: A part that passes on its own

- **WHEN** a part flashes in a red that is saturated only when it is converted to the description of the other
  part, and a still picture of more than a second lies between it and the change
- **THEN** each rule set gives the verdict it gives for the part on its own

#### Scenario: Gentle flashing across the change

- **WHEN** gentle flashing that starts more than a second before the change goes on past the limit of NHK/JBA
  after it
- **THEN** the failure is reported from the runs of both parts

#### Scenario: From SDR to PQ

- **WHEN** a video goes from SDR to PQ
- **THEN** there is no verdict, and the message says that the transfer function changes
