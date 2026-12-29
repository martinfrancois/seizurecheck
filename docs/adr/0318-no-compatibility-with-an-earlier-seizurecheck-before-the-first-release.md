---
status: accepted
date: 2026-12-01
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# No compatibility with an earlier seizurecheck before the first release

Narrowed by [ADR 0357](0357-breaking-changes-stay-allowed-until-1-0-0.md): the rule lasts until
the maintainer declares 1.0.0, not until the first release, and each breaking change is marked
instead.

Narrowed by [ADR 0731](0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md): for the release of
version 1.0.0 the comparison of the results reads the identifiers of version 0.7.1.

## Context and Problem Statement

seizurecheck has no release and no tag yet, and martinfrancois states that nobody else uses it. Still, parts
of the repository exist for an earlier state of seizurecheck itself.
`cargo xtask reference-results --previous` read a release results file of format 1, which no
release published, as [ADR 0238](0238-release-results-name-each-video.md) decided. Decoder fixtures
keep names such as `ffv1-unsupported-primaries.mkv` that they got while the decoder refused them.
Tests call the half-second motion window "the legacy rule". Specs list what analysis versions 1 to
4 covered, versions of no release. Each of these costs a reader time and states something that is
not true of seizurecheck today. Should seizurecheck keep compatibility with its own earlier states before
the first release?

## Decision Drivers

* Code, names and docs say what seizurecheck does now, so a new maintainer reads no detour.
* seizurecheck has no release, and martinfrancois states that nobody else uses it.
* After the first release, users rely on what was released, and the usual care for released
  software applies.

## Considered Options

* No compatibility with an earlier seizurecheck until the first release
* Keep each reader, alias and old name that already exists
* Mark old names deprecated now and remove them at the first release

## Decision Outcome

Chosen option: "No compatibility with an earlier seizurecheck until the first release", because no
earlier state was released, so a reader or an alias for one serves no user. martinfrancois's words
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made)), 2026-12-01:

> Since we are not public yet, we should aim to make the code clean. If something is not needed
> anymore, it should just be removed or renamed to be better. We don't need to keep compatibility
> with anything.

Until the first release, a change renames instead of adding an alias, removes instead of
deprecating, and changes a format instead of reading the earlier one too. It writes no migration,
fallback or "old name still accepted" code. A test, a fixture or a comment is named after what it
checks, not after an earlier behaviour. Docs and specs describe what seizurecheck does now; the commit
history keeps what it did before. Compatibility with the formats, codecs, containers and
standards of other tools is the product's job and is not affected.

For the release results this narrows ADR 0238: `cargo xtask reference-results --previous` reads
a previous file of its own format only and refuses any other with a message that names the
format it expects.

### Consequences

* Good, because the code and the docs hold one current name and one current format for each
  thing.
* Good, because a rename needs no second path that a test must keep alive.
* Bad, because a branch or a local script written against an earlier name breaks and must be
  updated by hand.

### Confirmation

`docs/agents/default-workflow.md`, section "Before version 1.0.0", states the rule for every
change, and reviews hold changes to it. The test `refuses_a_previous_file_of_another_format` in
`xtask/src/results.rs` checks that the release results compare only with their own format, and
the requirement "Compare with the preceding release of the same format" of the
`release-reference-results` spec states it.

## Pros and Cons of the Options

### No compatibility with an earlier seizurecheck until the first release

Every rename, removal or format change replaces the earlier state in the same change. The rule
ends with the first release.

* Good, because each cleanup removes code, names and text that serve only a state that was
  never released.
* Bad, because a contributor's unmerged work against an earlier name needs a rebase with the new
  name.

### Keep each reader, alias and old name that already exists

The format 1 reader, the fixture names and the history scenarios stay. New changes may add more of
them.

* Good, because no existing test or doc has to change.
* Bad, because every kept path is code to test and text to read for a case that never happens.

### Mark old names deprecated now and remove them at the first release

Old names stay with a note that they go away, and the release removes them in one step.

* Good, because a contributor sees a warning before a name disappears.
* Bad, because the release would carry a large removal at the moment it should change least, and
  the deprecation notes would warn no user, since no user has a release.

## More Information

This record ends with the first release. Whether `schema_version`, the analysis versions and the
release results format restart at that release is a separate decision of martinfrancois.
