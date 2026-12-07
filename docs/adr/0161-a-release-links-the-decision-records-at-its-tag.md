---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A release links the decision records at its tag

## Context and Problem Statement

The HTML report links each interpretation and each evidence note to its decision record. The
links pointed at `https://github.com/martinfrancois/seizurecheck/blob/main/docs/adr/...`. A report is
kept and passed on, and `main` moves: a record a later change supersedes then reads differently
from the one the verdict rested on. Every release has a tag `v<version>` on the commit it was
built from
([ADR 0137](0137-release-please-opens-the-release-pull-request-and-starts-the-release-build.md)),
and the release archives are built by `cargo xtask dist`
([ADR 0135](0135-release-archives-are-built-by-an-xtask-not-by-dist.md)). A build from a checkout
between two releases carries the version of the last release, or `0.0.0` before the first, and no
tag holds its records. Where do the links point?

## Decision Drivers

* A link must show the record as it was when the report was written.
* A link from a build that no tag matches must still lead to the record.
* A release archive must stay the same when it is rebuilt from its tag
  ([docs/releasing.md](../releasing.md)).

## Considered Options

* The release tag for a release archive, `main` for any other build
* The release tag of the version for every build
* The commit the program was built from

## Decision Outcome

Chosen option: "The release tag for a release archive, `main` for any other build", because a
release's links then show its own records, and a development build, which no tag matches, still
reaches each record.

* `cargo xtask dist` sets `SEIZURECHECK_RECORDS_AT` to `v<version>` when it builds the program
  (`xtask/src/dist.rs`).
* `crates/seizurecheck-report/src/html/view.rs` reads the variable when it is compiled and links
  `blob/<reference>/<record>`, with `main` when the variable is not set.
* A rebuild with `cargo xtask dist` sets the same value, so its program is the same.

### Consequences

* Good, because a report from a release links the records that version had.
* Bad, because a report from a development build links `main`, which may hold a record written
  after the build.
* Bad, because an archive that `cargo xtask dist` builds from a commit other than a release tag,
  such as a dry run of the release workflow, links the tag of the version it carries. Before the
  first release that tag does not exist, and between releases it lacks the newer records.
* Bad, because the links work for readers other than the maintainer only once the repository is
  public.

### Confirmation

`a_release_links_the_records_at_its_tag_through_the_variable_the_report_reads` in
`xtask/src/dist.rs` checks the tag's form against `release-please-config.json` and that the
report crate reads the variable dist sets. The test `is_one_file_that_loads_nothing` in
`crates/seizurecheck-report/tests/html.rs` checks the `main` links of a test build.

## Pros and Cons of the Options

### The release tag for a release archive, `main` for any other build

The build that makes a release archive names the tag, and every other build falls back to `main`.

* Good, because each kind of build gets links that lead somewhere.
* Neutral, because the value comes from the environment of the build, which Cargo tracks, so a
  changed value rebuilds the report crate.

### The release tag of the version for every build

The report always links `blob/v<version>/`.

* Good, because it needs no variable.
* Bad, because a build before the first release links `v0.0.0`, which does not exist, and a
  build between releases links a tag that may lack a newer record.

### The commit the program was built from

A build script reads the commit with `git` and the report links `blob/<commit>/`.

* Good, because every build would link exactly its records.
* Bad, because it needs a build script and `git` in every build, a source archive without `.git`
  has no commit, and a commit that was never pushed gives a link that leads nowhere.
