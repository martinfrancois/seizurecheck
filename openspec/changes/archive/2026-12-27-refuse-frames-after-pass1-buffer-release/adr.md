# Decision review

## Does this change make a lasting decision?

No new decision record is needed. The Pass-1 buffer release design is already recorded in
[ADR 0685](../../../../docs/adr/0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md),
and rejecting misuse with a non-content error follows the existing error-classification contract
of ADR 0521.

## Records in force that this change relies on

- [ADR 0521](../../../../docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md)
  sorts caller and system errors separately from errors about the video's content.
- [ADR 0685](../../../../docs/adr/0685-bound-pass1-pattern-workers-and-replay-concurrency-for-second-memory-halving.md)
  bounds Pass-1 and replay memory through phase-boundary buffer release.
