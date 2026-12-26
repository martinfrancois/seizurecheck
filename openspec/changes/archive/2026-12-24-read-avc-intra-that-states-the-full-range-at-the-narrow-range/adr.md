# Decision review

## Does this change make a lasting decision?

Yes, one.

## Decision records of this change

- Added `docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.

## Records in force that this change relies on

- [ADR 0505](../../../../docs/adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md):
  the reading of AVC-Intra without parameter sets, which this extends.
- [ADR 0075](../../../../docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) and
  [ADR 0440](../../../../docs/adr/0440-a-container-and-a-stream-that-describe-the-colours-differently-get-no-verdict.md),
  which it narrows.
- [ADR 0192](../../../../docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md),
  by which a stream whose sets state two ranges gets no verdict.
- [ADR 0614](../../../../docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md),
  which it narrows for the range of AVC-Intra.
