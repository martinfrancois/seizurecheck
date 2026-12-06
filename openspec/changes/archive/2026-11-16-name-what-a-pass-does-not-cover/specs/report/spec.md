# Spec Delta

## ADDED Requirements

### Requirement: The HTML report links what a pass does not cover

After what seizurecheck does not check, the HTML report SHALL say that these are not the only cases a
pass does not cover, and link the page `docs/what-a-pass-does-not-cover.md` at the same Git
reference as the decision records, whatever the verdicts. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: A report with something not checked

- **WHEN** an HTML report of a development build is given regular patterns as not checked
- **THEN** it says "seizurecheck does not check regular patterns yet, so a pass says nothing about
  them. These are not the only cases a pass does not cover. The page what a pass does not cover
  lists every known one.", with the page's name linked to
  `https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md`

#### Scenario: A pass and a fail

- **WHEN** one report holds only passing rule sets and another holds failing ones
- **THEN** both say the same and link the page

#### Scenario: Nothing not checked

- **WHEN** a report is given nothing as not checked
- **THEN** the HTML report still says that the page lists every known case a pass does not cover,
  and links it

#### Scenario: A release build

- **WHEN** `cargo xtask dist` builds version 1.2.3
- **THEN** the HTML report links the page under `blob/v1.2.3/`

### Requirement: The JSON report names the page of what a pass does not cover

The JSON report SHALL give the path of the page of what a pass does not cover, from the repository
root, in `what_a_pass_does_not_cover`, the same for every build. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: Any JSON report

- **WHEN** any JSON report is written
- **THEN** it gives `"what_a_pass_does_not_cover": "docs/what-a-pass-does-not-cover.md"` and
  schema version 2.5

### Requirement: The page has a row for every lenient applied reading

The page of what a pass does not cover SHALL have a row, in its group of readings that can pass
what another reading fails, for each interpretation the code classes as applied reading is the
lenient one, with the rule sets the code gives that class under. A test SHALL fail when it does
not. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: A reading becomes the lenient one

- **WHEN** a change classes an interpretation's applied reading as the lenient one and adds no row
  for it to the page
- **THEN** a test in `crates/seizurecheck-core/tests/rule_set.rs` fails and names the interpretation

#### Scenario: Other rule sets

- **WHEN** the row names other rule sets than the code gives the class under
- **THEN** the test fails

### Requirement: The page has a row for everything a report names as not checked

The page of what a pass does not cover SHALL have a row, in its group of what seizurecheck does not
look for, for each entry a report can name as not checked, and its rows SHALL name only
interpretations the code has. A test SHALL fail when either does not hold.

#### Scenario: A new thing not checked

- **WHEN** a change adds an entry to what a report names as not checked and no row to the page
- **THEN** a test fails and names the entry

#### Scenario: An interpretation that does not exist

- **WHEN** a row names an identifier in backticks that no rule set has as an interpretation
- **THEN** a test fails and names it
