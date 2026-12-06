# Design

## Context

See proposal.md, Why. `view.rs` formats a failure's area with `area()`, which ends in "more than
X% fails". The warning line used the same function. The record links were built from
`CARGO_PKG_REPOSITORY` and a fixed `/blob/main/`. Release archives are built by `cargo xtask dist`
from the tagged commit (ADR 0135, ADR 0137).

## Goals / Non-Goals

Goals: a warning's area that does not read as a failure, and record links that match the release.
Non-goals: links to the exact commit of a development build, and a change to the JSON report.

## Decisions

- One formatter, `area_against`, takes the words for the limit, so the failure and the warning
  share the percentage formatting and differ only in the words after it. The warning's label
  comes from a match on the warning kind, so a new kind has to choose its label.
- The link reference is a compile-time value, `option_env!("SEIZURECHECK_RECORDS_AT")`, with `main`
  when it is not set. Cargo rebuilds the crate when the value changes, and a build without it,
  such as `cargo install` from a checkout, needs no setup. ADR 0161 weighs the tag for every build
  and the commit hash.
- `dist` passes `v<version>`, the tag form of `release-please-config.json`. A test in
  `xtask/src/dist.rs` reads that file and the report crate's source, so a change to either side
  fails it.

## Risks / Trade-offs

- [A development build links `main`, which may hold a newer record] → It is the one reference
  that exists for every development build. The version in the report tells a reader which
  release, if any, the build came from.
- [A rebuild of a release outside `dist` links `main`] → `docs/releasing.md` builds releases with
  `dist` only.
