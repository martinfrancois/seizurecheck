# Decision review

## Does this change make a lasting decision?

Yes. It decides how a possible flash on a moving object is found, over which area it draws a
warning, and which case of ADR 0150 allows the warning.

## Decision records of this change

- Added `docs/adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md`, which
  narrows ADR 0032, ADR 0150 and ADR 0159.

## Records in force that this change relies on

- [ADR 0045](../../../../docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md)
  counts the transitions of each pixel for the verdict, which stays as it is.
- [ADR 0060](../../../../docs/adr/0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)
  raises the minor part of the schema version for a new enumeration value.
- [ADR 0150](../../../../docs/adr/0150-a-warning-is-a-risk-the-text-names-without-a-limit-or-a-finding-the-check-cannot-judge.md)
  says what may give a warning.
- [ADR 0288](../../../../docs/adr/0288-a-flash-measured-on-a-region-is-not-adopted.md) keeps a
  flash measured on a region out of the verdict.
