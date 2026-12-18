# Design

## Context

`rule_set_rows` in `crates/seizurecheck-cli/src/summary.rs` writes the note after the values of a
failure whose transitions are balanced. `Context::full_report` already says whether an HTML report
was written.

## Goals / Non-Goals

**Goals:**

- Point the user at a way to get the stills when none were written.

**Non-Goals:**

- Change the JSON or HTML report, or the note when an HTML report exists.

## Decisions

- The note takes one of two fixed sentences, chosen by `FullReport::written`. The second keeps the
  first one's words up to "either way", so a reader sees the same claim in both.

## Risks / Trade-offs

- None found: the choice reads a value the summary already has.
