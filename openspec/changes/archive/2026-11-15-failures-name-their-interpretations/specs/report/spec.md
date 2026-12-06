# Spec Delta

## REMOVED Requirements

### Requirement: Interpretations relied on

**Reason**: Its scenario "The command marks no failure as resting on an interpretation" no longer
holds: a failure is marked where an evaluated lenient reading alone removes it. The requirement is
now "Interpretations relied on and their lenient readings" and "A failure says what the
lenient readings do to it".

**Migration**: `rests_on_interpretation` keeps its type and is now true where `rests_on` names an
interpretation. Schema 2.3 adds the fields the new requirements list.

## ADDED Requirements

### Requirement: Interpretations relied on and their lenient readings

Each rule set's entry SHALL list every interpretation its verdict relied on, with its
identifier, a title, its record and whether its lenient reading is evaluated, applied, not
evaluated or not there to test. The report SHALL refuse a failure or warning that names one its
entry lacks. Refer to ADR 0014 and ADR 0165.

#### Scenario: A failure names an interpretation the rule set does not list

- **WHEN** a failure or a warning names an interpretation that its rule set's entry does not list
- **THEN** no report is written and the error names the rule set and the interpretation

#### Scenario: A failure rests on a reading that is not evaluated

- **WHEN** a failure rests on an interpretation that its entry does not class as evaluated
- **THEN** no report is written and the error names the rule set and the interpretation

### Requirement: A failure says what the lenient readings do to it

Each failure SHALL give the interpretations it rests on, whether the lenient readings remove it
together, and the readings evaluated and not evaluated for it. Each rule set SHALL give its verdict
under the lenient readings. Refer to ADR 0165.

#### Scenario: A failure rests on an interpretation alone

- **WHEN** the report is given a red flash failure of ITU-R BT.1702-3 that rests on the saturated
  red interpretation
- **THEN** the report writes that the failure rests on it alone, and the HTML report says that
  under its lenient reading seizurecheck would not report it

#### Scenario: A failure marked as resting on no interpretation it names

- **WHEN** a failure's `rests_on_interpretation` disagrees with its `rests_on`
- **THEN** no report is written and the error names the rule set

#### Scenario: A verdict under the lenient readings against the failures

- **WHEN** a rule set's verdict under the lenient readings is a pass and one of its failures
  remains under them, or it is a fail and every failure is removed
- **THEN** no report is written and the error names the rule set

#### Scenario: A failure that remains

- **WHEN** a failure remains under every evaluated reading
- **THEN** the HTML report names the readings seizurecheck does not evaluate for it and says the
  failure can still rest on one of them

#### Scenario: A rule set under the lenient readings

- **WHEN** a rule set fails and every failure is removed under the lenient readings
- **THEN** the HTML report says the video would pass under the lenient readings seizurecheck
  evaluates for this rule set, and that the verdict is the one of the readings seizurecheck applies
