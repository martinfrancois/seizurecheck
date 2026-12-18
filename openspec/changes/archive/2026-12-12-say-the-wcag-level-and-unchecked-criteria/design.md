# Design

## Context

See proposal.md - Why. A rule set's notes are built in `notes()` in
`crates/seizurecheck-report/src/html/view.rs` and shown in the HTML summary and under the rule
set's verdict. The summary on standard output takes no rule set notes.

## Goals / Non-Goals

**Goals:**

- Say the level of Success Criterion 2.3.1 and the criteria seizurecheck does not check, under
  the WCAG verdict in the HTML report.

**Non-Goals:**

- Check 2.3.2, 2.2.2 or 2.3.3.
- Change the JSON report, the summary or the analysis.

## Decisions

- The line is a rule set note, keyed by the rule set identifier `wcag-2-3-1`, as the pattern
  note is keyed by `pattern_rule`. It then appears where the other notes appear, in the HTML
  summary and under the verdict, and nowhere else.
- The line names 2.3.2 and 2.2.2 only, as the issue asks. 2.3.3 goes into the page of what a
  pass does not cover, the digest and the README, not into the one line.

## Risks / Trade-offs

- When 2.3.2 becomes a rule set, its name leaves the line -> the line is one string with a test
  that pins it, so the change is one edit.
