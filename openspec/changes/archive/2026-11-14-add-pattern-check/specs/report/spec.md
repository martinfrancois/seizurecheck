# Spec Delta

## MODIFIED Requirements

### Requirement: Versioned JSON document

The JSON report SHALL be one JSON object whose `schema_version` field holds the version of the
report schema as `MAJOR.MINOR`. The repository SHALL hold the JSON Schema of that version, and
every JSON report SHALL be valid against it.

#### Scenario: A report is written

- **WHEN** a report is written as JSON
- **THEN** its `schema_version` is `1.3`
- **AND** the document is valid against the JSON Schema in the repository

#### Scenario: The model changes without the schema

- **WHEN** a field of the report changes and the checked-in schema is not regenerated
- **THEN** the tests fail and name the command that regenerates the schema

### Requirement: What seizurecheck does not check yet

The report SHALL list what seizurecheck does not check yet, and the HTML report SHALL say so next to
the verdicts. Since seizurecheck checks regular patterns, the analysis core names nothing.

#### Scenario: Patterns not checked

- **WHEN** a report is given regular patterns as not checked
- **THEN** it lists them as not covered by any verdict, and the HTML report says that a pass says
  nothing about them

#### Scenario: Everything checked

- **WHEN** the command writes a report
- **THEN** its list of what seizurecheck does not check yet is empty

## ADDED Requirements

### Requirement: Pattern failures and warnings in the report

A failure SHALL be of kind stationary pattern or changing pattern when a regular pattern broke a
limit, with the stripe pairs measured against the pairs the rule set needs, and the pattern's
area as a share of the frame against the rule set's limit. A warning SHALL be of kind patterns
that add up, uncounted pattern, flowing pattern or short pattern.

#### Scenario: A stationary pattern fails ITU-R BT.1702-3

- **WHEN** a failure of kind stationary pattern has 42 stripe pairs against 6 or more and covers
  44.2% of the frame
- **THEN** the JSON names `stationary_pattern` and `stripe_pairs` with the comparison `at_least`,
  and the HTML report says "42 light-dark pairs of stripes (the limit is 6; 6 or more fails)" and
  "Pattern area: 44.2% of the frame"

### Requirement: Each rule set says whether its text has a pattern rule

Each rule set's entry SHALL say whether its text has a pattern rule, and the HTML report SHALL
say of a rule set without one that its verdict says nothing about patterns.

#### Scenario: WCAG 2.3.1 has no pattern rule

- **WHEN** a report holds the entry of WCAG 2.3.1
- **THEN** its `pattern_rule` is false, and the HTML report says "The text has no pattern rule,
  so this verdict says nothing about patterns."
