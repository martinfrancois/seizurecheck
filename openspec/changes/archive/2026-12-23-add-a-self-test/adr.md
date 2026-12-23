# Decision review

## Does this change make a lasting decision?

Yes. It decides what the self-test checks, by which path, and what its exit codes mean.

## Decision records of this change

- Added `docs/adr/0551-the-self-test-runs-the-program-on-encoded-reference-clips.md`.

## Records in force that this change relies on

- [ADR 0040](../../../../docs/adr/0040-vendor-the-trace-center-test-definitions.md) and
  [ADR 0041](../../../../docs/adr/0041-render-trace-definitions-in-rust-and-check-them-against-traces-generator.md)
  give the videos and how they are rendered.
- [ADR 0106](../../../../docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md)
  makes an option that checks no file refuse every other argument.
- [ADR 0138](../../../../docs/adr/0138-every-release-archive-checks-a-generated-video-against-a-pinned-digest.md)
  is the smoke test that now runs the self-test too.
- [ADR 0521](../../../../docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md)
  gives code 3 to a run that could not finish.
