# Tasks

## 1. Decoder

- [x] 1.1 Reproduce issue 240 and pin the cases in public decoder tests and fixture digests.
- [x] 1.2 Check box sizes and report unstated length. Verify the public decoder tests pass.
- [x] 1.3 Record the decision in ADR 0236 and check it with `cargo xtask check-adr`.
- [x] 1.4 Pin the intact and cut `mehd` fixtures and verify the unverified-length note in the
  decoder and CLI tests. Check the summary, HTML and generated schema for consistent wording.

## 2. Verification

- [x] 2.1 Run the decoder suite and validate the OpenSpec change.

## Workflow follow-up

- Archive the change after focused verification and strict validation.
- Run full `ci/run` on the archived final tree before merging.
