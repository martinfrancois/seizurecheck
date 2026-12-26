# Decision review

## Does this change make a lasting decision?

Yes: [ADR 0503](../../../../docs/adr/0503-the-analysis-starts-beside-the-first-fingerprint.md), the
analysis starts beside the first fingerprint. It narrows ADR 0107, which reads the file for its
fingerprint first.

## Records in force that this change relies on

- ADR 0421 reads the allowance of memory before the first hash.
- ADR 0521 gives a file that changed the exit code 3, also when the file would be refused.
- ADR 0576 has the memory estimates, which this change leaves as they are.
