## ADDED Requirements

### Requirement: The HTML report says what a flash is

The HTML report SHALL say, before the details of the rule sets, that two transitions, one up and
one down in luminance or into and out of saturated red, make one flash, in the words the summary
gives.

#### Scenario: The sentence on flashes

- **WHEN** an HTML report is written
- **THEN** it says "Two transitions, one up and one down in luminance or into and out of
  saturated red, make one flash."

## MODIFIED Requirements

### Requirement: The HTML report of a time range

The HTML report of a time range SHALL say near its top that only part of the file was checked,
from when to when, from where seizurecheck read, `margin_before` before `from`, so that the
flashes and patterns just before the range count, that each verdict covers this time range only,
and that a check of the whole file can give another result there. It SHALL list the range and its
margins among its facts. The HTML report of the whole file SHALL say nothing about a time range.

#### Scenario: The note near the top

- **WHEN** an HTML report covers the time range from 1 s to 7 s, read from 0 s
- **THEN** it says "Only part of the file was checked: from 0:01.00 to 0:07.00. seizurecheck read
  from 0:00.00, so that the flashes and patterns just before the range count."

### Requirement: The HTML report points at its own still frames

Where the words of an interpretation name the HTML report, the HTML report SHALL name itself as
"this report", under a failure and in its list of interpretations. The JSON report SHALL keep the
words as the analysis gives them; the summary does not give them.

#### Scenario: The motion note in the HTML report

- **WHEN** a failure names `motion-counts-as-flashing`
- **THEN** the HTML report ends its words with "The still frames of this report show which it is."
- **AND** the JSON report ends them with "The still frames of the HTML report show which it is."
