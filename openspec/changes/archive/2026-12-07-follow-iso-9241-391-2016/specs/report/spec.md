## MODIFIED Requirements

### Requirement: The limit and the warnings in words

The HTML report SHALL say, for a failure whose limit is not the flash limit, the limit on scene
changes or the area limit of a pattern, which limit it broke, in words such as "Limit: the
strength of the relaxed tier, a run of more than 40 cd/m2". It SHALL say of a failure whose
clause is a recommendation that the clause is one. It SHALL show each warning with its kind,
time span, area and clause, and draw the limit above which a relaxed tier applies as its own line
in the chart.

#### Scenario: A failure of the tier's duration

- **WHEN** a failure breaks the duration of the relaxed tier from a transition at 0:00.50 to one
  at 0:02.75
- **THEN** the report says "Limit: the duration of the relaxed tier, flashing from 0:00.50 to
  0:02.75" and "lasted 2.25 s (the limit is 2 s; more than 2 s fails)"

#### Scenario: A recommendation

- **WHEN** a stationary pattern fails ISO 9241-391:2016 5.3
- **THEN** the report says that the clause is a recommendation

## ADDED Requirements

### Requirement: Each rule set gets its own verdict and the report gives none across them

The report SHALL give one entry per analysed rule set, in the order the rule sets were analysed,
each with its identifier, its name, whether it is a standard or a proposal, its verdict `pass` or
`fail`. Each rule set SHALL appear at most once. The report SHALL NOT hold a verdict across rule
sets.

#### Scenario: Two rule sets disagree

- **WHEN** a video fails WCAG 2.2 Success Criterion 2.3.1 and passes ITU-R BT.1702-3
- **THEN** the report has one entry with verdict `fail` and one with verdict `pass`
- **AND** the report has no field that combines the two

#### Scenario: A rule set is given twice

- **WHEN** the same rule set is given twice
- **THEN** no report is written and the error names the rule set

### Requirement: The HTML report shows the evidence of each rule set

For each rule set the HTML report SHALL show its name, analysis version and verdict; whether the
rule set is a proposal; each failure with its clause, time span, measurements against limits and
area; a timeline of failures and warnings over the video; a static chart of the transition count
over time with the count limit; the window it measured in; the interpretations relied on, each
linked to its decision record; its evidence notes; and the warnings.

#### Scenario: A failure inside a WCAG window

- **WHEN** a WCAG failure covers 22,400 pixels of a 341 x 256 window at column 800 and row 400
- **THEN** the report shows 25.7% of that window, its size and position, and the clause

#### Scenario: A failure that rests on an interpretation alone

- **WHEN** a failure rests on an interpretation alone
- **THEN** the report says it would pass under the lenient reading and names the
  interpretation

## REMOVED Requirements

### Requirement: One verdict per rule set and no overall verdict

**Reason**: Its entry no longer says whether a verdict is provisional, because no rule set has
provisional verdicts any more (ADR 0351). The requirement "Each rule set gets its own verdict and
the report gives none across them" takes its place without that field.

**Migration**: The `provisional` key of a rule set's entry is gone; read the verdict alone.

### Requirement: Each rule set shows its evidence

**Reason**: The HTML report no longer marks a verdict as provisional (ADR 0351). The requirement
"The HTML report shows the evidence of each rule set" takes its place without that note.

**Migration**: None. The note was text in the HTML report.
