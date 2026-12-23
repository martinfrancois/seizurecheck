# Proposal

## Why

ITU-R BT.1702-3, Ofcom and ISO 9241-391 say that flashing for more than five seconds may be a risk
even when it meets the limits. seizurecheck decided to warn of it
([ADR 0035](../../../../docs/adr/0035-extended-flashing-is-a-warning.md)) and at which level
([ADR 0051](../../../../docs/adr/0051-extended-flashing-warning-at-four-runs-for-80-percent-of-five-seconds.md)),
and the report already has a kind for the warning, but the analysis never gave it.

Issue:
[Carry warnings from the analysis into the report](https://github.com/martinfrancois/seizurecheck/issues/35).

## What Changes

- Under ITU-R BT.1702-3, Ofcom and ISO 9241-391, flashing with four or more runs in one second
  over the rule set's area limit for at least 4 s of a five-second span draws a warning of kind
  extended flashing, with the clause that names it, its time span and its largest area.
- WCAG 2.3.1, the Trace Center 2024 proposal and the NHK/JBA guideline give no such warning; their
  texts don't name extended flashing.
- A time range under those three rule sets reads at least the five seconds of the span before it.
- No verdict, digest or analysis version changes.

## Impact

`crates/seizurecheck-core` (the rule sets, the analysis and the time range), the mapping of
`crates/seizurecheck-cli`, the flash-analysis spec, ADR 0149 and ADR 0150, which says which conditions
give a warning.
