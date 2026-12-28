---
status: accepted
date: 2026-12-07
decision-makers: ["coding agent that triaged issue 464 for martinfrancois"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# The library crates are not published before 1.0.0

Narrowed by [ADR 0583](0583-from-1-0-0-the-library-promises-only-the-check-of-a-file.md): the crates stay
unpublished at 1.0.0 too, and from then on the check of a file and reading its report are the only promised
Rust interface.

## Context and Problem Statement

[Issue 464](https://github.com/martinfrancois/seizurecheck/issues/464) asked whether
`seizurecheck-core`, `seizurecheck-decode` and `seizurecheck-report` should be crates someone
outside this repository can depend on. The workspace sets `publish = false` in
`[workspace.package]` of `Cargo.toml`.
[ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md) lets the library break at any minor
release before 1.0.0, but no record says whether the crates are published before then.
The code points both ways. [ADR 0148](0148-the-mapping-matches-the-cores-enums-without-a-wildcard-arm.md)
removed `#[non_exhaustive]` from ten enums of the core on purpose, so each new variant is a
breaking change for an outside user. Most report types have public fields, and no manifest has
`rust-version` or `readme`. `seizurecheck-decode` builds only where
`FFMPEG_DIR` points at the pinned FFmpeg build, which `cargo xtask fetch-ffmpeg` unpacks and
`.cargo/config.toml` sets, and neither reaches a caller who depends on the crate from a registry.
Three public types do not implement `Debug`, and the core's crate root makes ten modules public,
among them steps of the analysis such as `conversion` and `photometry`.

Three version numbers already tell an outside user what changed. The tool version covers the
command line, the JSON format and the library interface
([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)). `schema_version` covers the
JSON format. The analysis version of each rule set says when its verdicts can differ. Publishing
the crates would add a Rust API that callers build against, with API work now and semver care on
every later change. Should the library crates be published before 1.0.0?

## Decision Drivers

* Nobody outside this repository has asked to depend on the crates.
* The command and the JSON report are documented and versioned for outside users. Until 1.0.0 they
  can change in a breaking way at a minor release, and the changelog marks each break (ADR 0357).
* The design may still change freely until the maintainer declares 1.0.0, as
  [ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md) says.
* A published crate promises an API, and every later change to it is weighed for semver.
* The crates exist for the command and for later front ends in this repository.

## Considered Options

* Keep `publish = false` until 1.0.0
* Publish the library crates with each release, marked as unstable until 1.0.0

## Decision Outcome

Chosen option: "Keep `publish = false` until 1.0.0", because no outside caller has asked for the
crates, and outside users already have the command and its JSON report. The library crates exist
for the command and later front ends in this repository. Their Rust API may break at any minor
release, as ADR 0357 says, so this record adds no new exception. ADR 0148 stays as it is.

### Consequences

* Good, because the analysis can be reshaped without a semver question until 1.0.0.
* Good, because `seizurecheck-decode` needs no way of its own to find the pinned FFmpeg build.
* Bad, because a front end outside this repository cannot depend on the analysis yet, and the
  binary stays the only complete example of a caller.

### Confirmation

`Cargo.toml` keeps `publish = false` in `[workspace.package]`, and its comment names
[ADR 0583](0583-from-1-0-0-the-library-promises-only-the-check-of-a-file.md), which narrows this record.
`docs/README.md` links this record under "The program". `cargo xtask check-adr` and `ci/run`
pass.

## Pros and Cons of the Options

### Keep `publish = false` until 1.0.0

Keep `publish = false` and record that the library crates have no stability promise.

* Good, because it costs one record and changes no code.
* Good, because outside users keep using the documented command and JSON report.
* Bad, because an outside front end cannot reuse the analysis until a later decision publishes it.

### Publish the library crates with each release, marked as unstable until 1.0.0

Put the crates on crates.io with every release. Before the first one, choose a smaller public
module list for the core, add `rust-version`, `readme` and documentation examples, and give
`seizurecheck-decode` a way to find or fetch the pinned FFmpeg build.

* Good, because an outside front end could reuse the analysis and the report.
* Bad, because it needs API work first, and every later change to those crates is weighed for
  semver.
* Bad, because fetching a native dependency from a build script is a supply-chain decision of its
  own.

## More Information

The agent wrote the decision in
[a comment on issue 464](https://github.com/martinfrancois/seizurecheck/issues/464#issuecomment-7494774111)
on 2026-12-07. The README needs no change, because it no longer calls the crates a reusable
library. Look at this record again when planning 1.0.0, or earlier if a front end outside this
repository needs the analysis. A front end inside it can use the crates today, as
[ADR 0013](0013-command-line-program-with-a-library.md) says one may be added later on top of the
same library.
