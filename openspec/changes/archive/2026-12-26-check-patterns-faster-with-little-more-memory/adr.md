# Decision review

## Does this change make a lasting decision?

Yes: [ADR 0651](../../../../docs/adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md),
a parallel pass with few frames at once runs with little more memory.

## Records in force that this change relies on

- ADR 0572 lets spare memory buy speed.
- ADR 0576 says how a figure follows from a peak.
- ADR 0603 decodes a ProRes file on one thread where the pictures of several would cost a parallel pass.
- ADR 0652 has the estimate for two close frames, where the small pass starts.
