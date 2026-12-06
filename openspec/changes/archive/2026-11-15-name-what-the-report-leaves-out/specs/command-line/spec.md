# Spec Delta

## MODIFIED Requirements

### Requirement: What the verdicts rest on, in the summary

After the rule sets the summary SHALL give the viewing condition where a verdict depends on it,
what about the file the verdicts do not cover, such as other video streams, the interpretations
the verdicts relied on, the evidence notes of the failing rule sets, and what seizurecheck does not
check yet.

#### Scenario: What a pass does not cover

- **WHEN** any video is checked
- **THEN** the summary says that seizurecheck does not check flashes on a moving object yet, so a
  pass says nothing about them

#### Scenario: An interlaced file

- **WHEN** a video whose frames hold two interlaced fields is checked
- **THEN** the same sentence also names flashes between the two fields of an interlaced frame
