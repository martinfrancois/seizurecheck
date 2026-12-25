# Decision review

## Does this change make a lasting decision?

Yes: [ADR 0497](../../../../docs/adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md), the
release check sees the shared pattern scan run.

## Records in force that this change relies on

- ADR 0130 pins the verdicts and ADR 0290 the report digests that the run compares.
- ADR 0128 gives files side by side an equal share of the processors. The new run is no part of it.
- ADR 0572 decides from the memory whether the analysis may be threaded.
