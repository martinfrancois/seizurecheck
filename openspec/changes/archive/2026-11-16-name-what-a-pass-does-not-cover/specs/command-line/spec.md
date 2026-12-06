# Spec Delta

## ADDED Requirements

### Requirement: The summary points to what a pass does not cover

The summary SHALL end with the address of the page that lists every known case a pass does not
cover, at the same Git reference as the HTML report's links to decision records, whatever the
verdicts. Refer to ADR 0193
(`docs/adr/0193-a-pass-names-its-limits-on-one-page-that-a-test-ties-to-the-code.md`).

#### Scenario: A pass and a fail

- **WHEN** a video that passes and one that fails are each checked by a development build
- **THEN** both summaries end with "seizurecheck does not check flashes on a moving object yet, so a
  pass says nothing about them. These are not the only cases a pass does not cover. The page at
  https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md lists
  every known one."
