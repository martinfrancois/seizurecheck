# Decision review

## Does this change make a lasting decision?

Yes. The change is the first code in the repository, and the pull request that carries it also
sets up how the project records decisions, specifies behaviour, runs its checks and updates its
dependencies. None of those choices can be read off the files they produced.

## Decision records of this change

- Added docs/adr/0001-record-decisions-as-madr-4.md: decisions are MADR 4 records under
  `docs/adr/`, checked by `cargo xtask check-adr`.
- Added docs/adr/0002-openspec-changes-with-a-decision-review-step.md: behaviour is specified
  through OpenSpec changes with the project schema, which adds this review step.
- Added docs/adr/0003-run-ci-checks-in-a-pinned-container-image.md: one script lists the checks
  and runs in a container image built from the repository.
- Added docs/adr/0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md:
  hosted macOS and Windows jobs run by manual dispatch until the repository is public.
- Added docs/adr/0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md: Renovate
  proposes updates after a seven-day wait, in two weekly bundles.
- Added docs/adr/0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md: the
  workspace starts with `seizurecheck-core`, `seizurecheck-cli` and `xtask`, the command reads its
  arguments by hand until it has a real option, and it exits with code 2 until analysis exists.

The meaning of the exit codes 0, 1 and 2 is martinfrancois's product decision. The record for it is
written with the other product decisions.

## Records in force that this change relies on

None. No record existed before this change.
