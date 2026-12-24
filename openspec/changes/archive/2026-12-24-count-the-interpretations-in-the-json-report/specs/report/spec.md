## ADDED Requirements

### Requirement: The count of the interpretations

The JSON report SHALL give as `interpretation_count` how many different interpretations its verdicts
rely on, each counted once however many rule sets list it. It is the number the HTML report prints.

#### Scenario: Two rule sets that share an interpretation

- **WHEN** two rule sets list the same interpretation and each lists one more
- **THEN** `interpretation_count` is 3
