# Proposal

## Why

ADR 0027 (`docs/adr/0027-command-defaults-exit-codes-and-report.md`) promises a self-contained
HTML report for people: a timeline per rule set, a graph of the transition count over time, and
still frames of each failure with the flash area outlined, without ever playing the video or
animating anything. ADR 0028 (`docs/adr/0028-html-report-follows-the-owners-ui-standards.md`)
sets how it looks: AAA contrast in a light and a dark theme, and links that look like links.
martinfrancois also asked that the report make clear which standards are violated and why. The JSON
report exists; the HTML report shows the same facts to readers who aren't engineers.

## What Changes

- Write a report as one HTML file with no script, no network request, no video, no animated image
  and no CSS animation or transition. Its first screen says which rule sets failed and why, with
  numbers first.
- Per rule set: the verdict, each failure with its clause, time span, measurement against the
  limit and area, a timeline of failures and warnings, a static chart of the transition count over
  time, the interpretations relied on with links to their records, and the warnings.
- Still frames that the caller passes in are embedded as PNG with the flash area outlined.
- Say when the verdicts rest on the default viewing condition, and why rule sets can disagree.
- Add each rule set's count limits to the report, so the chart can draw the limit for a pass too.
  This adds a field to the JSON and raises `schema_version` to `1.1`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `report`: adds the HTML form, and the count limits per rule set to both forms.

## Impact

- `crates/seizurecheck-report` gains the HTML writer, a template and a colour palette.
- New dependencies `askama` (compile-time templates) and `base64`; `png` is already in the
  workspace.
- The JSON schema goes to `1.1`; readers of `1.0` keep working because the change only adds a
  field.
