# Tasks

## 1. Evidence

- [x] 1.1 Render Trace's 346 definitions in a prototype outside the repository and evaluate each
      candidate reading against the per-set lists
- [x] 1.2 Check every boundary wording in the published texts themselves

## 2. Documents

- [x] 2.1 Write `docs/architecture/analysis-model.md`
- [x] 2.2 Write `docs/research/trace-test-media.md` with the agreement tables
- [x] 2.3 Add the new terms to `CONTEXT.md`
- [x] 2.4 Link the model and the new records from `docs/README.md`, `README.md` and the open rows
      of the standards digests

## 3. Decision records

- [x] 3.1 Write the records listed in `adr.md`: `docs/adr/0042` to `docs/adr/0055`
- [x] 3.2 Run `cargo xtask check-adr`

## 4. Finish

- [x] 4.1 Run `ci/run` until it prints "All checks passed."

## Workflow follow-up

- Archive this change in the same pull request: `openspec archive define-analysis-model --yes`
- Run `ci/run` again after archiving
