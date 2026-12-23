## Why

A user whose video fails learns what broke which limit, when and where, but nothing tells them
what to change so it passes. seizurecheck fixes no videos, and no page says which edits bring a
flash, a red flash, a pattern or a scene change under its limit
([issue 593](https://github.com/martinfrancois/seizurecheck/issues/593)).

## What Changes

- A page `docs/fixing-a-failure.md` with one section per failure and warning kind of the JSON
  schema: what the limit measures, the edits that bring footage under it, which of the report's
  numbers point to which edit, and the reminders that a changed file needs a new check and that a
  pass is no promise.
- The HTML report links each failure and each warning to the section of its kind, at the same Git
  reference as the other links into the repository.
- `docs/reading-the-output.md` and the README link the page. The summary gains nothing:
  [ADR 0355](../../../../docs/adr/0355-the-summary-gives-the-answer-first-and-leaves-the-details-to-the-reports.md)
  keeps it to the answer.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: the HTML report links each failure and warning to its fixing section.

## Impact

`crates/seizurecheck-report` (library, HTML view, template and tests), `docs/fixing-a-failure.md`,
`docs/reading-the-output.md`, `README.md`, and the pinned example HTML report.
