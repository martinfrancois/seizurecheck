# Design

## Context

`RuleSetId::as_str` is the one place that holds the identifiers. The command line, both reports and
the recorded results take them from there.

## Goals / Non-Goals

**Goals:** one rule for all identifiers, and a refusal that says what to type.

**Non-Goals:** the names of the Rust variants, the modules, the specifications and the digests of the
standards. They keep their names.

## Decisions

- The command compares identifiers without regard to ASCII case and writes them in lower case.
- A suggestion needs exactly one identifier that holds the typed text or is part of it. Measuring how
  many letters differ would suggest `wcag-2-3-1` for `wcag-2-3-2`, which is another criterion.
- The recorded results keep their verdicts. Only the identifiers and the digests of the reports
  change.

## Risks / Trade-offs

- `reference-results.json` finds rule sets by identifier, so its first comparison with a release from
  before the rename counts four rule sets as new.
