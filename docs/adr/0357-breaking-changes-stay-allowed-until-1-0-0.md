---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Breaking changes stay allowed until 1.0.0

Narrowed by [ADR 0679](0679-seizurecheck-is-a-command-line-tool-and-no-rust-library.md): a program that uses the library
no longer counts in what a breaking change is, and the tool version covers no library interface.

Narrowed by [ADR 0730](0730-from-1-0-0-on-a-fix-is-breaking-only-if-it-changes-the-reports-contract.md): from 1.0.0 on that record says what a
breaking change is.

## Context and Problem Statement

[ADR 0318](0318-no-compatibility-with-an-earlier-seizurecheck-before-the-first-release.md) ruled
out compatibility with an earlier seizurecheck: no alias, deprecation, migration or reader of an
earlier format. It ended with the first release, after which "the usual care for released
software applies". [ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md) restarts
`schema_version`, the analysis versions and the release results format at the first release and
raises them from then on.

The first release will be 0.1.0, and its design is still young: options, report fields and file
names may turn out wrong once people use them. Keeping each earlier form
working from 0.1.0 on would tie every later fix of the design to a second path that must be
tested and documented. Until when does the rule against compatibility hold, and what tells a user
that a release breaks something?

## Decision Drivers

* The project can still fix its design while the number of users is small.
* A user can tell from the version number and the release notes that a release breaks something,
  and what to do about it.
* A report or a results file says which format and which analysis it holds, so results of two
  releases are never mistaken for each other.
* The tools already in place: release-please with `bump-minor-pre-major`
  ([ADR 0137](0137-release-please-opens-the-release-pull-request-and-starts-the-release-build.md)),
  the schema rules of [ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)
  and the analysis versions of [ADR 0032](0032-tool-version-and-analysis-version-per-standard.md).

## Considered Options

* No compatibility until 1.0.0, with each breaking change marked
* No compatibility until the first release, as ADR 0318 has it
* Deprecate before removing from the first release on

## Decision Outcome

Chosen option: "No compatibility until 1.0.0, with each breaking change marked", because
martinfrancois decided on 2026-12-07 that breaking changes stay allowed after the repository is
public and after the first release, until he declares seizurecheck stable, and that he wants no
compatibility or migration logic before then. Once stable, normal compatibility care applies.

Until 1.0.0 the rules of ADR 0318 hold for every release: a change renames instead of adding an
alias, removes instead of deprecating, and changes a format without reading the earlier one. A
breaking change is a change after which a command, a script reading the JSON report, a check of
the exit code or a program using the library, any of which worked with the last release, fails or
reads a value whose meaning changed; `CONTEXT.md` defines the term. ADR 0032 has the tool version
cover the command line, the JSON format and the library interface. What replaces compatibility is
that each breaking change says so:

* A breaking change raises the minor version, 0.1 to 0.2, as Cargo reads a 0.x version. Semantic
  Versioning itself lets anything change in 0.x; the minor step is this project's choice, and
  release-please already makes it through `bump-minor-pre-major` in `release-please-config.json`.
* Each breaking change is listed under the heading "⚠ BREAKING CHANGES" of `CHANGELOG.md` and of
  the release notes, with what a user does instead. release-please writes that section from the
  `!` after the type in the commit subject and from the `BREAKING CHANGE:` footer of the commit.
* From the first release on, `schema_version` and the analysis versions change when their meaning
  changes, as ADR 0060 and ADR 0032 say, so a user can tell results apart. seizurecheck never reads
  an earlier format of its own: `cargo xtask reference-results --previous` still refuses a results
  file of another format. A breaking change that alters no format and no verdict, such as a
  renamed option, raises none of these numbers.

The maintainer declares 1.0.0. Until then the README's Status section says that 0.x may break at
every minor release. With 1.0.0 the rule of this record ends, and a breaking change needs a major
version and the usual care for released software.

This narrows ADR 0318, whose rule now ends at 1.0.0 instead of the first release, and ADR 0329,
whose numbers from the first release on mark a change of meaning but promise no reader of the
earlier format.

### Consequences

* Good, because a design fix after 0.1.0 replaces the old form in one change, with no second path
  to test.
* Good, because the version number, the "⚠ BREAKING CHANGES" section and the format and analysis
  versions tell a user what changed, without code that keeps the old form alive.
* Bad, because users of 0.x may have to adapt their scripts at a minor release, and a report of an
  earlier release is not read by a later one.
* Bad, because a breaking change that is not marked in its commit reaches the release notes only if
  someone adds it before the release; `docs/releasing.md` says how.
* Bad, because the release build compares the new reference-set results with those of the release
  before and stops when `--previous` refuses a file of another format. A change of the release
  results format must also make the release build skip that comparison.

### Confirmation

`release-please-config.json` has `"bump-minor-pre-major": true`. `docs/agents/default-workflow.md`,
section "Before version 1.0.0", states the rule and how to mark a breaking change, and
`docs/releasing.md` says how the release pull request is checked for it. The README's Status
section said that 0.x may break at every minor release, and since 1.0.0 it says what needs a major
version. The test `refuses_a_previous_file_of_another_format` in `xtask/src/results.rs` still holds.

## Pros and Cons of the Options

### No compatibility until 1.0.0, with each breaking change marked

The rule of ADR 0318 runs on through the 0.x releases, and every breaking change is marked in the
version and the changelog, and in a format or analysis version when it changes one.

* Good, because the design stays free to change while few people depend on it.
* Good, because the tools that mark a breaking change are already set up.
* Bad, because a user of 0.x carries the cost of each change.

### No compatibility until the first release, as ADR 0318 has it

From 0.1.0 on, a rename keeps an alias for a while, a removal is deprecated first, and a format
change reads the earlier format too.

* Good, because a user of 0.1.0 can upgrade without changing a script.
* Bad, because every design fix after 0.1.0 needs a second path, at the time the design changes
  most.

### Deprecate before removing from the first release on

Old names keep working with a warning for one minor release, then go.

* Good, because a user sees a warning before a name disappears.
* Bad, because it is the compatibility logic martinfrancois does not want before 1.0.0, and each
  deprecation needs code, a test and a later removal.

## More Information

[Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html), item 4: major version zero is
for initial development, and anything may change at any time. release-please's
`bump-minor-pre-major` raises the minor version for a breaking change while the version is below
1.0.0.
